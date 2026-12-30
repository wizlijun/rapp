// What became of each line said by holding an avatar on the round table (rt-voice-lost 12-27, round-table spec §5.6.1):
// one JSON line per step in `<log dir>/rt-say.log` (next to the service's service.log), by the line's number. Never the
// words: their length and how each step went. The service notes the same number (`chat_say`) and so does the Host's
// device (`host_send_in`), so a line that went missing can be followed to where it stopped.
import 'dart:convert';
import 'dart:io';
import 'dart:math';

/// A file grows to this size, then becomes `rt-say.log.1` (the one old file kept), as service.log does.
const rtSayLogMax = 512 * 1024;

const rtSayLogFile = 'rt-say.log';

final _rand = Random.secure();

/// A line's number: `v` and 8 hex digits, new for each hold.
String rtTraceId() => 'v${List.generate(4, (_) => _rand.nextInt(256).toRadixString(16).padLeft(2, '0')).join()}';

class RtSayLog {
  RtSayLog({required this.dir, DateTime Function()? clock}) : _clock = clock ?? DateTime.now;

  /// The folder of rApp's logs; null: nothing is written (a test, or no folder known).
  final String? Function() dir;
  final DateTime Function() _clock;

  /// Every record as it is made, written or not (tests).
  void Function(Map<String, Object?> record)? onNote;

  /// One step of line [trace]: [step] (`hold`, `listen`, `let go`, `heard`, `said`, `dropped`), the words' length
  /// and how it went; [device]: whose avatar (a device id), [everyone]: the owner's seat (大群).
  void note(String trace, String step, {int? len, String? result, String? device, bool? everyone}) {
    final r = <String, Object?>{
      'ts': _clock().toUtc().toIso8601String(),
      'ev': 'rt_say',
      'trace': trace,
      'step': step,
      'len': ?len,
      'result': ?result,
      'device': ?device,
      'everyone': ?everyone,
    };
    _write(r);
  }

  /// One line a Host's voice said on the phone (`ev: rt_speak`, speak.dart's stats): timings and sizes, never the words.
  void speak(Map<String, Object?> stats) => _write({'ts': _clock().toUtc().toIso8601String(), 'ev': 'rt_speak', ...stats});

  void _write(Map<String, Object?> r) {
    onNote?.call(r);
    final d = dir();
    if (d == null || d.isEmpty) return;
    try {
      Directory(d).createSync(recursive: true);
      final f = File('$d${Platform.pathSeparator}$rtSayLogFile');
      if (f.existsSync() && f.lengthSync() > rtSayLogMax) f.renameSync('${f.path}.1');
      f.writeAsStringSync('${jsonEncode(r)}\n', mode: FileMode.append, flush: true);
    } on FileSystemException {
      // A log that cannot be written never stops a line from being said.
    }
  }
}
