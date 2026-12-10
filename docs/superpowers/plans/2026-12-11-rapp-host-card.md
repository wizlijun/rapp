# Host 卡片 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Host 的终端卡片一眼认得出（左侧竖条、22 头像并进状态点、标题「名字 (模型)」），永远排在那台设备一栏第一张；设备「⋯」菜单能创建 / 唤醒 / 跳到 Host；卡片「⋯」能打开设置、让 Host 下岗；手机首页最上面单独一张 Host 卡。

**Architecture:** 只改 Dart。`MainState` 里一处算每台设备的 Host 状态（`HostPresence`），设备菜单、卡片、手机首页都读它。外观是 `SessionCard` 的一个 `host` 参数，不另做部件。服务和协议不改：开关组件用 `ComponentsSource.set`，下岗结束终端用 `MainState.endTerm`，判断建过没有用 `MainState.hostGet`。

**Tech Stack:** Flutter / Dart（`gui/`），flutter_test。

**Spec:** `docs/superpowers/specs/2026-12-11-rapp-host-card-design.md`（效果图在同名 `-mocks/`）。效果图的实现草稿（throwaway，只作参考，别照搬结构）：`git -C /Users/bruce/git/rapp/.worktrees/spike-host-card diff`（`host_avatar.dart` 的 22 迷宫和状态点、`session_block.dart` 的 `HostLook` / `HostTitle`），spike 测试 `/Users/bruce/git/rapp/.worktrees/spike-host-card/gui/test/spike/host_card_mock_test.dart`。

## Global Constraints

- 分支 `feat/host-card`，基于 `feat/host-settings`（依赖它的 `openHostSettings`、`openHostSetUp`、`openHostOnboard`、`HostAvatar`、`MainState.hostGet`）。**不改** `host_settings_page.dart`、`host_onboard.dart`、`host_settings_model.dart` 的行为；需要的东西只调用。
- 服务端、协议、Rust 一行不改。
- 卡片只有一个实现：Host 的样子是 `SessionCard` 的参数（记忆规矩「one card, one implementation」）。
- 颜色全部取 `RappTokens`，不另造颜色。
- 界面上的字照抄规格：「创建 Host…」「唤醒 〈名字〉」「〈名字〉正在起来」「〈名字〉没起来 · 打开设置」「Host · 〈名字〉」「设置…」「下岗…」；下岗确认「让〈名字〉下岗？它的终端会关掉，正在做的会停下。目录、档案、它开的终端都留着，以后在设备菜单里点『唤醒』就回来。」按钮「下岗」「取消」；唤醒超时「〈名字〉没起来：〈原因〉」，原因缺省「组件开了，但终端没出来」；下岗第 2 步失败「Host 已下岗，但它的终端没关掉：〈原因〉」。
- 尺寸（1 倍逻辑像素）：竖条宽 4；头像 22，圆心离卡片外沿 17.5；文字左边离外沿 34（和普通卡一样）；迷宫里的状态点 6，图片头像右下角状态点 7 带底色描边；头像里「空闲」= 主色 0.4 不透明的实心点（直径约 4.8）；唤醒等待 30 秒；设备菜单里的小头像 22。
- 机器共用：flutter 在 `~/development/flutter/bin`（不在 PATH），命令前加 `nice -n 19`，同时最多 1–2 个重任务，不要整套并行。跑单个测试文件为主，整套只在最后一个任务跑一次。
- 每个任务结束 `flutter analyze` 无新问题。

## Review Focus

