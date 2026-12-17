# 第一次上手 B 段：手机加上第一台电脑以后「开第一个终端」 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机从「还没有设备」加上第一台电脑后，在这台电脑下面出一行「开第一个终端」和一句它开在哪，「终端」卡的动词画成主按钮；开过一个终端以后永不再出（规格 5.2）。

**Architecture:** `UiPrefs` 加一个三态记号 `firstTerm`（没出过 / 等着开 / 开过了）。`MainState` 在 hub 的设备列表从「空」变成「一台」时把它记成「等着开」，开出第一个文本终端、或者设备数不再是 1 时记成「开过了」。`DeviceList` 在那台设备下面画那一行和「终端」卡，`FavoriteBlock` 加一个 `lead` 开关把动词画成主按钮的样子。

**Tech Stack:** Flutter/Dart，flutter_test（假 hub `FakeTransport`）。

**Spec:** `docs/superpowers/specs/2026-12-18-rapp-first-run-design.md` 第 5.2、5.5、6（B 行）节；任务单第 2 轮「验收 B」；Host 定的第 3 条（小字）。

**和规格对不上的地方（照下面的做法写了，请派活的人确认）：** 规格第 3 节说手机「每台设备下面有『终端』入口」，读代码不是这样：手机的设备列表 `gui/lib/phone/devices_page.dart:103-108` 只列 ★ 常用（`pinsOf` 只取 `state.favorites`）和开着的会话，刚加上的电脑下面什么卡都没有；默认的「终端」「桌面」两张卡只在平板全景里有（`gui/lib/ui/overview_model.dart:199-215` 的 `deviceDefaults`，`overview.dart:1219-1242`）。所以本计划在「开第一个终端」那一行出现时，在它下面放这台电脑的「终端」卡（和全景默认卡同一个 `AppRef(id, termsEntry, termsEntryName)`、同一个 `FavoriteBlock`、同一个 `favoriteVerb`/`openFavorite`），那一行消失时这张卡也跟着消失，设备列表回到现在的样子。这台设备已经 ★ 了「终端」时不另画，用 ★ 那张。平板（全景）上不出这一行：规格 5.2 只写了手机。

## Global Constraints

