// Add-device form: a pasted connect string, or ID@IP plus password, with the error inline.
import 'dart:async' show unawaited;
import 'dart:io' show InternetAddress;

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show Clipboard;

import '../connect_qr.dart' show notRappCode;
import '../connect_text.dart';
import '../hub_client.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import 'controls.dart';
import 'lifecycle.dart' show Drop, connectionFailureHint, dropOf;
import 'qr_scan_page.dart';
import 'secure_text_field.dart';
import 'tokens.dart';
import 'say_bar.dart';

/// How adding by a connect string ended: added gives [id] and [name] (the string's name, or the id when it has none);
/// not added gives [error], the words to show.
typedef ConnectTry = ({String? id, String? name, String? error});

/// The clipboard's text; a refusal by the system (iOS asks the user) counts as nothing.
Future<String?> clipboardText() async {
  try {
    return (await Clipboard.getData(Clipboard.kTextPlain))?.text;
  } catch (_) {
    return null;
  }
}

/// Adds the device [raw]'s connect string names: without one, [missing] is the error. [onNamed] hears the device's
/// name once the hub has read it, before the add itself; [wanted] false then stops before the add, with no error (the
/// form closed meanwhile). Says nothing on screen; the caller does.
Future<ConnectTry> tryConnect(HubClient hub, String? raw,
    {required String missing, void Function(String name)? onNamed, bool Function()? wanted}) async {
  final text = connectText(raw);
  if (text == null) return (id: null, name: null, error: missing);
  var name = '';
  try {
    final named = await hub.readConnect(text);
    name = named.name.isEmpty ? named.id : named.name;
    onNamed?.call(name);
    if (wanted != null && !wanted()) return (id: null, name: null, error: null);
    final host = await hub.addConnect(text);
    return (id: host.id, name: name, error: null);
  } catch (e) {
    return (id: null, name: null, error: connectError('$e', name) ?? connectionFailureHint('$e'));
  }
}

/// What a scan that read nothing says: the camera refused or missing; closed without a code says nothing.
String? scanWords(ScanResult r) => switch (r) {
      ScanDenied() => cameraDeniedText,
      ScanNoCamera() => noCameraText,
      ScanRead() || ScanCancelled() => null,
    };

class AddDeviceForm extends StatefulWidget {
  const AddDeviceForm({
    super.key,
    required this.hub,
    required this.onAdded,
    this.enabled = true,
    this.relaySet = false,
    this.scanner,
    this.openSettings,
    this.initialId,
  });
  final HubClient hub;
  final ValueChanged<String> onAdded;
  final bool enabled;

  /// This machine has a relay: add by bare ID instead of ID@IP.
  final bool relaySet;

  /// 扫码 opens this; null picks the camera scanner on phones and tablets and leaves the button off computers.
  final QrScanner? scanner;

  /// 去设置 after the camera was refused; null opens this app's page in the system settings.
  final VoidCallback? openSettings;

  /// What the ID field starts with: 重新添加 of a device whose ID is gone (security patrol spec §7.3.3).
  final String? initialId;

  @override
  State<AddDeviceForm> createState() => _AddDeviceFormState();
}

class _AddDeviceFormState extends State<AddDeviceForm> {
  late final _id = TextEditingController(text: widget.initialId);
  final _pw = TextEditingController();
  String? _error;
  bool _busy = false;

  /// The device a connect string is being used for; null otherwise.
  String? _connecting;

  @override
  void dispose() {
    _id.dispose();
    _pw.dispose();
    super.dispose();
  }

  /// Match the hub's ID@IP[:port] syntax; a bare IPv6 address uses the default.
  /// This is the remote peer's UDP port, never the local service IPC port.
  int? _peerPort(String host) {
    final at = host.indexOf('@');
    if (at < 0) return null;
    final address = host.substring(at + 1);
    if (InternetAddress.tryParse(address) != null) return 22028;
    final match = RegExp(r'^(?:\[([^\]]+)\]|([^:]+)):([0-9]+)$').firstMatch(address);
    if (match == null || InternetAddress.tryParse(match.group(1) ?? match.group(2)!) == null) return null;
    final port = int.tryParse(match.group(3)!);
    return port != null && port > 0 && port <= 65535 ? port : null;
  }

  Future<void> _add() async {
    final id = _id.text.trim();
    if (id.isEmpty || _busy || !widget.enabled) return;
    // Pasted while the form could not take it (`_idChanged`): never sent as an ID, which an error would quote.
    final text = connectText(id);
    if (text != null) {
      _id.clear();
      return _connect(text);
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final host = await widget.hub.addHost(id, _pw.text);
      if (!mounted) return;
      _id.clear();
      _pw.clear();
      widget.onAdded(host.id);
    } catch (e) {
      _error = addFailureWords(context, '$e', id, peerPort: _peerPort(id), relayed: !id.contains('@') && widget.relaySet);
    }
    if (mounted) setState(() => _busy = false);
  }

