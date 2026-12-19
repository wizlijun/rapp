// 正在被接入: the sessions other devices hold on this machine, as the overview's 本机 column lists them.
// They are not tasks: nothing opens on a tap; each one can only be cut off (断开).
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import '../labels.dart';
import '../service_client.dart';
import '../term/term_id.dart';
import 'card_lines.dart';
import 'controls.dart';
import 'lamp.dart';
import 'card_detail.dart';
import 'card_menu.dart';
import 'session_block.dart' show LabelEdit, SessionCard;
import 'tokens.dart';
import 'say_bar.dart';

/// The card's first line with no label: a text terminal by its name, as it is titled everywhere else; the desktop
/// as 桌面; an app by the last part of its id (`com.apple.Safari` reads Safari), never the whole id.
UiAL10n get _w => lookupUiAL10n(currentLanguage.locale);

String inboundTitle(String app) {
  final t = parseTermId(app);
  if (t != null) return termDisplayName(t.name, t.host);
  if (app == 'desktop:' || app.startsWith('desktop:')) return _w.inboundDesktop;
  final dot = app.lastIndexOf('.');
  return dot >= 0 && dot < app.length - 1 ? app.substring(dot + 1) : app;
}

/// CLI for a text terminal, GUI for the rest.
CardKind inboundKind(String app) => parseTermId(app) == null ? CardKind.gui : CardKind.cli;

/// The lines of a card for [app] on this machine, titled [title]: the glyph, the app's own name when a label
/// stands in its place, then [others].
CardLines inboundLines(String app, String title, {List<String> others = const []}) =>
    cardLines(title: title, kind: inboundKind(app), where: inboundTitle(app), others: others);

/// Who is in: what the app calls the device it gave as its id, or the peer (relayed sessions carry the id there), by
/// [known] (`MainState.knownName`, the one name every place shows: the center's, else the saved one); then the name
/// the peer declared; then the peer as the service saw it.
String inboundWho(ServiceSession s, String? Function(String id) known) {
  for (final id in [?s.id, s.peer]) {
    final n = known(id);
    if (n != null && n.isNotEmpty) return n;
  }
  final declared = s.name;
  return declared != null && declared.isNotEmpty ? declared : s.peer;
}

/// How long since [since] (Unix seconds), rounded down; unknown or in the future reads 0 秒. [minutes] (Paper, whose
/// e-ink screen redraws slowly and ticks once a minute): under a minute reads 不到 1 分钟.
String inboundAge(Object? since, DateTime now, {bool minutes = false}) {
  final secs = since is num ? now.millisecondsSinceEpoch ~/ 1000 - since.toInt() : 0;
  final d = secs < 0 ? 0 : secs;
  if (d < 60) return minutes ? _w.inboundUnderMinute : _w.inboundSeconds(d);
  if (d < 3600) return _w.inboundMinutes(d ~/ 60);
  return _w.inboundHours(d ~/ 3600);
}

/// The card's second line.
String inboundSubtitle(ServiceSession s, String? Function(String id) known, DateTime now, {bool minutes = false}) =>
    inboundOthers(s, known, now, minutes: minutes).join(' · ');

/// Who is in, for how long, and 传文件 when it carries files: the end of the card's second line.
List<String> inboundOthers(ServiceSession s, String? Function(String id) known, DateTime now, {bool minutes = false}) =>
    [inboundWho(s, known), inboundAge(s.since, now, minutes: minutes), if (s.side) _w.inboundFiles];

/// This machine's labels, and how to change them (over the local service): the 本机 column's cards show them and
/// their menu changes them (spec §7.4).
class LocalLabels {
  const LocalLabels({required this.table, required this.set, required this.reset, required this.say});
  final LabelTable table;
  final Future<void> Function(String app, String title, String note) set;
  final Future<void> Function(String app) reset;
  final void Function(String words) say;

  LabelEdit edit(String app) => LabelEdit(
    label: table.labels[app],
    defaultTitle: inboundTitle(app),
    save: (title, note) => set(app, title, note),
    reset: () => reset(app),
    say: say,
  );
}

/// 正在被接入 · N and one card per session, then the labelled sessions nobody is in on (with [labels]); nothing at
/// all when there are neither. The ages tick once a second while someone is in (once a minute in Paper).
class InboundGroup extends StatefulWidget {
  const InboundGroup({
    super.key,
    required this.sessions,
    required this.known,
    required this.now,
    required this.onKick,
    this.labels,
  });
  final List<ServiceSession> sessions;

  /// What the app calls a device, by id (`MainState.knownName`); null when nothing names it.
  final String? Function(String id) known;
  final DateTime Function() now;
  final Future<void> Function(Object sid) onKick;

  /// Null while the service has not said (or predates labels): no label shows and there is no menu.
  final LocalLabels? labels;

  @override
  State<InboundGroup> createState() => _InboundGroupState();
}

class _InboundGroupState extends State<InboundGroup> {
  Timer? _tick;

