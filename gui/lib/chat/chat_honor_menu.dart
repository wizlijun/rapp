// What can be done with a Host's seat from where it is shown (rt-desk, 12-25): a long press on its seat at the round table
// (off its avatar), on its row of a narrow window's list, or on its row of the phone's chat list. For now one thing: 设为上位
// (`chat_seat` op honor, spec §5.1), ticked on the one that has it; the owner's seat's call follows it (§5.2).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/popup_motion.dart';
import 'chat_model.dart';
import 'chat_source.dart';
import 'chat_words.dart';

/// The seat's menu for [host] at [at] (global coordinates). Picked 设为上位 on one that does not have it: [source] puts it
/// there, then [done] (fetch again); refused: [tell] says why. True when the seat of honour moved.
Future<bool> chatSeatMenu(
  BuildContext context, {
  required ChatHost host,
  required ChatSource source,
  required RelativeRect at,
  required void Function(String words) tell,
  Future<void> Function()? done,
}) async {
  final w = context.chatWords;
  final pick = await showMenu<String>(
    context: context,
    position: at,
    popUpAnimationStyle: popupMotion(context),
    items: [
      CheckedPopupMenuItem<String>(
        key: Key('chat-seat-honor-${host.device}'),
        value: 'honor',
        checked: host.honor,
        child: Text(w.chatSetHonor),
      ),
    ],
  );
  if (pick != 'honor' || host.honor) return false;
  try {
    await source.honor(host.device);
  } on ChatException catch (e) {
    tell(w.chatHonorNot(chatWhyWord(w, e.code, device: host.deviceName)));
    return false;
  } catch (e) {
    tell(w.chatHonorNot(chatWhyWord(w, '$e', device: host.deviceName)));
    return false;
  }
  await done?.call();
  return true;
}

/// Where a menu opens for a press at [global] in [context]'s overlay.
RelativeRect chatMenuAt(BuildContext context, Offset global) {
  final overlay = Overlay.of(context).context.findRenderObject() as RenderBox;
  final p = overlay.globalToLocal(global);
  return RelativeRect.fromRect(Rect.fromLTWH(p.dx, p.dy, 0, 0), Offset.zero & overlay.size);
}
