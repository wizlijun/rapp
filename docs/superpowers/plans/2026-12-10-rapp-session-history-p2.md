# 会话历史第 2 段：收起和接回 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `rapp term park` 收起一个终端（进程结束、内存放掉，记录留着），`rapp term resume` 把任何结束了的终端接回原目录、原环境，能对准原对话的程序接回原对话；对不准时命令和界面都说一句「接的是这个目录最近一次对话，可能不是原来那次」。

**Architecture:** 对话的把手（`convo`）由写记录的线程从它已经收到的消息里算：钩子报上来的命令里带的对话编号，和送进程序的 `/clear`、`/rename` 这类文字；算好放进 `Shared.convo`，`keep_snapshot` 把它写进门牌。`rapp term open -- claude|opencode` 由 serve 在启动命令里加对话编号（办法 2）。收起是 holder 的新操作 `park`：程序停在空的提示符、又没有把手时先送 `/rename rapp-<编号>`（办法 3），再像「结束终端」一样结束，门牌写 `end.how = parked`。接回走现有的恢复路子（holder `--restore <编号>`），不限于能恢复的那些；预填的命令由 `resume::fill` 按「程序报的 → 编号 → 标签 → 最近一次」挑，挑了哪种由 holder 在状态里说出来。打字、出字的路上什么都不加。

**Tech Stack:** Rust（`rapp-term`、`rapp-service`、`rapp-cli`、`rapp-hub`），Flutter（恢复后的一句提示）。不加新依赖。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`：§5.2 的 `end.how = parked` 和 `convo`、§6、§7、§8 的规矩、§11 第 2 段、§12、§13。探查：`docs/superpowers/measurements/2026-12-10-rapp-session-history-p2.md`。命令的写法和退出码：`docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md` §4、§5。不做：盘点清单和收起、接回的按钮（第 3 段），agy 按名字接（R7，记进待办），Windows 上的收起和接回。

## Global Constraints

- **命令**：每条验证命令都先 `export PATH=/Users/bruce/.cargo/bin:/Users/bruce/development/flutter/bin:$PATH`；`cargo` 在 `rust/` 里跑，`flutter` 在 `gui/` 里跑；都加 `nice -n 19`，同一时间只跑 1 条，不做并行压力测试。
- 在 `.worktrees/session-history`（分支 `feat/session-park`）里做，只合进本机 `main`。**不改版本号和 `Cargo.lock`**，不加依赖。测试不碰真的 claude、codex、opencode，不碰真的数据目录和 `~/.claude`、`~/.codex`：程序都是临时目录里的假脚本。
- **不改 `cfg(windows)` 的代码。** 已知的 4 个坑，照这里的办法绕开；还绕不开就停下，在计划开头补一条说明，合并前要过 `scripts/check-windows.ps1`：
  1. 不给 `holder::End` 加变体：`run_win` 对它的 `match` 是穷尽的。收起用 `Shared.parking` 标记，结束方式照旧是 `End::Ended`。
  2. `RunOpts` 新字段加 `#[cfg(unix)]`（像 `history`）：`win_main.rs` 也构造它。
  3. `local::Status` 新字段加 `#[cfg(unix)]`（像 `resume`）：`tests/win_local.rs` 用字面量构造它。
  4. `spawn_prefill` 的签名不动（`run_win` 调它），另加一个 `run_unix` 用的。
- **§8 的规矩**：`pump_output`、`pump_keyboard`、`Shared::hear`、`Tap` 的 `put` 那几条路一行不改。对话的账在写记录的线程、`keep_snapshot` 和 `park` 操作里算。
- 确切的字：提醒「接的是这个目录最近一次对话，可能不是原来那次」；标签 `rapp-<编号>`（编号原样，新旧两种都行）；claude 的对话编号是 UUID v4（小写，`^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`）；opencode 的是 `ses_rapp` 加 32 位小写十六进制。
- `convo=` 的 5 个值：`reported`、`id`、`tag`、`latest`、`none`。门牌 `convo.how` 只有 `id`、`tag`。
- 收起的时限：贴标签前不等；送完等「输出安静 300 毫秒而且程序不是 `working`」，合起来最多 3 秒；serve 等 holder 回话最多 6 秒（`PARK_WAIT`）。
- 对话编号、标签、送的文字不进运行日志、事件和 `term-log`；`term-log` 照旧只记时间、动作、调用方、对象、结果。
- 不读各家工具自己的对话文件（规格 §3「不做」）。
- Windows：`park`、`resume` 回 `unsupported`；`open` 不加对话编号；别的行为不变。

## 计划里定下来的

读代码（`feat/session-park` 7b9ee1b8）以后定的。裁决 R1–R12 原样照办；下面是裁决没说到、要实现的人知道的。**任务 1 把它们和裁决一起回填进规格 §12。**

