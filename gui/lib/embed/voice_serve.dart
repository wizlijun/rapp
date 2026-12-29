// `rapp voice start|stop|cancel` (rapp-voice spec 2026-12-29): another program on this computer (the round table) borrows
// rApp's hold-to-talk recogniser. The service passes each request down the app's `voice_serve` connection as an `op` line
// (`start` {id, max_ms} / `stop` {id} / `cancel` {id}); this records with [MainState.voice] as the 按住说话 button does (its
// engine, its permissions, its hotwords) and answers with `ev` lines of the same id: `started` {engine}, `partial` {text},
// `final` {text}, `error` {error}. The service does the rest: the number, the time limit, the log.
import 'dart:async';

import 'voice_input.dart';

class VoiceServe {
  VoiceServe({required this.voice, this.log, this.background = true});

  /// The recogniser now: null while 「内置语音输入」 is off, or where there is none.
  final VoiceInput? Function() voice;

  /// A line for the app's log: the step and the number, never the words.
  final void Function(String line)? log;

  /// Asked by another program (`rapp voice`): rApp need not be in front, and leaving it does not stop the recording
  /// ([VoiceInput.start]). False for rApp's own pages (the character table's `voice`), which record as the button does.
  final bool background;

  String? _id;
  VoiceInput? _v;
  void Function(Map<String, Object?>)? _send;
  String _said = '';
  bool _stopping = false;

  /// The number of the recording going on now; null when none is.
  String? get live => _id;

  /// One `op` line from the service; [send] answers on the same connection.
  void op(Map<String, dynamic> m, void Function(Map<String, Object?> ev) send) {
    final id = m['id'];
    if (id is! String) return;
    switch (m['op']) {
      case 'start':
        unawaited(_start(id, send));
      case 'stop' when id == _id:
        unawaited(_stop(id));
      case 'cancel' when id == _id:
        _cancel(id);
    }
  }

  /// The service's connection whose answers go to [send] went: a recording of it cannot go on.
  void lost(void Function(Map<String, Object?> ev) send) {
    final id = _id;
    if (id != null && _send == send) _cancel(id);
  }

  Future<void> _start(String id, void Function(Map<String, Object?>) send) async {
    final v = voice();
    final no = _id != null ? 'busy' : v == null ? 'off' : v.phase != VoicePhase.idle ? 'busy' : null;
    if (no != null || v == null) {
      log?.call('voice: rapp voice $id refused ($no)');
      return send({'id': id, 'ev': 'error', 'error': no});
    }
    _id = id;
    _v = v;
    _send = send;
    _said = '';
    _stopping = false;
    log?.call('voice: rapp voice $id start');
    final r = await v.start(background: background);
    if (_id != id) {
      // Dropped while it started: [_cancel] has told native.
      if (r == VoiceStart.ok) unawaited(v.cancel());
      return;
    }
    if (r != VoiceStart.ok) {
      _clear();
      final code = switch (r) {
        VoiceStart.asked => 'asked',
        VoiceStart.denied => 'denied',
        VoiceStart.preparing => 'preparing',
        VoiceStart.cancelled => 'interrupted',
        VoiceStart.noResponse => 'no_response',
        _ => 'unavailable',
      };
      log?.call('voice: rapp voice $id not started ($code)');
      return send({'id': id, 'ev': 'error', 'error': code});
    }
    v.onError = (code) {
      if (_id != id) return;
      _clear();
      log?.call('voice: rapp voice $id stopped ($code)');
      send({'id': id, 'ev': 'error', 'error': code.isEmpty ? 'failed' : code});
    };
    // The recogniser's own limit (5 min) is past the service's (300 s at most); it stops as a stop does.
    v.onMaxLength = () {
      if (_id == id) unawaited(_stop(id));
    };
    v.addListener(_words);
    send({'id': id, 'ev': 'started', 'engine': v.engineName});
  }

  void _words() {
    final v = _v, id = _id, send = _send;
    if (v == null || id == null || send == null || _stopping) return;
    if (v.text == _said || v.phase != VoicePhase.listening) return;
    _said = v.text;
    send({'id': id, 'ev': 'partial', 'text': _said});
  }

  Future<void> _stop(String id) async {
    final v = _v, send = _send;
    if (v == null || send == null || _stopping) return;
    _stopping = true;
    final text = await v.stop();
    if (_id != id) return;
    _clear();
    log?.call('voice: rapp voice $id final (${text.length})');
    send({'id': id, 'ev': 'final', 'text': text});
  }

  void _cancel(String id) {
    final v = _v;
    _clear();
    log?.call('voice: rapp voice $id cancelled');
    if (v != null) unawaited(v.cancel());
  }

  void _clear() {
    final v = _v;
    if (v != null) {
      v.removeListener(_words);
      v.onError = null;
      v.onMaxLength = null;
    }
    _id = null;
    _v = null;
    _send = null;
    _stopping = false;
  }
}
