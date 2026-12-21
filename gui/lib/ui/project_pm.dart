// 项目经理 (ctx-project-pm) on screen: one line under each project's name (「项目经理：<Host 名> · <设备名>」), and a
// tap on it picks the device whose Host runs the project, or 去掉. Desktops and tablets show the line on the project's card
// in the side panel's 项目 tab (全景's 项目 block leads there); the phone has a 项目经理 page under 设置.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../project_pm_model.dart';
import 'alert_marks.dart';
import 'controls.dart';
import 'popup_motion.dart';
import 'tokens.dart';

/// The line's words: the Host first, then the device; [noHost] and [offline] are marked apart, after them.
({String text, bool noHost, bool offline, bool none}) pmLineWords(
  ProjectPms pms,
  String project,
  PmDevice Function(String id) info, {
  UiML10n? words,
}) {
  final w = words ?? uiMNow;
  final id = pms.pmOf(project);
  if (id == null) {
    if (pms.loaded) return (text: w.projectPmNone, noHost: false, offline: false, none: true);
    final why = switch (pms.blocked) {
      PmBlock.noCenter => w.projectPmNoCenter,
      PmBlock.unreachable => w.projectPmUnreachable,
      _ => '…',
    };
    return (text: w.projectPmLine(why), noHost: false, offline: false, none: true);
  }
  final d = info(id);
  final name = d.here ? w.projectPmNameHere(d.name) : d.name;
  final who = d.host == null ? name : '${d.host} · $name';
  return (text: w.projectPmLine(who), noHost: d.host == null, offline: !d.online, none: false);
}

/// A mark that never breaks across lines (「不在线」 split into 「不」 and 「在线」 reads wrong).
InlineSpan pmMark(String text, Color colour) => WidgetSpan(
  alignment: PlaceholderAlignment.baseline,
  baseline: TextBaseline.alphabetic,
  child: Text(text, style: TextStyle(color: colour)),
);

/// 「项目经理：…」 for [project]; a tap opens the picker. Reads the document again when it shows, at most every 20 s.
class ProjectPmLine extends StatefulWidget {
  const ProjectPmLine({
    super.key,
    required this.pms,
    required this.project,
    required this.projectName,
    required this.info,
    this.minHeight,
  });
  final ProjectPms pms;
  final String project, projectName;
  final PmDevice Function(String id) info;

  /// The row's tap height (the phone's is taller).
  final double? minHeight;

  @override
  State<ProjectPmLine> createState() => _ProjectPmLineState();
}

class _ProjectPmLineState extends State<ProjectPmLine> {
  @override
  void initState() {
    super.initState();
    unawaited(widget.pms.refreshSoon());
  }

  // The card is built again when anything changes (the center service came up, a device went away): read again then,
  // at most every 20 s, so the line does not keep what it said when it first showed.
  @override
  void didUpdateWidget(ProjectPmLine old) {
    super.didUpdateWidget(old);
    unawaited(widget.pms.refreshSoon());
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: widget.pms,
      builder: (context, _) {
        final words = context.uiMWords;
        final w = pmLineWords(widget.pms, widget.project, widget.info, words: words);
        final base = Theme.of(context).textTheme.bodySmall?.copyWith(color: w.none ? t.muted : t.text);
        return InkWell(
          key: Key('pm-line-${widget.project}'),
          onTap: () => unawaited(
            showProjectPmPicker(
              context,
              pms: widget.pms,
              project: widget.project,
              projectName: widget.projectName,
              info: widget.info,
            ),
          ),
          child: Container(
            constraints: BoxConstraints(minHeight: widget.minHeight ?? 28),
            alignment: Alignment.centerLeft,
            child: Row(
              children: [
                Icon(Icons.support_agent, size: 14, color: t.muted),
                const SizedBox(width: 6),
                Expanded(
                  child: Text.rich(
                    TextSpan(
                      children: [
                        TextSpan(text: w.text),
                        if (w.noHost) pmMark(' · ${words.projectPmNoHost}', t.warn),
                        if (w.offline) pmMark(' · ${words.projectPmOffline}', t.warn),
                      ],
                    ),
                    key: Key('pm-words-${widget.project}'),
                    style: base,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                Icon(Icons.chevron_right, size: 16, color: t.muted),
              ],
            ),
          ),
        );
      },
    );
  }
}

/// Who looks after what 全景's 项目 block shows: a project's 项目经理, or 自由区's 畅想家.
class RoleBlock {
  const RoleBlock({
    required this.role,
    required this.name,
    required this.said,
    this.someone = false,
    this.device,
    this.offline = false,
    this.noHost = false,
  });

