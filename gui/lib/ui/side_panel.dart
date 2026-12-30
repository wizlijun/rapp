// Left side panel shell: tabs, tab content, and a fixed footer with the
// theme picker, start-fullscreen switch and the other global settings.
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../embed/composer_hotkey.dart';
import '../embed/voice_hotkey.dart';
import '../embed/voice_key_gate.dart';
import '../embed/phrases.dart';
import '../embed/strip_cmds.dart';
import '../files/from_list.dart' show FromSizeRow;
import '../l10n/language.dart';
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/words.dart';
import '../pages/cmds_page.dart';
import '../pages/layout_page.dart';
import '../pages/licenses_page.dart' show openLicensesPage;
import '../pages/trust_page.dart' show openTrustDevicesPage, openTrustPage, trustSources;
import '../pages/phrases_page.dart';
import '../pages/sec_page.dart' show openSecPage;
import '../pages/sec_source.dart' show secSourceOf;
import '../roundtable/rt_first.dart';
import '../store_build.dart';
import '../trust_model.dart' show LocalTrustSource;
import '../view/web_data_row.dart';
import 'ask_over_row.dart';
import 'components_page.dart' show openComponentsDevicesPage;
import 'controls.dart';
import 'voice_engine_row.dart';
import 'voice_learned_row.dart';
import 'main_state.dart';
import 'llm_settings_row.dart';
import 'prefs.dart' show FirstLayer;
import 'projects_tab.dart';
import 'resources_tab.dart';
import 'sessions_tab.dart';
import 'tab_chip.dart';
import 'tokens.dart';

/// The panel's tabs, left to right: the preferred layer comes right after the sessions.
List<PanelTab> tabOrder(FirstLayer f) => [
      PanelTab.sessions,
      if (f == FirstLayer.project) ...[PanelTab.projects, PanelTab.devices] else ...[PanelTab.devices, PanelTab.projects],
      PanelTab.resources,
    ];

String _tabLabel(PanelTab t, UiML10n w) => switch (t) {
      PanelTab.sessions => w.sidePanelTabSessions,
      PanelTab.devices => w.sidePanelTabDevices,
      PanelTab.projects => w.sidePanelTabProjects,
      PanelTab.resources => w.sidePanelTabResources,
    };

/// The panel's chips: the tabs. 「圆桌」 is the first row of 需要你's list (rt-entry).
List<PanelTab> _chips(MainState s) => tabOrder(s.prefs.first);

/// The panel's width in a [window] this wide: half of it, the same for every tab.
double panelWidth(double window) => window / 2;

/// 全局设置's rows (the dropdowns, the switch rows and the fold header): the same height as every control.
double settingsRowHeight(TargetPlatform p) => controlHeightFor(p);

/// 全局设置's text size: one step under the panel's [text] size.
double settingsTextSize(double text) => math.max(11, text - 1);

class SidePanel extends StatelessWidget {
  const SidePanel({super.key, required this.state, required this.devicesTab, this.settings});
  final MainState state;
  final Widget devicesTab;

