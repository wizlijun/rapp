import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/embed/app_state.dart';
import 'package:rapp/embed/state_rules.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/pages/app_profile_page.dart';
import 'package:rapp/embed/inline_bar.dart';
import 'package:rapp/ui/app_profile_store.dart';
import 'package:rapp/ui/tokens.dart';

import 'helpers.dart';

const _chrome = 'com.google.Chrome';

void main() {
  // INLINE-BAR is off by default since 2026-12-13; these tests are the bar's own, so it is on here.
  setUp(() => inlineBarOn = true);
  tearDown(() => inlineBarOn = false);
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('apps'));
  tearDown(() => dir.deleteSync(recursive: true));

  AppProfileStore storeWith({bool tested = false}) => AppProfileStore(dir.path, builtin: [
        AppProfile(ids: [_chrome], name: 'Google Chrome', mode: 'color16', density: 'adaptive', fps: 15, tested: tested),
      ]);

  Future<void> open(WidgetTester tester, AppProfileStore store, {String? appId, String appName = '', RulesView? rules}) async {
    tester.view.physicalSize = const Size(1200, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(Builder(
      builder: (c) => TextButton(
        onPressed: () => openAppProfilePage(c, store, appId: appId, appName: appName, rules: rules),
        child: const Text('go'),
      ),
    )));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
  }

  Future<void> pick(WidgetTester tester, Key dd, String label) async {
    await tester.tap(find.byKey(dd));
    await tester.pumpAndSettle();
    await tester.tap(find.text(label).last);
    await tester.pumpAndSettle();
  }

  testWidgets('built-in values show grey; changing one saves only that field', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.text('未实测'), findsOneWidget);
    expect(find.text('app 配置 · Google Chrome'), findsOneWidget);
    Color? shown(String s) => DefaultTextStyle.of(tester.element(find.text(s).first)).style.color;
    expect(shown('高彩'), RappTokens.of(tester.element(find.text('高彩').first)).muted);
    // 显示「输入」 is not set on this profile, so its label is the muted inherited one.
    expect(tester.widget<Text>(find.text('显示「输入」')).style?.color, RappTokens.of(tester.element(find.text('高彩').first)).muted);
    await pick(tester, const Key('fps-dd'), '5 fps');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.toJson(), {
      'ids': [_chrome],
      'stream': {'fps': 5}
    });
    expect(find.text('保存'), findsNothing);
  });

  testWidgets('record-input switch saves into apps.json', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.text('记下发给这个 app 的话'), findsOneWidget);
    expect(find.text('关掉后草稿只存在本机'), findsOneWidget);
    await tester.tap(find.byKey(const Key('record-input-switch')));
    await tester.pump();
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.recordInput, false);
    expect(File('${dir.path}/apps.json').readAsStringSync(), contains('"recordInput": false'));
  });

  testWidgets('type-to-compose switch saves into apps.json', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.text('在画面上按字母键时打开写作面板'), findsOneWidget);
    expect(find.text('关掉后字母直接发给这个 app，适合 Figma、游戏、密码管理器'), findsOneWidget);
    await tester.tap(find.byKey(const Key('type-to-compose-switch')));
    await tester.pump();
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.typeToCompose, false);
    expect(File('${dir.path}/apps.json').readAsStringSync(), contains('"typeToCompose": false'));
  });

  testWidgets('在画面上打中文: three choices, the bar by default, only a change saved', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.text('在画面上打中文'), findsOneWidget);
    for (final w in ['就地写作条', '打开写作版', '上屏就发（仅局域网）']) {
      expect(find.text(w), findsOneWidget, reason: w);
    }
    expect(tester.widget<Text>(find.byKey(const Key('chinese-note'))).data, contains('写作条'));
    await tester.ensureVisible(find.byKey(const Key('chinese-panel')));
    await tester.tap(find.byKey(const Key('chinese-panel')));
    await tester.pump();
    expect(tester.widget<Text>(find.byKey(const Key('chinese-note'))).data, contains('打开写作版'));
    await tester.tap(find.byKey(const Key('chinese-live')));
    await tester.pump();
    // Not built yet: said on the page.
    expect(tester.widget<Text>(find.byKey(const Key('chinese-note'))).data, contains('不进输入历史'));
    await tester.tap(find.byKey(const Key('chinese-panel')));
    await tester.pump();
    await tester.ensureVisible(find.byKey(const Key('remote-ime-switch')));
    await tester.tap(find.byKey(const Key('remote-ime-switch')));
    await tester.pump();
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.chinese, ChineseOnPicture.panel);
    expect(store.mine.single.remoteIme, isTrue);
    final saved = File('${dir.path}/apps.json').readAsStringSync();
    expect(saved, contains('"chinese": "panel"'));
    expect(saved, contains('"remoteIme": true'));
  });

  testWidgets('INLINE-BAR switched off: no 在画面上打中文 on the page', (tester) async {
    inlineBarOn = false;
    await open(tester, storeWith(), appId: _chrome);
    expect(find.text('在画面上打中文'), findsNothing);
    expect(find.byKey(const Key('chinese-note')), findsNothing);
  });

  testWidgets('focus-pane switch saves into apps.json', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.text('智能时按焦点分区'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('focus-pane-switch')));
    await tester.tap(find.byKey(const Key('focus-pane-switch')));
    await tester.pump();
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.focusPane, false);
    expect(File('${dir.path}/apps.json').readAsStringSync(), contains('"focusPane": false'));
  });

  testWidgets('the built-in IME switch is only on iOS and Android; there it is on and dim until set, and saves', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.byKey(const Key('rime-profile-switch')), findsNothing);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();

    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    try {
      await open(tester, store, appId: _chrome);
      final muted = RappTokens.of(tester.element(find.text('高彩').first)).muted;
      expect(find.text('接实体键盘时用内置输入法'), findsOneWidget);
      expect(tester.widget<Text>(find.text('接实体键盘时用内置输入法')).style?.color, muted);
      expect(tester.widget<Switch>(find.byKey(const Key('rime-profile-switch'))).value, isTrue);
      await tester.ensureVisible(find.byKey(const Key('rime-profile-switch')));
      await tester.tap(find.byKey(const Key('rime-profile-switch')));
      await tester.pump();
      expect(tester.widget<Text>(find.text('接实体键盘时用内置输入法')).style?.color, isNot(muted));
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(store.mine.single.rime, false);
      expect(File('${dir.path}/apps.json').readAsStringSync(), contains('"rime": false'));
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('常用语条 is only on iOS; off for Chrome until set, and saves', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.byKey(const Key('phrases-profile-switch')), findsNothing);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();

    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    try {
      await open(tester, store, appId: _chrome);
      final sw = find.byKey(const Key('phrases-profile-switch'));
      expect(tester.widget<Switch>(sw).value, isFalse);
      await tester.ensureVisible(sw);
      await tester.tap(sw);
      await tester.pump();
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(store.mine.single.phrases, true);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('android: 常用语条 and the built-in input method switch are there as on iOS', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(find.byKey(const Key('phrases-profile-switch')), findsOneWidget);
    expect(find.byKey(const Key('rime-profile-switch')), findsOneWidget);
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('panel place row: default, then a saved place, then 回到默认', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    expect(tester.widget<Text>(find.byKey(const Key('composer-at'))).data, '写作面板位置：底部居中（默认）');
    expect(find.byKey(const Key('composer-at-clear')), findsNothing);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();

    store.setComposerAt(_chrome, 'Google Chrome', const InputPoint(0.3, 8, fromBottom: true));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    expect(tester.widget<Text>(find.byKey(const Key('composer-at'))).data, '写作面板位置：左起 30%，距底 8');
    expect(find.text('回到默认'), findsOneWidget);
    await tester.tap(find.byKey(const Key('composer-at-clear')));
    await tester.pump();
    expect(tester.widget<Text>(find.byKey(const Key('composer-at'))).data, '写作面板位置：底部居中（默认）');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.resolve(_chrome).composerAt, isNull);
    expect(File('${dir.path}/apps.json').readAsStringSync(), isNot(contains('composerAt')));
  });

  testWidgets('a non-built-in app with no profile is saved under its app name', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: 'com.apple.finder', appName: 'Finder');
    await pick(tester, const Key('fps-dd'), '5 fps');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.name, 'Finder');
    expect(store.mine.single.ids, ['com.apple.finder']);
  });

  testWidgets('saving without changes writes nothing', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine, isEmpty);
    expect(File('${dir.path}/apps.json').existsSync(), isFalse);
    expect(find.text('保存'), findsNothing);
  });

  testWidgets('rules: add, warnings, move and delete', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    await tester.tap(find.text('加一条'));
    await tester.pumpAndSettle();
    expect(find.text('这条会作用于这个 app 的所有子窗口'), findsOneWidget);
    expect(find.text('它可能在等你回应'), findsNothing);
    await pick(tester, const Key('rule-kind-0'), '对话框');
    expect(find.text('这条会作用于这个 app 的所有子窗口'), findsNothing);
    expect(find.text('它可能在等你回应'), findsOneWidget);
    await pick(tester, const Key('rule-action-0'), '不要输入区');
    expect(find.text('它可能在等你回应'), findsNothing);

    await tester.tap(find.text('加一条'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('rule-title-1')), 'b');
    await tester.pumpAndSettle();
    await tester.tap(find.text('上移').at(1));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(find.descendant(of: find.byKey(const Key('rule-title-0')), matching: find.byType(TextField))).controller!.text, 'b');

    // a third rule, deleted again
    await tester.tap(find.text('加一条'));
    await tester.pumpAndSettle();
    expect(find.text('删除'), findsNWidgets(3));
    await tester.tap(find.text('删除').last);
    await tester.pumpAndSettle();
    expect(find.text('删除'), findsNWidgets(2));

    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    final w = store.mine.single.windows!;
    expect(w.length, 2);
    expect(w.first.title, 'b');
    expect(w.first.action, RuleAction.hide);
    expect(w.last.kind, WindowKind.dialog);
    expect(w.last.action, RuleAction.noComposer);
  });

  testWidgets('new: no ids, no save', (tester) async {
    final store = storeWith();
    await open(tester, store);
    expect(find.text('新建 app 配置'), findsOneWidget);
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(find.text('至少写一个标识'), findsOneWidget);
    expect(store.mine, isEmpty);

    await tester.enterText(find.byKey(const Key('ids-field')), 'com.foo, com.bar');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(store.mine.single.ids, ['com.foo', 'com.bar']);
  });

  testWidgets('no English words like profile or regex on the page', (tester) async {
    final store = storeWith();
    await open(tester, store, appId: _chrome);
    await tester.tap(find.text('加一条'));
    await tester.pumpAndSettle();
    for (final t in tester.widgetList<Text>(find.byType(Text))) {
      expect(t.data?.toLowerCase() ?? '', isNot(anyOf(contains('profile'), contains('regex'))));
    }
  });

  group('状态规则', () {
    RulesView view({String health = 'ok', bool patched = false, String? appVersion, List<String> errors = const []}) => RulesView(
          chosen: ChosenRules(
              id: 'claude-desktop', rev: 1, layer: RulesLayer.builtin, patched: patched, json: '{}', tally: const SignalTally(1, 2, 0, 3)),
          state: AppState(health: health, appVersion: appVersion),
          errors: errors,
        );

    testWidgets('shows which pack, its rev and layer, how tested, and its health', (tester) async {
      await open(tester, storeWith(), appId: _chrome, rules: view(appVersion: '7.1'));
      expect(find.text('状态规则'), findsOneWidget);
      expect(find.textContaining('claude-desktop'), findsOneWidget);
      expect(find.textContaining('修订 1'), findsOneWidget);
      expect(find.text('用的包：claude-desktop · 修订 1 · 内置'), findsOneWidget);
      expect(find.textContaining('验过 1 · 见过 2 · 有人报过 0 · 未验 3'), findsOneWidget);
      expect(find.textContaining('正常'), findsOneWidget);
      expect(find.textContaining('app 版本：7.1'), findsOneWidget);
      expect(find.text('状态规则可能过期'), findsNothing);
      expect(find.textContaining('读不了'), findsNothing);
    });

    testWidgets('unfit, switched, invalid, patched and bad mine files', (tester) async {
      await open(tester, storeWith(), appId: _chrome, rules: view(health: 'unfit', patched: true, errors: ['a.json: x', 'b.json: y']));
      expect(find.textContaining('对不上'), findsOneWidget);
      expect(find.text('状态规则可能过期'), findsOneWidget);
      expect(find.textContaining('（有补丁）'), findsOneWidget);
      expect(find.text('“我的”里有 2 个文件读不了'), findsOneWidget);
      await tester.tap(find.text('取消'));
      await tester.pumpAndSettle();
      await open(tester, storeWith(), appId: _chrome, rules: view(health: 'switched'));
      expect(find.textContaining('自动换了变体'), findsOneWidget);
      expect(find.text('状态规则可能过期'), findsNothing);
      await tester.tap(find.text('取消'));
      await tester.pumpAndSettle();
      await open(tester, storeWith(), appId: _chrome, rules: view(health: 'invalid'));
      expect(find.textContaining('规则读不了'), findsOneWidget);
      expect(find.text('状态规则可能过期'), findsOneWidget);
    });

    testWidgets('no session: says so', (tester) async {
      await open(tester, storeWith(), appId: _chrome);
      expect(find.text('会话没开，看不到用的是哪一包'), findsOneWidget);
      expect(find.textContaining('验过'), findsNothing);
    });

    testWidgets('自动 / 关 / 指定 save as null, off, the pack id', (tester) async {
      final store = storeWith();
      await open(tester, store, appId: _chrome);
      await tester.ensureVisible(find.byKey(const Key('rules-off')));
      await tester.tap(find.byKey(const Key('rules-off')));
      await tester.pump();
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(store.mineFor(_chrome)!.stateRules, 'off');

      await open(tester, store, appId: _chrome);
      await tester.ensureVisible(find.byKey(const Key('rules-pack')));
      await tester.tap(find.byKey(const Key('rules-pack')));
      await tester.pump();
      await tester.enterText(find.byKey(const Key('rules-pack-field')), ' generic-chat ');
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(store.mineFor(_chrome)!.stateRules, 'generic-chat');

      await open(tester, store, appId: _chrome);
      expect(tester.widget<TextField>(find.byKey(const Key('rules-pack-field'))).controller!.text, 'generic-chat');
      await tester.ensureVisible(find.byKey(const Key('rules-auto')));
      await tester.tap(find.byKey(const Key('rules-auto')));
      await tester.pump();
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(store.mineFor(_chrome)!.stateRules, isNull);
    });
  });
}
