# 正式版语音换成微信离线识别（macOS + iOS）

日期：2026-12-01。分支 `feat/wx-official`。需求和用户的选择见 `docs/superpowers/plans/2026-12-01-rapp-wx-official-kickoff.md`「已定」一节，本文只写怎么做。

**推翻旧设计的两条**：`2026-11-28-rapp-wx-offline-asr-design.md` 的 W5/W6（「编译时只选一个引擎进二进制」「用不到的不打进去」）和它 §5.3 的「wx 构建没有模型就回 `unavailable`、不回退」不再成立。现在默认构建两个引擎都编进去，运行时选；解包代码（`pack.rs` + `zip`）也进 app。该设计其余部分（C 接口、16 kHz 推流、`finalGrace` 5 s 等）照旧。

标【我定的】的是这次实现时自己定的，用户可推翻。

## 1. 目标

1. 正式版（`scripts/package-macos.sh`、`scripts/build-ios.sh` 的默认产物）带微信引擎，**不带模型**。
2. 模型就绪（已下载、已加载）就用微信；其余任何时候（刚装、下载中、下载失败、空间不够、设备不支持、加载失败）用系统识别，行为和今天一样（含热词、`preparing`、权限提示）。
3. 第一次按住说话时在后台从微信自己的地址下载官方语音包；这一次和下载期间都用系统识别，不提示。
4. A12 及更早的 iPhone（没有 dotprod）不执行任何 `sdot`、不崩，只用系统识别。
5. 安卓正式版不动（记进 `tasks/todo.md`）；安卓 wx 验证版照旧能编。

## 2. 编译开关【我定的】

保留 `RAPP_SPEECH`，但默认值和含义改了：

| 值 | 含义 | 谁用 |
|---|---|---|
| `wx`（默认） | 两个引擎都编进去：`SpeechEngineAuto` 在模型就绪时用微信，否则用系统识别 | 正式版、平时开发 |
| `apple` | 只有系统识别，不链 Rust 语音库（等于旧的默认构建） | 出问题时的退路 |

- `gui/Speech.xcconfig`：`RAPP_SPEECH = wx`。`SWIFT_ACTIVE_COMPILATION_CONDITIONS` / `-Xcc -DRAPP_SPEECH_WX` / macOS 链 `librapp_speech_wx.a` 这套机制不变。
- `scripts/package-macos.sh`、`scripts/build-ios.sh`：默认 `RAPP_SPEECH=wx`。package-macos 因此每次都 `cargo build --release -p rapp-speech-wx`。
- 安卓的 `RAPP_SPEECH`（`scripts/build-android.sh`）是另一个开关，默认仍是系统识别，不受影响。
- 代价：直接 `flutter build macos` / Xcode 编 macOS 前要先 `cd rust && cargo build --release -p rapp-speech-wx`，否则链接失败；或者传 `FLUTTER_XCODE_RAPP_SPEECH=apple`。写进了 `gui/README.md` 和 `Speech.xcconfig` 注释。iOS 由 `build-ios.sh` 编 hub 库，没有这个问题。

## 3. 老 iPhone：只有一个函数用 dotprod

- `scripts/build-ios.sh` 不再给 `aarch64-apple-ios(-sim)` 设 `-Ctarget-feature=+dotprod`。整个 `rapp-hub-ffi` 按 iOS 默认特性（neon、aes、sha2）编。
- `rust/speech-wx/src/kernels.rs`：唯一含 `sdot` 的 `neon::dot2x4` 标 `#[target_feature(enable = "dotprod")]`；`dot()` 只有在 `fast()`（`is_aarch64_feature_detected!("dotprod")`，std 在 iOS 上读 sysctl `hw.optional.arm.FEAT_DotProd`）为真时才调它，否则走标量。
- C 接口 `wx_supported()` 返回 `fast()`。Swift 在 `wx_supported()` 为假时**什么都不碰**：不下载、不加载、不推流。`wx_load` 自己也再查一次，没有 dotprod 就拒绝（标量太慢，用不了）。
- 验证（2026-12-01，Mac 上）：`librapp_hub_ffi.a`（`--features speech-wx`，无 `+dotprod`）880 个目标文件逐个反汇编，`sdot` 只出现在 `rapp_speech_wx::kernels::neon::dot2x4`（8 条）；链好的 iOS `Runner` 里也是 8 条。
- macOS：Apple 芯片都有 dotprod，同一套代码。
- 安卓 wx 验证版仍给整个 `.so` 开 `+dotprod`（`build-android.sh` 的 sdot 检查照旧），它本来就只在支持的机器上装；`dot2x4` 的属性在那里是多余但无害的。

## 4. 运行时选引擎

新文件 `gui/macos/Runner/SpeechEngineAuto.swift`（`#if RAPP_SPEECH_WX`，iOS 共用），实现 `SpeechEngine`，里面各有一个 `SpeechEngineApple` 和 `SpeechEngineWx`。规则在 `Sources/RappSession/SpeechWx.swift` 的 `WxPlan`，有单元测试（`Tests/RappSessionTests/SpeechWxTests.swift`）：

- **启动**（Dart 调 `engine`）：设好路径；没有下载在跑就清掉 `.part` 和 `.tmp`（被杀掉的下载留下的）；`wx-asr` 目录在就后台加载。**启动不下载。**【我定的】只在按住时下，和「已定」一致，也免得用户还没用语音就耗 100 MB。
- **每次按住**（`SpeechPlugin.start` 先调新的 `pressed()`，再查权限）：
  - 不支持 → 系统识别，什么都不做。
  - 模型已加载 → 微信。
  - 正在加载或下载 → 系统识别，不再发起。
  - 目录在但没加载 → 系统识别，开始加载。
  - 目录不在 → 系统识别；剩余空间 ≥ 3 倍包大小就开始下载，否则记一行日志。
  - 每次按住最多发起一件后台工作，失败不提示，下一次按住再试。
