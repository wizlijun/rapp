// Shots for rt-voice-lost (12-27): the group chat a hold on the owner's seat opens when its line did not go, the words
// in the input and why over it. Only with a directory:
//   flutter test test/roundtable/rt_voice_lost_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<a directory>
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_words.dart';
import 'package:rapp/chat/everyone_model.dart';
import 'package:rapp/chat/everyone_page.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/ui/tokens.dart';

import '../ui/paper_screens.dart' show loadShotFonts;

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const _shot = Key('shot');

Map<String, Object?> _group() => {
      'ok': true,
      'all': true,
      'lead': 'm4',
      'notes': 'ok',
      'hosts': [
        {'device': 'm4', 'device_name': 'Laobu', 'name': '老布', 'status': 'idle', 'lead': true},
        {'device': 'mac2', 'device_name': 'Taichi', 'name': '森·太一', 'status': 'working'},
        {'device': 'x1', 'device_name': 'Xiaobu', 'name': '小布', 'status': 'idle'},
      ],
      'rows': [
        {'kind': 'turn', 'at': 100, 'device': 'm4', 'name': '老布', 'who': {'kind': 'me'}, 'text': '周报什么时候好？', 'answer': {'at': 110, 'text': '四点前。'}},
        {'kind': 'turn', 'at': 120, 'device': 'x1', 'name': '小布', 'who': {'kind': 'term', 'label': 'Laobu 老布'}, 'from_host': {'device': 'm4', 'name': '老布'}, 'text': '东家问周报', 'answer': {'at': 130, 'text': '在写。'}},
      ],
    };

void main() {
  final skip = _dir.isEmpty;
  final w = lookupChatL10n(const Locale('zh'));

  setUpAll(() async {
    if (_dir.isEmpty) return;
    Directory(_dir).createSync(recursive: true);
    await loadShotFonts();
  });

  final cases = <String, String>{
    'interrupted': w.rtTalkInterrupted,
    'not-sent': chatSendWord(w, ChatSend.notSent('x', 'offline'), device: 'Laobu'),
    'unsure': w.rtTalkUnsure,
  };
  for (final theme in [RappTheme.matrix, RappTheme.paper]) {
    for (final MapEntry(key: name, value: why) in cases.entries) {
      testWidgets('group chat with the words kept: $name in ${theme.name}', skip: skip, (tester) async {
        tester.view.physicalSize = const Size(600, 760);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        await tester.pumpWidget(RepaintBoundary(
          key: _shot,
          child: MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: themeDataFor(theme, platform: TargetPlatform.windows),
            home: Scaffold(
              body: EveryonePage(
                load: ({pair, sent = const []}) async => Everyone.fromJson(_group()),
                refresh: const Duration(hours: 1),
                say: (device, text) async => ChatSend.notSent(text, 'x'),
                draft: '我说话你们听得见吗',
                draftWhy: why,
              ),
            ),
          ),
        ));
        for (var i = 0; i < 4; i++) {
          await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
          await tester.pump(const Duration(milliseconds: 100));
        }
        await tester.runAsync(() async {
          final b = tester.renderObject<RenderRepaintBoundary>(find.byKey(_shot));
          final img = await b.toImage(pixelRatio: 2);
          final data = await img.toByteData(format: ui.ImageByteFormat.png);
          File('$_dir/group-$name-${theme.name}.png').writeAsBytesSync(data!.buffer.asUint8List());
        });
      });
    }
  }
}
