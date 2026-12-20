part of 'host_settings_page.dart';

// Host settings 「岗位」, the second row (host roles and maze spec §11): 「职责」 on the left (project manager, gardener;
// written to the center service at once, through the same [ProjectPms] as the 项目经理 line in 项目), 「迷宫」 on the right
// (quota, nap, dream window; in the page's draft, written with 「写入」), and under it the status line from
// `host_get.maze`. Only the page's own controls (Host settings spec §3.4).

/// What 「职责」 needs from the app: the managers and the gardener, the projects' names, what a device is called.
class HostRoles {
  const HostRoles({required this.pms, required this.projectNames, required this.info});
  final ProjectPms pms;

  /// Project id → its name.
  final Map<String, String> Function() projectNames;
  final PmDevice Function(String id) info;
}

/// Whether device [id] has a role: it manages a project, or it is the gardener.
bool hostHasRole(ProjectPms pms, String id) => pms.projectsOf(id).isNotEmpty || pms.gardener == id;

/// 「职责」: 项目经理 (the projects it manages, picked) and 畅想家 (one per key), two switches.
class HostRolesBlock extends StatefulWidget {
  const HostRolesBlock({
    super.key,
    required this.deviceId,
    required this.pms,
    required this.projectNames,
    required this.info,
    this.editable = true,
  });
  final String deviceId;
  final ProjectPms pms;
  final Map<String, String> projectNames;
  final PmDevice Function(String id) info;
  final bool editable;

  @override
  State<HostRolesBlock> createState() => _HostRolesBlockState();
}

class _HostRolesBlockState extends State<HostRolesBlock> {
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    widget.pms.addListener(_redraw);
    unawaited(widget.pms.refreshSoon());
  }

  @override
  void didUpdateWidget(HostRolesBlock old) {
    super.didUpdateWidget(old);
    if (old.pms != widget.pms) {
      old.pms.removeListener(_redraw);
      widget.pms.addListener(_redraw);
    }
  }

  @override
  void dispose() {
    widget.pms.removeListener(_redraw);
    super.dispose();
  }

  void _redraw() {
    if (mounted) setState(() {});
  }

  String _who(String id) {
    final d = widget.info(id);
    return d.host ?? 'Host';
  }

  /// Runs the writes [f] one at a time; a refusal or a failure is said, the switches show what was written.
  Future<void> _run(Future<void> Function() f) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await f();
    } on PmFailed catch (e) {
      if (mounted) sayBar(ScaffoldMessenger.maybeOf(context), e.words);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// The projects to manage, those it has ticked; null when cancelled.
  Future<Set<String>?> _pick(Set<String> mine) => showDialog<Set<String>>(
    context: context,
    animationStyle: popupMotion(context),
    builder: (_) =>
        _PmProjectsDialog(names: widget.projectNames, picked: mine, pmOf: widget.pms.pmOf, info: widget.info, self: widget.deviceId),
  );

  Future<void> _pm(bool on) async {
    final w = context.uiAWords;
    final mine = widget.pms.projectsOf(widget.deviceId);
    // No project to pick: no empty picker, and the switch stays off.
    if (on && widget.projectNames.isEmpty) {
      sayBar(ScaffoldMessenger.maybeOf(context), w.hostRolePmNoProjects);
      return;
    }
    if (!on) {
      if (mine.isEmpty) return;
      if (!await confirmQuit(context, w.hostRolePmOffConfirm(mine.length), ok: w.hostSettingsOk) || !mounted) return;
      return _run(() async {
        for (final p in mine) {
          await widget.pms.set(p, null);
        }
      });
    }
    await _editProjects();
  }

  /// Picks the projects: the new ones get this device, the ones taken off lose it; only those are written. A project
  /// the picker does not show (deleted) keeps the manager it has. One another Host manages moves here after a question
  /// that names whose it was.
  Future<void> _editProjects() async {
    final w = context.uiAWords;
    final mine = widget.pms.projectsOf(widget.deviceId);
    final shown = widget.projectNames.keys.toSet();
    final picked = await _pick(mine);
    if (picked == null || !mounted) return;
    final want = {...picked.intersection(shown), ...mine.difference(shown)};
    final add = want.difference(mine), drop = mine.difference(want);
    if (add.isEmpty && drop.isEmpty) return;
    final taken = [
      for (final p in add)
        if (widget.pms.pmOf(p) case final o? when o != widget.deviceId)
          w.hostRolePmMoveItem(widget.projectNames[p] ?? p, _who(o), widget.info(o).name),
    ];
    if (taken.isNotEmpty) {
      final question = w.hostRolePmMoveConfirm(taken.join(rootNow.hostSettingsListComma));
      if (!await confirmQuit(context, question, ok: w.hostSettingsOk) || !mounted) return;
    }
    await _run(() async {
      for (final p in add) {
        await widget.pms.set(p, widget.deviceId);
      }
      for (final p in drop) {
        await widget.pms.set(p, null);
      }
    });
  }

  Future<void> _gardener(bool on) async {
    final w = context.uiAWords;
    if (!on) return _run(() => widget.pms.setGardener(null));
    final now = widget.pms.gardener;
    if (now != null && now != widget.deviceId) {
      final question = w.hostRoleSwitchConfirm(_who(now), widget.info(now).name);
      if (!await confirmQuit(context, question, ok: w.hostSettingsOk) || !mounted) return;
    }
    await _run(() => widget.pms.setGardener(widget.deviceId));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final m = widget.pms;
    final blocked = m.blocked;
    final ok = widget.editable && blocked == null && m.loaded && !_busy;
    final mine = m.projectsOf(widget.deviceId);
    final names = [for (final p in mine) widget.projectNames[p] ?? p]..sort();
    final g = m.gardener;
    final elsewhere = g != null && g != widget.deviceId;
    final muted = _base(context).copyWith(color: t.muted);
    return Column(
      key: const Key('host-roles'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Head(w.hostRolesHead, 'ROLES'),
        _SwitchRow(
          'role-pm',
          w.hostRolePm,
          names.isNotEmpty ? '' : (widget.projectNames.isEmpty ? w.hostRolePmNoProjects : w.hostRolePmNone),
          mine.isNotEmpty,
          ok ? _pm : null,
        ),
        if (mine.isNotEmpty)
          _ListRow(
            id: 'role-pm-projects',
            label: w.hostRolePmPick,
            value: names.join(rootNow.hostSettingsListComma),
            onTap: ok ? _editProjects : null,
          ),
        _SwitchRow('role-gardener', w.hostRoleGardener, '', g == widget.deviceId, ok ? _gardener : null),
        if (elsewhere) Text(w.hostRoleGardenerNow(_who(g), widget.info(g).name), key: const Key('role-gardener-now'), style: muted),
        const SizedBox(height: 8),
        Text(
          blocked != null ? pmBlockWords(blocked) : w.hostRolesPlainNote,
          key: const Key('host-roles-note'),
          style: muted.copyWith(color: blocked != null ? t.warn : t.muted),
        ),
      ],
    );
  }
}

