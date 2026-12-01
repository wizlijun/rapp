# rApp macOS 系统级服务：开机没人登录也能连（设计）

日期：2026-12-01。分支：`feat/macos-daemon`。
上游：Windows 版 `2026-11-26-rapp-windows-design.md` §5.2、§7（照着它做），桌面会话 `2026-11-14-rapp-desktop-sessions-design.md`（当时把登录窗口列为“不做”，这份设计把它收回来），安装批次号 `2026-11-16-rapp-install-level-design.md`，在线升级 `2026-11-12-rapp-online-update-design.md`。

## 0. 用户的要求与已定的事

### 0.1 原话

> 请将 macOS 端 rapp 从当前的仅用户级 LaunchAgent（~/Library/LaunchAgents/）改造为系统级服务架构：通过 /Library/LaunchDaemons/ 注册开机自启的系统级 LaunchDaemon 负责核心服务与保活，并配合 /Library/LaunchAgents/ 中配置 LimitLoadToSessionType 同时包含 LoginWindow 与 Aqua 的系统级 LaunchAgent 负责登录界面与用户桌面的图形捕获及交互，同时适配系统服务权限下的配置/数据目录定位（不依赖已登录用户的 $HOME）、跨会话 IPC 及屏幕录制/辅助功能权限，确保设备开机未登录时服务即可自动启动并支持远程连接解锁。

为什么（用户，2026-12-01）：**远程服务器重启后，应该可以直接访问。**

### 0.2 用户定的

- **U1 FileVault 关掉。** 那台 Mac 现在开着 FileVault，用户愿意关掉。开着 FileVault 时，开机先停在磁盘解锁界面，macOS 还没启动，任何程序都跑不起来，这份设计对它无能为力。
- **U2 走系统级服务，不走“自动登录”。** 摆过的另一条路：打开 macOS 的「自动登录」，重启后自动进桌面，现有的用户级服务就上线，rApp 自动锁屏再锁上。工作量小得多，但开机到锁屏之间桌面敞开几秒、登录密码以弱加密存在本机。用户选了系统级服务。
- **U3 照 Windows 版搭（§3 方案 A）。** root 身份的部分只管“没人登录时上线、只给整块桌面、升级”；机主登录后交给以机主身份运行的现有服务。
- **U4 探针和实机检查在这台开发 Mac 上做**（macOS 27.0.1，现在开着 FileVault，发版 session 也在上面）。要先关掉这台的 FileVault；每次重启前先让发版 session 停在两次发版之间，重启完再接着跑。

### 0.3 审稿后我定的

- **分步合并，开关最后拨。** 发版 session 一合并就发给所有人，所以：daemon、agent、socket、升级通道这些代码可以分几次合并，但期间 `INSTALL_LEVEL` 保持 `1`、`postinstall` 不装 daemon 和系统级 agent，现有用户什么都感觉不到。§14 的实机检查全部通过以后，最后一个提交才把批次号改成 `2`、换上新的 `postinstall`。实机检查用本地打的 pkg 装。
- **升级地址的覆盖**：daemon 只认一个 root 所有的文件 `/Library/Application Support/rapp/update-url`（`sudo` 才能写，照 Windows 由管理员设的注册表值），没有就用正式地址。**不读**机主 `service.json` 里的 `update_url`。检查 7、8 用这个文件指到本机测试服务器，不用发正式版。
- **新版签名对不上就拒绝**：daemon 核对新 app 的签名团队 ID 和指定要求，不一样就不装，回一个原因，界面上写“这个版本要手动下载安装包安装”。系统方式下没有“机主确认后照装”这一条（没人登录时也没人能确认）。哪天换签名身份，就靠用户手动装一次 pkg。
- **只在 macOS 27 上实测。** 最低支持的 14、15 上登录窗口抓屏走不走得通没验证；探针 P1 如果要退回到别的接口，实现时按 14 起都可用的接口挑。

## 1. 现状

