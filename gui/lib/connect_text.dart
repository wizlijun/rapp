// Finding a connect string in pasted text (connect-string spec §4). What it says is read by the hub alone.
import 'l10n/root/root_now.dart';

const connectPrefix = 'rapp-connect:';

/// [text] from its connect string on, without the blanks a chat app put in; null when there is none. Cut at a length
/// no real one reaches, so a long clipboard never goes to the hub whole.
String? connectText(String? text) {
  if (text == null) return null;
  final flat = text.replaceAll(RegExp(r'[\s\u200b-\u200d\u2060\ufeff\u00ad]'), '');
  final at = flat.indexOf(RegExp(connectPrefix, caseSensitive: false));
  if (at < 0) return null;
  final end = at + 4096;
  return flat.substring(at, end < flat.length ? end : flat.length);
}

/// The words for what the hub answered to a connect string; null when it is none of its own errors. [name] is the
/// device the string names.
String? connectError(String raw, String name) {
  final w = rootNow;
  if (raw.contains('no connect string')) return w.connectTextNone;
  if (raw.contains('connect string incomplete')) return w.connectTextIncomplete;
  if (raw.contains('connect string too new')) return w.connectTextTooNew;
  if (raw.endsWith('bad password')) return w.connectTextBadPassword;
  if (raw.contains('connect saved before')) return w.connectTextSavedBefore(name);
  if (raw.contains('connect unreachable')) return w.connectTextUnreachable(name);
  return null;
}
