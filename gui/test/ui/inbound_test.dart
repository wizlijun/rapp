import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/inbound.dart';

void main() {
  final now = DateTime.fromMillisecondsSinceEpoch(1000000 * 1000);
  // What the app calls each device (MainState.knownName): a renamed one by its new name.
  String? known(String id) => const {'dev1': 'mini', '123456789': '书房'}[id];
  ServiceSession at(String peer, {String? name, bool side = false, Object? since = 1000000 - 12}) =>
      ServiceSession(1, peer, 'com.apple.Safari', 'relay', since, name: name, side: side);

  test('a terminal is titled by its name as everywhere else; an app by the end of its id, the desktop as 桌面', () {
    expect(inboundTitle('term:pty:zsh'), 'zsh');
    expect(inboundTitle('term:pty@box:zsh'), 'zsh @box');
    expect(inboundTitle('com.apple.Safari'), 'Safari');
    expect(inboundTitle('desktop:'), '桌面');
    expect(inboundTitle('a'), 'a');
    expect(inboundKind('term:pty:zsh'), CardKind.cli);
    expect(inboundKind('com.apple.Safari'), CardKind.gui);
  });

  test('how long it has been in, rounded down', () {
    expect(inboundAge(1000000 - 12, now), '12 秒');
    expect(inboundAge(1000000 - 200, now), '3 分钟');
    expect(inboundAge(1000000 - 7300, now), '2 小时');
    expect(inboundAge(null, now), '0 秒');
    expect(inboundAge(1000000 + 50, now), '0 秒');
    expect(inboundAge('x', now), '0 秒');
  });

  test('who: the app\'s name for its id, then for the peer, then the declared name, then the peer', () {
    expect(inboundWho(at('dev1', name: 'iPad'), known), 'mini');
    ServiceSession withId(String? id) => ServiceSession(1, 'dev1', 'a', 'relay', 1, name: 'iPad', id: id);
    expect(inboundWho(withId('123456789'), known), '书房', reason: 'the renamed device by its id');
    expect(inboundWho(withId(null), known), 'mini', reason: 'a null id is tolerated');
    expect(inboundWho(withId('987654321'), known), 'mini');
    expect(inboundWho(at('1.2.3.4:5', name: 'iPad'), known), 'iPad');
    expect(inboundWho(at('1.2.3.4:5'), known), '1.2.3.4:5');
    expect(inboundWho(at('1.2.3.4:5', name: ''), known), '1.2.3.4:5');
    expect(inboundWho(at('dev1', name: 'iPad'), (_) => ''), 'iPad', reason: 'a blank name is no name');
  });

  test('the subtitle says who and how long; a file transfer says so', () {
    expect(inboundSubtitle(at('dev1'), known, now), 'mini · 12 秒');
    expect(inboundSubtitle(at('dev1', side: true), known, now), 'mini · 12 秒 · 传文件');
  });
}
