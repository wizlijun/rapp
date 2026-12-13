// Add-device form: a pasted connect string, or ID@IP plus password, with the error inline.
import 'dart:async' show unawaited;
import 'dart:io' show InternetAddress;

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show Clipboard;

import '../connect_qr.dart' show notRappCode;
import '../connect_text.dart';
import '../hub_client.dart';
import '../mobile_channel.dart';
import 'controls.dart';
import 'lifecycle.dart' show connectionFailureHint;
import 'qr_scan_page.dart';
import 'secure_text_field.dart';
import 'tokens.dart';

class AddDeviceForm extends StatefulWidget {
  const AddDeviceForm({
    super.key,
    required this.hub,
    required this.onAdded,
    this.enabled = true,
    this.relaySet = false,
    this.scanner,
    this.openSettings,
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

  @override
  State<AddDeviceForm> createState() => _AddDeviceFormState();
}

class _AddDeviceFormState extends State<AddDeviceForm> {
  final _id = TextEditingController();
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
      _error = connectionFailureHint('$e', peerPort: _peerPort(id), relayed: !id.contains('@') && widget.relaySet);
    }
    if (mounted) setState(() => _busy = false);
  }

  /// The scanner this form offers, or null for none (computers: no back camera, pasting is enough).
  QrScanner? get _scanner => widget.scanner ?? (scanSupported(defaultTargetPlatform) ? scanConnectQr : null);

  Future<void> _paste() async {
    String? clip;
    try {
      clip = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    } catch (_) {
      // Refused by the system (iOS asks the user): as if there were nothing.
    }
    if (!mounted) return;
    await _use(clip, missing: '剪贴板里没有连接串');
  }

  /// 扫码: what the code says goes the way a paste goes; anything else is only said, never opened or followed.
  Future<void> _scan() async {
    final scanner = _scanner;
    if (scanner == null || _busy || !widget.enabled) return;
    setState(() => _error = null);
    final r = await scanner(context);
    if (!mounted) return;
    switch (r) {
      case ScanRead(:final text):
        await _use(text, missing: notRappCode);
      case ScanDenied():
        setState(() => _error = cameraDeniedText);
      case ScanNoCamera():
        setState(() => _error = noCameraText);
      case ScanCancelled():
        break;
    }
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
    var name = '';
    try {
      final named = await widget.hub.readConnect(text);
      name = named.name.isEmpty ? named.id : named.name;
      if (!mounted) return;
      setState(() => _connecting = name);
      final host = await widget.hub.addConnect(text);
      if (!mounted) return;
      _id.clear();
      _pw.clear();
      ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text('已加上 $name')));
      widget.onAdded(host.id);
    } catch (e) {
      _error = connectError('$e', name) ?? connectionFailureHint('$e');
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
              label: '粘贴连接串',
              onPressed: (_busy || !widget.enabled) ? null : _paste,
            ),
            if (_scanner != null)
              RappButton.secondary(
                key: const Key('scan-connect'),
                label: '扫码',
                onPressed: (_busy || !widget.enabled) ? null : _scan,
              ),
          ]),
        ),
        if (_connecting != null)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text('正在连接 $_connecting…', style: TextStyle(color: t.muted)),
          ),
        const SizedBox(height: 8),
        TextField(
          key: const Key('add-id'),
          controller: _id,
          onChanged: _idChanged,
          decoration: InputDecoration(labelText: widget.relaySet ? '对方的 ID' : '对方的 ID@IP'),
        ),
        const SizedBox(height: 8),
        SecureTextField(
          key: const Key('add-password'),
          controller: _pw,
          decoration: const InputDecoration(labelText: '密码'),
          onSubmitted: (_) => _add(),
        ),
        const SizedBox(height: 8),
        Align(
          alignment: Alignment.centerRight,
          child: RappButton.primary(
            key: const Key('add-button'),
            label: '添加设备',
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
              label: '去设置',
              onPressed: widget.openSettings ?? () => unawaited(mobileChannel.openSettings()),
            ),
          ),
      ],
    );
  }
}