  /// More of 全局设置 under its switches (版本升级, 数据目录); folds with them.
  final Widget? settings;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final mq = MediaQuery.sizeOf(context);
    final tabSize = _minimumTabSize(context);
    final tabWidth = tabSize.width;
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final devices = state.panel == PanelTab.devices;
        final projects = state.panel == PanelTab.projects;
        final resources = state.panel == PanelTab.resources;
        // Keep the Mac layout at the default size, but reserve enough logical
        // width for the actual font metrics/text scale on every desktop.
        final chips = _chips(state).length;
        final navigationWidth = chips * tabWidth + (chips - 1) * 6 + 48 + 22;
        final width = math.min(math.max(panelWidth(mq.width), navigationWidth), mq.width);
        return Container(
          width: width,
          decoration: BoxDecoration(
            color: t.bg,
            border: Border(right: t.side(t.text)),
            boxShadow: t.shadows(const [
              BoxShadow(color: Color(0x99000000), blurRadius: 24),
            ]),
          ),
          child: Material(
            type: MaterialType.transparency,
            child: LayoutBuilder(
              builder: (context, box) {
                final columns = _navigationColumns(box.maxWidth - 20 - 48, tabWidth);
                final rows = (chips / columns).ceil();
                final headerHeight = 10.0 + math.max(48.0, tabSize.height * rows + (rows - 1) * 6);
                // At the legal minimum window height, wrapped navigation must
                // not fight the footer's 60% cap. Keep the body usable and make
                // the whole panel scroll only when these minimums cannot fit.
                final height = math.max(box.maxHeight, headerHeight + 100 + 48);
                final footerHeight = math.min(height * .6, height - headerHeight - 100);
                final contents = Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Padding(
                      padding: const EdgeInsets.fromLTRB(10, 10, 10, 0),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          // The tabs share the row; the close button keeps its own 48 px.
                          Expanded(
                            child: LayoutBuilder(builder: (context, available) {
                              final tabs = _chips(state);
                              Widget chip(PanelTab tab) => TabChip(
                                key: Key('tab-${tab.name}'), label: _tabLabel(tab, context.uiMWords),
                                selected: _selected(tab), onTap: () => _tab(context, tab),
                            );
                            if (available.maxWidth >= tabs.length * tabWidth + (tabs.length - 1) * 6) {
                              return Row(children: [
                                for (final (i, tab) in tabs.indexed) ...[
                                  if (i > 0) const SizedBox(width: 6),
                                  Flexible(child: ConstrainedBox(
                                    constraints: BoxConstraints(maxWidth: math.max(96, tabWidth)), child: chip(tab))),
                                ],
                              ]);
                            }
                            // A narrow window cannot grow with the text. Wrap
                            // whole tabs instead of ellipsizing their only labels.
                            final columns = _navigationColumns(available.maxWidth, tabWidth);
                            final width = (available.maxWidth - (columns - 1) * 6) / columns;
                            return Wrap(spacing: 6, runSpacing: 6, children: [
                              for (final tab in tabs) SizedBox(width: width, child: chip(tab)),
                            ]);
                          }),
                        ),
                        IconButton(
                          key: const Key('panel-close'),
                          tooltip: context.uiMWords.sidePanelClosePanel,
                          constraints: const BoxConstraints(
                            minWidth: 48,
                            minHeight: 48,
                          ),
                          icon: Icon(Icons.chevron_left, size: 20, color: t.text),
                          onPressed: state.closePanel,
                        ),
                      ],
                    ),
                  ),
                  Expanded(
                    child: devices
                        ? devicesTab
                        : projects
                        ? ProjectsTab(state: state)
                        : resources
                        ? ResourcesTab(state: state)
                        : SessionsTab(state: state),
                  ),
                  ConstrainedBox(
                    constraints: BoxConstraints(maxHeight: footerHeight),
                    child: SingleChildScrollView(child: _Footer(state: state, settings: settings)),
                  ),
                ],
                );
                // Keep the same ancestry across height changes so resizing does
                // not recreate editors in the device/project tabs.
                return SingleChildScrollView(primary: false, child: SizedBox(height: height, child: contents));
              },
            ),
          ),
        );
      },
    );
  }

  int _navigationColumns(double available, double tabWidth) {
    final fitting = ((available + 6) / (tabWidth + 6)).floor();
    final chips = _chips(state).length;
    return fitting >= chips ? chips : fitting >= 2 ? 2 : 1;
  }

  Size _minimumTabSize(BuildContext context) {
    var width = 48.0;
    var height = 48.0;
    final frame = RappTokens.of(context).stroke;
    // Paper sets every word in bold (MediaQuery.boldText): measure that too.
    final weights = [FontWeight.w400, FontWeight.w600, if (MediaQuery.boldTextOf(context)) FontWeight.bold];
    for (final tab in PanelTab.values) {
      // Selected and unselected glyphs can have different widths with real fonts.
      for (final weight in weights) {
        final painter = TextPainter(
          text: TextSpan(text: _tabLabel(tab, context.uiMWords), style: Theme.of(context).textTheme.bodyMedium?.copyWith(fontWeight: weight)),
          textDirection: Directionality.of(context), textScaler: MediaQuery.textScalerOf(context),
          locale: Localizations.maybeLocaleOf(context), maxLines: 1,
        )..layout();
        // TabChip has 12px padding and a 1px border (2 in Paper) on each side.
        width = math.max(width, (painter.width + 24 + 2 * frame).ceilToDouble());
        height = math.max(height, (painter.height + 2 * frame).ceilToDouble());
        painter.dispose();
      }
    }
    return Size(width, height);
  }

  bool _selected(PanelTab tab) => tab == PanelTab.sessions
      ? state.panel == null || state.panel == PanelTab.sessions
      : state.panel == tab;

  void _tab(BuildContext context, PanelTab tab) {
    if (state.panel != tab) state.togglePanel(tab);
  }
}

