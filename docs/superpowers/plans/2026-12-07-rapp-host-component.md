# Host 组件：实现计划

**Goal:** 服务里多一个默认关的 `host` 组件：没有 Host 的终端就开，Host 退出了就重新启动，按时送“巡检”，停在确认框可以提醒。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-host-component-design.md`（方案见任务单，不另等批准）。每个任务都以规格为准。

## Global Constraints

- 不改 `cfg(windows)` 里的代码；Windows 和 Linux 上要能编译。平台相关的用 `cfg` 隔开。
- 不改版本号、`Cargo.lock`。不改 GUI。
- 终端里显示的内容、送进去的文字、启动命令、目录，都不写进日志、事件和标准错误；`check` 的错误文字不带配置里的值。
- 新的 `serve` 请求（`named`、`open_named`、`reply` 的 `when`）只给本机服务用：`rust/service/src/term.rs` 的 `request`（别的设备来的）不转发它们。
- `TermRow` 不加字段。
- 用户看得到的文字：中文、短句、不讲实现；原因的文字照抄规格。
- 测试不碰这台电脑真的服务、真的 Terminal 和 `~/rapp`。
- 门禁：改到的 crate 的测试全过；`cargo clippy --workspace -- -D warnings` 通过。负载引起的偶发失败单独重跑并写明。

## Review Focus

1. 往确认框里送“巡检”：`blocked` 时，以及判断之后、送之前变成 `blocked`。
2. 名字被别的程序占用：什么都不送，有原因。
3. 同时有 `x` 和 `x-2`：只认 `x`。
4. 提示符后面有半截命令（人打的、恢复时预填的）：不送启动命令，包括判断之后才打的。
5. 开窗口失败、应答慢、启动就退出时，不会越开越多、越送越多。

### Task 1: rapp-term 的 3 样支持

**Files:**
- Modify: `rust/term/src/pty/mod.rs`、`pty/holder.rs`、`pty/shell.rs`（需要时）、`pty/reply.rs`、`pty/local.rs`、`pty/launch.rs`、`rust/term/src/serve.rs`
- Test: 上面文件里的单元测试；`rust/term/tests/serve.rs`、`rust/term/tests/reply.rs`

**Interfaces (Produces):**
- `local::Status` 多一项 `prompt: Option<bool>`（`#[serde(default, skip_serializing_if = "Option::is_none")]`）。新 holder 总是 `Some`：前台是 shell、钩子在、停在空的提示符时为 true。旧 holder 没有这一项。
- `reply::Reply` 多一项 `when: Option<When>`，`enum When { Prompt }`，JSON 里是 `"when":"prompt"`。holder 在送的那一刻核对，不是空的提示符就回 `{"error":"not at an empty prompt"}`，一个字节也不送。核对和把字节放进队列之间，不能让另一处输入插进来后仍然通过。
- `serve` 的请求：
  - `{"op":"named","name":N}` → `{"ok":true,"busy":bool,"terms":[{"id","name","fg","shell","prompt","ps","input"}]}`，只有名字完全等于 N 的；`input` 是最后一次有人打字的 Unix 秒，没有就不写；`ps` 是现有的 `Ps`，没有就不写。
  - `{"op":"open_named","name":N,"cwd":D}` → `{"id":…}`；名字已经有了 → `{"error":"name taken"}`；有 holder 没应答、看不清 → `{"error":"text terminal busy"}`（现有的 `TERM_BUSY`）；`cwd` 不是目录 → `{"error":"no such directory"}`；名字不合规 → 现有的 `INVALID_NAME`。非 unix 回 `{"error":"unsupported"}`。
  - `{"op":"reply", …, "when":"prompt"}`：对没有 `prompt` 的旧 holder 回 `OLD_RUN_REPLY`，不转给它。
- `launch::command_file` 能带 `--name`（引号包好）。`start` 的 `cfg(windows)` 版本不动：unix 这边另起一个带名字的函数，`start` 调它。

- [ ] **Step 1: 写失败的测试。** holder 层：提示符标记后 `prompt` 为 true；打 1 个字后 false；回车、新提示符后又 true；预填命令后 false；跑着程序时 false；没有钩子时 false。`reply` 层：`when` 在空提示符时送出，有半截字时拒绝且一个字节也不送。`serve` 层（用 `--launch-with` 的假启动器和真的 holder，照 `tests/serve.rs` 现有的写法）：`open_named` 开出名字和目录都对的终端；同名再开得到 `name taken`；`named` 在有 `x` 和 `x-2` 时只回 `x`；`reply` 带 `when` 跑起命令，半截字时拒绝；对没有 `prompt` 的旧 holder 拒绝。
- [ ] **Step 2: 运行，确认失败。** Expected: 没有这些字段和请求。
- [ ] **Step 3: 实现。**
- [ ] **Step 4: 过门禁（`cargo test -p rapp-term`、clippy），提交。** `feat(term): 按名字开终端，只在空的提示符送命令`。

### Task 2: 判断（plan.rs）

**Files:**
- Create: `rust/service/src/host/mod.rs`、`rust/service/src/host/plan.rs`
- Modify: `rust/service/src/lib.rs`（只加 `mod host;`）

