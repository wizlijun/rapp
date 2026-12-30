# Host 捏脸 F1：身份卡和命令 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 每位 Host 有一张身份卡（存在中心服务、本机有副本），`rapp host face` 能起草、交候选、交定妆稿、把关、挑、定下来、取图；`chat ls` 每位带 `face`；技能照规格第 7 节改。

**Architecture:** 纯逻辑（格式、校验、分主色、比记忆点、brief、状态推进）放 `rust/patrol/src/face.rs`，不碰网络。服务端 `rust/service/src/host/face.rs` 读写中心服务的设置、管本地副本、接 IPC；核心函数对 `Dial` 泛型，测试拿真的 `rapp_center` 跑在 127.0.0.1 上（照 `who/tests.rs`）。CLI `rust/cli/src/face.rs` 解析命令、取东家凭据、写图。

**Tech Stack:** Rust（serde_json、sha2、data-encoding、tokio），中心服务 prefs 文档。

**Spec:** `docs/superpowers/specs/2026-12-30-rapp-host-face-design.md`（第 2、5、6、7、8 节，第 9 节 F1）

## Global Constraints

- 卡的 `id` 是身份卡自己的编号，不是设备号；本地副本和中心服务都按 `id` 存。
- 主色：和每位色相差 ≥ 30°（`placeholder.ts` 的算法：饱和度 < 0.15 的不算颜色）；不用灰；深浅色底都看得清。
- 发型轮廓和每位都不一样；记号或标志物的种类、身高体格档两样里至少一样不同。
- `pick`、`seal` 只认东家凭据（`ipc::OWNER_ONLY`）；Host 终端里跑退出 5。
- 中心服务连不上：读本地副本；写操作报「中心服务连不上，什么也没写」，本地也什么都不写。
- 身份卡里不放真人信息；`chat ls` 的 `face` 不放图本身，只给取图的办法（`rapp host face get <设备>`）。
- 状态：`draft` → `candidates` → `picked` → `sheets` → `sealed`；另有 `retired`（F4 用，F1 只认）。

## 和规格不一样的地方（实现时发现）

- **中心服务每份设置的 `data` 最多 256 KB**（`services/center/src/prefs/mod.rs` `MAX_DATA`），不是规格写的 4 MB（4 MB 是 rApp 读的上限 `center_doc.rs` `DOC_MAX`）。所以图这样存：
  - `host-face`：`{"v":1,"cards":{"<id>":卡}}`，只有卡，没有图。
  - `host-face-<id>`：这位的图的清单 `{"v":1,"id","files":{"c1".."c3","face","turn","full": {"mime","sha256","size","parts"}}}`。
  - `hfb-<sha256 前 16 位>-<k>`：图按 180 KB 切块，base64 存在 `{"data": "…"}` 里。换掉的图的块写成 null。
  - 每位的图合计不超过 3 MB（规格 2.3）。文档名最长 32 个字符，`id` 用小写：`hf-` + 8 个小写 base32。
  - 森·太一 12-30 定：中心服务 `GET /prefs/v1/all` 和 watch 不带 `hfb-*`（`prefs::BY_NAME_ONLY`），按名字单取照常；路由表 `prefs` 多一个 `"by_name": "hfb-"`。界面同步不拉图；rApp 只按名字取，老中心服务也能用（只是界面多拉）。
- 规格 F1 只列了 ls/show/draft/get/pick/seal；要走完「起草 → 候选 → 挑 → 定妆稿 → 把关 → 定下来」，F1 一并做 `candidates`、`sheets`、`review`（规格 8.1 列了前两个，`review` 是新加的：第三位把关过了才进 `sheets`）。
- 三个候选存在同一张卡的 `options`（1–3 份，每份是 `body`、`slow` 里要改的项）；`pick n` 把第 n 份合进卡。

## Review Focus

- 两台设备同时写 `host-face`：`edit_with` 的 409 重读；校验要在重读后再做一遍（Task 3 测：校验函数在闭包里跑）。
- 卡已经 `sealed`，Host 又跑 `draft`：拒绝（`sealed`），什么也不写（Task 3）。
- 图超过 3 MB 或不是 PNG/JPEG/WebP：拒绝，什么也不写（Task 3）。
- 中心服务里 `host-face` 被写坏（不是对象、卡缺字段）：`ls`/`show`/`chat ls` 跳过坏卡，不崩（Task 2、5）。
- 设备上没有 Host 目录：本地副本照样写在服务的 home 里（Task 3）。

---

### Task 1: `face.rs` 格式、校验、主色、记忆点

