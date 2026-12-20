// 「资源诊断 · <设备>」 (SF-261211-01 design §11): opened from 余力's detail or a load row of 「需要你」. It starts a run at
// once (or shows the last one from less than half an hour ago that still waits or has a plan left to carry out), looks again every few seconds while the AI
// tool writes, then lists the plans: the one kind rApp can carry out behind 「执行」 and a confirmation, the rest as
// advice a person follows. Under them: 再分析一次, 改提示词, 执行记录.
import 'dart:async';

import 'package:flutter/material.dart';

import '../diag_model.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'main_state.dart';
import 'tokens.dart';
import 'alert_marks.dart';
import 'popup_motion.dart';

/// Asks the device one `diag` act; the answer, `ok` or not (a refusal comes back as `{ok: false, error}`).
typedef DiagAsk = Future<Map<String, dynamic>> Function(Map<String, dynamic> body);

/// 资源诊断 for device [deviceId] (this machine's id for 本机), over everything.
Future<void> openDiag(BuildContext context, MainState state, String deviceId) => showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => DiagSheet(
        name: state.loadDeviceName(deviceId),
        ask: (body) => state.diag(deviceId, body),
      ),
    );

/// What the confirmation says a pause does (§11). [words]: the dialog's; without, the language the app showed last.
String diagPauseText(List<DiagJob> jobs, {UiAL10n? words}) {
  final w = words ?? lookupUiAL10n(currentLanguage.locale);
  final on = [for (final j in jobs) if (!j.off) j.word];
  final off = [for (final j in jobs) if (j.off) j.word];
  return [
    if (on.isNotEmpty) w.diagPauseOn(on.join(w.diagListSeparator)),
    if (off.isNotEmpty) w.diagPauseOff(off.join(w.diagListSeparator)),
    w.diagPauseRestore,
  ].join('\n');
}

class DiagSheet extends StatefulWidget {
  const DiagSheet({
    super.key,
    required this.name,
    required this.ask,
    this.now,
    this.every = const Duration(seconds: 5),
  });

  /// The device's name, for the title and the waiting line.
  final String name;
  final DiagAsk ask;

  /// The clock (tests set it).
  final DateTime Function()? now;

  /// How often a waiting run is looked at again while the panel is open.
  final Duration every;

  @override
  State<DiagSheet> createState() => _DiagSheetState();
}

class _DiagSheetState extends State<DiagSheet> {
  DiagRun? _run;

  /// Why there is no run to show (a refusal of `show` or `start`).
  String? _error;

  /// A look while waiting that did not get through: said under the waiting line, and looked at again.
  String? _lookError;

  /// Asking for a run now (`start`, or the first `show`).
  var _busy = false;
  Timer? _poll;
  var _looking = false;

  /// Counts [_begin]s: an answer asked for before the last one is late and is dropped.
  var _gen = 0;

  /// The plan being carried out now (`apply` sent).
  int? _applying;

  /// Per plan of this run: when it was carried out here (until the device's `done` says so too), or why it was not.
  final _doneHere = <int, DateTime>{};
  final _applyError = <int, String>{};

  /// A line about what the person just did (the prompt saved).
  String? _said;

  DateTime _now() => (widget.now ?? DateTime.now)();

