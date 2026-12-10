# 会话历史第 3 段：盘点清单 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 侧面板「会话」的分组切换里多一项「盘点」：一屏按「等你 → 出错 → 做完 → 在干活 → 空闲」列出所有开着的会话，第一行是起因、第二行末尾是开了多久；下面折着「已收起 N」「历史 N」，展开才去问被控端；每行能打开、收起、接回、看记录。

**Architecture:** 被控端的终端列表多带三样：每行的起因 `first`（出门前多打一层码）和开的时间 `started`，本机那一行 `records`（已收起、其余结束了的两个数）。`records` 同时说明这台设备认得 4 个新的设备请求：`park_term`、`resume_term`（人用的收起、接回，不查是谁开的）和只读的 `ended_terms`、`term_record`（结束了的记录一页、一份记录一页）。它们走和 `end_term`、`restore_terms` 一样的通道和权限：service 转给 serve，hub 转成事件给界面。界面只在设备有 `records` 时显示折叠和按钮；Windows、旧版本没有，什么都不多显示。打字、出字的路一行不改。

**Tech Stack:** Rust（`rapp-term`、`rapp-net`、`rapp-service`、`rapp-hub`、`rapp-testkit`），Flutter（`gui/lib/ui`、`gui/lib/hub_client.dart`）。不加新依赖。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`：§5.2、§5.5、§6、§7.1、§8、§9、§11 第 3 段、§12、§13。第 2 段的用法：`docs/superpowers/measurements/2026-12-10-rapp-session-history-p2-acceptance.md`。不做：手机界面（§13、S5），Windows 上的收起、接回、历史（§3），agy 按名字接（R7）。

**关于 Windows 的代码（单独说明）：** 本计划不改任何已有的 `cfg(windows)` 代码。只新加 2 处 `#[cfg(not(unix))]` 分支：`local::Status` 的 `first()`、`started()` 两个读字段的函数在非 unix 上返回 `None`、`0`，写法和现有的 `filled()`、`answer()` 一模一样（新字段照第 2 段的规矩加 `#[cfg(unix)]`，`tests/win_local.rs` 不用动）。Windows 目标的 clippy 在任务 8 里跑；合并前请 Windows 机器过一次 `scripts/check-windows.ps1`（和第 2 段一样）。

## Global Constraints

- **（执行时定的）看记录送出去的时间线也过 `mask::outward`**：`record` 回给客户端的每一行里用户的文字（`in` 的文字、`first`）都过 `mask::outward`，和起因同一层码；被控端文件不变。停下那一屏不再加码（看活着的终端时屏幕本来就经过中继）。

- **命令**：每条验证命令都先 `export PATH=/Users/bruce/.cargo/bin:/Users/bruce/development/flutter/bin:$PATH`；`cargo` 在 `rust/` 里跑，`flutter` 在 `gui/` 里跑；都加 `nice -n 19`，同一时间只跑 1 条。
- 在 `.worktrees/session-history`（分支 `feat/session-inventory`）里做，只合进本机 `main`。**不改版本号和 `Cargo.lock`**，不加依赖（S8）。不改 `gui/android/`、`rust/android-ffi/`，所以不用跑 `scripts/build-android.sh`。
- **图片不进主会话**（S8、仓库 `CLAUDE.md`「图片」一节）：要看界面就派子 agent 截图、先跑 `scripts/shrink-image.sh`，只交回文字结论。
- **§8 的规矩**：`pump_output`、`pump_keyboard`、`pump_input`、`Shared::hear`、`Shared::note_input`、`Tap::put` 和 `view.rs` 的输入一行不改。新加的事只在 holder 回 `status`（serve 每 2 秒问一次）、serve 列终端、serve 答新请求时做。
- **S1 出门前多打一层码**：只用在离开被控端的 `first` 上（终端列表的每行、`ended_terms` 的每行、`term_record` 的 `row`）。门牌、时间线文件、本机的 `rapp term hist`、`rapp term show` 不变。
- **S2 只读请求带什么**：结束了的记录一行只带 `key`、`name`、`first`、`how`、`at`、`state`、`prog`（编号、名字、起因、怎么结束的、结束时间、结束时状态、程序）；**不带目录、命令、环境、对话把手、恢复命令**。看记录带门牌的同一行和时间线（已经按 §5.5 打过码的，原样）一页。
- **S3**：界面上的收起、接回是人做的：不查「是不是你开的」，只要过了终端请求那道权限（`term::allowed`，和 `end_term` 一样）。用新的 serve 请求 `park`、`resume`，不用 `park_cmd`、`resume_cmd`。
- **S4**：Windows 设备不显示收起、接回按钮（也不显示折叠和「看记录」）：它的终端列表本机行没有 `records`。
- **S5**：只做电脑和平板的侧面板「会话」。`gui/lib/phone/` 不动。
- **S6**：开着的「开了多久」从 `started` 算；结束了的说结束了多久之前。
- **S7**：档位 `blocked`=等你，`error`=出错，`done`=做完，`working`=在干活，其余（`idle`、没有状态、GUI 应用）=空闲。
- 设备请求的名字：`park_term`、`resume_term`、`ended_terms`、`term_record`；serve 请求的名字：`park`、`resume`、`ended`、`record`。**不要**叫 `hist`、`show`、`term_hist`、`term_show`：`rust/testkit/tests/term.rs` 的 `a_peer_cannot_ask_for_saved_or_history` 钉着别的设备问不到这几个。
- service 的运行日志（`log_fields`）里不写终端编号、名字、起因、时间线。
- 确切的字（界面）：档位标题「等你」「出错」「做完」「在干活」「空闲」；芯片「盘点」；折叠「已收起 N ›」「历史 N ›」（项目、自由区里不带数字：「已收起 ›」「历史 ›」）；按钮「收起」「接回」「看记录」「再列一些」「接着看」；提醒「接的是这个目录最近一次对话，可能不是原来那次」（`MainState._latestWhy`，已有）。

## 计划里定下来的

读代码（`main` ae4855ad）以后定的。S1–S8 原样照办；下面是裁决没说到、实现的人要知道的。**任务 1 把 S1–S8 和这几条一起回填进规格 §12（D59 起）。**

