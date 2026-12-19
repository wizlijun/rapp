// The 「输入历史」 list (spec 2026-11-14-rapp-input-history R4, R5): search over every device's
// input record, three scopes, one line per entry with 放进输入框 / 复制到本机 / 从记录里去掉 in its ⋮ menu.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/other_fold.dart';
import '../ui/session_model.dart' show desktopWindowTitle, isDesktopApp;
import '../ui/tab_chip.dart';
import '../ui/tokens.dart';
import 'input_history.dart';

/// How many matches show at a time, and how many 「再显示」 adds.
const historyPage = 200;

enum _Scope { session, host, all }

class InputHistoryList extends StatefulWidget {
  const InputHistoryList({
    super.key,
    required this.history,
    this.session,
    this.host,
    this.onPut,
    this.onAddPhrase,
    this.inScope,
    this.resetToken = 0,
    this.clock = DateTime.now,
    this.deviceName,
  });

  final InputHistory history;

  /// The session key (`host/app`) the 「这个会话」 scope narrows to; null: that scope is off.
  final String? session;

  /// The host id the 「这台主机」 scope narrows to; null: that scope is off.
  final String? host;

  /// 放进输入框; null: that action cannot be pressed.
  final void Function(String text)? onPut;

  /// 加到常用语 (iOS); null: the item is not in the menu.
  final void Function(String text)? onAddPhrase;

  /// Whether an entry is in the window's scope (scope spec §3.2); the rest fold into one 「其他 N」 line at
  /// the bottom. Null: every entry is in (全部).
  final bool Function(InputEntry)? inScope;

  /// Changes with each scope switch: 「其他」 folds again.
  final Object resetToken;

  final DateTime Function() clock;

  /// What the app calls a device now, by id (`MainState.knownName`): a row names its device by it, so a device renamed
  /// since shows its new name; null, or nothing known, keeps the name the record was written with.
  final String? Function(String hostId)? deviceName;

  @override
  State<InputHistoryList> createState() => _InputHistoryListState();
}

class _InputHistoryListState extends State<InputHistoryList> {
  final _query = TextEditingController();
  late _Scope _scope;
  int _limit = historyPage;

  /// The same for the records under 其他, which has its own 再显示 inside the fold.
  int _outsideLimit = historyPage;

  bool _can(_Scope s) => switch (s) {
        _Scope.session => widget.session != null,
        _Scope.host => widget.host != null,
        _Scope.all => true,
      };

  _Scope get _narrowest => _can(_Scope.session)
      ? _Scope.session
      : _can(_Scope.host)
          ? _Scope.host
          : _Scope.all;

  @override
  void initState() {
    super.initState();
    _scope = _narrowest;
    widget.history.refresh();
  }

  @override
  void didUpdateWidget(InputHistoryList old) {
    super.didUpdateWidget(old);
    if (!_can(_scope)) _scope = _narrowest;
  }

  @override
  void dispose() {
    _query.dispose();
    super.dispose();
  }

  String _when(BuildContext context, DateTime ts) {
    final now = widget.clock(), t = ts.toLocal();
    String two(int n) => n.toString().padLeft(2, '0');
    final hm = '${two(t.hour)}:${two(t.minute)}';
    return t.year == now.year && t.month == now.month && t.day == now.day ? hm : context.rootWords.historyListDate(t.month, t.day, hm);
  }

  /// The width of the longest time label in the current text style.
  double _timeWidth(BuildContext context) {
    final p = TextPainter(
      // Bold text (always on in Paper) makes the label wider; Text widgets add the weight themselves, this does not.
      text: TextSpan(
          text: context.rootWords.historyListDate(12, 30, '23:59'),
          style: MediaQuery.boldTextOf(context)
              ? DefaultTextStyle.of(context).style.merge(const TextStyle(fontWeight: FontWeight.bold))
              : DefaultTextStyle.of(context).style),
      textDirection: TextDirection.ltr,
      textScaler: MediaQuery.textScalerOf(context),
      maxLines: 1,
    )..layout();
    final w = p.width.ceilToDouble() + 2;
    p.dispose();
    return w;
  }

