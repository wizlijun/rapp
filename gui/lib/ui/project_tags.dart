// The 「#」 at the right end of every card (scope spec §5.1): how many projects the card is tagged with, and a tap opens
// the tick list of all projects and 自由区, each ticked on its own (ticks take at once, the list stays open; 「新项目…」 at its foot). A right-click or a
// long-press on the card opens the same list with the card's label items under it. While the list is open the card
// stays where it is in every scope split; when it closes having taken the current project off, the foot of the stage
// says so with 撤销 ([ScopeToast]).
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'controls.dart' show RappButton, RappMenuItem;
import 'main_state.dart';
import 'projects.dart' show orderedProjects;
import 'scope.dart' show Scope, freeZoneTag, hasProject, inScope;
import 'tokens.dart';
import 'workspace_store.dart' show AppRef;

/// The quiet mark: 「#」 for one project, 「#N」 for N ≥ 2, a 「#」 in the line colour for none; 44 square to touch.
class TagMark extends StatelessWidget {
  const TagMark({super.key, required this.count, required this.onTap, this.markKey});

  /// The projects the card is tagged with.
  final int count;

  /// A tap, at its global position (where the list opens).
  final ValueChanged<Offset> onTap;

  /// The key of the tap target.
  final Key? markKey;

  static const size = 44.0;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final word = count >= 2 ? '#$count' : '#';
    return Semantics(
      button: true,
      label: count == 0 ? '项目：没有' : '项目：$count 个',
      child: GestureDetector(
        key: markKey,
        behavior: HitTestBehavior.opaque,
        onTapUp: (d) => onTap(d.globalPosition),
        child: SizedBox.square(
          dimension: size,
          child: Center(
            child: ExcludeSemantics(
              child: Text(word, style: TextStyle(color: count == 0 ? t.line : t.muted)),
            ),
          ),
        ),
      ),
    );
  }
}

/// Opens the tick list at [at] (global) for a session card ([sessionKey], [app]) or a layout card ([layoutId]):
/// every project in project order, ticked where the card has it; a tap ticks or unticks at once and the list stays;
/// 「新项目…」 names a new one and ticks it. [extras] (the label menu's rows) follow under a rule; picking one closes the
/// list and hands its value to [onExtra]. A tap outside or Esc closes it. Done once it is closed.
Future<void> showTagList(BuildContext context, Offset at,
    {required MainState state,
    String? sessionKey,
    AppRef? app,
    String? layoutId,
    List<RappMenuItem<Object>> extras = const [],
    Future<void> Function(Object value)? onExtra}) async {
  assert(layoutId != null || (sessionKey != null && app != null));
  final cardId = layoutId != null ? 'layout:$layoutId' : sessionKey!;
  List<String> tags() => layoutId != null
      ? state.layoutsInOrder.where((l) => l.id == layoutId).firstOrNull?.projects ?? const []
      : state.tagsOfSession(sessionKey!);
  void setFree(bool on) =>
      layoutId != null ? state.setLayoutFreeZone(layoutId, on) : state.setSessionFreeZone(sessionKey!, on);
  // 自由区 is ticked like any project: a card in no project that gets one stays in 自由区 too, until 自由区 is unticked.
  void tag(String project, bool on) {
    final wasFree = on && !hasProject(tags(), state.projects);
    layoutId != null ? state.tagLayout(layoutId, project, on) : state.tagSession(sessionKey!, app!, project, on);
    if (wasFree) setFree(true);
  }
  String? create(String n) {
    final wasFree = !hasProject(tags(), state.projects);
    final id = state.createAndTag(n, sessionKey: sessionKey, app: app, layoutId: layoutId);
    if (id != null && wasFree) setFree(true);
    return id;
  }
  final name = _cardName(state, sessionKey: sessionKey, app: app, layoutId: layoutId);
  final current = state.currentProject;
  final had = current != null && tags().contains(current);
  // In 自由区 the card leaves it when 自由区 is unticked beside its projects: the same line says so.
  final hadFree = state.freeZone && inScope(const Scope.freeZone(), tags(), state.projects);
  // As the card is in the current project now, for 撤销 to put back: the session's member with its 备注 and place,
  // or the layout's tag at its place.
  final member = current == null || layoutId != null ? null : state.memberAt(current, sessionKey!);
  final place = current == null ? -1 : tags().indexOf(current);
  final nav = Navigator.of(context);
  final themes = InheritedTheme.capture(from: context, to: nav.context);
  final box = nav.context.findRenderObject() as RenderBox?;
  final local = box == null ? at : box.globalToLocal(at);
  state.holdInScope(cardId);
  try {
    final picked = await nav.push(_TagListRoute(
      at: local,
      label: MaterialLocalizations.of(context).modalBarrierDismissLabel,
      builder: (_) => themes.wrap(_TagList(
        state: state,
        tags: tags,
        onTick: tag,
        onFreeZone: setFree,
        onCreate: create,
        extras: extras,
      )),
    ));
    // The card stays put until what was picked (a dialog) is done with.
    if (picked != null) await onExtra?.call(picked);
  } finally {
    state.releaseHold(cardId);
  }
  // Took the current project off: it is in 「其他」 now, and the foot of the stage says so (scope spec §5.1).
  if (had && state.currentProject == current && !tags().contains(current)) {
    final project = state.projects.where((p) => p.id == current).firstOrNull;
    if (project != null) {
      state.showToast('$name 已移出 ${project.name}', () {
        if (layoutId != null) {
          state.tagLayout(layoutId, current, true, at: place);
        } else if (member != null) {
          state.restoreMember(current, member.member, member.index);
        } else {
          tag(current, true);
        }
      });
    }
  } else if (hadFree && state.freeZone && !inScope(const Scope.freeZone(), tags(), state.projects)) {
    state.showToast('$name 已移出 ${MainState.freeZoneLabel}', () => setFree(true));
  }
}

