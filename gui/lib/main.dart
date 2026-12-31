// rApp GUI entry: the client manager, or the connection manager with `--cm`.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show MethodChannel, rootBundle;
import 'package:tray_manager/tray_manager.dart';
import 'package:window_manager/window_manager.dart';

import 'app_lock/app_lock.dart';
import 'app_lock/system_auth.dart';
import 'app_lock/away.dart';
import 'app_lock/idle.dart';
import 'app_lock/lock_screen.dart';
import 'app_lock/wipe_flow.dart';
import 'cm_page.dart';
import 'embed/dictation.dart';
import 'embed/desktop_shell.dart';
import 'embed/session_host.dart';
import 'embed/session_port.dart';
import 'embed/state_rules.dart';
import 'embed/voice_serve.dart';
import 'model_tier.dart';
import 'embed/worker_session_port.dart';
import 'embed/session_link.dart';
import 'embed/linux_session_host.dart';
import 'chat/chat_project_names.dart';
import 'host_profile_model.dart';
import 'hub_client.dart';
import 'l10n/language.dart';
import 'l10n/root/root_now.dart';
import 'l10n/words.dart';
import 'loopback_http.dart';
import 'platform_caps.dart';
import 'update.dart';
import 'pages/app_lock_section.dart';
import 'pages/local_section.dart';
import 'data_dir.dart';
import 'data_relocate.dart';
import 'dock_channel.dart';
import 'paths.dart';
import 'quit_gate.dart';
import 'roundtable/knights_window.dart' show checkKnightsOnStart, wireKnights;
import 'service_client.dart';
import 'service_control.dart';
import 'term/attach_source.dart';
import 'term/attach_source_mac.dart';
import 'term/term_session_port.dart';
import 'ui/app_profile_store.dart';
import 'ui/fullscreen.dart';
import 'ui/host_settings_page.dart';
import 'tray_menu.dart';
import 'state/device_names.dart';
import 'state/refresh_on.dart';
import 'state/state_sync.dart';
import 'ui/main_state.dart';
import 'ui/main_window.dart';
import 'ui/service_bar.dart' show serviceTrayLine;
import 'quick/quick_prefs.dart';
import 'quick/quick_sync.dart';
import 'ui/prefs.dart';
import 'ui/system_font.dart';
import 'main_android.dart';
import 'main_ios.dart';
import 'phone/form.dart' show phoneFormWanted;
import 'phone/phone_nav.dart';
import 'phone/phone_shell.dart' show phoneFormSwitch;
import 'ui/tokens.dart';
import 'ui/window_front.dart';
import 'ui/controls.dart';
import 'term/lease.dart' show leaseApiFor;
import 'view/view_ask.dart' show showAsked;
import 'view/web_page.dart' show linkLeases, thisDeviceId;
import 'voice_ime.dart';
import 'ui/popup_motion.dart';
import 'view/reader.dart' show startDeskReader;

/// Builds the platform's embedded session port and terminal port for [platformCaps].
({SessionPort? port, TermSessionPort? termPort}) buildSessionPorts({
  required PlatformCaps platformCaps,
  required String bin,
  required String os,
  required DataDir Function() data,
}) {
  // The data root can move: asked each time.
  TermSessionPort termPort(AttachSource source) => TermSessionPort(
      source: source, pasted: () => data().pastedDir, denied: () => deniedPlaces(Platform.environment, os, data()));
  if (platformCaps.workerSessions) {
    final shell = DesktopShell.forCaps(platformCaps);
    final sessionExe = findBinary('rapp-session', bin, os) ??
        shell.join(bin, os == 'windows' ? 'rapp-session.exe' : 'rapp-session');
    final SessionHost host =
        shell is WindowsDesktopShell ? WindowsSessionHost(shell: shell) : LinuxSessionHost();
    return (
      port: WorkerSessionPort(ProcessSessionLinks(sessionExe), host),
      termPort: termPort(HostAttachSource(host)),
    );
  }
  if (platformCaps.hasService) {
    return (port: ChannelSessionPort(), termPort: termPort(const MacAttachSource()));
  }
  return (port: null, termPort: null);
}

