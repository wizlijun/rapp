# 能力目录（rapp who）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 中心服务加一块 `who`（能力目录），每个 Host 写自己的职责、服务和范围，别的 Host 用 `rapp who` 查、用 `rapp host send` 托活；巡检核对服务活着没有；rApp 里有只读的目录页，Host 设置页能改范围。

**Architecture:** 规则和格式放进新 crate `rapp-who`（id、记录核对、`ls` 的文字），中心服务、CLI、本机服务共用。中心服务的 `who` 块一个只追加文件存所有版本。CLI 直接连中心服务读写；核对和扫端口在本机服务里做，巡检每轮调同一段。范围的原文在 `CORE.md` 的「## 范围」，由 `rapp_patrol::scope` 读写，本机服务抄进目录。

**Tech Stack:** Rust（hyper、tokio、serde_json），Flutter / Dart。

**Spec:** `docs/superpowers/specs/2026-12-14-rapp-who-directory-design.md`（下称「规格」）。实现的人两份都读。

## Global Constraints

- 在 `.worktrees/who-directory` 分支 `feat/who-directory` 上做；`CARGO_TARGET_DIR` 用 worktree 自己的 `rust/target`，不用 main 的。
- 不改版本号、不打 tag、不推送（CLAUDE.md「合并与发版」）；合并照 CLAUDE.md：先 `git merge main`，再在 main 上 `git merge --no-ff`，提交信息 `merge: <中文说明>（feat/who-directory）`。
- 给人看的字（CLI 输出、界面）照 CLAUDE.md「写给用户看的文字」：中文、短句、不用行话、用界面上的词。
- 词：英文原语 `directory` / `duty` / `service` / `scope`，中文「能力目录」「职责」「服务」「范围」，日文「能力ディレクトリ」「職責」「サービス」「担当範囲」。命令 `rapp who`。
- 数值：一条最多 16 KiB；整张最多 2000 条；`log` 一次最多 500 版；超过 2 小时没核对算「多久没核对了」；端口核对超时 1 秒；短名 `[a-z0-9-]`、1–40 字、不以 `-` 开头；设备编号 9 位数字。
- id：Host `host:<设备编号>`，服务 `svc:<设备编号>:<短名>`。
- 改了 `cfg` 只给 Windows 的代码（`scan` 的「这台还不支持」），合并前要在 Windows 机器上过 `scripts/check-windows.ps1`，做不到就写进 `tasks/todo.md` 并告诉东家。
- 门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace -- -D warnings`、`flutter analyze`、`flutter test`。Mac 负载共享：测试加 `nice -n 10`，不并行跑压力测试。

## Review Focus

1. **中心服务重启时文件最后一行被截断**：当前表不丢已写完的版本，截断那行跳过，新写的接在后面。→ Task 2 `who_reload_skips_cut_last_line`。
2. **两处同时改同一条 Host 条目**（`duty add` 和 Host 组件抄范围）：后写的不能把先写的职责冲掉。→ Task 2 `put_with_stale_base_is_409`、Task 3 `duty_add_retries_once_on_409`、Task 5 `sync_host_keeps_duties`。
3. **同名的终端不止一个**：那条服务这一轮不报，打印「认不准」。→ Task 5 `two_terms_same_name_not_reported`。
4. **中心服务连不上**：`ls` 用副本并写明时间；写入退出 1，不留半截。→ Task 3 `ls_falls_back_to_cache`、`put_offline_fails`。
5. **`CORE.md` 没有「## 范围」、是 CRLF、或这一节在文件末尾**：写入只动这一节，别处字节不变。→ Task 4 `set_keeps_other_bytes` 三个用例。

---

### Task 1: `rapp-who` crate：id、核对、`ls` 的文字

**Files:**
- Create: `rust/who/Cargo.toml`、`rust/who/src/lib.rs`、`rust/who/src/rec.rs`、`rust/who/src/render.rs`
- Modify: `rust/Cargo.toml`（members 加 `"who"`，dependencies 加 `rapp-who = { path = "who" }`）

**Interfaces:**
- Produces（`rapp_who::`）：
  - 常量 `MAX_ENTRY: usize = 16 * 1024`、`MAX_ENTRIES: usize = 2000`、`LOG_MAX: usize = 500`、`STALE_MS: u64 = 2 * 3600 * 1000`
  - `enum Id { Host { device: String }, Svc { device: String, name: String } }`；`fn parse_id(s: &str) -> Option<Id>`；`fn host_id(device: &str) -> String`；`fn svc_id(device: &str, name: &str) -> String`；`fn is_short_name(s: &str) -> bool`；`fn is_device(s: &str) -> bool`
  - `fn base_check(id: &str, rec: &serde_json::Map<String, Value>) -> Result<(), &'static str>`：中心服务用的最小核对（id 合法、`device` 和 id 一致、服务的 `name` 和 id 一致）
  - `enum Check { Port(u16), Term(String), App(String), Process(String) }`；`fn Check::from_value(v: &Value) -> Option<Check>`
  - `fn check_service(rec: &Map<String, Value>) -> Result<(), String>`、`fn check_duty(id: &str, text: &str, approved: &str, today: chrono::NaiveDate) -> Result<(), String>`：CLI 用，中文原因
  - `fn render_ls(all: &Value, now_ms: u64, copy_of: Option<u64>) -> String`：规格 §7.1 的文字；`copy_of` 有值时第一行「中心服务连不上，这是 <时间> 的副本」

