# 安卓平板内置输入法（Rime）实现计划

> **For agentic workers:** 用户选了「写规格后直接做」，本会话自己按任务做（executing-plans），最后一个全分支审查。

**Goal:** 安卓接实体键盘时，写作版的按键先进内置 Rime（雾凇），系统输入法一个键都收不到、也不出现。

**Architecture:** 插件 `rapp_rime` 加 `android/`：C++ JNI 桥链接 fcitx5-android 预编译的 librime 静态库；Kotlin 实现和 iOS 同一个 `rapp/rime` 通道。`MainActivity` 把 FlutterView 包一层，在 `dispatchKeyEventPreIme` 里先交给插件。Dart 侧打开安卓的开关，「内」时编辑区用 `TextInputType.none`。

**Tech Stack:** Kotlin、C++17（NDK 28.2、c++_static）、CMake 3.22、Flutter/Dart。

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-android-rime-ime-design.md`

## Global Constraints

- 预编译库：`fcitx5-android/prebuilt` 提交 `3f987c60ae14`，只要 arm64-v8a；每个文件钉 sha256，放 git 忽略的目录。
- 词库数据和 iOS 同一份（`scripts/fetch.sh` 组装），用 `rapp_rime_data_version` 判断要不要重新解压。
- 通道名 `rapp/rime`，方法和字段和 iOS 一样；新增的只有 `active` 里的 `typed`。
- iOS 行为不变；开关关着时安卓行为不变。
- 不改版本号、不打 tag、不推送。

## Review Focus

1. 一个键按下去了，抬起去了别处（Flutter 卡住修饰键、⌘/Ctrl 组合失效）——`KeyRoute` 单测覆盖。
2. 「内」时有键漏给系统输入法（预 IME 截取放行了不该放行的）——`KeyRoute` 单测 + 模拟器 1、6。
3. 引擎加载中、加载失败时按键——必须走原路（放行），不能吞。
4. 打字即输入的字母在引擎没就绪时——照旧插成文字，不丢。
5. 退到后台时组字——按原文上屏。

---

### Task 1: 下载与构建接线

**Files:** `gui/packages/rapp_rime/scripts/fetch.sh`、`gui/packages/rapp_rime/.gitignore`、`scripts/build-android.sh`、`gui/packages/rapp_rime/pubspec.yaml`

- [ ] fetch.sh 增加安卓部分：15 个文件（10 个 `.a`、4 个头文件），按 `<库>/arm64-v8a/...` 原路径下载到 `android/prebuilt/`，钉 sha256；`RimeData` 拷到 `android/src/main/assets/RimeData/`。iOS 部分照旧；`--android` 只做安卓。
- [ ] build-android.sh 构建前跑 `fetch.sh --android`。
- [ ] pubspec `platforms.android: package com.rapphub.rapp_rime, pluginClass RappRimePlugin`。
- [ ] 验证：fetch 两次，第二次立即退出。

### Task 2: JNI 桥和引擎

**Files:** `android/build.gradle.kts`、`android/src/main/cpp/{CMakeLists.txt,rime_jni.cc}`、`android/src/main/kotlin/com/rapphub/rapp_rime/{RimeNative.kt,RimeEngine.kt}`

- `RimeNative`（`System.loadLibrary("rapp_rime")`）：`setup(shared,user,log,distVersion)`、`initialize(...)`、`startMaintenance(): Boolean`、`joinMaintenance()`、`createSession(): Long`、`destroySession(Long)`、`finalize()`、`processKey(Long,Int,Int): Boolean`、`input(Long): String`、`getOption/setOption`、`clear`、`select(Long,Int)`、`page(Long,Boolean)`、`update(Long): String`（JSON，字段同 iOS 的 update；caret 换成 UTF-16）、`version(): String`、`deployFailed(): Boolean`（通知里有 deploy/failure 时置位，`initialize` 清零）。
- JNI_OnLoad 里调 `rime_require_module_{lua,octagram,predict,grammar}`。
- `RimeEngine`：照 iOS `RimeEngine.swift`，解压放在加载线程里（`filesDir/rime/shared`，版本文件对不上就整个换）。
- [ ] 验证：`build-android.sh debug` 编过；模拟器上 `version` 返回 1.16.1。

### Task 3: 按键换算与去向（纯 Kotlin + 单测）

**Files:** `android/src/main/kotlin/com/rapphub/rapp_rime/{RimeKeys.kt,KeyRoute.kt}`、`android/src/test/kotlin/...`

- `RimeKeys.map(keyCode:Int, meta:Int, unicode:Int, plainUnicode:Int): RimeKey?`、`isModifier(keyCode)`、`typedText(meta, unicode): String?`；掩码同 iOS（shift 1、lock 2、control 4、alt 8、super 1<<26、release 1<<30）。
- `KeyRoute`：`enum Way { ENGINE, FLUTTER, SYSTEM }`；`down(code): Way?`（已在途的连发跟着第一次），`took/flutter/system(code)`，`up(code): Way`（默认 SYSTEM），`forgetAll()`。
- 单测：字母、Shift+字母、Ctrl+字母取原字符、方向键/退格/回车/空格的 keysym、修饰键；抬起跟着按下；连发跟着第一次；`forgetAll` 后抬起仍然吞掉。

### Task 4: 插件与 MainActivity 接线

**Files:** `android/src/main/kotlin/com/rapphub/rapp_rime/RappRimePlugin.kt`、`gui/android/app/src/main/kotlin/com/rapphub/rapp/{MainActivity.kt,PreImeFrame.kt}`

- `RappRimePlugin.shared`；`preIme(event: KeyEvent, flutter: View): Boolean`（true＝已处理，系统输入法不再看到）；`configChanged(Configuration)`；`pause()`。
- 通道方法同 iOS；`active` 多一个 `typed: String`，先按顺序送进引擎（ReplayPolicy 同 iOS：收下 / 文字给 Dart / ⌫ 给 Dart / 其余插成文字）。
- `MainActivity.setContentView(view)` 包一层 `PreImeFrame`。

### Task 5: Dart 侧

**Files:** `gui/packages/rapp_rime/lib/src/rapp_rime.dart`、`gui/lib/embed/flutter_editor.dart`、`gui/lib/embed/composer_model.dart`、`gui/lib/embed/remote_session.dart`、`gui/lib/main_android.dart`、`gui/lib/ui/side_panel.dart`、`gui/lib/pages/app_profile_page.dart`、`gui/lib/ui/main_window.dart`、测试替身

- `RappRime` 在 iOS 和安卓都发通道；`setActive(owner, on, {String typed = ''})`。
- `FlutterEditor`：安卓默认用 `RappRime.instance`；`typeLetter(String) → bool`（引擎就绪且「内」时暂存，随 `active` 发出；已激活时直接 `type`）；「内」生效时 `keyboardType: TextInputType.none`。
- `ComposerModel.typeLetter`：编辑区还没来时先存着，来了再交给它；交不出去就照旧插入。`ComposerInsertEvent(letter: true)` 走它。
- 设置：安卓也显示「实体键盘用内置输入法」开关、会话设置的开关、`RimeSettingsSection`（和「版本与升级」并存）。
- 测试：`flutter_editor_test` 加 `typeLetter` 和 `TextInputType.none` 的用例；`flutter analyze`、`flutter test` 全过。

### Task 6: 验证与收尾

- [ ] 模拟器（`hw.keyboard=yes`，豆包、微信各一遍）跑规格 §7 的 1–10。
- [ ] `scripts/build-android.sh debug`；记 APK 增量。
- [ ] `tasks/todo.md` 记真机检查 11–13；更新记忆；合并进本机 main。
