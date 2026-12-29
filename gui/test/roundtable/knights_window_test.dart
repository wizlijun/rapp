import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/roundtable/knights_window.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('where the round table is looked for (rt-mac-pack §4.1)', () {
    test('macOS: the person\'s own copy first, then /Applications, then the one inside rapp.app', () {
      expect(knightsCandidates(os: 'macos', exe: '/Applications/rapp.app/Contents/MacOS/rapp', home: '/Users/x'), [
        '/Users/x/Applications/rapp-roundtable.app',
        '/Applications/rapp-roundtable.app',
        '/Applications/rapp.app/Contents/Helpers/rapp-roundtable.app',
      ]);
    });

    test('macOS outside an app (flutter run from a build folder) has no carried copy', () {
      expect(knightsCandidates(os: 'macos', exe: '/tmp/rapp', home: null), ['/Applications/rapp-roundtable.app']);
      expect(macAppOf('/x/rapp.app/Contents/MacOS/rapp'), '/x/rapp.app');
      expect(macAppOf('/x/Contents/MacOS/rapp'), isNull);
    });

    test('Windows and Linux: roundtable/ beside rapp', () {
      expect(knightsCandidates(os: 'windows', exe: r'C:\Program Files\rApp\app-0.15.300\rapp.exe'),
          [r'C:\Program Files\rApp\app-0.15.300\roundtable\rapp-roundtable.exe']);
      expect(knightsCandidates(os: 'linux', exe: '/opt/rapp/rapp'), ['/opt/rapp/roundtable/rapp-roundtable']);
      expect(knightsCandidates(os: 'ios', exe: '/x'), isEmpty);
    });

    test('the rapp the window uses is the one rApp carries', () {
      expect(knightsRappOf(os: 'macos', exe: '/Applications/rapp.app/Contents/MacOS/rapp'),
          '/Applications/rapp.app/Contents/MacOS/rapp-cli');
      expect(knightsRappOf(os: 'windows', exe: r'C:\r\rapp.exe'), r'C:\r\rapp-cli.exe');
      expect(knightsRappOf(os: 'linux', exe: '/opt/rapp/rapp'), '/opt/rapp/rapp-cli');
    });
  });

  test('the window never runs rapp as a Host\'s terminal (§6)', () {
    final env = knightsEnv({'HOME': '/h', 'RAPP_TERM': 'term:pty:1', 'RAPP_HOST_DIR': '/h/rapp/agent/1', 'PATH': '/bin'},
        rapp: '/a/rapp-cli');
    expect(env, {'HOME': '/h', 'PATH': '/bin', 'RAPP_ROUNDTABLE_RAPP': '/a/rapp-cli'});
    expect(knightsEnv({'RAPP_TERM': 'x'}), isEmpty);
  });

  group('macOS asks the runner', () {
    const ch = MethodChannel('test/knights');
    late List<MethodCall> calls;
    Object? answer;
    setUp(() {
      calls = [];
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
        calls.add(c);
        if (answer is PlatformException) throw answer!;
        return answer;
      });
      addTearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, null));
    });

    KnightsWindow mac({bool cli = true}) => KnightsWindow(
          channel: ch,
          os: 'macos',
          exe: '/Applications/rapp.app/Contents/MacOS/rapp',
          env: const {'HOME': '/Users/x', 'RAPP_TERM': 'term:pty:9'},
          exists: (p) => cli && p.endsWith('rapp-cli'),
        );

    test('with the paths in order, its bundle id and the carried rapp', () async {
      answer = {'how': 'opened', 'path': '/Applications/rapp.app/Contents/Helpers/rapp-roundtable.app'};
      final r = await mac().open();
      expect(r.how, KnightsHow.opened);
      expect(r.path, endsWith('Helpers/rapp-roundtable.app'));
      expect(calls.single.method, 'open');
      final a = calls.single.arguments as Map;
      expect(a['bundleId'], 'app.rapp.roundtable');
      expect(a['paths'], knightsCandidates(os: 'macos', exe: '/Applications/rapp.app/Contents/MacOS/rapp', home: '/Users/x'));
      expect(a['env'], {'RAPP_ROUNDTABLE_RAPP': '/Applications/rapp.app/Contents/MacOS/rapp-cli'});
    });

    test('no carried rapp: no RAPP_ROUNDTABLE_RAPP (the window looks on PATH)', () async {
      answer = {'how': 'focused'};
      final r = await mac(cli: false).open();
      expect(r.how, KnightsHow.focused);
      expect((calls.single.arguments as Map)['env'], isEmpty);
    });

    test('missing and failed come back as they are', () async {
      answer = {'how': 'missing'};
      expect((await mac().open()).how, KnightsHow.missing);
      answer = {'how': 'failed', 'why': 'damaged'};
      final r = await mac().open();
      expect(r.how, KnightsHow.failed);
      expect(r.why, 'damaged');
      answer = PlatformException(code: 'x', message: 'boom');
      expect((await mac().open()).why, 'boom');
    });
  });

  group('Windows and Linux start it themselves', () {
    test('the first copy that is there, with the cleaned environment', () async {
      final started = <(String, Map<String, String>)>[];
      final w = KnightsWindow(
        os: 'linux',
        exe: '/opt/rapp/rapp',
        env: const {'HOME': '/h', 'RAPP_HOST_DIR': '/h/x'},
        exists: (p) => true,
        start: (p, env) async => started.add((p, env)),
      );
      final r = await w.open();
      expect(r.how, KnightsHow.opened);
      expect(started.single.$1, '/opt/rapp/roundtable/rapp-roundtable');
      expect(started.single.$2, {'HOME': '/h', 'RAPP_ROUNDTABLE_RAPP': '/opt/rapp/rapp-cli'});
    });

    test('nothing there: missing, nothing started', () async {
      var n = 0;
      final w = KnightsWindow(os: 'windows', exe: r'C:\r\rapp.exe', env: const {}, exists: (_) => false,
          start: (_, _) async => n++);
      expect((await w.open()).how, KnightsHow.missing);
      expect(n, 0);
    });

    test('a start that throws is failed with its words', () async {
      final w = KnightsWindow(os: 'linux', exe: '/o/rapp', env: const {}, exists: (p) => p.endsWith('roundtable'),
          start: (_, _) async => throw const ProcessExceptionLike('no webkit'));
      final r = await w.open();
      expect(r.how, KnightsHow.failed);
      expect(r.why, contains('no webkit'));
    });

    test('a phone or a tablet has no window', () {
      expect(KnightsWindow(os: 'ios').supported, isFalse);
      expect(KnightsWindow(os: 'android').supported, isFalse);
      expect(KnightsWindow(os: 'macos').supported, isTrue);
    });
  });
}

class ProcessExceptionLike implements Exception {
  const ProcessExceptionLike(this.message);
  final String message;
  @override
  String toString() => message;
}
