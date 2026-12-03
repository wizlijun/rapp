# 布局 L1 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 舞台能分成最多 4 个固定的格子，每格放任意设备上的一个会话（终端或 GUI）；一个焦点格收输入，其他格实时、压暗；不加载布局时和今天完全一样。

**Architecture:** 纯 Flutter 端（`gui/lib`），不改协议、不改服务端。新目录 `gui/lib/layout/` 放模型、几何、存储、舞台和卡片；`MainState` 加一个布局控制器，所有改 `currentKey` 的入口改走一个 `_route`。格子复用现有的 `Picture` / `TermStage`，焦点格才改远端大小（D13），其他格缩小显示。

**Tech Stack:** Dart / Flutter（`~/development/flutter/bin/flutter`，不在 PATH 上）。

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-layout-design.md`（D1–D24，§6、§7、§8）。

分两次合并（D24）：**L1a = Task 1–9**，**L1b = Task 10–12**。每次合并前跑 Task 13 的门禁。

## Global Constraints

- 不改协议、不改 Rust、不改 `workspace.json` 的格式（D18）；不改版本号、不打 tag、不 push（CLAUDE.md）。
- 最多 4 格，编号 1–4；系统从不挪格子、不换格子里的会话（D6、§6.3）。只有用户的操作和「重开」（同一个终端换 id）能改格子。
- 不加载布局 = 今天的行为，所有现有测试不改照过。
- 存储：`panes` 文档在 `data.prefsDir()`（`devices/<id>/`）下的 `panes.json`；本机视图在 `data.localDir` 下的 `layout-view.json`。写法 tmp + rename，1 秒防抖，同 `ProjectPositions`。
- 读文件永不抛异常：坏文件 = 空；不认得的键原样保留，存回去（§6.11）。
- 帧率（D17）：焦点格 = 用户选的；看得见、不在焦点 ≤ 5 fps，`'original'` 降成 `'adaptive'`，不发 focus；看不见 = 0。文字终端不受影响。
- 压暗亮度 0.75；焦点格加强调色边框（`tokens.dart` 里现成的强调色）（D16）。
- 缩放 < 0.7 时角上小标「缩小了 · 点一下看清」（D14）。
- 快捷键（D15）：macOS ⌃⌘1–4 / ⌃⌘⏎；Windows / Linux Ctrl+Alt+Shift+1–4 / Enter，按物理键，AltGr 不算。只在加载了布局时截；只截这几个键。
- 窄屏（D23）：舞台宽 < 600 或高 < 480 只画焦点格。
- 界面文字照抄设计文档：「已结束 · 重开」「放进第 N 格」「在布局里，不能分离」「不用布局」「新建布局」「布局 N」。
- 测试命令都在 `gui/` 下跑：`~/development/flutter/bin/flutter test <file>`。

## Review Focus

1. **焦点格的会话结束了**：格子显示「已结束 · 重开」，`currentKey` 变 null，不跳到别的会话（今天的 `_nextAfterEnd` 在布局里不走）。→ Task 4 测试 `ended focus session leaves the cell, no jump`。
2. **格子里的会话所在设备离线 / 重新连上**：格子保持原来的会话，重连后自己恢复，不被换掉。→ Task 4 测试 `offline device keeps the cell ref`。
3. **同一个会话放进两个格子**：不允许；放进第二格时从第一格移走（第一格变空）。→ Task 1 测试 `place moves a ref already in another cell`。
4. **坏的 / 旧的 / 别的版本写的 `panes.json`**：不认得的键保留，坏布局跳过，别的布局照常加载。→ Task 3 测试 `unknown keys round-trip` 和 `one bad layout is skipped`。
5. **加载布局时舞台上已有临时查看 / 全屏 / 分离窗口**：加载后 `currentKey` = 焦点格的 key；分离出去的会话在格子里显示「已分离」占位，不抢回来。→ Task 4 测试 `load with a detached member shows placeholder`。

---

### Task 1: 布局模型

**Files:**
- Create: `gui/lib/layout/layout_model.dart`
- Test: `gui/test/layout/layout_model_test.dart`

**Interfaces:**
- Produces:
  - `enum SplitDir { row, column }`（row = 左右，column = 上下）
  - `sealed class LayoutNode`；`class Split extends LayoutNode { SplitDir dir; double ratio; LayoutNode a, b; }`；`class Cell extends LayoutNode { int n; CellRef? ref; int at; }`
  - `class CellRef { String device, bundle, name; String get key => '$device/$bundle'; }`（同 `AppRef.key`）
  - `class Layout { String id; String title; String note; LayoutNode root; List<String> projects; int shapeAt; int labelAt; Map<String,Object?> extra; }`
  - `enum LayoutPreset { one, leftRight, topBottom, quad, leftOneRightTwo }`；`Layout Layout.preset(LayoutPreset p, {required String id, required int now})`
  - `List<Cell> cellsOf(LayoutNode)`（按编号排序）；`Cell? cellOf(Layout, int n)`；`int? cellOfKey(Layout, String key)`
  - 改法都返回新 `Layout`，不改原来的：`place(int n, CellRef? ref, int now)`、`split(int n, SplitDir dir, int now)`、`merge(int n, int now)`、`setRatio(List<int> path, double r, int now)`
  - `Map<String,Object?> toJson()`；`static Layout? fromJson(Object? m)`
  - `String autoName(Layout l, {required String Function(CellRef) dirOf, required int index})`
- 规则：
  - 编号：新格子拿最小的空号；格子合并时留下编号小的那个；编号永不重排（§6.1）。超过 4 格的 split 返回原布局。
  - `setRatio` 夹在 0.1–0.9。
  - `place` 把已经在别的格子里的同一个 key 先清掉（Review Focus 3）。
  - `place` 改那一格的 `at`；`split` / `merge` / `setRatio` 改 `shapeAt`；标题备注改 `labelAt`（D20）。
  - `fromJson`：不认得的键进 `extra`，`toJson` 原样写回；结构坏了返回 null。
  - `autoName`：所有格子同一个目录或项目 → 「<目录名> · k 个终端」（全是终端）或「… · k 个会话」；否则「布局 N」（N = index + 1）。

- [ ] **Step 1: 写失败的测试** —— 至少这些，断言用设计文档里的值：
  - `quad preset numbers cells 1..4 left-to-right, top-to-bottom`
  - `split takes the lowest free number`（田字删掉 2 后再 split 1，新格子是 2）
  - `split past 4 cells is a no-op`
  - `merge keeps the lower number and never renumbers the rest`
  - `setRatio clamps to 0.1..0.9`
  - `place moves a ref already in another cell`
  - `place bumps only that cell's at; split bumps shapeAt`
  - `unknown keys survive fromJson→toJson`（`extra` 里放 `{"future": [1]}`，每格也放一个）
  - `fromJson of garbage is null`（`null`、`[]`、`{"root": 5}`）
  - `autoName same dir all terms` → `'rapp · 2 个终端'`；`autoName mixed` → `'布局 3'`（index 2）
