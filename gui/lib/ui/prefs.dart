import 'dart:convert';
import 'dart:io';

import '../canvas/canvas_look.dart';
import '../embed/app_profile.dart' show InputPoint;
import '../embed/composer_hotkey.dart';
import '../embed/phrases.dart';
import '../embed/strip_cmds.dart';
import '../embed/tidy_mode.dart';
import '../embed/voice_key_gate.dart';
import '../l10n/language.dart';
import 'tokens.dart';

/// Which layer the window opens on (`first` in gui.json): the devices or the projects.
enum FirstLayer { device, project }

/// 开第一个终端 under the first device a phone adds (first-run spec 5.2): never shown, waiting for the first
/// terminal after the first device was added, done.
enum FirstTerm { none, pending, done }

/// Which screen edge the stage's button stack (iOS) stands on.
enum StageSide { left, right }

/// Size factor of each writing-panel zoom step (⌘= / ⌘- / ⌘0): the default, then four larger.
const composerZoomScales = [1.0, 1.15, 1.3, 1.5, 1.75];

/// The top zoom step; 0 is the default and the smallest.
final composerZoomMax = composerZoomScales.length - 1;

/// What [UiPrefs.askOverMb] can be.
const askOverSizes = [1, 5, 20, 100];

/// GUI preferences, stored in `<dir>/gui.json` (`devices/<id>/` in the data root).
class UiPrefs {
  UiPrefs({
    this.theme = defaultTheme,
    this.language,
    this.canvasLook = CanvasLook.rapp,
    this.startFullscreen = false,
    this.autoSaveTraffic = true,
    this.inputHistory = true,
    this.needsLog = true,
    this.askOverMb = 5,
    this.keyBarMore = false,
    this.quickHiddenTerm = false,
    this.quickHiddenApp = true,
    this.quickAutoHide,
    this.termComposerAt,
    this.phraseStrip = true,
    List<StripItem>? phrases,
    this.phraseCmdsSeeded = true,
    this.termFit = true,
    this.voiceAiTidy = true,
    this.voiceAiThink = false,
    this.dictationDirect = true,
    this.builtinVoice,
    this.keepAwake = true,
    this.rimeEnabled = true,
    this.imeIntent = true,
    this.chineseIme,
    this.rimeDictionary = 'bundled',
    this.first = FirstLayer.device,
    this.composerZoom = 0,
    this.stageButtonsSide = StageSide.right,
    this.settingsFolded = false,
    this.voiceHotkey = VoiceHotkey.standard,
    this.composerHotkey = ComposerHotkey.standard,
    this.voiceLanguageHintShown = false,
    Map<String, String>? termOpen,
    Map<String, TidyMode>? voiceTidyMode,
    Map<String, String>? termApp,
    Set<String>? foldedDevices,
    List<String>? deviceOrder,
    Map<String, String>? owedCalls,
    Set<String>? hostDevices,
    Set<String>? modelTierTold,
    this.firstTerm = FirstTerm.none,
    this.firstRunDone = false,
    this.firstRunPeerSeen = false,
    this.adoptTold = false,
    this.chatQueueBusy = false,
    this.rtHonorRight = false,
  })  : phrases = phrases ?? defaultStripItems,
        modelTierTold = modelTierTold ?? {},
        foldedDevices = foldedDevices ?? {},
        deviceOrder = deviceOrder ?? [],
        owedCalls = owedCalls ?? {},
        hostDevices = hostDevices ?? {},
        termOpen = termOpen ?? {},
        voiceTidyMode = voiceTidyMode ?? {},
        termApp = termApp ?? {};

  RappTheme theme;

  /// 语言 (`language`, i18n spec §3): the one picked in 设置; null (missing, unknown, or 跟随系统 picked) follows the
  /// system's language.
  AppLanguage? language;

  /// 画布的外观 (`canvas_look`, canvas spec U22): every canvas in the app's theme, or in the system's light or dark
  /// look. Missing or bad means [CanvasLook.rapp].
  CanvasLook canvasLook;
  bool startFullscreen;

  /// 网络差时自动省流量 (`auto_save_traffic`): A may lower the stream below the choice while the
  /// network is poor. Missing means on.
  bool autoSaveTraffic;

  /// 记下写作面板发出去的话 (`input_history`): the input record is kept. Missing or bad means on.
  bool inputHistory;

