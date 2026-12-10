# Host 档案第一期「有名有姓」Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 每台机器上的 Host 有一页档案：名字、头像、入职日、第几版；它这一队的工时、工作量、工资、用满率、在岗，分今天、这一期、累计；命令、别的设备和手机都看得到。

**Architecture:** 档案的设定、日账和考勤的文件格式、3 个时态的汇总、命令的文字，都放进已有的纯逻辑 crate `rapp-patrol`（命令和组件共用，命令不靠服务就能读）。AI 用量组件给任务记 `crew`，并提供「只看这一队」的每天汇总；Host 组件是唯一写日账、心跳和考勤的地方。别的设备和手机走新请求 `host_profile`，回的就是 `rapp host profile --json` 那一份加头像。

**Tech Stack:** Rust（serde_json、chrono 本地日期、tokio 只在 service/cli/hub），Flutter（Dart）。

**Spec:** `docs/superpowers/specs/2026-12-10-rapp-host-profile-p1-design.md`（下称「规格」）。基于 main `acec2910`。

## 规格 §9 的 7 条，在这里定下

| # | 问题 | 定的做法 | 为什么这样满足约束 |
| --- | --- | --- | --- |
| 1 | `crew` 怎么拿到 `host_agent` 和 `by` | **`by`**：AI 用量组件现在扫的就是磁盘上的端点（`rapp_term::pty::local::scan`），回来的 `Status` 里本来就有 `by`，把它带进 `Term` 就行。**`host_agent`**：rapp-term 只在内存里记，不去问它；改由 Host 组件把「我现在管的终端」放进 `State.host_now`（目录、终端名、终端 id），AI 用量组件读这个。判断子终端：`by::owns(t.by, &Caller{dev: 本机 id, term: Host 终端 id}, Some(Host 终端名), parent_gone)`，`parent_gone` = 扫到的终端里没有 `by.term` 那一个 | 不连 rapp-term、不启动工作进程；Host 组件关着时 `host_now` 是空的，谁都不记；「是不是它开的」只调 `by::owns` |
| 2 | 日账的算法放哪个 crate | **文件格式、读写、考勤、3 个时态的汇总、命令的文字** → `rapp-patrol` 新模块 `profile.rs`、`ledger.rs`、`attend.rs`。**「只看这一队」的每天汇总**要读 AI 用量的任务 → 留在 `rapp-service` 的 `ai_usage::store`（`Store::crew_row`）。Host 组件把两边拼成一行，调 `rapp_patrol::ledger` 写 | 命令只依赖 `rapp-patrol`，读 3 个文件，不要服务；写日账、心跳、考勤的代码只在 Host 组件里被调用 |
| 3 | 「在」对上组件里的哪个状态 | `Mem` 里有 `run`（叫这个名字的终端只有 1 个，前台是 Host 的程序）。`at_host` 送任何话之前先要它有，这就是「可以往里送话」。加 `Mem::present() -> bool { self.run.is_some() }`，考勤只用它。停在确认框（`blocked`）、在干活，都还是 `run` 有，算「在」 | 和送话是同一个判断，不另立标准；规格「停在确认框等用户算在」也自然满足 |
| 4 | 旧版读到 `profile` 报错怎么办 | 查过旧版的代码：`rapp-host.json` 读不了时，组件的 `begin` 走 `Begun::Failed`，**只有巡检停**（原因「巡检出错了」，叫醒 Host 一次），开终端、启动 Host、定时送话照常。所以组件起得来，不加兼容层。要用户做的：**退回旧版前删掉 `profile` 那一段**，写进发版说明（Task 8）。Task 4 加一条测试钉住「配置坏了组件照样开 Host」 | 满足「组件不能因此起不来」；做不到不报错的部分写明了要用户做什么 |
| 5 | 头像怎么到别的设备和手机 | 放在 `host_profile` 的回复里：`"avatar": {"tag", "mime", "data"?}`。`tag` 是头像文件字节的 FNV-1a 64 位十六进制。请求带上自己手里那张的 `tag`（`Op::HostProfile { avatar: Option<String> }`），一样就不带 `data`。头像最大 512 KB，base64 后约 683 KB，超过默认的一行 64 KiB，所以 `rapp_net::line` 加 `PROFILE_LINE = 1 MiB`，hub 的 `reply_limit` 和服务转发远端回复的地方对 `HostProfile` 用它 | 走现有的请求通道，不开新连接；没变时只回 `tag` |
| 6 | 「档案」页长什么样 | 见 Task 7。上半部分：一行头像（56）+ 名字 + 「入职 … · 第 N 天」+「第 N 版 · … 起：说明」；下面 4 列的表（项目 / 今天 / 这一期 / 累计），数字列右对齐、等宽数字（`FontFeature.tabularFigures()`）；没有的数显示「—」用次要色，0 照常显示「0」；表下一行注；再往下是最近 14 天。手机 375pt 宽也一屏看完上半部分 | 照规格的 3 条约束 |
| 7 | Windows | 不写 `cfg(windows)` 代码；路径一律 `Path::join`；心跳文件用 `store::write_atomic`（改名失败重试 5 次）；任务的 `cwd` 和 Host 目录比较时 Windows 上不分大小写、两边都去掉末尾的分隔符。合并前在 Windows 机器上跑 `scripts/check-windows.ps1`，并在 Windows 上做验收第 7、8、9 条（Task 8） | Host 组件在 Windows 上支持，心跳和考勤一起能用 |