Future<void> main(List<String> args) async {
  HttpOverrides.global = LoopbackDirectHttpOverrides();
  if (Platform.isIOS) return mainIos();
  if (Platform.isAndroid) return mainAndroid();
  WidgetsFlutterBinding.ensureInitialized();
  await windowManager.ensureInitialized();
  final env = Platform.environment;
  final os = Platform.operatingSystem;
  final root = dataRoot(env, os);
  try {
    prepareDataDir(root, legacyDir(env, os));
  } catch (e) {
    stderr.writeln('rapp: 数据目录 $root: $e');
  }
  final data = DataDir(root, os: os);
  final textSize = await systemTextSize();
  // The token follows the current root: `state.data` once the window exists, `data` before.
  MainState? mainState;
  final monitor = ServiceMonitor(
      readToken: tokenFileReader(() => (mainState?.data ?? data).localDir),
      readOwner: ownerFileReader(() => (mainState?.data ?? data).localDir),
      readPort: ipcPortReader(() => (mainState?.data ?? data).localDir),
      // `rapp voice` records in the main window's process only, never in the connection window's (rapp-voice spec §5).
      voiceServe: args.contains('--cm') ? null : VoiceServe(voice: () => mainState?.voice, log: stderr.writeln))
    ..start();

  if (args.contains('--cm')) {
    await _showWindow(const Size(400, 320), rootNow.mainCmTitle);
    await windowManager.setPreventClose(true);
    // Linux retains this window for reuse while the main GUI is alive. Closing
    // it must not tear down an engine's GL context in the shared process.
    void closeCm() {
      if (caps.desktopChannel != null) {
        DesktopShell.forCaps(caps).closeWindow();
      } else {
        exit(0);
      }
    }
    windowManager.addListener(_QuitOnClose(closeCm));
    // An install waits for every rApp window to close, this one included.
    monitor.addListener(() {
      if (monitor.status?.update?.quitGui == true) closeCm();
    });
    runApp(_App(textSize: textSize, home: CmPage(monitor: monitor, onQuit: closeCm)));
    return;
  }

  final bin = binDir(env, Platform.resolvedExecutable);
  HubClient? hub;
  String? hubError;
  final hubExe = findBinary('rapp-hub', bin, os);
  if (hubExe == null) {
    hubError = rootNow.mainHubNotFound(bin);
  } else {
    try {
      hub = HubClient(await ProcessHubTransport.start(hubExe))
        // A hub that exits by itself comes back, and the sessions with it (awake spec §3.2 A).
        ..respawn = () => ProcessHubTransport.start(hubExe);
    } catch (e) {
      hubError = 'failed to start rapp-hub: $e';
    }
  }
  final serviceExe = findBinary('rapp-service', bin, os);
  final control = serviceExe == null ? null : ServiceController(serviceExe: serviceExe, env: env);
  // Linux: no package step installs the user service, so the first open does (the Mac's pkg does it on install).
  if (control != null && !args.contains('--cm')) {
    unawaited(control.firstStart().then((e) {
      if (e != null) stderr.writeln('rapp: service first start: $e');
    }));
  }

  final prefs = UiPrefs.load(data.prefsDir() ?? data.localDir);
  // The 快捷区 docs: quick.json, built from gui.json's phrases the first time; memory only without a device id.
  final quick = QuickPrefs.load(data.prefsDir(), legacy: prefs.phrases);
  final built = buildSessionPorts(platformCaps: caps, bin: bin, os: os, data: () => mainState?.data ?? data);
  built.termPort?.emptySending();
  if (Platform.isMacOS || Platform.isLinux || Platform.isWindows) FileDrops().listen();
  // Markdown in the reader page on a computer that has a web view for it (SF-261228-01).
  unawaited(startDeskReader());
  SessionPort? port;
  var doubleClick = const Duration(milliseconds: 500);
  if (built.port != null) {
    try {
      final p = built.port!;
      doubleClick = Duration(milliseconds: await p.init());
      port = p;
    } catch (e) {
      stderr.writeln('rapp: embedded sessions unavailable: $e');
    }
  }
  String? builtin;
  try {
    builtin = await rootBundle.loadString('assets/app_profiles.json');
  } catch (_) {}
  String? builtinRules;
  try {
    builtinRules = await rootBundle.loadString('assets/state_rules.json');
  } catch (_) {}
  try {
    ModelTable.current = ModelTable.parse(await rootBundle.loadString('assets/model_tiers.json'));
  } catch (_) {}
  final quickSync = QuickSync(prefs: quick, localDir: data.localDir, device: data.deviceId(), host: monitor.stateHost);
  // The computer's own name goes up from rapp-service; here the names are only read.
  final names = DeviceNames(localDir: data.localDir, selfId: data.deviceId(), putSelf: false);
  final stateSync = StateSync(localDir: data.localDir, find: monitor.stateUrl, quick: quickSync, names: names)..start();
  // The service may connect after the first look: look again when it does.
  refreshStateOn(monitor, () => monitor.running, stateSync);
  final state = MainState(
      stateSync: stateSync,
      names: names,
      hub: hub,
      hubError: hubError,
      data: data,
      prefs: prefs,
      quick: quick,
      quickSync: quickSync,
      port: port,
      termPort: port == null ? null : built.termPort,
      doubleClick: doubleClick,
      profiles: AppProfileStore.load(data.sharedDir, builtin),
      stateRules: await StateRulesLibrary.load(data, builtinRules),
      builtinStateRules: builtinRules,
      monitor: monitor,
      dictation: Platform.isMacOS || Platform.isWindows ? Dictation() : null,
      voiceIme: await voiceImeInstalled(env, os),
      windowFront: WindowFront(),
      log: stderr.writeln);
  mainState = state;
  // `rapp wipe` runs on after the app quit (清除并退出, a public computer closed): what it could not do is said now.
  if (takeWipeResult(platformConfigDir(env, os)) case final left?) state.say(lastWipeText(left));
  // The app lock (app-lock spec): the hub keeps its rules; while it is locked nothing goes to a remote. Without a hub
  // there is nothing to check a password with, and nothing to reach either.
  final appLock = hub == null ? null : AppLock(hub, touch: false, auth: defaultSystemAuth());
  AwayWatch? away;
  if (appLock != null) {
    // A public computer keeps no remote passwords: those remembered are forgotten the moment it is one.
    void gate() {
      state.setAppLocked(appLock.blocked);
      unawaited(state.unlockStore.setPublic(appLock.public).catchError((Object e) => stderr.writeln('rapp: 记住的密码: $e')));
    }
    appLock.addListener(gate);
    gate();
    unawaited(appLock.refresh());
    // Back from away (the window restored, the screen or the system awake): the devices that dropped connect again.
    away = AwayWatch(appLock, onBack: state.devicesBack)..listen();
    // 汇报位置 takes no fix while the screen is locked or the window is away (pos report spec §6).
    final watch = away;
    state.systemAway = () => watch.away;
    watchInput(appLock);
  }
  // A tapped link to another device's own address leases its port through the service, else the hub (localhost-lease spec).
  linkLeases = leaseApiFor(hub: hub, monitor: monitor);
  thisDeviceId = () => state.data.deviceId();
  // Native window visibility: macOS occlusion, Linux mapping/minimization.
  const MethodChannel('rapp/system').setMethodCallHandler((call) async {
    final visible = call.arguments;
    if (call.method == 'visible' && visible is bool) {
      state.mainVisible = visible;
      // Minimized or hidden is away (Windows, Linux); the macOS runner says that itself, covered not counting.
      if (!Platform.isMacOS) away?.set('window', !visible);
    }
  });
  // rApp opens on the overview (全景): every device and project at a glance. Opening an app leaves it.
  state.overview = true;
  await _showWindow(const Size(1194, 834), 'rApp');
  if (prefs.startFullscreen) await WindowManagerFullscreen().setFullScreen(true);
  await windowManager.setPreventClose(true);
  final shell = _Shell(hub, port, state, lock: appLock, cli: findWipeCli(bin, os, self: Platform.resolvedExecutable));
  // 「圆桌骑士 ›」 in the needs-you list: the round table's own window, where this computer can have it (rt-mac-pack).
  wireKnights(() => shell.navigatorKey.currentContext);
  // After a start (an update restarts rApp): an old copy of that window still open is told about (rt-update).
  unawaited(checkKnightsOnStart(() => shell.navigatorKey.currentContext));
  // The wipe falls due (a public computer's last wrong password, or its last run ended without the wipe): wipe, once
  // as it falls due. It may have before this listener was there.
  if (appLock != null) wipeWhenDue(appLock, shell.wipe);
  windowManager.addListener(shell);
  trayManager.addListener(shell);
  await shell.setupTray();
  // The service installs once the GUI is gone (cli-update §5.2): it asks, the GUI quits without asking.
  void quitIfAsked() {
    if (monitor.status?.update?.quitGui == true) shell._quitNow();
  }
  monitor.addListener(quitIfAsked);
  // The first status may have come in while the window was being set up.
  quitIfAsked();
  void reportWindows() => monitor.setGuiWindows(remoteWindows(hub?.sessions ?? const []));
  hub?.addListener(reportWindows);
  reportWindows();

  // Built once: a MainWindow per build would make a WindowManagerFullscreen (a windowManager listener) per unfold.
  final phoneNav = phoneFormWanted(env) ? PhoneNav(state) : null;
  final mainWindow = MainWindow(
    formChoice: phoneNav?.form,
    state: state,
    monitor: monitor,
    control: control,
    relocator: DataRelocator(
      env: env,
      os: os,
      restartService: () async =>
          control == null ? rootNow.mainNoService : await control.run(ServiceAction.restart),
      setHubHome: (d) async => await hub?.setHome(d),
      state: state,
    ),
    fullscreen: WindowManagerFullscreen(),
    hooks: UpdateHooks(
      confirmQuit: shell._askUpgrade,
      quitNow: shell._quitNow,
    ),
  );
  runApp(_App(
    textSize: textSize,
    navigatorKey: shell.navigatorKey,
    onLanguage: shell._updateMenu,
    state: state,
    lock: appLock,
    wipe: shell.wipe,
    // Off by default; RAPP_PHONE_FORM=1 puts the form switch in MaterialApp.home (R25), under the root Navigator.
    home: phoneFormWanted(env)
        ? phoneFormSwitch(state: state, nav: phoneNav!, data: state.data, pad: (_) => mainWindow)
        : mainWindow,
  ));
  // `rapp view` (rapp-view spec §6): from now on this window shows what programs on this computer ask it to.
  monitor.takeViews((ask) async {
    final ctx = shell.navigatorKey.currentContext;
    if (ctx == null || !ctx.mounted) return {'ok': false, 'code': 'failed'};
    return showAsked(ctx, ask, front: shell._show, locked: state.appLocked);
  });
}

