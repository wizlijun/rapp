// The two bars over an avatar (roundtable spec §10): what is left of a metric, its 2-character abbreviation on the left.
// Shared by the roundtable's cards (S4) and the chat page's top bar (S3). The data is `rapp metric ls`'s reply
// (`metric_ls`): the levels come from whoever worked the metric out, never worked out again here.
import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';

enum MetricLevel { ok, warn, danger }

MetricLevel _level(Object? v) => switch (v) {
      'danger' => MetricLevel.danger,
      'warn' => MetricLevel.warn,
      _ => MetricLevel.ok,
    };

/// One metric as `metric_ls` lists it.
@immutable
class Metric {
  const Metric({
    required this.who,
    required this.name,
    required this.abbr,
    required this.value,
    this.level = MetricLevel.ok,
    this.note,
    required this.at,
    this.ttl = 0,
    this.stale = false,
    this.builtin = false,
  });

  /// `me` (the owner) or a device id.
  final String who;
  final String name;

  /// Two characters, shown left of the bar.
  final String abbr;

  /// 0–100, the higher the better: what is left.
  final double value;
  final MetricLevel level;
  final String? note;

  /// When it was measured, Unix seconds; how long it counts as current.
  final int at, ttl;

  /// Past its `ttl`: grey, with its age, never shown as a current number.
  final bool stale;

  /// rApp's own (`LD`, `TK`), not pushed from outside.
  final bool builtin;

  static Metric? fromJson(Object? v) {
    if (v is! Map) return null;
    final who = v['who'], name = v['name'], abbr = v['abbr'], value = v['value'];
    if (who is! String || name is! String || abbr is! String || value is! num) return null;
    final note = v['note'];
    return Metric(
      who: who,
      name: name,
      abbr: abbr,
      value: value.toDouble().clamp(0, 100).toDouble(),
      level: _level(v['level']),
      note: note is String && note.isNotEmpty ? note : null,
      at: (v['at'] as num?)?.toInt() ?? 0,
      ttl: (v['ttl'] as num?)?.toInt() ?? 0,
      stale: v['stale'] == true,
      builtin: v['from'] == 'builtin',
    );
  }
}

/// One of the two places over an avatar: the metric picked for it, or none yet (还没接入). [abbr] is known for rApp's own
/// two even when they have no data.
@immutable
class MetricSlot {
  const MetricSlot(this.name, this.metric);
  final String? name;
  final Metric? metric;

  String get abbr => metric?.abbr ?? switch (name) { 'load' => 'LD', 'quota' => 'TK', _ => '' };
}

/// `metric_ls`'s reply: every metric and what each avatar shows.
@immutable
class MetricBoard {
  const MetricBoard({this.metrics = const [], this.pick = const {}, this.raw = const {}});

  final List<Metric> metrics;

  /// The names shown over each `who`'s avatar, in order; the service fills in the defaults.
  final Map<String, List<String>> pick;

  /// The map [fromJson] got, as it came: what the character round table is fed. A board made in code: none.
  final Map<String, Object?> raw;

  static MetricBoard fromJson(Object? v) {
    if (v is! Map) return const MetricBoard();
    final ms = [for (final m in (v['metrics'] as List?) ?? const []) ?Metric.fromJson(m)];
    final p = <String, List<String>>{};
    final pick = v['pick'];
    if (pick is Map) {
      for (final e in pick.entries) {
        if (e.key is String && e.value is List) p[e.key as String] = [for (final n in e.value as List) if (n is String) n];
      }
    }
    return MetricBoard(metrics: ms, pick: p, raw: v.cast<String, Object?>());
  }

  /// Always two places for [who]: the picked metrics, the rest 还没接入. A Host's default is `load`, `quota`.
  List<MetricSlot> slots(String who) {
    final names = pick[who] ?? (who == 'me' ? const <String>[] : const ['load', 'quota']);
    final out = [
      for (final n in names.take(2)) MetricSlot(n, metrics.where((m) => m.who == who && m.name == n).firstOrNull),
    ];
    while (out.length < 2) {
      out.add(const MetricSlot(null, null));
    }
    return out;
  }
}

/// The bar's height; the shortest fill is a dot this wide.
const metricBarHeight = 5.0;

/// How wide the fill is on a track [width] wide for [fraction] (0–1) left: never less than a dot, so a nearly empty one
/// is still seen (spec §10.1).
double metricFillWidth(double width, double fraction) {
  if (width <= 0) return 0;
  final w = width * fraction.clamp(0.0, 1.0);
  return w < metricBarHeight ? metricBarHeight.clamp(0.0, width) : w;
}

/// 「12 分钟前」 for a metric measured at [at] (Unix seconds), seen at [now].
String metricAge(ChatL10n w, int at, DateTime now) {
  final s = now.millisecondsSinceEpoch ~/ 1000 - at;
  if (s < 60) return w.metricJustNow;
  if (s < 3600) return w.metricMinutesAgo(s ~/ 60);
  if (s < 86400) return w.metricHoursAgo(s ~/ 3600);
  return w.metricDaysAgo(s ~/ 86400);
}

/// Draws the track and its fill, both with round ends. [empty]: the track only, as an outline (还没接入).
class MetricBarPainter extends CustomPainter {
  const MetricBarPainter(
      {required this.fraction, required this.color, required this.track, this.empty = false, this.stroke = 1, this.outline = false});

  final double fraction;
  final Color color, track;
  final bool empty;
  final double stroke;