  @override
  void initState() {
    super.initState();
    unawaited(_begin(fresh: false));
  }

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }

  /// Opening the panel ([fresh] false): the last run from less than [diagReuseFor] ago that still waits or has a plan
  /// left to carry out, else a new one. 「再分析一次」 ([fresh]): a new one.
  Future<void> _begin({required bool fresh}) async {
    final gen = ++_gen;
    _stopPoll();
    // A look still out belongs to the run before: its answer is dropped, and the new run's first look goes at once.
    _looking = false;
    setState(() {
      _busy = true;
      _error = null;
      _lookError = null;
      _said = null;
    });
    if (!fresh) {
      final last = DiagRun.fromJson(await widget.ask({'act': 'show'}));
      if (!mounted || gen != _gen) return;
      if (!last.ok) return _fail(last.error);
      if (last.reusable(_now())) return _show(last);
    }
    final started = DiagRun.fromJson(await widget.ask({'act': 'start'}));
    if (!mounted || gen != _gen) return;
    if (!started.ok) return _fail(started.error);
    _doneHere.clear();
    _applyError.clear();
    _show(started);
    await _look();
  }

  void _fail(String? why) => setState(() {
        _busy = false;
        _error = why ?? context.uiAWords.diagFailed;
      });

  void _show(DiagRun r) {
    setState(() {
      _busy = false;
      _error = null;
      final was = _run;
      if (was != null && was.run != r.run) {
        _doneHere.clear();
        _applyError.clear();
      }
      // A look may not say the tool or the name again: keep the ones `start` said.
      final same = was != null && was.run == r.run;
      _run = same ? r.copyWith(tool: r.tool ?? was.tool, name: r.name == diagTermName ? was.name : null) : r;
    });
    if (r.state == DiagState.waiting) {
      _poll ??= Timer.periodic(widget.every, (_) => _look());
    } else {
      _stopPoll();
    }
  }

  void _stopPoll() {
    _poll?.cancel();
    _poll = null;
  }

  /// Looks at this run again (`show` with its number).
  Future<void> _look() async {
    final run = _run?.run;
    final gen = _gen;
    if (run == null || run.isEmpty || _looking) return;
    _looking = true;
    try {
      final r = DiagRun.fromJson(await widget.ask({'act': 'show', 'run': run}));
      if (!mounted || gen != _gen || _run?.run != run) return;
      if (!r.ok) {
        setState(() => _lookError = r.error);
      } else {
        _lookError = null;
        _show(r);
      }
    } finally {
      if (gen == _gen) _looking = false;
    }
  }

  /// 「执行」: the confirmation, then `apply` with what was seen (its number, plan and sig).
  Future<void> _apply(DiagPlan p) async {
    final run = _run;
    if (run == null || _applying != null) return;
    final yes = await showDialog<bool>(context: context, animationStyle: popupMotion(context), builder: (_) => _ConfirmDialog(plan: p));
    if (!mounted || yes != true) return;
    setState(() => _applying = p.n);
    final r = await widget.ask({'act': 'apply', 'run': run.run, 'plan': p.n, 'sig': p.sig, 'via': 'app'});
    if (!mounted) return;
    setState(() {
      _applying = null;
      if (r['ok'] == true) {
        _applyError.remove(p.n);
        final rec = r['record'];
        _doneHere[p.n] = (rec is Map ? DiagRecord.fromJson(rec).at : null) ?? _now();
      } else {
        _applyError[p.n] = diagWhy(r['error']);
      }
    });
    if (_run?.run == run.run) await _look();
  }

  Future<void> _editPrompt() async {
    final saved = await showDialog<bool>(context: context, animationStyle: popupMotion(context), builder: (_) => _PromptDialog(ask: widget.ask));
    if (saved == true && mounted) setState(() => _said = context.uiAWords.diagPromptSaved);
  }

  Future<void> _showLog() => showDialog<void>(context: context, animationStyle: popupMotion(context), builder: (_) => _LogDialog(ask: widget.ask));

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final size = MediaQuery.sizeOf(context);
    final fatal = _error == diagNotSupportedText || _error == diagOldText;
    final w = context.uiAWords;
    return Dialog(
      key: const Key('diag-sheet'),
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: 560, maxHeight: size.height * 0.85),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 12, 8, 4),
            child: Row(children: [
              Expanded(
                child: Text(w.diagTitle(widget.name),
                    key: const Key('diag-title'),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: Theme.of(context).textTheme.titleMedium?.copyWith(color: t.text, fontWeight: FontWeight.w600)),
              ),
              IconButton(
                key: const Key('diag-close'),
                tooltip: context.commonWords.close,
                icon: Icon(Icons.close, size: 18, color: t.muted),
                onPressed: () => Navigator.of(context).pop(),
              ),
            ]),
          ),
          Flexible(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(20, 4, 20, 12),
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: _body(t)),
            ),
          ),
          if (_said case final s?)
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
              child: Text(s, key: const Key('diag-said'), style: TextStyle(color: t.muted, fontSize: t.textSize - 1)),
            ),
          if (!fatal) ...[
            Divider(height: t.stroke, thickness: t.stroke, color: t.line),
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 12, 20, 16),
              child: Wrap(spacing: 8, runSpacing: 8, children: [
                RappButton.secondary(
                  key: const Key('diag-again'),
                  label: w.diagAgain,
                  onPressed: _busy || _applying != null ? null : () => _begin(fresh: true),
                ),
                RappButton.secondary(key: const Key('diag-prompt'), label: w.diagEditPrompt, onPressed: _editPrompt),
                RappButton.secondary(key: const Key('diag-log'), label: w.diagRunLog, onPressed: _showLog),
              ]),
            ),
          ],
        ]),
      ),
    );
  }

  List<Widget> _body(RappTokens t) {
    final muted = TextStyle(color: t.muted);
    final w = context.uiAWords;
    if (_error case final e?) {
      return [alertText(context, e, key: const Key('diag-error'))];
    }
    final run = _run;
    if (_busy || run == null) {
      return [
        Row(children: [
          const BusyMark(spinner: SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2))),
          const SizedBox(width: 10),
          Expanded(child: Text(w.diagStarting, style: muted)),
        ]),
      ];
    }
    switch (run.state) {
      case DiagState.none:
        return [Text(w.diagNoRun, style: muted)];
      case DiagState.waiting:
        return [
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            const Padding(
              padding: EdgeInsets.only(top: 3),
              child: BusyMark(spinner: SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2))),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Text(
                w.diagWaiting(widget.name, run.name, diagToolName(run.tool)),
                key: const Key('diag-waiting'),
                style: TextStyle(color: t.text),
              ),
            ),
          ]),
          if (_lookError case final e?)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: alertText(context, w.diagLookFailed(e), key: const Key('diag-look-error')),
            ),
        ];
      case DiagState.bad:
        return [
          alertText(context, w.diagBadPlans(run.why ?? w.diagNoReason), key: const Key('diag-bad')),
          const SizedBox(height: 6),
          Text(w.diagBadRetry, style: muted),
        ];
      case DiagState.ready:
        return [
          if (run.summary case final s?)
            Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: Text(s, key: const Key('diag-summary'), style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
            ),
          if (run.plans.isEmpty) Text(w.diagNoPlans, style: muted),
          for (final p in run.plans) Padding(padding: const EdgeInsets.only(bottom: 10), child: _plan(t, p)),
        ];
    }
  }

  Widget _plan(RappTokens t, DiagPlan p) {
    final small = TextStyle(color: t.muted, fontSize: t.textSize - 1);
    final done = p.done ?? _doneHere[p.n];
    final busy = _applying == p.n;
    final w = context.uiAWords;
    final Widget? action = done != null
        ? Text(w.diagDoneAt(diagHm(done)), key: Key('diag-done-${p.n}'), style: TextStyle(color: t.on, fontWeight: FontWeight.w600))
        : busy
            ? const BusyMark(spinner: SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2)))
            : p.pause && p.runnable
                ? RappButton.primary(
                    key: Key('diag-apply-${p.n}'),
                    label: w.diagApply,
                    onPressed: _applying == null ? () => _apply(p) : null,
                  )
                : null;
    final advice = !p.pause;
    return Container(
      key: Key('diag-plan-${p.n}'),
      decoration: t.raiseBox(border: t.line),
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(crossAxisAlignment: CrossAxisAlignment.center, children: [
          Expanded(child: Text(p.title, style: TextStyle(color: t.text, fontWeight: FontWeight.w600))),
          if (action != null) ...[const SizedBox(width: 8), action],
        ]),
        if (advice)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Text(w.diagAdvice, key: Key('diag-advice-${p.n}'), style: small),
          ),
        if (p.why.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 6), child: Text(p.why, style: TextStyle(color: t.text))),
        if (p.effect.isNotEmpty)
          Padding(padding: const EdgeInsets.only(top: 4), child: Text(w.diagEffect(p.effect), style: TextStyle(color: t.muted))),
        if (p.pause && p.jobs.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(w.diagPausesJobs(p.jobs.map((j) => j.word).join(w.diagListSeparator)), style: small),
          ),
        if (advice && p.steps.isNotEmpty)
          Container(
            key: Key('diag-steps-${p.n}'),
            margin: const EdgeInsets.only(top: 6),
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(border: t.frame(), borderRadius: BorderRadius.circular(t.r)),
            child: SelectableText(p.steps, style: t.monoOf(TextStyle(color: t.text, fontSize: t.textSize - 1))),
          ),
        if (p.note case final n?)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: p.pause && !p.runnable
                ? alertText(context, n, key: Key('diag-note-${p.n}'))
                : Text(n, key: Key('diag-note-${p.n}'), style: TextStyle(color: t.muted)),
          ),
        if (_applyError[p.n] case final e?)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: alertText(context, w.diagApplyFailed(e), key: Key('diag-apply-error-${p.n}')),
          ),
      ]),
    );
  }
}

