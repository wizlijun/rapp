# 卡片统一菜单 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 所有卡片（8 种）和设备栏标题、折起竖条：单击进会话（竖条是展开）；「⋯」、长按、右键、读屏都打开同一个菜单，默认项排第一；项目段「显示在：所有项目 / 选中的项目」直接放在菜单里；卡片上的「#」去掉。

**Architecture:** 只改 Dart（`gui/`）。新文件 `gui/lib/ui/card_menu.dart` 放菜单的描述（`CardMenu`、`CardMenuAction`）、弹出（`showCardMenu`）和手势包装（`CardGestures`）；项目段由 `project_tags.dart` 现有的 `_TagList` 改成 `ProjectSection`，目标抽成 `ProjectTarget`（会话 / 布局 / 设备）。「所有项目」存在 `projects.json` 的 `e:`（会话）、`a:`（设备）条目和布局的 `all-projects` 标记里，只经 `MainState` 读写，`scope.dart` 的 `inScope` 认它。各种卡片只交一份 `CardMenu`，不自己接手势、不自己弹菜单。

**Tech Stack:** Flutter / Dart，flutter_test。

**Spec:** `docs/superpowers/specs/2026-12-11-rapp-card-menu-design.md`（和旧规格冲突处以它为准）。

## Global Constraints

