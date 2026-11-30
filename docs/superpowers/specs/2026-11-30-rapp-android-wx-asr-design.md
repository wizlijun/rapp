# 安卓用微信离线模型识别中文（验证版）设计

日期：2026-11-30
相关：微信离线识别（iOS/macOS）设计 `docs/superpowers/specs/2026-11-28-rapp-wx-offline-asr-design.md`（下文叫「wx 设计」；在主 checkout 里还没提交）、安卓平板设计 `2026-11-27-rapp-android-tablet-design.md`（U6 语音）、差距审计 `docs/superpowers/measurements/2026-11-30-android-ios-gap-audit.md`。

## 1. 为什么做

国内安卓手机大多没有系统自带的中文识别服务（没有 Google 的识别服务，或者有但不认中文）。现在的安卓版只走系统识别（`SpeechHost` 规则 1–5），这样的手机上规则 3 或 4 会把语音按钮关掉，用户根本看不到按钮。

iOS 已经有一个用微信输入法离线模型识别的编译选项（`RAPP_SPEECH=wx`）。这次把它搬到安卓，先给用户自己的手机做一个验证版，看看在国内安卓上能不能用、快不快。

## 2. 用户定下来的

1. **先自己验证。** 做一个微信版 APK，只装在用户自己的设备上。正式 APK 不变，模型从不分发。
2. **直接替换正式版。** 微信版用同一个包名（`com.rapphub.rapp`），用发版密钥签名，可以直接装在正式版上面，设备和设置都留着。微信版里关掉自动更新，不然下一次发版就会把它换掉。想回到正式版，就等下一个版本，或者手动重装。
3. 沿用 wx 设计里的 W4：**只用微信的模型和它的做法**，不调它的参数。分段、出中间结果的节奏、最后整段重解码，都用 `rust/speech-wx` 里现成的。
4. **多照搬 voicekey，少自己写**（用户 2026-11-30）。voicekey 的安卓版（`android/`，Apache-2.0，`rust/speech-wx` 就是从它拷来的）已经把这件事做完了：录音（`Recorder.kt`）、JNI 加识别线程（`android/rust/src/lib.rs` 的 `start`/`push`/`finish`/`free` 和 `Listener.onEvent`）、app 里下载官方语音包（`WtOffline.kt`）。这三块照它的写法拷过来，只改包名、接口名和接进 `rapp/speech` 的那一层。拷来的文件开头写明出处和 Apache-2.0，跟 `rust/speech-wx` 一样。
5. **模型在 app 里下载**（用户 2026-11-30，照 voicekey）：没有模型时按语音键，就从微信的地址下载官方语音包（约 100 MB），核对 MD5 后解包。不用连电脑。这一条改了 wx 设计 W6 里「解包只在命令行工具里」：解包代码进微信版 APK，正式版照旧没有。

## 3. 目标、不做的、做坏了算什么

目标：
- 微信版在 dotprod 的 arm64 安卓设备上能按住说话出中文：边说边出中间结果，松手后出最终结果，跟 iOS 微信版一样。
- 先在模拟器 emulator-5562（rapp-phone-36，用 Mac 的麦克风）上走通全流程。真机的速度和发热由用户自己测。

不做：
- 不进正式 APK，不进发版流程，也不进 `latest.json`。
- 不做下载进度条、设置页里的「下载模型」按钮。下载中按语音键提示「正在准备语音识别，请稍后再试」（现成的 `preparing`）。
- 不做 adb 推模型的脚本（改成 app 里下载了）。
- 不回退到系统识别。微信版只用微信模型，跟 iOS 一样。
- 不做热词。这个模型是纯 CTC，热词收下了也不用。

