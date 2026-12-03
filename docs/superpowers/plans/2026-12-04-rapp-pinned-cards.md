# 第一步：常驻卡不再消失（计划）

结论：`docs/superpowers/plans/2026-12-04-rapp-session-phone-roadmap.md`（讨论在 sotvault RAPP-261204-01）；修订 `2026-12-03-rapp-project-devices-design.md`「墙」。

## 改动（只动 `gui/lib/ui/overview.dart` 的 `_Column`）

1. `defaults` 只在本机列和计数行筛选时为空；项目 / 自由区里照样算。
2. 「桌面」位从这台设备的全部会话（`state.listed`）里取，不只取范围内的；列里的会话按 key 去掉它。
3. 「常用」= `splitByScope(idleFavorites).inside` 里这台设备的，去掉已经是常驻卡的。
4. 「没有打开的 app」：本机列有终端卡或有人接入时不显示。

## 测试（`gui/test/ui/overview_test.dart`）

- in a project: 终端 and 桌面 stay on top of every column; 常用 keeps only the project's（含贴了项目但没开会话的设备、自由区）
- 本机 with its 终端 card does not also say 没有打开的 app

## 不在这一步

- 「终端」卡和「打开应用 ▾ → 终端」统一行为：第二步。
