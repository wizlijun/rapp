/// The devices page: every device with its sessions and favourites, one column (V1b Task 7).
library;

import 'package:flutter/material.dart';

import '../hub_client.dart' show HubHost;
import '../ui/add_device_form.dart';
import '../ui/card_menu.dart' show cardActed;
import '../ui/ai_usage_card.dart' show aiUsageCardOf;
import '../ui/device_os.dart';
import '../ui/lamp.dart';
import '../ui/lifecycle.dart' show Drop, disconnectWord, dropOf, needsPassword;
import '../ui/main_state.dart';
import '../ui/no_lock_toggle.dart';
import '../ui/os_mark.dart';
import '../ui/password_prompt.dart' show enterDevicePassword;
import '../ui/term_restore_dialog.dart' show showTermRestore;
import '../ui/term_clean.dart' show cleanTermsOf;
import '../ui/controls.dart' show RappButton;
import '../ui/overview_model.dart';
import '../ui/pinned_cards.dart';
import '../ui/session_block.dart';
import '../ui/session_model.dart';
import '../ui/terms_entry.dart' show termsEntry, termsEntryName;
import '../ui/tokens.dart';
import '../ui/workspace_store.dart' show AppRef;
import 'enter_when_open.dart';
import 'phone_nav.dart';
import 'widgets.dart';
import '../l10n/words.dart';
import '../view/docs_list.dart' show listsDocuments, openDocumentsPage;

class DeviceList extends StatefulWidget {
  const DeviceList({super.key, required this.state, required this.nav, this.takesAsks = true});
  final MainState state;
  final PhoneNav nav;

  /// Opens its add form on [MainState.askAddDevice]; the copy on home leaves that to the 设备 page.
  final bool takesAsks;

  @override
  State<DeviceList> createState() => _DeviceListState();
}

class _DeviceListState extends State<DeviceList> {
  bool _adding = false;

  /// 重新添加 of a device whose ID is gone: what its add form starts with.
  String? _readd;
  late EnterWhenOpen _enter = EnterWhenOpen(widget.state, widget.nav);

  @override
  void initState() {
    super.initState();
    if (widget.takesAsks) {
      _adding = widget.state.takeAddDeviceAsk();
      widget.state.addListener(_onAsk);
    }
  }

  /// 添加设备 on the 还没有设备 card while this list is already up.
  void _onAsk() {
    if (widget.takesAsks && widget.state.addDeviceAsked && mounted) setState(() => _adding = widget.state.takeAddDeviceAsk());
  }

  @override
  void didUpdateWidget(DeviceList old) {
    super.didUpdateWidget(old);
    if (old.state != widget.state || old.nav != widget.nav) {
      _enter.dispose();
      _enter = EnterWhenOpen(widget.state, widget.nav);
    }
  }

  @override
  void dispose() {
    widget.state.removeListener(_onAsk);
    _enter.dispose();
    super.dispose();
  }

  /// What 重新添加 of [id] fills in: the bare ID with a relay, else ID@ its last LAN address (the hub's syntax).
  String _readdId(String id) {
    final lan = [for (final h in widget.state.hub?.hosts ?? const <HubHost>[]) if (h.id == id) ...h.lan];
    return widget.state.relaySet || lan.isEmpty ? id : '$id@${lan.first}';
  }

  /// [id]'s 终端 entry.
  static AppRef _termsOf(String id) => AppRef(id, termsEntry, termsEntryName);

