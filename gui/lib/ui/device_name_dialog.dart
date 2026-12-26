// 本机名: the one box that renames this computer, from the overview's 本机 column (a tap on its name) and from the
// 本机 settings page (名称). The service has the last word on the name; other devices list this one by it.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../name_line.dart';
import '../service_client.dart' show ServiceException;
import 'controls.dart' show RappButton;
import 'lifecycle.dart' show disconnectWord;
import 'tokens.dart';
import 'alert_marks.dart';
import 'popup_motion.dart';

/// Asks for a new name for this computer, starting from [current], and stores it with [save] (the service's
/// `set_name`, through [ServiceMonitor.setName]). A refusal keeps the box open and says why; an unchanged name
/// closes it without asking the service.
Future<void> askDeviceName(BuildContext context,
        {required String current, required Future<void> Function(String name) save}) =>
    showDialog<void>(context: context, animationStyle: popupMotion(context), builder: (_) => _DeviceNameDialog(current: current, save: save));

class _DeviceNameDialog extends StatefulWidget {
  const _DeviceNameDialog({required this.current, required this.save});
  final String current;
  final Future<void> Function(String name) save;

  @override
  State<_DeviceNameDialog> createState() => _DeviceNameDialogState();
}

class _DeviceNameDialogState extends State<_DeviceNameDialog> {
  late final _name = TextEditingController(text: widget.current)
    ..selection = TextSelection(baseOffset: 0, extentOffset: widget.current.length);
  String? _error;
  bool _busy = false;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (_busy) return;
    final name = oneLineName(_name.text);
    if (name == oneLineName(widget.current)) {
      Navigator.pop(context);
      return;
    }
    setState(() => _busy = true);
    try {
      await widget.save(name);
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _busy = false;
        _error = switch (e) {
          ServiceException(message: 'bad name') => context.uiAWords.deviceNameRule,
          // A service from before 本机名 could be changed.
          ServiceException(message: 'unknown cmd') => context.uiAWords.deviceNameOldService,
          // What the rename said went wrong (the center, or a service too old), in words already.
          final String said => said,
          _ => context.uiAWords.deviceNameFailed(disconnectWord('$e')),
        };
      });
    }
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(context.uiAWords.deviceNameTitle),
        content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          TextField(
            key: const Key('device-name-field'),
            controller: _name,
            autofocus: true,
            maxLines: 1,
            inputFormatters: const [OneLineNameFormatter()],
            textInputAction: TextInputAction.done,
            decoration: InputDecoration(labelText: context.uiAWords.deviceNameField),
            onSubmitted: (_) => _submit(),
          ),
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(context.uiAWords.deviceNameNote, style: TextStyle(color: RappTokens.of(context).muted)),
          ),
          if (_error case final e?)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: alertText(context, e, kind: AlertKind.fault),
            ),
        ]),
        actions: [
          RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(context)),
          RappButton.primary(label: context.uiAWords.deviceNameSave, onPressed: _busy ? null : _submit),
        ],
      );
}