**Files:** Create `rust/patrol/src/face.rs`；Modify `rust/patrol/src/lib.rs`（`pub mod face;`）。

**Interfaces (Produces):**
- `pub const STATUSES: [&str; 6]`；`pub fn check(card: &Value) -> Result<(), String>`（中文的一句，说哪一项）
- `pub fn hue_sat(hex: &str) -> Option<(f64, f64, f64)>`（色相、饱和度、亮度）；`pub fn hue_gap(a: f64, b: f64) -> f64`
- `pub fn check_color(hex: &str) -> Result<(), String>`；`pub fn pick_color(taken: &[String]) -> Option<String>`
- `pub struct Points { hair, hair_color, mark, height, build, color }`；`pub fn points(card: &Value) -> Points`
- `pub fn clashes(card: &Value, others: &[(String /*name*/, Value)]) -> Vec<String>`（空 = 分得开）
- `pub fn option_clashes(card: &Value) -> Vec<String>`（三个候选之间：发型、记号、标志物三样每两份至少两样不同）
- `pub fn merged(card: &Value, n: usize) -> Option<Value>`；`pub fn brief(card: &Value) -> Value`（`{"en","zh"}`）
- `pub fn new_id(seed: &[u8]) -> String`（`hf-` + 8 个 `[a-z2-7]`）；`pub fn is_id(s: &str) -> bool`

- [ ] 测试：`check` 认规格 2.2 的例子；缺 `slow.hair.silhouette`、`color` 不是 #RRGGBB、`status` 不认识、`names` 空、`skin` 不在 1..=10，各报一句。
- [ ] 测试：`clashes` —— 和小布 `#2F6FB5` 差 < 30° 的报「主色和小布太近」；发型 `Buzz  cut` 和 `buzz cut` 算一样，报「发型和小布一样」；记号/标志物和身高体格都一样报一条；都分得开为空。
- [ ] 测试：`pick_color` 避开规格 2.4 的七个主色，结果和每个差 ≥ 30°，过 `check_color`；全占满给 None。灰 `#8A8A8A` 不当已占用。
- [ ] 测试：`option_clashes`、`merged`、`brief` 含发型和主色、`new_id` 形状和 `is_id`。
- [ ] 实现，`cargo test -p rapp-patrol face` 通过，提交。

### Task 2: 状态推进（纯）

**Files:** Modify `rust/patrol/src/face.rs`。

**Interfaces (Produces)**，每个都返回新卡或 `Err(&'static str)` 错误码：
- `draft_into(doc, card, me, others_colors_extra, now, seed) -> Result<(Value /*doc*/, Value /*card*/), Fail>`：同设备已有没退休的卡就沿用它的 `id`（同一份写两遍只有一份）；`sealed` 拒绝；没主色就 `pick_color`；查 `clashes`、`option_clashes`；`status`=`draft`、`version`=1、记 `drafted_by`。
- `candidates_into(card, shas, me, now)`、`pick_into(card, n, words, now)`、`sheets_into(card, sheets, me, now)`、`review_into(card, pass, note, me, now)`（把关的不是这位、不是画的那位）、`seal_into(card, now)`（只从 `sheets`；写 `sealed`、`history` 一行「定脸 / 入职」）。
- `pub enum Fail { Usage(String), Clash(Vec<String>), Code(&'static str) }`
- `pub fn card_of(doc, device) -> Option<Value>`（没退休、格式对的）；`pub fn cards(doc) -> Vec<Value>`（跳过坏卡）。

- [ ] 测试每一步的前置状态（错的状态报 `state`），pick 的 n 越界报 usage，review 自己把关报 `self_review`，seal 从 picked 报 `state`，坏文档读成空。
- [ ] 实现，测试通过，提交。

### Task 3: 服务端 `host/face.rs`：中心服务、本地副本、IPC

**Files:** Create `rust/service/src/host/face.rs`（+ 测试 `rust/service/src/host/face_tests.rs`）；Modify `host/mod.rs`、`ipc.rs`（路由 `host_face`、`host_face_pick`、`host_face_seal`；后两个进 `OWNER_ONLY`）、`center_doc.rs`（`dest` 改 `pub(crate)`，加 `try_edit_with`：改的函数返回 `Result`，出错不写）。

