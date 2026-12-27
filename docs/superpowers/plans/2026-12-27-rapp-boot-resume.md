# 开机接回（boot-resume）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 开机（重启、系统升级）后，rapp-term serve 把关机时被带走的小弟、东家有程序在跑的终端按原编号重开、接回对话，Host 组件叫醒 Host 一次给一张单子；Windows 同样。

**Architecture:** 挑名单是纯函数（新模块 `serve/boot.rs`），serve 在已有的常驻重开循环（`serve/commands/restart.rs`）里把名单上的也开出来，结果记在已有的 `restart.json`（`kept::Book`）；新请求 `boot` / `boot_told` 给 Host 组件读单子。codex、agy、没钉的 claude 在 holder 里干完第一轮后自动 `/rename rapp-<key>`（复用 park 的起名）。Windows 补 `--bare` 和把重开循环编进去。

**Tech Stack:** Rust（tokio、serde_json），rapp-term、rapp-patrol、rapp-service；技能 Markdown。

**Spec:** `docs/superpowers/specs/2026-12-27-rapp-boot-resume-design.md`

## Global Constraints

- 只接「被关机带走的」：`end` 是 `signal`（且在关机那一刻前 180 秒内）或没有 `end`；快照在这次开机以前；没清掉。
- 小弟、东家的：24 小时（86400 秒）以内，最多 20 个（最新的）；常驻、接管的不受这两条限制。
- Host 自己的终端（`term/hosts.json` 里的编号，最近 16 个）不由 serve 重开。
- 东家自己开的只有空 shell（快照没有 `cmd`、`prog`、`resume`）的不回来。
- 门禁不放宽：小弟按 Host 算，东家的按不是 Host 算；10 分钟 3 次就停。
- 叫醒时机：都有结果，或第一个重开后 180 秒，或名单定下后 600 秒。单子超过 1500 字节就只给路径 `.rapp-host/boot-resume.md`。
- 自动起名：停下 3 秒、3 秒没人打字、一个程序最多 3 次，只送 `/rename rapp-<key>`；不读任何工具的数据目录。
- 每个 crate 的 worktree 自己的 `rust/target`；测试 `nice -n 19`、`-j 4` 以内。
- 开 pty 的测试（`rust/term/tests/serve.rs`、testkit）沙箱里跑不了，写好、编过，报告里列出来给沙箱外跑。

## Review Focus

- 东家白天关掉的窗口（signal，早于关机那一刻 3 分钟以上）重启后不能跳回来 → Task 1 `a_window_closed_long_before_the_shutdown_stays_away`。
- serve 在 Host 组件已经标了新 Host 以后才定名单：旧 Host 号要按「标的时间早于开机」找 → Task 1 `the_old_host_is_the_last_marked_before_boot`。
- serve 重启（同一次开机）不能重定名单、重开第二遍 → Task 1 `the_same_boot_keeps_its_batch`（`ensure`）。
- 名单上的终端开出来后又被关掉，不能再回来（不是常驻） → Task 2 集成测试 `a_boot_row_comes_back_once`。
- 自动起名时有人正好在打字：不送回车、不再试 → Task 3 `no_tag_while_someone_types`。

---

### Task 1: 挑名单（纯函数）

**Files:**
- Create: `rust/term/src/serve/boot.rs`（含单元测试）
- Modify: `rust/term/src/serve.rs`（`pub mod boot;`）

