// A document that can be written in, as a test has it (live documents step 2 spec §11).
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show HubException;
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/doc_work.dart';
import 'package:rapp/view/live_doc.dart';

class FakeDesk implements DocDesk {
  final bus = StreamController<DocMore>.broadcast(sync: true);
  final sent = <(Map<String, dynamic>, String)>[];
  final reads = <String>[], drops = <String>[];

  /// What each [read] gives, by what is asked for; none: its device cannot be reached.
  final answers = <String, Map<String, dynamic>>{};
  var items = <Map<String, dynamic>>[];

  /// What the next [send] runs into.
  String? refuses;

  @override
  String? me = 'My phone';
  @override
  Stream<DocMore> get more => bus.stream;

  Map<String, dynamic> get act => sent.last.$1;

  @override
  Future<String> send(Map<String, dynamic> act, {required String base}) async {
    if (refuses case final why?) throw HubException(why);
    sent.add((act, base));
    return 'm${sent.length}';
  }

  @override
  Future<Map<String, dynamic>> read(String what, {String? rev}) async {
    reads.add(rev == null ? what : '$what $rev');
    return answers[what] ?? (throw HubException('offline'));
  }

  /// What was held, and let go ([hold]'s off), in order.
  final holds = <(Map<String, String>, bool)>[];
  @override
  void hold(Map<String, String> part, {bool off = false}) => holds.add((part, off));

  /// Two versions compared: what [answers] has for 'compare'.
  @override
  Future<Map<String, dynamic>> compare(String a, String b) async {
    reads.add('compare $a $b');
    return answers['compare'] ?? (throw HubException('offline'));
  }

  @override
  Future<List<Map<String, dynamic>>> out() async => items;
  @override
  Future<void> drop(String mid) async {
    drops.add(mid);
    items = [...items.where((i) => i['mid'] != mid)];
  }
}

/// A [DocWork] of [desk], which has said [more].
DocWork workOf(FakeDesk desk, {DocMore more = const DocMore(write: true, noteRev: 'n1')}) {
  final work = DocWork(desk, device: 'Mac mini', base: () => 'r9');
  addTearDown(work.dispose);
  desk.bus.add(more);
  return work;
}

/// Puts up a page that opens [page] with a tap, on a phone's screen; what it gave is in the list.
Future<List<Object?>> openPage(WidgetTester t, WidgetBuilder page) async {
  t.view.physicalSize = const Size(390 * 3, 844 * 3);
  t.view.devicePixelRatio = 3;
  addTearDown(t.view.reset);
  final gave = <Object?>[];
  await t.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.matrix),
    home: Scaffold(
      body: Builder(
          builder: (c) => TextButton(
              onPressed: () async => gave.add(await Navigator.of(c).push<Object?>(MaterialPageRoute<Object?>(builder: page))), child: const Text('go'))),
    ),
  ));
  await t.tap(find.text('go'));
  await t.pumpAndSettle();
  return gave;
}