1. **「盘点」是分组切换的第 4 个芯片，不是 `Grouping` 的新值**：`MainState.inventory`（布尔）。`Grouping` 还被顶栏列表、托盘菜单、上一个 / 下一个用着，加值会改到它们。选 3 种分组的任何一种就离开盘点；和分组一样不存盘。
2. **盘点列哪些**：「会话」这一页在当前范围里列的开着的会话（`listed` 去掉 `Standby.stopped`），加上各台在线设备上开着、这里没打开的终端（`liveTermEntries`），再按范围过滤（`splitByScope`，和别处一致）。GUI 应用也列，没有程序状态，在「空闲」，没有「开了多久」。
3. **第一行**是 `first`；没有就是这张卡现在的标题（标注、程序标题、名字）。有标注又有 `first` 时第一行是 `first`，标注在长按的详情里还看得到。
4. **N 怎么来（S2 选「随终端列表带两个整数」）**：本机那一行 `records: {parked, ended}`，`parked` 是 `end.how == "parked"` 的，`ended` 是其余所有结束了的（结束终端、退出、断掉、可以恢复的都算）。和恢复提示一样每 2 秒随列表算，同一遍扫描里出（`Index::listed`），不多读文件。折叠的数是各台在线设备的和；在项目、自由区里设备的数没法按项目分，折着不写数字，展开以后写列出来的条数（还有下一页时写「N+」）。和是 0、或者没有一台设备带 `records`，就不显示那一行：没有历史的新用户看不到它（§11 第 3 段第 3 条）。
5. **一页多大**：`ended_terms` 一次回的行合起来不超过 60,000 字节（设备之间一行最多 64 KB），带 `next`（下一页从第几条起）；`term_record` 一页时间线不超过 48 KB，带 `next`（下一页从第几个字节起）。界面「再列一些」「接着看」。
6. **多打的那层码**：(a) 在「名字=值」里，名字（不分大小写）含 `key`、`token`、`secret`、`password`、`passwd`、`pwd`、`auth`、`credential`、`cookie`、`session` 之一，值（到空白为止）换成 `‹密钥›`；`author=…` 也会被打掉，接受。(b) 连着 32 个以上的 ASCII 可见字符（`!` 到 `~`，空格、中文都会断开）、里面既有字母又有数字的，整串换成 `‹密钥›`。先过 `mask::mask`。
7. **人收起**：程序在 `working`、`blocked` 时，serve 照旧回 `busy`；界面问一句「程序还在干活或在等你，收起会打断它。还要收起吗？」，点「收起」再送一次带 `force`。贴标签、等标签生效、写 `end.how = parked` 都和命令一样（`local::park`）；门牌 `end.by` 是空（人）。
8. **人接回**：只认编号（`<key>` 或 `term:pty:<key>`），不认名字。在设备的第一个终端 app 里开（和界面恢复一样用 `_launcherOf`）；命令只预填不跑。谁开的照门牌（holder 恢复时本来就沿用）；时间线 `resume` 那行的 `by` 是空。不算进任何终端的 8 个上限。还开着回 `live`，正在恢复回 `busy`，Windows 回 `unsupported`。
9. **收起开在这里的会话**：成功后这张卡照「结束终端」的样子收掉，提示行「已收起 <名字>」。接回成功后在这里打开并选中，提示行「已接回 <名字>」；用了 `latest` 时是「已接回 <名字>；接的是这个目录最近一次对话，可能不是原来那次」。
10. **字**：时间 `spanWords`：不到 60 秒「不到 1 分钟」，不到 1 小时「N 分钟」，不到 1 天「N 小时」，其余「N 天」（都向下取整）。开着的「开了 <span>」；结束了的「<span>前<怎么结束>」，怎么结束：`parked` 收起、`ended` 结束、`exited` 退出、其余（`signal`、没有）断开。看记录每行：`MM-dd HH:mm:ss`（本地时间）加下表的字。

| 时间线的 `t` | 显示 |
| --- | --- |
| `open` | 打开 |
| `resume` | 接回；`convo == "latest"` 时「接回（最近一次对话）」 |
| `in`，`src` 是 `text` | 说：<text>；`cut` 时后面加「…」 |
| `in`，`src` 是 `cmd` | 有字：命令：<text>；没字：有一条命令没记 |
| `in`，`src` 是 `keys` | 有键盘输入 |
| `prog` | 程序：<prog> |
| `stop` | 停下：<档位>；屏幕文字放在下面，等宽字 |
| `end` | 收起 / 结束 / 退出 / 断开 |
| `lost` | 丢了 <n> 条 |
| `full` | 记录满了，之后只记接回和结束 |
| 别的 | 不显示 |

## File Structure

| 文件 | 管什么 |
| --- | --- |
| `rust/term/src/pty/mask.rs` | `outward`：出门前多打的那层码 |
| `rust/term/src/pty/{local,mod}.rs`、`rust/term/src/list.rs` | `Status`、`TermRow` 多 `first`、`started` |
| `rust/term/src/pty/records.rs`、`rust/term/src/pty/hist.rs` | `Tally`、`Index::listed`；`page_within` |
| `rust/term/src/serve.rs`、`rust/term/src/serve/commands.rs` | `HostRow.records`；`Req::{Park, Resume, Ended, Record}` 和它们的 `Worker` 方法 |
| `rust/net/src/msg.rs` | 4 个新 `Op` |
| `rust/service/src/{peer,term,relay_link}.rs` | 转给 serve、记日志 |
| `rust/hub/src/{lib,terms,link}.rs` | 4 个命令、事件、等多久、能不能重发 |
| `rust/testkit/src/bin/fake-rapp-term.rs`、`rust/testkit/tests/{term,hub_terms}.rs` | 假 worker 答新请求；穿过 service 和 hub 的测试 |
| `gui/lib/hub_client.dart` | 解析新字段；4 个请求 |
| `gui/lib/ui/inventory_model.dart`（新） | 档位、排序、时间和记录的字：纯函数 |
| `gui/lib/ui/main_state.dart` | `inventory`、`inventoryEntries`、收起、接回、两个只读请求 |
| `gui/lib/ui/inventory_list.dart`（新）、`gui/lib/ui/term_record_dialog.dart`（新） | 盘点的列表、折叠；看记录 |
| `gui/lib/ui/{sessions_tab,session_block}.dart` | 第 4 个芯片；卡片能换第一行、第二行末尾多一段 |

## Review Focus

1. **旧版本或 Windows 的设备**：本机行没有 `records`。期望：它的行照样按档位列，但没有「收起」「看记录」，折叠不算它，也不向它发任何新请求。（任务 7 `old_and_windows_devices_get_no_folds_or_buttons`）
2. **展开时一台设备答不上来**（离线、超时、回错）：期望别的设备的行照样列，折叠里多一行灰字「<设备>：<原因>」，不整个清空。（任务 7 `a_device_that_fails_keeps_the_others`）
3. **收起一个正在干活的**：期望先问；点「取消」什么都不送，终端还在；点「收起」才带 `force` 再送。（任务 7 `parking_moves_a_row_to_the_parked_fold` 的 busy 分支）
4. **起因里有令牌样子的长串、`API_KEY=…`**：期望卡片、已收起的行、看记录的标题都是 `‹密钥›`；本机 `rapp term show` 的门牌 `first` 照旧。（任务 2 `outward_masks_named_values_and_long_runs`、`rows_carry_first_masked_and_started`；任务 3 `peer_rows_leave_out_dir_and_command`）
5. **5000 份历史**：期望一页不超过 60,000 字节、按 `next` 翻完不重不漏；列表每 2 秒的那次扫描不变慢。（任务 3 `ended_rows_split_parked_and_page`、任务 8 的 F9）

