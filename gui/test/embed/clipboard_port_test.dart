// SF-261212-04: the clipboard between this device and the remote, through the Flutter session port (Windows, Linux,
// Android). Test names carry the case numbers of the design: #1–#19, and N1–N3 for the three added later.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/clip_stamp.dart';
import 'package:rapp/embed/clip_sync.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/worker_session_port.dart';

import 'fake_session_link.dart';

/// This device's clipboard in memory. [numbered]: it has a change number (Windows, Mac); else stamps are what it
/// holds (Linux, Android).
class ClipHost extends FakeHost {
  ClipHost({this.numbered = true});
  final bool numbered;
  SessionCopy? board;
  int changes = 0, reads = 0;
  bool concealed = false;
  final written = <String>[];

  /// The person copies [text] here.
  void copy(String text, {bool secret = false}) {
    board = SessionCopy('text', text: text, uti: 'public.utf8-plain-text');
    concealed = secret;
    changes++;
  }

  void copyImage() {
    board = SessionCopy('image', bytes: Uint8List.fromList([1, 2, 3]), uti: 'public.png');
    concealed = false;
    changes++;
  }

  @override
  Future<SessionCopy?> readClipboard() async {
    reads++;
    return board;
  }

  @override
  Future<bool> writeClipboard(SessionCopy copy) async {
    board = copy;
    concealed = false;
    changes++;
    written.add(copy.text ?? copy.kind);
    return true;
  }

  /// Holds the next stamp reads back until completed (input meanwhile must wait).
  Completer<void>? gate;

  @override
  Future<Object?> clipboardStamp() async {
    await gate?.future;
    return numbered ? changes : clipFingerprint(await readClipboard());
  }

  @override
  Future<bool> clipboardConcealed() async => concealed;

  /// The runner's calls about detached windows.
  Future<Object?> Function(MethodCall call)? native;
  @override
  Future<void> init(Future<Object?> Function(MethodCall call) onDetachCall) async => native = onDetachCall;
  @override
  bool get supportsDetach => true;
}

const cmd = clipCommand, ctrl = clipControl, shift = clipShift;

class Rig {
  Rig({bool numbered = true}) : host = ClipHost(numbered: numbered) {
    port = WorkerSessionPort(OneLink(link), host, framePresented: () async {}, clipClock: () => now);
  }
  final link = FakeLink();
  final ClipHost host;
  late final WorkerSessionPort port;
  int now = 0;

  /// What went to the worker, as commands.
  List<Map<String, dynamic>> get sent => [for (final l in link.sent) jsonDecode(l) as Map<String, dynamic>];
  List<Map<String, dynamic>> sentCmd(String c) => sent.where((m) => m['cmd'] == c).toList();
  List<String> get keys => [
        for (final m in sent)
          if (m['cmd'] == 'key') '${m['keyCode']}:${m['modifiers']}:${m['down']}'
          else if (const {'clip_set', 'paste', 'clip_hold'}.contains(m['cmd'])) '${m['cmd']}:${m['text']}'
          else if (m['cmd'] == 'mouse') 'mouse',
      ];

  Future<void> start(Object sid, {ClipKeys keys = ClipKeys.mac, bool clipSet = true, bool clipMenu = false, bool use = true}) async {
    port.seedSessionForTest(sid, link, reading: true);
    if (use) await active(sid, keys: keys, clipSet: clipSet, clipMenu: clipMenu);
  }

  Future<void> active(Object? sid, {Object? carrier, ClipKeys keys = ClipKeys.mac, bool clipSet = true, bool clipMenu = false}) async {
    await port.invoke('clipboard_active', {
      'sid': sid,
      'carrier': carrier ?? sid,
      'keys': keys.name,
      'clip_set': clipSet,
      'clip_menu': clipMenu,
    });
  }

  /// A mouse press or release there, not waited on.
  Future<Object?> mouse(Object sid, String kind, String button) =>
      port.invoke('mouse', {'sid': sid, 'window': 1, 'kind': kind, 'button': button, 'x': 1.0, 'y': 1.0, 'clicks': 1});

  /// Everything that went, mouse included, in order.
  List<String> get order => [
        for (final m in sent)
          if (m['cmd'] == 'key') '${m['keyCode']}:${m['modifiers']}:${m['down']}'
          else if (m['cmd'] == 'mouse') 'mouse:${m['kind']}:${m['button']}'
          else if (m['cmd'] == 'text') 'text:${m['text']}'
          else '${m['cmd']}:${m['text']}',
      ];

