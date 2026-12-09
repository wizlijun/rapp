// Where rApp keeps its config (§3) and where it finds its sibling binaries.
import 'dart:convert';
import 'dart:io';

String? _v(Map<String, String> env, String k) => (env[k] == null || env[k]!.isEmpty) ? null : env[k];

String _userDir(Map<String, String> env, String os) => _v(env, os == 'windows' ? 'USERPROFILE' : 'HOME') ?? '.';

/// The old per-platform config dir; ignores `RAPP_HOME`. `os` is a [Platform.operatingSystem] value.
String platformConfigDir(Map<String, String> env, String os) {
  final user = _userDir(env, os);
  switch (os) {
    case 'macos':
      return '$user/Library/Application Support/rapp';
    case 'windows':
      return '${_v(env, 'APPDATA') ?? user}\\rapp';
    default:
      return '${_v(env, 'XDG_CONFIG_HOME') ?? '$user/.config'}/rapp';
  }
}

/// Where an upgrade copies old data from (R2): `RAPP_HOME`, else [platformConfigDir].
String legacyDir(Map<String, String> env, String os) => _v(env, 'RAPP_HOME') ?? platformConfigDir(env, os);

/// The data-root pointer file, kept in the platform config dir.
String pointerFile(Map<String, String> env, String os) =>
    '${platformConfigDir(env, os)}${os == 'windows' ? '\\' : '/'}data-root';

/// `~/rapp` (`%USERPROFILE%\rapp` on Windows).
String defaultDataRoot(Map<String, String> env, String os) =>
    '${_userDir(env, os)}${os == 'windows' ? '\\' : '/'}rapp';

/// The file's text, or null when it cannot be read.
String? readFileOrNull(String path) {
  try {
    return File(path).readAsStringSync();
  } catch (_) {
    return null;
  }
}

/// First line, trimmed; only an absolute path (`/…`, `\\…`, `X:\…`, `X:/…`) counts (R6).
String? _parsePointer(String text) {
  final nl = text.indexOf(RegExp(r'\r?\n'));
  final line = (nl < 0 ? text : text.substring(0, nl)).trim();
  final abs = line.startsWith('/') || line.startsWith(r'\\') || RegExp(r'^[A-Za-z]:[\\/]').hasMatch(line);
  return abs ? line : null;
}

/// The data root: `RAPP_HOME`, else the pointer file's path, else [defaultDataRoot] (R6).
String dataRoot(Map<String, String> env, String os, {String? Function(String path) read = readFileOrNull}) {
  final h = _v(env, 'RAPP_HOME');
  if (h != null) return h;
  final text = read(pointerFile(env, os));
  final p = text == null ? null : _parsePointer(text);
  return p ?? defaultDataRoot(env, os);
}

/// The places on a computer whose files are never sent (session-resources spec §4.4): the same five as `denied` in
/// rust/service/src/res/check.rs.
List<String> deniedPlaces(Map<String, String> env, String os, DataDir data) {
  final home = '${_userDir(env, os)}${os == 'windows' ? '\\' : '/'}';
  return [data.localDir, for (final d in ['.ssh', '.gnupg', '.aws', '.rapp']) '$home$d'];
}

/// The data root's sub paths (spec §1), joined with `/` (or `\` when [os] is `'windows'`).
class DataDir {
  const DataDir(this.root, {this.os});
  final String root;
  final String? os;

  String get _sep => os == 'windows' ? '\\' : '/';

  /// This device's private dir (secrets, state); never synced.
  String get localDir => '$root${_sep}local';

  /// Shared between devices; holds `projects.json` and `apps.json`.
  String get sharedDir => '$root${_sep}shared';

  /// The user's own state rule packs and patches (`*.json`).
  String get stateRulesDir => '$sharedDir${_sep}state_rules';
  String deviceDir(String id) => '$root${_sep}devices$_sep$id';

  /// Unsent input drafts, private to this device.
  String get draftsDir => '$localDir${_sep}drafts';

  /// Every device's folder.
  String get devicesDir => '$root${_sep}devices';

  /// This device's append-only input history (`YYYY-MM-DD.jsonl`).
  String inputsDir(String id) => '${deviceDir(id)}${_sep}inputs';

  /// 提醒日志 (needs-ignore spec §6): this device's `needs-log/YYYY-MM-DD.jsonl`.
  String needsLogDir(String id) => '${deviceDir(id)}${_sep}needs-log';
  String get filesDir => '$root${_sep}files';
  String get clipboardDir => '$root${_sep}clipboard';
  String get filesClipboardDir => '$root${_sep}files${_sep}clipboard';

  /// The copies of what was added to a text terminal's writing panel (session-resources spec §15).
  String get pastedDir => '$root${_sep}files${_sep}pasted';

  /// `id` in `local/service.json`; null on any problem (R22).
  String? deviceId() {
    try {
      final v = jsonDecode(File('$localDir${_sep}service.json').readAsStringSync());
      final id = v is Map ? v['id'] : null;
      return (id is String && id.isNotEmpty) ? id : null;
    } catch (_) {
      return null;
    }
  }

  /// This device's folder for UI prefs, or null while the id is unknown.
  String? prefsDir() {
    final id = deviceId();
    return id == null ? null : deviceDir(id);
  }
}

/// Where the rApp logs go: the same rules as `rapp_net::log::log_dir` (observability spec §3).
String logDir(Map<String, String> env, String os) {
  final dir = _v(env, 'RAPP_LOG_DIR');
  if (dir != null) return dir;
  final rappHome = _v(env, 'RAPP_HOME');
  if (rappHome != null) return os == 'windows' ? '$rappHome\\local\\logs' : '$rappHome/local/logs';
  switch (os) {
    case 'macos':
      return '${_v(env, 'HOME') ?? '.'}/Library/Logs/rapp';
    case 'windows':
      final base = _v(env, 'LOCALAPPDATA') ??
          (_v(env, 'USERPROFILE') != null ? '${_v(env, 'USERPROFILE')}\\AppData\\Local' : '.');
      return '$base\\rapp\\logs';
    default:
      final home = _v(env, 'HOME') ?? '.';
      return '${_v(env, 'XDG_STATE_HOME') ?? '$home/.local/state'}/rapp';
  }
}

/// `RAPP_BIN_DIR`, else the directory of the running executable
/// (on macOS `rapp.app/Contents/MacOS`).
String binDir(Map<String, String> env, String executable) {
  final d = env['RAPP_BIN_DIR'];
  if (d != null && d.isNotEmpty) return d;
  return File(executable).parent.path;
}

/// Full path of [name] in [dir] if it exists (`.exe` added on Windows).
String? findBinary(String name, String dir, String os, {bool Function(String)? exists}) {
  final sep = exists != null ? (os == 'windows' ? '\\' : '/') : Platform.pathSeparator;
  final file = '$dir$sep$name${os == 'windows' ? '.exe' : ''}';
  return (exists ?? (p) => File(p).existsSync())(file) ? file : null;
}
