import 'dart:convert';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/worker_session_port.dart';

import 'fake_session_link.dart';

const cmd = 1 << 20;

/// A clipboard in memory: the system's is never touched.
class Board extends FakeHost {
  SessionCopy? copy;
  int reads = 0;
  final writes = <String?>[];
  String? get text => copy?.text;
  set text(String? v) => copy = v == null ? null : SessionCopy('text', text: v);

  @override
  Future<SessionCopy?> readClipboard() async {
    reads++;
    return copy;
  }

  @override
  Future<bool> writeClipboard(SessionCopy c) async {
    copy = c;
    writes.add(c.text);
    return true;
  }
}

/// One client: its clipboard and its sessions of the remote.
class Client {
  final board = Board();
  late final port = WorkerSessionPort(OneLink(FakeLink()), board, framePresented: () async {});
  final links = <int, FakeLink>{};

  FakeLink open(int sid) {
    final link = links[sid] = FakeLink();
    port.seedSessionForTest(sid, link, reading: true);
    return link;
  }

  List<Map<String, dynamic>> sent(int sid) =>
      [for (final l in links[sid]!.sent) jsonDecode(l) as Map<String, dynamic>];
  List<String> cmds(int sid) => [for (final m in sent(sid)) m['cmd'] as String];

  /// The remote's clipboard changed.
  void remoteCopy(int sid, String? text, {int id = 1, bool truncated = false, String kind = 'text'}) =>
      links[sid]!.push([
        0,
        ...utf8.encode(jsonEncode({
          'event': 'clip',
          'id': id,
          'text': text,
          'truncated': truncated,
          'info': {'kind': kind},
        })),
      ]);

