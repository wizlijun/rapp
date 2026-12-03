# rApp 多账户（macOS 一期）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 一台 Mac 上几个系统账户各自的 rApp 能同时运行：端口成对顺移并记住、补单实例保护（§3、§6.1）；账户不在屏幕上时只能看、不发键鼠（§4、§5）；升级不打架（§6.2）。

**Architecture:** 三段，各自一个 worktree 分支、各自合并：
1. `feat/multi-account-ports`（`.worktrees/ma-ports`）：Rust 服务的端口顺移、`local/ports.json`、macOS 单实例、中心服务换端口、默认设备名；CLI / 测试工具 / GUI 读 `ports.json`；文档。**设计稿和两份上游文档在这一段里提交。**
2. `feat/multi-account-screen`（`.worktrees/ma-screen`）：`rapp-host`（Swift）判断自己在不在屏幕上，不在就拦住全部输入、解锁、锁屏，并持续告诉控制端；键鼠改走按会话的入口；GUI 收到后置灰、出提示。
3. `feat/multi-account-upgrade`（`.worktrees/ma-upgrade`）：应用不归自己时不升级、本机页写「由安装 rApp 的账户升级」；磁盘上的版本变了就等空闲重启。

**Tech Stack:** Rust（tokio、quinn）、Swift（CoreGraphics / AppKit）、Flutter/Dart。

**Spec:** `docs/superpowers/specs/2026-12-03-rapp-multi-account-design.md`（下文 § 都指它）。上游：`2026-12-02-rapp-macos-multi-user-research.md`、`2026-12-03-rapp-shared-host-macos-spec-check.md`。

## Global Constraints

- **只改 macOS 的行为，Windows、Linux 一个字节的行为都不变。** 新行为一律放在 `#[cfg(target_os = "macos")]` 里（Rust）、只在 `Sources/`（macOS 专用）里（Swift）、或在 Dart 里只对 macOS 被控端发来的东西起作用 / 用 `Platform.isMacOS` 挡住。不碰 `cfg(windows)`、`rust/host-windows/`、`rust/svc-windows/`、`rust/host-linux/`、`rust/client-gtk/`。
- **不动协议版本。** 理由：新加消息类型要把版本从 16 升到 17，而 `host-core` 的版本取自 `client-core::VERSION`，Windows 被控端和 Linux 客户端会跟着变（老客户端连不上），违反上一条。改用现成的 `inputBlocked(by:)`，保留字 `"other user"`（仓库已有先例：Windows 的 `elevated`、`sas`，见 `gui/lib/ui/main_state.dart` 的 `inputBlockedHint`）。
- 单账户的 Mac：端口还是 22028 / 22029 / 8102，没有 `port_shifted`。
- §7（系统方式）、§9（强制接管等）不做。`scripts/probe-screen-turn/` 不动、不提交。
- 提交只按路径 `git add <路径>`；主 checkout 里用户有很多未提交改动，不要 `git add -A/-u/.`、`stash`、`checkout`、`restore`、`reset`（`tasks/lessons.md`）。
- 不改版本号、不打 tag、不推（`CLAUDE.md`「合并与发版」）。合并：分支上先 `git merge main`，再在 main 上 `git merge --no-ff <branch>`，信息 `merge: <中文说明>（<branch>）`。
- 新 Rust 文件只用 `rustfmt --edition 2021 --config max_width=120,use_small_heuristics=Max <新文件>` 格式化，不跑 `cargo fmt --all`。
- 界面文字（逐字）：提示「别的用户正在用这台电脑的屏幕，现在只能看」；升级行「由安装 rApp 的账户升级」。
- 门禁（每段合并前，在该 worktree 里）：`cargo test -p <改过的 crate>`、`cargo clippy --workspace --all-targets -- -D warnings`；改了 Swift 跑 `./scripts/check.sh`（末行 `EXIT=0`）；改了 Dart 跑 `cd gui && flutter analyze && flutter test`。

