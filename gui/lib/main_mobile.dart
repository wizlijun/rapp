// What the iOS and Android entries share: the hub runs in the app over dart:ffi, there is no service, tray or window
// manager. The relay and key are typed into the app at run time (AccessSetup), never built in. The entry gives the
// channel and the pieces that differ (hub library, session port, input method, system mark).
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show MethodChannel, rootBundle;

import 'android_channel.dart';
import 'android_update.dart';
import 'char_table/cache.dart';
import 'char_table/entry.dart';
import 'ios_channel.dart';
import 'l10n/pages/pages_now.dart';
import 'push/push_coordinator.dart';
import 'push/push_gateway.dart';
import 'push/push_native.dart';
import 'push/push_settings.dart' show pushPhoneFile;
import 'l10n/language.dart';
import 'l10n/root/root_now.dart';
import 'app_lock/app_lock.dart';
import 'app_lock/system_auth.dart';
import 'app_lock/away.dart';
import 'app_lock/idle.dart';
import 'app_lock/lock_screen.dart';
import 'app_lock/wipe_flow.dart';
import 'data_dir.dart';
import 'demo/demo_mode.dart';
import 'embed/local_ime.dart';
import 'embed/rime_glue.dart';
import 'embed/session_port.dart';
import 'embed/voice_input.dart';
import 'embed/state_rules.dart';
import 'model_tier.dart';
import 'chat/chat_project_names.dart';
import 'host_profile_model.dart';
import 'hub_client.dart';
import 'mobile_channel.dart';
import 'mobile_id_change.dart';
import 'pages/app_lock_section.dart';
import 'pages/sec_page.dart' show openSecPage;
import 'pages/sec_source.dart' show secSourceOf;
import 'paths.dart';
import 'keyboard_attached.dart' show watchKeyboardAttached;
import 'platform_caps.dart' show watchHardwareKeys;
import 'term/attach_source_mobile.dart';
import 'term/term_session_port.dart';
import 'ui/app_profile_store.dart';
import 'ui/background.dart';
import 'ui/device_os.dart';
import 'ui/fullscreen.dart';
import 'ui/host_settings_page.dart';
import 'state/device_names.dart';
import 'state/refresh_on.dart';
import 'state/state_sync.dart';
import 'ui/main_state.dart';
import 'ui/main_window.dart';
import 'quick/quick_prefs.dart';
import 'quick/quick_sync.dart';
import 'phone/phone_shell.dart' show phoneFormSwitch;
import 'phone/net_watch.dart';
import 'phone/phone_nav.dart';
import 'ui/prefs.dart';
import 'ui/system_font.dart' show fallbackTextSize;
import 'ui/tokens.dart';
import 'term/lease.dart' show leaseApiFor;
import 'view/web_page.dart' show linkLeases, thisDeviceId;

