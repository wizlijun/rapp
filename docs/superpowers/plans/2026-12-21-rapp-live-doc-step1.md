# Live documents, step 1 Implementation Plan（实时文档第 1 步）

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机上开着的文档在电脑上一改就自己更新；断网能看，连上自己补齐；做成默认关的只读组件「实时文档」。

**Architecture:** 服务里加组件 `docs`：盯有人开着的文件、每一版留一份、用一条新的长请求 `doc_watch` 推「变了」。手机的 hub 听推送，用现有的 `res_get` 取内容，核对 `rev`，断了自己重连，只把结果告诉 app。阅读页加 `update`，只换变了的段；Dart 显示状态行和「刷新」。

**Tech Stack:** Rust（新 crate `rapp-docs`，以及 rapp-net / rapp-conn / rapp-service / rapp-hub / rapp-testkit）、TypeScript（`gui/pages`）、Swift、Kotlin、Flutter/Dart。

**Spec:** `docs/superpowers/specs/2026-12-21-rapp-live-doc-design.md`

## Global Constraints

- **不写任何文档文件。** 只写 `<数据>/local/docs/` 和手机上现有的副本目录。
- 组件 id `docs`，`default_on: false`，`config_version: 0`。没开过就不建 `docs/` 目录。
- 数字：每 300 ms 看一眼；变了隔 200 ms 再看，两次一样才读，最多等 2 s；变成 0 字节多等 1 s；没了等 2 s 才算 `gone`；最后一个看的人走了 3 s 后停；最多 64 篇、每篇最大 2 MB（2 × 1024 × 1024）；报平安 20 s，手机 40 s 没声音当断了；每篇每秒最多取一次；重连等 1、2、4、8、15 s，以后都是 15 s。
- 版本库：过一天的同一个 10 分钟留最后一版；最近 200 版或 30 天；总共 500 MB；每篇最后一版不删。
- 规格 §10 列的测试文件只许加行，不许删行、改行。
- `Op` 只加 `DocWatch`，不改已有请求的字段。`DocWatch` 不进访客名单。`rapp_service::Opts` 不加字段（二十来处测试在逐字段写它）。
- 界面字先写英文，再中文、日文；改 ARB 后跑 `scripts/gen-l10n.sh <片>`，生成的 `.dart` 一起提交。文案照抄规格 §6.3。
- 日志（`service.log`、`hub.log`）不写文档路径和内容。
- 不改版本号、不打 tag、不推送。`Cargo.lock` 只许多出 `rapp-docs` 这一项和对它的引用。每组只合进 `feat/live-doc`，Task 5 过了才由 Host 决定合 main（合 main 会自动发版）。
- 编译和测试前加 `nice -n 19`，不跑并发压力测试。各 worktree 用自己的 `rust/target`。先 `export PATH="$HOME/.cargo/bin:$HOME/development/flutter/bin:$PATH"`。
- 提交只带自己的文件：`git add -- <路径> && git commit -- <路径>`。

## Review Focus

1. **没登录过的手机一打开文档，设备就被标成「需要密码」。** 走中继时每个请求都是一次 hello，拒绝会经过 `Hub::heard`（`rust/hub/src/link.rs:948`）。期望：文档页写「先登录」，设备状态不变。→ Task 2 `a_guest_is_told_to_log_in_and_the_device_is_not_marked`（直连、中继各一遍）。
2. **第一次请求走中继就失败。** 照抄标签推送会套 `QUIET`，而 `QUIET` 遇到刚建的中继链接直接返回 `Relayed`（`rust/hub/src/link.rs` `request_now`）。期望：没有现成链接时也听得到。→ Task 2 `the_first_request_through_the_relay_works`。
3. **改了内容，大小和修改时间都没变。** 期望：手机上仍是新内容。→ Task 2 `same_size_and_time_is_still_fetched`。
4. **改脚注、链接定义或标题，影响到没改的段。** 期望：和整篇重画一样。→ Task 3 `an update equals a full draw`。
5. **页面进程被系统回收后重载。** 期望：重载出来是最新一版，不是刚打开时那一版。→ Task 3 iOS `testAReloadedReaderShowsTheLatestDocument`。

---

## 并行分组

| 组 | 分支（从 `feat/live-doc` 开） | 任务 | 依赖 | 这组的验收（一句话） |
|---|---|---|---|---|
| A 电脑和 hub | `feat/live-doc-rust` | T1 → T2 | 无 | 只用测试里的手机 hub，文件连改 30 次后副本和文件逐字一样，规格 §10 的 Rust 测试没删一行 |
| B 页面和外壳 | `feat/live-doc-page` | T3 | 无 | 停在中间读，前面插 20 行眼前不动；不调用 `update` 时画出来的和以前逐字一样 |
| C 应用 | `feat/live-doc-app` | T4 | B 的第一个提交（`readerUpdate` 的 Dart 接口）；A 的事件只按本文的 JSON 写，用假 hub 测 | 规格 §6.3 每一行都有测试；组件关着时只多一个「刷新」 |
| 合并的人（A 组接着做） | `feat/live-doc` | T5 → T6 | A、B、C 都合进来 | 规格 §11 的 13 条逐条有证据 |

- **A、B 同时开工**；C 等 B 的第一个提交，十几分钟。设计稿让 T4 等 T2、T3 做完，这里靠先定死接口提前开工。
- 合并顺序 A → B → C。C 里要真机的几条，合完再做。

