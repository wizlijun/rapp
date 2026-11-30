# rApp macOS 系统级服务 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** macOS 上加一个 root LaunchDaemon（`rapp-daemon`）和一份 `[LoginWindow, Aqua]` 的系统级 LaunchAgent，让 FileVault 关着的 Mac 开机没人登录时就以同一个设备在线、只给整块桌面、能远程登录，登录后交给机主身份的现有服务。

**Architecture:** 新 crate `rust/svc-macos` 出 `rapp-daemon`，两种运行方式：`daemon`（root 常驻：机主、状态表、本机 socket、监督 `rapp-service --prelogin`、升级）和 `agent`（登录窗口里当“起 `rapp-host` 的手”；机主的 Aqua 会话里 `exec` 成 `rapp-service --resident system`；别的用户退出）。`rapp-service` 复用 Windows 已有的 `--prelogin`、`HostSpawner`、`Switcher`、`Resident`，只加 macOS 的实现。整个新方式在最后一个任务之前不装到用户机器上（`INSTALL_LEVEL` 保持 1）。

**Tech Stack:** Rust（tokio、serde_json、libc 的 `SCM_RIGHTS` / `getpeereid` / `LOCAL_PEERPID`）、Swift 探针、bash（pkg 脚本）、Dart（界面）。

**Spec:** `docs/superpowers/specs/2026-12-01-rapp-macos-system-service-design.md`（下文“设计 §x”）。

## Global Constraints

- 只在 macOS 编的代码用 `#[cfg(target_os = "macos")]`；`rust/svc-macos` 在别的平台上能编（模块空着或只有纯函数），`cargo test --workspace` 在 Linux 上不能坏。
- 路径常量（全部写在 `rust/svc-macos/src/paths.rs`，别处只引用）：
  - `DAEMON_PLIST = "/Library/LaunchDaemons/com.rapp.daemon.plist"`，label `com.rapp.daemon`
  - `AGENT_PLIST = "/Library/LaunchAgents/com.rapp.service.plist"`，label `com.rapp.service`
  - `SUPPORT_DIR = "/Library/Application Support/rapp"`；其中 `owner`、`update-url`、`previous/`、`install-level`
  - `LOG_DIR = "/Library/Logs/rapp"`
  - `SOCK = "/var/run/rapp/daemon.sock"`（测试用环境变量 `RAPP_DAEMON_SOCK` 覆盖）
  - `APP = "/Applications/rapp.app"`
- 时间常量：登录前实例退避 1、2、4…最多 60 秒；机主服务断开后等 `HANDOFF_GRACE = 10 s`；`hello` 连接超时 2 秒（`ENOENT` / `ECONNREFUSED` 立即放弃）；`spawn-host` 同时最多 4 个。
- `INSTALL_LEVEL` 和 `scripts/pkg/postinstall` 的 `INSTALL_LEVEL` 保持 `1`，直到 Task 10。Task 10 在实机检查全部通过之前**不做**。
- 不改版本号、不打 tag、不推送（CLAUDE.md）。
- 日志不写密码、输入文字、git 输出。
- 不信消息内容里的身份：谁能做什么只看对端 uid / pid。
- root 起的程序只能是 `APP/Contents/MacOS/` 下的固定名字，用完整路径。
- 用户可见的文案（本机页检查）按 CLAUDE.md「写给用户看的文字」。

## Review Focus

1. 机主在登录窗口被远程登录进去的那一刻，登录前实例还在线 → 同一个 ID 两处在线。期望：机主服务的 `hello` 拿到“好了”之前不连 relay；daemon 回“好了”之前登录前实例已退出。（Task 3、Task 5 的测试）
2. 用户方式的老安装（没有 daemon socket）上新版 `rapp-service` 启动 → 期望和今天一样快，不因为 `hello` 卡住。（Task 5 测试 `hello_absent_socket_is_immediate`）
3. 机主数据根读不到 / 不存在 / 里面的文件是符号链接 → 期望 daemon 记日志、不开登录前实例、不崩溃循环；登录前实例不跟随链接。（Task 1、Task 5 测试）
4. 登录窗口还没出现（没有“手”）时控制端开桌面 → 期望立刻回一个可重试的错，不挂住。（Task 3 测试 `spawn_without_hand_fails_fast`）
5. `owner` 文件缺失、写坏、或者 uid 对应的用户被删了 → 期望 daemon 空转、日志写明，不开登录前实例。（Task 1 测试）

---

## 阶段 P：探针（用户在机器前做）

### Task 0: 登录窗口探针工具包

