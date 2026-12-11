// The projects part of every card's menu (card-menu spec §3.3): 「显示在」 with 「所有项目」 or 「选中的项目」, and under the
// latter every project and 自由区, each ticked on its own (ticks take at once, the menu stays open), and 「新项目…」, which
// asks for a name in a small dialog. More than [projectsInlineMax] projects fold into one row, 「显示在 ▸」. While the menu
// is open the card stays where it is in every scope split; when it closes having left the current scope, the foot of
// the stage says so with 撤销 ([withProjectHold], [ScopeToast]). Until every card has its menu, the 「#」 ([TagMark]) still
// opens one with only this part in it ([showTagList], [showDeviceTagList]).
import 'dart:async' show unawaited;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'card_menu.dart' show CardMenu, CardMenuAction, openCardMenuPage, showCardMenu, showCardSubmenu;
import 'controls.dart' show RappButton, RappMenuItem;
import 'main_state.dart';
import 'projects.dart' show orderedProjects;
import 'scope.dart' show Scope, allProjectsTag, freeZoneTag, hasProject, inScope;
import 'tokens.dart';
import 'workspace_store.dart' show AppRef, Project;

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

/// Opens the menu at [at] (global) with only the projects part for a session card ([sessionKey], [app]) or a layout
/// card ([layoutId]), and [extras] (the label menu's rows) as its own items; picking one closes it and hands its value
/// to [onExtra]. Goes once every card hands [showCardMenu] its whole menu.
Future<void> showTagList(BuildContext context, Offset at,
        {required MainState state,
        String? sessionKey,
        AppRef? app,
        String? layoutId,
        List<RappMenuItem<Object>> extras = const [],
        Future<void> Function(Object value)? onExtra}) =>
    showCardMenu(
      context,
      at,
      CardMenu(
        projects: layoutId != null
            ? ProjectTarget.layout(state, layoutId)
            : ProjectTarget.session(state, sessionKey!, app!),
        actions: [
          for (final it in extras)
            if (!it.divider)
              CardMenuAction(
                key: it.key ?? ValueKey(it.label),
                label: it.label,
                enabled: it.enabled && it.value != null,
                onPick: (_, _) => onExtra!(it.value!),
              ),
        ],
      ),
      preview: false,
    );

/// Opens the menu at [at] (global) with only the projects part, for device [deviceId]. Goes once the device column
/// hands [showCardMenu] its whole menu.
Future<void> showDeviceTagList(BuildContext context, Offset at, {required MainState state, required String deviceId}) =>
    showCardMenu(context, at, CardMenu(projects: ProjectTarget.device(state, deviceId)), preview: false);

/// Whose projects a menu's projects part ticks: a session card's ([ProjectTarget.session]), a layout card's
/// ([ProjectTarget.layout]) or a device column's ([ProjectTarget.device]).
class ProjectTarget {
  ProjectTarget.session(this.state, String key, AppRef app)
      : _key = key,
        _app = app,
        _layoutId = null,
        _deviceId = null;
  ProjectTarget.layout(this.state, String layoutId)
      : _key = null,
        _app = null,
        _layoutId = layoutId,
        _deviceId = null;
  ProjectTarget.device(this.state, String deviceId)
      : _key = null,
        _app = null,
        _layoutId = null,
        _deviceId = deviceId;

  final MainState state;
  final String? _key, _layoutId, _deviceId;
  final AppRef? _app;

  /// The session's key, `layout:<id>` or `device:<id>`.
  String get cardId => _layoutId != null
      ? 'layout:$_layoutId'
      : _deviceId != null
          ? 'device:$_deviceId'
          : _key!;

  /// Its tags in full: project ids, [freeZoneTag], [allProjectsTag]. A device's: its projects, its own 自由区 tick and
  /// its 「所有项目」.
  List<String> tags() {
    if (_deviceId case final d?) {
      return [
        ...state.projectsOfDevice(d),
        if (state.deviceInFreeZone(d)) freeZoneTag,
        if (state.deviceEverywhere(d)) allProjectsTag,
      ];
    }
    if (_layoutId case final l?) return state.layoutsInOrder.where((x) => x.id == l).firstOrNull?.projects ?? const [];
    return state.tagsOfSession(_key!);
  }

