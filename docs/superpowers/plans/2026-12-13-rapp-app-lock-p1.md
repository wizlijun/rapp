# 应用锁第一期 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 打开 rApp 先输密码；「这不是我的电脑」不能被远程连、退出就清；`rapp lock` / `rapp wipe` 在命令行可用。

**Architecture:** 锁的规则和清除只写一份，放在新 crate `rust/applock`（纯同步代码，无网络、无界面）。CLI、hub（桌面子进程 + 手机 ffi）、`rapp-service` 都直接调它。Flutter 只持有「现在开着还是锁着」这一位运行时状态，负责画锁屏、挡输入、调系统面容指纹。

**Tech Stack:** Rust（`argon2`、`rpassword`）、Flutter（`local_auth`）、少量 Swift / C++ / Kotlin。

**Spec:** `docs/superpowers/specs/2026-12-12-rapp-app-lock-design.md`（第三版；只做第一期，第 8 节中心服务不做）。

## Global Constraints

- 密码 4–20 个字符（按 Unicode 字符数），任何字符。本机只存盐和 `Argon2id(密码, 盐 ‖ 设备 ID)` 的 32 字节输出；m=19456 KiB、t=2、p=1；比对常量时间。全数字且少于 6 位时提醒「这么短的密码容易被试出来」，不拦。
- 离开多久锁：自己的 300 秒，公共 60 秒。自己的电脑连错 5 次等 30 秒，之后每错一次翻倍，最长 300 秒；公共电脑连错 5 次清除。
- 公共电脑：不用面容指纹，不记远端系统密码，后台服务不接受连进来的会话，关窗口即退出并清除。
- 关锁、改密码、换归属必须输密码，面容指纹不能代替。
- 清除删：数据根里的 `local/ shared/ devices/ files/ clipboard/`、日志目录、旧配置目录里的 `hosts.json` 和 `service.json`、系统钥匙串里 rApp 的解锁口令。不删：数据根本身、`agent/`、其它文件、公共电脑标记、macOS 的 `/Library/Application Support/rapp`。
- 「正在清除」标记和公共电脑标记放在 `rapp_net::config::platform_config_dir()`（手机上放数据根的上一级），名字 `wiping.json`、`public`。
- 界面文字中文、人话；锁屏照 mocks 的 B（`docs/superpowers/specs/2026-12-12-rapp-app-lock-mocks/lock.css`、`lock.js`，`v=b`）。电脑不显示屏上键盘；手机平板先出数字键盘，带「✓」「ABC」，「123」换回。
- 平台：iOS、安卓、macOS、Windows、Linux 的 Flutter 客户端；`--cm` 小窗和 `client-gtk` 不锁。
- 分支 `feat/app-lock`，worktree `.worktrees/app-lock`。flutter 在 `~/development/flutter/bin`；重活 `nice -n 19`，不并行压测。不改版本号。合进 main 前先问用户（合进去就会自动发版）。

## Review Focus

1. 锁记录损坏、为空、只写了一半：仍是锁着，只能清除，绝不能当成没设锁。（Task 1）
2. 系统时间往回拨：等待不能变短，也不能变得比当前这一档更长。（Task 2）
3. 清除做到一半被杀：下次 service、hub、CLI 谁先启动谁接着清完，且在任何数据迁移之前。（Task 3、5、6）
4. 锁上那一刻正按着键或按住说话：远端收到松开、语音被取消。（Task 8）
5. 回车连按、验证还没回来又提交：只算一次，不多记错误次数。（Task 2 的 `check` 串行；Task 7 的界面去抖）

---

### Task 1: applock — 锁记录和密码

**Files:** Create `rust/applock/Cargo.toml`、`rust/applock/src/lib.rs`、`rust/applock/src/record.rs`、`rust/applock/src/pin.rs`；Modify `rust/Cargo.toml`（members、workspace 依赖 `argon2 = "0.5"`、`rapp-applock = { path = "applock" }`）