1. **对话编号从钩子报上来的命令里认，不从 serve 传给 holder。** `rapp term open` 的命令本来就是送进有钩子的 shell 跑的，钩子报的命令里有 `--session-id <UUID>`。人自己敲的 `claude --session-id …`、接回时预填的 `claude --resume <UUID>` 也一样认。
2. **快照和时间线先去掉对话那几个词，再过 `clean_cmd`。** UUID 和 `ses_rapp…` 都是 32 个字符以上的词，`clean_cmd` 会把整条命令当成带密钥的丢掉，接回时 `--model` 这类参数就全没了。只去掉 `resume.rs` 表里程序的对话参数，别的照旧。
3. **看不全的时候不信把手（反目标「接错了对话，而且没有任何提示」）。** 下面任何一种发生，编号和标签都作废：程序不在 `blocked` 时有直连键盘的输入（时间线的 `keys`，可能是直接敲的 `/clear`）；记录丢了条（`lost`）；记录开关关过；这个终端没有时间线。作废以后，收起时贴我们的标签；来不及贴（意外断掉、`--force`）就是 `latest`，带提醒。
4. **换对话的命令按 5 个的并集认，不分程序**：`/clear`、`/resume`、`/new`、`/sessions`、`/continue`，看文字的第一个词。多认只会多退到标签或 `latest`。
5. **用户自己的名字（R4）**：看到 `/rename <名字>` 以后，直到下一次换对话，都不送我们的标签；名字能打出来（1 到 64 个字，没有控制字符和看不见的字符，不以 `-` 开头）就当标签用，否则 `latest`。光是 `/rename` 没有名字的，也不送我们的，`latest`。
6. **什么叫「停在空的提示符」（R8）**：前台的程序在表里而且有「改名」一栏（claude、codex）；它的状态是 `idle`、`done` 或 `error`；它停下以后没人打过字（`input_ms < seq_ms`）；不在输密码（`hides_input` 为假）；claude 还要 `input_box::is_empty` 为真。codex 没有认输入框的办法，只靠「停下以后没人打过字」。
7. **「程序是哪个」**看钩子报的、正在跑的命令的第一个词；没有钩子时看前台程序名。门牌的 `convo` 只在它那个程序还是正在跑的命令、或者接回以后命令还没按回车时写。
8. **接回开着的终端报 `live`**，退出码 3。接回的窗口开在调用方的窗口旁边，和 `open` 一样。
9. **界面上的提醒放在恢复之后的提示行里**（`MainState.hint`），按 holder 实际用的办法说，不在恢复清单里预先猜。
10. **`rapp term restore` 也说那句提醒**：它和界面走同一个恢复，用了 `latest` 的列出来。

## File Structure

| 文件 | 管什么 |
| --- | --- |
| `rust/term/src/pty/resume.rs` | 表多 3 栏（`pin`、`rename`、`back`）；`pin`、`split_convo`、`tag_ok`；`fill` 按把手挑 |
| `rust/term/src/pty/saved.rs` | `Snapshot.convo`、`Convo`；`End.how` 多 `parked` |
| `rust/term/src/pty/convo.rs`（新） | `Track`：从消息里算把手。纯逻辑 |
| `rust/term/src/pty/record.rs` | `Recorder` 带一个 `Track`，出 `Act::Convo`；`Tap::sync` |
| `rust/term/src/pty/park.rs`（新） | 收起：判断、贴标签、等、结束 |
| `rust/term/src/pty/{mod,holder,local,hist,launch}.rs`、`rust/term/src/unix_main.rs` | `Shared.convo`、`parking`、`filled`；`park` 操作；`--enter`；`Line::Resume.convo` |
| `rust/term/src/serve.rs`、`serve/commands.rs` | `park_cmd`、`resume_cmd`；`open_cmd` 加编号；`restore` 回 `latest` |
| `rust/service/src/term_cmd.rs` | `term_park`、`term_resume`；`open` 的 `no_pin` |
| `rust/cli/src/{args,term,say,main}.rs` | `rapp term park`、`resume`、`open --no-pin`；提醒 |
| `rust/hub/src/terms.rs`、`gui/lib/{hub_client,ui/main_state}.dart` | 恢复后的提醒 |
| `rust/term/tests/{park,hist,serve}.rs`、`rust/term/tests/common/fake.rs`（新） | 真 holder、真 serve 的验收；假的 claude、codex 脚本 |

## Review Focus

1. **直接在 Terminal 窗口里敲的 `/clear`**（或开关关着时送的）：接回不能悄悄接到 `/clear` 之前那段。期望：把手作废，收起时改贴标签；意外断掉则 `latest` 带提醒。（任务 3 `keys_outside_a_question_void_it`、`switched_off_has_no_convo`）
2. **输入框里有没送出的草稿时收起**（claude 或 codex）：`/rename` 不能接在草稿后面发出去。期望：不贴标签，照样收起，`latest`。（任务 4 `tag_only_at_rest` 的「框不空」「打过字」两格、`park_leaves_a_draft_alone`）
3. **收起、接回、再收起同一个终端**：编号不变，第二次不再送 `/rename`（标签已经是 `rapp-<编号>`），时间线是 `open … end parked resume … end parked`。（任务 5 `park_resume_park_again`）
4. **对方是旧版本**：旧 holder 收到 `park` 回 `old window`；别的设备的旧服务回 `unknown cmd`；都什么也没做，终端还在。（任务 5、6）
5. **用户自己起的名字带空格、引号**（`/rename 修 bug 的那次`）：不被盖掉；接回命令里的引号对，shell 原样交给程序。（任务 2 `fill_goes_by_the_handle`、任务 4 `park_keeps_the_users_name`）

---

### Task 1: 探查结果和裁决回填规格；待办

**Files:** Modify `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`、`tasks/todo.md`

- [ ] **Step 1: §7.2。** 表的「状态」一栏：办法 2 写「claude、opencode 启用（2026-12-10 探查）」，办法 3 写「claude、codex 启用」。表下面加一张每个程序的表，标【探查后定的】：

| 程序（探查时的版本） | 带编号 | 按编号接 | 改名 | 按名字接 | 换对话的命令 |
| --- | --- | --- | --- | --- | --- |
| claude 2.1.341 | `--session-id <UUID>` | `--resume <UUID>` | `/rename rapp-<编号>` | `--resume rapp-<编号>`（找不到时停在选择框等人） | `/clear`、`/resume` |
| codex 0.172.0 | 无 | 无 | `/rename rapp-<编号>` | `codex resume rapp-<编号>`（找不到时报错，退出码 1） | 无 |
| opencode 2.4.5 | `-s ses_rapp<32 位十六进制>` | 同一个参数 | 不用（`-s` 不认名字） | 无 | `/new`、`/clear`、`/sessions`、`/resume`、`/continue` |
| agy 1.5.27 | 无 | 空着（要先查 `agy conversations list`，见待办） | 不用 | 无 | 无 |