  /// In 「所有项目」.
  bool get everywhere => _deviceId != null ? state.deviceEverywhere(_deviceId) : state.isEverywhere(cardId);

  void setEverywhere(bool on) =>
      _deviceId != null ? state.setDeviceEverywhere(_deviceId, on) : state.setEverywhere(cardId, on, app: _app);

  /// Whether 自由区 is ticked, when it is a tick of its own (a device's: never implied by having no project); then its
  /// row is always enabled. Null for a card: in 自由区 by having no project, or by [freeZoneTag] beside them.
  bool Function()? get freeOn => _deviceId == null ? null : () => state.deviceInFreeZone(_deviceId);

  void setFree(bool on) {
    if (_deviceId case final d?) return state.setDeviceFreeZone(d, on);
    if (_layoutId case final l?) return state.setLayoutFreeZone(l, on);
    state.setSessionFreeZone(_key!, on);
  }

  /// Ticks project [projectId] ([on]) or unticks it. 自由区 is ticked like any project: a card in no project that gets
  /// one stays in 自由区 too, until 自由区 is unticked.
  void tick(String projectId, bool on) {
    if (_deviceId case final d?) return state.tagDevice(d, projectId, on);
    final wasFree = on && !hasProject(tags(), state.projects);
    if (_layoutId case final l?) {
      state.tagLayout(l, projectId, on);
    } else {
      state.tagSession(_key!, _app!, projectId, on);
    }
    if (wasFree) setFree(true);
  }

  /// 「新项目…」: a project named [name], ticked (a card in no project stays in 自由区 too). Its id; null for an empty name.
  String? create(String name) {
    if (_deviceId case final d?) return state.createAndTag(name, deviceId: d);
    final wasFree = !hasProject(tags(), state.projects);
    final id = state.createAndTag(name, sessionKey: _key, app: _app, layoutId: _layoutId);
    if (id != null && wasFree) setFree(true);
    return id;
  }

  /// The card stays where it is while its menu is open ([MainState.holdInScope]): a card's, not a device column's.
  bool get holds => _deviceId == null;

  /// The card is still there: its layout not deleted, its session listed (open, standby or 常用). A device column
  /// always is.
  bool get exists {
    if (_deviceId != null) return true;
    if (_layoutId case final l?) return state.layoutsInOrder.any((x) => x.id == l);
    return state.listed.any((e) => e.key == _key) || state.favorites.any((a) => a.key == _key);
  }

  /// The card's title, as the toast names it (a device column has no toast: its id).
  String get name {
    if (_deviceId case final d?) return d;
    if (_layoutId case final l?) {
      final ls = state.layoutsInOrder;
      final i = ls.indexWhere((x) => x.id == l);
      return i < 0 ? '' : state.layoutName(ls[i], i);
    }
    return state.listed.where((e) => e.key == _key).firstOrNull?.title ?? _app?.name ?? '';
  }
}

/// Runs [body] (the menu, open, and what was picked from it) with [target]'s card held where it is in every scope
/// split ([ProjectTarget.holds]). When it has left the current project or 自由区 by then, the foot of the stage says so
/// with 撤销 ([name] 已移出 〈项目〉): 撤销 puts 「所有项目」 back if that is what went, else the project's tag (a session's
/// member with its 备注 and place, a layout's tag at its place) or 自由区. A device column says nothing (as before), nor
/// does a card that is gone (deleted, closed): it did not leave the scope, and there is nothing to put back.
Future<void> withProjectHold(ProjectTarget? target, String name, Future<void> Function() body) async {
  if (target == null || !target.holds) return body();
  final state = target.state;
  final scope = state.scope;
  final current = scope.projectId;
  final before = target.tags();
  final inside = scope.filters && inScope(scope, before, state.projects);
  final wasEverywhere = target.everywhere;
  // As the card is in the current project now, for 撤销 to put back.
  final member = current == null || target._layoutId != null ? null : state.memberAt(current, target._key!);
  final place = current == null ? -1 : before.indexOf(current);
  final cardId = target.cardId;
  state.holdInScope(cardId);
  try {
    await body();
  } finally {
    state.releaseHold(cardId);
  }
  if (!inside || state.scope != scope || !target.exists || inScope(scope, target.tags(), state.projects)) return;
  final String where;
  if (current == null) {
    where = MainState.freeZoneLabel;
  } else {
    final project = state.projects.where((p) => p.id == current).firstOrNull;
    if (project == null) return;
    where = project.name;
  }
  state.showToast('$name 已移出 $where', () {
    if (wasEverywhere && !target.everywhere) {
      target.setEverywhere(true);
    } else if (current == null) {
      target.setFree(true);
    } else if (target._layoutId case final l?) {
      state.tagLayout(l, current, true, at: place);
    } else if (member != null) {
      state.restoreMember(current, member.member, member.index);
    } else {
      target.tick(current, true);
    }
  });
}

