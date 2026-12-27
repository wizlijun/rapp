# 一键清理空终端（term-clean）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `rapp term clean` 和终端列表上的「清理」按钮：一次关掉这台设备上的空终端、把恢复框里断开过的拿掉，能撤销，记审计。

**Architecture:** 判断「空」和权限都在 rapp-term serve（新文件 `rust/term/src/serve/clean.rs`），两个新请求 `clean`、`clean_undo`。命令行经服务 IPC（`term_clean`、`term_clean_undo`，和别的 `rapp term` 命令一样）；app 经 hub → 设备服务的新 Op（`clean_terms`、`clean_undo`），按「人」算。清理关掉、拿掉的编号记在 `term/cleaned.json`，撤销只认这里的。

**Tech Stack:** Rust（tokio、serde_json）、Flutter/Dart。

**Spec:** `docs/superpowers/specs/2026-12-27-rapp-term-clean-design.md`

## Global Constraints

- 空的判断照规格 §4.1 七条；`QUIET = 180` 秒；shell 名单用 `holder::SHELLS`。
- 永远不清：规格 §4.3 全部。
- 权限照规格 §5 的表；错误码 `only host`、`far clean`（退出码 5），`not cleaned`（退出码 1）。
- `cleaned.json` 留 30 天、最多 500 条。
- 命令行输出一行一个：编号\t名字\t为什么\t`rapp term clean --undo <编号>`；没有就「没有空终端」。
- 界面字：zh / en / ja 三份 ARB，`en` 是模板；用规格 §7 的词。
- 不删记录；测试用临时目录和假 holder，不碰本机真终端。
- 不动 `NewTerm` 和 Windows 开窗；`resume_key` 只加一个 `bare` 参数。

## Review Focus

- 打了半行字没回车的 shell（`prompt: false`）不能被清 → Task 1 `a_half_typed_line_is_not_empty`。
- 东家刚开、还没打字的新 shell（3 分钟内）不能被 Host 清 → Task 1 `a_new_shell_waits_three_minutes`。
- 确认单出来到点「关掉」之间终端动了 → 关的那一刻再看，跳过 → Task 3 `a_pick_that_changed_is_skipped`。
- 撤销给了一个不是清理关掉的编号（比如随手写的别的终端）→ 不接回、说「不是清理关掉的」→ Task 3 `undo_takes_only_what_clean_did`。
- app 里按「关掉」却没给任何编号 → 什么都不关（不是「全关」）→ Task 3 `a_person_with_no_picks_closes_nothing`。

---

### Task 1: 什么算空（纯函数）

**Files:**
- Create: `rust/term/src/serve/clean.rs`
- Modify: `rust/term/src/serve.rs`（`mod clean;`）、`rust/term/src/pty/holder.rs`（`pub(crate) fn is_shell(prog: &str) -> bool`，用 SHELLS，去掉 `.exe`、不分大小写）

**Interfaces:**
- Produces:
  - `pub(crate) const QUIET: u64 = 180;`
  - `#[derive(Serialize, Clone, Debug, PartialEq)] pub(crate) struct Found { pub key: String, pub id: String, pub name: String, pub why: &'static str }`（why: `idle` | `done` | `saved`）
  - `pub(crate) struct Ctx<'a> { pub here: Option<&'a str>, pub host: Option<&'a str>, pub host_name: Option<&'a str>, pub caller: Option<&'a str>, pub kept: &'a dyn Fn(&str) -> bool, pub adopted: &'a dyn Fn(&str) -> bool, pub carded: &'a dyn Fn(&str) -> bool, pub now: u64 }`
  - `pub(crate) fn empty_live(live: &[Status], cx: &Ctx) -> Vec<Found>`
  - `pub(crate) fn empty_saved(saved: &[Snapshot], starting: &dyn Fn(&str) -> bool, cx: &Ctx) -> Vec<Found>`

