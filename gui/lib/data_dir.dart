// Creates the data root layout and copies the old config into it (spec §1-§2); mirrors rust/net/src/datadir.rs.
// No `.gitignore` any more (center-sync spec §7.8); one already there is left alone.
import 'dart:convert';
import 'dart:io';
import 'dart:math';

const dataReadme = r'''# rapp 数据目录

rApp 的所有数据都在这个目录里。

## 子目录

- `shared/`：所有设备共用，放 app 配置 `apps.json` 和项目、常用 `projects.json`。
- `devices/<设备id>/`：每台设备一份，只由这台设备写，放 `device.json`（这台是什么）和 `gui.json`（界面偏好）。
  `needs-log/` 是「需要你」的提醒日志：出现了什么、你怎么处理的，一天一个 `YYYY-MM-DD.jsonl`，只在这台设备上，不同步；里面有程序提问的原文。`needs-quiet.json` 是你忽略的提醒，会同步到你所有的设备。`host-call.json` 是「Host 怎么叫你」，和常用语一样经中心服务同步。`owner-face.json` 是「你的头像」（一张不超过 64 KB 的图），也一样同步；本机的服务读它，交给 `rapp chat ls`。
  `res-log/` 记终端交出了哪些文件、别的设备取了什么、这台取了什么：时间、设备、路径、大小和结果，一天一个 `YYYY-MM-DD.jsonl`，只在这台设备上，不同步；不记文件内容。
  `inputs/` 里是写作面板发出去的话，一天一个 `YYYY-MM-DD.jsonl`，一行一条记录（格式见规格《输入记录》）：`v, id, ts, kind, from, host, app, session, run, window, projects, text, blocks, result, after, source`，只在末尾加行。里面是你的原话，可能有私事，和钉住的剪贴板同样对待。
- `agent/`：agent 的上下文。rApp 只建目录和 `agent/README.md`，里面的内容归你和 agent。
- `clipboard/`：钉住的文字条目，一条一个 `<时间>-<短标题>.md`。
- `files/`：二进制。`files/transfers/` 是收发的文件，`files/clipboard/` 是钉住的图片和文件。
  `files/from/<设备id>/` 是从那台设备取来的文件，按它在那边的路径放；第一次取的时候才建，只有你能打开。对方删了，这里的还在；rApp 不会自动清理。名字以 `.rapp-part` 结尾的是没取完的，再取一次会接着传。
  别的设备用 `rapp res put` 送来的放在 `files/from/<发送方编号>/<年月日>/`，同名的不会盖掉，会加上 -2、-3；送到一半的也是 `.rapp-part`，对方再送一次会接着传。
  `files/cards/` 是给文档配的卡片和大纲（`rapp res card`、`rapp res toc` 写的），按文档的绝对路径放，名字后面加 `.card.md` 或 `.toc.md`；第一次写的时候才建，只有你能打开。文档删了，这里的还在；rApp 不会自动清理。删掉不要紧，可以再写。
  `files/pasted/` 是加到终端输入框里的图片和文件的副本：发出去或去掉以后就删。要送到别的设备的放在 `files/pasted/sending/`，rApp 每次启动时清空它。发给本机终端的，贴来的图片和原件已经不在的文件会留下副本，因为终端里写的是副本的路径；这些 rApp 不会自动清理。
- `local/`：本机私有，不同步。口令、密钥、`service.json`、`hosts.json` 等机密只在这里。
  `local/drafts/` 是没发出去的草稿，每个会话一个文件。
  `local/id-changed.json` 记这台设备的编号换过（旧编号、新编号、时间）。`local/relay-registered.json` 记已经在哪个中继登记过这个编号。`local/device-names.json` 是别的设备名字的本机缓存。`local/ctx.json` 记各项目的上下文仓库在这台的哪个目录（`rapp ctx here` 写）。
  `local/auth/` 是通行包（`rapp auth`）：`out/` 是这台给出去的，`in/` 是这台收到的，`log.jsonl` 记什么时候给了谁、谁来取过。里面有通行证，没有真密钥。
  `local/term/` 是文本终端的本机状态。`hist/` 是终端历史，一个终端一个文件：你说过的话、跑过的命令、程序每次停下时屏幕上的字。`saved/` 记每个终端在哪个目录、上次的命令、怎么结束的，恢复终端也用它。只有你能打开，不同步。里面可能有私事，也可能有没认出来的密钥，当作机密对待。不想记，关掉「全局设置」里的「记录终端历史」。
  不要把 `local/` 拷到别的电脑上用：两台设备会用同一个编号，后一台会被改号。

## 同步

- 常用语和命令、布局、项目和常用、我的 app 配置、输入历史、钉住的文字、状态规则，经中心服务同步到你所有的设备。
- 界面偏好（`gui.json`）每台各存一份，不同步。
- `agent/` 和 `files/` 不由 rApp 同步。想在设备之间同步，可以用 Syncthing、iCloud 云盘、坚果云等文件夹同步工具，指向这两个文件夹。

## 其他

- 日志：macOS 在 `~/Library/Logs/rapp`；Linux 在 `$XDG_STATE_HOME/rapp`（默认 `~/.local/state/rapp`）。设置 `RAPP_HOME` 时在 `$RAPP_HOME/local/logs`，`RAPP_LOG_DIR` 可单独指定。
- 这个目录的位置可以在 rApp 设置页的「数据目录」里改。
''';

