# Host 定时任务（cron）实现计划

- 日期：2026-12-11。分支 `feat/host-cron`（worktree `.worktrees/host-cron`）。
- 规格：`docs/superpowers/specs/2026-12-10-rapp-host-cron-design.md`（下称 cron 规格）；相关：`2026-12-10-rapp-host-settings-design.md` §3.3/§3.5/§6/§10，`2026-12-09-rapp-exec-permission-design.md` §4.3/§4.7。
- 这一份做第一段（cron 规格的全部主干）。没做的列在末尾「这次不做」，同时写进 `tasks/todo.md`。

## 0. 实现时定下的（规格没说清的）

> 2026-12-11 审查后改了 D2、D3、D4、D11、D17，加了 D18–D23；以 cron 规格 §12 为准，下表是第一版。

| # | 决定 | 理由 |
| --- | --- | --- |
| D1 | 运行状态（上次、下次、连续出错、上次叫醒）存 `.rapp-host/cron-state.json`，不写回 `cron.json`；列表时合并成 `state` | `cron.json` 的 `rev` 只随任务定义变，设置页的草稿不会因为任务跑了一次就过期 |
| D2 | 命令任务能不能跑，看服务数据目录 `local/host-cron.json` 里有没有这条任务命令的指纹（id + command/argv/cwd/env 的 FNV）。`cron.json` 里的 `approval` 只是给人看的 | Host 和 rApp 是同一个系统用户，能手改 `cron.json`；`local/` 是 Host 沙箱不放行的地方（exec-permission §4.11），和「放行」一样 |
| D3 | 「批准」只走两条路：电脑 app 直接写本机的 `local/host-cron.json`；别的设备经设备间请求（只认钥匙信任的）。本机接口（IPC）的 `approve` 一律拒绝，连转发到别的设备的也拒绝。「不要」哪条路都行 | 和「放行」页同一条规矩：Host 的 harness 能连本机接口 |
| D4 | 待批准的命令任务由 Host 组件放进组件列表的 `detail.cron_pending`；app 从组件列表生成「需要你」一行（电脑、手机首页同一个来源），按钮「批准」「不要」 | 执行权限的放行卡片挂在终端上、终端状态一变就作废，Host 的终端一直在变，挂不住；组件列表每台设备都在拉，旧版 app 不认识 `detail` 也不出错 |
| D5 | `tz` 只收：不写（这台设备的时区）、`UTC`、固定时差（`+09:00`、`UTC+9`、`UTC-5:30`）。IANA 名（`Asia/Tokyo`）拒绝并说明 | 仓库里没有时区库；一台设备一个 Host，绝大多数任务就是本机时区 |
| D6 | 送话任务的送法：排进组件的「要送的话」队列，和巡检的叫醒一样等 Host 空下来（没人刚打字、不在回复、回复超过 30 分钟就不等了），叫醒优先；同一条任务在队里最多一句（错过几次只补一次） | 规格 §4「等它空下来再送」；复用 `plan.rs` 里已经测透的送法（输入框有字、提醒东家、重试） |
| D7 | 组件设置的 `say` 迁移：组件每次起来对比 `say` 和 `cron.json` 里记的 `sayMigrated`，不一样就把 id 为 `say` 的任务写成 `every <N>m` + 送话、`createdBy: owner`，再记下 `sayMigrated`。组件不再自己按 `say` 送话；`say` 照旧能读（旧版 app 改了它，新服务照样跟上） | 「迁完以后不再写 say；旧版读到也不报错」，并且新旧版本互通 |
| D8 | `rapp host cron` 命令行一律算 Host（`createdBy/updatedBy: host`）；东家只在 app 里改 | 规格 §6 只给 Host 用命令；从终端运行的命令分不清人和 agent（exec-permission §2「人」） |
| D9 | `rapp host cron run <id>` 只是在状态文件里记「马上跑」，组件下一次看（≤30 秒）时跑；命令任务照样要批准过 | 命令行不能自己跑命令任务，不然绕开批准 |
| D10 | Host 加、改、删、开关一条任务：命令行用 `rapp emit info`（key `host-cron-<id>`）告诉东家，并在 `log/cron-edits.jsonl` 记一笔 | 规格 §6 |
| D11 | `at` 一次性任务错过了不在当天：带 `deleteAfterRun` 的删掉，不带的停掉（记 `skipped`） | 「过了当天就不补」 |
| D12 | `activeHours` 外到点：这一次记 `skipped`，算下一次 | 和 OpenClaw 的心跳一样「不在时段就不跑」 |
| D13 | 设置页的任务编辑框：时刻用「每天 / 工作日 / 每周几 / 每隔 N 分钟 / 一次 / cron 表达式」六选一；做什么「送一句话 / 跑一条命令」二选一 | 东家不用会写 cron 表达式；Host 写的复杂表达式照样显示成原文 |
| D14 | 「批准」带上东家看到的那条命令的指纹（`host_cron approve` 的 `rev`）；命令在这之间被 Host 改过，就回「这条任务的命令刚改过，再看一眼」，不批准 | 东家批准的必须是他看到的那条命令 |
| D15 | 旧服务（`host_get` 没有 `cron`）：「定时任务」块灰着显示原来那条定时送话，下面写「这台设备的 rApp 版本太旧，升级后才能加定时任务」，没有「＋ 加一条」 | 旧服务上没有任务可改，但东家还能看到原来的设置在 |
| D16 | Op 里任务的字段叫 `job`，不叫 `id` | hub 的请求里 `id` 已经是设备 id |
| D17 | 命令任务的子进程单独一个进程组，超时把整组杀掉；环境里加 `RAPP_HOST_DIR`、`RAPP_CRON_JOB` | 命令里 `a & b` 起的子进程也要停掉；脚本能知道自己是哪条任务 |

