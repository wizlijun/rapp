# rapp mcp install / check / uninstall / config Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `rapp mcp install|uninstall|check|config` so the owner puts rapp into the Claude desktop app in one step and sees at once whether it works and, if not, which one step to do.

**Architecture:** Three modules under `rust/cli/src/`: `mcp.rs` keeps the server (plus the stderr start mark and the new `What`), `mcp_conf.rs` owns the Claude config file (targets, order-keeping edit, install/uninstall, `config` text), `mcp_check.rs` gathers facts (IO) and judges six checks (pure functions), `mcp_proc.rs` finds the Claude main process and its start time per OS. The edit keeps every value byte for byte by parsing the top level and `mcpServers` into ordered `(key, Box<RawValue>)` lists (serde_json's `raw_value` is already on; `preserve_order` stays off).

**Tech Stack:** Rust (tokio, serde_json raw_value, chrono, libc on macOS, windows-sys on Windows).

**Spec:** `docs/superpowers/specs/2026-12-30-rapp-mcp-install-check-design.md` (§ numbers below are its).

## Global Constraints

- Exit codes: 0 done / already so / check clean; 1 not done / check has ✗; 2 usage; 6 risk card; 8 check has ! but no ✗ (§5.2).
- Results on stdout, reasons on stderr; `check --json` stdout is exactly one JSON object (R5.3).
- Paths shown to people: home as `~` (not on Windows) (R5.4).
- Copy (§12) is exact; changing a line means changing its test.
- No output ever contains another `mcpServers` item's values, nor `owner.token`/`ipc.token` (P1, P2).
- Do not turn on serde_json `preserve_order` (R7.4).
- install/uninstall (also `--dry-run`) need a non-empty readable `local/owner.token` (R6.9); check/config anyone (R6.10).
- check is read-only and over within 25 s; the trial within 15 s; `--version` probe within 3 s; risk_check 5 s (R9.1, R9.4).
- Tests never touch the real Claude config: temp dirs as HOME/APPDATA/LOCALAPPDATA.
- Worktree builds into its own `rust/target`.

## Review Focus

- A config that is pretty-printed with CRLF line ends: values copied raw keep their `\r`; the two re-laid-out levels use `\n`. Test: `crlf_file_keeps_values_and_is_valid_json` in Task 2.
- `rapp` inside `mcpServers` whose `env` holds a secret (e.g. an API key): install/check never print it. Test: `rapp_env_value_not_printed` in Task 3.
- Keys with escapes (`"a\"b"`, unicode) at the top level: re-escaped key round-trips to the same string. Test: `escaped_keys_round_trip` in Task 2.
- Child of the trial that forks and keeps stdout open after being killed: check still ends in time. Test: T34 with a script that runs `sleep` in background (`sleep 100 & exec sleep 100`) in Task 5.
- Log whose last 64 KiB starts mid-UTF-8 / mid-line: the partial first line is dropped, no panic. Test: `log_tail_cut_mid_char` in Task 5.

---

### Task 1: Parsing and the server's start mark

**Files:** Modify `rust/cli/src/args.rs`, `rust/cli/src/mcp.rs`, `rust/cli/src/main.rs`; Test `rust/cli/tests/mcp.rs`.

**Interfaces:**
- Produces: `pub enum mcp::What { Serve, Config { all: bool }, Install { dry: bool }, Uninstall { dry: bool }, Check { json: bool } }`; `Cmd::Mcp(crate::mcp::What)`; `mcp::run(What) -> !`; `pub fn mcp::start_mark(version: &str, up: bool, at: chrono::DateTime<Utc>) -> String`.

- [ ] Test `mcp_and_its_verbs` (args.rs): the five lines of §5.1 parse; `mcp foo`, `mcp install --json`, `mcp check --dry-run`, `mcp config install`, `mcp check --json --json` are Err (T52). USAGE lists the five lines.
- [ ] Test `the_start_mark` (tests/mcp.rs): stderr's first line matches `^rapp-mcp start version=\S+ service=(up|down) at=\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$`, `service=up` with the fake service, `service=down` without; stdout lines all JSON (T51).
- [ ] Implement: `run(Serve)` calls `ipc::call(risk_check, 5 s)` (risk card still exits 6 inside `reply`), writes `start_mark` to stderr, then serves.
- [ ] Run `cargo test -p rapp-cli mcp`; commit.

### Task 2: The order-keeping config edit (pure)

**Files:** Create `rust/cli/src/mcp_conf.rs`.

**Interfaces:**
- Produces:
  - `pub struct Want { command: String, env: Vec<(String, String)> }` — the item of §6.2/R6.6.
  - `pub enum Shape { Bad { line: usize, col: usize }, NotObject, Dup(&'static str), ServersNotObject }`
  - `pub struct Doc { top: Vec<(String, Box<RawValue>)>, servers: Option<Vec<(String, Box<RawValue>)>> }`, `Doc::parse(bytes: &[u8]) -> Result<Doc, Shape>` (BOM stripped, blank = `{}`, strict JSON, duplicate `mcpServers`/`rapp` = `Dup`).
  - `pub enum Change { Add, Fix { old: Option<String> }, Same, Remove, NotThere }`
  - `pub fn plan_install(doc: &Doc, want: &Want) -> (Change, Option<String>)` and `pub fn plan_uninstall(doc: &Doc) -> (Change, Option<String>)`: the change and the new text (None when unchanged).
  - `pub fn same(item: &Value, want: &Want) -> bool` (§6.3 一样), `pub fn others(doc: &Doc) -> Vec<String>` (names only).
- Layout: top level and `mcpServers` two-space, one key a line, untouched values raw; `rapp` itself re-laid out at its depth keeping its other keys raw; `args` written `["mcp"]`; trailing single `\n`; no BOM.

- [ ] Tests T4, T5, T7, T8, T9 (with the right line/col), T10, T11, T20 (pure), plus Review Focus `crlf_file_keeps_values_and_is_valid_json`, `escaped_keys_round_trip`. Each asserts the other items' raw bytes appear unchanged in the output and the output parses back with `same(...)`.
- [ ] Implement with a `Visitor` collecting `next_entry::<String, Box<RawValue>>()` into a Vec.
- [ ] Run tests; commit.

### Task 3: Targets, writing, install / uninstall

**Files:** Modify `rust/cli/src/mcp_conf.rs`, `rust/cli/src/ipc.rs` (expose `OWNER_OLD_SERVICE`), `rust/cli/Cargo.toml`; Test `rust/cli/tests/mcp.rs`.

**Interfaces:**
- Produces:
  - `pub struct Env { os: &'static str, home: Option<PathBuf>, appdata: Option<PathBuf>, localappdata: Option<PathBuf> }`, `Env::here()`.
  - `pub fn candidates(env: &Env) -> Vec<PathBuf>`, `pub fn targets(env: &Env) -> Vec<PathBuf>` (dirs that exist; Windows: each `Packages\Claude_*\LocalCache\Roaming\Claude` then `%APPDATA%\Claude`).
  - `pub fn want_here() -> Result<Want, ()>` (R6.5, R6.6).
  - `pub struct Said { out: Vec<String>, err: Vec<String>, code: i32 }`.
  - `pub fn apply(targets: &[PathBuf], want: Option<&Want>, dry: bool, home: Option<&Path>) -> (Said, bool /*changed*/)` (want None = uninstall).
  - `pub fn raced(before: Option<(SystemTime, u64)>, now: Option<(SystemTime, u64)>) -> bool` (T15).
  - `pub fn tilde(p: &Path, home: Option<&Path>) -> String`.
  - `pub async fn run_install(dry: bool) -> i32`, `pub async fn run_uninstall(dry: bool) -> i32`.
- Writing: backup `claude_desktop_config.json.rapp-backup` (same mode), temp `.claude_desktop_config.json.rapp-<pid>.tmp` created 0600 / original's mode, `sync_all`, race check, `fs::rename` (replaces on Windows too), re-read and `same`; on failure remove the temp, restore from backup or delete the new file. Symlink: operate on `canonicalize` (R6.3).
- Uninstall with no target: `M-NOT-THERE`, exit 0 (R8.2 over R6.4).

- [ ] Tests (integration, temp HOME; skipped on Linux): T1, T2 (0600), T3, T6 (mtime same), T12, T13, T14 (dir 0555 with a writable backup already there → `M-WRITE-FAIL`, no temp left), T16, T17, T18, T19, T20, T21, `rapp_env_value_not_printed`; unit: T15 `raced`, T22 with `apply` over two temp targets, `candidates` for windows with fake dirs.
- [ ] Implement; run; commit.

### Task 4: Claude's main process

**Files:** Create `rust/cli/src/mcp_proc.rs`; Modify `rust/cli/Cargo.toml` (windows-sys `Win32_System_Diagnostics_ToolHelp`, `Win32_System_Threading`, `Win32_Foundation`).

**Interfaces:**
- Produces: `pub enum Claude { Running(SystemTime), NotRunning, Unknown }`, `pub fn claude() -> Claude`; `pub fn is_claude_path(p: &str) -> bool` (ends with `/Claude.app/Contents/MacOS/Claude`).
- macOS: `proc_listallpids` + `proc_pidpath` + `proc_pidinfo(PROC_PIDTBSDINFO).pbi_start_tvsec`; any pid whose path is refused with EPERM and no Claude found = Unknown; earliest start wins. Windows: Toolhelp snapshot, `Claude.exe` (any case), `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `GetProcessTimes`; open refused = Unknown. Elsewhere Unknown.

- [ ] Test `is_claude_path` table; smoke `claude()` does not panic. V4 is checked by hand outside the sandbox.
- [ ] Implement; commit.

### Task 5: check

**Files:** Create `rust/cli/src/mcp_check.rs`; Modify `rust/cli/src/doctor.rs` (`Level::mark` pub(crate), `fix_of(code)`).

**Interfaces:**
- Consumes: Task 2 `Doc`, `same`; Task 3 `targets`, `want_here`, `tilde`; Task 4 `claude`.
- Produces:
  - `pub struct Line { id: &'static str, level: Level, what: &'static str, why: String, fix: Option<String>, args: Value, quoted: Vec<String> }`.
  - Facts: `pub enum Conf { Unreadable, Bad(Shape), Missing, Unusable(&'static str /*不在|不能执行|参数不是 mcp|不是一组设置*/), Old(String), Unknown, Good }` per target with its item and mtime; `pub enum Trial { NoStart(String), Risk, Exited(i32, String), Noise(String), Timeout, NotRunning, HostsErr(String), Good { tools: usize, hosts: usize } }`; `pub enum Log { Unreadable, Missing, Read(String) }`.
  - Judges: `program(version, path)`, `service(up: bool)`, `config(confs) -> Vec<Line>`, `restart(config_ok, tc, tp: &Claude, tm, now) -> (Line, bool /*via process*/)`, `trial(t, planned: bool)`, `log(l, restart_by_proc, version, now)`; `pub fn log_facts(text: &str) -> LogFacts { tm, vm, last: Vec<String>, errs: Vec<String>, marked: bool }`; `pub fn hhmm(t, now) -> String`; `pub fn version_lt(a, b) -> bool`.
  - IO: `pub async fn trial_run(cmd: &str, args: &[String], env: &[(String,String)], limit: Duration) -> Trial`; `pub fn trial_env(os, get: impl Fn(&str)->Option<String>, item_env) -> Vec<(String,String)>`; `pub fn read_tail(path) -> Log` (64 KiB).
  - `pub async fn run(json: bool) -> i32`.

- [ ] Tests T30 (every row of §9.1–§9.6 tables), T31, T36 (+ `log_tail_cut_mid_char`), T37, T38, T39, `trial_env` (T33); integration T32 (trial over the fake TCP service: only `risk_check` and `chat_ls` asked), T34 (never-exits script incl. background child, ≤25 s), T35 (noise, exit 3), T40 (all bytes and mtimes unchanged), T41.
- [ ] Implement: overall deadline 25 s; item not done = ? 「没查完」.
- [ ] Run; commit.

### Task 6: config text, docs, gates

**Files:** Modify `rust/cli/src/mcp_conf.rs` (`config_text(os: &str, all: bool, mac: &str, win: &str, env: &[(String,String)], head: &str) -> String`), `rust/cli/src/mcp.rs` (old config code removed), `docs/superpowers/specs/2026-12-29-rapp-mcp-design.md` §7 §8.

- [ ] Tests T50 (default one piece, `--all` two, order of §10 lines, JSON parses back, nothing written); update the old two config tests.
- [ ] Gates: `cargo clippy -p rapp-cli --all-targets -- -D warnings`, same with `--target x86_64-pc-windows-gnu`, `cargo test -p rapp-cli`; Windows bundle to crew/rapp-mcp-install-win/.
- [ ] On this Mac: `rust/target/debug/rapp-cli mcp check` (read-only), six lines into the report.
