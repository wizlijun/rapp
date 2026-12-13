// SF-261213-15: in Paper a dialog, a menu and a bottom sheet are there at once (no fade, no slide); the other themes
// keep Material's motion. And no place in lib/ opens one without passing popupMotion.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/phrases_page.dart' show editPhrase;
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/host_cron_dialog.dart' show CronJobDialog;
import 'package:rapp/ui/host_act_dialogs.dart' show confirmHostRestart;
import 'package:rapp/ui/tokens.dart';

Future<void> _page(WidgetTester tester, RappTheme theme) async {
  await tester.binding.setSurfaceSize(const Size(900, 800));
  addTearDown(() => tester.binding.setSurfaceSize(null));
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
    builder: (context, child) => paperScope(context, theme, child!),
    home: Scaffold(
      body: Builder(
        builder: (context) => Column(children: [
          RappButton.primary(
              key: const Key('open-dialog'), label: '对话框', onPressed: () => confirmHostRestart(context, '小明', null)),
          RappDropdown<String>(
            key: const Key('open-menu'),
            label: const Text('菜单'),
            current: 'a',
            items: const [RappMenuItem(value: 'a', label: '第一项'), RappMenuItem(value: 'b', label: '第二项')],
            onSelected: (_) {},
          ),
          RappButton.primary(key: const Key('open-sheet'), label: '底部弹层', onPressed: () => editPhrase(context)),
        ]),
      ),
    ),
  ));
  await tester.pump();
}

/// What the first frame after opening shows: the route's animation and every fade above [shown].
({double value, AnimationStatus status, List<double> fades}) _firstFrame(WidgetTester tester, Finder shown) {
  final route = ModalRoute.of(tester.element(shown))!;
  final fades = [
    for (final f in tester.widgetList<FadeTransition>(find.ancestor(of: shown, matching: find.byType(FadeTransition))))
      f.opacity.value,
  ];
  return (value: route.animation!.value, status: route.animation!.status, fades: fades);
}

final _opens = <(String, Key, Finder Function())>[
  ('a dialog (重新上岗)', const Key('open-dialog'), () => find.byType(Dialog)),
  ('a menu (RappDropdown → showRappMenu)', const Key('open-menu'), () => find.text('第二项')),
  ('a bottom sheet (常用语 editor)', const Key('open-sheet'), () => find.byType(BottomSheet)),
];

