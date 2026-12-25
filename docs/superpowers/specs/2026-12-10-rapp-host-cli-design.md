# Host 能力分层第 1 段：`rapp host` 命令、组件巡检、跨 harness 技能（host-cli-p1）

日期：2026-12-10。依据：Host 目录下的 `实验/产品规划-Host能力分层.md`（§5 第 1 段）、派活单 `派活/host-cli-p1-任务单.md`、原型 `bin/host`、`巡检清单.md`、`角色说明.md`。

## 1. 为什么做

Host 现在一天巡检花 $11–24，几乎都花在“叫醒模型看一眼终端”上。巡检里机械的部分（看终端、和上一轮比、去重发汇报、读等你定、看规则文件）每次做法都一样，不需要模型。原型 `bin/host`（Python）证明了这条路走得通，但它只在这台 Mac 上、靠 Host 自己起后台 loop、技能和规则各写一份。

第 1 段把原型的行为搬进 rapp：

- **命令**：`rapp host …`，三个系统都能跑，输出给程序读。
- **组件**：rapp 服务里的 Host 组件按时跑巡检，**不叫醒模型**；只在要判断时，把“巡检：<原因和事实>”送进 Host 终端。
- **配置**：Host 目录里一份 `rapp-host.json`，放东家的规矩。
- **技能**：仓库里一份源文件，`rapp host install` 按工具表生成各家的格式（Claude Code、Antigravity 的技能目录，Codex、OpenCode 和别的程序的 `AGENTS.md` 一节）。

### 目标

1. Host 不再自己起 loop：装上新版、打开组件的巡检开关后，日常巡检全在服务里做。
2. 汇报和原型一样：同样的 key、同样的去重、同样的日志行。东家手机上看到的不变。
3. 只在 4 种情况叫醒 Host：等你定有新答复、Host 规则文件被改、rapp 出错、巡检自己出错。叫醒时把事实带上。
4. 老的 `say` 配置照旧能用，当“每隔很久送一次”的保底。

### 不做（第 1 段之外）

等你定改成 CLI 存储、接「需要你」、日报材料收集（collect）、`term watch`、用量记录和提醒、会话重开、agy 和 opencode、多设备互相派活。

### 反目标

- 不能比原型多发、重发汇报（手机被刷屏就是失败）。
- 不能在 Host 正在打字或在确认框时往它的终端里送字。
- 不能把模型需要判断的事（怎么回答等你定、规则改了该怎么做）写死进程序。

## 2. 分层原则

| 层 | 放什么 | 第 1 段里的东西 |
|---|---|---|
| 命令（Rust，`rapp host`） | 每次做法都一样、不需要模型、要跨系统、输出给程序读 | diff、decide、rules、emit、patrol、init、status、install |
| 组件（服务里常驻） | 定时循环、叫醒 Host | Host 组件里跑巡检、排队叫醒、送“巡检：…” |
| 技能（给模型看） | 要判断、要措辞、要把几条命令串起来 | 被叫醒后怎么处理（rapp-host-patrol）、派活（rapp-host-dispatch） |
| 配置（Host 目录） | 东家定的规矩 | `rapp-host.json` |

总规矩：**只在要判断时叫醒模型，叫醒时把事实带上**。

## 3. 方案比较（已定：方案 A）

- **A. 巡检逻辑放进一个纯 Rust 库 crate `rapp-patrol`，命令和组件各接自己的输入输出。** 库只做“读文件、算变化、决定发什么、写文件”；拿终端列表和发汇报由调用方做：命令走本机 IPC（`term_ls`、`emit`），组件在服务进程里直接问 rapp-term、直接进发送队列。一份逻辑，两处调用，测试全在库里，不用起服务。
- B. 组件定时起子进程 `rapp host patrol`。最省代码，但服务要找到 CLI 的路径（三个系统装法不同），子进程的退出码和输出要再解析一遍，出错难区分；Windows 上服务和 CLI 不在同一个会话时还要另想办法。
- C. 巡检逻辑写在服务里，命令通过新 IPC 命令请服务代跑。命令离不开服务，`--dry-run` 和测试都要起服务；Linux 上组件不支持，命令也就跟着不能用。

选 A：一份逻辑、可单测、Linux 上命令照样能用。

## 4. 配置文件 `rapp-host.json`

