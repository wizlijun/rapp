# 第一次上手 A 段：手机和平板的「还没有设备」卡片 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机和平板第一次打开，「还没有设备」卡片以「扫码添加」为唯一主按钮，扫码和粘贴连接串直接在卡片上加设备，手填和设置接入仍然找得到（规格 5.1）。

**Architecture:** `LanStart`（`gui/lib/ui/lan_start.dart`）改成有状态的卡片，自己做扫码和粘贴；粘贴、扫码、连接串加设备的逻辑从 `AddDeviceForm` 的私有方法里提出来成顶层函数，表单和卡片共用一份（表单行为不变）。扫码器挂在 `MainState.scanQr` 上，测试换成假的。手机首页和平板全景两处调用点跟着改。

**Tech Stack:** Flutter/Dart，flutter_test（widget 测试、假 hub `FakeTransport`、假剪贴板）。

**Spec:** `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 第 5.1、5.5、6（A 行）、7 节；任务单 `/Users/bruce/rapp/agent/250068177/crew/first-run-task.md` 第 2 轮「验收 A」。

## Global Constraints

- 规格：`docs/superpowers/specs/2026-12-18-rapp-first-run-design.md`。Host（替东家）2026-12-18 定的 5 条优先于规格里的【我定的】：①电脑第 2 步「接入过」用 prefs 自己记（卡片在时看到 `status.sessions` 里有一个不是本机的会话就记），不读 service.log；老用户＝加过设备，或升级后第一次启动时 sessions 里有别的设备，直接记「上手做完了」。②已知限制照写、不改 Rust：手机只加上、没打开任何东西时电脑看不到接入，第 2 步要等手机打开终端时和第 3 步一起打 ✓。③5.2 小字：那台电脑没有在用的终端时写「开在这台电脑的主目录」，手机判断不出时只写「在这台电脑上开一个终端」。④「终端 app 开着时要过自动化询问、⌘T 要辅助功能」这次不处理，写进 todo 真机检查。⑤授权仍是第 1 步，顺序做成好改的列表。
- 只动 `gui/` 下的 Dart、测试，和 `tasks/todo.md`。不改 `rust/`、不改协议、不改 `Sources/`。读代码发现非改 Rust 不可：停下交回。
- 分支 `feat/first-run-a`，worktree `/Users/bruce/git/rapp/.worktrees/first-run-a`，从当时的本机 `main` 切出来（A 是第一段）：`git -C /Users/bruce/git/rapp worktree add .worktrees/first-run-a -b feat/first-run-a main`，进去先 `cd gui && nice -n 19 ~/development/flutter/bin/flutter pub get`。
- 跑测试前看 `rapp load` 的本机余力，低于 30 就等。测试一律 `nice -n 19`；flutter 是 `~/development/flutter/bin/flutter`（下文写作 `$FLUTTER`）；单个文件 `nice -n 19 $FLUTTER test <文件>`，全量 `nice -n 19 $FLUTTER test -j 2`，都在 worktree 的 `gui/` 里跑。
- 不动真剪贴板：读写剪贴板的测试一律 `tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, …)` 接住 `Clipboard.getData`/`Clipboard.setData`，`addTearDown` 里放掉（照 `gui/test/ui/add_device_form_test.dart` 第 140–146 行）。
- 不改正在运行的 rApp 的设置，不写 rApp 数据目录的 `local/`：测试的 `DataDir` 一律用 `Directory.systemTemp.createTempSync(...)`，`tearDown` 删掉。
- 界面上的字：规格 5.5 里写在代码格式里的字照抄；新加的字按 `CLAUDE.md`「写给用户看的文字」（不用行话，一句一件事，不客套，用界面上已有的词）。上手卡片、「还没有设备」卡片、「开第一个终端」那一行上搜不到「项目」「Host」「中继」「key」「接入点」「被控端」「控制端」，写成测试断言（`gui/test/ui/first_run_words.dart` 的 `expectNoJargon`，A 段建）。
- 五套主题：`RappTheme.values` = `avatar, matrix, westworld, paper, bull`（`gui/lib/ui/tokens.dart:12`），测试里用 `themeDataFor(theme)` 切。截图测试照 `gui/test/ui/theme_polish_shots_test.dart`：环境变量给目录才跑（`skip: dir == null`），`loadShotFonts()`（`gui/test/ui/paper_screens.dart:77`），`RepaintBoundary` → `toImage` → PNG。输出到 `/Users/bruce/rapp/agent/250068177/crew/first-run-shots/`。**不要打开图片**，只用 `sips -g pixelWidth -g pixelHeight` 核对尺寸；看图另派子 agent。
- 提交信息中文，结尾一行 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。不改版本号（`gui/pubspec.yaml`、`rust/Cargo.toml`、`Cargo.lock`），不打 tag，不 push。
- 合并：验收每一行都过了才合。worktree 里 `git merge main`，解决冲突、重跑测试；再在 `/Users/bruce/git/rapp` 上 `git merge --no-ff feat/first-run-a -m "merge: <中文说明>（feat/first-run-a）"`。merge 的输出不要接管道（`| tail` 会吞掉失败）；合完 `git -C /Users/bruce/git/rapp log -1 --oneline` 看一眼。主 checkout 里有别人没提交的文档改动，不碰它们。
- 报告写进 `/Users/bruce/rapp/agent/250068177/crew/first-run-report.md`：提交号、改了什么、验收每行的命令和输出原样、截图路径、没验证的、自己定的。不用 `rapp res add`，不用 `rapp emit`。

- 本段的字（照抄规格 5.1）：标题 `还没有设备`；主按钮 `扫码添加`；次级 `粘贴连接串`；弱 `手动填 ID 和密码`、`看演示`；小字 `在电脑的 rApp 里能看到二维码`；安静的一行 `离开 Wi-Fi 也想连？`（只在没设过接入时出）；扫码页提示 `对准电脑上 rApp 的二维码`。粘贴失败、扫码失败的字一律用表单现有的（`剪贴板里没有连接串`、`notRappCode`、`cameraDeniedText`、`noCameraText`、`connectError`、`connectionFailureHint`），成功说 `已加上 $name`。
- 首页现有的「没有等你的。」和底部「按住说话，跟助理说」都保留（规格第 7 节）。

## Review Focus

1. 连接串正在连的时候又点「粘贴连接串」或「扫码添加」：第二下什么也不做，不会发两次 `add_connect`（卡片的 busy 态，测试在 Task 2）。
2. 相机被拒：卡片上说 `cameraDeniedText`，并有「去设置」；手填和粘贴照样能用（Task 2）。
3. 扫码页被关掉（`ScanCancelled`）：什么也不说，不问 hub（Task 2）。
4. 卡片上加上了设备：hub 列出设备后卡片消失，`已加上 书房` 照说（Task 2）。
5. 平板宽 420 的卡片里出一条很长的连接失败的话：不溢出（Task 3，`tester.takeException()` 为 null）。

---

### Task 1: 把连接串加设备的逻辑提出来，表单照旧

**Files:**
- Modify: `gui/lib/ui/add_device_form.dart`（`_paste` 第 104–113 行、`_scan` 115–132、`_use` 134–142、`_connect` 152–181）
- Modify: `gui/lib/ui/qr_scan_page.dart`（第 171 行的提示）
- Test: `gui/test/ui/add_device_form_test.dart`（不改，必须原样全过）、`gui/test/connect_qr_test.dart`

**Interfaces:**
- Produces（都在 `add_device_form.dart` 顶层）：
  - `typedef ConnectTry = ({String? id, String? name, String? error});` —— 加上了：`id`、`name`（连接串里的名字，没有就是 id）；没加上：`error` 是要显示的字。
  - `Future<String?> clipboardText()` —— 剪贴板里的文字；系统拒绝时当作没有（null）。
  - `Future<ConnectTry> tryConnect(HubClient hub, String? raw, {required String missing, void Function(String name)? onNamed})` —— `connectText(raw)` 为 null 时回 `(error: missing)`；否则 `readConnect` → `onNamed(name)` → `addConnect`；出错时 `connectError('$e', name) ?? connectionFailureHint('$e')`。不碰 `setState`、不说 `已加上`。
  - `String? scanWords(ScanResult r)` —— `ScanDenied` → `cameraDeniedText`，`ScanNoCamera` → `noCameraText`，其余 null。
- Produces（`qr_scan_page.dart`）：`const scanHint = '对准电脑上 rApp 的二维码';`，扫码页底下的 `Text` 用它。

- [ ] **Step 1: 写失败的测试**（加在 `gui/test/connect_qr_test.dart`）

```dart
test('the scan page asks for the code on the computer\'s rApp', () {
  expect(scanHint, '对准电脑上 rApp 的二维码');
});