Future<void> _showWindow(Size size, String title) => windowManager.waitUntilReadyToShow(
      WindowOptions(size: size, minimumSize: const Size(360, 260), title: title, center: true),
      () async {
        await windowManager.show();
        await windowManager.focus();
      },
    );

class _App extends StatelessWidget {
  const _App(
      {required this.home, required this.textSize, this.navigatorKey, this.state, this.lock, this.wipe, this.onLanguage});
  final Widget home;
  final double textSize;
  final MainState? state;

  /// Over everything, the root Navigator included: its pages and dialogs are behind the lock screen too.
  final AppLock? lock;

  /// 忘了密码, 清除并退出: wipes this computer and quits.
  final Future<void> Function()? wipe;
  final GlobalKey<NavigatorState>? navigatorKey;

  /// The language shown changed (picked in 设置 › 语言, or the system's while it is followed): the tray and Dock menus,
  /// made outside a widget ([rootNow]), are built again.
  final VoidCallback? onLanguage;

  @override
  Widget build(BuildContext context) {
    final st = state;
    if (st == null) {
      return MaterialApp(
        title: 'rApp',
        debugShowCheckedModeBanner: false,
        localeListResolutionCallback: resolveLocales,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(RappTheme.matrix, textSize: textSize),
        themeMode: ThemeMode.dark,
        home: home,
      );
    }
    return ListenableBuilder(
      listenable: st,
      builder: (context, _) => MaterialApp(
        title: 'rApp',
        navigatorKey: navigatorKey,
        debugShowCheckedModeBanner: false,
        // 设置 › 语言, or the system's (i18n spec §3).
        locale: appLocale(st.prefs.language),
        localeListResolutionCallback: resolveLocales,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(st.prefs.theme, textSize: textSize),
        themeMode: ThemeMode.dark,
        // Above the root Navigator: the Host badges and the pages they push (设置, 档案) read them.
        builder: (context, child) {
          // Here the language is already resolved ([resolveLocales] ran): once per change, after this frame.
          final shown = currentLanguage;
          if (shown != _menuLanguage) {
            _menuLanguage = shown;
            if (onLanguage case final f?) WidgetsBinding.instance.addPostFrameCallback((_) => f());
          }
          final app = HostProfilesScope(
            profiles: st.hostProfiles,
            child: HostSettingsScope(
                link: MainStateHostLink(st), child: ChatProjectNames(nameOf: st.projectNameOf, child: child!)),
          );
          final l = lock;
          final w = wipe;
          // Paper: no motion for show, bold words (paperMedia), over the lock screen too.
          if (l == null || w == null) return paperScope(context, st.prefs.theme, app);
          return paperScope(context, st.prefs.theme,
              LockGate(lock: l, onForgot: w, onWipe: w, child: AppLockScope(lock: l, wipe: w, child: app)));
        },
        home: home,
      ),
    );
  }
}

