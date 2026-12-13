# 项目画布第 1 段：汇聚（gather）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 中心服务加内置能力 `gather`；设备一侧先落本机再补交；`rapp gather add|link|move|ls|watch` 5 条命令。

**Architecture:** 记录的校验放进一个只依赖 serde_json 的新 crate `rapp-gather`，中心服务、本机服务、命令三处共用。中心服务把 `inputs` 的「按 id 取代、给递增 seq、按月只追加」抽成 `ledger`，`inputs` 和 `gather` 都用它。本机服务持有 `<local>/gather/`：`pending.ndjson`（没送到的）和 `cache.ndjson`（从中心服务拉回来的），一个后台任务负责补交，IPC 给命令用。命令只经 IPC 说话，不直接连中心服务。

**Tech Stack:** Rust（tokio、hyper 1、serde_json、chrono），现有的 `rapp-center` builtin 框架、`rapp-service` 的 outbox 拨号（`StateDial`、`send::connect`）、`rapp` 命令的 `Out`。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md`（§4–§6、§15 第 1 段）；schema 目录 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/`（`record.schema.json`、`gather.openapi.yaml`、`examples/records.ndjson`、`examples/bad-records.ndjson`）。

## Global Constraints

- 记录字段、必填和长度照 `record.schema.json`：`id` 1–128 字，`scope` 1–64 字，`kind` 1–32，`title` 1–80，`key` 1–256，`state` ≤32，`unit` ≤16，`text` ≤500，`src` ≤32，`by.name` ≤64，`link.rel` 1–32。**「字」按 Unicode 字符数算，不按字节**。
- 必填：`id`、`at`（非负整数）、`scope`、`layer`（`project`|`personal`）、`by`（`device` 非空、`who` 是 `host`|`person`|`program`）；卡片另要 `kind`、`title` 且没有 `link`；关系要 `link.from`、`link.to`、`link.rel`。`scope` 是 `free` 时 `layer` 只能是 `personal`。其余键原样保存。
- `add`：一次最多 2000 条、4 MiB；有一条不合格整批不收，回 400。`since`：`limit` 默认 1000、最多 5000。月份取 `at` 的 UTC 月份。一直保留，不自动删。过大提醒线 500 MiB（同 `inputs`，界面已有的提醒逻辑，本段不新增界面）。
- watch 推 `{"what":"gather.added","seq":<n>}`，不带内容。`/v1/routes` 多 `{"name":"gather","kind":"builtin","v":1}`；`/v1/health` 的 `size` 多 `gather`。
- 没有中心服务：`--json` 输出 `{"sink":false,"why":"no_center"}`，记录留本机；旧中心服务：命令写「中心服务版本旧，还不能用」，记录留本机。
- `--layer` 默认 `personal`；`--who` 默认：Host Agent 终端和它开出去的终端里是 `host`，别处是 `person`。
- rapp 的程序不自动推任何记录。
- 新 crate 会让 `Cargo.lock` 多一个包，这是允许的；但不改任何版本号、不打 tag、不推送（CLAUDE.md「合并与发版」）；完成后合并到本机 `main`，提交信息 `merge: 项目画布第 1 段：汇聚（feat/canvas-gather）`。
- 命令给人看的字照 CLAUDE.md「写给用户看的文字」：中文、短句、不用行话、不出现函数名和字段名以外的内部代号。

## 计划里替规格做的决定（实现照此，合并时报给用户）