| 东西 | 在哪 | 现在怎样 |
|---|---|---|
| 常驻 | `scripts/pkg/postinstall`、`gui/lib/service_control.dart:66,154` | 只有一个用户级 LaunchAgent `~/Library/LaunchAgents/com.rapp.service.plist`，跑 `rapp.app/Contents/MacOS/rapp-service`，`RunAtLoad` + `KeepAlive`。安装包和界面的「启动」都会写它。没人登录时什么都不跑。 |
| 被控端 | `rust/service/src/workers.rs` | `rapp-service` 按需起 `rapp-host`（每个 app / 桌面一个），走标准输入输出。 |
| 登录前模式 | `rust/service/src/prelogin.rs`、`main.rs:38-97`、`lib.rs:245-256` | Windows 做的 `--prelogin [--occupied]`：只读机主数据根、只给整桌面、关 IPC / 同步 / 自动锁屏 / outbox / 终端 / 端口 / 升级。代码**没有**按平台关掉；起 `rapp-host` 走 `HostSpawner` 接口，Windows 的实现是 `SvcHostSpawner`（经 `rapp-svc` 的 `spawn-host`）。 |
| 数据根 | `rust/net/src/config.rs:23-40` | `RAPP_HOME` → 指针文件 `~/Library/Application Support/rapp/data-root` → `~/rapp`。设备密钥、relay 配置都在数据根的文件里，不在钥匙串。 |
| 日志 | `~/Library/Logs/rapp/` | launchd 的输出也写这里。 |
| 升级 | `rust/service/src/update.rs` | 用户身份的服务自己替换 `/Applications/rapp.app`；上一版放在数据根的 `previous/`。所以安装包把 app `chown` 给了用户。 |
| 锁屏解锁 | `Sources/rapp-host/UnlockTyper.swift` | 用户会话还在（锁屏）时，点屏幕中央、打 unicode 键、回车。 |
| 抓屏 | `Sources/rapp-host/WindowCapture.swift` | ScreenCaptureKit。 |
| 控制端 | `gui/lib/hub_client.dart:134-149,500`、`gui/lib/ui/main_state.dart:186` | 已经认得 `resident`、`prelogin`，有「未登录，只能打开桌面」的卡片文案；注释写的是“只有 Windows 有”。 |
| 安装批次号 | `rust/update/src/lib.rs:39`、`postinstall` | 现在是 `1`。 |

## 2. 目标 / 非目标 / 反目标

### 2.1 目标

1. FileVault 关着的 Mac，开机后、没人登录时，rApp 自己上线，对外还是同一台设备（同一个 ID、密码、relay）。
2. 控制端能打开整块桌面，看到登录窗口，输入机主的密码登录。现有的解锁框和“连上时自动输入”在登录窗口上照样能用。
3. 机主登录后自动交给以机主身份运行的服务，应用、终端、端口等全部回来。控制端断一下，靠现有重连接上。
4. 机主注销后回到第 1 条的状态。
5. 没人登录时也能自动升级，否则长期没人登录的机器会停在旧版，协议一升版就再也连不上。
6. 老用户：自动升级后提醒重装（安装批次号），重装后就是新的方式。

### 2.2 非目标

- FileVault 开着的 Mac（U1）。`fdesetup authrestart` 那种“计划内重启跳过一次磁盘解锁”也不做。
- 睡眠唤醒、停电后自动开机。README 里“A 不关机、不睡眠”的前提不变。（停电后自动开机只在本机页提示一下，§9。）
- 没登录时开放应用、终端、端口。登录前只有整块桌面。
- 别的用户登录在屏幕前时，把他的桌面给机主看；几个用户各跑一份 rApp。
- Linux、Windows。Windows 已经有自己的一套。
- 改用 `SMAppService`。用户点名要 `/Library/LaunchDaemons/` 和 `/Library/LaunchAgents/`，安装包本来就要管理员密码。【我定的】

### 2.3 反目标（做成这样就算失败，哪怕能跑）

- root 身份运行的代码越长越多，最后整个被控端都在 root 下跑（方案 B）。
- 系统里留着一个“用户可写、root 执行”的程序。那样本机任何程序都能借它拿到 root。
- 机主已经登录了，登录前那个实例还开着，同一个设备 ID 两处在线。
- 登录前的实例往机主的数据根里写东西，或者执行数据根里指到的程序。

## 3. 方案（用户选了 A）