/// The language the tray and Dock menus were last built in ([_App.onLanguage]).
AppLanguage? _menuLanguage;

class _QuitOnClose with WindowListener {
  _QuitOnClose(this.onClose);
  final VoidCallback onClose;
  @override
  void onWindowClose() => onClose();
}

/// Close hides the window; the tray menu has 显示 / 退出. On macOS the Dock menu lists the same
/// sessions and 常用, and ⌘Q / the Dock's 退出 ask first like the tray's 退出. On a public computer closing and quitting
/// wipe ([wipe]).
class _Shell with WindowListener, TrayListener {
  _Shell(this.hub, this.port, this.state, {this.lock, this.cli});
  final SessionPort? port;
  final HubClient? hub;
  final MainState state;
  final AppLock? lock;

  /// The `rapp` command that wipes ([findWipeCli]); null: none found, and nothing can be wiped from here.
  final String? cli;
  final navigatorKey = GlobalKey<NavigatorState>();
  String? _trayShape;
  String? _dockShape;
  bool _trayReady = false;
  DockChannel? _dock;
  /// One quit (or upgrade) confirmation on screen at a time; a second request is dropped.
  final _asking = OneAtATime();

  Future<void> setupTray() async {
    if (Platform.isMacOS) {
      _dock = DockChannel(onClick: _menuClick, onQuitRequested: _dockQuit);
    }
    try {
      // Only the Mac's menu bar recolours a template picture; elsewhere it is drawn as it is.
      await trayManager.setIcon(caps.trayIcon, isTemplate: Platform.isMacOS);
      // tray_manager does not implement setToolTip on Linux.
      if (!Platform.isLinux) await trayManager.setToolTip('rApp');
      _trayReady = true;
    } catch (e) {
      stderr.writeln('rapp: tray unavailable: $e');
    }
    // The Dock does not depend on the tray: a tray that failed must not leave the Dock menu out.
    if (!_trayReady && _dock == null) return;
    await _updateMenu();
    state.addListener(_updateMenu);
  }

