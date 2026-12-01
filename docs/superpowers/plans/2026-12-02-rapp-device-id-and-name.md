# 设备 id 统一 + 设备改名 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机/pad 也把 9 位设备 id 登记到 relay、撞号自动换号；各端能给自己改名，名字存进中心服务新的 `devices` 内置能力，各端看得到。

**Architecture:** 中心服务加一个和 `prefs` 同形的内置能力 `devices`（按 id 存名字，watch 推 `devices.name`）。Rust 侧：`hello` 带 id；hub（`owns_access`）登记 id 并上报 `id_taken`；service 处理 `id taken`、新 IPC `set_name`、连着中心服务时补写自己的名字。Dart 侧：`DeviceNames` 缓存和监听名字、`deviceName(id)` 优先用它；改名入口；手机换号。

**Tech Stack:** Rust（tokio、hyper、serde_json），Flutter/Dart。

**Spec:** `docs/superpowers/specs/2026-12-02-rapp-device-id-and-name-design.md`（每个任务都要先读它的相关小节）

## Global Constraints

- id 规则：9 位数字、不以 0 开头（`rust/net/src/crypto.rs` `random_id`/`is_valid_id`；Dart `ensureDeviceId`）。不引入别的标识。
- 名字：去首尾空白后 1–64 个 Unicode 标量，不含控制字符和换行；存去空白后的值。
- 中心服务名字过期：`put_at` 超过 90 天（`90 * 86_400` 秒）删掉，删掉不推。
- 文件：`local/device-names.json`、`local/id-changed.json`、`local/relay-registered.json`；都不进 git（`local/` 已被忽略）。
- 日志只记 id 和状态码，不记名字。
- 不改版本号、不打 tag、不推送（CLAUDE.md）。不改 `cfg(windows)` 里的代码（要 Windows 门禁）；Windows 上需要的行为写在共用代码里。
- 用户可见的文案按 CLAUDE.md「写给用户看的文字」：短句、用界面上的词。
- 门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`（在 `rust/`；center 在 `services/center` 单独跑 test 和 clippy）、`flutter analyze` + `flutter test`（在 `gui/`）。

## Review Focus

1. 电脑上 GUI 带的 hub（`owns_access: false`）绝不 `register`，否则这台电脑从外面连不进来。Task 4 有测试。
2. 中心服务旧（routes 里没有 `devices`）或连不上：改名入口变灰，别的端显示不变，app 不报错不刷屏。Task 8、9 有测试。
3. `id taken` 循环：一直撞时最多换 3 次就停，不会无限重启 service。Task 3 有测试。
4. 名字含 emoji、中文、首尾空格、正好 64/65 个字符时，Rust 和 Dart 校验结果一致。Task 1 和 Task 8 用同一组样例。
5. `device-names.json` 坏了/不存在/换了 store：按空缓存处理，不崩。Task 8 有测试。

---

### Task 1: 中心服务内置能力 `devices`（I2）

**Files:**
- Create: `services/center/src/devices/mod.rs`，`services/center/api/devices.md`，`services/center/api/samples/devices.ndjson`，`services/center/api/samples/device-names.json`（名字校验样例，Rust service 和 Dart 也用），`services/center/tests/devices.rs`
- Modify: `services/center/src/builtin.rs`（`table()` 追加 `DevicesBlock`），`services/center/src/lib.rs`，`services/center/api/http.md`、`api/routes.md`（routes 里列 `devices`）

**Interfaces:**
- Produces: `GET /devices/v1/all` → `{"devices":{"<id>":{"name","at"}}}`；`PUT /devices/v1/name/<id>` body `{"name","at"}` → 204 / 400 `{"error":"bad request"}` / 413 `{"error":"too large"}`（body > 4096 字节）；watch `{"what":"devices.name","id","doc":{"name","at"}}`（名字没变不推）。`/v1/routes` 有 `{"name":"devices","kind":"builtin","v":1}`。文件 `devices.json`：`{"devices":{"<id>":{"name","at","put_at"}}}`。
- Produces: `pub fn clean_name(s: &str) -> Option<String>`（去空白+校验，None=不合法）。

- [ ] Step 1: 写样例 `api/samples/device-names.json`：数组 `[{"in":…,"out":…|null}]`，覆盖：首尾空格被去掉、空串、只有空白、含换行、含 tab、正好 64 个汉字（合法）、65 个汉字（不合法）、emoji+中文（合法）。
- [ ] Step 2: 照 `tests/prefs.rs` 写失败的测试：`clean_name` 过样例；PUT 后 GET 读到；坏 id（`012345678`、`12345678`、`abcdefghi`）400；缺 `at`/负 `at` 400；body 4097 字节 413；同名 PUT 不推 watch、改名推一条；过期删掉 `put_at` 超过 90 天的；`devices.json` 坏了改名 `.bad` 只丢这一块；别的方法 405、别的路径 404；`/v1/routes` 含 `devices`。
- [ ] Step 3: `cd services/center && cargo test`，确认失败。
- [ ] Step 4: 实现 `DevicesBlock`（结构、存盘、过期任务照 `PrefsBlock`）。
- [ ] Step 5: 写 `api/devices.md`（照 `prefs.md`）和 `samples/devices.ndjson`，测试里解析样例。
- [ ] Step 6: `cargo test` + `cargo clippy --all-targets -- -D warnings`。
- [ ] Step 7: 提交 `feat(center): devices builtin keeps each device's name by id`。

