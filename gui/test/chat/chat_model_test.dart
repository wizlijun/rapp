import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_words.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';

ChatHost host(String d, {String status = 'idle', int? seat, int? since}) =>
    ChatHost.fromJson({'device': d, 'device_name': d, 'name': 'H-$d', 'status': status, 'seat': seat, 'since': since})!;

void main() {
  final zh = lookupChatL10n(const Locale('zh')), en = lookupChatL10n(const Locale('en'));

  test('status_json_maps_to_enum', () {
    expect(
      ['needs_you', 'news', 'working', 'idle', 'offline', 'odd', null].map(chatStatusOf),
      [ChatStatus.needsYou, ChatStatus.news, ChatStatus.working, ChatStatus.idle, ChatStatus.offline, ChatStatus.offline, ChatStatus.offline],
    );
    final h = ChatHost.fromJson({
      'device': 'mac2', 'device_name': 'mac2', 'name': '森·太一', 'status': 'needs_you', 'seat': 0,
      'ask': {'msg': '发 0.15.240？', 'kind': 'permission', 'seq': 7},
      'roles': [{'role': 'pm', 'project': 'rapp'}, {'role': 'gardener'}],
      'last': {'at': 5, 'who': 'host', 'text': '要。'}, 'unseen': 2, 'term': 'term:pty:1', 'stale_at': null,
    })!;
    expect((h.status, h.ask, h.seat, h.unseen, h.last!.fromHost), (ChatStatus.needsYou, const ChatAsk(msg: '发 0.15.240？', kind: 'permission', seq: 7), 0, 2, true));
    // A project by its name; one the app cannot name is left out, never shown as its id (a uuid).
    expect(chatRolesWord(zh, h.roles), 'PM · 畅想家');
    expect(chatRolesWord(zh, h.roles, projectName: (p) => p == 'rapp' ? 'rApp' : null), 'PM · rApp · 畅想家');
    const uuid = '03a2e4b0-1111-2222-3333-444455556666';
    final two = [const ChatRole('pm', uuid), const ChatRole('pm', 'wiz-id'), const ChatRole('pm', 'gone')];
    expect(chatRoleWords(zh, two, projectName: (p) => {uuid: 'rApp', 'wiz-id': 'wiz'}[p]), ['PM · rApp · wiz']);
    expect(chatRoleWords(zh, two).single, 'PM');
    expect(chatRoleWords(zh, const [ChatRole('gardener')]), ['畅想家']);
    expect(chatRoleWords(zh, const []), isEmpty);
    expect(chatStatusWord(zh, h.status), '等你');
    expect(ChatHost.fromJson({'name': 'x'}), isNull, reason: 'no device, no row');
  });

  test('list_order_puts_needs_you_first_then_seats', () {
    final hosts = [host('a', seat: 0), host('b', seat: 1, status: 'needs_you', since: 50), host('c', seat: 2, status: 'working'),
      host('d'), host('e', seat: 3, status: 'needs_you', since: 20)];
    expect(chatOrder(hosts).map((h) => h.device), ['e', 'b', 'a', 'c', 'd'], reason: 'longest waiting first; the others as they sit');
    // A state that changes does not move a row that is not waiting (spec §7.1).
    final later = [host('a', seat: 0, status: 'news'), host('c', seat: 2, status: 'offline')];
    expect(chatOrder(later).map((h) => h.device), ['a', 'c']);
  });

  test('send_result_words', () {
    ChatSend s(Map<String, Object?> m, {bool queue = false}) => ChatSend.fromJson('看一下', m, queue: queue);
    expect(chatSendWord(zh, s({'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 9}), device: 'mac2'), '送进去了');
    expect(chatSendWord(zh, s({'ok': true, 'result': 'sent', 'when': 'step'}), device: 'mac2'), '送进去了 · 它这一步做完就读到');
    expect(chatSendWord(zh, s({'ok': true, 'result': 'sent', 'when': 'turn'}, queue: true), device: 'mac2'), '送进去了 · 它这一轮做完才读到');
    expect(chatSendWord(zh, s({'ok': true, 'result': 'sent', 'when': 'typing'}), device: 'mac2'), '送进去了 · 等终端里没人打字就送');
    expect(chatSendWord(zh, s({'ok': true, 'result': 'sent'}).read(), device: 'mac2'), '它读到了');
    final busy = s({'ok': false, 'result': 'failed', 'error': 'working', 'no_queue': true}, queue: true);
    expect((chatSendWord(zh, busy, device: 'mac2'), busy.noQueue), ('没送到 · 它在忙，现在收不下', true));
    expect(chatSendWord(zh, s({'ok': false, 'result': 'unsure', 'error': 'unsure'}), device: 'mac2'), '不确定 · 送了，还没回音');
    final blocked = s({'ok': false, 'error': 'blocked', 'ask': {'msg': '发吗？', 'seq': 4}});
    expect((blocked.result, blocked.ask?.seq), (ChatResult.failed, 4));
    expect(chatSendWord(zh, ChatSend.notSent('x', 'offline'), device: 'mac2'), '没送到 · 连不上 mac2');
    expect(chatSendWord(en, ChatSend.notSent('x', 'old version'), device: 'mac2'), "Not sent · that device's rApp is too old for this");
    expect(s({'ok': true, 'result': 'sent', 'sent_at': 9}).at, 9, reason: 'the line is found among the turns by its words and this');
  });

  test('held_lines_parse_and_say_where_they_are', () {
    // 排到后面 for Claude Code: its device keeps the line for the end of the turn (spec §9).
    final s = ChatSend.fromJson('看日志', {'ok': true, 'result': 'held', 'when': 'held', 'held_id': 3, 'sent_at': 9}, queue: true);
    expect((s.result, s.heldId, s.at), (ChatResult.held, 3, 9));
    expect(chatSendWord(zh, s, device: 'mac2'), '排着，这一轮完了送');
    expect(chatSendWord(en, s, device: 'mac2'), 'Queued · goes in when this turn is done');
    expect(ChatSend.fromJson('x', {'ok': true, 'result': 'sent', 'held_id': 3}).heldId, isNull);
    final log = ChatLog.fromJson('mac2', {
      'rows': [],
      'held': [
        {'id': 3, 'text': '看日志', 'at': 9, 'state': 'waiting'},
        {'id': 2, 'text': 'a', 'at': 5, 'ended': 8, 'state': 'void', 'why': 'restarted'},
        {'id': 1, 'text': 'b', 'at': 4, 'ended': 7, 'state': 'sent', 'why': 'sent'},
        {'id': 'x'},
      ],
    });
    expect(log.held.map((h) => (h.id, h.state)), [(3, ChatHeldState.waiting), (2, ChatHeldState.gone), (1, ChatHeldState.sent)]);
    expect(log.held.map((h) => chatHeldWord(zh, h)), ['排着，这一轮完了送', '没送 · 设备重启了，排着的这句作废了', null]);
    String? why(String w) => chatHeldWord(zh, ChatHeld(id: 1, text: '', at: 0, state: ChatHeldState.gone, why: w));
    expect([why('host changed'), why('expired'), why('cancelled')], ['没送 · Host 换了终端，排着的这句作废了', '没送 · 排了 4 小时，这一轮还没完', '撤回了，没送']);
    expect(ChatLog.fromJson('d', {'rows': []}).held, isEmpty, reason: 'an older device tells none');
  });

  test('a log opens at the first answer not seen', () {
    final log = ChatLog.fromJson('d', {
      'rows': [
        {'kind': 'turn', 'at': 1, 'who': {'kind': 'me'}, 'text': 'a', 'answer': {'at': 2, 'text': 'A'}},
        {'kind': 'new', 'at': 3, 'why': 'terminal'},
        {'kind': 'turn', 'at': 4, 'who': {'kind': 'term', 'label': '小布', 'num': '3'}, 'text': 'b', 'answer': {'at': 5, 'text': 'B'}},
        {'kind': 'turn', 'at': 6, 'who': {'kind': 'keys'}, 'answer': {'at': 7, 'text': 'C', 'cut': true}},
      ],
    });
    expect(log.rows.map((r) => r.runtimeType), [ChatTurn, ChatNew, ChatTurn, ChatTurn]);
    expect(log.landing(2), 3, reason: "another terminal's turn is not the owner's");
    expect(log.landing(0), 0);
    expect(log.landing(9), 3, reason: 'all seen: the last');
    final t = log.rows[2] as ChatTurn;
    expect(chatWhoWord(zh, t.who), '（来自 小布）');
    expect(chatWhoWord(zh, (log.rows[3] as ChatTurn).who), isNull);
  });
}