void main() {
  for (final (what, key, shown) in _opens) {
    testWidgets('Paper: $what is all there in the first frame (route animation done, opacity 1, no move after)', (tester) async {
      await _page(tester, RappTheme.paper);
      await tester.tap(find.byKey(key));
      await tester.pump();
      final f = _firstFrame(tester, shown());
      // ignore: avoid_print
      print('paper $what: route animation ${f.value} ${f.status.name}, fades ${f.fades}');
      expect(f.value, 1.0);
      expect(f.status, AnimationStatus.completed);
      expect(f.fades.every((o) => o == 1.0), isTrue);
      // And it does not move or grow afterwards: the first frame is the settled one. (Not "no ticker at all": the
      // pressed box's own Material highlight, see-through in Paper, runs a ticker of its own for a frame.)
      final first = tester.getRect(shown());
      await tester.pump(const Duration(seconds: 1));
      expect(tester.getRect(shown()), first);
      expect(_firstFrame(tester, shown()).fades.every((o) => o == 1.0), isTrue);
    });

    for (final theme in RappTheme.values.where((t) => t != RappTheme.paper)) {
      testWidgets('${themeLabel(theme)}: $what still moves in as before', (tester) async {
        await _page(tester, theme);
        await tester.tap(find.byKey(key));
        await tester.pump();
        final f = _firstFrame(tester, shown());
        // ignore: avoid_print
        print('${theme.name} $what: route animation ${f.value} ${f.status.name}');
        expect(f.status, AnimationStatus.forward);
        expect(f.value, lessThan(1.0));
        await tester.pump(const Duration(seconds: 1));
      });
    }
  }

  for (final theme in [RappTheme.paper, RappTheme.matrix]) {
    testWidgets('${themeLabel(theme)}: the 定时任务 dialog\'s pick-one fields ${theme == RappTheme.paper ? 'open the app menu at once' : 'stay Material dropdowns'}',
        (tester) async {
      await tester.binding.setSurfaceSize(const Size(900, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
        builder: (context, child) => paperScope(context, theme, child!),
        home: const Scaffold(body: CronJobDialog(taken: {})),
      ));
      await tester.pump();
      final paper = theme == RappTheme.paper;
      expect(find.byType(DropdownButtonFormField<bool>), paper ? findsNothing : findsOneWidget);
      if (!paper) return;
      await tester.tap(find.byKey(const Key('cron-what')));
      await tester.pump();
      final f = _firstFrame(tester, find.text('跑一条命令').last);
      // ignore: avoid_print
      print('paper 定时任务「做什么」: route animation ${f.value} ${f.status.name}, fades ${f.fades}');
      expect(f.status, AnimationStatus.completed);
      expect(f.fades.every((o) => o == 1.0), isTrue);
      await tester.tap(find.text('跑一条命令').last);
      await tester.pump();
      expect(find.text('命令'), findsOneWidget, reason: 'picking still works');
    });
  }

  test('every dialog, sheet and menu opened in lib/ passes popupMotion', () {
    final calls = RegExp(r'\b(showDialog|showModalBottomSheet|showMenu|ModalBottomSheetRoute)\s*(<[^(]*>)?\s*\(');
    final motion = {
      'showDialog': 'animationStyle: popupMotion(',
      'showModalBottomSheet': 'sheetAnimationStyle: popupMotion(',
      'showMenu': 'popUpAnimationStyle: popupMotion(',
      'ModalBottomSheetRoute': 'sheetAnimationStyle: popupMotion(',
    };
    final missing = <String>[];
    var seen = 0;
    for (final f in Directory('lib').listSync(recursive: true).whereType<File>().where((f) => f.path.endsWith('.dart'))) {
      final src = f.readAsStringSync();
      for (final m in calls.allMatches(src)) {
        final line = src.substring(src.lastIndexOf('\n', m.start) + 1, m.start);
        if (line.trimLeft().startsWith('//')) continue;
        final args = _args(src, m.end - 1);
        seen++;
        if (!args.contains(motion[m.group(1)]!)) missing.add('${f.path}:${'\n'.allMatches(src.substring(0, m.start)).length + 1} ${m.group(1)}');
      }
      // A general dialog and a route of our own set their own time: none.
      for (final m in RegExp(r'showGeneralDialog\s*(<[^(]*>)?\s*\(').allMatches(src)) {
        seen++;
        if (!_args(src, m.end - 1).contains('transitionDuration: Duration.zero')) missing.add('${f.path} showGeneralDialog');
      }
      for (final m in RegExp(r'extends PopupRoute<').allMatches(src)) {
        final body = src.substring(m.start, src.indexOf('\n}', m.start));
        if (!body.contains('Duration get transitionDuration => Duration.zero')) missing.add('${f.path} PopupRoute');
      }
      // Material's dropdown fades its menu in with no setting for it: Paper takes the app's own (host_cron_dialog).
      for (final m in RegExp(r'DropdownButton(FormField)?<').allMatches(src)) {
        if (!src.substring(m.start - 300 < 0 ? 0 : m.start - 300, m.start).contains('t.eink')) {
          missing.add('${f.path} ${m.group(0)} without a Paper branch');
        }
      }
      if (src.contains('PopupMenuButton<') && !src.contains('popUpAnimationStyle: popupMotion(')) missing.add('${f.path} PopupMenuButton');
    }
    // ignore: avoid_print
    print('popups opened in lib/: $seen; without popupMotion: ${missing.length}');
    expect(seen, greaterThan(60));
    expect(missing, isEmpty);
  });
}

/// The text from the "(" at [open] to its ")".
String _args(String s, int open) {
  var depth = 0;
  for (var i = open; i < s.length; i++) {
    final c = s[i];
    if (c == '(' || c == '[' || c == '{') depth++;
    if (c == ')' || c == ']' || c == '}') {
      depth--;
      if (depth == 0) return s.substring(open, i + 1);
    }
  }
  return s.substring(open);
}
