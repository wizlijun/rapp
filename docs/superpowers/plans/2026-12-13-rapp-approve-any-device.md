# SF-261213-08 批准不限手机：电脑 app 也能批准别的设备的 Host 定时命令任务

- 日期：2026-12-13。任务单：small-fixes.md 的 SF-261213-08。
- 依据：cron spec `docs/superpowers/specs/2026-12-10-rapp-host-cron-design.md` §10、§12 D2/D3/D14；exec-permission spec `2026-12-09-rapp-exec-permission-design.md` §2「人」、§4.11、§4.12、§11 第 ③ 份（「放行」页）。
- 用户的原则（2026-12-13）：批准这一类，只要是人在界面上点的，iPad、电脑上都可以，不是非要在手机上。

## 1. 现状

批准一条命令任务，现在有三条路（D3）：

| 从哪 | 怎么走 | 结果 |
| --- | --- | --- |
| 电脑 app，本机的任务 | app 直接写本机数据目录的 `local/host-cron/<id>`（`approveLocalHostCron`），服务下次看时认 | 能批准 |
| 手机 / iPad，任意设备的任务 | app 里的 rapp-hub → 设备间连接（TLS，用手机自己的设备钥匙）→ 那台设备的服务 `host_cron approve`，只收钥匙信任的设备（`settings::request` 的 `admit`） | 能批准 |
| 电脑 app，别的设备的任务 | `approveHostCron` 直接回「这台设备的定时任务要在手机上批准，或者到那台电脑上批准」（`gui/lib/ui/main_state.dart:2584`） | **不能** |
| 本机接口（IPC，`rapp` CLI 和 Host 的 harness 都能连），本机或转发 | `host::cron::refused`（`settings::answer` 里）和 `ipc.rs` 的 `host_settings_at`（转发前）一律回 `approve in the app` | 拒绝（不改） |

## 2. 做法

**电脑 app 批准别的设备的任务，走电脑 app 自己的 rapp-hub，和手机一模一样。** 不经本机服务，不经本机接口。

- 电脑上的 app 本来就起了一个 rapp-hub 子进程（`gui/lib/hub_client.dart` 的 `ProcessHubTransport`，`Process.start`，命令走 stdin/stdout 管道），全景里别的设备的终端、桌面、「需要你」里的「允许这一次」都走它。它连别的设备用的是这台电脑的设备钥匙（`local/device.key`，`rapp-hub` 的 `Opts.home = config::local(root)`）。
- 改动：`approveHostCron` 在电脑上、目标不是本机时，和手机一样发 hub 的 `{"cmd":"host_cron","id":<设备>,"act":"approve","job","rev"}`；本机的仍然直接写 `local/host-cron/<id>`。
- 那台设备收到后不用改判定：设备间来的 `host_cron approve` 本来就收（D3「手机和别的钥匙信任的设备经设备间请求」），照旧核 `rev`（D14）、核任务没被东家停掉，再记批准。
- **记录写明是谁批准的**：`log/cron-edits.jsonl` 的 `approve` 一行加 `from`：
  - 设备间来的：`{"via":"device","fp":<对方钥匙指纹前 8 位，连接时验过>,"device":<对方 hello 里报的名字>,"id":<对方 id>,"ui":<界面>}`。
  - `ui`：请求里新加的可选字段，app 填 `desktop`（电脑 app）、`phone`（手机界面）、`tablet`（平板界面）；只收这三个，别的不记。只是给人看的，不参与判定（见 §3 最后一条）。
  - 本机 app 写的（服务下次看时发现）：`{"via":"app"}`。
  - 服务日志 `host_cron` 那一行原来就带 `by`（对方指纹前 8 位）、`peer`、`name`，照旧。
- 本机接口照旧一律拒绝，本机的、转发的都拒（不改代码，加 testkit 端到端测试）。
- 「这台设备的定时任务要在手机上批准…」这句删掉。电脑的 hub 没起来时回「没连上，等连上再批准」，和手机一样。

### 2.1 排查出的另一处：「放行」页（**先不做**：和 exec-permission spec §11 第 ③ 份的明文决定「电脑上……只看本机」对不上，按任务单写进报告，等东家定）