放在 Host 目录根上，JSON（仓库里组件配置、`config.json` 都用 JSON）。所有字段可省，省了就用默认值；不认识的字段报错（防手误）。`rapp host init` 写出一份完整的默认配置，东家照着改。

```json
{
  "version": 1,
  "every_minutes": 15,
  "report": {"bad": true, "recovered": true, "status": true, "decide": true, "daily": true},
  "blocked_rounds": 0,
  "files": {"decide": "等你定.md", "status": "现状.md", "log": "实验/巡检日志.md"},
  "watch": ["巡检清单.md", "角色说明.md", "CLAUDE.md", "AGENTS.md", ".claude/settings.json", ".claude/skills", "rapp-host.json"],
  "max_events": 2000,
  "profile": {"name": "taichi-mori", "since": "2026-12-10"}
}
```

| 字段 | 意思 | 默认（= 现在 巡检清单.md 的规矩） |
|---|---|---|
| `every_minutes` | 组件多久跑一轮，1–1440 | 15 |
| `report.bad` | 有终端变成 blocked 或 error 就发 `patrol` | 开 |
| `report.recovered` | 有终端从这两种恢复（或带着这两种没了）就发 `patrol` | 开 |
| `report.status` | 现状.md 手上第 1 件事变了就发 `status` | 开 |
| `report.decide` | 等你定新出现的待定发 `ask decide-<序号>`，答复后发 `clear` | 开 |
| `report.daily` | 每天第一轮发 `daily` | 开 |
| `blocked_rounds` | blocked 要连着几轮（状态号不变）才报；0 = 一出现就报 | 0 |
| `files.decide/status/log` | 等你定、现状、巡检日志的位置，相对 Host 目录；写 `null` 就不用这份文件 | 如上 |
| `watch` | 要盯的规则文件或目录，相对 Host 目录 | 如上 |
| `max_events` | 事件记录最多留几条 | 2000 |
| `profile` | Host 的档案设定：`name`（最多 40 个字）、`since`（入职日，本地日期，不能晚于今天）、`avatar`（Host 目录里的相对路径，PNG 或 JPEG，不超过 512 KB）、`versions`（最多 50 条，每条 `since` 和最多 60 个字的 `note`）。写法和检查见 `2026-12-10-rapp-host-profile-p1-design.md` §4.1；`rapp host init` 写新配置时带上，`name` 是终端的名字、`since` 是今天 | 不写就没有档案设定 |

路径只能是 Host 目录里的相对路径：不许绝对路径、不许 `..`。

## 5. 状态目录 `.rapp-host/`

Host 目录下的隐藏目录，只由 `rapp host` 和组件读写。原型的 `state/` 不碰，两边可以并存（迁移时先停原型）。

| 文件 | 内容 |
|---|---|
| `terms.json` | 上一轮的终端：编号 → 名字、状态、状态号、前台程序、目录、谁开的；外加 blocked 已连着几轮 |
| `decide.json` | 上一轮的等你定条目：序号、done、文字 |
| `env.json` | 上一轮规则文件的标记：相对路径 → 修改时间（秒）和大小 |
| `sent.json` | 每个 key 上次发的：时间、内容（不含开头的时间）、结果（sink 真假和原话） |
| `events.json` | 事件：日期、终端名、what（blocked/error/recovered） |
| `round.json` | 上一轮的时间、谁跑的（cli/组件）、结果一句话、上一次的错误（叫醒去重用） |
| `wake.json` | 排队等送进 Host 终端的叫醒原因 |
| `names.json` | 旧中文名的提醒（英文名规格 §4.2）：提醒过没有、`rename` 做过没有、下一轮要不要告诉 Host 改过名、哪些旧名文件又出现了已经说过 |
| `rename-backup-<时间>/` | `rapp host rename --yes` 动手前的整份备份，按原来的相对路径放；不自动删 |
| `lock` | 一轮巡检的锁（`create_new` 建，10 分钟没动算过期） |
| `days.jsonl` | 日账：每个本地日一行（工时、忙碌时长、自己干的、任务数、token、工作量、工资、整台设备的工作量、在岗和停工分钟）。永不清。只由 Host 组件写，写法同上 |
| `attendance.jsonl` | 考勤：断档一行一段，`from`、`to`（没回来时没有）、`why`（`service`、`off`、`term`）、`back`（`rapp`、`start`）。只由 Host 组件写 |
| `beat` | 心跳：内容 `{"day","up_s"}`，文件的修改时间就是最后一次心跳，每分钟一次 |

