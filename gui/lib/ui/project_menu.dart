// The top bar's scope control, ahead of the session list: the button names the scope (a project, 全部 or 自由区),
// and its menu switches: 自由区 at the top, ↩ the previous project (with its keys), each project (pinned first), then 全部.
// In a project or 自由区 a dot says something outside waits: by the name, and on the row of where it waits.
// It shows once there is a project.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'main_state.dart';
import 'controls.dart';
import 'projects.dart';
import 'scope.dart';
import 'scope_keys.dart';
import 'tokens.dart';

class ProjectMenu extends StatelessWidget {
  const ProjectMenu({super.key, required this.state, this.compact = false});

  final MainState state;

  /// No room for the name: the icon and the ▾, the name in the tooltip.
  final bool compact;

  /// The button's widest with the name, and its width without.
  static const fullWidth = 160.0;
  static const compactWidth = 48.0;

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

  /// The button's icon: the working sphere, whatever it is narrowed to.
  static const buttonIcon = Icons.workspaces_outlined;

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
        tags.isEmpty ? freeWaiting = true : waiting.addAll(tags);
        if (!inScope(scope, tags, state.projects)) outside = true;
      }
    }
    Widget dot(String key) => Container(
          key: Key(key),
          width: 6,
          height: 6,
          decoration: BoxDecoration(color: t.accent, shape: BoxShape.circle),
        );
    RappMenuItem<String> row(String key, String value, IconData icon, String name, {String? dotKey}) =>
        RappMenuItem<String>(
          key: Key(key),
          value: value,
          label: name,
          lead: Icon(icon, size: 18, color: value == now ? t.text : t.muted),
          trailing: dotKey == null ? null : Padding(padding: const EdgeInsets.only(left: 8), child: dot(dotKey)),
        );
    final back = state.projects.where((p) => p.id == state.previousProject).firstOrNull;
    final names = '项目：$label${outside ? '，其他有等你' : ''}';
    final icon = Icon(buttonIcon, key: const Key('project-menu-icon'), size: 18, color: t.muted);
    return Tooltip(
      message: names,
      child: Semantics(
        key: const Key('project-menu'),
        button: true,
        label: names,
        excludeSemantics: true,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: compact ? compactWidth : fullWidth),
          child: RappDropdown<String>(
            current: now,
            padding: compact ? const EdgeInsets.only(left: 4, right: 2) : null,
            // Room for the ↩ row's keys beside a project name.
            menuConstraints: (w) => BoxConstraints(minWidth: math.max(w, 112), maxWidth: math.max(w, 360)),
            label: Row(mainAxisSize: MainAxisSize.min, children: [
              // No room by the name when compact: the dot sits on the icon's corner.
              if (compact && outside)
                Stack(clipBehavior: Clip.none, children: [
                  icon,
                  Positioned(right: -2, top: -2, child: dot('project-menu-dot')),
                ])
              else
                icon,
              if (!compact) ...[
                const SizedBox(width: 6),
                Flexible(child: Text(label, key: const Key('project-menu-label'))),
                if (outside) ...[const SizedBox(width: 6), dot('project-menu-dot')],
              ],
            ]),
            items: [
              row('project-row-free-zone', freeZoneValue, freeZoneIcon, MainState.freeZoneLabel,
                  dotKey: !state.freeZone && freeWaiting ? 'project-dot-free-zone' : null),
              const RappMenuItem<String>.divider(),
              if (back != null) ...[
                RappMenuItem<String>(
                  key: const Key('project-row-back'),
                  value: backValue,
                  label: '↩ ${back.name}',
                  trailing: Padding(
                    padding: const EdgeInsets.only(left: 12),
                    child: Text(scopeShortcutLabel, style: TextStyle(color: t.muted)),
                  ),
                ),
                const RappMenuItem<String>.divider(),
              ],
              for (final p in orderedProjects(state.projects))
                row('project-row-${p.id}', p.id, projectIcon, p.name,
                    dotKey: p.id != state.currentProject && waiting.contains(p.id) ? 'project-dot-${p.id}' : null),
              const RappMenuItem<String>.divider(),
              row('project-row-all', allValue, allIcon, MainState.allLabel),
            ],
            onSelected: (pick) {
              if (pick == now) return;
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
