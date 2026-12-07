// Finding a connect string in pasted text (connect-string spec §4). What it says is read by the hub alone.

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
  if (raw.contains('no connect string')) return '剪贴板里没有连接串';
  if (raw.contains('connect string incomplete')) return '连接串不完整，请重新复制';
  if (raw.contains('connect string too new')) return '这个连接串要更新 rApp 才能用';
  if (raw.endsWith('bad password')) return '密码已经改过，请向对方要新的连接串';
  if (raw.contains('connect saved before')) return '$name 以前加过，现在登录不上：先删除这台设备，再粘贴一次';
  if (raw.contains('connect unreachable')) return '连不上 $name：要和它在同一个局域网，并且它的 rApp 在运行';
  return null;
}