## Review Focus

1. `local/ports.json` 是别的账户、或上次留下的旧端口：GUI / CLI 连过去要么没人听、要么口令不对，都要显示“服务没在运行”，不能卡住或崩。→ Task 1.4 的 Dart 测试“ports.json 指向没人听的端口时 status 为 null”。
2. `service.json` 里 `port: 0`（测试在用）：0 那个端口不顺移，另一个照常顺移；`ports.json` 写实际端口。→ Task 1.1 的表测试。
3. 加了 `P+2k` 溢出 65535：跳过那一组，不 panic。→ Task 1.1 的表测试。
4. 后台会话 `CGSSessionScreenIsLocked` 可能也是 true：不能因此走“等解锁”（没画面）、也不能让控制端弹解锁、自动打密码。→ Task 2.1 的 `lockedHere` 表测试。
5. 刚切回屏幕：最多 3 秒内控制端还是置灰；被控端那边已经放行。可以接受，但不能永远置灰。→ Task 2.3 的 Dart 测试“3 秒没有 other user 就恢复”。

---

## 段一：端口（`feat/multi-account-ports`）

### Task 1.0：提交设计稿和上游文档

**Files:** `docs/superpowers/specs/2026-12-03-rapp-multi-account-design.md`、`docs/superpowers/specs/2026-12-02-rapp-macos-multi-user-research.md`、`docs/superpowers/specs/2026-12-03-rapp-shared-host-macos-spec-check.md`、本计划。

- [ ] 从主 checkout 拷进 worktree（主 checkout 里它们是未跟踪文件），`git add` 这四个路径，提交 `docs(spec): 多账户设计稿、上游调研与规范对照、实施计划`。
- [ ] 设计稿开头的状态行改成“实施中，计划见 …”；§4.2 那条“加一条状态消息”后面注一句：实施改用 `inputBlocked("other user")`，理由见本计划 Global Constraints。

### Task 1.1：端口顺移的纯函数（`rust/service/src/ports.rs`，新文件）

**Interfaces — Produces:**
- `pub const GROUPS: u16 = 16;`
- `pub fn candidates(base: (u16, u16), last: Option<(u16, u16)>) -> Vec<(u16, u16)>`：第 k 组 = 把 base 里**非 0** 的那个加 `2k`（0 保持 0），k = 0…15，溢出的组跳过；`last` 恰是其中某一组时排第一，其余按 k 顺序、去重。
- `pub fn shift_of(base: (u16, u16), got: (u16, u16)) -> u16`：实际用的是第几组（日志、§6.1 用），不在表里返回 0。
- `pub fn read(home: &Path) -> Option<(u16, u16)>`：读 `home/ports.json` 的 `{"port":…,"ipc_port":…}`，读不懂就 None。
- `pub fn write(home: &Path, got: (u16, u16)) -> anyhow::Result<()>`：`rapp_net::config::write_json`（已是 0600 + 临时文件改名）。
- `pub const FILE: &str = "ports.json";`

整个模块 `#[cfg(target_os = "macos")]`，在 `lib.rs` 里 `#[cfg(target_os = "macos")] pub mod ports;`。

- [ ] 表测试 `candidates_*`：`(22028,22029), None` → 第一组 `(22028,22029)`、第二组 `(22030,22031)`、共 16 组、最后 `(22058,22059)`；`last=Some((22030,22031))` → 第一组是它，`(22028,22029)` 第二；`last=Some((22031,22032))`（不在表里）→ 忽略；`(0,22029)` → `(0,22029),(0,22031)…`；`(65534,65535)` → 只有一组；`(0,0)` → 只有 `(0,0)`。
- [ ] `shift_of` 测试：`(22030,22031)` → 1；`(22028,22029)` → 0。
- [ ] `read`/`write` 往返测试，权限 0600，坏 JSON → None。
- [ ] 跑 `cargo test -p rapp-service ports`，先红后绿。