**Files:**
- Create: `scripts/probe-loginwindow/probe.swift`、`scripts/probe-loginwindow/com.rapp.probe.plist`、`scripts/probe-loginwindow/install.sh`、`scripts/probe-loginwindow/uninstall.sh`、`scripts/probe-loginwindow/README.md`

**Interfaces:** 无（一次性工具，不进 app）。

- [ ] **Step 1:** `probe.swift`（`swiftc -O -o probe probe.swift`），子命令 `loop <秒数>`：每 5 秒一轮，每轮往 `/Library/Logs/rapp-probe/<时间>-<轮次>.json` 写 `{uid, console_user, session: CGSessionCopyCurrentDictionary 的键, sck: {ok, w, h, ms, error}, cg_image: {ok, w, h, error}, display_stream: {ok, fps, error}, input: {posted, moved_to, error}}`，并把 SCK 和 `CGDisplayCreateImage` 拿到的第一帧各存一张 PNG。SCK 用 `SCShareableContent.current` + `SCScreenshotManager.captureImage`；`display_stream` 用 `CGDisplayStream` 跑 2 秒数帧；`input` 用 `CGEventPost(.cghidEventTap)` 把鼠标挪 40 像素再读回 `CGEvent(source:nil).location`。
- [ ] **Step 2:** `com.rapp.probe.plist`：`LimitLoadToSessionType = [LoginWindow, Aqua]`、`RunAtLoad`、`ProgramArguments = [/Library/Application Support/rapp-probe/probe, loop, 90]`、`StandardErrorPath = /Library/Logs/rapp-probe/stderr.log`，不带 `KeepAlive`。
- [ ] **Step 3:** `install.sh`（要 `sudo`）：编译、拷到 `/Library/Application Support/rapp-probe/`、plist 拷到 `/Library/LaunchAgents/`（root:wheel 0644）、建日志目录。`uninstall.sh` 全删。
- [ ] **Step 4:** `README.md` 写用户要做的步骤（中文）：① `sudo scripts/probe-loginwindow/install.sh`；② 菜单栏「切换用户」（或 `/System/Library/CoreServices/Menu\ Extras/User.menu/Contents/Resources/CGSession -suspend`），在登录窗口停 60 秒，期间看鼠标有没有自己挪动；③ 登录回来；④ 告诉代理“好了”。P3 的两种登录窗口样子（用户列表 / 用户名+密码）分别做一次，第二种要先在「用户与群组 → 登录选项」里改。冷启动（P6）要关 FileVault 后重启一次。
- [ ] **Step 5:** 本机先跑一次 Aqua 里的（不需要 sudo：`./probe loop 10`），确认 JSON 和 PNG 正常。
- [ ] **Step 6:** Commit `probe(macos): login-window capture/input probe kit`。

**等用户：** Step 4 的 ②③。结果出来后由代理写进设计 §12 的表（P1、P2、P3、P4），P1 的接口结论定 Task 4 里登录窗口 `rapp-host` 走哪条抓屏路。**P1、P2 都不过就停下来报告用户**；Task 1–3、5–9 不依赖抓屏接口，可以先做。

---

## 阶段 A：不装到用户机器上的代码（可以分次合并）

### Task 1: `rust/svc-macos` 骨架：路径、机主、数据根、状态表

**Files:**
- Create: `rust/svc-macos/Cargo.toml`（`[[bin]] name = "rapp-daemon"`），`src/lib.rs`、`src/main.rs`、`src/paths.rs`、`src/owner.rs`、`src/datadir.rs`、`src/policy.rs`
- Modify: `rust/Cargo.toml`（workspace members、`rapp-svc-macos` 进 `[workspace.dependencies]`）

**Interfaces:**
- Produces:
  - `pub struct Owner { pub uid: u32, pub name: String }`；`pub fn parse_owner(text: &str) -> Option<Owner>`（格式两行 `uid=501` / `name=bruce`，多余行忽略，缺一项为 None）；`pub fn format_owner(o: &Owner) -> String`；`pub fn read_owner(path: &Path) -> Option<Owner>`
  - `pub fn owner_data_root(home: &Path, read: &dyn Fn(&Path) -> Option<String>) -> PathBuf`：先读 `home/Library/Application Support/rapp/data-root`（复用 `rapp_net::config` 里的指针解析，不认 `RAPP_HOME`），否则 `home/rapp`
  - `pub fn home_of(uid: u32) -> Option<PathBuf>`（`getpwuid_r`，cfg unix）
  - `pub enum Console { LoginWindow, Owner, Other }`；`pub enum Want { Off, Prelogin { occupied: bool } }`
  - `pub fn want(owner_session: bool, console: Console, data_readable: bool) -> Want`

- [ ] **Step 1: 写失败的测试**（`policy.rs` 里 `#[cfg(test)]`）

