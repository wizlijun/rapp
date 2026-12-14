import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

/// A monitor whose terminal list is set by hand and whose terminal calls are recorded.
class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
  final opens = <Map<String, String?>>[];
  final fronts = <String>[];
  final resets = <String>[];
  final closes = <String>[];
  Object? resetError;
  Future<String> Function()? onOpen;
  String? insteadOf;
  Object? frontError;

  @override
  Future<String> termOpen({String? shell, required String app, String? from, void Function(String app)? onInstead}) {
    opens.add({'shell': shell, 'app': app, 'from': from});
    if (insteadOf case final a?) onInstead?.call(a);
    return onOpen?.call() ?? Future.value('term:pty:n');
  }

  @override
  Future<void> termClose(String term) async => closes.add(term);

  @override
  Future<void> termReset(String term) async {
    resets.add(term);
    final e = resetError;
    if (e != null) throw e;
  }

  @override
  Future<void> termFront(String term) async {
    fronts.add(term);
    final e = frontError;
    if (e != null) throw e;
  }
}

TermRow _row(String id, {String? host, bool dead = false, bool unread = false, TermPs? ps, int attached = 0}) =>
    TermRow(id, id.substring(9), 'zsh', host, 1, attached, 1, dead, unread, ps: ps);

const _consent = 'macOS 弹出了授权框「“rApp”想要控制“终端”」：点「允许」（可能连着两个），点完再试一次';

