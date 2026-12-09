# rapp term 6 条命令，第 2 段：跨设备和界面 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在设备 A 的终端里，用同样的 6 条命令管设备 B 上的终端；命令开出来的终端在电脑和手机上看得出是谁开的。

**Architecture:** A 的命令 → A 的服务 → 一条新的设备间指令 `term_cmd` → B 的服务 → B 的 `rapp-term serve`。“是不是自己开的”仍然只在 B 的 `check_own` 里核对；B 查不到的两样（调用方现在叫什么、原来的上级还在不在）由 A 的服务查好带过去。`wait` 用现有的 `watch_terms`。界面只多读列表里已经有的 `by`。

**Tech Stack:** Rust（`rapp-net`、`rapp-conn`、`rapp-ports`、`rapp-term`、`rapp-service`、`rapp-cli`、`rapp-testkit`），Flutter。不加新依赖。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`，做 §7 和 §9 的第 2 段；和前文不同的以 §12 为准。第 3 段（换掉 `hostctl`）另写计划。

## Global Constraints

- **用户 2026-12-09 让这台 Mac 停掉编译、测试和打包。用户亲自说可以之前，只改代码，不跑下面任何一条 `cargo`、`flutter` 命令（用户 2026-12-09 又确认一次：「先只写代码」）。** 这期间“跑”的步骤不打勾，提交信息末尾写「未编译」，不合并。 可以之后：`nice -n 19`，同时最多 1 个，不做并行压力测试。
- 送进终端的文字、启动命令、屏幕内容、目录、终端的名字，都不写进日志、事件和留痕。
- 不带调用方身份的旧指令（`open_term`、`end_term`、`reply_term`）行为一点不变。人在界面上的做法不变。
- 对旧版本的设备：提示对方版本旧，对方没有多出任何终端。不允许退回成“开一个空的 shell”。
- 退出码不变：1 找不到、有歧义、没了；2 用法；3 对方拒绝或连不上；4 停在确认框；5 不是自己开的。连不上时不返回空结果和 0。
- 不改 `cfg(windows)` 里的代码，不改版本号和 `Cargo.lock`。测试不碰真的 Terminal、Ghostty 和 `~/rapp`。
- 在 `.worktrees/term-commands-p2`（分支 `feat/term-commands-p2`）里做，做完只合进本机 `main`。

## 计划里定下来的

1. **用一条新指令，不给旧指令加字段。** 规格 §8 写的是给开终端的指令多带几项。旧设备会忽略不认识的字段，照样开一个空的 shell，正是规格禁止的。新指令旧设备回 `unknown op`，什么都不做。能力表里照规格加 `term_cmd: true`，但判断以 `unknown op` 为准。
2. **调用方是哪台设备，取连接握手时报的编号**，不取请求里写的。没报编号，或者报的就是 B 自己的编号，都当作没有调用方。握手的编号也是自报的，所以水平和规格 §5.3 一样：防认错，不防伪造。
3. **接手以前开的子终端（规格 §5.2 第 2 种）跨设备也成立。** B 发现只差“上级还在不在”时回 `parent?` 和上级的编号；A 查自己的终端：没了就带上 `gone` 再问一次，还在就是 `not own`，查不清是 `busy`。只再问一次。
4. **会改变东西的请求（`open`、`send`、`end`）最多送出一次。** 现在的 `Outbound` 在一条路失败后会换一条路重送，会开出 2 个终端、送 2 遍字。改成：先 `ping` 一次把路找好（可以重试），再送；写出去之后没等到回应就是 `unsure`，不重送。
5. **等待时间。** `Outbound` 等回应一律 20 秒，B 开终端最多要 90 秒。`open` 改等 100 秒，其余 25 秒；命令行等服务的时间跟着放宽（`OPEN_CALL` 150 秒，`CALL` 75 秒）。
6. **目录。** 对别的设备，`--cwd` 不写是对方的家目录；写了相对路径，从对方的家目录算起。
7. **用哪个终端 app。** 调用方不在 B 上，用 B 的第一个可用的（用户排的顺序）。
8. **留痕两边都写。** B 的一行里调用方是 A 的终端；A 的一行多一项 `"device"`，写 B 的编号。
9. **界面：上级在同一台设备上、还在，但不在这一列里**（没打开、折进「还有 N 个」、在别的项目里）：规格没写。不缩进，写「由 <终端名> 开的」。
10. **手机首页的「等你」按急的先后排，不为了缩进改顺序。** 那里只写字：「由 <终端名> 开的」。「在干活的」和设备页照规格缩进。这条比规格 §7 少，用户 2026-12-09 同意。

## File Structure

| 文件 | 管什么 |
| --- | --- |
| `rust/net/src/msg.rs` | `Op::TermCmd`、`FarCaller` |
| `rust/conn/src/dial.rs`、`rust/ports/src/ask.rs` | 只送一次、等多久、回应多长；`PipeErr::Unsure` |
| `rust/term/src/by.rs`、`rust/term/src/serve.rs`、`rust/term/src/serve/commands.rs` | 别的设备上的调用方 |
| `rust/service/src/term_cmd.rs` | 本机命令的分流、留痕 |
| `rust/service/src/term_cmd/far.rs`（新） | `ask`：问别的设备；`serve`：答别的设备 |
| `rust/service/src/{peer,ipc,workers,term}.rs` | 接上新指令、`term_watch` 带设备、能力表 |
| `rust/cli/src/term.rs` | 设备、目录、说法 |
| `rust/testkit/tests/term_cmds_far.rs`（新） | 两台设备走规格 §9 第 2 段的 1–3 |
| `gui/lib/hub_client.dart` | `TermBy`、`TermRow.by` |
| `gui/lib/ui/term_tree.dart`（新） | 排在上级下面、那句话怎么写，纯函数 |
| `gui/lib/ui/{main_state,session_block,local_terms,overview,sessions_tab,session_switcher}.dart` | 电脑的列表 |
| `gui/lib/phone/{home_model,home_screen,widgets,devices_page}.dart` | 手机 |

## Review Focus

1. 网络在 `open` 或 `send` 送出以后断了：B 上最多 1 个新终端、字最多 1 遍，命令说 `unsure`，退出码 3。（Task 1、5）
2. A 睡醒，手里那条直连已经死了：第一条命令照样成功，不是 `unsure`。（Task 1）
3. 屏幕加 2000 行历史超过 64 KiB：`read` 拿到全部，经中继也一样。（Task 1、5）
4. 别的设备报 B 自己的编号，或者在参数里写一个 B 上终端的编号当调用方：`end` 和 `--answer` 退出码 5。（Task 3）
5. `wait` 到一半对方断网又回来：接着等；到超时还没回来是退出码 3，不打印 `gone`。（Task 4、5）

---

### Task 1: 新指令，和“只送一次”

**Files:** Modify `rust/net/src/msg.rs`、`rust/conn/src/dial.rs`、`rust/ports/src/ask.rs`、`rust/service/src/res/fetch.rs` 和 `rust/service/src/outbox/mod.rs`（`PipeErr` 的新分支）；Test 各自的 `mod tests`

**Interfaces — Produces:**
- `msg::FarCaller { pub term: String, pub name: String, pub gone: Option<String> }`：没有设备编号（决定 2）
- `Op::TermCmd { cmd: String, caller: Option<FarCaller>, args: Value }`，线上是 `{"op":"term_cmd","cmd":"ls|find|open|send|read|end","caller"?,"args":{…}}`
- `Op::once(&self) -> bool`：`TermCmd` 的 `open`、`send`、`end` 为真，别的都为假
- `dial::MaybeSent`（错误类型，`to_string()` 是 `"unsure"`）；`PipeErr::Unsure`，`as_str()` 是 `"unsure"`
- `dial::reply_wait(op: &Op) -> Duration`：`TermCmd` 的 `open` 100 秒，其余 `TermCmd` 25 秒，别的 `REPLY_WAIT`；`reply_limit` 对 `TermCmd` 是 8 MiB（`pub const TERM_CMD_LINE: usize = 8 << 20`）

- [ ] **Step 1: 写失败的测试**
  - `msg.rs::term_cmd_wire`：上面的 JSON 来回一致；没有 `caller` 时不写这一项；`once` 对 6 个词和 `Op::ResPut` 的真假
  - `dial.rs::a_once_request_is_not_sent_again`：假设备收下请求就断开连接，另有一个能用的地址。`once` 的请求得到 `MaybeSent`，两个地址合起来只收到 1 次；同样情形下 `ls` 换路成功
  - `dial.rs::a_dead_link_is_found_before_a_once_request`：手里的直连已经关了：请求换路成功，收到 1 次
  - `dial.rs::a_term_cmd_may_take_long_and_be_long`：`reply_wait` 和 `reply_limit` 的表
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-net -p rapp-conn -p rapp-ports`
- [ ] **Step 3: 实现。** `on_held`、`on_lan` 的返回改成 `Result<Option<Sent>>`：`write_json` 开始以后失败、而 `op.once()` 时返回 `MaybeSent`；流没开成算没送。`on_channel` 里 `send_on` 失败同样处理，只有一个例外：`is_older`（对方不认识 `mux`，后面的请求它没有读）照旧走 `relayed_alone`。`exchange`、`on_mux`、`relayed` 里读回应的 `REPLY_WAIT` 换成 `reply_wait(op)`
- [ ] **Step 4: 跑，确认通过**：同上
- [ ] **Step 5: Commit** `feat(net): 设备之间的 term_cmd，会改变东西的只送一次`