- [ ] **Step 1: 写失败的测试**（`rec.rs`、`render.rs` 内 `#[cfg(test)]`）
  - `ids_round_trip`：`parse_id("svc:250068177:asr") == Some(Id::Svc{device:"250068177",name:"asr"})`；`parse_id("svc:25006817:asr")`、`parse_id("svc:250068177:-a")`、`parse_id("svc:250068177:A")`、`parse_id("host:x")` 都是 `None`
  - `base_check_wants_device_match`：`base_check("host:250068177", {"device":"111111111"})` 是 Err；服务 `name` 不等于 id 里的短名是 Err
  - `check_service_needs_fields`：缺 `title` / `does` / `runs_in` / `check` 各 Err，信息里含那个字段名；`runs_in` 同时有 `term` 和 `app` 是 Err；`check` 是 `{"port":0}` 或 `{"port":70000}` 是 Err
  - `check_duty_date`：`approved` 晚于 today 是 Err；不是 `YYYY-MM-DD` 是 Err
  - `render_groups_by_device`：两台设备、每台一个 Host 条目和两个服务的 `all`，输出里 Host 名在它的服务之前；`seen` 是 down 的那行含「停了」；没 `seen` 的含「没核对过」；`seen.at` 比 `now` 早 3 小时的含「3 小时没核对了」；有 `scope` 的写「范围：…」
  - `render_copy_line`：`copy_of = Some(t)` 时第一行以「中心服务连不上，这是」开头
- [ ] **Step 2:** `cargo test -p rapp-who` → 编译失败（没有这些函数）
- [ ] **Step 3:** 实现。`render_ls` 的服务一行照规格 §7.1：`<短名>  <title>  <does>  <在跑|停了|没核对过>  <在哪跑>  <端口>`，末尾「目录 <本地时间 MM-DD HH:MM> 的样子」
- [ ] **Step 4:** `cargo test -p rapp-who` → 全过；`cargo clippy -p rapp-who -- -D warnings` 干净
- [ ] **Step 5:** 提交 `feat(who): rapp-who crate——id、核对、目录的文字`

### Task 2: 中心服务的 `who` 块

**Files:**
- Create: `services/center/src/who/mod.rs`、`services/center/src/who/tests.rs`、`services/center/api/who.md`、`services/center/api/samples/who.ndjson`
- Modify: `services/center/src/builtin.rs`（`table` 末尾加 `Arc::new(WhoBlock::new())`）、`services/center/src/lib.rs`（`mod who;`）、`services/center/Cargo.toml`（依赖 `rapp-who`）

