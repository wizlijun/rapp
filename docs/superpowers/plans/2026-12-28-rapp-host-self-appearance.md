# Host 给自己换装：rApp 这边（规格第 10 节）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 给一位 Host 数出「给东家做完了多少件」和最近 7 天的清单（`rapp host tally`），加上换装、画一身、把关三份技能随版本装给每位 Host，再在梦境里每晚叫醒一次换装回顾（开关默认关）。

**Architecture:** 件数全从 Host 终端的历史里数，不新造记录：服务把 Host 当前的终端和按名字认出来的旧终端整段读出来，交给 `host::tally` 这个纯函数按规矩数，本机记住数过的件，保证只升不降。每级的线和全局开关放在中心服务的 `host-look` 文档里，只有东家能改；每位 Host 自己的开关放 `.rapp-host/look.json`。夜里的那一次挂在迷宫梦境开始的那一步，多送一句「换装：…」，技能接着做。

**Tech Stack:** Rust（rapp-service、rapp-cli、rapp-patrol），Host 技能 Markdown（`integrations/host/`）。

**Spec:** `docs/superpowers/specs/2026-12-28-rapp-host-self-appearance-design.md`（第 4、5、7、8、10 节；本计划定下的写进它第 13 节，标【我定的】）。核对结论：`/Users/bruce/rapp/agent/250068177/crew/host-look-check.md`。

## Global Constraints

- 等级只是看得见的资历：rApp 里任何授权、免密、放行的判断都不许读件数和级（规格第 4 节）。
- 数从 rApp 的记录里来，不是 Host 自己报（U8）。交差满 24 小时没被退回才记进去，数只会往上走。
- 线没定之前谁都不升级；线做成配置，不写死。
- 夜里的流程有开关，全局和每位 Host 各一个，**默认关**（规格第 10.3 节）。
- Host 自己起头的换装一天最多一次，只在梦境里（U6）。
- 不做按等级放权，不做到点自动换装（规格第 10.4 节）。衣橱、角色包格式和窗口显示不在本仓库。
- 技能规矩（`rust/patrol/src/install.rs:699-718`）：名字以 `rapp-host-` 开头；代码块里每行以 `rapp ` 开头；正文不许有 `python`、`bin/host`、`patrol.log`、`cd `。每改一次技能文字，都把新的摘要加进 `SHIPPED`。
- 给东家看的话照 CLAUDE.md「写给用户看的文字」：短句、用界面上的词。

## 先核对的结论

**10.1**（详见核对结论那份）：
- **一件**：东家带字说的一句话（或别的 Host 转来、带 `task_id=wx-` 的），后面 Host 停下时状态是 `done`。
  - 紧跟的短话（去掉空白不超过 4 个字）、回答提问的话（`turns::rows` 已经并进去了），都并进前一件。
  - 30 分钟内同样的话只算一次；同一个 `task_id` 只算一次。
- **退回**：东家说一句以「退回」开头的话，就把它前面最近的那件划掉，这句本身算重做的那一件。只对交差不到 24 小时的那件有效。
- **起点**：按 Host 现在的名字认出来的最早那个终端开头。
- **ledger 的 `tasks` 不用**：它是 AI 会话数。

**10.2：**
- **各种 AI 工具都读得到技能**：claude、agy 拿技能文件；codex、opencode、gemini 和不认识的程序拿 `AGENTS.md` 里的一块（`rust/patrol/src/tools.rs:36-53`、`install.rs:186-205`）。
- **出图能力**：名录里没有这个字段（`rapp who` 只有 `duties`，`rust/who/src/rec.rs:170`）。
  - 绕法：有出图能力的 Host 在东家同意后加一条职责 `rapp who duty add draw '画一身：给别的 Host 出换装的图' --approved <日期>`。
  - 换装的技能照名录找 `draw` 职责。
  - 「画一身」装给每位 Host；没有 `draw` 职责的 Host 不接单，回一句「我没有出图的活」。