**另外定下的几处**（规格没说死，实现必须选一个）：

- **掉线不等 3 分钟。** 「心跳断了超过 3 分钟才算断档」只用在**看不见的时候**（组件没在跑：服务停了、组件关了、机器睡了），靠心跳推断。harness 退出这种组件**亲眼看到**的，看到就记 `term`。否则验收第 7 条（组件几十秒内把 harness 重新运行）永远记不上。
- **机器睡眠算停工。** 组件一直在跑，但两次看之间隔了超过 3 分钟（睡眠、挂起），这段记 `service`，`back` 是 `start`。
- **入职日、版本日不能晚于今天。** 验收第 2 条「入职日改成明天」要被拒，规格 §4.1 的检查表里没列，这里补上。同一天可以有 2 版（`since` 相等允许）。
- **头像文件的问题不让配置失败。** 路径写法（绝对路径、`..`）在解析时拒；文件不在、超过 512 KB、不是 PNG/JPEG（看文件头）→ 当作没有头像，档案里多一项 `avatar_problem` 说明原因。巡检不因为头像停。
- **日账多久算一次。** 规格写「每轮巡检重算一次」，但巡检可以关着。改成：Host 组件每次看（30 秒）时，距上次写超过 5 分钟就算一次；每轮巡检结束后也算一次；过零点后的第一次看，先把昨天那行最后算一次。
- **哪一行还能改。** 一行的 `at` 晚于它那天的结束，就是定下了，以后不再改（验收第 11 条）。服务停了几天再起来，中间缺的天补成普通行（工时照 AI 用量算，`up_min` 是 0，断档照考勤算）。
- **补记只补日账开始以前。** 「日账开始」= `days.jsonl` 里第一行不带 `backfilled` 的日期（没有就是今天）。只把 `last` 早于这一天、`crew` 为空、`cwd` 就是 Host 目录的任务标成 `self`；只补 `[入职日, 日账开始)` 里还没有行的天。日账开始以后不按目录猜，守住「分不清就不记」。用户把入职日改早，下次组件启动会再补，不用另存标记。
- **工作量不看套餐。** 日账里的 `usd` 是按官网 API 价折算的原始数，不管 AI 用量设置里的套餐是 `api` 还是 `none`。
- **工资的换算。** 开着的订阅的 `monthly_fee` 用 `price::per_usd` 换成美元，相加，除以这天所在月的天数。AI 用量组件关着（读不到设置）时，`fee_usd` 和工作量那几项都不写，档案显示「—」，不是 0。
- **名字的兜底。** 没写 `profile.name` 时：服务里用 Host 组件设置里的 `name`；命令先问本机服务的 `components`（2 秒），问不到就用 `host`。`rapp host init` 写 `profile.name` 也用这个名字。
- **谁能取 `host_profile`。** 规格说「拿着同一把钥匙的设备」：用 `ai_usage_tasks` 那个 `trusted` 判断（key-trusted）。本机 IPC 照常可取。
- **生成的头像。** 只在界面上画：名字的第一个字（拉丁字母转大写），底色 `HSL(FNV-1a(名字) % 360, 45%, 45%)`，白字。命令不画头像。

## Global Constraints

- 照仓库 `CLAUDE.md` 的功能 session 规矩：在 `.worktrees/host-profile-p1`（分支 `feat/host-profile-p1`）里做；完成后合并到本机 main（`merge: Host 档案第一期（feat/host-profile-p1）`）；不改版本号、不打 tag、不 push。
- **执行前先确认 Mac 的负载限制**：记忆里 2026-12-09 用户说过「不编不测，等通知」。没解除就停下问。解除后构建一律 `nice -n 19`，最多同时 1–2 个，共用 `CARGO_TARGET_DIR=/Users/bruce/git/rapp/rust/target`。Flutter 在 `~/development/flutter/bin`。
- 文件名：`rapp-host.json` 里的 `profile`；`.rapp-host/days.jsonl`、`.rapp-host/attendance.jsonl`、`.rapp-host/beat`。
- 限制：`name` 最多 40 个字；`note` 最多 60 个字；`versions` 最多 50 条；头像 PNG 或 JPEG，不超过 512 KB（524288 字节），Host 目录里的相对路径。
- 时间：心跳每分钟；断了超过 3 分钟才算断档（只用于推断，见上）；日期一律本地日期 `YYYY-MM-DD`。
- 日账永不清；写法照 `.rapp-host/` 别的文件：`rapp_patrol::store::write_atomic`。
- 在岗占比 = `up_min` ÷（`up_min` + `service` + `term`），`off` 不进分母。
- `crew` 值只有 `"self"` 和 `"child"`，记上就不改。
- 不写 `cfg(windows)` 代码。界面文字照 `CLAUDE.md`「写给用户看的文字」。
- `rust/net` 的 `Op` 加变体要给旧对端留路：对端回 `unknown op` 时，界面写「那台设备的 rApp 版本太旧」。

## Review Focus

