import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/ui/tokens.dart';

final _now = DateTime.fromMillisecondsSinceEpoch(10000 * 1000);

Widget _app(Widget child) => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Center(child: child));

MetricBarPainter _painter(WidgetTester tester, [Finder? within]) {
  final cp = tester.widget<CustomPaint>(within == null ? find.byKey(const Key('metric-bar')) : find.descendant(of: within, matching: find.byKey(const Key('metric-bar'))));
  return cp.painter! as MetricBarPainter;
}

Metric _m(double value, {String level = 'ok', bool stale = false, int at = 9990}) => Metric.fromJson({
      'who': 'd1', 'name': 'load', 'abbr': 'LD', 'value': value, 'level': level, 'at': at, 'ttl': 300,
      'from': 'builtin', 'stale': stale,
    })!;

void main() {
  final t = tokensFor(RappTheme.matrix);

  testWidgets('danger_is_red_warn_is_not', (tester) async {
    for (final (level, want) in [('danger', t.danger), ('warn', t.on), ('ok', t.on)]) {
      await tester.pumpWidget(_app(MetricBar(slot: MetricSlot('load', _m(40, level: level)), width: 56, now: _now)));
      expect(_painter(tester).color, want, reason: level);
      expect(_painter(tester).empty, isFalse);
      expect(find.byKey(const Key('metric-aside')), findsNothing, reason: 'a current one says nothing beside it');
    }
    expect(find.text('LD'), findsOneWidget);
  });

  test('tiny_value_keeps_a_dot', () {
    expect(metricFillWidth(40, 0), metricBarHeight);
    expect(metricFillWidth(40, .01), metricBarHeight);
    expect(metricFillWidth(40, .5), 20);
    expect(metricFillWidth(40, 1.2), 40);
    expect(metricFillWidth(3, 0), 3, reason: 'never wider than the track');
  });

  testWidgets('stale_is_grey_with_age', (tester) async {
    await tester.pumpWidget(_app(MetricBar(slot: MetricSlot('load', _m(80, level: 'danger', stale: true, at: 10000 - 12 * 60)), width: 120, now: _now)));
    expect(_painter(tester).color, t.muted, reason: 'grey, even when it said 危险');
    expect(find.text('12 分钟前'), findsOneWidget);
    await tester.pumpWidget(_app(MetricBar(slot: MetricSlot('load', _m(80, stale: true, at: 10000 - 3 * 3600)), width: 120, now: _now)));
    expect(find.text('3 小时前'), findsOneWidget);
  });

  testWidgets('Paper: the track is an outline, so 40 does not look like a full bar', (tester) async {
    final p = tokensFor(RappTheme.paper);
    await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.paper), home: Center(child: MetricBar(slot: MetricSlot('load', _m(40)), width: 56, now: _now))));
    expect(_painter(tester).outline, isTrue);
    expect(_painter(tester).track, isNot(_painter(tester).color));
    expect(_painter(tester).track, p.line);
    await tester.pumpWidget(_app(MetricBar(slot: MetricSlot('load', _m(40)), width: 56, now: _now)));
    await tester.pumpAndSettle(); // the theme's change animates
    expect(_painter(tester).outline, isFalse);
  });

  testWidgets('missing_is_an_empty_slot', (tester) async {
    await tester.pumpWidget(_app(const MetricBar(slot: MetricSlot('quota', null), width: 120)));
    expect(_painter(tester).empty, isTrue);
    expect(find.text('还没接入'), findsOneWidget);
    expect(find.text('TK'), findsOneWidget, reason: "rApp's own keep their abbreviation");
    await tester.pumpWidget(_app(const MetricBar(slot: MetricSlot(null, null), width: 120)));
    expect(_painter(tester).empty, isTrue);
    expect(find.text('还没接入'), findsOneWidget);
  });

  testWidgets('a board gives two places per avatar', (tester) async {
    final board = MetricBoard.fromJson({
      'metrics': [
        {'who': 'me', 'name': 'sleep', 'abbr': 'SL', 'value': 62, 'level': 'ok', 'at': 9990, 'ttl': 21600, 'from': 'put'},
        {'who': 'd1', 'name': 'load', 'abbr': 'LD', 'value': 72, 'level': 'ok', 'at': 9990, 'ttl': 300, 'from': 'builtin'},
        {'who': 'd1', 'bad': true},
      ],
      'pick': {'me': ['sleep', 'mood'], 'd1': ['load', 'quota']},
    });
    expect(board.metrics.length, 2);
    final me = board.slots('me');
    expect((me[0].metric?.abbr, me[1].name, me[1].metric), ('SL', 'mood', null));
    final d1 = board.slots('d1');
    expect((d1[0].metric?.value, d1[1].abbr, d1[1].metric), (72.0, 'TK', null));
    // Nothing known about a device: its default two, both 还没接入; the owner with nothing pushed: two empty places.
    expect([for (final s in board.slots('d2')) s.abbr], ['LD', 'TK']);
    expect([for (final s in const MetricBoard().slots('me')) s.metric], [null, null]);

    await tester.pumpWidget(_app(MetricBars(board: board, who: 'd1', width: 120, now: _now)));
    expect(_painter(tester, find.byKey(const Key('metric-d1-0'))).empty, isFalse);
    expect(_painter(tester, find.byKey(const Key('metric-d1-1'))).empty, isTrue);
    expect(tester.getSize(find.byKey(const Key('metric-d1-0'))).width, 120, reason: 'as wide as the avatar');
  });
}