**10.3：**
- 迷宫只给有角色的 Host 做梦（`rust/service/src/host/maze/decide.rs:166-171`）。没有角色的 Host 夜里没有额度，叫不起来。
- 按规格的退路：**先只给有梦境的 Host 开**，其余的写进报告，由东家定。

## Review Focus

1. **Host 改过名**：旧名字的终端数不进去，起点会晚。命令输出里的 `since` 要照实写；测试是 `tally_since_is_the_first_line_read`。
2. **同一段历史读两遍**（当前终端里有 `resume`，或者旧终端和当前终端重叠）：同一件不能数两遍；测试是 `the_same_turn_read_twice_counts_once`。
3. **「退回」说在 24 小时以后**：已经记进去的不能减；测试是 `a_return_after_24h_changes_nothing`。
4. **服务、rApp 自己送进去的话**（巡检、迷宫、上线、「请继续上次没完成的」、定时任务出错）没有来源尾巴，`turns` 会当成东家说的：要排掉；测试是 `service_lines_are_no_task`。
5. **历史被删、被压进归档**：本机已经记过的数不能往下掉；测试是 `kept_counts_never_go_down`。

---

### Task 1: `host::tally`，按规矩数件数（纯函数）

**Files:**
- Create: `rust/service/src/host/tally.rs`
- Modify: `rust/service/src/host/mod.rs`（`pub mod tally;`）

**Interfaces:**
- Consumes: `crate::chat::turns::{rows, Row, Turn, Who}`
- Produces:
  - `pub struct Timeline { pub key: String, pub lines: Vec<Value> }`
  - `pub enum From { Owner, Relayed { label: String, task: String }, Host { label: String } }`
  - `pub enum Mark { Counted, Waiting, Returned, ForOthers }`
  - `pub struct Item { pub id: String, pub at: u64, pub done_at: u64, pub from: From, pub head: String, pub mark: Mark }`
  - `pub struct Tally { pub since: Option<u64>, pub total: u64, pub waiting: u64, pub returned: u64, pub items: Vec<Item> }`
  - `pub fn tally(tls: &[Timeline], now: u64, kept: &BTreeSet<String>, cron: &BTreeSet<String>) -> Tally`：`kept` 是以前记过的 `id`，`cron` 是 Host 定时任务送的话（不是东家说的）
  - `pub fn level(total: u64, lines: Option<&[u64]>) -> Option<u8>`
  - `pub fn is_return(text: &str) -> bool`
  - `pub fn recent(t: &Tally, now: u64, days: u64) -> Vec<&Item>`
  - `pub const HOLD: u64 = 24 * 3600`、`pub const HEAD: usize = 40`
  - `Tally::to_json`

- [ ] **Step 1: 写会失败的测试**（`tally.rs` 里的 `mod tests`；时间线用 `json!({"t":"in",...})`、`json!({"t":"stop",...})` 拼）

  | 测试 | 断言 |
  |---|---|
  | `an_owner_line_done_and_held_24h_is_one` | 一句、done；`now = done + HOLD` 时 `total == 1`；`now = done + HOLD - 1` 时 `total == 0`、`waiting == 1` |
  | `short_follow_ups_fold_into_the_one_before` | 一句加「继续」两轮，`total == 1` |
  | `the_same_words_in_30_minutes_count_once` | 同一句话在 30 分钟里出现两次，`total == 1` |
  | `relayed_owner_work_counts_once_per_task_id` | 两条「…（task_id=wx-a-1）…（来自 小布 #1/term:pty:1）」，`total == 1`，`from == Relayed` |
  | `another_hosts_work_is_listed_not_counted` | 别的设备来的、没有 `task_id=wx-` 的：`mark == ForOthers`，`total == 0`，在 `items` 里 |
  | `service_lines_are_no_task` | 「巡检：」「迷宫：」「上线：」「请继续上次没完成的」「定时任务 x 出错了」、本机终端来的、以「交差」开头的：都不算件 |
  | `a_return_drops_the_one_before_and_is_its_redo` | 一件 done，12 小时内东家说「退回：…」，这句也 done：前一件 `Returned`，这句满 24 小时后算 1，`returned == 1` |
  | `a_return_after_24h_changes_nothing` | 前一件 done 以后 25 小时才说「退回」：前一件照样 `Counted` |
  | `the_same_turn_read_twice_counts_once` | 同一份 lines 当成两个 `Timeline` 传进去，`total == 1` |
  | `kept_counts_never_go_down` | `kept` 里有一个历史里已经没有的 `id`：`total` 把它算进去 |
  | `not_done_is_not_counted` | 停下是 `error`，或者还没有停下：不是件 |
  | `tally_since_is_the_first_line_read` | `since` 是读到的最早那一行的 `at` |
  | `levels_follow_the_lines` | `level(5, None) == None`；`level(0, Some(&[10,30,60,100])) == Some(1)`；`level(30, Some(..)) == Some(3)`；`level(100, Some(..)) == Some(5)` |