所有写都是“写临时文件再改名”，改名失败（Windows 上文件被别的进程开着）重试 5 次、每次隔 100 ms。日志文件是追加写。

## 6. 命令

都在 `rapp host` 下；都认 `--dir <目录>` 和 `--json`。不写 `--dir` 时依次看环境变量 `RAPP_HOST_DIR`、当前目录。除了 `init` 和 `install`，目录里没有 `rapp-host.json` 就报“这里不是 Host 目录，先运行 rapp host init”，退出码 2。

| 命令 | 做什么 | 写不写文件 | 原型对应 |
|---|---|---|---|
| `rapp host init` | 没有 `rapp-host.json` 就写一份默认的（有就不动）；存下终端、等你定、规则文件当作“上一轮”；有 `实验/已发.md` 或 `已发.md` 且还没有 `sent.json` 就导入。不发任何东西 | 写 | `host init` |
| `rapp host status` | 配置对不对、上一轮什么时候谁跑的、结果、排队的叫醒、组件巡检开没开 | 不写 | `host start` 的报告部分 |
| `rapp host diff` | 看终端，和上一轮比，打印变化、坏了的、恢复的 | 不写 | `host snap` |
| `rapp host decide` | 等你定：待定的、新出现的、新答复的序号 | 不写 | `host decide` |
| `rapp host rules` | 规则文件哪些被改、多了、删了 | 不写 | `host env` |
| `rapp host emit <key> <文字> [--level info\|ask\|clear] [--force]` | 以时间开头发一句；和上次一样且上次送达就不发；没送达重发 1 次；记进 `sent.json` | 写 | `host emit` |
| `rapp host patrol [--dry-run]` | 一轮巡检（§7）。退出码 0 = 没有要 Host 判断的事，10 = 要（原因打在最后一行），1 = 没跑成 | `--dry-run` 不写、不发 | `host patrol` |
| `rapp host install --harness <程序名>` | 生成技能（§9） | 写 | — |
| `rapp host rename [--yes]` | 把目录里的中文文件名换成英文名（英文名规格 §4.3）。不带 `--yes` 只列出改名、改引用、认不出的中文名、冲突；带 `--yes` 先备份再改，失败全部恢复（退出码 1）；有冲突什么都不改（退出码 2） | 不带 `--yes` 不写 | — |
| `rapp host profile [--json]` | 看 Host 的档案：名字、入职、版本，今天、这一期和累计的出勤、工时、工作量、工资。只读 `rapp-host.json`、`days.jsonl`、`attendance.jsonl`，不需要服务在跑 | 不写 | — |

不搬：`usage`（用量记录不在第 1 段）、`watch`（第 2 段的 `term watch`）、`loop`、`start`（由组件代替）。

## 7. 一轮巡检（库 `rapp-patrol`）

和原型 `cmd_patrol` 一一对应：

1. 拿锁。拿不到：命令报“另一轮巡检正在跑”退出 1；组件跳过这一轮。
2. 读配置和状态。没有上一轮的终端快照：命令报“先运行 rapp host init”退出 10；组件当成第一轮（存下快照，不报变化）。
3. 拿终端列表（调用方给）。失败：写一行日志“没看成：<原因>”，叫醒原因“rapp term ls 失败：<原因>”，结束。
4. 和上一轮比（规则同原型 `diff`）：没了、多了、类型变了（状态，或 shell / 在跑某程序）、blocked 状态号变了。坏 = 新变成 blocked/error（`blocked_rounds` > 0 时，blocked 要连着够轮数、状态号不变才算）；恢复 = 从 blocked/error 变成别的，或带着它们没了。
5. 等你定：认 `- [ ] ` 和 `- [x] ` 开头的行，按出现顺序编号。新出现的待定、新答复的（上一轮没 done、这一轮 done）。只读，不改这份文件。
6. 规则文件：标记和上一轮比。
7. 现状.md 的“最近一次巡检：…”改成现在。
8. 决定要发的汇报（同原型 + 巡检清单第 4 步）：`patrol`、`status`、`decide-<n>`（ask / clear）、`daily`。每条交给调用方发，发完把结果记回来。去重和重试规则同 `rapp host emit`。
9. 写一行日志：`时间 | 终端数 | 一句话（rapp） | 发了哪些 key 和结果，没发写“没变化，没发”`。时间写 `YYYY-MM-DD HH:MM <时区>`，时区是 UTC+9 时写 JST（和原型的日志一致），别的写 `UTC+h` 这种。
10. 不是演习就存下这一轮的快照、事件、发送记录、`round.json`。
11. 叫醒原因：等你定第 n 条有了答复（带上答复的文字，截到 200 字）；规则文件被改了（列出哪些）；汇报没送到（两次都 sink:false）；第 3 步的 rapp 出错；这一轮自己出错（配置读不了、状态写不进、等你定读不了等）。“rapp 出错”和“自己出错”两类只在原因和上一轮记下的不一样时才算新的，一轮正常就清掉，免得每 15 分钟叫醒一次。

