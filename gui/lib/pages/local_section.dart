// 本机: this machine's ID/password as the service sees them, plus service control.
import 'dart:async';
import 'dart:io';

import '../paths.dart';
import 'package:flutter/material.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../connect_qr.dart' show showConnectQr;
import '../l10n/common/common_l10n.dart';
import '../l10n/pages/pages_now.dart';
import '../l10n/language.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../permissions.dart';
import '../platform_caps.dart';
import '../service_client.dart';
import '../system_open.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import '../ui/lifecycle.dart' show disconnectWord;
import '../ui/secure_text_field.dart';
import '../service_control.dart';
import '../state/device_names.dart';
import 'permissions_panel.dart';
import 'rename_device.dart';
import 'section_card.dart';
import 'linux_firewall_section.dart';
import '../linux_firewall.dart';
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// What the 密码 row shows while hidden: a fixed length, so the real length stays private too.
const passwordMask = '••••••••';

/// What the key row shows until 显示 is pressed.
const keyMask = '••••••';

/// macOS, two or more accounts logged in at once (multi-account phase 2 §5): a background account can be worked
/// remotely with its rApp device password alone. One line on 本机, nothing to press.
/// In the app's language now, for tests; the page shows context.pagesWords.localMultiAccount.
String get multiAccountNotice => pagesNow.localMultiAccount;

/// The distinct users `who` lists on `console`: each account logged in to the Mac's screen, in front or switched
/// away from.
int consoleUserCount(String whoOutput) => {
      for (final line in whoOutput.split('\n'))
        if (line.trim().split(RegExp(r'\s+')) case [final user, 'console', ...]) user,
    }.length;

/// How many accounts are logged in to this Mac's screen; 0 when `who` cannot be read.
Future<int> countConsoleUsers() async {
  try {
    final r = await Process.run('/usr/bin/who', const []);
    return r.exitCode == 0 ? consoleUserCount(r.stdout as String) : 0;
  } catch (_) {
    return 0;
  }
}

/// How 立即升级 / 仍然安装 / 回到上一版 leave the app (K28): the service installs once rApp is gone.
class UpdateHooks {
  const UpdateHooks({required this.confirmQuit, required this.quitNow});

  /// Asks first when remote windows are open; true to go on.
  final Future<bool> Function() confirmQuit;
  final Future<void> Function() quitNow;
}

/// Opens a release/installer page with the platform browser.
Future<void> openInstallerPage(String page) async {
  final uri = Uri.tryParse(page);
  final w = lookupPagesL10n(currentLanguage.locale);
  if (uri == null || uri.scheme != 'https' || uri.host.isEmpty) throw FormatException(w.localBadInstallerUrl);
  if (caps.systemLinks) return mobileChannel.openUrl(page);
  if (!await openWithSystem(page, OpenKind.url)) throw FileSystemException(w.localCantOpenBrowser);
}

/// macOS system service: what stands between a reboot and reaching this Mac, bad ones only.
/// With the background service down, whether the data can be read is unknown: no line for it. In [w]'s words
/// (the app's language now without it).
List<String> systemCheckLines(Map<String, bool>? c, [PagesL10n? w]) {
  if (c == null) return const [];
  final words = w ?? pagesNow;
  final daemonUp = c['daemon'] != false;
  return [
    if (c['filevault'] == true) words.localCheckFileVault,
    if (!daemonUp) words.localCheckDaemon,
    // No owner yet means no data root to read (older services leave `owner` out: still shown).
    if (daemonUp && c['owner'] != false && c['data_readable'] == false) words.localCheckData,
    if (c['autorestart'] == false) words.localCheckAutoRestart,
  ];
}