- [ ] **Step 1: 写测试**（`clean.rs` 里 `#[cfg(test)] mod tests`，用 JSON 造 `Status`：`{"st":{"state":"idle"},"shell":true,"fg":"zsh","prompt":true,"viewers":0,"activity":NOW-600,"input":NOW-600,"key":"k1","say":true}`）
  - `an_idle_shell_and_an_exited_program_are_empty`：idle → why `idle`；done + zsh 在前 → `done`。
  - `an_ai_waiting_is_never_empty`：done + fg 为 claude/codex/agy/opencode/dsh-tui/gemini（`shell:false`）→ 空列表，不管 activity 多旧。
  - `working_blocked_and_carded_are_not_empty`：working、blocked、`carded` 为真、有 `need` 的都不在。
  - `kept_adopted_host_and_caller_are_not_empty`。
  - `a_crew_whose_opener_lives_is_not_empty`：by.term 是活着的另一个终端 → 不在；by.term 是 Host → 不在；by.name == host_name（Host 换了号）→ 不在；by.dev 是别的设备 → 不在；opener 已经没了、名字不是 Host 的 → 在。
  - `someone_viewing_is_not_empty`：viewers 1 → 不在。
  - `a_half_typed_line_is_not_empty`：prompt false → 不在。
  - `a_new_shell_waits_three_minutes`：activity 或 input/typed 在 NOW-179 → 不在；NOW-181 → 在。
  - `no_state_or_no_key_is_not_empty`：st 为 null、key 为 null、say false → 不在。
  - `saved_ones_but_kept_adopted_and_starting`：`empty_saved` 给 restorable 的三份快照，常驻、接管、正在恢复的各一份不出现，其余 why `saved`。
- [ ] **Step 2:** `cargo test -p rapp-term --lib serve::clean` 编不过（没有函数）。
- [ ] **Step 3:** 实现。`input` 取 `typed` 和 `input` 里较新的。
- [ ] **Step 4:** 同一命令，全过。
- [ ] **Step 5:** 提交 `feat(term): 什么算空终端（clean 判断）`。

### Task 2: 清理的记账和放回恢复框

**Files:**
- Modify: `rust/term/src/serve/clean.rs`、`rust/term/src/pty/saved.rs`（`pub(super) fn mark_uncleared(term_dir, was: &Snapshot) -> bool`，照 `mark_cleared`）、`rust/term/src/pty/records.rs`（`pub fn unclear(&mut self, term_dir, live, boot, keys: &[String]) -> Vec<String>`：只动 `cleared` 为真、不活着、不在恢复中的；返回放回去的编号）

**Interfaces:**
- Produces:
  - `pub(crate) struct Book`：`load(dir: &Path) -> Book`、`save(&self, dir) -> io::Result<()>`、`note(&mut self, key: &str, how: How, now: u64)`、`get(&self, key) -> Option<How>`、`forget(&mut self, key)`；文件 `<pty_dir>/cleaned.json`：`{"<key>":{"how":"closed"|"forgot","at":<秒>}}`；`note` 时去掉 30 天前的、超过 500 条去最旧的。
  - `#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub(crate) enum How { Closed, Forgot }`
  - `Index::unclear`（如上）

- [ ] **Step 1: 写测试**
  - `clean.rs`：`the_book_keeps_30_days_and_500`（501 条留 500，最旧的走；31 天前的走）；`a_bad_book_is_an_empty_one`（乱写的文件 → 空）。
  - `records.rs`：`unclearing_puts_it_back`（clear 以后 `restorable` 没有它，`unclear` 以后又有；没 cleared 的、活着的不动，返回值只含放回的）。
- [ ] **Step 2:** `cargo test -p rapp-term --lib -- clean records::tests::unclearing` 失败。
- [ ] **Step 3:** 实现；写文件用 `saved` 现有的私有目录写法（先写临时文件再改名）。
- [ ] **Step 4:** 同一命令，全过。
- [ ] **Step 5:** 提交 `feat(term): 清理记账、放回恢复框`。

### Task 3: serve 的 clean / clean_undo 请求