**Interfaces:**
- Produces:
  - `pub const SPREAD: u64 = 180; pub const DAY: u64 = 86_400; pub const MOST: usize = 20; pub const SETTLE: u64 = 180; pub const GIVE_UP: u64 = 600; pub const HOSTS_KEPT: usize = 16;`
  - `#[serde(rename_all = "lowercase")] pub enum Kind { Kept, Adopted, Crew, Owner }`
  - `pub struct Row { pub id: String, pub name: String, pub kind: Kind, pub cut: u64, pub cwd: Option<String>, pub prog: Option<String>, #[serde(default)] pub opened: bool }`
  - `pub struct Batch { pub boot: u64, pub at: u64, pub rows: Vec<Row>, pub over: usize, pub host_old: Option<String>, pub first: Option<u64>, pub told: bool }`
  - `pub struct Marked { pub id: String, pub at: u64 }`
  - `pub fn cut_at(s: &Snapshot) -> u64`
  - `pub fn pick(snaps: &[Snapshot], boot: u64, now: u64, hosts: &[Marked], restart_set: &BTreeSet<String>) -> Batch`
  - `pub fn ensure(dir: &Path, boot: u64, make: impl FnOnce() -> Batch) -> Batch`（`boot.json` 的 `boot` 一样就用它，不然 `make` 并写下）
  - `pub fn load(dir: &Path) -> Option<Batch>`、`pub fn save(dir: &Path, b: &Batch)`
  - `pub fn hosts(dir: &Path) -> Vec<Marked>`、`pub fn note_host(dir: &Path, id: &str, at: u64)`（同号挪到最后，留最近 16 个）
  - `pub fn agy_alone(b: &Batch, cwd: Option<&str>) -> bool`（名单里 prog 是 agy、目录相同的只有一个）
  - `pub fn done(b: &Batch, settled: impl Fn(&Row) -> bool, now: u64) -> bool`

- [ ] **Step 1: 写失败的测试**（`boot.rs` 的 `tests`），快照用 `Snapshot { key, by, end, cmd, prog, saved, cwd, .. }` 造：
  - `crew_and_owner_with_a_program_come_back_an_empty_shell_does_not`：boot=10_000，关机 9_990 各 signal：小弟（by.term 在 hosts 里）、东家有 cmd、东家只 shell → rows 的 kind = [Crew, Owner]，空 shell 不在。
  - `what_a_person_ended_or_cleared_stays_away`：`ended`、`parked`、`exited`、cleared → 都不在。
  - `a_window_closed_long_before_the_shutdown_stays_away`：一个 signal 在 9_990，一个在 9_990-181 → 只有前者；没 end、saved 在 5_000 的在。
  - `older_than_a_day_and_after_the_boot_stay_away`：now=boot+60，cut < now-86400 的不在；saved ≥ boot 的不在。
  - `twenty_newest_and_the_rest_counted`：25 个东家的 → 20 个，cut 最大的那些，`over == 5`。
  - `kept_and_adopted_have_no_day_nor_twenty`：在 restart_set 里、cut 是 3 天前 → 在，kind Kept/Adopted（adopted 由调用方传进 restart_set，这里只要是 restart_set 里的都标 Kept 吗？——不：`pick` 再收一个 `adopted: &BTreeSet<String>`。见下方签名修正）。
  - `the_hosts_own_terminal_is_not_opened`：快照 id 在 hosts 里 → 不在 rows，`host_old` 是它。
  - `the_old_host_is_the_last_marked_before_boot`：hosts=[a@100, b@20_000]，boot=10_000 → host_old = a。
  - `the_same_boot_keeps_its_batch`：`ensure` 两次同 boot，第二次的 `make` 不调用。
  - `hosts_keep_the_last_sixteen`：记 20 个 → 16 个，最后一个是最新的；同号再记挪到最后。
  - `agy_alone_in_its_directory`：两个 agy 同目录 → false；一个 → true。
  - `done_when_all_settled_or_in_time`：没 first、未到 600 → false；first+180 → true；全部 settled → true。

  签名修正：`pub fn pick(snaps, boot, now, hosts: &[Marked], kept: &BTreeSet<String>, adopted: &BTreeSet<String>) -> Batch`。

- [ ] **Step 2: 跑测试，看它失败**：`cargo test -p rapp-term --lib serve::boot` → 编不过（没有模块）。
- [ ] **Step 3: 写 `boot.rs`**：先按 `restorable()` 和 `saved < boot` 过滤；「关机那一刻」= 这些里 `end.how == "signal"` 的 `end.at` 最大值；没有 end 的不看 SPREAD；kept/adopted 先放进 rows；其余去掉 Host 自己的、空 shell 的（只对 Owner）、超过一天的，按 `cut` 从大到小取 20。
- [ ] **Step 4: 跑测试通过**：同上命令，全过。
- [ ] **Step 5: 提交** `git commit -m "feat(term): 开机接回挑名单（boot.rs）"`

