import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/host_avatar.dart';

void main() {
  test('one character, Latin uppercased', () {
    expect(initialOf('Taichi Mori'), 'T');
    expect(initialOf('ada'), 'A');
    expect(initialOf('太一'), '太');
  });

  test('the hue is FNV-1a 32 of the UTF-8 name, mod 360', () {
    expect(avatarHue('Taichi Mori'), 94);
    expect(avatarHue('太一'), 138);
  });

  testWidgets('without a picture: white initial on HSL(hue, 45%, 45%)', (tester) async {
    await tester.pumpWidget(const MaterialApp(home: Center(child: HostAvatar(name: 'Taichi Mori', size: 56))));
    expect(find.text('T'), findsOneWidget);
    expect(tester.widget<Text>(find.text('T')).style?.color, Colors.white);
    final box = tester.widget<ColoredBox>(find.descendant(of: find.byType(HostAvatar), matching: find.byType(ColoredBox)));
    expect(box.color, HSLColor.fromAHSL(1, 94, 0.45, 0.45).toColor());
  });
}