- [ ] **Step 2: §7.3。** 加「P1–P5 的结果（2026-12-10，探查文件）」一段，每条 1 到 2 句：P1 过；P2 `/clear` 以后编号不指向当前对话；P3 改名、按名字接过，名字找不到停在选择框，用户原来起的名字会被盖掉；P4 codex 改名、按名字接过，没有带编号；P5 opencode 带编号过、按名字接不行，agy 只能查列表再接。再写一句：东家批的卡片常常作废，记进待办（R12）。
- [ ] **Step 3: §7.1、§7.2 正文**：`rapp term open` 加 `--no-pin`；`resume` 对开着的终端报 `live`；`rapp term restore` 也说 `latest` 的提醒。标【计划定的】。
- [ ] **Step 4: §12 从 D21 加起。** 先是裁决：D21 claude 办法 2（R1）；D22 换对话的命令作废编号（R2）；D23 claude 办法 3，找不到停在选择框，接受（R3）；D24 用户自己起的名字不盖（R4）；D25 codex 只有办法 3，找不到报错，不串接 `--last`（R5）；D26 opencode 只有办法 2（R6）；D27 agy 两栏都空（R7）；D28 贴标签的时机（R8）；D29 收起、接回走 `term_cmd`，`hist`、`show` 仍只管本机（R9）；D30 这一段界面只做 `latest` 提醒（R10）；D31 Windows 回 `unsupported`（R11）。然后是本计划「计划里定下来的」第 2 到 10 条，D32 起，标【计划定的】。
- [ ] **Step 5: §11 第 2 段**下面加一行：「探查 P1–P5 已做（2026-12-10）」。
- [ ] **Step 6: `tasks/todo.md`** 在「未经实机验证」下加一节「会话历史第 2 段：收起和接回（feat/session-park）」，列实机检查：
  1. 用 `rapp term open -- claude` 开两个同目录的 claude，各说一句暗号，各自 `rapp term park` 再 `rapp term resume --run`，各自答得出自己的暗号，第 2 行是 `convo=id`
  2. 手敲 `claude`、说暗号、`park`：屏上出现 `Session renamed to: rapp-<编号>`，`resume` 是 `convo=tag`，接回答得出暗号
  3. codex 同 2；opencode 同 1
  4. 发过 `/clear` 的 claude 收起再接回：不是 `convo=id`；直接在 Terminal 窗口里敲 `/clear` 也一样
  5. `rapp term park` 一个正在干活的：报错、退出码 3、终端还在；`--force` 收得掉
  6. 「结束终端」的和收起的都能 `resume`；重启后恢复提示里没有收起的
  7. 界面上恢复一个只能接最近一次的：提示行有那句提醒
  8. 别的设备上 `rapp term park`、`resume` 这台的终端；旧版本那台回 `unknown cmd`

  再加两条待办：**R7** agy 按名字接：收起时 `/rename rapp-<编号>`，接回前用 `agy conversations list --limit 0` 查成 ID，再 `agy --conversation=<ID>`；agy 找不到时不报错、开空对话，必须先查。**R12** 执行权限的放行卡片常作废（「终端变了，什么都没有送」）：带 `zsh -c` 的 `open` 3 次全作废、只按键的 5 次全作废，作废那一刻时间线里有一行 `in keys -`，见探查文件「顺带看到的」。
- [ ] **Step 7: 提交** `docs: 会话历史第 2 段的探查结果和裁决回填规格`

### Task 2: 表的 3 栏和对话把手

**Files:** Modify `rust/term/src/pty/resume.rs`、`rust/term/src/pty/saved.rs`；Test 两个文件的 `mod tests`

**Interfaces — Produces:**
- `saved::Convo { prog: String, how: String, value: String }`（serde，`how` 是 `id` 或 `tag`）；`Snapshot.convo: Option<Convo>`（`default`、`skip_serializing_if = "Option::is_none"`，读不出来当没有）
- `resume::Resume` 多 3 栏：`pin: Option<&'static str>`（claude `--session-id`，opencode `-s`）、`rename: Option<&'static str>`（claude、codex `/rename`）、`back: Option<Back>`；`pub(crate) enum Back { Opt { opt: &'static str, name: bool }, Sub { word: &'static str } }`：claude `Opt { opt: "--resume", name: true }`，opencode `Opt { opt: "-s", name: false }`，codex `Sub { word: "resume" }`（只认名字）
- `resume::pin(argv: &[String], hex32: &mut dyn FnMut() -> String) -> Option<(Vec<String>, saved::Convo)>`：表里有「带编号」、调用方没写这个程序的对话参数（claude `-c --continue -r --resume --session-id`，opencode `-c --continue -s --session`）、`asked` 不是 `Other`（不是子命令）时，在程序名后面插两个词
- `resume::split_convo(line: &str) -> (String, Option<saved::Convo>)`：去掉表里程序命令行中指明对话的词，剩下的原样（引号不动）。claude 的 `--resume` 值是 UUID 形状为 `id`，否则 `tag`；codex `resume <x>`（不是 `--last`）为 `tag`
- `resume::tag_ok(name: &str) -> bool`：计划定的第 5 条
- `resume::rename_of(prog: &str) -> Option<&'static str>`、`resume::starts_over(text: &str) -> bool`（计划定的第 4 条）
- `Fill` 多 `how: &'static str`；`fill` 的顺序：程序报的 → `s.convo`（`prog` 和命令的程序一样、表里的 `back` 收这种 `how`、标签 `tag_ok`）→ 表里的改写（`latest`）→ 不在表里（`none`）