- 权限、`start` 都转给这次按住选中的引擎。所以用微信时不需要「语音识别」权限，只要麦克风。
- `pressed()` 是协议里新加的方法，默认空实现；`SpeechEngineApple` 不用改。`SpeechEngineApple.swift` 去掉了 `#if !RAPP_SPEECH_WX`，两种构建都编；`makeSpeechEngine()` 挪到 `SpeechEngine.swift`。
- Dart 只在启动时读一次 `engine` 的回复：
  - `final_wait_ms`：支持微信的设备报微信的 5.1 s，不支持报系统的 1 s。【我定的】Dart 的等待只是兜底，系统识别仍在原生侧 0.9 s 内送出定稿，所以用系统识别时体验不变。
  - `denied` / `unavailable` 的提示文字用系统识别的：微信需要的权限是它的子集。
  - `name` 报当时选中的引擎；Dart 现在不用它。
- 热词：用微信时不用（「已定」）。
- 加载失败而目录在：删掉目录（同安卓），下一次按住重新下载。【我定的】只在 `wx_supported()` 为真时删，免得误删。

`SpeechEngineWx` 的改动：`prepare` 只记路径不加载；加了 `load()`、`isLoaded`、`isLoading`；加载失败删目录；去掉了「没有模型要放在…」的提示（不会再走到）。录音、推流、定稿的代码没动。

## 5. 下载（照安卓 `WxDownload.kt` 搬）

Rust（`rust/speech-wx/src/lib.rs`，`pack` feature，默认打开，iOS 经 `rapp-hub-ffi` 的 `speech-wx` feature 带上）：

- `wx_pack_info()` → `"URL\nSIZE\nMD5"`（来自 `pack.rs`）。
- `wx_unpack(pack, dir)` → 成功 NULL，失败返回原因；失败时删掉 `dir.tmp`；原有的 `dir` 在新包坏掉时保留（`pack::unpack` 先解到 `.tmp`、试加载、再改名）。
- `wx_supported()` 见 §3。

Swift `gui/macos/Runner/WxDownload.swift`：

- `URLSession`（ephemeral，不缓存，`waitsForConnectivity = false`，请求超时 30 s，总超时 1 小时）下载任务；iOS 上 `allowsExpensiveNetworkAccess = false`、`allowsConstrainedNetworkAccess = false`（流量、低数据模式下直接失败，下次按住再试）；macOS 不限。
- 收到的字节超过包大小立刻取消；HTTP 不是 200 算失败。
- 下载完立刻挪到 `local/wx-asr.part`，然后在后台：核对大小和 MD5（`WxPack.verify`）→ `wx_unpack` → 删 `.part`；失败时还删 `.tmp`。
- 成功后给 `wx-asr` 设「不进备份」（`isExcludedFromBackup`），再加载。【我定的】随时能重新下载的大文件不该进 iCloud 备份。
- 不续传，一次一个。iOS 切到后台时下载可能被系统中断，算失败，下一次按住重来。【我定的】不用后台 `URLSession`：100 MB 在 Wi-Fi 下几秒到几十秒，复杂度不值。
- 文件位置：`<数据目录>/local/wx-asr`（和验证版、安卓一样），旁边是 `.part`、`.tmp`。

## 6. 版权与分发

模型只从 `pack.rs` 里微信的地址下载到用户设备；不进安装包、不进仓库、不经我们的服务器。发版时用 `find`/`strings` 核对包里没有 `.xnet` 和 `dict.decoder.utf8.txt`。

## 7. 对发版的影响

- macOS 包多了 `librapp_speech_wx.a` 的代码（含 `zip`）：Runner 可执行文件 2.8 MB → 4.0 MB，约多 1.2 MB；不含模型。iOS 的 hub 库同样多出这部分代码。
- iOS 不再有整库 `+dotprod`，第一次编会全量重编 `rapp-hub-ffi`。
- 不需要新的 entitlement：macOS 没开沙盒，iOS 普通 HTTPS 下载。
- APK 检查（`package-macos.sh` 的 `apk_no_wx_check`）不变：安卓正式版仍不带微信。

## 8. 验证

- Rust：`cargo test -p rapp-speech-wx`（`wx_supported`、`wx_pack_info`、`wx_unpack` 坏包/不完整包/保留旧模型、无 dotprod 时 `load` 拒绝）。
- Swift：`swift test --filter SpeechWxTests`（13 项：解析包信息、路径、每次按住的选择、启动只加载不下载、空间检查只在要下载时问、MD5 和大小核对）。
- Mac 端到端（2026-12-01，用临时数据目录跑一个小程序，编进 `WxDownload.swift` + `SpeechWx.swift` + `librapp_speech_wx.a`）：没有模型时按住的计划是「系统识别 + 下载」；故意把大小上限设成 100 KB，0.4 s 被取消、什么都没留；正式下载 6.1 s，MD5 通过、解包得到 `.xnet` + `dict.decoder.utf8.txt`，没有 `.part`/`.tmp`；下一次按住的计划是「系统识别 + 加载」；加载后识别一段 `say` 生成的中文 wav 得到原句；加载后的按住走微信。错误 MD5 的下载：报 MD5 不对，`.part` 删掉，原模型保留。
- 留给实机的：见 `tasks/todo.md`「正式版微信语音实机检查」。