const agentReadme = r'''# agent 上下文

这里放 agent 的上下文，内容归用户和 agent，rApp 不动。
改 rApp 的配置前，先读 rApp 仓库里的《配置规范总览》：`docs/superpowers/specs/2026-11-13-rapp-config-reference.md`。
''';

/// First line of `README.md`; how other code recognises a rApp data dir.
const readmeMarker = '# rapp 数据目录';
const migratedFrom = 'migrated-from';

/// Makes the layout, writes the texts that are missing, and copies the old config in once.
/// Returns whether this call migrated. Copies only; [legacy] is never changed. No [legacy] (iOS): nothing to copy.
/// Throws [FileSystemException] on failure.
bool prepareDataDir(String root, String? legacy, {bool chmod = true}) {
  _noChmod = !chmod;
  for (final d in ['shared', 'shared/state_rules', 'devices', 'agent', 'clipboard', 'files/transfers', 'files/clipboard']) {
    Directory('$root/$d').createSync(recursive: true);
  }
  final loc = '$root/local';
  Directory(loc).createSync(recursive: true);
  _chmod('700', loc);
  for (final (path, text) in [
    ('$root/README.md', dataReadme),
    ('$root/agent/README.md', agentReadme),
  ]) {
    final f = File(path);
    if (!f.existsSync()) f.writeAsStringSync(text);
  }
  // Client-only Linux installs may never have started rapp-service. Preserve
  // their saved hosts, projects and preferences even without a service.json.
  final currentId = _serviceId('$loc/service.json');
  if (currentId != null) _copyIfMissing('$loc/gui.json', '$root/devices/$currentId/gui.json');
  if (legacy == null || File('$loc/$migratedFrom').existsSync()) return false;
  final table = <(String, String)>[
    ('hosts.json', '$loc/hosts.json'),
    ('update.json', '$loc/update.json'),
    ('update-applied.json', '$loc/update-applied.json'),
    ('permission-guide-shown', '$loc/permission-guide-shown'),
    ('workspace.json', '$root/shared/workspace.json'),
    ('apps.json', '$root/shared/apps.json'),
  ];
  final id = currentId ?? _serviceId('$legacy/service.json');
  table.add(('gui.json', id == null ? '$loc/gui.json' : '$root/devices/$id/gui.json'));
  table.add(('service.json', '$loc/service.json'));
  if (!table.any((e) => File('$legacy/${e.$1}').existsSync())) return false;
  for (final (old, nu) in table) {
    _copyIfMissing('$legacy/$old', nu);
  }
  writePrivate('$loc/$migratedFrom', utf8.encode('$legacy\n'));
  return true;
}

/// Adopt (D12): copies each file of `from/local/` that `to/local/` lacks. That data is this device's own and
/// never synced. `service.json` goes last. Never overwrites; [from] is not changed.
void copyLocalIfMissing(String from, String to) {
  final src = '$from/local', dst = '$to/local';
  Directory(dst).createSync(recursive: true);
  _chmod('700', dst);
  if (!Directory(src).existsSync()) return;
  final rel =
      Directory(src)
          .listSync(recursive: true, followLinks: false)
          .whereType<File>()
          .map((f) => f.path.substring(src.length + 1))
          .where((r) => r != 'service.json')
          .toList()
        ..sort();
  for (final r in [...rel, 'service.json']) {
    _copyIfMissing('$src/$r', '$dst/$r');
  }
}

/// True when `dir/README.md` starts with [readmeMarker].
bool isRappDataDir(String dir) {
  try {
    final text = File('$dir/README.md').readAsStringSync();
    return text.split('\n').first.trimRight() == readmeMarker;
  } catch (_) {
    return false;
  }
}

/// This device's id when no rapp-service picks one (iOS): `local/service.json`'s `id`, made on the first
/// start (9 digits, like `rapp_net::crypto::random_id`) with the file's other fields kept, plus
/// `devices/<id>/device.json`. Input records and `gui.json` need it. An empty [name] keeps the one
/// written before. Throws when `service.json` cannot be read as JSON (it holds the relay and key: never
/// overwritten then) or a write fails.
String ensureDeviceId(String root, {required String name, required String os}) {
  final path = '$root/local/service.json';
  final f = File(path);
  final Map<String, Object?> svc;
  if (f.existsSync()) {
    final v = jsonDecode(f.readAsStringSync());
    if (v is! Map<String, Object?>) throw FormatException('service.json is not an object', path);
    svc = v;
  } else {
    svc = {};
  }
  var id = svc['id'];
  if (id is! String || !isValidDeviceId(id)) {
    id = _randomId();
    svc['id'] = id;
    writePrivate(path, utf8.encode(jsonEncode(svc)));
  }
  final dev = '$root/devices/$id/device.json';
  var n = name;
  if (n.isEmpty) {
    try {
      final old = jsonDecode(File(dev).readAsStringSync());
      if (old is Map && old['name'] is String) n = old['name'] as String;
    } catch (_) {}
  }
  final bytes = utf8.encode('${const JsonEncoder.withIndent('  ').convert({'id': id, 'name': n, 'os': os})}\n');
  final d = File(dev);
  if (!d.existsSync() || !_same(d.readAsBytesSync(), bytes)) writePrivate(dev, bytes);
  return id;
}