## 1. 任务拆分（每步先写失败的测试）

### 1.1 rapp-patrol：`cron` 模块（纯逻辑和文件）

文件 `rust/patrol/src/cron.rs`（类型、校验、编辑）、`rust/patrol/src/cron/sched.rs`（cron 表达式、下次时间、错过、退避）。

- 类型：`CronFile {version, skipMissed, jobs, sayMigrated?, ownerStopped}`、`Job`（字段照规格 §3，camelCase）、`Schedule::{At, Every, Cron}`、`Payload::{AgentTurn, Command}`、`ActiveHours`。
- 校验：id（小写字母开头，字母数字 `-` `_`，≤40）、name（≤40 字）、message（≤ rapp-term 一次 reply 的上限，无控制字符）、command（≤2000 字节，无换行）、argv、cwd（相对 Host 目录或绝对）、env 键名、every（`10m` `1h` `1d`，≥1 分钟）、at（ISO 或 `20m`）、cron 5 段、tz、activeHours `HH:MM`、timeoutSeconds。
- 编辑：`add / edit / rm / enable / disable`，带「谁」（host/owner）。规则：Host 加或改命令 → `approval: pending`；只改时刻、开关不动批准；东家停掉的 Host 打不开；Host 删东家停掉的 → id 进 `ownerStopped`，Host 不能再用；东家加回来就从名单里去掉。
- 文件：读（没有就是空的）、写（`write_atomic`，在 `.rapp-host/lock` 之下）、`rev`（`profile::tag`）。`put`：东家整份交上来（设置页「写入」），按 id 比出加、改、删，带 `rev`，过期回 `Stale`。
- 调度（纯函数）：`next_after(schedule, after)`；`due(job, state, now)` → 跑 / 跳过（不在时段、错过不在当天）/ 不到；退避 30s/1m/5m/15m/60m。
- 运行记录：`log/cron-runs.jsonl` 追加；修剪（7 天、每条任务 200 行）。编辑记录：`log/cron-edits.jsonl`。
- 人话：`describe(schedule)` →「每天 09:00」「工作日 10:00」「每周一 10:00」「每 30 分钟」「12 月 12 日 15:00 一次」，别的原样「cron 0 9 1 * *」。
- 迁移：`migrate_say(file, say)`。
- 测试：每种表达式、日和星期按「或」、月底、DST 不涉及（固定时差测）、错过当天补一次、隔天不补、`skipMissed`、退避、activeHours 跨午夜、校验逐条、编辑规则逐条、`put` 过期、迁移幂等。