/// Ticks the projects a Host manages; a project another Host manages says whose it is.
class _PmProjectsDialog extends StatefulWidget {
  const _PmProjectsDialog({required this.names, required this.picked, required this.pmOf, required this.info, required this.self});
  final Map<String, String> names;
  final Set<String> picked;
  final String? Function(String project) pmOf;
  final PmDevice Function(String id) info;
  final String self;

  @override
  State<_PmProjectsDialog> createState() => _PmProjectsDialogState();
}

class _PmProjectsDialogState extends State<_PmProjectsDialog> {
  late final Set<String> _picked = {...widget.picked};

  @override
  Widget build(BuildContext context) {
    final w = context.uiAWords;
    final ids = widget.names.keys.toList()..sort((a, b) => widget.names[a]!.compareTo(widget.names[b]!));
    return AlertDialog(
      title: Text(w.hostRolePmPick),
      content: SizedBox(
        width: 360,
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final p in ids)
              CheckboxListTile(
                key: Key('role-pm-pick-$p'),
                value: _picked.contains(p),
                title: Text(widget.names[p]!),
                subtitle: switch (widget.pmOf(p)) {
                  final o? when o != widget.self => Text(widget.info(o).host ?? widget.info(o).name),
                  _ => null,
                },
                onChanged: (v) => setState(() => v == true ? _picked.add(p) : _picked.remove(p)),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(key: const Key('role-pm-pick-cancel'), onPressed: () => Navigator.pop(context), child: Text(context.commonWords.cancel)),
        TextButton(key: const Key('role-pm-pick-ok'), onPressed: () => Navigator.pop(context, _picked), child: Text(w.hostSettingsOk)),
      ],
    );
  }
}