`daily` 文字同原型：“<日>（上一个有巡检的日子）巡检了 N 轮，blocked 过：…，error 过：…”；轮数数日志里以那天日期开头的行；事件优先用 `events.json`，没有就从日志里认“X 从 Y 变成 blocked/error”。

## 8. 组件：巡检和叫醒

### 8.1 配置

Host 组件的设置加一个字段 `"patrol": true|false`，默认 false。其余（`dir`、`start`、`name`、`say`）不变，`config_version` 仍是 2：老配置不带这个字段，照旧解析、照旧工作。老版本的服务收到带 `patrol` 的设置会报“unknown setting”，所以要先升级再打开。

### 8.2 跑巡检

`patrol` 开着时，组件每次看终端（30 秒一次）顺带看一眼：离上一轮（`round.json` 里的时间，不管是命令还是组件跑的）够不够 `every_minutes`。够了就跑一轮：

- 终端列表：问本机 rapp-term 的 `told`（和 `rapp term ls` 同一份数据）。
- 发汇报：进服务自己的发送队列（和 `rapp emit` 同一条路）；队列不收（没有中心服务）当作 sink:false。
- 文件读写放在单独的线程里、限时 10 秒，免得一个挂住的磁盘拖住组件。
- 这一轮的叫醒原因追加进 `wake.json`。
- Host 目录里没有 `rapp-host.json`：组件显示“部分可用（Host 目录里没有 rapp-host.json）”，不跑。

### 8.3 叫醒协议

`wake.json` 里有排队的原因时，组件在下次能送字时把这句送进 Host 终端：

```
巡检：<原因 1>；<原因 2>…
```

- 截到 rapp-term 一次能收的长度（3000 字节），在字符边界截，末尾加“…”。
- 送的时机和 `say` 一样稳妥：Host 的程序在前台、状态不是 blocked、5 分钟内没有别人打字、带着看到的状态号送（状态变了就不送，下次再试）。Host 在忙（working）时先等它停；忙超过 30 分钟（状态可能卡了）就照送。
- 送成功：把送出的这些原因从 `wake.json` 里去掉，并算作一次 `say`（`say` 的计时从这时重新算）。
- 送不出去（被打字挡住等）：沿用现有的“输入框里有字”提醒。

### 8.4 保底

`say` 不变：东家可以把它设成很久一次（比如 240 分钟送“巡检”），当作模型还在的保底。

### 8.5 升级（可靠性第 1 步 B，2026-12-25）

- 有 Host 组件的设备，发现新版本不再叫醒 Host 去运行 `rapp update`：本机服务自己下载、自己装（在线升级规格 §4.3 ④）。
- 装好以后，清单 `latest.json` 的 `host` 有一句话，就排一条叫醒「已升级到 <版本>。要你做：<那句话>」，同一版本只一次；没有 `host` 就不叫醒。
- 装不上（连着 3 次失败，或新版本出来 24 小时还没装上），直接发「需要你」给东家，不经过 Host。
- 清单的 `urls`（多个下载来源）、先问官网再问 GitHub、读系统代理，见在线升级规格 §4.2、§4.3。
- 技能 `rapp-host-patrol` 跟着改：升级不用 Host 管；Host 以前自己加过的定时任务 `rapp-update` 让它自己删掉（程序不删 Host 目录里的东西）。

## 9. 技能跨 harness

