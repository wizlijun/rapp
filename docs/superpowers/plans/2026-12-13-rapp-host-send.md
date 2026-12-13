# `rapp host send` 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 新命令 `rapp host send [--on 设备] [--wait 秒] [--json] [--] <一句话>`：同步给某台设备的 Host 送一句话，收得下就送，收不下当场拒绝。

**Architecture:** 判断放在 `plan.rs` 的纯函数里，由 Host 组件（`component.rs`，经 `state.host_ctl` 的新 `Do::Send` 指令）执行送字；服务 IPC 新命令 `host_send` 在本机交给组件，跨设备走 `term_cmd/far.rs` 的 `Op::TermCmd{cmd:"host_send"}`；来源（谁送的）在发送方按 `RAPP_TERM` 或 IPC 对端进程号认出，接收方拼成句尾的「（来自 …）」。CLI 在 `host.rs` 加动词 `send`，`--wait` 在 CLI 每 2 秒重试。

**Tech Stack:** Rust（rapp-cli、rapp-service、rapp-term、rapp-net、rapp-patrol、rapp-testkit），tokio。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-host-send-design.md`

## Global Constraints

- 文字上限 3000 字节（`term.rs` 的 `MAX_TEXT`），按**加上来源以后的整句**算；超长拒绝，不截断。空文字拒绝。
- 来源格式（照抄）：本机终端 `<原话>（来自 <终端名> #<编号>）`；别的设备终端 `<原话>（来自 <设备名> <终端名> #<设备编号>/<编号>）`（`<设备编号>` 是发送方设备的 9 位编号，「#」后面那一串原样就是 `rapp term send` 的地址）；本机命令行 `<原话>（来自本机命令行，不用回话）`；别的设备命令行 `<原话>（来自 <设备名> 的命令行，不用回话）`。`<编号>` 是 `rapp term ls` 第 1 列打印的那个编号。
- 拒绝的 error 与退出码：用法/空/超长 → 2；`no host` → 1；`self` → 5；`starting`、`blocked`、`working`、`typed`、`busy`、`changed` → 3；服务没在跑 → 3；设备不认识/连不上 → 同 `rapp term`。
- 「干活时也能收」名单第一期只有 `claude-code`（`ps.app`），写成 `plan.rs` 里的一个常量。
- `--wait`：1–3600 秒，CLI 每 2 秒问一次；只对退出码 3 的那几种等。
- 跨设备不要东家点头；老版本对方回 `unknown op` 一律当 `no host`。
- 这台 Mac 多个 session 共用：编译测试一律 `nice -n 19`，同时最多 1–2 个，不跑压力测试；改了 `rust/service/src/host/` 要另跑 `cargo test -p rapp-testkit --test host_component`。
- 不写 `cfg(windows)` 的新代码（Windows 上拿不到对端进程号，只按 `RAPP_TERM`）。

## Review Focus

- Host 的输入框里有东家没发出去的字（Claude Code）：不送、回 `typed`、原来的字不动 → Task 3 测试 `host_send_leaves_a_half_typed_box_alone`。
- 送完以后组件的叫醒不能被挡 5 分钟（送出算组件自己的输入）→ Task 1 测试 `a_host_send_is_own_input`、Task 3 测试 `a_wake_still_goes_after_a_host_send`。
- `RAPP_TERM` 指向不存在的终端（/resume 后变旧）：按进程认出来源和 `self` → Task 2 测试 `whose_finds_the_terminal_of_a_child`、Task 3 测试 `host_send_from_the_host_with_a_stale_rapp_term_is_self`。
- 对方是老版本：不认 `host_send` → `no host`、退出 1，而不是「对方版本旧」→ Task 4 测试 `an_old_device_is_no_host`。
- 来源加上以后超过 3000 字节：拒绝 `too long`，不截断 → Task 3 测试 `the_limit_counts_the_source`。

---

### Task 1: `plan.rs` 的判断函数

**Files:**
- Modify: `rust/service/src/host/plan.rs`

