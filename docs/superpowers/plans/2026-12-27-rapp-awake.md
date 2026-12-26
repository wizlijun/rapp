# 有活在跑时不睡，掉线后自动接回（awake）计划

规格：`docs/superpowers/specs/2026-12-27-rapp-awake-design.md`。分支 `feat/awake`，一步一提交，先测试后代码。

## 任务 1：服务里的「有活」判断（Rust）

- `rust/service/src/awake.rs`：`at_work`、`busy_terms`、`want`（带 2 分钟 `GRACE`）、各平台的 `command`。
- 测试：AI 工具在跑 / 等你算、Host 的算、常驻 / 结束 / 空闲不算、`st` 先于 `ps`、shell 只在 30 分钟内打过字时算、计数、GRACE 边界、macOS / Linux 命令行（Linux 不带 idle）。
- `no_lock.rs` 的 `supervise`、`Report`、`first_of_streak`、`wait_for`、`SETTLE` 开成 `pub(crate)`，复用。

## 任务 2：接上服务（Rust）

- `config.rs`：`awake: Option<bool>`，`awake()` 默认 true；测试默认开、存关读回。`prelogin.rs` 跟上字段。
- `state.rs`：`State.awake`；`status` 多 `awake`、`awake_held`、`awake_busy`、`awake_failing`。
- `lib.rs`：两处 State 构造、`awake::spawn`、停服务时 `awake.stop()`。
- `ipc.rs`：`set_awake`，记 `awake_set`。
- Windows：`hold` 走线程 + `SetThreadExecutionState`（`cfg(windows)`，要过 Windows 门禁）。
- testkit `service.rs`：`set_awake_saves_and_shows`。

## 任务 3：本机设置里的开关（Dart）

- `ServiceStatus` 读四个键，`ServiceClient.setAwake`。
- `local_section.dart`：「自动锁屏」下面加「有活在跑时不睡」开关和一行说明（挂着 / 挂不上 / 平时）。三语 ARB + `scripts/gen-l10n.sh`。
- 测试：`service_client_test` 读键、`local_section_test` 开关和三种说明。

## 任务 4：rapp-hub 退出后自己起来（Dart）

- `HubClient.respawn`、`respawnDelay`、`shutdown` 后不再起；`main.dart`、`main_mobile.dart` 给 `respawn`。
- 测试：hub 死了按退避起新的、起不来接着等、`shutdown` 后不起、没有 `respawn` 照旧。

## 任务 5：hub 回来时会话接回（Dart）

- `main_state.dart`：hub 下去不清自动重试；有 `respawn` 时「rapp-hub 已退出 / 已重启」冻住并等 hub；hub 回来 `_retryEach` + `devicesBack`。
- 测试：会话因 hub 退出断开后，新 hub 一起来就重新 `open` 同一个记录。

## 任务 6：断线时打的字进输入框（Dart）

- `term_stage.dart`：冻住时普通文字进 `composer.typeLetters`、打开输入框、第一次提示；带修饰键和功能键照旧不留。三语提示。
- 测试：冻住时打字 → 输入框里有字、没发到终端；没冻住照常发；方向键不进输入框。

## 任务 7：全量

- `cargo test -p rapp-service`、`-p rapp-testkit --test service`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。
- Windows 包：`git bundle` 到 `crew/awake-win/`，README 写要跑的测试和 sha256。
- 报告 `crew/awake-report.md`。