- 现在：电脑「全局设置 → 放行」只开本机的页（`side_panel.dart` 用 `localTrustSource`）；别的设备的放行，只有手机/iPad 的「设置 → 放行」先选设备、经 hub 的 `trust`/`set_trust` 改。
- 原想改（未做）：电脑上 hub 认识别的设备时，「放行」先列设备（复用手机的 `TrustDevicesPage`，它本来就是「本机 + hub 认识的每台设备」），选本机仍是直接读写本机文件，选别的设备走电脑 app 自己的 hub。和批准同一条路，同一个理由（§3）。
- 那台设备的 `trust`/`set_trust` 只给钥匙信任的设备（已有，`trust_is_for_a_key_trusted_device_only`），本机接口没有 `set_trust`（只有 `trust_ls`、`trust_close`，收回本来就谁都能做）。

### 2.2 帮助文字

- `rust/cli/src/args.rs:27`：「没放开的要东家在手机上点允许」→「没放开的要东家在 rApp 里点允许（手机、平板、电脑都行）」。

## 3. 这条路为什么 Host 冒充不了

批准从界面到被批准的那台设备（叫它 A；电脑叫 B，Host 可能在 A 上，也可能在 B 上）走的路：

1. 人在 B 的 rApp 窗口里点「批准」（Host 设置页里那一条下面，看得到全命令、目录、环境变量）。
2. B 的 Flutter 进程把 `{"cmd":"host_cron","id":A,"act":"approve","job","rev"}` 写进它自己起的 rapp-hub 子进程的 stdin（匿名管道）。
3. rapp-hub 用 B 的设备钥匙（`local/device.key`）和 A 建 TLS 连接（直连或经中继，端到端 TLS），发 `Op::HostCron{act:"approve"}`。
4. A 的服务：连接的对方钥匙必须是 A 信任的（`admit` 只看有没有验过的钥匙指纹；钥匙要么持共享钥匙、要么用设备密码登录过，见 §7 更正）；`host_cron approve` 必须带 `rev`，而且等于 A 上 `cron.json` 里这条任务现在的 `command_sig`（SHA-256：id、运行方式、命令、cwd、env、超时），任务没被东家停掉，才写 A 的 `local/host-cron/<id>`；之后 A 每次看都再核一遍（任务被改、删、停、「不要」就作废）。

每一跳怎么认出是人点的：

- 第 1→2 跳：只有 B 的 Flutter 进程拿着 hub 的 stdin。管道是匿名的，不在文件系统里，没有端口；别的进程要往里写，得拿到这个进程的文件描述符（macOS 上要调试权限，签名加固的 app 不给；Host 的沙箱也不放行）。Flutter 进程只在界面上点了「批准」时发这条命令。
- 第 2→3 跳：A 认的是 B 的设备钥匙。钥匙在 `local/device.key`，Host 的沙箱禁读 `local/`（只放行 `ipc.sock`、`ipc.token`，§4.12），Host 自己起一个 rapp-hub，读不到钥匙：`Identity::load_or_create` 只在文件不存在时新建，读不了就报错；换个 `RAPP_HOME` 会新建一把 A 不认识的钥匙，A 不收。
- 第 3→4 跳：A 只收钥匙信任的设备；本机服务转发出来的请求也用同一把钥匙，所以**转发**这一跳在 B 的服务里就拦下：本机接口来的 `approve` 不转发（`ipc.rs` 的 `host_settings_at`）。B 的服务别的转发（`term_*`、`app_*`、`diag`、`components`…）各自只造自己的 Op，没有一条能把任意 JSON 变成 `Op::HostCron`（本机接口里把 JSON 变成 Op 的只有 `settings::op_of`，它出来的 `approve` 都被拒）。
- `rev` 保证批准的是人看到的那条命令：Host 在人看和点之间改了命令，A 回「这条任务的命令刚改过，再看一眼」，不批准。

Host 能碰到的东西，和为什么不够：

