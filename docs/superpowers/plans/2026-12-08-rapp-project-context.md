# 项目的上下文：CONTEXT.md 和 rapp ctx 三条命令 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 一个项目能记下「上下文仓库是哪个」，任何一台主机用 `rapp ctx ls` 就知道这个项目的代码、issues、wiki、工单在哪；只有命令，没有界面。

**Architecture:** 入口表是上下文仓库根目录的 `CONTEXT.md`，命令行自己读和检查，不经本机服务。「项目 → 仓库地址」存成中心服务的一份新文档 `context`，命令行直接读写；「项目 → 本机目录」存在这台的 `local/ctx.json`。不运行 git，不改 `workspace.json`，不改界面。

**Tech Stack:** Rust，只动 `rust/cli`；文档动 `services/center/api/prefs.md` 和 `rust/net/src/datadir/README.md`。不加新的依赖。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-project-context-design.md`（下文的「§」都指它）。

## Global Constraints

- 按仓库的 CLAUDE.md 做。在 `.worktrees/project-context` 里开发，分支 `feat/project-context`。本文和规格现在是主 checkout 里没有提交的文件，开工时先把这两个文件拷进 worktree 并提交。
- 合并的提交信息：`merge: 项目能记下上下文在哪，新主机用 rapp ctx 一条命令找到（feat/project-context）`。不改版本号，不打 tag，不推送，不发版。
- 别的分支也在改 `rust/cli/src/args.rs` 和 `main.rs`（`rapp term`、`rapp res`）。合并前先 `git merge main` 到自己的分支，解决冲突再合。
- 不改 `gui/`，不改 `rust/service/`，不改 `cfg(windows)` 里的代码。新代码在 Windows 和 Linux 上要能编译；用到 Unix 路径或符号链接的测试加 `#[cfg(unix)]`。
- 不加依赖。frontmatter 手写解析，只认 §3 这一种写法。JSON 用 `serde_json::Value`。
- 不运行 `git` 这个程序。只读 `.git` 下的文件。
- `rapp ctx` 只会写 3 个地方：`CONTEXT.md`（只有 `init`，且不覆盖）、`<数据目录>/local/ctx.json`、中心服务的 `context` 文档。
- 带口令的地址（`://用户:口令@`）不打印、不存、不上传，也不进报错的文字。报错只说是哪一行、哪个键。
- 中心服务文档的写法固定（§5）：`{"v":1,"projects":{"<项目 id>":{"repo":"<地址>"}}}`。本机文件：`{"v":1,"projects":{"<项目 id>":{"dir":"<绝对路径>","repo":"<地址>"}}}`。
- 预设的 10 个名字和地址照 §4 的表，一个字不改。实现时逐个打开官方文档核对；对不上的那行把地址留空，并在合并说明里写出来。
- 命令打印给人看的中文按 CLAUDE.md「写给用户看的文字」写。`USAGE` 里加 3 行。
- 退出码照 `rust/cli/src/out.rs` 的 `exit_code`：写法不对是 2；新增一个错误码 `not_here`，退出码 8，意思是「知道项目的上下文仓库，但这台没有本机目录」。其余失败是 1。
- 每个任务做完：`cargo test -p rapp-cli` 全过，`cargo clippy --workspace -- -D warnings` 通过，然后提交。

## 开工先确认的 3 件

1. `crate::ipc::call(cmd, wait)` 在本机服务没运行时返回 `Err(Gone)` 而不是退出进程。`rapp ctx` 要靠它在服务没开时退回本机文件。不是这样就在 `ipc.rs` 里补一个不退出的。
2. 本机服务对 `{"cmd":"state"}` 的回答里，中心服务的地址在 `url` 字段（`center.rs` 现在就这么读）。
3. 中心服务的 `workspace` 文档里，项目在 `data.projects`，每项有 `id` 和 `name`（对照 `gui/lib/ui/workspace_store.dart` 的 `toJson`）。本机的 `shared/workspace.json` 是同一个形状，少了外面那层 `{at, data}`。

## Review Focus

规格没有逐条写、但最容易出事的 5 种情况。每条的测试写在括号里的任务中。

1. **仓库的 `origin` 地址里带令牌。** `https://bruce:ghp_xxx@github.com/a/b.git`。`here` 必须拒绝，令牌不进 `ctx.json`、不进中心服务、不进报错文字。（Task 2、Task 5）
2. **在 git worktree 里运行。** 本仓库的开发都在 `.worktrees/` 下，那里的 `.git` 是一个文件。根目录要找得到，`origin` 要从公共目录的 `config` 读。（Task 2）
3. **值里有冒号和井号。** `where: https://a.b/c`、`note: 见 #12`。一行只按第一个「冒号加空格」切开；井号只有在一行的开头（去掉空白后）才算注释。（Task 1）
4. **文件是 Windows 换行、带 BOM、或用 tab 缩进。** 前两种照常解析；tab 缩进报错并指出行号。（Task 1）
5. **两台设备同时 `here`。** 第二个写入会收到 409。重读、合并自己的那一项、再写一次；别的项目的记录不能被冲掉。（Task 3、Task 5）

---

### Task 1: 入口表的解析、检查和模板