```rust
#[test]
fn want_table() {
    use Console::*;
    assert_eq!(want(false, LoginWindow, true), Want::Prelogin { occupied: false });
    assert_eq!(want(false, Other, true), Want::Prelogin { occupied: true });
    assert_eq!(want(true, Owner, true), Want::Off);
    assert_eq!(want(true, LoginWindow, true), Want::Off); // 机主被快速切换到后台
    assert_eq!(want(true, Other, true), Want::Off);
    assert_eq!(want(false, LoginWindow, false), Want::Off); // 数据根读不到
}
```

`owner.rs`：`parse_owner("uid=501\nname=bruce\n")` → `Some(Owner{501,"bruce"})`；`parse_owner("uid=x\nname=a")`、`parse_owner("")`、`parse_owner("name=a")` → None；`format_owner` 往返。`datadir.rs`：指针文件指向 `/Volumes/x/rapp` 时返回它；没有指针时返回 `home/rapp`；环境里有 `RAPP_HOME` 也不影响（函数不读环境）。

- [ ] **Step 2:** `cargo test -p rapp-svc-macos` → 编译失败。
- [ ] **Step 3:** 实现上面的函数和 `paths.rs` 常量（Global Constraints）；`main.rs` 先只解析 `daemon` / `agent` 两个子命令，其余打印用法退出 2。
- [ ] **Step 4:** `cargo test -p rapp-svc-macos` 全过；`cargo clippy -p rapp-svc-macos -- -D warnings` 无警告。
- [ ] **Step 5:** Commit `feat(svc-macos): crate skeleton, owner file, data root, prelogin policy table`。

### Task 2: 本机 socket：协议、权限、传文件描述符

**Files:**
- Create: `rust/svc-macos/src/proto.rs`、`src/auth.rs`、`src/fdpass.rs`、`src/peer.rs`

**Interfaces:**
- Consumes: Task 1 `Owner`。
- Produces:
  - `#[serde(tag = "cmd", rename_all = "kebab-case")] pub enum Request { Status, Hello, RegisterHand, SpawnHost { args: Vec<String> }, FetchUpdate { version: String }, ApplyUpdate { version: String }, Rollback, SetOwner { name: String } }`
  - `pub struct Response { pub ok: bool, pub error: Option<String>, #[serde(flatten)] pub extra: serde_json::Map<String, Value> }`，一行一个 JSON
  - `pub struct Peer { pub uid: u32, pub pid: i32 }`；`pub fn peer_of(fd: RawFd) -> io::Result<Peer>`（`getpeereid` + `getsockopt(SOL_LOCAL, LOCAL_PEERPID)`，cfg macos）
  - `pub struct AuthCtx { pub owner_uid: Option<u32>, pub prelogin_pid: Option<i32> }`；`pub fn allowed(req: &Request, peer: Peer, ctx: &AuthCtx) -> Result<(), &'static str>`
  - `pub fn send_fds(sock: RawFd, msg: &[u8], fds: &[RawFd]) -> io::Result<()>`；`pub fn recv_fds(sock: RawFd, buf: &mut [u8], max_fds: usize) -> io::Result<(usize, Vec<OwnedFd>)>`（cfg unix）

- [ ] **Step 1: 写失败的测试**

`auth.rs` 表测试 `auth_table`（设计 §6）：`Status` 任何 uid 都行；`Hello` 只有 `uid == owner_uid`，`owner_uid` 为 None 时拒绝；`RegisterHand`、`SetOwner` 只有 uid 0；`SpawnHost` 只有 `pid == prelogin_pid`（uid 0 但 pid 不对也拒绝）且 `args[0]` 不是 `"secure-helper"`、`"daemon"`、`"agent"`；`FetchUpdate` / `ApplyUpdate` / `Rollback` 只有机主 uid，`version` 只许 `[0-9.]+`，否则拒绝。`proto.rs`：`{"cmd":"spawn-host","args":["x"]}` 往返。`fdpass.rs` 测试 `fds_cross_socketpair`：`UnixStream::pair()`，一端发一个 pipe 的写端，另一端收到后写入 `b"hi"`，原 pipe 读端读到 `hi`（这是探针 P7 的单元部分）。

- [ ] **Step 2:** 运行 → 失败。
- [ ] **Step 3:** 实现。`send_fds` / `recv_fds` 用 `libc::sendmsg` / `recvmsg` + `CMSG_*`，收到的描述符设 `FD_CLOEXEC`。
- [ ] **Step 4:** `cargo test -p rapp-svc-macos` 全过，clippy 无警告。
- [ ] **Step 5:** Commit `feat(svc-macos): local socket protocol, peer-credential auth, fd passing`。

### Task 3: daemon 主循环

