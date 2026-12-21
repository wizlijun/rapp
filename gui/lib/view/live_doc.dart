// A document on a phone or tablet that is kept as it is on its device (live documents spec §6): what the hub says of it,
// in words for the reader's page, and when 「刷新」 is offered. The hub gets the file and checks it; here it is only told
// that the copy is another one.
import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';

import '../canvas/canvas_controller.dart' show canvasTime;
import '../l10n/phone/phone_l10n.dart';

/// Who tells how a document stands on its device.
abstract class LiveSource {
  /// The hub's `doc` events of it, from now until the subscription ends.
  Stream<Map<String, dynamic>> open();

  /// Its device has the component on, as far as is known.
  bool get on;

  /// Has the file got now, whatever its device says to following it.
  void refresh();
}

enum _Is { live, noNet, offline, catching, late, off, gone, ended, tooBig, login }

class LiveDoc extends ChangeNotifier {
  /// [device]: what the device is called. [from]: when the copy shown is from, asked while no version of it is known.
  /// [onFresh]: the copy at that path is another one, and is to be read again; it may throw when that fails.
  LiveDoc(this._source, {required this.device, required this.from, required this.onFresh}) {
    _sub = _source.open().listen(_on);
  }

  final LiveSource _source;
  final String device;
  final DateTime Function() from;
  final void Function(String path) onFresh;

  late final StreamSubscription<Map<String, dynamic>> _sub;
  _Is? _is;
  var _git = false, _wasLive = false, _stopped = false;

  /// From when the version is that was live last, in Unix milliseconds.
  int? _at;

  /// The copy is another one than the page shows.
  var _unread = false;

  /// 「刷新」 was asked for, and nothing was heard since.
  bool get refreshing => _refreshing;
  var _refreshing = false;

  /// The copy shown is as the document was when the hub last spoke, although it is not followed.
  bool get current => _current;
  var _current = false;

  /// The last 「刷新」 brought nothing where the document is not followed: the copy is the one from before.
  bool get failed => _failed;
  var _failed = false;

  /// 「刷新」 was asked for, and what came of it is not known yet.
  var _asked = false;

  /// The hub has something to say within a second; one that says nothing for so long is gone.
  Timer? _patience;
  static const _patienceFor = Duration(seconds: 5);

  /// Not followed, and nothing to say of it: its device is an older one, or has the component off.
  bool get _silent => !_wasLive && (_is == _Is.off || (_is == _Is.login && !_source.on));

  /// What [line] says is no cause for concern.
  bool get calm => (_is == _Is.live && !_git) || _is == _Is.catching;

  void _on(Map<String, dynamic> m) {
    if (_stopped) return;
    final why = m['why'];
    var now = switch (m['state']) {
      'live' => _Is.live,
      'catching' => _Is.catching,
      'late' => _Is.late,
      'away' => why == 'no_net' ? _Is.noNet : _Is.offline,
      'still' => switch (why) {
          'gone' => _Is.gone,
          'ended' => _Is.ended,
          'too_big' => _Is.tooBig,
          'login' => _Is.login,
          _ => _Is.off,
        },
      _ => null, // of a newer hub
    };
    if (now == null) return;
    final behind = now == _Is.catching || now == _Is.late;
    // The hub went or came, which is nothing to a document that it does not follow.
    if (behind && _silent && !_refreshing) return;
    _patience?.cancel();
    _refreshing = false;
    _failed = _asked && (now == _Is.off || now == _Is.login) && m['path'] is! String;
    if (!behind) _asked = false;
    _current = false;
    if (m['path'] case final String path) {
      _unread = _unread || m['fresh'] == true;
      if (_unread) {
        try {
          onFresh(path);
          _unread = false;
        } catch (_) {
          // The page still shows the one before.
          if (now == _Is.live) now = _Is.late;
        }
      }
      _current = !_unread;
      if (!_unread) _at = now == _Is.live && m['at'] is int ? m['at'] as int : null;
    }
    _git = m['git'] == true;
    _wasLive = _wasLive || now == _Is.live;
    _is = now;
    notifyListeners();
  }

  /// How the document stands, in [w]'s language; null: there is nothing to say.
  String? line(PhoneL10n w) {
    if (_silent) return null;
    String time() => canvasTime((_at ?? from().millisecondsSinceEpoch) ~/ 1000, clock.now());
    return switch (_is) {
      null => null,
      _Is.live => _git ? w.viewLiveGit : w.viewLiveUpdated(time(), device),
      _Is.noNet => w.viewLiveNoNet(time()),
      _Is.offline => w.viewLiveOffline(device, time()),
      _Is.catching => w.viewLiveCatching,
      _Is.late => w.viewLiveLate,
      _Is.off => w.viewLiveOff,
      _Is.gone => w.viewLiveGone,
      _Is.ended => w.viewLiveEnded,
      _Is.tooBig => w.viewLiveTooBig,
      _Is.login => w.viewLiveLogin(device),
    };
  }

  bool get canRefresh => switch (_is) { _Is.late || _Is.off || _Is.gone || _Is.login => true, _ => false };

  /// Gets the file now, once until the hub has answered.
  void refresh() {
    if (_stopped || _refreshing || !canRefresh) return;
    _refreshing = _asked = true;
    _failed = false;
    _source.refresh();
    _patience = Timer(_patienceFor, () {
      _refreshing = _asked = false;
      _failed = true;
      notifyListeners();
    });
    notifyListeners();
  }

  /// Follows it no longer.
  void stop() {
    if (_stopped) return;
    _stopped = true;
    _patience?.cancel();
    unawaited(_sub.cancel());
  }

  @override
  void dispose() {
    stop();
    super.dispose();
  }
}

/// What the page says of changes out of sight (gui/pages/src/reader.ts `UpdateWords`); it puts their number for {n}.
Map<String, Map<String, String>> updateWords(PhoneL10n w) => {
      'below': {'one': w.viewLiveBelowOne, 'many': w.viewLiveBelowMany('{n}')},
      'above': {'one': w.viewLiveAboveOne, 'many': w.viewLiveAboveMany('{n}')},
    };