**文件重叠**：A 只碰 `rust/`；B 碰 `gui/pages/`、`gui/assets/pages/`、`gui/ios/`、`gui/android/` 和三个通道文件（`gui/lib/{mobile,ios,android}_channel.dart`）；C 碰 `gui/lib/` 的其余部分和 `gui/test/`。**没有两组改同一个文件。** 三处要对齐的是接口，不是文件：`doc` 事件（A↔C）、`readerUpdate`（B↔C）、组件的两个 code（A↔C）。要改接口，先改本文再改代码，并告诉另外两组。

**Windows**：T1、T2 的 Rust 在 Windows 上也编、也跑，T4 的 Dart 在 Windows 门禁里也测。T3 不碰。A 组**每次提交前**在本机跑：

```bash
cd rust && nice -n 19 cargo check --target x86_64-pc-windows-gnu --keep-going -p rapp-docs -p rapp-net -p rapp-conn -p rapp-service -p rapp-hub -p rapp-testkit --tests
```

（T1 只要 `-p rapp-docs -p rapp-service --tests`。）合 main 前，在 Windows 机器上过一遍 `scripts/check-windows.ps1`，见 Task 5。

## 工作量（重估）

总方案写的是 1–2 天，没算开关和版本库。这些活由小弟做，所以按小弟的实际用时估。依据是仓库里的提交时间：汇报位置（5 个任务）从计划到合并 1 小时；画布页一段 70 分钟；迷宫组 B（纸面 1.5 天，和本文 A 组差不多大）4 小时；迷宫合并时全量 `cargo test` 65 分钟、`flutter test` 53 分钟。

| 任务 | 估计 | 说明 |
|---|---|---|
| T1 开关和版本库 | 1–1.5 小时 | 原来没算的部分 |
| T2 盯文件、推送、hub | 2.5–3.5 小时 | 最重的一块 |
| T3 页面和两个外壳 | 1.5–2 小时 | |
| T4 应用 | 1.5–2 小时 | |
| T5 全链路和零回归 | 3–4 小时 | 其中约 2 小时是跑全量门禁 |
| **三组并行，到 T5 做完** | **7–9 小时** | 一个人顺着做是 10–13 小时 |
| Windows 门禁 | 另算半天 | 迷宫那次跑了两轮，当晚过 |
| T6 灰度 | 动手 1–2 小时，**等至少 5 天** | 本机 3 天、Host 的电脑 2 天；手机要等 TestFlight |

最没把握的是 T5 的真机项：要峻哥的手机解锁在手边。

## 文件一览

| 文件 | 组 | 做什么 |
|---|---|---|
| `rust/docs/`（新 crate `rapp-docs`） | A | 纯计算：`rev`、文档 id、冲突记号、日志行、清理规则 |
| `rust/service/src/docs/{mod,store,watch,component,serve}.rs`（新） | A | 版本库、盯文件、组件、`doc_watch` |
| `rust/service/src/{lib,state,peer,ipc}.rs`、`rust/net/src/msg.rs` | A | 登记组件、`State.docs`、一个分支、访问记录、新请求 |
| `rust/hub/src/docs.rs`（新）、`rust/hub/src/{lib,link,res}.rs`、`rust/conn/src/res/store.rs` | A | 听推送、取、核对、重连 |
| `rust/testkit/tests/docs.rs`（新） | A | 全链路（`#![cfg(unix)]`，和 `res.rs` 一样要真的终端程序） |
| `gui/pages/src/{pieces.ts（新）,reader.ts}`、`gui/pages/static/reader.css`、`gui/assets/pages/` | B | 只换变了的段 |
| `gui/ios/Runner/{WebPreview,IosPlugin}.swift`、安卓 `ReaderView.kt`、`RappApplication.kt`、三个通道 Dart | B | `readerUpdate` |
| `gui/lib/view/live_doc.dart`（新）、`gui/lib/view/{reader,show_copy,doc_actions,doc_companions}.dart` | C | 状态、状态行、刷新 |
| `gui/lib/hub_client.dart`、`gui/lib/term/open_file.dart`、`gui/lib/ui/main_state.dart` | C | 收事件、把来源接到阅读页 |
| `gui/lib/l10n/{phone,service}/` | C | 三语 |

---

### Task 1: 开关和版本库（组 A，碰 Windows）

**Files:**
- Create: `rust/docs/Cargo.toml`、`rust/docs/src/{lib,log,prune}.rs`；`rust/service/src/docs/{mod,store,component}.rs`
- Modify: `rust/Cargo.toml`（members 和 workspace.dependencies）、`rust/service/Cargo.toml`、`rust/service/src/lib.rs`（`mod docs;`，在 Host 组件之后登记）、`rust/service/src/state.rs`
- Test: 各文件的 `mod tests`；`rust/testkit/tests/docs.rs`

**Interfaces（Produces）:**

