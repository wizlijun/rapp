# Live documents, step 2 Implementation Plan（实时文档第 2 步）

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机上点开文档就能批注、改一段，断网也能写；写文件的只有文档所在的电脑，写之前先留一版，合不了就两份都留让人选；Agent 用命令走同一条路。

**Architecture:** 纯计算（改一段、批注标记、找位置、伴随文件）放在 `rapp-docs`，不碰磁盘。服务里 `docs::write` 是唯一的写入口：加锁、留版本、互换、核对。手机的 hub 加待发队列，先落盘再送；页面只回答「选了什么」，界面用 Flutter 画。

**Tech Stack:** Rust（rapp-docs / rapp-net / rapp-conn / rapp-service / rapp-hub / rapp-cli / rapp-testkit）、TypeScript（`gui/pages`）、Swift、Kotlin、Flutter/Dart。不加新的依赖。

**Spec:** `docs/superpowers/specs/2026-12-21-rapp-live-doc-step2-design.md`（下称规格）。第 1 步的规格和计划也要看一眼：`docs/superpowers/specs/2026-12-21-rapp-live-doc-design.md`。

## Global Constraints

- 组件设置 `{"write": false}` 默认关。关着时，一个文档文件、一个 `.note.md` 都不写。
- 所有写入都走 `docs::write`。别处不许出现对文档路径的 `std::fs::write`、`rename`、`File::create`。
- 不写：`.notemd/` 里面的、Vault 根下 `ssot/` 里面的、`.note.md` 本身（只由批注改）、规格 §4.2 表里其余各行。
- 数字：文档最大 2 MB；`old` 加 `new` 最多 32 KB；`quote` 1000 字，`text` 4000 字；`before`、`after` 改段落时 200 字、批注时 30 字；登记过的最多 32 篇；待发 500 条或 5 MB；版本库 500 MB；`index.lock` 超过 10 分钟不算；批注等正文安静 5 秒，最多 30 秒；重算最多 5 次；补标记同一条 10 分钟最多 2 次；待发重试 2、4、8、15 秒，以后 30 秒。
- 新 `Op` 不进访客名单。已有请求的字段不改；`doc_watch` 只加可选的 `v`。不带 `v` 时，电脑回的和第 1 步逐字一样。
- `.note.md` 里只写 note.md 认识的 9 个字段（规格 §9.1）。不往正文里写冲突记号。
- 规格 §14.3 的测试只许加行。唯一的例外：`rust/testkit/tests/docs.rs:43` 的 `config_version` 从 0 改成 1，在 Task 2 里改。
- 日志不写文档路径、文字、批注。测试样本自己编，不从 sotvault 抄进仓库。
- 界面字先英文，再中文、日文；改 ARB 后跑 `scripts/gen-l10n.sh <片>`，生成的一起提交。文案照抄规格 §12.4。
- 不改版本号、不打 tag、不推送。每组只合进 `feat/live-doc-2`；合 main 由 Host 定。
- 编译和测试前加 `nice -n 19`，`CARGO_BUILD_JOBS=2`。各 worktree 用自己的 `rust/target`。先 `export PATH="$HOME/.cargo/bin:$HOME/development/flutter/bin:$PATH"`。
- 提交只带自己的文件：`git add -- <路径> && git commit -- <路径>`。

## Review Focus

1. **note.md 开着旧内容，把刚写的批注降级了。** 期望：批注的状态和回答都回来，不出现两份。→ Task 9 `a_demoted_node_comes_back_once`。
2. **同一句话在文档里出现好几次。** 期望：改的、批的是选中的那一处；分不清就算冲突或悬空，不猜。→ Task 7 `two_alike_are_told_by_what_is_around`、`a_tie_is_nobody`。
3. **手机改的那一段里有别人的批注。** 期望：批注跟着原句走，编辑框里看不到记号。→ Task 7 `marks_go_back_around_their_words`。
4. **CRLF 的文件、开头有 BOM 的文件。** 期望：只有那一段变，其余字节不动。→ Task 4 `a_crlf_file_stays_one`。
5. **送到一半 app 被杀，回执没到。** 期望：重开后再送，只写一次。→ Task 10 `a_lost_receipt_is_asked_again`。

---

## 并行分组

| 组 | 分支（从 `feat/live-doc-2` 开） | 任务，按这个次序 | 等谁 | 这组的验收（一句话） |
|---|---|---|---|---|
| A 电脑写入 | `feat/live-doc-2-write` | T1 → T2 → T3 → T4 → T5 → T6 | T4 要 B 的 T7 | 不用手机，用请求和命令就能改一段、退回、二选一；压力测试丢失 0 |
| B 批注和手机的核 | `feat/live-doc-2-notes` | T7 → T8 → T9 → T10 | T9 要 A 的 T3；T10 要 A 的 T2 | 伴随文件读写逐字不变；断网写的一条不少、不重复 |
| C 页面和界面 | `feat/live-doc-2-app` | T11 → T12 → T13 | T11 要 B 的 T7 第一个提交（样本文件） | 用假页面、假 hub，规格 §12.4 每一行都有测试 |
| 合并的人（A 组接着做） | `feat/live-doc-2` | T14 → T15 | A、B、C 都合进来 | 规格 §15 的 21 条逐条有证据 |

**三组同时开工。** 谁等谁，一共四处：

| 等的 | 被等的提交 | 大约在开工后 | 没等到之前先做 |
|---|---|---|---|
| C 的 T11 | B 的 T7 Step 1（`marks.json` 样本） | 20 分钟 | 页面取选区的骨架 |
| B 的 T10 | A 的 T2（协议和空壳） | 1.5 小时 | B 正在做 T7、T8 |
| A 的 T4 | B 的 T7（`edit`、`marks`、`anchor`） | 2 小时 | A 正在做 T2、T3 |
| B 的 T9 | A 的 T3（`docs::write`） | 3.5 小时 | B 做完 T8 先做 T10 |

被等的提交一出来，就 `git merge` 那个提交到自己的分支，不等整组做完。合并次序 A → B → C。

**文件重叠：没有两组改同一个文件。**

| 组 | 只碰这些 |
|---|---|
| A | `rust/net/src/msg.rs`、`rust/conn/src/dial.rs`、`rust/hub/src/link.rs`、`rust/service/src/{peer,ipc}.rs`、`rust/service/src/docs/` 除 `notes.rs`、`rust/cli/`、`integrations/`、`rust/testkit/tests/{docs,docs_write}.rs` |
| B | `rust/docs/`、`rust/service/src/docs/notes.rs`（A 的 T2 先建空壳，以后归 B）、`rust/hub/src/{docs,docs_out,lib}.rs`、`rust/testkit/tests/{docs_notes,docs_out}.rs` |
| C | `gui/` |

要改接口，先改本文，再改代码，并告诉另外两组。

**Windows**：A、B 的 Rust 在 Windows 上也编、也跑。A、B 每次提交前在本机跑：

```bash
cd rust && nice -n 19 cargo check --target x86_64-pc-windows-gnu --keep-going -p rapp-docs -p rapp-net -p rapp-conn -p rapp-service -p rapp-hub -p rapp-cli -p rapp-testkit --tests
```

## 工作量

按小弟的实际用时估。依据是第 1 步的提交时间（12-21）：A 组两个大任务加全链路 12:28 到 14:28 写完，再两小时全量和审查；B 组页面 1 小时 15 分，两个外壳半天（大半在等安卓引擎下载）；C 组不到 1 小时；合并和门禁 1 小时 45 分。

