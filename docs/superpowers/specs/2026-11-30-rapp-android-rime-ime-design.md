# 安卓平板内置输入法（Rime）设计

日期：2026-11-30。iOS 版的设计是 `2026-11-20-rapp-ios-rime-ime-design.md`，这份只写安卓和它不同的地方。没写到的，照 iOS 版。

## 1. 为什么

用户原话：「安卓 pad 上实体键盘时，输入法体验极烂。」「请在切实体键盘时，使用内置输入法。完全忽略外部输入法的交互。」

平板上的系统输入法是豆包和微信输入法。接实体键盘时，它们会弹自己的浮动条和候选窗，挡住写作版，按键也被它们先拿走。iOS 上已经有内置的 Rime（雾凇），接键盘时不经过系统输入法。安卓也要这样。

## 2. 目标、不做的、不能出现的

目标：

- 接着实体键盘、写作版的编辑区有焦点、开关开着、小按钮在「内」时，所有按键先给内置 Rime，系统输入法一个键都收不到，也不弹任何东西。
- 候选行、「中 / 英」标记、「内 / 系」小按钮、全局设置里的开关和词库，都和 iOS 一样。
- 不接键盘时，软键盘（豆包、微信）和现在完全一样，包括输入法上的「发送」。

不做：

- 不做软键盘上的内置输入法。软键盘照旧是系统输入法。
- 不做 armeabi-v7a、x86_64。APK 本来就只有 arm64-v8a。
- 不改 iOS 的行为。

不能出现：

- 「内」时系统输入法弹出浮动条、候选窗或者软键盘。
- 「内」时有按键漏给系统输入法，打出它的候选或者英文字母。
- 开关关着或者在「系」时，和今天不一样。
- 正在组的字因为切走、关写作版、退到后台而丢掉。

## 3. 约束

- 引擎和 iOS 同一个版本：librime 1.16.1，带 lua、octagram、predict 插件。雾凇和 OpenCC 的数据和 iOS 用同一份（`scripts/fetch.sh` 组装的 `RimeData`）。
- 预编译库来自 fcitx5-android 的 `prebuilt` 仓库，钉在提交 `3f987c60ae14`（2026-10-12），NDK 28.0 编的静态库。我们的 NDK 是 28.2，可以链接。
- 只放 arm64-v8a。
- 下载的文件全部核对 sha256，放在 git 忽略的目录里，不进仓库。
- 雾凇是 GPL-3.0，和 iOS 版的情况一样，见 iOS 版设计 §3。这份不另做处理。
- 发版的流程不变：`scripts/build-android.sh` 自己先下载、核对，再编译。

## 4. 做法（用户定了的）

【用户 2026-11-30 定】三种引擎来源里选了第一种：

- **A（选了）**：用 fcitx5-android 预编译好的 `librime.a` 和依赖库，写一个小的 JNI 桥，放在插件的 `android/` 里，实现和 iOS 同一个 `rapp/rime` 通道。Dart 侧几乎不用改。
- B：自己用 NDK 编 librime 和全部依赖。能控制所有编译选项，但 boost、glog 这些要自己维护，工作量大很多。
- C：拿同文（Trime）APK 里的 `.so`。它的 JNI 接口是给 Trime 自己用的，版本和符号都不稳定，升级时没法核对。

用户还定了：

- 「内」时，输入框告诉系统不需要输入法，豆包和微信完全碍不到。
- 写完规格直接做，中途不再问，做完合进本机 main。

## 5. 设计

### 5.1 目录

插件里加一个 `android/`，和 `ios/` 并列：

```
gui/packages/rapp_rime/
  android/
    build.gradle(.kts)     插件的安卓工程，CMake 编 JNI 桥
    src/main/cpp/          JNI 桥（C++）和 CMakeLists.txt
    src/main/kotlin/…      通道、引擎封装、按键换算、按键去向
    src/test/kotlin/…      纯 Kotlin 的单元测试（按键换算、按键去向）
    libs/arm64-v8a/        下载的静态库（git 忽略）
    include/               下载的 librime 头文件（git 忽略）
    src/main/assets/RimeData/  fetch.sh 从同一份 RimeData 拷来（git 忽略）
  scripts/fetch.sh         多下载安卓的库和头文件
```

`pubspec.yaml` 的 `platforms` 加上 `android`（`package: com.rapphub.rapp_rime`，`pluginClass: RappRimePlugin`）。macOS、Linux、Windows 照旧没有这个插件。

### 5.2 引擎

- JNI 桥只做 C API 的薄封装：`setup`、`initialize`、`start_maintenance`、`join_maintenance_thread`、`create_session`、`destroy_session`、`finalize`、`process_key`、`get_input`、`get_option`、`set_option`、`clear_composition`、`select_candidate_on_current_page`、`change_page`、`get_commit`、`get_context`、`get_version`，以及部署失败的通知。
- 生命周期照 iOS 的 `RimeEngine.swift`：主线程上 `initialize` 和 `start_maintenance`，后台线程等 `join`，回主线程建会话；加载期间别的调用一律不碰引擎。
- lua、octagram、predict 是静态链进去的，要保证它们注册上了（比如在 `setup` 之前调用 `rime_require_module_*`）。验收用雾凇的 lua 功能确认，见 §7。
- `update` 的内容和 iOS 一样：`commit`、`preedit`、`caret`（UTF-16 下标）、`input`、`ascii`、`menu`（`rows`、`cursor`、`previous`、`next`），按需加 `delete`。