class _Footer extends StatelessWidget {
  const _Footer({required this.state, this.settings});
  final MainState state;
  final Widget? settings;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    // 全局设置 is secondary: a step smaller than the panel's text, on 34px rows. A dropdown's style replaces the
    // theme's text style instead of merging into it, so the size and font are given in full.
    final small = Theme.of(context).textTheme.bodyMedium!.copyWith(
          color: t.text, fontSize: settingsTextSize(t.textSize), height: 1.3);
    final w = context.uiMWords;
    final folded = state.prefs.settingsFolded;
    final rowHeight = settingsRowHeight(Theme.of(context).platform);
    Widget box<T>(Key key, T value, List<(T, String)> items, void Function(T) onChanged) => RappDropdown<T>(
          key: key,
          expand: true,
          current: value,
          textStyle: small,
          label: Text(items.firstWhere((e) => e.$1 == value).$2),
          items: [for (final (v, label) in items) RappMenuItem<T>(value: v, label: label)],
          onSelected: onChanged,
        );
    Widget toggle(Key key, String label, bool value, void Function(bool) onChanged, {String? note}) =>
        RappSwitchRow(key: key, label: label, note: note, value: value, onChanged: onChanged, style: small);
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        border: Border(top: t.side(t.line)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          // 全局设置 folds away; the legend and the totals below always show.
          InkWell(
            key: const Key('settings-fold'),
            borderRadius: BorderRadius.circular(t.r),
            onTap: () => state.setSettingsFolded(!folded),
            child: SizedBox(
              height: rowHeight,
              child: Row(children: [
                Icon(folded ? Icons.chevron_right : Icons.expand_more, color: t.muted, size: 18),
                const SizedBox(width: 4),
                Text(context.commonWords.globalSettings, style: small.copyWith(color: t.muted)),
              ]),
            ),
          ),
          if (!folded) Column(key: const Key('global-settings'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            const SizedBox(height: 4),
            box(const Key('theme-dropdown'), state.prefs.theme, [for (final th in themeOrder) (th, themeLabel(th))],
                state.setTheme),
            const SizedBox(height: 6),
            // 语言 (i18n spec §3): 跟随系统 or one kept from now on.
            RappDropdown<String>(
              key: const Key('language-dropdown'),
              expand: true,
              current: languageChoiceOf(state.prefs.language),
              textStyle: small,
              label: Text(context.commonWords.languageNow(languageChoices(context.commonWords)
                  .firstWhere((e) => e.$1 == languageChoiceOf(state.prefs.language))
                  .$2)),
              items: [
                for (final (id, label) in languageChoices(context.commonWords)) RappMenuItem<String>(value: id, label: label),
              ],
              onSelected: (id) => state.setLanguage(languageOfChoice(id)),
            ),
            const SizedBox(height: 6),
            box(const Key('first-dropdown'), state.prefs.first,
                [(FirstLayer.device, w.sidePanelDevicesFirst), (FirstLayer.project, w.sidePanelProjectsFirst)], state.setFirst),
            const SizedBox(height: 6),
            // 干活时发的话 (round-table spec §12): what 「说」 does on a chat while the Host works.
            RappDropdown<bool>(
              key: const Key('chat-busy-dropdown'),
              expand: true,
              current: state.prefs.chatQueueBusy,
              textStyle: small,
              label: Text(context.chatWords
                  .chatBusyIs(state.prefs.chatQueueBusy ? context.chatWords.chatQueue : context.chatWords.chatSayNow)),
              items: [
                RappMenuItem<bool>(value: false, label: context.chatWords.chatSayNow),
                RappMenuItem<bool>(value: true, label: context.chatWords.chatQueue),
              ],
              onSelected: state.setChatQueueBusy,
            ),
            const SizedBox(height: 6),
            // 上位在 (round-table spec §5.1): which hand of the owner the seat of honour is on at the round table.
            RappDropdown<bool>(
              key: const Key('rt-honor-dropdown'),
              expand: true,
              current: state.prefs.rtHonorRight,
              textStyle: small,
              label: Text(context.chatWords
                  .rtHonorSide(state.prefs.rtHonorRight ? context.chatWords.rtRightHand : context.chatWords.rtLeftHand)),
              items: [
                RappMenuItem<bool>(value: false, label: context.chatWords.rtLeftHand),
                RappMenuItem<bool>(value: true, label: context.chatWords.rtRightHand),
              ],
              onSelected: state.setRtHonorRight,
            ),
            const SizedBox(height: 6),
            // 第一圈坐几位 (rt-ring): the round table's first ring, 3–8; the rest behind it by when they started.
            RtFirstDropdown(source: rtChatSourceOf(state), tell: state.say, textStyle: small),
            const SizedBox(height: 4),
            toggle(const Key('start-fullscreen'), w.sidePanelStartFullscreen, state.prefs.startFullscreen, state.setStartFullscreen),
            toggle(const Key('auto-save-traffic'), w.sidePanelAutoSaveTraffic, state.prefs.autoSaveTraffic,
                state.setAutoSaveTraffic),
            toggle(const Key('input-history'), w.sidePanelInputHistory, state.prefs.inputHistory, state.setInputHistory,
                note: w.sidePanelInputHistoryNote),
            toggle(const Key('needs-log'), w.sidePanelNeedsLog, state.prefs.needsLog, state.setNeedsLog,
                note: w.sidePanelNeedsLogNote),
            // Of this computer's service, not of this app.
            if (state.termHistory case final on?)
              toggle(const Key('term-history'), w.sidePanelTermHistory, on, state.setTermHistory,
                  note: w.sidePanelTermHistoryNote),
            AskOverRow(state: state, style: small),
            FromSizeRow(state: state, style: small),
            // The built-in browser's, on a tablet.
            if (webDataHere) WebDataRow(style: small),
            // Only where there is a local input method to switch (not Windows/Android).
            if (state.imeIntent != null)
              toggle(const Key('ime-intent-switch'), w.sidePanelImeIntent, state.prefs.imeIntent,
                  state.setImeIntent),
            if (!storeBuild &&
                (defaultTargetPlatform == TargetPlatform.iOS || defaultTargetPlatform == TargetPlatform.android))
              toggle(const Key('rime-switch'), w.sidePanelRime, state.prefs.rimeEnabled, state.setRimeEnabled,
                  note: w.sidePanelRimeNote),
            if (defaultTargetPlatform == TargetPlatform.macOS ||
                defaultTargetPlatform == TargetPlatform.linux ||
                defaultTargetPlatform == TargetPlatform.windows)
              _ComposerHotkeyRow(state: state, style: small, minHeight: rowHeight),
            InkWell(
              key: const Key('phrases-settings'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: () => openPhrasesPage(context, state),
              child: SizedBox(
                height: rowHeight,
                child: Row(children: [
                  Expanded(child: Text(w.sidePanelPhrases, style: small)),
                  Text(state.prefs.phraseStrip ? w.sidePanelPhraseCount(state.quick.phrases.whereType<Phrase>().length) : w.sidePanelOff,
                      style: small.copyWith(color: t.muted)),
                  Icon(Icons.chevron_right, color: t.muted, size: 18),
                ]),
              ),
            ),
            InkWell(
              key: const Key('cmds-settings'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: () => openCmdsPage(context, state),
              child: SizedBox(
                height: rowHeight,
                child: Row(children: [
                  Expanded(child: Text(w.sidePanelCommands, style: small)),
                  Text(w.sidePanelCmdCount(state.quick.phrases.whereType<StripCmd>().length), style: small.copyWith(color: t.muted)),
                  Icon(Icons.chevron_right, color: t.muted, size: 18),
                ]),
              ),
            ),
            InkWell(
              key: const Key('layout-settings'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: () => openLayoutPage(context, state),
              child: SizedBox(
                height: rowHeight,
                child: Row(children: [
                  Expanded(child: Text(w.sidePanelKeyboardLayout, style: small)),
                  Icon(Icons.chevron_right, color: t.muted, size: 18),
                ]),
              ),
            ),
            // Every device's components (components spec §8.3), each with its own page.
            InkWell(
              key: const Key('components-settings'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: () => openComponentsDevicesPage(context, state),
              child: SizedBox(
                height: rowHeight,
                child: Row(children: [
                  Expanded(child: Text(w.sidePanelComponents, style: small)),
                  Icon(Icons.chevron_right, color: t.muted, size: 18),
                ]),
              ),
            ),
            if (state.dictation != null)
              toggle(const Key('dictation-direct'), w.sidePanelDictationDirect, state.prefs.dictationDirect,
                  state.setDictationDirect,
                  note: w.sidePanelDictationDirectNote),
            if (state.voiceSwitchable)
              toggle(const Key('builtin-voice'), w.sidePanelBuiltinVoice, state.builtinVoice, state.setBuiltinVoice,
                  note: state.voiceIme ? w.sidePanelBuiltinVoiceNoteIme : w.sidePanelBuiltinVoiceNote),
            if (state.builtinVoice) ...[
              VoiceEngineRow(voice: state.voice, style: small),
              if (defaultTargetPlatform == TargetPlatform.macOS ||
                  defaultTargetPlatform == TargetPlatform.linux ||
                  defaultTargetPlatform == TargetPlatform.windows)
                _VoiceHotkeyRow(state: state, style: small, minHeight: rowHeight),
              toggle(const Key('voice-ai-tidy'), w.sidePanelVoiceAiTidy, state.prefs.voiceAiTidy, state.setVoiceAiTidy,
                  note: w.sidePanelVoiceAiTidyNote),
              Padding(
                padding: const EdgeInsets.only(bottom: 4),
                child: Row(crossAxisAlignment: CrossAxisAlignment.center, children: [
                  Expanded(
                    child: Text(w.sidePanelVoiceTidyModeNote,
                        key: const Key('voice-tidy-mode-note'), style: small.copyWith(color: t.muted)),
                  ),
                  const SizedBox(width: 8),
                  RappButton.quiet(
                    key: const Key('voice-tidy-mode-reset'),
                    label: w.sidePanelResetDefault,
                    onPressed: state.prefs.voiceTidyMode.isEmpty ? null : state.resetVoiceTidyModes,
                  ),
                ]),
              ),
              toggle(const Key('voice-ai-think'), w.sidePanelVoiceAiThink, state.prefs.voiceAiThink, state.setVoiceAiThink,
                  note: w.sidePanelVoiceAiThinkNote),
              VoiceLearnedRow(state: state, style: small),
            ],
            LlmSettingsRow(state: state, style: small),
            if (settings != null) ...[const SizedBox(height: 8), settings!],
            // This machine alone opens its page; with other devices the hub knows, pick one first, as on the phone.
            if (trustSources(state) case final trusts when trusts.isNotEmpty)
              InkWell(
                key: const Key('trust-settings'),
                borderRadius: BorderRadius.circular(t.r),
                onTap: () => trusts.length == 1 && trusts.first.$2 is LocalTrustSource
                    ? openTrustPage(context, trusts.first.$2, deviceNameOf: state.knownName)
                    : openTrustDevicesPage(context, state),
                child: SizedBox(
                  height: rowHeight,
                  child: Row(children: [
                    Expanded(child: Text(w.sidePanelTrust, style: small)),
                    Icon(Icons.chevron_right, color: t.muted, size: 18),
                  ]),
                ),
              ),
            // 安全巡检 (security patrol spec §5.2): this computer's service, else the devices the hub knows.
            if (secSourceOf(state) case final sec?)
              InkWell(
                key: const Key('sec-settings'),
                borderRadius: BorderRadius.circular(t.r),
                onTap: () => openSecPage(context, sec),
                child: SizedBox(
                  height: rowHeight,
                  child: Row(children: [
                    Expanded(child: Text(context.pagesWords.secTitle, style: small)),
                    Icon(Icons.chevron_right, color: t.muted, size: 18),
                  ]),
                ),
              ),
            InkWell(
              key: const Key('licenses-settings'),
              borderRadius: BorderRadius.circular(t.r),
              onTap: () => openLicensesPage(context),
              child: SizedBox(
                height: rowHeight,
                child: Row(children: [
                  Expanded(child: Text(w.sidePanelLicenses, style: small)),
                  Icon(Icons.chevron_right, color: t.muted, size: 18),
                ]),
              ),
            ),
          ]),
        ],
      ),
    );
  }
}

/// 语音快捷键 (macOS): shows the hotkey, and records a new one from the next keys pressed.
class _VoiceHotkeyRow extends StatefulWidget {
  const _VoiceHotkeyRow({required this.state, required this.style, required this.minHeight});
  final MainState state;
  final TextStyle style;
  final double minHeight;