| | 做法 | 取舍 |
|---|---|---|
| **A（选了）** | root 的 LaunchDaemon 只管：没人登录时跑现成的 `rapp-service --prelogin`；升级；机主登记；一个本机 socket。登录窗口里的 root LaunchAgent 只是“在登录窗口会话里替它起 `rapp-host`”。Aqua 里还是现在这套以用户身份运行的 `rapp-service`。 | root 部分最小。协议、编码、文件、终端、端口仍以用户身份运行。Windows 的登录前模式、只读数据根、`HostSpawner` 直接复用。 |
| B | 整个 `rapp-service` 改成 root 的 LaunchDaemon，各会话的 agent 只管抓屏和输入。 | 和原话字面最像，但网络协议、文件、端口全在 root 下，终端还得一个个降权，数据根要 root 写进用户目录。改动是 A 的几倍，正好是 §2.3 第一条。 |
| A′ | 同 A，但把 `rapp-service --prelogin` 直接放进 LoginWindow agent 里跑，不要中间转一手。 | 少了跨会话传文件描述符，但只在登录窗口出现时才在线：别的用户占着屏幕时设备直接掉线（Windows 版要求那时仍在线、报“别的用户正在使用”），升级也还得有个 daemon。和原话“daemon 负责核心服务与保活”也对不上。不选。【我定的】 |

## 4. 装在机器上的东西

```
/Applications/rapp.app                      root:wheel，用户不可写（§8）
  Contents/MacOS/rapp-daemon                新：daemon 和 agent 共用的一个小程序
  Contents/MacOS/rapp-service、rapp-host …  不变
/Library/LaunchDaemons/com.rapp.daemon.plist      新，root:wheel 0644
/Library/LaunchAgents/com.rapp.service.plist      新位置，root:wheel 0644（取代 ~/Library/LaunchAgents/ 那份）
/Library/Application Support/rapp/
  install-level                             改成 2
  owner                                     新：机主（§5.2）
  previous/rapp.app                         新位置：上一版（§8）
/Library/Logs/rapp/                         新：daemon、登录前实例、登录窗口 agent 的日志
/var/run/rapp/daemon.sock                   新：本机 socket（§6）
```

**`com.rapp.daemon`**（LaunchDaemon）：`rapp-daemon daemon`，`RunAtLoad`、`KeepAlive`，`AssociatedBundleIdentifiers` 填 rApp 的包名（这样「系统设置 → 通用 → 登录项」里归在 rApp 名下）。

**`com.rapp.service`**（系统级 LaunchAgent）：`LimitLoadToSessionType` = `[LoginWindow, Aqua]`，`RunAtLoad`，`KeepAlive` = `{SuccessfulExit: false}`，同样带 `AssociatedBundleIdentifiers`。跑的是 `rapp-daemon agent`，它看自己是谁、在哪个会话，分三种走法：

| 在哪 | 身份 | 做什么 |
|---|---|---|
| LoginWindow 会话 | root | 当“登录窗口起程序的手”（§5.4），一直开着 |
| Aqua 会话，是机主 | 机主 | `exec` 成 `rapp-service`（参数、环境和现在 plist 里的一样，另带 `RAPP_RESIDENT=system`）。之后 launchd 直接看着 `rapp-service`，崩溃重启、升级重启都和今天一样 |
| Aqua 会话，不是机主 | 别的用户 | 记一行日志，退出码 0，launchd 不再拉起 |

Label 沿用 `com.rapp.service`【我定的】：界面、命令行、更新代码里那些 `launchctl … gui/<uid>/com.rapp.service` 不用改目标，只是 plist 的路径变了。

**为什么要一个新的 `rapp-daemon`，不直接用 `rapp-svc`**：`rust/svc-windows` 里的进程、管道、令牌都是 Windows 的。新开 `rust/svc-macos`（出 `rapp-daemon`），`svc-windows` 里跨平台的模块（`backoff`、`proto`、`switch`、`update`、`layout` 等，注释写着“compile and test everywhere”）能用就用，必要时挪到共用的地方。具体怎么拆交给实现的人。【我定的】

## 5. 运行时

```
开机 ─► launchd(system) ─► rapp-daemon daemon  (root)
                              │ 机主没有登录会话
                              ├─► rapp-service --prelogin [--occupied]  (root，只读机主数据根)
                              │        │ spawn-host（§5.4）
                              │        ▼
登录窗口出现 ─► launchd(loginwindow) ─► rapp-daemon agent (root) ─► rapp-host（只有桌面）
                              │
机主登录 ─► launchd(gui/<机主>) ─► rapp-daemon agent ─exec─► rapp-service ─► rapp-host / rapp-term …
                              │                                  │ 起来先找 daemon 报到（§5.3）
                              └──────────── daemon 停掉登录前实例 ◄┘
```