**Interfaces — Produces:**
```rust
pub enum Owner { Mine, Public, Skipped }
pub struct Record { pub owner: Owner, pub salt: Option<[u8;32]>, pub hash: Option<[u8;32]>, pub params: Params,
                    pub fails: u32, pub wait_until: Option<u64 /*unix 秒*/>, pub quick: bool }
pub enum Load { Missing, Broken, Ok(Record) }
pub fn path(local: &Path) -> PathBuf;                 // <local>/app_lock.json
pub fn load(local: &Path) -> Load;
pub fn save(local: &Path, r: &Record) -> anyhow::Result<()>;   // 临时文件 + rename，unix 0600
pub enum PinError { TooShort, TooLong }
pub fn check_rules(pin: &str) -> Result<Option<&'static str /*提醒*/>, PinError>;
pub fn hash(pin: &str, salt: &[u8;32], device_id: &str, p: &Params) -> [u8;32];
pub fn matches(pin: &str, r: &Record, device_id: &str) -> bool;   // 常量时间
```

- [ ] **Step 1:** 测试（`#[cfg(test)]` 里用 `Params { m_kib: 64, t: 1, p: 1 }` 跑快）：
  - `check_rules("123")` → `TooShort`；21 个字符 → `TooLong`；`"1234"` → `Ok(Some("这么短的密码容易被试出来"))`；`"123456"` → `Ok(None)`；`"中文密码"`（4 字符）→ `Ok(_)`。
  - 同输入同输出；密码、盐、设备 ID 任一不同则输出不同；`Params::default()` 是 19456 / 2 / 1。
  - 存了再读字段全等；没有文件 → `Missing`；`{nope`、空文件、`owner` 不是 skipped 却没有 hash → `Broken`；只剩 `app_lock.json.tmp` → `Missing`；文件文本里不含密码原文。
- [ ] **Step 2:** `cargo test -p rapp-applock` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同一命令通过；`cargo clippy -p rapp-applock -- -D warnings` 干净。
- [ ] **Step 5:** 用 release 构建在本机量一次默认参数耗时，写进提交说明。手机上的实测放 Task 6。
- [ ] **Step 6:** Commit `feat(applock): 锁记录和密码`。

### Task 2: applock — 规则

**Files:** Create `rust/applock/src/rules.rs`

**Interfaces — Consumes:** Task 1。**Produces:**
```rust
pub struct Status { pub state: State, pub owner: Option<Owner>, pub fails: u32, pub wait_secs: u64, pub lock_after_secs: u64, pub quick: bool }
pub enum State { None /*没设过*/, Skipped, Locked, Waiting, Broken }
pub enum Checked { Open, Wrong { left_before_wait: u32 }, Waiting { secs: u64 }, Wipe /*公共电脑第 5 次*/ , Broken }
pub struct Lock { /* local, device_id, now: fn() -> u64 */ }
impl Lock {
  pub fn new(local: &Path, device_id: &str) -> Lock;   pub fn with_clock(self, now: fn() -> u64) -> Lock;
  pub fn status(&self) -> Status;
  pub fn setup(&self, owner: Owner, pin: Option<&str>) -> anyhow::Result<()>;     // Skipped 时 pin 为 None
  pub fn check(&self, pin: &str) -> Checked;
  pub fn change(&self, old: &str, new: &str) -> anyhow::Result<bool>;
  pub fn off(&self, pin: &str) -> anyhow::Result<bool>;                          // 变回 Skipped
  pub fn set_owner(&self, owner: Owner, pin: &str) -> anyhow::Result<bool>;
  pub fn set_quick(&self, on: bool, pin: &str) -> anyhow::Result<bool>;           // Public 时总是 false
  pub fn quick_passed(&self) -> Checked;                                          // 面容指纹通过：Waiting 时不放行
}
```
`check` 内部对同一文件加进程内互斥（`static Mutex`），保证串行。