- 在 worktree `/Users/bruce/git/rapp/.worktrees/card-menu`（分支 `feat/card-menu`）里做。只改 `gui/` 和最后的 `tasks/todo.md`；中心服务、被控端、协议、Rust 不动。不改版本号、不打 tag、不 push。
- 一处实现：手势（单击、长按带轻震、右键、读屏动作、「⋯」44×44 点击区）只在 `CardGestures`；菜单只有 `showCardMenu`；项目段只有 `ProjectSection`（由 `_TagList` 长出来，不另写一份勾选列表）。
- 界面上的字照抄规格：「改标题和备注…」「还原」「详情…」「打开」「启动」「复制一份」「删除…」「下岗…」「断开」「设置…」「显示在」「所有项目」「选中的项目」「自由区」（用 `MainState.freeZoneLabel`）「新项目…」「建立」「显示在 ▸」；收起时右边小字「所有项目」/「〈项目名〉」/「N 个项目」/「自由区」；「设备离线，连上后再改」；读屏自定义动作「菜单」；设备栏：「创建 Host…」「唤醒 〈名字〉」「Host · 〈名字〉」「〈名字〉正在起来」「〈名字〉没起来 · 打开设置」「重连」「改名…」「组件…」「终端 app…」「折叠」「展开」。提示条照旧「〈名字〉 已移出 〈项目〉」+「撤销」。新项目对话框只用已有的字：提示「新项目的名字」、按钮「取消」「建立」，不加标题。
- 尺寸和数：「⋯」点击区宽 44、从卡片下沿往上 44（卡片不到 44 高就是整张卡高），叠在卡片右下角、不参与排版；「⋯」图形 `Icons.more_horiz` 18、`t.muted`，画在第二行最右边；标题可用宽度和没有菜单时一样；宽窗口（≥ `cardDetailSheetBelow` = 600）菜单贴着点的位置弹出、宽 280，窄屏从底部升起；预览标题最多 2 行、第二行最多 2 行、备注 1 行、省略号、不能滚；项目多于 6 个（`projectsInlineMax = 6`，不算自由区）收成「显示在 ▸」。
- 存法：会话 `e:<会话 key>` 值 `{device, bundle, name}`；设备 `a:<设备号>` 值 `{device}`；布局在 `Layout.projects` 里放 `allProjectsTag = 'all-projects'`。`Workspace.toJson`（版本 1 文件）不写它们。
- 轻震：长按打开菜单时，仅 iOS / Android 上 `HapticFeedback.lightImpact()`。
- 颜色只取 `RappTokens`；红字行用 `t.danger`；默认项和别的行同样式（不加粗、不写「长按」）。
- 机器共用：flutter 在 `~/development/flutter/bin`（不在 PATH）。命令一律 `cd gui && nice -n 19 ~/development/flutter/bin/flutter test <文件>`、`nice -n 19 ~/development/flutter/bin/flutter analyze`；同时最多 1–2 个重任务；整套测试只在 Task 9 跑一次。
- 每个任务结束：本任务列出的测试文件全过，`flutter analyze` 没有新问题，提交。提交信息最后一行：`Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. **菜单开着时卡片没了**（会话关了、范围变了、列表重排）：点动作照样做（改标题弹框、下岗问一句），不崩、不静默丢掉。→ Task 2 `card_gone_action_still_runs`。
2. **设备离线 / 标注表还没到 / 老设备没有标注**：菜单照样打开；离线时标注两行灰、下面「设备离线，连上后再改」；没有标注数据时默认项退成「详情…」，不出一个点了没反应的「改标题和备注…」。→ Task 2 `offline_rows_grey_with_caption`、Task 4 `no_label_table_detail_first`。
3. **在卡片里的控件上长按、点按**（「不锁屏」的说明、「断开」「看记录」按钮）：控件自己的手势赢，不弹卡片菜单、不进会话。→ Task 4 `inner_controls_keep_their_gestures`。
4. **`projects.json` 里坏的或陌生的 `e:`/`a:` 条目**（缺字段、值不是对象、会话早没了）：读时跳过，不报错、不让别的项目丢；只剩旧条目的会话不会凭空出现在列表里。→ Task 1 `malformed_items_skipped`、`stale_everywhere_adds_nothing`。
5. **用「选中的项目」离开当前范围**（在项目 A 里把「所有项目」的卡改回「选中的项目」且没勾 A）：关菜单时提示「… 已移出 A」，「撤销」恢复成「所有项目」。→ Task 3 `back_to_chosen_leaves_scope_with_undo`。

---

### Task 1: 「所有项目」的数据和范围规则

**Files:**
- Modify: `gui/lib/ui/scope.dart`、`gui/lib/ui/workspace_store.dart`（`Workspace`）、`gui/lib/state/workspace_sync.dart`（`workspaceItems`、`workspaceOf`、文件头注释）、`gui/lib/ui/main_state.dart`（约 846、3332、3728–3756、7981–8009、8353–8375、8670–8710、8839–8845，和 `_open` / `_openEmbedded` 里 `final project = tagCurrentProject ? currentProject : null` 两处，约 6353、6570）
- Test: `gui/test/ui/scope_test.dart`、`gui/test/state/center_sync_test.dart`（`workspace` 组）、`gui/test/ui/scope_state_test.dart`

**Interfaces:**
- Produces:
  - `scope.dart`：`const allProjectsTag = 'all-projects';`；`List<String> sessionTags(List<Project> projects, String key, {Set<String> everywhere = const {}})`（顺序：项目 id、`freeZoneTag`、`allProjectsTag`）；`inScope` 遇到 `allProjectsTag` 对任何范围返回 true；`recordTags(..., {Set<String> everywhere = const {}})`、`recordTagger(projects, {Set<String> everywhere = const {}})` 只在 `project == null`（按会话算）时用它。`hasProject`、`scopeFor` 不认 `allProjectsTag`（它不是项目）。
  - `Workspace`：新字段 `final List<AppRef> everywhere`、`final List<String> everywhereDevices`（构造参数可选，默认空表）。`toJson` / `fromJson` 不变。
  - `workspace_sync.dart`：`workspaceItems` 加 `MapEntry('e:${a.key}', _favJson(a))`、`MapEntry('a:$d', {'device': d})`；`workspaceOf` 读回，值读不通的条目跳过（`e:` 照 `f:` 用 `Workspace.fromJson` 包一层 try；`a:` 照 `z:`）。
  - `MainState`：
    - `bool isEverywhere(String cardId)`：`layout:<id>` 看 `Layout.projects` 有没有 `allProjectsTag`；否则看 `workspace.everywhere` 有没有这个 key。
    - `void setEverywhere(String cardId, bool on, {AppRef? app})`：布局改 `_layout.setProjects`（只加 / 去 `allProjectsTag`，别的标记不动）后 `notifyListeners`；会话增删 `workspace.everywhere` 后 `_saveWorkspace()`。开时 `app` 缺省取 `appRefOf(entryOfKey(cardId))`，两者都没有就什么都不做。没变化不保存。
    - `bool deviceEverywhere(String id)`、`void setDeviceEverywhere(String id, bool on)`（`workspace.everywhereDevices`，照 `setDeviceFreeZone`）。
    - `tagsOfSession(key)` 传 `everywhere: {for (final a in workspace.everywhere) a.key}`；`historyScope` 的 `recordTagger` 同样传。
    - `deviceInScope(id)`：`deviceEverywhere(id)` 为真就是 true。
    - `projectWaiting(id)` 改成 `tags != null && inScope(Scope.project(id), tags, projects)`。
    - `_scopeKeys`：项目范围里，项目自己的成员之后接上 `listed` 里「所有项目」且不是成员的 key（前后切换也走得到它们）。
    - 自动贴当前项目：新私有 `String? _projectFor(String key, bool tagCurrentProject) => tagCurrentProject && !isEverywhere(key) ? currentProject : null`，用在 `openStandby` 已停止分支（key = `e.key`）、`_open`、`_openEmbedded`（key = `'$id/$app'`）。已停止的「所有项目」卡重开成新终端时，新 key 也 `setEverywhere(newKey, true, app: AppRef(e.id, term, shown))`。

- [ ] **Step 1: 写失败的测试**
  - `scope_test.dart` 加 `all_projects_tag`：`inScope(const Scope.project('a'), [allProjectsTag], ps)`、`inScope(const Scope.freeZone(), ['a', allProjectsTag], ps)`、`inScope(const Scope.all(), [allProjectsTag], ps)` 都是 true；`sessionTags(ps, '111/t3', everywhere: {'111/t3'})` == `[allProjectsTag]`；`sessionTags(ps, '111/claude', everywhere: {'111/claude'})` == `['a', 'b', allProjectsTag]`；`hasProject([allProjectsTag], ps)` false；`scopeFor([allProjectsTag], ps)` == `Scope.freeZone()`；`recordTagger(ps, everywhere: {'111/t3'})(null, '111/t3')` 含 `allProjectsTag`，`('a', '111/t3')` == `['a']`。
  - `center_sync_test.dart` `workspace` 组：
    - `everywhere_items_round_trip`：`Workspace(everywhere: [AppRef('111', 't1', 'T1')], everywhereDevices: ['222'])` 的 `workspaceItems` 里有 `'e:111/t1'` → `{'device': '111', 'bundle': 't1', 'name': 'T1'}`、`'a:222'` → `{'device': '222'}`；`stamp` 进 `KeyedDoc` 再 `workspaceOf` 得回同样的两表。
    - `malformed_items_skipped`：items `'e:x'` 值 `'junk'`、`'e:y'` 值 `{'device': ''}`、`'a:z'` 值 `{}`、外加一个正常项目 → `workspaceOf` 不抛错，两表为空，项目还在。
    - `older_save_drops_them`（规格 §5.1 兼容）：带 `e:` 的 doc 再按旧版的条目（`workspaceItems(Workspace(projects: 原项目))`，不含 `e:`）`stamp` 一次 → `gone` 有 `'e:111/t1'`，`workspaceOf` 的 `everywhere` 空，项目成员不变。
  - `scope_state_test.dart`：
    - `everywhere_session_in_every_scope`：t1 在 A；`setEverywhere('111/t3', true, app: …)`；在 A、之后新建的 C、自由区、全部，`splitByScope(s.listed, (e) => e.key).inside` 都含 t3；`isEverywhere` true；同一数据目录新建一个 `MainState` 读回仍是 true；关掉后 t3 只在自由区，`projectsOf('111/t3')` 没变。
    - `stale_everywhere_adds_nothing`：`setEverywhere('111/gone', true, app: AppRef('111', 'gone', 'gone'))` → `s.listed` 里没有 `111/gone`。
    - `everywhere_layout`：A 里 `newLayout`；`setEverywhere('layout:<id>', true)` → `projects` == `[A, allProjectsTag]`，B 范围的 `scopedLayouts` 有它；关掉只去掉标记。
    - `everywhere_device`：`setDeviceEverywhere('222', true)` → 项目 B、自由区里 `deviceInScope('222')` 都 true，`projectsOfDevice('222')` 不变；关掉回原样；存盘后读回仍在。
    - `open_everywhere_not_tagged`：A 范围里，常用 `111/notes` 设「所有项目」后 `openFavorite` → `projectsOf('111/notes')` 为空。
- [ ] **Step 2:** 跑 `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/scope_test.dart test/state/center_sync_test.dart test/ui/scope_state_test.dart` → 新测试失败（`allProjectsTag` 未定义等）。
- [ ] **Step 3:** 按 Interfaces 实现。
- [ ] **Step 4:** 同上命令全过；`flutter analyze` 无新问题。
- [ ] **Step 5:** 提交 `feat(gui): 「所有项目」的存法和范围规则（e:/a: 条目、all-projects 标记）`。

### Task 2: `card_menu.dart`——菜单描述、弹出、手势包装

**Files:**
- Create: `gui/lib/ui/card_menu.dart`
- Test: `gui/test/ui/card_menu_test.dart`

**Interfaces:**
- Consumes: `CardDetail`、`showCardDetail`、`cardDetailSheetBelow`（`card_detail.dart`）；`LabelEdit`、`LabelDialog`（`session_block.dart`，互相 import 可以）。
- Produces（都在 `card_menu.dart`）：
  - `class CardMenuAction { const CardMenuAction({required Key key, required String label, required Future<void> Function(BuildContext context, Offset at) onPick, bool enabled = true, Widget? lead}); }`
  - `class CardMenu { const CardMenu({CardDetail? detail, CardMenuAction? primary, List<CardMenuAction> actions = const [], List<CardMenuAction> destructive = const [], LabelEdit? labels, bool offerDetail = true}); }`（Task 3 加 `ProjectTarget? projects`）
  - `({List<CardMenuAction> first, List<CardMenuAction> own, List<CardMenuAction> notes, List<CardMenuAction> danger}) cardMenuGroups(CardMenu m)`：`first` = `[primary]`；`own` = `actions`；`notes` = `labelActions(labels)` + （`offerDetail && detail != null` 时）`detailAction(detail)`，去掉和 `primary.key` 相同的；`danger` = `destructive`。
  - `CardMenuAction labelEditAction(LabelEdit e)`（key `'label-edit'`，弹 `LabelDialog`，`enabled: !e.offline`）；`List<CardMenuAction> labelActions(LabelEdit? e)`（再加 `'label-reset'`「还原」，有标注时才有，做的事照现在 `onLabelPick` 的 reset 分支）；`CardMenuAction detailAction(CardDetail d)`（key `'menu-detail'`「详情…」→ `showCardDetail(c, d, at: at)`）；`CardMenuAction openAction(String verb, VoidCallback onTap, {bool enabled = true})`（key `'menu-open'`）。
  - `Future<void> showCardMenu(BuildContext context, Offset at, CardMenu menu, {bool preview = true})`：根 key `'card-menu'`。宽窗口：自己的 `PopupRoute`（无底色，点外面、Esc 关；定位照 `project_tags.dart` 的 `_At` 搬过来），宽 280；窄屏 `showModalBottomSheet(showDragHandle: true, isScrollControlled: true)`，外面包一层 Esc → `Navigator.maybePop`。布局：预览（固定）、细线、其余行放在可滚的部分；组之间细线，空组不画。点动作行：先 pop，再以 `context.mounted ? context : Navigator 的 context` 调 `onPick(ctx, at)`。离线时标注行后接一行小字「设备离线，连上后再改」。打开时焦点在第一行；上下键走、回车选、Esc 关。
  - `class CardPreview extends StatelessWidget { const CardPreview(this.detail, {super.key}); }`：key `'card-menu-preview'`；标题 `maxLines: 2`（key `'card-menu-preview-title'`）、`detail.lines.second` `maxLines: 2`（`'card-menu-preview-second'`）、备注 `maxLines: 1`（`'card-menu-preview-note'`），都 `TextOverflow.ellipsis`；里面没有 `Scrollable`。
  - 行：高 44；默认项和普通行同一样式；`danger` 组文字 `t.danger`；勾选行 `Semantics(checked: …)`。
  - `const cardMoreSize = 44.0;`；`Key moreKeyOf(Key frameKey)`：`ValueKey<String>` 的值去掉开头的 `frame-` 再加 `more-`（`'frame-block-m1/a'` → `'more-block-m1/a'`，`'host-card-m1'` → `'more-host-card-m1'`）。
  - `class CardMoreGlyph extends StatelessWidget`：宽 `cardMoreSize - 2` 的格子里居中的 `Icons.more_horiz` 18 `t.muted`，`ExcludeSemantics`。卡片自己把它放在第二行最右边。
  - `class CardGestures extends StatelessWidget { const CardGestures({super.key, required Widget child, required String label, VoidCallback? onTap, CardMenu? menu, Key? moreKey, Key? tapKey, bool selected = false, BorderRadius? radius, bool more = true}); }`：
    - `Semantics(container, button: onTap != null, selected, label, onTap, onLongPress: 打开菜单, customSemanticsActions: {CustomSemanticsAction(label: '菜单'): 打开菜单})`，菜单为 null 时这两项不给；读屏打开的位置是卡片中心。
    - 右键 `onSecondaryTapUp` → `showCardMenu(..., preview: false)`；长按 `onLongPressStart` → 轻震（仅 iOS / Android）+ `showCardMenu` 于手指处。
    - `onTap != null` 时 child 外包 `Material(transparency) + InkWell(key: tapKey, onTap, borderRadius: radius)`；为 null 时不加 InkWell（正在被接入的卡「卡上唯一的墨水是断开」要成立）。
    - `more && menu != null` 时叠一块点击区：`Positioned(top: 0, bottom: 0, right: 0, width: cardMoreSize, child: Align(alignment: Alignment.bottomCenter, child: SizedBox(key: moreKey, width: cardMoreSize, height: cardMoreSize, child: GestureDetector(behavior: opaque, onTapUp: …))))`（`Align` 让高度自动截到卡片高）；点了在点击区中心弹菜单；`ExcludeSemantics`；不用 InkWell。

- [ ] **Step 1: 写失败的测试** `card_menu_test.dart`（宽 1000 的 `wrap`，除非注明）：
  - `groups_in_order`：primary A、actions [B]、有标注的 `LabelEdit`、detail、destructive [D] → `first` [A]，`own` [B]，`notes` 的 key 为 `label-edit, label-reset, menu-detail`，`danger` [D]。
  - `primary_not_repeated`：primary 为 `labelEditAction(e)` → `notes` 没有 `label-edit`；primary 为 `detailAction(d)` → 没有 `menu-detail`；`offerDetail: false` → 没有 `menu-detail`。
  - `rows_order_and_danger_last_red`：打开后各行 dy 递增为 A、B、改标题和备注…、还原、详情…、D；D 最后、颜色 `t.danger`；A 的 `fontWeight` 和 B 相同；没有含「长按」的文字。
  - `offline_rows_grey_with_caption`：`offline: true` → 点 `label-edit` 不弹框，有「设备离线，连上后再改」。
  - `preview_fixed_lines`：标题、第二行、备注各 300 字 → 三个 Text 的 `maxLines` 为 2、2、1，`overflow` 省略号；`find.ancestor(of: preview, matching: find.byType(Scrollable))` 找不到。
  - `detail_opens_full_detail`：点 `menu-detail` → `card-menu` 没了，`card-detail` 出来，`card-detail-title` 的 `maxLines` 为 null。
  - `action_closes_then_runs`：B 的 `onPick` 里断言 `find.byKey(Key('card-menu'))` 找不到，并收到 `at`。
  - `card_gone_action_still_runs`：`ValueNotifier<bool>` 控制卡片在不在；长按开菜单后把卡片拿掉，点「改标题和备注…」→ `LabelDialog` 出现。
  - `narrow_is_bottom_sheet`：宽 400 → 有 `BottomSheet`，Esc 关得掉；宽 1000 → 没有。
  - `gestures`：56 高的卡：单击 → onTap 1 次、没菜单；右键 → 有 `card-menu` 没有 `card-menu-preview`；长按 → 有预览；`debugDefaultTargetPlatformOverride = TargetPlatform.iOS` 时长按，`SystemChannels.platform` 记到 `HapticFeedback.vibrate`；`moreKey` 的 rect 为 44×44、右下角与卡片右下角重合；点它 → 菜单、onTap 仍 0；30 高的卡点击区为 44×30。没有 menu → 没有点击区，长按、右键什么都不做。
  - `semantics`：`ensureSemantics`；卡片节点有自定义动作「菜单」；对它做 `SemanticsAction.longPress` → 菜单打开。
  - `keyboard`：右键打开后按下键、回车 → B 的 `onPick` 被调；再开，Esc → 关。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/card_menu_test.dart` → 失败（文件不存在）。
