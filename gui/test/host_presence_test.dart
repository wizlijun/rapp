import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart';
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

AiTask task(String term, Map<String, int> models, {int last = 0, String? model}) => AiTask(
    id: 'a$term${models.keys.join()}',
    term: term,
    last: last,
    model: model,
    byModel: [for (final e in models.entries) AiModelUse('x', e.key, AiTokens(input: e.value), null)]);

void main() {
  testWidgets('card_title_name_or_device_name', (tester) async {
    HostLook? look;
    Future<void> at(HostPresence p) => tester.pumpWidget(Builder(builder: (c) {
          look = hostLookOf(c, p, 'd1', deviceName: '书房 Mac');
          return const SizedBox();
        }));
    await at(const HostPresence(HostKind.on, 'Taichi Mori', model: 'Opus 5.5'));
    expect((look!.name, look!.model), ('Taichi Mori', 'Opus 5.5'));
    await at(const HostPresence(HostKind.on, 'Taichi Mori'));
    expect((look!.name, look!.model), ('Taichi Mori', null));
    await at(const HostPresence(HostKind.on, 'Host', named: false, model: 'Opus 5.5'));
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
  test('unknown_model_keeps_id_without_date', () {
    expect(shortModelName('mystery-1-20261101'), 'mystery-1');
  });
  test('unsupported_hidden', () {
    expect(decide(host: comp(status: 'unsupported'), hasConfig: true), isNull);
    expect(decide(host: comp(supported: false), hasConfig: true), isNull);
  });
  test('name_fallbacks', () {
    expect(decide(host: comp(config: {'name': 'host-1'}), hasConfig: true)!.name, 'host-1');
    expect(decide(host: comp(), hasConfig: true)!.name, 'Host');
  });
  test('short_model_names', () {
    const m = {
      'claude-opus-5-5': 'Opus 5.5',
      'claude-sonnet-5-5': 'Sonnet 5.5',
      'claude-haiku-5-5': 'Haiku 5.5',
      'claude-fable-5-2': 'Fable 5.2',
      'gpt-5.2': 'GPT-5.2',
      'gpt-5.2-codex': 'GPT-5.2',
      'gemini-3-pro': 'Gemini 3 Pro',
      'claude-opus-5-5-20261101': 'Opus 5.5',
      'claude-opus-5': 'Opus 5',
      'claude-sonnet-5-20261101': 'Sonnet 5',
      'gemini-3-pro-preview': 'Gemini 3 Pro Preview',
      'gemini-2.5-flash-lite': 'Gemini 2.5 Flash Lite',
      'mystery-1': 'mystery-1',
    };
    m.forEach((k, v) => expect(shortModelName(k), v, reason: k));
    expect(shortModelName(''), isNull);
  });
  test('model_from_host_tasks', () {
    final ts = [
      task('h', {'claude-opus-5-5': 900, 'claude-sonnet-5-5': 100}),
      task('x', {'claude-haiku-5-5': 5000}),
    ];
    expect(hostModelOf(ts, 'h'), 'Opus 5.5');
    expect(hostModelOf(ts, 'none'), isNull);
  });
  test('model_follows_latest_task', () {
    // The Host switched from Opus to Sonnet: the title says what it is on now, not what had most tokens all week.
    final ts = [
      task('h', {'claude-opus-5-5': 9000}, last: 100),
      task('h', {'claude-sonnet-5-5': 10}, last: 200),
    ];
    expect(hostModelOf(ts, 'h'), 'Sonnet 5.5');
  });
  test('model_switched_inside_one_session', () {
    // /model in the Host's own session: most of the task's tokens are still Opus, its latest model is Sonnet.
    expect(hostModelOf([task('h', {'claude-opus-5-5': 9000, 'claude-sonnet-5-5': 10}, model: 'claude-sonnet-5-5')], 'h'),
        'Sonnet 5.5');
    expect(AiTask.fromJson({'id': 'a', 'model': 'claude-sonnet-5-5'})!.model, 'claude-sonnet-5-5');
    expect(AiTask.fromJson({'id': 'a'})!.model, isNull);
  });
  test('named_only_when_a_name_is_known', () {
    expect(decide(host: comp(on: true, status: 'running'), r: row, name: 'Taichi Mori')!.named, isTrue);
    expect(decide(host: comp(on: true, status: 'running', config: {'name': 'x'}), r: row)!.named, isTrue);
    final p = decide(host: comp(on: true, status: 'running'), r: row)!;
    expect(p.named, isFalse);
    expect(p.name, 'Host');
  });
}