  /// 「项目经理」 or 「畅想家」.
  final String role;

  /// The block's large word: the Host's name, or the device's when no Host is on duty there; 「设项目经理」 when there is
  /// nobody, 「—」 when it could not be read.
  final String name;

  /// Somebody has the role ([name] is a name).
  final bool someone;

  /// The device, when [name] does not say it already.
  final String? device;
  final bool offline, noHost;

  /// The whole of it in one line, as the 项目经理 line says it.
  final String said;

  /// What to warn about, the nearer reason only: a device that is offline shows no Host either.
  String? warning(UiML10n w) => offline ? w.projectPmOffline : (noHost ? w.projectPmNoHost : null);

  /// The block for a screen reader: who first, then [scope] (the project, 自由区) and [sessions].
  String label(UiML10n w, {required String scope, required String sessions}) => [
    someone ? '$role $name' : said,
    scope,
    sessions,
    if (offline) w.projectPmOffline,
    if (noHost) w.projectPmNoHost,
  ].join(w.projectPmSep);
}

/// The [RoleBlock] of the device [id] (null: nobody, or nothing read yet); [line] is what the role's line says.
RoleBlock roleBlock(
  ProjectPms pms,
  String? id,
  PmDevice Function(String id) info, {
  required String role,
  required String set,
  required ({String text, bool noHost, bool offline, bool none}) line,
  required UiML10n words,
}) {
  if (id == null) return RoleBlock(role: role, name: pms.loaded ? set : '—', said: line.text);
  final d = info(id);
  return RoleBlock(
    role: role,
    name: d.host ?? d.name,
    someone: true,
    device: d.host == null ? null : d.name,
    offline: line.offline,
    noHost: line.noHost,
    said: [
      line.text,
      if (line.noHost) words.projectPmNoHost,
      if (line.offline) words.projectPmOffline,
    ].join(words.projectPmSep),
  );
}

/// [project]'s 项目经理 for 全景's 项目 block.
RoleBlock projectPmBlock(ProjectPms pms, String project, PmDevice Function(String id) info, UiML10n words) => roleBlock(
  pms,
  pms.pmOf(project),
  info,
  role: words.projectPmTitle,
  set: words.projectPmSet,
  line: pmLineWords(pms, project, info, words: words),
  words: words,
);

/// Picks [project]'s manager from the devices of the key, or removes it. When it cannot be set it says why.
Future<void> showProjectPmPicker(
  BuildContext context, {
  required ProjectPms pms,
  required String project,
  required String projectName,
  required PmDevice Function(String id) info,
}) => showDialog<void>(
  context: context,
  animationStyle: popupMotion(context),
  builder: (_) => ProjectPmDialog(pms: pms, project: project, projectName: projectName, info: info),
);

/// [project]'s manager: [PmPickerDialog] on the project's field.
class ProjectPmDialog extends StatelessWidget {
  const ProjectPmDialog({
    super.key,
    required this.pms,
    required this.project,
    required this.projectName,
    required this.info,
  });
  final ProjectPms pms;
  final String project, projectName;
  final PmDevice Function(String id) info;

  @override
  Widget build(BuildContext context) {
    final w = context.uiMWords;
    return PmPickerDialog(
      pms: pms,
      info: info,
      title: w.projectPmDialogTitle(projectName),
      hint: w.projectPmPickHint,
      current: () => pms.pmOf(project),
      write: (device) => pms.set(project, device),
    );
  }
}

/// Picks one device of the key for a role (项目经理 of a project, 畅想家 of the 自由区), or 去掉 the one there is.
/// [write] sets it; a refusal or a failure ([PmFailed]) stays in the dialog, in words. With [confirmSwitch], picking
/// another device while one is set asks first (null or false: nothing is written).
class PmPickerDialog extends StatefulWidget {
  const PmPickerDialog({
    super.key,
    required this.pms,
    required this.info,
    required this.title,
    required this.hint,
    required this.current,
    required this.write,
    this.confirmSwitch,
  });
  final ProjectPms pms;
  final PmDevice Function(String id) info;
  final String title, hint;

  /// The device set now; null when none.
  final String? Function() current;
  final Future<void> Function(String? device) write;

