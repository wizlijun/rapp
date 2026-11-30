# 被控端密码登录 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 没登录过的设备进被控端（A）要「密钥证明 + A 的密码」；输对后 A 记住指纹；A 改密码时清空名单、断开所有远程连接。

**Architecture:** 规则落在 A 唯一的检查点 `rapp_conn::hello_server`（直连和中继都经过 `peer::greet`）。`paired.json` 变成「已登录设备」名单。B（hub）只在用户刚输入密码的那次 hello 里带 `password`，平时不带、不存。A 的 `State` 新增活连接登记处，改密码时一次断开全部。

**Tech Stack:** Rust（tokio、quinn、rustls），Flutter/Dart。

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-device-password-design.md`

## Global Constraints

- 已在 `paired.json` 里的设备不看密码，升级不受影响（spec G5）。
- B 不在 `hosts.json` 里保存新方式主机的密码；`Host.password` 只留给 `rapp/1` 老主机，第一次走新方式成功后删掉。
- 错误文字（线上协议，原样）：`password required`、`bad password`、`not trusted`（不变）；直连关闭原因 `password changed`。
- 限流：10 分钟内输错 10 次 → 之后 10 分钟内所有带密码的尝试回 `bad password`、不比对；每次输错回复前停 1 秒。
- 新密码等于旧密码：不保存、不清名单、不断连接，回 ok。
- 界面文字（原样）：「需要密码」「密码不对」「对方改了密码，请重新输入」「要输入对方电脑的密码（在那台电脑的「本机」页）」「输入 X 的密码」「改了以后，连着这台电脑的设备都会断开，要输新密码才能再连。」「已登录设备的记录读不出来，暂时只凭密钥放行」。
- 不改协议版本号；老 A 忽略 hello 里的 `password`。
- spec §5.8 的命令行：`rust/cli` 里没有加主机/连主机的命令（已查），不用改；Windows 用同一个服务 crate，不另做。
- 不碰版本号、tag、release（CLAUDE.md）。
- Flutter 在 `~/development/flutter/bin`，不在 PATH；跑完 `flutter` 后 `git checkout gui/pubspec.lock`（若被改）。

## Review Focus

1. 升级前就配对的设备，不带密码照常连（直连和中继都要）——Task 3 `paired_device_needs_no_password`。
2. 改密码时，正在跑的中继 mux 通道（终端、端口转发）也被结束，不只是直连——Task 3 `password_change_ends_relayed_channel`。
3. 在「修改密码」里原样确认，不踢任何人——Task 3 `same_password_kicks_nobody`。
4. 限流期间已登录设备照常进；锁 10 分钟后恢复——Task 1 `tries_lock_and_release`、Task 3 `lockout_spares_paired_devices`。
5. 只用 `ID@IP` 加过、没设中继的主机，「输入密码」后能登录（走保存的局域网地址）——Task 3 `login_host_over_saved_lan`。

---

### Task 1: conn 原语——密码门、限流、名单清空与损坏

**Files:**
- Create: `rust/conn/src/tries.rs`
- Modify: `rust/conn/src/hello.rs`, `rust/conn/src/paired.rs`, `rust/conn/src/lib.rs`（导出）
- Test: `rust/conn/tests/trust.rs`、`rust/conn/src/tries.rs` 内单测、`rust/conn/src/paired.rs` 内单测

**Interfaces:**
- Produces:
  - `pub enum Pass { Ok, Wrong }`
  - `pub struct Tries`（`Tries::new()`，`Default`）；`pub fn judge(&self, given: &str, want: &str, now: Instant) -> Pass`。常量 `pub const TRY_WINDOW: Duration = 10 min`、`TRY_MAX: usize = 10`、`TRY_LOCK: Duration = 10 min`。锁定期间返回 `Wrong` 且不比对（比对用 `rapp_net::crypto::ct_eq`）。
  - `pub struct Door<'a> { pub password: &'a str, pub tries: &'a Tries, pub wrong_delay: Duration }`
  - `pub async fn hello_server_gated(s: &mut Pipe, f: &Facts, me: &Me<'_>, paired: &Paired, door: &Door<'_>) -> Result<Greeted>`；`Greeted` 增加 `pub logged_in: bool`（这次凭密码进来）。
  - `pub async fn send_hello_with(s: &mut Pipe, f: &Facts, me: &Me<'_>, password: Option<&str>) -> Result<()>`；`send_hello` 改为调用它传 `None`。
  - `Paired::clear(&self) -> Result<()>`（写 `[]`，0600，成功后不再损坏）、`Paired::broken(home: &Path) -> Paired`（空表、`is_broken() == true`）、`Paired::is_broken(&self) -> bool`。损坏时 `add` 返回 `Err`，不写文件。