- P1：`since` 的 `records` 是平铺的记录，`seq` 放进记录里（照 `gather.openapi.yaml`），不像 `inputs` 那样包成 `{seq, rec}`。回复同样带 `store`（16 位十六进制），换了服务就从 0 拉。客户端发来的 `seq` 被丢掉，不算错。
- P2：`ref.session` 写成 `<本机设备 id>/<RAPP_TERM 的值>`。
- P3：本机服务替没写的记录补：`by.device`（本机设备 id）、`id`（`<设备 id>-<at>-<6 位随机十六进制>`）、`by.who`（按 Global Constraints 的默认）、`by.name`（在 rapp 终端里是终端的名字，别处是设备名）、`ref.session`。补完再校验。
- P4：本机缓存拉全部 `scope`，按 `scope` 在本机筛。
- P5：`ls` 默认不列 `gone` 的记录；`--key` 按前缀匹配（同规格 §7.2 的 `source.gather.key`）；`--last` 认 `<数字>m|h|d|w`；`--at`、`--until` 认 Unix 秒、`now`、或 RFC 3339（如 `2026-12-13T20:00:00+09:00`）。
- P6：`ls` 文字和 `--md` 新的在前；`--json` 按 `seq` 从小到大，未送出的排最后（不加额外字段，保证能接 `add --stdin`）。
- P7：`watch` 每秒问一次本机服务，打印新出现或 `seq` 变了的记录。
- P8：中心服务对一批回 400（比如旧版命令推了不合格的），这一批移进 `<local>/gather/refused.ndjson`，日志记条数，不挡后面的。

## Review Focus

1. 补交时断线、或中心服务收了但回复丢了：同一 `id` 重送只是取代自己；`pending` 只在拿到 200 后才删，进程在两步之间崩了也不丢。→ Task 5 `resend_after_lost_reply_is_one_record`。
2. 断网攒下的记录超过 2000 条或 4 MiB：补交要按条数和字节分批。→ Task 5 `pending_goes_in_batches`。
3. 中文标题 80 个字：按字符算能过，81 个字不过。→ Task 1 `lengths_count_chars_not_bytes`。
4. 中心服务被换掉（`store` 变了）：本机缓存清空重拉，不把两个服务的 `seq` 混在一起。→ Task 4 `new_store_resets_the_cache`。
5. `RAPP_TERM` 设成空串、项目名重名或离线查不到项目：空串当不在终端；重名列出候选；离线用本机的项目表。→ Task 6 `empty_rapp_term_is_no_session`、Task 7 `scope_by_name_and_free`。

---

### Task 1: `rapp-gather` crate：记录的校验和补全

**Files:**
- Create: `rust/gather/Cargo.toml`（包名 `rapp-gather`，lib 名 `rapp_gather`，只依赖 `serde_json`）、`rust/gather/src/lib.rs`
- Modify: `rust/Cargo.toml`（`members` 加 `"gather"`；`[workspace.dependencies]` 加 `rapp-gather = { path = "gather" }`）

**Interfaces:**
- Produces:
  - `pub const MAX_RECORDS: usize = 2000; pub const MAX_ADD_BODY: usize = 4 * 1024 * 1024;`
  - `pub struct Bad { pub id: Option<String>, pub why: String }`（`why` 是给人看的中文一句，如「缺 title」「scope 是 free 时 layer 只能是 personal」「who 只能是 host、person、program」「title 超过 80 个字」）
  - `pub fn check(rec: &serde_json::Map<String, Value>) -> Result<(), Bad>`
  - `pub fn is_link(rec: &Map<String, Value>) -> bool`（有 `link` 键，或 `type == "link"`）
  - `pub fn utc_month(secs: u64) -> String`（从 `services/center/src/inputs/mod.rs` 搬过来；`inputs` 改用这里的）

- [ ] **Step 1: 写测试** `rust/gather/src/lib.rs` 里 `#[cfg(test)]`：
  - `samples_all_pass`：`include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson")` 每行 `check` 为 Ok（9 行）。
  - `bad_samples_each_fail`：`bad-records.ndjson` 4 行各 Err，`why` 依次含 `title`、`free`、`who`、`rel`；`id` 是 `x1`..`x4`。
  - `lengths_count_chars_not_bytes`：80 个「字」的 title Ok，81 个 Err；128 个汉字的 id Ok。
  - `card_with_link_is_bad`、`at_must_be_non_negative_integer`（`-1`、`1.5`、`"1"` 都 Err）、`unknown_keys_pass`（`fields`、`x-foo` 顶层键都 Ok）。
  - `utc_month_examples`：`utc_month(0) == "1970-01"`，`utc_month(1797150000) == "2026-12"`。
