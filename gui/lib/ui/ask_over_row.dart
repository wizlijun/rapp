// 全局设置 and the phone's 设置 → 超过多大先问: from which size on a tapped file is asked about (session-resources spec §16).
import 'package:flutter/material.dart';

import 'controls.dart';
import 'main_state.dart';
import 'prefs.dart' show askOverSizes;
import 'tokens.dart';

class AskOverRow extends StatelessWidget {
  const AskOverRow({super.key, required this.state, required this.style});
  final MainState state;
  final TextStyle style;

  @override
  Widget build(BuildContext context) {
    final now = state.prefs.askOverMb;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
      child: Row(children: [
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('超过多大先问', style: style),
            Text('点开终端里的文件，要下载的比这大就先问你', style: style.copyWith(color: RappTokens.of(context).muted)),
          ]),
        ),
        const SizedBox(width: 8),
        RappDropdown<int>(
          key: const Key('ask-over'),
          current: now,
          textStyle: style,
          semanticLabel: '超过多大先问，$now MB',
          label: Text('$now MB'),
          items: [for (final mb in askOverSizes) RappMenuItem(value: mb, label: '$mb MB')],
          onSelected: state.setAskOverMb,
        ),
      ]),
    );
  }
}
