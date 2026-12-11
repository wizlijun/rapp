# Host 和小弟分开 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 小弟（Host 开的终端）停下、出错先叫醒 Host，不报到东家手机；「需要你」里不出小弟的闲事；确认框照旧到东家；Host 不在时一切照旧。

**Architecture:** 巡检（`rust/patrol`）按「谁开的」把小弟的 blocked / error 从汇报里拿出来，改成叫醒原因；界面（`gui`）在算「需要你」和首页的做完/出错时，跳过 Host 在场时小弟的非确认类事项；两份 Host skill 跟着改说法。

**Tech Stack:** Rust（rapp-patrol）、Flutter/Dart（gui）、Markdown（integrations/host）。

**Spec:** `docs/superpowers/specs/2026-12-11-rapp-host-xiaodi-design.md`

## Global Constraints

- 小弟 = 同一台设备上，「谁开的」顺着链能追到本机 Host 的终端（`host_agent` 那一个）的终端；Host 的终端自己不是小弟。链最多追 8 层，遇到环就停。
- 「Host 在场」= 同一台设备上有一个 `host_agent` 的终端、而且没死（界面上 `!dead`；巡检里它在这一轮的列表里）。不在场时，第 1、2 条都不生效，行为和现在一模一样。
- 确认类一律照旧到东家：rApp 的确认卡片（`ps.app == 'rapp'`）、带 `ps.ask` 的、`ps.kind` 是 `permission` / `question` / `auth` 的。
- 叫醒原因原文：`小弟 <名字> 停在 <状态词>`，状态词：blocked →「在等回答」，error →「出错了」；多条用「；」接（巡检已有的拼法）。
- 不新增配置项；不改协议字段（只读已有的 `host_agent`、`by`）。
- 构建用 `CARGO_BUILD_JOBS=2 nice -n 19`（cargo 在 `$HOME/.cargo/bin`）；flutter 在 `~/development/flutter/bin/flutter`；一次最多两个重命令。
- 提交信息结尾 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. Host 的终端自己停在 blocked：照旧报给东家（它不是小弟），也不叫醒它自己。
2. 小弟开的终端（孙辈）也算小弟；别人开的终端（东家、别的设备）照旧报。
3. 小弟停在 Claude Code 的权限确认（`kind: permission`）：东家照样在「需要你」里看到。
4. Host 的终端死了 / 不在：小弟的做完、出错照旧报给东家。
5. 旧快照（巡检存的上一轮里没有 `host_agent` 字段）读进来不报错。

---

### Task 1: 巡检把小弟的停下和出错改成叫醒 Host

**Files:**
- Modify: `rust/patrol/src/terms.rs`（`Row` 加 `host_agent`，`rows_from_ls` 读它，新函数 `crew`）
- Modify: `rust/patrol/src/round.rs`（`Patrol::round` 里分开小弟）
- Test: 两个文件里的 `#[cfg(test)]`

**Interfaces:**
- Produces: `Row.host_agent: bool`（`#[serde(default)]`）；`pub fn crew(rows: &[Row]) -> BTreeSet<String>`：返回小弟的 id（没有在场的 Host 时为空）。`Row.by` 现在是 `dev/term(name)`，比的是其中的 `term` 部分。

- [ ] **Step 1: 写测试**（`terms.rs`）：`crew_follows_by_chain`：rows = Host(id h, host_agent)、a(by …/h(Host))、b(by …/a(a))、c(by -)、d(by …/x(东家的))；`crew` = {a, b}。`crew_empty_without_host`：没有 host_agent 的行 → 空。`crew_stops_on_loop`：a 由 b 开、b 由 a 开、都不到 h → 不算，且不死循环。`old_snapshot_reads`：不带 host_agent 的 JSON 反序列化成 false。`rows_from_ls_reads_host_agent`。
- [ ] **Step 2: 写测试**（`round.rs`）：`crew_bad_wakes_host_not_owner`：上一轮 a working，这一轮 a blocked、c error → 汇报（`patrol` 那条 emit）只提 c，不提 a；`wakes` 有一条「小弟 a 停在 在等回答」。`crew_back_not_reported`：小弟从 blocked 恢复 → 汇报里不出现它。`host_itself_still_reported`：Host 的终端 blocked → 照旧在汇报里、不进 wakes。`no_host_means_old_behaviour`：没有 host_agent 行时，小弟 blocked 照旧进汇报。「另有 … 还没恢复」那一串也不列小弟。
- [ ] **Step 3: 跑** `cargo test -p rapp-patrol` —— 新测试失败。
- [ ] **Step 4: 实现**。`round` 里先算 `crew(&rows)`；`bad` / `back` / `still` 都先去掉小弟再拼汇报；小弟的 `bad` 每条按 Global Constraints 的原文加进 `wakes`。日志、日报、`diff.changes` 不变（Host 自己看的）。
- [ ] **Step 5: 跑** `cargo test -p rapp-patrol -p rapp-service` 和两者的 clippy `-D warnings` —— 全过。
- [ ] **Step 6: 提交** `feat(patrol): 小弟停下和出错叫醒 Host，不报给东家`