1. **机器睡了一夜。** Mac 合盖，服务进程被挂起，不是停了也不是关了组件。醒来后这段应记成停工（`service`），不能因为「服务启动时间早于心跳」被当成「你关的」从分母里拿掉。→ Task 3 测 `sleep_inside_a_run_is_service`。
2. **AI 用量组件关着，或者还在第一遍读日志。** 日账那几项应该是「没有」，档案显示「—」，不是 0 也不是报错；用满率也是「—」。→ Task 2 测 `no_work_numbers_show_dash`、Task 4 测 `ledger_without_ai_usage_has_attendance_only`。
3. **Host 目录的写法和任务里的 `cwd` 不一样。** 末尾带分隔符、Windows 上大小写不同。补记应照样认出来。→ Task 3 测 `same_dir_ignores_trailing_separator_and_case_on_windows`。
4. **用户手改坏了 `days.jsonl` 或 `attendance.jsonl` 的某一行。** 命令和组件跳过读不了的行，照样出档案、照样往下写，不清掉别的行。→ Task 2 测 `bad_lines_are_skipped_and_kept`。
5. **头像有问题**（文件删了、太大、其实是 GIF）。档案照出，没有头像，说清原因；巡检不停。→ Task 1 测 `avatar_problems_do_not_fail_the_config`。

---

### Task 1: `rapp-host.json` 的 `profile`

**Files:**
- Create: `rust/patrol/src/profile.rs`
- Modify: `rust/patrol/src/config.rs`（`Config` 加字段、`parse` 认 `profile`、`default_json` 带上）、`rust/patrol/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub struct Profile { pub name: Option<String>, pub since: Option<NaiveDate>, pub avatar: Option<String>, pub versions: Vec<Version> }`；`pub struct Version { pub since: NaiveDate, pub note: String }`（都 `Debug, Clone, PartialEq`）
  - `Profile::parse(v: &Value, today: NaiveDate) -> Result<Profile, String>`
  - `Config.profile: Option<Profile>`；`Config::parse(v)` 用 `Local::now().date_naive()` 调 `Profile::parse`；新加 `Config::parse_at(v, today)` 给测试
  - `Config::default_json_with(name: &str, today: NaiveDate) -> String`（带 `"profile": {"name", "since"}`）；`default_json()` 不变
  - `Profile::period_from(&self) -> Option<NaiveDate>`：最后一条 `versions` 的 `since`，没有版本就是 `since`
  - `pub struct Avatar { pub tag: String, pub mime: &'static str, pub bytes: Vec<u8> }`；`profile::avatar(dir: &Path, p: &Profile) -> Result<Option<Avatar>, String>`（Err 是 `avatar_problem` 的文字）
  - `profile::tag(bytes: &[u8]) -> String`：FNV-1a 64，16 位小写十六进制
  - 常量 `NAME_MAX = 40`、`NOTE_MAX = 60`、`VERSIONS_MAX = 50`、`AVATAR_MAX = 524_288`

- [ ] **Step 1: 写失败的测试**（`profile.rs` 里 `#[cfg(test)]`，`today = 2026-12-10`）
  - `profile_reads_all_fields`：规格 §4.1 的例子读出 `name == "Taichi Mori"`、`since == 2026-12-04`、2 条版本、`period_from() == 2026-12-07`
  - `profile_refuses`：每一条各自 `is_err()`，错误文字含字段名：`since: "2026/12/04"`、`since: "2026-12-11"`（明天）、版本顺序写反、第一条版本 `2026-12-03` 早于入职日 `2026-12-04`、`avatar: "/x.png"`、`avatar: "../x.png"`、`name` 41 个字、`note` 61 个字、51 条版本、`profile.zq`、`versions[0].zq`
  - `same_day_versions_are_fine`：两条 `since` 都是 `2026-12-07` 通过
  - `no_since_no_versions_has_no_period`：`{"name":"x"}` → `period_from() == None`；只有 `since` → `period_from() == since`
  - `avatar_problems_do_not_fail_the_config`：`Config::load` 都是 Ok；`avatar()` 对不存在的文件、524289 字节的 PNG、以 `GIF89a` 开头的文件各返回 Err；对一个真 PNG 头（`\x89PNG\r\n\x1a\n`）返回 `mime == "image/png"`、`tag.len() == 16`；JPEG 头 `FF D8 FF` → `"image/jpeg"`
  - `default_json_with_has_profile`：读回来 `profile.name == "host"`、`since == today`
  - config.rs 原有的 `config_defaults_and_unknown_field` 保持通过（没有 `profile` 时 `Config.profile == None`）

- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-patrol profile`，确认失败（`Profile` 未定义）
- [ ] **Step 3:** 实现。日期用 `NaiveDate::parse_from_str(s, "%Y-%m-%d")`；字数用 `chars().count()`；头像路径复用 `config::rel`
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-patrol` 全过；`cargo clippy -p rapp-patrol --all-targets -- -D warnings`
- [ ] **Step 5:** 提交 `feat(host): rapp-host.json 的 profile：名字、入职日、头像、版本`

### Task 2: 日账、考勤文件和 3 个时态的汇总

**Files:**
- Create: `rust/patrol/src/ledger.rs`（`days.jsonl`、`attendance.jsonl`、`beat` 的格式和读写）、`rust/patrol/src/summary.rs`（`build` 和 `text`）
- Modify: `rust/patrol/src/lib.rs`

