# 会话第二步：全景直接列出每台设备开着的东西（计划）

结论：`2026-12-04-rapp-session-phone-roadmap.md`「顺序 3」「会话」；讨论在 sotvault RAPP-261204-01。分支 `feat/overview-open-things`。

## 改动

1. `MainState.wallEntries`：全景列用的清单 = `listed`（这边开着的 + 标注未开）+ `elsewhereEntries`（别处开着）+ `liveTermEntries`（每台在线设备上活着的 pty 文本终端，去掉前两者已有的，按最近活动排）。虚线卡，点了走 `openStandby`。顶栏、侧面板、`listed` 不动（第四步再改）。
2. `overview.dart`：列从 `wallEntries` 建；在项目 / 自由区里用 `splitByScope` 分里外，里面的上列，外面的按设备折进列底「其他 N」。设备在范围里出现 = 本机 / 贴了「#」/ 清单里有范围内的东西。计数行仍按 `listed` 算。
3. 一列「开着的」超过 6 个：先 6 个，下面「还有 N 个」，展开后底部「收起」。展开状态在 `MainState`（`columnMoreOpen` / `openColumnMore`）；「其他 N」的展开记在当前范围（`columnOtherOpen` / `openColumnOther`，换范围就收起）。
4. 本机列 `LocalTerms`：同样 6 个 +「还有 N 个」；范围里按 `<本机服务 id>/<终端 id>` 分里外，外面的进「其他 N」。服务还没报 id 时不分。
5. 「终端」常驻卡：去掉启动后第一次点「全部打开」（`_termsRestored` / `_unopenedTerms` / `_restoresTerms` / `_restoreTerms`）。现在 = 「恢复」（没有活着的、只有开机前存下的）或「新建」（能新建文本终端时；不能时照旧按打开方式开）。
6. 「打开应用 ▾ → 终端」改走常驻卡同一条路（`openFavorite`，「恢复」时弹恢复列表），不再打开最近那个。
7. 新的共用折叠行 `fold_more.dart`（`FoldMore`）；`OtherFold` 改用它画行。

## 测试

- `test/ui/overview_test.dart` 新增：活着的终端列成虚线卡、点开、结束的不列、计数不变、计数筛选时不显示；别处开着上列；打开应用 → 终端 = 常驻卡（新建 / 恢复）；超过 6 个折叠；项目里「其他 N」+ 设备因项目终端出现；本机列 6 个折叠和「其他 N」。
- 改旧测试：「first says 打开 and reopens」→ 说「新建」并新建；「tapped before the list arrives」→ 等列表后新建；Linux「awaits missing terms list … and restores」→ 等列表后新建、活着的列在下面；`term_restore_test` favorite_verb 第一条由「打开」改「新建」；`side_panel_test` Linux 用例不再靠常驻卡全部打开。
- `test/ui/fold_more_test.dart` 新增。

## 我定的细节

- 列里顺序：这边开着的 → 标注未开 → 别处开着 → 活着的终端；终端按最近活动在前。
- 计数行（等你、在忙/空闲、流量、项目「N 个会话」）只算 `listed`；「设备」块数的是范围里显示出来的设备列（因项目终端而出现的设备也算一台）。
- 「其他 N」放在列的最下面（「常用」之后、版本行之前）；本机列放在「终端」段末尾。展开后变淡（和侧面板「其他」一样），列里有在等你的就在行前点一个点。
- 「其他 N」里的卡点一下先切到它所属的范围再打开（和侧面板「其他」一样）。
- 「还有 N 个」在本次运行内记住，不存盘；「其他 N」换项目就收起。
- 「终端」常驻卡在像素模式 / 不能新建文本终端的设备上照旧按打开方式开（`termsNewTarget`），说「打开」。
- 设备详情页的「终端」入口不动（不在这一步范围）。