**Files:**
- Create: `rust/svc-macos/src/daemon.rs`、`src/console.rs`、`src/prelogin_child.rs`、`rust/svc-macos/tests/daemon.rs`
- Modify: `rust/svc-macos/src/main.rs`

**Interfaces:**
- Consumes: Task 1 `want`、`read_owner`、`owner_data_root`、`home_of`；Task 2 全部。
- Produces:
  - `pub trait System: Send + Sync { fn console(&self, owner_uid: u32) -> Console; fn owner_session(&self, owner_uid: u32) -> bool; fn readable(&self, root: &Path) -> bool; }`；生产实现 `MacSystem`：`console` 看 `/dev/console` 的属主 uid（0 或 `loginwindow` 算 `LoginWindow`），`owner_session` 是 `launchctl print gui/<uid>` 退出码为 0
  - `pub struct DaemonOpts { pub sock: PathBuf, pub owner_file: PathBuf, pub service_exe: PathBuf, pub log_dir: PathBuf, pub poll: Duration, pub grace: Duration, pub sys: Arc<dyn System> }`；`pub async fn run(opts: DaemonOpts) -> anyhow::Result<()>`
  - 登录前实例的命令行：`<service_exe> --prelogin [--occupied] --resident system`，环境只有 `RAPP_HOME=<机主数据根>`、`RAPP_LOG_DIR=<log_dir>`、`HOME=/var/root`、`PATH=/usr/bin:/bin:/usr/sbin:/sbin`（`env_clear` 之后设）
  - 手的协议（daemon ↔ 手，同一条连接上）：手发 `register-hand` 后保持连接；daemon 发 `{"spawn":<id>,"args":[...]}`，手回 `{"spawned":<id>,"pid":N}` 并附带 3 个描述符（stdin、stdout、stderr）或 `{"spawned":<id>,"error":"…"}`；手在子进程退出时发 `{"exited":<id>,"code":N|null}`；daemon 发 `{"kill":<id>}` 要手结束它。
  - 对登录前实例回 `spawn-host`：`{"ok":true,"pid":N}` 附 3 个描述符；之后同一条连接上 daemon 转发 `{"exited":…}`，登录前实例关连接即视为要求结束（daemon 发 `kill`）。

- [ ] **Step 1: 写失败的测试**（`tests/daemon.rs`，临时目录里的 socket，假 `System`，假 `service_exe` 是一个把自己的参数和 `RAPP_HOME` 写进文件后 `sleep 3600` 的 sh 脚本）
  - `starts_prelogin_at_login_window`：console=LoginWindow、无机主会话 → 1 秒内假脚本被以 `--prelogin --resident system` 启动，`RAPP_HOME` 是机主数据根。
  - `occupied_when_other_user`：console=Other → 参数带 `--occupied`。
  - `hello_stops_prelogin_before_ok`：登录前实例在跑；以机主 uid 连上发 `hello`（测试里把机主 uid 设成当前进程 uid）→ 收到 `ok` 时假脚本的进程已经不存在。
  - `grace_after_owner_disconnect`：`hello` 之后断开，`owner_session` 仍 true → 15 秒内不起登录前实例；改成 false 后 `grace` 到期才起（测试里 `grace = 300ms`）。
  - `spawn_without_hand_fails_fast`：没有手时登录前实例发 `spawn-host` → 1 秒内回 `ok:false`，`error` 含 `login window not ready`。
  - `spawn_via_hand`：测试自己扮手（同进程 uid 当 0 不行，所以 `AuthCtx` 判断用的“root uid”在测试里可注入：`DaemonOpts` 加 `root_uid: u32`，生产为 0）→ 登录前实例拿到的 stdout 能读到手那边子进程（`echo hi`）的输出。
  - `no_owner_idles`：`owner` 文件缺失 / 写坏 / `home_of` 为 None → 不起登录前实例，日志里有一行 `owner` 原因。
  - `unreadable_root_idles`：`readable` 返回 false → 不起，日志写明数据根路径。
  - `prelogin_backoff`：假脚本立即 `exit 1` → 前三次启动间隔约 1、2、4 秒（测试里退避基数可注入为 50ms）。
- [ ] **Step 2:** `cargo test -p rapp-svc-macos --test daemon` → 失败。
- [ ] **Step 3:** 实现。socket 目录建成 root:wheel 0755（测试里跳过 chown），socket 0666；每个连接先 `peer_of` 再 `allowed`。主循环每 `poll`（生产 1 秒）算一次 `want` 并对齐登录前实例。`hello`：标记机主在线 → 停登录前实例（SIGTERM，2 秒后 SIGKILL）→ 等它退出 → 回 `ok`；连接断开时记下时间，`grace` 之后再按 `want` 算。`main.rs daemon` 用生产参数调 `run`。
- [ ] **Step 4:** 测试全过；clippy 无警告。
- [ ] **Step 5:** Commit `feat(svc-macos): daemon loop — owner watch, prelogin child, hello handoff, spawn relay`。

