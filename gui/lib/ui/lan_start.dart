// 还没有设备 (LAN first launch): where an iPhone, iPad or Android device with its own hub and no devices starts.
// Two ways on: a device on the same Wi-Fi by ID@IP and password, or a relay and key to reach one anywhere. And a
// demo, for someone with no computer running rApp at hand.
import 'package:flutter/material.dart';

import '../phone/widgets.dart' show PhoneButton;
import 'controls.dart';
import 'tokens.dart';

class LanStart extends StatelessWidget {
  const LanStart({super.key, required this.onAdd, this.onAccess, this.onDemo, this.phone = false});

  /// 添加设备: the device list with its add form open.
  final VoidCallback onAdd;

  /// 设置接入点和 key; null hides the line (a key is already set).
  final VoidCallback? onAccess;

  /// 看演示; null hides the line (no demo here, or this is the demo).
  final VoidCallback? onDemo;

  /// The phone shell's tall buttons in place of the pad's.
  final bool phone;

  Widget _button(String label, Key key, VoidCallback onTap, {bool primary = false}) => phone
      ? PhoneButton(key: key, label: label, onPressed: onTap, primary: primary)
      : primary
          ? RappButton.primary(key: key, label: label, onPressed: onTap)
          : RappButton.secondary(key: key, label: label, onPressed: onTap);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    final head = style.copyWith(color: t.text, fontWeight: FontWeight.w600);
    final note = style.copyWith(color: t.muted);
    final access = onAccess, demo = onDemo;
    Widget line(String label, Widget button, [String? hint]) => Padding(
          padding: const EdgeInsets.only(top: 12),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(label, style: style.copyWith(color: t.text)),
            const SizedBox(height: 6),
            phone ? button : Align(alignment: Alignment.centerLeft, child: button),
            if (hint != null) Padding(padding: const EdgeInsets.only(top: 6), child: Text(hint, style: note)),
          ]),
        );
    return Container(
      key: const Key('lan-start'),
      padding: const EdgeInsets.all(16),
      decoration: t.panelBox(),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text('还没有设备', style: head),
        line('同一 Wi-Fi：', _button('添加设备', const Key('lan-start-add'), onAdd, primary: true),
            '在电脑 rApp 的「本机」里能看到 ID、局域网地址和密码'),
        if (access != null) line('跨网络：', _button('设置接入点和 key', const Key('lan-start-access'), access)),
        if (demo != null) line('先看看：', _button('看演示', const Key('lan-start-demo'), demo), '用示例设备试一遍，不用连电脑'),
      ]),
    );
  }
}