---

### Task 1: 裁决回填规格；待办

**Files:** Modify `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`、`tasks/todo.md`

- [ ] **Step 1: §5.5** 末尾加一段，标【第 3 段裁决】：离开被控端的 `first` 再过一层（「计划里定下来的」第 6 条的 (a)、(b) 原文）；只用在送出去的 `first` 上，时间线、门牌、本机命令不变；代价是标题偶尔多打一块码。
- [ ] **Step 2: §9** 逐条改，每处标 D 号：芯片不是新分组（D67）；列哪些（D68）；第一行（D69）；N 随列表带、项目里不带数字、0 不显示（D60、D70）；「每行能做的」后面加：收起、接回是人做的，不查谁开的（D61），Windows 不显示（D62）；只做电脑和平板（D63）；开了多久和结束了多久（D64）；档位（D65）。最后一条「这是记录里第一样离开被控端的东西」后面加「出门前再多打一层码（D59）」。
- [ ] **Step 3: §12** 接着 D58 加：D59–D66 是 S1–S8（标【第 3 段裁决】，一条一行，写清在哪一节）；D67–D76 是本计划「计划里定下来的」第 1–10 条（标【计划定的】）。
- [ ] **Step 4: §11 第 3 段**下面加一行：「设备请求和权限见 D60、D61；Windows 和旧版本见 D62。」
- [ ] **Step 5: `tasks/todo.md`** 在「### 会话历史第 2 段：收起和接回」那一节后面加「### 会话历史第 3 段：盘点清单（feat/session-inventory）」，写规格和计划的路径，再列实机检查：
  1. Mac：侧面板「会话」点「盘点」，开着 3 个 claude（一个停在问题上、一个做完、一个在干活）：顺序是等你、做完、在干活，第一行是各自的第一句话，第二行末尾「开了 …」
  2. 切到一个项目：只剩这个项目里的；切回全部又都在
  3. 在盘点里点一个空闲终端的「收起」：它从上面消失，「已收起」的数加 1；展开、点「接回」：同一个编号回来，目录对；claude 接的是原对话，接不准的提示行有那句提醒
  4. 收起一个正在干活的：先问；取消什么都不发生；确认后收掉
  5. 「看记录」：开着的、收起的、结束了的各看一次；一份很长的能「接着看」
  6. iPad 上的侧面板同 1–5
  7. 另一台设备（Linux 或另一台 Mac，经 relay）的终端：收起、接回、看记录都行；旧版本的设备：没有折叠、没有按钮，行照样按档位列
  8. Windows 设备：没有收起、接回按钮，没有折叠
  9. 发一句带 `API_KEY=abc123` 的话当第一句：盘点里是 `API_KEY=‹密钥›`；本机 `rapp term show` 的起因照旧
  10. 新装、没项目、没历史：「会话」里只多一个「盘点」芯片，点进去和「会话」一样空
- [ ] **Step 6: 提交** `docs: 会话历史第 3 段的裁决回填规格，待办加实机检查`

### Task 2: 终端列表带上起因和开的时间，出门前多打一层码

**Files:** Modify `rust/term/src/pty/mask.rs`、`rust/term/src/pty/local.rs`、`rust/term/src/pty/mod.rs`、`rust/term/src/list.rs`、`rust/term/src/serve.rs`；Test 前三个和 `serve.rs` 的 `mod tests`、`rust/term/tests/hist.rs`

**Interfaces — Produces:**
- `pub fn mask::outward(s: &str) -> String`：`mask::mask` 之后再做「计划里定下来的」第 6 条
- `local::Status` 多 `#[cfg(unix)] first: Option<String>`、`#[cfg(unix)] started: u64`（都 `serde(default)`，空的不写）；读的函数 `Status::first(&self) -> Option<&str>`、`Status::started(&self) -> u64`（非 unix 返回 `None`、`0`，照 `filled()` 写）
- `Shared::status()` 填 `first`（`self.first` 的克隆）、`started`（`self.meta.started`）
- `list::TermRow` 多 `first: Option<String>`（`default`、`skip_serializing_if = "Option::is_none"`）、`started: u64`（`default`、为 0 不写）
- `status_rows`：`first: s.first().map(|f| mask::outward(&plain(f.to_string())))`，`started: s.started()`

- [ ] **Step 1: 写失败的测试**
  - `mask.rs` `outward_masks_named_values_and_long_runs`，逐条 `(输入, 输出)`：
    - `"修 API_KEY=abc123 的 bug"` → `"修 API_KEY=‹密钥› 的 bug"`；`"db_password=hunter2 then"` → `"db_password=‹密钥› then"`；`"Cookie=abc"` → `"Cookie=‹密钥›"`；`"MY_SESSION=1"` → `"MY_SESSION=‹密钥›"`；`"author=bruce"` → `"author=‹密钥›"`
    - `"mode=fast"`、`"a = b"` 原样
    - `"修复 a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7 的问题"`（34 个字母数字）→ `"修复 ‹密钥› 的问题"`；31 个字母数字混合的原样；40 个纯字母、40 个纯数字原样
    - 20 个「修」+ `v2` + 20 个「改」原样（中文断开，不算长串）
    - `"用 sk-abcdefghijklmnop 试"` 和 `mask::mask` 一样（`‹密钥›`）
  - `local.rs` `status_says_first_and_started`：带 `"first":"修崩溃","started":100` 的 JSON 读出来 `first() == Some("修崩溃")`、`started() == 100`；不带的读出来 `None`、`0`；`Status` 里两个都空时序列化出来没有这两个键
  - `serve.rs` `rows_carry_first_masked_and_started`：`Status { first: Some("修 API_KEY=abc 的 bug\u{7}"), started: 100, ..status_with(None) }` → `status_rows` 那一行 `first == Some("修 API_KEY=‹密钥› 的 bug")`、`started == 100`；`first` 空的那一行 `first == None`，它的 JSON 里没有 `first`、没有 `started`
  - `tests/hist.rs` `the_list_says_what_it_is_for`：照文件里已有的起因测试开一个记录开着的 holder，送一段文字「修中文程序名崩溃」，等门牌有 `first`；`local::status` 的 `first() == Some("修中文程序名崩溃")`，`started()` 和开的那一秒差不超过 5
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --lib outward status_says rows_carry`、`nice -n 19 cargo test -p rapp-term --test hist the_list_says`
- [ ] **Step 3: 实现。** `(b)` 按字符扫：连着的 `'!'..='~'` 一段，长度（字符数）≥ 32 而且有 ASCII 字母和 ASCII 数字，整段换掉；`(a)` 在 `(b)` 之前做，名字是 `=` 左边连着的 `[A-Za-z0-9_.-]`。先 `rg 'Status \{' rust/term`、`rg 'TermRow \{' rust/term`，把字面量（`serve.rs`、`gate.rs`、`gated.rs` 的测试，`local.rs` 里的）补齐；有在 `cfg(windows)` 里的就停下报告
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term --lib`、`nice -n 19 cargo test -p rapp-term --test hist`
- [ ] **Step 5: 提交** `feat(term): 终端列表带上起因和开的时间，起因出门前多打一层码`