- [ ] **Step 1: 写失败的测试**（`resume.rs`）
  - `table_has_the_three_columns`：claude 三栏都有；codex 没有 `pin`；opencode 没有 `rename`；agy 不在表里
  - `pin_adds_an_id_only_when_none_is_asked_for`：`hex32` 固定返回 `"0123456789abcdef0123456789abcdef"`。`["claude","--model","haiku"]` → `["claude","--session-id",U,"--model","haiku"]`，`U` 合 UUID v4 的正则，`convo == {claude,id,U}`；`["/usr/local/bin/claude"]` 也加；`["opencode","~/p"]` → `["opencode","-s","ses_rapp0123456789abcdef0123456789abcdef","~/p"]`。`None`：`codex`、`agy`、`claude -c`、`claude --resume x`、`claude --session-id x`、`claude --continue`、`claude mcp list`、`opencode -s ses_1`、`opencode run x`、`npm test`、空的
  - `split_convo_finds_the_handle`，逐行 `(输入, 剩下的, convo)`：
    - `claude --model haiku --session-id 22c8464d-35c8-454b-9bfe-739267c093a4` → `claude --model haiku`，id
    - `claude --resume rapp-1796734500T00 --model haiku` → `claude --model haiku`，tag `rapp-1796734500T00`
    - `claude --resume=840e4324-7753-4eab-b579-eace2a6fa6fb` → `claude`，id；`claude -r 'my work'` → `claude`，tag `my work`
    - `codex resume rapp-x -a on-request` → `codex -a on-request`，tag；`codex resume --last` 原样、none
    - `opencode -s ses_rapp797c67f9a2454d5687fd126c83b98e43 ~/p` → `opencode ~/p`，id
    - `npm test`、`claude -c`、`claude` 原样、none
  - `the_rest_is_kept_by_clean_cmd`：整条 `claude --model haiku --session-id <UUID>` 的 `saved::clean_cmd(..).0` 是 `None`，去掉以后是 `Some("claude --model haiku")`（钉住计划定的第 2 条为什么要做）
  - `fill_goes_by_the_handle`（`/bin/zsh`）：
    - `cmd = "claude --model haiku 'fix it'"` + id U → `claude --model haiku --resume U`，`how == "id"`
    - 同上 + tag `rapp-1796734500T00` → `claude --model haiku --resume rapp-1796734500T00`，`tag`
    - 同上 + tag `修 bug 的那次` → `claude --model haiku --resume '修 bug 的那次'`，`tag`
    - `codex -a on-request -m gpt-6-luna` + tag → `codex resume rapp-1796734500T00 -a on-request -m gpt-6-luna`，`tag`
    - `opencode ~/p` + id → `opencode ~/p -s ses_rapp…`，`id`；opencode + tag → 不用，`latest`
    - 没有把手：claude `latest`（`--continue`），codex `latest`（`resume --last`）
    - 把手是别的程序的（`convo.prog == "codex"`，命令是 claude）→ `latest`；标签 `-x`、带 `\n` 的 → `latest`
    - `npm run dev` → `none`；程序报的恢复命令仍然最先，`reported`
  - `what_starts_over`：5 个命令和 `/clear  `、`/new foo` 是；`/clearx`、`clear`、`please /clear` 不是
  - `saved.rs`：门牌带 `convo` 存了读回一样；`"convo":"x"`、`"convo":{"prog":1}` 读出来其余照旧、`convo` 是 `None`；`End { how: "parked" }` 不 `restorable`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --lib resume saved`
- [ ] **Step 3: 实现。** 生成 UUID：32 位十六进制，第 13 位换成 `4`，第 17 位换成 `8`、`9`、`a`、`b` 里按原值模 4 挑的那个，再按 8-4-4-4-12 加横线。`back` 的命令行由 `prefill` 的去提示词规则做，最后不加 `--continue` / `resume --last`，改加 `back` 的词；值用 `launch::quote`（普通字不加引号）。`Snapshot` 的字面量（`snapshot_with` 等）加 `convo`；先 `rg 'Snapshot \{' rust`，有 `cfg(windows)` 里的就停下报告
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term --lib`
- [ ] **Step 5: 提交** `feat(term): 恢复表多 3 栏，认得出对话的编号和标签`

### Task 3: 把手跟着记录走，写进门牌

**Files:** Create `rust/term/src/pty/convo.rs`、`rust/term/tests/common/fake.rs`；Modify `pty/{mod,record,holder}.rs`；Test `convo.rs`、`record.rs`、`holder.rs` 的 `mod tests`、`rust/term/tests/hist.rs`

**Interfaces — Consumes:** 任务 2 的 `split_convo`、`starts_over`、`tag_ok`、`Convo`

**Produces:**
- `convo::Now { known: Option<saved::Convo>, no_tag: bool }`（`Default`、`Clone`、`PartialEq`）
- `convo::Track`：`new(start: Option<saved::Convo>) -> Track`；`cmd(&mut self, raw: &str)`（一条命令开始跑：表里程序带把手的记下，表里程序不带的清空，别的命令清空、`no_tag` 归零）；`text(&mut self, t: &str)`（`starts_over` 清空、`no_tag` 归零；`/rename` 照计划定的第 5 条）；`keys(&mut self, state: Option<&str>)`（不是 `blocked` 就清空，之前看到过用户的名字则 `no_tag` 留真）；`blind(&mut self)`（清空，`no_tag` 不变）；`now(&self) -> Now`（编号先于标签）
- `record::Act::Convo(convo::Now)`：`Recorder` 的 `Now` 变了才出
- `Recorder::new(wants_first: bool, convo: Option<saved::Convo>)`
- `Shared.convo: Mutex<convo::Now>`（不加 cfg）；起点是接回的门牌的 `convo`，只在这个终端有时间线而且开关开着时；否则空
- `Tap::sync(&self, wait: Duration) -> impl Future<Output = ()>`：等写记录的线程把已经在队列里的消息都算完，最多 `wait`。走现在 `end` 那条不限长的通道（改成 `enum Ctl { End(End), Sync(oneshot::Sender<()>) }`）
- `tests/common/fake.rs`：`fake_bin(dir: &Path, name: &str, log: &Path) -> PathBuf` 写一个可执行的 `sh` 脚本：把自己的参数写进 `log` 的第一行，报 `idle`（OSC 7501），然后每读到一行就追加进 `log`、报 `working`、输出 `got: <那行>`、报 `done`