- [ ] **Step 1:** 测试（假时钟）：
  - 无文件 → `State::None`；`setup(Skipped, None)` → `Skipped`；`setup(Mine, Some("1234"))` → `Locked`，`lock_after_secs == 300`；Public 是 60。
  - Mine：错 4 次 `Wrong`；第 5 次 `Waiting{30}`；等待期间输对也是 `Waiting`；时间过了再错依次 60、120、240、300、300；输对 → `Open`，`fails == 0`。
  - 时钟往回拨 1 小时：`wait_secs` 不超过当前档时长；时钟往前跳过等待 → 可以再试。
  - Public：第 5 次错 → `Wipe`。
  - `off`、`set_owner`、`change`、`set_quick` 密码错都返回 `false` 且不改文件，也不增加 `fails`。
  - `set_quick(true, ..)` 在 Public 时仍为 false；`quick_passed` 在 Waiting 时返回 `Waiting`。
  - Broken 记录：`check` 恒为 `Broken`。
  - 两个线程同时 `check` 错密码各一次，`fails` 恰好加 2。
- [ ] **Step 2–4:** `cargo test -p rapp-applock` 失败 → 实现 → 通过，clippy 干净。
- [ ] **Step 5:** Commit `feat(applock): 规则`。

### Task 3: applock — 清除

**Files:** Create `rust/applock/src/wipe.rs`

**Interfaces — Produces:**
```rust
pub struct Places { pub data_root: PathBuf, pub marker_dir: PathBuf, pub log_dir: PathBuf, pub legacy_dir: PathBuf }
pub fn plan(p: &Places) -> Vec<PathBuf>;              // 要删的，按顺序
pub fn run(p: &Places) -> Vec<String>;                // 写标记 → 删 → 删标记；返回没删掉的（人话）
pub fn resume_if_marked(marker_dir: &Path) -> Option<Vec<String>>;   // 有标记就按标记里的 Places 接着清
pub fn is_public(marker_dir: &Path) -> bool;   pub fn set_public(marker_dir: &Path, on: bool) -> anyhow::Result<()>;
```
标记 `wiping.json` 里存完整的 `Places`。`legacy_dir == data_root`（设了 `RAPP_HOME`）时，只删子项。清除时不删 `public` 标记。

- [ ] **Step 1:** 测试（tempdir 搭一套假目录）：清完后 `local/ shared/ devices/ files/ clipboard/`、日志目录、旧目录的 `hosts.json` `service.json`、`wiping.json` 都不在；`agent/x/notes.md`、`myfile.txt`、`public` 还在；数据根还在；`legacy_dir == data_root` 时数据根和 `agent/` 还在；清完后跑 `rapp_net::datadir::prepare` 拿不回旧的 `service.json`；手动只写标记、删一半再 `resume_if_marked` → 清完、标记删掉；没有标记时 `resume_if_marked` 返回 `None` 且不碰任何东西；某个子项删不掉（只读目录）→ 其余照删，返回值里有它。
- [ ] **Step 2–4:** 失败 → 实现 → 通过，clippy 干净。
- [ ] **Step 5:** Commit `feat(applock): 清除本机数据`。

### Task 4: 命令行 `rapp lock` / `rapp wipe`

**Files:** Modify `rust/cli/Cargo.toml`（加 `rapp-applock`、`rpassword = "7"`）、`rust/cli/src/args.rs`（`USAGE` 加 5 行，照 spec 第 3 节原文）、`rust/cli/src/main.rs`；Create `rust/cli/src/lock.rs`

**Interfaces — Consumes:** Task 2、3、Task 5 的 IPC `wipe`。**Produces:** `Cmd::Lock { what: lock::What, json: bool }`、`Cmd::Wipe { yes: bool, json: bool }`。

- 设备 ID 从 `<local>/service.json` 的 `id` 读；读不到 → 「这台还没有设备 ID，先打开一次 rApp」，退出码 1。
- 密码用 `rpassword` 从终端读、不回显；stdin 不是终端时从 stdin 读一行（给脚本），参数里不收密码。`set` 读两遍。
- `rapp wipe`：先问 IPC `{"cmd":"wipe"}`；服务不在，就自己 `applock::wipe::run`。确认要手打 `wipe`，`--yes` 跳过。
- 钥匙串：`rapp wipe` 自己跑时也要删系统里 rApp 的解锁口令——macOS 循环 `security delete-generic-password -s com.rapp.rapp.system-password` 直到找不到；Windows 删 target 前缀 `rapp/unlock/` 的凭据；Linux 没有存。删不掉的写进返回的清单。
- 人话输出：「这台没有上锁。」「这台有锁，是你自己的电脑。」「这台有锁，是公共电脑。」「连错 N 次，还要等 S 秒。」「已清除，下次打开是一台新设备。」`--json`：`{"state","owner","fails","wait_secs"}`。
- 退出码：0 成功；1 失败；4 密码不对；5 还在等。