**Files:**
- Create: `rust/cli/src/ctx_table.rs`
- Modify: `rust/cli/src/main.rs`（加 `mod ctx_table;`）

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind { Dir, Git, Mcp }
#[derive(Debug, Clone, PartialEq)]
pub struct Entry { pub use_: String, pub kind: Kind, pub where_: String, pub read_only: bool, pub note: String }
#[derive(Debug, PartialEq)]
pub struct Table { pub entries: Vec<Entry>, pub notes: String }
/// `line` 从 1 开始，是 CONTEXT.md 里的行号。`why` 是给人看的中文，不含任何值。
#[derive(Debug, PartialEq)]
pub struct Bad { pub line: usize, pub why: String }
pub fn parse(text: &str) -> Result<Table, Bad>;
/// 地址里有 `://用户:口令@`。
pub fn has_password(addr: &str) -> bool;
/// (名字, 用途, 类型, 地址)，§4 的 10 行，顺序照表。
pub const PRESETS: &[(&str, &str, Kind, &str)];
/// `with` 里的预设写成正式的行，其余预设写成注释行。Err 是不认识的那个名字。
pub fn template(with: &[String]) -> Result<String, String>;
```

- [ ] **Step 1: 写失败的测试**（`ctx_table.rs` 里的 `#[cfg(test)] mod tests`）

```rust
const GOOD: &str = "---\nentries:\n  - use: 代码\n    kind: git\n    where: git@github.com:acme/hemory.git\n  - use: 工单\n    kind: mcp\n    where: https://mcp.plain.com/mcp\n    read-only: true\n    note: 见 #12\n  - use: 记录\n    kind: dir\n    where: notes/\n---\n\n# 约定\n- 一\n";

#[test] fn reads_the_three_kinds() {
    let t = parse(GOOD).unwrap();
    assert_eq!(t.entries.len(), 3);
    assert_eq!(t.entries[0], Entry { use_: "代码".into(), kind: Kind::Git, where_: "git@github.com:acme/hemory.git".into(), read_only: false, note: "".into() });
    assert!(t.entries[1].read_only);
    assert_eq!(t.entries[1].note, "见 #12");
    assert_eq!(t.entries[1].where_, "https://mcp.plain.com/mcp");
    assert_eq!(t.notes, "# 约定\n- 一\n");
}
#[test] fn crlf_and_bom_are_fine() {
    let t = parse(&format!("\u{feff}{}", GOOD.replace('\n', "\r\n"))).unwrap();
    assert_eq!(t.entries.len(), 3);
}
#[test] fn empty_table() {
    assert_eq!(parse("---\nentries: []\n---\n").unwrap().entries, vec![]);
    assert_eq!(parse("---\n---\n正文\n").unwrap().entries, vec![]);
}
#[test] fn comments_and_blank_lines_inside() {
    let t = parse("---\nentries:\n  # - use: 知识库\n\n  - use: 代码\n    kind: git\n    where: x\n---\n").unwrap();
    assert_eq!(t.entries.len(), 1);
}
#[test] fn quoted_values_lose_their_quotes() {
    let t = parse("---\nentries:\n  - use: \"a: b\"\n    kind: dir\n    where: 'notes/'\n---\n").unwrap();
    assert_eq!((t.entries[0].use_.as_str(), t.entries[0].where_.as_str()), ("a: b", "notes/"));
}
fn bad(text: &str) -> usize { parse(text).unwrap_err().line }
#[test] fn refusals_name_the_line() {
    assert_eq!(bad("没有表头\n"), 1);
    assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    token: abc\n---\n"), 6);
    assert_eq!(bad("---\nowner: me\nentries: []\n---\n"), 2);
    assert_eq!(bad("---\nentries:\n  - use: a\n    kind: web\n    where: x\n---\n"), 4);
    assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n---\n"), 3);              // 缺 where：报这一项的第一行
    assert_eq!(bad("---\nentries:\n  - use: a\n    use: b\n    kind: git\n    where: x\n---\n"), 4);
    assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    read-only: yes\n---\n"), 6);
    assert_eq!(bad("---\nentries:\n\t- use: a\n---\n"), 3);
    assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n    where: x\n"), 1);       // 表头没有收尾
}
#[test] fn secrets_and_escapes_are_refused_without_echo() {
    let e = parse("---\nentries:\n  - use: a\n    kind: git\n    where: https://bruce:hunter2@github.com/a/b.git\n---\n").unwrap_err();
    assert_eq!(e.line, 5);
    assert!(!e.why.contains("hunter2"));
    for w in ["../x", "a/../../x", "/etc", "~/x", "C:\\x"] {
        assert_eq!(bad(&format!("---\nentries:\n  - use: a\n    kind: dir\n    where: {w}\n---\n")), 5, "{w}");
    }
}
#[test] fn has_password_cases() {
    assert!(has_password("https://u:p@h/x"));
    assert!(!has_password("git@github.com:a/b.git"));
    assert!(!has_password("https://h/x?a=b:c@d"));
    assert!(!has_password("https://u@h/x"));
}
#[test] fn template_round_trips() {
    let t = template(&["ones".into(), "plain".into()]).unwrap();
    let p = parse(&t).unwrap();
    assert_eq!(p.entries.iter().map(|e| e.where_.as_str()).collect::<Vec<_>>(), ["", "https://mcp.plain.com/mcp"]);
    assert_eq!(parse(&template(&[]).unwrap()).unwrap().entries, vec![]);
    assert!(template(&[]).unwrap().contains("# - use:"));
    assert_eq!(template(&["nope".into()]), Err("nope".into()));
    assert_eq!(PRESETS.len(), 10);
}
```

