// A web page of the built-in browser (built-in browser spec §16): the app's bar over the page's own web view (`rapp/web`),
// 返回 going back in the page first, and openLink, the one way in, which leaves to the system browser what is not for here.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/service_client.dart' show ServiceException;
import 'package:rapp/term/lease.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/browser.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/web_page.dart';

/// Records what it is asked and answers [local] (once [gate] is done, when there is one), or throws [error].
class _Leases implements LeaseApi {
  _Leases({this.local = 28005, this.error, this.gate});
  final int local;
  final Object? error;
  final Completer<void>? gate;
  final calls = <List<Object?>>[];

  @override
  Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term}) async {
    calls.add([device, port, proto, term]);
    if (gate case final g?) await g.future;
    if (error case final e?) throw e;
    return (local: local, temp: true);
  }
}

class _Channel extends Fake implements MobileChannel {
  final backs = <String>[], forwards = <String>[], shared = <String>[];
  final bus = StreamController<PageEvent>.broadcast(sync: true);

  @override
  Stream<PageEvent> get pageEvents => bus.stream;

  @override
  Future<void> pageBack(String id) async => backs.add(id);

  @override
  Future<void> pageForward(String id) async => forwards.add(id);

  @override
  Future<void> shareUrl(String url) async => shared.add(url);
}

