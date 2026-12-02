// The loaded layout, its focus cell and the peek (design §6.3–§6.5), held by MainState. No currentKey here:
// MainState sets it from what this says. Edits save after [saveDelay], several in a row as one write.
import 'dart:async';
import 'dart:io';
import 'dart:math';

import 'layout_model.dart';
import 'layout_store.dart';

class LayoutControl {
  LayoutControl({required this.panesDir, required this.viewDir, required this.now, required this.log, Random? random})
      : _random = random ?? Random() {
    _read();
  }

  /// Where `panes.json` goes (the prefs dir, else the local dir) and where `layout-view.json` goes; read at
  /// every load and save, so a relocate or a device id found later is followed.
  final String Function() panesDir, viewDir;
  final int Function() now;
  final void Function(String line) log;
  final Random _random;

  static const saveDelay = Duration(seconds: 1);

  late PanesDoc panes;
  late LayoutView view;

  /// The session shown in place of the grid, in no cell (§6.5); null when none.
  String? peekKey;

  Timer? _panesTimer, _viewTimer;

  void _read() {
    panes = PanesDoc.load(panesDir());
    view = LayoutView.load(viewDir());
    // A view naming a layout that is not there (deleted, a bad file): no layout loaded.
    if (view.loaded != null && _byId(view.loaded!) == null) view.loaded = null;
    peekKey = null;
  }

  /// Writes what waits, then reads both files again from [panesDir] / [viewDir] (after a relocate).
  void reload() {
    unawaited(flush()); // the store writes synchronously: on disk before the read below
    _read();
  }

  Layout? _byId(String id) {
    for (final l in panes.layouts) {
      if (l.id == id) return l;
    }
    return null;
  }

  Layout? get loaded {
    final id = view.loaded;
    return id == null ? null : _byId(id);
  }

  /// The focus cell of [loaded]: the remembered one, or the lowest-numbered cell when it is not in the layout.
  int get focus {
    final l = loaded;
    if (l == null) return view.focus;
    if (cellOf(l, view.focus) != null) return view.focus;
    return cellsOf(l.root).first.n;
  }

  String? get focusKey {
    final l = loaded;
    return l == null ? null : cellOf(l, focus)?.ref?.key;
  }

  Set<String> get keys {
    final l = loaded;
    return l == null ? const {} : {for (final c in cellsOf(l.root)) if (c.ref != null) c.ref!.key};
  }

  /// Numbers of the cells that hold a session, in order.
  List<int> get filled {
    final l = loaded;
    return l == null ? const [] : [for (final c in cellsOf(l.root)) if (c.ref != null) c.n];
  }

  /// Makes [n] the focus cell; false when the loaded layout has no such cell.
  bool setFocus(int n) {
    final l = loaded;
    if (l == null || cellOf(l, n) == null) return false;
    if (view.focus != n || view.focusOf[l.id] != n) {
      view.focus = n;
      view.focusOf[l.id] = n;
      _saveView();
    }
    return true;
  }

  /// The cell [delta] steps from the focus cell among the filled ones, wrapping; null when none is filled.
  int? stepCell(int delta) {
    final cells = filled;
    if (cells.isEmpty || delta == 0) return null;
    final f = focus;
    final i = cells.indexOf(f);
    if (i >= 0) return cells[(i + delta) % cells.length];
    if (delta > 0) return cells.firstWhere((n) => n > f, orElse: () => cells.first);
    return cells.lastWhere((n) => n < f, orElse: () => cells.last);
  }

  /// Loads layout [id]; false when there is none. Focus: the one last used there, else cell 1 (§6.3).
  bool load(String id) {
    final l = _byId(id);
    if (l == null) return false;
    final old = loaded;
    if (old != null) view.focusOf[old.id] = focus;
    view.loaded = id;
    view.focus = view.focusOf[id] ?? 1;
    if (cellOf(l, view.focus) == null) view.focus = cellsOf(l.root).first.n;
    view.zoom = false;
    peekKey = null;
    _saveView();
    return true;
  }

  void unload() {
    final l = loaded;
    if (l == null) return;
    view.focusOf[l.id] = focus;
    view.loaded = null;
    view.zoom = false;
    peekKey = null;
    _saveView();
  }

  void toggleZoom() {
    if (loaded == null) return;
    view.zoom = !view.zoom;
    _saveView();
  }

  /// The layouts in the user's order; any the order misses go last.
  List<Layout> get ordered {
    final byId = {for (final l in panes.layouts) l.id: l};
    final out = [for (final id in panes.order) ?byId.remove(id)];
    return [...out, ...byId.values];
  }

  /// 8 random letters and digits, used by no layout and by no deleted one.
  String _newId() {
    const chars = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
    String id;
    do {
      id = String.fromCharCodes([for (var i = 0; i < 8; i++) chars.codeUnitAt(_random.nextInt(chars.length))]);
    } while (_byId(id) != null || panes.gone.containsKey(id));
    return id;
  }

  /// A new layout from [p], last in the order; not loaded. [first] goes into cell 1.
  String create(LayoutPreset p, {CellRef? first}) {
    final id = _newId();
    final t = now();
    var l = Layout.preset(p, id: id, now: t);
    if (first != null) l = l.place(1, first, t);
    panes.layouts.add(l);
    panes.order.add(id);
    _savePanes();
    return id;
  }

  /// Puts [ref] (null: nothing) in cell [n] of the loaded layout; false when there is no such cell.
  bool place(int n, CellRef? ref) {
    final l = loaded;
    if (l == null || cellOf(l, n) == null) return false;
    final i = panes.layouts.indexWhere((x) => x.id == l.id);
    panes.layouts[i] = l.place(n, ref, now());
    _savePanes();
    return true;
  }