- [ ] **Step 1:** 测试：`args` 解析 `lock`、`lock set`、`lock off`、`lock public on`、`wipe --yes --json`；`lock public maybe` 报用法错误；`lock.rs` 的输出函数对每种 `Status` 给出上面的句子；在 tempdir（`RAPP_HOME`）里用 stdin 喂密码跑 `set` → `lock` → `off`，状态依次正确；`off` 用错密码退出码 4。
- [ ] **Step 2–4:** `cargo test -p rapp-cli` 失败 → 实现 → 通过，clippy 干净。
- [ ] **Step 5:** Commit `feat(cli): rapp lock 和 rapp wipe`。

### Task 5: 后台服务 — 公共电脑不接受连入、IPC 清除、启动先接着清

**Files:** Modify `rust/service/Cargo.toml`、`rust/service/src/main.rs`（:74 `prepare` 之前）、`rust/service/src/peer.rs`（`serve_conn` :43）、`rust/service/src/ipc.rs`（:362 的 match）；Test 放各自文件的 `#[cfg(test)]`

- 启动：在 `datadir::prepare` 之前调 `applock::wipe::resume_if_marked(platform_config_dir)`。
- 公共电脑标记在时，拒绝**所有**连进来的会话：直连入口 `serve_conn`（peer.rs:43，在 ALPN 分支之前，`rapp/2` 的 `serve_device` 也是别的设备连入）、中继转进来的 `relay_link.rs:445`、通道 `channel.rs:38` 都要拦。做法：在 `serve_conn`（peer.rs:43）开头拦直连，在 `serve_request`（peer.rs:203）和 `serve_value`（peer.rs:267）开头统一拦其余的。拒绝时 `conn.close` 原因 `"public device"`，访问日志记 `rejected`、`reason:"public"`。标记每次连入时读（不缓存），改了立刻生效。本机 GUI 走 IPC，不受影响。
- `status` 里加 `"public": bool`。
- IPC `wipe`：回 `{"ok":true}` 后关掉监听、停 worker、调 `applock::wipe::run`，然后 `exit(0)`，由 launchd / systemd / Windows 服务重启出一台新设备。

- [ ] **Step 1:** 测试：有 `public` 标记时，testkit 里另一台设备直连（rapp/1 密码、rapp/2 证书）和走中继各连一次，都被拒、原因为 `public device`；删掉标记后同样连接成功；有 `wiping.json` 时启动后旧 `service.json` 不在，且 `prepare` 没有从旧目录拷回来；`status` 带 `public`。
- [ ] **Step 2–4:** `cargo test -p rapp-service` 失败 → 实现 → 通过；`cargo test --workspace --no-fail-fast`、clippy `-D warnings` 通过。
- [ ] **Step 5:** 这是共用代码：Windows 机器上过 `scripts/check-windows.ps1`（或在 todo 里记下等 Windows 集成 session）。
- [ ] **Step 6:** Commit `feat(service): 公共电脑不接受连入，清除走服务`。

### Task 6: hub — 给界面用的 `lock_*` 命令

**Files:** Modify `rust/hub/Cargo.toml`、`rust/hub/src/lib.rs`（`dispatch` :446）、`rust/hub/src/main.rs`（:14 `prepare` 之前接着清）、`rust/hub-ffi/src/lib.rs`（`start_hub` 里同样接着清）；Modify `gui/lib/hub_client.dart`

