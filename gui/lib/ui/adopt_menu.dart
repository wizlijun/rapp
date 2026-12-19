// 交给 Host / 从 Host 收回 (adopt-term spec §2.2): a text terminal's card's menu row, and the Host card's 「接管终端…」 with
// every terminal of its device to tick. Offered only where the device's own row says `adopt` (§2.2.4), else grey with
// 「这台要先升级」; grey with its reason where that terminal may not go (§2.2.3).
import 'dart:async';

import 'package:flutter/material.dart';

import '../host_presence.dart' show HostKind;
import '../hub_client.dart' show TermRow;
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import '../term/term_id.dart' show termDisplayName;
import 'card_menu.dart' show CardMenuAction;
import 'controls.dart';
import 'crew.dart' show hostWhoseOf, maxCrewDepth;
import 'main_state.dart';
import 'popup_motion.dart';
import 'tokens.dart';

/// The menu row's key, on every text terminal's card.
const adoptMenuKey = Key('menu-adopt');

/// The Host card's 「接管终端…」 row.
const hostAdoptMenuKey = Key('host-menu-adopt');

/// Words made outside a widget, in the app's language.
UiAL10n get _words => lookupUiAL10n(currentLanguage.locale);

/// The reasons, as the device says them too (§2.2.3, §2.2.4).
String get adoptOldWord => _words.adoptMenuOld;
String get adoptNoHostWord => _words.adoptMenuNoHost;
String get adoptCrewWord => _words.adoptMenuCrew;
String get adoptRiskWord => _words.adoptMenuRisk;
String get adoptFarWord => _words.adoptMenuFar;

/// Whether [device]'s Host is at work (its card shows, `HostKind.on`).
bool hostOnAt(MainState state, String device) => state.hostPresenceOf(device)?.kind == HostKind.on;

/// Why text terminal [row] on [device] may not be handed to its Host now, in words; null when it may. Not asked of one
/// handed over already. An old window with no key the app cannot tell: the device says so when asked.
String? adoptWhyNot(MainState state, String device, TermRow row) {
  if (!state.termAdoptSupported(device)) return adoptOldWord;
  if (!hostOnAt(state, device)) return adoptNoHostWord;
  final rows = state.termRowsOf(device);
  if (row.hostAgent || hostWhoseOf(row, rows, device) != null) return adoptCrewWord;
  if (row.risk) return adoptRiskWord;
  // Up the chain of who opened it: each one on this device.
  var by = row.by;
  for (var i = 0; i < maxCrewDepth && by != null; i++) {
    if (by.dev != device) return adoptFarWord;
    final term = by.term;
    by = rows.where((r) => r.id == term).firstOrNull?.by;
  }
  return null;
}

/// Whether text terminal [row] on [device] may be dragged onto its Host's card now (adopt-term spec §2.2.1): what
/// 「交给 Host」 would do, and the device reached.
bool canHandOver(MainState state, String device, TermRow? row) =>
    row != null &&
    !row.dead &&
    !row.adopted &&
    state.hubUsable &&
    !state.deviceOffline(device) &&
    adoptWhyNot(state, device, row) == null;

/// 「交给 Host」, or 「从 Host 收回」 for one handed over, of text terminal [row] on [device]; null without a row (not
/// listed), for one that has ended, and for the Host's own. Grey with its reason where it may not go; grey while the
/// device cannot be reached.
CardMenuAction? adoptAction(MainState state, String device, TermRow? row) {
  if (row == null || row.dead || row.hostAgent) return null;
  final reach = state.hubUsable && !state.deviceOffline(device);
  final term = row.id;
  if (row.adopted) {
    return CardMenuAction(
      key: adoptMenuKey,
      label: _words.adoptMenuTakeBack,
      enabled: reach,
      onPick: (_, _) async => unawaited(state.setTermAdopt(device, term, on: false)),
    );
  }
  final why = adoptWhyNot(state, device, row);
  return CardMenuAction(
    key: adoptMenuKey,
    label: _words.adoptMenuHandOver,
    enabled: reach && why == null,
    note: why,
    onPick: (_, _) async => unawaited(state.setTermAdopt(device, term, on: true)),
  );
}