/// Opens the tick list at [at] (global) for device [deviceId]: the same rows as a card's (every project in project
/// order, 自由区, 「新项目…」), ticked where the device is tagged; a tap ticks or unticks at once and the list stays
/// (project-devices spec). A device's tag only keeps its column on that scope's 全景, so its 自由区 is a tick of its own:
/// never implied by having no project. Done once it is closed.
Future<void> showDeviceTagList(BuildContext context, Offset at, {required MainState state, required String deviceId}) async {
  final nav = Navigator.of(context);
  final themes = InheritedTheme.capture(from: context, to: nav.context);
  final box = nav.context.findRenderObject() as RenderBox?;
  final local = box == null ? at : box.globalToLocal(at);
  await nav.push(_TagListRoute(
    at: local,
    label: MaterialLocalizations.of(context).modalBarrierDismissLabel,
    builder: (_) => themes.wrap(_TagList(
      state: state,
      tags: () => state.projectsOfDevice(deviceId),
      onTick: (project, on) => state.tagDevice(deviceId, project, on),
      onFreeZone: (on) => state.setDeviceFreeZone(deviceId, on),
      freeOn: () => state.deviceInFreeZone(deviceId),
      onCreate: (n) => state.createAndTag(n, deviceId: deviceId),
      extras: const [],
    )),
  ));
}

/// The card's title as its list shows it.
String _cardName(MainState state, {String? sessionKey, AppRef? app, String? layoutId}) {
  if (layoutId != null) {
    final ls = state.layoutsInOrder;
    final i = ls.indexWhere((l) => l.id == layoutId);
    return i < 0 ? '' : state.layoutName(ls[i], i);
  }
  return state.listed.where((e) => e.key == sessionKey).firstOrNull?.title ?? app?.name ?? '';
}

/// The list as a popup: no shade, gone on a tap outside or Esc, laid at [at] and kept on screen.
class _TagListRoute extends PopupRoute<Object> {
  _TagListRoute({required this.at, required this.label, required this.builder});
  final Offset at;
  final String label;
  final WidgetBuilder builder;

  @override
  Color? get barrierColor => null;

  @override
  bool get barrierDismissible => true;

  @override
  String? get barrierLabel => label;

  @override
  Duration get transitionDuration => Duration.zero;

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) =>
      CustomSingleChildLayout(delegate: _At(at), child: Builder(builder: builder));
}

class _At extends SingleChildLayoutDelegate {
  _At(this.at);
  final Offset at;
  static const margin = 8.0;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) =>
      BoxConstraints.loose(constraints.biggest).deflate(const EdgeInsets.all(margin));

  @override
  Offset getPositionForChild(Size size, Size child) {
    var x = at.dx, y = at.dy;
    if (x + child.width > size.width - margin) x = size.width - margin - child.width;
    if (y + child.height > size.height - margin) y = at.dy - child.height;
    return Offset(math.max(margin, x), math.max(margin, y));
  }

  @override
  bool shouldRelayout(_At old) => old.at != at;
}

class _TagList extends StatefulWidget {
  const _TagList({
    required this.state,
    required this.tags,
    required this.onTick,
    required this.onFreeZone,
    this.freeOn,
    required this.onCreate,
    required this.extras,
  });
  final MainState state;
  final List<String> Function() tags;
  final void Function(String project, bool on) onTick;

  /// Null: no 自由区 row.
  final ValueChanged<bool>? onFreeZone;

  /// Whether 自由区 is ticked, when it is a tick of its own (a device's list): then the row is always enabled. Null:
  /// a card's, in 自由区 by having no project, or by [freeZoneTag] beside them.
  final bool Function()? freeOn;

