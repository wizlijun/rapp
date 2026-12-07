# 会话资源第 1 段：add、ls、get、put、核对点、留痕 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 一个终端会话里的程序能用命令交出文件，别的设备能用命令看清单、取文件、送文件；只有命令，没有界面。

**Architecture:** 交出清单和核对点都放在本机服务 `rapp-service` 里，按终端编号分表；会话是否还在，问管终端的程序一次。设备之间加 3 条指令（列清单、取、送），走现有的认证通道；命令行经本机服务的 IPC 调用它们。这一段**不碰 `rust/term/`**，因为 `feat/host-component` 正在改它。

**Tech Stack:** Rust（`rust/net`、`rust/service`、`rust/cli`、`rust/testkit`）；Dart 只改数据目录的说明文字。

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md`（下文的「§」都指它）。本计划只做 §10 的第 1 段。

## Global Constraints

- 按仓库的 CLAUDE.md 做。在 `.worktrees/session-resources-p1` 里开发，分支 `feat/session-resources-p1`。本文和规格现在是主 checkout 里没有提交的文件，开工时先把这两个文件拷进 worktree 并提交。
- 合并的提交信息：`merge: 会话里的程序能交出文件，别的设备用命令看、取、送（feat/session-resources-p1）`。不改版本号，不打 tag，不推送，不发版。
- 不改 `rust/term/`，不改 `cfg(windows)` 里的代码。新代码在 Windows 和 Linux 上要能编译；用到符号链接的测试加 `#[cfg(unix)]`。合并后在 `tasks/todo.md` 留一句，请 Windows 的集成会话留意。
- 4 个错误的英文写法固定：`no session`、`not handed over`、`denied`、`gone`。`needs a person` 这一段也实现，虽然 `screen` 项要第 2 段才会出现。
- 清单每个会话最多 500 项（§4.1）。拒绝名单 5 项写死（§4.4）：`<数据目录>/local/`、`~/.ssh`、`~/.gnupg`、`~/.aws`、`~/.rapp`。
- 落点固定（§4.2）：取到的在 `<数据目录>/files/from/<设备编号>/<原路径>`；送来的在 `<数据目录>/files/from/<发送方编号>/<年月日>/<文件名>`。未完成的文件以 `.rapp-part` 结尾。
- 文件内容、终端里的文字不进任何日志。路径只进留痕文件（§4.5），不进运行日志和访问记录；访问记录里只写指令名和结果。
- 不读出也不打印 `local/ipc.token`、`~/.ssh`、`~/.rapp` 的内容。
- 命令打印给人看的中文按 CLAUDE.md「写给用户看的文字」写。
- 每个任务做完：改到的 crate 测试全过，`cargo clippy --workspace -- -D warnings` 通过，然后提交。

## Review Focus

规格没有逐条写、但最容易出事的 5 种情况。每条的测试写在括号里的任务中。

1. **用 `..` 或符号链接绕出清单。** 请求 `/tmp/x/../secret`，或清单里的文件是指向 `~/.ssh` 里面的链接。都按解开链接后的路径比对。（Task 2）
2. **文件在传的时候还在被写。** AI 还没写完就被取。取到的字节数和开头报的大小不一致时，丢掉半截文件，回 `changed`，不留下看起来完整的文件。（Task 5）
3. **两个取同一个文件的请求同时到。** 第二个回 `busy`，不能两个一起写同一个 `.rapp-part`。（Task 5）
4. **送来的文件名带路径。** `../../x`、`/etc/passwd`、空名字、只有点的名字。落点永远在 `files/from/<发送方>/<年月日>/` 里面。（Task 6）
5. **会话已经结束。** `add` 之后终端关了：`ls` 和 `get` 回 `no session`，清单被清掉；已经取到本机的文件还在。（Task 3、Task 5）

---

### Task 1: 3 条指令和能力标记

**Files:**
- Modify: `rust/net/src/msg.rs`（`enum Op`）
- Modify: `rust/service/src/workers.rs`（`capabilities`）
- Test: `rust/net/src/msg.rs` 里现有的测试模块；`rust/service/src/peer.rs` 里 `capabilities` 的那个测试

