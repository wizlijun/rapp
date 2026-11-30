import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/android_update.dart';
import 'package:rapp/pages/android_update_section.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/tokens.dart';

import '../ui/helpers.dart';

/// Records the buttons' calls and does nothing else.
class _Update extends AndroidUpdate {
  _Update()
    : super(channel: AndroidChannel(const MethodChannel('test/android-update-section')), cacheDir: '/nowhere', stateFile: '/nowhere/s.json');
  final runs = <AndroidUpdateAction>[];

  @override
  Future<void> run(AndroidUpdateAction a) async => runs.add(a);
}

void main() {
  const rel = AndroidRelease(version: '0.0.2', url: 'https://x/a.apk', sha256: '', size: 12345678);
  AndroidUpdateStatus s(AndroidUpdateState st, {AndroidUpdateFailure? f}) =>
      AndroidUpdateStatus(st, current: '0.0.1', latest: rel, failure: f);

  late _Update u;
  setUp(() => u = _Update());
  tearDown(() => u.dispose());

  Future<void> pump(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SingleChildScrollView(child: AndroidUpdateSection(update: u))));
    await tester.pump();
  }

  testWidgets('each state shows its line and button, and taps reach the model', (tester) async {
    u.debugSetStatus(s(AndroidUpdateState.idle));
    await pump(tester);
    expect(find.text('版本与升级'), findsOneWidget);
    expect(find.text('当前 0.0.1'), findsOneWidget);
    expect(find.widgetWithText(RappButton, '检查更新'), findsOneWidget);

    u.debugSetStatus(s(AndroidUpdateState.available));
    await tester.pump();
    expect(find.text('当前 0.0.1 · 有新版本 0.0.2（12.3 MB）'), findsOneWidget);
    final update = find.byKey(const ValueKey('android-update-update'));
    expect(update, findsOneWidget);
    expect(find.descendant(of: update, matching: find.text('更新')), findsOneWidget);
    await tester.tap(update);
    await tester.pump();
    expect(u.runs, [AndroidUpdateAction.update]);

    final labels = {
      AndroidUpdateState.downloading: (AndroidUpdateAction.cancel, '取消'),
      AndroidUpdateState.needsPermission: (AndroidUpdateAction.openSettings, '去设置'),
      AndroidUpdateState.ready: (AndroidUpdateAction.install, '安装'),
      AndroidUpdateState.failed: (AndroidUpdateAction.retry, '重试'),
    };
    for (final MapEntry(key: st, value: (a, label)) in labels.entries) {
      u.debugSetStatus(s(st, f: AndroidUpdateFailure.download));
      await tester.pump();
      expect(find.text(androidUpdateView(u.status).line), findsOneWidget);
      final b = find.byKey(ValueKey('android-update-${a.name}'));
      expect(find.descendant(of: b, matching: find.text(label)), findsOneWidget);
      await tester.tap(b);
      await tester.pump();
      expect(u.runs.last, a);
    }

    u.debugSetStatus(s(AndroidUpdateState.checking));
    await tester.pump();
    expect(find.text('当前 0.0.1 · 正在检查'), findsOneWidget);
    expect(find.byType(RappButton), findsNothing);
  });

  testWidgets('before start() has read the version, the button does nothing', (tester) async {
    await pump(tester);
    final check = find.byKey(const ValueKey('android-update-check'));
    expect(check, findsOneWidget);
    await tester.tap(check, warnIfMissed: false);
    await tester.pump();
    expect(u.runs, isEmpty);
  });

  testWidgets('the note shows under 更新 and 安装, not under 检查更新', (tester) async {
    u.debugSetStatus(s(AndroidUpdateState.available));
    await pump(tester);
    expect(find.text(androidInstallNote), findsOneWidget);
    final note = tester.widget<Text>(find.text(androidInstallNote));
    expect(note.style?.color, RappTokens.of(tester.element(find.text(androidInstallNote))).muted);
    expect(
      tester.getTopLeft(find.text(androidInstallNote)).dy,
      greaterThanOrEqualTo(tester.getBottomLeft(find.byKey(const ValueKey('android-update-update'))).dy),
    );
    u.debugSetStatus(s(AndroidUpdateState.ready));
    await tester.pump();
    expect(find.text(androidInstallNote), findsOneWidget);
    u.debugSetStatus(s(AndroidUpdateState.idle));
    await tester.pump();
    expect(find.text(androidInstallNote), findsNothing);
  });

  testWidgets('no 自动安装 anywhere', (tester) async {
    await pump(tester);
    for (final st in AndroidUpdateState.values) {
      for (final f in [null, ...AndroidUpdateFailure.values]) {
        u.debugSetStatus(s(st, f: f));
        await tester.pump();
        expect(find.textContaining('自动'), findsNothing, reason: '$st $f');
      }
    }
  });
}