**Interfaces — Produces（JSON 行）:**
| 命令 | 回 |
|---|---|
| `{"cmd":"lock_status"}` | `{"event":"lock","state","owner","fails","wait_secs","lock_after_secs","quick","public"}` |
| `{"cmd":"lock_setup","owner","pin"?}` | `lock` 事件，或 `error` 带 `too short` / `too long` |
| `{"cmd":"lock_check","pin"}` | `{"event":"lock_checked","result":"open|wrong|waiting|wipe|broken","left"?, "wait_secs"?}` |
| `lock_change` `{old,new}`、`lock_off` `{pin}`、`lock_owner` `{owner,pin}`、`lock_quick` `{on,pin}` | `{"event":"lock_done","ok":bool}` 后再发一次 `lock` |
| `{"cmd":"lock_quick_passed"}` | `lock_checked` |
| `{"cmd":"wipe"}`（只有 ffi 的手机用；桌面由 GUI 调 `rapp wipe`） | `{"event":"wiped","failed":[..]}` |

`lock_owner` 设为 public 时同时 `set_public(true)`；从 public 改回来时 `set_public(false)`。日志里不写 pin。

Dart：`HubClient` 加 `Future<LockStatus> lockStatus()`、`lockSetup(String owner, String? pin)`、`Future<LockChecked> lockCheck(String pin)`、`lockChange`、`lockOff`、`lockOwner`、`lockQuick`、`lockQuickPassed`、`wipe()`，以及 `LockStatus`、`LockChecked` 两个值类型。

- [ ] **Step 1:** Rust 测试：在 hub 的现有测试框架里发每条命令，回的事件字段齐全；`lock_check` 连发两次各算一次；pin 不出现在 hub 日志里。Dart 测试（`FakeTransport`）：每个方法发出的 JSON 和解析回来的值。
- [ ] **Step 2–4:** 失败 → 实现 → `cargo test -p rapp-hub`、`flutter test test/hub_client_test.dart` 通过。
- [ ] **Step 5:** Duo 上装 debug 版，量一次 `lock_check` 默认参数耗时。超过 1 秒就**停下回报**，不要自行调低参数。
- [ ] **Step 6:** `scripts/build-android.sh debug` 通过。Commit `feat(hub): 应用锁命令`。

### Task 7: 锁屏界面

**Files:** Create `gui/lib/app_lock/app_lock.dart`（`AppLock` 控制器）、`gui/lib/app_lock/lock_screen.dart`、`gui/lib/app_lock/lock_keypad.dart`、`gui/lib/app_lock/first_run.dart`；Test `gui/test/app_lock/lock_screen_test.dart`、`gui/test/app_lock/app_lock_test.dart`

**Interfaces — Consumes:** Task 6 的 `HubClient` 方法。**Produces:**
```dart
class AppLock extends ChangeNotifier {
  AppLock(HubClient hub, {required bool touch, Clock? clock});
  LockStatus? get status;  bool get blocked;   // 未知、未设（首次）、锁着、等待、坏了 → true
  Future<void> refresh();  Future<LockChecked> submit(String pin);
  void lockNow();  void away();  void back();  // 超时用 status.lockAfterSecs
}
class LockGate extends StatelessWidget { const LockGate({required this.lock, required this.child}); }  // blocked 时 child 外包 ExcludeFocus + IgnorePointer，上面盖 LockScreen
```
锁屏在 Navigator 之上，没有 `Overlay`：不用 `TextField`/`Tooltip`，实体键盘用自己的 `Focus(autofocus: true, onKeyEvent:)` 收字符。颜色字体取 `RappTokens.of(context)`。

文案：框内「输入密码」「密码不对，再试一次」「输错太多次，N 秒后再试」「锁的记录读不出来了」；设密码「设一个密码（4 到 20 个字符）」「再输一遍」「两次不一样，重新设」「这么短的密码容易被试出来」；首次「这是谁的电脑？」「我自己的」「这不是我的电脑」「以后再说」（`touch` 时「电脑」换「设备」）；底部「忘了密码」，公共电脑多「清除并退出」（本任务只回调 `onForgot`、`onWipe`）。

- [ ] **Step 1:** 测试：
  - 电脑（`touch: false`）：不出屏上键盘；敲字符 + 回车 → `lockCheck` 调一次；回车连按两次、结果回来前再按，仍只一次；Backspace 删一个。
  - 手机：默认数字键盘，有「✓」「ABC」；点「ABC」后有「123」；敲一下实体键，屏上键盘收起；点框再出来。
  - `waiting` 显示剩余秒数，数字键和回车无效；`broken` 只有「清除本机数据」。
  - 首次三选一；选「以后再说」→ `lockSetup("skipped")`，不再出锁屏。
  - `blocked` 时点 child 里的按钮没有反应。
  - `AppLock`：`away()` 后 299 秒 `back()` 不锁、300 秒锁；公共 60 秒；墙钟跳过超时也锁。
  - 解锁动画在 `MediaQuery.disableAnimations` 时为 0。