### Task 2: `serve` 认别的设备上的调用方

**Files:** Modify `rust/term/src/by.rs`、`rust/term/src/serve.rs`（`OpenCmd`、`Say`、`EndOwn` 各加一项）、`rust/term/src/serve/commands.rs`；Test `rust/term/tests/serve.rs`

**Interfaces — Produces:**
- `by::Far { pub name: String, #[serde(default)] pub gone: Option<String> }`：另一台设备说的，调用方现在的名字、哪个上级已经不在
- 3 个请求加 `"far": Far?`。规则：`caller.dev == here` 时必须没有 `far`，`caller.dev != here` 时必须有；不合就当没有调用方
- `code::PARENT: &str = "parent?"`，回答是 `{"error":"parent?","term":…,"parent":"term:pty:…"}`

- [ ] **Step 1: 写失败的测试**（真的 holder，测试启动程序）
  - `a_caller_on_another_device_owns_what_it_opened`：`open_cmd` 带 `caller{dev:"d2"}` 和 `far{name:"boss"}`，新终端的 `by` 是 `{d2, 编号, "boss"}`；同一个调用方 `end_own` 成功；B 上的终端和第三台设备都是 `not own`
  - `a_far_parent_is_asked_about`：同设备、同名、不同编号 → `parent?` 和上级编号，终端还在；带 `gone` 等于这个编号 → 成功；`gone` 是别的编号 → 还是 `parent?`；名字不同 → `not own`
  - `far_and_here_do_not_mix`：两种不合规则的组合，`end_own` 和带 `answer` 的 `say` 都是 `no caller`
  - `the_ninth_far_child_is_refused`：第 9 个 `too many`；另一台设备上编号相同的调用方不受影响
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-term --test serve`
- [ ] **Step 3: 实现。** `check_own` 仍是唯一的核对点，别的设备那一支只用 `by::owns`：先 `parent_gone = false`，再 `parent_gone = (far.gone == by.term)`，只差这一项时回 `PARENT`。`opener` 数 8 个的那段两边共用；别的设备的名字取 `far.name`，不在本机的终端里找它
- [ ] **Step 4: 跑，确认通过**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-term`
- [ ] **Step 5: Commit** `feat(term): 别的设备上的终端也能是开它的那个`

