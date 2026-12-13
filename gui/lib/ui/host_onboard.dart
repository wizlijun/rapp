// 上岗 (Host settings spec §5): three steps — what the Host is called, where it works, then putting it to work with
// `host_init` on its device. A dialog on a wide screen, a page on a phone or a tablet held upright.
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../host_profile_model.dart';
import '../host_settings_model.dart';
import 'host_avatar.dart';
import 'host_settings_page.dart';
import 'step_slider.dart';
import 'tokens.dart';
import 'alert_marks.dart';
import 'popup_motion.dart';

const onboardDoesText = 'rApp 会：建目录和 8 个说明文件、装 Host 的技能、打开 Host 组件、开出它的终端';
const noHarnessText = hostNoToolText;

/// What the settings page says when it opens right after 上岗.
const onboardDoneText = '上岗了，Host 正在启动';

const _titles = ['它叫什么', '在哪儿上岗', '上岗'];

/// The steps of `host_init` in words.
const _stepNames = {
  'dir': '建目录',
  'config': '写 rapp-host.json 和档案',
  'docs': '写 8 个说明文件',
  'skills': '装 Host 的技能',
  'component': '打开 Host 组件、开出它的终端',
};

/// Whether `host_init` put the Host to work: its `ok`, else (the hub leaves `ok` out) every step it reports done.
bool hostInitOk(Map r) => switch (r['ok']) {
      final bool ok => ok,
      _ => switch (r['steps']) {
          final List s => s.isNotEmpty && s.every((x) => x is Map && x['ok'] == true),
          _ => false,
        },
    };

/// Puts a Host to work on device [deviceId]; true when it is at work. A dialog on a computer-sized screen (from width
/// [hostWideAt], the phone shell off), else a whole page: phones, tablets held upright, and the phone shell anywhere.
Future<bool> openHostOnboard(BuildContext context, String deviceId) async {
  final size = MediaQuery.sizeOf(context);
  final phone = HostSettingsScope.maybeOf(context)?.phoneForm ?? false;
  final bool? ok;
  if (size.width >= hostWideAt && !phone) {
    ok = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      barrierDismissible: false,
      builder: (_) => Dialog(
        clipBehavior: Clip.antiAlias,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: 600, maxHeight: size.height - 96),
          child: HostOnboard(deviceId),
        ),
      ),
    );
  } else {
    ok = await Navigator.of(context).push<bool>(MaterialPageRoute(
      builder: (ctx) => Scaffold(
        backgroundColor: RappTokens.of(ctx).bg,
        body: SafeArea(child: HostOnboard(deviceId, page: true)),
      ),
    ));
  }
  return ok == true;
}

/// The three steps; pops true once the Host is at work.
class HostOnboard extends StatefulWidget {
  const HostOnboard(this.deviceId, {super.key, this.page = false});
  final String deviceId;

  /// A whole page (the buttons at the bottom), not a dialog.
  final bool page;

  @override
  State<HostOnboard> createState() => _HostOnboardState();
}

class _HostOnboardState extends State<HostOnboard> {
  HostSettingsLink? _link;
  final _name = TextEditingController(text: 'Host');
  final _call = TextEditingController();
  final _dir = TextEditingController();
  final _since = TextEditingController(text: hostToday());

  /// 第 1 版's note; empty by default.
  final _note = TextEditingController();
  Uint8List? _avatar;
  String? _avatarProblem;
  int _step = 0;

  /// What `host_get` said; null before it answered or when it failed ([_getProblem]).
  Map<String, dynamic>? _got;
  String? _getProblem;
  String? _harness;

  /// What was wrong with the program last named under 其他….
  String? _programProblem;
  int _frequency = 2;

  bool _running = false;

  /// The last `host_init`'s steps; null before the first.
  List<Map>? _steps;

  /// What went wrong outside the steps.
  String? _failure;

  /// The Host is at work but something after it (the frequency) was not done: the button leaves.
  bool _atWork = false;

  String get _id => widget.deviceId;

