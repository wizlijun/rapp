// 改名 (device-name spec §6.1): this device renames itself, in the center service first, then here; and the note
// that its device number was changed (§4.4). Shared by 本机 on the computer and on the phone or pad.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';

import '../data_dir.dart' show isValidDeviceId;
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../state/device_names.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import '../ui/popup_motion.dart';

/// The Chinese words: what callers without a [PagesL10n] get (the fallback, like words.dart without the delegates).
final PagesL10n zhPagesWords = lookupPagesL10n(const Locale('zh'));

// The Chinese words by their old names, for callers and tests that compare against them; widgets here read
// context.pagesWords.
final nameRuleText = zhPagesWords.renameNameRule;
final renameFailedText = zhPagesWords.renameFailed;
final upgradeServiceText = zhPagesWords.renameUpgradeService;
final noCenterText = zhPagesWords.renameNoCenter;
final oldCenterText = zhPagesWords.renameOldCenter;
final reopenText = zhPagesWords.renameReopen;

/// Why the entry is grey now: null when this device can be renamed ([names] follows a center with `devices` and
/// [id] is known), '' when only the id is missing. In [w]'s words (Chinese without it).
String? renameBlocked(DeviceNames names, String? id, [PagesL10n? w]) {
  final words = w ?? zhPagesWords;
  if (!names.available) return names.tooOld ? words.renameOldCenter : words.renameNoCenter;
  return id == null || id.isEmpty ? '' : null;
}

/// The 改名 pencil, grey while [blocked] is not null, and the reason under it.
class RenameEntry extends StatelessWidget {
  const RenameEntry({super.key, required this.blocked, required this.onPressed});
  final String? blocked;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final on = blocked == null;
    return IconButton(
      key: const Key('edit-name'),
      tooltip: context.pagesWords.renameAction,
      icon: Icon(Icons.edit, size: 20, color: on ? t.text : t.fade(t.muted, 0.5)),
      onPressed: on ? onPressed : null,
    );
  }
}

/// The line under the name row saying why the entry is grey; nothing when it is not.
Widget renameWhy(BuildContext context, String? blocked) {
  if (blocked == null || blocked.isEmpty) return const SizedBox.shrink();
  return Padding(
    padding: const EdgeInsets.only(left: 72, bottom: 2),
    child: Text(blocked, key: const Key('rename-why'), style: TextStyle(color: RappTokens.of(context).muted)),
  );
}

/// Asks for the new name, starting from [current]. A name that does not pass [DeviceNames.clean] is told in the
/// box and the box stays. The cleaned name, or null when cancelled.
Future<String?> askDeviceName(BuildContext context, String current) =>
    showDialog<String>(context: context, animationStyle: popupMotion(context), builder: (_) => _NameBox(current));

/// The 改名 box. Owns its field's controller, so the controller lives as long as the field does, fade-out included.
class _NameBox extends StatefulWidget {
  const _NameBox(this.current);
  final String current;

  @override
  State<_NameBox> createState() => _NameBoxState();
}

class _NameBoxState extends State<_NameBox> {
  late final _field = TextEditingController(text: widget.current);
  String? _error;

  @override
  void dispose() {
    _field.dispose();
    super.dispose();
  }

  void _save() {
    final n = DeviceNames.clean(_field.text);
    if (n == null) {
      setState(() => _error = context.pagesWords.renameNameRule);
    } else {
      Navigator.pop(context, n);
    }
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(context.pagesWords.renameAction),
        content: TextField(
          key: const Key('name-field'),
          controller: _field,
          autofocus: true,
          decoration: InputDecoration(labelText: context.pagesWords.renameNewName, errorText: _error),
          onChanged: (_) {
            if (_error != null) setState(() => _error = null);
          },
          onSubmitted: (_) => _save(),
        ),
        actions: [
          RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(context)),
          RappButton.primary(label: context.pagesWords.localSave, onPressed: _save),
        ],
      );
}

/// Renames this device [id] to [name] (already cleaned): the center first; only when it took the name does [here]
/// keep it on this device (and say what went wrong, or null). Returns what to tell the person, in [w]'s words
/// (Chinese without it); null when done.
Future<String?> renameDevice(DeviceNames names, String id, String name, Future<String?> Function(String name) here,
    {PagesL10n? w}) async {
  if (!await names.putName(id, name)) return (w ?? zhPagesWords).renameFailed;
  return here(name);
}

/// The new device number from `<localDir>/id-changed.json`; null when there is no note (or it cannot be read).
String? idChangedTo(String localDir) {
  try {
    final v = jsonDecode(File('$localDir/id-changed.json').readAsStringSync());
    final to = v is Map ? v['to'] : null;
    return to is String && isValidDeviceId(to) ? to : null;
  } catch (_) {
    return null;
  }
}

/// 本机's note that this device took a new number because another device had it; 知道了 removes the note. [reopen]
/// (phone, pad) adds that the rest follows when the app is opened again.
class IdChangedNotice extends StatefulWidget {
  const IdChangedNotice({super.key, required this.localDir, this.reopen = false});
  final String localDir;
  final bool reopen;

  @override
  State<IdChangedNotice> createState() => _IdChangedNoticeState();
}

class _IdChangedNoticeState extends State<IdChangedNotice> {
  void _ok() {
    try {
      File('${widget.localDir}/id-changed.json').deleteSync();
    } catch (_) {}
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    // Read on every build: the service writes it while the page is open, and it is a few bytes.
    final to = idChangedTo(widget.localDir);
    if (to == null) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(w.renameIdChanged(to), style: TextStyle(color: t.accent)),
        if (widget.reopen) Text(w.renameReopen, style: TextStyle(color: t.muted)),
        Align(
          alignment: Alignment.centerLeft,
          child: RappButton.quiet(key: const Key('id-changed-ok'), label: w.renameGotIt, onPressed: _ok),
        ),
      ]),
    );
  }
}