- [ ] **Step 2:** `cd rust && cargo test -p rapp-gather`，预期编译失败或测试失败。
- [ ] **Step 3:** 实现。按 Global Constraints 的规则逐项查，先查结构（必填、类型），再查取值和长度；第一处不合格就返回。
- [ ] **Step 4:** `cargo test -p rapp-gather` 全过；`cargo clippy -p rapp-gather -- -D warnings` 无告警。
- [ ] **Step 5:** 提交 `feat(gather): 记录校验 crate rapp-gather`。

### Task 2: 中心服务：把 `inputs` 的存储抽成 `ledger`

纯重构，`inputs` 的行为和 `api/inputs.md` 一字不变。

**Files:**
- Create: `services/center/src/ledger.rs`
- Modify: `services/center/src/inputs/mod.rs`、`services/center/src/lib.rs`、`services/center/Cargo.toml`（加 `rapp-gather.workspace = true`）

**Interfaces:**
- Produces（`pub(crate)`）：
  - `pub(crate) struct Ledger`：即现在的 `Inputs`（`store`、`last`、`by_id`、`by_seq`、`months`、`dir`），加字段 `block: &'static str`（日志和 `open_meta` 用）。`Live` 多一个 `tag: Option<String>`。
  - `Ledger::new(block: &'static str) -> Ledger`
  - `Ledger::open(&mut self, dir: PathBuf, log: &Log, tag_of: fn(&Map<String, Value>) -> Option<String>)`
  - `Ledger::add(&mut self, recs: Vec<Entry>) -> std::io::Result<u64>`，`pub(crate) struct Entry { pub id: String, pub month: String, pub tag: Option<String>, pub rec: String }`
  - `Ledger::since(&self, after: u64, limit: u64, tag: Option<&str>, flat: bool) -> String`：`flat == false` 时输出现在 `inputs` 的 `{"seq":n,"rec":{…}}`；`true` 时输出 `{"seq":n,…记录的键}`（把 `"seq":n,` 插在记录的 `{` 之后）。有 `tag` 时只数、只给 `tag` 相等的；回复的 `seq` 是最后一条给出的，没有就是 `self.last`。
  - `Ledger::drop_before`、`Ledger::months`、`Ledger::mem_size(&self) -> u64` 照搬。

- [ ] **Step 1:** 先跑一遍基线：`cd rust && cargo test -p rapp-center`，记下通过数。
- [ ] **Step 2:** 在 `ledger.rs` 里加单测 `since_filters_by_tag_and_flat_puts_seq_inside`：加 3 条（tag `a`、`b`、`a`），`since(0, 10, Some("a"), true)` 给 2 条，每条是带 `seq` 的平铺对象，回复 `seq` 是第 3 条的；`since(0, 1, Some("a"), true)` 的 `more` 是 true。
- [ ] **Step 3:** 搬代码；`inputs` 用 `Ledger::new("inputs")`、`tag_of` 返回 None、`flat=false`；`utc_month` 改用 `rapp_gather::utc_month`，`inputs::utc_month` 保留为 `pub use`（外面有人用就不破）。
- [ ] **Step 4:** `cargo test -p rapp-center` 通过数和 Step 1 相同再加新测；clippy 无告警。
- [ ] **Step 5:** 提交 `refactor(center): inputs 的存储抽成 ledger`。

### Task 3: 中心服务：`gather` 内置能力

**Files:**
- Create: `services/center/src/gather/mod.rs`、`services/center/tests/gather.rs`、`services/center/api/gather.md`、`services/center/api/samples/gather.ndjson`
- Modify: `services/center/src/builtin.rs`（`table` 在 `InputsBlock` 后加 `GatherBlock::new()`）、`services/center/src/lib.rs`、`services/center/api/routes.md`（列表和说明加 `gather`）、`services/center/README.md`（如果它列了能力）

**Interfaces:**
- Consumes: Task 2 的 `Ledger`；Task 1 的 `rapp_gather::{check, MAX_RECORDS, MAX_ADD_BODY}`。
- Produces: HTTP `POST /gather/v1/add`、`GET /gather/v1/since?seq=&limit=&scope=`、`GET /gather/v1/months`、`POST /gather/v1/drop`；push `gather.added`、`gather.dropped`。`since` 回 `{"store":…,"seq":n,"more":bool,"records":[{…,"seq":n}]}`。