  /// The track as an outline under the fill (Paper: a colour is never faded, so a faint track would be the fill's colour
  /// and a bar would look full whatever it says).
  final bool outline;

  @override
  void paint(Canvas canvas, Size size) {
    final r = Radius.circular(size.height / 2);
    final whole = RRect.fromRectAndRadius(Offset.zero & size, r);
    if (empty) {
      canvas.drawRRect(
        whole.deflate(stroke / 2),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = stroke
          ..color = track,
      );
      return;
    }
    final w = metricFillWidth(size.width, fraction);
    if (outline) {
      // The frame first, the fill over it: what is left is solid, the rest an empty frame.
      canvas.drawRRect(
        whole.deflate(stroke / 2),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = stroke
          ..color = track,
      );
      canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(0, 0, w, size.height), r), Paint()..color = color);
      return;
    }
    canvas.drawRRect(whole, Paint()..color = track);
    canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(0, 0, w, size.height), r), Paint()..color = color);
  }

  @override
  bool shouldRepaint(MetricBarPainter old) =>
      old.fraction != fraction ||
      old.color != color ||
      old.track != track ||
      old.empty != empty ||
      old.stroke != stroke ||
      old.outline != outline;
}

/// One bar: 「LD ▓▓▓▓▓░░」, as wide as the avatar ([width]). The theme's own colour, red when the source says 危险
/// (注意 stays the same colour, only short); grey with its age once stale; an empty slot with 还没接入 without data.
class MetricBar extends StatelessWidget {
  const MetricBar({super.key, required this.slot, required this.width, this.now, this.abbr = true, this.aside = true});

  final MetricSlot slot;
  final double width;

  /// The 2 characters on the left; false on the phone's chat list (spec §7.1: short, no abbreviation).
  final bool abbr;

  /// 「还没接入」 or the age on the right; false where [MetricBars.compact] says it once under both.
  final bool aside;

  /// For tests; the clock's now otherwise.
  final DateTime? now;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final m = slot.metric;
    final small = TextStyle(fontSize: t.textSize * .72, color: t.muted, height: 1);
    final label = Text(slot.abbr, key: const Key('metric-abbr'), style: small.copyWith(color: m == null || m.stale ? t.muted : t.text));
    final colour = m == null
        ? t.line
        : m.stale
            ? t.muted
            : m.level == MetricLevel.danger
                ? t.danger
                : t.on;
    final bar = CustomPaint(
      key: const Key('metric-bar'),
      painter: MetricBarPainter(
        fraction: (m?.value ?? 0) / 100,
        color: colour,
        track: m == null || t.eink ? t.line : t.fade(colour, .22),
        empty: m == null,
        stroke: t.stroke,
        outline: t.eink,
      ),
      size: const Size(double.infinity, metricBarHeight),
    );
    final aside = m == null ? w.metricNotLinked : (m.stale ? metricAge(w, m.at, now ?? clock.now()) : null);
    return Semantics(
      label: m == null ? '${slot.abbr} ${w.metricNotLinked}' : w.metricLeft(slot.abbr, m.value.round()),
      excludeSemantics: true,
      child: SizedBox(
        width: width,
        child: Row(children: [
          if (abbr && slot.abbr.isNotEmpty) ...[label, const SizedBox(width: 3)],
          Expanded(child: SizedBox(height: metricBarHeight, child: bar)),
          if (this.aside && aside != null) ...[
            const SizedBox(width: 3),
            Flexible(
              flex: 2,
              child: Text(aside, key: const Key('metric-aside'), style: small, maxLines: 1, overflow: TextOverflow.ellipsis, softWrap: false),
            ),
          ],
        ]),
      ),
    );
  }
}

/// The two bars over one avatar, one above the other.
class MetricBars extends StatelessWidget {
  const MetricBars({super.key, required this.board, required this.who, required this.width, this.now, this.compact = false, this.abbr = true});

  final MetricBoard board;
  final String who;
  final double width;
  final DateTime? now;

  /// The phone's chat list: no words beside the bars; one small line under both says 「还没接入」 (one of them has never
  /// had data) or how old they are (one is stale).
  final bool compact;
  final bool abbr;

  @override
  Widget build(BuildContext context) {
    final slots = board.slots(who);
    final bars = [
      MetricBar(key: Key('metric-$who-0'), slot: slots[0], width: width, now: now, abbr: abbr, aside: !compact),
      const SizedBox(height: 3),
      MetricBar(key: Key('metric-$who-1'), slot: slots[1], width: width, now: now, abbr: abbr, aside: !compact),
    ];
    if (!compact) return Column(mainAxisSize: MainAxisSize.min, children: bars);
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final stale = [for (final s in slots) if (s.metric case final m? when m.stale) m];
    final note = slots.any((s) => s.metric == null)
        ? w.metricNotLinked
        : stale.isEmpty
            ? null
            : metricAge(w, stale.map((m) => m.at).reduce((a, b) => a < b ? a : b), now ?? clock.now());
    return Column(mainAxisSize: MainAxisSize.min, children: [
      ...bars,
      if (note != null)
        SizedBox(
          width: width,
          child: Padding(
            padding: const EdgeInsets.only(top: 2),
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Text(note, key: Key('metric-$who-note'), maxLines: 1, style: TextStyle(fontSize: t.textSize * .62, color: t.muted, height: 1)),
            ),
          ),
        ),
    ]);
  }
}
