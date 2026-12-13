# 项目画布第 2 段 A：Rust（入口表、推导、命令、取文件的通道）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 第 2 段里所有 Rust 的部分：入口表认 `class` 和 `api`；新 crate `rapp-canvas` 把源文件、模板和记录推导成场景、比出改动包、改容器的位置、导出；`rapp canvas` 的 7 条命令；`rapp gather add --session`；应用向有仓库的设备取画布文件的通道；hub 给应用在本地推导用的两条命令。

**Architecture:** 入口表的解析和本机记录（`ctx.json`）挪进小 crate `rapp-ctx`，命令和 rapp-service 共用。`rapp-canvas` 只依赖 serde、serde_json、yaml-rust2、sha2，不碰网络和配置，所以能链进 hub、hub-ffi、android-ffi：命令直接调它；应用经 hub 的 `canvas_derive`/`canvas_diff` 调它（D27）。画布目录里的文件打成一个 `Bundle`（源文件、模板、Mermaid 文本），本机用 IPC 取、别的设备用新的 `Op` 取，都带摘要，没变只回一句（D30）。

**Tech Stack:** Rust（serde、serde_json、yaml-rust2、sha2、tokio），现有的 `rapp-net` `Op`/`line`、rapp-service 的 `peer.rs`/`ipc.rs`/`forward::admit`、hub 的 `Hub::request`、命令的 `Out`。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md`（§4–§12、§15 第 2 段、§16、§17、§18 的 U17–U21 和 D27–D35）；schema 目录 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/`（`canvas.schema.json`、`template.schema.json`、`patch.schema.json`、`templates/*.yaml`、`examples/*`）；上下文规格 `docs/superpowers/specs/2026-12-08-rapp-project-context-design.md`。代码调研：`.superpowers/canvas-p2-research.md`（行号在 main f97779bd 上读的，动手前核对自己用到的那几处）。

本计划只做 D35 的 A 份：不改 `gui/`，不改 `gui/pages/`。应用一侧（取记录、收 `gather.added`、加 `live`、1 秒合并、拦 `rapp-do:`）在计划 B、C。

## Global Constraints

- 每种文档有版本号 `v`。读的一方遇到不认识的键，原样保留。（§4 规矩 1）
- 数据、摆放、样子分开。记录只有数据；节点的 `x`、`y`、`width`、`height` 只管摆放；`rapp.style` 只管样子。（§4 规矩 2）
- 引用只用编号：卡片指向记录的 `id`，栏和卡片指向容器的 `id`，关系指向两件事的 `key`。（§4 规矩 4）
- 词表开放，结构固定。种类词、关系词、`fields` 里的键随便加；角色 4 种、颜色 4 档、结构 5 种不开放。（§4 规矩 5）
- 卡片不写进源文件。源文件只在人改了容器时才变。rapp 不改它不认识的键，保存时原样写回。（§7.1）
- 容器的位置和大小只由人改变。数据变化不移动容器。（§7.2、§9）
- 稳定：同样的数据得到同样的位置；新卡片追加在末尾，不推动已有的卡片；时间轴上的卡片按 `at` 插入。晚到的记录按 `at` 插到它该在的位置，不重排别的卡片。（§9）
- 一个容器最多显示 200 张卡片，更早的折叠成一张「+N」。（§9）
- `unit` 是 `key` 时，一件事只显示最新的一条；最新的一条带 `gone` 时不显示。（§9）
- 颜色用预设色，`ok` 是 `4`，`warn` 是 `3`，`bad` 是 `1`，`idle` 不写颜色。坐标是整数，相对画布原点。（§7.3）
- 节点编号：栏 `<容器>/x/<取值>` 或 `<容器>/y/<取值>`；`unit` 是 `record` 的卡片 `<容器>/r/<记录的 id>`；`unit` 是 `key` 的卡片 `<容器>/k/<key>`；推导的边 `<容器>/l/<关系记录的 id>`。（§7.3）
- `live` 不来自记录，也不进项目数据服务。`rapp canvas show` 和导出里不带 `live`。推导只看记录。（§9、§10.1、D24）
- `place`：只对容器有效。应用把新的位置和大小写回源文件，git diff 只有这个容器的 4 个数。（§10）
- 入口表：每一行多一个可选的键 `class`，取值固定 7 个（`code`、`issues`、`tickets`、`wiki`、`notes`、`canvas`、`other`）；`kind` 在 `dir`、`git`、`mcp` 之外加一种 `api`，`where` 写接口地址。入口表仍然不放口令和令牌。画布目录登记成一行：`class: canvas`、`kind: dir`、`where: canvas/`。同一个仓库最多 1 行。已有的 `CONTEXT.md` 不受影响。（§7.4）
- 推导写在 Rust 里，命令和应用用同一份（§9）；只在 Rust 里做一份（新 crate `rapp-canvas`），每台设备都在本地推导（D27）。模板的 YAML 用 `yaml-rust2` 解析，不手写解析器（D29）。
- 手机向有仓库的设备要画布目录里的文件（源文件、模板、文本图），带上次的摘要，没变只回一句（D27、D30）；取汇报里的文件只许取项目目录里的（D31）。
- `rapp ctx here` 把本机设备 id 记进中心服务 `context` 文档里这个项目的 `devices`（只记 id，不记路径）；旧版只读 `repo`（D28）。
- `rapp canvas new` 顺手在入口表里登记画布目录（没有时才加）（D32）。
- rapp 的程序不自动推任何记录。（§6.2）
- 第 2 段的导出：`board` → Mermaid `kanban`；`lanes`、`incident` → Mermaid `timeline`；容器 → Markdown 表、CSV。（§12）
- 机器的规矩：重的命令（`cargo test`、`cargo clippy`、交叉编译）一律 `nice -n 19`，同一时间只跑一个；不动这台 Mac 上已装、正在用的 rapp-service 和中心服务（冒烟用临时目录起临时的）；不改版本号（`gui/pubspec.yaml`、`rust/Cargo.toml` 的 workspace version）、不打 tag、不推送；`Cargo.lock` 只允许多出新包（`rapp-ctx`、`rapp-canvas`、`yaml-rust2` 和它的依赖）。
- 命令给人看的字照 CLAUDE.md「写给用户看的文字」：中文、短句、不用行话。日志只记条数和操作名，不记路径、标题和记录内容。

## 计划里替规格做的决定（实现照此，合并时报给用户）

- A1：入口表和本机记录挪进新 crate `rapp-ctx`（`rust/ctx`），不放进 `rapp-canvas`：它们讲项目，不讲画布，而且要 `rapp-net` 的数据根和私有写法；`rapp-canvas` 保持零 I/O 配置，链进手机不多带东西。
- A2：6 个起步模板用 `include_str!` 直接从 schema 目录的 `templates/` 编进 `rapp-canvas`，不拷一份：只有一个出处，`validate.py` 继续校验它们。
- A3：画布目录的 `templates/<id>.yaml` 和内置模板同 `id` 时用画布目录的。它写坏了，这个容器报错，**不退回内置的**。
- A4：容器的 `params` 和模板深合并：对象按键递归合并，数组和标量整个换掉。例：`board` 的 `limits: {cards: 200, per: {doing: 5}}` 加 `params: {limits: {per: {doing: 3}}}` 得 `{cards: 200, per: {doing: 3}}`。
- A5：`source.file` 的容器 `template` 写保留名 `mermaid`（schema 要求容器都有 `template`）；推导不为它找模板文件。
- A6：`source.file` 的路径相对仓库根；`template` 里带 `/` 或以 `.yaml` 结尾的，是相对画布目录的路径；其余是模板的 `id`。
- A7：模板有 `edges` 键时（起步模板里只有 `board`），第 2 段就把同一容器里两张卡片之间的关系画成边（`examples/progress.scene.canvas` 有这条边）；按关系摆位置的 `connected` 结构仍是第 3 段。
- A8：推导不写 `style.fresh`（第 3 段）。
- A9：卡片的 `data` 除了标题、副标题、角标、数值、单位，还带 `at`（有 `until` 时也带），有分类轴时还带 `lane: {x?, y?}`（卡片落在哪一栏：每条分类轴一个键，值是栏头的 `value`），导出只读场景就够（§13「读 `rapp canvas show` 输出的场景」）。
- A10：§7.3 表里没有的两种节点：文本图 `<容器>/d`（`role: diagram`，`data` 有 `format`、`source`、`path`，有修改时间时还有 `modified`）；「+N」`<容器>/more`（`role: card`，`record: ""`，`data: {"title":"+N","more":N}`），放在容器标题栏右上角，不压卡片。
- A11（审计划时改过：没有时间窗的容器，时间轴的终点取卡片里最晚的时间，不取「现在」，所以数据不变时位置不随日子变）：摆放的算法见 Task 8（常数、时间轴的范围、栏和格、排序位、时间轴上的错行）。要点：卡片的坐标只由它自己的记录、它所在的栏或格、容器的轴范围决定，和别的卡片无关；排序轴上按名次排，晚到的记录只让后面的卡片各下移一位、次序不变。
- A12：分类值按规范化的字符串比：字符串原样，数按最短写法（`3.0` 写成 `3`），布尔写 `true`/`false`。所以 `3` 和 `"3"` 进同一栏。缺这个字段的进值为 `""`、名字「（无）」的栏，排最后；`values` 没列出的值按首次出现（最早的 `at`，再按值）排在列出的后面。
- A13：栏头「数量 / 上限」，数量**大于**上限时 `style.tone` 是 `bad`、`color` 是 `"1"`。
- A14：容器 `last` 里的 `m` 是 30 天（看项目用不到分钟）；`h`、`d`、`w` 是时、天、7 天。`rapp gather ls --last` 的 `m` 仍是分钟（第 1 段 P5），两处不同，写进命令说明。
- A15：场景的 `rapp.seq` 是给进来的记录里最大的 `seq`（应用拉到哪了），不是只看用到的。
- A16：一个容器的模板或文本图出了问题，推导不失败：这个容器照画，`rapp.data.error` 写一句原因，里面没有卡片；`check` 把它当错误报。
- A17：源文件里带 `role` 为 `lane`、`card`、`diagram` 的节点（有人把场景存成了源文件），推导丢掉它们，`check` 报错。
- A18：取文件的通道 4 个操作（Task 13）；摘要是 `Bundle` 的规范 JSON 的 sha256；每个文件最多 256 KiB，一次回复最多 1 MiB，`project_file` 一个文件最多 768 KiB。
- A19：Markdown 和 CSV 任何卡片容器都能导；`mermaid-kanban`、`mermaid-timeline` 要模板的 `export` 列了、轴也对得上（看板要横轴分类，时间线要横轴是时间）。别的格式（`mermaid-quadrant`、`vega-lite`…）说「这种格式第 2 段还不能导出」。
- A20：`--session` 写 `<设备>/<终端>` 或只写 `<终端>`（本机）；设备认 id 或这台知道的名字。它只决定 `ref.session`；`by.who`、`by.name` 仍按调用者自己的终端（`RAPP_TERM`）算。
- A21：`rapp canvas show` 连不上本机服务时仍输出场景（没有卡片），stderr 说明，退出码 3；仓库没绑到项目时输出场景（没有卡片），stderr 提示 `rapp ctx here <项目>`，退出码 0。
- A22：`rapp canvas add` 的新容器 960×320，放在所有节点的下面 40 处，`x` 取已有节点里最小的（没有节点就是 0, 0）；编号取没用过的最小的 `c<n>`。
- A23：`add` 和 `set` 改源文件时，只换或只插那一个节点的文字，节点写成一行紧凑 JSON；不整份重写。原因：workspace 的 serde_json 没开 `preserve_order`，整份重写会把所有键排成字母序；为它开 `preserve_order` 会改变别的 crate 的输出顺序。
- A24：时间都按 UTC 取整：一天从 00:00 起，一周从星期一起，一月从 1 号起，一季从 1、4、7、10 月 1 号起。
- A25：`show -o` 合格的证据有两份：Rust 里按 `canvas.schema.json` 写的检查（`check` 也用它），和门禁里用 uv 跑真正的 JSON Schema 校验器核一遍样例场景。
- A26：`rapp ctx ls` 的「类型」一格写 `<kind>`，有 `class` 时写 `<kind> · <class>`；`--json` 只在有 `class` 时多一个 `class` 键。
- A27：`rapp ctx here` 只要连得上中心服务、知道本机设备 id，就写一次 `context`：加上本机 id（已有不重复），仓库地址只在原来该写时才写。本机还没有设备 id（服务没跑过）时只写地址，照旧。
- A28：`rapp canvas new` 会建出画布文件所在的目录；仓库没有 `CONTEXT.md` 时只写画布文件，并说「没有 CONTEXT.md，画布目录没登记：先 rapp ctx init」。

## Review Focus

