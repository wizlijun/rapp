# 第一次上手 C 段：电脑上的上手卡片 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 电脑第一次打开，全景里有一张上手卡片带人走完「让这台电脑可以被连 → 加上你的另一台设备 → 开第一个终端」，做完收成一行，收起或做完后永不再出；已经在用的人升级后看不到它（规格 5.4）。

**Architecture:** 判断和记号放在一个不依赖界面的 `FirstRun`（`gui/lib/ui/first_run.dart`）：步骤是一个有顺序的列表 `firstRunOrder`，改顺序只改这一处；两个记号存在 `UiPrefs`（「上手做完了」`firstRunDone`、「接入过」`firstRunPeerSeen`）。`MainState` 拥有一个 `FirstRun`，在 hub 和本机服务每次变化时喂给它，第一次两边都有数据时做老用户迁移。卡片 `FirstRunCard`（`gui/lib/ui/first_run_card.dart`）放进全景「还没有设备」那一格。二维码的 60 秒、失焦、最小化收起从 `ConnectQrDialog` 里提成 `QrShown`，对话框和卡片共用。卡片在时 `LocalSection` 不弹授权引导。

**Tech Stack:** Flutter/Dart，flutter_test（假 hub、假 `ServiceMonitor` 子类、假剪贴板、`FakeService`）。