- 规格：`docs/superpowers/specs/2026-12-18-rapp-first-run-design.md`。Host（替东家）2026-12-18 定的 5 条优先于规格里的【我定的】：①电脑第 2 步「接入过」用 prefs 自己记（卡片在时看到 `status.sessions` 里有一个不是本机的会话就记），不读 service.log；老用户＝加过设备，或升级后第一次启动时 sessions 里有别的设备，直接记「上手做完了」。②已知限制照写、不改 Rust：手机只加上、没打开任何东西时电脑看不到接入，第 2 步要等手机打开终端时和第 3 步一起打 ✓。③5.2 小字：那台电脑没有在用的终端时写「开在这台电脑的主目录」，手机判断不出时只写「在这台电脑上开一个终端」。④「终端 app 开着时要过自动化询问、⌘T 要辅助功能」这次不处理，写进 todo 真机检查。⑤授权仍是第 1 步，顺序做成好改的列表。
- 只动 `gui/` 下的 Dart、测试，和 `tasks/todo.md`。不改 `rust/`、不改协议、不改 `Sources/`。读代码发现非改 Rust 不可：停下交回。
- 分支 `feat/first-run-b`，worktree `/Users/bruce/git/rapp/.worktrees/first-run-b`，从当时的本机 `main` 切出来（前一段已经合进 main 之后再切）：`git -C /Users/bruce/git/rapp worktree add .worktrees/first-run-b -b feat/first-run-b main`，进去先 `cd gui && nice -n 19 ~/development/flutter/bin/flutter pub get`。
- 跑测试前看 `rapp load` 的本机余力，低于 30 就等。测试一律 `nice -n 19`；flutter 是 `~/development/flutter/bin/flutter`（下文写作 `$FLUTTER`）；单个文件 `nice -n 19 $FLUTTER test <文件>`，全量 `nice -n 19 $FLUTTER test -j 2`，都在 worktree 的 `gui/` 里跑。
- 不动真剪贴板：读写剪贴板的测试一律 `tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, …)` 接住 `Clipboard.getData`/`Clipboard.setData`，`addTearDown` 里放掉（照 `gui/test/ui/add_device_form_test.dart` 第 140–146 行）。
- 不改正在运行的 rApp 的设置，不写 rApp 数据目录的 `local/`：测试的 `DataDir` 一律用 `Directory.systemTemp.createTempSync(...)`，`tearDown` 删掉。
- 界面上的字：规格 5.5 里写在代码格式里的字照抄；新加的字按 `CLAUDE.md`「写给用户看的文字」（不用行话，一句一件事，不客套，用界面上已有的词）。上手卡片、「还没有设备」卡片、「开第一个终端」那一行上搜不到「项目」「Host」「中继」「key」「接入点」「被控端」「控制端」，写成测试断言（`gui/test/ui/first_run_words.dart` 的 `expectNoJargon`，A 段建）。
- 五套主题：`RappTheme.values` = `avatar, matrix, westworld, paper, bull`（`gui/lib/ui/tokens.dart:12`），测试里用 `themeDataFor(theme)` 切。截图测试照 `gui/test/ui/theme_polish_shots_test.dart`：环境变量给目录才跑（`skip: dir == null`），`loadShotFonts()`（`gui/test/ui/paper_screens.dart:77`），`RepaintBoundary` → `toImage` → PNG。输出到 `/Users/bruce/rapp/agent/250068177/crew/first-run-shots/`。**不要打开图片**，只用 `sips -g pixelWidth -g pixelHeight` 核对尺寸；看图另派子 agent。
- 提交信息中文，结尾一行 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。不改版本号（`gui/pubspec.yaml`、`rust/Cargo.toml`、`Cargo.lock`），不打 tag，不 push。
- 合并：验收每一行都过了才合。worktree 里 `git merge main`，解决冲突、重跑测试；再在 `/Users/bruce/git/rapp` 上 `git merge --no-ff feat/first-run-b -m "merge: <中文说明>（feat/first-run-b）"`。merge 的输出不要接管道（`| tail` 会吞掉失败）；合完 `git -C /Users/bruce/git/rapp log -1 --oneline` 看一眼。主 checkout 里有别人没提交的文档改动，不碰它们。
- 报告写进 `/Users/bruce/rapp/agent/250068177/crew/first-run-report.md`：提交号、改了什么、验收每行的命令和输出原样、截图路径、没验证的、自己定的。不用 `rapp res add`，不用 `rapp emit`。

- 本段的字：`开第一个终端`；小字二选一（Host 定的第 3 条）：那台电脑的终端列表已经到了、里面没有活着的终端 → `开在这台电脑的主目录`；列表还没到、读不出、或者里面有活着的终端 → `在这台电脑上开一个终端`。动词照 `favoriteVerb`（新电脑上是「新建」）。现有的「已加上 $name」照旧。

## Review Focus

1. 刚加上、终端列表还没到：小字是 `在这台电脑上开一个终端`，列表到了才换成 `开在这台电脑的主目录`（Task 2）。
2. 那台电脑上已经有活着的文本终端（别的设备开的）：小字是 `在这台电脑上开一个终端`，不说主目录（Task 2）。
3. 「新建」失败（hub 回错）：那一行还在，下次还能点（Task 2）。
4. 加上以后没开终端就重启 app：那一行还在（Task 2）。
5. 把唯一的设备删了再加一台：不再出这一行（Task 2）。

---

### Task 1: 偏好里的「开第一个终端」记号

**Files:**
- Modify: `gui/lib/ui/prefs.dart`
- Test: `gui/test/prefs_test.dart`

**Interfaces:**
- Produces: `enum FirstTerm { none, pending, done }`（`prefs.dart` 顶层，文档注释：开第一个终端那一行（规格 5.2）：没出过、加上第一台设备后等着开、开过了）；`UiPrefs.firstTerm`（构造参数 `this.firstTerm = FirstTerm.none`），`gui.json` 键 `first_term`，值是 `name`；`none` 时不写这个键；读到别的值当 `none`。

- [ ] **Step 1: 写失败的测试**