1. 人手改过格式的源文件（一行一个对象、文本节点里写着 `"x": 5`、`rapp.data` 里有自己的 `x`、中文标签、CRLF 换行）上拖一个容器：只改这个容器的 4 个数，别的字节一个不动。→ Task 4 `place_touches_only_the_frame_numbers`。
2. 晚到的记录，`at` 比已有的都早或夹在中间：时间轴上已有卡片的坐标一个不变；排序轴上已有卡片的相对次序不变。→ Task 8 `late_record_moves_nothing_on_time_axis`、`late_record_keeps_order_on_order_axis`。
3. 分类字段类型混着来（`3` 和 `"3"`、缺这个字段、`values` 里没列的值）：同值同栏；缺的进「（无）」排最后；没列的按首次出现追加。→ Task 7 `category_values_compare_canonically`。
4. 取文件的路径逃出项目目录（`../`、绝对路径、`~`、仓库里指向外面的符号链接）：拒绝，回 `outside`。→ Task 6 `inside_refuses_escapes`、Task 13 `project_file_refuses_escapes`。
5. 画布目录里的模板和内置模板同名，但写坏了：这个容器报错、别的容器照常，`check` 写出文件和行号，不悄悄退回内置的。→ Task 5 `broken_override_is_an_error_not_the_builtin`。

---
### Task 1: `rapp-ctx` crate：入口表加 `class` 和 `api`，本机记录挪进来

**Files:**
- Create: `rust/ctx/Cargo.toml`（包名 `rapp-ctx`，lib 名 `rapp_ctx`；依赖 `serde_json`、`anyhow`、`rapp-net`；dev `tempfile`）、`rust/ctx/src/lib.rs`、`rust/ctx/src/table.rs`（由 `rust/cli/src/ctx_table.rs` 整个搬来，测试一起搬）、`rust/ctx/src/local.rs`
- Modify: `rust/Cargo.toml`（`members` 加 `"ctx"`；`[workspace.dependencies]` 加 `rapp-ctx = { path = "ctx" }`）、`rust/cli/Cargo.toml`（加 `rapp-ctx.workspace = true`）、`rust/cli/src/ctx_table.rs`（只剩 `pub use rapp_ctx::table::*;`）、`rust/cli/src/ctx_store.rs`（`Here`、`local_file`、`load_local`、`save_local` 和它们的 2 个测试搬走，这里 `pub use rapp_ctx::local::{load_local, save_local, Here};`）、`rust/cli/src/ctx.rs`（`ls` 的文字和 `--json`；`Kind::Api` 的分支）
- Modify: `docs/superpowers/specs/2026-12-08-rapp-project-context-design.md`：§3 键表（87–91 行）加一行 `class`、`kind` 一行改成「`dir`、`git`、`mcp`、`api` 四选一；`api`：接口地址」；第 94 行改成「只认这 6 个键（`class` 可选，取值见画布规格 §7.4）……同一个仓库最多 1 行 `class: canvas`」；§6.3 第 155 行「每项 5 个键」改成「每项 5 个键，有 `class` 时多一个 `class`」

**Interfaces:**
- Produces（`rapp_ctx::table`，原 `ctx_table` 的全部公开项不变，另加）：
  - `pub enum Kind { Dir, Git, Mcp, Api }`
  - `pub enum Class { Code, Issues, Tickets, Wiki, Notes, Canvas, Other }`，`pub fn class_word(c: Class) -> &'static str`，`pub fn class_of(s: &str) -> Option<Class>`
  - `Entry` 加字段 `pub class: Option<Class>`
  - `pub fn kind_word(k: Kind) -> &'static str`（由 `pub(crate)` 改成 `pub`）
  - `pub fn add_canvas_row(text: &str, where_: &str) -> Result<Option<String>, Bad>`：表里已有 `class: canvas` 的行回 `Ok(None)`；否则在收尾的 `---` 前插 4 行（`  - use: 画布` / `    class: canvas` / `    kind: dir` / `    where: <where_>`），别的字节不动；表本身不合格回它的 `Bad`
- Produces（`rapp_ctx::local`）：`pub struct Here { pub dir: String, pub repo: String }`、`pub fn local_file(root: &Path) -> PathBuf`、`pub fn load_local(root: &Path) -> BTreeMap<String, Here>`、`pub fn save_local(root: &Path, all: &BTreeMap<String, Here>) -> anyhow::Result<()>`（照搬）
- Produces（`rapp_ctx`）：`pub fn canvas_dir(repo: &Path) -> Result<Option<String>, table::Bad>`：读 `<repo>/CONTEXT.md`，回 `class: canvas` 那一行的 `where`（去掉开头的 `./`，保证以 `/` 结尾）；没有文件或没有这一行回 `Ok(None)`

- [ ] **Step 1: 写测试**（`rust/ctx/src/table.rs`，搬来的测试原样保留，改 2 处报错字）：
  - `class_and_api_are_read`：一行 `class: canvas`、`kind: dir`、`where: canvas/` → `entries[0].class == Some(Class::Canvas)`；一行 `kind: api`、`where: https://ones.example/api` → `kind == Kind::Api`、`class == None`。
  - `bad_class_names_the_line`：`class: board` → `Err(Bad { line: <这一行>, why: "class 只能是 code、issues、tickets、wiki、notes、canvas、other" })`。
  - `two_canvas_rows_refused`：两行都是 `class: canvas` → `Err`，`line` 是第二行的 `class` 那一行，`why == "class: canvas 只能有一行"`。
  - `refusals_name_the_line` 里两条报错字改成 `"kind 只能是 dir、git、mcp、api"`、`"不认识的键，只认 use、kind、where、read-only、note、class"`；`kind: web` 仍被拒。
  - `old_tables_still_parse`：现有的 `GOOD` 原样能解析，每行 `class == None`。
  - `api_with_a_password_is_refused`：`kind: api`、`where: https://u:p@h/api` 被拒（同 `mcp` 的规矩）。
  - `add_canvas_row_inserts_before_the_close`：对 `GOOD` 调 `add_canvas_row(GOOD, "canvas/")` → `Some(t)`，`parse(&t)` 多一行 `use == "画布"`、`class == Some(Canvas)`、`kind == Dir`、`where_ == "canvas/"`；`t` 在收尾 `---` 之后的部分和 `GOOD` 的逐字节相同；再调一次回 `Ok(None)`。
- [ ] **Step 2: 写测试**（`rust/ctx/src/lib.rs`，tempdir）：`canvas_dir_reads_the_row`：有 `where: ./canvas` 的表回 `Some("canvas/")`；没有 `CONTEXT.md` 回 `Ok(None)`；表写错回 `Err`。`rust/ctx/src/local.rs`：搬来的 `local_round_trips_and_survives_garbage`、`load_skips_bad_entries`。
- [ ] **Step 3: 写测试**（`rust/cli/src/ctx.rs` 现有 `ls` 的测试旁）：`ls_text_shows_class`：一行 `class: canvas` 的表，文字里这一行的类型是 `dir · canvas`；`ls_json_has_class_only_when_set`：有 `class` 的那项 `"class": "canvas"`，没有的那项没有 `class` 键。
- [ ] **Step 4:** `cd rust && nice -n 19 cargo test -p rapp-ctx -p rapp-cli ctx`，预期失败（新 crate 还没有、新键不认）。
- [ ] **Step 5:** 实现：搬代码；`Draft` 加 `class`；`match k` 加 `"class"`；`parse` 末尾数 `class: canvas` 的行；`kind_word` 加 `api`；`ctx.rs` 里 `Kind` 的 `match` 都过一遍（`Api` 不查金库钥匙、不算本机路径）。
- [ ] **Step 6:** `nice -n 19 cargo test -p rapp-ctx -p rapp-cli` 全过；`nice -n 19 cargo clippy -p rapp-ctx -p rapp-cli --all-targets -- -D warnings` 无告警。
- [ ] **Step 7:** 提交 `feat(ctx): 入口表认 class 和 api，挪进 rapp-ctx`（连同上下文规格的改动）。

### Task 2: `rapp ctx here` 把本机设备 id 记进 `context`（D28）

**Files:**
- Modify: `rust/cli/src/ctx.rs`（`change_context`、`write_center`、`here`）、`rust/cli/src/lock.rs`（`device_id` 挪成共用）、`rust/cli/src/ctx_store.rs`（放共用的 `own_device_id`）
- Modify: `docs/superpowers/specs/2026-12-08-rapp-project-context-design.md` §5：`context` 文档的内容改成 `{"v":1,"projects":{"<项目 id>":{"repo":"<仓库地址>","devices":["<设备 id>",…]}}}`，加一句「`devices` 是有这个项目本机目录的设备，`rapp ctx here` 加上本机的 id，只记 id 不记路径（画布规格 D28）；旧版只读 `repo`，多出的键不影响它」

**Interfaces:**
- Consumes: Task 1 的 `rapp_ctx`。
- Produces:
  - `pub fn own_device_id(local: &Path) -> Option<String>`（`ctx_store.rs`；即现在 `lock.rs` 的 `device_id`，`lock.rs` 改用它）
  - `pub fn change_context(doc: Value, id: &str, repo: Option<&str>, device: Option<&str>, replace: bool) -> Result<Value, String>`：`repo` 为 `Some` 时照旧（不同且没 `replace` 回 `Err(原地址)`）；`device` 为 `Some` 时加进 `projects[id].devices`（不是数组就当空数组，已有就不重复，别的元素原样）；别的项目和不认识的键不动
  - `pub(crate) async fn write_center(url: &str, id: &str, repo: Option<&str>, device: Option<&str>, replace: bool, now: u64) -> Result<(), CenterErr>`
  - `pub fn context_devices(data: &Value) -> BTreeMap<String, Vec<String>>`（给测试和以后用；只收字符串元素）

- [ ] **Step 1: 写测试**（`ctx.rs` 的测试里）：
  - `change_context_adds_this_device_once`：`{"v":1,"projects":{"p":{"repo":"git@h:a/a.git","x":1},"q":{"repo":"r"}}}` 用 `(id "p", repo None, device Some("250068177"))` 改两次 → `p.devices == ["250068177"]`、`p.repo` 和 `p.x` 不变、`q` 不变；`devices` 原来是 `"bad"` 时变成 `["250068177"]`；原来是 `["462920235"]` 时变成 `["462920235","250068177"]`。
  - `change_context_repo_rules_unchanged`：现有 `change_context_sets_only_this_project` 等改成新签名（`Some(repo)`、`None`）后照过。
  - `context_from_tolerates_devices`：`{"projects":{"a":{"repo":"git@h:a/a.git","devices":["1"]}}}` → `context_from` 仍给 `a` 的地址；`context_devices` 给 `{"a":["1"]}`。
  - `own_device_id_comes_from_service_json`（就是 `lock.rs` 现有的 `device_id_comes_from_service_json` 挪过来）。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-cli ctx` 失败。
- [ ] **Step 3:** 实现。`here`：中心服务连得上、`own_device_id(&rapp_net::config::local(&root))` 有值，或 `plan.write_center` 为真时，调一次 `write_center(url, id, plan.write_center.then_some(&plan.repo), device, replace, now)`（A27）。`here` 的输出和 `--json` 不变。
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-cli` 全过，clippy 无告警。
- [ ] **Step 5:** 提交 `feat(ctx): here 把本机设备记进 context 的 devices`。

### Task 3: `rapp-canvas` crate：画布文档的模型和 schema 检查

**Files:**
- Create: `rust/canvas/Cargo.toml`（包名 `rapp-canvas`，lib 名 `rapp_canvas`；依赖 `serde`（derive）、`serde_json`；Task 5 加 `yaml-rust2`，Task 6 加 `sha2`）、`rust/canvas/src/lib.rs`、`rust/canvas/src/doc.rs`、`rust/canvas/src/schema.rs`
- Modify: `rust/Cargo.toml`（`members` 加 `"canvas"`；`[workspace.dependencies]` 加 `rapp-canvas = { path = "canvas" }`）