### 5.3 词库和目录

- 自带数据：APK 里的 `RimeData` 在后台解压到 `filesDir/rime/shared`。用 `rapp_rime_data_version` 判断要不要重新解压：版本对得上就跳过，对不上就整个换掉。
- 用户目录：`filesDir/rime/user`，存编译结果和用户词库。删 app 就没了，不同步。
- 「我的目录」：`getExternalFilesDir(null)/Rime`。电脑用 USB 接上后，在「Android/data/com.rapphub.rapp/files/Rime」里能看到。判断条件和 iOS 一样：里面有 `default.yaml`。这个目录同时当共享目录和用户目录。
- 什么时候加载、什么时候释放：和 iOS 一样（总开关开着并且接着实体键盘时就在后台加载，之后常驻；关总开关就释放）。解压也算加载的一部分，期间状态是「部署中」。

### 5.4 按键怎么走

这是和 iOS 最不一样的地方。安卓上按键先经过系统输入法，再到 app 的界面。要让系统输入法一个键都收不到，按键必须在输入法之前截下来。

1. `MainActivity` 把 Flutter 的界面包在一个自己的外层 View 里（重写 `setContentView`），在外层 View 的 `dispatchKeyEventPreIme` 里先把按键交给插件。这一步发生在系统输入法之前。
2. 插件不要的按键（不满足下面第 3 条）原样放行，和今天一样。
3. 满足下面全部条件时，按键归内置输入法：
   - 总开关开着，当前会话的 app 配置没关掉，小按钮在「内」；
   - 写作版的编辑区有焦点（Dart 发 `active`）；
   - 接着实体键盘；
   - 引擎已就绪。
4. 归内置输入法的按键，没有一个经过系统输入法：
   - 引擎收下的，吞掉。
   - 引擎不要的可打印字符（比如英文模式下的字母），通过 Dart 插进编辑区，和 iOS 一样。
   - 引擎不要的其它键（方向键、组字为空时的退格、回车、Tab、Ctrl 组合键等），绕过输入法，直接交给 Flutter 的 View（`dispatchKeyEvent`），和今天它们到达 Flutter 时一样处理。
   - 修饰键（Shift、Ctrl、Alt）的按下和抬起，引擎和 Flutter 都要收到。Rime 靠 Shift 抬起切中英，Flutter 要知道修饰键的状态。
   - 一个键抬起时，去它按下时去的地方。Flutter 没看到按下的，也不让它看到抬起。
5. 连发：安卓自己会连发（按下事件重复来，`repeatCount > 0`），不用自己做。连发的键和第一次按下去同一个地方。
6. 按住 Shift 或 Ctrl 时点了屏幕：和 iOS 一样，Dart 发 `interrupt`，免得松开 Shift 时被当成切中英。
7. app 退到后台（`onPause`）时，正在组的字按原文上屏，和 iOS 的 `willResignActive` 一样。

【我定的】截按键的地方放在 app 的 `MainActivity`，不放在插件里。插件附着到 Activity 时 Flutter 的界面还没建好，没法在插件里包它；iOS 也是 app 的 `RappViewController` 接线。

### 5.5 「内」时系统输入法不出现

光截按键还不够：输入框有焦点时，豆包、微信接着实体键盘也会弹自己的浮动条。

- 「内」生效时（总开关开着、这个会话在「内」、接着实体键盘、引擎就绪），编辑区告诉系统它不需要输入法：Flutter 的 `TextInputType.none`。系统输入法收起，也不再弹。
- 条件不满足时（拔了键盘、切到「系」、关了开关、引擎没好），换回现在的类型，系统输入法照常出现。
- 只在安卓上这样做，iOS 不变。

如果模拟器上发现 `TextInputType.none` 挡不住某个输入法的浮动条，执行的人可以换别的办法（比如在原生侧收起输入法窗口），目标不变：「内」时屏幕上看不到系统输入法的任何东西。

### 5.6 打字即输入

写作版关着时在画面上打字母，安卓上是 Dart 把字母当文字插进写作版（`ComposerInsertEvent`，`letter: true`），没有原生的补发。

- 内置输入法生效时，这些字母按顺序进 Rime 的组字，不直接插成英文。
- 顺序要对：编辑区拿到焦点以后马上来的实体按键，必须排在这些字母后面。【我定的】把暂存的字母随 `active` 一起发给原生（同一条消息），原生先把它们送进引擎，再处理之后的按键。消息格式留给执行的人。
- 引擎不要的（比如英文模式），照旧插成文字。

### 5.7 实体键盘在不在