| Host 能碰到的 | 能做什么 | 为什么不够 |
| --- | --- | --- |
| 本机接口 `ipc.sock` + `ipc.token`（A 上或 B 上） | 发 `host_cron approve`，本机的或带 `device` 转发 | 本机的在 `settings::answer` 拒，转发的在 `host_settings_at` 转发前拒，都是 `approve in the app` |
| `rapp` CLI | `rapp host cron add/edit/rm/enable/disable/run/runs/list/status` | 没有批准的子命令；CLI 只连本机接口；`put`（写任务）不论谁写都不产生批准（D3） |
| 它自己的终端、`rapp term` 开的终端 | 跑任意命令 | 和上面一样只到本机接口；`local/` 读写都被沙箱拦（`host-cron/` 写不进，`device.key` 读不到） |
| 它能读的文件：Host 目录、`cron.json`、`cron-state.json`、日志 | 改 `cron.json` 里的 `approval` | `approval` 一律不信，只认 `local/host-cron/<id>` 里的指纹（D2） |
| rapp-hub 程序本身（在 app 包里） | 自己起一个 | 读不到设备钥匙；新钥匙没用设备密码登录过，A 不认。**审查后更正**：本机接口的 `connect` 给得出设备密码，拿它登录一次就认了（§7 第 1 条，原来就有） |
| B 上 rapp-hub 的本机端口（嵌入会话用的 `127.0.0.1:随机端口`） | 连上去 | 每个端口只转一个已经打开的会话的字节，先要会话令牌（只在 hub 给 Flutter 的 stdout 里）；里面走的是会话协议，不是设备请求，没有 `host_cron` |
| 请求里的 `ui` 字段 | — | 只有走到 A 的请求才带得上，而走到 A 本身就要过上面每一跳；`ui` 只记给人看，不参与判定 |

已知的、这次不改变的缺口（写给审查和东家）：

- **Codex 当 Host**：Codex 的沙箱只能限写，不能禁读（exec-permission §4.12）。它读得到 `device.key`，就能冒充这台电脑去连任何信任它的设备——这在本次改动之前就成立（它可以直接去 A 上批准，手机那条路本来就开着），本次没有放大。
- **同一个系统用户、有辅助功能权限的进程替人点按钮**：本机 app 上的「批准」、本机「放行」页、本机「需要你」的「允许这一次」都有这个问题（第一段就这样）。Host 的工具配置里已经禁了 `osascript`（`deny_osascript`）。本次让电脑上的「批准」也能批到别的设备，等于这条缺口够得着的范围从本机变成了这台电脑信任的设备——写进报告「要东家定的」，由安全审查判断。

## 4. 改动清单

Rust：
1. `rust/net/src/msg.rs`：`Op::HostCron` 加 `ui: Option<String>`（serde default、空就不发）。旧服务收到多的字段照旧解析（Op 没有 `deny_unknown_fields`）。
2. `rust/patrol/src/cron.rs`：`record_edit` 加一个带 `from` 的版本 `record_edit_from`。
3. `rust/service/src/host/settings.rs`：`answer` 把设备间来的 `by` 字段（指纹、名字、id）交给 `cron::answer`。
4. `rust/service/src/host/cron.rs`：`answer`/`act_at` 收 `from`，`approve` 记 `from`（加上校验过的 `ui`）；`settle` 记本机 app 写的批准为 `{"via":"app"}`。
5. `rust/cli/src/args.rs:27` 改帮助文字。
6. testkit 新测试 `rust/testkit/tests/host_cron_approve.rs`：A（有 Host 和一条等批准的命令任务，任务用 `rapp host cron add` 加，和 Host 一样）、B（电脑：服务 + 用 B 的设备钥匙的 rapp-hub，A 信任 B 的钥匙，B 的服务认识 A）。

Dart：
7. `gui/lib/ui/main_state.dart`：`approveHostCron` 电脑上别的设备走 hub；带 `ui`；删 `hostCronElsewhereText`。
8. ~~`gui/lib/ui/side_panel.dart`：电脑上「放行」列设备~~（先不做，见 §2.1）。
9. 测试：`host_cron_need_test.dart`（电脑批准别的设备走 hub、带 rev 和 ui；拒绝时说原因、行留着；手机/平板报自己是哪种）。

## 5. 验收（和任务单一致）

