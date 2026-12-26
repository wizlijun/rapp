// 第一圈坐几位 (rt-ring 12-25): in 全局设置, under 上位在. The round table's first ring holds 3–8 Hosts, the seat of
// honour among them (6 when nothing says otherwise); the rest sit in rings behind it, 8, 10, 12…, by when each Host started.
// The service keeps it with the seats (`chat_seat` op first): every device draws the same table.
import 'dart:async';

import 'package:flutter/material.dart';

import '../chat/chat_model.dart';
import '../chat/chat_reach.dart';
import '../chat/chat_source.dart';
import '../chat/chat_words.dart' show chatWhyWord;
import '../l10n/words.dart';
import '../platform_caps.dart';
import '../ui/controls.dart';
import '../ui/main_state.dart';

/// The chat's source as the round table picks it: this computer's service, else the hub by the first device that is up.
/// Null with neither.
ChatSource? rtChatSourceOf(MainState s) {
  final mon = s.monitor, hub = s.hub;
  if (caps.hasService && mon != null) return ServiceChatSource(mon.ownConnection);
  if (hub == null) return null;
  return hubChatSourceOf(s, () {
    for (final h in s.hub?.hosts ?? const []) {
      if (s.deviceOnline(h.id)) return h.id;
    }
    return null;
  });
}

/// The dropdown 「第一圈坐 6 位」: asks the seats once when shown, sets them when picked (back as it was, and why, when
/// that did not go). Nothing to ask (no service, no device up): not shown.
class RtFirstDropdown extends StatefulWidget {
  const RtFirstDropdown({super.key, required this.source, required this.tell, this.textStyle});

  final ChatSource? source;
  final void Function(String words) tell;
  final TextStyle? textStyle;

  @override
  State<RtFirstDropdown> createState() => _RtFirstDropdownState();
}

class _RtFirstDropdownState extends State<RtFirstDropdown> {
  int _first = rtFirstDefault;

  @override
  void initState() {
    super.initState();
    final s = widget.source;
    if (s == null) return;
    unawaited(s.first().then((n) {
      if (mounted) setState(() => _first = n);
    }, onError: (Object _) {}));
  }

  Future<void> _set(int n) async {
    final s = widget.source, was = _first;
    if (s == null || n == was) return;
    setState(() => _first = n);
    try {
      await s.setFirst(n);
    } catch (e) {
      if (!mounted) return;
      setState(() => _first = was);
      final w = context.chatWords;
      widget.tell(w.rtFirstNot(chatWhyWord(w, e is ChatException ? e.code : '$e', device: '')));
    }
  }

  @override
  Widget build(BuildContext context) {
    if (widget.source == null) return const SizedBox.shrink();
    final w = context.chatWords;
    return RappDropdown<int>(
      key: const Key('rt-first-dropdown'),
      expand: true,
      current: _first,
      textStyle: widget.textStyle,
      label: Text(w.rtFirstIs(_first)),
      items: [for (var n = rtFirstMin; n <= rtFirstMax; n++) RappMenuItem<int>(value: n, label: w.rtFirstSeats(n))],
      onSelected: (n) => unawaited(_set(n)),
    );
  }
}
