// The 「不锁屏」 switch (no-lock spec §7): one per computer, in the middle of its 桌面 card (the open desktop session
// or the 常用 desktop), on the card's own line. It shows only when the device's load carries `no_lock` (it can do
// it) and the device has a 桌面 card; a long press (or hovering, with a mouse) shows what it does now.
// Off, it is a quiet lock; a tap turns it into an open lock and 「不锁屏」 in the warn colour, and a tap turns it back.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../load_model.dart';
import 'tokens.dart';

/// How long a value the device took stays on the switch while its snapshots still say otherwise.
const noLockPendingFor = Duration(seconds: 15);

/// What the device does now, for the long-press hint: not what the switch was just asked.
List<String> noLockHint(DeviceLoad load, {required bool mac, UiML10n? w}) {
  w ??= uiMNow;
  return load.noLock != true
      ? [w.noLockOffHint]
      : load.noLockHeld
          ? [w.noLockHeld, if (mac) w.noLockLid]
          : [w.noLockRetrying];
}

/// The switch is on but the device could not hold it: the hint is a warning, and the word is the warn colour.
bool noLockTrouble(DeviceLoad load) => load.noLock == true && !load.noLockHeld;

/// The switch for a card of [app] on device [id]: on the 桌面 card (`desktop:`) of a device that can do it, else
/// null (every other card, and a device whose load has no `no_lock`).
Widget? noLockFor(
  String app, {
  required String id,
  required DeviceLoad? load,
  required bool mac,
  required Future<void> Function(bool on) onSet,
  required void Function(String words) say,
}) =>
    app != 'desktop:' || load?.noLock == null
        ? null
        : NoLockToggle(id: id, load: load, mac: mac, onSet: onSet, say: say);

class NoLockToggle extends StatefulWidget {
  const NoLockToggle({
    super.key,
    required this.id,
    required this.load,
    required this.mac,
    required this.onSet,
    required this.say,
  });

  /// The device id, for the keys.
  final String id;
  final DeviceLoad? load;

  /// The device is a Mac: the lid line in the hint.
  final bool mac;

  /// Asks the device; a refusal or failure is thrown.
  final Future<void> Function(bool on) onSet;
  final void Function(String words) say;

  @override
  State<NoLockToggle> createState() => _NoLockToggleState();
}

class _NoLockToggleState extends State<NoLockToggle> {
  /// A request is in flight: the switch keeps its value and takes no taps.
  bool _busy = false;

  /// What the device took, shown until a snapshot says the same, or [noLockPendingFor] passes without one.
  bool? _pending;
  Timer? _pendingTimer;

  @override
  void didUpdateWidget(NoLockToggle old) {
    super.didUpdateWidget(old);
    // Reused for another device (a list that changed): nothing of the last one's carries over.
    if (old.id != widget.id) {
      _dropPending();
      _busy = false;
      return;
    }
    if (_pending != null && widget.load?.noLock == _pending) _dropPending();
  }

  @override
  void dispose() {
    _pendingTimer?.cancel();
    super.dispose();
  }

  void _dropPending() {
    _pendingTimer?.cancel();
    _pendingTimer = null;
    _pending = null;
  }

  Future<void> _set(bool on) async {
    final id = widget.id;
    final w = context.uiMWords, common = context.commonWords;
    setState(() => _busy = true);
    try {
      await widget.onSet(on);
      if (!mounted || widget.id != id) return;
      _dropPending();
      if (widget.load?.noLock != on) {
        _pending = on;
        _pendingTimer = Timer(noLockPendingFor, () {
          if (mounted) setState(_dropPending);
        });
      }
    } catch (e) {
      widget.say('$e'.contains('not supported') ? w.noLockNotSupported : common.failed('$e'));
    } finally {
      if (mounted && widget.id == id) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final load = widget.load;
    final on = load?.noLock;
    if (load == null || on == null) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final value = _pending ?? on;
    final onChanged = _busy ? null : _set;
    final trouble = noLockTrouble(load);
    final hint = noLockHint(load, mac: widget.mac, w: w).join('\n');
    // On (and on but not held) is something to notice: the warn colour. Off is the quiet default, a lock.
    final colour = value || trouble ? t.warn : t.muted;
    final word = Theme.of(context).textTheme.bodySmall?.copyWith(color: colour);
    final tap = onChanged == null ? null : () => onChanged(!value);
    // Its own tap target: a tap on the lock or the word flips it and never opens the card under it.
    return Tooltip(
      key: Key('no-lock-${widget.id}'),
      message: hint,
      triggerMode: TooltipTriggerMode.longPress,
      child: Semantics(
        button: true,
        toggled: value,
        enabled: tap != null,
        label: w.noLockLabel,
        hint: hint,
        onTap: tap,
        excludeSemantics: true,
        child: GestureDetector(
          key: Key('no-lock-tap-${widget.id}'),
          behavior: HitTestBehavior.opaque,
          onTap: tap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 6),
            child: SizedBox(
              height: 24,
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                Icon(value ? Icons.lock_open : Icons.lock_outline,
                    key: Key('no-lock-switch-${widget.id}'), size: 16, color: colour),
                if (value) ...[
                  const SizedBox(width: 3),
                  Text(w.noLockLabel, key: Key('no-lock-word-${widget.id}'), maxLines: 1, style: word),
                ],
              ]),
            ),
          ),
        ),
      ),
    );
  }
}