### Task 4: agent 方式（登录窗口的手 / 机主服务 / 别的用户）

**Files:**
- Create: `rust/svc-macos/src/agent.rs`、`rust/svc-macos/tests/agent.rs`
- Modify: `rust/svc-macos/src/main.rs`

**Interfaces:**
- Consumes: Task 1 `read_owner`；Task 2 `send_fds`；Task 3 手的协议。
- Produces:
  - `pub enum Role { Hand, Service, Other }`；`pub fn role(uid: u32, owner: Option<&Owner>) -> Role`：uid 0 → Hand；`Some(o)` 且 `o.uid == uid` → Service；否则 Other
  - `pub async fn hand(sock: &Path, host_exe: &Path) -> anyhow::Result<()>`：注册后循环处理 `spawn` / `kill`；`args` 原样传给 `host_exe`（只用 `APP/Contents/MacOS/rapp-host` 的完整路径）；同时最多 4 个，多了回 `error: "too many"`；断线后按 1、2、4…最多 60 秒重连
  - `Service`：`execv(APP/Contents/MacOS/rapp-service, ["rapp-service", "--resident", "system"])`，环境原样继承
  - `Other`：日志一行后 `exit(0)`

- [ ] **Step 1: 写失败的测试**：`role_table`（0→Hand；owner 501 且 uid 501→Service；uid 502→Other；无 owner 且 uid 501→Other）。`tests/agent.rs` 的 `hand_spawns_and_reports_exit`：测试扮 daemon，`hand` 连上来，发 `spawn` 让它跑假 `rapp-host`（sh 脚本 `echo $1; exit 3`），收到 3 个描述符，从 stdout 读到参数，随后收到 `{"exited":id,"code":3}`。`hand_caps_at_four`：5 个长跑 spawn，第 5 个回 `too many`。
- [ ] **Step 2:** 运行 → 失败。
- [ ] **Step 3:** 实现。手进程里起 `rapp-host` 用 `std::process::Command`（继承手所在的登录窗口会话，这是能碰到 WindowServer 的原因）。
- [ ] **Step 4:** 测试全过；clippy 无警告。
- [ ] **Step 5:** Commit `feat(svc-macos): agent roles — login-window hand, owner exec, others exit`。

**探针结果接入：** 如果 P1 显示登录窗口里 ScreenCaptureKit 不可用而 `CGDisplayStream` 可用，在本任务里另开一步：`Sources/rapp-host` 的桌面采集在 `getuid() == 0` 时改走 `CGDisplayStream`（新文件 `Sources/rapp-host/DisplayStreamCapture.swift`，接口与现有整屏采集一致），并补 `swift build` 通过。P1 结果没出来时跳过这一步并在 `tasks/todo.md` 记一条。

### Task 5: `rapp-service` 的 macOS 接缝

**Files:**
- Modify: `rust/service/src/supervise.rs`（`parse_args`）、`rust/service/src/prelogin.rs`（`DaemonHostSpawner`）、`rust/service/src/main.rs`、`rust/service/src/lib.rs`、`rust/service/Cargo.toml`（macOS 依赖 `rapp-svc-macos`）、`rust/service/src/config.rs` 或 `rapp_net::config` 的只读加载（不跟随链接）、`rust/hub/src/lib.rs` 注释、`gui/lib/hub_client.dart:145` 注释、`rust/testkit/tests/service.rs`、`docs/superpowers/specs/2026-11-13-rapp-config-reference.md`
- Create: `rust/service/src/daemon_link.rs`

**Interfaces:**
- Consumes: Task 2 `Request`、`recv_fds`；Task 3 `spawn-host` 回答格式。
- Produces:
  - `parse_args(args, windows)`：非 Windows 也接受 `--prelogin`、`--occupied`、`--resident <system|user>`（`--supervised` 仍只在 Windows）；`USAGE_UNIX` 跟着改
  - `#[cfg(target_os = "macos")] pub struct DaemonHostSpawner;` 实现 `HostSpawner`：连 `RAPP_DAEMON_SOCK` 或 `SOCK`，发 `spawn-host`，收 3 个描述符包成 `SpawnedHost`；`wait` 等同一连接上的 `exited`；drop 时关连接
  - `pub async fn hello(sock: &Path, timeout: Duration) -> HelloOutcome`，`pub enum HelloOutcome { Ready, Absent, Refused(String) }`：socket 不存在或拒绝连接 → `Absent`（立即）；超时 → `Absent`，记日志
  - `main.rs`（macOS）：`--prelogin` 时用 `DaemonHostSpawner`，日志目录取 `RAPP_LOG_DIR`；`resident == Some(System) && !prelogin` 时在连 relay 之前 `hello(SOCK, 2s)`

