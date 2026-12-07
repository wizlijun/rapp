# rapp term 6 条命令，第 1 段：本机 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在一台机器上，Host 用 `rapp term ls / open / send / read / wait / end` 走完一圈：开终端、发指令、等它停下、读屏幕、收回终端。

**Architecture:** 命令 → 本机服务的 IPC → `rapp-term serve` → 管终端的程序（holder）。holder 多报两样（`by` 和给命令用的状态 `st`），多收两个请求（`say`、`read`）。认名字、核对“是不是自己开的”、数 8 个，都在 `serve` 里；留痕在服务里；命令行只管参数、文字和退出码。

**Tech Stack:** Rust（`rapp-term`、`rapp-service`、`rapp-cli`、`rapp-testkit`），AppleScript。不加新依赖。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`，只做 §9 的第 1 段。

## Global Constraints

- 终端里显示的内容、送进去的文字、启动命令，都不写进日志、事件和留痕。错误里也不带。
- 命令不直接连终端的套接字，不读终端的令牌。测试和调试时也不打印 `ipc.token`、`pty.token`。
- 一次最多送 3000 字节（`pty::reply::MAX_TEXT`）。超过就报错，不截断。
- 退出码：0 做成了；1 找不到、有歧义、已经没了；2 用法不对或文字超过 3000 字节；3 对方拒绝或连不上；4 目标停在确认框而没有带 `--answer`；5 不是调用方开的，或不知道调用方是谁。
- 出错时标准错误输出写 1 行中文原因。带 `--json` 时标准输出另有 `{"ok":false,"error":"<代号>","message":"<原因>"}`。
- 不带调用方身份的旧请求（GUI、手机、`host` 组件：`open`、`open_named`、`reply`、`end`）行为一点不变。新请求只给本机服务用，`service/src/term.rs` 的 `request()` 不转发它们。
- **不改 `cfg(windows)` 里的代码**，包括 `win_main.rs`、`local_win.rs`、`tests/win_*.rs` 和 `serve.rs` 里 `cfg(windows)` 的 `start`。所以 `Status` 的新字段是 `#[cfg(unix)]` 加读取函数（照 `prompt` 的做法），`RunOpts` 不加字段。
- 不改版本号和 `Cargo.lock`。
- 共用的机器：测试用 `nice -n 19`，同时最多跑 1 个 cargo，不做并行压力测试，偶发失败最多重跑 3 次。`cargo` 在 `~/.cargo/bin`。
- 测试不碰真的 Terminal、Ghostty，也不碰 `~/rapp`。只用临时目录和测试自己的启动程序（`--launch-with`）。

## 计划里定下来的

1. **不带到前台（规格 §11 要求写明）。** 2026-12-08 在 macOS 27.0.1 上实测：

   | app | 做法 | 结果 |
   | --- | --- | --- |
   | Terminal | 标签页：⌘T 对应的菜单项 | **做不到。** 在后台按菜单项，Terminal 也会自己跳到前台 |
   | Terminal | `open -g -a Terminal <文件>` | 也会跳到前台 |
   | Terminal | `do script` 开新窗口 | 前台不变。**用这个**：命令开的终端在 Terminal 里是单独的窗口，不是标签页 |
   | Ghostty 1.4.0 | `new tab` / `new window`，不 `focus`、不 `activate` | 前台不变。开在调用方那个窗口里，是标签页 |
   | iTerm | `open -g -a iTerm <文件>` | 这台没装，没有验证 |

   U7 的两半在 Terminal 上不能同时满足，取“不抢前台”，因为验收第 1 条查的是它。
2. **用哪个 app。** 调用方所在的 app（它的 `term_program`）；没有调用方或那个 app 现在不能用，就用第一个可用的。
3. **普通 shell 也有状态。** 验收第 3 条要求 `echo ok-1` 之后 `wait` 打印 `done`，而 shell 自己不报程序状态。所以给命令用的状态 `St {state, seq}` 这样来：程序报的状态（`ps`）和 rApp 的 shell 钩子，按输出里的先后，谁最后报就用谁的；程序停在 `blocked` 时总用程序的。钩子的状态是：第一个提示符 `idle`，命令在跑 `working`，回到提示符 `done`。（程序退出后它的 `done` 还留着，只看程序的话，下一条命令还在跑就显示 `done`。）两样都没有才是 `unknown` / `-`。界面看到的 `ps` 不变，只改一处：答完马上又问一个样子相同的确认框、两次落在同一次读取里时，`ps.seq` 也加 1（原来不加，对新确认框的答复会被当成“有人打过字”拒掉）。
   `seq` = 程序状态变过的次数 + 钩子报过的次数，只增不减。它和 `ps.seq` 不是同一个数。
