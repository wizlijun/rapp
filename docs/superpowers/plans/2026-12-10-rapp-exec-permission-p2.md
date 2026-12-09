# 执行权限第二期（提议交给 Host）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** rApp 按种类数人在 Host 相关的卡片和确认框上点的「允许这一次」，攒够 N 次、其间没拒绝，就在「放行」页提议「交给 Host」；人可以点头、点「不用」，或在记录里标「这次不该放」收回。

**Architecture:** 审计记录是唯一的账。rapp-term 写审计时多记三样：确认框是允许还是拒绝、是否 Host 相关、直接做的行是哪一项放开放的。rapp-service 的 `trust` 页多给 30 天的相关行和 Host 的终端名，`set_trust` 多认两种标记。次数只在 Dart 里算一份（`trust_model.dart` 的纯函数），电脑读本机文件、手机经 hub 取，用同一个函数。

**Tech Stack:** Rust（rapp-net、rapp-term、rapp-service、rapp-hub），Flutter/Dart（gui）。

**Spec:** `docs/superpowers/specs/2026-12-10-rapp-exec-permission-p2-design.md`（一期：`docs/superpowers/specs/2026-12-09-rapp-exec-permission-design.md`）

## Global Constraints

- 次数只信 `who == "person"` 的行；不加任何能从终端里写 `opened`、`declined`、`regretted` 的路（`rapp` 命令行没有放开、没有标记）。
- 永远要问的、空文字的字面类（`lit:e3b0c44298fc1c14`）、没有原文的字面类：不提议、不能放开。
- 只数 Host 相关的行：审计行 `host: true`；一期旧行没有 `host` 时，`caller` 或 `target` 的 `name` 等于 Host 组件配置的终端名才算。
- 加 1：`decision == "allowed_once"`、`never` 为空。清零：`denied`（person、Host 相关），或 `via == "trust"` 且 `closed`/`regretted`/`declined`。
- 只看 30 天；`seen` 最多 2000 行，新到旧。`recent`（7 天、200 行）不变。
- N：`const proposeAfter = 5;`，只在 `gui/lib/trust_model.dart` 一处；测试不依赖 5 这个值（用参数传 N）。
- 带 `mark` 的 `set_trust` 一律带 `open:false`；手机只在页里有 `seen` 时显示「不用」和「这次不该放」。
- 审计不经中心服务；只对认过钥匙的设备给页（一期的 `admit` 不变）。
- 界面文字：栏名「可以交给 Host 的」，按钮「交给 Host」「不用」「这次不该放」；标过的行显示「已标不该放」；收回大类的确认框：「会关掉 只看不改的命令，里面的命令都回到要你点」。
- 跨机器：`nice -n 19`、`CARGO_BUILD_JOBS=2`；只合并到本机 main，不推送、不发版。

## Review Focus

1. 一行里几类各由不同的项放开（`ls; touch y`，`read-only` + `touch`）：标「这次不该放」两项都收回。→ Task 2 `opened_by_lists_each_item`、Task 4 测试。
2. Claude Code「Yes, and don't ask again」（键 `2`）或人打字回答：记 `answered`，不数。→ Task 2 `other_keys_stay_answered`。
3. 同一类先允许 N−1 次、拒一次、再允许 1 次：不提议。→ Task 4 `a_denial_resets`。
4. 人自己开的终端（不是 Host 的、也不是 Host 开的）里允许 N 次：不提议。→ Task 4 `only_host_lines_count`。
5. 手机连 0.15.17x 旧设备（页里没 `seen`）：不显示提议栏、不显示「不用」「这次不该放」，「放开这一类」照旧。→ Task 5 `old_device_shows_no_marks`。

---

### Task 1: 审计和协议多几样字段（rapp-net、rapp-hub）

**Files:**
- Modify: `rust/net/src/audit.rs`（`decision`、`Line`）
- Modify: `rust/net/src/msg.rs`（`Op::SetTrust`）
- Modify: `rust/hub/src/trust.rs`（解析 `mark`、`of`）

**Interfaces:**
- Produces: `audit::decision::{REGRETTED = "regretted", DECLINED = "declined"}`；`Line` 新字段 `of: Option<u64>`、`by: Vec<String>`、`host: Option<bool>`（都 `skip_serializing_if` 空）；`Op::SetTrust { kind, open, text, mark: Option<String>, of: Option<u64> }`（新两项 `serde(default, skip_serializing_if)`）；`pub mod mark { DECLINE = "decline", REGRET = "regret" }` 放在 `msg.rs`。

