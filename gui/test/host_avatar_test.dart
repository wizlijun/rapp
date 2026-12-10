import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/host_avatar.dart';
import 'package:rapp/ui/tokens.dart';

Widget _app(RappTheme theme, Widget child) =>
    MaterialApp(theme: themeDataFor(theme), home: Center(child: child));

MazePainter _painter(WidgetTester tester) {
  final cp = tester.widget<CustomPaint>(find.descendant(of: find.byType(HostAvatar), matching: find.byType(CustomPaint)));
  return cp.painter! as MazePainter;
}

void main() {
  testWidgets('default_avatar_is_a_themed_maze', (tester) async {
    await tester.pumpWidget(_app(RappTheme.avatar, const HostAvatar(name: 'Taichi Mori', size: 56)));
    final holo = _painter(tester).t.on;
    expect(find.descendant(of: find.byType(HostAvatar), matching: find.byType(Text)), findsNothing);
    await tester.pumpWidget(_app(RappTheme.matrix, const HostAvatar(name: 'Taichi Mori', size: 56)));
    await tester.pumpAndSettle();
    expect(_painter(tester).t.on, isNot(holo));
  });

  testWidgets('maze_seed_is_id', (tester) async {
    await tester.pumpWidget(_app(RappTheme.avatar, const HostAvatar(name: 'A', id: 'dev-1', size: 56)));
    expect(_painter(tester).seed, 'dev-1');
    await tester.pumpWidget(_app(RappTheme.avatar, const HostAvatar(name: 'B', id: 'dev-1', size: 56)));
    expect(_painter(tester).seed, 'dev-1');
    await tester.pumpWidget(_app(RappTheme.avatar, const HostAvatar(name: 'Ada', size: 56)));
    expect(_painter(tester).seed, 'Ada');
  });

  test('maze_rings_by_size', () {
    expect(mazeRings(128), 5);
    expect(mazeRings(56), 4);
    expect(mazeRings(22), 2);
  });
}
