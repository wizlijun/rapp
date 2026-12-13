/// The devices page: every device with its sessions and favourites, one column (V1b Task 7).
library;

import 'package:flutter/material.dart';

import '../ui/add_device_form.dart';
import '../ui/card_menu.dart' show cardActed;
import '../ui/ai_usage_card.dart' show aiUsageCardOf;
import '../ui/device_os.dart';
import '../ui/lamp.dart';
import '../ui/lifecycle.dart' show disconnectWord, needsPassword;
import '../ui/main_state.dart';
import '../ui/no_lock_toggle.dart';
import '../ui/os_mark.dart';
import '../ui/password_prompt.dart' show enterDevicePassword;
import '../ui/term_restore_dialog.dart' show showTermRestore;
import '../ui/overview_model.dart';
import '../ui/pinned_cards.dart';
import '../ui/session_block.dart';
import '../ui/session_model.dart';
import '../ui/tokens.dart';
import 'enter_when_open.dart';
import 'phone_nav.dart';
import 'widgets.dart';

class DeviceList extends StatefulWidget {
  const DeviceList({super.key, required this.state, required this.nav, this.takesAsks = true});
  final MainState state;
  final PhoneNav nav;

  /// Opens its add form on [MainState.askAddDevice]; the copy on home leaves that to the 设备 page.
  final bool takesAsks;

  @override
  State<DeviceList> createState() => _DeviceListState();
}

class _DeviceListState extends State<DeviceList> {
  bool _adding = false;
  late EnterWhenOpen _enter = EnterWhenOpen(widget.state, widget.nav);

  @override
  void initState() {
    super.initState();
    if (widget.takesAsks) {
      _adding = widget.state.takeAddDeviceAsk();
      widget.state.addListener(_onAsk);
    }
  }

  /// 添加设备 on the 还没有设备 card while this list is already up.
  void _onAsk() {
    if (widget.takesAsks && widget.state.addDeviceAsked && mounted) setState(() => _adding = widget.state.takeAddDeviceAsk());
  }

  @override
  void didUpdateWidget(DeviceList old) {
    super.didUpdateWidget(old);
    if (old.state != widget.state || old.nav != widget.nav) {
      _enter.dispose();
      _enter = EnterWhenOpen(widget.state, widget.nav);
    }
  }

  @override
  void dispose() {
    widget.state.removeListener(_onAsk);
    _enter.dispose();
    super.dispose();
  }