- [ ] **Step 1: 写测试**：`audit.rs` 里 `new_fields_round_trip`（带 `of/by/host` 的行序列化再读回相等；不带时 JSON 里没有这三个键）；`msg.rs` 里 `set_trust_with_mark`：`Op::SetTrust{kind:"touch",open:false,text:None,mark:Some("regret"),of:Some(7)}` ⇄ `{"op":"set_trust","kind":"touch","open":false,"mark":"regret","of":7}`，原来不带 mark 的那条断言不变。
- [ ] **Step 2: 跑** `cargo test -p rapp-net -- audit msg`，新测试编不过。
- [ ] **Step 3: 加字段和常量**；`hub/src/trust.rs` 从 `v` 读 `mark`（str）、`of`（u64）。
- [ ] **Step 4: 跑** `cargo test -p rapp-net -p rapp-hub`，全过；`cargo build --workspace` 修好所有 `Op::SetTrust {..}`、`Line {..}` 字面量（多数已有 `..Default::default()`）。
- [ ] **Step 5: 提交** `feat(net): 审计记 of/by/host，set_trust 带标记`

### Task 2: rapp-term 写审计：允许/拒绝、Host 相关、谁放的（rapp-term）

**Files:**
- Modify: `rust/term/src/gate/decide.rs`（新函数）
- Modify: `rust/term/src/serve/commands/gated.rs`（`audit_open`、`audit_person_answer`、人答卡片写的行）
- Modify: `rust/term/src/serve.rs:555-565`（把 `keys` 传给 `audit_person_answer`）
- Test: `rust/term/src/gate/decide.rs` 的 tests、`gated.rs` 的 tests、`rust/term/tests/serve.rs`

**Interfaces:**
- Consumes: Task 1 的 `Line.by/host`、`decision::*`。
- Produces:
  - `pub fn opened_by(v: &Verdict, trust: &Trust) -> Vec<String>`（decide.rs）：`Kinds` 里每一类，`trust.has(k)` 就是 `k`，否则 `in_read_only(k) && trust.has(READ_ONLY)` 就是 `"read-only"`；去重、保序。`Literal` 已放开就是 `[key]`。其余空。
  - `fn person_decision(ps: &Ps, v: &Verdict, keys: &[String]) -> &'static str`（gated.rs）：`Some(keys) == allow_keys(ps, v)` → `ALLOWED_ONCE`；`keys == deny_keys(ps)` 且非空 → `DENIED`；其余 `ANSWERED`。
  - `fn host_related(&self, caller: Option<&str>, target: &Status) -> bool`：`caller == host_id`，或 `is_host(target)`，或 `target.by()` 的 `term == host_id`（且 `dev` 是本机）。
  - `audit_person_answer(&self, st: &Status, by: Option<String>, keys: &[String])`。

- [ ] **Step 1: 测试 decide.rs**：`opened_by_lists_each_item`：trust = `["read-only","touch"]`，`ls; touch y` → `["read-only","touch"]`；trust = `["read-only"]`，`ls && cat x` → `["read-only"]`；字面类已放开 → `[key]`；没放开 → `[]`。
- [ ] **Step 2: 测试 gated.rs**：`allow_keys_count`：claude-code、普通确认框，keys `["1"]` → `allowed_once`；`["Esc"]` → `denied`；trust-dir 确认框 `["Down","Enter"]` → `allowed_once`；opencode 用 `OPENCODE_ALLOW`/`OPENCODE_REJECT`；codex 有 ask 时 `["y"]`/`["Esc"]`。`other_keys_stay_answered`：claude-code `["2"]`、`["Enter"]`、空 keys → `answered`；codex 没 ask 时 `["y"]` → `answered`。
- [ ] **Step 3: 跑** `cargo test -p rapp-term -- opened_by allow_keys_count other_keys`，失败。
- [ ] **Step 4: 实现**上面四个接口；`audit_open` 多一个参数 `trust: &Trust`（或在里面取当前的），写 `by: opened_by(..)`、`host: Some(host_related(..))`；人答 rApp 卡片写的 `allowed_once`/`denied` 行也写 `host`（看卡片的 caller）；`audit_person_answer` 写 `person_decision(..)` 和 `host`。
- [ ] **Step 5: 端到端** `rust/term/tests/serve.rs` 加 `a_permission_answer_is_audited_as_allowed`：起一个 `app=claude-code`、`blocked:kind=permission` 的假终端（照现有确认框测试的做法），从 `Req::Reply` 送 `keys:["1"]`，读当天审计最后一行：`decision=="allowed_once"`、`kind` 非空；再送 `["Esc"]` 到下一个确认框得 `denied`。另加一条：Host 终端开的终端里的确认框，行上 `host == true`；人自己开的终端 `host` 是 `false`。
- [ ] **Step 6: 跑** `nice -n 19 cargo test -p rapp-term` 全过；`cargo clippy -p rapp-term --all-targets -- -D warnings` 干净。
- [ ] **Step 7: 核对手机按钮的键**：`gui/lib/phone/reply_table.dart` 里 claude-code、opencode 的 `allow`/`deny` 和 `allow_keys`/`deny_keys` 逐项对一遍；对不上的改 Dart 那边，并在 `gui/test/phone/reply_model_test.dart` 加 `buttons_send_what_rapp_counts` 把每个程序的键写死。
- [ ] **Step 8: 提交** `feat(term): 确认框记允许/拒绝，审计标 Host 相关和放开项`