### Task 3: 服务：问别的设备，答别的设备

**Files:** Create `rust/service/src/term_cmd/far.rs`；Modify `rust/service/src/{term_cmd,peer,ipc,workers,term}.rs`、`scripts/test-linux-bundle.py:133`（能力表的断言）；Test `far.rs`、`term_cmd.rs`、`workers.rs` 的 `mod tests`

**Interfaces**
- Consumes: Task 1 的 `Op::TermCmd`、`PipeErr::Unsure`；Task 2 的 `far`、`code::PARENT`
- Produces:
  - `far::ask(state: &Arc<State>, id: &str, cmd: &Value, left: impl Future<Output = ()>) -> Value`
  - `far::serve(state: &Arc<State>, s: Pipe, peer: &Peer, op: Op) -> anyhow::Result<()>`
  - IPC 的 6 个请求：`device` 可以是别的设备的编号、名字，或不在列表里的 9 位编号（`device_or_id`，改成 `pub(crate)`）。`term_open_cmd` 的 `cwd` 改成两项：`cwd`（用户写的，可空）和 `cwd_here`（命令行算好的绝对路径）；本机用后者，没有后者用 `cwd`（旧命令行）
  - 回答里 `device` 是目标设备的编号；是别的设备时另有 `device_name`
  - `term_watch {"device"?}`：别的设备的列表，一次变化一行，形状和本机的一样
  - 新代号：`old device`、`offline`、`no key`。`other device` 去掉
  - `capabilities` 在有终端时多一项 `"term_cmd": true`