做坏了算什么（就算功能能用也不行）：
- 正式构建（不带开关）里出现任何 wx 代码、wx 的 `.so` 或模型文件。
- 微信版 APK 跟正式 APK 重名，或者能被 `scripts/package-macos.sh` 当成正式 APK 打进发版。
- 没有 dotprod 的手机一按语音键就崩（SIGILL）。这种手机要提示，不能崩。
- 模型、词表出现在仓库、APK 或者任何 release 里（app 运行时从微信的地址下载，不算）。

## 4. 现状（读代码得到的）

- `gui/android/.../SpeechHost.kt`：频道 `rapp/speech`，方法有 `available`、`start`、`stop`、`cancel`，没有 `engine`。Dart 的 `VoiceInput.loadEngine` 碰到 `MissingPluginException` 就保留默认值，所以现在安卓的等待时间（2 s）和文案来自 `gui/lib/android_voice.dart`。
- `gui/lib/main_android.dart`：先问 `available`（总共限 3 s），答了 true 才建 `androidVoiceInput()`。`main_state.dart:243` 会接着调 `loadEngine(localDir: data.localDir)`。
- `rust/speech-wx`：C 接口有 `wx_load`、`wx_stream_new`、`wx_push`（16 kHz 单声道 i16）、`wx_partial`（库自己控节奏，没到时间就返回空）、`wx_finish`、`wx_stream_free`、`wx_model_free`、`wx_string_free`。
- Apple 版 `gui/macos/Runner/SpeechEngineWx.swift`（iOS 共用）的做法：
  - 一条串行队列负责加载、推音频、取中间结果、最终解码和释放；
  - Dart 第一次调 `engine` 时在后台加载模型，没加载到就在下一次按的时候重试；
  - 没有模型时 `start` 回 `unavailable`；
  - `finalGrace` 5 s，`dartWait` 5.1 s；
  - 文案「需要麦克风权限」和「没有找到离线语音模型，要放在 <目录>」。
- `scripts/build-android.sh`：
  - 用 `cargo ndk` 编 `rapp-android-ffi`，拷到 `gui/android/app/src/main/jniLibs/arm64-v8a/`；
  - 核对正好有 10 个 `rapp_*` 导出，LOAD 段按 16 KB 对齐；
  - release 模式核对签名不是 debug 证书、zipalign 16 KB，输出 `dist/rapp-<版本>-android-arm64.apk`。
- 全局设置里的「版本与升级」：`main_mobile.dart` 收到 `update == null` 就不建升级器，手机设置页和平板全局设置都会把这一节藏起来。
- 模拟器 emulator-5562 的 CPU 有 `asimddp`（dotprod），可以跑。

## 5. 做法

### 5.1 考虑过的三条路

| | 做法 | 好处 | 代价 |
|---|---|---|---|
| A | 引擎挂进 `librapp_android.so`（`android-ffi` 加一个 feature，转到 hub-ffi 的 `speech-wx`），Kotlin 通过 JNI 调用 | 只有一个 `.so` | 整个 `.so` 都得开 `+dotprod`，没有 dotprod 的手机一启动 app 就可能崩，违背 §3；正式版和微信版的主库也不再是同一份 |
| **B（选这条）** | **单独一个 `librapp_speech_wx.so`**（新 crate，cdylib，里面是 `rapp-speech-wx` 加一层 JNI），只有微信版才编、才放进 APK；Kotlin 先查 dotprod，有才 `System.loadLibrary` | 只有这一个库开 `+dotprod`；主库跟正式版完全一样；正式构建里一点 wx 都没有；没有 dotprod 就根本不加载 | 多一个 crate，要防 jniLibs 里留着上次的旧文件（§5.5） |
| C | Kotlin 只录音，PCM 走频道交给 Dart，Dart 用 FFI 在后台 isolate 里识别 | 不用写 JNI | 跟 iOS/macOS「原生录音、原生识别」的结构不一样，Dart 要多管一个 isolate 和一套句柄 |

选 B：没有 dotprod 不崩、正式构建不带 wx，这两条硬要求它都满足，而且结构跟 Apple 版一样。iOS 那边必须把引擎塞进 hub 库，是因为两个 Rust 静态库会冲突（`duplicate symbol _rust_eh_personality`）；安卓是动态库，没有这个问题。（我定的）