规则（`hello_server_gated`，按顺序）：
1. `op != "hello"` → 回 `not trusted`。
2. `paired.contains(&f.peer)` 或 `f.peer == f.me` → 放行，不改名单，`newly=false, logged_in=false`。
3. 没有 `proof_ok` → 回 `not trusted`。
4. `paired.is_broken()` → 放行（只凭密钥），不写名单，`newly=false`。
5. 没带 `password`（字段缺失或空）→ 回 `password required`。
6. `door.tries.judge(given, door.password, Instant::now())` 为 `Wrong` → `sleep(door.wrong_delay)` 后回 `bad password`。
7. 否则 `paired.add`，放行，`newly=true, logged_in=true`。
失败时回复 `{"ok":false,"error":<文字>}`，并 `bail!(<同一文字>)`。旧的 `hello_server` 保持不变（Task 3 删除）。

- [ ] **Step 1: 写失败的测试**

`rust/conn/src/tries.rs` 单测：
```rust
#[test]
fn tries_lock_and_release() {
    let t = Tries::new();
    let t0 = Instant::now();
    assert_eq!(t.judge("pw", "pw", t0), Pass::Ok);
    for i in 0..TRY_MAX { assert_eq!(t.judge("x", "pw", t0 + Duration::from_secs(i as u64)), Pass::Wrong); }
    // locked: even the right password is Wrong
    assert_eq!(t.judge("pw", "pw", t0 + Duration::from_secs(60)), Pass::Wrong);
    assert_eq!(t.judge("pw", "pw", t0 + TRY_LOCK + Duration::from_secs(10)), Pass::Ok);
}
#[test]
fn old_misses_fall_out_of_the_window() {
    let t = Tries::new();
    let t0 = Instant::now();
    for _ in 0..TRY_MAX - 1 { t.judge("x", "pw", t0); }
    assert_eq!(t.judge("x", "pw", t0 + TRY_WINDOW + Duration::from_secs(1)), Pass::Wrong);
    assert_eq!(t.judge("pw", "pw", t0 + TRY_WINDOW + Duration::from_secs(2)), Pass::Ok);
}
```
`rust/conn/src/paired.rs` 单测：`clear_writes_an_empty_private_list`（add 后 clear，文件内容 `[]`、mode 0o600、`contains` 为 false）；`broken_refuses_add_and_clear_heals`（`Paired::broken(dir)`：`is_broken()`，`add` 是 Err 且文件不存在；`clear()` 后 `!is_broken()`，`add` 成功）。

`rust/conn/tests/trust.rs`（沿用 `rig()`；Door 用 `Tries::new()`、`wrong_delay: Duration::ZERO`、密码 `"pw"`）：
- `gated_key_without_password_is_asked_for_it`：B `send_hello_with(.., Some(&key)), None)` → A 错误 `password required`，B 的 `read_welcome` 错误 `password required`，`!paired.contains(b)`。
- `gated_wrong_password_is_refused`：带 `"nope"` → `bad password`，不进名单。
- `gated_right_password_pairs`：带 `"pw"` → `g.newly && g.logged_in`，名单含 b，B 读到 welcome。
- `gated_known_device_needs_no_password`：先 `paired.add(b)`；B 不带密码、也不带 key → 放行，`!g.logged_in`。
- `gated_password_without_key_is_not_trusted`：B 无 key 带 `"pw"` → `not trusted`。
- `gated_broken_list_falls_back_to_key`：`Paired::broken(home)`，B 带 key 不带密码 → 放行，`paired.json` 不存在。

- [ ] **Step 2: 跑测试确认失败**

Run: `cd rust && cargo test -p rapp-conn`
Expected: 编译失败（`Tries`、`hello_server_gated`、`send_hello_with`、`Paired::clear` 未定义）。

- [ ] **Step 3: 实现**