- [ ] **Step 2: 跑测试，确认失败**

  Run: `cd rust && cargo test -p rapp-service host::tally`
  Expected: 编译失败（`tally` 还没有）

- [ ] **Step 3: 写 `tally`**
  - 每个 `Timeline` 先过 `turns::rows(key, lines)`。
  - **轮子按 `(at, 文字)` 去重**：同一轮读两遍时 `key` 不同，但 `at` 和文字相同。
  - **算请求的轮**，排掉的是：
    - `Who::Keys`、`Who::Own`、`Who::Auto`；
    - 本机终端（`device: None`）；
    - 以 `SERVICE` 里的话开头的：`["巡检：", "迷宫：", "上线：", "换装：", "请继续上次没完成的", "定时任务 ", "你的设置改了：", "rApp 升级后"]`；
    - 以「交差」开头的。
  - **短话并进前一件**：去掉空白 ≤ 4 个字符。
  - **`id`**：东家的是 `"o:{at}"`，转来的是 `"w:{task}"`，别的 Host 的是 `"h:{at}"`。
  - **退回**：一轮是 `is_return` 时，把它前面最近一件 `from != Host`、`now` 时还没满 `HOLD`（按这句话的 `at` 算：`at - done_at < HOLD`）的标 `Returned`。
  - `level`：线是 2–5 级各要多少件，`1 + 达到的条数`。

- [ ] **Step 4: 跑测试，确认通过**

  Run: `cd rust && cargo test -p rapp-service host::tally`
  Expected: 全过

- [ ] **Step 5: 提交** `feat(host): host::tally 按规矩数 Host 给东家做完的件数`

### Task 2: 服务的 `host_tally`：读整段历史、记住数过的

**Files:**
- Modify: `rust/service/src/chat/fetch.rs`（加 `ended_all`、`record_all`）
- Create: `rust/service/src/host/tally_serve.rs`
- Modify: `rust/service/src/host/mod.rs`、`rust/service/src/ipc.rs`（`"host_tally"`，在 `#[cfg(feature = "full")]` 下）

**Interfaces:**
- Consumes: Task 1 的 `tally`、`level`、`recent`；`fetch::{device, host_of}`；Task 4 的 `look::lines(state)`（Task 4 之前先传 `None`）
- Produces:
  - `fetch::ended_all(r: &Value, name: &str) -> Vec<String>`：同 `ended_named`，不限 3 个，最早的在前
  - `fetch::record_all(state, dev, term) -> Result<Vec<Value>, String>`：从 `from: 0` 起按 `next` 一页一页读到底，最多 `ALL_PAGES = 1000` 页，超了在结果里标 `cut`
  - IPC `{"cmd":"host_tally","device"?:<设备>,"days"?:7}` 回 `{"ok":true,"device","name","since","total","waiting","returned","level","lines","recent":[…],"cut"?}`
  - 本机记住数过的：`<local>/host-tally.json` 里 `{<设备 id>: [<id>…]}`