| # | 验收 | 测试 |
| --- | --- | --- |
| 1 | 电脑 app 批准别的设备的 Host 命令任务 → 那台设备的任务变成已批准，记录写明哪台设备、哪个界面 | testkit `a_computer_approves_another_devices_job_through_its_own_hub`；Dart `a computer approves another device's job through its hub` |
| 2 | `rev` 对不上 → 拒绝，仍等批准 | testkit 同文件 `a_changed_command_is_not_approved` |
| 3 | 本机接口直接发、经本机接口转发 → 一律拒绝 | testkit `the_local_ipc_approves_nothing_here_or_there`；已有单元测试 `only_a_person_approves`（改前改后都跑） |
| 4 | `rapp` CLI 批准本机和别的设备 → 都拒绝 | testkit `the_cli_approves_nothing` |
| 5 | 审查找到的冒充办法都有测试证明走不通 | 见报告 |
| 6 | 排查表进 small-fixes.md；`args.rs:27` 改了 | — |
| 7 | 手机、iPad 原来的路，原有测试全过 | `host_cron_need_test.dart` 的手机用例、service 的 cron 测试、hub 的 host_settings 测试 |
| 8 | 门禁 | `cargo test`（patrol、service、net、hub、cli、testkit 相关）、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、相关 flutter test |

## 6. 不做

- 不改 cron spec（任务单要求）；spec 第 167 行「第一段没做的」由合并后另行更新，写进报告。
- iPad：不改代码（它和手机同一条 hub 的路），从代码和测试核实，真机核实写进 `tasks/todo.md`。

## 7. 安全审查以后（2026-12-13）

Opus 子 agent 只拿到两份 spec 和本计划做了审查，结论「第 3 节论证不成立」，原文在报告里。核实和处理：

| # | 审查找到的 | 核实 | 处理 |
| --- | --- | --- | --- |
| 1 | 本机接口 `connect` 给出设备密码、`show_key` 给出共享钥匙；Host 拿去用一个新数据目录的 rapp-hub 配对，就成了「钥匙信任的设备」，能批准任何设备（包括它自己那台）的任务 | **属实**（`ipc.rs` 的 `connect`、`show_key`；`set_password`、`set_relay` 也在本机接口上）。能不能连上取决于 Host 沙箱管不管网络 | 原来就有，和本次改动无关（手机那条路本来就开着）。改它要动本机接口和 `rapp connect`，超出本条，写进报告「要东家定的」。本节第 3 节表里「新钥匙 A 不认」改为：**没用设备密码登录过的新钥匙** A 不认（测试 `a_new_key_that_never_logged_in_approves_nothing`） |
| 2 | Claude Code 沙箱没开时 Host 直接写 `local/host-cron/` | 属实（`host/check.rs` 不查沙箱开没开） | 原来就有；写进「要东家定的」 |
| 3 | `rapp term open` 开的终端不在 Host 沙箱里，默认放开 `cd` 和开 agent，可借新 agent 读 `local/` | 照 exec-permission 的默认放开，属实（没实测） | 原来就有；写进「要东家定的」 |
| 4 | 已批准任务调用的脚本（D23）由服务起子进程，不在沙箱里，Host 改脚本就能写 `local/host-cron/` | 属实（`sh -lc`，无沙箱） | 原来就有；写进「要东家定的」 |
| 5 | 替人点电脑上的「批准」（合成事件、`rapp-host app --actions`、别的 computer-use agent），本次让它够得着别的设备 | a/b/c 都要 Host 所在终端有辅助功能授权，没实测；d 要先有第 1 条，有了第 1 条直接批准就行，不用点 | **这次放大的**。但同一类早就够得着别的设备：电脑的「需要你」本来就经同一个 hub 答别的设备的「允许这一次」。建议的「批准前先触控 ID / 登录密码」是产品决定（和用户「人在界面上点就行」的原则相关），不在本条擅自加；写进「要东家定的」 |
| 6 | 记录里的设备名、`ui` 是对方自报的 | 属实 | 记录里同时有连接时验过的钥匙指纹前 8 位（`fp`）和对方 id；`ui` 只收三个词；文档写明自报。测试核对 `fp` 是 B 真实指纹的前缀 |

和审查意见不一致的地方：审查认为第 5 条应当先加系统验证再放开。我的看法：本次放开的只是「批准」走和「允许这一次」同一条已有的 hub 路，放大的范围和后者已有的范围相同；而第 1 条（原来就有）比第 5 条更直接。两边的理由都写清了，按任务单把「要不要加系统验证」交东家定；本次照计划放开批准。


## 8. 2026-12-14 重做

东家 2026-12-14 定了（small-fixes SF-261213-08）：电脑上的「批准」按 506ad76d 恢复，不加触控 ID；「放行」页照同一原则放开；另加一条「全局禁止 rApp 操作自己的客户端」，挡「Host 模拟点击批准」。审查第 1–4 条（原来就有的）另开一条，本次不做。