**Interfaces (Produces):**
- `pub(crate) async fn run<D: Dial>(d: Option<&D>, at: &Place, cmd: &Value, now_ms: u64) -> Value`，`Place { home: PathBuf /*服务 home*/, me: String, host_dir: Option<PathBuf> }`
- `pub(crate) async fn ipc(state, cmd) -> Value`（拼 `Place` 调 `run`）
- `pub(crate) async fn cards_now(state) -> (Value /*host-face doc*/, bool /*center*/)`：30 秒内用上次的；读不到用本地副本（给 Task 5）。
- 命令 `{"cmd":"host_face","op":"ls|show|draft|candidates|sheets|review|get", …}`，回答都带 `"center": bool`。

- [ ] 测试（真的中心服务）：draft → candidates（三张 PNG）→ pick → sheets → review（另一台）→ seal，每步中心服务里卡的状态对；`get` 取回的图和交的一样；本地 `<home>/host-face/` 有卡和图，Host 目录有 `.rapp-host/face/card.json`。
- [ ] 测试：同一份卡 draft 两遍，`host-face` 里只有一张。
- [ ] 测试：和小布同色相、同发型，draft 回 `clash`，`reasons` 里有那一句，中心服务没变。
- [ ] 测试：连不上（`To(None)`）—— `show` 读本地副本、`center:false`；`draft` 回 `no_center`，本地副本的文件一字节不变。
- [ ] 测试：一张图超过 3 MB 合计、不是图，回 `too_big` / `not_image`；sealed 后 draft 回 `sealed`。
- [ ] 测试：`OWNER_ONLY` 含 `host_face_pick`、`host_face_seal`，不含 `host_face`。
- [ ] 实现，`cargo test -p rapp-service host::face`，提交。

### Task 4: CLI `rapp host face`

**Files:** Create `rust/cli/src/face.rs`；Modify `rust/cli/src/host.rs`（`What::Face(face::Cmd)`、VERBS）、`rust/cli/src/args.rs`（帮助）。

**Interfaces:** `pub enum Cmd { Ls, Show(Option<String>), Draft{file, avoid}, Candidates{on, files}, Sheets{on, face, turn, full}, Review{on, pass, note}, Pick{on, n, words}, Seal{on}, Get{on, to} }`；`pub fn parse(args) -> Result<(Cmd, bool /*json*/), String>`；`pub fn exit_of(code: &str) -> i32`（`owner only` → 5，`no_center` → 4，其余 1）；`fn owner_cmd(cmd, local: &Path) -> Result<Value, &'static str>`。

- [ ] 测试：解析每个命令和错的写法；`owner.token` 读不到时 `pick`/`seal` 的 `owner_cmd` 是 Err，`exit_of("owner only") == 5`；`get` 写出 `face.png` 等文件名按 mime 定。
- [ ] 测试（testkit `host_face.rs`）：真的 `rapp` 二进制，`RAPP_LOCAL` 指到只有空 `owner.token` 的目录，`rapp host face seal 591813612` 退出 5。
- [ ] 实现，提交。

### Task 5: `chat ls` 每位的 `face`

**Files:** Modify `rust/service/src/chat/mod.rs`（`ls` 里和 `face_now` 一起并排读 `cards_now`），`rust/patrol/src/face.rs`（`pub fn ls_face(card) -> Value`）。

- 字段：`{"id","status","version","color","face_sha256": 有定妆稿才有,"ready": bool,"get": "rapp host face get <设备>"}`；没卡不加这个键。
- [ ] 测试 `ls_face`：没有图本身（没有 `data`），`ready` 只在有 `sheets.face` 时为真。
- [ ] 实现，提交。

### Task 6: 技能

**Files:** Create `integrations/host/rapp-host-face.md`；Modify `rapp-host-look.md`、`rapp-host-draw.md`、`rapp-host-review.md`、`rapp-host-maze.md`（规格第 7 节的原句照改）；`rust/patrol/src/install.rs`（`SKILLS` 8 份，测试加 face 必须有的话）。

- [ ] 测试：`rapp-host-face` 含「捏脸：」「三个候选」「rapp host face draft」「定脸请求：」「只有东家能定」「rapp host face ls --json」；look 含「rapp host face show --json」「照身份卡里的 `style`」、不含「圆桌骑士」；draw 含「rapp host face get」「定脸单」；review 含「定妆稿」「四个记忆点」；maze 含「定脸单」。
- [ ] 实现，`cargo test -p rapp-patrol install`，提交。

### Task 7: 门禁

- [ ] `cargo test --workspace --no-fail-fast`（沙箱里跑不了的 pty 测试列给 zsh-3）；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings`。
- [ ] 报告 `/Users/bruce/rapp/agent/250068177/crew/host-face-f1-report.md`。