- [ ] **Step 3:** 按 Interfaces 实现 `card_menu.dart`。
- [ ] **Step 4:** 同一命令通过；`flutter analyze` 无新问题。
- [ ] **Step 5:** 提交 `feat(gui): 卡片统一菜单 showCardMenu 和手势包装 CardGestures`。

### Task 3: 项目段——`_TagList` 长成 `ProjectSection`

**Files:**
- Modify: `gui/lib/ui/project_tags.dart`（`_TagList` → `ProjectSection`；新增 `ProjectTarget`、`withProjectHold`、`projectsSummary`、`askNewProjectName`；删 `_TagListRoute`、`_At`；`showTagList` / `showDeviceTagList` 暂改成调 `showCardMenu` 的薄壳，Task 8 删）、`gui/lib/ui/card_menu.dart`（`CardMenu.projects`，在第 3 组和红字组之间画 `ProjectSection`，开着期间套 `withProjectHold`）
- Test: `gui/test/ui/project_tags_test.dart`、`gui/test/ui/overview_test.dart`（只改设备「⋯」→ 项目那个测试里「新项目…」的几行）

**Interfaces:**
- Consumes: Task 1 的 `isEverywhere` / `setEverywhere` / `deviceEverywhere` / `setDeviceEverywhere` / `allProjectsTag`；Task 2 的 `CardMenu`、`showCardMenu`。
- Produces（`project_tags.dart`）：
  - `class ProjectTarget`：构造 `ProjectTarget.session(MainState state, String key, AppRef app)`、`.layout(MainState state, String layoutId)`、`.device(MainState state, String deviceId)`；成员 `String get cardId`（会话 key / `layout:<id>` / `device:<id>`）、`List<String> tags()`（完整标签：项目 id、`freeZoneTag`、`allProjectsTag`；设备是 `projectsOfDevice` + 自由区勾 + 「所有项目」）、`bool get everywhere`、`void setEverywhere(bool on)`、`void tick(String projectId, bool on)`、`bool Function()? get freeOn`（设备：`deviceInFreeZone`；卡片：null）、`void setFree(bool on)`、`String? create(String name)`、`bool get holds`（会话、布局 true，设备 false）。`tick` / `create` 保留现在 `showTagList` 里的「原来在自由区、加第一个项目时自由区勾留着」规则。
  - `Future<void> withProjectHold(ProjectTarget? target, String name, Future<void> Function() body)`：`holds` 时 `holdInScope(cardId)`，`body` 完再 `releaseHold`；之前在当前范围（`scope.filters && inScope(scope, tags())`）、之后不在 → `showToast('$name 已移出 〈项目名 或 自由区〉', undo)`。`undo`：原来是「所有项目」现在不是 → `setEverywhere(true)`；否则照现在（`restoreMember` / `tagLayout(at:)` / `tick` / `setFree(true)`）。`name` 照现在 `_cardName`。
  - `class ProjectSection extends StatefulWidget { const ProjectSection({super.key, required ProjectTarget target, bool expanded = false}); }`：随 `MainState` 重画。行和 key：小标题「显示在」`'menu-projects-title'`；「所有项目」`'menu-everywhere'`（勾 `'menu-everywhere-on'`）；「选中的项目」`'menu-chosen'`（勾 `'menu-chosen-on'`）；选「选中的项目」时接着：各项目 `'tag-row-<id>'` / `'tag-on-<id>'`、自由区 `'tag-row-free-zone'` / `'tag-on-free-zone'`（可点条件照现在）、「新项目…」`'tag-new'`。选「所有项目」时项目列表不画，原来的勾不动。`!expanded` 且项目多于 `projectsInlineMax` 时整段只有一行 `'menu-projects-more'`：「显示在 ▸」+ 右边小字 `'menu-projects-summary'`；点它：宽窗口在这行右边再弹一层（内容 `ProjectSection(expanded: true)`），窄屏在同一个底部面板里换成下一页（顶上一个返回箭头，读屏用 `MaterialLocalizations.backButtonTooltip`）；右键头进、左键头回。点选、勾选不关菜单。
  - `const projectsInlineMax = 6;`；`String projectsSummary(List<String> tags, List<Project> projects)`：有 `allProjectsTag` →「所有项目」；现存项目 0 个 →「自由区」；1 个 → 项目名；≥2 →「N 个项目」。
  - `Future<String?> askNewProjectName(BuildContext context)`：`AlertDialog`，无标题；`TextField` key `'tag-new-name'`、提示「新项目的名字」、回车 = 建立；按钮「取消」`'tag-new-cancel'`、「建立」`'tag-new-ok'`；空名字不关。「新项目…」行拿到名字后 `target.create(name)`，菜单还在。
  - `CardMenu` 加 `final ProjectTarget? projects;`；`MainState.projects` 为空时不画项目段。

