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