### Task 3: 结束了的记录：两个数、两个只读请求

**Files:** Modify `rust/term/src/pty/records.rs`、`rust/term/src/pty/hist.rs`、`rust/term/src/serve.rs`、`rust/term/src/serve/commands.rs`、`rust/term/tests/perf.rs`（只改 `f9_index`）；Test 前四个的 `mod tests`

**Interfaces — Consumes:** 任务 2 的 `mask::outward`

**Produces:**
- `records::Tally { pub parked: usize, pub ended: usize }`（`Serialize`、`Deserialize`、`Clone`、`Copy`、`Debug`、`PartialEq`、`Default`）
- `Index::listed(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> (Vec<Snapshot>, Tally)`：前一半和 `restorable` 一模一样，后一半从同一次 `not_alive` 数出来；`restorable` 改成调它
- `HostRow.records: Option<Tally>`（`default`、`skip_serializing_if = "Option::is_none"`）；`hosts()` 用 `listed`，`records` 在 `records::HISTORY` 为假（Windows）时是 `None`。`records::HISTORY` 改成 `pub(crate)`
- `hist::page_within(term_dir: &Path, key: &str, from: u64, max: u64) -> std::io::Result<(Vec<Value>, Option<u64>)>`；`page` 调它，`max = PAGE`
- `commands::peer_row(s: &Snapshot, live: bool) -> Value`：键只有 `key`、`name`（`plain`）、`first`（`plain` 再 `outward`）、`prog`（`plain`）；`live` 为假时再加 `how`（`end.how`，没有 `end` 时 `"signal"`）、`at`（`end.at`，没有时 `saved`）、`state`（`end.state`）。空的不写
- serve 的 `Req::Ended { #[serde(default)] parked: bool, #[serde(default)] from: u64 }` → `Worker::ended_rows(&self, parked: bool, from: u64) -> Value`：`{"ok":true,"rows":[…],"next":<u64>?}`。行的顺序和 `Index::ended` 一样（最后结束的在前），`parked` 为真只要 `how == "parked"` 的，为假只要其余的；从第 `from` 条起放，整个回答的 JSON 不超过 `PEER_LINE = 60_000` 字节；放不下的第一条的序号是 `next`
- serve 的 `Req::Record { term: String, #[serde(default)] from: u64 }` → `Worker::record_for_peer(&self, term: &str, from: u64) -> Value`：`term` 只认 `key::named` 认得出的编号和 `term:pty:<编号>`，别的回 `{"error":"not found"}`。回 `{"ok":true,"term":<id>,"live":<bool>,"row":peer_row(..),"lines":[…],"next":<u64>?}`，`lines` 是 `page_within(.., from, RECORD_PAGE = 48 << 10)`；开着的终端名字用它现在的。门牌读不出回 `unreadable`，和 `record` 一样

- [ ] **Step 1: 写失败的测试**
  - `records.rs` `tally_counts_parked_and_the_rest`：门牌 2 个 `parked`、1 个 `ended`、1 个 `exited`、1 个没有 `end`、1 个在 `live` 里 → `Tally { parked: 2, ended: 3 }`；`listed` 的第一项和 `restorable` 一样
  - `hist.rs` `page_within_stops_at_max`：100 行、每行约 1 KB → `page_within(.., 0, 48 << 10)` 不超过 48 行、`next` 有；从 `next` 接着读到没有 `next`，拼起来正好 100 行、不重复
  - `commands.rs` `peer_rows_leave_out_dir_and_command`：门牌带 `cwd = "/secret/dir"`、`cmd = "vim /secret/notes.txt"`、`venv`、`convo`、`resume`、`first = "API_KEY=abc"`、`end = parked` → `peer_row` 的键集合正好是 `{key,name,first,how,at,state,prog}`（`state` 有时），`first == "API_KEY=‹密钥›"`，整行转成字符串不含 `/secret`；`live = true` 时没有 `how`、`at`、`state`
  - `serve.rs` `ended_rows_split_parked_and_page`：3 个收起、2 个结束 → `ended_rows(true, 0)` 3 行、`ended_rows(false, 0)` 2 行，都按结束时间新的在前，没有 `next`；再造 2000 份、每份 `first` 是 80 个字 → 每一页 `serde_json::to_string` 不超过 60,000 字节、有 `next`；按 `next` 翻到底，`key` 拼起来和 `Index::ended` 去掉收起的那些一样
  - `serve.rs` `hosts_have_the_tally`：上面 3 收 2 结的目录里 `list()` 的本机行 `records == Some(Tally { parked: 3, ended: 2 })`
  - `serve.rs` `a_record_for_another_device`：一份结束了的，门牌带 `cwd`、`cmd`，时间线有 `open`、`in text`、`stop` 三行 → `record_for_peer("term:pty:<编号>", 0)` 的 `live == false`、`row` 里没有 `cwd`、`cmd`、`convo`、`resume`，`lines` 和文件里的 3 行一样；只写编号也行；写名字、写没有的编号 → `{"error":"not found"}`
  - `serve.rs` 原来的 `Req` 解析测试旁边：`{"op":"ended"}` 是 `Ended { parked: false, from: 0 }`，`{"op":"record","term":"x","from":5}`，`{"op":"record"}` 解析失败
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --lib tally page_within peer_rows ended_rows hosts_have a_record_for`
- [ ] **Step 3: 实现。** 两个请求的活都放进 `with_records` / `spawn_blocking`，不在 serve 的主线程上读文件（和 `hist`、`record` 一样）；`Record` 先 `by_id` 看它活没活，再像 `record` 那样读。`f9_index` 改成量 `index.listed(..)`（断言 `.0.len() == 50`、`.1.ended == 5000`），线不变
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term --lib`
- [ ] **Step 5: 提交** `feat(term): 列表带上已收起和历史的数，别的设备能读结束了的记录（不带目录和命令）`

