// 设置里的“中心服务”：这台设备怎么找中心服务（rapp-center）（自动 / 关 / 手填地址），以及现在连得怎么样。
import 'package:flutter/material.dart';

import '../state/share_link_doc.dart';
import '../state/state_config.dart';
import '../state/state_sync.dart' hide Row;
import '../ui/controls.dart' show RappButton;
import '../ui/tokens.dart' show ControlMetrics, RappTokens;
import 'section_card.dart';
import 'share_link_dialog.dart';

class StateSection extends StatefulWidget {
  const StateSection({super.key, required this.sync, this.shareLink});

  final StateSync sync;

  /// Null (tests): no 分享外链 row.
  final ShareLinkDoc? shareLink;

  @override
  State<StateSection> createState() => _StateSectionState();
}

class _StateSectionState extends State<StateSection> {
  late final _url = TextEditingController(text: widget.sync.config.url);
  // Leaving the field saves it as Enter does (unless it is what is saved already).
  late final _focus = FocusNode()..addListener(_onFocus);
  String? _hint;
  // Picking 手填地址 shows the field before an address is saved.
  bool _manual = false;

  StateSync get _sync => widget.sync;

  @override
  void dispose() {
    _focus.dispose();
    _url.dispose();
    super.dispose();
  }

  void _onFocus() {
    if (_focus.hasFocus || !mounted) return;
    final v = _url.text.trim();
    final c = _sync.config;
    if (v.isEmpty || (c.mode == StateMode.manual && c.url == v)) return;
    _submit(v);
  }

  String _status() => switch (_sync.status) {
    StateStatus.connected => '已连上 ${_sync.url ?? ''}',
    StateStatus.unreachable => '连不上',
    StateStatus.none => '没找到中心服务',
    StateStatus.off => '已关',
    StateStatus.connecting => '连接中…',
  };

  void _pick(StateMode m) {
    setState(() {
      _manual = m == StateMode.manual;
      _hint = null;
    });
    if (m != StateMode.manual) _sync.setConfig(StateConfig(m));
  }

  void _submit(String v) {
    final bad = StateConfig.checkUrl(v);
    setState(() => _hint = bad);
    if (bad == null) _sync.setConfig(StateConfig(StateMode.manual, url: v.trim()));
  }

  Widget _choice(String label, StateMode m, StateMode current) {
    // Only a page that asks for it (ControlMetrics) makes the rows taller and spaced; otherwise as ever.
    final metrics = ControlMetrics.maybeOf(context);
    final tile = ListTile(
      dense: true,
      minTileHeight: metrics?.minHeight,
      contentPadding: EdgeInsets.zero,
      leading: Icon(m == current ? Icons.radio_button_checked : Icons.radio_button_unchecked),
      title: Text(label),
      onTap: () => _pick(m),
    );
    final gap = metrics?.gap;
    return gap == null ? tile : Padding(padding: EdgeInsets.only(bottom: gap), child: tile);
  }

  Widget _shareRow(ShareLinkDoc doc) => ListenableBuilder(
    listenable: doc,
    builder: (context, _) => Padding(
      key: const Key('share-link-row'),
      padding: const EdgeInsets.only(top: 12),
      child: Row(children: [
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            const Text('分享外链'),
            Text(
              doc.ready ? doc.expiry == ShareExpiry.never ? '默认永久' : '默认 ${doc.expiry.days} 天' : '还没填',
              style: Theme.of(context).textTheme.bodySmall?.copyWith(color: RappTokens.of(context).muted),
            ),
          ]),
        ),
        RappButton.secondary(
          key: const Key('share-link-edit'),
          label: '设置',
          onPressed: () => showShareLinkDialog(context, doc),
        ),
      ]),
    ),
  );

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _sync,
    builder: (context, _) {
      final mode = _manual ? StateMode.manual : _sync.config.mode;
      return SectionCard(title: '中心服务', children: [
        _choice('自动', StateMode.auto, mode),
        _choice('关', StateMode.off, mode),
        _choice('手填地址', StateMode.manual, mode),
        if (mode == StateMode.manual)
          TextField(
            controller: _url,
            focusNode: _focus,
            decoration: InputDecoration(isDense: true, hintText: 'http://', errorText: _hint),
            onSubmitted: _submit,
          ),
        const SizedBox(height: 4),
        Text(_status(), style: Theme.of(context).textTheme.bodySmall),
        if (widget.shareLink case final doc?) _shareRow(doc),
      ]);
    },
  );
}
