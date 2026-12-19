import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/words.dart';
import '../linux_firewall.dart';
import '../ui/controls.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

typedef FirewallCheck = Future<FirewallReport> Function({required int port,
  required List<String> localAddresses, bool authorize});

class LinuxFirewallSection extends StatefulWidget {
  const LinuxFirewallSection({super.key, required this.port, required this.localAddresses,
    this.check = checkLinuxFirewall});
  final int port;
  final List<String> localAddresses;
  final FirewallCheck check;

  @override
  State<LinuxFirewallSection> createState() => _LinuxFirewallSectionState();
}

class _LinuxFirewallSectionState extends State<LinuxFirewallSection> {
  FirewallReport? _report;
  bool _busy = false;
  int _generation = 0;

  @override
  void initState() {
    super.initState();
    _check(false);
  }

  @override
  void didUpdateWidget(LinuxFirewallSection oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.port != widget.port || oldWidget.localAddresses.join(',') != widget.localAddresses.join(',')) {
      _report = null;
      _check(false);
    }
  }

  Future<void> _check(bool authorize) async {
    final generation = ++_generation;
    setState(() => _busy = true);
    FirewallReport report;
    try {
      report = await widget.check(port: widget.port, localAddresses: widget.localAddresses, authorize: authorize);
    } catch (_) {
      report = const FirewallReport();
    }
    if (!mounted || generation != _generation) return;
    setState(() { _report = report; _busy = false; });
  }

  Future<void> _showHelp() async {
    final peer = TextEditingController(text: _report?.blockedPeers.firstOrNull ?? '');
    await showDialog<void>(context: context, animationStyle: popupMotion(context), builder: (context) => StatefulBuilder(builder: (context, update) {
      final command = ufwAllowCommand(peer.text, widget.port);
      final w = context.pagesWords;
      return AlertDialog(
        title: Text(w.firewallAllowTitle('${widget.port}')),
        content: SizedBox(width: 500, child: SingleChildScrollView(child: Column(
          mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(w.firewallUfwHelp),
            const SizedBox(height: 12),
            TextField(key: const Key('firewall-peer'), controller: peer,
              decoration: InputDecoration(labelText: w.firewallPeerLabel), onChanged: (_) => update(() {})),
            const SizedBox(height: 12),
            if (command != null) SelectableText(command)
            else Text(w.firewallPeerEmpty),
            const SizedBox(height: 12),
            Text(w.firewallAfter),
          ],
        ))),
        actions: [
          RappButton.quiet(label: context.commonWords.close, onPressed: () => Navigator.pop(context)),
          RappButton.quiet(label: w.firewallCopyCommand, onPressed: command == null ? null : () async {
            await Clipboard.setData(ClipboardData(text: command));
            if (context.mounted) sayBar(ScaffoldMessenger.of(context), w.firewallCopied);
          }),
        ],
      );
    }));
    peer.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final report = _report;
    final peers = report?.blockedPeers ?? const <String>[];
    final w = context.pagesWords;
    final port = '${widget.port}';
    final message = peers.isNotEmpty
      ? w.firewallBlocked(peers.join(w.firewallPeerJoin), port)
      : report?.ufwEnabled == true
        ? w.firewallUfwOn(port)
        : w.firewallLan(port);
    return Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: Column(
      key: const Key('linux-firewall'), crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(message),
        if (report != null && peers.isEmpty)
          Text(report.journalChecked ? w.firewallNoRecord : w.firewallUnchecked),
        Wrap(spacing: 8, children: [
          RappButton.quiet(label: _busy ? w.firewallChecking : w.firewallCheck, onPressed: _busy ? null : () => _check(true)),
          RappButton.quiet(label: w.firewallHowTo, onPressed: _showHelp),
        ]),
        Text(w.firewallCheckNote, style: const TextStyle(fontSize: 12)),
      ],
    ));
  }
}