### 5.2 Rust：`rust/android-speech-wx`

- 新 crate `rapp-android-speech-wx`，`crate-type = ["cdylib"]`，lib 名 `rapp_speech_wx`。依赖 `rapp-speech-wx` 和 `jni`。
- 跟 `android-ffi` 一样只给非 Windows 编（`#![cfg(not(windows))]`），这样 `cargo test --workspace` 和 clippy 在 Mac 上照常过。要编进 workspace 的 members（我定的；也可以不进 workspace、单独编，交给写计划的人，但必须保证 workspace 的门禁不坏）。
- **照 voicekey 的 `android/rust/src/lib.rs`**，只留微信离线这一条路（去掉它的登录、云端引擎、tokio）。JNI 函数挂在 Kotlin 的 `com.rapphub.rapp.WxNative` 对象上：
  - `prepare(dir: String): String?`：加载模型，成功回 null，失败回原因。模型按目录缓存，跟 voicekey 的 `wtlocal::load` 的 `CACHE` 一样，只加载一次；
  - `start(dir: String, listener: WxNative.Listener): Long`：开一次录音，0 表示失败。Rust 里开一条工作线程，照 voicekey `LocalEngine::run` 的循环：阻塞收一块音频，把排着的都收完，`push`，然后问 `Session::partial()`，有新的就回调 `onEvent(PARTIAL, text)`；音频通道关了就 `finish`，回调 `onEvent(FINAL, text)`；加载或识别出错回调 `onEvent(ERROR, 原因)`；
  - `push(h: Long, pcm: FloatArray, n: Int)`：照 voicekey，收 16 kHz 单声道 float，Rust 里用它的 `to_i16`（夹到 ±1 再乘 32767）转成 i16，送进通道；
  - `finish(h: Long)`：关音频通道，识别线程收尾后发 FINAL；
  - `free(h: Long)`：没 finish 先 finish，再释放句柄；回调仍会来，Kotlin 用 `gen` 丢掉过期的；
  - `ready(dir: String): Boolean`、`unpack(apk: String, dir: String): String?`、`info(): String`（URL、大小、MD5 三行，取自 `pack.rs`），照 voicekey 的 `wtoffline*` 三个。
  - `Listener.onEvent(kind: Int, text: String)`：PARTIAL=0、FINAL=1、ERROR=2，在 Rust 线程上调。`JavaVM` 在 `JNI_OnLoad` 里存下，回调线程用 `attach_current_thread_as_daemon`，跟 voicekey 的 `Sink` 一样。
- 工作线程用 `std::thread` 加 `std::sync::mpsc`，不引 tokio（我定的：voicekey 用 tokio 是因为它还有云端引擎）。
- 解包要 `pack` 模块：`rapp-speech-wx` 把现在的 `tool` 拆成 `pack = ["dep:zip"]` 和 `tool = ["pack", "dep:hound"]`，这个 crate 只开 `pack`。
- 每个 JNI 函数都 `catch_unwind`，panic 不能穿过 JNI。
- 编的时候只给这个 crate 开 `-C target-feature=+dotprod`：单独跑一次 `cargo ndk … -p rapp-android-speech-wx`，`RUSTFLAGS` 只在这一次里设（`CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS`）。主库那一次不带。注意两次共用 `target/` 时 rustflags 不同会重编依赖，这可以接受。
- 跟主库一样，LOAD 段按 16 KB 对齐。

### 5.3 Kotlin：识别引擎分两种

照 wx 设计的 W5/W6（「只有选中的那一个进二进制」）：两个引擎各是一块，编译时选一个进 APK。正式 APK 里连微信版的 Kotlin 类都没有，不只是没有 `.so`。

