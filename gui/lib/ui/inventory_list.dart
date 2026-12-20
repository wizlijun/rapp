// 盘点 (session history part 3, spec §9): the side panel's 会话 by tier (等你, 出错, 做完, 在干活, 空闲), each card
// with what it is for and how long it has been open, 收起 and 看记录 where its device keeps records; then 已收起 and
// 历史, folded, asked of the devices only when unfolded, each with 接回 and 看记录.
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermEnded, TermRow;
import '../l10n/words.dart';
import '../term/term_id.dart' show isTermApp;
import 'card_detail.dart' show CardDetail;
import 'card_lines.dart';
import 'card_menu.dart' show CardMenu, detailAction;
import 'controls.dart' show RappButton;
import 'fold_more.dart';
import 'inventory_model.dart';
import 'lamp.dart' show Lamp;
import 'main_state.dart';
import 'session_block.dart';
import 'session_model.dart';
import 'session_row.dart' show SessionGroupTitle;
import 'term_record_dialog.dart';
import 'tokens.dart';
import 'popup_motion.dart';

/// The two folds: the parked terminals, and every other ended one.
enum _Kind { parked, history }

/// One device's rows in a fold, as asked when its count was [asked].
class _Pages {
  _Pages(this.asked);
  final int asked;
  final rows = <TermEnded>[];
  int? next;
  String? error;

  /// A request for it is on its way.
  bool waiting = true;
}

class _Fold {
  bool open = false;

  /// By device id.
  final pages = <String, _Pages>{};
}

class InventoryList extends StatefulWidget {
  const InventoryList({super.key, required this.state});
  final MainState state;

  @override
  State<InventoryList> createState() => _InventoryListState();
}

class _InventoryListState extends State<InventoryList> {
  final _folds = {for (final k in _Kind.values) k: _Fold()};

  MainState get state => widget.state;

  @override
  void initState() {
    super.initState();
    state.addListener(_sync);
  }

  @override
  void didUpdateWidget(InventoryList old) {
    super.didUpdateWidget(old);
    if (old.state != state) {
      old.state.removeListener(_sync);
      state.addListener(_sync);
    }
  }

  @override
  void dispose() {
    state.removeListener(_sync);
    super.dispose();
  }

  /// How many of [k] device [device] keeps; 0 when it does not say.
  int _count(_Kind k, String device) {
    final r = state.recordsOf(device);
    if (r == null) return 0;
    return k == _Kind.parked ? r.parked : r.ended;
  }

  /// Every open fold asks each device whose count it has not asked at (again: the count changed), and forgets the
  /// devices that have none now (gone off line, or nothing left).
  void _sync() {
    if (!mounted) return;
    var changed = false;
    for (final MapEntry(key: k, value: f) in _folds.entries) {
      if (!f.open) continue;
      final devices = state.recordDevices;
      final before = f.pages.length;
      f.pages.removeWhere((d, _) => !devices.contains(d) || _count(k, d) == 0);
      changed |= f.pages.length != before;
      for (final d in devices) {
        final n = _count(k, d);
        if (n > 0 && f.pages[d]?.asked != n) {
          _ask(k, d, n);
          changed = true;
        }
      }
    }
    if (changed) setState(() {});
  }

  /// Asks [device] for the first page of [k] anew; a reply to an older ask is dropped.
  void _ask(_Kind k, String device, int count) {
    final p = _folds[k]!.pages[device] = _Pages(count);
    _page(k, device, p, 0);
  }

  Future<void> _page(_Kind k, String device, _Pages p, int from) async {
    p.waiting = true;
    try {
      final page = await state.endedTerms(device, parked: k == _Kind.parked, from: from);
      if (!mounted || _folds[k]!.pages[device] != p) return;
      // Pages go by row: one ended between two asks shifts them, so a row can come twice.
      final have = {for (final r in p.rows) r.key};
      p.rows.addAll([for (final r in page.rows) if (have.add(r.key)) r]);
      p.next = page.next;
      p.error = null;
    } catch (e) {
      if (!mounted || _folds[k]!.pages[device] != p) return;
      p.error = failureWords(e);
    }
    p.waiting = false;
    setState(() {});
  }