- [ ] **Step 2:** `~/development/flutter/bin/flutter test test/layout/layout_model_test.dart` —— 失败（文件不存在）。
- [ ] **Step 3:** 照 Interfaces 实现。
- [ ] **Step 4:** 同一条命令 —— 通过。
- [ ] **Step 5:** `git commit -m "feat(layout): layout model, presets and numbering"`

### Task 2: 几何

**Files:**
- Create: `gui/lib/layout/layout_geometry.dart`
- Test: `gui/test/layout/layout_geometry_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `LayoutNode`。
- Produces:
  - `Map<int, Rect> cellRects(LayoutNode root, Size size, {double gap = 4})`
  - `List<Divider> dividers(LayoutNode root, Size size, {double gap = 4})`，`class Divider { List<int> path; SplitDir dir; Rect hit; Rect span; }`（`path` 是从根到这个 Split 的 a=0 / b=1 路径，给 `setRatio` 用；`hit` 两边各宽 4 px）
  - `bool narrowStage(Size s) => s.width < 600 || s.height < 480`（D23）

- [ ] **Step 1: 测试** `quad 1000x800 gives four 498x398 rects`、`ratio 0.3 left-right puts the divider at 300`、`nested split path is [1,0]`、`narrowStage 599x900 true, 600x480 false`。
- [ ] **Step 2:** 跑 —— 失败。 **Step 3:** 实现。 **Step 4:** 跑 —— 通过。
- [ ] **Step 5:** `git commit -m "feat(layout): cell rects and dividers"`

### Task 3: 存储

**Files:**
- Create: `gui/lib/layout/layout_store.dart`
- Test: `gui/test/layout/layout_store_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `Layout`。
- Produces:
  - `class PanesDoc { List<Layout> layouts; List<String> order; Map<String,int> gone; Map<String,Object?> extra; static PanesDoc load(String? dir); Future<void> save(String dir); }` —— 文件 `panes.json`。`gone`：被删布局的 id → 删除时间。
  - `PanesDoc mergePanes(PanesDoc mine, PanesDoc theirs)` —— D20：同 id 的布局，形状按 `shapeAt`、标题备注按 `labelAt`、每格按格子的 `at` 各取晚的；`gone` 取并集，删除时间晚于布局所有 `at` 的就删掉；`order` 先按 mine，缺的 id 接在后面。**L1 只在单机用**，同步接线是 L2；这里先把函数和测试做好。
  - `class LayoutView { String? loaded; int focus = 1; bool zoom = false; Map<String,int> focusOf; static LayoutView load(String dir); Future<void> save(String dir); }` —— 文件 `local/layout-view.json`，本机的，不同步（§6.11）。`focusOf`：每个布局上次的焦点格。
