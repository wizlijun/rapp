// A document without the signs of its notes, as the page takes it (gui/pages/src/pick.ts `plain`; step 3 spec §6.1).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/view/doc_plain.dart';
import 'package:rapp/view/doc_work.dart' show mostEdit;

void main() {
  test('notes go, highlights stay', () {
    expect(plainOf('先{==换缓存==}{>>为什么<<}。'), '先换缓存。');
    expect(plainOf('先换缓存{>>为什么<<}。'), '先换缓存。');
    expect(plainOf('a ^^b^^ c ==d== e [[f]]'), 'a ^^b^^ c ==d== e [[f]]');
    expect(plainOf('x{>><<}y'), 'xy');
    expect(plainOf('{==  ==}{>>n<<}'), '{==  ==}{>>n<<}', reason: 'nothing is highlighted by it');
  });

  test('not in fenced code, nor in front matter; lines and their ends stay', () {
    expect(plainOf('---\nt: {>>n<<}\n---\na{>>n<<}\n```\nb{>>n<<}\n```\nc{>>n<<}\r\n'),
        '---\nt: {>>n<<}\n---\na\n```\nb{>>n<<}\n```\nc\r\n');
  });

  // What is sent is the old and the new together (step 2 spec §7.1), as an edit of a paragraph: the menu offers it only when
  // the edit that it opens can be sent without a word changed.
  test('the whole fits when it and as much again are no more than an edit holds', () {
    final note = '{>>${'n' * 2000}<<}';
    expect(wholeFits('字' * (mostEdit ~/ 6)), isTrue);
    expect(wholeFits('字' * (mostEdit ~/ 6 + 1)), isFalse);
    expect(wholeFits('${'a' * (mostEdit ~/ 2 - 10)}$note'), isTrue);
    expect(wholeFits('a' * (mostEdit ~/ 2 + 1)), isFalse);
  });
}