**Spec:** `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 第 2 节反目标、5.4、5.5、6（C 行）、7、9 节；任务单第 2 轮「验收 C」；Host 定的第 1、2、4、5 条；第 1 轮报告 V2（`/Users/bruce/rapp/agent/250068177/crew/first-run-report.md` 1.3 节）。

## Global Constraints

- 规格：`docs/superpowers/specs/2026-12-18-rapp-first-run-design.md`。Host（替东家）2026-12-18 定的 5 条优先于规格里的【我定的】：①电脑第 2 步「接入过」用 prefs 自己记（卡片在时看到 `status.sessions` 里有一个不是本机的会话就记），不读 service.log；老用户＝加过设备，或升级后第一次启动时 sessions 里有别的设备，直接记「上手做完了」。②已知限制照写、不改 Rust：手机只加上、没打开任何东西时电脑看不到接入，第 2 步要等手机打开终端时和第 3 步一起打 ✓。③5.2 小字：那台电脑没有在用的终端时写「开在这台电脑的主目录」，手机判断不出时只写「在这台电脑上开一个终端」。④「终端 app 开着时要过自动化询问、⌘T 要辅助功能」这次不处理，写进 todo 真机检查。⑤授权仍是第 1 步，顺序做成好改的列表。
- 只动 `gui/` 下的 Dart、测试，和 `tasks/todo.md`。不改 `rust/`、不改协议、不改 `Sources/`。读代码发现非改 Rust 不可：停下交回。
- 分支 `feat/first-run-c`，worktree `/Users/bruce/git/rapp/.worktrees/first-run-c`，从当时的本机 `main` 切出来（前一段已经合进 main 之后再切）：`git -C /Users/bruce/git/rapp worktree add .worktrees/first-run-c -b feat/first-run-c main`，进去先 `cd gui && nice -n 19 ~/development/flutter/bin/flutter pub get`。
- 跑测试前看 `rapp load` 的本机余力，低于 30 就等。测试一律 `nice -n 19`；flutter 是 `~/development/flutter/bin/flutter`（下文写作 `$FLUTTER`）；单个文件 `nice -n 19 $FLUTTER test <文件>`，全量 `nice -n 19 $FLUTTER test -j 2`，都在 worktree 的 `gui/` 里跑。
- 不动真剪贴板：读写剪贴板的测试一律 `tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, …)` 接住 `Clipboard.getData`/`Clipboard.setData`，`addTearDown` 里放掉（照 `gui/test/ui/add_device_form_test.dart` 第 140–146 行）。
- 不改正在运行的 rApp 的设置，不写 rApp 数据目录的 `local/`：测试的 `DataDir` 一律用 `Directory.systemTemp.createTempSync(...)`，`tearDown` 删掉。
- 界面上的字：规格 5.5 里写在代码格式里的字照抄；新加的字按 `CLAUDE.md`「写给用户看的文字」（不用行话，一句一件事，不客套，用界面上已有的词）。上手卡片、「还没有设备」卡片、「开第一个终端」那一行上搜不到「项目」「Host」「中继」「key」「接入点」「被控端」「控制端」，写成测试断言（`gui/test/ui/first_run_words.dart` 的 `expectNoJargon`，A 段建）。
- 五套主题：`RappTheme.values` = `avatar, matrix, westworld, paper, bull`（`gui/lib/ui/tokens.dart:12`），测试里用 `themeDataFor(theme)` 切。截图测试照 `gui/test/ui/theme_polish_shots_test.dart`：环境变量给目录才跑（`skip: dir == null`），`loadShotFonts()`（`gui/test/ui/paper_screens.dart:77`），`RepaintBoundary` → `toImage` → PNG。输出到 `/Users/bruce/rapp/agent/250068177/crew/first-run-shots/`。**不要打开图片**，只用 `sips -g pixelWidth -g pixelHeight` 核对尺寸；看图另派子 agent。
- 提交信息中文，结尾一行 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。不改版本号（`gui/pubspec.yaml`、`rust/Cargo.toml`、`Cargo.lock`），不打 tag，不 push。
- 合并：验收每一行都过了才合。worktree 里 `git merge main`，解决冲突、重跑测试；再在 `/Users/bruce/git/rapp` 上 `git merge --no-ff feat/first-run-c -m "merge: <中文说明>（feat/first-run-c）"`。merge 的输出不要接管道（`| tail` 会吞掉失败）；合完 `git -C /Users/bruce/git/rapp log -1 --oneline` 看一眼。主 checkout 里有别人没提交的文档改动，不碰它们。
- 报告写进 `/Users/bruce/rapp/agent/250068177/crew/first-run-report.md`：提交号、改了什么、验收每行的命令和输出原样、截图路径、没验证的、自己定的。不用 `rapp res add`，不用 `rapp emit`。

- 本段的字（照抄规格 5.4）：步骤标题 `让这台电脑可以被连`、`加上你的另一台设备`、`开第一个终端`；第 1 步 `屏幕录制`、`辅助功能` 各带 `✓` 或 `✗`，主按钮 `打开系统设置`，小字 `授权后这里会自动变成 ✓`；第 2 步 `用手机上的 rApp 扫一下`、`它等同于密码，别让别人拍到`、次级 `复制连接串`、小字 `另一台是电脑？在它的「添加设备」里粘贴`，二维码收起后次级 `显示二维码`；第 3 步 `在手机上点这台电脑的「终端」，再点「新建」`；做完 `上手完成：已连上 N 台设备，开了 N 个终端` 和 `收起`；没设过中继时 `离开 Wi-Fi 也想连？`。步数写 `1/3`（两步的平台 `1/2`），没有卡片标题，不写「上手」「第 1 步，共 3 步」「还没开」「已开」。复制的提示仍是 `已复制连接串。它等同于密码，只发给本人`。
- 「接入」的口径（第 1 轮 V2）：`status.sessions` 里 `!s.side && s.id != status.id` 的才算别的设备。「被看着的文本终端」= `monitor.localTerms` 里本机的行（`host == null`）、`!dead`、`attached > 0`。
- 已知限制照写、不改（Host 定的第 2 条）：手机只加上、没打开任何东西时电脑看不到接入，第 2 步要等手机打开终端时才和第 3 步一起打 ✓。
- 二维码的规矩一条不放宽：60 秒（`qrShownFor`）、app 不在前台（lifecycle 不是 resumed）、窗口失焦、最小化都立刻收起；只在内存里画；收起后要再按「显示二维码」，回到前台不会自己再出来。

## Review Focus

1. hub 或本机服务回得慢：两边都回之前卡片不出，老用户不会看到一闪（Task 2）。
2. 做完以后手机断开：那一行的数字停在做完那一刻，不变成「已连上 0 台设备」（Task 1）。
3. 走到第 2 步时 app 不在前台：二维码不自己出来，只给「显示二维码」（Task 4）。
4. 本机服务太旧、没有 `connect` 命令：第 2 步写 `先升级本机的 rApp 服务`，不画码（Task 4）。
5. 自己连自己、传文件的旁路连接：不算接入过（Task 1）。

---

### Task 1: 记号和判断（`FirstRun`）

**Files:**
- Modify: `gui/lib/ui/prefs.dart`
- Create: `gui/lib/ui/first_run.dart`
- Test: `gui/test/prefs_test.dart`、Create `gui/test/ui/first_run_test.dart`

**Interfaces:**
- Produces（`prefs.dart`）：`bool firstRunDone`（`first_run_done`，没有或不是 bool 为 false）、`bool firstRunPeerSeen`（`first_run_peer_seen`，同上），构造参数默认 false。
- Produces（`first_run.dart`）：
  - `enum FirstRunStep { connectable, addDevice, firstTerm }`
  - `const firstRunOrder = [FirstRunStep.connectable, FirstRunStep.addDevice, FirstRunStep.firstTerm];`（文档注释：卡片走的顺序，要挪授权就改这里，Host 定的第 5 条）
  - `List<FirstRunStep> firstRunSteps({required bool permissions, List<FirstRunStep> order = firstRunOrder})`：`permissions` 为 false 时去掉 `connectable`，其余照 `order`。
  - `List<ServiceSession> peerSessions(ServiceStatus? st)`：`!s.side && s.id != st.id`；`st` 为 null 时空。
  - `List<TermRow> watchedTerms(TermList? local)`：`host == null && !dead && attached > 0`。
  - `class FirstRun { FirstRun({required UiPrefs prefs, required void Function() write, required bool permissions}); }`，成员：
    - `bool update({required bool hostsKnown, required int hosts, required ServiceStatus? status, required TermList? localTerms})`：返回看得见的东西有没有变。第一次 `hostsKnown && status != null` 时 `checked = true` 并做迁移：`!firstRunDone && (hosts > 0 || (!firstRunPeerSeen && peerSessions(status).isNotEmpty))` → `firstRunDone = true`、`write()`。之后只要 `!firstRunDone`：有 `peerSessions` 且没记过 → `firstRunPeerSeen = true`、`write()`；`steps` 全做完 → `firstRunDone = true`、`finished = (devices: <peerSessions 里 id ?? peer 去重后的个数>, terms: watchedTerms 的个数)`、`write()`。
    - `bool get showCard` = `checked && !hidden && (!prefs.firstRunDone || finished != null)`
    - `List<FirstRunStep> get steps` = `firstRunSteps(permissions: permissions)`
    - `bool isDone(FirstRunStep s)`：`connectable` = 最近一次 `status` 的 `screenRecording && accessibility`；`addDevice` = `prefs.firstRunPeerSeen`；`firstTerm` = `watchedTerms(最近一次 localTerms).isNotEmpty`。
    - `FirstRunStep? get current`：`steps` 里第一个没做完的；全做完为 null。
    - `({int devices, int terms})? get finished`
    - `void hide()`：`hidden = true`，没记过就记 `firstRunDone = true` 并 `write()`。

- [ ] **Step 1: 写失败的测试**（`first_run_test.dart` 用纯 `test`；`ServiceStatus(id: 'me', sessions: [...])`、`ServiceSession(1, '10.0.0.5', 'term:pty:a', 'lan', 0, id: 'phone1')`；终端用 `termListFromJson({'terms': [{'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'attached': 1}]}, 'local')`；`write` 计数；重启 = 同一个 `UiPrefs` `save`/`load` 到临时目录后新建 `FirstRun`）

```dart
test('a new Mac: nothing until the hub and the service have both answered, then three steps in order', ...);
  // update(hostsKnown: false, ...) → showCard false; update(hostsKnown: true, status: null) → false; both → true
  // steps == [connectable, addDevice, firstTerm]; current == connectable
test('a Mac that has added a device: no card, marked done at once (an update)', ...);         // hosts: 1 → showCard false, prefs.firstRunDone true, write 1×
test('a Mac being connected in at its first start: no card, marked done (an update)', ...);   // peer session at first check
test('this Mac itself, or a file side connection, is not another device', ...);
  // sessions: [ServiceSession(.., id: 'me'), ServiceSession(.., id: 'phone1', side: true)] → card shows; firstRunPeerSeen stays false
test('a peer while the card is up: 接入过 is kept, step 2 stays ✓ after it leaves and after a restart', ...);
test('restarted while connected, after 接入过: the card stays for step 3', ...);
test('without the two permissions (not macOS): two steps, 加上你的另一台设备 first', ...);     // permissions: false → steps == [addDevice, firstTerm]
test('the order is one list: put the permissions last and step 1 goes last', () {
  expect(firstRunSteps(permissions: true, order: const [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable]),
      [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable]);
});
test('all done: done is saved, the counts are those of that moment, and a restart shows nothing', ...);
  // finished == (devices: 1, terms: 1); then sessions [] → finished unchanged; restart → showCard false
test('hide: saved; a restart shows nothing', ...);
```

`prefs_test.dart` 加：`'first_run_done and first_run_peer_seen come back; missing reads false'`。

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/ui/first_run_test.dart test/prefs_test.dart` → FAIL。
- [ ] **Step 3:** 照接口实现。
- [ ] **Step 4:** 同 Step 2 → PASS。
- [ ] **Step 5: 提交** `feat(gui): 上手卡片的步骤和记号`。

---

### Task 2: `MainState` 喂 `FirstRun`

**Files:**
- Modify: `gui/lib/ui/main_state.dart`（构造里 `hub?.addListener(_onHub)` 第 504 行之后、`_onMonitor` 第 2910 行、`_onHub` 第 4929 行）
- Test: `gui/test/ui/first_run_test.dart`（加一个 group）；Create `gui/test/ui/first_run_fakes.dart`（`FirstRunMon`）

**Interfaces:**
- Consumes: Task 1；B 段的 `_writePrefs()`。
- Produces（`MainState`）：`late final FirstRun firstRun = FirstRun(prefs: prefs, write: _writePrefs, permissions: localOs == DeviceOs.macos);`；`bool get firstRunCard => caps.hasService && monitor != null && firstRun.showCard;`；`void hideFirstRun()`（`firstRun.hide()` 再 notify）；私有 `bool _trackFirstRun()`（用 `hub?.hostsKnown`、`hub?.hosts.length`、`monitor?.status`、`monitor?.localTerms` 调 `firstRun.update`）。`_onHub`、`_onMonitor` 一开头调用它，变了就 `notifyListeners()`（`_onMonitor` 在会话变化时会提前 return，不能指望它后面的 notify）；构造末尾也调一次。

- [ ] **Step 1: 写失败的测试**（group `'MainState'`：`caps = PlatformCaps.forOs('macos')`；`MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), monitor: mon, localOs: DeviceOs.macos)`；`mon` 是本文件里的 `class FirstRunMon extends ServiceMonitor`（照 `overview_test.dart` 第 4233–4285 行的 `_Mon`：`set(List<ServiceSession>)`、`setTerms(TermList?)`、`setStatus(ServiceStatus)`，另加 `String? connect = 'rapp-connect:…'` 给 `connectString()` 回、`checks` 计 `checkPermissions` 的次数、`ServiceStatus? grant` 在 `checkPermissions` 时换上去并 notify）。Task 4、5 也用它：放进 `gui/test/ui/first_run_fakes.dart`。）

```dart
testWidgets('the card waits for both the hub and the service', ...);        // hosts not yet → firstRunCard false; hosts [] + status → true
testWidgets('an update on a Mac with a device: no card, and gui.json says done', ...);  // hosts [m1]; s.prefs.firstRunDone true
testWidgets('only sessions change (no load, no id change): step 2 still turns ✓', ...); // mon.set([peer]) → s.firstRun.isDone(addDevice)
testWidgets('not on a computer without a service (iOS): no card', ...);   // caps ios → firstRunCard false
```

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/ui/first_run_test.dart` → FAIL。
- [ ] **Step 3:** 照接口实现。
- [ ] **Step 4:** `nice -n 19 $FLUTTER test test/ui/first_run_test.dart test/ui/overview_test.dart test/ui/main_window_test.dart` → PASS。overview_test 里没有设备又给了 monitor 的测试如果因此冒出卡片：在那条测试的 `UiPrefs` 上设 `firstRunDone: true`，不改断言。
- [ ] **Step 5: 提交** `feat(gui): 启动时判断要不要上手卡片，老用户直接记做完`（连同 `first_run_fakes.dart`）。

---

### Task 3: 二维码收起的规矩提成 `QrShown`；本机页的复制和授权引导

**Files:**
- Modify: `gui/lib/connect_qr.dart`（`ConnectQrDialog` 第 135–185 行）
- Modify: `gui/lib/pages/local_section.dart`（构造第 91 行、`_maybeGuide` 第 188 行、`_copyConnect` 第 360–370 行）
- Modify tests: `gui/test/local_section_test.dart`（第 186、198 行）、`gui/test/permissions_panel_test.dart`

**Interfaces:**
- Produces（`connect_qr.dart`）：`class QrShown extends StatefulWidget { const QrShown({super.key, required this.text, required this.onHide, this.size = 240}); }`——画 `ConnectQr(text, size: size)`；它的 State 是 `WidgetsBindingObserver` 和 `WindowListener`（`caps.hasWindowManager` 时挂）：`Timer(qrShownFor)`、`didChangeAppLifecycleState` 不是 resumed、`onWindowBlur`、`onWindowMinimize` 任一发生就调 `onHide`，只调一次。`ConnectQrDialog` 改成用 `QrShown(text: widget.text, onHide: _close)`，自己不再挂观察者和计时器；对话框的字、键、「收起」都不变。
- Produces（`local_section.dart`）：
  - 顶层 `Future<String> copyConnectString(ServiceMonitor m)`：取 `m.connectString()`；null → 回 `upgradeServiceText`；否则 `Clipboard.setData` 后回 `'已复制连接串。它等同于密码，只发给本人'`；出错回 `'失败：$e'`。`_copyConnect` 改成 `_say(await copyConnectString(m))`。
  - `LocalSection` 新参数 `this.holdGuide = false`（文档注释：上手卡片还在，不弹授权引导，规格 5.4）。`_maybeGuide` 第一行 `if (widget.holdGuide) return;`（不动 `_guideDecided`、`_lostGuided`、不碰 marker）；加 `didUpdateWidget`：`old.holdGuide && !widget.holdGuide` 时调 `_onStatus()`。

- [ ] **Step 1: 改、写测试**
  - `local_section_test` 第 186 行 `tester.state(find.byType(ConnectQrDialog))` 和第 198 行同样的地方改成 `find.byType(QrShown)`；其余断言不变（60 秒、inactive、hidden/paused/detached、失焦、最小化这几条现成的测试就是对话框照旧的证明）。
  - `permissions_panel_test` 那个 group 的 `pump` 加参数 `bool marked = true` 和 `ValueNotifier<bool>? hold`（LocalSection 包在 `ValueListenableBuilder` 里，`holdGuide: hold?.value ?? false`），新测试：

```dart
testWidgets('while the first-run card is up the guide does not pop, and its marker is left alone', (tester) async {
  svc = FakeService('tok')..perms = {'screen_recording': false, 'accessibility': false};
  final hold = ValueNotifier(true);
  await pump(tester, marked: false, hold: hold);
  await tester.pump();
  expect(find.byType(PermissionGuideDialog), findsNothing);
  expect(marker().existsSync(), isFalse);
  hold.value = false;                     // the card went
  await tester.pump(); await tester.pump();
  expect(find.byType(PermissionGuideDialog), findsOneWidget);   // as before
  expect(marker().existsSync(), isTrue);
});

testWidgets('lost after an update: held too while the card is up', (tester) async { /* lostAfterUpdate = true, hold true → findsNothing */ });
```

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/local_section_test.dart test/permissions_panel_test.dart` → FAIL（`QrShown`、`holdGuide` 未定义）。
- [ ] **Step 3:** 照接口实现。
- [ ] **Step 4:** 同 Step 2 → PASS，另跑 `test/connect_qr_test.dart` → PASS。
- [ ] **Step 5: 提交** `refactor(gui): 二维码收起的规矩提成 QrShown；本机页卡片在时不弹授权引导`。

---

### Task 4: 上手卡片，放进全景

**Files:**
- Create: `gui/lib/ui/first_run_card.dart`
- Modify: `gui/lib/ui/overview.dart`（第 269–290 行那一格之后）
- Create: `gui/test/ui/first_run_card_test.dart`

**Interfaces:**
- Consumes: Task 1–3（`FirstRunStep`、`MainState.firstRun`/`firstRunCard`/`hideFirstRun`、`QrShown`、`copyConnectString`）；`Permission`、`missingPermissions`、`promptThenOpen`、`openSettingsPane`（`permissions_panel.dart`）；`upgradeServiceText`；`sayBar`；`expectNoJargon`；`readShownQr`、`fakeConnect`（`gui/test/connect_qr_test.dart`）。
- Produces：`FirstRunCard({Key? key, required MainState state, required ServiceMonitor monitor, Future<void> Function(Permission) openSettings = openSettingsPane})`，`StatefulWidget`。
  - 每一步一行（键 `first-run-step-<step.name>`）：做完的前面是 `✓`（键 `first-run-done-<step.name>`）+ 标题，收成一行；当前这步展开，其余只有一行。右上角 `first-run-count`（当前步在 `steps` 里的序号/总数，如 `1/3`）和 `first-run-hide`「收起」（`RappButton.quiet`，调 `state.hideFirstRun()`；规格「用户点了收起就记上」，进行中也能收起）。
  - `connectable` 展开：两行 `first-run-perm-screenRecording`、`first-run-perm-accessibility`（`Permission.label` + `✓`/`✗` 文字，`✓` 用 `t.ok`、`✗` 用 `t.accent`）；`first-run-settings`「打开系统设置」（`RappButton.primary`，打开 `missingPermissions(...)` 的第一项：`promptThenOpen(() => monitor.checkPermissions(prompt: true), () => openSettings(p))`）；小字 `授权后这里会自动变成 ✓`。这一步是当前步且有缺的时，每 3 秒 `monitor.checkPermissions()` 一次（`Timer.periodic`，dispose 时取消；照 `local_section.dart` 第 156–160 行）。
  - `addDevice` 展开：`first-run-qr`（`QrShown(size: 192, onHide: 收起)`）+ `用手机上的 rApp 扫一下` + `它等同于密码，别让别人拍到`；码不在时 `first-run-show-qr`「显示二维码」（`RappButton.secondary`，每按一次重新 `monitor.connectString()`）；`first-run-copy`「复制连接串」（`RappButton.secondary`，`sayBar(…, await copyConnectString(monitor))`）+ 小字 `另一台是电脑？在它的「添加设备」里粘贴`。第一次走到这一步、并且 `WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed` 时自己取一次码显示，否则只给按钮；同一次运行只自己出一次。`connectString()` 回 null：这一步写 `upgradeServiceText`，不画码。
  - `firstTerm` 展开：`在手机上点这台电脑的「终端」，再点「新建」`。
  - 做完（`firstRun.finished != null`）：整张卡换成一行 `first-run-finished`：`✓ 上手完成：已连上 ${devices} 台设备，开了 ${terms} 个终端` + `first-run-hide`「收起」；`!state.relaySet` 时下面再一行安静的 `first-run-away`「离开 Wi-Fi 也想连？ ›」，点了 `state.showPanel(PanelTab.devices)`（本机页，里面有现成的中继设置）。
  - 样子：`t.panelBox()`，宽不超过 600，行高不小于 48（效果图 `first-run.css` 的 `.ob`、`.step-l`、`.qr`）。用 app 里现有的按钮和字，不画图标。
- `overview.dart`：在 `if (state.noDevicesYet)` 那一格后面加 `if (state.firstRunCard && monitor != null)` 一格，`Padding(fromLTRB(_gap, 0, _gap, _gap))` + `Align(topLeft)` + `ConstrainedBox(maxWidth: 600)` + `FirstRunCard(key: const Key('first-run'), state: state, monitor: monitor!)`。

- [ ] **Step 1: 写失败的测试**（`first_run_card_test.dart`：`caps = PlatformCaps.forOs('macos')`；hub 回 `hosts: []`；`FirstRunMon`（Task 2）`setStatus(ServiceStatus(id: 'me'))`；`MainState(..., monitor: mon, localOs: DeviceOs.macos)`；界面 `wrap(SizedBox(width: 1280, height: 800, child: Overview(state: s, monitor: mon)))`，`tester.view.physicalSize = Size(1280, 800)`；假剪贴板；`opened` 收 `openSettings` 的参数。每条结尾 `pumpWidget(SizedBox())` 让计时器停掉。）

```dart
testWidgets('a new Mac: the card on the overview, 1/3, step 1 open with both ✗', (tester) async {
  expect(find.byKey(const Key('first-run')), findsOneWidget);
  expect(find.text('1/3'), findsOneWidget);
  for (final w in ['让这台电脑可以被连', '加上你的另一台设备', '开第一个终端', '屏幕录制', '辅助功能', '打开系统设置', '授权后这里会自动变成 ✓']) {
    expect(find.text(w), findsOneWidget, reason: w);
  }
  expect(find.descendant(of: find.byKey(const Key('first-run-perm-screenRecording')), matching: find.text('✗')), findsOneWidget);
  for (final w in ['上手', '第 1 步，共 3 步', '还没开', '已开']) expect(find.text(w), findsNothing);
});

testWidgets('打开系统设置 opens the first one still missing', ...);
  // tap → opened == [Permission.screenRecording]; setStatus(screenRecording: true) → tap → opened.last == Permission.accessibility

testWidgets('both granted: step 1 turns ✓ by itself, and step 2 opens with the code', (tester) async {
  mon.grant = const ServiceStatus(id: 'me', screenRecording: true, accessibility: true);
  await tester.pump(const Duration(seconds: 3));
  expect(mon.checks, greaterThanOrEqualTo(1));
  expect(find.byKey(const Key('first-run-done-connectable')), findsOneWidget);
  expect(find.text('2/3'), findsOneWidget);
  expect(await readShownQr(tester), mon.connect);
  expect(find.text('用手机上的 rApp 扫一下'), findsOneWidget);
  expect(find.text('它等同于密码，别让别人拍到'), findsOneWidget);
  expect(find.text('另一台是电脑？在它的「添加设备」里粘贴'), findsOneWidget);
});

testWidgets('the code folds after 60 s, then 显示二维码 brings a fresh one', (tester) async {
  // at step 2 with the code up
  await tester.pump(qrShownFor - const Duration(seconds: 1));
  expect(find.byKey(const Key('first-run-qr')), findsOneWidget);
  await tester.pump(const Duration(seconds: 2));
  expect(find.byKey(const Key('first-run-qr')), findsNothing);
  expect(find.text('显示二维码'), findsOneWidget);
  await tester.tap(find.byKey(const Key('first-run-show-qr')));
  // runAsync flush, pump
  expect(find.byKey(const Key('first-run-qr')), findsOneWidget);
});

testWidgets('the code folds at once when the app goes inactive, and does not come back by itself', ...);
  // tester.binding.handleAppLifecycleStateChanged(inactive) → findsNothing; resumed → still findsNothing, 显示二维码 there
testWidgets('the code folds when the window loses focus or is minimized', ...);
  // for blur and minimize: (tester.state(find.byType(QrShown)) as WindowListener).onWindowBlur() / onWindowMinimize()
testWidgets('reaching step 2 with the app not in front: no code until 显示二维码', ...);
testWidgets('an older service: step 2 says 先升级本机的 rApp 服务 and draws no code', ...);   // mon.connect = null
testWidgets('复制连接串 copies it and says 已复制连接串。它等同于密码，只发给本人', ...);       // copied == [mon.connect]
testWidgets('another device connects: step 2 ✓', ...);           // mon.set([ServiceSession(1, '10.0.0.5', 'term:pty:a', 'lan', 0, id: 'phone1')])
testWidgets('a terminal watched from it: step 3 ✓, the card folds into one line with the counts', (tester) async {
  // granted, peer, then mon.setTerms(termListFromJson({'terms': [{'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'attached': 1}]}, 'local'))
  expect(find.text('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget);
  expect(find.text('让这台电脑可以被连'), findsNothing);
  expect(find.text('离开 Wi-Fi 也想连？'), findsOneWidget);   // no relay set
  await tester.tap(find.byKey(const Key('first-run-away')));
  expect(s.panel, PanelTab.devices);
});
testWidgets('with a relay set: no 离开 Wi-Fi 也想连？ on the done line', ...);   // s.setRelaySet(true)
testWidgets('收起, then a restart (prefs read back): no card', ...);
  // tap first-run-hide → card gone; s.prefs.save(tmp.path); new MainState(prefs: UiPrefs.load(tmp.path)) with the same hub/mon → no first-run
testWidgets('a Mac that has added a device, or is being connected in, after an update: no card', ...);
testWidgets('Windows: two steps, 1/2, no 让这台电脑可以被连', ...);   // localOs: DeviceOs.windows
testWidgets('no jargon on the card, at every step and done', ...);  // expectNoJargon(tester, find.byKey(const Key('first-run'))) at step 1, 2, 3 and done
```

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/ui/first_run_card_test.dart` → FAIL。
- [ ] **Step 3:** 照接口实现 `first_run_card.dart` 和 `overview.dart`。
- [ ] **Step 4:** `nice -n 19 $FLUTTER test test/ui/first_run_card_test.dart test/ui/first_run_test.dart test/ui/overview_test.dart` → PASS。
- [ ] **Step 5: 提交** `feat(gui): 电脑全景的上手卡片：授权、扫码加设备、开第一个终端`。

---

### Task 5: 本机页拿到「卡片还在」

**Files:**
- Modify: `gui/lib/ui/main_window.dart`（`_local()` 第 286–299 行）
- Test: `gui/test/ui/main_window_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `firstRunCard`、`hideFirstRun`；Task 3 的 `LocalSection.holdGuide`。`LocalSection(..., holdGuide: widget.state.firstRunCard)`。

- [ ] **Step 1: 写失败的测试**（main_window_test 里，macOS：hub 的 `hosts` 回 `[]`；`monitor` 换成 `FirstRunMon()..setStatus(const ServiceStatus(id: 'me'))`（两项授权都没有）；`MainState(..., monitor: mon, localOs: DeviceOs.macos)`；`DataDir(tmp.path)`，`Directory('${tmp.path}/local').createSync()`）

```dart
testWidgets('with the first-run card up, opening 本机 pops no permission guide; once it is put away, the guide comes as before', (tester) async {
  await pump(tester);
  s.togglePanel(PanelTab.devices);
  await settle(tester);
  expect(tester.widget<LocalSection>(find.byType(LocalSection)).holdGuide, isTrue);
  expect(find.byType(PermissionGuideDialog), findsNothing);
  s.hideFirstRun();
  await settle(tester);
  expect(tester.widget<LocalSection>(find.byType(LocalSection)).holdGuide, isFalse);
  expect(find.byType(PermissionGuideDialog), findsOneWidget);
  await tester.pumpWidget(const SizedBox());
});
```

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/ui/main_window_test.dart` → FAIL。
- [ ] **Step 3:** 改 `_local()`。
- [ ] **Step 4:** 同 Step 2 → PASS。
- [ ] **Step 5: 提交** `feat(gui): 上手卡片在时本机页不弹授权引导`。

---

### Task 6: 五套主题的电脑卡片截图

**Files:**
- Create: `gui/test/ui/first_run_mac_shots_test.dart`

只在 `RAPP_FIRST_RUN_SHOTS=<目录>` 时跑。宽 1280、高 800、`devicePixelRatio` 1，`Overview`（同 Task 4 的造法），`themeDataFor(theme, platform: TargetPlatform.macOS)` + `paperScope`（照 `theme_polish_shots_test.dart` 第 98–107 行）。每套主题一张第 1 步展开的：`mac-<theme.name>.png`；另外 Matrix 加两张：第 2 步带码的 `mac-matrix-step2.png`（码用 `fakeConnect()`，不是真设备的）和做完那一行的 `mac-matrix-done.png`。每张之前 `expect(tester.takeException(), isNull)`。

- [ ] **Step 1:** 写测试（`'mac: first-run card in $theme'`、`'mac: step 2 with the code'`、`'mac: done line'`）。
- [ ] **Step 2:** 不给环境变量跑：`nice -n 19 $FLUTTER test test/ui/first_run_mac_shots_test.dart` → 全部 skip。
- [ ] **Step 3:** `RAPP_FIRST_RUN_SHOTS=/Users/bruce/rapp/agent/250068177/crew/first-run-shots nice -n 19 $FLUTTER test test/ui/first_run_mac_shots_test.dart` → PASS；`sips -g pixelWidth -g pixelHeight /Users/bruce/rapp/agent/250068177/crew/first-run-shots/mac-*.png` → 每张 1280×800。不打开图片。
- [ ] **Step 4: 提交** `test(gui): 上手卡片五套主题的截图`。

---

### Task 7: 门禁、真机检查条目、报告、合并

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1:** `rapp load` 余力 ≥ 30 后，在 `gui/`：`nice -n 19 $FLUTTER analyze` → `No issues found!`；`nice -n 19 $FLUTTER test -j 2` → `All tests passed!`；`git diff --stat main...HEAD -- rust/ Sources/` → 空。
- [ ] **Step 2:** `tasks/todo.md` 加「第一次上手 C：电脑上的上手卡片：真机检查」：①新用户账户（或新 Mac）打开 rApp，全景里有卡片，打开「本机」页不弹授权框；②在系统设置里开两项授权，几秒内第 1 步自己变 ✓；③第 2 步的码 60 秒收起、切到别的 app 立刻收起、最小化收起，收起后有「显示二维码」；④手机扫码加上以后**第 2 步不会马上 ✓**：电脑看不到只加上、没打开东西的手机（已知限制，Host 定的第 2 条）；手机点这台电脑的「终端」→「新建」后，第 2、3 步一起 ✓，卡片收成「上手完成：已连上 1 台设备，开了 1 个终端」；⑤第 3 步时 Mac 上「终端」app 已经开着：macOS 会先弹「允许 rApp 控制终端」的自动化询问，要在 Mac 上点允许；没开辅助功能时 ⌘T 开新标签那一步会退回开新窗口（Host 定的第 4 条，这次不处理，记下实际看到什么）；⑥点「收起」、退出再开，不再出现；⑦一台已经加过设备的 Mac 升级后不出现。提交 `docs(tasks): 第一次上手 C 的真机检查`。
- [ ] **Step 3:** 报告「## 4. C 段」：提交号、改了什么、验收每行命令和输出原样、截图路径、没验证的（真机、Windows/Linux 只跑了 widget 测试、进行中的卡片也有「收起」）、自己定的（进行中也能收起；第 2 步第一次自己出码且只在前台；做完的数字停在那一刻；本机页的入口是 `showPanel(PanelTab.devices)`；卡片左上对齐、宽 600）。
- [ ] **Step 4:** 合并，说明 `merge: 第一次上手 C：电脑全景的上手卡片（feat/first-run-c）`；删 worktree 和分支。

## 验收

| 任务单第 2 轮验收 C（原文拆开） | 测试 | 命令 |
| --- | --- | --- |
| 没加过设备的 Mac 全景有上手卡片 | first_run_card_test `a new Mac: the card on the overview, …`；first_run_test `a new Mac: …` | `nice -n 19 $FLUTTER test test/ui/first_run_card_test.dart test/ui/first_run_test.dart` |
| 两项授权都开以后第 1 步打 ✓ | first_run_card_test `both granted: step 1 turns ✓ by itself, …` | 同上 |
| 卡片在时打开「本机」页不弹 PermissionGuideDialog | main_window_test `with the first-run card up, opening 本机 …`；permissions_panel_test `while the first-run card is up …`、`lost after an update: held too …` | `nice -n 19 $FLUTTER test test/ui/main_window_test.dart test/permissions_panel_test.dart` |
| 二维码 60 秒收起 | first_run_card_test `the code folds after 60 s, …`；local_section_test `folds by itself after 60 s`（对话框照旧） | `nice -n 19 $FLUTTER test test/ui/first_run_card_test.dart test/local_section_test.dart` |
| 失焦立刻收起、最小化收起 | first_run_card_test `… inactive …`、`… loses focus or is minimized`；local_section_test 同名几条 | 同上 |
| 收起后有「显示二维码」 | first_run_card_test `the code folds after 60 s, then 显示二维码 …` | 同上 |
| 有接入后第 2 步打 ✓ | first_run_card_test `another device connects: step 2 ✓`；first_run_test `a peer while the card is up …` | 同第一行 |
| 有被看着的文本终端后第 3 步打 ✓、卡片收成一行 | first_run_card_test `a terminal watched from it: …` | 同第一行 |
| 点「收起」后重启不再出现 | first_run_card_test `收起, then a restart …`；first_run_test `hide: …` | 同第一行 |
| 已加过设备或正被接入的老用户升级后不出现 | first_run_card_test `a Mac that has added a device, or is being connected in, …`；first_run_test 两条 `(an update)`；first_run_test MainState group `an update on a Mac with a device …` | 同第一行 |
| 非 macOS 平台只有两步 | first_run_card_test `Windows: two steps, 1/2, …`；first_run_test `without the two permissions …` | 同第一行 |
| 搜不到七个词 | first_run_card_test `no jargon on the card, at every step and done` | 同第一行 |
| 五套主题桌面宽 1280 截图 | first_run_mac_shots_test | Task 6 Step 3；`sips` 核尺寸 |
| 改到的现有测试照过 | local_section_test、permissions_panel_test、main_window_test、overview_test、connect_qr_test、prefs_test | `nice -n 19 $FLUTTER test test/local_section_test.dart test/permissions_panel_test.dart test/ui/main_window_test.dart test/ui/overview_test.dart test/connect_qr_test.dart test/prefs_test.dart` |
| analyze 干净、全量过、没改 Rust | — | Task 7 Step 1 |