- [ ] **Step 2–4:** `flutter test test/app_lock/` 失败 → 实现 → 通过，`flutter analyze` 干净。
- [ ] **Step 5:** Commit `feat(app-lock): 锁屏界面`。

### Task 8: 挂进 app，锁住时什么都不往远端送

**Files:** Modify `gui/lib/main.dart`（`_App` builder :294；`--cm` 分支不动）、`gui/lib/main_mobile.dart`（`_MobileApp` builder :299；`AppLock` 建在 `MaterialApp` 外，演示切换时不丢）、`gui/lib/ui/main_state.dart`、`gui/lib/embed/session_port.dart`、`gui/macos/Runner/SessionPlugin.swift`、`gui/linux/runner/rapp_windows.cc`；Create `gui/lib/app_lock/away.dart`；Test `gui/test/app_lock/gate_state_test.dart`

**Interfaces — Produces:** `MainState.setAppLocked(bool)`；`SessionPort.setLocked(bool)`（原生：先松开所有按着的键，之后按键和语音热键不转远端）。

`setAppLocked(true)`：`sendBlocked`（:4934）对所有会话为真；语音、听写、手机直打都取消（:7964、`Dictation`、`direct_keys.dart`）；`worker_session_port` 释放焦点（:290）；剪贴板按「不在前台」处理（:2666–2685）；独立窗口用**单独的**标志隐藏，和 `scopeHidden`（:8971、:8991）合并判断，`_raiseDetached`（:8999）、托盘、Dock、锁住期间新分离的都放不出来。先把 `main_state.dart` 里所有往远端送东西的出口列出来，逐个确认过总闸，清单写进提交说明。

`away.dart`：手机平板 = 生命周期 hidden / paused，`inactive` 时用 `bg` 色盖满（切换器里看不到）；电脑 = 窗口最小化或隐藏、系统锁屏或休眠（macOS `NSWorkspace` 的 `screensDidSleep`/`sessionDidResignActive` 和 `com.apple.screenIsLocked`；Windows `WTS_SESSION_LOCK`、`PBT_APMSUSPEND`；Linux logind `Lock`/`PrepareForSleep`，通道 `rapp/system_lock`）。另有 10 秒一次的墙钟检查。

- [ ] **Step 1:** 测试：锁上后向假会话发字、发键、拖文件，`FakeSessionPort` 都没收到；锁上时按着一个键 → 收到一次松开；按住说话时锁上 → 语音取消；独立窗口隐藏，raise 后仍隐藏，解锁后恢复，范围切换原本藏的仍藏；手机 `inactive` 出现遮盖层，电脑不出现；最小化 300 秒后回来锁。
- [ ] **Step 2–4:** 失败 → 实现（含原生）→ `flutter test`、`flutter analyze` 通过。
- [ ] **Step 5:** 实机：Mac 锁住后在远端画面和原生写作框里敲键，远端没反应；Duo、iPhone 的切换器里看不到远端。Windows 原生部分过 `scripts/check-windows.ps1`；`scripts/build-android.sh debug` 通过。
- [ ] **Step 6:** Commit `feat(app-lock): 接进 app，锁住时不往远端送任何东西`。

### Task 9: 设置、首次、忘了密码、公共电脑退出即清

**Files:** Create `gui/lib/pages/app_lock_section.dart`、`gui/lib/app_lock/wipe_flow.dart`；Modify `gui/lib/pages/global_sections.dart`、`gui/lib/ui/main_window.dart`（:470–500 的 Pad 设置）、`gui/lib/phone/settings_page.dart`、`gui/lib/main.dart`（关窗口 :414–419、退出 :479）、`gui/lib/ui/unlock.dart` 及三端原生 `UnlockStore`；Test `gui/test/app_lock/section_test.dart`、`gui/test/app_lock/wipe_flow_test.dart`