### 8.1 目标一：恢复批准

- 在分支上 `git revert -m 1 3b90e99e`（撤回那次撤回），代码回到 506ad76d：电脑上别的设备的任务走 app 自己的 rapp-hub，本机的照旧直接写 `local/host-cron/<id>`；本机接口和它转发的批准照旧拒绝；带 `rev`；记录带 `from`。
- 测试照 506ad76d 的：testkit `host_cron_approve.rs` 4 条、service 的 cron 单元测试、Dart `host_cron_need_test.dart`。

### 8.2 目标二：电脑上的「放行」页放开

- `side_panel.dart` 全局设置 →「放行」：hub 认识别的设备时（`trustSources(state)` 不止本机一项），打开手机那个先选设备的页 `TrustDevicesPage`；选本机仍是直接读写本机文件，选别的设备走 app 自己的 hub（`HubTrustSource` → `trust`/`set_trust`）。只有本机时照旧直接开本机的页。
- 那台设备的 `set_trust` 只给钥匙信任的设备（已有）；本机接口没有 `set_trust`。
- 测试：widget 测试，电脑界面、hub 认识一台别的设备 → 点「放行」出设备列表 → 点那台 → 放开一类 → 假 hub 收到 `set_trust`，带那台的 id。

### 8.3 目标三：rApp 不操作自己

rApp 自己的身份（按 bundle id / 程序路径认，不按名字）：

| 平台 | 认法 |
| --- | --- |
| macOS | bundle id `com.rapphub.rapp`（现在的）、`com.rapp.rapp`（旧的），以及以它们加「.」开头的（扩展、测试包）；或者 app 包里有 `Contents/MacOS/rapp-host`（改了名、换了 bundle id 的 rApp 副本也认得出）；或者就是 rapp-host 所在的那个 app 包 |
| Windows | 界面程序 `rapp-gui.exe`；安装目录 `<安装目录>\app-<版本>\` 下与 `rapp-host.exe` 同目录的程序（`rapp-gui.exe`、`rapp.exe`、`rapp-svc.exe`、`rapp-service.exe`、`rapp-hub.exe`、`rapp-term.exe`）都算 rApp；`<安装目录>\bin\rapp.exe` 是命令行 |
| iOS / iPadOS | `com.rapphub.rapp`（没有 rApp 自带的注入通道） |
| Android | 包名照 `gui/android` 的 applicationId（没有 rApp 自带的注入通道） |

1. **`rapp app send/clear/key/read` 和 `rapp-host app`**（只在 Mac 上有，Windows 回「只有 Mac 上的 app 能这样用」）：
   - RappCore 加 `RappSelf`：`isRapp(bundleId:bundlePath:)`，规则见上表。
   - `runApp` 读完 app_actions.json，里面有任何一条的 `bundleId` 是 rApp → 整个文件不认，回 `refused`（退出 2），detail「rApp 不操作自己：app_actions.json 里不能有 rApp」。
   - `handleAppRequest`：找到的 profile 的 `bundleId` 是 rApp，或者 `AppHost.isRapp(profile)` 说它正在跑的那个程序是 rApp（Mac 上看 `NSRunningApplication.bundleURL`：包里有 `rapp-host`，或就是 rapp-host 所在的包）→ `refused`，detail「rApp 不操作自己」。名字随便叫什么都一样。
   - 服务那边 `refused` 本来就在认得的错误里，原样回给 `rapp app`。
   - 测试：Swift `AppRequestTests`：bundle id 是 rApp、名字叫「Notes」的 profile → 拒；假 host 说那个程序是 rApp → 拒；app_actions 里有 rApp → 拒；`RappSelf` 的规则各一条。
2. **发布版 `rapp-host app` 不认 `--actions`**：
   - RappCore 加 `appActionsFile(flag:debugBuild:executable:)`：`debugBuild` 为假时带了 `--actions` → `usage`（退出 2），detail「发布版不认 --actions，只用 app 里带的 app_actions.json」。
   - `debugBuild` 在 rapp-host 里取 `#if DEBUG`：`swift build`（默认 debug 配置）定义 `DEBUG`；打包用的 `swift build -c release` 不定义。分辨：发布包里的 rapp-host 一定是 release；自己 `swift build` 出来的是 debug。
   - 测试：Swift 单元测试直接传 `debugBuild: false` 模拟发布版；另外在这台 Mac 上 `swift build -c release` 出的 rapp-host 跑一次 `--actions`，贴输出。
   - `rust/testkit/tests/app_real.rs`（手动跑的）说明改成：带 `RAPP_REAL_ACTIONS` 时 `RAPP_REAL_HOST` 要用 debug 版。