  void _tap(SessionEntry e) {
    if (e.sid == null && e.standby != null) {
      _enter.arm(device: e.id, key: e.key, stopped: e.standby == Standby.stopped);
    } else {
      _enter.cancel();
      cardActed();
      widget.nav.enter(e.key);
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = widget.state;
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final cols = deviceColumns(
          hosts: state.hub?.hosts ?? const [],
          probes: state.probes,
          folded: state.prefs.foldedDevices,
          entries: state.listed,
          name: state.deviceName,
          localVersion: state.hub?.version,
          localOs: state.localOs,
        ).where((c) => c.id != null);
        // ★ first on each device, in ★ order (SF-261213-21): open (here, 别处开着, labelled) its session's card,
        // else its 常用 card. The page lists no other 别处开着 card.
        final away = state.elsewhereEntries;
        final awayKeys = {for (final e in away) e.key};
        ({List<Pin> pins, List<SessionEntry> rest}) pinsOf(DeviceColumn c) {
          final p = pinFavorites([for (final f in state.favorites) if (f.device == c.id) f],
              [...c.entries, for (final e in away) if (e.id == c.id) e]);
          return (pins: p.pins, rest: [for (final e in p.rest) if (!awayKeys.contains(e.key)) e]);
        }
        // 不锁屏 sits on the computer's 桌面 card, and only there.
        Widget? noLock(DeviceColumn c, String app) => noLockFor(app,
            id: c.id!,
            load: state.columnLoad(c.id, offline: c.offline),
            mac: c.os == DeviceOs.macos,
            onSet: (on) => state.setNoLock(c.id, on),
            say: state.say);
        return ListView(
          padding: const EdgeInsets.symmetric(horizontal: 16),
          children: [
            for (final c in cols)
              if (pinsOf(c) case (:final pins, :final rest)) ...[
              Container(
                constraints: const BoxConstraints(minHeight: phoneTap),
                child: Row(children: [
                  OsMark(c.os, key: Key('phone-os-${c.id}')),
                  const SizedBox(width: 6),
                  StatusLamp(c.lamp),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(c.name,
                        style: style?.copyWith(color: c.offline ? t.muted : t.text, fontWeight: FontWeight.w600)),
                  ),
                ]),
              ),
              // Folded on 全景 (the pad form; the phone form has no fold): left alone here too, and opened from here.
              if (state.deviceFolded(c.id!))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    Text(MainState.foldedWords, key: Key('phone-folded-${c.id}'), style: style?.copyWith(color: t.muted)),
                    const SizedBox(height: 8),
                    PhoneButton(
                      key: Key('phone-folded-reconnect-${c.id}'),
                      label: '重连',
                      onPressed: state.hubUsable ? () => state.reconnectDevice(c.id!) : null,
                    ),
                  ]),
                ),
              // AI 用量 (device-tokens §11.1): the same two lines; its detail is a page of its own.
              if (state.aiUsageOf(c.id) != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: aiUsageCardOf(context, state, c.id, fullScreen: true),
                ),
              if (c.offline && needsPassword(state.probes[c.id]?.error))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    Text(disconnectWord(state.probes[c.id]?.error),
                        key: Key('phone-device-reason-${c.id}'), style: style?.copyWith(color: t.muted)),
                    const SizedBox(height: 8),
                    PhoneButton(
                      key: const Key('enter-password'),
                      label: '输入密码',
                      onPressed: enterDevicePassword(context, state, c.id!),
                    ),
                  ]),
                ),
              for (final (favorite: f, :entry) in pins)
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    child: switch (entry) {
                      final e? => SessionBlock(
                          state: state, entry: e, onTap: () => _tap(e), grow: true, middle: noLock(c, e.app)),
                      null => FavoriteBlock(
                          state: state,
                          favorite: f,
                          label: state.labelOf(f),
                          verb: state.favoriteVerb(f),
                          onTap: state.hubUsable && !c.offline
                              ? () => state.favoriteVerb(f) == '恢复'
                                  ? showTermRestore(context, state, f.device)
                                  : state.openFavorite(f)
                              : null,
                          middle: noLock(c, f.bundle),
                        ),
                    },
                  ),
                ),
              for (final (entry: e, :depth, :by) in nestEntries(state, rest))
                Padding(
                  padding: const EdgeInsets.only(bottom: 12),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    child: SessionBlock(
                        state: state,
                        entry: e,
                        onTap: () => _tap(e),
                        grow: true,
                        middle: noLock(c, e.app),
                        depth: depth,
                        by: by),
                  ),
                ),
            ],
            PhoneButton(label: '添加设备', onPressed: state.hub == null ? null : () => setState(() => _adding = !_adding)),
            if (_adding && state.hub != null)
              Padding(
                padding: const EdgeInsets.only(top: 12),
                child: AddDeviceForm(
                  hub: state.hub!,
                  enabled: state.hubUsable,
                  relaySet: state.relaySet,
                  onAdded: (id) {
                    setState(() => _adding = false);
                    state.selectDevice(id);
                    state.probe(id);
                  },
                ),
              ),
            const SizedBox(height: 16),
          ],
        );
      },
    );
  }
}

class DevicesPage extends StatelessWidget {
  const DevicesPage({super.key, required this.state, required this.nav});
  final MainState state;
  final PhoneNav nav;

  @override
  Widget build(BuildContext context) =>
      PhonePage(title: '设备', onBack: nav.home, child: DeviceList(state: state, nav: nav));
}
