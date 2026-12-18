import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/log_view.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/link_api.dart' show LinkError;
import 'package:rapp/ui/lifecycle.dart' show disconnectWord;
import 'package:rapp/view/show_copy.dart' show PreviewKind;

import 'fakes.dart';

void main() {
  group('codec', () {
    test('encodeLine writes one JSON object terminated by newline', () {
      final line = encodeLine({'cmd': 'hosts', 'req': 1});
      expect(line, '{"cmd":"hosts","req":1}\n');
    });

    test('decodeLine parses objects and rejects garbage', () {
      expect(decodeLine('{"event":"hosts","hosts":[]}'),
          {'event': 'hosts', 'hosts': []});
      expect(decodeLine('  {"a":1}\r'), {'a': 1});
      expect(decodeLine('not json'), isNull);
      expect(decodeLine('[1,2]'), isNull);
      expect(decodeLine(''), isNull);
    });
  });

  group('HubClient', () {
    late FakeTransport t;
    late HubClient hub;

    setUp(() {
      t = FakeTransport();
      hub = HubClient(t);
    });

    test('id_taken calls onIdTaken with the id', () async {
      final got = <String>[];
      hub.onIdTaken = got.add;
      t.emit({'event': 'id_taken', 'id': '123456789'});
      await Future<void>.delayed(Duration.zero);
      expect(got, ['123456789']);
    });

    test('setName sends set_name and waits for name_set', () async {
      final f = hub.setName('客厅 iPad');
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'set_name', 'name': '客厅 iPad', 'req': anything});
      t.emit({'event': 'name_set', 'req': cmd['req']});
      await f;
    });

    test('setName throws the hub refusal', () async {
      final f = hub.setName(' ');
      t.emit({'event': 'error', 'error': 'bad name', 'req': t.sent.last['req']});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'bad name')));
    });

    group('app lock', () {
      test('lockStatus sends lock_status and reads the lock event', () async {
        final f = hub.lockStatus();
        expect(t.sent.last, {'cmd': 'lock_status', 'req': anything});
        t.emit({
          'event': 'lock', 'state': 'waiting', 'owner': 'public', 'fails': 6, 'wait_secs': 60,
          'lock_after_secs': 60, 'idle_after_secs': 180, 'quick': false, 'public': true, 'req': t.sent.last['req'],
        });
        final s = await f;
        expect((s.state, s.owner, s.fails, s.waitSecs, s.lockAfterSecs, s.quick, s.public), ('waiting', 'public', 6, 60, 60, false, true));
        expect(s.idleAfterSecs, 180);
      });

      test('lockSetup sends owner and pin, none for skipped, and throws the rule refusal', () async {
        var f = hub.lockSetup('mine', 'hunter22');
        expect(t.sent.last, {'cmd': 'lock_setup', 'owner': 'mine', 'pin': 'hunter22', 'req': anything});
        t.emit({'event': 'lock', 'state': 'locked', 'owner': 'mine', 'warn': '这么短的密码容易被试出来', 'req': t.sent.last['req']});
        final st = await f;
        expect((st.state, st.warn), ('locked', '这么短的密码容易被试出来'));
        f = hub.lockSetup('skipped', null);
        expect(t.sent.last, {'cmd': 'lock_setup', 'owner': 'skipped', 'req': anything});
        t.emit({'event': 'lock', 'state': 'skipped', 'owner': 'skipped', 'req': t.sent.last['req']});
        expect((await f).state, 'skipped');
        final g = hub.lockSetup('mine', 'abc');
        t.emit({'event': 'error', 'error': 'too short', 'req': t.sent.last['req']});
        await expectLater(g, throwsA(isA<HubException>().having((e) => e.message, 'message', 'too short')));
      });

      test('lockCheck reads every result', () async {
        for (final (ev, check) in <(Map<String, dynamic>, void Function(LockChecked))>[
          ({'result': 'open', 'wiped': false}, (c) => expect(c.open, true)),
          ({'result': 'wrong', 'left': 4, 'wiped': false}, (c) => expect((c.result, c.left), ('wrong', 4))),
          ({'result': 'waiting', 'wait_secs': 30, 'wiped': false}, (c) => expect((c.result, c.waitSecs), ('waiting', 30))),
          ({'result': 'wipe', 'wiped': false}, (c) => expect((c.result, c.wiped), ('wipe', false))),
          ({'result': 'wipe', 'wiped': true, 'failed': ['a']}, (c) {
            expect(c.wiped, true);
            expect(c.failed, ['a']);
          }),
          ({'result': 'broken', 'wiped': false}, (c) => expect(c.result, 'broken')),
          ({'result': 'not_allowed', 'wiped': false}, (c) => expect(c.result, 'not_allowed')),
        ]) {
          final f = hub.lockCheck('hunter22');
          expect(t.sent.last, {'cmd': 'lock_check', 'pin': 'hunter22', 'req': anything});
          t.emit({'event': 'lock_checked', ...ev, 'req': t.sent.last['req']});
          check(await f);
        }
        final f = hub.lockQuickPassed();
        expect(t.sent.last, {'cmd': 'lock_quick_passed', 'req': anything});
        t.emit({'event': 'lock_checked', 'result': 'open', 'wiped': false, 'req': t.sent.last['req']});
        expect((await f).open, true);
      });

      test('change, off, owner and quick send their fields and answer ok', () async {
        final cases = <(Future<LockDone> Function(), Map<String, dynamic>)>[
          (() => hub.lockChange('a1b2c3', 'd4e5f6'), {'cmd': 'lock_change', 'old': 'a1b2c3', 'new': 'd4e5f6'}),
          (() => hub.lockOff('a1b2c3'), {'cmd': 'lock_off', 'pin': 'a1b2c3'}),
          (() => hub.lockOwner('public', 'a1b2c3'), {'cmd': 'lock_owner', 'owner': 'public', 'pin': 'a1b2c3'}),
          (() => hub.lockQuick(true, 'a1b2c3'), {'cmd': 'lock_quick', 'on': true, 'pin': 'a1b2c3'}),
        ];
        for (final (call, sent) in cases) {
          for (final ok in [true, false]) {
            final f = call();
            expect(t.sent.last, {...sent, 'req': anything});
            t.emit({
              'event': 'lock_done', 'ok': ok, 'warn': ok ? '这么短的密码容易被试出来' : null, 'req': t.sent.last['req'],
              'status': {'state': 'locked', 'owner': 'public', 'fails': 1, 'public': true, 'quick': ok},
            });
            final done = await f;
            expect(done.ok, ok);
            expect(done.warn, ok ? '这么短的密码容易被试出来' : null);
            expect((done.status.state, done.status.owner, done.status.fails, done.status.public, done.status.quick), ('locked', 'public', 1, true, ok));
          }
        }
      });

      test('wipe sends wipe and answers what was left; a PC refusal is thrown', () async {
        var f = hub.wipe();
        expect(t.sent.last, {'cmd': 'wipe', 'req': anything});
        t.emit({'event': 'wiped', 'failed': ['x'], 'req': t.sent.last['req']});
        expect(await f, ['x']);
        f = hub.wipe();
        t.emit({'event': 'error', 'error': 'wipe goes through rapp wipe', 'req': t.sent.last['req']});
        await expectLater(f, throwsA(isA<HubException>()));
      });
    });

    group('leases', () {
      test('the lease answer is the reply; the ports table follows on its own', () async {
        final f = HubLeases(hub).lease('111', 53428, 'http', term: 'term:pty:k1');
        final cmd = t.sent.last;
        expect(cmd, {'cmd': 'lease', 'id': '111', 'port': 53428, 'proto': 'http', 'term': 'term:pty:k1', 'req': anything});
        t.emit({'event': 'lease', 'id': '111', 'port': 53428, 'local': 28005, 'temp': true, 'req': cmd['req']});
        expect(await f, (local: 28005, temp: true));
        t.emit({'event': 'ports', 'maps': []});
      });

      test('no term is sent when none is known; a refusal is thrown', () async {
        final f = HubLeases(hub).lease('111', 3000, 'https');
        expect(t.sent.last, {'cmd': 'lease', 'id': '111', 'port': 3000, 'proto': 'https', 'req': anything});
        t.emit({'event': 'error', 'error': 'not supported', 'req': t.sent.last['req']});
        await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'not supported')));
      });

      test('a lease nobody answers ends after 14 s, past the hub\'s own 12 s, with no answer', () {
        fakeAsync((fa) {
          Object? why;
          HubLeases(hub).lease('111', 3000, 'http').then<void>((_) {}, onError: (Object e) => why = e);
          fa.elapse(const Duration(seconds: 13));
          expect(why, isNull);
          fa.elapse(const Duration(seconds: 1));
          expect(why, isA<HubException>().having((e) => e.message, 'message', 'no answer'));
          // A late answer is dropped.
          t.emit({'event': 'lease', 'id': '111', 'port': 3000, 'local': 3000, 'temp': true, 'req': t.sent.last['req']});
          fa.flushMicrotasks();
        });
      });
    });

    group('files of a session', () {
      late HubFiles files;
      setUp(() => files = HubFiles(hub));
      void answer(Map<String, dynamic> m) => t.emit({...m, 'req': t.sent.last['req']});

      test('lists them; an item without seen is one that is not on the screen', () async {
        final f = files.list('111', 'term:pty:a');
        expect(t.sent.last, {'cmd': 'res_ls', 'id': '111', 'term': 'term:pty:a', 'dirs': true, 'req': anything});
        answer({
          'event': 'res_ls',
          'id': '111',
          'term': 'term:pty:a',
          'items': [
            {'addr': 'rapp://1', 'path': '/w/a.md', 'how': 'screen', 'size': 5, 'exists': true, 'seen': ['a.md', './a.md']},
            {'addr': 'rapp://2', 'path': '/w/b.md', 'how': 'said', 'at': 1700000000000, 'size': null, 'exists': false},
            {'path': '/w/no-address.md'},
            7,
          ],
          'looked': true,
        });
        final l = (await f)!;
        expect((l.looked, l.opens), (true, false));
        expect(l.items, const [
          TermFile(addr: 'rapp://1', path: '/w/a.md', size: 5, seen: ['a.md', './a.md'], how: 'screen'),
          TermFile(addr: 'rapp://2', path: '/w/b.md', how: 'said', at: 1700000000000),
        ]);
      });

      test('the screen was not looked at; a device that does not say is an older one', () async {
        var f = files.list('111', 't');
        answer({'event': 'res_ls', 'id': '111', 'term': 't', 'items': [], 'looked': false, 'opens': true});
        final l = (await f)!;
        expect((l.looked, l.opens), (false, true));
        f = files.list('111', 't');
        answer({'event': 'res_ls', 'id': '111', 'term': 't', 'items': []});
        expect(await f, isNull);
      });

      test('an older device has no list, an error is thrown', () async {
        var f = files.list('111', 't');
        answer({'event': 'res_ls', 'id': '111', 'term': 't', 'unsupported': true});
        expect(await f, isNull);
        f = files.list('111', 't');
        answer({'event': 'error', 'error': 'offline'});
        await expectLater(f, throwsA(isA<HubException>()));
        expect(hub.lastError, isNull);
      });

      test('gets one, and says why not', () async {
        var g = files.get('111', 'rapp://1');
        expect(t.sent.last, {'cmd': 'res_get', 'id': '111', 'addr': 'rapp://1', 'req': anything});
        answer({'event': 'res_get', 'id': '111', 'path': '/c/a.md', 'stale': true, 'why': 'offline', 'at': 7});
        final got = await g.done;
        expect((got.path, got.stale, got.why, got.at), ('/c/a.md', true, 'offline', 7));
        g = files.get('111', 'rapp://1');
        answer({'event': 'error', 'error': 'gone'});
        await expectLater(g.done, throwsA(isA<FileError>().having((e) => e.why, 'why', 'gone')));
      });

      test('a big one is told with its size', () async {
        final g = files.get('111', 'rapp://1', askOver: 5, refs: true);
        expect(t.sent.last, {'cmd': 'res_get', 'id': '111', 'addr': 'rapp://1', 'ask_over': 5, 'refs': true, 'req': anything});
        answer({'event': 'res_get', 'id': '111', 'big': true, 'size': 6});
        await expectLater(g.done, throwsA(isA<FileTooBig>().having((e) => e.size, 'size', 6)));
      });

      test('has one opened on its device, and says why not', () async {
        var f = files.openThere('111', 'rapp://1');
        expect(t.sent.last, {'cmd': 'res_open', 'id': '111', 'addr': 'rapp://1', 'req': anything});
        answer({'event': 'res_open', 'id': '111', 'app': 'com.x', 'name': 'X'});
        expect(await f, (app: 'com.x', name: 'X'));
        f = files.openThere('111', 'rapp://1');
        answer({'event': 'error', 'error': 'no app'});
        await expectLater(f, throwsA(isA<FileError>().having((e) => e.why, 'why', 'no app')));
      });

      test('has a link made on its device, and says why not', () async {
        const s = <String, Object>{'base': 'https://s', 'key': 'k', 'days': 0};
        var f = files.link('111', path: '/a', settings: s);
        expect(t.sent.last, {'cmd': 'res_link', 'id': '111', 'path': '/a', 'base': 'https://s', 'key': 'k', 'days': 0, 'req': anything});
        answer({'event': 'res_link', 'id': '111', 'url': 'https://s/x', 'expires_at': null, 'updated': false});
        final l = await f;
        expect((l.url, l.expiresAt, l.updated), ('https://s/x', null, false));
        f = files.link('111', path: '/a', settings: s);
        answer({'event': 'error', 'error': 'unknown op'});
        await expectLater(f, throwsA(isA<FileError>().having((e) => e.why, 'why', 'unknown op')));
        f = files.link('111', path: '/a', settings: s);
        answer({'event': 'error', 'error': 'too big', 'name': 'a.mp4'});
        await expectLater(
            f, throwsA(isA<LinkError>().having((e) => e.why, 'why', 'too big').having((e) => e.name, 'name', 'a.mp4')));
      });

      test('says what is in a folder, and why not', () async {
        var f = files.listDir('111', 'rapp://111/t/w/docs');
        expect(t.sent.last, {'cmd': 'res_dir', 'id': '111', 'addr': 'rapp://111/t/w/docs', 'req': anything});
        answer({
          'event': 'res_dir',
          'id': '111',
          'path': '/w/docs',
          'items': [
            {'name': 'sub', 'path': '/w/docs/sub', 'addr': 'rapp://111/t/w/docs/sub', 'dir': true, 'enter': true},
          ],
          'more': 4,
        });
        final l = await f;
        expect((l.path, l.more), ('/w/docs', 4));
        expect([for (final e in l.entries) (e.name, e.dir, e.enter)], [('sub', true, true)]);
        f = files.listDir('111', 'rapp://1');
        answer({'event': 'error', 'error': 'unknown op'});
        await expectLater(f, throwsA(isA<FileError>().having((e) => e.why, 'why', 'unknown op')));
      });

      test('stop names the address', () async {
        final g = files.get('111', 'rapp://1');
        final req = t.sent.last['req'];
        g.stop();
        expect(t.sent.last, {'cmd': 'res_stop', 'addr': 'rapp://1'});
        t.emit({'event': 'res_stop'});
        t.emit({'event': 'error', 'error': 'broken off', 'req': req});
        await expectLater(g.done, throwsA(isA<FileError>()));
      });

      Matcher failsWith(String why) => throwsA(isA<FileError>().having((e) => e.why, 'why', why));

      test('a get is told how far it is by its address, and no listener is', () async {
        final far = <(int, int)>[];
        var heard = 0;
        final g = files.get('111', 'rapp://1', onProgress: (got, size) => far.add((got, size)));
        final req = t.sent.last['req'];
        files.get('111', 'rapp://2');
        await pumpEventQueue();
        hub.addListener(() => heard++);
        t.emit({'event': 'res_get_progress', 'addr': 'rapp://1', 'got': 5, 'size': 10});
        t.emit({'event': 'res_get_progress', 'addr': 'rapp://2', 'got': 6, 'size': 10});
        t.emit({'event': 'res_get_progress', 'addr': 'rapp://3', 'got': 7, 'size': 10});
        await pumpEventQueue();
        expect(far, [(5, 10)]);
        expect(heard, 0, reason: 'nothing the app shows of the hub changed');
        t.emit({'event': 'res_get', 'id': '111', 'path': '/c/a.png', 'req': req});
        expect((await g.done).path, '/c/a.png');
        t.emit({'event': 'res_get_progress', 'addr': 'rapp://1', 'got': 8, 'size': 10});
        await pumpEventQueue();
        expect(far, [(5, 10)], reason: 'it is over');
      });

      test('gets a preview, telling how far it is made and how far it came', () async {
        final making = <(int, int)>[], far = <(int, int)>[];
        final p = files.preview('111', 'rapp://1/a.mov',
            onMaking: (pct, ahead) => making.add((pct, ahead)), onProgress: (got, size) => far.add((got, size)));
        expect(t.sent.last, {'cmd': 'res_preview', 'id': '111', 'addr': 'rapp://1/a.mov', 'req': anything});
        final req = t.sent.last['req'];
        t.emit({'event': 'res_preview_progress', 'addr': 'rapp://1/a.mov', 'pct': 0, 'ahead': 1});
        t.emit({'event': 'res_preview_progress', 'addr': 'rapp://1/a.mov', 'pct': 40, 'ahead': 0});
        t.emit({'event': 'res_preview_progress', 'addr': 'rapp://2/b.mov', 'pct': 50, 'ahead': 0});
        t.emit({'event': 'res_get_progress', 'addr': 'rapp://1/a.mov', 'got': 5, 'size': 10});
        t.emit({
          'event': 'res_preview',
          'id': '111',
          'path': '/p/a.mp4',
          'bytes': 10,
          'fresh': true,
          'kind': 'video',
          'orig': 900,
          'w': 1280,
          'h': 720,
          'req': req,
        });
        final got = (await p.done)!;
        expect(making, [(0, 1), (40, 0)]);
        expect(far, [(5, 10)]);
        expect((got.path, got.kind, got.bytes, got.orig, got.width, got.height, got.stale), ('/p/a.mp4', PreviewKind.video, 10, 900, 1280, 720, false));
      });

      test('a stale preview, one of unknown sides, and the original', () async {
        var p = files.preview('111', 'rapp://1/a.png');
        answer({'event': 'res_preview', 'id': '111', 'path': '/p/a.jpg', 'bytes': 4, 'kind': 'image', 'stale': true, 'why': 'offline', 'at': 7});
        var got = (await p.done)!;
        expect((got.kind, got.bytes, got.orig, got.width, got.height, got.stale, got.why, got.at), (PreviewKind.image, 4, null, null, null, true, 'offline', 7));
        p = files.preview('111', 'rapp://1/a.png');
        answer({'event': 'res_preview', 'id': '111', 'path': '/p/a.jpg', 'bytes': 4, 'kind': 'image', 'w': 0, 'h': 0});
        got = (await p.done)!;
        expect((got.width, got.height), (null, null));
        p = files.preview('111', 'rapp://1/a.png');
        answer({'event': 'res_preview', 'id': '111', 'original': true});
        expect(await p.done, isNull);
      });

      test('a preview that fails says why; stop names the address', () async {
        var p = files.preview('111', 'rapp://1/a.png');
        answer({'event': 'res_preview', 'id': '111', 'path': '/p/a.gif', 'bytes': 4, 'kind': 'gif'});
        await expectLater(p.done, failsWith('bad reply'));
        p = files.preview('111', 'rapp://1/a.png');
        answer({'event': 'res_preview', 'id': '111', 'kind': 'image'});
        await expectLater(p.done, failsWith('bad reply'));
        p = files.preview('111', 'rapp://1/a.png');
        answer({'event': 'error', 'error': 'offline'});
        await expectLater(p.done, failsWith('offline'));
        p = files.preview('111', 'rapp://1/a.png');
        final req = t.sent.last['req'];
        p.stop();
        expect(t.sent.last, {'cmd': 'res_stop', 'addr': 'rapp://1/a.png'});
        t.emit({'event': 'error', 'error': 'broken off', 'req': req});
        await expectLater(p.done, failsWith('broken off'));
        expect(hub.lastError, isNull);
      });

      test('puts one into a session, telling how far it is', () async {
        final far = <(int, int)>[];
        var heard = 0;
        final p = files.put('111', 'term:pty:a', '/tmp/a.png', onProgress: (sent, size) => far.add((sent, size)));
        final q = files.put('111', 'term:pty:a', '/tmp/a.png', again: true);
        final [first, second] = t.sent.sublist(t.sent.length - 2);
        expect(first, {'cmd': 'res_put', 'id': '111', 'term': 'term:pty:a', 'file': '/tmp/a.png', 'tag': isA<String>(), 'req': anything});
        expect(second, {...first, 'again': true, 'tag': isA<String>(), 'req': anything});
        expect(second['tag'], isNot(first['tag']));
        await pumpEventQueue();
        hub.addListener(() => heard++);
        t.emit({'event': 'res_put_progress', 'tag': first['tag'], 'sent': 5, 'size': 10});
        t.emit({'event': 'res_put_progress', 'tag': second['tag'], 'sent': 7, 'size': 10});
        t.emit({'event': 'res_put_progress', 'tag': 'another', 'sent': 8, 'size': 10});
        await pumpEventQueue();
        expect(far, [(5, 10)]);
        expect(heard, 0, reason: 'nothing the app shows of the hub changed');
        t.emit({'event': 'res_put', 'id': '111', 'tag': second['tag'], 'path': '/far/b.png', 'addr': 'x', 'req': second['req']});
        t.emit({'event': 'res_put', 'id': '111', 'tag': first['tag'], 'path': '/far/a.png', 'addr': 'x', 'req': first['req']});
        expect([await p.done, await q.done], ['/far/a.png', '/far/b.png']);
      });

      test('a put that fails says why; stop names its tag', () async {
        var p = files.put('111', 't', '/a');
        answer({'event': 'error', 'error': 'no space'});
        await expectLater(p.done, failsWith('no space'));
        p = files.put('111', 't', '/a');
        final sent = t.sent.last;
        p.stop();
        expect(t.sent.last, {'cmd': 'res_stop', 'tag': sent['tag']});
        t.emit({'event': 'error', 'error': 'broken off', 'req': sent['req']});
        await expectLater(p.done, failsWith('broken off'));
        final n = t.sent.length;
        p.stop();
        expect(t.sent.length, n, reason: 'it is over');
        expect(hub.lastError, isNull);
      });

      test('the hub is gone: a put may have landed unless bytes were missing', () async {
        final none = files.put('111', 't', '/a');
        final all = files.put('111', 't', '/b');
        final allTag = t.sent.last['tag'];
        final part = files.put('111', 't', '/c');
        final partTag = t.sent.last['tag'];
        t.emit({'event': 'res_put_progress', 'tag': allTag, 'sent': 10, 'size': 10});
        t.emit({'event': 'res_put_progress', 'tag': partTag, 'sent': 9, 'size': 10});
        final ends = [
          expectLater(none.done, failsWith('no answer')),
          expectLater(all.done, failsWith('no answer')),
          expectLater(part.done, failsWith('broken off')),
        ];
        await pumpEventQueue();
        await t.die();
        await Future.wait(ends);
        await expectLater(files.put('111', 't', '/a').done, failsWith('rapp-hub is not running'));
      });
    });

    test('restart moves to a new transport and drops the old one', () async {
      final t2 = FakeTransport();
      await hub.restart(() => t2);
      expect(t.closed, isTrue);
      expect(hub.alive, isTrue);
      t.emit({'event': 'id_taken', 'id': '1'}); // the old one is not listened to
      t2.emit({'event': 'hosts', 'hosts': [], 'me': 'fp'});
      await Future<void>.delayed(Duration.zero);
      expect(hub.meFp, 'fp');
      hub.netChanged();
      expect(t2.sent.last['cmd'], 'net_changed');
    });

    test('restart under the one hub slot: the old hub ends before the new one starts', () async {
      final slot = FakeHubSlot();
      final hub = HubClient(slot.start());
      await hub.restart(slot.start);
      expect(slot.started.length, 2);
      expect(slot.started.first.closed, isTrue);
      expect(hub.alive, isTrue);
      expect(hub.lastError, isNull);
      hub.netChanged();
      expect(slot.started.last.sent.last['cmd'], 'net_changed');
      expect(slot.started.first.sent, isEmpty);
    });

    test('a restart whose start fails leaves the hub down and says why', () async {
      final slot = FakeHubSlot();
      final hub = HubClient(slot.start());
      var told = 0;
      hub.addListener(() => told++);
      final open = expectLater(hub.setName('客厅'), throwsA(isA<HubException>()), reason: 'the open request is let go');
      slot.fail = HubException('hub 的参数不对');
      await expectLater(hub.restart(slot.start), throwsA(isA<HubException>()));
      await open;
      expect(slot.started.single.closed, isTrue);
      expect(hub.alive, isFalse);
      expect(hub.lastError, isNotNull);
      expect(disconnectWord(hub.lastError), 'rapp-hub 没能重启，重新打开 app 试试', reason: 'shown in the UI\'s words');
      expect(told, greaterThan(0));
      hub.netChanged(); // goes nowhere: neither to the closed hub nor as an error
      expect(slot.started.single.sent.where((m) => m['cmd'] == 'net_changed'), isEmpty);
      await expectLater(hub.setName('x'), throwsA(isA<HubException>()));
      // A later restart that starts works.
      slot.fail = null;
      await hub.restart(slot.start);
      expect(hub.alive, isTrue);
      expect(hub.lastError, isNull);
    });

    test('open with embed sends the flag and keeps port and token', () async {
      final f = hub.open('a', 'com.x', embed: true);
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'open', 'id': 'a', 'app': 'com.x', 'embed': true, 'req': anything});
      t.emit({
        'event': 'opened', 'sid': 1, 'id': 'a', 'app': 'com.x', 'path': 'lan',
        'port': 5000, 'token': 'tk', 'req': cmd['req'],
      });
      final s = await f;
      expect([s.port, s.token], [5000, 'tk']);
    });

    test('open without embed sends no embed key', () async {
      final f = hub.open('a', 'com.x');
      expect(t.sent.last.containsKey('embed'), isFalse);
      t.emit({'event': 'opened', 'sid': 1, 'id': 'a', 'app': 'com.x', 'path': 'lan', 'req': t.sent.last['req']});
      final s = await f;
      expect([s.port, s.token], [null, null]);
    });

    test('ports event keeps kind and picks the smallest state id', () async {
      expect(hub.portMaps, isEmpty);
      expect(stateUrlFromPorts(hub.portMaps), isNull);
      t.emit({
        'event': 'ports',
        'maps': [
          {'id': '333', 'port': 8102, 'local': 28005, 'kind': 'state'},
          {'id': '222', 'port': 8102, 'local': 28003, 'kind': 'state'},
          {'id': '222', 'port': 3000, 'local': 28000},
          {'bad': 1},
        ],
      });
      await pumpEventQueue();
      expect(hub.portMaps.length, 3);
      expect(hub.portMaps.last.kind, isNull);
      expect(stateUrlFromPorts(hub.portMaps), 'http://localhost:28003');
      t.emit({'event': 'ports', 'maps': [{'id': '222', 'port': 3000, 'local': 28000}]});
      await pumpEventQueue();
      expect(stateUrlFromPorts(hub.portMaps), isNull);
    });

    test('close carries reason user', () {
      hub.close(3, reason: 'user');
      expect(t.sent.last, {'cmd': 'close', 'sid': 3, 'reason': 'user'});
      hub.close(4);
      expect(t.sent.last, {'cmd': 'close', 'sid': 4});
    });

    test('open marks reconnect', () async {
      final f = hub.open('111', 'a', embed: true, reconnect: true);
      expect(t.sent.last['reconnect'], isTrue);
      t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'a', 'path': 'lan', 'req': t.sent.last['req']});
      await f;
      final g = hub.open('111', 'a', embed: true);
      expect(t.sent.last.containsKey('reconnect'), isFalse);
      t.emit({'event': 'opened', 'sid': 2, 'id': '111', 'app': 'a', 'path': 'lan', 'req': t.sent.last['req']});
      await g;
    });

    test('net: the level as pushed, none forgets it; askNet, watch, netSuspect and netChanged send their commands', () async {
      expect(hub.net, isNull);
      t.emit({'event': 'net', 'level': 'ok', 'rtt_ms': 160, 'loss': 0.03});
      await Future<void>.delayed(Duration.zero);
      expect(hub.net, const NetStatus(NetLevel.ok, 160, 0.03));
      t.emit({'event': 'net', 'level': 'down', 'loss': 1});
      await Future<void>.delayed(Duration.zero);
      expect(hub.net, const NetStatus(NetLevel.down, null, 1.0));
      t.emit({'event': 'net', 'level': 'none'});
      await Future<void>.delayed(Duration.zero);
      expect(hub.net, isNull);
      t.emit({'event': 'net', 'level': 'bogus'});
      await Future<void>.delayed(Duration.zero);
      expect(hub.net, isNull);
      hub.askNet();
      expect(t.sent.last, {'cmd': 'net'});
      hub.watch('111', true);
      expect(t.sent.last, {'cmd': 'watch', 'id': '111', 'on': true});
      hub.watch('111', false);
      expect(t.sent.last, {'cmd': 'watch', 'id': '111', 'on': false});
      hub.netSuspect();
      expect(t.sent.last, {'cmd': 'net_suspect'});
      hub.netChanged();
      expect(t.sent.last, {'cmd': 'net_changed'});
    });

    test('logs sends the query without id and parses the page', () async {
      final f = hub.logs(query: const LogQuery(limit: 200, problems: true));
      expect(t.sent.last, {'cmd': 'logs', 'limit': 200, 'problems': true, 'req': t.sent.last['req']});
      t.emit({
        'event': 'logs',
        'req': t.sent.last['req'],
        'events': [
          {'src': 'hub', 'at': 'a1', 'kind': 'refused', 'raw': '{"ev":"rejected","reason":"wrong password"}'},
        ],
        'more': false,
        'gap': true,
        'older': 'a1',
        'newer': 'a1',
        'counts': {'unreachable': 2, 'refused': 1, 'fault': 0},
        'latest': {
          'refused': {'src': 'hub', 'at': 'a1', 'kind': 'refused', 'raw': '{"ev":"rejected","reason":"wrong password"}'},
        },
        'launchd': ['line one'],
      });
      final p = await f;
      expect(p.events.single.kind, LogKind.refused);
      expect(p.counts![LogKind.unreachable], 2);
      expect(p.latest![LogKind.refused]!.fields['reason'], 'wrong password');
      expect(p.launchd, ['line one']);
      expect(p.gap, isTrue);
      expect(p.more, isFalse);
    });

    test('logs carries the host id', () async {
      final f = hub.logs(id: '111', query: const LogQuery(tailLaunchd: true, src: {'hub'}));
      expect(t.sent.last['id'], '111');
      expect(t.sent.last['tail_launchd'], true);
      expect(t.sent.last['src'], ['hub']);
      t.emit({'event': 'logs', 'req': t.sent.last['req'], 'events': [], 'more': false});
      expect((await f).events, isEmpty);
    });

    test('hosts carry fp and the app\'s own me', () async {
      t.emit({
        'event': 'hosts',
        'hosts': [{'id': '1', 'name': 'm', 'fp': 'ab'}],
        'me': 'cd',
        'name': 'iPad',
      });
      await pumpEventQueue();
      expect(hub.hosts.first.fp, 'ab');
      expect(hub.meFp, 'cd');
      expect(hub.meName, 'iPad');
    });

    test('stateService sends set_service and returns the reply', () async {
      final f = hub.stateService(to: '111', on: true);
      expect(t.sent.last, {'cmd': 'set_service', 'id': '111', 'name': 'state', 'on': true, 'req': anything});
      t.emit({'event': 'service', 'id': '111', 'req': t.sent.last['req'], 'reply': {'ok': true, 'on': true, 'port': 8102}});
      expect(await f, {'ok': true, 'on': true, 'port': 8102});
      final g = hub.stateService(to: '111');
      expect(t.sent.last.containsKey('on'), isFalse);
      t.emit({'event': 'service', 'id': '111', 'req': t.sent.last['req'], 'reply': {'ok': true}});
      await g;
      expect(() => hub.stateService(), throwsArgumentError);
    });

    test('no_lock_request_and_refusal', () async {
      final f = hub.noLock('111', on: true);
      expect(t.sent.last['cmd'], 'no_lock');
      expect(t.sent.last['on'], true);
      t.emit({'event': 'no_lock', 'id': '111', 'req': t.sent.last['req'], 'reply': {'ok': false, 'error': 'not supported'}});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', contains('not supported'))));
      final g = hub.noLock('111');
      expect(t.sent.last.containsKey('on'), isFalse);
      t.emit({'event': 'no_lock', 'id': '111', 'req': t.sent.last['req'], 'reply': {'ok': true, 'no_lock': true, 'no_lock_held': true}});
      expect((await g)['no_lock_held'], true);
    });

    test('an old device\'s unknown op reaches the caller', () async {
      final f = hub.stateService(to: '111', on: true);
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'unknown op'});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', contains('unknown op'))));
    });

    test('stateHost is the smallest state share id', () async {
      expect(await hub.stateHost(), isNull);
      t.emit({
        'event': 'ports',
        'maps': [
          {'id': '333', 'port': 8102, 'local': 28005, 'kind': 'state'},
          {'id': '222', 'port': 8102, 'local': 28003, 'kind': 'state'},
        ],
      });
      await pumpEventQueue();
      expect(await hub.stateHost(), '222');
    });

    test('installed: the apps installed on a device, with the system\'s use; bad rows skipped', () async {
      final f = hub.installed('111');
      expect(t.sent.last, containsPair('cmd', 'installed'));
      expect(t.sent.last, containsPair('id', '111'));
      t.emit({
        'event': 'installed', 'id': '111', 'req': t.sent.last['req'],
        'apps': [
          {'app': 'com.apple.Numbers', 'name': 'Numbers', 'uses': 3, 'last': 100},
          {'app': 'com.x.Plain', 'name': 'Plain'},
          {'app': '', 'name': 'Empty'},
          {'name': 'No id'},
          'junk',
        ],
      });
      final apps = await f;
      expect([for (final a in apps) (a.app, a.name, a.uses, a.last)],
          [('com.apple.Numbers', 'Numbers', 3, 100), ('com.x.Plain', 'Plain', 0, 0)]);
    });

    test('logs on an old peer throws unknown op', () async {
      final f = hub.logs(id: '111', query: const LogQuery());
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'unknown op'});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', contains('unknown op'))));
    });

    test('apps carry the desktop entry\'s screens; bad screens are skipped', () async {
      final f = hub.apps('111');
      t.emit({
        'event': 'apps', 'id': '111', 'path': 'lan', 'req': t.sent.last['req'],
        'apps': [
          {
            'app': 'desktop:', 'name': '桌面',
            'displays': [
              {'id': '1', 'name': 'Built-in', 'main': true, 'width': 1512, 'height': 982},
              {'id': '69733382', 'name': 'LG', 'main': false, 'width': 2560, 'height': 1440},
              {'id': 7, 'width': 1, 'height': 1},
              'junk',
            ],
          },
          {'app': 'com.apple.Safari', 'name': 'Safari'},
        ],
      });
      final apps = (await f).apps;
      final d = apps.first.displays;
      expect(d.map((x) => (x.id, x.name, x.main, x.width, x.height)),
          [('1', 'Built-in', true, 1512, 982), ('69733382', 'LG', false, 2560, 1440)]);
      expect(apps.last.displays, isEmpty);
    });

    test('hostsKnown: false until a hosts list came, then true even for an empty one', () async {
      expect(hub.hostsKnown, isFalse);
      expect(hub.hosts, isEmpty);
      t.emit({'event': 'hosts', 'hosts': []});
      await Future<void>.delayed(Duration.zero);
      expect(hub.hostsKnown, isTrue);
    });

    test('the hosts event carries the hub version; an empty one is none', () async {
      t.emit({'event': 'hosts', 'hosts': [], 'version': '0.14.8'});
      await Future<void>.delayed(Duration.zero);
      expect(hub.version, '0.14.8');
      t.emit({'event': 'hosts', 'hosts': [], 'version': ''});
      await Future<void>.delayed(Duration.zero);
      expect(hub.version, isNull);
    });

    test('an apps reply fills AppList.version; an old host leaves it null', () async {
      var f = hub.apps('111');
      t.emit({'event': 'apps', 'id': '111', 'path': 'lan', 'apps': [], 'version': '0.14.8', 'req': t.sent.last['req']});
      expect((await f).version, '0.14.8');
      f = hub.apps('111');
      t.emit({'event': 'apps', 'id': '111', 'path': 'lan', 'apps': [], 'req': t.sent.last['req']});
      expect((await f).version, isNull);
      f = hub.apps('111');
      t.emit({'event': 'apps', 'id': '111', 'path': 'lan', 'apps': [], 'version': '', 'req': t.sent.last['req']});
      expect((await f).version, isNull);
    });

    test('the hosts event carries each host os; a missing or bad one is none', () async {
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'm1', 'name': 'A', 'os': 'macos'},
          {'id': 'm2', 'name': 'B'},
          {'id': 'm3', 'name': 'C', 'os': 7},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      expect(hub.hosts.map((h) => h.os), ['macos', null, null]);
      final f = hub.addHost('m1', '');
      t.emit({'event': 'host_added', 'req': t.sent.last['req'], 'id': 'm1', 'name': 'A'});
      await f;
      expect(hub.hosts.firstWhere((h) => h.id == 'm1').os, 'macos');
    });

    test('an apps reply fills AppList.os; an old host leaves it null', () async {
      var f = hub.apps('111');
      t.emit({'event': 'apps', 'id': '111', 'path': 'lan', 'apps': [], 'os': 'windows', 'req': t.sent.last['req']});
      expect((await f).os, 'windows');
      f = hub.apps('111');
      t.emit({'event': 'apps', 'id': '111', 'path': 'lan', 'apps': [], 'req': t.sent.last['req']});
      expect((await f).os, isNull);
    });

    test('presence is queued and drained', () async {
      final f = hub.apps('111');
      final req = t.sent.last['req'];
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      t.emit({'event': 'presence', 'id': '222', 'online': false});
      await Future<void>.delayed(Duration.zero);
      expect(hub.takePresence(), [(id: '111', online: true, error: null), (id: '222', online: false, error: null)]);
      expect(hub.takePresence(), isEmpty);
      t.emit({'event': 'apps', 'id': '111', 'path': 'lan', 'apps': [], 'req': req});
      expect((await f).id, '111');
    });

    test('presence keeps only the latest entry per id, so it cannot grow without a reader', () async {
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      t.emit({'event': 'presence', 'id': '222', 'online': false});
      for (var i = 0; i < 50; i++) {
        t.emit({'event': 'presence', 'id': '111', 'online': i.isEven});
      }
      await Future<void>.delayed(Duration.zero);
      expect(hub.takePresence(), [(id: '222', online: false, error: null), (id: '111', online: false, error: null)]);
    });

    test('presence carries the error when offline', () async {
      t.emit({'event': 'presence', 'id': '111', 'online': false, 'error': 'relay unreachable: timed out'});
      t.emit({'event': 'presence', 'id': '222', 'online': true});
      await Future<void>.delayed(Duration.zero);
      expect(hub.takePresence(), [
        (id: '111', online: false, error: 'relay unreachable: timed out'),
        (id: '222', online: true, error: null),
      ]);
    });

    test('hosts carry route', () async {
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '1', 'name': 'a', 'route': 'relay'},
          {'id': '2', 'name': 'b'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      expect(hub.hosts[0].forcedRelay, isTrue);
      expect(hub.hosts[0].route, 'relay');
      expect(hub.hosts[1].forcedRelay, isFalse);
      expect(hub.hosts[1].route, isNull);
    });

    test('path events update hostPaths and queue the latest per host', () async {
      t.emit({'event': 'path', 'id': '1', 'path': 'relay'});
      t.emit({'event': 'path', 'id': '2', 'path': 'direct'});
      t.emit({'event': 'path', 'id': '1', 'path': 'lan'});
      await Future<void>.delayed(Duration.zero);
      expect(hub.hostPaths, {'1': 'lan', '2': 'direct'});
      expect(hub.takePaths(), [(id: '2', path: 'direct'), (id: '1', path: 'lan')]);
      expect(hub.takePaths(), isEmpty);
      expect(hub.hostPaths['1'], 'lan');
    });

    test('a hosts list drops the paths of removed hosts; set_home and hub exit forget them all', () async {
      t.emit({'event': 'path', 'id': '1', 'path': 'relay'});
      t.emit({'event': 'path', 'id': '2', 'path': 'lan'});
      t.emit({'event': 'hosts', 'hosts': [{'id': '2', 'name': 'b'}]});
      await Future<void>.delayed(Duration.zero);
      expect(hub.hostPaths, {'2': 'lan'});
      final f = hub.setHome('/x');
      t.emit({'event': 'home_set', 'req': t.sent.last['req']});
      await f;
      expect(hub.hostPaths, isEmpty);
      t.emit({'event': 'path', 'id': '2', 'path': 'lan'});
      await Future<void>.delayed(Duration.zero);
      await t.die();
      await Future<void>.delayed(Duration.zero);
      expect(hub.hostPaths, isEmpty);
    });

    test('setRoute sends set_route and waits for hosts', () async {
      var done = false;
      final f = hub.setRoute('1', 'relay').then((_) => done = true);
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'set_route', 'id': '1', 'route': 'relay', 'req': anything});
      await Future<void>.delayed(Duration.zero);
      expect(done, isFalse);
      t.emit({
        'event': 'hosts',
        'req': cmd['req'],
        'hosts': [
          {'id': '1', 'name': 'a', 'route': 'relay'},
        ],
      });
      await f;
      expect(hub.hosts.single.forcedRelay, isTrue);
    });

    test('setRoute fails on an error reply', () async {
      final f = hub.setRoute('9', 'auto');
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'unknown host'});
      await expectLater(f, throwsA(isA<HubException>()));
    });

    test('routeFailed sends route_failed and waits for nothing', () {
      hub.routeFailed('1');
      expect(t.sent.last, {'cmd': 'route_failed', 'id': '1'});
    });

    test('note sends what and windows', () {
      hub.note(1, 'detach', 2);
      expect(t.sent.last, {'cmd': 'note', 'sid': 1, 'what': 'detach', 'windows': 2});
    });

    test('focus sends the sid', () {
      hub.focus(3);
      expect(t.sent.last, {'cmd': 'focus', 'sid': 3});
    });

    test('hosts request carries req and resolves with the hosts event', () async {
      final f = hub.refreshHosts();
      expect(t.sent.single['cmd'], 'hosts');
      final req = t.sent.single['req'];
      expect(req, isNotNull);
      expect(t.rawSent.single.endsWith('\n'), isTrue);
      t.emit({
        'event': 'hosts',
        'req': req,
        'hosts': [
          {'id': '123456789', 'name': 'mac-a'},
          {'id': '987654321', 'name': 'mac-b'},
        ],
      });
      final hosts = await f;
      expect(hosts.map((h) => h.id), ['123456789', '987654321']);
      expect(hub.hosts.map((h) => h.name), ['mac-a', 'mac-b']);
    });

    test('add_host sends id+password and adds the host on host_added', () async {
      final f = hub.addHost('123456789', 'pw12');
      final cmd = t.sent.single;
      expect(cmd['cmd'], 'add_host');
      expect(cmd['id'], '123456789');
      expect(cmd['password'], 'pw12');
      t.emit({'event': 'host_added', 'req': cmd['req'], 'id': '123456789', 'name': 'mac-a'});
      final h = await f;
      expect(h.name, 'mac-a');
      expect(hub.hosts.single.id, '123456789');
    });

    test('host_added for a saved host keeps its route and LAN addresses', () async {
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '123456789', 'name': 'old', 'lan': ['192.168.1.5:22028'], 'route': 'relay'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final f = hub.addHost('123456789', '');
      t.emit({'event': 'host_added', 'req': t.sent.last['req'], 'id': '123456789', 'name': 'mac-a'});
      await f;
      final h = hub.hosts.single;
      expect((h.name, h.forcedRelay), ('mac-a', true));
      expect(h.lan, ['192.168.1.5:22028']);
    });

    test('error event with req fails the matching request', () async {
      final f = hub.addHost('123456789', 'bad');
      final req = t.sent.single['req'];
      t.emit({'event': 'error', 'req': req, 'error': 'bad password'});
      await expectLater(
          f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'bad password')));
      expect(hub.hosts, isEmpty);
    });

    test('error event without req is surfaced as lastError', () async {
      t.emit({'event': 'error', 'error': 'offline'});
      await pumpEventQueue();
      expect(hub.lastError, 'offline');
    });

    test('remove_host resolves with the refreshed list', () async {
      final f = hub.removeHost('123456789');
      final cmd = t.sent.single;
      expect(cmd['cmd'], 'remove_host');
      expect(cmd['id'], '123456789');
      t.emit({'event': 'hosts', 'req': cmd['req'], 'hosts': []});
      expect(await f, isEmpty);
    });

    test('setHome sends set_home and waits for home_set', () async {
      final f = hub.setHome('/new/local');
      final cmd = t.sent.single;
      expect(cmd['cmd'], 'set_home');
      expect(cmd['dir'], '/new/local');
      t.emit({'event': 'home_set', 'req': cmd['req']});
      await f;
    });

    test('apps resolves with path and app list', () async {
      final f = hub.apps('123456789');
      final cmd = t.sent.single;
      expect(cmd, containsPair('cmd', 'apps'));
      expect(cmd, containsPair('id', '123456789'));
      t.emit({
        'event': 'apps',
        'req': cmd['req'],
        'id': '123456789',
        'path': 'lan',
        'apps': [
          {'app': 'com.apple.Safari', 'name': 'Safari'},
        ],
      });
      final r = await f;
      expect(r.path, 'lan');
      expect(r.apps.single.app, 'com.apple.Safari');
      expect(r.apps.single.name, 'Safari');
    });

    test('a reply without req still resolves the oldest pending request of that kind', () async {
      final f = hub.apps('1');
      t.emit({'event': 'apps', 'id': '1', 'path': 'lan', 'apps': []});
      expect((await f).path, 'lan');
    });

    test('open → opened adds a session, closed removes it', () async {
      var notified = 0;
      hub.addListener(() => notified++);
      final f = hub.open('123456789', 'com.apple.Safari');
      final cmd = t.sent.single;
      expect(cmd['cmd'], 'open');
      expect(cmd['id'], '123456789');
      expect(cmd['app'], 'com.apple.Safari');
      t.emit({
        'event': 'opened',
        'req': cmd['req'],
        'sid': 7,
        'id': '123456789',
        'app': 'com.apple.Safari',
        'path': 'direct',
      });
      final s = await f;
      expect(s.sid, 7);
      expect(s.path, 'direct');
      expect(hub.sessions.single.app, 'com.apple.Safari');

      hub.close(7);
      expect(t.sent.last, containsPair('cmd', 'close'));
      expect(t.sent.last['sid'], 7);

      t.emit({'event': 'closed', 'sid': 7, 'reason': 'client exited'});
      await pumpEventQueue();
      expect(hub.sessions, isEmpty);
      expect(notified, greaterThanOrEqualTo(2));
    });

    test('garbage lines are ignored', () async {
      t.emitRaw('hello from hub');
      final f = hub.refreshHosts();
      t.emit({'event': 'hosts', 'req': t.sent.single['req'], 'hosts': []});
      expect(await f, isEmpty);
    });

    test('hub exit fails pending requests, clears sessions and marks it dead', () async {
      final f = hub.open('1', 'x');
      t.emit({'event': 'opened', 'sid': 1, 'id': '1', 'app': 'x', 'path': 'lan', 'req': t.sent.single['req']});
      await f;
      final g = hub.apps('1');
      await t.die();
      await expectLater(g, throwsA(isA<HubException>()));
      expect(hub.alive, isFalse);
      expect(hub.sessions, isEmpty);
      expect(hub.lastError, isNotNull);
    });

    test('access parses has_key', () async {
      final f = hub.access();
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'access', 'req': anything});
      t.emit({'event': 'access', 'relay': 'r:1', 'has_key': true, 'name': 'iPad', 'req': cmd['req']});
      expect(await f, const HubAccess('r:1', true, 'iPad'));
      expect(hub.lastAccess, const HubAccess('r:1', true, 'iPad'));
    });

    test('access with no relay set reads null and no key', () async {
      final f = hub.access();
      t.emit({'event': 'access', 'relay': null, 'has_key': false, 'name': 'iPad', 'req': t.sent.last['req']});
      expect(await f, const HubAccess(null, false, 'iPad'));
    });

    test('setAccess sends relay and key, keeps only the last 4 of the key', () async {
      final f = hub.setAccess('r:1', 'abcdefgh');
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'set_access', 'relay': 'r:1', 'key': 'abcdefgh', 'req': anything});
      expect(hub.keyTail, isNull, reason: 'not before the hub took it');
      t.emit({'event': 'access', 'relay': 'r:1', 'has_key': true, 'name': 'iPad', 'req': cmd['req']});
      expect(await f, const HubAccess('r:1', true, 'iPad'));
      expect(hub.keyTail, 'efgh');
    });

    test('setAccess fails on an error reply and keeps no tail', () async {
      final f = hub.setAccess('r:1', 'nope');
      t.emit({'event': 'error', 'error': 'bad key', 'req': t.sent.last['req']});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'bad key')));
      expect(hub.keyTail, isNull);
    });

    test('pausePresence sends presence with paused and waits for nothing', () {
      hub.pausePresence(true);
      expect(t.sent.last, {'cmd': 'presence', 'paused': true});
      hub.pausePresence(false);
      expect(t.sent.last, {'cmd': 'presence', 'paused': false});
    });

    test('shutdown closes the transport', () async {
      await hub.shutdown();
      expect(t.closed, isTrue);
    });

    test('a watch event without req updates the list and does not answer a pending request', () async {
      var done = false;
      final f = hub.terms('A').then((l) {
        done = true;
        return l;
      });
      final req = t.sent.last['req'];
      expect(t.sent.last, {'cmd': 'terms', 'id': 'A', 'req': anything});
      t.emit({
        'event': 'terms',
        'id': 'B',
        'terms': [
          {'id': 'term:pty:w', 'host': null, 'name': 'w', 'command': 'vim', 'panes': 2, 'attached': 1, 'activity': 100,
           'dead': false, 'unread': true},
        ],
        'hosts': [
          {'host': null},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final b = hub.termLists['B']!;
      expect(b.terms.single.panes, 2);
      expect((b.terms.single.unread, b.terms.single.dead, b.terms.single.activity), (true, false, 100));
      expect(b.hosts.single.host, null);
      expect(done, isFalse);
      t.emit({'event': 'terms', 'id': 'A', 'path': 'lan', 'terms': [], 'hosts': [], 'req': req});
      final a = await f;
      expect(done, isTrue);
      expect((a.id, a.path), ('A', 'lan'));
      expect(a.terms, isEmpty);
      expect(hub.termLists['A']!.path, 'lan');
    });

    test('terms rows carry ps only when it is well formed', () async {
      t.emit({
        'event': 'terms',
        'id': 'P',
        'terms': [
          {'id': 'term:pty:a', 'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'since': 5, 'stopped': 0, 'seq': 3}},
          {'id': 'term:pty:b'},
          {'id': 'term:pty:c', 'ps': {'state': 'sleeping'}},
          {'id': 'term:pty:d', 'ps': 'x'},
          {'id': 'term:pty:e', 'ps': {'state': 'working', 'progress': 150}},
          {'id': 'term:pty:f', 'ps': {'state': 'working', 'progress': 42}},
        ],
        'hosts': [],
      });
      await Future<void>.delayed(Duration.zero);
      final r = hub.termLists['P']!.terms;
      final a = r[0].ps!;
      expect((a.state, a.kind, a.msg, a.since, a.stopped, a.seq, a.progress), ('blocked', 'permission', 'approve Bash: ls', 5, 0, 3, null));
      expect(r[1].ps, isNull);
      expect(r[2].ps, isNull);
      expect(r[3].ps, isNull);
      expect(r[4].ps!.progress, isNull);
      expect(r[5].ps!.progress, 42);
    });

    test("dsh-tui's own words for every turn and every box are no message", () {
      for (final m in ['Working…', 'Waiting for your input…', '运行中…', '等待你的输入…']) {
        expect(saidMsg('dsh', m), isNull, reason: m);
        expect(saidMsg('other', m), m);
      }
      expect(saidMsg('dsh', 'echo hi'), 'echo hi');
    });

    test('what opencode asks is its message, its own words never are', () async {
      Map<String, Object> row(String id, Map<String, Object> more) =>
          {'id': 'term:pty:$id', 'ps': {'state': 'blocked', 'app': 'opencode', 'msg': 'Permission needs input', ...more}};
      t.emit({
        'event': 'terms',
        'id': 'P',
        'terms': [
          row('a', {'ask': {'kind': 'command', 'text': 'git commit\n  -m x', 'whole': true}}),
          row('b', {'ask': {'kind': 'question', 'text': 'q', 'options': ['Red', 'Blue'], 'whole': true}}),
          row('c', {}),
          row('d', {'msg': 'Input needs response', 'ask': 'x'}),
          row('e', {'ask': {'kind': 'command', 'text': ''}}),
          row('f', {'app': 'other'}),
          row('g', {'seq': 7, 'asked': 5, 'ask': {'kind': 'scope', 'text': 'touch *\nrm *', 'of': 'touch a;\nrm b', 'whole': true, 'buttons': ['Allow once', 'Always allow', 'Reject']}}),
          row('h', {'ask': {'kind': 'scope', 'text': '', 'whole': false}}),
        ],
        'hosts': [],
      });
      await Future<void>.delayed(Duration.zero);
      final r = [for (final x in hub.termLists['P']!.terms) x.ps!];
      expect((r[0].msg, r[0].ask!.kind, r[0].ask!.text, r[0].ask!.whole), ('git commit -m x', 'command', 'git commit\n  -m x', true));
      expect(r[1].ask!.options, ['Red', 'Blue']);
      for (final i in [2, 3, 4]) {
        expect((r[i].msg, r[i].ask), (null, null), reason: '$i');
      }
      expect(r[5].msg, 'Permission needs input');
      // What 「总是允许」 would allow is not what it asks.
      expect((r[6].msg, r[6].ask!.of, r[6].seq, r[6].question), ('touch a; rm b', 'touch a;\nrm b', 7, 5));
      expect(r[0].question, r[0].seq);
      expect(r[6].ask!.buttons, ['Allow once', 'Always allow', 'Reject']);
      expect((r[7].msg, r[7].ask!.kind, r[7].ask!.whole), (null, 'scope', false));
      expect(r[0].ask!.buttons, isEmpty);
    });

    test('a term row is shown by its title, else its name', () async {
      t.emit({
        'event': 'terms', 'id': 'P', 'path': 'lan', 'hosts': [],
        'terms': [
          {'id': 'term:pty:k', 'name': 'zsh', 'title': '~/git/rapp'},
          {'id': 'term:pty:n', 'name': 'zsh'},
          {'id': 'term:pty:e', 'name': 'zsh', 'title': ''},
          {'id': 'term:pty:i', 'name': 'zsh', 'title': 3},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final r = hub.termLists['P']!.terms;
      expect(r.map((x) => x.shown), ['~/git/rapp', 'zsh', 'zsh', 'zsh']);
      expect(r[0].name, 'zsh');
    });

    test('openTerm sends open_term and answers the new id', () async {
      final f = hub.openTerm('d1', shell: '/bin/zsh', app: 'Terminal');
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'open_term', 'id': 'd1', 'shell': '/bin/zsh', 'app': 'Terminal', 'req': anything});
      t.emit({'event': 'term_created', 'id': 'd1', 'term': 'term:pty:claude', 'req': cmd['req']});
      expect(await f, 'term:pty:claude');
    });

    test('renameTerm sends rename_term, waits for term_renamed, then asks for the list', () async {
      final f = hub.renameTerm('d1', 'term:pty:a', 'b');
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'rename_term', 'id': 'd1', 'term': 'term:pty:a', 'name': 'b', 'req': anything});
      t.emit({'event': 'term_renamed', 'id': 'd1', 'term': 'term:pty:a', 'req': cmd['req']});
      await Future<void>.delayed(Duration.zero);
      expect(t.sent.last['cmd'], 'terms');
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      await f;
    });

    test('setTermApps sends the order, waits for term_apps_set, then asks for the list', () async {
      final f = hub.setTermApps('d1', ['Ghostty', 'Terminal']);
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'set_term_apps', 'id': 'd1', 'apps': ['Ghostty', 'Terminal'], 'req': anything});
      t.emit({'event': 'term_apps_set', 'id': 'd1', 'req': cmd['req']});
      await Future<void>.delayed(Duration.zero);
      expect(t.sent.last['cmd'], 'terms');
      t.emit({
        'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req'],
        'hosts': [
          {'host': null, 'launchers': ['Ghostty', 'Terminal'], 'ordered': true},
        ],
      });
      await f;
      expect(hub.termLists['d1']!.hosts.single.ordered, isTrue);
    });

    test('setTermApps shows the saved order even when the list cannot be read again', () async {
      t.emit({
        'event': 'terms', 'id': 'd1', 'terms': [],
        'hosts': [
          {'host': null, 'launchers': ['Terminal', 'Ghostty'], 'ordered': false},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final f = hub.setTermApps('d1', ['Ghostty', 'Terminal']);
      final seen = <List<String>>[];
      hub.addListener(() => seen.add(hub.termLists['d1']!.own!.launchers));
      t.emit({'event': 'term_apps_set', 'id': 'd1', 'req': t.sent.last['req']});
      await Future<void>.delayed(Duration.zero);
      // Told before the refresh is answered.
      expect(seen.last, ['Ghostty', 'Terminal']);
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'timed out'});
      await f;
      expect(hub.termLists['d1']!.own!.launchers, ['Ghostty', 'Terminal']);
    });

    test('a host row without ordered is an old device', () {
      TermHost host(Map<String, dynamic> h) => termListFromJson({'hosts': [{'host': null, ...h}]}, 'd').hosts.single;
      expect(host({}).ordered, isNull);
      expect(host({'ordered': false}).ordered, isFalse);
      expect(host({'ordered': 'yes'}).ordered, isNull);
    });

    test('renameTerm fails on an error reply', () async {
      final f = hub.renameTerm('d1', 'term:pty:a', 'b');
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'invalid name'});
      await expectLater(f, throwsA(isA<HubException>()));
    });

    test('a term row reads fg and shell; an old row has neither', () async {
      t.emit({
        'event': 'terms', 'id': 'P', 'path': 'lan', 'hosts': [],
        'terms': [
          {'id': 'term:pty:a', 'name': 'a', 'fg': 'vim', 'shell': false},
          {'id': 'term:pty:b', 'name': 'b', 'fg': 'zsh', 'shell': true},
          {'id': 'term:pty:c', 'name': 'c'},
          {'id': 'term:pty:d', 'name': 'd', 'fg': 3, 'shell': 'yes'},
          {'id': 'term:pty:e', 'name': 'e', 'fg': '', 'shell': true},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final r = hub.termLists['P']!.terms;
      expect(r.map((x) => (x.fg, x.shell)), [('vim', false), ('zsh', true), (null, null), (null, null), (null, true)]);
    });

    test('a term row reads host_agent; an old row has none', () async {
      t.emit({
        'event': 'terms', 'id': 'P', 'path': 'lan', 'hosts': [],
        'terms': [
          {'id': 'term:pty:a', 'name': 'a', 'host_agent': true},
          {'id': 'term:pty:b', 'name': 'b'},
          {'id': 'term:pty:c', 'name': 'c', 'host_agent': 'yes'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      expect(hub.termLists['P']!.terms.map((x) => x.hostAgent), [true, false, false]);
    });

    test('a term row reads a card of rapp and the notes; an old row has none', () async {
      t.emit({
        'event': 'terms', 'id': 'P', 'path': 'lan', 'hosts': [],
        'terms': [
          {
            'id': 'term:pty:a', 'name': 'a',
            'card': {'by': 'host', 'cwd': '/w', 'kinds': ['ls'], 'never': 'delete', 'never_label': '追不回的删改', 'note': '看一眼'},
            'notes': [{'by': 'boss', 'text': '可以'}, {'by': 1}],
          },
          {'id': 'term:pty:b', 'name': 'b', 'card': {'cwd': '/w'}},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final r = hub.termLists['P']!.terms;
      final c = r[0].card!;
      expect((c.by, c.cwd, c.never, c.neverLabel, c.note), ('host', '/w', 'delete', '追不回的删改', '看一眼'));
      expect(c.kinds, ['ls']);
      expect(r[0].notes.map((n) => '${n.by}:${n.text}'), ['boss:可以']);
      expect(r[1].card, isNull);
      expect(r[1].notes, isEmpty);
    });

    test('openTerm with from sends it', () async {
      final f = hub.openTerm('d1', app: 'Terminal', from: 'term:pty:a');
      expect(t.sent.last, {'cmd': 'open_term', 'id': 'd1', 'app': 'Terminal', 'from': 'term:pty:a', 'req': anything});
      t.emit({'event': 'term_created', 'id': 'd1', 'term': 'term:pty:b', 'req': t.sent.last['req']});
      expect(await f, 'term:pty:b');
    });

    test('endTerm sends end_term, waits for term_ended, then asks for the list', () async {
      final f = hub.endTerm('d1', 'term:pty:a');
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'end_term', 'id': 'd1', 'term': 'term:pty:a', 'req': anything});
      t.emit({'event': 'term_ended', 'id': 'd1', 'term': 'term:pty:a', 'req': cmd['req']});
      await Future<void>.delayed(Duration.zero);
      expect(t.sent.last['cmd'], 'terms');
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      await f;
    });

    test('endTerm fails on an error reply with its words', () async {
      final f = hub.endTerm('d1', 'term:pty:a');
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'unsupported'});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'unsupported')));
    });

    test('inventory_fields_and_requests', () async {
      t.emit({
        'event': 'terms', 'id': 'P', 'path': 'lan',
        'terms': [
          {'id': 'term:pty:a', 'name': 'a', 'first': '修崩溃', 'started': 100},
          {'id': 'term:pty:b', 'name': 'b'},
        ],
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], 'records': {'parked': 2, 'ended': 5}},
        ],
      });
      t.emit({'event': 'terms', 'id': 'OLD', 'terms': [], 'hosts': [{'host': null, 'launchers': ['Terminal']}]});
      await Future<void>.delayed(Duration.zero);
      final p = hub.termLists['P']!;
      expect(p.terms.map((r) => (r.first, r.started)), [('修崩溃', 100), (null, 0)]);
      expect((p.own!.records!.parked, p.own!.records!.ended), (2, 5));
      expect(p.withApps(['iTerm']).own!.records!.ended, 5);
      expect(hub.termLists['OLD']!.own!.records, isNull);

      // park_term, then the list
      var f = hub.parkTerm('d1', 'term:pty:a');
      expect(t.sent.last, {'cmd': 'park_term', 'id': 'd1', 'term': 'term:pty:a', 'req': anything});
      t.emit({'event': 'term_parked', 'id': 'd1', 'term': 'term:pty:a', 'req': t.sent.last['req']});
      await Future<void>.delayed(Duration.zero);
      expect(t.sent.last['cmd'], 'terms');
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      await f;
      f = hub.parkTerm('d1', 'term:pty:a', force: true);
      expect(t.sent.last, {'cmd': 'park_term', 'id': 'd1', 'term': 'term:pty:a', 'force': true, 'req': anything});
      t.emit({'event': 'error', 'error': 'busy', 'req': t.sent.last['req']});
      await expectLater(
          f,
          throwsA(isA<HubException>()
              .having((e) => e.message, 'message', 'busy')
              .having((e) => e.state, 'state', isNull)));
      // Its program works: the state comes with the refusal.
      f = hub.parkTerm('d1', 'term:pty:a');
      t.emit({'event': 'error', 'error': 'busy', 'state': 'working', 'req': t.sent.last['req']});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.state, 'state', 'working')));

      // resume_term, then the list
      final r = hub.resumeTerm('d1', 'term:pty:k', app: 'Terminal');
      expect(t.sent.last, {'cmd': 'resume_term', 'id': 'd1', 'term': 'term:pty:k', 'app': 'Terminal', 'req': anything});
      t.emit({'event': 'term_resumed', 'id': 'd1', 'term': 'term:pty:k', 'convo': 'latest', 'req': t.sent.last['req']});
      await Future<void>.delayed(Duration.zero);
      expect(t.sent.last['cmd'], 'terms');
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      expect(await r, (term: 'term:pty:k', convo: 'latest'));
      // An answer without its term: the one asked for, not "null".
      final r2 = hub.resumeTerm('d1', 'term:pty:k2', app: 'Terminal');
      t.emit({'event': 'term_resumed', 'id': 'd1', 'req': t.sent.last['req']});
      await Future<void>.delayed(Duration.zero);
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      expect(await r2, (term: 'term:pty:k2', convo: null));

      // ended_terms
      var e = hub.endedTerms('d1', parked: true);
      expect(t.sent.last, {'cmd': 'ended_terms', 'id': 'd1', 'parked': true, 'req': anything});
      t.emit({
        'event': 'ended_terms', 'id': 'd1', 'next': 1, 'req': t.sent.last['req'],
        'rows': [
          {'key': 'k1', 'name': 'n', 'first': '修', 'how': 'parked', 'at': 7, 'state': 'done', 'prog': 'claude'},
          {'name': 'nokey'},
        ],
      });
      final page = await e;
      expect(page.next, 1);
      final row = page.rows.single;
      expect((row.key, row.name, row.first, row.how, row.at, row.state, row.prog), ('k1', 'n', '修', 'parked', 7, 'done', 'claude'));
      e = hub.endedTerms('d1', parked: false, from: 3);
      expect(t.sent.last, {'cmd': 'ended_terms', 'id': 'd1', 'from': 3, 'req': anything});
      t.emit({'event': 'ended_terms', 'id': 'd1', 'rows': [], 'req': t.sent.last['req']});
      expect((await e).next, isNull);

      // term_record
      var rec = hub.termRecord('d1', 'term:pty:k');
      expect(t.sent.last, {'cmd': 'term_record', 'id': 'd1', 'term': 'term:pty:k', 'req': anything});
      t.emit({
        'event': 'term_record', 'id': 'd1', 'term': 'term:pty:k', 'live': false, 'req': t.sent.last['req'],
        'row': {'key': 'k', 'name': 'n', 'how': 'ended', 'at': 9},
        'lines': [{'t': 'open', 'at': 1}, {'t': 'in', 'at': 2, 'src': 'text', 'text': '修崩溃'}],
        'next': 100,
      });
      final got = await rec;
      expect((got.term, got.live, got.row.key, got.row.how, got.next), ('term:pty:k', false, 'k', 'ended', 100));
      expect(got.lines, [{'t': 'open', 'at': 1}, {'t': 'in', 'at': 2, 'src': 'text', 'text': '修崩溃'}]);
      rec = hub.termRecord('d1', 'term:pty:k', from: 100);
      expect(t.sent.last, {'cmd': 'term_record', 'id': 'd1', 'term': 'term:pty:k', 'from': 100, 'req': anything});
      t.emit({'event': 'error', 'error': 'not found', 'req': t.sent.last['req']});
      await expectLater(rec, throwsA(isA<HubException>().having((e) => e.message, 'message', 'not found')));
    });

    test('openTerm without a shell sends none', () async {
      final f = hub.openTerm('d1', app: 'Terminal');
      expect(t.sent.last, {'cmd': 'open_term', 'id': 'd1', 'app': 'Terminal', 'req': anything});
      t.emit({'event': 'term_created', 'id': 'd1', 'term': 'term:pty:zsh', 'req': t.sent.last['req']});
      await f;
    });

    test('shells are parsed and absent means null', () async {
      t.emit({
        'event': 'terms',
        'id': 'S',
        'terms': [],
        'hosts': [
          {
            'host': null,
            'launchers': ['Terminal'],
            'shells': [
              {'name': 'zsh', 'path': '/bin/zsh', 'default': true},
              {'name': 'bash', 'path': '/bin/bash'},
              {'name': 3},
            ],
          },
        ],
      });
      t.emit({
        'event': 'terms',
        'id': 'OLD',
        'terms': [],
        'hosts': [
          {'host': null, 'launchers': ['Terminal']},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final sh = hub.termLists['S']!.hosts.single.shells!;
      expect(sh.map((x) => (x.name, x.path, x.isDefault)), [('zsh', '/bin/zsh', true), ('bash', '/bin/bash', false)]);
      expect(hub.termLists['OLD']!.hosts.single.shells, isNull);
    });

    test('openTerm fails on an error reply', () async {
      final f = hub.openTerm('d1', app: 'Terminal');
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'no such app'});
      await expectLater(f, throwsA(isA<HubException>()));
    });

    test('a host row reads its launchers', () async {
      t.emit({
        'event': 'terms',
        'id': 'B',
        'terms': [],
        'hosts': [
          {'host': null, 'launchers': ['Terminal', 'iTerm', 3]},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final b = hub.termLists['B']!;
      expect(b.hosts.single.launchers, ['Terminal', 'iTerm']);
    });

    test('a terms event from an old device keeps only pty rows', () async {
      t.emit({
        'event': 'terms',
        'id': 'O',
        'terms': [
          {'id': 'term:tmux:a', 'host': null, 'name': 'a', 'command': 'zsh', 'panes': 1},
          {'id': 'term:tmux@gpu1:b', 'host': 'gpu1', 'name': 'b', 'command': 'zsh', 'panes': 1},
          {'id': 'term:pty:c', 'host': null, 'name': 'c', 'command': 'zsh', 'panes': 1},
        ],
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], 'tmux': '/x/tmux', 'target': 'me', 'error': 'old'},
          {'host': 'gpu1', 'target': 'me@gpu1', 'tmux': '/x/tmux', 'error': 'refused'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      final o = hub.termLists['O']!;
      expect(o.terms.map((r) => r.id), ['term:pty:c']);
      expect(o.hosts.length, 1);
      expect(o.hosts.single.host, isNull);
      expect(o.hosts.single.launchers, ['Terminal']);
    });

    test('off and error lists parse', () async {
      t.emit({'event': 'terms', 'id': 'A', 'off': true});
      t.emit({'event': 'terms', 'id': 'B', 'error': 'timed out'});
      await Future<void>.delayed(Duration.zero);
      expect(hub.termLists['A']!.off, isTrue);
      expect(hub.termLists['A']!.terms, isEmpty);
      expect((hub.termLists['B']!.off, hub.termLists['B']!.error), (false, 'timed out'));
      final f = hub.terms('A');
      t.emit({'event': 'terms', 'id': 'A', 'off': true, 'req': t.sent.last['req']});
      expect((await f).off, isTrue);
    });

    group('load', () {
      Map<String, dynamic> snap(int at, {Map<String, dynamic>? extra}) => {
            'event': 'load', 'id': 'A', 'at': at, 'headroom': 70, 'tightest': 'cpu', 'term': true,
            'items': {'cpu': {'pct': 30.0, 'cores': 8}}, 'disks': [], 'warnings': [], ...?extra,
          };

      test('load events fill loads; the first line brings history, later ones a point', () async {
        t.emit(snap(10, extra: {'history': [{'at': 5, 'cpu': 20.0}, {'at': 10, 'cpu': 30.0}]}));
        await Future<void>.delayed(Duration.zero);
        expect(hub.loads['A']!.history.length, 2);
        t.emit(snap(15, extra: {'headroom': 65, 'point': {'at': 15, 'cpu': 35.0}}));
        await Future<void>.delayed(Duration.zero);
        expect((hub.loads['A']!.at, hub.loads['A']!.headroom, hub.loads['A']!.history.length), (15, 65, 3));
      });

      test('load_error_drops_numbers: a stream error, gone and unsupported each remove the device', () async {
        t.emit(snap(10, extra: {'history': []}));
        t.emit({...snap(10, extra: {'history': []}), 'id': 'B'});
        t.emit({...snap(10, extra: {'history': []}), 'id': 'C'});
        await Future<void>.delayed(Duration.zero);
        var told = 0;
        hub.addListener(() => told++);
        // The hub retries after 30 s and up to 10 min: the last numbers would be stale all that time.
        t.emit({'event': 'load', 'id': 'A', 'error': 'connection lost'});
        await Future<void>.delayed(Duration.zero);
        expect(hub.loads.containsKey('A'), isFalse);
        expect(told, 1);
        t.emit({'event': 'load', 'id': 'B', 'gone': true});
        t.emit({'event': 'load', 'id': 'C', 'unsupported': true});
        await Future<void>.delayed(Duration.zero);
        expect(hub.loads, isEmpty);
        // The retry's first line brings it back.
        t.emit(snap(40, extra: {'history': []}));
        await Future<void>.delayed(Duration.zero);
        expect(hub.loads['A']!.at, 40);
      });

      test('home_set clears loads', () async {
        t.emit(snap(10, extra: {'history': []}));
        t.emit({'event': 'home_set'});
        await Future<void>.delayed(Duration.zero);
        expect(hub.loads, isEmpty);
      });

      test('a load line without req answers no one; loadNow gets its own reply', () async {
        final f = hub.loadNow('A', top: true);
        final cmd = t.sent.last;
        expect(cmd, {'cmd': 'load', 'id': 'A', 'top': true, 'req': anything});
        var done = false;
        f.then((_) => done = true);
        t.emit(snap(10, extra: {'history': []}));
        await Future<void>.delayed(Duration.zero);
        expect(done, isFalse);
        t.emit({...snap(11), 'req': cmd['req']});
        final r = await f;
        expect(r['at'], 11);
        // The one-shot reply is not the stream: the watch's numbers stay as they were.
        expect(hub.loads['A']!.at, 10);
      });

      test('loadNow fails on an error reply', () async {
        final f = hub.loadNow('A');
        expect(t.sent.last, {'cmd': 'load', 'id': 'A', 'req': anything});
        t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'unknown op'});
        await expectLater(f, throwsA(isA<HubException>()));
      });
    });

  });
}