- 源码分两个目录，Gradle 按开关只加其中一个（`sourceSets["main"].kotlin.srcDir(...)`）：
  - `gui/android/app/src/system/kotlin/.../SpeechSelect.kt`：正式版用。它把频道交给现有的 `SpeechHost`。
  - `gui/android/app/src/wx/kotlin/.../SpeechSelect.kt`：微信版用。它把频道交给新的 `SpeechHostWx`，同一个目录里还有 `WxNative`。
  - 两边导出同一个函数，`RappApplication` 只调这个函数，不点名哪个类，也不用反射。函数名和签名由写计划的人定。
- **系统识别那套一行都不挪、不改**：`SpeechHost.kt` 原样留在 `src/main`。微信版里它照样会被编进去，没有关系，W6 管的是微信这一块不进正式版。正式版的语音行为跟今天完全一样，`engine` 照旧回 `notImplemented`。注意别回一个只带 name 的 map：那样 `loadEngine` 会把 `unavailableText` 冲成 null，「语音识别暂时不可用…」就没了。
- `SpeechHostWx` 自己注册 `rapp/speech` 频道，实现 `available`、`engine`、`start`、`stop`、`cancel`、`interrupt`。它跟 `SpeechHost` 接口一样，`RappApplication` 和 `MainActivity` 现在怎么调 `SpeechHost`，就怎么调它：`attach`、`detach`、权限回调、`interrupt`。它需要的麦克风权限请求照 `SpeechHost` 的写法再写一份，不去改 `SpeechHost`（我定的：重复几十行，换来正式版零改动）。
- `level`、`timing` 这些给 Dart 的事件，微信版能给就照 `SpeechHost` 的格式给。规则 5 的「识别器没反应」计时只属于系统识别，微信版不要。

`SpeechHostWx` 的行为：
- **`available`**：总回 true，让按钮出来。跑不了的原因放在 `start` 回的 `unavailable` 和 `engine` 回的文案里。这跟 iOS 微信版一样，没有模型也显示按钮，按下去再提示。
- **`engine`**（Dart 在启动后调一次）：
  1. 查 dotprod：`getauxval(AT_HWCAP)` 的 `HWCAP_ASIMDDP`（bit 20）。Kotlin 拿不到 getauxval，就读 `/proc/cpuinfo` 的 Features 里有没有 `asimddp`（我定的：读 cpuinfo，不为这个再开一个 JNI）。
  2. 有 dotprod 才 `System.loadLibrary("rapp_speech_wx")`，然后在后台线程加载模型。
  3. 回 `{name: "wx", final_wait_ms: 5100, denied: "需要麦克风权限", unavailable: <文案>}`。文案：
     - 没有 dotprod：「这台手机跑不了离线语音模型」；
     - 库加载失败：「离线语音模型加载失败」；
     - 其他（下载失败、解包失败、模型加载失败）：「离线语音模型没准备好，连上网再按一次」。
- **模型目录**：`filesDir/wx-asr`（app 自己的内部目录，跟 voicekey 的 `wtoffline` 一样）。Dart 传来的 `local_dir` 不用（我定的）。里面是解包出来的一个 `.xnet` 和 `dict.decoder.utf8.txt`。
- **下载**（照 voicekey 的 `WtOffline.kt` 拷）：
  - 按语音键时目录不在（`WxNative.ready` 是 false），就开一条线程下载，`start` 回 `preparing`；下载中再按也回 `preparing`；
  - `HttpURLConnection` 读 `WxNative.info()` 给的 URL，写到 `filesDir/wx-asr.part`，边下边算 MD5；不是 200、MD5 不对，删掉 `.part` 算失败；对了就 `WxNative.unpack`，删 `.part`；
  - 失败了记日志「voice wx: download failed: <原因>」，下一次按语音键重新下（不续传，我定的：voicekey 也不续传）；这一次 `start` 回 `unavailable`；
  - 日志「voice wx: downloading <大小>」「voice wx: model ready in Ns」；
  - 第一次按才下，不在启动时下（我定的：100 MB 不在用户没按的时候花）。
