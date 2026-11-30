# 安卓对齐 iOS 审计（只读，2026-11-30，本机 main 61badd85）

范围：手机 + 平板。来源：Dart 平台判断、原生通道（`gui/ios/Runner/*.swift` 与共用的 `gui/macos/Runner/SpeechPlugin.swift`、`gui/packages/rapp_rime/ios` 对 `gui/android/app/src/main/kotlin/com/rapphub/rapp/*.kt`）、Rust FFI（`rust/hub-ffi` 对 `rust/android-ffi`）、安卓平板规格、`docs/superpowers/measurements/2026-11-29-android-phone-parity.md`、`tasks/todo.md`、git log。
下文路径省略前缀 `gui/android/app/src/main/kotlin/com/rapphub/rapp/` 时写作 `kt/…`。

先说结论：会话、快捷区、常用语、直打、捏合、AI 整理、中心服务、端口映射、解锁、分享、剪贴板、更新这些大块，安卓和 iOS 走的是同一份 Dart 和同一个 hub 库（`rust/android-ffi/Cargo.toml` 依赖 `rapp-hub-ffi`；`rust/hub-ffi/src/lib.rs:214-227` 两边同一组 Opts，只有 `quiet_paused` 安卓专有）。差距集中在：语音能不能用、中文输入法、被接管的提示、捏合放大的底图、边缘手势。

---

## 1. 没对齐的功能（按用户影响排序，共 7 项）

| # | 功能 | iOS | 安卓 | 用户少了什么 | 动哪里 | 大小 |
|---|---|---|---|---|---|---|
| 1 | 按住说话（以及靠它的 AI 整理、语音学习） | 系统识别器总在；还有微信离线引擎的验证版（`rust/hub-ffi/Cargo.toml` 的 `speech-wx` feature，`gui/ios/Runner/SpeechEngineWx.swift`） | 只用系统识别器，开机先判：没有识别服务（规则 3）或不能识别中文（规则 4）就不出按钮（`kt/SpeechHost.kt:107-131`）；3 秒没答也算不能用（`gui/lib/main_android.dart:28-33`）；之后坏过一次就永久关（`kt/SpeechHost.kt:90-95`，规则 5）。wx 引擎安卓不做（`tasks/todo.md:1764`） | 国内大多数安卓机没有可用的系统中文识别服务，语音按钮整个不见；跟着没有 AI 整理、语音学习 | 新做：把 `rust/speech-wx` 编进 `librapp_android.so` + Kotlin 录音推流；或接入厂商识别 SDK | 大 |
| 2 | 中文输入法：写作版自动切中文、实体键盘内置拼音 | 内置 Rime（`gui/lib/main_ios.dart:33`），打开写作版切中文、回画面切英文（`gui/lib/ui/main_state.dart:278-289`）；设置里有「实体键盘用内置输入法」（`gui/lib/ui/side_panel.dart:268-270`）、按应用切换（`gui/lib/pages/app_profile_page.dart:455`） | `NoLocalIme`（`gui/lib/main_android.dart:45`），所以 `imeIntent` 为空，设置里这两个开关都不出现（`side_panel.dart:264-270`）；规格 §2.2 明确不做 | 每次开写作版要自己切中文、回画面自己切英文；接蓝牙键盘打中文全靠系统输入法，Gboard 还会吃掉实体回车（`tasks/todo.md:1773`） | Kotlin 新做（切系统输入法受限，实际要自带 IME 或把 Rime 编进 NDK） | 大 |
| 3 | 捏合放大后，局部串流外面的底图 | 放大时只串可见部分，外圈用底图（`BaseTexture`，`gui/macos/Runner/SessionPlugin.swift:27-43`）垫着；`picture.dart:482-483` 读 `win.baseTexture` | 安卓同样发 `set_view` 只要可见部分（`gui/lib/embed/worker_session_port.dart:389-403`），但帧是 `ui.Image`，没有 `baseTexture`（`gui/lib/embed/session_port.dart:65` 只从 iOS 通道填），`backdrop` 恒为 false | 放大后拖动、缩放时，新帧到之前露出的地方是空的；点那里也不算点在画面上（`picture.dart:485-487`） | Dart + Rust：worker 留一张整窗低清底图交给 `RemoteWindow` | 中（需实机确认，`tasks/todo.md:1964`） |
| 4 | 会话时让出屏幕边缘手势 | 有会话在台上时 `preferredScreenEdgesDeferringSystemGestures = .all`（`gui/ios/Runner/RappViewController.swift:64-70`；c51ddbea 修过状态送达） | `sessionActive` 空实现（`gui/lib/android_channel.dart:54`）；规格 §8.1 第一版不申请排除区（`docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md:383`）；全仓库没有 `GestureExclusion` | 从画面左右边缘开始拖（拖窗口、选文字、滑滚动条）会被系统当成返回 | Kotlin：会话活着时给画面区设 `setSystemGestureExclusionRects`（每边最多 200dp） | 小 |
| 5 | 网络换了要告诉 hub 重绑 | 报四种情况：断、回来、接口类型变、网关/接口挪了（`gui/ios/Runner/IosPlugin.swift:183-192`，7a179f04） | 只有默认网络的 `onAvailable`/`onLost`（`kt/RappApplication.kt:196-205`） | 同一个网络对象下的变化（同一 Wi-Fi 换了 IP/网关、开关 VPN、IPv6 前缀变）不报，连接要等探测超时才恢复 | Kotlin：加 `onLinkPropertiesChanged`（比较地址和网关） | 小 |
| 6 | 语音识别语言 | 跟着系统首选语言，中文优先，英文用户识别英文（8dc2f1c9、39a1001e） | 写死 `cmn-Hans-CN`（`kt/SpeechHost.kt:500`；`gui/lib/android_voice.dart:1-3`） | 系统是英文、想说英文的用户只能被按中文识别 | Kotlin：按系统语言挑，规则 4 也要跟着改 | 小 |
| 7 | 第一次用「编辑」后的语言提示 | 松手选编辑也会弹语言提示（`gui/lib/embed/voice_button.dart:460` 的 iOS 分支） | 只在「发送」后弹，编辑那次不弹，推到下一次发送 | 第一次用编辑的人看不到「语音按中文识别…」 | Dart：460 行把 android 加进条件（先看写作版会不会挡住提示） | 小 |