4. **`send` 打印的是送出那一刻的状态号**，在 holder 的锁里取。送完再去读就晚了：`echo` 可能已经跑完，`wait --after` 会永远等下去。
5. **没有带 `--answer` 时由 holder 在锁里再查一次 `blocked`。** 只靠 `serve` 先看一眼，中间有空档。
6. **`typed`（状态开始后有人打过字）只管答复。** 平常的送话只看状态号，不然连送两次，第 2 次总被拒。
7. **旧版本开的、还开着的终端**（不认识 `say`）：有程序状态时，用旧的 `reply` 带 `seq` 送（旧 holder 会核对）；没有状态时拒绝。`read` 一律拒绝。提示“这个终端是旧版本开的，重开后再用”。
8. **名字的歧义。** 名字要完全相同才算对上。因重名改成 `w-2` 的终端由 holder 记着原来要的名字（`base`，在 `Meta`、快照和 `Status` 里；改名就清掉），只用来判断歧义：有 `w` 也有 `base` 是 `w` 的，`w` 就是 `ambiguous`；没有 `w`，只剩 `w-2`，是 `not found`。这样验收第 2 条（开了 `w` 和 `w-2` 后用 `w` 报歧义）成立，`fix` 结束后给它的话也不会送到人起名的 `fix-88`。（原来按 `w-` 加整数的样子认，终审时改掉。）编号永远没有歧义。
9. **`-- zsh` 这样只写一个已安装的 shell 时**，直接拿它当终端的 shell，不在 shell 里再套一层（套的那层没有钩子，`wait` 就永远是 `working`）。
10. **启动命令**由 `serve` 在新终端第一次停在空提示符时送进去（`when: prompt`），最多等 20 秒。等不到就结束这个新终端并报错：不留下一个空的 shell。命令不写进启动文件。
11. **灰色建议字。** 实测 Claude Code 用 SGR 2 画，光标正停在它的第一个字上。规则：光标所在行，从光标那一格起，去掉暗色字。暗色 = `Flags::DIM`，或前景是 8 号色（zsh、fish 的自动建议用它）。
12. **Windows。** `ls`、`send`、`read`、`wait` 走共用代码，能用；`open` 回 `unsupported`，`end` 和 `--answer` 因为没有 `by` 回退出码 5。补上它要改 `cfg(windows)` 的代码并在 Windows 机器上过门禁，记进 `tasks/todo.md`。
13. `<设备>/` 这一段认得本机的编号和名字；写了别的设备就报错（退出码 3，“这一版只能管本机的终端”）。

## File Structure

| 文件 | 管什么 |
| --- | --- |
| `rust/term/src/by.rs`（新） | `By`、`Caller`、核对函数 `owns` |
| `rust/term/src/pty/st.rs`（新） | `St` 和它怎么算 |
| `rust/term/src/pty/{mod,shell,saved,local,holder}.rs`、`rust/term/src/list.rs` | 带上 `by` 和 `st`；holder 认 `say`、`read` |
| `rust/term/src/pty/{reply,grid}.rs` | `say` 的核对和发送；取一页屏幕 |
| `rust/term/src/pty/{launch,consent}.rs` | 后台开窗口 |
| `rust/term/src/serve/commands.rs`（新，`serve.rs` 里 `mod commands;`） | `impl Worker`：认终端、开、说、读、收 |
| `rust/service/src/term_cmd.rs`（新） | IPC 的 6 个请求、补上调用方的设备编号、留痕 |
| `rust/cli/src/{session,term}.rs`（新） | `<会话>` 的解析；6 条命令 |
| `rust/testkit/tests/term_cmds.rs`（新） | 真的 `rapp-term` + 服务 + 命令行，走规格 §9 |