**Interfaces:**
- Consumes: Task 1 的 `Profile`、`profile::avatar`、`Config::load`
- Produces:
  - `pub struct DayRow`（serde，字段照规格 §4.3，全部 `Option` 的除了 `date` 和 `at`）：`date: String, work_min, busy_min, self_min, tasks: Option<u64>, tokens: Option<u64>, usd: Option<f64>, by_model: Option<BTreeMap<String,f64>>, partial: bool(skip if false), fee_usd: Option<f64>, device_usd: Option<f64>, up_min: Option<u64>, down_min: Option<Down>, backfilled: bool(skip if false), at: u64`；`pub struct Down { pub service: u64, pub term: u64, pub off: u64 }`
  - `pub enum Why { Service, Off, Term }`、`pub enum Back { Rapp, Start }`（serde 小写）；`pub struct Gap { pub from: u64, pub to: Option<u64>, pub why: Why, pub back: Option<Back> }`
  - `ledger::days(dir) -> Vec<DayRow>`、`ledger::gaps(dir) -> Vec<Gap>`：跳过读不了的行
  - `ledger::upsert_day(dir, row: &DayRow) -> Result<bool, String>`：同日期的行已「定下」（`at >= 那天结束的时刻`）就不改、返回 false；写的时候原样保留读不了的行
  - `ledger::open_gap(dir, g: &Gap)`（追加一行）、`ledger::close_gap(dir, to: u64, back: Back)`（改最后一行没有 `to` 的那条）
  - `ledger::down_in(gaps: &[Gap], day: NaiveDate, now: u64) -> Down`：按本地日切开，没 `to` 的算到 `now`
  - `ledger::day_end(day: NaiveDate) -> u64`（本地时区）
  - `summary::build(dir: &Path, today: NaiveDate, now: u64, fallback_name: &str) -> Result<Value, String>`：没有配置时 Err 是 `NO_CONFIG`
  - `summary::text(v: &Value) -> String`

`build` 的 JSON（命令的 `--json`、服务的 `host_profile` 都是它，界面按它画）：

```json
{"name":"Taichi Mori","named":true,"since":"2026-12-04","day":7,
 "version":{"n":2,"since":"2026-12-07","note":"换成 Fable 5.2"},
 "avatar":{"tag":"…","mime":"image/png"},"avatar_problem":null,
 "ledger":true,"at":1796870400,
 "today":{…},"period":{…},"total":{…},
 "recent":[{"date":"2026-12-10","up_pct":98,"work_min":412,"usd":41.3}]}
```

每个时态：`{"days":4,"up_pct":91,"drops":1,"drops_back":1,"work_min":1890,"busy_min":1092,"sent_pct":64,"usd":182.0,"partial":false,"fee_usd":25.8,"fill":7.1,"device_fill":9.8}`。没法算的是 `null`：没有入职日 → `total` 是 `null`、`day` 是 `null`；没有 `period_from` → `period` 是 `null`；某几天没有工作量 → 只加有的天，一天都没有 → `usd: null`；`fee_usd` 为 0 或没有 → `fill: null`；`work_min` 为 0 → `sent_pct: null`。`drops` = `why == term` 且 `from` 落在这段里的断档数，`drops_back` 是其中 `back == rapp` 的。`recent` 最多 14 行，新的在前。`avatar` 在这里不带 `data`（服务回复时再加，Task 6）。