1. **设备离线 / 组件列表还没到**：菜单里 Host 这一项不出，不能出成「创建 Host…」（误导用户在已有 Host 的设备上重建）。→ Task 1 测试 `unknown_until_heard`。
2. **连点两下唤醒 / 下岗**：第二下什么都不做，不发第二个请求。→ Task 3 `retire_twice_one_request`、Task 5 `wake_twice_one_request`。
3. **组件 `set` 回 stale（别处刚改过组件）**：唤醒 / 下岗用最新的 `rev` 再试一次，再失败就说原因，不悄悄算成功。→ Task 3 `retire_stale_retries_once`。
4. **Host 终端在项目范围之外 / 被筛选**：项目范围里照样排第一（不进「其他 N」）；计数筛选下照筛选不显示。→ Task 4 `host_first_in_scope`、`host_hidden_by_count_filter`。
5. **Host 卡片同时在「等你」**：竖条换提示色，并且手机首页最上面的 Host 卡和「等你」里那张都在，不去重掉。→ Task 2 `waiting_bar_takes_warn`、Task 6 `host_waiting_shows_both`。

---

### Task 1: `HostPresence`——每台设备的 Host 现在怎样（一处算）

**Files:**
- Create: `gui/lib/host_presence.dart`（纯函数和数据类型）
- Modify: `gui/lib/ui/main_state.dart`（缓存 `host_get` 的结论，暴露 `hostPresenceOf`）
- Test: `gui/test/host_presence_test.dart`

**Interfaces:**
- Produces:
  - `enum HostKind { none, off, starting, failed, on }`
  - `class HostPresence { final HostKind kind; final String name; final String? model; final String? termId; final String? reason; }`（`name`：`profile.name` → 组件设置的终端名 `config['name']` → 「Host」）
  - `HostPresence? decideHostPresence({required ComponentItem? host, required bool online, required bool? hasConfig, required bool oldService, required String? configuredDir, required TermRow? hostRow, String? profileName, String? model})`：返回 null = 这一项不出（不支持、离线、组件列表没到、`hasConfig` 还没问到且需要问）。规则照规格 §2：组件关 → `hasConfig == true` 为 off、`false` 为 none；`oldService`（`host_get` 回 `old version`）时 `configuredDir != null` 为 off，否则 none。组件开 → 有 `hostRow` 为 on；没有且 `host.status` 是 `error`/`degraded` 为 failed（`reason` = `host.reason`）；否则 starting。`host == null` 或 `!host.supported` 或 `status == 'unsupported'` → null。
  - `String? shortModelName(String id)`：`claude-opus-5-5` → `Opus 5.5`，`claude-sonnet-5-5` → `Sonnet 5.5`，`claude-haiku-5-5` → `Haiku 5.5`，`claude-fable-5-2` → `Fable 5.2`，`gpt-5.2` / `gpt-5.2-codex` → `GPT-5.2`，`gemini-3-pro` → `Gemini 3 Pro`；带日期尾巴（`-20261101`）的先去掉；认不出的原样返回；空串返回 null。
  - `String? hostModelOf(AiUsage? usage, String termId)`：`usage.tasks` 里 `term == termId` 的任务，把它们的 `byModel` 按 model 合计 token，取最多的，过 `shortModelName`。没有返回 null。（`AiUsage` 上任务列表的字段名照 `gui/lib/ai_usage_model.dart` 现有的。）
  - `MainState.hostPresenceOf(String deviceId) → HostPresence?`：本机用 `monitor`、别的设备用 `hub`（和 `aiUsageOf` / `componentsSourceOf` 同样的分法）。组件关着时第一次用到就在后台调一次 `hostGet(deviceId)`，结论记在 `Map<String, ({bool? has, bool old, int rev})> _hostConfig`；组件的 `rev` 变了、设备重新连上时作废重问；问的期间返回 null；回来后 `notifyListeners()`。
  - `MainState.hostRowOf(String deviceId) → TermRow?`：那台设备的终端列表里 `hostAgent && !dead` 的第一行（本机 `MainState.localTermRows(monitor?.localTerms)`，别的 `_termListOf(id)`）。