  /// Asked before [now] is replaced by [next]; true goes on.
  final Future<bool> Function(BuildContext context, PmDevice now, PmDevice next)? confirmSwitch;

  @override
  State<PmPickerDialog> createState() => _PmPickerDialogState();
}

class _PmPickerDialogState extends State<PmPickerDialog> {
  late Future<Set<String>> _ids = widget.pms.candidates();
  String? _busy, _error;

  Future<void> _pick(String? device) async {
    if (_busy != null) return;
    final now = widget.current();
    final ask = widget.confirmSwitch;
    if (ask != null && device != null && now != null && device != now) {
      if (!await ask(context, widget.info(now), widget.info(device)) || !mounted) return;
    }
    setState(() {
      _busy = device ?? '';
      _error = null;
    });
    try {
      await widget.write(device);
      if (mounted) Navigator.of(context).pop();
    } on PmFailed catch (e) {
      if (!mounted) return;
      setState(() {
        _error = e.code == 'not_same_key' && device != null
            ? pmRefusedWords(e.code!, name: widget.info(device).name)
            : e.words;
        // The key's list was out of date: list it again, so the one refused is gone.
        if (e.code == 'not_same_key') _ids = widget.pms.candidates();
      });
    } finally {
      if (mounted) setState(() => _busy = null);
    }
  }

  /// This computer first, then the ones online, then by name.
  List<PmDevice> _order(Set<String> ids) {
    final all = [for (final id in ids) widget.info(id)];
    int rank(PmDevice d) => d.here ? 0 : (d.online ? 1 : 2);
    all.sort((a, b) => rank(a) != rank(b) ? rank(a) - rank(b) : a.name.compareTo(b.name));
    return all;
  }

  Widget _row(BuildContext context, PmDevice d, String? current) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final picked = d.id == current;
    return InkWell(
      key: Key('pm-option-${d.id}'),
      onTap: _busy != null ? null : () => _pick(d.id),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 4),
        child: Row(
          children: [
            SizedBox(
              width: 24,
              child: _busy == d.id
                  ? const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2))
                  : picked
                  ? Icon(Icons.check, size: 18, color: t.text)
                  : null,
            ),
            const SizedBox(width: 6),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    d.here ? w.projectPmNameHere(d.name) : d.name,
                    style: TextStyle(color: t.text, fontWeight: picked ? FontWeight.w600 : null),
                  ),
                  Text.rich(
                    TextSpan(
                      children: [
                        TextSpan(
                          text: d.host ?? w.projectPmNoHost,
                          style: TextStyle(color: d.host == null ? t.warn : t.muted),
                        ),
                        const TextSpan(text: ' · '),
                        TextSpan(
                          text: d.online ? w.projectPmOnline : w.projectPmOffline,
                          style: TextStyle(color: d.online ? t.muted : t.warn),
                        ),
                      ],
                    ),
                    style: TextStyle(color: t.muted, fontSize: 12),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final current = widget.current();
    return AlertDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 360,
        child: FutureBuilder<Set<String>>(
          future: _ids,
          builder: (context, snap) {
            if (snap.error case final PmFailed e) {
              return alertText(context, e.words, key: const Key('pm-blocked'));
            }
            if (snap.hasError) {
              return alertText(context, pmBlockWords(PmBlock.unreachable), key: const Key('pm-blocked'));
            }
            final ids = snap.data;
            if (ids == null) return const SizedBox(height: 48, child: Center(child: CircularProgressIndicator()));
            return SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(widget.hint, style: TextStyle(color: t.muted, fontSize: 12)),
                  const SizedBox(height: 6),
                  if (ids.isEmpty) Text(w.projectPmNoDevices, style: TextStyle(color: t.muted)),
                  for (final d in _order(ids)) _row(context, d, current),
                  if (_error case final e?) ...[
                    const SizedBox(height: 8),
                    alertText(context, e, key: const Key('pm-error')),
                  ],
                ],
              ),
            );
          },
        ),
      ),
      actions: [
        if (current != null)
          FutureBuilder<Set<String>>(
            future: _ids,
            // Not the loudest button: taking the manager away is the rarer act.
            builder: (context, snap) => RappButton.quiet(
              key: const Key('pm-clear'),
              label: w.projectPmRemove,
              onPressed: snap.hasData && _busy == null ? () => _pick(null) : null,
            ),
          ),
        RappButton.secondary(key: const Key('pm-close'), label: context.commonWords.close, onPressed: () => Navigator.of(context).pop()),
      ],
    );
  }
}
