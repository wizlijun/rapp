// 「汇报位置」开关（pos report spec §5）：Pad、Mac 在「全局设置」，手机在设置页。关着时下面一行是说明，开着时是最近一次的结果；
// 取不到时那一行变红，没给权限或定位服务关着时带「去设置」。
import 'package:flutter/material.dart';

import '../pages/section_card.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'pos_core.dart';
import 'pos_reporter.dart';

const posOffNote = '打开后，你点卡片时顺带记下所在位置，交给中心服务。30 分钟最多记一次，没挪地方不重复交。';

/// The row in a card of its own, for 「全局设置」 (Pad, Mac).
class PosSection extends StatelessWidget {
  const PosSection({super.key, required this.reporter});
  final PosReporter reporter;

  @override
  Widget build(BuildContext context) => SectionCard(title: '位置', children: [PosSettingsRow(reporter: reporter)]);
}

class PosSettingsRow extends StatelessWidget {
  const PosSettingsRow({super.key, required this.reporter});
  final PosReporter reporter;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: reporter,
        builder: (context, _) {
          final t = RappTokens.of(context);
          final base = Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12);
          final on = reporter.enabled;
          final s = reporter.status;
          final bad = on && posStatusIsError(s);
          final text = on ? posStatusText(s, mac: reporter.os == 'macos') : posOffNote;
          final settings = on && s is PosFailed && (s.fail == PosFail.denied || s.fail == PosFail.off);
          return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
            RappSwitchRow(
              key: const Key('pos-switch'),
              label: '汇报位置',
              value: on,
              onChanged: (v) => reporter.setEnabled(v),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4),
              child: Row(children: [
                Expanded(
                  child: Text(
                    text,
                    key: const Key('pos-line'),
                    style: base.copyWith(color: bad ? t.danger : t.muted, fontWeight: bad ? FontWeight.w600 : null),
                  ),
                ),
                if (settings) ...[
                  const SizedBox(width: 8),
                  RappButton.quiet(key: const Key('pos-settings'), label: '去设置', onPressed: reporter.openSettings),
                ],
              ]),
            ),
          ]);
        },
      );
}
