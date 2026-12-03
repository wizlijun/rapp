// The top bar's 全景 button once there is a project, ahead of the session list: the 全景 icon and the scope's name (a
// project or 自由区; 全部 has none), raised while 全景 shows. Its menu goes to a scope's 全景, with no dividers: 全部 first,
// ↩ the previous project (no keys: ⌃⌘← / ⌃⌘→ step through the rows instead, shown on the two rows they go to), then
// 自由区 at the top of the projects (pinned first); the current scope's row opens 全景, or in 全景 goes back to the window. In a project or 自由区 a dot says something outside waits: by the name, and on the
// row of where it waits. A tap on the icon itself goes straight to the scope's 全景 (or back, like the plain 全景
// button); the name and the ▾ open the menu. With no project the bar has the plain 全景 button instead.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'main_state.dart';
import 'controls.dart';
import 'projects.dart';
import 'scope.dart';
import 'scope_keys.dart';
import 'tokens.dart';

class ProjectMenu extends StatelessWidget {
  const ProjectMenu({super.key, required this.state, this.compact = false, this.width = fullWidth});

  final MainState state;

  /// No room for the name: the icon and the ▾, the name in the tooltip.
  final bool compact;

  /// The widest the button may be with the name ([namedMinWidth] to [fullWidth]); the name is cut short to fit.
  final double width;

  /// The button's widest with the name, and its width without.
  static const fullWidth = 160.0;
  static const compactWidth = 48.0;

  /// The narrowest the button carries the name in: the icon, the ▾ and about four letters.
  static const namedMinWidth = 96.0;

  /// Shown once there is a project: with it, 全部 and 自由区 are already three to pick from.
  static bool shows(MainState state) => state.projects.isNotEmpty;

  /// The menu's values for 全部, 自由区 and ↩; project ids never start with a NUL.
  static const allValue = '\u0000all';
  static const freeZoneValue = '\u0000freeZone';
  static const backValue = '\u0000back';

  /// Each choice's icon: 全部 every app, a project a workspace, 自由区 open land.
  static const allIcon = Icons.apps;
  static const projectIcon = Icons.workspaces_outlined;
  static const freeZoneIcon = Icons.landscape_outlined;

  /// The button's icon: 全景's, whatever it is narrowed to.
  static const buttonIcon = Icons.grid_view;

  /// The button carries a name: in a project or 自由区, not in 全部.
  static bool named(MainState state) => state.scope.filters;