**Interfaces:**
- Produces（线上的名字按现有规则是蛇形：`res_list`、`res_get`、`res_put`）：

```rust
/// What terminal session `term` has handed over.
ResList { term: String },
/// The bytes of `path`, which `term` has handed over, from `offset` on. `ui`: a person tapped it.
ResGet { term: String, path: String, offset: u64, ui: bool },   // offset 0 and ui false are left off the wire
/// A file for `term`: `size` bytes follow the reply, from `offset` on.
ResPut { term: String, name: String, size: u64, offset: u64 },  // offset 0 is left off the wire
```

- Produces：`list_apps` 的应答里 `capabilities.res == true`。

- [ ] **Step 1: 写失败的测试 `res_ops_round_trip`**

```rust
let v = json!({"op":"res_get","term":"term:pty:a","path":"/tmp/a.md"});
assert_eq!(serde_json::from_value::<Op>(v.clone()).unwrap(),
           Op::ResGet { term: "term:pty:a".into(), path: "/tmp/a.md".into(), offset: 0, ui: false });
assert_eq!(serde_json::to_value(Op::ResGet { term: "term:pty:a".into(), path: "/tmp/a.md".into(), offset: 0, ui: false }).unwrap(), v);
assert!(serde_json::from_value::<Op>(json!({"op":"res_put","term":"t","name":"a.png"})).is_err()); // size is required
```

- [ ] **Step 2: 在 `capabilities` 的测试里加 `assert_eq!(r["capabilities"]["res"], true);`，运行，两处都失败**
- [ ] **Step 3: 加 3 个变体和能力标记**
- [ ] **Step 4: `cargo test -p rapp-net -p rapp-service`，通过，提交**

### Task 2: 清单和核对点（纯逻辑）

**Files:**
- Create: `rust/service/src/res/mod.rs`、`rust/service/src/res/grants.rs`、`rust/service/src/res/check.rs`
- Modify: `rust/service/src/lib.rs`（`mod res;`）、`rust/service/src/state.rs`（`State` 加 `pub res: res::Grants`）
- Test: 两个文件各自的 `#[cfg(test)]`

**Interfaces:**
- Produces:

```rust
// grants.rs
pub const MAX_GRANTS: usize = 500;
#[derive(Clone, Copy, PartialEq, Debug)] pub enum How { Said, Put, Screen }   // wire: "said" | "put" | "screen"
#[derive(Clone, PartialEq, Debug)]
pub struct Grant { pub path: PathBuf, pub how: How, pub by: String, pub at: u64, pub seen: Option<String>, pub ok: bool }
#[derive(Default)] pub struct Grants(/* Mutex<HashMap<String, Vec<Grant>>> */);
impl Grants {
    /// False when `g.path` is already in `term`'s list (the entry there is kept as it is).
    pub fn add(&self, term: &str, g: Grant) -> bool;
    pub fn list(&self, term: &str) -> Vec<Grant>;           // oldest first
    pub fn mark_ok(&self, term: &str, path: &Path);
    /// Drops the lists of the terms not in `live`.
    pub fn keep_only(&self, live: &[String]);
}

// check.rs
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refuse { NoSession, NotHandedOver, Denied, Gone, NeedsAPerson }
impl Refuse { pub fn as_str(self) -> &'static str; }       // the five strings of Global Constraints
pub struct Ask<'a> { pub alive: bool, pub grants: &'a [Grant], pub path: &'a Path, pub ui: bool, pub home: &'a Path, pub data: &'a Path }
/// The canonical path to open, or why not. Checks in the order of spec §4.4, rows 2 to 6.
pub fn may_read(a: &Ask) -> Result<PathBuf, Refuse>;
/// Whether `canon` is under one of the five places of the deny list.
pub fn denied(canon: &Path, home: &Path, data: &Path) -> bool;
```

- `Grant.path` 存的是 `add` 当时解开链接后的路径。
- `may_read` 里 `path` 解不开（文件没了）时：按字面去掉 `.` 和 `..` 后和清单比，在清单里回 `Gone`，不在回 `NotHandedOver`。
- 清单满了再 `add`：先挤掉最旧的 `how == Screen && !ok`；没有这样的项就挤掉最旧的一项。

