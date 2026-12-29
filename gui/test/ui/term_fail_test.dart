import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';

/// SF-261213-33: why a new terminal did not come is said from what the device found, by one judgment for this
/// machine and every other device.
void main() {
  // What the devices answer (rust/term/src/pty/launch.rs, serve.rs; the hub's link errors).
  const cutOff = 'Terminal did not answer: on that Mac, allow rApp to control Terminal and System Events';
  const cutOffGhostty = 'Ghostty did not answer: on that Mac, allow rApp to control Ghostty';
  const slow = 'Terminal did not answer in time: that Mac is busy, try again';
  const notStarted = 'the terminal window did not start in 10 s';
  const launcherSilent = 'terminal launcher did not respond within 5 s';
  const noWindow = 'could not open the terminal window';
  const notAsked =
      'Terminal needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation';
  const offline = 'offline: no LAN address answered';
  const asking = 'macOS is asking on that Mac whether rApp may control Ghostty: answer it there, then open again';
  const consentBox = 'a system dialog is up on that Mac (UserNotificationCenter): “rApp”想要控制“终端”。 「不允许」「允许」';

  /// Both ways a device's words come: from another device through the hub, from this machine's service.
  List<(Object, bool)> both(String m) => [(HubException(m), false), (ServiceException(m), true)];

  group('no dialog on the screen: no 授权, no 点允许, the step and a next step', () {
    final cases = <String, (String, String, Set<TermNext>)>{
      cutOff: ('脚本被切断', '没有回应，窗口没开出来', {TermNext.otherApp, TermNext.retry}),
      cutOffGhostty: ('脚本被切断（Ghostty）', '「Ghostty」没有回应', {TermNext.otherApp, TermNext.retry}),
      slow: ('太慢', '没有及时回应，窗口没开出来', {TermNext.otherApp, TermNext.retry}),
      notStarted: ('run 没起来', '新终端 10 秒没启动起来', {TermNext.otherApp, TermNext.retry}),
      launcherSilent: ('终端 app 没回应', '5 秒没有回应，窗口没开出来', {TermNext.otherApp, TermNext.retry}),
      noWindow: ('终端 app 没开出来', '终端 app 没开出窗口', {TermNext.otherApp, TermNext.retry}),
      notAsked: ('缺权限且没弹框', '屏幕上也没有弹出询问', {TermNext.otherApp, TermNext.retry}),
      offline: ('连不上设备', '连不上', {TermNext.diag, TermNext.retry}),
      'timed out': ('连设备超时', '连不上', {TermNext.diag, TermNext.retry}),
    };
    for (final MapEntry(key: m, value: (name, step, next)) in cases.entries) {
      test(name, () {
        for (final (e, local) in both(m)) {
          final f = MainState.termFail(e, local: local, waited: const Duration(seconds: 12));
          expect(f.text, isNot(contains('授权')), reason: '$e');
          expect(f.text, isNot(contains('点「允许」')), reason: '$e');
          expect(f.text, isNot(contains('点允许')), reason: '$e');
          expect(f.text, contains(step), reason: '$e');
          expect(f.asks, isFalse, reason: '$e');
          expect(f.next, next, reason: '$e');
        }
      });
    }

    test('a cut-off or a device not reached says how long it waited', () {
      for (final m in [cutOff, slow, offline]) {
        expect(MainState.termFail(HubException(m), waited: const Duration(seconds: 12)).text, contains('等了 12 秒'));
      }
    });

    test('waited out with nothing said: 不知道卡在哪, and 看诊断', () {
      final f = MainState.termFail(TimeoutException('', const Duration(seconds: 20)));
      expect(f.text, '新建终端等了 20 秒还没开出来，不知道卡在哪');
      expect(f.next, {TermNext.diag, TermNext.retry});
      expect(f.text, isNot(contains('授权')));
    });
  });

  group('a prompt the device saw on its screen: 点「允许」, and whose it is', () {
    test('macOS asking (seen there)', () {
      for (final (e, local) in both(asking)) {
        final f = MainState.termFail(e, local: local);
        expect(f.text, contains('点「允许」'), reason: '$e');
        expect(f.text, contains('“Ghostty”'), reason: '$e');
        expect(f.asks, isTrue);
      }
    });

    test('a consent dialog read off the screen', () {
      for (final (e, local) in both(consentBox)) {
        final f = MainState.termFail(e, local: local);
        expect(f.text, contains('点「允许」'), reason: '$e');
        expect(f.text, contains('“rApp”想要控制“终端”'), reason: '$e');
        expect(f.asks, isTrue);
      }
    });

    test('another kind of dialog is to be dealt with, not 允许', () {
      final f = MainState.termFail(HubException('a system dialog is up on that Mac (SecurityAgent)'));
      expect(f.text, contains('要输入密码的框'));
      expect(f.text, isNot(contains('点「允许」')));
    });
  });

  test('one judgment for this machine and every other device', () {
    for (final m in [cutOff, slow, notStarted, launcherSilent, noWindow, notAsked, offline, asking, consentBox]) {
      // The 本机 column's words are termFail's for this machine, whatever the words came through.
      expect(MainState.localTermWords(ServiceException(m)), MainState.termFail(ServiceException(m), local: true).text);
      expect(MainState.termFail(HubException(m), local: true).text, MainState.termFail(ServiceException(m), local: true).text);
      // Other devices' words are termFail's.
      expect(MainState.newTermWords(HubException(m)), MainState.termFail(HubException(m)).text);
    }
  });

  group('the relay not knowing the ID, or locking this device out (security check round 2)', () {
    const unsure = "unknown id: the relay doesn't know this ID";
    const gone = 'unknown id: this ID is gone (the relay knew it before)';

    test('an ID the relay does not know reads as a device not reached, never the English', () {
      for (final m in [unsure, 'unknown id']) {
        for (final (e, local) in both(m)) {
          final f = MainState.termFail(e, local: local, waited: const Duration(seconds: 12));
          expect(f.text, isNot(contains('unknown id')), reason: '$e');
          expect(f.text, isNot(contains("doesn't know")), reason: '$e');
          expect(f.text, contains('连不上'), reason: '$e');
          expect(f.next, TermFail.diag, reason: '$e');
        }
      }
    });

    test('an ID that is gone for sure says so', () {
      final f = MainState.termFail(HubException(gone));
      expect(f.text, '这个 ID 已经不在了。在设备列表里删掉它，或者重新添加那台设备。');
      expect(f.next, TermFail.retry);
    });

    test('locked: 试错太多次 and how long, never the relay’s words', () {
      expect(MainState.termFail(HubException('locked, retry in 12s')).text, '试错太多次，12 秒后再试');
      expect(MainState.termFail(HubException('rapp-client: locked, retry in 3s')).text, '试错太多次，3 秒后再试');
      expect(MainState.termFail(HubException('locked, retry in 12s')).text, isNot(contains('locked')));
    });
  });
}