`template_round_trips` 里 `ones` 的地址是空的：所以 `where` 这个键必须有，但值可以是空串。空的 `where` 在 `ls` 里显示成「（还没填）」。

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test -p rapp-cli ctx_table`
Expected: 编译失败，`parse` 等没有定义。

- [ ] **Step 3: 实现 `ctx_table.rs`**

解析按行做：去 BOM，每行去掉行尾的 `\r`；第 1 行必须是 `---`；到下一个 `---` 为止是表头，之后（去掉开头的空行）是 `notes`。表头里：空行和去空白后以 `#` 开头的行跳过；顶层只认 `entries:`（后面可以跟 `[]`）；`  - 键: 值` 开始一项，`    键: 值` 接着这一项；键和值按第一个 `: ` 切，值去首尾空白，成对的引号去掉。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test -p rapp-cli ctx_table`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add rust/cli/src/ctx_table.rs rust/cli/src/main.rs
git commit -m "feat(cli): CONTEXT.md 入口表的解析、检查和模板"
```

### Task 2: 仓库根、origin 地址、本机记录、认项目

**Files:**
- Create: `rust/cli/src/ctx_store.rs`
- Modify: `rust/cli/src/main.rs`（加 `mod ctx_store;`）

**Interfaces:**
- Consumes: `ctx_table::has_password`
- Produces:

```rust
/// 从 `from` 往上，第一个含 `.git`（目录或文件）的目录。
pub fn repo_root(from: &Path) -> Option<PathBuf>;
#[derive(Debug, PartialEq)]
pub enum Origin { Url(String), HasPassword, None }
/// 只读文件：`.git/config`；`.git` 是文件时跟着 `gitdir:` 和里面的 `commondir` 找到公共目录。
pub fn origin(repo: &Path) -> Origin;

#[derive(Debug, Clone, PartialEq)]
pub struct Here { pub dir: String, pub repo: String }
/// `<root>/local/ctx.json`。文件不在或读不懂都是空表。
pub fn load_local(root: &Path) -> BTreeMap<String, Here>;
pub fn save_local(root: &Path, all: &BTreeMap<String, Here>) -> anyhow::Result<()>;

#[derive(Debug, Clone, PartialEq)]
pub struct Project { pub id: String, pub name: String }
/// `workspace` 是 `{"projects":[{"id","name",…}]}`；别的形状得到空表。
pub fn projects_from(workspace: &Value) -> Vec<Project>;
#[derive(Debug, PartialEq)]
pub enum Pick { None, Many(Vec<String>) }
/// 先按名字全等；没有就按 id 的前缀（至少 4 位）。结果不唯一是 `Many`，带各自的「名字 (id 前 8 位)」。
pub fn pick<'a>(all: &'a [Project], word: &str) -> Result<&'a Project, Pick>;
```

- [ ] **Step 1: 写失败的测试**

```rust
fn repo(dir: &Path, config: &str) { fs::create_dir_all(dir.join(".git")).unwrap(); fs::write(dir.join(".git/config"), config).unwrap(); }
const CFG: &str = "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = git@x:up/up.git\n[remote \"origin\"]\n\turl = git@github.com:acme/hemory-vault.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";