### 5.1 daemon 做什么（只做这些）

1. 看着机主的状态（§5.3），决定登录前实例开不开、带不带 `--occupied`。登录前实例崩了按退避重启（1、2、4…最多 60 秒）。
2. 本机 socket（§6）。
3. 升级（§8），包括没人登录时自己查升级。
4. 机主登记（§5.2）。

它自己不碰网络协议，不读机主数据根里除 `service.json` 的 `auto_update` 布尔值以外的任何东西（照 Windows §12.3）。

### 5.2 机主

一台机器只有一个机主：rApp 以谁的身份干活、登录前读谁的数据根。

- 记在 `/Library/Application Support/rapp/owner`（root:wheel 0644），内容是 uid 和用户名。daemon 以 uid 为准。
- 安装包写：`postinstall` 取安装时屏幕前的用户（`stat -f %Su /dev/console`，就是今天的写法）。
- 装的时候屏幕前没人（远程管理工具装的）：不猜，`owner` 不写，daemon 空转并在日志里写明，`rapp` 命令行加 `sudo rapp owner <用户名>` 来指定。改机主同样要 `sudo`。【我定的，Windows 用的是安装参数 `/OWNER=`，pkg 没有参数可传】
- 机主的数据根：读机主自己的指针文件 `~<机主>/Library/Application Support/rapp/data-root`，没有就是 `~<机主>/rapp`。家目录从系统用户库取（`getpwuid`），**不看 daemon 自己的 `HOME`、`RAPP_HOME`**。

### 5.3 什么时候开登录前实例

daemon 看三样东西：机主有没有登录会话（`gui/<机主 uid>` 这个 launchd 域在不在）、机主的 `rapp-service` 有没有来报到、屏幕前是谁（`/dev/console` 的属主，或者 SCDynamicStore 的 `State:/Users/ConsoleUser`，实现的人挑一个）。

| 情况 | 登录前实例 | 对外 |
|---|---|---|
| 没人登录，屏幕是登录窗口 | 开 | 「未登录，只能打开桌面」 |
| 机主登录着（屏幕前或后台都算） | 关 | 机主的服务照常 |
| 别的用户在屏幕前，机主没登录 | 开，带 `--occupied` | 「别的用户正在使用这台电脑」，零帧，`other user` |
| 机主已登录但被快速切换到后台，屏幕前是别人或登录窗口 | 关 | 机主的服务照常跑终端和端口；桌面、应用会话报 `session disconnected`（照 Windows §7.2） |

**交接的先后**（防同一个 ID 两处在线，§2.3）：

- 机主的 `rapp-service` 启动时，先连 daemon 的 socket 报到（`hello`）。daemon 停掉登录前实例、等它退出，再回“好了”，服务这时才连 relay。连不上 daemon（用户方式、daemon 没开）就直接往下走，和今天一样。
- 机主的服务断开 socket（注销、重启、升级），daemon 不马上开登录前实例：等 10 秒，并且确认 `gui/<机主 uid>` 已经没了才开。服务正常重启会在 10 秒内回来报到。【我定的】

### 5.4 登录窗口里怎么起 `rapp-host`

root daemon 起的进程不在登录窗口的会话里，碰不到 WindowServer。所以照 Windows 的 `spawn-host`：

- 登录窗口会话里的 `rapp-daemon agent`（root）连上 daemon 的 socket，登记成“登录窗口的手”。
- 登录前实例要开桌面时，通过 `HostSpawner` 发 `spawn-host`。macOS 的实现（对应 `SvcHostSpawner`）把请求交给 daemon，daemon 转给登录窗口的 agent。agent 起 `rapp-host`，用 `SCM_RIGHTS` 把它的标准输入、标准输出传回 daemon，daemon 再传给登录前实例。之后登录前实例和 `rapp-host` 直接对话，和今天的 worker 一样。
- **只接受 daemon 自己起的那个登录前实例**发 `spawn-host`（对端 pid 核对），参数第一项不许是内部子命令。agent 只起自己 app 里的 `rapp-host`，用完整路径，不接受请求方给的路径。同时最多 4 个。
- 登录窗口还没出现（开机早期）或者 agent 不在：`spawn-host` 返回“登录窗口未就绪”，桌面会话报一个可重试的错，控制端稍后重连。

登录窗口里的 `rapp-host` 只做整桌面：抓屏、键鼠、解锁打字。没有剪贴板、没有传输、没有应用列表。