### Task 1.2：服务按候选组绑定、写 `ports.json`、记 `port_shifted`

**Files:** `rust/service/src/lib.rs:321-348`（以及 prelogin 那条路里绑 UDP 的地方）。

**Interfaces — Consumes:** Task 1.1。**Produces:** `Service` 上新字段 `pub shifted: u16`（非 macOS 恒为 0）。

- [ ] macOS：对 `candidates(base, ports::read(&opts.home))` 逐组试：先绑 UDP（`quinn::Endpoint::server`），再绑 TCP `127.0.0.1`；任一个 AddrInUse 就都放掉试下一组；别的错误照旧直接返回。全部占用：`bail!("UDP {p0}–{pN} / TCP {i0}–{iN} 都被占用")`。成功后 `ports::write`；`shift_of > 0` 时 `log.event(Info, "port_shifted", json!({"want": [P, I], "port": port, "ipc_port": ipc_port}))`。
- [ ] 非 macOS：原样保留 321、345-348 四行（放进 `#[cfg(not(target_os = "macos"))]` 分支），不改一个字。
- [ ] prelogin（`start_prelogin_inner`）在 macOS 上同样按 `candidates` 只试 UDP 分量，**不写** `ports.json`。
- [ ] 集成测试（`rust/service/tests/` 里已有的起服务方式，`#[cfg(target_os = "macos")]`）：先占住 `P`（UDP）→ 服务起在 `(P+2, I+2)`，`ports.json` 内容对、`service.log` 有 `port_shifted`；再起一次（前一个已停）且 `P` 已空 → 仍用 `(P+2, I+2)`（记住）。测试端口用临时空闲端口做 base，不用 22028 段。
- [ ] `cargo test -p rapp-service` 绿。

### Task 1.3：macOS 单实例

**Files:** `rust/service/src/instance.rs`、`rust/service/src/main.rs:15-16,36-60`。

- [ ] `#[cfg(target_os = "macos")] pub fn acquire(prelogin: bool) -> io::Result<Option<std::fs::File>>`：在本用户私有临时目录（`libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, …)`，取不到就 Err）下开 `com.rapp.service.lock`（prelogin 用 `com.rapp.service.prelogin.lock`），`O_CLOEXEC`，`flock(LOCK_EX | LOCK_NB)`；`EWOULDBLOCK` → `Ok(None)`。进程死了锁自动放。**实施时改为每个用户、每个数据根一把锁**（文件名带数据根的 FNV-1a 散列）：`scripts/e2e-local.py`、`scripts/lib/rig.py` 用自己的 `RAPP_HOME` 在真服务旁边再起一份，按用户锁会把它们挡掉；同一个数据根（同一个设备 ID）仍然只许一份。
- [ ] `main.rs`：`mod instance` 的 cfg 加上 macOS；加一段 `#[cfg(target_os = "macos")]` 的 acquire，和 Linux 那段同样的三种结果、同样的话（“already running for this user”），位置在数据目录准备之前（即试端口之前）。Linux、Windows 那两段不动。
- [ ] 测试 `ownership_is_exclusive_and_released_on_drop` 的 macOS 版（用带 pid 的测试文件名）。

### Task 1.4：读端口的三处

**Files:** `rust/cli/src/ipc.rs:22-31`、`rust/testkit/src/bin/measure_forward.rs:16-24`、`gui/lib/service_client.dart:17,369-378,460-949`、`gui/lib/main.dart:91`。

