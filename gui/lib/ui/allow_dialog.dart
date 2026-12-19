// "谁能用这个端口": which devices may use one shared port.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../shares.dart';
import 'controls.dart';
import 'tokens.dart';
import 'popup_motion.dart';

/// Asks who may use a port. Null: cancelled. `[]`: every device. Otherwise the ticked
/// fingerprints, in the order of [candidates], then those of [current] that are not among them.
Future<List<String>?> showAllowDialog(
  BuildContext context, {
  required List<Device> candidates,
  required List<Device> current,
}) => showDialog<List<String>>(
  context: context,
  animationStyle: popupMotion(context),
  builder: (_) => AllowDialog(candidates: candidates, current: current),
);

class AllowDialog extends StatefulWidget {
  const AllowDialog({super.key, required this.candidates, required this.current});
  final List<Device> candidates;
  final List<Device> current;

  @override
  State<AllowDialog> createState() => _AllowDialogState();
}

class _AllowDialogState extends State<AllowDialog> {
  late bool _all = widget.current.isEmpty;
  late final Set<String> _ticked = {for (final d in widget.current) d.fp};

  List<Device> get _extras {
    final known = {for (final d in widget.candidates) d.fp};
    return [for (final d in widget.current) if (!known.contains(d.fp)) d];
  }

  List<String> get _result => [
        for (final d in [...widget.candidates, ..._extras])
          if (_ticked.contains(d.fp)) d.fp,
      ];

  Widget _device(Device d) => RappCheckRow(
        key: Key('allow-device-${d.fp}'),
        label: d.name,
        value: _ticked.contains(d.fp),
        onChanged: _all ? null : (v) => setState(() => v ? _ticked.add(d.fp) : _ticked.remove(d.fp)),
      );

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final canSave = _all || _ticked.isNotEmpty;
    return AlertDialog(
      title: Text(context.uiAWords.allowTitle),
      content: SizedBox(
        width: 360,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              RappChoice(
                key: const Key('allow-all'),
                label: context.uiAWords.allowAll,
                selected: _all,
                onTap: () => setState(() => _all = true),
              ),
              RappChoice(
                key: const Key('allow-some'),
                label: context.uiAWords.allowSome,
                selected: !_all,
                onTap: () => setState(() => _all = false),
              ),
              const SizedBox(height: 4),
              for (final d in [...widget.candidates, ..._extras]) _device(d),
              if (widget.candidates.length <= 1)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(context.uiAWords.allowNone, style: TextStyle(color: t.muted)),
                ),
            ],
          ),
        ),
      ),
      actions: [
        RappButton.secondary(key: const Key('allow-cancel'), label: context.commonWords.cancel, onPressed: () => Navigator.pop(context)),
        RappButton.secondary(
          key: const Key('allow-save'),
          label: context.uiAWords.allowSave,
          onPressed: canSave ? () => Navigator.pop(context, _all ? <String>[] : _result) : null,
        ),
      ],
    );
  }
}