**Interfaces:**
- Consumes: Task 1 `parse_id`、`base_check`、`MAX_ENTRY`、`MAX_ENTRIES`、`LOG_MAX`
- Produces（HTTP，规格 §6.1，已按本计划改过）：
  - `GET /who/v1/all` → 200 `{"store","seq","entries":{"<id>":{"v","at","rec"}},"seen":{"<id>":{"state","at"}}}`
  - `PUT /who/v1/entry/<id>[?base=<v>]` → 200 `{"v":n}` / 409 `{"v":<现在的，没有是 0>}` / 400 / 413
  - `DELETE /who/v1/entry/<id>[?base=<v>]` → 200 `{"v":n}` / 404 / 409
  - `GET /who/v1/log[?id=<id>][&since=<ms>]` → 200 `{"items":[…]}`，新的在前，最多 500；一项是 `{"seq","id","v","at","by","rec"}`（删除 `rec: null`）或 `{"seq","id","seen":"up|down","at"}`
  - `POST /who/v1/seen` body `{"items":[{"id","state","at"}]}` → 200 `{"flipped":[{"id","state"}]}`
  - 推送：`{"what":"who.changed","id","v"}`、`{"what":"who.seen","ids":[…]}`
  - `/v1/routes` 里 `{"name":"who","kind":"builtin","v":1}`；`/v1/health` 的 `size.who`
- 存盘：`Disk::Dir("who")`，`who/log.ndjson` 只追加（每版一行、翻转一行），`who/seen.json` 整个写（变了大约一秒后，照 `state` 块的保存节奏）；`by` = 记录的 `device`

- [ ] **Step 1: 写失败的测试**（`who/tests.rs`，照 `inputs/tests.rs` 起服务的做法）
  - `put_then_all`：PUT 一条服务，`all` 里 `v == 1`、`rec` 原样；再 PUT，`v == 2`
  - `put_with_stale_base_is_409`：`v` 是 2 时 `PUT ?base=1` → 409 `{"v":2}`，`all` 不变；`PUT ?base=0` 给不存在的 id → 200
  - `delete_keeps_history`：DELETE 后 `all` 没有它，`log?id=` 有 3 项、第一项 `rec` 是 null
  - `bad_ids_and_sizes`：`id` 不合法 400；`device` 不一致 400；body 超 16 KiB 413；第 2001 条新 id 413（改已有的照收）
  - `seen_flips_only_once`：报 up → `flipped` 有它；再报 up → `flipped` 空；报 down → 有；`log` 里两行 `seen`；不在表里的 id 不理
  - `who_reload_keeps_table`：写几版、重开块，`all` 一样、`seq` 接着涨
  - `who_reload_skips_cut_last_line`：手工在 `log.ndjson` 末尾写半行，重开后表是截断前的样子，再 PUT 一行能被下一次重开读到
  - `log_newest_first_and_capped`：写 600 版，`log` 回 500 项，第一项 `seq` 最大；`since` 只回 `at` 之后的
  - `routes_and_health_list_who`
- [ ] **Step 2:** `cargo test -p rapp-center who` → 失败
- [ ] **Step 3:** 实现 `WhoBlock`：内存里 `BTreeMap<id, (v, at, rec)>` + 全部历史行（`Vec`，整张目录小）；路由写法照 `pins/mod.rs`；推送用 `cx.publish`，在锁里发。`api/who.md` 照 `api/pins.md` 的格式写，样例照 `samples/pins.ndjson`
- [ ] **Step 4:** `cargo test -p rapp-center` → 全过（含原有测试）
- [ ] **Step 5:** 提交 `feat(center): who 块——能力目录的当前表和历史`

### Task 3: CLI 读写：`ls`、`show`、`log`、`put`、`rm`、`duty`

**Files:**
- Create: `rust/cli/src/who.rs`
- Modify: `rust/cli/src/center.rs`（把私有 `get` 推广成 `pub(crate) async fn call(url: &str, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String>`，`get` 改成调它）、`rust/cli/src/args.rs`（`"who"` 一段、`Cmd::Who`、`--help` 照规格 §7 的 9 行）、`rust/cli/src/main.rs`、`rust/cli/Cargo.toml`

