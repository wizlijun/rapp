// The canvas page (canvas spec §9, §10, §10.1; plan C C2, C3, C16, C17, C20): the bar, the strip that says where the
// picture comes from (on a computer a small line in the bar instead: canvas-top), and the canvas itself, or why there
// is none. A tap on the page comes back from the controller:
// a working card enters its terminal, a past card opens its report (a column on the right on a computer, a sheet that
// rises elsewhere), a file opens from the repo, a link in the browser. On a computer the canvas can leave for a window
// of its own and come back.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../platform_caps.dart' show CanvasHost;
import '../ui/bar_icon.dart';
import '../ui/controls.dart' show RappButton;
import '../ui/main_state.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import '../view/browser.dart' show closeBrowser;
import '../view/doc_actions.dart';
import '../view/web_page.dart' show openLink;
import 'canvas_controller.dart';
import 'canvas_empty.dart';
import 'canvas_examples.dart' show canvasExample;
import 'canvas_index.dart' show canvasName;
import 'canvas_pane.dart';
import 'canvas_report.dart';
import 'canvas_runtime.dart';

/// Goes into terminal [term] on [device]; [name] is its overview card's title.
typedef EnterTerm = void Function(BuildContext context, String device, String term, String name);

/// The width of the report beside the canvas on a computer (C17).
const canvasReportWidth = 360.0;

class CanvasPage extends StatefulWidget {
  const CanvasPage({
    super.key,
    required this.state,
    required this.controller,
    required this.host,
    required this.onEnter,
    this.onBack,
    this.barLeading = const [],
    this.barTrailing = const [],
  });

  final MainState state;
  final CanvasController controller;

  /// [CanvasHost.embedded]: the main area of a computer's window, with its own bar; [CanvasHost.browser]: a page of the
  /// built-in browser, with the document bar.
  final CanvasHost host;
  final EnterTerm onEnter;

  /// 「‹」 or 返回; null on a browser page goes back a page.
  final VoidCallback? onBack;

  /// [CanvasHost.embedded]: the window's own buttons the canvas's bar carries, before 「‹」 and after its menu, since the
  /// window's top bar is not shown over a canvas (canvas-top: one bar, as on a phone). Each about one button wide; a
  /// narrow window leaves out the trailing ones first, then the leading ones.
  final List<Widget> barLeading, barTrailing;

  @override
  State<CanvasPage> createState() => _CanvasPageState();
}

class _CanvasPageState extends State<CanvasPage> {
  late StreamSubscription<CanvasEvent> _events;

  /// The web view is in a window of its own; the page could not be shown.
  bool _detached = false, _failed = false;

  /// The shell said there is no web view to show the page with (Windows, Linux: plan D).
  bool _noRuntime = false;

  /// Where taps went before this page took them; they go there again when it lets go.
  void Function(CanvasOpen)? _before;

  /// The report open beside the canvas (computer), and the canvas it is of.
  CanvasReport? _report;
  String? _file;
  Map<String, String>? _colours;

  CanvasController get _c => widget.controller;
  CanvasPane get _pane => _c.pane;
  bool get _embedded => widget.host == CanvasHost.embedded;

  @override
  void initState() {
    super.initState();
    _attach(_c);
    widget.state.addListener(_lookChanged);
  }

  @override
  void didUpdateWidget(CanvasPage old) {
    super.didUpdateWidget(old);
    if (old.state != widget.state) {
      old.state.removeListener(_lookChanged);
      widget.state.addListener(_lookChanged);
    }
    if (old.controller == widget.controller) return;
    _detach(old.controller);
    _report = null;
    _attach(widget.controller);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final colours = canvasTheme(RappTokens.of(context), widget.state.prefs.canvasLook);
    final was = _colours;
    _colours = colours;
    if (was != null && !mapEquals(was, colours)) unawaited(_c.theme());
  }

  @override
  void dispose() {
    widget.state.removeListener(_lookChanged);
    _detach(_c);
    // A page of the browser holds its canvas: the canvas goes with it (preflight P20). On a computer the main area
    // decides.
    if (!_embedded) {
      final state = widget.state, c = _c;
      scheduleMicrotask(() {
        if (identical(state.canvas, c)) state.closeCanvas();
      });
    }
    super.dispose();
  }