- [ ] **Step 1: 给 `may_read` 写表格测试 `may_read_table`，至少 10 行**

| 行 | 情况 | 期望 |
| --- | --- | --- |
| 1 | `alive: false` | `Err(NoSession)` |
| 2 | 路径不在清单里 | `Err(NotHandedOver)` |
| 3 | 请求 `/d/x/../a.md`，清单里是 `/d/a.md` | `Ok(/d/a.md)` |
| 4 | 清单里的文件是指向 `<home>/.ssh/id` 的链接（`cfg(unix)`） | `Err(Denied)` |
| 5 | 文件在 `<data>/local/` 下 | `Err(Denied)` |
| 6 | 在清单里，文件已删 | `Err(Gone)` |
| 7 | 在清单里，是目录 | `Err(Gone)` |
| 8 | `how: Screen, ok: false`，`ui: false` | `Err(NeedsAPerson)` |
| 9 | `how: Screen, ok: false`，`ui: true` | `Ok(..)` |
| 10 | `how: Screen, ok: true`，`ui: false` | `Ok(..)` |
| 11 | `how: Said`，`ui: false` | `Ok(..)` |

- [ ] **Step 2: 给 `Grants` 写 3 个测试**：`add_twice_keeps_the_first`（第二次返回 false，`at` 没变）；`full_list_evicts_unclicked_screen_first`（499 个 `Said` 加 1 个最新的 `Screen`，再加 1 个：被挤掉的是那个 `Screen`）；`keep_only_drops_ended_terms`。
- [ ] **Step 3: 运行，失败（类型不存在）**
- [ ] **Step 4: 实现，`cargo test -p rapp-service res::`，通过，提交**

### Task 3: 本机的 add 和 ls、留痕、命令

**Files:**
- Create: `rust/net/src/res_addr.rs`（地址的拼和拆）、`rust/service/src/res/local.rs`、`rust/service/src/res/log.rs`、`rust/cli/src/res.rs`
- Modify: `rust/net/src/lib.rs`、`rust/service/src/ipc.rs`（加 `res_add`、`res_ls` 两个分支）、`rust/cli/src/args.rs`（`Cmd::Res`、用法说明）、`rust/cli/src/main.rs`
- Test: `rust/testkit/tests/res.rs`；`res_addr.rs` 和 `res.rs` 各自的单元测试

**Interfaces:**
- Consumes: Task 2 的 `Grants`、`may_read`。会话在不在，用 `crate::term::local(state, &json!({"op":"list"}), wait)` 问一次，取应答里没有 `dead` 的那些 `id`。每次问完调 `keep_only`。
- Produces（地址，`rust/net/src/res_addr.rs`）:

```rust
/// `rapp://<device>/<term, percent-encoded>/<path, each segment percent-encoded>`.
pub fn format(device: &str, term: &str, path: &str) -> String;
pub fn parse(addr: &str) -> Option<(String, String, String)>;   // device, term, path
```

  Windows 的 `D:\a\b.md` 写成 `rapp://<device>/<term>/D:/a/b.md`，拆回来是 `D:\a\b.md` 的事留到 Windows 上有被控端时再做；这一段 `parse` 一律还原成 `/` 开头的路径。

- Produces（IPC）:

| 请求 | 应答 |
| --- | --- |
| `{"cmd":"res_add","term":"<编号>","paths":["/abs/a.md"]}` | `{"ok":true,"added":[{"path","addr"}],"skipped":[{"path","why"}]}`；`why` 是 `no file`、`not a file`、`denied` 之一。会话不在：`{"ok":false,"error":"no session"}` |
| `{"cmd":"res_ls","term":"<编号>"}` | `{"ok":true,"device":"<本机编号>","term":"<编号>","items":[{"addr","path","how","by","at","size","exists"}]}`，旧的在前。会话不在：`no session` |

- Produces（命令）:

```
rapp res add <文件…> [--json]          把文件交给看这个终端的设备（只能在 rapp 的终端里用）
rapp res ls [<设备>/]<会话> [--json]    这个会话交出了什么；在终端里不写会话就是本会话
```

  `add` 从环境变量 `RAPP_TERM` 取会话；没有这个变量时退出码 2，标准错误输出「只能在 rApp 的终端里用」。相对路径先按当前目录变成绝对路径。不带 `--json` 时每行打印一个地址。