**Interfaces:**
- Produces:
  - `PsRow` 加 `#[serde(default)] pub app: Option<String>`。
  - `pub const TAKES_WHILE_WORKING: &[&str] = &["claude-code"];`
  - `pub enum SendHow { Reply { seq: u64 }, Say }`：`Reply` = 空闲，走和 `Action::Wake` 一样的带状态号 `reply`（遇 `typed` 再走 `push_to_empty_box`）；`Say` = 干活中且程序在名单里，先看输入框空不空，再用 op `say` 不带状态号送。
  - `pub fn can_send(row: &TermRow, mem: &Mem, now: u64) -> Result<SendHow, &'static str>`：按规格 §4 第 5–8 条，顺序：没有 `mem.run` 或 `within(run.began, first_push)` → `"starting"`；`ps` 没有或 `state == "blocked"` → `"blocked"`；`within(mem.others, waits.others)` → `"typed"`；`state == "working"` 且 `app` 不在名单 → `"working"`；`working` 且在名单 → `Ok(Say)`；否则 `Ok(Reply{seq: ps.seq})`。
  - `pub fn own_input(&mut self, asked: u64, now: u64)`（`Mem` 上）：只设 `self.sent = Some((asked, now))`，让这次送字不算进 `others`，不动 `unsent`/`pushed_seq`。
  - `at_host` 里的 `free` 与 `can_send` 共用前两条判断（抽一个私有函数），行为不变。

- [ ] **Step 1: 写失败的表格测试** `can_send_follows_the_spec_table`：每行（行状态、mem 设置、now）→ 期望结果，覆盖：刚启动 20 秒内 → `Err("starting")`；blocked → `Err("blocked")`；没有 ps → `Err("blocked")`；300 秒内别人打过字 → `Err("typed")`；301 秒 → 通过；working + `app: None` → `Err("working")`；working + `app: Some("codex")` → `Err("working")`；working + `app: Some("claude-code")` → `Ok(Say)`；idle seq 7 → `Ok(Reply{seq:7})`。再写 `a_host_send_is_own_input`：`own_input(t, t)` 以后，`row.input = Some(t)` 的一行经 `see_row` 不进 `others`。再写 `ps_row_reads_app`：`{"state":"idle","seq":1,"since":0,"app":"claude-code"}` 解析出 `app`。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service --lib host::plan`，确认新测试失败（编译不过也算）。
- [ ] **Step 3:** 按 Interfaces 实现。
- [ ] **Step 4:** 同一命令，全部通过（老的 `plan.rs` 测试也全过）。
- [ ] **Step 5:** 提交 `feat(host): plan.rs can_send 判断能不能给 Host 送话`。

### Task 2: 认出是哪个终端在运行命令（对端进程号 → 终端）

**Files:**
- Modify: `rust/term/src/serve.rs`（新 op）、`rust/term/src/pty/` 里放查找函数的合适文件（`window_card.rs` 已有 `descends`）
- Modify: `rust/service/src/ipc.rs`（unix 套接字 accept 后拿对端 pid，传进 `conn`）
- Modify: `rust/service/src/term.rs` 或 `term_cmd.rs`（服务侧调用新 op 的小函数）

**Interfaces:**
- Produces:
  - rapp-term 新请求 `{"op":"whose","pid":<u32>}` → `{"ok":true,"term":"term:pty:…","name":"…"}` 或 `{"error":"not found"}`：从 pid 起往上找父进程（`pty::fg::proc_of(pid)?.ppid`，最多 256 层），第一个等于某个开着的终端 holder `Status.pid` 的，就是那个终端。
  - 服务：`pub(crate) async fn whose(state: &Arc<State>, pid: u32) -> Option<(String, String)>`（返回终端 id 和名字）。
  - `ipc.rs`：`serve_sock` 在 `spawn_conn` 之前用 tokio `UnixStream::peer_cred()` 取 `pid()`，作为 `peer_pid: Option<u32>` 传给 `conn`；TCP 连接是 `None`。`conn` 里只有 `host_send` 用它。
  - 服务：`pub async fn caller_of(state: &Arc<State>, rapp_term: Option<&str>, peer_pid: Option<u32>) -> Option<(String /*id*/, String /*name*/, String /*编号*/)>`：先按 `rapp_term` 在本机终端里找；找不到再 `whose(peer_pid)`；都没有 → `None`（= 命令行）。`编号` 是 `rapp term ls` 第 1 列的写法，也就是终端的完整 id（`term:pty:…`）。

- [ ] **Step 1: 写失败的测试** rapp-term 里 `whose_finds_the_terminal_of_a_child`：用测试已有的起 holder 的办法开一个终端，在里面跑 `sleep 30`，拿它的 pid 问 `whose` → 得到这个终端的 id；拿测试进程自己的 pid 问 → `not found`。查找函数另有纯函数测试 `the_walk_stops_at_256`（父进程链造成环时不死循环）。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-term whose`，确认失败。
- [ ] **Step 3:** 实现 rapp-term op、服务侧 `whose`、`caller_of`、`ipc.rs` 传 pid。
- [ ] **Step 4:** 跑 `nice -n 19 cargo test -p rapp-term` 和 `nice -n 19 cargo test -p rapp-service --lib`，全过。
- [ ] **Step 5:** 提交 `feat(term): whose 按进程号认出终端；IPC 带上对端进程号`。

