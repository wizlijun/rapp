import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/push/push_settings.dart';

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('push-settings'));
  tearDown(() => dir.deleteSync(recursive: true));

  test('off by default, quiet hours 23:00-08:00 and off, nothing kept', () {
    final s = PushSettings.load('${dir.path}/push-phone.json');
    expect(s.on, isFalse);
    expect(s.quietOn, isFalse);
    expect((s.quietFrom, s.quietTo), (23 * 60, 8 * 60));
    expect(s.key, isNull);
    expect(s.ticket, isNull);
    expect(s.issued, isNull);
    expect(s.offPending, isEmpty);
    expect(s.registered, isEmpty);
  });

  test('saved and read back, the file private', () {
    final path = '${dir.path}/push-phone.json';
    final s = PushSettings()
      ..on = true
      ..quietOn = true
      ..quietFrom = 22 * 60
      ..quietTo = 7 * 60 + 30
      ..key = 'k'
      ..ticket = 't'
      ..issued = DateTime(2026, 12, 20, 8)
      ..offPending = {'111'}
      ..registered = {'222', '333'};
    s.save(path);
    final back = PushSettings.load(path);
    expect(back.toJson(), s.toJson());
    expect(back.issued, DateTime(2026, 12, 20, 8));
    if (!Platform.isWindows) expect(File(path).statSync().modeString(), 'rw-------');
  });

  test('a broken or odd file reads as the defaults', () {
    final path = '${dir.path}/push-phone.json';
    File(path).writeAsStringSync('{not json');
    expect(PushSettings.load(path).on, isFalse);
    File(path).writeAsStringSync(jsonEncode({'on': 'yes', 'quiet_from': 5000, 'off_pending': [1, '9']}));
    final s = PushSettings.load(path);
    expect(s.on, isFalse);
    expect(s.quietFrom, 23 * 60);
    expect(s.offPending, {'9'});
  });

  test('a new key is 32 random bytes in base64url without padding', () {
    final a = newPushKey(), b = newPushKey();
    expect(a, isNot(b));
    expect(a.length, 43);
    expect(a, matches(RegExp(r'^[A-Za-z0-9_-]+$')));
    expect(base64Url.decode('$a='), hasLength(32));
  });
}