```dart
test('first_term: pending and done come back; none is not written; junk reads as none', () {
  for (final v in [FirstTerm.pending, FirstTerm.done]) {
    UiPrefs(firstTerm: v).save(dir);
    expect(UiPrefs.load(dir).firstTerm, v);
  }
  UiPrefs().save(dir);
  expect(jsonDecode(File('$dir/gui.json').readAsStringSync()), isNot(contains('first_term')));
  File('$dir/gui.json').writeAsStringSync('{"first_term": 3}');
  expect(UiPrefs.load(dir).firstTerm, FirstTerm.none);
});
```

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/prefs_test.dart` → FAIL（`FirstTerm` 未定义）。
- [ ] **Step 3:** 照接口实现（`load` 第 251 行起、`save` 第 359 行起各加一处）。
- [ ] **Step 4:** 同 Step 2 → PASS。
- [ ] **Step 5: 提交** `git add gui/lib/ui/prefs.dart gui/test/prefs_test.dart && git commit`，说明 `feat(gui): 偏好记下「开第一个终端」`（结尾 Co-Authored-By 行）。

---

### Task 2: 记号的来去、那一行和主按钮样式

**Files:**
- Modify: `gui/lib/ui/main_state.dart`（`_onHub` 第 4929 行、`openText` 第 7474 行、`_noteLastTerm` 第 7512 行、`_save` 第 9492 行、`noDevicesYet` 第 8904 行附近）
- Modify: `gui/lib/ui/session_block.dart`（`FavoriteBlock`，第 805 行起）
- Modify: `gui/lib/phone/devices_page.dart`（第 118–190 行的设备循环）
- Create: `gui/test/phone/first_term_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `FirstTerm`、`UiPrefs.firstTerm`；`expectNoJargon`（A 段的 `gui/test/ui/first_run_words.dart`）。
- Produces（`MainState`）：
  - `String? firstTermLine(String device)`：这台设备下面那一行的小字；不出时 null。出的条件：`caps.hubInProcess`、`prefs.firstTerm == FirstTerm.pending`、`hub.hosts` 只有一台且就是 `device`。小字按 Global Constraints 的二选一：`hub.termLists[device]` 不为 null、没有 `error`、不是 `off`、并且 `terms` 里没有 `!dead` 的行 → 主目录那句，否则另一句。
  - 私有：`void _writePrefs()`（`_save` 里 try 那一段，不 notify；`_save` 改成 `_writePrefs(); notifyListeners();`）；`bool _sawNoDevices`；`void _trackFirstDevice()`（`_onHub` 开头调用）：只在 `caps.hubInProcess` 且 `hub.hostsKnown` 时看——设备数 0 → `_sawNoDevices = true`；`pending` 而设备数不是 1 → `done`；`none` 且 `_sawNoDevices` 且设备数 1 → `pending`；变了就 `_writePrefs()`。`void _firstTermDone()`：`pending` → `done` 并 `_writePrefs()`；在 `openText` 里 `hub!.openTerm(...)` 返回之后、和 `_noteLastTerm` 里当前会话是文本终端（`isTermApp(r.app)`）时调用。
- Produces（`FavoriteBlock`）：新参数 `this.lead = false`。`lead` 且 `onTap != null` 时，动词画成一块：`Container(key: Key('$keyPrefix-lead-${favorite.key}'), decoration: BoxDecoration(color: t.text, borderRadius: BorderRadius.circular(t.r), border: t.frame(t.text)), padding: EdgeInsets.symmetric(horizontal: 12, vertical: 4), child: Text(verb, style: …color: t.bg, fontWeight: FontWeight.w600))`——和 `PhoneButton(primary: true)`（`gui/lib/phone/widgets.dart:156`）同一个样子。其余不变。
- Produces（`DeviceList`）：`firstTermLine(c.id!)` 不为 null 时，在这台设备的 ★ 卡之前放：`Key('phone-first-term-${c.id}')` 的一块（`开第一个终端`，字重 600；下面一行小字，`t.muted`），再放一张 `FavoriteBlock(state: state, favorite: AppRef(c.id!, termsEntry, termsEntryName), label: state.labelOf(f), verb: state.favoriteVerb(f), onTap: 同第 180–184 行的写法, keyPrefix: 'phone-first-term-card', lead: true)`；这时这台设备 ★ 里 `bundle == termsEntry` 的那张不再画。