3. **注入目标是 rApp 自己的窗口时不注入**：
   - Mac（`Sources/rapp-host/InputInjector.swift`，桌面串流和单个 app 串流都走它）：鼠标按下、滚轮之前看点下去那里最上面的窗口归谁（已有的 `topOwner`），是 rApp → 丢掉这次按下（连同它的拖动和抬起）；键盘和文字之前看最前面的 app，是 rApp → 丢掉。丢掉时告诉 B `inputBlocked` `rapp`（每秒最多一次），B 上显示「那边是 rApp 自己的窗口，rApp 不操作自己」。`serve --app <rApp 的 bundle id>` 直接拒绝。
   - 判断逻辑放 RappCore（`RappSelf` + `SelfInputGuard`），Swift 测试：点在 rApp 窗口上 → 丢；点在别的窗口 → 放；前台是 rApp 时按键 → 丢；按下被丢，它的抬起也丢。
   - Windows（`rust/host-windows/src/win/input.rs` 的 `blocked_by`，host-core 对鼠标、滚轮在点下去的位置问，对键盘、文字在焦点窗口中间问）：那个位置最上面的窗口属于 rApp 的程序 → `Some("rapp")`，host-core 照已有的逻辑丢掉并告诉 B。判断程序路径的纯函数放 `rust/host-windows/src/appid.rs`，带单元测试。**这部分只在 Windows 分支 `fix/sf-261213-08-windows`。**
   - Linux 被控端不在这次范围，写进报告。
4. **界面上的「批准」「允许这一次」「放行」不认合成点击**：
   - 守的按钮：Host 设置定时任务的「批准」；「需要你」里终端确认、放行卡片、`rapp app` 发话卡片的「允许这一次」/「允许」/卡片自己的词；终端卡片（`RappCardPanel`）的「允许这一次」；「放行」页里所有「放开」（开关打开、「放开这一类」、提议的「放开」）。「拒绝」「不要」「收回」不守（只会更严）。
   - Dart `gui/lib/human_press.dart`：按钮按下后先问原生层「最近一次按键/按鼠标是不是真的」。规则（纯函数 `isHumanPress`，有单元测试）：最近 2 秒内有真的按下或抬起（鼠标任意键、键盘），并且之后没有合成的 → 算人点的；否则不算，按钮不动作，提示「这里要你亲手点，模拟的点击不算」。辅助功能的「按下」（AXPress / UIA Invoke）不产生任何输入事件，所以 2 秒内没有真的事件 → 不算。
   - macOS（`gui/macos/Runner/InputOriginPlugin.swift`）：app 内 `NSEvent.addLocalMonitorForEvents` 看每个鼠标按下/抬起、键盘按下/抬起，取 `cgEvent` 的 `eventSourceUnixProcessID`：0 或 WindowServer 的 pid 算真的；别的进程 pid 算合成。实测（2026-12-14，这台 Mac）：`CGEventPost` 发出的事件，即使发之前把这个字段写成 0，系统也改成发事件那个进程的 pid，伪造不了。分类函数放 RappCore（`InputOrigin.isSynthetic`），Swift 测试。
   - Windows（`gui/windows/runner`）：`WH_MOUSE_LL` / `WH_KEYBOARD_LL` 钩子看 `LLMHF_INJECTED` / `LLKHF_INJECTED`，记最近一次真的、合成的时间；同一个通道名。**只在 Windows 分支。** 触摸注入（`InjectTouchInput`/`InjectSyntheticPointerInput`）在 Windows 上会被系统同时转成带 `LLMHF_INJECTED` 的鼠标消息……没在真机上核过，写进报告。
   - 原生层没有这个通道（iOS、iPadOS、Android、Linux，和 Windows 分支合进来之前的 Windows）→ 照旧放行。报告里写明这些平台分辨不出。