**Interfaces (Produces):** 都在 `host::plan`，不做任何 IO，时间都是 Unix 秒。
- `HostCfg { dir: PathBuf, start: Vec<String>, name: String, patrol: u64, blocked: u64 }`（后 2 个是秒，0 是不做）
- `HostCfg::parse(v: &Value, default_dir: &Path, minute: u64) -> Result<HostCfg, String>`：规格里 `check` 的规则，除了“目录在不在”；`Null` 是全用默认。`minute` 是 1 分钟算几秒（真的服务是 60，测试可以小）。
- `HostCfg::line(&self) -> String`：`cd '<dir>' && '<start0>' …`，单引号包好。
- `TermRow { id, name: String, fg: Option<String>, shell: Option<bool>, prompt: Option<bool>, ps: Option<PsRow>, input: Option<u64> }`、`PsRow { state: String, seq: u64, since: u64 }`，能从 `named` 的应答反序列化，不认识的字段忽略。
- `enum Action { Open, Type { term: String }, Push { term: String, seq: u64 }, Remind { term: String, since: u64 }, Clear, Degraded(String) }`
- `Mem`：记着的东西和各个等待时间（`Waits`，`Default` 是规格里的数）。`Mem::new(waits, now)`；判断前 `mem.see(cfg, terms, busy, dir_ok, now)`；做完后 `mem.opened(Result<(), String>, now)`、`mem.typed(now)`、`mem.pushed(Result<(), String>, now)`、`mem.reminded(since)`、`mem.cleared()`。
- `fn next(cfg: &HostCfg, terms: &[TermRow], mem: &Mem, now: u64) -> Vec<Action>`：`terms` 可以含别的名字，只认完全相同的。一次最多 1 个会往终端里送东西的动作。

- [ ] **Step 1: 写表格测试，至少 12 行。** 6 种动作各 1 行；评审要点 1 到 4 各 1 行；`patrol` 为 0 不送；同一次卡住只提醒 1 次。再加：`busy` 时不 `Open`；开窗口失败后的等待；连续 3 次起不来；`ps` 为空不送；组件启动时 Host 已经在跑，先等 1 个间隔；在眼前启动的很快送第 1 次；`since` 变了算新的一次；`blocked` 为 0 不提醒；旧 holder（`prompt` 为空）的原因；`parse` 的每一条拒绝，错误文字不含配置里的值；`line` 对单引号和空格。
- [ ] **Step 2: 运行，确认失败。**
- [ ] **Step 3: 实现。** 还没有人用它，`dead_code` 用范围最小的 `allow`，Task 3 去掉。
- [ ] **Step 4: 过门禁（`cargo test -p rapp-service host`、clippy），提交。** `feat(service): Host 组件的判断`。

### Task 3: 组件、接线、集成测试

**Files:**
- Create: `rust/service/src/host/component.rs`、`rust/testkit/tests/host_component.rs`
- Modify: `rust/service/src/host/mod.rs`、`rust/service/src/lib.rs`（组件列表、`Opts.host: Option<HostOpts>`）、`rust/service/src/main.rs`、`rust/service/src/components/mod.rs`，以及构造 `rapp_service::Opts` 的测试（加 `host: None`）

**Interfaces:**
- Consumes: Task 1 的 `named`、`open_named`、`reply`+`when`（经 `crate::term::local`，它会查文字终端开没开）；Task 2 的全部。
- `HostOpts { tick: Duration, minute: u64, waits: plan::Waits }`，`HostOpts::system()` 是 30 秒、60、规格里的数。`Opts.host` 为 None 就没有这个组件（测试）；登录前的实例为 None。
- `Component` 加 `fn check_saved(&self, config: &Value) -> Result<(), String>`，默认调 `check`；`spawn` 改用它。`host` 的 `check` 多查目录在不在，`check_saved` 不查。`Ctx` 让组件知道存着的配置有错：`host` 这时只显示“配置有误”，什么都不做，不用默认配置。
- `Open` 可能要几十秒：等它的时候 `ctx.stopped()` 要能让组件在宽限时间内结束。

- [ ] **Step 1: 写失败的集成测试。** 服务用真的 `rapp-term`（包一层脚本加 `--launch-with`）和假的启动器：启动器在 pty 里跑 `.command` 文件。Host 的程序是测试里的小脚本，能打印 `OSC 7501` 状态，把收到的行记进文件。`HostOpts` 用很短的时间。只在 macOS 上跑（组件只支持 macOS）。场景：
  1. 打开组件：终端被开出来，名字和目录对，`start` 在跑，收到第 1 次“巡检”。
  2. 结束 Host 的程序：在原来的终端里被重新启动，没有多开终端。
  3. 状态变成 `blocked` 并保持：中心服务收到 1 条 `ask`，`key` 是 `host-blocked`；这段时间没有“巡检”送进去；离开后收到 1 条 `clear`。
  4. 名字被别的程序占用：`degraded`，那个程序什么都没收到。
  5. 关掉组件：Host 的终端和程序还在。
  6. 服务日志里没有启动命令、目录和“巡检”。
  7. 存着的配置有错：不开终端。目录不见了：`degraded`，目录回来后上岗。
  组件列表的测试：没有配置时默认关；`check` 拒绝的几种经 `set_component` 得到 `bad config`。
- [ ] **Step 2: 运行，确认失败。**
- [ ] **Step 3: 实现。** 去掉 Task 2 的 `allow`。
- [ ] **Step 4: 过门禁，提交。** `cargo test -p rapp-service -p rapp-testkit -p rapp-term -p rapp-cli`（包名以 Cargo.toml 为准），clippy。`feat(service): 新增 Host 组件`。