- 写法照 `project_positions.dart`：tmp + rename，用 `writePrivate`（`data_dir.dart:195`）。

- [ ] **Step 1: 测试**
  - `missing file loads empty`、`corrupt file loads empty`
  - `one bad layout is skipped`（三个布局，中间那个 root 坏了 → 加载出两个）
  - `unknown keys round-trip`（文档顶层和布局里都有）
  - `merge takes each cell from the later side`（mine 改第 1 格，theirs 改第 2 格 → 两处都在）
  - `merge shape by shapeAt, label by labelAt`
  - `delete wins over older edits, loses to newer ones`
  - `view remembers focus per layout`
- [ ] **Step 2–4:** 跑、实现、跑。
- [ ] **Step 5:** `git commit -m "feat(layout): panes doc, view store and per-key merge"`

### Task 4: MainState 里的布局控制器和入口规则

**Files:**
- Create: `gui/lib/layout/layout_controller.dart`（`mixin LayoutControl on ChangeNotifier`，或者一个 MainState 持有的类，二选一，跟着 `main_state.dart` 里现有的 mixin 写法走）
- Modify: `gui/lib/ui/main_state.dart` —— `select`（`:2060`）、`step`（`:2087`）、hub 重映射 / 死掉（`:2271`、`:2279`）、会话结束（`:3120`）、`_open` 三处（`:4190`、`:4216`、`:4236`）、`_openEmbedded`（`:4409`）、`switchProject`（`:5662`）、`switchFreeZone`（`:5708`）、`openAll`（`:5753`）。行号是 9e608582 时的，以函数名为准。
- Test: `gui/test/layout/layout_state_test.dart`

**Interfaces:**
- Consumes: Task 1、3。
- Produces（都在 `MainState` 上）:
  - `PanesDoc get panes`；`Layout? get loadedLayout`；`int get focusCell`；`bool get layoutZoom`；`String? get peekKey`
  - `void loadLayout(String id)`；`void unloadLayout()`（界面「不用布局」）；`String newLayout(LayoutPreset p)`（返回 id，并加载它）
  - `void focusCellN(int n)`；`void toggleLayoutZoom()`；`void placeInCell(int n, String key)`；`void clearCell(int n)`
  - `void _route(String key)`：没加载布局 → 今天的行为（直接设 `currentKey`）；加载了、key 在某格 → `focusCellN(那格)`；不在 → 临时查看：`peekKey = key`，`currentKey = key`。
  - `void endPeek()`：`peekKey = null`，`currentKey` 回到焦点格的 key。
  - `Set<String> get layoutKeys`（加载的布局里所有格子的 key）