`Tries` 内部 `Mutex<(VecDeque<Instant>, Option<Instant>)>`（输错时间、锁到何时）；只在 `Wrong` 时记录；第 `TRY_MAX` 次输错把锁定设为 `now + TRY_LOCK` 并清空队列。`Paired` 增加 `broken: AtomicBool`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd rust && cargo test -p rapp-conn && cargo clippy -p rapp-conn --all-targets -- -D warnings`
Expected: 全部 PASS，无 warning。

- [ ] **Step 5: Commit**

```bash
git add rust/conn
git commit -m "feat(conn): password door, tries limiter, paired clear/broken"
```

---

### Task 2: hub 带密码——加设备、登录、老主机迁移

**Files:**
- Modify: `rust/hub/src/link.rs`（`Dialer`、`dial`、`hello`、`first_v2`、`relay_hello`、`add_host_now`、`add_by_id`、`establish`、`remember_fp`、`is_refusal`）、`rust/hub/src/hosts.rs`（`clear_password`）、`rust/hub/src/lib.rs`（命令 `login_host`）、`rust/conn/src/dial.rs`（`refuses`，`Outbound` 那条路）
- Test: `rust/hub/src/link.rs` 内单测、`rust/hub/src/hosts.rs` 内单测、`rust/testkit/tests/device_password.rs`（新文件，本任务先放迁移测试）

**Interfaces:**
- Consumes: `rapp_conn::send_hello_with`（Task 1）。
- Produces:
  - hub 命令 `{"cmd":"login_host","id":…,"password":…}` → 成功事件 `{"event":"logged_in","id":…,"name":…}`；失败沿用现有错误事件，文字是 A 的错误（`password required` / `bad password` / …）。
  - `Hub::login_host(&self, id: &str, password: &str) -> Result<Value>`：主机必须已保存（否则 `unknown host`）。先 `first_v2` 走保存的局域网地址（带密码），没人应答且有中继就 `relay_hello`（带密码）。成功后：`remember_fp`、`probe_halt.remove(id)`、`uncache(id)`。
  - `Hosts::clear_password(&self, id: &str) -> Result<bool>`。
  - `is_refusal` 增加 `password required`、`bad password`（探测因此停住）。`rust/conn/src/dial.rs` 的 `refuses` 同样增加这两个，`Outbound` 因此把它当成确定的拒绝（不重试、不报 offline），错误文字原样上抛，界面用 `disconnectWord` 显示「需要密码」/「密码不对」。
  - 「需要密码」不新增 hosts 字段：沿用 presence 事件的 `error`（`{"event":"presence","id","online":false,"error":"password required"}`），探测停住后界面保留最后一次的 error。

要点：
- `Dialer` 增加 `password: Option<Arc<str>>`；`hello()` 用 `send_hello_with(.., self.password.as_deref())`。`first_v2(host, addrs, key, password: Option<&str>)`、`relay_hello(.., password: Option<&str>)` 增加参数。
- `add_host_now`：密码放进新方式的 hello；新方式主机 `Host.password` 存 `""`。新方式被拒且错误是 `password required` / `bad password` 时直接返回该错误，**不**退回 `rapp/1`。
- `add_by_id(id, password)` 同样带密码。
- `establish`：主机 `fp == None` 且 `password` 非空（老主机）时，新方式 hello 带上这个密码；`remember_fp` 记下指纹后调用 `hosts.clear_password`。

- [ ] **Step 1: 写失败的测试**

`dial.rs`：在 `only_definite_answers_are_refusals` 的拒绝列表里加 `"password required"`、`"bad password"`。
`link.rs`：在 `only_definite_refusals_halt_probes` 里加 `assert!(is_refusal(&anyhow!("password required")))`、`assert!(is_refusal(&anyhow!("bad password")))`。
`hosts.rs`：`clear_password_drops_only_the_password`（存 `password:"p"` 的主机，`clear_password` 返回 true，重新 load 后 `password == ""`、其他字段不变；对没有密码的返回 false）。
`rust/testkit/tests/device_password.rs`：`legacy_host_password_is_used_once_then_dropped`：A 用 testkit 服务；B 的 `hosts.json` 预写 `{"id":A,"name":"a","password":PASSWORD,"lan":[a_addr]}`（无 fp），B 有和 A 相同的 key；hub 发一次 `list_apps`；断言成功，B 的 `hosts.json` 里这台的 `fp` 已有、`password == ""`。（此时 A 还没执行新规则，本测试在 Task 3 之后仍须通过。）

- [ ] **Step 2: 跑测试确认失败**

Run: `cd rust && cargo test -p rapp-hub && cargo test -p rapp-testkit --test device_password`
Expected: FAIL（`is_refusal` 断言、`clear_password` 未定义、迁移后密码仍在）。

- [ ] **Step 3: 实现上面的 Interfaces 和要点**

- [ ] **Step 4: 跑测试确认通过**

Run: `cd rust && cargo test -p rapp-conn && cargo test -p rapp-hub && cargo test -p rapp-testkit --test device_password && cargo clippy -p rapp-hub -p rapp-conn --all-targets -- -D warnings`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add rust/hub rust/testkit/tests/device_password.rs
git commit -m "feat(hub): carry the host password in the hello; login_host; drop legacy stored passwords"
```