  void _tap(SessionEntry e) {
    if (e.sid == null && e.standby != null) {
      _enter.arm(device: e.id, key: e.key, stopped: e.standby == Standby.stopped);
    } else {
      _enter.cancel();
      cardActed();
      widget.nav.enter(e.key);
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = widget.state;
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final cols = deviceColumns(
          hosts: state.hub?.hosts ?? const [],
          probes: state.probes,
          folded: state.prefs.foldedDevices,
          relayCut: state.relayCut,
          entries: state.listed,
          name: state.deviceName,
          localVersion: state.hub?.version,
          localOs: state.localOs,
        ).where((c) => c.id != null);
        // ★ first on each device, in ★ order (SF-261213-21): open (here, 别处开着, labelled) its session's card,
        // else its 常用 card. The page lists no other 别处开着 card.
        final away = state.elsewhereEntries;
        final awayKeys = {for (final e in away) e.key};
        ({List<Pin> pins, List<SessionEntry> rest}) pinsOf(DeviceColumn c) {
          final p = pinFavorites([for (final f in state.favorites) if (f.device == c.id) f],
              [...c.entries, for (final e in away) if (e.id == c.id) e]);
          return (pins: p.pins, rest: [for (final e in p.rest) if (!awayKeys.contains(e.key)) e]);
        }
        // 不锁屏 sits on the computer's 桌面 card, and only there.
        Widget? noLock(DeviceColumn c, String app) => noLockFor(app,
            id: c.id!,
            load: state.columnLoad(c.id, offline: c.offline),
            mac: c.os == DeviceOs.macos,
            onSet: (on) => state.setNoLock(c.id, on),
            say: state.say);
        return ListView(
          padding: const EdgeInsets.symmetric(horizontal: 16),
          children: [
            for (final c in cols)
              if (pinsOf(c) case (:final pins, :final rest)) ...[
              Container(
                constraints: const BoxConstraints(minHeight: phoneTap),
                child: Row(children: [
                  OsMark(c.os, key: Key('phone-os-${c.id}')),
                  const SizedBox(width: 6),
                  StatusLamp(c.lamp),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(c.name,
                        style: style?.copyWith(color: c.offline ? t.muted : t.text, fontWeight: FontWeight.w600)),
                  ),
                  // The relay keeps it away (service-down spec §3.5): said in words, not only by the lamp.
                  // Revoked on the relay (security patrol P4): said in words, as 中继连不上 is.
                  if (state.deviceRevoked(c.id!))
                    Text(revokedWord, key: Key('phone-revoked-${c.id}'), style: style?.copyWith(color: t.muted))
                  else if (c.relayCut)
                    Text(relayCutWord, key: Key('phone-relay-cut-${c.id}'), style: style?.copyWith(color: t.muted)),
                  // 清理 (term-clean spec §7.1): only where the device can.
                  if (!c.offline && state.canClean(c.id!))
                    RappButton.quiet(
                      key: Key('phone-device-clean-${c.id}'),
                      label: context.uiMWords.cleanButton,
                      semanticLabel: context.uiMWords.cleanMenu,
                      onPressed: () => cleanTermsOf(context, state, c.id!),
                    ),
                ]),
              ),
              // Folded on 全景 (the pad form; the phone form has no fold): left alone here too, and opened from here.
              if (state.deviceFolded(c.id!))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    Text(MainState.foldedWords, key: Key('phone-folded-${c.id}'), style: style?.copyWith(color: t.muted)),
                    const SizedBox(height: 8),
                    PhoneButton(
                      key: Key('phone-folded-reconnect-${c.id}'),
                      label: context.phoneWords.widgetsReconnect,
                      onPressed: state.hubUsable ? () => state.reconnectDevice(c.id!) : null,
                    ),
                  ]),
                ),
              // The phone has no menu of a device: what its programs handed over for good (live documents step 2 spec §5.3).
              if (!state.deviceFolded(c.id!) && listsDocuments(state, c.id!))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: PhoneButton(
                    key: Key('phone-documents-${c.id}'),
                    label: context.phoneWords.docListTitle,
                    onPressed: () => openDocumentsPage(context, state, c.id!),
                  ),
                ),
              // AI 用量 (device-tokens §11.1): the same two lines; its detail is a page of its own.
              if (state.aiUsageOf(c.id) != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: aiUsageCardOf(context, state, c.id, fullScreen: true),
                ),
              if (c.offline && needsPassword(state.probes[c.id]?.error))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    Text(disconnectWord(state.probes[c.id]?.error),
                        key: Key('phone-device-reason-${c.id}'), style: style?.copyWith(color: t.muted)),
                    const SizedBox(height: 8),
                    PhoneButton(
                      key: const Key('enter-password'),
                      label: context.phoneWords.widgetsEnterPassword,
                      onPressed: enterDevicePassword(context, state, c.id!),
                    ),
                  ]),
                ),
              // 编号不在了 (security patrol spec §7.3.3): the hub knows the relay knew this ID and does not any more.
              if (dropOf(state.probes[c.id]?.error) == Drop.idGone)
                Padding(
                  key: Key('phone-id-gone-${c.id}'),
                  padding: const EdgeInsets.only(bottom: 12),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    Text(context.pagesWords.devicesIdGone, style: style?.copyWith(color: t.muted)),
                    const SizedBox(height: 8),
                    PhoneButton(
                      key: Key('phone-id-gone-remove-${c.id}'),
                      label: context.pagesWords.devicesIdGoneRemove,
                      onPressed: state.hubUsable ? () => state.removeDevice(c.id!) : null,
                    ),
                    const SizedBox(height: 8),
                    PhoneButton(
                      key: Key('phone-id-gone-readd-${c.id}'),
                      label: context.pagesWords.devicesIdGoneReadd,
                      onPressed: state.hub == null ? null : () => setState(() {
                                _adding = true;
                                _readd = _readdId(c.id!);
                              }),
                    ),
                  ]),
                ),
              if (state.firstTermLine(c.id!) case final words?) ...[
                Padding(
                  key: Key('phone-first-term-${c.id}'),
                  padding: const EdgeInsets.only(bottom: 8),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(context.phoneWords.devicesFirstTerminal, style: style?.copyWith(color: t.text, fontWeight: FontWeight.w600)),
                    Text(words, style: style?.copyWith(color: t.muted)),
                  ]),
                ),
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    // The 终端 card the pad's overview has on every device (the phone's list has none): the ★ one when
                    // 终端 is a 常用 here, with its menu; else the default card, a tap and nothing else.
                    child: switch (state.isFavorite(c.id!, termsEntry)) {
                      final starred => FavoriteBlock(
                          state: starred ? state : null,
                          role: starred ? context.phoneWords.devicesFavorite : '',
                          favorite: _termsOf(c.id!),
                          label: state.labelOf(_termsOf(c.id!)),
                          verb: state.favoriteVerb(_termsOf(c.id!)),
                          onTap: state.hubUsable && !c.offline
                              ? () => state.favoriteAction(_termsOf(c.id!)) == FavoriteAction.restore
                                  ? showTermRestore(context, state, c.id!)
                                  : state.openFavorite(_termsOf(c.id!))
                              : null,
                          keyPrefix: 'phone-first-term-card',
                          lead: true,
                        ),
                    },
                  ),
                ),
              ],
              for (final (favorite: f, :entry) in pins)
                if (!(entry == null && f.bundle == termsEntry && state.firstTermLine(c.id!) != null))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    child: switch (entry) {
                      final e? => SessionBlock(
                          state: state, entry: e, onTap: () => _tap(e), grow: true, middle: noLock(c, e.app)),
                      null => FavoriteBlock(
                          state: state,
                          favorite: f,
                          label: state.labelOf(f),
                          verb: state.favoriteVerb(f),
                          onTap: state.hubUsable && !c.offline
                              ? () => state.favoriteAction(f) == FavoriteAction.restore
                                  ? showTermRestore(context, state, f.device)
                                  : state.openFavorite(f)
                              : null,
                          middle: noLock(c, f.bundle),
                        ),
                    },
                  ),
                ),
              for (final (entry: e, :depth, :by) in nestEntries(state, rest))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    child: SessionBlock(
                        state: state,
                        entry: e,
                        onTap: () => _tap(e),
                        grow: true,
                        middle: noLock(c, e.app),
                        depth: depth,
                        by: by),
                  ),
                ),
            ],
            PhoneButton(
                label: context.phoneWords.devicesAdd,
                onPressed: state.hub == null ? null : () => setState(() {
                      _adding = !_adding;
                      _readd = null;
                    })),
            if (_adding && state.hub != null)
              Padding(
                padding: const EdgeInsets.only(top: 12),
                child: AddDeviceForm(
                  key: ValueKey(_readd),
                  initialId: _readd,
                  hub: state.hub!,
                  enabled: state.hubUsable,
                  relaySet: state.relaySet,
                  onAdded: (id) {
                    setState(() {
                      _adding = false;
                      _readd = null;
                    });
                    state.selectDevice(id);
                    state.probe(id);
                  },
                ),
              ),
            const SizedBox(height: 16),
          ],
        );
      },
    );
  }
}

class DevicesPage extends StatelessWidget {
  const DevicesPage({super.key, required this.state, required this.nav});
  final MainState state;
  final PhoneNav nav;

  @override
  Widget build(BuildContext context) =>
      PhonePage(title: context.phoneWords.devicesTitle, onBack: nav.home, child: DeviceList(state: state, nav: nav));
}