### Task 3: 后台服务给 seen、认标记（rapp-service）

**Files:**
- Modify: `rust/service/src/trust_cmd.rs`（`page`、`set`、`request`）
- Test: 同文件 `mod tests`

**Interfaces:**
- Consumes: Task 1。
- Produces: 页 JSON 多 `"seen": [Line..]`（30 天，`decision ∈ {allowed_once, denied, closed, regretted, declined}`，新到旧，≤2000）和 `"host_name": str`（Host 组件配置的 `name`；没有组件就不给这个键）。`set` 认 `mark`：
  - `decline`：写一行 `{via: trust, who: person, device, kind:[kind], text, decision: declined}`；不改 `trust.json`。
  - `regret`：`kind` 已放开就收回并写 `closed`；再写 `{.., decision: regretted, of}`。
  - 其他 `mark` 值：`err("mark")`。带 `mark` 时忽略 `open`。

- [ ] **Step 1: 测试**：`page_gives_seen`（造 31 天前、今天各种 decision 的行：只有今天的五种出现，`opened`、`void`、`open` 不出现）；`decline_writes_a_line_only`；`regret_closes_and_writes`（先放开 `touch`，regret → trust 里没了，审计多 `closed` 和 `regretted{of}` 两行）；`regret_of_what_is_not_open`（只多一行 `regretted`）；`unknown_mark`。
- [ ] **Step 2: 跑** `cargo test -p rapp-service -- trust_cmd`，失败。
- [ ] **Step 3: 实现**；`host_name` 从 Host 组件现在的配置读（`rust/service/src/host/` 里已有的读法）。
- [ ] **Step 4: 跑** `nice -n 19 cargo test -p rapp-service -- trust` 全过，clippy 干净。
- [ ] **Step 5: 提交** `feat(service): 放行页给 30 天记录，set_trust 认「不用」「不该放」`

### Task 4: 算提议、两种标记（Dart 模型）

**Files:**
- Modify: `gui/lib/trust_model.dart`
- Modify: `gui/lib/hub_client.dart:759-771`
- Test: `gui/test/trust_model_test.dart`（没有就建）

**Interfaces:**
- Consumes: Task 1、3 的字段。
- Produces:
  - `AuditLine` 新字段：`int? of`、`List<String> by`、`bool? host`、`String? callerName`、`String? targetName`（只取 `name`）。
  - `TrustView` 新字段：`List<AuditLine>? seen`（null = 旧设备）、`String? hostName`；`bool get canMark => seen != null`。
  - `class TrustProposal { final String kind; final String? text; final int count; final int lastTs; }`
  - `const proposeAfter = 5;`
  - `List<TrustProposal> trustProposals(List<AuditLine> seen, List<TrustOpen> open, {required int n, String? hostName})`：数法见规格 §5.1；按 `lastTs` 新到旧。
  - `TrustSource` 加 `Future<TrustView> decline(String kind, {String? text})` 和 `Future<TrustView> regret(AuditLine line)`。`regret` 对 `{...line.by, ...line.kinds}` 里每一项各发一次（本机：收回 + 写 `closed`/`regretted`，和 Task 3 同样的行；hub：`set_trust` 带 `open:false, mark:'regret', of: line.ts`）。`line.by` 空、是 `open` 行时，收回 `kinds` 里已放开的。
  - `LocalTrustSource.load` 填 `seen`（30 天、同样五种）和 `hostName`（从本机 Host 组件配置读；读不到就 null）。