testWidgets('the scan page shows that line under the camera', (tester) async {
  await tester.pumpWidget(MaterialApp(home: Builder(builder: (c) => TextButton(
      onPressed: () => scanConnectQr(c), child: const Text('go')))));
  await tester.tap(find.text('go'));
  await tester.pump(); // one frame only: without a camera plugin the page closes itself later
  await tester.pump();
  expect(find.text('对准电脑上 rApp 的二维码'), findsOneWidget);
  expect(find.textContaining('「本机」页'), findsNothing);
});

test('scan outcomes in words: refused and no camera say so, the rest say nothing', () {
  expect(scanWords(const ScanDenied()), cameraDeniedText);
  expect(scanWords(const ScanNoCamera()), noCameraText);
  expect(scanWords(const ScanCancelled()), isNull);
});
```

- [ ] **Step 2: 跑，确认失败**

Run: `nice -n 19 $FLUTTER test test/connect_qr_test.dart`
Expected: FAIL，`scanHint`、`scanWords` 未定义。

- [ ] **Step 3: 实现**：在 `add_device_form.dart` 加上面四样，`_AddDeviceFormState` 的 `_paste`/`_scan`/`_use`/`_connect` 改成调用它们（busy、`_connecting`、`sayBar('已加上 $name')`、`onAdded` 仍在表单里做）；`qr_scan_page.dart` 加 `scanHint` 并替换第 171 行的字。

- [ ] **Step 4: 跑，确认通过，表单的测试一条不改全过**

Run: `nice -n 19 $FLUTTER test test/connect_qr_test.dart test/ui/add_device_form_test.dart`
Expected: PASS（add_device_form_test 全部原样通过）。

- [ ] **Step 5: 提交**

```bash
git add gui/lib/ui/add_device_form.dart gui/lib/ui/qr_scan_page.dart gui/test/connect_qr_test.dart
git commit -m "refactor(gui): 连接串加设备的逻辑提成函数，扫码页提示改成「对准电脑上 rApp 的二维码」

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: 重做「还没有设备」卡片（手机）

