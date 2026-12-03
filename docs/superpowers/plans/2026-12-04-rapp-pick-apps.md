# 选应用 6a：不再填包名，从排好序的列表里挑（feat/pick-apps，2026-12-04）

来源：plans/2026-12-04-rapp-session-phone-roadmap.md「选应用」；sotvault RAPP-261204-02。只改 app（gui/），不改被控端和协议。

## 改了什么

- 「打开应用 ▾」和设备详情页的包名框都去掉了；界面上不再出现包名（设备详情页应用行下面那行 id 也去掉了）。
- 每台设备记下在 rApp 里打开每个应用的次数和最后时间：`gui/lib/ui/app_opens.dart`（`AppOpens`），存在本机偏好目录 `devices/<id>/app-opens.json`，和 gui.json 放一起，不同步。
- 列表一份：`device_apps.dart` 的 `deviceAppGroups` / `rankedAppGroups`，菜单和设备详情页都用 `MainState.appGroupsOf(id)`：
  终端 → 屏幕（不变）→ 常用（★，按星标顺序）→ 经常打开（次数多的在前，一样多看最近）→ 正在运行 → 最近打开过（其余打开过的，最近的在前）。顶上筛选框照旧。
- 打开过、现在没运行的应用也列出来，行上写「没在运行」，点一下就按 id 启动；只在 macOS、Windows 设备上（`MainState.launchesById`，看设备的 os）。Linux 的 id 是进程，没运行的不列。
- 会话名不再是包名：`MainState.appNameOf` 先用传进来的名字，是 id 时依次找正在运行列表里的名字、打开记录里的名字、常用里的名字；`openOrSwitch` 和 `titleOf` 都走它。
- 删除设备时一并删掉它的打开记录。

## 文件

- 新增：`gui/lib/ui/app_opens.dart`、`gui/test/ui/app_opens_test.dart`
- 改：`gui/lib/ui/device_apps.dart`、`open_apps_menu.dart`、`devices_tab.dart`、`main_state.dart`、`terms_entry.dart`（去掉不再用的 `orderApps`）
- 测试：`device_apps_test.dart`（重写分组断言 + 排序）、`main_state_test.dart`（计数、重启后还在、名字、Linux）、`overview_test.dart`、`devices_tab_test.dart`、`short_pad_keyboard_test.dart`（原来用包名框测键盘焦点，改成筛选框）、`terms_entry_test.dart`（删掉 `orderApps` 的用例，行为由 device_apps_test 覆盖）

## 自己拍板的细节

1. **什么算一次「打开」**：`openOrSwitch` 里新开一个会话才算（已经开着/正在开的再点一次是切换，不算）。在发出打开时就记，不等结果——没了包名框，列表里的 id 都是对方给过的，打不开的情况很少。
2. **不记**：「终端」入口、`term:` 终端会话、`desktop:` 屏幕（它们有自己的卡），布局恢复、重连等不经过 `openOrSwitch` 的自动打开。
3. **经常打开最多 8 个**（`frequentMax`）；打开过一次的也算。超出的、没在运行的放到「最近打开过」。每台设备最多记 50 个（`appOpensMax`），满了丢最久没用的。
4. **分组标题**不带数量（以前是「应用（N）」，现在「正在运行」）。
5. **设备还没回应用列表时**（「正在读取…」）不列常用 / 打开过的，等列表到了一起出，避免行跳来跳去；离线设备本来就打不开。
6. **「终端」已显示时**，终端类 app（Terminal、iTerm2…）仍只在「终端」组里，不进排序组。
7. **能不能按 id 启动**只看系统：macOS、Windows 能；Linux、未知系统不能。设备关了「应用」能力（只给桌面）时也不列没运行的。
8. 没运行的应用若常用里只存了 id 当名字，用打开记录里的名字；都没有才显示原样。
9. 「对方没有可共享的窗口」在有可启动的旧应用时不再显示。
10. 打开记录只放本机，不同步（同步要动 DocSync，不划算）。

## 以后（6b）

被控端列出装了的应用进同一个列表（先 Mac），「经常打开」再参考系统的使用记录。