| 任务 | 估计 |
|---|---|
| T1 目录文件坏了先留一份 | 0.5–0.75 小时 |
| T2 协议、开关、空壳 | 0.75–1 小时 |
| T3 互换和写入边界 | 1.5–2 小时 |
| T4 改一段、冲突、被盖掉 | 2–2.5 小时 |
| T5 版本、退回、登记 | 1–1.5 小时 |
| T6 命令 | 1–1.5 小时 |
| **A 组** | **7–9 小时** |
| T7 改一段、标记、找位置（纯计算） | 1.5–2 小时 |
| T8 伴随文件（纯计算） | 1.5–2 小时 |
| T9 批注写进文件 | 1.5–2 小时 |
| T10 待发队列 | 2–2.5 小时 |
| **B 组** | **6.5–8.5 小时** |
| T11 页面 | 1.5–2 小时 |
| T12 两个外壳 | 1–1.5 小时 |
| T13 界面 | 2.5–3 小时 |
| **C 组** | **5–6.5 小时** |
| T14 合并、全链路、零回归 | 4–6 小时，其中约 2 小时跑全量 |
| **三组并行，到 T14 本机部分做完** | **11–15 小时，约 1.5–2 天**；一个人顺着做是 22–30 小时 |
| Windows 门禁 | 另算半天，互换在那边第一次真跑，可能要两轮 |
| 真机和 note.md 对测 | 半天到一天，要手机解锁在手边 |
| T15 灰度 | 动手 1–2 小时，等至少 5 天 |

最没把握的三处：Windows 的互换、iOS 和安卓的选字菜单、随机试验会不会翻出新问题。

## 文件一览

| 文件 | 组 | 做什么 |
|---|---|---|
| `rust/service/src/docs/store.rs` | A | 目录文件坏了先留一份；任意 `how` 记一版；按 `rev` 取内容；清理的新规则 |
| `rust/service/src/docs/place.rs`（新） | A | 能不能写、是不是在 Vault、仓库忙不忙 |
| `rust/service/src/docs/swap.rs`（新） | A | 三个系统的互换，抄属性 |
| `rust/service/src/docs/write.rs`（新） | A | 唯一的写入口、断电恢复 |
| `rust/service/src/docs/put.rs`（新） | A | 改一段、冲突副本、二选一、被盖掉 |
| `rust/service/src/docs/{serve,watch,component,mod}.rs` | A | 新请求分发、`more`、登记过的一直盯 |
| `rust/service/src/docs/notes.rs`（新） | B | 批注的读写、补标记、升回节点 |
| `rust/docs/src/{edit,marks,anchor,note}.rs`（新） | B | 纯计算 |
| `rust/hub/src/docs_out.rs`（新）、`docs.rs`、`lib.rs` | B | 待发队列、叠画面、读请求 |
| `rust/cli/src/doc.rs`（新）、`args.rs`、`main.rs`、`out.rs` | A | `rapp doc` |
| `gui/pages/src/{pick,threads}.ts`（新）、`reader.ts`、`main.ts` | C | 选了什么；就地看批注 |
| iOS `WebPreview.swift`、`IosPlugin.swift`；安卓 `ReaderView.kt`、`RappApplication.kt`；三个通道 Dart | C | 系统菜单三项、取选区 |
| `gui/lib/view/{doc_edit,doc_notes,doc_versions,doc_asks,docs_list}.dart`（新） | C | 编辑框、批注列表、版本、二选一、登记过的列表 |
| `gui/lib/ui/docs_settings.dart`（新） | C | 「允许修改」的设置页 |

---

## A 组：电脑写入

### Task 1: `docs.json` 坏了，先留一份再重建

规格 §5.1。这一条在别的都动手之前做完。

**Files:**
- Modify: `rust/service/src/docs/store.rs`（`open` 209 行、`note` 119 行、`prune` 169 行）
- Test: 同文件 `mod tests`，只加

**Interfaces（Produces）:** `Store` 的公开函数不变。磁盘上多 `docs/docs.json.bad-<毫秒>`、`docs/lost/<毫秒>/d_…`。

- [ ] **Step 1: 写测试**
  - `a_list_that_makes_no_sense_loses_no_version`：记两版，把 `docs.json` 写成 `{"vers`，新建 `Store` 再记第三版 → `n == 3`、`epoch` 换了、日志 3 行、`v/` 里 3 个文件都在、有一份 `docs.json.bad-*` 且内容是 `{"vers`。
  - `only_three_bad_lists_are_kept`：弄坏 5 次 → 最多 3 份，是最新的 3 份。
  - `an_unclaimed_folder_stays_when_pruning`：两篇文档，弄坏目录，只再打开第一篇，`prune` → 第二篇的目录和内容还在；31 天后 `prune` → 它在 `lost/` 里。
  - `a_list_that_is_gone_moves_the_old_ones_aside`：删掉 `docs.json` 再记一版 → `n == 1`，旧的两版在 `lost/*/d_…/v/` 里。
  - `lost_goes_first_over_the_cap`：用测试专用的小上限 → 先删 `lost/`，再删旧版本。
- [ ] **Step 2:** `cd rust && nice -n 19 cargo test -p rapp-service docs::store` → 新的 5 条失败，旧的全过。
- [ ] **Step 3:** 实现。认领的办法：`doc_id(path)` 等于目录名就是它的，不用另存路径。`Store` 加一个「刚重建过」的内存标记和磁盘上的 `docs.json` 字段 `"rebuilt":<毫秒>`（第 1 步的代码会忽略它）。
- [ ] **Step 4:** 再跑 → 全过，含 `a_deleted_store_is_a_new_epoch` 和 `pruning_takes_the_lines_and_the_contents_nothing_uses` 没改过断言。
- [ ] **Step 5:** 提交 `fix(docs): 目录文件坏了先留一份，历史版本接着用`。

### Task 2: 协议、写入开关、空壳

规格 §4.1、§4.3、§13。**这个提交 B 组在等**，先让它编过、能分发，回答可以是 `not ready`。

**Files:**
- Modify: `rust/net/src/msg.rs`、`rust/conn/src/dial.rs`（`reply_limit`）、`rust/hub/src/link.rs`（`reply_limit`、`aside`）、`rust/service/src/peer.rs`、`rust/service/src/ipc.rs`、`rust/service/src/docs/{mod,serve,component}.rs`
- Create: `rust/service/src/docs/notes.rs`（空壳）、`rust/testkit/tests/docs_write.rs`
- Modify: `rust/testkit/tests/docs.rs:43`（只这一处：0 → 1）

**Interfaces（Produces）:**

```rust
// msg.rs，都是 Op 的新变体；线上名字就是蛇形的变体名
DocWatch { term: String, path: String, have: String, /* 默认 0，0 就不写出来 */ v: u64 },
DocNotes { term: String, path: String },
DocLog { term: String, path: String },
DocGet { term: String, path: String, rev: String },
DocAsks { term: String, path: String },
DocList,
DocPut { term: String, path: String, mid: String, base: String, edit: DocEdit, redo: Option<String> },
DocNote { term: String, path: String, mid: String, act: serde_json::Value },
DocPick { term: String, path: String, mid: String, id: String, take: String },
DocRestore { term: String, path: String, mid: String, rev: String },
DocSkip { term: String, path: String, mid: String, of: String },
pub struct DocEdit { pub heading: String, pub old: String, pub new: String, pub before: String, pub after: String }
impl Op { pub fn is_doc(&self) -> bool }   // 上面 10 个新的；DocWatch 不算

// service/src/docs/mod.rs
pub struct Who { pub name: Option<String>, pub how: How, pub cli: bool }   // 日志的 by；命令来的 cli = true
pub struct At { pub real: PathBuf, pub term: String, pub open: bool }       // open：登记过
impl Docs {
    pub fn may_write(&self) -> bool;                                        // 组件设置里的 write
    pub(crate) async fn ask(&self, state: &Arc<State>, at: &At, op: Op, who: &Who) -> Value;  // 除 DocGet 外都走它
}
// service/src/docs/notes.rs（B 组以后填）
pub(super) async fn read(state: &Arc<State>, at: &At) -> Value;
pub(super) async fn act(state: &Arc<State>, at: &At, mid: &str, act: &Value, who: &Who) -> Value;
pub(super) async fn seen(state: &Arc<State>, at: &At);                      // 正文或伴随文件变了，安静下来以后调用
pub(super) fn note_rev(docs: &Docs, real: &Path) -> Option<String>;
```