- **加载**：
  - 只加载一次，在一条单线程 executor 上调 `WxNative.prepare`；下载完、或者 `engine` 时目录已在，就先加载；
  - 加载期间来的 `start` 排队等加载结果；失败了下一次按的时候再试；
  - 日志「voice wx: model loaded in Nms」或者「voice wx: load failed: <原因>」。
- **录音**（照 voicekey 的 `Recorder.kt` 拷）：
  - `AudioRecord`，`VOICE_RECOGNITION`，16 kHz、单声道、`ENCODING_PCM_FLOAT`，每次读 320 个样本（20 ms），读线程 `rapp-mic` 阻塞读，读到就 `WxNative.push`；
  - 识别在 Rust 的工作线程上，不在读线程上；
  - 它算的音量（-50..-10 dB 映到 0..1）照 `SpeechHost` 的格式发 `level`；
  - 它的「全是 0」检测（后台被限制录音）：整段都是 0 就记日志，不另做提示；
  - `AudioRecord` 初始化失败：`start` 回 `unavailable`。
- **回调**：`Listener.onEvent` 在 Rust 线程上来，切回主线程（`Handler(mainLooper)`），只认当前这一次（`gen`）：PARTIAL 发 `partial`，FINAL 发 `timing` 再发 `final`，ERROR 发 `error {code:"failed"}`。
- **松手（`stop`）**：停录音，`WxNative.finish`，等 FINAL；结果是空就照现在空结果的处理；日志「voice wx: X.Xs of audio, final decoded in Nms」。Kotlin 这边 5 s 等不到就用最后一次的中间结果，跟 Apple 版的 `finalGrace` 一样；Dart 那边等 5.1 s。
- **取消、打断**（`cancel`，以及现有的 `interrupt`）：停录音，`WxNative.free`，不发 `final`。
- **一次只有一个录音**：新的一次按下，先取消上一次，跟现有的 `gen` 规则一样。所有回调都要检查还是不是当前这一次（`live`）。
- 热词：`start` 带来的 `hotwords` 收下不用。

### 5.4 Dart

基本不用改：`loadEngine` 已经会用 `engine` 回来的 `final_wait_ms` 和文案覆盖默认值。要核对的有三处：
- `androidVoiceInput()` 里先设好的 `unavailableText`，会不会被 `engine` 的回复覆盖（`loadEngine` 在 `main_state` 里晚一步调）。会覆盖就对了，要有测试。
- 语言提示 `androidVoiceLanguageHint` 说的是「用的是系统自带的识别服务」，微信版里这句是错的。`engine` 回的 name 是 `wx` 时，提示要换掉或者不显示（我定的：换成「用的是离线语音模型，只认中文」）。
- 自动更新：微信版不建升级器，「版本与升级」这一节就不出现（§5.5）。

### 5.5 编译开关和打包

`RAPP_SPEECH=wx scripts/build-android.sh release [--install emulator-NNNN]`：

- 不设 `RAPP_SPEECH`，或者设成别的：跟今天完全一样。另外要加两道保护：
  1. 编之前删掉 `jniLibs/arm64-v8a/librapp_speech_wx.so`（上次微信版留下的）；
  2. 打完包核对 APK 里没有 `librapp_speech_wx.so`。