### Task 2: serve 把名单开出来、`boot` / `boot_told`

**Files:**
- Modify: `rust/term/src/serve.rs`（Worker 加 `boot: Mutex<Option<boot::Batch>>`；`ServeOpts.boot_at: Option<u64>` 读 `RAPP_TERM_BOOT_AT`，`boot_time()` 先看它；`Req::Boot`、`Req::BootTold { boot: u64 }`；`MarkHost` 调 `boot::note_host`）
- Modify: `rust/term/src/serve/commands/restart.rs`（`restart_round` 先 `boot_batch()`；候选 = `restart_set` ∪ 名单上没开过的；开出来记 `opened`、`first`；`restart_run` 的 Host 判断加 `by.term ∈ hosts`、Kind::Crew；latest 的 agy 走 `agy_alone`；只开 shell 的原因写 `why`）
- Modify: `rust/term/src/serve/kept.rs`（`Entry.why: Option<String>`、`Book::set_why(id, pid, why)`、`Book::why(id, pid)`）
- Modify: `rust/term/src/serve/commands.rs`（`restart_retain` 留名单上的 id；`boot_reply()`）
- Test: `rust/term/tests/serve.rs`（新一节「开机接回」）

**Interfaces:**
- Consumes: Task 1 全部。
- Produces（给 Task 5）：`{"op":"boot"}` 回
  `{"boot":u64,"done":bool,"told":bool,"over":n,"host":{"old":id|null,"new":id|null},"rows":[{"id","name","kind","state":"open|retry|stopped|gone|pending","prog":str|null,"how":str|null,"ran":str|null,"why":str|null}]}`；
  `{"op":"boot_told","boot":u64}` 回 `{"ok":true}`。`why` 取值：`latest`（拿不准对话）、`many`（同目录两个 agy）、`nocmd`（没记下命令）、`untyped`、`ungated`。

- [ ] **Step 1: 写失败的集成测试**（`#[tokio::test]`，`restart_worker_env(..., &[("RAPP_TERM_BOOT_AT", <now+5>)])`，造完终端后停 serve、SIGTERM 掉 holder、再起 serve）：
  - `after_a_boot_crew_and_a_busy_owner_terminal_come_back`：Host 标在 boss；boss 开小弟 `workd x`；东家开 `llmd serve`、开一个空 shell；重启后小弟、llmd 回来（同 id、日志又有一行），空 shell 不回来；`boot` 的 rows 有两行、`done` 最后为 true。
  - `a_boot_row_comes_back_once`：回来以后再 `take_away` → `stays_away` 8 秒。
  - `what_was_ended_before_the_boot_stays_away`：`end` 过的 → 不回来。
  - `a_command_that_needs_a_person_waits_after_the_boot`：门禁开（`gate_root(&[])`），东家开的 `tail -f f` 点过头；重开后 row 有 `card`、`ran` = `waiting`；文件内容没出现在屏幕上。
  - `the_hosts_new_number_is_in_the_list`：重启后标新的 Host（同名）→ `boot.host` 的 old/new 对得上；`boot_told` 后 `told` 为 true。
  - `agy_two_in_one_directory_only_the_shell`：两个 `agy`（假程序）同目录、没对话号 → 两个都 `ran`=`shell`、`why`=`many`；单个 → `agy --continue` 进了日志。
- [ ] **Step 2: 编测试看失败**：`cargo test -p rapp-term --test serve --no-run` 编不过（没有 `boot` 请求时测试里断言不成立；沙箱里只能编，不能跑）。
- [ ] **Step 3: 实现**上面 Files 里的改动；`Req` 的解析加单元测试 `boot_requests_parse`（`serve.rs` 的 tests）。
- [ ] **Step 4: 跑沙箱里能跑的**：`cargo test -p rapp-term --lib` 全过；`cargo test -p rapp-term --test serve --no-run` 编过；clippy `-D warnings` 干净。
- [ ] **Step 5: 提交** `feat(term): serve 开机接回名单上的终端，boot / boot_told`

