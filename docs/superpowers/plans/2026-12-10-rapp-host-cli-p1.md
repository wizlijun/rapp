# Host CLI 第 1 段 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `rapp host` 命令、Host 组件里的巡检和叫醒、`rapp-host.json`、跨 harness 技能生成。

**Architecture:** 新的纯逻辑 crate `rust/patrol`（`rapp-patrol`）做一轮巡检的全部判断和文件读写；终端列表和发汇报由调用方注入：CLI（`rust/cli/src/host.rs`）走本机 IPC，Host 组件（`rust/service/src/host/`）在进程内问 rapp-term、进发送队列。

**Tech Stack:** Rust（serde_json、chrono 本地时间），tokio（只在 cli 和 service）。

**Spec:** `docs/superpowers/specs/2026-12-10-rapp-host-cli-design.md`

## Global Constraints

- 不改 workspace version、不打 tag、不 push；Cargo.lock 只因新增 crate 而变。
- 不加 `cfg(windows)` 代码；路径一律 `Path::join`，替换文件用 rename + 重试 5 次、间隔 100 ms。
- 配置文件 `rapp-host.json`，状态目录 `.rapp-host/`；默认值见规格 §4。
- 叫醒句子以“巡检：”开头，最长 3000 字节（`rapp_term::pty::reply::MAX_TEXT`）。
- 汇报 key：`patrol`、`status`、`decide-<n>`、`daily`；文字以 `MM-DD HH:MM ` 开头，clear 为空。
- 巡检退出码：0 没事、10 要叫醒、1 没跑成、2 用法错。
- 构建在共享的 `CARGO_TARGET_DIR=/Users/bruce/git/rapp/rust/target` 里做（磁盘只剩 16G），`nice -n 19`。

## Review Focus

1. 已发.md 导入后不重发：decide-7 已 ask 过、daily 今天已发 → 第一轮不发这两个（task 1 测 `imports_sent_md_and_does_not_resend`）。
2. 第一轮没有上一轮快照时，组件不能把所有现存 blocked 都当新的报——原型会报；规格定“组件当第一轮，存快照不报变化”（task 1 测 `first_round_reports_nothing`）。
3. 同一个 rapp 错误连续几轮只叫醒一次，恢复后再出错再叫醒（task 1 测 `same_error_wakes_once`）。
4. 等你定里中间插入一行会让序号错位——按原型的“序号=第几条”处理，规格未要求更好，只保证不崩（task 1 测 decide 解析）。
5. Host 在忙或 blocked 时叫醒不送；忙超 30 分钟照送（task 3 的 plan 测试）。

---

### Task 1: crate `rapp-patrol`

**Files:** Create `rust/patrol/{Cargo.toml,src/lib.rs,src/config.rs,src/store.rs,src/terms.rs,src/decide.rs,src/rules.rs,src/sent.rs,src/round.rs,src/install.rs}`；Modify `rust/Cargo.toml`（members、workspace dep `rapp-patrol`）。

**Interfaces (Produces):**
- `Config::load(dir: &Path) -> Result<Config, String>`、`Config::default_json() -> String`、字段 `every_minutes: u64, report: Report, blocked_rounds: u32, files: Files, watch: Vec<String>, max_events: usize`。
- `Row`（id,name,state,seq,fg,cwd,by）与 `rows_from_ls(v: &serde_json::Value) -> Vec<Row>`（`term_ls`/`told` 的 `terms`）。
- `Store::open(dir) -> Store`；`Store::lock() -> Result<Lock, String>`；JSON 读写 `load<T>(name)`、`save(name, &T)`；`write_atomic(path, bytes)`；`append_line(path, line)`。
- `Patrol::begin(dir, now: NaiveDateTime, who: &str) -> Result<Patrol, String>`（拿锁、读配置和状态）；`patrol.round(terms: Result<Vec<Row>, String>) -> Round`；`Round.emits: Vec<Emit{key, level, text, force}>`（已去重过滤）；`round.sent(key, sink: bool, said: String)`；`patrol.finish(round, dry: bool, queue_wakes: bool) -> Outcome{line: String, sent: Vec<String>, wakes: Vec<String>}`。
- `emit_once(store, key, level, text, force, now, send: impl FnMut(&str,&str,&str)->(bool,String))` 同步版给 `rapp host emit`；CLI 和组件都是异步，所以 round 用“先决定、调用方发、再记结果”的三段式。
- `diff_now(dir, terms) / decide_now(dir) / rules_now(dir)`：只读查询。
- `wakes(dir) -> Vec<String>`、`take_wakes(dir, n: usize)`、`wake_line(reasons: &[String]) -> String`（“巡检：”+“；”连接，截 3000 字节）。
- `install(dir, harness: Harness) -> Result<Vec<PathBuf>, String>`，`Harness::{Claude, Codex}`；源文件 `include_str!("../../../integrations/host/rapp-host-*.md")`。