  /// 记下提醒和我的处理 (`needs_log`, needs-ignore spec §6): the 提醒日志 is kept. Missing or bad means on.
  bool needsLog;

  /// 超过多大先问 (`ask_over_mb`): a tapped file of which more than this must come is asked about first. One of
  /// [askOverSizes]; missing or anything else means 5.
  int askOverMb;

  /// 按键区 (iOS): the second row is open (`key_bar_more`). Missing or bad means closed.
  bool keyBarMore;

  /// 快捷区 folded to its handle for text terminals and terminal apps (`quick_hidden_term`). An old
  /// `key_bar_slim: true` reads as true; missing means shown.
  bool quickHiddenTerm;

  /// 快捷区 folded for every other app (`quick_hidden_app`). Missing means hidden.
  bool quickHiddenApp;

  /// 打字后自动收起 (`quick_auto_hide`): null (missing) means on for macOS/Linux, off for iOS.
  bool? quickAutoHide;

  /// Where the writing panel stands for every text terminal (`term_composer_at`); null is the default place.
  InputPoint? termComposerAt;

  /// 显示常用语条 (`phrase_strip`, iOS): the 常用语 strip over the key bar. Missing or bad means on.
  bool phraseStrip;

  /// 常用语 (`phrases`, iOS): in strip order. Missing or not a list means [defaultPhrases]; bad entries are
  /// dropped on load.
  List<StripItem> phrases;

  /// The built-in commands were put in front of the saved list once (`phrase_cmds_seeded`).
  bool phraseCmdsSeeded;

  /// 跟着我的窗口 (`term_fit`): the host's terminal window follows this console's size. Missing or bad means on.
  bool termFit;

  /// 长语音先让 AI 整理 (`voice_ai_tidy`): a voice text over 10 characters goes through the LLM 接入点 first.
  /// Missing or bad means on.
  bool voiceAiTidy;

  /// AI 整理时先思考 (`voice_ai_think`): the tidy asks the model to think first; new names come out righter, the
  /// first word about 1.5 s later (measured 2026-11-21). Missing or bad means off (user 2026-11-21).
  bool voiceAiThink;

  /// 豆包说完直接发到远端 (`dictation_direct`, macOS): what 豆包输入法 leaves on the clipboard goes to the session with
  /// the keys. Missing or bad means on.
  bool dictationDirect;

  /// 内置语音输入 (`builtin_voice`, macOS and Windows). Null (missing or bad): on unless a voice input method is installed.
  bool? builtinVoice;

  /// 屏幕常亮 (`keep_awake`, iOS): no auto-lock while a live session is on the stage. Missing or bad means on.
  bool keepAwake;

  /// 实体键盘用内置输入法 (`rime_enabled`, iOS): the master switch; each session's app profile can still turn it
  /// off for that app (`rime`). Missing or bad means on.
  bool rimeEnabled;

  /// 打开写作版时切到中文，回到画面时切回英文 (`ime_intent`): the writing panel switches this device's input method.
  /// Missing or bad means on.
  bool imeIntent;

  /// The Chinese input method last left when the caret came out of the writing panel (`chinese_ime`): the next
  /// switch asks for it. Null (missing or bad) lets the device pick.
  String? chineseIme;

  /// 词库 (`rime_dictionary`, iOS): `'bundled'` (自带雾凇) or `'user'` (我的目录). Anything else means `'bundled'`.
  String rimeDictionary;

  /// 输入板缩放档 (`composer_zoom`): 0 is the default size, up to [composerZoomMax]. Missing or bad means 0.
  int composerZoom;

  /// 按钮排的边 (`stage_buttons_side`, iOS): the edge the stage's button stack stands on. Missing or bad means right.
  StageSide stageButtonsSide;

  /// 全局设置折起 (`settings_folded`): the side panel's settings are folded away. Missing or bad means open.
  bool settingsFolded;

  /// 语音输入快捷键 (`voice_hotkey`, macOS): hold to talk. Missing or bad means long-press Right Option.
  VoiceHotkey voiceHotkey;

  /// 写作面板快捷键 (`composer_hotkey`): opens the writing panel and moves the caret between it and the picture.
  /// Missing, bad or not allowed on this platform means Ctrl+Enter.
  ComposerHotkey composerHotkey;