- [ ] **Step 1: 写会失败的测试**
  - `ended_all_takes_every_one_oldest_first`（在 `fetch.rs` 里）
  - `kept_file_adds_and_never_drops`：先写 `["o:1"]`，再并进 `["o:2"]`，读回来是两个；读坏文件得到空集
- [ ] **Step 2: 跑测试，确认失败**

  Run: `cd rust && cargo test -p rapp-service fetch::tests::ended_all tally_serve`
- [ ] **Step 3: 写 `record_all`、`ended_all`、`tally_serve::reply(state, &cmd) -> Value`**
  - 时间线的顺序：旧终端最早的在前，当前终端最后。
  - 记住的文件用 `fetch::write_private` 写。
- [ ] **Step 4: 跑测试，确认通过；`cargo clippy -p rapp-service --all-targets -- -D warnings` 干净**
- [ ] **Step 5: 提交** `feat(host): host_tally 读 Host 整段终端历史数件数`

### Task 3: `rapp host tally`

**Files:**
- Modify: `rust/cli/src/host.rs`：`What::Tally { on: Option<String>, days: u64 }`、解析、打印
- Modify: `rust/cli/src/args.rs`：帮助里加一行

**Interfaces:**
- Consumes: IPC `host_tally`
- Produces: `rapp host tally [设备] [--days N] [--json]`。`--json` 原样打印回复，去掉 `ok`。

- [ ] **Step 1: 写会失败的测试**
  - `parse_tally`：`tally` → `on: None, days: 7`；`tally mini --days 3` → `on: Some("mini"), days: 3`；`--days 0` 报错
  - `tally_lines_say_since_and_marks`：给一个回复的 JSON，第一行是「从 12-13 18:05 数起，给东家做完 N 件（另有 M 件交差不到一天，K 件被退回）；还没定每级的线」，后面每件一行「12-27 09:10 东家 · 开头四十个字」
- [ ] **Step 2: 跑测试，确认失败**

  Run: `cd rust && cargo test -p rapp-cli host::tests::parse_tally host::tests::tally_lines`
- [ ] **Step 3: 写出来**
- [ ] **Step 4: 跑测试，确认通过**
- [ ] **Step 5: 提交** `feat(cli): rapp host tally`

### Task 4: 每级的线和开关（`host-look`、`.rapp-host/look.json`）

**Files:**
- Create: `rust/service/src/host/look.rs`
- Modify: `rust/service/src/ipc.rs`：`"host_look"`；`OWNER_ONLY` 加 `"host_look_set"`
- Modify: `rust/cli/src/host.rs`：`What::Look(LookCmd)`
- Modify: `rust/cli/src/args.rs`

**Interfaces:**
- Produces:
  - `pub const DOC: &str = "host-look"`：中心文档 `{"night": bool, "lines": [u64;4] | null}`
  - `pub struct Global { pub night: bool, pub lines: Option<Vec<u64>> }`
  - `pub fn parse_global(v: &Value) -> Global`：缺了、坏了一律是 `night: false, lines: None`
  - `pub fn check_lines(v: &[u64]) -> Result<(), &'static str>`：4 个，严格递增，第一个大于 0
  - `pub const FILE: &str = "look.json"`：在 `.rapp-host/` 里，`{"night": bool}`
  - `pub fn host_on(dir: &Path) -> bool`：没有文件、读不了都是 false
  - `pub fn set_host(dir: &Path, on: bool) -> Result<(), String>`
  - `pub async fn global(state) -> Global`：读不到中心服务就是关
  - IPC：
    - `host_look` → `{"ok", "night_all", "night_here", "lines"}`
    - `host_look_set {night_all?: bool, lines?: [..] | null}`：只有东家能改
    - `host_look_here {night: bool}`：本机这位 Host 的开关