- [ ] **Step 1: 写失败的测试**（tempdir；手写 `days.jsonl`/`attendance.jsonl`）
  - `upsert_keeps_settled_rows`：昨天的行 `at` 晚于昨天结束 → `upsert_day` 返回 false 且文件不变；今天的行被替换
  - `bad_lines_are_skipped_and_kept`：中间插一行 `{nope`，`days()` 读出另外 2 行；`upsert_day` 后那一行还在文件里
  - `gap_open_then_close`：`open_gap` 后最后一行没有 `to`；`close_gap(t, Rapp)` 后有 `to == t`、`back == "rapp"`
  - `down_splits_at_midnight`：23:50 到次日 00:20 的 `term` 断档 → 前一天 `term == 10`、后一天 `term == 20`；没 `to` 的算到 `now`
  - `tenses_add_up`：入职 12-04、版本 12-04 和 12-07、12-04…12-10 每天一行 → `day == 7`、`version.n == 2`、`period.days` 只数 12-07 起有 `up_min > 0` 的天、`total.work_min` 是 7 行相加；`up_pct` 按 `up/(up+service+term)`，`off` 不进分母（例：up 90、service 5、term 5、off 100 → 90）
  - `fill_is_usd_over_fee`：`usd 41.3`、`fee_usd 6.45` → `fill` 四舍五入一位是 6.4；`device_fill` 用 `device_usd`
  - `no_work_numbers_show_dash`：一行只有 `up_min` → `today.usd`、`today.fill`、`today.sent_pct` 是 `null`；`text()` 里那几格是「—」，`掉线` 那格是「0」
  - `no_profile_uses_fallback_name`：没有 `profile` → `name == "host"`（传进去的）、`named == false`、`total == null`；`text()` 有「入职日没写」
  - `no_ledger_says_so`：有配置没日账 → `ledger == false`；`text()` 有「还没有日账」
  - `text_matches_spec_layout`：用规格 §4.6 的数造日账，`text()` 的表头是 `今天 / 这一期 / 累计`，有「派出去的」「整台设备」两行，最后一行是「数算到 HH:MM。工资是这台设备订阅的全部月费，没有按 Host 和你拆。」；钱：不到 100 留一位小数，100 及以上取整（`≈$41.3`、`≈$182`、`$25.8`）；工时一位小数加 `h`；倍数「6.4 倍」
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-patrol ledger summary`，确认失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `cargo test -p rapp-patrol` 全过；clippy
- [ ] **Step 5:** 提交 `feat(host): Host 的日账、考勤文件和档案汇总`

### Task 3: 考勤的判断（纯逻辑）

**Files:**
- Create: `rust/patrol/src/attend.rs`
- Modify: `rust/patrol/src/lib.rs`

**Interfaces:**
- Consumes: Task 2 的 `Gap`、`Why`、`Back`、`ledger::open_gap/close_gap`
- Produces:
  - `pub struct Attend`；`Attend::start(dir: &Path, minute: u64, svc_started: u64, now: u64) -> Attend`：读 `beat` 的修改时间和内容、读最后一条断档
  - `Attend::look(&mut self, dir: &Path, now: u64, present: bool, held_off: bool) -> Result<(), String>`
  - `Attend::up_min(&self, day: &str) -> Option<u64>`（今天和昨天）
  - `beat` 文件内容 `{"day":"2026-12-10","up_s":24720}`，修改时间就是心跳
  - `pub fn same_dir(a: &Path, b: &str) -> bool`（给 Task 4 补记用；放这里是因为要跟 Windows 规则一起测）

规则（`minute` 是一分钟多少秒，测试里调小；`BEAT = 1×minute`，`GAP = 3×minute`）：

| 时机 | 情况 | 做什么 |
| --- | --- | --- |
| `start` | 有心跳，`now - 心跳 > GAP`，最后一条断档已经写完 | 开一条：`from = 心跳`，`why = service`（`svc_started > 心跳`）否则 `off` |
| `start` | 最后一条断档还没写完 | 接着用它，不另开 |
| `start` | 没有心跳文件 | 什么都不记（第一次） |
| `look` | 这一轮运行里，离上次看超过 `GAP` | 先补一条 `service`：`from = 上次心跳`、`to = now`、`back = start`（睡眠） |
| `look` | `present`，有没写完的断档 | 写完：`to = now`，`back` = 这是这一轮的第一次看 ? `start` : `rapp` |
| `look` | `present` | 离上次心跳 ≥ `BEAT` 就写 `beat`；和上一次看都在，就把间隔（最多 2×`BEAT`）加进当天的 `up_s` |
| `look` | 不 `present`，没有没写完的断档 | 开一条：`from = 上次心跳`（没有就 `now`），`why = off`（`held_off`，启动检查没过）否则 `term` |

- [ ] **Step 1: 写失败的测试**（`minute = 1`，时间用整数秒）
  - `short_service_restart_is_not_a_gap`：心跳在 100，`svc_started = 150`，`start(now=160)` → 没有新行
  - `long_service_stop_is_service`：心跳 100、`svc_started = 400`、`now = 410` → 一行 `why service`、`from 100`；第一次 `look(present)` → `back start`
  - `component_off_is_off`：心跳 100、`svc_started = 50`、`now = 400` → `why off`
  - `harness_exit_is_term_back_rapp`：`look(present)`×2 后 `look(!present)` → 开 `term`；再 `look(present)` → `back rapp`（不等 3 分钟）
  - `allow_all_is_off`：`look(!present, held_off=true)` → `why off`
  - `sleep_inside_a_run_is_service`：`look` 在 100，下一次在 1000 → 一条 `service`、`from = 100`、`to = 1000`、`back start`
  - `up_counts_present_time`：每 30 秒 `look(present)` 共 10 次 → `up_min(今天) == Some(4)`（270 秒）
  - `up_survives_restart_same_day`：写过 `beat` 后重新 `start`，`up_s` 接着加
  - `same_dir_ignores_trailing_separator_and_case_on_windows`：`/h/agent/5/` 和 `/h/agent/5` 相同；`cfg!(windows)` 时 `C:\H` 和 `c:\h` 相同，否则 `/H` 和 `/h` 不同
- [ ] **Step 2:** 跑，确认失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `cargo test -p rapp-patrol` 全过；clippy
- [ ] **Step 5:** 提交 `feat(host): Host 的心跳和考勤判断`

### Task 4: AI 用量给任务记 `crew`，按这一队汇总

**Files:**
- Modify: `rust/service/src/ai_usage/store.rs`（`Task.crew`、`Store::crew_row`、`Store::mark_self`）、`rust/service/src/ai_usage/mod.rs`（`Term.by`、`match_terms`、`host_day`）、`rust/service/src/host/mod.rs`（`HostNow`）、`rust/service/src/state.rs`（`host_now`、`started_at`）

**Interfaces:**
- Consumes: `rapp_term::by::{owns, Caller, By}`、`rapp_patrol::attend::same_dir`
- Produces:
  - `#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)] pub enum Crew { #[serde(rename = "self")] Own, #[serde(rename = "child")] Child }`；`Task.crew: Option<Crew>`（`skip_serializing_if = "Option::is_none"`）；`Task::json` 多 `"crew"`
  - `pub struct HostNow { pub dir: PathBuf, pub name: String, pub term: Option<String> }`；`State.host_now: Mutex<Option<HostNow>>`；`State.started_at: u64`（`State` 建的时候的 Unix 秒）
  - `match_terms(store, terms, host: Option<(&str /*dev*/, &HostNow)>, now) -> BTreeMap<String, String>`：原来的 `live` 和标签不变，多记 `crew`
  - `pub struct CrewDay { pub work_min: u64, pub busy_min: u64, pub self_min: u64, pub tasks: u64, pub tokens: u64, pub usd: f64, pub by_model: BTreeMap<String, f64>, pub partial: bool }`；`Store::crew_row(&self, d: &str) -> Option<CrewDay>`：和 `Store::row` 同一个算法，多一道「只看 `crew` 有的」；把 `row` 里的循环抽成 `fn sum_day(&self, d, keep: impl Fn(&Task) -> bool)` 两边共用
  - `Store::mark_self(&mut self, dir: &Path, before: i64) -> usize`
  - `pub struct HostDay { pub crew: Option<CrewDay>, pub fee_usd: Option<f64>, pub device_usd: Option<f64> }`；`ai_usage::host_day(shared: &Shared, d: &str) -> Option<HostDay>`：store 没加载时 None；工资照「另外定下的几处」算；`device_usd` 是 `daily[d]` 各 provider 的 `usd` 相加

