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

/// One whose document can be more than read (live documents step 2 spec §11). Apart from [LiveSource], which others have too.
abstract class DeskSource implements LiveSource {
  DocDesk? get desk;
}

/// Where a page writes a document and asks for what is around it.
abstract class DocDesk {
  /// What can be done with it now, and each time that is another. Nothing comes from an older device, nor from one with the
  /// component off: then the page is as if there were no desk.
  Stream<DocMore> get more;

  /// What this phone or tablet is called, as it stands in the versions; null: not known.
  String? get me;

  /// Keeps [act] here and sends it when it can: its number. Throws a HubException when it cannot be kept.
  Future<String> send(Map<String, dynamic> act, {required String base});

  /// `notes`, `log`, `asks`, `version` (with [rev]). Throws when its device cannot say.
  Future<Map<String, dynamic>> read(String what, {String? rev});

  /// The versions [a] and [b] compared, block by block ('' for [b]: the copy shown here). Throws when its device cannot say
  /// (live documents step 3 spec §9; C group contract §1.3).
  Future<Map<String, dynamic>> compare(String a, String b);

  /// Tells its device that [part] (`heading`, `old`) is being written here, or no more ([off]): step 3 spec §6.3. Nothing
  /// comes back; the page says it again every ten seconds while it writes.
  void hold(Map<String, String> part, {bool off = false});

  /// The changes that have not got to its device, those of its other documents too.
  Future<List<Map<String, dynamic>>> out();
  Future<void> drop(String mid);
}

/// A part of the document that another device is writing in (step 3 spec §6.3): its heading ('' for all of it), what the device
/// is called, and until when, in Unix milliseconds.
typedef DocHeld = ({String heading, String by, int until});

/// Another computer that the document is kept on now (step 3 spec §11.5): its id, what it is called, since when.
typedef DocMoved = ({String device, String name, int at});

/// The computer that the document was kept on before it was switched here (step 3 spec §11.4), when, and how many of its changes
/// came after: null while that is not known.
typedef DocSwitched = ({String id, String name, String addr, int at, int? behind});

/// A `doc_more` event.
class DocMore {
  const DocMore({
    this.write = false,
    this.open = false,
    this.why,
    this.noteRev,
    this.view,
    this.conflicts = 0,
    this.covered = 0,
    this.redone = 0,
    this.waiting = 0,
    this.stuck = 0,
    this.merge = false,
    this.held = const [],
    this.home,
    this.moved,
    this.switched,
    this.merged = false,
  });

  factory DocMore.fromJson(Map<String, dynamic> m) {
    final more = m['more'] is Map ? m['more'] as Map : const {}, out = m['out'] is Map ? m['out'] as Map : const {};
    String? word(Object? v) => v is String && v.isNotEmpty ? v : null;
    int count(Object? v) => v is int && v > 0 ? v : 0;
    return DocMore(
      write: more['write'] == true,
      open: more['open'] == true,
      why: word(more['why']),
      noteRev: word(more['note_rev']),
      view: word(m['view']),
      conflicts: count(more['conflicts']),
      covered: count(more['covered']),
      redone: count(more['redone']),
      waiting: count(out['waiting']),
      stuck: count(out['stuck']),
      merge: more['merge'] == true,
      held: [
        for (final h in more['held'] is List ? more['held'] as List : const [])
          if (h is Map && h['by'] is String && (h['by'] as String).isNotEmpty && h['until'] is int)
            (heading: h['heading'] is String ? h['heading'] as String : '', by: h['by'] as String, until: h['until'] as int),
      ],
      home: more['home'] is Map
          ? {for (final MapEntry(:key, :value) in (more['home'] as Map).entries) if (key is String && value is String) key: value}
          : null,
      moved: switch (more['moved']) {
        {'device': final String device, 'name': final String name, 'at': final int at} => (device: device, name: name, at: at),
        _ => null,
      },
      switched: switch (m['switched']) {
        {'from': {'id': final String id, 'name': final String name, 'addr': final String addr}, 'at': final int at} =>
          (id: id, name: name, addr: addr, at: at, behind: (m['switched'] as Map)['behind'] is int ? (m['switched'] as Map)['behind'] as int : null),
        _ => null,
      },
      merged: out['merged'] == true,
    );
  }

  /// It can be written in; it is one that a program handed over for good (`rapp doc open`).
  final bool write, open;

  /// Why it cannot (spec §4.2; `off`: its device has writing off).
  final String? why;

  /// Changes with its notes; null: it has none.
  final String? noteRev;

  /// The copy with what is not sent yet put in; null: there is nothing of that.
  final String? view;

  /// Paragraphs that both sides changed; changes that somebody wrote over; what is not sent; what cannot be.
  final int conflicts, covered, waiting, stuck;

  /// Changes that were written over and put back by itself of late (step 3 spec §7): they can be taken back.
  final int redone;

  /// Its device puts changes together sentence by sentence (step 3): only then can a section or all of it be written anew.
  final bool merge;

  /// What other devices are writing in now.
  final List<DocHeld> held;

  /// Where it is (`vault` or `git`, and `rel`); null: in neither, so no other computer can have it.
  final Map<String, String>? home;

  /// It is kept on another computer now; null: it is not.
  final DocMoved? moved;

  /// It came here from another computer; null: it did not.
  final DocSwitched? switched;

  /// The last change that was written was put together with what others wrote (step 3 spec §6.4).
  final bool merged;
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

  bool get live => _is == _Is.live;

  /// Its device cannot be asked, though this phone or tablet is on the network (step 3 spec §11.1).
  bool get offline => _is == _Is.offline;

  /// Why its device does not follow it, in the hub's word (`off`, `old`, `login`, …); null: it does, or cannot be asked now.
  String? get offWhy => _is == _Is.off || _is == _Is.login ? _offWhy ?? 'off' : null;
  String? _offWhy;

  /// The document is not there any more, or can be asked for no more: nothing written now would get into it.
  bool get over => _is == _Is.gone || _is == _Is.ended || _is == _Is.tooBig;

  /// The version of the copy shown; '' when the hub did not say.
  String get rev => _rev;
  var _rev = '';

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
      if (!_unread) _rev = m['rev'] is String ? m['rev'] as String : '';
      _current = !_unread;
      if (!_unread) _at = now == _Is.live && m['at'] is int ? m['at'] as int : null;
    }
    _git = m['git'] == true;
    _wasLive = _wasLive || now == _Is.live;
    _is = now;
    _offWhy = why is String ? why : null;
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
