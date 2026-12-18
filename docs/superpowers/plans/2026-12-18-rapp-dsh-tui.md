# dsh-tui 接入实施计划

- 日期：2026-12-18
- 规格：`docs/superpowers/specs/2026-12-18-rapp-dsh-tui-design.md`（§6 四段）
- 分支：`feat/dsh-tui`（worktree `.worktrees/dsh-tui`）。每段测完单独合进本机 main。
- 测试对象：dsh-tui 0.3.0-rc.3（brew）。不碰真的 `~/.dsh`：测试一律 `HOME=<scratchpad>/home-*`、`DSH_TUI_UPDATE_CHECK=0`，模型走本机假 Anthropic 接口（`DEEPSEEK_BASE_URL` + 编的 `DEEPSEEK_API_KEY=fake-not-a-real-key`）。
- 录屏：假接口下录的确认框、提问框原始字节（英文、中文）放进 `rust/term/src/pty/testdata/dsh/`，读屏测试用 rApp 自己的终端模拟器把它们画出来再读。

## 段 1：认出 dsh-tui，补门禁口子

目标：确认框（`Approval required` / `需要审批`）只有东家能答；开终端的程序（比如 Host）答不了。

1. `rust/term/src/pty/ask.rs`：新写 `dsh(lines, cols)`。认最底下的面板：`dsh> …` 提示行、整行 `─` 分隔线、面板、`session …` 行、页脚。
   - 标题 `Approval required` / `需要审批`，按键行 `[a] Allow once   [r] Reject` / `[a] 允许一次   [r] 拒绝` → `Ask{kind:"command"}`，文字取上面工具卡里 `$ ` 开头的命令（bash 以外的工具取工具卡标题），按钮 `Allow once`、`Reject`。
   - 标题 `Question · <header>` / `问题 · <header>` → `Ask{kind:"question"}`，文字是问题，选项去掉 `Other answer…` / `其他答案…`。
   - 别的都读不出（None）。
2. `rust/term/src/pty/ps.rs`：`reads_screen` 加 `dsh`。`Tracker` 里 `app=dsh` 的 `kind=question` **一律先当 permission**；只有读屏读到提问框才改回 question（同一个问题后面的快照沿用）；读到确认框保持 permission。这样 `answer_gated`、`takes_a_key`、`answers_permission`、审计、手机端看到的都是改过的 kind，不用一处处改。
3. `rust/term/src/pty/mod.rs` `asks`：加 `Some("dsh") => ask::dsh(..)`。
4. `rust/term/src/gate/never.rs`：`HARNESS_FILES` 加 `.dsh/profiles`；`SECRET_DIRS` 加 `.dsh/.credentials.yaml`；`allow_all` 加 `dsh-tui`（`DSH_PERMISSION_MODE=danger-full-access`、`--preset danger-full-access`）。发给 dsh 的文字里有 `/permission danger-full-access` 也拦。
5. `rust/service/src/host/check.rs`：`dsh-tui` 读 `~/.dsh/profiles/tui/cordis.patch.yml`：`defaultPreset: danger-full-access` 判全放开；有 `!!js` 判算不出。
6. 认名字：`gated.rs` `AGENTS`、`gate/words.rs`、`pty/ai.rs` `PROGS`、`gui/lib/embed/strip_tools.dart`、`gui/lib/model_tier.dart`（`vendorOfProg`、`aiClis`）。
7. `gui/assets/model_tiers.json`：Flash 的 match 加 `^deepseek-flash$`，id 仍是 `deepseek-v4.1-flash`。
8. 不做：`trust.rs` DEFAULTS 不加 dsh-tui（Host 默认能不能开，东家定，记进 todo）。