- 源文件：`integrations/host/rapp-host-patrol.md`、`integrations/host/rapp-host-dispatch.md`。头信息只有 `name`、`description`；正文只用 `rapp …` 命令。CLI 编译时把它们收进去（`include_str!`），所以装哪个版本就生成哪个版本的技能。
- 删掉旧的 `integrations/claude-code/rapp-host-{patrol,dispatch}/` 和 `integrations/AGENTS-host.md`，仓库里只留源文件。
- `--harness` 收任何合法的程序名（字母、数字、`.`、`_`、`-`，不以 `-` 或 `.` 开头，最长 64），写法查工具表 `rapp_patrol::tools`（Host 设置规格 §3.3）；不在表里的按 `AGENTS.md` 写。
- `rapp host install --harness claude`：写 `<Host 目录>/.claude/skills/<name>/SKILL.md`（源文件原样）。
- `rapp host install --harness agy`：写 `<Host 目录>/.agents/skills/<name>/SKILL.md`（源文件原样；agy 1.5.28 实测读得到工作目录里的这份技能）。
- 每次 install 还按工具往 Host 目录的配置里补上「不碰 rApp 数据目录的 `local/`」的规则（Claude Code 的 `.claude/settings.json`、OpenCode 的 `opencode.json`；规格 exec-permission §4.12），`--json` 里是 `guarded`。
- `rapp host install --harness codex`（`opencode` 和表外的程序同样）：在 `<Host 目录>/AGENTS.md` 里写一节，夹在 `<!-- rapp host install: begin -->` 和 `<!-- rapp host install: end -->` 之间；有这一节就整节替换，没有就加在末尾，没有文件就新建。每个技能一个 `## <name>` 小节，第一行写“什么时候用：<description>”，正文的标题往下降一级。
- 换工具时去掉给别的工具装过的技能（只删仍是原样的 `rapp-host-*` 技能文件和 `AGENTS.md` 里那一节），`rapp-host.json` 写了 `watch` 的，把新技能的位置补进去（Host 设置规格 §3.3）。
- 装完如果已经有 `.rapp-host/env.json`，就把规则文件的标记更新到现在（写的、删的、补进 `watch` 的都算），免得自己装的技能把 Host 叫醒。
- 技能内容：patrol 改成“被叫醒后怎么处理”：按“巡检：…”里的原因分别处理；收到光秃秃的“巡检”（保底）先 `rapp host status`，组件巡检没在跑就手动 `rapp host patrol`。dispatch 照旧，去掉和巡检矛盾的说法。

### 规则冲突的改法（Host 替东家定的第 1 条）

- blocked：一出现就报（`blocked_rounds: 0`），由巡检报，技能里不再写“跨一轮才提”。
- 要东家定的事：写进 等你定.md 的 `- [ ]` 行，下一轮巡检用 `rapp emit ask --key decide-<序号>` 发到手机；急的用 `rapp host emit decide-<序号> '<问题>' --level ask` 马上发。技能里不再写“在自己的终端里提问”。
- 日志：写进 `rapp-host.json` 的 `files.log`（`rapp host status` 会打印它），不再写死 `patrol.log`。

## 10. 三个系统

- 库和命令里没有按系统分的代码：路径一律 `Path::join`，配置里的相对路径用 `/` 写、按段拼；文件替换用 `std::fs::rename`（Windows 上也覆盖已有文件），失败重试。
- 前台程序是不是 shell：比较前把名字转小写、去掉 `.exe`，名单含 zsh、bash、fish、sh、dash、ksh、tcsh、csh、cmd、powershell、pwsh、nu。
- 锁用 `create_new`，三个系统一样；不靠进程号判断死活（沙箱里看不到别的进程），只看锁文件的修改时间。
- Host 组件仍只在 macOS 和 Windows 上支持（`supported()` 不变）；Linux 上命令照样能用，巡检由 Host 自己（或 cron）跑 `rapp host patrol`。
- 验证：macOS 上跑库、CLI、服务的测试和 clippy；`cargo check` 交叉检查 `x86_64-pc-windows-msvc` 和 `x86_64-unknown-linux-gnu`。这一段没有 `cfg(windows)` 的新代码。

## 11. 迁移：Host 从 bin/host 换到 rapp host

