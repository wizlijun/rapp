# 会话列表「看一眼」：没打开的串流会话也显示工作状态（设计）

日期：2026-12-02。状态：**macOS、Windows 已实现**（main 109b4272、a19f39e0，0.15.113 / 0.15.114 起），**Linux 被控端未实现**（§6）。本稿是补写的规格：先有代码，再按代码和用户的要求把约定写下来；代码里注释写的「peek spec」就是这份。和代码不一致时，以本稿为准去改代码。

相关：状态规则（`2026-11-25-rapp-app-state-rules-design.md`）、会话标注（`2026-11-26-rapp-session-labels-design.md`，「没有打开」的标签卡片）、中心服务同步（`2026-12-02-rapp-center-sync-design.md`，「别处开着」的卡片）。

## 0. 用户的要求（原话，2026-12-02；语音转写，错字已改）

| # | 要求 |
|---|---|
| P1 | 「顶部当前会话的下拉列表里面有大量的在等待连接的那种状态，导致很多会话的当前的工作状态无法显示」 |
| P2 | 「弄一个机制，让它在刷新的时候全部自动地去查一遍，去连一下这个状态，然后回来，但是不要影响其他的机器打开抢占的那种情况」 |
| P3 | 「对那种串流的终端，如果其他的设备在用的时候，你就应该在上面显示其他的设备在用」 |
| P4 | 「我的主要意图是：看到那个列表时，我能知道哪些会话处于什么工作状态。」 |
| P5 | 「把没打开的串流会话那一步也做了」 |
| P6 | 「其他端都已经对齐了吗」→「请补上规格要求」 |

P1–P3 里已经打开的会话（文本终端卡在「连接中」、被别处接管写成「已断开」）在 main 45db1501 改掉了，不在本稿。本稿管 P5：**没打开的串流会话**。

## 1. 目标 / 非目标 / 反目标

**目标**
1. 打开「当前会话」下拉时，没打开的串流会话卡片各自查一次，结果写在卡片第二行：
   - 有设备在串流它：「在 X 上用着」（P3）；
   - 没人在用：按状态规则读到的状态（工作中、等你、空闲……），旁边标「推断」（P4）；
   - 什么都没查到：照旧「没有打开」。
2. 查的时候不打扰任何人（P2）：被控端不启动 app、不把窗口抬到前台、不重开窗口；有人在用就不连；查到一半有人打开，打开的人照常拿到会话。

**非目标**
- 不查文本终端（它们的状态本来就由终端列表实时推送）和整个桌面。
- 不持续看：一次查到第一条状态就断开，不做后台轮询。
- 不在总览、侧栏打开时触发；只在顶栏「当前会话」下拉打开时（P1、P4 说的是那个列表）。总览和侧栏上同一张卡片会顺带显示已查到的结果。

**反目标（做成了也算失败）**
- 查一眼把别的设备正在用的会话抢走，或让对方画面断一下。
- 被控端上被查的 app 被拉起、被抬到前台、最小化的窗口被还原。
- 查一眼进了访问记录、算进自动锁屏，或者在被控端卡片上显示成「正在被接入」。
- 旧版本的任何一端因为这个功能报错或连不上。

## 2. 哪些卡片会被查

都在顶栏下拉（`MainState.standbyEntries`、`elsewhereEntries`）里，且同时满足：

- `standby == Standby.open`（「没有打开」的标签卡片、「别处开着」的卡片；「已停止」的不查）；
- 不是文本终端（`isTermApp`）、不是桌面（`isDesktopApp`）；
- 设备在线、hub 可用；该设备本次运行没回过 `unsupported`。

## 3. 各层的约定

### 3.1 被控端 worker（Swift `rapp-host`；host-core；Windows 用 host-core）

1. **标记**：stdin 收到 `{"cmd":"probe","port":P}`：记下「从本机端口 P 来的连接是一次探测」（只保留最新 16 个），然后 stdout 回 `{"event":"probing","port":P}`。
   - 为什么要回执：stdin 和 TCP 是两条路，先后不保证。hello 抢在标记前到，就会被当成普通会话：抬前台、接管别人。服务必须等到回执再发 hello（§3.2）。
