// The main window: top bar, stage, and a side panel that overlays the stage.
import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../embed/composer_hotkey.dart';

import 'back_step.dart';
import '../android_update.dart';
import '../canvas/canvas_page.dart';
import '../pages/access_log_section.dart';
import '../pages/android_update_section.dart';
import '../pages/app_lock_section.dart';
import '../data_relocate.dart';
import '../embed/rime_glue.dart';
import '../pages/app_profiles_section.dart';
import '../pages/ios_local_section.dart';
import '../pages/state_section.dart';
import '../pages/sync_section.dart';
import '../pages/global_sections.dart';
import '../pages/local_section.dart';
import '../pages/owner_face_section.dart';
import '../pages/rime_settings_section.dart';
import '../pos/pos_settings_row.dart' show PosSection;
import '../roundtable/knights_window.dart' show openKnights;
import '../push/push_settings_page.dart' show PushSection;
import '../hub_client.dart';
import '../l10n/words.dart';
import '../layout/layout_keys.dart';
import '../layout/layout_stage.dart';
import '../mobile_channel.dart';
import '../platform_caps.dart';
import '../service_client.dart';
import '../service_control.dart';
import '../system_open.dart';
import '../update.dart';
import 'backdrop.dart';
import 'devices_tab.dart';
import 'fullscreen.dart';
import 'log_model.dart';
import 'log_screen.dart';
import '../phone/form.dart' show FormChoice;
import 'main_state.dart';
import 'bar_icon.dart';
import 'native_cover.dart';
import 'needs_you.dart' show NeedsYouAnchor;
import 'scope_keys.dart';
import 'overview.dart';
import 'project_tags.dart' show ScopeToast;
import 'risk_mark.dart' show RiskBar, riskOfCurrent;
import 'side_panel.dart';
import 'stage.dart';
import 'shares_section.dart';
import 'state_service_row.dart';
import 'term_apps.dart' show LocalTermAppsSection;
import 'tokens.dart';
import 'top_bar.dart';
import 'wait_card.dart';
import 'say_bar.dart';

/// Where there is nowhere to open a folder (Android), no opener: the widgets hide their button.
Future<void> Function(String dir)? _folderOpener(BuildContext context) => caps.opensFolders
    ? (dir) async {
        try {
          await _openFolder(dir);
        } catch (e) {
          // A failed share (the zip could not be made, no such folder) is shown, not left as an uncaught error.
          if (context.mounted) {
            sayBar(ScaffoldMessenger.maybeOf(context), context.uiMWords.mainWindowCantOpenFolder);
          }
          debugPrint('rapp: open folder failed: ${e.runtimeType}');
        }
      }
    : null;

/// Opens [dir] in the platform's file manager (iOS / Android: the share sheet).
Future<void> _openFolder(String dir) async {
  if (caps.systemOpen) return mobileChannel.share(dir);
  if (!await openWithSystem(dir, OpenKind.folder)) throw const FileSystemException('cannot open the folder');
}

class MainWindow extends StatefulWidget {
  const MainWindow({
    super.key,
    required this.state,
    required this.monitor,
    required this.control,
    this.relocator,
    required this.fullscreen,
    this.hooks,
    this.rime,
    this.debugPanel,
    this.onBack,
    this.androidUpdate,
    this.formChoice,
  });

  final MainState state;

  /// Null where there is no service (iOS): whether a relay is set then comes from the hub's `access`.
  final ServiceMonitor? monitor;
  final ServiceController? control;
  final DataRelocator? relocator;
  final FullscreenControl fullscreen;

  /// How the update buttons quit rApp (K28).
  final UpdateHooks? hooks;

  /// The built-in input method's settings (iOS only); null elsewhere.
  final RimeGlue? rime;

  /// Android's 调试 panel (key log, frame rate), shown at the top of the log page; null elsewhere.
  final Widget? debugPanel;

  /// Android: the back key's last step, the app goes to the back. Null elsewhere: no back key is taken.
  final Future<void> Function()? onBack;

  /// Android's in-app updater: 全局设置 shows its 版本与升级 and 本机 its dot. Null elsewhere.
  final AndroidUpdate? androidUpdate;