**Files:**
- Modify: `rust/term/src/serve.rs`（`Req::Clean(clean::CleanReq)`、`Req::CleanUndo(clean::UndoReq)` 和分发；`HostRow` 加 `#[serde(default, skip_serializing_if = "Not::not")] pub clean: bool`，本机列表给 `true`）、`rust/term/src/serve/commands.rs`（`code::ONLY_HOST = "only host"`、`code::FAR_CLEAN = "far clean"`、`code::NOT_CLEANED = "not cleaned"`；`resume_key` 加 `bare: bool` 末参，两处老调用传 `false`）、`rust/term/src/serve/clean.rs`、`rust/net/src/audit.rs`（`Line` 加 `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub targets: Vec<Term>`；`via::CLEAN = "clean"`、`via::CLEAN_UNDO = "clean_undo"`；`decision::REOPENED = "reopened"`）

**Interfaces:**
- Consumes: Task 1 `empty_live`/`empty_saved`，Task 2 `Book`、`Index::unclear`。
- Produces（serve 协议，service 和测试按这个发）：
  - `{"op":"clean","here"?,"caller"?,"caller_pid"?,"far"?,"dry":bool,"person":bool,"by_device"?,"terms"?:[id],"keys"?:[key]}`
    - dry：`{"ok":true,"terms":[Found],"saved":[Found]}`
    - 否则：`{"ok":true,"closed":[Found],"forgot":[Found],"skipped":[Found]}`；`terms`/`keys` 不给 = 全部（命令行）；给了只动其中还空的。`person` 为真时不给 = 一个不动。
    - 拒绝：`{"error":"only host"}`、`{"error":"far clean"}`、`{"error":"busy"}`（找调用者时 holder 没回）。
  - `{"op":"clean_undo","here"?,"caller"?,"caller_pid"?,"far"?,"person":bool,"by_device"?,"keys":[key],"app"?}` → `{"ok":true,"reopened":[{"key","id"}],"restored":[{"key"}],"failed":[{"key","error"}]}`；不在 Book 里的 → `failed` `not cleaned`。
  - `impl Worker { pub(super) async fn clean(&self, r: CleanReq) -> Value; pub(super) async fn clean_undo(&self, r: UndoReq) -> Value }`
  - 谁能做：`fn may_clean(&self, who: Option<Asker>, person: bool, dry: bool) -> Result<Option<Status>, Value>`：person → 能；far 且不是 dry → `far clean`；没有 caller → 能；caller 是 Host → 能；caller 活着且 `by` 为空 → 能；caller 有 `by` → dry 能，真关 `only host`。
  - 关：`end_run(&st, by)`，by 是调用者的 `By`（人为 None）；之后 `sweep_later()`；记 Book、写审计（`self.gate.audit`）。
  - 撤销关掉的：`resume_key(key, snap, None, false, app, None, true)`。

- [ ] **Step 1: 写测试**（`clean.rs` tests，照 `commands.rs` 的 `fake`：一个假 holder 用本进程 pid，`launch_with = /usr/bin/true`，`ServeOpts.root` 指到临时目录以便审计落盘；`#[cfg(unix)]`）
  - `dry_run_lists_and_ends_nothing`：空 shell → `terms` 里有它，假 holder 没收到 `end`。
  - `clean_ends_an_empty_shell_and_notes_it`：没 caller → `closed` 有它，holder 收到 `end`，Book 里 `Closed`，审计一行 `via:"clean"`、`targets` 一个。
  - `the_host_ends_the_owners_empty_shell_but_end_still_says_5`：MarkHost 设一个 Host 编号，caller 是 Host → closed；同一个终端对 `end_own`（caller 是 Host）→ `not own`。（Host 终端要能被 `sure_statuses` 找到：用第二个监听，见 Step 3 的 `fake_at`）
  - `a_crew_may_only_look`：caller 的 by 不空 → dry 能，真关 `only host`。
  - `another_device_may_only_look`：带 `far` → dry 能，真关 `far clean`。
  - `a_pick_that_changed_is_skipped`：person + terms 给了它，但 holder 状态改成 working → `skipped`，没 `end`。
  - `a_person_with_no_picks_closes_nothing`。
  - `saved_ones_are_taken_out_and_put_back`：一份 restorable 快照 → `forgot` 有它、快照 cleared；`clean_undo` → `restored` 有它、cleared 没了，Book 里没了。
  - `undo_takes_only_what_clean_did`：随便一个编号 → `failed` `not cleaned`。
  - `the_list_says_clean`：`list` 的本机 HostRow `clean: true`。