Future<void> mainMobile({
  required MobileChannel channel,
  required String os, // 'ios' | 'android': for ensureDeviceId
  required void Function(String) log,
  required HubTransport Function(DataDir data, String root, String name) hub,
  required Future<(SessionPort, Duration)> Function(DataDir data, String root) port, // the port and the double-click gap
  required LocalIme localIme,
  required DeviceOs Function() localOs,
  RimeGlue Function(MainState state)? rime, // iOS and Android: the built-in input method
  Widget Function(MainState state)? debugPanel, // Android only
  Future<void> Function()? onBack, // Android only: the back key's last step
  bool chmodData = true, // Android passes false
  Future<VoiceInput?>? voice, // Android: the answer asked at launch; null keeps the platform default (iOS)
  Future<VoiceInput?>? lateVoice, // Android: the voice when native answered too late for [voice]
  AndroidUpdate Function(DataDir data, MobilePaths paths, void Function(String) log)? update, // Android only: 全局设置 › 版本与升级
  CharTableCache Function(String root)? charTableCache, // where 「圆桌骑士」 keeps its pictures (iOS, Android)
  bool Function()? pad, // a tablet now (the character table's chat comes over half the window); null: never
}) async {
  WidgetsFlutterBinding.ensureInitialized();
  watchKeyboardAttached(channel); // 直打 only when the keyboard on screen is the soft one
  watchHardwareKeys(); // a hardware keyboard's Return sends from the writing panel (spec §8.4)
  final MobilePaths paths;
  try {
    paths = await channel.paths();
  } catch (e) {
    runApp(_MobileApp(home: Scaffold(body: Center(child: Text(rootNow.mainMobileNoDataDir('$e'))))));
    return;
  }
  final root = paths.dataRoot;
  try {
    prepareDataDir(root, null, chmod: chmodData);
    Directory('$root/logs').createSync(recursive: true);
  } catch (e) {
    log('数据目录 $root: $e');
  }
  final data = DataDir(root);

  var name = '';
  try {
    name = await channel.deviceName();
  } catch (_) {}
  // The name the person gave this device wins over the system's (§6.1).
  name = savedDeviceName(data.localDir) ?? name;
  // No service picks this device's id here: input records and gui.json wait on it. Before the prefs are read.
  try {
    ensureDeviceId(root, name: name, os: os);
  } catch (e) {
    log('设备 id: $e');
  }
  // The phone sends its own name to the center (on connect, then daily); the others' names come back.
  final names = DeviceNames(
    localDir: data.localDir,
    selfId: data.deviceId(),
    putSelf: true,
    selfName: () => savedDeviceName(data.localDir) ?? name,
  );
  HubClient? hubClient;
  String? hubError;
  try {
    hubClient = HubClient(hub(data, root, name))
      // The in-app hub that ends by itself starts again (awake spec §3.2 A), under the name saved by then.
      ..respawn = () => hub(data, root, savedDeviceName(data.localDir) ?? name);
  } catch (e) {
    hubError = rootNow.mainMobileHubFailed('$e');
  }

  // The relay said this id is taken (the hub never writes service.json): take a new one, then start the hub over so
  // it registers it. The first note in id-changed.json is for the GUI to show. Past the cap the error stays.
  if (hubClient case final h?) {
    h.onIdTaken = onIdTaken(
        data: data, os: os, name: name, names: names, hub: h, start: (n) => hub(data, root, n), log: log);
  }

  final prefs = UiPrefs.load(data.prefsDir() ?? data.localDir);
  // The 快捷区 docs: quick.json, built from gui.json's phrases the first time; memory only without a device id.
  final quick = QuickPrefs.load(data.prefsDir(), legacy: prefs.phrases);
  SessionPort? sessionPort;
  var doubleClick = const Duration(milliseconds: 500);
  try {
    final (p, gap) = await port(data, root);
    doubleClick = gap;
    sessionPort = p;
  } catch (e) {
    log('embedded sessions unavailable: $e');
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
  final quickSync = QuickSync(prefs: quick, localDir: data.localDir, device: data.deviceId(), host: hubClient?.stateHost);
  final stateSync = StateSync(
      localDir: data.localDir, find: () async => stateUrlFromPorts(hubClient?.portMaps ?? const []), quick: quickSync, names: names)
    ..start();
  // A share that appears is picked up now, not at the next 60 s look.
  if (hubClient != null) refreshStateOn(hubClient, () => hubClient!.portMaps, stateSync);
  final attachments = await MobileAttachSource.on(channel);
  final state = MainState(
      stateSync: stateSync,
      names: names,
      hub: hubClient,
      hubError: hubError,
      data: data,
      prefs: prefs,
      quick: quick,
      quickSync: quickSync,
      port: sessionPort,
      termPort: TermSessionPort(source: attachments, denied: () => [data.localDir])..emptySending(),
      doubleClick: doubleClick,
      profiles: AppProfileStore.load(data.sharedDir, builtin),
      stateRules: await StateRulesLibrary.load(data, builtinRules),
      builtinStateRules: builtinRules,
      localOs: localOs(),
      localIme: localIme,
      voice: voice == null ? null : await voice,
      log: log);
  state.overview = true;
  // No network at launch (phone-offline spec; it used to stop on 「没有网络权限」): the home page opens anyway with the
  // devices this phone knows and says so, both ways it may be (iOS cannot tell no network from no permission for it).
  // China-region devices still ask 无线数据 on the first request; the line clears once something gets out.
  state.openNetSettings = () => unawaited(channel.openSettings());
  final netWatch = NetWatch(
    net: channel.net,
    events: channel.events,
    onChange: (no) {
      if (no) log('网络检查没通过：没有网络，或者没给 rApp 网络权限');
      state.setNoNetwork(no);
    },
  )..start();
  AppLifecycleListener(onResume: () => unawaited(netWatch.check()));
  // The app lock (app-lock spec): the hub keeps its rules; while it is locked nothing goes to a remote. Built here,
  // outside every MaterialApp, so 看演示 swapping the app keeps it. Without a hub there is nothing to check a password
  // with, and nothing to reach either.
  final appLock = hubClient == null ? null : AppLock(hubClient, touch: true, auth: defaultSystemAuth());
  // 忘了密码, 清除并退出, a public device away past its minute, its last wrong password: forget what the system keeps,
  // the hub wipes, and the app ends (the hub in this process still holds the old identity; a new start is a new device).
  final wipe = hubClient == null
      ? null
      : oneWipe(
          () => startWipe(
            unlock: state.unlockStore,
            clearWebData: channel.clearWebData,
            wipe: () async {
              final left = await hubClient!.wipe();
              if (left.isNotEmpty) log('清除没删掉：${left.join('、')}');
            },
            exit: () => exit(0),
            log: log,
          ),
          failed: (e) {
            log('没清掉：${wipeWhy(e)}');
            appLock?.wipeFailed(wipeWhy(e));
          },
        );
  if (appLock != null) {
    // A public device keeps no remote passwords: those remembered are forgotten the moment it is one.
    void gate() {
      state.setAppLocked(appLock.blocked);
      unawaited(state.unlockStore.setPublic(appLock.public).catchError((Object e) => log('记住的密码: $e')));
    }
    appLock.addListener(gate);
    gate();
    wipeWhenDue(appLock, wipe!);
    unawaited(appLock.refresh());
    final away = AwayWatch(appLock, onBack: state.devicesBack);
    AppLifecycleListener(onStateChange: away.lifecycle);
    watchInput(appLock);
  }
  // A tapped link to another device's own address leases its port through the hub (localhost-lease spec).
  linkLeases = leaseApiFor(hub: hubClient);
  thisDeviceId = () => state.data.deviceId();
  // Android brings its own VoiceInput, so MainState does not ask native which engine it is: ask here. The wx
  // build answers with its wait and wording (offline ASR design §5.3) and loads a downloaded model; the system
  // build answers notImplemented and the defaults stay.
  if (voice != null) unawaited(state.voice?.loadEngine(localDir: data.localDir));
  if (lateVoice != null) {
    unawaited(lateVoice.then((v) {
      if (v == null || state.voice != null) return;
      state.adoptVoice(v);
      unawaited(v.loadEngine(localDir: data.localDir));
    }));
  }
  // iOS: the built-in input method follows 全局设置 and the session on the stage. Lives as long as the app.
  final rimeGlue = rime?.call(state);
  // Background freezes and closes every session, coming back reconnects them; the screen stays awake while
  // a session is live (spec §9). Lives as long as the app.
  BackgroundWatch(state: state, channel: channel);

  // Out of fullscreen the status bar stays and MainWindow keeps the top bar below it and the stage off the home
  // bar; in it the status bar goes and the picture fills the screen. A folded Duo is never fullscreen; unfolding
  // brings it back.
  final fullscreen = FoldFullscreen(MobileFullscreen(channel));
  try {
    await fullscreen.start(want: prefs.startFullscreen, size: _windowSize());
  } catch (e) {
    log('全屏: $e');
  }
  // The updater lives as long as the app. Not waited for: its first check can take the 10 s connect timeout.
  final androidUpdate = update?.call(data, paths, log);
  if (androidUpdate != null) {
    unawaited(androidUpdate.start().catchError((Object e) => log('更新: $e')));
    AppLifecycleListener(onResume: () => unawaited(androidUpdate.resumed().catchError((Object e) => log('更新: $e'))));
  }
  final nav = PhoneNav(state, update: androidUpdate);
  // 「圆桌骑士」: made once; it looks for pictures now, each time the center service is connected and whenever a
  // device comes online (char-table Task 16).
  if (hubClient != null && charTableCache != null) {
    charTableEntry.value = charTableEntryOf(state, nav, charTableCache(root), pad: pad ?? () => false);
  }
  final rootNav = GlobalKey<NavigatorState>();
  if (hubClient != null) _startPush(state: state, hub: hubClient, nav: nav, channel: channel, os: os, log: log, root: rootNav);
  Widget mainWindow() => MainWindow(formChoice: nav.form, state: state, monitor: null, control: null, fullscreen: fullscreen, rime: rimeGlue,
      debugPanel: debugPanel?.call(state), onBack: onBack, androidUpdate: androidUpdate);
  // 看演示 takes the app's place with a state of its own; 退出 brings the app back as it was.
  final demo = ValueNotifier<({Demo demo, PhoneNav nav, Widget home})?>(null);
  void closeDemo() {
    final d = demo.value;
    if (d == null) return;
    demo.value = null;
    // Its widgets go in the next frame; what they listen to goes after.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      d.nav.replies.dispose();
      d.nav.dispose();
      unawaited(d.demo.stop());
    });
  }

  state.openDemo = () {
    if (demo.value != null) return;
    final Demo d;
    try {
      d = Demo.start(theme: prefs.theme, localOs: localOs());
    } catch (e) {
      log('演示: $e');
      return;
    }
    final demoNav = PhoneNav(d.state);
    demo.value = (
      demo: d,
      nav: demoNav,
      home: DemoFrame(
        onExit: closeDemo,
        child: phoneFormSwitch(
            state: d.state, nav: demoNav, data: d.state.data, onBack: () async => closeDemo(),
            pad: (_) => MainWindow(formChoice: demoNav.form, state: d.state, monitor: null, control: null,
                fullscreen: fullscreen, onBack: () async => closeDemo())),
      ),
    );
  };
  final app = _MobileApp(
    key: const ValueKey('app'),
    state: state,
    lock: appLock,
    wipe: wipe,
    settings: true,
    navigatorKey: rootNav,
    // Built once; lives as long as the app. The switch is MaterialApp.home, under the root Navigator (R25). Both
    // phones and a narrow iPad or Android window get the phone shell (Android spec §2.2, §7).
    home: phoneFormSwitch(
        state: state, nav: nav, data: data, onBack: onBack, onForm: (f) => unawaited(fullscreen.formShown(f)),
        onSession: (on) => unawaited(fullscreen.phoneSession(on)),
        pad: (_) => mainWindow()),
  );
  runApp(ValueListenableBuilder(
    valueListenable: demo,
    builder: (_, d, _) =>
        d == null ? app : _MobileApp(key: ObjectKey(d.demo), state: d.demo.state, lock: appLock, wipe: wipe, home: d.home),
  ));
}

