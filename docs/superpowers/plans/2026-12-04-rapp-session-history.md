# 会话第三、四步：项目按成员列出 + 后退 / 前进 + 顶栏「最近」（计划）

结论：`2026-12-04-rapp-session-phone-roadmap.md`「顺序 5」「会话」；讨论在 sotvault RAPP-261204-01（第 4 条、第 2 条、第 1 条）。分支 `feat/session-history`。第一、二步见 `2026-12-04-rapp-pinned-cards.md`、`2026-12-04-rapp-overview-open-things.md`。

## 第三步：项目按成员列出

1. `MainState.memberEntries`：在项目里，项目的成员（自由区：标了「也在自由区」的成员）里，没有别的卡片列出的（`listed`、`elsewhereEntries`），每个一张虚线卡：应用、还在跑的终端 =「打开」（`openStandby` → 按 id 打开）；已经没了的终端 =「已停止」/「启动」（沿用标注卡的行为）。「全部」里没有。
2. 一份清单处处一样：
   - 全景：`wallEntries` = 开着的 + 别处开着 + 成员卡 + 活着的终端（去掉前面已有的）。设备列照旧「有范围里的东西就出现」，所以成员所在的设备（包括离线的）都会出现。
   - 侧面板：`groups` 在范围里加上成员卡（按分组排在组尾，和标注卡一样）。
   - 顶栏会话列表：`sessionListGroups` 同样加上成员卡。
3. 常用：一个成员同时是常用时只出现一次（成员卡）。新的 `scopeFavorites` 给全景列和侧面板用；`idleFavorites` 不变（程序坞菜单、手机设备页照旧）。

## 第四步：后退 / 前进 + 「最近」

1. `MainState` 记本机的看过的会话：`notifyListeners` 里当前会话一变就记（选中、打开、布局里看一眼、⌃⌘1–4、切项目落到的会话、会话结束后自动换到的下一个）。最多 50 个，同一会话只留最新一次；后退以后再选别的，前面的「前进」部分丢掉；已经关掉的跳过。
2. `goBack` / `goForward` / `canGoBack` / `canGoForward`：没有布局时走 `openOutside`（不在当前范围就先切到它所属的项目，不在项目里的切自由区）；有布局时走 `select`（在格子里就聚焦那一格，不在就看一眼，不切范围）。
3. 去掉 `step`、`steppableCount`、`_stepWithin`，以及布局里按格子走的 `LayoutController.stepCell` / `filled`。`stepKey` 留着：会话结束后找下一个还用它。
4. 顶栏 `<` `>`：tooltip「后退」「前进」，没有可走的就变灰；⌃⌘[ / ⌃⌘]（main_window）和写作面板里的同一组键（composer_panel）都改走后退 / 前进。
5. 顶栏会话列表：最上面（布局区之后）「最近」，最近看过的 5 个（不含当前、只要开着的），带设备名；然后照旧按设备分组（含成员卡）；然后「别处开着」（范围里的）；「其他 N」里加上范围外的别处开着。
6. 设备详情页的「终端」一行：和全景「终端」常驻卡一样（`favoriteVerb` / `openFavorite`，「恢复」时弹恢复列表），不再打开最近那个。

## 文件

- `gui/lib/ui/main_state.dart`：历史、`memberEntries`、`wallEntries`、`groups`、`scopeFavorites`；去掉 `step`。
- `gui/lib/layout/layout_controller.dart`：去掉 `stepCell`、`filled`。
- `gui/lib/ui/top_bar.dart`、`main_window.dart`、`embed/composer_panel.dart`：后退 / 前进。
- `gui/lib/ui/session_switcher.dart`：「最近」、成员卡、「别处开着」。
- `gui/lib/ui/overview.dart`、`sessions_tab.dart`：常用用 `scopeFavorites`。
- `gui/lib/ui/devices_tab.dart`：「终端」一行。

## 测试

- 新 `test/ui/session_history_test.dart`：后退 / 前进顺序、去重、50 个上限、跳过关掉的、前进被截断、跨项目切范围（项目和自由区）、布局里聚焦格子 / 看一眼、⌃⌘1–4 也记、「最近」的内容和顺序；成员卡（应用、终端打开 / 已停止 / 等列表、离线设备、已删设备、桌面不算、自由区）。
- `top_bar_test`：`<` `>` 的可用状态和 tooltip、点了按历史走、跨项目；列表的「最近」、成员卡、「别处开着」。
- `overview_test`：项目里成员卡（打开 / 启动 / 离线不能点 / 不重复成常用）。`side_panel_test`：项目里的成员卡。`devices_tab_test`：「终端」一行新建 / 恢复。
- 改旧测试：`top_bar_test` 三条 prev/next；`main_window_test` 方括号快捷键；`layout_keys_test`「step during a peek」；`layout_state_test`「step walks non-empty cells」和两处 `step(1)`；`main_state_test`「step stays in overview」→ 后退离开全景、「stepping stays inside the current project」→ 后退离开项目、「自由区 narrows…」去掉 step 那几行；`side_panel_test`「step skips favorites」→「后退 never lands on a favourite」；`overview_test`「常用 keeps only the project's」→ 项目里的常用以成员卡出现；`devices_tab_test`「saved pixels choice open the existing text terminal」→ 写「新建」并新建。
- 删掉：`main_state_test`「step walks project groups without sticking」（按列表顺序走的功能没了）。

## 我定的细节

- 历史只在内存里，本次运行有效，不存盘、不同步（按「不在设备间同步」，存盘可以以后加）。
- 后退 / 前进像在列表里点了那个会话：会回到舞台（以前 `step` 在全景里不离开全景）。
- 「最近」按最后一次看的时间排（后退 / 前进也算看）；和后退的顺序可以不同。不按范围筛：范围外的点了先切过去。只在顶栏下拉里有，布局格子的选会话列表没有。
- 成员卡不含「桌面」和「终端」入口（它们是常驻卡）；设备已经从设备列表删掉的成员不出现；在线设备的终端成员要等这台设备的终端列表来了才出现（和标注卡一样）；离线设备不等。
- 项目里只有成员卡、什么都没开时，顶栏会话按钮照旧不能点开列表（和以前「没有会话」一样）；侧面板和全景能看到。
- 有布局时后退 / 前进不切范围（布局本来就混着几个项目）。
- 「其他 N」里也算上范围外的「别处开着」，和侧面板一致。