- [ ] **Step 1: 写失败的测试**（`project_tags_test.dart` 新组 `menu project section`，用现有 `scoped()`；菜单用 `showCardMenu(tester.element(find.byType(SessionsTab)), Offset(10, 10), CardMenu(projects: ProjectTarget.session(s, '111/t3', AppRef('111', 't3', 't3'))))` 打开，宽 360 即底部面板）：
  - `either_or`：有「显示在」「所有项目」「选中的项目」，`menu-chosen-on` 在；勾 A → 点「所有项目」→ `s.isEverywhere('111/t3')`，`tag-row-<A>` 没了，`card-menu` 还在；点「选中的项目」→ `tag-on-<A>` 回来，`projectsOf('111/t3')` 一直是 [A]。
  - `new_project_dialog`：点 `tag-new` → 对话框里 `tag-new-name`；输入 C、点 `tag-new-ok` → 项目 C 建好、`tag-on-<C>` 在、`card-menu` 还在、`s.scope` 没变。
  - `more_than_six_collapses`：共 7 个项目 → 只有 `menu-projects-more`，文字「显示在 ▸」，summary「自由区」；没有 `tag-row-*`；点开 → `tag-row-*` 都在；正好 6 个 → 直接列出。宽 1000 同样点开（子层在旁边），左键头回到「显示在 ▸」。
  - `summary_words`：`projectsSummary` 四种（`[allProjectsTag]`、`[]`、`['A 的 id']`、两个项目 → 「2 个项目」）。
  - `back_to_chosen_leaves_scope_with_undo`：A 范围；t3 设「所有项目」；开菜单点「选中的项目」，Esc → 提示含「t3 已移出 A」；点 `toast-undo` → `isEverywhere('111/t3')` 为 true。
  - `device_target`：`ProjectTarget.device(s, '222')` 的菜单里点「所有项目」→ `s.deviceEverywhere('222')`；自由区那行任何时候都能点（自己的勾）。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/project_tags_test.dart` → 新组失败。
- [ ] **Step 3:** 实现。`showTagList(context, at, {state, sessionKey, app, layoutId, extras, onExtra})` 改成 `showCardMenu(context, at, CardMenu(projects: 对应 target, actions: [extras 里每个非分隔行 → CardMenuAction(key: it.key ?? ValueKey(it.label), label, enabled, onPick: (_, _) => onExtra!(it.value!))]), preview: false)`；`showDeviceTagList` 同理。
- [ ] **Step 4: 改旧测试**：`project_tags_test.dart` 的「新项目… makes a project…」改成对话框流程（点 `tag-new` → 输入 → 点 `tag-new-ok`）；`overview_test.dart` 的「a device column's 「⋯」 → 项目 …」里两段 `tag-new` / `tag-new-name` / `receiveAction` 改成对话框流程。然后跑 `flutter test test/ui/project_tags_test.dart test/ui/overview_test.dart` 全过；`flutter analyze`。
- [ ] **Step 5:** 提交 `feat(gui): 菜单里的项目段——显示在：所有项目 / 选中的项目，新项目用小对话框，多于 6 个收起`。

### Task 4: `SessionCard` 接菜单；会话卡、常用卡

**Files:**
- Modify: `gui/lib/ui/session_block.dart`（`SessionCard` 加 `menu`、第二行放 `CardMoreGlyph`、用 `CardGestures`；`SessionBlock` 非 Host 分支、`FavoriteBlock`）
- Test: `gui/test/ui/session_labels_test.dart`、`gui/test/ui/project_tags_test.dart`、`gui/test/ui/overview_test.dart`（约 1114）、`gui/test/ui/card_menu_test.dart`（加卡片级测试）

**Interfaces:**
- Consumes: Task 2、3 的全部。
- Produces:
  - `SessionCard` 新参数 `final CardMenu? menu;`。有 `menu` 时：手势全交给 `CardGestures(moreKey: moreKeyOf(frameKey), …)`，老参数 `labels` / `menuExtras` / `onMenu` / `mark` / `detail` / `detailActions` 必须为空（`assert`）；第二行总是控件行（`accessoryRowHeight`），最右边 `CardMoreGlyph`，`rightPad` 2，标题右边留 8——标题可用宽度和无菜单、无控件的卡一样。老参数留到 Task 8 删；Host 分支（`host != null`）本任务不动。
  - `SessionBlock`（`host == null`）：`menu: CardMenu(detail: _detail(...), primary: labels != null ? labelEditAction(labels) : detailAction(detail), actions: [if (verb != null && canAct) openAction(verb, onTap)], labels: labels, projects: state.projects.isEmpty ? null : ProjectTarget.session(state, entry.key, MainState.appRefOf(entry)))`；`TagMark` / `tagList` 不再用。
  - `FavoriteBlock`：`state != null` 时 `menu: CardMenu(detail: CardDetail(lines: cardLines(title: label, kind: _launcherKind(favorite.bundle), others: [?device])), primary: openAction('打开', onTap, enabled: onTap != null), projects: 有项目时 ProjectTarget.session(s, favorite.key, favorite))`，外面套 `CardGestures`（label 用现在的读屏字），`TagMark` 换 `CardMoreGlyph`。`state == null`（每栏两张默认卡）照旧：没有「⋯」，长按、右键不做事。

- [ ] **Step 1: 写失败的测试**
  - `card_menu_test.dart`：
    - `title_width_unchanged_by_menu`：同一张 `SessionCard`（宽 320）有 / 无 `menu`，标题 Text 的 `RenderBox.constraints.maxWidth` 相等；`moreKeyOf(Key('f'))` 的 rect 44×44、和 `Key('f')` 的右下角重合；`Icons.more_horiz` 的中心在点击区里、在标题下面。
    - `inner_controls_keep_their_gestures`（Review Focus 3）：`SessionCard(menu: …, middle: Tooltip(message: 'x', triggerMode: TooltipTriggerMode.longPress, child: Text('不锁屏')), trailing: RappButton.quiet(label: '断开', onPressed: …))`：长按「不锁屏」→ 出 'x'、没有 `card-menu`；点「断开」→ 它的回调 1 次、卡片 onTap 0 次。
  - `session_labels_test.dart`：
    - 改「the card menu: none before the table comes…」：表没到时右键 → `card-menu` 在，没有 `label-edit`，第一行是 `menu-detail`（重命名为 `no_label_table_detail_first` 的一段，Review Focus 2）；之后各段（`label-edit` / `label-reset`）不变。
    - 改「a long-press shows the card in full…」为「a long-press opens the menu: the preview, 改标题和备注… first; 详情… shows it in full」：长按 → `card-menu-preview` 里有「写作」；第一行 `label-edit`；点 `menu-detail` → `card-detail` 里有「长期写那本书」「备注」「设备」。
    - 新 `standby_card_menu_order`：没打开的标注卡（`block-m1/b`），建一个项目后长按 → 行序：改标题和备注…、打开、还原、详情…、显示在。
  - `project_tags_test.dart`：`mark()` 换成 `more(prefix, app) => find.byKey(Key('more-$prefix-111/$app'))`。「the mark」组第一个测试改成 `no_hash_one_more`：`find.text('#')`、`find.textContaining('#2')` 找不到；`more('session', 't3')` 44×44；删掉全部项目后 `more` 还在（菜单里有「详情…」、没有「显示在」）。其余点 `mark` 的地方改点 `more`。「常用」组：`more('favorite', 'notes')` 44×44；最后的 `'#3'` 断言换成 `s.tagsOfSession('111/notes')` == `[a.id, b.id, freeZoneTag]`；「with no project a 常用 tile has no 「#」」改成「…its menu has no 显示在」。
  - `overview_test.dart` 约 1114：长按 `card(3)` 后先点 `menu-detail`，再断言 `inside('card-detail', …)`。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/card_menu_test.dart test/ui/session_labels_test.dart` → 失败；`project_tags_test.dart`、`overview_test.dart` 另一次跑（同时最多 2 个）。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 四个文件全过；再跑 `test/ui/stage_test.dart test/ui/no_lock_toggle_test.dart` 确认没被带坏；`flutter analyze`。