### Task 2: 「需要你」和首页不出小弟的闲事

**Files:**
- Create: `gui/lib/ui/crew.dart`
- Modify: `gui/lib/ui/main_state.dart`（`_allNeeds` 里文字终端 blocked 的几处）、`gui/lib/phone/home_model.dart`（做完 / 出错的 candidate）
- Test: `gui/test/ui/crew_test.dart`、`gui/test/phone/home_model_test.dart`、「需要你」现有的测试文件（`gui/test/needs_you_answer_test.dart` 或同类）

**Interfaces:**
- Produces: `bool isCrew(TermRow row, List<TermRow> rows, String device)`（顺着 `row.by` 追到同设备一个活着的 `hostAgent` 行；8 层上限；自己是 Host 返回 false）；`bool isAskLike(TermPs ps)`（`app == 'rapp'` 或 `ask != null` 或 `kind` ∈ {permission, question, auth}）。

- [ ] **Step 1: 写测试**（`crew_test.dart`）：同 Task 1 的四种链（直属、孙辈、别人开的、环）；Host 死了（`dead`）→ 都不是小弟；`isAskLike` 各种 ps。
- [ ] **Step 2: 写测试**：「需要你」里——小弟 blocked（kind null，无 ask）不出现；小弟 blocked kind permission 出现；Host 自己 blocked 出现；Host 死了时小弟 blocked 出现。首页——小弟做完 / 出错不出现；Host 死了时出现；东家开的照旧出现。远端设备（hub 的 termLists）同样适用。
- [ ] **Step 3: 跑** 新测试 —— 失败。
- [ ] **Step 4: 实现**。在 `_allNeeds` 产出文字终端 blocked 项（本机和 hub 两路）的地方：`isCrew && !isAskLike` 就跳过；`home_model.dart` 做完 / 出错的 candidate：`isCrew` 就跳过（错误也跳过，交给 Host）。终端列表、全景卡片不改。
- [ ] **Step 5: 跑** `flutter analyze` 和 `flutter test test/ui test/phone test/needs_you_answer_test.dart` —— 全过。
- [ ] **Step 6: 提交** `feat(gui): 「需要你」和首页不出小弟的闲事，确认框照旧`

### Task 3: 两份 Host skill 改说法

**Files:**
- Modify: `integrations/host/rapp-host-dispatch.md`、`integrations/host/rapp-host-patrol.md`

- [ ] **Step 1:** `rapp-host-dispatch.md` 规则里「派出去的终端停在 blocked、出错，巡检会报到东家手机上；你照常按第 5 步处理。」改成原文：「你派的小弟停在 blocked、出错，巡检不报给东家，会叫醒你（「巡检：小弟 <名字> 停在 …」）。照第 5 步处理；你处理不了，按 rapp-host-patrol 第 2 步写进 ASK.md。小弟的确认框照旧直接到东家手机。」
- [ ] **Step 2:** `rapp-host-patrol.md` 第 1 步原因列表加一条，原文：「- **小弟 <名字> 停在 在等回答 / 出错了**：用 `rapp term read <编号>` 看它停在哪。任务里能答的就答（`rapp term send`）；出错就看能不能重来；都不行就按第 2 步写进 ASK.md 问东家。」；规则里「blocked 和 error 的终端由巡检一出现就报到手机，你不用再报。」改成原文：「别人开的终端停在 blocked、error，巡检一出现就报到手机，你不用再报；你派的小弟不报给东家，会叫醒你。」
- [ ] **Step 3: 提交** `docs(host): 小弟停下出错先叫醒 Host`

### Task 4: 收尾

**Files:**
- Modify: `tasks/todo.md`（新节「Host 和小弟分开」：规格里的实机检查 1–5，外加「发版后把 integrations/host/ 两份 skill 重新复制到 Host 目录」）

- [ ] **Step 1:** 写 todo。
- [ ] **Step 2:** `git merge main` 进分支；`git diff --name-only --diff-filter=U` 为空才提交（不用管道接 merge 的输出）。
- [ ] **Step 3:** 合并后重跑：`cargo test -p rapp-patrol -p rapp-service`、clippy、`flutter analyze`、`flutter test test/ui test/phone test/needs_you_answer_test.dart`。
- [ ] **Step 4: 提交** `docs(todo): Host 和小弟分开的实机检查`