/// 9 digits, not starting with 0 (`rapp_net::crypto::is_valid_id`; both pass rust/net/tests/id_samples.json).
bool isValidDeviceId(String id) => RegExp(r'^[1-9][0-9]{8}$').hasMatch(id);

String _randomId() => '${100000000 + Random.secure().nextInt(900000000)}';

/// How many new ids a device takes before it stops (same as rapp-service's `id_change::MAX_CHANGES`).
const maxIdChanges = 3;

/// A new id after the relay said `id taken`, the Dart side of rapp-service's `id_change::regenerate`.
/// [localDir] is `<root>/local`. Writes the new id into `service.json` (other fields stay) and notes it in
/// `id-changed.json` as `{from, to, at, n}` (`from` is the first old id). Returns null once it has changed
/// [maxIdChanges] times. The caller restarts the hub. Throws when `service.json` cannot be read as JSON
/// (never overwritten then) or a write fails.
String? regenerateDeviceId(String localDir, String old) {
  final changed = '$localDir/id-changed.json';
  Map? prev;
  try {
    final v = jsonDecode(File(changed).readAsStringSync());
    if (v is Map) prev = v;
  } catch (_) {}
  final n = prev?['n'] is int ? prev!['n'] as int : 0;
  if (n >= maxIdChanges) return null;
  final path = '$localDir/service.json';
  final Map<String, Object?> svc;
  if (File(path).existsSync()) {
    final v = jsonDecode(File(path).readAsStringSync());
    if (v is! Map<String, Object?>) throw FormatException('service.json is not an object', path);
    svc = v;
  } else {
    svc = {};
  }
  var id = _randomId();
  while (id == old) {
    id = _randomId();
  }
  svc['id'] = id;
  final from = prev?['from'] is String ? prev!['from'] as String : old;
  final at = DateTime.now().millisecondsSinceEpoch ~/ 1000;
  // The note first: a crash in between leaves a note for an id that was not taken, never a changed id without it.
  writePrivate(changed, utf8.encode(jsonEncode({'from': from, 'to': id, 'at': at, 'n': n + 1})));
  writePrivate(path, utf8.encode(jsonEncode(svc)));
  return id;
}

/// The name the person gave this phone or pad: `local/service.json`'s `name`; null when there is none (or the file
/// cannot be read), then the system's name is used.
String? savedDeviceName(String localDir) {
  try {
    final v = jsonDecode(File('$localDir/service.json').readAsStringSync());
    final n = v is Map ? v['name'] : null;
    return n is String && n.trim().isNotEmpty ? n : null;
  } catch (_) {
    return null;
  }
}

/// Keeps [name] (already checked and trimmed by the caller) as `service.json`'s `name`, the other fields as they
/// are. Throws when `service.json` cannot be read as JSON (never overwritten then) or the write fails.
void saveDeviceName(String localDir, String name) {
  final path = '$localDir/service.json';
  final Map<String, Object?> svc;
  if (File(path).existsSync()) {
    final v = jsonDecode(File(path).readAsStringSync());
    if (v is! Map<String, Object?>) throw FormatException('service.json is not an object', path);
    svc = v;
  } else {
    svc = {};
  }
  svc['name'] = name;
  writePrivate(path, utf8.encode(jsonEncode(svc)));
}

bool _same(List<int> a, List<int> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

String? _serviceId(String path) {
  try {
    final v = jsonDecode(File(path).readAsStringSync());
    final id = v is Map ? v['id'] : null;
    if (id is String && RegExp(r'^[A-Za-z0-9_-]+$').hasMatch(id)) return id;
  } catch (_) {}
  return null;
}

void _copyIfMissing(String from, String to) {
  if (File(to).existsSync() || !File(from).existsSync()) return;
  writePrivate(to, File(from).readAsBytesSync());
}

/// Writes [data] with mode 0600 via a temp file and a rename.
void writePrivate(String path, List<int> data) {
  File(path).parent.createSync(recursive: true);
  final tmp = File('$path.tmp');
  tmp.writeAsBytesSync(const []);
  _chmod('600', tmp.path);
  tmp.writeAsBytesSync(data, flush: true);
  tmp.renameSync(path);
}

/// Set by every [prepareDataDir]: Android's sandbox keeps the data private and it starts no `chmod` process.
bool _noChmod = false;

void _chmod(String mode, String path) {
  if (_noChmod) return;
  // iOS starts no processes; Windows relies on rapp-service ACLs (§13.2).
  if (Platform.pathSeparator == '\\' || Platform.isIOS) return;
  final r = Process.runSync('chmod', [mode, path]);
  if (r.exitCode != 0) throw FileSystemException('chmod $mode failed: ${r.stderr}'.trim(), path);
}