**Files:**
- Modify: `gui/lib/ui/lan_start.dart`（整个 widget）
- Modify: `gui/lib/ui/main_state.dart`（`noDevicesYet` 第 8904 行附近加 `scanQr`）
- Modify: `gui/lib/phone/home_screen.dart`（第 288–300 行的调用）
- Create: `gui/test/ui/first_run_words.dart`
- Test: `gui/test/phone/home_screen_test.dart`（新加一个 group）

**Interfaces:**
- Consumes: Task 1 的 `tryConnect`、`clipboardText`、`scanWords`；`scanConnectQr`、`QrScanner`（`qr_scan_page.dart`）。
- Produces:
  - `LanStart({Key? key, required HubClient hub, required VoidCallback onManual, required ValueChanged<String> onAdded, QrScanner? scanner, VoidCallback? onAccess, VoidCallback? onDemo, bool phone = false})`，`StatefulWidget`。`scanner` 为 null 用 `scanConnectQr`。`onManual` 就是原来的 `onAdd`（`askAddDevice` 那条路）。
  - 键：`lan-start`（整张卡）、`lan-start-scan`、`lan-start-paste`、`lan-start-add`（手动填 ID 和密码，沿用旧键，现有测试点它进表单）、`lan-start-demo`、`lan-start-access`（离开 Wi-Fi 也想连？）、`lan-start-error`（错误的字）、`lan-start-settings`（相机被拒时的「去设置」）。
  - `MainState`：`QrScanner scanQr = scanConnectQr;`（文档注释：「还没有设备」卡片的扫码器；测试换成假的）。
  - `gui/test/ui/first_run_words.dart`：`const jargon = ['项目', 'Host', '中继', 'key', '接入点', '被控端', '控制端'];` 和 `void expectNoJargon(WidgetTester tester, Finder within)`——把 `within` 下所有 `Text`（含 `Text.rich` 的 `toPlainText()`）和 `RichText` 的字连起来，对每个词 `expect(all, isNot(contains(w)), reason: w)`；`PhoneButton` 的 `label`、`Semantics` 的 `label` 也算进去。