### 5.5 远程登录这一步

- 登录窗口上 `rapp-host` 报“锁着”，控制端弹现有的解锁框。用户存过的解锁密码、“连上时自动输入”照用。
- 打字复用 `UnlockTyper`。登录窗口有“用户列表”和“输入用户名和密码”两种样子：列表时要先点到机主那一项，或者先确认密码框已经在机主名下。怎么做以探针 P3 为准。
- 登录成功：登录窗口会话被系统关掉，那边的 `rapp-host` 跟着没了，桌面会话断开。机主的服务起来、报到、上线，控制端重连，打开的还是桌面。
- 自动锁屏：机主的服务刚起来时没有会话。按自动锁屏的规则，“最后一个会话结束后 10 秒”才锁。控制端的重连要落在这 10 秒里，否则用户刚登录进去就又被锁上，要再解一次锁（有“连上时自动输入”就只是多等一下）。这一条放进实机检查，不为它改自动锁屏。【我定的】

### 5.6 登录前实例

完全沿用 `--prelogin` 现有的规则（`prelogin.rs` 顶部的注释和 Windows §7.6）：只读机主数据根（`allowed_config` 的白名单）、不开本机 IPC、不跑同步 / 自动锁屏 / outbox / 终端 / 端口 / `--cm` / 自我升级、不执行数据根里指到的程序、不认 `RAPP_BIN_DIR`。

macOS 要多做的：

- 日志写 `/Library/Logs/rapp/`。
- 从机主数据根读文件时不跟随符号链接。数据根是机主可写的，root 身份读一个指向 `/etc/master.passwd` 的链接是不该有的事。
- 读不到机主数据根（放在 `~/Documents`、iCloud 云盘这类受 TCC 保护的地方，或者在没挂上的外接盘上）：daemon 日志写明原因，不开登录前实例，不报错给用户。本机页的检查会说（§9）。

## 6. 本机 socket

`/var/run/rapp/daemon.sock`：目录 root:wheel 0755，socket 0666，**谁能做什么一律按对端 uid 和 pid 判断**（`getpeereid` / `LOCAL_PEERPID`），不信消息内容。一行一个 JSON，一问一答，和 Windows 的管道同一套格式（`svc-windows/src/proto.rs` 能共用就共用）。

| 请求 | 做什么 | 谁能发 |
|---|---|---|
| `status` | 方式、机主、登录前实例开没开、`--occupied`、登录窗口的手在不在、版本 | 任何人 |
| `hello` | 机主的服务报到，§5.3 | 机主 uid |
| `register-hand` | 登录窗口 agent 登记 | uid 0 |
| `spawn-host` | §5.4 | 只限 daemon 自己起的登录前实例的 pid |
| `fetch-update` / `apply-update` / `rollback` | §8，请求里只有版本号 | 机主 uid |
| `set-owner` | §5.2 | uid 0（`sudo rapp owner`） |

## 7. 权限（TCC）

- **Aqua 会话**：跑的还是同一个签名的 `rapp-service`、`rapp-host`，路径没变。已经给过的「屏幕录制」「辅助功能」应该还在。app 归 root 所有不影响 TCC。【未验证，P5】
- **登录窗口会话**：root 身份、登录窗口里的进程。别的远程软件（RustDesk、TeamViewer 等）都在这里抓屏、发键鼠，说明路是通的。但 ScreenCaptureKit 在登录窗口能不能用、要不要退回到别的接口、TCC 会不会拦，都要实机试。【未验证，P1、P2】
- **后台项目**：macOS 13 起，装上 daemon 和 agent 时会弹「rApp 添加了可在后台运行的项目」，用户可以在「系统设置 → 通用 → 登录项」里把它关掉。关掉以后 launchd 不跑它们。本机页检查到 daemon 没在跑时，要指到这里（§9）。

## 8. 升级

现在是用户身份的服务自己替换 app，这要求 app 归用户、用户可写。daemon 是 root，又跑 app 里的程序，所以 app 必须改成只有 root 能写（§2.3 第二条）。升级跟着改成 daemon 做：