- 规则：
  - 上面列的赋值点里，「用户要看这个会话」的都改成 `_route(key)`；`switchProject` / `switchFreeZone` / `openAll` 在加载了布局时**不动格子、不动焦点**（D3），只改列表和过滤。
  - 布局里，焦点格的会话结束：`currentKey = null`，不走 `_nextAfterEnd`（Review Focus 1）。临时查看的会话结束：`endPeek()`。
  - 设备离线、hub 重映射：格子的 ref 不动（Review Focus 2）。
  - `step(delta)` 在布局里：在**非空**格子之间按编号走，回绕。（2026-12-04 修订：`step` 去掉了，布局里 `<` `>` 也按看过的先后走：回到的会话在格子里就聚焦那一格，不在就看一眼，不退出布局；按格子跳用 ⌃⌘1–4。见 plans/2026-12-04-rapp-session-history.md。）
  - 存储：`loadLayout` / `focusCellN` / `toggleLayoutZoom` 改 `LayoutView` 并防抖存；`newLayout` / `placeInCell` / `clearCell` 改 `PanesDoc` 并防抖存。两个都在构造时加载（`data.prefsDir() ?? data.localDir`、`data.localDir`）。
  - 启动时 `LayoutView.loaded` 有值 → 加载那个布局（会话还没连上时格子显示连接中，同今天的单会话舞台）。

- [ ] **Step 1: 测试**（照 `main_state_test.dart` 的写法：`FakeTransport`、`t.emit(opened(...))`）
  - `without a layout select sets currentKey as today`
  - `select of a key in a cell focuses that cell`
  - `select of a key outside the layout peeks; endPeek returns to the focus cell`
  - `step walks non-empty cells by number and wraps`
  - `switchProject keeps cells and focus when a layout is loaded`
  - `ended focus session leaves the cell, no jump`
  - `offline device keeps the cell ref`
  - `load with a detached member shows placeholder`（断言格子的 ref 还在、`currentKey` 是焦点格的 key、没有 attach）
  - `newLayout quad then loadLayout survives a restart`（新建 `MainState` 读同一个 tmp 目录）
- [ ] **Step 2–4:** 跑、实现、跑。再跑一次 `test/ui/main_state_test.dart`、`test/ui/new_term_from_test.dart`，全过。
- [ ] **Step 5:** `git commit -m "feat(layout): layout control and one route for every switch"`

### Task 5: 每格大小和三档帧率

**Files:**
- Modify: `gui/lib/embed/stream_choice.dart:40`（`effectiveFps`）
- Modify: `gui/lib/ui/main_state.dart` —— `stageSize`（`:1497`）、`_syncPolicy`（`:1536`）、`_wantsFocus`（`:1561`）、`_applyFps`（`:1576`）
- Test: `gui/test/embed/stream_choice_test.dart`（没有就新建）、`gui/test/layout/layout_fps_test.dart`

**Interfaces:**
- Produces:
  - `enum CellTier { focus, visible, hidden }`；`CellTier tierOf(String key)` —— 没布局：今天的 shown / 不 shown；有布局：焦点格（或临时查看的会话）= focus，其余格子在放大时 = hidden、不放大时 = visible，不在格子里的 = hidden。
  - `int effectiveFps(StreamChoice c, {required bool shown, bool sawFrame = true, int? cap})` —— `cap` 不为 null 时取 `min(c.fps, cap)`。
  - `StreamChoice cellChoice(StreamChoice c, CellTier t)` —— visible：fps 上限 5，`'original'` → `'adaptive'`，`smart` 不发 focus。
  - `void cellSize(String key, Size s)` —— 存进 `_cellSizes[key]`；只有 `key == currentKey` 时调 `policy.stage(s)`。原来的 `stageSize(s)` 保留，等于 `cellSize(currentKey, s)`。