class LocalSection extends StatefulWidget {
  const LocalSection({
    super.key,
    required this.monitor,
    required this.control,
    required this.data,
    this.names,
    this.openSettings = openSettingsPane,
    this.platform,
    this.firewallCheck = checkLinuxFirewall,
    this.consoleUsers = countConsoleUsers,
    this.holdGuide = false,
  });
  /// Platform override for testing both desktop interfaces on either OS.
  final TargetPlatform? platform;
  final FirewallCheck firewallCheck;
  /// macOS: how many accounts are logged in to the screen (`countConsoleUsers`); tests pass their own.
  final Future<int> Function() consoleUsers;
  final ServiceMonitor monitor;
  final ServiceController? control;
  /// The current data root; the caller passes `state.data` and rebuilds when it changes.
  final DataDir data;

  /// The center's device names: 改名 goes through it (device-name spec §6.1). Null: no 改名 entry.
  final DeviceNames? names;
  final Future<void> Function(Permission) openSettings;

  /// The first-run card is still up on the overview: the permission guide does not pop, it waits for the card to go
  /// (first-run spec 5.4).
  final bool holdGuide;

  @override
  State<LocalSection> createState() => _LocalSectionState();
}

/// 复制连接串: puts this computer's connect string on the clipboard; what to tell the person, in [words] and
/// [common] (the app's language now without them: the first-run card compares the answer with [upgradeServiceText]).
Future<String> copyConnectString(ServiceMonitor m, {PagesL10n? words, CommonL10n? common}) async {
  final w = words ?? pagesNow;
  try {
    final text = await m.connectString();
    if (text == null) return w.renameUpgradeService;
    await Clipboard.setData(ClipboardData(text: text));
    return w.localCopiedConnect;
  } catch (e) {
    return (common ?? lookupCommonL10n(currentLanguage.locale)).failed('$e');
  }
}

/// The service's permission map, as the panel and hint helpers take it.
Map<String, dynamic> permissionsOf(ServiceStatus st) =>
    {'screen_recording': st.screenRecording, 'accessibility': st.accessibility};

class _LocalSectionState extends State<LocalSection> {
  bool _busy = false;
  bool _showPassword = false;
  bool _lanOpen = false; // not saved: the fold starts closed every time the page opens

  /// The key text, fetched on 显示 and dropped on 隐藏 or once the service reports a different key state.
  String? _shownKey;
  bool _newKeySaved = false; // the saved key came from 输入新 key; until the relay connects, a bad key means that one
  Timer? _poll;
  bool _guideDecided = false;

  /// macOS: accounts logged in to the screen, read at start and every 3 s.
  int _consoleUsers = 0;

  /// The guide after an update that lost the permissions, once per run (K30).
  bool _lostGuided = false;

  /// The last reset left accessibility's old record in place (K29).
  final _resetFailed = ValueNotifier(false);

  ServiceMonitor get m => widget.monitor;
  TargetPlatform get _platform => widget.platform ?? defaultTargetPlatform;

  bool get _missing {
    final st = m.status;
    return st != null && missingPermissions(permissionsOf(st)).isNotEmpty;
  }

  @override
  void initState() {
    super.initState();
    if (_platform != TargetPlatform.macOS) return;
    // While something is missing, look again every 3 s so a grant shows up as ✓ by itself.
    _poll = Timer.periodic(const Duration(seconds: 3), (_) {
      if (_missing) m.checkPermissions().catchError((_) {});
      _readConsoleUsers();
    });
    _readConsoleUsers();
    m.addListener(_onStatus);
    _onStatus();
  }

  @override
  void didUpdateWidget(LocalSection old) {
    super.didUpdateWidget(old);
    if (old.holdGuide && !widget.holdGuide && _platform == TargetPlatform.macOS) _onStatus();
  }

  @override
  void dispose() {
    _poll?.cancel();
    m.removeListener(_onStatus);
    _resetFailed.dispose();
    super.dispose();
  }

  Future<void> _readConsoleUsers() async {
    final n = await widget.consoleUsers();
    if (mounted && n != _consoleUsers) setState(() => _consoleUsers = n);
  }