**Interfaces:**
- Consumes: Task 1 全部；Task 2 的 HTTP；`center::url()`
- Produces：`pub enum What { Ls { device: Option<String> }, Show { id: String }, Log { id: Option<String>, since: Option<String> }, Put, Rm { id: String }, DutyAdd { name: String, text: String, approved: String }, DutyRm { name: String }, Check, Scan }`；`pub fn parse(rest: &[String]) -> Result<(What, bool /*json*/), String>`；`pub async fn run(what: What, json: bool) -> i32`
- 副本：`<数据根>/local/who-cache.json`，内容 `{"at": <毫秒>, "all": <all 原样>}`，每次 `all` 成功后原子写
- `put` 读 stdin 一条 JSON；本机设备编号和设备名、Host 名从本机服务 IPC 拿（照 `gather.rs` 取 `by.device` 的那次 IPC）；本机没有 Host（IPC `host_get` 回没有目录）就拒绝「这台没有 Host，服务没有主」
- `duty add/rm`：GET `all` 取本机 Host 条目和它的 `v` → 改 `duties` → `PUT ?base=v`；409 重读重来一次，还 409 就退出 1「目录刚被改过，再试一次」
- `check`、`scan`：IPC `{"cmd":"who_check"}`、`{"cmd":"who_scan"}`（Task 5、6 实现），这里只转发并打印
- 退出码：0 成功（含用副本的 `ls`）；1 失败；中心服务旧（404）说「中心服务的版本还没有能力目录，要先升级中心服务那台」

- [ ] **Step 1: 写失败的测试**（`who.rs` 内，起一个假的中心服务 HTTP，照 `center.rs` 现有测试的写法）
  - `parse_all_subcommands`：9 个子命令各一个用例；`duty add` 少 `--approved` 是 Err
  - `put_refuses_other_device`：记录里 `device` 不是本机 → Err，不发请求
  - `ls_falls_back_to_cache`：先成功一次（写了副本），再让服务连不上：输出第一行以「中心服务连不上，这是」开头，返回 0；没有副本时返回 1
  - `put_offline_fails`：连不上 → 1，stderr「中心服务连不上，没写进去，连上后再来一次」
  - `duty_add_retries_once_on_409`：假服务第一次 PUT 回 409、第二次 200 → 成功，第二次 PUT 的 `duties` 含先前那条和新的
  - `old_center_says_upgrade`：`all` 回 404 → 1，信息含「先升级中心服务」
- [ ] **Step 2:** `cargo test -p rapp-cli who` → 失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `cargo test -p rapp-cli` → 全过
- [ ] **Step 5:** 提交 `feat(cli): rapp who 的读写命令`

### Task 4: 范围：`CORE.md` 的「## 范围」

**Files:**
- Create: `rust/patrol/src/scope.rs`
- Modify: `rust/patrol/src/lib.rs`（`pub mod scope;`）、`integrations/host/docs/CORE.md`（加空的「## 范围」一节，下面一行 HTML 注释说写什么，放在标题和开头那段话之后、第一节之前）、`rust/patrol/src/scaffold.rs` 的测试

**Interfaces:**
- Produces（`rapp_patrol::scope::`）：
  - `const HEADING: &str = "## 范围";`
  - `struct Scope { pub file: &'static str, pub rev: String, pub text: String }`（`file` 是 `CORE.md` 或旧名，按 `names` 找；`rev` 用 `profile::tag` 对整个文件算）
  - `fn section(core: &str) -> Option<String>`：这一节的正文，去掉 HTML 注释、首尾空白；空就是 `None`
  - `fn put(core: &str, text: &str) -> String`：有这一节就换掉正文；没有就插在第一个 `## ` 之前（没有 `## ` 就放末尾）；别处字节不变，换行符跟着文件（CRLF 文件用 CRLF）
  - `fn read(dir: &Path) -> Result<Scope, String>`
  - `enum Write { Done(Scope), Stale(Scope) }`；`fn set(dir: &Path, rev: &str, text: &str) -> Result<Write, String>`：锁和原子写照 `soul::set`

- [ ] **Step 1: 写失败的测试**（`scope.rs` 内）
  - `section_reads_text_without_comment`
  - `set_keeps_other_bytes` 三个用例：没有这一节的 `CORE.md`（插在第一个 `## ` 前，其余字节一致）；CRLF 文件；这一节在文件末尾
  - `set_stale_rev`：`rev` 不对 → `Write::Stale`，文件不变
  - `scaffold` 的 `templates_carry_the_rules` 加断言：新 `CORE.md` 含「## 范围」且 `section` 是 `None`
- [ ] **Step 2:** `cargo test -p rapp-patrol scope` → 失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `cargo test -p rapp-patrol` → 全过
- [ ] **Step 5:** 提交 `feat(patrol): CORE.md 的范围一节`