- [ ] **Step 1: 写失败的测试** `gui/test/host_presence_test.dart`：
  - `unknown_until_heard`：`host: null` → null；组件关、`hasConfig: null` → null；`online: false` → null。
  - `off_vs_none`：组件关 + `hasConfig: true` + `profileName: 'Taichi Mori'` → `kind == off`、`name == 'Taichi Mori'`；`hasConfig: false` → none。
  - `old_service_by_dir`：`oldService: true, configuredDir: '/x'` → off；`configuredDir: null` → none。
  - `starting_failed_on`：组件开、无 row、status `starting` → starting；status `error` + reason `'桌面没登录'` → failed 且 `reason == '桌面没登录'`；有 row → on 且 `termId == row.id`。
  - `unsupported_hidden`：`status: 'unsupported'` → null。
  - `name_fallbacks`：无 profileName，config `{'name': 'host-1'}` → `'host-1'`；都没有 → `'Host'`。
  - `short_model_names`：上面列的 7 个映射 + `'claude-opus-5-5-20261101'` → `'Opus 5.5'` + `'mystery-1'` → `'mystery-1'`。
  - `model_from_host_tasks`：两个任务 term 为 `'h'`（opus 900 token、sonnet 100）、一个 term 为 `'x'`（haiku 5000）→ `hostModelOf(u, 'h') == 'Opus 5.5'`；没有 term 为 h 的 → null。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/host_presence_test.dart` → 失败（文件不存在）。
- [ ] **Step 3:** 实现 `host_presence.dart` 和 `MainState` 两个方法、缓存。
- [ ] **Step 4:** 同一命令通过；`flutter analyze` 干净。
- [ ] **Step 5:** 提交 `feat(gui): Host 状态一处算（没建过/下岗/起来中/没起来/在岗）和它用的模型`。

### Task 2: `SessionCard` 的 Host 外观（竖条、头像并进状态点、标题带模型、看得见的「⋯」）

**Files:**
- Modify: `gui/lib/ui/session_block.dart`（`SessionCard` 加 `host` 参数；`HostTitle`）、`gui/lib/ui/host_avatar.dart`（22 档画法、`lamp` 参数）
- Test: `gui/test/ui/host_card_look_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `HostPresence`（只用 name / model）。
- Produces:
  - `class HostLook { const HostLook({required this.deviceId, required this.name, this.model, this.avatar}); final String deviceId, name; final String? model; final Uint8List? avatar; }`
  - `SessionCard(..., HostLook? host)`：非 null 时：左边 4 宽竖条（`t.on`；卡片的 `border` 是提示色时竖条用同一个颜色）；`leading` 位置换成 `HostAvatar(size: 22, lamp: lamp, working: working, ...)`，文字左边仍在 34；标题换成 `HostTitle`；标题行右边一个 44×44 触摸区的「⋯」（`Icons.more_horiz` 18，`Key('host-card-menu-<deviceId>')`），点了调 `onMenu`（没有 `onMenu` 不画）；`spoken` 前面加「Host，」。
  - `HostAvatar({..., Lamp? lamp, bool pant = false})`：`lamp != null` 时：迷宫正中画 6 的状态点（照 `StatusLamp` 的颜色 / 形状 / 闪；`Lamp` 的「空闲」那种改画主色 0.4 实心点），图片头像右下角叠 7 的状态点带一圈卡片底色描边。只有 22 这一档换规格 §4 的迷宫画法（三圈、线宽 1.0、缺口和隔墙），别的尺寸像素不变。
  - `class HostTitle extends StatelessWidget { const HostTitle({required this.name, this.model, this.style}); }`：「名字 (模型)」，半角括号和模型字号小一号（正文字号 −2）、次要色；放不下先截名字（末尾「…」），名字剩 4 个字还放不下就去掉括号；`model == null` 不画括号。
- 哪个 `Lamp` 值算「空闲」照 `gui/lib/ui/lamp.dart` 里普通卡画空心圈的那个。