- [ ] **Step 5:** 提交 `feat(gui): 会话卡和常用卡改用统一菜单，「#」换成第二行的「⋯」`。

### Task 5: Host 卡（全景两种、手机首页）和本机列终端

**Files:**
- Modify: `gui/lib/ui/host_card_menu.dart`（删 `hostCardMenuItems`、`handleHostCardPick`、`showHostCardMenu`、`hostDetailActions`；加 `hostCardMenu`、`hostLabels`）、`gui/lib/ui/session_block.dart`（`SessionCard` 去掉标题行「⋯」、头像点按区、`hostMenuWidth`、`hostAvatarTouchWidth`、「〈名字〉 的设置」；`SessionBlock` Host 分支、`_tagsPick`）、`gui/lib/ui/local_terms.dart`（`termRowCard`）、`gui/lib/ui/host_slot.dart`、`gui/lib/phone/home_screen.dart`（约 486–510）
- Test: `gui/test/ui/host_card_menu_test.dart`、`gui/test/ui/host_slot_test.dart`、`gui/test/ui/host_card_look_test.dart`、`gui/test/phone/host_card_home_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `CardMenu`、`detailAction`、`moreKeyOf`；Task 4 的 `SessionCard.menu`。
- Produces:
  - `CardMenu hostCardMenu(MainState state, String deviceId, {required CardDetail detail, LabelEdit? labels})`：`primary` = `CardMenuAction(key: Key('host-menu-settings'), label: '设置…', onPick: openHostSettings)`；`destructive` = `[CardMenuAction(key: Key('host-menu-retire'), label: '下岗…', onPick: retireHost)]`；`labels`；没有 `projects`。`retireHost`、`hostRetireQuestion`、`_RetireDialog` 不变。
  - `LabelEdit? hostLabels(MainState state, String deviceId, TermRow row)`：`state.labelsReady(deviceId)` 时 `LabelEdit(label: state.labelFor(deviceId, row.id), defaultTitle: termDisplayName(row.shown, row.host), offline: state.deviceOffline(deviceId), save: (t, n) => state.setLabel(deviceId, row.id, title: t, note: n), reset: () => state.resetLabel(deviceId, row.id), say: state.say)`，否则 null。
  - `termRowCard(..., CardMenu Function(CardDetail detail)? menu)` 取代 `onMenu` / `detailActions`；`menu == null` 时用 `CardMenu(detail: d, primary: detailAction(d))`（本机列终端：默认「详情…」、没有标注、没有项目段）。
  - Host 卡：`SessionBlock` Host 分支 `menu: hostCardMenu(state, h.deviceId, detail: _detail(...), labels: labels)`；`hostSlot` 和手机首页 `menu: (d) => hostCardMenu(state, deviceId, detail: d, labels: hostLabels(state, deviceId, row))`。点卡片任何地方（含头像）= 原来的单击。标题「名字 (模型)」占整行。

- [ ] **Step 1: 改 / 写测试（先失败）**
  - `host_card_menu_test.dart`：「menu has two items」改成 `host_card_menu_shape`：`hostCardMenu(st, 'd1', detail: d)` 的 `primary.key` 为 `host-menu-settings`、label「设置…」；`destructive` 只有 `host-menu-retire`「下岗…」；`projects` 为 null。删「handleHostCardPick knows its two keys only」，加 `retire_from_menu_asks_first`：`showCardMenu` 打开后点 `host-menu-retire` → 出现 `hostRetireQuestion('阿远')` 的字。其余下岗测试不动。
  - `host_slot_test.dart`：`remote_open_host_entry_moves` 末段改：建项目「甲」后点 `more-block-m1/term:pty:h` → 第一行「设置…」、最后一行「下岗…」、没有「显示在」。`avatar_opens_settings_not_the_terminal` 改为 `avatar_opens_the_terminal`：点 slot 左边 17.5 处 → 终端打开了（`s.opened` 非空）、没有 `HostProfilePage`、`find.bySemanticsLabel('阿远 的设置')` 找不到、`host-card-avatar-m1` 找不到。`avatar_on_open_host_entry` → 点头像后 `s.currentKey` 是 Host 的会话。新 `long_press_host_menu_settings_first`：长按 slot → 第一行「设置…」，点它 → `HostProfilePage`。新 `local_row_menu_detail_only`：本机列 `local-term-term:pty:l1` 长按 → 第一行「详情…」，没有「改标题和备注…」「显示在」。
  - `host_card_look_test.dart`：`_card` 的 `onMenu` 参数换成 `menu`。删 `menu_dot_opens`、「the second line's controls keep clear of the 「⋯」」、「the second line's right end is the card…」；加 `host_title_full_width`：有 / 无 `menu` 时 `HostTitle` 的可用宽度相等、`host-card-menu-d1` 找不到；`host_more_on_second_line`：`more-f` 44×44 在右下角，`Icons.more_horiz` 中心在它里面、低于 `host-title-name`。
  - `host_card_home_test.dart` `host_card_menu`：长按后第一行「设置…」、「下岗…」在最后；再点 `more-phone-host-ma` 同样打开（第一行「设置…」）。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/host_card_menu_test.dart test/ui/host_card_look_test.dart`，再 `test/ui/host_slot_test.dart test/phone/host_card_home_test.dart` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 四个文件全过；`flutter analyze`（`showHostCardMenu` 等在 `lib/` 里 grep 为空）。
