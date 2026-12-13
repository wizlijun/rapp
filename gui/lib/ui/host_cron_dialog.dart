// 加一条 / 改一条定时任务 (cron spec 2026-12-10 §7): when, in words a person picks (每天、工作日、每周、每隔、一次, or a cron
// expression), and what (a line to the Host, or a command). The page holds the result until 「写入」.
import 'package:flutter/material.dart';

import '../host_settings_model.dart';
import 'tokens.dart';
import 'alert_marks.dart';
import 'controls.dart' show RappDropdown, RappMenuItem;

enum _When { daily, weekdays, weekly, every, at, cron }

const _whenWords = {
  _When.daily: '每天',
  _When.weekdays: '工作日',
  _When.weekly: '每周',
  _When.every: '每隔一段时间',
  _When.at: '只一次',
  _When.cron: '自己写 cron 表达式',
};

const _days = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];
const _units = {'m': '分钟', 'h': '小时', 'd': '天'};

String _two(int n) => n.toString().padLeft(2, '0');

/// A job's id from its name when the name can be one, else from the time; never one of [taken].
String cronIdFor(String name, Set<String> taken, {DateTime? now}) {
  var slug = name.trim().toLowerCase().replaceAll(RegExp(r'[^a-z0-9]+'), '-').replaceAll(RegExp(r'^-+|-+$'), '');
  if (!RegExp(r'^[a-z][a-z0-9_-]{0,39}$').hasMatch(slug)) {
    slug = 'job-${((now ?? DateTime.now()).millisecondsSinceEpoch % 0x100000).toRadixString(16)}';
  }
  var id = slug;
  for (var i = 2; taken.contains(id); i++) {
    id = '$slug-$i';
  }
  return id;
}

/// Pops the job (a map, as `host_cron put` takes it), [CronJobDialog.delete], or nothing when cancelled.
class CronJobDialog extends StatefulWidget {
  const CronJobDialog({super.key, this.job, this.taken = const {}});

  /// The job to change; null: a new one.
  final CronJob? job;

  /// The ids there are.
  final Set<String> taken;

  static const delete = 'delete';

  @override
  State<CronJobDialog> createState() => _CronJobDialogState();
}