void main() {
  late _Channel ch;

  /// What each web view was made with, in order.
  late List<Map<String, Object?>> made;

  /// What went to the system browser.
  late List<String> system;

  setUp(() {
    ch = _Channel();
    made = [];
    system = [];
    browserHere = true;
    webView = (params) {
      made.add(params);
      return const SizedBox.expand(key: Key('web'));
    };
    systemBrowser = (url) async => system.add(url);
    browserClock = DateTime.now;
    linkLeases = null;
    thisDeviceId = () => 'me';
  });
  tearDown(() {
    linkLeases = null;
    thisDeviceId = () => null;
  });

  /// A page with 'home' on it; its context.
  Future<BuildContext> home(WidgetTester t) async {
    late BuildContext context;
    await t.pumpWidget(const SizedBox());
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: Builder(builder: (c) {
        context = c;
        return const Text('home');
      })),
    ));
    return context;
  }

  Future<void> link(WidgetTester t, BuildContext c, String url, {String? device, String? deviceId, String? term}) async {
    unawaited(openLink(c, url, device: device, deviceId: deviceId, term: term, channel: ch));
    await t.pumpAndSettle();
  }

  String id() => made.last['id']! as String;

  test('webTitle is the domain without www.', () {
    expect(webTitle('https://www.example.com/a?b'), 'example.com');
    expect(webTitle('https://WWW.Example.com'), 'example.com');
    expect(webTitle('https://docs.flutter.dev/x'), 'docs.flutter.dev');
    expect(webTitle('http://[::1]:8080/'), '::1');
    expect(webTitle('not a url'), 'not a url');
  });

  test('loopbackWords names the device when it can', () {
    expect(loopbackWords('mac-mini'), '这个地址在 mac-mini 上，这里打不开');
    expect(loopbackWords(''), '这个地址在那台设备上，这里打不开');
  });

  testWidgets('a loopback address of another device that cannot be leased is not opened', (t) async {
    var c = await home(t);
    await link(t, c, 'http://127.0.0.1:3000/', device: 'mac-mini');
    expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsOneWidget);
    expect(find.byType(WebPage), findsNothing);
    expect(made, isEmpty);
    expect(system, isEmpty);

    c = await home(t);
    await link(t, c, 'http://[::1]:3000/', device: '');
    expect(find.text('这个地址在那台设备上，这里打不开'), findsOneWidget);
    expect(made, isEmpty);

    c = await home(t);
    await link(t, c, 'http://localhost:5173');
    expect(find.byType(WebPage), findsOneWidget, reason: 'one of this device opens');
    expect(made.single['url'], 'http://localhost:5173');
  });

  testWidgets('a share number is the same on every device: it opens here', (t) async {
    var c = await home(t);
    await link(t, c, 'http://localhost:28001/x', device: 'mac-mini');
    expect(find.byType(WebPage), findsOneWidget);
    expect(made.single['url'], 'http://localhost:28001/x');
    expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsNothing);
    expect(system, isEmpty);

    c = await home(t);
    await link(t, c, 'http://127.0.0.1:28999/', device: 'mac-mini');
    expect(made.last['url'], 'http://127.0.0.1:28999/');

    c = await home(t);
    await link(t, c, 'http://localhost:29000/', device: 'mac-mini');
    expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsOneWidget, reason: 'past the share numbers');
    expect(made, hasLength(2));
  });

  testWidgets('on a computer every address goes to the system browser, a device\'s own one too when it cannot be leased', (t) async {
    browserHere = false;
    final c = await home(t);
    await link(t, c, 'http://localhost:5173/', device: 'mac-mini');
    expect(system, ['http://localhost:5173/']);
    expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsNothing);
  });

  group('a localhost link from another device', () {
    const url = 'http://localhost:53428/?key=abc';

    testWidgets('a localhost link from another device is leased and opened', (t) async {
      final leases = linkLeases = _Leases(local: 53428);
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini', deviceId: '111', term: 'term:pty:k1');
      expect(leases.calls, [
        ['111', 53428, 'http', 'term:pty:k1'],
      ]);
      expect(made.single['url'], url);
      expect(find.byType(SnackBar), findsNothing);
      expect(find.textContaining('这里打不开'), findsNothing, reason: 'the transitional notice is gone');
      expect(system, isEmpty);
    });

    testWidgets('a rewritten link says so', (t) async {
      linkLeases = _Leases(local: 28005);
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini', deviceId: '111');
      expect(made.single['url'], 'http://localhost:28005/?key=abc');
      expect(find.text('已临时分享 53428 → 28005'), findsOneWidget);
    });

    testWidgets('a refused lease opens nothing and says why', (t) async {
      linkLeases = _Leases(error: ServiceException('old version'));
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini', deviceId: '111');
      expect(find.text('对方版本太旧'), findsOneWidget);
      expect(find.byType(WebPage), findsNothing);
      expect(made, isEmpty);
      expect(system, isEmpty);
      expect(find.textContaining('这里打不开'), findsNothing);
    });

    testWidgets('while it is leased the person is told, and a second tap does nothing', (t) async {
      final gate = Completer<void>();
      final leases = linkLeases = _Leases(local: 53428, gate: gate);
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini', deviceId: '111');
      expect(find.text('正在借 53428…'), findsOneWidget, reason: 'at once, before the answer');
      await link(t, c, url, device: 'mac-mini', deviceId: '111');
      expect(leases.calls, hasLength(1));
      expect(made, isEmpty);
      gate.complete();
      await t.pumpAndSettle();
      expect(made, hasLength(1), reason: 'one page');
      expect(find.text('正在借 53428…'), findsNothing, reason: 'taken away with the answer');
      // Once it is answered, a tap leases again.
      await link(t, t.element(find.byType(WebPage)), url, device: 'mac-mini', deviceId: '111');
      expect(leases.calls, hasLength(2));
      expect(made, hasLength(2));
    });

    testWidgets('a share number from another device is neither leased nor refused: it opens as it is', (t) async {
      final leases = linkLeases = _Leases();
      final c = await home(t);
      await link(t, c, 'http://localhost:28001/x', device: 'mac-mini', deviceId: '111');
      expect(leases.calls, isEmpty);
      expect(made.single['url'], 'http://localhost:28001/x');
      expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsNothing);
      expect(system, isEmpty);
    });

    testWidgets('a link in a session on this device opens as is', (t) async {
      final leases = linkLeases = _Leases();
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini', deviceId: 'me');
      expect(leases.calls, isEmpty);
      expect(made.single['url'], url);
    });

    testWidgets('on a computer the leased link goes to the system browser', (t) async {
      browserHere = false;
      final leases = linkLeases = _Leases(local: 28005);
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini', deviceId: '111');
      expect(leases.calls, hasLength(1));
      expect(system, ['http://localhost:28005/?key=abc']);
      expect(find.text('已临时分享 53428 → 28005'), findsOneWidget);
      expect(made, isEmpty);
    });

    testWidgets('a link that is not its device\'s own is not leased', (t) async {
      final leases = linkLeases = _Leases();
      final c = await home(t);
      await link(t, c, 'http://192.168.1.2:3000/', device: 'mac-mini', deviceId: '111');
      expect(leases.calls, isEmpty);
      expect(made.single['url'], 'http://192.168.1.2:3000/');
    });

    testWidgets('without the device\'s id the hint is shown', (t) async {
      final leases = linkLeases = _Leases();
      final c = await home(t);
      await link(t, c, url, device: 'mac-mini');
      expect(leases.calls, isEmpty);
      expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsOneWidget);
      expect(made, isEmpty);
    });
  });

  testWidgets('another device\'s address that is not its own opens here', (t) async {
    final c = await home(t);
    await link(t, c, 'http://192.168.1.2', device: 'mac-mini');
    expect(find.byType(WebPage), findsOneWidget);
    expect(made.single['url'], 'http://192.168.1.2');
    expect(system, isEmpty);
  });

  testWidgets('elsewhere and for other schemes the system browser opens it', (t) async {
    browserHere = false;
    var c = await home(t);
    await link(t, c, 'https://e.test');
    expect(system, ['https://e.test']);
    browserHere = true;
    c = await home(t);
    await link(t, c, 'mailto:a@b.c');
    expect(system, ['https://e.test', 'mailto:a@b.c']);
    expect(made, isEmpty);
    expect(find.byType(WebPage), findsNothing);
  });

  testWidgets('the bar says the domain and follows the page', (t) async {
    final c = await home(t);
    await link(t, c, 'https://www.example.com/a');
    expect(find.text('example.com'), findsOneWidget);
    expect(made.single, {'id': isA<String>(), 'url': 'https://www.example.com/a'});
    expect(t.widget<IconButton>(find.byKey(DocAction.forward.key)).onPressed, isNull, reason: 'grey');
    ch.bus.add(WebState(id(), url: 'https://m.test/b', canBack: true, canForward: true));
    await t.pump();
    expect(find.text('m.test'), findsOneWidget);
    expect(t.widget<IconButton>(find.byKey(DocAction.forward.key)).onPressed, isNotNull);
    await t.tap(find.byKey(DocAction.forward.key));
    expect(ch.forwards, [id()]);
    expect(made.every((p) => identical(p, made.first)), isTrue, reason: 'one view, made with the same parameters');
  });

  testWidgets('back goes back in the page first', (t) async {
    final c = await home(t);
    await link(t, c, 'https://e.test/');
    ch.bus.add(WebState(id(), url: 'https://e.test/2', canBack: true, canForward: false));
    await t.pump();
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(ch.backs, [id()]);
    expect(find.byType(WebPage), findsOneWidget);
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(ch.backs, [id(), id()]);
    expect(find.byType(WebPage), findsOneWidget);
    ch.bus.add(WebState(id(), url: 'https://e.test/', canBack: false, canForward: true));
    await t.pump();
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsNothing);
    expect(find.text('home'), findsOneWidget);
    expect(ch.backs, hasLength(2));
  });

  testWidgets('open in browser and share use the page\'s address now', (t) async {
    final c = await home(t);
    await link(t, c, 'https://e.test/');
    await t.tap(find.byKey(DocAction.browser.key));
    expect(system, ['https://e.test/'], reason: 'before the page says where it is, where it was opened');
    ch.bus.add(WebState(id(), url: 'https://m.test/b', canBack: true, canForward: false));
    await t.pump();
    await t.tap(find.byKey(DocAction.browser.key));
    expect(system.last, 'https://m.test/b');
    await t.tap(find.byKey(DocAction.share.key));
    expect(ch.shared, ['https://m.test/b']);
  });

  testWidgets('what the shell tells is shown, and a page that cannot be goes to the system browser', (t) async {
    final c = await home(t);
    await link(t, c, 'https://e.test/');
    ch.bus.add(WebTell('other', '别的页说的'));
    ch.bus.add(PageFailed('other'));
    ch.bus.add(WebTell(id(), '这里不能下载，点「在浏览器打开」'));
    await t.pump();
    expect(find.text('这里不能下载，点「在浏览器打开」'), findsOneWidget);
    expect(find.text('别的页说的'), findsNothing);
    expect(find.byType(WebPage), findsOneWidget);
    ch.bus.add(WebState(id(), url: 'https://m.test/b', canBack: true, canForward: false));
    ch.bus.add(PageFailed(id()));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsNothing);
    expect(find.text('home'), findsOneWidget);
    expect(system, ['https://m.test/b']);
  });

  testWidgets('a second word that it cannot be opens nothing more', (t) async {
    final c = await home(t);
    await link(t, c, 'https://e.test/');
    ch.bus.add(PageFailed(id()));
    ch.bus.add(PageFailed(id()));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsNothing);
    expect(system, ['https://e.test/']);
  });

  testWidgets('one below another that cannot be is made again where it stands; nothing goes to the system', (t) async {
    final c = await home(t);
    await link(t, c, 'https://below.test/');
    final below = id();
    ch.bus.add(WebState(below, url: 'https://below.test/2', canBack: true, canForward: false));
    await link(t, t.element(find.byType(WebPage)), 'https://top.test/');
    ch.bus.add(PageFailed(below));
    ch.bus.add(PageFailed(below));
    await t.pumpAndSettle();
    expect(system, isEmpty);
    expect(made.map((p) => p['id']).toSet(), hasLength(3), reason: 'made again once');
    expect(made.last['url'], 'https://below.test/2', reason: 'where it was');
    expect(made.last['id'], isNot(below));
    expect(find.text('top.test'), findsOneWidget, reason: 'the page on top is still the one shown');
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsOneWidget);
    expect(find.text('below.test'), findsOneWidget);
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsNothing);
    expect(find.text('home'), findsOneWidget);
  });

  testWidgets('when every page cannot be at once, only the one on top goes to the system', (t) async {
    final c = await home(t);
    await link(t, c, 'https://below.test/');
    final below = id();
    await link(t, t.element(find.byType(WebPage)), 'https://top.test/');
    final top = id();
    ch.bus.add(PageFailed(below));
    ch.bus.add(PageFailed(top));
    await t.pumpAndSettle();
    expect(system, ['https://top.test/']);
    expect(find.byType(WebPage), findsOneWidget);
    expect(find.text('below.test'), findsOneWidget);
  });

  testWidgets('every page failing with the one on top first: that one goes to the system, the rest are made again', (t) async {
    final c = await home(t);
    await link(t, c, 'https://one.test/');
    final one = id();
    await link(t, t.element(find.byType(WebPage)), 'https://two.test/');
    final two = id();
    await link(t, t.element(find.byType(WebPage)), 'https://three.test/');
    final three = id();
    ch.bus.add(PageFailed(three));
    ch.bus.add(PageFailed(two));
    ch.bus.add(PageFailed(one));
    await t.pumpAndSettle();
    expect(system, ['https://three.test/']);
    expect(made.map((p) => p['id']).toSet(), hasLength(5), reason: 'two made again');
    expect(find.text('two.test'), findsOneWidget, reason: 'the next one is on top now');
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.text('one.test'), findsOneWidget);
  });

  testWidgets('every page failing in mixed order: one goes to the system, the rest are made again', (t) async {
    final c = await home(t);
    await link(t, c, 'https://one.test/');
    final one = id();
    await link(t, t.element(find.byType(WebPage)), 'https://two.test/');
    final two = id();
    await link(t, t.element(find.byType(WebPage)), 'https://three.test/');
    final three = id();
    ch.bus.add(PageFailed(two));
    ch.bus.add(PageFailed(three));
    ch.bus.add(PageFailed(one));
    await t.pumpAndSettle();
    expect(system, ['https://three.test/']);
    expect(made.map((p) => p['id']).toSet(), hasLength(5));
    expect(find.text('two.test'), findsOneWidget);
  });

  testWidgets('a page on top that fails a while later goes to the system again', (t) async {
    var now = DateTime(2026, 12, 10, 12);
    browserClock = () => now;
    final c = await home(t);
    await link(t, c, 'https://one.test/');
    await link(t, t.element(find.byType(WebPage)), 'https://two.test/');
    ch.bus.add(PageFailed(id()));
    await t.pumpAndSettle();
    expect(system, ['https://two.test/']);
    expect(find.text('one.test'), findsOneWidget);
    now = now.add(failSpell);
    ch.bus.add(PageFailed(made.first['id']! as String));
    await t.pumpAndSettle();
    expect(system, ['https://two.test/', 'https://one.test/']);
    expect(find.byType(WebPage), findsNothing);
    expect(find.text('home'), findsOneWidget);
  });

  testWidgets('done closes the whole stack, even when the page on top can go back', (t) async {
    final c = await home(t);
    await link(t, c, 'https://one.test/');
    await link(t, t.element(find.byType(WebPage)), 'https://two.test/');
    ch.bus.add(WebState(id(), url: 'https://two.test/b', canBack: true, canForward: false));
    await t.pump();
    await t.tap(find.byKey(DocAction.done.key));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsNothing);
    expect(find.text('home'), findsOneWidget);
    expect(ch.backs, isEmpty);
  });

  testWidgets('done closes the whole stack', (t) async {
    final c = await home(t);
    await link(t, c, 'https://one.test/');
    await link(t, t.element(find.byType(WebPage)), 'https://two.test/');
    expect(made, hasLength(2));
    await t.tap(find.byKey(DocAction.done.key));
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsNothing);
    expect(find.text('home'), findsOneWidget);
  });
}
