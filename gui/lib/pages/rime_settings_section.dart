// 全局设置 on iOS and Android, under 实体键盘用内置输入法 while it is on: the 词库 choice, 重新部署 and the engine's status.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:rapp_rime/rapp_rime.dart';

import '../embed/rime_glue.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';

/// Where 「我的目录」 is: the Files app on iOS; on Android the app's folder on shared storage (USB or a file manager).
/// In [w]; Chinese if none (what a test without the delegates sees).
String rimeFolderHintIn([PagesL10n? w]) {
  final words = w ?? lookupPagesL10n(const Locale('zh'));
  return defaultTargetPlatform == TargetPlatform.android ? words.rimeFolderHintAndroid : words.rimeFolderHintIos;
}

String get rimeFolderHint => rimeFolderHintIn();

class RimeSettingsSection extends StatelessWidget {
  const RimeSettingsSection({super.key, required this.glue});

  final RimeGlue glue;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: glue.state,
        builder: (context, _) => glue.enabled ? _RimeRows(glue: glue) : const SizedBox.shrink(),
      );
}

class _RimeRows extends StatefulWidget {
  const _RimeRows({required this.glue});

  final RimeGlue glue;

  @override
  State<_RimeRows> createState() => _RimeRowsState();
}

class _RimeRowsState extends State<_RimeRows> with WidgetsBindingObserver {
  bool _folderReady = false;

  RimeGlue get _glue => widget.glue;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _loadFolder();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  /// Back from the Files app (where the Rime folder is added): ask again whether it is there.
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) _loadFolder();
  }

  Future<void> _loadFolder() async {
    final f = await _glue.userFolder();
    if (mounted) setState(() => _folderReady = f.ready);
  }

  static String _statusText(RimeStatus s, PagesL10n w) => switch (s.state) {
        RimeState.off => '',
        RimeState.starting => w.rimeDeploying,
        RimeState.ready => w.rimeReady,
        RimeState.error => w.rimeError(s.message),
      };

  @override
  Widget build(BuildContext context) {
    final user = _glue.dictionary == RimeDictionary.user;
    final w = context.pagesWords;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Row(key: const Key('rime-dictionary'), mainAxisSize: MainAxisSize.min, children: [
        RappChoice(label: w.rimeBundled, selected: !user, onTap: () => _glue.setDictionary(RimeDictionary.bundled)),
        const SizedBox(width: 16),
        RappChoice(
          label: w.rimeMine,
          selected: user,
          dim: !_folderReady,
          onTap: _folderReady ? () => _glue.setDictionary(RimeDictionary.user) : null,
        ),
      ]),
      if (!_folderReady)
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Text(rimeFolderHintIn(w), style: TextStyle(color: RappTokens.of(context).muted, fontSize: 12)),
        ),
      Row(children: [
        RappButton.secondary(
          key: const Key('rime-redeploy'),
          label: w.rimeRedeploy,
          onPressed: () {
            _glue.redeploy();
            _loadFolder();
          },
        ),
        const SizedBox(width: 12),
        Expanded(
          child: ListenableBuilder(
            listenable: _glue.rime,
            builder: (context, _) => Text(_statusText(_glue.rime.status, w), key: const Key('rime-status')),
          ),
        ),
      ]),
    ]);
  }
}