  /// 语音语言提示已显示 (`voice_language_hint_shown`). Missing or bad means false.
  bool voiceLanguageHintShown;

  /// 排列 (`first`): the layer shown first. Missing or unknown means devices.
  FirstLayer first;

  /// 终端打开方式 (`term_open`): device id to `text` or `pixels`. Unknown values are dropped on load.
  final Map<String, String> termOpen;

  /// 整理用途 the user chose per app (see [tidyModeKey]); an app not here follows [defaultTidyMode].
  final Map<String, TidyMode> voiceTidyMode;

  String termOpenFor(String device) => termOpen[device] ?? 'text';

  /// 终端 app (`term_app`): device id to the terminal app picked here for new text terminals, for a device that keeps
  /// no order of its own (yet). Non-string values are dropped on load.
  final Map<String, String> termApp;

  /// 全景 (`folded_devices`): the remote devices folded to a strip, kept until the user opens them again. 本机 is not
  /// here: it folds by itself while nobody is connected in. Non-string entries are dropped on load.
  final Set<String> foldedDevices;

  /// 全景 (`device_order`): the devices in the order the user dragged them to, `local` for 本机; empty until the first
  /// drag. A setting of this screen only: it is never sent to the center service. Non-string entries are dropped on
  /// load.
  final List<String> deviceOrder;

  /// 「所有 Host 都这么叫我」 (`owed_calls`, Host settings spec §7): device id to the call its Host was not told yet,
  /// sent when that device is back. Non-string values are dropped on load.
  final Map<String, String> owedCalls;

  /// The devices whose Host component was on when last seen (`host_devices`): those told 它叫你 also while offline.
  final Set<String> hostDevices;

  /// 项目最低档提醒 already given (`model_tier_told`, model tier spec §6): `<device>\n<terminal>\n<model·depth>`, the
  /// latest [modelTierToldMax], oldest first. Non-string entries are dropped on load.
  final Set<String> modelTierTold;

  /// 开第一个终端 (`first_term`): [FirstTerm.none] is not written.
  FirstTerm firstTerm;

  /// 上手做完了 (`first_run_done`, first-run spec 5.4): the computer's first-run card was finished or put away, or this
  /// computer was already in use when it came. Missing or bad means false.
  bool firstRunDone;

  /// 接入过 (`first_run_peer_seen`): another device was seen connected in while the first-run card was up; its step 2
  /// stays ✓ from then on. Missing or bad means false.
  bool firstRunPeerSeen;

  /// 交给 Host 说过 (`adopt_told`, adopt-term spec §2.4): the first time a terminal was handed to a Host from here, the
  /// person was told that closing its window brings it back. Missing or bad means false.
  bool adoptTold;

  /// 干活时发的话 (`chat_queue_busy`, round-table spec §12): what 「说」 on a chat does while the Host works; true: behind
  /// its turn (排到后面), false: as soon as it can (说). A long press on 「说」 still offers both. Missing or bad means false.
  bool chatQueueBusy;

  /// 上位在 (`rt_honor_right`, round-table spec §5.1): false, the seat of honour is on the owner's left (most dynasties'
  /// way, the default); true, on the right: the round table's ring is mirrored, the nearest seat on the owner's right
  /// hand (the screen's right). The phone's list keeps its order. Missing or bad means false.
  bool rtHonorRight;

  /// How many [modelTierTold] keeps.
  static const modelTierToldMax = 300;

  /// Notes [key] in [modelTierTold], the oldest going past [modelTierToldMax]; whether it was new.
  bool tellModelTier(String key) {
    if (modelTierTold.contains(key)) return false;
    modelTierTold.add(key);
    while (modelTierTold.length > modelTierToldMax) {
      modelTierTold.remove(modelTierTold.first);
    }
    return true;
  }

  /// The terminal apps of [device], the one to use first: as the device has them once a person put them in order there
  /// ([ordered] true); until then the one picked here leads, when [launchers] still has it.
  List<String> termAppOrder(String device, List<String> launchers, {bool? ordered}) {
    final a = termApp[device];
    if (ordered == true || a == null || !launchers.contains(a)) return launchers;
    return [a, for (final l in launchers) if (l != a) l];
  }

