/// The settings page: theme, 你的头像, 应用锁, this device, 中心服务 (V1b Task 7), 超过多大先问, 取到本机的文件, 语音识别, 项目经理, 开源许可; on Android also 版本与升级.
library;

import 'package:flutter/material.dart';

import '../files/from_list.dart' show FromSizeRow;
import '../l10n/language.dart';
import '../l10n/words.dart';
import '../pages/android_update_section.dart';
import '../pages/app_lock_section.dart';
import '../pages/ios_local_section.dart';
import '../pages/owner_face_section.dart';
import '../pages/licenses_page.dart' show openLicensesPage;
import '../pos/pos_settings_row.dart';
import '../push/push_settings_page.dart' show openPushSettingsPage;
import '../pages/sec_page.dart' show openSecPage;
import '../pages/sec_source.dart' show secSourceOf;
import '../pages/trust_page.dart' show TrustSettingsRow, openTrustDevicesPage, trustSources;
import '../pages/state_section.dart';
import '../pages/sync_section.dart';
import '../ui/ask_over_row.dart';
import '../ui/components_page.dart' show openComponentsDevicesPage;
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import '../ui/voice_engine_row.dart';
import '../view/web_data_row.dart';
import 'phone_nav.dart';
import 'project_pm_page.dart';
import 'widgets.dart';

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.state, required this.nav});
  final MainState state;
  final PhoneNav nav;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    return PhonePage(
      title: context.commonWords.settings,
      onBack: nav.home,
      child: ListenableBuilder(
        listenable: state,
        builder: (context, _) {
          final hub = state.hub;
          return ListView(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            children: [
              for (final th in themeOrder)
                Padding(
                  padding: const EdgeInsets.only(bottom: 12), // Q2
                  child: InkWell(
                    onTap: () => state.setTheme(th),
                    child: Container(
                      constraints: const BoxConstraints(minHeight: phoneTap),
                      alignment: Alignment.centerLeft,
                      child: Row(children: [
                        Expanded(
                          child: Text(themeLabel(th),
                              style: style?.copyWith(
                                  color: th == state.prefs.theme ? t.text : t.muted,
                                  fontWeight: th == state.prefs.theme ? FontWeight.w600 : null)),
                        ),
                        if (th == state.prefs.theme) Icon(Icons.check, size: 18, color: t.text),
                      ]),
                    ),
                  ),
                ),
              // 语言 (i18n spec §3): 跟随系统 or one kept from now on.
              Padding(
                padding: const EdgeInsets.only(top: 12, bottom: 4),
                child: Text(context.commonWords.language, style: style?.copyWith(color: t.muted)),
              ),
              for (final (id, label) in languageChoices(context.commonWords))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12), // Q2
                  child: InkWell(
                    key: Key('language-$id'),
                    onTap: () => state.setLanguage(languageOfChoice(id)),
                    child: Container(
                      constraints: const BoxConstraints(minHeight: phoneTap),
                      alignment: Alignment.centerLeft,
                      child: Row(children: [
                        Expanded(
                          child: Text(label,
                              style: style?.copyWith(
                                  color: id == languageChoiceOf(state.prefs.language) ? t.text : t.muted,
                                  fontWeight: id == languageChoiceOf(state.prefs.language) ? FontWeight.w600 : null)),
                        ),
                        if (id == languageChoiceOf(state.prefs.language)) Icon(Icons.check, size: 18, color: t.text),
                      ]),
                    ),
                  ),
                ),
              // 你的头像 (owner-face spec §3): the phone has no 全局设置, so here.
              Padding(
                padding: const EdgeInsets.only(top: 12, bottom: 8),
                child: Text(context.rootWords.ownerFaceSection, style: style?.copyWith(color: t.muted)),
              ),
              Padding(
                padding: const EdgeInsets.only(bottom: 12),
                child: OwnerFaceRow(doc: state.ownerFace, pick: state.canPickOwnerFace ? state.pickOwnerFace : null, name: state.lastCall),
              ),
              // Q1/Q2: the shared sections' controls are 56 high and 12 apart here (the Pad keeps 48 and 8).
              ControlMetrics(
                minHeight: phoneTap,
                gap: 12,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    const AppLockSection(),
                    if (hub != null)
                      IosLocalSection(hub: hub, prefs: state.prefs, onPrefs: state.savePrefs, data: state.data, names: state.names),
                    if (state.stateSync != null) StateSection(sync: state.stateSync!, shareLink: state.shareLinkDoc),
                    if (state.stateSync != null)
                      SyncSection(
                        state: state,
                        centers: () async => centerIdsOf(hub?.portMaps ?? const []),
                        turnOff: hub == null ? null : (id) => hub.stateService(to: id, on: false),
                      ),
                    // 汇报位置 (pos report spec §5.1): the phone has no 全局设置, so here.
                    if (state.posReporter case final pos?) PosSettingsRow(reporter: pos),
                    if (style != null) AskOverRow(state: state, style: style.copyWith(color: t.text)),
                    if (style != null) FromSizeRow(state: state, style: style.copyWith(color: t.text), phone: true),
                    if (style != null && webDataHere) WebDataRow(style: style.copyWith(color: t.text)),
                    // Only here can a phone's user download the offline speech model.
                    if (style != null) VoiceEngineRow(voice: state.voice, style: style.copyWith(color: t.text)),
                    // Android: the Pad shows it in 全局设置 (spec §13.2); the phone has no 全局设置, so here.
                    if (nav.update != null) AndroidUpdateSection(update: nav.update!),
                  ],
                ),
              ),
              // 干活时发的话 (round-table spec §12): the phone has no 全局设置, so here.
              Padding(
                padding: const EdgeInsets.only(top: 12, bottom: 4),
                child: Text(context.chatWords.chatBusyTitle, style: style?.copyWith(color: t.muted)),
              ),
              for (final (queue, label) in [(false, context.chatWords.chatSayNow), (true, context.chatWords.chatQueue)])
                Padding(
                  padding: const EdgeInsets.only(bottom: 12), // Q2
                  child: InkWell(
                    key: Key('chat-busy-${queue ? 'queue' : 'say'}'),
                    onTap: () => state.setChatQueueBusy(queue),
                    child: Container(
                      constraints: const BoxConstraints(minHeight: phoneTap),
                      alignment: Alignment.centerLeft,
                      child: Row(children: [
                        Expanded(
                          child: Text(label,
                              style: style?.copyWith(
                                  color: queue == state.prefs.chatQueueBusy ? t.text : t.muted,
                                  fontWeight: queue == state.prefs.chatQueueBusy ? FontWeight.w600 : null)),
                        ),
                        if (queue == state.prefs.chatQueueBusy) Icon(Icons.check, size: 18, color: t.text),
                      ]),
                    ),
                  ),
                ),
              Padding(
                padding: const EdgeInsets.only(bottom: 12),
                child: Text(context.chatWords.chatBusyNote, style: style?.copyWith(color: t.muted)),
              ),
              // What each device's Host may do without asking (exec-permission spec §4.3).
              if (hub != null) TrustSettingsRow(
                  sources: [for (final (_, s) in trustSources(state)) s],
                  onTap: () => openTrustDevicesPage(context, state),
                  style: style,
                ),
              // 安全巡检 (security patrol spec §5.2): read here, and 现在查一次 on the device that sums up; no switch.
              if (secSourceOf(state) case final sec?)
                InkWell(
                  key: const Key('sec-settings'),
                  onTap: () => openSecPage(context, sec),
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    alignment: Alignment.centerLeft,
                    child: Row(children: [
                      Expanded(child: Text(context.pagesWords.secTitle, style: style?.copyWith(color: t.text))),
                      Icon(Icons.chevron_right, size: 18, color: t.muted),
                    ]),
                  ),
                ),
              // 通知 (push spec §8): 推送通知 or 后台提醒, and 安静时段.
              if (state.push case final push?)
                InkWell(
                  key: const Key('push-settings'),
                  onTap: () => openPushSettingsPage(context, push),
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    alignment: Alignment.centerLeft,
                    child: Row(children: [
                      Expanded(child: Text(context.pagesWords.pushPage, style: style?.copyWith(color: t.text))),
                      Icon(Icons.chevron_right, size: 18, color: t.muted),
                    ]),
                  ),
                ),
              // Every device's components (components spec §8.3): the same pages, full screen.
              if (hub != null)
                InkWell(
                  key: const Key('components-settings'),
                  onTap: () => openComponentsDevicesPage(context, state),
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    alignment: Alignment.centerLeft,
                    child: Row(children: [
                      Expanded(child: Text(context.phoneWords.settingsComponents, style: style?.copyWith(color: t.text))),
                      Icon(Icons.chevron_right, size: 18, color: t.muted),
                    ]),
                  ),
                ),
              // 项目经理 (ctx-project-pm): the phone has no 项目 tab; every project's manager is set here.
              if (state.projects.isNotEmpty)
                InkWell(
                  key: const Key('project-pm-settings'),
                  onTap: () => openProjectPmPage(context, state),
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    alignment: Alignment.centerLeft,
                    child: Row(children: [
                      Expanded(child: Text(context.phoneWords.pmTitle, style: style?.copyWith(color: t.text))),
                      Icon(Icons.chevron_right, size: 18, color: t.muted),
                    ]),
                  ),
                ),
              InkWell(
                key: const Key('licenses-settings'),
                onTap: () => openLicensesPage(context),
                child: Container(
                  constraints: const BoxConstraints(minHeight: phoneTap),
                  alignment: Alignment.centerLeft,
                  child: Row(children: [
                    Expanded(child: Text(context.phoneWords.settingsLicenses, style: style?.copyWith(color: t.text))),
                    Icon(Icons.chevron_right, size: 18, color: t.muted),
                  ]),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 16),
                child: Text(context.phoneWords.settingsThemeNote,
                    style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
              ),
            ],
          );
        },
      ),
    );
  }
}