```rust
// rapp-docs：依赖只有 serde、serde_json、sha2；不读写文件、不联网
pub fn rev(bytes: &[u8]) -> String;                 // sha256，小写十六进制，64 位
pub fn doc_id(path: &str) -> String;                // "d_" + sha256(path) 的前 16 位
pub fn has_conflict_marks(text: &str) -> bool;      // 行首依次有 "<<<<<<< "、整行 "======="、">>>>>>> "
pub mod log {
    pub enum How { External, App, Cli, Restore, Merge }   // 小写
    pub struct Row { pub n: u64, pub rev: String, pub prev: Option<String>, pub at: u64, pub how: How,
                     pub by: Option<String>, pub mid: Option<String>, pub bytes: u64 }
    pub fn parse(text: &str) -> (Vec<Row>, usize);        // 好的行，和丢掉的坏行数
}
pub mod prune {
    pub fn keep(rows: &[Row], now_ms: u64) -> Vec<u64>;   // 留下的 n，从小到大
    pub fn over(docs: &[(String, Vec<Row>)], cap: u64) -> Vec<(String, u64)>;  // 超出 cap 时要删的 (doc, n)，最旧的先
}

// rust/service/src/docs/store.rs（同步，调用方放进 spawn_blocking）
pub struct Kept { pub doc: String, pub epoch: String, pub n: u64, pub rev: String, pub at: u64, pub stored: bool }
pub enum Trouble { Full, Unwritable }
impl Store {
    pub fn new(home: &Path) -> Store;                                  // 不碰磁盘
    pub fn note(&self, path: &Path, bytes: &[u8], now_ms: u64) -> Kept;
    pub fn prune(&self, now_ms: u64);
    pub fn trouble(&self) -> Option<Trouble>;                          // 下一次写成功就清掉
}

// rust/service/src/docs/mod.rs；State 加 `pub docs: Arc<docs::Docs>`（prelogin 里也建，不碰磁盘）
pub const ID: &str = "docs";
impl Docs { pub fn new(home: &Path) -> Docs; }
```

- `component::SPEC`：`name: "实时文档"`，`desc: "手机上开着的文档，电脑上一改就自己更新"`，`run_as: RunAs::User`。只在 `opts.data_root` 有值时登记。T1 里 `run` 只报 `running` 并等 `stopped()`。
- `note` 的规矩：`rev` 和上一版一样，不加行、`n` 不变；否则先写 `v/<rev>`（临时文件、fsync、改名），再给日志加一行并 fsync。目录用 `rapp_net::private::dir`，文件用 `rapp_net::config::write_private`。写不下时 `stored: false`，`n` 在内存里照加。
- 每次 `note` 先看 `docs.json` 在不在：不在就换新 `epoch`（`"e_"` + 8 位随机十六进制），`n` 从 1 数。
- `v/<rev>` 在没有任何一行再用它时才删。重写日志用临时文件加改名。

- [ ] **Step 1: 写 `rapp-docs` 的测试**
  - `rev_is_sha256_of_the_bytes`：`rev(b"abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"`；`rev(b"a\n") != rev(b"a\r\n")`。
  - `conflict_marks_need_all_three_in_order`：三行齐 → true；只有 `=======`（setext 标题的下划线）→ false；记号前有缩进 → false。
  - `a_cut_last_line_is_dropped`：两行好的加半行 → `(2 行, 1)`。
  - `three_hundred_versions`：一天之内每 2 分钟一版共 300 版 → 全留（都在 30 天内、都不到一天）。
  - `a_day_old_keeps_the_last_of_ten_minutes`：两天前同一个 10 分钟桶里 5 版 → 只留最后一版；`how: App` 的那版也留。
  - `old_ones_keep_two_hundred`：300 版都在 40 天前、每版隔 20 分钟 → 留 200 版，是 `n` 最大的 200 个。
  - `over_the_cap_takes_the_oldest_but_never_a_last_one`：两篇，A 只有 1 版且最旧 → 删的全是 B 的旧版，A 的那版还在。
- [ ] **Step 2:** `cd rust && nice -n 19 cargo test -p rapp-docs` → 编不过（函数还没有）。
- [ ] **Step 3:** 实现 `rapp-docs`，再跑 → 全过。提交 `feat(docs): 实时文档的校验值、版本日志和清理规则`。
- [ ] **Step 4: 写 `Store` 的测试**
  - `nothing_is_made_until_the_first_version`：`Store::new` 后 `home/docs` 不存在。
  - `the_same_content_is_one_version`：同内容 `note` 两次 → `n` 都是 1，日志 1 行；换内容 → `n == 2`，`prev` 是第一版的 `rev`；再换回第一版 → `n == 3`，`v/` 里仍是 2 个文件。
  - `versions_go_on_after_a_restart`：新建一个 `Store` 再 `note` → `n` 接着加，`epoch` 不变。
  - `a_cut_log_goes_on`：把日志最后一行截掉一半，再 `note` 新内容 → 不崩，新行能读出来。
  - `a_full_disk_still_counts`：用测试专用的写函数让写入返回 `StorageFull` → `stored == false`、`n` 加了 1、`trouble() == Some(Full)`；写入恢复后再 `note` → `trouble() == None`，`n` 不倒退。
  - `a_deleted_store_is_a_new_epoch`：删掉 `docs/` 后 `note` → 新 `epoch`、`n == 1`。
  - `#[cfg(unix)] only_this_user_can_read_it`：目录 0700，文件 0600。
- [ ] **Step 5:** `nice -n 19 cargo test -p rapp-service docs::` → 失败；实现 `store.rs`；再跑 → 全过。
- [ ] **Step 6: 写组件的测试**（`rust/testkit/tests/docs.rs`，用 `common::res_rig::Rig`）
  - `off_by_default_and_leaves_no_trace`：起服务 → `components` 里 `docs` 的 `on == false`、`default == false`、`status == "off"`，`name_code == "comp_name_docs"`；列表第一个仍是 `load`；`<home>/docs` 不存在。
  - `switched_on_it_runs_and_still_makes_nothing`：`set_component on` → `status` 到 `running`，`<home>/docs` 仍不存在；`off` → 3 秒内 `off`。