class _CronJobDialogState extends State<CronJobDialog> {
  late final _name = TextEditingController(text: widget.job?.name ?? '');
  final _time = TextEditingController(text: '09:00');
  final _every = TextEditingController(text: '30');
  final _at = TextEditingController();
  final _expr = TextEditingController();
  final _text = TextEditingController();
  var _when = _When.daily;
  var _day = 1;
  var _unit = 'm';
  var _command = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    final j = widget.job;
    if (j == null) return;
    _command = j.isCommand;
    _text.text = j.isCommand ? j.command : j.message;
    final s = j.schedule;
    switch (s['kind']) {
      case 'every':
        final m = RegExp(r'^(\d+)([mhd])$').firstMatch('${s['every'] ?? ''}');
        _when = _When.every;
        if (m != null) {
          _every.text = m.group(1)!;
          _unit = m.group(2)!;
        }
      case 'at':
        _when = _When.at;
        final t = DateTime.tryParse('${s['at'] ?? ''}')?.toLocal();
        _at.text = t == null ? '${s['at'] ?? ''}' : '${t.year}-${_two(t.month)}-${_two(t.day)} ${_two(t.hour)}:${_two(t.minute)}';
      default:
        final expr = '${s['expr'] ?? ''}'.trim();
        _expr.text = expr;
        final m = RegExp(r'^(\d{1,2}) (\d{1,2}) \* \* (\*|1-5|[0-7])$').firstMatch(expr);
        final tz = '${s['tz'] ?? ''}';
        if (m == null || tz.isNotEmpty || int.parse(m.group(1)!) > 59 || int.parse(m.group(2)!) > 23) {
          _when = _When.cron;
        } else {
          _time.text = '${_two(int.parse(m.group(2)!))}:${_two(int.parse(m.group(1)!))}';
          final d = m.group(3)!;
          _when = d == '*' ? _When.daily : (d == '1-5' ? _When.weekdays : _When.weekly);
          if (_when == _When.weekly) _day = int.parse(d) % 7;
        }
    }
  }

  @override
  void dispose() {
    for (final c in [_name, _time, _every, _at, _expr, _text]) {
      c.dispose();
    }
    super.dispose();
  }

  /// HH:MM as (hour, minute); null when it is not one.
  (int, int)? _hm(String s) {
    final m = RegExp(r'^(\d{1,2})[:：](\d{2})$').firstMatch(s.trim());
    if (m == null) return null;
    final (h, mi) = (int.parse(m.group(1)!), int.parse(m.group(2)!));
    return h > 23 || mi > 59 ? null : (h, mi);
  }

  /// The schedule as the form says it, or why not.
  (Map<String, dynamic>?, String?) _schedule() {
    switch (_when) {
      case _When.daily || _When.weekdays || _When.weekly:
        final t = _hm(_time.text);
        if (t == null) return (null, '时间要写成 09:00 这样');
        final days = switch (_when) { _When.weekdays => '1-5', _When.weekly => '$_day', _ => '*' };
        return ({'kind': 'cron', 'expr': '${t.$2} ${t.$1} * * $days'}, null);
      case _When.every:
        final n = int.tryParse(_every.text.trim());
        if (n == null || n < 1) return (null, '间隔要写一个大于 0 的数');
        return ({'kind': 'every', 'every': '$n$_unit'}, null);
      case _When.at:
        final m = RegExp(r'^(\d{4})-(\d{1,2})-(\d{1,2})[ T](\d{1,2})[:：](\d{2})$').firstMatch(_at.text.trim());
        if (m == null) return (null, '时刻要写成 2026-12-12 15:00 这样');
        final v = [for (var i = 1; i <= 5; i++) int.parse(m.group(i)!)];
        final t = DateTime(v[0], v[1], v[2], v[3], v[4]);
        if (t.month != v[1] || t.day != v[2] || v[3] > 23 || v[4] > 59) return (null, '没有这个时刻');
        return ({'kind': 'at', 'at': '${v[0]}-${_two(v[1])}-${_two(v[2])}T${_two(v[3])}:${_two(v[4])}'}, null);
      case _When.cron:
        final expr = _expr.text.trim().split(RegExp(r'\s+')).join(' ');
        if (expr.split(' ').length != 5) return (null, 'cron 表达式要写 5 段：分 时 日 月 星期');
        final tz = widget.job?.schedule['tz'];
        return ({'kind': 'cron', 'expr': expr, if (tz is String && tz.isNotEmpty) 'tz': tz}, null);
    }
  }

  void _save() {
    final (schedule, why) = _schedule();
    final text = _text.text.trim();
    final error = why ??
        (text.isEmpty ? (_command ? '命令要写' : '送什么话要写') : null) ??
        (text.contains('\n') ? '只能写一行' : null) ??
        (_name.text.trim().characters.length > 40 ? '名字最多 40 个字' : null);
    if (error != null) return setState(() => _error = error);
    final old = widget.job;
    final keep = old != null && old.isCommand ? old.payload : const <String, dynamic>{};
    // The same command text: what runs stays exactly as it was (argv stays argv). A change approves nothing.
    final same = old != null && old.isCommand && _command && text == old.command.trim();
    final payload = same
        ? old.payload
        : _command
            ? (<String, dynamic>{...keep, 'kind': 'command', 'command': text}..remove('argv'))
            : <String, dynamic>{'kind': 'agentTurn', 'message': text};
    final id = old?.id ?? cronIdFor(_name.text, widget.taken);
    Navigator.of(context).pop(<String, dynamic>{
      ...?old?.definition,
      'id': id,
      'name': _name.text.trim(),
      'enabled': old?.enabled ?? true,
      'schedule': schedule,
      'payload': payload,
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    InputDecoration label(String l, [String? hint]) => InputDecoration(labelText: l, hintText: hint);
    Widget gap() => const SizedBox(height: 12);
    final timeField = TextField(key: const Key('cron-time'), controller: _time, decoration: label('几点', '09:00'));
    return AlertDialog(
      key: const Key('cron-dialog'),
      title: Text(widget.job == null ? '加一条定时任务' : '改定时任务'),
      content: SizedBox(
        width: 420,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            TextField(key: const Key('cron-name'), controller: _name, autofocus: widget.job == null, decoration: label('名字', '比如：看日志')),
            gap(),
            t.eink
                ? _paperPick(context, const Key('cron-kind'), '什么时候', _when, _whenWords, (v) => setState(() => _when = v))
                : DropdownButtonFormField<_When>(
              key: const Key('cron-kind'),
              initialValue: _when,
              decoration: label('什么时候'),
              items: [for (final e in _whenWords.entries) DropdownMenuItem(value: e.key, child: Text(e.value))],
              onChanged: (v) => setState(() => _when = v ?? _when),
            ),
            gap(),
            ...switch (_when) {
              _When.daily || _When.weekdays => [timeField],
              _When.weekly => [
                  t.eink
                      ? _paperPick(context, const Key('cron-day'), '星期几', _day, {for (final d in [1, 2, 3, 4, 5, 6, 0]) d: _days[d]},
                          (v) => setState(() => _day = v))
                      : DropdownButtonFormField<int>(
                    key: const Key('cron-day'),
                    initialValue: _day,
                    decoration: label('星期几'),
                    items: [for (final d in [1, 2, 3, 4, 5, 6, 0]) DropdownMenuItem(value: d, child: Text(_days[d]))],
                    onChanged: (v) => setState(() => _day = v ?? _day),
                  ),
                  gap(),
                  timeField,
                ],
              _When.every => [
                  Row(children: [
                    Expanded(
                        child: TextField(
                            key: const Key('cron-every'), controller: _every, keyboardType: TextInputType.number, decoration: label('每隔'))),
                    const SizedBox(width: 12),
                    Expanded(
                      child: t.eink
                          ? _paperPick(context, const Key('cron-unit'), '单位', _unit, _units, (v) => setState(() => _unit = v))
                          : DropdownButtonFormField<String>(
                        key: const Key('cron-unit'),
                        initialValue: _unit,
                        decoration: label('单位'),
                        items: [for (final e in _units.entries) DropdownMenuItem(value: e.key, child: Text(e.value))],
                        onChanged: (v) => setState(() => _unit = v ?? _unit),
                      ),
                    ),
                  ]),
                ],
              _When.at => [TextField(key: const Key('cron-at'), controller: _at, decoration: label('哪天几点', '2026-12-12 15:00'))],
              _When.cron => [TextField(key: const Key('cron-expr'), controller: _expr, decoration: label('cron 表达式', '0 9 * * 1-5'))],
            },
            gap(),
            t.eink
                ? _paperPick(context, const Key('cron-what'), '做什么', _command, const {false: '给 Host 送一句话', true: '跑一条命令'},
                    (v) => setState(() => _command = v))
                : DropdownButtonFormField<bool>(
              key: const Key('cron-what'),
              initialValue: _command,
              decoration: label('做什么'),
              items: const [
                DropdownMenuItem(value: false, child: Text('给 Host 送一句话')),
                DropdownMenuItem(value: true, child: Text('跑一条命令')),
              ],
              onChanged: (v) => setState(() => _command = v ?? _command),
            ),
            gap(),
            TextField(
              key: const Key('cron-text'),
              controller: _text,
              decoration: label(_command ? '命令' : '送什么话', _command ? '在 Host 目录里跑，比如 ./backup.sh' : '比如：看看昨天的日志'),
            ),
            if (_command)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text('出错了才叫醒 Host，不花它的额度', style: TextStyle(color: t.muted)),
              ),
            if (_error case final e?)
              Padding(padding: const EdgeInsets.only(top: 8), child: alertText(context, e, key: const Key('cron-error'))),
          ]),
        ),
      ),
      actions: [
        if (widget.job != null)
          TextButton(key: const Key('cron-delete'), onPressed: () => Navigator.of(context).pop(CronJobDialog.delete), child: const Text('删掉')),
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('取消')),
        TextButton(key: const Key('cron-save'), onPressed: _save, child: const Text('确定')),
      ],
    );
  }
}

/// A pick-one field in Paper. Material's dropdown fades its menu in and has no setting for it, and in Paper a menu is
/// simply there (SF-261213-15), so Paper gets the app's own dropdown (it opens through showRappMenu) under the same
/// label. The other themes keep Material's.
Widget _paperPick<T>(BuildContext context, Key key, String label, T value, Map<T, String> items, ValueChanged<T> onChanged) {
  final t = RappTokens.of(context);
  return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
    Text(label, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
    const SizedBox(height: 4),
    RappDropdown<T>(
      key: key,
      label: Text(items[value] ?? ''),
      current: value,
      items: [for (final e in items.entries) RappMenuItem<T>(value: e.key, label: e.value)],
      onSelected: onChanged,
      expand: true,
    ),
  ]);
}