`crew` 的判定（每 30 秒 `match_terms` 时，只对 `crew` 还是空的任务）：

1. `host` 是 None 或 `host.term` 是 None → 跳过。
2. 候选 = 目录相同、前台程序对得上的**所有**终端（原来只取第一个）。
3. 每个候选：`id == host.term` → `Own`；`by::owns(t.by.as_ref(), &Caller{dev, term: host.term}, Some(&host.name), parent_gone)` → `Child`；否则 None。`parent_gone` = 扫到的终端里没有 `by.term`。
4. 候选全都一样且是 Some → 记上；不一样或都是 None → 不记。

- [ ] **Step 1: 写失败的测试**（`ai_usage/mod.rs` 和 `store.rs` 的 `#[cfg(test)]`）
  - `crew_self_child_other`：Host 终端 `term:pty:h` 目录 `/h`；子终端 `by = {dev:"d1", term:"term:pty:h", name:"host"}` 目录 `/w`；用户终端目录 `/u` → 3 个任务的 `crew` 分别是 `self`、`child`、无
  - `crew_child_after_host_reopened`：`by.term` 是已经不在的 `term:pty:old`、`by.name == "host"`，Host 现在是 `term:pty:h` → `child`
  - `crew_unclear_is_not_recorded`：`/w` 里有子终端和用户终端都跑 `claude` → 新任务不记；之前已记 `child` 的任务还是 `child`
  - `crew_needs_the_component`：`host = None` → 都不记
  - `crew_sticks`：记上后终端没了、`host` 变 None，再跑 `match_terms` → 不变；存盘再读回来还在
  - `crew_row_counts_only_the_crew`：照 `busy_is_the_union_and_work_is_the_sum` 造 3 个任务，2 个有 `crew`（1 个 `self`）→ `tasks 2`、`self_min` 是 `self` 那个的工时、`busy_min` 是并集；有一个没有价格的模型 → `partial`
  - `mark_self_only_before_the_ledger`：`cwd` 是 Host 目录的 2 个任务，一个 `last` 早于 `before`、一个晚于 → 只标前一个；已有 `crew` 的不动
  - `fee_follows_monthly_fee`：claude 开着、月费 200 USD，12 月 → `fee_usd == 200/31`（四位小数）；关着的订阅月费不算；月费清掉 → `fee_usd == None`；CNY 月费按 `per_usd` 换算
  - 原有 `a_task_takes_its_terminals_label` 照样通过
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service ai_usage`，确认失败
- [ ] **Step 3:** 实现。`terms()` 里带上 `s.by.clone()`；`run()` 里取 `state.host_now` 和 `state.cfg.lock().unwrap().id`
- [ ] **Step 4:** `cargo test -p rapp-service ai_usage` 全过；clippy `-p rapp-service`
- [ ] **Step 5:** 提交 `feat(ai_usage): 任务记 crew，按 Host 这一队汇总`

### Task 5: Host 组件写心跳、考勤、日账，补记

**Files:**
- Modify: `rust/service/src/host/component.rs`、`rust/service/src/host/plan.rs`（`Mem::present`）
- Create: `rust/service/src/host/ledger.rs`（组件这边拼行、补记、补缺的天）
- Test: `rust/service/src/host/plan.rs` 的 tests、`rust/testkit/tests/host_component.rs`

**Interfaces:**
- Consumes: Task 2 的 `ledger::*`、Task 3 的 `Attend`、Task 4 的 `HostNow`、`host_day`、`Store::mark_self`、`State.started_at`
- Produces:
  - `Mem::present(&self) -> bool`
  - `host::ledger::write(state: &State, dir: &Path, attend: &Attend, now: u64)`：今天的行，加上「还没定下」的更早的行；从最后一行到今天中间缺的天补成普通行
  - `host::ledger::backfill(state: &State, dir: &Path, profile: &Profile, now: u64)`
  - 组件运行时 `state.host_now` 有值：开始时 `{dir, name, term: None}`；`mark_host` 成功后填 `term`；运行结束（`unmark` 那里）置 None

在 `Host::look` 里的顺序：`mem.see` 之后 → `attend.look(present = mem.present(), held_off = checked 是 AllowAll)` → 到点就 `ledger::write`。组件开始时 `Attend::start(dir, opts.minute, state.started_at, now)`，然后读一次配置，有 `profile.since` 就 `backfill`。这些都走 `off_thread`（磁盘慢不卡看）。

- [ ] **Step 1: 写失败的测试**
  - plan.rs：`present_follows_the_host_run`：`host("idle")` → true；`host("blocked")` → true；`prompt()` → false；`vim()`（Host 开的编辑器）在 `host` 之后 → 还是 true；两个同名终端 → false
  - ledger.rs：`ledger_without_ai_usage_has_attendance_only`：`state.ai_usage` 是 None → 今天的行只有 `up_min`、`down_min`、`at`
  - ledger.rs：`missing_days_are_filled`：最后一行是 3 天前 → 补出中间 2 行，`up_min == 0`
  - ledger.rs：`backfill_rows_are_marked`：入职日 5 天前、任务 `cwd` 是 Host 目录 → 5 天前到昨天每行 `backfilled: true`、`self_min == work_min`、没有 `up_min`；再跑一次，行不变
  - testkit `host_component.rs`：`bad_rules_file_still_starts_the_host`：`rapp-host.json` 里放 `{"zq": 1}`，开 `patrol` → 组件照样开出 Host 终端，原因是「巡检出错了…」（钉住 §9 第 4 条的结论）
  - testkit：`attendance_term_back_rapp`（`minute` 调小）：Host 脚本退出 → 组件重新运行后 `attendance.jsonl` 多一行 `why term`、`back rapp`；`days.jsonl` 今天那行有 `down_min.term > 0`
  - testkit：`component_off_is_off`：关组件 4 个 `minute` 再开 → 多一行 `why off`
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-service host`、`cargo test -p rapp-testkit --test host_component`，确认失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** 两条命令全过；`cargo clippy --workspace --all-targets -- -D warnings`
- [ ] **Step 5:** 提交 `feat(host): Host 组件记心跳、考勤和日账，补记入职以来的天`