5. **挡不全的**：Host 自己写脚本调系统辅助功能去按（AXPress 不产生输入事件，被第 4 条的「2 秒内要有真的按键」挡住；但如果正好在人刚点过别处 2 秒内按，就挡不住）；Host 用合成事件去点（第 4 条挡住）；借别的 agent 的 computer use 去点（它也是合成事件，第 4 条挡住；它要是走辅助功能，同上）；第 4 条的规则只在 Mac 和 Windows 上有。报告里写一段话。

### 8.4 目标四

small-fixes 新加一条「Host 能绕开批准的 4 个老漏洞」，状态「Host 定了做法，SF-261213-08 合进后再派」，审查第 1–4 条各一行和 Host 定的补法。本次不做。

### 8.5 Windows 分支

`fix/sf-261213-08-windows` 从合并后的 main 拉，只放：`rust/host-windows/` 的 `blocked_by` 和 `appid.rs` 的判断，`gui/windows/runner` 的钩子和通道。推到 origin 同名分支，不合进 main；`tasks/todo.md` 写给 Windows 机器的步骤。

### 8.6 验收

照任务单的验收栏，每一行的命令和输出原样进报告。

### 8.7 审查以后（2026-12-14）

Opus 子 agent 只拿到 small-fixes 这一条和本计划，审了目标三。原文在报告里。逐条处理：

| # | 审查找到的 | 处理 |
| --- | --- | --- |
| 1 | 终端窗口里按 `y` 就是「允许这一次」，Host 能往终端 app 的窗口里打一个 y | **补了**：窗口里只认 n 拒绝，y 当普通打字（照旧让这张卡片在这个窗口作废）；窗口那一行改成「按 n 拒绝；要允许，到手机或电脑「需要你」里点」，放不下就只写「按 n 拒绝」 |
| 2 | 「最近 2 秒有真的事件」和这一次按下没绑定，辅助功能按下能借人刚打的字混过去 | **补了**：被守的按钮外面包 `HumanPressTarget`，只有指针在这个按钮上抬起后 1 秒内的按下才去问原生层；原生层只看鼠标按键事件（Mac 的本地监视器本来就只看得到落进 rApp 的）；辅助功能按下、键盘回车空格都不算 |
| 3 | 用辅助功能把焦点放到按钮上，等人按回车 | 同上，键盘触发不算 |
| 4 | 事件 tap 改写人的真实点击的位置 | 挡不住，写进报告剩下的风险 |
| 5 | 光标瞬移、把 rApp 窗口突然提到前面 | 挡不住（没做「按钮刚出现不认」），写进报告剩下的风险 |
| 6 | Linux 被控端不查目标，Linux 客户端不查合成事件 | 没做：东家这次点名 Mac 和 Windows；写进报告，另开待办 |
| 7 | 拿 rApp 自己的串流画面当跳板往别的设备打字 | 目标是别的设备上的 rApp 窗口时第 3 条挡住；目标是终端窗口的 y 时第 1 条挡住；观看端不认合成输入没做，写进报告 |
| 8 | `rapp-host screen`（中转、多账户）不查 rApp 窗口 | **补了**：`ScreenPoster` 发事件前也查，落到 rApp 窗口的按下、滚轮、按键丢掉；直接跑 `rapp-host screen` 发出的事件带 rapp-host 的 pid，第 4 条照样不认 |
| 9 | Windows `blocked_by` 在 helper 连着时提前返回；键盘只在表里 focused 窗口中心问 | **补了**：host-core 加 `InputOps::front_blocked`，键盘按下和文字另问「前台是不是 rApp」；Windows 的实现把 rApp 判断放在 helper 之前（Windows 分支） |
| 10 | 删掉 rapp-host 再换 bundle id 的副本认不出；`rapp-client` 的签名标识 `com.rapp.client` | 补了一部分：bundle id 加 `com.rapp.client`；程序旁边有 rapp-host 也算（rapp-client 这类）。彻底删了 rapp-host 的副本认不出，靠第 4 条兜底，写进报告 |
| 11 | `coverDismissable` 不排除 rApp | **补了**：rApp 的窗口永远不替 B 关 |
| 12 | 手机、iPad 上合成点击分不出 | 写进报告 |
| — | 误挡：Universal Control、屏幕共享、语音控制、辅助键盘发的点击都带别的进程的 pid | 写进报告：这些方式点这几个按钮不算，要用真的鼠标、触控板 |
| — | Dock 菜单、菜单栏 | 规则：批准类的操作不放进系统菜单（现在没有） |
