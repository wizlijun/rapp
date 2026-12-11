import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/phone/plain_line.dart';

void main() {
  test('markdown and paths', () {
    expect(cleanAgentLine('**做完了**，见 `/Users/x/rust/target/`'), '做完了，见 target');
    expect(cleanAgentLine('# 结果\n- 一\n- 二'), '结果 一 二');
    expect(cleanAgentLine('看 [文档](https://a.b.com/x/y)'), '看 文档');
    expect(cleanAgentLine('打开 https://a.b.com/x/y 看'), '打开 a.b.com 看');
    expect(cleanAgentLine('1. 先 2. 后\n> 引用'), '先 2. 后 引用');
  });
  test('plain text is left alone', () {
    expect(cleanAgentLine('周报写好了，共 2 页。'), '周报写好了，共 2 页。');
    expect(cleanAgentLine('v1.2/3'), 'v1.2/3');
    expect(cleanAgentLine('a/b'), 'a/b');
    expect(cleanAgentLine('rust/target/debug'), 'debug');
    expect(cleanAgentLine('跑 /compact 再看'), '跑 /compact 再看');
    expect(cleanAgentLine('/Users/x'), 'x');
    expect(cleanAgentLine('是/否/不确定'), '是/否/不确定');
    expect(cleanAgentLine('改 __init__.py'), '改 __init__.py');
    expect(cleanAgentLine('**做完了**'), '做完了');
    expect(cleanAgentLine('src/**/*.dart'), '*.dart');
  });
  test('only "> " is a quote', () {
    expect(cleanAgentLine('>50% 过了'), '>50% 过了');
    expect(cleanAgentLine('> 引用'), '引用');
  });
  test('plainRaw ignores spacing only', () {
    expect(plainRaw('做完了 \n', '做完了'), isNull);
    expect(plainRaw('**做完了**', '做完了'), '**做完了**');
  });
  test('cut at 80', () {
    expect(cleanAgentLine('字' * 81), '${'字' * 80}…');
    expect(cleanAgentLine('字' * 80), '字' * 80);
  });
}
