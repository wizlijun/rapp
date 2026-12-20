// The "端口" section: the ports a device shares, and a way to share or stop sharing one.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/words.dart';
import '../shares.dart';
import '../system_open.dart' show openUrl;
import 'allow_dialog.dart';
import 'controls.dart';
import 'inline_edit.dart';
import 'lamp.dart';
import 'tokens.dart';
import 'alert_marks.dart';

/// Asks which devices may use [row]; null means leave it as it is.
typedef PickAllow = Future<List<String>?> Function(BuildContext context, ShareRow row, List<Device> known);

Future<List<String>?> _dialogPick(BuildContext context, ShareRow row, List<Device> known) =>
    showAllowDialog(context, candidates: known, current: row.allow);

class SharesSection extends StatefulWidget {
  const SharesSection({
    super.key,
    required this.api,
    this.to,
    this.pickAllow = _dialogPick,
    this.open = openUrl,
    this.online = true,
  });
  final SharesApi api;

  /// The device to ask; null is this one.
  final String? to;
  final PickAllow pickAllow;
  final Future<void> Function(String url) open;

  /// False while the service this section asks is unreachable; going back to true reloads once.
  final bool online;

  @override
  State<SharesSection> createState() => _SharesSectionState();
}

class _SharesSectionState extends State<SharesSection> {
  final _port = TextEditingController();
  final _note = TextEditingController();
  ShareTable? _table;
  Object? _loadError;
  bool _loading = true;
  bool _busy = false;
  String? _setError;
  final _warns = <int, String>{};
  int _seq = 0;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(SharesSection old) {
    super.didUpdateWidget(old);
    if (!old.online && widget.online) _load();
    if (old.to != widget.to || !identical(old.api, widget.api)) {
      _table = null;
      _loadError = null;
      _setError = null;
      _busy = false;
      _warns.clear();
      _load();
    }
  }

  @override
  void dispose() {
    _port.dispose();
    _note.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final seq = ++_seq;
    setState(() => _loading = true);
    try {
      final t = await widget.api.shares(to: widget.to);
      if (!mounted || seq != _seq) return;
      setState(() {
        _table = t;
        _loadError = null;
        _loading = false;
      });
    } catch (e) {
      if (!mounted || seq != _seq) return;
      setState(() {
        _table = null;
        _loadError = e;
        _loading = false;
      });
    }
  }

  /// Runs a set call; on success asks again, on failure leaves the table alone.
  Future<bool> _set(Future<void> Function() call) async {
    final seq = _seq;
    setState(() {
      _busy = true;
      _setError = null;
    });
    try {
      await call();
    } catch (e) {
      if (mounted && seq == _seq) {
        setState(() {
          _busy = false;
          _setError = shareErrorText(e);
        });
      }
      return false;
    }
    if (!mounted || seq != _seq) return false;
    setState(() => _busy = false);
    await _load();
    return true;
  }

  Future<void> _add() async {
    final port = parsePort(_port.text);
    if (port == null) {
      setState(() => _setError = context.uiMWords.sharesBadPort);
      return;
    }
    final note = _note.text.trim();
    final ok = await _set(() async {
      final r = await widget.api.share(to: widget.to, ports: [port], note: note.isEmpty ? null : note);
      for (final s in r) {
        if (s.warn != null) _warns[s.port] = s.warn!;
      }
    });
    if (ok && mounted) {
      _port.clear();
      _note.clear();
    }
  }

