// One text terminal of the demo: what is on its screen and what typing does. Nothing here runs a real command.
import '../term/char_width.dart';

const _dim = '\x1b[2m', _green = '\x1b[32m', _yellow = '\x1b[33m', _cyan = '\x1b[36m', _off = '\x1b[0m';

int textWidth(String s) => s.runes.fold(0, (n, r) => n + cellWidth(r));

/// [line] (no escapes) cut into rows of at most [cols] cells.
List<String> wrapPlain(String line, int cols) {
  final out = <String>[];
  var row = StringBuffer(), used = 0;
  for (final r in line.runes) {
    final w = cellWidth(r);
    if (used + w > cols && used > 0) {
      out.add(row.toString());
      row = StringBuffer();
      used = 0;
    }
    row.writeCharCode(r);
    used += w;
  }
  return out..add(row.toString());
}

abstract class DemoTerm {
  DemoTerm(this.name, this.command, {required this.since});

  final String name, command;

  /// Unix seconds of the last output.
  int since;
  int seq = 1;

  /// Finished lines, oldest first. A line with escapes is short enough for any screen.
  final lines = <String>[];
  String input = '';

  String get id => 'term:pty:$name';
  String get prompt => '';

  /// What the program says it is doing (`ps`); null for a plain shell.
  Map<String, Object?>? get ps => null;

  /// Return was pressed on [text].
  void enter(String text);

  /// A couple of seconds went by; true when something changed.
  bool tick() => false;

  void type(String text) {
    // A paste's line ends are Returns, as in a shell without bracketed paste.
    final parts = text.replaceAll('\r\n', '\n').replaceAll('\r', '\n').split('\n');
    for (var i = 0; i < parts.length; i++) {
      input += parts[i].replaceAll(RegExp(r'[\x00-\x1f\x7f]'), '');
      if (i < parts.length - 1) key('Enter');
    }
  }

  void key(String name) {
    switch (name) {
      case 'Enter':
        final text = input;
        input = '';
        enter(text);
      case 'Backspace':
        if (input.isNotEmpty) input = String.fromCharCodes(input.runes.toList()..removeLast());
      case 'C-c' || 'C-u' || 'Esc':
        input = '';
    }
  }

  Map<String, Object?> row() => {
        'id': id, 'name': name, 'command': command, 'fg': command, 'panes': 1, 'attached': 0, 'activity': since,
        'dead': false, 'unread': false, 'shell': false, 'reply': true, 'ps': ?ps,
      };

  /// The whole screen at [cols] x [rows], as the worker sends it.
  Map<String, Object?> screen(int rev, int cols, int rows) {
    final edit = wrapPlain('$prompt$input', cols);
    final all = [
      for (final l in lines) ...(l.contains('\x1b') ? [l] : wrapPlain(l, cols)),
      ...edit,
    ];
    final shown = all.length > rows ? all.sublist(all.length - rows) : all;
    return {
      't': 'screen', 'pane': '%1', 'rev': rev, 'cols': cols, 'rows': rows,
      'cx': textWidth(edit.last).clamp(0, cols - 1), 'cy': shown.length - 1,
      'cursor': true, 'alt': false, 'full': true, 'more': false,
      'lines': [for (var i = 0; i < rows; i++) [i, i < shown.length ? shown[i] : '']],
      'hist': 0, 'hgen': 1,
    };
  }
}

/// A shell that knows a handful of sample commands.
class DemoShell extends DemoTerm {
  DemoShell(String name, {required super.since}) : super(name, 'zsh') {
    lines.addAll(['$_dim这是演示，命令不会真的执行$_off', '输入 help 看能试什么', '']);
  }

  @override
  String get prompt => '~/notes % ';