- [ ] **Step 1: 写失败的测试**
  - `supervise.rs`：`parse_args(&["--prelogin","--resident","system"], false)` → `prelogin && resident == Some(System)`；`parse_args(&["--supervised"], false)` → Err。
  - `daemon_link.rs`：`hello_absent_socket_is_immediate`（不存在的路径，`hello` 在 100ms 内回 `Absent`）；`hello_ready`（测试起一个回 `{"ok":true}` 的 socket → `Ready`）；`hello_timeout`（对端不回 → 2 秒后 `Absent`）。
  - `prelogin.rs`：`prelogin_reads_do_not_follow_symlinks`：数据根里 `local/service.json` 是指向别处文件的符号链接 → `Config::load_readonly` 报错（或按缺失处理），不读到链接目标的内容。
  - `peer.rs` 已有 `resident` / `prelogin` 测试（`peer.rs:436-445`）改成不分平台；`rust/testkit/tests/service.rs` 里整个对象相等的那条断言：手动运行（没有 `--resident`）的回答仍然不带这两个键，保持绿。
- [ ] **Step 2:** `cargo test -p rapp-service` → 失败。
- [ ] **Step 3:** 实现。`DaemonHostSpawner` 用 `std::os::unix::net::UnixStream` + Task 2 的 `recv_fds`，描述符转 `tokio::fs::File` / `tokio::net::unix::pipe`。只读加载用 `O_NOFOLLOW` 打开（只在 prelogin 路径上）。注释里“只有 Windows”的说法按设计 §10 改掉。
- [ ] **Step 4:** `cargo test --workspace --no-fail-fast` 全过；`cargo clippy --workspace -- -D warnings` 无警告。
- [ ] **Step 5:** Commit `feat(service): macOS prelogin via rapp-daemon, hello handoff, resident on macOS`。

### Task 6: 升级经 daemon

**Files:**
- Create: `rust/svc-macos/src/update.rs`、`rust/service/src/update_mac.rs`
- Modify: `rust/svc-macos/src/daemon.rs`（接 `fetch-update` / `apply-update` / `rollback`、没人登录时定时查）、`rust/service/src/lib.rs`（`UpdateOpts::system` 在 `resident == Some(System)` 时 `switcher = Some(Arc::new(SocketSwitcher))`，缓存目录不变）

**Interfaces:**
- Consumes: `rapp_update::{fetch, apply::verify, apply::designated, apply::install, apply::previous_app}`；Task 2/3 的 socket。
- Produces:
  - `pub fn update_url(file: &Path) -> String`：`SUPPORT_DIR/update-url` 第一行（去空白，必须 `https://` 或 `http://127.0.0.1`，同 `update.rs` 的 `url_ok`），否则正式地址
  - `pub fn same_signer(current_dr: &str, new_dr: &str) -> bool`：指定要求完全相同才 true
  - daemon：`fetch-update {version}` 下载到 `/Library/Application Support/rapp/cache/update/`（daemon 先确认 `SUPPORT_DIR` 是真目录、属主 root、组和其他人不可写，再自己 `mkdir` 0700 建 `cache`、`update` 并逐级同样检查；符号链接、属主不对、可写都拒绝），校验 sha256 和签名；`apply-update {version}` 用 `apply::install(new_app, APP, SUPPORT_DIR/previous)`，成功后 `launchctl kickstart -k gui/<机主uid>/com.rapp.service`，然后自己 `exit(0)`（launchd 重启）；`rollback` 用 `previous/`。签名不同 → `{"ok":false,"error":"signer changed","code":"manual_install"}`
  - 没人登录时（`want` 为 Prelogin）每小时查一次；机主 `service.json` 只读前 64 KiB、只取 `auto_update` 布尔，缺省按开
  - `SocketSwitcher` 实现 `Switcher`：`status` 用 daemon 的 `status` 回答里的 `update`、`previous`、`update_url`、`version`