  /// Null: no 「新项目…」 row.
  final String? Function(String name)? onCreate;
  final List<RappMenuItem<Object>> extras;

  @override
  State<_TagList> createState() => _TagListState();
}

class _TagListState extends State<_TagList> {
  var _naming = false;
  final _name = TextEditingController();

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _create(String v) {
    if (widget.onCreate?.call(v) == null) return;
    _name.clear();
    setState(() => _naming = false);
  }

  static const rowHeight = 44.0, width = 240.0;

  Widget _row(BuildContext context,
      {Key? key, Key? tickKey, required String label, bool? on, bool enabled = true, required VoidCallback? onTap}) {
    final t = RappTokens.of(context);
    final theme = Theme.of(context);
    final style = (theme.popupMenuTheme.labelTextStyle?.resolve(const {}) ?? theme.textTheme.labelLarge)
        ?.copyWith(color: enabled ? t.text : t.muted);
    return Semantics(
      button: enabled,
      checked: on,
      child: InkWell(
        key: key,
        onTap: enabled ? onTap : null,
        child: SizedBox(
          height: rowHeight,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: Row(children: [
              if (on != null) ...[
                SizedBox(
                  width: 18,
                  child: on ? Icon(Icons.check, key: tickKey, size: 18, color: t.text) : null,
                ),
                const SizedBox(width: 8),
              ],
              Expanded(child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
            ]),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final menu = Theme.of(context).popupMenuTheme;
    return ListenableBuilder(
      listenable: widget.state,
      builder: (context, _) {
        final tags = widget.tags();
        final ownFree = widget.freeOn;
        final isFree = ownFree != null ? ownFree() : inScope(const Scope.freeZone(), tags, widget.state.projects);
        // In no project a card is in 自由区 anyway: the tick shows it and stays.
        final inProject = hasProject(tags, widget.state.projects);
        return Material(
          key: const Key('tag-list'),
          color: menu.color ?? t.bg,
          shape: menu.shape,
          elevation: menu.elevation ?? 8,
          shadowColor: menu.shadowColor,
          clipBehavior: Clip.antiAlias,
          child: SizedBox(
            width: width,
            child: SingleChildScrollView(
              padding: const EdgeInsets.symmetric(vertical: 4),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final p in orderedProjects(widget.state.projects))
                    _row(
                      context,
                      key: Key('tag-row-${p.id}'),
                      tickKey: Key('tag-on-${p.id}'),
                      label: p.name,
                      on: tags.contains(p.id),
                      onTap: () => widget.onTick(p.id, !tags.contains(p.id)),
                    ),
                  if (widget.onFreeZone case final onFreeZone?)
                    _row(
                      context,
                      key: const Key('tag-row-free-zone'),
                      tickKey: const Key('tag-on-free-zone'),
                      label: MainState.freeZoneLabel,
                      on: isFree,
                      enabled: ownFree != null || inProject,
                      onTap: () => onFreeZone(ownFree != null ? !isFree : !tags.contains(freeZoneTag)),
                    ),
                  if (widget.onCreate == null)
                    const SizedBox.shrink()
                  else if (_naming)
                    Padding(
                      padding: const EdgeInsets.fromLTRB(12, 2, 12, 6),
                      child: TextField(
                        key: const Key('tag-new-name'),
                        controller: _name,
                        autofocus: true,
                        maxLines: 1,
                        textInputAction: TextInputAction.done,
                        decoration: const InputDecoration(hintText: '新项目的名字', isDense: true),
                        onSubmitted: _create,
                      ),
                    )
                  else
                    _row(context,
                        key: const Key('tag-new'), label: '新项目…', onTap: () => setState(() => _naming = true)),
                  if (widget.extras.isNotEmpty) Divider(height: 9, thickness: 1, color: t.line),
                  for (final it in widget.extras)
                    if (it.divider)
                      Divider(height: 9, thickness: 1, color: t.line)
                    else
                      _row(
                        context,
                        key: it.key,
                        label: it.label,
                        enabled: it.enabled && it.value != null,
                        onTap: () => Navigator.pop(context, it.value),
                      ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

/// The toast at the foot of the stage: one line and 撤销, while [MainState.toast] lasts.
class ScopeToast extends StatelessWidget {
  const ScopeToast({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final toast = state.toast;
        if (toast == null) return const SizedBox.shrink();
        return Semantics(
          liveRegion: true,
          container: true,
          child: Container(
            key: const Key('toast'),
            padding: const EdgeInsets.only(left: 12, right: 4),
            decoration: t.panelBox().copyWith(border: Border.all(color: t.line)),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              Flexible(
                child: Text('${toast.text} · ', maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text)),
              ),
              RappButton.quiet(key: const Key('toast-undo'), label: '撤销', onPressed: toast.undo),
            ]),
          ),
        );
      },
    );
  }
}
