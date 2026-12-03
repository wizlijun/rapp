// The words for the link to the relay (spec 2026-11-14-rapp-network-status): atop the traffic menu. The top bar's
// wifi-like mark is gone (2026-12-03): it looked like Wi-Fi, and the menu already says it.
import '../hub_client.dart';
import 'session_model.dart';

/// A round trip at or above this is weak (§3.4); a segment of the path is judged by it too.
const weakRttMs = 300;

String netWord(NetLevel l) => switch (l) {
      NetLevel.strong => '强',
      NetLevel.ok => '一般',
      NetLevel.weak => '弱',
      NetLevel.down => '断开',
    };

/// The opacity of an unlit bar (the traffic label's), relative to the lit colour.
const netDimAlpha = 0.3;

/// `本机网络 · 一般 · 中继 160ms · 丢包 3%`, and a second line when the current session's [path]
/// is `lan` or `direct` (it does not go through the relay).
String netTooltip(NetStatus n, {String? path}) {
  final parts = ['本机网络', netWord(n.level)];
  if (n.level != NetLevel.down) {
    if (n.rttMs != null) parts.add('中继 ${n.rttMs}ms');
    parts.add('丢包 ${(n.loss * 100).round()}%');
  }
  final off = path == 'lan' || path == 'direct';
  return parts.join(' · ') + (off ? '\n当前会话走${routeWord(path)}，不经过中继' : '');
}
