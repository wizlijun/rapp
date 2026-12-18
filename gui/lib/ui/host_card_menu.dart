// The Host card's menu (card-menu spec §4): 设置… first, its label rows and 详情…, 下岗… last in red; no projects part,
// the card follows its device's column (spec §5.2). 下岗 turns the component off first, then ends the Host's terminal;
// the directory, the profile and the terminal's history stay.
import 'package:flutter/material.dart';

import '../host_presence.dart' show HostKind;
import '../hub_client.dart' show HubException, TermRow;
import '../term/term_id.dart' show termDisplayName;
import 'adopt_menu.dart' show hostAdoptAction;
import 'card_detail.dart' show CardDetail;
import 'card_menu.dart' show CardMenu, CardMenuAction, termResetAction;
import 'components_page.dart';
import 'controls.dart';
import 'host_act_dialogs.dart' show onboardHostFromMenu, restartHostFromMenu;
import 'host_settings_page.dart';
import 'main_state.dart';
import 'session_block.dart' show LabelEdit;
import 'popup_motion.dart';
import 'who_page.dart' show openWhoPage;

/// The Host card's menu: 「设置…」 (the Host's settings page) is the default item, then 「重新上岗…」
/// ([restartHostFromMenu]) while it is at work, else 「立即上岗」 ([onboardHostFromMenu], apply-now spec §4), 「能力目录」
/// ([openWhoPage]), 「下岗…」
/// ([retireHost], which asks first and says what went wrong itself) the red one, last; [detail] and [labels] as on every card.
/// [risk]: 「取消外部风险」 while the Host's terminal is marked so (external-risk spec §3.3).
CardMenu hostCardMenu(MainState state, String deviceId,
        {required CardDetail detail, LabelEdit? labels, VoidCallback? onReset, CardMenuAction? risk}) =>
    CardMenu(
      detail: detail,
      primary: CardMenuAction(
        key: const Key('host-menu-settings'),
        label: '设置…',
        onPick: (c, _) => openHostSettings(c, deviceId),
      ),
      actions: [
        if (state.hostPresenceOf(deviceId)?.kind case final k? when k != HostKind.on && k != HostKind.none)
          CardMenuAction(
            key: const Key('host-menu-onboard'),
            label: '立即上岗',
            onPick: (c, _) => onboardHostFromMenu(c, state, deviceId),
          )
        else
          CardMenuAction(
            key: const Key('host-menu-restart'),
            label: '重新上岗…',
            onPick: (c, _) => restartHostFromMenu(c, state, deviceId),
          ),
        // The terminals handed to it, to tick (adopt-term spec §2.2.2): on the phone the one way to hand one over.
        hostAdoptAction(state, deviceId),
        // The directory of what each Host takes on (who-directory spec §7.6).
        CardMenuAction(
          key: const Key('host-menu-who'),
          label: '能力目录',
          onPick: (c, _) => openWhoPage(c, state.whoDir, nameOf: state.deviceName),
        ),
        if (onReset != null) termResetAction(onReset),
        // 「取消外部风险」 while its terminal is marked ([riskAction] with offOnly).
        ?risk,
      ],
      labels: labels,
      destructive: [
        CardMenuAction(
          key: const Key('host-menu-retire'),
          label: '下岗…',
          onPick: (c, _) => retireHost(c, state, deviceId),
        ),
        // The one every card has, in the same place (SF-261215-01): as 下岗, and its terminal leaves 恢复终端.
        CardMenuAction(
          key: const Key('menu-quit'),
          label: '退出',
          onPick: (c, _) => retireHost(c, state, deviceId, quit: true),
        ),
      ],
    );

/// The label rows of the Host's terminal [row] on device [deviceId], where the device's table has come (an older
/// device: none).
LabelEdit? hostLabels(MainState state, String deviceId, TermRow row) {
  if (!state.labelsReady(deviceId)) return null;
  return LabelEdit(
    label: state.labelFor(deviceId, row.id),
    defaultTitle: termDisplayName(row.shown, row.host),
    offline: state.deviceOffline(deviceId),
    save: (t, n) => state.setLabel(deviceId, row.id, title: t, note: n),
    reset: () => state.resetLabel(deviceId, row.id),
    say: state.say,
  );
}