- [ ] **Step 5:** 提交 `feat(gui): Host 卡和本机终端行改用统一菜单；头像也进终端，设置是菜单第一项`。

### Task 6: 布局卡、正在被接入、有标注的本机会话、盘点里结束的卡

**Files:**
- Modify: `gui/lib/layout/layout_card.dart`、`gui/lib/ui/inbound.dart`（`_InboundCard`、`InboundGroup` 里有标注的那种）、`gui/lib/ui/inventory_list.dart`（约 281）
- Test: `gui/test/layout/layout_area_test.dart`、`gui/test/ui/project_tags_test.dart`（`layouts` 组）、`gui/test/ui/overview_inbound_test.dart`、`gui/test/ui/inventory_test.dart`

**Interfaces:**
- Consumes: Task 2–4。
- Produces:
  - `LayoutCard`：`menu: CardMenu(detail: CardDetail(lines: cardLines(title: title, kind: null, others: [second]), note: layout.note), primary: labelEditAction(labels), actions: [CardMenuAction(key: Key('layout-copy'), label: '复制一份', …)], destructive: [CardMenuAction(key: Key('layout-delete'), label: '删除…', 先弹 DeleteLayoutDialog)], labels: labels, projects: 有项目时 ProjectTarget.layout(state, layout.id))`；尾部「⋯」（`layout-more-*`）和 `TagMark` 去掉。
  - `_InboundCard`：`menu: CardMenu(detail: …, primary: labels != null ? labelEditAction(labels.edit(app)) : detailAction(detail), labels: …, destructive: [CardMenuAction(key: Key('menu-kick'), label: '断开', onPick: (_, _) async => onKick())])`（直接断，不问）；卡片自己的「断开」按钮照留。没有 onTap。
  - 有标注的本机会话卡：`menu: CardMenu(detail: …, primary: labelEditAction(labels.edit(app)), labels: labels.edit(app))`。
  - 盘点里结束的卡：`menu: CardMenu(detail: CardDetail(lines: lines), primary: detailAction(...))`（规格 §2「所有卡片」；没有标注、没有项目）。