- [ ] **Step 1: 写失败的测试**
  - `a_far_command_is_one_request`：6 条命令各自变成什么 `TermCmd`；`open`、`send`、`end` 之前有 1 个 `ping`；`args` 里没有 `caller`、`device`、`cwd_here`
  - `the_caller_is_looked_up_here_first`：A 的 `serve` 回 `not found` → `end` 和 `--answer` 是 `no caller`，没有问 B；`open` 照开，`caller` 为空。回 `busy` → 3 个都是 `busy`，没有问 B
  - `a_parent_is_asked_about_once`：决定 3 的 3 种结果；B 第 2 次还回 `parent?` 时是 `not own`
  - `who_asks_is_who_said_hello`：`peer.id` 为空、等于本机编号、在 `args` 里塞 `caller`、`here`、`far`：`serve` 收到的 `caller` 都是空
  - `a_far_answer_is_made_anew`：B 的回答里多出的项、不像编号的 `term`、假的 `device` 都不传给命令行；`ls` 的每一行只留 `id name st fg cwd by ps resume`
  - `an_old_device_is_told_apart`：`unknown op` 和 `bad request` → `old device`
  - `both_sides_leave_a_line_without_words`：两边各 1 行，内容照决定 8；`ping` 失败时 A 有 1 行 `offline`；`parent?` 那一次不留行；两边的留痕和服务日志里搜不到 `zqsecret`（放在 `text`、`argv`、`cwd`、`name` 里）
  - `far_is_refused_like_terminals`：没登录过的设备 `password required`；终端关掉时 `terminal sessions are off`
  - `term_cmd_capability_follows_terminal`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-service term_cmd`
- [ ] **Step 3: 实现。** 要点：
  - `serve` 走和别的终端指令一样的门（`term::allowed`），访问记录只写 `{"op":"term_cmd","cmd":…}` 和结果；`ls`、`find`、`read` 成功时不写
  - B 用 `local_watched` 问 `serve`，`left` 是对方关掉这条流。写完回应后照 `res/serve.rs` 的 `taken` 等对方收完（改成 `pub(crate)` 共用），不然经中继的长回应会丢尾巴
  - A 的 `left` 先到就放掉请求，B 因此看到流关了，没开始的不再开
  - 目录照决定 6，在 B 上算
- [ ] **Step 4: 跑，确认通过**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-service`
- [ ] **Step 5: Commit** `feat(service): rapp term 能管别的设备上的终端`

### Task 4: 命令行

**Files:** Modify `rust/cli/src/term.rs`；Test 同文件

**Interfaces — Consumes:** Task 3 的 IPC