- [ ] **Step 1: 写测试** `services/center/tests/gather.rs`（照 `tests/inputs.rs` 用 `common::{start, get, post, watch, recv}`）：
  - `routes_list_gather_v1`；`health_size_has_gather`。
  - `sample_records_all_taken`：一次 `add` 9 条样例 → 200，`since` 给 9 条（每条有 `seq`），`scope=free` 只给 1 条。
  - `each_bad_sample_refuses_the_batch`：每条坏样例和 1 条好样例一起 `add` → 400，`error` 含坏的那条的 `id` 和原因；之后 `since` 为空。
  - `same_id_replaces`：同 `id` 推两次，`since` 只给后一条，`seq` 是新的。
  - `client_seq_is_dropped`：带 `"seq":999` 的记录被收下，`since` 里 `seq` 是服务给的。
  - `month_is_utc_month_of_at`：`at = 1797150000` 的记录让 `/gather/v1/months` 出现 `2026-12`。
  - `limits`：2001 条 → 413；`limit=0` → 400；`limit=9999` 按 5000。
  - `watch_says_gather_added`：`add` 后 watch 收到 `{"what":"gather.added","seq":n}`，不带记录。
  - `kept_across_restart`：用 `tempfile` 数据目录，加 3 条、停、再起，`since` 仍 3 条、`store` 相同。
  - `methods_and_paths`：GET add 405，未知路径 404。
- [ ] **Step 2:** `cargo test -p rapp-center --test gather` 失败。
- [ ] **Step 3:** 实现 `GatherBlock`：照 `InputsBlock`；`name "gather"`、`version 1`、`Disk::Dir("gather")`；`add` 里每条先去掉 `seq` 再 `rapp_gather::check`，不过就回 `400 {"error":"第 <n> 条（id <id>）：<why>"}`；月份 `utc_month(at)`；`tag_of` 取 `scope`；`since` 用 `flat=true`，`scope` 参数传给 `tag`（空串当没写）。日志只记条数（`{"event":"gather","added":n}`）。
- [ ] **Step 4:** 写 `api/gather.md`（结构照 `api/inputs.md`，内容照 `gather.openapi.yaml` 和 P1），`api/samples/gather.ndjson` 放一个 `since` 回复、一个 `months` 回复、两条 push。
- [ ] **Step 5:** `cargo test -p rapp-center` 全过，clippy 无告警。
- [ ] **Step 6:** 提交 `feat(center): gather 项目数据服务`。

### Task 4: 本机服务：`gather` 的本机存储

纯存储，不联网。

**Files:**
- Create: `rust/service/src/gather/mod.rs`（模块入口，`pub mod store;`，Task 5 再加）、`rust/service/src/gather/store.rs`
- Modify: `rust/service/src/lib.rs`（`pub mod gather;`）、`rust/service/Cargo.toml`（加 `rapp-gather.workspace = true`）

**Interfaces:**
- Produces（`rust/service/src/gather/store.rs`）：
  - `pub struct Store`，`pub fn open(dir: PathBuf) -> Store`（`dir` 是 `<local>/gather`，不存在就建，0700；文件 0600，写法用 `rapp_net::config::write_private` 或现有的原子写）
  - `pub fn hold(&mut self, recs: Vec<Map<String, Value>>) -> io::Result<()>`：追加进 `pending.ndjson`，**写盘后才返回**
  - `pub fn pending(&self) -> Vec<Map<String, Value>>`（按进来的顺序）
  - `pub fn sent(&mut self, n: usize) -> io::Result<()>`：前 `n` 条已送到，原子重写 `pending.ndjson` 去掉它们
  - `pub fn refuse(&mut self, n: usize) -> io::Result<()>`：前 `n` 条移进 `refused.ndjson`（P8）
  - `pub fn take_page(&mut self, store: &str, records: Vec<Map<String, Value>>, seq: u64, now: u64) -> io::Result<()>`：`store` 和 `meta.json` 里的不同就先清空缓存；追加进 `cache.ndjson`；`meta.json` 存 `{"store","seq","at":now}`
  - `pub fn cursor(&self) -> (Option<String>, u64)`：缓存的 `store` 和 `seq`
  - `pub fn synced_at(&self) -> Option<u64>`：上次拉成功的时间
  - `pub fn records(&self, scope: Option<&str>) -> Vec<Map<String, Value>>`：缓存里每个 `id` 最新的一条（按 `seq`），再接上 `pending` 里缓存没有的（同 `id` 时 `pending` 的算新），按 `scope` 筛