### Task 4: 人收起、人接回

**Files:** Modify `rust/term/src/serve.rs`、`rust/term/src/serve/commands.rs`；Test `rust/term/tests/serve.rs`、`serve.rs` 的 `mod tests`

**Interfaces — Produces:**
- `Worker::park_as(&self, st: &Status, by: Option<&By>, force: bool) -> Value`：`park_cmd` 在查过谁开的、有没有 `key` 以后的那一段原样搬过来；`park_cmd` 调它
- `Worker::park(&self, term: &str, force: bool) -> Value`：`cfg!(windows)` 回 `unsupported`；`resolve`；没有 `key` 回 `old window`；`park_as(&st, None, force)`
- `Worker::resume_key(&self, key: &str, snap: Snapshot, by: Option<&By>, run: bool, app: Option<&str>, opener: Option<&Status>) -> Value`：`resume_cmd` 从「找 shell」起的那一段搬过来。窗口放哪：`app` 有而且 `app_ok` 就用它、不贴着谁（`tty` 空）；否则照旧 `beside(opener, ..)`
- `Worker::resume(&self, term: &str, app: Option<&str>) -> Value`：`cfg!(windows)` 回 `unsupported`；`ended_key(term)`；读门牌（读不出、没有照 `resume_cmd`）；`resume_key(&key, snap, None, false, app, None)`。回答和 `resume_cmd` 一样：`{"ok":true,"term":<id>,"convo":<filled>}`
- serve 的 `Req::Park { term: String, #[serde(default)] force: bool }`、`Req::Resume { term: String, #[serde(default)] app: Option<String> }`

- [ ] **Step 1: 写失败的测试**（`tests/serve.rs`，照第 2 段 `park_then_resume_keeps_key_dir_and_env` 的写法，程序用 `common/fake.rs`）
  - `a_person_parks_any_terminal`：人开的（`open`）一个 zsh、调用方 `open_cmd` 开的一个 zsh，各送 `{"op":"park","term":<id>}` → 都 `{"ok":true,"term":<id>}`；2 秒内 holder 都没了；门牌 `end.how == "parked"`、`end.by` 空
  - `a_person_is_told_a_busy_one`：假程序报 `working` → `park` 回的 `error == "busy"`，`told` 里它还在；带 `"force":true` 才 `ok`
  - `a_person_resumes_what_a_command_opened`：调用方 `open_cmd` 开、`park_cmd` 收起；人送 `{"op":"resume","term":"<编号>","app":<测试的 launcher>}` → `ok`，`term` 是原来的 id，`convo == "none"`；新 holder 的 `status.by()` 还是那个调用方（门牌沿用）；时间线最后一行是 `resume`，没有 `by`
  - `a_person_resume_refuses`：开着的 → `error == "live"`；没有的编号 → `not found`；写名字（不是编号）→ `not found`；同一个连着送两次，第二次 `live` 或 `busy`，不多出窗口
  - `serve.rs` 解析：`{"op":"park","term":"x"}` 的 `force` 是假；`{"op":"resume","term":"x"}` 的 `app` 是 `None`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --test serve a_person`
- [ ] **Step 3: 实现**，先搬再加：搬完先跑一遍第 2 段的 `park`、`resume` 测试（`nice -n 19 cargo test -p rapp-term --test serve park resume`）全过，再加两个新入口
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term --test serve`、`nice -n 19 cargo test -p rapp-term --test park`
- [ ] **Step 5: 提交** `feat(term): 人能收起、接回任何终端，不查是谁开的`

### Task 5: 4 个设备请求穿过 service 和 hub

**Files:** Modify `rust/net/src/msg.rs`、`rust/service/src/peer.rs`、`rust/service/src/term.rs`、`rust/service/src/relay_link.rs`、`rust/hub/src/lib.rs`、`rust/hub/src/terms.rs`、`rust/hub/src/link.rs`、`rust/testkit/src/bin/fake-rapp-term.rs`；Test `msg.rs`、`term.rs`、`terms.rs`、`link.rs` 的 `mod tests`、`rust/testkit/tests/term.rs`、`rust/testkit/tests/hub_terms.rs`

**Interfaces — Consumes:** 任务 3、4 的 serve 请求和回答

**Produces:**
- `Op`（`rename_all = "snake_case"`，doc 注释都写「An older device answers "unknown op"」）：
  - `ParkTerm { term: String, #[serde(default, skip_serializing_if = "std::ops::Not::not")] force: bool }`
  - `ResumeTerm { term: String, #[serde(default, skip_serializing_if = "Option::is_none")] app: Option<String> }`
  - `EndedTerms { #[serde(default, skip_serializing_if = "std::ops::Not::not")] parked: bool, #[serde(default, skip_serializing_if = "is_zero")] from: u64 }`
  - `TermRecord { term: String, #[serde(default, skip_serializing_if = "is_zero")] from: u64 }`
- service：`peer.rs` 把这 4 个和 `EndTerm` 放在一起交给 `term::request`；`term::request` 送 serve `{"op":"park","term","force"}`、`{"op":"resume","term","app"}`（等 `restore_wait(&[term])`）、`{"op":"ended","parked","from"}`、`{"op":"record","term","from"}`，回答走 `answer`；`log_fields`：`{"op":"park_term","force":<bool>}`、`{"op":"resume_term"}`、`{"op":"ended_terms","parked":<bool>}`、`{"op":"term_record"}`；`relay_link.rs` 里 `ResumeTerm` 和 `RestoreTerms` 一样算一次会话
- hub：`lib.rs` 的终端命令加 `park_term`、`resume_term`、`ended_terms`、`term_record`；`terms::event`：
  - `ParkTerm` → `{"event":"term_parked","id","term"}`
  - `ResumeTerm` → `{"event":"term_resumed","id","term":r["term"],"convo":r["convo"]}`
  - `EndedTerms` → `{"event":"ended_terms","id","rows":r["rows"]}`，回答有 `next` 时加 `"next"`
  - `TermRecord` → `{"event":"term_record","id","term":r["term"],"live":r["live"],"row":r["row"],"lines":r["lines"]}`，有 `next` 时加
- `link.rs`：`reply_wait(ResumeTerm) == OPEN_TERM_WAIT`；`repeatable` 对 `ParkTerm`、`ResumeTerm` 为假
- 假 worker：`park` 回 `{"ok":true}`；`resume` 回 `{"ok":true,"term":"term:pty:<term>","convo":"latest"}`；`ended` 回 `{"ok":true,"rows":[{"key":"1796734500T00","name":"n","how":"parked","at":1}],"next":1}`；`record` 回 `{"ok":true,"term":"term:pty:<term>","live":false,"row":{"key":<term>,"name":"n"},"lines":[{"t":"open","at":1}]}`；都照现有的写进 `term.log`