- [ ] **Step 1: 写 `Track` 的失败测试**（`convo.rs`）
  - `an_id_holds_until_a_new_conversation`：`cmd("claude --session-id U")` → `known` 是 id U；`text("修崩溃")` 不变；`text("/clear")` → `None`；`cmd("claude --session-id V")` → V
  - `each_that_starts_over_voids_it`：5 个命令各一遍
  - `keys_outside_a_question_void_it`：`keys(Some("done"))`、`keys(Some("idle"))`、`keys(None)` 清空；`keys(Some("blocked"))` 不动
  - `the_users_own_name`：没有编号时 `text("/rename mine")` → tag mine、`no_tag`；有编号时仍是编号、`no_tag`；`/rename`、`/rename -x` → `None`、`no_tag`；之后 `text("/clear")` → `no_tag` 假；`keys(Some("done"))` 以后 `known` 空、`no_tag` 仍真
  - `blind_forgets`、`another_command_ends_it`（`cmd("npm test")` 清空）、`a_resumed_one_is_kept`（`new(Some(id U))`，再 `cmd("claude --resume U")` 仍是 U）
- [ ] **Step 2: 写 `Recorder` 的失败测试**（`record.rs`）：`convo_follows_the_notes`：`Cmd` 带编号出 `Act::Convo`（id）；同一条再来不出；`Text("/clear")` 出空的；`lose(2)` 后下一条消息出空的；`again(..)` 出空的；`Keys` 在 `was` 是 `blocked` 时不出。`in cmd` 的文字是去掉编号以后的 `claude --model haiku`，没有「有一条命令没记」
- [ ] **Step 3: 写快照的失败测试**（`holder.rs`）：`the_snapshot_has_the_convo_only_while_its_program_runs`：`shell.running = "claude --model haiku --session-id U"`、`Shared.convo` 是 id U → `snapshot_with` 的 `cmd == Some("claude --model haiku")`、`convo` 是 U；`running` 是 `npm test` → `convo` 空；`running` 空、`pending` 有 → `convo` 照旧
- [ ] **Step 4: 写真 holder 的失败测试**（`tests/hist.rs`，有钩子的 zsh，`PATH` 前面是放假 `claude` 的目录）
  - `a_pinned_claude_is_in_the_snapshot`：在提示符送 `claude --session-id <U>` 加回车，门牌 `convo` 变成 id U；再送 `/clear`，门牌 `convo` 没了
  - `switched_off_has_no_convo`：`term.json` 里 `history: false`，同样的操作，门牌一直没有 `convo`
  - `typed_in_the_window_voids_it`：送完编号的命令、假程序报 `done` 以后，从窗口直接敲 `x`，门牌 `convo` 没了
- [ ] **Step 5: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --lib convo record holder::tests::the_snapshot`、`nice -n 19 cargo test -p rapp-term --test hist convo`
- [ ] **Step 6: 实现。** `Recorder::on`：`Text` 给 `text`（打码前的原文，只用来认命令和名字），`Cmd` 给 `cmd`，`Keys` 给 `keys(self.was 的 state)`，`lose` 大于 0 时下一次给 `blind`；`leaves_out`、`command` 先 `split_convo`。线程收到 `Act::Convo` 就写 `Shared.convo` 再 `touch()`；关掉开关的那一刻把 `Shared.convo` 清空再 `touch()`。`snapshot_with` 照计划定的第 7 条。先 `rg 'Shared \{' rust`，只有 `holder::run` 和测试构造它
- [ ] **Step 7: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term --lib`、`nice -n 19 cargo test -p rapp-term --test hist`
- [ ] **Step 8: 提交** `feat(term): 门牌记下对话的编号或标签，换了对话就作废`

### Task 4: holder 的 `park`

**Files:** Create `rust/term/src/pty/park.rs`、`rust/term/tests/park.rs`；Modify `pty/{mod,holder,local}.rs`；Test `park.rs` 的 `mod tests`、`tests/park.rs`

**Interfaces — Consumes:** 任务 2 的 `rename_of`；任务 3 的 `Shared.convo`、`Tap::sync`

**Produces:**
- `local::park(path: &Path, token: &str, by: Option<&By>, force: bool) -> Result<Value, Probe>`，等 `PARK_WAIT = 6 s`；请求 `{"op":"park","v":LOCAL_V,"by":…,"force":…}`，`Request`、`Head` 多 `force: bool`（`serde(default)`）
- holder 回：`{"ok":true}` 之后结束；`{"error":"busy","state":<状态>}`（`working`、`blocked` 且没有 `force`）；Windows 的 holder 回 `{"error":"unsupported"}`（`if cfg!(windows)`，不是 cfg 块）
- `park::Moment<'a> { prog: Option<&'a str>, state: Option<&'a str>, typed_since_stop: bool, box_empty: Option<bool>, hides: bool, now: &'a convo::Now }`；`park::tag_now(m: &Moment, key: &str) -> Option<String>`：要送的那句 `/rename rapp-<key>`，不送是 `None`（计划定的第 6 条，再加 `now.known` 空、`!now.no_tag`）
- `pub async fn park::park(shared: &Arc<Shared>, by: Option<By>, force: bool) -> Value`
- `Shared.parking: AtomicBool`（不加 cfg）；`holder` 里 `fn how_ended(end: &End, shared: &Shared, by: Option<By>) -> (&'static str, Option<By>)`：`End::Ended` 而且 `parking` 时是 `("parked", by)`，其余同 `End::told`。`finish_record`、`close_timeline` 都改用它