  @override
  void enter(String text) {
    lines.add('$prompt$text');
    final words = text.trim().split(RegExp(r'\s+'));
    switch (words.first) {
      case '':
        break;
      case 'help':
        lines.addAll(['ls      看文件', 'cat     看 todo.txt', 'echo    原样显示', 'date    现在几点', 'clear   清屏']);
      case 'ls':
        lines.add('${_cyan}photos$_off  todo.txt  trip.md');
      case 'cat' when words.length > 1 && words[1] == 'todo.txt':
        lines.addAll(['1. 备份照片', '2. 给路由器升级', '3. 写周报']);
      case 'echo':
        lines.add(words.skip(1).join(' '));
      case 'date':
        lines.add('${DateTime.now()}'.split('.').first);
      case 'clear':
        lines.clear();
      default:
        lines.add('演示里没有这个命令：${words.first}');
    }
  }
}

/// A test run whose progress moves until it is done.
class DemoTests extends DemoTerm {
  DemoTests(String name, {required super.since}) : super(name, 'npm') {
    lines.addAll(['~/shop % npm test', '', '$_dim共 48 项$_off']);
    for (var i = 1; i <= _done; i++) {
      lines.add(_line(i));
    }
  }

  static const _names = ['购物车', '结算', '优惠券', '登录', '搜索', '订单', '地址', '退款'];
  static const _groups = 8;
  int _done = 4;

  static String _line(int i) => '$_green✓$_off ${_names[i - 1]}  ${_dim}6 项$_off';

  @override
  Map<String, Object?> get ps => _done < _groups
      ? {'state': 'working', 'app': 'npm', 'msg': '正在跑测试', 'progress': _done * 100 ~/ _groups, 'since': since, 'seq': seq}
      : {'state': 'done', 'app': 'npm', 'msg': '48 项测试全部通过', 'since': since, 'stopped': since, 'seq': seq};

  @override
  bool tick() {
    if (_done >= _groups) return false;
    _done++;
    lines.add(_line(_done));
    if (_done == _groups) {
      seq++;
      lines.addAll(['', '${_green}48 项全部通过$_off']);
    }
    return true;
  }

  @override
  void enter(String text) {}
}

/// A program that waits for a yes or no, then goes on.
class DemoDeploy extends DemoTerm {
  DemoDeploy(String name, {required super.since}) : super(name, 'deploy') {
    lines.addAll(['~/shop % ./deploy', '', '$_green✓$_off 打包完成', '$_green✓$_off 检查通过', '', '$_yellow要发布到测试环境吗？$_off', '输入 y 发布，n 取消']);
  }

  /// null: waiting; then the steps still to go, or -1 when it was refused.
  int? _left;

  @override
  // Not '> ': the phone's reading view takes that for an AI tool's input box and leaves it out with what follows.
  String get prompt => _left == null ? '回答：' : '';

  @override
  Map<String, Object?> get ps => switch (_left) {
        null => {'state': 'blocked', 'kind': 'question', 'app': 'deploy', 'msg': '要发布到测试环境吗？', 'since': since, 'seq': seq},
        > 0 => {'state': 'working', 'app': 'deploy', 'msg': '正在发布', 'since': since, 'seq': seq},
        0 => {'state': 'done', 'app': 'deploy', 'msg': '已发布到测试环境', 'since': since, 'stopped': since, 'seq': seq},
        _ => {'state': 'idle', 'app': 'deploy', 'msg': '已取消', 'since': since, 'seq': seq},
      };

  @override
  void enter(String text) {
    if (_left != null) return;
    final a = text.trim().toLowerCase();
    lines.add('$prompt$text');
    if (const {'y', 'yes', '1', '好', '是', '发布'}.contains(a)) {
      _left = 2;
      seq++;
      lines.add('正在发布…');
    } else if (const {'n', 'no', '2', '不', '否', '取消'}.contains(a)) {
      _left = -1;
      seq++;
      lines.add('已取消，什么都没发布');
    } else {
      lines.add('请输入 y 或 n');
    }
  }

  @override
  bool tick() {
    final n = _left;
    if (n == null || n <= 0) return false;
    _left = n - 1;
    if (n == 1) {
      seq++;
      lines.add('$_green✓$_off 已发布到测试环境');
    }
    return true;
  }
}
