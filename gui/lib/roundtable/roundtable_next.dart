// 「下一件」 and which Host's question is out on the card (round-table spec §5.4, §5.5). Pure functions.
import '../chat/chat_model.dart';

const _never = 1 << 40;

int _seatOf(ChatHost h) => h.seat ?? 1 << 30;

/// The Hosts waiting for the owner, the longest waiting first (then by seat).
List<ChatHost> rtWaiting(ChatBoard b) {
  final out = [for (final h in b.hosts) if (h.status == ChatStatus.needsYou) h];
  out.sort((a, c) {
    final x = (a.since ?? _never).compareTo(c.since ?? _never);
    return x != 0 ? x : _seatOf(a).compareTo(_seatOf(c));
  });
  return out;
}

/// The one Host whose question is out on the card (spec §5.4): the one waiting longest that says what it asks; null when
/// none does.
ChatHost? rtCardHost(ChatBoard b) => rtWaiting(b).where((h) => h.ask != null).firstOrNull;

/// What 「下一件」 goes through, in order (spec §5.5): those waiting for the owner, the longest waiting first; then those with
/// news, the earliest first.
List<ChatHost> rtNextQueue(ChatBoard b) {
  final news = [for (final h in b.hosts) if (h.status == ChatStatus.news) h];
  news.sort((a, c) {
    final x = (a.last?.at ?? _never).compareTo(c.last?.at ?? _never);
    return x != 0 ? x : _seatOf(a).compareTo(_seatOf(c));
  });
  return [...rtWaiting(b), ...news];
}

/// Where 「下一件」 goes now; [after]: the chat open now, which is skipped while another is due. Null: nothing to go to.
ChatHost? rtNext(ChatBoard b, {String? after}) {
  final q = rtNextQueue(b);
  if (q.isEmpty) return null;
  return q.where((h) => h.device != after).firstOrNull ?? q.first;
}