---

### Task 3: A 执行新规则——放行、限流、改密码踢人

**Files:**
- Create: `rust/service/src/conns.rs`
- Modify: `rust/service/src/peer.rs`（`greet`、`serve_conn`、`serve_device`）、`rust/service/src/relay_link.rs`（`serve_relayed` 的 spawn 处，约 :228）、`rust/service/src/state.rs`（`State` 字段、状态 JSON）、`rust/service/src/lib.rs`（加载 `paired`）、`rust/service/src/ipc.rs`（`set_password`）、`rust/conn/src/hello.rs`（删旧 `hello_server`，`hello_server_gated` 改名为 `hello_server`）
- Modify（修旧测试）：`rust/testkit/tests/common/mod.rs`、`rust/testkit/tests/*.rs`、`rust/hub/tests/*.rs`、`rust/conn/tests/trust.rs`
- Test: `rust/testkit/tests/device_password.rs`

**Interfaces:**
- Consumes: Task 1 全部；Task 2 的 `login_host`。
- Produces:
  - `State` 新增 `pub tries: rapp_conn::Tries`、`pub conns: crate::conns::Conns`。
  - `Conns`：`add_quic(&self, c: &quinn::Connection)`、`add_task(&self, h: tokio::task::AbortHandle)`、`close_all(&self) -> usize`（QUIC 用 `close(3u32.into(), b"password changed")`，任务用 `abort()`；返回关闭数）。添加时顺手剔除已关闭的连接（`close_reason().is_some()`）和已结束的任务（`is_finished()`）。
  - 服务状态 JSON（`state.rs` 约 :267）新增 `"paired_unreadable": bool`。
  - 日志事件：`password_changed {closed, cleared}`；`trust` 的 `result` 新增 `logged_in`；拒绝仍是 `result:"refused"` 加 `reason`。

要点：
- `greet` 用 `Door { password: &cfg.password, tries: &state.tries, wrong_delay: Duration::from_secs(1) }`（先 clone 密码，不要跨 await 持锁）。
- `lib.rs` 读 `paired.json` 失败时用 `Paired::broken(&opts.home)`，事件 `paired_error` 照旧。
- `serve_conn`（`rapp/1`，通过认证后）和 `serve_device`（hello 通过后）调用 `state.conns.add_quic(&conn)`；`relay_link.rs` 在 `tokio::spawn(serve_relayed(..))` 处 `state.conns.add_task(handle.abort_handle())`。
- `set_password`：新旧相同 → `ok({})`，什么都不做；不同 → 保存配置 → `state.paired.clear()`（记下清掉的条数）→ `state.conns.close_all()` → 事件 `password_changed` → `notify`。
- 修旧测试的规则：B 设备第一次走新方式进 A 的地方都要带密码。testkit `hello_and_send` 改用 `send_hello_with(.., Some(PASSWORD))`；hub 的 `add_host` 调用加 `"password": PASSWORD`；预写了 B 的 `hosts.json`（带 fp）却没经过 `add_host` 的测试，在 A 的 home 里先用 `rapp_conn::Paired::load(a_home)?.add(&b_fp, "test-b")` 登记。专测「密钥不同被拒」的测试保持原断言。

- [ ] **Step 1: 写失败的测试**（`rust/testkit/tests/device_password.rs`，A = testkit 服务，B = testkit hub 或 `dial2` + `hello_and_send` 变体，同一把 key）