- `RAPP_SPEECH=wx`：
  - 多编一次 `rapp-android-speech-wx`（只这一次带 `+dotprod`），拷进 jniLibs，核对它导出了 `Java_com_rapphub_rapp_WxNative_*` 这几个函数，LOAD 段 16 KB 对齐；
  - Gradle 通过 `--android-project-arg rapp.speech=wx` 拿到开关，据此选 §5.3 的源码目录，默认是 `system`（我定的；`flutter build apk` 支持 `--android-project-arg`）；
  - Dart 通过 `--dart-define=RAPP_SPEECH=wx` 拿到开关。`main_android.dart` 在 wx 时把 `update` 传 null，不建升级器；
  - 输出不叫正式包的名字：`dist/wx/rapp-<版本>-wx-android-arm64.apk`。`package-macos.sh` 只认 `rapp-<版本>-android-arm64.apk`，不会误收它。另外 `package-macos.sh` 要加一道：APK 里有 `librapp_speech_wx.so` 就停下。
  - 版本号和构建号跟 pubspec 一样（同一个 versionCode 可以 `install -r` 盖上去）。下一次正式版的 versionCode 更大，用户手动装就能回去。
  - debug 模式也可以带 wx（`RAPP_SPEECH=wx scripts/build-android.sh debug`），给模拟器测。debug 签名装不到正式版上面，模拟器上先卸了再装。
- 发版 session 照常调 `scripts/build-android.sh release`，不设 `RAPP_SPEECH`。正式包的语音行为不变：第 1 道保护兜底 `.so`，§5.3 的源码目录保证没有微信的 Kotlin 类。正式构建再加一道：`apkanalyzer dex packages` 或者 `dexdump` 查 dex 里没有 `WxNative`、`SpeechHostWx`。工具由写计划的人定，build-tools 里现成的就行。

### 5.5a 合并

这个分支照常合并进本机 `main`（我定的）。正式版只多了 Gradle 选目录、`SpeechSelect` 这一层和打包脚本里的检查，语音行为不变。发版 session 会因为改了 `gui/android/` 出一个补丁版本，内容上用户看不出变化，CLAUDE.md 对只改安卓的情况本来就是这么处理的。合并以后随时能从 `main` 打出同版本号的微信版，不用每次发版后再对齐版本号。`tasks/todo.md` 写一句：正式版语音没变，微信版怎么打；模型在 app 里第一次按语音键时下载。

## 6. 怎么算做完

模拟器 emulator-5562 上（用 debug 或 release 的 wx 包都行）：
1. 刚装好，按语音键：提示「正在准备语音识别，请稍后再试」，logcat 里开始下载；不崩。
2. 下载完，不重启 app，再按：中文出来，有中间结果，松手出最终结果；logcat 里有加载耗时和最终解码耗时。
3. 按住没说完就取消（拖出去或者切走）：不发出文字，下一次照常。
4. 连按几次、快速按放：不串、不卡、不漏放引擎句柄（看日志，没有报错）。
5. 「全局设置」里没有「版本与升级」。
6. 正式构建（不设开关）的 APK 里没有 `librapp_speech_wx.so`；语音行为跟今天一样（模拟器上英文系统，按钮照旧按规则走）。

门禁：`cargo test --workspace`、clippy `-D warnings`、`flutter analyze`、`flutter test`、`scripts/build-android.sh debug`（不带开关）都过；再加一次 `RAPP_SPEECH=wx scripts/build-android.sh debug`。

没有 dotprod 的设备模拟器上找不到。这一条靠单元测试：判断 cpuinfo 的函数，给一段没有 `asimddp` 的 Features 要回 false。

## 7. 留给写计划的人

- `jni` 跟 voicekey 一样用 0.21。
- `SpeechSelect` 的函数名和签名；`SpeechHostWx` 内部怎么分（录音、引擎线程、按键状态）。`SpeechHost.kt` 不动。
- 拷来的 voicekey 代码里跟这里无关的部分（登录、云端、Compose 状态）删掉，其余尽量不改。
- 新 crate 进不进 workspace members（进的话 Mac 上要编得过，比如 `jni` 在非安卓平台也能编）。
- Dart 测试：wx 的 `engine` 回复覆盖等待时间和文案；name 是 wx 时语言提示换掉；wx 时不建升级器。
- todo：`tasks/todo.md` 里「微信离线语音的安卓版：先不做…」这一行改成已在做，指向本文；加一节实机检查（真机速度、发热、内存，以及没有 dotprod 的手机）。