  /// 公共服务连不上: the tray's and the Dock's small mark, a line on top of their menus while the bar is up or put
  /// away (spec 2026-12-18-rapp-service-down-banner §3.4); it goes when the service is back.
  List<MenuItem> _serviceItems() {
    final line = serviceTrayLine(state.serviceWatch);
    return line == null ? const [] : [MenuItem(key: 'service-down', label: line, disabled: true), MenuItem.separator()];
  }

  static String _shapeOf(List<MenuItem> items) =>
      [for (final i in items) '${i.type}|${i.key}|${i.label}|${i.disabled}'].join('\n');

  /// Both menus list the open sessions and the idle 常用 by host; each is rebuilt only when it changes.
  Future<void> _updateMenu() async {
    final favorites =
        menuFavorites(state.favorites, hostName: state.deviceName, offline: state.deviceOffline);
    if (_trayReady) {
      final items = [..._serviceItems(), ...trayItems(state.entries, favorites: favorites, folded: state.prefs.foldedDevices)];
      final shape = _shapeOf(items);
      if (shape != _trayShape) {
        _trayShape = shape;
        try {
          await trayManager.setContextMenu(Menu(items: items));
        } catch (e) {
          stderr.writeln('rapp: tray menu: $e');
        }
      }
    }
    final dock = _dock;
    if (dock != null) {
      final items = [..._serviceItems(), ...dockItems(state.entries, favorites: favorites, folded: state.prefs.foldedDevices)];
      final shape = _shapeOf(items);
      if (shape != _dockShape) {
        _dockShape = shape;
        try {
          await dock.setMenu(items);
        } catch (e) {
          stderr.writeln('rapp: dock menu: $e');
        }
      }
    }
  }

  /// A tray or Dock item ([menuClick]).
  void _menuClick(String? key) => menuClick(state, key, show: _show, quit: _quit);

  /// ⌘Q or the Dock's 退出: asks like the tray's 退出, then lets the native side terminate.
  Future<void> _dockQuit() async {
    if (!await _askQuit()) return;
    if (_public) return _wipeAndQuit();
    await state.flushLayout(); // the native side ends the process: a layout edit of the last second goes first
    await _dock?.confirmQuit();
  }