不算差距、已核对的：后台（两边都在隐藏时立刻关会话，`gui/lib/ui/main_state.dart:3433-3469`；iOS 的 `beginBackground` 只是保证关的消息发得出去，安卓进程不会马上挂起）；日志（两边都只写到 stderr/logcat，`main_ios.dart:26`、`main_android.dart:38`）；图标（安卓自适应图标 bfdca0ce）；分享/打开文件（`kt/Files.kt:178-231`）；解锁口令（`kt/UnlockHost.kt`）；设备系统标记（`main_android.dart:46-49`）；实体键盘信号（56a75cd0 两边都加了）；端口映射（同一 hub Opts，`rust/hub-ffi/src/lib.rs:224`）；深链和通知两边都没有。

---

## 2. iOS 修过、安卓还没修的缺陷（共 3 项）

| 提交 | 缺陷 | 安卓现状 | 证据 |
|---|---|---|---|
| bbd88b4e（iOS 会话层给 A 的错误加 `host says: ` 前缀）；12602e67（接管提示） | 被别的设备接管：iOS 显示「这个窗口在 X 上打开了」，按钮叫「拿回来」；A 关 app 显示「远端关闭了 app」 | Rust 会话库把 A 的原话直接当原因（无前缀），Dart 只认带前缀的，所以安卓显示通用的断开文字，按钮是「重连」，A 关 app 也认不出 | iOS：`Sources/RappSession/EmbeddedSession.swift:315`；安卓：`rust/client-core/src/session/mod.rs:317`；判定：`gui/lib/ui/lifecycle.dart:65-73,90`、`gui/lib/ui/main_state.dart:6013`；todo 已记 `tasks/todo.md:1775`（Rust 里已有 `takeover_notice` 会去掉前缀，`rust/client-core/src/protocol.rs:556-557`，补前缀不会弄坏它） |
| 7a179f04 | 换网络后连不回来（iOS 当时补了「回来」和「换了 Wi-Fi/网关」两种上报） | 只补了一半：断开和新网络会报，同一网络对象下换网关/IP 不报 | iOS：`gui/ios/Runner/IosPlugin.swift:183-192`；安卓：`kt/RappApplication.kt:196-205`；规格 `…android-tablet-design.md:667` 只说了不去重，没说这一种 |
| c51ddbea | 全屏和会话状态要在窗口成为 key 之前就送到根控制器，否则边缘手势不让出 | 安卓根本没有这条路径：`sessionActive` 是空的 | `gui/lib/android_channel.dart:54`；`gui/lib/ui/background.dart:107-110` 照常调用 |

---

## 3. iOS 修过、安卓已经跟上的

