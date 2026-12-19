// Tray and Dock menus: one group per host, its open sessions (marked ●) then its idle 常用.
// The tray adds 显示 rApp and 退出 around them; the Dock has its own (system) items for those.
import 'package:tray_manager/tray_manager.dart';

import 'l10n/root/root_now.dart';
import 'ui/lamp.dart';
import 'ui/main_state.dart';
import 'ui/pinned_cards.dart';
import 'ui/session_model.dart';
import 'ui/workspace_store.dart';

const sessionKeyPrefix = 'session:';
const favKeyPrefix = 'fav:';

/// The [SessionEntry.key] behind a menu item key, or null for other items.
String? sessionKeyOf(String? itemKey) =>
    itemKey != null && itemKey.startsWith(sessionKeyPrefix) ? itemKey.substring(sessionKeyPrefix.length) : null;

/// The [AppRef.key] behind a menu item key, or null for other items.
String? favKeyOf(String? itemKey) =>
    itemKey != null && itemKey.startsWith(favKeyPrefix) ? itemKey.substring(favKeyPrefix.length) : null;

/// A tray or Dock item. A session item raises a detached session's own window, or shows the main window on it; a
/// 常用 item opens that app (or switches to it). Stale keys do nothing. While the app is locked every item but 退出 only
/// shows the window, with the lock screen: no session, window or app comes out from here.
void menuClick(MainState state, String? key, {required void Function() show, required void Function() quit}) {
  if (state.appLocked && key != 'quit') {
    show();
    return;
  }
  switch (key) {
    case 'show':
      show();
      return;
    case 'quit':
      quit();
      return;
  }
  final session = sessionKeyOf(key);
  if (session != null) {
    if (!state.entries.any((e) => e.key == session)) return;
    if (state.raiseIfDetached(session)) return;
    show();
    state.select(session);
    return;
  }
  final fav = favKeyOf(key);
  if (fav != null) {
    final f = state.favorites.where((a) => a.key == fav).firstOrNull;
    if (f == null) return;
    show();
    state.openOrSwitch(f.device, f.bundle, f.name);
  }
}

/// A favourite as the menus list it: its host's name, and whether that host is offline (greyed).
class MenuFavorite {
  const MenuFavorite(this.app, {required this.host, required this.offline});
  final AppRef app;
  final String host;
  final bool offline;
}

List<MenuFavorite> menuFavorites(List<AppRef> idle,
        {required String Function(String id) hostName, required bool Function(String id) offline}) =>
    [for (final a in idle) MenuFavorite(a, host: hostName(a.device), offline: offline(a.device))];

/// [folded]: the devices the user folded on 全景 (SF-261212-11); neither menu lists them or what is on them.
List<MenuItem> trayItems(List<SessionEntry> sessions,
        {List<MenuFavorite> favorites = const [], Set<String> folded = const {}}) =>
    [
      MenuItem(key: 'show', label: rootNow.trayMenuShow),
      MenuItem.separator(),
      ..._body(sessions, favorites, folded),
      MenuItem.separator(),
      MenuItem(key: 'quit', label: rootNow.trayMenuQuit),
    ];

List<MenuItem> dockItems(List<SessionEntry> sessions,
        {List<MenuFavorite> favorites = const [], Set<String> folded = const {}}) =>
    _body(sessions, favorites, folded);

/// One group per device, ordered by host name (stable). Within it the open sessions by title, each
/// marked ●, then the idle favourites in favourite order. A host's header says （离线） when its
/// favourites know it is offline; those are greyed, the sessions stay clickable.
List<MenuItem> _body(List<SessionEntry> allSessions, List<MenuFavorite> allFavorites, Set<String> folded) {
  final sessions = [for (final e in allSessions) if (!folded.contains(e.id)) e];
  // A ★ with a session listed here is that session's line, not a second one (SF-261213-21).
  final idle = {for (final a in idleFavoritesOf([for (final f in allFavorites) f.app], sessions)) a.key};
  final favorites = [for (final f in allFavorites) if (!folded.contains(f.app.device) && idle.contains(f.app.key)) f];
  if (sessions.isEmpty && favorites.isEmpty) return [MenuItem(label: rootNow.trayMenuNoSessions, disabled: true)];
  final hosts = <String, _Host>{};
  for (final g in groupSessions(sessions, Grouping.device)) {
    for (final e in g.entries) {
      hosts.putIfAbsent(e.id, () => _Host(e.device)).open.add(e);
    }
  }
  for (final f in favorites) {
    final h = hosts.putIfAbsent(f.app.device, () => _Host(f.host));
    h.idle.add(f);
    h.offline = h.offline || f.offline;
  }
  final order = hosts.values.toList();
  final at = {for (var i = 0; i < order.length; i++) order[i]: i};
  order.sort((a, b) {
    final c = a.name.compareTo(b.name);
    return c != 0 ? c : at[a]!.compareTo(at[b]!);
  });
  return [
    for (final h in order) ...[
      MenuItem(label: h.offline ? rootNow.trayMenuHostOffline(h.name) : h.name, disabled: true),
      for (final e in h.open)
        MenuItem(
          key: '$sessionKeyPrefix${e.key}',
          label: '  ● ${e.lamp == Lamp.disconnected ? rootNow.trayMenuSessionDisconnected(e.title) : e.title}',
        ),
      for (final f in h.idle)
        MenuItem(key: '$favKeyPrefix${f.app.key}', label: '     ${f.app.name}', disabled: f.offline),
    ],
  ];
}

class _Host {
  _Host(this.name);
  final String name;
  final open = <SessionEntry>[];
  final idle = <MenuFavorite>[];
  bool offline = false;
}
