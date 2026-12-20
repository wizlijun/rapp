// The computer's first-run card on the overview (first-run spec 5.4): 加上你的另一台设备 → 开第一个终端 → 让这台电脑可以
// 被连 (macOS only), one step open at a time; then one line with the counts, and never again.
import 'dart:async';

import 'package:flutter/material.dart';

import '../connect_qr.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import '../pages/local_section.dart' show copyConnectString, permissionsOf;
import '../pages/permissions_panel.dart' show openSettingsPane, promptThenOpen;
import '../pages/rename_device.dart' show upgradeServiceText;
import '../permissions.dart';
import '../service_client.dart';
import 'controls.dart';
import 'first_run.dart';
import 'main_state.dart';
import 'say_bar.dart';
import 'tokens.dart';

/// The titles of the steps.
String firstRunTitle(UiAL10n w, FirstRunStep s) => switch (s) {
      FirstRunStep.connectable => w.firstRunConnectable,
      FirstRunStep.addDevice => w.firstRunAddDevice,
      FirstRunStep.firstTerm => w.firstRunFirstTerm,
    };

class FirstRunCard extends StatefulWidget {
  const FirstRunCard({super.key, required this.state, required this.monitor, this.openSettings = openSettingsPane});
  final MainState state;

  /// This computer's service: the permissions, the connect string.
  final ServiceMonitor monitor;

  /// Opens System Settings at a permission's pane.
  final Future<void> Function(Permission) openSettings;

  @override
  State<FirstRunCard> createState() => _FirstRunCardState();
}

class _FirstRunCardState extends State<FirstRunCard> {
  Timer? _poll;

  /// The connect string drawn as 加上你的另一台设备's code; null while it is folded.
  String? _code;

  /// The service is too old to give a connect string.
  bool _old = false;

  FirstRun get _run => widget.state.firstRun;
  ServiceMonitor get _m => widget.monitor;

  @override
  void initState() {
    super.initState();
    // While a permission is missing on its step, look again every 3 s so a grant shows up as ✓ by itself.
    _poll = Timer.periodic(const Duration(seconds: 3), (_) {
      if (_run.current == FirstRunStep.connectable && !_run.isDone(FirstRunStep.connectable)) {
        _m.checkPermissions().catchError((_) {});
      }
    });
    widget.state.addListener(_onState);
    widget.monitor.addListener(_onState);
    _onState();
  }

  @override
  void didUpdateWidget(FirstRunCard old) {
    super.didUpdateWidget(old);
    if (!identical(old.state, widget.state)) {
      old.state.removeListener(_onState);
      widget.state.addListener(_onState);
    }
    if (!identical(old.monitor, widget.monitor)) {
      old.monitor.removeListener(_onState);
      widget.monitor.addListener(_onState);
    }
  }

  @override
  void dispose() {
    _poll?.cancel();
    widget.state.removeListener(_onState);
    widget.monitor.removeListener(_onState);
    super.dispose();
  }