卡片从上到下（规格 5.1）：`还没有设备`；`扫码添加`（`phone` 时 `PhoneButton(primary: true)`，否则 `RappButton.primary`）；`粘贴连接串`（`PhoneButton` / `RappButton.secondary`）；`手动填 ID 和密码`、`看演示`（弱：`RappButton.quiet`，手机上外面包 `ConstrainedBox(minHeight: phoneTap)`）；小字 `在电脑的 rApp 里能看到二维码`（`t.muted`）；`onAccess` 不为 null 时一行安静的 `离开 Wi-Fi 也想连？`（`t.muted` 的字加 `›`，整行可点，高度不小于 `phoneTap`/`controlHeightOf`）。正在连时显示 `正在连接 <名字>…`（同表单），所有按钮 `onPressed: null`。出错时卡片底部一行 `lan-start-error`（`t.accent`），`cameraDeniedText` 时再加 `lan-start-settings`「去设置」（`mobileChannel.openSettings()`）。成功：`sayBar(ScaffoldMessenger.maybeOf(context), '已加上 $name')`，再 `onAdded(id)`。

- [ ] **Step 1: 写 `first_run_words.dart` 和失败的测试**（`home_screen_test.dart` 新 group `'还没有设备 (first-run 5.1)'`，`setUp` 里 `caps = PlatformCaps.forOs('ios')`、`tearDown` 还原；boot 用现有的 `boot(tester, noHosts: true)`，之后 `t.emit({'event': 'hosts', 'hosts': []})`；boot 之后把 `t.onSend` 包一层（`final base = t.onSend; t.onSend = (m) { …; base?.call(m); }`），按 add_device_form_test 第 125–139 行的样子回 `read_connect`→`connect_read`（名字 `书房`）、`add_connect`→`host_added`（要测「连着时再点」就让它等一个 `Completer`）；假剪贴板照 Global Constraints）

测试名和关键断言：