- 规则：
  - `_syncPolicy` 用 `_cellSizes[currentKey] ?? _lastStage`。
  - `_wantsFocus` 多一个条件：`tierOf(key) == CellTier.focus`。
  - `_applyFps` 的去重键 `_sentFps[sid]` 不变，只是值按 tier 算。
  - 文字终端不走这里（它们自己量 cols/rows），不改。

- [ ] **Step 1: 测试**
  - `effectiveFps cap 5 of 15 is 5; cap null is 15; not shown is 0`
  - `visible tier drops original to adaptive and caps fps at 5`
  - `focus tier keeps the user's choice`
  - `zoom makes other cells hidden (fps 0)`
  - `only the focus cell's size reaches the policy`（两格各报一个大小，`FakeTransport` 只收到焦点格那个的 resize）
  - `focus change sends the new focus cell's size`
- [ ] **Step 2–4:** 跑、实现、跑。再跑 `test/embed/resize_policy_test.dart`，全过。
- [ ] **Step 5:** `git commit -m "feat(layout): per-cell size and three fps tiers"`

### Task 6: 格子的内容组件 + 第一下点击

**Files:**
- Create: `gui/lib/layout/cell_body.dart`
- Modify: `gui/lib/ui/stage.dart:91-257` —— 把「一个会话该画什么」那段分支（frozen / TermStage / Disconnected / live Picture / connecting / detached）抽到 `CellBody`，`Stage` 改成调它。
- Modify: `gui/lib/embed/picture.dart:148-181`（`_press`）、`gui/lib/term/term_stage.dart:641-649`（`_onDown`）
- Test: `gui/test/ui/stage_test.dart`（原有的照过）、`gui/test/layout/cell_body_test.dart`

**Interfaces:**
- Produces:
  - `class CellBody extends StatelessWidget { CellBody(MainState state, String key, {bool focused = true, VoidCallback? onWake, bool fit = true}); }`，里面按原来的顺序判分支，量到的大小交给 `state.cellSize(key, size)`。
  - `Picture` 和 `TermStage` 多两个参数：`bool asleep = false`、`VoidCallback? onWake`。`asleep` 时按下只调 `onWake()`，不 `focusPicture`、不发 mouse down、不开始选字。滚轮和 hover 照常传（D16）。
  - 不在焦点的终端格：`TermStage(fit: false)`（不改远端大小，D13）。
- 规则：`asleep == false` 时行为一字不差，原有测试是证据。

- [ ] **Step 1: 测试**
  - `asleep picture swallows the first press and calls onWake`（断言 `FakeTransport` 没收到 mouse 消息）
  - `asleep picture still forwards wheel`
  - `asleep term stage does not start a selection`
  - `CellBody shows the detached placeholder for a detached session`
- [ ] **Step 2–4:** 跑、实现、跑。再跑 `test/ui/stage_test.dart`、`test/term/term_stage_test.dart`，全过。
- [ ] **Step 5:** `git commit -m "refactor(stage): one cell body per session; asleep press only wakes"`

### Task 7: 布局舞台

**Files:**
- Create: `gui/lib/layout/layout_stage.dart`
- Modify: `gui/lib/ui/main_window.dart:404-409` —— `state.loadedLayout != null && state.peekKey == null` 时画 `LayoutStage`，否则画 `Stage`（临时查看时 `Stage` 上叠 Task 8 的查看条）。
- Test: `gui/test/layout/layout_stage_test.dart`

**Interfaces:**
- Consumes: Task 2 `cellRects` / `narrowStage`，Task 4，Task 6 `CellBody`。
- Produces: `class LayoutStage extends StatelessWidget { LayoutStage(MainState state); }`
- 每格：
  - 顶上一条细标题：编号（粗）· 会话标题（`entryFor(key)` 的标题）· 灯（`Lamp`，需要你的照今天的形状和颜色）· `⋯`（Task 10 接菜单，L1a 先只有「换一个」「清空」）。
  - 不在焦点：内容压暗到 0.75（`ColorFiltered` 或半透明黑层，选便宜的那个），`CellBody(focused: false, onWake: () => state.focusCellN(n))`。
  - 焦点格：强调色 2 px 边框，编号用强调色。
  - 缩放 < 0.7（远端大小对格子大小）：角上小标「缩小了 · 点一下看清」，点了 = `focusCellN(n)` + `toggleLayoutZoom()`。
  - 空格子：中间一个「＋」和「放一个会话」，点了开 Task 10 的会话选择器（L1a 先用 `SessionSwitcher` 的列表包一层弹窗）。
  - 格子里的终端已结束：「已结束 · 重开」（Task 9 接上）。
  - `narrowStage(size)`：只画焦点格，不画标题条以外的东西。
  - 放大（`layoutZoom`）：只画焦点格，占满。

