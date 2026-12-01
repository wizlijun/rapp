import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/hub_client.dart';

import 'fakes.dart';

Map<String, dynamic> loadItem({bool on = true, String status = 'running'}) => {
      'id': 'load', 'name': '系统资源', 'desc': 'CPU、内存、磁盘', 'on': on, 'default': true, 'status': status,
      'supported': true, 'config_version': 0, 'rev': 0,
    };

void main() {
  group('ComponentItem', () {
    test('reads every field, and missing ones fall back', () {
      final c = ComponentItem.fromJson({
        'id': 'ai_usage', 'name': 'AI 用量', 'desc': '余量', 'on': true, 'default': false, 'status': 'degraded',
        'reason': 'Claude 未接入额度', 'supported': true, 'config_version': 1, 'rev': 3, 'config': {'a': 1},
      })!;
      expect((c.id, c.name, c.on, c.isDefault, c.status, c.reason, c.hasSettings, c.rev),
          ('ai_usage', 'AI 用量', true, false, 'degraded', 'Claude 未接入额度', true, 3));
      expect(c.config, {'a': 1});
      final bare = ComponentItem.fromJson({'id': 'x'})!;
      expect((bare.name, bare.on, bare.status, bare.hasSettings, bare.unsupported), ('x', false, 'off', false, false));
      expect(ComponentItem.fromJson({'name': 'no id'}), isNull);
      expect(ComponentItem.fromJson('junk'), isNull);
    });

    test('status words as the screens say them', () {
      String w(Map<String, dynamic> m) => componentStatusWord(ComponentItem.fromJson({'id': 'x', ...m})!);
      expect(w({'status': 'off'}), '关');
      expect(w({'status': 'starting', 'on': true}), '正在开启…');
      expect(w({'status': 'running', 'on': true}), '运行中');
      expect(w({'status': 'degraded', 'on': true}), '部分可用');
      expect(w({'status': 'error', 'on': true}), '出错');
      expect(w({'status': 'unsupported'}), '这台设备不支持');
      expect(w({'status': 'off', 'supported': false}), '这台设备不支持');
    });
  });

  group('HubClient components', () {
    late FakeTransport t;
    late HubClient hub;
    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() {
      t = FakeTransport();
      hub = HubClient(t);
    });

    test('askComponents sends components and keeps the reply', () async {
      final f = hub.askComponents('d1');
      expect(t.sent.last, {'cmd': 'components', 'id': 'd1', 'req': anything});
      t.emit({'event': 'components', 'id': 'd1', 'req': t.sent.last['req'], 'components': [loadItem()]});
      expect((await f)!.single['id'], 'load');
      expect(hub.components['d1']!.single['status'], 'running');
      expect(hub.componentsOld, isEmpty);
    });

    test('an old device is too old, until a list comes from it', () async {
      final f = hub.askComponents('d1');
      t.emit({'event': 'components', 'id': 'd1', 'req': t.sent.last['req'], 'unsupported': true});
      expect(await f, isNull);
      expect(hub.componentsOld, {'d1'});
      // The watch's own lines say the same.
      t.emit({'event': 'components', 'id': 'd2', 'unsupported': true});
      await flush();
      expect(hub.componentsOld, {'d1', 'd2'});
      t.emit({'event': 'components', 'id': 'd1', 'components': [loadItem()]});
      await flush();
      expect(hub.componentsOld, {'d2'});
      expect(hub.components['d1'], hasLength(1));
    });

    test('setComponent sends set_component and puts the new item in the list', () async {
      t.emit({'event': 'components', 'id': 'd1', 'components': [loadItem()]});
      await flush();
      final f = hub.setComponent('d1', 'load', on: false);
      expect(t.sent.last, {'cmd': 'set_component', 'id': 'd1', 'component': 'load', 'on': false, 'req': anything});
      t.emit({'event': 'set_component', 'id': 'd1', 'req': t.sent.last['req'], 'component': loadItem(on: false, status: 'off')});
      final r = await f;
      expect((r.item.on, r.item.status, r.stale), (false, 'off', false));
      expect(hub.components['d1']!.single['on'], false);
    });

    test('a stale config comes back with the newest item; a refusal is thrown', () async {
      final f = hub.setComponent('d1', 'ai_usage', config: {'a': 2}, rev: 1);
      expect(t.sent.last, {
        'cmd': 'set_component', 'id': 'd1', 'component': 'ai_usage', 'config': {'a': 2}, 'rev': 1, 'req': anything,
      });
      t.emit({
        'event': 'set_component', 'id': 'd1', 'req': t.sent.last['req'], 'stale': true,
        'component': {'id': 'ai_usage', 'name': 'AI 用量', 'on': true, 'status': 'running', 'config_version': 1, 'rev': 4},
      });
      final r = await f;
      expect((r.stale, r.item.rev), (true, 4));
      final g = hub.setComponent('d1', 'load', on: true);
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'not supported'});
      await expectLater(g, throwsA(isA<HubException>().having((e) => e.message, 'message', 'not supported')));
    });

    test('set_home and the hub exiting forget who was too old', () async {
      t.emit({'event': 'components', 'id': 'd1', 'unsupported': true});
      await flush();
      t.emit({'event': 'home_set'});
      await flush();
      expect(hub.componentsOld, isEmpty);
      t.emit({'event': 'components', 'id': 'd1', 'unsupported': true});
      await t.die();
      await flush();
      expect(hub.componentsOld, isEmpty);
    });
  });
}