  Future<void> _pick(ShareRow row, List<Device> known) async {
    final allow = await widget.pickAllow(context, row, known);
    if (allow == null || !mounted) return;
    await _set(() async {
      await widget.api.share(to: widget.to, ports: [row.port], allow: allow);
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final table = _table;
    final err = _loadError;
    final hidden = err != null && shareErrorHidesInput(err);
    final w = context.uiMWords;
    Widget status(String s) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Text(s, style: TextStyle(color: t.muted)),
        );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.only(top: 8, bottom: 6),
          child: Row(
            children: [
              Expanded(child: Text(w.sharesTitle, style: TextStyle(color: t.text, fontWeight: FontWeight.w600))),
              RappButton.secondary(key: const Key('shares-refresh'), label: w.sharesRefresh, onPressed: _loading ? null : _load),
            ],
          ),
        ),
        if (table == null && _loading) status(w.sharesLoading),
        if (err != null) status(shareErrorText(err)),
        if (table != null) ...[
          if (table.rows.isEmpty) status(w.sharesNone),
          for (final r in table.rows)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: _ShareRowView(
                row: r,
                t: t,
                openEnabled: r.web && r.addr.isNotEmpty,
                warn: _warns[r.port],
                busy: _busy,
                onOpen: () => widget.open(r.addr),
                onUnshare: () => _set(() async {
                  await widget.api.unshare(to: widget.to, port: r.port);
                  _warns.remove(r.port);
                }),
                onAllow: () => _pick(r, table.known),
                ownTable: widget.to == null,
                canPickProto: !table.old,
                onProto: (p) => _set(() async {
                  await widget.api.share(to: widget.to, ports: [r.port], proto: p);
                }),
                onAck: () => _set(() async {
                  await widget.api.share(to: widget.to, ports: [r.port]);
                }),
                onNote: (s) => _set(() async {
                  await widget.api.share(to: widget.to, ports: [r.port], note: s.trim());
                }),
              ),
            ),
        ],
        if (!hidden && !(table == null && _loading)) _form(t, w),
      ],
    );
  }

  Widget _form(RappTokens t, UiML10n w) => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              SizedBox(
                width: 110,
                child: TextField(
                  key: const Key('share-port'),
                  controller: _port,
                  decoration: InputDecoration(hintText: w.sharesPortHint),
                  onSubmitted: (_) => _busy ? null : _add(),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: TextField(
                  key: const Key('share-note'),
                  controller: _note,
                  decoration: InputDecoration(hintText: w.sharesNoteHint),
                  onSubmitted: (_) => _busy ? null : _add(),
                ),
              ),
              const SizedBox(width: 8),
              RappButton.secondary(key: const Key('share-add'), label: w.sharesShare, onPressed: _busy ? null : _add),
            ],
          ),
          if (_setError != null)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: alertText(context, _setError!, key: const Key('share-error'), kind: AlertKind.fault),
            ),
        ],
      );
}

class _ShareRowView extends StatelessWidget {
  const _ShareRowView({
    required this.row,
    required this.t,
    required this.openEnabled,
    required this.warn,
    required this.busy,
    required this.onOpen,
    required this.onUnshare,
    required this.onAllow,
    required this.onNote,
    required this.ownTable,
    required this.canPickProto,
    required this.onProto,
    required this.onAck,
  });
  final ShareRow row;
  final RappTokens t;
  final bool openEnabled;
  final String? warn;
  final bool busy;
  final VoidCallback onOpen;
  final VoidCallback onUnshare;
  final VoidCallback onAllow;
  final ValueChanged<String> onNote;

  /// This device's own table: a missing address means no free number, not no way to the share.
  final bool ownTable;

  /// False for an older device, which would ignore a protocol.
  final bool canPickProto;
  final ValueChanged<String> onProto;

  /// Acknowledges a renumbering (a plain share call clears the notice).
  final VoidCallback onAck;

  static const _protos = ['http', 'https', 'tcp', 'ssh'];

  /// The notices under a row, in the exact words the CLI uses.
  List<String> _notices(UiML10n w) => [
        if (row.wanted != null && row.local != null) w.sharesHereIs('${row.local}', '${row.wanted}'),
        if (row.taken && row.local != null) w.sharesTakenHere('${row.local}', '${row.port}'),
      ];