**Interfaces — Produces:** `Future<void> UnlockStore.forgetAll()`（Swift、`unlock_channel.cpp`、`UnlockHost.kt` 各加一个）；`Future<void> startWipe(...)`：先 `forgetAll()`、`clearWebData()`，桌面再启动 `rapp wipe --yes`（分离进程）后立即退出 app，手机调 `hub.wipe()` 后退出 app。

- 「应用锁」一栏三处都接：开关、改密码、这是谁的电脑、「面容、指纹解锁」（Task 10 填）；公共电脑多「清除并退出」。需要密码的操作弹自己的密码框（复用锁屏的输入组件）。
- 公共电脑：记远端系统密码的勾不出现，已记的立即 `forgetAll()`；关窗口 = `startWipe`；手机离开超过 60 秒算退出，回来时先清。
- 「忘了密码」确认框：「会删掉这台设备上的 rApp 数据：已加的设备、接入 key、记住的密码、收发的文件。你自己的其它文件不动。删不掉已经被拷走的东西，怀疑泄露就去改被控端密码。」确认后 `startWipe`。
- 升级的老用户：`lockStatus` 为 `none` 时出首次三选一。

- [ ] **Step 1:** 测试：三处设置都有「应用锁」；密码错时开关不变；公共电脑没有记密码的勾、有「清除并退出」；确认「忘了密码」后先 `forgetAll` 再启动 `rapp wipe --yes`（假进程启动器）；公共电脑关窗口走 `startWipe`，自己的电脑关窗口照旧收到托盘。
- [ ] **Step 2–4:** 失败 → 实现 → 通过。
- [ ] **Step 5:** 实机：用 `RAPP_HOME` 指向临时目录的实例走一遍公共电脑（不碰本人的数据；涉及后台服务重启的部分先问用户再做）：装好后别的设备连不进来；关窗口后再开是新设备 ID；`kill -9` 后再开也是。
- [ ] **Step 6:** Commit `feat(app-lock): 设置、忘了密码、公共电脑退出即清`。

### Task 10: 面容、指纹

**Files:** Create `gui/lib/app_lock/system_auth.dart`；Modify `gui/pubspec.yaml`（`local_auth`）、iOS 和 macOS `Info.plist`（`NSFaceIDUsageDescription`：「用来解锁 rApp」）、安卓主 Activity 改继承 `FlutterFragmentActivity`、`lock_screen.dart`、`first_run.dart`、`app_lock_section.dart`；Test `gui/test/app_lock/system_auth_test.dart`

**Interfaces — Produces:** `abstract class SystemAuth { Future<bool> available(); Future<bool> confirm(String reason); }`，Linux 实现恒为不可用。

- 设好密码后、`available()` 且不是公共电脑 → 问「以后用面容解锁？」（无面容的写「指纹」），默认「好」→ `lockQuick(true, pin)`。
- 锁屏出现且 `status.quick` → 自动 `confirm`；过了 → `lockQuickPassed()`；取消或失败 → 回到密码框，框里小图标可以再试。等待中不弹。

- [ ] **Step 1:** 测试（假 `SystemAuth`）：首次设完问一次，默认是；公共电脑不问；锁屏自动弹、通过即进；失败不增加 `fails`；等待中不弹；不可用时不出图标。
- [ ] **Step 2–4:** 失败 → 实现 → 通过。
- [ ] **Step 5:** `scripts/build-android.sh debug`；Duo、iPhone、Mac 各验一次。
- [ ] **Step 6:** Commit `feat(app-lock): 面容指纹`。

### Task 11: 收尾

- [ ] 门禁：`cargo test --workspace --no-fail-fast`、clippy `-D warnings`、`flutter analyze`、`flutter test`、`scripts/build-android.sh debug`；Windows 门禁或在 todo 里记下。
- [ ] 把设计第 10 节验收和各任务的实机项写进 `tasks/todo.md`「应用锁」。
- [ ] 上架版：首次选「以后再说」能进演示，审核流程不被挡。
- [ ] `git merge main`，提交 docs（spec、mocks、本计划）。**先问用户**再按 CLAUDE.md 合进本机 main。