### Task 2: `hello` 带 id，`paired.json` 记 id（I1，§4.3）

**Files:**
- Modify: `rust/conn/src/hello.rs`（`send_hello_with`、`hello_server`、`Greeted`），`rust/conn/src/paired.rs`（条目加 `id`），`rust/hub/src/link.rs:231,764`、`rust/conn/src/dial.rs:574,595,651`（`Me { id: "" }` 改成本机 id），被控端用 `Greeted` 的地方（接入记录、"正在被接入"事件）把 id 带给 GUI。

**Interfaces:**
- Produces: hello 行在 `me.id` 非空时多 `"id":"<id>"`；`Greeted.id: Option<String>`（只收合法 9 位 id）；`Paired` 加 id 的写法：Some 时写入/更新，None 时保留原值；被控端发给 GUI 的接入事件/记录 JSON 在有 id 时多 `"id"`。
- 本机 id：hub 从 `<home>/service.json` 的 `id` 读（`rapp_conn::settings` 没有就加），读不到为空串。

- [ ] Step 1: 失败测试：带/不带 id 的 hello 都被接受；`Greeted.id` 正确；非法 id → None；`paired.json` 记下 id，之后不带 id 再连不清掉。
- [ ] Step 2: 确认失败。Step 3: 实现，改所有调用点。Step 4: workspace test + clippy。
- [ ] Step 5: 提交 `feat(conn): hello carries the device id; paired.json keeps it`。

### Task 3: service 处理 `id taken`（I1，§4.4 电脑）

**Files:**
- Modify: `rust/service/src/relay_link.rs`（`register` 回 `id taken` → 新 `End::IdTaken`），`rust/service/src/config.rs`
- Create: `rust/service/src/id_change.rs`
- 重启：复用 `rust/service/src/main.rs:140` 那条 "exit 0 由系统服务管理器拉起" 的路径，不新造。

**Interfaces:**
- Produces: `id_change::regenerate(home: &Path, old: &str) -> Result<Option<String>>`：读 `local/id-changed.json` 的 `n`；`n >= 3` 返回 Ok(None)；否则生成不等于旧 id 的新 id，原子写 `service.json` 只改 `id`，写 `id-changed.json` = `{"from":"<最初旧id>","to":"<新>","at":<unix 秒>,"n":<次数>}`，返回 Some(新)。
- 日志 `id_regenerated` `{"from","to"}`；到上限 `set_relay_status("error", Some("id taken"))` 并等设置改变。

- [ ] Step 1: 失败测试：`regenerate` 写对两个文件、`service.json` 其余字段不变、第 3 次后 None；`id taken` 映射到 `End::IdTaken`（用 relay 测试工具，两个身份登记同一 id）。
- [ ] Step 2–4: 确认失败、实现、workspace test + clippy。
- [ ] Step 5: 提交 `feat(service): take a new device id when the relay says it is taken`。

### Task 4: hub 登记 id、拒绝进来的流、上报 `id_taken`（I1，§4.2）