/// 「执行」's question (§11): what it pauses, by name and id, and where to turn it back on. The focus starts on 取消.
class _ConfirmDialog extends StatefulWidget {
  const _ConfirmDialog({required this.plan});
  final DiagPlan plan;

  @override
  State<_ConfirmDialog> createState() => _ConfirmDialogState();
}

class _ConfirmDialogState extends State<_ConfirmDialog> {
  final _cancel = FocusNode(debugLabel: 'diag-confirm-cancel');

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
    final t = RappTokens.of(context);
    return AlertDialog(
      key: const Key('diag-confirm'),
      title: Text(widget.plan.title),
      content: SizedBox(
        width: 420,
        child: Text(diagPauseText(widget.plan.jobs, words: context.uiAWords), key: const Key('diag-confirm-text'), style: TextStyle(color: t.text)),
      ),
      actions: [
        RappButton.quiet(
          key: const Key('diag-confirm-cancel'),
          label: context.commonWords.cancel,
          focusNode: _cancel,
          onPressed: () => Navigator.pop(context, false),
        ),
        RappButton.primary(key: const Key('diag-confirm-ok'), label: context.uiAWords.diagApply, onPressed: () => Navigator.pop(context, true)),
      ],
    );
  }
}

/// 「改提示词」 (§4): what the AI tool is told, which the person can change. 恢复默认 writes rApp's default back at once and
/// shows it; 保存 writes the box (empty: the default). Pops true once something was written.
class _PromptDialog extends StatefulWidget {
  const _PromptDialog({required this.ask});
  final DiagAsk ask;

