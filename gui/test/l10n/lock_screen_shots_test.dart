// The app lock's lock screen in English and Japanese (i18n S4), on a public computer so both links show: first asking
// for the password, then after one wrong one. With RAPP_I18N_SHOTS=<dir> it also writes lock-en.png, lock-ja.png and
// lock-en-wrong.png, lock-ja-wrong.png (1000×700, real fonts):
//   RAPP_I18N_SHOTS=<dir> flutter test test/l10n/lock_screen_shots_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/ui/tokens.dart';

import '../app_lock/lock_rig.dart';

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

/// Real fonts where the machine has them; the test font draws every glyph a square. The CJK names in the app's
/// fallback lists get the Japanese Hiragino, as a Japanese Mac's system fallback would draw them.
Future<void> _fonts() async {
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  const ja = '/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc';
  await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
  await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
  for (final f in ['PingFang SC', 'Hiragino Sans GB', 'SF Mono', 'Menlo', 'monospace']) {
    await _font(f, [ja]);
  }
  await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
}

void main() {
  final dir = Platform.environment['RAPP_I18N_SHOTS'];
  final shotKey = GlobalKey(debugLabel: 'i18n-lock-shot');

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await _fonts();
  });

  Future<void> take(WidgetTester tester, String name) async {
    if (dir == null) return;
    final boundary = shotKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// A desktop window, locked, on a public computer: [shot] taken, then one wrong password typed.
  Future<void> locked(WidgetTester tester, Locale locale, {required List<String> asked, required String shot}) async {
    const size = Size(1000, 700);
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(size);
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final rig = LockRig(status: lockEvent('locked', owner: 'public', after: 60, public: true));
    final lock = rig.lock();
    await lock.refresh();
    await tester.pumpWidget(RepaintBoundary(
      key: shotKey,
      child: MaterialApp(
        debugShowCheckedModeBanner: false,
        locale: locale,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(RappTheme.matrix),
        builder: (context, nav) => LockGate(lock: lock, onForgot: () {}, onWipe: () {}, child: nav!),
        home: const Scaffold(body: SizedBox.expand()),
      ),
    ));
    await tester.pump();
    for (final text in asked) {
      expect(find.text(text), findsOneWidget);
    }
    await take(tester, shot);
    for (final ch in '1111'.split('')) {
      await tester.sendKeyEvent(LogicalKeyboardKey.findKeyByKeyId(ch.codeUnitAt(0)) ?? LogicalKeyboardKey.digit1,
          character: ch);
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(rig.checks.map((m) => m['pin']), ['1111']);
    rig.answer('wrong', left: 4);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
  }

  testWidgets('English', (tester) async {
    await locked(tester, const Locale('en'), shot: 'lock-en.png', asked: ['Enter password', 'Forgot password', 'Erase and quit']);
    expect(find.text('Wrong password. Try again.'), findsOneWidget);
    expect(find.text('Forgot password'), findsOneWidget);
    expect(find.text('Erase and quit'), findsOneWidget);
    await take(tester, 'lock-en-wrong.png');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('日本語', (tester) async {
    await locked(tester, const Locale('ja'), shot: 'lock-ja.png', asked: ['パスワードを入力', 'パスワードを忘れた', '消去して終了']);
    expect(find.text('パスワードが違います。もう一度入力してください'), findsOneWidget);
    expect(find.text('パスワードを忘れた'), findsOneWidget);
    expect(find.text('消去して終了'), findsOneWidget);
    await take(tester, 'lock-ja-wrong.png');
    await tester.pumpWidget(const SizedBox());
  });
}
