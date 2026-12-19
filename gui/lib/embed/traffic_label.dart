// The top bar's traffic label: the four bars (design language: bars lit = --on, dark = --line); the
// rate and what is weak sit atop its menu, so the bar stays short.
import 'package:flutter/material.dart';

import 'dart:math' as math;

import '../hub_client.dart';
import '../l10n/embed/embed_words.dart';
import '../l10n/words.dart';
import '../ui/net_marker.dart' show netDimAlpha, weakRttMs;
import '../ui/tokens.dart';

/// The two segments of a relayed session's round trip (spec 2026-11-14-rapp-network-status §4.2):
/// this device to the relay ([local], the network marker's) and, worked out, the relay to the other
/// device ([peer] = whole − local). Null where a part is not known.
typedef Segments = ({int? whole, int? local, int? peer});

Segments segments({required String path, int? wholeMs, NetStatus? net}) {
  final local = path == 'relay' && net != null && net.level != NetLevel.down ? net.rttMs : null;
  final peer = wholeMs != null && local != null ? math.max(0, wholeMs - local) : null;
  return (whole: wholeMs, local: local, peer: peer);
}

/// The word after the rate: which end is weak when the path tells (relayed sessions only), else
/// the saving level A is at; null when all is well.
String? trafficWord({required int saving, bool localWeak = false, bool peerWeak = false}) {
  if (localWeak && peerWeak) return embedNow.trafficLabelWeakBoth;
  if (localWeak) return embedNow.trafficLabelWeakHere;
  if (peerWeak) return embedNow.trafficLabelWeakPeer;
  if (saving > 0) return embedNow.trafficLabelSaving(saving);
  return null;
}

/// [trafficWord] for a session on [path] with its round trip [wholeMs] and saving level.
String? sessionTrafficWord({required String path, required int saving, int? wholeMs, NetStatus? net}) {
  if (path != 'relay') return trafficWord(saving: saving);
  final seg = segments(path: path, wholeMs: wholeMs, net: net);
  final localWeak = net?.level == NetLevel.weak;
  final peerWeak = seg.peer != null ? seg.peer! >= weakRttMs : false;
  return trafficWord(saving: saving, localWeak: localWeak, peerWeak: peerWeak);
}

/// The stream menu's first row: `流量 12.3 KB/s`, and the [word] after it when there is one.
String trafficRow(int bytesPerSecond, String? word) =>
    [embedNow.trafficLabelRate(formatRate(bytesPerSecond)), ?word].join(' · ');

/// The 会话 group's first row after `路径 中继 · 活动`: `整条路 420ms（本机 80 · 对方约 340）` on the
/// relay (`整条路 未知` with no round trip yet, no brackets without the local part), the round trip
/// alone on a LAN or direct path, nothing when that is not known.
String? pathDetail({required String path, int? wholeMs, NetStatus? net}) {
  if (path != 'relay') return wholeMs == null ? null : '${wholeMs}ms';
  final seg = segments(path: path, wholeMs: wholeMs, net: net);
  if (seg.whole == null) return embedNow.trafficLabelRoundTripUnknown;
  if (seg.local == null) return embedNow.trafficLabelRoundTrip(seg.whole!);
  return embedNow.trafficLabelRoundTripSplit(seg.whole!, seg.local!, seg.peer!);
}

/// How many of the four bars are lit for [bytesPerSecond] (KB = 1000 B).
int levelBars(int bytesPerSecond) {
  if (bytesPerSecond <= 0) return 0;
  if (bytesPerSecond < 5000) return 1;
  if (bytesPerSecond < 30000) return 2;
  if (bytesPerSecond < 100000) return 3;
  return 4;
}

/// "0 KB/s", "12.3 KB/s", "1.5 MB/s" (same as RappCore's `formatRate`).
String formatRate(int bytes) {
  if (bytes <= 0) return '0 KB/s';
  final kb = bytes / 1000;
  if (kb < 1000) return '${kb.toStringAsFixed(1)} KB/s';
  return '${(kb / 1000).toStringAsFixed(1)} MB/s';
}

/// The four bars alone, iOS-style in a 13×13 square like the network marker: rounded, rising
/// evenly to the full height; lit = `--on`, the rest the same colour dimmed as the marker's are.
/// Paper draws nothing see-through: an unlit bar is a short grey stub at the foot, told apart by its shape.
class LevelBars extends StatelessWidget {
  const LevelBars(this.bytesPerSecond, {super.key, this.ink});

  final int bytesPerSecond;

  /// Paper only: the bars on a solid block (the open button), lit and unlit alike.
  final Color? ink;

  /// The square's side, the bars' width and the gap between them: 4 × 2.5 + 3 × 1 = 13 — the
  /// wifi fan's ink height beside it, so the two share a top and a bottom.
  static const size = 13.0;
  static const count = 4;
  static const barWidth = 2.5;
  static const barGap = 1.0;

  /// Bar [i]'s height: 4, 7, 10, 13.
  static double barHeight(int i) => 4.0 + 3 * i;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final lit = levelBars(bytesPerSecond);
    return SizedBox.square(
      dimension: size,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          for (var i = 0; i < count; i++)
            Padding(
              padding: EdgeInsets.only(right: i < count - 1 ? barGap : 0),
              child: Container(
                key: Key('bar$i'),
                width: barWidth,
                height: t.eink && i >= lit ? t.stroke : barHeight(i),
                decoration: BoxDecoration(
                  color: t.eink
                      ? (ink ?? (i < lit ? t.on : t.muted))
                      : (i < lit ? t.on : t.on.withValues(alpha: netDimAlpha)),
                  borderRadius: BorderRadius.circular(0.8),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// The traffic button: the bars alone, 48 wide; its menu starts with [trafficRow].
class TrafficLabel extends StatelessWidget {
  const TrafficLabel({
    super.key,
    required this.bytesPerSecond,
    required this.open,
    required this.onTap,
    this.onSecondaryTap,
    this.word,
  });

  /// The label's width in the top bar.
  static const width = 48.0;

  final int bytesPerSecond;

  /// What is weak, or the saving level ([trafficWord]); told to the screen reader, shown in the menu.
  final String? word;

  /// The stream menu is open: the selected style.
  final bool open;
  final VoidCallback onTap;
  final VoidCallback? onSecondaryTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final radius = BorderRadius.circular(t.r);
    return Semantics(
      button: true,
      selected: open,
      label: context.embedWords.trafficLabelOpenMenu(trafficRow(bytesPerSecond, word)),
      excludeSemantics: true,
      onTap: onTap,
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          onTap: onTap,
          onSecondaryTap: onSecondaryTap,
          borderRadius: radius,
          child: Container(
            constraints: const BoxConstraints(minHeight: 48, minWidth: width, maxWidth: width),
            // Paper: open is a solid black block, the bars white on it.
            decoration: open
                ? (t.eink
                    ? BoxDecoration(color: t.pickFill, borderRadius: radius, border: t.frame(t.pickFill))
                    : t.raiseBox(border: t.select))
                : BoxDecoration(borderRadius: radius, border: t.frame(Colors.transparent)),
            child: Center(heightFactor: 1, child: LevelBars(bytesPerSecond, ink: t.eink && open ? t.pickInk : null)),
          ),
        ),
      ),
    );
  }
}