- [ ] **Step 1: 写测试**（`store.rs` 里，用 `tempfile`）：
  - `hold_survives_reopen`：`hold` 2 条，重新 `open`，`pending` 还是 2 条。
  - `sent_removes_the_first_n`；`refuse_moves_to_refused_file`。
  - `newest_per_id_wins`：缓存里同 `id` 两条，`records` 只给 `seq` 大的。
  - `pending_overrides_cache`：缓存有 `id=a`，`pending` 有新的 `id=a`，`records` 给 `pending` 的。
  - `new_store_resets_the_cache`：先用 store `s1` 拉 3 条，再用 `s2` 拉 1 条，`records` 只剩 1 条，`cursor` 是 `(Some("s2"), seq)`。
  - `a_cut_last_line_is_skipped`：`cache.ndjson` 末行写半截，`open` 不报错，其余记录都在。
- [ ] **Step 2:** `cargo test -p rapp-service gather::store` 失败。
- [ ] **Step 3:** 实现。载入时缓存里被取代的旧行超过 1000 行且多于存活行时，原子重写一次 `cache.ndjson`。
- [ ] **Step 4:** 测试通过，clippy 无告警。
- [ ] **Step 5:** 提交 `feat(service): gather 的本机存储`。

### Task 5: 本机服务：补交、拉取和 IPC

**Files:**
- Modify: `rust/service/src/gather/mod.rs`、`rust/service/src/outbox/send.rs`（`Conn` 加 `post_json`）、`rust/service/src/ipc.rs`（加 `gather_add`、`gather_ls` 两个命令）、`rust/service/src/state.rs`（`State` 加 `gather: crate::gather::Gather`）、服务启动处（和 `outbox::spawn` 同处）启动 `gather::spawn`
- Modify: `rust/service/Cargo.toml` 的 `[dev-dependencies]` 加 `rapp-center = { path = "../../services/center" }`，测试里起真的中心服务

**Interfaces:**
- Consumes: Task 4 `Store`；`crate::outbox::StateDial`、`crate::outbox::send::{connect, Conn}`、`crate::outbox::backoff`、`state.sinks.dest(...)`、`crate::sink::own_id(&state)`；`state.own_name.name.get()`；终端列表 `crate::term::local(state, &json!({"op":"told"}), wait)`（行上有 `id`、`name`、`host_agent`、`by`）。
- Produces:
  - `Conn::post_json(&mut self, path: &str, body: &Value) -> Result<(u16, Bytes), &'static str>`（5xx 和 I/O 是 Err）
  - `pub struct Gather`（`Mutex<Store>` + 唤醒用的 `Notify` + `status: Mutex<Status>`），`pub enum Status { Unknown, Ok, NoCenter, TooOld }`
  - `pub fn spawn(state: Arc<State>) -> JoinHandle<()>`：补交任务
  - IPC `{"cmd":"gather_add","records":[…],"session"?: "<RAPP_TERM>","who"?: "host|person|program"}` → `{"ok":true,"sink":bool,"why":"queued"|"no_center"|"too_old","ids":[…]}`；不合格 → `{"ok":false,"error":"第 <n> 条：<why>"}`
  - IPC `{"cmd":"gather_ls","scope"?: "<id>"}` → `{"ok":true,"records":[…],"pending":[<id>…],"from":"center"|"local","synced_at":<秒>|null,"why"?: "no_center"|"too_old"|"offline"}`