- [ ] **Step 1: 写失败的测试**：`update_url_file`（无文件→正式地址；`https://x/latest.json`→它；`http://evil/`→正式地址）；`same_signer_table`；`tests/daemon.rs` 加 `apply_refuses_other_signer`（用 `rapp_update::fake` 的 Runner 让 `designated` 返回不同值 → `code == "manual_install"`，`APP` 指向临时目录里没被动过）、`apply_swaps_and_keeps_previous`（假 Runner，临时目录 → 新 app 就位、旧的在 `previous/`）、`no_login_checks_hourly`（`tick` 注入 200ms，没人登录时调用了 fetch，机主 `auto_update:false` 时没调）。`rust/service` 加 `socket_switcher_status_parses`。
- [ ] **Step 2:** 运行 → 失败。
- [ ] **Step 3:** 实现。`DaemonOpts` 加 `app: PathBuf`、`support_dir: PathBuf`、`runner: Arc<dyn rapp_update::runner::Runner>`、`update_tick: Duration` 供测试注入。
- [ ] **Step 4:** `cargo test --workspace --no-fail-fast`、clippy 全过。
- [ ] **Step 5:** Commit `feat(update): system-mode macOS updates go through rapp-daemon`。

### Task 7: 命令行 `rapp owner`、界面「启动/停止」、本机页检查

**Files:**
- Modify: `rust/cli/src/`（加 `owner` 子命令）、`gui/lib/service_control.dart`、`gui/lib/pages/local_section.dart`（或本机页现有检查所在文件）、`rust/service/src/state.rs`（`status` 里加 `system_checks`）
- Test: `gui/test/service_control_test.dart`、`gui/test/local_section_system_checks_test.dart`（新）、`rust/service` 单测

**Interfaces:**
- Consumes: Task 2 `Request::SetOwner`、`Request::Status`。
- Produces:
  - `rapp owner` 打印机主；`sudo rapp owner <用户名>` 发 `set-owner`（非 root 时提示“要用 sudo”，退出 1）；daemon 校验用户存在后写 `owner`
  - IPC `status` 新增（仅 `resident == system` 时）`"system_checks": {"filevault": bool, "daemon": bool, "data_readable": bool, "autorestart": bool}`：`fdesetup status` 含 `On`、daemon socket 能回 `status`、daemon `status` 里的 `data_readable`、`pmset -g` 的 `autorestart 1`
  - `service_control.dart`：`bool systemInstalled(bool Function(String) exists)` = `/Library/LaunchAgents/com.rapp.service.plist` 存在；为真时 `start` 只 `bootstrap gui/<uid> /Library/LaunchAgents/com.rapp.service.plist`（不写 plist），`stop`/`restart` 不变
  - 本机页文案（不对的才显示，原样）：
    - 「FileVault 开着：重启后要先在这台 Mac 上解锁磁盘，远程连不上」
    - 「后台服务没在运行：到 系统设置 → 通用 → 登录项 里打开 rApp」
    - 「数据放的位置开机后读不到：没登录时连不上这台 Mac」
    - 「停电后不会自动开机：可以在 系统设置 → 能源 里打开」
- [ ] **Step 1: 写失败的测试**：Dart `systemInstalled` 为真时 `start` 的命令列表里没有写文件、bootstrap 路径是 `/Library/LaunchAgents/…`；本机页四条文案各在对应字段为“不对”时出现、全对时一条都没有；`resident != system` 时整块不显示。Rust：`status` 在 `resident == None` 时没有 `system_checks` 键。
- [ ] **Step 2:** 运行 → 失败（`~/development/flutter/bin/flutter test …`）。
- [ ] **Step 3:** 实现。另外 grep 一遍界面里所有用 `resident` 的地方（`gui/lib/` 下 `resident ==` / `deviceResident`），凡是按 `"user"` 隐藏自动锁屏、解锁的，都加上 `os == windows` 条件；各加一条 macOS `resident: user` 时照常显示的测试。
- [ ] **Step 4:** `flutter analyze` 0 问题、`flutter test` 全过；`cargo test --workspace` 过。
- [ ] **Step 5:** Commit `feat(gui,cli): rapp owner, system-mode start/stop, local page system checks`。

### Task 8: 打包、plist、安装脚本（开关关着）

**Files:**
- Create: `scripts/pkg/system/com.rapp.daemon.plist`、`scripts/pkg/system/com.rapp.service.plist`、`scripts/pkg/system-install.sh`
- Modify: `scripts/package-macos.sh`（编 `rapp-daemon`，签名 id `com.rapp.daemon`，加进 `EXPECTED_IDS`；把 `scripts/pkg/system/` 拷进 `Contents/Resources/launchd/`；`RAPP_PKG_SYSTEM=1` 时把 `postinstall` 里的 `SYSTEM_MODE=0` 改成 1 后再打 pkg，文件名加 `-system-test`）、`scripts/pkg/postinstall`、`scripts/uninstall-macos.sh`、`scripts/test-package.sh`