- [ ] **Step 2:** `cargo test -p rapp-term --lib serve::clean` 失败。
- [ ] **Step 3:** 实现。测试辅助 `fake_at(w, pid_file_pid: u32, more)`：在 `endpoint_path(dir, pid)` 上绑监听，pid 用 `std::process::id()` 和一个也活着的进程（`std::os::unix::process::parent_id()`），这样有两个终端。
- [ ] **Step 4:** `cargo test -p rapp-term --lib` 全过（沙箱专有的照旧 3 个）。
- [ ] **Step 5:** 提交 `feat(term): serve 的 clean、clean_undo`。

### Task 4: 服务：命令行和 app 的路

**Files:**
- Modify: `rust/net/src/msg.rs`（`Op::CleanTerms { dry: bool, terms: Vec<String>, keys: Vec<String> }`、`Op::CleanUndo { keys: Vec<String>, app: Option<String> }`，都 `#[serde(default)]`；snake_case 名 `clean_terms`、`clean_undo`）、`rust/service/src/term_cmd.rs`（VERBS 加 `term_clean`/`clean`/op `clean`/fields `["dry"]`/told `["terms","saved","closed","forgot","skipped"]` 和 `term_clean_undo`/`clean_undo`/op `clean_undo`/fields `["keys"]`/told `["reopened","restored","failed"]`；traced：clean 非 dry → `clean`，undo → `clean_undo`；对别的设备非 dry 的 clean 和 undo 不发，直接 `far clean`；`KNOWN` 加三个新码；undo 的等待用 `term::restore_wait(keys)`）、`rust/service/src/term.rs`（两个 Op → serve，`person: true`、`by_device: peer.id`；访客 `only person`；`log_fields`）、`rust/service/src/peer.rs`（放行）、`rust/service/src/relay_link.rs`（`CleanUndo` 算会话，和 `ResumeTerm` 一样）

**Interfaces:**
- Consumes: Task 3 的 serve 协议。
- Produces: IPC `{"cmd":"term_clean","device"?,"caller"?,"dry"?}`、`{"cmd":"term_clean_undo","device"?,"caller"?,"keys":[…]}`；peer Op 如上。

- [ ] **Step 1: 写测试**
  - `msg.rs`：`clean_terms_roundtrip`（`{"op":"clean_terms","dry":true}`、`{"op":"clean_terms","terms":["term:pty:a"],"keys":["b"]}`、`{"op":"clean_undo","keys":["b"]}`）。
  - `term_cmd.rs`（用现有 `dev` 测试服务）：`clean_goes_to_serve_with_the_caller`（serve 收到 `{"op":"clean","here":ID,"caller":…,"dry":false}`，term-log 有一行 `op:"clean"`）；`clean_on_another_device_only_looks`（`device: OTHER` 非 dry → `far clean`，什么都没发出去）。
  - `term.rs`：`a_person_cleans_with_picks`（Op::CleanTerms → serve 收到 `person:true`、`terms`、`keys`）。
- [ ] **Step 2:** `cargo test -p rapp-net clean; cargo test -p rapp-service clean` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同上全过。
- [ ] **Step 5:** 提交 `feat(service): clean 的命令行和 app 两条路`。

### Task 5: 命令行 `rapp term clean`

**Files:**
- Modify: `rust/cli/src/term.rs`（`VERBS` 加 `clean`；`What::Clean { device: Option<String>, dry: bool }`、`What::CleanUndo { keys: Vec<String> }`；`exit`：`only host`、`far clean` → 5，`not cleaned` → 1；`told` 里三条中文；`fn cleaned_table(r: &Value) -> String`）、`rust/cli/src/audit.rs`（`via_word`：`clean` → 「清理终端」、`clean_undo` → 「撤销清理」；`decision_word`：`closed` 在 clean 里照旧「收回」不合适 → 表里 target 列显示 `targets` 的名字，逗号分开）
- Modify: `rust/cli/src/main.rs` 帮助文字（若有 term 用法表）