- CLI：
  - `rapp host look [--json]`
  - `rapp host look on|off`：本机这位
  - `rapp host look on|off --all`：全局，东家
  - `rapp host look lines 10,30,60,100|off`：东家

- [ ] **Step 1: 写会失败的测试**
  - `global_defaults_off`：`parse_global(&json!(null))` 是关、没有线
  - `lines_must_rise`：`[10,30,60,100]` 可以；`[10,10,60,100]`、`[0,1,2,3]`、三个数都不行
  - `host_switch_defaults_off_and_round_trips`
  - `look_set_is_owner_only`：`OWNER_ONLY.contains(&"host_look_set")`
  - CLI `parse_look`
- [ ] **Step 2: 跑测试，确认失败**
- [ ] **Step 3: 写出来**
  - `host_tally` 的 `lines`、`level` 改读 `look::global`。
  - 开关要等东家点头，CLI 碰到 `owner only` 就说「这一项只有东家能改：请东家在自己的终端里运行」。
- [ ] **Step 4: 跑测试，确认通过；clippy 干净**
- [ ] **Step 5: 提交** `feat(host): 换装的开关和每级的线`

### Task 5: 等级不改变权限，用测试守住

**Files:**
- Modify: `rust/service/src/host/tally.rs`（`mod tests`）

- [ ] **Step 1: 写测试 `no_permission_reads_the_level`**
  - 从 `env!("CARGO_MANIFEST_DIR")` 往上走到 `rust/`，扫所有 `.rs`。
  - 含 `tally::`、`host_tally`、`look::global`、`"level"` 和件数字段的文件，必须在白名单里：
    - `host/tally.rs`、`host/tally_serve.rs`、`host/look.rs`、`host/mod.rs`
    - `ipc.rs`（只许出现在分派那几行）
    - `cli/src/host.rs`、`cli/src/args.rs`
    - `chat/fetch.rs`（`ended_all`）
  - 下面这些地方一个都不许含：`auth/`、`trust_cmd.rs`、`applock`、`origin.rs`、`term_cmd*`、`exec` 权限相关、`rust/term/src/`。
- [ ] **Step 2: 跑它，确认通过；临时在 `trust_cmd.rs` 里加一行 `// tally::`，确认它失败，再删掉**
- [ ] **Step 3: 提交** `test(host): 等级不改变权限`

### Task 6: 三份技能跟着版本装（10.2）

**Files:**
- Create: `integrations/host/rapp-host-look.md`（给自己换装）、`rapp-host-draw.md`（画一身）、`rapp-host-review.md`（把关）
- Modify: `rust/patrol/src/install.rs`：`SKILLS` 改成 `[&str; 7]`，`SHIPPED` 加 3 个摘要；数技能个数的测试改用 `SKILLS.len()`
- Modify: `rust/service/src/host/skills.rs`：测试里的 `4` 改用 `SKILLS.len()`
- Modify: `integrations/host/rapp-host-maze.md`：第 4 节早上那条加换装、升级、卡住的一句
- Modify: `rust/cli/src/host.rs`、`rust/cli/src/doctor.rs`：有写死四个技能名字的地方，照实补上

**写死的**（规格第 10.2 节）：
- 第 3 节不变的东西；等级不改变权限；一天一次、只在梦境里；出图一夜最多三身；每样东西有来由；东家的话比规矩大。
- 「换装：」那句话怎么接。
- 东家的四句话。
- 「今天不换」记在 `lab/look.md`。
- 查数用 `rapp host tally --json`；线读它回的 `lines`、`level`。
- 找出图的照 `rapp who ls --json` 里的 `draw` 职责。
- 角色包交给开窗口那台电脑的 Host，用 `rapp host send`。

**不写死的**：每级多少件、十类的表和图样（读圆桌窗口主题里的文件）。

