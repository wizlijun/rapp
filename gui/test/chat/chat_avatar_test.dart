import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_avatar.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/ui/tokens.dart';

ChatHost h(ChatStatus s) => ChatHost(device: 'mac2', deviceName: 'mac2', name: '森·太一', status: s);

Widget app(RappTheme th, Widget child) =>
    MaterialApp(theme: themeDataFor(th), home: Scaffold(body: Center(child: child)));

/// The ring round the avatar: the outer Container's border.
BorderSide ringOf(WidgetTester tester) {
  final c = tester.widgetList<Container>(find.descendant(of: find.byType(ChatAvatar), matching: find.byType(Container))).firstWhere(
      (c) => c.decoration is BoxDecoration && (c.decoration as BoxDecoration).border != null);
  return ((c.decoration as BoxDecoration).border! as Border).top;
}

void main() {
  for (final th in [RappTheme.matrix, RappTheme.paper]) {
    group(th.name, () {
      testWidgets('one mark for each state, in the middle (spec §5.3)', (tester) async {
        final keys = {
          ChatStatus.needsYou: 'chat-mark-needs-you',
          ChatStatus.news: 'chat-mark-news',
          ChatStatus.working: 'chat-mark-working',
          ChatStatus.idle: 'chat-mark-idle',
          ChatStatus.offline: 'chat-mark-offline',
        };
        for (final e in keys.entries) {
          await tester.pumpWidget(app(th, ChatAvatar(key: ValueKey(e.key), host: h(e.key), size: 40)));
          expect(find.byKey(Key(e.value)), findsOneWidget, reason: '${e.key}');
          for (final other in keys.values.where((k) => k != e.value)) {
            expect(find.byKey(Key(other)), findsNothing);
          }
          expect(tester.getCenter(find.byKey(Key(e.value))), tester.getCenter(find.byType(ChatAvatar)));
          expect(tester.getSize(find.byType(ChatAvatar)), const Size(40, 40), reason: 'as big whatever the state (U8)');
        }
      });

      testWidgets('rings: 等你 accent and thick; 有话说 brighter and thicker; offline not the accent', (tester) async {
        Future<BorderSide> ring(ChatStatus s) async {
          await tester.pumpWidget(app(th, ChatAvatar(key: ValueKey(s), host: h(s), size: 40)));
          return ringOf(tester);
        }
        final idle = await ring(ChatStatus.idle), working = await ring(ChatStatus.working);
        final news = await ring(ChatStatus.news), waits = await ring(ChatStatus.needsYou), off = await ring(ChatStatus.offline);
        final tk = RappTokens.of(tester.element(find.byType(ChatAvatar)));
        expect(working.color, idle.color, reason: 'at work: the ring as it is');
        expect(working.width, idle.width);
        expect(news.width, greaterThan(idle.width));
        expect(news.color, tk.on);
        expect(waits.color, tk.attention);
        expect(waits.width, greaterThan(news.width));
        expect(off.color, isNot(tk.attention), reason: 'offline is the triangle and the dimming, not a ring like 等你');
        expect(off.width, idle.width);
      });

      testWidgets('offline: the whole avatar dimmed, the triangle not', (tester) async {
        await tester.pumpWidget(app(th, ChatAvatar(host: h(ChatStatus.offline), size: 40)));
        final dim = find.descendant(of: find.byType(ChatAvatar), matching: find.byType(Opacity));
        final grey = find.descendant(of: find.byType(ChatAvatar), matching: find.byType(ColorFiltered));
        if (th == RappTheme.paper) {
          expect(dim, findsNothing, reason: 'e-ink cannot dim');
          expect(grey, findsOneWidget, reason: 'grey instead, as the canvas does');
        } else {
          expect(tester.widget<Opacity>(dim).opacity, lessThan(.6));
          expect(find.descendant(of: dim, matching: find.byKey(const Key('chat-mark-offline'))), findsNothing);
        }
        await tester.pumpWidget(app(th, ChatAvatar(key: const Key('idle'), host: h(ChatStatus.idle), size: 40)));
        expect(find.descendant(of: find.byType(ChatAvatar), matching: find.byType(Opacity)), findsNothing);
      });
    });
  }
}