- [ ] **Step 1: 写失败的测试**
  - `msg.rs` `the_inventory_ops_round_trip`：4 个各自序列化再读回一样；`{"op":"park_term","term":"t"}` 的 `force` 假、序列化回去没有 `force`；`{"op":"ended_terms"}` 是 `parked: false, from: 0`
  - service `term.rs` 现有的「日志里没有秘密」那个测试加 4 个：`log_fields` 里没有 `term` 键、转成字符串不含 `k-secret`
  - hub `terms.rs` `inventory_commands_have_their_events`：上面 4 个事件逐个对；`ended_terms` 没有 `next` 时事件里没有 `next` 键
  - hub `link.rs`：`!repeatable(&Op::ParkTerm{..})`、`!repeatable(&Op::ResumeTerm{..})`、`repeatable(&Op::EndedTerms{..})`；`reply_wait(&Op::ResumeTerm{..}) == OPEN_TERM_WAIT`
  - testkit `term.rs` `inventory_requests_reach_the_worker`：照 `restore_and_forget_terms_reach_the_worker`，4 个请求的回答都 `ok`；`term_requests` 按 `park`、`resume`、`ended`、`record` 各一条，内容正好是上面送 serve 的 JSON；service 日志有 4 条 `request`，`op` 是 4 个名字，整份日志不含 `k-secret`。`a_peer_cannot_ask_for_saved_or_history` 不改、照样过
  - testkit `term.rs` 里照 `with_terminals_off_nothing_starts` 关掉终端：4 个都回 `terminal sessions are off`
  - testkit `hub_terms.rs` `inventory_goes_through_the_hub`：hub 命令 `{"cmd":"park_term","id","term":"term:pty:k"}` → `{"event":"term_parked",…}`；`resume_term` → `convo == "latest"`；`ended_terms` → `rows` 一行、`next == 1`；`term_record` → `lines` 一行
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-net msg`、`nice -n 19 cargo test -p rapp-service term`、`nice -n 19 cargo test -p rapp-hub terms link`、`nice -n 19 cargo test -p rapp-testkit --test term inventory`、`nice -n 19 cargo test -p rapp-testkit --test hub_terms inventory`
- [ ] **Step 3: 实现。** 先 `rg 'Op::EndTerm' rust`，每个列了 `EndTerm` 的 `match` 都看一眼新请求要不要进去（`peer.rs` 的 prelogin 分支照旧挡掉）
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-testkit --test term`、`nice -n 19 cargo test -p rapp-testkit --test hub_terms`
- [ ] **Step 5: 提交** `feat: 收起、接回、结束了的记录和看记录成了设备请求`

### Task 6: 界面的数据：hub_client、MainState、盘点的纯函数

**Files:** Modify `gui/lib/hub_client.dart`、`gui/lib/ui/main_state.dart`；Create `gui/lib/ui/inventory_model.dart`；Test `gui/test/hub_client_test.dart`、`gui/test/ui/inventory_model_test.dart`（新）、`gui/test/ui/inventory_state_test.dart`（新）

**Interfaces — Consumes:** 任务 2、3 的列表字段；任务 5 的命令和事件

**Produces:**
- `TermRow` 多 `final String? first`、`final int started`（默认 0）；`TermHost` 多 `final TermTally? records`；`class TermTally { const TermTally(this.parked, this.ended); final int parked, ended; }`
- `class TermEnded { const TermEnded(this.key, this.name, {this.first, this.how, this.state, this.at = 0, this.prog}); static TermEnded? parse(Object? v); }`（没有字符串 `key` 就是 `null`）
- `class TermEndedPage { const TermEndedPage(this.rows, this.next); final List<TermEnded> rows; final int? next; }`
- `class TermRecord { const TermRecord(this.term, this.live, this.row, this.lines, this.next); final String term; final bool live; final TermEnded row; final List<Map<String, dynamic>> lines; final int? next; }`
- `HubClient`：`Future<void> parkTerm(String id, String term, {bool force = false})`（`term_parked`，之后刷新 `terms(id)`）；`Future<({String term, String? convo})> resumeTerm(String id, String term, {required String app})`（`term_resumed`，之后刷新）；`Future<TermEndedPage> endedTerms(String id, {required bool parked, int from = 0})`；`Future<TermRecord> termRecord(String id, String term, {int from = 0})`。设备的拒绝照旧抛 `HubException(<原话>)`
- `inventory_model.dart`：
  - `enum Tier { waiting, fault, done, working, idle }`；`String tierLabel(Tier t)`；`Tier tierOf(String? state)`（S7）
  - `List<({Tier tier, List<T> items})> byTier<T>(List<T> items, {required String? Function(T) stateOf, required int Function(T) startedOf})`：按 `Tier` 的顺序，空的档不出；档里 `started` 大的在前，一样的保持原顺序
  - `String spanWords(int seconds)`、`String openForWords(int now, int started)`（`started <= 0` 回 `''`）、`String howWord(String? how)`、`String endedWords(int now, TermEnded r)`（「计划里定下来的」第 10 条）
  - `({String head, String? body})? recordLine(Map<String, dynamic> line)`：表里的字；`head` 是 `MM-dd HH:mm:ss` + 空格 + 字；只有 `stop` 有 `body`；认不得的回 `null`
- `MainState`：
  - `bool inventory = false`；`void setInventory(bool on)`；`setGrouping` 把 `inventory` 置假
  - `List<SessionEntry> get inventoryEntries`（「计划里定下来的」第 2 条）
  - `TermTally? recordsOf(String device)`：在线、本机行有 `records` 才有；`List<String> get recordDevices`：`hub.hosts` 的顺序里 `recordsOf` 不是 `null` 的
  - `enum ParkOutcome { done, busy, failed }`；`Future<ParkOutcome> parkTerm(String device, String app, {bool force = false})`：`busy` 不写提示行；成功照第 9 条（<名字> 是卡片的标题）；`unknown op`、`unsupported` 的提示行「这台设备的 rApp 太旧，不能收起终端」，其余是原话
  - `Future<void> resumeTerm(String device, String key)`：`_waitTerm(device, '正在接回终端…', …)`，`app` 是 `_launcherOf(device)`，成功照第 9 条；`live` 的提示行「这个终端还开着」；`unknown op`、`unsupported`「这台设备的 rApp 太旧，不能接回终端」；其余 `newTermWords(e)`，再 `_showConsentPrompt(device, e)`（和 `restoreSaved` 一样）
  - `Future<TermEndedPage> endedTerms(String device, {required bool parked, int from = 0})`、`Future<TermRecord> termRecord(String device, String term, {int from = 0})`：转给 hub（`term` 是 `term:pty:<编号>`）