- `new_device_needs_password`：hub `add_host {id}` 不带密码 → 错误含 `password required`；带错密码 → `bad password`；带 `PASSWORD` → `host_added`，A 的 `paired.json` 含 B 的指纹，`trust` 事件 `result == "logged_in"`。
- `paired_device_needs_no_password`：A 的 `paired.json` 预先登记 B 指纹；B 直连（不带密码）和走中继（`RelayRig`）都能 `list_apps`。
- `password_change_kicks_and_clears`：B 已登录、直连持有链接；IPC `set_password` 新值 → B 的 QUIC 连接关闭原因含 `password changed`；`paired.json` 为 `[]`；B 再请求 → `password required`；日志 `password_changed` 的 `closed >= 1`、`cleared == 1`。
- `password_change_ends_relayed_channel`：B 经 `RelayRig` 开一个 `mux` 通道并在其上开一个长请求（`watch_terms` 或 `forward`）；改密码后该子流在 5 秒内结束。
- `same_password_kicks_nobody`：IPC `set_password` 原值 → B 的连接仍可用，`paired.json` 不变，无 `password_changed` 事件。
- `lockout_spares_paired_devices`：设备 C 连错 10 次（每次 1 秒，可接受）后，C 用正确密码仍得 `bad password`；已登录的 B 照常 `list_apps`。
- `refused_host_halts_probes_and_login_recovers`：hub 有一台已保存主机但 A 名单被清；presence 探测得到 `online:false, error` 含 `password required`；之后 3 个探测周期内 A 只记一条 `trust refused`；`login_host {id, PASSWORD}` → `logged_in`，下一次探测 `online:true`。
- `login_host_over_saved_lan`：主机只用 `ID@IP` 加过，hub 没设中继；A 改密码后 `login_host` 成功。
- `rapp1_password_change_closes`：`direct(ep, a, {"op":"auth","password":PASSWORD})` 建立的连接在改密码后关闭；旧密码再 auth 得 `bad password`。
- `broken_paired_falls_back_to_key`：A 启动前把 `paired.json` 写成 `{nope`；B 带 key 不带密码能进；状态 JSON `paired_unreadable == true`；文件内容未被改写。

- [ ] **Step 2: 跑测试确认失败**

Run: `cd rust && cargo test -p rapp-testkit --test device_password`
Expected: FAIL（A 仍按旧规则放行）。

- [ ] **Step 3: 实现上面的 Interfaces 和要点**

- [ ] **Step 4: 修旧测试，跑全部 Rust 测试**

Run: `cd rust && cargo test --workspace --no-fail-fast 2>&1 | tail -40 && cargo clippy --workspace --all-targets -- -D warnings`
Expected: 全部 PASS（含 Task 2 的迁移测试），clippy 无 warning。负载导致的偶发失败单独重跑确认。

- [ ] **Step 5: Commit**

```bash
git add rust
git commit -m "feat(service): require the device password for new devices; password change clears logins and kicks"
```

---

### Task 4: 界面——需要密码、输入密码、修改密码提示

**Files:**
- Create: `gui/lib/ui/password_prompt.dart`
- Modify: `gui/lib/ui/lifecycle.dart`（`disconnectWord`、`connectionFailureHint`）、`gui/lib/hub_client.dart`（`loginHost`）、`gui/lib/service_client.dart`（`ServiceStatus.pairedUnreadable`）、`gui/lib/ui/main_state.dart`（`loginDevice`）、`gui/lib/ui/devices_tab.dart`（约 :304）、`gui/lib/ui/open_apps_menu.dart`（约 :175）、`gui/lib/ui/stage.dart`（约 :139 断开画面）、`gui/lib/phone/session_view.dart`（约 :198）、`gui/lib/pages/local_section.dart`（`_editPassword`、本机行）
- Test: `gui/test/password_prompt_test.dart`、`gui/test/lifecycle_test.dart`（已有则追加）、`gui/test/local_section_test.dart`（已有则追加）

