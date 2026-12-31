# 手机圆桌的入职定制口子（rt-ios-onboard）

> 给做的人：照 superpowers:executing-plans 一步一步做。

**目标**：iPhone / iPad / Android 的圆桌网页视图有 `onboard` 这个 rt 口子（rt-ios-parity 第 19 行、第二节）：show / start / again / pick / files，形状照 Mac 窗口跑的 `rapp host onboard … --json` / `rapp host face pick … --json`。

**办法**：

- 手机没有 rapp 命令、没有服务。show / start / again / pick 交给一台电脑的服务跑：hub 的 `chat` 请求（和 say、rt_index 同一条路），新的 act `onboard_show`、`onboard_start`、`onboard_again`、`onboard_pick`。服务那边跑 `rapp host onboard` / `rapp host face pick` 同一份代码（`host::onboard::ipc`、`host::face::ipc`）。
- 东家凭据：配对过的手机就是东家的（`chat::request` 只收配对、验过钥匙的设备，say 已经这样当东家）。IPC 那边不变：Host 终端里没有东家凭据，照旧退出 5（T1）。客人设备到不了 `chat`（`peer::guest_may` 不含它）。
- 问哪台：那位 Host 自己的电脑在线就问它；不在线，问别的在线电脑（show 读的都是中心服务；start/again 那边会排着，等 Host 上线送到）。只有对方明确"没做"（不认识这个 act、没有中心服务）才换下一台；写的操作断在半路不重试（`Op::once`）。
- files：手机自己读中心服务（只读，和 center.dart 读衣服一样）：`host-face` 里那位的卡 → `host-face-<卡号>` 的 c1…（图）、卡上有 `voice_round` 时 `host-voice-<卡号>` 的 v1…（wav）→ 块 `hfb-<sha 前 16>-<k>` → 核对大小和 sha256 → 存进圆桌缓存 `onboard/<设备>/<名字>-<sha 前 12>.<扩展名>` → url 是页面自己的地址下的 `onboard/<设备>/<文件>`（iOS `rapp-chars://table/…`，Android `http://table.rapp-chars.invalid/…`）。原生两边的文件处理器认这个前缀，wav 给 `audio/wav`，网页能 fetch。
- hello 只在手机接了中心服务时列 `onboard`（和 tv 一样：入职的记录在中心服务里）。

## 任务

1. Rust：`rust/net/src/msg.rs` 的 `Op::once` 加三个写的 act；`rust/service/src/host/onboard.rs` 加 `paired`（只拿认识的字段拼 IPC 命令）和测试；`rust/service/src/chat/mod.rs` 的 `answer` 接上。clippy、相关测试。
2. Dart：`gui/lib/char_table/onboard.dart`（`CharTableOnboard`：问哪台、回答的形状、files 读中心服务进缓存）；`bridge.dart` 加 op 和参数检查；`char_table_page.dart` 接上；chat l10n 加几句（英中日）；测试 `test/char_table/onboard_test.dart`、`bridge_test.dart` 加几条。
3. Swift：`CharTable.swift` 的 `CharTableRt`（ops、参数检查）、`CharTableFiles`（`onboard/` 前缀、wav）；`CharTableTests` 加几条。
4. Kotlin：`CharTableRules.kt` 同上；`CharTableRulesTest` 加几条。
5. 门禁：clippy `--workspace --all-targets -D warnings`、`flutter analyze`、`flutter test test/char_table`；原生测试写给 zsh-3。报告。