### Task 5: 本机服务：核对、抄范围、巡检里跑

**Files:**
- Create: `rust/service/src/who/mod.rs`、`rust/service/src/who/procs.rs`、`rust/service/src/who/tests.rs`
- Modify: `rust/service/src/lib.rs`（`mod who;`）、`rust/service/src/ipc.rs`（`"who_check"`、`"who_scan"` 两行，照 `gather_add`）、`rust/service/src/host/component.rs`（`patrol()` 里 `Some((Ok(o), queued, last))` 那一支末尾调 `self.who_round().await`）、`rust/service/Cargo.toml`

**Interfaces:**
- Consumes: Task 1 `Check`、`parse_id`、`host_id`；Task 2 HTTP；Task 4 `scope::read`；`gather::open` 连中心服务的做法（`StateDial` + `outbox::send::connect` + `Conn::get/put_json/post_json`）；`host::component::term_rows`；`rapp_patrol::round::queue_wake`
- Produces：
  - `pub(crate) struct CheckOut { pub rows: Vec<CheckRow>, pub flipped_down: Vec<String /*title*/>, pub reported: bool }`，`pub(crate) struct CheckRow { pub id: String, pub title: String, pub up: Option<bool> /*None: 认不准*/, pub note: String }`
  - `pub(crate) async fn check(state: &Arc<State>) -> Result<CheckOut, String>`：GET `all` → 取本机设备的服务 → 逐条核对 → POST `seen`（只报 `up` 是 `Some` 的）；连不上中心服务时 `reported: false`、只给本机结果
  - `pub(crate) async fn sync_host(state: &Arc<State>, dir: &Path) -> Result<bool, String>`：读范围和 Host 名；和目录里 `host:<本机>` 的 `scope`、`name`、`device_name` 一样就不写；不一样就带 `base` PUT，保留 `duties`；409 重读重来一次；目录里没有这条且范围为空就不建
  - `pub(crate) async fn check_ipc(state, cmd) -> Value`：`{"ok":true,"rows":[{"id","title","up","note"}],"reported":bool}`
  - `procs.rs`：`pub(crate) struct Proc { pub pid: u32, pub ppid: u32, pub comm: String }`、`pub(crate) fn list() -> Vec<Proc>`（macOS、Linux 跑 `ps -axo pid=,ppid=,comm=`；别的平台空）
  - 核对：`Port` 连 `127.0.0.1:<port>` 超时 1 秒；`Term` 在 `term_rows` 里按名字找，正好一个 → up，没有 → down，多个 → `None`、note「有 N 个终端叫 <名字>，认不准」；`App` 在 `procs::list` 里找 `comm` 含 `/<名字>.app/`（macOS）或 `comm == 名字`（Linux）；`Process` 找 `comm` 的文件名等于名字
  - `who_round`（component 的私有方法）：目录里本机没有服务也没有 Host 条目、且范围为空就什么都不做；否则先 `sync_host`，再 `check`；`flipped_down` 每个 `queue_wake(dir, "服务 <title> 停了")`；全程 `off_thread` / 超时，失败只记日志（不带内容），不影响这一轮巡检

- [ ] **Step 1: 写失败的测试**（`who/tests.rs`，假中心服务 + 假终端表，照 `gather/tests.rs`）
  - `port_up_and_down`：开一个本机监听端口 → up；关掉 → down，`flipped_down` 含它的 `title`
  - `two_terms_same_name_not_reported`：两个终端同名 → 该条 `up: None`，POST 的 `seen` 里没有它
  - `offline_center_reports_nothing`：`reported == false`，不报错
  - `sync_host_keeps_duties`：目录里 Host 条目有两条职责，`CORE.md` 范围改了 → PUT 的记录 `duties` 原样、`scope` 新；范围没变 → 不 PUT
  - `sync_host_retries_on_409`
  - `round_queues_wake_on_down`：`who_round` 之后 `round::wakes(dir)` 含「服务 <title> 停了」；第二轮仍 down 不再加
- [ ] **Step 2:** `cargo test -p rapp-service who` → 失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `cargo test -p rapp-service` → 全过
- [ ] **Step 5:** 提交 `feat(service): 能力目录的核对和范围同步，巡检每轮跑`