  @override
  State<_PromptDialog> createState() => _PromptDialogState();
}

class _PromptDialogState extends State<_PromptDialog> {
  final _text = TextEditingController();
  DiagPrompt? _prompt;
  String? _error, _said;
  var _saving = false, _wrote = false;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    final p = DiagPrompt.fromJson(await widget.ask({'act': 'prompt_get'}));
    if (!mounted) return;
    setState(() {
      if (p.ok) {
        _prompt = p;
        _text.text = p.text;
      } else {
        _error = p.error;
      }
    });
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  /// Writes [text] (empty: back to the default); true when it went through.
  Future<bool> _write(String text) async {
    setState(() {
      _saving = true;
      _error = null;
      _said = null;
    });
    final r = DiagPrompt.fromJson(await widget.ask({'act': 'prompt_set', 'text': text}));
    if (!mounted) return false;
    setState(() {
      _saving = false;
      if (r.ok) {
        _wrote = true;
        _prompt = r;
      } else {
        _error = r.error;
      }
    });
    return r.ok;
  }

  Future<void> _save() async {
    if (_prompt == null || _saving) return;
    if (await _write(_text.text.trim().isEmpty ? '' : _text.text) && mounted) Navigator.of(context).pop(true);
  }

  Future<void> _reset() async {
    if (_prompt == null || _saving) return;
    if (!await _write('') || !mounted) return;
    setState(() {
      _text.text = _prompt!.text;
      _said = context.uiAWords.diagPromptReset;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final p = _prompt;
    final w = context.uiAWords;
    return AlertDialog(
      key: const Key('diag-prompt-dialog'),
      title: Text(w.diagEditPrompt),
      content: SizedBox(
        width: 520,
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(w.diagPromptHelp, style: TextStyle(color: t.muted)),
          const SizedBox(height: 10),
          if (p == null && _error == null)
            const Center(child: BusyMark(spinner: SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2))))
          else if (p != null)
            TextField(
              key: const Key('diag-prompt-text'),
              controller: _text,
              minLines: 8,
              maxLines: 14,
              keyboardType: TextInputType.multiline,
              style: TextStyle(color: t.text),
              decoration: const InputDecoration(border: OutlineInputBorder()),
            ),
          if (_said case final s?)
            Padding(padding: const EdgeInsets.only(top: 8), child: Text(s, key: const Key('diag-prompt-said'), style: TextStyle(color: t.muted))),
          if (_error case final e?)
            Padding(padding: const EdgeInsets.only(top: 8), child: alertText(context, e, key: const Key('diag-prompt-error'))),
        ]),
      ),
      actions: [
        RappButton.quiet(
          key: const Key('diag-prompt-default'),
          label: w.diagPromptDefault,
          onPressed: p == null || p.isDefault || _saving ? null : _reset,
        ),
        RappButton.quiet(key: const Key('diag-prompt-cancel'), label: context.commonWords.cancel, onPressed: () => Navigator.of(context).pop(_wrote)),
        RappButton.primary(key: const Key('diag-prompt-save'), label: w.diagSave, onPressed: p == null || _saving ? null : _save),
      ],
    );
  }
}