1. 等带这一段的版本发出来，本机装上（`rapp --version` 看版本）。
2. Host 停掉自己起的 `bin/host loop`（结束那个后台任务）。
3. `rapp host init --dir ~/rapp/agent/250068177`：写出默认的 `rapp-host.json`（默认值就是现在的规矩）、存下快照、导入 `实验/已发.md`（所以已经问过的 decide-7、今天发过的 daily 都不会重发）。
4. 对照一次：`rapp host patrol --dry-run` 和 `bin/host patrol --dry-run` 打印的变化、要发的 key 应该一样。
5. `rapp host install --harness claude --dir …`：覆盖 `.claude/skills/rapp-host-{patrol,dispatch}`。
6. 打开组件巡检：`rapp components set host '{"dir":"…","start":["claude"],"name":"taichi-mori","say":{"every_minutes":240,"text":"巡检"},"patrol":true}'`（整份替换，原来的字段要一起写；`say` 改成很久一次当保底）。
7. 东家改 `巡检清单.md`、`角色说明.md` 里关于 `bin/host` 的几句：日常巡检由 rApp 组件跑，收到“巡检：…”按技能处理。
8. `bin/host` 留作对照，不再起 loop。用量记录（`bin/host usage`）第 1 段没有搬，想继续记就让 Host 每天手动跑一次，或等第 2 段。

回退：`patrol` 改回 false，重新起 `bin/host loop --until-wake`。

## 12. 和 bin/host 的对应

| bin/host | rapp host / 组件 | 差别 |
|---|---|---|
| `init` | `rapp host init` | 多写配置文件、导入已发.md |
| `snap` | `rapp host diff` | 改名，和规划文档一致 |
| `decide` | `rapp host decide` | 同 |
| `env` | `rapp host rules` | 改名；标记多了文件大小 |
| `emit` | `rapp host emit` | 发送记录在 `.rapp-host/sent.json`，不再改 已发.md |
| `patrol` | `rapp host patrol`、组件 | 日志行标“（rapp）”；规则读配置 |
| `loop`、`start` | 组件 + `rapp host status` | 不需要 Host 起后台任务 |
| `usage`、`watch` | 不搬 | 第 2 段 |

## 13. 实现时定的（东家可以推翻）

1. 方案 A：新 crate `rust/patrol`（`rapp-patrol`），纯逻辑，输入输出由调用方做。
2. 配置文件名 `rapp-host.json`，状态目录 `.rapp-host/`；不和原型的 `state/`、已有的 `config.json` 混用。
3. 命令名：`diff`（规划文档的叫法）代替 `snap`，`rules` 代替 `env`；汇报去重的命令叫 `rapp host emit`，级别用 `--level`。
4. 组件的巡检开关放在组件设置（`patrol`），间隔和规矩放在 `rapp-host.json`：开关是“谁来跑”，文件是“东家的规矩”；init 不会自动打开组件巡检，免得和还在跑的原型 loop 重复发汇报。
5. 组件和命令共用 `round.json` 的时间：手动跑过一轮，组件就顺延。
6. 两类出错的叫醒只在原因变了时才算新的。
7. Host 在忙时叫醒最多等 30 分钟。
8. 日志行末尾标“（rapp）”，和原型的“（脚本）”区分。
9. 技能名不变（rapp-host-patrol、rapp-host-dispatch），装的时候直接覆盖 Host 目录里的旧版。
10. 规格的独立“建造者检查”没有另派代理做（额度紧），由最后的整分支评审一并看。
11. 整分支评审后补的（2026-12-10）：
    - `decide-<n>` 已经 ask 过（送达、不是 clear）就不再问，不管文字一样不一样：Host 急着用 `rapp host emit` 问过的，下一轮不重问。
    - 叫醒原因在保存快照之前先排进 `wake.json`：一轮半路写失败，原因不会丢。
    - 组件巡检开着时，命令跑的 `rapp host patrol` 也把原因排进队（宁可多送一次，不丢）。
    - `term_ls` 说有终端没回应（busy）时，没出现的终端按上一轮算，不报“没了”。
    - 叫醒句子按整条原因装，装不下的留到下一句；只把装进去的从队里去掉。队列的读写都拿锁。
    - 答复的叫醒原因写成“等你定第 N 条（问题前 60 字）有了答复：答复”，免得长问题把答复截掉。
    - `rapp host install` 只把它自己写的文件记成“没改过”，东家同时改的规则照样叫醒。
    - `blocked_rounds > 0` 时，没报过的 blocked 恢复了也不报。
    - 日报只数日志里像巡检行的行（至少 3 个“ | ”）；技能改成 Host 的处理记录写进现状文件，不往巡检日志里加行。
    - 组件发的汇报带上 Host 终端的 `session`，和以前 Host 自己 `rapp emit` 一样。
    - `rapp host emit` 送出去了但记不下（锁等了 10 秒还拿不到）时退出 0，打一句警告。