void main() {
  late Directory tmp;
  late _Mon mon;
  late MainState s;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('local_terms_state_test');
    mon = _Mon()
      ..localTerms = const TermList('local', hosts: [
        TermHost(null, launchers: ['Terminal', 'iTerm']),
      ]);
    s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), monitor: mon);
  });

  tearDown(() {
    s.dispose();
    mon.dispose();
    tmp.deleteSync(recursive: true);
  });

  test('the local column opens for a running rapp terminal', () {
    expect(s.localColumnOpen(inbound: false), isFalse);
    expect(s.localColumnOpen(inbound: false, terms: true), isTrue);
    s.openLocalColumn(false);
    expect(s.localColumnOpen(inbound: true, terms: true), isFalse);
  });

  test('newLocalTerm opens in the Terminal app with from last and opens no in-app view', () async {
    final before = s.current;
    await s.newLocalTerm();
    expect(mon.opens, [
      {'shell': null, 'app': 'Terminal', 'from': 'last'},
    ]);
    expect(s.current, before);
    expect(s.newLocalTermBusy, isFalse);
  });

  test('newLocalTerm uses the terminal app picked for this machine', () async {
    s.prefs.termApp['local'] = 'iTerm';
    await s.newLocalTerm();
    expect(mon.opens.single['app'], 'iTerm');
  });

  test("newLocalTerm follows this machine's own order once it has one", () async {
    s.prefs.termApp['local'] = 'iTerm';
    mon.localTerms = const TermList('local', hosts: [
      TermHost(null, launchers: ['Ghostty', 'Terminal', 'iTerm'], ordered: true),
    ]);
    await s.newLocalTerm();
    expect(mon.opens.single['app'], 'Ghostty');
  });

  test('newLocalTerm with no terminal app says so and asks nothing', () async {
    mon.localTerms = const TermList('local');
    await s.newLocalTerm();
    expect(mon.opens, isEmpty);
    expect(s.hint, '这台设备没有可用的终端窗口');
  });

  test('a second 新建 while the first waits opens nothing more', () async {
    final gate = Completer<String>();
    mon.onOpen = () => gate.future;
    final first = s.newLocalTerm();
    await Future<void>.delayed(Duration.zero);
    expect(s.newLocalTermBusy, isTrue);
    await s.newLocalTerm();
    expect(mon.opens, hasLength(1));
    gate.complete('term:pty:n');
    await first;
    expect(s.newLocalTermBusy, isFalse);
  });

  test('a failed 新建 says the service words on the hint', () async {
    mon.onOpen = () => Future.error(ServiceException('terminal sessions are off'));
    await s.newLocalTerm();
    expect(s.hint, 'terminal sessions are off');
    expect(s.newLocalTermBusy, isFalse);
  });

  test('resetLocalTerm asks this machine and says it is done, or why not', () async {
    await s.resetLocalTerm('term:pty:a');
    expect(mon.resets, ['term:pty:a']);
    expect(s.hint, '窗口已复位');
    mon.resetError = ServiceException(termFrontNotFound);
    await s.resetLocalTerm('term:pty:a');
    expect(s.hint, '没找到这个终端的窗口');
  });

  test('frontLocalTerm that finds no window says so', () async {
    mon.frontError = ServiceException(termFrontNotFound);
    await s.frontLocalTerm('term:pty:a');
    expect(mon.fronts, ['term:pty:a']);
    expect(s.hint, '没找到这个终端的窗口');
  });

  test('macOS asking shows the local consent words', () async {
    mon.frontError = ServiceException(termFrontConsent);
    await s.frontLocalTerm('term:pty:a');
    expect(s.hint, 'macOS 弹出了授权框「“rApp”想要控制“终端”或“Ghostty”」：点「允许」，点完再试一次');
    expect(s.hint, isNot(contains('可能连着两个')));
    mon.onOpen = () => Future.error(ServiceException('macOS is asking whether rApp may control Terminal'));
    await s.newLocalTerm();
    expect(s.hint, _consent);
    expect(MainState.consentError(ServiceException(termFrontConsent)), isTrue);
    expect(MainState.consentError(ServiceException('macOS is asking whether rApp may control Terminal')), isTrue);
    expect(MainState.consentError(ServiceException('not-found')), isFalse);
  });

  test('macOS refused rApp control of Terminal: says where to turn it on', () async {
    mon.frontError = ServiceException(termFrontDenied);
    await s.frontLocalTerm('term:pty:a');
    expect(s.hint, '没有控制终端 app 的权限：到「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「终端」或「Ghostty」');
  });

  test('Terminal not answering on this Mac is said in Chinese, about this Mac', () async {
    mon.onOpen = () => Future.error(
        ServiceException('Terminal did not answer: on that Mac, allow rApp to control Terminal and System Events'));
    await s.newLocalTerm();
    expect(s.hint, startsWith('「终端」没有回应，窗口没开出来'));
    expect(s.hint, contains('到这台 Mac 的「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「终端」和「System Events」'));
    expect(s.hint, isNot(contains('授权')));
  });

  test('取消 gives up a 新建 on this Mac without a word; the terminal made after all is ended (SF-261213-33)', () async {
    final gate = Completer<String>();
    mon.onOpen = () => gate.future;
    final hint = s.hint;
    final first = s.newLocalTerm();
    await Future<void>.delayed(Duration.zero);
    expect(s.waits.cancellable, 1);
    expect(s.waits.cancelAll(), 1);
    await first;
    expect(s.newLocalTermBusy, isFalse);
    expect(s.waits.outcome, isNull);
    expect(s.hint, hint);
    gate.complete('term:pty:late');
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);
    expect(mon.closes, ['term:pty:late']);
  });

  test('a 新建 on this Mac made before 取消 stays', () async {
    await s.newLocalTerm();
    expect(s.waits.cancelAll(), 0);
    expect(mon.closes, isEmpty);
  });

  test('a busy Mac is not told to allow anything', () async {
    const slow = 'Terminal did not answer in time: that Mac is busy, try again';
    mon.onOpen = () => Future.error(ServiceException(slow));
    await s.newLocalTerm();
    expect(s.hint, '「终端」没有及时回应，窗口没开出来；这台 Mac 正忙：等一会再试');
    expect(MainState.newTermWords(HubException(slow.replaceFirst('Terminal', 'Ghostty'))),
        '「Ghostty」没有及时回应，窗口没开出来；那台 Mac 正忙：等一会再试');
  });

  test('a 新建 that came up in Terminal instead says why', () async {
    mon.insteadOf = 'Ghostty';
    await s.newLocalTerm();
    expect(s.hint, '不能控制「Ghostty」，这次开在「终端」里。要用 Ghostty，到「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「Ghostty」');
  });

  test('localTermLamp ignores unread', () {
    expect(MainState.localTermLamp(_row('term:pty:a', unread: true)), Lamp.active);
    expect(MainState.localTermLamp(_row('term:pty:a', ps: const TermPs('blocked'))), Lamp.waiting);
    expect(MainState.localTermLamp(_row('term:pty:a', ps: const TermPs('working'))), Lamp.active);
    expect(MainState.localTermLamp(_row('term:pty:a', ps: const TermPs('error'))), Lamp.idle);
    expect(MainState.localTermLamp(_row('term:pty:a', ps: const TermPs('done'))), Lamp.idle);
    expect(MainState.localTermLamp(_row('term:pty:a', dead: true, ps: const TermPs('working'))), Lamp.disconnected);
  });

  test('localTermRows drops rows from other hosts', () {
    expect(MainState.localTermRows(null), isEmpty);
    final l = TermList('local', terms: [_row('term:pty:a'), _row('term:pty@srv:b', host: 'srv'), _row('term:pty:c')]);
    expect(MainState.localTermRows(l).map((r) => r.id), ['term:pty:a', 'term:pty:c']);
  });
}
