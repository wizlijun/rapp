# 项目 scope 重构 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 切到一个项目（或自由区）时，所有业务视图只显示 scope 里的东西，别的收成一行「其他 N」；卡片上用「#」贴项目；布局和独立窗口跟着 scope 走。

**Architecture:** 新建一个不依赖 `MainState` 的纯 Dart scope 层（`gui/lib/ui/scope.dart`：scope 值、一条东西贴了哪些项目、在不在 scope 里、按 scope 切成两段）。`MainState` 通过一个统一的入口改 scope，并在 scope 变化时发一次通知（`scopeEpoch` 加一）。各列表从 scope 层拿「里面 / 外面」两段，外面的交给一个通用组件 `OtherFold`（「其他 N」）。

**Tech Stack:** Flutter / Dart（`gui/`），macOS 原生 Swift（`gui/macos/Runner/`），Linux 原生 C++（`gui/linux/runner/`）。

**Spec:** `docs/superpowers/specs/2026-11-26-rapp-project-scope-refactor-design.md`（以它为准）；交互稿 `docs/superpowers/specs/2026-12-02-rapp-project-scope-mocks/project/*.dc.html`（结构和取舍，不是像素稿）。

## Global Constraints

- 所有命令在 worktree `/Users/bruce/git/rapp/.worktrees/project-scope` 里跑。Flutter：`export PATH=/Users/bruce/development/flutter/bin:$PATH`，在 `gui/` 下 `flutter analyze` 必须 0 issue，`flutter test` 全绿。
- 不改版本号（`gui/pubspec.yaml` 的 version、`rust/Cargo.toml`、`Cargo.lock`），不打 tag，不 push，不碰 `website/releases.json`。不改任何 `cfg(windows)` 的 Rust 代码。不读 `docs/archives/`。
- 用户看得到的文字：短中文，用屏幕上的词，不写内部名字。固定文字：「其他 N」、「其他 N 个项目」、「新项目…」、「<名字> 已移出 <项目> · 撤销」（撤销是按钮）、「↩ <上一个项目>」、「全部」、「自由区」。
- scope 只有三种：全部、项目 P、自由区。仍由 `currentProject` / `freeZone` 表示，不存盘、不同步。
- 判断规则（spec §3.2）：项目 P → 贴了 P 的在里面；自由区 → 没贴任何**现存**项目的在里面；全部 → 都在里面。
- 物理层永远不过滤：设备、`NeedKind.device`、`NeedKind.resource`、资源监控、日志、设置、托盘菜单。手动放进来的（固定的剪贴板条目、重启恢复的条目 `key == ''`）到处都显示，不进「其他」。
- 「其他 N」：列表最底下一行，N 是条目数；外面有"等你"的，前面一个小点（不闪）；没有边框、箭头、小节标题；点一下就地展开（展开部分照原样，整体降一级颜色），再点收起；外面一个都没有就不出现；**每次切 scope 都回到收起**；展开状态只在内存。
- 全部 scope：界面和现在一样，不出现任何「其他」行。没有任何项目时：顶栏没有范围菜单、卡片没有「#」、没有「其他」和小点、全景没有项目那一行。
- 每个任务的提交信息用中文前缀（`feat:` / `docs:` / `test:`），末尾加一行 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Rulings made while planning

