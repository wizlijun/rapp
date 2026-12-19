// 本机 on iOS (spec §6): the relay, the key (masked), this device's name, the data it keeps, the version and
// 屏幕常亮. No password, permissions, service, updates or auto-lock: an iPad only reaches other machines.
import 'dart:io';
import 'dart:isolate';

import 'package:flutter/material.dart';

import '../data_dir.dart' show saveDeviceName, savedDeviceName;
import '../hub_client.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../paths.dart';
import '../ui/access_setup.dart';
import '../ui/controls.dart';
import '../ui/prefs.dart';
import '../ui/resources_state.dart' show sizeText;
import '../ui/tokens.dart' show RappTokens, controlGapOf;
import '../state/device_names.dart';
import 'local_section.dart' show keyMask;
import 'rename_device.dart';
import 'section_card.dart';
import '../ui/say_bar.dart';

/// Bytes of every file under [dir] (links not followed); 0 when it is missing or unreadable. Sync: run it off the
/// UI isolate ([dirBytesOffThread]).
int dirBytes(String dir) {
  var n = 0;
  try {
    for (final e in Directory(dir).listSync(recursive: true, followLinks: false)) {
      if (e is File) {
        try {
          n += e.lengthSync();
        } catch (_) {}
      }
    }
  } catch (_) {}
  return n;
}

Future<int> dirBytesOffThread(String dir) => Isolate.run(() => dirBytes(dir));

class IosLocalSection extends StatefulWidget {
  const IosLocalSection({
    super.key,
    required this.hub,
    required this.prefs,
    required this.onPrefs,
    required this.data,
    this.names,
    this.version,
  });
  final HubClient hub;
  final UiPrefs prefs;

  /// [prefs] changed: save them.
  final VoidCallback onPrefs;

  /// The data root; 数据用量 is its `files/`.
  final DataDir data;

  /// The center's device names: 改名 goes through it (device-name spec §6.1). Null: no 改名 entry.
  final DeviceNames? names;

  /// The app's version; null asks `rapp/ios`.
  final Future<String> Function()? version;

  @override
  State<IosLocalSection> createState() => _IosLocalSectionState();
}

class _IosLocalSectionState extends State<IosLocalSection> {
  bool _showTail = false;
  int? _bytes;
  String? _version;

  @override
  void initState() {
    super.initState();
    widget.hub.addListener(_onHub);
    widget.names?.addListener(_onNames);
    if (widget.hub.lastAccess == null) widget.hub.access().catchError((_) => const HubAccess(null, false, ''));
    dirBytesOffThread(widget.data.filesDir).then((n) {
      if (mounted) setState(() => _bytes = n);
    });
    (widget.version ?? mobileChannel.version)().then((v) {
      if (mounted) setState(() => _version = v);
    }, onError: (_) {});
  }

  @override
  void dispose() {
    widget.hub.removeListener(_onHub);
    widget.names?.removeListener(_onNames);
    super.dispose();
  }

  HubAccess? _seen;

  /// The hub notifies on every line; rebuild only when the access state changed.
  void _onHub() {
    final a = widget.hub.lastAccess;
    if (a != _seen && mounted) setState(() => _seen = a);
  }

  void _onNames() {
    if (mounted) setState(() {});
  }

  /// The name this device goes by: the one the person gave it (`service.json`), else the hub's.
  String _name(HubAccess? a) => savedDeviceName(widget.data.localDir) ?? a?.name ?? '';

  Future<void> _rename(DeviceNames names, String id, String current) async {
    final w = context.pagesWords;
    final name = await askDeviceName(context, current);
    if (name == null || name == current) return;
    final said = await renameDevice(names, id, name, w: w, (n) async {
      try {
        saveDeviceName(widget.data.localDir, n);
      } catch (_) {
        return w.renameFailed;
      }
      // Kept in service.json: a hub that missed it takes it at its next start.
      try {
        await widget.hub.setName(n);
        await widget.hub.access();
      } catch (_) {}
      return null;
    });
    if (mounted) setState(() {});
    if (said != null && mounted) sayBar(ScaffoldMessenger.of(context), said);
  }

  List<Widget> _nameRows(HubAccess? a) {
    final names = widget.names;
    final name = _name(a);
    final w = context.pagesWords;
    if (names == null) return [_row(w.iosLocalName, Text(name))];
    final id = names.selfId;
    final blocked = renameBlocked(names, id, w);
    return [
      _row(w.iosLocalName, Text(name), trailing: RenameEntry(blocked: blocked, onPressed: () => _rename(names, id!, name))),
      renameWhy(context, blocked),
    ];
  }

  void _setKeepAwake(bool on) {
    setState(() => widget.prefs.keepAwake = on);
    widget.onPrefs();
  }

  Future<void> _editAccess() => openAccessPage(context, widget.hub);

  Widget _row(String label, Widget value, {Widget? trailing}) => ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 48),
        child: Row(children: [
          SizedBox(width: 72, child: Text(label, style: TextStyle(color: RappTokens.of(context).eink ? RappTokens.of(context).muted : Colors.grey))),
          Expanded(child: value),
          ?trailing,
        ]),
      );

  Widget _keyRow(HubAccess? a) {
    final w = context.pagesWords;
    if (a == null || !a.hasKey) return _row('key', Text(w.localNotSet, key: const Key('ios-key-value')));
    final tail = widget.hub.keyTail;
    return _row(
      'key',
      Text(_showTail && tail != null ? '$keyMask$tail' : keyMask, key: const Key('ios-key-value')),
      // The key is not kept here: only the last 4 of one typed in this run can be shown.
      trailing: tail == null
          ? null
          : RappButton.quiet(
              key: const Key('ios-key-reveal'),
              label: _showTail ? w.localHide : w.localShow,
              onPressed: () => setState(() => _showTail = !_showTail),
            ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final a = widget.hub.lastAccess;
    final bytes = _bytes;
    final w = context.pagesWords;
    return SectionCard(title: w.localTitle, children: [
      IdChangedNotice(localDir: widget.data.localDir, reopen: true),
      _row(w.localRelayAddress, SelectableText(a?.relay ?? w.localNotSet)),
      _keyRow(a),
      ..._nameRows(a),
      _row(w.iosLocalDataUsage, Text(bytes == null ? w.iosLocalCounting : sizeText(bytes))),
      _row(w.iosLocalVersion, Text(_version ?? '')),
      // Bounded, so the switch stays near its label.
      Align(
        alignment: Alignment.centerLeft,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 320),
          child: RappSwitchRow(
            switchKey: const Key('keep-awake-switch'),
            label: w.iosLocalKeepAwake,
            note: w.iosLocalKeepAwakeNote,
            value: widget.prefs.keepAwake,
            onChanged: _setKeepAwake,
          ),
        ),
      ),
      SizedBox(height: controlGapOf(context)),
      Align(
        alignment: Alignment.centerLeft,
        child: RappButton.secondary(
          key: const Key('edit-access'),
          label: widget.hub.lastAccess?.hasKey == true ? w.iosLocalChangeAccess : w.iosLocalSetUpAccess,
          onPressed: _editAccess,
        ),
      ),
    ]);
  }
}