- [ ] **Step 7:** 实现组件和登记；`nice -n 19 cargo test -p rapp-testkit --test docs --test components` → 全过。
- [ ] **Step 8:** `nice -n 19 cargo clippy -p rapp-docs -p rapp-service -p rapp-testkit --all-targets -- -D warnings` 干净；跑上面的 Windows 交叉检查；提交 `feat(service): 「实时文档」组件，默认关，带版本库`。

### Task 2: 盯文件、推送、手机 hub（组 A，碰 Windows）

**Files:**
- Create: `rust/service/src/docs/{watch,serve}.rs`、`rust/hub/src/docs.rs`
- Modify: `rust/net/src/msg.rs`、`rust/service/src/peer.rs`（`serve_value` 加一个分支）、`rust/service/src/ipc.rs`（`in_history` 不列的 op 里加 `doc_watch`）、`rust/service/src/docs/component.rs`、`rust/hub/src/lib.rs`（命令分发、`Hub.docs`）、`rust/hub/src/link.rs`（`aside`）、`rust/hub/src/res.rs`（把 `get` 里「取并记一行」抽成 `bring`，行为不变）、`rust/conn/src/res/store.rs`（只加 `doubt`）
- Test: 各文件的 `mod tests`、`rust/testkit/tests/docs.rs`

**Interfaces:**
- Consumes: Task 1 的 `Store`、`rev`、`has_conflict_marks`；`res::local::open(state, term, path, true, ("out", peer.id))`、`res::local::alive`；`components::off_reply`。
- Produces（服务）:

```rust
// msg.rs
DocWatch { term: String, path: String, #[serde(default, skip_serializing_if = "String::is_empty")] have: String },

// watch.rs
pub enum DocState { Ok, Readonly, Gone, TooBig, Off }           // 线上写 ok readonly gone too_big off
pub struct Now { pub doc: String, pub epoch: String, pub n: u64, pub rev: String, pub size: u64, pub at: u64, pub state: DocState }
impl Docs {
    pub fn watch(&self, real: PathBuf) -> Result<Watching, &'static str>;   // Err("too many")，超过 64 篇
    pub fn looks(&self) -> u64;                                             // 一共看了几眼，测试用
    pub fn crash_next(&self);                                               // 让正在跑的组件出一次错，测试用
}
pub struct Watching { pub now: tokio::sync::watch::Receiver<Option<Now>> }  // drop 就是不看了
```

`Service` 加 `#[doc(hidden)] pub fn docs(&self) -> &docs::Docs`，给测试拿 `looks` 和 `crash_next`。

- Produces（hub，C 组照这个写）。命令：
  - `{"cmd":"doc_watch","tag":"r1","on":true,"id":"<设备>","addr":"rapp://…","fetch":false}`。同一个 `tag` 再发一次就是重来。`fetch: true`（人点了「刷新」）先取一次，再听。没有回答。
  - `{"cmd":"doc_watch","tag":"r1","on":false}`。

  事件（没有 `req`）：

```json
{"event":"doc","tag":"r1","state":"live","rev":"…","n":42,"at":1797822061500,"path":"…/files/from/…/a.md","fresh":true,"git":false}
{"event":"doc","tag":"r1","state":"catching"}
{"event":"doc","tag":"r1","state":"late"}
{"event":"doc","tag":"r1","state":"away","why":"no_net"}
{"event":"doc","tag":"r1","state":"still","why":"off","path":"…","fresh":false}
```

  - `fresh`：副本的内容换过，界面要重读 `path`。`git`：电脑说 `readonly`。
  - `away.why`：`no_net`（`net_level()` 是 `Down`）或 `offline`。
  - `still.why`：`off`（`component_off` 或 `state: off`）、`old`（`unknown op`）、`login`（`password required`、`not trusted`）、`gone`、`ended`（`no session` 或 `state: ended`）、`too_big`、`denied`（其他拒绝）。`still` 以后不自己重试；只有 `gone` 还接着听，文件回来就回到 `live`。
  - `path`、`fresh` 在 `still` 里只有 `fetch: true` 取成了才有。
  - `rapp_conn::res::store::doubt(dest: &Path) -> io::Result<()>`：把副本的修改时间设成 1970-01-01 后 1 毫秒，内容不动。

实现要点：

- 组件的 `run` 给每篇起一个任务（`JoinSet`）；读盘都在 `spawn_blocking`。组件停下时，把所有 `now` 设成 `off`。组件重启时，原来在看的接着看。
- 组件页状态：平时 `running`；`store.trouble()` 有值时 `degraded`，`Why::coded("comp_docs_full", …, "磁盘满了，更新照推，但不留旧版本")` 或 `"comp_docs_unwritable"`、`"旧版本存不下来，更新照推"`。
- `serve`：组件没开先回 `off_reply("docs")`。20 秒没有行就发 `beat`；每 5 秒 `alive` 一次，只有回 `no session` 才算 `ended`。
- hub 的 `doc_watch` 不套 `QUIET`。读下一行套 40 秒超时。在后台（`hub.quiet()`）时不发请求，等回来。
- 醒来的信号：`hub.net.wake`、`hub.pause_watch()` 变成 false（iOS 上 `pause::resumed` 不会返回，要自己听）。醒来就丢掉旧的流，马上重听。
- 图片：文档里有手机上还没有的图，用 `fetch_refs`，外面套 3 秒。