  void _attach(CanvasController c) {
    // A page made again while the web view is in its own window shows the placeholder, not a second view.
    _detached = c.pane.detached;
    // Failed before this page listened (a missing web view is said right after the pane is made).
    _failed = c.pane.failed != null;
    _noRuntime = c.pane.failed?.why == 'runtime';
    _file = c.file;
    _before = c.onOpen;
    c.onOpen = _open;
    c.addListener(_changed);
    _events = c.pane.events.listen(_heard);
    // Tapped in the canvas's own window while this page was not up (C2): done now that it is.
    final waiting = widget.state.takeCanvasOpen(c);
    if (waiting != null) WidgetsBinding.instance.addPostFrameCallback((_) => _open(waiting));
  }

  void _detach(CanvasController c) {
    if (c.onOpen == _open) c.onOpen = _before;
    _before = null;
    c.removeListener(_changed);
    unawaited(_events.cancel());
  }

  void _changed() {
    if (!mounted) return;
    setState(() {
      // Another canvas from ▾: the report was of a card of the one before.
      if (_c.file != _file) {
        _file = _c.file;
        if (_report != null) unawaited(_pane.select(null));
        _report = null;
      }
    });
  }

  void _heard(CanvasEvent e) {
    if (!mounted) return;
    switch (e) {
      case CanvasDetached(:final detached):
        setState(() => _detached = detached);
      case CanvasFailed(:final why):
        setState(() {
          _failed = true;
          _noRuntime = why == 'runtime';
        });
      default:
        break;
    }
  }

  void _open(CanvasOpen o) {
    if (!mounted) return;
    switch (o) {
      case OpenTerminal(:final device, :final term, :final name):
        widget.onEnter(context, device, term, name);
      case OpenReport(:final report):
        unawaited(_showReport(report));
      case OpenFile(:final path):
        unawaited(openCanvasFile(context, _c, path, dataRoot: widget.state.data.root));
      case OpenLink(:final url):
        unawaited(openLink(context, url));
    }
  }

