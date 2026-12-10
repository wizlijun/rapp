# Host 定时任务（cron）

- 日期：2026-12-10。状态：**方向和问题都定了，待用户看稿**。用户定的标「用户定」，其余是模型定的，集中在 §9。
- Host 界面这一组的第 4 件。来源：讨论 Host 设置页（第 2 件，`2026-12-10-rapp-host-settings-design.md`）时，用户说「定时送话这一块，可以包装成一套 cron，来让 host 管理定时任务」「参考 openclaw 的那种标准实现就可以了」。
- 参照：OpenClaw 的 automations / cron（docs.openclaw.ai/automation/cron-jobs，2026-12-10 读）。字段名、命令名尽量照它，只取 Host 用得上的部分；不同的地方列在 §8。
- 叫法照 `2026-12-10-rapp-host-glossary.md`；本件新增原语 `cron`，中文「定时任务」，日文「定期タスク」。

## 1. 为什么

- 现在组件设置里的 `say` 只能「每隔 N 分钟说一句」，只有一条。
- 东家想要按钟点：每天 09:00 看日报、每周一 10:00 过一遍 CORE。
- Host 自己也需要：它在 `实验/周期任务清单.md` 里手写了 12 件周期事务，其中一半是不用动脑的脚本活（记每天额度、日志分段存档）。这些活现在要么没人做，要么每次都叫醒 Host、花它的额度。

## 2. 决定（用户定）

1. **按钟点、多条。** 一条任务可以是某个时刻（每天、工作日、每周几的几点），也可以是「每 N 分钟」，条数不限。
2. **错过了补一次。** 到点时 Host 正在忙，就等它空下来再送。电脑睡着错过的，醒来后当天补一次，过了当天就不补。一条任务错过几次也只补一次。
3. **Host 自己管，东家能看能停；Host 加的跑命令任务要东家先点头（§10）。** Host 用 `rapp host cron` 给自己加、改、删任务。设置页列出全部任务，标明是谁加的；东家可以改、停、删任何一条。D7「Host 不能改自己的档案和设定」管的是档案和 `rapp-host.json`，不管 cron。
4. **两种任务：送话、跑命令。**
   - 送话：到点给 Host 的终端送一句话。
   - 跑命令：到点在 Host 目录里跑一条命令，失败了才叫醒 Host。这样脚本活不用花 Host 的额度。
5. **单独成一件。** 设置页第一版的「定时送话」块照旧只画一条（第 2 件 §3.3）。cron 做好后，这一块换成任务列表。两边不互相等。
6. **照 OpenClaw 的标准做法。**

## 3. 一条任务（字段照 OpenClaw）

```json
{
  "id": "daily-report",
  "name": "每天看日报",
  "enabled": true,
  "schedule": {"kind": "cron", "expr": "0 9 * * *", "tz": "Asia/Tokyo"},
  "payload": {"kind": "agentTurn", "message": "读昨天的 log/patrol.md，写一份日报"},
  "activeHours": null,
  "deleteAfterRun": false,
  "timeoutSeconds": null,
  "createdBy": "host",
  "updatedBy": "owner",
  "state": {"lastRunAtMs": 0, "lastRunStatus": "ok", "nextRunAtMs": 0}
}
```

- `schedule.kind`：
  - `at`：一次，ISO 时间或 `20m` 这种相对时间。跑完默认删掉（`deleteAfterRun`）。
  - `every`：`10m`、`1h`、`1d`。
  - `cron`：5 段表达式，`tz` 默认是这台设备的时区。日和星期两段按「或」算，和 Vixie cron 一样。
- `payload.kind`：
  - `agentTurn`（送话）：`message` 送进 Host 自己的终端，相当于 OpenClaw 的 `sessionTarget: main`。
  - `command`（跑命令）：`command`（用 `sh -lc` 跑；Windows 上是 `cmd.exe /d /s /c`），或者 `argv`（不经 shell）。可以带 `cwd`（默认 Host 目录）、`env`。
- `activeHours` `{start, end}`：只在这段时间里跑，比如别半夜叫醒 Host。
- `createdBy` / `updatedBy`：`host` 或 `owner`。这是 rApp 加的字段，设置页靠它标明谁加的。

## 4. 执行（照 OpenClaw）

- 由 Host 组件里的调度器跑，组件关着就都不跑。不用系统的 crontab。
- **送话**：用现在 `say` 的送法，等输入框空着再送。Host 正在回复就等它空下来（等于 OpenClaw 的 `session:<key>` 任务等会话空闲）。
- **跑命令**：
  - 结果：退出码 0 算 `ok`。非 0、被信号杀掉、超时都算 `error`。
  - 超时：默认 10 分钟，0 表示不限。
  - 输出：取 stdout，stdout 为空就取 stderr，超过上限截断。输出 `NO_REPLY` 时什么也不送。
  - 出错时叫醒 Host，附上退出码和输出的最后几行；同一条任务一小时内只叫醒一次（对应 OpenClaw 的 `failureAlert` 冷却）。
  - 不经过 Host 终端的执行权限确认。OpenClaw 也是这样，命令在网关进程里跑。所以 Host 加的命令任务要东家先批准（§10）。
- **错过**：按 §2.2，当天补一次。另外照 OpenClaw 留一个总开关 `skipMissed`（默认关），打开后错过的就不补。
- **出错退避**：周期任务连续出错时，下一次推迟 30 秒、1 分钟、5 分钟、15 分钟、60 分钟，成功一次就清零。
- **同时到点**：送话排队一条条送；跑命令最多同时 2 条（OpenClaw 是 8 条，Host 用不着这么多）。
- **运行记录**：每跑一次记一行（`ok | error | skipped`、开始和结束时间、输出摘要），保留 7 天，每条任务最多 200 行。