- [ ] **Step 1: 请求格式的测试**（`msg.rs` 里新加）`doc_watch_round_trips`：`{"op":"doc_watch","term":"pty:k","path":"/a.md"}` 来回一样，不带 `have`；带 `have` 也来回一样。加 `DocWatch`，跑 `cargo test -p rapp-net` → 全过。
- [ ] **Step 2: 盯文件的测试**（`watch.rs`，临时目录，真实时间；每条最多等 5 秒）
  - `three_ways_of_saving_are_seen`：直接改写、写临时文件再改名、删掉 500 ms 后再建 → 每次 `now.rev` 都到新内容的 `rev`，期间没出现过 `Gone`。
  - `thirty_changes_end_on_the_last`：每 50 ms 改一次共 30 次 → 最后 `rev` 等于文件的 `rev`。
  - `an_emptied_file_is_waited_for`：清空，300 ms 后写入 → 没推过空内容的 `rev`。
  - `gone_after_two_seconds_and_back`：删掉 → 2 秒后 `Gone`；再建 → `Ok`。
  - `a_link_in_its_place_is_gone`（unix）：文件换成指向别处的链接 → `Gone`，`rev` 没变成那边的。
  - `git_marks_are_readonly`、`over_two_megabytes_is_too_big`。
  - `nobody_looking_no_looks`：`drop(watching)` 5 秒后，`looks()` 再隔 1 秒不变。
  - `two_watchers_one_look`：同一篇两个人看，1 秒里 `looks()` 的增量不超过 5。
  - `a_document_is_never_written`：上面全跑完，比对文件的内容、权限和修改时间，都是测试自己写的那些。
- [ ] **Step 3:** `cargo test -p rapp-service docs::watch` → 失败 → 实现 → 全过。提交 `feat(service): 盯开着的文档，变了留一版`。
- [ ] **Step 4: 请求的测试**（`rust/testkit/tests/docs.rs`）
  - `the_first_line_says_how_it_stands`：有 `doc`、`epoch`、`n`、`rev`、`size`、`at`、`state == "ok"`、`can == ["watch"]`；改文件 → 下一行 `n` 加 1、`rev` 对。
  - `what_is_refused_and_how`：组件关 → `{"ok":false,"error":"component_off","component":"docs"}`；没交出来的 → `not handed over`；交出来又删了的 → `gone`；没有这个终端 → `no session`；超过 2 MB → `too big`。
  - `a_guest_may_not_watch`：用 `hello_and_send_guest`，`doc_watch` → `password required`，日志有 `guest_refused`（写在 `docs.rs`，不动 `device_password.rs`）。
  - `switched_off_it_says_so_and_stops_looking`：看着时关组件 → 3 秒内收到 `state: "off"`，流关了，`looks()` 不再动。
  - `the_session_s_end_is_told`：结束终端 → 10 秒内 `ended`。
- [ ] **Step 5:** 失败 → 实现 `serve.rs`、`peer.rs` 的分支、`ipc.rs` 一处 → 全过。提交 `feat(service): doc_watch 推「变了」`。
- [ ] **Step 6: hub 的测试**（`docs.rs`，用 `res_rig::Phone`；中继用 `RelayRig`）
  - `a_change_reaches_the_phone`：`doc_watch` → `live fresh:false`；改文件 → `live fresh:true`，`path` 的内容等于文件。
  - `thirty_changes_end_the_same`：连改 30 次 → 最后副本和文件逐字一样；`res_get` 次数不超过经过的秒数加 2。
  - `same_size_and_time_is_still_fetched`：换成一样长的内容，再把修改时间设回去 → 副本是新内容。
  - `the_first_request_through_the_relay_works`：手机强制走中继、没有现成链接 → `live`。
  - `a_guest_is_told_to_log_in_and_the_device_is_not_marked`：直连和中继各一遍 → `still login`；之后的 `presence` 仍是在线，没有 `password required`。
  - `old_and_off_devices`：`fake_device` 回 `unknown op` → `still old`；回 `component_off` → `still off`；带 `fetch: true` 时有 `path`。
  - `a_dead_link_catches_up`：断开（`LanGate`）期间改 10 次 → `away offline`；接上后不给别的信号，16 秒内 `live`（等重试，最长 15 秒），内容一样。
  - `a_changed_network_tries_at_once`：等到第 5 次重试之后，接通并发 `net_changed` → 1 秒内 `live`。
  - `back_from_the_background_it_asks_again`：`presence paused:true`，改文件，`paused:false` → 3 秒内 `live fresh:true`。省电的（`start_quiet_owning`）和不省电的 hub 各一遍；省电的那个在后台时没有发出请求。
  - `a_failed_watch_keeps_the_session`：同一条连接上开着一个会话，`doc_watch` 连续失败 3 次 → 会话没有 `closed`。
  - `off_stops_it`：`on:false` 后改文件 → 2 秒内没有 `doc` 事件。
  - `nothing_names_the_document_in_the_logs`：`service.log`、`hub.log` 里没有文件名。
- [ ] **Step 7:** 失败 → 实现 → 全过。
- [ ] **Step 8:** 跑 `nice -n 19 cargo test -p rapp-net -p rapp-conn -p rapp-hub -p rapp-service --no-fail-fast` 和 `nice -n 19 cargo test -p rapp-testkit --test docs --test res --test res_link --test device_password --test components --test hub_labels --test hub_quiet`；clippy 同 T1（加上 net、conn、hub）；Windows 交叉检查；提交 `feat(hub): 手机听文档变化，自己取、核对、重连`。

### Task 3: 页面只换变了的段（组 B，不碰 Windows）

