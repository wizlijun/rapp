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
  test('a card of rapp: its own keys, the lines of the card, a no that may say why', () {
    const card = TermCard('host', cwd: '/w', kinds: ['rm'], never: 'delete', neverLabel: '追不回的删改', note: '清掉旧的');
    final row = TermRow('d\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
        ps: const TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'host 要在 n 里运行', seq: 9,
            ask: TermAsk('command', 'rm -rf /tmp/x', whole: true, buttons: ['允许这一次', '拒绝'])),
        reply: true,
        card: card,
        notes: const [TermNote('boss', '我看可以')]);
    final r = replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
    expect((r.kind, r.denySays, r.seq), (ReplyKind.approve, true, 9));
    expect(r.allow, ['Rapp-Allow-Once']);
    expect(r.deny, ['Rapp-Deny']);
    expect((r.plain, r.quote, r.quoteAll), ('host 要在 n 里运行', 'rm -rf /tmp/x', true));
    expect(r.risk?.why, '追不回的删改');
    expect(r.note, '目录：/w\n永远要问：追不回的删改\nhost 说：清掉旧的\nboss 的意见：我看可以');
  });

  TermRow plainRow(
          {String? note, bool host = true, List<String> kinds = const ['rm'], String cmd = 'rm -rf /tmp/x', bool unknown = false}) =>
      TermRow('d\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
          ps: TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'Host 要在 n 里删文件', seq: 9, ask: TermAsk('command', cmd, whole: true)),
          reply: true,
          card: TermCard('zsh-1', cwd: '/w', kinds: kinds, note: note, host: host, plain: true, unknown: unknown));

  test('a plain card of rapp: headline, command folded, what Host said', () {
    final r = replyOf(_item(HomeKind.waiting), row: plainRow(note: '磁盘只剩 3G'), deviceReply: true);
    expect((r.plain, r.quote), ('Host 要在 n 里删文件', null));
    expect(r.fold!.command, 'rm -rf /tmp/x');
    expect(r.fold!.open, false);
    expect(r.fold!.more, ['目录：/w', '种类：rm']);
    expect(r.note, 'Host 说：「磁盘只剩 3G」');
    expect(replyOf(_item(HomeKind.waiting), row: plainRow(), deviceReply: true).note, 'Host 没说为什么');
    expect(replyOf(_item(HomeKind.waiting), row: plainRow(note: 'x', host: false), deviceReply: true).note, 'zsh-1 说：「x」');
    expect(replyOf(_item(HomeKind.waiting), row: plainRow(kinds: ['lit:foo']), deviceReply: true).fold!.open, true);
    // Not seen through though its kinds were read (an always-asked line, say): the fold opens too.
    expect(replyOf(_item(HomeKind.waiting), row: plainRow(unknown: true), deviceReply: true).fold!.open, true);
    expect(TermCard.parse({'by': 'x', 'plain': true, 'unknown': true})!.unknown, true);
    expect(TermCard.parse({'by': 'x', 'plain': true})!.unknown, false);
    expect(replyOf(_item(HomeKind.waiting), row: plainRow(note: 'a\n  b'), deviceReply: true).note, 'Host 说：「a b」');
    final long = replyOf(_item(HomeKind.waiting), row: plainRow(note: '字' * 130), deviceReply: true);
    expect(long.note, 'Host 说：「${'字' * 120}…」');
  });

  test('an ask card: its allow word goes with the reply; a card without one has none', () {
    expect(TermCard.parse({'by': 'x', 'allow': '允许使用'})!.allow, '允许使用');
    expect(TermCard.parse({'by': 'x', 'allow': ''})!.allow, isNull);
    expect(TermCard.parse({'by': 'x'})!.allow, isNull);
    TermRow row(String? allow) => TermRow('d\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
        ps: const TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'Host 要用 mini 上的 Claude', seq: 9,
            ask: TermAsk('command', '你好', whole: true)),
        reply: true,
        card: TermCard('host', host: true, plain: true, allow: allow));
    expect(replyOf(_item(HomeKind.waiting), row: row('允许发送'), deviceReply: true).allowWord, '允许发送');
    expect(replyOf(_item(HomeKind.waiting), row: row('允许使用'), deviceReply: true).allowWord, '允许使用');
    expect(replyOf(_item(HomeKind.waiting), row: row(null), deviceReply: true).allowWord, isNull);
    expect(const CardReply(ReplyKind.approve, allowWord: '允许使用').withNotes(['a']).allowWord, '允许使用');
  });

  test('an old card (no plain) still shows the command unfolded', () {
    final row = TermRow('d\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
        ps: const TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'x', seq: 9, ask: TermAsk('command', 'ls', whole: true)),
        reply: true,
        card: const TermCard('zsh-1', note: 'hi'));
    final r = replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
    expect((r.quote, r.fold, r.note), ('ls', null, 'zsh-1 说：hi'));
  });

  test('a note on a program\'s own question shows under it', () {
    final row = TermRow('d\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
        ps: const TermPs('blocked', app: 'claude-code', kind: 'permission', msg: 'approve Bash: cargo test', seq: 7),
        reply: true,
        notes: const [TermNote('host', '跑测试，可以')]);
    final r = replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
    expect(r.allow, ['1']);
    expect(r.note, 'host 的意见：跑测试，可以');
  });

  test('Claude Code asking to trust the folder gets 允许 and 拒绝', () {
    final row = TermRow('d\nt', 'n', 'claude', null, 1, 0, 100, false, false,
        ps: const TermPs('blocked', app: 'claude-code', kind: 'permission', msg: 'trust this folder', seq: 1), reply: true);
    final r = replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
    expect(r.kind, ReplyKind.approve);
    expect(r.allow, ['Down', 'Enter']);
    expect(r.deny, ['Esc']);
    expect((r.quote, r.seq), (null, 1));
    expect(r.note, '拒绝的话 Claude Code 会退出');
  });

  test('Codex: a command read off its screen gets 允许 (y) and 拒绝 (Esc)', () {
    TermRow cx(TermAsk? ask) => TermRow('d\nt', 'n', 'codex', null, 1, 0, 100, false, false,
        ps: TermPs('blocked', app: 'codex', kind: 'permission', seq: 3, ask: ask), reply: true);
    final r = replyOf(_item(HomeKind.waiting), row: cx(const TermAsk('command', 'touch a.txt', whole: true)), deviceReply: true);
    expect((r.kind, r.quote, r.seq, r.note), (ReplyKind.approve, 'touch a.txt', 3, null));
    expect(r.allow, ['y']);
    expect(r.deny, ['Esc']);
    final cut = replyOf(_item(HomeKind.waiting), row: cx(const TermAsk('command', 'cargo test\n--all')), deviceReply: true);
    expect((cut.allow, cut.note), (null, '命令可能没显示全，进去看过再答'));
    expect(cut.deny, ['Esc']);
    expect(replyOf(_item(HomeKind.waiting), row: cx(null), deviceReply: true).kind, ReplyKind.none);
  });

  test('dsh-tui: a request read off its screen gets 允许 (a) and 拒绝 (r); its question opens the session', () {
    TermRow ds(String kind, TermAsk? ask) => TermRow('d\nt', 'n', 'dsh-tui', null, 1, 0, 100, false, false,
        ps: TermPs('blocked', app: 'dsh', kind: kind, msg: 'Waiting for your input…', seq: 3, ask: ask), reply: true);
    final r = replyOf(_item(HomeKind.waiting), row: ds('permission', const TermAsk('command', 'echo hi', whole: true)), deviceReply: true);
    expect((r.kind, r.quote, r.seq, r.note), (ReplyKind.approve, 'echo hi', 3, null));
    expect(r.allow, ['a']);
    expect(r.deny, ['r']);
    final cut = replyOf(_item(HomeKind.waiting), row: ds('permission', const TermAsk('command', 'echo a\necho b')), deviceReply: true);
    expect((cut.allow, cut.note), (null, '命令可能没显示全，进去看过再答'));
    expect(cut.deny, ['r']);
    // Not read yet, a plan, or a question: nothing to press here.
    expect(replyOf(_item(HomeKind.waiting), row: ds('permission', null), deviceReply: true).kind, ReplyKind.none);
    expect(replyOf(_item(HomeKind.waiting), row: ds('permission', const TermAsk('plan', 'Ship it?')), deviceReply: true).kind, ReplyKind.none);
    final q = ds('question', const TermAsk('question', 'Which color?', options: ['Red', 'Blue'], whole: true));
    expect(replyOf(_item(HomeKind.waiting), row: q, deviceReply: true).kind, ReplyKind.none);
  });

  test('Gemini CLI: a command read whole gets 允许 (1) and 拒绝 (Esc); a change to a file only 拒绝; one question its answers', () {
    TermRow gm(TermAsk? ask, {String state = 'blocked'}) => TermRow('d\nt', 'n', 'gemini', null, 1, 0, 100, false, false,
        ps: TermPs(state, app: 'gemini', kind: 'permission', seq: 4, ask: ask), reply: true);
    CardReply of(TermRow row) => replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
    final r = of(gm(const TermAsk('command', 'touch a.txt', whole: true, buttons: ['Allow once', 'Allow for this session', 'No, suggest changes (esc)'])));
    expect((r.kind, r.quote, r.seq, r.note), (ReplyKind.approve, 'touch a.txt', 4, null));
    expect(r.allow, ['1']);
    expect(r.deny, ['Esc']);
    // Its choices that last longer than once are not here: what they let through from now on is not on its screen.
    expect(r.buttons, isEmpty);
    final risky = of(gm(const TermAsk('command', 'ls; rm -rf\nbuild', whole: true)));
    expect(risky.risk?.word, '撤不回', reason: 'a command the box wrapped is read as it may have been');
    final cut = of(gm(const TermAsk('command', 'touch a b c\nd e f')));
    expect((cut.allow, cut.note), (null, '命令可能没显示全，进去看过再答'));
    expect(cut.deny, ['Esc']);
    final edit = of(gm(const TermAsk('edit', 'Writing to notes.txt')));
    expect((edit.kind, edit.allow, edit.quote), (ReplyKind.approve, null, 'Writing to notes.txt'));
    expect(edit.deny, ['Esc']);
    expect(edit.note, '改文件要进去看过再答');
    final q = of(gm(const TermAsk('question', 'Which color do you want?', options: ['Red', 'Blue', 'Green'], whole: true)));
    expect(q.kind, ReplyKind.options);
    expect(q.options, ['Red', 'Blue', 'Green']);
    expect(q.optionKeys(1), ['2']);
    // Not read yet, a question that may go on, or a box that is not one of those: nothing to press here.
    expect(of(gm(null)).kind, ReplyKind.none);
    expect(of(gm(const TermAsk('question', 'Which?', options: ['Red', 'Blue']))).kind, ReplyKind.none);
    expect(of(gm(const TermAsk('plan', 'Ship it?'))).kind, ReplyKind.none);
  });

  // The keys rapp-term counts as allowed once or refused (`allow_keys`/`deny_keys` in rust/term/src/serve/commands/gated.rs):
  // a button that sends anything else is only "answered", and never counts towards handing a kind to the Host.
  test('buttons_send_what_rapp_counts', () {
    TermRow tr(String app, {String? msg, TermAsk? ask}) => TermRow('d\nt', 'n', app, null, 1, 0, 100, false, false,
        ps: TermPs('blocked', app: app, kind: 'permission', msg: msg ?? ask?.text, seq: 3, ask: ask), reply: true);
    List<List<String>?> keys(TermRow row) {
      final r = replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
      return [r.allow, r.deny];
    }

    expect(keys(tr('claude-code', msg: 'approve Bash: cargo test')), [['1'], ['Esc']]);
    expect(keys(tr('claude-code', msg: 'trust this folder')), [['Down', 'Enter'], ['Esc']]);
    expect(keys(tr('codex', ask: const TermAsk('command', 'ls', whole: true))), [['y'], ['Esc']]);
    expect(keys(tr('dsh', ask: const TermAsk('command', 'ls', whole: true))), [['a'], ['r']]);
    expect(keys(tr('gemini', ask: const TermAsk('command', 'ls', whole: true))), [['1'], ['Esc']]);
    expect(keys(tr('opencode', ask: const TermAsk('command', 'ls', whole: true))), [['Opencode-Allow-Once'], ['Opencode-Reject']]);
    final boxed = replyOf(_item(HomeKind.waiting),
        row: tr('opencode', ask: const TermAsk('command', 'ls', whole: true, buttons: ['Allow once', 'Always allow', 'Reject'])),
        deviceReply: true);
    final byLabel = {for (final b in boxed.buttons) b.label: b.keys};
    expect([byLabel['允许一次'], byLabel['拒绝']], [['Opencode-Allow-Once'], ['Opencode-Reject']]);
  });

  test('git push is risky', () {
    final r = _w('claude-code', 'approve Bash: git push origin main', kind: 'permission');
    expect(r.risk?.word, '撤不回');
    expect(r.risk?.why, '推上去收不回来');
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
  test('agy waiting with no words to show is go-look only (fb-needs)', () {
    // A message rapp-term could not keep (a command of two lines, too long) is dropped, the question stays.
    expect(_w('antigravity', '', kind: 'permission').kind, ReplyKind.none);
    // What only its status line told: of no app, agy in front.
    final row = TermRow('d\nt', 'n', 'agy', null, 1, 0, 100, false, false,
        ps: const TermPs('blocked', kind: 'permission', seq: 7), fg: 'agy', reply: true);
    expect(replyOf(_item(HomeKind.waiting), row: row, deviceReply: true).kind, ReplyKind.none);
    // What it says in words is answered as before.
    expect(_w('antigravity', 'Approve Bash: cargo test', kind: 'permission').allow, ['1']);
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
    const three = ['Allow once', 'Always allow', 'Reject'];
    String row(CardReply r) => r.buttons.map((b) => '${b.label}=${b.keys.single}/${b.word}${b.primary ? '*' : ''}${b.risky ? '!' : ''}').join(' ');

    test('the buttons are those of the box, the first one on the right', () {
      expect(row(oc(const TermAsk('command', 'touch a', whole: true, buttons: three))),
          '拒绝=Opencode-Reject/已拒绝 总是允许=Opencode-Press:Always allow/在看范围 允许一次=Opencode-Allow-Once/已允许*');
      expect(row(oc(const TermAsk('command', 'touch a', whole: true, buttons: ['Allow once', 'Reject']))),
          '拒绝=Opencode-Reject/已拒绝 允许一次=Opencode-Allow-Once/已允许*');
      expect(row(oc(const TermAsk('command', 'touch a', whole: true, buttons: ['Allow once', 'Allow a day', 'Reject']))),
          '拒绝=Opencode-Reject/已拒绝 Allow a day=Opencode-Press:Allow a day/已按 Allow a day 允许一次=Opencode-Allow-Once/已允许*');
    });
    test('a risky command asks again on what allows it at once, not on what only shows more', () {
      expect(row(oc(const TermAsk('command', 'git push', whole: true, buttons: ['Allow once', 'Always allow', 'Allow a day', 'Reject']))),
          '拒绝=Opencode-Reject/已拒绝 Allow a day=Opencode-Press:Allow a day/已按 Allow a day! 总是允许=Opencode-Press:Always allow/在看范围 允许一次=Opencode-Allow-Once/已允许*!');
    });
    test('what cannot be seen whole can only be refused, whatever the buttons', () {
      for (final a in const [TermAsk('command', 'cat', buttons: three), TermAsk('edit', 'a.dart', buttons: three)]) {
        final r = oc(a);
        expect((r.buttons.length, r.allow, r.deny?.single), (0, null, 'Opencode-Reject'), reason: a.kind);
      }
    });
    test('a scope is confirmed or left', () {
      final r = oc(const TermAsk('scope', 'touch *\nmkdir *', whole: true, buttons: three, of: 'touch a; mkdir b'));
      expect((r.kind, r.plain, r.quote, r.quoteAll, r.note, r.risk), (ReplyKind.approve, '以后这个项目里都不再问：', 'touch *\nmkdir *', true, '确定后，这一条马上执行：touch a; mkdir b', null));
      expect(row(r), '返回=Opencode-Back/已返回 确定总是允许=Opencode-Press:Always allow/已允许*');
      expect((r.buttons.first.settles, r.buttons.last.settles), (false, true));
    });
    test('a risky scope, or one of a risky command, asks again', () {
      for (final (scope, of) in [('git push *', 'git push'), ('git *', 'git\npush origin')]) {
        final r = oc(TermAsk('scope', scope, whole: true, buttons: three, of: of));
        expect((r.risk?.word, r.buttons.last.risky, r.buttons.first.risky), ('撤不回', true, false), reason: scope);
      }
    });
    test('a scope with patterns missing can only be left', () {
      for (final text in ['', 'touch *']) {
        final r = oc(TermAsk('scope', text, buttons: three));
        expect((r.quote, r.plain, r.note, row(r)), (null, null, '命令或以后不再问的范围在这里显示不全。要总是允许，进去看完再按。', '返回=Opencode-Back/已返回'));
      }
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

  group('approve tiers (approve-tier spec §3.9)', () {
    TermRow tiered(String app, String msg, {TermTier? tier = const TermTier(project: 'rapp'), TermAsk? ask}) => TermRow(
        'd\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
        ps: TermPs('blocked', app: app, kind: 'permission', msg: msg, seq: 7, ask: ask), reply: true, tier: tier);
    CardReply of(TermRow row) => replyOf(_item(HomeKind.waiting), row: row, deviceReply: true);
    List<String> labels(CardReply r) => [for (final b in r.tiers) b.label];
    List<List<String>> keys(CardReply r) => [for (final b in r.tiers) b.keys];

    test('a row the device says may be let through gets both, beside 允许', () {
      final r = of(tiered('claude-code', 'approve Bash: cargo test'));
      expect(r.allow, ['1']);
      expect(labels(r), ['这个会话都允许', '在 rapp 里都允许']);
      expect(keys(r), [['Rapp-Allow-Session'], ['Rapp-Allow-Project']]);
      expect([for (final b in r.tiers) b.word], ['这个会话都允许了', '在 rapp 里都允许了']);
      expect(r.tiers.every((b) => !b.primary && !b.risky), isTrue);
      expect(r.withNotes(['x']).tiers.length, 2, reason: 'kept with notes');
    });

    test('the session only where the row names no project (the Host)', () {
      final r = of(tiered('claude-code', 'approve Bash: cargo test', tier: const TermTier()));
      expect(labels(r), ['这个会话都允许']);
    });

    test('none from an old device, or for what cannot be undone', () {
      expect(of(tiered('claude-code', 'approve Bash: cargo test', tier: null)).tiers, isEmpty);
      // The device gives none for it; were it to, the phone still holds back.
      expect(of(tiered('claude-code', 'approve Bash: git push origin main')).tiers, isEmpty);
    });

    test('the other tools that allow once get them too', () {
      const cmd = TermAsk('command', 'cargo test', whole: true, buttons: ['Allow once', 'Always allow', 'Reject']);
      expect(labels(of(tiered('codex', '', ask: const TermAsk('command', 'cargo test', whole: true)))), hasLength(2));
      expect(labels(of(tiered('dsh', '', ask: const TermAsk('command', 'cargo test', whole: true)))), hasLength(2));
      expect(labels(of(tiered('opencode', 'Permission needs input', ask: cmd))), hasLength(2));
      // What is maybe cut takes no 允许, nor any tier.
      expect(of(tiered('codex', '', ask: const TermAsk('command', 'cargo test', whole: false))).tiers, isEmpty);
    });

    test('the device row parses its tier', () {
      final l = termListFromJson({
        'id': 'd',
        'terms': [
          {'id': 'term:pty:a', 'tier': {'project': 'rapp'}},
          {'id': 'term:pty:b', 'tier': {}},
          {'id': 'term:pty:c'},
        ]
      }, 'd');
      expect([for (final r in l.terms) r.tier?.project], ['rapp', null, null]);
      expect([for (final r in l.terms) r.tier != null], [true, true, false]);
    });
  });

  test('withoutWords drops the sentence and keeps every button', () {
    const b = ReplyButton('允许一次', ['x'], '好了', primary: true);
    const r = CardReply(ReplyKind.approve,
        target: ReplyTarget('m', 't'),
        seq: 9,
        allow: ['Rapp-Allow-Once'],
        deny: ['Rapp-Deny'],
        buttons: [b],
        options: ['甲', '乙'],
        planOk: ['1'],
        planRevise: ['3'],
        plain: '要删文件',
        risk: (word: '撤不回', why: '删了'),
        quote: 'rm a',
        quoteAll: true,
        fold: (command: 'rm a', open: true, more: ['目录：/w']),
        note: '注意',
        voice: true,
        denySays: true,
        lasting: true,
        allowWord: '允许使用',
        tiers: [b]);
    final o = r.withoutWords();
    expect(o.denySays, isFalse);
    expect((o.kind, o.target, o.seq, o.allow, o.deny, o.buttons, o.options, o.planOk, o.planRevise),
        (r.kind, r.target, r.seq, r.allow, r.deny, r.buttons, r.options, r.planOk, r.planRevise));
    expect((o.plain, o.risk, o.quote, o.quoteAll, o.fold, o.note, o.voice, o.lasting, o.allowWord, o.tiers),
        (r.plain, r.risk, r.quote, r.quoteAll, r.fold, r.note, r.voice, r.lasting, r.allowWord, r.tiers));
    expect(const CardReply.none().withoutWords().kind, ReplyKind.none);
  });
}