## Review Focus

1. `send` 之后命令几毫秒就跑完（`echo`）：`wait --after` 仍然返回 `done`，不会一直等。（Task 2、6）
2. 机器忙，某个终端 500 毫秒没应答：命令说“忙，等一会再试”，不说“没有这个终端”；`wait` 不打印 `gone`；`end` 不因为查不到上级就当上级已经不在。（Task 4、6）
3. 启动命令的参数里有空格、引号、`$`、反斜杠、中文：程序收到的参数和写的一模一样。（Task 4）
4. 在 tmux 里或终端关掉以后还在跑的程序里用命令（`RAPP_TERM` 指的终端已经没了）：`end` 退出码 5，`open` 照开、“谁开的”为空。（Task 4）
5. 用户按 Ctrl-C 打断正在等的 `open`：还没轮到就不开窗口。（Task 4）

---

### Task 1: holder 记着谁开的，并给命令一个状态

**Files:**
- Create: `rust/term/src/by.rs`, `rust/term/src/pty/st.rs`
- Modify: `rust/term/src/lib.rs`, `rust/term/src/list.rs`, `rust/term/src/pty/{mod,shell,saved,local,holder,launch}.rs`, `rust/term/src/serve.rs`（`status_rows`、测试里的字面量）
- Test: 各文件的 `mod tests`，`rust/term/tests/pty.rs`

**Interfaces — Produces:**
- `by::By { pub dev: String, pub term: String, pub name: String }`（serde；`term` 是完整的 `term:pty:<key>`）
- `by::Caller { pub dev: String, pub term: String }`（serde）
- `by::owns(by: Option<&By>, caller: &Caller, caller_name: Option<&str>, parent_gone: bool) -> bool`
- `by::ENV: &str = "RAPP_TERM_BY"`
- `st::St { pub state: String, pub seq: u64 }`（serde）；`Shared::st(&self) -> Option<St>`；`Shared::st_with(&self, ps: &Option<Ps>, line: &ShellState) -> Option<St>`（给已经拿着两把锁的人用）
- `Status::by(&self) -> Option<&By>`，`Status::st(&self) -> Option<St>`：字段是 `#[cfg(unix)]`；`st()` 在没有字段时退回 `ps` 的 `state` 和 `seq`
- `Status::new_holder(&self) -> bool`：字段 `st` 那一组在不在（旧 holder 没有）。为此 `Status` 另带 `#[cfg(unix)] say: bool`；非 unix 返回 true
- `Snapshot.by: Option<By>`，`TermRow.by: Option<By>`，`TermRow.st: Option<St>`（都是空就不写）
- `launch::command_file(…, by: Option<&By>)`：有 `by` 时在 `exec` 前多一行 `export RAPP_TERM_BY='<json>'`