**Files:**
- Create: `gui/pages/src/pieces.ts`、`gui/pages/test/{pieces,update}.test.ts`
- Modify: `gui/pages/src/reader.ts`、`gui/pages/static/reader.css`、`gui/assets/pages/**`（`npm run build` 生成）；`gui/lib/{mobile_channel,ios_channel,android_channel}.dart`；`gui/ios/Runner/{WebPreview,IosPlugin}.swift`；`gui/android/app/src/main/kotlin/com/rapphub/rapp/{ReaderView,RappApplication}.kt`
- Test: 上面两个 ts、`gui/ios/RunnerTests/RunnerTests.swift`（只加）

**Interfaces（Produces）:**

```ts
// reader.ts：Reader 多一个方法
update(doc: Doc, words: UpdateWords): { changed: number }
export interface UpdateWords { below: { one: string; many: string }; above: { one: string; many: string } }  // many 里的 {n} 换成个数

// pieces.ts
export interface Piece { key: string; tokens: Token[] }
export function pieces(tokens: Token[], links: object): Piece[]
export function plan(old: string[], next: string[]): { keep: [number, number][] }   // 留下的 [旧序号, 新序号]，两边都递增
```

```dart
// MobileChannel；通道方法 'readerUpdate' {id, doc, words}，doc 和创建时的 doc 是同一种 JSON
Future<void> readerUpdate(String id, String doc, String words);
```

定死的做法：

- **一块**：通常是一个顶层 token。HTML token 里开的标签没关上，就和后面的并成一块，直到关上；关不上就并到文末。
- **块的 key**：`raw`；里面有 `[^` 的，再加上全文脚注的顺序和内容；里面有 `[` 的，再加上链接定义（`tokens.links`）。frontmatter 自成一块。
- `show` 按块画，记下每块对应哪些节点；分批的界线落在块之间。`main` 的直接子节点不加任何包裹（大纲靠它们数标题）。
- `plan`：先去掉相同的头尾，中间做最长公共子序列；中间两边相乘超过 400 万，就整段换掉。
- 换完以后：重新给全部标题算 `data-anchor`；重算大纲；从 `diagrams` 里去掉不在页面上的图。
- **锚**：更新前，取第一个下沿在屏幕内、并且会留下来的块，记它的 `top`；更新后按差值 `window.scrollBy`。CSS 加 `overflow-anchor: none`，免得安卓自己再挪一次。
- 上一次还没分批画完就来了更新：先把剩下的画完，再换。
- 变了的段加 `changed` 类，4 秒后去掉。小条的 id 是 `moved`；点它跳到最近的那一处；人自己滚到了也收起来。
- 纯文本（`kind: 'text'`）整篇重画，保住滚动位置。
- 外壳：`doc` 换成最新的一份（重载时给的就是它）；还没 `given` 就只存着；`update` 在页面里抛错，外壳报 `readerFailed`。

- [ ] **Step 1: 先交 Dart 接口**：`MobileChannel.readerUpdate` 和两个平台的 `invokeMethod`。`flutter analyze` 干净。提交 `feat(reader): 通道加「更新内容」`，**告诉 C 组可以开工**。
- [ ] **Step 2: 记下现在画成什么样**：给一组样本（标题、列表、表格、代码、公式、mermaid、脚注、链接定义、批注标记、`<details>` 跨几段、frontmatter、没关上的 `<div>`）存 `show` 后的 `main.innerHTML` 快照。**在改 `reader.ts` 之前提交这个快照。**
- [ ] **Step 3: `pieces.test.ts`**：`<details>` 到 `</details>` 是一块；没关上的 `<div>` 并到文末；改了链接定义，用到它的块 key 变、没用到的不变；`plan(['a','b','c'],['a','x','b','c'])` 的 `keep` 是 `[[0,0],[1,2],[2,3]]`。
- [ ] **Step 4: `update.test.ts`**
  - `show draws what it drew before`：对 Step 2 的快照。
  - `only the changed paragraph is redrawn`：1 MB 文档改一段 → 除那一段外，每个子节点和之前是同一个对象；`changed == 1`。
  - `an update equals a full draw`：样本两两之间，再加改脚注顺序、改链接定义、改重名标题、删图、加图 → `update` 后的 `innerHTML`（去掉 `changed` 类）等于直接 `show` 新文档。
  - `what is being read does not move`：给 `getBoundingClientRect` 打桩，前面插 20 行 → `scrollBy` 的量等于锚下移的量。
  - `changes out of sight are counted`：屏幕下面 3 处 → `#moved` 是「3 changes below」（用传进来的字）；1 处用 `one`；点一下 → `scrollIntoView` 被调，小条收起。
  - `an update during the first draw loses nothing`：`show` 1 MB 后马上 `update` → 等于整篇重画。
  - `the outline follows`、`the same text changes nothing`（`changed == 0`，没有小条）。
