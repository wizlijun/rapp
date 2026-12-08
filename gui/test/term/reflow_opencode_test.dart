import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/reflow.dart';

List<String> _rows(String name, {String dir = 'opencode_samples'}) {
  final j = jsonDecode(File('test/term/$dir/$name.json').readAsStringSync()) as Map<String, dynamic>;
  return [for (final l in j['lines'] as List) (l as List)[0] as String];
}

List<ReadBlock> _read(List<String> rows, int cols) => reflow(rows, cols: cols, screenFrom: 0);

const _footer = ['  ┃', '  ┃  Build · Big Pickle OpenCode', '  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀', '  ~/proj    8.4K (4%)  ctrl+p commands'];

void main() {
  for (final (name, cols) in [('opencode-answer-120', 120), ('opencode-answer-40', 40)]) {
    test('$name: the answer alone, without tabs and input box', () {
      final b = _read(_rows(name), cols);
      final all = b.map((x) => x.text).join('\n');
      for (final gone in ['stats.py  ', '┃', '╹', '▀', 'ctrl+p', '(4%)']) {
        expect(all, isNot(contains(gone)));
      }
      expect(b.last.kind, ReadKind.meta);
      expect(b.last.text, matches(RegExp(r'^Build · Big Pickle · [\d.]+s · [\d.]+ tok/s$')));
      expect(b.where((x) => x.text == '+ 2 thoughts, 1 read').single.kind, ReadKind.meta);
      expect(b.where((x) => x.text.startsWith('┌')).single.kind, ReadKind.raw);
      final prose = b.where((x) => x.kind == ReadKind.prose && x.text.startsWith('stats.py 包含')).single;
      expect((prose.speaker, prose.lines.length), (Speaker.it, 1));
    });
  }

  test('the side panel of a wide window is left out', () {
    final b = _read(_rows('opencode-answer-141'), 141);
    final all = b.map((x) => x.text).join('\n');
    for (final gone in ['Getting started', 'free models', 'Connect', 'Context', 'tokens', '% used', 'wide.txt', 'ctrl+p', '┃']) {
      expect(all, isNot(contains(gone)));
    }
    expect(b.first.text, '用提问工具问我一个单选题：选一个颜色，选项 Red（红色）、Blue（蓝色）、Green（绿色）');
    expect(b.first.speaker, Speaker.me);
    expect(b.last.text, 'Build · Big Pickle · 12.8s · 63.5 tok/s');
    expect(b.where((x) => x.text.startsWith('┌')).single.text, contains('│ 稳定性                              │ 稳定                                               │\n'));

    for (final n in ['permission-141', 'permission-121']) {
      expect(isOpencode(_rows('opencode-$n'), 0), isTrue, reason: n);
      final p = _read(_rows('opencode-$n'), 141).last;
      expect((p.kind, p.speaker, p.text), (ReadKind.raw, Speaker.it, '△ Permission required\n\n\$ touch wide.txt'), reason: n);
    }
    final q = _read(_rows('opencode-question-141'), 141).last.text;
    expect(q, startsWith('Questions\n\n选一个颜色\n\n1. Red\n   红色'));
    expect(q, isNot(contains('Connect')));
  });

  test('what I said is mine, the answer after it is not', () {
    final b = _read(['  tab   +', '', '  ┃', '  ┃  先看 stats.py', '  ┃', '  ┃  再说说', '  ┃', '', '     好的，看完了。', '', ..._footer], 60);
    expect(b.map((x) => '${x.speaker.name}:${x.text}'), ['me:先看 stats.py', 'me:再说说', 'it:好的，看完了。']);
  });

  test('a command it runs is a tool, its output raw', () {
    final b = _read(['  ┃', '  ┃  # List files', '  ┃', '  ┃  \$ ls', '  ┃', '  ┃  a.txt  b.txt', '  ┃', '', '  ┃', '  ┃  ⠸ touch 40.txt', '  ┃', '', '     ← Write note.txt', '', ..._footer], 60);
    expect(b.map((x) => '${x.kind.name}:${x.text}'), ['tool:List files', 'raw:\$ ls\n\na.txt  b.txt', 'tool:touch 40.txt', 'tool:Write note.txt']);
    expect(b.every((x) => x.speaker == Speaker.it), isTrue);
  });

  test('what I said may begin like a heading', () {
    final b = _read(['  ┃', '  ┃  # 需求', '  ┃', '', ..._footer], 60);
    expect(b.single.speaker, Speaker.me);
  });

  test('a box that asks is shown without its buttons, and is not mine', () {
    final p = _read(_rows('opencode-permission-40'), 40);
    expect((p.last.kind, p.last.speaker, p.last.text), (ReadKind.raw, Speaker.it, '△ Permission required\n\n\$ touch 40.txt'));
    final q = _read(_rows('opencode-question-40'), 40);
    final two = _read(_rows('opencode-permission-two-120'), 120).last.text;
    expect(two, startsWith('△ Permission required\n\n\$ echo'));
    expect(two, isNot(contains('Reject')));
    expect(q.last.speaker, Speaker.it);
    expect(q.last.text, startsWith('Questions\n\n选一个颜色\n\n1. Red\n   红色'));
    expect(q.last.text, isNot(contains('dismiss')));
  });

  test('the other tools are never taken for it', () {
    for (final f in Directory('test/term/reflow_samples').listSync().whereType<File>().where((f) => f.path.endsWith('.json'))) {
      final j = jsonDecode(f.readAsStringSync()) as Map<String, dynamic>;
      final ls = j['lines'] as List;
      expect(isOpencode([for (final l in ls) (l as List)[0] as String], ls.length - (j['rows'] as int)), isFalse, reason: f.path);
    }
    // Its drawing quoted in another tool's answer, above that tool's own input box.
    final rows = ['⏺ It draws:', '', '  ┃  hello', '  ╹▀▀▀▀▀▀▀▀', '', 'a', 'b', 'c', '─' * 40, '❯ ', '─' * 40, '  ? for shortcuts'];
    expect(isOpencode(rows, 0), isFalse);
    expect(_read(rows, 40).map((x) => x.text).join('\n'), contains('┃  hello'));
    // The quote right above the input row, as Codex and a Claude Code without a hint row have it.
    for (final below in [['› Ask Codex', '  gpt-5 · ~/proj'], ['› Ask Codex'], ['─' * 40, '❯ ', '─' * 40], ['❯ ']]) {
      expect(isOpencode(['• It draws:', '', '  ┃  hello', '  ╹▀▀▀▀▀▀▀▀', '', ...below], 0), isFalse, reason: '$below');
    }
    expect(isOpencode(['  x', '  ╹▀▀▀▀▀▀▀▀', '  ~/proj'], 0), isFalse);
  });
}