**Interfaces:**
- Consumes: Task 4 的 IPC。
- 中文：`only host` →「只有 Host 和东家能清理终端；小弟只能 --dry-run 看」；`far clean` →「别的设备只能 --dry-run 看；要关就在 app 里按「清理」，或让那台的 Host 清」；`not cleaned` →「这个编号不是清理关掉的」；why：`idle` 「只开着 shell，没跑过程序」、`done` 「程序已经退出，只剩 shell」、`saved` 「断开过，在恢复框里」。

- [ ] **Step 1: 写测试**（`term.rs` tests）
  - `clean_parses`：`clean`、`clean Mac-B --dry-run --json`、`clean --undo a b`；`clean --undo`（没编号）报错；`clean --undo a --dry-run` 报错。
  - `cleaned_lines`：给 `closed`/`forgot` 各一项 → 两行，第 4 列 `rapp term clean --undo <key>`；空 → `没有空终端\n`。
  - `exit_codes` 里加 (5, ["only host","far clean"])、(1, ["not cleaned"])；`every_code_has_a_line_of_its_own` 跟上。
- [ ] **Step 2:** `cargo test -p rapp-cli term::` 失败。
- [ ] **Step 3:** 实现；`--dry-run` 非 json 时 stderr 一行「只列出，没有关」；undo 打印每个找回的「已接回 <key>」/「已放回恢复框 <key>」，失败的一行一个，全失败退出 1。
- [ ] **Step 4:** 全过。
- [ ] **Step 5:** 提交 `feat(cli): rapp term clean`。

### Task 6: hub

**Files:**
- Modify: `rust/hub/src/lib.rs`（命令名加 `clean_terms`、`clean_undo`）、`rust/hub/src/terms.rs`（`event`：`CleanTerms` → `{"event":"terms_clean","id","dry","terms","saved","closed","forgot","skipped"}`；`CleanUndo` → `{"event":"terms_unclean","id","reopened","restored","failed"}`）、`rust/hub/src/link.rs`（`repeatable`：`CleanTerms` 只有 dry 能重发，`CleanUndo` 不能；`reply_wait`：`CleanUndo` 照 `ResumeTerm` 按个数）

- [ ] **Step 1: 测试** `clean_terms_are_answered_with_their_events`、`only_a_dry_clean_is_sent_again`。
- [ ] **Step 2–4:** `cargo test -p rapp-hub` 先败后过。
- [ ] **Step 5:** 提交 `feat(hub): clean_terms、clean_undo`。

### Task 7: 界面

**Files:**
- Modify: `gui/lib/hub_client.dart`（`Future<CleanList> cleanTerms(String id, {bool dry, List<String> terms, List<String> keys})`、`Future<CleanUndone> cleanUndo(String id, List<String> keys)`；主机行解析 `clean`）
- Create: `gui/lib/ui/term_clean.dart`（`Future<void> cleanTermsOf(BuildContext, MainState, String deviceId)`：问一遍 → 没有就提示 → 有就 `showCleanDialog` → 关 → `sayBar` 带撤销 5 秒）
- Modify: `gui/lib/ui/local_terms.dart`（「新建」旁 `RappButton.secondary(key: 'local-terms-clean')`）、`gui/lib/ui/overview.dart` `_columnMenu`（`column-menu-clean`，非本机的列）、`gui/lib/phone/devices_page.dart`（设备行尾 `phone-device-clean-<id>`）、`gui/lib/ui/main_state.dart`（`bool canClean(String id)` 读主机行的 `clean`）
- Modify: `gui/lib/l10n/ui_m/ui_m_{en,zh,ja}.arb` + 生成的 dart（`scripts/gen-l10n.sh ui_m`）：`cleanButton` 清理/Clean up、`cleanMenu` 清理空终端/Clean up empty terminals、`cleanNone` 没有空终端/No empty terminals、`cleanAsk` 关掉 {n} 个空终端？/Close {n} empty terminals?、`cleanOk` 关掉/Close、`cleanDone` 关掉了 {n} 个空终端/Closed {n} empty terminals、`cleanSkipped` {n} 个刚有动静，留着/{n} became busy and were left open、`cleanUndo` 撤销/Undo、`cleanUndone` 找回了 {n} 个/Brought back {n}、`cleanWhyIdle`、`cleanWhyDone`、`cleanWhySaved`（规格 §4 的表）、`cleanOld` 这台设备的 rApp 版本旧，不能清理/This device's rApp is too old to clean up

