// The 中心服务 switch on a device page: turns that device's center service on or off.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../l10n/service/service_args.dart';
import '../l10n/service/service_words.dart';
import '../service_client.dart' show ServiceException;
import '../shares.dart';
import '../state/service_switch.dart';
import 'controls.dart';
import 'tokens.dart';
import 'popup_motion.dart';

class StateServiceRow extends StatefulWidget {
  const StateServiceRow({super.key, required this.api, this.to, required this.nameOf, this.localId});
  final ServiceSwitchApi api;

  /// The device to ask; null is this one.
  final String? to;
  final String Function(String id) nameOf;

  /// This app's own device, written 本机 when it hosts the service.
  final String? localId;

  @override
  State<StateServiceRow> createState() => _StateServiceRowState();
}

class _StateServiceRowState extends State<StateServiceRow> {
  Map<String, Object?>? _reply;
  String? _host;
  bool _failed = false;
  bool _busy = false;
  String? _error;
  Timer? _retry;

  /// The device is too old to have the switch, or will never have it here: asking again would not change that.
  bool _old = false;

  /// Bumped by every load; an answer to an older one is dropped.
  int _loads = 0;

  static const _permanent = ['unknown op', 'old version', 'not supported', 'host only', 'unknown service'];

  static const _retryEvery = Duration(seconds: 10);

  @override
  void dispose() {
    _retry?.cancel();
    super.dispose();
  }

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(StateServiceRow old) {
    super.didUpdateWidget(old);
    if (old.to != widget.to || old.api != widget.api || old.localId != widget.localId) {
      final other = old.to != widget.to || old.api != widget.api;
      _retry?.cancel();
      _old = false;
      _failed = false;
      if (other) {
        _reply = null;
        _error = null;
        _busy = false;
      }
      _load();
    }
  }

  Future<void> _load() async {
    _retry?.cancel();
    _retry = null;
    final api = widget.api, to = widget.to;
    final load = ++_loads;
    bool stale() => !mounted || load != _loads || widget.api != api || widget.to != to;
    api.stateHost().then<String?>((h) => h, onError: (_) => null).then((h) {
      if (stale()) return;
      setState(() => _host = h);
    });
    try {
      final r = await api.stateService(to: to);
      if (stale()) return;
      setState(() {
        _reply = r;
        _failed = false;
      });
    } catch (e) {
      if (stale()) return;
      final why = e is ServiceException ? e.message : '$e';
      _old = _permanent.any(why.contains);
      setState(() {
        _failed = true;
        _reply = null;
      });
      _retry?.cancel();
      _retry = _old ? null : Timer(_retryEvery, _load);
    }
  }

  /// Where the network's center service already runs, other than [target]: asked afresh, so a turn-on warns even
  /// before the row's own look-up came back. Null when there is none (or the ask failed).
  Future<String?> _otherHost(String? target) async {
    final h = await widget.api.stateHost().then<String?>((h) => h, onError: (_) => null);
    return h != null && h != target ? h : null;
  }

  /// Turning on a second center: the user says yes first.
  Future<bool> _confirmSecond(String host) async {
    final w = context.uiMWords;
    final where = host == widget.localId ? w.stateServiceThisDevice : widget.nameOf(host);
    return await showDialog<bool>(
          context: context,
          animationStyle: popupMotion(context),
          builder: (ctx) => AlertDialog(
            title: Text(w.stateServiceSecondTitle),
            content: SizedBox(
              width: 380,
              child: Text(w.stateServiceSecondBody(where)),
            ),
            actions: [
              RappButton.secondary(
                  key: const Key('center-second-cancel'), label: ctx.commonWords.cancel, onPressed: () => Navigator.pop(ctx, false)),
              RappButton.primary(
                  key: const Key('center-second-ok'), label: w.stateServiceTurnOnAnyway, onPressed: () => Navigator.pop(ctx, true)),
            ],
          ),
        ) ??
        false;
  }

  Future<void> _set(bool v) async {
    final api = widget.api, to = widget.to;
    final w = context.uiMWords;
    if (v) {
      setState(() => _busy = true);
      final other = await _otherHost(to ?? widget.localId);
      if (!mounted || widget.api != api || widget.to != to) return;
      setState(() {
        _busy = false;
        if (other != null) _host = other;
      });
      if (other != null && !await _confirmSecond(other)) return;
      if (!mounted || widget.api != api || widget.to != to) return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final r = await api.stateService(to: to, on: v);
      if (!mounted || widget.api != api || widget.to != to) return;
      setState(() => _reply = r);
    } catch (e) {
      if (!mounted || widget.api != api || widget.to != to) return;
      setState(() => _error = v ? w.stateServiceOnFailed(shareErrorText(e)) : w.stateServiceOffFailed(shareErrorText(e)));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
    // Where the one in the network sits may have changed.
    api.stateHost().then<String?>((h) => h, onError: (_) => null).then((h) {
      if (mounted && widget.api == api && widget.to == to) setState(() => _host = h);
    });
  }

  String? _status(Map<String, Object?> r) {
    final w = context.uiMWords;
    if (r['on'] != true) return null;
    final err = r['error'];
    if (err is String && err.isNotEmpty) {
      return serviceWordNow(r['error_code'] is String ? r['error_code'] as String : null, argsOf(r['error_args'])) ?? err;
    }
    if (r['running'] == true && r['port'] != null) return w.stateServiceRunning('${r['port']}');
    return w.stateServiceStarting;
  }

  @override
  Widget build(BuildContext context) {
    final r = _reply;
    if (_failed || r == null) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final status = _status(r);
    final target = widget.to ?? widget.localId;
    final host = _host;
    final elsewhere = host != null && host != target;
    final lines = [
      ?status,
      if (elsewhere) w.stateServiceElsewhere(host == widget.localId ? w.stateServiceThisDevice : widget.nameOf(host)),
    ];
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      RappSwitchRow(
        label: w.stateServiceLabel,
        value: r['on'] == true,
        onChanged: _busy ? null : _set,
      ),
      for (final l in lines)
        Padding(padding: const EdgeInsets.symmetric(horizontal: 4), child: Text(l, style: TextStyle(color: t.muted))),
      if (_error case final e?)
        Padding(padding: const EdgeInsets.symmetric(horizontal: 4), child: Text(e, style: TextStyle(color: t.accent))),
    ]);
  }
}
