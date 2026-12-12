import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/host_slot.dart' show hostLookOf;
import 'package:rapp/ui/session_block.dart' show HostLook;

ComponentItem comp({bool on = false, String status = 'off', String? reason, bool supported = true, Map<String, dynamic>? config}) =>
    ComponentItem(id: 'host', name: 'Host', on: on, status: status, reason: reason, supported: supported, config: config);

const row = TermRow('t1', 'host', 'claude', null, 1, 0, 0, false, false, hostAgent: true);

HostPresence? decide({ComponentItem? host, bool online = true, bool? hasConfig, bool old = false, String? dir, TermRow? r, String? name}) =>
    decideHostPresence(
        host: host, online: online, hasConfig: hasConfig, oldService: old, configuredDir: dir, hostRow: r, profileName: name);

void main() {
  testWidgets('card_title_name_or_device_name', (tester) async {
    HostLook? look;
    Future<void> at(HostPresence p) => tester.pumpWidget(Builder(builder: (c) {
          look = hostLookOf(c, p, 'd1', deviceName: '书房 Mac');
          return const SizedBox();
        }));
    await at(const HostPresence(HostKind.on, 'Taichi Mori'));
    expect(look!.name, 'Taichi Mori');
    await at(const HostPresence(HostKind.on, 'Host', named: false));
    expect(look!.name, '书房 Mac');
  });
  test('unknown_until_heard', () {
    expect(decide(), isNull);
    expect(decide(host: comp()), isNull);
    expect(decide(host: comp(), hasConfig: true, online: false), isNull);
  });
  test('off_vs_none', () {
    final o = decide(host: comp(), hasConfig: true, name: 'Taichi Mori')!;
    expect(o.kind, HostKind.off);
    expect(o.name, 'Taichi Mori');
    expect(decide(host: comp(), hasConfig: false)!.kind, HostKind.none);
  });
  test('old_service_by_dir', () {
    expect(decide(host: comp(), old: true, dir: '/x')!.kind, HostKind.off);
    expect(decide(host: comp(), old: true)!.kind, HostKind.none);
  });
  test('starting_failed_on', () {
    expect(decide(host: comp(on: true, status: 'starting'))!.kind, HostKind.starting);
    final f = decide(host: comp(on: true, status: 'error', reason: '桌面没登录'))!;
    expect(f.kind, HostKind.failed);
    expect(f.reason, '桌面没登录');
    final n = decide(host: comp(on: true, status: 'running'), r: row)!;
    expect(n.kind, HostKind.on);
    expect(n.termId, 't1');
  });
  test('degraded_is_failed', () {
    final f = decide(host: comp(on: true, status: 'degraded', reason: '半截'))!;
    expect(f.kind, HostKind.failed);
    expect(f.reason, '半截');
  });
  test('unsupported_hidden', () {
    expect(decide(host: comp(status: 'unsupported'), hasConfig: true), isNull);
    expect(decide(host: comp(supported: false), hasConfig: true), isNull);
  });
  test('name_fallbacks', () {
    expect(decide(host: comp(config: {'name': 'host-1'}), hasConfig: true)!.name, 'host-1');
    expect(decide(host: comp(), hasConfig: true)!.name, 'Host');
  });
  test('named_only_when_a_name_is_known', () {
    expect(decide(host: comp(on: true, status: 'running'), r: row, name: 'Taichi Mori')!.named, isTrue);
    expect(decide(host: comp(on: true, status: 'running', config: {'name': 'x'}), r: row)!.named, isTrue);
    final p = decide(host: comp(on: true, status: 'running'), r: row)!;
    expect(p.named, isFalse);
    expect(p.name, 'Host');
  });
}