  void _onStatus() {
    // The manual steps stay while accessibility still reads ✗; they have done their job once it reads ✓.
    if (_resetFailed.value && m.status?.accessibility == true) _resetFailed.value = false;
    _maybeGuide();
  }

  /// The first time ever the service reports something missing, walk the user through it once.
  /// After an update that lost the permissions, once more this run, marker or not (K30).
  void _maybeGuide() {
    if (widget.holdGuide) return;
    final st = m.status;
    if (st == null) return;
    if (st.permissionsLostAfterUpdate && !_lostGuided) {
      _lostGuided = _guideDecided = true;
      return _guideNextFrame();
    }
    if (_guideDecided) return;
    _guideDecided = true;
    if (_missing && claimPermissionGuide(widget.data.localDir)) {
      _lostGuided = true;
      _guideNextFrame();
    }
  }

  void _guideNextFrame() => WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _showGuide();
      });

  Future<void> _showGuide() => showDialog<void>(
        context: context,
        animationStyle: popupMotion(context),
        builder: (ctx) => ListenableBuilder(
          listenable: Listenable.merge([m, _resetFailed]),
          builder: (ctx, _) {
            final st = m.status;
            return PermissionGuideDialog(
              permissions: st == null ? null : permissionsOf(st),
              onOpenSettings: _openSettings,
              onRestart: widget.control == null ? null : () => _control(ServiceAction.restart),
              onReset: _resetPermissions,
              accessibilityResetFailed: _resetFailed.value,
            );
          },
        ),
      );

  Future<void> _resetPermissions() async {
    try {
      final r = await m.permissionsReset();
      _resetFailed.value = r['accessibility_reset'] == false;
    } catch (e) {
      _sayFailed(e);
    }
  }

  Future<void> _setAutoLock(bool on) async {
    try {
      await m.setAutoLock(on);
    } catch (e) {
      _sayFailed(e);
    }
  }

  Future<void> _setAwake(bool on) async {
    try {
      await m.setAwake(on);
    } catch (e) {
      _sayFailed(e);
    }
  }

  /// 有活在跑时不睡 (awake spec §2.3): the switch, what holds it now, and what it does not hold back.
  Widget _awakeRow(ServiceStatus st) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final on = st.awake == true;
    final now = !on
        ? null
        : st.awakeFailing
            ? w.localAwakeFailing
            : st.awakeHeld
                ? (st.awakeBusy > 0 ? w.localAwakeHeld(st.awakeBusy) : w.localAwakeHeldIdle)
                : null;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 320),
          child: RappSwitchRow(
            switchKey: const Key('awake-switch'),
            label: w.localAwake,
            value: on,
            onChanged: _setAwake,
          ),
        ),
        if (now != null) Text(now, style: TextStyle(color: t.muted)),
        Text(w.localAwakeNote, style: TextStyle(color: t.muted)),
      ]),
    );
  }

  Widget _autoLockRow(ServiceStatus st) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        // Bounded, so the switch stays near its label.
        ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 320),
          child: RappSwitchRow(
            switchKey: const Key('auto-lock-switch'),
            label: w.localAutoLock,
            value: st.autoLock,
            onChanged: _setAutoLock,
          ),
        ),
        // 不锁屏 (no-lock spec §7) holds the lock back; the switch itself stays as it is.
        if (st.noLock) Text(w.localNoLockOn, style: TextStyle(color: t.muted)),
        Text(
          _platform == TargetPlatform.macOS
              ? w.localAutoLockNoteMac
              : w.localAutoLockNotePc,
          style: TextStyle(color: t.muted),
        ),
      ]),
    );
  }

  /// The service installs once this app's connection closes, so ok means quit now (K28).
  Future<void> _openSettings(Permission p) =>
      promptThenOpen(() => m.checkPermissions(prompt: true), () => widget.openSettings(p));

  void _say(String text) {
    if (mounted) sayBar(ScaffoldMessenger.of(context), text);
  }

  void _sayFailed(Object e) {
    if (mounted) _say(context.commonWords.failed('$e'));
  }

  Future<void> _control(ServiceAction a) async {
    final c = widget.control;
    if (c == null) return _say(context.pagesWords.localNoServiceBinary);
    setState(() => _busy = true);
    final err = await c.run(a);
    if (mounted) setState(() => _busy = false);
    if (mounted) _say(err ?? context.pagesWords.localDone(a.name));
  }

  /// Copies [text] and says [said] (已复制 ID, 已复制密码…).
  Future<void> _copy(String text, String said) async {
    await Clipboard.setData(ClipboardData(text: text));
    _say(said);
  }

  Widget _icon(String key, String tip, IconData icon, VoidCallback onPressed) => IconButton(
      key: Key(key), tooltip: tip, icon: Icon(icon, size: 20, color: RappTokens.of(context).text), onPressed: onPressed);

  /// [qr]: the first ID row also has the code another device scans (SF-261213-18).
  Widget _idRow(String label, String id, String key, {String? shown, bool qr = false}) => _row(label, shown ?? id,
      trailing: Row(mainAxisSize: MainAxisSize.min, children: [
        if (qr) _icon('show-qr', context.pagesWords.localShowQr, Icons.qr_code_2, _showQr),
        _icon(key, context.pagesWords.localCopyId, Icons.copy, () => _copy(id, context.pagesWords.localCopiedId)),
      ]));

  /// macOS: the bare ID with this device's port after it when the port moved off 22028 (another account's rApp has
  /// it, multi-account design §3.5); the LAN IDs carry it already. The copy stays the bare ID.
  String? _withPort(ServiceStatus st, String id) =>
      _platform == TargetPlatform.macOS && id == st.id && st.port != 22028 ? '$id:${st.port}' : null;

  /// One row per ID, each with its own copy button; the label only on the first. With a relay set the bare ID
  /// is the first row and the `id@ip` forms fold under one line.
  List<Widget> _idRows(ServiceStatus st) {
    if (!st.relaySet) {
      final ids = st.shownIds;
      if (ids.isEmpty) return [_row('ID', context.pagesWords.localNoIdYet)];
      return [for (final (i, id) in ids.indexed) _idRow(i == 0 ? 'ID' : '', id, 'copy-id-$i', shown: _withPort(st, id), qr: i == 0)];
    }
    final id = st.id;
    final lan = st.lanIds;
    return [
      if (id == null) _row('ID', context.pagesWords.localNoIdYet) else _idRow('ID', id, 'copy-id-0', shown: _withPort(st, id), qr: true),
      if (lan.isNotEmpty) ...[
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 2),
          child: Row(children: [
            const SizedBox(width: 72),
            InkWell(
              key: const Key('lan-fold'),
              onTap: () => setState(() => _lanOpen = !_lanOpen),
              borderRadius: BorderRadius.circular(RappTokens.of(context).r),
              child: ConstrainedBox(
                constraints: BoxConstraints(minHeight: controlHeightOf(context)),
                child: Align(
                  alignment: Alignment.centerLeft,
                  widthFactor: 1,
                  child: Text('${_lanOpen ? '▾' : '▸'} ${context.pagesWords.localLanAddresses(lan.length)}'),
                ),
              ),
            ),
          ]),
        ),
        if (_lanOpen)
          for (final (i, a) in lan.indexed) _idRow('', a, 'copy-lan-$i'),
      ],
    ];
  }

  Widget _passwordRow(String pw) {
    final w = context.pagesWords;
    return _row(w.localPassword, _showPassword ? pw : passwordMask,
        selectable: _showPassword,
        trailing: Row(mainAxisSize: MainAxisSize.min, children: [
          _icon('password-reveal', _showPassword ? w.localHidePassword : w.localShowPassword,
              _showPassword ? Icons.visibility_off : Icons.visibility, () => setState(() => _showPassword = !_showPassword)),
          _icon('copy-password', w.localCopyPassword, Icons.copy, () => _copy(pw, w.localCopiedPassword)),
          _icon('edit-password', w.localChangePassword, Icons.edit, () => _editPassword(pw)),
        ]));
  }

  /// Everything another device needs to add this one, in one line to paste (connect-string spec §4).
  Widget _connectRow() => Padding(
        padding: const EdgeInsets.only(left: 72, bottom: 2),
        child: Align(
          alignment: Alignment.centerLeft,
          child: RappButton.secondary(key: const Key('copy-connect'), label: context.pagesWords.localCopyConnect, onPressed: _copyConnect),
        ),
      );

  Future<void> _copyConnect() async =>
      _say(await copyConnectString(m, words: context.pagesWords, common: context.commonWords));

  /// The connect string as a QR code, fetched on each press like 复制连接串 and held by the dialog alone.
  Future<void> _showQr() async {
    final String? text;
    try {
      text = await m.connectString();
    } catch (e) {
      return _sayFailed(e);
    }
    if (!mounted) return;
    if (text == null) return _say(context.pagesWords.renameUpgradeService);
    if (mounted) await showConnectQr(context, text);
  }

  /// 名称 and its 改名 pencil, grey with the reason under it while the center cannot take a name.
  List<Widget> _nameRows(ServiceStatus st) {
    final names = widget.names;
    final w = context.pagesWords;
    if (names == null) return [_row(w.localName, st.name)];
    final blocked = renameBlocked(names, st.id, w);
    return [
      _row(w.localName, st.name, trailing: RenameEntry(blocked: blocked, onPressed: () => _rename(names, st))),
      renameWhy(context, blocked),
    ];
  }

  Future<void> _rename(DeviceNames names, ServiceStatus st) async {
    final id = st.id;
    if (id == null) return;
    final w = context.pagesWords;
    final name = await askDeviceName(context, st.name);
    if (name == null || name == st.name) return;
    final said = await renameDevice(names, id, name, w: w, (n) async {
      final r = await m.setName(n);
      return r == null ? w.renameUpgradeService : (r ? null : w.renameFailed);
    });
    if (said != null) _say(said);
  }

  Future<void> _editPassword(String current) async {
    final pw = TextEditingController(text: current);
    final w = context.pagesWords;
    final ok = await _dialog(w.localChangePassword, [
      TextField(controller: pw, autofocus: true, decoration: InputDecoration(labelText: w.localNewPassword)),
      Padding(
        padding: const EdgeInsets.only(top: 8),
        child: Text(w.localPasswordNote,
            style: TextStyle(color: RappTokens.of(context).muted)),
      ),
    ]);
    if (ok != true || pw.text.isEmpty) return;
    try {
      await m.setPassword(pw.text);
      _say(w.localSaved);
    } catch (e) {
      // Saved anyway: the new password is in effect, only the logged-in list on disk kept its old entries.
      if (passwordSavedAnyway(e)) return _say(w.localPasswordSavedAnyway);
      _sayFailed(e);
    }
  }

  String _relayState(ServiceStatus st) {
    final w = context.pagesWords;
    if (st.relayAddr == null) return w.localNotSet;
    return switch (st.relay) {
      'connected' => w.localRelayConnected,
      // Retrying after a failure: say why, or a relay that keeps failing reads 连接中 forever.
      'connecting' => st.relayError == null ? w.localRelayConnecting : w.localRelayConnectingWhy(disconnectWord(st.relayError)),
      'error' => w.localRelayError(disconnectWord(st.relayError ?? '')),
      _ => w.localNotSet,
    };
  }

  Widget _relayRow(ServiceStatus st) => _row(context.pagesWords.localRelay, st.relayAddr == null ? _relayState(st) : '${st.relayAddr}',
      trailing: _icon('edit-relay', context.pagesWords.localChangeRelay, Icons.edit, () => _editRelay(st)));

  Widget? _stateRow(ServiceStatus st) {
    if (st.relayAddr == null) return null;
    if (st.relay == 'connected') _newKeySaved = false;
    final changed = st.relayError == 'key changed';
    final bad = st.relayError == 'bad key';
    final w = context.pagesWords;
    if (!changed && !bad) return _row(w.localStatus, _relayState(st));
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      // Bull draws it as the error it is (✕, a frame); the ⚠ in the words stays for the other themes.
      if (changed && RappTokens.of(context).alertShapes)
        _row(w.localStatus, '', body: alertText(context, w.localKeyChanged, kind: AlertKind.fault, key: const Key('relay-key-changed')))
      else if (changed)
        _row(w.localStatus, '⚠ ${w.localKeyChanged}', color: Theme.of(context).colorScheme.error)
      else
        _row(w.localStatus, bad && _newKeySaved ? w.localNewKeyBad : _relayState(st)),
      if (changed)
        Padding(
          padding: const EdgeInsets.only(left: 72, top: 2),
          child: Text(w.localKeyChangedNote),
        ),
      Padding(
        padding: const EdgeInsets.only(left: 72),
        child: Align(
            alignment: Alignment.centerLeft,
            child: RappButton.primary(
                key: const Key('enter-new-key'), label: w.localEnterNewKey, onPressed: () => _enterNewKey(st))),
      ),
    ]);
  }

  Future<void> _pasteInto(TextEditingController c) async {
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    if (text == null || text.isEmpty) return;
    c.value = TextEditingValue(text: text, selection: TextSelection.collapsed(offset: text.length));
  }

  Widget _pasteButton(String key, TextEditingController c) => IconButton(
      key: Key(key),
      tooltip: context.pagesWords.localPaste,
      icon: Icon(Icons.content_paste, size: 18, color: RappTokens.of(context).muted),
      onPressed: () => _pasteInto(c));

  Future<void> _enterNewKey(ServiceStatus st) async {
    final key = TextEditingController();
    final w = context.pagesWords;
    final cancel = context.commonWords.cancel;
    final error = ValueNotifier<String?>(null);
    await showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        title: Text(w.localEnterNewKey),
        content: Column(mainAxisSize: MainAxisSize.min, children: [
          SecureTextField(
              controller: key,
              autofocus: true,
              decoration: InputDecoration(labelText: 'key', suffixIcon: _pasteButton('paste-new-key', key))),
          ValueListenableBuilder<String?>(
            valueListenable: error,
            builder: (_, e, _) => e == null
                ? const SizedBox.shrink()
                : Padding(padding: const EdgeInsets.only(top: 8), child: alertText(ctx, e, kind: AlertKind.fault)),
          ),
        ]),
        actions: [
          RappButton.quiet(label: cancel, onPressed: () => Navigator.pop(ctx)),
          RappButton.primary(
            label: w.localSave,
            onPressed: () async {
              try {
                await m.setRelay(st.relayAddr ?? '', key.text.trim());
                if (mounted) {
                  setState(() {
                    _shownKey = null;
                    _newKeySaved = true;
                  });
                }
                if (ctx.mounted) Navigator.pop(ctx);
              } catch (e) {
                error.value = disconnectWord('$e');
              }
            },
          ),
        ],
      ),
    );
    // The dialog is still fading out here; dispose once its fields are gone.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      key.dispose();
      error.dispose();
    });
  }

  Widget _keyRow(ServiceStatus st) {
    final key = _shownKey;
    final w = context.pagesWords;
    return _row('key', key ?? (st.hasKey ? keyMask : w.localNotSet),
        selectable: key != null,
        trailing: st.hasKey
            ? Row(mainAxisSize: MainAxisSize.min, children: [
                RappButton.quiet(key: const Key('key-reveal'), label: key == null ? w.localShow : w.localHide, onPressed: key == null ? _revealKey : _hideKey),
                if (key != null) _icon('copy-key', w.localCopyKey, Icons.copy, () => _copy(key, w.localCopiedKey)),
              ])
            : null);
  }

  Future<void> _revealKey() async {
    try {
      final k = await m.showKey();
      if (mounted) setState(() => _shownKey = k);
    } catch (e) {
      _sayFailed(e);
    }
  }

  void _hideKey() => setState(() => _shownKey = null);

  Future<void> _editRelay(ServiceStatus st) async {
    final addr = TextEditingController(text: st.relayAddr ?? '');
    // Prefill with the saved key (still hidden on screen) so saving an address change keeps it.
    var current = _shownKey ?? '';
    if (current.isEmpty && st.hasKey) {
      try {
        current = await m.showKey();
      } catch (e) {
        _sayFailed(e);
        return;
      }
    }
    if (!mounted) return;
    final w = context.pagesWords;
    final cancel = context.commonWords.cancel;
    final key = TextEditingController(text: current);
    final error = ValueNotifier<String?>(null);
    await showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (ctx) => AlertDialog(
        title: Text(w.localChangeRelay),
        content: Column(mainAxisSize: MainAxisSize.min, children: [
          TextField(
              controller: addr,
              autofocus: true,
              decoration: InputDecoration(labelText: w.localRelayAddress, suffixIcon: _pasteButton('paste-relay-addr', addr))),
          SecureTextField(
              controller: key,
              decoration: InputDecoration(labelText: 'key', suffixIcon: _pasteButton('paste-relay-key', key))),
          ValueListenableBuilder<String?>(
            valueListenable: error,
            builder: (_, e, _) =>
                e == null ? const SizedBox.shrink() : Padding(padding: const EdgeInsets.only(top: 8), child: alertText(ctx, e, kind: AlertKind.fault)),
          ),
        ]),
        actions: [
          RappButton.quiet(label: cancel, onPressed: () => Navigator.pop(ctx)),
          RappButton.primary(
            label: w.localSave,
            onPressed: () async {
              try {
                await m.setRelay(addr.text.trim(), key.text.trim());
                if (mounted) {
                  setState(() {
                    _shownKey = null;
                    _newKeySaved = false;
                  });
                }
                if (ctx.mounted) Navigator.pop(ctx);
              } catch (e) {
                error.value = disconnectWord('$e');
              }
            },
          ),
        ],
      ),
    );
    addr.dispose();
    key.dispose();
    error.dispose();
  }

  Future<bool?> _dialog(String title, List<Widget> fields) => showDialog<bool>(
        context: context,
        animationStyle: popupMotion(context),
        builder: (ctx) => AlertDialog(
          title: Text(title),
          content: Column(mainAxisSize: MainAxisSize.min, children: fields),
          actions: [
            RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(ctx, false)),
            RappButton.primary(label: context.pagesWords.localSave, onPressed: () => Navigator.pop(ctx, true)),
          ],
        ),
      );

  Widget _row(String label, String value, {Widget? trailing, bool selectable = true, Color? color, Widget? body}) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(children: [
          SizedBox(width: 72, child: Text(label, style: TextStyle(color: RappTokens.of(context).eink ? RappTokens.of(context).muted : Colors.grey))),
          Expanded(
              child: body ?? (selectable
                  ? SelectableText(value, style: color == null ? null : TextStyle(color: color))
                  : Text(value, style: color == null ? null : TextStyle(color: color)))),
          ?trailing,
        ]),
      );

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([m, _resetFailed, ?widget.names]),
      builder: (context, _) {
        final st = m.status;
        final w = context.pagesWords;
        final buttons = Wrap(spacing: 8, children: [
          for (final (a, label) in [
            (ServiceAction.start, w.localStart),
            (ServiceAction.stop, w.localStop),
            (ServiceAction.restart, w.localRestart),
          ])
            RappButton.secondary(label: label, onPressed: _busy ? null : () => _control(a)),
        ]);
        return Column(children: [
        SectionCard(title: w.localTitle, children: [
          IdChangedNotice(localDir: widget.data.localDir),
          // The service's state and its 启动 / 停止 / 重启 come first: they decide whether the rest means anything.
          _row(w.localService, st == null ? w.localServiceDown(m.error ?? w.localRelayConnecting) : w.localServiceUp),
          Padding(padding: const EdgeInsets.only(top: 4, bottom: 8), child: buttons),
          if (_platform == TargetPlatform.macOS && _consoleUsers >= 2)
            Padding(
              padding: const EdgeInsets.only(left: 72, bottom: 2),
              child: Text(w.localMultiAccount, style: TextStyle(color: RappTokens.of(context).accent)),
            ),
          if (st != null) ...[
            for (final line in systemCheckLines(st.systemChecks, w))
              Padding(
                padding: const EdgeInsets.only(left: 72, bottom: 2),
                child: Text(line, style: TextStyle(color: RappTokens.of(context).accent)),
              ),
            ..._idRows(st),
            ..._nameRows(st),
            _passwordRow(st.password),
            _connectRow(),
            if (st.pairedUnreadable)
              Padding(
                padding: const EdgeInsets.only(left: 72, bottom: 2),
                child: Text(w.localPairedUnreadable, style: TextStyle(color: RappTokens.of(context).accent)),
              ),
            _relayRow(st),
            ?_stateRow(st),
            _keyRow(st),
            if (_platform == TargetPlatform.macOS)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  SizedBox(
                      width: 72,
                      child: Padding(
                          padding: const EdgeInsets.only(top: 4), child: Text(w.localPermissions, style: TextStyle(color: RappTokens.of(context).eink ? RappTokens.of(context).muted : Colors.grey)))),
                  Expanded(
                    child: PermissionsPanel(
                      permissions: permissionsOf(st),
                      onOpenSettings: _openSettings,
                      onReset: _resetPermissions,
                      accessibilityResetFailed: _resetFailed.value,
                    ),
                  ),
                ]),
              ),
            if (_platform == TargetPlatform.macOS ||
                _platform == TargetPlatform.linux ||
                (_platform == TargetPlatform.windows && st.resident == 'system'))
              _autoLockRow(st),
            // An old service says no `awake`: no row.
            if (st.awake != null &&
                (_platform == TargetPlatform.macOS ||
                    _platform == TargetPlatform.linux ||
                    _platform == TargetPlatform.windows))
              _awakeRow(st),
            if (_platform == TargetPlatform.linux && st.capabilities?['desktop'] == true)
              _row(w.localDesktop, st.desktopError ?? (st.screenRecording && st.accessibility ? w.localDesktopReady : w.localNoDesktop)),
            if (_platform == TargetPlatform.linux)
              LinuxFirewallSection(port: st.port, localAddresses: localFirewallAddresses(st.lanIds), check: widget.firewallCheck),
            if (_platform == TargetPlatform.windows) ...[
              _row(w.localResident, st.resident == 'system' ? w.localResidentSystem : w.localResidentUser),
              _row(
                w.localDisplay,
                st.desktopError != null
                    ? windowsReasonText(st.desktopError!)
                    : (st.screenRecording ? w.localDisplayOn : w.localNoDisplay),
              ),
            ],
            if (_platform != TargetPlatform.macOS &&
                _platform != TargetPlatform.linux &&
                _platform != TargetPlatform.windows)
              _row(w.localPermissions,
                  w.localPermissionMarks(st.screenRecording ? '✓' : '✗', st.accessibility ? '✓' : '✗')),
            _row(w.localSessions, w.localSessionsOpen(st.sessions.length)),
          ],
          if (_platform == TargetPlatform.linux) ...[
            Text(switch ((st?.capabilities?['desktop'] == true, st?.capabilities?['terminal'] == true)) {
              _ when st?.capabilities == null => w.localCapsUnknown,
              (true, true) => w.localCapsDesktopTerminal,
              (true, false) => w.localCapsDesktop,
              (false, true) => w.localCapsTerminal,
              (false, false) => w.localCapsPorts,
            }),
          ],
        ]),
        ]);
      },
    );
  }
}