  /// The protocol control: a menu in the style of the window menu; picking the current one is a no-op.
  Widget _protoPicker(UiML10n w) => Tooltip(
        message: w.sharesProtocol,
        child: RappDropdown<String>(
          key: Key('share-proto-${row.port}'),
          enabled: !busy,
          label: Text(row.proto),
          items: [for (final p in _protos) RappMenuItem<String>(value: p, label: p)],
          onSelected: (p) {
            if (p != row.proto) onProto(p);
          },
        ),
      );

  TextStyle get _mono => TextStyle(fontFamily: t.mono, fontFamilyFallback: t.monoFallback, color: t.muted);

  String _scope(UiML10n w) {
    if (row.allow.isEmpty) return w.sharesAllDevices;
    final names = row.allow.map((d) => d.name).join(w.sharesNamesSep);
    return row.mine ? w.sharesOnly(names) : w.sharesOnlyNotHere(names);
  }

  @override
  Widget build(BuildContext context) {
    final addr = row.addr;
    final w = context.uiMWords;
    // No address: the share is not for this computer (the scope button says so), or the
    // service has no local port left for it.
    final shown = addr.isNotEmpty ? addr : (row.mine ? (ownTable ? w.sharesNoFreeNumber : w.sharesNoLocalPort) : '');
    return Container(
      key: Key('share-row-${row.port}'),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: t.panelBox(border: t.line),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              StatusLamp(row.listening ? Lamp.active : Lamp.idle),
              const SizedBox(width: 10),
              SizedBox(width: 56, child: Text('${row.port}', style: _mono.copyWith(color: t.text))),
              if (row.temp)
                Padding(
                  padding: const EdgeInsets.only(right: 8),
                  child: Text(w.sharesTemp, key: Key('share-temp-${row.port}'), style: TextStyle(color: t.muted)),
                ),
              Expanded(
                child: InlineEdit(
                  key: Key('share-note-${row.port}'),
                  text: row.note,
                  placeholder: w.sharesNote,
                  onCommit: onNote,
                  style: TextStyle(color: t.muted),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(flex: 2, child: SelectableText(shown, style: _mono)),
            ],
          ),
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Wrap(
              spacing: 6,
              runSpacing: 4,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 220),
                  child: RappButton.secondary(key: Key('share-allow-${row.port}'), label: _scope(w), oneLine: true, onPressed: busy ? null : onAllow),
                ),
                if (canPickProto) _protoPicker(w),
                if (canPickProto && row.protoAuto) Text(w.sharesAuto, style: TextStyle(color: t.muted)),
                if (row.web)
                  RappButton.secondary(key: Key('share-open-${row.port}'), label: w.sharesOpen, onPressed: openEnabled ? onOpen : null),
                RappButton.secondary(
                  key: Key('share-copy-${row.port}'),
                  label: context.commonWords.copy,
                  onPressed: addr.isEmpty ? null : () => Clipboard.setData(ClipboardData(text: addr)),
                ),
                ConfirmButton(
                  key: Key('share-unshare-${row.port}'),
                  label: w.sharesUnshare,
                  onConfirmed: busy ? null : onUnshare,
                ),
              ],
            ),
          ),
          for (final n in _notices(w))
            Padding(padding: const EdgeInsets.only(top: 4), child: Text(n, style: TextStyle(color: t.muted))),
          // The notice names the new number: a share with none (the range had none left) has no notice.
          if (row.renumbered != null && row.local != null)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Row(children: [
                Flexible(
                  child: Text(w.sharesRenumbered('${row.renumbered!.from}', row.renumbered!.with_, '${row.local}'),
                      style: TextStyle(color: t.accent)),
                ),
                const SizedBox(width: 8),
                RappButton.secondary(key: Key('share-renumbered-ok-${row.port}'), label: w.sharesGotIt, onPressed: busy ? null : onAck),
              ]),
            ),
          if (warn != null)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(warn!, key: Key('share-warn-${row.port}'), style: TextStyle(color: t.accent)),
            ),
        ],
      ),
    );
  }
}