- [ ] **Step 1: 写测试** `gui/test/ui/term_clean_test.dart`：`no empty terminals says so`；`the list shows each name and why, and closes only on OK`（取消 → 没调 `cleanTerms(dry:false)`）；`undo within 5 s brings them back`（点撤销 → `cleanUndo` 带关掉的和拿掉的编号）；`the button shows only where clean is known`（本机组头、列菜单、手机设备行）。用 `gui/test/fakes.dart` 的假 hub。
- [ ] **Step 2:** `flutter test test/ui/term_clean_test.dart` 失败。
- [ ] **Step 3:** 实现；撤销条用 `sayBar`，时长 5 秒（加参数 `duration`，默认不变）。
- [ ] **Step 4:** `flutter analyze` 干净；`flutter test test/ui test/phone test/l10n` 全过。
- [ ] **Step 5:** 提交 `feat(gui): 终端列表的「清理」`。

### Task 8: Host 技能

**Files:** Modify: `integrations/host/rapp-host-patrol.md`

- [ ] **Step 1:** 「定时任务」前加一节「## 清理空终端」：什么时候用；先 `rapp term clean --dry-run`，再 `rapp term clean`；不用东家逐个确认；什么永远不清（规格 §4.3 一句话）；只清本机；清完 `rapp host emit term-clean '<关了哪几个、为什么、接回用 rapp term clean --undo <编号>>'`，示例一条按「写给东家的话」写。
- [ ] **Step 2:** 「规矩」里「不结束不是自己开的终端」后补「（`rapp term clean` 清空终端除外）」。
- [ ] **Step 3:** `cargo test -p rapp-service skills`（技能文本有校验的话）过。
- [ ] **Step 4:** 提交 `docs(host): 资源清理时可以 rapp term clean`。

### Task 9: 开 pty 的整体测试（沙箱外跑）

**Files:** Modify: `rust/term/tests/serve.rs`

- [ ] **Step 1:** `clean_closes_an_empty_shell_and_undo_opens_it_again`：真 serve + 假开窗器（照文件里 kept-restart 的写法）开一个 shell，等它 idle、把 `QUIET` 用环境变量 `RAPP_TERM_CLEAN_QUIET=0` 缩短（只在 `cfg(debug_assertions)` 读）；clean → 它结束、`hist` 里 how `ended`；clean_undo → 同一个编号又活着。
- [ ] **Step 2:** 沙箱里编译通过即可；运行写进报告「沙箱外跑」。
- [ ] **Step 3:** 提交 `test(term): clean 和撤销的整体测试`。

### Task 10: 门禁、Windows 包、截图、报告

- [ ] `cargo clippy --workspace --all-targets -- -D warnings`；`cargo clippy --target x86_64-pc-windows-gnu -p rapp-term -p rapp-cli -p rapp-service -p rapp-net -p rapp-hub --all-targets -- -D warnings`（缺头文件的照前例记下）。
- [ ] `cargo test -p rapp-term --lib`、`-p rapp-net`、`-p rapp-cli`、`-p rapp-hub`、`-p rapp-service --lib`。
- [ ] `flutter analyze`；`flutter test test/ui test/phone test/l10n`。
- [ ] 截图交给子 agent：单子、撤销条、没有空终端；电脑和手机各一套，放 `crew/term-clean-shots/`。
- [ ] `git bundle` 到 `crew/term-clean-win/` + README + sha256；报告 `crew/term-clean-report.md`。