  /// What the button names: the current project, 自由区, or 全部.
  static String labelOf(MainState state) {
    if (state.freeZone) return MainState.freeZoneLabel;
    return state.projects.where((p) => p.id == state.currentProject).firstOrNull?.name ?? MainState.allLabel;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final label = labelOf(state);
    final now = state.freeZone ? freeZoneValue : state.currentProject ?? allValue;
    final scope = state.scope;
    // One pass over 需要你 (each accessor recomputes it): who waits, and whether any of it is outside the scope.
    // In 全部 nothing is outside, so no dots at all.
    final waiting = <String>{};
    var freeWaiting = false, outside = false;
    if (scope.filters) {
      for (final n in state.needs) {
        final tags = state.tagsOfNeed(n);
        if (tags == null) continue;
        if (inScope(const Scope.freeZone(), tags, state.projects)) freeWaiting = true;
        waiting.addAll(tags);
        if (!inScope(scope, tags, state.projects)) outside = true;
      }
    }
    Widget dot(String key) => Container(
          key: Key(key),
          width: 6,
          height: 6,
          decoration: BoxDecoration(color: t.accent, shape: BoxShape.circle),
        );
    // The rows ⌃⌘← and ⌃⌘→ go to carry their keys (this device's, where it has a keyboard).
    final prev = state.scopeAt(-1), next = state.scopeAt(1);
    String? keyOf(Scope s) => s == next ? scopeKeyLabel(1) : (s == prev ? scopeKeyLabel(-1) : null);
    RappMenuItem<String> row(String key, String value, Scope scope, IconData icon, String name, {String? dotKey}) {
      final keys = keyOf(scope);
      return RappMenuItem<String>(
        key: Key(key),
        value: value,
        label: name,
        lead: Icon(icon, size: 18, color: value == now ? t.text : t.muted),
        trailing: dotKey == null && keys == null
            ? null
            : Row(mainAxisSize: MainAxisSize.min, children: [
                if (dotKey != null) Padding(padding: const EdgeInsets.only(left: 8), child: dot(dotKey)),
                if (keys != null)
                  Padding(
                    padding: const EdgeInsets.only(left: 12),
                    child: Text(keys, key: Key('$key-keys'), style: TextStyle(color: t.muted)),
                  ),
              ]),
      );
    }
    final back = state.projects.where((p) => p.id == state.previousProject).firstOrNull;
    final names = '全景：$label${outside ? '，其他有等你' : ''}';
    // 全部 has no name on the button: the icon and the ▾.
    final bare = compact || !named(state);
    // The icon goes straight to the scope's 全景 (or back from it, as the plain 全景 button does); the rest of the
    // button, the name and the ▾, opens the menu.
    final icon = GestureDetector(
      key: const Key('project-menu-overview'),
      behavior: HitTestBehavior.opaque,
      onTap: state.toggleOverview,
      child: Icon(buttonIcon, key: const Key('project-menu-icon'), size: 18, color: t.muted),
    );
    return Tooltip(
      message: names,
      child: Semantics(
        key: const Key('project-menu'),
        button: true,
        selected: state.overview,
        label: names,
        excludeSemantics: true,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: bare ? compactWidth : width),
          child: RappDropdown<String>(
            current: now,
            // Raised while 全景 shows, as the plain 全景 button is.
            selected: state.overview,
            padding: bare ? const EdgeInsets.only(left: 4, right: 2) : null,
            // Room for a row's keys beside a project name.
            menuConstraints: (w) => BoxConstraints(minWidth: math.max(w, 112), maxWidth: math.max(w, 360)),
            label: Row(mainAxisSize: MainAxisSize.min, children: [
              // No room by the name when compact: the dot sits on the icon's corner.
              if (bare && outside)
                Stack(clipBehavior: Clip.none, children: [
                  icon,
                  Positioned(right: -2, top: -2, child: dot('project-menu-dot')),
                ])
              else
                icon,
              if (!bare) ...[
                const SizedBox(width: 6),
                Flexible(
                  child: Text(label,
                      key: const Key('project-menu-label'), maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis),
                ),
                if (outside) ...[const SizedBox(width: 6), dot('project-menu-dot')],
              ],
            ]),
            // 全部 first, easy to hit; no dividers between the rows.
            items: [
              row('project-row-all', allValue, const Scope.all(), allIcon, MainState.allLabel),
              if (back != null)
                RappMenuItem<String>(
                  key: const Key('project-row-back'),
                  value: backValue,
                  label: '↩ ${back.name}',
                ),
              row('project-row-free-zone', freeZoneValue, const Scope.freeZone(), freeZoneIcon, MainState.freeZoneLabel,
                  dotKey: !state.freeZone && freeWaiting ? 'project-dot-free-zone' : null),
              for (final p in orderedProjects(state.projects))
                row('project-row-${p.id}', p.id, Scope.project(p.id), projectIcon, p.name,
                    dotKey: p.id != state.currentProject && waiting.contains(p.id) ? 'project-dot-${p.id}' : null),
            ],
            onSelected: (pick) {
              // The current scope: its 全景, or from 全景 back to the window.
              if (pick == now) return state.toggleOverview();
              if (pick == backValue) return state.backToPreviousProject();
              if (pick == allValue) return state.leaveProject();
              if (pick == freeZoneValue) return state.switchFreeZone();
              state.switchProject(pick);
            },
          ),
        ),
      ),
    );
  }
}