- IPC 用同样的名字（`{"cmd":"doc_put","path":…}`），不带 `term`，进同一个 `Docs::ask`；`who.name` 按规格 §10 取。
- `act` 整个原样交给 `notes.rs`，A 组不解释它。形状照规格 §9.3、§9.5。
- `doc_watch` 带 `v:2` 时第一行加 `more`，变了另推一行（规格 §13.2）；`note_rev` 从 `notes::note_rev` 来，空壳回 `None`。

- [ ] **Step 1: 请求格式的测试**（`msg.rs` 里加）`doc_requests_round_trip`：规格 §7.1、§7.4、§8、§9.3 的 JSON 各来回一遍；`DocWatch` 不带 `v` 时写出来的字节和第 1 步一样。`reply_limit` 两处各加一条：`DocNotes`、`DocLog`、`DocAsks`、`DocList` 是 `FILES_LINE`，`DocPut` 是 `MAX_LINE`。
- [ ] **Step 2: 服务的测试**（`docs_write.rs`，照 `docs.rs` 的 `Pair`）
  - `writing_is_off_by_default`：组件开着，发每个写请求 → `write_off`；读请求不是 `write_off`；文件的内容和修改时间没变。
  - `off_is_off_for_all`：组件关 → 10 个新请求都是 `component_off`。
  - `a_guest_gets_none_of_them`：10 个新请求 → `password required`，日志有 `guest_refused`。
  - `an_older_phone_hears_what_it_heard`：不带 `v` → 第一行没有 `more`，`can == ["watch"]`；带 `v:2` → 有 `more`，`write == false`、`why == "off"`。
  - `the_switch_is_a_setting`：`set_component` 带 `{"write":true}` → `more` 那一行推过来，`write == true`；`{"write":1}`、`{"x":true}` → `bad config`。
- [ ] **Step 3:** `nice -n 19 cargo test -p rapp-net -p rapp-testkit --test docs_write` → 编不过。
- [ ] **Step 4:** 实现；改 `docs.rs:43`；空壳回 `{"ok":false,"error":"not ready"}`。
- [ ] **Step 5:** 跑 `--test docs_write --test docs --test device_password --test components` 和 `-p rapp-net -p rapp-conn -p rapp-hub` → 全过；clippy；Windows 交叉检查。提交 `feat(service): 实时文档第 2 步的请求和写入开关，默认关`，**告诉 B 组**。

### Task 3: 互换和写入边界

规格 §4.2、§6。

**Files:**
- Create: `rust/service/src/docs/{place,swap,write}.rs`
- Modify: `rust/service/src/docs/{store,watch,mod}.rs`、`rust/service/Cargo.toml`（只给 `windows-sys` 加 feature，如果缺）
- Test: 各文件的 `mod tests`

**Interfaces（Produces）:**

```rust
// place.rs
pub enum No { Place, Vault, Kind, TooBig, Git, Link, Owner, Fs }            // 线上写 place vault kind too_big git link owner fs
pub fn vaults(real: &Path) -> Vec<PathBuf>;                                   // 由近到远，每个都有 .notemd/vault-id
pub fn may(real: &Path, home: &Path, data: &Path) -> Result<(), No>;          // 不看大小和内容
pub fn repo_busy(real: &Path, now: SystemTime) -> bool;
// swap.rs
pub enum SwapErr { Unsupported, Io(std::io::Error) }
pub fn like(temp: &File, orig: &Path) -> std::io::Result<()>;                 // 抄权限、属组、附加属性、访问控制、创建时间
pub fn swap(temp: &Path, orig: &Path) -> Result<(), SwapErr>;                 // 之后 temp 是换出来的旧文件
// write.rs
pub enum Next { Write(Vec<u8>), Same, Conflict(Value) }                       // Conflict 里是给调用方的东西
pub enum Wrote { Done { n: u64, rev: String }, Same { n: u64, rev: String }, Conflict(Value), Busy, Full, No(No), Gone }
pub struct Job<'a> { pub real: &'a Path, pub mid: Option<&'a str>, pub who: &'a Who, pub companion: bool }
impl Docs {
    /// make 拿到现在的内容，说要写成什么；中间有人写了，就拿新内容再问一次。同步，放进 spawn_blocking。
    pub(super) fn write(&self, job: &Job, make: &mut dyn FnMut(&[u8]) -> Next) -> Wrote;
    pub(super) fn recover(&self);                                             // 组件起来时
}
// store.rs
pub(super) fn add(&self, path: &Path, bytes: &[u8], now_ms: u64, how: How, by: Option<&str>, mid: Option<&str>) -> Kept;
pub(super) fn content(&self, path: &Path, rev: &str) -> Option<Vec<u8>>;
pub(super) fn rows(&self, path: &Path) -> Vec<Row>;
```

- `companion: true` 只有 `notes.rs` 用：允许写 `x.note.md`，允许文件还没有（新建用「不覆盖地改名」）。
- 盯文件的 `take` 记版本前要拿同一把锁（规格 §5.2）。锁按路径分，放在 `Shared`。
- 测试用的钩子：`write` 在第 5、6、7 步之间各留一个 `#[cfg(test)]` 回调，用来在那一刻插一次外面的写入。

- [ ] **Step 1: 先试互换**（半小时；试不通就停下来告诉 Host，不往下写）
  - `two_files_change_places`：`swap` 后两边内容对调，三个系统都要过。Linux 在 Docker 里跑（`colima` 已装）；Windows 本机只能交叉编，记进 Task 14 的清单。
- [ ] **Step 2: `place.rs` 的测试**
  - `what_is_never_written`：临时目录搭一个 Vault（`.notemd/vault-id`、`ssot/a.md`、`project/b.md`、`.notemd/c.md`、`project/b.note.md`）→ 分别 `Vault`、`Ok`、`Vault`、`Kind`。没有 `vault-id` 的目录里的 `ssot/a.md` → `Ok`。
  - `an_inner_vault_does_not_free_the_outer_one`：外层 Vault 的 `ssot/` 里再放一个 Vault → 里面的 `project/x.md` 仍是 `Vault`。
  - `#[cfg(unix)] a_link_into_ssot_is_ssot`；`#[cfg(target_os = "macos")] SSOT_is_ssot`（大小写）。
  - `#[cfg(unix)] two_names_are_not_written`：硬链接 → `Link`。
  - `a_busy_repo`：`.git/index.lock` 新的 → 忙；改成 11 分钟前 → 不忙；`MERGE_HEAD`、`rebase-merge/` → 忙；`.git` 是文件、指向别处的工作树 → 照样看得出；不在仓库里 → 不忙。