  /// The manual phone/pad choice (spec §5): the 手机界面 button shows while it says so. Null: no such button.
  final FormChoice? formChoice;

  @override
  State<MainWindow> createState() => _MainWindowState();
}

class _MainWindowState extends State<MainWindow> with UnlockAsks<MainWindow> {
  bool _full = false;
  StreamSubscription<bool>? _sub;

  MainState get state => widget.state;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final t = RappTokens.of(context);
    state.setNativeComposerStyle({
      'font_size': t.textSize, 'font_family': t.monoBody ? t.mono : t.font,
      'background_color': t.bg.toARGB32(), 'text_color': t.text.toARGB32(), 'hint_color': t.muted.toARGB32(), 'focus_color': t.on.toARGB32(),
    });
  }

  @override
  void initState() {
    super.initState();
    _sub = widget.fullscreen.changes.listen((v) {
      if (mounted) setState(() => _full = v);
    });
    widget.fullscreen.isFullScreen().then((v) {
      if (mounted) setState(() => _full = v);
    });
    listenUnlockAsks(state);
    state.addListener(_onState);
    _onState();
    widget.monitor?.addListener(_onMonitor);
    if (widget.monitor == null) {
      state.hub?.addListener(_onAccess);
      state.hub?.access().then((_) {}, onError: (_) {});
    }
    // After the first frame: a change notifies MainState's listeners, never during a build.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _onMonitor();
    });
  }

  /// Whether a relay is set lives in the service status; MainState keeps a copy for the device rows and the menu.
  void _onMonitor() {
    final m = widget.monitor;
    if (m != null) state.setRelaySet(m.status?.relaySet ?? false);
  }

  /// The hub's last `access` (no service): null until it answered.
  HubAccess? _access;

  void _onAccess() {
    final a = state.hub?.lastAccess;
    if (a == null || a == _access || !mounted) return;
    final was = _access;
    _access = a;
    state.setRelaySet(a.hasKey);
    // A key set just now (本机's 设置接入, the 还没有设备 card): the device list is asked again.
    if (was != null && !was.hasKey && a.hasKey) state.refreshDevices();
  }

  @override
  void dispose() {
    state.removeListener(_onState);
    _log?.dispose();
    _log = null;
    widget.monitor?.removeListener(_onMonitor);
    state.hub?.removeListener(_onAccess);
    stopUnlockAsks();
    _sub?.cancel();
    super.dispose();
  }

  /// One model per opening of the 日志 screen: made on the first build with `logs` on, disposed when it closes.
  LogModel? _log;

  /// Made (and opened, outside any build) when `logs` turns on; 更多 is hidden without a hub, so it is there.
  void _onState() {
    final hub = state.hub;
    if (state.logs && _log == null && hub != null) {
      _log = LogModel(fetch: (id, q) => hub.logs(id: id, query: q))..open(null);
    }
    final m = _log;
    if (state.logs || m == null) return;
    _log = null;
    // After the rebuild has dropped the screen that listens to it.
    WidgetsBinding.instance.addPostFrameCallback((_) => m.dispose());
  }

  Widget _logScreen() {
    if (_log == null) return const SizedBox.shrink();
    final hosts = state.hub?.hosts ?? const <HubHost>[];
    String label(String id) {
      final p = state.probes[id];
      final name = state.deviceName(id);
      return p == null ? name : '$name，${p.word}';
    }

    return LogScreen(
      key: const Key('log-screen'),
      model: _log!,
      devices: [for (final h in hosts) (h.id, label(h.id), state.lampOf(h.id))],
      onBack: state.closeLogs,
      openFolder: _folderOpener(context),
      logDir: widget.monitor?.status?.logDir ?? '${state.data.root}/logs',
      top: widget.debugPanel,
    );
  }

  Future<void> _setFull(bool on) async {
    await widget.fullscreen.setFullScreen(on);
    if (mounted) setState(() => _full = on);
  }

  void _toggleFull() => _setFull(!_full);

  /// The main area shows the canvas (not the logs over it): its bar is the window's only one then (canvas-top).
  bool get _canvasInMain => !state.logs && state.canvas != null && state.canvasShown;

  void _esc() {
    if (state.corner != null) {
      state.closeCorner();
    } else if (state.panel != null) {
      state.closePanel();
    } else if (state.logs) {
      state.closeLogs();
    } else if (state.canvasShown) {
      state.backFromCanvas();
    } else if (state.overview) {
      state.toggleOverview();
    } else if (state.peekKey != null) {
      // §6.5: Esc nobody else took goes back to the layout, out of a peek or out of zoom.
      state.endPeek();
    } else if (state.layoutZoom) {
      state.toggleLayoutZoom();
    } else if (_full) {
      _setFull(false);
    }
  }

  /// The Android back key: one layer per press (see [backStep]).
  void _back() {
    switch (backStep(
      corner: state.corner != null,
      panel: state.panel != null,
      logs: state.logs,
      composer: state.composerOpen,
      fullscreen: _full,
      overview: state.overview,
    )) {
      case BackStep.closeCorner:
        state.closeCorner();
      case BackStep.closePanel:
        state.closePanel();
      case BackStep.closeLogs:
        state.closeLogs();
      case BackStep.closeComposer:
        state.closeComposer();
      case BackStep.leaveFullscreen:
        _setFull(false);
      case BackStep.toOverview:
        state.toggleOverview();
      case BackStep.toSystem:
        widget.onBack?.call();
    }
  }

  Widget _local() {
    final m = widget.monitor;
    if (!caps.hasService || m == null) return _iosLocal();
    return Column(children: [
      ListenableBuilder(
        listenable: widget.state,
        builder: (context, _) => LocalSection(
          monitor: m,
          control: widget.control,
          data: widget.state.data,
          names: widget.state.names,
          holdGuide: widget.state.firstRunCard,
        ),
      ),
      LocalTermAppsSection(key: const ValueKey('local-term-apps'), state: state),
      if (caps.showsPorts)
        ListenableBuilder(
          listenable: m,
          builder: (context, _) => SharesSection(key: const ValueKey('shares-local'), api: m, online: m.running),
        ),
      ListenableBuilder(
        listenable: m,
        builder: (context, _) => StateServiceRow(
            key: const ValueKey('state-service-local'), api: m, nameOf: state.deviceName, localId: m.status?.id),
      ),
      if (state.stateSync != null) StateSection(sync: state.stateSync!, shareLink: state.shareLinkDoc),
      if (state.stateSync != null)
        SyncSection(
          state: state,
          centers: () async => sinkIds(await m.stateService()),
          turnOff: (id) => m.stateService(to: id, on: false),
        ),
      ListenableBuilder(
        listenable: widget.state,
        builder: (context, _) => AppProfilesSection(store: widget.state.profiles, openFolder: _folderOpener(context)),
      ),
      ListenableBuilder(
        listenable: m,
        builder: (context, _) => AccessLogSection(
          load: m.history,
          logDir: m.status?.logDir,
          openFolder: _folderOpener(context),
          reload: m,
          limit: 5,
          onMore: state.hub == null ? null : state.openLogs,
        ),
      ),
    ]);
  }

  /// No service (iOS): the slim 本机, the app profiles, and an access log nothing writes to (nobody reaches an iPad).
  Widget _iosLocal() {
    final hub = state.hub;
    return Column(children: [
      if (hub != null)
        ListenableBuilder(
          listenable: widget.state,
          builder: (context, _) =>
              IosLocalSection(hub: hub, prefs: state.prefs, onPrefs: state.savePrefs, data: state.data, names: state.names),
        ),
      // Whether the pad found the network's 中心服务 (through its share), as on the desktop's 本机.
      if (state.stateSync != null) StateSection(sync: state.stateSync!, shareLink: state.shareLinkDoc),
      if (state.stateSync != null)
        SyncSection(
          state: state,
          centers: () async => centerIdsOf(hub?.portMaps ?? const []),
          turnOff: hub == null ? null : (id) => hub.stateService(to: id, on: false),
        ),
      ListenableBuilder(
        listenable: widget.state,
        builder: (context, _) => AppProfilesSection(store: widget.state.profiles, openFolder: _folderOpener(context)),
      ),
      AccessLogSection(
        load: () async => const <Map<String, dynamic>>[],
        logDir: '${state.data.root}/logs',
        openFolder: _folderOpener(context),
        limit: 5,
        onMore: state.hub == null ? null : state.openLogs,
      ),
    ]);
  }

  /// 全局设置 with no service (iOS, Android, a computer without one): 应用锁, Android's own 版本与升级 (spec §13.2), then
  /// the built-in input method's 词库, 重新部署 and status while its switch is on. None at all leaves no gap under the
  /// switch.
  Widget? _padSettings(BuildContext context) {
    final blocks = [
      OwnerFaceSection(doc: state.ownerFace, pick: state.canPickOwnerFace ? state.pickOwnerFace : null, name: state.lastCall),
      if (AppLockScope.maybeOf(context) != null) const AppLockSection(),
      if (widget.androidUpdate != null) AndroidUpdateSection(update: widget.androidUpdate!),
      if (widget.rime != null && state.prefs.rimeEnabled) RimeSettingsSection(glue: widget.rime!),
      if (state.posReporter case final pos?) PosSection(reporter: pos),
      if (state.push case final push?) PushSection(push: push),
    ];
    if (blocks.length < 2) return blocks.firstOrNull;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: blocks);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final mac = Platform.isMacOS;
    // Safe areas (iPad spec §7.2): the top bar clears the status bar and the camera side; the stage clears the
    // home bar. The background (the scaffold's) still runs under them. The home bar's inset comes from the view
    // padding: with the soft keyboard up Flutter takes it out of the padding, and the stage never resizes (Z1).
    // On the desktop all of it is 0. Fullscreen (iPad/Duo) lets the stage run to every screen edge, into the
    // rounded corners and under the home bar; the top bar still clears what top inset is left.
    final pad = MediaQuery.paddingOf(context);
    final sides = EdgeInsets.only(left: pad.left, right: pad.right);
    final stagePad = _full
        ? EdgeInsets.zero
        : sides.copyWith(bottom: math.max(pad.bottom, MediaQuery.viewPaddingOf(context).bottom));
    // On macOS only ⌃⌘ chords are rApp's: ⌘[ ⌘] belong to A while the picture has focus.
    final prefixOf = mac
        ? (LogicalKeyboardKey k) => SingleActivator(k, control: true, meta: true)
        : (LogicalKeyboardKey k) => SingleActivator(k, control: true);
    final window = CallbackShortcuts(
      bindings: {
        mac
            ? const SingleActivator(LogicalKeyboardKey.keyF, control: true, meta: true)
            : const SingleActivator(LogicalKeyboardKey.f11): _toggleFull,
        // A held Esc leaves one thing, not the panel and then fullscreen with the key repeat.
        const SingleActivator(LogicalKeyboardKey.escape, includeRepeats: false): _esc,
        // 写作面板快捷键 (Ctrl+Enter unless changed in 全局设置), on every platform: the writing panel's caret
        // (macOS's runner keeps it from A too).
        const ComposerActivator(): state.composerKey,
        // 后退 / 前进 through the sessions viewed here.
        prefixOf(LogicalKeyboardKey.bracketLeft): state.goBack,
        prefixOf(LogicalKeyboardKey.bracketRight): state.goForward,
        // ⌃⌘O: overview; a held chord toggles once.
        if (mac)
          const SingleActivator(LogicalKeyboardKey.keyO, control: true, meta: true, includeRepeats: false):
              state.toggleOverview
        else
          const SingleActivator(LogicalKeyboardKey.keyO, control: true, includeRepeats: false):
              state.toggleOverview,
        // Picture focused or not, ⌃⌘ chords are rApp's, so ⌃⌘D arrives here too.
        // A held chord toggles once, not back and forth with the key repeat.
        if (mac)
          const SingleActivator(LogicalKeyboardKey.keyD, control: true, meta: true, includeRepeats: false):
              state.toggleDetach,
        // ⌃⌘K: 「圆桌骑士」, the round table's own window (rt-mac-pack spec §4.3). Only on the Mac: ⌃K is a shell's.
        if (mac)
          const SingleActivator(LogicalKeyboardKey.keyK, control: true, meta: true, includeRepeats: false): () =>
              unawaited(openKnights(context))
        // Linux: rApp's chord there, Ctrl+Alt+Shift (layout_keys.dart rappChord), plus K (linux-parity #7).
        else if (Platform.isLinux)
          const SingleActivator(LogicalKeyboardKey.keyK, control: true, alt: true, shift: true, includeRepeats: false): () =>
              unawaited(openKnights(context)),
      },
      child: Focus(
        autofocus: true,
        // The layout's keys (D15) that bubbled up: the macOS picture and the terminal let them through. A picture
        // that would send them to A takes them first (see Picture).
        onKeyEvent: (_, e) =>
            layoutShortcut(e, state) || scopeShortcut(e, state) ? KeyEventResult.handled : KeyEventResult.ignored,
        child: Scaffold(
          // Z1: the soft keyboard covers the stage; the stage never resizes for it (A's windows keep their size).
          resizeToAvoidBottomInset: false,
          backgroundColor: t.bg,
          body: Backdrop(
            theme: state.prefs.theme,
            child: Column(children: [
              // Over a canvas the window's bar steps aside: the canvas's bar is the only one, as on a phone, and
              // carries the panel, 需要你 and fullscreen (canvas-top). The top inset stays.
              ListenableBuilder(
                listenable: state,
                builder: (context, _) => Padding(
                  padding: sides.copyWith(top: pad.top),
                  child: _canvasInMain
                      ? const SizedBox(width: double.infinity)
                      : _Blur(state: state, child: TopBar(
                          state: state,
                          fullscreen: _full,
                          onToggleFullscreen: widget.fullscreen is NoFullscreen ? null : _toggleFull,
                          formChoice: widget.formChoice,
                        )),
                ),
              ),
              ListenableBuilder(
                listenable: state,
                builder: (context, _) => _canvasInMain
                    ? const SizedBox.shrink()
                    : Padding(padding: sides, child: _Blur(state: state, child: _NarrowHint(state: state))),
              ),
              // 外部风险 (external-risk spec §3.3): across the top of a session marked so, while it is on show.
              ListenableBuilder(
                listenable: state,
                builder: (context, _) {
                  final shown = !state.logs && !state.overview && !(state.canvas != null && state.canvasShown);
                  final risk = shown ? riskOfCurrent(state) : null;
                  return risk == null ? const SizedBox.shrink() : Padding(padding: sides, child: RiskBar(kind: risk));
                },
              ),
              Expanded(
                child: Padding(
                  padding: stagePad,
                  child: ListenableBuilder(
                    listenable: state,
                    builder: (context, _) {
                      final open = state.panel != null;
                      return Stack(children: [
                        Positioned.fill(
                          child: state.logs
                                  ? _logScreen()
                              : state.canvas != null && state.canvasShown
                                  // The project's canvas fills the main area (canvas plan C1). The side panel
                                  // and the top bar's popovers are not routes: a web view over Flutter (Windows,
                                  // Linux) hides while they are up, or it would cover them.
                                  ? NativeCover.also(
                                      covered: open || state.corner != null,
                                      child: CanvasPage(
                                        state: state,
                                        controller: state.canvas!,
                                        host: CanvasHost.embedded,
                                        onEnter: (_, device, term, name) =>
                                            state.enterCanvasTerm(device, term, name),
                                        onBack: state.backFromCanvas,
                                        barLeading: [
                                          barIcon(
                                            key: const Key('panel-button'),
                                            icon: Icons.view_sidebar_outlined,
                                            tip: context.uiMWords.topBarPanel,
                                            onTap: state.togglePanel,
                                          ),
                                        ],
                                        barTrailing: [
                                          if (state.hub != null) NeedsYouAnchor(state: state),
                                          if (widget.fullscreen is! NoFullscreen)
                                            barIcon(
                                              key: const Key('fullscreen-button'),
                                              icon: _full ? Icons.fullscreen_exit : Icons.fullscreen,
                                              tip: _full
                                                  ? context.uiMWords.topBarExitFullscreen
                                                  : context.uiMWords.topBarEnterFullscreen,
                                              onTap: _toggleFull,
                                            ),
                                        ],
                                      ),
                                    )
                              : state.overview
                                  ? Overview(state: state, monitor: widget.monitor)
                                  // A loaded layout's grid; a peek (§6.5) shows on the single stage, its actions
                                  // in the session's ⋯ menu under 布局.
                                  : state.loadedLayout == null || state.peekKey != null
                                      ? Stage(state: state, fullscreen: _full)
                                      : LayoutStage(state, fullscreen: _full, onReopen: (n) => state.reopenCell(n)),
                        ),
                        if (open)
                          Positioned.fill(
                            child: _Blur(
                              state: state,
                              child: GestureDetector(
                                key: const Key('scrim'),
                                behavior: HitTestBehavior.opaque,
                                onTap: state.closePanel,
                                // Paper: no dimming layer (nothing see-through); the scrim still takes the tap.
                                child: ColoredBox(color: t.eink ? Colors.transparent : t.bg.withValues(alpha: .6)),
                              ),
                            ),
                          ),
                        if (open)
                          Positioned(
                            left: 0,
                            top: 0,
                            bottom: 0,
                            child: _Blur(
                              state: state,
                              child: SidePanel(
                                state: state,
                                // 应用锁, 版本升级 and 数据目录 sit in 全局设置, not on 本机 (no service: [_padSettings]).
                                settings: widget.androidUpdate != null || !caps.hasService || widget.monitor == null
                                    ? _padSettings(context)
                                    : ListenableBuilder(
                                        listenable: state,
                                        builder: (context, _) => GlobalSections(
                                          monitor: widget.monitor!,
                                          data: state.data,
                                          relocate: widget.relocator,
                                          hooks: widget.hooks,
                                          stateSync: state.stateSync,
                                          shareLink: state.shareLinkDoc,
                                          pos: state.posReporter,
                                          ownerFace: state.ownerFace,
                                          pickOwnerFace: state.canPickOwnerFace ? state.pickOwnerFace : null,
                                          ownerName: state.lastCall,
                                        ),
                                      ),
                                // The shell never pops anything up for an update: just the dot (K27).
                                devicesTab: ListenableBuilder(
                                  listenable: Listenable.merge([widget.monitor, widget.androidUpdate]),
                                  builder: (context, _) => DevicesTab(
                                    state: state,
                                    local: _local(),
                                    localBadge: caps.onlineUpdate && updateBadge(widget.monitor?.status?.update) ||
                                        (widget.androidUpdate?.badge ?? false),
                                    shares: caps.showsPorts ? widget.monitor : null,
                                    serviceSwitch: widget.monitor ?? state.hub,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        // 「<名字> 已移出 <项目> · 撤销」 (scope spec §5.1).
                        Positioned(
                          left: 0,
                          right: 0,
                          bottom: 16,
                          child: Center(child: ScopeToast(state: state)),
                        ),
                        // On top of everything on the stage (the side panel too: a shell opens from there).
                        Positioned.fill(key: const Key('wait-card-layer'), child: WaitCard(waits: state.waits)),
                      ]);
                    },
                  ),
                ),
              ),
            ]),
          ),
        ),
      ),
    );
    if (widget.onBack == null) return window;
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) _back();
      },
      child: window,
    );
  }
}

/// A press anywhere on [child] takes keyboard focus off the picture (R24); the press still
/// reaches [child].
class _Blur extends StatelessWidget {
  const _Blur({required this.state, required this.child});
  final MainState state;
  final Widget child;

  @override
  Widget build(BuildContext context) => Listener(
        behavior: HitTestBehavior.translucent,
        onPointerDown: (_) => state.blurPicture(),
        child: child,
      );
}

/// Below 480px the top bar hides the hint; show it here instead.
class _NarrowHint extends StatelessWidget {
  const _NarrowHint({required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    if (MediaQuery.sizeOf(context).width >= 480) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) => state.hint.isEmpty
          ? const SizedBox.shrink()
          : Container(
              width: double.infinity,
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
              child: Text(
                state.hint,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(color: t.muted),
              ),
            ),
    );
  }
}