- [ ] **Step 1: 改 / 写测试（先失败）**
  - `layout_area_test.dart`：`more()` 改点 `Key('more-layout-$id')`；右键、长按、⋯ 三处断言的「删除」改「删除…」；jitter 那段改用 `more-layout-$b`。新 `layout_menu_order`：命名过的布局长按 → 行序 改标题和备注…、复制一份、还原、详情…，「删除…」最后且 `t.danger`；点「删除…」先出「删除布局「…」？」，取消则布局还在。
  - `project_tags_test.dart` `layouts` 组：`tag-layout-$id` 换 `more-layout-$id`，`#` 文字断言删掉。
  - `overview_inbound_test.dart` 新 `inbound_menu`：有标注表时长按 `inbound-1` → 第一行「改标题和备注…」、最后一行「断开」红字；点它 → `m.kicked` == [1]。原「tapping an inbound card selects nothing and is not a button」不改、要继续过。
  - `inventory_test.dart` 新 `ended_card_menu_detail`：长按一张结束的卡 → 第一行「详情…」。
- [ ] **Step 2:** 分两次跑 `test/layout/layout_area_test.dart test/ui/project_tags_test.dart`、`test/ui/overview_inbound_test.dart test/ui/inventory_test.dart` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 四个文件全过；`flutter analyze`。
- [ ] **Step 5:** 提交 `feat(gui): 布局卡、正在被接入、有标注的会话、盘点卡改用统一菜单`。

### Task 7: 设备栏标题和折起的竖条

**Files:**
- Modify: `gui/lib/ui/overview.dart`（`_ColumnMenu` 换成 `CardMenu _columnMenu(...)`；`_Column` 标题区约 1035–1110；`_FoldedColumn` 约 835–907；Overview build 里的 `deviceTags` 和两处 `_FoldedColumn(...)`，约 111、185、195）
- Test: `gui/test/ui/overview_test.dart`、`gui/test/ui/host_device_menu_test.dart`

**Interfaces:**
- Consumes: Task 2、3（`ProjectTarget.device`）。
- Produces:
  - `CardMenu? _columnMenu(BuildContext context, MainState state, DeviceColumn col, {ServiceMonitor? monitor, bool filtered = false, VoidCallback? onFold, VoidCallback? onOpen})`，展开的栏和竖条共用：
    - `detail`：`CardDetail(lines: cardLines(title: 名字（本机用服务报的名字，没有就「本机」）, kind: null, others: [osWord(col.os), col.word, col.path]))`；`offerDetail: false`。
    - `primary`：Host 那一项（key `column-menu-host-<k>`，五种字照旧，`starting` 时 `enabled: false`，`lead` 照旧小头像；做的事照现在 `_host`）；不支持 Host 时 null。
    - `actions`：「重连」`column-menu-reconnect-<k>`（别的设备）、「改名…」`column-menu-rename-local`（本机且服务报了名字，弹 `askDeviceName`，存法照现在 `_saveLocalName`）、「组件…」`column-menu-components-<k>`、「终端 app…」`column-menu-term-apps-<k>`、「折叠」（有 `onFold`）/「展开」（有 `onOpen`），key 都是 `column-menu-fold-<k>`。
    - `projects`：`tagId != null ? ProjectTarget.device(state, tagId) : null`（`tagId` 规则照现在）。没有红字组。一项都没有时返回 null。
  - 展开的栏：标题区（名字、系统、状态两行）套 `CardGestures(more: false, onTap: null, menu: …, label: col.name)`——长按、右键出菜单，单击不做事；`column-local-name` 的 InkWell 和「改名 〈名字〉」读屏去掉；名字右边 `column-<k>-menu` 那个 44 方块照旧，点了 `showCardMenu`（带预览）。折叠箭头照旧。
  - 竖条：`_FoldedColumn` 去掉 `onTags`，收 `CardMenu? menu`；`CardGestures(onTap: onOpen, tapKey: Key('column-$key-folded'), menu: menu, more: false, label: '展开 $name，$state')`。
  - `projects.isEmpty` 时设备菜单没有项目段，但还在（有「折叠」）。