- [ ] CLI、measure-forward：`ipc_port(local)` 先读 `local/ports.json` 的 `ipc_port`（非 0），再 `service.json`，再 22029。CLI 加单元测试（tempdir：只有 service.json → 用它；两个都有 → ports.json 赢；都没有 → 22029）。
- [ ] Dart：新增 `int Function() ipcPortReader(String Function() localDir)`：读 `ports.json` 的 `ipc_port`（1–65535），读不到 → `22029`。**不**读 `service.json`：今天 GUI 不读它，Windows/Linux 上加进来就是行为变化；macOS 上服务起来就写 `ports.json`，用不着它（偏离 §3.3 的理由，写进提交信息）。
- [ ] `ServiceMonitor`：`port` 保留给测试（`int? port`），新增 `int Function()? readPort`；每次连接都取 `port ?? readPort?.call() ?? 22029`。`servicePort` 常量改名 `defaultIpcPort`（只作兜底）。`main.dart` 传 `readPort: ipcPortReader(() => (mainState?.data ?? data).localDir)`。
- [ ] Dart 测试：`ipcPortReader` 三种情况；`ports.json` 指向没人听的端口时 `ServiceMonitor.status` 保持 null、`running == false`（Review Focus 1）。

### Task 1.5：中心服务换端口（`rust/service/src/companion.rs`）

- [ ] 纯函数 `#[cfg(target_os = "macos")] fn next_center_port(tried: u16, first: u16) -> Option<u16>`：`tried + 1`，超过 `first + 15`（8102 → 8117）返回 None；表测试。
- [ ] `#[cfg(target_os = "macos")] async fn held_by_me(port: u16) -> bool`：跑 `lsof -nP -a -u <本 uid> -iTCP:<port> -sTCP:LISTEN -t`，有输出就是本账户自己的（非 root 的 lsof 本来就看不到别的账户的进程）；解析输出的部分写成纯函数加测试。
- [ ] `supervise`：`run_once` 回 `Failed("port taken", …)` 时（macOS）：`held_by_me(port)` 为 false 且 `next_center_port` 有值 → 立刻用新端口再起（不等 backoff，不算 fails）；为 true → 照今天报「端口 … 被占用」。全占满：「端口 8102–8117 都被占用」。起成功且端口不是 `services.json` 里原来的 → 写回 `center.port`（用这个文件现有的保存函数），`log.event(Info, "center_port_shifted", …)`。`take_back` 用当次实际端口。
- [ ] 测试：用假的 `rapp-center`（测试里已有的做法）占住 base 端口，断言起在 base+1、`services.json` 里 `center.port` 改了。非 macOS 的代码路径不变。

### Task 1.6：默认设备名（§6.1）

**Files:** `rust/service/src/config.rs`、`rust/service/src/lib.rs`（绑定之后、`let name = cfg.name.clone()` 之前）。

- [ ] `Config` 加 `#[serde(skip)] pub name_defaulted: bool`，`load_or_init` 填了主机名时置 true。
- [ ] 纯函数 `pub fn default_name(host: &str, user: &str, shifted: bool) -> String`：`shifted && !user.is_empty()` → `"{host}-{user}"`，否则 `host`；表测试。
- [ ] macOS：`name_defaulted && shifted > 0` → `cfg.name = default_name(hostname(), 账户短名, true)`、`cfg.save`。账户短名：`libc::getpwuid(geteuid())` 的 `pw_name`，取不到就 `$USER`。

### Task 1.7：本机页显示实际端口（§3.5）

- [ ] 找到本机页设备 ID 那一行（`gui/lib/ui/` 下显示 `status.id` 的地方），`Platform.isMacOS && status.port != 22028` 时在 ID 后面接 `:端口`；widget 测试一条。

### Task 1.8：文档与待办

- [ ] `docs/superpowers/specs/2026-11-13-rapp-config-reference.md`：`port`、`ipc_port`（:86-87）、`center.port`（:233）注明“macOS 上被占会顺移，实际值见 `local/ports.json` / 写回 `services.json`”；新增 `local/ports.json` 一行；`RAPP_LOCAL`（:403）改成先读 `ports.json`；:420 的测试端口规则加“macOS 上 22028–22059、8102–8117”。
- [ ] README.md、README.zh-CN.md 各加一小节技巧（§3.7 草稿，按 `CLAUDE.md`「写给用户看的文字」）；`website/index.html` 有合适的段落就加，没有就在 `tasks/todo.md` 记一条。
- [ ] `tasks/todo.md` 加「多账户实机检查（§8）」整节，12 项逐字照 §8，每项注明归哪一段；加一条“申请 Persistent Content Capture（§10，用户做）”。
- [ ] 门禁 → 合并。