### Task 3: 本机 `host_send`：IPC → Host 组件 → 送字 + 审计

**Files:**
- Create: `rust/service/src/host/send.rs`（来源句尾、文字上限、IPC 入口、审计行）
- Modify: `rust/service/src/host/act.rs`（`Do::Send`）、`component.rs`（`Host::take` 新分支执行送字）、`host/mod.rs`、`ipc.rs`（分发 `host_send`）
- Modify: `rust/net/src/audit.rs`（`via::HOST_SEND = "host_send"`）、`rust/cli/src/audit.rs`（`via_word`: `host_send` → 「给 Host 送话」）
- Test: `rust/service/src/host/send.rs` 单测；`rust/testkit/tests/host_component.rs` 端到端

**Interfaces:**
- Consumes: Task 1 `can_send`、`SendHow`、`Mem::own_input`；Task 2 `caller_of`。
- Produces:
  - `pub enum From { Term { device: Option<String>, name: String, num: String }, Cli { device: Option<String> } }`（`device` 是接收方看到的发送方设备名，本机为 `None`）。
  - `pub fn line(text: &str, from: &From) -> Result<String, &'static str>`：拼规格 §3 的整句；空 → `"empty"`，超过 3000 字节 → `"too long"`。
  - `pub async fn here(state: &Arc<State>, from: From, caller_term: Option<String>, text: &str) -> Value`：本机入口。依次：`line()`；组件没开或 `state.host_now` 没有 Host 终端、或那一行没有 `host_agent` → `{"error":"no host"}`；`caller_term` 等于 Host 终端 id → `{"error":"self"}`；否则经 `host_ctl` 发 `Do::Send { line, by }`，等组件回答。成功回 `{"ok":true,"term":<Host id>,"name":<Host 名>,"seq":<送出时的状态号或 null>}`。
  - `act.rs`：`Do::Send { line: String }`；组件关着时 `here` 直接回 `no host`（不用 `off_reply`）。
  - `component.rs` `Host::take` 的 `Do::Send` 分支：拿最新一轮的行（`self.terms()`）里 `host_agent` 那一行，`plan::can_send(row,&self.mem,now)`：`Reply{seq}` → `self.reply(ctx, {"term","text":line,"seq"})`，遇 `TYPED` 再 `push_to_empty_box`（和 `Action::Wake` 同样写法）；`Say` → 读页面，`plan::empty_box` 不空回 `typed`，空就 op `say`（`here`、`term`、`text`、`enter:true`，不带 `seq`）；送出成功 `self.mem.own_input(asked, now())`；rapp-term 的 `changed`/`typed`/`busy` 原样作为 error 回。
  - IPC：`{"cmd":"host_send","device"?:…,"caller"?:…,"text":…}`；没有 `device` 或是本机 → `caller_of(state, caller, peer_pid)` 得 `From`，调 `here`。（别的设备在 Task 4 接上。）
  - 审计：成功和拒绝都 `rapp_net::audit::append` 一行：`via: HOST_SEND`、`caller`、`target`（Host 终端）、`text`（整句，照 `term send` 审计带文字）、`decision`（成功/拒绝 code）。
  - `rapp-host` 日志事件 `host_send`（`self.ended("host_send", &r)`），不带文字。

- [ ] **Step 1: 写失败的单测**（`send.rs`）`line_writes_the_source_at_the_end`：四种 `From` 各一行，期望值照 Global Constraints 的格式逐字；`the_limit_counts_the_source`：2990 字节原话 + 本机终端来源 → `Err("too long")`；`""` → `Err("empty")`。
- [ ] **Step 2: 写失败的端到端测试**（`host_component.rs`，照 `a_question_sends_nothing`、`typing_holds_the_patrols_up_only_while_it_is_in_the_box` 的搭法）：
  - `host_send_reaches_an_idle_host`：`a.ipc({"cmd":"host_send","text":"写 ok"})` → `ok:true`；`got` 里出现「写 ok（来自本机命令行，不用回话）」。
  - `host_send_refuses_a_blocked_host`：建 `ask` 文件 → `error == "blocked"`，`got` 没有新行。
  - `host_send_with_the_component_off_is_no_host`：组件关着 → `"no host"`。
  - `host_send_from_the_host_with_a_stale_rapp_term_is_self`：在 Host 终端里跑 `rapp host send`（或以 Host 终端里的进程 pid 发 IPC），`caller` 写一个不存在的 id → `"self"`。
  - `host_send_leaves_a_half_typed_box_alone`：用 `box.sh`（Claude Code 样子的输入框，报 `app: claude-code` 和 working），框里有字 → `"typed"`，框里的字没变；框空 → 送进去。
  - `a_wake_still_goes_after_a_host_send`：送一次 host_send 后，排一个叫醒原因，Host 停下后「巡检：…」照常进 `got`。