- [ ] **Step 5:** `cd gui/pages && npm ci && npx vitest run` → 新的失败 → 实现 → 全过；`npm run typecheck`；`npm run build`；再跑 `npx vitest run`（`build.test.ts` 要过）和 `cd .. && flutter test test/pages_digest_test.dart`。提交 `feat(pages): 阅读页只换变了的段`。
- [ ] **Step 6: iOS**：`ReaderPane.update(_ doc: String, words: String)`。测试 `testAReaderIsUpdatedInPlace`（更新后页面文字是新的，没有重新加载）、`testAReloadedReaderShowsTheLatestDocument`（更新后 `web.reload()` → 文字是更新后的）、`testAnUpdateThatThrowsGivesUp`（`doc` 给坏 JSON → 收到 `readerFailed`）。先 `nice -n 19 scripts/build-ios.sh sim`，再 `nice -n 19 xcodebuild test -workspace gui/ios/Runner.xcworkspace -scheme Runner -destination 'platform=iOS Simulator,name=iPad Pro 13-inch (M5)' -only-testing:RunnerTests` → 全过。
- [ ] **Step 7: 安卓**：`ReaderPane.update(doc, words)`，`doc` 从 `val` 改成 `var`；用 `evaluateJavascript` 的回值判断有没有抛错。先跑 `nice -n 19 scripts/build-android.sh debug`（`gradlew` 不在仓库里，编过一次才有），再 `cd gui/android && nice -n 19 ./gradlew :app:testDebugUnitTest` → 过。
- [ ] **Step 8:** 确认旧测试没动（Task 5 的命令，只看 `gui/pages/test`）；提交 `feat(reader): iOS、安卓的阅读页能就地更新`。

### Task 4: 应用这头（组 C，Dart 在 Windows 门禁里也测）

**Files:**
- Create: `gui/lib/view/live_doc.dart`、`gui/test/view/live_doc_test.dart`、`gui/test/hub_doc_test.dart`
- Modify: `gui/lib/hub_client.dart`、`gui/lib/view/{show_copy,reader,doc_actions,doc_companions}.dart`、`gui/lib/term/open_file.dart`、`gui/lib/ui/main_state.dart`、`gui/lib/l10n/phone/phone_{en,zh,ja}.arb`、`gui/lib/l10n/service/service_{en,zh,ja}.arb`、`gui/lib/l10n/service/comp_words.dart`
- Test: 只在 `gui/test/view/reader_test.dart` 末尾加

**Interfaces:**
- Consumes: Task 2 的命令和 `doc` 事件；Task 3 的 `readerUpdate`、`UpdateWords`。
- Produces:

```dart
// hub_client.dart：doc 事件在 _onLine 最前面按 tag 分出去，不惊动别的监听者（和 res_get_progress 一样）
Stream<Map<String, dynamic>> watchDoc(String tag, {required String device, required String addr});  // 取消订阅 = on:false
void refreshDoc(String tag, {required String device, required String addr});                        // fetch:true

// live_doc.dart
abstract class LiveSource { Stream<Map<String, dynamic>> open(); void refresh(); }
class LiveDoc extends ChangeNotifier {
  LiveDoc(LiveSource source, {required String device, required void Function(String path) onFresh});
  String? line(PhoneL10n w);      // 状态行；null 就不显示
  bool get canRefresh;
  void refresh();
}
// show_copy.dart：ViewFile 多一个可空字段；open_file.dart：FileOpener 多一个可空参数
final LiveSource? live;
final LiveSource? Function(TermFile f)? liveOf;
```

- `liveOf` 只在手机、Pad（有 hub、没有服务）时给；只有 Markdown 和文本的阅读页用它。
- `LiveDoc` 记着「有没有 `live` 过」：没有过又是 `off` 或 `old` 的，`line == null`、`canRefresh == true`。
- 有状态行时不显示原来的 `staleLine`；状态行是 `null` 时，`staleLine` 照旧。
- 收到 `fresh`：`readCopy` 重读，更新「大纲」按钮，调 `readerUpdate`；卡片和大纲标成「文档后来改过」。`readerView` 的创建参数一个字都不加。
- 收到 `ReaderFailed` 换成 `ViewerPage` 后，停掉 `LiveDoc`。
- `DocAction.refresh('refresh', Icons.refresh)`，放在「分享」前面。
- 组件的字：`comp_name_docs` = Live documents / 实时文档；`comp_desc_docs` = Documents open on your phone update as soon as they change on this computer / 手机上开着的文档，电脑上一改就自己更新；`comp_docs_full`、`comp_docs_unwritable` 照 Task 2 的中文，英文 The disk is full. Updates still arrive, but old versions are not kept. / Old versions cannot be saved. Updates still arrive.

- [ ] **Step 1: `hub_doc_test.dart`**：`watchDoc` 发出 `{"cmd":"doc_watch","tag":…,"on":true,"id":…,"addr":…}`；别的 `tag` 的事件收不到；取消订阅发 `on:false`；`doc` 事件不触发 `notifyListeners`；`refreshDoc` 带 `"fetch":true`。
- [ ] **Step 2: `live_doc_test.dart`**：规格 §6.3 每行一条，断言英文和中文整句。另加：
  - `off from the start says nothing and offers a refresh`；`off after live says so`。
  - `git marks are said while it goes on updating`：`git: true` 且 `fresh: true` → 有那句话，`onFresh` 也被调了。
  - `late offers a refresh and live takes it away`。
  - `refresh asks for it once`：连点两下，只发一次，直到有回音。
- [ ] **Step 3: 在 `reader_test.dart` 末尾加**
  - `a file without live is as it was`：`live` 为空 → 没有「刷新」、没有状态行，创建参数的 key 和以前一样。
  - `a change goes to the page`：假来源发 `fresh` → `readerUpdate` 收到新文字，视图没有重建（`made` 仍是 1 条）。
  - `the outline button comes with the second heading`。
  - `a page that fails gives way and is not updated again`：发 `ReaderFailed` → `ViewerPage`；再发 `fresh` → `readerUpdate` 没被调。
  - `leaving the page stops the watch`。