/// The Host card's 「接管终端…」 on [device]: the list of its terminals to tick ([showAdoptPicker]). Grey with
/// 「这台要先升级」 on an old device, with 「这台的 Host 没在岗」 while its Host is not at work.
CardMenuAction hostAdoptAction(MainState state, String device) {
  final why = !state.termAdoptSupported(device) ? adoptOldWord : (!hostOnAt(state, device) ? adoptNoHostWord : null);
  return CardMenuAction(
    key: hostAdoptMenuKey,
    label: _words.adoptMenuTakeOver,
    enabled: why == null && state.hubUsable && !state.deviceOffline(device),
    note: why,
    onPick: (c, _) async {
      if (c.mounted) await showAdoptPicker(c, state, device);
    },
  );
}

/// 「接管终端…」 (adopt-term spec §2.2.2): every live text terminal of [device] but the Host's, those handed over ticked,
/// those that may go to tick, the others grey with their reason. A tick hands it over, an untick takes it back, at once.
Future<void> showAdoptPicker(BuildContext context, MainState state, String device) => showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => AdoptPicker(state: state, device: device),
    );

class AdoptPicker extends StatefulWidget {
  const AdoptPicker({super.key, required this.state, required this.device});
  final MainState state;
  final String device;

  @override
  State<AdoptPicker> createState() => _AdoptPickerState();
}

class _AdoptPickerState extends State<AdoptPicker> {
  /// The terminals whose request is on its way: not tapped again meanwhile.
  final _busy = <String>{};

  Future<void> _flip(TermRow r) async {
    setState(() => _busy.add(r.id));
    await widget.state.setTermAdopt(widget.device, r.id, on: !r.adopted, toast: false);
    if (mounted) setState(() => _busy.remove(r.id));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final theme = Theme.of(context);
    return ListenableBuilder(
      listenable: widget.state,
      builder: (context, _) {
        final s = widget.state;
        final rows = [for (final r in s.termRowsOf(widget.device)) if (!r.dead && !r.hostAgent) r];
        final name = s.hostPresenceOf(widget.device)?.name ?? 'Host';
        final reach = s.hubUsable && !s.deviceOffline(widget.device);
        return AlertDialog(
          key: const Key('adopt-picker'),
          title: Text(w.adoptMenuPickerTitle(name)),
          content: SizedBox(
            width: 360,
            child: rows.isEmpty
                ? Text(w.adoptMenuNoTerms, style: theme.textTheme.bodyMedium?.copyWith(color: t.muted))
                : SingleChildScrollView(
                    child: Column(mainAxisSize: MainAxisSize.min, children: [
                      for (final r in rows)
                        () {
                          final why = r.adopted ? null : adoptWhyNot(s, widget.device, r);
                          final on = reach && why == null && !_busy.contains(r.id);
                          return CheckboxListTile(
                            key: Key('adopt-pick-${r.id}'),
                            contentPadding: EdgeInsets.zero,
                            controlAffinity: ListTileControlAffinity.leading,
                            value: r.adopted,
                            onChanged: on ? (_) => unawaited(_flip(r)) : null,
                            title: Text(termDisplayName(r.shown, r.host),
                                maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: on ? t.text : t.muted)),
                            subtitle: why == null
                                ? null
                                : Text(why, style: theme.textTheme.bodySmall?.copyWith(color: t.muted)),
                          );
                        }(),
                    ]),
                  ),
          ),
          actions: [
            RappButton.quiet(
              key: const Key('adopt-picker-done'),
              label: w.adoptMenuDone,
              onPressed: () => Navigator.pop(context),
            ),
          ],
        );
      },
    );
  }
}