  /// Redraws with the state and the service (the permissions); the first time 加上你的另一台设备 is the step on, with
  /// this app in front, its code comes up by itself, once a run only.
  void _onState() {
    if (!mounted) return;
    if (_inited) setState(() {});
    _inited = true;
    // A code is for 加上你的另一台设备 only: once another device has connected in, it is dropped.
    if (_run.current != FirstRunStep.addDevice) _code = null;
    if (_run.current != FirstRunStep.addDevice || _run.finished != null || _run.codeOffered) return;
    // Decided the first time the step is seen: seen with the app away, it waits for 显示二维码 for good.
    _run.codeOffered = true;
    if (WidgetsBinding.instance.lifecycleState != AppLifecycleState.resumed) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) unawaited(_showCode());
    });
  }

  bool _inited = false;

  /// Fetches the connect string anew and draws it.
  Future<void> _showCode() async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    final String? text;
    try {
      text = await _m.connectString();
    } catch (e) {
      if (mounted) sayBar(messenger, context.commonWords.failed('$e'));
      return;
    }
    if (!mounted) return;
    setState(() {
      _old = text == null;
      _code = text;
    });
  }

  void _hideCode() {
    if (mounted && _code != null) setState(() => _code = null);
  }

  Future<void> _copy() async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    final said = await copyConnectString(_m);
    if (said == upgradeServiceText && mounted) setState(() => _old = true);
    sayBar(messenger, said);
  }

  Future<void> _openSettings() async {
    final st = _m.status;
    final missing = st == null ? Permission.values : missingPermissions(permissionsOf(st));
    if (missing.isEmpty) return;
    final p = missing.first;
    await promptThenOpen(() => _m.checkPermissions(prompt: true), () => widget.openSettings(p));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final head = style.copyWith(color: t.text, fontWeight: FontWeight.w600);
    final note = style.copyWith(color: t.muted);
    final w = context.uiAWords;
    final hide = RappButton.quiet(
        key: const Key('first-run-hide'), label: context.commonWords.hide, onPressed: widget.state.hideFirstRun);
    final done = _run.finished;
    if (done != null) {
      return Container(
        key: const Key('first-run-box'),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
        decoration: t.panelBox(),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          ConstrainedBox(
            key: const Key('first-run-finished'),
            constraints: const BoxConstraints(minHeight: 48),
            child: Row(children: [
              Text('✓', style: head.copyWith(color: t.ok)),
              const SizedBox(width: 10),
              Expanded(child: Text(w.firstRunDone(done.devices, done.terms), style: head)),
              hide,
            ]),
          ),
          if (!widget.state.relaySet)
            InkWell(
              key: const Key('first-run-away'),
              onTap: () => widget.state.showPanel(PanelTab.devices),
              child: Container(
                constraints: const BoxConstraints(minHeight: 48),
                alignment: Alignment.centerLeft,
                child: Row(mainAxisSize: MainAxisSize.min, children: [
                  Flexible(child: Text(w.firstRunAway, style: note)),
                  Text(' ›', style: note),
                ]),
              ),
            ),
        ]),
      );
    }
    final steps = _run.steps;
    final current = _run.current;
    final at = current == null ? steps.length : steps.indexOf(current) + 1;
    return Container(
      key: const Key('first-run-box'),
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 12),
      decoration: t.panelBox(),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          const Spacer(),
          Text('$at/${steps.length}', key: const Key('first-run-count'), style: note),
          const SizedBox(width: 8),
          hide,
        ]),
        for (final s in steps) ...[
          _stepLine(w, s, t, head, note, open: s == current),
          if (s == current) _stepBody(w, s, t, style, note),
        ],
      ]),
    );
  }

  /// A step as one line: ✓ before a done one; the open one in full words, the others muted.
  Widget _stepLine(UiAL10n w, FirstRunStep s, RappTokens t, TextStyle head, TextStyle note, {required bool open}) {
    final done = _run.isDone(s);
    return ConstrainedBox(
      key: Key('first-run-step-${s.name}'),
      constraints: const BoxConstraints(minHeight: 48),
      child: Row(children: [
        SizedBox(
          width: 22,
          child: done ? Text('✓', key: Key('first-run-done-${s.name}'), style: head.copyWith(color: t.ok)) : null,
        ),
        Expanded(child: Text(firstRunTitle(w, s), style: open ? head : note)),
      ]),
    );
  }

  Widget _stepBody(UiAL10n w, FirstRunStep s, RappTokens t, TextStyle style, TextStyle note) {
    final body = switch (s) {
      FirstRunStep.connectable => _permissions(w, t, style, note),
      FirstRunStep.addDevice => _addDevice(w, t, style, note),
      FirstRunStep.firstTerm => [Text(w.firstRunTermHow, style: style.copyWith(color: t.text))],
    };
    return Padding(
      padding: const EdgeInsets.only(left: 22, bottom: 8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: body),
    );
  }

  List<Widget> _permissions(UiAL10n w, RappTokens t, TextStyle style, TextStyle note) {
    final st = _m.status;
    Widget row(Permission p, bool on) => ConstrainedBox(
          key: Key('first-run-perm-${p.name}'),
          constraints: const BoxConstraints(minHeight: 32),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            SizedBox(width: 22, child: Text(on ? '✓' : '✗', style: style.copyWith(color: on ? t.ok : t.accent))),
            Text(p.label, style: style.copyWith(color: t.text)),
          ]),
        );
    return [
      row(Permission.screenRecording, st?.screenRecording ?? false),
      row(Permission.accessibility, st?.accessibility ?? false),
      const SizedBox(height: 8),
      RappButton.primary(key: const Key('first-run-settings'), label: w.firstRunOpenSettings, onPressed: _openSettings),
      const SizedBox(height: 6),
      Text(w.firstRunGrantNote, style: note),
    ];
  }

  List<Widget> _addDevice(UiAL10n w, RappTokens t, TextStyle style, TextStyle note) {
    if (_old) return [Text(upgradeServiceText, style: style.copyWith(color: t.text))];
    final code = _code;
    return [
      if (code != null) ...[
        QrShown(key: const Key('first-run-qr'), text: code, size: 192, onHide: _hideCode),
        const SizedBox(height: 8),
        Text(w.firstRunScan, style: style.copyWith(color: t.text)),
        Text(w.firstRunScanNote, style: note),
      ] else
        RappButton.secondary(key: const Key('first-run-show-qr'), label: w.firstRunShowQr, onPressed: _showCode),
      const SizedBox(height: 8),
      RappButton.secondary(key: const Key('first-run-copy'), label: w.firstRunCopy, onPressed: _copy),
      const SizedBox(height: 6),
      Text(w.firstRunPasteNote, style: note),
    ];
  }
}