  /// In use for a while: what arrives now is the person's.
  Future<void> inUse(Object sid, {ClipKeys keys = ClipKeys.mac, bool clipSet = true}) async {
    await active(sid, keys: keys, clipSet: clipSet);
    now += 1000;
  }

  Future<void> away() async {
    await active(null);
    now += 1000;
  }

  /// The remote's clipboard changed (as the worker reports it).
  Future<void> clip(int id, {String? text, String kind = 'text', bool truncated = false}) async {
    link.push([0, ...utf8.encode(jsonEncode({
      'event': 'clip',
      'id': id,
      'text': text,
      'truncated': truncated,
      'info': {'kind': kind, if (text != null) 'bytes': utf8.encode(text).length, if (kind == 'unsupported') 'label': '复制了一条内容，没有发过来'},
    }))]);
    await settle();
  }

  Future<void> settle() async {
    for (var i = 0; i < 20; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  Future<void> key(Object sid, int code, int mods, {bool? down}) async {
    await port.invoke('key', {'sid': sid, 'keyCode': code, 'modifiers': mods, 'down': ?down});
    await settle();
  }

  /// A paste key pressed and released there.
  Future<void> paste(Object sid, {int mods = cmd, int code = 9}) async {
    await key(sid, code, mods, down: true);
    await key(sid, code, mods, down: false);
  }

  /// The host answers the last clip_set / paste with [error].
  Future<void> answer({String error = ''}) async {
    final last = sent.lastWhere((m) => m['cmd'] == 'clip_set' || m['cmd'] == 'paste');
    link.push([0, ...utf8.encode(jsonEncode({'event': 'paste_result', 'seq': last['seq'], 'error': error}))]);
    await settle();
  }

  final statuses = <String?>[];
  void watch() => port.events.listen((e) {
        if (e is TransferStatusEvent) statuses.add(e.status);
      });
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('copies made there', () {
    test('#2 #6 in use: a copy there is written here, once', () async {
      final r = Rig();
      await r.start(1);
      r.now += 1000;
      await r.clip(5, text: 'A');
      expect(r.host.written, ['A']);
      expect(r.host.board?.text, 'A');
    });

    test('#4 #5 #7 #14 not in use: nothing is written, not then and not when it comes back', () async {
      final r = Rig();
      r.host.copy('mine');
      await r.start(1, use: false);
      await r.clip(5, text: 'program');
      await r.inUse(1);
      await r.away();
      await r.clip(6, text: 'someone there');
      await r.inUse(1);
      expect(r.host.written, isEmpty);
      expect(r.host.board?.text, 'mine');
    });

    test('#4 a change that arrives just after switching there happened before: not written', () async {
      final r = Rig();
      r.host.copy('mine');
      await r.start(1);
      r.now += 200;
      await r.clip(5, text: 'program');
      expect(r.host.board?.text, 'mine');
    });

    test('#8 #9 only the session in use takes copies; the others do not', () async {
      final r = Rig();
      r.port.seedSessionForTest(2, FakeLink(), reading: false);
      await r.start(1);
      await r.inUse(2);
      await r.clip(5, text: 'from 1, not in use');
      expect(r.host.written, isEmpty);
      await r.inUse(1);
      await r.clip(6, text: 'from 1, in use');
      expect(r.host.written, ['from 1, in use']);
    });

    test('#16 an image or files there: nothing written here, nothing cleared', () async {
      final r = Rig();
      r.host.copy('mine');
      await r.start(1);
      r.now += 1000;
      await r.clip(5, kind: 'image');
      expect(r.host.written, isEmpty);
      expect(r.host.board?.text, 'mine');
    });

    test('#15 a password there (clip 0): nothing written, no row in the clip list', () async {
      final r = Rig();
      final rows = <ClipsEvent>[];
      r.port.events.listen((e) {
        if (e is ClipsEvent) rows.add(e);
      });
      await r.start(1);
      r.now += 1000;
      await r.clip(0, kind: 'unsupported');
      expect(r.host.written, isEmpty);
      expect(rows, isEmpty);
    });

    test('#17 text the host cut: not written, said', () async {
      final r = Rig()..watch();
      await r.start(1);
      r.now += 1000;
      await r.clip(5, text: 'x', truncated: true);
      expect(r.host.written, isEmpty);
      expect(r.statuses, contains(copyTooLongWhy));
    });

    test('#19 a clipboard history here sees one entry per copy there, none for switching', () async {
      final r = Rig();
      await r.start(1);
      r.now += 1000;
      await r.clip(5, text: 'A');
      await r.away();
      await r.clip(6, text: 'B');
      await r.inUse(1);
      await r.away();
      await r.inUse(1);
      expect(r.host.written, ['A']);
    });

    test('a right click writes no clipboard anywhere', () async {
      final r = Rig();
      r.host.copy('mine');
      await r.start(1);
      r.now += 1000;
      await r.port.invoke('mouse', {'sid': 1, 'window': 1, 'kind': 'down', 'button': 'right', 'x': 1.0, 'y': 1.0, 'clicks': 1});
      await r.port.invoke('mouse', {'sid': 1, 'window': 1, 'kind': 'up', 'button': 'right', 'x': 1.0, 'y': 1.0, 'clicks': 1});
      await r.settle();
      expect(r.sentCmd('clip_set'), isEmpty);
      expect(r.sentCmd('paste'), isEmpty);
      expect(r.host.reads, 0);
      expect(r.host.written, isEmpty);
    });
  });

  group('pastes there', () {
    test('#1 copied here: this text goes there first, then the paste key', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1);
      await r.key(1, 9, cmd, down: true);
      expect(r.keys, ['clip_set:L']);
      await r.answer();
      await r.key(1, 9, cmd, down: false);
      expect(r.keys, ['clip_set:L', '9:$cmd:true', '9:$cmd:false']);
    });

    test('#1 a second paste of the same copy is the key alone', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1);
      await r.key(1, 9, cmd, down: true);
      await r.answer();
      await r.key(1, 9, cmd, down: false);
      await r.paste(1);
      expect(r.sentCmd('clip_set'), hasLength(1));
      expect(r.sentCmd('key'), hasLength(4));
    });