### Task 6: `rapp host profile`、`init` 写 `profile`、请求 `host_profile`

**Files:**
- Modify: `rust/cli/src/host.rs`（`What::Profile`、`init`）、`rust/cli/src/args.rs`（用法）、`rust/patrol/src/round.rs`（`init` 多收一个名字）
- Modify: `rust/net/src/msg.rs`（`Op::HostProfile { #[serde(default)] avatar: Option<String> }`）、`rust/net/src/line.rs`（`PROFILE_LINE`）
- Create: `rust/service/src/host/serve.rs`（`reply`）
- Modify: `rust/service/src/peer.rs`（路由）、`rust/service/src/ipc.rs`（`host_profile`，带 `device` 时转给那台）、服务读远端回复的地方对 `HostProfile` 用 `PROFILE_LINE`
- Create: `rust/hub/src/host_profile.rs`；Modify: `rust/hub/src/lib.rs`（命令表加 `host_profile`）、`rust/hub/src/link.rs`（`reply_limit`）

**Interfaces:**
- Consumes: Task 2 的 `summary::build/text`、Task 1 的 `profile::avatar`、`State.host_now`
- Produces:
  - `round::init(dir, rows, name: &str, today: NaiveDate)`：新写的配置用 `Config::default_json_with`，已有的不动
  - `host::serve::reply(state: &State, have: Option<&str>) -> Value`：组件关着 → `components::off_reply("host")`；`host_now` 是 None → `err("no data")`；否则 `build(dir, today, now, name)` 加 `"ok": true`，有头像时 `avatar.data`（base64）只在 `have` 不等于 `tag` 时带
  - IPC：`{"cmd":"host_profile","avatar"?:tag,"device"?:name}`；hub：`{"cmd":"host_profile","id","avatar"?}` → `{"event":"host_profile","id",...}`