- [ ] **Step 1: 写失败的测试**（Hologram 主题，`textSize: 15`，iOS 平台，宽 220 的卡）：
  - `text_aligns_with_plain_card`：同一个 Column 里一张普通 `SessionCard` 和一张带 `host` 的；两张卡标题 `Text` 的 `tester.getTopLeft(...).dx` 相等（差 0）。
  - `second_line_not_cut`：host 卡的 second 是「claude · 在干活」，`tester.getSize` 宽度 ≥ 它的固有宽度（`TextPainter` 量）。
  - `title_with_model`：`name: 'Tessa', model: 'GPT-5.2'` → 找得到文字 `Tessa` 和 `(GPT-5.2)`；`model: null` → 找不到 `(`。
  - `long_name_cut_keeps_model`：`name: 'Alexandria Whitmore', model: 'Opus 5.5'` 在 220 宽 → 显示的名字以「…」结尾，`(Opus 5.5)` 完整。
  - `tiny_width_drops_model`：宽 120 → 不出现 `(`。
  - `waiting_bar_takes_warn`：`border: t.warn` 时，竖条那个 `Container`（`Key('host-card-bar')`）的颜色 == `t.warn`；默认 == `t.on`。
  - `menu_dot_opens`：给 `onMenu`，点 `Key('host-card-menu-d1')` 回调被调一次。
  - `avatar_sizes_untouched`：`HostAvatar(size: 56)`、`128` 的 painter 画出的路径和改前一致（用 `MazePainter` 的 `shouldRepaint` / 一个导出的 `mazeRings(56) == 4`、`mazeRings(128) == 5` 这类现有断言即可，不比像素）；`mazeRings(22) == 3`。
- [ ] **Step 2:** `nice -n 19 flutter test test/ui/host_card_look_test.dart` → 失败。
- [ ] **Step 3:** 实现（参考 spike diff）。
- [ ] **Step 4:** 通过；再跑 `test/host_badge_test.dart` 和现有 `session_block` 相关测试（`grep -l SessionCard test -r` 里的文件）不回归；analyze 干净。
- [ ] **Step 5:** 提交 `feat(gui): Host 卡片的样子——左侧竖条、头像并进状态点、标题带模型`。

### Task 3: 卡片菜单「设置… / 下岗…」

**Files:**
- Create: `gui/lib/ui/host_card_menu.dart`
- Test: `gui/test/ui/host_card_menu_test.dart`

**Interfaces:**
- Consumes: Task 1 `MainState.hostPresenceOf`；`componentsSourceOf(state, id)`（`gui/lib/ui/components_page.dart:100`）的 `set('host', on: false, rev: ...)`；`MainState.endTerm(String key)`；`openHostSettings(BuildContext, String deviceId)`。
- Produces:
  - `List<RappMenuItem<Object>> hostCardMenuItems(String deviceId)`：两项 `'host-settings'`「设置…」、`'host-retire'`「下岗…」，后面一个 divider。
  - `Future<bool> handleHostCardPick(BuildContext context, MainState state, String deviceId, Object? pick)`：认得的两种返回 true（调用方就不再按原菜单处理）。
  - `Future<void> retireHost(BuildContext context, MainState state, String deviceId)`：弹确认（文字见 Global Constraints）→ 先 `set('host', on: false, rev: item.rev)`；回 stale 就用新 rev 再试一次；失败 `state.say` 原因、不结束终端。成功后 `endTerm('<device>/<termId>' 的那个 key，照 MainState.endTerm 认的格式)`；失败 `state.say('Host 已下岗，但它的终端没关掉：$why')`。同一台设备进行中再点：直接返回。
- 卡片原有菜单：`SessionBlock` 用 `showRappMenu<Object>`（`session_block.dart:99`）；Host 卡在最前面插 `hostCardMenuItems`。本机列原来没有菜单，Host 卡的菜单就只有这两项。

- [ ] **Step 1: 写失败的测试**（假的 `ComponentsSource` 和记录 `endTerm` 调用的 `MainState` 子类 / 现有测试的做法）：
  - `menu_has_two_items`：`hostCardMenuItems('d1')` 的 label 依次「设置…」「下岗…」。
  - `retire_confirm_text`：打开确认框，找得到规格那句全文；点「取消」→ 没有 set、没有 endTerm。
  - `retire_order`：点「下岗」→ 先 `set(on: false)`，后 `endTerm`（记录顺序）。
  - `retire_stale_retries_once`：第一次 set 回 stale（rev 5），第二次用 rev 5 成功；第二次也 stale → `say` 了原因、没有 endTerm。
  - `retire_set_fails_no_end`：set 抛错 → 没有 endTerm，`say` 收到原因。
  - `retire_end_fails_says`：endTerm 抛 `'忙'` → `say('Host 已下岗，但它的终端没关掉：忙')`。
  - `retire_twice_one_request`：确认后不等完成再调一次 → set 只被调一次。