    test('#3 #12 copied there and pasted there: the key alone, the clipboard here not even read', () async {
      final r = Rig();
      await r.start(1);
      r.now += 1000;
      await r.key(1, 8, cmd, down: true);
      await r.key(1, 8, cmd, down: false);
      await r.clip(5, text: 'A');
      final reads = r.host.reads;
      await r.paste(1);
      expect(r.sentCmd('clip_set'), isEmpty);
      expect(r.keys.last, '9:$cmd:false');
      expect(r.host.reads, reads);
    });

    test('#3 copy there and paste at once, before the copy arrives: the key alone', () async {
      final r = Rig();
      r.host.copy('old here');
      await r.start(1);
      r.now += 1000;
      await r.key(1, 8, cmd, down: true);
      await r.key(1, 8, cmd, down: false);
      r.now += 200;
      await r.paste(1);
      expect(r.sentCmd('clip_set'), isEmpty);
    });

    test('#13 a program changed it there while away: the person\'s text goes back first', () async {
      final r = Rig();
      await r.start(1);
      r.now += 1000;
      await r.clip(5, text: 'A');
      await r.away();
      await r.clip(6, text: 'B');
      await r.inUse(1);
      await r.key(1, 9, cmd, down: true);
      expect(r.keys.last, 'clip_set:A');
      await r.answer();
      expect(r.keys.last, '9:$cmd:true');
    });

    test('N1 an image copied there, away and back: the key alone (the image is pasted)', () async {
      final r = Rig();
      r.host.copy('old here');
      await r.start(1);
      r.now += 1000;
      await r.clip(5, kind: 'image');
      await r.away();
      await r.inUse(1);
      await r.paste(1);
      expect(r.sentCmd('clip_set'), isEmpty);
      expect(r.keys, ['9:$cmd:true', '9:$cmd:false']);
    });

    test('N2 a password copied there (clip 0), away and back: the key alone (the password is pasted)', () async {
      final r = Rig();
      r.host.copy('old here');
      await r.start(1);
      r.now += 1000;
      await r.clip(0, kind: 'unsupported');
      await r.away();
      await r.inUse(1);
      await r.paste(1);
      expect(r.sentCmd('clip_set'), isEmpty);
      expect(r.keys, ['9:$cmd:true', '9:$cmd:false']);
    });