  bool get _public => lock?.public ?? false;

  @override
  void onWindowClose() =>
      closeWindow(public: _public, hide: _hide, wipe: _wipeAndQuit, quit: _trayReady || _dock != null ? null : _quit);

  void _hide() {
    if (caps.desktopChannel != null) {
      DesktopShell.forCaps(caps).hideWindow();
    } else {
      windowManager.hide();
    }
  }

  @override
  void onTrayIconMouseDown() => trayManager.popUpContextMenu();

  @override
  void onTrayIconRightMouseDown() => trayManager.popUpContextMenu();

  @override
  void onTrayMenuItemClick(MenuItem item) => _menuClick(item.key);

  Future<void> _show() async {
    await windowManager.show();
    await windowManager.focus();
  }

  int get openWindows => hub?.sessions.length ?? 0;

  Future<void> _quit() async {
    if (await _askQuit()) await (_public ? _wipeAndQuit() : _quitNow());
  }

  /// The quit confirmation, shown once at a time: false for a request while one is already up.
  Future<bool> _askQuit() => _asking.ask(() => _confirmQuit(upgrade: false));

  /// The upgrade's confirmation, behind the same gate as quitting.
  Future<bool> _askUpgrade() => _asking.ask(() => _confirmQuit(upgrade: true));

  /// True straight away when no remote window is open; otherwise asks. Not while locked: the question would sit behind
  /// the lock screen, where nobody can answer it, and quitting sends nothing anywhere.
  Future<bool> _confirmQuit({required bool upgrade}) async {
    if (openWindows == 0 || state.appLocked) return true;
    await _show();
    final ctx = navigatorKey.currentContext;
    if (ctx == null || !ctx.mounted) return false;
    final w = ctx.rootWords, n = openWindows;
    final title = upgrade ? w.mainUpgradeTitle : w.mainQuitTitle;
    final body = upgrade ? w.mainUpgradeBody(n) : w.mainQuitBody(n);
    final ok = upgrade ? w.mainUpgradeOk : w.mainQuitOk;
    final yes = await showDialog<bool>(
      context: ctx,
      animationStyle: popupMotion(ctx),
      builder: (c) => AlertDialog(
        title: Text(title),
        content: Text(body),
        actions: [
          RappButton.quiet(label: c.commonWords.cancel, onPressed: () => Navigator.pop(c, false)),
          RappButton.primary(label: ok, onPressed: () => Navigator.pop(c, true)),
        ],
      ),
    );
    return yes == true;
  }

  var _quitting = false;

  /// Once: the service's `quit_gui` and the GUI's own upgrade can both ask for it.
  Future<void> _quitNow() async {
    if (_quitting) return;
    _quitting = true;
    await state.flushLayout(); // exit(0) skips dispose: write the layout saves still waiting
    await _stop();
    exit(0);
  }

  Future<void> _stop() async {
    port?.dispose();
    state.termPort?.dispose();
    await hub?.shutdown(); // hub closes its clients on stdin EOF
    await trayManager.destroy();
  }

  /// 忘了密码, 清除并退出, a public computer's last wrong password or a run of it that ended unwiped: forgets the
  /// remembered passwords, stops the hub and sessions (the layout is not saved: it is about to go), hands over to
  /// `rapp wipe --yes` and quits. Once at a time. One that cannot start (no command found) leaves the app as it was,
  /// and the lock screen and 应用锁 say 「没清掉：…」.
  late final Future<void> Function() wipe = oneWipe(
    () => startWipe(
      unlock: state.unlockStore,
      wipe: handOverWipe(
        cli: cli,
        stop: () async {
          _quitting = true;
          await _stop();
        },
        log: _loud,
      ),
      exit: () => exit(0),
      log: _loud,
    ),
    failed: (e) {
      _loud('没清掉：${wipeWhy(e)}');
      lock?.wipeFailed(wipeWhy(e));
    },
  );

  static void _loud(String s) => stderr.writeln('rapp: !!! $s');

  /// A public computer closed or quit: the wipe, and when that cannot start, the app still goes (said loudly).
  Future<void> _wipeAndQuit() async {
    await wipe();
    _loud('公共电脑没清除就退出了：本机 rApp 数据还在');
    await _quitNow();
  }
}