  Widget _scopeButton(_Scope s, String label, String key) {
    final VoidCallback? go = _can(s)
        ? () => setState(() {
              _scope = s;
              _limit = historyPage;
              _outsideLimit = historyPage;
            })
        : null;
    // Paper draws nothing faded: a scope that cannot be picked is left out.
    if (go == null && RappTokens.of(context).eink) return const SizedBox.shrink();
    return Opacity(
      opacity: go == null ? .4 : 1,
      child: IgnorePointer(
        ignoring: go == null,
        // As wide as its label: a bare TabChip fills the whole Wrap line, three stacked bars.
        child: IntrinsicWidth(child: TabChip(key: Key(key), label: label, selected: _scope == s, onTap: go)),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: Listenable.merge([widget.history, _query]),
      builder: (context, _) {
        final found = widget.history.search(
          _query.text,
          session: _scope == _Scope.session ? widget.session : null,
          host: _scope == _Scope.host ? widget.host : null,
        );
        final keep = widget.inScope;
        final inside = keep == null ? found : [for (final e in found) if (keep(e)) e];
        final outside = keep == null ? const <InputEntry>[] : [for (final e in found) if (!keep(e)) e];
        final shown = inside.length > _limit ? inside.sublist(0, _limit) : inside;
        final shownOutside = outside.length > _outsideLimit ? outside.sublist(0, _outsideLimit) : outside;
        final timeWidth = _timeWidth(context);
        Widget row(InputEntry e) =>
            _HistoryRow(key: Key('history-${e.id}'), entry: e, view: this, timeWidth: timeWidth);
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              key: const Key('history-search'),
              controller: _query,
              onChanged: (_) {
                _limit = historyPage;
                _outsideLimit = historyPage;
              },
              style: TextStyle(color: t.text),
              decoration: InputDecoration(
                hintText: context.rootWords.historyListSearchHint,
                prefixIcon: Icon(Icons.search, size: 18, color: t.muted),
              ),
            ),
            const SizedBox(height: 6),
            Wrap(
              spacing: 8,
              runSpacing: 6,
              children: [
                _scopeButton(_Scope.session, context.rootWords.historyListScopeSession, 'scope-session'),
                _scopeButton(_Scope.host, context.rootWords.historyListScopeHost, 'scope-host'),
                _scopeButton(_Scope.all, context.rootWords.historyListScopeAll, 'scope-all'),
              ],
            ),
            const SizedBox(height: 6),
            if (shown.isEmpty && outside.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Text(_query.text.isEmpty ? context.rootWords.historyListEmpty : context.rootWords.historyListNoMatch, style: TextStyle(color: t.muted)),
              ),
            if (shown.isNotEmpty) Divider(height: t.stroke, thickness: t.stroke, color: t.line),
            for (final e in shown) row(e),
            // Only for the part on show: the folded 其他 has its own.
            if (inside.length > shown.length)
              Align(
                alignment: Alignment.centerRight,
                child: RappButton.secondary(
                  key: const Key('history-more'),
                  label: context.rootWords.historyListShowMore(historyPage),
                  onPressed: () => setState(() => _limit += historyPage),
                ),
              ),
            OtherFold(
              key: const ValueKey('other-fold-history'),
              count: outside.length,
              resetToken: widget.resetToken,
              foldKey: 'other-history',
              children: [
                for (final e in shownOutside) row(e),
                if (outside.length > shownOutside.length)
                  Align(
                    alignment: Alignment.centerRight,
                    child: RappButton.secondary(
                      key: const Key('history-more-other'),
                      label: context.rootWords.historyListShowMore(historyPage),
                      onPressed: () => setState(() => _outsideLimit += historyPage),
                    ),
                  ),
              ],
            ),
          ],
        );
      },
    );
  }
}

