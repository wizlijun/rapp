# 安卓手机对齐 + 手机/平板手动切换 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 横着的手机（含折叠屏外屏）能一键进平板界面、一键回来；折叠屏开合照旧自动换；安卓手机上 iPhone 手机外壳的功能逐项对过、差异修掉。

**Architecture:** `FormSwitch`（`gui/lib/phone/form.dart`）多一个只在内存里的手动状态 `padWanted`，放在 `PhoneNav` 拥有的 `FormChoice` 里；两种外壳上的按钮改它，尺寸变了按规则清掉。换界面走现有的 `_fold` / `_unfold`，只是手动展开的落点看「现在在哪」。全屏改为跟着显示的界面走（`FoldFullscreen.formShown`），不再看窗口尺寸。

**Tech Stack:** Flutter（Dart），Android 模拟器（AVD），`rapp emit`。

**Spec:** `docs/superpowers/specs/2026-11-29-rapp-android-phone-parity-design.md`（下称「规格」）。规格引用的 iPhone 需求在主 checkout 里、未提交：`/Users/bruce/git/rapp/docs/superpowers/specs/2026-11-27-rapp-iphone-v1-requirements.md`（只读，不改）。

## Global Constraints

- 工作目录：worktree `/Users/bruce/git/rapp/.worktrees/android-phone`，分支 `feat/android-phone`。不碰主 checkout 里未提交的文档。不读 `docs/archives/`。
- flutter：`~/development/flutter/bin/flutter`（不在 PATH）。每次跑完在 `gui/` 里 `git checkout pubspec.lock`。
- 安卓：`export ANDROID_HOME=$HOME/Library/Android/sdk PATH=$HOME/.cargo/bin:$PATH`，每个 shell 调用都要带。
- `grep` 是 ugrep，用 `/usr/bin/grep`。
- 不改版本号（`gui/pubspec.yaml` 的 `version`、`rust/Cargo.toml`、`Cargo.lock`），不打 tag，不 push，不发版。
- 模拟器一律 `adb -s emulator-NNNN`；不打印原始 `adb devices`，不往真平板装。
- 接入点、key、设备密码不进输出、日志、提交、命令行参数、截图。不在界面上输入密码。不 `cat` `~/.rapp/android-release.*`。
- 自动规则不改：短边 < 600（`foldedShortSide`）是手机，否则是平板。
- `padWanted` 只在内存里；重启是关的（规格 §9 第 1 条）。
- 「⊞ 平板」只在显示手机界面且窗口宽 ≥ 600 时出现；「▯ 手机」只在 `padWanted` 让它成了平板（自动规则本来是手机）时出现（规格 §5.1）。
- 按钮点了立刻换；尺寸引起的换照旧等 250 ms（`phoneFormSettle`）。
- 落点：手动展开 = 手机首页 → 全景，会话 X → X 的窗口；「▯ 手机」和自动清掉照 F6/F7（规格 §5.2）。真开合照 F8 不变。
- 全屏：手动进平板 = 展开（照 `startFullscreen` / 上次按钮），回手机 = 合上（退出全屏）（规格 §5.5）。
- 界面上的字：手机按钮文字「平板」；平板顶栏按钮的提示「手机界面」。按钮 Key：`Key('pad-form-button')`（手机上的「⊞ 平板」）、`Key('phone-form-button')`（平板顶栏的「▯ 手机」）。
- 手机外壳可点处 ≥ `phoneTap`；平板顶栏图标照现有 `_icon`。
- 改了 `gui/android/` 或 `rust/android-ffi/` 的话，合并前跑 `scripts/build-android.sh debug`。
- 提交信息结尾：`Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. 手动进平板后，软键盘弹出/收起、App 退后台再回来：`padWanted` 不能被清，界面不能换（键盘不改 `MediaQuery.sizeOf`，但 resumed 时 `_judge` 会跑）。→ Task 1 测试 `'manual pad survives pause and resume'`。
2. 手动进平板时正好在 250 ms 稳定窗口里（刚转屏还没换完就点）：只换一次，不来回闪。→ Task 1 测试 `'tap during a pending settle swaps once'`。
3. 手动平板里会话 X 已经结束（被别处关掉）再点「▯ 手机」：落到首页，不报错。→ Task 2 测试 `'back to phone after the session ended lands home'`。
4. 平板界面在 844×390 里打开面板、全景这类占地方的东西，再点「▯ 手机」：菜单、面板收起（F13），回手机不残留。→ Task 2 测试 `'phone button closes pad menus'`。
5. 宽 ≥ 600 但自动规则就是平板的窗口（iPad、折叠屏内屏）不出现两个按钮中的任何一个。→ Task 2 测试 `'no form buttons on a natural pad'`。

---

### Task 1: `FormSwitch` 的手动状态

**Files:**
- Modify: `gui/lib/phone/form.dart`
- Modify: `gui/lib/phone/phone_nav.dart`（`PhoneNav` 拥有一个 `FormChoice`）
- Test: `gui/test/phone/form_test.dart`

**Interfaces:**
- Produces（`form.dart`）：
  - `class FormChoice extends ChangeNotifier`：
    - `bool get padWanted`
    - `bool get canWantPad` —— 现在显示手机界面且窗口宽 ≥ 600（由 `FormSwitch` 设）
    - `bool get showsPhoneButton` —— 现在显示平板界面、且是因为 `padWanted`（由 `FormSwitch` 设）
    - `void wantPad()`、`void wantPhone()` —— 按钮调；`wantPhone()` 等于清掉 `padWanted`
  - `FormSwitch` 新参数：`FormChoice? choice`、`String? Function()? here`（手机现在在哪个会话里，null = 首页或别的页）、`void Function(UiForm form)? onForm`（首帧和每次换完调一次，Task 3 用）。
  - `UiForm targetForm(Size size, {required bool padWanted})`：`formOf(size) == pad` → pad；否则 `padWanted && size.width >= 600` → pad；否则 phone。
- Produces（`phone_nav.dart`）：`final FormChoice form = FormChoice();` 在 `PhoneNav` 上。

- [ ] **Step 1: 写失败的测试**（加在 `form_test.dart`，用现有 `host()` / `size()` / `settle`，`host` 加 `choice`、`here` 参数传给 `FormSwitch`）

```dart
test('targetForm', () {
  expect(targetForm(const Size(844, 390), padWanted: false), UiForm.phone);
  expect(targetForm(const Size(844, 390), padWanted: true), UiForm.pad);
  expect(targetForm(const Size(390, 844), padWanted: true), UiForm.phone);
  expect(targetForm(const Size(599, 800), padWanted: true), UiForm.phone);
  expect(targetForm(const Size(1194, 834), padWanted: false), UiForm.pad);
});
testWidgets('canWantPad only on a wide phone window', ...);
  // 390×844 → choice.canWantPad false；844×390 → true；1194×834 → false（平板界面）