- [ ] **Step 1: 写失败的测试**
  - `by.rs::owns_rules`：`by` 为空 → false；设备和编号都相同 → true；编号相同设备不同 → false；上级还在、名字相同 → false；上级不在、同设备、名字相同 → true；上级不在、名字不同 / 设备不同 / `caller_name` 是 None → false
  - `st.rs::the_program_goes_before_the_shell`：钩子在跑（`working`）、程序报 `blocked` → `blocked`
  - `st.rs::a_hooked_shell_has_a_state`：没有标记 → None；第一个自己的标记 → `("idle",1)`；`Report::Run` → `("working",2)`；再一个标记 → `("done",3)`；别人的标记（`own=false`）不加
  - `st.rs::seq_never_goes_back`：程序报 `working`、`done`，然后状态被清掉，钩子又标一次；每一步 `seq` 都比上一步大
  - `st.rs::an_unhooked_shell_has_none`
  - `st.rs::bash_without_runs_is_working_while_another_program_is_in_front`：`norun`、前台不是自己的 shell → `working`
  - `local.rs::a_status_by_and_st_are_optional`：旧的 JSON 读得进，`by()` 是 None，`new_holder()` 是 false；新的写出来再读回来相等
  - `saved.rs::by_is_kept`；`launch.rs::command_file_with_by`（名字里有单引号）；`command_file` 没有 `by` 时和原来一字不差
  - `tests/pty.rs::by_comes_from_the_environment_and_stays_out_of_the_program`：带 `RAPP_TERM_BY` 起 `rapp-term run`，状态里有 `by`，程序的环境里没有这个变量；`tests/pty.rs::a_restored_terminal_keeps_by`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-term`，编不过或断言失败
- [ ] **Step 3: 实现。** `ShellState` 加 `turns: u64`，`Report::Run` 和自己的标记各加 1。`Shared` 加 `ps_seq: AtomicU64`，在 `set_ps` 里更新：`Some(n)` 记 `n.seq`；从有到无记旧的 +1。`seq = ps_seq + turns`。锁的顺序和 `reply::apply` 一样：先 `ps` 后 `shell`。`Meta` 加 `by: Option<By>`：恢复时取快照的，否则读环境变量；读不懂就当没有。`run_unix` 里 `env_remove(by::ENV)`
- [ ] **Step 4: 跑，确认通过**：同上，全部通过
- [ ] **Step 5: Commit** `feat(term): 终端记着是谁开的，并给命令一个状态`

### Task 2: holder 收 `say` 和 `read`

**Files:** Modify `rust/term/src/pty/{reply,grid,local,holder}.rs`；Test 各自的 `mod tests` 和 `rust/term/tests/reply.rs`

**Interfaces**
- Consumes: Task 1 的 `St`、`Shared::st_with`
- Produces:
  - `reply::Say { seq: Option<u64>, answer: bool, text: Option<String>, enter: bool, keys: Vec<String> }`
  - `reply::say(shared: &Shared, s: &Say) -> Result<Option<u64>, Value>`：成功回送出那一刻的 `seq`
  - `grid::Page { cols: u16, rows: u16, cx: u16, cy: u16, text: String, cut: String }`，`Emu::page(&self, lines: u32) -> Page`
  - `local::say(path, token, &Value) -> Result<Value, Probe>`，`local::read(path, token, lines: u32) -> Result<Value, Probe>`（等 5 秒，一行最多 8 MiB）
  - holder 的回答：`say` → `{"ok":true,"seq":N|null}` 或 `{"error":…}`；`read` → `{"ok":true,"st":St|null,"cols","rows","cx","cy","text","cut"}`

- [ ] **Step 1: 写失败的测试**
  - `reply.rs`：`say_refuses_a_question_without_answer`（`blocked` → `{"error":"asking"}`，没有字节送出，哪怕 `seq` 对）；`say_with_a_stale_seq_is_changed`；`say_without_a_status_needs_none`（送的人看到“没有状态”，现在有了 → `changed`）；`say_twice_in_one_state_goes`（平常的送话不管 `typed`）；`an_answer_goes_once`（同一个 `seq` 第 2 次 → `typed`）；`say_tells_the_seq_of_the_moment`；`say_over_3000_bytes_sends_nothing`；`an_unknown_key_sends_nothing`
  - `grid.rs`：`a_page_drops_trailing_blank_lines`；`a_page_has_history_before_it`（`lines=2` 多出屏幕上方的 2 行，不够就有多少给多少）；`dim_text_from_the_cursor_on_is_cut`：喂 `❯ \x1b[2mTry "x"\x1b[22m` 并把光标放回第 3 列，`text` 那一行是 `❯`，`cut` 是 `Try "x"`；`dim_text_elsewhere_stays`（别的行、光标前面、光标后面的亮字）；`bright_black_counts_as_dim`；`wide_characters_are_not_doubled`
  - `tests/reply.rs`：真的 `rapp-term run` 收 `read` 前后，`viewers` 是 0、行列数不变
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现。** `apply` 里拼字节的那段提成 `bytes(text, enter, keys, modes)`，两边共用；`apply` 的行为不变。`say` 的顺序：长度和键 → 锁 `ps`、`shell` → 不是答复而 `blocked` 回 `asking` → `seq` 和现在的不同回 `changed` → 是答复而打过字回 `typed` → 送
- [ ] **Step 4: 跑，确认通过**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-term`
- [ ] **Step 5: Commit** `feat(term): 不打开画面也能读一屏；送话先核对状态，确认框要明说`

### Task 3: 在后台开窗口

**Files:** Modify `rust/term/src/pty/{launch,consent}.rs`、`rust/term/src/serve.rs`（unix 的 `start_named`、`wait_for`）

**Interfaces — Produces:**
- `launch::How { Front, Background }`；`launch::open(app, file, launch_with, source_tty, rapp_ttys, how: How)`
- `launch::TERMINAL_DENIED: &str = "rApp may not control Terminal on that Mac: allow it in System Settings › Privacy & Security › Automation"`
- `consent::terminal_open() -> Open`（和 `ghostty_open` 同一份实现，换 bundle；只问 Terminal，不问 System Events）
- `serve.rs`：`#[cfg(unix)] #[derive(Default)] struct NewTerm<'a> { name: Option<&'a str>, by: Option<&'a By>, background: bool }`，`start_named(app, shell, cwd, restore, tty, new: NewTerm)`

- [ ] **Step 1: 写失败的测试**
  - `launch.rs::background_scripts_never_come_to_the_front`：两个后台脚本里没有 `activate`、`focus`、`keystroke`、`set index`、`System Events`
  - `launch.rs::a_test_launcher_is_told_the_background`：`Background` 时启动程序的环境有 `RAPP_LAUNCH_BACKGROUND=1`，`Front` 时没有；参数和原来一样
  - `launch.rs::front_scripts_are_unchanged`：`TERMINAL_TAB`、`GHOSTTY_OPEN` 里仍有 `activate`
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现。** Terminal 的脚本只有一句 `tell application "Terminal" to do script (" exec /bin/sh " & quoted form of f)`，跑完回 `window`；被打断算 `CutOff`，失败就是失败，**不退回 `open -a`**。Ghostty 的后台脚本和 `GHOSTTY_OPEN` 同样找窗口，没有 `focus` 和 `activate`。iTerm 用 `open -g -a iTerm`。Linux 不变。`wait_for` 把 `TERMINAL_DENIED` 原样传出去
- [ ] **Step 4: 跑，确认通过**；再用 `osacompile -o /dev/null -e <脚本>` 查两个脚本能编译（只编译，不运行）
- [ ] **Step 5: Commit** `feat(term): 可以在后台开终端，不把终端 app 带到前台`

### Task 4: `serve` 的命令请求

**Files:** Create `rust/term/src/serve/commands.rs`；Modify `rust/term/src/serve.rs`（`Req` 的 6 个新分支、`mod commands;`）；Test `commands.rs` 的 `mod tests`、`rust/term/tests/serve.rs`

**Interfaces**
- Consumes: Task 1–3 的全部
- Produces：6 个只给本机服务的请求。出错都是 `{"error":"<代号>"}`，认出了终端时另带 `"term":"term:pty:…"`

| 请求 | 成功的回答 |
| --- | --- |
| `{"op":"told"}` | `{"ok":true,"busy":bool,"terms":[{id,name,st?,fg?,cwd?,by?}]}` |
| `{"op":"find","term":"<编号或名字>"}` | `{"ok":true,"term":id,"name":…,"st":St\|null}` |
| `{"op":"open_cmd","here":"<本机编号>","caller":Caller?,"name"?,"cwd","argv":[…]}` | `{"ok":true,"term":id,"name":…}` |
| `{"op":"say","here","caller"?,"term","text","enter","keys","answer":N?}` | `{"ok":true,"term":id,"seq":N\|null}` |
| `{"op":"read","term","lines":N}` | `{"ok":true,"term":id, 其余同 Task 2 的 read}` |
| `{"op":"end_own","here","caller"?,"term"}` | `{"ok":true,"term":id}` |

代号（`pub mod code`，后面两个任务引用）：`not found`、`ambiguous`（另带 `ids`）、`busy`、`old window`、`asking`、`changed`、`typed`、`too long`、`unknown key`、`empty`、`no caller`、`not own`、`too many`、`invalid name`、`no such directory`、`no prompt`、`invalid command`、`unsupported`。开窗口的其他错误原样传出。

- `commands::quote_words(argv: &[String], fish: bool) -> Option<String>`：`[A-Za-z0-9_@%+:,./-]` 加不在词首的 `=` 组成的词不加引号（别名照样生效），其余用单引号；fish 里反斜杠写两个；空词写 `''`；有换行以外的控制字符时返回 None，`open_cmd` 回 `invalid command`；拼好后超过 3000 字节回 `too long`。两样都在开窗口之前查

- [ ] **Step 1: 写失败的测试**
  - 单元：`quoted_words_come_back`（对空格、`'`、`"`、`$x`、`\\`、`*`、`=ls`、`~`、中文、空串、换行，用 `/bin/sh -c 'printf "%s\0" "$@"'` 的办法跑一遍，收到的和写的相同）
  - `tests/serve.rs`，用真的 holder 和测试启动程序：
    - `a_name_is_never_another_terminals`：见决定 8；恢复后、改名后也查
    - `open_cmd_tells_the_new_terminals_own_id`：已有 `w` 时再开 `w`，两个编号不同，新的叫 `w-2`；`find w` 回 `ambiguous` 和 2 个 `ids`；用编号都找得到
    - `open_cmd_runs_its_command`：命令写一个文件，文件内容对；`launch/` 里的启动文件不含这条命令
    - `open_cmd_with_a_shells_name_starts_that_shell`
    - `a_shell_that_never_prompts_is_ended_again`：回 `no prompt`，列表里没有多出终端（`ServeOpts` 加 `prompt_wait: Duration`，`ServeOpts::new` 里是 20 秒，测试里改短）
    - `the_ninth_child_is_refused`：同一个调用方 8 个都活着时回 `too many`；结束 1 个后又能开；别的调用方不受影响
    - `only_the_opener_ends_it`：别的调用方 `not own`，没有调用方 `no caller`，终端都还在；人开的终端谁也收不了；开它的调用方收得了
    - `a_reopened_opener_takes_over`：上级结束后，同名的新终端收得了；不同名的收不了
    - `a_busy_parent_is_not_gone`：上级的 holder 停住（SIGSTOP）时，同名的终端 `end_own` 回 `busy`
    - `a_caller_that_is_gone`：`caller` 指的终端不在：`end_own` 回 `no caller`，`open_cmd` 开得成、`by` 为空
    - `say_stops_at_a_question`、`an_answer_needs_the_opener_and_the_seq`
    - `an_asker_that_left_opens_nothing`
    - `an_old_window_is_told_apart`：一个只认 `status` / `reply` 的假 holder：有 `ps` 时 `say` 走 `reply` 带 `seq`，没有时 `old window`；`read` 回 `old window`
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现。** 要点：
  - `async fn resolve(&self, term: &str) -> Result<Status, Value>`：是 `term:` 编号就用 `find_pty`，找不到再看快照里的 holder 是不是还在（在就是 `busy`）；否则按名字找（决定 8）；只要有 holder 没应答就是 `busy`（它可能也叫这个名字）
  - `async fn check_own(&self, st: &Status, here: &str, caller: Option<&Caller>) -> Result<(), Value>` 是唯一的核对点，`end_own` 和 `say` 的答复都用它。顺序：没有调用方或它不在活着的终端里 → `no caller`（有 holder 没应答 → `busy`）；`by::owns`。`by.dev != here` 时上级在不在本机不知道，当它还在。要靠“上级不在”才成立、而又有 holder 没应答 → `busy`
  - `open_cmd` 在 `opening` 锁里数 8 个并开窗口，然后放锁，再等提示符送命令。`by.name` 是调用方现在的名字。`busy`（不含 `refused`）时重扫最多 3 次
  - 非 unix 的 `open_cmd` 回 `unsupported`
- [ ] **Step 4: 跑，确认通过**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-term`；`nice -n 19 ~/.cargo/bin/cargo clippy -p rapp-term --all-targets -- -D warnings`
- [ ] **Step 5: Commit** `feat(term): serve 认终端、核对谁开的，开、说、读、收都走一处`

### Task 5: 服务的 IPC 和留痕

**Files:** Create `rust/service/src/term_cmd.rs`；Modify `rust/service/src/{lib,ipc,own_name}.rs`；Test `term_cmd.rs` 的 `mod tests`

**Interfaces**
- Consumes: Task 4 的请求和 `rapp_term::serve::code`；`term::local`
- Produces：IPC `term_ls`、`term_find`、`term_open_cmd`（不叫 `term_open`：app 已经有一个，意思不同；更新后还在跑的旧服务会按旧的意思开一个抢前台的窗口）、`term_send`、`term_read`、`term_end`。字段和 Task 4 的同名字段一样，另有 `device`（可省）；调用方写成 `"caller":"term:pty:…"`，设备编号由服务补。每个回答都带 `"device":"<本机编号>"`。`wait` 用现有的 `term_watch`
- `term_cmd::handle(state: &Arc<State>, cmd: &Value) -> Value`；`OwnName::data_root(&self) -> Option<&Path>`（和 `feat/session-resources-p1` 里的写法一字不差，免得合并时冲突）
- 新代号：`other device`、`unknown device`、`no id yet`

留痕：`<数据目录>/devices/<本机编号>/term-log/<本地日期>.jsonl`，目录 0700、文件 0600，一次 `write_all` 一行：
`{"ts":<毫秒>,"op":"open|end|answer","caller":{"dev","term"}|null,"term":"term:pty:…"|null,"result":"ok|<代号>|failed"}`。`result` 只取 `ok`、已知的代号，别的都写 `failed`（系统对话框的文字不进去）。`term` 只取 `serve` 认出来的编号，不写用户打的字。写不进去只记一条不带路径的警告，不影响命令。

- [ ] **Step 1: 写失败的测试**：`a_line_has_no_words`（`text`、`argv`、`cwd` 里放 `zqsecret`，留痕和服务日志里都搜不到）；`only_three_actions_leave_a_line`；`an_unknown_error_is_failed`；`files_are_this_users_only`；`another_device_is_refused`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-service term_cmd`
- [ ] **Step 3: 实现。** 等待：`open` 90 秒，其余 20 秒
- [ ] **Step 4: 跑，确认通过**
- [ ] **Step 5: Commit** `feat(service): 本机的 term 命令入口，开、收、答复各留一行痕`

### Task 6: 命令行

**Files:** Create `rust/cli/src/{session,term}.rs`；Modify `rust/cli/src/{args,main}.rs`

**Interfaces**
- Consumes: Task 5 的 IPC
- Produces: `session::Session { device: Option<String>, term: String }`，`session::parse(&str) -> Result<Session, String>`：`term:` 开头的整个是编号；否则第一个 `/` 前是设备；两边都不能空。`rapp res` 合进来以后改用它

用法说明加 6 行：
```
rapp term ls [设备] [--json]          列出终端：编号、名字、状态、状态号、前台程序、目录、谁开的
rapp term open [--on 设备] [--name 名字] [--cwd 目录] [--json] [-- 命令…]   开一个终端，不抢到前台
rapp term send <会话> <文字> [--no-enter] [--keys 键,键…] [--answer 状态号] [--json]   送文字，默认带回车
rapp term read <会话> [--lines N] [--json]   读当前这一屏
rapp term wait <会话> [--after 状态号] [--timeout 秒] [--json]   等终端不在忙
rapp term end <会话> [--json]         结束自己开的终端
```
`<会话>` 是 `[<设备>/]<编号或名字>`。`send` 里 `--` 之后都当文字。`--lines` 最多 2000（`wire::MAX_HISTORY`）。

退出码表（`term::exit(code: &str) -> i32`）：1 `not found`、`ambiguous`、`gone`；3 里有 `unsure`（可能已经送到或开成，先看一眼再决定）、`left open`（新终端没能送进命令、也没能收回，带编号）；2 `usage`、`too long`、`unknown key`、`empty`、`invalid name`、`invalid command`、`no such directory`；4 `asking`；5 `not own`、`no caller`；其余都是 3。`rapp term` 这 6 条的用法错误只写 1 行，不跟整份用法说明。`restore` 不变。

- [ ] **Step 1: 写失败的测试**
  - `session_forms`；`term_commands_parse`（每条命令的全部选项，多写、少写、`--answer x`）；`exit_codes`（上表每一项）；`text_of_3001_bytes_is_refused_before_the_service`
  - `ls_lines`：制表符分开的 7 列，没有的写 `-`，“谁开的”是 `<设备>/<编号>(<名字>)`；名字和目录里的控制字符经 `say::plain`
  - `Waiter`（纯逻辑，`fn see(&mut self, row: Option<&Value>, at: Duration) -> Step`，`Step { Wait(Duration), Done(String, Option<u64>), Check }`）：`stopped_after_seq`（`seq` 不大于 `after` 时不算）；`a_command_already_over_counts`（第一眼就是 `done` 且 `seq` 大过 `after`）；`without_after_it_gives_working_3_s`；`timeout_says_working`；`no_status_is_unknown_at_once`；`a_missing_row_is_checked_not_gone`（列表里没有这一行 → `Check`：问一次 `term_find`，`not found` 才是 `gone`，`busy` 接着等）
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-cli`
- [ ] **Step 3: 实现。** 调用方取自 `RAPP_TERM`（空的当没有）。`open` 的 `--cwd` 不写就用当前目录，相对路径先变成绝对的。等 `open` 110 秒，其余 40 秒。服务不认识命令（`unknown cmd`）时说“本机的 rApp 服务版本旧，重开 rApp 再试”，退出码 3。`gone`：标准输出 `gone`，退出码 1
- [ ] **Step 4: 跑，确认通过**，`cargo clippy -p rapp-cli --all-targets -- -D warnings`
- [ ] **Step 5: Commit** `feat(cli): rapp term ls / open / send / read / wait / end`

### Task 7: 走一遍验收，收尾文档

**Files:** Create `rust/testkit/tests/term_cmds.rs`（`#![cfg(target_os = "macos")]`），`rust/testkit/tests/common/window.rs`（从 `host_component.rs` 挪出测试启动程序，两边共用）；Modify `rust/testkit/tests/host_component.rs`，`docs/superpowers/specs/2026-12-07-rapp-term-commands-design.md`、`2026-12-07-rapp-host-component-design.md`、`2026-11-13-rapp-data-dir-design.md`、`2026-11-13-rapp-config-reference.md`，`tasks/todo.md`

- [ ] **Step 1: 写测试**，用真的服务、`rapp-term`、`rapp-cli`，每条对规格 §9 第 1 段的一项：
  - `open_is_the_callers`（1）、`a_second_w`（2）、`echo_wait_read`（3，连跑 5 遍）、`too_long_sends_nothing`（4）
  - `a_question_needs_answer`（5，用会报 `blocked` 的脚本代替 Claude Code）、`others_cannot_end`（6）、`the_reopened_parent_can`（7）、`the_ninth`（8）
  - `without_the_service_it_is_exit_3`（10 的后半）、`the_trace_has_three_lines_and_no_words`（11；在服务日志、`local/` 的文字日志里也搜送的文字和启动命令）
- [ ] **Step 2: 跑**：`nice -n 19 ~/.cargo/bin/cargo test -p rapp-testkit --test term_cmds --test host_component`，全部通过。有失败就改代码，不改断言
- [ ] **Step 3: 文档。**
  - 本规格加一节“第 1 段实现时定的（2026-12-08）”，写上面“计划里定下来的”第 1、3、8、9、12 条；“没有验证的假设”两条改成实测结果
  - 组件规格的开终端一节加一句：第 3 段起改用 `rapp term open` 的那份实现，指向本规格
  - 数据目录和配置参考加 `devices/<编号>/term-log/<日期>.jsonl`
  - `tasks/todo.md` 加一节：真机要看的（1 前台、5 和 9 用真的 Claude Code、10 沙箱、iTerm 没有验证），给 Windows 的一条（第 12 条），`rapp res` 合并后共用 `session::parse`
- [ ] **Step 4: 门禁**：`nice -n 19 ~/.cargo/bin/cargo test --workspace --no-fail-fast`，`nice -n 19 ~/.cargo/bin/cargo clippy --workspace --all-targets -- -D warnings`。已知与本分支无关的失败：`hub::bare_id_prefers_lan`、`route::forcing_moves_new_requests_off_the_lan`
- [ ] **Step 5: Commit** `test(testkit): rapp term 的验收；规格补上实现时定的`