- [ ] **Step 2–4:** 失败 → 实现 → 通过；analyze。
- [ ] **Step 5:** 提交 `feat(gui): Host 卡片菜单——设置、下岗（关组件再结束终端）`。

### Task 4: 全景两种栏里 Host 卡永远第一

**Files:**
- Modify: `gui/lib/ui/overview.dart`（`_DeviceColumn` 的 build，约 946–1150 行）、`gui/lib/ui/local_terms.dart`（把 `_row` 抽成共用的 `termRowCard`，供 Host 槽位用）
- Create: `gui/lib/ui/host_slot.dart`
- Test: `gui/test/ui/host_slot_test.dart`

**Interfaces:**
- Consumes: Task 1（`hostPresenceOf`、`hostRowOf`、`hostModelOf`、`aiUsageOf`）、Task 2（`HostLook`）、Task 3（菜单）。
- Produces:
  - `({T? host, List<T> rest}) pickHost<T>(List<T> items, bool Function(T) isHost)`：挑出第一个 Host，其余顺序不变。本机列对 `localSplit.inside` 和 `localSplit.outside` 都挑（项目范围里 Host 也不进「其他 N」）；别的设备栏对 `entries` 和 `outside` 挑（`SessionEntry` 的终端 id 等于 `hostRowOf(id)?.id`、并且是文本终端）。
  - `Widget? hostSlot(BuildContext context, MainState state, String deviceId, {SessionEntry? entry})`：presence 是 `on` 才出。有 `entry`（这个 Host 终端在本窗口开着）→ `SessionBlock(entry: entry, host: …)`；没有 → `termRowCard(row, host: …)`，点卡片打开那台设备上的这个终端（用 `devices_tab.dart` 里终端行点开时的同一个调用；本机列照 `LocalTerms.onFront`）。外面包 `KeyedSubtree(key: Key('host-slot-$deviceId'))`。
  - `SessionBlock` 加 `HostLook? host` 透传到 `SessionCard`，并把 Task 3 的菜单插到它的 `showRappMenu` 最前面。
  - 放的位置：本机列在 `LocalTerms` 之前；别的设备栏在「终端」「桌面」两张默认卡之前。两处都在 `columnPlan(...)` 之前把 Host 挑掉，所以它不会进「还有 N 个」。
  - 计数筛选（`state.wallFilter != null`，即 `filtered`）时不出 Host 槽位。
  - 本机列 `LocalTerms._row` 里 `r.hostAgent` 的 `HostBadge` 去掉（Host 已经不在 LocalTerms 里了）。

- [ ] **Step 1: 写失败的测试**（用现有 overview 测试搭 `MainState` 的办法，`grep -l "column-local" test -r` 找一个照抄）：
  - `pick_host_keeps_order`：`pickHost([a, H, b, c], isH)` → host H，rest [a, b, c]。
  - `local_host_first`：本机 10 个终端、Host 是第 7 个 → `Key('host-slot-<id>')` 的 dy 小于 `LocalTerms` 第一张卡；「还有 N 个」里没有它。
  - `remote_host_before_defaults`：别的设备 Host 没在本窗口开着 → 槽位卡在「终端」默认卡上面；点它调了打开那台设备终端的那个方法。
  - `remote_open_host_entry_moves`：Host 终端在本窗口开着 → 它在槽位里，下面的会话列表里不再出现一次。
  - `host_first_in_scope`：切到一个项目范围，Host 终端不在范围里 → 仍在槽位，不在「其他 N」。
  - `host_hidden_by_count_filter`：`toggleWallFilter(WallFilter.streaming)` → 没有 `host-slot-`。
  - `no_slot_unless_on`：presence `off` / `starting` → 没有槽位。