/// How many projects the menu lists in place; more fold into 「显示在 ▸」 (自由区 not counted).
const projectsInlineMax = 6;

/// The small words beside 「显示在 ▸」: 「所有项目」, the one project's name, 「N 个项目」, or in none 「自由区」 (a card's, or
/// a device's with its own 自由区 tick, [freeOn]) or else 「没选项目」.
String projectsSummary(List<String> tags, List<Project> projects, {bool Function()? freeOn}) {
  if (tags.contains(allProjectsTag)) return '所有项目';
  final mine = [for (final p in projects) if (tags.contains(p.id)) p];
  return switch (mine.length) {
    0 => freeOn == null || freeOn() ? MainState.freeZoneLabel : '没选项目',
    1 => mine.single.name,
    final n => '$n 个项目',
  };
}

/// Asks for a new project's name: one field (Enter makes it), 「取消」 and 「建立」; an empty name keeps it open. The name;
/// null when cancelled.
Future<String?> askNewProjectName(BuildContext context) =>
    showDialog<String>(context: context, builder: (_) => const _NewProjectDialog());

class _NewProjectDialog extends StatefulWidget {
  const _NewProjectDialog();

  @override
  State<_NewProjectDialog> createState() => _NewProjectDialogState();
}

class _NewProjectDialogState extends State<_NewProjectDialog> {
  final _name = TextEditingController();

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _make() {
    final name = _name.text.trim();
    if (name.isNotEmpty) Navigator.pop(context, name);
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        insetPadding: shortWindowDialogInset(context),
        actionsPadding: shortWindowDialogActions(context),
        content: SizedBox(
          width: 280,
          child: TextField(
            key: const Key('tag-new-name'),
            controller: _name,
            autofocus: true,
            maxLines: 1,
            textInputAction: TextInputAction.done,
            decoration: const InputDecoration(hintText: '新项目的名字'),
            onSubmitted: (_) => _make(),
          ),
        ),
        actions: [
          RappButton.secondary(key: const Key('tag-new-cancel'), label: '取消', onPressed: () => Navigator.pop(context)),
          RappButton.secondary(key: const Key('tag-new-ok'), label: '建立', onPressed: _make),
        ],
      );
}

/// The projects part of a card's menu for [target] (spec §3.3): 「显示在」, then 「所有项目」 or 「选中的项目」, one ticked;
/// under 「选中的项目」 every project in project order, 自由区 and 「新项目…」. 「所有项目」 hides that list and keeps its ticks.
/// A pick here keeps the menu open. Unless [expanded], more than [projectsInlineMax] projects fold into one row,
/// 「显示在 ▸」 and where the card is shown: a tap (or the right arrow) turns a phone's sheet to it as a page, or opens it
/// beside the row on a wide window. Nothing without a project.
class ProjectSection extends StatelessWidget {
  const ProjectSection({super.key, required this.target, this.expanded = false});
  final ProjectTarget target;
  final bool expanded;

  static const rowHeight = 44.0;

  /// How far a project row sits in, under 「选中的项目」: its tick lines up with that row's label.
  static const _indent = 26.0;