- [ ] **Step 1: 写失败的测试**
  - `far_failures_name_the_device`：有 `device_name` 时，原因前面加 `<设备名>：`。3 个新说法一字不差：`old device` →「版本旧，不支持 rapp term，什么都没做；先在那台设备上更新 rApp」；`offline` →「连不上，什么都没做」；`no key` →「本机还没有接入，连不上别的设备」。退出码都是 3
  - `far_words_do_not_say_this_mac`：有 `device_name` 时，`failure` 的每一种结果里都没有「本机」「这台 Mac」（`no key` 除外）
  - `open_sends_both_directories`：不写 `--cwd` 时 `cwd` 为空、`cwd_here` 是当前目录；写 `--cwd x` 时 `cwd` 是 `x`，`cwd_here` 是它在本机的绝对路径
  - `wait_stays_on_its_device`：`find`、复查的 `find` 和 `term_watch` 都带着第一次找到的设备编号
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-cli term`
- [ ] **Step 3: 实现。** `wait` 里复查现在写的是 `find(&None, …)`，改成带设备。复查得到 `offline` 时照“没回应”处理：没到超时就接着等，到了就报 `offline`。`OPEN_CALL`、`CALL` 照决定 5
- [ ] **Step 4: 跑，确认通过**：同上
- [ ] **Step 5: Commit** `feat(cli): rapp term 的会话可以写别的设备`

### Task 5: 两台设备的验收测试

**Files:** Create `rust/testkit/tests/term_cmds_far.rs`；Modify `rust/testkit/tests/common/`（把 `term_cmds.rs` 的 `Rig` 和 `res.rs` 的 `knows`、`fake_device_with` 挪进去共用，原来的测试不改断言）

- [ ] **Step 1: 写测试**（真的 2 个服务、2 个 `rapp-term`、`rapp-cli`；窗口是测试自己的）
  - `open_on_another_device`：A 的终端里 `open --on B -- zsh` 打印 `<B 的编号>/<终端编号>`；B 的 `ls` 里“谁开的”是 A 的那个终端；A 上没有多出终端
  - `the_whole_round`：对它 `send 'echo ok-1'`、`wait --after` 打印 `done`、`read` 里有 `ok-1`、`end` 之后 B 的 `ls` 里没有它
  - `others_cannot_end_it`：B 上别的终端、A 上别的终端 `end` 都是退出码 5，它还在
  - `the_reopened_parent_can`：结束 A 的上级，再开一个同名的：能 `end`
  - `an_old_device_gets_no_terminal`：假设备对 `term_cmd` 回 `unknown op`：`open --name w --cwd / -- ls` 退出码 3，说明对方版本旧；假设备没有收到 `open_term`
  - `a_long_page_comes_whole`：2000 行、共 200 KiB 以上，直连和经中继各 1 次，行数和最后一行都对
  - `cut_off_after_open`：B 收到 `open` 后断开：退出码 3，说可能已经开了；B 上最多 1 个新终端
  - `wait_outlives_a_cut`：等的时候断开再连上，打印 `done`；一直断着，到 `--timeout` 退出码 3，没有打印 `gone`
- [ ] **Step 2: 跑，确认通过**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-testkit --test term_cmds_far --test term_cmds --test res`
- [ ] **Step 3: Commit** `test(testkit): 两台设备之间的 rapp term`

### Task 6: 电脑的列表

**Files:** Create `gui/lib/ui/term_tree.dart`、`gui/test/ui/term_tree_test.dart`；Modify `gui/lib/hub_client.dart`、`gui/lib/ui/{main_state,session_block,local_terms,overview,sessions_tab,session_switcher}.dart`；Test `gui/test/ui/{local_terms,overview,sessions_tab}_test.dart`、`gui/test/service_client_test.dart`

**Interfaces — Produces:**
- `class TermBy { final String dev, term, name; String get key => '$dev/$term'; }`；`TermRow.by`（`TermBy?`，3 项缺一就是 null）
- `List<({T item, int depth})> nestTerms<T>(List<T> items, {required String Function(T) keyOf, required TermBy? Function(T) byOf})`：子终端紧跟在上级后面；别的顺序不变；`depth` 最多 2；互相指着的也不丢、不死循环
- `String? byWord(TermBy? by, {required String device, required bool nested, required bool? parentLives, required String Function(String) deviceName})`
- `MainState.termByOf(String device, String term) -> TermBy?`，`MainState.parentLives(TermBy by) -> bool?`（没有那台设备的列表时是 null）
- `SessionBlock(depth: 0, by: null)`：`depth` 每级左边空 16；`by` 放进 `cardLines` 的 `others`