### Task 6: `rapp who scan`

**Files:**
- Create: `rust/service/src/who/scan.rs`
- Modify: `rust/service/src/who/mod.rs`（`pub(crate) async fn scan_ipc`）

**Interfaces:**
- Consumes: Task 5 `procs::list`、`term_rows`、目录 `all`
- Produces：`scan_ipc` 回 `{"ok":true,"supported":bool,"ports":[{"port","pid","comm","term":<名字或 null>,"app":<名字或 null>}]}`
  - 监听端口：macOS / Linux 跑 `lsof -nP -iTCP -sTCP:LISTEN -F pcn` 解析（Linux 没有 `lsof` 时读 `/proc/net/tcp{,6}` + `/proc/*/fd`；做不到就 `supported: false`）；`#[cfg(not(any(target_os = "macos", target_os = "linux")))]` 直接 `supported: false`
  - 去掉：目录里本机服务的 `ports`；rApp 自己的端口——本机服务、中心服务、`rapp share` 的分享、借出的端口（从 `State` 里现有的表取，名字照 `shares` / `ports` 模块）
  - 对终端：顺着 `ppid` 往上找，碰到 `term_rows` 里某个终端的 shell pid 就是它；对 app（macOS）：`comm` 含 `.app/` 取 app 名
  - CLI 打印：每行「:<端口>  <进程名> (<pid>)  终端「<名字>」/ app「<名字>」」；`supported: false` 打印「这台还不支持」，退出 0
- [ ] **Step 1: 写失败的测试**：`parse_lsof_output`（固定的 `-F pcn` 样本 → 端口、pid、comm）；`scan_drops_known_and_rapp_ports`；`pid_maps_to_term_by_parent_chain`（给定 `Proc` 表和终端 shell pid）
- [ ] **Step 2:** `cargo test -p rapp-service scan` → 失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** 测试全过；手跑：`python3 -m http.server 8765` 在一个 rApp 终端里，`rapp who scan` 列出 8765 和那个终端
- [ ] **Step 5:** 提交 `feat(service): rapp who scan 列出没记的端口`

### Task 7: Host 设置页的「范围」

**Files:**
- Modify: `rust/service/src/host/settings.rs`（`get_at` 回 `"scope": {"file","rev","text"}` 或 `{"error"}`；`Op::HostSet` 加 `scope: Option<ScopeReq { rev: String, text: String }>`，照 `soul_at` 写 `scope_at`，成功后调 Task 5 `who::sync_host`，回 `{"ok":true,"scope":…}` / `{"ok":false,"error":"stale","scope":…}`）、`gui/lib/host_settings_model.dart`（`HostSettingsDraft` 加 `scopeText`、`scopeRev`、`scopeProblem`，保存时带 `scope`）、`gui/lib/ui/host_settings_page.dart`（和 `_soul` 同一个分页里加 `_scope` 一块）
- Test: `settings.rs` 内；`gui/test/ui/host_settings_page_test.dart`

**Interfaces:**
- Consumes: Task 4 `scope::read`、`scope::set`；Task 5 `who::sync_host`
- 界面文字：块标题「范围」；输入框提示「这台电脑管哪一摊。比如：公司电脑，跑 XX 公司的项目和服务」；按钮「保存」；文件被改过时照灵魂矩阵那块的说法

- [ ] **Step 1: 写失败的测试**
  - Rust `scope_get_and_set`：`get_at` 有 `scope.rev`；带对的 `rev` 写 → `ok`，`CORE.md` 只多了这一节；错的 `rev` → `stale`
  - Flutter `scope block saves text`：填字、点「保存」，发出的 `host_set` 里 `scope.text` 是填的字、`scope.rev` 是读到的
  - Flutter `scope block shows stale`
- [ ] **Step 2:** 跑这两组 → 失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `cargo test -p rapp-service settings`、`flutter test test/ui/host_settings_page_test.dart` → 全过
- [ ] **Step 5:** 提交 `feat(host): 设置页能改范围，改了马上进能力目录`

### Task 8: 只读的目录页