- [ ] **Step 1: 写失败的测试**（`gui/test/phone/first_term_test.dart`。`setUp`：`caps = PlatformCaps.forOs('ios')`，`tearDown` 还原；boot 照 `home_screen_test.dart` 第 113–145 行，但不发 hosts，`MainState(prefs: prefs ?? UiPrefs())`，界面是 `MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: DeviceList(state: s, nav: nav)))`，宽 390 高 844。帮手：`added()` 先 `emit({'event':'hosts','hosts':[]})` 再 `emit({'event':'hosts','hosts':[{'id':'m1','name':'mini'}]})`；`listed({List rows = const []})` 发 `{'event':'terms','id':'m1','path':'lan','terms':rows,'hosts':[{'host':null,'launchers':['Terminal']}]}`（有 launcher，`favoriteVerb` 才是「新建」）；`t.onSend` 里 `open_term` 回 `{'event':'term_created','req':…,'term':'term:pty:n1'}`（`newFails` 时回 `{'event':'error','req':…,'error':'test'}`），`terms` 回上面的列表，`open` 回 `opened`。）

```dart
testWidgets('first computer added: 开第一个终端 above its 终端 card, whose 新建 is drawn as the main button', (tester) async {
  await boot(tester); await added(tester); await listed(tester);
  final line = find.byKey(const Key('phone-first-term-m1'));
  expect(find.descendant(of: line, matching: find.text('开第一个终端')), findsOneWidget);
  final lead = find.byKey(const Key('phone-first-term-card-lead-m1/terms:'));
  expect(find.descendant(of: lead, matching: find.text('新建')), findsOneWidget);
  final box = tester.widget<Container>(lead).decoration! as BoxDecoration;
  expect(box.color, RappTokens.of(tester.element(lead)).text);
  expect(tester.getTopLeft(line).dy, lessThan(tester.getTopLeft(lead).dy));
  expect(s.prefs.firstTerm, FirstTerm.pending);
  expectNoJargon(tester, line);
});

testWidgets('the small line: 开在这台电脑的主目录 once its list shows no live terminal; 在这台电脑上开一个终端 before that or with one live', (tester) async {
  await boot(tester); await added(tester);
  expect(find.text('在这台电脑上开一个终端'), findsOneWidget);   // list not here yet
  await listed(tester);
  expect(find.text('开在这台电脑的主目录'), findsOneWidget);
  await listed(tester, rows: [{'id': 'term:pty:a', 'name': 'a', 'command': 'zsh'}]);
  expect(find.text('在这台电脑上开一个终端'), findsOneWidget);   // one live there: not home
});

testWidgets('新建 makes a terminal: the line and its card go, done is saved', (tester) async {
  await boot(tester); await added(tester); await listed(tester);
  await tester.tap(find.byKey(const Key('phone-first-term-card-m1/terms:')));
  // runAsync flush ×4, pump
  expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
  expect(find.byKey(const Key('phone-first-term-m1')), findsNothing);
  expect(find.byKey(const Key('phone-first-term-card-m1/terms:')), findsNothing);
  expect(s.prefs.firstTerm, FirstTerm.done);
});

testWidgets('a 新建 that fails leaves the line there', (tester) async { /* newFails = true; tap; line still found; firstTerm == pending */ });

testWidgets('after a restart (prefs read back) the line does not come back', (tester) async {
  // finish as above, then s.prefs.save(tmp.path); dispose; boot again with prefs: UiPrefs.load(tmp.path) and hosts [m1] at once
  expect(find.byKey(const Key('phone-first-term-m1')), findsNothing);
});

testWidgets('restarted before any terminal: the line is still there', (tester) async { /* pending saved and loaded → found */ });

testWidgets('a second device: no line, for either, and not later either', (tester) async {
  await boot(tester); await added(tester);
  await emit(tester, {'event': 'hosts', 'hosts': [{'id': 'm1', 'name': 'mini'}, {'id': 'm2', 'name': 'book'}]});
  expect(find.textContaining('开第一个终端'), findsNothing);
  expect(s.prefs.firstTerm, FirstTerm.done);
  await emit(tester, {'event': 'hosts', 'hosts': [{'id': 'm1', 'name': 'mini'}]});
  expect(find.textContaining('开第一个终端'), findsNothing);
});

testWidgets('a phone that already had its computer (an update): no line', (tester) async {
  // boot, then hosts [m1] straight away (never empty this run), terms listed
  expect(find.textContaining('开第一个终端'), findsNothing);
  expect(s.prefs.firstTerm, FirstTerm.none);
});

testWidgets('the only device removed before a terminal, then another added: no line', (tester) async {
  // added(); hosts [] ; hosts [{'id':'m3'}] → nothing; firstTerm == done
});
```