  @override
  State<_VoiceHotkeyRow> createState() => _VoiceHotkeyRowState();
}

class _VoiceHotkeyRowState extends State<_VoiceHotkeyRow> {
  /// Set only while recording. A new one for every recording: it keeps held-key state.
  VoiceHotkeyRecorder? _recorder;
  bool _rejected = false;
  final _focus = FocusNode(debugLabel: 'voice-hotkey');

  @override
  void dispose() {
    widget.state.voiceHotkeyRecording = false;
    _focus.dispose();
    super.dispose();
  }

  void _start() {
    // The keys must reach this row, not A: the picture lets go and stays away until recording ends.
    widget.state.voiceHotkeyRecording = true;
    widget.state.blurPicture();
    setState(() {
      _recorder = VoiceHotkeyRecorder(
        linux: defaultTargetPlatform == TargetPlatform.linux || defaultTargetPlatform == TargetPlatform.windows,
      );
      _rejected = false;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _recorder != null) _focus.requestFocus();
    });
  }

  void _stop() => setState(() {
        widget.state.voiceHotkeyRecording = false;
        _recorder = null;
        _rejected = false;
      });

  void _set(VoiceHotkey h) {
    // The writing panel's shortcut cannot also start voice input.
    final c = widget.state.prefs.composerHotkey;
    if (!h.isOff && !h.isModifier && h.keyCode == c.keyCode && h.modifiers == c.modifiers) {
      setState(() => _rejected = true);
      return;
    }
    widget.state.setVoiceHotkey(h);
    if (_recorder != null) _stop();
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    final rec = _recorder;
    if (rec == null) return KeyEventResult.ignored;
    final code = macKeyCode(e.physicalKey);
    if (code == null || e is KeyRepeatEvent) return KeyEventResult.handled;
    final outcome = e is KeyDownEvent ? rec.down(code, macFlags(HardwareKeyboard.instance)) : rec.up(code);
    switch (outcome) {
      case RecordSet(:final hotkey):
        _set(hotkey);
      case RecordRejected():
        setState(() => _rejected = true);
      case RecordAborted():
        _stop();
      case RecordPending():
        break;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = widget.style;
    final recording = _recorder != null;
    final w = context.uiMWords;
    Widget button(String key, String label, VoidCallback onPressed) =>
        RappButton.secondary(key: Key(key), label: label, onPressed: onPressed);
    final row = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ConstrainedBox(
            constraints: BoxConstraints(minHeight: widget.minHeight),
            child: Row(children: [
              Text(w.sidePanelVoiceHotkey, style: style),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  recording
                      ? w.sidePanelPressHotkey
                      : voiceHotkeyLabel(
                          widget.state.prefs.voiceHotkey,
                          linux: defaultTargetPlatform == TargetPlatform.linux,
                          windows: defaultTargetPlatform == TargetPlatform.windows,
                        ),
                  textAlign: TextAlign.end,
                  style: style.copyWith(color: t.muted),
                ),
              ),
            ]),
          ),
          Wrap(spacing: 6, runSpacing: 6, children: [
            button('voice-hotkey-change', w.sidePanelChange, _start),
            button('voice-hotkey-off', w.sidePanelTurnOff, () => _set(VoiceHotkey.off)),
            button('voice-hotkey-default', w.sidePanelResetDefault, () => _set(VoiceHotkey.standard)),
          ]),
          if (defaultTargetPlatform == TargetPlatform.linux)
            Text(w.sidePanelLinuxVoiceNote, style: style.copyWith(color: t.muted)),
          if (recording && _rejected) Text(w.sidePanelKeyNotAllowed, style: style.copyWith(color: t.muted)),
        ],
      ),
    );
    return Focus(
      key: const Key('voice-hotkey'),
      focusNode: _focus,
      autofocus: recording,
      canRequestFocus: recording,
      skipTraversal: true,
      onKeyEvent: _onKey,
      onFocusChange: (has) {
        if (!has && _recorder != null && mounted) _stop();
      },
      child: row,
    );
  }
}