- [ ] **Step 3: `write.rs` 的测试**
  - `a_write_keeps_the_old_one_first`：写完 → 旧内容和新内容都在 `v/`，日志两行，第二行 `how`、`by`、`mid` 对。
  - `someone_writes_in_between`：在互换前那一刻从外面改别的段 → 结果两边的改动都在，日志多一行 `external`。
  - `always_in_between_gives_up`：每次都插一脚 → 5 次后文件是外面最后写的那份，回 `Conflict`。
  - `a_late_writer_is_seen`：程序拿着旧文件的句柄，互换后 1 秒再写 → 3 秒内它写的内容成了一版，并进了文件。
  - `#[cfg(unix)] what_belongs_to_the_file_stays`：权限 0640、一个自己加的附加属性 → 写后一样；macOS 再比创建时间。
  - `nothing_is_left_beside_the_document`：写后和失败后，文档的目录里没有多出文件。
  - `cut_off_at_every_step`：在每一步后丢掉 `Docs`、新建一个再 `recover` → 文件是完整的旧版或新版，日志对得上，临时文件没了。
  - `a_full_disk_writes_nothing`：用第 1 步的 `failing` → `Full`，文件没变。
  - `#[ignore] four_thousand_rounds`：两个线程，一个互换，一个分别用「直接改写」「改名覆盖」，各 4000 次 → 每次外面写的内容都在文件或版本库里找得到。平时跑的 `three_hundred_rounds` 一样，只是少。
- [ ] **Step 4:** 失败 → 实现 → 全过；再手动跑一次 `cargo test -p rapp-service four_thousand_rounds -- --ignored`。
- [ ] **Step 5:** clippy、Windows 交叉检查；提交 `feat(docs): 写文档的唯一入口，先留版本再互换`，**告诉 B 组**。

### Task 4: 改一段、冲突副本、被盖掉

规格 §7。

**Files:**
- Create: `rust/service/src/docs/put.rs`
- Modify: `rust/service/src/docs/{mod,watch,store}.rs`
- Test: `put.rs` 的 `mod tests`、`rust/testkit/tests/docs_write.rs`

**Interfaces:**
- Consumes: Task 3 的 `Docs::write`；Task 7 的 `edit::{Edit, apply, region, Applied}`。
- Produces: `doc_put`、`doc_pick`、`doc_skip`、`doc_asks` 照规格 §7、§13.1；`more` 里的 `conflicts`、`covered`、`why`。

- [ ] **Step 1: `put.rs` 的测试**
  - `one_paragraph_changes_and_nothing_else`；`a_crlf_file_stays_one`（CRLF 加 BOM，只有那段的字节变）。
  - `the_same_mid_is_answered_the_same`：送 5 次 → 日志只多一行，5 个回答相等；重启后再送，也一样。
  - `done_already_is_done`：`mid` 的记录没了，但 `new` 已经在位置上 → `ok`，不多一版。
  - `another_paragraph_does_not_matter`：底稿之后别的段变了 → `ok`。
  - `the_same_paragraph_is_a_conflict`：→ `conflict`，文件逐字没变，副本的 `was`、`mine`、`now` 对；底稿清掉了 → `now` 是空的，仍存得下。
  - `a_command_gets_no_copy`：`who.cli` → 回答里带 `now`，`conflicts/` 是空的。
  - `four_ways_to_choose`：`mine`、`now`、`both`（现在的在前，空一行）、`file`（文件名照规格）；选完 `conflicts == 0`，日志多一版。
  - `overwritten_is_told_revised_is_not`：旧稿整篇写回 → `covered` 有它；改成第三种文字 → 没有；`redo` 后恢复，再也不提；`doc_skip` 后不提。
  - `too_much_is_refused`：`old` 加 `new` 超过 32 KB → `bad_args`。
- [ ] **Step 2: 全链路的测试**（`docs_write.rs`）
  - `two_agents_and_a_phone`：两个线程直接改不同的段各 50 次，手机请求改第三段 50 次 → 三边最后的字都在。
  - `nothing_names_it_in_the_logs`：`service.log` 里没有文件名和写的字。
- [ ] **Step 3:** 失败 → 实现 → 全过。提交 `feat(docs): 手机改一段，撞上了两份都留`。

### Task 5: 看版本、退回、登记过的文档

规格 §5（清理）、§5.3、§8。

**Files:**
- Modify: `rust/service/src/docs/{store,watch,serve,mod,component}.rs`
- Test: `store.rs`、`watch.rs` 的 `mod tests`（只加）、`docs_write.rs`

**Interfaces（Produces）:** `doc_log`、`doc_get`、`doc_restore`、`doc_list`；IPC 另有 `doc_open`、`doc_close`（带 `path`、`term`）。`component::why` 加 `comp_docs_kept_full`，中文「旧版本占满了 500 MB，先不收新的修改」，英文 Old versions fill 500 MB. New edits wait.（C 组照这个 code 写 ARB）。

清理的新规则写在 `store.rs` 里，包着 `rapp_docs::prune` 用：先把「不许删的 `n`」挑出来，再把其余的交给它。`rust/docs/src/prune.rs` 不改，它归 B 组，旧测试也钉着它。

- [ ] **Step 1: 测试**
  - `what_a_person_wrote_stays_thirty_days`：`app` 的一版和它前一版夹在同一个 10 分钟里，两天后清理 → 都在；31 天后可以没了。
  - `an_open_conflict_keeps_its_file`；`full_of_what_must_stay_takes_no_more` → 写请求回 `full`，组件 `degraded`。
  - `any_version_comes_back_byte_for_byte`：10 版里逐版 `doc_get` 比对，`doc_restore` 到第 3 版再回第 10 版 → 逐字一样，日志多两行 `restore`；二选一选错了，也能这样撤。
  - `a_version_that_is_gone` → `no version`。
  - `an_open_document_outlives_its_terminal`：`doc_open` 后结束终端 → 带 `v:2` 的 `doc_watch` 接着推，`doc_get` 取得到，`doc_put` 写得进；不带 `v` 的 → `ended`；`doc_close` 后 → `no session`。
  - `nobody_looks_and_it_is_kept`：登记过、没人看，改 3 次（每次隔 1 秒）→ 日志多 3 行。
  - `thirty_three_is_too_many`；手机仍能开满 64 篇。
- [ ] **Step 2:** 失败 → 实现 → 全过。
- [ ] **Step 3:** `nice -n 19 cargo test -p rapp-docs -p rapp-service docs::` 和 `-p rapp-testkit --test docs --test docs_write` → 全过。提交 `feat(docs): 看版本、退回，登记过的文档一直留版本`。

### Task 6: `rapp doc`

规格 §10。

**Files:**
- Create: `rust/cli/src/doc.rs`
- Modify: `rust/cli/src/{args,main,out}.rs`、`integrations/claude-code/rapp-files/SKILL.md`、`integrations/AGENTS-files.md`
- Test: `doc.rs` 的 `mod tests`、`docs_write.rs`

**Interfaces（Consumes）:** IPC 的 `doc_*`，回答照规格 §13.1。批注的几个命令在 B 组的 T9 合进来之前，用假服务测。

- [ ] **Step 1: 测试**
  - `parses`：规格 §10 表里每一条；`reply` 没给编号、`edit` 的标准输入不是 JSON → 用法错误，退出码 2。
  - `notes_say_who_says_what`：输出里引用的原文每行以 `> ` 开头，前面写「原文」，人写的话前面写「批注」；末行给出下一条命令，带 `--at`。
  - `a_changed_file_is_not_answered`：`--at` 对不上 → 不发 `doc_note`，叫重新读，退出码 1。
  - `by_is_never_a_person`：`--by human:x` → 用法错误。
  - `an_edit_that_conflicts`：退出码 2，输出里有现在那一段；仓库忙 → 重试，30 秒后退出码 5。
  - `diff_is_since_last_time`：两次 `diff` 之间人改了一处 → 第二次只有这一处。看到哪一版记在服务的 `d_…/seen.json`，按终端分。
  - `docs_write.rs` 加 `a_command_and_a_phone_go_the_same_way`：命令改一段、手机改一段 → 日志里 `cli`、`app` 各一行，别的都一样。