- Produces（`rust/cli/src/res.rs`）: `pub fn refs(file: &Path) -> Vec<PathBuf>`。对 `.md` 和 `.html`，找出它引用的、解开后位于同一目录及以下的、确实存在的普通文件，最多 200 个。认 3 种写法：Markdown 的 `](相对路径)`，HTML 的 `src="相对路径"` 和 `href="相对路径"`。带协议的（`http:`、`https:`、`data:`、`rapp:`）和以 `/` 开头的不算。`add` 把这些一起交出去。
- Produces（留痕，`log.rs`）: `pub fn write(data: &Path, device: &str, line: &Value)`，往 `<data>/devices/<device>/res-log/<YYYY-MM-DD>.jsonl` 末尾加一行。行的字段：`ts`（毫秒）、`op`（`add`/`get`/`put`/`ok`）、`dir`（`local`/`in`/`out`）、`peer`、`term`、`path`、`bytes`、`how`、`ui`、`result`。

测试里要一个活的终端：仿 `rust/testkit/tests/reply_term.rs` 的 `bins_real()` 和 `Win` 起一个真的 `rapp-term run`，用 `list_terms` 拿它的编号。把这段放进 `rust/testkit/tests/common/` 给后面的任务共用。

- [ ] **Step 1: 写 `res_addr` 的测试 `addr_round_trip`**：`("250068177", "term:pty:主 机", "/Users/b/我的 文档/a b.md")` 拼出来只含 ASCII，拆回来三样都相同；`parse("rapp://x")`、`parse("http://a/b/c")` 是 `None`。
- [ ] **Step 2: 写 `refs` 的测试 `refs_stay_under_the_file`**：建 `d/a.md`（内容引用 `img/1.png`、`../up.png`、`https://x/y.png`、`/etc/hosts`、`missing.png`）和 `d/img/1.png`、`up.png`。结果只有 `d/img/1.png`。
- [ ] **Step 3: 写 `rust/testkit/tests/res.rs` 的 3 个测试**
  - `add_then_ls_on_this_device`：`res_add` 一个临时文件，`added[0].addr` 能被 `res_addr::parse` 拆开且路径相同；`res_ls` 里有它，`how == "said"`，`exists == true`，`size` 等于文件大小；留痕文件里有 1 行 `op == "add"`。
  - `add_skips_what_cannot_be_read`：交 3 个路径（不存在的、一个目录、`<data>/local/x`），`added` 为空，`skipped` 的 `why` 依次是 `no file`、`not a file`、`denied`。
  - `ended_session_has_no_list`：`res_add` 成功后结束那个终端，`res_ls` 回 `no session`；再起一个同名终端，清单是空的。
- [ ] **Step 4: 运行，失败**
- [ ] **Step 5: 实现服务端两个分支、留痕、命令行**
- [ ] **Step 6: 用命令行的二进制再测一遍 `cli_add_prints_one_address_per_line`**：设 `RAPP_TERM`，运行 `rapp res add a.md`，标准输出恰好 1 行，以 `rapp://` 开头；不设 `RAPP_TERM` 时退出码 2。
- [ ] **Step 7: 全部通过，提交**

### Task 4: 别的设备看清单

**Files:**
- Create: `rust/service/src/res/serve.rs`
- Modify: `rust/service/src/peer.rs`（把 3 条新指令交给 `crate::res::serve::request`，位置紧跟终端那一组指令之后）、`rust/service/src/ipc.rs`（`res_ls` 带 `device` 时去问那台设备，仿 `components_at`）、`rust/cli/src/res.rs`
- Test: `rust/testkit/tests/res.rs`