- [ ] **Step 1: 改测试**
  - `the_skills_say_what_they_must`：三份技能各自含规格第 10.2 节要写死的那几句，比如「等级不改变」「一天最多一次」「最多三身」「来由」「东家的话」「rapp host tally」「draw」。
  - 原有的数个数测试改用 `SKILLS.len()`。
- [ ] **Step 2: 跑 `cargo test -p rapp-patrol install`，确认失败**；`the_skills_are_shipped` 会打出要加的摘要
- [ ] **Step 3: 写三份技能、加摘要**
- [ ] **Step 4: 跑测试，确认通过**

  Run: `cd rust && cargo test -p rapp-patrol && cargo test -p rapp-service host::skills && cargo test -p rapp-cli`
- [ ] **Step 5: 提交** `feat(host): 换装、画一身、把关三份技能随版本装`

### Task 7: 梦境里每晚走一次（10.3）

**Files:**
- Modify: `rust/service/src/host/maze/run.rs`
  - `MazeFile` 加 `#[serde(default)] pub look_on: Option<String>`
  - `Gathered` 和 `Inputs` 加 `look: bool`
  - `gather` 和读 `context` 的那次一起读 `host-look`，再读 `look::host_on(dir)`
- Modify: `rust/service/src/host/maze/decide.rs`：`night_end` 改成 `pub(crate)`；加 `pub fn look_line() -> String`

**Interfaces:**
- Consumes: Task 4 的 `look::parse_global`、`look::host_on`
- Produces: 梦境开始那一步（`Step::Start { kind: Kind::Dream, .. }`），在 `i.look` 为真、`file.look_on` 不是今晚时，在迷宫那句后面多送一句：

  `换装：今晚回顾一次（技能 rapp-host-look），做完或者不换都记一句`

  然后把 `look_on` 设成今晚（`night_end(local, rules).date()`）。小睡不走。

- [ ] **Step 1: 写会失败的测试**（`run.rs` 里的 `mod tests`）
  - `look_goes_once_a_night_in_a_dream`：开着，梦境开始，送出两句；同一晚又开始一次（`night_glance_before_five` 那种），只有迷宫那句
  - `look_off_sends_nothing_more`：`look: false`，只有迷宫那句
  - `look_not_in_a_nap`
  - `old_maze_json_reads`：没有 `look_on` 的旧文件照样读得出来
  - 东家醒着、额度不够时梦境本身就不开始，原有测试已经守住，不另写
- [ ] **Step 2: 跑测试，确认失败**

  Run: `cd rust && cargo test -p rapp-service host::maze`
- [ ] **Step 3: 写出来**
- [ ] **Step 4: 跑测试，确认通过；clippy 干净**
- [ ] **Step 5: 提交** `feat(host): 梦境里每晚叫一次换装回顾，默认关`

### Task 8: 收尾

- [ ] 规格第 13 节补上本计划定下的几条，标【我定的】。
- [ ] 本机跑：`cargo test --workspace --no-fail-fast`；`cargo clippy --workspace --all-targets -- -D warnings`；Windows 交叉 `cargo clippy --target x86_64-pc-windows-gnu --all-targets`（照 `scripts/check-windows.ps1` 的包名）。
- [ ] 对本机 Host 只读跑一次 `rapp host tally`。没装新版本的话，就用 Task 1 的 `tally` 对 `rapp term show` 读出来的时间线跑一个 `#[ignore]` 测试，核对累计数和清单。
- [ ] Windows 包：`git bundle`、`README.md`、`sha256` 放到 `/Users/bruce/rapp/agent/250068177/crew/host-look-win/`。
- [ ] 报告：`/Users/bruce/rapp/agent/250068177/crew/host-look-report.md`。

## 没做、留给以后的

- **Host 改名以后，旧终端也算 Host 的**：要 rapp-term 在历史记录里给 Host 终端打一个标记。本轮不做，命令里写明起点。
- **圆桌、聊天页里点「退回」**：东家选了用一句话退回，这个按钮不做。
- **没有角色的 Host 在夜里换装**：先不开，报东家定。