`byWord` 的取值：

| 情形 | 文字 |
| --- | --- |
| `by` 为空，或已经缩进在上级下面 | null |
| 上级在别的设备上 | `由 <设备名> 的 <终端名> 开的` |
| 同一台设备，`parentLives == false` | `原来由 <终端名> 开的` |
| 同一台设备，还在或不知道，不在这一列里 | `由 <终端名> 开的` |

- [ ] **Step 1: 写失败的测试**
  - `term_tree_test`：上表每一行；上级在后面、两个子终端、子终端的子终端、互相指着、上级不在列表里
  - `service_client_test`：`by` 的解析，缺项和类型不对是 null
  - `local_terms_test`、`overview_test`、`sessions_tab_test`：子终端的卡片在上级正下方，左边多 16；上级折进「还有 N 个」时不缩进、有那句话；没有 `by` 的列表和原来一样
- [ ] **Step 2: 跑，确认失败**：`cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/ui/term_tree_test.dart test/ui/local_terms_test.dart test/ui/overview_test.dart test/ui/sessions_tab_test.dart test/service_client_test.dart`
- [ ] **Step 3: 实现。** 在 `columnPlan` 和 `splitByScope` 之后、对每一段各排一次，不改 `cardMemory` 记的位置。`session_switcher` 的「最近」按时间排，不缩进，只写字
- [ ] **Step 4: 跑，确认通过**：同上
- [ ] **Step 5: Commit** `feat(gui): 命令开的终端排在开它的终端下面`

### Task 7: 手机

**Files:** Modify `gui/lib/phone/{home_model,home_screen,widgets,devices_page}.dart`；Test `gui/test/phone/{home_model,pages}_test.dart`

**Interfaces**
- Consumes: Task 6 的 `nestTerms`、`byWord`、`MainState.termByOf`、`MainState.parentLives`
- Produces: `HomeItem.by`（`String?`）、`WorkRow.by`（`String?`）、`WorkRow.depth`（`int`，默认 0）；`buildHome` 加 `required bool? Function(TermBy) parentLives`

- [ ] **Step 1: 写失败的测试**
  - `home_model_test`：「等你」的顺序和没有 `by` 时一样，子终端带着那句话；「在干活的」里子终端紧跟上级、`depth` 是 1；上级不在干活时不缩进、有那句话；只有中心服务的数据（没有 `TermRow`）时没有那句话
  - `pages_test`：设备页里子终端在上级下面，左边多 16；大字号下不溢出
- [ ] **Step 2: 跑，确认失败**：`cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/phone`
- [ ] **Step 3: 实现。** 「在干活的」先排好再截到 `_maxWorking` 个；截断把上级和子终端分开没关系，子终端总在后面
- [ ] **Step 4: 跑，确认通过**：同上
- [ ] **Step 5: Commit** `feat(phone): 手机上看得出终端是谁开的`

### Task 8: 文档、门禁、合并

**Files:** Modify `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`（加 §13「第 2 段实现时定的」，写上面的 10 条；§12 末尾的「别的设备」改成指向 §13）、`tasks/todo.md`

- [ ] **Step 1: `tasks/todo.md` 加一节**，实机检查 4 条：两台 Mac 上规格 §9 第 2 段的 1、2；对着一台没更新的设备 `open`；电脑和手机上看 §7 的 3 种样子；经中继（不在同一个局域网）走一圈。另写一条给 Windows 的集成会话：共用代码改了，`cfg(windows)` 没动
- [ ] **Step 2: 门禁**：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。已知在这台 Mac 上总是失败的只有 `bare_id_prefers_lan` 和 `forcing_moves_new_requests_off_the_lan`
- [ ] **Step 3: Commit** `docs: rapp term 第 2 段实现时定的`，再照 `CLAUDE.md` 合进本机 `main`。合进去就会触发发版，所以要等用户说可以