### 1.2 命令行：`rapp host cron …`

`rust/cli/src/host.rs` 加 `What::Cron(CronCmd)`；子命令 `list [--all] [--json]`、`add`、`edit <id>`、`rm <id>`、`enable|disable <id>`、`run <id>`、`runs <id> [--limit N]`、`status`。选项照规格 §6。测试：解析逐条、错误提示；`args.rs` 用法里有这几行。

### 1.3 服务：调度和请求

- `rust/service/src/host/cron.rs`：组件每次看的时候（`look`）读 `cron.json` 和状态，算出到点的任务：
  - 送话 → `Mem::lines` 队列；`plan::at_host` 改成从队列取（`Action::Push` 送队首），送出后记 `ok`。
  - 命令 → 有指纹才跑；最多同时 2 条；超时默认 600 秒（0 不限）；取 stdout，空就 stderr，截 4000 字节；`NO_REPLY` 不送；出错把「定时任务 <id> 出错了…」排进叫醒，同一条一小时一次；记运行记录，算退避。
  - `deleteAfterRun` 的跑完删掉。
  - 待批准的放进 `detail.cron_pending`（`components` 注册表加 `Ctx::detail`）。
- `plan.rs`：`HostCfg.say` 不再驱动送话；`Mem` 加 `lines`；测试按队列改写（行为：叫醒优先、等空、输入框有字提醒照旧）。
- 请求 `host_cron`（`rapp_net::msg::Op::HostCron {act, job?, rev?, jobs?}`（D16））：`list`、`put`（东家整份，带 rev）、`approve`、`reject`、`run`。本机接口、设备间、hub 三条路接上；本机接口的 `approve` 拒绝（D3）。`host_get` 回带 `cron`（任务、rev、待批准）。
- 测试：请求逐个；`approve` 走 IPC 被拒；过期；旧服务（没有这个请求）hub 回 `old version`。

### 1.4 app：设置页「巡检」tab 的任务列表、「需要你」

- `host_settings_model.dart`：`CronJob` 解析、`cronWhen()` 人话、`CronDraft`（加、改、删、开关，算改了几处），`writeDraft` 加第三份 `host_cron put`。
- 页面：「定时任务 SCHEDULE」一行一条（时刻、做什么、谁加的、上次结果、开关），点开改，「＋ 加一条」；待批准的行带「批准」「不要」；旧服务灰着显示原来的定时送话，写「这台设备的 rApp 版本太旧，升级后才能加定时任务」（D15）。
- 「需要你」：`NeedKind.hostCron`，从组件列表的 `detail.cron_pending` 生成，按钮「批准」「不要」；手机首页同一张卡。本机批准直接写 `local/host-cron.json`；别的设备在电脑上只能「不要」，「批准」提示到手机上或那台电脑上点（D3）；手机经 hub 批准。
- 测试：模型（解析、人话、草稿、写入三份、过期）、页面（列表、加一条、开关、旧服务灰）、需要你一行。

### 1.5 技能和文档

- `integrations/host/rapp-host-patrol.md` 加一节「定时任务」：哪类活做成哪种任务、命令、命令任务要东家批准、东家停掉的别再开、出错叫醒时怎么处理。
- 规格加「实现时定下的」一节（D1–D13）；`tasks/todo.md` 末尾加真机验收。

## 2. 验证

`nice -n 19`，一次只跑一个：`cargo test -p rapp-patrol`、`-p rapp-cli`、`-p rapp-service`、`-p rapp-net`、`-p rapp-hub`；`cargo clippy --workspace --all-targets -- -D warnings`；`flutter analyze`、相关 `flutter test`；最后 `cargo test --workspace --no-fail-fast` 和整套 `flutter test`。

## 3. 这次不做（写进 todo）

- 设置页里看运行记录（`rapp host cron runs` 有）。
- 「需要你」里批准别的设备的命令任务（电脑上）：要到手机上或那台电脑上点（D3）。
- `tz` 的 IANA 名。
- Windows 上跑命令（`cmd.exe /d /s /c`）只写了代码路径，没在 Windows 上跑过；合并前要过 Windows 门禁。