/// 写作面板快捷键: shows the shortcut that opens the writing panel, and records a new one from the next keys pressed.
class _ComposerHotkeyRow extends StatefulWidget {
  const _ComposerHotkeyRow({required this.state, required this.style, required this.minHeight});
  final MainState state;
  final TextStyle style;
  final double minHeight;

  @override
  State<_ComposerHotkeyRow> createState() => _ComposerHotkeyRowState();
}

class _ComposerHotkeyRowState extends State<_ComposerHotkeyRow> {
  bool _recording = false;

  /// Why the last key was turned down, while recording.
  String? _why;
  final _focus = FocusNode(debugLabel: 'composer-hotkey');

  bool get _mac => defaultTargetPlatform == TargetPlatform.macOS;

  @override
  void dispose() {
    if (_recording) widget.state.voiceHotkeyRecording = false;
    _focus.dispose();
    super.dispose();
  }

  void _start() {
    // The keys must reach this row, not A or the window's shortcuts (the old one would toggle the panel).
    widget.state.voiceHotkeyRecording = true;
    widget.state.blurPicture();
    setState(() {
      _recording = true;
      _why = null;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _recording) _focus.requestFocus();
    });
  }

  void _stop() => setState(() {
        widget.state.voiceHotkeyRecording = false;
        _recording = false;
        _why = null;
      });

  void _set(ComposerHotkey h) {
    widget.state.setComposerHotkey(h);
    if (_recording) _stop();
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (!_recording) return KeyEventResult.ignored;
    if (e is! KeyDownEvent) return KeyEventResult.handled;
    final code = macKeyCode(e.physicalKey);
    if (code == null) return KeyEventResult.handled;
    switch (recordComposerKey(code, macFlags(HardwareKeyboard.instance), mac: _mac)) {
      case ComposerRecordSet(:final hotkey):
        final v = widget.state.prefs.voiceHotkey;
        if (!v.isOff && !v.isModifier && v.keyCode == hotkey.keyCode && v.modifiers == hotkey.modifiers) {
          setState(() => _why = context.uiMWords.sidePanelSameAsVoiceHotkey);
        } else {
          _set(hotkey);
        }
      case ComposerRecordRejected():
        setState(() => _why = context.uiMWords.sidePanelKeyNotAllowed);
      case ComposerRecordAborted():
        _stop();
      case ComposerRecordPending():
        break;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = widget.style;
    final w = context.uiMWords;
    final h = widget.state.prefs.composerHotkey;
    final name = comboName(h.keyCode, h.modifiers,
        linux: defaultTargetPlatform == TargetPlatform.linux, windows: defaultTargetPlatform == TargetPlatform.windows);
    Widget button(String key, String label, VoidCallback? onPressed) =>
        RappButton.secondary(key: Key(key), label: label, onPressed: onPressed);
    final row = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ConstrainedBox(
            constraints: BoxConstraints(minHeight: widget.minHeight),
            child: Row(children: [
              Text(w.sidePanelComposerHotkey, style: style),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  _recording ? w.sidePanelPressHotkey : name,
                  key: const Key('composer-hotkey-value'),
                  textAlign: TextAlign.end,
                  style: style.copyWith(color: t.muted),
                ),
              ),
            ]),
          ),
          Wrap(spacing: 6, runSpacing: 6, children: [
            button('composer-hotkey-change', w.sidePanelChange, _start),
            button('composer-hotkey-default', w.sidePanelResetDefault,
                h == ComposerHotkey.standard ? null : () => _set(ComposerHotkey.standard)),
          ]),
          Text(w.sidePanelComposerHotkeyNote, style: style.copyWith(color: t.muted)),
          if (_recording && _why != null) Text(_why!, key: const Key('composer-hotkey-why'), style: style.copyWith(color: t.muted)),
        ],
      ),
    );
    return Focus(
      key: const Key('composer-hotkey'),
      focusNode: _focus,
      autofocus: _recording,
      canRequestFocus: _recording,
      skipTraversal: true,
      onKeyEvent: _onKey,
      onFocusChange: (has) {
        if (!has && _recording && mounted) _stop();
      },
      child: row,
    );
  }
}