- [ ] **Step 2:** `nice -n 19 $FLUTTER test test/phone/first_term_test.dart` → FAIL。
- [ ] **Step 3:** 照接口实现 `main_state.dart`、`session_block.dart`、`devices_page.dart`。
- [ ] **Step 4:** `nice -n 19 $FLUTTER test test/phone/first_term_test.dart test/phone/home_screen_test.dart test/phone/phone_shell_test.dart test/ui/overview_test.dart test/prefs_test.dart` → PASS（`FavoriteBlock` 不传 `lead` 的地方一个像素都不变，overview_test 原样过）。
- [ ] **Step 5: 提交**

```bash
git add gui/lib/ui/main_state.dart gui/lib/ui/session_block.dart gui/lib/phone/devices_page.dart gui/test/phone/first_term_test.dart
git commit -m "feat(gui): 手机加上第一台电脑后提示开第一个终端，新建画成主按钮

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: 门禁、真机检查条目、报告、合并

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1:** `rapp load` 余力 ≥ 30 后，在 `gui/`：`nice -n 19 $FLUTTER analyze` → `No issues found!`；`nice -n 19 $FLUTTER test -j 2` → `All tests passed!`；`git diff --stat main...HEAD -- rust/ Sources/` → 空。
- [ ] **Step 2:** `tasks/todo.md` 加「第一次上手 B：手机加上第一台电脑后开第一个终端：真机检查」：①新装的手机扫码加上第一台电脑，设备页和首页「我的设备」里这台电脑下面有「开第一个终端」和「开在这台电脑的主目录」，「新建」是实心按钮；②点「新建」，终端开在那台电脑的主目录（`pwd`）；③回到设备页那一行没了，杀掉 app 再开也不出；④再加第二台电脑不出；⑤那台电脑上已经开着别的 rApp 终端时，小字是「在这台电脑上开一个终端」。提交 `docs(tasks): 第一次上手 B 的真机检查`。
- [ ] **Step 3:** 报告「## 3. B 段」：提交号、改了什么、验收每行命令和输出原样、本计划开头那条「和规格对不上」及做法、没验证的（平板不出这一行；真机没试）、自己定的（三态记号、设备数不是 1 时作废、只在手机上出、补画「终端」卡）。
- [ ] **Step 4:** 合并，说明 `merge: 第一次上手 B：手机加上第一台电脑后开第一个终端（feat/first-run-b）`；删 worktree 和分支。

## 验收

| 任务单第 2 轮验收 B（原文拆开） | 测试 | 命令 |
| --- | --- | --- |
| 加上第一台电脑后出现「开第一个终端」那一行、「新建」是主按钮样式 | first_term_test `first computer added: …` | `nice -n 19 $FLUTTER test test/phone/first_term_test.dart` |
| 新建终端后这一行消失 | first_term_test `新建 makes a terminal: …` | 同上 |
| 重启后（新的 prefs 读回）不再出现 | first_term_test `after a restart (prefs read back) …`；prefs_test `first_term: …` | 同上；`nice -n 19 $FLUTTER test test/prefs_test.dart` |
| 加第二台设备时不出现 | first_term_test `a second device: …` | 同上 |
| 小字照 Host 定的第 3 条 | first_term_test `the small line: …` | 同上 |
| 那一行搜不到七个词 | first_term_test 第一条里的 `expectNoJargon` | 同上 |
| 改到的现有测试照过 | home_screen_test、phone_shell_test、overview_test | Task 2 Step 4 |
| analyze 干净、全量过、没改 Rust | — | Task 3 Step 1 |