- [ ] **Step 1: 写失败的测试**
  - cli：`parse_commands` 加 `profile`、`profile --json --dir x`、`profile zq`（多写了）；`the_usage_has_the_host_lines` 有 `rapp host profile`
  - patrol：`init_writes_profile`：新目录 → `profile.name == "work"`、`since == today`；已有配置 → 文件一字不变
  - service：`host_profile_off_and_avatar_once`（`host/serve.rs`）：组件关 → `component_off`；开着、有头像 → 第一次有 `data`，带上那个 `tag` 再要 → 没有 `data`
  - net：`Op::HostProfile` 序列化往返；`PROFILE_LINE >= 4 * AVATAR_MAX / 3 + 64 * 1024`
  - hub：`reply_limit(&Op::HostProfile{avatar: None}) == PROFILE_LINE`
  - peer：不是 key-trusted 的设备要 → `not trusted` 那个拒绝（照 `ai_usage_tasks` 的现有测试写法）
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-cli -p rapp-patrol -p rapp-net -p rapp-hub`、`cargo test -p rapp-service host::serve`，确认失败
- [ ] **Step 3:** 实现。`rapp host profile`：没有 `rapp-host.json` → 退出码 2（照 `fail_of`）；名字兜底先问 IPC `components`（2 秒），问不到用 `host`
- [ ] **Step 4:** 全过；`cargo clippy --workspace --all-targets -- -D warnings`
- [ ] **Step 5:** 提交 `feat(host): rapp host profile 和 host_profile 请求`

### Task 7: 「档案」页和卡片上的头像

**Files:**
- Create: `gui/lib/host_profile_model.dart`、`gui/lib/ui/host_avatar.dart`、`gui/lib/ui/host_profile_page.dart`
- Modify: `gui/lib/ui/host_badge.dart`（可点、有头像时换成头像）、`gui/lib/service_client.dart`（`hostProfile`）、`gui/lib/hub_client.dart`（`hostProfile`）、`gui/lib/ui/local_terms.dart`、`gui/lib/ui/devices_tab.dart`、`gui/lib/phone/widgets.dart`、`gui/lib/phone/home_screen.dart`
- Test: `gui/test/host_profile_model_test.dart`、`gui/test/host_profile_page_test.dart`、`gui/test/host_badge_test.dart`

**Interfaces:**
- Consumes: Task 2 的 JSON、Task 6 的 IPC/hub 命令
- Produces:
  - `class HostProfile { String name; bool named; String? since; int? day; HostVersion? version; String? avatarTag; String? avatarProblem; bool ledger; int at; HostTense today; HostTense? period; HostTense? total; List<HostDay> recent; static HostProfile fromJson(Map) }`；`HostTense` 每项是可空的 `num?`（`null` = 「—」）
  - `class HostProfiles extends ChangeNotifier`：按设备 id 存 `HostProfile` 和头像字节（按 `tag`）；`Future<void> load(String deviceId)`；卡片出现时最多 10 分钟取一次，打开档案页时取一次
  - `HostAvatar(name: String, bytes: Uint8List?, size: double)`：没字节就画生成的
  - `HostBadge({String? deviceId})`：有档案且有头像 → 20 的圆头像，否则原来的「Host」字；点了 → `HostProfilePage`
  - `HostProfilePage(deviceId)`

页面（照 §9 第 6 条）：
- 第一行：头像 56、名字（`titleLarge`）；第二行「入职 2026-12-04 · 第 7 天」或「入职日没写」；第三行「第 2 版 · 2026-12-07 起：换成 Fable 5.2」
- 表：行名 出勤、掉线、工时、忙碌时长、派出去的、工作量、工资、用满率、整台设备；列 今天、这一期、累计；没有「累计」就只有 2 列
- 表下：「数算到 10:15。工资是这台设备订阅的全部月费，没有按 Host 和你拆。」
- 再往下「最近 14 天」：日期、在岗、工时、工作量
- 出错：组件关着 →「这台设备的 Host 没打开」；旧版本 →「那台设备的 rApp 版本太旧，升级后才看得到档案」；离线 →「那台设备不在线」

- [ ] **Step 1: 写失败的测试**
  - `host_profile_model_test`：`null` 读成 null、`0` 读成 0；`total: null` → `total == null`
  - `host_profile_page_test`：给 §4.6 的数 → 找得到「Taichi Mori」「第 7 天」「6.4 倍」；没有工作量的格子是「—」，`drops 0` 的格子是「0」；数字格 `Text.textAlign == TextAlign.right`；`total == null` 时没有「累计」列；在 375×667 的屏幕上，表的最后一行（整台设备）在一屏之内
  - `host_badge_test`：没档案 → 找到 `Key('host-badge')` 的「Host」字；有带头像的档案 → 找到 `HostAvatar`、没有「Host」字；点了 → 推出 `HostProfilePage`
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/host_profile_model_test.dart test/host_profile_page_test.dart test/host_badge_test.dart`，确认失败
- [ ] **Step 3:** 实现；4 处卡片把 `HostBadge()` 换成 `HostBadge(deviceId: …)`
- [ ] **Step 4:** 上面 3 个测试过；`flutter analyze` 0 问题；`flutter test` 全量过
- [ ] **Step 5:** 提交 `feat(gui): Host 的档案页，卡片上换成头像`

### Task 8: 跟着改的文档、Windows 门禁、验收清单

**Files:**
- Modify: `docs/superpowers/specs/2026-12-10-rapp-host-cli-design.md`（§4 配置表加 `profile`；§5 状态目录表加 `days.jsonl`、`attendance.jsonl`、`beat`；§6 命令表加 `profile`）
- Modify: `docs/superpowers/specs/2026-12-01-rapp-device-tokens-design.md`（§9.1 任务加 `crew`）
- Modify: `integrations/host/rapp-host-patrol.md`、`integrations/host/rapp-host-dispatch.md`（加一句：`.rapp-host/` 和 `rapp-host.json` 的 `profile` 不许改；想看自己的档案运行 `rapp host profile`）
- Modify: `tasks/todo.md`（「未经实机验证」下新开一节）

- [ ] **Step 1:** 改上面 3 份文档和 2 份 Host 说明
- [ ] **Step 2:** `cargo test -p rapp-patrol`（`install` 的测试会读 `integrations/host/`，确认没坏）
- [ ] **Step 3:** `tasks/todo.md` 新节「Host 档案第一期（feat/host-profile-p1，2026-12-10）」，逐条抄规格 §7 的 14 条验收，加上：
  - Windows 机器上过 `scripts/check-windows.ps1`，并做第 7、8、9 条
  - 用户这台 Mac 手动加 `profile`（Taichi Mori、2026-12-04、版本照实写），看第 13 条补记
  - 给发版 session 的两条发版说明（照 `CLAUDE.md` 写给用户看的文字）：「想让 Host 有名字和入职日：在 Host 目录的 rapp-host.json 里加一段 profile，写法见 rapp host profile 的说明」单独一条；「退回旧版前，先删掉 rapp-host.json 里的 profile，不然巡检会停」放最后
- [ ] **Step 4:** 提交 `docs(host): Host 档案第一期跟着改的规格、Host 说明和验收清单`
- [ ] **Step 5:** 合并前：`git merge main` 到分支；完整门禁（`cargo test --workspace --no-fail-fast`、clippy `-D warnings`、`flutter analyze` + `flutter test`）；Windows 门禁过了再在 main 上 `git merge --no-ff feat/host-profile-p1`