**Files:**
- Modify: `rust/hub/src/link.rs`（`relay_now`/`relay_fresh` 拨通后），`rust/hub/src/netmon.rs`（enroll 后），`rust/hub/src/lib.rs`（启动时补登记；事件）
- Create: `rust/hub/src/register.rs`

**Interfaces:**
- Produces: 拨通 relay 后：仅 `owns_access` 且本机 id 合法时 `register(id, &[])`；成功写 `<home>/relay-registered.json` `{"relay":"<addr>","id":"<id>"}`；`id taken` → 发一次事件 `{"event":"id_taken","id":"<id>"}`，本进程不再登记这个 id；其他错误只记日志。
- 启动时：`owns_access` 且 `relay-registered.json` 与当前 relay/id 不符 → 后台拨一次 relay（走 `relay()`）。
- relay 推来的进来的流：关掉，记一行日志。hub 不写 `service.json`。

- [ ] Step 1: 失败测试：owns_access=true 拨通后 relay 有该 id；false 不登记；另一指纹同 id → `id_taken` 事件只一次；`relay-registered.json` 对得上时启动不专门拨号；进来的流被关。
- [ ] Step 2–4: 确认失败、实现、workspace test + clippy。
- [ ] Step 5: 提交 `feat(hub): phones and pads register their device id with the relay`。

### Task 5: 手机换号（I1，§4.4 手机）+ id 规则共用样例

**Files:**
- Modify: `gui/lib/data_dir.dart`（加 `Future<String> regenerateDeviceId(String localDir, String old)`，规则和上限同 Task 3），hub 事件分发处（收到 `id_taken` → 换号 → 重启 hub）
- Create: `rust/net/tests/id_samples.json`；Rust `is_valid_id` 和 Dart `bool isValidDeviceId(String)` 都过它

- [ ] Step 1: 失败测试：`regenerateDeviceId` 写对文件、保留其他字段、上限 3；两边都过 `id_samples.json`。
- [ ] Step 2–4: 确认失败、实现、flutter analyze + test、`cargo test -p rapp-net`。
- [ ] Step 5: 提交 `feat(mobile): take a new device id when the relay says it is taken`。

### Task 6: service 的 `set_name` 和名字补写（I3，§6.1 电脑、§6.3）

**Files:**
- Modify: `rust/service/src/ipc.rs`（`{"cmd":"set_name","name":"…"}`），`config.rs`，`lib.rs:346,495`（启动时抄的名字改为可更新），`data.rs`（`device.json`、提交署名），`outbox/`（`Me.device`），hello 用名字处
- Create: `rust/service/src/own_name.rs`

**Interfaces:**
- Produces: IPC `set_name`：同 `clean_name` 规则（过 `device-names.json` 样例），不合法回 `{"ok":false,"error":"bad name"}`；合法写 `service.json` `name`、更新运行中名字、重写 `devices/<id>/device.json`，回 `{"ok":true}`。
- Produces: `own_name`：每次连上中心服务（沿 sink/发件箱那条路径）及之后每 24 小时、以及改名后，`PUT /devices/v1/name/<id>` 当前名字（`at`=现在 ms）；404 安静跳过。

- [ ] Step 1: 失败测试：`set_name` 写文件、之后 hello/`device.json` 用新名字；坏名字被拒；对假中心服务发出正确 PUT，404 不报错。
- [ ] Step 2–4: 确认失败、实现、workspace test + clippy。
- [ ] Step 5: 提交 `feat(service): rename this device at runtime and keep its name in the center`。

### Task 7: hub 的 `set_name` + 手机存名字（I3，§6.1 手机）

**Files:**
- Modify: `rust/hub/src/lib.rs`（`{"cmd":"set_name","name":"…"}` 换掉运行中的名字，回 `{"event":"name_set"}`，坏名字回 error），`gui/lib/data_dir.dart`（`String? savedDeviceName(String localDir)`、`Future<void> saveDeviceName(String localDir, String name)`），手机入口（交给 hub 和写 `device.json` 的名字：有 `service.json.name` 用它，没有用系统名字）