- [ ] **Step 1: 写 `tag_now` 的失败测试**（`park.rs`）`tag_only_at_rest`：基准（claude、`done`、没打字、框空、不输密码、没有把手）→ `Some("/rename rapp-1796734500T00")`；`idle`、`error` 也送；逐项改一样就 `None`：`working`、`blocked`、状态没有、打过字、框不空、claude 框不知道（`None`）、在输密码、有编号、有标签、`no_tag`、程序是 opencode、`npm`、没有程序。codex 框不知道（`None`）照送
- [ ] **Step 2: 写真 holder 的失败测试**（`tests/park.rs`，用 `common/pty.rs` 和 `common/fake.rs`）
  - `park_refuses_a_working_program`：`sh` 脚本 `is working; sleep 60`；`local::park(.., force=false)` 回 `busy`，`state == "working"`；holder 还答 `status`
  - `force_parks_it_anyway`：同上带 `force`、`by` 是某个终端 → 回 `ok`；2 秒内 holder 的 pid 没了；门牌 `end.how == "parked"`、`end.by` 是那个终端、`!restorable()`；时间线最后一行 `end parked`
  - `park_tags_a_codex_at_rest`：有钩子的 zsh 里跑假 `codex -a on-request`；等它报 `idle`；`park` → 日志里有一行 `/rename rapp-<编号>`；门牌 `convo == {codex, tag, rapp-<编号>}`；从发出到 holder 的 pid 没了不超过 3.5 秒
  - `park_leaves_a_draft_alone`：假 codex `idle` 以后从窗口敲 `ab`（不回车）再 `park` → 日志里没有 `/rename`；门牌没有 `convo`；照样收起
  - `park_keeps_the_users_name`：送 `/rename 修 bug 的那次`，等 `done`，再 `park` → 日志里只有用户那一句；门牌 `convo` 是 tag `修 bug 的那次`
  - `park_of_a_plain_shell`：空闲的 zsh → `ok`，没有送任何字，门牌没有 `convo`
- [ ] **Step 3: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --lib park`、`nice -n 19 cargo test -p rapp-term --test park`
- [ ] **Step 4: 实现 `park`。** 顺序：`parking` 已经是真就回 `busy`（同时收两次）；锁 `ps` 和 `shell` 取 `st_told`，`working`、`blocked` 而没有 `force` 回 `busy`；`tap.sync(500 ms)`；取 `Moment`（`box_empty` 只对 claude 用 `on_screen` 加 `input_box::is_empty` 算）；要送就照 `reply::say` 的锁法 `hear` 再 `send` 文字加回车，把 `Shared.convo.known` 设成这个标签并 `touch()`，然后等（Global Constraints 的时限，输出安静看 `shared.rev`）；回 `{"ok":true}`；`parking = true`、`end_by.set(by)`、`end.notify_one()`。`client()` 加 `"park"` 分支
- [ ] **Step 5: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term --lib`、`nice -n 19 cargo test -p rapp-term --test pty`
- [ ] **Step 6: 提交** `feat(term): holder 能收起终端，停着时先贴上 rapp-<编号> 的标签`

### Task 5: 接回，和 serve 的 `park_cmd`、`resume_cmd`

**Files:** Modify `rust/term/src/unix_main.rs`、`pty/{holder,local,hist,launch}.rs`、`serve.rs`、`serve/commands.rs`；Test `rust/term/tests/serve.rs`、`hist.rs` 和 `commands.rs` 的 `mod tests`

**Interfaces — Consumes:** 任务 2 的 `Fill.how`；任务 4 的 `local::park`

**Produces:**
- `rapp-term run --enter`：`RunOpts.enter`（`#[cfg(unix)]`）；`launch::command_file` 多一个 `enter: bool`（加 ` --enter`）；`NewTerm.enter: bool`。预填的命令后面带回车：`run_unix` 改调新的 `spawn_prefill_with(shared, text, hooked, enter)`，`spawn_prefill` 转调它、`enter = false`
- `Shared.filled: OnceLock<&'static str>`；`local::Status.filled: Option<String>`（`#[cfg(unix)]`，`default`、`skip_serializing_if`）：接回、恢复的终端预填时用的办法
- `hist::Line::Resume` 多 `convo: Option<String>`（`skip_serializing_if`），就是 `filled`
- serve 的请求（和 `EndOwn` 一样带 `here`、`caller`、`far`）：`{"op":"park_cmd","term","force"?}` → `{"ok":true,"term":<id>}`；`{"op":"resume_cmd","term","run"?}` → `{"ok":true,"term":<id>,"convo":<filled>}`；`{"op":"restore",…}` 的回答多 `"latest":[<id>…]`（没有就不带这个键）
- `code::LIVE = "live"`；`Worker::check_owner(&self, by: Option<&By>, id: &str, who: Option<Asker>) -> Result<By, Value>`，`check_own` 转调它
- `Worker::park_cmd(who, term, force) -> Value`、`Worker::resume_cmd(who, term, run) -> Value`