```dart
testWidgets('one main button, 扫码添加, then 粘贴连接串, 手动填 ID 和密码, 看演示 and the hint', (tester) async {
  // s.openDemo = () {}; relaySet false
  final card = find.byKey(const Key('lan-start'));
  expect(find.descendant(of: card, matching: find.text('还没有设备')), findsOneWidget);
  final primaries = tester.widgetList<PhoneButton>(find.descendant(of: card, matching: find.byType(PhoneButton)))
      .where((b) => b.primary).toList();
  expect(primaries.map((b) => b.label), ['扫码添加']);
  for (final w in ['粘贴连接串', '手动填 ID 和密码', '看演示', '在电脑的 rApp 里能看到二维码', '离开 Wi-Fi 也想连？']) {
    expect(find.descendant(of: card, matching: find.text(w)), findsOneWidget, reason: w);
  }
  // order top to bottom
  double y(String w) => tester.getTopLeft(find.descendant(of: card, matching: find.text(w))).dy;
  final ys = [for (final w in ['扫码添加', '粘贴连接串', '手动填 ID 和密码', '看演示', '在电脑的 rApp 里能看到二维码', '离开 Wi-Fi 也想连？']) y(w)];
  for (var i = 1; i < ys.length; i++) expect(ys[i], greaterThan(ys[i - 1])); // top to bottom in this order
  expect(find.text('没有等你的。'), findsOneWidget); // home keeps its own line
});

testWidgets('扫码添加 opens the scanner at once, not the add form, and a read code adds the device', (tester) async {
  // s.scanQr = (_) async { scans++; return const ScanRead('rapp-connect:aeaaabbccdd'); };
  await tester.tap(find.byKey(const Key('lan-start-scan')));
  await tester.pumpAndSettle();
  expect(scans, 1);
  expect(nav.now, PhoneView.home);
  expect(find.byType(AddDeviceForm), findsNothing);
  expect([for (final m in t.sent) if (m['cmd'] == 'add_connect') m['text']], ['rapp-connect:aeaaabbccdd']);
  expect(find.text('已加上 书房'), findsOneWidget);
});

testWidgets('粘贴连接串 with nothing usable on the clipboard says 剪贴板里没有连接串 and asks the hub nothing', (tester) async {
  for (final clip in [null, '', '123456789@10.0.0.2']) { /* fake clipboard returns clip, tap lan-start-paste, pumpAndSettle */
    expect(find.descendant(of: find.byKey(const Key('lan-start')), matching: find.text('剪贴板里没有连接串')), findsOneWidget);
  }
  expect(t.sent.where((m) => m['cmd'] == 'read_connect'), isEmpty);
});

testWidgets('粘贴连接串 with a connect string adds it the way the form does: 已加上 书房', (tester) async { ... });

testWidgets('a second tap while one is connecting does nothing', (tester) async {
  // add_connect held on a Completer; tap paste, then tap paste and scan again
  expect(t.sent.where((m) => m['cmd'] == 'add_connect').length, 1);
  expect(find.text('正在连接 书房…'), findsOneWidget);
});

testWidgets('camera refused: the card says so with 去设置', (tester) async {
  // s.scanQr returns const ScanDenied()
  expect(find.text(cameraDeniedText), findsOneWidget);
  expect(find.byKey(const Key('lan-start-settings')), findsOneWidget);
  expect(find.byKey(const Key('lan-start-paste')), findsOneWidget); // paste and 手动填 still there
});

testWidgets('scan closed without a code: nothing said, nothing sent', (tester) async {
  // s.scanQr returns const ScanCancelled()
  expect(find.byKey(const Key('lan-start-error')), findsNothing);
  expect(t.sent.where((m) => m['cmd'] == 'read_connect'), isEmpty);
});

testWidgets('手动填 ID 和密码 opens the add form that was there before', (tester) async {
  await tester.tap(find.byKey(const Key('lan-start-add')));
  // pump 400 ms as phone_shell_test does
  expect(s.addDeviceAsked, isTrue);       // the askAddDevice road, as before
  expect(nav.now, PhoneView.devices);
});

testWidgets('离开 Wi-Fi 也想连？ only where no access is set', (tester) async {
  s.setRelaySet(true); await tester.pump();
  expect(find.text('离开 Wi-Fi 也想连？'), findsNothing);
  expect(find.byKey(const Key('lan-start-access')), findsNothing);
});

testWidgets('no jargon on the card', (tester) async {
  expectNoJargon(tester, find.byKey(const Key('lan-start')));
  expect(find.descendant(of: find.byKey(const Key('lan-start')), matching: find.textContaining('接入点')), findsNothing);
  expect(find.descendant(of: find.byKey(const Key('lan-start')), matching: find.textContaining('key')), findsNothing);
});
```

（「手动填 ID 和密码」打开表单的完整一路由 Task 3 改的 `phone_shell_test` 那条测：它在 `PhoneShell` 里点 `lan-start-add`，断言 `nav.now == PhoneView.devices`、`AddDeviceForm` 在、`对方的 ID@IP` 在。）

- [ ] **Step 2: 跑，确认失败**

Run: `nice -n 19 $FLUTTER test test/phone/home_screen_test.dart`
Expected: FAIL（没有 `lan-start-scan`、`scanQr`）。

- [ ] **Step 3: 实现** `LanStart`（上面的接口和样子）、`MainState.scanQr`，`home_screen.dart` 第 291 行改成：`LanStart(phone: true, hub: _s.hub!, scanner: _s.scanQr, onManual: () { _s.askAddDevice(); _nav.open(PhoneView.devices); }, onAdded: (id) { _s.selectDevice(id); _s.probe(id); }, onAccess: …原样…, onDemo: _s.openDemo)`（`onAdded` 照 `devices_page.dart` 第 214–218 行）。

- [ ] **Step 4: 跑，确认通过**

Run: `nice -n 19 $FLUTTER test test/phone/home_screen_test.dart`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add gui/lib/ui/lan_start.dart gui/lib/ui/main_state.dart gui/lib/phone/home_screen.dart gui/test/ui/first_run_words.dart gui/test/phone/home_screen_test.dart
git commit -m "feat(gui): 还没有设备卡片以扫码添加为主，粘贴连接串在卡片上直接加

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: 平板全景的调用点和现有测试