- [ ] **Step 1: 写测试**（`gather/mod.rs`；补全和判断是纯函数，联网的用 `rapp_center::serve` 在 127.0.0.1 随机端口起一个真的，拨号用 `Dest::Local(port)` 的 `StateDial`，或者给补交和拉取函数一个 `impl Dial` 参数以便测试）：
  - `fill_adds_device_id_session_who_name`：`fill(rec, Ctx{device:"250068177", session:Some("term:pty:a"), who:Who::Host, name:"boss"}, now)` 补出 `by.device`、`by.who="host"`、`by.name="boss"`、`ref.session="250068177/term:pty:a"`、`id` 形如 `250068177-<at>-<6hex>`；已写的键不动。
  - `who_default`：调用者终端行 `host_agent:true` → host；行的 `by.term` 是 Host Agent 终端的 `id` → host；其余、或不在终端 → person；命令给了 `who` 就用它。
  - `add_holds_before_reply`：没有中心服务时 `gather_add` 回 `sink:false, why:"no_center"`，`pending.ndjson` 里有。
  - `bad_record_is_refused_and_not_held`。
  - `offline_ten_then_all_arrive_once`：无中心服务时加 10 条，再起中心服务，补交后中心服务 `since` 正好 10 条、`id` 各不同，`pending` 为空。
  - `resend_after_lost_reply_is_one_record`：同一批送两次（模拟 200 丢了），中心服务每个 `id` 只有一条。
  - `pending_goes_in_batches`：2500 条 → 至少 2 次 `add`，每次 ≤2000 条、≤4 MiB。
  - `old_center_is_too_old`：`/v1/routes` 没有 `gather`（用 fake，或起中心服务前把它从路由里去掉做不到就用 `send::fake::Fake` 扩一个 `routes` 回复）→ `Status::TooOld`，记录留在 `pending`，`gather_add` 回 `why:"too_old"`。
  - `refused_batch_moves_aside`：中心服务回 400 的一批进 `refused.ndjson`，后面的照送（P8）。
  - `ls_pulls_then_falls_back`：有中心服务时 `gather_ls` 的 `from:"center"`、含别的设备推的记录；停掉以后 `from:"local"`、`synced_at` 是上次的时间，记录还在。
- [ ] **Step 2:** `cargo test -p rapp-service gather` 失败。
- [ ] **Step 3:** 实现：
  - 补交任务：等 `Notify`（`gather_add` 和 `sinks` 变化都唤醒）或退避到时；有 `dest` 才动；`connect` 后 `GET /v1/routes`，没有 `gather` 就 `TooOld`，10 分钟后或 `dest` 变了再看；按 2000 条和 4 MiB 分批 `POST /gather/v1/add`，200 → `sent(n)`，4xx → `refuse(n)` 并 `log.event(Lvl::Warn,"gather_refused",{"n":n,"status":s})`，5xx 和断线 → `backoff(fails)` 后重试。
  - 拉取：`gather_ls` 时先拉，整次最多 3 秒：从 `cursor` 起 `GET /gather/v1/since?seq=<n>&limit=1000`，`more` 为真就接着拉，最多 20 页；换了 `store` 从 0 拉。拉不到就用本机的。
  - 日志只记条数，不记记录内容。
- [ ] **Step 4:** `cargo test -p rapp-service` 全过（`--no-fail-fast`；负载导致的偶发失败单独重跑并说明），clippy 无告警。
- [ ] **Step 5:** 提交 `feat(service): gather 补交和 IPC`。

### Task 6: 命令：参数解析和记录组装

**Files:**
- Create: `rust/cli/src/gather.rs`
- Modify: `rust/cli/src/args.rs`（`Cmd::Gather { what: crate::gather::What, json: bool }`，`"gather" => crate::gather::parse(rest)...`，`USAGE` 加 5 行，照规格 §6.3 的写法）、`rust/cli/src/main.rs`（`mod gather;` 和分派）、`rust/cli/Cargo.toml`（加 `rapp-gather.workspace = true`）