- [ ] **Step 4:** `cd gui && nice -n 19 flutter test test/view test/hub_doc_test.dart` → 新的失败。
- [ ] **Step 5:** 写 ARB，跑 `scripts/gen-l10n.sh phone service`；实现；接 `main_state.dart` 的两处 `FileOpener`（949 行、1009 行附近）。
- [ ] **Step 6:** `nice -n 19 flutter test test/view test/term test/l10n test/hub_doc_test.dart test/ui/components_page_test.dart` 和 `nice -n 19 flutter analyze` → 全过。提交 `feat(reader): 文档自己更新，写明在不在线，能刷新`。

### Task 5: 全链路和零回归（合并的人；过 Windows 门禁）

**Files:**
- Modify: `rust/testkit/tests/docs.rs`（只加）、`tasks/todo.md`（真机步骤）
- 报告：Host 目录的 `crew/live-doc-t5-report.md`（不进仓库）

- [ ] **Step 1:** 按 A → B → C 合进 `feat/live-doc`，再 `git merge main`。
- [ ] **Step 2: 加测试**
  - `three_crashes_leave_the_terminal_alone`：开着一个终端会话；`crash_next()` → 组件 `error`；关、开；重复 3 次 → 会话没断、还能收发；最后文档又能 `live`。
  - `a_full_disk_still_updates`：把 `<home>/docs` 设成只读目录 → 手机照样 `live fresh:true`，组件 `degraded`。
  - `#[ignore] latency_table`：直连和测试中继各改 20 次，打印每次从存盘到 `live fresh:true` 的毫秒数、第 19 名和最大值。
  - `#[ignore] twenty_documents_for_an_hour`：组件开、关各跑一小时，比较服务进程的 CPU 时间；差值不超过 36 秒（1%）。
- [ ] **Step 3: 证明旧断言没改**，应当什么都不打印：

```bash
git diff main...HEAD -- rust/net/src/msg.rs rust/testkit/tests/{res,res_link,device_password,components,hub_labels,hub_quiet}.rs \
  rust/hub/tests/{paused,quiet}.rs rust/conn/src/res/{fetch,store}.rs gui/test/view gui/pages/test/{reader,render,guard}.test.ts | grep -E '^-[^-]'
```

- [ ] **Step 4: 本机门禁**：`cd rust && nice -n 19 cargo test --workspace --no-fail-fast`；`nice -n 19 cargo clippy --workspace --all-targets -- -D warnings`；`cd gui && nice -n 19 flutter analyze && nice -n 19 flutter test`；`cd gui/pages && npx vitest run`；`scripts/build-android.sh debug`。失败的单独重跑；还失败，就在 main 上跑同一条，分清是不是这次带来的。
- [ ] **Step 5: Windows 门禁**：在 Windows 机器上对 `feat/live-doc` 跑 `scripts/check-windows.ps1` → 末行 `EXIT=0`。分支怎么送过去由 Host 安排，这个计划里不推送。
- [ ] **Step 6: 新旧对连**：0.15.250 的 hub 连新服务、新 hub 连 0.15.250 的服务，各取一篇文档 → 都取得到；后一种是 `still old`。旧的二进制从 main 在 `799c6ebf8` 另开 worktree 编。
- [ ] **Step 7: 真机**（要手机解锁）：规格 §11 第 6 到 12 条，逐条记结果；延迟在真手机上录屏，同一 Wi-Fi 和中继各 20 次。没做成的，写「没测」和原因。
- [ ] **Step 8:** 写报告：规格 §11 的 13 条一条一行，附证据；提交 `test(docs): 实时文档的全链路和量数`。交给 Host 决定合不合 main。

### Task 6: 灰度（等 T5 合 main 并发版以后）

**Files:** Create `docs/live-doc.md`

- [ ] **Step 1: 写 `docs/live-doc.md`**，一屏，给人看，先英文后中文：能得到什么；怎么开（组件页，或 `rapp components on docs <设备>`）；怎么关；不更新时看哪里（组件页的状态、手机在那台电脑上登录过没有、`service.log` 的 `component_*`）；旧版本存在哪、怎么删。提交 `docs: 实时文档怎么开、怎么关`。
- [ ] **Step 2: 开之前**，在每台要开的电脑上确认：看文档的手机登录过（文档页没有「先登录」那句话）。
- [ ] **Step 3: 本机**：`rapp components on docs` → `rapp components` 里是「运行中」。看 3 天。每天查：`service.log` 里 `docs` 没有新的崩溃；没有误报「文件不见了」；`<数据>/local/docs` 不超过 500 MB；手机耗电没有明显变多。
- [ ] **Step 4: 两三台 Host 的电脑**，至少一台走中继。看 2 天，查的一样。
- [ ] **Step 5: 当场演示退回**：手机开着文档，`rapp components off docs` → 3 秒内手机写「不再自动更新」；再开，点「刷新」 → 回到实时。
- [ ] **Step 6: 峻哥验收**：在自己手机上看着一个 Agent 改文档，不用手动刷新。过了，再开其余设备。

有一条不满足就关掉那台，记下现象，不往下一步走。

## 规格对照

| 规格 | 任务 |
|---|---|
| §4 开关、一键退回 | T1、T2（`off`）、T6 |
| §5.1 盯文件、§5.2 请求 | T2 |
| §5.3 版本库 | T1，状态显示在 T2 |
| §6.1 hub | T2 |
| §6.2 页面 | T3 |
| §6.3 界面的字 | T4 |
| §7 新旧版本 | T2 `old_and_off_devices`、T5 Step 6 |
| §8 多快 | T5 |
| §9 出错时 | T2、T5 |
| §10 零回归 | T5 Step 3，各组自己先跑 |
| §11 验收和灰度 | T5、T6 |