**Interfaces:**
- Produces:
  - plist 内容照设计 §4（参考本机 `/Library/LaunchAgents/com.carriez.RustDesk_server.plist` 的键）：daemon 是 `ProgramArguments = [APP/Contents/MacOS/rapp-daemon, daemon]`、`RunAtLoad`、`KeepAlive true`、`StandardErrorPath = /Library/Logs/rapp/daemon.log`、`AssociatedBundleIdentifiers`；agent 是 `[…/rapp-daemon, agent]`、`LimitLoadToSessionType [LoginWindow, Aqua]`、`RunAtLoad`、`KeepAlive {SuccessfulExit false}`、`ProcessType Interactive`、`AssociatedBundleIdentifiers`，不写 `StandardErrorPath`（两种会话写不同地方，由程序自己开日志：root 写 `LOG_DIR/hand.log`，机主沿用 `~/Library/Logs/rapp/`）
  - `postinstall` 顶部 `SYSTEM_MODE=0`。为 0 时行为和今天逐字一样。为 1 时调 `system-install.sh "$APP" "$USER_NAME"`，它按设计 §9 的 1–8 步做（`chown -R root:wheel`、写 `owner`、停删旧的用户 plist、拷两个 plist、`bootstrap system`、有人登录时 `bootstrap gui/<uid>`、建日志目录、成功才写 install-level），不再 `chown` 给用户
  - `uninstall-macos.sh`：两种安装都能卸（多出 `bootout system/com.rapp.daemon`、删两个 plist、`owner`、`update-url`、`previous/`、`/Library/Logs/rapp/`）
- [ ] **Step 1: 写失败的测试**（`scripts/test-package.sh` 里加）：两个 plist `plutil -lint` 通过；agent plist 的 `LimitLoadToSessionType` 正好是 `LoginWindow`、`Aqua`；`SYSTEM_MODE=0` 的 `postinstall` 和 `main` 上的版本跑在假根目录下产生的文件一样（用现有测试的假根方式）；`SYSTEM_MODE=1` 时假根里出现两个 plist、`owner`，app 没被 `chown` 给用户（测试里把 `chown`、`launchctl` 换成记录调用的假命令）。
- [ ] **Step 2:** `bash scripts/test-package.sh` → 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `bash scripts/test-package.sh` 过；`scripts/package-macos.sh` 能出包（不带 APK 参数的本地测试方式按脚本现有用法），`codesign -dvv` 看到 `rapp-daemon` 的 id 是 `com.rapp.daemon`。
- [ ] **Step 5:** Commit `build(macos): package rapp-daemon and launchd plists; system install behind SYSTEM_MODE (off)`。

### Task 9: 待办、实机检查清单、合并

**Files:**
- Modify: `tasks/todo.md`、设计 §12 的表（填入已有的探针结果）

- [ ] **Step 1:** `tasks/todo.md` 加一节「macOS 系统级服务」：设计 §14 的 1–13 条（每条一个复选框）、探针 P1–P7、用户要做的事（关 FileVault；`sudo` 跑探针；用 `RAPP_PKG_SYSTEM=1` 打的测试包装机；重启前让发版 session 停在两次发版之间）、Task 10 的开关条件。
- [ ] **Step 2:** 完整门禁：`swift build`、`swift test`、`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace -- -D warnings`、`flutter analyze`、`flutter test`。
- [ ] **Step 3:** `git merge main` 到分支，解冲突，再跑一次 Step 2。
- [ ] **Step 4:** 在 `/Users/bruce/git/rapp` 的 `main` 上 `git merge --no-ff feat/macos-daemon -m "merge: macOS 系统级服务（daemon + 登录窗口），先不启用（feat/macos-daemon）"`。合并前确认 `INSTALL_LEVEL` 仍是 1、`SYSTEM_MODE=0`。

---

## 阶段 B：开关（实机检查全部通过之后才做）

### Task 10: 启用系统方式

**前提：** `tasks/todo.md` 里设计 §14 的 1–13 条全部打勾，P1–P7 有结论。

**Files:**
- Modify: `scripts/pkg/postinstall`（`SYSTEM_MODE=1`、`INSTALL_LEVEL=2`）、`rust/update/src/lib.rs:39`（`INSTALL_LEVEL = 2`）、`scripts/test-package.sh`（默认按 1 断言）

- [ ] **Step 1:** 改 `scripts/test-package.sh` 的默认断言 → 运行失败。
- [ ] **Step 2:** 改两处常量 → 测试通过；完整门禁通过。
- [ ] **Step 3:** Commit `feat(macos): install as system service (install level 2)`，合并到本机 `main`。发版说明由发版 session 写；这里在 `tasks/todo.md` 给它留一句要点：“重启后不用登录也能连上这台 Mac；更新后需要重新安装一次；要先关掉 FileVault”。
