# 圆桌数据进中心服务（rApp 这边）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 主题、缺省新人、每位 Host 的衣橱和声音样本都存进中心服务，命令行能存能取，手机直接从中心服务取。

**Architecture:** 沿用中心服务的 `/prefs/v1/<name>` 文档：清单是普通文档，图切成 180 KB 的块，用只按名字读的 `hfb-` 文档存。中心服务把这些块改存成单独的文件，接口不变。规矩（谁能写、撞上谁算、进历史）写成 `rapp-patrol` 里的纯函数，`rapp-service` 负责读写，`rapp-cli` 负责读目录和转 WebP。手机照同样的文档自己拼出和今天导出一样形状的索引。

**Tech Stack:** Rust（rapp-center、rapp-patrol、rapp-service、rapp-cli，新依赖 `webp` 0.3 和 `png` 0.17，只进 rapp-cli 的 `full`）、Dart/Flutter。

**Spec:** `docs/superpowers/specs/2026-12-31-rapp-roundtable-data-design.md`

## Global Constraints

- 一份文档最多 256 KB；图切块存，按名字读，不进设置同步的整包（§4）。
- 图存进去前转成 WebP；超过上限拒收，并说明原因（§4）。按现有素材实测（一身约 0.5 MB、一套主题约 0.4 MB）定：一套主题 3 MB，一身衣服或一个新人 2 MB，一份身份连声音 3 MB，其中声音最多 1 MB。
- 最后写入的为准；被盖掉的进历史；东家和 Host 撞上，东家那次算（§4）。
- 主题和缺省新人只有东家能改；Host 只能交候选（§2.1）。
- 衣橱按身份卡编号存，不按设备号（§3）；Host 只能写自己的，别人只能读（§3.2）。「先别换」「换回去」照旧（§3.2）。
- 中心服务取不到时用本机缓存，什么也不写（§5）。
- 搬完前本地那份和旧的导出照旧能用（§6.4）。
- 不改版本号、不打 tag、不推送。提交信息末尾带 `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`。
- cargo 产物在本 worktree 的 `rust/target`。

## 不在这份计划里

圆桌窗口读中心服务、容器框在网页里怎么用、公开版带默认主题和新人、图的许可文件，都在 `rapp-roundtable` 仓库，这个 session 写不进去。技能 `rapp-host-look` / `rapp-host-draw` 里的 `rapp-roundtable wardrobe` 要等窗口会读中心服务以后再换成 `rapp host wear`：先换的话，Host 换了衣服，桌上看不到。退掉 `rt_index` / `rt_file` 也要等搬完（§6.3）。

## 文档的样子（各任务共用）

- 块：`hfb-<归属 8 位>-<sha256 前 16 位>-<k>`，`{"data": base64}`。归属是卡号、主题号、新人号去掉前三个字符的那 8 位，所以清块只看自己那一份清单。`k` 最多两位，名字正好不超过 32 个字符。身份卡已有的 `hfb-<sha16>-<k>` 不动。
- 文件项：`{"mime","sha256","size","parts"}`。
- `host-wear-<卡号>`：`{"v":1,"id","worn":{"outfit","since","by"}|null,"outfits":{"of-xxxxxxxx":{"name","level","kind","made_at","added_at","by","replaced":bool,"manifest":{character.json},"files":{"idle.webp":文件项,"tint/idle.webp":…}}},"log":[{"outfit","from","to","by"}],"hold":bool,"avoid":[{"outfit","until"}],"last_host"}`。
- `rt-theme` / `rt-recruit`：`{"v":1,"use":号|null,"items":{号:{"name","status":"candidate"|"kept","by":设备号,"at","bytes"}},"log":[{"at","what","id"}]}`；号是 `th-xxxxxxxx` / `rc-xxxxxxxx`。
- `rt-theme-<号>` / `rt-recruit-<号>`：`{"v":1,"id","config":{…}|null,"files":{…}}`；新人的 `config` 就是 `character.json`。

## Review Focus