/// [n] tokens, short: 7.4M, 24.8M, 950K.
String mazeTokens(num n) {
  String one(double v, String unit) {
    final s = v.toStringAsFixed(1);
    return '${s.endsWith('.0') ? s.substring(0, s.length - 2) : s}$unit';
  }

  if (n >= 1e9) return one(n / 1e9, 'B');
  if (n >= 1e6) return one(n / 1e6, 'M');
  if (n >= 1e3) return one(n / 1e3, 'K');
  return '${n.round()}';
}

/// 「迷宫」: the quota (five stops, off first), the nap switch, the dream window; a plain Host's greyed, with why. [maze]:
/// what `host_get` said of it (an older service says nothing: no status line).
class HostMazeBlock extends StatefulWidget {
  const HostMazeBlock({super.key, required this.d, this.maze, required this.hasRole, this.editable = true, this.why});
  final HostSettingsDraft d;
  final Map? maze;
  final bool hasRole;
  final bool editable;

  /// Why the block cannot be changed now (an older service, the center service not read); null: a plain Host's
  /// 「担任项目经理或畅想家后才能进迷宫」 when it has no role.
  final String? why;

  @override
  State<HostMazeBlock> createState() => _HostMazeBlockState();
}

class _HostMazeBlockState extends State<HostMazeBlock> {
  bool _open = false;

  String? _status(BuildContext context, Map maze) {
    final w = context.uiAWords;
    switch (maze['phase']) {
      case 'nap':
        return w.hostMazeInNap;
      case 'dream':
        return w.hostMazeInDream;
    }
    final awake = maze['awake'];
    if (awake is Map) {
      final code = awake['code'];
      final why = serviceWord(context.serviceWords, code is String ? code : null, argsOf(awake['args'])) ?? '${awake['say'] ?? ''}';
      return w.hostMazeAwake(why);
    }
    return w.hostMazeCanEnter;
  }

  List<String> _details(BuildContext context, Map maze) {
    final w = context.uiAWords;
    final out = <String>[];
    if (maze['checks'] case final Map c) {
      final head = c['headroom'];
      final sub = c['sub_left'];
      final terms = c['busy_terms'];
      out.add(
        w.hostMazeDetailsChecks(
          head is num ? '${head.round()}' : '—',
          sub is num ? '${sub.round()}%' : '—',
          terms is num ? terms.toInt() : 0,
        ),
      );
    }
    if (maze['budget'] case final Map b when b['maze'] is num && b['daily'] is num) {
      final share = b['share'];
      final (maze_, daily, pct) = (mazeTokens(b['maze'] as num), mazeTokens(b['daily'] as num), share is num ? share.toInt() : 0);
      // A daytime nap is not 「今晚」.
      out.add(maze['phase'] == 'nap' ? w.hostMazeDetailsBudgetShare(maze_, daily, pct) : w.hostMazeDetailsBudget(maze_, daily, pct));
    }
    // What is left of today's quota: the numbers when the service gives them, else only whether there is some.
    if (maze['budget'] case final Map b when b['maze'] is num && b['used'] is num) {
      final used = b['used'] as num;
      out.add(w.hostMazeDetailsLeft(mazeTokens(math.max(0, (b['maze'] as num) - used)), mazeTokens(used)));
    } else if (maze['checks'] case final Map c when c['quota_left'] is bool) {
      out.add(c['quota_left'] == true ? w.hostMazeDetailsLeftYes : w.hostMazeDetailsLeftNo);
    }
    if (maze['sleep'] case final Map s when s['asleep'] is String && s['wake'] is String) {
      out.add(w.hostMazeDetailsSleep(s['asleep'] as String, s['wake'] as String));
    } else if (maze.containsKey('sleep')) {
      out.add(w.hostMazeDetailsNoSleep);
    }
    return out;
  }