testWidgets('wantPad swaps at once', ...);
  // 844×390，choice.wantPad()，pump() + pump()（中间那一帧）→ find.byKey(padKey) 一个，不需要等 settle；
  // choice.showsPhoneButton true，canWantPad false
testWidgets('wantPhone swaps back with the fold landing', ...);
  // 接上：choice.wantPhone() → 手机；onFold 被调一次；padWanted false
testWidgets('manual unfold lands where the phone is', ...);
  // here 返回 null → s.overview true；here 返回 'X'（s.entries 里有 X）→ s.overview false、s.currentKey == 'X'；
  // entered 返回 'Y' 时，here 为 null 仍是全景（不照 F8）
testWidgets('portrait clears a manual pad', ...);
  // 844×390 wantPad → 平板；变 390×844 → padWanted 立刻 false；settle 后是手机；再变回 844×390 → 仍是手机
testWidgets('fold change clears a manual pad', ...);
  // 797×411 wantPad → 平板；变 673×841 → padWanted false，仍平板，showsPhoneButton false；变 411×797 → settle 后手机
testWidgets('manual pad survives pause and resume', ...);
  // 844×390 wantPad；handleAppLifecycleStateChanged(paused) 再 (resumed)；pump(settle*2) → 仍平板，padWanted true
testWidgets('tap during a pending settle swaps once', ...);
  // 390×844 手机；变 844×390（还在手机，没有 settle 要等，因为 target 仍 phone）；立刻 wantPad → 平板；
  // pump(settle*2) → 仍平板；onFold 次数 0