**Interfaces:**
- Produces（`rapp_canvas::doc`，在 `lib.rs` 里 `pub use`）：
  - `pub type Rec = serde_json::Map<String, Value>`
  - `pub struct Canvas { pub nodes: Vec<Node>, pub edges: Vec<Edge>, pub rest: Map<String, Value> }`（`rest` 收顶层别的键，含 `rapp`）
  - `pub struct Node { pub id: String, pub kind: String /* JSON 里的 "type" */, pub x: i64, pub y: i64, pub width: i64, pub height: i64, pub rest: Map<String, Value> }`
  - `pub struct Edge { pub id: String, pub from_node: String, pub to_node: String, pub rest: Map<String, Value> }`（JSON 里 `fromNode`、`toNode`）
  - 三者都 `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]`，`rest` 用 `#[serde(flatten)]`
  - `impl Canvas { pub fn parse(text: &str) -> Result<Canvas, String>; pub fn to_value(&self) -> Value; pub fn node(&self, id: &str) -> Option<&Node>; pub fn kind(&self) -> Option<&str> /* rapp.kind */ }`
  - `impl Node { pub fn ext(&self) -> Option<&Map<String, Value>> /* rapp */; pub fn role(&self) -> Option<&str> }`
  - `pub struct Frame { pub id: String, pub label: String, pub x: i64, pub y: i64, pub width: i64, pub height: i64, pub template: String, pub source: Source, pub params: Map<String, Value>, pub rules: Option<String>, pub skill: Option<String> }`
  - `pub enum Source { Gather(Filter), File(String) }`
  - `pub struct Filter { pub layers: Vec<String>, pub class: Vec<String>, pub kind: Vec<String>, pub key: Option<String>, pub where_: BTreeMap<String, Vec<Value>>, pub last: Option<u64> /* 秒 */, pub from: Option<u64>, pub to: Option<u64> }`
  - `pub fn frame_of(node: &Node) -> Result<Option<Frame>, String>`：不是容器回 `Ok(None)`；是容器但 `rapp` 不合格回 `Err(原因)`
  - `pub fn parse_last(s: &str) -> Option<u64>`：`^[0-9]+[hdwm]$`，`h` 3600、`d` 86400、`w` 604800、`m` 2592000（A14）
- Produces（`rapp_canvas::schema`）：
  - `pub fn check_canvas(v: &Value) -> Vec<String>`：按 `canvas.schema.json` 逐条查，每条问题一句中文，带节点或边的 `id`（如「节点 c2：rules 超过 300 个字」「边 e1：toNode 指向不存在的节点」）；没有问题回空。除了 schema 本身，另查：节点 `id` 不重复、边两端的节点都在、`lane`/`card`/`diagram` 的 `rapp.frame` 指向在场的容器
  - `pub fn check_patch(v: &Value) -> Vec<String>`：按 `patch.schema.json`

- [ ] **Step 1: 写测试**（`doc.rs` 和 `schema.rs`，样例用 `include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/…")`）：
  - `examples_pass`：`check_canvas` 对 `progress.canvas`、`progress.scene.canvas` 都回空；`check_patch` 对 `patch.json` 回空。
  - `round_trip_keeps_unknown_keys`：`progress.scene.canvas` 先 `parse` 再 `to_value`，和原文 `serde_json::from_str` 的 `Value` 相等；节点上加一个 `"x-foo": {"a": 1}`、卡片 `rapp` 里加 `"live": {"state": "working", "name": "n"}`，往返后都还在、值不变。
  - `refusals`：各回至少一条、且含所说的 `id`：`x` 是 `1.5`；`width` 是 `-1`；`color` 是 `"7"`；`type: "text"` 没有 `text`；容器没有 `template`；容器 `source` 同时有 `gather` 和 `file`；`last` 是 `"30x"`；`rules` 301 个字（300 个字的不报）；卡片的 `rapp.frame` 指向不存在的容器；两个节点同 `id`；边的 `toNode` 不存在；`rapp.v` 是 2。
  - `frame_of_reads_the_example`：`progress.canvas` 的 `c2` → `template == "board"`、`Source::Gather` 的 `layers == ["project"]`、`class == ["issues"]`、`kind == ["item"]`、`params` 是 `{"limits":{"per":{"doing":3}}}`、`skill == Some("gather-issues")`；`c1` 的 `last == Some(2592000)`；`t1` 回 `Ok(None)`。
  - `parse_last_units`：`30d` → 2592000，`2w` → 1209600，`1m` → 2592000，`8h` → 28800，`7`、`d`、`3x` → None。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-canvas` 失败。
- [ ] **Step 3:** 实现。`check_canvas` 直接对 `Value` 查（不先反序列化），所以坏文件也能列出所有问题。
- [ ] **Step 4:** 测试通过；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 画布文档的模型和检查`。

### Task 4: `rapp-canvas`：只改文字的写回（place、加节点、换节点）

**Files:**
- Create: `rust/canvas/src/edit.rs`

**Interfaces:**
- Produces（`rapp_canvas::edit`）：
  - `pub enum EditErr { BadJson(String), NotFound, NotFrame, NotInteger(&'static str), BadSize }`
  - `pub fn place(text: &str, frame: &str, x: i64, y: i64, width: i64, height: i64) -> Result<String, EditErr>`：`width` 或 `height` 小于 0 回 `BadSize`
  - `pub fn add_node(text: &str, node: &Value) -> Result<String, EditErr>`：在 `nodes` 数组末尾插一个节点（一行紧凑 JSON），别的字节不动
  - `pub fn replace_node(text: &str, id: &str, node: &Value) -> Result<String, EditErr>`：把这个节点的那段文字换成一行紧凑 JSON，别的字节不动（A23）

place 的算法（测试只定结果，不定做法）：

```
1. 扫一遍文字，认出 JSON 的记号（字符串按转义规则读到结尾引号，数字、true/false/null、{ } [ ] : ,），每个记号记下字节范围。
2. 顶层对象里找键 "nodes" 的数组；数组里每个元素（对象）记下：它的字节范围，和它第一层的每个键对应的值的字节范围。
   只看第一层：rapp.data.x、文本里的 "x": 5 都不是第一层的键。
3. 找第一层 "id" 的值（解码后）等于 frame 的那个元素；找不到 → NotFound。
4. 把这个元素的那段文字用 serde_json 解析；rapp.role 不是 "frame" → NotFrame。
5. x、y、width、height 四个键的值必须是数字记号，否则 NotInteger(键名)。
6. 从后往前把这 4 段换成新整数的十进制文字。
7. 结果整份再解析一次，和原文解析出的 Value 比：只差这个节点的 4 个数；否则 BadJson（防御，正常走不到）。
```

add_node：`nodes` 是空数组 `[]` 时整段换成 `[\n    <节点>\n  ]`；否则在最后一个元素的结尾后插 `,\n    <节点>`（缩进照最后一个元素所在行开头的空白）。replace_node：同 place 的第 2、3 步找到元素，换掉它的字节范围。

- [ ] **Step 1: 写测试**（`edit.rs`）：
  - `place_touches_only_the_frame_numbers`：输入是一段手写的源文件文字，要有：CRLF 换行；`c1` 一行写完（`{"id":"c1","type":"group","x":0,"y":0,"width":960,"height":300,"label":"谁在何时交付","rapp":{…,"data":{"x":{"axis":"time"}}}}`）；`c2` 分多行、键的顺序是 `rapp` 在 `x` 前面；一个文本节点 `"text": "坐标写成 \"x\": 5"`。`place(t, "c2", 40, 360, 1000, 330)` 的结果，等于把输入里 `c2` 那 4 个数的原文各换成 `40`、`360`、`1000`、`330` 的字符串（测试里用 4 次带位置的替换构造期望值，再 `assert_eq!` 整段文字）。
  - `place_refusals`：`"t1"`（文本节点）→ `NotFrame`；`"c9"` → `NotFound`；`c2` 的 `x` 写成 `"0"` → `NotInteger("x")`；`width -1` → `BadSize`；不是 JSON → `BadJson`。
  - `place_on_the_example`：`examples/progress.canvas` 上 `place("c1", 0, 0, 1200, 300)`，结果和原文只有 `"width": 960` 那一处变成 `"width": 1200`（按行比：恰好一行不同）。
  - `add_node_appends`：对 `examples/progress.canvas` 加 `{"id":"c3",…}`，结果解析后 `nodes` 多一个、在最后，原有 3 个节点的文字在结果里逐字节都还在；对 `{"nodes":[],"edges":[]}` 加一个也对。
  - `replace_node_rewrites_one`：换 `c2` 后只有 `c2` 那段文字变了（结果里 `c1`、`t1` 的原文都在），解析出的 `c2` 等于给的值。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-canvas edit` 失败。
- [ ] **Step 3:** 实现上面的算法。
- [ ] **Step 4:** 测试通过；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 只改文字的 place 和节点写回`。

### Task 5: `rapp-canvas`：模板（yaml-rust2、检查、内置的 6 个、覆盖、params）

**Files:**
- Create: `rust/canvas/src/template.rs`
- Modify: `rust/canvas/Cargo.toml`（加 `yaml-rust2`，版本取当前的 0.x 最新，能关默认 feature 就关：只用 `YamlLoader::load_from_str`）；`rust/Cargo.toml` 的 `[workspace.dependencies]` 加 `yaml-rust2` 一行

**Interfaces:**
- Produces（`rapp_canvas::template`）：
  - `pub struct Template { pub id: String, pub title: Option<String>, pub unit: Unit, pub needs: Needs, pub x: Axis, pub y: Axis, pub structure: String, pub card: Slots, pub tone: Option<Tone>, pub limits: Limits, pub edges: Option<EdgeRule>, pub export: Vec<String> }`
  - `pub enum Unit { Record, Key }`（不写是 `Record`）；`pub struct Needs { pub kind: Vec<String>, pub class: Vec<String> }`
  - `pub enum Axis { None, Category { field: String, values: Vec<Value>, labels: BTreeMap<String, String> }, Time { field: String, until: Option<String>, scale: Scale }, Order { field: String }, Cards }`（不写是 `None`）；`pub enum Scale { Day, Week, Month, Quarter, Auto }`（不写是 `Auto`）
  - `pub struct Slots { pub title: String /* 不写是 "title" */, pub sub: Option<String>, pub badge: Option<String>, pub value: Option<String>, pub unit: Option<String> }`
  - `pub enum ToneWord { Ok, Warn, Bad, Idle }`；`pub struct Tone { pub field: String, pub map: BTreeMap<String, ToneWord>, pub steps: Vec<Step>, pub otherwise: Option<ToneWord> /* YAML 里的 else */ }`；`pub struct Step { pub below: Option<f64>, pub above: Option<f64>, pub tone: ToneWord }`
  - `pub struct Limits { pub cards: usize /* 不写是 200 */, pub per: BTreeMap<String, u64> }`；`pub struct EdgeRule { pub rel: Vec<String>, pub label: Option<String> }`
  - `pub struct TemplateErr { pub file: String, pub line: Option<usize>, pub why: String }`
  - `pub const MERMAID: &str = "mermaid";`（A5）
  - `pub const BUILTIN: [(&str, &str); 6]`：`("board", include_str!(…/templates/board.yaml))` 等 6 个（A2）
  - `pub fn yaml_to_json(text: &str) -> Result<Value, (Option<usize>, String)>`：恰好一份文档；映射的键是数或布尔时转成字符串（`risk` 的 `labels` 可能用数作键）；别名、坏值报错；行号取 yaml-rust2 报的
  - `pub fn check_template(v: &Value) -> Vec<String>`：按 `template.schema.json`：`id` 合 `^[a-z][a-z0-9-]{0,31}$`、`v` 是 1、`layout` 有 `structure`、轴是那 5 种写法之一且没有多余的键、`card` 只有 5 个键且都是字符串、`tone` 有 `field` 且档只有 4 种、`limits.cards` ≥ 1、`per` 的值 ≥ 0、`unit` 是 `record`/`key`、`chart` 有 `mark` 和 `encoding`；顶层别的键放过
  - `pub fn from_value(v: &Value) -> Result<Template, String>`（先过 `check_template`）
  - `pub fn parse(file: &str, text: &str) -> Result<Template, TemplateErr>`
  - `pub fn merge(base: &Value, params: &Map<String, Value>) -> Value`（A4 的深合并）
  - `pub fn resolve(name: &str, canvas_templates: &BTreeMap<String, String>, params: &Map<String, Value>) -> Result<Template, TemplateErr>`：`canvas_templates` 的键是相对画布目录的路径（`templates/board.yaml`）。按 A6 找：带 `/` 或以 `.yaml` 结尾的按路径找；否则先找 `templates/<name>.yaml`，没有再找内置的；都没有回「没有叫 <name> 的模板」。找到后 `yaml_to_json` → `merge(params)` → `from_value`。画布目录里的 `templates/<id>.yaml` 的 `id` 必须等于文件名，否则报错
  - `pub fn tone_of(t: &Tone, rec: &Rec) -> Option<ToneWord>`：`map` 按规范化的字符串（A12）查；数值字段按 `steps` 顺序取第一条满足的（`below`：小于；`above`：大于；两个都写要都满足）；都不中用 `otherwise`
  - `pub fn path_value<'a>(rec: &'a Rec, path: &str) -> Option<&'a Value>`：按 `.` 一层层取（`fields.assignee`、`by.name`）
  - `pub fn canon(v: &Value) -> String`（A12：字符串原样，数用最短写法，布尔 `true`/`false`，别的用紧凑 JSON）

