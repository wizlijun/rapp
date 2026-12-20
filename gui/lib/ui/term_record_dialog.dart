// 看记录 (session history part 3, spec §9): a text terminal's record as its device keeps it, a page at a time: when
// it opened, what was said, each stop with its last screen, how it ended.
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermRecord;
import 'card_lines.dart' show firstTitle;
import 'controls.dart' show RappButton;
import '../l10n/words.dart';
import 'inventory_model.dart';
import 'main_state.dart';
import 'tokens.dart';
import 'popup_motion.dart';

/// Shows the record of text terminal [term] (`term:pty:<key>`) of [device].
Future<void> showTermRecord(BuildContext context, MainState state, String device, String term) =>
    showDialog<void>(context: context, animationStyle: popupMotion(context), builder: (_) => TermRecordDialog(state: state, device: device, term: term));

class TermRecordDialog extends StatefulWidget {
  const TermRecordDialog({super.key, required this.state, required this.device, required this.term});
  final MainState state;
  final String device, term;

  @override
  State<TermRecordDialog> createState() => _TermRecordDialogState();
}

class _TermRecordDialogState extends State<TermRecordDialog> {
  /// The first page: the record's row and whether it is live.
  TermRecord? _first;
  final _lines = <({String head, String? body})>[];
  int? _next;
  String? _error;
  bool _waiting = false;

  @override
  void initState() {
    super.initState();
    _page(0);
  }

  Future<void> _page(int from) async {
    setState(() => _waiting = true);
    try {
      final r = await widget.state.termRecord(widget.device, widget.term, from: from);
      if (!mounted) return;
      setState(() {
        _first ??= r;
        _lines.addAll([for (final l in r.lines) ?recordLine(l)]);
        _next = r.next;
        _error = null;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = failureWords(e));
    } finally {
      if (mounted) setState(() => _waiting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final first = _first;
    final row = first?.row;
    final now = widget.state.now().millisecondsSinceEpoch ~/ 1000;
    final w = context.uiMWords;
    final sub = first == null ? null : (first.live ? w.termRecordLive : (row!.how == null ? null : endedWords(now, row)));
    final next = _next;
    return AlertDialog(
      title: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        Text(row == null ? w.termRecordTitle : firstTitle([row.first], row.name.isEmpty ? row.key : row.name)),
        if (sub != null) Text(sub, key: const Key('record-sub'), style: small),
      ]),
      content: SizedBox(
        width: 480,
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final l in _lines) ...[
              Padding(padding: const EdgeInsets.only(top: 6), child: Text(l.head)),
              if (l.body case final body? when body.isNotEmpty)
                Container(
                  margin: const EdgeInsets.only(top: 4),
                  padding: const EdgeInsets.all(8),
                  decoration: BoxDecoration(border: t.frame(t.line), borderRadius: BorderRadius.circular(t.r)),
                  child: Text(body, style: TextStyle(fontFamily: t.mono, fontFamilyFallback: t.monoFallback)),
                ),
            ],
            if (_error case final words?)
              Padding(padding: const EdgeInsets.only(top: 6), child: Text(words, key: const Key('record-error'), style: small)),
            if (next != null)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: RappButton.secondary(
                    key: const Key('record-next'),
                    label: w.termRecordMore,
                    onPressed: _waiting ? null : () => _page(next),
                  ),
                ),
              ),
          ],
        ),
      ),
      actions: [
        RappButton.quiet(key: const Key('record-close'), label: context.commonWords.close, onPressed: () => Navigator.pop(context)),
      ],
    );
  }
}
