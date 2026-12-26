// The card a tap on a faint line between two Hosts opens (round-table spec §5.7; rt-line, 东家 12-26): what those two
// said last, in very few words. One line not answered yet: 「小布 → 老布：…」; answered: 「小布：…」「老布：…」. A name opens
// that Host's chat at its end; the words open the chat they are in at that turn (rt-handle); 「看全部」 opens the group chat
// with only those two. Nothing to show: one line saying why, never an
// error box.
import 'dart:async';

import 'package:flutter/material.dart';

import '../canvas/canvas_link.dart' show CanvasRect;
import '../chat/chat_source.dart' show ChatException;
import '../chat/chat_words.dart' show chatWhyWord;
import '../chat/everyone_model.dart';
import '../l10n/chat/chat_l10n.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'rt_line.dart';

/// How wide the card is (narrower in a narrow window).
const rtLineCardWidth = 320.0;

/// How long the card waits for the two's lines.
const rtLineWait = Duration(seconds: 6);

class RtLineCard extends StatefulWidget {
  const RtLineCard({
    super.key,
    required this.pair,
    required this.load,
    this.nameOf,
    this.deviceNameOf,
    this.onName,
    this.onLine,
    this.onAll,
    this.onClose,
  });

  /// The line's two devices: who sent, who it went to.
  final (String, String) pair;

  /// Asks for what the two said (`chat_log {all, pair}`); null: nothing to ask from here.
  final Future<Everyone> Function()? load;

  /// A device's Host as the table names it; a device's own name (for why it could not be had).
  final String? Function(String device)? nameOf;
  final String? Function(String device)? deviceNameOf;

  /// A name tapped: that Host's chat. Null: names are plain words.
  final void Function(String device)? onName;

  /// The words of a row tapped: the chat of [device] at the turn at [at] (rt-handle). Null: plain words.
  final void Function(String device, int at)? onLine;

  /// 「看全部」: the group chat with only these two. Null: none.
  final VoidCallback? onAll;

  /// A 「×」 on the card (where a tap beside it cannot close it: the canvas is a window of its own). Null: none.
  final VoidCallback? onClose;

  @override
  State<RtLineCard> createState() => _RtLineCardState();
}

class _RtLineCardState extends State<RtLineCard> {
  List<RtLineRow>? _rows;
  Object? _error;
  bool _nowhere = false;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(RtLineCard old) {
    super.didUpdateWidget(old);
    if (old.pair != widget.pair) {
      _rows = null;
      _error = null;
      _nowhere = false;
      unawaited(_load());
    }
  }

  Future<void> _load() async {
    final load = widget.load, pair = widget.pair;
    if (load == null) {
      setState(() => _nowhere = true);
      return;
    }
    try {
      final g = await load().timeout(rtLineWait);
      if (!mounted || pair != widget.pair) return;
      setState(() => _rows = rtLineRows(g, pair, nameOf: widget.nameOf));
    } catch (e) {
      if (!mounted || pair != widget.pair) return;
      setState(() => _error = e);
    }
  }