  /// The app a new text terminal on [device] opens in; [launchers] is not empty.
  String termAppFor(String device, List<String> launchers, {bool? ordered}) =>
      termAppOrder(device, launchers, ordered: ordered).first;

  /// Never throws: a missing or corrupt file gives the defaults.
  /// A saved list from before the commands: the built-in ones go in front once (those it does not hold yet).
  static List<StripItem> _seeded(List<StripItem> l, bool done) {
    if (done) return l;
    final have = {for (final c in l.whereType<StripCmd>()) c.id};
    return [for (final id in builtinCmdOrder) if (!have.contains(id)) StripCmd(id), ...l];
  }

  static UiPrefs load(String dir) {
    try {
      final j = jsonDecode(File('$dir/gui.json').readAsStringSync());
      if (j is! Map) return UiPrefs();
      final name = j['theme'];
      final fs = j['start_fullscreen'];
      final save = j['auto_save_traffic'];
      final ih = j['input_history'];
      final tf = j['term_fit'];
      final vt = j['voice_ai_tidy'];
      final vk = j['voice_ai_think'];
      final ka = j['keep_awake'];
      final re = j['rime_enabled'];
      final ii = j['ime_intent'];
      final ci = j['chinese_ime'];
      final rd = j['rime_dictionary'];
      final fl = j['first'];
      final cz = j['composer_zoom'];
      final sb = j['stage_buttons_side'];
      final sf = j['settings_folded'];
      final vh = j['voice_hotkey'];
      final vl = j['voice_language_hint_shown'];
      final to = j['term_open'];
      final ta = j['term_app'];
      final tm = j['voice_tidy_mode'];
      final qt = j['quick_hidden_term'];
      final qa = j['quick_hidden_app'];
      final qh = j['quick_auto_hide'];
      final nl = j['needs_log'];
      final fd = j['folded_devices'];
      final oc = j['owed_calls'];
      final hd = j['host_devices'];
      final mt = j['model_tier_told'];
      final ao = j['ask_over_mb'];
      return UiPrefs(
        theme: RappTheme.values.firstWhere(
          (t) => t.name == name,
          orElse: () => defaultTheme,
        ),
        language: AppLanguage.fromJson(j['language']),
        canvasLook: CanvasLook.fromJson(j['canvas_look']),
        startFullscreen: fs is bool ? fs : false,
        autoSaveTraffic: save is bool ? save : true,
        inputHistory: ih is bool ? ih : true,
        needsLog: nl is bool ? nl : true,
        askOverMb: ao is int && askOverSizes.contains(ao) ? ao : 5,
        keyBarMore: j['key_bar_more'] == true,
        quickHiddenTerm: qt is bool ? qt : j['key_bar_slim'] == true,
        quickHiddenApp: qa is bool ? qa : true,
        quickAutoHide: qh is bool ? qh : null,
        termComposerAt: InputPoint.fromJson(j['term_composer_at']),
        phraseStrip: j['phrase_strip'] != false,
        phrases: j['phrases'] is List
            ? _seeded([for (final e in j['phrases'] as List) ?stripItemFromJson(e)], j['phrase_cmds_seeded'] == true)
            : null,
        termFit: tf is bool ? tf : true,
        voiceAiTidy: vt is bool ? vt : true,
        voiceAiThink: vk is bool ? vk : false,
        dictationDirect: j['dictation_direct'] != false,
        builtinVoice: j['builtin_voice'] is bool ? j['builtin_voice'] as bool : null,
        keepAwake: ka is bool ? ka : true,
        rimeEnabled: re is bool ? re : true,
        imeIntent: ii is bool ? ii : true,
        chineseIme: ci is String && ci.isNotEmpty ? ci : null,
        rimeDictionary: rd == 'user' ? 'user' : 'bundled',
        composerZoom: cz is int ? cz.clamp(0, composerZoomMax) : 0,
        stageButtonsSide: sb == 'left' ? StageSide.left : StageSide.right,
        settingsFolded: sf is bool ? sf : false,
        voiceHotkey: VoiceHotkey.fromJson(vh),
        composerHotkey: ComposerHotkey.fromJson(j['composer_hotkey']),
        voiceLanguageHintShown: vl is bool ? vl : false,
        first: FirstLayer.values.firstWhere(
          (v) => v.name == fl,
          orElse: () => FirstLayer.device,
        ),
        voiceTidyMode: {
          if (tm is Map)
            for (final e in tm.entries)
              if (e.key is String && tidyModeFromJson(e.value) != null) e.key as String: tidyModeFromJson(e.value)!,
        },
        termOpen: {
          if (to is Map)
            for (final e in to.entries)
              if (e.key is String && (e.value == 'text' || e.value == 'pixels')) e.key as String: e.value as String,
        },
        termApp: {
          if (ta is Map)
            for (final e in ta.entries)
              if (e.key is String && e.value is String) e.key as String: e.value as String,
        },
        foldedDevices: {if (fd is List) ...fd.whereType<String>()},
        deviceOrder: switch (j['device_order']) {
          final List l => {...l.whereType<String>()}.toList(),
          _ => null,
        },
        owedCalls: {
          if (oc is Map)
            for (final e in oc.entries)
              if (e.key is String && e.value is String) e.key as String: e.value as String,
        },
        hostDevices: {if (hd is List) ...hd.whereType<String>()},
        modelTierTold: {if (mt is List) ...mt.whereType<String>()},
        firstTerm: FirstTerm.values.firstWhere((v) => v.name == j['first_term'], orElse: () => FirstTerm.none),
        firstRunDone: j['first_run_done'] == true,
        firstRunPeerSeen: j['first_run_peer_seen'] == true,
        adoptTold: j['adopt_told'] == true,
        chatQueueBusy: j['chat_queue_busy'] == true,
        rtHonorRight: j['rt_honor_right'] == true,
      );
    } catch (_) {
      return UiPrefs();
    }
  }