- **系统方式**：机主的服务照旧决定“什么时候升”（没人在用、`auto_update` 开着等，规则不变），真正下载、校验、替换交给 daemon：发 `fetch-update` / `apply-update`，请求里只有版本号。daemon 自己去下载，校验 `latest.json` 里的 sha256，并核对新 app 的签名团队 ID 和现在的一样，然后替换 `/Applications/rapp.app`。上一版挪到 `/Library/Application Support/rapp/previous/`。换完重启自己，`kickstart -k` 机主的 `gui/<uid>/com.rapp.service`，登录窗口那份由 launchd 在下次出现时用新的。
- **没人登录时**：daemon 自己定时查升级，只读机主 `service.json` 里的 `auto_update`（上限 64 KiB），照 Windows §12.3。
- **升级地址**：只认 root 所有的 `/Library/Application Support/rapp/update-url`，没有就用正式地址（§0.3）。
- **签名对不上**：拒绝，不走确认（§0.3）。
- **回到上一版**：`rollback` 由 daemon 做，用 `/Library/Application Support/rapp/previous/`。
- **用户方式**（还没重装的老安装）：和今天完全一样。
- 下载和切换的代码，`svc-windows/src/update.rs`、`switch.rs` 里跨平台的部分和 `rust/service/src/update.rs` 里 macOS 的部分哪个能搬就搬，交给实现的人。

## 9. 安装、迁移、卸载、本机页

**安装包 `postinstall`**，`INSTALL_LEVEL` 和 `rapp_update::INSTALL_LEVEL` 一起改成 `2`：

1. 现有的系统级步骤（`rapp` 命令链接等）照旧。
2. `chown -R root:wheel /Applications/rapp.app`（今天是 `chown` 给用户，反过来）。
3. 写 `owner`（§5.2）。
4. 停掉并删除旧的 `~<用户>/Library/LaunchAgents/com.rapp.service.plist`（`bootout gui/<uid>/com.rapp.service`，沿用现在“等它退出、失败重试”的写法）。
5. 写两个 plist；`bootstrap system /Library/LaunchDaemons/com.rapp.daemon.plist`；屏幕前有人时 `bootstrap gui/<uid> /Library/LaunchAgents/com.rapp.service.plist`。登录窗口那份由 launchd 在下次出现登录窗口时自己加载。
6. 建 `/Library/Logs/rapp/`。
7. 打开界面（今天就有）。
8. 都成功才写 `install-level` = 2。

**老用户迁移**：zip 自动升级到新版后，批次号 1 < 2，界面照现有机制提醒重新安装。重装之前一切照旧（用户方式）。

**界面的「启动 / 停止 / 重启」**（`service_control.dart`）：系统方式下不再写 plist（写不进 `/Library`），只对 `gui/<uid>/com.rapp.service` 做 `bootstrap`（路径改成 `/Library/LaunchAgents/…`）/ `bootout` / `kickstart`。用户方式保持现状。怎么判断是哪种方式：看 `/Library/LaunchAgents/com.rapp.service.plist` 在不在。【我定的】

**卸载**（`scripts/uninstall-macos.sh`）：加上 `bootout system/com.rapp.daemon`、删两个 plist、删 `owner`、`previous/`、`/Library/Logs/rapp/`。机主的数据根照旧不动。

**本机页**（系统方式，macOS 被控端自己看）加几行检查，不对的才显示：

- 「FileVault 开着：重启后要先在这台 Mac 上解锁磁盘，远程连不上」（`fdesetup status`）。
- 「后台服务没在运行：到 系统设置 → 通用 → 登录项 里打开 rApp」。
- 「数据放在 … 里，开机还没登录时读不到」（§5.6 的情况）。
- 「停电后不会自动开机」（`pmset -g` 的 `autorestart`）。只提示，不替用户改。【我定的】

## 10. 协议与控制端

- `list_apps` 的回答里，`resident`（`"system"` / `"user"`）和 `prelogin` 两个可选字段，macOS 也开始带。这和 Windows §8.1“macOS 的回答一个键都不多”那句相反，这里改掉它。同一个提交里改：`rust/testkit/tests/service.rs:381` 那条整个对象相等的断言、`config-reference`、`hub_client.dart:145` 的注释。
- 控制端：「未登录，只能打开桌面」「别的用户正在使用这台电脑」两条文案照用。**要查一遍**：界面里凡是拿 `resident == "user"` 去隐藏自动锁屏、远程解锁之类的地方，必须同时看 `os == windows`。macOS 的用户方式这些功能一直是有的，不能因为带上了 `resident` 就被藏掉。
- 不加新消息，不升协议版本。

## 11. 安全上的代价（明说）

