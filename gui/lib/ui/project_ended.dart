// SF-261218-04: a project's (or 自由区's) terminals that ended stand as no cards. Each device's column ends in one grey
// line 「已结束 N 个」 (none at 0) that opens the scope's 恢复终端 list for that device: 接回 one, 清掉 one, or 全部清掉.
// The side panel and the switcher have no such line.
import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'main_state.dart';
import 'popup_motion.dart';
import 'session_model.dart' show EndedMember;
import 'tokens.dart';

/// The column's 「已结束 N 个」 of [device] (key `column-<colKey>-ended`); nothing when none of the scope's members on it
/// ended.
class EndedLine extends StatelessWidget {
  const EndedLine({super.key, required this.state, required this.device, required this.colKey});
  final MainState state;
  final String device, colKey;

  @override
  Widget build(BuildContext context) {
    final n = state.endedMembers(device).length;
    if (n == 0) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final touch = touchPlatform(Theme.of(context).platform);
    final words = context.uiMWords.projectEndedCount(n);
    return Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Semantics(
        button: true,
        label: words,
        excludeSemantics: true,
        child: InkWell(
          key: Key('column-$colKey-ended'),
          onTap: () => showProjectEnded(context, state, device),
          child: SizedBox(
            height: touch ? 44 : 36,
            child: Align(
              alignment: Alignment.centerLeft,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Text(words, style: TextStyle(fontSize: t.textSize - 1, color: t.muted)),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The scope's 恢复终端 list of [device]: its ended members, each with 接回 and 清掉, and 全部清掉. It closes by itself
/// when nothing is left.
Future<void> showProjectEnded(BuildContext context, MainState state, String device) {
  state.recheckEndedMembers(device);
  return showDialog<void>(
    context: context,
    animationStyle: popupMotion(context),
    builder: (_) => ProjectEndedDialog(state: state, device: device),
  );
}

class ProjectEndedDialog extends StatefulWidget {
  const ProjectEndedDialog({super.key, required this.state, required this.device});
  final MainState state;
  final String device;

  @override
  State<ProjectEndedDialog> createState() => _ProjectEndedDialogState();
}

class _ProjectEndedDialogState extends State<ProjectEndedDialog> {
  /// What is on its way (接回 or 清掉): its buttons wait.
  final _busy = <String>{};
  bool _closed = false;

  MainState get state => widget.state;

  Future<void> _act(Iterable<String> apps, Future<void> Function() f) async {
    setState(() => _busy.addAll(apps));
    try {
      await f();
    } finally {
      if (mounted) setState(() => _busy.removeAll(apps));
    }
  }

  String get _scopeName {
    final s = state.scope;
    if (s.projectId == null) return MainState.freeZoneLabel;
    return state.projects.where((p) => p.id == s.projectId).firstOrNull?.name ?? '';
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: state,
        builder: (context, _) {
          final ended = state.endedMembers(widget.device);
          if (ended.isEmpty && !_closed) {
            _closed = true;
            WidgetsBinding.instance.addPostFrameCallback((_) {
              if (mounted) Navigator.of(context).pop();
            });
          }
          final t = RappTokens.of(context);
          final w = context.uiMWords;
          return AlertDialog(
            key: const Key('project-ended'),
            title: Text(w.projectEndedTitle(_scopeName, state.deviceName(widget.device))),
            content: SizedBox(
              width: 420,
              child: SingleChildScrollView(
                child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  for (final e in ended) _row(e, t, w),
                ]),
              ),
            ),
            actions: [
              RappButton.secondary(
                key: const Key('ended-forget-all'),
                label: w.projectEndedClearAll,
                onPressed: ended.isEmpty || _busy.isNotEmpty
                    ? null
                    : () => _act([for (final e in ended) e.app],
                        () => state.forgetEndedMembers(widget.device, [for (final e in ended) e.app])),
              ),
              RappButton.primary(
                key: const Key('ended-close'),
                label: context.commonWords.close,
                onPressed: () => Navigator.of(context).pop(),
              ),
            ],
          );
        },
      );

  Widget _row(EndedMember e, RappTokens t, UiML10n w) {
    final busy = _busy.contains(e.app);
    return Padding(
      key: Key('ended-row-${e.app}'),
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(children: [
        Expanded(child: Text(e.name, maxLines: 1, overflow: TextOverflow.ellipsis)),
        _Word(
          key: Key('ended-forget-${e.app}'),
          label: w.projectEndedClear,
          color: t.muted,
          onTap: busy ? null : () => _act([e.app], () => state.forgetEndedMembers(widget.device, [e.app])),
        ),
        _Word(
          key: Key('ended-resume-${e.app}'),
          label: w.projectEndedResume,
          color: t.accent,
          onTap: busy ? null : () => _act([e.app], () => state.resumeEndedMember(widget.device, e.app)),
        ),
      ]),
    );
  }
}

/// A small word button (接回, 清掉); greyed and still while [onTap] is null.
class _Word extends StatelessWidget {
  const _Word({super.key, required this.label, required this.color, required this.onTap});
  final String label;
  final Color color;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Semantics(
      button: true,
      enabled: onTap != null,
      label: label,
      excludeSemantics: true,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(t.r),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
          child: Text(label, style: TextStyle(fontSize: t.textSize - 1, color: onTap == null ? t.muted : color)),
        ),
      ),
    );
  }
}