验收：
- 读屏测试：英文、中文的确认框读成 command，提问框读成 question，半画的、别的屏读不出。
- Tracker 测试：dsh 的 question 报上来先是 permission；读到提问框变 question；读到确认框还是 permission；下一次报 blocked 又回到 permission。
- 门禁测试：dsh 确认框时，终端里的调用方送文字、按键、`--allow-once` 都被拒（ONLY_PERSON / 拦）；提问框时送答案能过。
- 真 rApp 终端实测：本机装的 rApp（改之前）能被开终端的程序替东家点允许（口子在），改了以后的 `rapp-term` 拦住（测试输出）。
- `model_tier` 测试：`deepseek-flash` 认成 Flash；`deepseek-v4.1-flash`、`ones/deepseek-v4.1-flash` 不变。

## 段 2：手机上答确认框和提问

1. `gated.rs` `allow_keys`：`Some("dsh") if ps.ask.is_some()` → `a`；`deny_keys`：`r`。
2. `gate/prompt.rs` `classify_prompt`：dsh 的读屏结果给 `Ask{kind:"command"}`。确认框没有「总是允许」，不出这个按钮。
3. 手机：`gui/lib/phone/reply_model.dart`、`reply_table.dart`、`rust/term/src/pty/reply.rs` 让 dsh 的确认框出「允许一次 / 拒绝」，提问框出选项。
4. `gui/lib/hub_client.dart`、`rust/service/src/outbox/diff.rs`：去掉 dsh 的固定字样（`Waiting for your input…`、`Working…` 和中文）。

验收：东家在 app/手机点允许 → 送 `a`、点拒绝 → 送 `r`，审计记 allowed_once / denied；Host 的 `--allow-once` 仍被拒（没有放开的规则）；提问框的选项能点。

## 段 3：接回、用量、模型

1. `pty/resume.rs`：`dsh-tui --resume session-<uuid>`；id 从屏幕顶上 `DEEPSEEK HARNESS` 下面那行 `<模型> • session-<uuid>` 读（holder 每秒看一次，`/new` 换会话会重画这行）。不能先定 id，没读到就原样 `dsh-tui`（没有"接上一个"）。
2. 换会话的命令（`/clear`、`/resume`、`/sessions` 等，按 `/help` 核对）进 `STARTS_OVER`。
3. 用量：这次先放进 `LATER`，设置页列出、不计。计数（读 `~/.dsh/storages/session_projcache/sessions/*.json` 的 `tokenUsage.totals`，会话累计要自己做差）记进 todo。
4. 模型：`pty/ai.rs` 从页脚（屏幕最后一行 `<模型> · <effort> · …`）读当前模型和 effort，跟着 `/model`、`/effort` 变；卡片上显示。
5. 命令条：`gui/lib/embed/strip_cmds.dart` 加 dsh 的 `/new`、`/model`、`/sessions`（实测粘贴加一次回车就执行；带参数的第一次回车只插入补全，所以不放）。
6. `/permission danger-full-access` 写进配置的提示：卡片上能不能提示，做到哪一步写进报告。

验收：读到的会话号能预填成 `dsh-tui --resume <id>`；页脚读出模型和 effort；`deepseek-flash` 卡片显示 V4F·H（Flash 档）。

## 段 4：Host、诊断、安装

1. `rust/patrol/src/tools.rs`：加 `dsh-tui`（读 `.agents/skills`）。
2. `rust/service/src/host/login.rs`：读屏认「Connect a model / 连接模型」向导和 `MISSING_CREDENTIAL` 等错误码，`need: 在 dsh-tui 里 /login`。
3. `rust/service/src/diag/mod.rs`：dsh 不带第一句话启动，diag 不选它（或等 idle 再送）。
4. `integrations/host/*.md`：补登录说法。
5. Windows：没有包，只在 macOS/Linux 列它。

验收：Host 工具表里有 dsh-tui；没登录的屏幕认成要登录；诊断不选 dsh。

## 不在这次做、记进 tasks/todo.md

- 真模型（要东家给凭据或自己 `/login`）。
- Host 默认能不能开 dsh-tui（`trust.rs` DEFAULTS）。
- rApp 开它时要不要关更新检查和遥测。
- 要不要请上游把确认框报成 `kind=permission`。