### Task 3: 开的时候自动起名（codex、agy、没钉的 claude）

**Files:**
- Create: `rust/term/src/pty/autotag.rs`
- Modify: `rust/term/src/pty/park.rs`（把 `send_tag`、`press_enter`、`settle`、`handle` 合成 `pub(super) async fn tag(shared: &Arc<Shared>, until: Instant) -> Option<Option<saved::Convo>>`：None = 没送；Some(None) = 送了没起成；Some(Some(c)) = 起成的把手）
- Modify: `rust/term/src/pty/mod.rs`（`Shared.tag_tries: AtomicU8`、`Shared.tagging: AtomicBool`）、`holder.rs`（fg_tick 里 `autotag::tick(&shared)`）、`record.rs`（`Tap::blind()` → `What::Blind` → `convo.blind()`）

**Interfaces:**
- Produces: `pub fn due(m: &park::Moment, at: Quiet, tries: u8) -> bool`，`pub struct Quiet { pub now_ms: u64, pub rest_ms: u64, pub input_ms: u64, pub worked: bool, pub timeline: bool }`；`pub const QUIET_MS: u64 = 3_000; pub const TRIES: u8 = 3;`

- [ ] **Step 1: 写失败的单元测试**（`autotag.rs`）：
  - `a_codex_that_rested_three_seconds_after_its_first_turn_is_tagged`：prog codex、state idle、worked、rest 3_000 前、input 更早 → true。
  - `not_before_its_first_turn_nor_too_soon`：worked=false → false；rest 2_999 前 → false。
  - `no_tag_while_someone_types`：input_ms 在 rest 之后 → false。
  - `not_one_that_has_a_handle_or_a_name_or_three_tries`：known 有、no_tag、tries=3、timeline=false → 都 false。
  - `not_opencode_nor_dsh`：没有 rename 的程序 → false。
- [ ] **Step 2: 跑看失败**：`cargo test -p rapp-term --lib pty::autotag`。
- [ ] **Step 3: 实现** `due`（先 `park::tag_now(m, "k").is_some()`，再看 Quiet、tries）；`tick` 在 tagging 为假且 due 时 spawn：`park::tag`，起成的用 `tap.convo(c)` 交给时间线（agy 的对话号也这样进去），没起成的 `tap.blind()`；tries 加一。程序换了（runs_now 变了）tries 归零。
- [ ] **Step 4: 跑通过**，加 park 的老测试照过：`cargo test -p rapp-term --lib pty::`。
- [ ] **Step 5: 集成测试**（`tests/serve.rs`）`a_codex_is_tagged_after_its_first_turn_and_taken_up_by_it_after_a_boot`：假 codex（`fake_bin`）打 `working`→`idle` 的 OSC 7501 后，日志里有 `/rename rapp-<key>`；开机重启后日志第一行 `resume rapp-<key>`。编过。
- [ ] **Step 6: 提交** `feat(term): codex、agy、claude 干完第一轮自动起名`

### Task 4: Windows

**Files:**
- Modify: `rust/term/src/pty/holder.rs`（`RunOpts.bare` 去掉 `cfg(unix)`；`run_win` 里 bare 时不预填、`shell.prefill = false`）
- Modify: `rust/term/src/win_main.rs`（`--bare`：只和 `--restore` 一起、不和 `--enter` 一起）
- Modify: `rust/term/src/serve.rs`（Windows 的 `start_named` 参数抽成 `fn win_run_args(dir, ticket, name, by, restore, enter, bare, cwd, shell) -> Vec<String>`，不带 cfg；`restarter`、`tries` 去掉 `cfg(unix)`）、`serve/commands.rs`（`mod restart` 去掉 cfg）、`serve/commands/gated.rs`（`restart_gated` 和 import 去掉 cfg）

