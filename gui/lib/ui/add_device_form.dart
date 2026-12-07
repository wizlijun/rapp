// Add-device form: a pasted connect string, or ID@IP plus password, with the error inline.
import 'dart:io' show InternetAddress;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show Clipboard;

import '../connect_text.dart';
import '../hub_client.dart';
import 'controls.dart';
import 'lifecycle.dart' show connectionFailureHint;
import 'secure_text_field.dart';
import 'tokens.dart';

class AddDeviceForm extends StatefulWidget {
  const AddDeviceForm({
    super.key,
    required this.hub,
    required this.onAdded,
    this.enabled = true,
    this.relaySet = false,
  });
  final HubClient hub;
  final ValueChanged<String> onAdded;
  final bool enabled;

  /// This machine has a relay: add by bare ID instead of ID@IP.
  final bool relaySet;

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

  Future<void> _paste() async {
    String? clip;
    try {
      clip = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    } catch (_) {
      // Refused by the system (iOS asks the user): as if there were nothing.
    }
    if (!mounted) return;
    final text = connectText(clip);
    if (text == null) {
      setState(() => _error = '剪贴板里没有连接串');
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
          child: RappButton.secondary(
            key: const Key('paste-connect'),
            label: '粘贴连接串',
            onPressed: (_busy || !widget.enabled) ? null : _paste,
          ),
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
      ],
    );
  }
}
