// The Host card's menu (Host card spec §4.2): 设置… and 下岗…. 下岗 turns the component off first, then ends the Host's
// terminal; the directory, the profile and the terminal's history stay.
import 'package:flutter/material.dart';

import '../hub_client.dart' show HubException;
import 'card_detail.dart' show CardDetailAction;
import 'components_page.dart';
import 'controls.dart';
import 'host_settings_page.dart';
import 'main_state.dart';

const _pickSettings = 'host-settings';
const _pickRetire = 'host-retire';

/// The card menu's two Host rows and a rule after them.
List<RappMenuItem<Object>> hostCardMenuItems(String deviceId) => const [
      RappMenuItem<Object>(key: Key('host-menu-settings'), value: _pickSettings, label: '设置…'),
      RappMenuItem<Object>(key: Key('host-menu-retire'), value: _pickRetire, label: '下岗…'),
      RappMenuItem<Object>.divider(),
    ];

/// Acts on a pick of [hostCardMenuItems]; true when [pick] was one of them.
Future<bool> handleHostCardPick(BuildContext context, MainState state, String deviceId, Object? pick) async {
  switch (pick) {
    case _pickSettings:
      await openHostSettings(context, deviceId);
      return true;
    case _pickRetire:
      await retireHost(context, state, deviceId);
      return true;
  }
  return false;
}

/// The Host card's menu at [at] (global): [hostCardMenuItems] first, then the card's own rows [rest] after the rule
/// (none: no rule); a pick among [rest] goes to [onRest].
Future<void> showHostCardMenu(
  BuildContext context,
  MainState state,
  String deviceId,
  Offset at, {
  List<RappMenuItem<Object>> rest = const [],
  Future<void> Function(Object pick)? onRest,
}) async {
  final own = hostCardMenuItems(deviceId);
  final pick = await showRappMenu<Object>(
    context,
    position: menuAt(context, at),
    items: rest.isEmpty ? [for (final i in own) if (!i.divider) i] : [...own, ...rest],
  );
  if (pick == null || !context.mounted) return;
  if (await handleHostCardPick(context, state, deviceId, pick)) return;
  await onRest?.call(pick);
}

/// The same two rows as buttons under the Host card's long-press detail.
List<CardDetailAction> hostDetailActions(MainState state, String deviceId) => [
      CardDetailAction(
        key: const Key('host-detail-settings'),
        label: '设置…',
        onPick: (c, _) => handleHostCardPick(c, state, deviceId, _pickSettings),
      ),
      CardDetailAction(
        key: const Key('host-detail-retire'),
        label: '下岗…',
        onPick: (c, _) => handleHostCardPick(c, state, deviceId, _pickRetire),
      ),
    ];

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
}) async {
  if (_retiring.contains(deviceId)) return;
  final presence = state.hostPresenceOf(deviceId);
  if (presence == null) return;
  final src = source ?? componentsSourceOf(state, deviceId);
  if (src == null) {
    state.say('没能下岗：连不上这台设备');
    return;
  }
  _retiring.add(deviceId);
  try {
    final ok = await showDialog<bool>(
      context: context,
      builder: (_) => _RetireDialog(name: presence.name),
    );
    if (ok != true) return;
    final rev = src.items?.where((c) => c.id == 'host').firstOrNull?.rev;
    try {
      var got = await src.set('host', on: false, rev: rev);
      if (got.stale) {
        // Someone saved first: once more on the newest.
        got = await src.set('host', on: false, rev: got.item.rev);
        if (got.stale) {
          state.say('没能下岗：组件刚被改过，请再试一次');
          return;
        }
      }
    } catch (e) {
      state.say('没能下岗：${_why(e)}');
      return;
    }
    final termId = presence.termId;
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
    } catch (e) {
      state.say('Host 已下岗，但它的终端没关掉：${_why(e)}');
    }
  } finally {
    _retiring.remove(deviceId);
  }
}

class _RetireDialog extends StatefulWidget {
  const _RetireDialog({required this.name});
  final String name;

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
        content: Text(hostRetireQuestion(widget.name)),
        actions: [
          RappButton.quiet(
            key: const Key('host-retire-cancel'),
            label: '取消',
            focusNode: _cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.danger(
            key: const Key('host-retire-ok'),
            label: '下岗',
            onPressed: () => Navigator.pop(context, true),
          ),
        ],
      );
}
