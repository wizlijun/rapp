// Fakes for the character table's tests: a pane that keeps every call and says what it is told, and a sync whose
// rounds answer as set.
import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:rapp/char_table/char_table_pane.dart';
import 'package:rapp/char_table/power.dart';
import 'package:rapp/char_table/speak.dart' show CharSpeakSound;
import 'package:rapp/char_table/sync.dart';

class FakeCharTablePane implements CharTablePane {
  /// Every call, in order: its name and what it carried.
  final calls = <(String, Object?)>[];
  final _events = StreamController<CharTableEvent>.broadcast(sync: true);
  bool closed = false;

  /// How many times the view was made again: the fake view is keyed by it.
  int reopened = 0;

  void say(CharTableEvent e) => _events.add(e);

  List<Object?> callsOf(String name) => [for (final (n, a) in calls) if (n == name) a];

  List<Map<String, Object?>> get feeds => [for (final f in callsOf('feed')) f as Map<String, Object?>];

  @override
  CharRtHandler? rt;

  @override
  Future<void> voice(Map<String, Object?> v) async => calls.add(('voice', v));

  @override
  Future<void> speak(Map<String, Object?> v) async => calls.add(('speak', v));

  @override
  Future<void> audio() async => calls.add(('audio', null));

  @override
  CharSpeakSound? sound;

  @override
  Future<void> tvAllow(String? origin) async => calls.add(('tv', origin));

  @override
  Widget view() => SizedBox.expand(key: ValueKey(('fake-char-table', reopened)));

  @override
  Stream<CharTableEvent> get events => _events.stream;

  @override
  Future<void> feed(Map<String, Object?> s) async => calls.add(('feed', s));

  @override
  Future<void> packs() async => calls.add(('packs', null));

  @override
  Future<void> focus(String? device) async => calls.add(('focus', device));

  @override
  Future<void> power(CharPower p) async => calls.add(('power', p));

  @override
  Future<void> visible(bool on) async => calls.add(('visible', on));

  @override
  Future<void> bar(double right, double bottom) async => calls.add(('bar', (right, bottom)));

  @override
  Future<void> probe(String query) async => calls.add(('probe', query));

  @override
  Future<void> reopen() async {
    reopened++;
    calls.add(('reopen', null));
  }

  @override
  Future<void> close() async {
    closed = true;
    calls.add(('close', null));
  }
}

/// A sync whose rounds answer [results] in turn (then [SyncResult.same]); [online] as set.
class FakeSync implements CharTableSync {
  FakeSync({List<SyncResult>? results, this.devices = const ['a']}) : results = results ?? [];
  final List<SyncResult> results;
  List<String> devices;
  int rounds = 0;
  String? fromIs;

  @override
  List<String> Function() get online => () => devices;

  @override
  String? get from => fromIs;

  @override
  Future<SyncResult> once() async {
    rounds++;
    return results.isEmpty ? SyncResult.same : results.removeAt(0);
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}
