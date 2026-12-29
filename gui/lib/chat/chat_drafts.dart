// Words in a chat's input that did not go, kept while the app lives (phone-offline spec, 东家 12-29): leaving the chat or
// the round table and coming back finds them in the input. Memory only: nothing goes to disk on a phone, and a killed
// app has none (the computer's service is where words are kept safe, phase 2).

/// One chat's words by key: a device's chat ([ChatDrafts.chat]), or the group chat ([ChatDrafts.everyone]).
class ChatDrafts {
  final _words = <String, String>{};

  static String chat(String device) => 'chat:$device';
  static const everyone = 'everyone';

  /// What waits for [key]; empty when nothing does.
  String of(String key) => _words[key] ?? '';

  /// Keeps [text] for [key]; blank text drops what was kept.
  void put(String key, String text) {
    if (text.trim().isEmpty) {
      _words.remove(key);
    } else {
      _words[key] = text;
    }
  }

  /// The input as a page opens with [draft] (words that just did not go) and what was kept: the new words first, as
  /// [draft] goes in front of what is typed; the same words once.
  String opening(String key, String? draft) {
    final kept = of(key).trim(), d = (draft ?? '').trim();
    if (d.isEmpty) return kept;
    if (kept.isEmpty || kept == d) return d;
    return '$d\n$kept';
  }
}