/// One entry on one line: time, the first line of the text (+N 行 when there is more), 没发出 for a
/// draft, where it was written (not in 这个会话, where every row has the same), and ⋮ with the actions.
/// A click on the row puts it into the editor; a right-click opens the ⋮ menu where the pointer is.
class _HistoryRow extends StatelessWidget {
  const _HistoryRow({super.key, required this.entry, required this.view, required this.timeWidth});
  final InputEntry entry;
  final _InputHistoryListState view;

  /// Wide enough for the longest time (`12月30日 23:59`), so the texts line up.
  final double timeWidth;

  /// The whole text as the tooltip; a very long one is cut.
  static String _tip(String s) => s.length > 600 ? '${s.substring(0, 600)}…' : s;

  Future<void> _menu(BuildContext context, RelativeRect at) async {
    final e = entry, w = view.widget;
    final t = RappTokens.of(context);
    Icon icon(IconData i) => Icon(i, size: 16, color: t.muted);
    final original = e.aiOriginal;
    final words = context.rootWords;
    final pick = await showRappMenu<String>(
      context,
      position: at,
      items: [
        RappMenuItem(
            key: Key('put-${e.id}'),
            value: 'put',
            label: words.historyListPut,
            enabled: w.onPut != null,
            lead: icon(Icons.keyboard_return)),
        if (original != null) ...[
          RappMenuItem(
              key: Key('put-original-${e.id}'),
              value: 'put-original',
              label: words.historyListPutOriginal,
              enabled: w.onPut != null,
              lead: icon(Icons.record_voice_over_outlined)),
          RappMenuItem(
              key: Key('copy-original-${e.id}'), value: 'copy-original', label: words.historyListCopyOriginal, lead: icon(Icons.copy_all)),
        ],
        RappMenuItem(key: Key('copy-${e.id}'), value: 'copy', label: words.historyListCopy, lead: icon(Icons.copy)),
        if (w.onAddPhrase != null)
          RappMenuItem(
              key: Key('add-phrase-${e.id}'), value: 'add-phrase', label: words.historyListAddPhrase, lead: icon(Icons.bolt_outlined)),
        if (e.mine) ...[
          const RappMenuItem.divider(),
          RappMenuItem(key: Key('remove-${e.id}'), value: 'remove', label: words.historyListRemove, lead: icon(Icons.close)),
        ],
      ],
    );
    switch (pick) {
      case 'put':
        w.onPut?.call(e.text);
      case 'copy':
        await Clipboard.setData(ClipboardData(text: e.text));
      case 'put-original':
        w.onPut?.call(original!);
      case 'copy-original':
        await Clipboard.setData(ClipboardData(text: original!));
      case 'add-phrase':
        w.onAddPhrase?.call(e.text);
      case 'remove':
        await w.history.remove(e);
    }
  }

  /// Under the ⋮ button, its right edges lined up with the button's.
  RelativeRect _under(BuildContext button) {
    final box = button.findRenderObject() as RenderBox;
    final overlay = Overlay.of(button).context.findRenderObject() as RenderBox;
    final r = box.localToGlobal(Offset.zero, ancestor: overlay) & box.size;
    return RelativeRect.fromLTRB(r.left, r.bottom, overlay.size.width - r.right, overlay.size.height - r.bottom);
  }

  @override
  Widget build(BuildContext context) {
    final touch = touchPlatform(Theme.of(context).platform);
    // A pointer pauses on the row: the whole text. On touch a long press is the menu instead.
    Widget row = LayoutBuilder(builder: (context, box) {
      // The source takes up to 170 but never more than a third of the row; in a narrow panel (the 资源
      // tab of a small window) it goes, so the text keeps its room.
      final third = box.maxWidth / 3;
      final sourceWidth = box.maxWidth < 400 ? 0.0 : (third < 170 ? third : 170.0);
      // Keep a consistent time column, but leave space for multiline drafts'
      // line count and unsent badge in the narrow resource panel.
      return _line(context, sourceWidth, timeWidth < third ? timeWidth : third);
    });
    if (!touch) row = Tooltip(message: _tip(entry.text), waitDuration: const Duration(milliseconds: 600), child: row);
    return row;
  }