- **共用 Dart 界面，安卓自动有**：语音按钮/波形/面板/舞台按钮 b5483ec5（Dart 部分）、dc61f793、b1dc1063、6d480f97、e7935848、45aaa02c、1402001e；按键区和输入块 206acf1f、ae0ab03f、0589a490、a1cc64ad、a4804eac、1a140317（`ios_dock.dart` 已并进各平台共用的 `input_dock.dart`，0c3e5a99）；写作版和软键盘 5e4350ad、4d2cc472；捏合手势 441c37a9、658ca0ca。
- **共用生命周期**：c75979ee、ff8cd0be（后台）；7a179f04 的 Dart 部分（`background.dart:63` 收 `pathChanged`）；d9a301e0 折叠退出全屏（`main_mobile.dart:148` 两边都套 `FoldFullscreen`）。
- **共用启动**：0eedf314 设备 id（`main_mobile.dart:82` 两边都调 `ensureDeviceId`）；14a063d3 本机页「中心服务」（`main_window.dart` 共用）。
- **共用 Rust 网络**：d89a74e6、48178b52（`net_changed` 重绑）、7362f212（收包空转）都在 `rust/hub`/`rust/net`，安卓链接同一个 hub 库。
- **iOS 原生修、安卓有对应做法**：
  - ca4cda3f「hello 必须第一个发」：Rust 会话在任何命令之前同步写 hello（`rust/client-core/src/session/mod.rs:183`），没有这个风险。
  - 8fb46971 / 103ca0d9 剪贴板只在主线程：安卓剪贴板在方法通道回调里（主线程），`kt/Files.kt:224-225`。
  - 1d76bb93、39a1001e 中文手机上识别中文：安卓写死中文（`kt/SpeechHost.kt:500`）。
  - 失去前台打断录音：iOS `SpeechPlugin.swift:34-40`，安卓 9a6fa2b7（`MainActivity` onPause）。
  - 32b0ac6a、e89d564d 区分 iPad/iPhone 标记：安卓按短边判（`main_android.dart:46-49`）。
  - d20204eb 图标满铺：安卓用自适应图标（bfdca0ce）。
  - 4391c8eb 边说边出字：安卓发 `partial`（`kt/SpeechHost.kt:298`）。
- **只有 iOS，不适用**：215b2b11 签名设置；Rime 的修复 8eec6451、d61b8b15、6c781a8e 等（安卓没有内置输入法，见第 1 节第 2 条）。

---

## 4. 已知还开着的安卓问题（tasks/todo.md，问题 19 项；另有约 49 项待实机检查）

**问题（会让用户碰到的）**
- 1768 第二次回前台重连用了约 21 秒
- 1769 被接管后 20–30 秒才显示断开
- 1770 自己结束会话也显示「意外结束: closed」（`rust/client-core/src/session/mod.rs:239` 正常结束的原因就是 `closed`）
- 1771 打开应用→「终端」会接到最近活动的 pty，可能是别的会话的
- 1772 用包名打开的应用，会话标注显示 bundle id
- 1773 Gboard 在屏幕上时吃掉实体键盘回车
- 1774 「结束会话」3 秒确认偏短
- 1775 断开原因没有 `host says: ` 前缀（即第 2 节第 1 条）
- 1776 本机页接入点一行显示中继地址（产品待定）
- 1762 松手瞬间 Activity 暂停会丢这句话、提示「没听清」
- 1763 ＋ 菜单开着按返回，菜单和写作版一起收
- 1779 台上有会话时 Activity 重建会走完整后台周期（关掉再重连）
- 1780 hub-ffi 接管旧 hub 最多阻塞 2–3 秒（只在热重启后）
- 1955 会话里置顶的等你卡片半透明，字透出来
- 1956 添加设备填错 ID 提示是英文，空着提交没提示
- 1957 「N 件等你」口径（产品待定）
- 1958 640x360 小手机进平板界面，概览状态格被裁
- 1959 360 高横屏键盘弹起时解锁框/标注框太挤
- 1764 微信离线语音安卓版没做

**待实机检查**：对齐检查 1749-1759（10 项）；首轮实机 1788-1797；P2/P3 实机 1799-1812（含语音按钮出不出现 1793/1799、图片剪贴板 1800、`localhost:2800N` 1804、App 内更新 1808）；安卓手机对齐 1963-1975（13 项，含捏合还原 1964、语音 1963）；直打 1992、1996，以及 2006、2010 两条留意项。

**过时条目**：1723、1725、1729、1739 还写着「未合」，但 cab34ce3、f8b76a1f、ca370b99、e9392168 都已在 main（58565ba5 合入），应勾掉或改写。

---

## 5. 没能确定的

- **国内安卓的联网授权**：iOS 先用一次系统请求探出「无线数据」弹框并等用户允许（`IosPlugin.swift:121-144`，`main_mobile.dart:178-210`）；安卓 `net()` 恒返回可用（`gui/lib/android_channel.dart:45`）。荣耀/华为/小米有按应用的联网开关，关着时 hub 会怎样没有记录，要实机看。
- **Swift 会话层的其它修复是否都在 Rust 会话库里有**：iOS 的会话走 `Sources/RappSession`，安卓走 `rust/client-core`（和 Linux 同）。`Sources/RappSession` 有几十个修复（例如 3068d7b0、799114be、8a2027d3 传文件，da955d74 重发窗口，0b5f3230 状态规则），我只核对了 hello 顺序和断开原因两条；其余要逐个对照 Linux 客户端，这次没做完。todo 1768/1769 的慢，可能就在这里，没定位到根因。
- **捏合底图的实际影响**（第 1 节第 3 条）：代码上确定安卓没有底图，但空白有多明显取决于局部串流的帧到得多快，要实机看（todo 1964）。
- **语音在国内机型上的覆盖率**：规则 1–5 的判法在代码里，但具体哪些机型能过，只能实机统计（todo 1793）。
- 没跑任何构建或测试（任务要求只读）。