和 app 现在的判断一样：`Configuration.keyboard == KEYBOARD_QWERTY` 并且 `hardKeyboardHidden == HARDKEYBOARDHIDDEN_NO`（`RappApplication.kt` 的 `attachedOf`）。键盘接上、拔掉时 `MainActivity.onConfigurationChanged` 会被调用，也转告插件。插件的 `status` 带上 `keyboard`，和 iOS 一样。

### 5.8 Dart 和设置

- `RappRime` 里只在 iOS 上发通道的判断，改成 iOS 和安卓都发。
- `FlutterEditor` 默认的 `rime` 在安卓上也用 `RappRime.instance`。
- `main_android.dart` 传 `rime: RimeGlue.new`，`localIme` 改用 `RimeLocalIme`（打开写作版时切中文，和 iOS 一样）。
- 全局设置里「实体键盘用内置输入法」开关、词库、重新部署和状态，安卓上也显示；和「版本与升级」并存。
- 会话设置页的「接实体键盘时用内置输入法」，安卓上也显示。
- 文案和 iOS 一样。「我的目录」的说明写安卓的位置（§5.3）。

### 5.9 构建

- `scripts/fetch.sh` 多下载 fcitx5-android 预编译的 9 个静态库（librime、boost 的 container/iostreams/random、glog、leveldb、lua、marisa、opencc、yaml-cpp、zstd，按 CMake 链接实际要的为准）和 librime 的 4 个头文件，每个文件钉 sha256；把 `RimeData` 拷进安卓的 assets。已下载并且校验和对得上就跳过。
- `scripts/build-android.sh` 构建前先跑 fetch，和 `build-ios.sh` 一样。缺文件或者校验和不对就停下，提示跑哪个命令。
- 微信验证包（`RAPP_SPEECH=wx`）也带内置输入法，不另做开关。
- 记下 APK 变大了多少。

## 6. 留给执行的人

- JNI 桥的写法，Kotlin 和 C++ 之间怎么传 `update`（JSON、Map 或者数组都行）。
- 按键换算：安卓 `KeyEvent` 的键码、`getUnicodeChar` 和 meta 状态 → X11 keysym 和 Rime 修饰位。写成纯 Kotlin，配单元测试，照 iOS 的 `RimeKeyMap.swift` 的范围：字母、数字、标点、Shift、Ctrl、Alt、Meta、方向键、退格、Del、Esc、回车、Tab、空格、翻页、Home/End。
- 按键去向（吞掉 / 给 Dart / 直接给 Flutter / 放行）和「抬起跟着按下走」的记账，写成纯 Kotlin，配单元测试。
- CMake 链接哪些库、按什么顺序，以链接通过为准。
- 怎么在模拟器上验证（模拟器开实体键盘 `hw.keyboard=yes`；`adb shell input keyevent` 会走到 `dispatchKeyEventPreIme`）。

## 7. 验收

能自动测的：

- 按键换算和按键去向的 Kotlin 单元测试。
- `flutter analyze`、`flutter test` 照过；开关关着时 `FlutterEditor` 现有的测试全部照过。
- `scripts/build-android.sh debug` 编得过。

模拟器上（开实体键盘，系统输入法设成豆包，再换微信各一遍）：

1. 编辑区有焦点时打 `nihao`：候选行出「你好」，豆包、微信什么都不弹。
2. 空格、数字选字；回车上屏原文字母；Esc 清掉组字；单按 Shift 切中英，标记跟着变。
3. 不组字时：退格、方向键、回车发送和今天一样。
4. 按住退格、按住字母会连发。
5. 写作版关着时快速打 `nihao`：写作版打开后，这几个字母在组字里，顺序对。
6. 切到「系」：豆包照旧处理实体键盘；切回「内」，豆包又收起。
7. 全局开关关掉：和今天一模一样。
8. 不接键盘时，软键盘打字、输入法上的「发送」和今天一样。
9. 组字时按 Home 键退到后台再回来：组的字已经按原文上屏。
10. 雾凇的 lua 功能能用：打 `rq` 候选里有今天的日期。

真机（荣耀平板，接实体键盘），模拟器做完后列进 `tasks/todo.md`，等用户：

11. 第 1、2、3、5、6 条再看一遍。
12. 首次部署要多久，装好后引擎占多少内存。记下数字。
13. APK 大了多少。

## 8. 我定的，一览

- 截按键放在 `MainActivity` 的外层 View，`dispatchKeyEventPreIme`（§5.4）。
- 引擎不要的非文字键绕过输入法，直接交给 Flutter 的 View（§5.4）。
- 「内」时编辑区用 `TextInputType.none` 让系统输入法收起；挡不住时执行的人换办法（§5.5）。
- 打字即输入暂存的字母随 `active` 一起发给原生（§5.6）。
- 「我的目录」在 `getExternalFilesDir(null)/Rime`（§5.3）。
- 安卓上也用 `RimeLocalIme`（§5.8）。
- 微信验证包也带内置输入法（§5.9）。