- [ ] **Step 1: 测试** `trustProposals`：
  - `counts_to_n`：Host 相关的 `allowed_once` `touch` n 次 → 一条，`count == n`；n−1 次 → 无。
  - `a_denial_resets`：n−1 次、`denied`、1 次 → 无；再 n−1 次 → 有。
  - `declined_and_regretted_reset`：同上，换 `via:trust` 的 `declined`、`regretted`、`closed`。
  - `only_host_lines_count`：`host:false` 的 n 次 → 无；没有 `host`、`targetName == hostName` 的 n 次 → 有；没有 `host`、名字不对 → 无。
  - `never_and_empty_literals`：`never` 非空、`lit:e3b0c44298fc1c14`、字面类无 text → 无。
  - `open_is_not_proposed`：已在 `open` 里的 → 无。
  - `multi_kind_line`：`kind:["ls","touch"]` 的行，两类各加 1。
  - `literal_text_is_latest`：字面类提议的 `text` 取最近一行的。
- [ ] **Step 2: 测试本机两种标记**（临时目录）：`decline` 写 `declined` 行、不动 trust.json；`regret` 一行 `by:["read-only","touch"]` → 两项都从 trust.json 去掉，审计多 2 个 `closed`、`ls`/`touch` 等各一个 `regretted{of}`。
- [ ] **Step 3: 跑** `flutter test test/trust_model_test.dart`，失败。
- [ ] **Step 4: 实现**；`HubClient.setTrust` 加可选 `mark`、`of`，`TrustView.parse` 读 `seen`、`host_name`。
- [ ] **Step 5: 跑** `flutter test test/trust_model_test.dart` 全过；`flutter analyze` 干净。
- [ ] **Step 6: 提交** `feat(gui): 算「可以交给 Host 的」，「不用」「这次不该放」`

### Task 5: 「放行」页和手机设置（Dart 界面）

**Files:**
- Modify: `gui/lib/pages/trust_page.dart`
- Modify: `gui/lib/phone/settings_page.dart:85-99`
- Test: `gui/test/trust_page_test.dart`、`gui/test/phone/settings_page_test.dart`（有就加）

**Interfaces:**
- Consumes: Task 4 全部。

- [ ] **Step 1: 测试** `trust_page_test.dart`：
  - `proposals_section`：页里有提议时出现「可以交给 Host 的」，行写「你放行过 N 次，没拒绝过」，点「交给 Host」调 `set(kind, open:true, text)`，点「不用」调 `decline`；没有提议时没有这一栏。
  - `regret_button`：`open`、`allowed_once` 的行有「这次不该放」，别的没有；点了弹确认框，`by` 含 `read-only` 时文字是「会关掉 只看不改的命令，里面的命令都回到要你点」；确认后调 `regret(line)`；已有 `regretted{of: line.ts}` 的行显示「已标不该放」、没按钮。
  - `old_device_shows_no_marks`：`seen == null` → 没有提议栏、没有「不用」「这次不该放」，「放开这一类」照旧。
- [ ] **Step 2: 测试** 手机设置：两个设备各有 2、1 条提议 → 「放行」那一行右边显示 3；取不到的设备不算、不报错；0 条不显示数字。
- [ ] **Step 3: 跑**，失败。
- [ ] **Step 4: 实现**。提议栏用 `trustProposals(v.seen!, v.open, n: proposeAfter, hostName: v.hostName)`，种类名沿用 `_label`、字面类写「这一条命令：…」。「已标不该放」从 `seen` 里的 `regretted` 行的 `of` 认。手机设置打开时对 hub 能连上的设备各取一次 `trust`。
- [ ] **Step 5: 跑** `flutter test`（trust、settings、reply 相关）和 `flutter analyze`，全过。
- [ ] **Step 6: 提交** `feat(gui): 放行页提议交给 Host、标这次不该放`

### Task 6: 收尾

**Files:**
- Modify: `docs/superpowers/specs/2026-12-10-rapp-exec-permission-p2-design.md`（末尾加「做完时定下的」）
- Modify: `tasks/todo.md`（实机检查）

- [ ] **Step 1: 全量**：`nice -n 19 cargo test -p rapp-net -p rapp-term -p rapp-service -p rapp-hub -p rapp-testkit`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。失败的先单独重跑，仍失败就修或在 todo 写明（这台 Mac 上已知的两个 LAN 测试除外）。
- [ ] **Step 2: todo 加实机检查**：①在手机「需要你」里对 Host 开的 Claude Code 确认框点允许，`rapp audit` 那行是「允许这一次」；②同一类点够 N 次，「放行」页出现提议，点「交给 Host」后 Host 直接做；③标「这次不该放」，那一类回到要你点；④在自己开的终端里点允许不会攒出提议；⑤手机设置里「放行」显示提议数。
- [ ] **Step 3: 合并**：`git merge main` 到分支，在 main 上 `git merge --no-ff feat/exec-permission-p2 -m "merge: 执行权限第二期：rApp 提议把常放行的交给 Host（feat/exec-permission-p2）"`。