2. **有会话时拒绝**：带标记的 hello 到达时已经有会话：回错误 `busy`、关掉这条连接，**原来的会话不动**（不发 taken over、不重置）。
3. **安静打开**：带标记的 hello 在没有会话时建立一个「安静」会话：
   - app 没在运行：失败（`<app> is not running`），**不启动**；
   - 不激活、不抬前台；不发「重新打开」（macOS 的 reopen）；不还原最小化的窗口（这一条两端都还没实测）；
   - 等窗口最多 2 秒（普通打开是 10 秒）；
   - 桌面目标：拒绝（只给 app 用）。
   - 实现：Swift `WindowCapture.find(bundleID:quiet:)`；host-core `Platform::open_quiet`，默认实现拒绝（`quiet open unsupported`），Windows 的 `WindowsPlatform::open_quiet` 只在已经有合格窗口时成功。
4. **之后照常**：安静会话里状态规则照常运行、照常报 `app_state`。之后来一个普通 hello，照常接管它（探测那边收到 taken over，服务据此回「谁在用」）。
5. host-core 和 Swift 的行为、样本、对照表同步（`rust/host-core/PORTING.md`；`cli-commands.json` 的 probe、`cli-events.json` 的 probing）。

### 3.2 被控端服务（`rapp-service`）：`Op::Peek`

请求 `{"op":"peek","app":A,"rules":R}`（`rules` 可省，空串等于没有）。回复都是 `ok`，带下面之一：

| 情况 | 回复 |
|---|---|
| 有观看会话开着 A（`state.live_session`） | `in_use: {name, id}`：那台设备的自称和 id；**不碰 worker** |
| 被控端系统不支持安静打开（`QUIET_HOST`：现在是 macOS、Windows）、`rules` 为空、终端、桌面 | `{}` |
| 同一个 A 已经有一次查看在进行 | `{}`（不让两次查看互相撞出 busy） |
| 否则：查看（下面的步骤） | `state`：主机报告的原文（JSON 字符串）；或 `in_use`；或 `{}` |

查看的步骤：
1. `update::begin_open`（正在装新版本就拒绝）；启动或复用 A 的 worker，计数，结束时减掉（不登记成会话）。
2. 连 worker 的 TCP 端口，用本机端口 P 发 stdin `probe`，**等 `probing` 回执最多 3 秒**。等不到（旧 worker）：不发 hello，直接关，回 `{}`。
3. 发 hello（灰度、1 fps、密度 1.0）和状态规则；收到画面就回 frame ack；**最多等 6 秒**：
   - 第一条 `app_state` → `state`；
   - `busy` 或 `taken over…` → 再看一次 `live_session`，有就 `in_use`，没有就 `{}`；
   - 别的错误 → 回错误；连接关了或超时 → `{}`。
4. 关连接。

日志：成功不写（下拉每次打开都会查，写了会刷屏）；失败照 `log_request` 记。不进访问记录，不算自动锁屏。来访者权限沿用现有的检查。

### 3.3 hub

命令 `{"cmd":"peek","id","app","rules"?}` → 事件 `{"event":"peek","id","app","in_use"?,"state"?}`；对方回 `unknown op`（旧服务）时事件带 `"unsupported":true`。等回复的时长用默认的 20 秒。

### 3.4 GUI

- 「当前会话」下拉打开时（`toggleCorner` / `showCorner` 到 `Corner.sessions`）调 `peekCards()`。
- 规则：本机会发给它的那份，`stateRules.choose(app, profiles.resolve(app).stateRules)?.json`，没有就空。
- 节流：同一张卡（`id/app`）60 秒内不重查；结果留 5 分钟，过期后卡片回到「没有打开」，直到下次查。同一台设备上的几张卡按顺序一张一张查（一次查看可能在那边起一个 worker）；不同设备并行。
- 显示：
  - `state` → `AppState.parse(..).ps` 当卡片的程序状态，`inferred: true`，第二行带「推断」；
  - `in_use` → `openOn = 在 X 上用着`，X 优先用本机认识的设备名，再用对方自称，都没有写「另一台设备」；「别处开着」的卡片用它替换「在 X 上开着」；
  - 别处开着的卡片显示推断状态时，第二行保留「在 X 上…」。