- [ ] **Step 2:** 失败 → 实现 → 全过。
- [ ] **Step 3:** 两份给 Agent 的说明各加一节，不超过 15 行：什么时候用 `open`；看到「有新批注」怎么做；改正文优先用 `rapp doc edit`，直接改文件也行；不要手写 `.note.md`。
- [ ] **Step 4:** 提交 `feat(cli): rapp doc，读批注、回复、改一段、退回`。

---

## B 组：批注和手机的核

### Task 7: 改一段、标记、找位置（纯计算）

规格 §7.3、§9.3 的表、§9.4。

**Files:**
- Create: `rust/docs/src/{edit,marks,anchor}.rs`、`rust/docs/tests/fixtures/marks.json`
- Modify: `rust/docs/src/lib.rs`（加 `pub mod`）
- Test: 各文件的 `mod tests`

**Interfaces（Produces）:**

```rust
// marks.rs
pub enum Kind { Wrap, Point, High }                       // {==x==}{>>n<<}、{>>n<<}、^^x^^
pub struct Mark { pub kind: Kind, pub at: Range<usize>, pub quote: String, pub note: String }  // at：连记号在内的字节范围
pub fn find(md: &str) -> Vec<Mark>;                       // 按 note.md 的正则；代码块、文件头里的不算
pub struct Plain { pub text: String, /* 每个字节在原文的位置 */ pub map: Vec<usize> }
pub fn plain(md: &str) -> Plain;                          // 去掉 Wrap、Point 的记号；High 留着
pub enum NoMark { NoPlace, Overlap }
pub fn put(md: &str, quote: Range<usize>, kind: Kind, note: &str) -> Result<String, NoMark>;   // 形式照规格 §9.3 的表选
pub fn put_back(new_plain: &str, old: &str) -> (String, Vec<Mark>);   // 第二个：放不回去的
pub fn clean_note(s: &str, in_table: bool) -> String;
// anchor.rs
pub struct Want<'a> { pub quote: &'a str, pub heading: &'a str, pub before: &'a str, pub after: &'a str, pub line_hash: Option<&'a str> }
pub enum Found { At(Range<usize>), Tie, None }            // 范围在 md 里，不含记号
pub fn find(md: &str, want: &Want) -> Found;
pub fn line_hash(line: &str) -> String;                   // 去掉记号后的 rev
pub fn heading_at(md: &str, at: usize) -> (String, u32);  // 最近的标题和它的行号；没有就 ("", 0)
// edit.rs
pub struct Edit { pub heading: String, pub old: String, pub new: String, pub before: String, pub after: String }
pub enum Applied { New { text: String, lost: Vec<marks::Mark> }, Already, Conflict }
pub fn apply(text: &str, e: &Edit) -> Applied;            // text 已是 \n 换行
pub fn region(base: &str, now: &str, old: &str) -> Option<String>;   // 底稿里那一段，现在是什么
```

- [ ] **Step 1: 先交样本** `marks.json`：`[{"md","plain","marks":[{"kind","quote","note"}]}]`，至少 20 条：每种记号、同一行两条、粗体里、链接旁、表格格子里、列表里、标题上、围栏里（不算）、文件头里（不算）、原文带 `=`（不算 Wrap）、空批注、`{>>` 没关上。提交 `test(docs): 批注记号的样本`，**告诉 C 组**。
- [ ] **Step 2: `marks` 的测试**：`every_sample`；`put_then_find`（`put` 后 `find` 出来的原文和批注就是给的那些）；`equals_and_line_ends_go_to_a_point`；`a_bar_in_a_table`（`|` 变 `｜`）；`no_place_in_code_or_front_matter`；`over_another_is_overlap`；`marks_go_back_around_their_words`（新文字里还有那句 → 标在那句上；没有 → 在第二个返回值里，新文字里没有残留的记号）。
- [ ] **Step 3: `anchor` 的测试**：`one_long_enough_is_it`；`a_short_one_needs_its_neighbours`（7 个字，前后文不像 → `None`）；`two_alike_are_told_by_what_is_around`；`the_heading_comes_first`；`a_tie_is_nobody`（一样的两行 → `Tie`）；`a_tie_is_settled_by_the_line`；`code_does_not_count`。`#[ignore] shifted_a_thousand_times`：编 50 篇，随机插行、删行、重写 → 贴错 0，悬空不超过 2%，打印数字。
- [ ] **Step 4: `edit` 的测试**：`replaces_one`；`an_empty_new_takes_it_out`（连带一个空行）；`not_there_is_a_conflict`；`already_there`；`marks_in_the_old_do_not_matter`；`region_of_a_paragraph_that_changed`、`region_of_one_that_is_gone`（→ `None`）。
- [ ] **Step 5:** `cd rust && nice -n 19 cargo test -p rapp-docs` → 失败 → 实现 → 全过，旧的 11 条没动。提交 `feat(docs): 改一段、批注记号、找位置`，**告诉 A 组**。

### Task 8: 伴随文件（纯计算）

规格 §9.1、§9.3、§9.5。

**Files:**
- Create: `rust/docs/src/note.rs`、`rust/docs/tests/fixtures/notes/*.note.md`（自己编的）
- Modify: `rust/docs/src/lib.rs`

**Interfaces（Produces）:**

```rust
pub enum Type { Toc, Highlight, Wikilink, Annotation, Note, Question, Answer, Manual }
pub struct Node { pub ty: Type, pub depth: usize, pub text: String, pub line: Option<u32>, pub status: Option<String>,
                  pub created: Option<String>, pub updated: Option<String>, pub answered: Option<String>, pub by: Option<String>,
                  pub parent: Option<usize>, /* 在文件里占的行 */ pub rows: Range<usize> }
pub struct Outline { pub nodes: Vec<Node>, pub sound: bool }        // sound：没有关不上的围栏、没有冲突记号
pub fn parse(text: &str) -> Outline;                                 // 和 note.md 的 parseOutline 读出来一样
pub fn key(nodes: &[Node], i: usize) -> String;                      // 创建时间|原文，重了加 |2
pub enum Change<'a> {
    Add { heading: &'a str, heading_line: u32, heading_level: u8, quote: &'a str, line: u32, kind: Type, text: &'a str },
    Ask { of: usize, text: &'a str }, Text { of: usize, text: &'a str }, Status { of: usize, to: &'a str },
    Answer { of: usize, body: &'a str, by: &'a str }, Line { of: usize, line: u32 },
    Raise { of: usize, ty: Type, line: u32, status: Option<&'a str> },   // 降级的升回来
}
pub fn change(text: &str, c: &[Change], now_iso: &str) -> Option<String>;   // None：文件读不懂，不写
pub fn fresh(title: &str, now_iso: &str) -> String;                  // 新文件，只有文件头
```