- [ ] 写测试（库内 `#[cfg(test)]`，tempdir）：`config_defaults_and_unknown_field`、`config_rejects_absolute_and_dotdot`、`diff_matches_bin_host`（没了/多了/类型变/blocked 状态号变/恢复/带着 error 没了）、`blocked_rounds_waits`、`decide_parse_and_answered`、`rules_marks_change`、`emit_dedupe_and_retry`（同内容 + sink true 不发；false 重发 1 次）、`imports_sent_md_and_does_not_resend`、`first_round_reports_nothing`、`patrol_round_log_line_and_status_time`、`daily_once_a_day`、`same_error_wakes_once`、`answered_decide_wakes_with_text`、`dry_run_writes_nothing`、`lock_is_exclusive_and_stale_after_10_min`、`wake_line_cut_at_char_boundary`、`install_claude_and_codex_block_replaced`、`shell_names_windows`（`pwsh.exe` 算 shell）。
- [ ] 跑 `cargo test -p rapp-patrol`，确认失败；实现；再跑确认通过；clippy `-D warnings`；提交。

### Task 2: CLI `rapp host`

**Files:** Create `rust/cli/src/host.rs`；Modify `rust/cli/src/{main.rs,args.rs}`、`rust/cli/Cargo.toml`。

**Interfaces:** Consumes Task 1。`host::parse(rest) -> Result<(What, Opts), String>`；`What::{Init, Status, Diff, Decide, Rules, Emit{key,text,level,force}, Patrol{dry}, Install{harness}}`；`Opts{dir: Option<PathBuf>, json: bool}`；`host::run(what, opts)`。

- [ ] 测试：`parse_commands`（每个子命令、`--dir`、`--json`、错误选项、缺 `--harness`）、`dir_order`（--dir > RAPP_HOST_DIR > cwd）、USAGE 里有 `rapp host` 各行。
- [ ] 实现：终端用 IPC `{"cmd":"term_ls"}`；发用 IPC `{"cmd":"emit","level","text","key","session"}`，sink = 回复的 `sink`；服务不在 → sink false。`patrol` 打印日志行，要叫醒时最后一行“要叫醒 Host：…”并退出 10。`status` 额外问 IPC `components` 看 host 的 `config.patrol`。
- [ ] `cargo test -p rapp-cli`、clippy；提交。

### Task 3: Host 组件巡检和叫醒

**Files:** Modify `rust/service/src/host/{plan.rs,component.rs}`、`rust/service/Cargo.toml`。

**Interfaces:** `HostCfg.patrol: bool`（设置字段 `patrol`，默认 false）；`Mem.wake: Option<String>`、`Mem::woke(&mut self)`；`Action::Push{term, seq, text}`（text 由 plan 决定：有叫醒就用叫醒句子）；`at_host` 在 `say` 为 None 但有叫醒时也能推；叫醒在 working 时等，working 超过 `WAKE_WORKING_MAX = 1800` 秒照送。

- [ ] 测试（plan.rs 的 Sim）：`a_wake_goes_when_idle`、`a_wake_waits_while_working_then_goes_after_30_min`、`a_wake_never_at_blocked`、`a_wake_resets_say`、`patrol_setting_parses_and_old_configs_stay`（`{"patrol":true}` 可解析；不带 patrol 的老配置照旧；`"patrol":1` 报错）。
- [ ] 实现 component：`look` 里 `cfg.patrol` 时，在线程里（限时 10 s）判断是否到时；到时问 `term::local(..{"op":"told"})`、`Patrol::round`、逐条 `state.outbox.emit`（重试 1 次）、`finish(.., queue_wakes=true)`；之后读 `wakes(dir)` 设 `mem.wake`；Push 成功后 `take_wakes`。没有 `rapp-host.json` → degraded“Host 目录里没有 rapp-host.json”。
- [ ] `cargo test -p rapp-service host::`、clippy；提交。

### Task 4: 技能源文件和文档

**Files:** Create `integrations/host/rapp-host-patrol.md`、`integrations/host/rapp-host-dispatch.md`；Delete `integrations/claude-code/rapp-host-{patrol,dispatch}/`、`integrations/AGENTS-host.md`；Modify `tasks/todo.md`（真机检查）。

- [ ] 写源文件（规格 §9 的规则冲突改法）；测 `skills_use_only_rapp_commands`（正文代码块里每行以 `rapp ` 开头）放在 Task 1 的 install 测试里；提交。

### Task 5: 收尾

- [ ] `cargo check --target x86_64-pc-windows-msvc -p rapp-patrol -p rapp-cli`（能过就把 service 也 check 一次）、`--target x86_64-unknown-linux-gnu` 同。
- [ ] `scripts/build-android.sh debug`（任务单要求）。
- [ ] 独立评审代理看整个分支，修重要问题。
- [ ] `git merge main`、在 main 上 `git merge --no-ff feat/host-cli-p1`。
