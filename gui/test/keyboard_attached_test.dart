import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/keyboard_attached.dart';

class _Fake extends IosChannel {
  bool answer = true;
  int asked = 0;
  final ctl = StreamController<String>.broadcast(sync: true);

  @override
  Future<bool> hardwareKeyboardAttached() async {
    asked++;
    return answer;
  }

  @override
  Stream<String> get events => ctl.stream;
}

void main() {
  late _Fake fake;
  setUp(() {
    keyboardAttached.value = false;
    fake = _Fake();
  });
  tearDown(() => fake.ctl.close());

  test('starts false, takes the first answer', () async {
    expect(keyboardAttached.value, isFalse);
    await watchKeyboardAttached(fake);
    expect(keyboardAttached.value, isTrue);
  });

  test('keyboardChanged asks again', () async {
    await watchKeyboardAttached(fake);
    fake.answer = false;
    fake.ctl.add('keyboardChanged');
    await Future<void>.delayed(Duration.zero);
    expect(keyboardAttached.value, isFalse);
  });

  test('other events do not ask', () async {
    await watchKeyboardAttached(fake);
    final n = fake.asked;
    fake.ctl.add('pathChanged');
    await Future<void>.delayed(Duration.zero);
    expect(fake.asked, n);
  });

  testWidgets('softKeyboardUp: insets and no hardware keyboard', (t) async {
    late bool up;
    Future<void> pump(double bottom) => t.pumpWidget(MediaQuery(
          data: MediaQueryData(viewInsets: EdgeInsets.only(bottom: bottom)),
          child: Builder(builder: (c) {
            up = softKeyboardUp(c);
            return const SizedBox();
          }),
        ));
    keyboardAttached.value = false;
    await pump(300);
    expect(up, isTrue);
    keyboardAttached.value = true;
    await pump(300);
    expect(up, isFalse);
    keyboardAttached.value = false;
    await pump(0);
    expect(up, isFalse);
  });
}