#[test] fn finds_root_from_a_subdir() {
    let t = tempfile::tempdir().unwrap(); repo(t.path(), CFG);
    fs::create_dir_all(t.path().join("a/b")).unwrap();
    assert_eq!(repo_root(&t.path().join("a/b")), Some(t.path().to_path_buf()));
    assert_eq!(repo_root(Path::new("/")), None);
}
#[test] fn reads_origin_not_upstream() {
    let t = tempfile::tempdir().unwrap(); repo(t.path(), CFG);
    assert_eq!(origin(t.path()), Origin::Url("git@github.com:acme/hemory-vault.git".into()));
}
#[test] fn origin_with_password_is_flagged() {
    let t = tempfile::tempdir().unwrap();
    repo(t.path(), "[remote \"origin\"]\n\turl = https://bruce:ghp_x@github.com/a/b.git\n");
    assert_eq!(origin(t.path()), Origin::HasPassword);
}
#[test] fn no_origin() {
    let t = tempfile::tempdir().unwrap(); repo(t.path(), "[core]\n");
    assert_eq!(origin(t.path()), Origin::None);
}
#[test] fn worktree_reads_the_common_config() {
    let t = tempfile::tempdir().unwrap();
    let main = t.path().join("main"); repo(&main, CFG);
    let meta = main.join(".git/worktrees/wt"); fs::create_dir_all(&meta).unwrap();
    fs::write(meta.join("commondir"), "../..\n").unwrap();
    let wt = t.path().join("wt"); fs::create_dir_all(wt.join("sub")).unwrap();
    fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
    assert_eq!(repo_root(&wt.join("sub")), Some(wt.clone()));
    assert_eq!(origin(&wt), Origin::Url("git@github.com:acme/hemory-vault.git".into()));
}
#[test] fn local_round_trips_and_survives_garbage() {
    let t = tempfile::tempdir().unwrap();
    assert!(load_local(t.path()).is_empty());
    let mut m = BTreeMap::new();
    m.insert("ab12".to_string(), Here { dir: "/x/y".into(), repo: "git@h:a/b.git".into() });
    save_local(t.path(), &m).unwrap();
    assert_eq!(load_local(t.path()), m);
    let v: Value = serde_json::from_slice(&fs::read(t.path().join("local/ctx.json")).unwrap()).unwrap();
    assert_eq!(v, json!({"v":1,"projects":{"ab12":{"dir":"/x/y","repo":"git@h:a/b.git"}}}));
    fs::write(t.path().join("local/ctx.json"), "{oops").unwrap();
    assert!(load_local(t.path()).is_empty());
}
#[test] fn picks_by_name_then_id_prefix() {
    let all = projects_from(&json!({"projects":[{"id":"aaaa1111bbbb","name":"hemory"},{"id":"aaaa2222cccc","name":"rapp"},{"id":"dddd","name":"rapp"}]}));
    assert_eq!(pick(&all, "hemory").unwrap().id, "aaaa1111bbbb");
    assert_eq!(pick(&all, "aaaa2").unwrap().name, "rapp");
    assert_eq!(pick(&all, "nope"), Err(Pick::None));
    assert_eq!(pick(&all, "aaa"), Err(Pick::None));                       // 前缀不到 4 位
    assert!(matches!(pick(&all, "rapp"), Err(Pick::Many(v)) if v.len() == 2));
    assert!(matches!(pick(&all, "aaaa"), Err(Pick::Many(v)) if v.len() == 2));
    assert!(projects_from(&json!({"x":1})).is_empty());
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test -p rapp-cli ctx_store`
Expected: 编译失败。

- [ ] **Step 3: 实现 `ctx_store.rs`**

`save_local` 用 `rapp_net::config::write_private` 写（权限和别的本机私有文件一致）。`origin` 只找 `[remote "origin"]` 这一段里的 `url =`。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test -p rapp-cli ctx_store`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add rust/cli/src/ctx_store.rs rust/cli/src/main.rs
git commit -m "feat(cli): 找仓库根和 origin、本机的 ctx.json、按名字认项目"
```

### Task 3: 读写中心服务的一份文档

**Files:**
- Modify: `rust/cli/src/center.rs`
- Modify: `services/center/api/prefs.md`（「Names in use」表加一行 `context`：`{"v":1,"projects":{<project id>:{"repo":…}}}`，written by `rapp ctx`）

**Interfaces:**
- Produces（都在 `center.rs`，`pub(crate)`）：

```rust
/// 本机服务在用的中心服务地址。服务没运行、或没有在用的中心服务，是 None。
pub(crate) async fn url() -> Option<String>;
/// `GET /prefs/v1/<name>` → (at, data)。不在的文档是 (0, Null)。
pub(crate) async fn get_doc(url: &str, name: &str) -> Result<(u64, Value), String>;
#[derive(Debug, PartialEq)]
pub(crate) enum Put { Done, Stale { at: u64, data: Value } }
/// `PUT /prefs/v1/<name>`，正文 `{"at","base","data"}`。204 是 Done，409 是 Stale（带服务上现有的那份）。
pub(crate) async fn put_doc(url: &str, name: &str, at: u64, base: u64, data: &Value) -> Result<Put, String>;
/// 读、改、写；遇到 Stale 用它带回来的那份再改一次、再写一次。两次都 Stale 是 Err。
pub(crate) async fn edit_doc(url: &str, name: &str, now: u64, change: &dyn Fn(Value) -> Value) -> Result<(), String>;
```

- [ ] **Step 1: 写失败的测试**

照 `center.rs` 里现有测试的办法：起一个 `TcpListener`，按顺序回写好的 HTTP 回答，同时记下收到的请求。

```rust
#[tokio::test] async fn get_doc_reads_at_and_data() {
    let (url, _seen) = serve(vec![ok_json(r#"{"at":7,"data":{"v":1}}"#)]).await;
    assert_eq!(get_doc(&url, "context").await, Ok((7, json!({"v":1}))));
}
#[tokio::test] async fn put_doc_sends_base_and_reads_204_and_409() {
    let (url, seen) = serve(vec![no_content(), conflict(r#"{"at":9,"data":{"k":2}}"#)]).await;
    assert_eq!(put_doc(&url, "context", 10, 7, &json!({"k":1})).await, Ok(Put::Done));
    assert_eq!(put_doc(&url, "context", 11, 7, &json!({"k":1})).await, Ok(Put::Stale { at: 9, data: json!({"k":2}) }));
    let first = seen.lock().unwrap()[0].clone();
    assert!(first.starts_with("PUT /prefs/v1/context HTTP/1.1\r\n"));
    assert!(first.contains("Content-Length: "));
    let body: Value = serde_json::from_str(first.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body, json!({"at":10,"base":7,"data":{"k":1}}));
}
#[tokio::test] async fn edit_doc_retries_once_on_the_newer_copy() {
    // 读到 at=7；第一次写被 409 顶回来，带着别人刚写的 other；第二次写要保留 other。
    let (url, seen) = serve(vec![
        ok_json(r#"{"at":7,"data":{"v":1,"projects":{}}}"#),
        conflict(r#"{"at":9,"data":{"v":1,"projects":{"other":{"repo":"r2"}}}}"#),
        no_content(),
    ]).await;
    let add = |mut d: Value| { d["projects"]["mine"] = json!({"repo":"r1"}); d };
    assert_eq!(edit_doc(&url, "context", 20, &add).await, Ok(()));
    let last = seen.lock().unwrap()[2].clone();
    let body: Value = serde_json::from_str(last.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body, json!({"at":20,"base":9,"data":{"v":1,"projects":{"mine":{"repo":"r1"},"other":{"repo":"r2"}}}}));
}
#[tokio::test] async fn edit_doc_gives_up_after_two_conflicts() {
    let (url, _) = serve(vec![ok_json(r#"{"at":1,"data":null}"#), conflict(r#"{"at":2,"data":null}"#), conflict(r#"{"at":3,"data":null}"#)]).await;
    assert!(edit_doc(&url, "context", 20, &|d| d).await.is_err());
}
```

`serve`、`ok_json`、`no_content`、`conflict` 是这组测试自己的小帮手，写在测试模块里。

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test -p rapp-cli center`
Expected: 编译失败。

- [ ] **Step 3: 实现**

`url()` 用 `crate::ipc::call`（不退出的那个），等 3 秒。`put_doc` 复用现有 `get` 的连接和读回答的代码：把它改成能带方法和正文的一个函数，`get` 变成它的薄封装。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test -p rapp-cli center`
Expected: PASS，原有的测试也过。

- [ ] **Step 5: 提交**

```bash
git add rust/cli/src/center.rs services/center/api/prefs.md
git commit -m "feat(cli): 读写中心服务的一份设置文档，冲突时重读再写一次"
```

### Task 4: `rapp ctx init`，以及命令的入口

**Files:**
- Create: `rust/cli/src/ctx.rs`
- Modify: `rust/cli/src/args.rs`（`USAGE`、`Cmd::Ctx`、`"ctx"` 分支）
- Modify: `rust/cli/src/main.rs`（`mod ctx;`、分派）
- Modify: `rust/cli/src/out.rs`（`"not_here" => 8`）

**Interfaces:**
- Consumes: `ctx_table::template`、`ctx_store::repo_root`
- Produces:

```rust
#[derive(Debug, PartialEq)]
pub enum What {
    Init { with: Vec<String> },
    Here { project: String, dir: Option<String>, repo: Option<String>, replace: bool },
    Ls { project: Option<String>, all: bool },
}
pub fn parse(args: &[String]) -> Result<(What, bool), String>;   // bool 是 --json
pub async fn run(what: What, json: bool);
/// `init` 的全部逻辑，不碰进程和终端：Ok 是写下的文件。
pub fn init_at(cwd: &Path, with: &[String]) -> Result<PathBuf, InitErr>;
#[derive(Debug, PartialEq)]
pub enum InitErr { NotARepo, Exists(PathBuf), UnknownPreset(String), Io(String) }
```

`USAGE` 加的 3 行：

```
rapp ctx ls [项目] [--all] [--json]    这个项目的上下文在哪：代码、issues、wiki、工单
rapp ctx here <项目> [目录] [--repo 地址] [--replace]   把这个目录记成项目的上下文仓库
rapp ctx init [--with 名字,名字]       在当前仓库写一份 CONTEXT.md 模板
```

- [ ] **Step 1: 写失败的测试**

```rust
fn s(a: &[&str]) -> Vec<String> { a.iter().map(|x| x.to_string()).collect() }
#[test] fn parses_the_three() {
    assert_eq!(parse(&s(&["init"])), Ok((What::Init { with: vec![] }, false)));
    assert_eq!(parse(&s(&["init", "--with", "ones,plain"])), Ok((What::Init { with: s(&["ones", "plain"]) }, false)));
    assert_eq!(parse(&s(&["here", "hemory"])), Ok((What::Here { project: "hemory".into(), dir: None, repo: None, replace: false }, false)));
    assert_eq!(parse(&s(&["here", "hemory", "/x", "--repo", "git@h:a/b.git", "--replace"])),
        Ok((What::Here { project: "hemory".into(), dir: Some("/x".into()), repo: Some("git@h:a/b.git".into()), replace: true }, false)));
    assert_eq!(parse(&s(&["ls"])), Ok((What::Ls { project: None, all: false }, false)));
    assert_eq!(parse(&s(&["ls", "hemory", "--json"])), Ok((What::Ls { project: Some("hemory".into()), all: false }, true)));
    assert_eq!(parse(&s(&["ls", "--all"])), Ok((What::Ls { project: None, all: true }, false)));
}
#[test] fn refuses_bad_usage() {
    assert!(parse(&[]).is_err());
    assert!(parse(&s(&["here"])).is_err());
    assert!(parse(&s(&["ls", "a", "--all"])).is_err());      // 写了项目就不能再 --all
    assert!(parse(&s(&["ls", "--nope"])).is_err());
    assert!(parse(&s(&["init", "--with"])).is_err());
    assert!(parse(&s(&["push"])).is_err());
}
#[test] fn init_writes_once_at_the_root() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(init_at(t.path(), &[]), Err(InitErr::NotARepo));
    fs::create_dir_all(t.path().join(".git")).unwrap();
    fs::create_dir_all(t.path().join("a/b")).unwrap();
    let f = init_at(&t.path().join("a/b"), &s(&["plain"])).unwrap();
    assert_eq!(f, t.path().join("CONTEXT.md"));
    let before = fs::read_to_string(&f).unwrap();
    assert!(crate::ctx_table::parse(&before).unwrap().entries.len() == 1);
    assert_eq!(init_at(t.path(), &[]), Err(InitErr::Exists(f.clone())));
    assert_eq!(fs::read_to_string(&f).unwrap(), before);
    assert_eq!(init_at(t.path(), &s(&["nope"])), Err(InitErr::UnknownPreset("nope".into())));
}
```

`args.rs` 的测试里加一条：`parse(&["ctx","ls"])` 得到 `Cmd::Ctx { what: What::Ls { project: None, all: false }, json: false }`。

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test -p rapp-cli ctx::`
Expected: 编译失败。

- [ ] **Step 3: 实现 `parse`、`init_at` 和 `run` 里 `Init` 的那一支**

`run` 的 `Init`：成功打印两行（文件在哪；下一步是 `rapp ctx here <项目>`）。`Exists` 的话说「已经有了」和文件路径，退出码 1。`Here` 和 `Ls` 两支先各打印「还没做」并退出 1（不要用 `todo!()`），Task 5、6 换掉。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test -p rapp-cli`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add rust/cli/src/ctx.rs rust/cli/src/args.rs rust/cli/src/main.rs rust/cli/src/out.rs
git commit -m "feat(cli): rapp ctx init 写 CONTEXT.md 模板"
```

### Task 5: `rapp ctx here`

**Files:**
- Modify: `rust/cli/src/ctx.rs`

**Interfaces:**
- Consumes: `ctx_store::{repo_root, origin, Origin, load_local, save_local, Here, projects_from, pick}`、`center::{url, get_doc, edit_doc}`、`ctx_table::has_password`
- Produces:

```rust
/// 项目表：先问中心服务的 `workspace` 文档，问不到就读 `<root>/shared/workspace.json`。
pub(crate) async fn projects(root: &Path, center: Option<&str>) -> Vec<Project>;
/// `here` 除了打印以外的全部。`center_repo` 是中心服务上这个项目现在记的地址（没有或问不到是 None）。
/// 决定要做什么，不做读写中心服务这一步。
pub fn here_plan(dir: &Path, repo_flag: Option<&str>, replace: bool, center_repo: Option<&str>) -> Result<HerePlan, HereErr>;
#[derive(Debug, PartialEq)]
pub struct HerePlan { pub dir: PathBuf, pub repo: String, pub write_center: bool }
#[derive(Debug, PartialEq)]
pub enum HereErr { NotARepo, NoOrigin, PasswordInRepo, Differs { center: String, here: String } }
```

- [ ] **Step 1: 写失败的测试**

```rust
fn repo_with(t: &Path, url: &str) { fs::create_dir_all(t.join(".git")).unwrap(); fs::write(t.join(".git/config"), format!("[remote \"origin\"]\n\turl = {url}\n")).unwrap(); }
#[test] fn here_plan_cases() {
    let t = tempfile::tempdir().unwrap(); repo_with(t.path(), "git@h:a/v.git");
    let root = t.path().to_path_buf();
    fs::create_dir_all(root.join("sub")).unwrap();
    // 中心服务还没有记：写上去
    assert_eq!(here_plan(&root.join("sub"), None, false, None), Ok(HerePlan { dir: root.clone(), repo: "git@h:a/v.git".into(), write_center: true }));
    // 记的一样：不用再写
    assert_eq!(here_plan(&root, None, false, Some("git@h:a/v.git")).unwrap().write_center, false);
    // 记的不一样：不改，两个地址都报出来；加 --replace 才换
    assert_eq!(here_plan(&root, None, false, Some("git@h:a/old.git")), Err(HereErr::Differs { center: "git@h:a/old.git".into(), here: "git@h:a/v.git".into() }));
    assert_eq!(here_plan(&root, None, true, Some("git@h:a/old.git")).unwrap().write_center, true);
    // --repo 盖过 .git/config
    assert_eq!(here_plan(&root, Some("git@h:a/x.git"), false, None).unwrap().repo, "git@h:a/x.git");
    assert_eq!(here_plan(&root, Some("https://u:p@h/x.git"), false, None), Err(HereErr::PasswordInRepo));
}
#[test] fn here_plan_refusals() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(here_plan(t.path(), None, false, None), Err(HereErr::NotARepo));
    repo_with(t.path(), "https://bruce:ghp_x@github.com/a/b.git");
    assert_eq!(here_plan(t.path(), None, false, None), Err(HereErr::PasswordInRepo));
    fs::write(t.path().join(".git/config"), "[core]\n").unwrap();
    assert_eq!(here_plan(t.path(), None, false, None), Err(HereErr::NoOrigin));
}
#[tokio::test] async fn projects_fall_back_to_the_local_file() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("shared")).unwrap();
    fs::write(t.path().join("shared/workspace.json"), r#"{"version":1,"projects":[{"id":"abcd1234","name":"hemory","members":[]}]}"#).unwrap();
    let all = projects(t.path(), None).await;
    assert_eq!(all, vec![Project { id: "abcd1234".into(), name: "hemory".into() }]);
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test -p rapp-cli ctx::`
Expected: FAIL，`here_plan` 没有定义。

- [ ] **Step 3: 实现 `here_plan`、`projects` 和 `run` 里 `Here` 的那一支**

`run` 的 `Here` 的顺序：认项目（认不出或不唯一：列出候选，退出码 1）→ 问中心服务现在记的地址 → `here_plan` → `write_center` 为真且中心服务在：`edit_doc("context", …)` 把这个项目的 `repo` 写上 → 写 `local/ctx.json` → 打印三行（项目、仓库地址、本机目录）。中心服务不在：只写本机文件，多打印一行「中心服务没连上，别的设备暂时看不到」。`PasswordInRepo` 的报错只说「仓库地址里带着口令，没有记」和 `--repo` 的用法，不带地址。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test -p rapp-cli`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add rust/cli/src/ctx.rs
git commit -m "feat(cli): rapp ctx here 把目录记成项目的上下文仓库"
```

### Task 6: `rapp ctx ls`

**Files:**
- Modify: `rust/cli/src/ctx.rs`
- Modify: `rust/cli/src/center.rs`（把 `width` 改成 `pub(crate)`）

**Interfaces:**
- Consumes: 前面各任务的全部
- Produces:

```rust
#[derive(Debug, PartialEq)]
pub enum View {
    /// 有本机目录，表读出来了。`project` 为 None 是「这个仓库还没有绑到项目上」。
    Table { project: Option<Project>, repo: String, dir: PathBuf, table: Table },
    /// 知道仓库，这台没有本机目录（或者目录不在了）。
    NotHere { project: Project, repo: String },
    /// 仓库在，但没有 CONTEXT.md。
    NoTable { project: Option<Project>, dir: PathBuf },
    /// CONTEXT.md 写错了。
    BadTable { dir: PathBuf, bad: Bad },
    /// 这个项目没有记过上下文仓库。
    Unbound { project: Project },
}
/// `word` 为 None 时从 `cwd` 往上找。`center` 是中心服务 `context` 文档里的 项目 id → 地址。
pub fn view(word: Option<&str>, cwd: &Path, all: &[Project], local: &BTreeMap<String, Here>, center: &BTreeMap<String, String>) -> Result<View, Pick>;
pub fn text(v: &View) -> String;
pub fn json(v: &View) -> Value;
```

- [ ] **Step 1: 写失败的测试**

```rust
fn world() -> (tempfile::TempDir, Vec<Project>, BTreeMap<String, Here>, BTreeMap<String, String>) {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("hemory-vault");
    fs::create_dir_all(dir.join(".git")).unwrap(); fs::create_dir_all(dir.join("notes")).unwrap(); fs::create_dir_all(dir.join("deep/er")).unwrap();
    fs::write(dir.join("CONTEXT.md"), "---\nentries:\n  - use: 代码\n    kind: git\n    where: git@h:a/hemory.git\n  - use: 工单\n    kind: mcp\n    where: https://mcp.plain.com/mcp\n    read-only: true\n  - use: 记录\n    kind: dir\n    where: notes/\n  - use: 旧稿\n    kind: dir\n    where: old/\n  - use: 需求\n    kind: mcp\n    where:\n    note: ONES\n---\n约定一\n").unwrap();
    let all = vec![Project { id: "aaaa1111".into(), name: "hemory".into() }, Project { id: "bbbb2222".into(), name: "rapp".into() }, Project { id: "cccc3333".into(), name: "空".into() }];
    let mut local = BTreeMap::new();
    local.insert("aaaa1111".into(), Here { dir: dir.display().to_string(), repo: "git@h:a/v.git".into() });
    let mut center = BTreeMap::new();
    center.insert("aaaa1111".into(), "git@h:a/v.git".into());
    center.insert("bbbb2222".into(), "git@h:a/rapp.git".into());
    (t, all, local, center)
}
#[test] fn by_name_and_from_a_subdir_are_the_same() {
    let (t, all, local, center) = world();
    let a = view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap();
    let b = view(None, &t.path().join("hemory-vault/deep/er"), &all, &local, &center).unwrap();
    assert_eq!(a, b);
    assert!(matches!(&a, View::Table { project: Some(p), table, .. } if p.name == "hemory" && table.entries.len() == 5));
}
#[test] fn known_repo_but_not_on_this_host() {
    let (_t, all, local, center) = world();
    assert_eq!(view(Some("rapp"), Path::new("/"), &all, &local, &center), Ok(View::NotHere { project: all[1].clone(), repo: "git@h:a/rapp.git".into() }));
    assert_eq!(view(Some("空"), Path::new("/"), &all, &local, &center), Ok(View::Unbound { project: all[2].clone() }));
    assert_eq!(view(Some("nope"), Path::new("/"), &all, &local, &center), Err(Pick::None));
}
#[test] fn center_off_still_works_from_the_local_copy() {
    let (_t, all, local, _) = world();
    assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &BTreeMap::new()), Ok(View::Table { repo, .. }) if repo == "git@h:a/v.git"));
}
#[test] fn local_dir_gone_is_not_here() {
    let (t, all, local, center) = world();
    fs::remove_dir_all(t.path().join("hemory-vault")).unwrap();
    assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::NotHere { .. })));
}
#[test] fn unbound_repo_with_a_table_still_prints() {
    let (t, all, _, center) = world();
    assert!(matches!(view(None, &t.path().join("hemory-vault"), &all, &BTreeMap::new(), &center), Ok(View::Table { project: None, .. })));
}
#[test] fn no_table_and_bad_table() {
    let (t, all, local, center) = world();
    let f = t.path().join("hemory-vault/CONTEXT.md");
    fs::write(&f, "---\nentries:\n  - use: a\n    kind: git\n    where: x\n    token: abc\n---\n").unwrap();
    assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::BadTable { bad, .. }) if bad.line == 6));
    fs::remove_file(&f).unwrap();
    assert!(matches!(view(Some("hemory"), Path::new("/"), &all, &local, &center), Ok(View::NoTable { .. })));
}
#[test] fn text_shape() {
    let (t, all, local, center) = world();
    let out = text(&view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap());
    let dir = t.path().join("hemory-vault");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "hemory");
    assert_eq!(lines[1], "上下文仓库  git@h:a/v.git");
    assert_eq!(lines[2], format!("本机目录    {}", dir.display()));
    assert!(out.contains(&format!("{}", dir.join("notes").display())));
    assert!(out.lines().any(|l| l.starts_with("旧稿") && l.ends_with("不在")));
    assert!(out.lines().any(|l| l.starts_with("工单") && l.ends_with("只读")));
    assert!(out.lines().any(|l| l.starts_with("需求") && l.contains("（还没填）") && l.ends_with("ONES")));
    assert!(out.ends_with("约定\n约定一\n"));
}
#[test] fn text_cuts_long_notes_at_40_lines() {
    let v = View::Table { project: None, repo: "r".into(), dir: "/d".into(), table: Table { entries: vec![], notes: (1..=45).map(|i| format!("第 {i} 行\n")).collect() } };
    let out = text(&v);
    assert!(out.contains("第 40 行\n") && !out.contains("第 41 行"));
    assert!(out.ends_with("还有 5 行，见 CONTEXT.md\n"));
    assert!(out.starts_with("这个仓库还没有绑到项目上\n"));
}
#[test] fn not_here_says_the_next_step() {
    let out = text(&View::NotHere { project: Project { id: "bbbb2222".into(), name: "rapp".into() }, repo: "git@h:a/rapp.git".into() });
    assert!(out.contains("git@h:a/rapp.git"));
    assert!(out.contains("rapp ctx here rapp"));
}
#[test] fn json_shape() {
    let (t, all, local, center) = world();
    let j = json(&view(Some("hemory"), Path::new("/"), &all, &local, &center).unwrap());
    assert_eq!(j["project"], json!({"id":"aaaa1111","name":"hemory"}));
    assert_eq!(j["repo"], "git@h:a/v.git");
    assert_eq!(j["entries"][1], json!({"use":"工单","kind":"mcp","where":"https://mcp.plain.com/mcp","read-only":true,"note":""}));
    assert_eq!(j["entries"][2]["path"], t.path().join("hemory-vault/notes").display().to_string());
    assert_eq!(j["entries"][2]["exists"], true);
    assert_eq!(j["entries"][3]["exists"], false);
    assert_eq!(j["notes"], "约定一\n");
    let n = json(&View::NotHere { project: all[1].clone(), repo: "git@h:a/rapp.git".into() });
    assert_eq!((n["error"].as_str(), n["repo"].as_str()), (Some("not_here"), Some("git@h:a/rapp.git")));
}
```

- [ ] **Step 2: 运行，确认失败**

Run: `cargo test -p rapp-cli ctx::`
Expected: FAIL，`view` 没有定义。

- [ ] **Step 3: 实现 `view`、`text`、`json` 和 `run` 里 `Ls` 的那一支**

- 仓库地址：中心服务有就用中心服务的，没有就用 `local/ctx.json` 里的副本。
- 「当前目录属于哪个项目」：把 `repo_root(cwd)` 和 `local` 里每个 `dir` 都解开符号链接后比较。
- `View::Table` 里的 `dir`：项目绑了本机目录时，用 `local/ctx.json` 里记的那个写法，不用解开链接后的写法。这样带项目名和从子目录进来的结果一样。
- 列对齐用 `center::width`。每行末尾的附注按这个顺序，用两个空格隔开：备注、「只读」、「不在」。`where` 是空的显示成「（还没填）」。
- 正文是空的就不打印「约定」这一段。
- `run` 的 `Ls`：`Table` 退出码 0；`NotHere` 退出码 8；其余 1。带 `--json` 时照 `out.rs` 的习惯，成功是 `{"ok":true,…}`，失败是 `{"ok":false,"error":…,"message":…}`，`NotHere` 另带 `project` 和 `repo`。
- `--all`：对 `center` 和 `local` 里出现过的每个项目 id 各做一次 `view`，中间空一行；带 `--json` 时是 `{"ok":true,"projects":[…]}`。id 在项目表里找不到的（项目删了），跳过，最后说一句「有 N 条记录的项目已经不在了」。只要有一个 `Table` 退出码就是 0。

`--all` 加一条测试：`local` 里多一个项目表里没有的 id，结果里没有它，末尾有那句话。

- [ ] **Step 4: 运行，确认通过**

Run: `cargo test -p rapp-cli && cargo clippy --workspace -- -D warnings`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add rust/cli/src/ctx.rs rust/cli/src/center.rs
git commit -m "feat(cli): rapp ctx ls 打印项目的入口表，没有本机目录时说下一步"
```

### Task 7: 说明文字、真机走一遍、合并

**Files:**
- Modify: `rust/net/src/datadir/README.md`（`local/` 那一段加一句：`local/ctx.json` 记各项目的上下文仓库在这台的哪个目录）
- Modify: `tasks/todo.md`

- [ ] **Step 1: 改数据目录的说明**

仓库里这份说明如果还有别的副本（搜 `local/id-changed.json`），一起改。

- [ ] **Step 2: 全量检查**

Run: `cargo test --workspace --no-fail-fast && cargo clippy --workspace -- -D warnings`
Expected: PASS。

- [ ] **Step 3: 在这台 Mac 上走 §9 的第 1、2、5、6 条**

用一个临时的 git 仓库和一个测试项目，不用 hemory 的真仓库。第 6 条再加一种：`origin` 带口令时 `here` 被拒，`local/ctx.json` 里搜不到那个口令。把每条的命令和输出贴进合并说明。

- [ ] **Step 4: 在 `tasks/todo.md` 留言**

写 3 件：§9 的第 3、4、7 条要第二台设备，等用户做；Windows 的集成会话留意 `rapp ctx` 在 Windows 上的路径（`C:\` 开头的绝对路径、`.git` 的找法）；预设里核对不上、留空的地址有哪些。

- [ ] **Step 5: 合并**

```bash
git merge main            # 在 feat/project-context 上，解决 args.rs / main.rs 的冲突
cargo test --workspace --no-fail-fast
cd /Users/bruce/git/rapp && git merge --no-ff feat/project-context -m "merge: 项目能记下上下文在哪，新主机用 rapp ctx 一条命令找到（feat/project-context）"
```

不推送，不改版本号。发版说明由发版 session 写；合并说明里给它一段可用的文字，按 CLAUDE.md 的写法，例如：

```
项目能记下「上下文在哪」了，新主机一条命令就找到
- 在项目的仓库里放一份 CONTEXT.md，写清代码、issues、wiki、工单各在哪
- `rapp ctx ls <项目>` 在任何一台设备上打印这张表
- 新设备上还没有仓库时，它会告诉你仓库地址和下一步
- 表里只放地址，放不进密钥
```