- [ ] **Step 1: 测试**（`wrap(child)` from `test/ui/helpers.dart`）
  - `quad paints four cells with numbers 1..4`
  - `focus cell has the accent border, others are dimmed`
  - `needs-you lamp shows on a dimmed cell`
  - `tap on a dimmed cell focuses it`
  - `small scale shows the 缩小了 badge`
  - `empty cell shows 放一个会话`
  - `narrow stage paints only the focus cell`
  - `zoom paints only the focus cell`
- [ ] **Step 2–4:** 跑、实现、跑。再跑 `test/ui/main_window_test.dart`，全过。
- [ ] **Step 5:** `git commit -m "feat(layout): layout stage with focus, dimming and small-scale badge"`

### Task 8: 临时查看条、快捷键、⌘T

**Files:**
- Create: `gui/lib/layout/peek_bar.dart`
- Modify: `gui/lib/ui/main_window.dart:351-376`（`CallbackShortcuts`）
- Modify: `gui/lib/ui/main_state.dart` —— `newTermFrom`（`:4055`）/ `openText`（`:4008`）后的切换走 `_route`；焦点格是空的就 `placeInCell(focusCell, 新 key)`（D21）。
- Test: `gui/test/layout/layout_keys_test.dart`、`gui/test/layout/peek_bar_test.dart`

**Interfaces:**
- Produces:
  - `class PeekBar extends StatelessWidget { PeekBar(MainState state); }` —— 舞台顶上一条：「临时查看 · <标题>」、「放进第 N 格 ▾」（列 1–4，有会话的写上它的标题，选了 = `placeInCell`，然后焦点到那一格）、「回到布局」（= `endPeek`）。Esc 也是回到布局。
  - `bool layoutShortcut(KeyEvent e, MainState s)` —— 处理了返回 true。mac：⌃⌘ + `PhysicalKeyboardKey.digit1..4` / `enter`；其他：Ctrl+Alt+Shift + 同样的物理键，`HardwareKeyboard.instance.isAltGraphPressed`（或右 Alt）为真就不算。只在 `s.loadedLayout != null` 时处理。
- 规则：⌃⌘[ / ⌃⌘] 照旧调 `step`（Task 4 已经让它在布局里按格子走）。别的 ⌃⌘ 组合不碰（Ghostty 的 ⌃⌘方向要传到远端）。

- [ ] **Step 1: 测试**
  - `ctrl-cmd-2 focuses cell 2 on mac`（`debugDefaultTargetPlatformOverride = TargetPlatform.macOS`）
  - `ctrl-alt-shift-3 focuses cell 3 on linux`
  - `altgr+3 is not a layout key on windows`
  - `ctrl-cmd-enter toggles zoom`
  - `keys do nothing without a layout`（不被吃掉，返回 false）
  - `ctrl-cmd-arrow is left alone`
  - `new term opens in peek; 放进第 2 格 places it and focuses 2`
  - `new term goes straight into an empty focus cell`
- [ ] **Step 2–4:** 跑、实现、跑。再跑 `test/ui/main_window_test.dart`、`test/ui/new_term_from_test.dart`。
- [ ] **Step 5:** `git commit -m "feat(layout): peek bar, cell shortcuts and ⌘T into an empty cell"`

### Task 9: 下拉里的布局区（L1a 部分）+ 重开

