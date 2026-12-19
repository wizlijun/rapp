// 还没有设备 (LAN first launch, first-run spec 5.1): where an iPhone, iPad or Android device with its own hub and no
// devices starts. 扫码添加 is the one main way on; a pasted connect string adds a device right here too; the add form
// (ID and password) and the demo stay a tap away, and 离开 Wi-Fi 也想连？ leads to the access page.
import 'package:flutter/material.dart';

import '../connect_qr.dart' show notRappCode;
import '../hub_client.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../phone/widgets.dart' show PhoneButton, phoneTap;
import 'add_device_form.dart' show clipboardText, scanWords, tryConnect;
import 'controls.dart';
import 'qr_scan_page.dart';
import 'say_bar.dart';
import 'tokens.dart';

class LanStart extends StatefulWidget {
  const LanStart({
    super.key,
    required this.hub,
    required this.onManual,
    required this.onAdded,
    this.scanner,
    this.onAccess,
    this.onDemo,
    this.phone = false,
  });

  /// The in-app hub: a scanned or pasted connect string is added through it.
  final HubClient hub;

  /// 手动填 ID 和密码: the device list with its add form open.
  final VoidCallback onManual;

  /// A device was added here, by its id.
  final ValueChanged<String> onAdded;

  /// 扫码添加 opens this; null opens the camera page.
  final QrScanner? scanner;

  /// 离开 Wi-Fi 也想连？ (the access page); null hides the line (access is already set).
  final VoidCallback? onAccess;

  /// 看演示; null hides the button (no demo here, or this is the demo).
  final VoidCallback? onDemo;

  /// The phone shell's tall buttons in place of the pad's.
  final bool phone;

  @override
  State<LanStart> createState() => _LanStartState();
}

class _LanStartState extends State<LanStart> {
  /// A scan, a paste or an add is under way: every button waits for it.
  bool _busy = false;

  /// The device a connect string is being added for; null otherwise.
  String? _connecting;
  String? _error;

  void _start() => setState(() {
        _busy = true;
        _error = null;
      });

  Future<void> _paste() async {
    if (_busy) return;
    _start();
    final clip = await clipboardText();
    if (!mounted) return;
    await _use(clip, missing: context.uiAWords.lanStartNoConnectString);
  }

  /// 扫码添加: the scanner at once. A code goes the way a paste goes; closed without one, nothing is said.
  Future<void> _scan() async {
    if (_busy) return;
    _start();
    final ScanResult r;
    try {
      r = await (widget.scanner ?? scanConnectQr)(context);
    } catch (_) {
      if (mounted) setState(() => _busy = false);
      return;
    }
    if (!mounted) return;
    if (r case ScanRead(:final text)) return _use(text, missing: notRappCode);
    setState(() {
      _busy = false;
      _error = scanWords(r);
    });
  }

  /// Adds [raw]'s device. Said and handed on even if the card went meanwhile: the hub listing the new device is what
  /// takes the card away.
  Future<void> _use(String? raw, {required String missing}) async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    final w = context.uiAWords;
    final onAdded = widget.onAdded;
    final r = await tryConnect(widget.hub, raw, missing: missing, onNamed: (name) {
      if (mounted) setState(() => _connecting = name);
    });
    if (r.id case final id?) {
      sayBar(messenger, w.lanStartAdded('${r.name}'));
      onAdded(id);
    }
    if (mounted) {
      setState(() {
        _busy = false;
        _connecting = null;
        _error = r.error;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final phone = widget.phone;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final head = style.copyWith(color: t.text, fontWeight: FontWeight.w600);
    final note = style.copyWith(color: t.muted);
    final access = widget.onAccess, demo = widget.onDemo;
    final w = context.uiAWords;
    VoidCallback? on(VoidCallback f) => _busy ? null : f;
    Widget button(String label, Key key, VoidCallback onTap, {bool primary = false}) => phone
        ? PhoneButton(key: key, label: label, onPressed: on(onTap), primary: primary)
        : Align(
            alignment: Alignment.centerLeft,
            child: primary
                ? RappButton.primary(key: key, label: label, onPressed: on(onTap))
                : RappButton.secondary(key: key, label: label, onPressed: on(onTap)),
          );
    Widget weak(String label, Key key, VoidCallback onTap) {
      final b = RappButton.quiet(key: key, label: label, onPressed: on(onTap));
      return Align(
        alignment: Alignment.centerLeft,
        child: phone ? ConstrainedBox(constraints: const BoxConstraints(minHeight: phoneTap), child: b) : b,
      );
    }

    const gap = SizedBox(height: 8);
    final error = _error;
    return Container(
      key: const Key('lan-start'),
      padding: const EdgeInsets.all(16),
      decoration: t.panelBox(),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(w.lanStartNoDevices, style: head),
        const SizedBox(height: 12),
        button(w.lanStartScan, const Key('lan-start-scan'), _scan, primary: true),
        gap,
        button(w.lanStartPaste, const Key('lan-start-paste'), _paste),
        if (_connecting case final name?)
          Padding(padding: const EdgeInsets.only(top: 8), child: Text(w.lanStartConnecting(name), style: note)),
        gap,
        weak(w.lanStartManual, const Key('lan-start-add'), widget.onManual),
        if (demo != null) weak(w.lanStartDemo, const Key('lan-start-demo'), demo),
        Padding(padding: const EdgeInsets.only(top: 8), child: Text(w.lanStartQrNote, style: note)),
        if (access != null)
          InkWell(
            key: const Key('lan-start-access'),
            onTap: on(access),
            child: Container(
              constraints: BoxConstraints(minHeight: phone ? phoneTap : controlHeightOf(context)),
              alignment: Alignment.centerLeft,
              child: Row(mainAxisSize: MainAxisSize.min, children: [
                Flexible(child: Text(w.lanStartAway, style: note)),
                Text(' ›', style: note),
              ]),
            ),
          ),
        if (error != null)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(error, key: const Key('lan-start-error'), style: style.copyWith(color: t.accent)),
          ),
        if (error == cameraDeniedText)
          Align(
            alignment: Alignment.centerLeft,
            child: RappButton.quiet(
              key: const Key('lan-start-settings'),
              label: w.lanStartSettings,
              onPressed: () => mobileChannel.openSettings(),
            ),
          ),
      ]),
    );
  }
}
