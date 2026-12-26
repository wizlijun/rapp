# 计划：rApp 认得 Gemini CLI

规格：`docs/superpowers/specs/2026-12-27-rapp-gemini-cli-design.md`。分支 `feat/gemini-cli`。一步一提交，先写测试。

## 1. 录像和样本
- `probes/gemini-p0/`：假接口 `fake.mjs`、`tty-shim.cjs`、`drive.mjs`（按步骤喂键、录字节）、`onlcr.py`（补上真终端的 \\n → \\r\\n）、`oscs.py`（列出 OSC）、`README.md`（怎么重录）。
- 样本放 `rust/term/testdata/ps/`：
  - `gemini-turns`：100×32，一句话、允许一次、拒绝、写文件、提问、慢回答、退出。中间重试的那段删掉（只是转圈），接上退出那几段。
  - `gemini-w40`：40×24，长命令被截、写文件、提问、退出。
  - `gemini-w60`：60×30，长命令折成 5 行，录到第一个确认框为止。
- `testdata/ps/README.md` 记一句出处。

## 2. 状态（`rust/term/src/pty/ps.rs`）
- 测试：`gemini-turns` 喂给 `Tracker`，状态顺序是 idle → working → blocked → working → idle …，最后清掉；每次回到 idle 记 `stopped`；`app` 是 `gemini`、`kind` 是 `permission`。
- 测试：标题的认法。四种开头加 80 个字才认；一个空格、长度不对、别的图标都不认；空标题只清 gemini 的记录。
- 实现：`gemini_title(text) -> Option<Message>`，`Tracker::feed` 里 `Event::Title` 走它。

## 3. 读确认框（`rust/term/src/pty/ask.rs`、`mod.rs`）
- 测试：样本回放到每个「Action Required」那一刻，读出：命令 `touch a.txt`（全）、`rm -rf build && echo gone`；写文件读成 `edit`；提问读成 `question` 加 Red/Blue/Green；60 列的长命令 5 行（全）；40 列被截的不全。
- 测试：不在最下面的框、没有 `Allow once` 的框、空闲的画面都读不出。
- 实现：`ask::gemini`；`Ps::reads_screen` 加 `gemini`；`Shared::asks` 分到它。

## 4. 一键批准（`rust/term/src/serve/commands/gated.rs`）
- 测试：`allow_keys` 对读成命令的 gemini 是 `1`，改文件、没读到的没有；`deny_keys` 是 `Esc`；人按 `1` 记成允许一次。
- 实现：两处各加一行。

## 5. 手机卡片（`gui/lib/phone/reply_model.dart`）
- 测试：gemini 等批准、读到全的命令：「允许」= `1`，「拒绝」= `Esc`；不全的没有「允许」、有提示；改文件的只有「拒绝」；一个单选问题给选项。
- 实现：`_gemini`。

## 6. 用量（做得完才做）
- `rust/service/src/ai_usage/`：`Provider::Gemini` 读 `~/.gemini/tmp/*/chats/session-*.jsonl` 里 `type=gemini` 那几行的 `tokens`、`model`（同一个 `id` 只算一次）。从 `LATER` 拿掉。
- 做不完：照旧在 `LATER`，报告写「没接入」。

## 7. 收尾
- `cargo test`（rapp-term，动了 service 就加 rapp-service）、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。
- Windows bundle：`/Users/bruce/rapp/agent/250068177/crew/gemini-cli-win/`。
- 报告：`/Users/bruce/rapp/agent/250068177/crew/gemini-cli-report.md`。