  /// Whether [_tick] ticks by the minute (Paper).
  bool _byMinute = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _follow();
  }

  @override
  void didUpdateWidget(InboundGroup old) {
    super.didUpdateWidget(old);
    _follow();
  }

  void _follow() {
    final byMinute = RappTokens.of(context).eink;
    if (widget.sessions.isEmpty || byMinute != _byMinute) {
      _tick?.cancel();
      _tick = null;
    }
    _byMinute = byMinute;
    if (widget.sessions.isNotEmpty) {
      _tick ??= Timer.periodic(byMinute ? const Duration(minutes: 1) : const Duration(seconds: 1), (_) {
        if (mounted) setState(() {});
      });
    }
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  Future<void> _kick(Object sid) async {
    try {
      await widget.onKick(sid);
    } catch (e) {
      if (mounted) sayBar(ScaffoldMessenger.maybeOf(context), context.uiAWords.inboundKickFailed('$e'));
    }
  }

  Widget _heading(BuildContext context, String text, Key key) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    return Padding(
      padding: const EdgeInsets.only(top: 14, bottom: 6),
      child: Text(
        text,
        key: key,
        style: small?.copyWith(letterSpacing: t.labelSpacing * t.textSize),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final sessions = widget.sessions;
    final labels = widget.labels;
    final inApps = {for (final s in sessions) s.app};
    final idle = [
      for (final app in labels?.table.labels.keys ?? const <String>[])
        if (!inApps.contains(app)) app,
    ];
    if (sessions.isEmpty && idle.isEmpty) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final now = widget.now();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (sessions.isNotEmpty) _heading(context, context.uiAWords.inboundHeading(sessions.length), const Key('inbound-title')),
        for (final (i, s) in sessions.indexed) ...[
          if (i > 0) const SizedBox(height: 8),
          _InboundCard(
            session: s,
            title: inboundTitle(s.app),
            others: inboundOthers(s, widget.known, now, minutes: t.eink),
            spoken: s.side
                ? context.uiAWords.inboundSpokenWithFiles(inboundWho(s, widget.known))
                : inboundWho(s, widget.known),
            onKick: () => _kick(s.sid),
            labels: labels,
          ),
        ],
        if (idle.isNotEmpty) _heading(context, context.uiAWords.inboundLabeledHeading(idle.length), const Key('local-labels-title')),
        for (final (i, app) in idle.indexed) ...[
          if (i > 0) const SizedBox(height: 8),
          KeyedSubtree(
            key: Key('local-label-$app'),
            child: SessionCard(
              frameKey: Key('frame-local-label-$app'),
              lamp: Lamp.notOpened,
              title: _titled(labels!, app),
              note: labels.table.labels[app]?.note ?? '',
              second: CardSecondLine(inboundLines(app, _titled(labels, app)), style: small),
              spoken: context.uiAWords.inboundSpokenLabeled(inboundLines(app, _titled(labels, app)).spoken),
              dashed: true,
              // Its menu (card-menu spec §4): 改标题和备注… first, 还原, 详情….
              menu: CardMenu(
                detail: CardDetail(
                  lines: inboundLines(app, _titled(labels, app)),
                  note: labels.table.labels[app]?.note ?? '',
                ),
                primary: labelEditAction(labels.edit(app)),
                labels: labels.edit(app),
              ),
            ),
          ),
        ],
      ],
    );
  }
}

/// [app]'s label title on this machine, else what it is titled with none.
String _titled(LocalLabels? labels, String app) {
  final t = labels?.table.labels[app]?.title;
  return t == null || t.isEmpty ? inboundTitle(app) : t;
}

/// A dashed card a tap does nothing on: it reads 正在被接入 to a screen reader; its 断开 cuts the session off, and its
/// menu (card-menu spec §4) holds the label rows, 详情… and 断开 last in red (at once, as the button).
class _InboundCard extends StatelessWidget {
  const _InboundCard({
    required this.session,
    required this.title,
    required this.others,
    required this.spoken,
    required this.onKick,
    this.labels,
  });
  final ServiceSession session;
  final String title;

  /// Who is in, for how long, 传文件: after the glyph on the second line.
  final List<String> others;

  /// Who is in, for a screen reader: without the age, so the label does not change every second.
  final String spoken;
  final VoidCallback onKick;
  final LocalLabels? labels;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final shown = _titled(labels, session.app);
    final edit = labels?.edit(session.app);
    final detail = CardDetail(
      lines: inboundLines(session.app, shown, others: others),
      note: labels?.table.labels[session.app]?.note ?? '',
    );
    return KeyedSubtree(
      key: Key('inbound-${session.sid}'),
      child: SessionCard(
        frameKey: Key('frame-inbound-${session.sid}'),
        lamp: Lamp.notOpened,
        leading: Icon(Icons.login, size: 16, color: t.muted),
        title: shown,
        titleColor: t.text,
        note: labels?.table.labels[session.app]?.note ?? '',
        second: CardSecondLine(inboundLines(session.app, shown, others: others), style: small),
        spoken: context.uiAWords.inboundSpokenCard(shown, cardKindWord(inboundKind(session.app)), spoken),
        dashed: true,
        border: t.muted,
        trailing: RappButton.quiet(key: Key('inbound-kick-${session.sid}'), label: context.uiAWords.inboundKick, onPressed: onKick),
        menu: CardMenu(
          detail: detail,
          primary: edit != null ? labelEditAction(edit) : detailAction(detail),
          labels: edit,
          destructive: [CardMenuAction(key: const Key('menu-kick'), label: context.uiAWords.inboundKick, onPick: (_, _) async => onKick())],
        ),
      ),
    );
  }
}
