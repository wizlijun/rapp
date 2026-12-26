// 「通知」 (Notifications, push spec §8): the 推送通知 (iOS) or 后台提醒 (Android) switch with what it sends, 安静时段 once it
// is on, and on Android the way to the phone maker's background settings. A card in the Pad's 「全局设置」, a page of its
// own from the phone's settings. iOS and Android only.
import 'package:flutter/material.dart';

import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../pages/section_card.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'push_coordinator.dart';

String _hm(int m) => '${(m ~/ 60).toString().padLeft(2, '0')}:${(m % 60).toString().padLeft(2, '0')}';

/// What the line under the switch says, or null.
String? pushStatusText(PagesL10n w, PushStatus s) => switch (s) {
      PushStatus.working => w.pushWorking,
      PushStatus.denied => w.pushDenied,
      PushStatus.noEntitlement => w.pushNoEntitlement,
      PushStatus.notSetUp => w.pushNotSetUp,
      PushStatus.failed => w.pushFailed,
      PushStatus.off || PushStatus.on => null,
    };

class PushSettingsBody extends StatelessWidget {
  const PushSettingsBody({super.key, required this.push});
  final PushCoordinator push;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: push,
        builder: (context, _) {
          final w = context.pagesWords;
          final t = RappTokens.of(context);
          final small = (Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12)).copyWith(color: t.muted);
          final s = push.settings;
          final status = pushStatusText(w, push.status);
          Future<void> pick(int now, void Function(int) set) async {
            final got = await showTimePicker(context: context, initialTime: TimeOfDay(hour: now ~/ 60, minute: now % 60));
            if (got != null) set(got.hour * 60 + got.minute);
          }

          return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
            RappSwitchRow(
              key: const Key('push-switch'),
              label: push.ios ? w.pushSwitchIos : w.pushSwitchAndroid,
              note: push.ios ? w.pushNoteIos : w.pushNoteAndroid,
              value: s.on,
              onChanged: push.busy ? null : (v) => push.setOn(v),
            ),
            if (status != null)
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
                child: Text(status,
                    key: const Key('push-status'),
                    style: push.status == PushStatus.working ? small : small.copyWith(color: t.danger, fontWeight: FontWeight.w600)),
              ),
            if (s.on) ...[
              RappSwitchRow(
                key: const Key('push-quiet'),
                label: w.pushQuiet,
                note: s.quietOn ? w.pushQuietNote(_hm(s.quietFrom), _hm(s.quietTo)) : null,
                value: s.quietOn,
                onChanged: (v) => push.setQuiet(on: v),
              ),
              if (s.quietOn)
                Wrap(spacing: 8, children: [
                  RappButton.quiet(
                    key: const Key('push-quiet-from'),
                    label: '${w.pushQuietFrom} ${_hm(s.quietFrom)}',
                    onPressed: () => pick(s.quietFrom, (m) => push.setQuiet(from: m)),
                  ),
                  RappButton.quiet(
                    key: const Key('push-quiet-to'),
                    label: '${w.pushQuietTo} ${_hm(s.quietTo)}',
                    onPressed: () => pick(s.quietTo, (m) => push.setQuiet(to: m)),
                  ),
                ]),
              if (!push.ios) ...[
                Padding(padding: const EdgeInsets.fromLTRB(4, 8, 4, 4), child: Text(w.pushVendorNote, style: small)),
                Align(
                  alignment: Alignment.centerLeft,
                  child: RappButton.quiet(
                    key: const Key('push-vendor'),
                    label: w.pushVendor,
                    onPressed: () async {
                      final none = w.pushVendorNone;
                      final messenger = ScaffoldMessenger.maybeOf(context);
                      if (!await push.openVendor()) messenger?.showSnackBar(SnackBar(content: Text(none)));
                    },
                  ),
                ),
              ],
            ],
          ]);
        },
      );
}

/// The card in the Pad's 「全局设置」.
class PushSection extends StatelessWidget {
  const PushSection({super.key, required this.push});
  final PushCoordinator push;

  @override
  Widget build(BuildContext context) => SectionCard(title: context.pagesWords.pushPage, children: [PushSettingsBody(push: push)]);
}

/// The phone's own page, from its settings.
Future<void> openPushSettingsPage(BuildContext context, PushCoordinator push) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (context) {
      final t = RappTokens.of(context);
      return Scaffold(
        backgroundColor: t.bg,
        appBar: AppBar(
            backgroundColor: t.bg, foregroundColor: t.text, title: Text(context.pagesWords.pushPage, style: TextStyle(color: t.text))),
        body: ListView(key: const Key('push-page'), padding: const EdgeInsets.all(16), children: [PushSettingsBody(push: push)]),
      );
    }));