- [ ] **Step 3:** `nice -n 19 cargo test -p rapp-service --lib host::send`、`nice -n 19 cargo test -p rapp-testkit --test host_component`，确认失败。
- [ ] **Step 4:** 按 Interfaces 实现。
- [ ] **Step 5:** 同上两条命令全过；再 `nice -n 19 cargo test -p rapp-service --lib`、`-p rapp-net`、`-p rapp-cli --lib audit` 全过。
- [ ] **Step 6:** 提交 `feat(host): host_send 本机：组件按规矩送一句话、来源句尾、审计`。

### Task 4: 跨设备 `host_send`

**Files:**
- Modify: `rust/service/src/term_cmd/far.rs`、`rust/net/src/msg.rs`（`Op::once` 加 `"host_send"`）、`rust/service/src/ipc.rs`
- Test: `far.rs` 单测；`rust/testkit/tests/term_cmds_far.rs` 照 `pair()` 加端到端

**Interfaces:**
- Consumes: Task 3 `From`、`here`；Task 2 `caller_of`。
- Produces:
  - 发送方：IPC `host_send` 带别的设备时，`caller_of` 认出本机来源，经 `far` 发 `Op::TermCmd { cmd: "host_send", caller: Some(FarCaller{term,name,gone:false}) 或 None, args: {"text"} }`；回答里的 `device`、`device_name` 照 `term_cmd::handle` 的写法补上；`OLD_DEVICE`（对方回 `unknown op`/`bad request`）→ `{"error":"no host"}`。
  - 接收方 `far::serve`：在按 `VERBS` 找动词之前，`cmd == "host_send"` 单独处理：设备名 = 本机设备表里 `peer.id` 的名字（没有就用 `peer.name`，再没有用编号）；有 `caller` → `From::Term{device:Some(名), name: caller.name, num: caller 的编号}`，没有 → `From::Cli{device:Some(名)}`；调 `host::send::here(state, from, None, text)`；照现有 `log_request`、`finish` 回答。回答保留 `ok`、`term`、`name`、`seq`、`error`。
  - 不受 `crate::term::allowed`（终端功能开关）之外的点头限制。