**Interfaces:**
- Consumes: `crate::pipe::request(state, name, &Op) -> Result<Value, PipeErr>`（已有）。
- Produces: `pub async fn request(state: &Arc<State>, s: Pipe, peer: &Peer, op: Op) -> Result<()>`。先过和终端指令相同的那道门（这台设备不让对方用终端时，回和 `list_terms` 一样的拒绝）。`ResList` 的应答和本机 `res_ls` 的形状相同。
- 访问记录里只写 `{"op":"res_list"}` 和结果，不写路径。
- 命令行：对方回 `unknown op` 时打印「<设备> 的版本太旧，不支持资源」，退出码和 `rapp components` 遇到旧版本时相同。

- [ ] **Step 1: 写 3 个测试**
  - `another_device_sees_the_list`：A 上 `res_add`，B 直连 A 发 `{"op":"res_list","term":t}`，`items[0].path` 是那个文件。
  - `list_is_refused_like_terminals`：A 关掉「允许远程终端」后，`res_list` 和 `list_terms` 回的 `error` 相同。
  - `old_device_says_so`：让本机服务经 IPC 去问一台回 `unknown op` 的假设备，应答的 `error` 是 `unknown op`；命令行输出里有「版本太旧」。
- [ ] **Step 2: 运行，失败**
- [ ] **Step 3: 实现**
- [ ] **Step 4: 通过，提交**

### Task 5: get

**Files:**
- Create: `rust/service/src/res/store.rs`（本机落点、原子写）、`rust/service/src/res/fetch.rs`（去别的设备取）
- Modify: `rust/service/src/res/serve.rs`（`ResGet`）、`rust/service/src/pipe.rs`（加一个能拿到流的入口）、`rust/service/src/ipc.rs`（`res_get`）、`rust/cli/src/res.rs`、`rust/cli/src/args.rs`、`rust/net/src/datadir.rs` 和 `gui/lib/data_dir.dart`（两处的目录表和说明文字加 `files/from/`、`res-log/`，同一个提交）
- Test: `rust/testkit/tests/res.rs`；`store.rs` 的单元测试

**Interfaces:**
- 线上（被取的一方）：请求一行 `res_get`；应答一行 `{"ok":true,"size":N,"mtime":<毫秒>}`，随后是从 `offset` 起的 `N - offset` 个原始字节，然后结束这条流。拒绝时只有一行 `{"ok":false,"error":"<Refuse::as_str()>"}`。`ui` 为真且放行时调 `mark_ok`。
- Produces（`pipe.rs`）: `pub async fn stream(state: &State, name: &str, op: &Op) -> Result<(Pipe, Value), PipeErr>`，返回读完第一行应答之后的流。
- Produces（`store.rs`）:

```rust
/// `<data>/files/from/<device>/<src>`: the leading `/` goes, `C:\a\b` becomes `C/a/b`, a `..` segment is refused.
pub fn local_path(data: &Path, device: &str, src: &str) -> Option<PathBuf>;
pub const PART: &str = ".rapp-part";
```

- Produces（IPC）: `{"cmd":"res_get","addr":"rapp://…","ui":false}` 的应答：

| 情况 | 应答 |
| --- | --- |
| 取到了 | `{"ok":true,"path":"<本机绝对路径>","bytes":N,"fresh":true}` |
| 本机那份的大小和修改时间都和源相同 | `{"ok":true,"path":…,"bytes":N,"fresh":false}`，不传字节 |
| 对方离线、`gone` 或 `no session`，本机有副本 | `{"ok":true,"path":…,"stale":true,"why":"offline"\|"gone"\|"no session"}` |
| 同上，本机没有副本 | `{"ok":false,"error":<原因>}` |
| 别的拒绝 | `{"ok":false,"error":…}`，本机副本不动 |
| 同一个落点正在取 | `{"ok":false,"error":"busy"}` |
| 收到的字节数和 `size` 不一致 | 删掉 `.rapp-part`，`{"ok":false,"error":"changed"}` |

- 写法：写 `<落点>.rapp-part`，写完把修改时间设成源的 `mtime`（`File::set_modified`），再改名成落点。本机已有 `.rapp-part` 时，用它现有的字节数作 `offset`。
- 命令：`rapp res get <地址> [--json]`。标准输出只有本机路径 1 行；`stale` 时在标准错误输出加 1 行「对方不在线，这是 <时间> 取的」。不问大小，`--json` 里带 `bytes`。
- 两边各写一行留痕：被取的一方 `dir: "out"`，取的一方 `dir: "in"`。