    test('N3 an image copied there, then text copied here: the text goes', () async {
      final r = Rig();
      await r.start(1);
      r.now += 1000;
      await r.clip(5, kind: 'image');
      await r.away();
      r.host.copy('here');
      await r.inUse(1);
      await r.key(1, 9, cmd, down: true);
      expect(r.keys, ['clip_set:here']);
    });

    for (final numbered in [true, false]) {
      test('N1 N3 the same with ${numbered ? 'a change number' : 'content stamps'}', () async {
        final r = Rig(numbered: numbered);
        r.host.copy('here before');
        await r.start(1);
        r.now += 1000;
        await r.clip(5, kind: 'image');
        await r.paste(1);
        expect(r.sentCmd('clip_set'), isEmpty);
        r.host.copy('here after');
        await r.key(1, 9, cmd, down: true);
        expect(r.keys.last, 'clip_set:here after');
      });
    }

    test('#15 a password here is not sent: said, and no key goes', () async {
      final r = Rig()..watch();
      r.host.copy('pw', secret: true);
      await r.start(1);
      await r.paste(1);
      expect(r.sent, isEmpty);
      expect(r.statuses, contains(pasteSecretWhy));
      expect(r.host.reads, 0, reason: 'a password is never read');
    });

    test('#16 an image here: said, and the remote\'s own is not pasted instead', () async {
      final r = Rig()..watch();
      r.host.copyImage();
      await r.start(1);
      await r.paste(1);
      expect(r.sentCmd('key'), isEmpty);
      expect(r.statuses, contains(pasteNotTextWhy));
    });

    test('#17 over 1 MB here: said, nothing goes', () async {
      final r = Rig()..watch();
      r.host.copy('x' * (clipTextLimit + 1));
      await r.start(1);
      await r.paste(1);
      expect(r.sentCmd('key'), isEmpty);
      expect(r.statuses, contains(pasteTooLongWhy));
    });