1. 多了一个常驻的 root 进程（daemon），和一个 root 身份、对着网络的进程（登录前实例）。后者能做的事被限制在“整桌面”一项。照 D8（唯一的门是 relay），接受。
2. app 改成只有 root 能写，堵住了“用户可写、root 执行”。代价是升级必须经 daemon。
3. socket 对所有本机用户开放连接，权限靠对端 uid 和 pid 判断。机主身份的程序能请 daemon 升级 / 回滚，但只能指定版本号，下载和签名核对都在 daemon 里。

## 12. 探针（先做，过了再做正式实现）

在这台开发 Mac 上（U4，先关 FileVault），用手写的 plist 和最小程序试。要看登录窗口、按回车的步骤由用户在机器前做，代理把每次重启前后要做的事列成清单，一次重启尽量多试几项：

| # | 试什么 | 过的标准 | 结果 |
|---|---|---|---|
| P1 | 登录窗口会话里 root 进程抓屏：ScreenCaptureKit；不行再试别的接口 | 拿到 30 fps 的整屏画面，没有 TCC 弹框或黑屏 | 待测（需用户 sudo + 登录窗口） |
| P2 | 同一个进程发键鼠（`CGEventPost`） | 能点、能打字 | 待测（需用户 sudo + 登录窗口） |
| P3 | 用 `UnlockTyper` 的办法在登录窗口登录：用户列表、用户名+密码两种样子 | 机主能被登录进去；记下要多点哪一下 | 待测（需用户 sudo + 登录窗口） |
| P4 | 交接：登录后 LoginWindow agent 被杀、Aqua agent 起来的时间 | 从回车到机主服务上线的秒数 | 待测（需用户 sudo + 登录窗口） |
| P5 | Aqua 里换成系统级 agent 后，现有屏幕录制、辅助功能授权还在不在；app 改 root 所有有没有影响 | 不用重新授权 | 待测（需用户 sudo + 登录窗口） |
| P6 | 冷启动：daemon 读机主数据根、上 relay 的时间；关掉「登录项」里的后台项目后 launchd 的行为 | 开机到在线的秒数；关掉后确实不跑 | 待测（需用户 sudo + 登录窗口） |
| P7 | `SCM_RIGHTS` 跨会话传标准输入输出后，`rapp-host` 的读写正常 | 一个桌面会话跑通 | 待测（需用户 sudo + 登录窗口） |

P1 或 P2 不过，停下来找用户，整个设计要重想。

## 13. 留给实现的人

- `rust/svc-macos` 的内部结构、和 `svc-windows` 怎么共用模块。
- socket 的消息字段细节、超时、重试。
- plist 里 `ThrottleInterval`、`ProcessType` 之类的键。
- 屏幕前是谁用 `/dev/console` 还是 SCDynamicStore（§5.3）。
- 测试：daemon 的状态表（§5.3）写成纯函数加表测试；socket 的权限判断加表测试；`postinstall` 进 `scripts/test-package.sh`。

## 14. 实机检查（写进 `tasks/todo.md`）

1. 装 pkg：弹后台项目提示，两项都归在 rApp 名下；界面照常起来；终端、应用会话照常。
2. 重启 A（FileVault 关）：不登录，B 上 A 在线，卡片写「未登录，只能打开桌面」。
3. B 打开桌面，看到登录窗口；用解锁框登录进去；断一下后自动接回，看到的是机主桌面，没被立刻锁上（或锁上后自动输入解开）。
4. 机主注销：B 上 A 回到第 2 条。
5. 另一个用户在屏幕前登录：B 上显示「别的用户正在使用这台电脑」，桌面零帧；他注销后回到第 2 条。
6. 机主快速切换到后台：终端、端口照常，桌面报断开。
7. 没人登录时发一个新版：A 自己升级，升级后还能连上登录窗口。
8. 登录后发一个新版：A 自己升级；回到上一版也能用。
9. 「登录项」里关掉 rApp 后台项目：本机页提示；打开后恢复。
10. FileVault 开着时，本机页提示。
11. 老用户：从上一版自动升级到这一版，界面提醒重装；重装后 `~/Library/LaunchAgents/com.rapp.service.plist` 没了，没有两份服务同时跑。
12. 卸载脚本跑完，两个 plist、`owner`、daemon 都没了，数据根还在。
13. 翻 `/Library/Logs/rapp/`，没有密码和输入的文字。