- [ ] **Step 1: 写 `store` 的测试 `local_path_table`**：`("/tmp/a.md")` → `<data>/files/from/<d>/tmp/a.md`；`("C:\\a\\b.md")` → `…/C/a/b.md`；`("/a/../b")` → `None`；`("")` → `None`。
- [ ] **Step 2: 写 `rust/testkit/tests/res.rs` 的 8 个测试**（A 是被取的一方，C 是另一台本机服务，经 IPC 带地址去取）
  - `get_copies_the_bytes`：1 MiB 随机内容。C 上的落点文件逐字节相同，修改时间等于源的；应答的 `path` 就是落点。
  - `get_twice_moves_nothing`：第二次 `fresh == false`；A 的留痕里 `out` 只有 1 行。
  - `get_takes_the_newer_file`：C 取到一次后，A 上改掉文件内容（大小或修改时间变了），C 再取：`fresh == true`，落点文件是新内容，目录里没有留下 `.rapp-part`。
  - `get_what_was_not_handed_over`：`error == "not handed over"`；C 的 `files/from/` 下没有新文件，也没有 `.rapp-part`。
  - `get_resumes_from_the_part`：先在 C 的落点旁放一个只有前 4096 字节的 `.rapp-part`，再取：最后的文件完整；A 的留痕里那一行 `bytes` 是 `size - 4096`。
  - `get_after_the_session_ended`：C 先取到一次，A 结束终端，C 再取：`stale == true`，`why == "no session"`，落点文件还在且没变。
  - `get_while_the_file_shrinks`：A 报了 `size` 之后文件被截短（测试里用一个在发第一块之后截短文件的钩子，或直接用假的被取方发少字节）：C 回 `changed`，没有落点文件，没有 `.rapp-part`。
  - `two_gets_of_one_file`：同时发两个 `res_get`：一个成功，一个 `busy`；落点文件完整。
- [ ] **Step 3: 运行，失败**
- [ ] **Step 4: 实现被取的一方**（流式读文件，不整个读进内存）
- [ ] **Step 5: 实现取的一方和命令**
- [ ] **Step 6: 通过，提交**

### Task 6: put

**Files:**
- Create: `rust/service/src/res/name.rs`（文件名）、`rust/service/src/res/send.rs`（往别的设备送）
- Modify: `rust/service/src/res/serve.rs`（`ResPut`）、`rust/service/src/ipc.rs`（`res_put`）、`rust/cli/src/res.rs`、`rust/cli/src/args.rs`
- Test: `rust/testkit/tests/res.rs`；`name.rs` 的单元测试

**Interfaces:**
- Produces（`name.rs`）:

```rust
/// A name safe to create under the inbox: the last path segment only; spaces become `_`; control characters,
/// `/ \ : * ? " < > |` and leading dots go; empty becomes `file`; at most 200 bytes, the extension kept.
pub fn safe_name(name: &str) -> String;
/// `a.png`, then `a-2.png`, `a-3.png`… : the first that `taken` does not hold.
pub fn unique(name: &str, taken: &dyn Fn(&str) -> bool) -> String;
```

- 线上（收的一方）：请求一行 `res_put`。门和 `res_list` 相同；会话不在回 `no session`。应答一行 `{"ok":true,"have":K}`，`K` 是已有的 `<目录>/<safe_name>.<size>.rapp-part` 的字节数（没有就是 0；`offset` 和 `K` 不一致时以 `K` 为准）。随后读 `size - K` 个字节。收齐后改名成 `unique` 给的名字，进清单（`how: Put`，`by` 是发送方的编号），再回一行 `{"ok":true,"path":"<绝对路径>","addr":"rapp://…"}`。字节数不够就断了：留着 `.rapp-part`，不进清单。
- 目录：`<data>/files/from/<发送方编号>/<本机时区的 YYYYMMDD>/`。发送方编号用 `Peer` 里能拿到的那个设备编号；开工时确认字段名。
- Produces（IPC）: `{"cmd":"res_put","to":"<设备>/<会话>","file":"/abs/x.png"}` → `{"ok":true,"path":"<对方机器上的绝对路径>","addr":…}`。
- 命令：`rapp res put <文件…> --to <设备>/<会话> [--json]`，每个文件在标准输出打印 1 行对方机器上的路径。有一个失败就继续送剩下的，最后退出码 1。
- 两边各写一行留痕。

- [ ] **Step 1: 写 `name` 的测试 `safe_name_table`**

| 输入 | 输出 |
| --- | --- |
| `a b.png` | `a_b.png` |
| `../../x` | `x` |
| `/etc/passwd` | `passwd` |
| `C:\\dir\\f.txt` | `f.txt` |
| `` | `file` |
| `.env` | `env` |
| `...` | `file` |
| 300 个 `a` 加 `.md` | 不超过 200 字节，以 `.md` 结尾 |

  再加 `unique_adds_a_number`：`a.png` 被占时得到 `a-2.png`，`a-2.png` 也被占时得到 `a-3.png`；没有扩展名的 `a` 得到 `a-2`。
- [ ] **Step 2: 写 `rust/testkit/tests/res.rs` 的 5 个测试**
  - `put_lands_in_the_inbox`：文件在 A 的 `files/from/<发送方>/<今天>/` 下，逐字节相同；`res_ls` 里有它，`how == "put"`；应答的 `path` 就是它。
  - `put_never_overwrites`：同名再送一次不同内容：多出 `-2` 的文件，第一个的内容没变。
  - `put_with_a_path_for_a_name`：`name` 是 `../../../x`：文件仍在那个目录里，叫 `x`。
  - `put_resumes`：先发一半就断开，A 上只有 `.rapp-part`，清单里没有它；再送一次，`have` 是已发的字节数，最后文件完整、进了清单。
  - `put_to_an_ended_session`：`error == "no session"`，A 上没有多出文件。
- [ ] **Step 3: 运行，失败**
- [ ] **Step 4: 实现收的一方**
- [ ] **Step 5: 实现送的一方和命令**
- [ ] **Step 6: 通过，提交**

### Task 7: 收尾和合并

**Files:**
- Modify: `rust/cli/src/args.rs`（用法说明里 4 行 `rapp res …`）、`docs/superpowers/specs/2026-11-13-rapp-config-reference.md`（数据目录一节加 `files/from/`、`res-log/`）、`tasks/todo.md`

- [ ] **Step 1: 跑一遍规格 §10 第 1 段的 9 条，对照测试。** 每条写明由哪个测试覆盖；第 6 条（符号链接）和第 9 条（旧版本）分别是 Task 2 的第 4 行和 Task 4 的 `old_device_says_so`。有没覆盖到的，补测试。
- [ ] **Step 2: 完整门禁。** `cargo test --workspace --no-fail-fast`、`cargo clippy --workspace -- -D warnings`、`flutter analyze`、`flutter test`（只改了 `data_dir.dart` 的文字，相关测试要过）。
- [ ] **Step 3: 在 `tasks/todo.md` 加一节「会话资源第 1 段」。** 写明做了什么、哪些只在 `cfg(unix)` 下测过，并列出要用户在两台 Mac 上做的实机检查：规格 §10 第 1 段的第 1、3、4、5、7 条，各写上要运行的命令和应看到的结果。再留一句给 Windows 的集成会话。
- [ ] **Step 4: 合并进本机 main。** 先 `git merge main` 到分支，再在 main 上 `git merge --no-ff`。删掉 worktree 和分支。
- [ ] **Step 5: 向用户报告。** 4 件事：4 条命令各自能做什么；测试的数量；和本计划不一样的地方；第 2 段开工前要用户做的实机检查。

## 这份计划没有定的

- **`crate::term::local` 应答的形状、`Peer` 里设备编号的字段名、`components_at` 怎样把设备名解析成编号。** 写计划时只读了入口。Task 3、4、6 开工时各确认一次。
- **测试里两台本机服务互相取。** 现有测试里有经 IPC 带 `device` 去问另一台的写法，没有读它怎样搭起两台。Task 5 开工时先找到这一段再写测试。
- **大文件的上限。** 规格没有定。这一段不设上限，磁盘写满时回 `no space`，`.rapp-part` 留着。