testWidgets('onForm reports the first form and each swap', ...);
  // 记录 onForm 的调用：首帧 [phone]；wantPad → [phone, pad]；wantPhone → [phone, pad, phone]
```

- [ ] **Step 2: 跑测试，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/phone/form_test.dart`
Expected: 编译失败（`FormChoice`、`targetForm` 未定义）

- [ ] **Step 3: 实现**

- `_judge` / `_settled` 里的 `formOf(_size!)` 改成 `targetForm(_size!, padWanted: choice.padWanted)`。
- `didChangeDependencies` 里尺寸变了：先算清掉条件（`formOf(新) != formOf(旧)` 或 `新.width < 600`），满足就清 `padWanted`（不通知换界面，由随后的 `_judge` 照 settle 换），再 `_judge()`。
- 监听 `choice`：`padWanted` 变了且 `targetForm` 和 `_form` 不同 → 取消 timer，直接走 `_settled` 的换界面路径（不等 settle）。
- `_unfold({bool manual = false})`：manual 时 spot 用 `PadSpot(overview: here() == null, key: here())`，`phoneEntered` 传 null。
- 每次 `_form` 定下来（首帧、每次换完）更新 `canWantPad` / `showsPhoneButton` 并调 `onForm`。`FormChoice` 的 setter 只在值变了时 `notifyListeners`。

- [ ] **Step 4: 跑测试，确认通过**

Run: `cd gui && ~/development/flutter/bin/flutter test test/phone/`
Expected: 全过（原有 form_test 用例不变）

- [ ] **Step 5: 提交**

```bash
git add gui/lib/phone/form.dart gui/lib/phone/phone_nav.dart gui/test/phone/form_test.dart
git commit -m "feat(gui): FormSwitch manual pad (padWanted) with fold/portrait clearing"
```

### Task 2: 两个按钮和接线

**Files:**
- Modify: `gui/lib/phone/phone_shell.dart`（`phoneFormSwitch` 把 `nav.form`、`here`、`onForm` 传给 `FormSwitch`；新增参数 `void Function(UiForm)? onForm`）
- Modify: `gui/lib/phone/home_screen.dart`（「rapp ▾」那一行右端放按钮）
- Modify: `gui/lib/phone/session_view.dart`（`PhonePage.trailing`：按钮在「看原样」左边；没有「看原样」时只有按钮）
- Create: `gui/lib/phone/form_button.dart`（`PadFormButton`）
- Modify: `gui/lib/ui/top_bar.dart`（固定那一排，全屏按钮前；算进 `baseIcons`）
- Modify: `gui/lib/ui/main_window.dart`（新参数传给 `TopBar`）
- Modify: `gui/lib/main_mobile.dart`（先建 `final nav = PhoneNav(...)`，`MainWindow(formChoice: nav.form)`）
- Modify: `gui/lib/main.dart:196`（桌面 `RAPP_PHONE_FORM=1` 同样传）
- Test: `gui/test/phone/phone_shell_test.dart`、`gui/test/ui/top_bar_test.dart`（没有就放 `main_window_test.dart`）