## 段二：不在屏幕上与键鼠（`feat/multi-account-screen`）

### Task 2.1：在不在屏幕上的判断（RappCore，纯函数）

**Files:** `Sources/RappCore/Clipboard.swift`（和 `screenLocked` 放一起）或新 `Sources/RappCore/Console.swift`；`Tests/RappCoreTests/`。

**Produces:**
- `public func onConsole(_ session: [String: Any]?) -> Bool`：`session?["kCGSSessionOnConsoleKey"] as? Bool ?? true`（拿不到当在屏幕上：单账户行为不变）。
- `public func lockedHere(_ session: [String: Any]?) -> Bool`：`screenLocked(session) && onConsole(session)`。
- `public let otherUserBy = "other user"`。

- [ ] 表测试：空字典 → onConsole true；`false` → false；锁着且不在屏幕上 → `lockedHere` false（Review Focus 4）；锁着且在屏幕上 → true。测试里核对字面量等于 `kCGSessionOnConsoleKey as String`。

### Task 2.2：`rapp-host` 的一处检查与拦截

**Files:** 新 `Sources/rapp-host/ConsoleWatcher.swift`；`Server.swift`、`InputInjector.swift`、`Paster.swift`、`UnlockTyper.swift`、`ScreenLocker.swift`；`rust/host-core/PORTING.md`（对照表行号与摘要）。

**Produces:** `enum Console { static func here() -> Bool }`（读一次 `CGSessionCopyCurrentDictionary`，调 `onConsole`）；`final class ConsoleWatcher`：订阅 `NSWorkspace.sessionDidResignActiveNotification` / `sessionDidBecomeActiveNotification`，另每秒核对一次，变了就回调 `onChange(Bool)`。

- [ ] `Server.handle`：在现有 yield 闸门那一组消息（:445）里，`!Console.here()` 时除 `setStream`、`setView` 以外一律丢弃；回 `inputBlocked(by: otherUserBy)`（每秒最多一次）；`paste` 另回 `pasted(seq, error: "别的用户正在用这台电脑的屏幕，现在只能看")`；`unlock` 不打字。
- [ ] 会话开始（hello 之后）起 `ConsoleWatcher`；不在屏幕上期间**每秒**发一次 `inputBlocked(by: otherUserBy)`（控制端靠它维持“只能看”），状态变化时 `output.log("session left the screen"/"session is on the screen")`。
- [ ] `sendLocked`、`startCapture` 的“等解锁”、`waitForUnlock` 的轮询、`unlock` 的判断里，`screenLocked(...)` 换成 `lockedHere(...)`（Review Focus 4）。
- [ ] `InputInjector`、`Paster`：所有 `post(tap: .cghidEventTap)` 收进一个 `postHere(_ event: CGEvent)`：`guard Console.here() else { return }`，然后 `post(tap: .cgSessionEventTap)`。`Paster` 的事件源 `.hidSystemState` 改 `.combinedSessionState`。
- [ ] `UnlockTyper.type` 开头 `guard Console.here() else { return }`，每次 post 前也查；**入口不换**（`.cghidEventTap`）。
- [ ] `ScreenLocker.lock`：`!Console.here()` → `.failed("别的用户正在用这台电脑的屏幕，这次不锁")`，不调私有入口。
- [ ] `PORTING.md`：改到的 `Server.swift` / `InputInjector.swift` / `Paster.swift` 行号区间更新；加一句“不在屏幕上的拦截只在 macOS，host-core 不跟（Windows 用 `SessionDisconnected`）”。
- [ ] `./scripts/check.sh` 末行 `EXIT=0`。

