// 「需要你」: the top bar's count of what waits for the person (dropped sessions, dropped devices,
// terminals whose program asks) and the popover that lists all of it. A tap on a row goes there; the
// row's one button does its one thing, and ✕ ignores it until something new happens (needs-ignore spec). The only
// thing that may come looking for the person is 等你 (§0), so nothing here opens by itself. 「已忽略 N」 at the bottom
// holds what was ignored.
import 'package:flutter/material.dart';

import '../ai_usage_model.dart' show aiProviderName;
import '../load_model.dart';
import 'components_page.dart' show componentsRoute, componentsSourceOf;
import 'controls.dart';
import 'corner_popover.dart';
import 'lamp.dart';
import 'load_row.dart' show showLoadDetail;
import 'main_state.dart';
import 'other_fold.dart';
import 'tokens.dart';

class NeedsYouAnchor extends StatefulWidget {
  const NeedsYouAnchor({super.key, required this.state});

  final MainState state;

  @override
  State<NeedsYouAnchor> createState() => _NeedsYouAnchorState();
}

class _NeedsYouAnchorState extends State<NeedsYouAnchor> {
  MainState get _s => widget.state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: _s,
      builder: (context, _) {
        final needs = _s.scopedNeeds;
        // In a project or 自由区 with nothing waiting there, the bar stays calm: no button.
        if (_s.scope.filters && needs.isEmpty) return const SizedBox.shrink();
        return CornerPopover(
          open: _s.corner == Corner.needs,
          onClose: _s.closeCorner,
          scrimKey: const Key('needs-scrim'),
          popover: _NeedsList(state: _s),
          child: _button(t, needs),
        );
      },
    );
  }

  Widget _button(RappTokens t, List<NeedItem> needs) {
    final n = needs.length;
    final sessions = needs.any((x) => x.kind == NeedKind.session);
    final terms = needs.any((x) => x.kind == NeedKind.terminal || x.kind == NeedKind.app);
    final lamp = sessions
        ? Lamp.disconnected
        : (terms ? Lamp.waiting : (n > 0 ? Lamp.offline : Lamp.active));
    final open = _s.corner == Corner.needs;
    final radius = BorderRadius.circular(t.r);
    final back = n == 0 ? null : rowBackdrop(lamp, t);
    final border = open ? t.text : (sessions || terms ? t.accent : (n > 0 ? t.line : Colors.transparent));
    return Semantics(
      button: true,
      selected: open,
      label: n == 0 ? '需要你：没有' : '需要你：$n 件',
      excludeSemantics: true,
      onTap: () => _s.toggleCorner(Corner.needs),
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          key: const Key('needs-you'),
          onTap: () => _s.toggleCorner(Corner.needs),
          borderRadius: radius,
          child: Container(
            width: 48, // fixed: the bar reserves exactly this; a long count scales down instead of growing
            constraints: const BoxConstraints(minHeight: 48),
            decoration: BoxDecoration(borderRadius: radius, border: Border.all(color: border)),
            child: ClipRRect(
              borderRadius: radius,
              child: DecoratedBox(
                decoration: back ?? const BoxDecoration(),
                child: Container(
                  constraints: const BoxConstraints(minHeight: 46),
                  padding: const EdgeInsets.symmetric(horizontal: 4),
                  alignment: Alignment.center,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      StatusLamp(lamp),
                      if (n > 0) ...[
                        const SizedBox(width: 6),
                        Flexible(
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            child: Text(
                              '$n',
                              key: const Key('needs-count'),
                              style: TextStyle(
                                fontFamily: t.mono,
                                fontFamilyFallback: t.monoFallback,
                                fontWeight: FontWeight.w600,
                                color: t.text,
                              ),
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _NeedsList extends StatelessWidget {
  const _NeedsList({required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final needs = state.scopedNeeds;
    final outside = state.outsideNeeds;
    final quiet = state.quietNeeds;
    final fold = OtherFold(
      key: const ValueKey('other-fold-needs-widget'),
      foldKey: 'other-fold-needs',
      count: outside.length,
      waiting: true,
      resetToken: state.scopeEpoch,
      children: [for (final n in outside) _row(context, t, n)],
    );
    // What 忽略 or 这类以后不提醒 put aside (needs-ignore spec §4): folded, not counted.
    final ignored = OtherFold(
      key: const ValueKey('quiet-fold-needs-widget'),
      foldKey: 'needs-quiet-fold',
      count: quiet.length,
      label: '已忽略 ${quiet.length}',
      resetToken: state.scopeEpoch,
      onToggle: state.logNeedsFold,
      children: [for (final n in quiet) _quietRow(t, n)],
    );
    if (needs.isEmpty) {
      return SingleChildScrollView(
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Container(
            constraints: const BoxConstraints(minHeight: 48),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
            child: Row(children: [
              const StatusLamp(Lamp.active),
              const SizedBox(width: 8),
              Expanded(child: Text('没有需要你处理的事', style: TextStyle(color: t.muted))),
            ]),
          ),
          if (outside.isNotEmpty) fold,
          ignored,
        ]),
      );
    }
    return SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final n in needs) _row(context, t, n),
          fold,
          ignored,
        ],
      ),
    );
  }

  /// One row: its sentence, at most one button, and ✕ (needs-ignore spec §7). A tap on the row goes there.
  Widget _row(BuildContext c, RappTokens t, NeedItem n) {
    final where = switch (n.kind) {
      NeedKind.device || NeedKind.resource => '查看这台设备',
      NeedKind.component => '打开本机的组件',
      NeedKind.aiUsage => '到全景看看',
      _ => '切到这个会话',
    };
    final go = n.kind == NeedKind.component ? () => _components(c) : () => state.goToNeed(n);
    final grey = n.greyWord;
    final text = grey != null ? '${n.text} · $grey' : n.text;
    final button = grey != null ? null : _button(n, go);
    return Material(
      type: MaterialType.transparency,
      child: InkWell(
        key: Key('need-row-${n.target}'),
        onTap: grey != null
            ? null
            : () {
                state.logNeedAct(n, 'go');
                go();
              },
        child: Container(
          constraints: const BoxConstraints(minHeight: 48),
          padding: const EdgeInsets.fromLTRB(16, 4, 4, 4),
          child: Row(children: [
            Expanded(
              child: Semantics(
                container: true,
                button: grey == null,
                label: grey != null ? '${n.text}，$grey' : '${n.text}，$where',
                excludeSemantics: true,
                onTap: grey != null
                    ? null
                    : () {
                        state.logNeedAct(n, 'go');
                        go();
                      },
                child: Text(text,
                    maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: grey != null ? t.muted : t.text)),
              ),
            ),
            if (button != null) ...[const SizedBox(width: 8), button],
            _ignore(c, t, n),
          ]),
        ),
      ),
    );
  }

  /// The row's one button: what to do about it, or null when there is nothing better than going there.
  Widget? _button(NeedItem n, VoidCallback go) {
    VoidCallback act(String action, VoidCallback f) => () {
          state.logNeedAct(n, action);
          f();
        };
    switch (n.kind) {
      case NeedKind.component:
        return RappButton.secondary(key: const Key('need-components'), label: '去看看', onPressed: act('components', go));
      case NeedKind.terminal:
        return RappButton.accent(
          key: Key('need-open-${n.target}'),
          label: '打开',
          onPressed: state.hubUsable
              ? act('open', () {
                  state.openOrSwitch(n.device!, n.target, n.title!);
                  state.closeCorner();
                })
              : null,
        );
      case NeedKind.app:
        return RappButton.secondary(
            key: Key('need-look-${n.target}'), label: '看看', onPressed: act('look', () => state.goToNeed(n)));
      case NeedKind.session:
        return RappButton.accent(
          key: Key('need-reconnect-${n.target}'),
          label: n.reconnectWord,
          onPressed: state.hubUsable
              ? act(n.password ? 'password' : 'reconnect', () {
                  state.reconnect(n.target);
                  state.closeCorner();
                })
              : null,
        );
      case NeedKind.device:
        return RappButton.secondary(
            key: Key('need-show-${n.target}'), label: '查看', onPressed: act('show', () => state.showDevice(n.target)));
      case NeedKind.resource:
        return _loadButton(n, act);
      case NeedKind.aiUsage:
        final device = n.device, open = n.open;
        if (device == null || open == null) return null;
        final name = aiProviderName(open);
        return RappButton.secondary(
          key: Key('need-ai-open-${n.target}'),
          label: '开 $name',
          semanticLabel: '到 ${state.deviceName(device)} 上开 $name',
          onPressed: state.hubUsable ? act('ai_open', () => state.openAgentOn(device, open)) : null,
        );
    }
  }

  /// A load warning's best next step (device-load §8): the terminals on a filling disk; for a busy device, a new
  /// terminal where there is more room, else its busiest processes (only a device that can list them).
  Widget? _loadButton(NeedItem n, VoidCallback Function(String, VoidCallback) act) {
    final device = n.device!, item = n.title!;
    final mount = item.startsWith('disk:')
        ? item.substring(5)
        : (item.startsWith('inode:') ? item.substring(6) : null);
    if (mount != null) {
      final terms = state.termsOnDisk(device, mount);
      if (terms.isEmpty) return null;
      return Builder(
        builder: (c) => RappButton.secondary(
          key: Key('need-disk-terms-${n.target}'),
          label: '看终端',
          semanticLabel: '看在这块盘上的终端',
          onPressed: state.hubUsable ? act('disk_terms', () => _diskTerms(c, device, terms)) : null,
        ),
      );
    }
    if (!const {'cpu', 'gpu', 'mem', 'heat'}.contains(item)) return null;
    final best = state.newTermElsewhere(device);
    if (best != null) {
      final name = state.loadDeviceName(best);
      return RappButton.secondary(
        key: Key('need-newterm-${n.target}'),
        label: '去 $name 新建',
        semanticLabel: '到 $name 上新建终端',
        onPressed: state.hubUsable ? act('newterm', () => state.newTermOn(best)) : null,
      );
    }
    // Only a device that says it can list its processes offers it (none does yet).
    final loadNow = (state.deviceLoads[device]?.canTop ?? false) ? state.loadNowOf(device) : null;
    if (loadNow == null) return null;
    return Builder(
      builder: (c) => RappButton.secondary(
        key: Key('need-top-${n.target}'),
        label: '看进程',
        semanticLabel: '看占用最多的进程',
        onPressed: act('top', () => _top(c, device, loadNow)),
      ),
    );
  }

  /// ✕: 忽略这一条 (needs-ignore spec §4).
  Widget _ignore(BuildContext c, RappTokens t, NeedItem n) {
    final side = touchPlatform(Theme.of(c).platform) ? 44.0 : 32.0;
    return Semantics(
      button: true,
      label: '忽略',
      excludeSemantics: true,
      onTap: () => state.ignoreNeed(n),
      child: Tooltip(
        message: '忽略',
        child: InkWell(
          key: Key('need-ignore-${n.target}'),
          customBorder: const CircleBorder(),
          onTap: () => state.ignoreNeed(n),
          child: SizedBox(width: side, height: side, child: Icon(Icons.close, size: 16, color: t.muted)),
        ),
      ),
    );
  }

  /// A row in 「已忽略」: its sentence, then 这类以后不提醒 (or that it already is) and 恢复.
  Widget _quietRow(RappTokens t, NeedItem n) {
    final muted = state.needMuted(n);
    return Container(
      key: Key('need-quiet-${n.target}'),
      constraints: const BoxConstraints(minHeight: 48),
      padding: const EdgeInsets.fromLTRB(16, 4, 8, 4),
      child: Row(children: [
        Expanded(child: Text(n.text, maxLines: 2, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.muted))),
        const SizedBox(width: 8),
        if (muted)
          Text('这类不提醒', key: Key('need-muted-${n.target}'), style: TextStyle(color: t.muted, fontSize: t.textSize - 1))
        else
          RappButton.quiet(key: Key('need-mute-${n.target}'), label: '这类以后不提醒', onPressed: () => state.muteNeed(n)),
        const SizedBox(width: 4),
        RappButton.secondary(key: Key('need-restore-${n.target}'), label: '恢复', onPressed: () => state.restoreNeed(n)),
      ]),
    );
  }

  /// 本机's 组件 page, over everything; the popover closes first.
  void _components(BuildContext c) {
    final source = componentsSourceOf(state, null);
    final nav = Navigator.of(c);
    state.closeCorner();
    if (source != null) nav.push(componentsRoute(source));
  }

  /// 「看在这块盘上的终端」: a menu of them under the button; a pick opens that terminal.
  Future<void> _diskTerms(BuildContext c, String device, List<(String, String)> terms) async {
    final box = c.findRenderObject()! as RenderBox;
    final pick = await showRappMenu<String>(
      c,
      position: menuAt(c, box.localToGlobal(Offset(0, box.size.height))),
      items: [
        for (final (id, title) in terms) RappMenuItem(value: id, label: title, key: Key('need-disk-term-$id')),
      ],
    );
    if (pick == null) return;
    final title = terms.firstWhere((x) => x.$1 == pick).$2;
    state.openOrSwitch(device, pick, title);
    state.closeCorner();
  }

  /// 「看占用最多的进程」: the device's 余力 detail with its process list asked at once, following its load.
  Future<void> _top(BuildContext c, String device, LoadNow loadNow) async {
    final live = ValueNotifier<DeviceLoad?>(state.deviceLoads[device]);
    void follow() => live.value = state.deviceLoads[device];
    state.addListener(follow);
    try {
      await showLoadDetail(c, load: live, loadNow: loadNow, top: true);
    } finally {
      state.removeListener(follow);
      live.dispose();
    }
  }
}
