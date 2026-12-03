# 手机：画面铺满 + 会话里只留语音（7a–7e、8a–8d）

分支 `feat/phone-fit-voice`，2026-12-04。来源：`plans/2026-12-04-rapp-session-phone-roadmap.md` 第 2 步（RAPP-261204-03、04 已拍板）。只改手机界面（iPhone 和安卓手机共用 `gui/lib/phone/`）；平板、电脑不变。A 的大小一概不动。

## 改了什么

| 条 | 用户看到的 | 代码 |
| --- | --- | --- |
| 7a | 会话画面不再缩在中间 480 宽，横屏也铺满 | `session_view.dart` 不再套 `PhonePage`，画面占满安全区 |
| 7b | App 画面一打开就铺满、可拖动；双击在「铺满 / 整张」之间切 | `Picture(fill: true)`、`coverZoom`（`zoom_view.dart`）、`TouchGestures.onDoubleTap` |
| 7c | 会话里藏起状态栏和底部横条；「返回」浮在左上角 | `FoldFullscreen.phoneSession`，`phoneFormSwitch(onSession:)` → `PhoneShell` → `PhoneSessionView(onImmersive:)`；`PhoneFloatButton` |
| 7d | 「看原样」/ 直打的终端按屏幕宽度画，光标行始终看得见 | `TermStage(widthFit: true)`；仍是 `fit: false`，从不要 A 改行列 |
| 7e | 首页、卡片页、面板用满整个宽度 | `PhonePage`、`sheet.dart` 去掉 480 |
| 8a | 会话里没有快捷区（常用语条 + 按键行） | `InputDock(quick: false)` ← `composerLayer(quick:)` ← `stageOverlays(quick:)` |
| 8b | 底部只剩「按住说话」；右上角小 ⌨ 打开输入框和系统键盘；Esc、⌃C、命令在「⋯」里 | `PhoneReplyBar` 只剩语音；`session_more.dart`（复用 `showStripMenu`、`sendBarKey`） |
| 8c | 阅读视图最新几行跟着键盘、输入框、回复区让位 | `PhoneReadingView(top:, bottom:)`；回复区高度用 `_HeightReport` 量 |
| 8d | 直打时光标行抬到回复区上面 | `TermStage(cover:)` |

共用件：`phrase_strip.dart` 抽出 `showStripMenu`（「命令▾」「常用语▾」和手机「⋯」同一张表）、`useStripItem`、`stripWhyNot`；`key_bar.dart` 抽出 `sendBarKey`（按键行和「⋯」的 Esc、⌃C 同一条路）。

## 测试

- `test/ui/fold_fullscreen_test.dart`：会话里藏、回首页显示；平板形态不受影响；从会话展开回到平板的偏好。
- `test/phone/phone_shell_test.dart`：进会话藏、回首页显示（整条链路）；「fullscreen follows the manual pad」按新规则改了预期。
- `test/phone/widgets_test.dart`：`page centers at 480` 换成四个尺寸下用满宽度；`PhoneFloatButton` 56 点按区。
- `test/embed/touch_gestures_test.dart`：双击、太慢 / 太远是两次单击、没设回调时照旧、第二下拖动变平移。
- `test/phone/session_view_test.dart`：390×844、402×874、874×402、375×667 下画面铺满且没有 480、返回浮在左上、双击切整张再切回铺满、A 不改大小（7a–7c）；看原样按宽度铺满且只发 `fit: false`（7d）；没有快捷区、⌨ 只开输入框（8a、8b）；「⋯」有 Esc、⌃C、命令，Esc / ⌃C 发到终端，⌃C 在 App 画面发按键（8b）。
- `test/phone/session_reading_test.dart`：四个尺寸下键盘和输入框打开时最新一行在输入框、回复区、键盘上面（8c）；直打时光标行在回复区上面（8d）；「type square」改成右上角 ⌨（56）；钉住的卡片对齐回复区而不是 ⌨。
- `test/phone/matrix_test.dart`：会话里断言没有 `KeyBar`；没打开输入框时输入区里不再有平板的控件（豁免计数不再增加）；输入框打开时短横屏也保留卡片和回复区（以前在 844×390、678×466 让位）；⌨ 的点按区按 56 查。

## 我定的（全部做完，中途不问）

1. 会话里的回复区（钉住的卡片、结果一行、按住说话）仍最宽 480、居中：横屏一条 800 多宽的按住说话像横幅，不像按钮。画面本身铺满。
2. 首页、卡片页不设新上限：手机形态只在短边 < 600 时出现，横屏最宽约 930，用满即可；开发用的桌面手机形态才可能更宽，不为它设上限。
3. 安全区保留：刘海、灵动岛、底部横条的位置照旧让出来（键盘抬升的算法依赖它），只是不再有 56 高的返回行；藏起状态栏后没刘海的机型顶上多出 20。
4. 浮动按钮点按区 56（R36 不放松），按钮面 40 高、半透明底，画面从四周透出来；任务说的「≥44」由此满足。
5. 打字的 ⌨ 放右上角（和「⋯」「看原样」一排），底部整行留给「按住说话」；⌨ 打开后变「收起」，直打时变「收键盘」，和平板的输入键同一个开关。
6. App 画面也换成手机回复区（按住说话 + 右上 ⌨），不再用平板的圆按钮组；App 画面的语音条写「按住说话」，终端写「按住说话，回一句」。
7. 双击：第一下照常点到 A（一次单击），第二下不发给 A，只切「铺满 / 整张」。代价是手机上不能靠点两下在 A 上双击，用户已拍板要双击切换。
8. 手机 App 画面不显示「还原」，双击代替；终端「看原样」捏合放大后仍有「还原」。
9. 铺满倍数 = 刚好盖满舞台的那一档，最多 4。转屏时如果还停在上次铺满的倍数，就按新舞台重新铺满；手动缩放过就不动。双击切回整张后，不再自动铺满。
10. 「⋯」是「命令▾」那张表，上面加 Esc、⌃C 两个按钮；点按键发一次就关表。「常用语▾」不进「⋯」（拍板只列了 Esc、⌃C 和命令）。
11. 断网、冻结时「⋯」里的 Esc、⌃C 变灰不发，和按键行一样。
12. 会话里藏状态栏走现有的全屏通道（iOS 藏状态栏、底部横条淡出；安卓藏状态栏和导航栏，从边上一划拉出来）；从会话直接展开到平板时，平板回到「启动时全屏」和全屏按钮设的样子。
13. 断网条、锁屏提示、被控端提示挪到浮动按钮下面（往下 56），不被「返回」压住。
14. 阅读视图顶上留 56，最早的几行能滚到浮动按钮下面露出来。
15. 回复区高度在布局后量，下一帧生效（最多晚两帧），不做同步测量。

## 没做 / 留给以后

- AI 整理卡片在手机会话里的位置仍按平板按钮组算（多算了一个快捷区开关的高度），看起来略高，不影响使用。
- 第一帧画面先整张、下一帧铺满（铺满在帧后设置），实机上可能闪一下。