**Interfaces:**
- Produces（`rust/cli/src/gather.rs`）：
  - `pub enum What { Add(AddArgs), AddStdin { scope: Option<String>, strict: bool }, Link { scope: String, from: String, to: String, rel: String, text: Option<String>, layer: Layer, strict: bool }, Move { id: String, layer: Layer }, Ls(LsArgs), Watch { scope: String } }`
  - `pub struct AddArgs { scope: String, layer: Layer, kind: String, title: String, key, state, text, url, file, commit, src: Option<String>, at: Option<u64>, until: Option<u64>, value: Option<f64>, unit: Option<String>, who: Option<String>, strict: bool }`；`pub enum Layer { Project, Personal }`（默认 `Personal`）
  - `pub struct LsArgs { scope: String, layer: Option<Layer>, kind: Vec<String>, key: Option<String>, last: Option<u64> /*秒*/, md: bool }`
  - `pub fn parse(args: &[String]) -> Result<(What, bool), String>`
  - `pub fn parse_when(s: &str, now: u64) -> Result<u64, String>`（P5）、`pub fn parse_last(s: &str) -> Result<u64, String>`
  - `pub fn card(a: &AddArgs, scope_id: &str, now: u64) -> Map<String, Value>`：组一条卡片记录（`v:1`、`at` 默认 `now`、`ref` 只放给了的、`by` 只放 `who`（有的话）——其余由本机服务补，P3）
  - `pub fn link(…) -> Map<String, Value>`（`type:"link"`、`link:{from,to,rel}`，`rel` 默认 `depends`）
  - `pub fn session_env(v: Option<String>) -> Option<String>`（空串当没有）

- [ ] **Step 1: 写测试**（`gather.rs` 里）：
  - `parses_add_with_flags`：`add --scope rapp --kind delivery --title 做完了 --state done --url https://x --json` → `What::Add`，`layer == Personal`，`json == true`。
  - `value_needs_unit`：只给 `--value` 没给 `--unit` → Err。
  - `parses_link_move_ls_watch`：`link --scope rapp --from a --to b` 的 `rel == "depends"`；`move <id> --layer project`；`ls --scope rapp --kind item --kind risk --last 7d --md`（`last == 604800`）；`watch --scope rapp --json`。
  - `refuses_bad_usage`：`add` 缺 `--scope`、`--title`、`--kind`；`--layer team`；`--who robot`；`ls --json --md` 同时给。
  - `when_formats`：`parse_when("now", 100) == 100`、`"1797150000"`、`"2026-12-13T20:00:00+09:00" == 1797159600`、`"昨天"` Err。
  - `card_shape`：`card(...)` 的结果 `check` 前补上 `id`、`by.device` 后能过 `rapp_gather::check`；没给的可选键不出现。
  - `empty_rapp_term_is_no_session`：`session_env(Some("".into())) == None`。
  - `usage_lists_gather`：`USAGE` 含 `rapp gather add`、`rapp gather ls`。
- [ ] **Step 2:** `cargo test -p rapp gather`（包名照 `rust/cli/Cargo.toml`）失败。
- [ ] **Step 3:** 实现解析和组装。
- [ ] **Step 4:** 测试通过，clippy 无告警。
- [ ] **Step 5:** 提交 `feat(cli): rapp gather 的参数和记录组装`。

### Task 7: 命令：运行（add/link/move/ls/watch）

**Files:**
- Modify: `rust/cli/src/gather.rs`（`pub async fn run(what: What, json: bool)`）
- Modify: `docs/superpowers/specs/2026-12-02-rapp-center-sync-design.md`（内置能力列表里加一行 `gather`，指向画布规格）

**Interfaces:**
- Consumes: Task 5 的 IPC `gather_add`、`gather_ls`；Task 6 的类型；`crate::ctx::known_projects`、`crate::ctx_store::pick`、`crate::center::url`；`crate::out::Out`；`emit.rs` 的 `NOT_SENT`（exit 3）写法。
- Produces:
  - `pub fn resolve_scope(word: &str, all: &[Project]) -> Result<String, String>`：`free` 原样；否则 `pick`，重名列候选，找不到说「不知道项目 <word>」并列出已有的
  - `pub fn md_table(recs: &[Map<String, Value>], pending: &BTreeSet<String>, tz: impl Fn(u64) -> String) -> String`：列「时间 | 种类 | 状态 | 标题 | 谁 | 出处」，`|` 转义成 `\|`，换行换成空格，未送出的标题后加「（未送出）」，个人层的加「（个人）」
  - `pub fn text_lines(…) -> String`：一行一条，`MM-DD HH:MM  种类  状态  标题  谁`
  - `pub fn filter(recs, &LsArgs, now) -> Vec<…>`（P5、P6）