**Interfaces:**
- Consumes: hub 命令 `login_host` / 事件 `logged_in`（Task 2）；状态字段 `paired_unreadable`（Task 3）。
- Produces:
  - `bool needsPassword(String? raw)`（`lifecycle.dart`）：raw 含 `password required`、`bad password` 或 `password changed`。
  - `disconnectWord`：`password changed` → 「对方改了密码，请重新输入」；`password required` → 「需要密码」；`bad password` 仍是「密码不对」。`password changed` 的判断放在 `bad password` 之前。
  - `connectionFailureHint`：`password required` → 「要输入对方电脑的密码（在那台电脑的「本机」页）」。
  - `HubClient.loginHost(String id, String password) -> Future<void>`：`_request({'cmd':'login_host','id':id,'password':password}, 'logged_in')`。
  - `MainState.loginDevice(String id, String password) -> Future<void>`：调用 `hub.loginHost`，成功后用 `showDevice` 里那次「重新探测」的同一个调用刷新该设备。
  - `Future<void> askDevicePassword(BuildContext context, {required String device, required Future<void> Function(String password) login})`（`password_prompt.dart`）：对话框标题「输入 $device 的密码」，一个 `SecureTextField`（key `device-password`），「确定」「取消」；`login` 抛错时留在对话框，显示 `disconnectWord('$e')`；成功关闭。
- 「输入密码」按钮（key `enter-password`）出现在：设备页错误行（`devices_tab.dart`）、打开应用菜单的离线行（`open_apps_menu.dart`）、断开画面（`stage.dart` 和手机 `session_view.dart`），条件都是 `needsPassword(<该处的原始错误>)`。用现有按钮组件（`RappButton.secondary` 或该处已有的样式）。手机外壳首页卡片（`gui/lib/phone/home_model.dart` 约 :311 的离线卡）若显示离线原因，同样加；若不显示原因则不加。
- `local_section.dart`：`_editPassword` 对话框在输入框下加一行「改了以后，连着这台电脑的设备都会断开，要输新密码才能再连。」；`st.pairedUnreadable` 为 true 时，在「密码」行下加一行强调色文字「已登录设备的记录读不出来，暂时只凭密钥放行」。

- [ ] **Step 1: 写失败的测试**

`lifecycle_test.dart`：
```dart
test('password words', () {
  expect(disconnectWord('password required'), '需要密码');
  expect(disconnectWord('bad password'), '密码不对');
  expect(disconnectWord('connection lost: password changed'), '对方改了密码，请重新输入');
  expect(needsPassword('hello: password required'), isTrue);
  expect(needsPassword('offline'), isFalse);
  expect(connectionFailureHint('password required'), '要输入对方电脑的密码（在那台电脑的「本机」页）');
});
```
`password_prompt_test.dart`：`wrong password stays open`（`login` 第一次抛 `HubException('bad password')` → 对话框仍在、显示「密码不对」；第二次成功 → 对话框关闭，`login` 收到输入的文字）。
`local_section_test.dart`：修改密码对话框含提示句；`paired_unreadable:true` 时显示警示行。

- [ ] **Step 2: 跑测试确认失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/lifecycle_test.dart test/password_prompt_test.dart test/local_section_test.dart`
Expected: FAIL。

- [ ] **Step 3: 实现上面的 Interfaces**

- [ ] **Step 4: 跑测试确认通过**

Run: `cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test`
Expected: analyze 无问题，全部 PASS。`git checkout gui/pubspec.lock`（若被改）。

- [ ] **Step 5: Commit**

```bash
git add gui
git commit -m "feat(gui): 需要密码 + 输入密码 dialog; 修改密码 warns that devices are disconnected"
```

---

### Task 5: 收尾——实机检查清单与完整门禁

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1: 在 `tasks/todo.md` 加一节「被控端密码登录」实机检查**

至少包括：① 新手机加电脑要密码，输错提示「密码不对」；② 升级后已连过的设备不用输；③ 电脑上改密码，iPhone/安卓/另一台 Mac 立刻断开并显示「需要密码」或「对方改了密码，请重新输入」，输新密码后恢复；④ 原样确认「修改密码」不断任何人；⑤ 端口共享在改密码后设备名暂时为空、重新登录后恢复；⑥ 只用 `ID@IP` 加的主机能「输入密码」登录。

- [ ] **Step 2: 完整门禁**

Run: `swift build && swift test`、`cd rust && cargo test --workspace --no-fail-fast && cargo clippy --workspace --all-targets -- -D warnings`、`cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test`
Expected: 全部通过。

- [ ] **Step 3: Commit**

```bash
git add tasks/todo.md
git commit -m "docs(todo): 被控端密码登录实机检查"
```
