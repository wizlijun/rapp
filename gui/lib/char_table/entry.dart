// 「圆桌骑士」 (Round table knights): where the character table is opened from (iOS spec §17 item 18; plan Task 16, as
// 峻哥 set it on 12-29). It sits above 「圆桌画布」 wherever that is: in the needs-you list on an iPad or a computer, and
// at the top of the chat list on an iPhone (which has no 「圆桌画布」 of its own; the row goes above 「大群」).
//  - iPhone, iPad, an Android phone or tablet: [charTableEntry] (made by mainMobile) opens [charTablePageOf]. The row shows only once pictures
//    were found, the center service's or a computer's, or some are kept here ([charTableShown]); debug builds show it
//    anyway ([charTableShowUnfound]).
//  - A computer: the row is whatever [deskRtKnightsOpen] holds; nothing there, no row.
import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../ios_channel.dart';
import '../l10n/words.dart';
import '../phone/phone_nav.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'cache.dart';
import 'char_table_page.dart';
import 'sync.dart';

/// On a computer: what a tap on 「圆桌骑士」 does. Null (as it starts): the row is not there, so there is never a row a
/// tap does nothing on.
///
/// For rt-mac-pack, which opens the Mac round table from here: set it once the desktop app can open it (in main.dart,
/// after MainState is made), e.g. `deskRtKnightsOpen.value = () => unawaited(openMacRoundtable());`, and back to null
/// when it no longer can. The rows listen to it, so it may be set or cleared at any time. The needs-you list closes
/// itself before calling it. On an iPhone or iPad [charTableEntry] wins and this is not read.
final deskRtKnightsOpen = ValueNotifier<VoidCallback?>(null);

/// The entry on a phone or tablet (iOS, Android); null elsewhere (and before mainMobile makes it).
final charTableEntry = ValueNotifier<CharTableEntry?>(null);

/// Debug builds show the row with nothing found (for I0 and the simulator); tests set it.
bool charTableShowUnfound = kDebugMode;

/// Whether 「圆桌骑士」 is there: a computer's export was found ([CharTableSync.from]) or an `index.json` is kept here (the
/// center service's pictures are, once they came).
bool charTableShown(CharTableSync s) => s.from != null || File('${s.cache.root.path}/index.json').existsSync();

/// What the phone or tablet knows of the character table before it is opened: whether to show the row, and a light
/// look for pictures ([find]: one [CharTableSync.once]) when the app starts, each time the center service is connected and
/// whenever a device comes online, never on a rebuild. [heard] is what says either may have changed (the app's MainState).
class CharTableEntry extends ChangeNotifier {
  CharTableEntry({required this.heard, required this.sync, required this.page}) {
    _shown = charTableShown(sync);
    _online = sync.online().toSet();
    _linked = sync.center?.call() != null;
    heard.addListener(_changed);
    unawaited(_look());
  }

  /// The one sync of this app: the page's controller uses it too, so a round asked for twice is one.
  final CharTableSync sync;

  /// The page, pushed on a tap.
  final WidgetBuilder page;

  /// What says the online list or the center service's link may have changed.
  final Listenable heard;

  bool _shown = false, _linked = false, _disposed = false;
  Set<String> _online = const {};

  bool get shown => _shown || charTableShowUnfound;

  /// One look, then whether the row shows now.
  Future<void> find() async {
    try {
      await sync.once();
    } catch (_) {}
    _update();
  }

  /// The page, over [context]'s navigator; back from it, the row is checked again.
  Future<void> open(BuildContext context) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(builder: page));
    _update();
  }

  void _changed() {
    final now = sync.online().toSet();
    final linked = sync.center?.call() != null;
    final came = now.difference(_online).isNotEmpty || (linked && !_linked);
    _online = now;
    _linked = linked;
    if (came) unawaited(_look());
  }

  /// [find] by a round that begins now: one under way asked before what came was there, so it is waited for first.
  Future<void> _look() async {
    if (sync.busy) await find();
    if (!_disposed) await find();
  }

  void _update() {
    if (_disposed) return;
    final v = charTableShown(sync);
    if (v == _shown) return;
    _shown = v;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    heard.removeListener(_changed);
    super.dispose();
  }
}

/// The cache of this iOS app: `<root>/char-table` (root is `Application Support/rapp`, where the Swift side reads it),
/// kept out of backups by [channel] once it is made (spec §8.2).
CharTableCache charTableCacheOf(String root, IosChannel channel) =>
    CharTableCache(Directory('$root/char-table'), noBackup: channel.excludeFromBackup);

/// The cache of the Android app: `<files>/rapp/char-table`, where CharTable.kt reads it. Nothing to keep out of backups:
/// the app has none (`allowBackup="false"`).
CharTableCache charTableCacheAt(String root) => CharTableCache(Directory('$root/char-table'));

/// The entry of this app: [cache] (`Application Support/rapp/char-table` on iOS, [charTableCacheAt] on Android), the
/// pictures by the hub. [pad] is asked each time the table opens: an Android fold or a window in split screen changes.
CharTableEntry charTableEntryOf(MainState s, PhoneNav nav, CharTableCache cache, {required bool Function() pad}) {
  final sync = charTableSyncOf(s, cache);
  return CharTableEntry(heard: s, sync: sync, page: (_) => charTablePageOf(s, nav, pad: pad(), sync: sync));
}

/// What a tap on 「圆桌骑士」 does here, given the context of the tap; null: no row. Rebuilds when that changes.
class CharTableEntryBuilder extends StatelessWidget {
  const CharTableEntryBuilder({super.key, required this.builder});
  final Widget Function(BuildContext context, void Function(BuildContext context)? open) builder;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<CharTableEntry?>(
        valueListenable: charTableEntry,
        builder: (context, entry, _) => ListenableBuilder(
          listenable: entry ?? deskRtKnightsOpen,
          builder: (context, _) {
            if (entry != null) return builder(context, entry.shown ? (c) => unawaited(entry.open(c)) : null);
            final desk = deskRtKnightsOpen.value;
            return builder(context, desk == null ? null : (_) => desk());
          },
        ),
      );
}

/// 「圆桌骑士」 at the top of the phone's chat list, as 「大群」's row looks.
class CharTableListRow extends StatelessWidget {
  const CharTableListRow({super.key, required this.onTap});
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return InkWell(
      key: const Key('chat-char-table'),
      onTap: onTap,
      child: Container(
        constraints: const BoxConstraints(minHeight: 64),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
        decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
        child: Row(children: [
          Container(
            width: 40,
            height: 40,
            alignment: Alignment.center,
            decoration: BoxDecoration(shape: BoxShape.circle, border: Border.all(color: t.muted, width: 1.5)),
            child: Icon(Icons.shield_outlined, color: t.text, size: 22),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text(context.chatWords.charTable, style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
          ),
        ]),
      ),
    );
  }
}
