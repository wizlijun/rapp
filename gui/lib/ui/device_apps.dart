// A device's apps in groups, for the overview's 打开应用 menu (spec 2026-11-25-rapp-overview-open-apps-design) and
// the device page. 终端 with the terminal apps it folds in, then 屏幕, then the apps ranked (plan
// 2026-12-04-rapp-pick-apps): ★ 常用 → 经常打开 → 正在运行 → 最近打开过, then the other apps installed on a Mac
// (plan 2026-12-04-rapp-installed-apps).
import '../hub_client.dart';
import '../term/term_id.dart';
import 'app_opens.dart';
import 'terms_entry.dart';

/// How many apps 经常打开 lists; the other apps opened before follow under 最近打开过.
const frequentMax = 8;

const groupFavorites = '常用';
const groupFrequent = '经常打开';
const groupRunning = '正在运行';
const groupRecent = '最近打开过';
const groupOthers = '其他应用';

/// Said on a row whose app is not running now.
const notRunningWord = '没在运行';

class DeviceAppGroup {
  const DeviceAppGroup(this.title, this.apps, {this.idle = const {}});
  final String title;
  final List<HubApp> apps;

  /// One of the ranked groups below 终端 and 屏幕.
  bool get ranked => const {groupFavorites, groupFrequent, groupRunning, groupRecent, groupOthers}.contains(title);

  /// The ids of [apps] that are not running now: a tap starts them.
  final Set<String> idle;

  bool running(HubApp a) => !idle.contains(a.app);
}

/// [apps] null = not probed yet. A group with nothing in it is left out.
/// [favorites] are this device's ★ apps in their order, [opened] its apps opened before (any order); [launch]: the
/// device starts an app that is not running when asked by its id (macOS, Windows), so those are offered too, and so
/// are its [installed] apps (a Mac that lists them).
List<DeviceAppGroup> deviceAppGroups(AppList? apps, TermList? terms,
    {List<HubApp> favorites = const [],
    List<OpenedApp> opened = const [],
    List<InstalledApp> installed = const [],
    bool launch = false}) {
  final entry = showsTermsEntry(terms);
  final graphical = apps?.capabilities?['graphical'] != false;
  final applications = graphical && apps?.capabilities?['applications'] != false;
  final all = graphical ? apps?.apps ?? const <HubApp>[] : const <HubApp>[];
  final screen = [for (final a in all) if (a.app == 'desktop:') a];
  final term = [
    if (entry) const HubApp(termsEntry, termsEntryName),
    if (entry && applications) ...terminalAppsOf(all),
  ];
  return [
    if (term.isNotEmpty) DeviceAppGroup('终端', term),
    if (screen.isNotEmpty) DeviceAppGroup('屏幕', screen),
    if (apps != null)
      ...rankedAppGroups(all,
          entry: entry, favorites: favorites, opened: opened, installed: installed, launch: launch && applications),
  ];
}

/// The apps below 终端 and 屏幕: [running] as the device listed them, ranked with [favorites] and [opened]; with
/// [launch], the [installed] apps not listed above come last under 其他应用, the most recently used first.
List<DeviceAppGroup> rankedAppGroups(List<HubApp> running,
    {required bool entry,
    List<HubApp> favorites = const [],
    List<OpenedApp> opened = const [],
    List<InstalledApp> installed = const [],
    bool launch = false}) {
  bool listed(String app) =>
      app != termsEntry && !isTermApp(app) && !app.startsWith('desktop:') && !(entry && terminalApps.contains(app));
  final live = {for (final a in running) if (listed(a.app)) a.app: a};
  final names = <String, String>{
    for (final a in opened) if (a.name.isNotEmpty && a.name != a.app) a.app: a.name,
    for (final f in favorites) if (f.name.isNotEmpty && f.name != f.app) f.app: f.name,
    // The device's own name for an installed app is the one it shows now.
    for (final a in installed) if (a.name.isNotEmpty && a.name != a.app) a.app: a.name,
  };
  final systemUses = {for (final a in installed) a.app: a.uses};
  final shown = <String>{};
  final idle = <String>{};
  // The app as a row: the running one's name first, then a kept name that is not just the id.
  HubApp? take(String app, String name) {
    if (!listed(app) || shown.contains(app)) return null;
    final now = live[app];
    if (now == null && !launch) return null;
    shown.add(app);
    if (now != null) return now;
    idle.add(app);
    return HubApp(app, names[app] ?? name);
  }

  final favs = [for (final f in favorites) ?take(f.app, f.name)];
  // rApp's own count first; a tie goes to the system's use count, then to the latest open from here.
  int uses(String app) => systemUses[app] ?? 0;
  final byCount = [...opened]
    ..sort((a, b) => a.count != b.count
        ? b.count.compareTo(a.count)
        : uses(a.app) != uses(b.app)
            ? uses(b.app).compareTo(uses(a.app))
            : b.last.compareTo(a.last));
  final frequent = <HubApp>[];
  for (final a in byCount) {
    if (frequent.length == frequentMax) break;
    if (take(a.app, a.name) case final row?) frequent.add(row);
  }
  final now = [for (final a in running) ?take(a.app, a.name)];
  final byLast = [...opened]..sort((a, b) => b.last.compareTo(a.last));
  final recent = [for (final a in byLast) ?take(a.app, a.name)];
  final byUse = [...installed]
    ..sort((a, b) => a.last != b.last
        ? b.last.compareTo(a.last)
        : a.uses != b.uses
            ? b.uses.compareTo(a.uses)
            : a.name.toLowerCase().compareTo(b.name.toLowerCase()));
  final others = [for (final a in byUse) ?take(a.app, a.name)];
  Set<String> idleOf(List<HubApp> rows) => {for (final a in rows) if (idle.contains(a.app)) a.app};
  return [
    if (favs.isNotEmpty) DeviceAppGroup(groupFavorites, favs, idle: idleOf(favs)),
    if (frequent.isNotEmpty) DeviceAppGroup(groupFrequent, frequent, idle: idleOf(frequent)),
    if (now.isNotEmpty) DeviceAppGroup(groupRunning, now),
    if (recent.isNotEmpty) DeviceAppGroup(groupRecent, recent, idle: idleOf(recent)),
    if (others.isNotEmpty) DeviceAppGroup(groupOthers, others, idle: idleOf(others)),
  ];
}

/// The rows whose name, or the title it is shown with ([shownAs], a label's), holds [query] (trimmed, any case);
/// empty groups go, titles stay as they were.
List<DeviceAppGroup> filterAppGroups(List<DeviceAppGroup> groups, String query, {String Function(HubApp)? shownAs}) {
  final q = query.trim().toLowerCase();
  if (q.isEmpty) return groups;
  bool hits(HubApp a) => a.name.toLowerCase().contains(q) || (shownAs?.call(a).toLowerCase().contains(q) ?? false);
  return [
    for (final g in groups)
      if (g.apps.where(hits).toList() case final hit when hit.isNotEmpty)
        DeviceAppGroup(g.title, hit, idle: g.idle),
  ];
}
