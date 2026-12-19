// 访问记录: who reached this machine, newest first (observability spec §6).
import 'package:flutter/material.dart';

import '../access_log.dart';
import '../l10n/words.dart';
import 'section_card.dart';
import '../ui/alert_marks.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';

class AccessLogSection extends StatefulWidget {
  const AccessLogSection({
    super.key,
    required this.load,
    required this.logDir,
    required this.openFolder,
    this.reload,
    this.limit,
    this.onMore,
  });

  /// The service's `history` events, newest first.
  final Future<List<Map<String, dynamic>>> Function() load;

  /// Null while the service has not said where its log is.
  final String? logDir;
  final Future<void> Function(String dir)? openFolder;

  /// Fires when the rows may have changed (the service's `changed` events).
  final Listenable? reload;

  /// Show only the newest this many (still live); null shows them all.
  final int? limit;

  /// 更多: the whole record elsewhere (the log screen). No button when null.
  final VoidCallback? onMore;

  @override
  State<AccessLogSection> createState() => _AccessLogSectionState();
}

class _AccessLogSectionState extends State<AccessLogSection> {
  List<HistoryRow>? _rows;
  String? _error;

  @override
  void initState() {
    super.initState();
    widget.reload?.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    widget.reload?.removeListener(_load);
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final events = await widget.load();
      if (!mounted) return;
      setState(() {
        _rows = events.map(historyRow).toList();
        _error = null;
      });
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  @override
  Widget build(BuildContext context) {
    final dir = widget.logDir;
    final warn = Theme.of(context).colorScheme.error;
    final rows = _rows;
    final w = context.pagesWords;
    return SectionCard(
      title: w.accessLogTitle,
      action: IconButton(tooltip: w.accessLogRefresh, icon: Icon(Icons.refresh, size: 20, color: RappTokens.of(context).text), onPressed: _load),
      children: [
        if (_error != null)
          alertText(context, w.accessLogReadFailed('$_error'), kind: AlertKind.fault, key: const Key('access-log-error'))
        else if (rows == null)
          Text(w.accessLogLoading)
        else if (rows.isEmpty)
          Text(w.accessLogEmpty)
        else
          for (final r in widget.limit == null ? rows : rows.take(widget.limit!)) _row(r, warn),
        const SizedBox(height: 8),
        Wrap(spacing: 8, runSpacing: 8, children: [
          if (widget.onMore != null)
            RappButton.secondary(key: const Key('access-log-more'), label: w.accessLogMore, onPressed: widget.onMore),
          if (widget.openFolder case final open?)
            RappButton.secondary(
              label: w.accessLogOpenFolder,
              onPressed: dir == null ? null : () => open(dir),
            ),
        ]),
      ],
    );
  }

  Widget _row(HistoryRow r, Color warn) {
    final detail = [r.path, r.app, r.duration, r.result].where((s) => s.isNotEmpty).join(' · ');
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SizedBox(width: 110, child: Text(r.time, style: TextStyle(color: RappTokens.of(context).eink ? RappTokens.of(context).muted : Colors.grey))),
        Expanded(child: SelectableText(r.who)),
        // A refused visit reads as a warning; the other themes keep the error colour it always had.
        Expanded(child: r.warn ? alertText(context, detail, plain: warn, key: const Key('access-log-refused')) : Text(detail)),
      ]),
    );
  }
}
