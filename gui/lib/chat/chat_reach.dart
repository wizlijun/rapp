// How this phone or tablet reaches each Host's device (rt-reach, 峻哥 12-26): the round table and the chat list show a
// Host grey only when this one does not reach its device; [HubChatSource] asks the others by it.
import '../ui/main_state.dart';
import 'chat_source.dart';

/// [device] as this one's hub has it: not in its list at all, none (本机没连上它); offline when the hub says so; else online.
/// A hub that lists nobody (it is reconnecting) says nothing yet: online, so the table is not greyed while it comes back.
ChatReach chatReachOf(MainState s, String device) {
  final hosts = s.hub?.hosts ?? const [];
  if (hosts.isEmpty) return ChatReach.online;
  if (!hosts.any((h) => h.id == device)) return ChatReach.none;
  return s.deviceOffline(device) ? ChatReach.offline : ChatReach.online;
}

/// The chat by the hub, [via] answering for all, each Host's state as this one reaches its device.
HubChatSource hubChatSourceOf(MainState s, String? Function() via) =>
    HubChatSource(s.hub!, via: via, reach: (d) => chatReachOf(s, d));