/// The app's window in logical points.
Size _windowSize() {
  final v = WidgetsBinding.instance.platformDispatcher.views.first;
  return v.physicalSize / v.devicePixelRatio;
}

class _MobileApp extends StatelessWidget {
  const _MobileApp({super.key, required this.home, this.state, this.lock, this.wipe, this.settings = false, this.navigatorKey});
  final Widget home;

  /// The root Navigator, for a tapped push to open a page on (the 安全巡检 page); not in 看演示.
  final GlobalKey<NavigatorState>? navigatorKey;
  final MainState? state;

  /// Over everything, the root Navigator included; the app switcher sees only the cover.
  final AppLock? lock;

  /// 忘了密码, 清除并退出: wipes this device and ends the app.
  final Future<void> Function()? wipe;

  /// 设置 shows 应用锁 ([AppLockScope]); not in 看演示, whose settings must not change the real lock.
  final bool settings;

  MaterialApp _app(RappTheme theme, [AppLanguage? language]) => MaterialApp(
        title: 'rApp',
        navigatorKey: navigatorKey,
        debugShowCheckedModeBanner: false,
        // 设置 › 语言, or the system's (i18n spec §3).
        locale: appLocale(language),
        localeListResolutionCallback: resolveLocales,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(theme, textSize: fallbackTextSize),
        themeMode: ThemeMode.dark,
        // Above the root Navigator: the Host badges and the pages they push (设置, 档案) read them.
        builder: state == null && lock == null && theme != RappTheme.paper
            ? null
            : (context, child) {
                var app = child!;
                if (state case final st?) {
                  app = HostProfilesScope(
                    profiles: st.hostProfiles,
                    child: HostSettingsScope(link: MainStateHostLink(st), child: ChatProjectNames(nameOf: st.projectNameOf, child: app)),
                  );
                }
                if (lock case final l?) {
                  if (settings && wipe != null) app = AppLockScope(lock: l, wipe: wipe!, child: app);
                  app = AwayCover(lock: l, child: LockGate(lock: l, onForgot: wipe, onWipe: wipe, child: app));
                }
                // Paper: no motion for show, bold words (paperMedia), over the lock screen too.
                return paperScope(context, theme, app);
              },
        home: home,
      );