  @override
  void initState() {
    super.initState();
    _name.addListener(_redraw);
    _dir.addListener(_redraw);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_link != null) return;
    final link = _link = HostSettingsScope.maybeOf(context);
    // The call the owner gave last: one not told every Host yet, else how a Host already seen calls them.
    _call.text = link?.lastCall ?? HostProfilesScope.maybeOf(context)?.anyCall ?? '';
    if (link != null) _load(link);
  }

  @override
  void dispose() {
    for (final c in [_name, _call, _dir, _since, _note]) {
      c.dispose();
    }
    super.dispose();
  }

  void _redraw() {
    if (mounted) setState(() {});
  }

  Future<void> _load(HostSettingsLink link) async {
    try {
      final got = await link.hostGet(_id);
      if (!mounted) return;
      final tools = _harnesses(got);
      setState(() {
        _got = got;
        // The device's Host directory: the one in use, else the default `<data>/agent/<设备号>`.
        _dir.text = '${got['dir'] ?? ''}';
        _harness = tools.firstOrNull;
      });
    } catch (e) {
      final s = '$e';
      if (mounted) setState(() => _getProblem = s == 'old version' || s.contains('unknown') ? hostOldText : '读不到这台设备：$s');
    }
  }

  static List<String> _harnesses(Map? got) => [for (final t in hostToolChoices(got)) t.program];

  Future<void> _other() async {
    final p = await askHostProgram(context);
    if (p == null || !mounted) return;
    setState(() => hostProgramOk(p) ? (_harness = p, _programProblem = null) : _programProblem = hostProgramText);
  }

  bool get _canNext => switch (_step) {
        0 => _name.text.trim().isNotEmpty,
        _ => _got != null && _harness != null && _dir.text.trim().isNotEmpty,
      };

  bool get _failed => !_running && !_atWork && (_failure != null || (_steps?.any((s) => s['ok'] != true) ?? false));

  Future<void> _pickAvatar() async {
    try {
      final b = await _link!.pickAvatar();
      if (b != null && mounted) setState(() => (_avatar = b, _avatarProblem = null));
    } catch (e) {
      if (mounted) setState(() => _avatarProblem = e is FormatException ? e.message : '$e');
    }
  }

  Future<void> _go() async {
    final link = _link;
    if (link == null || _running) return;
    setState(() => (_running = true, _steps = null, _failure = null));
    final call = _call.text.trim();
    List<Map>? steps;
    String? failure;
    var ok = false;
    try {
      final r = await link.hostInit(_id, {
        'dir': _dir.text.trim(),
        'harness': _harness,
        'name': _name.text.trim(),
        'since': _since.text.trim(),
        if (call.isNotEmpty) 'call': call,
        'note': _note.text.trim(),
        if (_avatar case final a?) 'avatar': base64Encode(a),
      });
      steps = [for (final s in (r['steps'] as List? ?? const [])) if (s is Map) s];
      ok = hostInitOk(r);
      if (!ok && steps.every((s) => s['ok'] == true)) failure = '没上成：${r['error'] ?? '设备没说为什么'}';
      if (ok) {
        // The call given is the default of the next 上岗, on every device.
        link.noteCall(call);
        failure = await _setFrequency(link);
      }
    } catch (e) {
      failure = '没上成：$e';
    }
    if (!mounted) return;
    if (ok && failure == null) {
      Navigator.of(context).pop(true);
      return;
    }
    setState(() => (_running = false, _steps = steps, _failure = failure, _atWork = ok));
  }

  /// The frequency chosen in step 2, into the new rapp-host.json; why not, in words.
  Future<String?> _setFrequency(HostSettingsLink link) async {
    final want = frequencyStops.values[_frequency];
    try {
      final got = await link.hostGet(_id);
      final cfg = got['config'];
      if (cfg is! Map || (cfg['every_minutes'] ?? 15) == want) return null;
      final r = await link.hostSet(_id, {
        'rev': got['rev'],
        'set': {'every_minutes': want},
      });
      if (r['error'] == 'stale') return '巡检频率没写成：rapp-host.json 刚被改过，到设置页再调';
      return null;
    } catch (e) {
      return '巡检频率没写成：$e，到设置页再调';
    }
  }

  void _close(bool ok) => Navigator.of(context).pop(ok);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final body = SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(24, 8, 24, 16),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(_titles[_step], style: base.copyWith(color: t.text, fontWeight: FontWeight.w600)),
        const SizedBox(height: 16),
        ...switch (_step) {
          0 => _who(context),
          1 => _where(context),
          _ => _start(context),
        },
      ]),
    );
    final content = Column(mainAxisSize: widget.page ? MainAxisSize.max : MainAxisSize.min, children: [
      _head(context),
      Flexible(fit: widget.page ? FlexFit.tight : FlexFit.loose, child: body),
      Divider(height: t.stroke, color: t.line),
      _foot(context),
    ]);
    return PopScope(
      canPop: !_running,
      child: widget.page
          ? Center(child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 640), child: content))
          : content,
    );
  }

  Widget _head(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 12, 8, 4),
      child: Row(children: [
        Expanded(child: Text('让 Host 上岗', style: base.copyWith(color: t.text))),
        Text('${_step + 1} / 3', style: base.copyWith(color: t.muted, fontFamily: 'monospace')),
        IconButton(
          key: const Key('onboard-close'),
          tooltip: '关掉',
          onPressed: _running ? null : () => _close(_atWork),
          icon: const Icon(Icons.close),
        ),
      ]),
    );
  }

  Widget _foot(BuildContext context) {
    final Widget main;
    if (_step < 2) {
      main = FilledButton(
        key: const Key('onboard-next'),
        onPressed: _canNext ? () => setState(() => _step++) : null,
        child: const Text('下一步'),
      );
    } else if (_atWork) {
      main = FilledButton(key: const Key('onboard-done'), onPressed: () => _close(true), child: const Text('去设置页 ›'));
    } else if (_failed) {
      main = FilledButton(key: const Key('onboard-retry'), onPressed: _go, child: const Text('再试一次'));
    } else {
      main = FilledButton(
        key: const Key('onboard-go'),
        onPressed: _running || _since.text.trim().isEmpty ? null : _go,
        child: Text(_running ? '上岗中' : '上岗 ›'),
      );
    }
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 24, 12),
      child: Row(children: [
        if (_step > 0 && !_running && !_atWork)
          TextButton(key: const Key('onboard-back'), onPressed: () => setState(() => _step--), child: const Text('上一步')),
        const Spacer(),
        main,
      ]),
    );
  }

  List<Widget> _who(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final canPick = _link?.canPickAvatar ?? false;
    final avatar = HostAvatar(name: _name.text.trim(), id: _id, bytes: _avatar, size: 78);
    return [
      Row(children: [
        canPick
            ? InkWell(key: const Key('onboard-avatar'), customBorder: const CircleBorder(), onTap: _pickAvatar, child: avatar)
            : avatar,
        const SizedBox(width: 16),
        Expanded(
          child: Text(
            _avatarProblem ?? (canPick ? '点头像换一张图片，不换就用这个' : '上岗后可以在设置页换头像'),
            style: base.copyWith(color: _avatarProblem == null ? t.muted : t.warn),
          ),
        ),
      ]),
      const SizedBox(height: 20),
      _field(context, 'onboard-name', '名字', _name, max: 40),
      const SizedBox(height: 16),
      _field(context, 'onboard-call', '它叫你', _call, max: 20, hint: '空着就叫你东家'),
    ];
  }

  List<Widget> _where(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final found = _harnesses(_got);
    final tools = [...found, if (_harness case final h? when !found.contains(h)) h];
    return [
      _field(context, 'onboard-dir', 'Host 目录', _dir),
      const SizedBox(height: 16),
      Text('AI 工具', style: base.copyWith(color: t.muted)),
      const SizedBox(height: 8),
      if (_getProblem case final p?)
        alertText(context, p, style: base)
      else if (_got == null)
        Text('正在读这台设备…', style: base.copyWith(color: t.muted))
      else ...[
        if (tools.isEmpty) ...[alertText(context, noHarnessText, style: base), const SizedBox(height: 8)],
        Wrap(spacing: 8, runSpacing: 8, children: [
          for (final h in tools)
            ChoiceChip(
              key: Key('onboard-tool-$h'),
              chipAnimationStyle: chipMotion(context),
              label: Text(hostToolName(h, _got), style: base),
              selected: _harness == h,
              onSelected: (_) => setState(() => _harness = h),
            ),
          if (hostOtherOk(_got))
            ChoiceChip(
              key: const Key('onboard-tool-other'),
              chipAnimationStyle: chipMotion(context),
              label: Text(hostOtherTool, style: base),
              selected: false,
              onSelected: (_) => _other(),
            ),
        ]),
        if (_programProblem case final p?)
          Padding(padding: const EdgeInsets.only(top: 8), child: alertText(context, p, style: base))
        else if (_harness case final h? when hostToolOwn(h, _got))
          Padding(padding: const EdgeInsets.only(top: 8), child: Text(hostAgentsMdText, style: base.copyWith(color: t.muted))),
      ],
      const SizedBox(height: 16),
      StepSlider(
        label: '巡检频率',
        en: 'FREQUENCY',
        index: _frequency,
        word: frequencyStops.words[_frequency],
        onChanged: (i) => setState(() => _frequency = i),
      ),
      const SizedBox(height: 8),
      Text('其余照默认，上岗后在设置页调', style: base.copyWith(color: t.muted)),
    ];
  }

  List<Widget> _start(BuildContext context) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final steps = _steps;
    return [
      _field(context, 'onboard-since', '入职', _since, max: 10, hint: '年-月-日', enabled: !_running && !_atWork),
      const SizedBox(height: 16),
      Row(children: [
        SizedBox(width: 96, child: Text('版本', style: base.copyWith(color: t.muted))),
        Text('第 1 版', style: base.copyWith(color: t.text)),
      ]),
      const SizedBox(height: 8),
      _field(context, 'onboard-note', '备注', _note, max: 60, hint: '可以不写', enabled: !_running && !_atWork),
      const SizedBox(height: 16),
      Text(onboardDoesText, style: base.copyWith(color: t.text)),
      if (steps != null && steps.isNotEmpty) ...[
        const SizedBox(height: 16),
        for (final s in steps) _stepRow(context, s),
      ],
      if (_failure case final f?) ...[
        const SizedBox(height: 8),
        alertText(context, f, style: base),
      ],
    ];
  }

  Widget _stepRow(BuildContext context, Map s) {
    final t = RappTokens.of(context);
    final base = _base(context);
    final ok = s['ok'] == true;
    final name = _stepNames[s['step']] ?? '${s['step']}';
    final more = ok ? s['note'] : s['why'];
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SizedBox(width: 28, child: Text(ok ? '✓' : '✗', style: base.copyWith(color: ok ? t.on : t.danger))),
        Expanded(
          child: Text(more == null ? name : '$name：$more', style: base.copyWith(color: ok ? t.text : t.danger)),
        ),
      ]),
    );
  }

  Widget _field(BuildContext context, String key, String label, TextEditingController c,
      {int? max, String? hint, bool enabled = true}) {
    final base = _base(context);
    return TextField(
      key: Key(key),
      controller: c,
      enabled: enabled,
      style: base,
      inputFormatters: [if (max != null) LengthLimitingTextInputFormatter(max)],
      decoration: InputDecoration(
        labelText: label,
        hintText: hint,
        floatingLabelBehavior: FloatingLabelBehavior.always,
      ),
    );
  }
}

TextStyle _base(BuildContext context) => Theme.of(context).textTheme.bodyLarge ?? const TextStyle(fontSize: 15);