- [ ] **Step 1: 改 / 写测试（先失败）**
  - 「a device column's 「⋯」 → 项目 ticks…」整段重写为 `device_menu_projects_inline`：点 `column-m2-menu` → 没有 `column-menu-projects-m2`，直接有 `tag-row-<a>`、`tag-row-<b>`、`tag-row-free-zone`（未勾）、`tag-new`；勾 a、b → `projectsOfDevice('m2')` == [a, b]，菜单还开着；自由区勾、「新项目…」走对话框（建「丙」后已勾）；点「所有项目」→ `s.deviceEverywhere('m2')`，切到一个没勾它的项目，`column-m2` 还在；点「选中的项目」→ 勾回到原样。竖条：`foldDevice('m2', true)`，右键 `column-m2-folded` → 有 `tag-on-<b>` 和 `column-menu-fold-m2`（「展开」），长按同样；单击 → 展开。
  - 「no project: no 项目 in the device column's 「⋯」」→ 打开菜单后没有 `menu-projects-title`，有 `column-menu-fold-m1`。
  - `host_device_menu_test.dart`（它的 `_State` 有 `presence`）：新 `device_menu_host_first`：`present(tester, 'd1', on)` 后长按 d1 的名字 → 第一行 `column-menu-host-d1`「Host · Taichi Mori」；右键 → 同样的行但没有 `card-menu-preview`；点 `column-menu-fold-d1` → d1 折起；折起后右键竖条 → 第一行仍是 Host 那一项。`menu_by_presence` 不改、要继续过（Host 行在「重连」上面，「正在起来」那行点了菜单不关）。`only_host_item_still_shows_menu` 改名 `local_menu_always_has_fold`：没有 Host 时 `column-local-menu` 也在、菜单里只有 `column-menu-fold-local`「折叠」；有了 none 之后第一行是「创建 Host…」。
  - 本机改名那几个测试（约 2776、2845、2869、2887）：`tap(column-local-name)` 换成「点 `column-local-menu` → 点 `column-menu-rename-local`」；2776 那段改成菜单里没有 `column-menu-rename-local`；`find.bySemanticsLabel('改名 Studio')` 换成「点名字 → 没有「修改本机名」」。
  - 「重连」「本机 has no 重连」不改，要继续过。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/overview_test.dart test/ui/host_device_menu_test.dart` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `overview_test.dart`、`host_device_menu_test.dart`，再 `host_slot_test.dart` 全过；`flutter analyze`。
- [ ] **Step 5:** 提交 `feat(gui): 设备栏标题和折起竖条用同一套菜单，项目段带「所有项目」，改名挪进菜单`。

### Task 8: 删掉旧入口

**Files:**
- Modify: `gui/lib/ui/project_tags.dart`（删 `TagMark`、`showTagList`、`showDeviceTagList`、`_cardName` 若已挪进 `withProjectHold`；文件头注释改写成项目段）、`gui/lib/ui/card_detail.dart`（删 `CardDetailAction`、`showCardDetail` 的 `actions`，只剩「关闭」；文件头注释）、`gui/lib/ui/session_block.dart`（删 `LabelMenuExtra`、`labelMenuItems`、`labelDetailActions`、`showLabelMenu`、`onLabelPick`；`SessionCard` 删 `labels`、`menuExtras`、`onMenu`、`mark`、`detail`、`detailActions` 和 Task 4 的 assert；注释里的「#」）、`gui/lib/ui/scope.dart`（删 `tagCount`）、`gui/lib/ui/main_state.dart`（删 `deviceTagCount`）
- Test: `gui/test/ui/card_lines_test.dart`、`gui/test/ui/scope_test.dart`、`gui/test/ui/scope_state_test.dart`、`gui/test/ui/project_tags_test.dart`（文件头注释）

**Interfaces:**
- Consumes: Task 2–7 已经不再用这些名字。
- Produces: 无新接口；`showCardDetail(BuildContext, CardDetail, {required Offset at})`。

- [ ] **Step 1: 改测试**：`card_lines_test.dart`「a long-press opens it; a button closes it, then does its work」改成 `detail_has_only_close`：`showCardDetail` 打开后只有 `card-detail-close` 一个按钮，点它关掉；「the title has the whole width…」的 `mark:` 换成 `menu: CardMenu(detail: …)`，断言改量 `more-f`（标题仍越过控件那一列、「打开」在标题下面）。`scope_test.dart` 删 `tagCount` 四行。`scope_state_test.dart` 约 92 行 `deviceTagCount('222') == 2` 换成 `projectsOfDevice('222').length + (deviceInFreeZone('222') ? 1 : 0) == 2` 的两个直接断言。
- [ ] **Step 2:** 删代码。
- [ ] **Step 3:** `rg -n "TagMark|showTagList|showDeviceTagList|CardDetailAction|labelMenuItems|labelDetailActions|showLabelMenu|onLabelPick|LabelMenuExtra|menuExtras|detailActions|tagCount\(|deviceTagCount|hostMenuWidth|hostAvatarTouchWidth|showHostCardMenu|hostDetailActions" gui/lib gui/test` → 没有结果。
- [ ] **Step 4:** 跑 `test/ui/card_lines_test.dart test/ui/scope_test.dart`，再 `test/ui/scope_state_test.dart test/ui/project_tags_test.dart` 全过；`flutter analyze` 无问题。
- [ ] **Step 5:** 提交 `refactor(gui): 删掉「#」、长按详情按钮、各卡自己的菜单入口`。

### Task 9: 验收清单和整套门禁

**Files:**
- Modify: `tasks/todo.md`（文件末尾，照「## Host 卡片（feat/host-card，2026-12-11，规格 §8 验收）」的样子）

- [ ] **Step 1:** 加一节 `## 卡片统一菜单（feat/card-menu，2026-12-11，规格 §9 验收）`，第一行写「电脑、iPad、手机各过一遍；未经实机验证」，下面把规格 §9 的 16 条原文照抄成 `- [ ] 1. …` 到 `- [ ] 16. …`，一条不改字、全部不打勾。最后加一条 `- [ ] 发版说明兼容那一句要写：旧版 app 保存一次后，「所有项目」的卡回到原来勾的项目（规格 §5.1）。`
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter analyze` → No issues found。
- [ ] **Step 3:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test`（整套，只跑这一次）→ 全过。负载导致的偶发失败先单独重跑那个文件，确认后在提交信息里注明。
- [ ] **Step 4:** 提交 `docs(todo): 卡片统一菜单的实机验收清单`。

---

## Self-Review

- **规格覆盖**：§2 手势 → Task 2（`CardGestures`）、4–7；§2「⋯」位置 / 44×44 / 标题宽 → Task 2、4、5；§3.1 预览、右键无预览 → Task 2；§3.2 组序、红字、离线 → Task 2；§3.3 项目段（二选一、记着的勾、自由区、新项目对话框、>6 收起、不关菜单、移出提示）→ Task 3；§3.4 键盘读屏 → Task 2、3；§4 八种卡 → Task 4（会话、常用、默认卡不加）、5（Host、本机终端）、6（布局、被接入、有标注、盘点）；§4.1 设备栏 → Task 7；§5 / §5.1 存法、计数、设备栏跟着、兼容 → Task 1、Task 9 发版说明提醒；§5.2 Host 无项目段 → Task 5；§6 去掉的 → Task 5、7、8；§7 接口边界 → Task 1–3；§9 → Task 9。
- **名字一致**：`CardMenu` / `CardMenuAction` / `showCardMenu` / `CardGestures` / `moreKeyOf` / `ProjectTarget` / `ProjectSection` / `withProjectHold` / `hostCardMenu` / `hostLabels`、`isEverywhere` / `setEverywhere` / `deviceEverywhere` / `setDeviceEverywhere`、`allProjectsTag` 各任务用法一致。