/// 「退出」's question on the Host's card: it always asks, whatever the Host is doing.
String hostQuitQuestion(String name) =>
    'Host「$name」退出后不再巡检，要重新上岗才回来。它的终端会关掉，正在做的会停下，恢复终端里也不再有它。目录和档案留着。';

String hostRetireQuestion(String name) =>
    '让$name下岗？它的终端会关掉，正在做的会停下。目录、档案、它开的终端都留着，以后在设备菜单里点『唤醒』就回来。';

final _retiring = <String>{};

String _why(Object e) => e is HubException ? e.message : '$e';

/// 下岗: asks, switches the Host component off, then ends its terminal. One at a time per device. [source] is for
/// tests; it is the device's components otherwise.
Future<void> retireHost(
  BuildContext context,
  MainState state,
  String deviceId, {
  ComponentsSource? source,
  Future<void> Function(String deviceId, String termId)? endOnDevice,
  bool quit = false,
}) async {
  if (_retiring.contains(deviceId)) return;
  final presence = state.hostPresenceOf(deviceId);
  if (presence == null) return;
  final src = source ?? state.hostComponentsOf(deviceId);
  if (src == null) {
    state.say('没能下岗：连不上这台设备');
    return;
  }
  _retiring.add(deviceId);
  try {
    final ok = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => _RetireDialog(name: presence.name, quit: quit),
    );
    if (ok != true) return;
    // Its terminal as it is now, not when the menu opened: the component may have opened another one meanwhile. Read
    // before step 1, since switching the component off takes the Host mark off the terminal's row.
    final termId = state.hostRowOf(deviceId)?.id ?? presence.termId;
    try {
      if ((await switchComponent(src, 'host', on: false)).stale) {
        state.say('没能下岗：组件刚被改过，请再试一次');
        return;
      }
    } catch (e) {
      state.say('没能下岗：${_why(e)}');
      return;
    }
    if (termId == null) return;
    try {
      // The device's own answer decides; a Host terminal usually has no SessionRecord for endTerm to go by.
      final hub = state.hub;
      if (endOnDevice != null) {
        await endOnDevice(deviceId, termId);
      } else if (hub == null) {
        throw '没连上设备';
      } else {
        await hub.endTerm(deviceId, termId);
      }
      // A record of that terminal (a view open) goes the way 结束终端 takes it off.
      await state.endTerm('$deviceId/$termId');
      if (quit) await state.forgetQuitHost(deviceId, termId);
    } catch (e) {
      state.say('Host 已下岗，但它的终端没关掉：${_why(e)}');
    }
  } finally {
    _retiring.remove(deviceId);
  }
}

class _RetireDialog extends StatefulWidget {
  const _RetireDialog({required this.name, this.quit = false});
  final String name;

  /// 退出 (SF-261215-01) rather than 下岗.
  final bool quit;

  @override
  State<_RetireDialog> createState() => _RetireDialogState();
}

class _RetireDialogState extends State<_RetireDialog> {
  // The focus starts on 取消: Return keeps the Host.
  final _cancel = FocusNode(debugLabel: 'host-retire-cancel');

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _cancel.requestFocus();
    });
  }

  @override
  void dispose() {
    _cancel.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        content: Text(widget.quit ? hostQuitQuestion(widget.name) : hostRetireQuestion(widget.name)),
        actions: [
          RappButton.quiet(
            key: const Key('host-retire-cancel'),
            label: '取消',
            focusNode: _cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.danger(
            key: const Key('host-retire-ok'),
            label: widget.quit ? '退出' : '下岗',
            onPressed: () => Navigator.pop(context, true),
          ),
        ],
      );
}