  @override
  Widget build(BuildContext context) {
    final st = state;
    if (st == null) return _app(RappTheme.matrix);
    return ListenableBuilder(listenable: st, builder: (context, _) => _app(st.prefs.theme, st.prefs.language));
  }
}

/// 推送通知 (iOS) / 后台提醒 (Android), push spec: nothing happens until its switch is on. Lives as long as the app.
void _startPush(
    {required MainState state,
    required HubClient hub,
    required PhoneNav nav,
    required MobileChannel channel,
    required String os,
    required void Function(String) log,
    required GlobalKey<NavigatorState> root}) {
  final ios = os == 'ios';
  void needsList() {
    if (state.phoneForm) {
      nav.home(); // the phone's home is where 需要你's cards are
    } else {
      state.showCorner(Corner.needs);
    }
  }

  final push = state.push = PushCoordinator(
    ios: ios,
    file: '${state.data.localDir}/$pushPhoneFile',
    native: ChannelPushNative(
      ios: ios,
      channel: MethodChannel(ios ? 'rapp/ios' : 'rapp/android'),
      taps: switch (channel) {
        final IosChannel c => c.pushTaps,
        final AndroidChannel c => c.pushTaps,
        _ => const Stream.empty(),
      },
      words: () {
        final w = pagesNow;
        return AlertWords(
            title: w.pushTitle,
            watching: w.pushWatching,
            needs: w.pushNeeds,
            sec: w.pushSec,
            alertsChannel: w.pushChannelNeeds,
            watchChannel: w.pushChannelWatch,
            secChannel: w.pushChannelSec);
      },
    ),
    gateway: PushGateway(),
    hub: HubPushLink(() => state.hub),
    online: () => [
      for (final h in hub.hosts)
        if (state.deviceOnline(h.id) && !state.deviceFolded(h.id)) h.id,
    ],
    muted: state.pushMuted,
    go: (device, term) async {
      if (!await state.goToPushed(device, term) || state.phoneForm) needsList();
    },
    needsList: needsList,
    // The security check's (plan 「安卓」, iOS thread `sec`): its page, read from the computer that sums up.
    secPage: () {
      final ctx = root.currentContext;
      final sec = secSourceOf(state);
      if (ctx == null || sec == null) return needsList();
      unawaited(openSecPage(ctx, sec));
    },
    unlocked: () => _whenUnlocked(state),
    log: log,
    // Started by the system again with no window (Android restarting 后台提醒's service): behind.
    front: WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed,
  );
  state.keepWatching = () => !ios && push.settings.on;
  // Devices coming and going, 需要你 muted or ignored: looked at a second later, not on every change.
  Timer? soon;
  state.addListener(() => soon ??= Timer(const Duration(seconds: 1), () {
        soon = null;
        unawaited(push.sync());
      }));
  AppLifecycleListener(onStateChange: (s) => push.front(s == AppLifecycleState.resumed));
  // After the first frame: a tap that started the app goes where it points once the app is up.
  WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(push.start().catchError((Object e) => log('推送: $e'))));
}

/// Completes once the app lock is not up.
Future<void> _whenUnlocked(MainState s) async {
  if (!s.appLocked) return;
  final open = Completer<void>();
  void check() {
    if (!s.appLocked && !open.isCompleted) open.complete();
  }
  s.addListener(check);
  try {
    await open.future;
  } finally {
    s.removeListener(check);
  }
}