- 东家刚换好，Host 照旧数据换装：Host 那次不写，回 `owner_first`，东家的留着。（Task 3）
- 传到一半断了：现穿的不变，下次重传能成，清单从不指向缺块的图。（Task 4）
- 旧中心服务的 `prefs.json` 里已经有 `hfb-` 块：升级后照样读得到，备份里也有。（Task 1）
- 目录里有 PNG 改名成 `.webp`、或者名字带 `../`：按内容认类型，路径名拒收。（Task 5）
- 取图时有一块坏了或还没到：这一套不换，继续用缓存里完整的上一套。（Task 6、8）

---

### Task 1: 中心服务把图片块存成单独的文件

**Files:**
- Create: `services/center/src/prefs/pieces.rs`
- Modify: `services/center/src/prefs/mod.rs`、`builtin.rs`、`entry.rs`、`restore.rs`、`services/center/api/prefs.md`
- Test: `pieces.rs` 的单测、`services/center/tests/prefs.rs`、`services/center/tests/backup.rs`

**Interfaces:**
- Produces: `Disk::FileAndDir(&'static str, &'static str)`（`prefs` 用 `("prefs.json", "prefs-pieces")`）；`pieces::Pieces::{open(Option<PathBuf>), get(&str) -> Doc, put(&str, &Doc) -> io::Result<()>}`，每块一个文件 `<name>.json`，内容是 `{"at","data"}`。HTTP 接口一个字不变。