- [ ] **Step 1: 写失败的测试**：`far.rs` 单测 `an_old_device_is_no_host`（对方回 `unknown op` → `no host`）；`term_cmds_far.rs` 端到端 `host_send_reaches_the_other_devices_host`：B 开 Host 组件（照 `host_component.rs` 的 `host.sh`），A 的 IPC `{"cmd":"host_send","device":B,"text":"x"}` → `ok`，B 的 `got` 里是「x（来自 <A 的名字> 的命令行，不用回话）」；B 的组件关着 → `no host`。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service --lib far`、`nice -n 19 cargo test -p rapp-testkit --test term_cmds_far`，确认失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同上两条全过，加 `nice -n 19 cargo test -p rapp-net`。
- [ ] **Step 5:** 提交 `feat(host): host_send 跨设备，老版本当没有 Host`。

### Task 5: CLI `rapp host send` 和 `term send` 的提示

**Files:**
- Modify: `rust/cli/src/host.rs`、`rust/cli/src/args.rs`（`USAGE` 加一行）、`rust/cli/src/term.rs`（送字成功后的提示）、`rust/service/src/term_cmd.rs` 与 `far.rs`（`term_send` 回答带 `host_agent`）

**Interfaces:**
- Consumes: Task 3/4 的 IPC `host_send` 回答。
- Produces:
  - `What::Send { on: Option<String>, wait: Option<u64>, text: String }`；`send` 自己解析（照 `cron` 提前返回的写法）：`--on <设备>`、`--wait <秒>`（1–3600，否则用法错）、`--json`、`--` 之后全当文字；文字只能一段。
  - `fn send_exit(code: &str) -> i32`：`"usage"|"empty"|"too long"` → 2；`"no host"` → 1；`"self"` → 5；`"starting"|"blocked"|"working"|"typed"|"busy"|"changed"|"not_running"` → 3；别的照 `rapp term` 的表（把 `term.rs` 的 `exit` 改成 `pub(crate)` 复用）。
  - 运行：发 `{"cmd":"host_send","device":on,"caller":RAPP_TERM,"text"}`；成功打印「送到了 Host（[<设备名> ]<Host 名> #<编号>）」，`--json` 打印 `{"ok":true,…}`；失败 stderr 一句（下表），`--json` 打印 `{"ok":false,"error","message"}`，退出码 `send_exit`。`--wait`：退出码会是 3 的拒绝，每 2 秒再问，直到成功或到时，到时用最后一次的原因。
  - 给人看的句子（照抄规格 §4 表）：`no host` →「[<设备名>：]没有在岗的 Host；在「Host」设置里打开它，或者用 rapp term send 送给具体的终端」；`self` →「这是 Host 自己的终端，不能给自己送」；`starting` →「Host 刚启动，过一会再送」；`blocked` →「Host 在等人回答，现在不收；等它答完再送」；`working` →「Host 在忙，现在不收；加 --wait 秒 可以等它停下」；`typed` →「有人刚在 Host 的终端里打过字，现在不送，免得插话」；`changed`/`busy` →「Host 的状态刚变了，没送；再试一次」。
  - `USAGE`：`rapp host send [--on 设备] [--wait 秒] [--json] [--] <一句话>   给这台（或那台）的 Host 送一句话：收得下就送，收不下马上说为什么`。
  - `term send` 提示：服务 `term_send` 成功、目标是 Host 终端（本机比 `state.host_now`；对方在 far 的回答里带，`told` 加 `"host_agent"`）时，回答带 `"host_agent": true`；CLI 不带 `--json`、送的是文字（不是 `--answer`/`--note` 答确认框）时，stderr 多打「给 Host 送话可以用 rapp host send：收不下会直接告诉你，Host 也知道是谁送的」。

- [ ] **Step 1: 写失败的测试**：`host.rs` `send_parses`（`send -- --x` 文字是 `--x`；`send --wait 0 x`、`--wait 3601` 用法错；`send a b` 用法错；`send --on b x` 得 `on: Some("b")`）；`send_exit_codes`（上表每个 code）；`the_usage_has_the_host_lines` 加 `"rapp host send"`；`term.rs` `the_host_hint_shows_only_for_text`（有 `host_agent`、无 `answer`、非 json → 有提示；其余没有）。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-cli --lib host term`，确认失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-cli`、`nice -n 19 cargo test -p rapp-service --lib term_cmd` 全过。
- [ ] **Step 5:** 提交 `feat(cli): rapp host send；term send 送给 Host 时提示`。

### Task 6: 技能、规格对齐、整体门禁

**Files:**
- Modify: `integrations/host/rapp-host-dispatch.md`、`rust/patrol/src/install.rs`（`SHIPPED` 加新摘要，长度 41 → 42）
- Modify: `docs/superpowers/specs/2026-12-13-rapp-host-send-design.md`（实现时定的写进 §9）、`tasks/todo.md`

**Interfaces:**
- Consumes: 前面所有任务。

- [ ] **Step 1:** 照规格 §6 改 `rapp-host-dispatch.md`：`description` 加「或者收到句尾带「（来自 …）」、要你办事的一句话时」；加一节「别人送来的活」，内容照规格 §6 五条，命令写 `rapp term send [<设备>/]<编号> '交差：…'`、`'不做：<原因>'`、`rapp res put <文件…> --to <设备>/<编号>`（本机直接给路径）。`scaffold.rs` 要求的「怎样算做完」「看证据」保留。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-patrol the_skills_are_shipped` 失败后，把它打印的新摘要加进 `SHIPPED`，再跑通过。
- [ ] **Step 3:** 规格 §9 补：Claude Code 干活时的送法（看输入框再 `say`）；审计带文字（照 `term send` 的审计）；来源编号写法；`no host` 覆盖老版本。`tasks/todo.md` 本节勾掉已做的、写下实机检查（规格 §7 里单测和端到端没覆盖的：第 2 条真 Claude Code、第 8–9 条两台真机、第 10、12 条）。
- [ ] **Step 4: 整体门禁**（一个一个跑，nice -n 19）：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --target x86_64-pc-windows-msvc -p rapp-service -p rapp-cli`（交叉检查编得过；没有 target 就记下）。负载偶发失败单独重跑一次。
- [ ] **Step 5:** 提交 `docs(host): 派活技能加「别人送来的活」；规格和 todo 对齐实现`。
