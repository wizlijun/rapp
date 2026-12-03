import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/needs_log.dart';

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('needs_log'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test('one line per event in the local day file, nulls left out; off writes nothing', () async {
    var on = true;
    final at = DateTime(2026, 12, 3, 23, 59, 30);
    final log = NeedsLog(dir: () => '${tmp.path}/needs-log', enabled: () => on, device: () => 'me', clock: () => at);
    log.add('shown', {'kind': 'resource', 'device': null, 'text': 'mini 内存只剩 8%'});
    log.add('ignore', {'kind': 'resource', 'scope': 'once'});
    on = false;
    log.add('restore', {'kind': 'resource'});
    // The appends are queued per file.
    for (var i = 0; i < 20 && !File('${tmp.path}/needs-log/2026-12-03.jsonl').existsSync(); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 20));
    }
    await Future<void>.delayed(const Duration(milliseconds: 50));
    final lines = File('${tmp.path}/needs-log/2026-12-03.jsonl').readAsLinesSync();
    final recs = [for (final l in lines) jsonDecode(l) as Map<String, Object?>];
    expect(recs.map((r) => r['ev']), ['shown', 'ignore']);
    expect(recs.first, containsPair('v', 1));
    expect(recs.first, containsPair('from', 'me'));
    expect(recs.first, containsPair('text', 'mini 内存只剩 8%'));
    expect(recs.first.containsKey('device'), isFalse);
    expect(recs.first['ts'], startsWith('2026-12-03T23:59:30'));
    expect((recs.first['id'] as String).length, 26);
  });

  test('no device id yet: nothing written, still told', () {
    final seen = <Map<String, Object?>>[];
    final log = NeedsLog(dir: () => null, enabled: () => true, device: () => null)..onRecord = seen.add;
    log.add('open', {'keys': <String>[]});
    expect(seen.single['ev'], 'open');
    expect(tmp.listSync(), isEmpty);
  });
}