- [ ] **Step 2–4:** 失败 → 实现 → 通过；再跑现有 overview / local_terms 测试不回归；analyze。
- [ ] **Step 5:** 提交 `feat(gui): 全景里 Host 卡永远排在那台设备第一张`。

### Task 5: 设备「⋯」菜单的 Host 一项、唤醒、跳到卡片

**Files:**
- Modify: `gui/lib/ui/overview.dart`（`_ColumnMenu`，约 1251–1310 行；菜单出不出的条件 1027 行附近）、`gui/lib/ui/main_state.dart`（`revealCard`、唤醒的等待）
- Create: `gui/lib/ui/card_reveal.dart`（滚到 + 闪一下的包装）
- Test: `gui/test/ui/host_device_menu_test.dart`、`gui/test/ui/card_reveal_test.dart`

**Interfaces:**
- Consumes: Task 1、Task 4（`Key('host-slot-$deviceId')`）；`openHostSetUp(context, id)`（`none`）、`openHostSettings(context, id)`（`failed`）；`componentsSourceOf(state, id).set('host', on: true, rev: …)`；`HostAvatar`。
- Produces:
  - `_ColumnMenu` 新参数 `String? hostDevice`（本机传 `monitor?.status?.id`）；有 presence 时最上面一项 + divider：none「创建 Host…」→ `openHostSetUp`；off「唤醒 〈名字〉」（lead：22 头像）→ `wakeHost`；starting「〈名字〉正在起来」`enabled: false`；failed「〈名字〉没起来 · 打开设置」→ `openHostSettings`；on「Host · 〈名字〉」（lead：22 头像带状态点）→ `revealCard('host-slot-$id', device: id)`。只有 Host 一项时菜单也要出（改 `menu == null` 的条件）。Keys：`column-menu-host-<keyName>`。
  - `Future<void> MainState.wakeHost(String deviceId)`：同一设备进行中再点直接返回；`set(on: true)`（stale 用新 rev 再试一次）；`say('$name正在起来')`；之后最多等 30 秒（`hostWakeWait = Duration(seconds: 30)`，可注入时钟 / 测试用 `fakeAsync`），presence 变 on → `revealCard`；到时还不是 on → `say('$name没起来：$why')`，`why` 取 presence 的 `reason`，没有就「组件开了，但终端没出来」。
  - `void MainState.revealCard(String cardKey, {required String device})`：设备折着 → `foldDevice(device, false)`；`wallFilter` 不空 → 清掉；然后设 `ValueNotifier<String?> revealing = cardKey`。
  - `class CardReveal extends StatefulWidget { const CardReveal({required this.cardKey, required this.child}); }`：监听 `state.revealing`，等于自己的 key 时下一帧 `Scrollable.ensureVisible(context, alignment: .2, duration: 250ms)`（`MediaQuery.disableAnimations` 时 `Duration.zero`），边框亮一下约 1 秒（`disableAnimations` 时不闪），然后把 `revealing` 清成 null。Task 4 的 `hostSlot` 外面包它。
  - 卡片在「还有 N 个」里的情形（通用能力，Host 用不上）：`revealCard` 收一个可选的 `column`，给了就 `openColumnMore(column, true)`。

- [ ] **Step 1: 写失败的测试**：
  - `menu_by_presence`：五种 presence 各出对应文字；starting 那项点不了；presence null（离线 / 不支持）→ 没有 `column-menu-host-`。
  - `only_host_item_still_shows_menu`：别的项都没有时「⋯」仍在。
  - `none_opens_setup`：点「创建 Host…」→ 打开了上岗（用 `HostSettingsScope` 的假 link 或查到 `openHostOnboard` 推出的页面 key）。
  - `wake_sets_on_then_reveals`（fakeAsync）：点「唤醒 Taichi Mori」→ `set(on: true)` 一次；say「Taichi Mori正在起来」；10 秒后 presence 变 on → `revealing` 被设成 `host-slot-d1`。
  - `wake_timeout_says_reason`：30 秒仍 starting → say「Taichi Mori没起来：组件开了，但终端没出来」；presence failed 带 reason「桌面没登录」→ 用这个原因。
  - `wake_twice_one_request`。
  - `on_reveals_and_unfolds`：设备折着、开了计数筛选 → 点「Host · …」后设备展开、筛选清掉、`revealing == 'host-slot-d1'`。
  - `card_reveal_scrolls_and_clears`（card_reveal_test）：长列表底部的 `CardReveal` 被设中 → pump 后在视口里，`revealing` 回到 null；`disableAnimations` 下没有闪的 `AnimatedContainer` 动画。