- [ ] **Step 1: 写测试**（`template.rs`）：
  - `builtins_parse_and_pass`：`BUILTIN` 6 个都能 `parse`，`id` 等于名字，`structure == "none"`；`board`：`unit == Key`、`x` 是 `Category { field: "state", values: [todo, doing, review, done] }`、`labels["doing"] == "进行中"`、`y == Order { field: "at" }`、`limits.per["doing"] == 5`、`edges.rel == ["depends"]`、`export == ["mermaid-kanban","markdown"]`；`lanes`：`x == Time { field: "at", until: None, scale: Auto }`、`y` 是 `Category { field: "by.name", values: [] }`；`risk`：`x` 的 `values == [1,2,3,4,5]`（数）。
  - `burndown_example_passes_the_check`：`examples/burndown.template.yaml` 的 `check_template` 为空（结构 `aggregate` 合 schema，推导时才拒，见 Task 7）。
  - `template_refusals`：各回 Err 且原因提到这个键：`id: Board`；`v: 2`；没有 `layout`；`layout.x: {category: state, sort: asc}`；`card: {title: title, color: red}`；`tone: {map: {done: ok}}`（缺 `field`）；`tone: {field: state, map: {done: green}}`；`limits: {cards: 0}`；YAML 语法错（`layout: {x: [`）的 `line` 有值。
  - `params_merge_deep`：`board` 加 `{"limits":{"per":{"doing":3}}}` → `limits.cards == 200`、`per["doing"] == 3`；加 `{"layout":{"x":{"category":"kind"}}}` → `x` 的 `field == "kind"` 且 `values`、`labels` 还在（对象是合并的）；加 `{"export":["markdown"]}` → `export == ["markdown"]`（数组是换掉的）。
  - `override_by_id`：`canvas_templates` 有 `templates/board.yaml`（`title: 我的看板`）→ `resolve("board")` 的 `title == Some("我的看板")`；`resolve("lanes")` 仍是内置的；`resolve("templates/board.yaml")` 按路径也是它；`resolve("nope")` 报「没有叫 nope 的模板」。
  - `broken_override_is_an_error_not_the_builtin`：`templates/board.yaml` 写坏（YAML 语法错在第 3 行）→ `resolve("board")` 是 `Err`，`file == "templates/board.yaml"`、`line == Some(3)`；`id: other` 的 `templates/board.yaml` → Err「模板的 id 要和文件名一样」。
  - `tone_map_and_steps`：`board` 的 `tone` 对 `state: blocked` → `Bad`、`done` → `Ok`、`todo` → `None`；`{field: value, steps: [{below: 90, tone: bad}, {below: 99, tone: warn}], else: ok}` 对 `value` 85 → `Bad`、97.5 → `Warn`、99.9 → `Ok`、没有 `value` → `Ok`。
  - `canon_examples`：`canon(&json!(3)) == "3"`、`canon(&json!(3.0)) == "3"`、`canon(&json!("3")) == "3"`、`canon(&json!(2.5)) == "2.5"`、`canon(&json!(true)) == "true"`。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-canvas template` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；clippy 无告警；`Cargo.lock` 只多了 `yaml-rust2` 和它的依赖。
- [ ] **Step 5:** 提交 `feat(canvas): 模板的解析、检查和 6 个内置模板`。

### Task 6: `rapp-canvas`：画布文件包（Bundle）、摘要和读盘

**Files:**
- Create: `rust/canvas/src/bundle.rs`（数据和摘要，纯）、`rust/canvas/src/fs.rs`（读盘）
- Modify: `rust/canvas/Cargo.toml`（加 `sha2`；dev 加 `tempfile`）

**Interfaces:**
- Consumes: Task 3 `Canvas`、`frame_of`、`Source`；Task 5 `MERMAID`。
- Produces（`rapp_canvas::bundle`）：
  - `pub struct SourceFile { pub path: String /* 相对仓库根，用 / */, pub text: String }`
  - `pub struct Bundle { pub source: SourceFile, pub templates: BTreeMap<String, String> /* 键相对画布目录 */, pub files: BTreeMap<String, Option<String>> /* 键是 source.file 原样，没有这个文件是 None */, #[serde(default)] pub modified: BTreeMap<String, u64> /* 和 files 同键：文件的修改时间（Unix 秒），读盘时填；计划 B 的「改于 <时间>」要用（审计划 B 时加） */, #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub unreadable: BTreeMap<String, String> /* 在、但没装进包的模板文件（太大、不是文字、超过 TEMPLATES_MAX），键和 templates 一样，值是一句原因；template::resolve 报它，不退回同名的内置模板（A3） */ }`，`#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]`。JSON 的样子 `{"source":{"path","text"},"templates":{…},"files":{…}}`，就是 hub `canvas_derive` 收的、取文件通道回的
  - `impl Bundle { pub fn digest(&self) -> String }`：`serde_json::to_vec(self)` 的 sha256，64 位小写十六进制（`BTreeMap` 保证顺序固定）
  - `pub fn wanted_files(source: &Canvas) -> Vec<String>`：每个 `Source::File` 的路径，去重、排序
  - `pub fn wanted_templates(source: &Canvas) -> Vec<String>`：按 A6 是路径的 `template`，去重、排序
- Produces（`rapp_canvas::fs`）：
  - `pub const FILE_MAX: u64 = 256 * 1024;`、`pub const TEMPLATES_MAX: usize = 50;`
  - `pub enum LoadErr { Outside, NotFound, TooBig, NotText, Io(String) }`，`impl LoadErr { pub fn word(&self) -> &'static str }`（`outside`、`not_found`、`too_big`、`not_text`、`io`）
  - `pub fn inside(root: &Path, rel: &str) -> Result<PathBuf, LoadErr>`：`rel` 是绝对路径、以 `~` 开头、带盘符、任何一段是 `..` 都回 `Outside`；拼出来的路径 `canonicalize` 后不在 `root.canonicalize()` 下面也回 `Outside`（挡住指向外面的符号链接）；不存在回 `NotFound`
  - `pub fn read_bytes(root: &Path, rel: &str, max: u64) -> Result<Vec<u8>, LoadErr>`（先 `inside`，超过 `max` 回 `TooBig`）；`pub fn read_text(root: &Path, rel: &str, max: u64) -> Result<String, LoadErr>`（再要求是 UTF-8，否则 `NotText`）
  - `pub fn load(repo: &Path, file: &str) -> Result<Bundle, LoadErr>`：`file` 相对仓库根。源文件超过 `FILE_MAX` 回 `TooBig`。画布目录是源文件所在的目录；`templates/*.yaml`（不往下找，按名字排序，最多 `TEMPLATES_MAX` 个，每个不超过 `FILE_MAX`，超的跳过）全部放进 `templates`；`wanted_templates` 里在画布目录内的也放进去；`wanted_files` 每个按 `inside(repo, …)` 读，读不到放 `None`。源文件不是合法 JSON 也照样装进包（推导和 `check` 去报）
  - `pub fn canvases(repo: &Path, canvas_dir: &str) -> Vec<String>`：画布目录下（不往下找）的 `*.canvas`，相对仓库根，排序

- [ ] **Step 1: 写测试**（`bundle.rs`、`fs.rs`，tempdir 建一个假仓库：`canvas/progress.canvas`（样例原文，再加一个 `source.file` 是 `docs/arch.mmd` 的容器）、`canvas/templates/board.yaml`、`docs/arch.mmd`）：
  - `load_gathers_the_files`：`load(repo, "canvas/progress.canvas")` 的 `source.path == "canvas/progress.canvas"`、`templates` 的键是 `["templates/board.yaml"]`、`files == {"docs/arch.mmd": Some(<原文>)}`；把 `docs/arch.mmd` 删掉再 `load`，`files["docs/arch.mmd"] == None`。
  - `digest_changes_with_any_file`：同样的盘两次 `load`，`digest` 相等；改 `docs/arch.mmd` 一个字，`digest` 不同；改模板一个字也不同。
  - `inside_refuses_escapes`：`../x`、`/etc/hosts`、`~/x`、`C:\x`、`a/../../x` 都回 `Outside`；仓库里一个指向仓库外文件的符号链接（`std::os::unix::fs::symlink`，`#[cfg(unix)]`）回 `Outside`；`docs/arch.mmd` 回 `Ok`；`docs/none.md` 回 `NotFound`。
  - `too_big_is_refused`：源文件 `FILE_MAX + 1` 字节 → `TooBig`。
  - `canvases_lists_only_this_dir`：`canvas/a.canvas`、`canvas/b.canvas`、`canvas/sub/c.canvas`、`canvas/x.txt` → `["canvas/a.canvas","canvas/b.canvas"]`。
  - `bundle_json_shape`：`serde_json::to_value(&bundle)` 顶层恰好是 `source`、`templates`、`files` 三个键；从这个 JSON 反序列化回来相等。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-canvas bundle fs` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 画布文件包、摘要和读盘`。

### Task 7: 推导（一）：每个容器挑出哪些卡片

**Files:**
- Create: `rust/canvas/src/select.rs`

**Interfaces:**
- Consumes: Task 3 `Frame`、`Filter`、`Rec`；Task 5 `Template`、`Axis`、`Unit`、`canon`、`path_value`。
- Produces（`pub(crate)`，Task 8 用）：
  - `pub(crate) struct Pick<'a> { pub rec: &'a Rec, pub node: String /* <容器>/r/<id> 或 <容器>/k/<key> */, pub key: Option<&'a str> }`
  - `pub(crate) struct Selected<'a> { pub cards: Vec<Pick<'a>>, pub links: Vec<&'a Rec> }`：`cards` 按 `(at, id)` 从早到晚
  - `pub(crate) struct When { pub now: u64, pub at: Option<u64> }`
  - `pub(crate) fn select<'a>(frame: &Frame, filter: &Filter, t: &Template, records: &'a [Rec], scope: &str, when: &When) -> Selected<'a>`
  - `pub(crate) fn lanes(axis: &Axis, cards: &[Pick]) -> Vec<Lane>`，`pub(crate) struct Lane { pub value: Value /* 原来的类型，缺值是 "" */, pub id_part: String /* canon */, pub label: String, pub count: usize }`；`lane_of(axis, rec) -> String`（卡片落在哪一栏的 `id_part`）

挑卡片的顺序（测试按这个定）：

```
0. 有 --at（when.at）：只留 at <= when.at 的记录。同一个 id 有多条时留 seq 大的。
1. 卡片记录（没有 link）里：scope 等于项目 id；layer 在 filter.layers 里（没写就两层都要）；
   kind 在 filter.kind 里，filter.kind 空就用 t.needs.kind，都空就不筛；
   class：记录的 src 在 filter.class 里，filter.class 空就用 t.needs.class，都空就不筛（没有 src 的被筛掉）；
   filter.key 是 key 的前缀。
2. unit 是 key：同一个 key 只留最新的一条（按 at，再按 seq，再按 id 比大小）；没有 key 的记录各自成一张，编号用 /r/。
3. 去掉 gone 是 true 的（unit 是 key 时，就是最新那条 gone 了，这件事不显示）。
4. where：fields 里每个键的值 canon 后在给的值里（canon 后比）。
5. 时间窗：from、to 比 at；last：at >= (when.at 或 when.now) - last。
6. 关系记录（有 link）：scope、layer 同第 1 步，不是 gone，t.edges 有时 rel 在 t.edges.rel 里（rel 空表示都要）。
```

栏（`lanes`）：`Category` 轴先按 `values` 的次序列出全部值（没卡片的也列，`count` 是 0），`label` 取 `labels`，没有就是 `canon` 后的值；卡片里出现、`values` 没列的值按首次出现（最早的 `at`，再按 `id_part`）接在后面；缺这个字段的卡片进 `id_part` 为 `""`、`label` 为「（无）」的栏，排最后（A12）。别的轴没有栏。

- [ ] **Step 1: 写测试**（`select.rs`，记录用 `examples/records.ndjson`，按行号给 `seq` 1–9；容器用 `examples/progress.canvas` 的 `c1`、`c2`，模板用内置的；`now = 1797164000`）：
  - `example_c1_and_c2`：`c1`（lanes，`unit` record）挑出 3 张，`node` 依次是 `c1/r/250068177-1797150000-01`、`c1/r/462920235-1797153600-01`、`c1/r/250068177-1797157200-01`；`c2`（board，`unit` key，`class` issues）挑出 2 张，`c2/k/item:RAPP-261213-02`（记录 `250068177-1797160100-01`）在前、`c2/k/item:RAPP-261213-01`（记录是 `at` 1797163600 的 doing 那条）在后；`c2` 的 `links` 是那 1 条 `depends`。`free` 那条、`testrun` 那条哪个容器都不进。
  - `unit_key_latest_and_gone`：同 `key` 三条（`at` 10 todo、20 doing、30 done 且 `gone`）→ 没有卡片；去掉 `gone` → 1 张，记录是 `at` 30 那条。
  - `unit_record_skips_gone`：`lanes` 容器里一条 `gone` 的 `delivery` 不出卡片。
  - `filters_and_window`：`layers: ["project"]` 排除个人层；容器 `kind: ["milestone"]` 覆盖模板的 `needs.kind`；`class: ["code"]` 只要 `src == "code"`；`key: "task:"` 前缀；`where: {"priority": ["High"]}`；`last: "1h"` 只留最近一小时；`from`/`to` 是闭区间；`When { at: Some(1797155000) }` 时 `c1` 只剩前 2 张（as-of）。
  - `category_values_compare_canonically`：`risk` 模板，3 条记录的 `fields.prob` 分别是 `3`、`"3"`、缺 → `lanes(x)` 是 `1,2,3,4,5,""` 共 6 栏，`"3"` 那栏 `count == 2`，`""` 那栏 `label == "（无）"`、排最后；再加一条 `prob: 7`（没列）→ 它的栏排在 `5` 之后、`""` 之前；`lanes` 按 `by.name`、没有 `values` 时，三个名字按首次出现排。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-canvas select` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 推导之挑卡片和分栏`。

### Task 8: 推导（二）：摆放、组装场景、对上样例

**Files:**
- Create: `rust/canvas/src/derive.rs`、`rust/canvas/tests/example.rs`

**Interfaces:**
- Consumes: Task 3、5、6、7。
- Produces（`rapp_canvas::derive`，`lib.rs` 里 `pub use`）：
  - `pub struct Input<'a> { pub bundle: &'a Bundle, pub records: &'a [Rec], pub scope: &'a str /* 项目 id；空串表示没绑项目，没有卡片 */, pub now: u64, pub at: Option<u64> /* --at */ }`
  - `#[derive(Serialize)] pub struct Problem { pub node: Option<String>, pub why: String }`
  - `pub struct Derived { pub scene: Canvas, pub problems: Vec<Problem> }`
  - `pub fn derive(input: &Input) -> Derived`：源文件解析不了时 `scene` 是空场景、`problems` 一条

场景的组装：`rapp` 是 `{"v":1,"kind":"scene","from":<bundle.source.path>,"at":<at 或 now>,"seq":<给进来的记录里最大的 seq，没有是 0>}`（A15）。节点按源文件的次序：非容器节点原样抄（A17 的丢掉）；每个容器节点原样抄、`rapp.data` 加上 `count`（折叠前的卡片数）、`latest`（这些卡片记录里最大的 `at`，没有卡片不写）、时间轴的 `x`/`y`（`{"axis":"time","from":t0,"to":t1,"scale":"day|week|month|quarter"}`）、出了问题时的 `error`（A16），后面紧跟它的横轴栏、纵轴栏、卡片（按 `(at, id)`，折掉的不出）、文本图、「+N」。边：源文件的边原样，再接每个容器推导的边。容器的 `x`、`y`、`width`、`height` 永远照抄源文件。

卡片节点：`type: "text"`；`text` 是 `**<标题>**`，有第二行时加 `\n<第二行>`，第二行是「数值 单位」、副标题、角标里有的那几样用 ` · ` 连起来；标题里的 `\ * _ ` [ ]` 前加反斜杠；`color` 按 tone（`ok` `"4"`、`warn` `"3"`、`bad` `"1"`、`idle` 不写）；`rapp` 是 `{"v":1,"role":"card","frame","record","key"?,"data":{"title","sub"?,"badge"?,"value"?,"unit"?,"at","until"?},"style"?:{"tone"?,"personal"?},"ref"?}`（`style` 空就不写；`personal` 只在个人层写 `true`；`ref` 照抄记录的 `ref`）。5 个位置的取值按模板 `card` 的路径（`path_value`），不是字符串的用 `canon`，`value` 保持数。栏节点：`type: "text"`，`text` 是 `<名字> <数量>`，有上限时 `<名字> <数量> / <上限>`；`rapp` 是 `{"v":1,"role":"lane","frame","axis","value","data":{"label","count","limit"?}}`，数量大于上限时加 `"style":{"tone":"bad"}` 和 `"color":"1"`（A13）；`limits.per` 用在横轴是分类时的横轴栏，否则用在纵轴栏。推导的边：`{"id":"<容器>/l/<关系 id>","fromNode","fromSide":"right","toNode","toSide":"left","toEnd":"arrow","label","rapp":{"v":1,"role":"link","record","rel"}}`，两端是这个容器里 `key` 等于 `link.from`、`link.to` 的卡片（同一个 `key` 有几张时取最新的），缺一端就不画；`label` 在模板 `edges.label` 是 `text` 且关系有 `text` 时用它，否则用 `rel`（A7）。文本图节点：`{"id":"<容器>/d","type":"text","text":"```mermaid\n<源码>\n```","rapp":{"v":1,"role":"diagram","frame","data":{"format":"mermaid","path","source"}}}`，占满内框；文件是 `None` 时没有这个节点，容器 `data.error` 是「找不到 <路径>」。「+N」：`{"id":"<容器>/more","type":"text","text":"+N","rapp":{"v":1,"role":"card","frame","record":"","data":{"title":"+N","more":N}}}`。结构不是 `none`、或轴是 `cards` 的模板：容器 `data.error` 是「这种图第 3 段才支持」。

摆放（A11，测试只定性质，下面定做法）：

```
常数：PAD 20，LABEL 40，HEAD_H 32，HEAD_W 140，GAP 12，CARD_W 200，CARD_H 56，BAR_MIN 40，MORE 80×28。
内框：L = f.x + PAD，T = f.y + LABEL，R = f.x + f.w - PAD，B = f.y + f.h - PAD。
横轴是分类：横轴栏一行在 y = T，高 HEAD_H；内容的顶 T' = T + HEAD_H + GAP。否则 T' = T。
纵轴是分类：纵轴栏一列在 x = L，宽 HEAD_W；内容的左 L' = L + HEAD_W + GAP。否则 L' = L。
n 个横轴栏：col_w = max(1, (R - L') / n)，第 i 栏 [L' + i*col_w, L' + (i+1)*col_w)，栏头节点同宽。不是分类就 1 栏占满。
m 个纵轴栏：row_h = max(1, (B - T') / m)，同理。一张卡片落在 (它的横轴栏, 它的纵轴栏) 那一格。
时间轴的范围（每根时间轴，每个容器算一次，用折叠前的全部卡片）：
  asof = at 或 now
  start = filter.from，否则 asof - last（有 last 时），否则卡片里最早的 at，再否则 asof
  end   = filter.to，否则 asof（有 last 时，窗口本来就跟着时间走），否则卡片里最大的 max(at, until)，再否则 start
  scale = 模板的；auto 时看 end - start：<= 14 天 day，<= 120 天 week，<= 730 天 month，否则 quarter
  t0 = start 向下取整到 scale 的开头，t1 = max(end, start + 1) 向上取整到 scale 的开头（UTC，A24）
  沿这根轴的坐标 pos(t) = lo + floor((clamp(t, t0, t1) - t0) * (hi - lo) / (t1 - t0))，lo、hi 是格子在这根轴上的两边
时间轴上的卡片：沿时间轴 = min(pos(at), hi - 卡片在这根轴上的长度)，不小于 lo；
  模板的时间轴写了 until、记录也有这个字段且大于 at 时画成条：长度 = max(BAR_MIN, pos(until) - pos(at))，不超过 hi。
  另一根轴上：能放下的行数 k = max(1, (格子在那根轴上的长度 + GAP) / (CARD_H 或 CARD_W + GAP))，
  第 fnv1a64(卡片节点 id) % k 行。所以一张卡片的位置只由它自己定，和别的卡片无关。
排序轴（order）上的卡片：同一格里按 (字段值, at, id) 排名次（字段值两边都是数时按数比，否则按 canon 的字符串比），
  名次 r：沿这根轴 = lo + r*(卡片长度 + GAP)；另一根轴上居中：lo' + max(0, (格宽 - 卡宽) / 2)，卡宽 = min(CARD_W, 格宽)。
两根轴都不是时间也不是排序（两个分类、或 none）：当作纵轴按 at 排序。
名次用折叠前的全部卡片算，所以「+N」折掉旧的不会让剩下的挪动。
「+N」：x = f.x + f.w - PAD - 80，y = f.y + 6，在标题栏里，不压卡片。
卡片可以超出容器的下边和右边；容器不跟着变大。
```

一个只在新记录里出现的分类值，只有它最早的记录比所有已有栏的都早时才排到它们前面（A12）；这是「新卡片不推动已有的卡片」唯一的例外，写进代码注释。

- [ ] **Step 1: 写样例测试** `rust/canvas/tests/example.rs` 的 `progress_example_matches_in_shape`：`Bundle { source: progress.canvas 原文，path "canvas/progress.canvas"; templates 空; files 空 }`，记录是 `records.ndjson` 9 行、按行号补 `seq` 1–9，`scope "rapp"`、`now 1797164000`、`at None`。对照 `progress.scene.canvas`（手写的，只对格式不对算法），断言：
  - 节点 `id` 的集合和样例的完全相同（`c1`、3 个 `c1/y/…`、3 个 `c1/r/…`、`c2`、4 个 `c2/x/…`、2 个 `c2/k/…`、`t1`）；边 `id` 的集合是 `{"c2/l/250068177-1797160200-01"}`，`fromNode`、`toNode`、`label` 和样例的相同。
  - 每个节点的 `type`、`rapp.role`、`rapp.frame`、`rapp.record`、`rapp.key`、`rapp.axis`、`rapp.value` 和样例的相同；卡片的 `data.title`、`data.sub`、`data.badge` 和样例的相同；栏的 `data` 的 `label`、`count`、`limit` 和样例的相同（`c2/x/doing` 的 `limit` 是 3，由 `params` 来）；卡片的 `style.tone` 和 `color` 和样例的相同（样例里的 `style.fresh` 不比，A8）。
  - `c1`、`c2`、`t1` 的 `x`、`y`、`width`、`height` 和源文件的相同，`t1` 整个节点和源文件的相同；`c1` 的 `data.count == 3`、`data.latest == 1797157200`、`data.x.axis == "time"`；`c2` 的 `data.count == 2`、`data.latest == 1797163600`。
  - 每个栏和卡片都在自己的容器框里；`c1` 三张卡片的 `x` 按 `at` 不减；`c1` 三个纵轴栏的 `y` 依次是 Mac 上的 Host、Windows 上的 Host、你，递增；`c2` 四个横轴栏的 `x` 按 todo、doing、review、done 递增，两张卡片各在自己那一栏的 `x` 范围里。
  - 场景 `rapp == {"v":1,"kind":"scene","from":"canvas/progress.canvas","at":1797164000,"seq":9}`；`schema::check_canvas(&scene.to_value())` 为空；`problems` 为空；没有一个节点带 `rapp.live`。
  - 最后把 `to_string_pretty(&scene.to_value())` 写到 `concat!(env!("CARGO_TARGET_TMPDIR"), "/progress.scene.canvas")`，门禁拿它跑真正的 JSON Schema（Task 15）。
- [ ] **Step 2: 写性质测试**（`derive.rs` 里）：
  - `same_input_same_scene`：记录倒过来给，`to_value` 相同。
  - `frames_never_move`：0 条、9 条、300 条记录时，容器的 4 个数都和源文件相同。
  - `new_record_appends_without_moving`：`c2` 加一条新 `key` 的 todo（`at` 比所有都晚）→ 原来 2 张卡片的 `x`、`y` 不变；新卡片在 todo 栏、`y` 比原来那张 todo 卡片大。
  - `late_record_moves_nothing_on_time_axis`：`c1` 加一条 `by.name` 是「Mac 上的 Host」、`at` 1797151000 的 delivery → 原来 3 张卡片的 `x`、`y` 一个不变。
  - `late_record_keeps_order_on_order_axis`：`c2` 加一条新 `key` 的 todo，`at` 比 todo 栏那张早 → 新卡片的 `y` 小于那张；那张的 `y` 正好下移 `CARD_H + GAP`（68）；`x` 不变。
  - `two_hundred_and_one_cards_fold_one`：201 条 delivery（`c1` 的写法，`at` 各不同）→ 200 个 `/r/` 节点，少的是最早那条；有 `c1/more`，`text == "+1"`、`data.more == 1`；这 200 张的坐标和 `params: {"limits":{"cards":1000}}` 时同一批卡片的坐标完全相同；容器 `data.count == 201`。
  - `per_limit_lane_turns_bad`：`board` 加 `params` 上限 3，4 张 doing → `<c>/x/doing` 的 `text == "进行中 4 / 3"`、`style.tone == "bad"`、`color == "1"`；3 张时 `text == "进行中 3 / 3"`，没有 `style` 和 `color`。
  - `text_and_preset_colors`：`c2/k/item:RAPP-261213-01` 的 `text == "**中心服务加 gather**\nMac 上的 Host · High"`；`metrics` 容器里 `testrun` 那条的 `text == "**主干的测试**\n97.5 %"`、`data.value == 97.5`、`color == "4"`（passed → ok）、`style.personal == true`；`risk` 容器里 `mitigating` 的卡片 `style.tone == "idle"` 且没有 `color`；`warn` 是 `"3"`，`bad` 是 `"1"`。
  - `markdown_is_escaped_in_text`：标题 `a*b_[c]` → `text` 以 `**a\*b\_\[c\]**` 开头，`data.title` 是原样的 `a*b_[c]`。
  - `diagram_frame_carries_the_source`：`source.file: "docs/arch.mmd"`、`template: "mermaid"` 的容器，`files` 里有原文 → 节点 `<c>/d`，`data.format == "mermaid"`、`data.source` 是原文、`data.path == "docs/arch.mmd"`、`data.modified` 等于 `bundle.modified` 里这个文件的时间（没有就不写），`text` 是三个反引号加 `mermaid`、换行、原文、换行、三个反引号；`files` 里是 `None` → 没有 `<c>/d`，容器 `data.error == "找不到 docs/arch.mmd"`。
  - `frame_problems_do_not_stop_the_rest`：一个容器 `template: "nope"`、一个用画布目录里 `structure: matrix` 的模板 → 这两个容器有 `data.error`、没有子节点；`problems` 两条，`node` 是它们的 `id`；第三个容器的卡片照常。
  - `live_is_never_derived`：记录带 `ref.session` → 卡片的 `rapp.ref.session` 照抄，任何节点都没有 `rapp.live`。
  - `source_scene_nodes_are_dropped`：源文件里混了一个 `role: "card"` 的节点 → 场景里没有它，`problems` 有一条点名它。
  - `as_of`：`at: Some(1797155000)` → `rapp.at == 1797155000`，`c1` 只有 2 张卡片。
  - `coordinates_are_integers`：`to_value` 后每个节点的 4 个数都 `as_i64().is_some()`。
- [ ] **Step 3:** `nice -n 19 cargo test -p rapp-canvas` 失败。
- [ ] **Step 4:** 实现 `derive`。
- [ ] **Step 5:** `nice -n 19 cargo test -p rapp-canvas` 全过；clippy 无告警。
- [ ] **Step 6:** 提交 `feat(canvas): 推导之摆放和场景`。

### Task 9: 改动包和导出

**Files:**
- Create: `rust/canvas/src/diff.rs`、`rust/canvas/src/export.rs`

**Interfaces:**
- Consumes: Task 3 `Canvas`、`schema::check_patch`；Task 8 的场景形状。
- Produces（`rapp_canvas::diff`）：`pub fn diff(prev: &Canvas, next: &Canvas) -> Value`：`{"v":1,"seq":<next 的 rapp.seq，没有是 0>,"upsert":{"nodes":[…],"edges":[…]},"remove":{"nodes":[…],"edges":[…]}}`，4 个数组总是在；`upsert` 是 `next` 里新有的或整个节点（边）的 JSON 不相等的，按 `next` 里的次序；`remove` 是 `prev` 有、`next` 没有的 `id`，按 `prev` 的次序。整节点比，所以只有 `rapp.live` 变了的卡片也会进 `upsert`（应用在两边都加好 `live` 再比，D24）。
- Produces（`rapp_canvas::export`）：
  - `pub enum Format { MermaidKanban, MermaidTimeline, Markdown, Csv }`；`impl Format { pub fn parse(s: &str) -> Result<Format, String> /* "mermaid-kanban" 等；别的回「这种格式第 2 段还不能导出」 */; pub fn word(self) -> &'static str }`
  - `pub fn export(scene: &Canvas, frame: &str, fmt: Format, tz: &dyn Fn(u64) -> String) -> Result<String, String>`：只读场景（A9）。`tz` 把秒变成给人看的「YYYY-MM-DD HH:MM」（Markdown 用）；CSV 的时间写 RFC 3339 UTC（`2026-12-13T09:00:00Z`）
  - 写法：
    - Markdown：一张表，列是「横轴栏」「纵轴栏」（容器有这根轴的栏时才有）、「标题」，再加卡片里有的「副标题」「角标」「数值」，最后「时间」；行按横轴栏次序、纵轴栏次序、`at`、`record`；格子里的 `|` 写成 `\|`，换行换成空格。
    - CSV：表头固定 `x,y,title,sub,badge,value,unit,at,until,record,key`，按 RFC 4180 加引号（含逗号、引号、换行的格子加双引号，引号写两个）。
    - `mermaid-kanban`：要容器有横轴栏，否则回「看板只能从按栏分的容器导出」。`kanban` 一行；每栏 `  col<i>[<栏名>]`；每张卡片 `    card<j>[<标题>]`，`i`、`j` 从 1 数；标题里的 `[` `]` 换成 `(` `)`。
    - `mermaid-timeline`：要 `data.x.axis == "time"`，否则回「时间线只能从按时间排的容器导出」。`timeline`、`    title <容器标签>`；有纵轴栏时每栏一个 `    section <栏名>`；同一天（`tz` 的日期部分）的卡片一行 `        <日期> : <标题> : <标题>`；标题里的 `:` 换成全角「：」。
    - 文本图容器、出错的容器：回「这个容器没有卡片可导出」。没有这个容器：「没有叫 <id> 的容器」。

- [ ] **Step 1: 写测试**（`diff.rs`）：
  - `diff_of_the_example_patch`：`prev` 是 `progress.scene.canvas`；`next` 是 `prev` 把 `patch.json` 的 3 个节点换进去、`rapp.seq` 改成 10 → `diff(prev, next)` 的 `upsert.nodes` 的 `id` 集合是 `patch.json` 的那 3 个且内容相等、`upsert.edges`、`remove.nodes`、`remove.edges` 都空、`seq == 10`；`check_patch` 为空。
  - `diff_lists_removed`：`next` 去掉一张卡片和那条边 → `remove.nodes == [那张]`、`remove.edges == [那条]`。
  - `diff_sees_live_change_only`：两边同一张卡片，只是 `rapp.live.state` 从 `working` 变成 `blocked` → `upsert.nodes` 只有这一张，`x`、`y` 和原来相同；`live` 去掉也是只有这一张。
  - `same_scene_empty_patch`：`diff(a, a)` 四个数组都空。
- [ ] **Step 2: 写测试**（`export.rs`，场景由 Task 8 的样例推导得出，`tz` 固定用 UTC 格式）：
  - `board_to_kanban`：`c2` → 恰好是 `"kanban\n  col1[待办]\n    card1[rapp gather 的 4 条命令]\n  col2[进行中]\n    card2[中心服务加 gather]\n  col3[评审]\n  col4[完成]\n"`。
  - `lanes_to_timeline`：`c1` → 以 `"timeline\n    title 谁在何时交付\n"` 开头，有 3 个 `section`（Mac 上的 Host、Windows 上的 Host、你），每个 section 下一行 `2026-12-13 : <标题>`；标题 `a:b` 写成 `a：b`。
  - `markdown_and_csv`：`c2` 的 Markdown 第一行是 `| 横轴栏 | 标题 | 副标题 | 角标 | 时间 |`，有 2 行数据；另加一条标题是 `a|b, c` 的 todo 记录再导：Markdown 里写成 `a\|b, c`，CSV 里这一格是 `"a|b, c"`；CSV 第一行是表头，`at` 是 `2026-12-13T…Z`。
  - `refusals`：`c2` 导 `mermaid-timeline` → 「时间线只能从按时间排的容器导出」；`Format::parse("mermaid-quadrant")` → 「这种格式第 2 段还不能导出」；不存在的容器 → 「没有叫 c9 的容器」。
- [ ] **Step 3:** `nice -n 19 cargo test -p rapp-canvas diff export` 失败。
- [ ] **Step 4:** 实现。
- [ ] **Step 5:** 测试通过；clippy 无告警。
- [ ] **Step 6:** 提交 `feat(canvas): 改动包和第 2 段的导出`。

### Task 10: `rapp gather add --session <设备>/<终端>`

**Files:**
- Modify: `rust/cli/src/gather.rs`（`AddArgs` 加 `session`；`VALUED` 和 `takes("add")` 加 `--session`；`add_cmd` 带上）、`rust/cli/src/args.rs`（`USAGE` 里 `rapp gather add` 那行加 `[--session <设备>/<终端>]`，`--stdin` 那行也加）
- Modify: `rust/service/src/gather/mod.rs`（`Ctx` 加 `ref_session`；`fill`；`add_ipc`）、`rust/service/src/gather/tests.rs`

**Interfaces:**
- Consumes: 第 1 段的 `fill`、`Ctx`、`add_ipc`、`who`；`crate::ipc::{device_or_id, Device}`。
- Produces:
  - 命令：`AddArgs` 加 `pub session: Option<String>`（`add` 和 `add --stdin` 都收）；IPC `gather_add` 多一个可选键 `"for_session": "<写的原样>"`
  - `pub fn ref_session(given: &str, own: &str, resolve: impl Fn(&str) -> Option<String>) -> Result<String, String>`（`rust/service/src/gather/mod.rs`，纯）：没有 `/` → `"<own>/<given>"`；有 → 第一个 `/` 前是设备，`resolve` 给出它的 id（认不出回 `Err("不认识设备 <设备>")`），后面是终端（空的回 `Err("--session 要写成 <设备>/<终端>")`）
  - `Ctx` 加 `pub ref_session: Option<&'a str>`：`fill` 给卡片补 `ref.session` 时先用它，没有才用 `<device>/<session>`；记录自己写了 `ref.session` 的仍不动
  - `add_ipc`：`for_session` 有值时用 `ref_session(v, own_id, |d| match device_or_id(state, d) { Device::Local => Some(own), Device::Remote(id, _) => Some(id), Device::Unknown => None })`；出错回 `err(原因)`，什么都不收。`by.who`、`by.name` 照旧按 `session`（`RAPP_TERM`）算（A20）

- [ ] **Step 1: 写测试**：
  - `rust/cli/src/gather.rs`：`parses_session`：`add --scope rapp --kind delivery --title t --session 462920235/term:pty:7` → `session == Some("462920235/term:pty:7")`；`add --stdin --session term:pty:7` 也收；`link … --session x` 被拒（`link` 不收）；`add_cmd` 带 `session` 时 JSON 里有 `"for_session"`，没有时没有这个键。`usage_lists_gather` 加断言 `USAGE` 含 `--session`。
  - `rust/service/src/gather/tests.rs`：
    - `ref_session_forms`：`ref_session("term:pty:7", "250068177", none)` → `"250068177/term:pty:7"`；`("mac-b/term:pty:7", …, |d| (d == "mac-b").then(|| "462920235".into()))` → `"462920235/term:pty:7"`；`("nope/term:pty:7", …)` → `Err("不认识设备 nope")`；`("mac-b/", …)` → Err。
    - `fill_uses_given_session_over_own_terminal`：`Ctx { session: Some("term:pty:a"), ref_session: Some("462920235/term:pty:7"), who: Host, name: "boss", .. }` → `ref.session == "462920235/term:pty:7"`，`by.who == "host"`、`by.name == "boss"`；记录已有 `ref.session` 时不动；关系记录不加 `ref`。
    - `unknown_session_device_holds_nothing`：IPC `gather_add` 带 `for_session: "nope/term:pty:7"` → `ok == false`、原因含「不认识设备」，`pending.ndjson` 里没有。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-cli gather`、`nice -n 19 cargo test -p rapp-service gather` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 两个包的测试全过；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(gather): add --session 记到别的会话上`。

### Task 11: `rapp canvas`：参数、找仓库和项目、new/add/set

**Files:**
- Create: `rust/cli/src/canvas.rs`
- Modify: `rust/cli/src/args.rs`（`Cmd::Canvas { what: crate::canvas::What, json: bool }`；`"canvas" => crate::canvas::parse(rest)…`；`USAGE` 加下面 7 行）、`rust/cli/src/main.rs`（`mod canvas;` 和分派）、`rust/cli/Cargo.toml`（加 `rapp-canvas.workspace = true`）

`USAGE` 的 7 行（照规格 §11，说明是中文短句）：

```
rapp canvas new <文件>                 建一张空画布，顺手在 CONTEXT.md 里登记画布目录
rapp canvas add <文件> --template <模板> --label <标题> [--class 类别]… [--kind 词]… [--file 文本图] [--json]   加一个容器
rapp canvas set <文件> <容器> [--rules 要求] [--skill 技能] [--template 模板] [--json]   改容器的要求、技能或模板
rapp canvas check <文件> [--json]       查画布、它用到的模板和数据来源
rapp canvas rules <文件> [--json]       列出每个容器的要求和技能，给 Host 读
rapp canvas show <文件> [--at 时间] [-o 另存的文件]   算出现在的画面（JSON Canvas）
rapp canvas export <文件> <容器> --as mermaid-kanban|mermaid-timeline|markdown|csv   导出一个容器
（容器里 last 写 8h、30d、2w、1m；这里的 m 是月）
```

**Interfaces:**
- Consumes: Task 1 `rapp_ctx::{table, local, canvas_dir}`；`crate::ctx_store::repo_root`；Task 3 `Canvas`、`frame_of`；Task 4 `edit::{add_node, replace_node}`；Task 5 `template::{resolve, MERMAID}`；Task 6 `fs::{load, inside}`；`crate::gather::parse_when`；`crate::out::Out`。
- Produces（`rust/cli/src/canvas.rs`）：
  - `pub enum What { New { file: String }, Add { file: String, template: Option<String>, label: String, class: Vec<String>, kind: Vec<String>, diagram: Option<String> }, Set { file: String, frame: String, rules: Option<String>, skill: Option<String>, template: Option<String> }, Check { file: String }, Rules { file: String }, Show { file: String, at: Option<u64>, out: Option<String> }, Export { file: String, frame: String, fmt: String } }`
  - `pub fn parse(args: &[String]) -> Result<(What, bool), String>`
  - `pub struct Place { pub repo: PathBuf, pub rel: String /* 相对仓库根，用 / */, pub canvas_dir: String /* rel 所在目录加 / */, pub project: Option<String> /* 项目 id */ }`
  - `pub fn locate(cwd: &Path, file: &str, local: &BTreeMap<String, Here>) -> Result<Place, String>`：文件所在目录往上找仓库根（找不到回「<文件> 不在 git 仓库里」）；项目是 `local` 里 `dir` 等于仓库根的那个（两边都按 `ctx::absolute` 规整后比；有几个取 `id` 最小的）
  - `pub fn new_frame(source: &Canvas, template: &str, label: &str, class: &[String], kind: &[String], diagram: Option<&str>) -> Value`：A22 的位置和编号；`rapp` 是 `{"v":1,"role":"frame","template":<模板，或 --file 时 "mermaid">,"source":{"gather":{"class"?,"kind"?}} 或 {"file":<路径>}}`
  - `pub fn set_frame(node: &Value, rules: Option<&str>, skill: Option<&str>, template: Option<&str>) -> Result<Value, String>`：给了空串就去掉这个键；`rules` 超过 300 个字回「要求最多 300 个字」
  - `pub const EMPTY: &str = "{\n  \"rapp\": { \"v\": 1, \"kind\": \"source\" },\n  \"nodes\": [],\n  \"edges\": []\n}\n";`

- [ ] **Step 1: 写测试**（`canvas.rs`）：
  - `parses_the_seven`：`new canvas/a.canvas`；`add canvas/a.canvas --template board --label 工作项 --class issues --kind item --kind defect --json`（`kind` 两个、`json == true`）；`add … --file docs/arch.mmd --label 架构`（不要 `--template`）；`set canvas/a.canvas c2 --rules ""`（`rules == Some("")`）；`check`、`rules`；`show canvas/a.canvas --at 2026-12-13T20:00:00+09:00 -o /tmp/x.canvas`（`at == Some(1797159600)`）；`export canvas/a.canvas c2 --as csv`。
  - `refuses_bad_usage`：`add` 没有 `--label`；`add` 既没有 `--template` 也没有 `--file`；`--class board`（「--class 只能是 code、issues、tickets、wiki、notes、canvas、other」）；`set` 什么都没给；`export` 没有 `--as`；`new` 的文件不以 `.canvas` 结尾。
  - `locate_finds_repo_and_project`：tempdir 里 `repo/.git/`、`repo/canvas/`；`local` 里 `p1 → repo`；从 `repo/sub` 定位 `../canvas/a.canvas` → `rel == "canvas/a.canvas"`、`canvas_dir == "canvas/"`、`project == Some("p1")`；`local` 空时 `project == None`；仓库外的文件回 Err。
  - `new_frame_goes_below`：对 `progress.canvas` → `id == "c3"`、`x == 0`、`y == 700`（最低的 `c2` 底边 660 加 40）、`960×320`；`--file` 的 `rapp.template == "mermaid"`、`source == {"file":"docs/arch.mmd"}`；空画布 → `c1` 在 `(0, 0)`。
  - `set_frame_edits_keys`：加 `skill`、换 `template`、`rules: ""` 去掉 `rules`；301 个字的 `rules` 被拒；别的键（`source`、`params`、`x-foo`）原样。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-cli canvas` 失败。
- [ ] **Step 3:** 实现 `parse`、`locate`、`new_frame`、`set_frame` 和 `run` 里的这 3 条：
  - `new`：文件已在 → 失败「已经有 <文件> 了」；建出目录（A28），写 `EMPTY`；再读仓库的 `CONTEXT.md`：有就 `add_canvas_row(text, canvas_dir)`，`Some` 时写回并说「已在 CONTEXT.md 里登记画布目录 <dir>」，`None` 时不动（已有一行 `class: canvas`，它的 `where` 和这个目录不同时多说一句「入口表里登记的画布目录是 <where>」）；没有 `CONTEXT.md` 说 A28 那句。`--json`：`{"file","registered":bool}`。
  - `add`：读源文件 → 有 `--template` 时 `resolve` 一遍（画布目录的模板经 `fs::load` 取），不在就失败并列出内置的 6 个；有 `--file` 时 `inside(repo, path)`，逃出仓库就失败，文件还没有只提醒；`new_frame` → `add_node` → 写回 → 打印「加了容器 c3」（`--json`：`{"frame":"c3"}`）。
  - `set`：容器不在或不是容器 → 失败；`--template` 要 `resolve` 得到；`set_frame` → `replace_node` → 写回 → 「改好了」。
  - 写回都是先写同目录的临时文件再改名，保留原来的权限。
- [ ] **Step 4:** 测试通过；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(cli): rapp canvas 的参数和 new/add/set`。

### Task 12: `rapp canvas`：check、rules、show、export

**Files:**
- Modify: `rust/cli/src/canvas.rs`

**Interfaces:**
- Consumes: Task 11；Task 6 `fs::load`、`Bundle`；Task 8 `derive`；Task 9 `export`；Task 3 `schema::check_canvas`；Task 5 `resolve`；第 1 段的 IPC `gather_ls`（`crate::gather` 里的 `ls_call`，改成 `pub(crate)`）；`rapp_ctx::table::parse`、`class_of`。
- Produces：
  - `pub struct Finding { pub node: Option<String>, pub why: String, pub error: bool }`
  - `pub fn check_all(place: &Place, bundle: &Bundle, table: Option<&Table>, skills: &dyn Fn(&str) -> bool) -> Vec<Finding>`：错误：`check_canvas` 的每一条；每个容器 `resolve` 失败、结构不是 `none`、`source.file` 逃出仓库或读不到；`source.gather.class` 里不是 7 个词之一的；源文件里有 `lane`/`card`/`diagram` 节点（A17）。提醒：入口表里没有某个 `class` 的行（「入口表里没有 class: issues 的一行，这个容器的数据从哪来还没登记」）；入口表没登记画布目录，或登记的不是这个文件所在的目录；`skill` 在 `<画布目录>/skills/<名字>/SKILL.md` 找不到；仓库没绑到项目（「这个仓库还没绑到项目上：rapp ctx here <项目>」）
  - `pub fn rules_text(place: &Place, source: &Canvas, skill_text: &dyn Fn(&str) -> Option<String>) -> String` 和 `pub fn rules_json(…) -> Value`：每个容器一段：`<id> <标签>（<模板>）`，「要求：…」，「数据：class issues · kind item · 只要项目层」这样一行，「技能：<路径>」后面原样缩进两格贴 `SKILL.md` 全文（没有写「（找不到）」）。JSON：`{"frames":[{"id","label","template","source","rules","skill":{"name","path","text"}|null}]}`
  - `pub fn scene_for(place: &Place, bundle: &Bundle, records: &[Rec], now: u64, at: Option<u64>) -> Derived`：`scope` 用 `place.project`，没有是空串

- [ ] **Step 1: 写测试**（`canvas.rs`，tempdir 假仓库：`CONTEXT.md` 有 `class: canvas`、`where: canvas/` 和一行 `class: issues`；`canvas/progress.canvas` 是样例；`canvas/skills/gather-issues/SKILL.md`）：
  - `check_clean_example`：没有 `error` 的 `Finding`；去掉 `issues` 那行后多一条提醒，仍没有错误。
  - `check_reports_errors`：`c2` 的模板改成 `nope` → 一条错误，`node == Some("c2")`；`class: ["board"]` → 错误；`source.file: "../x.mmd"` → 错误；`structure: matrix` 的画布目录模板 → 错误；`skill` 改成 `none` → 提醒。
  - `rules_lists_each_frame`：文字里有 `c1 谁在何时交付（lanes）`、`要求：每做完一件事推一条 delivery，带上会话编号。`、`c2` 的技能路径 `canvas/skills/gather-issues/SKILL.md` 和它的正文；JSON 的 `frames` 有 2 项，`c1` 的 `skill` 是 null。
  - `show_output_passes_canvas_schema_rules`：`scene_for`（样例记录、`project == Some("rapp")`）的场景 `check_canvas` 为空；`-o` 写出去的文字就是 `serde_json::to_string_pretty(&scene.to_value())` 加换行，读回来再 `check_canvas` 仍为空；没有节点带 `live`（验收 7）。
  - `show_without_project_has_no_cards`：`project == None` → 场景里没有 `role` 为 `card` 的节点；`c2` 的 4 个横轴栏还在、`count` 都是 0；`c1` 没有纵轴栏（`by.name` 没有列出的值）。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-cli canvas` 失败。
- [ ] **Step 3:** 实现 `check_all`、`rules_text`/`rules_json`、`scene_for` 和 `run` 里的 4 条：
  - `check`：`fs::load` → `check_all` → 文字：没问题打印「画布没问题」；有就一条一行（错误在前），退出码：有错误 1，只有提醒 0。`--json`：`{"ok":<没有错误>,"errors":[{"node","why"}],"warnings":[…]}`。
  - `rules`：打印 `rules_text` / `rules_json`。
  - `show`：`fs::load` → 有项目时 IPC `gather_ls {"scope": <项目 id>}` 取记录 → `scene_for`（`now` 是当前秒）→ 默认打印到 stdout（`to_string_pretty`），`-o` 时写文件并在 stderr 说「已存到 <路径>」。`problems` 每条在 stderr 一行。连不上本机服务、没绑项目按 A21；`gather_ls` 回 `from: "local"` 时 stderr 说「连不上中心服务，用的是本机有的记录」。
  - `export`：同 `show` 算出场景 → 容器的模板 `export` 列表核对（A19：`markdown`、`csv` 总是可以）→ `export(scene, frame, fmt, local_time)` → stdout。
- [ ] **Step 4:** 测试通过；clippy 无告警。
- [ ] **Step 5:** 冒烟（只用临时目录，不碰正在用的服务）：`nice -n 19 cargo build -p rapp-cli`，建一个临时 git 仓库，`RAPP_LOCAL=<临时目录> target/debug/rapp-cli canvas new canvas/p.canvas`、`add … --template board --label 工作项 --class issues`、`add … --file docs/arch.mmd --label 架构`、`set … c1 --rules 测试`、`check`、`rules`、`show -o /tmp/<随机>.canvas`（没有服务：退出码 3，场景照写）、`export … c1 --as markdown`。每步看输出合不合 A21–A28；`git diff` 看 `add`、`set` 只动了一个节点。
- [ ] **Step 6:** 提交 `feat(cli): rapp canvas 的 check/rules/show/export`。

### Task 13: 取文件的通道：`Op`、对方设备的服务、本机 IPC（D27、D30、D31）

**Files:**
- Modify: `rust/net/src/msg.rs`（4 个 `Op`）、`rust/net/src/line.rs`（`pub const FILES_LINE: usize = 1 << 20;`，注明是 `canvas_files`、`project_file` 的回复上限）
- Create: `rust/service/src/canvas.rs`
- Modify: `rust/service/src/lib.rs`（`pub mod canvas;`）、`rust/service/src/peer.rs`（分派）、`rust/service/src/ipc.rs`（4 个命令）、`rust/service/Cargo.toml`（加 `rapp-canvas.workspace = true`、`rapp-ctx.workspace = true`）

**Interfaces:**
- Consumes: Task 1 `rapp_ctx::{local::load_local, canvas_dir}`；Task 4 `edit::place`；Task 6 `fs::{load, inside, canvases, read_bytes}`（`project_file` 按字节取，图片也能取）、`Bundle::digest`；`crate::forward::{admit, Caller}`、`crate::peer::log_request`、`rapp_net::line::{ok, err}`；`state.home`（数据根，和命令行 `rapp_net::config::home()` 是同一个，动手前核对）。
- Produces（`rapp_net::msg::Op`，都注明「A key-trusted device only. An older device answers "unknown op".」）：
  - `CanvasList { project: String }` → `{"ok":true,"canvas_dir":"canvas/"|null,"canvases":["canvas/progress.canvas",…]}`（没登记画布目录时 `canvas_dir` 是 null、`canvases` 空：验收 10 的界面据此说怎么建）
  - `CanvasFiles { project: String, file: String, #[serde(default, skip_serializing_if = "Option::is_none")] digest: Option<String> }` → 和 `digest` 相同时 `{"ok":true,"digest":…,"unchanged":true}`，否则 `{"ok":true,"digest":…,"bundle":{…}}`
  - `ProjectFile { project: String, path: String }` → `{"ok":true,"path","size","data":"<base64>"}`
  - `CanvasPlace { project: String, file: String, node: String, x: i64, y: i64, width: i64, height: i64 }` → `{"ok":true,"digest":<写完后包的摘要>}`
  - 失败的 `error` 只用这些词：`no_dir`（这台没有这个项目的本机目录）、`bad_table`、`not_found`、`outside`、`too_big`、`not_text`、`not_frame`、`bad_canvas`、`bad_size`、`slow`、`io`，以及 `admit` 拒绝时它自己的词
- Produces（`rust/service/src/canvas.rs`）：
  - `pub const PROJECT_FILE_MAX: u64 = 768 * 1024;`、`pub const BUNDLE_MAX: usize = 900 * 1024;`（`bundle` 的 JSON 超过它回 `too_big`，留出 1 MiB 一行的余量）
  - `pub fn reply(home: &Path, op: &Op) -> Value`：纯 I/O、同步，4 个操作都在这里；项目目录取 `load_local(home)[project].dir`，没有回 `no_dir`
  - `pub(crate) async fn request(state: &Arc<State>, s: Pipe, peer: &Peer, op: Op) -> Result<()>`：先 `admit(&Caller { fp: peer.fp.as_ref(), server: false }, true)`（同 `host::serve::request`），过了才在独立线程上跑 `reply`，5 秒没完回 `slow`
  - `pub(crate) async fn ipc(state: &Arc<State>, cmd: &Value) -> Value`：IPC `canvas_list`、`canvas_files`、`project_file`、`canvas_place`，参数和 `Op` 的字段同名；本机的应用和命令用，不转给别的设备
  - 日志（只记操作名和条数）：`canvas_list`、`canvas_files` 成功不写（应用每 1–3 秒问一次，同 `logs`），失败写 `{"op","error"}`；`project_file` 成功写 `{"op":"project_file","bytes":n}`；`canvas_place` 成功失败都写 `{"op":"canvas_place"}` 和结果。都不写项目、路径、节点 id

- [ ] **Step 1: 写测试**：
  - `rust/net/src/msg.rs` 的 `canvas_ops_round_trip`：`Op::CanvasList { project: "p".into() }` ↔ `{"op":"canvas_list","project":"p"}`；`CanvasFiles` 没有 `digest` 时 JSON 里没有这个键、有时有；`ProjectFile` ↔ `{"op":"project_file","project":"p","path":"docs/a.md"}`；`CanvasPlace` ↔ `{"op":"canvas_place","project":"p","file":"canvas/a.canvas","node":"c1","x":0,"y":0,"width":960,"height":300}`。
  - `rust/service/src/canvas.rs`（tempdir 作数据根，`save_local` 写 `p1 → <repo>`；`repo` 里 `CONTEXT.md`（`class: canvas`、`where: canvas/`）、`canvas/progress.canvas`、`canvas/templates/board.yaml`、`docs/arch.mmd`、`docs/a.md`）：
    - `list_names_the_canvases`：`{"canvas_dir":"canvas/","canvases":["canvas/progress.canvas"]}`；`CONTEXT.md` 去掉那行 → `canvas_dir` null、`canvases` 空、`ok` true；`project: "p9"` → `error == "no_dir"`。
    - `files_then_unchanged`：第一次回 `bundle` 和 `digest`，`bundle` 等于 `fs::load` 的结果；带这个 `digest` 再问 → `unchanged: true`、没有 `bundle`；改 `docs/arch.mmd`（被某个容器引用时）或模板一个字再问 → 新 `digest` 和 `bundle`。
    - `files_refuse_outside_and_missing`：`file: "../x.canvas"` → `outside`；`file: "canvas/none.canvas"` → `not_found`。
    - `project_file_refuses_escapes`：`../secret`、`/etc/hosts`、`~/x`、仓库里指向仓库外的符号链接 → 都是 `outside`；`docs/a.md` → `data` 用 base64 解回来等于原文、`size` 对；`PROJECT_FILE_MAX + 1` 字节的文件 → `too_big`。
    - `place_writes_only_four_numbers`：`canvas_place` `c1` 到 `(0, 0, 1200, 300)` → 文件内容等于 `edit::place(原文, "c1", 0, 0, 1200, 300)`，回的 `digest` 等于再 `load` 的摘要；`node: "t1"` → `not_frame`；`width: -1` → `bad_size`；文件权限不变。
  - `peer.rs` 的分派：在 `rust/service/tests/` 或 `peer.rs` 现有的分派测试里加 `canvas_ops_are_dispatched`：这 4 个 `Op` 都不落到 `unknown op`（照现有分派测试的写法；没有现成写法就测 `request` 对没有指纹的调用者回 `admit` 的拒绝词）。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-net msg`、`nice -n 19 cargo test -p rapp-service canvas` 失败。
- [ ] **Step 3:** 实现。`peer.rs`：`Ok(op @ (Op::CanvasList { .. } | Op::CanvasFiles { .. } | Op::ProjectFile { .. } | Op::CanvasPlace { .. })) => crate::canvas::request(state, s, &peer, op).await`，放在 `HostProfile` 那几行旁边（`prelogin` 的拦截之后）。`ipc.rs`：4 个命令都到 `crate::canvas::ipc`。
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-net -p rapp-service --no-fail-fast` 全过（负载导致的偶发失败单独重跑并在提交里写明）；clippy 无告警。
- [ ] **Step 5:** 提交 `feat(service): 画布文件的通道（列、取、取一个文件、改位置）`。

### Task 14: hub：本地推导两条命令、向别的设备取画布文件；手机的构建

**Files:**
- Create: `rust/hub/src/canvas.rs`
- Modify: `rust/hub/src/lib.rs`（`mod canvas;`，分派加 `Some(c @ ("canvas_derive" | "canvas_diff" | "canvas_list" | "canvas_files" | "project_file" | "canvas_place")) => canvas::command(self, c, v).await?`）、`rust/hub/src/link.rs`（`reply_limit`：`Op::CanvasFiles { .. } | Op::ProjectFile { .. } => FILES_LINE`）、`rust/hub/Cargo.toml`（加 `rapp-canvas.workspace = true`）

**Interfaces:**
- Consumes: Task 8 `derive`、`Input`；Task 9 `diff`；Task 6 `Bundle`；Task 13 的 4 个 `Op` 和 `FILES_LINE`；`Hub::request`、`Hub::host`；`crate::host_profile::failure` 的写法。
- Produces（hub 的 JSON 行命令，给计划 C 的 `HubClient`）：
  - `{"cmd":"canvas_derive","bundle":{…},"records":[…],"scope":"<项目 id>","now":<秒>,"at"?:<秒>}` → `{"event":"canvas_derive","scene":{…},"problems":[{"node"?,"why"}]}`；缺 `bundle`、`now` 或 `bundle` 形状不对 → `error` 事件（`bad bundle`、`missing now`）
  - `{"cmd":"canvas_diff","prev":{…},"next":{…}}` → `{"event":"canvas_diff","patch":{…}}`；`prev` 或 `next` 不是画布文档 → `error` 事件
  - `{"cmd":"canvas_list"|"canvas_files"|"project_file"|"canvas_place","id":"<设备>",…Op 的字段}` → 同名事件 `{"event":<同名>,"id":<设备>,…回复去掉 ok}`；对方回 `unknown op` → `{"event":<同名>,"id","unsupported":true}`；连不上等失败按 `failure` 的词（`offline` 等）走 `error` 事件
  - `pub(crate) fn derive_event(v: &Value) -> Result<Value>`、`pub(crate) fn diff_event(v: &Value) -> Result<Value>`（纯，可测）；`command` 里这两个放 `tokio::task::spawn_blocking` 跑，不卡 hub 的事件循环
  - `pub(crate) fn op_of(cmd: &str, v: &Value) -> Result<Op>`（纯，可测）

- [ ] **Step 1: 写测试**（`rust/hub/src/canvas.rs`）：
  - `derive_event_on_the_example`：`bundle` 是样例源文件、`records` 是 `records.ndjson`（`seq` 1–9）、`scope "rapp"`、`now 1797164000` → `event == "canvas_derive"`，`scene.nodes` 的 `id` 集合和 `rapp_canvas::derive` 直接算的相同，`problems` 是空数组。
  - `derive_event_refusals`：没有 `now` → Err「missing now」；`bundle: 1` → Err「bad bundle」。
  - `diff_event_round_trip`：`prev`、`next` 是 Task 9 `diff_of_the_example_patch` 那一对 → `patch` 和 `rapp_canvas::diff` 的相同。
  - `ops_from_commands`：`op_of("canvas_files", {"id":"d","project":"p","file":"canvas/a.canvas","digest":"ab"})` → `Op::CanvasFiles { digest: Some("ab"), .. }`；`canvas_place` 缺 `width` → Err；`project_file` 缺 `path` → Err。
  - `old_device_is_unsupported`：`crate::link::accepted(rapp_net::line::err("unknown op")).unwrap_err()` 经这里的结果转换 → `{"event":"canvas_files","id":"d","unsupported":true}`。
  - `link.rs` 旁边：`canvas_replies_may_be_long`：`reply_limit(&Op::CanvasFiles { .. })` 和 `ProjectFile` 是 `FILES_LINE`，`CanvasList`、`CanvasPlace` 是 `MAX_LINE`。
- [ ] **Step 2:** `nice -n 19 cargo test -p rapp-hub canvas` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `nice -n 19 cargo test -p rapp-hub` 全过；clippy 无告警。
- [ ] **Step 5: 手机的构建**（一次只跑一个）：
  - `cd rust && nice -n 19 ~/.cargo/bin/cargo check -p rapp-hub-ffi --target aarch64-apple-ios`：通过（这台的 stable 工具链装了 `aarch64-apple-ios`）。
  - `cd rust && nice -n 19 ~/.cargo/bin/cargo ndk -t arm64-v8a -P 34 check -p rapp-android-ffi`：通过（`scripts/build-android.sh` 用的同一个 `cargo ndk`）。NDK 找不到就跑 `scripts/build-android.sh debug`（CLAUDE.md 对改了 `rust/android-ffi` 依赖的分支本来就要求跑）；都跑不了时把原因写进 Task 15 的任务单，交给计划 C 打包前补。
- [ ] **Step 6:** 提交 `feat(hub): 画布的本地推导和取文件`。

### Task 15: 门禁、任务单、审阅、合并

**Files:**
- Modify: `tasks/todo.md`：在「未经实机验证」下、第 1 段那一节后面加「项目画布第 2 段 A：Rust（feat/canvas-p2）」一节

- [ ] **Step 1:** 在 worktree 跑完整门禁，一次一个：`cd rust && nice -n 19 cargo test --workspace --no-fail-fast`；`nice -n 19 cargo clippy --workspace --all-targets -- -D warnings`。`gui/` 和 Swift 没改，不跑 flutter 和 swift。预期全过。
- [ ] **Step 2:** schema 样例照旧：`cd docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema && uv run --with jsonschema --with pyyaml python3 validate.py`，仍是 28 项通过（这台的 python3 没装 jsonschema，所以经 uv）。
- [ ] **Step 3:** 验收 7 的真校验（A25）：Task 8 的测试写出了 `rust/target/tmp/progress.scene.canvas`，跑 `uv run --with jsonschema python3 -c 'import json,sys,jsonschema; jsonschema.Draft7Validator(json.load(open(sys.argv[2]))).validate(json.load(open(sys.argv[1]))); print("ok")' rust/target/tmp/progress.scene.canvas docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/canvas.schema.json`，打印 `ok`。
- [ ] **Step 4:** 写 `tasks/todo.md`。这一节写：规格 §15 第 2 段 14 条里，A 已在测试里验了 7（`show -o` 合 `canvas.schema.json`）和 3 的 Rust 一半（`place` 只改 4 个数，`rust/canvas/src/edit.rs`、`rust/service/src/canvas.rs`）；其余 1、2、3（拖动和重开）、4、5、6、8–14 都要应用，交给计划 C 的设备验收。另记：Task 14 Step 5 没跑成的交叉编译（如有）；`last` 的 `m` 两处含义不同（A14）。提交 `docs(todo): 项目画布第 2 段 A 的后续验收`。
- [ ] **Step 5:** 整支分支交给一个新的审阅 agent（opus），按规格 §4–§12、§15 第 2 段、§18 和本计划（含 A1–A28）核对；改完再跑 Step 1–3。
- [ ] **Step 6:** `git merge main` 解冲突，再跑 Step 1；然后在本机 `main`（`/Users/bruce/git/rapp`）`git merge --no-ff feat/canvas-p2 -m "merge: 项目画布第 2 段 A：入口表、推导、rapp canvas 和取文件的通道（feat/canvas-p2）"`。不改版本号、不打 tag、不推送。合并后分支留着，计划 B 接着在上面做（D35）。
