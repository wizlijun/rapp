import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/reply_model.dart';
import 'package:rapp/ui/lamp.dart';

TermRow _row(String app, String state, String msg, {String? kind, bool reply = true, int seq = 7}) => TermRow(
      'd\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
      ps: TermPs(state, app: app, kind: kind, msg: msg, seq: seq), reply: reply);

HomeItem _item(HomeKind kind, {String id = 'term\nmac\nt1', List<String>? points}) => HomeItem(
      kind: kind,
      id: id,
      lamp: Lamp.active,
      what: 'w',
      program: 'p',
      device: 'd',
      line: 'l',
      since: 0,
      button: HomeButton.goLook,
      points: points,
    );

CardReply _w(String app, String msg, {String? kind, bool reply = true, bool dev = true, List<String>? points}) =>
    replyOf(_item(HomeKind.waiting, points: points),
        row: _row(app, 'blocked', msg, kind: kind, reply: reply), deviceReply: dev);

void main() {
  test('cc permission gives allow and deny', () {
    final r = _w('claude-code', 'approve Bash: cargo test', kind: 'permission');
    expect(r.kind, ReplyKind.approve);
    expect(r.allow, ['1']);
    expect(r.deny, ['Esc']);
    expect(r.plain, '想跑测试');
    expect(r.quote, 'cargo test');
    expect(r.risk, isNull);
    expect(r.seq, 7);
    expect(r.target, const ReplyTarget('mac', 't1'));
  });
  test('git push is risky', () {
    final r = _w('claude-code', 'approve Bash: git push origin main', kind: 'permission');
    expect(r.risk?.word, '撤不回');
    expect(r.risk?.why, '推上去以后收不回来');
  });
  test('old device shows go-look only', () {
    expect(_w('claude-code', 'approve Bash: ls', kind: 'permission', dev: false).kind, ReplyKind.none);
  });
  test('session from old holder shows go-look only', () {
    expect(_w('claude-code', 'approve Bash: ls', kind: 'permission', reply: false).kind, ReplyKind.none);
  });
  test('center-only item shows go-look only', () {
    expect(replyOf(_item(HomeKind.waiting), row: null, deviceReply: true).kind, ReplyKind.none);
  });
  test('empty msg shows go-look only', () {
    expect(_w('claude-code', '', kind: 'permission').kind, ReplyKind.none);
  });
  test('codex permission is go-look only', () {
    expect(_w('codex', 'approve Bash: cargo test', kind: 'permission').kind, ReplyKind.none);
  });
  test('cc question gives numbered options', () {
    final r = _w('claude-code', 'answer: 用哪个 (甲 · 乙 · 丙)', kind: 'question');
    expect(r.kind, ReplyKind.options);
    expect(r.options, ['甲', '乙', '丙']);
    expect(r.optionKeys(1), ['2']);
  });
  group('opencode', () {
    CardReply oc(TermAsk? ask) => replyOf(_item(HomeKind.waiting),
        row: TermRow('d\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
            ps: TermPs('blocked', app: 'opencode', kind: 'permission', msg: ask?.text, seq: 7, ask: ask), reply: true),
        deviceReply: true);

    test('a command it read whole can be allowed once', () {
      final r = oc(const TermAsk('command', 'cargo test', whole: true));
      expect(r.kind, ReplyKind.approve);
      expect(r.allow, ['Opencode-Allow-Once']);
      expect(r.deny, ['Opencode-Reject']);
      expect((r.quote, r.quoteAll, r.plain, r.seq), ('cargo test', true, '想跑测试', 7));
      expect(r.note, '拒绝的话，这个会话里其他在等的请求也会一起拒绝');
    });
    test('a command that may go on can only be refused', () {
      final r = oc(const TermAsk('command', 'cat > a <<EOF\n1\n2'));
      expect(r.allow, isNull);
      expect(r.deny, ['Opencode-Reject']);
      expect(r.note, startsWith('命令在这里显示不全。要允许，进去看完再按。'));
    });
    test('a risky command is seen across wrapped rows', () {
      for (final c in ['git push origin main', 'git\npush origin main', 'cd a\ngit pu\nsh']) {
        expect(oc(TermAsk('command', c, whole: true)).risk?.word, '撤不回', reason: c);
      }
    });
    test('several rows get no plain words', () {
      expect(oc(const TermAsk('command', 'cargo test\necho x > y', whole: true)).plain, isNull);
    });
    test('an edit is its file, and can only be refused: there may be more files', () {
      final r = oc(const TermAsk('edit', 'lib/a.dart'));
      expect(r.allow, isNull);
      expect(oc(const TermAsk('edit', 'lib/a.dart', whole: true)).allow, isNull);
      expect(r.note, startsWith('它可能一次改好几个文件，这里只看得到一个。要允许，进去看完再按。'));
      expect((r.kind, r.quote, r.risk), (ReplyKind.approve, 'lib/a.dart', null));
    });
    test('a question gives its options', () {
      final r = oc(const TermAsk('question', '选一个', options: ['Red', 'Blue'], whole: true));
      expect((r.kind, r.options.join(), r.optionKeys(1).single, r.note), (ReplyKind.options, 'RedBlue', '2', null));
    });
    test('nothing read, or a kind from a newer device, is go-look only', () {
      expect(oc(null).kind, ReplyKind.none);
      expect(oc(const TermAsk('url', 'x', whole: true)).kind, ReplyKind.none);
    });
  });
  test('cc plan with points gives review', () {
    final r = _w('claude-code', 'approve plan', kind: 'permission', points: ['a', 'b', 'c']);
    expect(r.kind, ReplyKind.review);
    expect(r.planOk, ['2']);
    expect(r.planRevise, ['3']);
  });
  test('cc plan without points is go-look only', () {
    expect(_w('claude-code', 'approve plan', kind: 'permission').kind, ReplyKind.none);
    expect(_w('claude-code', 'approve plan', kind: 'permission', points: []).kind, ReplyKind.none);
  });
  test('done gives voice', () {
    final r = replyOf(_item(HomeKind.done), row: _row('claude-code', 'done', 'ok'), deviceReply: true);
    expect(r.kind, ReplyKind.done);
    expect(r.voice, isTrue);
  });
  test('done on old device has no voice', () {
    final row = _row('claude-code', 'done', 'ok');
    expect(replyOf(_item(HomeKind.done), row: row, deviceReply: false).kind, ReplyKind.none);
    expect(replyOf(_item(HomeKind.done), row: _row('claude-code', 'done', 'ok', reply: false), deviceReply: true).voice, isFalse);
    expect(replyOf(_item(HomeKind.done), row: null, deviceReply: true).voice, isFalse);
    expect(replyOf(_item(HomeKind.done, id: 'x'), row: row, deviceReply: true).kind, ReplyKind.none);
  });
}
