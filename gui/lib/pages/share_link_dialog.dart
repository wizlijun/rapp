// 分享外链的设置框: the Worker address, its key and how long a link lives. Opened from the 中心服务 card.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../state/share_link_doc.dart';
import '../ui/controls.dart' show RappButton;
import '../ui/tokens.dart';
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';

/// Asks for the settings, starting from what [doc] has. True when they were saved.
Future<bool> showShareLinkDialog(BuildContext context, ShareLinkDoc doc) async =>
    await showDialog<bool>(context: context, animationStyle: popupMotion(context), builder: (_) => _ShareLinkDialog(doc: doc)) ?? false;

class _ShareLinkDialog extends StatefulWidget {
  const _ShareLinkDialog({required this.doc});
  final ShareLinkDoc doc;

  @override
  State<_ShareLinkDialog> createState() => _ShareLinkDialogState();
}

class _ShareLinkDialogState extends State<_ShareLinkDialog> {
  late final _base = TextEditingController(text: widget.doc.base);
  late final _key = TextEditingController(text: widget.doc.key);
  late ShareExpiry _expiry = widget.doc.expiry;
  String? _baseError, _keyError, _saveError;

  @override
  void dispose() {
    _base.dispose();
    _key.dispose();
    super.dispose();
  }

  void _save() {
    final base = _base.text.trim();
    final key = _key.text.trim();
    final w = context.pagesWords;
    final badBase = base.startsWith('https://') && base.length > 'https://'.length ? null : w.shareBadBase;
    final badKey = key.isEmpty ? w.shareNoKey : null;
    if (badBase != null || badKey != null) {
      setState(() {
        _baseError = badBase;
        _keyError = badKey;
        _saveError = null;
      });
      return;
    }
    widget.doc.set(base: base, key: key, expiry: _expiry);
    final err = widget.doc.saveError;
    if (err != null) {
      setState(() {
        _baseError = _keyError = null;
        _saveError = w.shareNotSaved('$err');
      });
      return;
    }
    Navigator.pop(context, true);
  }

  @override
  Widget build(BuildContext context) {
    final metrics = ControlMetrics.maybeOf(context);
    final gap = metrics?.gap ?? 8;
    final w = context.pagesWords;
    return AlertDialog(
      title: Text(w.shareTitle),
      content: SingleChildScrollView(
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          TextField(
            key: const Key('share-link-base'),
            controller: _base,
            autofocus: true,
            maxLines: 1,
            keyboardType: TextInputType.url,
            decoration: InputDecoration(labelText: w.shareBase, hintText: 'https://', errorText: _baseError),
          ),
          SizedBox(height: gap),
          TextField(
            key: const Key('share-link-key'),
            controller: _key,
            obscureText: true,
            maxLines: 1,
            decoration: InputDecoration(labelText: w.shareKey, errorText: _keyError),
            onSubmitted: (_) => _save(),
          ),
          SizedBox(height: gap + 4),
          Text(w.shareExpiry, style: TextStyle(color: RappTokens.of(context).muted)),
          SizedBox(height: gap),
          Wrap(spacing: 8, runSpacing: gap, children: [
            for (final e in ShareExpiry.values)
              ChoiceChip(
                key: Key('share-link-days-${e.days}'),
                chipAnimationStyle: chipMotion(context),
                label: Text(e.label),
                selected: _expiry == e,
                onSelected: (_) => setState(() => _expiry = e),
              ),
          ]),
          if (_saveError case final e?)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: alertText(context, e, kind: AlertKind.fault),
            ),
        ]),
      ),
      actions: [
        RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(context, false)),
        RappButton.primary(key: const Key('share-link-save'), label: w.shareSave, onPressed: _save),
      ],
    );
  }
}