  void pasted(int sid, {String error = ''}) {
    final seq = sent(sid).lastWhere((m) => m['cmd'] == 'paste')['seq'];
    links[sid]!.push([0, ...utf8.encode(jsonEncode({'event': 'paste_result', 'seq': seq, 'error': error}))]);
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  void run(void Function(FakeAsync t, Client c) body) => fakeAsync((t) => body(t, Client()));

  /// The person has been in session [sid] for a while.
  void use(FakeAsync t, Client c, int sid) {
    c.port.clipboardActive(sid);
    t.elapse(const Duration(seconds: 2));
  }

  void wait(FakeAsync t, [int ms = 50]) => t.elapse(Duration(milliseconds: ms));

  void key(Client c, int sid, int code) {
    c.port.keyEvent(sid, code, cmd, down: true);
    c.port.keyEvent(sid, code, cmd, down: false);
  }

  test('1: copied here, pasted there: the text goes with the paste', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.board.text = 'local';
        key(c, 1, 9);
        wait(t);
        expect(c.sent(1).single['cmd'], 'paste');
        expect(c.sent(1).single['text'], 'local');
        c.pasted(1);
        wait(t);
        expect(c.cmds(1), ['paste']); // the V's release went with it
      }));

  test('2: copied there while in use: on this clipboard', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        key(c, 1, 8);
        wait(t, 200);
        c.remoteCopy(1, 'remote');
        wait(t);
        expect(c.board.text, 'remote');
      }));

  test('3: copy and paste inside the remote: the key alone', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        key(c, 1, 8);
        c.remoteCopy(1, 'remote');
        wait(t);
        key(c, 1, 9);
        wait(t);
        expect(c.cmds(1), ['key', 'key', 'key', 'key']);
      }));

  test('3: paste before the copy is answered is still the remote\'s', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.board.text = 'old';
        key(c, 1, 8);
        key(c, 1, 9);
        wait(t);
        expect(c.cmds(1), ['key', 'key', 'key', 'key']);
        expect(c.board.reads, 0);
      }));

  test('4 and 14: coming to the window writes nothing', () => run((t, c) {
        c.open(1);
        c.board.text = 'mine';
        c.remoteCopy(1, 'before');
        wait(t);
        use(t, c, 1);
        c.port.clipboardActive(null);
        use(t, c, 1);
        expect(c.board.writes, isEmpty);
      }));

  test('5: changed while nobody was in it: not sent, not on return either', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.port.clipboardActive(null);
        wait(t, 3000);
        c.remoteCopy(1, 'agent');
        wait(t);
        use(t, c, 1);
        expect(c.board.writes, isEmpty);
      }));

  test('6: changed while the window is in use: counts as the person', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.remoteCopy(1, 'program');
        wait(t);
        expect(c.board.writes, ['program']);
      }));

  test('7 and 8: of two clients only the one in use gets it, and each pastes its own', () {
    fakeAsync((t) {
      final a = Client(), b = Client();
      a.open(1);
      b.open(1);
      use(t, a, 1);
      a.remoteCopy(1, 'r');
      b.remoteCopy(1, 'r');
      wait(t);
      expect(a.board.writes, ['r']);
      expect(b.board.writes, isEmpty);
      b.board.text = 'from b';
      use(t, b, 1);
      key(b, 1, 9);
      wait(t);
      expect(b.sent(1).single['text'], 'from b');
    });
  });

  test('9: of several windows only the one in use', () => run((t, c) {
        c.open(1);
        c.open(2);
        use(t, c, 2);
        c.remoteCopy(1, 'one');
        wait(t);
        expect(c.board.writes, isEmpty);
        c.remoteCopy(2, 'two');
        wait(t);
        expect(c.board.writes, ['two']);
      }));

  test('12: copied there, pasted there, after the text reached this side: pastes it', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.remoteCopy(1, 'A');
        wait(t);
        key(c, 1, 9);
        wait(t);
        expect(c.cmds(1), ['key', 'key']);
      }));

  test('13: a program changed the remote while away: paste brings back what the person copied', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.remoteCopy(1, 'A');
        wait(t);
        c.port.clipboardActive(null);
        wait(t, 3000);
        c.remoteCopy(1, 'B', id: 2);
        wait(t);
        use(t, c, 1);
        key(c, 1, 9);
        wait(t);
        expect(c.sent(1).single['text'], 'A');
      }));

  test('15: a password is never announced by the host, so nothing here to write', () {}, skip: 'host rule');

  test('16: not plain text: nothing written here, nothing cleared there', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.board.text = 'mine';
        c.remoteCopy(1, null, kind: 'image');
        wait(t);
        expect(c.board.writes, isEmpty);
        key(c, 1, 9); // the remote's image: the remote pastes it
        wait(t);
        expect(c.cmds(1), ['key', 'key']);
        // An image on this side: the key goes on, nothing is pushed over the remote's clipboard.
        c.port.clipboardActive(null);
        use(t, c, 1);
        c.board.copy = const SessionCopy('image');
        key(c, 1, 9);
        wait(t);
        expect(c.cmds(1), ['key', 'key', 'key', 'key']);
      }));

  test('17: over 1 MB goes neither way and says so', () => run((t, c) {
        c.open(1);
        final said = <String>[];
        c.port.events.listen((e) {
          if (e is TransferStatusEvent && e.status != null) said.add(e.status!);
        });
        use(t, c, 1);
        c.remoteCopy(1, 'cut', truncated: true);
        wait(t);
        expect(c.board.writes, isEmpty);
        c.board.text = 'x' * ((1 << 20) + 1);
        c.port.clipboardActive(null);
        use(t, c, 1);
        key(c, 1, 9);
        wait(t);
        expect(c.cmds(1), isEmpty);
        expect(said, ['复制的内容太长（超过 1 MB），没有拿过来', '这段太长（超过 1 MB），没有粘过去']);
      }));

  test('18: this clipboard is read for a paste only', () => run((t, c) {
        c.open(1);
        c.board.text = 'mine';
        use(t, c, 1);
        key(c, 1, 8);
        c.remoteCopy(1, 'r');
        key(c, 1, 0);
        wait(t, 3000);
        c.port.clipboardActive(null);
        use(t, c, 1);
        expect(c.board.reads, 0);
        key(c, 1, 9);
        wait(t);
        expect(c.board.reads, 1);
      }));

  test('19: nothing but the person\'s copies is written here', () => run((t, c) {
        c.open(1);
        c.remoteCopy(1, 'x');
        wait(t);
        use(t, c, 1);
        c.remoteCopy(1, 'y', id: 2);
        wait(t);
        expect(c.board.writes, ['y']);
      }));

  test('keys typed after a paste wait until it is done', () => run((t, c) {
        c.open(1);
        use(t, c, 1);
        c.board.text = 'local';
        key(c, 1, 9);
        c.port.keyEvent(1, 36, 0, down: true);
        wait(t);
        expect(c.cmds(1), ['paste']);
        c.pasted(1);
        wait(t);
        expect(c.cmds(1), ['paste', 'key']);
      }));

  test('another screen of the machine uses the main screen\'s clipboard', () => run((t, c) {
        c.open(1);
        c.open(2);
        c.port.clipboardActive(2, carrier: 1);
        wait(t, 2000);
        c.remoteCopy(1, 'r');
        wait(t);
        expect(c.board.writes, ['r']);
        c.port.clipboardActive(null);
        c.port.clipboardActive(2, carrier: 1);
        c.board.text = 'mine';
        key(c, 2, 9);
        wait(t);
        expect(c.sent(1).single['cmd'], 'paste');
        expect(c.cmds(2), isEmpty);
      }));
}