**Files:**
- Create: `gui/lib/layout/layout_card.dart`、`gui/lib/layout/layout_area.dart`
- Modify: `gui/lib/ui/session_switcher.dart` —— 列表最上面加 `LayoutArea(state)`（D4）。
- Modify: `gui/lib/ui/main_state.dart` —— `Future<void> reopenCell(int n)`。
- Test: `gui/test/layout/layout_area_test.dart`、`gui/test/ui/top_bar_test.dart`（原有的照过）、`gui/test/layout/layout_state_test.dart`（加重开）

**Interfaces:**
- Produces:
  - `class LayoutCard` —— 用 `SessionCard` 搭（`session_block.dart:177`，同一个实现，见 memory「One card, one implementation」）：标题 = `title` 或 `autoName`；第二行 = 「k 格 · 设备名…」；左边一个小网格缩略图；加载中的那张 `selected: true`。点了 = `loadLayout(id)` 并关下拉。
  - `class LayoutArea` —— 卡片一行（窄了就换行）+ 末尾「新建布局 ▾」（列五个预设，选了 = `newLayout(p)`）；加载了布局时多一个「不用布局」（= `unloadLayout`）。没有布局时只显示「新建布局 ▾」一个小按钮，不占地方。
  - `Future<void> reopenCell(int n)` —— 格子里的终端已结束：有标注（`entryFor(key)?.standby != null`）→ 走 `openStandby`（`:2016`）；没有 → `hub.openTerm(device, app: _launcherOf(device), from: 原终端 id)`（服务按它记下的目录开，记不得就在家目录开，提示同今天）。成功后 `placeInCell(n, 新 key)`。失败照今天的提示走（`newTermWords`）。外面套 `waits.run('正在重开终端…', ...)`。
- 规则：GUI 会话的格子不显示「重开」，显示今天 `DisconnectedStage` 的按钮。

- [ ] **Step 1: 测试**
  - `no layouts shows only 新建布局`
  - `新建布局 → 田字 adds a card and loads it`
  - `tapping a card loads that layout and closes the dropdown`
  - `不用布局 unloads and the stage is a single session again`
  - `reopen a labelled ended term goes through openStandby and the cell follows the new id`
  - `reopen an unlabelled ended term opens from the old id`（断言 `FakeTransport` 收到的 openTerm 带 `from`）
- [ ] **Step 2–4:** 跑、实现、跑。再跑 `test/ui/top_bar_test.dart`。
- [ ] **Step 5:** `git commit -m "feat(layout): layout area in the session dropdown and reopen ended terms"`

**L1a 合并点**：跑 Task 13 的门禁，按 CLAUDE.md 合并到本机 main：`merge: 布局第一期 a：分格、焦点、帧率、快捷键（feat/layout）`。

### Task 10: 格子的 ⋯ 编辑和会话选择器（L1b）

**Files:**
- Create: `gui/lib/layout/cell_menu.dart`、`gui/lib/layout/session_picker.dart`
- Modify: `gui/lib/layout/layout_stage.dart`、`gui/lib/ui/session_switcher.dart`（把列表部分抽成 `SessionList(state, onPick)`，两边共用）
- Test: `gui/test/layout/cell_menu_test.dart`

**Interfaces:**
- Produces:
  - 格子 `⋯`：「换一个…」（开 `SessionPicker`）、「左右切开」「上下切开」（格子满 4 个时变灰）、「和旁边合并」（只有一格时变灰）、「清空这一格」。
  - `Future<String?> showSessionPicker(BuildContext, MainState)` —— 返回 key；列表就是下拉里那份（同一个 `SessionList`）。
  - 分隔线：`dividers()` 的 `hit` 区可拖，拖动中实时改比例（不存），松手 `setRatio` 并存；双击回 0.5。
- [ ] **Step 1: 测试** `split from menu adds cell with lowest free number`、`split greyed at 4 cells`、`merge keeps the lower number`、`drag divider then release saves the ratio`、`double-click divider resets to 0.5`、`picker reuses the dropdown list`。
- [ ] **Step 2–4:** 跑、实现、跑。
- [ ] **Step 5:** `git commit -m "feat(layout): cell menu, session picker and draggable dividers"`

### Task 11: 布局卡片的 ⋯（L1b）