  /// Synchronous; creates [dir] if needed. Throws [FileSystemException].
  void save(String dir) {
    Directory(dir).createSync(recursive: true);
    File('$dir/gui.json').writeAsStringSync(
      jsonEncode({
        'theme': theme.name,
        if (language != null) 'language': language!.name,
        'canvas_look': canvasLook.name,
        'start_fullscreen': startFullscreen,
        'auto_save_traffic': autoSaveTraffic,
        'input_history': inputHistory,
        'needs_log': needsLog,
        'ask_over_mb': askOverMb,
        'key_bar_more': keyBarMore,
        'quick_hidden_term': quickHiddenTerm,
        'quick_hidden_app': quickHiddenApp,
        if (quickAutoHide != null) 'quick_auto_hide': quickAutoHide,
        if (termComposerAt != null) 'term_composer_at': termComposerAt!.toJson(),
        'phrase_strip': phraseStrip,
        'phrases': [for (final p in phrases) p.toJson()],
        'phrase_cmds_seeded': phraseCmdsSeeded,
        'term_fit': termFit,
        'voice_ai_tidy': voiceAiTidy,
        'voice_ai_think': voiceAiThink,
        'dictation_direct': dictationDirect,
        if (builtinVoice != null) 'builtin_voice': builtinVoice,
        'keep_awake': keepAwake,
        'rime_enabled': rimeEnabled,
        'ime_intent': imeIntent,
        if (chineseIme != null) 'chinese_ime': chineseIme,
        'rime_dictionary': rimeDictionary,
        'first': first.name,
        'composer_zoom': composerZoom,
        'stage_buttons_side': stageButtonsSide.name,
        'settings_folded': settingsFolded,
        'voice_hotkey': voiceHotkey.toJson(),
        'composer_hotkey': composerHotkey.toJson(),
        'voice_language_hint_shown': voiceLanguageHintShown,
        'voice_tidy_mode': {for (final e in voiceTidyMode.entries) e.key: e.value.json},
        'term_open': termOpen,
        'term_app': termApp,
        'folded_devices': foldedDevices.toList()..sort(),
        if (deviceOrder.isNotEmpty) 'device_order': deviceOrder,
        'owed_calls': owedCalls,
        'host_devices': hostDevices.toList()..sort(),
        if (modelTierTold.isNotEmpty) 'model_tier_told': modelTierTold.toList(),
        if (firstTerm != FirstTerm.none) 'first_term': firstTerm.name,
        'first_run_done': firstRunDone,
        'first_run_peer_seen': firstRunPeerSeen,
        'adopt_told': adoptTold,
        if (chatQueueBusy) 'chat_queue_busy': true,
        if (rtHonorRight) 'rt_honor_right': true,
      }),
    );
  }
}