- [ ] **Step 1: 样本和测试**
  - `reads_what_note_md_reads`：照 note.md `searchidx/tests/fixtures/outline` 的 7 种情形自己编（Apache-2.0，也可以照搬并注明出处）：基本、CRLF、空条目、围栏里的列表和 `key::`、围栏缩进、条目前有散文、续行。
  - `an_unknown_field_is_text`：`anchor:: x` → 进了 `text`，不是字段。
  - `a_change_touches_only_its_lines`：每种 `Change` 在每份样本上做一遍，逐行比：没动的行逐字一样。
  - `what_it_writes_note_md_would_write`：`Add` 出来的节点，字段次序是 `type line created`，下面 `type status created`；标题没有节点就建，插在行号的次序上。
  - `an_answer_is_fenced`：内容里有三个反引号 → 围栏四个；已有回答 → 换掉，只有一个；状态是 `answered`。
  - `only_updated_changes_in_the_head`：文件头里 `verified` 等不认识的都在。
  - `an_open_fence_is_not_touched` → `None`。
  - `#[ignore] real_ones`：`RAPP_NOTES_DIR` 指到一个目录，只读，对每份 `.note.md`：`parse` 不崩；`change(text, &[], …)` 逐字等于原文；加一条再比，原有的行都在。
- [ ] **Step 2:** 失败 → 实现 → 全过；手动跑 `RAPP_NOTES_DIR=/Users/bruce/git/sotvault nice -n 19 cargo test -p rapp-docs real_ones -- --ignored --nocapture`，把份数和结果写进报告（只写数字）。
- [ ] **Step 3:** 提交 `feat(docs): 读写 .note.md，只动要动的行`。

### Task 9: 批注写进文件

规格 §9.2 到 §9.7。等 A 组的 T3。

**Files:**
- Modify: `rust/service/src/docs/notes.rs`（A 组建的空壳）
- Create: `rust/testkit/tests/docs_notes.rs`
- Test: `notes.rs` 的 `mod tests`

**Interfaces:**
- Consumes: `Docs::write`、`place::{may, vaults}`（T3）；T7、T8 的全部；T2 定的四个函数签名。
- Produces: `doc_notes` 的回答照规格 §13.1；`doc_note` 的 `act` 照 §9.3、§9.5，出错的词是 `no_place`、`overlap`、`unwritable`（带 `why`）、`no_note`（没有这条）。
- `seen` 由 A 组的盯文件任务在正文或伴随文件变化后调用；等 5 秒安静由 `notes.rs` 自己计。

- [ ] **Step 1: 测试**（时间用可调的等待，测试里把 5 秒设成 50 毫秒）
  - `a_note_is_in_both_files`：两个文件都对；日志里正文那版早于伴随文件那版；回答先是 `waiting`，随后 `doc_notes` 里是 `ok`。
  - `cut_off_between_the_two`：写完标记就断 → 重开后节点补上，只有一份。
  - `note_md_got_there_first`：写伴随文件前，外面已经加了同样的节点 → 不加第二个。
  - `beside_in_a_vault_own_outside`：Vault 外 → 旁边没有新文件，正文没变，`home == "own"`；旁边本来就有 → `beside`。
  - `the_mark_is_put_back_twice_at_most`：外面整篇写回丢了标记 → 补上；第三次不补，标悬空。
  - `one_that_was_taken_out_stays_out`：标记和节点都被外面去掉（节点成了普通文字）→ 不补。
  - `a_demoted_node_comes_back_once`：标记还在，节点成了普通文字 → `type`、`line`、`status` 回来；外面另建了一个 → 回答挪过去，只剩一个。
  - `the_words_changed_it_hangs` → `dangling`，正文没变；`hang` 后挂上。
  - `who_may_do_what`：手机发 `reply`、`done`，命令发 `close` → `bad_args`。
  - `a_question_without_a_mark_gets_one`：`kind: question`、没有问号 → 末尾是 `？`。
  - `two_write_the_companion_at_once`：50 次，外面和 rApp 各加各的 → 100 条都在。
  - `switched_off_it_waits`：`write` 关掉时还有没写的 → 一个字节不写；打开后写上。
- [ ] **Step 2: 全链路的测试**（`docs_notes.rs`）`a_question_and_its_answer`：手机 `doc_note` → 本机 IPC 的 `doc_notes` 看得到 → IPC 的 `doc_note` 带 `reply`（命令行那层由 T6 和 T14 测）→ 手机 `more.note_rev` 变了，`doc_notes` 里有回答；从存盘到推送不超过 3 秒。
- [ ] **Step 3:** 失败 → 实现 → 全过；clippy；Windows 交叉检查。提交 `feat(docs): 批注写进正文和 .note.md，丢了能找回`。

### Task 10: 手机的待发队列

规格 §11、§13.2。

**Files:**
- Create: `rust/hub/src/docs_out.rs`、`rust/testkit/tests/docs_out.rs`
- Modify: `rust/hub/src/docs.rs`（带 `v:2`、`more`、内容改用 `doc_get` 的退路、叠画面）、`rust/hub/src/lib.rs`（命令分发、`Hub` 一个字段）
- Test: `docs_out.rs` 的 `mod tests`、`rust/testkit/tests/docs_out.rs`

**Interfaces:**
- Consumes: T2 的请求；T7 的 `edit::apply`。
- Produces（C 组照这个写）：规格 §11 那段 JSON。出错时 `{"event":"doc_do","req":7,"ok":false,"error":"queue_full|cannot write|bad_args"}`。`doc_out` 回 `{"items":[{"mid","id","path","at","kind","state":"waiting|stuck","why","text"}]}`，`text` 是人写的那段，给「复制」用。没有新 `doc` 字段，新东西都在 `doc_more` 里；`view` 为空就是没有叠东西，页面读 `path`。

- [ ] **Step 1: 队列的测试**（只碰磁盘）`saved_before_it_says_so`（写不下 → 回错误，内存里也没有）；`a_restart_has_them_all_in_order`；`the_same_paragraph_twice_is_one`（没送过的合成一条，`old`、`base` 不变；送过的不合）；`five_hundred_and_no_more`；`a_half_written_file_is_left_out`（坏文件挪开，不崩，不删）。
- [ ] **Step 2: 送的测试**（真服务加 `Phone`；弱网照 `weaknet.rs` 的 `LanGate`）
  - `one_at_a_time_in_order`；`two_documents_do_not_wait_for_each_other`。
  - `a_lost_receipt_is_asked_again`：电脑写完、回执没到时断 → 再送，文件只变一次，队列空了。
  - `cut_at_every_step_twenty_times`：每条恰好写进去一次。
  - `offline_edits_and_notes_survive_a_kill`：改 3 处、批注 3 条，丢掉 hub 新建，接通 → 一条不少，不重复。
  - `off_there_waits_here`：`write_off` → 留着；打开后 2 秒内送到。`unknown op` → 留着，`why == "old"`。
  - `what_cannot_go_is_stuck_not_gone`：`unwritable` → `stuck`，后面的照送；`doc_drop` 才删。
  - `it_goes_without_a_page`：没有 `doc_watch` 也送。
  - `in_the_background_nothing_goes`：省电的 hub。
- [ ] **Step 3: 画面的测试**：`what_is_waiting_shows_at_once`（`view` 的内容是叠好的，副本的 `rev` 没变）；`what_no_longer_fits_shows_theirs`；`after_the_receipt_the_view_goes`；`an_older_device_has_no_more`（`still old` 照旧，没有 `doc_more`）；`an_open_document_after_its_terminal`（`res_get` 说 `no session` → 改用 `doc_get`，`live fresh:true`）。
- [ ] **Step 4:** 失败 → 实现 → 全过；再跑 `--test docs --test hub_quiet --test hub_labels --test res` 和 `-p rapp-hub`。提交 `feat(hub): 断网也能写，连上按次序送`。

---

## C 组：页面和界面

### Task 11: 页面回答「选了什么」