- **快捷键**：spec 写的 macOS ⌃⌘[ 已经是「上一个会话」（`main_window.dart` 里 `prefixOf(bracketLeft) → step(-1)`）。保留会话的 ⌃⌘[ ⌃⌘]；「回到上一个项目」用 **⌃⌘⇧[**（macOS），Windows / Linux 按布局规格 D15 用 **Ctrl+Alt+Shift+[**，按物理键 `bracketLeft` 认，右 Alt（AltGr）不算。菜单那一行右边显示「⌃⌘⇧[」（非 macOS 显示「Ctrl+Alt+Shift+[」）。
- **专注**：代码里还没有专注模式，所以"专注时不显示小点"这次没有可接的开关，小点总是按规则显示。
- **顶栏"需要你"为 0**：在项目或自由区里，scope 里为 0 就不显示按钮（交互稿「平静：什么都不亮」）；全部 scope 和现在一样。
- **右键 / 长按卡片**：有项目时弹出「#」勾选清单，清单下面用分隔线接上原来的标题菜单项（改标题和备注…、还原、布局的复制一份 / 删除），这样改名入口不丢；没有项目时和现在一样只有原来的菜单。
- **布局格的会话选择器**（`session_picker.dart`）、托盘菜单：不按 scope 过滤（这是拿东西放进格子，不是换地方）。
- **侧栏会话页的「别处开着」「常用」**：同样按 scope 切，外面的并进同一行「其他 N」。
- **全部、自由区各记一个布局**：存在 `project_positions.json` 顶层 `"all": {"layout": "<id>"}`、`"free_zone": {"layout": "<id>"}`；项目的记在 `projects.<id>.layout`。`version` 仍是 1。全部和自由区：记下的布局还在就加载；项目 P：还在且还贴着 P 才加载。
- **点「其他」里的布局卡片**：和会话一样，先切到它的第一个项目（无标签 → 自由区），再加载。
- **展开降一级颜色**：用 `Opacity(0.6)` 包住展开部分（设计语言里没有现成的"降一级"令牌）。

## Review Focus

1. 一个会话同时在 A、B（Claude）：在 A、B 里都在 scope 里，它的"等你"在两边都算，「#」写「#2」。→ Task 1、Task 4、Task 8 测试。
2. 切 scope 后再切回来，所有「其他」都收起；不切 scope 时展开不被普通刷新冲掉。→ Task 3 测试。
3. 项目被删、输入历史记录里 `project.id` 对不上：这条不属于任何现存项目（自由区里算在里面）。→ Task 1、Task 11 测试。
4. 在 A 里取消一张卡片的 A：清单开着时它不动，关了才移到「其他」，撤销能加回去；台上的会话不离开 A。→ Task 8 测试。
5. 没有项目 → 建第一个项目：仍在全部，卡片出现「#」，没有「其他」；删掉最后一个，又都消失。→ Task 6、Task 8 测试。

---

### Task 1: scope 层纯函数

**Files:**
- Create: `gui/lib/ui/scope.dart`
- Test: `gui/test/ui/scope_test.dart`

**Interfaces:**
- Produces（后面所有任务用）：
  ```dart
  enum ScopeKind { all, project, freeZone }
  class Scope {
    const Scope.all(); const Scope.project(String id); const Scope.freeZone();
    final ScopeKind kind; final String? projectId;   // 值相等（== / hashCode）
    bool get filters => kind != ScopeKind.all;
  }
  /// 会话 key（device/app）贴了哪些项目 id，按 projects 的顺序。
  List<String> sessionTags(List<Project> projects, String key);
  /// 记录了产生时项目的东西（输入历史、剪贴板、传输）：project 非 null 时只算它（不存在于 projects 里就是 []），否则跟会话。
  List<String> recordTags(List<Project> projects, {String? project, required String sessionKey});
  /// 只认现存项目：scope 是 P → tags 含 P；自由区 → tags 里没有现存项目；全部 → true。
  bool inScope(Scope s, Iterable<String> tags, List<Project> projects);
  ({List<T> inside, List<T> outside}) splitScope<T>(Iterable<T> items, Scope s, List<Project> projects,
      Iterable<String> Function(T) tagsOf, {bool Function(T)? always});   // always(x) 为 true 的一律在 inside，保持原顺序
  /// 从「其他」里打开一个东西时 scope 切到哪：按 orderedProjects 顺序第一个贴着的现存项目，否则自由区。
  Scope scopeFor(Iterable<String> tags, List<Project> projects);
  ```
  只 import `workspace_store.dart` 和 `projects.dart`（`orderedProjects`），不 import `main_state.dart`。

- [ ] **Step 1: 写失败的测试** `scope_test.dart`：项目 A(id 'a', 成员 111/t1、111/claude)、B(id 'b', 成员 111/t2、111/claude，pinned)。断言：
  - `sessionTags(ps,'111/claude') == ['a','b']`，`sessionTags(ps,'111/t3') == []`
  - `inScope(Scope.project('a'), ['a','b'], ps)` 为 true，`inScope(Scope.project('a'), ['b'], ps)` false
  - `inScope(Scope.freeZone(), [], ps)` true；`inScope(Scope.freeZone(), ['gone'], ps)` true（删掉的项目不算）；`inScope(Scope.freeZone(), ['a'], ps)` false
  - `inScope(Scope.all(), ['a'], ps)` true
  - `recordTags(ps, project: 'a', sessionKey: '111/claude') == ['a']`；`project: 'gone'` → `[]`；`project: null, sessionKey: '111/t2'` → `['b']`
  - `splitScope` 在 `Scope.project('a')` 下把 [t1, t2, t3, pinned] 切成 inside [t1, pinned]（pinned 走 always）、outside [t2, t3]，顺序不变
  - `scopeFor(['a','b'], ps) == Scope.project('b')`（B 固定，排第一）；`scopeFor([], ps) == Scope.freeZone()`；`Scope.project('a') == Scope.project('a')`
- [ ] **Step 2:** `cd gui && flutter test test/ui/scope_test.dart` → FAIL（文件不存在）
- [ ] **Step 3:** 实现 `scope.dart`。
- [ ] **Step 4:** 同一命令 → PASS；`flutter analyze` 0 issue。
- [ ] **Step 5:** 提交 `feat: scope 层纯函数`。

### Task 2: MainState 接上 scope 层（统一入口、通知点、需要你分段、从外面打开）

**Files:**
- Modify: `gui/lib/ui/main_state.dart`（`switchProject`、`leaveProject`、`switchFreeZone`、`_leave`、`_followCurrentKey`、`deleteProject`、`_reloadProjectState`、`saveOpenAsProject`、`_stepWithin`、`freeZoneKeys`、`_inAnyProject`、`_nextAfterEnd`、`goToNeed`，以及 needs 附近）
- Test: `gui/test/ui/scope_state_test.dart`（新建，沿用 `main_state_test.dart` 的 setUp：`FakeTransport`、`HubClient`、hosts 111/222、`MainState(hub:, data: DataDir(tmp.path), prefs: UiPrefs(), clock:)`）

**Interfaces:**
- Consumes: Task 1 全部。
- Produces:
  ```dart
  Scope get scope;                       // 由 currentProject / freeZone 推出
  int get scopeEpoch;                    // 每次 scope 真的变了 +1（包括被 _followCurrentKey、deleteProject、relocate 改掉的）
  ValueListenable<Scope> get scopeChanges;   // 统一通知点（spec §7），值是新 scope
  List<String> tagsOfSession(String key);    // = sessionTags(projects, key)
  List<String>? tagsOfNeed(NeedItem n);      // session/app: target 是 key；terminal: '${n.device}/${n.target}'；device/resource: null（不归 scope 管）
  bool needInScope(NeedItem n);              // tagsOfNeed == null 或 inScope
  List<NeedItem> get scopedNeeds;            // needs 里在 scope 里的，原顺序
  List<NeedItem> get outsideNeeds;           // 其余
  bool projectWaiting(String id);            // 有 session/terminal/app 类 need 贴着项目 id
  bool get freeZoneWaiting;                  // 有这类 need 不贴任何现存项目
  bool get othersWaiting;                    // scope.filters 且 outsideNeeds 非空
  void openOutside(String key);              // §4.3：scope 切到 scopeFor(tagsOfSession(key))，停在 key（pos.last 记成 key）
  ```
  `needs` / `needCount` 保持全局不变（手机还在用）。

- [ ] **Step 1: 写失败的测试**（项目 A: t1, claude；B: t2, claude；t3 不归项目；用 `addMember(id, AppRef('111', b, b))` 建）：
  - `switchProject(a.id)` 后 `scope == Scope.project(a.id)`，`scopeEpoch` 加 1，`scopeChanges.value` 同值；再 `switchProject(a.id)` 不加。
  - `switchFreeZone()`、`leaveProject()` 各加 1；`deleteProject(a.id)`（当前是 A）加 1 且 `scope == Scope.all()`。
  - 在 A 里 `select('111/t3')`（`_followCurrentKey` 离开项目）→ scope 变全部，epoch 加 1。
  - 造一个 terminal need（hub termLists 里 `ps.state == 'blocked'`，参考 `needs_you_test.dart` 的造法）在 t2 上：在 A 里 `scopedNeeds` 不含它、`outsideNeeds` 含它、`othersWaiting` true、`projectWaiting(b.id)` true；切到 B 后 `scopedNeeds` 含它。
  - 离线设备的 need 在 A、B、自由区、全部都在 `scopedNeeds` 里。
  - 在 A 里 `openOutside('111/t2')` → `scope == Scope.project(b.id)`，`currentKey == '111/t2'`，`previousProject == a.id`；`openOutside('111/t3')` → 自由区。
  - 原有 `main_state_test.dart` / `back_step_test.dart` 的 scope 用例不改也全绿。
- [ ] **Step 2:** `flutter test test/ui/scope_state_test.dart` → FAIL。
- [ ] **Step 3: 实现。** 所有改 `currentProject` / `freeZone` 的地方经过一个私有入口（如 `_setScope(String? project, bool free)`），在里面比较新旧 scope、加 epoch、更新 `scopeChanges`。`_stepWithin`、`freeZoneKeys`、`_inAnyProject`、`_nextAfterEnd` 改成调 scope 层（行为不变）。`goToNeed` 遇到 scope 外的 session/terminal/app need：先按 `scopeFor` 切 scope 再走原来的打开逻辑。
- [ ] **Step 4:** `flutter test`（全量）全绿，`flutter analyze` 0 issue。
- [ ] **Step 5:** 提交 `feat: MainState 统一 scope 入口和通知点`。

### Task 3: 通用的「其他 N」组件

**Files:**
- Create: `gui/lib/ui/other_fold.dart`
- Test: `gui/test/ui/other_fold_test.dart`

**Interfaces:**
- Produces:
  ```dart
  class OtherFold extends StatefulWidget {
    const OtherFold({super.key, required this.count, required this.children, this.waiting = false,
        this.label, this.resetToken = 0, this.foldKey = 'other-fold'});
    final int count; final List<Widget> children; final bool waiting;
    final String? label;        // 默认「其他 $count」；全景传「其他 $count 个项目」
    final Object resetToken;    // 变了就回到收起（各处传 state.scopeEpoch）
    final String foldKey;       // 那一行的 Key(foldKey)；小点 Key('$foldKey-dot')
  }
  ```
  count == 0 时 build 出 `SizedBox.shrink()`。行高：手机 / 平板（触控）44，桌面 36；字用 `RappTokens` 的次要文字色、比正文小一号（参考交互稿 `.more`：13px、`--q` 色）。展开时 children 包在 `Opacity(opacity: 0.6)` 里，放在那一行**下面**。

- [ ] **Step 1: 写失败的测试**（用 `test/ui/helpers.dart` 的 `wrap`）：count 0 → 找不到 `Key('other-fold')`；count 3 → 有文字「其他 3」、找不到 children；点一下 → children 出现且祖先有 `Opacity` 0.6；再点 → 消失；`waiting: true` → 有 `Key('other-fold-dot')`；展开后用新的 `resetToken` 重建 → 收起；同一 token 重建 → 仍展开；`label: '其他 1 个项目'` 显示该文字。
- [ ] **Step 2:** `flutter test test/ui/other_fold_test.dart` → FAIL。
- [ ] **Step 3:** 实现（在 `didUpdateWidget` 里比较 `resetToken`）。
- [ ] **Step 4:** PASS；analyze 0 issue。
- [ ] **Step 5:** 提交 `feat: 通用的「其他 N」收起行`。

### Task 4: 会话列表（侧栏会话页、顶栏会话下拉 + 布局区）

**Files:**
- Modify: `gui/lib/ui/main_state.dart`（`groups` 只给 scope 里的；新增外面的那份）、`gui/lib/ui/sessions_tab.dart`、`gui/lib/ui/session_switcher.dart`、`gui/lib/layout/layout_area.dart`
- Test: `gui/test/ui/sessions_tab_test.dart`、`gui/test/layout/layout_area_test.dart`（追加用例）

**Interfaces:**
- Consumes: Task 2 `scope`、`scopeEpoch`、`tagsOfSession`、`openOutside`、`needInScope`；Task 3 `OtherFold`。
- Produces:
  ```dart
  List<SessionGroup> get groups;              // 只含 scope 里的 listed（全部 scope 时和现在一样）
  List<SessionEntry> get outsideEntries;      // listed 里 scope 外的，原顺序
  List<Layout> get scopedLayouts;             // layoutsInOrder 里 inScope(l.projects) 的
  List<Layout> get outsideLayouts;
  bool waitingOutside(Iterable<String> keys); // 这些 key 里有没有 outsideNeeds 的 session/app/terminal
  void openLayoutOutside(String id);          // scope 切到 scopeFor(layout.projects) 再 loadLayout(id)
  ```
  `sessionListGroups(state)`（会话下拉）也只给 scope 里的；`session_picker.dart` 用的那份不过滤（Ruling）。

- [ ] **Step 1: 写失败的测试**（spec §10 第 2 条场景：A: t1, claude；B: t2, claude；t3 不归项目；都开着）：
  - `SessionsTab` 在 A 里：看得到 t1、claude 的卡片，看不到 t2、t3；有「其他 2」；点开后 t2、t3 出现；点 t2 的卡片 → `s.scope == Scope.project(b.id)` 且 `s.currentKey == '111/t2'`。
  - 全部 scope：没有 `Key('other-fold')`，卡片和现在一样多。
  - 切到 A、展开「其他」、切到 B、再切回 A → 「其他」是收起的。
  - t2 有 terminal need 时，A 里的「其他」带小点。
  - 布局区（`layout_area_test.dart`）：布局 X 贴 A、Y 贴 B；在 A 里下拉布局区只有 X，Y 在下拉底部的「其他 N」里（N = 外面的会话 + 布局）；点 Y → 切到 B 并加载 Y。
- [ ] **Step 2:** 跑这两个测试文件 → FAIL。
- [ ] **Step 3: 实现。** 侧栏：group 列表 + 别处开着 + 常用都按 scope 切，外面的合起来放进最底下一个 `OtherFold`（`resetToken: state.scopeEpoch`），外面的会话卡片点击走 `openOutside`。下拉：`SessionList` 底部同样一个 `OtherFold`，外面的布局卡片在前、会话在后。
- [ ] **Step 4:** 全量 `flutter test` 全绿（改了 `groups` 的语义，修掉依赖旧语义的测试时只改到"在全部 scope 下"或改断言到 `outsideEntries`，不删用例）；analyze 0。
- [ ] **Step 5:** 提交 `feat: 会话列表和布局按 scope 收起其他`。

### Task 5: "需要你"按 scope

**Files:**
- Modify: `gui/lib/ui/needs_you.dart`
- Test: `gui/test/ui/needs_you_test.dart`（追加）

**Interfaces:**
- Consumes: Task 2 `scopedNeeds`、`outsideNeeds`、`scope`、`scopeEpoch`；Task 3 `OtherFold`。

- [ ] **Step 1: 写失败的测试**（spec §10 第 3、4、6 条）：
  - 在 A 里 t2 等你：按钮上没有 `Key('needs-count')`、按钮本身不显示（scope 里为 0，Ruling）；Claude 也等你 → 计数 1，列表里有 Claude 的行，底部「其他 1」，点开后有 t2 的行。
  - 切到 B：计数 2（t2 + Claude）。
  - 设备 m2 离线：A、B、自由区、全部里都直接在列表里，不进「其他」。
  - 全部 scope、没有任何 need：按钮和现在一样显示（绿灯无数字）。
  - 点「其他」里 t2 的行 → 切到 B（Task 2 的 `goToNeed`）。
- [ ] **Step 2:** `flutter test test/ui/needs_you_test.dart` → FAIL。
- [ ] **Step 3:** `_button` 用 `scopedNeeds` 算灯和数字；`scope.filters && scopedNeeds.isEmpty` 时返回 `SizedBox.shrink()`（`CornerPopover` 也不挂）。`_NeedsList` 先列 `scopedNeeds`，底部 `OtherFold(count: outsideNeeds.length, waiting: true, resetToken: scopeEpoch, children: 外面的行)`。
- [ ] **Step 4:** 全量测试绿、analyze 0。
- [ ] **Step 5:** 提交 `feat: 需要你只数 scope 里的`。

### Task 6: 顶栏范围菜单、小点、回到上一个项目的快捷键、第二行备注；改项目规格

**Files:**
- Modify: `gui/lib/ui/project_menu.dart`、`gui/lib/ui/top_bar.dart`、`gui/lib/ui/projects.dart`（`projectSubtitle`）、`gui/lib/ui/main_window.dart`、`gui/lib/layout/layout_keys.dart`（或新建 `gui/lib/ui/scope_keys.dart`，见 Step 3）、`gui/lib/embed/picture.dart` 和 `gui/lib/term/term_stage.dart`（若新键需要同样的调用点）
- Modify: `docs/superpowers/specs/2026-11-14-rapp-project-design.md`（开头加一行指向本规格；§7、§10 按本规格 §8 改）
- Test: `gui/test/ui/top_bar_test.dart`（project in the top bar 组）、`gui/test/ui/projects_test.dart`、`gui/test/layout/layout_keys_test.dart` 或新 `gui/test/ui/scope_keys_test.dart`

**Interfaces:**
- Consumes: Task 2 `projectWaiting`、`freeZoneWaiting`、`othersWaiting`、`scope`。
- Produces: `bool scopeShortcut(KeyEvent e, MainState s)`（处理 ⌃⌘⇧[ / Ctrl+Alt+Shift+[ → `backToPreviousProject()`，有上一个项目才返回 true）。

- [ ] **Step 1: 写失败的测试：**
  - 菜单行顺序：有上一个项目 A 时第一行 `Key('project-row-back')` 文字「↩ A」并带快捷键文字；然后按 `orderedProjects`（固定的在前）的项目行；然后「全部」「自由区」。没有上一个项目就没有返回行。不再有「上一个」trailing 文字。
  - 在 A 里 B 有等你：菜单里 `project-row-<b>` 有 `Key('project-dot-<b>')`；顶栏项目名旁有 `Key('project-menu-dot')`；没有外面的等你 → 两者都没有；全部 scope → 名字旁没有小点。
  - 点返回行 → `backToPreviousProject`。
  - 没有项目：`ProjectMenu` 不出现（保持）；建第一个项目后仍在全部（`s.scope == Scope.all()`），菜单出现。
  - `scopeShortcut`：macOS（`debugDefaultTargetPlatformOverride`）按 ctrl+meta+shift + 物理 `bracketLeft` → 回到上一个项目并返回 true；只按 ctrl+meta+[ → false（留给会话的 `step(-1)`）；Linux 按 ctrl+alt(左)+shift+[ → true，带 AltGr → false。
  - `projectSubtitle(e, ps, current: 'a')`：Claude 在 A 的备注为空、在 B 的备注「写文档」→ 结果不含「写文档」；current 为 null 时保持原规则。
- [ ] **Step 2:** 跑这些测试 → FAIL。
- [ ] **Step 3: 实现。** 名字旁小点：画在 `ProjectMenu` 按钮里，不改顶栏宽度算式。快捷键：照 `layoutShortcut` 的 `_chord()` 规则加 shift 判断（新键要求 shift 按下），在 `main_window.dart` 的 `Focus.onKeyEvent`、`picture.dart`、`term_stage.dart` 三个调用点和 `layoutShortcut` 并列调用。
- [ ] **Step 4:** 全量测试绿、analyze 0。
- [ ] **Step 5:** 改项目规格（开头一行「scope 相关以 `2026-11-26-rapp-project-scope-refactor-design.md` 为准」；§7 打扰改成本规格 §8 的说法；§10 不做里删掉"在别的工具里替用户切到对应的 workspace"，改成"以后做，方式见 scope 重构规格 §7"）。
- [ ] **Step 6:** 提交 `feat: 顶栏范围菜单改成项目名入口，加等你小点和回到上一个项目的快捷键`。

### Task 7: 全景只看 scope

**Files:**
- Modify: `gui/lib/ui/overview.dart`、`gui/lib/ui/overview_model.dart`
- Test: `gui/test/ui/overview_test.dart`、`gui/test/ui/overview_model_test.dart`

**Interfaces:**
- Consumes: Task 2 `scope`、`tagsOfSession`、`projectWaiting`；Task 3 `OtherFold`。
- Produces（overview_model，纯）：`({int active, int waiting, int idle}) scopeCounts(List<SessionEntry> entries)`——活动 = `Lamp.active`，等你 = `Lamp.waiting`，空闲 = `Lamp.idle`。

- [ ] **Step 1: 写失败的测试：**
  - 在 A 里：有 `Key('ov-scope-head')`，文字含「A」和「<n> 活动 · <n> 等你 · <n> 空闲」（数字为 0 的段也写，照交互稿）；设备墙只有有 A 成员的设备列，列里只有 A 的会话；底部「其他 1 个项目」，点开后有 `Key('ov-project-<b>')`，点它 → 切到 B。
  - 自由区：标题写「自由区」，只有不归项目的会话；外面是「其他 N 个项目」（N = 项目数）。
  - 全部 scope、没有项目：和现在一样（有 `_CountsRow`，没有 `ov-scope-head`）。
- [ ] **Step 2:** 跑测试 → FAIL。
- [ ] **Step 3: 实现。** 项目或自由区 scope 下：用 scope 标题行代替计数行和项目格那一层，墙用 scope 里的 entries 算 `deviceColumns` 并去掉没有会话的列，最后 `OtherFold(label: '其他 N 个项目', waiting: 外面任一项目或自由区 waiting)`，展开内容是现有的 `_ProjectCell`（外面的项目，自由区 scope 时是全部项目）。
- [ ] **Step 4:** 全量测试绿、analyze 0。
- [ ] **Step 5:** 提交 `feat: 全景只看当前 scope`。

### Task 8: 卡片上的「#」勾选清单；去掉旧的加入项目、存成项目

**Files:**
- Create: `gui/lib/ui/project_tags.dart`
- Modify: `gui/lib/ui/session_block.dart`（`SessionCard` 加 trailing 记号、右键 / 长按）、`gui/lib/layout/layout_card.dart`、`gui/lib/ui/main_state.dart`、`gui/lib/layout/layout_controller.dart`（改布局的 projects）、`gui/lib/embed/stream_menu.dart`、`gui/lib/ui/top_bar.dart`、`gui/lib/ui/main_window.dart`（底部撤销提示）
- Test: `gui/test/ui/project_tags_test.dart`（新）、`gui/test/ui/top_bar_test.dart`、`gui/test/embed/stream_menu_test.dart`

**Interfaces:**
- Consumes: Task 2 `scope`、`tagsOfSession`；Task 4 的 scope 切分（被"按住"的卡片要留在里面）。
- Produces:
  ```dart
  // main_state.dart
  void tagSession(String key, AppRef app, String projectId, bool on);   // addMember / removeMember
  void tagLayout(String layoutId, String projectId, bool on);           // 改 Layout.projects 并存盘、同步（经 LayoutControl）
  String? createAndTag(String name, {String? sessionKey, AppRef? app, String? layoutId}); // 建项目并贴上，返回 id；名字空返回 null；不切 scope
  void holdInScope(String cardId); void releaseHold(String cardId);     // cardId: 会话 key 或 'layout:<id>'；按住期间 scope 切分把它算在里面
  ({String text, VoidCallback undo})? get toast;                        // 底部提示，5 秒后自动清空
  // project_tags.dart
  class TagMark extends StatelessWidget { const TagMark({super.key, required this.count, required this.onTap, this.markKey}); } // 44×44；count 0 → '#' 用 t.line；1 → '#'；≥2 → '#$count'
  Future<void> showTagList(BuildContext context, Offset at, {required MainState state, String? sessionKey, AppRef? app,
      String? layoutId, List<RappMenuItem<Object>> extras = const [], Future<void> Function(Object value)? onExtra});
  ```

- [ ] **Step 1: 写失败的测试：**
  - 有项目时会话卡片右端有 `Key('tag-<keyPrefix>-<key>')`，Claude 的写「#2」，t3 写「#」且颜色是 `t.line`；没有项目时没有这个记号（spec §10 第 10a 条）。
  - 点 t3 的记号 → 清单按项目顺序列出 A、B，没有打勾；点 A → `projectsOf('111/t3')` 含 A，清单还开着，A 打勾；按 Esc → 关掉。
  - 在 A 里（「其他」展开）点 t3 记号勾上 A、关清单 → t3 出现在 A 的列表里。
  - 在 A 里点 t1 的记号取消 A：清单开着时 t1 仍在 A 的列表里；关掉后 t1 在「其他」里，底部出现「t1 已移出 A · 撤销」（名字用卡片标题）；点撤销 → t1 回到 A。台上的会话（currentKey == t1）取消 A 后 scope 仍是 A。
  - 清单末尾「新项目…」：输入「C」回车 → 建好 C、t3 贴上 C、scope 不变。
  - 布局卡片的记号：勾上 B → `Layout.projects` 含 B 的 id 并存盘。
  - 右键会话卡片（有项目）：弹出的是勾选清单，下面有「改标题和备注…」；没有项目时右键和现在一样。
  - 流中菜单和 ⋯ 菜单里再找不到 `Key('add-to-project')`、`Key('add-save-project')`（改掉 `top_bar_test.dart` :1179-1217 和 `stream_menu_test.dart` 里对应的旧用例，改成断言它们不存在）。
- [ ] **Step 2:** 跑测试 → FAIL。
- [ ] **Step 3: 实现。** 清单用 `Overlay`/`showDialog` 式的自建弹层（`showRappMenu` 只支持单选、点一下就关，不能用），行高 44，勾选行用 `Icons.check`，颜色和字体照 `showRappMenu` 的样子；点外面或 Esc 关；打开时 `holdInScope`，关时 `releaseHold`，并在"取消的是当前项目"时设置 `toast`。`toast` 在 `main_window.dart` 舞台底部居中显示（一行字 + 「撤销」按钮），5 秒后消失。从 `StreamMenu`/`StreamMenuAnchor` 删掉 `addTargets`、`onAddToProject`、`canSaveProject`、`onSaveProject` 和相关 UI；`saveOpenAsProject` 留给「项目」页用。
- [ ] **Step 4:** 全量测试绿、analyze 0。
- [ ] **Step 5:** 提交 `feat: 卡片上的 # 勾选项目，去掉菜单里的加入项目`。

### Task 9: 布局跟着 scope 换；改布局规格 D3、L2

**Files:**
- Modify: `gui/lib/ui/project_positions.dart`、`gui/lib/ui/main_state.dart`（`_setScope` 前后：记下旧 scope 的布局、加载新 scope 的布局）
- Modify: `docs/superpowers/specs/2026-11-30-rapp-layout-design.md`（D3 改成"布局跟着 scope 换，见 scope 重构规格 §4.5"；L2 里"加入项目、项目里的过滤和「其他 N 个」"标成由 scope 重构规格接手）
- Test: `gui/test/ui/project_positions_test.dart`、`gui/test/layout/layout_state_test.dart`（追加）

**Interfaces:**
- Produces:
  ```dart
  class ProjectPosition { String? last; DateTime? leftAt; String? layout; }
  class ProjectPositions { ProjectPosition all; ProjectPosition freeZone; ... }   // 文件顶层 "all" / "free_zone"，只存 layout
  ```
  文件形状：`{"version":1,"projects":{"<id>":{"last":…,"left_at":…,"layout":"<layoutId>"}},"all":{"layout":"<id>"},"free_zone":{"layout":"<id>"}}`；`layout` 不是字符串就当没有，不影响同一条的 `last`。

- [ ] **Step 1: 写失败的测试：**
  - positions 往返：三处 `layout` 写了能读回；旧文件（没有 `layout`、没有 `all`）照常读；`"layout": 3` 被忽略而 `last` 保留；`version` 仍写 1。
  - spec §10 第 8a 条：布局「B 双屏」贴 B，「A 四格」贴 A。在 B 里加载「B 双屏」；切到 A 时 A 上次用过「A 四格」 → 加载它；切回 B → 「B 双屏」回来，焦点格和离开时一样。A 从没加载过布局 → 单舞台（`loadedLayout == null`）。
  - A 记下的布局后来取消了 A 的标签 → 切到 A 时不加载。
  - 全部 scope：离开全部时记下的布局，回到全部时加载。
- [ ] **Step 2:** 跑测试 → FAIL。
- [ ] **Step 3: 实现。** 换 scope 时先把旧 scope 的 `loadedLayout?.id` 记下（没有布局就记 null），再按规则加载或 `unloadLayout()`；加载了布局时 `currentKey` 取布局的焦点格，否则照旧 `resumeKey`。
- [ ] **Step 4:** 全量测试绿、analyze 0。
- [ ] **Step 5:** 改布局规格 D3、L2。提交 `feat: 布局跟着 scope 换`。

### Task 10: scope 外的独立窗口藏起来

**Files:**
- Modify: `gui/lib/embed/session_port.dart`（新命令）、`gui/lib/embed/worker_session_port.dart`（`case 'hide_detached'`）、`gui/lib/ui/main_state.dart`（scope 变化时对每个 `rs.detached` 的会话下发）、`gui/test/fakes.dart`（`FakeSessionPort` 记录调用）
- Modify: `gui/macos/Runner/SessionPlugin.swift`、`gui/macos/Runner/DetachedWindow.swift`（`setHidden`：`orderOut(nil)` / `orderFront(nil)` 不抢焦点，并回报 `window_visible`）
- Modify: `gui/linux/runner/rapp_windows.cc`（同名方法：`gtk_widget_hide` / `gtk_widget_show`，回报 `window_visible`）
- Test: `gui/test/ui/main_state_test.dart` 的 embedded sessions 组（追加），`gui/test/embed/worker_session_port_test.dart`

**Interfaces:**
- Produces: `SessionPort.setDetachedHidden(Object sid, bool hidden)`；worker 发 `detachChannel.invokeMethod('set_detached_hidden', {'sid': sid, 'hidden': hidden})`，成功后 `_emit(WindowVisibleEvent(sid, !hidden))`（不依赖原生回报，原生回报重复也无害）。

- [ ] **Step 1: 写失败的测试**（`env(...)` 帮手，`fakeAsync`）：
  - t2（B）已分离：切到 A → `port` 收到 `setDetachedHidden(t2 sid, true)`；收到 `WindowVisibleEvent(sid,false)` 后它的 `sets(port, sid).last['fps'] == 0`；会话没关。切回 B 或全部 → `setDetachedHidden(sid, false)`。
  - Claude（A、B 都有）已分离：在 A、B 里都不藏。
  - 在 A 里取消台上独立窗口的 A（`tagSession`）→ 不藏；下一次切走再切回 A 时才藏。
  - 在 A 里从「其他」打开藏着的 t2（`openOutside`）→ 切到 B，`setDetachedHidden(sid, false)`。
  - worker：`set_detached_hidden` 调到通道并发出 `WindowVisibleEvent`。
- [ ] **Step 2:** 跑测试 → FAIL。
- [ ] **Step 3:** 实现 Dart 部分；再改 macOS 和 Linux 原生（窗口关掉仍是结束会话，不动）。
- [ ] **Step 4:** `flutter test` 全绿、analyze 0；`cd gui && flutter build macos --debug` 成功（编译 Swift）。Linux 原生在 macOS 上编不了：在报告里写明，并把 C++ 改动压到最小、照同文件现有 `raise` 的写法。
- [ ] **Step 5:** 提交 `feat: 不在当前 scope 的独立窗口藏起来`。

### Task 11: 输入历史记当前项目、剪贴板和传输记当前项目、两个列表收起其他；改输入历史规格

**Files:**
- Modify: `gui/lib/history/input_recorder.dart`（`SessionMeta.project`、`_common`）、`gui/lib/history/input_history.dart`（`InputEntry.projectId`）、`gui/lib/history/history_list.dart`、`gui/lib/ui/main_state.dart`（`_metaOf`、`replyMeta`、`addClips` / `transfer` 的 4 个调用点）、`gui/lib/ui/resources_state.dart`、`gui/lib/ui/resources_tab.dart`
- Modify: `docs/superpowers/specs/2026-11-14-rapp-input-history-design.md`（示例 JSON 和字段表加 `project`）
- Test: `gui/test/history/input_recorder_test.dart`、`gui/test/history/input_history_test.dart`、`gui/test/history/history_list_test.dart`、`gui/test/ui/resources_state_test.dart`、`gui/test/ui/resources_tab_test.dart`

**Interfaces:**
- Consumes: Task 1 `recordTags`、`splitScope`；Task 2 `scope`、`scopeEpoch`；Task 3 `OtherFold`。
- Produces:
  ```dart
  class SessionMeta { ... final ({String id, String name})? project; }   // toJson/fromJson 带 'project': {'id','name'}
  class InputEntry { String? get projectId; }                            // raw['project']['id']，不是字符串就 null
  class ClipEntry { final String? project; }  class TransferRow { final String? project; }
  ResourcesState.addClips(String key, Object sid, String source, List<ClipRow> rows, {String? project});
  ResourcesState.transfer(String key, Object sid, String source, TransferProgressEvent e, {String? project});  // 只在新建行时记
  InputHistoryList({..., bool Function(InputEntry)? inScope, Object resetToken = 0});   // 外面的进 OtherFold
  ```

- [ ] **Step 1: 写失败的测试：**
  - recorder：meta 带 `project: (id: 'a', name: 'A')` → 记录有 `"project": {"id":"a","name":"A"}`，`projects` 照旧，`v == 1`；`project: null` → 记录里没有 `project` 键。
  - MainState：在 A 里发送给 Claude → 写出的记录 `project.id == a.id`；在全部、自由区里没有 `project`。
  - `InputEntry.projectId`：有 / 没有 / 形状不对（`"project": "a"`）。
  - 列表（spec §10 第 5 条）：在 A 里打给 Claude 的一条，`inScope` 用 `recordTags(project: e.projectId, sessionKey: e.session)` → A 里直接显示，B 里在「其他 1」里；没有 `project` 的旧记录按会话现在的项目算；点「其他」里的条目插入 / 复制不切 scope。
  - resources：在 A 里从 Claude 来的剪贴板 `project == a.id`，在 B 的资源页在「其他」里；固定的条目（`pinned`）和恢复的条目（`key == ''`）在 A、B、自由区、全部都直接显示（spec §10 第 6b 条）；传输行同理按 scope 切。
- [ ] **Step 2:** 跑测试 → FAIL。
- [ ] **Step 3: 实现。** `_metaOf` / `replyMeta` 在写的那一刻读 `currentProject`（meta 是闭包，每次写时现取，正好）。资源页：剪贴板 `always: e.pinned || e.key.isEmpty`；剪贴板和文件各自底部一个 `OtherFold`（`foldKey` 分别 `other-clips`、`other-files`）；输入历史 `InputHistoryList` 底部 `other-history`。
- [ ] **Step 4:** 全量测试绿、analyze 0。
- [ ] **Step 5:** 改输入历史规格（示例加 `"project": {"id": "…", "name": "…"}`；字段表加一行：可省略；打字时 scope 是项目才写；读时按 id 认；`v` 仍是 1）。提交 `feat: 输入历史、剪贴板、传输记当前项目并按 scope 收起`。

### Task 12: 收尾：待办和全量检查

**Files:**
- Modify: `tasks/todo.md`（如有和项目 scope 相关的条目，标完成或改写；加一条"Linux 独立窗口藏起来需在 Linux 上验证"和"手机的项目过滤以后做（scope 层纯函数已可共用）"）

- [ ] **Step 1:** `cd gui && flutter analyze && flutter test` 全绿。
- [ ] **Step 2:** `cd rust && export PATH=$HOME/.cargo/bin:$PATH && cargo test --workspace --no-fail-fast`（已知 macOS 上 `rapp-svc-windows install::tests::cleanup_user_mode_leftovers_works_even_after_run_value_already_removed` 会失败，其余全绿）和 `cargo clippy --workspace --all-targets -- -D warnings`。
- [ ] **Step 3:** 提交 `docs: 待办更新（项目 scope）`。