- [x] **Step 1: 写会失败的测试**
  - `pieces_are_files_of_their_own`：PUT `hfb-a-0` 后 `prefs-pieces/hfb-a-0.json` 在，`prefs.json` 里没有 `hfb-a-0`；重启后 GET 还是原来的 `at` 和 `data`。
  - `pieces_in_an_old_file_move_out`：用带 `hfb-x-0` 的旧 `prefs.json` 启动，GET 读得到，文件出现在 `prefs-pieces/`，下一次保存后 `prefs.json` 里没有它。
  - `a_piece_put_from_an_old_base_is_409`：`base` 不对回 409 和现在那份。
  - `the_light_tier_has_the_pieces`：`/v1/backup?tier=light` 的流里有 `prefs-pieces/hfb-a-0.json`；用它恢复后 GET 读得到，`prefs` 的 store 换了新的。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-center --test prefs --test backup`
- [x] **Step 3: 实现。** 块先落盘再回 204；写不下去回 500 `save_failed`，不留在内存里。没有数据目录时块留在内存。旧文件里的块先写成文件，全写成了才从内存里的文档表拿掉。
- [x] **Step 4: 跑 `cargo test -p rapp-center`，全过；`cargo clippy -p rapp-center --all-targets -- -D warnings`**
- [x] **Step 5: 提交** `feat(center): 图片块存成单独的文件`

### Task 2: 切块存取的公用部分

**Files:**
- Create: `rust/service/src/host/pics.rs`（单测在同目录 `pics_tests.rs`，用真的 `rapp-center`，照 `face_tests.rs`）
- Modify: `rust/service/src/host/mod.rs`

**Interfaces:**
- Consumes: `center_doc::{get_with, try_edit_with}`、`outbox::send::Conn`
- Produces:
  - `pub(crate) struct Blob { pub name: String, pub mime: &'static str, pub bytes: Vec<u8> }`
  - `pub(crate) fn blobs_of(files: &Value) -> Result<Vec<Blob>, Value>`（`{名字: base64}`；只收 WebP，类型按内容认）
  - `pub(crate) fn entry(b: &Blob) -> Value`（文件项）
  - `pub(crate) async fn put(c: &mut Conn, scope: &str, blobs: &[Blob], now_ms: u64) -> Result<(), &'static str>`
  - `pub(crate) async fn get(c: &mut Conn, scope: &str, f: &Value) -> Result<Vec<u8>, &'static str>`（sha256 不对是 `broken`）
  - `pub(crate) async fn clear(c: &mut Conn, scope: &str, gone: &[Value], keep: &Value, now_ms: u64)`（`keep` 的清单里还有同一个 sha256 就不清）
  - `pub(crate) fn scope_of(id: &str) -> &str`

- [x] **Step 1: 测试**：`a_picture_comes_back_whole`（400 KB，3 块）、`a_missing_piece_is_broken`、`clear_keeps_what_the_list_still_has`、`the_longest_name_fits`（`k`=99 时长度 ≤ 32）、`only_webp_by_its_bytes`、`a_name_that_leaves_the_folder_is_refused`。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-service host::pics`
- [x] **Step 3: 实现。** 已经在那里、内容一样的块不重写。
- [x] **Step 4: 跑，通过。**
- [x] **Step 5: 提交** `feat(service): 切块存取图片的公用部分`

### Task 3: 衣橱的规矩（纯函数）

**Files:**
- Create: `rust/patrol/src/wear.rs`；Modify: `rust/patrol/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub enum By { Host, Owner }`；`pub struct Now { pub utc: DateTime<Utc>, pub offset: FixedOffset }`
  - `pub enum Refused { Hold, Daily, Avoid, OwnerFirst, UnknownOutfit, NothingBefore, Worn, TooMany }`，`key()` 和 `words()` 沿用圆桌 `wardrobe.rs` 的键和说法，新增 `owner_first`「东家刚换过，按东家的来」、`worn`「正穿着，先换一身再删」、`too_many`「衣橱满了（60 身），先删几身」
  - `pub fn add(doc: &Value, card: &str, outfit: Value, id: &str, by: By, now: &Now) -> Result<Value, Refused>`
  - `pub fn wear(doc: &Value, outfit: &str, by: By, now: &Now, seen: Option<&Value>) -> Result<Value, Refused>`（`seen` 是 Host 第一次读到的 `worn`；`outfit` 可以是号或名字，名字取没被换掉的那一身）
  - `pub fn back(doc: &Value, now: &Now) -> Result<Value, Refused>`、`hold(doc, on) -> Value`、`off(doc, by, now) -> Value`、`rm(doc, outfit) -> Result<(Value, Value), Refused>`（第二个是删掉那身的 `files`）
  - `pub const OUTFITS_MAX: usize = 60`、`LOG_MAX: usize = 20`、`AVOID_DAYS: i64 = 7`

- [x] **Step 1: 测试**：同名再存一身，旧的 `replaced: true` 还在；Host 一天一次；`hold` 时 Host 不能换、东家能；`back` 后 7 天内 Host 不能穿回那身，东家点名可以；连着 `back` 两次退两身；`back` 不给 Host 多一次；东家在 `seen` 之后换过，Host 回 `OwnerFirst`；正穿的不能删；第 61 身回 `TooMany`。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-patrol wear`
- [x] **Step 3: 实现**
- [x] **Step 4: 跑，通过**
- [x] **Step 5: 提交** `feat(patrol): 衣橱的规矩`

### Task 4: 衣橱的服务端

**Files:**
- Create: `rust/service/src/host/wear.rs`、`wear_tests.rs`；Modify: `host/mod.rs`、`ipc.rs`（分发、`OWNER_ONLY` 加 `host_wear_any`）、`rust/testkit/tests/common/mod.rs` 如有同一张表

**Interfaces:**
- Consumes: Task 2、3；`rapp_patrol::face::card_of`
- Produces: IPC `host_wear` 和 `host_wear_any`，`{"op","device"?,…}`：
  - 谁都能用：`ls`、`get`（`outfit?`，默认现穿）→ `{"ok":true,"id","device","outfit","manifest","files":{名字:{mime,sha256,data}},"center":bool}`
  - 要写的：`add {manifest, files, by, wear, made_at, since?}`、`wear {outfit, by}`、`back`、`hold {on}`、`off {by}`、`rm {outfit}`。`host_wear` 的 `device` 不是本机就回 `OWNER_REFUSED`；`host_wear_any` 对谁都行。
  - 本机缓存在 `<home>/rt/wear/<卡号>.json` 和 `<home>/rt/files/<sha256>.webp`

- [x] **Step 1: 测试**（真的 `rapp-center`）：存一身再取，字节一样；换设备号后按卡号还取得到；不是本机的 `host_wear` 写不进去；没有身份卡回 `no card`；超过 2 MB 回 `too_big` 且中心服务里什么也没多；中途断开后 `worn` 不变，重来成功；中心服务停了，`ls`、`get` 用缓存，`center: false`，写回 `center_down`；`rm` 后那身的块读出来是 `null`，别的一身共用的图还在。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-service host::wear`
- [x] **Step 3: 实现。** 顺序：先查卡和规矩，再传块，再写清单，最后清块。
- [x] **Step 4: 跑，通过；`cargo test -p rapp-service ipc` 也过**
- [x] **Step 5: 提交** `feat(service): 衣橱存进中心服务`

### Task 5: 转 WebP、读角色包和主题目录、`rapp host wear`

**Files:**
- Create: `rust/cli/src/webp.rs`、`rust/cli/src/pack.rs`、`rust/cli/src/wear.rs`；Modify: `rust/cli/Cargo.toml`、`host.rs`、`args.rs`（用法）、`face.rs`（候选和定妆稿也先转 WebP）、`rust/service/src/host/face.rs`（`w`、`h` 也认 WebP）

**Interfaces:**
- Produces:
  - `webp::to_webp(bytes: &[u8], lossless: bool) -> Result<Vec<u8>, String>`（PNG 进来转，质量 85、透明通道 100；已经是 WebP 原样返回；别的类型是错）
  - `pack::read(dir: &Path) -> Result<Pack, String>`，`Pack { manifest: Value, files: BTreeMap<String, Vec<u8>> }`：四种状态图加 `tint/` 蒙版（蒙版无损），`manifest` 里的文件名跟着改成 `.webp`；缺哪张说哪张
  - `rapp host wear ls|get|add|use|back|hold|unhold|off|rm|import`；`--by host|owner`（默认 host）、`--wear`、`--to <目录>`、`--json`、`--on <设备>`

- [x] **Step 1: 测试**：PNG 转出来是 WebP 且宽高、透明角不变；PNG 改名成 `.webp` 照 PNG 转；`manifest` 里写 `../x.png` 拒收；缺 `wait` 报「缺 wait 这张图」；各命令的解析和用法错误；`--on` 别的设备时请求是 `host_wear_any` 且带东家口令；`import` 按 `made_at` 从旧到新存、最后穿 `state.json` 的 `wearing`，中心服务里现穿的 `since` 更新时不换。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-cli wear pack webp`（分三次）
- [x] **Step 3: 实现**
- [x] **Step 4: 跑，通过；`cargo build -p rapp-cli --no-default-features --features edge` 不带 `webp` 也编得过**
- [x] **Step 5: 提交** `feat(cli): rapp host wear，图先转 WebP`

### Task 6: 主题和缺省新人

**Files:**
- Create: `rust/patrol/src/rtset.rs`、`rust/service/src/host/rtset.rs`、`rtset_tests.rs`、`rust/cli/src/rt.rs`；Modify: `ipc.rs`、`args.rs`、`main.rs`

**Interfaces:**
- Consumes: Task 2、4、5
- Produces:
  - `rapp_patrol::rtset::PARTS: &[Part]`，`Part { name, frame, w, h, alpha, need }`：每个框的部件清单，规范文档和检查都照它
  - `rtset::check(kind, config, files) -> Vec<String>`；`submit / keep / use_ / rm` 纯函数
  - IPC `rt_set`（`kind`: theme|recruit；`ls`、`get`、`submit`）谁都能用；`rt_set_own`（`save`、`keep`、`use`、`rm`）进 `OWNER_ONLY`
  - `rapp rt theme|recruit ls|get|submit|save|keep|use|rm`，`--base <号>`：没给的部件从那一套拿
  - `rapp rt pull --to <目录> --json`：用中的主题和新人、每位 Host 现穿的一身，一次取齐，写成和 `~/.rapp-roundtable/export/` 同样形状的 `index.json` 加 `<sha256>.webp`；取不齐的那一项留上一份

- [x] **Step 1: 测试**：Host 只能 `submit`，`rt_set` 带 `op: use` 回 `owner only`；候选不能直接 `use`，先 `keep`；存两套、来回切，图不重传；删正在用的回 `in_use`；`--base` 只换 `table-bg`，其余字节和原来一样，原来那套还在；名字不在 `PARTS` 里拒收；配置里框超出 0–1 拒收；`pull` 两次，第二次不再取图；坏一块时 `pull` 留上一份；没有主题时 `theme: null`。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-patrol rtset`、`cargo test -p rapp-service host::rtset`、`cargo test -p rapp-cli rt::`
- [x] **Step 3: 实现**
- [x] **Step 4: 跑，通过**
- [x] **Step 5: 提交** `feat: 主题和缺省新人存进中心服务`

### Task 7: 声音样本归进身份

**Files:**
- Modify: `rust/patrol/src/face.rs`、`rust/service/src/host/face.rs`、`face_tests.rs`、`ipc.rs`（`host_face_voice` 进 `OWNER_ONLY`）、`rust/cli/src/face.rs`

**Interfaces:**
- Produces: 卡上 `"voice": {"sha256","mime","size","at","by"}`；文件清单多一项 `voice`；`rapp host face voice <设备> <文件>`。收 WAV、MP3、M4A、OGG（按内容认）。卡封存前本机 Host 能存自己的，封存后只有东家能换。

- [x] **Step 1: 测试**：存进去取出来一样，`get --to` 写成 `voice.wav`；超过 1 MB 回 `too_big`；封存后 Host 存回 `owner only`，东家能换；换声音不动三张定妆稿；交候选不会把声音清掉。
- [x] **Step 2: 跑，确认失败**：`cargo test -p rapp-service host::face`
- [x] **Step 3: 实现**
- [x] **Step 4: 跑，通过**
- [x] **Step 5: 提交** `feat: 声音样本存进身份`

### Task 8: 手机从中心服务取

**Files:**
- Create: `gui/lib/char_table/center.dart`、`gui/test/char_table/center_test.dart`；Modify: `sync.dart`、`char_table_page.dart`、`gui/ios/Runner/CharTable.swift`（按内容给 MIME）

**Interfaces:**
- Consumes: `StateLink.call('GET', '/prefs/v1/…')`、`prefsAll()`、`CharTableCache`
- Produces: `abstract class RtCenter { Future<Map<String, Object?>> all(); Future<Object?> doc(String name); }`、`LinkRtCenter(StateLink)`、`Future<Map<String, Object?>?> rtCenterIndex(Map<String, Object?> all)`（没有任何圆桌文档时是 null）。`CharTableSync` 多一个 `RtCenter? Function() center`：中心服务里有就用它，某一项没有就从电脑导出补，中心服务里一样都没有时完全照旧。

- [x] **Step 1: 测试**：中心服务有主题和两位的衣服，索引的 `packs`、`theme` 对，图按 sha256 进缓存；`theme/table-bg.png` 这条路由指向 `.webp`；坏一块时留缓存里的上一套；中心服务只有衣服没主题，底图用电脑导出的；什么都没有时走旧路；断网时缓存照样给出索引；第二轮没变就不再取图。
- [x] **Step 2: 跑，确认失败**：`flutter test test/char_table/center_test.dart`
- [x] **Step 3: 实现**
- [x] **Step 4: 跑 `flutter test test/char_table` 和 `flutter analyze`，全过**
- [x] **Step 5: 提交** `feat(ios): 手机圆桌从中心服务取`

### Task 9: 规范文档和收尾

**Files:**
- Create: `docs/roundtable/theme-spec.md`（每个框的部件、尺寸、命名、配置项、给 AI 的提示词和约束）、`docs/roundtable/recruit-spec.md`（四种状态、1536×2048、站位、蒙版、`character.json`、给 AI 的提示词）
- Modify: `tasks/todo.md`（圆桌仓库那部分、搬家命令、等窗口会读以后再换技能和退掉导出、Windows 门禁）

- [x] **Step 1: 测试** `the_spec_lists_every_part`（`rust/patrol/src/rtset.rs`）：`PARTS` 里每个名字和尺寸都在 `theme-spec.md` 里。
- [x] **Step 2: 写文档，跑这个测试，通过**
- [ ] **Step 3: 全量**：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。沙箱里跑不了的（pty、swift）记下来，不算过。
- [x] **Step 4: 找一个没参与的审查者看整条分支，改完它指出的真问题**
- [x] **Step 5: 提交** `docs(roundtable): 主题和新人的规范`
