/// The bottom sheet of the phone shell: 聊天 (it was 助理: round-table spec §7), 资源, 设备, 设置 (V1b Task 7). No project
/// section (P5).
library;

import 'package:flutter/material.dart';

import '../ui/tokens.dart';
import 'phone_nav.dart';
import 'widgets.dart';
import '../ui/popup_motion.dart';
import '../l10n/words.dart';

Future<void> showPhoneSheet(BuildContext context, PhoneNav nav) {
  return showModalBottomSheet<void>(
    context: context,
    sheetAnimationStyle: popupMotion(context),
    // A phone on its side has no room for the rows in the part of the height a sheet gets otherwise.
    isScrollControlled: true,
    backgroundColor: RappTokens.of(context).float.first,
    elevation: 0,
    builder: (sheet) {
      final t = RappTokens.of(sheet);
      final style = Theme.of(sheet).textTheme.bodyMedium;
      Widget row(String label, PhoneView v, {Listenable? dot, bool Function()? dotOn}) => InkWell(
            onTap: () {
              Navigator.of(sheet).pop();
              nav.open(v);
            },
            child: Container(
              constraints: const BoxConstraints(minHeight: phoneTap),
              alignment: Alignment.centerLeft,
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: dot == null
                  ? Text(label, style: style?.copyWith(color: t.text))
                  // Android: an update waits (the Pad puts the same 8 px muted dot on 本机).
                  : ListenableBuilder(
                      listenable: dot,
                      builder: (_, _) => Row(children: [
                        Text(label, style: style?.copyWith(color: t.text)),
                        if (dotOn!()) ...[
                          const SizedBox(width: 8),
                          ExcludeSemantics(
                            child: Container(
                              key: const Key('update-dot'),
                              width: 8,
                              height: 8,
                              decoration: BoxDecoration(color: t.muted, shape: BoxShape.circle),
                            ),
                          ),
                        ],
                      ]),
                    ),
            ),
          );
      // The whole width, as the pages (7e).
      return SafeArea(
        child: DecoratedBox(
          decoration: t.floatBox().copyWith(
              border: Border(top: t.side(t.line)), borderRadius: BorderRadius.zero),
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                row(sheet.chatWords.chatTitle, PhoneView.chat),
                const SizedBox(height: 12), // Q2
                row(sheet.phoneWords.sheetFiles, PhoneView.files),
                const SizedBox(height: 12),
                row(sheet.phoneWords.devicesTitle, PhoneView.devices),
                const SizedBox(height: 12),
                row(sheet.commonWords.settings, PhoneView.settings, dot: nav.update, dotOn: () => nav.update?.badge ?? false),
              ],
            ),
          ),
        ),
      );
    },
  );
}