**Interfaces:**
- Consumes: Task 1 的 `FormChoice`（`canWantPad`、`showsPhoneButton`、`wantPad()`、`wantPhone()`），`PhoneNav.form`。
- Produces:
  - `class PadFormButton extends StatelessWidget { const PadFormButton({super.key, required this.choice}); final FormChoice choice; }` —— `ListenableBuilder` 听 `choice`，`canWantPad` 为假时 `SizedBox.shrink()`；为真时可点处 ≥ `phoneTap`，图标 + 「平板」，`key: Key('pad-form-button')`，点了 `choice.wantPad()`。
  - `MainWindow({..., FormChoice? formChoice})`；`TopBar({..., FormChoice? formChoice})`：`formChoice?.showsPhoneButton == true` 时 `_icon('phone-form-button', <竖着的手机图标>, '手机界面', formChoice.wantPhone)`。
  - `phoneFormSwitch` 里 `here: () => nav.now == PhoneView.session ? state.currentKey : null`。

- [ ] **Step 1: 写失败的测试**（用 `phone_shell_test.dart` 现有的整 app 搭法，真 `phoneFormSwitch` + `MainWindow`）

```dart
testWidgets('pad button shows only on a wide phone window', ...);
  // 390×844 首页：find.byKey(Key('pad-form-button')) 没有；844×390：首页有一个，进会话 X 后也有一个
testWidgets('pad button opens the pad, phone button comes back', ...);
  // 844×390 首页点 pad-form-button → pump() pump() → 有 MainWindow、s.overview true、有 phone-form-button；
  // 点 phone-form-button → 手机首页，没有 MainWindow
testWidgets('pad button from a session opens its window', ...);
  // 844×390 会话 X 里点 → s.overview false、s.currentKey == X
testWidgets('pad button from home after a visit goes to the overview', ...);
  // 进过 Y，回首页，点 → s.overview true（不是 Y）
testWidgets('back to phone after the session ended lands home', ...);
  // 手动平板在 X 里；X 从 entries 里去掉；点 phone-form-button → PhoneView.home，没有异常
testWidgets('phone button closes pad menus', ...);
  // 手动平板里打开一个菜单（顶栏的会话菜单或面板）；点 phone-form-button → 菜单不在了
testWidgets('no form buttons on a natural pad', ...);
  // 1194×834、673×841：没有 phone-form-button；600×800 也没有
testWidgets('drafts survive a manual swap', ...);
  // 手动平板在 X 写半句 → 点 phone-form-button → 进 X → 草稿还在；
  // 用 FakeTransport 记录：进手机时没有改尺寸请求
```

- [ ] **Step 2: 跑测试，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/phone/phone_shell_test.dart`
Expected: FAIL（找不到 `pad-form-button`）

- [ ] **Step 3: 实现**（按上面 Interfaces；`top_bar.dart:70` 的 `baseIcons` 在按钮出现时加 1，保持「这一排从不溢出」）

- [ ] **Step 4: 跑测试，确认通过**

Run: `cd gui && ~/development/flutter/bin/flutter test test/phone/ test/ui/`
Expected: 全过

- [ ] **Step 5: 提交**

```bash
git add gui/lib gui/test
git commit -m "feat(gui): 「平板」/「手机界面」 buttons switch forms by hand"
```

### Task 3: 全屏跟着界面走

**Files:**
- Modify: `gui/lib/ui/fullscreen.dart`（`FoldFullscreen`）
- Modify: `gui/lib/main_mobile.dart`（`_WindowSize` 不再调 `fullscreen.windowSize`；`phoneFormSwitch(onForm: fullscreen.formShown)`）
- Test: `gui/test/ui/fold_fullscreen_test.dart`、`gui/test/phone/phone_shell_test.dart`

**Interfaces:**
- Consumes: Task 1/2 的 `onForm`。
- Produces: `Future<void> FoldFullscreen.formShown(UiForm form)`：`phone` 等于原来的 `folded = true`（在全屏就退出），`pad` 等于 `folded = false`（`_want` 为真就进全屏）；值没变不做事。删掉 `windowSize`；`start(want:, size:)` 不变（首帧形态和尺寸规则一致；手动状态启动时总是关）。

- [ ] **Step 1: 改写 `fold_fullscreen_test.dart` 里用 `windowSize` 的用例为 `formShown`，并加：**

```dart
test('a manual pad on a short window goes fullscreen when wanted', ...);
  // start(want: true, size: Size(844, 390)) → 不全屏；formShown(pad) → setFullScreen(true)；formShown(phone) → false