  String _why(ChatL10n w) {
    final e = _error;
    final device = widget.deviceNameOf?.call(widget.pair.$2) ?? widget.pair.$2;
    final code = e is ChatException ? e.code : (e is TimeoutException ? 'offline' : '$e');
    return w.rtLineFailed(chatWhyWord(w, code, device: device));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.chatWords;
    final base = Theme.of(context).textTheme.bodyMedium!;
    final style = base.copyWith(color: t.text, height: 1.35);
    final muted = style.copyWith(color: t.muted);
    final rows = _rows;
    final String? note = _nowhere
        ? w.rtLineNowhere
        : _error != null
            ? _why(w)
            : rows == null
                ? w.rtLineLoading
                : rows.isEmpty
                    ? w.rtLineNone
                    : null;
    return Container(
      key: const Key('rt-line-card'),
      decoration: t.floatBox(border: t.line),
      padding: const EdgeInsets.fromLTRB(14, 10, 8, 8),
      child: Material(
        type: MaterialType.transparency,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          if (widget.onClose != null)
            Align(
              alignment: Alignment.centerRight,
              child: IconButton(
                key: const Key('rt-line-close'),
                visualDensity: VisualDensity.compact,
                tooltip: context.commonWords.close,
                icon: Icon(Icons.close, size: 16, color: t.muted),
                onPressed: widget.onClose,
              ),
            ),
          if (note != null)
            Padding(
              padding: const EdgeInsets.only(right: 6, bottom: 2),
              child: Text(note, key: const Key('rt-line-why'), maxLines: 2, overflow: TextOverflow.ellipsis, style: muted),
            )
          else
            for (final (i, r) in rows!.indexed)
              Padding(
                padding: EdgeInsets.only(top: i == 0 ? 0 : 8, right: 6),
                child: _row(context, i, r, style, w),
              ),
          if (widget.onAll != null && rows != null && rows.isNotEmpty)
            Align(
              alignment: Alignment.centerRight,
              child: TextButton(
                key: const Key('rt-line-all'),
                style: TextButton.styleFrom(
                    visualDensity: VisualDensity.compact, padding: const EdgeInsets.symmetric(horizontal: 8), minimumSize: const Size(0, 32)),
                onPressed: widget.onAll,
                child: Text(w.rtLineAll, style: muted.copyWith(fontSize: (base.fontSize ?? t.textSize) - 1)),
              ),
            ),
        ]),
      ),
    );
  }

  Widget _name(BuildContext context, String device, String name, TextStyle style) {
    final t = RappTokens.of(context);
    // The name in the secondary colour, the words in the text's: who said it reads apart from what was said.
    final text = Text(name, key: Key('rt-line-name-$device'), style: style.copyWith(color: t.muted, fontWeight: FontWeight.w600));
    final tap = widget.onName;
    if (tap == null) return text;
    return InkWell(onTap: () => tap(device), borderRadius: BorderRadius.circular(4), child: text);
  }

  Widget _row(BuildContext context, int i, RtLineRow r, TextStyle style, ChatL10n w) {
    final t = RappTokens.of(context);
    return Row(key: Key('rt-line-row-$i'), crossAxisAlignment: CrossAxisAlignment.start, children: [
      _name(context, r.device, r.name, style),
      if (r.to != null) ...[
        Text(' → ', style: style.copyWith(color: t.muted)),
        _name(context, r.to!, r.toName ?? r.to!, style),
      ],
      Text(w.rtLineColon, style: style.copyWith(color: t.muted)),
      Flexible(child: _words(i, r, style)),
    ]);
  }

  Widget _words(int i, RtLineRow r, TextStyle style) {
    final text = Text(r.text, key: Key('rt-line-text-$i'), maxLines: 2, overflow: TextOverflow.ellipsis, style: style);
    final tap = widget.onLine;
    if (tap == null) return text;
    return InkWell(key: Key('rt-line-go-$i'), onTap: () => tap(r.chat, r.at), borderRadius: BorderRadius.circular(4), child: text);
  }
}

/// Puts the card where [rtLineCardSpot] says, by the card's own size: by the point tapped, else by the middle between the
/// two seats; neither known, bottom left.
class RtLineCardPlace extends SingleChildLayoutDelegate {
  RtLineCardPlace({required this.pair, this.at, this.scene, required this.width});
  final (String, String) pair;
  final CanvasRect? at;
  final Map<String, Object?>? scene;
  final double width;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) =>
      BoxConstraints(maxWidth: width.clamp(0, constraints.maxWidth), maxHeight: constraints.maxHeight);

  @override
  Offset getPositionForChild(Size size, Size childSize) =>
      rtLineCardSpot(at: at, scene: scene, pair: pair, size: size, card: childSize) ??
      Offset(16, (size.height - childSize.height - 16).clamp(0, size.height));

  @override
  bool shouldRelayout(RtLineCardPlace old) =>
      old.pair != pair || old.width != width || old.scene != scene || old.at?.x != at?.x || old.at?.y != at?.y;
}