- [ ] Step 1: 失败测试：hub `set_name` 后 `hosts` 事件的 `name` 变、之后 hello 用新名字；Dart 存/读名字保留其他字段。
- [ ] Step 2–4: 确认失败、实现、cargo test + clippy、flutter analyze + test。
- [ ] Step 5: 提交 `feat(hub): rename the phone at runtime`。

### Task 8: Dart `DeviceNames`：缓存、监听、显示（I3，§6.2、§6.3 手机）

**Files:**
- Create: `gui/lib/state/device_names.dart`，`gui/test/device_names_test.dart`
- Modify: `gui/lib/state/state_sync.dart`（像 `quick` 一样 attach，转发 watch `devices.name`），`gui/lib/main.dart`、手机入口（构造），`gui/lib/ui/main_state.dart`（`deviceName(id)`、`:2122`、`:928`），`gui/lib/phone/home_model.dart:449`，被控端显示连进来的控制端处（有 `id` 时按 id 查）

**Interfaces:**
- Produces: `class DeviceNames extends ChangeNotifier`：`DeviceNames({required String localDir, required String? selfId, required bool putSelf, String Function()? selfName})`；`String? name(String id)`（`id == selfId` 返回 null）；`bool get available`；`Future<void> attach(StateLink link)`；`void detach()`；`void onWatch(Map<String,Object?> ev)`；`Future<bool> putName(String id, String name)`；`static String? clean(String s)`（过 `device-names.json` 样例）。
- 缓存 `local/device-names.json` `{"store","names":{"<id>":{"name","at"}}}`，store 用 `prefs` 的 `store`；GET all 只增改不删；store 变了整份换；坏/缺 → 空。
- `putSelf`（手机 true，电脑 false）：attach 后和每 24 小时 PUT 自己的名字。

- [ ] Step 1: 失败测试：缓存取舍（有/无/换 store/坏文件）、只增改不删、watch 更新并 notify、无 `devices` 路由时 `available` false、`clean` 过样例、`putSelf` attach 后发 PUT。
- [ ] Step 2–4: 确认失败、实现并接到各显示点、flutter analyze + test。
- [ ] Step 5: 提交 `feat(gui): show device names from the center`。

### Task 9: 改名入口和换号提示（I3 §6.1 界面，I1 §4.4 提示）

**Files:**
- Modify: 电脑「本机」页设备名那一行，手机设置页「本机名字」，`gui/lib/service_client.dart`（`Future<bool?> setName(String)`：IPC `set_name`，旧 service 不认返回 null），`gui/lib/hub_client.dart`（`setName`）

**Interfaces:**
- 流程（§6.1）：`clean` 不过 → 框内提示不发请求；`putName` 失败 → "没改成，稍后再试"，本机不改；成功 → 电脑 `setName`（null → "先升级本机的 rApp 服务"），手机 `saveDeviceName` + hub `setName`。
- 不可用：入口变灰，旁边一行字 "没连上中心服务" / "中心服务版本太旧，升级后才能改名"。
- 换号提示：读到 `local/id-changed.json` 显示 "设备号和别的设备重复，已换成新的 <新id>。之前添加过这台的设备要重新添加。" +「知道了」（删文件）；手机加 "重新打开 app 后生效"。

- [ ] Step 1: 失败的 widget 测试：不可用时变灰+原因；PUT 失败不调 `setName`；成功调；换号提示出现，「知道了」删文件。
- [ ] Step 2–4: 确认失败、实现、flutter analyze + test。
- [ ] Step 5: 提交 `feat(gui): rename this device; tell when its device number changed`。

### Task 10: 文档收尾

- Modify: 中心服务设计 §13（指向本规格），`gui/lib/data_dir.dart` README 模板（`local/` 下新文件；"不要把 `local/` 拷到别的电脑上用"），`tasks/todo.md`（本项 + I1、I3 实机检查清单，照规格 §8 验收）
- [ ] 改文档；README 模板有测试就跑 flutter test；提交 `docs: device id and rename follow-ups`。

### 收尾

- [ ] 全量门禁。
- [ ] 整分支审查。
- [ ] 分支上 `git merge main`，本机 main 上 `git merge --no-ff feat/device-name`，信息 `merge: 设备 id 统一、设备改名存进中心服务（feat/device-name）`。动了 `gui/android/` 或 `rust/android-ffi/` 才跑 `scripts/build-android.sh debug`。不推送。