### Task 2.3：控制端（Dart）

**Files:** `gui/lib/embed/remote_session.dart`、`gui/lib/ui/main_state.dart`（`InputBlockedEvent` 处理 :3238、:3284；`inputBlockedHint` :7828；`sendBlocked`）、卡片和舞台上显示“锁着”的那处、对应测试。

**Produces:** `RemoteSession.otherUserAt`（`DateTime?`）、`bool get viewOnly`（3 秒内收到过 `other user`）；常量 `otherUserViewOnlyText = '别的用户正在用这台电脑的屏幕，现在只能看'`、`otherUserQuiet = Duration(seconds: 3)`。

- [ ] `InputBlockedEvent` 且 `by == 'other user'`：记 `otherUserAt`，不走 `_showBlocked` 的短提示；起/续一个 3 秒的计时器，到时没有新的就清掉、`notifyListeners`。
- [ ] 舞台上方提示条用 `otherUserViewOnlyText`（和锁屏提示同一处 banner 机制）；`sendBlocked` 对 `viewOnly` 的会话为 true，输入区、快捷区置灰；舞台上点、拖、滚、键都不发。
- [ ] 卡片在显示“锁着”的同一位置标出（同一文案的短版由现有样式决定）。
- [ ] `inputBlockedHint('other user')` 返回 `otherUserViewOnlyText`（别处兜底）。
- [ ] 测试：收到 `other user` → `viewOnly` true、banner 文案逐字；3 秒没有新的 → false（Review Focus 5，用 fake clock / `fakeAsync`）；`viewOnly` 时 `sendBlocked` true；其他 `by` 照旧短提示。
- [ ] `flutter analyze && flutter test` 绿 → 门禁 → 合并（先合段一）。

## 段三：升级（`feat/multi-account-upgrade`）

### Task 3.1：应用不归自己时不升级

**Files:** `rust/service/src/update.rs`（`run`、`status_json`、`check_now`、`apply`）、`gui/lib/update.dart`、测试。

- [ ] `#[cfg(target_os = "macos")] fn can_replace(bundle: &Path) -> bool`：`libc::access(bundle, W_OK) == 0 && libc::access(bundle.parent(), W_OK) == 0`。服务启动时算一次存进 `State` 的更新状态。
- [ ] 不能替换时：定时检查、自动安装、`check_now`、`apply`、`rollback` 都不做（后三个回 `{"ok": false, "error": "not owner", …}`），`status_json` 加 `"by_installer": true`。非 macOS 永远不出这个字段。
- [ ] `update.dart`：`by_installer == true` → 行文「由安装 rApp 的账户升级」、没有按钮；测试一条。

### Task 3.2：磁盘上的版本变了，空闲时重启

- [ ] 纯函数 `fn disk_differs(disk: Option<&str>, running: &str) -> bool`（用 `rapp_update::canonical_version` 比，读不到不算变）；表测试。
- [ ] macOS：每 `idle_poll`（60 s）读 `<bundle>/Contents/Info.plist` 的 `CFBundleShortVersionString`（`plutil -extract … raw -o -`，或仓库里已有的读法）；变了且现有的“没人在用”判断（`auto_busy` 回 None）成立 → `log.event(Info, "restart_for_disk_version", …)`，发 `state.restart`（与自己装完后的重启同一路径，launchd 拉起新版）。不论能不能替换都做。
- [ ] 测试：用 `UpdateOpts` 的假 bundle 目录改 Info.plist，断言空闲时触发重启、忙时不触发。
- [ ] 门禁 → 合并（在段一、段二之后）。

## 合并后

- [ ] 三段都合并后删掉三个 worktree 和分支。
- [ ] `tasks/todo.md` 的 §8 那节保持未勾选，等用户找第二个账户实机过。