- [ ] **Step 1: 写失败的测试**
  - `hub_client_test.dart` `inventory_fields_and_requests`：`terms` 事件里行带 `"first":"修崩溃","started":100`、本机行带 `"records":{"parked":2,"ended":5}` → 解析出来对；没有的是 `null`、`0`、`null`。4 个方法送的 `cmd` 和字段正好是任务 5 的；`park_term` 回 `{"error":"busy"}` 抛 `HubException`、`message == "busy"`；`ended_terms` 解析出 `rows`、`next`；`term_record` 解析出 `lines`
  - `inventory_model_test.dart`：`tierOf`：`blocked`→`waiting`、`error`→`fault`、`done`→`done`、`working`→`working`、`idle`/`null`/`"x"`→`idle`；`tierLabel` 5 个字；`byTier` 给乱序的 6 个（两个 `done`，started 100 和 200）→ 档的顺序、200 在 100 前、空档不出；`spanWords`：59「不到 1 分钟」、60「1 分钟」、3599「59 分钟」、3600「1 小时」、86399「23 小时」、86400「1 天」；`openForWords(1000, 400)`「开了 10 分钟」、`openForWords(1000, 0)` `''`；`howWord` 4 种；`endedWords` 「3 小时前收起」；`recordLine` 表里每一行各一条，`stop` 的 `body` 是屏幕文字，`{"t":"nope"}` 是 `null`
  - `inventory_state_test.dart`（照 `sessions_tab_test.dart` 的 `FakeTransport` 写法）：
    - `inventory_entries_cover_what_is_not_open_here`：设备上 2 个终端，一个在这里打开、一个没打开 → `inventoryEntries` 两个都有；切到一个只含其一的项目 → 只剩它
    - `parking_an_open_one_takes_its_card_away`：打开的那个 `parkTerm` → 假 hub 收到 `park_term`；回 `term_parked` 以后它不在 `entries` 里，`hint == "已收起 <名字>"`
    - `a_busy_park_says_busy`：回 `{"error":"busy"}` → `ParkOutcome.busy`，卡还在，`hint` 没变
    - `resume_says_latest`：`resumeTerm` 回 `convo: "latest"` → 打开了那个 id、`hint == "已接回 <名字>；接的是这个目录最近一次对话，可能不是原来那次"`；`convo: "id"` → `hint == "已接回 <名字>"`；回 `live` → `hint == "这个终端还开着"`
    - `set_grouping_leaves_the_inventory`：`setInventory(true)` 再 `setGrouping(Grouping.app)` → `inventory == false`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 flutter test test/hub_client_test.dart test/ui/inventory_model_test.dart test/ui/inventory_state_test.dart`
- [ ] **Step 3: 实现**；`TermRow`、`TermHost` 的构造在 `gui/lib`、`gui/test` 里 `rg 'TermHost\(|TermRow\('`，新参数都有默认值，不用改调用的地方
- [ ] **Step 4: 跑，通过**；`nice -n 19 flutter analyze` 干净
- [ ] **Step 5: 提交** `feat(gui): 盘点要的数据：起因、开的时间、记录的数，收起和接回`

### Task 7: 侧面板「盘点」

**Files:** Modify `gui/lib/ui/sessions_tab.dart`、`gui/lib/ui/session_block.dart`；Create `gui/lib/ui/inventory_list.dart`、`gui/lib/ui/term_record_dialog.dart`；Test `gui/test/ui/inventory_test.dart`（新）、`gui/test/ui/sessions_tab_test.dart`

**Interfaces — Consumes:** 任务 6 的全部

**Produces:**
- `TermPs? shownPs(SessionEntry e)`（`session_block.dart` 顶层）：`SessionBlock._ps` 的规则提出来，两处共用
- `SessionBlock` 多 `final String? title`（有就当第一行：`firstTitle([title, label, window], entry.title)`）、`final List<String> more`（默认空，接在第二行 `others` 最后）。别的调用不变
- `SessionsTab`：芯片一排第 4 个 `TabChip(key: Key('group-inventory'), label: '盘点', selected: state.inventory, onTap: () => state.setInventory(true))`；分组芯片的 `selected` 改成 `!state.inventory && state.grouping == g`；`state.inventory` 时下面是 `InventoryList(state: state)`，否则照旧
- `class InventoryList extends StatefulWidget`（`inventory_list.dart`）：
  - 什么都没有（`inventoryEntries` 空、两个折叠都不显示）时只有「会话」那句空话
  - 每个档一个 `SessionGroupTitle(tierLabel(t), key: Key('inventory-tier-${t.name}'))`，下面是 `SessionBlock(state, entry, keyPrefix: 'inventory', showDevice: true, title: row?.first, more: [openForWords(now, row?.started ?? 0)] 去掉空的, middle: …)`；档用 `tierOf(shownPs(entry)?.state)`
  - `middle`：文本终端、它的设备 `recordsOf` 不是 `null` 时两个小按钮「收起」`Key('inventory-park-<entry.key>')`、「看记录」`Key('inventory-record-<entry.key>')`；别的没有
  - 收起：`parkTerm` 回 `busy` 时弹对话框（第 7 条的字），「取消」`Key('inventory-park-cancel')`、「收起」`Key('inventory-park-force')`，后者再调 `parkTerm(.., force: true)`
  - 两个折叠 `Key('inventory-fold-parked')`、`Key('inventory-fold-history')`，字照 Global Constraints；展开时对 `recordDevices` 里那一类数大于 0 的设备各调一次 `endedTerms`，行按范围过滤（键 `<device>/term:pty:<key>`）；某台设备的数变了而且展开着，就重新问那一台；某台失败了，在折叠里加一行灰字「<设备名>：<原话>」，别的照列
  - 记录行用 `SessionCard`（虚线框）：第一行 `first ?? name`，第二行 `cardLines(kind: CardKind.cli, program: prog, status: state 有时 CardPart(tierLabel(tierOf(state))), others: [设备名, endedWords(now, r)])`；`trailing` 是「接回」`Key('inventory-resume-<device>/<key>')`（调 `resumeTerm`），`middle` 是「看记录」`Key('inventory-record-<device>/<key>')`；一台设备还有 `next` 时折叠末尾「再列一些」`Key('inventory-more-<parked|history>')`
- `Future<void> showTermRecord(BuildContext context, MainState state, String device, String term)`（`term` 是 `term:pty:<编号>`）（`term_record_dialog.dart`）：对话框标题 `row.first ?? row.name`，副标题 `row.how` 有时是 `endedWords`、开着时「开着」；正文一行一个 `recordLine`，`body` 用等宽字；有 `next` 时末尾「接着看」`Key('record-next')`，点了接着往下加；请求失败显示原话

- [ ] **Step 1: 写失败的测试**（`inventory_test.dart`，`FakeTransport` 答 `hosts`、`terms`（带 `first`、`started`、`ps` 和本机行的 `records`）、`park_term`、`resume_term`、`ended_terms`、`term_record`、`open`，宽 360）
  - `inventory_orders_by_tier_and_follows_the_project`（§11 第 3 段第 1 条）：5 个终端，状态 `working`、`blocked`、`done`(started 100)、`error`、没有状态，再一个 `done`(started 200)；点 `group-inventory` → `inventory-tier-*` 从上到下是 `waiting fault done working idle`；`done` 里 started 200 的在 100 的上面；有 `first` 的卡第一行是它，没有的是名字；第二行有「开了 」。切到只含其中 2 个的项目 → 只剩那 2 张卡；切回全部 → 6 张
  - `parking_moves_a_row_to_the_parked_fold`（第 2 条）：`records` 起初 `{parked:0, ended:0}`，没有 `inventory-fold-parked`；点某张卡的「收起」→ 收到 `park_term`（没有 `force`）；假 hub 回 `term_parked`，再推一份没有它、`records: {parked:1, ended:0}` 的 `terms` → 卡没了，`inventory-fold-parked` 显示「已收起 1 ›」；点开 → 收到 `ended_terms`（`parked: true`）→ 那一行出现；点「接回」→ 收到 `resume_term`（`term: "term:pty:<key>"`、带 `app`），回 `convo: "latest"` → 提示行有「接的是这个目录最近一次对话」。busy 分支：第一次 `park_term` 回 `busy` → 对话框；点「取消」不再发；再点「收起」→ 对话框 → `inventory-park-force` → 第二个 `park_term` 带 `force: true`
  - `a_new_user_sees_only_the_extra_chip`（第 3 条）：没有会话、没有项目、`records: {parked:0, ended:0}` → 「会话」里有 `group-inventory`，没有 `inventory-*`、没有「已收起」「历史」；点「盘点」→ 只有那句空话，没有 `inventory-tier-*`、没有折叠
  - `old_and_windows_devices_get_no_folds_or_buttons`：两台设备，一台本机行有 `records`、一台没有 → 没有的那台的卡照样在档里，没有 `inventory-park-*`、`inventory-record-*`；折叠只算有的那台；整个过程里没有向没有的那台发 `park_term`、`ended_terms`、`term_record`
  - `a_device_that_fails_keeps_the_others`：两台都有 `records`（各 1 个收起）；展开时一台的 `ended_terms` 回错 `timed out` → 另一台的行在，另有一行「<设备名>：timed out」
  - `the_record_dialog_pages`：点「看记录」→ 收到 `term_record`（`from` 没有）；回 3 行（`open`、`in text` 「修崩溃」、`stop` 带屏幕文字）和 `next: 100` → 对话框里有「说：修崩溃」「停下：做完」和那段屏幕文字；点 `record-next` → 收到 `term_record` `from: 100`
  - `sessions_tab_test.dart` 加一条：`group-inventory` 选中时 3 个分组芯片都不是选中的；点 `group-device` 回到原来的列表
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 flutter test test/ui/inventory_test.dart test/ui/sessions_tab_test.dart`
- [ ] **Step 3: 实现。** 要看效果就派子 agent 截图（先 `scripts/shrink-image.sh`），只要文字结论；图不进主会话
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 flutter test test/ui`、`nice -n 19 flutter analyze`
- [ ] **Step 5: 提交** `feat(gui): 侧面板「会话」多一个「盘点」：按等你、出错、做完、在干活、空闲列出，能收起、接回、看记录`

### Task 8: 全套门禁、F9、合并

**Files:** Modify 规格（§8.2、§12）、`tasks/todo.md`

- [ ] **Step 1: 核对热路径。** `git diff main -- rust/term/src/pty/holder.rs rust/term/src/pty/mod.rs rust/term/src/pty/view.rs rust/term/src/pty/reply.rs rust/term/src/pty/record.rs` 里，Global Constraints 列的那几条路一行没变，`mod.rs` 只多了 `status()` 里的两行。变了就回到那个任务改
- [ ] **Step 2: 重跑 F9**（列表每 2 秒那次扫描多数了两个数）：`nice -n 19 cargo test --release -p rapp-term --test perf -- --ignored --nocapture --test-threads 1 f9_index`。线照旧：没变的中位数不超过 5 毫秒，改了一份的不超过 50 毫秒。`perf.rs` 开头说不要 `nice`；这里照全局的规矩加，超线就等机器闲时不加 `nice` 再跑一次，作废的不挡合并，写进待办。打字、出字的路没改，F1–F6 不重跑。结果写进规格 §8.2 实测下面一行
- [ ] **Step 3: 全部门禁，一条一条跑**（都在 `rust/` 或 `gui/` 里，都先 `export PATH=…`）：
  1. `nice -n 19 cargo test --workspace --no-fail-fast`
  2. `nice -n 19 cargo clippy --workspace --all-targets -- -D warnings`
  3. `CC_x86_64_pc_windows_msvc=/private/tmp/claude-501/s/899599603736/scratchpad/wincc/cc AR_x86_64_pc_windows_msvc=/private/tmp/claude-501/s/899599603736/scratchpad/wincc/cc CARGO_TARGET_DIR=/private/tmp/claude-501/s/899599603736/scratchpad/wintarget nice -n 19 cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
  4. `nice -n 19 flutter analyze`
  5. `nice -n 19 flutter test`

  这台 Mac 上本来就失败的（`bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan` 和两个 LAN 测试）单独重跑，确认和本分支无关；别的失败就停下修
- [ ] **Step 4: Windows**：`git diff main --stat` 里没有 `win_*.rs`、`host-windows`、`svc-windows`；`git diff main | grep -n 'cfg(windows)\|cfg(not(unix))'` 只有开头说明的那 2 处。合并前请 Windows 机器过 `scripts/check-windows.ps1`，没过之前在待办第 3 段那一节写一行
- [ ] **Step 5: 用 superpowers:requesting-code-review 审整个分支**，Review Focus 5 条逐条看
- [ ] **Step 6: 规格**：实现中改了什么，补进 §12（接着 D 号），标【实现时定的】
- [ ] **Step 7:** `git merge main` 解决冲突，再在本机 `main` 上 `git merge --no-ff feat/session-inventory`，提交信息 `merge: 侧面板「会话」能盘点所有会话，收起、接回、看记录（feat/session-inventory）`。不推送、不改版本号