**Files:**
- Modify: `gui/lib/layout/layout_card.dart`、`gui/lib/layout/layout_area.dart`、`gui/lib/ui/main_state.dart`
- Test: `gui/test/layout/layout_area_test.dart`

**Interfaces:**
- Produces（`MainState`）：`void renameLayout(String id, String title, String note)`、`String copyLayout(String id)`（标题加「 副本」）、`void deleteLayout(String id)`（进 `gone`；删的是加载中的那个就 `unloadLayout`）、`void moveLayout(String id, int to)`。
- 卡片 `⋯`：「改标题和备注」（`LabelDialog`，经 `LabelEdit` 接，`session_block.dart:24/80`，同会话卡片，D11）、「复制一份」「删除」（`AskUserQuestion` 风格的确认：`showDialog` 两个按钮）。右键 = `⋯`。
- 卡片可拖动排序（`ReorderableListView` 或照现有拖动写法）。
- 「加入项目」**L1 不做**（属于 L2：要和项目页一起改）。
- [ ] **Step 1: 测试** `rename through the shared label dialog`、`copy adds 副本 after the original`、`delete the loaded layout unloads it`、`reorder persists across restart`。
- [ ] **Step 2–4:** 跑、实现、跑。
- [ ] **Step 5:** `git commit -m "feat(layout): rename, copy, delete and reorder layouts"`

### Task 12: 布局里的会话不能分离（L1b）

**Files:**
- Modify: `gui/lib/ui/main_state.dart:1610-1651`（`canToggleDetach`）、`gui/lib/embed/stream_menu.dart:494-498`
- Test: `gui/test/layout/layout_state_test.dart`

- 规则：`canToggleDetach` 在 key ∈ `layoutKeys` 时为 false；菜单那一项变灰，副标题「在布局里，不能分离」。⌃⌘D 和输入框的 `d` 同样不动。临时查看的会话照常能分离。
- [ ] **Step 1: 测试** `detach greyed for a session in a cell`、`peeked session can still detach`、`ctrl-cmd-d does nothing in a cell`。
- [ ] **Step 2–4:** 跑、实现、跑。
- [ ] **Step 5:** `git commit -m "feat(layout): sessions in a layout cannot be detached"`

### Task 13: 门禁和实机清单

- [ ] **Step 1:** `cd gui && ~/development/flutter/bin/flutter analyze` —— `No issues found!`
- [ ] **Step 2:** `cd gui && ~/development/flutter/bin/flutter test` —— 全过。
- [ ] **Step 3:** 在 `tasks/todo.md` 加「布局 L1 实机检查」，照设计文档 §8 的 1–12 抄，每条一行，加上：iPad 和安卓平板各开一个田字；Windows / Linux 的 Ctrl+Alt+Shift+数字；Ghostty 里 ⌃⌘方向键还能调分屏。
- [ ] **Step 4:** `git commit -m "docs(todo): layout L1 real-machine checks"`
- [ ] **Step 5:** 没改 `gui/android/`，不用跑 `build-android.sh`。按 CLAUDE.md 先 `git merge main`，再在 main 上 `git merge --no-ff feat/layout`，信息 `merge: 布局第一期 b：编辑和管理布局（feat/layout）`。

---

## Self-review

- 覆盖：§6.1 模型 → T1；§6.3 系统不换人 → T4；§6.4 焦点和入口 → T4、T8；§6.5 放大和临时查看 → T7、T8；§6.6 大小 → T5、T7；§6.7 帧率 → T5；§6.7a 分离 → T12；§6.8 编辑 → T10；§6.9 标题 → T9（规则名）、T11（改名框）；§6.10 下拉区 → T9、T11；§6.11 存储和合并 → T3（同步接线是 L2）；§6.12 窄屏 → T2、T7；D19 重开 → T9。项目归属（D18）和推荐标题是 L2 / L3，不在这里。
- 名字前后一致：`focusCellN`、`placeInCell`、`cellSize`、`tierOf`、`CellBody`、`asleep` / `onWake`、`layoutKeys`、`reopenCell`。
- 篇幅：计划比设计文档短，没有贴函数体。