  void _toggle(_Kind k) {
    final f = _folds[k]!;
    setState(() => f.open = !f.open);
    if (f.open) {
      _sync();
    } else {
      f.pages.clear();
    }
  }

  /// A device's page that failed, asked again: its first page when none came yet, else the one that failed.
  void _retry(_Kind k, String device, _Pages p) {
    if (p.rows.isEmpty) {
      _ask(k, device, _count(k, device));
    } else if (p.next case final next?) {
      _page(k, device, p, next);
    }
    setState(() {});
  }

  /// 再列一些: the next page of every device that has one.
  void _more(_Kind k) {
    for (final MapEntry(key: d, value: p) in _folds[k]!.pages.entries) {
      if (p.next != null && !p.waiting) _page(k, d, p, p.next!);
    }
    setState(() {});
  }

  /// 收起 [e]; when its program works or asks, asks first, then parks with force.
  Future<void> _park(SessionEntry e) async {
    if (await state.parkTerm(e.id, e.app) != ParkOutcome.busy || !mounted) return;
    final go = await showDialog<bool>(context: context, animationStyle: popupMotion(context), builder: (_) => const _ParkBusyDialog()) == true;
    if (go && mounted) await state.parkTerm(e.id, e.app, force: true);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final now = state.now().millisecondsSinceEpoch ~/ 1000;
    TermRow? rowOf(SessionEntry e) => isTermApp(e.app) ? state.termRowFor(e.id, e.app) : null;
    final tiers = byTier(state.inventoryEntries,
        stateOf: (e) => shownPs(e)?.state, startedOf: (e) => rowOf(e)?.started ?? 0);
    final folds = [
      for (final k in _Kind.values)
        if (_total(k) > 0) _fold(k, now),
    ];
    return ListView(
      padding: const EdgeInsets.fromLTRB(10, 4, 10, 10),
      children: [
        if (tiers.isEmpty && folds.isEmpty)
          Padding(padding: const EdgeInsets.all(2), child: Text(noSessionsWords, style: TextStyle(color: t.muted))),
        for (final (:tier, :items) in tiers) ...[
          SessionGroupTitle(tierLabel(tier), key: Key('inventory-tier-${tier.name}')),
          for (final e in items)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: SessionBlock(
                state: state,
                entry: e,
                keyPrefix: 'inventory',
                showDevice: true,
                title: rowOf(e)?.first,
                more: [if (openForWords(now, rowOf(e)?.started ?? 0) case final w when w.isNotEmpty) w],
                middle: _actions(e),
              ),
            ),
        ],
        ...folds,
      ],
    );
  }

  /// 收起 and 看记录 for a text terminal whose device keeps records; none for the rest.
  Widget? _actions(SessionEntry e) {
    if (!isTermApp(e.app) || state.recordsOf(e.id) == null) return null;
    final acting = state.inventoryActing(e.id, e.app);
    return Row(mainAxisSize: MainAxisSize.min, children: [
      _Action(key: Key('inventory-park-${e.key}'), label: context.commonWords.hide, onTap: acting ? null : () => _park(e)),
      _Action(
        key: Key('inventory-record-${e.key}'),
        label: context.uiAWords.inventoryListViewRecord,
        onTap: () => showTermRecord(context, state, e.id, e.app),
      ),
    ]);
  }

  /// How many of [k] the devices keep, together.
  int _total(_Kind k) => state.recordDevices.fold(0, (n, d) => n + _count(k, d));

  Widget _fold(_Kind k, int now) {
    final t = RappTokens.of(context);
    final f = _folds[k]!;
    final w = context.uiAWords;
    final word = k == _Kind.parked ? w.inventoryListParked : w.inventoryListHistory;
    final rows = [
      for (final MapEntry(key: d, value: p) in f.pages.entries)
        for (final r in p.rows) (device: d, row: r),
    ];
    final shown = state.splitByScope(rows, (x) => '${x.device}/term:pty:${x.row.key}').inside.indexed.toList()
      // Newest end first across the devices; the order they came breaks a tie.
      ..sort((a, b) {
        final c = b.$2.row.at.compareTo(a.$2.row.at);
        return c != 0 ? c : a.$1.compareTo(b.$1);
      });
    final more = f.pages.values.any((p) => p.next != null);
    // A device's numbers cannot be split by project: in a project or 自由区 the fold has none.
    final label = state.scope.filters ? '$word ›' : '$word ${_total(k)} ›';
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    return FoldMore(
      key: ValueKey('inventory-folded-${k.name}'),
      foldKey: k == _Kind.parked ? 'inventory-fold-parked' : 'inventory-fold-history',
      label: label,
      open: f.open,
      onToggle: () => _toggle(k),
      children: [
        for (final (_, x) in shown) _ended(x.device, x.row, now),
        for (final MapEntry(key: d, value: p) in f.pages.entries)
          if (p.error case final words?)
            Semantics(
              button: true,
              child: InkWell(
                key: Key('inventory-error-${k.name}-$d'),
                onTap: p.waiting ? null : () => _retry(k, d, p),
                borderRadius: BorderRadius.circular(t.r),
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(2, 2, 2, 6),
                  child: Text(w.inventoryListErrorRetry(state.deviceName(d), words), style: small),
                ),
              ),
            ),
        if (more)
          Align(
            alignment: Alignment.centerLeft,
            child: _Action(key: Key('inventory-more-${k.name}'), label: w.inventoryListMore, onTap: () => _more(k)),
          ),
      ],
    );
  }

  /// An ended text terminal [r] of [device]: dashed, 接回 at the right, 看记录 before it.
  Widget _ended(String device, TermEnded r, int now) {
    final t = RappTokens.of(context);
    final term = 'term:pty:${r.key}';
    final lines = cardLines(
      title: firstTitle([r.first], r.name),
      kind: CardKind.cli,
      program: r.prog,
      status: r.state == null ? null : CardPart(tierLabel(tierOf(r.state))),
      others: [state.deviceName(device), endedWords(now, r)],
    );
    final detail = CardDetail(lines: lines);
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: SessionCard(
        key: Key('inventory-ended-$device/${r.key}'),
        frameKey: Key('frame-inventory-ended-$device/${r.key}'),
        lamp: Lamp.notOpened,
        title: lines.title,
        second: CardSecondLine(lines, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
        spoken: lines.spoken,
        dashed: true,
        // Its menu (card-menu spec §2): 详情… only; no label, no projects.
        menu: CardMenu(detail: detail, primary: detailAction(detail)),
        middle: _Action(
          key: Key('inventory-record-$device/${r.key}'),
          label: context.uiAWords.inventoryListViewRecord,
          onTap: () => showTermRecord(context, state, device, term),
        ),
        trailing: Padding(
          padding: const EdgeInsets.only(right: 4),
          child: _Action(
            key: Key('inventory-resume-$device/${r.key}'),
            label: context.uiAWords.inventoryListResume,
            onTap: state.inventoryActing(device, term) ? null : () => state.resumeTerm(device, r.key),
          ),
        ),
      ),
    );
  }
}

/// A small word button on a card (收起, 看记录, 接回, 再列一些); greyed and still while [onTap] is null.
class _Action extends StatelessWidget {
  const _Action({super.key, required this.label, required this.onTap});
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Semantics(
      button: true,
      enabled: onTap != null,
      label: label,
      excludeSemantics: true,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(t.r),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 8),
          child: Text(label, style: TextStyle(fontSize: t.textSize - 1, color: onTap == null ? t.muted : t.accent)),
        ),
      ),
    );
  }
}

/// Asked when the program of the terminal to park works or waits for you (plan item 7): 取消 or 收起 (with force).
class _ParkBusyDialog extends StatelessWidget {
  const _ParkBusyDialog();

  @override
  Widget build(BuildContext context) => AlertDialog(
        content: Text(context.uiAWords.inventoryListParkBusy),
        actions: [
          RappButton.quiet(
            key: const Key('inventory-park-cancel'),
            label: context.commonWords.cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.danger(
            key: const Key('inventory-park-force'),
            label: context.commonWords.hide,
            onPressed: () => Navigator.pop(context, true),
          ),
        ],
      );
}