- [ ] **Step 1: 写 serve 的失败测试**（`tests/serve.rs`，照文件里 `end_own` 的写法带调用方，程序用 `common/fake.rs`）
  - `park_then_resume_keeps_key_dir_and_env`（§11 第 2 段第 1 条）：调用方 `open_cmd` 开一个 zsh，`cd` 到临时目录、`export VIRTUAL_ENV=<临时目录>/venv`（不真的建 venv）；`park_cmd` → `ok`；holder pid 2 秒内没了；`resume_cmd` → `term` 和原来的一样；新 holder 的 `status.cwd` 是那个目录；门牌 `venv` 和原来一样；门牌没有 `end`；时间线 `… end parked` 之后是 `resume`
  - `an_ended_one_can_be_resumed`（第 4 条）：`end_own` 结束的、敲 `exit` 退出的、被 `kill -HUP` 的，各 `resume_cmd` 一次都 `ok`
  - `park_while_working_is_busy_and_the_terminal_stays`（第 5 条）：假程序报 `working` → `park_cmd` 回 `{"error":"busy","term":…}`；`told` 里它还在；带 `force` 才 `ok`
  - `resume_says_which_way`：门牌带 claude 的编号 → `convo == "id"`，屏上预填的那行有 `--resume <U>`；同一份门牌去掉 `convo` → `"latest"`，预填 `claude --continue`；`npm run dev` → `"none"`
  - `resume_run_presses_enter`：带 `run`，假程序的日志 2 秒内出现（命令跑起来了）；不带 `run` 时 2 秒内没有
  - `resume_refuses`：开着的 → `live`；没有的编号 → `not found`；别的终端开的 → `not own`；人开的（`by` 空）→ `not own`；没有调用方 → `no caller`；按名字有两份结束了的 → `ambiguous` 带两个编号
  - `park_resume_park_again`：假 codex 收起（贴标签）、接回（`convo == "tag"`，预填 `codex resume rapp-<编号> -a on-request`，带 `run`）、再收起 → 第二次日志里没有新的 `/rename`；编号始终一个；时间线只有一个 `open`、一个 `resume`、两个 `end parked`
  - `restore_tells_which_took_the_latest`：两份能恢复的门牌，一份 claude 带编号、一份 claude 不带；`restore` 的回答 `latest` 只有后一个的 id
  - `an_old_holder_cannot_park`：holder 回 `unsupported` 时 `park_cmd` 回 `old window`（照 `commands.rs` 测试里假 holder 的写法）
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --test serve park resume restore_tells`
- [ ] **Step 3: 实现。** `resume_cmd`：`if cfg!(windows)` 回 `unsupported`；找记录照 `find_record` 的路子（`key::named` 先，按名字时找结束了的），开着的回 `live`；`check_owner(snap.by)`；app 和 tty 照 `open_for` 取调用方的；拿 `opening` 锁、登记 `restoring`，`start_named(.., restore = Some(key), NewTerm { enter: run, background: true, .. })`；回 `filled`。`park_cmd`：`resolve`、`check_own`、`local::park(.., Some(&who), force)`，`busy` 原样回，`unsupported` 换成 `old window`，成功后 `sweep_later()`。holder 接回的时候：`Shared.filled` 设成 `fill.how`（没有预填是 `none`），`start` 那一行的 `convo` 也是它
- [ ] **Step 4: 跑，通过**；再跑 `nice -n 19 cargo test -p rapp-term` 全部
- [ ] **Step 5: 提交** `feat(term): 结束了的终端都能接回，说出接的是哪次对话`

### Task 6: `open` 带编号；服务和命令行

**Files:** Modify `rust/term/src/serve.rs`、`serve/commands.rs`、`rust/service/src/term_cmd.rs`、`rust/cli/src/{args,term,say,main}.rs`；Test `rust/term/tests/serve.rs`、各自的 `mod tests`

**Interfaces — Consumes:** 任务 2 的 `pin`；任务 5 的 `park_cmd`、`resume_cmd`、`latest`、`code::LIVE`

**Produces:**
- `Req::OpenCmd` 多 `no_pin: bool`（`serde(default)`）；`open_for` 在引号之前 `resume::pin(argv, …)`，`no_pin` 或 `cfg!(windows)` 时不加；十六进制用两个 `local::random16()` 拼
- 服务：`VERBS` 加 `Verb { ipc: "term_park", word: "park", op: "park_cmd", fields: &["term","force"], acts: true, told: &["term"] }`、`Verb { ipc: "term_resume", word: "resume", op: "resume_cmd", fields: &["term","run"], acts: true, told: &["term","convo"] }`；`open` 的 `fields` 加 `"no_pin"`；`traced` 加 `park`、`resume`；`resume` 的 `wait()` 用 `OPEN_WAIT`；`KNOWN` 加 `code::LIVE`
- 命令行：`What::Park { at: Session, force: bool }`、`What::Resume { at: Session, run: bool }`；`What::Open` 多 `no_pin: bool`；`VERBS` 加 `park`、`resume`；`say::restored` 在有 `latest` 时多一行

- [ ] **Step 1: 写端到端的失败测试**（`tests/serve.rs`）`two_in_one_dir_each_get_their_own`（§11 第 2 段第 2 条）：serve 的 `PATH` 前面是放假 `claude`、假 `codex` 的目录。同一个目录里 `open_cmd -- claude` 两次：两份日志第一行的 `--session-id` 不同、各合 UUID 的正则；各 `park_cmd`、`resume_cmd`：`convo == "id"`，各自屏上预填的是自己的 `--resume <自己的 UUID>`。同一个目录里 `open_cmd -- codex -a on-request` 两次、各等 `idle`、各 `park_cmd`、`resume_cmd`：`convo == "tag"`，各自预填 `codex resume rapp-<自己的编号> -a on-request`。再一个 `open_cmd` 带 `no_pin`：日志里没有 `--session-id`，收起时贴了标签
- [ ] **Step 2: 写服务的失败测试**（`term_cmd.rs`）：`term_park`、`term_resume` 发给 serve 的是 `park_cmd`、`resume_cmd`，带调用方和各自的字段；各在 `term-log` 留一行（动作 `park`、`resume`，结果），行里没有 `convo` 的值；给别的设备的照 `term_end` 的路子转过去；对方服务旧、回 `unknown cmd` 时原样回，什么都没做；`term_open_cmd` 带上 `no_pin`
- [ ] **Step 3: 写命令行的失败测试**（`cli/src/term.rs`、`say.rs`、`args.rs`）
  - 解析：`park w` → `Park { at: here("w"), force: false }`；`park mini/w --force --json`；`resume w --run`；`open --no-pin -- claude`；`park` 不写会话报「要写会话」；`resume w --force` 报不认识的选项
  - 输出：`park` 打印 `<设备>/<编号>` 一行；`resume` 两行 `<设备>/<编号>`、`convo=id`；`convo=latest` 时标准错误输出多一行「接的是这个目录最近一次对话，可能不是原来那次」，退出码 0；`--json` 是一个对象 `{ok,device,term,convo}`
  - 退出码和原因：`park` 的 `busy` 是 3，那一行「程序还在干活或在等确认，没有收起；等它停下（rapp term wait）再收，或者加 --force」；`live` 是 3，「这个终端还开着，不用接回」；`resume` 的 `not found`「没有这个终端的记录；结束了的用 rapp term hist 看」；`not own`、`no caller` 是 5，句子里写「收起、接回、结束和答复」；`unsupported` 对 `park`、`resume` 是「这个系统上还不能收起和接回终端」
  - `USAGE` 有 `\nrapp term park `、`\nrapp term resume `，`open` 那行有 `[--no-pin]`
  - `say::restored`：`{"ok":true,"ids":[a,b],"latest":[b]}` → 「已恢复 2 个终端」，下一行「其中 1 个接的是这个目录最近一次对话，可能不是原来那次：<b 的编号>」
- [ ] **Step 4: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --test serve two_in_one_dir`、`nice -n 19 cargo test -p rapp-service term_cmd`、`nice -n 19 cargo test -p rapp-cli term say args`
- [ ] **Step 5: 实现。** `USAGE`：`rapp term park <会话> [--force]           收起：结束进程，记录留着，以后能接回`、`rapp term resume <会话> [--run]          接回收起或结束了的终端，原目录、原对话`
- [ ] **Step 6: 跑，通过。提交** `feat(cli): rapp term park 和 resume`

