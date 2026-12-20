// 项目经理 on the phone (ctx-project-pm): the phone has no 项目 tab, so 设置 has a 项目经理 page with every project and
// the same line the desktop shows on the project's card; a tap picks or removes the manager. 自由区 comes first, with
// its 畅想家 (host roles and maze spec §11), who looks after it.
import 'package:flutter/material.dart';

import '../project_pm_model.dart';
import '../ui/gardener_pm.dart';
import '../ui/main_state.dart';
import '../ui/project_pm.dart';
import '../ui/projects.dart' show orderedProjects;
import '../ui/tokens.dart';
import '../ui/workspace_store.dart' show Project;
import 'widgets.dart';
import '../l10n/words.dart';

Future<void> openProjectPmPage(BuildContext context, MainState state) => Navigator.of(context).push(
  MaterialPageRoute<void>(
    builder: (c) => ProjectPmPage(state: state, onBack: () => Navigator.of(c).pop()),
  ),
);

class ProjectPmPage extends StatelessWidget {
  const ProjectPmPage({super.key, required this.state, this.onBack});
  final MainState state;
  final VoidCallback? onBack;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    // Pushed on its own route: the Scaffold gives the rows their Material.
    return Scaffold(
      backgroundColor: t.bg,
      body: PhonePage(
        title: context.phoneWords.pmTitle,
        onBack: onBack,
        child: ListenableBuilder(
          listenable: state,
          builder: (context, _) =>
              ProjectPmList(pms: state.projectPms, projects: orderedProjects(state.projects), info: state.pmDevice),
        ),
      ),
    );
  }
}

/// The page's rows: what it is for, 自由区 and its 畅想家, then each project and its 项目经理.
class ProjectPmList extends StatelessWidget {
  const ProjectPmList({super.key, required this.pms, required this.projects, required this.info});
  final ProjectPms pms;
  final List<Project> projects;
  final PmDevice Function(String id) info;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final title = style?.copyWith(color: t.text, fontWeight: FontWeight.w600);
    return ListView(
      padding: const EdgeInsets.symmetric(horizontal: 16),
      children: [
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Text(
            context.phoneWords.pmIntro,
            style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted),
          ),
        ),
        const SizedBox(height: 8),
        Text(context.uiMWords.overviewFreeZone, key: const Key('pm-page-free-zone'), style: title),
        GardenerLine(pms: pms, info: info, minHeight: phoneTap),
        if (projects.isEmpty) ...[
          const SizedBox(height: 8),
          Text(
            context.phoneWords.pmEmpty,
            key: const Key('pm-page-empty'),
            style: style?.copyWith(color: t.muted),
          ),
        ],
        for (final p in projects) ...[
          const SizedBox(height: 8),
          Text(p.name, style: title),
          ProjectPmLine(pms: pms, project: p.id, projectName: p.name, info: info, minHeight: phoneTap),
        ],
      ],
    );
  }
}
