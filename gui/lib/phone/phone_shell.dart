/// The phone shell: the home, the session, devices and settings pages in one place (V1b Task 9).
library;

import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../paths.dart';
import '../platform_caps.dart';
import '../ui/main_state.dart';
import '../ui/stage.dart' show UnlockAsks;
import 'assistant_page.dart';
import 'chat_list_page.dart';
import 'devices_page.dart';
import 'files_page.dart';
import 'form.dart';
import 'home_model.dart';
import 'home_screen.dart';
import 'landing.dart';
import 'phone_nav.dart';
import 'session_view.dart';
import 'settings_page.dart';

class PhoneShell extends StatefulWidget {
  const PhoneShell({super.key, required this.state, required this.nav, required this.data, this.onBack, this.onSession});
  final MainState state;

  /// The session view came (true) or went (false): the status bar and home indicator hide inside it (7c).
  final void Function(bool inSession)? onSession;

  /// Android: the back key's last step (the app goes to the back). Null: the back key is not taken (iOS).
  final Future<void> Function()? onBack;

  /// Made by the holder of the [FormSwitch], so it lives as long as the app and survives a form swap.
  final PhoneNav nav;
  final DataDir data;

  @override
  State<PhoneShell> createState() => _PhoneShellState();
}

class _PhoneShellState extends State<PhoneShell> with UnlockAsks<PhoneShell> {
  MainState get _s => widget.state;

  /// The hub's last `access` (no service): null until it answered. Same as the Pad's.
  HubAccess? _access;

  @override
  void initState() {
    super.initState();
    listenUnlockAsks(_s);
    // Only a hub in this process owns the access; elsewhere the service does and the Pad's monitor reads it.
    if (caps.hubInProcess) {
      _s.hub?.addListener(_onAccess);
      _s.hub?.access().then((_) {}, onError: (_) {});
      // An answer already in: the first frame shows the right page, and the relay flag (it notifies MainState's
      // listeners, who may be building right now) is set after that frame.
      _access = _s.hub?.lastAccess;
      final a = _access;
      if (a != null) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) _s.setRelaySet(a.hasKey);
        });
      }
    }
  }

  @override
  void dispose() {
    stopUnlockAsks();
    _s.hub?.removeListener(_onAccess);
    super.dispose();
  }

  void _onAccess() {
    final a = _s.hub?.lastAccess;
    if (a == null || a == _access || !mounted) return;
    final was = _access;
    _access = a;
    _s.setRelaySet(a.hasKey);
    // A key set just now (本机's 设置接入, the 还没有设备 card): the device list is asked again.
    if (was != null && !was.hasKey && a.hasKey) _s.refreshDevices();
  }

  Widget _page(Widget child) => Scaffold(resizeToAvoidBottomInset: false, body: child);

  /// The Android back key: one layer per press (see [phoneBackStep]).
  void _back() {
    switch (phoneBackStep(now: widget.nav.now, composer: _s.composerOpen)) {
      case PhoneBack.closeComposer:
        _s.closeComposer();
      case PhoneBack.home:
        widget.nav.back();
      case PhoneBack.toSystem:
        widget.onBack?.call();
    }
  }

  @override
  Widget build(BuildContext context) {
    final page = _build(context);
    if (widget.onBack == null) return page;
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) _back();
      },
      child: page,
    );
  }

  Widget _build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.nav,
      builder: (context, _) => switch (widget.nav.now) {
        // The pages hold InkWells and need a Material above them; the session view has its own Scaffold.
        PhoneView.home => _page(HomeScreen(state: _s, nav: widget.nav)),
        PhoneView.session => PhoneSessionView(state: _s, nav: widget.nav, onImmersive: widget.onSession),
        PhoneView.devices => _page(DevicesPage(state: _s, nav: widget.nav)),
        PhoneView.settings => _page(SettingsPage(state: _s, nav: widget.nav)),
        PhoneView.assistant => _page(AssistantPage(store: widget.nav.assistant, nav: widget.nav)),
        PhoneView.files => _page(FilesPage(state: _s, nav: widget.nav)),
        // 聊天 (round-table spec §7): by the hub; without one (a test, a service in this process) nothing to show.
        PhoneView.chat => _page(
          _s.hub == null ? const SizedBox.shrink() : ChatListPage(state: _s, nav: widget.nav, metrics: phoneMetricSource(_s).ls),
        ),
      },
    );
  }
}

/// The one way to wire a [FormSwitch] to the phone's [PhoneNav] and home model (Task 10 builds the app with it).
Widget phoneFormSwitch({
  required MainState state,
  required PhoneNav nav,
  required WidgetBuilder pad,
  required DataDir data,
  Duration settle = phoneFormSettle,
  Future<void> Function()? onBack, // Android: the back key's last step, as the Pad's MainWindow.onBack
  void Function(UiForm form)? onForm, // the form now shown (fullscreen follows it)
  void Function(bool inSession)? onSession, // the phone's session view came or went (its bars hide inside it)
}) {
  // One build per fold: `waiting` and `isWaiting` read the same model; onFold drops it.
  HomeModel? memo;
  HomeModel model() => memo ??= phoneHomeModel(state, nav);
  return FormSwitch(
    state: state,
    settle: settle,
    choice: nav.form,
    here: () => nav.now == PhoneView.session ? state.currentKey : null,
    onForm: onForm,
    pad: pad,
    phone: (_) => PhoneShell(state: state, nav: nav, data: data, onBack: onBack, onSession: onSession),
    onFold: (landing) {
      nav.entered = null; // an old phone visit must not beat where the Pad is now
      if (landing.screen == PhoneScreen.session) {
        final key = state.currentKey;
        if (key != null) nav.enter(key); // sets entered and the phone state; cameFrom is null for a session landing
      } else {
        nav.home();
      }
      nav.cameFrom = landing.cameFrom;
      memo = null;
    },
    // A session that ended on the phone is not a place to land.
    entered: () => state.entries.any((e) => e.key == nav.entered) ? nav.entered : null,
    waiting: () => model().items.where((i) => i.kind == HomeKind.waiting).length,
    isWaiting: (key) => model().items.any((i) => i.kind == HomeKind.waiting && i.sessionKey == key),
  );
}