- `unsupported`：这台设备本次运行不再问。请求失败：当作什么都没查到，也算一次（60 秒内不重试）。

## 4. 兼容

| 组合 | 结果 |
|---|---|
| 旧客户端 | 不会发 peek |
| 新客户端 → 旧服务 | `unknown op` → `unsupported`，卡片照旧 |
| 新服务 → 旧 worker（不回 `probing`） | 等 3 秒没回执，不发 hello，`{}`；绝不会被当成普通会话 |
| 新服务 → 不支持安静打开的被控端（Linux） | 只回 `in_use` 或 `{}` |

## 5. 各端现状（2026-12-02，main 020077a5）

| 端 | 发起查看（客户端） | 回「在 X 上用着」 | 回推断状态 |
|---|---|---|---|
| macOS | ✓ 0.15.113 | ✓ | ✓ 0.15.113 |
| Windows | ✓（同一套 Dart 界面） | ✓ | ✓ 0.15.114（a19f39e0） |
| Linux | ✓（同一套 Dart 界面） | ✓ | ✗ 见 §6 |
| iPhone、安卓 | ✓（同一套界面，hub 经 hub-ffi） | —（不做被控端） | — |

都还没有真机验证（`tasks/todo.md`）。

## 6. Linux 被控端要补的（未做）

Linux 的 worker 是 `rust/host-linux` 自己的 server，不走 host-core，所以 §3.1 要在那边单独做一遍。

- **L0（前提）状态规则**：`host-linux` 现在收到状态规则只记一句 `state rules: not supported on this host`，从不报 `app_state`。没有它，安静会话也读不出状态。这是单独的一块工作（规则运行器、Linux 上取文字），不在本稿；L1–L4 可以先做，先保证「不打扰」，等 L0 做完再打开 L5。
- **L1 标记和回执**：`server.rs` 的 stdin 控制命令加 `probe`：记端口（最新 16 个，和 `peer` 一样清理），回 `{"event":"probing","port":P}`。
- **L2 有会话时拒绝**：现在 `Event::Accepted` 一进来就 `end(..)` 旧会话（接管）。带标记的连接要在这之前判断：已经有 `live` 就回 `busy`（kind 3）、关连接，`live` 不动。
- **L3 安静会话**：带标记的会话
  - 不起 `systemd-inhibit`（查一眼不该挡住睡眠）；
  - 不调 `desktop.activate()`、`focus_window`（现在只在输入时调，探测不发输入；要有测试钉住）；
  - 剪贴板、文件传输不启动或不发（探测不需要）；
  - Wayland：`select_application` 在 worker 启动时调 `select_input`，要确认它不改焦点；改的话探测用 `select_capture`。
- **L4 不启动 app**：Linux 的 `select_application` 要求 app 已有可见窗口，不会启动（已满足）。app 没开时 worker 起不来，服务那边是一次失败的查看（记日志，卡片照旧）；可以接受，但要确认不会因此反复起 worker。
- **L5 打开**：L0–L4 都做完、在真机过了 §7 的检查后，服务的 `QUIET_HOST` 加上 `target_os = "linux"`。
- **测试**：L1–L3 在 `host-linux` 里写单元测试（标记、回执、busy 不动原会话、探测会话不 inhibit 不 activate）；服务层沿用 `rust/service/src/peek.rs` 的测试。

## 7. 验收（真机）

- 被控端 A 上的 app 没人开着，B 打开下拉：几秒内卡片出现状态和「推断」；A 的窗口不动、不抬前台；A 的访问记录里没有这次连接。
- C 正在串流这个 app，B 打开下拉：卡片写「在 C 上用着」，C 的画面不断。
- B 查看的同时 C 打开这个 app：C 照常拿到会话。
- A 上这个 app 没开：卡片照旧「没有打开」，app 没被启动。
- A 是旧版本：卡片照旧，B 不报错，之后不再问 A。
- 一分钟内反复开关下拉：不重复查；过一分钟再开：重新查。