**Interfaces:**
- Produces: `pub(crate) fn win_run_args(...) -> Vec<String>`

- [ ] **Step 1: 写测试**：`serve.rs` tests `win_run_args_carry_bare_only_with_restore`（所有平台）；`win_main.rs` tests（`#[cfg(windows)]`）`bare_goes_only_with_restore_and_not_with_enter`。
- [ ] **Step 2: 跑看失败**：`cargo test -p rapp-term --lib win_run_args`。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑通过**；Windows 交叉：`cargo clippy -j 4 -p rapp-term --all-targets --target x86_64-pc-windows-gnu -- -D warnings` 干净。
- [ ] **Step 5: 提交** `feat(term): Windows 也开机接回（--bare、重开循环）`

### Task 5: Host 组件叫醒一次、技能

**Files:**
- Create: `rust/patrol/src/boot.rs`（`pub fn text(v: &Value) -> Option<(String, String)>`：从 `boot` 回答得出 (叫醒原因, 单子全文)；名单空且 Host 号没变 → None；`pub const LIST: &str = "boot-resume.md"; pub const INLINE_MAX: usize = 1500;`）
- Modify: `rust/patrol/src/lib.rs`（`pub mod boot;`）
- Modify: `rust/service/src/host/component.rs`（`boot_told: Option<u64>`；look 里 `dir_ok && cfg.patrol` 且没叫过：问 `boot`，`done && !told` → 写 `.rapp-host/boot-resume.md`、`round::queue_wake`、`set_wake(round::wakes)`、问 `boot_told`）
- Modify: `integrations/host/rapp-host-patrol.md`（第 1 步加一条）

- [ ] **Step 1: 写失败的测试**（`patrol/src/boot.rs`）：
  - `one_line_each_with_old_and_new_numbers`：两行（小弟接上跑了、东家的在等点头）+ Host 换号 → 原因以「开机接回了 2 个终端：」开头，含「没变」「你自己的终端：term:pty:a → term:pty:b」「在等东家点头」。
  - `only_the_shell_says_why`：`why`=`many` → 「同目录有两个 agy」；`latest` → 「拿不准是哪次对话」；`nocmd` → 「没记下命令」。
  - `a_long_list_goes_to_the_file`：30 行 → 原因不超过 200 字节、含 `.rapp-host/boot-resume.md`；全文 30 行都在。
  - `nothing_to_say`：rows 空、host 没变 → None。
  - `the_rest_is_in_the_restore_box`：over=3 → 「还有 3 个没接回，在恢复框里」。
- [ ] **Step 2: 跑看失败**：`cargo test -p rapp-patrol --lib boot`。
- [ ] **Step 3: 实现** `text`，接进 component。
- [ ] **Step 4: 跑通过**：`cargo test -p rapp-patrol --lib`；`cargo test -p rapp-service --lib host::`；clippy 干净。
- [ ] **Step 5: 技能**：第 1 步加「开机接回了 N 个终端」；`cargo test -p rapp-service --lib skills` 照过（技能随版本发）。
- [ ] **Step 6: 提交** `feat(host): 开机接回叫醒 Host 一次，技能跟上`

### Task 6: 收尾

- [ ] kept-restart 规格 §8「Windows 没做」改成指向新规格；提交。
- [ ] `cargo test -p rapp-term --lib`、`-p rapp-patrol`、`-p rapp-service --lib`；`cargo clippy --workspace --all-targets -- -D warnings`；Windows 交叉 clippy（排除 rapp-relay、rapp-host-linux、rapp-client-gtk、rapp-hub-ffi）。
- [ ] gemini：看 `feat/gemini-cli` 合进 main 没有；没合就在报告里写「gemini 留着」。
- [ ] Windows 包：`git bundle create crew/boot-resume-win/boot-resume.bundle main..feat/boot-resume`，README、sha256。
- [ ] 报告 `crew/boot-resume-report.md`。