**Files:**
- Create: `gui/lib/state/who_dir.dart`、`gui/lib/ui/who_page.dart`、`gui/test/ui/who_page_test.dart`
- Modify: `gui/lib/ui/host_card_menu.dart`（`actions` 里加 `CardMenuAction(key: Key('host-menu-who'), label: '能力目录', …)`）、`gui/lib/ui/local_services.dart`（中心服务那一行下面加一行「能力目录 ›」）、注册 `WhoDir` 的地方（和 `PinsSync` 在同一处注册成 `CenterPart`）

**Interfaces:**
- Consumes: Task 2 的 `all` 和推送；`StateLink.call('GET', '/who/v1/all')`；`CenterPart` 的 attach / 推送回调
- Produces：`class WhoDir extends CenterPart`：`Map<String, Object?>? all`、`bool reachable`、`bool supported`；收到 `who.changed` / `who.seen` 重新拿 `all`；`items` 返回空（不进「同步」列表）
- `class WhoPage extends StatelessWidget`：规格 §7.6 的样子；点服务一行展开 `does`、`input`、`output`、「每次都问东家」（`ask_owner` 为真时）；不显示 `how`、`start`；连不上写「中心服务连不上」；旧中心服务写「中心服务的版本还没有能力目录」
- 菜单项在桌面和手机都有（卡片菜单是同一套）；「本机」那一行只在有 `local_services` 的地方出现

- [ ] **Step 1: 写失败的测试**（`who_page_test.dart`）
  - `groups by device with scope and duties`
  - `service row states`：在跑 / 停了 / 没核对过
  - `hides how and start`
  - `offline says so`
  - `refreshes on who.changed`
  - `host menu has 能力目录`（`host_card_menu` 的现有测试文件里加）
- [ ] **Step 2:** `flutter test test/ui/who_page_test.dart` → 失败
- [ ] **Step 3:** 实现
- [ ] **Step 4:** `flutter analyze`、`flutter test` → 全过
- [ ] **Step 5:** 提交 `feat(gui): 能力目录页（只读）`

### Task 9: Host 的技能、样板、词汇表

**Files:**
- Create: `integrations/host/rapp-host-who.md`（front matter `name: rapp-host-who`、`description` 一句「派活前、收到别的 Host 托来的活、盘点这台电脑时用」；正文是规格 §8.1–§8.4，写给 Host 看的口吻，只用 `rapp` 命令）
- Modify: `rust/patrol/src/install.rs`（`SKILLS` 变 3 个，加 `rapp-host-who.md`；`the_skills_are_shipped` 照它的注释补 digest）、`integrations/host/rapp-host-dispatch.md`（开头加一句「派活前先照 rapp-host-who 查能力目录」）、`integrations/host/docs/PATROL.md`（加一行「每天第一轮：照 rapp-host-who 盘点一次」）、`docs/superpowers/specs/2026-12-10-rapp-host-glossary.md`（主表加 directory、duty、service、scope 四行，用 Global Constraints 的译法）

- [ ] **Step 1: 写失败的测试**：`install.rs` 的 `the_skills_read_and_use_only_rapp_commands` 对新技能也成立；新加 `who_skill_says_the_rules`：正文含「rapp who ls」「rapp host send --on」「不直接动别人电脑上的服务」「ask_owner」「## 范围」
- [ ] **Step 2:** `cargo test -p rapp-patrol install` → 失败
- [ ] **Step 3:** 写技能和样板
- [ ] **Step 4:** `cargo test -p rapp-patrol` → 全过
- [ ] **Step 5:** 提交 `feat(host): rapp-host-who 技能、盘点一行、词汇表`

### Task 10: 门禁和待办

**Files:**
- Modify: `tasks/todo.md`（加「能力目录」一节：规格 §10 验收 1–9 逐条作为待验项；注明东家已有第二台 Host（D16）；Windows 门禁待做（Task 6 的 cfg））

- [ ] **Step 1:** 跑全部门禁（Global Constraints 那 4 条），全过；偶发失败单独重跑并记下
- [ ] **Step 2:** 本机冒烟：本机开着中心服务时 `rapp who duty add test-duty '试用' --approved <今天>`、`rapp who ls`、`rapp who log host:<本机>`、`rapp who duty rm test-duty`，输出和规格 §7.1 一致
- [ ] **Step 3:** 提交 `docs(todo): 能力目录的实机验收`
