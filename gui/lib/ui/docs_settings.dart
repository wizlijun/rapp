// 组件 → 实时文档 → 设置: whether the person's own devices may write in the documents of this one (live documents step 2 spec
// §4.1). Off until it is switched on here or with `rapp components set docs`.
import 'package:flutter/material.dart';

import '../components_model.dart';
import '../l10n/words.dart';
import 'components_page.dart' show componentRefusalWord, componentsOfflineText;
import 'components_source.dart';
import 'tokens.dart';

/// The page as the components page opens it (its 「设置 ›」).
Widget docsSettingsBuilder(BuildContext context, ComponentsSource source, ComponentItem item) => DocsSettingsPage(components: source, item: item);

class DocsSettingsPage extends StatefulWidget {
  const DocsSettingsPage({super.key, required this.components, required this.item});
  final ComponentsSource components;
  final ComponentItem item;

  @override
  State<DocsSettingsPage> createState() => _DocsSettingsPageState();
}

class _DocsSettingsPageState extends State<DocsSettingsPage> {
  /// What was just asked, until the answer: the switch shows it and takes no taps.
  bool? _want;
  String? _note;

  ComponentItem get _item => widget.components.items?.where((c) => c.id == widget.item.id).firstOrNull ?? widget.item;

  Future<void> _set(bool on) async {
    final w = context.uiAWords;
    setState(() {
      _want = on;
      _note = null;
    });
    String? note;
    try {
      final r = await widget.components.set(widget.item.id, config: {'write': on}, rev: _item.rev);
      if (r.stale) note = w.componentsStale;
    } catch (e) {
      note = componentRefusalWord(e, w);
    }
    if (!mounted) return;
    setState(() {
      _want = null;
      _note = note;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final small = Theme.of(context).textTheme.bodySmall;
    return ListenableBuilder(
      listenable: widget.components,
      builder: (context, _) {
        final offline = widget.components.offline;
        final on = _want ?? _item.config?['write'] == true;
        return Scaffold(
          backgroundColor: t.bg,
          appBar: AppBar(
            backgroundColor: t.bg,
            foregroundColor: t.text,
            title: Text(w.docsSettingsTitle(widget.components.deviceName), style: TextStyle(color: t.text)),
          ),
          body: ListView(key: const Key('docs-settings'), padding: const EdgeInsets.all(16), children: [
            if (offline)
              Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: Text(componentsOfflineText, key: const Key('docs-settings-offline'), style: TextStyle(color: t.muted)),
              ),
            Row(children: [
              Expanded(child: Text(w.docsSettingsWrite, style: TextStyle(color: t.text, fontWeight: FontWeight.w600))),
              const SizedBox(width: 8),
              Semantics(
                label: w.docsSettingsWrite,
                child: Switch(key: const Key('docs-write'), value: on, onChanged: offline || _want != null ? null : _set),
              ),
            ]),
            const SizedBox(height: 4),
            Text(w.docsSettingsWriteNote, style: small?.copyWith(color: t.muted)),
            if (_note case final note?)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(note, key: const Key('docs-settings-note'), style: small?.copyWith(color: t.accent)),
              ),
          ]),
        );
      },
    );
  }
}