- [ ] **Step 2–4:** 失败 → 实现 → 通过；analyze。
- [ ] **Step 5:** 提交 `feat(gui): 设备菜单里创建、唤醒 Host，或跳到它的卡片`。

### Task 6: 手机首页最上面的 Host 卡

**Files:**
- Modify: `gui/lib/phone/home_model.dart`（Host 不进「在干活的」）、`gui/lib/phone/home_screen.dart`（顶部 Host 卡区）、`gui/lib/phone/widgets.dart`（「在干活的」行的 `HostBadge` 去掉；「等你」卡上的保留）
- Test: `gui/test/phone/host_card_home_test.dart`

**Interfaces:**
- Consumes: Task 1、Task 2（`SessionCard(host:)`）、Task 3（菜单：手机上卡片的「⋯」和长按都开 `hostCardMenuItems`）、Task 4 的 `termRowCard`。
- Produces:
  - `List<String> MainState.hostDevicesOn()`：presence 为 on 的设备 id，按 `deviceName` 排。
  - 首页最上面（在「等你」之前）每个设备一张 Host 卡（`termRowCard`，宽度占满），`Key('phone-host-<id>')`；点卡片进那个终端（首页现有「在干活的」行点开时用的同一个调用）。
  - `HomeModel` 的 `working` 不再收 `hostAgent` 的行；`waiting` 照旧（Host 在等你时两处都在）。

- [ ] **Step 1: 写失败的测试**（照现有 `test/phone/` 里首页测试搭法）：
  - `host_card_on_top`：两台设备 Host 在岗（名字 B 机、A 机）→ 两张 `phone-host-` 卡在最上面，A 机在前；在「等你」区之上。
  - `host_not_in_working_rows`：Host 在干活 → 「在干活的」里没有它的行。
  - `host_waiting_shows_both`：Host 在等你 → 顶部 Host 卡在，「等你」里它的卡也在。
  - `host_card_menu`：长按 / 点「⋯」→ 出「设置…」「下岗…」。
  - `fits_phone`：390×844 没有 overflow。
- [ ] **Step 2–4:** 失败 → 实现 → 通过；analyze。
- [ ] **Step 5:** 提交 `feat(gui): 手机首页最上面单独一张 Host 卡`。

### Task 7: 门禁、待办、合并准备

**Files:**
- Modify: `tasks/todo.md`（加「Host 卡片」一节：规格 §8 的实机验收 1–11 原样列成 `- [ ]`，加一句「依赖 Host 设置页，合并顺序在它之后」）

- [ ] **Step 1:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter analyze` → 无问题。
- [ ] **Step 2:** `nice -n 19 ~/development/flutter/bin/flutter test` 整套一次；失败的先单独重跑确认是否负载偶发，真失败修掉。
- [ ] **Step 3:** 写 todo 一节；提交 `docs(todo): Host 卡片的实机验收`。
- [ ] **Step 4:** 检查 `git -C /Users/bruce/git/rapp log main --oneline | grep host-settings`：
  - `feat/host-settings` 已合进 main → `git merge main`（解决冲突）、重跑 analyze 和本计划的 6 个测试文件，然后在 main 上 `git merge --no-ff feat/host-card -m "merge: Host 卡片——竖条头像、永远第一、设备菜单创建唤醒、卡片菜单设置下岗（feat/host-card）"`。
  - 还没合 → 不合并，停在分支上，报告用户。