- [ ] **Step 1: 写测试**：
  - `scope_by_name_and_free`：项目表 `[{id:"p1abcd",name:"rapp"},{id:"p2",name:"dup"},{id:"p3",name:"dup"}]`：`rapp` → `p1abcd`，`p1ab` → `p1abcd`，`free` → `free`，`dup` → Err 含两个候选，`nope` → Err。
  - `md_table_escapes_and_marks`：标题含 `a|b` 和换行；一条在 `pending` 里，一条 `layer:personal`。
  - `filter_rules`：`gone` 不出；`--key item:` 前缀；`--last`；`--layer`；文字新的在前、json 按 `seq` 且未送出的在后。
- [ ] **Step 2:** 测试失败。
- [ ] **Step 3:** 实现 `run`：
  - `add`/`link`：解析 `scope` → 组记录 → IPC `gather_add`（带 `session`、`who`）。连不上本机服务：照 `emit` 说「没有记下：连不上这台电脑的 rApp 服务」，exit 3（这里记录没落地，所以无论 `--strict` 都失败）。`--json` 输出 `{"sink":bool,"why":…,"ids":[…]}`；不带 `--json` 时：`queued` 不打印，`no_center` 打印「记在本机了：没有中心服务可收」，`too_old` 打印「记在本机了：中心服务版本旧，还不能用」。`--strict` 且没送出 → exit 3。不合格 → `Out::fail("bad_record", …)`，exit 非 0。
  - `add --stdin`：一行一条 JSON，空行跳过；`--scope` 给了就覆盖每条的 `scope`；一次最多 2000 条一批交给 IPC，读不懂的行 → 说第几行，什么都不交。
  - `move`：`gather_ls` 找这个 `id`（找不到 → 「没有这条记录」），改 `layer`，去掉 `seq`，原样 `gather_add`。
  - `ls`：`gather_ls` → `filter` → 文字 / `--md` / `--json`。`from == "local"` 时先打印一行「连不上中心服务，下面是本机有的，截至 <本地时间>」（`--json` 时这行写到 stderr）；`too_old` 写「中心服务版本旧，还不能用，下面是本机有的」。没有记录写「还没有记录」。
  - `watch`：先取一次记下已有的（不打印），之后每秒 `gather_ls`，新 `id` 或 `seq` 变了就打印一行（`--json` 一行一条记录）；本机服务连不上时等 2 秒再试，不退出。
- [ ] **Step 4:** `cargo test -p rapp`、clippy 无告警。
- [ ] **Step 5:** 本机冒烟（用 `cargo build -p rapp -p rapp-service -p rapp-center` 出的二进制，起一个临时 `rapp-center` 和一个 `RAPP_LOCAL` 指向临时目录的 `rapp-service`，**不要动正在用的服务**；如果起临时服务做不到，跳过并在任务单写明）：`add` 两条、`ls --md`、同 `id` 再推只剩一条、`free`+`project` 被拒并写明原因、样例 9 条 `add --stdin` 全收。
- [ ] **Step 6:** 提交 `feat(cli): rapp gather 的 5 条命令`。

### Task 8: 门禁、任务单、合并

**Files:**
- Modify: `tasks/todo.md`（加「项目画布第 1 段：设备上验收」，列规格 §15 第 1 段 9 条里没在测试里覆盖的：1 跨设备 3 秒、2 真断网 10 条、6 `--md` 在阅读页里看、9 对着已装的旧中心服务）

- [ ] **Step 1:** 在 worktree 跑完整门禁：`cd rust && cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`。gui 没改，不跑 flutter；swift 没改，不跑。预期全过。
- [ ] **Step 2:** 跑 `python3 docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/validate.py`，仍是 28 项通过。
- [ ] **Step 3:** 写 `tasks/todo.md`，提交 `docs(todo): 项目画布第 1 段的设备验收`。
- [ ] **Step 4:** 整支分支交给一个新的审阅 agent（opus），按规格 §5、§6、§15 第 1 段和本计划核对；改完再跑 Step 1。
- [ ] **Step 5:** `git merge main` 解冲突、再跑 Step 1；然后在本机 `main`：`git merge --no-ff feat/canvas-gather -m "merge: 项目画布第 1 段：汇聚（feat/canvas-gather）"`。不改版本号、不推送。