  /// The scanner this form offers, or null for none (computers: no back camera, pasting is enough).
  QrScanner? get _scanner => widget.scanner ?? (scanSupported(defaultTargetPlatform) ? scanConnectQr : null);

  Future<void> _paste() async {
    final clip = await clipboardText();
    if (!mounted) return;
    await _use(clip, missing: context.uiAWords.addDeviceNoConnectString);
  }

  /// 扫码: what the code says goes the way a paste goes; anything else is only said, never opened or followed.
  Future<void> _scan() async {
    final scanner = _scanner;
    if (scanner == null || _busy || !widget.enabled) return;
    setState(() => _error = null);
    final r = await scanner(context);
    if (!mounted) return;
    if (r case ScanRead(:final text)) return _use(text, missing: notRappCode);
    final words = scanWords(r);
    if (words != null) setState(() => _error = words);
  }

  /// Pasted or scanned [raw]: its connect string is added through [_connect]; without one, [missing] is said.
  Future<void> _use(String? raw, {required String missing}) async {
    final text = connectText(raw);
    if (text == null) {
      setState(() => _error = missing);
      return;
    }
    await _connect(text);
  }

  /// A connect string pasted into the ID field works like the button, and does not stay on screen.
  void _idChanged(String value) {
    final text = connectText(value);
    if (text == null || text.length == connectPrefix.length || _busy || !widget.enabled) return;
    _id.clear();
    _connect(text);
  }

  Future<void> _connect(String text) async {
    if (_busy || !widget.enabled) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await tryConnect(widget.hub, text, missing: notRappCode, wanted: () => mounted, onNamed: (name) {
      if (mounted) setState(() => _connecting = name);
    });
    if (!mounted) return;
    if (r.id case final id?) {
      _id.clear();
      _pw.clear();
      sayBar(ScaffoldMessenger.maybeOf(context), context.uiAWords.addDeviceAdded('${r.name}'));
      widget.onAdded(id);
    } else {
      _error = r.error;
    }
    if (mounted) {
      setState(() {
        _busy = false;
        _connecting = null;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Align(
          alignment: Alignment.centerLeft,
          child: Wrap(spacing: 8, runSpacing: 8, children: [
            RappButton.secondary(
              key: const Key('paste-connect'),
              label: context.uiAWords.addDevicePaste,
              onPressed: (_busy || !widget.enabled) ? null : _paste,
            ),
            if (_scanner != null)
              RappButton.secondary(
                key: const Key('scan-connect'),
                label: context.uiAWords.addDeviceScan,
                onPressed: (_busy || !widget.enabled) ? null : _scan,
              ),
          ]),
        ),
        if (_connecting != null)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(context.uiAWords.addDeviceConnecting('$_connecting'), style: TextStyle(color: t.muted)),
          ),
        const SizedBox(height: 8),
        TextField(
          key: const Key('add-id'),
          controller: _id,
          onChanged: _idChanged,
          decoration: InputDecoration(labelText: widget.relaySet ? context.uiAWords.addDeviceTheirId : context.uiAWords.addDeviceTheirIdIp),
        ),
        const SizedBox(height: 8),
        SecureTextField(
          key: const Key('add-password'),
          controller: _pw,
          decoration: InputDecoration(labelText: context.uiAWords.addDevicePassword),
          onSubmitted: (_) => _add(),
        ),
        const SizedBox(height: 8),
        Align(
          alignment: Alignment.centerRight,
          child: RappButton.primary(
            key: const Key('add-button'),
            label: context.uiAWords.addDeviceButton,
            onPressed: (_busy || !widget.enabled) ? null : _add,
          ),
        ),
        if (_error != null)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(_error!, style: TextStyle(color: t.accent)),
          ),
        if (_error == cameraDeniedText)
          Align(
            alignment: Alignment.centerLeft,
            child: RappButton.quiet(
              key: const Key('scan-settings'),
              label: context.uiAWords.addDeviceSettings,
              onPressed: widget.openSettings ?? () => unawaited(mobileChannel.openSettings()),
            ),
          ),
      ],
    );
  }
}

/// Why adding [input] failed, in words, by what the hub said ([raw]). Only the relay's own `unknown id`, asked about a bare
/// ID, means no device has it. At an address (`ID@IP`) the relay is not asked, so an unknown ID there is a device that
/// may only be off. The hub's longer words (`unknown id: …`) are about a device saved before, said as elsewhere.
String addFailureWords(BuildContext context, String raw, String input, {int? peerPort, bool relayed = false}) {
  final said = raw.trim().replaceFirst(RegExp(r'^(?:rapp-client|rapp-hub): '), '');
  final drop = dropOf(said);
  if (input.contains('@') && (drop == Drop.unknownId || drop == Drop.idGone)) return context.uiAWords.addDeviceMaybeOff;
  if (said == 'unknown id') return context.uiAWords.addDeviceNoSuchId;
  return connectionFailureHint(raw, peerPort: peerPort, relayed: relayed);
}