## 5. 存哪儿

- 任务存在 Host 目录的 `cron.json`，运行记录存在 `log/cron-runs.jsonl`。OpenClaw 2026.6 起改用 SQLite；我们一台设备只有一个 Host、任务不多，一个 JSON 文件就够，东家也能直接打开看。
- 不放进 `rapp-host.json`：那份文件 Host 不能改。
- 不论 Host 还是东家，都只能通过命令或服务的请求改 `cron.json`，写之前先检查；改的时候带 `rev`，防止两边同时改。

## 6. Host 怎么用（命令名照 OpenClaw）

- `rapp host cron list [--all] [--json]`：默认只列开着的任务，带下一次什么时候跑、上一次的结果。
- `rapp host cron add --name … (--at … | --every … | --cron "<expr>" [--tz …]) (--message "<话>" | --command "<命令>" | --command-argv '<json>') [--active-hours-start/--active-hours-end] [--timeout-seconds N] [--delete-after-run | --keep-after-run]`
- `rapp host cron edit <id> …`、`rapp host cron rm <id>`、`rapp host cron enable|disable <id>`
- `rapp host cron run <id>`：马上跑一次。`rapp host cron runs <id> [--limit N] [--json]`：看运行记录。`rapp host cron status`：调度器开着没有、下一个是谁。
- Host 每加、改、删一条，rApp 都记一笔，并发一条 info 告诉东家，比如「Host 加了定时任务 daily-report：每天 09:00 送话」。
- 东家停掉的任务（`disable` 且 `updatedBy: owner`），Host 不能再打开，也不能删掉后用同一个 `id` 重加。要用就写进 ASK.md 问东家。
- 技能说明加一节，讲哪类活做成哪种任务：
  - 不用判断的活，做成 `command`；
  - 要读懂、要写字的活，做成 `agentTurn`；
  - 一次性的提醒，用 `at`。

## 7. 东家怎么用

- 设置页「巡检」tab 的「定时送话」块改名「定时任务 SCHEDULE」，一行一条，显示：时刻（写人话，比如「每天 09:00」「工作日 10:00」「每 30 分钟」「12 月 12 日 15:00 一次」）、做什么、谁加的、上次结果、开关。点一行能改，「＋ 加一条」新建。
- 写入走设置页现有的「写入」，带 `rev`（同第 2 件 §3.5）。
- 在别的设备和手机上同样能看能改（走服务的请求，同第 2 件 §6）。
- 迁移：组件设置里的 `say {every_minutes, text}` 迁成一条 `id: say`、`every <N>m`、`agentTurn`、`createdBy: owner`。迁完以后不再写 `say`；旧版读到也不报错。

## 8. 和 OpenClaw 不同的地方

| OpenClaw | 这里 | 为什么 |
| --- | --- | --- |
| SQLite 存储 | `cron.json` + `log/cron-runs.jsonl` | 只有一个 Host、任务少，东家能直接看 |
| `sessionTarget` 有 main / isolated / current / session | 只有送进 Host 自己的终端 | Host 要另开终端，自己用 `rapp term` 派船员 |
| `script`、`on-exit`、`stream` 类任务 | 不做 | 巡检已经管着「出事就叫醒」 |
| `delivery` 发到聊天频道、webhook | 不做；出错叫醒 Host，增删任务发 info | 东家的通知走 rApp 自己的「需要你」 |
| 心跳（HEARTBEAT.md）已经并进 cron | 巡检（PATROL）不并进 cron | 巡检是 rApp 自己的回路，有滑块，并且会读屏幕、记快照 |
| 整点任务错开最多 5 分钟 | 不错开 | 一台设备只有一个 Host，不会挤 |
| 最多同时跑 8 条 | 最多同时跑 2 条 | 同上；东家的电脑也在跑别的 |
| 默认把错过的都补上 | 当天补一次（用户定） | 睡一觉起来别涌进一堆话 |
| 只有管理员能加命令任务 | Host 能加，但要东家批准（用户定） | Host 自己管任务，命令这一类由东家把关 |

## 9. 模型定的

1. 存储：`cron.json` + `log/cron-runs.jsonl`，见 §5。
2. 原语叫 `cron`，界面叫「定时任务」，英文小标签 SCHEDULE。
3. 字段名、`schedule.kind`、`payload.kind` 和命令名都照 OpenClaw，见 §3 和 §6。
4. 跑命令只在出错时叫醒 Host，一小时一次。
5. 东家停掉的任务，Host 不能自己再打开。
6. 由 Host 组件来执行，组件关着就不跑。
7. 并发、超时、退避、记录保留的数字，见 §4。

## 10. Host 加的跑命令任务要东家点头（用户定）

- Host 加的 `command` 任务，或者 Host 把一条任务改成 `command`、改了它的命令，任务先进「待批准」（`approval: "pending"`），这时不跑。
- 「需要你」里出一条：「Host 想加定时任务 <name>：<时刻> 跑 `<命令>`」，两个按钮「批准」「不要」。手机首页同样出这张卡。
  - 批准：任务写上 `approval: "ok"`，从下一个时刻开始跑。
  - 不要：任务停掉，标成东家停的（§6）。
- 东家自己加、自己改的命令任务不用批准。只改时刻或开关的，不用重新批准。
- `agentTurn` 送话任务不用批准：加了就跑，同时告诉东家。
- 这一点比 OpenClaw 严。OpenClaw 只让管理员加命令任务，Host 不是管理员。

## 11. 不做

- 系统级的 crontab 和 launchd。
- 跨设备的任务：一个 Host 只管它所在的那台设备。
- 按事件触发，比如文件变了、终端停了：巡检已经在做。