**Files:**
- Modify: `gui/lib/ui/overview.dart`（第 269–290 行）
- Modify tests: `gui/test/ui/main_window_test.dart`（第 291–328 行那条）、`gui/test/phone/phone_shell_test.dart`（第 341–392 行三条）、`gui/test/demo/demo_test.dart`（第 126–135 行）

**Interfaces:**
- Consumes: Task 2 的 `LanStart` 构造、`MainState.scanQr`。

- [ ] **Step 1: 改测试**（先改，跑出失败）
  - `main_window_test` 'no key, no devices…'：把 `在电脑 rApp 的「本机」里能看到 ID、局域网地址和密码` 换成 `在电脑的 rApp 里能看到二维码`；加 `expect(find.text('离开 Wi-Fi 也想连？'), findsOneWidget)`（设 key 之前）和设 key 之后 `findsNothing`；末尾加 `expect(tester.takeException(), isNull)`；再加一段：让 `read_connect` 回 `connect unreachable`（`t.onSend` 里加分支），假剪贴板给一个连接串，点 `lan-start-paste`，断言 `连不上 书房：要和它在同一个局域网，并且它的 rApp 在运行` 在、`tester.takeException()` 为 null（宽 420 的卡片不溢出）。
  - `phone_shell_test` 第 341 行那条改名为 `'new user lands on home with 还没有设备, and 离开 Wi-Fi 也想连？ opens the access page'`，其余断言不变；第 368 行那条（`lan-start-add` 进表单）不改。
  - `demo_test` 第 130 行：`LanStart(hub: HubClient(FakeTransport()), onManual: () {}, onAdded: (_) {}, onDemo: demo)`。

- [ ] **Step 2: 跑，确认失败**

Run: `nice -n 19 $FLUTTER test test/ui/main_window_test.dart test/phone/phone_shell_test.dart test/demo/demo_test.dart`
Expected: main_window_test 那条 FAIL（overview 还在用旧构造，编译不过也算）。

- [ ] **Step 3: 实现**：`overview.dart` 第 277 行同 Task 2 的调用（`phone: false`，`onManual` 是原来的 `askAddDevice` + `showPanel(PanelTab.devices)`，`onAdded: (id) { state.selectDevice(id); state.probe(id); }`，`scanner: state.scanQr`）。

- [ ] **Step 4: 跑，确认通过**

Run: 同 Step 2。Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add gui/lib/ui/overview.dart gui/test/ui/main_window_test.dart gui/test/phone/phone_shell_test.dart gui/test/demo/demo_test.dart
git commit -m "feat(gui): 平板全景用新的还没有设备卡片

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: 五套主题的手机卡片截图

**Files:**
- Create: `gui/test/phone/first_run_shots_test.dart`

不进门禁：只在 `RAPP_FIRST_RUN_SHOTS=<目录>` 时跑。每套主题一张：手机宽 390、高 844、`devicePixelRatio` 1，`HomeScreen`（`caps` 为 iOS、没有设备、`openDemo` 有、没设接入），`MaterialApp(theme: themeDataFor(theme), builder: paperScope(...))` 照 `theme_polish_shots_test.dart` 第 98–107 行的 `app()`。文件名 `phone-<theme.name>.png`（`phone-avatar.png` … `phone-bull.png`）。每张截之前 `expect(tester.takeException(), isNull)`。

- [ ] **Step 1: 写这个测试**（测试名 `'phone: 还没有设备 in $theme'`，`for (final theme in RappTheme.values)`）
- [ ] **Step 2: 不给环境变量跑一次，确认是 skip**：`nice -n 19 $FLUTTER test test/phone/first_run_shots_test.dart` → 5 skipped。
- [ ] **Step 3: 出图**：`RAPP_FIRST_RUN_SHOTS=/Users/bruce/rapp/agent/250068177/crew/first-run-shots nice -n 19 $FLUTTER test test/phone/first_run_shots_test.dart` → PASS；`sips -g pixelWidth -g pixelHeight /Users/bruce/rapp/agent/250068177/crew/first-run-shots/phone-*.png` → 每张 390×844。不打开图片。
- [ ] **Step 4: 提交**

