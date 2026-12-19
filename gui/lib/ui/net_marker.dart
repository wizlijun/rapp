// The words for the link to the relay (spec 2026-11-14-rapp-network-status): atop the traffic menu. The top bar's
// wifi-like mark is gone (2026-12-03): it looked like Wi-Fi, and the menu already says it.
import '../hub_client.dart';
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import 'session_model.dart';

/// A round trip at or above this is weak (§3.4); a segment of the path is judged by it too.
const weakRttMs = 300;

String netWord(NetLevel l, [UiML10n? w]) {
  w ??= uiMNow;
  return switch (l) {
    NetLevel.strong => w.netMarkerStrong,
    NetLevel.ok => w.netMarkerOk,
    NetLevel.weak => w.netMarkerWeak,
    NetLevel.down => w.netMarkerDown,
  };
}

/// The opacity of an unlit bar (the traffic label's), relative to the lit colour.
const netDimAlpha = 0.3;

/// `本机网络 · 一般 · 中继 160ms · 丢包 3%`, and a second line when the current session's [path]
/// is `lan` or `direct` (it does not go through the relay).
String netTooltip(NetStatus n, {String? path, UiML10n? w}) {
  w ??= uiMNow;
  final parts = [w.netMarkerThisNetwork, netWord(n.level, w)];
  if (n.level != NetLevel.down) {
    if (n.rttMs case final ms?) parts.add(w.netMarkerRelay(ms));
    parts.add(w.netMarkerLoss((n.loss * 100).round()));
  }
  final off = path == 'lan' || path == 'direct';
  return parts.join(' · ') + (off ? '\n${w.netMarkerNotRelayed(routeWord(path))}' : '');
}