  Widget _row(BuildContext context,
      {Key? key,
      Key? tickKey,
      required String label,
      required bool on,
      bool enabled = true,
      bool either = false,
      double indent = 0,
      required VoidCallback onTap}) {
    final t = RappTokens.of(context);
    final theme = Theme.of(context);
    final style = (theme.popupMenuTheme.labelTextStyle?.resolve(const {}) ?? theme.textTheme.labelLarge)
        ?.copyWith(color: enabled ? t.text : t.muted);
    return Semantics(
      button: enabled,
      checked: on,
      inMutuallyExclusiveGroup: either,
      child: InkWell(
        key: key,
        onTap: enabled ? onTap : null,
        child: SizedBox(
          height: rowHeight,
          child: Padding(
            padding: EdgeInsets.only(left: 12 + indent, right: 12),
            child: Row(children: [
              SizedBox(width: 18, child: on ? Icon(Icons.check, key: tickKey, size: 18, color: t.text) : null),
              const SizedBox(width: 8),
              Expanded(child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
            ]),
          ),
        ),
      ),
    );
  }

  /// 「显示在 ▸」 in place of the whole part, [summary] at its right.
  Widget _more(BuildContext context, String summary) {
    final t = RappTokens.of(context);
    final theme = Theme.of(context);
    final style = theme.popupMenuTheme.labelTextStyle?.resolve(const {}) ?? theme.textTheme.labelLarge;
    return Builder(builder: (row) {
      void open() {
        final page = ProjectSection(target: target, expanded: true);
        if (openCardMenuPage(row, page)) return;
        final box = row.findRenderObject() as RenderBox?;
        unawaited(showCardSubmenu(row, box == null ? Offset.zero : box.localToGlobal(box.size.topRight(Offset.zero)), page));
      }

      return CallbackShortcuts(
        bindings: {const SingleActivator(LogicalKeyboardKey.arrowRight): open},
        child: Semantics(
          button: true,
          child: InkWell(
            key: const Key('menu-projects-more'),
            onTap: open,
            child: SizedBox(
              height: rowHeight,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: Row(children: [
                  Text('显示在 ▸', style: style?.copyWith(color: t.text)),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(
                      summary,
                      key: const Key('menu-projects-summary'),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      textAlign: TextAlign.end,
                      style: theme.textTheme.bodySmall?.copyWith(color: t.muted),
                    ),
                  ),
                ]),
              ),
            ),
          ),
        ),
      );
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final state = target.state;
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final projects = orderedProjects(state.projects);
        if (projects.isEmpty) return const SizedBox.shrink();
        final all = target.tags();
        if (!expanded && projects.length > projectsInlineMax) {
          return _more(context, projectsSummary(all, projects, freeOn: target.freeOn));
        }
        final everywhere = target.everywhere;
        final tags = [for (final tag in all) if (tag != allProjectsTag) tag];
        final ownFree = target.freeOn;
        final isFree = ownFree != null ? ownFree() : inScope(const Scope.freeZone(), tags, state.projects);
        // In no project a card is in 自由区 anyway: the tick shows it and stays.
        final inProject = hasProject(tags, state.projects);
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Semantics(
              header: true,
              child: Padding(
                key: const Key('menu-projects-title'),
                padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
                child: Text('显示在', style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
              ),
            ),
            _row(
              context,
              key: const Key('menu-everywhere'),
              tickKey: const Key('menu-everywhere-on'),
              label: '所有项目',
              on: everywhere,
              either: true,
              onTap: () => target.setEverywhere(true),
            ),
            _row(
              context,
              key: const Key('menu-chosen'),
              tickKey: const Key('menu-chosen-on'),
              label: '选中的项目',
              on: !everywhere,
              either: true,
              onTap: () => target.setEverywhere(false),
            ),
            if (!everywhere) ...[
              for (final p in projects)
                _row(
                  context,
                  key: Key('tag-row-${p.id}'),
                  tickKey: Key('tag-on-${p.id}'),
                  label: p.name,
                  on: tags.contains(p.id),
                  indent: _indent,
                  onTap: () => target.tick(p.id, !tags.contains(p.id)),
                ),
              _row(
                context,
                key: const Key('tag-row-free-zone'),
                tickKey: const Key('tag-on-free-zone'),
                label: MainState.freeZoneLabel,
                on: isFree,
                enabled: ownFree != null || inProject,
                indent: _indent,
                onTap: () => target.setFree(ownFree != null ? !isFree : !tags.contains(freeZoneTag)),
              ),
              Builder(
                builder: (row) => _row(
                  row,
                  key: const Key('tag-new'),
                  label: '新项目…',
                  on: false,
                  indent: _indent,
                  onTap: () async {
                    final name = await askNewProjectName(row);
                    if (name != null) target.create(name);
                  },
                ),
              ),
            ],
          ],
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
