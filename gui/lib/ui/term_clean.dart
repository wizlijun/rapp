// 「清理」: closes a device's empty text terminals in one go (term-clean spec §7). The device is asked first, only to
// look; nothing found says so; else a list of each one and why it counts as empty, with 取消 (the default) and 关掉.
// Only what was listed is closed; one that is busy by then is left. The line at the foot says how many, with 撤销 for
// 5 seconds, which opens the closed ones again and puts the taken ones back in the restore list.
import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../service_client.dart' show ServiceException;
import '../l10n/ui_m/ui_m_l10n.dart' show UiML10n;
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'main_state.dart';
import 'popup_motion.dart';
import 'say_bar.dart';
import 'tokens.dart';

/// How long the line with 撤销 stays when nobody touches it (term-clean spec §7.2.5).
const cleanUndoFor = Duration(seconds: 5);

/// Where a 清理 of a device goes: this machine's own service for this machine, the hub for any other.
typedef CleanPath = ({
  Future<CleanResult> Function({bool dry, List<String> terms, List<String> keys}) clean,
  Future<CleanUndone> Function(List<String> keys) undo,
});

/// [deviceId]'s way to clean, or the words that say why there is none now (no service, no hub).
(CleanPath?, String) _pathOf(MainState state, String deviceId) {
  if (state.cleansHere(deviceId)) {
    final m = state.monitor!;
    return ((clean: m.termClean, undo: m.termCleanUndo), '');
  }
  final hub = state.hub;
  if (hub == null || !state.hubUsable) return (null, MainState.hubGoneWords);
  return (
    (
      clean: ({bool dry = false, List<String> terms = const [], List<String> keys = const []}) =>
          hub.cleanTerms(deviceId, dry: dry, terms: terms, keys: keys),
      undo: (List<String> keys) => hub.cleanUndo(deviceId, keys),
    ),
    ''
  );
}

/// 「清理」 of device [deviceId]: asks it, shows the list, closes on 关掉, and offers 撤销. This machine is asked
/// through its own service, any other device through the hub; the list and the line are the same. Says itself how
/// it went.
Future<void> cleanTermsOf(BuildContext context, MainState state, String deviceId) async {
  final messenger = ScaffoldMessenger.maybeOf(context);
  final nav = Navigator.maybeOf(context);
  final (path, why) = _pathOf(state, deviceId);
  if (path == null) {
    sayBar(messenger, why);
    return;
  }
  final CleanResult found;
  try {
    found = await path.clean(dry: true);
  } catch (e) {
    sayBar(messenger, cleanFailWords(e));
    return;
  }
  if (found.none) {
    sayBar(messenger, uiMNow.cleanNone);
    return;
  }
  final at = context.mounted ? context : nav?.context;
  if (at == null || !at.mounted) return;
  final ok = await showDialog<bool>(
    context: at,
    animationStyle: popupMotion(at),
    builder: (_) => CleanDialog(found: [...found.terms, ...found.saved]),
  );
  if (ok != true) return;
  final CleanResult done;
  try {
    done = await path.clean(terms: [for (final f in found.terms) f.id], keys: [for (final f in found.saved) f.key]);
  } catch (e) {
    sayBar(messenger, cleanFailWords(e), replace: true);
    return;
  }
  final w = uiMNow;
  final keys = done.doneKeys;
  final words = [
    if (keys.isNotEmpty || done.skipped.isEmpty) w.cleanDone(keys.length),
    if (done.skipped.isNotEmpty) w.cleanSkipped(done.skipped.length),
  ].join(' · ');
  sayBar(
    messenger,
    words,
    replace: true,
    buttonFor: cleanUndoFor,
    action: keys.isEmpty
        ? null
        : SnackBarAction(
            key: const Key('clean-undo'),
            label: w.cleanUndo,
            onPressed: () => _undo(messenger, path, keys),
          ),
  );
}

Future<void> _undo(ScaffoldMessengerState? messenger, CleanPath path, List<String> keys) async {
  try {
    final back = await path.undo(keys);
    final failed = back.failed.firstOrNull;
    sayBar(messenger, back.back == 0 && failed != null ? cleanFailWords(HubException(failed.error)) : uiMNow.cleanUndone(back.back),
        replace: true);
  } catch (e) {
    sayBar(messenger, cleanFailWords(e), replace: true);
  }
}

/// What a refused clean says: an old device (`unknown op` from the hub, `unknown cmd` from this machine's service) in
/// words, else the device's own.
String cleanFailWords(Object e) {
  final why = switch (e) { HubException(:final message) => message, ServiceException(:final said) => said, _ => '$e' };
  if (MainState.riskOldWords.any(why.contains)) return uiMNow.cleanOld;
  return switch (e) { HubException() => e.shown, ServiceException() => e.message, _ => why };
}

/// Why [f] counts as empty, in words.
String cleanWhyWords(UiML10n w, CleanFound f) => switch (f.why) {
      'idle' => w.cleanWhyIdle,
      'done' => w.cleanWhyDone,
      'saved' => w.cleanWhySaved,
      _ => '',
    };

/// The list of what a clean would close: a name and why on each row, 取消 (focused: Return keeps them) and 关掉.
/// True: close them.
class CleanDialog extends StatefulWidget {
  const CleanDialog({super.key, required this.found});
  final List<CleanFound> found;

  @override
  State<CleanDialog> createState() => _CleanDialogState();
}

class _CleanDialogState extends State<CleanDialog> {
  final _cancel = FocusNode(debugLabel: 'clean-cancel');

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _cancel.requestFocus();
    });
  }

  @override
  void dispose() {
    _cancel.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = context.uiMWords;
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    return AlertDialog(
      key: const Key('clean-dialog'),
      title: Text(w.cleanAsk(widget.found.length)),
      content: SizedBox(
        width: 400,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            for (final (i, f) in widget.found.indexed)
              Padding(
                key: Key('clean-row-${f.key}'),
                padding: EdgeInsets.only(top: i == 0 ? 0 : 12),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text(f.name.isEmpty ? f.key : f.name, softWrap: true, style: text.bodyMedium?.copyWith(fontWeight: FontWeight.w600)),
                  if (cleanWhyWords(w, f) case final why when why.isNotEmpty)
                    Text(why, softWrap: true, style: text.bodySmall?.copyWith(color: t.muted)),
                ]),
              ),
          ]),
        ),
      ),
      actions: [
        RappButton.quiet(
          key: const Key('clean-cancel'),
          label: context.commonWords.cancel,
          focusNode: _cancel,
          onPressed: () => Navigator.pop(context, false),
        ),
        RappButton.danger(
          key: const Key('clean-ok'),
          label: w.cleanOk,
          onPressed: () => Navigator.pop(context, true),
        ),
      ],
    );
  }
}
