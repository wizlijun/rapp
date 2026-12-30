// The single source of UI state for the main window.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' show Offset, Size;

import '../chat/chat_drafts.dart';
import '../paths.dart';
import '../platform_caps.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show Clipboard, ClipboardData, PlatformException;
import 'package:flutter/widgets.dart' show AppLifecycleListener, AppLifecycleState, BuildContext, StringCharacters, WidgetsBinding;

import '../embed/clip_sync.dart' show ClipKeys;
import '../embed/composer_hotkey.dart';
import '../embed/local_ime.dart';
import '../embed/phrases.dart';
import '../embed/remote_session.dart';
import '../embed/session_copy.dart';
import '../embed/session_port.dart';
import '../embed/stream_choice.dart';
import '../embed/voice_input.dart';
import '../embed/voice_button.dart' show sendVoice, voiceBlocked, voiceWithAttachments;
import '../embed/tidy_held.dart';
import '../embed/voice_tidy.dart';
import '../embed/linux_speech.dart';
import '../embed/windows_speech.dart';
import '../embed/voice_key_gate.dart';
import '../embed/traffic_label.dart' show segments;
import '../history/input_history.dart';
import '../history/input_recorder.dart';
import '../l10n/language.dart';
import '../l10n/service/comp_words.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../ai_usage_model.dart';
import '../components_model.dart';
import '../data_dir.dart' show writePrivate;
import '../host_presence.dart';
import '../host_profile_model.dart';
import '../host_settings_model.dart' show HostActResult, askHostAct, hostActWhy, hostBusyWord;
import '../hub_client.dart';
import '../model_tier.dart' show AiRun, ModelPolicy, ModelTable, Tier, markOf, policyOfRows, tierWord;
import '../model_tier.dart' as model_tier show tierOf;
import '../project_pm_model.dart';
import '../state/state_out.dart' show AppReport;
import '../state/device_names.dart';
import '../pages/sync_section.dart' show sizeOver, bytesText;
import '../state/apps_sync.dart';
import '../state/center_part.dart';
import '../state/owner_seen.dart';
import '../state/doc_sync.dart';
import '../state/host_call_doc.dart';
import '../state/owner_face_doc.dart';
import '../roundtable/rt_say_log.dart' show RtSayLog;
import '../roundtable/rt_spots.dart' show RtSpotsDoc;
import '../state/share_link_doc.dart';
import '../term/link_api.dart';
import '../state/inputs_sync.dart';
import '../canvas/canvas_controller.dart';
import '../canvas/canvas_index.dart';
import '../canvas/canvas_link.dart';
import '../canvas/gather_records.dart';
import '../canvas/live.dart';
import '../canvas/canvas_pane.dart';
import '../pos/pos_channel.dart';
import '../push/push_coordinator.dart' show PushCoordinator;
import '../push/push_targets.dart' show pushMutedOf;
import '../pos/pos_reporter.dart';
import 'card_menu.dart' as card_menu show onCardAction;
import 'diag_sheet.dart' show openDiag;
import '../state/needs_quiet.dart';
import '../state/panes_sync.dart';
import '../state/pins_sync.dart';
import '../state/rules_sync.dart';
import '../state/state_sync.dart';
import '../state/service_watch.dart';
import 'service_feed.dart';
import '../state/sync_log.dart';
import '../state/who_dir.dart';
import '../state/workspace_sync.dart';
import 'needs_log.dart';
import 'compute_today.dart' show ComputeInput, computeDayBounds, computeDayKey, computeSameDay;
import '../quick/key_layout.dart';
import '../quick/quick_prefs.dart';
import '../quick/quick_sync.dart';
import '../load_model.dart';
import '../service_client.dart'
    show ServiceException, ServiceFiles, ServiceMonitor, termFrontConsent, termFrontDenied, termFrontNotFound;
import '../permissions.dart';
import 'qr_scan_page.dart' show QrScanner, scanConnectQr;
import '../embed/app_profile.dart';
import '../embed/app_state.dart';
import '../embed/state_rules.dart';
import '../embed/strip_tools.dart';
import '../embed/composer_model.dart';
import '../embed/inline_bar.dart';
import '../embed/modifier_latch.dart';
import '../term/attach_source.dart' show AttachKind, clipboardText;
import '../term/open_file.dart';
import '../term/term_files.dart';
import '../term/term_id.dart';
import '../term/term_session_port.dart';
import '../term/term_wire.dart' show TermPane, noSuchTextTerminal;
import '../view/beside.dart';
import '../term/term_select.dart' show FileTarget;
import '../view/doc_switch.dart' show docPlaceOf, openLiveDocAt;
import '../view/live_doc.dart' show LiveSource;
import '../view/show_copy.dart' show ViewFile, shownByUsWhenSent;
import 'app_opens.dart';
import 'card_memory.dart';
import 'auto_project.dart';
import 'adopt_drag.dart' show AdoptDrag;
import 'crew.dart';
import 'components_source.dart' show ComponentsSource, componentsSourceOf, switchComponent;
import 'app_profile_store.dart';
import 'device_apps.dart';
import 'device_os.dart';
import 'ime_intent.dart';
import 'lamp.dart';
import '../phone/plain_line.dart';
import 'term_status.dart' show askKindOf, programLamp, programWord, termAskWord, termLamp;
import 'card_lines.dart' show firstTitle, programMessage, programPart;
import 'lifecycle.dart';
import 'net_marker.dart' show weakRttMs;
import 'pin_files.dart';
import 'first_run.dart';
import 'prefs.dart';
import '../embed/composer_editor.dart' show ZoomKey;
import '../embed/tidy_diff.dart' show LearnAction, LearnItem, editLearns;
import '../embed/dictation.dart';
import '../embed/voice_fix.dart';
import 'project_positions.dart';
import '../layout/layout_controller.dart';
import '../layout/layout_model.dart';
import '../layout/layout_store.dart';
import 'secure_text_field.dart' show SecureInput;
import '../llm_api.dart';
import 'projects.dart';
import 'resources_state.dart';
import 'scope.dart';
import 'overview_model.dart' show WallFilter, movedDeviceOrder;
import '../embed/tidy_mode.dart';
import '../labels.dart';
import 'pinned_cards.dart';
import 'session_model.dart';
import 'terms_entry.dart';
import '../mobile_channel.dart';
import 'tokens.dart';
import 'working_line.dart' show Strain, strainFor;
import 'unlock.dart';
import 'waits.dart';
import 'window_front.dart';
import 'workspace_store.dart';

export 'lifecycle.dart' show hubWord, hubWords;

/// The side panel's tabs.
enum PanelTab { sessions, devices, projects, resources }

/// The two top-bar corners; at most one is open.
/// The top bar's popovers: the stream menu, 需要你, 本机, 远程, and the session list.
enum Corner { stream, needs, session, remote, sessions, hints }

/// One line of the status queue (the hint's ▾ list): what rApp said in the hint, or a change a program on some
/// device reported ([device] and [app] name its session, [title] its shown name, [lamp] its state).
/// [inferred]: read off the screen by rules rather than reported by the program (GUI apps, not built yet).
class HintRecord {
  const HintRecord(this.text, this.at,
      {this.device, this.app, this.title, this.lamp, this.inferred = false, this.term = false, this.eid});
  final String text;
  final DateTime at;
  final String? device, app, title;

  /// Written by [MainState._trackPrograms] from a device's terminal list (the local source of program rows).
  final bool term;

  /// The service's id for this row; null for every row the app made itself.
  final String? eid;
  final Lamp? lamp;
  final bool inferred;

  /// Whether a tap goes to a session.
  bool get goes => device != null && app != null;
}

/// One new text terminal being waited for (SF-261213-33): 取消 gives it up, and its wait is timed from [started].
class NewTermAsk {
  NewTermAsk(this.started);
  DateTime started;
  bool cancelled = false;

  void cancel() => cancelled = true;

  /// How long it has waited at [now].
  Duration waited(DateTime now) => now.difference(started);
}

/// What can be done after a new text terminal did not come: ask again, open it in the device's next terminal app, or
/// look at the device's 资源诊断.
enum TermNext { retry, otherApp, diag }

/// Why a new text terminal did not come ([MainState.termFail]): the words, the next steps, and whether the device is
/// asking for something on its screen.
class TermFail {
  const TermFail(this.text, {this.next = retry, this.asks = false});
  final String text;
  final Set<TermNext> next;
  final bool asks;

  static const retry = {TermNext.retry};
  static const otherApp = {TermNext.otherApp, TermNext.retry};
  static const diag = {TermNext.diag, TermNext.retry};
}

enum NeedKind { session, device, terminal, app, resource, component, aiUsage, hostSuggest, hostCron, modelTier, modelStop, keptStop, pairedNew }

/// 「需要你」's row for a kept terminal its device stopped opening again (kept-restart spec §5): [name] the terminal's,
/// [device] the device's name, [n] how many times it had been opened again (taken away once more since).
String keptStopText(String name, String device, int n) =>
    uiMNow.msKeptStop(name, device, n + 1);

/// 「需要你」's row for an AI terminal of a project on a tier below the project's least (model tier spec §6): [title]
/// the card's, [mark] what its mark says, [tier] its tier, [project] the project's name, [least] what it asks.
String modelTierText(String title, String mark, Tier tier, String project, Tier least) =>
    uiMNow.msModelTier(title, mark, tierWord(tier), project, tierWord(least));

/// 「需要你」's row for a command job that waits for 批准 (cron spec §10, §12): [NeedItem.target] `hostcron\n<device>\n<job>`,
/// [NeedItem.title] the job's id, [NeedItem.device] its device. What it runs is not in the component list every device
/// sees: the row only says one waits, and its settings (for key-trusted devices) show the rest.
String hostCronText(Map pending) {
  final name = '${pending['name'] ?? ''}'.isEmpty ? '${pending['id']}' : '${pending['name']}';
  return uiMNow.msHostCronPending(name, '${pending['when'] ?? ''}');
}

/// 「需要你」's row for a device let in on this machine's device password (SF-261213-31 ①): [name] what it calls itself,
/// [since] when (`YYYY-MM-DDTHH:MM:SSZ`), shown as this machine's local month, day and time.
String pairedNewText(String name, String since) {
  final at = DateTime.tryParse(since)?.toLocal();
  final when = at == null ? since : '${at.month}-${at.day} ${at.hour.toString().padLeft(2, '0')}:${at.minute.toString().padLeft(2, '0')}';
  return uiMNow.msPairedNew(name.isEmpty ? '?' : name, when);
}

/// Writes this machine's approval of job [job] at [sig] (a person's, in this app) as the service's record: one file a
/// job in [localDir]'s `host-cron/`, which the Host's sandbox does not open. One file each: nothing another writer
/// wrote at the same time is lost.
void approveLocalHostCron(String localDir, String job, String sig) {
  if (!RegExp(r'^[a-z][a-z0-9_-]{0,39}$').hasMatch(job)) throw ArgumentError.value(job, 'job');
  final dir = Directory('$localDir/host-cron')..createSync(recursive: true);
  if (!Platform.isWindows) Process.runSync('chmod', ['700', dir.path]);
  writePrivate('${dir.path}/$job', utf8.encode(sig));
}

/// Working text terminals on one device (the program state `working`, the one that draws the card's 流光) that make
/// 「需要你」 suggest a Host (Host settings spec §4), and how long that has to hold before it is said.
const hostSuggestAt = 6;
const hostSuggestHold = Duration(minutes: 1);

/// How many of [l]'s terminals are working now.
int workingTerms(TermList? l) => l == null ? 0 : l.terms.where((r) => !r.dead && r.ps?.state == 'working').length;

/// 「需要你」's row while this machine's component settings cannot be read (components spec §6); its button opens
/// 本机's 组件 page.
String get componentsUnreadableText => uiMNow.msComponentsUnreadable;

/// One thing waiting for the person: a disconnected session ([target] its record key) or a
/// device that dropped ([target] its id), or a text terminal blocked on the person ([target] its session id,
/// [device] its device, [title] its shown name), or an app session whose screen shows a sure block ([target] its
/// record key), or a load warning (device-load §8: [target] `<device>\n<item>`, [device] its device, [title] the
/// item), or this machine's component settings that cannot be read ([target] `components`), or an AI quota window over
/// the line (device-tokens §13: [target] `ai\n<account and window>`, [title] the account and window, [level] how far
/// over). Newer [seq] first.
// A project member whose terminal was gone before its row came is saved with an empty name (it is stored in the
// workspace) and its session is called msEnded; old data's [legacyEndedTermName] reads as empty (i18n spec §1.4 D7).

/// [MainState.offlineWord]'s word for an offline device. The phone's replies compare against this one constant (the
/// tests drive them through [MainState.offlineWord]); translating it, they switch to [MainState.queuedDeviceOffline]
/// together with their tests (i18n spec §1.4 D5).
String get deviceOfflineWord => uiMNow.msDeviceOffline;

/// What a 常用 tile does ([MainState.favoriteAction]): opens, creates a new terminal, or restores the saved ones.
enum FavoriteAction { open, create, restore }

class NeedItem {
  const NeedItem(this.kind, this.target, this.text, this.seq,
      {String? reconnectWord,
      this.device,
      this.title,
      this.at = 0,
      this.greyWord,
      this.password = false,
      this.raw,
      this.level = LoadLevel.normal,
      this.askKind,
      this.sessionApp,
      this.sessionWhy,
      String? key,
      String? sit})
      : _keyGiven = key,
        _sitGiven = sit,
        _reconnectGiven = reconnectWord;

  final String? _keyGiven, _sitGiven, _reconnectGiven;

  /// What kind of thing it is, for 这类以后不提醒 (needs-ignore spec §3): one terminal's asks, one device's going offline,
  /// one device's one load item, one quota window…
  String get key =>
      _keyGiven ??
      switch (kind) {
        NeedKind.session => 'sess\n$target',
        NeedKind.device => 'dev\n$target',
        NeedKind.terminal => 'term\n$device\n$target',
        NeedKind.app => 'app\n$target',
        NeedKind.resource => 'load\n$target',
        NeedKind.aiUsage => target,
        NeedKind.component => 'components',
        NeedKind.hostSuggest => target,
        NeedKind.hostCron => target,
        NeedKind.modelTier => 'tier\n$device\n$target',
        NeedKind.modelStop => 'stop\n$device\n$target',
        NeedKind.keptStop => 'kstop\n$device\n$target',
        NeedKind.pairedNew => target,
      };

  /// This time it happened, for 忽略这一条 (spec §3): a terminal's ask is its [key] and the program's `seq`; the rest are
  /// their [key] (it ends when the thing is fine again, and comes back as a new one).
  String get sit => _sitGiven ?? key;

  /// How bad it is: a later rise past what was ignored comes back. The load level for loads and quotas, else 0.
  int get rank => kind == NeedKind.resource || kind == NeedKind.aiUsage ? level.index : 0;

  /// A load or AI quota row's level ([rank]: a rise past what was ignored comes back).
  final LoadLevel level;

  /// A terminal's or app's ask whose [text] says it with [termAskWord]: what it waits for (`permission`, `question`,
  /// `auth`), so the phone's list need not read it back from the words (i18n spec §1.4 D1). Null: the text says no kind.
  final String? askKind;

  /// A dropped session's app and why it dropped, as [text] says them (`<app> @ <device> 已断开：<why>`), so the phone's
  /// list need not cut them out of the words (i18n spec §1.4 D2).
  final String? sessionApp, sessionWhy;

  /// The word on its reconnect button: 「重连」 unless given.
  String get reconnectWord => _reconnectGiven ?? uiMNow.msReconnect;
  final String? device, title;

  /// Unix seconds it was first seen (the service's `since` for a service need); newest first.
  final int at;

  /// Why it cannot be followed (设备离线 / 已断开); null when it can. A grey row is counted but does nothing.
  final String? greyWord;

  /// What the program said, when [text] carries a cleaned-up version of it; shown under 「看原文 ▾」.
  final String? raw;

  /// A device need whose device turned this one away for its password, or a session need that dropped for it:
  /// 「输入密码」 follows it.
  final bool password;
  final NeedKind kind;
  final String target;
  final String text;
  final int seq;
}

class DeviceProbe {
  DeviceProbe(this.lamp, this.word, {this.apps, this.error});
  Lamp lamp;
  String word;
  AppList? apps;
  String? error;
}

/// Why a terminal session cannot open on a GUI without a terminal port.
String get noTermPortWord => uiMNow.msNoTermPort;

class LockBanner {
  const LockBanner(this.text, this.action);
  final String text;
  final String action;
}

/// A line about what A just did around this session (v13 host hints): a window of another app
/// covers where the click went, or a click opened another app. Its buttons act on it.
class HostNotice {
  const HostNotice.covered(this.text, {required this.coverId, required this.dismissable, required this.desktop})
      : bundle = null,
        name = null;
  const HostNotice.opened(this.text, {required String this.bundle, required String this.name})
      : coverId = null,
        dismissable = false,
        desktop = false;
  final String text;
  /// The cover's id for 「关掉它」 (null: an opened app).
  final int? coverId;
  /// A says the cover may be closed for the user (never a security or password prompt).
  final bool dismissable;
  /// 「在桌面会话里处理」 is offered (not from the desktop session itself).
  final bool desktop;
  /// The opened app 「打开」 opens or switches to.
  final String? bundle;
  final String? name;
}

/// How long a host notice stays unless acted on or closed.
const hostNoticeFor = Duration(seconds: 15);

String coveredText(String name, {String? bundle}) =>
    bundle == 'consent.exe' ? uiMNow.msCoveredDesktop(name) : uiMNow.msCovered(name);
String openedText(String name) => uiMNow.msOpenedOnA(name);

String get desktopLockText => uiMNow.msDesktopLock;
String get childLockText => uiMNow.msChildLock;
String get userModeLockText => uiMNow.msUserModeLock;
String get preloginCardText => uiMNow.msPreloginCard;
String get elevatedBlockedHint => uiMNow.msElevatedBlocked;
String get sasBlockedHint => uiMNow.msSasBlocked;

/// A Mac whose screen another macOS account has (multi-account §4.3): the stage's words, and the card's shorter ones.
String get otherUserViewOnlyText => uiMNow.msOtherUserViewOnly;
/// The card line of a desktop someone else is on (view only).
String get otherUserCardText => uiMNow.msOtherUserCard;

/// The `inputBlocked` reason a Mac host sends for it, every second while it lasts (reserved, as `elevated`).
const otherUserBy = 'other user';

/// How long view only outlasts the host's last `other user`.
const otherUserQuiet = Duration(seconds: 3);
const ctrlAltDelKeyCode = 0x75;
const ctrlAltDelModifiers = 0x40000 | 0x80000;

/// A load whose last line came longer ago than this is left out, as if there were none (device-load §7: no stale
/// numbers). Timed by this GUI's clock when the line arrived, never by the snapshot's `at` (the device's clock).
const loadStaleAfter = Duration(seconds: 20);

/// How [columnLoad]'s device is asked once (the detail's process list).
LoadNow? columnLoadNow(HubClient? hub, ServiceMonitor? local, String? id) => id != null
    ? (hub == null ? null : ({bool top = false}) => hub.loadNow(id, top: top))
    : local?.loadNow;

/// A situation is over once it has been away this long (while its source can be trusted); then a 忽略 of it is
/// forgotten and the next one shows (needs-ignore spec §3).
const needSitEndAfter = Duration(seconds: 60);

/// How 需要你 has followed one situation this run (the 提醒日志's `shown`, `escalated`, `gone`).
class _SitWatch {
  _SitWatch(this.first, this.rank);
  final DateTime first;
  int rank;

  /// 需要你 was open while it was there.
  bool looked = false;

  /// Something was done about it from 需要你 (or the phone's card).
  bool acted = false;
}

/// A screen was plugged into A while its desktop is open: it is not opened by itself.
String get screenAddedHint => uiMNow.msScreenAdded;

/// Where a spoken sentence goes for a key that is not an embedded session (the phone card's reply path): returns a
/// hint to show, or null when it went.
typedef VoiceSend = String? Function(String text, VoiceOrigin voice);

/// Where 「重开」 (or a pick from the cell's session picker) puts what it opens: cell [n] of layout [layout], while that
/// cell still holds [was] (null: still empty).
typedef ReopenSlot = ({String layout, int n, String? was});

/// Who is asked for the files of sessions: a computer's service, a phone's or tablet's hub; null when it is not there.
FilesApi? filesApiFor({required HubClient? hub, required ServiceMonitor? monitor}) => caps.hasService
    ? (monitor == null ? null : ServiceFiles(monitor))
    : (hub == null ? null : HubFiles(hub));

/// How long the automatic reconnect waits before try [attempt] (0 first): 1, 2, 4, 8, then 15 s for every try after.
/// Compared before the shift: [attempt] has no cap, and past 62 the shift turns negative, then 0 (no wait at all).
Duration reconnectWait(int attempt) => Duration(seconds: attempt >= 4 ? 15 : 1 << math.max(attempt, 0));

class MainState extends ChangeNotifier {
  MainState({
    required this.hub,
    this.hubError,
    required this.data,
    required this.prefs,
    this.port,
    this.termPort,
    this.doubleClick = const Duration(milliseconds: 500),
    DateTime Function()? clock,
    AppProfileStore? profiles,
    StateRulesLibrary? stateRules,
    String? builtinStateRules,
    UnlockStore? unlockStore,
    void Function(String line)? log,
    VoiceInput? voice,
    this.dictation,
    this.voiceIme = false,
    LlmApi? llmApi,
    DeviceOs? localOs,
    LocalIme? localIme,
    this.monitor,
    this.stateSync,
    QuickPrefs? quick,
    this.quickSync,
    this.names,
    FilesApi? files,
    this.windowFront,
  })  : _filesApi = files ?? filesApiFor(hub: hub, monitor: monitor),
        quick = quick ?? QuickPrefs.migrate(prefs.phrases),
        localOs = localOs ?? localDeviceOs(),
        _builtinStateRules = builtinStateRules,
        stateRules = stateRules ?? StateRulesLibrary.parse(builtinStateRules, const {}),
        resources = ResourcesState(clock: clock),
        _voice = voice ??
            (!caps.speechReady
                ? null
                : caps.speechWorker
                    // Ask the target platform here too: a test on a Linux host targets Android
                    // by default and must not instantiate LinuxSpeechChannel / windowManager.
                    ? (defaultTargetPlatform == TargetPlatform.windows
                        ? VoiceInput(channel: WindowsSpeechChannel(), finalWait: WindowsSpeechChannel.defaultFinalWait)
                        : defaultTargetPlatform == TargetPlatform.linux
                            ? VoiceInput(channel: LinuxSpeechChannel(), finalWait: LinuxSpeechChannel.finalResultWait)
                            : null)
                    // The system recogniser's channel exists only in the iOS/macOS runner (Android's
                    // voice is handed in). Ask the target platform, as before caps: a test on a Mac
                    // host targets Android and has no binding for the channel's handler.
                    : defaultTargetPlatform == TargetPlatform.iOS || defaultTargetPlatform == TargetPlatform.macOS
                        ? VoiceInput()
                        : null),
        unlockStore = unlockStore ?? UnlockStore(),
        _now = clock ?? DateTime.now,
        positions = ProjectPositions.load(data.localDir),
        llm = LlmEndpoint.load(data.localDir),
        llmApi = llmApi ?? const LlmApi(),
        _log = log ?? ((_) {}) {
    // Words made outside a widget (uiMNow) and the theme's fonts speak the picked language from the start.
    noteLanguage(prefs.language);
    openLiveDocAt = _openLiveDoc;
    recorder = InputRecorder(data: () => data, enabled: () => prefs.inputHistory,
        recordsApp: (a) => this.profiles.resolve(a).recordInput,
        log: _log, clock: clock);
    history = InputHistory(data: () => data, log: _log);
    _writtenSub = recorder.written.listen(history.add);
    recorder.onSent = history.remember;
    _voice?.hotwords = voiceHotwords;
    _voice?.onLog = _log;
    // Our own channel (tests bring theirs): which engine native was built with, and a head start on its model.
    _engineLoaded = voice != null;
    _loadVoice();
    _refreshHotwords();
    _loadRules();
    resources.addListener(notifyListeners);
    this.quick.addListener(notifyListeners);
    this.quick.dirOf = () => data.prefsDir();
    this.quick.onSaveError = (e) => hint = uiMNow.msQuickNotSaved(_fsReason(e));
    final saveError = this.quick.lastSaveError; // a write at load, before the line above
    if (saveError != null) hint = uiMNow.msQuickNotSaved(_fsReason(saveError));
    _portSub = port?.events.listen(_onPortEvent);
    _termSub = termPort?.events.listen(_onPortEvent);
    termPort?.files = _filesApi;
    if (defaultTargetPlatform == TargetPlatform.macOS ||
        defaultTargetPlatform == TargetPlatform.linux ||
        defaultTargetPlatform == TargetPlatform.windows) {
      port?.setVoiceHotkey(prefs.voiceHotkey);
    }
    composerHotkey = prefs.composerHotkey;
    if (defaultTargetPlatform == TargetPlatform.macOS) port?.setComposerHotkey(prefs.composerHotkey);
    // First thing the hub hears: it waits for this list before dialing anything by itself, so a device folded last time
    // is not dialed at start (SF-261212-11).
    hub?.fold(prefs.foldedDevices);
    hub?.addListener(_onHub);
    monitor?.addListener(_onMonitor);
    _tellHubName(monitor?.status?.name);
    names?.addListener(_onNames);
    stateSync?.addListener(_onStateSync);
    _tellMe();
    hub?.askNet();
    _lastError = hub?.lastError;
    _netLevel = hub?.net?.level;
    syncLog = SyncLog(Platform.isIOS || Platform.isAndroid
        ? '${data.localDir}/logs'
        : logDir(Platform.environment, Platform.operatingSystem));
    // Each line said by holding an avatar on the round table, by its number, beside service.log (rt-voice-lost).
    rtSayLog = RtSayLog(dir: () => Platform.isIOS || Platform.isAndroid
        ? '${data.localDir}/logs'
        : logDir(Platform.environment, Platform.operatingSystem));
    workspaceDoc = WorkspaceDoc(deviceDir: () => data.prefsDir(), sharedDir: () => data.sharedDir, device: () => data.deviceId(), onAdopt: _onWorkspaceAdopt);
    workspace = workspaceDoc.workspace;
    if (workspaceDoc.problem != null) hint = workspaceDoc.problem!;
    needsQuiet = NeedsQuietDoc(deviceDir: () => data.prefsDir(), onAdopt: notifyListeners, clock: clock);
    hostCallDoc = HostCallDoc(deviceDir: () => data.prefsDir(), clock: clock);
    ownerFace = OwnerFaceDoc(deviceDir: () => data.prefsDir(), clock: clock);
    rtSpots = RtSpotsDoc(deviceDir: () => data.prefsDir(), clock: clock);
    shareLinkDoc = ShareLinkDoc(localDir: () => data.localDir, clock: clock);
    needsLog = NeedsLog(
      dir: () {
        final id = data.deviceId();
        return id == null ? null : data.needsLogDir(id);
      },
      enabled: () => prefs.needsLog,
      device: () => data.deviceId(),
      clock: clock,
      log: _log,
    );
    this.profiles = profiles ?? AppProfileStore.load(data.sharedDir, null);
    final pp = this.profiles.problem;
    if (pp != null) hint = hint.isEmpty ? pp : hintJoin(hint, pp);
    this.profiles.addListener(_onProfiles);
    positions.dropExcept({for (final p in workspace.projects) p.id});
    _layout = LayoutControl(
      panesDir: () => data.prefsDir() ?? data.localDir,
      viewDir: () => data.localDir,
      now: () => _now().millisecondsSinceEpoch,
      log: _log,
    );
    _setUpSync();
    // A layout loaded when the app last ran comes back; its sessions open as their devices come online (§6.3).
    if (_layout.loaded != null) {
      currentKey = _layout.focusKey;
      _wantCells();
    }
    if (prefs.first == FirstLayer.project) grouping = Grouping.project;
    _remap();
    _trackAttention();
    refreshDevices();
    _openCells();
    _trackFirstRun();
    _restorePins();
    unawaited(recorder.sweep());
    unawaited(history.refresh()); // never throws; the panel's ↑ has what is read by then
    _bindDictation();
    // The key that opens a terminal's inline bar is held by the runner (macOS): it is replayed there. Only a runner
    // that held one is ever asked.
    termPort?.replayVia = port;
    // Only the window in use, with this app in front, takes a remote's copies (SF-261212-04).
    if (!Platform.environment.containsKey('FLUTTER_TEST')) {
      final now = WidgetsBinding.instance.lifecycleState;
      _appInFront = now == null || now == AppLifecycleState.resumed;
      _clipboardLife = AppLifecycleListener(onStateChange: clipboardLifecycle);
      // Not in tests either: its minute timer and its questions to the devices would outlive most of them.
      canvasIndex.start();
      _canvasLife = AppLifecycleListener(onResume: _refreshCanvases);
    }
    // Tests never reach a real input method unless they pass one.
    final ime = localIme ?? (Platform.environment.containsKey('FLUTTER_TEST') ? const NoLocalIme() : localImeForPlatform());
    // No input method to switch (Windows, Android, tests): no intent, nothing queued, nothing to listen for.
    if (ime is NoLocalIme) return;
    imeIntent = ImeIntent(ime,
        enabled: () => prefs.imeIntent,
        secure: () => SecureInput.active,
        lastId: () => prefs.chineseIme,
        saveId: (id) {
          if (_disposed || prefs.chineseIme == id) return;
          prefs.chineseIme = id;
          _save();
        });
    // Away, the focus moves are another app's; back, the caret decides once.
    _imeResume = AppLifecycleListener(onStateChange: imeLifecycle);
  }

  /// The writing panel switches this device's input method: Chinese in it, English back on the picture.
  /// Null where there is none to switch.
  ImeIntent? imeIntent;
  AppLifecycleListener? _imeResume;

  /// The app's lifecycle as [imeIntent] needs it: only resumed is in front.
  void imeLifecycle(AppLifecycleState s) {
    if (s == AppLifecycleState.resumed) {
      // Back in front on the overview: a new look, its columns may let go of what no longer matters.
      if (overview) _overviewEpoch++;
      imeIntent?.appResumed();
    } else {
      imeIntent?.appInactive();
      foldBars();
    }
  }

  /// The window lost the keys: every inline bar folds, its words kept as the draft (inline-ime §4.2).
  void foldBars() {
    for (final rs in remote.values) {
      if (rs.composer.barShown) rs.composer.collapse();
    }
  }

  /// The input method switches asked for so far have ended (each bounded): a compose replay waits for it, so
  /// the letter that opened the panel lands in the Chinese input method.
  Future<void> get imeSettled => imeIntent?.settled ?? Future.value();

  /// The input record: what the writing panel sends, and the drafts it leaves.
  late final InputRecorder recorder;

  /// The input record read back, every device's (R2, R4); what [recorder] writes comes in at once.
  late final InputHistory history;
  StreamSubscription<Map<String, Object?>>? _writtenSub;

  /// The record key (`host/app`) of [rs]'s session, null when no record claims it.
  String? historyKeyOf(RemoteSession rs) => (_recordOfSid(rs.sid) ?? _recordOfLastSid(rs.sid))?.key;

  /// The device of the terminal [rs] is known not to take files. This very device needs no such thing: nothing is put.
  bool tooOldForFiles(RemoteSession rs) {
    final r = _recordOfSid(rs.sid) ?? _recordOfLastSid(rs.sid);
    final caps = probes[r?.id]?.apps?.capabilities;
    return caps != null && caps['res'] != true && r!.id != data.deviceId();
  }

  /// What ↑ brings back in [rs]'s writing panel, newest first (R2); empty for a session no
  /// record claims. 常用语 sends are left out (phrases spec §4.8).
  List<InputEntry> recallOf(RemoteSession rs) {
    final r = _recordOfSid(rs.sid) ?? _recordOfLastSid(rs.sid);
    if (r == null) return const [];
    // A host's text terminals share one history (each keeps its own draft).
    final all = isTermApp(r.app)
        ? history.forSession('${r.key.substring(0, r.key.indexOf('/') + 1)}term:', prefix: true)
        : history.forSession(r.key);
    final out = <InputEntry>[];
    for (final e in all) {
      if (e.phrase || (out.isNotEmpty && out.last.text == e.text)) continue;
      out.add(e);
    }
    return out;
  }

  /// Switches to a moved data root: later reads and writes go there and `projects.json` is reread.
  /// Pinned entries saved under the old root follow to the new one.
  void relocate(DataDir d) {
    _flushPositions();
    unawaited(_layout.flush());
    final oldRoot = data.root;
    data = d;
    llm = LlmEndpoint.load(d.localDir);
    _layout.reload();
    _cellsToOpen.clear();
    if (_layout.loaded != null) {
      currentKey = _layout.focusKey;
      _wantCells();
      _openCells();
    }
    _loadRules();
    _forgetHotwords();
    workspaceDoc.reload();
    needsQuiet.reload();
    hostCallDoc.reload();
    ownerFace.reload();
    rtSpots.reload();
    shareLinkDoc.reload();
    workspace = workspaceDoc.workspace;
    if (workspaceDoc.problem != null) hint = workspaceDoc.problem!;
    _reloadProjectState();
    profiles.removeListener(_onProfiles);
    profiles = AppProfileStore.loadWith(d.sharedDir, profiles.builtin);
    final pp = profiles.problem;
    if (pp != null) hint = hint.isEmpty ? pp : hintJoin(hint, pp);
    profiles.addListener(_onProfiles);
    profiles.onCommit = appsDoc.saved;
    appsDoc.reload();
    StateRulesLibrary.load(d, _builtinStateRules).then((lib) {
      if (data.root == d.root) {
        stateRules = lib;
        _resendRules();
        notifyListeners();
      }
    });
    for (final rs in remote.values) {
      rs.setProfile(profiles.resolve(rs.appId));
      _syncHidden(rs);
    }
    _applyFps();
    _remap();
    unawaited(history.refresh());
    final old = oldRoot.endsWith('/') ? oldRoot : '$oldRoot/';
    for (final e in resources.clips) {
      final p = e.path;
      if (p != null && p.startsWith(old)) e.path = '${d.root}/${p.substring(old.length)}';
    }
    copiesChanged();
    notifyListeners();
  }

  /// Loads the pins saved in the data dir back as ended, pinned entries (oldest last).
  Future<void> _restorePins() async {
    final p = port;
    if (p == null) return;
    final paths = pinnedPaths(data);
    for (final path in paths.reversed) {
      final r = await p.loadPin(path);
      if (_disposed) return;
      if (r == null) continue;
      DateTime at;
      try {
        at = pinTime(path) ?? File(path).statSync().modified;
      } catch (_) {
        at = DateTime.now();
      }
      resources.addRestored(path: path, copy: r.copy, kind: r.kind, title: pinTitle(path), at: at);
    }
  }

  final HubClient? hub;

  /// Hold-to-talk speech recognition (iOS); null where there is no voice button.
  /// Null too while 「内置语音输入」 is off ([builtinVoice]): then nothing of it shows and its key is A's.
  VoiceInput? get voice => builtinVoice ? _voice : null;
  VoiceInput? _voice;

  /// A voice that came after the app was up (Android: native answered `available` late, android-parity): hold to talk shows
  /// from now on. One already there stays.
  void adoptVoice(VoiceInput v) {
    if (_voice != null) return;
    _voice = v;
    notifyListeners();
  }

  /// A voice input method is installed here: rApp's own voice starts off.
  final bool voiceIme;

  /// 「内置语音输入」 is offered on desktop platforms, where other voice input methods / dictation apps live.
  bool get voiceSwitchable =>
      _voice != null &&
      (defaultTargetPlatform == TargetPlatform.macOS ||
          defaultTargetPlatform == TargetPlatform.linux ||
          defaultTargetPlatform == TargetPlatform.windows);

  bool get builtinVoice => !voiceSwitchable || (prefs.builtinVoice ?? !voiceIme);

  /// 「内置语音输入」 on or off, from now on whatever is installed; saved.
  void setBuiltinVoice(bool v) {
    if (!v) unawaited(_voice?.cancel());
    prefs.builtinVoice = v;
    _loadVoice();
    _syncCompose(); // the hotkey on the focused picture
    _save();
  }

  /// A handed-in voice (tests, Android) is loaded by who made it.
  bool _engineLoaded = false;

  void _loadVoice() {
    if (_engineLoaded || voice == null) return;
    _engineLoaded = true;
    unawaited(_voice?.loadEngine(localDir: data.localDir));
  }
  final String? hubError;
  /// The data root; mutable so a relocation can swap it.
  DataDir data;
  final UiPrefs prefs;

  /// The 快捷区 docs (常用语和命令, 布局, 星标, 次数): quick.json, the strip's source since quick-row. gui.json's
  /// `phrases` stays as it was for older versions and is no longer changed.
  final QuickPrefs quick;

  /// Keeps [quick] in step with the center service; null in tests and where there is none.
  final QuickSync? quickSync;

  /// The names the center service keeps for devices; null in tests and where there is none. They win over `hosts.json`'s.
  final DeviceNames? names;
  final SessionPort? port;
  final UnlockStore unlockStore;
  final Set<Object> _unlockSeen = {};
  final Map<Object, int> _lockEpoch = {};
  /// Devices the user locked on purpose (seen going unlocked -> locked): no unlock on reconnect.
  final Set<String> _manualLock = {};

  /// Per device: the 5 s check after a password was sent. Present = an unlock is in flight.
  final Map<String, Timer> _unlockBusy = {};
  final Set<String> _unlockRejected = {};
  /// Devices whose saved password was typed by itself and no unlocked report has come since.
  /// Survives session end and reconnect; while set, the saved password is not typed again (§6.6).
  final Set<String> _autoUnconfirmed = {};
  final StreamController<String> _unlockAsks = StreamController<String>.broadcast();

  /// Device ids that want the password dialog (the current session is locked and nothing could unlock it).
  Stream<String> get unlockAsks => _unlockAsks.stream;

  /// A session went away: the device's unlock check dies with it unless another session still carries it.
  void _releaseUnlockBusy(SessionRecord r) {
    final others = _records.values.any((x) =>
        x != r && x.id == r.id && _countsForUnlock(x.app) && x.phase == Phase.live && !x.ending);
    if (!others) {
      _unlockBusy.remove(r.id)?.cancel();
      _unlockRejected.remove(r.id);
    }
  }

  /// Secondary screens share the main desktop's lock state; terminals never report it.
  bool _countsForUnlock(String app) => !isTermApp(app) && !isDesktopScreen(app);

  /// Terminal sessions' port; null where the GUI has no native port (no terminals there).
  final TermSessionPort? termPort;

  /// What system this device is, for its own column on the overview.
  final DeviceOs localOs;

  /// Where calls for session [sid] go: the terminal port for its own sessions, else the native one.
  SessionPort? portOf(Object sid) => termPort?.owns(sid) == true ? termPort : port;

  final FilesApi? _filesApi;

  /// Who has a device make a link; null when the files api cannot.
  LinkApi? get linkApi => _filesApi is LinkApi ? _filesApi as LinkApi : null;

  /// What a menu needs to make a link for [path]; null without a [linkApi]. Its links tell [serviceWatch] whether the
  /// share link service answered.
  ShareLinkTarget? linkTarget(String device, String? term, String path) {
    final api = linkApi;
    if (api == null) return null;
    final watched = _watchedLink ??= WatchedLinkApi(api, serviceWatch,
        base: () => shareLinkDoc.base, copy: (url) => Clipboard.setData(ClipboardData(text: url)));
    return ShareLinkTarget(api: watched, doc: shareLinkDoc, device: device, term: term, path: path);
  }

  WatchedLinkApi? _watchedLink;

  /// 公共服务连不上 (spec 2026-12-18-rapp-service-down-banner): the relay, the center service and the share link
  /// service; the overview and the phone's home show its bars.
  late final ServiceWatch serviceWatch = ServiceWatch(clock: _now)
    ..addListener(_onServiceWatch)
    ..retries[PublicService.relay] = _retryRelay
    ..retries[PublicService.center] = (() async => stateSync?.refresh());

  void _onServiceWatch() {
    if (!_disposed) notifyListeners();
  }

  Future<void> _retryRelay() async {
    hub?.netChanged();
    await monitor?.relayCheck();
  }

  /// The hub's last `net` and when its next dial is due by this app's clock (from `retry_in_ms` when it came).
  NetStatus? _netFed;
  DateTime? _netNextTry;

  /// The devices whose lamp says 「中继连不上」 (spec §3.5).
  Set<String> relayCut = const {};

  /// Tells [serviceWatch] what the relay and the center service look like now.
  void _feedServices() {
    if (_disposed) return;
    final h = hub;
    final net = h?.net;
    // A new `net` event (even one equal to the last: the same backoff again) sets the next try anew.
    if (!identical(net, _netFed)) {
      _netFed = net;
      final ms = net?.retryInMs;
      _netNextTry = net?.level == NetLevel.down && ms != null ? _now().add(Duration(milliseconds: ms)) : null;
    }
    final hosts = h?.hosts ?? const <HubHost>[];
    final service = monitor?.status;
    relayCut = relayCutIds(
        relaySet: relaySet, service: service, net: net, hosts: hosts, offline: deviceOffline, folded: deviceFolded);
    serviceWatch.feed(
        PublicService.relay,
        relayReading(
          relaySet: relaySet,
          computer: caps.hasService,
          service: service,
          net: net,
          accessRelay: h?.lastAccess?.relay,
          hosts: hosts,
          offline: deviceOffline,
          folded: deviceFolded,
          paths: h?.hostPaths ?? const {},
          name: deviceName,
          nextTry: _netNextTry,
        ));
    final sync = stateSync;
    if (sync != null) {
      serviceWatch.feed(PublicService.center,
          centerReading(status: sync.status, url: sync.url, error: sync.lastError, nextTry: sync.nextTry));
    }
  }

  /// Whether a press only brings the app's window to the front; null on a phone or tablet, where none does.
  final WindowFront? windowFront;

  /// The files on the screen of each text terminal, by sid: a reconnect's new session starts anew, the old one keeps
  /// its own while its frozen picture is on show.
  final _termFiles = <Object, TermFiles>{};

  /// Who gets and opens them, by record key: a get goes on over a reconnect.
  final _fileOpeners = <String, FileOpener>{};

  /// The files on the screen of [sid]; null when it is no text terminal, or nobody can be asked.
  TermFiles? termFilesOf(Object sid) => _termFiles[sid];

  FileOpener? fileOpenerOf(Object sid) {
    final api = _filesApi, r = _recordOfSid(sid) ?? _recordOfLastSid(sid);
    if (api == null || r == null || !isPtyTerm(r.app)) return null;
    final (id, app, key) = (r.id, r.app, r.key);
    TermFiles? files() => _termFiles[_records[key]?.sid];
    return _fileOpeners[key] ??= FileOpener(
        api: api,
        device: id,
        meant: (written) async => files()?.meant(written),
        list: () => files()?.askNow() ?? api.list(id, app),
        askOver: _askOver,
        opens: () => id == data.deviceId() ? false : files()?.opens,
        beside: (source) => _besideOf(api, id, app, source),
        linkOf: (source) => linkTarget(id, app, source),
        openApp: (app, name) {
          if (currentKey == key && !overview && !logs && !(phoneForm && !phoneInSession)) {
            unawaited(openOrSwitch(id, app, name));
            return null;
          }
          final told = uiMNow.msOpenedWith(deviceName(id), appNameOf(id, app, name));
          say(told);
          return told;
        },
        tell: say,
        deviceName: deviceName(id),
        term: app,
        ended: copiesChanged,
        previews: caps.systemOpen,
        liveOf: _liveOf(id));
  }

  /// Counts how often the files of other devices that are kept here (`files/from/` in [data]) may have changed, as far as
  /// this app knows: who shows them reads them again.
  final copies = ValueNotifier(0);

  void copiesChanged() {
    if (!_disposed) copies.value++;
  }

  int _askOver() => prefs.askOverMb * 1024 * 1024;

  /// Opens the document [addr] of [device] as the list of its documents does (live documents step 3 spec §11.4): another
  /// computer keeps it now. False: nobody there can be asked from here.
  bool _openLiveDoc(BuildContext context, String device, String addr) {
    final at = docPlaceOf(addr);
    final opener = at == null ? null : fileOpenerFor(device, at.term);
    if (at == null || opener == null) return false;
    openTarget(context, FileTarget(TermFile(addr: addr, path: at.path), at.path, inFolder: true), opener, phone: true);
    return true;
  }

  /// Who follows the files of [device] while they are shown: the hub of a phone or tablet. A computer has the system show
  /// them (null).
  LiveSource Function(TermFile f)? _liveOf(String device) {
    final h = hub;
    return h == null || caps.hasService ? null : (f) => HubLive(h, device, f.addr);
  }

  /// The card and outline of the file [source] of session [term] of [device]; null: it can have none.
  Beside? _besideOf(FilesApi api, String device, String term, String source) {
    final h = hub;
    if (h == null || !canHaveCompanions(source)) return null;
    return SessionBeside(api: api, hub: h, device: device, term: term, source: source, askOver: _askOver, ended: copiesChanged);
  }

  /// Who gets and opens the files of a session by device and session (the phone's lists), open or not: they know no
  /// writing on a screen, and live as long as the app.
  final _listedOpeners = <String, FileOpener>{};

  /// The opener of session [term] of [device], for a list of its files; null when nobody can be asked.
  FileOpener? fileOpenerFor(String device, String term) {
    final api = _filesApi;
    if (api == null || !isPtyTerm(term)) return null;
    // Those of sessions that are gone, when nothing is on its way in them; a device that is not listed may only be out of reach.
    _listedOpeners.removeWhere((key, o) {
      if (key == '$device/$term' || o.fetching) return false;
      final at = key.indexOf('/');
      final rows = hub?.termLists[key.substring(0, at)]?.terms;
      if (rows == null || rows.any((r) => r.id == key.substring(at + 1) && !r.dead)) return false;
      o.dispose();
      return true;
    });
    bool? opens;
    return _listedOpeners['$device/$term'] ??= FileOpener(
        api: api,
        device: device,
        meant: (_) async => null,
        list: () async {
          final l = await api.list(device, term);
          opens = l?.opens ?? opens;
          return l;
        },
        askOver: _askOver,
        opens: () => device == data.deviceId() ? false : opens,
        beside: (source) => _besideOf(api, device, term, source),
        linkOf: (source) => linkTarget(device, term, source),
        // Who closes the list stops its opener.
        openApp: (app, name) {
          unawaited(openOrSwitch(device, app, name));
          return null;
        },
        tell: say,
        deviceName: deviceName(device),
        term: term,
        ended: copiesChanged,
        previews: caps.systemOpen,
        liveOf: _liveOf(device));
  }

  /// Each open text terminal has its files, asked for while it can be seen; those of sessions that went go too.
  void _syncTermFiles() {
    final api = _filesApi, tp = termPort;
    if (api == null || tp == null) return;
    _fileOpeners.removeWhere((key, o) {
      if (_records.containsKey(key)) return false;
      o.dispose();
      return true;
    });
    _termFiles.removeWhere((sid, f) {
      if (remote.containsKey(sid) && identical(tp.model(sid), f.model)) return false;
      f.dispose();
      return true;
    });
    for (final sid in remote.keys.toList()) {
      final r = _recordOfSid(sid), model = tp.model(sid);
      if (r != null && model != null && isPtyTerm(r.app)) {
        _termFiles[sid] ??= TermFiles(model: model, ask: () => api.list(r.id, r.app));
      }
      _termFiles[sid]?.active =
          r != null && r.phase == Phase.live && !backgrounded && tierOf(r.key) != CellTier.hidden;
    }
  }

  /// [rs]'s current pane, when it is a terminal session.
  TermPane? termPaneOf(RemoteSession rs) {
    final tp = termPort, w = rs.currentWindow;
    if (tp == null || w == null || !tp.owns(rs.sid)) return null;
    return tp.pane(rs.sid, w);
  }

  /// My app profiles (`apps.json` in `shared/`) and the built-in ones; swapped by [relocate].
  late AppProfileStore profiles;

  /// The built-in and my state rule packs (`shared/state_rules/`); swapped by [relocate].
  StateRulesLibrary stateRules;
  final String? _builtinStateRules;
  final void Function(String line) _log;
  final Map<Object, List<int>> _sentHidden = {};
  final Map<Object, bool> _detachedComposeSent = {};
  final Map<Object, int> _loggedHidden = {};

  /// Clipboard entries and transfers of every session.
  final ResourcesState resources;

  /// Favourites and projects, loaded from `projects.json` in `shared/`.
  late Workspace workspace;

  /// The double-click interval the runner reported (`init`), for counting clicks (R14).
  final Duration doubleClick;
  StreamSubscription<SessionEvent>? _portSub, _termSub;

  /// Embedded sessions by hub sid.
  final Map<Object, RemoteSession> remote = {};

  /// Voice keys that go somewhere other than a session's composer (a phone card's reply). A key in here has its
  /// own [VoiceSend] (and [voiceEdits] for the tidy's 编辑) and its own tidy, with no session behind it. Empty on
  /// the Pad and the Mac: every path is then the session's.
  final Map<Object, VoiceSend> voiceSends = {};
  final Map<Object, void Function(String text, VoiceAi? ai)> voiceEdits = {};

  /// Voice keys whose words never go to the AI tidy (the phone's assistant keeps notes as they were said).
  final Set<Object> voiceNoTidy = {};

  /// Takes [key] out of [voiceSends] and [voiceEdits] and ends its tidy. With [only], nothing happens unless that is
  /// still the send installed under [key] (a page that took the key over keeps it).
  /// The original a tidy of [key] was still waiting with comes back, for the caller to keep (voice-keep).
  String? removeVoiceSend(Object key, {VoiceSend? only}) {
    if (only != null && !identical(voiceSends[key], only)) return null;
    voiceSends.remove(key);
    voiceEdits.remove(key);
    return remote.containsKey(key) ? null : _endTidy(key);
  }

  // 长语音先让 AI 整理: one per session, keyed by sid like [remote]; a reconnect's swap moves it ([_dropOld]).
  final Map<Object, VoiceTidy> _tidies = {};

  late final _tidyHeld = TidyHeld(() => '${data.localDir}/tidy-held');

  /// [sid]'s tidy, made on first use. One asked for a session that is gone (a last build of its layer) is not
  /// kept: it could never begin, and nothing would end it.
  VoiceTidy tidyOf(Object sid) {
    final t = _tidies[sid];
    if (t != null) return t;
    final made = _makeTidy(sid);
    if (!_disposed && (remote.containsKey(sid) || voiceSends.containsKey(sid))) _tidies[sid] = made;
    return made;
  }

  String? _keyOfSid(Object sid) {
    for (final r in _records.values) {
      if (r.sid == sid || r.lastSid == sid) return r.key;
    }
    return null;
  }

  // A tidy of a session that is not on show tells the top bar (its card is not seen).
  void _tidyAside(Object sid, String what) {
    final rs = remote[sid];
    if (rs == null || identical(rs, currentRemote)) return;
    hint = uiMNow.msAppSays(rs.appName, what);
    notifyListeners();
  }

  /// How long a done tidy's send waits for a click on 编辑.
  @visibleForTesting
  Duration tidySettle = const Duration(milliseconds: 1500);

  /// How long a burst of the AI's words takes to come out; zero: at once.
  @visibleForTesting
  Duration tidyRevealMax = const Duration(milliseconds: 600);

  VoiceTidy _makeTidy(Object sid) => VoiceTidy(
        sid: sid,
        settle: tidySettle,
        revealMax: tidyRevealMax,
        endpoint: () => llm,
        api: llmApi,
        // A session's key keeps its secure-field check even when a phone page sends for it (the reply bar); a key
        // with no session behind it (a card, the assistant) has none.
        allowed: (s) =>
            prefs.voiceAiTidy &&
            llm.configured &&
            !voiceNoTidy.contains(s) &&
            (remote.containsKey(s) ? !remote[s]!.secureFocus : voiceSends.containsKey(s)),
        think: () => prefs.voiceAiThink,
        mode: (s) {
          for (final r in _records.values) {
            if (r.sid == s || r.lastSid == s) {
              return prefs.voiceTidyMode[tidyModeKey(r.app, r.id)] ?? defaultTidyMode(r.app, r.appName);
            }
          }
          return TidyMode.prompt;
        },
        setMode: (s, m) {
          for (final r in _records.values) {
            if (r.sid == s || r.lastSid == s) {
              prefs.voiceTidyMode[tidyModeKey(r.app, r.id)] = m;
              _save();
              notifyListeners();
              return;
            }
          }
        },
        learn: (s, items) {
          if (remote[s]?.secureFocus ?? true) return;
          unawaited(_learnItems(items));
        },
        // The rules as they are now, not as they were when the tidy was made (spec D9).
        fromVocabulary: (heard, observed) => voiceRules.fromVocabulary(heard, observed),
        send: (s, text, voice) {
          final rs = remote[s], p = portOf(s);
          // The app locked: nothing goes, not even to a key's own destination; the words wait in the draft.
          final vs = _appLocked ? null : voiceSends[s];
          if (vs != null) return vs(text, voice);
          // A card's own key with no session behind it: into its editor instead, so the words are not lost.
          if (_appLocked && rs == null) voiceEdits[s]?.call(text, voice.ai);
          if (rs == null || p == null || _appLocked) {
            if (rs != null) {
              unawaited(rs.composer.keep(text, said: true));
              if (voice.ai != null) {
                rs.composer.pendingAi = voice.ai;
              } else if (voice.heard != null) {
                // Sent from the panel later, it still learns (D8); not from a password field (D7).
                rs.composer.pendingHeard = rs.secureFocus ? null : voice.heard;
              }
            }
            return voiceBlocked;
          }
          final hint = sendVoice(state: this, session: rs, port: p, text: text, voice: voice);
          if (hint == null && voice.ai != null) _tidyAside(s, uiMNow.msTidiedSent);
          if (hint == voiceWithAttachments) _tidyAside(s, voiceWithAttachments);
          return hint;
        },
        edit: (s, text, ai) {
          final ve = voiceEdits[s];
          if (ve != null) {
            ve(text, ai);
            return;
          }
          final c = remote[s]?.composer;
          if (c == null) return;
          // The AI's text over the original: one ⌘Z gives the original back (§8.2) — the fixed words, as 还原
          // does, not the heard ones [VoiceAi.original] keeps for learning (spec D6).
          unawaited(c.keep(text, undo: ai == null ? null : (tidyIfAny(s)?.original ?? ai.original), said: true));
          if (ai != null) {
            c.pendingAi = ai;
          } else if (tidyIfAny(s) case final t?) {
            c.pendingHeard = VoiceHeard(heard: t.heard, fixed: text); // the fixed words, without the AI (D8)
          }
          c.open = true;
          if (ai != null) _tidyAside(s, uiMNow.msTidiedKept);
        },
        keep: (s, text) {
          final c = remote[s]?.composer;
          if (c != null) unawaited(c.keep(text, said: true));
        },
        log: (l) => _log('rapp: $l'),
        held: (s, original) {
          final k = _keyOfSid(s);
          if (k != null) _tidyHeld.set(k, original);
        },
      );

  /// [sid]'s tidy if one was made.
  VoiceTidy? tidyIfAny(Object sid) => _tidies[sid];

  // The session [sid] goes for good: its tidy stops and hands back the original it was waiting with,
  // for the caller to keep where the session's text goes (review 2026-11-20 #1, #2).
  String? _endTidy(Object sid) {
    final t = _tidies.remove(sid);
    if (t == null) return null;
    final original = t.end();
    t.dispose();
    return original;
  }

  // [text] (if any) into the draft of [sid], a session that stays.
  void _keepIn(Object? sid, String? text) {
    final c = sid == null ? null : remote[sid]?.composer;
    if (text != null && c != null) unawaited(c.keep(text, said: true));
  }

  // ---- voice-keep (SF-261212-07): what was said is never lost to the link, a reconnect, a switch or a restart ----

  /// The record key each sid was opened for, kept after a reconnect's swap took the sid off its record: the release
  /// of a hold that began on the old sid (a hotkey's, from native) still finds the hold.
  final _sidKeys = <Object, String>{};

  /// What stays the same for [sid]'s session over a reconnect's new sid: its record's key; [sid] itself when no record
  /// had it. Widgets that hold a hold to talk are keyed by it, so a reconnect never remounts them.
  Object stageKeyOf(Object sid) => _keyOfSid(sid) ?? _sidKeys[sid] ?? sid;

  /// [a] and [b] are the same session, maybe either side of a reconnect.
  bool sameSession(Object a, Object b) => a == b || stageKeyOf(a) == stageKeyOf(b);

  /// [sid]'s link is down: its record is frozen under the offline bar, or disconnected.
  bool linkDown(Object sid) {
    final key = stageKeyOf(sid);
    final r = key is String ? _records[key] : null;
    return r != null && (r.frozen || r.phase == Phase.disconnected);
  }

  /// Words that were said and did not go, for the session [key] (`<device>/<app>`): into the writing panel of what its
  /// stage shows, which opens; they stay there until sent or cleared. With no session of it open they wait in its
  /// draft, and come back into the panel when it next opens. Off the stage, the hint says where they went. Later, in
  /// a microtask: it is often called while a widget is being taken away, when nothing may rebuild.
  void keepSaid(String key, String text) {
    final t = text.trim();
    if (t.isEmpty || _disposed) return;
    scheduleMicrotask(() {
      if (_disposed) return;
      _voiceHeld.set(key, null); // in the draft now: not again from the backup
      final r = _records[key];
      final rs = r == null ? null : _stageRemote(r);
      if (rs != null) {
        unawaited(rs.composer.keep(t, said: true));
        rs.composer.open = true;
        if (identical(r, currentRecord)) return;
        hint = uiMNow.msSaidKept(r!.appName);
      } else {
        unawaited(recorder.keepSaid(key, t));
        hint = r == null ? uiMNow.msSaidKeptEnded : uiMNow.msSaidKept(r.appName);
      }
      notifyListeners();
    });
  }

  /// Where the words of a hold on [sid] go if the hold cannot hand them on, taken at the press: the draft of its
  /// session, whatever sid that has by the time they come ([keepSaid]). Null: no record has [sid].
  void Function(String text)? voiceKeeper(Object sid) {
    final key = stageKeyOf(sid);
    if (key is! String || !_records.containsKey(key)) return null;
    return (t) => keepSaid(key, t);
  }

  /// What is said is on disk while it is said (`local/voice-held/`): the app quit in the middle of a sentence finds it
  /// in the panel on the session's next open. Never words said into a password field.
  late final _voiceHeld = TidyHeld(() => '${data.localDir}/voice-held');

  /// The backup of a hold on [sid], taken at the press; null: no record has [sid].
  void Function(String? text)? voiceBackup(Object sid) {
    final key = stageKeyOf(sid);
    if (key is! String || !_records.containsKey(key)) return null;
    return (t) {
      if (_disposed) return;
      final r = _records[key];
      final rs = r == null ? null : _stageRemote(r);
      if (t != null && (rs?.secureFocus ?? false)) return;
      _voiceHeld.set(key, t);
    };
  }

  /// [rs]'s writing panel is in use: open, holding text or rows that did not go, or a hold to talk is on for it.
  bool _panelInUse(SessionRecord r, RemoteSession rs) {
    final c = rs.composer;
    if (c.open || c.draft.isNotEmpty || c.failed.isNotEmpty || c.inFlight != null) return true;
    return voice != null && voice!.phase != VoicePhase.idle && identical(r, currentRecord);
  }

  /// Embedded sessions by `id/app`, in the order they were first opened. A record outlives its
  /// link: a disconnected one stays here, with its last frame, until the user ends it.
  final Map<String, SessionRecord> _records = {};
  final Map<String, List<RemoteDisplay>> _desktopDisplays = {};
  final Map<String, Set<String>> _hintedScreens = {};
  final Map<SessionRecord, Future<AppList>> _displayRequests = {};
  Timer? _desktopTimer;
  int _seq = 0;
  // Hub closed first: waiting up to 1 s for the runner's reason.
  final Map<Object, _Waiting> _waiting = {};
  // Sids closed on the hub without ever being shown; their hub `closed` is ignored.
  final Set<Object> _quiet = {};
  // Keys ended by 「全部结束」 whose end comes later: their 「已结束」 would hide the summary (K13).
  final Set<String> _batchEnded = {};
  // The current start of each hub sid. The hub counts sids from 1 again after a restart, so global
  // resources tell sessions apart by start, never by sid (S6-4b): port events are translated here
  // on the way in, and port calls get the hub sid back ([_hubSid]).
  final Map<Object, _Start> _starts = {};

  Object? _startOf(Object? sid) => sid == null ? null : _starts[sid];
  static Object _hubSid(Object start) => start is _Start ? start.sid : start;

  bool get embeds => port != null;

  SessionRecord? recordFor(String key) => _records[key];
  SessionRecord? get currentRecord => currentKey == null ? null : _records[currentKey];
  bool get currentDisconnected => currentRecord?.phase == Phase.disconnected;

  /// The current record is reconnecting: its stage still shows the old session's last frame.
  bool get currentReconnecting => currentRecord?.lastSid != null && !currentDisconnected;

  /// What the stage shows of [r]: the last picture while it reconnects, else its own session.
  RemoteSession? _stageRemote(SessionRecord r) {
    final sid = r.lastSid ?? r.sid;
    return sid == null ? null : remote[sid];
  }

  RemoteSession? get currentRemote {
    final r = currentRecord;
    return r == null ? null : _stageRemote(r);
  }

  /// What the stage shows of the record [r] (a layout cell's session needs not be the current one).
  RemoteSession? remoteOfRecord(SessionRecord r) => _stageRemote(r);

  SessionRecord? _recordOfSid(Object sid) {
    for (final r in _records.values) {
      if (r.sid == sid) return r;
    }
    return null;
  }

  SessionRecord? _recordOfLastSid(Object sid) {
    for (final r in _records.values) {
      if (r.lastSid == sid) return r;
    }
    return null;
  }

  /// Whether the runner or the hub may hear of [sid] (R12).
  /// Fails closed: a sid no record claims, or one it only keeps for its last frame, is not heard.
  /// The old session of a move is still live: it is the one on the stage until the swap.
  bool _liveSid(Object sid) {
    final r = _recordOfSid(sid);
    if (r != null) return r.phase == Phase.live;
    final m = _recordOfLastSid(sid);
    return m != null && m.phase == Phase.live && _reroutes.containsKey(m);
  }

  bool _hubHas(Object sid) => hub != null && hub!.sessions.any((s) => s.sid == sid);

  /// Whether [r] is live and the hub still has its session: the only case that talks to either.
  bool _reachable(SessionRecord r) => r.phase == Phase.live && r.sid != null && _hubHas(r.sid!);

  /// Bytes per second over all live embedded sessions (R24).
  int get totalBytesPerSecond {
    var n = 0;
    for (final r in _records.values) {
      if (r.phase == Phase.live && r.sid != null) n += remote[r.sid]?.bytesPerSecond ?? 0;
    }
    return n;
  }

  int get disconnectedCount => _records.values.where((r) => r.phase == Phase.disconnected).length;

  PanelTab? panel;
  Corner? corner;
  String? _lastKey;
  Grouping grouping = Grouping.device;

  /// The side panel's 会话 shows 盘点 instead of a [grouping] (not saved, as the grouping is not).
  bool inventory = false;
  String? currentKey;
  String _hint = '';

  // ---- back / forward (session overhaul step 4, plan 2026-12-04-rapp-session-history) ----

  /// The sessions viewed here, oldest first, each once; [_historyAt] is where back / forward stand. This device's
  /// own, for this run: not synced, not saved.
  final List<String> _history = [];
  int _historyAt = -1;

  /// The sessions viewed here, newest first, each once, whichever way they became current (back / forward too):
  /// what 最近 lists.
  final List<String> _recent = [];

  /// Set while back / forward moves: that move is not a new view for the history.
  bool _historyMoving = false;

  /// How many sessions the history keeps.
  static const historyMax = 50;

  /// How many sessions the top bar list's 最近 shows.
  static const recentShown = 5;

  /// [k] became the current session (every way there is ends up in [notifyListeners]): it is the newest view. A new
  /// view after going back drops what was ahead, as a browser does.
  void _noteViewed(String? k) {
    if (k == null) return;
    cardMemory.noteViewed(k, _now().millisecondsSinceEpoch);
    _recent
      ..remove(k)
      ..insert(0, k);
    if (_recent.length > historyMax) _recent.removeLast();
    if (_historyMoving) return;
    if (_historyAt >= 0 && _history[_historyAt] == k) return;
    _history.removeRange(_historyAt + 1, _history.length);
    _history.remove(k);
    _history.add(k);
    if (_history.length > historyMax) _history.removeAt(0);
    _historyAt = _history.length - 1;
  }

  /// A viewed session back / forward can go to: still open, not the current one.
  bool _canRevisit(String k) => k != currentKey && entryOfKey(k) != null;

  /// The history index back ([d] = -1) or forward (1) goes to; null when there is none (closed ones are skipped).
  int? _historyTarget(int d) {
    for (var i = _historyAt + d; i >= 0 && i < _history.length; i += d) {
      if (_canRevisit(_history[i])) return i;
    }
    return null;
  }

  bool get canGoBack => _historyTarget(-1) != null;
  bool get canGoForward => _historyTarget(1) != null;

  /// 后退 (`<`, ⌃⌘[): the session viewed before this one that is still open.
  void goBack() => _goHistory(-1);

  /// 前进 (`>`, ⌃⌘]): the one viewed after it, once back was used.
  void goForward() => _goHistory(1);

  /// Goes to the history's next open session in direction [d], as the session list would: in a layout its cell takes
  /// the focus, or it is peeked at, and the scope stays (a layout mixes projects); else the scope goes where it
  /// belongs first ([openOutside]: nothing when it is in the scope already).
  void _goHistory(int d) {
    final i = _historyTarget(d);
    if (i == null) return;
    final k = _history[i];
    _historyAt = i;
    _historyMoving = true;
    try {
      if (_layout.loaded != null) {
        select(k);
      } else {
        openOutside(k);
      }
    } finally {
      _historyMoving = false;
    }
  }

  /// The top bar list's 最近: the sessions viewed last that are still open, newest first, not the current one; at
  /// most [recentShown].
  List<String> get recentKeys => [
        for (final k in _recent)
          if (_canRevisit(k)) k,
      ].take(recentShown).toList();

  /// The top bar's line about what just happened; '' when there is nothing to say.
  String get hint => _hint;

  /// Every line the hint showed this run, newest first, at most [hintHistoryMax]. Setting the
  /// line it already shows adds nothing; a line that only appends to the shown one (`a；b`)
  /// replaces its record; the same line after a clear is a new record.
  set hint(String v) {
    final was = _hint;
    _hint = v;
    if (v.isEmpty || v == was) return;
    if (was.isNotEmpty && v.startsWith(hintJoin(was, '')) && hintHistory.firstOrNull?.text == was) {
      hintHistory[0] = HintRecord(v, hintHistory[0].at);
      return;
    }
    _queue(HintRecord(v, _now()));
  }

  /// Puts [words] on the hint line now.
  void say(String words) {
    hint = words;
    notifyListeners();
  }

  void _queue(HintRecord r) {
    hintHistory.insert(0, r);
    if (hintHistory.length > hintHistoryMax) hintHistory.removeLast();
  }

  static const hintHistoryMax = 50;

  /// The center service this app follows; null when it is not wired in.
  final StateSync? stateSync;

  /// Whether the queue and the needs follow the service: connected, or reconnecting (a refresh) with the last
  /// snapshot still in hand, so coming back to the foreground does not flip them to the local view and back.
  bool get _fromService {
    final sync = stateSync;
    if (sync == null) return false;
    return sync.status == StateStatus.connected || (sync.status == StateStatus.connecting && sync.hasSnapshot);
  }

  /// [v] when it is a non-empty string, else null: a blank title is no title.
  static String? _text(Object? v) => v is String && v.isNotEmpty ? v : null;

  int _outageSeen = 0;

  /// The center service was connected at the last change (a new connection refreshes the canvases' summaries).
  bool _stateWasConnected = false;

  void _onStateSync() {
    final sync = stateSync!;
    _feedServices();
    final connected = sync.status == StateStatus.connected;
    if (connected && !_stateWasConnected) _refreshCanvases();
    _stateWasConnected = connected;
    if (sync.status == StateStatus.unreachable && sync.outage > _outageSeen) {
      _outageSeen = sync.outage;
      _queue(HintRecord(uiMNow.msCenterUnreachable, _now()));
    }
    _markPushedRows(sync);
    _checkCenterSize(sync.centerSize);
    _renamed();
    notifyListeners();
  }

  void _onNames() {
    _renamed(always: true);
    notifyListeners();
  }

  /// A device's name may have changed (the center's names, or the state service's): the cards, the tray and Dock
  /// menus and the top bar read [SessionEntry.device], so the entries that name a device otherwise than [deviceName]
  /// now are made again (SF-261212-18). Nothing when every one still matches, unless [always] (the names changed: a
  /// card open elsewhere names that device too).
  void _renamed({bool always = false}) {
    var pending = false;
    for (final e in _pending.entries.toList()) {
      final n = deviceName(e.value.id);
      if (e.value.device != n) {
        _pending[e.key] = e.value.withDevice(n);
        pending = true;
      }
    }
    if (always || pending || _entries.any((e) => e.device != deviceName(e.id))) _remap();
  }

  /// The size lines crossed and already told (sync spec §7.10: once per line crossed, kept across starts).
  Set<String>? _sizeTold;

  void _checkCenterSize(Map<String, int> size) {
    if (size.isEmpty) return;
    final file = File('${data.localDir}/center-size-told.json');
    var told = _sizeTold;
    if (told == null) {
      try {
        final j = jsonDecode(file.readAsStringSync());
        told = j is List ? {for (final e in j) if (e is String) e} : <String>{};
      } catch (_) {
        told = <String>{};
      }
    }
    final over = sizeOver(size);
    final fresh = over.difference(told);
    final next = told.intersection(over).union(over);
    if (fresh.isNotEmpty) {
      final total = size.values.fold(0, (a, b) => a + b);
      _queue(HintRecord(uiMNow.msCenterBig(bytesText(total)), _now()));
    }
    if (next.length != told.length || fresh.isNotEmpty) {
      try {
        file.writeAsStringSync(jsonEncode(next.toList()..sort()));
      } catch (_) {}
    }
    _sizeTold = next;
  }

  /// Whether the center service feeds the queue and the needs (the phone home reads it to pick its rows).
  bool get needsFromService => _fromService;

  /// The text terminal on show, or null: a GUI app session, no session, or a window nobody can see.
  SessionEntry? get _shownTerm {
    final r = current;
    if ((phoneForm && !phoneInSession) || r == null || r.standby != null || !isTermApp(r.app) || !_mainVisible || backgrounded) return null;
    return r;
  }

  /// The terminal last told to the service as seen, so one change of [currentKey] sends once.
  String? _seenSent;

  /// Tells the service the shown terminal was looked at; the one place every way of switching ends up in.
  void _markCurrentSeen({bool again = false}) {
    final sync = stateSync;
    if (sync == null) return;
    // Called on every notify: the session is only looked up when there is something to mark.
    final key = currentKey;
    if (key == null) {
      _seenSent = null;
      return;
    }
    if (!again && _seenSent == key) return;
    final r = _shownTerm;
    if (r == null) {
      final c = current;
      if (c == null || !isTermApp(c.app)) _seenSent = null;
      return;
    }
    if (!again && _seenSent == r.key) return;
    _seenSent = r.key;
    sync.markSeen(r.id, r.app);
  }

  /// Queue rows (by `eid`) already looked at because their terminal was on show.
  final Set<String> _rowsMarked = {};

  /// A pushed row for the terminal on show is marked seen at once, once per row. A `seen` or `session`
  /// push brings no new row, so it never comes back here as a mark.
  void _markPushedRows(StateSync sync) {
    final live = <String>{};
    final r = _shownTerm;
    var mark = false;
    for (final row in sync.rows) {
      final eid = row['eid'];
      if (eid is! String) continue;
      live.add(eid);
      if (r == null || _rowsMarked.contains(eid) || row['session'] != r.app) continue;
      final fp = row['fp'], rawId = row['id'];
      final id = rawId is String ? rawId : (fp is String ? sync.idOf(fp) : null);
      if (id != r.id) continue;
      _rowsMarked.add(eid);
      mark = true;
    }
    // However many new rows it has, the shown terminal is marked once.
    if (mark) sync.markSeen(r!.id, r.app);
    _rowsMarked.retainAll(live);
  }

  /// What the queue shows, newest first: [hintHistory] alone, or, while the service is connected, the app's own
  /// lines plus the service's program rows. The app's inferred rows whose state it reported come back from the
  /// service, so they step aside too; one that was not reported (an unsure block, no fingerprint) stays.
  /// A folded device's lines are not shown (SF-261212-11); opened again, they are.
  List<HintRecord> get queueRows {
    bool shown(HintRecord r) => r.device == null || !deviceFolded(r.device!);
    if (!_fromService) return [...hintHistory.where(shown)];
    final all = [
      ...hintHistory.where((r) => shown(r) && !r.term && _reportedRow[r] != true),
      ...stateSync!.rows.map(_serviceRow).whereType<HintRecord>(),
    ]..sort((a, b) => b.at.compareTo(a.at));
    return all.take(hintHistoryMax).toList();
  }

  HintRecord? _serviceRow(Map<String, Object?> row) {
    final sync = stateSync!;
    final fp = row['fp'];
    final rawId = row['id'];
    final id = rawId is String ? rawId : (fp is String ? sync.idOf(fp) : null);
    if (id != null && deviceFolded(id)) return null;
    final reported = '${row['device'] ?? ''}';
    // The center's name, then a saved device's, then the one the outbox reported, then the id.
    final name = id == null ? reported : _deviceNameOr(id, reported);
    final at = row['at'];
    final when = DateTime.fromMillisecondsSinceEpoch((at is num ? at : 0).toInt() * 1000);
    final eid = row['eid'] is String ? row['eid'] as String : null;
    switch (row['t']) {
      case 'state':
        final ps = termPs(row);
        if (ps == null) return null;
        final known = id != null && (hub?.hosts.any((h) => h.id == id) ?? false);
        final session = row['session'];
        if (row['src'] == 'app') {
          // A GUI client's state, inferred by some app from its screen.
          final title = _text(row['name']) ?? (session is String ? session : '');
          return HintRecord(uiMNow.msAtSays(title, name, programWord(ps)), when,
              device: known ? id : null,
              app: known && session is String ? session : null,
              title: title,
              lamp: programLamp(ps),
              inferred: true,
              eid: eid);
        }
        final nm = _text(row['title']) ?? _text(row['name']);
        final host = row['host'];
        final title = termDisplayName(nm is String ? nm : '', host is String ? host : null);
        return HintRecord(uiMNow.msAtSays(title, name, programWord(ps)), when,
            device: known ? id : null,
            app: known && session is String ? session : null,
            title: title,
            lamp: programLamp(ps),
            eid: eid);
      case 'gap':
        return HintRecord(uiMNow.msStateGap(name), when, eid: eid);
      default:
        return null;
    }
  }

  /// Why a queued line about [termId] on [device] cannot be followed, in the word the list shows; null when it can.
  String? offlineWord(String device, String termId) {
    if (queuedDeviceOffline(device)) return deviceOfflineWord;
    if (_records['$device/$termId']?.phase == Phase.disconnected) return uiMNow.msDisconnected;
    return null;
  }

  /// [offlineWord]'s 设备离线: the device of a queued line is offline. Judge by this, not by the words (i18n spec §1.4 D5).
  bool queuedDeviceOffline(String device) => _offlineSince.containsKey(device) || probes[device]?.lamp == Lamp.offline;

  /// Whether a service row is one the person has not looked at yet.
  bool queuedFresh(HintRecord r) {
    final eid = r.eid;
    final sync = stateSync;
    if (eid == null || sync == null) return false;
    for (final row in sync.rows) {
      if (row['eid'] == eid) return sync.fresh(row);
    }
    return false;
  }

  /// The status queue: every line the hint showed this run and every program status change, newest first,
  /// at most [hintHistoryMax].
  final List<HintRecord> hintHistory = [];

  /// The last program status seen per text terminal (`device\nterm`): its state, and the question while blocked.
  final Map<String, (String, int)> _psSeen = {};

  /// Devices whose terminal list was read once: what that first list says is the starting point, not news.
  final Set<String> _psDevices = {};

  /// Queues each change of a text terminal's program status: a new state, or a new ask. A progress number alone
  /// is not a change. A dropped device's list is stale and is skipped.
  void _trackPrograms() {
    final lists = hub?.termLists;
    if (lists == null) return;
    for (final e in lists.entries) {
      final device = e.key;
      if (_offlineSince.containsKey(device)) continue;
      final first = _psDevices.add(device);
      final live = <String>{};
      for (final r in e.value.terms) {
        final ps = r.ps;
        final k = '$device\n${r.id}';
        if (r.dead || ps == null) continue;
        live.add(k);
        final now = (ps.state, ps.state == 'blocked' ? ps.question : 0);
        final was = _psSeen[k];
        _psSeen[k] = now;
        if (first || was == now) continue;
        final title = termDisplayName(r.shown, r.host);
        if (_fromService) continue;
        _queue(HintRecord(uiMNow.msAtSays(title, deviceName(device), programWord(ps)), _now(),
            device: device, app: r.id, title: title, lamp: programLamp(ps), term: true));
      }
      _psSeen.removeWhere((k, _) => k.startsWith('$device\n') && !live.contains(k));
    }
  }

  /// A tap on a queued line about a session: that session, opened if it is not, and the list closes.
  void goToQueued(HintRecord r) {
    if (!r.goes || offlineWord(r.device!, r.app!) != null) return;
    corner = null;
    openOrSwitch(r.device!, r.app!, r.title ?? r.app!, tagCurrentProject: false);
    notifyListeners();
  }

  /// A tap on a 需要你 row: a blocked terminal opens (or comes up), a dropped session comes on stage
  /// (its reconnect is there), a dropped device shows its panel.
  void goToNeed(NeedItem n) {
    if (n.greyWord != null) return;
    switch (n.kind) {
      case NeedKind.terminal || NeedKind.modelTier || NeedKind.modelStop:
        // A tier reminder looked at is told: not raised again for that model on that terminal.
        if (n.kind == NeedKind.modelTier) _toldModelTier(n.sit);
        if (!hubUsable) return;
        corner = null;
        _enterScopeOf(tagsOfNeed(n)!, '${n.device}/${n.target}');
        openOrSwitch(n.device!, n.target, n.title!);
        notifyListeners();
      case NeedKind.session:
        corner = null;
        _enterScopeOf(tagsOfNeed(n)!, n.target);
        select(n.target);
      case NeedKind.app:
        corner = null;
        _enterScopeOf(tagsOfNeed(n)!, n.target);
        if (_records.containsKey(n.target) || n.device == null) {
          select(n.target);
        } else {
          // Another app's report: this one has no record of it, so it opens here.
          openOrSwitch(n.device!, n.target.substring(n.target.indexOf('/') + 1), n.title!);
          notifyListeners();
        }
      case NeedKind.device:
        showDevice(n.target);
      case NeedKind.keptStop:
        // Opened by a person again: its device starts counting over (kept-restart spec §5).
        corner = null;
        notifyListeners();
        if (n.device != null) unawaited(restoreSaved(n.device!, [TermStopped(n.target, '').key]));
      case NeedKind.pairedNew:
        showLocal();
      case NeedKind.hostSuggest || NeedKind.hostCron:
        // 「设置 Host ›」 and the Host's settings need a screen to open on: the row's own buttons do that (needs_you.dart).
        corner = null;
        notifyListeners();
      case NeedKind.component:
        // The 组件 page needs a screen to open on: the row's own button does that (needs_you.dart).
        corner = null;
        notifyListeners();
      case NeedKind.resource || NeedKind.aiUsage:
        // This machine has no device panel: its column on 全景 is where its 余力 is. An AI quota row may be shared by
        // several devices: their cards are on 全景 too.
        if (n.kind == NeedKind.aiUsage || n.device == localLoadId) {
          corner = null;
          _showOverview();
          notifyListeners();
        } else {
          showDevice(n.device!);
        }
    }
  }

  // ---- load (device-load §8) ----
  /// This machine's service (null on iOS and in tests that do not give one): its load and its id.
  final ServiceMonitor? monitor;

  /// This machine's device id while its service gives a load; null on iOS.
  String? get localLoadId => !caps.hasService ? null : monitor?.status?.id;

  /// The Hosts' profiles (Host profile spec §4.8): a computer asks its service (this machine without `device`), a phone
  /// or tablet its hub.
  late final HostProfiles hostProfiles = HostProfiles(_hostProfile);

  Future<Map<String, dynamic>> _hostProfile(String id, String? tag) async {
    if (caps.hasService) {
      final m = monitor;
      if (m == null) throw ServiceException('service not running');
      return m.hostProfile(avatar: tag, device: id == m.status?.id ? null : id);
    }
    final h = hub;
    if (h == null) throw HubException('rapp-hub is not running');
    return h.hostProfile(id, avatar: tag);
  }

  /// Device [id]'s Host settings: a computer asks its service (this machine without `device`), a phone or tablet its hub.
  /// A stale `host_set` and a `host_init` that stopped at a step come back as answers; other refusals are thrown.
  Future<Map<String, dynamic>> hostGet(String deviceId) => _hostAsk(deviceId, (m, dev) => m.hostGet(device: dev), (h) => h.hostGet(deviceId));
  Future<Map<String, dynamic>> hostSet(String deviceId, Map body) =>
      _hostAsk(deviceId, (m, dev) => m.hostSet(_body(body), device: dev), (h) => h.hostSet(deviceId, _body(body)));
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body) =>
      _hostAsk(deviceId, (m, dev) => m.hostInit(_body(body), device: dev), (h) => h.hostInit(deviceId, _body(body)));

  static Map<String, dynamic> _body(Map b) => b.cast<String, dynamic>();

  /// What `host_get` said about a device whose Host component is off (Host card spec §2), with the component's `rev`
  /// it was asked at: a new `rev` or a device that went away asks again. [failed]: when the ask failed (no answer
  /// either way), asked again [hostConfigRetry] after that.
  final Map<String, ({bool? has, bool old, int rev, DateTime? failed})> _hostConfig = {};
  final Map<String, int> _hostConfigAsk = {}; // device -> ticket of the `host_get` in flight

  /// How long a failed `host_get` stands before it is asked again (the menu has no Host row meanwhile).
  static const hostConfigRetry = Duration(seconds: 60);

  /// The device went away: what was asked about its Host is out of date, and an answer still on its way is dropped
  /// when it arrives.
  void _forgetHostConfig(String id) {
    _hostConfig.remove(id);
    _hostConfigAsk.remove(id);
  }

  /// How device [deviceId]'s Host is now; null while there is nothing to show (offline, no list yet, unsupported, or
  /// `host_get` not answered yet: it is asked once in the background and listeners are told).
  HostPresence? hostPresenceOf(String deviceId) {
    final local = _isLocalDevice(deviceId);
    final raw = local ? monitor?.components : hub?.components[deviceId];
    final online = local ? monitor?.running ?? false : !deviceOffline(deviceId);
    if (!online) _forgetHostConfig(deviceId);
    final host = raw == null ? null : ComponentItem.listFrom(raw).where((c) => c.id == 'host').firstOrNull;
    if (host == null) return null;
    final known = _hostConfig[deviceId];
    final failed = known?.failed;
    final fresh = known != null &&
        known.rev == host.rev &&
        (failed == null || _now().difference(failed) < hostConfigRetry);
    if (online && host.supported && !host.on && !fresh) _askHostConfig(deviceId, host.rev);
    final dir = host.config?['dir'];
    final row = hostRowOf(deviceId);
    return decideHostPresence(
      host: host,
      online: online,
      hasConfig: fresh ? known.has : null,
      oldService: fresh && known.old,
      configuredDir: dir is String && dir.isNotEmpty ? dir : null,
      hostRow: row,
      profileName: hostProfiles.profileOf(deviceId)?.name,
    );
  }

  void _askHostConfig(String deviceId, int rev) {
    if (_hostConfigAsk.containsKey(deviceId)) return;
    final ticket = _hostConfigAsk[deviceId] = ++_seq;
    unawaited(() async {
      ({bool? has, bool old, int rev, DateTime? failed}) answer;
      try {
        final got = await hostGet(deviceId);
        answer = (has: got['config'] != null, old: false, rev: rev, failed: null);
      } catch (e) {
        final s = '$e';
        final old = s == 'old version' || s.contains('unknown');
        // Any other failure says nothing either: kept as that for [hostConfigRetry], or until the next `rev` or
        // reconnect, so a rebuild does not ask again.
        answer = (has: null, old: old, rev: rev, failed: old ? null : _now());
      }
      if (_hostConfigAsk[deviceId] != ticket) return; // the device went away meanwhile
      _hostConfigAsk.remove(deviceId);
      if (_disposed) return;
      _hostConfig[deviceId] = answer;
      notifyListeners();
    }());
  }

  bool _isLocalDevice(String id) => caps.hasService && id == localLoadId;

  /// Device [deviceId]'s Host terminal: the first listed that is a Host's and not dead.
  TermRow? hostRowOf(String deviceId) {
    final rows = _isLocalDevice(deviceId) ? localTermRows(monitor?.localTerms) : _termListOf(deviceId)?.terms ?? const <TermRow>[];
    return rows.where((r) => r.hostAgent && !r.dead).firstOrNull;
  }

  /// Device [deviceId]'s components, for switching its Host: this machine's through its own service.
  ComponentsSource? hostComponentsOf(String deviceId) =>
      componentsSourceOf(this, _isLocalDevice(deviceId) ? null : deviceId);

  /// How long 唤醒 waits for the Host's terminal (host-card spec §3).
  static const hostWakeWait = Duration(seconds: 30);

  /// Why a Host did not come up, when its component says nothing.
  static String get hostWakeNoTerm => uiMNow.msHostNoTerm;

  final _waking = <String>{};

  /// Stops each wake still waiting (on dispose).
  final _wakeStops = <VoidCallback>{};

  /// 唤醒 (host-card spec §3): switches device [deviceId]'s Host component on, nothing else changed, then waits up to
  /// [hostWakeWait] for its terminal and jumps to its card; else says why not. A second tap meanwhile does nothing.
  Future<void> wakeHost(String deviceId) async {
    if (!_waking.add(deviceId)) return;
    try {
      final name = hostPresenceOf(deviceId)?.name ?? 'Host';
      final src = hostComponentsOf(deviceId);
      if (src == null) {
        say(uiMNow.msHostNotUp(name, uiMNow.msCantReachDevice));
        return;
      }
      final bool stale;
      try {
        stale = (await switchComponent(src, 'host', on: true)).stale;
      } catch (e) {
        if (!_disposed) say(uiMNow.msHostNotUp(name, '${e is HubException ? e.message : e}'));
        return;
      }
      if (_disposed) return;
      if (stale) {
        say(uiMNow.msHostNotUp(name, uiMNow.msComponentChanged));
        return;
      }
      say(uiMNow.msHostStarting(name));
      if (await _hostUp(deviceId)) {
        // Folded meanwhile: it stays as the user left it.
        if (!deviceFolded(deviceId)) revealCard('host-slot-$deviceId', device: deviceId);
        return;
      }
      if (_disposed) return;
      final why = hostPresenceOf(deviceId)?.reason;
      say(uiMNow.msHostNotUp(name, why == null || why.isEmpty ? hostWakeNoTerm : why));
    } finally {
      _waking.remove(deviceId);
    }
  }

  /// Device [deviceId]'s Host `host_act` (apply-now spec §6.1): a computer asks its service, a phone or tablet its hub.
  /// The device's answer comes back, `ok` or not; a refusal is thrown.
  Future<Map<String, dynamic>> hostAct(String deviceId, Map body) =>
      _hostAsk(deviceId, (m, dev) => m.hostAct(_body(body), device: dev), (h) => h.hostAct(deviceId, _body(body)));

  /// 资源诊断 (SF-261211-01 design §8) on device [deviceId]: a computer asks its service, a phone or tablet its hub.
  /// Always an answer: a refusal, or no answer within [diagWait], comes back as `{ok: false, error}`.
  Future<Map<String, dynamic>> diag(String deviceId, Map body) async {
    try {
      return await _hostAsk(deviceId, (m, dev) => m.diag(_body(body), device: dev), (h) => h.diag(deviceId, _body(body)))
          .timeout(diagWait(body['act']));
    } on TimeoutException {
      return {'ok': false, 'error': uiMNow.msNoAnswerLong};
    } catch (e) {
      return {'ok': false, 'error': e is HubException ? e.message : (e is ServiceException ? e.message : '$e')};
    }
  }

  /// Past the service's and the hub's own waits (design A19: `start` 110 s, the rest 30 s): `start` opens a terminal there.
  static Duration diagWait(Object? act) => Duration(seconds: act == 'start' ? 120 : 40);

  /// Whether device [deviceId] (this machine when null or its own id) can be diagnosed: macOS only (design §12).
  bool canDiagnose(String? deviceId) {
    final local = deviceId == null || (caps.hasService && deviceId == localLoadId);
    if (local) return caps.hasService && localLoadId != null && localOs == DeviceOs.macos;
    return deviceOs(deviceId) == DeviceOs.macos;
  }

  /// The devices whose Host is being put to work or back to work now.
  final _acting = <String>{};

  /// 立即上岗 (apply-now spec §4): a Host that is off is switched on first, as 唤醒 does; then the device opens its
  /// terminal at once, without waiting out a retry. Once it is up the wall goes to its card ([reveal]). An older
  /// device is waited for as after 唤醒. Null: one is already under way for this device (or the app went away).
  Future<HostActResult?> onboardHost(String deviceId, {bool reveal = true}) async {
    if (_waking.contains(deviceId) || !_acting.add(deviceId)) return null;
    try {
      final p = hostPresenceOf(deviceId);
      final name = p?.name ?? 'Host';
      if (p?.kind == HostKind.off) {
        final src = hostComponentsOf(deviceId);
        if (src == null) return HostActResult(ok: false, error: uiMNow.msCantReachDevice);
        try {
          if ((await switchComponent(src, 'host', on: true)).stale) {
            return HostActResult(ok: false, error: uiMNow.msComponentChanged);
          }
        } catch (e) {
          return HostActResult(ok: false, error: hostActWhy(e is HubException ? e.message : '$e'));
        }
        if (_disposed) return null;
      }
      say(uiMNow.msHostStarting(name));
      var r = await askHostAct('onboard', () => hostAct(deviceId, {'act': 'onboard'}));
      if (_disposed) return null;
      if (r.old) {
        final up = await _hostUp(deviceId);
        if (_disposed) return null;
        final why = hostPresenceOf(deviceId)?.reason;
        r = up ? const HostActResult(ok: true) : HostActResult(ok: false, error: why == null || why.isEmpty ? hostWakeNoTerm : why);
      } else if (r.ok) {
        // The device answered once the Host runs; its terminal comes to this app's list a moment later.
        await _hostUp(deviceId);
        if (_disposed) return null;
      }
      if (r.ok && reveal && !deviceFolded(deviceId)) revealCard('host-slot-$deviceId', device: deviceId);
      return r;
    } finally {
      _acting.remove(deviceId);
    }
  }

  /// 重新上岗 (apply-now spec §4): the device ends the Host's terminal and opens it again with the settings as they are
  /// now, on the conversation it had. Once it is back the wall goes to its card ([reveal]). Null: one is already under
  /// way for this device (or the app went away).
  Future<HostActResult?> restartHost(String deviceId, {bool reveal = true}) async {
    if (_waking.contains(deviceId) || !_acting.add(deviceId)) return null;
    try {
      say(uiMNow.msHostRestarting(hostPresenceOf(deviceId)?.name ?? 'Host'));
      final r = await askHostAct('restart', () => hostAct(deviceId, {'act': 'restart'}));
      if (_disposed) return null;
      if (r.ok && reveal && !deviceFolded(deviceId)) revealCard('host-slot-$deviceId', device: deviceId);
      return r;
    } finally {
      _acting.remove(deviceId);
    }
  }

  /// What device [deviceId]'s Host is doing that 重新上岗 would cut off (「干活」「等你确认」); null: nothing.
  String? hostBusy(String deviceId) => hostBusyWord(hostRowOf(deviceId)?.ps?.state);

  /// True once device [deviceId]'s Host is on (its terminal is there); false as soon as its component says it did not
  /// come up, after [hostWakeWait], or on dispose.
  Future<bool> _hostUp(String deviceId) {
    HostKind? kind() => hostPresenceOf(deviceId)?.kind;
    bool up() => kind() == HostKind.on;
    final first = kind();
    if (first == HostKind.on) return Future.value(true);
    if (first == HostKind.failed) return Future.value(false);
    final done = Completer<bool>();
    final changes = Listenable.merge([this, ?monitor, ?hub]);
    late final Timer timer;
    late final VoidCallback check, stop;
    void finish(bool v) {
      if (done.isCompleted) return;
      timer.cancel();
      changes.removeListener(check);
      _wakeStops.remove(stop);
      done.complete(v);
    }

    check = () {
      final k = kind();
      if (k == HostKind.on || k == HostKind.failed) finish(k == HostKind.on);
    };
    stop = () => finish(false);
    timer = Timer(hostWakeWait, () => finish(up()));
    changes.addListener(check);
    _wakeStops.add(stop);
    return done.future;
  }

  /// The card asked to be shown: the [CardReveal] with this key scrolls to it, flashes and clears it. One that no
  /// card takes within [revealHold] (全景 not on screen, say) is dropped then, so it does not jump later.
  final revealing = ValueNotifier<String?>(null);
  static const revealHold = Duration(seconds: 2);
  Timer? _revealDrop;

  /// 跳到一张卡 (host-card spec §5): the card [cardKey] on device [device]'s column. A folded column opens, the counts
  /// row's filter goes, the 「还有 N 个」 [column] opens when the card is under it; then the card scrolls into view.
  /// [column] is the fold's key as [columnMoreOpen] takes it: `<col>-host` / `<col>-term` / `<col>-desk` for a group
  /// of a column (`<col>` a device id, `local` for 本机), `<col>` alone for the column under the counts row's filter.
  void revealCard(String cardKey, {required String device, String? column}) {
    if (_isLocalDevice(device)) {
      if (localColumnPick == false) openLocalColumn(true);
    } else if (deviceFolded(device)) {
      foldDevice(device, false);
    }
    clearWallFilter();
    if (column != null) openColumnMore(column, true);
    // Asked again for the same card: it is told again.
    revealing.value = null;
    revealing.value = cardKey;
    _revealDrop?.cancel();
    _revealDrop = Timer(revealHold, () {
      if (!_disposed && revealing.value == cardKey) revealing.value = null;
    });
  }

  /// 它叫你 not told yet, by device (Host settings spec §7): told again when that device is back. Kept in the prefs, so
  /// also after a restart.
  Map<String, String> get owedCalls => prefs.owedCalls;
  final _callsOut = <String>{};

  /// 它叫你 as the owner gave it last, on any device (spec §7: synced through the center service like 常用语).
  late final HostCallDoc hostCallDoc;

  /// A project's name by its id (a Host's role names the project by its id); null: not in the project list.
  String? projectNameOf(String id) {
    for (final p in workspace.projects) {
      if (p.id == id) return p.name;
    }
    return null;
  }

  /// Where the owner put seats at the round table by hand (rt-desk, synced like 它叫你).
  late final RtSpotsDoc rtSpots;
  late final ShareLinkDoc shareLinkDoc;

  /// The default of 上岗's 它叫你: the call given last, else one some Host was not told yet (from before the synced one).
  String? get lastCall => hostCallDoc.call ?? owedCalls.values.lastOrNull;

  /// The owner gave [call] (the settings page or 上岗).
  void noteCall(String call) => hostCallDoc.set(call);

  /// 你的头像 (owner-face spec): the owner's picture, synced like 它叫你; their seat at the round table shows it.
  late final OwnerFaceDoc ownerFace;

  /// Whether a picture file can be picked here (the same picker as a Host's avatar).
  bool get canPickOwnerFace => termPort?.attachSource != null;

  /// Lets the owner pick a picture file for 你的头像: its bytes (a HEIC made a PNG on macOS), or null when none was
  /// picked. Throws a [FormatException] with the words to show when the file cannot be read.
  Future<Uint8List?> pickOwnerFace() async {
    final src = termPort?.attachSource;
    if (src == null) return null;
    final paths = await src.pick(src.kinds.contains(AttachKind.photos) ? AttachKind.photos : AttachKind.files);
    if (paths.isEmpty) return null;
    try {
      return await ownerFaceRead(paths.first);
    } on FileSystemException catch (e) {
      throw FormatException(e.osError?.message ?? e.message);
    } finally {
      // Copies made for this: each alone in a directory of its own.
      if (src.givesCopies) {
        for (final p in paths) {
          try {
            File(p).parent.deleteSync(recursive: true);
          } on FileSystemException {
            // gone already
          }
        }
      }
    }
  }

  /// Brings the known Hosts (`prefs.hostDevices`) up to what the lists here say: a device whose Host is on is added, one
  /// whose list says it is off is dropped, one without a list here (offline) stays. Whether that changed anything.
  bool _noteHostDevices() {
    final known = prefs.hostDevices;
    var changed = false;
    void see(String id, Iterable<Object?>? list) {
      if (list == null) return;
      final on = list.any((c) => c is Map && c['id'] == 'host' && c['on'] == true);
      changed = (on ? known.add(id) : known.remove(id)) || changed;
    }

    final local = localLoadId;
    if (local != null) see(local, monitor?.components);
    for (final e in hub?.components.entries ?? const <MapEntry<String, List<Map<String, dynamic>>>>[]) {
      see(e.key, e.value);
    }
    return changed;
  }

  /// The owed calls and the known Hosts to gui.json, quietly: they are not shown anywhere.
  void _saveCalls() {
    try {
      final dir = data.prefsDir();
      if (dir != null) prefs.save(dir);
    } catch (_) {
      // kept in memory; the next save takes them
    }
  }

  /// The devices whose Host component is on, as their component lists say: this machine's and the hub's.
  List<String> hostDevices() {
    bool on(Iterable<Object?>? l) => l != null && ComponentItem.listFrom(l).any((c) => c.id == 'host' && c.on);
    final local = localLoadId;
    return {
      if (local != null && on(monitor?.components)) local,
      for (final e in hub?.components.entries ?? const <MapEntry<String, List<Map<String, dynamic>>>>[])
        if (on(e.value)) e.key,
    }.toList();
  }

  /// The devices whose Host is on now (its presence says so), by device name: the phone home's Host cards.
  List<String> hostDevicesOn() {
    final ids = [
      for (final id in hostDevices())
        if (hostPresenceOf(id)?.kind == HostKind.on) id,
    ];
    ids.sort((a, b) => switch (deviceName(a).compareTo(deviceName(b))) { 0 => a.compareTo(b), final c => c });
    return ids;
  }

  /// 「所有 Host 都这么叫我」: tells every Host but [except]'s to call the owner [call] (`host_set {call}`): those on now
  /// and those seen before on devices offline now. One that is not told now is told when its device is back.
  void callEveryHost(String call, {String? except}) {
    _noteHostDevices();
    for (final id in {...hostDevices(), ...prefs.hostDevices}) {
      if (id != except) _tellCall(id, call);
    }
    _saveCalls();
  }

  void _tellCall(String id, String call) {
    if (owedCalls[id] != call) {
      owedCalls[id] = call;
      _saveCalls();
    }
    // Folded: still owed, told once the device is opened again and on line (SF-261212-11).
    if (deviceFolded(id)) return;
    if (!_callsOut.add(id)) return; // one out already: the newest goes after it
    void told() {
      if (owedCalls[id] != call) return;
      owedCalls.remove(id);
      _saveCalls();
    }

    unawaited(hostSet(id, {'call': call}).then((_) => told(), onError: (Object e) {
      // A device whose rApp has no host_set never will: not asked again.
      if ('$e' == 'old version') told();
    }).whenComplete(() {
      _callsOut.remove(id);
      final now = owedCalls[id];
      if (now != null && now != call && !_disposed) _tellCall(id, now);
    }));
  }

  void _tellOwedCalls(Iterable<String> ids) {
    for (final id in ids) {
      if (owedCalls[id] case final c?) _tellCall(id, c);
    }
  }

  Future<Map<String, dynamic>> _hostAsk(String id, Future<Map<String, dynamic>> Function(ServiceMonitor, String?) viaService,
      Future<Map<String, dynamic>> Function(HubClient) viaHub) async {
    if (caps.hasService) {
      final m = monitor;
      if (m == null) throw ServiceException('service not running');
      return viaService(m, id == m.status?.id ? null : id);
    }
    final h = hub;
    if (h == null) throw HubException('rapp-hub is not running');
    return viaHub(h);
  }

  /// A device column's load (device-load §7): a remote one's ([id]) from the hub's watch while it is online; this
  /// machine's (no [id]) from its service ([local], else [monitor]), which iOS does not have. Every reader goes
  /// through here (the overview's columns, 需要你, the hint), so none shows a load whose last line
  /// is more than [loadStaleAfter] old.
  DeviceLoad? columnLoad(String? id, {ServiceMonitor? local, bool offline = false}) {
    final l = id != null
        ? (offline ? null : hub?.loads[id])
        : (!caps.hasService ? null : (local ?? monitor)?.load);
    return l == null || _now().difference(_loadArrived(l)) > loadStaleAfter ? null : l;
  }

  /// When each load (one per line: a new line is a new object) was first seen here, which is when it arrived:
  /// [_onHub] and [_onMonitor] look at every one as it comes.
  final _loadAt = Expando<DateTime>();
  DateTime _loadArrived(DeviceLoad l) => _loadAt[l] ??= _now();

  /// Wakes once when the first shown load turns stale, so the rows go without a new line to say so.
  Timer? _loadStale;

  void _stampLoads() {
    for (final l in hub?.loads.values ?? const <DeviceLoad>[]) {
      _loadArrived(l);
    }
    final l = monitor?.load;
    if (l != null) _loadArrived(l);
  }

  /// Every online device's load, as the overview's columns show it; this machine's under its own id.
  Map<String, DeviceLoad> get deviceLoads {
    final out = <String, DeviceLoad>{};
    for (final h in hub?.hosts ?? const <HubHost>[]) {
      final l = columnLoad(h.id, offline: probes[h.id]?.lamp == Lamp.offline);
      if (l != null) out[h.id] = l;
    }
    final me = localLoadId, l = columnLoad(null);
    if (me != null && l != null) out.putIfAbsent(me, () => l);
    return out;
  }

  /// One device's load, as its column shows it: this machine's under its own id.
  DeviceLoad? deviceLoad(String id) =>
      id == localLoadId ? columnLoad(null) : columnLoad(id, offline: deviceOffline(id));

  // Each device's last strain, so 余力 hovering near a threshold does not flip its working cards' lines.
  final _strainWas = <String, Strain>{};

  /// How hard device [key] is pushed at [headroom], held near a threshold by the strain it had last time (working-line
  /// spec). Every working card of one device reads the same.
  Strain strainOf(String key, int? headroom) => _strainWas[key] = strainFor(headroom, was: _strainWas[key]);

  /// [strainOf] device [id] at its current 余力 ([deviceLoad]).
  Strain deviceStrain(String id) => strainOf(id, deviceLoad(id)?.headroom);

  /// The name a load row says: this machine's own, else the device's.
  String loadDeviceName(String id) {
    if (id != localLoadId) return deviceName(id);
    final n = monitor?.status?.name ?? '';
    return n.isEmpty ? uiMNow.msThisDevice : n;
  }

  // ---- 忽略 and the 提醒日志 (needs-ignore spec) ----

  /// 忽略 and 这类以后不提醒, synced through the center service when there is one.
  late final NeedsQuietDoc needsQuiet;

  /// The 提醒日志.
  late final NeedsLog needsLog;

  /// Whether a need of [key] / [sit] at [rank] is in 「已忽略」.
  bool _quietAt(String key, String sit, int rank) {
    if (needsQuiet.muted(key)) return true;
    final r = needsQuiet.ignoredRank(sit);
    return r != null && rank <= r;
  }

  bool _isQuiet(NeedItem n) => _quietAt(n.key, n.sit, n.rank);

  /// 这类以后不提醒 is on for [n]'s kind.
  bool needMuted(NeedItem n) => needsQuiet.muted(n.key);

  /// ✕ (忽略这一条): [n] leaves 需要你 until something new happens to it (spec §3, §4). [via] says from where. A load
  /// goes up and down all day, so its ✕ is 这类以后不提醒: that item of that device stays away until 恢复 (§12).
  void ignoreNeed(NeedItem n, {String via = 'x'}) {
    _sits[n.sit]?.acted = true;
    // A load goes up and down, and 「不用」 for a Host means no: both stay away until 恢复.
    if (n.kind == NeedKind.resource || n.kind == NeedKind.hostSuggest) return muteNeed(n, via: via);
    needsQuiet.ignore(n.sit, n.rank);
    _logNeed('ignore', n, {'scope': 'once', 'via': via});
    _quietSaved();
  }

  /// 这类以后不提醒: every need of [n]'s kind goes to 「已忽略」 from now on.
  void muteNeed(NeedItem n, {String via = 'fold'}) {
    needsQuiet.mute(n.key);
    _logNeed('ignore', n, {'scope': 'kind', 'via': via});
    _quietSaved();
  }

  /// 恢复: [n] and its kind count again.
  void restoreNeed(NeedItem n) {
    needsQuiet.restore(n.sit, n.key);
    _logNeed('restore', n, const {});
    _quietSaved();
  }

  void _quietSaved() {
    final e = needsQuiet.saveError;
    if (e != null) hint = uiMNow.msIgnoreNotSaved(_fsReason(e));
    notifyListeners();
  }

  /// Something was done about [n] from its row ([action]: `go`, `open`, `reconnect`…): the 提醒日志's `act`.
  void logNeedAct(NeedItem n, String action) {
    _sits[n.sit]?.acted = true;
    _logNeed('act', n, {'action': action});
  }

  /// 「已忽略」 unfolded or folded.
  void logNeedsFold(bool open) => needsLog.add('fold', {'surface': _surface, 'scope': _scopeWord, 'open': open});

  String get _surface => phoneForm ? 'phone' : 'desktop';

  String get _scopeWord => switch (scope.kind) {
        ScopeKind.all => 'all',
        ScopeKind.freeZone => 'free',
        ScopeKind.project => scope.projectId ?? '',
      };

  void _logNeed(String ev, NeedItem n, Map<String, Object?> extra, {bool? quiet}) {
    final w = _sits[n.sit];
    needsLog.add(ev, {
      'surface': _surface,
      'key': n.key,
      'sit': n.sit,
      'kind': n.kind.name,
      'device': n.device,
      'title': n.title,
      if (n.kind == NeedKind.resource || n.kind == NeedKind.aiUsage) 'level': n.level.name,
      'text': n.text,
      'scope': _scopeWord,
      if (w != null) 'age_ms': _now().difference(w.first).inMilliseconds,
      'quiet': quiet ?? _isQuiet(n),
      ...extra,
    });
  }

  /// Each situation seen this run.
  final Map<String, _SitWatch> _sits = {};

  /// The situation and rank each [NeedItem.key] showed last (a new ask on the same terminal is `escalated`).
  final Map<String, (String, int)> _keyLast = {};

  /// Since when each situation that was seen, or is ignored, has been away while its source could be trusted.
  final Map<String, DateTime> _sitAway = {};

  late final DateTime _startedAt = _now();
  DateTime? _quietGcAt;

  /// Whether the absence of [sit] means it is over: what it comes from is known now (a device that is offline, or
  /// whose load or terminal list has not come yet, says nothing about it).
  bool _sitTrusted(String sit) {
    final p = sit.split('\n');
    // About a folded device: it is not shown, not over; what was 忽略'd there stays so (SF-261212-11).
    if (p.length > 1 && deviceFolded(p[1].split('/').first)) return false;
    final online = _seenUp;
    return switch (p.first) {
      'sess' || 'app' => true,
      'dev' => p.length > 1 && online(p[1]),
      'term' || 'tier' || 'stop' => p.length > 1 && online(p[1]) && ((hub?.termLists.containsKey(p[1]) ?? false) || _fromService),
      'load' => p.length > 1 && deviceLoads.containsKey(p[1]),
      'ai' => aiDeviceUsages.isNotEmpty,
      'components' => caps.hasService && monitor?.status != null,
      _ => false,
    };
  }

  /// Follows every situation in [all]: logs the new and the risen ones, and ends those away for [needSitEndAfter]
  /// (their 忽略 goes with them).
  void _watchNeeds(List<NeedItem> all) {
    final now = _now();
    final open = corner == Corner.needs;
    final present = <String>{}, ended = <String>[];
    for (final n in all) {
      present.add(n.sit);
      _sitAway.remove(n.sit);
      final w = _sits[n.sit];
      if (w == null) {
        final last = _keyLast[n.key];
        _sits[n.sit] = _SitWatch(now, n.rank)..looked = open;
        if (last != null && last.$1 != n.sit) {
          _logNeed('escalated', n, {'from_sit': last.$1});
        } else {
          _logNeed('shown', n, const {});
        }
      } else {
        if (n.rank > w.rank) _logNeed('escalated', n, {'from_level': LoadLevel.values[w.rank].name});
        w.rank = n.rank;
        if (open) w.looked = true;
      }
      _keyLast[n.key] = (n.sit, n.rank);
    }
    for (final sit in {..._sits.keys, ...needsQuiet.ignoredSits}) {
      if (present.contains(sit)) continue;
      if (!_sitTrusted(sit)) {
        _sitAway.remove(sit);
        continue;
      }
      final since = _sitAway.putIfAbsent(sit, () => now);
      if (now.difference(since) < needSitEndAfter) continue;
      _sitAway.remove(sit);
      final w = _sits.remove(sit);
      if (w != null) {
        needsLog.add('gone', {
          'surface': _surface,
          'sit': sit,
          'kind': sit.split('\n').first,
          'age_ms': now.difference(w.first).inMilliseconds,
          'looked': w.looked,
          'acted': w.acted,
        });
      }
      ended.add(sit);
    }
    final gc = now.difference(_startedAt) >= const Duration(minutes: 5) &&
        (_quietGcAt == null || now.difference(_quietGcAt!) >= const Duration(hours: 1));
    if (gc) _quietGcAt = now;
    if (ended.isEmpty && !gc) return;
    // Often asked in the middle of a build: the document tells its listeners, so it changes after.
    scheduleMicrotask(() {
      if (_disposed) return;
      for (final sit in ended) {
        needsQuiet.clear(sit);
      }
      if (gc) needsQuiet.gc(present);
    });
  }

  /// 需要你 opened or closed since the last look: the 提醒日志's `open` / `close`.
  bool _needsWasOpen = false;

  void _watchNeedsCorner() {
    final open = corner == Corner.needs;
    if (open == _needsWasOpen) return;
    _needsWasOpen = open;
    final split = _splitNeeds();
    needsLog.add(open ? 'open' : 'close', {
      'surface': _surface,
      'scope': _scopeWord,
      'keys': [for (final n in split.active) n.sit],
      'quiet_n': split.quiet.length,
    });
    if (open) {
      for (final n in split.active) {
        _sits[n.sit]?.looked = true;
      }
    }
  }

  /// 「记下提醒和我的处理」: saved.
  void setNeedsLog(bool v) {
    prefs.needsLog = v;
    _save();
  }

  /// 干活时发的话 (round-table spec §12): true, 「说」 to a working Host goes behind its turn. Saved.
  void setChatQueueBusy(bool v) {
    prefs.chatQueueBusy = v;
    _save();
  }

  /// 上位在 (round-table spec §5.1): true, the seat of honour on the owner's right hand; the round table mirrors. Saved.
  void setRtHonorRight(bool v) {
    prefs.rtHonorRight = v;
    _save();
  }

  /// 「记录终端历史」 of this machine; null where there is no local service, or one too old to know it.
  bool? get termHistory {
    final on = !caps.hasService ? null : monitor?.termHistory;
    return on == null ? null : _termHistoryAsked ?? on;
  }

  /// What the last tap asked for, until the service has answered.
  bool? _termHistoryAsked;
  var _termHistoryTaps = 0;

  /// Shown at once; a refusal turns it back and goes to the hint.
  Future<void> setTermHistory(bool on) async {
    final tap = ++_termHistoryTaps;
    _termHistoryAsked = on;
    notifyListeners();
    try {
      await monitor!.setTermHistory(on);
    } catch (e) {
      if (!_disposed) hint = uiMNow.msTermHistoryNotChanged(_termSettingsWord('$e'));
    }
    if (tap == _termHistoryTaps) _termHistoryAsked = null;
    notifyListeners();
  }

  /// Why the service did not take a setting of the text terminals.
  static String _termSettingsWord(String raw) => switch (raw) {
        'could not save term.json' => uiMNow.msTermSettingsDiskFull,
        'term.json is invalid' => uiMNow.msTermSettingsBroken,
        _ => disconnectWord(raw),
      };

  // ---- AI 用量 (device-tokens §11-§13) ----

  /// Device [id]'s AI 用量 as its column shows it (this machine's when null): its snapshot and whether it is the last
  /// one from a device now offline; null while the component is off, before the first snapshot, from an old device,
  /// and for this machine on iOS.
  ({AiUsage usage, bool offline})? aiUsageOf(String? id) {
    if (id == null) {
      final u = !caps.hasService ? null : monitor?.aiUsage;
      return u == null ? null : (usage: u, offline: false);
    }
    final h = hub;
    final u = h?.aiUsage[id];
    if (h == null || u == null) return null;
    final off = h.components[id]?.any((c) => c['id'] == 'ai_usage' && c['on'] == false) ?? false;
    if (off) return null;
    return (usage: u, offline: h.aiUsageGone.contains(id) || !h.alive || deviceOffline(id));
  }

  /// Every online device's AI 用量, this machine's under its own id (需要你 reads these; an offline device's quota is
  /// out of date, so it is left out).
  List<AiDeviceUsage> get aiDeviceUsages {
    final out = <AiDeviceUsage>[];
    final me = localLoadId, local = aiUsageOf(null);
    if (me != null && local != null) out.add((id: me, name: loadDeviceName(me), usage: local.usage));
    for (final h in hub?.hosts ?? const <HubHost>[]) {
      if (h.id == me) continue;
      final u = aiUsageOf(h.id);
      if (u != null && !u.offline) out.add((id: h.id, name: deviceName(h.id), usage: u.usage));
    }
    return out;
  }

  /// 今日算力's devices (SF-261213-23): this machine (id null) and every added device, or only [ids] (a project's),
  /// in order; an offline one with the last numbers it sent; each with its tasks of today once fetched
  /// ([wantAiDayTasks]).
  List<ComputeInput> aiComputeInputs({List<String>? ids}) {
    final out = <ComputeInput>[];
    final me = localLoadId;
    if (ids == null) {
      final local = aiUsageOf(null);
      if (local != null) {
        out.add((id: null, name: me == null ? uiMNow.msThisDevice : loadDeviceName(me), usage: local.usage, offline: false, tasks: _aiDayTasksOf(null)));
      }
    }
    for (final id in ids ?? [for (final h in hub?.hosts ?? const <HubHost>[]) if (h.id != me) h.id]) {
      final u = aiUsageOf(id);
      if (u != null) out.add((id: id, name: deviceName(id), usage: u.usage, offline: u.offline, tasks: _aiDayTasksOf(id)));
    }
    return out;
  }

  /// Each device's tasks of today as 今日算力 last fetched them (key: the id, '' for this machine); null tasks: it
  /// could not be asked (an old or untrusting device).
  final _aiDayTasks = <String, ({String day, String sig, List<AiTask>? tasks, DateTime asked})>{};
  final _aiDayAsking = <String>{};

  List<AiTask>? _aiDayTasksOf(String? id) {
    final c = _aiDayTasks[id ?? ''];
    return c != null && c.day == computeDayKey(_now()) ? c.tasks : null;
  }

  /// How often a device's tasks are fetched again while its numbers change, and after it could not be asked.
  static const aiDayTasksEvery = Duration(seconds: 60);
  static const aiDayTasksRetry = Duration(minutes: 5);

  /// Fetches the tasks of today of [inputs]' live devices where the sum needs them: two or more devices (a session
  /// counted on both is counted once), or one whose 「今天」 is not this one's (another time zone). Again when its
  /// numbers changed, at most every [aiDayTasksEvery]; [force]: now (刷新).
  void wantAiDayTasks(List<ComputeInput> inputs, {bool force = false}) {
    if (_disposed) return;
    final now = _now();
    final day = computeDayKey(now);
    final live = [
      for (final d in inputs)
        if (!d.offline && !d.usage.backfilling && !aiIsStale(d.usage.at, now)) d,
    ];
    if (!force && live.length < 2 && live.every((d) => computeSameDay(d.usage, now))) return;
    for (final d in live) {
      final key = d.id ?? '';
      final p = d.usage.today;
      final sig = '${p?.date}/${p?.tasks}/${p?.busyMin}';
      final c = _aiDayTasks[key];
      if (_aiDayAsking.contains(key)) continue;
      if (!force && c != null && c.day == day) {
        final since = now.difference(c.asked);
        if (c.tasks == null ? since < aiDayTasksRetry : (c.sig == sig || since < aiDayTasksEvery)) continue;
      }
      unawaited(_askAiDayTasks(d.id, day, sig));
    }
  }

  Future<void> _askAiDayTasks(String? id, String day, String sig) async {
    final key = id ?? '';
    _aiDayAsking.add(key);
    final (a, b) = computeDayBounds(_now());
    List<AiTask>? tasks;
    try {
      final m = monitor, h = hub;
      if (id == null) {
        if (m != null) tasks = await m.aiUsageTasks(since: a, until: b);
      } else if (h != null) {
        // The hub answers every request, with an error at its own timeout: no timer here.
        tasks = await h.aiUsageTasks(id, since: a, until: b);
      }
    } catch (_) {
      tasks = null;
    }
    _aiDayAsking.remove(key);
    if (_disposed) return;
    _aiDayTasks[key] = (day: day, sig: sig, tasks: tasks, asked: _now());
    notifyListeners();
  }

  /// How long 刷新 waits for one device.
  static const aiRefreshTimeout = Duration(seconds: 15);

  /// 今日算力's 刷新 is under way.
  bool aiTodayRefreshing = false;

  /// The devices the last 刷新 could not read, id (null: this machine) → name.
  Map<String?, String> aiTodayFailed = const {};

  /// 今日算力's 刷新: has every device of the sum ([ids] as [aiComputeInputs]) read its files again now, and fetches
  /// their tasks again; the ones it could not reach are listed in [aiTodayFailed].
  Future<void> refreshAiToday({List<String>? ids}) async {
    if (aiTodayRefreshing || _disposed) return;
    aiTodayRefreshing = true;
    aiTodayFailed = const {};
    notifyListeners();
    final failed = <String?, String>{};
    final inputs = aiComputeInputs(ids: ids);
    await Future.wait([
      for (final d in inputs)
        () async {
          try {
            final m = monitor, h = hub;
            if (d.id == null) {
              if (m == null) throw StateError('no service');
              await m.aiUsageRefresh().timeout(aiRefreshTimeout);
            } else {
              if (h == null) throw StateError('no hub');
              await h.aiUsageRefresh(d.id!).timeout(aiRefreshTimeout);
            }
          } catch (_) {
            failed[d.id] = d.name;
          }
        }(),
    ]);
    if (_disposed) return;
    wantAiDayTasks(aiComputeInputs(ids: ids), force: true);
    aiTodayRefreshing = false;
    aiTodayFailed = failed;
    notifyListeners();
  }

  /// 需要你's AI quota rows (§13): one per account and window over the line.
  Iterable<NeedItem> _aiNeeds(Set<String> seen) sync* {
    for (final n in aiQuotaNeeds(aiDeviceUsages, _now())) {
      final level = n.level == AiLevel.danger ? LoadLevel.danger : LoadLevel.warn;
      final key = 'ai\n${n.key}\n${level.name}';
      seen.add(key);
      yield NeedItem(NeedKind.aiUsage, 'ai\n${n.key}', n.text, _termNeedSeq.putIfAbsent(key, () => ++_seq),
          title: n.key, level: level, at: _firstSeen(key));
    }
  }

  /// The approvals given here (`<device>\n<job>\n<sig>`): their rows go at once, before the device says so.
  final _cronApproved = <String>{};

  /// The command jobs Hosts added that wait for their owner (cron spec §10), from each device's component list.
  Iterable<NeedItem> _hostCronNeeds(Set<String> seen) sync* {
    final me = localLoadId;
    final ids = <String>{?me, ...?hub?.components.keys};
    for (final id in ids) {
      final comps = id == me ? monitor?.components : hub?.components[id];
      final host = comps?.where((c) => c['id'] == 'host' && c['on'] == true).firstOrNull;
      final detail = host?['detail'];
      final pending = detail is Map ? detail['cron_pending'] : null;
      if (pending is! List) continue;
      for (final p in pending) {
        if (p is! Map || p['id'] is! String) continue;
        final job = p['id'] as String, sig = '${p['sig'] ?? ''}';
        if (_cronApproved.contains('$id\n$job\n$sig')) continue;
        final key = 'hostcron\n$id\n$job';
        seen.add(key);
        yield NeedItem(NeedKind.hostCron, key, hostCronText(p), _termNeedSeq.putIfAbsent(key, () => ++_seq),
            device: id, title: job, at: _firstSeen(key), sit: '$key\n$sig', key: key);
      }
    }
  }

/// 「需要你」's rows for devices let in on this machine's device password lately (SF-261213-31 ①): one each, [NeedItem.target]
  /// `paired\n<fingerprint>`, until it is a week old or the password changes (which forgets them). Its 「改密码」 opens
  /// 「本机」, where the password is.
  Iterable<NeedItem> _pairedNewNeeds(Set<String> seen) sync* {
    if (!caps.hasService) return;
    for (final p in monitor?.status?.pairedNew ?? const <({String fp, String name, String since})>[]) {
      final key = 'paired\n${p.fp}';
      seen.add(key);
      yield NeedItem(NeedKind.pairedNew, key, pairedNewText(p.name, p.since), _termNeedSeq.putIfAbsent(key, () => ++_seq),
          title: p.name, at: _firstSeen(key), key: key);
    }
  }

  /// Opens 「本机」 (the devices panel on this machine), where the device password is.
  void showLocal() {
    panel = PanelTab.devices;
    deviceTab = null;
    corner = null;
    notifyListeners();
  }

  // ---- 项目最低档提醒 (model tier spec §6) ----

  /// The tier reminders shown this run (their [NeedItem.sit]): once one is gone (the program ended, or runs another
  /// model), it is told, and the same one is not raised again.
  final _tierShown = <String>{};

  /// Notes reminder [sit] (`tier\n<device>\n<terminal>\n<model·depth>`) as told, saved with the prefs.
  void _toldModelTier(String sit) {
    _tierShown.remove(sit);
    if (!prefs.tellModelTier(sit.substring('tier\n'.length))) return;
    // Often asked in the middle of a build: saved after it.
    scheduleMicrotask(() {
      if (!_disposed) _saveCalls();
    });
  }

  /// One row per AI terminal of a project that runs a tier below the project's least, until it was told once. The
  /// tier is its card mark's (the device's Host policy, else the table's); a model not read says nothing. A terminal in
  /// several such projects answers to the strictest.
  Iterable<NeedItem> _modelTierNeeds(Set<String> seen) {
    final out = <NeedItem>[];
    final now = <String>{};
    final least = {for (final p in projects) if (model_tier.tierOf(p.minTier ?? '') case final t?) p.id: (p, t)};
    final table = ModelTable.current;
    if (least.isNotEmpty && table != null) {
      for (final id in {?localLoadId, ...?hub?.termLists.keys}) {
        if (id != localLoadId && _offlineSince.containsKey(id)) continue;
        for (final r in _termListOf(id)?.terms ?? const <TermRow>[]) {
          final ai = r.ai;
          if (r.dead || ai == null) continue;
          final asks = [for (final tag in tagsOfSession('$id/${r.id}')) ?least[tag]];
          if (asks.isEmpty) continue;
          final (project, min) = asks.reduce((a, b) => b.$2.index < a.$2.index ? b : a);
          final mark = markOf(ai, table, policy: modelPolicyOf(id));
          final tier = mark.tier;
          if (mark.unknown || tier == null || tier.index <= min.index) continue;
          final sit = 'tier\n$id\n${r.id}\n${mark.vendor?.name ?? ai.prog}/${mark.text}';
          now.add(sit);
          if (prefs.modelTierTold.contains(sit.substring('tier\n'.length))) continue;
          _tierShown.add(sit);
          seen.add(sit);
          final title = termDisplayName(r.shown, r.host);
          out.add(NeedItem(NeedKind.modelTier, r.id, modelTierText(title, mark.text, tier, project.name, min),
              _termNeedSeq.putIfAbsent(sit, () => ++_seq),
              device: id, title: title, at: _firstSeen(sit), sit: sit));
        }
      }
    }
    // Shown and gone: told.
    for (final s in [..._tierShown]) {
      if (!now.contains(s)) _toldModelTier(s);
    }
    return out;
  }

  /// Terminals whose shell did not start an AI CLI and waits for the person to name a model (model tier spec §3: the
  /// plan cannot use the default): their row's `need`, from the lists read here. Not from the center service's rows: a
  /// shell that waits is no session there, so a device whose list is not read here has none. One row each; a new reason
  /// is a new one (its 忽略 does not hold it back).
  Iterable<NeedItem> _modelStopNeeds(Set<String> seen) sync* {
    NeedItem item(String id, String term, String title, String reason) {
      final sit = 'stop\n$id\n$term\n$reason';
      seen.add(sit);
      return NeedItem(NeedKind.modelStop, term, uiMNow.msAtSays(title, loadDeviceName(id), reason), _termNeedSeq.putIfAbsent(sit, () => ++_seq),
          device: id, title: title, at: _firstSeen(sit), sit: sit);
    }

    for (final id in {?localLoadId, ...?hub?.termLists.keys}) {
      final list = _termListOf(id);
      if (list == null || (id != localLoadId && _offlineSince.containsKey(id))) continue;
      for (final r in list.terms) {
        final reason = r.need;
        if (r.dead || reason == null) continue;
        yield item(id, r.id, termDisplayName(r.shown, r.host), reason);
      }
    }
  }

  /// Kept terminals a device no longer opens again by itself, taken away too often (kept-restart spec §5): from the own host
  /// row of the lists read here. One row each; a new stop is a new one. [NeedItem.target] is its id.
  Iterable<NeedItem> _keptStopNeeds(Set<String> seen) sync* {
    for (final id in {?localLoadId, ...?hub?.termLists.keys}) {
      final list = _termListOf(id);
      if (list == null || (id != localLoadId && _offlineSince.containsKey(id))) continue;
      for (final s in list.own?.stopped ?? const <TermStopped>[]) {
        final sit = 'kstop\n$id\n${s.id}\n${s.at}';
        seen.add(sit);
        yield NeedItem(NeedKind.keptStop, s.id, keptStopText(s.name, loadDeviceName(id), s.n), _termNeedSeq.putIfAbsent(sit, () => ++_seq),
            device: id, title: s.name, at: _firstSeen(sit), sit: sit);
      }
    }
  }

  /// Sets project [id]'s 至少用哪一档 (model tier spec §6); null: 不限.
  void setProjectMinTier(String id, Tier? tier) {
    final p = _project(id);
    if (p == null || p.minTier == tier?.name) return;
    p.minTier = tier?.name;
    if (p.extra.containsKey('min_tier')) p.extra.remove('min_tier');
    _saveWorkspace();
  }

  /// The sig of device [deviceId]'s pending job [job], as its component list says it now; null when it does not wait.
  String? hostCronSig(String deviceId, String job) {
    final comps = deviceId == localLoadId ? monitor?.components : hub?.components[deviceId];
    final detail = comps?.where((c) => c['id'] == 'host').firstOrNull?['detail'];
    final pending = detail is Map ? detail['cron_pending'] : null;
    if (pending is! List) return null;
    final p = pending.whereType<Map>().where((p) => p['id'] == job).firstOrNull;
    return p?['sig'] as String?;
  }

  /// Device [deviceId]'s Host's scheduled jobs (`host_cron`): a computer asks its service, a phone or tablet its hub.
  Future<Map<String, dynamic>> hostCron(String deviceId, Map body) =>
      _hostAsk(deviceId, (m, dev) => m.hostCron(_body(body), device: dev), (h) => h.hostCron(deviceId, _body(body)));

  /// Where this app approves from, as the device records it: `desktop` (a computer's app), `phone` or `tablet`.
  String get approveUi => caps.hasService ? 'desktop' : (phoneForm ? 'phone' : 'tablet');

  /// Approves device [deviceId]'s command job [job] as it is at [sig] (cron spec §10): this machine's here, in its own
  /// data directory (not through its service, which the Host's harness reaches); another device's through this app's
  /// own hub (a computer's too: never through its service), which that device takes from a key-trusted one only, with
  /// where it was approved from ([approveUi]). Null when it is done, else why not.
  Future<String?> approveHostCron(String deviceId, String job, String sig) async {
    if (sig.isEmpty) return uiMNow.msCronNoApproval;
    if (caps.hasService && deviceId == localLoadId) {
      try {
        approveLocalHostCron(data.localDir, job, sig);
      } catch (e) {
        return uiMNow.msCronApproveFailed('$e');
      }
    } else {
      final h = hub;
      if (h == null || !hubUsable) return uiMNow.msCronNotConnected;
      try {
        final r = await h.hostCron(deviceId, {'act': 'approve', 'job': job, 'rev': sig, 'ui': approveUi});
        if (r['ok'] == false) return uiMNow.msCronApproveFailed(compFailureNow(r) ?? '${r['error'] ?? uiMNow.msUnknownError}');
      } catch (e) {
        return uiMNow.msCronApproveFailed('$e');
      }
    }
    _cronApproved.add('$deviceId\n$job\n$sig');
    notifyListeners();
    return null;
  }

  /// 「不要」: the job is stopped, as its owner's. Null when it is done, else why not.
  Future<String?> rejectHostCron(String deviceId, String job) async {
    try {
      final r = await hostCron(deviceId, {'act': 'reject', 'job': job});
      if (r['ok'] == false) return uiMNow.msCronStopFailed(compFailureNow(r) ?? '${r['error'] ?? uiMNow.msUnknownError}');
    } catch (e) {
      return uiMNow.msCronStopFailed('$e');
    }
    _cronApproved.add('$deviceId\n$job\n${hostCronSig(deviceId, job) ?? ''}');
    notifyListeners();
    return null;
  }

  /// When each device was first seen with [hostSuggestAt] terminals working; gone when it drops below.
  final _hostSuggestSince = <String, DateTime>{};
  Timer? _hostSuggestTimer;

  /// 「超过 5 个终端」 (Host settings spec §4): a device that is on line, whose Host component is supported and off, with
  /// [hostSuggestAt] terminals working for [hostSuggestHold] without a break.
  Iterable<NeedItem> _hostSuggestNeeds(Set<String> seen) sync* {
    final now = _now();
    final me = localLoadId;
    final ids = <String>{?me, ...?hub?.termLists.keys};
    Duration? wait;
    for (final id in ids) {
      final comps = id == me ? monitor?.components : hub?.components[id];
      final host = comps == null ? null : ComponentItem.listFrom(comps).where((c) => c.id == 'host').firstOrNull;
      final n = id != me && _offlineSince.containsKey(id) ? 0 : workingTerms(_termListOf(id));
      if (host == null || host.unsupported || host.on || n < hostSuggestAt) {
        _hostSuggestSince.remove(id);
        continue;
      }
      final left = hostSuggestHold - now.difference(_hostSuggestSince.putIfAbsent(id, () => now));
      if (left > Duration.zero) {
        if (wait == null || left < wait) wait = left;
        continue;
      }
      final key = 'hostsuggest\n$id';
      seen.add(key);
      yield NeedItem(NeedKind.hostSuggest, key, uiMNow.msHostSuggest(deviceName(id), n),
          _termNeedSeq.putIfAbsent(key, () => ++_seq),
          device: id, at: _firstSeen(key));
    }
    _hostSuggestTimer?.cancel();
    _hostSuggestTimer = null;
    if (wait != null) {
      _hostSuggestTimer = Timer(wait + const Duration(milliseconds: 10), () {
        if (!_disposed) notifyListeners();
      });
    }
  }

  /// Each item's level per device at the last look, and when that load arrived; a device not here has not given a
  /// load since it appeared, or since its last one went stale.
  final Map<String, ({Map<String, LoadLevel> levels, DateTime at})> _loadLevels = {};

  /// The hint says an item that rose (正常 → 注意 / 危险, 注意 → 危险) since the device's last load; not the first
  /// load after a device appears or after its last one went stale, and not a snoozed item.
  void _trackLoads() {
    final loads = deviceLoads;
    _loadLevels.removeWhere((id, _) => !loads.containsKey(id));
    for (final MapEntry(key: id, value: l) in loads.entries) {
      final now = <String, LoadLevel>{};
      for (final w in l.warnings) {
        if (w.level.index > (now[w.item] ?? LoadLevel.normal).index) now[w.item] = w.level;
      }
      final at = _loadArrived(l);
      final last = _loadLevels[id];
      _loadLevels[id] = (levels: now, at: at);
      // A gap longer than the stale line is a fresh start, even if no look fell inside it.
      if (last == null || at.difference(last.at) > loadStaleAfter) continue;
      for (final w in l.warnings) {
        final key = 'load\n$id\n${w.item}';
        if (w.level.index <= (last.levels[w.item] ?? LoadLevel.normal).index || _quietAt(key, key, w.level.index)) {
          continue;
        }
        hint = '${loadDeviceName(id)} ${w.text}';
        needsLog.add('toast', {
          'surface': _surface,
          'key': key,
          'sit': key,
          'kind': NeedKind.resource.name,
          'device': id,
          'title': w.item,
          'level': w.level.name,
          'text': hint,
          'scope': _scopeWord,
        });
      }
    }
    _planLoadStale(loads.values);
  }

  /// One timer for every shown load: it fires when the oldest turns stale, looks again, and plans the next.
  void _planLoadStale(Iterable<DeviceLoad> shown) {
    _loadStale?.cancel();
    _loadStale = null;
    if (_disposed || shown.isEmpty) return;
    final now = _now();
    final left = [for (final l in shown) loadStaleAfter - now.difference(_loadArrived(l))]
        .reduce((a, b) => a < b ? a : b);
    // Just past the line (every shown load is inside it, so [left] is never below zero).
    _loadStale = Timer(left + const Duration(milliseconds: 10), () {
      _loadStale = null;
      _trackLoads();
      notifyListeners();
    });
  }

  DeviceLoad? _localLoadSeen;
  AiUsage? _localAiSeen;
  String? _localIdSeen;
  bool? _termHistorySeen;

  /// This machine's service changed: only a new load, id or 「记录终端历史」 is news here.
  void _onMonitor() {
    final m = monitor!;
    _feedServices();
    // Before the early return below: a session coming or going, or a terminal list, is news to the first-run card.
    if (_trackFirstRun()) notifyListeners();
    _placeByRule();
    _tellHubName(m.status?.name);
    _stampLoads();
    final switched = m.termHistory != _termHistorySeen;
    _termHistorySeen = m.termHistory;
    if (identical(m.load, _localLoadSeen) && m.status?.id == _localIdSeen && identical(m.aiUsage, _localAiSeen)) {
      if (switched) notifyListeners();
      return;
    }
    _localLoadSeen = m.load;
    // The service is back: every device is asked through it.
    if (_localIdSeen == null && m.status?.id != null) {
      _tellOwedCalls([...owedCalls.keys]);
      canvasIndex.refreshSoon(); // this computer's repos can be asked now
    }
    _localIdSeen = m.status?.id;
    _localAiSeen = m.aiUsage;
    _trackLoads();
    notifyListeners();
  }
  /// The name last given to the hub; null before any.
  String? _hubNameTold;

  /// This computer's name as its service keeps it ([name], 本机名): the hub of this app introduces itself to other
  /// devices by it too, not by the computer's host name, so they see the name the user gave (SF-261212-18).
  void _tellHubName(String? name) {
    final n = name?.trim() ?? '';
    final h = hub;
    if (h == null || n.isEmpty || n == _hubNameTold) return;
    _hubNameTold = n;
    unawaited(() async {
      try {
        await h.setName(n);
      } catch (e) {
        debugPrint('rapp: hub set_name failed: $e');
      }
    }());
  }

  final Map<String, DeviceProbe> probes = {};
  String? deviceTab;

  final Map<String, SessionEntry> _pending = {};
  late List<SessionEntry> _entries;
  String? _lastError;
  final Map<String, String> _appNames = {};
  bool _disposed = false;

  @override
  void notifyListeners() {
    if (_disposed) return;
    _adoptFocusKey();
    // The session's menus belong to the session they were opened on; so does a marking.
    if (currentKey != _lastKey) {
      _lastKey = currentKey;
      if (corner != null && corner != Corner.needs && corner != Corner.hints) corner = null;
      markingInput = null;
      _followCurrentKey();
      _noteViewed(currentKey);
    }
    if (overview && !_wasOverview) _overviewEpoch++;
    _wasOverview = overview;
    _markCurrentSeen();
    _noteLastTerm();
    if (embeds) _remap();
    // The session list has nothing to show once the last session is gone, unless it lists layouts.
    if (corner == Corner.sessions && _entries.isEmpty && _layout.loaded == null && panes.layouts.isEmpty) {
      corner = null;
    }
    // On a phone the 需要你 button is gone in a scope with nothing waiting (a switch, or the last need there
    // resolving): its popover must not stay open behind it. A computer keeps the button (it holds 「圆桌 ›」, rt-entry).
    if (corner == Corner.needs && phoneForm && scope.filters && scopedNeeds.isEmpty) corner = null;
    _watchNeedsCorner();
    _showDetachedInScope();
    _trackAttention();
    // Focus never stays on a session that is no longer current (mid-move, the old one is on the stage).
    if (pictureFocused != null && (currentRemote?.sid ?? current?.sid) != pictureFocused) {
      appLatch.releaseAll(); // the old session's modifiers go up while its row still has its sid
      _blur();
    }
    _focusNewTerm();
    _raiseStagedSession();
    _syncPolicy();
    _syncDesktopTimer();
    // Every change of the current session or of detach state ends in a notify.
    _applyFps();
    _syncTermFiles();
    _syncClipboard();
    super.notifyListeners();
  }

  // ---- the clipboard between this device and the session in use (SF-261212-04) ----

  bool _appInFront = true;
  AppLifecycleListener? _clipboardLife;
  (Object?, Object?, ClipKeys, bool, bool)? _clipboardSent;
  Object? _termClipboardSent;

  /// This app in front or not: only in front is a remote window in use.
  void clipboardLifecycle(AppLifecycleState s) {
    _appInFront = s == AppLifecycleState.resumed;
    _syncClipboard();
    // Back in front on a session: the owner is up (host roles and maze spec §8).
    _touchOwnerSeen();
  }

  /// Tells the ports which session is in use: the live one on the stage while this app is in front. A detached
  /// window's runner judges that window itself.
  void _syncClipboard() {
    if (_disposed) return;
    final r = _appInFront && !_appLocked ? _onStageRecord : null;
    final live = r != null && r.phase == Phase.live && r.sid != null && !(remote[r.sid]?.detached ?? false);
    final term = live && isTermApp(r.app) ? r.sid : null;
    if (term != _termClipboardSent) {
      _termClipboardSent = term;
      termPort?.clipboardActive(term);
    }
    Object? sid, carrier;
    var keys = ClipKeys.mac;
    var clipSet = false, clipMenu = false;
    if (live && !isTermApp(r.app)) {
      sid = carrier = r.sid;
      // One clipboard for the machine: another screen's session uses the main screen's.
      if (isDesktopScreen(r.app)) {
        for (final m in _records.values) {
          if (m.id == r.id && m.app == 'desktop:' && m.phase == Phase.live && m.sid != null) carrier = m.sid;
        }
      }
      keys = switch (deviceOs(r.id)) {
        DeviceOs.windows => ClipKeys.windows,
        DeviceOs.linux || DeviceOs.omarchy => ClipKeys.linux,
        _ => ClipKeys.mac,
      };
      final caps = probes[r.id]?.apps?.capabilities;
      clipSet = caps?['clip_set'] == true;
      // SF-261212-06: it holds text for its right-click menu's 「粘贴」 (an older host would drop the link).
      clipMenu = caps?['clip_menu'] == true;
    }
    final next = (sid, carrier, keys, clipSet, clipMenu);
    if (next == _clipboardSent) return;
    _clipboardSent = next;
    port?.clipboardActive(sid, carrier: carrier, keys: keys, clipSet: clipSet, clipMenu: clipMenu);
  }

  // ---- phone form ----
  bool _phoneForm = false;
  bool _phoneInSession = false;

  /// The window is in the phone form (short side under the fold): A's window is never resized meanwhile.
  bool get phoneForm => _phoneForm;

  /// In the phone form and inside a session (not on the home): only then is a picture or terminal on show.
  bool get phoneInSession => _phoneInSession;

  void setPhone({required bool form, bool inSession = false}) {
    if (form == _phoneForm && inSession == _phoneInSession) return;
    final entering = form && !_phoneForm;
    final leaving = !form && _phoneForm;
    _phoneForm = form;
    _phoneInSession = inSession;
    if (entering) {
      // A judgement still waiting would resize A from a Pad stage that is gone.
      for (final rs in remote.values) {
        rs.policy.cancel();
      }
      panel = null;
      corner = null;
      overview = false;
      logs = false;
    }
    if (leaving) {
      // A size taken in the phone form was never sent: the Pad's next stage size is judged afresh (F11).
      for (final rs in remote.values) {
        rs.policy.forget();
      }
    }
    _applyFps();
    notifyListeners();
  }

  // ---- overview ----
  /// The stage shows the overview wall instead of the current session's picture.
  bool overview = false;

  /// The user's open/fold of the overview's 本机 column this run; null until they touch it. Kept for this run only,
  /// so leaving 全景 for an app and coming back keeps what they chose.
  bool? localColumnPick;

  /// Whether 本机 shows open: the user's pick, else open while someone is connected in ([inbound]) or a text
  /// terminal opened through rapp runs here ([terms]); both always false on iPad/Duo, which have no local service.
  bool localColumnOpen({required bool inbound, bool terms = false}) => localColumnPick ?? (inbound || terms);

  /// 全景: remote device [id] is folded to a strip (kept in gui.json across runs). The user folded it, so it is left
  /// alone (SF-261212-11): nothing connects to it or reads it by itself, nothing of it is in 需要你, the queue or the
  /// tray and Dock menus. 本机 is never in the list (it folds by itself and goes on as before).
  bool deviceFolded(String id) => prefs.foldedDevices.contains(id);

  /// What a page about a folded device says in place of what it would read from it.
  static String get foldedWords => uiMNow.msFolded;

  /// The lamp of device [id]'s link for the lists of devices: a folded one is not connected, so it has none to show.
  Lamp lampOf(String id) => deviceFolded(id) ? Lamp.notOpened : probes[id]?.lamp ?? Lamp.connecting;

  /// Folds remote device [id]'s column on 全景 to a strip ([_leaveDevice]), or opens it again; saved at once. Opening
  /// it is 「重连」 ([reconnectDevice]), the same action as in the device's menu.
  void foldDevice(String id, bool fold) {
    if (!fold) {
      if (deviceFolded(id)) unawaited(reconnectDevice(id));
      return;
    }
    if (!prefs.foldedDevices.add(id)) return;
    // The hub first: the closes below come after it, so nothing it does about them dials the device.
    hub?.fold(prefs.foldedDevices);
    _leaveDevice(id);
    _save();
  }

  /// 全景: device [key] (`local` for 本机) dropped on device [target]: it takes that one's place ([movedDeviceOrder]).
  /// [shown]: the keys on the wall in their order. Kept in gui.json on this device only; the hub never hears of it.
  void moveDevice(String key, String target, List<String> shown) {
    final next = movedDeviceOrder(prefs.deviceOrder, shown, key, target);
    if (listEquals(next, prefs.deviceOrder)) return;
    prefs.deviceOrder
      ..clear()
      ..addAll(next);
    _save();
  }

  /// Takes [id] off the folded devices (the hub hears it before anything asked after); whether it was folded.
  bool _unfold(String id) {
    if (!prefs.foldedDevices.remove(id)) return false;
    hub?.fold(prefs.foldedDevices);
    _save();
    return true;
  }

  /// The user asked for something on device [id] (a session, a terminal): a folded device opens first, as 「重连」.
  void _openForUser(String id) {
    if (deviceFolded(id)) unawaited(reconnectDevice(id));
  }

  /// Each device's folds, bumped by [_leaveDevice]: a session open asked before the last fold is not wanted when it
  /// answers ([_connect]).
  final Map<String, int> _foldEpoch = {};

  /// Lets go of device [id], just folded, as the background lets go of every device (spec §9.1): each live or
  /// connecting session freezes on its last frame and closes ([deviceFoldedReason]; 「重连」 opens them again), no
  /// automatic try waits, and what was read of the device is forgotten, so nothing shows it as it was.
  void _leaveDevice(String id) {
    _foldEpoch[id] = (_foldEpoch[id] ?? 0) + 1;
    final h = hub;
    for (final r in _reroutes.keys.where((r) => r.id == id).toList()) {
      _rerouteFailed(r); // the old session of a move is the one that closes below
    }
    for (final r in _records.values.toList()) {
      if (r.id != id || _records[r.key] != r || r.ending) continue;
      _stopRetry(r);
      if (r.phase == Phase.disconnected) continue;
      final sids = {?r.sid, ?r.lastSid};
      _disconnect(r, deviceFoldedReason, retry: false);
      for (final sid in sids) {
        if (h == null || !_hubHas(sid)) continue;
        _quiet.add(sid);
        h.close(sid, reason: 'background');
      }
    }
    probes.remove(id);
    _seenOnline.remove(id);
    _offlineSince.remove(id);
    _forgetHostConfig(id);
    // Its first terminal list after it opens again is a starting point, not news.
    _psDevices.remove(id);
    _psSeen.removeWhere((k, _) => k.startsWith('$id\n'));
    _remap();
  }

  void openLocalColumn(bool open) {
    if (localColumnPick == open) return;
    localColumnPick = open;
    notifyListeners();
  }

  /// The 日志 screen fills the stage (reached from 访问记录's 更多); no session is on stage meanwhile.
  bool logs = false;

  void openLogs() {
    logs = true;
    panel = null;
    _blur();
    notifyListeners();
  }

  void closeLogs() {
    if (!logs) return;
    logs = false;
    notifyListeners();
  }

  /// 全景 (⌃⌘O). With 日志 open it closes them and ends on 全景, whichever screen they were opened from.
  void toggleOverview() {
    if (canvasShown) {
      // The canvas fills the main area: 全景 is what comes back.
      _showOverview();
      notifyListeners();
      return;
    }
    overview = logs || !overview;
    logs = false;
    if (overview) _blur();
    notifyListeners();
  }

  /// The stage comes to the front: 全景, 日志 and the side panel give way. Every pick that changes what the stage
  /// shows (a session, a layout) goes through here, or it lands behind 全景 and looks like it did nothing.
  /// No notify.
  void _showStage() {
    panel = null;
    overview = false;
    logs = false;
    _leaveCanvas();
  }

  /// 全景 comes to the front: 日志 and the side panel give way, and any focused picture blurs.
  /// No notify.
  void _showOverview() {
    panel = null;
    overview = true;
    logs = false;
    _leaveCanvas();
    _blur();
  }

  /// How many windows (tabs) [key]'s session has; 0 for an unknown or unstarted one.
  /// The title of the window a session shows now (its current tab); null when it is not open here, shows no window
  /// or the window has no title.
  String? windowTitleOf(String key) {
    final r = _records[key];
    final rs = r == null ? null : _stageRemote(r);
    if (rs == null) return null;
    final cur = rs.tabs.current;
    final w = rs.tabs.tabs.where((w) => w.id == cur).firstOrNull ?? rs.tabs.tabs.firstOrNull;
    final title = w == null ? null : shownWindowTitle(r!.id, r.app, w.title).trim();
    return title == null || title.isEmpty ? null : title;
  }

  /// A window's [title] on [device]'s session of [app] as rApp shows it: a desktop's names the device by [deviceName],
  /// not by the computer name the device put in it (SF-261212-18); any other title as the device sent it.
  String shownWindowTitle(String device, String app, String title) =>
      isDesktopApp(app) ? desktopWindowTitle(deviceName(device), title) : title;

  /// A text terminal's row on [device] (its name, its program's title, who watches); null when not listed.
  TermRow? termRowFor(String device, String app) {
    if (!isTermApp(app)) return null;
    return hub?.termLists[device]?.terms.where((r) => r.id == app).firstOrNull;
  }

  /// The AI CLI in front of text terminal [term] on [device] (this machine's too), and the model it is on, as the
  /// device reads it (model-tier spec §4); null when none is, or the terminal is not listed.
  AiRun? termAiOf(String device, String term) {
    if (!isTermApp(term)) return null;
    return _termListOf(device)?.terms.where((r) => r.id == term && !r.dead).firstOrNull?.ai;
  }

  /// The tiers device [deviceId]'s Host confirmed (its 模型策略, model-tier spec §5), for the model marks of the cards
  /// of that device: the rows its Host component's list item carries (`detail.models`, only once the owner confirmed
  /// them); null: the table's own tiers.
  ModelPolicy? modelPolicyOf(String deviceId) {
    final comps = deviceId == localLoadId ? monitor?.components : hub?.components[deviceId];
    final detail = comps?.where((c) => c['id'] == 'host').firstOrNull?['detail'];
    final rows = detail is Map ? detail['models'] : null;
    final table = ModelTable.current;
    final was = _policies[deviceId];
    // A new list brings new rows: the same ones are the same policy.
    if (was != null && identical(was.rows, rows) && identical(was.table, table)) return was.policy;
    final p = table == null ? null : policyOfRows(table, rows);
    _policies[deviceId] = (rows: rows, table: table, policy: p);
    return p;
  }

  /// Each device's policy, and the rows and table it was made of.
  final _policies = <String, ({Object? rows, ModelTable? table, ModelPolicy? policy})>{};

  int windowsOf(String key) {
    final r = _records[key];
    final rs = r == null ? null : _stageRemote(r);
    return rs?.tabs.tabs.length ?? 0;
  }

  /// The writing panel of the session on the stage is open (the back key closes it before it leaves the stage).
  bool get composerOpen => !overview && !logs && (currentRemote?.composer.open ?? false);

  /// Closes the stage session's writing panel; the text stays. Does nothing when it is already closed.
  void closeComposer() {
    if (!composerOpen) return;
    currentRemote?.composer.collapse();
  }

  /// Ctrl+Enter: the panel opens with the caret; from the picture the caret comes back to the
  /// editor; from the editor the keys go to the picture (the panel stays). A frozen picture takes
  /// no keys: the caret stays in the editor (offline-freeze spec).
  void composerKey() {
    final rs = currentRemote;
    if (overview || logs || rs == null || !rs.composerAllowed) return; // no panel in the overview to take the caret
    final c = rs.composer;
    if (c.barShown) {
      // ⌃⏎ on the bar: the writing panel, with the same text, caret and undo (inline-ime §4.2).
      c.expandBar();
      c.wantFocus();
    } else if (!c.open) {
      c.open = true;
      c.wantFocus();
    } else if (!c.editorFocused) {
      c.wantFocus();
    } else if (!sendBlocked(rs.sid)) {
      c.releaseFocus();
      if (!rs.detached) focusPicture(rs.sid);
    }
  }

  // ---- picture focus (R15, R24) ----
  /// Native blur arrives after the frame that requested it. Let Picture retry its focus guard.
  void composerFocusChanged(RemoteSession session, bool focused) {
    session.composer.editorFocused = focused;
    final keep = focused && session.composer.keepImeOnFocus;
    if (focused) session.composer.keepImeOnFocus = false;
    imeIntent?.focus(session.sid, focused, keepIme: keep);
    _barFocused(session, focused);
    if (focused) {
      // 用远端输入法 stays as it is: the send itself switches A to English (prepareInput).
      session.setAutoEnglish(!session.remoteIme);
      blurPicture();
    } else if (pictureFocused == session.sid) {
      notifyListeners();
    }
  }

  // ---- 就地写作条 (inline-ime spec) ----

  /// What the macOS runner was last told: the session whose bar has the caret, and the terminal whose stage has the
  /// keys with its bar allowed.
  Object? _barFocusSent, _termFocusSent;

  /// The runner holds the voice hotkey in a bar with the caret as on the picture (inline-ime §4.5).
  void _barFocused(RemoteSession rs, bool focused) {
    if (defaultTargetPlatform != TargetPlatform.macOS) return;
    final sid = focused && rs.composer.barShown ? rs.sid : (_barFocusSent == rs.sid ? null : _barFocusSent);
    if (sid == _barFocusSent && focused == (sid != null)) return;
    _barFocusSent = sid;
    port?.barFocus(sid, voice: sid != null && voice != null);
  }

  /// The inline bar may open on a key typed with a Chinese local input method: the panel is allowed, 用远端输入法 is
  /// off, and the session is on the stage. Offline too: the words wait in the bar (inline-ime §4.4).
  /// INLINE-BAR: the one gate of the bar. Off ([inlineBarOn]), no stage opens it and the macOS runner holds no key.
  bool barAllowed(RemoteSession rs) => inlineBarOn && rs.composerAllowed && !rs.remoteIme && !rs.detached;

  /// [rs]'s terminal stage took ([on]) or lost the keys: the macOS runner holds the opening key for its bar.
  void termKeys(RemoteSession rs, bool on) {
    if (defaultTargetPlatform != TargetPlatform.macOS) return;
    final sid = on && barAllowed(rs) ? rs.sid : (_termFocusSent == rs.sid ? null : _termFocusSent);
    if (sid == _termFocusSent) return;
    _termFocusSent = sid;
    port?.termFocus(sid);
  }

  /// ⌃C on the bar (inline-ime §4.3): A gets it as a key, the terminal as Ctrl-C.
  void interruptRemote(RemoteSession rs) {
    if (termPort?.owns(rs.sid) == true) {
      termPort!.sendKeys(rs.sid, const ['Ctrl-c']);
      rs.termSent?.call();
    } else {
      portOf(rs.sid)?.key(rs.sid, _kVkC, _cgControl);
    }
  }

  static const _kVkC = 8, _cgControl = 1 << 18;

  /// The local input source as last read: ASCII or not; null while unknown (it counts as ASCII). Windows and Linux
  /// terminals read it ([refreshLocalAscii]); on macOS the runner reads it itself, at the key.
  bool? localAscii;
  DateTime? _asciiAt;
  bool _asciiReading = false;

  /// Reads the local input source again, at most every 300 ms.
  void refreshLocalAscii() {
    final ime = imeIntent?.ime;
    if (ime == null || _asciiReading) return;
    final now = DateTime.now();
    if (_asciiAt != null && now.difference(_asciiAt!) < const Duration(milliseconds: 300)) return;
    _asciiAt = now;
    _asciiReading = true;
    ime.current().timeout(const Duration(milliseconds: 500)).then((c) => localAscii = c?.ascii, onError: (Object _) {
      localAscii = null;
    }).whenComplete(() => _asciiReading = false);
  }

  /// A key typed with a Chinese local input method on [rs]'s terminal stage where no runner holds the key (Windows,
  /// Linux): the bar (or the panel) opens and [ch] goes in as typed, with no replay (type-to-compose's Linux rule).
  void openTermBar(RemoteSession rs, String ch) {
    rs.openInline();
    rs.composer.typeLetters(ch);
    if (rs.composer.barShown) _tagBar(rs);
  }

  /// The label for the bar now opening for [rs]: the input method's name when it is one people know (豆包…).
  void _tagBar(RemoteSession rs) {
    final ime = imeIntent?.ime;
    if (ime == null) return;
    ime.current().timeout(const Duration(milliseconds: 500)).then((c) {
      if (rs.composer.barShown) rs.composer.tagBar(barTagOf(c?.id));
    }, onError: (Object _) {});
  }

  /// Bumped when the terminal stage of [termFocusSid] should take the keyboard; the stage follows it.
  int termFocusTick = 0;
  Object? termFocusSid;

  // The live terminal last put on the stage: a different one (opened, switched to, reconnected) takes the keys.
  Object? _stagedTerm;

  void _wantTermFocus(Object sid) {
    termFocusSid = sid;
    termFocusTick++;
  }

  void _focusNewTerm() {
    final r = currentRecord, rs = currentRemote;
    final live = r != null && r.phase == Phase.live && r.lastSid == null;
    final sid = live && rs != null && termPort?.owns(rs.sid) == true ? rs.sid : null;
    if (sid == _stagedTerm) return;
    _stagedTerm = sid;
    if (sid != null) _wantTermFocus(sid);
  }

  /// The session whose picture has keyboard focus: its keys go to A (the runner routes them).
  Object? pictureFocused;

  /// The app key row's sticky modifiers (iPad spec §8.3): one for the stage, released whenever the keys move to
  /// another session. [ModifierLatch.releaseAll] is also what going to the background calls.
  final appLatch = ModifierLatch();

  /// A press on [sid]'s picture: keys go to A from now on.
  void focusPicture(Object sid) {
    if (_appLocked || overview || logs || !_liveSid(sid)) return;
    // A press on the picture or terminal folds its bar; the words stay as the draft (inline-ime §4.2).
    final bar = remote[sid]?.composer;
    if (bar != null && bar.barShown) bar.collapse();
    if (termPort?.owns(sid) == true) {
      // A terminal's keys are the stage's own (its Focus), not the runner's.
      _wantTermFocus(sid);
      notifyListeners();
      return;
    }
    panelHolds = null;
    if (pictureFocused == sid) return;
    if (pictureFocused != null) appLatch.releaseAll(); // the keys move to another session
    pictureFocused = sid;
    _sendFocus(sid);
    notifyListeners();
  }

  /// The session whose writing panel took the keys from its picture by a press on it (or by taking
  /// the caret): while that panel is open the picture does not take them back by itself.
  Object? panelHolds;

  /// A press on [rs]'s writing panel, or its editor taking the caret: keys stay with the panel.
  void holdForPanel(RemoteSession rs) {
    panelHolds = rs.sid;
    blurPicture();
  }

  /// The 语音快捷键 row is recording a key: the picture must not take the keys back meanwhile.
  bool voiceHotkeyRecording = false;

  /// What the runner was last told about [pictureFocused]'s compose (type-to-compose).
  bool _composeSent = false;

  /// A letter on [sid]'s picture opens the writing panel: an app window on the stage whose panel is
  /// allowed (no `noComposer` rule) and whose app has `typeToCompose` on, until a letter-opened panel is closed unused
  /// ([RemoteSession.composeArmed]), and not while 「用远端输入法」 is on (inline-ime §4.7). Never rApp's own terminal.
  bool _composeFor(Object sid) {
    final rs = remote[sid];
    if (rs == null || rs.detached || termPort?.owns(sid) == true) return false;
    return rs.composerAllowed && rs.profile.typeToCompose && rs.composeArmed && !rs.remoteIme;
  }

  /// What the runner was last told about [pictureFocused]'s voice.
  bool _voiceSent = false;

  /// Hold-to-talk on [sid]'s picture (macOS, Linux): an app window on the stage. The text area open or not, as a
  /// mouse hold on 语音 (and iOS): its editor taking the keys blurs the picture, which keeps the gate off them.
  bool _voiceFor(Object sid) {
    if ((defaultTargetPlatform != TargetPlatform.macOS &&
            defaultTargetPlatform != TargetPlatform.linux &&
            defaultTargetPlatform != TargetPlatform.windows) ||
        voice == null) {
      return false;
    }
    final rs = remote[sid];
    if (rs == null || rs.detached || termPort?.owns(sid) == true) return false;
    return rs.composerAllowed;
  }

  /// What the runner was last told about [pictureFocused]'s inline bar.
  bool _barSent = false;

  /// A key typed with a Chinese local input method on [sid]'s picture opens the inline bar (or the panel): an app
  /// window on the stage of the macOS runner, its panel allowed, 用远端输入法 off (inline-ime §4.3).
  bool _barFor(Object sid) {
    if (defaultTargetPlatform != TargetPlatform.macOS) return false;
    final rs = remote[sid];
    if (rs == null || termPort?.owns(sid) == true) return false;
    return barAllowed(rs);
  }

  void _sendFocus(Object sid) {
    _composeSent = _composeFor(sid);
    _voiceSent = _voiceFor(sid);
    _barSent = _barFor(sid);
    portOf(sid)?.pictureFocus(sid, compose: _composeSent, voice: _voiceSent, bar: _barSent);
  }

  /// A session changed (profile, current tab, remoteIme): the focused picture's compose is sent again if it moved.
  void _syncCompose() {
    final term = remote[_termFocusSent];
    if (term != null && !barAllowed(term)) termKeys(term, false);
    for (final rs in remote.values) {
      if (!rs.detached) continue;
      final want = rs.composerAllowed && rs.profile.typeToCompose && rs.composeArmed && !rs.remoteIme;
      if (_detachedComposeSent[rs.sid] != want) _syncHidden(rs);
    }
    final sid = pictureFocused;
    if (sid == null ||
        (_composeFor(sid) == _composeSent && _voiceFor(sid) == _voiceSent && _barFor(sid) == _barSent)) {
      return;
    }
    _sendFocus(sid);
  }

  /// ⌘V / Ctrl+Shift+V on [rs]'s terminal stage (K4): one line of clipboard text goes in as a paste (no Return);
  /// text with line breaks, an image and files open the writing panel, which gets them by its own rules and takes the
  /// caret. With the writing panel off for this session ([RemoteSession.composerAllowed]) there is no panel to open, so
  /// text with line breaks goes in as one paste too. Where no attachment can be taken, an image and files are the text that
  /// came with them.
  /// [TermPasted.sent] when the text went to the terminal itself (input, as a key is: H3, K6);
  /// [TermPasted.note] says why a paste did not go in.
  Future<TermPasted> termPaste(RemoteSession rs) async {
    final tp = termPort;
    if (tp == null || !tp.owns(rs.sid)) return const TermPasted();
    final c = rs.composer;
    bool takes() => rs.composerAllowed && tp.attachKinds(rs.sid).isNotEmpty;
    late final Future<ClipboardRead> read;
    final of = Object();
    void intoPanel(Future<ClipboardRead> read) {
      c.open = true;
      c.wantFocus();
      unawaited(c.applyPending(tp.pasteRead(rs.sid, read, of: of)));
    }

    // Files that are still being got: the panel opens now, and says so.
    var early = false;
    read = tp.clipboard(coming: () {
      if (early || sendBlocked(rs.sid) || !takes()) return;
      early = true;
      intoPanel(read);
      c.attachmentsComing(of);
    });
    var (:copy, :why) = await read;
    if (early) return const TermPasted();
    // A drop during the clipboard read: nothing goes out after it.
    if (sendBlocked(rs.sid)) {
      tp.dropCopies(copy);
      return const TermPasted();
    }
    final attaches = copy != null && (copy.kind == 'image' || copy.files.isNotEmpty);
    if ((attaches || (copy == null && why != null)) && !takes()) {
      tp.dropCopies(copy);
      final text = await clipboardText();
      if (sendBlocked(rs.sid)) return const TermPasted();
      if (text == null || text.isEmpty) return TermPasted(note: why ?? termNoText);
      copy = SessionCopy('text', text: text);
      why = null;
    }
    if (copy == null && why != null) return TermPasted(note: why);
    switch (copy) {
      case SessionCopy(kind: 'text', :final text?) when text.isNotEmpty:
        if (!rs.composerAllowed || (!text.contains('\n') && !text.contains('\r'))) {
          final why = await tp.paste(rs.sid, text);
          return why == null ? const TermPasted(sent: true) : TermPasted(note: why);
        }
      case SessionCopy(kind: 'image') || SessionCopy(kind: 'files', files: [_, ...]):
        break;
      default:
        return const TermPasted();
    }
    intoPanel(Future.value((copy: copy, why: why)));
    return const TermPasted();
  }

  /// A press outside the picture (top bar, overlays): keys leave A for now. The picture takes them
  /// back once nothing else wants them (no text field, dialog or open menu): see `Picture`.
  void blurPicture() {
    if (_blur()) notifyListeners();
  }

  bool _blur() {
    if (pictureFocused == null) return false;
    pictureFocused = null;
    port?.pictureFocus(null);
    return true;
  }

  // ---- stage size (Ruling P2) ----
  Size? _lastStage;
  RemoteSession? _syncedRs;

  /// The stage is [s] big now. Only the single stage calls this; a layout's grid must not (it reports through
  /// [cellSize], via CellBody), so the size is not reported twice. Remembered, and given to the current session's resize policy.
  void stageSize(Size s) {
    _lastStage = s;
    // Frozen (offline): A never hears of it; the next session gets the latest size.
    if (currentRecord?.frozen != true) currentRemote?.policy.stage(s);
  }

  /// What each layout cell reported as its size, by session key. Only the focus cell's size ever reaches a
  /// resize policy (D13); the others wait here for their turn at the focus.
  final Map<String, Size> _cellSizes = {};

  /// The cell holding [key] is [s] big now. Remembered; given to the resize policy only when [key] is current.
  void cellSize(String key, Size s) {
    _cellSizes[key] = s;
    if (key != currentKey) return;
    _lastStage = s;
    if (currentRecord?.frozen != true) currentRemote?.policy.stage(s);
  }

  /// A tab was picked on the current session.
  void selectWindow(int id) {
    currentRemote?.selectWindow(id);
    notifyListeners();
  }

  RemoteWindow? _windowOf(RemoteSession rs) {
    for (final w in rs.windows) {
      if (w.id == rs.currentWindow) return w;
    }
    return null;
  }

  Object? _raisedStageSid;

  /// Switching the local stage must also activate A's app. picture_focus only
  /// routes B's keyboard; waiting for a click leaves wheel/trackpad input over
  /// whichever app was previously on top. Do this as soon as its table arrives,
  /// once per stage entry, not on every frame or focus-region update.
  void _raiseStagedSession() {
    final rs = currentRemote;
    final w = rs == null ? null : _windowOf(rs);
    if (overview || rs == null || rs.detached || !_liveSid(rs.sid) ||
        isTermApp(rs.appId) || termPort?.owns(rs.sid) == true || w == null) {
      _raisedStageSid = null;
      return;
    }
    if (_raisedStageSid == rs.sid) return;
    _raisedStageSid = rs.sid;
    portOf(rs.sid)?.selectWindow(rs.sid, w.id);
  }

  /// A session that became current gets the stage size; its policy always knows the current window.
  void _syncPolicy() {
    final rs = currentRemote;
    if (rs == null) {
      _syncedRs = null;
      return;
    }
    if (!identical(rs, _syncedRs)) {
      _syncedRs = rs;
      // A cell's size counts only while that session is in a loaded cell; else the single stage's.
      final s = (_layout.keys.contains(currentKey) ? _cellSizes[currentKey] : null) ?? _lastStage;
      if (s != null) rs.policy.stage(s);
    }
    // Detached, the stage is not A's window: nothing is judged until it is back (then at once).
    rs.policy.current(rs.detached ? null : _windowOf(rs));
  }

  // ---- off-stage frame rate (R6) ----
  /// `set_stream`'s `pinned`: A keeps to the choice even on a poor network (automatic saving off,
  /// spec 2026-11-14-rapp-network-status §6.1). A manual pick is the ceiling either way.
  bool get _pinned => !prefs.autoSaveTraffic;

  /// The (mode, fps, density, pinned, focus) last sent per started session, so nothing is sent twice.
  final Map<Object, (String, int, String, bool, bool)> _sentFps = {};

  /// Under 「智能」 A is asked for the focus region: not for a desktop session, and not for an app
  /// whose profile turned the focus pane off.
  /// In a layout only the focus cell asks (D17).
  bool _wantsFocus(RemoteSession rs, SessionRecord r) =>
      rs.choice.smart && !isDesktopApp(r.app) && rs.profile.focusPane && (_layout.loaded == null || tierOf(r.key) == CellTier.focus);

  /// The record whose picture is on the stage now; null when none is (overview, logs, hidden window, phone home).
  SessionRecord? get _onStageRecord => _stageOn ? currentRecord : null;

  /// Whether the stage can be seen at all (not covered by the overview or logs, window shown, not phone home).
  bool get _stageOn => !overview && !logs && _mainVisible && !(phoneForm && !phoneInSession);

  /// How [key] shows (D17). Without a layout: the current session is [CellTier.focus], the rest hidden. With
  /// one: the current session (the focus cell, or the peek) is focus; while a peek or the zoom covers the
  /// stage the other cells are hidden; else the other cells are visible; a session in no cell is hidden.
  /// A detached session is judged by its own window.
  CellTier tierOf(String key) {
    final r = _records[key];
    if (r == null) return CellTier.hidden;
    final rs = r.sid == null ? null : remote[r.sid];
    if (rs != null && rs.detached) return rs.windowVisible ? CellTier.focus : CellTier.hidden;
    if (_layout.loaded == null) {
      final onStage = _onStageRecord;
      return onStage != null && identical(r, onStage) ? CellTier.focus : CellTier.hidden;
    }
    // In a layout the view decides, not the focus cell's record: a focus cell with nothing open (ended,
    // offline, still opening) leaves the other cells drawn.
    if (!_stageOn) return CellTier.hidden;
    if (key == currentKey) return CellTier.focus;
    if (_layout.peekKey != null || _layout.view.zoom) return CellTier.hidden;
    return _layout.keys.contains(key) ? CellTier.visible : CellTier.hidden;
  }

  /// Whether the main window can be seen: false when it is minimized, hidden, fully covered or on
  /// another Space (macOS), or minimized (Linux). Its stage session then pauses too.
  bool get mainVisible => _mainVisible;
  bool _mainVisible = true;
  set mainVisible(bool v) {
    if (v == _mainVisible) return;
    _mainVisible = v;
    _applyFps();
    _syncTermFiles();
    _syncClipboard();
    if (v) _markCurrentSeen(again: true);
  }

  /// Sends each started session's effective rate when it differs from the last one sent: the
  /// chosen rate when it can be seen, 0 (paused) otherwise. `session.choice` is never changed.
  void _applyFps() {
    final p = port;
    if (p == null) return;
    _sentFps.removeWhere((sid, _) => !remote.containsKey(sid));
    // In overview no picture is on stage: every session runs at its off-stage rate (C4).
    for (final rs in remote.values) {
      final last = _sentFps[rs.sid];
      if (last == null) continue; // not started yet: its start carries the rate
      final r = _recordOfSid(rs.sid);
      if (r == null || !_reachable(r)) continue; // a dead sid never reaches the runner (R12)
      final tier = tierOf(r.key);
      final c = rs.choice;
      final sent = cellChoice(c, tier);
      final fps = effectiveFps(c, shown: tier != CellTier.hidden, sawFrame: rs.sawFrame,
          cap: tier == CellTier.visible ? visibleCellFps : null);
      // Pinned when the global traffic preference pins it. For a non-desktop session a
      // manual pick is only a ceiling (not a pin); desktop screens, however, share a
      // manual choice across siblings, so there a manual pin does pin the stream.
      // 「智能」 always saves traffic itself: never pinned, a desktop's manual pick included.
      final pin = !c.smart && (_pinned || (isDesktopApp(r.app) && rs.streamPinned));
      final focus = _wantsFocus(rs, r);
      rs.focusWanted = focus;
      final now = (sent.mode, fps, sent.density, pin, focus);
      if (now == last) continue;
      _sentFps[rs.sid] = now;
      portOf(rs.sid)!.setStream(rs.sid, sent.mode, fps, sent.density, pinned: pin, focus: focus);
    }
  }

  // ---- detach (R20, R21) ----
  /// Moves the current session from the stage into native windows; the runner answers with a
  /// `DetachedEvent`. The same sid and hub session throughout: nothing is reopened.
  final Set<Object> _detaching = {};
  bool isDetaching(Object sid) => _detaching.contains(sid);

  Future<void> detach() async {
    final rs = currentRemote;
    if (rs == null || rs.detached || rs.tabs.tabs.isEmpty || !_liveSid(rs.sid) || detachInLayout) return;
    await _detachSession(rs);
  }

  Future<void> _detachSession(RemoteSession rs) async {
    if (!_detaching.add(rs.sid)) return;
    rs.composer.handoff(true);
    try {
      final inline = portOf(rs.sid)?.supportsInlineNativeComposer == true;
      final text = await rs.composer.readDraft(inline: inline);
      // Put into a layout cell while the draft was read: it stays on the stage (§6.7a).
      final inCell = _layout.keys.contains(_recordOfSid(rs.sid)?.key);
      if (identical(remote[rs.sid], rs) && _liveSid(rs.sid) && !rs.detached && !inCell) {
        await portOf(rs.sid)?.detach(rs.sid, text: text, blocks: inline ? rs.composer.nativeBlocks : List.of(rs.composer.blocks));
      } else {
        rs.composer.handoff(false);
      }
    } catch (e) {
      rs.composer.handoff(false);
      hint = uiMNow.msDetachFailed('$e');
      notifyListeners();
    } finally {
      _detaching.remove(rs.sid);
    }
  }

  /// §6.7a: a detached session put into a layout cell comes back to the main window first. Loading a layout does
  /// not call this: a member detached before the load keeps its 「已分离」 placeholder.
  void _attachForCell(String key) {
    final r = _records[key];
    final rs = r == null ? null : _stageRemote(r);
    if (rs == null || !rs.detached || !_liveSid(rs.sid)) return;
    portOf(rs.sid)?.attach(rs.sid);
  }

  /// Puts the current session back on the stage.
  void attach() {
    final rs = currentRemote;
    if (rs == null || !_liveSid(rs.sid)) return;
    portOf(rs.sid)?.attach(rs.sid);
  }

  /// ⌃⌘D and the stream menu's 「分离成独立窗口」/「放回主窗口」.
  void toggleDetach() {
    final rs = currentRemote;
    if (rs == null) return;
    rs.detached ? attach() : detach();
  }

  /// The current session sits in a cell of the loaded layout, so it stays on the stage (§6.7a): the menu greys
  /// 「分离成独立窗口」 with 「在布局里，不能分离」. A peeked session is in no cell and can go. One already
  /// detached can still be put back.
  bool get detachInLayout {
    final rs = currentRemote;
    return rs != null && !rs.detached && _layout.keys.contains(currentKey);
  }

  /// Whether [toggleDetach] does anything now (the menu greys its item otherwise).
  bool get canToggleDetach {
    final rs = currentRemote;
    return rs != null && portOf(rs.sid)?.supportsDetach == true && _liveSid(rs.sid) && (rs.detached || rs.tabs.tabs.isNotEmpty) &&
        !detachInLayout;
  }

  // ---- hub state ----
  bool get hubUsable => hub != null && hub!.alive;

  String? get hubProblem {
    if (hub == null) return hubError ?? uiMNow.msHubUnavailable;
    if (!hub!.alive) return hub!.respawn != null ? uiMNow.msHubRestarting : uiMNow.msHubExited;
    return null;
  }

  // ---- panel ----
  void togglePanel([PanelTab tab = PanelTab.sessions]) {
    panel = panel == tab ? null : tab;
    notifyListeners();
  }

  /// Opens the panel on [tab]; already on it, it stays.
  void showPanel(PanelTab tab) {
    if (panel == tab) return;
    panel = tab;
    notifyListeners();
  }

  /// What the overview's wall shows only, picked on its counts row; null: everything. Kept until it is cleared
  /// (leaving 全景 or switching scope keeps it), not across a restart.
  WallFilter? get wallFilter => _wallFilter;
  WallFilter? _wallFilter;

  /// The counts row's 等你, 在忙/空闲 or 流量 block: on, or off when it is the one on.
  void toggleWallFilter(WallFilter f) {
    _wallFilter = _wallFilter == f ? null : f;
    notifyListeners();
  }

  void clearWallFilter() {
    if (_wallFilter == null) return;
    _wallFilter = null;
    notifyListeners();
  }

  /// The project the projects tab should scroll to; the tab clears it once it has.
  String? focusProject;

  /// Opens the projects tab on [id] (from the overview).
  void showProject(String id) {
    panel = PanelTab.projects;
    focusProject = id;
    notifyListeners();
  }

  void closePanel() {
    if (panel == null) return;
    panel = null;
    notifyListeners();
  }

  // ---- corners and needs ----
  void showCorner(Corner c) {
    if (corner == c) return;
    corner = c;
    if (c == Corner.sessions) peekCards();
    notifyListeners();
  }

  void toggleCorner(Corner c) {
    corner = corner == c ? null : c;
    if (corner == Corner.sessions) peekCards();
    notifyListeners();
  }

  // ---- 看一眼 (peek spec) ----

  /// A card is looked at again only this long after its last look.
  static const peekGap = Duration(seconds: 60);

  /// What a look learned stands this long; then the card says 没有打开 again until the next look.
  static const peekKept = Duration(minutes: 5);

  /// The last look at each streaming card not open here, by `id/app`.
  final Map<String, ({DateTime at, TermPs? ps, String? inUse})> _peeked = {};

  /// Devices with looks under way (one look at a time each: a look may open the app's worker there).
  final Set<String> _peekingOn = {};

  /// Devices older than peek: never asked again in this run.
  final Set<String> _peekUnsupported = {};

  /// What the last look at [app] on [device] learned, while it stands ([peekKept]); null: nothing known.
  ({DateTime at, TermPs? ps, String? inUse})? _peekOf(String device, String app) {
    final p = _peeked['$device/$app'];
    if (p == null || _now().difference(p.at) >= peekKept) return null;
    return p;
  }

  /// The sessions list opened: each streaming app card not open here (labelled, or open on another desk) on a device
  /// that is on line is looked at, unless it was within [peekGap]. A look never takes the app from anyone: the device
  /// says who has it, or reads the app's state quietly when nobody does.
  void peekCards() {
    final h = hub;
    if (h == null || !hubUsable) return;
    final now = _now();
    final due = <String, List<String>>{};
    for (final e in [...standbyEntries, ...elsewhereEntries]) {
      if (e.standby != Standby.open || isTermApp(e.app) || isDesktopApp(e.app)) continue;
      if (deviceOffline(e.id) || _peekUnsupported.contains(e.id) || _peekingOn.contains(e.id)) continue;
      final last = _peeked[e.key];
      if (last != null && now.difference(last.at) < peekGap) continue;
      final apps = due.putIfAbsent(e.id, () => []);
      if (!apps.contains(e.app)) apps.add(e.app);
    }
    for (final MapEntry(key: id, value: apps) in due.entries) {
      unawaited(_peekOn(id, apps));
    }
  }

  Future<void> _peekOn(String id, List<String> apps) async {
    _peekingOn.add(id);
    try {
      for (final app in apps) {
        final h = hub;
        if (h == null || !hubUsable || deviceOffline(id) || deviceFolded(id) || _disposed) return;
        final rules = stateRules.choose(app, profiles.resolve(app).stateRules)?.json ?? '';
        Map<String, dynamic> r;
        try {
          r = await h.peek(id, app, rules);
        } catch (_) {
          r = const {};
        }
        if (_disposed) return;
        if (r['unsupported'] == true) {
          _peekUnsupported.add(id);
          return;
        }
        final use = r['in_use'];
        String? inUse;
        if (use is Map) {
          final name = use['name'] is String ? use['name'] as String : '';
          final who = use['id'] is String ? _deviceNameOr(use['id'] as String, name) : name;
          inUse = who.isEmpty ? uiMNow.msAnotherDevice : who;
        }
        final st = r['state'] is String ? AppState.parse(r['state'] as String) : null;
        _peeked['$id/$app'] = (at: _now(), ps: inUse == null ? st?.ps : null, inUse: inUse);
        notifyListeners();
      }
    } finally {
      _peekingOn.remove(id);
    }
  }

  void closeCorner() {
    if (corner == null) return;
    corner = null;
    notifyListeners();
  }

  /// Devices that were seen online; only these count as dropped when they go offline.
  final Set<String> _seenOnline = {};

  /// Dropped devices and when (`_seq`) they dropped. A manual probe never touches it (R16).
  final Map<String, int> _offlineSince = {};

  /// When (`_seq`) each blocked-terminal ask (device, session, ps.question) was first seen; only orders [needs].
  final Map<String, int> _termNeedSeq = {};

  /// When (Unix seconds) each need was first seen, same keys as [_termNeedSeq] plus `sess\n…` and `dev\n…`.
  final Map<String, int> _needAt = {};

  int _firstSeen(String key) => _needAt.putIfAbsent(key, () => _now().millisecondsSinceEpoch ~/ 1000);

  /// The service's `since` for the need of terminal [session] on [id], else null.
  int? _serviceSince(String id, String session) {
    final sync = stateSync;
    if (sync == null || !_fromService) return null;
    for (final n in sync.needs) {
      final nid = n['id'] is String ? n['id'] as String : (n['fp'] is String ? sync.idOf(n['fp'] as String) : null);
      if (nid == id && n['session'] == session) {
        final since = n['since'];
        return since is num ? since.toInt() : null;
      }
    }
    return null;
  }

  /// Blocked terminals of devices this app does not read itself (dropped, or not listed), from the service; and
  /// GUI clients other apps inferred blocked, unless this app has the session live (it computes that one).
  Iterable<NeedItem> _serviceNeeds() sync* {
    final sync = stateSync!;
    final local = {...?hub?.termLists.keys}..removeAll(_offlineSince.keys);
    final hosts = {for (final h in hub?.hosts ?? const <HubHost>[]) h.id};
    for (final n in sync.needs) {
      final fp = n['fp'];
      final rawId = n['id'];
      final id = rawId is String ? rawId : (fp is String ? sync.idOf(fp) : null);
      final session = n['session'];
      if (id == null || session is! String || !hosts.contains(id)) continue;
      final ps = termPs({'state': 'blocked', 'kind': n['kind'], 'app': n['app'], 'msg': n['msg']});
      if (ps == null) continue;
      final row = fp is String ? sync.session(fp, session) : null;
      final since = n['since'];
      final seq = n['seq'];
      if (n['src'] == 'app') {
        final key = '$id/$session';
        // Any record of it here (live, dropped, reconnecting): this app computes that one itself.
        if (_records.containsKey(key)) continue;
        final title = _text(row?['name']) ?? _text(n['name']) ?? session;
        yield NeedItem(NeedKind.app, key, uiMNow.msAtSaysGuessed(title, deviceName(id), termAskWord(ps)), seq is num ? seq.toInt() : 0,
            askKind: askKindOf(ps), device: id, title: title, at: since is num ? since.toInt() : 0, greyWord: deviceOffline(id) ? deviceOfflineWord : null);
        continue;
      }
      if (local.contains(id)) continue;
      final nm = _text(row?['title']) ?? _text(row?['name']) ?? _text(n['title']) ?? _text(n['name']) ?? session;
      final host = row?['host'] ?? n['host'];
      final title = termDisplayName(nm, host is String ? host : null);
      yield NeedItem(NeedKind.terminal, session, _termNeedText(title, id, ps, null), seq is num ? seq.toInt() : 0,
          raw: _termNeedRaw(ps), askKind: _termNeedAskKind(ps, null),
          device: id, title: title, at: since is num ? since.toInt() : 0, greyWord: offlineWord(id, session),
          sit: 'term\n$id\n$session\n${seq is num ? seq.toInt() : 0}');
    }
  }

  /// The sentence of a blocked terminal's row. A card of rapp says first that it asks for a permission: who wants to
  /// run what, where (answer-in-place spec §2); it needs the device's list [row] (a service row carries no card).
  String _termNeedText(String title, String device, TermPs ps, TermRow? row) {
    final by = row?.card?.byWord;
    final head = ps.msg;
    if (ps.app == 'rapp' && row?.card?.plain == true && head != null && head.isNotEmpty) return row!.card!.headline(head) ?? head;
    final what = ps.ask?.line;
    if (ps.app == 'rapp' && by != null && what != null && what.isNotEmpty) return uiMNow.msNeedRappRun(by, title, what);
    final said = ps.msg == null || ps.msg!.isEmpty || ps.app == 'rapp' || ps.ask != null ? null : cleanAgentLine(ps.msg!);
    return uiMNow.msAtSays(title, deviceName(device), termAskWord(ps, msg: said));
  }

  /// What [_termNeedText] says the ask waits for: the kind when its words come from [termAskWord], else null.
  String? _termNeedAskKind(TermPs ps, TermRow? row) {
    final head = ps.msg;
    if (ps.app == 'rapp' && row?.card?.plain == true && head != null && head.isNotEmpty) return null;
    final what = ps.ask?.line;
    if (ps.app == 'rapp' && row?.card?.by != null && what != null && what.isNotEmpty) return null;
    return askKindOf(ps);
  }

  /// What the program said, when its row shows a cleaned-up version of it ([cleanAgentLine]); else null.
  String? _termNeedRaw(TermPs ps) {
    final m = ps.msg;
    if (m == null || m.isEmpty || ps.app == 'rapp' || ps.ask != null) return null;
    return plainRaw(m, cleanAgentLine(m));
  }

  /// Everything waiting for the person, newest first, but what 忽略 or 这类以后不提醒 put in 「已忽略」 ([quietNeeds]).
  /// Handled things leave on their own.
  List<NeedItem> get needs => _splitNeeds().active;

  /// 「已忽略」: what is waiting but was ignored, or is of a kind the person said not to be told about.
  List<NeedItem> get quietNeeds => _splitNeeds().quiet;

  ({List<NeedItem> active, List<NeedItem> quiet}) _splitNeeds() {
    // A folded device's are not shown, not even under 已忽略, until it is opened again (SF-261212-11).
    final all = [..._allNeeds().where((n) => !_ofFolded(n))];
    _watchNeeds(all);
    final active = <NeedItem>[], quiet = <NeedItem>[];
    for (final n in all) {
      (_isQuiet(n) ? quiet : active).add(n);
    }
    return (active: active, quiet: quiet);
  }

  List<NeedItem> _allNeeds() {
    final seen = <String>{};
    final out = <NeedItem>[
      // Taken over by another device: nothing to tell; its card still offers 拿回来 when the person goes to it.
      for (final r in _records.values)
        if (r.phase == Phase.disconnected && !takenOver(r.reason))
          NeedItem(NeedKind.session, r.key, uiMNow.msNeedSessionDropped(r.appName, deviceName(r.id), disconnectWord(r.reason)), r.seq,
              sessionApp: r.appName, sessionWhy: disconnectWord(r.reason),
              reconnectWord: reconnectLabel(r.reason), at: _firstSeen('sess\n${r.key}'), password: needsPassword(r.reason)),
      for (final h in hub?.hosts ?? const <HubHost>[])
        if (_seenOnline.contains(h.id) && _offlineSince.containsKey(h.id))
          NeedItem(NeedKind.device, h.id,
              _wantsPassword(h.id) ? uiMNow.msNeedDevicePassword(deviceName(h.id)) : uiMNow.msNeedDeviceOffline(deviceName(h.id)),
              _offlineSince[h.id]!, at: _firstSeen('dev\n${h.id}'), password: _wantsPassword(h.id)),
      // A device that dropped keeps its last list; its terminals cannot be opened, so they are not asks.
      for (final e in hub?.termLists.entries ?? const <MapEntry<String, TermList>>[])
        if (!_offlineSince.containsKey(e.key))
         for (final r in e.value.terms)
          // A 小弟's question goes to the Host unless only a person may answer it; one in a terminal handed to the Host
          // always comes here, the Host cannot answer it (adopt-term spec §2.1.4).
          if (!r.dead &&
              r.ps?.state == 'blocked' &&
              !(hostWhoseOf(r, e.value.terms, e.key) == HostWhose.host && !isAskLike(r.ps!)))
            () {
              final key = '${e.key}\n${r.id}\n${r.ps!.question}';
              seen.add(key);
              final title = termDisplayName(r.shown, r.host);
              return NeedItem(NeedKind.terminal, r.id, _termNeedText(title, e.key, r.ps!, r),
                  _termNeedSeq.putIfAbsent(key, () => ++_seq),
                  raw: _termNeedRaw(r.ps!), askKind: _termNeedAskKind(r.ps!, r),
                  device: e.key, title: title, at: _serviceSince(e.key, r.id) ?? _firstSeen(key), sit: 'term\n$key');
            }(),
      // An app whose screen shows a sure block waits for the person; a guess (or out-of-date rules) does not.
      for (final r in _records.values)
        if (r.phase == Phase.live && r.sid != null && remote[r.sid]?.inferredNeed == true)
          () {
            final key = 'app\n${r.key}';
            seen.add(key);
            return NeedItem(NeedKind.app, r.key,
                uiMNow.msAtSays(r.appName, deviceName(r.id), termAskWord(remote[r.sid]!.inferredPs!)),
                _termNeedSeq.putIfAbsent(key, () => ++_seq), at: _firstSeen(key), askKind: askKindOf(remote[r.sid]!.inferredPs!));
          }(),
      // A load warning on an online device (device-load §8); a rise comes first again.
      for (final MapEntry(key: id, value: l) in deviceLoads.entries)
        for (final w in l.warnings)
          if (w.level != LoadLevel.normal)
            () {
              final key = 'load\n$id\n${w.item}\n${w.level.name}';
              seen.add(key);
              return NeedItem(NeedKind.resource, '$id\n${w.item}', '${loadDeviceName(id)} ${w.text}',
                  _termNeedSeq.putIfAbsent(key, () => ++_seq),
                  device: id, title: w.item, at: _firstSeen(key), level: w.level);
            }(),
    ];
    // This machine's components.json is unreadable: one row, until it is saved again (components spec §6).
    if (caps.hasService && monitor?.status?.componentsUnreadable == true) {
      seen.add('components');
      out.add(NeedItem(NeedKind.component, 'components', componentsUnreadableText, 0, at: _firstSeen('components')));
    }
    out.addAll(_aiNeeds(seen));
    out.addAll(_hostSuggestNeeds(seen));
    out.addAll(_hostCronNeeds(seen));
    out.addAll(_pairedNewNeeds(seen));
    out.addAll(_modelTierNeeds(seen));
    out.addAll(_modelStopNeeds(seen));
    out.addAll(_keptStopNeeds(seen));
    if (_fromService) out.addAll(_serviceNeeds());
    for (final r in _records.values) {
      if (r.phase == Phase.disconnected) seen.add('sess\n${r.key}');
    }
    for (final h in hub?.hosts ?? const <HubHost>[]) {
      if (_seenOnline.contains(h.id) && _offlineSince.containsKey(h.id)) seen.add('dev\n${h.id}');
    }
    _termNeedSeq.removeWhere((k, _) => !seen.contains(k));
    _needAt.removeWhere((k, _) => !seen.contains(k));
    out.sort((a, b) => b.at != a.at ? b.at.compareTo(a.at) : b.seq.compareTo(a.seq));
    return out;
  }

  int get needCount => needs.length;

  /// Whether [n] is about a device the user folded.
  bool _ofFolded(NeedItem n) {
    final id = switch (n.kind) {
      NeedKind.device => n.target,
      NeedKind.session || NeedKind.app => _records[n.target]?.id ?? n.device,
      _ => n.device,
    };
    return id != null && deviceFolded(id);
  }

  /// Offline because it wants its password (需要密码 / 密码不对 / 对方改了密码).
  bool _wantsPassword(String id) => needsPassword(probes[id]?.error);

  /// The result of a probe or a presence event, for the lamp and the needs.
  void _setOnline(String id, bool online, {AppList? apps, String? error}) {
    final old = probes[id];
    if (online) {
      // Up again, or up for the first time this run: the canvases it has can be asked for now.
      if (!_seenUp(id)) canvasIndex.refreshSoon();
      _seenOnline.add(id);
      _offlineSince.remove(id);
      probes[id] = DeviceProbe(Lamp.active, uiMNow.msOnline, apps: apps ?? old?.apps);
    } else {
      _offlineSince.putIfAbsent(id, () => ++_seq);
      _forgetHostConfig(id);
      probes[id] = DeviceProbe(Lamp.offline, uiMNow.msOffline, apps: apps ?? old?.apps, error: error ?? old?.error);
    }
    _feedServices();
  }

  /// 「查看」 on a dropped device: the device panel on it, with a fresh probe.
  void showDevice(String id) {
    panel = PanelTab.devices;
    deviceTab = id;
    corner = null;
    notifyListeners();
    probe(id);
  }

  // ---- sessions ----
  /// What every session list shows: the open sessions, then the labelled ones that are not open ([standbyEntries])
  /// and the scope's members that are not ([memberEntries]), each at the end of its group. Only those in the [scope] (scope spec §4.2); in project P only P's group, so a
  /// member P shares is not listed again under its other projects. In 全部 every one, as before.
  List<SessionGroup> get groups {
    final s = scope;
    final p = s.projectId == null ? null : _project(s.projectId!);
    final inside = s.filters ? [for (final e in listed) if (_sessionInScope(e.key)) e, ...memberEntries] : listed;
    return standLast(groupSessions(inside, grouping, projects: p == null ? projects : [p], first: currentProject));
  }

  /// [listed] outside the [scope], in its order: what 「其他」 holds. Empty in 全部.
  List<SessionEntry> get outsideEntries =>
      scope.filters ? [for (final e in listed) if (!_sessionInScope(e.key)) e] : const [];

  /// The project a session opened as [key] is put in: the current one, unless it is in 「所有项目」 (it is in every one).
  String? _projectFor(String key, bool tagCurrentProject) =>
      tagCurrentProject && !isEverywhere(key) ? currentProject : null;

  /// [key]'s session is in the [scope], or was when its card's tick list opened ([holdInScope]).
  bool _sessionInScope(String key) => _placed(key, () => inScope(scope, tagsOfSession(key), projects));

  /// Splits session-keyed [items] by the [scope], keeping order; in 全部 all are inside. A held card
  /// ([holdInScope]) stays on the side it was on.
  ({List<T> inside, List<T> outside}) splitByScope<T>(Iterable<T> items, String Function(T) keyOf) {
    final inside = <T>[], outside = <T>[];
    for (final x in items) {
      (_sessionInScope(keyOf(x)) ? inside : outside).add(x);
    }
    return (inside: inside, outside: outside);
  }

  /// Cards whose tick list is open (scope spec §5.1: a card moves only once the list closes): card id (a session's
  /// key, or `layout:<id>`) to the side it was on, and the [scopeEpoch] then. Another scope ends the hold.
  final _holds = <String, ({int epoch, bool inside})>{};

  /// [cardId]'s side of the split: the held one while held in this scope, else [rule].
  bool _placed(String cardId, bool Function() rule) {
    final h = _holds[cardId];
    return h != null && h.epoch == _scopeEpoch ? h.inside : rule();
  }

  /// Keeps card [cardId] (a session's key, or `layout:<id>`) on the side of every scope split it is on now, until
  /// [releaseHold]: its tick list is open, and ticks must not move it under the list.
  void holdInScope(String cardId) {
    final bool inside;
    if (cardId.startsWith('layout:')) {
      final id = cardId.substring('layout:'.length);
      final l = layoutsInOrder.where((l) => l.id == id).firstOrNull;
      inside = l == null || inScope(scope, l.projects, projects);
    } else {
      inside = inScope(scope, tagsOfSession(cardId), projects);
    }
    _holds[cardId] = (epoch: _scopeEpoch, inside: inside);
  }

  /// The card's tick list closed: it goes where its tags put it now.
  void releaseHold(String cardId) {
    if (_holds.remove(cardId) == null) return;
    if (!_disposed) notifyListeners();
  }

  /// The open sessions in groups, standby cards left out: where [_nextAfterEnd] looks for the session after one that ended.
  List<SessionGroup> get _openGroups => groupSessions(_entries, grouping, projects: projects, first: currentProject);

  /// The open sessions, then [standbyEntries]: what the overview's columns and the top bar's list show.
  List<SessionEntry> get listed => [..._entries, ...standbyEntries];

  // ---- labels (spec 2026-11-26-rapp-session-labels-design.md) ----

  /// The label of [app] on [device], as its table last came; null for none, or before the table has come.
  SessionLabel? labelFor(String device, String app) => hub?.labels[device]?.labels[app];

  /// The card menu's 改标题和备注… / 还原 show for [device]: its table has come (so it knows labels).
  bool labelsReady(String device) => hub?.labels.containsKey(device) == true;

  /// What [app] on [device] is called wherever it is listed: its label's title, else [fallback] (spec §7.6).
  String titleOf(String device, String app, String fallback) {
    final t = labelFor(device, app)?.title;
    return t == null || t.isEmpty ? guiAppName(app, appNameOf(device, app, fallback)) : t;
  }

  /// Labels [app] on [device]; both empty clears it. The device's refusal is thrown with its words.
  Future<void> setLabel(String device, String app, {required String title, required String note}) async {
    final h = hub;
    if (h == null || !hubUsable) throw StateError(hubGoneWords);
    await h.setLabel(device, app, title: title, note: note);
  }

  Future<void> resetLabel(String device, String app) async {
    final h = hub;
    if (h == null || !hubUsable) throw StateError(hubGoneWords);
    await h.resetLabel(device, app);
  }

  /// A card for every labelled session that is not open in this window, on each device that is on line and whose
  /// table has come (spec §7.3): 「打开」 for one that runs (an app, or a terminal still listed). A terminal that is
  /// gone (ended, exited by itself, its device restarted) stands as no card (SF-261215-01): it is in 恢复终端 on its
  /// device. A terminal waits for its device's list, which says which it is.
  List<SessionEntry> get standbyEntries => _labelledNotOpen(stopped: false);

  /// The labelled terminal [key] that is gone, as a 「已停止」 entry whose 「启动」 opens a new one taking its label
  /// ([openStandby]): what 「重开」 of a layout cell goes by. Null when it is not labelled, or runs.
  SessionEntry? _stoppedLabelled(String key) =>
      _labelledNotOpen(stopped: true).where((e) => e.key == key && e.standby == Standby.stopped).firstOrNull;

  /// [standbyEntries], with the gone terminals among them when [stopped].
  List<SessionEntry> _labelledNotOpen({required bool stopped}) {
    final h = hub;
    if (h == null) return const [];
    final open = {for (final e in _entries) e.key};
    final out = <SessionEntry>[];
    final seen = <String>{};
    for (final host in h.hosts) {
      final id = host.id;
      final table = h.labels[id];
      if (table == null || !seen.add(id) || deviceOffline(id)) continue;
      for (final MapEntry(key: app, value: label) in table.labels.entries) {
        if (open.contains('$id/$app')) continue;
        if (app == termsEntry || isDesktopScreen(app)) continue;
        var standby = Standby.open;
        var name = appName(id, app);
        if (isTermApp(app)) {
          final list = h.termLists[id];
          if (list == null) continue;
          final row = list.terms.where((r) => r.id == app).firstOrNull;
          if (row == null || row.dead) {
            if (!stopped) continue;
            standby = Standby.stopped;
            if (row == null && name == app) name = parseTermId(app)?.name ?? app;
          } else {
            name = termDisplayName(row.shown, row.host);
          }
        }
        final peek = isTermApp(app) ? null : _peekOf(id, app);
        out.add(SessionEntry(
          sid: null,
          id: id,
          app: app,
          appName: name,
          device: deviceName(id),
          path: '',
          lamp: Lamp.notOpened,
          ps: standby == Standby.open ? _termPs(id, app) ?? peek?.ps : null,
          inferred: peek?.ps != null,
          fg: standby == Standby.open ? termFg(id, app) : null,
          label: label,
          standby: standby,
          openOn: peek?.inUse == null ? null : uiMNow.msInUseOn(peek!.inUse!),
        ));
      }
    }
    return out;
  }

  /// The 别处开着 cards: sessions other apps' desks have open that this app lists nowhere, one card per session with
  /// [SessionEntry.openOn] naming the apps' devices, newest desk first. Not a device this app does not know or that is
  /// off line (it could not open there), nor a terminal its device's list says is gone. Only while the queue follows
  /// the state service; nothing else.
  List<SessionEntry> get elsewhereEntries {
    final h = hub;
    final sync = stateSync;
    if (h == null || sync == null || !_fromService) return const [];
    // Before the hub has said who this app is (an old hub, or its first hosts event not in yet) there is no `me`:
    // this app's own desk then counts as elsewhere too, for that while; what it lists is open here and skipped anyway.
    final me = h.meFp;
    final listedKeys = {for (final e in listed) e.key};
    final desks = [for (final d in sync.desks) if (d['fp'] is String && d['fp'] != me) d];
    int at(Map<String, Object?> d) => d['at'] is num ? (d['at'] as num).toInt() : 0;
    // Stable: desks of the same time stay in the service's order.
    final order = [for (var i = 0; i < desks.length; i++) i]
      ..sort((a, b) {
        final c = at(desks[b]).compareTo(at(desks[a]));
        return c != 0 ? c : a.compareTo(b);
      });
    final where = <String, List<String>>{};
    final firsts = <String, ({String id, String app, String name})>{};
    for (final i in order) {
      final d = desks[i];
      final fp = d['fp'] as String;
      final deskId = sync.idOf(fp);
      final shortFp = fp.length > 8 ? fp.substring(0, 8) : fp;
      final reported = _text(d['device']);
      final device = deskId == null
          ? reported ?? shortFp
          : _deviceNameOr(deskId, reported ?? shortFp);
      final sessions = d['sessions'];
      if (sessions is! List) continue;
      for (final s in sessions) {
        if (s is! Map) continue;
        final app = s['app'];
        if (app is! String || app.isEmpty || app == termsEntry || isDesktopScreen(app)) continue;
        final sfp = s['fp'];
        final id = _text(s['id']) ?? (sfp is String ? sync.idOf(sfp) : null);
        if (id == null || !h.hosts.any((x) => x.id == id) || deviceOffline(id)) continue;
        final key = '$id/$app';
        if (listedKeys.contains(key)) continue;
        var name = _text(s['name']) ?? appName(id, app);
        if (isTermApp(app)) {
          final list = h.termLists[id];
          if (list != null) {
            final row = list.terms.where((r) => r.id == app).firstOrNull;
            if (row == null || row.dead) continue;
            name = termDisplayName(row.shown, row.host);
          }
        }
        final names = where.putIfAbsent(key, () => []);
        if (!names.contains(device)) names.add(device);
        firsts.putIfAbsent(key, () => (id: id, app: app, name: name));
      }
    }
    return [
      for (final MapEntry(:key, value: (:id, :app, :name)) in firsts.entries)
        if (isTermApp(app) ? null : _peekOf(id, app) case final peek)
          SessionEntry(
            sid: null,
            id: id,
            app: app,
            appName: name,
            device: deviceName(id),
            path: '',
            lamp: Lamp.notOpened,
            ps: _termPs(id, app) ?? peek?.ps,
            inferred: peek?.ps != null,
            fg: termFg(id, app),
            label: labelFor(id, app),
            standby: Standby.open,
            // A look that found it in use names the device streaming it, which a desk that only has it listed may not be.
            openOn: peek?.inUse == null ? uiMNow.msOpenOn(where[key]!.join(uiMNow.msListSep)) : uiMNow.msInUseOn(peek!.inUse!),
          ),
    ];
  }

  /// What the overview's device columns list (session overhaul step 2): [listed], then [elsewhereEntries], then every
  /// running text terminal of a device that neither has ([liveTermEntries]). The top bar and the side panel still go
  /// by [listed]; the counts row too (the extra cards are not open, so no lamp of theirs counts).
  List<SessionEntry> get wallEntries {
    final open = listed;
    final away = elsewhereEntries;
    final members = memberEntries;
    return [
      ...open,
      ...away,
      ...members,
      ...liveTermEntries(except: {for (final e in open) e.key, for (final e in away) e.key, for (final e in members) e.key}),
    ];
  }

  /// The members of the scope's project (自由区: the members kept in 自由区 too) that no other card lists ([listed],
  /// [elsewhereEntries]): a dashed card each, on its device, in member order (session overhaul step 3). 「打开」 for an
  /// app or a terminal that runs ([openStandby] opens it by its id). A terminal that is gone stands as no card
  /// (SF-261218-04): it is in the column's 「已结束 N 个」 ([endedMembers]). A terminal waits for its device's list
  /// while the device is on line; an offline device's members stand on its column but do not open. None in 全部, none
  /// on a device that is no longer added, and no 桌面 or 终端 entry: those are the pinned cards.
  List<SessionEntry> get memberEntries {
    final h = hub;
    final s = scope;
    if (h == null || !s.filters) return const [];
    final members = s.kind == ScopeKind.project
        ? _project(s.projectId!)?.members ?? const <Member>[]
        : [for (final p in projects) ...p.members.where((m) => m.free)];
    if (members.isEmpty) return const [];
    final seen = {for (final e in listed) e.key, for (final e in elsewhereEntries) e.key};
    final out = <SessionEntry>[];
    for (final m in members) {
      final id = m.app.device, app = m.app.bundle;
      if (app == termsEntry || isDesktopApp(app) || !h.hosts.any((x) => x.id == id) || !seen.add(m.key)) continue;
      final offline = deviceOffline(id);
      final known = appName(id, app);
      var name = known == app && (m.app.name.isNotEmpty || isPtyTerm(app)) ? memberName(m.app) : known;
      if (isTermApp(app)) {
        final list = h.termLists[id];
        if (list == null && !offline) continue;
        final row = list?.terms.where((r) => r.id == app).firstOrNull;
        if (row != null && !row.dead) {
          name = termDisplayName(row.shown, row.host);
        } else if (list != null) {
          // Gone: no card (SF-261218-04), one line for all of them.
          continue;
        }
      }
      out.add(SessionEntry(
        sid: null,
        id: id,
        app: app,
        appName: name,
        device: deviceName(id),
        path: '',
        lamp: Lamp.notOpened,
        ps: _termPs(id, app),
        fg: termFg(id, app),
        label: labelFor(id, app),
        standby: Standby.open,
      ));
    }
    return out;
  }

  /// The scope's members (as [memberEntries] takes them) on on-line [device] whose text terminal is gone: its list has
  /// come and has no live row for it. What the column's 「已结束 N 个」 counts and its 恢复终端 list shows
  /// (SF-261218-04). In member order; none in 全部.
  List<EndedMember> endedMembers(String device) {
    final h = hub;
    final s = scope;
    if (h == null || !s.filters || deviceOffline(device) || !h.hosts.any((x) => x.id == device)) return const [];
    final list = h.termLists[device];
    if (list == null) return const [];
    final members = s.kind == ScopeKind.project
        ? _project(s.projectId!)?.members ?? const <Member>[]
        : [for (final p in projects) ...p.members.where((m) => m.free)];
    final open = {for (final e in listed) e.key};
    final seen = <String>{};
    return [
      for (final m in members)
        if (m.app.device == device &&
            isPtyTerm(m.app.bundle) &&
            !open.contains(m.key) &&
            seen.add(m.key) &&
            !list.terms.any((r) => r.id == m.app.bundle && !r.dead))
          EndedMember(device, m.app.bundle, _endedName(device, m.app)),
    ];
  }

  /// What an ended member is called: its label's title, else the name it was saved with, else its key.
  String _endedName(String device, AppRef app) {
    final t = labelFor(device, app.bundle)?.title;
    if (t != null && t.isNotEmpty) return t;
    if (app.name.isNotEmpty && app.name != legacyEndedTermName) return app.name;
    return parseTermId(app.bundle)?.name ?? app.bundle;
  }

  /// The ended text terminals of every project's members on [device] (any scope): what [_checkEndedMembers] checks.
  Set<String> _endedMemberApps(String device) {
    final list = hub?.termLists[device];
    if (list == null) return const {};
    return {
      for (final p in projects)
        for (final m in p.members)
          if (m.app.device == device &&
              isPtyTerm(m.app.bundle) &&
              !list.terms.any((r) => r.id == m.app.bundle && !r.dead))
            m.app.bundle,
    };
  }

  /// The devices whose ended members were checked this run ([_checkEndedMembers]).
  final _endedChecked = <String>{};

  /// A member whose terminal is gone stays, so 接回 brings it back into its project; one its device keeps no record of
  /// (nothing to 接回) leaves every project (SF-261218-04). Once a run for each on-line device whose list has come, so
  /// what an earlier version left behind goes on the first load after the update; again when its 恢复终端 opens
  /// ([force]). A device that keeps no records at all (Windows, an old one) can 接回 none of them; one whose pages do
  /// not all come is left as it is.
  Future<void> _checkEndedMembers(String device, {bool force = false}) async {
    final h = hub;
    if (h == null || !hubUsable || deviceOffline(device)) return;
    final own = h.termLists[device]?.own;
    if (own == null) return;
    if (!force && _endedChecked.contains(device)) return;
    final ended = _endedMemberApps(device);
    if (ended.isEmpty) return;
    _endedChecked.add(device);
    final kept = <String>{};
    if (own.records != null) {
      try {
        for (final parked in [true, false]) {
          int? from = 0;
          for (var page = 0; from != null; page++) {
            if (page >= 100) return; // Not all came: leave them.
            final p = await h.endedTerms(device, parked: parked, from: from);
            kept.addAll(p.rows.map((r) => r.key));
            from = p.next;
          }
        }
      } catch (_) {
        return;
      }
      kept.addAll(savedTerms(device).map((x) => x.key));
    }
    if (_disposed) return;
    // Those still gone now, whose key the device does not keep.
    final now = _endedMemberApps(device);
    final go = {for (final app in ended) if (now.contains(app) && !kept.contains(parseTermId(app)?.name)) app};
    if (go.isEmpty) return;
    _dropMembers(device, go);
    notifyListeners();
  }

  /// Takes [apps] of [device] out of every project's members, 自由区 and 「所有项目」.
  void _dropMembers(String device, Set<String> apps) {
    final keys = {for (final a in apps) '$device/$a'};
    var changed = false;
    for (final p in projects) {
      final n = p.members.length;
      p.members.removeWhere((m) => keys.contains(m.key));
      changed |= p.members.length != n;
    }
    final n = workspace.everywhere.length;
    workspace.everywhere.removeWhere((a) => keys.contains(a.key));
    changed |= workspace.everywhere.length != n;
    if (changed) _saveWorkspace();
  }

  /// Opening the scope's 恢复终端 list of [device]: its ended members are checked again (a record may have gone).
  Future<void> recheckEndedMembers(String device) => _checkEndedMembers(device, force: true);

  /// 接回 of ended member [app] on [device] from the scope's 恢复终端 list: as 接回 anywhere ([resumeTerm]); it is still
  /// a member, so its card is back in the project.
  Future<void> resumeEndedMember(String device, String app) => resumeTerm(device, app);

  /// 清掉 / 全部清掉 in the scope's 恢复终端 list: [apps] of [device] leave the device's 恢复终端 (as 全部清掉 there
  /// does) and every project, so nothing stands for them again. An old device that keeps no list: they only leave.
  Future<void> forgetEndedMembers(String device, List<String> apps) async {
    if (apps.isEmpty) return;
    final keys = [for (final a in apps) ?parseTermId(a)?.name];
    final h = hub;
    if (h != null && hubUsable && keys.isNotEmpty) {
      try {
        await h.forgetTerms(device, keys);
      } catch (_) {
        // An old device keeps no 恢复终端 list: nothing to take them off.
      }
    }
    if (_disposed) return;
    _dropMembers(device, apps.toSet());
    hint = uiMNow.msClearedEnded(apps.length);
    notifyListeners();
  }

  /// A dashed 「打开」 card for each running text terminal (pty) of each on-line device that is not open here and not
  /// in [except], most recently active first; a tap opens it ([openStandby]). Ended ones are not listed.
  List<SessionEntry> liveTermEntries({Set<String> except = const {}}) {
    final h = hub;
    if (h == null) return const [];
    final out = <SessionEntry>[];
    final seen = <String>{};
    for (final host in h.hosts) {
      final id = host.id;
      if (!seen.add(id) || deviceOffline(id)) continue;
      final rows = [
        for (final r in h.termLists[id]?.terms ?? const <TermRow>[])
          if (!r.dead && parseTermId(r.id)?.backend == 'pty' && !except.contains('$id/${r.id}') && entryFor('$id/${r.id}') == null)
            r,
      ]..sort((a, b) => b.activity.compareTo(a.activity));
      for (final r in rows) {
        out.add(SessionEntry(
          sid: null,
          id: id,
          app: r.id,
          appName: termDisplayName(r.shown, r.host),
          device: deviceName(id),
          path: '',
          lamp: Lamp.notOpened,
          ps: _termPs(id, r.id),
          fg: termFg(id, r.id),
          label: labelFor(id, r.id),
          standby: Standby.open,
        ));
      }
    }
    return out;
  }

  /// What 盘点 lists (spec §9): the open sessions [listed] has (not the stopped ones), then the running text terminals
  /// of on-line devices that are not open here ([liveTermEntries]); those in the [scope].
  List<SessionEntry> get inventoryEntries {
    final open = listed;
    return splitByScope([
      for (final e in open)
        if (e.standby != Standby.stopped) e,
      ...liveTermEntries(except: {for (final e in open) e.key}),
    ], (e) => e.key)
        .inside;
  }

  /// How many ended text terminals on-line device [device] keeps; null when it is off line, or does not tell (Windows,
  /// an old device), which then cannot park, resume or show a record either.
  TermTally? recordsOf(String device) => deviceOffline(device) ? null : hub?.termLists[device]?.own?.records;

  /// The devices with [recordsOf], in the order of the hub's hosts.
  List<String> get recordDevices {
    final seen = <String>{};
    return [
      for (final h in hub?.hosts ?? const <HubHost>[])
        if (seen.add(h.id) && recordsOf(h.id) != null) h.id,
    ];
  }

  /// How many of a column's open things the overview shows at least before 「还有 N 个」 (more when more matter).
  static const wallShown = columnFloor;

  /// When each card first appeared, when it was last looked at, and which show in their column (fold by attention,
  /// plan 2026-12-04-rapp-overview-fold-attention).
  late final CardMemory cardMemory = CardMemory(dir: () => data.prefsDir());

  /// Goes up each time 全景 comes back to the front: only then may a column fold what no longer matters, so nothing
  /// leaves while it is looked at.
  var _overviewEpoch = 0;
  var _wasOverview = false;
  final _columnEpoch = <String, int>{};

  /// [column]'s [items] split into the ones that show (in their kept order) and the ones under 「还有 N 个」.
  ColumnPlan<T> columnPlan<T>(String column, List<T> items, String Function(T) key, bool Function(T) matters) {
    final byKey = {for (final i in items) key(i): i};
    final mayShrink = _columnEpoch[column] != _overviewEpoch;
    _columnEpoch[column] = _overviewEpoch;
    final p = cardMemory.plan(byKey.keys.toList(),
        matters: (k) => matters(byKey[k] as T), mayShrink: mayShrink, now: _now().millisecondsSinceEpoch);
    return (shown: [for (final k in p.shown) byKey[k] as T], folded: [for (final k in p.folded) byKey[k] as T]);
  }

  /// Not done yet: its program works or asks for you.
  static bool unfinished(TermPs? ps) => ps != null && (ps.state == 'working' || ps.state == 'blocked');

  /// A card a person keeps in mind: unfinished, looked at in the last 24 hours, or used often (★ 常用, a label, or
  /// one of the device's 经常打开).
  bool cardMatters(String device, String app, {TermPs? ps, Lamp? lamp, bool labelled = false}) {
    if (lamp == Lamp.waiting || unfinished(ps) || labelled) return true;
    if (cardMemory.viewedRecently('$device/$app', _now().millisecondsSinceEpoch)) return true;
    if (isFavorite(device, app)) return true;
    return appOpens.of(device).take(8).any((a) => a.app == app);
  }

  bool entryMatters(SessionEntry e) => cardMatters(e.id, e.app, ps: e.ps, lamp: e.lamp, labelled: e.label != null);

  bool localTermMatters(String localId, TermRow r) =>
      !r.dead && cardMatters(localId, r.id, ps: r.ps, lamp: localTermLamp(r), labelled: labelFor(localId, r.id) != null);

  /// The overview columns whose 「还有 N 个」 is open (a device id, `local` for 本机), for as long as the app runs.
  final _columnMore = <String>{};

  bool columnMoreOpen(String column) => _columnMore.contains(column);

  void openColumnMore(String column, bool open) {
    if (!(open ? _columnMore.add(column) : _columnMore.remove(column))) return;
    notifyListeners();
  }

  /// The overview columns whose 「其他 N」 is open, with the [scopeEpoch] it opened in: another scope folds it again.
  final _columnOther = <String, int>{};

  bool columnOtherOpen(String column) => _columnOther[column] == _scopeEpoch;

  void openColumnOther(String column, bool open) {
    if (open) {
      _columnOther[column] = _scopeEpoch;
    } else {
      _columnOther.remove(column);
    }
    notifyListeners();
  }

  /// A tap on a card in [standby]: 「打开」 opens the session; 「启动」 opens a new terminal on its device that takes the
  /// gone one's label (in the device's home: where it was is not kept yet), then goes to it. [into]: 「重开」 of that
  /// cell, which the new terminal takes before it opens (so it is never peeked at) while the cell is still as it was.
  /// An 「打开」 card keeps its key when it opens: it takes [into]'s cell at once, on the same terms.
  /// [tagCurrentProject] false: what opens is not put in the current project (the Host's, which belongs to none).
  Future<void> openStandby(SessionEntry e, {ReopenSlot? into, bool tagCurrentProject = true}) async {
    final everywhere = isEverywhere(e.key);
    if (e.standby != Standby.stopped) {
      if (into != null) _placeReopened(into, e.key);
      return openOrSwitch(e.id, e.app, e.appName, tagCurrentProject: tagCurrentProject);
    }
    if (!hubUsable) return;
    final project = _projectFor(e.key, tagCurrentProject);
    try {
      final launcher = _launcherOf(e.id);
      final term = await _waitTerm(e.id, into == null ? uiMNow.msNewingTerm : uiMNow.msReopeningTerm,
          () => hub!.openTerm(e.id, app: launcher, labelFrom: e.app));
      try {
        await hub?.terms(e.id);
      } catch (_) {}
      hint = uiMNow.msNoDirHome;
      final row = hub?.termLists[e.id]?.terms.where((r) => r.id == term).firstOrNull;
      final shown = row == null ? e.appName : termDisplayName(row.shown, row.host);
      if (project != null) addMember(project, AppRef(e.id, term, shown));
      if (everywhere) {
        // The card keeps 「所有项目」 under its new key; the gone key's entry goes.
        setEverywhere('${e.id}/$term', true, app: AppRef(e.id, term, shown));
        setEverywhere(e.key, false);
      }
      notifyListeners();
      if (into != null) _placeReopened(into, '${e.id}/$term');
      // Quiet: 已打开 … would cover why it starts in the home directory (a failed open still says so).
      unawaited(_open(e.id, term, shown, quiet: true, tagCurrentProject: false));
    } catch (err) {
      if (_disposed) return;
      hint = newTermWords(err);
      _showConsentPrompt(e.id, err);
      notifyListeners();
    }
  }

  int get sessionCount => _entries.length;

  /// The session rows in order (what the panel and the overview show).
  List<SessionEntry> get entries => List.unmodifiable(_entries);

  SessionEntry? get current => currentKey == null ? null : entryOfKey(currentKey!);

  /// The row of session [key]: the live record's, else the one the device list has.
  SessionEntry? entryOfKey(String key) {
    final r = _records[key];
    if (r != null) return _entryOf(r);
    for (final e in _entries) {
      if (e.key == key) return e;
    }
    return null;
  }

  void setGrouping(Grouping g) {
    grouping = g;
    inventory = false;
    notifyListeners();
  }

  void setInventory(bool on) {
    if (inventory == on) return;
    inventory = on;
    notifyListeners();
  }

  void select(String key) {
    _route(key);
    _showStage();
    notifyListeners();
  }

  /// The open sessions that belong to no project, in list order.
  List<String> get freeZoneKeys =>
      [for (final e in _entries) if (inScope(const Scope.freeZone(), tagsOfSession(e.key), projects)) e.key];

  /// Device [id]'s name: the center service's first, since a device renamed there is pushed at once; else the name
  /// the hub saved (when it was added, or at its last hello); else the id. Every place that names a device reads it.
  String deviceName(String id) => knownName(id) ?? id;

  /// Like [deviceName], null when neither the center service nor the hub names the device.
  String? knownName(String id) {
    final known = names?.name(id);
    if (known != null) return known;
    final center = stateSync?.deviceName(id);
    if (center != null && center.isNotEmpty) return center;
    for (final h in hub?.hosts ?? const <HubHost>[]) {
      if (h.id == id) return h.name.isEmpty ? null : h.name;
    }
    return null;
  }

  /// [deviceName] of [id] when something names it, else [fallback].
  String _deviceNameOr(String id, String fallback) {
    final n = deviceName(id);
    return n == id && fallback.isNotEmpty ? fallback : n;
  }

  String appName(String id, String app) {
    final name = _appNames['$id/$app'] ?? app;
    if (!isTermApp(app)) return name;
    return termName(id, app) ?? name;
  }

  /// A text terminal's current name on [device], from the device's terms list; null when it is not listed (the
  /// session ended, or the list has not come yet).
  String? termName(String device, String term) =>
      hub?.termLists[device]?.terms.where((r) => r.id == term).firstOrNull?.shown;

  /// A text terminal's program in front on [device] (claude, codex, zsh), from the device's terms list; null when
  /// it is not listed or the device does not say.
  String? termFg(String device, String term) {
    if (!isTermApp(term)) return null;
    final fg = hub?.termLists[device]?.terms.where((r) => r.id == term).firstOrNull?.fg;
    return fg == null || fg.isEmpty ? null : fg;
  }

  /// [device]'s listed terminals (this machine's from its service); none while there is no list.
  List<TermRow> termRowsOf(String device) => _termListOf(device)?.terms ?? const <TermRow>[];

  /// [device]'s terminals: this machine's from its service, the others' from the hub.
  TermList? _termListOf(String device) =>
      device == monitor?.status?.id ? monitor?.localTerms : hub?.termLists[device];

  /// [device]'s session labels: this machine's from its service, the others' from the hub.
  LabelTable? _labelsOf(String device) => device == monitor?.status?.id ? monitor?.labels : hub?.labels[device];

  /// The terminal whose program opened [term] on [device], under the title of its label, else the name it has now
  /// where it is listed (not its program's title), else the one it had then; null when a person opened [term], or
  /// [term] is not listed.
  TermBy? termByOf(String device, String term) {
    if (!isTermApp(term)) return null;
    final by = _termListOf(device)?.terms.where((r) => r.id == term).firstOrNull?.by;
    if (by == null) return null;
    final title = _labelsOf(by.dev)?.labels[by.term]?.title;
    if (title != null && title.isNotEmpty) return TermBy(by.dev, by.term, title);
    final parent = _termListOf(by.dev)?.terms.where((r) => r.id == by.term).firstOrNull;
    return parent == null || parent.name.isEmpty
        ? by
        : TermBy(by.dev, by.term, termDisplayName(parent.name, parent.host));
  }

  /// Whether the terminal [by] still runs; null when its device's list does not say (none yet, an error, turned off).
  bool? parentLives(TermBy by) {
    final l = _termListOf(by.dev);
    if (l == null || l.off || l.error != null) return null;
    return l.terms.any((r) => r.id == by.term && !r.dead);
  }

  /// The terminals-list row of the pty text terminal behind [sid] (tmux gets none); null for other apps or an unlisted terminal.
  TermRow? termRowOfSid(Object sid) {
    final r = _recordOfSid(sid);
    if (r == null || !isPtyTerm(r.app)) return null;
    return hub?.termLists[r.id]?.terms.where((t) => t.id == r.app).firstOrNull;
  }

  /// The AI tool in front of [s] when it is a text terminal, else null.
  AgentTool? stripToolOf(RemoteSession s) => toolOf(termRowOfSid(s.sid));

  /// What a favourite or project member is called: a text terminal's name as the list has it now, else the one
  /// stored with it, with its program in front when it is known and the name does not say it; an app's name.
  String labelOf(AppRef a) {
    // The 终端 entry is saved by its Chinese data name ([termsEntryName]); people see it in the app's language.
    if (a.bundle == termsEntry) return termsEntryLabel();
    if (!isTermApp(a.bundle)) return titleOf(a.device, a.bundle, a.name);
    final name = termName(a.device, a.bundle) ?? a.name;
    final fg = termFg(a.device, a.bundle);
    return titleOf(a.device, a.bundle, fg == null || fg.isEmpty || fg == name ? name : termTitle(name, fg: fg));
  }

  /// A text terminal's program status from its live row on [device]; null when the app is no terminal, the row is
  /// gone or dead, or the device dropped (its last list is stale).
  TermPs? _termPs(String device, String app) {
    if (!isTermApp(app) || _offlineSince.containsKey(device)) return null;
    final r = hub?.termLists[device]?.terms.where((r) => r.id == app).firstOrNull;
    return r == null || r.dead ? null : r.ps;
  }

  /// The lamp of text terminal [app]'s live row on [device] ([termLamp]); null for another app, a row that is gone or
  /// dead, or a device that dropped (its last list is stale).
  Lamp? _termRowLamp(String device, String app) {
    if (!isTermApp(app) || _offlineSince.containsKey(device)) return null;
    final r = hub?.termLists[device]?.terms.where((r) => r.id == app).firstOrNull;
    return r == null || r.dead ? null : termLamp(r, _now().millisecondsSinceEpoch ~/ 1000);
  }

  /// A text terminal on [device] whose live row says its program waits for the person.
  bool _termBlocked(String device, String app) => _termPs(device, app)?.state == 'blocked';

  SessionEntry _entryOf(SessionRecord r) {
    final sid = r.sid;
    final rs = sid == null ? null : remote[sid];
    // A terminal's name is the device's current one; the last one seen stays when the row is gone.
    final tn = isTermApp(r.app) ? termName(r.id, r.app) : null;
    if (tn != null) r.appName = tn;
    final inferredPs = r.phase == Phase.live ? rs?.inferredPs : null;
    // Another device opened it: nothing went wrong here, so the card is plain (not open here), not 已断开.
    final taken = r.phase == Phase.disconnected && takenOver(r.reason);
    return SessionEntry(
      sid: sid,
      id: r.id,
      app: r.app,
      appName: r.app == 'desktop:' ? _desktopName(r.id) : r.appName,
      device: deviceName(r.id),
      path: r.path,
      lamp: taken
          ? Lamp.notOpened
          : r.phase != Phase.disconnected && _termBlocked(r.id, r.app)
              ? Lamp.waiting
              : recordLamp(r, rs, termRow: _termRowLamp(r.id, r.app)),
      bytesPerSecond: r.phase == Phase.live ? rs?.bytesPerSecond : null,
      reason: r.phase != Phase.disconnected ? null : (taken ? takenOverWhere(r.reason!) : disconnectWord(r.reason)),
      takenOver: taken,
      ps: r.phase == Phase.disconnected ? null : (_termPs(r.id, r.app) ?? inferredPs),
      inferred: inferredPs != null && !isTermApp(r.app),
      fg: termFg(r.id, r.app),
      label: labelFor(r.id, r.app),
      viewOnly: r.phase == Phase.live && rs?.viewOnly == true,
    );
  }

  /// Maps the session rows again, and tells the state service this app's desk when it changed.
  void _remap() {
    _entries = _mapEntries();
    _syncDesk();
  }

  /// The desk as last told to the state service (JSON); null before the first, so the first is always told.
  String? _deskTold;

  void _syncDesk() {
    final out = stateSync?.out;
    if (out == null) return;
    final desk = deskSessions;
    final said = jsonEncode(desk);
    if (said == _deskTold) return;
    _deskTold = said;
    out.setDesk(desk);
  }

  /// The sessions this app has open, as its desk goes up to the state service: one per record in any phase (a
  /// disconnected one too), not the terminal list nor a desktop's extra screens (they come and go with the displays;
  /// the desktop itself stands for them); the device's fingerprint when known. By key.
  List<Map<String, Object?>> get deskSessions {
    final rs = [for (final r in _records.values) if (r.app != termsEntry && !isDesktopScreen(r.app)) r]..sort((a, b) => a.key.compareTo(b.key));
    return [
      for (final r in rs) {'id': r.id, 'fp': ?_hostFp(r.id), 'app': r.app, 'name': r.appName},
    ];
  }

  List<SessionEntry> _mapEntries() {
    if (embeds) return [for (final r in _records.values) if (!isDesktopScreen(r.app)) _entryOf(r)];
    final h = hub;
    final out = <SessionEntry>[];
    final seen = <String>{};
    if (h != null) {
      for (final s in h.sessions) {
        if (remote[s.sid]?.endReason != null || _quiet.contains(s.sid)) continue;
        final e = SessionEntry(
          sid: s.sid,
          id: s.id,
          app: s.app,
          appName: appName(s.id, s.app),
          device: deviceName(s.id),
          path: s.path,
          lamp: _termBlocked(s.id, s.app) ? Lamp.waiting : Lamp.active,
          ps: _termPs(s.id, s.app),
          fg: termFg(s.id, s.app),
          label: labelFor(s.id, s.app),
        );
        if (seen.add(e.key)) out.add(e);
      }
    }
    for (final e in _pending.values) {
      if (seen.add(e.key)) out.add(e);
    }
    return out;
  }

  void _onHub() {
    _feedServices();
    _trackFirstDevice();
    if (_trackFirstRun()) notifyListeners();
    _tellMe();
    _placeByRule();
    _stampLoads();
    final back = <String>{};
    for (final p in hub!.takePresence()) {
      if (p.online) back.add(p.id);
      if (probes[p.id]?.lamp == Lamp.connecting) continue;
      // Just back (SF-261213-25): a device that was online and now fails a probe may only be waiting for the network
      // to come up again. It is connected quietly; only if that fails is it offline.
      if (!p.online && _settling && !deviceFolded(p.id) && probes[p.id]?.lamp != Lamp.offline) {
        unawaited(_quietReconnect(p.id));
        continue;
      }
      final wasOffline = probes[p.id]?.lamp == Lamp.offline;
      _setOnline(p.id, p.online, error: p.error);
      if (p.online) _readMissingApps(p.id, refresh: wasOffline);
    }
    if (_noteHostDevices()) _saveCalls();
    _tellOwedCalls(back);
    _trackPrograms();
    _trackLoads();
    _trackScreens();
    for (final x in hub!.hosts) {
      if (!_endedChecked.contains(x.id)) unawaited(_checkEndedMembers(x.id));
    }
    if (!hub!.alive) _watching.clear();
    final level = hub!.net?.level;
    final netBack = _netLevel == NetLevel.down && level != NetLevel.down;
    _netLevel = level;
    if (embeds) {
      for (final id in back) {
        _peerBack(id);
      }
      if (netBack) _netBack();
    }
    // The labels read `hub.hostPaths`; this notify redraws them.
    final paths = hub!.takePaths();
    if (embeds) {
      for (final p in paths) {
        _pathChanged(p.id, p.path);
      }
      _onHubEmbedded();
      _openCells();
      return;
    }
    // Sessions run by rapp-client (no port) are not moved: their next reconnect takes the new link.
    final old = _entries;
    // Only open sessions: a standby card is never the one to move to.
    final oldGroups = _openGroups;
    _remap();
    final newKeys = {for (final e in _entries) e.key};

    final h = hub!;
    if (h.alive) {
      for (final e in old) {
        if (e.sid == null || newKeys.contains(e.key)) continue;
        if (e.key == currentKey) _currentEnded(() => _nextAfterEnd(oldGroups, e.key, newKeys.contains));
        final hubReason = h.closeReasons.remove(e.sid);
        if (_quiet.remove(e.sid)) continue;
        if (_batchEnded.remove(e.key)) continue; // 全部结束 already said so (K13)
        if (takenOver(hubReason)) continue; // another device has it now: not worth a word
        hint = endedHint(e.appName, hubReason);
      }
    } else if (currentKey != null && !newKeys.contains(currentKey)) {
      _currentEnded(() => null);
    }

    if (h.lastError != _lastError) {
      _lastError = h.lastError;
      if (_lastError != null) hint = disconnectWord(_lastError!);
    }
    _openCells();
    notifyListeners();
  }

  /// The hub's session list changed: a live record whose sid is gone waits up to 1 s for the
  /// runner's `DisconnectedEvent` (its reason is better), then disconnects with the hub's own.
  void _onHubEmbedded() {
    final h = hub!;
    if (!h.alive) {
      for (final r in _records.values) {
        // A hub that comes back by itself reopens what waits: only the timers stop (awake spec §3.2 A).
        h.respawn != null ? _retryTimers.remove(r.key)?.cancel() : _stopRetry(r);
      }
    }
    final back = h.alive && !_hubWasAlive;
    _hubWasAlive = h.alive;
    if (back) Future.microtask(_hubBack);
    for (final r in _records.values.toList()) {
      final sid = r.sid;
      if (r.phase != Phase.live || sid == null || _hubHas(sid) || _waiting.containsKey(sid)) continue;
      final hubReason = h.closeReasons.remove(sid);
      _waiting[sid] = _Waiting(r.appName, Timer(const Duration(seconds: 1), () {
        _waiting.remove(sid);
        if (r.sid != sid || r.phase != Phase.live) return;
        r.ending ? _finishEnding(r) : _disconnect(r, hubReason ?? 'rapp-hub exited');
        notifyListeners();
      }));
    }
    // A sid nobody shows any more (ended, or closed quietly): its `closed` is not news. The old sid
    // of a move keeps its reason: a failed move goes back to it (`_rerouteFailed`).
    for (final sid in h.closeReasons.keys.toList()) {
      if (_recordOfSid(sid) == null && !_reroutes.keys.any((r) => r.lastSid == sid)) h.closeReasons.remove(sid);
    }
    _quiet.removeWhere((sid) => !_hubHas(sid));
    if (h.lastError != _lastError) {
      _lastError = h.lastError;
      if (_lastError != null) hint = disconnectWord(_lastError!);
    }
    notifyListeners();
  }

  void _nativeAction(RemoteSession rs, String action) {
    if (action == 'zoom+' || action == 'zoom-' || action == 'zoom0') {
      zoomKey(action == 'zoom+' ? ZoomKey.bigger : action == 'zoom-' ? ZoomKey.smaller : ZoomKey.reset);
    } else if (action == 'compose') {
      rs.composer.openByLetter();
      rs.prepareInput();
    } else if (action == 'open') {
      rs.composer.open = true;
      rs.prepareInput();
    } else if (action == 'close') {
      rs.composer.collapse();
    } else if (action == 'up' || action == 'down') {
      // The event's text is in the draft already; the native window gets what the step puts in.
      rs.composer.arrow(action == 'up', show: (t) => portOf(rs.sid)?.nativeComposerDraft(rs.sid, t));
    }
  }

  Future<void> _submitNative(RemoteSession rs, ComposerDraftEvent event) async {
    final port = portOf(rs.sid);
    if (sendBlocked(rs.sid) || !_liveSid(rs.sid)) {
      port?.nativeComposerSubmitted(rs.sid, taken: false);
      return;
    }
    if (port == null) return;
    if (event.retry) {
      if (rs.composer.failed.isEmpty) {
        port.nativeComposerSubmitted(rs.sid, taken: false);
        return;
      }
      final pieces = rs.composer.retry(rs.composer.failed.first);
      if (pieces != null) {
        port.nativeComposerSubmitted(rs.sid, retry: true);
        rs.prepareInput();
        port.composerSend(rs.sid, pieces);
      }
      return;
    }
    switch (await rs.composer.submit()) {
      case SubmitPieces(:final pieces):
        if (!identical(remote[rs.sid], rs)) return;
        port.nativeComposerSubmitted(rs.sid);
        // Sent from a record ↑ brought back: the text being written comes back into the window.
        if (rs.composer.draft.isNotEmpty) port.nativeComposerDraft(rs.sid, rs.composer.draft);
        if (!_liveSid(rs.sid) || sendBlocked(rs.sid)) {
          rs.composer.done(0, uiMNow.msSendLinkLost);
          return;
        }
        rs.prepareInput();
        port.composerSend(rs.sid, pieces);
      case SubmitReturn():
        port.nativeComposerSubmitted(rs.sid, taken: false);
        if (_liveSid(rs.sid) && !sendBlocked(rs.sid)) rs.pressReturn();
      case SubmitNothing():
        port.nativeComposerSubmitted(rs.sid, taken: false);
        break;
    }
  }

  void _applyPortEvent(RemoteSession rs, SessionEvent e) {
    // Allocate marks in the shared model before handing an insertion to the native editor.
    final text = e is ComposerInsertEvent ? rs.composer.plainText(e.insert.text ?? '') : null;
    rs.apply(e); // a first frame or a visibility change re-applies the rates in notifyListeners
    if (e is ComposeKeyEvent && e.ime && rs.composer.barShown) _tagBar(rs);
    if (e is ComposerInsertEvent && portOf(rs.sid)?.supportsInlineNativeComposer == true) {
      final ids = e.insert.blocks.map((b) => b.n).toSet();
      portOf(rs.sid)?.nativeComposerInsert(rs.sid, text,
          rs.composer.nativeBlocks.where((b) => ids.contains(b.n)).toList());
    }
  }

  void _onPortEvent(SessionEvent e) {
    if (e is LatchUsedEvent || e is KeyTypedEvent) return; // the key bar's (it listens for its own session)
    if (e is VoiceKeyEvent) {
      voiceKey(e.sid, e.phase);
      return;
    }
    final rs = remote[e.sid];
    if (rs == null) return;
    final r = _recordOfSid(e.sid);
    if (r == null) {
      final moving = _recordOfLastSid(e.sid);
      // A reconnect keeps the old native editor visible until the first new frame.
      // Local edits still belong to that draft; they must never be sent to a dead link.
      final local = e is ComposerDraftEvent || e is ComposerInsertEvent || e is ComposerStateEvent || e is AttachComingEvent;
      if (moving?.frozen == true && local) {
        _applyPortEvent(rs, e);
        if (e is ComposerDraftEvent && e.action != null) _nativeAction(rs, e.action!);
        notifyListeners();
        return;
      }
      if (moving != null && _reroutes.containsKey(moving) && e is! ClosedEvent && e is! DisconnectedEvent) {
        // The old session of a move is still on the stage: its windows keep up until the swap.
        if (e is InputBlockedEvent) {
          e.by == otherUserBy ? _otherUser(rs) : _inputFeedback(moving, e.by);
          return;
        }
        _applyPortEvent(rs, e);
        if (e is WindowsEvent) _syncHidden(rs);
        final start = _starts[e.sid];
        if (start != null && e is ClipsEvent) {
          resources.addClips(moving.key, start, _sourceOf(moving), e.clips, project: currentProject);
        } else if (start != null && e is TransferProgressEvent) {
          resources.transfer(moving.key, start, _sourceOf(moving), e, project: currentProject);
        } else if (e is DetachedEvent) {
          // Still the hub's session until the swap, which carries the state over to the new one.
          if (_hubHas(e.sid)) hub!.note(e.sid, e.detached ? 'detach' : 'attach', rs.tabs.tabs.length);
          if (e.detached && pictureFocused == e.sid) _blur();
        }
        notifyListeners();
        return;
      }
      // The old sid of a reconnect: only its end matters, and only to forget it.
      final holder = e is ClosedEvent ? _recordOfLastSid(e.sid) : null;
      if (holder != null) {
        holder.lastSid = null; // the runner closed it itself: nothing left to close or restore
        holder.frozen = false; // nothing frozen is left to swap out
        _dropOld(e.sid, holder.sid);
        final start = _starts.remove(e.sid);
        if (start != null) resources.linkDown(start); // what it was still sending ends 没传完
        // A move whose old session went (A gave its window to the new one): the new one is all
        // there is, so the move is done.
        _rerouteEnd(holder, true);
        notifyListeners();
      }
      return;
    }
    // The runner saw nothing arrive for a while: the hub probes the relay now (§5.1).
    if (e is StalledEvent && e.on && r.phase == Phase.live && hubUsable) hub!.netSuspect();
    if (e is ClosedEvent) {
      if (r.phase == Phase.disconnected) return; // ended by us already, or by nobody's business
      _waiting.remove(e.sid)?.timer.cancel();
      final name = r.appName;
      final batch = _batchEnded.contains(r.key); // 全部结束 already said so (K13)
      _endRecord(r);
      if (!batch && !isDesktopScreen(r.app) && !takenOver(e.reason)) hint = endedHint(name, e.reason);
      notifyListeners();
      return;
    }
    if (e is InputBlockedEvent) {
      e.by == otherUserBy ? _otherUser(rs) : _inputFeedback(r, e.by);
      return;
    }
    if (e is HostNoticeActionEvent) {
      _nativeNoticeAction(r, e);
      return;
    }
    if (e is CoveredEvent) {
      final name = e.name.isEmpty ? e.bundle : e.name;
      _notify(r, HostNotice.covered(coveredText(name, bundle: e.bundle), coverId: e.id, dismissable: e.dismissable,
          desktop: !isDesktopApp(r.app)));
      notifyListeners();
      return;
    }
    if (e is AppOpenedEvent) {
      // The desktop session shows it already; A sends these for app sessions only.
      if (!isDesktopApp(r.app) && e.bundle.isNotEmpty) {
        final name = e.name.isEmpty ? e.bundle : e.name;
        _notify(r, HostNotice.opened(openedText(name), bundle: e.bundle, name: name));
        notifyListeners();
      }
      return;
    }
    if (e is AppStateEvent && !_appReportWanted(e)) return; // not from the rules now on this link
    final wasLocked = rs.screenLocked;
    _applyPortEvent(rs, e);
    if (e is ReadyEvent) _sendRules(r, rs, e.sid);
    if (e is AppStateEvent) {
      _trackAppState(r, rs, e.sid);
      _reportAppState(r);
    }
    if (e is ComposerDraftEvent && e.action != null) _nativeAction(rs, e.action!);
    if (e is ComposerDraftEvent && (e.send || e.retry)) unawaited(_submitNative(rs, e));
    if (e is ScreenLockedEvent) {
      if (wasLocked != e.locked) {
        _lockEpoch[e.sid] = (_lockEpoch[e.sid] ?? 0) + 1;
        if (wasLocked == false && e.locked) _manualLock.add(r.id);
        if (!e.locked) {
          _manualLock.remove(r.id);
          _unlockBusy.remove(r.id)?.cancel();
          _unlockRejected.remove(r.id);
        }
      }
      if (!e.locked) _autoUnconfirmed.remove(r.id);
      if (_unlockSeen.add(e.sid) && _countsForUnlock(r.app) && e.locked &&
          !windowsUserMode(r.id) &&
          !_manualLock.contains(r.id) && !_unlockBusy.containsKey(r.id)) {
        final start = _starts[e.sid];
        if (start != null) unawaited(_autoUnlock(r, start, _lockEpoch[e.sid]!));
      }
    }
    if (e is ScreenLockedEvent && wasLocked != e.locked) {
      if (r.app == 'desktop:') {
        for (final child in _records.values) {
          if (child.id == r.id && isDesktopScreen(child.app) && child.phase == Phase.live && !child.ending) {
            port!.setBanner(child.sid!, e.locked ? childLockText : '');
          }
        }
      } else if (isDesktopScreen(r.app)) {
        port!.setBanner(e.sid, e.locked ? childLockText : '');
      }
    }
    if (e is WindowsEvent) _syncHidden(rs);
    final start = _starts[e.sid];
    if (start != null && e is ClipsEvent) {
      resources.addClips(r.key, start, _sourceOf(r), e.clips, project: currentProject);
    } else if (start != null && e is TransferProgressEvent) {
      resources.transfer(r.key, start, _sourceOf(r), e, project: currentProject);
    }
    if (e is DisconnectedEvent && r.phase != Phase.disconnected) {
      if (r.ending) {
        _finishEnding(r);
      } else if (isTermApp(r.app) && e.reason == noSuchTextTerminal) {
        // A view the device found no terminal for: gone while the link was down, or a holder too busy to be found
        // just now. Its list says which; until then it is down without a retry.
        _disconnect(r, 'connection closed', retry: false);
        unawaited(_checkTermGone(r));
      } else if (isTermApp(r.app) && termEnded(e.reason)) {
        _termEnded(r);
      } else {
        _disconnect(r, e.reason);
      }
    } else if (e is DetachedEvent) {
      _syncHidden(rs);
      if (e.detached) _syncNotice(r);
      // A move of windows the scope hid: the new ones hide too, while the session is still outside.
      if (_hideOnDetach.remove(e.sid) && e.detached && !_sessionInScope(r.key)) _setDetachedHidden(rs, true);
      // Windows that come out while the app is locked (a move's new ones) hide at once.
      if (e.detached && _appLocked) portOf(e.sid)?.setDetachedHidden(e.sid, true);
      // The hub logs one line per move (R10); keys typed on the stage no longer go to it.
      if (_reachable(r)) hub!.note(e.sid, e.detached ? 'detach' : 'attach', rs.tabs.tabs.length);
      if (e.detached && pictureFocused == e.sid) _blur();
    } else if (e is WindowsEvent) {
      _swapIfReady(r);
    }
    notifyListeners();
  }

  Timer? _blockedTimer;

  /// The rules sent on each live link (by sid); [rulesOf] reads them.
  final Map<Object, ChosenRules> _rulesBySid = {};

  /// The app sessions that went ready: the ones whose rules [_resendRules] keeps current (also when none were sent).
  final Set<Object> _rulesReady = {};

  /// The (state, kind) each link last reported, to queue only changes; the first report is the starting point.
  final Map<Object, (String?, String?)> _appSeen = {};

  /// What was sent to the host on [sid]'s link: null for none (a terminal, the desktop, `stateRules: off`, no pack).
  ChosenRules? rulesOf(Object sid) => _rulesBySid[sid];

  /// Test seam: whether [sid] is still in the rules maps (rules sent, ready, state seen).
  @visibleForTesting
  (bool, bool, bool) debugRulesBookkeeping(Object sid) =>
      (_rulesBySid.containsKey(sid), _rulesReady.contains(sid), _appSeen.containsKey(sid));

  /// [sid]'s link is gone for good: its rules bookkeeping goes with it.
  void _forgetAppRules(Object sid) {
    _rulesBySid.remove(sid);
    _rulesReady.remove(sid);
    _appSeen.remove(sid);
  }

  /// A report counts only while rules are on for the link and it says it came from them: the pack and rev that
  /// were sent. (A report in flight when the rules went off or changed is late.) A report that names no pack
  /// (unreadable pack, or the host's last shrink) counts when rules were sent.
  bool _appReportWanted(AppStateEvent e) {
    final chosen = _rulesBySid[e.sid];
    if (chosen == null) return false;
    final a = AppState.parse(e.json);
    if (a == null) return false;
    // The host's last shrink step drops pack and rev; the one before cuts pack to 64 characters (Swift's
    // `prefix`, by grapheme clusters). Without a pack there is nothing to compare.
    final pack = a.pack;
    if (pack == null) return true;
    return pack == chosen.id.characters.take(64).string && a.rev == chosen.rev;
  }

  /// An app session is ready: the host gets the rules for it (again on every new link; a text terminal and the
  /// whole desktop have none). The library is read now, not cached: a relocate reloads it.
  void _sendRules(SessionRecord r, RemoteSession rs, Object sid) {
    final live = {for (final x in _records.values) ...[x.sid, x.lastSid]};
    _rulesBySid.removeWhere((k, _) => !live.contains(k));
    _rulesReady.removeWhere((k) => !live.contains(k));
    _appSeen.removeWhere((k, _) => !live.contains(k));
    if (isTermApp(r.app) || isDesktopApp(r.app) || _rulesBySid.containsKey(sid)) return;
    _rulesReady.add(sid);
    final chosen = stateRules.choose(r.app, rs.profile.stateRules);
    final port = portOf(sid);
    if (chosen == null || port == null) return;
    _rulesBySid[sid] = chosen;
    port.stateRules(sid, chosen.json);
  }

  /// The profile or the library changed: every live app session that was sent rules gets the new choice when it
  /// differs from what the host holds ("" when it is now off or has no pack). Unchanged sessions get nothing.
  void _resendRules() {
    for (final rs in remote.values) {
      final sid = rs.sid;
      final old = _rulesBySid[sid];
      if (!_rulesReady.contains(sid)) continue; // not ready yet (or a terminal, the desktop): ready sends them
      final port = portOf(sid);
      if (port == null || !_liveSid(sid)) continue;
      final chosen = stateRules.choose(rs.appId, rs.profile.stateRules);
      if (chosen?.json == old?.json) {
        if (chosen != null) _rulesBySid[sid] = chosen; // same text, maybe a new rev or tally
        continue;
      }
      if (chosen == null) {
        _rulesBySid.remove(sid);
      } else {
        _rulesBySid[sid] = chosen;
      }
      // What was inferred under the old rules is not true of the new: clear it (a late report is dropped by
      // [_appReportWanted]), so the lamp, the word and 需要你 fall back to what they are without rules.
      rs.clearAppState();
      _appSeen.remove(sid);
      final r = _recordOfSid(sid);
      if (r != null) _reportAppState(r);
      port.stateRules(sid, chosen?.json ?? '');
    }
  }

  /// Queues a change of the inferred state in the status queue (marked inferred); a state-less report is no change.
  void _trackAppState(SessionRecord r, RemoteSession rs, Object sid) {
    final a = rs.appState;
    final ps = rs.inferredPs;
    if (a == null || ps == null) return;
    final now = (a.state, a.kind);
    final was = _appSeen[sid];
    _appSeen[sid] = now;
    if (was == null || was == now) return;
    final row = HintRecord(uiMNow.msAtSays(r.appName, deviceName(r.id), programWord(ps)), _now(),
        device: r.id, app: r.app, title: r.appName, lamp: programLamp(ps), inferred: true);
    _queue(row);
    // [_reportAppState] runs next and reports this state: the service's row for it stands in for this one.
    if (_reportTo(r) != null && _appReportOf(r) != null) _reportedRow[row] = true;
  }

  /// The app's own queue rows whose state went to the service as a report.
  final _reportedRow = Expando<bool>();

  /// The device fingerprint each record's state was last reported under (by record key): a gone goes there.
  final Map<String, String> _reportedFp = {};

  /// [id]'s device fingerprint from the hub's host list; null when unknown (never been through `rapp/2`).
  String? _hostFp(String id) => hub?.hosts.where((h) => h.id == id).firstOrNull?.fp;

  /// Tells the state service who this app is: the hub's own fingerprint and device name.
  void _tellMe() {
    final h = hub;
    if (h != null) stateSync?.out.setMe(h.meFp, h.meName);
  }

  /// Reports [r]'s inferred state to the state service (spec §8): what [RemoteSession.inferredPs] says, except an
  /// unsure block; none of that, and a record that is gone, report gone. A text terminal or the desktop has none,
  /// and a device whose fingerprint is unknown is not reported.
  void _reportAppState(SessionRecord r, {bool gone = false}) {
    final out = stateSync?.out;
    if (out == null) return;
    final now = gone ? null : _appReportOf(r);
    if (now == null) {
      final fp = _reportedFp.remove(r.key);
      if (fp != null) out.report(fp: fp, id: r.id, session: r.app, now: null);
      return;
    }
    final fp = _reportTo(r);
    if (fp == null) return;
    _reportedFp[r.key] = fp;
    out.report(fp: fp, id: r.id, session: r.app, now: now);
  }

  /// The device fingerprint [r]'s state goes to: null with no state service, for a text terminal or the desktop,
  /// while the device's fingerprint is unknown, and for this app's own device (on macOS and Linux the app's
  /// fingerprint is that device's own, the sender its service reports under).
  String? _reportTo(SessionRecord r) {
    if (stateSync == null || isTermApp(r.app) || isDesktopApp(r.app)) return null;
    final fp = _hostFp(r.id);
    return fp == null || fp == hub?.meFp ? null : fp;
  }

  /// What [r]'s live link infers, as reported: null for none and for an unsure block.
  AppReport? _appReportOf(SessionRecord r) {
    final rs = r.sid == null ? null : remote[r.sid];
    final ps = rs?.inferredPs;
    final a = rs?.appState;
    if (ps == null || a == null || (ps.state == 'blocked' && !rs!.inferredNeed)) return null;
    return (state: ps.state, kind: ps.state == 'blocked' ? ps.kind : null, app: a.pack, name: r.appName);
  }

  /// Each record's latest host notice (by record key: a reconnect keeps it), and its expiry.
  final _notices = <String, ({HostNotice notice, Timer timer, int epoch})>{};

  /// The notice for what is on show, if any.
  HostNotice? get hostNotice => currentKey == null ? null : _notices[currentKey]?.notice;

  int _noticeEpoch = 0;

  void _notify(SessionRecord r, HostNotice n) {
    _notices.remove(r.key)?.timer.cancel();
    final epoch = ++_noticeEpoch;
    late final Timer t;
    t = Timer(hostNoticeFor, () {
      if (_disposed || !identical(_notices[r.key]?.timer, t)) return;
      _clearHostNotice(r.key);
      notifyListeners();
    });
    _notices[r.key] = (notice: n, timer: t, epoch: epoch);
    _syncNotice(r);
  }

  void _syncNotice(SessionRecord r) {
    final entry = _notices[r.key], sid = r.sid;
    if (entry == null || sid == null) return;
    final n = entry.notice;
    portOf(sid)?.nativeHostNotice(sid, epoch: entry.epoch, text: n.text, actions: [
      if (n.dismissable && n.coverId != null) {'id': 'dismiss', 'label': uiMNow.msNoticeCloseIt},
      if (n.desktop) {'id': 'desktop', 'label': uiMNow.msNoticeInDesktop},
      if (n.bundle != null) {'id': 'open', 'label': uiMNow.msOpen},
      {'id': 'close', 'label': uiMNow.msNoticeDismiss},
    ]);
  }

  void _clearHostNotice(String key) {
    final entry = _notices.remove(key);
    entry?.timer.cancel();
    final sid = _records[key]?.sid;
    if (entry != null && sid != null) {
      portOf(sid)?.nativeHostNotice(sid, epoch: entry.epoch, text: '', actions: const []);
    }
  }

  void _nativeNoticeAction(SessionRecord r, HostNoticeActionEvent e) {
    final entry = _notices[r.key];
    if (entry == null || entry.epoch != e.epoch || r.phase != Phase.live || r.ending) return;
    final n = entry.notice;
    switch (e.action) {
      case 'dismiss':
        if (!n.dismissable || n.coverId == null) return;
        portOf(e.sid)?.dismissCover(e.sid, n.coverId!);
      case 'desktop':
        if (!n.desktop) return;
        unawaited(openOrSwitch(r.id, 'desktop:', uiMNow.msDesktop));
      case 'open':
        if (n.bundle == null) return;
        unawaited(openOrSwitch(r.id, n.bundle!, n.name!));
      case 'close':
        break;
      default:
        return;
    }
    _clearHostNotice(r.key);
    notifyListeners();
  }

  /// The notice on show goes (its ×, or after one of its buttons).
  void closeHostNotice() {
    final k = currentKey;
    if (k == null) return;
    _clearHostNotice(k);
    notifyListeners();
  }

  /// 「在桌面会话里处理」: the desktop session of the device on show opens, or comes forward.
  void noticeDesktop() {
    final r = currentRecord;
    if (r == null) return;
    closeHostNotice();
    unawaited(openOrSwitch(r.id, 'desktop:', uiMNow.msDesktop));
  }

  /// 「关掉它」: A closes the cover (A itself refuses anything not safe to close).
  void noticeDismiss() {
    final r = currentRecord;
    final id = hostNotice?.coverId;
    final sid = r?.sid;
    if (r == null || id == null || sid == null || r.phase != Phase.live) return;
    portOf(sid)?.dismissCover(sid, id);
    closeHostNotice();
  }

  /// 「打开」: the app A just opened, as a session of its own.
  void noticeOpen() {
    final r = currentRecord;
    final n = hostNotice;
    if (r == null || n == null || n.bundle == null) return;
    closeHostNotice();
    unawaited(openOrSwitch(r.id, n.bundle!, n.name!));
  }

  void _inputFeedback(SessionRecord r, String by) {
    const prefix = 'unlock-failed: ';
    if (by.startsWith(prefix)) {
      // Keep the timer: an unconfirmed automatic attempt must still disable
      // auto entry. Its timeout must not overwrite the host's specific reason.
      if (_unlockBusy.containsKey(r.id)) _unlockRejected.add(r.id);
      if (currentRecord?.id == r.id) {
        hint = uiMNow.msUnlockFailed(by.substring(prefix.length));
        notifyListeners();
      }
    } else if (r.key == currentKey) {
      _showBlocked(by);
    }
  }

  /// 「远端正在被 X 操作」 for [blockedHintFor], only while it is still the hint.
  void _showBlocked(String by) {
    final text = inputBlockedHint(by);
    hint = text;
    _blockedTimer?.cancel();
    _blockedTimer = Timer(blockedHintFor, () {
      if (_disposed || hint != text) return;
      hint = '';
      notifyListeners();
    });
    notifyListeners();
  }

  /// [sid] is what a frozen record keeps on the stage: its writing panel sends nothing (offline-freeze). Nor while
  /// another macOS account has A's screen (view only, multi-account §4.3).
  bool sendBlocked(Object sid) =>
      _appLocked || remote[sid]?.viewOnly == true || _records.values.any((r) => r.frozen && (r.lastSid ?? r.sid) == sid);

  // ---- the app lock (app-lock spec §5): the sessions stay connected, but nothing goes to them ----

  bool _appLocked = false;

  /// The lock screen is up: [sendBlocked] holds for every session, no picture takes the keys, the clipboard is as with
  /// the app out of front, detached windows hide, and the ports drop what [goesWhileLocked] refuses.
  bool get appLocked => _appLocked;

  /// Locks or opens the app. Locking first lets go of everything held: the key row's sticky modifiers, the picture's
  /// keys (the port then releases the rest), a voice input under way, and the writing panel's caret on macOS (the
  /// runner hands the keys back to Flutter, where the lock screen is).
  void setAppLocked(bool locked) {
    if (_disposed || locked == _appLocked) return;
    if (locked) {
      appLatch.releaseAll();
      _blur();
      final v = _voice;
      if (v != null && v.phase != VoicePhase.idle) unawaited(v.cancel());
    }
    _appLocked = locked;
    port?.setLocked(locked);
    termPort?.setLocked(locked);
    // Windows the scope hid stay as they are; the others hide now and come back when it opens.
    for (final rs in remote.values) {
      if (rs.detached && !rs.scopeHidden) portOf(rs.sid)?.setDetachedHidden(rs.sid, locked);
    }
    notifyListeners(); // the clipboard follows, and every gate reading [sendBlocked]
    if (!locked) {
      // What the network took down while the lock was up opens now (SF-261213-25), then the devices are looked at.
      if (_reopenOnUnlock) {
        _reopenOnUnlock = false;
        for (final id in {for (final r in _records.values) r.id}) {
          if (!deviceFolded(id)) _reopenDropped(id);
        }
      }
      devicesBack();
    }
  }

  /// What ends view only [otherUserQuiet] after the host's last `other user`, by sid.
  final _otherUserTimers = <Object, Timer>{};

  /// A's host says another macOS account has its screen: view only until it stops saying so for [otherUserQuiet].
  void _otherUser(RemoteSession rs) {
    final sid = rs.sid;
    final was = rs.viewOnly;
    rs.setOtherUser(_now());
    _otherUserTimers.remove(sid)?.cancel();
    _otherUserTimers[sid] = Timer(otherUserQuiet, () {
      _otherUserTimers.remove(sid);
      if (_disposed || !identical(remote[sid], rs)) return;
      rs.setOtherUser(null);
      _viewOnlyChanged(rs);
    });
    if (!was) _viewOnlyChanged(rs);
  }

  /// The stage, the card and a detached window's banner follow [rs]'s view only.
  void _viewOnlyChanged(RemoteSession rs) {
    portOf(rs.sid)?.setBanner(rs.sid, rs.viewOnly ? otherUserViewOnlyText : _lockBannerOf(rs.sid));
    _remap();
    notifyListeners();
  }

  /// A detached window's banner without view only: a desktop screen of a locked desktop says so.
  String _lockBannerOf(Object sid) {
    final r = _recordOfSid(sid);
    if (r == null || !isDesktopScreen(r.app)) return '';
    final main = _records['${r.id}/desktop:'];
    return remote[main?.sid]?.screenLocked == true ? childLockText : '';
  }

  String _sourceOf(SessionRecord r) => '${r.appName} @ ${deviceName(r.id)}';

  /// The link of [r] ended with [raw] (the runner's or the hub's words): the record stays, with its
  /// last frame, until the user reconnects or ends it. [retry] false: no automatic try is planned.
  /// Callers notify.
  void _disconnect(SessionRecord r, String raw,
      {bool hint = false, String? hintText, bool failedOpen = false, bool retry = true, bool reopening = false}) {
    if (isDesktopScreen(r.app)) {
      if (r.sid != null) port?.close(r.sid!);
      _endRecord(r);
      return;
    }
    if (r.app == 'desktop:') _endDesktopChildren(r.id);
    _screenWaits.remove(r)?.cancel();
    _screenLate.remove(r);
    // [reopening]: [_reopen] reconnects by itself. Else the screen moved under it: the device's own word for it
    // (`SCREEN_CHANGED`), or a close right after a screen change, or a screen other than the one it was opened on.
    if (!reopening && !failedOpen && r.app == 'desktop:' && !r.own && !r.userDisconnect && followsScreen(r.id) && _movedUnder(r, raw)) {
      // The device ended it because the screen moved: it opens again at once, saying nothing.
      hint = false;
      retry = false;
      Future.microtask(() => _records[r.key] == r && !_disposed ? reconnect(r.key, auto: true) : null);
    }
    final x = _reroutes[r];
    if (x != null && x.fresh != null && x.fresh == r.sid && r.lastSid != null) {
      // The new session of a move went before it took the stage: the old one carries on.
      _rerouteFailed(r);
      return;
    }
    _rerouteEnd(r, false);
    if (r.lastSid != null) {
      // A reconnect that never reached the stage: its new sid goes, the old picture stays.
      final fresh = r.sid;
      if (fresh != null) {
        final start = _starts.remove(fresh);
        if (start != null) resources.linkDown(start);
        _keepIn(r.lastSid, _endTidy(fresh));
        remote.remove(fresh)?.dispose();
        _forgetAppRules(fresh);
        _sentFps.remove(fresh);
        _waiting.remove(fresh)?.timer.cancel();
        portOf(fresh)?.close(fresh);
      }
      r.sid = r.lastSid;
      r.lastSid = null;
    }
    _batchEnded.remove(r.key);
    final sid = r.sid;
    final start = _startOf(sid);
    if (start != null) resources.linkDown(start);
    final rs = sid == null ? null : remote[sid];
    r.phase = Phase.disconnected;
    r.reason = r.userDisconnect ? 'user' : raw;
    // Frozen only over something on show: a first open that failed has no picture to keep. A link that went for a
    // reason that does not retry by itself stays frozen too while its writing panel is in use: the panel and what was
    // said in it do not go away with the picture (voice-keep). Not after the user's own disconnect, nor where the
    // disconnected stage's own button is the way back (the password), nor when another device took the session.
    final inUse = rs != null &&
        !r.userDisconnect &&
        !needsPassword(r.reason) &&
        !takenOver(r.reason) &&
        _panelInUse(r, rs);
    r.frozen = (_comesBack(r.reason) || inUse) && rs != null;
    if (r.frozen) {
      r.frozeFor = r.reason;
      rs?.policy.cancel();
    }
    r.seq = ++_seq;
    if (rs != null) {
      r.choice = rs.choice;
      r.pinned = rs.streamPinned;
      r.window = rs.currentWindow;
      rs.bytesPerSecond = 0;
      if (sid != null) portOf(sid)?.freeze(sid, r.reason ?? raw);
      rs.linkDown(); // the runner may have said nothing (hub-first): same cleanup as its word
    }
    if (sid != null) {
      _sentFps.remove(sid);
      _waiting.remove(sid)?.timer.cancel();
      if (pictureFocused == sid) _blur();
    }
    final auto = retry && _planRetry(r);
    // A failed open that starts waiting still says why once; later automatic tries stay quiet.
    if (hint && (!auto || (failedOpen && r.retry?.$1 == 0))) this.hint = hintText ?? uiMNow.msSessionDropped(r.appName, disconnectWord(r.reason));
  }

  /// The hub was running at the last look: to see it come back (awake spec §3.2 A).
  bool _hubWasAlive = true;

  /// A drop for this reason is tried again by itself: the network's (`autoReconnects`), or the hub's own exit when
  /// the hub comes back by itself (awake spec §3.2 A).
  bool _comesBack(String? raw) =>
      autoReconnects(raw) || ((raw == 'rapp-hub exited' || raw == 'rapp-hub restarted') && hub?.respawn != null);

  /// The hub came back by itself: every record that waits reconnects, one every 200 ms, then the devices quietly.
  void _hubBack() {
    if (_disposed || !hubUsable) return;
    _retryEach([
      for (final r in _records.values)
        if (r.phase == Phase.disconnected && r.retry != null && !waitsForPeer(r)) r,
    ]);
    devicesBack();
    notifyListeners();
  }

  /// Per-record timers of the automatic reconnect (the record's `retry` says the rest).
  final Map<String, Timer> _retryTimers = {};

  /// After [r] went down: schedules the next automatic try when it is due. True: it did.
  /// A failed open (the first one, or a manual reconnect) for a network reason waits too (§5.3.7).
  bool _planRetry(SessionRecord r) {
    if (backgrounded) {
      // The iPad app is in the background (spec §9): nothing reconnects until it comes back, which
      // tries again whatever still waits.
      _retryTimers.remove(r.key)?.cancel();
      return false;
    }
    final cur = r.retry;
    final int attempt;
    if (cur != null) {
      if (stopsAutoReconnect(r.reason)) {
        _stopRetry(r);
        return false;
      }
      attempt = cur.$1 + 1;
    } else if (_comesBack(r.reason)) {
      attempt = 0;
    } else {
      return false;
    }
    _retryTimers.remove(r.key)?.cancel();
    // The hub is down and comes back by itself (awake spec §3.2 A): no timer, its coming back reconnects.
    if (!hubUsable && hub?.respawn != null) {
      r.retry = (attempt, DateTime.now());
      return true;
    }
    // An offline host: no timer, the hub watches for it (`presence online` reconnects). A relayed
    // session while the link to the relay is down: no timer, the link coming back reconnects.
    if (waitsForPeer(r) || _held(r)) {
      r.retry = (attempt, DateTime.now());
      _syncWatch(r.id);
      return true;
    }
    final wait = reconnectWait(attempt);
    r.retry = (attempt, DateTime.now().add(wait));
    _retryTimers[r.key] = Timer(wait, () {
      _retryTimers.remove(r.key);
      if (_disposed || _records[r.key] != r || r.retry == null) return;
      if (!hubUsable && r.phase == Phase.disconnected && hub?.respawn != null) return; // the hub coming back retries
      if (r.phase != Phase.disconnected || !hubUsable) {
        r.retry = null;
        notifyListeners();
        return;
      }
      if (_held(r)) {
        notifyListeners(); // the wait word changes; the link coming back reconnects
        return;
      }
      reconnect(r.key, auto: true);
    });
    _syncWatch(r.id);
    return true;
  }

  /// Cancels [r]'s automatic reconnect, if any. Callers notify.
  void _stopRetry(SessionRecord r) {
    _retryTimers.remove(r.key)?.cancel();
    r.retry = null;
    _syncWatch(r.id);
  }

  /// The level of the link to the relay last seen (`HubClient.net`), to see it come back.
  NetLevel? _netLevel;

  /// The link to the relay is down (the network marker's 断开).
  bool get netDown => hub?.net?.level == NetLevel.down;

  /// Nothing gets out of this phone or tablet (phone-offline spec): no network, or the app not allowed to use it (iOS
  /// cannot tell the two apart). Set by the app's start, which no longer waits for it; the home page says so.
  bool noNetwork = false;

  /// Words in the chats' inputs, while the app lives (phone-offline spec: memory only, never on disk).
  final chatDrafts = ChatDrafts();

  /// This app's page in the system settings, for the no-network line; null: no button.
  VoidCallback? openNetSettings;

  void setNoNetwork(bool v) {
    if (noNetwork == v || _disposed) return;
    noNetwork = v;
    notifyListeners();
  }

  /// [r] goes (or went) through the relay: its path says so, or its failure was the relay's word.
  bool relayed(SessionRecord r) {
    if (r.path == 'relay') return true;
    final d = dropOf(r.reason);
    return d == Drop.peerOffline || d == Drop.relayUnreachable;
  }

  /// What [r]'s automatic retry waits for, for the disconnected stage (`waitWord`).
  String? waitWordOf(SessionRecord r) => waitWord(r, relayed: relayed(r), net: hub?.net?.level);

  /// [r] waits for its host to come online (an automatic retry after 对方离线).
  bool waitsForPeer(SessionRecord r) => r.retry != null && dropOf(r.reason) == Drop.peerOffline;

  /// [r]'s automatic retry waits for the link to the relay.
  bool _held(SessionRecord r) => relayed(r) && netDown;

  /// Hosts the hub was asked to watch (`{"cmd":"watch"}`).
  final Set<String> _watching = {};

  /// Tells the hub to watch host [id] while a record of it waits for it, and to stop after.
  void _syncWatch(String id) {
    final h = hub;
    if (h == null || !h.alive) {
      _watching.clear();
      return;
    }
    final want = _records.values.any((r) => r.id == id && r.phase == Phase.disconnected && waitsForPeer(r));
    if (want == _watching.contains(id)) return;
    want ? _watching.add(id) : _watching.remove(id);
    h.watch(id, want);
  }

  /// Host [id] came online: its records waiting for it reconnect, one every 200 ms. The hub's
  /// watch ended with that answer.
  void _peerBack(String id) {
    _watching.remove(id);
    _retryEach([
      for (final r in _records.values)
        if (r.id == id && r.phase == Phase.disconnected && waitsForPeer(r)) r,
    ]);
  }

  /// The link to the relay is back: relayed records waiting on it reconnect, one every 200 ms.
  /// Those waiting for an offline host keep waiting for it.
  void _netBack() {
    _retryEach([
      for (final r in _records.values)
        if (r.phase == Phase.disconnected && r.retry != null && relayed(r) && !waitsForPeer(r)) r,
    ]);
  }

  /// [_retryEach], also for those with no automatic try planned (the 「重连」 of a device).
  void _retryNow(List<SessionRecord> rs) {
    for (final r in rs) {
      r.retry ??= (0, DateTime.now());
    }
    _retryEach(rs);
  }

  /// Reconnects [rs] automatically, the first at once, each next one 200 ms later, so they do not
  /// all ask the relay in the same instant.
  void _retryEach(List<SessionRecord> rs) {
    for (final (i, r) in rs.indexed) {
      _retryTimers.remove(r.key)?.cancel();
      _retryTimers[r.key] = Timer(Duration(milliseconds: 200 * i), () {
        _retryTimers.remove(r.key);
        if (_disposed || _records[r.key] != r || r.retry == null) return;
        if (r.phase != Phase.disconnected || !hubUsable) return;
        reconnect(r.key, auto: true);
      });
    }
  }

  /// A live relayed session of host [id] whose far segment (relay to the host) is weak.
  bool peerWeak(String id) {
    for (final r in _records.values) {
      if (r.id != id || r.phase != Phase.live || r.path != 'relay') continue;
      final rs = r.sid == null ? null : remote[r.sid];
      if (rs == null) continue;
      final seg = segments(path: r.path, wholeMs: rs.rttMs, net: hub?.net);
      if (seg.peer != null && seg.peer! >= weakRttMs) return true;
    }
    return false;
  }

  /// 「停止」 on the disconnected stage or the offline bar.
  void stopReconnect(String key) {
    final r = _records[key];
    if (r == null || r.retry == null) return;
    _stopRetry(r);
    r.stopped = r.phase != Phase.disconnected; // a try in flight finishes by [_stopTry]
    notifyListeners();
  }

  void stopReconnectCurrent() {
    final k = currentKey;
    if (k != null) stopReconnect(k);
  }

  /// The try in flight of [r] finishes after 「停止」: a frozen record stays frozen under its bar, with
  /// its network words, 「重连」 and no new try (offline-freeze spec); any other is the user's own
  /// disconnect. Callers notify.
  void _stopTry(SessionRecord r) {
    r.stopped = false;
    r.frozen ? _disconnect(r, r.frozeFor ?? 'connection closed', retry: false) : _disconnect(r, 'user');
  }

  /// [r] was being ended and its link went away before the runner's `ClosedEvent`: that finishes
  /// the end; it never turns 已断开 (S5-5b). Callers notify.
  void _finishEnding(SessionRecord r) {
    final batch = _batchEnded.contains(r.key); // 全部结束 already said so (K13)
    _endRecord(r);
    if (!batch && !isDesktopScreen(r.app)) hint = uiMNow.msEndedApp(r.appName);
  }

  /// Takes [r] off the list and steps to the next session if it was current. Callers set the hint.
  void _endRecord(SessionRecord r) {
    _screenWaits.remove(r)?.cancel();
    _screenLate.remove(r);
    _notices.remove(r.key)?.timer.cancel();
    _reportAppState(r, gone: true);
    if (r.app == 'desktop:') {
      _endDesktopChildren(r.id);
      _desktopDisplays.remove(r.id);
      _hintedScreens.remove(r.id);
    }
    _rerouteEnd(r, false);
    _batchEnded.remove(r.key);
    _stopRetry(r);
    // Only open sessions: a standby card is never the one to move to.
    final oldGroups = _openGroups;
    final old = r.lastSid;
    if (old != null) portOf(old)?.close(old); // reconnected but not swapped yet: the old session is still open
    // Before a swap the old session is the one on show, the one written in. A waiting tidy's
    // original goes after the editor's text is read (an editor makes a keep asynchronous).
    final originals = [
      for (final sid in [r.sid, old])
        if (sid != null) ?_endTidy(sid),
    ];
    final shown = remote[old] ?? remote[r.sid];
    unawaited(recorder.sessionEnded(shown, _metaOf(r, shown),
        record: shown?.recordsInput ?? profiles.resolve(r.app).recordInput, extra: originals));
    _releaseUnlockBusy(r);
    for (final sid in [r.sid, old]) {
      if (sid == null) continue;
      remote.remove(sid)?.dispose();
      _forgetAppRules(sid);
      _unlockSeen.remove(sid);
      _lockEpoch.remove(sid);
      _sentFps.remove(sid);
      _waiting.remove(sid)?.timer.cancel();
    }
    resources.sessionEnded(r.key, {
      for (final sid in [r.sid, old])
        if (sid != null) ?_starts.remove(sid),
    });
    _records.remove(r.key);
    _sidKeys.removeWhere((_, k) => k == r.key);
    termPort?.release(r.key);
    _remap();
    if (currentKey == r.key) {
      _currentEnded(() => isDesktopScreen(r.app) && _records.containsKey('${r.id}/desktop:')
          ? '${r.id}/desktop:'
          : _nextAfterEnd(oldGroups, r.key, _records.containsKey));
    }
  }

  /// The old session [old] of a reconnect goes for good and [fresh] stands for the window now:
  /// what was written in the old composer carries over (text only; a terminal's blocks too, its port holds them on).
  void _dropOld(Object old, Object? fresh) {
    final gone = remote.remove(old);
    _forgetAppRules(old);
    if (gone == null) return;
    final to = fresh == null ? null : remote[fresh];
    final tidy = _tidies.remove(old);
    if (tidy != null) {
      if (to != null) {
        _tidies.remove(fresh)?.dispose();
        _tidies[fresh!] = tidy..moveTo(fresh);
      } else {
        // No successor yet (the old end came before the new open): into the old draft, which the
        // record keeps for the next open (review 2026-11-20 #1).
        final original = tidy.end();
        tidy.dispose();
        if (original != null) gone.composer.keepNow(original, said: true);
      }
    }
    final moved = to?.composer.adoptFrom(gone.composer, keepBlocks: isTermApp(gone.appId));
    to?.adoptZoom(gone);
    recorder.detach(gone, to: to, moved: moved);
    gone.dispose();
  }

  /// A reconnect's first window with a picture: the new session takes the stage, the old one goes.
  void _swapIfReady(SessionRecord r) {
    final old = r.lastSid;
    final fresh = r.sid;
    if (old == null || fresh == null) return;
    final rs = remote[fresh];
    // A terminal has no picture: its first window table is what it shows.
    final shows = termPort?.owns(fresh) == true ? rs?.windows.isNotEmpty : rs?.windows.any((w) => w.hasPicture);
    if (rs == null || shows != true) return;
    final detached = remote[old]?.detached ?? false;
    final hiddenByScope = remote[old]?.scopeHidden ?? false;
    // A frozen stage keeps its writing panel: open (and focused) before, open (and focused) after.
    final oldComposer = remote[old]?.composer;
    // A disconnected stage hid the panel: it comes back open if it held text (voice-keep).
    final keepOpen = oldComposer?.open == true && (r.frozen || oldComposer!.draft.isNotEmpty || oldComposer.failed.isNotEmpty);
    final keepFocus = keepOpen && oldComposer?.editorFocused == true;
    portOf(old)?.close(old);
    _dropOld(old, fresh);
    if (keepOpen) {
      rs.composer.open = true;
      if (keepFocus) rs.composer.wantFocus();
    }
    final start = _starts.remove(old);
    if (start != null) resources.linkDown(start); // what it was still sending ends 没传完
    // A frozen terminal's stage element is reused: it keeps its focus, so the fresh sid is not newly staged.
    if (r.frozen && termPort?.owns(fresh) == true && identical(r, currentRecord)) _stagedTerm = fresh;
    r.lastSid = null;
    r.frozen = false;
    if (_reroutes.containsKey(r)) {
      if (pictureFocused == old) {
        // A move: the keys typed into the old picture go on into the new one.
        pictureFocused = fresh;
        _sendFocus(fresh);
      }
      // A move keeps the session where the user put it: off the stage stays off.
      if (detached && portOf(fresh)?.supportsDetach == true) {
        if (hiddenByScope) _hideOnDetach.add(fresh);
        unawaited(_detachSession(rs));
      }
    }
    _rerouteEnd(r, true);
  }

  /// Opens (or reopens, [reconnect]) the hub session of [r] and starts the runner on it.
  /// [quiet]: no 「已打开」 hint at the end (failures still say why).
  /// [reroute]: a move of the live [r] onto the hub's new link ([reroute] the method). The old session
  /// stays the record's own until the new one has opened; then it is [SessionRecord.lastSid], on the
  /// stage until [_swapIfReady]. Failing, it stays on its route and nothing is said.
  Future<void> _connect(SessionRecord r, {bool reconnect = false, bool quiet = false, bool reroute = false}) async {
    final x = reroute ? _reroutes[r] : null;
    final old = r.sid;
    final term = isTermApp(r.app);
    if (term && termPort == null) {
      // No terminal port here: nothing is opened, the record fails like a failed open.
      _disconnect(r, noTermPortWord, hint: true, failedOpen: true);
      notifyListeners();
      return;
    }
    if (deviceFolded(r.id)) {
      // Folded (SF-261212-11): nothing connects to it but the user opening it, which takes it off the list first.
      if (reroute) {
        if (_reroutes[r] == x) _rerouteFailed(r);
      } else if (r.phase != Phase.disconnected) {
        _disconnect(r, deviceFoldedReason, retry: false);
      }
      notifyListeners();
      return;
    }
    final folds = _foldEpoch[r.id];
    final epoch = _backgroundEpoch;
    final HubSession s;
    try {
      r.screenKey = _following(r) ? _followKey(r.id) : null;
      r.askedFollow = _following(r) && !r.own;
      if (!reroute) _armScreenWait(r);
      s = await hub!.open(r.id, r.app, embed: true, reconnect: reconnect, follow: r.askedFollow);
    } catch (e) {
      if (!reroute && epoch != _backgroundEpoch) return; // the background already settled the record
      if (folds != _foldEpoch[r.id]) return; // so did folding the device
      if (reroute) {
        if (_reroutes[r] == x) _rerouteFailed(r);
        notifyListeners();
        return;
      }
      if (r.ending) return;
      if (r.stopped) {
        _stopTry(r);
        notifyListeners();
        return;
      }
      if (_following(r) && !r.own && screenOf(r.id)?.own == false && !r.userDisconnect) {
        // The screen could not be shown (no screen host yet, say): the owner's own desktop, once.
        _noScreenPicture(r, error: '$e');
        return;
      }
      final missing = missingFromError('$e');
      _disconnect(r, '$e',
          hint: true, hintText: missing == null ? null : remoteHint(deviceName(r.id), missing), failedOpen: true);
      notifyListeners();
      return;
    }
    if (!reroute && epoch != _backgroundEpoch) {
      // Opened from before the app went to the background (spec §9): the background disconnected the
      // record meanwhile, and coming back opens anew. This session is not wanted, and it never starts.
      _quiet.add(s.sid);
      hub!.close(s.sid, reason: 'background');
      return;
    }
    if (folds != _foldEpoch[r.id]) {
      // The device was folded while this opened ([_leaveDevice] settled the record): this session is not wanted.
      _quiet.add(s.sid);
      hub!.close(s.sid, reason: 'background');
      return;
    }
    if (r.ending || (reroute && (_reroutes[r] != x || !_movable(r) || r.sid != old))) {
      // Ended while it was connecting (R14), or a move that was dropped or timed out meanwhile:
      // the session that just opened is not wanted.
      _quiet.add(s.sid);
      hub!.close(s.sid);
      if (reroute && _reroutes[r] == x) _rerouteEnd(r, false);
      return;
    }
    if (r.stopped) {
      // 「停止」 came while it was opening: the new link is closed quietly, the record stays disconnected.
      _quiet.add(s.sid);
      hub!.close(s.sid);
      _stopTry(r);
      notifyListeners();
      return;
    }
    if (x != null) {
      r.lastSid = old;
      x.fresh = s.sid;
      x.path = s.path; // the label follows at the swap: until then the stage shows the old route
    } else {
      r.path = s.path;
    }
    r.sid = s.sid;
    _sidKeys[s.sid] = r.key;
    if (term) termPort!.bind(s.sid, key: r.key, device: r.id, term: r.app, here: r.id == data.deviceId());
    _starts[s.sid] = _Start(s.sid);
    _releaseUnlockBusy(r);
    _unlockSeen.remove(s.sid);
    _lockEpoch.remove(s.sid);
    final rs = RemoteSession(s.sid, r.appName, onResize: (w, a, b) {
          if (_liveSid(s.sid) && !phoneForm) portOf(s.sid)!.resize(s.sid, w, a, b);
        },
        onSelect: (w) {
          if (_liveSid(s.sid)) portOf(s.sid)!.selectWindow(s.sid, w);
        },
        onStream: (choice) => _streamChanged(r, choice),
        onDropBlock: (n) => (term ? termPort! : port!).composerDropBlock(s.sid, n),
        appId: r.app,
        onReturn: () {
          if (_liveSid(s.sid)) portOf(s.sid)!.key(s.sid, returnKeyCode, 0);
        },
        onSentReturn: term
            ? () {
                if (_liveSid(s.sid)) termPort!.returnAfterSend(s.sid);
              }
            : null,
        onSelectInput: (id) {
          if (_liveSid(s.sid)) portOf(s.sid)!.selectInput(s.sid, id);
        },
        onAutoEnglish: (on) {
          if (_liveSid(s.sid)) portOf(s.sid)!.autoEnglish(s.sid, on);
        },
        onClick: (w, at) {
          if (!_liveSid(s.sid)) return;
          portOf(s.sid)!.mouse(s.sid, w, 'down', 'left', at.dx, at.dy, 1);
          portOf(s.sid)!.mouse(s.sid, w, 'up', 'left', at.dx, at.dy, 1);
        },
        onView: (w, rect, z) {
          if (_liveSid(s.sid)) portOf(s.sid)!.setView(s.sid, w, rect, z);
        },
        onComposeKey: () => tidyIfAny(s.sid)?.closed(),
        followNewTabs: !term);
    rs.composer.onBlur = () => imeIntent?.focus(rs.sid, false);
    rs.composer.onAiSent = (ai, text) => _offerEditLearns(rs.sid, ai.original, editLearns(ai.original, ai.result, text));
    // Without the AI: what the user changed in the device's fixed words, against what was heard (spec D8).
    rs.composer.onHeardSent = (h, text) => _offerEditLearns(rs.sid, h.heard, editLearns(h.heard, h.fixed, text));
    final prof = profiles.resolve(r.app);
    rs.setProfile(prof);
    // Wired before any swap's adoptFrom; a reconnect's old session hands its text over itself.
    recorder.attach(rs, () => _metaOf(r, rs), restore: r.lastSid == null);
    // A tidy that was waiting when the app last went: its original comes back once.
    if (r.lastSid == null) {
      final back = _tidyHeld.take(r.key);
      if (back != null) rs.composer.keepNow(back, said: true);
      // A hold the app quit in the middle of (voice-keep).
      final said = _voiceHeld.take(r.key);
      if (said != null) rs.composer.keepNow(said, said: true);
      // Said and never sent, from before (a restart, a session that ended): back in sight.
      if (rs.composer.said && rs.composer.draft.isNotEmpty && rs.composerAllowed) rs.composer.open = true;
    }
    rs.composer.recall = () => [for (final e in recallOf(rs)) e.text];
    if (prof.name != null) _log('rapp: app 配置「${prof.name}」');
    rs.choice = r.choice;
    rs.streamPinned = r.pinned;
    rs.preferWindow(r.window);
    rs.own = r.own;
    remote[s.sid] = rs;
    _screenOpened(r);
    rs.addListener(_syncCompose);
    rs.composer.addListener(_syncCompose); // the panel opening or closing moves [_voiceFor]
    r.phase = Phase.live;
    if (r.lastSid == null) r.frozen = false; // no old picture to swap out: nothing stays frozen
    final c = r.choice;
    try {
      final p = s.port, tk = s.token;
      if (p == null || tk == null) throw uiMNow.msHubNoPort;
      await (term ? termPort! : port!).start(StartArgs(s.sid, p, tk, c.mode, c.fps, c.density));
    } catch (e) {
      if (r.sid != s.sid) return; // it was dropped while starting: that already settled the record
      if (x != null && _reroutes[r] == x && !r.ending && _records[r.key] == r) {
        _rerouteFailed(r);
        notifyListeners();
        return;
      }
      final original = _endTidy(s.sid);
      if (original != null) remote[s.sid]?.composer.keepNow(original, said: true); // the record's draft keeps it
      remote.remove(s.sid)?.dispose();
      _forgetAppRules(s.sid);
      _starts.remove(s.sid);
      _quiet.add(s.sid);
      hub!.close(s.sid);
      r.sid = null;
      if (r.ending || _records[r.key] != r) {
        // Ended while starting (M-6): the record goes, it never comes back as disconnected.
        if (_records[r.key] == r) _endRecord(r);
        notifyListeners();
        return;
      }
      if (r.stopped) {
        _stopTry(r);
      } else {
        _disconnect(r, '$e', hint: true, failedOpen: true);
      }
      notifyListeners();
      return;
    }
    if (r.sid != s.sid || r.phase != Phase.live || r.ending) return;
    if (r.stopped) {
      if (r.frozen) {
        // 「停止」 came while it was starting over a frozen stage: the new link goes quietly, the bar stays.
        _quiet.add(s.sid);
        hub!.close(s.sid);
        _stopTry(r);
      } else {
        // 「停止」 came while it was starting: close the link as the user's own disconnect.
        r.stopped = false;
        r.userDisconnect = true;
        hub!.close(s.sid, reason: 'user');
      }
      notifyListeners();
      return;
    }
    r.retry = null;
    _syncWatch(r.id);
    // Saved 「用远端输入法」 (inline-ime §4.7): setProfile ran before start(), so sync autoEnglish now that the port owns sid.
    if (!term && !rs.autoEnglish) port!.autoEnglish(s.sid, false);
    // start carries no pin: with automatic saving off, the first set_stream says so.
    _sentFps[s.sid] = (c.mode, c.fps, c.density, false, false);
    if (_pinned || _wantsFocus(rs, r)) _applyFps();
    if (!reconnect && !quiet) hint = uiMNow.msOpenedAppOn(r.appName, deviceName(r.id));
    if (isDesktopScreen(r.app)) {
      final main = _records['${r.id}/desktop:'];
      if (remote[main?.sid]?.screenLocked == true) port!.setBanner(s.sid, childLockText);
    }
    notifyListeners();
    if (r.app == 'desktop:') unawaited(_refreshDesktop(r));
    _recheckScreen(r);
  }

  /// The screen changed while [r] was opening: it opens again, once (its `screenKey` is the new screen's then).
  void _recheckScreen(SessionRecord r) {
    final s = screenOf(r.id);
    if (!embeds || s == null || s.label == null || !_following(r) || r.own || r.phase != Phase.live) return;
    final key = _followKey(r.id);
    if (r.screenKey != null && key != null && r.screenKey != key) unawaited(_reopen(r, own: false));
  }

  /// What an input record says of [r]'s session [rs] now (no window without one).
  SessionMeta _metaOf(SessionRecord r, RemoteSession? rs) {
    final w = rs?.currentWindow;
    return SessionMeta(
      key: r.key,
      hostId: r.id,
      hostName: deviceName(r.id),
      appId: r.app,
      appName: r.appName,
      run: r.run,
      windowId: w,
      windowTitle: w == null
          ? null
          : switch (rs!.windows.where((x) => x.id == w).firstOrNull?.title) {
              final t? => shownWindowTitle(r.id, r.app, t),
              null => null,
            },
      projects: [for (final p in projectsOf(r.key)) p.name],
      project: _recordProject,
    );
  }

  /// The current project as an input record keeps it (scope spec §6.1); null in 全部 and 自由区.
  ({String id, String name})? get _recordProject {
    final p = currentProject == null ? null : _project(currentProject!);
    return p == null ? null : (id: p.id, name: p.name);
  }

  /// The input record's session of terminal [row] on [device], for a reply sent without a view.
  SessionMeta replyMeta(String device, TermRow row) {
    final key = '$device/${row.id}';
    return SessionMeta(
      key: key,
      hostId: device,
      hostName: deviceName(device),
      appId: row.id,
      appName: row.shown,
      run: '',
      projects: [for (final p in projectsOf(key)) p.name],
      project: _recordProject,
    );
  }

  /// Opens the disconnected session [key] again, in the same place with the same choices.
  /// [auto]: the automatic retry's own try (it keeps the `retry` state); a manual one cancels it.
  Future<void> reconnect(String key, {bool auto = false}) async {
    final r = _records[key];
    if (r == null || r.phase != Phase.disconnected || !hubUsable || backgrounded) return;
    if (deviceFolded(r.id)) {
      if (auto) return; // nothing automatic connects to a folded device
      _openForUser(r.id); // the user's own 「重连」 opens the device, and so this session
    }
    // The app lock is up (SF-261213-25): nothing automatic opens a session behind it; opening the lock does.
    if (auto && _appLocked) {
      _reopenOnUnlock = true;
      return;
    }
    if (!auto) _stopRetry(r);
    r.stopped = false;
    r.lastSid = r.sid;
    r.sid = null;
    r.phase = Phase.connecting;
    r.userDisconnect = false;
    r.reason = null;
    notifyListeners();
    await _connect(r, reconnect: true);
  }

  void reconnectCurrent() {
    final r = currentRecord;
    if (r != null) reconnect(r.key);
  }

  // ---- the iPad app in the background (iPad spec §9) ----
  /// The app is in the background: every session was frozen on its last frame and closed, nothing
  /// reconnects until [enterForeground].
  bool backgrounded = false;

  /// Bumped by each [enterBackground]: an open asked before it is not wanted when it answers.
  int _backgroundEpoch = 0;

  /// How long [enterBackground] waits for the hub to drop the closed sessions.
  static const backgroundCloseWait = Duration(seconds: 4);

  /// A live session is on the stage (not 全景, not in the background): the screen stays awake and the
  /// edge gestures are held (spec §9.5).
  bool get stageLive => !backgrounded && !overview && !logs && currentRecord?.phase == Phase.live;

  /// The app went to the background (spec §9.1). Held modifiers are let go, presence pauses, and each
  /// live or connecting session freezes on its last frame and is closed with reason `background`; then
  /// it waits until the hub dropped them, at most [backgroundCloseWait]. [begin] and [end] bracket it
  /// (the system's background time); their failures are not this one's.
  Future<void> enterBackground({Future<void> Function()? begin, Future<void> Function()? end}) async {
    if (backgrounded) return;
    backgrounded = true;
    _syncTermFiles(); // not only once the background time is granted
    stateSync?.pause();
    final epoch = ++_backgroundEpoch;
    try {
      await begin?.call();
    } catch (_) {}
    try {
      // Shown again while the background time was being asked for: nothing closes (`end` still runs).
      if (!backgrounded || epoch != _backgroundEpoch) return;
      // The ups go out over the sessions while they are still open.
      appLatch.releaseAll();
      final h = hub;
      // Android's 后台提醒 (push spec §5): the hub keeps watching the devices, so it is not paused (and hushed).
      if (!keepWatching()) h?.pausePresence(true);
      for (final t in _retryTimers.values) {
        t.cancel();
      }
      _retryTimers.clear();
      for (final r in _reroutes.keys.toList()) {
        _rerouteFailed(r); // the old session of a move is the one that freezes below
      }
      final closing = <Object>{};
      for (final r in _records.values.toList()) {
        if (_records[r.key] != r || r.ending || r.phase == Phase.disconnected) continue;
        final sids = {?r.sid, ?r.lastSid};
        _disconnect(r, 'background', retry: false);
        _stopRetry(r);
        for (final sid in sids) {
          if (!_hubHas(sid)) continue;
          _quiet.add(sid);
          closing.add(sid);
          h!.close(sid, reason: 'background');
        }
      }
      notifyListeners();
      if (h != null && closing.isNotEmpty) await _hubDropped(h, closing);
    } finally {
      try {
        await end?.call();
      } catch (_) {}
    }
  }

  /// Completes once the hub lists none of [sids] (or it is gone), at most [backgroundCloseWait].
  Future<void> _hubDropped(HubClient h, Set<Object> sids) async {
    bool gone() => !h.alive || !h.sessions.any((s) => sids.contains(s.sid));
    if (gone()) return;
    final done = Completer<void>();
    void check() {
      if (gone() && !done.isCompleted) done.complete();
    }
    h.addListener(check);
    try {
      await done.future.timeout(backgroundCloseWait, onTimeout: () {});
    } finally {
      h.removeListener(check);
    }
  }

  /// The app is back (spec §9.2): the hub checks its network, presence resumes, and the sessions the
  /// background closed reconnect, the selected one first, each next one [stagger] later. Those that
  /// were waiting for an automatic try before go on waiting.
  Future<void> enterForeground({Duration stagger = const Duration(milliseconds: 300)}) async {
    if (!backgrounded) return;
    backgrounded = false;
    final h = hub;
    // iOS took the hub's socket while the app was away: a new one, and every device asked again.
    h?.netChanged();
    h?.pausePresence(false);
    // After the hub has its network again: on iOS the service is reached through the hub's port map.
    stateSync?.refresh();
    _markCurrentSeen(again: true);
    bool closedByBackground(SessionRecord r) => r.phase == Phase.disconnected && r.reason == 'background';
    final cur = currentRecord;
    final list = [
      if (cur != null && closedByBackground(cur)) cur,
      for (final r in _records.values)
        if (r != cur && closedByBackground(r)) r,
    ];
    for (final (i, r) in list.indexed) {
      if (i == 0) {
        unawaited(reconnect(r.key, auto: true));
        continue;
      }
      _retryTimers.remove(r.key)?.cancel();
      _retryTimers[r.key] = Timer(stagger * i, () {
        _retryTimers.remove(r.key);
        if (_disposed || backgrounded || _records[r.key] != r || !closedByBackground(r)) return;
        reconnect(r.key, auto: true);
      });
    }
    // Automatic tries the background held back start over.
    for (final r in _records.values.toList()) {
      if (r.phase != Phase.disconnected || r.retry == null || list.contains(r)) continue;
      if (!_retryTimers.containsKey(r.key)) _planRetry(r);
    }
    notifyListeners();
    devicesBack();
  }

  /// The network changed under the app (iOS `pathChanged`: Wi-Fi to another Wi-Fi, to cellular, back
  /// after a loss): the hub starts over on a new socket.
  void netChanged() => hub?.netChanged();

  // ---- back in front: devices connected again, quietly (SF-261213-25) ----

  /// Two rounds of [devicesBack] are at least this far apart: switching away and back within it starts no second one.
  static const quietRoundGap = Duration(seconds: 10);

  /// How long a device of [devicesBack] shows 「连接中」 at most before it shows offline and why.
  static const quietDeviceWait = Duration(seconds: 15);

  /// How long [_quietReconnect] waits after a failed try before the next, within [quietDeviceWait].
  static const quietTryEvery = Duration(seconds: 3);

  DateTime? _quietRoundAt;
  final Set<String> _quietBusy = {};

  /// Within [quietDeviceWait] after a round: a device presence finds gone is connected quietly before it is offline.
  bool _settling = false;
  Timer? _settleTimer;

  /// A session the network took down wanted to open while the app lock was up ([reconnect]): it opens when the lock
  /// opens ([setAppLocked]).
  bool _reopenOnUnlock = false;

  /// The app is back in front, its window restored, the screen or the system awake, the app lock opened: every
  /// device not connected now is connected again without a word ([_quietReconnect]), and on those online the sessions
  /// the network took down open again ([_reopenDropped]). A device the user folded is left alone; one connected or
  /// being connected is not touched, nor is any open session. One round per [quietRoundGap]. 本机 is not a device of
  /// the hub and goes on as before.
  void devicesBack() {
    if (_disposed || !hubUsable || backgrounded) return;
    final now = _now();
    final last = _quietRoundAt;
    if (last != null && now.difference(last) < quietRoundGap && !now.isBefore(last)) return;
    _quietRoundAt = now;
    _settling = true;
    _settleTimer?.cancel();
    _settleTimer = Timer(quietDeviceWait, () => _settling = false);
    for (final h in hub!.hosts) {
      final id = h.id;
      if (deviceFolded(id)) continue;
      switch (probes[id]?.lamp) {
        case Lamp.active:
          _reopenDropped(id);
        case Lamp.connecting:
          break; // being connected already: once at a time
        default:
          unawaited(_quietReconnect(id));
      }
    }
  }

  /// Connects to device [id] anew like 「重连」 ([reconnectDevice]), but says nothing: its lamp shows 「连接中」 meanwhile,
  /// a try that fails on the network is tried again every [quietTryEvery], and only after [quietDeviceWait] (or an
  /// answer no new try changes, a password say) is it offline and why. Online, the sessions the network took down
  /// open again. One at a time per device.
  Future<void> _quietReconnect(String id) async {
    if (_disposed || !hubUsable || deviceFolded(id) || probes[id]?.lamp == Lamp.connecting) return;
    if (!_quietBusy.add(id)) return;
    probes[id] = DeviceProbe(Lamp.connecting, lampWord(Lamp.connecting), apps: probes[id]?.apps);
    notifyListeners();
    var over = false;
    Object? why;
    final done = Completer<AppList?>();
    final deadline = Timer(quietDeviceWait, () {
      over = true;
      if (!done.isCompleted) done.complete(null);
    });
    unawaited(() async {
      var fresh = true;
      while (!over && !_disposed) {
        final h = hub;
        if (h == null || !hubUsable || deviceFolded(id)) break;
        try {
          final apps = await h.apps(id, fresh: fresh);
          if (!done.isCompleted) done.complete(apps);
          return;
        } catch (e) {
          why = e;
          if (!autoReconnects('$e')) break; // not the network: another try says the same
        }
        fresh = false;
        if (over) break;
        await Future<void>.delayed(quietTryEvery);
      }
      if (!done.isCompleted) done.complete(null);
    }());
    final apps = await done.future;
    deadline.cancel();
    _quietBusy.remove(id);
    if (_disposed || deviceFolded(id)) return; // folded meanwhile: forgotten with the rest
    if (apps == null) {
      _setOnline(id, false, error: '${why ?? 'connect timed out'}');
    } else {
      _takeApps(id, apps);
      if (installedApps.containsKey(id)) {
        _installedAt.remove(id);
        loadInstalled(id);
      }
      _reopenDropped(id);
    }
    _remap();
    _openCells();
    notifyListeners();
  }

  /// The sessions on device [id] the network took down open again, as 「重连」 opens them: not one the user closed, not
  /// one another device took over, not one already planned to open. With the app lock up they wait for it to open.
  void _reopenDropped(String id) {
    final down = [
      for (final r in _records.values)
        if (r.id == id &&
            r.phase == Phase.disconnected &&
            !r.ending &&
            !r.userDisconnect &&
            autoReconnects(r.reason) &&
            !_retryTimers.containsKey(r.key))
          r,
    ];
    if (down.isEmpty) return;
    if (_appLocked) {
      _reopenOnUnlock = true;
      return;
    }
    _retryNow(down);
  }

  /// The system is short of memory (iOS, Android): frozen sessions off the stage let go of their pictures.
  /// The one on the stage keeps its last frame (spec §9.1).
  void memoryWarning() {
    final cur = currentRecord;
    var n = 0;
    for (final r in _records.values) {
      if (!r.frozen || r == cur || r.phase != Phase.disconnected) continue;
      final sid = r.sid;
      if (sid != null) {
        portOf(sid)?.dropTextures(sid);
        n++;
      }
    }
    _log('memory warning: $n off-stage session${n == 1 ? '' : 's'} let go of ${n == 1 ? 'its picture' : 'their pictures'}');
  }

  // ---- moving to a new route (UX spec §3) ----
  /// Moves in flight, by record.
  final Map<SessionRecord, _Reroute> _reroutes = {};

  /// The latest path the hub gave per host whose sessions are still to be moved.
  final Map<String, String> _moveTo = {};

  /// Hosts with a round of moves running: one at a time per host.
  final Set<String> _moving = {};

  /// [r] is still the user's live session: not ended, disconnected or gone.
  /// A terminal never moves: its reopen would wait for a picture it never shows ([_swapIfReady]).
  bool _movable(SessionRecord r) =>
      !isTermApp(r.app) &&
      _records[r.key] == r && r.phase == Phase.live && !r.ending && !r.userDisconnect && r.sid != null;

  /// Reopens the live embedded session [key] over the hub's current link (`reconnect: true`). Its
  /// old session stays on the stage, and gets the input, until the new one shows a window with a
  /// picture; then the old one is closed. True once swapped; false when it failed (the open or the
  /// start, or no picture within [rerouteTimeout]) — the old session then carries on, nothing said —
  /// or when the session was ended, disconnected or removed meanwhile (it is not brought back).
  Future<bool> reroute(String key) async {
    final r = _records[key];
    if (!embeds || !hubUsable || r == null || !_movable(r) || r.lastSid != null || _reroutes.containsKey(r)) {
      return false;
    }
    final x = _reroutes[r] = _Reroute();
    x.timer = Timer(rerouteTimeout, () {
      if (_reroutes[r] != x) return;
      _rerouteFailed(r);
      notifyListeners();
    });
    unawaited(_connect(r, reconnect: true, reroute: true));
    return x.done.future;
  }

  /// The move of [r] is over: [ok] it took the stage (its path becomes the record's).
  void _rerouteEnd(SessionRecord r, bool ok) {
    final x = _reroutes.remove(r);
    if (x == null) return;
    x.timer?.cancel();
    final p = x.path;
    if (ok && p != null) r.path = p;
    x.done.complete(ok);
  }

  /// The move of [r] did not make it: its new session (if any) goes quietly, the old one stays.
  void _rerouteFailed(SessionRecord r) {
    final x = _reroutes[r];
    if (x == null) return;
    final fresh = x.fresh, old = r.lastSid;
    if (fresh != null && r.sid == fresh && old != null) {
      final start = _starts.remove(fresh);
      if (start != null) resources.linkDown(start);
      _keepIn(old, _endTidy(fresh));
      remote.remove(fresh)?.dispose();
      _forgetAppRules(fresh);
      _sentFps.remove(fresh);
      _waiting.remove(fresh)?.timer.cancel();
      _quiet.add(fresh);
      if (_hubHas(fresh)) hub!.close(fresh);
      portOf(fresh)?.close(fresh);
      r.sid = old;
      r.lastSid = null;
    }
    _rerouteEnd(r, false);
    // The old session may have ended meanwhile (its `closed` was not the record's then): down now.
    final sid = r.sid;
    if (sid != null && r.phase == Phase.live && !r.ending && !_hubHas(sid) && !_waiting.containsKey(sid)) {
      _disconnect(r, hub?.closeReasons.remove(sid) ?? 'connection closed');
    }
  }

  /// The hub cached a new link to [id] on [path]: its live sessions follow, one round at a time.
  void _pathChanged(String id, String path) {
    _moveTo[id] = path;
    if (_moving.add(id)) unawaited(_moveHost(id));
  }

  /// Rounds of moves for [id], each toward the latest path, in record order, each session at most
  /// once a round. A session that fails stops the round; toward the LAN the hub is told, so it
  /// waits before trying the LAN again (and says `path lan` again after). A newer path stops the
  /// round too: the next one goes by it. A reopen that lands elsewhere (the link moved again) is
  /// done: only a new `path` event starts another round.
  Future<void> _moveHost(String id) async {
    try {
      for (var path = _moveTo.remove(id); path != null && !_disposed; path = _moveTo.remove(id)) {
        for (final r in [for (final r in _records.values) if (r.id == id) r]) {
          if (_disposed || !hubUsable) return;
          if (_moveTo.containsKey(id)) break; // a newer path came: the rest go by it, next round
          if (!_movable(r) || r.lastSid != null || _reroutes.containsKey(r) || r.path == path) continue;
          // No window with a picture (minimised, or none yet): its reopen could never show one, so it
          // would time out and stop the round. It is skipped, not failed: its next reconnect takes the
          // hub's link as it is then.
          if (!(remote[r.sid]?.windows.any((w) => w.hasPicture) ?? false)) continue;
          if (await reroute(r.key)) continue;
          if (_disposed) return;
          if (!_movable(r)) continue; // ended, disconnected or removed meanwhile: skipped, not failed
          if (path == 'lan') hub!.routeFailed(id);
          break;
        }
      }
    } finally {
      _moving.remove(id);
    }
  }

  /// 「断开连接」: closes the link, keeps the session in the list.
  void disconnectCurrent() {
    final r = currentRecord;
    if (r == null || !_reachable(r)) return;
    r.userDisconnect = true;
    _stopRetry(r);
    // Mid-move: the new session goes first, so it is the old one that is closed and kept.
    if (_reroutes.containsKey(r)) {
      _rerouteFailed(r);
      if (!_reachable(r)) {
        notifyListeners();
        return;
      }
    }
    hub!.close(r.sid!, reason: 'user');
    notifyListeners();
  }

  /// The user opens [app] on [id]: a folded device opens first (「重连」).
  Future<void> openOrSwitch(String id, String app, String appName, {bool tagCurrentProject = true}) {
    _openForUser(id);
    if (app == termsEntry) return _openTerms(id, tagCurrentProject: tagCurrentProject);
    final name = appNameOf(id, app, appName);
    _noteOpen(id, app, name);
    return _open(id, app, name, tagCurrentProject: tagCurrentProject);
  }

  // ---- apps opened from rApp (plan 2026-12-04-rapp-pick-apps) ----

  /// How often each app was opened from here, per device; kept beside gui.json, not synced.
  late final AppOpens appOpens = AppOpens(dir: () => data.prefsDir());

  /// [id]'s apps opened from here, the most opened first.
  List<OpenedApp> openedApps(String id) => appOpens.of(id);

  /// [id] starts an app that is not running when asked by its id (macOS, Windows; a Linux id is a process).
  bool launchesById(String id) => const {DeviceOs.macos, DeviceOs.windows}.contains(deviceOs(id));

  /// [id]'s apps for 打开应用 and the device page: 终端, 屏幕, then ★ 常用 → 经常打开 → 正在运行 → 最近打开过 → 其他应用.
  List<DeviceAppGroup> appGroupsOf(String id) => deviceAppGroups(
        probes[id]?.apps,
        hub?.termLists[id],
        favorites: [for (final f in workspace.favorites) if (f.device == id) HubApp(f.bundle, f.name)],
        opened: appOpens.of(id),
        installed: installedApps[id] ?? const [],
        launch: launchesById(id),
      );

  // ---- apps installed on a Mac (plan 2026-12-04-rapp-installed-apps) ----

  /// Each device's installed apps as last read; read when 打开应用 or the device page opens, never on a timer.
  final installedApps = <String, List<InstalledApp>>{};

  /// When each device's installed apps were last asked for, and the devices being asked now.
  final _installedAt = <String, DateTime>{};
  final _installedLoading = <String>{};

  /// How long a read of the installed apps is good for (the host keeps its own copy as long).
  static const installedKept = Duration(minutes: 1);

  /// [id] lists the apps installed on it: a desktop device whose service says so.
  bool listsInstalled(String id) =>
      (deviceOs(id) == DeviceOs.macos ||
          deviceOs(id) == DeviceOs.windows ||
          deviceOs(id) == DeviceOs.linux ||
          deviceOs(id) == DeviceOs.omarchy) &&
      probes[id]?.apps?.capabilities?['installed'] == true;

  /// Reads [id]'s installed apps in the background, when it lists them: [again] reads once more when the last read
  /// is over [installedKept] old (打开应用 opening); without it, only a device never read yet (the device page).
  /// A failed read keeps what was there.
  void loadInstalled(String id, {bool again = true}) {
    if (!hubUsable || deviceFolded(id) || !listsInstalled(id) || _installedLoading.contains(id)) return;
    final at = _installedAt[id];
    if (at != null && (!again || _now().difference(at) < installedKept)) return;
    _installedAt[id] = _now();
    _installedLoading.add(id);
    hub!.installed(id).then((apps) {
      installedApps[id] = apps;
      notifyListeners();
    }, onError: (_) {}).whenComplete(() => _installedLoading.remove(id));
  }

  /// [id]'s running apps read again, and its installed apps once the answer says it lists them.
  void readApps(String id) {
    loadInstalled(id);
    probe(id).then((_) => loadInstalled(id));
  }

  /// [name], unless it is only [app]'s id: then the name the device lists it under, or the one kept from an
  /// earlier open or a favourite. Never shows a bare id when a name is known.
  String appNameOf(String id, String app, String name) {
    if (name.isNotEmpty && name != app) return name;
    for (final a in probes[id]?.apps?.apps ?? const <HubApp>[]) {
      if (a.app == app && a.name.isNotEmpty && a.name != app) return a.name;
    }
    final kept = appOpens.find(id, app)?.name;
    if (kept != null && kept.isNotEmpty && kept != app) return kept;
    for (final a in installedApps[id] ?? const <InstalledApp>[]) {
      if (a.app == app && a.name.isNotEmpty && a.name != app) return a.name;
    }
    for (final f in workspace.favorites) {
      if (f.device == id && f.bundle == app && f.name.isNotEmpty && f.name != app) return f.name;
    }
    return name;
  }

  /// A new open of [app] (not a switch to one already there) counts; terminals and screens have their own cards.
  void _noteOpen(String id, String app, String name) {
    if (isTermApp(app) || app.startsWith('desktop:') || app.isEmpty) return;
    final key = '$id/$app';
    if (_pending.containsKey(key) || _records.containsKey(key) || _entries.any((e) => e.key == key)) return;
    try {
      appOpens.note(id, app, name, _now());
    } catch (e) {
      hint = uiMNow.msPrefsNotSaved(_fsReason(e));
    }
  }

  /// What the 终端 entry on [id] opens now: it follows the device's 打开方式 (spec §2.2).
  TermsTarget _termsTargetOf(String id) => _targetWith(termsTarget, id);

  /// Like [_termsTargetOf], but a text device that can launch terminals always makes a new one.
  TermsTarget _termsNewTargetOf(String id) => _targetWith(termsNewTarget, id);

  bool _hasGraphicalApps(String id) =>
      probes[id]?.apps?.capabilities?['graphical'] != false &&
      probes[id]?.apps?.capabilities?['applications'] != false;

  TermsTarget _targetWith(
      TermsTarget Function({required String mode, required TermList list, required List<HubApp> apps, bool graphical}) f,
      String id) =>
      f(
          mode: prefs.termOpenFor(id),
          list: hub?.termLists[id] ?? TermList(id),
          apps: probes[id]?.apps?.apps ?? const [],
          graphical: _hasGraphicalApps(id));

  /// The saved text terminals of [id] (from its local host row); empty on an old device.
  List<TermSaved> savedTerms(String id) =>
      hub?.termLists[id]?.hosts.where((h) => h.host == null).firstOrNull?.saved ?? const [];

  /// What a 常用 tile says: the 终端 entry says 「恢复」 when the device has no live text terminal but some saved one from
  /// before it started; else 「新建」 when it creates a new terminal (the running ones have their own cards on the
  /// overview); every other tile says 「打开」.
  String favoriteVerb(AppRef f) => switch (favoriteAction(f)) {
        FavoriteAction.open => uiMNow.msOpen,
        FavoriteAction.create => uiMNow.msNew,
        FavoriteAction.restore => uiMNow.msRestore,
      };

  /// What a tap on a 常用 tile does, as [favoriteVerb] says it: judge by this, not by the words (i18n spec §1.4 D4).
  FavoriteAction favoriteAction(AppRef f) {
    if (f.bundle != termsEntry) return FavoriteAction.open;
    final live = (hub?.termLists[f.device]?.terms ?? const <TermRow>[]).any((r) => !r.dead && parseTermId(r.id)?.backend == 'pty');
    if (!live && savedTerms(f.device).any((x) => x.boot)) return FavoriteAction.restore;
    return _termsNewTargetOf(f.device) is NewText ? FavoriteAction.create : FavoriteAction.open;
  }

  /// The terminal app a new or restored text terminal of [id] opens in; throws when the device has none.
  String _launcherOf(String id) {
    final own = hub?.termLists[id]?.own;
    if (own == null || own.launchers.isEmpty) throw StateError(uiMNow.msNoTermWindow);
    return prefs.termAppFor(id, own.launchers, ordered: own.ordered);
  }

  /// 恢复所选: reopens the saved terminals [keys] of [id] (always explicit keys), the first one current. One hint with
  /// the count; a failure is the hint and the list refreshes, so what was not restored stays listed.
  Future<void> restoreSaved(String device, List<String> keys) async {
    if (!hubUsable || keys.isEmpty) return;
    final project = currentProject;
    // The terminals that came up are opened, the first one selected; also when the restore stopped part way.
    void stage(List<String> ids) {
      for (final (i, id) in ids.indexed) {
        final row = hub?.termLists[device]?.terms.where((r) => r.id == id).firstOrNull;
        final shown = row == null ? uiMNow.msEnded : termDisplayName(row.shown, row.host);
        if (project != null) addMember(project, AppRef(device, id, row == null ? '' : shown));
        unawaited(_open(device, id, shown, select: i == 0, quiet: true, tagCurrentProject: false));
      }
    }

    try {
      final r = await _waitTerm(device, uiMNow.msRestoringTerm, () => hub!.restoreTerms(device, keys, app: _launcherOf(device)));
      if (_disposed) return;
      stage(r.ids);
      final n = r.ids.length, m = r.latest.length;
      hint = m == 0
          ? uiMNow.msRestored(n)
          : hintJoin(uiMNow.msRestored(n), n == 1 ? uiMNow.msLatestWhy : uiMNow.msSomeLatestWhy(m));
    } catch (e) {
      if (_disposed) return;
      hint = newTermWords(e);
      // A restore that stopped part way still says which of the terminals that did open got the latest conversation.
      if (e is RestoreStopped && e.latest.isNotEmpty) {
        hint = hintJoin(hint, e.ids.length == 1 ? uiMNow.msLatestWhy : uiMNow.msSomeLatestWhy(e.latest.length));
      }
      try {
        await hub?.terms(device);
      } catch (_) {}
      if (e is RestoreStopped && !_disposed) stage(e.ids);
      // After the ones that came up: the desktop with the prompt is what comes forward.
      if (!_disposed) _showConsentPrompt(device, e);
    }
    if (!_disposed) notifyListeners();
  }

  /// The title 盘点 gives text terminal [term] of [device]: what it is for, else its label, else its name.
  String _inventoryTitle(String device, String term) {
    final row = hub?.termLists[device]?.terms.where((r) => r.id == term).firstOrNull;
    final name = row == null ? parseTermId(term)?.name ?? term : termDisplayName(row.shown, row.host);
    return firstTitle([row?.first, labelFor(device, term)?.title], name);
  }

  /// 收起 text terminal [app] of [device] (a person does: not asked who opened it). [ParkOutcome.busy]: its program
  /// works or asks (the device said so), nothing said yet (the caller asks, then parks with [force]); a busy without
  /// that, or after [force], is [ParkOutcome.failed] with [parkNoAnswerWords]. Parked, a card of it open here goes
  /// as 结束终端 takes it, with 「已收起 <名字>」; a refusal is the hint. While one is on its way ([inventoryActing])
  /// another is [ParkOutcome.failed] at once, nothing sent.
  Future<ParkOutcome> parkTerm(String device, String app, {bool force = false}) async {
    final h = hub;
    if (h == null || !hubUsable) {
      hint = hubGoneWords;
      notifyListeners();
      return ParkOutcome.failed;
    }
    final acting = '$device/${_ptyTerm(app)}';
    if (!_inventoryActing.add(acting)) return ParkOutcome.failed;
    notifyListeners();
    // Before the park: the list without it comes with the answer.
    final name = _inventoryTitle(device, app);
    try {
      await h.parkTerm(device, app, force: force);
    } catch (e) {
      if (_disposed) return ParkOutcome.failed;
      final words = e is HubException ? e.message : '$e';
      // Asked first only when its program works or asks; a busy without that (its terminal did not answer), or one
      // that is still busy forced, is said.
      final asking = e is HubException && const {'working', 'blocked'}.contains(e.state);
      if (words == 'busy' && asking && !force) return ParkOutcome.busy;
      hint = switch (words) {
        'busy' => parkNoAnswerWords,
        _ when ['unknown op', 'unsupported'].any(words.contains) => uiMNow.msTooOldPark,
        _ => words,
      };
      return ParkOutcome.failed;
    } finally {
      _inventoryActing.remove(acting);
      if (!_disposed) notifyListeners();
    }
    if (_disposed) return ParkOutcome.done;
    final r = _records['$device/$app'];
    if (r != null) _termEnded(r);
    hint = uiMNow.msParked(name);
    notifyListeners();
    return ParkOutcome.done;
  }

  /// 接回 the ended text terminal [key] (its key, or `term:pty:<key>`) of [device] in its first terminal app, then opens
  /// and selects it here; the hint says when it took up the directory's latest conversation instead of its own.
  Future<void> resumeTerm(String device, String key) async {
    final h = hub;
    if (h == null || !hubUsable) {
      hint = hubGoneWords;
      notifyListeners();
      return;
    }
    final term = _ptyTerm(key);
    final acting = '$device/$term';
    if (!_inventoryActing.add(acting)) return;
    notifyListeners();
    final project = currentProject;
    try {
      final r = await _waitTerm(device, uiMNow.msResumingTerm, () => h.resumeTerm(device, term, app: _launcherOf(device)),
          words: _resumeWords);
      if (_disposed) return;
      final row = h.termLists[device]?.terms.where((x) => x.id == r.term).firstOrNull;
      final shown = row == null ? parseTermId(r.term)?.name ?? r.term : termDisplayName(row.shown, row.host);
      if (project != null) addMember(project, AppRef(device, r.term, shown));
      unawaited(_open(device, r.term, shown, quiet: true, tagCurrentProject: false));
      final name = _inventoryTitle(device, r.term);
      hint = r.convo == 'latest' ? hintJoin(uiMNow.msResumed(name), uiMNow.msLatestWhy) : uiMNow.msResumed(name);
    } catch (e) {
      if (_disposed) return;
      hint = _resumeWords(e);
      _showConsentPrompt(device, e);
    } finally {
      _inventoryActing.remove(acting);
    }
    if (!_disposed) notifyListeners();
  }

  /// 收起 or 接回 of text terminal [term] (`term:pty:<key>`, or its key) on [device] is on its way: its buttons wait.
  bool inventoryActing(String device, String term) => _inventoryActing.contains('$device/${_ptyTerm(term)}');
  final _inventoryActing = <String>{};

  /// Text terminal [key] as `term:pty:<key>`, whether it is the key or that already.
  static String _ptyTerm(String key) => key.startsWith('term:pty:') ? key : 'term:pty:$key';

  /// What 盘点 says when there is no hub to ask.
  static String get hubGoneWords => uiMNow.msHubNotRunning;

  /// What the hint says when 接回 failed with [e].
  static String _resumeWords(Object e) => switch (e) {
        HubException(:final message) when message == 'live' => uiMNow.msTermStillOpen,
        HubException(:final message) when ['unknown op', 'unsupported'].any(message.contains) =>
          uiMNow.msTooOldResume,
        _ => newTermWords(e),
      };

  /// A page of [device]'s ended text terminals from row [from]: the [parked] ones, or all the others.
  Future<TermEndedPage> endedTerms(String device, {required bool parked, int from = 0}) async {
    final h = hub;
    if (h == null || !hubUsable) throw StateError(hubGoneWords);
    return h.endedTerms(device, parked: parked, from: from);
  }

  /// A page of text terminal [term]'s (`term:pty:<key>`, or its key) record on [device], from byte [from] of its
  /// timeline.
  Future<TermRecord> termRecord(String device, String term, {int from = 0}) async {
    final h = hub;
    if (h == null || !hubUsable) throw StateError(hubGoneWords);
    return h.termRecord(device, _ptyTerm(term), from: from);
  }

  /// 全部清掉: forgets the saved terminals [keys] of [device].
  Future<void> forgetSaved(String device, List<String> keys) async {
    if (!hubUsable || keys.isEmpty) return;
    try {
      await hub!.forgetTerms(device, keys);
    } catch (e) {
      if (_disposed) return;
      hint = newTermWords(e);
      notifyListeners();
    }
  }

  /// 新建 from the restore list: the same new terminal the 常用 · 终端 tile makes.
  Future<void> newTermFromRestore(String device) => _openTerms(device, target: _termsNewTargetOf(device));

  /// Taps a 常用 tile, or a device's pinned 终端 card, or 打开应用 ▾ → 终端: the 终端 entry makes a new terminal each tap
  /// when it can (it waits for the device's list first, right after launch); anything else opens or switches. A
  /// running terminal is opened from its own card.
  Future<void> openFavorite(AppRef f) async {
    if (f.bundle != termsEntry) return openOrSwitch(f.device, f.bundle, f.name);
    final id = f.device;
    if (_termListMissing(id)) await _awaitTermList(id);
    return _openTerms(id, target: _termsNewTargetOf(id));
  }

  /// Right after launch a device's terminal list may not have arrived; text mode (and any host without
  /// graphical app sharing) asks for it before choosing what to open, so a tap does not miss running sessions.
  bool _termListMissing(String id) =>
      hub != null && !hub!.termLists.containsKey(id) && (prefs.termOpenFor(id) == 'text' || !_hasGraphicalApps(id));

  Future<void> _awaitTermList(String id) async {
    try {
      await hub!.terms(id).timeout(const Duration(seconds: 5));
    } catch (_) {}
  }

  /// The key of the session [m] opens; null for a 终端 entry that opens a new text terminal.
  String? _openedKey(Member m) {
    if (m.app.bundle != termsEntry) return m.key;
    final id = m.app.device;
    return switch (_termsTargetOf(id)) {
      OpenTerm(:final app) => '$id/$app',
      OpenPixels(:final bundle) => '$id/$bundle',
      NewText() || NoTerminal() => null,
    };
  }

  /// The 终端 entry; [select] and [quiet] as for [_open].
  Future<void> _openTerms(String id,
      {bool select = true, bool quiet = false, TermsTarget? target, bool tagCurrentProject = true}) async {
    if (!hubUsable) return;
    _openForUser(id);
    if (target == null && _termListMissing(id)) await _awaitTermList(id);
    switch (target ?? _termsTargetOf(id)) {
      case OpenTerm(:final app, :final name):
        return _open(id, app, name, select: select, quiet: quiet, tagCurrentProject: tagCurrentProject);
      case OpenPixels(:final bundle, :final name):
        return _open(id, bundle, name, select: select, quiet: quiet, tagCurrentProject: tagCurrentProject);
      case NoTerminal():
        hint = uiMNow.msNoTermWindowInstall;
        notifyListeners();
      case NewText(:final shell):
        // One at a time per device: a second tap while the host is still opening the first would open two.
        if (!_newingText.add(id)) {
          hint = uiMNow.msNewingTermWait;
          notifyListeners();
          return;
        }
        final ask = NewTermAsk(_now());
        try {
          await _waitTerm(id, uiMNow.msNewingTerm,
              () => openText(id, shell: shell, from: newTermSource(id), tagCurrentProject: tagCurrentProject, ask: ask),
              ask: ask,
              retry: () => _openTerms(id, select: select, quiet: quiet, target: target, tagCurrentProject: tagCurrentProject));
        } on WaitCancelled {
          return;
        } catch (e) {
          if (_disposed) return;
          hint = termFail(e, waited: ask.waited(_now())).text;
          _showConsentPrompt(id, e);
          notifyListeners();
        } finally {
          _newingText.remove(id);
        }
    }
  }

  /// The host refused a new terminal because macOS is asking there whether rApp may control Terminal.
  @visibleForTesting
  static bool isConsentAsk(String message) => message.contains('whether rApp may control ');

  /// A host's word that macOS would ask, but the account is not on that Mac's screen (the login window or another
  /// account is), so the prompt is nowhere to be seen: someone has to log in to it there first.
  static bool isOffScreen(String message) => message.startsWith('this account is not on the screen of that Mac');

  /// The app a host's consent message names (the word after "may control " or "allow rApp to control "), as the
  /// user sees it: 终端 for Terminal. Null when it names none.
  @visibleForTesting
  static String? consentApp(String message) {
    final app = consentAppId(message);
    return app == 'Terminal' ? uiMNow.msTerminalApp : app;
  }

  /// The app a consent message names, as the device sends it (`Terminal`, `Ghostty`): judge by this, not by
  /// [consentApp]'s words (i18n spec §1.4 D6).
  static String? consentAppId(String message) =>
      RegExp(r'(?:whether rApp may control |allow rApp to control |rApp may not control )([^\s:]+)').firstMatch(message)?.group(1);

  /// The host refused a new terminal because a system dialog is up on its screen (a permission prompt, a security
  /// check): `a system dialog is up on that Mac (<owner>)[: <what it says>]`.
  @visibleForTesting
  static bool isDialogUp(String message) => message.startsWith(_dialogPrefix);

  static const _dialogPrefix = 'a system dialog is up on that Mac';

  /// The dialog of an [isDialogUp] message as the user is told it: 系统框「what it says」, or what kind of box it
  /// is when its words could not be read.
  static String _dialogWhat(String message) {
    final m = RegExp(r'^a system dialog is up on that Mac \(([^)]*)\)(?:: (.*))?$', dotAll: true).firstMatch(message);
    final text = m?.group(2)?.trim() ?? '';
    if (text.isNotEmpty) return uiMNow.msDialogNamed(text);
    return switch (m?.group(1)) {
      'universalAccessAuthWarn' => uiMNow.msDialogAccessibility,
      'CoreServicesUIAgent' => uiMNow.msDialogOpenCheck,
      'SecurityAgent' => uiMNow.msDialogPassword,
      _ => uiMNow.msDialogSystem,
    };
  }

  /// Whether the failed terminal open [e] is macOS asking on the host, or a system dialog up there (the wait card
  /// keeps that up longer). [e] is from this machine's service when the open or front ran here.
  static bool consentError(Object e) => switch (e) {
        HubException(:final message) => isConsentAsk(message) || isDialogUp(message) || isOffScreen(message),
        ServiceException(:final message) =>
          message == termFrontConsent || isConsentAsk(message) || isDialogUp(message) || isOffScreen(message),
        _ => false,
      };

  /// The slow things being waited for, which the wait card over the stage shows.
  final Waits waits = Waits();

  /// [f] on the wait card as [what] on [device] (with [detail] after the device's name), in the words a failed
  /// terminal open is said in.
  /// Every caller is something the user asked for on [device]: a folded one opens first.
  ///
  /// With [ask], a new terminal: 取消 gives it up ([WaitCancelled]), and its failure says how long it waited and offers
  /// [retry] and the other next steps [termFail] names.
  Future<T> _waitTerm<T>(String device, String what, Future<T> Function() f,
      {String? detail, String Function(Object e) words = newTermWords, NewTermAsk? ask, void Function()? retry}) {
    _openForUser(device);
    return waits.run(what, f,
        detail: detail == null ? deviceName(device) : '${deviceName(device)} · $detail',
        words: ask == null ? words : (e) => termFail(e, waited: ask.waited(_now())).text,
        asks: consentError,
        next: ask == null || retry == null
            ? null
            : (e) => _termNext(termFail(e, waited: ask.waited(_now())), device, retry),
        onCancel: ask?.cancel);
  }

  /// The buttons under a failed new terminal's words on [device] ([_thisMac]: this machine): the next steps [f]
  /// names that can be taken there. [retry] asks again.
  /// The device a new terminal of the 本机 column's is on, for [_termNext], [_otherTermApp] and [_endUnwanted].
  static const _thisMac = '';

  List<WaitAction> _termNext(TermFail f, String device, void Function() retry) {
    final local = device == _thisMac;
    final other = f.next.contains(TermNext.otherApp) ? _otherTermApp(device) : null;
    final diagId = local ? localLoadId : device;
    return [
      if (f.next.contains(TermNext.retry)) WaitAction(uiMNow.msRetry, (_) => retry()),
      if (other != null)
        WaitAction(uiMNow.msTryOtherTermApp, (_) {
          setTermApp(local ? localTermsPref : device, other);
          say(uiMNow.msSwitchedTermApp(other == 'Terminal' ? uiMNow.msTerminalApp : other));
          retry();
        }),
      if (f.next.contains(TermNext.diag) && diagId != null) WaitAction(uiMNow.msSeeDiag, (c) => openDiag(c, this, diagId)),
    ];
  }

  /// The terminal app after the one a new terminal on [device] ([_thisMac]: this machine) opens in now; null when it
  /// has only one.
  String? _otherTermApp(String device) {
    final own = device == _thisMac ? monitor?.localTerms?.own : hub?.termLists[device]?.own;
    if (own == null || own.launchers.length < 2) return null;
    final key = device == _thisMac ? localTermsPref : device;
    final now = prefs.termAppFor(key, own.launchers, ordered: own.ordered);
    final at = own.launchers.indexOf(now);
    return own.launchers[(at + 1) % own.launchers.length];
  }

  /// After a terminal open on [id] failed with [e]: when macOS is asking on that device, its desktop comes up so the
  /// prompt can be answered there — not for this machine (the prompt is on this screen) nor a device without one.
  void _showConsentPrompt(String id, Object e) {
    if (e is! HubException || !(isConsentAsk(e.message) || isDialogUp(e.message) || isOffScreen(e.message))) return;
    if (id == localLoadId || !_hasGraphicalApps(id)) return;
    // The prompt comes up on whichever of its screens is active: one of them already on the stage stays there.
    final r = currentRecord;
    if (r != null && r.id == id && isDesktopApp(r.app)) {
      hint = hintJoin(hint, uiMNow.msOtherScreenTip);
      select(r.key);
      return;
    }
    hint = hintJoin(hint, desktopScreens(id).length > 1 ? uiMNow.msSwitchedDesktopTip : uiMNow.msSwitchedDesktop);
    unawaited(_open(id, 'desktop:', _desktopName(id), quiet: true));
  }

  /// Devices a 新建 from the 终端 entry is still opening a text terminal on.
  final Set<String> _newingText = {};

  /// What the hint says when a new terminal came up in Terminal because macOS refuses rApp control of [app]; [local]:
  /// on this Mac.
  static String insteadWords(String app, {bool local = false}) =>
      local ? uiMNow.msInsteadLocal(app) : uiMNow.msInsteadRemote(app);

  /// The app that was too slow to answer though nothing is left to allow (`<app> did not answer in time: …`), as the
  /// user sees it; null for any other message.
  static String? _slowApp(String message) {
    final app = RegExp(r'^(\S+) did not answer in time: ').firstMatch(message)?.group(1);
    return app == 'Terminal' ? uiMNow.msTerminalApp : app;
  }

  /// What the hint says when opening a new text terminal failed with [e].
  static String newTermWords(Object e) => termFail(e).text;

  /// Why a new text terminal did not come, as the person is told it, and what they can do next (SF-261213-33). One
  /// judgment for this machine ([local], the 本机 column's 新建) and every other device: only what the device found is
  /// said. 「点允许」 only when it saw the prompt on its screen; else the step it stopped at, how long was [waited],
  /// and a next step; 「不知道卡在哪」 when nothing says.
  static TermFail termFail(Object e, {bool local = false, Duration? waited}) {
    final message = switch (e) {
      HubException(:final message) => message,
      ServiceException(:final message) => message,
      _ => null,
    };
    final secs = waited == null || waited.inSeconds < 1 ? '' : uiMNow.msWaitedSecs(waited.inSeconds);
    if (message == null) {
      return switch (e) {
        StateError(:final message) => TermFail(message, next: const {}),
        TimeoutException(:final duration) => TermFail(
            switch ((waited ?? duration)?.inSeconds ?? 0) {
              0 => uiMNow.msNewTermStuck,
              final n => uiMNow.msNewTermStuckSecs(n),
            },
            next: TermFail.diag),
        _ => TermFail('$e'),
      };
    }
    final mac = local ? uiMNow.msThisMac : uiMNow.msThatMac;
    final settings = uiMNow.msAutomationIn(mac);
    final app = '${consentApp(message) ?? _slowApp(message) ?? _notAskedApp(message)}';
    // The device saw these on its screen: only they say what to answer there.
    if (isDialogUp(message)) {
      final what = _dialogWhat(message), allow = _isConsentDialog(message);
      return TermFail(
          local
              ? (allow ? uiMNow.msDialogLocalAllow(what) : uiMNow.msDialogLocalHandle(what))
              : (allow ? uiMNow.msDialogRemoteAllow(what) : uiMNow.msDialogRemoteHandle(what)),
          asks: true);
    }
    if (isOffScreen(message)) {
      return TermFail(
          local
              ? uiMNow.msOffScreenLocal
              : uiMNow.msOffScreenRemote,
          asks: true);
    }
    if (isConsentAsk(message)) {
      return TermFail(
          local
              ? localConsentWords(message)
              : uiMNow.msConsentRemote(app, _twoPrompts(message)),
          asks: true);
    }
    if (_notAskedApp(message) != null) {
      return TermFail(uiMNow.msNotAsked(app, mac, settings),
          next: TermFail.otherApp);
    }
    if (_slowApp(message) != null) {
      return TermFail(uiMNow.msSlowApp(app, secs, mac), next: TermFail.otherApp);
    }
    // The tab script was cut off, no window came, and no prompt was on the screen; rApp lacks a permission there.
    if (message.contains('allow rApp to control ')) {
      final also = message.contains('System Events') ? uiMNow.msAlsoSystemEvents : '';
      return TermFail(uiMNow.msNoAnswerPerm(app, secs, mac, settings, also),
          next: TermFail.otherApp);
    }
    if (message.contains('rApp may not control ')) {
      return TermFail(uiMNow.msMayNotControl(mac, app, settings), next: TermFail.otherApp);
    }
    switch (message) {
      case 'the terminal window did not start in 10 s':
        return TermFail(uiMNow.msTermNoStart, next: TermFail.otherApp);
      case 'terminal launcher did not respond within 5 s':
        return TermFail(uiMNow.msLauncherNoAnswer, next: TermFail.otherApp);
      case 'could not open the terminal window' || 'the program that opens the window failed':
        return TermFail(uiMNow.msTermNoWindow, next: TermFail.otherApp);
      case 'no graphical desktop session is available':
        return TermFail(local ? uiMNow.msNoDesktopLocal : uiMNow.msNoDesktopRemote);
      // Also why 全部清掉 did nothing: a terminal there gave no answer, or one was just starting.
      case 'text terminal busy':
        return TermFail(uiMNow.msTermBusy);
      // 全部清掉 broke off.
      case 'the records could not be changed':
        return TermFail(uiMNow.msClearPartly);
    }
    switch (dropOf(message)) {
      // The relay locked this device out for now: how long, in its words (never the relay's English).
      case Drop.locked:
        return TermFail(disconnectWord(message));
      // The relay knew the ID and does not any more: the ID is gone, and looking for why would not find more.
      case Drop.idGone:
        return TermFail(disconnectWord(message));
      default:
        break;
    }
    if (_unreachable(message)) {
      return TermFail(local ? uiMNow.msServiceUnreachableLocal(secs) : uiMNow.msDeviceUnreachable(secs), next: TermFail.diag);
    }
    return TermFail(message);
  }

  /// A prompt that asks whether some app may control another, or may use accessibility: answered with 允许.
  static bool _isConsentDialog(String message) =>
      message.startsWith('$_dialogPrefix (universalAccessAuthWarn)') ||
      RegExp(r'控制|control|辅助功能|Accessibility', caseSensitive: false).hasMatch(message);

  /// The app a permission is missing for though macOS showed no prompt about it (the host's words: the app, then
  /// "needs permission on that Mac, but no prompt is on the screen"), as the user sees it; null for any other message.
  static String? _notAskedApp(String message) {
    final app = RegExp(r'^(\S+) needs permission on that Mac, but no prompt is on the screen').firstMatch(message)?.group(1);
    return app == 'Terminal' ? uiMNow.msTerminalApp : app;
  }

  /// The device (or this machine's service) could not be reached for it.
  static bool _unreachable(String message) =>
      message.startsWith('offline') ||
      // The relay does not know the ID, and nothing says more: off, or gone (`Drop.unknownId`).
      dropOf(message) == Drop.unknownId ||
      message.startsWith('relay unreachable') ||
      message.startsWith('no address') ||
      message == 'timed out' ||
      message == 'no reply' ||
      message == 'no answer';

  // ---- this machine's text terminals (the 本机 column's 终端 card) ----

  /// The local consent prompt is on this screen: the words say what to click, not where.
  static String localConsentWords(String message) {
    final app = consentApp(message), two = _twoPrompts(message);
    return app == null ? uiMNow.msConsentLocalEither(two) : uiMNow.msConsentLocal(app, two);
  }

  /// Terminal needs two prompts (Terminal and System Events), the other apps one.
  static String _twoPrompts(String message) => consentAppId(message) == 'Terminal' ? uiMNow.msTwoPrompts : '';

  /// What the hint says when a 新建 or a front of this machine's terminal failed with [e]: a 新建's as [termFail] says it
  /// for this machine.
  static String localTermWords(Object e) => switch (e) {
        ServiceException(:final message) when message == termFrontNotFound => uiMNow.msTermWindowNotFound,
        ServiceException(:final message) when message == termFrontDenied =>
          uiMNow.msNoTermControl,
        ServiceException(:final message) when message == termFrontConsent => localConsentWords(message),
        _ => termFail(e, local: true).text,
      };

  /// This machine's text terminals in [l] (rows of other hosts left out); none while there is no list.
  static List<TermRow> localTermRows(TermList? l) => [
        for (final r in l?.terms ?? const <TermRow>[])
          if (r.host == null) r,
      ];

  /// A local terminal's lamp: its program's state only, never unread (typing in the Terminal app does not mark it
  /// seen, so a shell with output would stay lit).
  static Lamp localTermLamp(TermRow r) {
    if (r.dead) return Lamp.disconnected;
    final ps = r.ps;
    if (ps == null) return Lamp.active;
    final l = programLamp(ps);
    return l == Lamp.disconnected ? Lamp.idle : l;
  }

  var _newingLocal = false;

  /// A 新建 on the 本机 card is waiting for its terminal: another tap does nothing.
  bool get newLocalTermBusy => _newingLocal;

  /// 新建 on the 本机 card: a text terminal in this machine's terminal app, from the last directory. No in-app view
  /// opens; the card lists it when the watch sends it.
  Future<void> newLocalTerm() async {
    final m = monitor;
    if (m == null || _newingLocal) return;
    final own = m.localTerms?.own;
    if (own == null || own.launchers.isEmpty) return say(uiMNow.msNoTermWindow);
    final app = prefs.termAppFor(localTermsPref, own.launchers, ordered: own.ordered);
    _newingLocal = true;
    notifyListeners();
    final ask = NewTermAsk(_now());
    try {
      String? refused;
      // Given up but made all the same: it goes, so no terminal is left that nobody asked for.
      final open = m.termOpen(app: app, from: 'last', onInstead: (a) => refused = a).then((term) {
        if (ask.cancelled) unawaited(_endUnwanted(_thisMac, term));
        return term;
      });
      await waits.run(uiMNow.msNewingTerm, () => _termWait(open, ask, local: true),
          detail: uiMNow.msThisDevice,
          words: (e) => termFail(e, local: true, waited: ask.waited(_now())).text,
          asks: consentError,
          next: (e) => _termNext(termFail(e, local: true, waited: ask.waited(_now())), _thisMac, newLocalTerm),
          onCancel: ask.cancel);
      if (refused case final a? when !_disposed) hint = insteadWords(a, local: true);
    } on WaitCancelled {
      // Nothing to say: the person gave it up.
    } catch (e) {
      if (!_disposed) hint = termFail(e, local: true, waited: ask.waited(_now())).text;
    } finally {
      _newingLocal = false;
      if (!_disposed) notifyListeners();
    }
  }

  /// The key of this machine's terminal app in [UiPrefs.termApp].
  static const localTermsPref = 'local';

  /// A tap on a row of the 本机 card: that terminal's window comes to the front; a failure is the hint.
  Future<void> frontLocalTerm(String term) async {
    final m = monitor;
    if (m == null) return;
    if (m.status?.id case final id?) cardMemory.noteViewed('$id/$term', _now().millisecondsSinceEpoch);
    try {
      await m.termFront(term);
    } catch (e) {
      if (!_disposed) say(localTermWords(e));
    }
  }

  /// 「复位窗口」 of this machine's text terminal [term] (SF-261211-03); what happened is the hint.
  Future<void> resetLocalTerm(String term) async {
    final m = monitor;
    if (m == null) return;
    try {
      await m.termReset(term);
      if (!_disposed) say(termResetDone);
    } catch (e) {
      if (!_disposed) say(localTermWords(e));
    }
  }

  /// The text terminal [key] is open and live here: its window can be put back from its view (SF-261211-03).
  bool canResetTerm(String key) {
    final r = _records[key], sid = r?.sid;
    return r != null && isPtyTerm(r.app) && r.phase == Phase.live && sid != null && termPort?.owns(sid) == true;
  }

  /// 「复位窗口」 of the open text terminal [key]: through its view, so the size it ends at is the one looked at here.
  void resetTermWindow(String key) {
    final sid = _records[key]?.sid, tp = termPort;
    if (sid == null || tp == null || !tp.owns(sid)) return say(linkGone);
    say(tp.reset(sid) ?? termResetDone);
  }

  /// Opens a text terminal window on [id], then switches to it without waiting for the session to connect; a
  /// refusal is thrown with the hub's words. [from]: the terminal it opens beside (its directory, shell and window).
  /// [into]: 「重开」's cell, which it goes into while that cell is still as it was (else it is only peeked at).
  ///
  /// [ask]: a new terminal 取消 may give up; one that comes after that is ended, not shown.
  Future<void> openText(String id,
      {String? shell, String? from, ReopenSlot? into, bool tagCurrentProject = true, NewTermAsk? ask}) async {
    if (!hubUsable) return;
    if (ask?.cancelled ?? false) return;
    _openForUser(id);
    final project = tagCurrentProject ? currentProject : null;
    final app = _launcherOf(id);
    String? refused;
    final term = await hub!.openTerm(id, shell: shell, app: app, from: from, onInstead: (a) => refused = a);
    if (ask?.cancelled ?? false) return _endUnwanted(id, term);
    _firstTermDone();
    try {
      await hub?.terms(id);
    } catch (_) {}
    final row = hub?.termLists[id]?.terms.where((r) => r.id == term).firstOrNull;
    final shown = row == null ? uiMNow.msEnded : termDisplayName(row.shown, row.host);
    if (project != null) addMember(project, AppRef(id, term, row == null ? '' : shown));
    // D21: in a layout whose focus cell is empty the new terminal goes straight into it; anywhere else [_route]
    // peeks at it.
    if (into != null) {
      _placeReopened(into, '$id/$term');
    } else if (_layout.loaded != null && _layout.focusKey == null) {
      _layout.place(_layout.focus, _cellRef('$id/$term'));
    }
    if (refused case final a?) {
      hint = insteadWords(a);
      notifyListeners();
      // Quiet: 已打开 … would cover why it is not in the app asked for.
      unawaited(_open(id, term, shown, quiet: true, tagCurrentProject: false));
      return;
    }
    unawaited(openOrSwitch(id, term, shown, tagCurrentProject: false));
  }

  /// The last text terminal each device showed on the stage this run (device id to term id).
  final Map<String, String> _lastTerm = {};

  /// Every change of the current session ends in [notifyListeners], which calls this: a text terminal on the stage
  /// becomes its device's last one.
  void _noteLastTerm() {
    final r = current;
    if (r != null && isTermApp(r.app)) {
      _lastTerm[r.id] = r.app;
      _firstTermDone();
    }
  }

  bool _termListed(String device, String term) =>
      hub?.termLists[device]?.terms.any((t) => t.id == term) ?? false;

  /// Where a 新建 on [device] starts: the terminal on the stage when it is one of the device's listed text
  /// terminals, else the last one this run showed there (still listed), else 'last' (serve's own pick).
  String newTermSource(String device) {
    final r = current;
    if (r != null && r.id == device && isTermApp(r.app) && _termListed(device, r.app)) return r.app;
    final last = _lastTerm[device];
    if (last != null && _termListed(device, last)) return last;
    return 'last';
  }

  Future<void> _newTerms = Future<void>.value();

  /// How long a new text terminal is waited for (and one queued ⌘T before the next goes ahead): measured
  /// (SF-261213-33), three times the median of a new terminal on this Mac (5.2 s) or 20 s, whichever is longer. What
  /// the device says after that is still said ([_termWait]).
  @visibleForTesting
  Duration newTermTimeout = const Duration(seconds: 20);

  /// [open] waited for at most [newTermTimeout], then a [TimeoutException]. The device's own words that come later
  /// (why it did not come) are still said on the hint, unless [ask] was given up; one made later is shown as ever.
  Future<T> _termWait<T>(Future<T> open, NewTermAsk ask, {bool local = false}) =>
      open.timeout(newTermTimeout, onTimeout: () {
        unawaited(open.then((_) {}, onError: (Object e) {
          if (_disposed || ask.cancelled) return;
          hint = termFail(e, local: local, waited: ask.waited(_now())).text;
          notifyListeners();
        }));
        throw TimeoutException('new terminal', newTermTimeout);
      });

  /// ⌘T: a new text terminal on [device] beside [term], switched to once made. Presses queue: each opens after the
  /// one before it is made (or failed, or waited [newTermTimeout] for). A failure is the hint, as opening one from
  /// the overview says it.
  ///
  /// Each press is on the wait card from the moment it is pressed, so the queued ones count there.
  ///
  /// 取消 (or Esc) gives up every queued one: those not started never are, and one the device makes after all is ended.
  Future<void> newTermFrom(String device, String term) {
    final ask = NewTermAsk(_now());
    final turn = _newTerms.then((_) async {
      if (_disposed || ask.cancelled) return;
      if (!hubUsable) throw StateError(uiMNow.msNoTermWindow);
      // Its own wait starts with its turn: the time said is this one's.
      ask.started = _now();
      await _termWait(openText(device, from: term, ask: ask), ask);
    });
    final shown = termRowOf('$device/$term')?.shown;
    final done = _waitTerm(device, uiMNow.msNewingTerm, () => turn,
            detail: shown == null ? null : uiMNow.msBeside(shown), ask: ask, retry: () => newTermFrom(device, term))
        .catchError((Object e) {
      if (_disposed || e is WaitCancelled) return;
      hint = termFail(e, waited: ask.waited(_now())).text;
      _showConsentPrompt(device, e);
      notifyListeners();
    });
    return _newTerms = done;
  }

  /// Ends the new text terminal [term] on [device] ([_thisMac]: this machine) that came after its 新建 was given up,
  /// so no terminal is left there that nobody asked for. Quiet: nothing is said either way.
  Future<void> _endUnwanted(String device, String term) async {
    if (term.isEmpty) return;
    try {
      if (device == _thisMac) {
        await monitor?.termClose(term);
      } else {
        await hub?.endTerm(device, term);
      }
    } catch (_) {}
  }

  /// The device's list row of the text terminal on record [key]; null for any other record, or when it is not
  /// listed.
  TermRow? termRowOf(String key) {
    final r = _records[key];
    if (r == null || !isTermApp(r.app)) return null;
    return hub?.termLists[r.id]?.terms.where((t) => t.id == r.app).firstOrNull;
  }

  /// Whether the device of text terminal [key] can end it: its row says [TermRow.shell] (a new device and holder).
  bool canEndTerm(String key) => termRowOf(key)?.shell != null;

  /// The record [rs] is the session of (or the old session of, before a reconnect swaps it).
  SessionRecord? recordOfSession(RemoteSession rs) => _recordOfSid(rs.sid) ?? _recordOfLastSid(rs.sid);

  final _endingTerms = <String>{};

  /// 结束终端 with a question first when a program other than the shell is in front ([confirm] is shown its name,
  /// and says whether to go on). Nothing on a device that cannot end it.
  Future<void> endTermAsk(String key, {required Future<bool> Function(String? fg) confirm}) async {
    final cached = termRowOf(key);
    final r = _records[key];
    if (cached?.shell == null || r == null) return;
    // The list can be seconds old: a program started just now must still be asked about. No answer: the cached
    // row, and a question when in doubt.
    var row = cached!;
    try {
      final list = await hub!.terms(r.id).timeout(termListTimeout);
      row = list.terms.where((t) => t.id == r.app).firstOrNull ?? cached;
    } catch (_) {}
    if (_disposed) return;
    if (row.shell != true && !await confirm(row.fg)) return;
    await endTerm(key);
  }

  /// Ends the text terminal on record [key] for good, on its device: the record goes with 「已结束 <名字>」; a
  /// refusal keeps it and says why. The view's own `session ended` may come first; either way it goes once.
  Future<void> endTerm(String key) async {
    final r = _records[key];
    if (r == null || !isTermApp(r.app) || !hubUsable || !_endingTerms.add(key)) return;
    try {
      await hub!.endTerm(r.id, r.app);
    } catch (e) {
      if (_disposed) return;
      final words = e is HubException ? e.message : '$e';
      if (words == noSuchTextTerminal) {
        // Gone already: that is the end asked for.
        if (_records[key] == r) _termEnded(r);
        notifyListeners();
        return;
      }
      // An old holder (`unsupported`, or a run that cannot be ended), or an old device (`unknown op`).
      final old = ['cannot be ended', 'unsupported', 'unknown op'].any(words.contains);
      hint = old ? uiMNow.msTooOldEnd : words;
      notifyListeners();
      return;
    } finally {
      _endingTerms.remove(key);
    }
    if (_disposed || _records[key] != r) return; // the view's `session ended` took it off already
    _termEnded(r);
    notifyListeners();
  }


  // ---- 退出 (SF-261215-01) ----

  /// What 「退出」 of card [e] asks before it goes ahead; null: it goes at once. A text terminal (a crew too) is asked
  /// about only while its program works or waits for an answer, by its device's list read again (the cached one can
  /// be seconds old); a gone one is not. A stream always says it leaves the app running on its computer.
  Future<String?> quitQuestion(SessionEntry e) async {
    if (isTermApp(e.app)) {
      if (e.standby == Standby.stopped) return null;
      final row = await _freshTermRow(e.id, e.app);
      if (row == null || row.dead || !unfinished(row.ps)) return null;
      return quitRunningQuestion(e.title, row.ps!);
    }
    return quitStreamQuestion(e.title, deviceName(e.id));
  }

  /// The question while [name]'s program runs ([ps] says what it does).
  static String quitRunningQuestion(String name, TermPs ps) {
    final doing = programPart(ps).text;
    final msg = programMessage(ps);
    return uiMNow.msQuitRunning(name, msg == null || msg.isEmpty ? doing : uiMNow.msDoingSaid(doing, msg));
  }

  /// The question of a stream (a desktop or an app): only the stream stops.
  static String quitStreamQuestion(String name, String device) =>
      uiMNow.msQuitStream(device, name);

  Future<TermRow?> _freshTermRow(String device, String term) async {
    var row = hub?.termLists[device]?.terms.where((t) => t.id == term).firstOrNull;
    try {
      final list = await hub!.terms(device).timeout(termListTimeout);
      row = list.terms.where((t) => t.id == term).firstOrNull;
    } catch (_) {}
    return row;
  }

  final _quitting = <String>{};

  /// 「退出」 of card [e], once asked ([quitQuestion]). A text terminal: its device ends it the way 结束终端 does (its
  /// pty, holder and program; the device decides, as for 结束终端), a view of it here closes, and it is taken off the
  /// device's 恢复终端 list (forget_terms, as 全部清掉 does). A stream: only its stream here stops; the app on its
  /// computer goes on. Either way its label is cleared and it leaves every project's members, so no card stands for
  /// it again. A refusal keeps everything and is the hint (and the answer); null when done.
  Future<String?> quitCard(SessionEntry e) async {
    final h = hub;
    if (h == null || !hubUsable) return _quitFailed(hubGoneWords);
    if (!_quitting.add(e.key)) return null;
    try {
      if (isTermApp(e.app)) {
        final row = await _freshTermRow(e.id, e.app);
        if (row != null) {
          try {
            await h.endTerm(e.id, e.app);
          } catch (err) {
            final words = err is HubException ? err.message : '$err';
            if (words != noSuchTextTerminal) {
              final old = ['cannot be ended', 'unsupported', 'unknown op'].any(words.contains);
              return _quitFailed(old ? uiMNow.msTooOldEnd : words);
            }
          }
        }
        final r = _records[e.key];
        if (r != null && isTermApp(r.app)) _termEnded(r);
        if (parseTermId(e.app)?.name case final key?) {
          try {
            await h.forgetTerms(e.id, [key]);
          } catch (_) {
            // An old device keeps no 恢复终端 list: nothing to take it off.
          }
        }
      } else if (_records.containsKey(e.key) || entryFor(e.key)?.sid != null) {
        endSession(e.key, quiet: true);
      }
      await _dropCard(e.id, e.app);
      if (_disposed) return null;
      hint = uiMNow.msQuitDone(e.title);
      notifyListeners();
      return null;
    } finally {
      _quitting.remove(e.key);
    }
  }

  /// 「退出」 of 本机's terminal row [r] ([localId]: this machine's service id): ended through this machine's service,
  /// then as [quitCard].
  Future<String?> quitLocalTerm(String localId, TermRow r) async {
    final m = monitor;
    if (m == null) return _quitFailed(uiMNow.msLocalServiceDown);
    if (!r.dead) {
      try {
        await m.termClose(r.id);
      } catch (err) {
        final words = '$err';
        if (!words.contains(noSuchTextTerminal)) return _quitFailed(words);
      }
    }
    final h = hub;
    if (h != null && hubUsable && h.hosts.any((x) => x.id == localId)) {
      if (parseTermId(r.id)?.name case final key?) {
        try {
          await h.forgetTerms(localId, [key]);
        } catch (_) {}
      }
    }
    await _dropCard(localId, r.id);
    if (_disposed) return null;
    hint = uiMNow.msQuitDone(termDisplayName(r.shown, r.host));
    notifyListeners();
    return null;
  }

  /// No card stands for [app] on [device] again: its label goes (where the device keeps one), and it leaves every
  /// project's members and 「所有项目」.
  Future<void> _dropCard(String device, String app) async {
    if (labelFor(device, app) != null) {
      try {
        await hub?.resetLabel(device, app);
      } catch (_) {}
    }
    final key = '$device/$app';
    var changed = false;
    for (final p in projects) {
      final n = p.members.length;
      p.members.removeWhere((m) => m.key == key);
      changed |= p.members.length != n;
    }
    final n = workspace.everywhere.length, h = workspace.byHand.length;
    workspace.everywhere.removeWhere((a) => a.key == key);
    workspace.byHand.removeWhere((a) => a.key == key);
    changed |= workspace.everywhere.length != n || workspace.byHand.length != h;
    if (changed) _saveWorkspace();
  }

  String _quitFailed(String words) {
    if (!_disposed) {
      hint = uiMNow.msQuitFailed(words);
      notifyListeners();
    }
    return words;
  }

  /// After the Host's 退出 ended its terminal [term] on [device]: it leaves 恢复终端 and its label goes.
  Future<void> forgetQuitHost(String device, String term) async {
    if (parseTermId(term)?.name case final key?) {
      try {
        await hub?.forgetTerms(device, [key]);
      } catch (_) {}
    }
    await _dropCard(device, term);
  }

  /// How long [_checkTermGone] and [endTermAsk] wait for the device's list.
  @visibleForTesting
  Duration termListTimeout = const Duration(seconds: 3);

  /// After a view of text terminal [r] was answered `no such text terminal`: the device's list decides. Not listed:
  /// it is over (「已结束」). Listed, or no list in time: an ordinary drop that tries again. Notifies.
  Future<void> _checkTermGone(SessionRecord r) async {
    bool? listed;
    try {
      final list = await hub!.terms(r.id).timeout(termListTimeout);
      listed = list.terms.any((t) => t.id == r.app);
    } catch (_) {}
    // Reconnected, ended or closed meanwhile: that stands.
    if (_disposed || _records[r.key] != r || r.phase != Phase.disconnected || r.ending) return;
    if (listed == false) {
      _termEnded(r);
    } else {
      _planRetry(r);
    }
    notifyListeners();
  }

  /// Text terminal [r] is over on its device: its link is closed and the record goes with 「已结束 <名字>」 instead of
  /// 已断开 (nothing is left to reconnect to). Callers notify.
  void _termEnded(SessionRecord r) {
    final sid = r.sid;
    if (sid != null && termPort?.owns(sid) == true) termPort!.close(sid);
    // A reconnect in flight finds it ending: its new session is closed quietly, a failed one says nothing (R14).
    r.ending = true;
    _finishEnding(r);
  }

  /// Renames text terminal [term] of device [device]; an invalid name or the device's refusal is thrown.
  /// The listed row of text terminal [term] on [device] (this machine's too); null when it is not listed.
  TermRow? listedTermRow(String device, String term) =>
      !isTermApp(term) ? null : _termListOf(device)?.terms.where((r) => r.id == term).firstOrNull;

  /// Whether text terminal [term] on [device] is marked 外部风险 (external-risk spec §3.3).
  bool termRiskOf(String device, String term) => listedTermRow(device, term)?.risk == true;

  /// Whether text terminal [term] on [device] (a Host's) is handling words marked 外部风险 (external-risk spec §6).
  bool termExternalRoundOf(String device, String term) => listedTermRow(device, term)?.externalRound == true;

  /// The words of a refusal that mean the device's rApp does not know 外部风险 yet.
  static const riskOldWords = ['unknown op', 'unknown cmd', 'unknown command', 'unsupported', 'not supported', 'old version'];

  /// Marks text terminal [term] on [device] 外部风险 ([on]) or takes the mark off, from its card's menu (external-risk
  /// spec §3.2: a person's tap, so it takes effect at once); says how it went.
  Future<void> setTermRisk(String device, String term, {required bool on}) async {
    final h = hub;
    if (h == null || !hubUsable) {
      say(uiMNow.msNotConnectedRetry);
      return;
    }
    String words;
    try {
      await h.riskTerm(device, term, off: !on);
      words = on ? uiMNow.msRiskOn : uiMNow.msRiskOff;
    } catch (err) {
      final why = err is HubException ? err.message : '$err';
      words = riskOldWords.any(why.contains)
          ? uiMNow.msRiskTooOld
          : (on ? uiMNow.msRiskOnFailed(why) : uiMNow.msRiskOffFailed(why));
    }
    if (_disposed) return;
    say(words);
  }

  /// The card being dragged onto a Host card or back to 「终端」 in the overview, and where it may go (adopt-term spec §2.2.1).
  final adoptDrag = AdoptDrag();

  /// Whether [device] takes 交给 Host (its own row says `adopt`, adopt-term spec §2.2.4); an old one does not.
  bool termAdoptSupported(String device) => _termListOf(device)?.own?.adopt == true;

  /// Whether 「清理」 is offered for [device] (term-clean spec §7.1): its own row says `clean` (this machine's list from
  /// its service, which does the clean; another's from the hub, which carries it and has to know the device). An old
  /// device does not.
  bool canClean(String device) =>
      _termListOf(device)?.own?.clean == true && (cleansHere(device) || (hub?.hosts.any((h) => h.id == device) ?? false));

  /// Whether a 清理 of [device] goes to this machine's own service: it is this machine.
  bool cleansHere(String device) => monitor != null && device == monitor?.status?.id;

  /// What the first hand-over says too (adopt-term spec §2.4).
  static String get adoptCloseWords => uiMNow.msAdoptClose;

  /// Hands text terminal [term] on [device] to its Host ([on]) or takes it back, a person's tap (menu, 接管终端…, a drag),
  /// so it takes effect at once (adopt-term spec §2.2). Handed over: 「已交给 〈Host〉 · 撤销」 at the foot unless not
  /// [toast], and the first time ever, [adoptCloseWords] on the hint line. Says what went wrong itself; whether it is as
  /// asked now.
  Future<bool> setTermAdopt(String device, String term, {required bool on, bool toast = true}) async {
    final h = hub;
    if (h == null || !hubUsable) {
      say(uiMNow.msNotConnectedRetry);
      return false;
    }
    try {
      final now = await h.adoptTerm(device, term, off: !on);
      if (_disposed) return now == on;
      if (on && now) {
        final name = hostPresenceOf(device)?.name ?? 'Host';
        if (toast) showToast(uiMNow.msHandedTo(name), () => unawaited(setTermAdopt(device, term, on: false)));
        if (!prefs.adoptTold) {
          prefs.adoptTold = true;
          savePrefs();
          say(adoptCloseWords);
        }
      } else if (!on && !now) {
        say(uiMNow.msTakenBack);
      }
      return now == on;
    } catch (err) {
      if (_disposed) return false;
      say((err is HubException ? err.coded : null) ?? adoptFailWords(err is HubException ? err.message : '$err', on: on));
      return false;
    }
  }

  /// What a refused 交给 Host / 从 Host 收回 says: the device's own words for a person, or these.
  static String adoptFailWords(String why, {required bool on}) => switch (why) {
        _ when riskOldWords.any(why.contains) => uiMNow.msAdoptTooOld,
        'no host' => uiMNow.msAdoptNoHost,
        'adopt full' => uiMNow.msAdoptFull,
        'crew' => uiMNow.msAdoptCrew,
        'not found' || 'no such session' => uiMNow.msAdoptGone,
        _ => on ? uiMNow.msAdoptFailed(why) : uiMNow.msTakeBackFailed(why),
      };

  Future<void> renameTerm(String device, String term, String name) async {
    final clean = cleanTermName(name);
    if (clean == null) throw FormatException(uiMNow.msBadTermName);
    await hub!.renameTerm(device, term, clean);
  }

  /// Opens [app] on [id], or switches to it if it is open. [select]: it becomes current and the
  /// panel closes; [quiet]: no 「已打开」 hint (failures still say why).
  Future<void> _open(String id, String app, String appName,
      {bool select = true, bool quiet = false, bool tagCurrentProject = true}) async {
    // Folded: what the user asks opens it first ([_openForUser]); anything else (a terminal made before the fold, the
    // layout coming back) waits until it is opened.
    if (!hubUsable || deviceFolded(id)) return;
    final key = '$id/$app';
    _batchEnded.remove(key);
    if (embeds) {
      return _openEmbedded(id, app, appName, select: select, quiet: quiet, tagCurrentProject: tagCurrentProject);
    }
    for (final e in _entries) {
      if (e.key == key && e.sid != null) {
        final rs = remote[e.sid];
        if (rs != null) {
          if (rs.detached) _raiseDetached(rs);
        } else {
          hub!.focus(e.sid!);
        }
        if (select) {
          _route(key);
          _showStage();
        }
        hint = uiMNow.msSwitchedTo(appName);
        notifyListeners();
        return;
      }
    }
    if (_pending.containsKey(key)) return;
    final project = _projectFor(key, tagCurrentProject);
    _appNames[key] = appName;
    _pending[key] = SessionEntry(
      sid: null,
      id: id,
      app: app,
      appName: appName,
      device: deviceName(id),
      path: '',
      lamp: Lamp.connecting,
      fg: termFg(id, app),
      label: labelFor(id, app),
    );
    _remap();
    final before = currentKey;
    if (select) {
      _route(key);
      _showStage();
    }
    notifyListeners();
    try {
      await hub!.open(id, app);
      _pending.remove(key);
      if (!quiet) hint = uiMNow.msOpenedAppOn(appName, deviceName(id));
      if (project != null) addMember(project, AppRef(id, app, appName));
      // Opened while current: the leave or the remembered position waited for this.
      if (currentKey == key) _followCurrentKey();
    } catch (e) {
      _pending.remove(key);
      final missing = missingFromError('$e');
      hint = missing == null ? disconnectWord('$e') : remoteHint(deviceName(id), missing);
      _remap();
      // Back to what was current before, if it is still open. Not selected by this open (全部打开
      // stopped on it): nothing to go back to that is known.
      if (currentKey == key) {
        final back = select && _entries.any((e) => e.key == before) ? before : null;
        // In a layout [before] is routed again: back to its cell, or back to peeking it.
        if (_layout.loaded == null) {
          currentKey = back;
        } else if (back != null) {
          _route(back);
        } else {
          _currentEnded(() => null);
        }
      }
    }
    _remap();
    notifyListeners();
  }

  Map<String, Object> _nativeComposerStyle = const {};
  void setNativeComposerStyle(Map<String, Object> style) {
    if (mapEquals(style, _nativeComposerStyle)) return;
    _nativeComposerStyle = Map.unmodifiable(style);
    for (final rs in remote.values) { _syncHidden(rs); }
  }

  /// Sends native editor style and the hidden window set (D9: no titles in logs).
  void _syncHidden(RemoteSession rs) {
    final compose = rs.composerAllowed && rs.profile.typeToCompose && rs.composeArmed && !rs.remoteIme;
    _detachedComposeSent.removeWhere((sid, _) => !remote.containsKey(sid));
    _detachedComposeSent[rs.sid] = compose;
    portOf(rs.sid)?.nativeComposerOptions(rs.sid, allowed: rs.composerAllowed,
        compose: compose, scale: composerScale, style: _nativeComposerStyle);
    final ids = rs.hiddenIds.toList()..sort();
    final last = _sentHidden[rs.sid] ?? const <int>[];
    if (!listEquals(ids, last)) {
      _sentHidden[rs.sid] = ids;
      if (_liveSid(rs.sid)) portOf(rs.sid)?.setHidden(rs.sid, ids);
    }
    final n = rs.hidden.length;
    if (n != (_loggedHidden[rs.sid] ?? 0)) {
      _loggedHidden[rs.sid] = n;
      if (n > 0) _log('rapp: app 配置「${rs.profile.name ?? rs.appName}」：隐藏 $n 个窗口');
    }
  }

  void _onProfiles() {
    for (final rs in remote.values) {
      rs.setProfile(profiles.resolve(rs.appId));
      _syncHidden(rs);
    }
    _resendRules();
    _applyFps(); // focusPane may have changed
    if (profiles.problem == appsSaveProblem) hint = appsSaveProblem;
    notifyListeners();
  }

  RemoteWindow? _windowById(RemoteSession rs, int window) => rs.windows.where((w) => w.id == window).firstOrNull;

  bool isMainWindow(int window) => currentRemote?.isMain(window) ?? false;

  /// The × on a child tab or a popup: a titled window closes (its close button on A), a sheet or
  /// popover gets an Esc (they have none).
  void closeWindow(int window) {
    final rs = currentRemote;
    final w = rs == null ? null : _windowById(rs, window);
    if (rs == null || w == null || !_liveSid(rs.sid)) return;
    if (w.decorated) {
      portOf(rs.sid)!.closeWindow(rs.sid, window);
    } else {
      portOf(rs.sid)!.key(rs.sid, escKeyCode, 0);
    }
  }

  /// The session whose next picture click marks its app's input box (not sent to A).
  Object? markingInput;

  /// 「标记输入区」: the main window becomes the tab, the next click on it is the mark.
  void markInput() {
    final rs = currentRemote;
    if (rs == null) return;
    final m = rs.windows.where((w) => rs.isMain(w.id)).firstOrNull;
    if (m != null && rs.currentWindow != m.id) rs.selectWindow(m.id);
    markingInput = rs.sid;
    hint = uiMNow.msMarkInputTap(rs.appName);
    notifyListeners();
  }

  void cancelMarkInput() {
    if (markingInput == null) return;
    markingInput = null;
    hint = '';
    notifyListeners();
  }

  /// The marking click landed at [p], in A points of a content area of [size] (below the title bar).
  void markInputAt(Offset p, Size size) {
    final rs = currentRemote;
    if (rs == null || markingInput != rs.sid) return;
    markingInput = null;
    profiles.setInputPoint(rs.appId, rs.appName, InputPoint.at(p, size));
    hint = uiMNow.msInputMarked;
  }

  /// The writing panel of [rs] was dragged to [p] (null: back to the default); kept for its app.
  /// A session of an unknown app has nowhere to keep it.
  void placeComposer(RemoteSession rs, InputPoint? p) {
    if (termPort?.owns(rs.sid) == true) {
      prefs.termComposerAt = p;
      _save();
      notifyListeners();
      return;
    }
    if (rs.appId.isEmpty) return;
    profiles.setComposerAt(rs.appId, rs.appName, p);
  }

  /// Where the writing panel of [rs] stands: one shared place for every text terminal, the app's own otherwise.
  InputPoint? composerAtOf(RemoteSession rs) =>
      termPort?.owns(rs.sid) == true ? prefs.termComposerAt : rs.profile.composerAt;

  /// The ＋ menu's 「直接回车且隐藏」 for [rs]'s app; a session without an app id has no profile to keep it in.
  void setAfterSend(RemoteSession rs, AfterSend a) {
    if (rs.appId.isEmpty) return;
    profiles.setAfterSend(rs.appId, rs.appName, a);
  }

  void clearInputMark() {
    final rs = currentRemote;
    if (rs == null) return;
    profiles.setInputPoint(rs.appId, rs.appName, null);
    hint = uiMNow.msInputMarkCleared;
    notifyListeners();
  }

  /// Hides windows like [window] (kind and title) for this app; null for the main window (R8)
  /// or without a current session. The result undoes it.
  VoidCallback? hideLike(int window) {
    final rs = currentRemote;
    final w = rs == null ? null : _windowById(rs, window);
    if (rs == null || w == null || rs.isMain(window)) return null;
    final snap = profiles.snapshot();
    profiles.addRule(rs.appId, rs.appName, WindowRule(kind: w.kind, title: w.title, action: RuleAction.hide));
    return () => profiles.restore(snap);
  }

  /// No composer on windows like [window]; null without a current session.
  VoidCallback? noComposerLike(int window) {
    final rs = currentRemote;
    final w = rs == null ? null : _windowById(rs, window);
    if (rs == null || w == null) return null;
    final snap = profiles.snapshot();
    profiles.addRule(rs.appId, rs.appName,
        WindowRule(kind: w.kind, title: w.title, child: !rs.isMain(window), action: RuleAction.noComposer));
    return () => profiles.restore(snap);
  }

  void showHiddenOnce(int window) {
    final rs = currentRemote;
    if (rs == null) return;
    rs.showOnce(window);
    _syncHidden(rs);
    notifyListeners();
  }

  void unhide(int window) {
    final rs = currentRemote;
    final w = rs == null ? null : _windowById(rs, window);
    if (rs == null || w == null) return;
    if (profiles.removeHideRule(rs.appId, w, isMain: rs.isMain(window))) {
      hint = uiMNow.msUnhideWindows;
      notifyListeners();
    }
  }

  /// The stage session's 「用远端输入法」 as its app's default (inline-ime §4.7).
  void rememberRemoteIme() {
    final rs = currentRemote;
    if (rs == null || rs.appId.isEmpty) return;
    profiles.setRemoteIme(rs.appId, rs.appName, rs.remoteIme);
    hint = uiMNow.msSavedDefaultFor(profiles.resolve(rs.appId).name ?? rs.appName);
    notifyListeners();
  }

  void rememberStream() {
    final rs = currentRemote;
    if (rs == null) return;
    profiles.rememberStream(rs.appId, rs.appName, rs.choice);
    hint = uiMNow.msSavedDefaultFor(profiles.resolve(rs.appId).name ?? rs.appName);
    notifyListeners();
  }

  Future<void> _openEmbedded(String id, String app, String appName,
      {bool select = true, bool quiet = false, bool tagCurrentProject = true}) async {
    final key = '$id/$app';
    _appNames[key] = appName;
    final r = _records[key];
    if (r == null) {
      final project = _projectFor(key, tagCurrentProject);
      final fresh = SessionRecord(id, app, appName, '');
      fresh.choice = profiles.resolve(app).stream;
      if (isDesktopScreen(app)) {
        final main = _records['$id/desktop:'];
        final rs = remote[main?.sid];
        if (rs != null) {
          fresh.choice = rs.choice;
          fresh.pinned = rs.streamPinned;
        }
      }
      _records[key] = fresh;
      if (project != null) addMember(project, AppRef(id, app, appName));
      if (select) {
        _route(key);
        _showStage();
      }
      notifyListeners();
      await _connect(fresh, quiet: quiet);
    } else {
      if (select) {
        _route(key);
        _showStage();
      }
      if (r.phase == Phase.disconnected) {
        await reconnect(key);
      } else {
        final rs = _stageRemote(r);
        // A terminal is never detached: it has no windows of its own to raise.
        if (rs != null && rs.detached && !isTermApp(r.app)) _raiseDetached(rs);
        if (!quiet) hint = uiMNow.msSwitchedTo(appName);
        notifyListeners();
        if (r.app == 'desktop:' && !r.ending && r.phase == Phase.live) {
          await _refreshDesktop(r);
        }
      }
    }
  }

  /// For the tray and Dock menus: when [key] is a live detached session, raises its own windows and
  /// says true; the current session stays as it is. Otherwise nothing is sent and it says false.
  bool raiseIfDetached(String key) {
    final e = _entries.where((e) => e.key == key).firstOrNull;
    final sid = e?.sid;
    if (e == null || sid == null || isTermApp(e.app) || e.lamp == Lamp.disconnected) return false;
    final rs = remote[sid];
    if (rs == null || !rs.detached) return false;
    _raiseDetached(rs);
    return true;
  }

  /// 「切到窗口」: raises the session's own windows (a detached embedded session's, or S1's client).
  void focusCurrent() {
    if (embeds) {
      // The runner's own windows: raised with or without the hub.
      final rs = currentRemote;
      if (rs != null && rs.detached && !currentDisconnected) _raiseDetached(rs);
      return;
    }
    final c = current;
    if (c?.sid == null) return;
    if (!hubUsable) return;
    hub!.focus(c!.sid!);
  }

  void endCurrent() {
    if (currentKey != null) endSession(currentKey!);
  }

  /// Ends the session [key]; false when there is nothing it can end (no session, or an S1 one
  /// still opening). [quiet]: no 「正在结束」/「已结束」 hint.
  bool endSession(String key, {bool quiet = false}) {
    if (embeds) return _endEmbedded(key, quiet: quiet);
    if (!hubUsable) return false;
    final c = entryFor(key);
    if (c?.sid == null) return false;
    if (remote.containsKey(c!.sid)) {
      portOf(c.sid!)!.close(c.sid!);
    } else {
      hub!.close(c.sid!);
    }
    if (!quiet) hint = uiMNow.msEndingApp(c.appName);
    notifyListeners();
    return true;
  }

  bool _endEmbedded(String key, {bool quiet = false}) {
    final r = _records[key];
    if (r == null || r.ending) return false;
    if (r.app == 'desktop:') _endDesktopChildren(r.id);
    quiet = quiet || isDesktopScreen(r.app);
    final String said;
    switch (r.phase) {
      case Phase.live:
        // The runner closes the session and answers with `ClosedEvent`; a start still in flight
        // that then fails ends the record instead of disconnecting it (M-6). A move is over: the
        // new session's end takes the old one with it (`_endRecord`), nothing goes back.
        _rerouteEnd(r, false);
        r.ending = true;
        portOf(r.sid!)!.close(r.sid!);
        said = uiMNow.msEndingApp(r.appName);
      case Phase.disconnected:
        // Nothing is running on the link; its last picture goes with the record.
        final sid = r.sid;
        if (sid != null) portOf(sid)!.close(sid);
        _endRecord(r);
        said = uiMNow.msEndedApp(r.appName);
      case Phase.connecting:
        // Connecting (first open or reconnect): the record and any old picture go now; the new
        // session is closed quietly when it opens, and a failed open is not news (R14).
        r.ending = true;
        _endRecord(r);
        said = uiMNow.msEndedApp(r.appName);
    }
    if (!quiet) hint = said;
    notifyListeners();
    return true;
  }

  // ---- system password ----
  bool _canUnlock(SessionRecord r, _Start start, int epoch) =>
      !_disposed && _records[r.key] == r && r.phase == Phase.live && !r.ending &&
      r.sid == start.sid && identical(_starts[start.sid], start) &&
      _lockEpoch[start.sid] == epoch && remote[start.sid]?.screenLocked == true;

  Future<void> _autoUnlock(SessionRecord r, _Start start, int epoch) async {
    UnlockCredential? saved;
    var failed = false;
    if (unlockStore.supported) {
      try {
        saved = await unlockStore.read(r.id);
      } catch (_) {
        failed = true;
      }
    }
    if (!_canUnlock(r, start, epoch) || _unlockBusy.containsKey(r.id) || _manualLock.contains(r.id)) return;
    if (saved != null && saved.auto) {
      if (!_autoUnconfirmed.contains(r.id)) {
        _sendUnlock(r, start, epoch, saved.password, auto: true);
        return;
      }
      // The last attempt never came back unlocked (its session went away first): don't type it again.
      _autoUnconfirmed.remove(r.id);
      unawaited(_autoFailed(r.id, saved.password));
      return;
    }
    if (failed) {
      hint = uiMNow.msSecretUnreadable(secretStoreName);
      notifyListeners();
    }
    if (r.key == currentKey) _unlockAsks.add(r.id);
  }

  /// A password dialog for [device] was closed under the user (the phone form switch closes the old form's
  /// dialogs): ask again while its session is still locked and no password is in flight.
  void askUnlockAgain(String device) {
    if (_disposed || _unlockBusy.containsKey(device)) return;
    final r = _unlockTarget(device);
    if (r != null && remote[r.sid]?.screenLocked == true) _unlockAsks.add(device);
  }

  /// The session to type the password through: the current one when it is this device's, else any locked one.
  SessionRecord? _unlockTarget(String device) {
    bool usable(SessionRecord x) =>
        x.id == device && _countsForUnlock(x.app) && x.phase == Phase.live && !x.ending && _starts[x.sid] != null;
    final cur = currentRecord;
    if (cur != null && usable(cur)) return cur;
    final mine = _records.values.where(usable).toList();
    for (final x in mine) {
      if (remote[x.sid]?.screenLocked == true) return x;
    }
    // None locked: still answer with that session's lock state ("not locked" / "checking").
    return mine.isEmpty ? null : mine.first;
  }

  Future<void> unlock(String device, String password, {required bool remember, required bool auto}) async {
    if (_disposed) return;
    final r = _unlockTarget(device);
    final start = r == null ? null : _starts[r.sid];
    if (r == null || start == null) {
      hint = uiMNow.msOpenAppFirst;
    } else if (remote[r.sid]?.screenLocked != true) {
      hint = remote[r.sid]?.screenLocked == false ? uiMNow.msNotLocked : uiMNow.msCheckingLock;
    } else if (utf8.encode(password).length > 1024) {
      hint = uiMNow.msPasswordTooLong;
    } else {
      _autoUnconfirmed.remove(device);
      _sendUnlock(r, start, _lockEpoch[r.sid]!, password);
      try {
        if (unlockStore.supported) {
          if (remember) {
            await unlockStore.save(device, password, auto: auto);
          } else {
            await unlockStore.forget(device);
          }
        }
      } catch (_) {
        if (_disposed) return;
        hint = remember ? uiMNow.msPasswordSentNotSaved(secretStoreName) : uiMNow.msPasswordSentNotRemoved(secretStoreName);
      }
    }
    notifyListeners();
  }

  void _sendUnlock(SessionRecord r, _Start start, int epoch, String password, {bool auto = false}) {
    // Never a remembered password while this app is locked, not even to A's own lock screen.
    if (_appLocked || !_canUnlock(r, start, epoch)) return;
    port!.unlock(start.sid, password);
    final device = r.id;
    if (auto) _autoUnconfirmed.add(device);
    _unlockBusy.remove(device)?.cancel();
    _unlockRejected.remove(device);
    _unlockBusy[device] = Timer(const Duration(seconds: 5), () {
      _unlockBusy.remove(device);
      final rejected = _unlockRejected.remove(device);
      final live = _canUnlock(r, start, epoch);
      // Any unlocked report cancels this timer, so a pending auto attempt here did not work,
      // even when the session it went through is gone.
      if (auto && _autoUnconfirmed.remove(device)) unawaited(_autoFailed(device, password));
      if (!live || rejected) return;
      hint = uiMNow.msUnlockUnconfirmed;
      notifyListeners();
    });
  }

  /// A saved password did not work: stop trying it by itself, and ask the user once
  /// (when the device's current session is locked).
  Future<void> _autoFailed(String device, String password) async {
    try {
      await unlockStore.save(device, password, auto: false);
    } catch (_) {}
    if (_disposed) return;
    final cur = currentRecord;
    if (cur?.id == device && remote[cur!.sid]?.screenLocked == true) _unlockAsks.add(device);
  }

  void _streamChanged(SessionRecord source, StreamChoice choice) {
    if (isDesktopApp(source.app)) {
      final pinned = remote[source.sid]?.streamPinned ?? source.pinned;
      for (final r in _records.values) {
        if (r.id != source.id || !isDesktopApp(r.app)) continue;
        r.choice = choice;
        r.pinned = pinned;
        final rs = remote[r.sid];
        if (rs != null) {
          rs.choice = choice;
          rs.streamPinned = pinned;
        }
      }
    }
    _applyFps();
  }

  // ---- desktop screens ----
  String _desktopName(String device) {
    final n = _desktopDisplays[device]?.length ?? 0;
    return n > 1 ? uiMNow.msDesktopScreens(n) : uiMNow.msDesktop;
  }

  List<RemoteDisplay> desktopScreens(String device) => List.unmodifiable(_desktopDisplays[device] ?? const []);

  /// The screens the top bar's window menu switches between: the current desktop's, when A has
  /// more than one. Each screen is its own session; the menu is where the user picks one.
  List<RemoteDisplay> get currentScreens {
    final r = currentRecord;
    if (r == null || !isDesktopApp(r.app)) return const [];
    final screens = desktopScreens(r.id);
    return screens.length > 1 ? screens : const [];
  }

  /// Which of [currentScreens] is on the stage: `desktop:` is the main screen, `desktop:<id>` that one.
  int? get currentScreenIndex {
    final r = currentRecord;
    if (r == null) return null;
    final screens = currentScreens;
    final i = isDesktopScreen(r.app)
        ? screens.indexWhere((d) => !d.main && r.app == 'desktop:${d.id}')
        : screens.indexWhere((d) => d.main);
    return i < 0 ? null : i;
  }

  void openScreen(String device, String displayId) {
    final main = _records['$device/desktop:'];
    if (main == null || main.ending || main.phase != Phase.live) return;
    final screens = desktopScreens(device);
    final i = screens.indexWhere((d) => d.id == displayId);
    if (i < 0) return;
    final d = screens[i];
    unawaited(_openEmbedded(device, d.main ? 'desktop:' : 'desktop:${d.id}',
        d.main ? uiMNow.msDesktop : uiMNow.msDesktopScreenN(i + 1), quiet: true));
  }

  DeviceOs deviceOs(String id) {
    final fromApps = probes[id]?.apps?.os;
    if (fromApps != null) return parseOs(fromApps);
    final fromHost = hub?.hosts.where((h) => h.id == id).firstOrNull?.os;
    return parseOs(fromHost);
  }

  String? deviceResident(String id) => probes[id]?.apps?.resident;

  /// A Windows host without the system service: its lock screen can't be typed into from here.
  /// macOS hosts may report `user` too (no rapp-daemon), and still unlock as they always did.
  bool windowsUserMode(String id) => deviceResident(id) == 'user' && deviceOs(id) == DeviceOs.windows;

  bool devicePrelogin(String id) => probes[id]?.apps?.prelogin == true;

  /// Windows desktop sessions offer 「发送 Ctrl+Alt+Del」 in the top bar's session menu (spec §7.5).
  bool get canSendCtrlAltDel {
    final r = currentRecord;
    return r != null && r.phase == Phase.live && !r.ending && isDesktopApp(r.app) && deviceOs(r.id) == DeviceOs.windows;
  }

  /// Sends ⌃ + ⌥ + Forward Delete (`0x75`) to the active Windows desktop session.
  void sendCtrlAltDel() {
    if (!canSendCtrlAltDel) return;
    final sid = currentRecord?.sid;
    if (sid == null || port == null) return;
    port!.key(sid, ctrlAltDelKeyCode, ctrlAltDelModifiers);
  }

  LockBanner? get lockBanner {
    final r = currentRecord;
    // Terminals never report lock state, so every session that gets here can take the password.
    if (r == null || r.phase != Phase.live || r.ending) return null;
    if (remote[r.sid]?.viewOnly == true) return LockBanner(otherUserViewOnlyText, '');
    if (remote[r.sid]?.screenLocked != true) return null;
    if (windowsUserMode(r.id)) return LockBanner(userModeLockText, '');
    return LockBanner(desktopLockText, uiMNow.msEnterSystemPassword);
  }

  void _endDesktopChildren(String device) {
    for (final child in _records.values.where((r) => r.id == device && isDesktopScreen(r.app)).toList()) {
      _endEmbedded(child.key, quiet: true);
    }
  }

  void _syncDesktopTimer() {
    final live = _records.values.any((r) => r.app == 'desktop:' && r.phase == Phase.live && !r.ending);
    if (!live) {
      _desktopTimer?.cancel();
      _desktopTimer = null;
    } else {
      _desktopTimer ??= Timer.periodic(const Duration(seconds: 30), (_) {
        for (final r in _records.values.toList()) {
          if (r.app == 'desktop:' && r.phase == Phase.live && !r.ending) {
            unawaited(_refreshDesktop(r));
          }
        }
      });
    }
  }

  Future<void> _refreshDesktop(SessionRecord r) async {
    if (!hubUsable || r.ending || r.phase != Phase.live) return;
    final sid = r.sid;
    final request = _displayRequests.putIfAbsent(r, () => hub!.apps(r.id));
    try {
      final apps = await request;
      if (_disposed || _records[r.key] != r || r.sid != sid || r.ending || r.phase != Phase.live) return;
      final screens = [for (final app in apps.apps) if (app.app == 'desktop:') ...app.displays];
      final before = _desktopDisplays[r.id];
      final ids = screens.map((d) => d.id).toSet();
      for (final child in _records.values.where((x) => x.id == r.id && isDesktopScreen(x.app)).toList()) {
        if (!screens.any((d) => !d.main && child.app == 'desktop:${d.id}')) _endEmbedded(child.key, quiet: true);
      }
      final hinted = _hintedScreens.putIfAbsent(r.id, () => {});
      hinted.removeWhere((id) => !ids.contains(id));
      if (before != null) {
        final oldIds = before.map((d) => d.id).toSet();
        for (final d in screens) {
          if (!oldIds.contains(d.id) && hinted.add(d.id)) hint = screenAddedHint;
        }
      }
      _desktopDisplays[r.id] = screens;
      _remap();
      notifyListeners();
    } catch (_) {
      // A failed probe must not look like all displays were unplugged. Retry on the next tick.
    } finally {
      if (identical(_displayRequests[r], request)) _displayRequests.remove(r);
    }
  }

  // ---- the desktop follows the screen (spec 2026-12-08 login window §4) ----

  /// How long a session that follows the screen waits for its first picture before the owner's own desktop is shown.
  static const screenWait = Duration(seconds: 5);

  /// The owner's short name per device, from the last `screen` that had the owner on it.
  final Map<String, String> _screenOwners = {};
  final Map<SessionRecord, Timer> _screenWaits = {};

  /// Records whose [screenWait] ran out while their open was still on its way: the answer gets a short grace.
  final Set<SessionRecord> _screenLate = {};

  /// How long after a screen change a following session that closes counts as moved by it.
  static const screenMovedWithin = Duration(seconds: 2);

  /// Per device: who was last seen on its screen ([ScreenInfo.key]) and when that last changed.
  final Map<String, ({String key, DateTime? at})> _screenSeen = {};

  /// Whether device [id]'s `list_apps` said its desktop follows its screen.
  bool followsScreen(String id) => probes[id]?.apps?.followsScreen == true;

  /// What is on the screen of [id]; null for a device that does not follow it, or before it said.
  ScreenInfo? screenOf(String id) => followsScreen(id) ? hub?.screens[id] : null;

  /// The owner of [id]'s Mac as the screen last showed them; 「机主」 until it has.
  String screenOwner(String id) => _screenOwners[id] ?? uiMNow.msDeviceOwner;

  /// [r] is the desktop of a device that follows its screen.
  bool _following(SessionRecord r) => r.app == 'desktop:' && followsScreen(r.id);

  /// What a following session of [id] opens on: who is on the screen; null while that is unclear, or while the system
  /// component is missing (the device gives the owner's own desktop then, whoever is on the screen).
  String? _followKey(String id) {
    final s = screenOf(id);
    return s == null || s.label == null || !s.installed ? null : s.key;
  }

  /// Notes who is on each screen now, and when that changed.
  void _noteScreens() {
    final now = DateTime.now();
    for (final e in hub!.screens.entries) {
      final was = _screenSeen[e.key];
      if (was == null) {
        _screenSeen[e.key] = (key: e.value.key, at: null);
      } else if (was.key != e.value.key) {
        _screenSeen[e.key] = (key: e.value.key, at: now);
      }
    }
    _screenSeen.removeWhere((id, _) => !hub!.screens.containsKey(id));
  }

  /// The following session [r] closed with [raw] because the screen moved under it: the device said so, or it closed
  /// within [screenMovedWithin] of a change (the device ends them right after telling), or the screen is no longer
  /// the one it was opened on.
  bool _movedUnder(SessionRecord r, String raw) {
    if (raw.contains('screen changed')) return true;
    if (hub == null) return false;
    _noteScreens();
    final at = _screenSeen[r.id]?.at;
    if (at != null && DateTime.now().difference(at) <= screenMovedWithin) return true;
    final now = _followKey(r.id);
    return r.screenKey != null && now != null && now != r.screenKey;
  }

  /// 「登录窗口」 in the session menu: the owner is on the screen of a device that follows it, with the system
  /// component there to show the login window.
  bool canLoginWindow(String id) {
    final s = screenOf(id);
    return s != null && s.own && s.installed;
  }

  /// The line over [r]'s picture: what is on the screen, and the way to the other view; null when [r] is not a
  /// following desktop or the screen is not known.
  ScreenLine? screenLine(SessionRecord? r) {
    if (r == null || !_following(r)) return null;
    final s = screenOf(r.id), label = s?.label;
    if (s == null || label == null) return null;
    // Without the system component the device shows the owner's own desktop anyway: there is no other view.
    final action = s.own || !s.installed ? null : (r.own ? uiMNow.msSeeScreen : uiMNow.msSeeDesktopOf(screenOwner(r.id)));
    final onAction = action == null ? null : () => unawaited(_reopen(r, own: !r.own));
    if (!s.installed && !s.own) {
      return ScreenLine(uiMNow.msScreenNeedsComponent(label), command: 'sudo rapp screen install', action: action, onAction: onAction);
    }
    return ScreenLine(uiMNow.msScreenIs(label), action: action, onAction: onAction);
  }

  /// 「进入」 of the login window's confirm: hands the Mac's screen to the login window. The picture follows with the
  /// next `screen` event, not with this answer.
  Future<void> handOver(String id) async {
    if (!hubUsable) return;
    try {
      await hub!.handOver(id);
    } catch (e) {
      if (_disposed) return;
      hint = '$e'.contains('not installed') ? uiMNow.msNeedScreenInstall : uiMNow.msLoginWindowFailed(disconnectWord('$e'));
      notifyListeners();
    }
  }

  /// Opens [r]'s session again, [own] the owner's own desktop or what is on the screen, with no 断开 shown: its old
  /// picture stays until the new one is there. [why] is the hint to say.
  Future<void> _reopen(SessionRecord r, {required bool own, String? why}) async {
    if (!hubUsable || r.ending || r.userDisconnect || _records[r.key] != r) return;
    final sid = r.sid;
    if (r.phase == Phase.live && sid != null) {
      _quiet.add(sid);
      hub!.close(sid);
    } else if (r.phase != Phase.connecting || sid != null) {
      return;
    }
    r.own = own;
    _disconnect(r, 'screen changed', retry: false, reopening: true);
    if (why != null) hint = why;
    notifyListeners();
    await reconnect(r.key, auto: true);
  }

  /// A following session that has no picture: the owner's own desktop instead, and why. [error]: the open's failure;
  /// a screen host that may not record the screen says the account must allow it once.
  void _noScreenPicture(SessionRecord r, {String? error}) {
    final noRecording = error != null &&
        ((missingFromError(error)?.contains(Permission.screenRecording) ?? false) || error.contains(Permission.screenRecording.hostName));
    final s = screenOf(r.id);
    final String why;
    if (!noRecording) {
      why = uiMNow.msNoPicture(screenOwner(r.id));
    } else if (s?.who == 'loginwindow') {
      why = uiMNow.msLoginWindowNoRecord;
    } else {
      why = uiMNow.msAccountNoRecord(s?.label ?? uiMNow.msAnotherAccount);
    }
    unawaited(_reopen(r, own: true, why: why));
  }

  /// How long a following session whose open answered after [screenWait] still waits for its first picture.
  static const screenLateGrace = Duration(seconds: 1);

  /// Starts [screenWait] as [r]'s open is sent: only while somebody else is on the screen and the system component can
  /// show it (the owner's own picture is what a plain open shows).
  void _armScreenWait(SessionRecord r) {
    _screenWaits.remove(r)?.cancel();
    _screenLate.remove(r);
    if (!_following(r) || r.own || screenOf(r.id)?.own != false || _followKey(r.id) == null) return;
    _screenWaits[r] = Timer(screenWait, () => _screenWaitOver(r));
  }

  /// [r]'s open answered: a wait that ran out meanwhile gives its picture [screenLateGrace] more.
  void _screenOpened(SessionRecord r) {
    if (!_screenLate.remove(r)) return;
    _screenWaits.remove(r)?.cancel();
    _screenWaits[r] = Timer(screenLateGrace, () => _screenWaitOver(r));
  }

  void _screenWaitOver(SessionRecord r) {
    _screenWaits.remove(r);
    if (_disposed || _records[r.key] != r || r.ending || r.own || r.userDisconnect) return;
    if (r.phase == Phase.connecting) {
      _screenLate.add(r); // the open's own answer decides: a failure falls back by itself
      return;
    }
    final sid = r.sid;
    if (r.phase != Phase.live || sid == null || remote[sid]?.sawFrame == true) return;
    _noScreenPicture(r);
  }

  /// The hub's `screen` events: the owner's name is kept; a following session opened for another screen opens again,
  /// and one that went down (waiting to retry) because the screen moved opens at once. One that was opened before the
  /// first event takes the screen it says. One that was asked for the owner's own is not touched. One opened before the
  /// device said it follows its screen got the owner's own desktop: it opens again following, once somebody else is on
  /// the screen.
  void _trackScreens() {
    final h = hub!;
    _noteScreens();
    for (final e in h.screens.entries.toList()) {
      final s = e.value;
      final owner = s.owner ?? (s.own ? s.name : null); // an older service names the owner only when they are on the screen
      if (owner != null) _screenOwners[e.key] = owner;
      final r = _records['${e.key}/desktop:'];
      final key = _followKey(e.key);
      if (!embeds || r == null || key == null || !_following(r) || r.own || r.ending || r.userDisconnect) continue;
      if (deviceFolded(e.key)) continue; // left alone (SF-261212-11)
      if (r.phase == Phase.disconnected && r.retry != null && r.screenKey != key) {
        r.screenKey = key;
        unawaited(reconnect(r.key));
        continue;
      }
      if (r.phase != Phase.live) continue;
      if (!r.askedFollow) {
        if (screenOf(e.key)?.own == false) unawaited(_reopen(r, own: false));
        continue;
      }
      if (r.screenKey == null) {
        r.screenKey = key; // opened before the device said who is on its screen
      } else if (r.screenKey != key) {
        unawaited(_reopen(r, own: false));
      }
    }
  }

  // ---- devices ----
  /// Devices that [_readMissingApps] is asking.
  final Set<String> _appsAsked = {};

  /// Asks a device that is online and never said what it can do: its first probe failed, on a weak link say, and
  /// without its capabilities a phone card has no reply buttons. A failure leaves the lamp to presence, whose next
  /// round asks again.
  /// [refresh]: a device that is back asks again even when it said before: the hub learns `follows_screen` only from
  /// an apps reply, and the device may have been updated while it was away.
  void _readMissingApps(String id, {bool refresh = false}) {
    if (deviceFolded(id) || (probes[id]?.apps != null && !refresh) || !hubUsable || !_appsAsked.add(id)) return;
    hub!.apps(id).then((apps) {
      final p = probes[id];
      if (_disposed || p == null || deviceFolded(id)) return;
      for (final a in apps.apps) {
        _appNames['$id/${a.app}'] = a.name;
      }
      if (refresh) {
        p.apps = apps;
      } else {
        p.apps ??= apps;
      }
      if (followsScreen(id) && hub != null) _trackScreens();
      _remap();
      _openCells();
      notifyListeners();
    }, onError: (_) {}).whenComplete(() => _appsAsked.remove(id));
  }

  /// Reads device [id]; [fresh]: over a new connection ([reconnectDevice]).
  /// Not a folded device (SF-261212-11): it is read once it is opened again ([reconnectDevice]).
  Future<void> probe(String id, {bool fresh = false}) async {
    if (!hubUsable || deviceFolded(id)) return;
    probes[id] = DeviceProbe(Lamp.connecting, lampWord(Lamp.connecting),
        apps: probes[id]?.apps);
    notifyListeners();
    try {
      final apps = await hub!.apps(id, fresh: fresh);
      if (deviceFolded(id)) return; // folded while it was asked: forgotten with the rest
      _takeApps(id, apps);
    } catch (e) {
      if (deviceFolded(id)) return;
      _setOnline(id, false, error: '$e');
    }
    _remap();
    _openCells();
    notifyListeners();
  }

  /// Device [id] answered what it can do: it is online, its apps are named, its terminals asked for.
  void _takeApps(String id, AppList apps) {
    for (final a in apps.apps) {
      _appNames['$id/${a.app}'] = a.name;
    }
    _setOnline(id, true, apps: apps);
    unawaited(hub!.terms(id).then((_) {}, onError: (_) {}));
    if (apps.followsScreen && hub != null) _trackScreens(); // it may follow its screen now: a desktop opened before moves
  }

  /// 「重连」 in a device column's 「⋯」: connects to [id] anew and reads all it says of itself again. Its live sessions go
  /// on as they are; those the network took down open again (not one the user closed or another device took over).
  /// The hint says how it went. One at a time per device.
  /// A folded device is opened by it (SF-261212-11: opening one on 全景 is this same action): the sessions the fold
  /// closed open again, and wait for the device like dropped ones when it is not there.
  Future<void> reconnectDevice(String id) async {
    final opened = _unfold(id);
    if (!hubUsable || probes[id]?.lamp == Lamp.connecting) return;
    final name = deviceName(id);
    hint = uiMNow.msReconnecting(name);
    await probe(id, fresh: true);
    if (_disposed || deviceFolded(id)) return;
    final p = probes[id];
    if (p?.lamp != Lamp.active) {
      if (opened) {
        _retryNow([
          for (final r in _records.values)
            if (r.id == id && r.phase == Phase.disconnected && r.reason == deviceFoldedReason) r,
        ]);
      }
      hint = uiMNow.msReconnectFailed(name, disconnectWord(p?.error));
      notifyListeners();
      return;
    }
    if (installedApps.containsKey(id)) {
      _installedAt.remove(id);
      loadInstalled(id);
    }
    final down = [
      for (final r in _records.values)
        if (r.id == id && r.phase == Phase.disconnected && !r.userDisconnect && autoReconnects(r.reason)) r,
    ];
    _retryNow(down);
    final path = pathLabels[p?.apps?.path];
    hint = path == null ? uiMNow.msReconnected(name) : uiMNow.msReconnectedVia(name, path);
    notifyListeners();
  }

  /// 「输入密码」 for [id]: logs in with [password], reconnects every session on it that dropped for its password
  /// (whichever 「输入密码」 was tapped), then reads the device again as 「查看」 does. A refusal is thrown for the
  /// dialog to show.
  Future<void> loginDevice(String id, String password) async {
    if (!hubUsable) throw HubException(hubProblem ?? 'rapp-hub exited');
    _unfold(id); // the user is at it: no longer left alone
    await hub!.loginHost(id, password);
    for (final r in _records.values.toList()) {
      if (r.id == id && r.phase == Phase.disconnected && needsPassword(r.reason)) unawaited(reconnect(r.key));
    }
    await probe(id);
  }

  /// Loads the saved devices from the hub, then probes each one.
  Future<void> refreshDevices() async {
    final revoked = readSecRevoked();
    if (!hubUsable) return revoked;
    try {
      await hub!.refreshHosts();
    } catch (e) {
      hint = disconnectWord('$e');
    }
    _remap();
    notifyListeners();
    probeAll();
    await revoked;
  }

  /// The fingerprints the relay revoked, as this computer's service last said (`sec_status`'s `revoked`), lower case;
  /// empty on a phone.
  Set<String> secRevoked = const {};

  /// Keeps [fps] as [secRevoked].
  void noteSecRevoked(Iterable<String> fps) {
    final next = {for (final f in fps) f.toLowerCase()};
    if (next.length == secRevoked.length && next.containsAll(secRevoked)) return;
    secRevoked = next;
    if (!_disposed) notifyListeners();
  }

  /// Reads [secRevoked] from this computer's service; a phone, or a service that does not answer, leaves it.
  Future<void> readSecRevoked() async {
    final m = monitor;
    if (m == null || !caps.hasService) return;
    try {
      noteSecRevoked((await m.secStatus()).revoked);
    } catch (_) {}
  }

  /// Device [id] is revoked on the relay: the hub says so, or its fingerprint is on [secRevoked].
  bool deviceRevoked(String id) {
    final h = hub?.hosts.where((h) => h.id == id).firstOrNull;
    if (h == null) return false;
    return h.revoked || (h.fp != null && secRevoked.contains(h.fp!.toLowerCase()));
  }

  /// After 吊销这台 here: the relay's list and the hosts again (the hub does not send the hosts on a new list).
  Future<void> afterRevoke() => refreshDevices();

  void probeAll() {
    for (final h in hub?.hosts ?? const <HubHost>[]) {
      if (probes[h.id]?.lamp == Lamp.connecting) continue;
      probe(h.id);
    }
  }

  void selectDevice(String? id) {
    deviceTab = id;
    notifyListeners();
  }

  Future<void> removeDevice(String id) async {
    if (!hubUsable) return;
    try {
      await hub!.removeHost(id);
      _unfold(id); // added again, it starts open
      probes.remove(id);
      _seenOnline.remove(id);
      _offlineSince.remove(id);
      _forgetHostConfig(id);
      installedApps.remove(id);
      _installedAt.remove(id);
      if (deviceTab == id) deviceTab = null;
      if (workspace.favorites.any((f) => f.device == id)) {
        workspace.favorites.removeWhere((f) => f.device == id);
        _saveWorkspace();
      }
      try {
        appOpens.forget(id);
      } on FileSystemException catch (e) {
        hint = uiMNow.msPrefsNotSaved(_fsReason(e));
      }
    } catch (e) {
      hint = disconnectWord('$e');
    }
    _remap();
    notifyListeners();
  }

  /// Remote devices whose last probe found them up.
  int get remoteOnline => probes.values.where((p) => p.lamp == Lamp.active).length;

  /// Devices online, 本机 included: this rApp runs on it, so it is always up.
  int get onlineDevices => 1 + remoteOnline;

  /// Every device, 本机 and the added ones: as many as the overview's device wall has columns.
  int get deviceCount => 1 + (hub?.hosts.length ?? 0);

  /// This machine has a relay set (from the service status): hosts go by bare ID and may be forced onto it.
  bool get relaySet => _relaySet;
  bool _relaySet = false;

  void setRelaySet(bool v) {
    if (v == _relaySet) return;
    _relaySet = v;
    _feedServices();
    notifyListeners();
  }

  /// The computer's first-run card (first-run spec 5.4): its steps, and the two marks it keeps in [prefs].
  late final FirstRun firstRun = FirstRun(prefs: prefs, write: _writePrefs, permissions: localOs == DeviceOs.macos);

  /// The first-run card is up on this computer's overview.
  bool get firstRunCard => caps.hasService && monitor != null && firstRun.showCard;

  /// 收起 on the first-run card: it never comes back.
  void hideFirstRun() {
    firstRun.hide();
    notifyListeners();
  }

  /// Feeds [firstRun] what the hub and this computer's service now say; whether the card's look changed.
  bool _trackFirstRun() {
    final m = monitor;
    if (!caps.hasService || m == null) return false;
    final h = hub;
    return firstRun.update(
        hostsKnown: h?.hostsKnown ?? false, hosts: h?.hosts.length ?? 0, status: m.status, localTerms: m.localTerms);
  }

  /// The app runs its own hub and it has said it holds no devices: the 还没有设备 card (LAN first launch).
  bool get noDevicesYet => caps.hubInProcess && (hub?.hostsKnown ?? false) && hub!.hosts.isEmpty;

  /// Whether the hub's first device list this run was empty (null before it came): only a phone that started with no
  /// device can add its first one. One that had a device, removed it and added another is not new.
  bool? _startedEmpty;

  /// 开第一个终端 (first-run spec 5.2): the phone went from no device to one → waiting for the first terminal; any
  /// other count while waiting (a second device, the only one removed) → done. A phone that had its device before
  /// this run never waits.
  void _trackFirstDevice() {
    final h = hub;
    if (!caps.hubInProcess || h == null || !h.hostsKnown) return;
    final n = h.hosts.length;
    final was = prefs.firstTerm;
    _startedEmpty ??= n == 0;
    if (was == FirstTerm.pending && n != 1) prefs.firstTerm = FirstTerm.done;
    if (was == FirstTerm.none && _startedEmpty! && n == 1) prefs.firstTerm = FirstTerm.pending;
    if (prefs.firstTerm != was) _writePrefs();
  }

  /// A text terminal was opened: 开第一个终端 is never shown again.
  void _firstTermDone() {
    if (prefs.firstTerm != FirstTerm.pending) return;
    prefs.firstTerm = FirstTerm.done;
    _writePrefs();
  }

  /// The small words of 开第一个终端 under [device] (first-run spec 5.2), or null when it is not shown: only while
  /// waiting for the first terminal and [device] is the phone's only one. 开在这台电脑的主目录 only when its list says
  /// it has no live terminal and no saved one (a new one starts beside the live one typed in last, else in the newest
  /// saved one's directory); before the list comes, the plain words.
  String? firstTermLine(String device) {
    final h = hub;
    if (!caps.hubInProcess || h == null || prefs.firstTerm != FirstTerm.pending) return null;
    if (h.hosts.length != 1 || h.hosts.single.id != device) return null;
    final list = h.termLists[device];
    final home = list != null &&
        list.error == null &&
        !list.off &&
        !list.terms.any((r) => !r.dead) &&
        savedTerms(device).isEmpty;
    return home ? uiMNow.msOpenAtHome : uiMNow.msOpenTermHere;
  }

  /// 看演示 on the 还没有设备 card (`main_mobile.dart` sets it); null where there is none.
  VoidCallback? openDemo;

  /// The scanner behind 扫码添加 on the 还没有设备 card; tests put a fake one here.
  QrScanner scanQr = scanConnectQr;

  /// 添加设备 was tapped somewhere else (the 还没有设备 card): the device list opens with its add form.
  bool get addDeviceAsked => _addDeviceAsked;
  bool _addDeviceAsked = false;

  void askAddDevice() {
    _addDeviceAsked = true;
    notifyListeners();
  }

  /// Read once by the device list that opens the form; no notify, so it may be read while building.
  bool takeAddDeviceAsk() {
    final a = _addDeviceAsked;
    _addDeviceAsked = false;
    return a;
  }

  /// The path of [id]'s link: the hub's latest word, else what the last probe said.
  String? pathOf(String id) => hub?.hostPaths[id] ?? probes[id]?.apps?.path;

  bool forcedRelay(String id) => hub?.hosts.any((h) => h.id == id && h.forcedRelay) ?? false;

  /// Turns 「不锁屏」 on or off: this machine when [id] is null, else that device. A refusal or failure is thrown.
  Future<void> setNoLock(String? id, bool on) async {
    if (id == null) {
      await monitor!.setNoLock(on);
    } else {
      await hub!.noLock(id, on: on);
    }
  }

  /// Forces [id] onto the relay, or back to automatic. A failure goes to the hint.
  Future<void> setRoute(String id, bool forced) async {
    if (!hubUsable) return;
    try {
      await hub!.setRoute(id, forced ? 'relay' : 'auto');
    } catch (e) {
      hint = disconnectWord('$e');
    }
    notifyListeners();
  }

  // ---- prefs ----
  void setTheme(RappTheme t) {
    prefs.theme = t;
    _save();
  }

  /// 设置 › 语言 (i18n spec §3): a language, kept from now on whatever the system says; null goes back to the system's.
  void setLanguage(AppLanguage? l) {
    prefs.language = l;
    noteLanguage(l);
    _save();
  }

  /// 画布的外观 (U22): every canvas's look, saved. [_save] tells the listeners: every canvas page that is up hears it and
  /// gives its page the new colours.
  void setCanvasLook(CanvasLook l) {
    prefs.canvasLook = l;
    _save();
  }

  /// 设备在前 / 项目在前: the tab order and the overview's rows. The current grouping stays; the
  /// preference only decides the default at startup (§8).
  void setFirst(FirstLayer f) {
    prefs.first = f;
    _save();
  }

  void setStartFullscreen(bool v) {
    prefs.startFullscreen = v;
    _save();
  }

  /// 「网络差时自动省流量」: saved, and every live session told at once.
  void setAutoSaveTraffic(bool v) {
    prefs.autoSaveTraffic = v;
    _applyFps();
    _save();
  }

  /// 「超过多大先问」: saved; a tap on a file reads it.
  void setAskOverMb(int v) {
    prefs.askOverMb = v;
    _save();
  }

  /// The side panel's 全局设置 folded or open: saved.
  void setSettingsFolded(bool v) {
    prefs.settingsFolded = v;
    _save();
  }

  /// 「记下写作面板发出去的话」: saved.
  void setInputHistory(bool v) {
    prefs.inputHistory = v;
    _save();
    notifyListeners();
  }

  /// 「打开写作版时切到中文，回到画面时切回英文」: saved; [imeIntent] reads it at each switch.
  void setImeIntent(bool v) {
    prefs.imeIntent = v;
    _save();
  }

  /// 「实体键盘用内置输入法」 (iOS): saved; the built-in input method follows (`RimeGlue` listens here).
  void setRimeEnabled(bool v) {
    prefs.rimeEnabled = v;
    _save();
  }

  /// 词库 (iOS): `'bundled'` or `'user'`; saved, and followed like [setRimeEnabled].
  void setRimeDictionary(String d) {
    prefs.rimeDictionary = d;
    _save();
  }

  /// The writing panel's zoom step (0 is the default), for every panel. Its own notifier: the panel follows
  /// it without rebuilding on every other change here.
  late final ValueNotifier<int> composerZoom = ValueNotifier(prefs.composerZoom.clamp(0, composerZoomMax));

  /// The writing panel's size factor (1.0 is the default and the smallest).
  double get composerScale => composerZoomScales[composerZoom.value];

  /// The 「大小」 slider: step [z]; saved.
  void setComposerZoom(int z) {
    z = z.clamp(0, composerZoomMax);
    if (z == composerZoom.value) return;
    composerZoom.value = z;
    prefs.composerZoom = z;
    for (final rs in remote.values) { if (rs.detached) _syncHidden(rs); }
    _save();
  }

  /// The edge the iOS stage's button stack stands on. Its own notifier, like [composerZoom].
  late final ValueNotifier<StageSide> stageSide = ValueNotifier(prefs.stageButtonsSide);

  void setStageSide(StageSide s) {
    if (s == stageSide.value) return;
    stageSide.value = s;
    prefs.stageButtonsSide = s;
    _save();
  }

  /// ⌘= / ⌘- / ⌘0 (Ctrl elsewhere) in the panel.
  void zoomKey(ZoomKey k) => setComposerZoom(switch (k) {
        ZoomKey.bigger => composerZoom.value + 1,
        ZoomKey.smaller => composerZoom.value - 1,
        ZoomKey.reset => 0,
      });

  /// 按键区's ⋯: the second row open or closed; saved. Closing it (⋯ or the 更多按键 switch) lets go of every lit
  /// ⌃ ⌘ (the app's, whose ups go to A, and each terminal's): a key out of sight must not stay down.
  void setKeyBarMore(bool v) {
    if (!v) {
      appLatch.releaseAll();
      for (final rs in remote.values) {
        rs.keyLatch.releaseAll();
      }
    }
    prefs.keyBarMore = v;
    _save();
  }

  /// 打字后自动收起: the pref, or on everywhere but iOS when unset.
  bool get quickAutoHide => prefs.quickAutoHide ?? !touchPlatform(defaultTargetPlatform);

  void setQuickAutoHide(bool v) {
    prefs.quickAutoHide = v;
    _save();
    notifyListeners();
  }

  /// 快捷区 folded or shown for the terminal kind ([term]) or for other apps; saved.
  void setQuickHidden({required bool term, required bool hidden}) {
    if (term) {
      prefs.quickHiddenTerm = hidden;
    } else {
      prefs.quickHiddenApp = hidden;
    }
    _save();
    notifyListeners();
  }

  /// 显示常用语条: the 常用语 strip over the key bar on or off; saved.
  void setPhraseStrip(bool v) {
    prefs.phraseStrip = v;
    _save();
  }

  /// The whole strip list (commands and phrases) replaced; saved in quick.json.
  void setStripItems(List<StripItem> v) => quick.setPhrases(List.of(v));

  /// 加到常用语: [text] at the end unless a phrase already has it. False when it was there (or blank).
  bool addPhrase(String text) {
    if (text.trim().isEmpty || quick.phrases.whereType<Phrase>().any((p) => p.text == text)) return false;
    setStripItems([...quick.phrases, Phrase(text)]);
    return true;
  }

  void setKeyLayout(KeyLayout l) => quick.setLayout(l);

  /// [ref] (`p:<id>`) starred at the end, or unstarred.
  void toggleStar(String ref) => quick.toggleStar(ref);

  /// [ref] first among the stars.
  void starFirst(String ref) => quick.starFirst(ref);

  /// One more use of [ref] today (the first row's order).
  void recordUse(String ref) => quick.recordUse(ref);

  /// 「跟着我的窗口」: the host's terminal window follows this console on or off; saved.
  void setTermFit(bool v) {
    prefs.termFit = v;
    _save();
  }

  /// 「长语音先让 AI 整理」 on or off; saved.
  void setVoiceAiTidy(bool v) {
    prefs.voiceAiTidy = v;
    _save();
  }

  /// 恢复默认: forgets every per-app 整理用途 the user chose.
  void resetVoiceTidyModes() {
    if (prefs.voiceTidyMode.isEmpty) return;
    prefs.voiceTidyMode.clear();
    _save();
    notifyListeners();
  }

  /// 「AI 整理时先思考」 on or off; saved. The next tidy reads it.
  void setVoiceAiThink(bool v) {
    prefs.voiceAiThink = v;
    _save();
  }

  /// 豆包输入法's words for the remote (macOS); null elsewhere.
  final Dictation? dictation;
  bool _pasteAskTold = false;

  void _bindDictation() {
    final d = dictation;
    if (d == null) return;
    d
      ..target = _dictationTarget
      ..same = sameSession
      ..linkDown = linkDown
      ..onKept = ((sid, text) => voiceKeeper(sid)?.call(text))
      ..log = (line) {
        _log('rapp: dictation $line');
        syncLog('dictation', {'line': line});
      }
      // One key may start both (右 ⌥): 豆包 has it, or the words would go twice.
      ..onStart = (sid) {
        if (voice != null && voice!.phase != VoicePhase.idle) voiceKey(sid, VoiceKeyPhase.cancel);
        final c = remote[sid]?.composer;
        _dictationBar.started(sid, c != null && c.barShown ? c.changes : null);
      }
      ..onText = _dictated
      ..onPasteAccess = (denied) {
        if (!denied && _pasteAskTold) return;
        _pasteAskTold = true;
        hint = denied
            ? uiMNow.msDoubaoPasteDenied
            : uiMNow.msPasteAskTip;
        notifyListeners();
      }
      ..setEnabled(prefs.dictationDirect);
  }

  /// The session on the stage with the keys, a picture or a text terminal, where the writing panel is allowed; or the
  /// one whose inline bar has the caret (inline-ime §4.5).
  Object? _dictationTarget() {
    if (_appLocked) return null;
    final p = pictureFocused;
    final rs = p != null
        ? remote[p]
        : remote.values.where((r) => r.termFocused?.call() ?? false).firstOrNull ??
            remote.values.where((r) => r.composer.barShown && r.composer.editorFocused).firstOrNull;
    return rs == null || rs.detached || !rs.composerAllowed ? null : rs.sid;
  }

  /// 豆包's clipboard copy and the bar: the words it already typed there are not sent again.
  final _dictationBar = DictationIntoBar();

  /// At once and as 豆包 wrote it (no AI 整理, no fixing); Return follows the app's 「直接回车且隐藏」. With the bar up,
  /// into the bar instead, unless the input method already wrote them there (inline-ime §4.5).
  void _dictated(Object sid, String text) {
    final rs = remote[sid], p = portOf(sid);
    if (rs == null || p == null) return;
    final c = rs.composer;
    switch (_dictationBar.done(sid, barUp: c.barShown, changes: c.changes)) {
      case DictationWay.drop:
        dictation?.log('kept in the bar: the input method wrote it there');
        return;
      case DictationWay.intoBar:
        c.insert(text);
        return;
      case DictationWay.send:
        break;
    }
    final kept = sendVoice(state: this, session: rs, port: p, text: text);
    if (kept == null) return;
    hint = kept;
    notifyListeners();
  }

  /// 「豆包说完直接发到远端」 on or off; saved.
  void setDictationDirect(bool v) {
    prefs.dictationDirect = v;
    dictation?.setEnabled(v);
    _save();
  }

  /// 「打开方式」 of [device]'s 终端 entry (`text` or `pixels`); saved.
  void setTermOpen(String device, String mode) {
    prefs.termOpen[device] = mode;
    _save();
  }

  /// The 终端 app a new text terminal on [device] opens in; saved.
  void setTermApp(String device, String app) {
    prefs.termApp[device] = app;
    _save();
  }

  final _voiceKeys = StreamController<(Object, VoiceKeyPhase)>.broadcast();
  final _voiceEnds = StreamController<Object>.broadcast();

  /// The hotkey's phases on app pictures (macOS), for the stage's voice button to follow.
  Stream<(Object, VoiceKeyPhase)> get voiceKeys => _voiceKeys.stream;

  /// The sid whose 按住说话 button is held with the mouse, if any: its terminal stage swallows every key meanwhile,
  /// since the hold (not the pane) takes Esc, Tab and the letters (R19).
  Object? voiceMouseHold;

  void voiceKey(Object sid, VoiceKeyPhase p) {
    if (p == VoiceKeyPhase.start && (dictation?.recording ?? false)) {
      voiceEnd(sid); // 豆包 is listening to the same words
      return;
    }
    _voiceKeys.add((sid, p));
  }

  /// Voice input on terminal stages ended (the term gate listens); app pictures tell native instead.
  Stream<Object> get voiceEnds => _voiceEnds.stream;

  void voiceEnd(Object sid) {
    if (termPort?.owns(sid) == true) {
      _voiceEnds.add(sid);
    } else {
      portOf(sid)?.voiceEnd(sid);
    }
  }

  void setVoiceHotkey(VoiceHotkey h) {
    prefs.voiceHotkey = h;
    port?.setVoiceHotkey(h);
    _save(); // notifies
  }

  /// 写作面板快捷键: saved, and in force at once (the window, the editor, the picture's keys; macOS's runner too).
  void setComposerHotkey(ComposerHotkey h) {
    prefs.composerHotkey = h;
    composerHotkey = h;
    if (defaultTargetPlatform == TargetPlatform.macOS) port?.setComposerHotkey(h);
    _save(); // notifies
  }

  void voiceLanguageHintDone() {
    prefs.voiceLanguageHintShown = true;
    _save();
  }

  /// A touch [VoiceHold]'s first-use language hint: only where the engine brings its own
  /// ([VoiceInput.languageHint], Android); null elsewhere, so iOS's touch buttons stay without one.
  bool Function()? get touchLanguageHintDue =>
      voice?.languageHint == null ? null : () => !prefs.voiceLanguageHintShown;

  /// The LLM gateway (全局设置 → LLM 接入点), `local/llm.json`; reread by [relocate].
  LlmEndpoint llm;
  final LlmApi llmApi;

  /// Saves a changed endpoint; an unchanged one writes nothing.
  void setLlm(LlmEndpoint e) {
    if (_disposed || e == llm) return;
    llm = e;
    _forgetHotwords();
    try {
      e.save(data.localDir);
    } catch (x) {
      hint = uiMNow.msLlmNotSaved(_fsReason(x));
    }
    notifyListeners();
  }

  // The gateway's hotwords (GET /v1/hotwords) for the speech recogniser: asked for at start, on a new endpoint,
  // and at a recording once 10 minutes old. Never waited for: a recording takes the list as it is.
  static const _hotwordsAge = Duration(minutes: 10);
  List<String> _hotwords = const [];
  DateTime? _hotwordsAt;
  LlmEndpoint? _hotwordsAsking;

  /// The words the next recording should expect; asks the gateway again in the background when the list is old.
  List<String> voiceHotwords() {
    _refreshHotwords();
    _refreshRules();
    return _hotwords;
  }

  Future<void> _learnItems(List<LearnItem> items) async {
    final e = llm;
    final learned = <LearnItem>[];
    for (final item in items) {
      if (await llmApi.learn(e, item)) {
        learned.add(item);
      } else {
        _log('rapp: voice learn failed');
      }
    }
    if (learned.isEmpty || _disposed) return;
    if (e == llm) _learnRules(e, learned);
    _forgetHotwords();
  }

  /// What the gateway was taught; null when it cannot be asked.
  Future<List<LearnedEntry>?> voiceLearned() => llmApi.learned(llm);

  /// Takes one taught correction back; the hotwords are asked again after. True only when the gateway did.
  Future<bool> forgetLearned(String id) async {
    final ok = await llmApi.forget(llm, id);
    if (ok && !_disposed) _forgetHotwords();
    return ok;
  }

  void _forgetHotwords() {
    _hotwords = const [];
    _hotwordsAt = null;
    _refreshHotwords();
    _forgetRules();
  }

  // On-device voice fixing (spec D4, D7, D10, D18): the gateway's rules (GET /v1/vocabulary/rules), kept in
  // `local/voice-rules.json` and asked for at the hotwords' times. Only a 200 changes them; a 304 moves fetchedAt;
  // a failure keeps the copy. A copy of another endpoint is not used: no rules until this one answers.
  VoiceRules _voiceRules = VoiceRules.empty;
  List<FixRule>? _voiceRulesFrom; // what [_voiceRules] was compiled from
  VoiceRulesCopy? _rulesCopy;
  DateTime? _rulesAt;
  bool _rulesAsking = false, _rulesLoading = false;
  String? _rulesLoadDir;
  // Bumped when the rules asked for may be out of date (a new endpoint, a lesson, a forget): an answer to an
  // older ask is dropped and asked again.
  int _rulesGen = 0;

  /// The rules on-device fixing applies now; empty with no endpoint, or none from it yet.
  VoiceRules get voiceRules => _voiceRules;

  /// [text] through [voiceRules]; a password field (or a session that is gone) gets it back unchanged (D7).
  FixResult voiceFix(Object sid, String text) =>
      (remote[sid]?.secureFocus ?? true) ? FixResult(text, const []) : _voiceRules.fix(text);

  // What a sent edit teaches, offered in the session's tidy. Not from a password field; and a fix of the formal
  // vocabulary put back in [heard] is not offered to keep: that is changed in note.md (spec D9).
  void _offerEditLearns(Object sid, String heard, List<LearnItem> items) {
    if (remote[sid]?.secureFocus ?? true) return;
    final keep = [
      for (final i in items)
        if (i.action != LearnAction.preserve || !voiceRules.fromVocabulary(heard, i.observed)) i,
    ];
    if (keep.isNotEmpty) tidyOf(sid).offerLearn(keep);
  }

  /// One line for the log (counts and milliseconds only, never words: D20).
  void voiceLog(String line) => _log(line);

  // Reads the copy of the current data dir, then asks the gateway (with the copy's etag when it is this one's).
  void _loadRules() {
    final dir = data.localDir;
    _rulesLoadDir = dir;
    _rulesLoading = true;
    _rulesCopy = null;
    _rulesGen++;
    _useRules();
    VoiceRulesCopy.load(dir).then((c) {
      if (_disposed || _rulesLoadDir != dir) return;
      _rulesLoading = false;
      _rulesCopy ??= c; // a lesson learned meanwhile made one already
      _useRules();
      _refreshRules();
    });
  }

  void _useRules() {
    final c = _rulesCopy;
    final from = c != null && llm.configured && c.isFor(llm) ? c.rules : null;
    if (identical(from, _voiceRulesFrom)) return;
    _voiceRulesFrom = from;
    _voiceRules = from == null ? VoiceRules.empty : VoiceRules.compile(from);
  }

  void _keepRules(VoiceRulesCopy c) {
    _rulesCopy = c;
    _useRules();
    c.save(data.localDir).catchError((Object x) => _log('rapp: voice rules not saved: ${_fsReason(x)}'));
  }

  void _forgetRules() {
    _rulesAt = null;
    _rulesGen++;
    _useRules();
    _refreshRules();
  }

  void _refreshRules() {
    final e = llm;
    if (_disposed || !e.configured || _rulesAsking || _rulesLoading) return;
    final at = _rulesAt;
    if (at != null && _now().difference(at) < _hotwordsAge) return;
    unawaited(_askRules(e));
  }

  Future<void> _askRules(LlmEndpoint e) async {
    _rulesAsking = true;
    final gen = _rulesGen;
    final c = _rulesCopy;
    final mine = c != null && c.isFor(e) ? c : null;
    RulesReply? r;
    try {
      r = await llmApi.rules(e, etag: mine == null || mine.etag.isEmpty ? null : mine.etag);
    } catch (_) {
      r = null; // a fake's throw: rules never throws
    } finally {
      _rulesAsking = false;
    }
    if (_disposed) return;
    if (gen != _rulesGen) return _refreshRules();
    if (r == null) return; // asked again at the next recording
    final now = _now();
    if (r.unchanged) {
      if (mine == null) return;
      _rulesAt = now;
      _keepRules(VoiceRulesCopy(endpoint: mine.endpoint, fetchedAt: now, etag: mine.etag, rules: mine.rules));
      return;
    }
    _rulesAt = now;
    _keepRules(VoiceRulesCopy(endpoint: e.base!, fetchedAt: now, etag: r.etag, rules: r.rules));
    _log('rapp: voice rules ${r.rules.length}');
  }

  // What was just taught applies at once (D10): each lesson goes into the copy over the rule of the same observed,
  // as learned. The copy is then no longer the gateway's list, so its etag goes; the gateway is asked after.
  void _learnRules(LlmEndpoint e, List<LearnItem> items) {
    final c = _rulesCopy;
    final base = c != null && c.isFor(e) ? c : null;
    final keys = {for (final i in items) fixRuleKey(i.observed)};
    _keepRules(VoiceRulesCopy(
      endpoint: base?.endpoint ?? e.base!,
      fetchedAt: base?.fetchedAt ?? _now(),
      etag: '',
      rules: [
        for (final r in base?.rules ?? const <FixRule>[])
          if (!keys.contains(fixRuleKey(r.observed))) r,
        for (final i in items)
          i.action == LearnAction.replace
              ? FixRule.replace(i.observed, i.output!, FixSource.learned)
              : FixRule.preserve(i.observed, FixSource.learned),
      ],
    ));
  }

  void _refreshHotwords() {
    final e = llm;
    if (_disposed || !e.configured || _hotwordsAsking == e) return;
    final at = _hotwordsAt;
    if (at != null && _now().difference(at) < _hotwordsAge) return;
    _hotwordsAsking = e;
    llmApi.hotwords(e).then((w) {
      if (_hotwordsAsking == e) _hotwordsAsking = null;
      if (_disposed || e != llm) return;
      _hotwords = w;
      // An empty answer (a failure, an old gateway) is asked again at the next recording.
      _hotwordsAt = w.isEmpty ? null : _now();
    });
  }

  /// [prefs] changed outside a setter here (iOS 本机's 屏幕常亮): save them.
  void savePrefs() => _save();

  void _save() {
    _writePrefs();
    notifyListeners();
  }

  /// [_save] without telling the listeners.
  void _writePrefs() {
    try {
      final dir = data.prefsDir();
      if (dir != null) prefs.save(dir); // no device id yet: keep defaults, write nothing (R22)
    } catch (e) {
      hint = uiMNow.msPrefsNotSaved(_fsReason(e));
    }
  }

  String _fsReason(Object e) => e is FileSystemException ? (e.osError?.message ?? e.message) : "$e";

  // ---- favourites ----
  List<AppRef> get favorites => workspace.favorites;

  bool isFavorite(String device, String bundle) => workspace.favorites.any((f) => f.key == '$device/$bundle');

  /// Adds the app to the end of the favourites, or removes it. [name] is kept as shown now.
  void toggleFavorite(String device, String bundle, String name) {
    if (isDesktopScreen(bundle)) return;
    final key = '$device/$bundle';
    final i = workspace.favorites.indexWhere((f) => f.key == key);
    if (i >= 0) {
      workspace.favorites.removeAt(i);
    } else {
      workspace.favorites.add(AppRef(device, bundle, oneLine(name)));
    }
    _saveWorkspace();
  }

  /// The ★ split by the scope, in ★ order, open or not: what the overview's columns and the side panel's 常用 pin
  /// ([pinFavorites] lays each over the sessions, so an open one is its session's card in the ★'s place).
  ({List<AppRef> inside, List<AppRef> outside}) get scopeStars => splitByScope(workspace.favorites, (f) => f.key);

  /// Favourites with no session (pending, open or labelled) in [listed], in favourite order ([idleFavoritesOf]).
  List<AppRef> get idleFavorites => idleFavoritesOf(workspace.favorites, listed);

  // ---- projects ----
  List<Project> get projects => workspace.projects;

  Project? _project(String id) {
    // An id merged into another at a first join (sync spec §7.3) still finds its project: history keeps the old one.
    final to = workspaceDoc.book.alias[id];
    for (final p in workspace.projects) {
      if (p.id == id || p.id == to) return p;
    }
    return null;
  }

  /// Adds an empty project at the end; null (and nothing changes) when the name is empty.
  Project? createProject(String name) {
    final n = oneLine(name);
    if (n.isEmpty) return null;
    final p = Project(newProjectId(), n);
    workspace.projects.add(p);
    _saveWorkspace();
    return p;
  }

  /// An empty name keeps the old one.
  void renameProject(String id, String name) {
    final p = _project(id);
    final n = oneLine(name);
    if (p == null || n.isEmpty) return;
    p.name = n;
    _saveWorkspace();
  }

  /// The app an open session is, as a project member.
  static AppRef appRefOf(SessionEntry e) => AppRef(e.id, e.app, oneLine(e.appName));

  /// Whether there is anything open to save as a project.
  bool get canSaveOpenAsProject => _entries.isNotEmpty;

  /// Every open session becomes a member (list order, no notes), and it becomes the current
  /// project. Null, with nothing changed, for an empty name or when nothing is open.
  /// The stage stays on the current session.
  Project? saveOpenAsProject(String name) {
    final n = oneLine(name);
    if (_entries.isEmpty || n.isEmpty) return null;
    final p = Project(newProjectId(), n, [for (final e in _entries) Member(appRefOf(e))]);
    workspace.projects.add(p);
    _saveWorkspace();
    final k = currentKey;
    if (k != null && p.members.any((m) => m.key == k)) positions.of(p.id).last = k;
    switchProject(p.id);
    return p;
  }

  void togglePinned(String projectId) {
    final p = _project(projectId);
    if (p == null) return;
    p.pinned = !p.pinned;
    _saveWorkspace();
  }

  /// The projects device [id] is tagged with, in project order.
  List<String> projectsOfDevice(String id) => [for (final p in projects) if (p.devices.contains(id)) p.id];

  /// Device [id] is tagged with 自由区.
  bool deviceInFreeZone(String id) => workspace.freeZoneDevices.contains(id);


  /// 「自由区」 in a device's tick list: device [id] is tagged with 自由区 ([on]) or not.
  void setDeviceFreeZone(String id, bool on) {
    if (deviceInFreeZone(id) == on) return;
    on ? workspace.freeZoneDevices.add(id) : workspace.freeZoneDevices.remove(id);
    _saveWorkspace();
  }

  /// Device [id] is in 「所有项目」: its column stays on every scope's 全景.
  bool deviceEverywhere(String id) => workspace.everywhereDevices.contains(id);

  void setDeviceEverywhere(String id, bool on) {
    if (deviceEverywhere(id) == on) return;
    on ? workspace.everywhereDevices.add(id) : workspace.everywhereDevices.remove(id);
    _saveWorkspace();
  }

  /// Card [cardId] (a session key, or `layout:<id>`) is in 「所有项目」.
  bool isEverywhere(String cardId) {
    if (cardId.startsWith('layout:')) {
      final id = cardId.substring(7);
      return layoutsInOrder.any((l) => l.id == id && l.projects.contains(allProjectsTag));
    }
    return workspace.everywhere.any((a) => a.key == cardId);
  }

  /// Puts card [cardId] in 「所有项目」 ([on]) or takes it out; other tags stay. A session needs [app] (default: its open
  /// entry's) to be put in; without either nothing happens. No change, no save.
  void setEverywhere(String cardId, bool on, {AppRef? app}) {
    if (isEverywhere(cardId) == on) return;
    if (cardId.startsWith('layout:')) {
      final id = cardId.substring(7);
      final l = layoutsInOrder.where((l) => l.id == id).firstOrNull;
      if (l == null) return;
      final next = on ? [...l.projects, allProjectsTag] : [for (final p in l.projects) if (p != allProjectsTag) p];
      if (!_layout.setProjects(id, next)) return;
      notifyListeners();
      return;
    }
    if (on) {
      final e = entryOfKey(cardId);
      final ref = app ?? (e == null ? null : appRefOf(e));
      if (ref == null) return;
      workspace.everywhere.add(ref);
    } else {
      workspace.everywhere.removeWhere((a) => a.key == cardId);
    }
    _placedByHand(cardId);
    _saveWorkspace();
  }

  /// Tags device [deviceId] with project [projectId] ([on]) or takes the tag off.
  void tagDevice(String deviceId, String projectId, bool on) {
    final p = _project(projectId);
    if (p == null || p.devices.contains(deviceId) == on) return;
    on ? p.devices.add(deviceId) : p.devices.remove(deviceId);
    _saveWorkspace();
  }

  /// Device [id]'s column stays on the current project's (or 自由区's) 全景 though none of its sessions are in it.
  bool deviceInScope(String id) {
    if (deviceEverywhere(id)) return true;
    if (scope.kind == ScopeKind.freeZone) return deviceInFreeZone(id);
    final pid = scope.projectId;
    return pid != null && (_project(pid)?.devices.contains(id) ?? false);
  }

  static const undoFor = Duration(seconds: 5);
  Timer? _undoTimer;
  ({Project project, int index, ProjectPosition? position})? _undo;

  /// The deleted project's name while it can still be undone; null otherwise.
  String? get undoableDelete => _undo?.project.name;

  /// Ends no session. The project can be brought back for [undoFor].
  void deleteProject(String id) {
    final i = workspace.projects.indexWhere((p) => p.id == id);
    if (i >= 0) {
      _undo = (project: workspace.projects[i], index: i, position: positions.byProject[id]);
      _undoTimer?.cancel();
      _undoTimer = Timer(undoFor, () {
        _undoTimer = null;
        _undo = null;
        notifyListeners();
      });
    }
    workspace.projects.removeWhere((p) => p.id == id);
    final wasCurrent = currentProject == id;
    if (wasCurrent) _setCue('');
    if (previousProject == id) previousProject = null;
    // No project left: everything is 自由区, so there is nothing to narrow to.
    _setScope(wasCurrent ? null : currentProject, freeZone && workspace.projects.isNotEmpty);
    if (positions.byProject.remove(id) != null) _savePositions();
    _saveWorkspace();
  }

  /// Puts the last deleted project back where it was (members, notes, pin, where it was left); its
  /// current/previous status is not restored.
  void undoDelete() {
    final u = _undo;
    if (u == null) return;
    _undoTimer?.cancel();
    _undoTimer = null;
    _undo = null;
    workspace.projects.insert(math.min(u.index, workspace.projects.length), u.project);
    if (u.position != null) {
      positions.byProject[u.project.id] = u.position!;
      _savePositions();
    }
    _saveWorkspace();
  }

  /// The projects part of a session card's menu: [key]'s session ([app]) joins project [projectId] ([on]) or leaves it.
  void tagSession(String key, AppRef app, String projectId, bool on) =>
      on ? addMember(projectId, app) : removeMember(projectId, key);

/// 「自由区」 in a session card's tick list: [key]'s session is in 自由区 beside its projects ([on]) or only in them.
  /// In no project it is in 自由区 anyway: nothing to change.
  void setSessionFreeZone(String key, bool on) {
    // One the rule left out is in 自由区 once a person ticks it (SF-261217-04).
    var changed = on && _placedByHand(key);
    for (final p in workspace.projects) {
      for (final m in p.members) {
        if (m.key == key && m.free != on) {
          m.free = on;
          changed = true;
        }
      }
    }
    if (changed) _saveWorkspace();
  }

  /// Its session is in 自由区 beside its projects.
  bool _alsoFree(String key) => workspace.projects.any((p) => p.members.any((m) => m.key == key && m.free));

  /// 「新项目…」 in a card's tick list: a project named [name], the card (the session [sessionKey] / [app], layout
  /// [layoutId], or device [deviceId]) tagged with it; the scope stays. Its id; null (nothing changed) for an empty name.
  String? createAndTag(String name, {String? sessionKey, AppRef? app, String? layoutId, String? deviceId}) {
    final p = createProject(name);
    if (p == null) return null;
    if (deviceId != null) {
      tagDevice(deviceId, p.id, true);
    } else if (layoutId != null) {
      tagLayout(layoutId, p.id, true);
    } else if (sessionKey != null && app != null) {
      tagSession(sessionKey, app, p.id, true);
    }
    return p.id;
  }

  /// The line at the foot of the stage (「<名字> 已移出 <项目> · 撤销」), for [undoFor]; null when none shows. Its
  /// [undo] clears it.
  ({String text, VoidCallback undo})? get toast => _toast;
  ({String text, VoidCallback undo})? _toast;
  Timer? _toastTimer;

  /// One more for each toast shown: tells whose toast is up.
  int _toastSerial = 0;

  /// Shows [text] with 撤销 doing [undo], in place of any toast before it.
  void showToast(String text, VoidCallback undo) {
    _toastTimer?.cancel();
    _toastTimer = Timer(undoFor, _clearToast);
    _toastSerial++;
    _toast = (
      text: text,
      undo: () {
        _clearToast();
        undo();
      },
    );
    notifyListeners();
  }

  void _clearToast() {
    _toastTimer?.cancel();
    _toastTimer = null;
    if (_toast == null) return;
    _toast = null;
    if (!_disposed) notifyListeners();
  }

  /// False when the project already has this app on this device.
  bool addMember(String projectId, AppRef app) {
    final p = _project(projectId);
    if (p == null || p.members.any((m) => m.key == app.key)) return false;
    _placedByHand(app.key);
    p.members.add(Member(AppRef(app.device, app.bundle, oneLine(app.name)), '', _alsoFree(app.key)));
    _saveWorkspace();
    return true;
  }

  void removeMember(String projectId, String key) {
    final p = _project(projectId);
    if (p == null) return;
    _placedByHand(key);
    p.members.removeWhere((m) => m.key == key);
    _saveWorkspace();
  }

  /// [key]'s member of project [projectId] and its place there (for an undo to put back as it was); null when none.
  ({Member member, int index})? memberAt(String projectId, String key) {
    final ms = _project(projectId)?.members;
    final i = ms?.indexWhere((m) => m.key == key) ?? -1;
    return i < 0 ? null : (member: ms![i], index: i);
  }

  /// Puts [member] back into project [projectId] at [index] (or the end), its 备注 with it: the undo of a
  /// [removeMember]. Nothing when the project is gone or has the app already.
  void restoreMember(String projectId, Member member, int index) {
    final p = _project(projectId);
    if (p == null || p.members.any((m) => m.key == member.key)) return;
    p.members.insert(index.clamp(0, p.members.length), member);
    _saveWorkspace();
  }

  void setTask(String projectId, String key, String task) {
    final p = _project(projectId);
    if (p == null) return;
    for (final m in p.members) {
      if (m.key == key) m.task = oneLine(task);
    }
    _saveWorkspace();
  }

  // ---- current project (§6) ----
  final DateTime Function() _now;

  /// The state's clock (tests set it).
  DateTime now() => _now();

  // ---- layout (design §6.3–§6.5) ----

  late final LayoutControl _layout;

  /// The layouts (`panes.json`).
  PanesDoc get panes => _layout.panes;

  /// The layout on the stage; null: today's single stage.
  Layout? get loadedLayout => _layout.loaded;

  /// The focus cell of [loadedLayout]; [currentKey] is its session unless [peekKey] is set.
  int get focusCell => _layout.focus;

  /// The focus cell fills the stage.
  bool get layoutZoom => _layout.loaded != null && _layout.view.zoom;

  /// The session peeked at over the grid, in no cell (§6.5); null when none. While set it is [currentKey].
  String? get peekKey => _layout.peekKey;

  /// The keys in the cells of [loadedLayout].
  Set<String> get layoutKeys => _layout.keys;

  /// Every switch the user asks for goes here (§6.4): no layout, [key] becomes current; in a cell, that cell
  /// takes the focus; elsewhere, it is peeked at. No notify.
  void _route(String key) {
    final l = _layout.loaded;
    if (l == null) {
      currentKey = key;
      return;
    }
    final n = cellOfKey(l, key);
    if (n != null) {
      _focusCell(n);
      return;
    }
    _layout.peekKey = key;
    currentKey = key;
  }

  /// Cell [n] takes the focus and the peek ends. No notify.
  void _focusCell(int n) {
    if (!_layout.setFocus(n)) return;
    _layout.peekKey = null;
    currentKey = _layout.focusKey;
  }

  /// The current session ended (or its open failed). In a layout nothing jumps (Review Focus 1): a peek goes
  /// back to the focus cell, the focus cell keeps its ref and nothing is current. Without one, [next]. No notify.
  void _currentEnded(String? Function() next) {
    if (_layout.loaded == null) {
      currentKey = next();
    } else if (_layout.peekKey != null) {
      _endPeek();
    } else {
      currentKey = null;
    }
  }

  void _endPeek() {
    _layout.peekKey = null;
    currentKey = _layout.focusKey;
  }

  /// The cells' sessions the loaded layout still has to open (§6.3): what its cells held when it was loaded (or
  /// the app started with it), less what has since been seen open or been opened. A cell changed later, or a
  /// session that ends in a cell, is not opened by itself.
  final Set<String> _cellsToOpen = {};

  void _wantCells() => _cellsToOpen
    ..clear()
    ..addAll(_layout.keys);

  /// Opens [_cellsToOpen] on devices that are online, without selecting them (the focus stays put), each on the
  /// wait card. A session already open is only crossed off; an ended terminal keeps 「已结束 · 重开」, an offline
  /// device 「离线 · …」 (tried again when it comes back); a detached session is open, so it stays detached.
  /// No notify.
  void _openCells() {
    final l = _layout.loaded;
    if (l == null || _cellsToOpen.isEmpty) return;
    if (!hubUsable) return;
    final h = hub!;
    for (final c in cellsOf(l.root)) {
      final ref = c.ref;
      if (ref == null || !_cellsToOpen.contains(ref.key)) continue;
      if (entryOfKey(ref.key) != null) {
        _cellsToOpen.remove(ref.key);
        continue;
      }
      final id = ref.device, app = ref.bundle;
      if (app == termsEntry || isDesktopScreen(app)) {
        _cellsToOpen.remove(ref.key);
        continue;
      }
      if (deviceOffline(id) || probes[id]?.lamp != Lamp.active) continue;
      var name = ref.name.isNotEmpty ? ref.name : appName(id, app);
      if (isTermApp(app)) {
        final list = h.termLists[id];
        if (list == null) continue; // the list comes with the device's terms: wait for it
        final row = list.terms.where((r) => r.id == app).firstOrNull;
        if (row == null || row.dead) {
          _cellsToOpen.remove(ref.key);
          continue;
        }
        name = termDisplayName(row.shown, row.host);
      }
      _cellsToOpen.remove(ref.key);
      unawaited(waits.run(uiMNow.msOpening, () => _open(id, app, name, select: false, quiet: true), detail: deviceName(id)));
    }
  }

  /// The focus cell's session appeared while nothing is current (it had ended, or was still opening): it is
  /// current again. No peek is touched.
  void _adoptFocusKey() {
    if (currentKey != null || _layout.loaded == null || _layout.peekKey != null) return;
    final f = _layout.focusKey;
    if (f == null) return;
    if (_records.containsKey(f) || _entries.any((e) => e.key == f)) currentKey = f;
  }

  /// Writes the layout saves still waiting (quit: before the process ends).
  Future<void> flushLayout() => _layout.flush();

  /// Loads layout [id] and shows it: from 全景 too, and also when it is the one already loaded. The scope's layout
  /// from now on (§4.5).
  void loadLayout(String id) {
    if (!_load(id)) return;
    _noteLayout();
    _showStage();
    notifyListeners();
  }

  /// Loads layout [id] onto the stage, its focus cell's session current; false when there is none. No notify.
  bool _load(String id) {
    if (!_layout.load(id)) return false;
    // A detached member stays detached: its cell shows the placeholder (Review Focus 5).
    currentKey = _layout.focusKey;
    final keys = _layout.keys;
    _cellSizes.removeWhere((k, _) => !keys.contains(k)); // sizes of cells in another layout
    _wantCells();
    _openCells();
    return true;
  }

  /// 「不用布局」: back to the single stage on what is current, shown (from 全景 too).
  void unloadLayout() {
    if (_layout.loaded == null) return;
    _unload();
    _noteLayout();
    _showStage();
    notifyListeners();
  }

  /// No layout on the stage any more. No notify.
  void _unload() {
    _layout.unload();
    _cellsToOpen.clear();
    _cellSizes.clear();
  }

  /// A new layout from [p], loaded; what is on the stage goes into cell 1 (§6.8). Returns its id.
  String newLayout(LayoutPreset p) {
    final k = currentKey;
    final id = _layout.create(p, first: k == null ? null : _cellRef(k));
    // Made in project P: it is P's (scope spec §7, what is made takes the project it was made in).
    if (currentProject case final project?) tagLayout(id, project, true);
    loadLayout(id);
    if (k != null) _attachForCell(k);
    return id;
  }

  /// The layouts in the user's order (§6.10); any the order misses go last.
  List<Layout> get layoutsInOrder => _layout.ordered;

  /// [layoutsInOrder] tagged into the [scope] (scope spec §3.2: a layout's tags are its [Layout.projects]); a held
  /// one ([holdInScope]) stays where it was.
  List<Layout> get scopedLayouts => [for (final l in layoutsInOrder) if (_layoutInScope(l)) l];

  /// [layoutsInOrder] outside the [scope]: what 「其他」 holds with the sessions. Empty in 全部.
  List<Layout> get outsideLayouts => [for (final l in layoutsInOrder) if (!_layoutInScope(l)) l];

  bool _layoutInScope(Layout l) => _placed('layout:${l.id}', () => inScope(scope, l.projects, projects));

  /// Tags layout [layoutId] with project [projectId] ([on]) or takes the tag off: its [Layout.projects], saved and
  /// synced with its label. Nothing for a layout or (to add) a project that is not there.
  /// A tag added goes [at] that place among its tags (an undo puts it back where it was), else last.
  void tagLayout(String layoutId, String projectId, bool on, {int? at}) {
    final l = layoutsInOrder.where((l) => l.id == layoutId).firstOrNull;
    if (l == null) return;
    final has = l.projects.contains(projectId);
    if (on == has || (on && _project(projectId) == null)) return;
    var next = on
        ? ([...l.projects]..insert((at ?? l.projects.length).clamp(0, l.projects.length), projectId))
        : [for (final p in l.projects) if (p != projectId) p];
    // Off its last project it is in 自由区 anyway: the tag that kept it there beside them goes.
    if (!hasProject(next, projects)) next = [for (final p in next) if (p != freeZoneTag) p];
    if (!_layout.setProjects(layoutId, next)) return;
    notifyListeners();
  }

  /// 「自由区」 in a layout card's tick list: [layoutId] is in 自由区 beside its projects ([on]) or only in them. In no
  /// project it is in 自由区 anyway: nothing to change.
  void setLayoutFreeZone(String layoutId, bool on) {
    final l = layoutsInOrder.where((l) => l.id == layoutId).firstOrNull;
    if (l == null || !hasProject(l.projects, projects) || l.projects.contains(freeZoneTag) == on) return;
    final next = on ? [...l.projects, freeZoneTag] : [for (final p in l.projects) if (p != freeZoneTag) p];
    if (!_layout.setProjects(layoutId, next)) return;
    notifyListeners();
  }

  /// Layout [id] from 「其他」: the scope goes to its first project (none: 自由区), then it loads.
  void openLayoutOutside(String id) {
    final l = layoutsInOrder.where((l) => l.id == id).firstOrNull;
    if (l == null) return;
    if (inScope(scope, l.projects, projects)) {
      loadLayout(id);
      return;
    }
    // The scope change loads [id] itself, never the layout the new scope last had (whose cells would open).
    final to = scopeFor(l.projects, projects);
    if (to.kind == ScopeKind.project) {
      switchProject(to.projectId!, layout: id);
    } else {
      switchFreeZone(layout: id);
    }
  }

  /// The rule-made title (D22) of [l], the [index]-th layout in the order.
  String layoutAutoName(Layout l, int index) =>
      autoName(l, dirOf: (r) => projectsOf(r.key).firstOrNull?.name ?? '', index: index);

  /// [l]'s title: the one the user gave, else [layoutAutoName].
  String layoutName(Layout l, int index) => l.title.isNotEmpty ? l.title : layoutAutoName(l, index);

  /// 「改标题和备注」 on layout [id]; '' and '' is 「还原」 (back to the rule-made name).
  void renameLayout(String id, String title, String note) {
    if (!_layout.rename(id, title, note)) return;
    notifyListeners();
  }

  /// 「复制一份」: a copy right after layout [id], titled the name it shows plus 「 副本」, its cells holding the same
  /// sessions; not loaded. Returns the copy's id ('' when there is no such layout).
  String copyLayout(String id) {
    final ls = layoutsInOrder;
    final i = ls.indexWhere((l) => l.id == id);
    if (i < 0) return '';
    final c = _layout.copy(id, uiMNow.msLayoutCopy(layoutName(ls[i], i)))!;
    if (currentProject case final project?) tagLayout(c, project, true);
    notifyListeners();
    return c;
  }

  /// 「删除」: layout [id] is gone, here and (through `gone`) from every synced copy; when it was loaded, the stage
  /// is the single one again. Its sessions stay open.
  void deleteLayout(String id) {
    // Deleting from 全景 stays on 全景: only the stage under it changes.
    if (_layout.loaded?.id == id) _unload();
    if (!_layout.delete(id)) return;
    notifyListeners();
  }

  /// A card dragged in the layout area: layout [id] takes place [to] in the order.
  void moveLayout(String id, int to) {
    if (!_layout.move(id, to)) return;
    notifyListeners();
  }

  void focusCellN(int n) {
    if (_layout.loaded == null) return;
    _focusCell(n);
    notifyListeners();
  }

  void toggleLayoutZoom() {
    if (_layout.loaded == null) return;
    _layout.toggleZoom();
    notifyListeners();
  }

  /// 「回到布局」.
  void endPeek() {
    if (_layout.peekKey == null) return;
    _endPeek();
    notifyListeners();
  }

  /// Puts [key] in cell [n]; out of any other cell it was in. The current session placed takes the focus with
  /// it (a peek ends).
  void placeInCell(int n, String key) {
    final wasCurrent = key == currentKey;
    if (!_layout.place(n, _cellRef(key))) return;
    _attachForCell(key);
    if (wasCurrent) {
      _focusCell(n);
    } else if (_layout.peekKey == null) {
      currentKey = _layout.focusKey;
    }
    notifyListeners();
  }

  /// 「重开」 on cell [n], whose text terminal ended: a labelled one starts again as [openStandby] does (the label
  /// moves to the new terminal); any other opens beside its old id, so the device opens it where that one was (its
  /// home when it does not know). The new terminal takes the cell, then opens there with the focus: placed before
  /// it opens, it is never peeked at. If the user loaded another layout or changed that cell while it waited, it is
  /// only peeked at. A failure is the hint, as 新建 says it, and the cell keeps the old one. One at a time per
  /// ended terminal: a second press while it waits does nothing.
  Future<void> reopenCell(int n) async {
    final l = _layout.loaded;
    final ref = l == null ? null : cellOf(l, n)?.ref;
    if (l == null || ref == null || !isTermApp(ref.bundle) || recordFor(ref.key) != null || !hubUsable) return;
    if (!_reopening.add(ref.key)) return;
    final into = (layout: l.id, n: n, was: ref.key);
    try {
      final labelled = _stoppedLabelled(ref.key);
      if (labelled != null) return await openStandby(labelled, into: into);
      await _waitTerm(ref.device, uiMNow.msReopeningTerm, () => openText(ref.device, from: ref.bundle, into: into));
    } catch (e) {
      if (_disposed) return;
      hint = newTermWords(e);
      _showConsentPrompt(ref.device, e);
      notifyListeners();
    } finally {
      _reopening.remove(ref.key);
    }
  }

  /// The ended terminals (keys) a 「重开」 is waiting for.
  final Set<String> _reopening = {};

  /// Puts a reopened terminal (or a picked session that is opening) [key] into [s]'s cell, only while that layout is
  /// loaded and the cell still holds what it held when asked ([ReopenSlot.was]).
  void _placeReopened(ReopenSlot s, String key) {
    final l = _layout.loaded;
    if (l == null || l.id != s.layout || cellOf(l, s.n)?.ref?.key != s.was) return;
    _layout.place(s.n, _cellRef(key));
  }

  /// 「清空这格」: the cell is empty; its session stays open.
  void clearCell(int n) {
    if (!_layout.place(n, null)) return;
    if (_layout.peekKey == null) currentKey = _layout.focusKey;
    notifyListeners();
  }

  /// 「左右切开」/「上下切开」 on cell [n]: the new half takes the lowest free number, is empty and takes the focus.
  void splitCell(int n, SplitDir dir) {
    final m = _layout.split(n, dir);
    if (m == null) return;
    _focusCell(m);
    notifyListeners();
  }

  /// 「合并到旁边」: cell [n] and the cell beside it in the split become one, which keeps the lower number and its
  /// session (the other's stays open). The focus, when it was in either, goes there. A sibling that is itself split
  /// is not merged with.
  void mergeCell(int n) {
    final l = _layout.loaded;
    final sib = l == null ? null : siblingOf(l.root, n);
    if (sib is! Cell) return;
    final f = _layout.focus;
    if (!_layout.merge(n)) return;
    if (f == n || f == sib.n) _focusCell(math.min(n, sib.n));
    notifyListeners();
  }

  /// 「删掉这一格」 on cell [n]: what sat beside it (a cell or a split, its ratios as they were) takes its room; its
  /// session stays open, only out of the layout, and no other cell changes number. The focus, when it was there, goes
  /// to the lowest-numbered cell of what took the room (out of a zoom first). 「已删掉第 N 格 · 撤销」 brings it back
  /// for [undoFor], unless the layout changes again before that. Not with only one cell.
  void removeCell(int n) {
    final l = _layout.loaded;
    final sib = l == null ? null : siblingOf(l.root, n);
    if (l == null || sib == null) return;
    final wasFocus = _layout.focus == n;
    if (!_layout.remove(n)) return;
    if (wasFocus) {
      if (_layout.view.zoom) _layout.toggleZoom();
      _focusCell(cellsOf(sib).first.n);
    }
    showToast(uiMNow.msCellRemoved('$n'), _undoRemoveCell);
    _cellUndo = (id: l.id, n: n, wasFocus: wasFocus, before: l.root, after: _rootJson(_layout.loaded!), toast: _toastSerial);
  }

  /// The 「删掉这一格」 that can still be undone: layout [id] before it ([before]) and after it ([after], its root as
  /// JSON), and the toast that offers it. Null when none.
  ({String id, int n, bool wasFocus, LayoutNode before, String after, int toast})? _cellUndo;

  static String _rootJson(Layout l) => jsonEncode(l.toJson()['root']);

  /// The undo still applies: its toast shows and the layout is as the remove left it.
  bool _cellUndoHolds(({String id, int n, bool wasFocus, LayoutNode before, String after, int toast}) u) {
    if (_toast == null || _toastSerial != u.toast) return false;
    final cur = _layout.panes.layouts.where((x) => x.id == u.id).firstOrNull;
    return cur != null && _rootJson(cur) == u.after;
  }

  /// After any change to the layouts (here, or from the sync): an undo whose layout changed since goes, its toast
  /// with it. No notify but the toast's.
  void _dropStaleCellUndo() {
    final u = _cellUndo;
    if (u == null || _cellUndoHolds(u)) return;
    _cellUndo = null;
    if (_toastSerial == u.toast) _clearToast();
  }

  /// 「撤销」 on 「已删掉第 N 格」: the layout as it was, the cell's session back in it (and the focus, when it was
  /// there and the layout is still loaded). Nothing when the layout changed since.
  void _undoRemoveCell() {
    final u = _cellUndo;
    _cellUndo = null;
    if (u == null) return;
    final cur = _layout.panes.layouts.where((x) => x.id == u.id).firstOrNull;
    if (cur == null || _rootJson(cur) != u.after) return;
    _layout.restoreRoot(u.id, u.before);
    if (_layout.loaded?.id == u.id) {
      if (u.wasFocus) {
        _focusCell(u.n);
      } else if (_layout.peekKey == null) {
        currentKey = _layout.focusKey;
      }
    }
    notifyListeners();
  }

  /// A divider let go: the split at [path] keeps ratio [r] (held to 0.1–0.9).
  void setLayoutRatio(List<int> path, double r) {
    if (!_layout.setRatio(path, r)) return;
    notifyListeners();
  }

  CellRef _cellRef(String key) {
    final i = key.indexOf('/');
    final device = i < 0 ? key : key.substring(0, i), bundle = i < 0 ? '' : key.substring(i + 1);
    final name = entryFor(key)?.appName ?? appName(device, bundle);
    return CellRef(device, bundle, name);
  }

  /// Where each project was left (`local/project_positions.json`).
  final ProjectPositions positions;

  /// The current project's id; null when there is none (全部, or [freeZone]). Set through [_setScope].
  String? get currentProject => _currentProject;
  String? _currentProject;

  /// 自由区 (Free Zone): the sessions in no project, as if they were one: like a city's unplanned
  /// zone, where work grows freely before it settles into a project. Never with a [currentProject].
  bool get freeZone => _freeZone;
  bool _freeZone = false;

  /// The scope (scope spec §3.1): 全部, project P or 自由区, from [currentProject] and [freeZone].
  Scope get scope => _currentProject != null
      ? Scope.project(_currentProject!)
      : (_freeZone ? const Scope.freeZone() : const Scope.all());

  /// One more each time [scope] really changes, whatever changed it.
  int get scopeEpoch => _scopeEpoch;
  int _scopeEpoch = 0;

  /// The one place a scope change is told (spec §7); its value is the new scope.
  ValueListenable<Scope> get scopeChanges => _scopeChanges;
  final _scopeChanges = ValueNotifier<Scope>(const Scope.all());

  /// Every change of [currentProject] or [freeZone] comes through here; [layout] is the one the user picked to go
  /// with it, else the new scope's own comes back (§4.5). No notify of the state.
  void _setScope(String? project, bool free, {String? layout}) {
    final old = scope;
    _currentProject = project;
    _freeZone = project == null && free;
    final now = scope;
    if (now == old) return;
    _scopeEpoch++;
    _swapLayout(old, now, layout);
    _scopeDetachedWindows();
    if (!_disposed) _scopeChanges.value = now;
  }

  /// Detached windows follow the scope (scope spec §4.4): one whose session is outside it hides (not closed, still
  /// connected) and shows again where it was in a scope it is in, or in 全部. Only windows: no session or scope
  /// changes here (it runs mid-switch). A card unticked while its list is open waits for the next scope change.
  void _scopeDetachedWindows() {
    for (final rs in remote.values) {
      if (!rs.detached) continue;
      final key = (_recordOfSid(rs.sid) ?? _recordOfLastSid(rs.sid))?.key;
      if (key != null) _setDetachedHidden(rs, !_sessionInScope(key));
    }
  }

  /// A window the scope hid shows again once its session is in the scope without a switch (ticked in from the card's menu, a
  /// project deleted while in 自由区, a member added any other way). Shows only: hiding is [_scopeDetachedWindows]'s,
  /// on a scope change, so an unticked card's window never vanishes under the user. Runs on every notify; touches
  /// nothing (and calls no port) unless a hidden window is now in scope.
  void _showDetachedInScope() {
    for (final rs in remote.values) {
      if (!rs.detached || !rs.scopeHidden) continue;
      final key = (_recordOfSid(rs.sid) ?? _recordOfLastSid(rs.sid))?.key;
      if (key != null && _sessionInScope(key)) _setDetachedHidden(rs, false);
    }
  }

  /// The scope's wish for [rs]'s windows; while the app is locked they stay hidden whatever it is ([setAppLocked]).
  void _setDetachedHidden(RemoteSession rs, bool hidden) {
    if (rs.scopeHidden == hidden) return;
    rs.scopeHidden = hidden;
    if (!_appLocked) portOf(rs.sid)?.setDetachedHidden(rs.sid, hidden);
  }

  /// Brings a detached session's windows to the front; one the scope hid shows first (the tray and the Dock are
  /// not scoped). The scope stays: the next change hides it again if it is outside. Nothing shows while locked.
  void _raiseDetached(RemoteSession rs) {
    _setDetachedHidden(rs, false);
    if (!_appLocked) portOf(rs.sid)?.raiseDetached(rs.sid);
  }

  /// Moved sessions (fresh sids) whose old windows the scope hid: their new windows hide too once detached.
  final Set<Object> _hideOnDetach = {};

  /// Where scope [s]'s last layout is kept; null for a project that is no longer there (deleted, or gone in a
  /// relocate), whose position is not written.
  ProjectPosition? _positionOf(Scope s) => switch (s.kind) {
        ScopeKind.all => positions.all,
        ScopeKind.freeZone => positions.freeZone,
        ScopeKind.project => _project(s.projectId!) == null ? null : positions.of(s.projectId!),
      };

  /// The zoom each scope was left with, and the layout it was on; in memory only (§4.5).
  final Map<Scope, ({String layout, bool zoom})> _zoomLeft = {};

  /// The current scope's layout is the one on the stage now (none: null): written when it changes (§4.5).
  void _noteLayout() {
    final pos = _positionOf(scope), id = _layout.loaded?.id;
    if (pos == null || pos.layout == id) return;
    pos.layout = id;
    _savePositions();
  }

  /// The layout follows the scope (scope spec §4.5). [old]'s zoom is kept as it is left. [target] (the user's pick)
  /// loads and becomes [now]'s layout; else [now]'s last one comes back if it is still there (and, for a project,
  /// still tagged with it), with the zoom it was left with; else the single stage. One already loaded stays loaded.
  /// No notify.
  void _swapLayout(Scope old, Scope now, String? target) {
    final was = _layout.loaded?.id;
    if (was == null) {
      _zoomLeft.remove(old);
    } else {
      _zoomLeft[old] = (layout: was, zoom: _layout.view.zoom);
    }
    if (target != null && _load(target)) {
      _noteLayout();
      return;
    }
    final id = _positionOf(now)?.layout;
    final l = id == null ? null : layoutsInOrder.where((l) => l.id == id).firstOrNull;
    final fits = l != null && (now.kind != ScopeKind.project || l.projects.contains(now.projectId));
    if (fits) {
      if (l.id != was) _load(l.id);
      final z = _zoomLeft[now];
      if (z != null && z.layout == l.id && z.zoom != _layout.view.zoom) _layout.toggleZoom();
    } else if (was != null) {
      _unload();
    }
  }

  /// The projects [key]'s session is a member of, in project order; [unplacedTag] alone for a terminal a program opened
  /// that the rule put in none (SF-261217-04): only in 全部.
  List<String> tagsOfSession(String key) =>
      withLeftOut(sessionTags(projects, key, everywhere: {for (final a in workspace.everywhere) a.key}), key, _leftOutByRule);

  /// [key]'s session is a live terminal a program opened ([placedByRule]) in no project, not in 「所有项目」 and not placed by
  /// a person since: the rule found no project for it, so it is in none and not in 自由区 either (SF-261217-04).
  bool _leftOutByRule(String key) {
    final slash = key.indexOf('/');
    if (slash <= 0) return false;
    final term = key.substring(slash + 1);
    if (!isTermApp(term)) return false;
    final row = _termListOf(key.substring(0, slash))?.terms.where((r) => r.id == term).firstOrNull;
    return row != null && placedByRule(row) && openToRule(workspace, key);
  }

  /// Puts each live terminal a program opened that the rule settles on into its project (SF-261217-04, auto_project.dart):
  /// on every list from this machine's service and from the hub. One save for all; nothing when none.
  void _placeByRule() {
    final lists = <String, List<TermRow>>{};
    for (final id in {...?hub?.termLists.keys, ?monitor?.status?.id}) {
      final l = _termListOf(id);
      if (l != null && !l.off && l.error == null) lists[id] = l.terms;
    }
    final adds = rulePlacements(workspace, lists, nameOf: (r) => termDisplayName(r.shown, r.host));
    if (adds.isEmpty) return;
    for (final a in adds) {
      _project(a.projectId)?.members.add(Member(a.app));
    }
    _saveWorkspace();
  }

  /// A person placed [key]'s session (ticked or unticked a project, 自由区 or 「所有项目」): when it is a live terminal a
  /// program opened, the rule leaves it alone from now on ([Workspace.byHand]). Whether that is new; the caller saves.
  bool _placedByHand(String key) {
    final slash = key.indexOf('/');
    if (slash <= 0 || workspace.byHand.any((a) => a.key == key)) return false;
    final device = key.substring(0, slash), term = key.substring(slash + 1);
    final row = _termListOf(device)?.terms.where((r) => r.id == term).firstOrNull;
    if (row == null || !placedByRule(row)) return false;
    workspace.byHand.add(AppRef(device, term, oneLine(termDisplayName(row.shown, row.host))));
    while (workspace.byHand.length > byHandMax) {
      workspace.byHand.removeAt(0);
    }
    return true;
  }

  /// Which input-history records sit inside the current scope (null in 全部: all of them). Each session's tags are
  /// read once per call, so make one per list build.
  bool Function(InputEntry)? historyScope() {
    final s = scope;
    if (!s.filters) return null;
    final ps = projects,
        tags = recordTagger(ps, everywhere: {for (final a in workspace.everywhere) a.key}, leftOut: _leftOutByRule);
    return (e) => inScope(s, tags(e.projectId, e.session), ps);
  }

  /// The tags of a 需要你 row: its session's; null for a device or resource row, which no scope hides.
  List<String>? tagsOfNeed(NeedItem n) => switch (n.kind) {
        NeedKind.session || NeedKind.app => tagsOfSession(n.target),
        // A terminal row's target is the terminal's id: [goToNeed] opens it as `<device>/<id>`.
        NeedKind.terminal || NeedKind.modelTier || NeedKind.modelStop => tagsOfSession('${n.device}/${n.target}'),
        NeedKind.device || NeedKind.resource || NeedKind.component || NeedKind.aiUsage || NeedKind.hostSuggest || NeedKind.hostCron ||
        NeedKind.keptStop || NeedKind.pairedNew => null,
      };

  bool needInScope(NeedItem n) {
    final tags = tagsOfNeed(n);
    return tags == null || inScope(scope, tags, projects);
  }

  /// [needs] in the scope, in their order.
  List<NeedItem> get scopedNeeds => [for (final n in needs) if (needInScope(n)) n];

  /// [needs] outside the scope, in their order.
  List<NeedItem> get outsideNeeds => [for (final n in needs) if (!needInScope(n)) n];

  /// Some session, terminal or app row of 需要你 belongs to project [id].
  bool projectWaiting(String id) => needs.any((n) {
        final tags = tagsOfNeed(n);
        return tags != null && inScope(Scope.project(id), tags, projects);
      });

  /// Some session, terminal or app row of 需要你 belongs to no project.
  bool get freeZoneWaiting => needs.any((n) {
        final tags = tagsOfNeed(n);
        return tags != null && inScope(const Scope.freeZone(), tags, projects);
      });

  /// Something outside a narrowed scope waits.
  bool get othersWaiting => scope.filters && outsideNeeds.isNotEmpty;

  /// Opens [key] from 「其他」 (spec §4.3): the scope goes where it belongs (its first project, else
  /// 自由区) and stops on it. One already in the scope is only selected.
  void openOutside(String key) {
    _enterScopeOf(tagsOfSession(key), key);
    select(key);
  }

  /// Takes the scope to where [key]'s session belongs, opening nothing: before a card from 「其他」 that is not
  /// open (a standing one, a favourite) opens. Nothing when it is in the scope already.
  void enterScopeOf(String key) => _enterScopeOf(tagsOfSession(key), key);

  /// Some session, terminal or app row of [outsideNeeds] is one of [keys]' sessions.
  bool waitingOutside(Iterable<String> keys) {
    final ks = keys.toSet();
    if (ks.isEmpty) return false;
    return outsideNeeds.any((n) => switch (n.kind) {
          NeedKind.session || NeedKind.app => ks.contains(n.target),
          NeedKind.terminal || NeedKind.modelTier || NeedKind.modelStop => ks.contains('${n.device}/${n.target}'),
          NeedKind.device || NeedKind.resource || NeedKind.component || NeedKind.aiUsage || NeedKind.hostSuggest || NeedKind.hostCron ||
          NeedKind.keptStop || NeedKind.pairedNew => false,
        });
  }

  /// Takes the scope to where [tags] belong unless they are in it; a project stops on [key] there.
  void _enterScopeOf(List<String> tags, String key) {
    if (inScope(scope, tags, projects)) return;
    final to = scopeFor(tags, projects);
    if (to.kind == ScopeKind.project) {
      positions.of(to.projectId!).last = key;
      switchProject(to.projectId!, toOverview: false);
    } else if (to.kind == ScopeKind.all) {
      // One the rule left out of every project and 自由区 is only in 全部 (SF-261217-04).
      _leave();
      _setScope(null, false);
    } else {
      switchFreeZone(toOverview: false);
    }
  }

  static String get freeZoneLabel => uiMNow.msFreeZone;
  static String get allLabel => uiMNow.msAll;
  String? previousProject;

  /// The cue on coming back to a project; empty when none shows.
  String cue = '';
  static const cueFor = Duration(seconds: 5);
  Timer? _cueTimer;

  /// A new last session inside the current project is written this long after it changes.
  static const positionsSaveDelay = Duration(seconds: 1);

  /// After [relocate]: the new root's positions, and no current or previous project the new
  /// workspace lacks (§14 case 1).
  void _reloadProjectState() {
    final loaded = ProjectPositions.load(data.localDir);
    positions.byProject
      ..clear()
      ..addAll(loaded.byProject);
    positions
      ..all = loaded.all
      ..freeZone = loaded.freeZone;
    final ids = {for (final p in workspace.projects) p.id};
    positions.dropExcept(ids);
    if (!ids.contains(currentProject)) {
      _setScope(null, freeZone);
      _setCue('');
    }
    if (!ids.contains(previousProject)) previousProject = null;
  }

  /// Since when each session's lamp has been 等你 or 已断开.
  final Map<String, DateTime> _attentionSince = {};

  void _trackAttention() {
    final now = <String>{};
    for (final e in _entries) {
      if (e.lamp == Lamp.waiting || e.lamp == Lamp.disconnected) {
        now.add(e.key);
        _attentionSince.putIfAbsent(e.key, _now);
      }
    }
    _attentionSince.removeWhere((k, _) => !now.contains(k));
  }

  /// A new current session inside the current project is remembered as its last one; one outside
  /// it leaves the project. No session (it ended) keeps the project. One outside it that is still
  /// opening leaves only once the open succeeds ([_open] calls this again), so a failed open keeps
  /// the project. Embedded opens have no pending entry: their record is on stage at once and stays
  /// there when the open fails (it retries), so they leave at once.
  void _followCurrentKey() {
    final id = currentProject, k = currentKey;
    // A loaded layout mixes projects: its focus and peeks never change the scope.
    final inLayout = _layout.loaded != null;
    // A session outside 自由区 (in a project, and not in 自由区 beside it) takes 自由区 back to 全部.
    if (!inLayout && freeZone && k != null && !_pending.containsKey(k) && _outsideFreeZone(k)) {
      _followToAll(k);
      return;
    }
    if (id == null || k == null) return;
    final p = _project(id);
    if (p != null && p.members.any((m) => m.key == k)) {
      final pos = positions.of(id);
      if (pos.last == k) return;
      pos.last = k;
      _positionsTimer?.cancel();
      _positionsTimer = Timer(positionsSaveDelay, _savePositions);
    } else if (!inLayout && !_pending.containsKey(k)) {
      _leave();
      _followToAll(k);
    }
  }

  /// The scope goes to 全部 after the session [k] picked outside it; 全部's layout comes back (§4.5) with [k] still
  /// on the stage, in its cell or peeked at. No notify.
  void _followToAll(String k) {
    _setScope(null, false);
    if (_layout.loaded != null) _route(k);
  }

  /// The session after [gone] (current, just ended) in [oldGroups], if [stillOpen]; null when none.
  /// With a current project, only its members take part, so a session ending never leaves it.
  String? _nextAfterEnd(List<SessionGroup> oldGroups, String gone, bool Function(String key) stillOpen) {
    final keys = _scopeKeys([for (final g in oldGroups) for (final e in g.entries) e.key]);
    final within = keys == null ? null : [for (final k in keys) if (k == gone || stillOpen(k)) k];
    final next = stepKey(oldGroups, gone, 1, within: within);
    return next != null && next != gone && stillOpen(next) ? next : null;
  }

  bool _outsideFreeZone(String key) => !inScope(const Scope.freeZone(), tagsOfSession(key), projects);

  /// The keys a narrowed scope walks, in order: a project's members in its order, 自由区's from
  /// [listed] (the open sessions in list order); null in 全部 (any session).
  List<String>? _scopeKeys(Iterable<String> listed) {
    final s = scope;
    if (!s.filters) return null;
    final p = s.projectId == null ? null : _project(s.projectId!);
    if (s.kind == ScopeKind.project && p == null) return null;
    if (p == null) return [for (final k in listed) if (inScope(s, tagsOfSession(k), projects)) k];
    final members = projectKeys(p);
    final seen = {...members};
    // 「所有项目」 sessions that are not members still take part: the neighbours step through them too.
    final extra = [for (final k in listed) if (isEverywhere(k) && seen.add(k)) k];
    return [for (final k in [...members, ...extra]) if (inScope(s, tagsOfSession(k), projects)) k];
  }

  /// Records where the current project was left; it becomes the previous one; the caller sets the
  /// new scope. No notify.
  void _leave() {
    final id = currentProject;
    if (id == null) return;
    final pos = positions.of(id);
    pos.leftAt = _now();
    final k = currentKey, p = _project(id);
    if (k != null && p != null && p.members.any((m) => m.key == k)) pos.last = k;
    previousProject = id;
    _setCue('');
    _savePositions();
  }

  void _setCue(String c) {
    _cueTimer?.cancel();
    _cueTimer = null;
    cue = c;
    if (c.isEmpty) return;
    _cueTimer = Timer(cueFor, () {
      _cueTimer = null;
      cue = '';
      notifyListeners();
    });
  }

  Timer? _positionsTimer;

  /// Writes a position save that is still waiting for [positionsSaveDelay].
  void _flushPositions() {
    if (_positionsTimer != null) _savePositions();
  }

  /// Also stands for a waiting save.
  void _savePositions() {
    _positionsTimer?.cancel();
    _positionsTimer = null;
    try {
      positions.save(data.localDir);
    } on FileSystemException catch (e) {
      _log('rapp: 项目位置没有保存：${e.message}');
    }
  }

  /// 切到 project [id]: grouped by project, it stops on the session last used there (§6.1) and
  /// shows the cue (§6.2). P's last layout comes back (§4.5), or [layout] when one is picked with it (from 「其他」);
  /// opens nothing else. Lands on 全景 unless [layout] was picked or [toOverview] is false.
  void switchProject(String id, {String? layout, bool toOverview = true}) {
    final p = _project(id);
    if (p == null) return;
    final back = currentProject != id;
    if (currentProject != null && back) _leave();
    if (previousProject == id) previousProject = null;
    final pos = positions.of(id);
    _setScope(id, false, layout: layout);
    grouping = Grouping.project;
    // P's layout came back with the scope (§4.5) and keeps its focus; without one, where P was left.
    final inLayout = _layout.loaded != null;
    if (!inLayout) currentKey = resumeKey(p, pos.last, (k) => entryFor(k) != null);
    if (layout != null || !toOverview) {
      _showStage();
    } else {
      _showOverview();
    }
    if (back) {
      final leftAt = pos.leftAt;
      var needs = 0, disconnected = 0;
      for (final m in p.members) {
        final since = _attentionSince[m.key];
        if (leftAt == null || since == null || !since.isAfter(leftAt)) continue;
        final l = entryFor(m.key)?.lamp;
        if (l == Lamp.waiting) needs++;
        if (l == Lamp.disconnected) disconnected++;
      }
      _setCue(returnCue(leftAt: leftAt, now: _now(), needs: needs, disconnected: disconnected) ?? '');
    }
    // A leave is recorded only when it is seen; one that is missed (a quit) then gives no cue,
    // rather than one counted from an older leave.
    pos.leftAt = null;
    if (!inLayout && currentKey != null) pos.last = currentKey;
    _savePositions();
    notifyListeners();
  }

  /// 上一个项目; nothing when there is none.
  void backToPreviousProject() {
    final id = previousProject;
    if (id != null) switchProject(id);
  }

  /// The scopes in the project menu's order: 全部, 自由区, the projects (pinned first). Empty with no project.
  List<Scope> get scopeOrder => projects.isEmpty
      ? const []
      : [const Scope.all(), const Scope.freeZone(), for (final p in orderedProjects(projects)) Scope.project(p.id)];

  /// The scope [delta] steps from the current one in [scopeOrder], wrapping; null with no project.
  Scope? scopeAt(int delta) {
    final order = scopeOrder;
    if (order.isEmpty) return null;
    final i = order.indexOf(scope);
    return order[(math.max(i, 0) + delta) % order.length];
  }

  /// Goes to [scopeAt] ([delta] -1 or 1), as picking its row in the project menu does.
  void stepScope(int delta) {
    final to = scopeAt(delta);
    if (to == null || to == scope) return;
    switch (to.kind) {
      case ScopeKind.all:
        leaveProject();
      case ScopeKind.freeZone:
        switchFreeZone();
      case ScopeKind.project:
        switchProject(to.projectId!);
    }
  }

  /// 全部: back to no current project, every session, on 全景.
  void leaveProject() {
    if (currentProject == null && !freeZone) return;
    _leave();
    _setScope(null, false);
    _showOverview();
    notifyListeners();
  }

  /// 自由区: the sessions in no project, grouped by project so they sit together; it stops on the
  /// current session if it is one of them, else the first. Its last layout comes back (§4.5), or [layout] when one
  /// is picked with it; opens nothing else. Lands on 全景 unless [layout] was picked or [toOverview] is false, also
  /// when it is the scope already, as [switchProject] does (SF-261214-01).
  void switchFreeZone({String? layout, bool toOverview = true}) {
    _leave();
    _setScope(null, true, layout: layout);
    grouping = Grouping.project;
    final keys = freeZoneKeys;
    if (_layout.loaded == null && !keys.contains(currentKey)) currentKey = keys.firstOrNull;
    if (layout != null || !toOverview) {
      _showStage();
    } else {
      _showOverview();
    }
    notifyListeners();
  }

  SessionEntry? entryFor(String key) {
    for (final e in _entries) {
      if (e.key == key) return e;
    }
    return null;
  }

  /// Device [id] is up as far as this app has seen: this computer, or one that came online and has not gone offline
  /// since (D33). Not [deviceOffline]'s opposite: that one goes by the hub's host list and the probe's lamp, and is
  /// true for a device not heard of yet; this one is false for it.
  bool deviceOnline(String id) => id == localLoadId || _seenUp(id);

  bool _seenUp(String id) => _seenOnline.contains(id) && !_offlineSince.containsKey(id);

  /// What a canvas's working card shows of text terminal [term] on [device] (canvas spec §10.1, plan C10): what the
  /// overview card says of it. Null when [term] is no terminal, [device] is not online, or its row is gone or dead.
  CanvasLive? canvasLive(String device, String term) {
    if (!isTermApp(term) || !deviceOnline(device)) return null;
    final row = _termListOf(device)?.terms.where((r) => r.id == term).firstOrNull;
    if (row == null || row.dead) return null;
    final ps = row.ps;
    final label = _labelsOf(device)?.labels[term]?.title;
    // This machine's rows go by the 本机 column's lamp, the others' by the overview's.
    final lamp = device == monitor?.status?.id
        ? MainState.localTermLamp(row)
        : termLamp(row, _now().millisecondsSinceEpoch ~/ 1000);
    return CanvasLive(
      state: ps?.state ?? 'idle',
      kind: ps?.kind,
      name: entryFor('$device/$term')?.title ??
          (label != null && label.isNotEmpty ? label : termDisplayName(row.shown, row.host)),
      // Only while it waits for you (canvas spec §10.1.1 behaviour 5); never what a permission box would run (ps.ask).
      msg: ps?.state == 'blocked' ? programMessage(ps) : null,
      word: ps != null ? programPart(ps).text : lampWord(lamp),
      app: (row.fg?.isNotEmpty ?? false ? row.fg : null) ?? ps?.app,
      device: deviceName(device),
    );
  }

  /// Not in the hub's device table, or its probe says offline.
  bool deviceOffline(String id) => !(hub?.hosts.any((h) => h.id == id) ?? false) || probes[id]?.lamp == Lamp.offline;

  Lamp memberLamp(Member m) => entryFor(m.key)?.lamp ?? Lamp.notOpened;

  /// The session name a member opens with: a terminal saved after it was gone has no name of its own (or old data's
  /// [legacyEndedTermName]).
  String memberName(AppRef a) =>
      isPtyTerm(a.bundle) && (a.name.isEmpty || a.name == legacyEndedTermName) ? uiMNow.msEnded : a.name;

  String memberStatus(Member m) {
    final e = entryFor(m.key);
    if (e == null) return deviceOffline(m.app.device) ? uiMNow.msNotOpenedOffline : lampWord(Lamp.notOpened);
    if (e.takenOver) return uiMNow.msNotOpenedHere(e.reason ?? '');
    if (e.lamp == Lamp.disconnected) return uiMNow.msDisconnectedWhy(e.reason ?? '');
    return lampWord(e.lamp);
  }

  /// 「全部打开」: every member that is not open (or is disconnected) opens at once, members on an
  /// offline device are skipped, and it stops on the first member not skipped (K11). One hint.
  /// On a project that is not the current one, it first switches to it.
  void openAll(String projectId) {
    final p = _project(projectId);
    if (!hubUsable || p == null) return;
    if (currentProject != projectId) switchProject(projectId);
    final plan = planOpenAll(p, lampOf: (k) => entryFor(k)?.lamp, offline: deviceOffline, folded: deviceFolded);
    // Before the opens: the 终端 entry's key is the session it opens, which they may change.
    final first = p.members.where((m) => m.key == plan.first).map(_openedKey).firstOrNull;
    for (final m in plan.open) {
      // Not awaited: each open has its record or pending entry before its first await, so a
      // second 「全部打开」 right after sees them connecting. The 终端 entry opens what tapping it opens.
      unawaited(m.app.bundle == termsEntry
          ? _openTerms(m.app.device, select: false, quiet: true)
          : _open(m.app.device, m.app.bundle, memberName(m.app), select: false, quiet: true));
    }
    hint = openAllHint(p, plan, deviceName);
    if (first != null) {
      // A layout that came back with the project keeps its focus (§4.5).
      if (_layout.loaded == null) currentKey = first;
      _showStage();
    }
    notifyListeners();
  }

  /// 「全部结束」: ends every member's session, including ones shared with another project; one
  /// hint with the count (K12, K13). The panel stays.
  void endAll(String projectId) {
    final p = _project(projectId);
    if (p == null) return;
    var ended = 0, shared = 0;
    for (final m in p.members) {
      final key = m.key;
      if (entryFor(key) == null) continue;
      // Ends later (the runner's `ClosedEvent`, the hub's `closed`): that end says nothing.
      final later = !embeds || _records[key]?.phase == Phase.live;
      if (!endSession(key, quiet: true)) continue;
      ended++;
      if (later) _batchEnded.add(key);
      if (projectsOf(key).length > 1) shared++;
    }
    hint = endAllHint(p.name, ended, shared);
    notifyListeners();
  }

  /// Apps of online devices (device order), then favourites not already listed; minus the project's members.
  List<AppRef> addableApps(String projectId) {
    final have = {for (final m in _project(projectId)?.members ?? const <Member>[]) m.key};
    final out = <AppRef>[];
    final seen = <String>{};
    void add(AppRef a) {
      if (!have.contains(a.key) && seen.add(a.key)) out.add(a);
    }

    for (final h in hub?.hosts ?? const []) {
      final p = probes[h.id];
      if (p?.lamp != Lamp.active) continue;
      for (final a in p!.apps?.apps ?? const <HubApp>[]) {
        add(AppRef(h.id, a.app, a.name));
      }
    }
    workspace.favorites.forEach(add);
    return out;
  }

  /// Projects that have this app, in project order.
  List<Project> projectsOf(String key) => [
        for (final p in workspace.projects)
          if (p.members.any((m) => m.key == key)) p,
      ];

  void _saveWorkspace() {
    _projectsMaybeChanged();
    workspaceDoc.saved(workspace);
    final e = workspaceDoc.saveError;
    if (e != null) hint = uiMNow.msWorkspaceNotSaved(_fsReason(e));
    notifyListeners();
  }

  // ---- sync with the center service (sync spec 2026-12-02) ----

  /// One line per sync step, no contents (§7.4).
  late final SyncLog syncLog;

  /// What became of each line said by holding an avatar on the round table (rt_say_log.dart).
  late final RtSayLog rtSayLog;
  late final WorkspaceDoc workspaceDoc;
  late final AppsDoc appsDoc;
  late final PanesSyncDoc panesDoc;
  late final DocSync docSync;
  late final RulesSync rulesSync;
  late final PinsSync pinsSync;
  late final InputsSync inputsSync;

  /// The records the canvases draw, by project (canvas plan C7).
  late final GatherRecords gatherRecords;

  /// 能力目录, read whole for the read-only directory page (who-directory spec §7.6).
  late final WhoDir whoDir;

  /// The canvases' files and the derivation (canvas plan C6).
  late final CanvasLink canvasLink;

  /// Which device has each project's repo, its canvas files and the entries' summaries (canvas plan C6, C14).
  late final CanvasIndex canvasIndex;
  AppLifecycleListener? _canvasLife;

  /// 项目经理 (ctx-project-pm): each project's responsible Host, in the center service's `context` document.
  late final ProjectPms projectPms;

  /// What the 项目经理 line and picker show of device [id]: its name, its Host's name when one is on duty, online.
  PmDevice pmDevice(String id) {
    final p = hostPresenceOf(id);
    return PmDevice(
      id: id,
      name: deviceName(id),
      host: p != null && p.kind == HostKind.on ? p.name : null,
      online: deviceOnline(id),
      here: id == localLoadId,
    );
  }
  late String _projectsSeen;

  // ---- the open canvas (canvas plan C C1–C3, C9) ----

  /// The one canvas open in the app (C9); null when none is.
  CanvasController? canvas;

  /// [canvas]'s web view is in a window of its own (a computer, C2).
  bool canvasDetached = false;

  /// The main area shows [canvas] (a computer, C1): its page, or where it went while it is in a window of its own.
  bool canvasShown = false;
  StreamSubscription<CanvasEvent>? _canvasEvents;

  /// A tap in the canvas's own window while its page was not up (the main area showed something else): the page does
  /// it once it is up again (C2).
  CanvasOpen? _canvasWaiting;

  /// Opens [project]'s canvas ([file], or its first): the one open before closes (C9). On a computer it fills the main
  /// area; elsewhere the caller puts it on a page of the built-in browser, which closes it when it goes.
  CanvasController openCanvas(String project, {String? file, required bool drag, required bool touch}) {
    _dropCanvas();
    final pane = newCanvasPane();
    final c = canvas = CanvasController(
      project: project,
      projectName: _project(project)?.name ?? project,
      file: file,
      link: canvasLink,
      records: gatherRecords,
      index: canvasIndex,
      liveOf: canvasLive,
      sessions: this,
      pane: pane,
      drag: drag,
      touch: touch,
      theme: () => canvasTheme(tokensFor(prefs.theme), prefs.canvasLook),
      deviceName: deviceName,
      say: say,
      clock: _now,
      hubAlive: () => hub?.alive ?? false,
    );
    _canvasEvents = pane.events.listen((e) => _onCanvasEvent(c, e));
    if (caps.canvas == CanvasHost.embedded) {
      c.onOpen = _canvasAway;
      canvasShown = true;
      panel = null;
      logs = false;
    }
    unawaited(c.open());
    notifyListeners();
    return c;
  }

  /// Closes [canvas], its web view too.
  void closeCanvas() {
    if (canvas == null) return;
    _dropCanvas();
    notifyListeners();
  }

  /// A computer: the main area shows [canvas] again (its page, or where it went while it is in its own window).
  void showCanvas() {
    if (canvas == null || caps.canvas != CanvasHost.embedded) return;
    canvasShown = true;
    panel = null;
    logs = false;
    notifyListeners();
  }

  /// The canvas page's 「‹」: back to 全景.
  void backFromCanvas() {
    _showOverview();
    notifyListeners();
  }

  /// The canvas's own [CanvasOpen] when [c] is open and one waits for its page; once.
  CanvasOpen? takeCanvasOpen(CanvasController c) {
    if (!identical(canvas, c)) return null;
    final o = _canvasWaiting;
    _canvasWaiting = null;
    return o;
  }

  /// A computer: a working card's terminal [term] on [device] ([name]: its card's title). This machine's comes to the
  /// front in its own window; another device's opens on the stage, which closes a canvas in the main area (C3).
  void enterCanvasTerm(String device, String term, String name) {
    if (device == monitor?.status?.id) {
      unawaited(frontLocalTerm(term));
      return;
    }
    unawaited(openOrSwitch(device, term, name, tagCurrentProject: false));
  }

  /// The main area leaves the canvas: one in it closes, one in its own window stays (C3, preflight P20). No notify.
  void _leaveCanvas() {
    if (!canvasShown) return;
    if (canvasDetached) {
      canvasShown = false;
    } else {
      _dropCanvas();
    }
  }

  void _dropCanvas() {
    final c = canvas;
    if (c == null) return;
    canvas = null;
    canvasShown = false;
    canvasDetached = false;
    _canvasWaiting = null;
    unawaited(_canvasEvents?.cancel());
    _canvasEvents = null;
    unawaited(c.pane.close().catchError((Object _) {}));
    c.dispose();
  }

  void _onCanvasEvent(CanvasController c, CanvasEvent e) {
    if (!identical(canvas, c)) return;
    switch (e) {
      case CanvasDetached(:final detached):
        canvasDetached = detached;
        // Put back: it is in the main area again, over 日志 and the side panel.
        detached ? notifyListeners() : showCanvas();
      case CanvasWindowClosed():
        // Its own window's close button closes the canvas (C2).
        closeCanvas();
      default:
        break;
    }
  }

  /// A tap in the canvas's own window while its page is not up: a terminal opens as from the page; anything else
  /// brings the canvas back to the main area, this window to the front, and the page does it (C2, preflight P14).
  void _canvasAway(CanvasOpen o) {
    final c = canvas;
    if (c == null) return;
    if (o case OpenTerminal(:final device, :final term, :final name)) return enterCanvasTerm(device, term, name);
    _canvasWaiting = o;
    unawaited(c.pane.showMain().catchError((Object _) {}));
    showCanvas();
  }

  /// Each project's devices in the center's `context` document; empty with no center, none kept there, or a failure.
  Future<Map<String, List<String>>> _canvasContext() async {
    final link = stateSync?.link;
    if (link == null) return const {};
    try {
      final (status, body) = await link.call('GET', '/prefs/v1/context');
      return status == 200 && body is Map ? contextDevicesOf(body['data']) : const {};
    } catch (_) {
      return const {};
    }
  }

  /// Refreshes the canvases' summaries, once [canvasIndex] runs.
  void _refreshCanvases() {
    if (!_disposed && canvasIndex.running) unawaited(canvasIndex.refresh());
  }

  /// The projects, or the devices tagged with them, changed: the canvases' summaries are asked for again.
  void _projectsMaybeChanged() {
    final seen = _projectsKey();
    if (seen == _projectsSeen) return;
    _projectsSeen = seen;
    _refreshCanvases();
  }

  String _projectsKey() => [for (final p in workspace.projects) '${p.id}:${p.devices.join(',')}'].join('\n');

  /// 汇报位置 (pos report spec): iOS, Android and macOS only; null elsewhere, and then there is no switch either.
  PosReporter? posReporter;

  /// 推送通知 / 后台提醒 (push spec): iOS and Android only, set by main_mobile.dart; null elsewhere, and no 「通知」 page.
  PushCoordinator? push;

  /// While true the hub keeps watching the devices in the background (Android's 后台提醒 is on).
  bool Function() keepWatching = () => false;

  /// The sessions the push leaves out, by device (spec §7): 这类以后不提醒 in 需要你. A ✕ is not among them: it was
  /// tapped with the app in front, so that question counts as seen there, and the session's next question is news.
  Map<String, List<String>> pushMuted() => pushMutedOf(needsQuiet.mutedKeys);

  /// A tapped push about session [term] of [device] (spec §9): its 需要你 row is waited for (the lists come in after a
  /// start) at most [wait], then gone to as a tap on it would (the phone form stays on its home, where the row is). False:
  /// there is no such row, it was dealt with elsewhere.
  Future<bool> goToPushed(String device, String term, {Duration wait = const Duration(seconds: 10)}) async {
    NeedItem? find() => needs.where((n) => n.kind == NeedKind.terminal && n.device == device && n.target == term).firstOrNull;
    var n = find();
    if (n == null && !_disposed) {
      final found = Completer<void>();
      void check() {
        if (!found.isCompleted && find() != null) found.complete();
      }
      addListener(check);
      try {
        await found.future.timeout(wait, onTimeout: () {});
      } finally {
        if (!_disposed) removeListener(check);
      }
      n = _disposed ? null : find();
    }
    if (n == null) return false;
    if (!phoneForm) goToNeed(n);
    return true;
  }

  /// 东家动静 (host roles and maze spec §8): while a session is on the stage with this app in front, the owner is
  /// around; written to the center service at most once a minute. Null in tests.
  OwnerSeenReporter? ownerSeen;
  Timer? _ownerSeenTick;

  /// The owner is looking at a live session now: tell [ownerSeen].
  void _touchOwnerSeen() {
    if (_disposed || !_appInFront || _appLocked) return;
    final r = _onStageRecord;
    if (r == null || r.phase != Phase.live) return;
    ownerSeen?.touch();
  }

  /// The system says this computer is away (the screen locked, the session switched, asleep): set by the macOS shell
  /// from the app lock's `rapp/system_lock` reasons. Phones and tablets go by [_appInFront].
  bool Function() systemAway = () => false;

  void _setUpSync() {
    appsDoc = AppsDoc(store: () => profiles, deviceDir: () => data.prefsDir());
    profiles.onCommit = appsDoc.saved;
    panesDoc = PanesSyncDoc(() => _layout, onAdopt: _onPanesAdopt);
    _layout.onPanesChanged = () {
      panesDoc.saved();
      _dropStaleCellUndo();
    };
    docSync = DocSync(localDir: data.localDir, docs: [panesDoc, workspaceDoc, appsDoc, needsQuiet, hostCallDoc, shareLinkDoc, rtSpots, ownerFace], log: syncLog, clock: _now);
    rulesSync = RulesSync(
        dir: () => data.stateRulesDir, localDir: data.localDir, device: () => data.deviceId(), onApplied: _reloadStateRules, log: syncLog);
    pinsSync = PinsSync(dir: () => data.clipboardDir, localDir: data.localDir, onFiles: _onPinFiles, log: syncLog);
    inputsSync = InputsSync(
      ownDir: () {
        final id = data.deviceId();
        return id == null ? null : data.inputsDir(id);
      },
      localDir: data.localDir,
      device: () => data.deviceId(),
      onNew: () => unawaited(history.refresh()),
      log: syncLog,
    );
    history.onRemoved = inputsSync.removed;
    gatherRecords = GatherRecords(localDir: data.localDir, log: syncLog, clock: _now);
    whoDir = WhoDir(log: syncLog, clock: _now);
    for (final p in [docSync, rulesSync, pinsSync, inputsSync, gatherRecords, whoDir]) {
      // Handed over before listening: with no service in use the part is told so at once, and this state is not
      // built yet to hear it.
      _addPart(p);
      p.addListener(notifyListeners);
    }
    canvasLink = AppCanvasLink(hub: () => hub, monitor: () => monitor, online: deviceOnline);
    canvasIndex = CanvasIndex(
      link: canvasLink,
      records: gatherRecords,
      localDir: data.localDir,
      context: _canvasContext,
      projects: () => workspace.projects,
      clock: _now,
    )..addListener(notifyListeners);
    projectPms = ProjectPms(
      center: () => switch (stateSync?.link) { final l? => LinkPmCenter(l), null => null },
      whyNot: () => switch (stateSync?.status) {
        null || StateStatus.off || StateStatus.none => PmBlock.noCenter,
        _ => PmBlock.unreachable,
      },
      logic: () => switch (hub) { final h? when h.alive => HubPmLogic(h), _ => null },
      own: () => localLoadId,
      clock: _now,
    );
    _projectsSeen = _projectsKey();
    // Not in tests: they play every platform on one machine, and the switch would turn up where it is not.
    final posOs = Platform.environment.containsKey('FLUTTER_TEST')
        ? null
        : Platform.isIOS
        ? 'ios'
        : Platform.isAndroid
            ? 'android'
            : Platform.isMacOS
                ? 'macos'
                : null;
    if (!Platform.environment.containsKey('FLUTTER_TEST')) {
      ownerSeen = OwnerSeenReporter(
        link: () => stateSync?.link,
        // The Mac's screen locked or asleep is nobody there, whatever is in front (review 9).
        present: () => !_disposed && _appInFront && !_appLocked && !systemAway(),
        // A computer by its device id; a phone, which has none, by its app's fingerprint.
        who: () {
          final id = data.deviceId();
          if (id != null && id.isNotEmpty) return id;
          final fp = hub?.meFp;
          if (fp == null || fp.isEmpty) return null;
          return 'app-${fp.length > 12 ? fp.substring(0, 12) : fp}';
        },
      );
      _ownerSeenTick = Timer.periodic(ownerSeenEvery, (_) => _touchOwnerSeen());
    }
    if (posOs != null) {
      final pos = posReporter = PosReporter(
        localDir: data.localDir,
        device: () => data.deviceId(),
        os: posOs,
        source: PosChannel(),
        // In front, the app lock open, the computer not locked (spec §6, 3–5).
        canFetch: () => !_disposed && _appInFront && !_appLocked && !systemAway(),
        onError: say,
        log: syncLog,
      );
      _addPart(pos);
      card_menu.onCardAction = pos.onCardAction;
    }
  }

  /// Hands [p] to the center service; with none at all (no [stateSync]) it is told so at once, as with one switched off.
  void _addPart(CenterPart p) {
    final s = stateSync;
    if (s == null) {
      p.detach(reachable: true);
    } else {
      s.addPart(p);
    }
  }

  void _onWorkspaceAdopt(Workspace w, Map<String, String> alias) {
    workspace = w;
    // A project merged into a same-named one: the layouts tagged with the old id follow (§7.3).
    for (final e in alias.entries) {
      for (final l in [...layoutsInOrder]) {
        if (!l.projects.contains(e.key)) continue;
        final next = <String>[];
        for (final p in l.projects) {
          final q = p == e.key ? e.value : p;
          if (!next.contains(q)) next.add(q);
        }
        _layout.setProjects(l.id, next);
      }
    }
    positions.dropExcept({for (final p in workspace.projects) p.id});
    _reloadProjectState();
    _projectsMaybeChanged();
    notifyListeners();
  }

  void _onPanesAdopt() {
    _dropStaleCellUndo();
    _cellsToOpen.clear();
    if (_layout.loaded != null) {
      currentKey = _layout.focusKey;
      _wantCells();
      _openCells();
    }
    notifyListeners();
  }

  void _reloadStateRules() {
    final d = data;
    StateRulesLibrary.load(d, _builtinStateRules).then((lib) {
      if (_disposed || data.root != d.root) return;
      stateRules = lib;
      _resendRules();
      notifyListeners();
    });
  }

  /// Pins written or removed by the sync: shown as restored pins, or dropped like an unpin.
  Future<void> _onPinFiles(List<String> added, List<String> removed) async {
    final p = port;
    for (final path in removed) {
      for (final e in [...resources.clips]) {
        if (e.path != path) continue;
        e.path = null;
        final copy = resources.unpin(e.seq, sessionEnded: e.ended);
        if (copy != null) p?.dropCopy(copy);
      }
    }
    if (p == null) return;
    for (final path in added) {
      final r = await p.loadPin(path);
      if (_disposed) return;
      if (r == null) continue;
      resources.addRestored(path: path, copy: r.copy, kind: r.kind, title: pinTitle(path), at: pinTime(path) ?? DateTime.now());
    }
    notifyListeners();
  }

  // ---- global resources ----

  /// Why [e] cannot be copied to this Mac now (the word on the grey button), or null if it can.
  String? copyBlockedWord(ClipEntry e) {
    if (e.copy != null) return null;
    if (e.kind == ClipKind.unsupported) return uiMNow.msUnsupported;
    final r = _records[e.key];
    final now = _startOf(r?.sid);
    if (e.ended || r == null || (r.phase == Phase.disconnected && now == e.sid)) return uiMNow.msRemoteGoneNoCopy;
    if (r.phase != Phase.live || now != e.sid) return uiMNow.msBeforeReconnectNoCopy;
    return null;
  }

  bool canCopy(ClipEntry e) => copyBlockedWord(e) == null;

  /// Whether 「插入」 may pick [e] into its session's composer: only an entry of the start that is
  /// live now. A pinned entry of an ended start has a copy here, but its clip number on A is gone
  /// (or, after a hub restart, names another clip of a new session with the same sid: C4).
  bool canInsert(ClipEntry e) {
    final r = _records[e.key];
    return !e.ended && e.kind != ClipKind.unsupported && r != null && r.phase == Phase.live && _startOf(r.sid) == e.sid;
  }

  bool canPin(ClipEntry e) => !e.pinning && !e.pinned && (e.copy != null || canCopy(e));

  Future<void> copyLocal(ClipEntry e) async {
    final p = port;
    if (p == null) return;
    final copy = e.copy;
    if (copy != null) {
      final ok = await p.copyLocal(copy);
      if (_disposed || ok) return;
      hint = uiMNow.msLocalCopyGone;
      notifyListeners();
    } else if (canCopy(e)) {
      final sid = _hubSid(e.sid);
      portOf(sid)!.clipPick(sid, e.clip, false);
    }
  }

  Future<void> togglePin(ClipEntry e) async {
    final p = port;
    if (p == null) return;
    if (e.pinned) {
      final path = e.path;
      if (path != null) deletePin(path);
      e.path = null;
      final copy = resources.unpin(e.seq, sessionEnded: e.ended);
      if (copy != null) p.dropCopy(copy);
      pinsSync.changed();
      return;
    }
    if (!canPin(e)) return;
    resources.beginPin(e.seq);
    final sid = _hubSid(e.sid);
    final r = await portOf(sid)!.fetchClip(sid, e.clip);
    if (_disposed) return;
    if (resources.entry(e.seq) == null) {
      final copy = r.copy;
      if (copy != null) p.dropCopy(copy); // the entry went while we waited
      return;
    }
    final copy = r.copy;
    if (copy != null) {
      resources.pinned(e.seq, copy);
      final path = await p.savePin(copy,
          textDir: data.clipboardDir, fileDir: data.filesClipboardDir, stem: pinStem(e.at, e.title, e.kind));
      if (_disposed) return;
      if (path != null) {
        final now = resources.entry(e.seq);
        if (now == null || !now.pinned) {
          deletePin(path); // unpinned or gone while the file was being written
        } else {
          now.path = path;
          _hintFirstPin();
          pinsSync.changed();
        }
      }
    } else {
      resources.pinFailed(e.seq);
      hint = pinFailureHint(r.error);
      notifyListeners();
    }
  }

  void _hintFirstPin() {
    final marker = File('${data.localDir}/$pinHintMarker');
    try {
      if (marker.existsSync()) return;
      marker.createSync(recursive: true);
    } catch (_) {
      return;
    }
    hint = pinHint;
    notifyListeners();
  }

  /// The hint for a failed pin; the runner's English "unknown clip" never reaches the user.
  static String pinFailureHint(String? reason) =>
      reason == 'unknown clip' ? uiMNow.msClipTooOld : uiMNow.msPinFailed('$reason');

  void cancelTransfer(TransferRow t) {
    final sid = _hubSid(t.sid);
    if (_starts[sid] == t.sid) portOf(sid)?.cancelTransfer(sid, id: t.id); // never a new start's same id
  }

  Future<void> reveal(TransferRow t) async {
    final path = t.path;
    final p = port;
    if (p == null || path == null) return;
    final ok = await p.reveal(path);
    if (_disposed || ok) return;
    hint = uiMNow.msFileGone(t.name);
    notifyListeners();
  }

  /// [view] shows what the app has a page for ([shownByUsWhenSent]).
  Future<void> openTransfer(TransferRow t, {Future<void> Function(ViewFile f)? view}) =>
      _fileAction(t, () async {
        final path = t.path!;
        if (view != null && shownByUsWhenSent(path)) return view(ViewFile(path: path, source: path, device: ''));
        await mobileChannel.openFile(path);
      }, 'openFile');

  Future<void> shareTransfer(TransferRow t) =>
      _fileAction(t, () => mobileChannel.share(t.path!), 'share');

  Future<void> _fileAction(TransferRow t, Future<void> Function() run, String what) async {
    final path = t.path;
    if (path == null || path.isEmpty || !File(path).existsSync()) {
      hint = uiMNow.msFileGone(t.name);
      notifyListeners();
      return;
    }
    try {
      await run();
    } on PlatformException catch (e) {
      if (_disposed) return;
      if (e.code == 'no_app') {
        hint = uiMNow.msNoAppToOpen;
        notifyListeners();
      } else {
        _log('$what failed: ${e.code} ${e.message}');
        if (what == 'openFile') {
          hint = uiMNow.msNotOpened;
          notifyListeners();
        }
      }
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _ownerSeenTick?.cancel();
    ownerSeen?.dispose();
    serviceWatch.dispose();
    adoptDrag.dispose();
    _dropCanvas(); // before the records and the index it watches go
    for (final stop in [..._wakeStops]) {
      stop();
    }
    _revealDrop?.cancel();
    revealing.dispose();
    _hostSuggestTimer?.cancel();
    hostProfiles.dispose();
    ownerFace.dispose();
    for (final t in _screenWaits.values) {
      t.cancel();
    }
    _screenWaits.clear();
    _screenLate.clear();
    for (final t in _otherUserTimers.values) {
      t.cancel();
    }
    _otherUserTimers.clear();
    _loadStale?.cancel();
    for (final t in _tidies.values) {
      t.dispose();
    }
    _tidies.clear();
    for (final f in _termFiles.values) {
      f.dispose();
    }
    for (final o in _fileOpeners.values.followedBy(_listedOpeners.values)) {
      o.dispose();
    }
    copies.dispose();
    _voice?.dispose();
    dictation?.dispose();
    _imeResume?.dispose();
    _clipboardLife?.dispose();
    _settleTimer?.cancel();
    imeIntent?.dispose();
    _voiceKeys.close();
    _voiceEnds.close();
    composerZoom.dispose();
    _scopeChanges.dispose();
    stageSide.dispose();
    waits.dispose();
    appLatch.dispose();
    resources.removeListener(notifyListeners);
    resources.dispose();
    quick.removeListener(notifyListeners);
    hub?.removeListener(_onHub);
    monitor?.removeListener(_onMonitor);
    stateSync?.removeListener(_onStateSync);
    names?.removeListener(_onNames);
    names?.dispose();
    quickSync?.dispose();
    _canvasLife?.dispose();
    canvasIndex.removeListener(notifyListeners);
    projectPms.dispose();
    canvasIndex.dispose(); // stops it first: it lets go of its watches before the records go
    for (final p in [docSync, rulesSync, pinsSync, inputsSync, gatherRecords, whoDir]) {
      stateSync?.parts.remove(p);
      p.dispose();
    }
    if (posReporter case final pos?) {
      stateSync?.parts.remove(pos);
      if (card_menu.onCardAction == pos.onCardAction) card_menu.onCardAction = null;
      pos.dispose();
    }
    profiles.removeListener(_onProfiles);
    _portSub?.cancel();
    _termSub?.cancel();
    _writtenSub?.cancel();
    history.dispose();
    _blockedTimer?.cancel();
    for (final n in _notices.values) {
      n.timer.cancel();
    }
    _desktopTimer?.cancel();
    _cueTimer?.cancel();
    _undoTimer?.cancel();
    _toastTimer?.cancel();
    _flushPositions();
    unawaited(_layout.close());
    for (final t in _unlockBusy.values) {
      t.cancel();
    }
    _unlockBusy.clear();
    _unlockRejected.clear();
    unawaited(_unlockAsks.close());
    for (final t in _retryTimers.values) {
      t.cancel();
    }
    _retryTimers.clear();
    for (final w in _waiting.values) {
      w.timer.cancel();
    }
    for (final r in _reroutes.keys.toList()) {
      _rerouteEnd(r, false);
    }
    for (final r in remote.values) {
      r.dispose();
    }
    super.dispose();
  }
}

/// How long a moved session's new route has to show a picture before the move counts as failed.
const rerouteTimeout = Duration(seconds: 15);

/// One move of a record onto the hub's new link ([MainState.reroute]).
class _Reroute {
  final done = Completer<bool>();
  Timer? timer;

  /// The new session, once it opened, and the path it opened on.
  Object? fresh;
  String? path;
}

class _Waiting {
  _Waiting(this.appName, this.timer);
  final String appName;
  final Timer timer;
}

/// How long the blocked-input hint stays (R14).
const blockedHintFor = Duration(seconds: 1);

/// 「远端正在被 X 操作」 (same words as the host's notice); an unnamed device is 「另一台设备」.
/// On Windows hosts, `elevated` (spec §6.6) and `sas` (spec §7.5) are reserved sentinels; on a Mac, [otherUserBy]
/// (multi-account §4.3), which MainState shows as view only rather than this short hint.
String inputBlockedHint(String by) {
  if (by == otherUserBy) return otherUserViewOnlyText;
  if (by == 'elevated') return elevatedBlockedHint;
  if (by == 'sas') return sasBlockedHint;
  return by.isEmpty ? uiMNow.msRemoteInUse : uiMNow.msRemoteInUseBy(by);
}

/// One start of a hub session in this launch; equal only to itself.
class _Start {
  _Start(this.sid);
  final Object sid;
}

/// "stdin closed" (ended from rApp) and "quit" (its window was closed) are
/// the user's own doing; any other client exit reason is unexpected.
String endedHint(String appName, String? reason) {
  const prefix = 'rapp-client: ';
  final why = reason != null && reason.startsWith(prefix) ? reason.substring(prefix.length) : reason;
  if (takenOver(why)) return uiMNow.msAppSays(appName, disconnectWord(why));
  if (why == null || why == 'stdin closed' || why == 'quit') return uiMNow.msEndedApp(appName);
  if (why.startsWith('host says: ') && why.endsWith(' quit')) return uiMNow.msEndedRemoteQuit(appName);
  if (why == 'connection closed') return uiMNow.msEndedLinkLost(appName);
  if (why == 'GUI did not connect') return uiMNow.msEndedNoGui(appName);
  return uiMNow.msEndedWhy(appName, why);
}

/// What a paste on a terminal stage did ([MainState.termPaste]).
class TermPasted {
  const TermPasted({this.sent = false, this.note});

  /// The clipboard text went to the terminal.
  final bool sent;

  /// Why the paste did not go in, to show on the stage.
  final String? note;
}

/// The line over a following desktop's picture (follow-the-screen spec §4): [text], the way to the other view
/// ([action], 「看 bruce 的桌面」 or 「看屏幕」, null when there is none), and a [command] to copy when the system
/// component is missing.
class ScreenLine {
  const ScreenLine(this.text, {this.action, this.onAction, this.command});
  final String text;
  final String? action;
  final VoidCallback? onAction;
  final String? command;
}

/// The hint after 复位窗口 went out.
String get termResetDone => uiMNow.msTermResetDone;

/// [a], then [b] on the same hint line (「a；b」 in Chinese). [MainState.hint] knows a line that only appends to the shown
/// one by this. A first part that already ends its sentence (English 「.」) takes only the space after the mark.
String hintJoin(String a, String b) {
  final sep = uiMNow.msHintSep, mark = sep.trim();
  if (mark.isNotEmpty && a.endsWith(mark)) return '$a${sep.substring(sep.indexOf(mark) + mark.length)}$b';
  return '$a$sep$b';
}

/// The hint when a 收起 found the terminal not answering (busy, its program's state unknown).
String get parkNoAnswerWords => uiMNow.msParkNoAnswer;

/// How a 收起 went: [busy] — its program works or asks, and nothing was done.
enum ParkOutcome { done, busy, failed }