  Widget _line(BuildContext context, double sourceWidth, double stampWidth) {
    final t = RappTokens.of(context);
    final e = entry, w = view.widget;
    final touch = touchPlatform(Theme.of(context).platform);
    final (host, title) = historyPlace(e, w.deviceName);
    final where = [host, e.appName, if (title != null && title.isNotEmpty) title].join(' · ');
    final lines = e.text.split('\n');
    final muted = TextStyle(color: t.muted);
    final small = TextStyle(color: t.muted, fontSize: t.textSize - 1);
    final put = w.onPut;
    return InkWell(
      onTap: put == null ? null : () => put(e.text),
      onSecondaryTapUp: (d) => _menu(context, menuAt(context, d.globalPosition)),
      onLongPress: touch ? () => _menu(context, _under(context)) : null,
      hoverColor: t.tint,
      child: Container(
        height: controlHeightOf(context),
        padding: const EdgeInsets.only(left: 8),
        decoration: BoxDecoration(border: Border(bottom: t.side(t.fade(t.line, .55)))),
        child: Row(
          children: [
            SizedBox(
              width: stampWidth,
              child: Text(view._when(context, e.ts), maxLines: 1, overflow: TextOverflow.ellipsis, style: muted),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Row(
                children: [
                  Flexible(
                    child: Text(lines.first, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text)),
                  ),
                  if (lines.length > 1) ...[const SizedBox(width: 6), Text(context.rootWords.historyListMoreLines(lines.length - 1), style: small)],
                ],
              ),
            ),
            // The text is the AI's; the heard one is in the ⋮ menu.
            if (e.aiOriginal != null) ...[
              const SizedBox(width: 8),
              Container(
                key: Key('ai-${e.id}'),
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(t.r)),
                child: Text('AI', style: TextStyle(color: t.on, fontSize: t.textSize - 2)),
              ),
            ],
            if (e.phrase) ...[
              const SizedBox(width: 8),
              Container(
                key: Key('phrase-${e.id}'),
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(t.r)),
                child: Text(context.rootWords.historyListPhraseBadge, style: TextStyle(color: t.on, fontSize: t.textSize - 2)),
              ),
            ],
            if (e.kind == 'draft') ...[
              const SizedBox(width: 8),
              Container(
                key: Key('draft-${e.id}'),
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(t.r)),
                child: Text(context.rootWords.historyListDraftBadge, style: TextStyle(color: t.on, fontSize: t.textSize - 2)),
              ),
            ],
            if (view._scope != _Scope.session && sourceWidth > 0) ...[
              const SizedBox(width: 10),
              ConstrainedBox(
                constraints: BoxConstraints(maxWidth: sourceWidth),
                child: Text(where, maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
              ),
            ],
            const SizedBox(width: 4),
            Builder(
              builder: (button) => SizedBox(
                width: 36,
                height: 36,
                child: InkResponse(
                  key: Key('more-${e.id}'),
                  radius: 18,
                  onTap: () => _menu(button, _under(button)),
                  child: Semantics(
                    button: true,
                    label: context.rootWords.historyListMoreActions,
                    child: Icon(Icons.more_vert, size: 18, color: t.muted),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// The device and window a history row names: the device by what the app calls it now ([deviceName]), else by the name
/// [e] was written with; a desktop's window title (`<computer> · 屏幕 N`) by that same name (SF-261212-18).
(String, String?) historyPlace(InputEntry e, String? Function(String hostId)? deviceName) {
  final known = e.hostId.isEmpty ? null : deviceName?.call(e.hostId);
  final host = known == null || known.isEmpty ? e.hostName : known;
  final slash = e.session.indexOf('/');
  final app = slash < 0 ? '' : e.session.substring(slash + 1);
  final title = e.windowTitle;
  return (host, title != null && isDesktopApp(app) ? desktopWindowTitle(host, title) : title);
}