### Task 7: 界面上恢复以后说那句提醒

**Files:** Modify `rust/hub/src/terms.rs`、`gui/lib/hub_client.dart`、`gui/lib/ui/main_state.dart`；Test `rust/hub/src/terms.rs` 的 `mod tests`、`gui/test/ui/term_restore_test.dart`

**Interfaces — Consumes:** 任务 5 的 `restore` 回答里的 `latest`

**Produces:**
- hub：`terms_restored` 事件在回答有 `latest` 数组时带上 `"latest"`（`event` 和 `stopped` 两处）；没有就不带这个键
- `class RestoredTerms { final List<String> ids, latest; }`；`HubClient.restoreTerms` 改回 `Future<RestoredTerms>`；`RestoreStopped` 多 `latest`
- `MainState.restoreSaved` 的 `hint`：`latest` 空时照旧「已恢复 N 个终端」；N 是 1 而且那个用了 `latest` 时「已恢复 1 个终端；接的是这个目录最近一次对话，可能不是原来那次」；其余「已恢复 N 个终端；其中 M 个接的是这个目录最近一次对话，可能不是原来那次」

- [ ] **Step 1: 写失败的测试**
  - `terms.rs`：回答 `{"ids":["term:pty:a","term:pty:b"],"latest":["term:pty:b"]}` → 事件里 `latest == ["term:pty:b"]`；没有 `latest` 的回答，事件和现在一模一样（原来的两个测试不改）；中途停下的也带 `latest`
  - `term_restore_test.dart`：假 hub 回两种，`hint` 是上面 3 种句子；中途停下（`RestoreStopped`）时 `hint` 照旧是 `newTermWords` 的
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-hub terms`、`nice -n 19 flutter test test/ui/term_restore_test.dart`
- [ ] **Step 3: 实现**；`rg 'restoreTerms' gui` 把调用的地方和假 hub 都改了
- [ ] **Step 4: 跑，通过**；`nice -n 19 flutter analyze` 干净
- [ ] **Step 5: 提交** `feat(gui): 恢复的终端只能接最近一次对话时说一声`

### Task 8: 收尾：README、性能、全部门禁、合并

**Files:** Modify `README.md`、`README.zh-CN.md`、规格、`tasks/todo.md`

- [ ] **Step 1: README** 在 `rapp term` 那一节加 2 条，照 `CLAUDE.md`「写给用户看的文字」：先说用户得到什么（不用的终端可以收起，内存放掉，以后接回原来的目录和对话），再说 `rapp term park`、`rapp term resume`；一句说明有时只能接这个目录最近一次对话，那时会提醒
- [ ] **Step 2: 核对热路径。** `git diff main -- rust/term/src/pty/holder.rs rust/term/src/pty/mod.rs rust/term/src/pty/view.rs rust/term/src/pty/reply.rs` 里，`pump_output`、`pump_keyboard`、`pump_input`、`Shared::hear`、`Shared::note_input`、`Tap::put` 和 `view.rs` 的输入一行没变；变了就回到那个任务改
- [ ] **Step 3: 重跑 F3 和 F1**（写记录的线程每条消息多算了对话的账）：`nice -n 19 cargo test --release -p rapp-term --test perf -- --ignored --nocapture --test-threads 1 f3_f5_states`，再 `… f1_output`。过线照规格 §8.2（F3：出字慢不超过 2%、回显 99 分位多不超过 1 毫秒、10 秒最多 10 条 `stop`；F5 多不超过 2 MB）。「关对关」超过一半的线就是机器太吵，这一轮作废、等机器闲了重跑。结果写进规格 §8.2 的实测下面一行；没过不合并
- [ ] **Step 4: 全部门禁，一条一条跑**：`nice -n 19 cargo test --workspace --no-fail-fast`、`nice -n 19 cargo clippy --workspace --all-targets -- -D warnings`、`nice -n 19 flutter analyze`、`nice -n 19 flutter test`。`bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan` 和两个 LAN 测试在这台 Mac 上本来就失败，单独重跑确认和本分支无关
- [ ] **Step 5: Windows**：`git diff main --stat` 里没有 `win_*.rs`、`host-windows`、`svc-windows`，`git diff main | grep -n 'cfg(windows)'` 的每一处都不在改动的行里。有就停下，合并前要过 `scripts/check-windows.ps1`
- [ ] **Step 6: 用 superpowers:requesting-code-review 审整个分支**，Review Focus 5 条逐条看
- [ ] **Step 7: 规格**：实现中改了什么，补进 §12（接着 D 号），标【实现时定的】
- [ ] **Step 8:** `git merge main` 解决冲突，再在本机 `main` 上 `git merge --no-ff feat/session-park`，提交信息 `merge: 终端能收起再接回，接回时对准原来的对话（feat/session-park）`。不推送、不改版本号
