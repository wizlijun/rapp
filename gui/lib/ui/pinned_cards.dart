// What a card stands for, and where a ★ app's card goes (SF-261213-21). One place: the overview's device columns
// (with 「其他 N」 and 「还有 N 个」), the side panel's 常用, the phone's devices page, the tray and the Dock menu all
// ask it, so none has two cards for one thing.
import 'session_model.dart';
import 'workspace_store.dart';

/// The thing a card stands for: a device's app or terminal, `<device>/<app>`. A session (open here, 别处开着, a
/// labelled one, a project member), a ★ and a project member of the same thing have the same one; nothing else
/// (window, name, label) makes two things of it. Same as [SessionEntry.key] and [AppRef.key].
String cardThing(String device, String app) => '$device/$app';

/// A ★ app's place in a list: [favorite], and [entry] the session that is the same thing when there is one (open
/// here, 别处开着, labelled, a member): then that session's card stands in the ★'s place, not a second card.
typedef Pin = ({AppRef favorite, SessionEntry? entry});

/// Lays the ★ [favorites] (in ★ order: the first starred on top) over a list's [entries]: each ★ gets the first entry
/// that is the same thing ([cardThing]), and that entry leaves [rest]; the other entries stay in [rest] in their
/// order. A second entry of the same thing (should one come) stays in [rest] after it, as a card of its own.
/// [taken]: things another card of the list stands for already (a device's pinned 终端 / 桌面, the Host, its crew):
/// such a ★ gets no place of its own. A ★ listed twice is placed once.
({List<Pin> pins, List<SessionEntry> rest}) pinFavorites(Iterable<AppRef> favorites, Iterable<SessionEntry> entries,
    {Set<String> taken = const {}}) {
  final byThing = <String, SessionEntry>{};
  for (final e in entries) {
    byThing.putIfAbsent(cardThing(e.id, e.app), () => e);
  }
  final pins = <Pin>[];
  final placed = <String>{};
  for (final f in favorites) {
    final thing = cardThing(f.device, f.bundle);
    if (taken.contains(thing) || !placed.add(thing)) continue;
    pins.add((favorite: f, entry: byThing[thing]));
  }
  final inPin = {for (final p in pins) if (p.entry != null) cardThing(p.favorite.device, p.favorite.bundle)};
  final rest = <SessionEntry>[];
  for (final e in entries) {
    // The first one of a pinned thing is in its pin; any later one of it stays a card of its own.
    if (inPin.remove(cardThing(e.id, e.app))) continue;
    rest.add(e);
  }
  return (pins: pins, rest: rest);
}

/// The ★ [favorites] that have no session in [entries], in ★ order: what a list shows as a 常用 card to open.
List<AppRef> idleFavoritesOf(Iterable<AppRef> favorites, Iterable<SessionEntry> entries) => [
      for (final p in pinFavorites(favorites, entries).pins)
        if (p.entry == null) p.favorite,
    ];