test('the button inside a manual pad, then back to phone', ...);
  // start(want: false, size: 844×390)；formShown(pad)；setFullScreen(true)；formShown(phone) → 不全屏；
  // formShown(pad) → 又全屏（按钮记住了）
```

再在 `phone_shell_test.dart` 加 `'fullscreen follows the manual pad'`：`FakeFullscreen` 包在 `FoldFullscreen` 里，`startFullscreen` 开，844×390 点 pad-form-button → 全屏；点 phone-form-button → 不全屏；再手动平板 → 全屏，变成 390×844 → settle 后不全屏。

- [ ] **Step 2: 跑测试，确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/fold_fullscreen_test.dart`
Expected: 编译失败（`formShown` 未定义）

- [ ] **Step 3: 实现**

- [ ] **Step 4: 跑测试，确认通过**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/fold_fullscreen_test.dart test/phone/`
Expected: 全过

- [ ] **Step 5: 提交**

```bash
git add gui/lib gui/test
git commit -m "feat(gui): fullscreen follows the form on show, not the window size"
```

### Task 4: 矮窗口里的平板界面

**Files:**
- Test: `gui/test/ui/short_pad_test.dart`（新）
- Modify: 溢出处涉及的 `gui/lib/ui/*.dart`（视测试结果）

**Interfaces:**
- Consumes: 无新接口；直接用 `MainWindow`。

- [ ] **Step 1: 写测试**：尺寸 844×390、852×393、915×412、932×430、797×411；三套主题（`themeOrder`）；view padding 顶部 0（全屏）和 24（不全屏）。每种组合：全景、面板开着、会话台（图形会话 + 输入块开着）三个画面，`tester.takeException()` 为 null，没有 `RenderFlex overflowed`；顶栏每个可点图标的尺寸不小于现有平板标准（照 `test/ui/main_window_test.dart` 里已有的检查写法）。
- [ ] **Step 2: 跑测试**：`cd gui && ~/development/flutter/bin/flutter test test/ui/short_pad_test.dart`。有失败就记下是哪个画面、哪个尺寸。
- [ ] **Step 3: 修溢出**。怎么收（顶栏收起什么、面板宽度）由实施者定；收了什么写进 Task 7 的验收清单。只改 `gui/lib/ui/`，不改 ≥ 600 高窗口里的现有样子（`test/ui/` 现有测试全过就是证据）。
- [ ] **Step 4: 跑测试**：`cd gui && ~/development/flutter/bin/flutter test test/ui/`，全过。
- [ ] **Step 5: 提交** `fix(gui): pad form fits a landscape phone (390–430 tall)`。

### Task 5: 模拟器：手机、折叠屏

**Files:**
- Create: `docs/superpowers/measurements/2026-11-29-android-phone-parity.md`（先写「折叠屏」一节）

- [ ] **Step 1: 建 AVD**（`avdmanager create avd`）：`rapp-phone-36`（`medium_phone`，android-36）、`rapp-small-36`（`small_phone`，android-36）、`rapp-phone-34`（`medium_phone`，android-34）、`rapp-fold-36`（`7.6in Foldable`，android-36）。`hw.keyboard=no`（手机）、`hw.ramSize=4096`。
- [ ] **Step 2: 编 debug 包装上**：`scripts/build-android.sh debug`，`adb -s emulator-NNNN install -r`。
- [ ] **Step 3: 接上这台 Mac**：照安卓 P0 记录（`docs/superpowers/specs/2026-11-27-rapp-android-p0-findings.md` 里写 `hosts.json` 那段）的办法写进模拟器，不经过界面输入、不打印内容。
- [ ] **Step 4: 折叠屏量尺寸**：内屏、外屏各两个方向，用 `adb shell wm size` / `wm density` 或 App 的调试面板算出逻辑尺寸，写进记录。内屏两向短边 ≥ 600、外屏两向 < 600；不满足就停下报告，不改 600。
- [ ] **Step 5: 走规格 §6.2 的 2–5**（开合用 `adb -s … emu fold` / `unfold`，半折用扩展控制面板的姿态或 `emu posture`）。每条写「过 / 不过 + 现象」，证据（截图路径在 scratchpad，不进仓库；截图里不能有接入点、key、ID）。
- [ ] **Step 6: 提交记录** `docs(measurements): android fold emulator checks`。不过的条目回到对应 Task 修，修完再补记录。

### Task 6: 安卓手机逐项对照

**Files:**
- Modify: `docs/superpowers/measurements/2026-11-29-android-phone-parity.md`（加「对照表」一节）
- Modify: 差异所在的 `gui/lib/phone/*.dart`、`gui/lib/android_*.dart` 等（视结果），配 widget 测试
- Modify: `tasks/todo.md`（不当场修的）

- [ ] **Step 1: 造场景**：这台 Mac 上在 scratchpad 目录开一个临时终端，用 `rapp emit`（`rapp emit --help` 看用法）造出等你、在干活、做完、评审几种状态。会发输入的按钮（「允许」「撤不回」）只在这个临时终端的卡片上点。不跑真 Claude Code 的确认，不跑 `git push`。造不出来的卡片在 widget 测试里用假数据看，表里注「假数据」。
- [ ] **Step 2: 在 `rapp-phone-36`、`rapp-small-36`、`rapp-phone-34` 上按规格 §7.1 的表逐行看**，每行填「一样 / 不一样（怎么不一样）/ 安卓没法做（为什么）/ 只有真机能看」。语音识别、AI 整理卡片在模拟器上不可用时填「只有真机能看」。离线：断模拟器网络。更新小点：用已有 widget 测试的假更新状态。字体放大 1.3：`adb shell settings put system font_scale 1.3`，看完改回 1.0。
- [ ] **Step 3: 修**：只动 Dart 外壳或安卓胶水的差异，每处先写一个能复现的 widget 测试，再修，跑 `flutter test test/phone/ test/ui/`。要动协议、hub、Rust 或新做一块界面的，写进 `tasks/todo.md`「安卓手机对齐」一节，不修。
- [ ] **Step 4: 修过的在模拟器上再看一遍**，表里改成「一样（已修，提交 xxxx）」。
- [ ] **Step 5: 提交**：修复按差异分开提交；记录 `docs(measurements): android phone parity table`。

### Task 7: 待办、真机清单、门禁

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1: `tasks/todo.md` 加「安卓手机对齐和平板切换」一节**：已做的一行；真机清单 —— 规格 §6.3 三条、Task 4 收了什么、Task 6 里「只有真机能看」的每一行、普通安卓手机上「⊞ 平板 / ▯ 手机」和开合各走一遍。另记两条给用户的提醒：iPhone 需求 F2 补一句横持可手动进平板（该文件未提交，不改）；安卓平板设计 §2.2「手机不验收」已过时。
- [ ] **Step 2: 门禁**：`cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test`，然后 `git checkout pubspec.lock`。改过 `gui/android/` 或 `rust/android-ffi/` 就再跑 `scripts/build-android.sh debug`。偶发失败（如 `android_update_test` 的 'two quick installs…'）单独重跑并记下。
- [ ] **Step 3: 提交** `docs(todo): android phone parity checks`。