  /// Cuts cell [n] of the loaded layout in two; returns the new cell's number, null when nothing changed (no such
  /// cell, or already [maxCells]).
  int? split(int n, SplitDir dir) {
    final l = loaded;
    if (l == null) return null;
    final before = {for (final c in cellsOf(l.root)) c.n};
    final after = l.split(n, dir, now());
    if (identical(after, l)) return null;
    _replace(after);
    return cellsOf(after.root).firstWhere((c) => !before.contains(c.n)).n;
  }

  /// Merges cell [n] of the loaded layout with its sibling; false when nothing changed.
  bool merge(int n) {
    final l = loaded;
    if (l == null) return false;
    final after = l.merge(n, now());
    if (identical(after, l)) return false;
    _replace(after);
    return true;
  }

  /// Sets the ratio of the split at [path] in the loaded layout; false when there is none there.
  bool setRatio(List<int> path, double r) {
    final l = loaded;
    if (l == null) return false;
    final after = l.setRatio(path, r, now());
    if (identical(after, l)) return false;
    _replace(after);
    return true;
  }

  /// Gives layout [id] its own title and note ('' and '': back to the rule-made name); false when there is none.
  bool rename(String id, String title, String note) {
    final l = _byId(id);
    if (l == null) return false;
    _replace(Layout(
      id: l.id,
      title: title,
      note: note,
      root: l.root,
      projects: l.projects,
      shapeAt: l.shapeAt,
      labelAt: now(),
      extra: l.extra,
    ));
    return true;
  }

  /// Sets the projects layout [id] is tagged with (part of its label: [Layout.labelAt] moves); false when there is
  /// none.
  bool setProjects(String id, List<String> projects) {
    final l = _byId(id);
    if (l == null) return false;
    _replace(Layout(
      id: l.id,
      title: l.title,
      note: l.note,
      root: l.root,
      projects: List.unmodifiable(projects),
      shapeAt: l.shapeAt,
      labelAt: now(),
      extra: l.extra,
    ));
    return true;
  }

  /// A copy of layout [id] titled [title], right after it in the order, its cells holding the same sessions; not
  /// loaded. Null when there is no such layout.
  String? copy(String id, String title) {
    final l = _byId(id);
    if (l == null) return null;
    final t = now();
    final c = Layout(
      id: _newId(),
      title: title,
      note: l.note,
      root: l.root,
      projects: l.projects,
      shapeAt: t,
      labelAt: t,
      extra: l.extra,
    );
    final order = [for (final x in ordered) x.id];
    panes.order = order..insert(order.indexOf(id) + 1, c.id);
    panes.layouts.insert(panes.layouts.indexOf(l) + 1, c);
    _savePanes();
    return c.id;
  }

  /// Deletes layout [id] (the caller unloads it first). It is kept in `gone` from no earlier than its last change,
  /// so a merge with a copy from before the delete does not bring it back.
  bool delete(String id) {
    final l = _byId(id);
    if (l == null) return false;
    panes.layouts.remove(l);
    panes.order = [for (final x in ordered) x.id];
    panes.gone[id] = max(now(), latestAt(l));
    if (view.focusOf.remove(id) != null) _saveView();
    _savePanes();
    return true;
  }

  /// Moves layout [id] to place [to] in the order (held to the list); false when there is none.
  bool move(String id, int to) {
    final order = [for (final x in ordered) x.id];
    if (!order.remove(id)) return false;
    order.insert(to.clamp(0, order.length), id);
    panes.order = order;
    _savePanes();
    return true;
  }

  void _replace(Layout l) {
    final i = panes.layouts.indexWhere((x) => x.id == l.id);
    panes.layouts[i] = l;
    _savePanes();
  }

  void _saveView() {
    _viewTimer?.cancel();
    _viewTimer = null;
    // Closed: no timer is left behind that nobody flushes; the edit is written now.
    if (_closed) {
      unawaited(_writeView());
      return;
    }
    _viewTimer = Timer(saveDelay, _writeView);
  }

  /// Told after every change to [panes] made here (not after [replacePanes]): the sync sends it.
  void Function()? onPanesChanged;

  /// The layouts taken from the center service: written at once; a loaded layout that is gone is unloaded.
  void replacePanes(PanesDoc p) {
    panes = p;
    if (view.loaded != null && _byId(view.loaded!) == null) {
      view.loaded = null;
      _saveView();
    }
    if (peekKey != null && !keys.contains(peekKey)) peekKey = null;
    unawaited(_writePanes());
  }

  void _savePanes() {
    onPanesChanged?.call();
    _panesTimer?.cancel();
    _panesTimer = null;
    if (_closed) {
      unawaited(_writePanes());
      return;
    }
    _panesTimer = Timer(saveDelay, _writePanes);
  }

  Future<void> _writeView() {
    _viewTimer?.cancel();
    _viewTimer = null;
    return _write(() => view.save(viewDir()), '布局视图');
  }

  Future<void> _writePanes() {
    _panesTimer?.cancel();
    _panesTimer = null;
    return _write(() => panes.save(panesDir()), '布局');
  }

  // The store writes synchronously inside its future; a failure comes back through it (logged, never thrown).
  Future<void> _write(Future<void> Function() save, String what) => save().catchError((Object e) {
        log('rapp: $what没有保存：${e is FileSystemException ? e.message : e}');
      });

  bool _closed = false;

  /// Writes the saves still waiting for [saveDelay]; done once they are on disk.
  Future<void> flush() => Future.wait([
        if (_panesTimer != null) _writePanes(),
        if (_viewTimer != null) _writeView(),
      ]);

  /// [flush], and from now on every save is written at once (the owner is gone: no timer may outlive it).
  Future<void> close() {
    _closed = true;
    return flush();
  }
}