规格 §12.1、§12.3。

**Files:**
- Create: `gui/pages/src/{pick,threads}.ts`、`gui/pages/test/{pick,threads}.test.ts`
- Modify: `gui/pages/src/{reader,main}.ts`、`gui/pages/static/reader.css`、`gui/assets/pages/**`（`npm run build` 生成）

**Interfaces（Produces）:**

```ts
// window.rapp 多三个，都是外壳调用；页面自己不往外说
picked(): Picked | null
notes(list: NoteItem[], words: { answered: string; open: string }): void
goTo(key: string): boolean
export interface Picked { quote: string; heading: string; before: string; after: string; para: { old: string; before: string; after: string } }
export interface NoteItem { key: string; quote: string; text: string; answer?: string; state: 'ok' | 'dangling' | 'waiting' }
// pick.ts
export function plain(md: string): { text: string; map: number[] }     // 和 rust 的 marks::plain 一样，对同一份 marks.json
export function sourceOf(tokens: Token[], from: { node: Text; offset: number }, to: { node: Text; offset: number }): [number, number] | null
```

- `Picked` 的字都是去掉批注记号的源码。前后文：批注 30 字，段落 200 字。
- 选区对不上源码（半个链接、公式、图里），`quote` 是最近的整块，去掉块的前缀记号。选区跨几段：`para` 是第一段。没选、选在大纲或卡片上：`null`。
- 每一块要记住自己的 `raw`：`Drawn` 加一个字段，画出来的东西不变。

- [ ] **Step 1: 测试**：`plain agrees with the service`（读 `rust/docs/tests/fixtures/marks.json`）；`a selection is found in the source`（普通、粗体里、跨粗体边界、行内代码、列表第三项、表格一格、标题、同一句出现两次时是选中的那次、段内有折行）；`nothing selected is null`；`what it gives is held to 48 KB`；`a badge opens its thread in place`（点徽标 → 就地出现那条的话和回答，再点收起，没有新的链接）；`notes change nothing of the document`（`main.innerHTML` 去掉批注那几个节点后和之前一样）；`goTo scrolls`。
- [ ] **Step 2:** `cd gui/pages && npm ci && npx vitest run` → 新的失败 → 实现 → 全过，快照没变；`npm run typecheck`；`npm run build`；`cd .. && flutter test test/pages_digest_test.dart`。提交 `feat(pages): 阅读页说得出选了哪一句，就地看批注`。

### Task 12: 两个外壳

规格 §12.1。

**Files:**
- Modify: `gui/lib/{mobile_channel,ios_channel,android_channel}.dart`、`gui/ios/Runner/{WebPreview,IosPlugin}.swift`、`gui/android/app/src/main/kotlin/com/rapphub/rapp/{ReaderView,RappApplication}.kt`
- Test: `gui/ios/RunnerTests/RunnerTests.swift`、`gui/android/app/src/test/kotlin/com/rapphub/rapp/PagePanesTest.kt`（只加）

**Interfaces（Produces）:**

```dart
Future<void> readerMenu(String id, List<({String act, String label})> items);   // act：note、mark、edit；空的就没有
Future<void> readerNotes(String id, String notes, String words);
Future<bool> readerGoTo(String id, String key);
class ReaderPicked extends PageEvent { const ReaderPicked(super.id, this.act, this.picked); final String act; final Map<String, dynamic> picked; }
```

- iOS：`WKWebView` 的子类在 `buildMenu(with:)` 里加；安卓：`WebView` 的子类包住 `startActionMode` 的回调。人点了才去跑 `rapp.picked()`，结果超过 48 KB、不是对象、缺字段，就当没选。
- 没叫过 `readerMenu`：菜单和今天一样。这是零回归的要求。

- [ ] **Step 1: 先交 Dart 接口**，`flutter analyze` 干净，提交 `feat(reader): 通道加选字菜单和批注`。T13 就能写了。
- [ ] **Step 2: iOS 测试** `testTheMenuHasOurItemsOnlyWhenAsked`、`testAPickedSentenceIsTold`（用脚本选中一句，直接调菜单动作 → 收到 `readerPicked`）、`testAPageCannotSpeakByItself`（页面里跑 `window.webkit?.messageHandlers` → 没有我们的）。跑法照第 1 步计划 Task 3 Step 6。
- [ ] **Step 3: 安卓测试**：解析结果的纯函数 `pickedOf(json: String?)`：好的、太长的、`null`、缺字段。跑法见 `crew/live-doc-b-report.md`「要 Host 知道的」第 2、3 条（`JAVA_HOME`、`-Ptarget-platform`、引擎缓存）。
- [ ] **Step 4:** `scripts/build-ios.sh sim`、`scripts/build-android.sh debug` 都编过；提交 `feat(reader): iOS、安卓的选字菜单多三项`。

### Task 13: 界面

规格 §4.1、§5.3 最后一条、§8 最后一段、§9.6、§12。

**Files:**
- Create: `gui/lib/view/{doc_edit,doc_notes,doc_versions,doc_asks,docs_list}.dart`、`gui/lib/ui/docs_settings.dart`、对应的 `gui/test/view/*_test.dart`、`gui/test/ui/docs_settings_test.dart`、`gui/test/hub_doc_out_test.dart`
- Modify: `gui/lib/hub_client.dart`、`gui/lib/view/{reader,live_doc,doc_actions,show_copy,beside}.dart`、`gui/lib/ui/{components_page,overview,main_state}.dart`、`gui/lib/phone/devices_page.dart`、`gui/lib/l10n/{phone,service,ui_m}/`、`gui/lib/l10n/service/comp_words.dart`

**Interfaces:**
- Consumes: T10 的命令和 `doc_more`；T12 的通道；T5 的 `comp_docs_kept_full`。
- Produces:

```dart
// live_doc.dart：LiveSource 加一个可空的；HubLive 实现它
DocDesk? get desk;
abstract class DocDesk {
  Stream<DocMore> get more;
  Future<String> send(Map<String, dynamic> act, {required String base});     // 回 mid；存不下就抛 HubException
  Future<Map<String, dynamic>> read(String what, {String? rev});
  Future<List<Map<String, dynamic>>> out();
  Future<void> drop(String mid);
}
class DocMore { final bool write, open; final String? why, noteRev, view; final int conflicts, covered, waiting, stuck; }
```

- `desk` 是空的、或从没来过 `doc_more`：界面和第 1 步逐字一样，连顶栏的按钮数都不变。
- 「能不能写」记住上次连上时的，断线时照用。
- 有 `view` 就读 `view`，没有就读 `path`；相对的图片照旧按 `path` 的目录找。
- 「交给 Agent」照 `SessionBeside.askForCard`：先看 `whyNotAsk` 的那几条；文字照规格 §9.6；路径里有控制字符或超过 3000 字节就抛 `FormatException`。
- 设置页照 `ai_usage_settings.dart` 的样子，登记进 `componentSettingsPages`。