  Future<void> _editDream() async {
    final d = widget.d;
    final got = await showDialog<({String start, String end, bool adapt})>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => _DreamDialog(d.dream),
    );
    if (got != null) d.dream = got;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final d = widget.d;
    final ok = widget.editable && widget.hasRole && widget.why == null;
    final note = widget.why ?? (widget.hasRole ? null : w.hostMazeLocked);
    final i = d.mazeShareIndex;
    final dream = d.dream;
    final muted = _base(context).copyWith(color: t.muted);
    final maze = widget.maze;
    final status = maze == null || !widget.hasRole ? null : _status(context, maze);
    return Column(
      key: const Key('host-maze'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Head(w.hostMazeHead, 'THE MAZE'),
        Opacity(
          key: const Key('maze-controls'),
          opacity: ok ? 1 : 0.45,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              StepSlider(
                label: w.hostMazeQuota,
                en: 'QUOTA',
                index: i,
                // The page's language (mazeStops.words is the app's, for words made outside a widget).
                word: mazeStops.values[i] == 0 ? w.hostMazeQuotaOff : w.hostMazeQuotaStop(mazeStops.values[i]),
                // 「30% of daily budget」 whole.
                wordWidth: 170,
                onChanged: ok ? (v) => d.mazeShareIndex = v : null,
              ),
              _SwitchRow('maze-nap', w.hostMazeNap, w.hostMazeNapDesc(d.napIdleMinutes), d.napOn, ok ? (v) => d.napOn = v : null),
              InkWell(
                key: const Key('host-row-maze-dream'),
                onTap: ok ? _editDream : null,
                borderRadius: BorderRadius.circular(t.r),
                child: SizedBox(
                  height: 52,
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          [w.hostMazeDream(dream.start, dream.end), if (dream.adapt) w.hostMazeDreamAuto].join(' · '),
                          key: const Key('host-row-maze-dream-value'),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: _base(context).copyWith(color: ok ? t.text : t.muted),
                        ),
                      ),
                      if (ok) Icon(Icons.chevron_right, color: t.muted, size: 20),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
        if (note != null) Text(note, key: const Key('maze-locked'), style: muted),
        if (status != null)
          InkWell(
            key: const Key('maze-status'),
            onTap: () => setState(() => _open = !_open),
            borderRadius: BorderRadius.circular(t.r),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Row(
                children: [
                  Expanded(child: Text(status, style: muted)),
                  Icon(_open ? Icons.expand_less : Icons.expand_more, color: t.muted, size: 20),
                ],
              ),
            ),
          ),
        if (status != null && _open) ...[
          Text(w.hostMazeStayAwake, style: _tag(context)),
          const SizedBox(height: 4),
          for (final line in _details(context, maze!))
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text(line, style: muted),
            ),
        ],
      ],
    );
  }
}

final _hhmm = RegExp(r'^([01]\d|2[0-3]):[0-5]\d$');

/// The dream window: two times (HH:MM) and 「跟着你的作息自动调」; null when cancelled.
class _DreamDialog extends StatefulWidget {
  const _DreamDialog(this.was);
  final ({String start, String end, bool adapt}) was;

  @override
  State<_DreamDialog> createState() => _DreamDialogState();
}

class _DreamDialogState extends State<_DreamDialog> {
  late final _start = TextEditingController(text: widget.was.start);
  late final _end = TextEditingController(text: widget.was.end);
  late bool _adapt = widget.was.adapt;

  @override
  void dispose() {
    _start.dispose();
    _end.dispose();
    super.dispose();
  }

  bool get _ok {
    final s = _start.text.trim(), e = _end.text.trim();
    return _hhmm.hasMatch(s) && _hhmm.hasMatch(e) && s != e;
  }

  @override
  Widget build(BuildContext context) {
    final w = context.uiAWords;
    Widget field(String key, String label, TextEditingController c) => TextField(
      key: Key(key),
      controller: c,
      keyboardType: TextInputType.datetime,
      decoration: InputDecoration(labelText: label, hintText: 'HH:MM'),
      onChanged: (_) => setState(() {}),
    );
    return AlertDialog(
      title: Text(w.hostMazeDreamTitle),
      content: SizedBox(
        width: 320,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Row(
              children: [
                Expanded(child: field('maze-dream-start', w.hostMazeDreamStart, _start)),
                const SizedBox(width: 16),
                Expanded(child: field('maze-dream-end', w.hostMazeDreamEnd, _end)),
              ],
            ),
            const SizedBox(height: 8),
            SwitchListTile(
              key: const Key('maze-dream-adapt'),
              contentPadding: EdgeInsets.zero,
              title: Text(w.hostMazeDreamAdapt),
              value: _adapt,
              onChanged: (v) => setState(() => _adapt = v),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(key: const Key('maze-dream-cancel'), onPressed: () => Navigator.pop(context), child: Text(context.commonWords.cancel)),
        TextButton(
          key: const Key('maze-dream-ok'),
          onPressed: _ok ? () => Navigator.pop(context, (start: _start.text.trim(), end: _end.text.trim(), adapt: _adapt)) : null,
          child: Text(w.hostSettingsOk),
        ),
      ],
    );
  }
}