    test('#18 the clipboard here is read only for a paste that needs it', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1);
      r.now += 1000;
      await r.clip(5, text: 'A');
      await r.away();
      await r.inUse(1);
      await r.key(1, 0, 0, down: true);
      expect(r.host.reads, 0);
      await r.paste(1);
      expect(r.host.reads, 0, reason: 'the copy there is the last one');
      r.host.copy('M');
      await r.key(1, 9, cmd, down: true);
      expect(r.host.reads, 1);
    });

    test('keys typed while a paste is on its way wait for it, in order', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1);
      await r.key(1, 9, cmd, down: true);
      await r.key(1, 9, cmd, down: false);
      await r.key(1, 0, 0, down: true);
      await r.key(1, 0, 0, down: false);
      expect(r.keys, ['clip_set:L']);
      await r.answer();
      expect(r.keys, ['clip_set:L', '9:$cmd:true', '9:$cmd:false', '0:0:true', '0:0:false']);
    });

    test('a failed clip_set: said, the key does not go, its release neither', () async {
      final r = Rig()..watch();
      r.host.copy('L');
      await r.start(1);
      await r.key(1, 9, cmd, down: true);
      await r.answer(error: 'screen locked');
      await r.key(1, 9, cmd, down: false);
      expect(r.keys, ['clip_set:L']);
      expect(r.statuses, contains('粘贴没成功：远端已锁屏，需要在远端解锁'));
    });

    test('an older host without clip_set: plain ⌘V goes as paste, ⌘⇧V goes as it is', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1, clipSet: false);
      await r.key(1, 9, cmd, down: true);
      expect(r.keys, ['paste:L']);
      await r.answer();
      await r.key(1, 9, cmd, down: false);
      expect(r.keys, ['paste:L']);
      await r.paste(1, mods: cmd | shift);
      expect(r.keys, ['paste:L', '9:${cmd | shift}:true', '9:${cmd | shift}:false']);
    });

    test('Windows: ⌃V and ⇧Insert paste too; on a Mac ⌃V is just a key', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1, keys: ClipKeys.windows);
      await r.key(1, 9, ctrl, down: true);
      expect(r.keys, ['clip_set:L']);
      await r.answer();
      final m = Rig();
      m.host.copy('L');
      await m.start(1);
      await m.paste(1, mods: ctrl);
      expect(m.keys, ['9:$ctrl:true', '9:$ctrl:false']);
      final w = Rig();
      w.host.copy('L');
      await w.start(1, keys: ClipKeys.windows);
      await w.key(1, 114, shift, down: true);
      expect(w.keys, ['clip_set:L']);
    });

    test('a key from the key bar (pressed and released at once) pastes the same way', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1);
      await r.key(1, 9, cmd);
      await r.answer();
      expect(r.keys, ['clip_set:L', '9:$cmd:null']);
    });

    test('a detached window, whose focus is not reported, is in use for a moment after input on it', () async {
      final r = Rig();
      await r.port.init();
      await r.start(1, use: false);
      await r.port.invoke('detach', {'sid': 1, 'text': '', 'blocks': const []});
      await r.host.native!(const MethodCall('mouse', {'sid': 1, 'window': 1, 'kind': 'down', 'button': 'left', 'x': 1.0, 'y': 1.0, 'clicks': 1}));
      r.now += 1000;
      await r.clip(5, text: 'used');
      expect(r.host.written, ['used']);
      await Future<void>.delayed(WorkerSessionPort.clipTouchFor + const Duration(milliseconds: 100));
      r.now += 5000;
      await r.clip(6, text: 'left alone');
      expect(r.host.written, ['used']);
    }, timeout: const Timeout(Duration(seconds: 20)));

    test('#8 #9 another screen of the machine uses the main screen\'s clipboard: pushed there, key here', () async {
      final r = Rig();
      final screen = FakeLink();
      r.host.copy('L');
      await r.start(1, use: false);
      r.port.seedSessionForTest(2, screen, reading: false);
      await r.active(2, carrier: 1);
      await r.port.invoke('key', {'sid': 2, 'keyCode': 9, 'modifiers': cmd, 'down': true});
      await r.settle();
      expect(r.keys, ['clip_set:L']);
      await r.answer();
      expect(screen.sent.map((l) => jsonDecode(l)['cmd']), ['key']);
    });
  });

  group('SF-261212-06 the remote right-click menu\'s 「粘贴」', () {
    test('SF-261212-06 #5 copied here last: clip_hold goes before the right press, input meanwhile waits in order', () async {
      final r = Rig()..watch();
      r.host.copy('L');
      await r.start(1, clipMenu: true);
      r.host.gate = Completer<void>();
      await r.mouse(1, 'down', 'right');
      await r.port.invoke('key', {'sid': 1, 'keyCode': 0, 'modifiers': 0, 'down': true});
      await r.port.invoke('key', {'sid': 1, 'keyCode': 0, 'modifiers': 0, 'down': false});
      await r.mouse(1, 'up', 'right');
      await r.port.invoke('scroll', {'sid': 1, 'window': 1, 'dx': 0.0, 'dy': 1.0});
      await r.mouse(1, 'down', 'left');
      await r.settle();
      expect(r.sent, isEmpty, reason: 'the right press and what follows wait for the decision');
      r.host.gate!.complete();
      r.host.gate = null;
      await r.settle();
      expect(r.order, ['clip_hold:L', 'mouse:down:right', '0:0:true', '0:0:false', 'mouse:up:right', 'scroll:null', 'mouse:down:left']);
      expect(r.sentCmd('clip_hold').single.keys.toSet(), {'cmd', 'text'}, reason: 'no seq: the host does not answer');
      expect(r.host.written, isEmpty, reason: 'nothing written here');
      expect(r.statuses, isEmpty);
    });

    test('SF-261212-06 the app locks while a right press is being decided: no clip_hold, the press still goes', () async {
      final r = Rig()..watch();
      r.host.copy('L');
      await r.start(1, clipMenu: true);
      r.host.gate = Completer<void>();
      await r.mouse(1, 'down', 'right');
      await r.settle();
      expect(r.sent, isEmpty);
      r.port.setLocked(true);
      r.host.gate!.complete();
      r.host.gate = null;
      await r.settle();
      expect(r.sentCmd('clip_hold'), isEmpty, reason: 'nothing of this device\'s clipboard goes while locked');
      expect(r.order, ['mouse:down:right'], reason: 'the press came before the lock; its release still goes');
    });

    test('SF-261212-06 locked: a right press goes nowhere, so no clip_hold either', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1, clipMenu: true);
      r.port.setLocked(true);
      r.port.mouse(1, 1, 'down', 'right', 1, 1, 1);
      await r.settle();
      expect(r.sent, isEmpty);
    });

    test('SF-261212-06 #5 a right press queued behind a paste holds too, after the paste', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1, clipMenu: true);
      await r.key(1, 9, cmd, down: true);
      await r.key(1, 9, cmd, down: false);
      await r.mouse(1, 'down', 'right');
      await r.settle();
      expect(r.order, ['clip_set:L']);
      await r.answer();
      // Pushed by the paste: the copy there is this text now, so the right press holds nothing.
      expect(r.order, ['clip_set:L', '9:$cmd:true', '9:$cmd:false', 'mouse:down:right']);
    });

    test('SF-261212-06 #6 a password copied here: no clip_hold, the right press goes, nothing said', () async {
      final r = Rig()..watch();
      r.host.copy('pw', secret: true);
      await r.start(1, clipMenu: true);
      await r.mouse(1, 'down', 'right');
      await r.mouse(1, 'up', 'right');
      await r.settle();
      expect(r.order, ['mouse:down:right', 'mouse:up:right']);
      expect(r.host.reads, 0, reason: 'a password is never read');
      expect(r.statuses, isEmpty);
    });

    test('SF-261212-06 #6 an image, or text of 60000 bytes or more, here: no clip_hold, nothing said', () async {
      final r = Rig()..watch();
      r.host.copyImage();
      await r.start(1, clipMenu: true);
      await r.mouse(1, 'down', 'right');
      await r.settle();
      r.host.copy('x' * WorkerSessionPort.clipHoldLimitForTest);
      await r.mouse(1, 'down', 'right');
      await r.settle();
      expect(r.order, ['mouse:down:right', 'mouse:down:right']);
      expect(r.statuses, isEmpty);
      r.host.copy('x' * (WorkerSessionPort.clipHoldLimitForTest - 1));
      await r.mouse(1, 'down', 'right');
      await r.settle();
      expect(r.sentCmd('clip_hold'), hasLength(1));
    });

    test('SF-261212-06 #7 copied there later than here (PasteKey): no clip_hold, the right press goes', () async {
      final r = Rig()..watch();
      r.host.copy('L');
      await r.start(1, clipMenu: true);
      r.now += 1000;
      await r.clip(5, text: 'A');
      await r.mouse(1, 'down', 'right');
      await r.settle();
      expect(r.order, ['mouse:down:right']);
      expect(r.statuses, isEmpty);
    });

    test('SF-261212-06 #8 an older host without clip_menu: the right press goes as it is, the clipboard here not read', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1, clipMenu: false);
      await r.mouse(1, 'down', 'right');
      await r.mouse(1, 'up', 'right');
      await r.settle();
      expect(r.order, ['mouse:down:right', 'mouse:up:right']);
      expect(r.host.reads, 0);
    });

    test('SF-261212-06 #9 a hold is not a push: ⌘V after it sends clip_set as before', () async {
      final r = Rig();
      r.host.copy('L');
      await r.start(1, clipMenu: true);
      await r.mouse(1, 'down', 'right');
      await r.mouse(1, 'up', 'right');
      await r.settle();
      await r.mouse(1, 'down', 'right');
      await r.settle();
      expect(r.sentCmd('clip_hold'), hasLength(2), reason: 'each right press holds again');
      await r.key(1, 9, cmd, down: true);
      expect(r.keys.last, 'clip_set:L');
      await r.answer();
      expect(r.keys.last, '9:$cmd:true');
    });

    test('SF-261212-06 another screen of the machine (not first version): no clip_hold, the right press goes at once', () async {
      final r = Rig();
      final screen = FakeLink();
      r.host.copy('L');
      await r.start(1, use: false);
      r.port.seedSessionForTest(2, screen, reading: false);
      await r.active(2, carrier: 1, clipMenu: true);
      r.host.gate = Completer<void>(); // a held decision would hold the press back
      await r.mouse(2, 'down', 'right');
      await r.port.invoke('key', {'sid': 2, 'keyCode': 0, 'modifiers': 0, 'down': true});
      await r.mouse(2, 'up', 'right');
      expect(screen.sent.map((l) => jsonDecode(l)['cmd']), ['mouse', 'key', 'mouse'], reason: 'not held back, not queued');
      expect(r.sent, isEmpty, reason: 'no clip_hold on the main screen\'s link');
      expect(r.host.reads, 0);
      r.host.gate!.complete();
      await r.settle();
      expect(r.sent, isEmpty);
    });
  });

}