- [ ] **Step 1: 测试**
  - `hub_doc_out_test`：每个命令发出去的 JSON 和规格 §11 一样；`doc_more` 按 `tag` 分，不触发 `notifyListeners`。
  - `doc_edit_test`：框里是没有记号的源码；没改就不能存；存成功才关框；存不下（`queue_full`）→ 框不关，字还在，有那句话；超过 32 KB → 说明，不给改。
  - `doc_notes_test`：三组（没答的、答了的、原文已经变了）；追问、改、关各发对的 `act`；`waiting` 有那句话；悬空的「重新选一句」回到页面，下次选中就发 `hang`。
  - `doc_versions_test`：谁改的那几种写法；看一版、标出不同、退回要点两下。
  - `doc_asks_test`：四个按钮各发对的 `take`；选完那一行没了；「被盖掉」的恢复和不用了。
  - `reader_test.dart` 末尾加：`without a desk it is as it was`；`read-only it has notes and versions but no menu`；`each line of 12.4`（en、zh、ja 整句）；`offline it still saves`。
  - `docs_list_test`：设备菜单里，组件开着才有「文档」；点一篇用原来的地址打开。
  - `docs_settings_test`：开关发 `{"write":true}`，带 `rev`；`stale` 时按新的重画。
  - `beside_test.dart` 末尾加：交给 Agent 的那句话；终端结束时给「复制这句话」。
- [ ] **Step 2:** 失败 → 写 ARB、跑 `scripts/gen-l10n.sh phone service ui_m` → 实现 → 全过。
- [ ] **Step 3:** 派一个子 agent 出图并检查（浅色深色、窄屏、三种语言：编辑框、批注列表、二选一），只交回路径和文字结论。
- [ ] **Step 4:** `nice -n 19 flutter analyze`；`nice -n 19 flutter test --concurrency 2 test/view test/ui test/phone test/term test/l10n test/hub_doc_test.dart test/hub_doc_out_test.dart` → 全过。提交 `feat(reader): 手机上批注、改一段、看版本、二选一`。

---

## 合并和灰度

### Task 14: 全链路和零回归（合并的人）

规格 §14、§15。

**Files:**
- Create: `rust/testkit/tests/docs_step2.rs`
- Modify: `tasks/todo.md`（真机和 note.md 对测的清单）
- 报告：`crew/live-doc2-merge-report.md`（不进仓库）

- [ ] **Step 1:** 按 A → B → C 合进 `feat/live-doc-2`，再合 `feat/live-doc` 和 `main` 的新提交。
- [ ] **Step 2: 加测试**
  - `phone_note_command_reply`：手机批注 → `rapp doc notes`、`rapp doc reply` → 手机看到回答，走真的命令行程序。
  - `off_means_not_one_byte`：`write` 关，把每个请求、每个命令发一遍 → 文档和伴随文件的内容、修改时间没变。
  - `killed_two_hundred_times`：另起服务进程，写的时候强行结束 → 每次文件是完整的旧版或新版。
  - `#[ignore] ten_thousand_rounds`：规格 §15 第 13 条，每次加的字带编号；平时跑 200 轮的 `two_hundred_rounds`。
  - `a_vault_that_commits_every_two_seconds`：临时仓库，后台每 2 秒 `git add -A && git commit` → 没有 `.rapp-` 开头的文件进过 Git，正文没有冲突记号，手机改的都在。
- [ ] **Step 3: 证明旧断言没改**，应当只打印 `docs.rs` 那一行：

```bash
git diff 430218111...HEAD -- rust/net/src/msg.rs rust/testkit/tests/{res,res_link,device_password,components,hub_labels,hub_quiet,docs}.rs \
  rust/hub/tests/{paused,quiet}.rs rust/conn/src/res/{fetch,store}.rs rust/docs/src/{lib,log,prune}.rs rust/service/src/docs/{store,watch}.rs \
  gui/test/view gui/test/hub_doc_test.dart gui/pages/test/{reader,render,guard,pieces,update}.test.ts gui/pages/test/__snapshots__ | grep -E '^-[^-]' | grep -E 'assert|expect|snapshot|config_version'
```

- [ ] **Step 4: 本机门禁**：全量 `cargo test --workspace --no-fail-fast`、clippy、`flutter analyze`、全量 `flutter test`、`npx vitest run`、iOS 模拟器和安卓各编一次。失败的单独重跑，还失败就在 `main` 上对一遍。
- [ ] **Step 5: 手动的几条**：`four_thousand_rounds`（macOS 本机、Linux 在 Docker 里）、`ten_thousand_rounds`、`real_ones`，数字写进报告。
- [ ] **Step 6: 新旧对连**：第 1 步的 hub 连新服务、新 hub 连第 1 步的服务，各看一篇、改一次文件 → 和第 1 步一样；后一种把攒着的改动留住。旧的从 `430218111` 编。
- [ ] **Step 7: Windows 门禁**：`scripts/check-windows.ps1` → `EXIT=0`；另外跑 `four_thousand_rounds`。分支怎么送过去由 Host 安排。
- [ ] **Step 8: 和 note.md 对测**（半天，用临时的假 Vault，不碰 sotvault）：规格 §15 第 15 条；note.md 开着这篇时，rApp 加一条批注、改一段，分别点「重新载入」和「覆盖」各会怎样；它会不会以为文件没了；有没有把节点降级后存盘。和规格 §9.1 对不上的，停下来说。
- [ ] **Step 9: 真机**（要手机解锁）：规格 §15 第 11、17 条；iPhone 和安卓上选字、菜单三项、键盘挡不挡编辑框。没做成的写「没测」和原因。
- [ ] **Step 10:** 写报告：规格 §15 的 21 条一条一行，附证据。提交 `test(docs): 实时文档第 2 步的全链路`。交给 Host 决定合不合 main。

### Task 15: 灰度（合 main 并发版以后）

**Files:** Modify `docs/live-doc.md`（第 1 步 Task 6 建；到时还没有，就照那一条先建）

- [ ] **Step 1:** `docs/live-doc.md` 加一节，先英文后中文：怎么打开写入、写在哪、怎么退回一版、哪些文件不写、出事先关哪个。
- [ ] **Step 2: 开之前**：第 1 步在这台 Mac 上看满 3 天没问题；Vault 的规矩（`agent-rules/note-qa.md`、`AGENTS.md`）已写明允许经 rApp 写正文和 `.note.md`；没写明，就不在 Vault 上打开。
- [ ] **Step 3:** 这台 Mac，`rapp components set docs '{"write":true}'`，先在一个临时文件夹里写 1 天，再写 Vault 3 天。每天查：`service.log` 里有没有新的 `component_error`；有没有误报「被盖掉」；`lost/` 和 `docs.json.bad-*` 有没有出现；Vault 的自动同步有没有报冲突。
- [ ] **Step 4:** Host 的电脑，一台一台开，看 2 天。
- [ ] **Step 5: 当场演示退回**：拨掉写入 → 手机上写「{device} 关了修改」；在「版本」里退回一版 → 逐字一样。
- [ ] **Step 6: 峻哥验收**：在自己手机上批注一句、改一段，让一个 Agent 回复并接着改。

有一条不满足，就关掉那台的写入，记下现象，不往下一步走。

## 规格对照

| 规格 | 任务 |
|---|---|
| §4.1 开关 | T2；界面 T13 |
| §4.2 哪些文件不写 | T3；`more.why` 在 T4 |
| §4.3 谁能用 | T2 |
| §5 版本库、清理 | T5；§5.1 在 T1；§5.2 在 T3 |
| §5.3 登记过的 | T5；命令 T6；入口 T13 |
| §6 写一次文件 | T3 |
| §7 改一段、冲突、被盖掉 | T4；纯计算 T7；界面 T13 |
| §8 版本和退回 | T5；界面 T13 |
| §9 批注 | T7、T8、T9；界面 T13 |
| §9.6 交给 Agent | T13 |
| §10 命令 | T6 |
| §11 待发队列 | T10 |
| §12 手机上的样子 | T11、T12、T13 |
| §13 线上格式 | T2；`more` 的内容 T4、T5、T9 |
| §14 共存、零回归 | T2、T10、T14 |
| §15 验收 | T14、T15 |