/// 「执行记录」 (§9): newest first, each with when, which plan, what it stopped, how it went and who pressed it.
class _LogDialog extends StatefulWidget {
  const _LogDialog({required this.ask});
  final DiagAsk ask;

  @override
  State<_LogDialog> createState() => _LogDialogState();
}

class _LogDialogState extends State<_LogDialog> {
  List<DiagRecord>? _records;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    final r = await widget.ask({'act': 'log'});
    if (!mounted) return;
    setState(() {
      if (r['ok'] == false) {
        _error = diagWhy(r['error']);
      } else {
        _records = DiagRecord.listFrom(r['records']);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = TextStyle(color: t.muted, fontSize: t.textSize - 1);
    final records = _records;
    final w = context.uiAWords;
    return AlertDialog(
      key: const Key('diag-log-dialog'),
      title: Text(w.diagRunLog),
      content: SizedBox(
        width: 520,
        child: _error != null
            ? alertText(context, _error!, key: const Key('diag-log-error'))
            : records == null
                ? const Center(child: BusyMark(spinner: SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2))))
                : records.isEmpty
                    ? Text(w.diagRunLogEmpty, key: const Key('diag-log-empty'), style: TextStyle(color: t.muted))
                    : SingleChildScrollView(
                        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
                          for (final (i, r) in records.indexed)
                            Container(
                              key: Key('diag-record-$i'),
                              padding: const EdgeInsets.symmetric(vertical: 8),
                              decoration: BoxDecoration(
                                  border: i == 0 ? null : Border(top: t.side())),
                              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                                Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                                  Expanded(
                                    child: Text(
                                      [if (r.at != null) diagMdHm(r.at!), r.title.isEmpty ? w.diagPlanNumber('${r.plan}') : r.title].join(' · '),
                                      style: TextStyle(color: t.text),
                                    ),
                                  ),
                                  const SizedBox(width: 8),
                                  r.ok
                                      ? Text(w.diagSucceeded, style: TextStyle(color: t.on, fontWeight: FontWeight.w600))
                                      : alertText(context, w.diagFailedShort, key: const Key('diag-log-failed'), style: const TextStyle(fontWeight: FontWeight.w600)),
                                ]),
                                if (r.what.isNotEmpty) Text(r.what, style: small),
                                if (r.why case final w?) alertText(context, w, style: TextStyle(fontSize: t.textSize - 1)),
                                if (r.by.word.isNotEmpty) Text(r.by.word, style: small),
                              ]),
                            ),
                        ]),
                      ),
      ),
      actions: [
        RappButton.quiet(key: const Key('diag-log-close'), label: context.commonWords.close, onPressed: () => Navigator.of(context).pop()),
      ],
    );
  }
}