  Future<void> _showReport(CanvasReport report) async {
    unawaited(_pane.select(report.node));
    if (_embedded) {
      // From the canvas's own window: the report shows here, so this window comes up (C2).
      if (_detached) unawaited(_pane.showMain());
      setState(() => _report = report);
      return;
    }
    final t = RappTokens.of(context);
    await showModalBottomSheet<void>(
      context: context,
      sheetAnimationStyle: popupMotion(context),
      isScrollControlled: true,
      backgroundColor: t.float.first,
      elevation: 0,
      builder: (sheet) => ConstrainedBox(
        constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(sheet).height * 0.85),
        child: _reportView(report, () => Navigator.of(sheet).pop()),
      ),
    );
    if (mounted) unawaited(_pane.select(null));
  }

  void _closeReport() {
    setState(() => _report = null);
    unawaited(_pane.select(null));
  }

  Widget _reportView(CanvasReport report, VoidCallback onClose) => CanvasReportView(
        report: report,
        controller: _c,
        dataRoot: widget.state.data.root,
        computer: _embedded,
        onClose: onClose,
      );

  String get _title {
    final w = context.phoneWords;
    if (_c.example case final id?) return w.canvasExampleTitle(canvasExample(id, w)?.name ?? w.canvasWord);
    final f = _c.file;
    return f == null ? w.canvasWord : canvasName(f);
  }

  /// The canvas's name, and a ▾ to switch when the project has more than one.
  Widget _titleWidget(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text, fontWeight: FontWeight.w600);
    final name = Text(_title, maxLines: 1, overflow: TextOverflow.ellipsis, style: style);
    final all = _c.canvases;
    if (all.length < 2) return Align(alignment: Alignment.centerLeft, child: name);
    return Align(
      alignment: Alignment.centerLeft,
      child: PopupMenuButton<String>(
        key: const Key('canvas-switch'),
        tooltip: context.phoneWords.canvasSwitch,
        popUpAnimationStyle: popupMotion(context),
        onSelected: (f) => unawaited(_c.switchTo(f)),
        itemBuilder: (_) => [
          for (final f in all) PopupMenuItem(key: Key('canvas-pick-$f'), value: f, child: Text(canvasName(f))),
        ],
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Flexible(child: name),
          Text(' ▾', style: style),
        ]),
      ),
    );
  }

  bool get _ready => (_c.status == CanvasStatus.ready || _c.example != null) && !_failed;

  /// 外观 (U22): the look of every canvas, saved; [_lookChanged] gives the page its colours.
  void _setLook(CanvasLook l) {
    if (l != _look) widget.state.setCanvasLook(l);
  }

  /// The app's state changed: when the canvas look did (from this page's menu or anywhere else), the page takes the new
  /// colours at once, without being loaded again.
  void _lookChanged() {
    if (!mounted) return;
    final colours = canvasTheme(RappTokens.of(context), _look);
    if (mapEquals(colours, _colours)) return;
    _colours = colours;
    unawaited(_c.theme());
    setState(() {});
  }

  /// 外观 on a phone or a tablet: a sheet with the three looks, the one in use ticked.
  Future<void> _pickLook() async {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    await showModalBottomSheet<void>(
      context: context,
      sheetAnimationStyle: popupMotion(context),
      backgroundColor: t.float.first,
      elevation: 0,
      builder: (sheet) => SafeArea(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Text(context.phoneWords.canvasLookTitle, style: style?.copyWith(color: t.muted)),
            const SizedBox(height: 4),
            for (final l in CanvasLook.values)
              InkWell(
                key: Key('canvas-look-${l.name}'),
                onTap: () {
                  _setLook(l);
                  Navigator.of(sheet).pop();
                },
                child: Container(
                  constraints: const BoxConstraints(minHeight: 48),
                  alignment: Alignment.centerLeft,
                  child: Row(children: [
                    Expanded(
                      child: Text(l.label(context.phoneWords),
                          style: style?.copyWith(
                              color: l == _look ? t.text : t.muted, fontWeight: l == _look ? FontWeight.w600 : null)),
                    ),
                    if (l == _look) Icon(Icons.check, size: 18, color: t.text),
                  ]),
                ),
              ),
          ]),
        ),
      ),
    );
  }

  CanvasLook get _look => widget.state.prefs.canvasLook;

  Widget _bar(BuildContext context) {
    final fit = _ready && !_detached ? () => unawaited(_pane.fit()) : null;
    if (!_embedded) {
      return DocBar(
        title: _title,
        titleChild: _titleWidget(context),
        onBack: widget.onBack ?? () => Navigator.of(context).maybePop(),
        items: [DocBarItem(DocAction.fit, fit), DocBarItem(DocAction.look, () => unawaited(_pickLook()))],
        onDone: () => closeBrowser(context),
      );
    }
    final t = RappTokens.of(context);
    final example = _c.example != null;
    return LayoutBuilder(builder: (context, box) {
      // The canvas's own: 「‹」, 适合, ⋯ (48 each), 回到示例 while an example is open, and room for a bit of the name.
      final own = 3 * 48.0 + (example ? 112 : 0) + 120;
      final room = ((box.maxWidth - own) / 48).floor();
      final leading = widget.barLeading.length <= room ? widget.barLeading : const <Widget>[];
      final trailing = widget.barTrailing.length <= room - leading.length ? widget.barTrailing : const <Widget>[];
      return Container(
        key: const Key('canvas-bar'),
        height: topBarHeight,
        decoration: BoxDecoration(color: t.bg, border: Border(bottom: t.side())),
        child: Row(children: [
          ...leading,
          barIcon(key: const Key('canvas-back'), icon: Icons.chevron_left, tip: context.phoneWords.canvasBackToOverview, onTap: widget.onBack),
          Expanded(child: MediaQuery.withClampedTextScaling(maxScaleFactor: 1.3, child: _titleBlock(context))),
          if (example)
            TextButton(
              key: const Key('canvas-example-back'),
              onPressed: _c.closeExample,
              child: Text(context.phoneWords.canvasBackToExamples,
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text)),
            ),
          barIcon(key: DocAction.fit.key, icon: DocAction.fit.icon, tip: DocAction.fit.labelIn(context.phoneWords), onTap: fit),
          PopupMenuButton<void>(
            key: const Key('canvas-more'),
            tooltip: context.phoneWords.canvasMore,
            popUpAnimationStyle: popupMotion(context),
            icon: const Icon(Icons.more_horiz, size: barIconSize),
            itemBuilder: (_) => [
              // 外观 (U22): the three looks, the one in use ticked.
              PopupMenuItem<void>(
                enabled: false,
                height: 32,
                child: Text(context.phoneWords.canvasLookTitle,
                    style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
              ),
              for (final l in CanvasLook.values)
                CheckedPopupMenuItem<void>(
                  key: Key('canvas-look-${l.name}'),
                  checked: l == _look,
                  onTap: () => _setLook(l),
                  child: Text(l.label(context.phoneWords)),
                ),
              if (_pane.canDetach) ...[
                const PopupMenuDivider(),
                PopupMenuItem<void>(
                  key: const Key('canvas-detach'),
                  onTap: () => unawaited(_detached ? _pane.attach() : _pane.detach('${_c.projectName} · $_title')),
                  child: Text(_detached ? context.phoneWords.canvasAttach : context.phoneWords.canvasDetach),
                ),
              ],
            ],
          ),
          ...trailing,
        ]),
      );
    });
  }

  /// A computer: the name, and under it in small type what the strip says on a phone (canvas-top). Where the picture
  /// comes from is muted; an old picture is in the attention colour, an example says so. Nothing: the name alone.
  Widget _titleBlock(BuildContext context) {
    final title = _titleWidget(context);
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall;
    Widget line(Key key, String words, Color colour) => Tooltip(
          message: words,
          child: Text(words.split('\n').join(' · '),
              key: key, maxLines: 1, overflow: TextOverflow.ellipsis, style: small?.copyWith(color: colour)),
        );
    final Widget? note;
    if (_c.example != null) {
      note = line(const Key('canvas-example-strip'), context.phoneWords.canvasExampleStrip(_c.projectName), t.muted);
    } else if (_c.strip case final words?) {
      note = line(Key(_c.stripWarns ? 'canvas-strip' : 'canvas-source'), words, _c.stale ? t.attention : t.muted);
    } else {
      note = null;
    }
    if (note == null) return title;
    return Column(
      mainAxisAlignment: MainAxisAlignment.center,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [title, Align(alignment: Alignment.centerLeft, child: note)],
    );
  }

  /// A phone or a tablet's browser page: what a strip of one or two lines says where the picture comes from (C16). A
  /// computer says it in its bar ([_titleBlock]).
  Widget? _strip(BuildContext context) {
    if (_embedded) return null;
    final t = RappTokens.of(context);
    if (_c.example != null) {
      // An example: say so, and the way back to the list.
      return Container(
        key: const Key('canvas-example-strip'),
        width: double.infinity,
        padding: const EdgeInsets.only(left: 14, right: 4),
        decoration: BoxDecoration(color: t.panel.first, border: Border(bottom: t.side())),
        child: Row(children: [
          Expanded(
            child: Text(context.phoneWords.canvasExampleStrip(_c.projectName),
                style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
          ),
          TextButton(
            key: const Key('canvas-example-back'),
            onPressed: _c.closeExample,
            child: Text(context.phoneWords.canvasBackToExamples, style: TextStyle(color: t.text)),
          ),
        ]),
      );
    }
    final words = _c.strip;
    if (words == null) return null;
    return Container(
      key: const Key('canvas-strip'),
      width: double.infinity,
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
      decoration: BoxDecoration(color: t.panel.first, border: Border(bottom: t.side())),
      child: Text(words,
          style: Theme.of(context).textTheme.bodySmall?.copyWith(color: _c.stale ? t.attention : t.muted)),
    );
  }

  Widget _body(BuildContext context) {
    final t = RappTokens.of(context);
    if (_failed && _noRuntime) return CanvasNoRuntime(platform: defaultTargetPlatform, controller: _c);
    if (_failed) {
      return Center(
        child: Text(context.phoneWords.canvasPageError, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text)),
      );
    }
    if (_c.status != CanvasStatus.ready && _c.example == null) return CanvasEmpty(controller: _c);
    if (!_detached) return _pane.view();
    // The web view is in its own window (C2): here only where it went and the way back.
    return Center(
      key: const Key('canvas-away'),
      child: Column(mainAxisSize: MainAxisSize.min, children: [
        Text(context.phoneWords.canvasAwayInWindow, style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text)),
        const SizedBox(height: 16),
        Wrap(spacing: 12, runSpacing: 12, alignment: WrapAlignment.center, children: [
          RappButton.primary(key: const Key('canvas-raise'), label: context.phoneWords.canvasRaise, onPressed: () => unawaited(_pane.raise())),
          RappButton.secondary(key: const Key('canvas-attach'), label: context.phoneWords.canvasAttach, onPressed: () => unawaited(_pane.attach())),
        ]),
      ]),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final report = _report;
    final fast = MediaQuery.disableAnimationsOf(context);
    final column = report == null
        ? const SizedBox(width: 0)
        : Container(
            key: const Key('canvas-report'),
            width: canvasReportWidth,
            decoration: BoxDecoration(color: t.float.first, border: Border(left: t.side())),
            child: _reportView(report, _closeReport),
          );
    return ColoredBox(
      color: t.bg,
      child: Column(children: [
        _bar(context),
        ?_strip(context),
        Expanded(
          child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Expanded(child: _body(context)),
            if (_embedded)
              // Without motion, no AnimatedSize: one of no duration re-lays itself out while being laid out.
              if (fast)
                column
              else
                AnimatedSize(
                  duration: const Duration(milliseconds: 180),
                  alignment: Alignment.centerLeft,
                  child: column,
                ),
          ]),
        ),
      ]),
    );
  }
}