```bash
git add gui/test/phone/first_run_shots_test.dart
git commit -m "test(gui): 还没有设备卡片五套主题的截图

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 5: 门禁、真机检查条目、报告、合并

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1:** `rapp load` 余力 ≥ 30 后，在 worktree 的 `gui/`：`nice -n 19 $FLUTTER analyze` → `No issues found!`；`nice -n 19 $FLUTTER test -j 2` → `All tests passed!`；`git diff --stat main...HEAD -- rust/ Sources/` → 空。
- [ ] **Step 2:** `tasks/todo.md` 加一节「第一次上手 A：手机和平板的还没有设备卡片：真机检查」：①新装的 iPhone / 安卓打开，卡片上只有「扫码添加」一个主按钮；②点它直接出相机，对准电脑「本机」页的二维码能加上，说「已加上 …」；③剪贴板为空点「粘贴连接串」说「剪贴板里没有连接串」；④拒绝相机后卡片上说怎么打开、「去设置」能跳到系统设置；⑤iPad 上同一张卡不挤不溢出。提交 `docs(tasks): 第一次上手 A 的真机检查`。
- [ ] **Step 3:** 报告加「## Host 定的（第 2 轮）」一节，原样列 Host 定的 5 条；再加「## 2. A 段」：提交号、改了什么、下面「验收」每行的命令和输出原样、截图路径（交给看图的子 agent，结论由派活的人贴）、没验证的、自己定的。
- [ ] **Step 4:** 验收全过后合并（Global Constraints 的合并步骤），说明 `merge: 第一次上手 A：还没有设备卡片以扫码添加为主（feat/first-run-a）`。合完删 worktree 和分支：`git -C /Users/bruce/git/rapp worktree remove .worktrees/first-run-a && git -C /Users/bruce/git/rapp branch -d feat/first-run-a`。

## 验收

| 任务单第 2 轮验收 A（原文拆开） | 测试 | 命令 |
| --- | --- | --- |
| 没有设备时卡片上主按钮只有「扫码添加」 | home_screen_test `one main button, 扫码添加, …` | `nice -n 19 $FLUTTER test test/phone/home_screen_test.dart` |
| 点它直接进扫码页 | home_screen_test `扫码添加 opens the scanner at once, not the add form, …`；connect_qr_test `the scan page shows that line under the camera`（`scanConnectQr` 推的就是扫码页） | 同上；`nice -n 19 $FLUTTER test test/connect_qr_test.dart` |
| 剪贴板为空时「粘贴连接串」报「剪贴板里没有连接串」 | home_screen_test `粘贴连接串 with nothing usable …` | 同上 |
| 「手动填 ID 和密码」打开现有表单 | phone_shell_test `添加设备 on 还没有设备 opens the device list with its form`（点 `lan-start-add`）；main_window_test `no key, no devices…`（平板） | `nice -n 19 $FLUTTER test test/phone/phone_shell_test.dart test/ui/main_window_test.dart` |
| 设过接入时没有「离开 Wi-Fi 也想连？」 | home_screen_test `离开 Wi-Fi 也想连？ only where no access is set`；main_window_test 设 key 后 `findsNothing` | 同上 |
| 卡片上搜不到「接入点」「key」 | home_screen_test `no jargon on the card` | 同上 |
| 扫码页提示是「对准电脑上 rApp 的二维码」 | connect_qr_test `the scan page asks for …`、`… shows that line …` | `nice -n 19 $FLUTTER test test/connect_qr_test.dart` |
| 搜不到「项目」「Host」「中继」「key」「接入点」「被控端」「控制端」 | `expectNoJargon`（同上一条） | 同上 |
| 改到的现有测试照过 | add_device_form_test（不改）、main_window_test、phone_shell_test、demo_test、home_screen_test | `nice -n 19 $FLUTTER test test/ui/add_device_form_test.dart test/ui/main_window_test.dart test/phone/phone_shell_test.dart test/demo/demo_test.dart test/phone/home_screen_test.dart` |
| 五套主题手机宽 390 截图 | first_run_shots_test | Task 4 Step 3；`sips` 核尺寸 |
| analyze 干净、全量过、没改 Rust | — | Task 5 Step 1 |
