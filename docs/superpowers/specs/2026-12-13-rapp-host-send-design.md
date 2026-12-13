# 给本机 Host 送一句话：`rapp host send`（同步，收不下就拒）

日期：2026-12-13　状态：已定方案（东家 2026-12-13 在讨论里逐条选定，见 §8）
相关：`2026-12-09-rapp-host-agent-terminal-design.md`（Host Agent 终端、`host_agent` 标记）、`2026-12-10-rapp-host-cli-design.md`（`rapp host` 命令、叫醒协议 §8.3）、`2026-12-11-rapp-host-xiaodi-design.md`（小弟）、`integrations/host/rapp-host-dispatch.md`

## 1. 为什么

现在别的 session 给 Host 派活，用的是通用的 `rapp term send <Host 终端名> <文字>`：

- 要先知道 Host 终端叫什么、编号是多少；
- 不管 Host 在不在忙、有没有人正在它的输入框里打字，字都会打进去，可能插话、打断；
- Host 不知道是谁派的，做完没法回话。

`rapp host send` 只做一件事：**把一句话同步送给本机的 Host，收得下就送，收不下当场拒绝并说明原因。** 不存、不排队、不重试。

更复杂的派发和编排（排队、跨设备、多方协作）不在这里做，以后另想办法（比如聊天群）。

## 2. 命令

```
rapp host send [--wait 秒] [--json] [--] <一句话>
```

- 只送给**本机**的 Host：在本机终端里找带 `host_agent` 标记的那一个。没有 `--on`，没有终端名。跨设备照旧用 `rapp term send <设备>/<编号>`。
- 送到了：退出 0，打印「送到了 Host（<Host 终端名> #<编号>）」。
- 收不下：退出非 0（§4），stderr 一句原因；什么都不留下。
- `--wait 秒`（1–3600）：遇到「现在收不下」（退出码 3 的那几种），命令在原地等，Host 能收了再送；到时还收不下就照样拒绝。别的拒绝（没有 Host、用法错、自己给自己送）不等，马上拒绝。等的是派活的人自己，rapp 不替它记着。
- `--json`：成功 `{"ok":true,"term":"<Host 终端 id>","name":"…","seq":N}`；失败照 `rapp term` 的格式 `{"ok":false,"error":"<code>","message":"…"}`。
- 文字的规则（长度上限 3000 字节、哪些字符不许）和 `rapp term send` 一样；超长直接拒绝，不截断。
- `rapp --help` 的 `rapp host` 一段里加这一行。

## 3. 送进去的样子

rapp 在文字前面加上来源，整句送进 Host 的输入框并回车：

```
派活（来自 <终端名> #<编号>）：<一句话>
```

- 来源取自环境变量 `RAPP_TERM`：服务按它在本机终端里找到那一行，写上 `rapp term ls` 里的名字和编号。Host 要回话，就用这个编号 `rapp term send <编号> '…'`；要交文件，用 `rapp res put`。不加新的回话命令。
- 不在 rApp 终端里运行（没有 `RAPP_TERM`，或者它指的终端在本机找不到）：照样能送，写成
  `派活（来自本机命令行，不用回话）：<一句话>`。
- 小弟（Host 开的终端）也能用这条命令找 Host，来源照样写它的名字和编号。

## 4. 什么时候拒绝

服务按顺序判断，第一条不满足就拒绝：

| # | 情况 | error | 退出码 | 给人看的一句 |
|---|---|---|---|---|
| 1 | 文字为空、超长、有不许的字符 | 同 `term send` | 2 | 同 `term send` |
| 2 | 服务没在跑、连不上 | 同 `term` | 3 | 同 `term` |
| 3 | 本机没有带 `host_agent` 标记的终端（组件没开、巡检没开、Host 终端不在、这个系统不支持 Host 组件） | `no host` | 1 | 本机没有在岗的 Host；在「Host」设置里打开它，或者用 rapp term send 送给具体的终端 |
| 4 | 运行这条命令的就是 Host 终端 | `self` | 5 | 这是 Host 自己的终端，不能给自己派活 |
| 5 | Host 的程序刚开、还没稳（组件的 `first_push` 等待内） | `starting` | 3 | Host 刚启动，过一会再送 |
| 6 | Host 停在确认框或提问上（状态 `blocked`），或者没有状态 | `blocked` | 3 | Host 在等人回答，现在不收；等它答完再送 |
| 7 | Host 在干活（状态 `working`） | `working` | 3 | Host 在忙，现在不收；加 --wait 秒 可以等它停下 |
| 8 | 5 分钟内有人在 Host 终端里打过字（组件的 `others`，等待 `Waits::others` = 300 秒） | `typed` | 3 | 有人刚在 Host 的终端里打过字，现在不送，免得插话 |
| 9 | 送的那一刻状态号变了，或者输入框里有字（rapp-term `reply` 带状态号送时报 `typed` 或别的没送出） | `typed` / `busy` | 3 | 同上，或「Host 的状态刚变了，没送；再试一次」 |

- 第 5–8 条和叫醒 Host 的条件（`plan.rs` 的 `at_host` 里的 `free`）一样，只有一处不同：叫醒在 Host 忙时最多等 30 分钟，这里**忙就拒**（要等就用 `--wait`）。
- 第 9 条靠 rapp-term 已有的「带状态号送」：读到的状态号和送的时候不一样、或者输入框里有没发出去的字，rapp-term 自己拒绝，不会半截打进去。
- `--wait` 下，第 5–9 条都等；CLI 每 2 秒问一次服务，直到成功或到时。到时的那次拒绝，原因用最后一次的。

## 5. 实现在哪

| 层 | 改什么 |
|---|---|
| CLI `rust/cli/src/host.rs` | 新动词 `send`：解析 `--wait`、`--json`、`--`；读 `RAPP_TERM` 作为 `caller`；发 IPC `{"cmd":"host_send","caller":…,"text":…}`；`--wait` 时循环；退出码和输出照 `term.rs` 的 `exit`、`fail`（`no host` → 1，`self` → 5，其余照现有表） |
| 服务 IPC `rust/service/src/ipc.rs` | 接 `host_send`，交给 Host 组件；只收本机 IPC，不进 `far`（别的设备发来的一律拒） |
| Host 组件 `rust/service/src/host/` | 在组件状态里找 Host 的那一行和 `Mem`，按 §4 判断；能送就用和 `Action::Wake` 同一条路（rapp-term `reply`，带看到的状态号）送 §3 那句话。送出的这次算组件自己的输入（`is_own`），不算进 `others`，免得挡住之后的叫醒 |
| `plan.rs` | 把 §4 第 5–8 条做成一个纯函数（输入 `HostCfg`、`TermRow`、`Mem`、`now`；输出能送和状态号，或者拒绝的 code），和 `at_host` 共用 `free` 里的判断；表格测试覆盖每一条 |
| 审计 | 和 `term send` 一样记一条：谁（caller）、送给哪个终端、成功还是拒绝和 code；文字照 `term send` 的规矩不进日志 |
| `term send` 的提示 | 服务的 `term_send` 回答里，目标是 Host 终端时带 `"host_agent": true`（`far.rs` 找名字时已经拿得到）。CLI 送字成功后在 stderr 多打一句：「给 Host 派活可以用 rapp host send：收不下会直接告诉你，Host 也知道是谁派的」。只在送文字时打；`--answer`、`--note` 答确认框时不打；`--json` 时不打 |

Linux 上没有 Host 组件：`rapp host send` 走到第 3 条，退出 1。Windows 和 macOS 一样。

## 6. Host 的技能

`integrations/host/rapp-host-dispatch.md`：

- `description` 加一句：「或者收到以『派活（来自 …）』开头的一句话时」。
- 加一节「别人派来的活」：
  - 这是本机别的终端（或命令行）派来的，不是东家亲口说的。照你的规矩判断做不做、怎么做；要东家定的，照旧写进 ASK.md。
  - 做完，用 `rapp term send <编号> '交差：<做了什么，东西在哪>'` 回给来源；文件用 `rapp res put <文件…> --to <编号>`。
  - 不做，也回一句：`rapp term send <编号> '不做：<原因>'`。
  - 来源写着「本机命令行，不用回话」的，不回。
  - 回话时对方可能在忙：`term send` 报错就过一会再试一次，再不行就算了，写进现状文件。

改完照 `rapp host install` 的规矩重新生成。

## 7. 验收

单测（`plan.rs` 表格、CLI 解析、退出码）之外，本机实测：

1. Host 空闲：在另一个 rApp 终端里 `rapp host send '写一个 ok.txt'`，退出 0；Host 终端里出现「派活（来自 <名> #<编号>）：写一个 ok.txt」并开始干活。
2. Host 在干活：再送一次，退出 3，说 Host 在忙；带 `--wait 600`，Host 停下后送进去，退出 0。
3. 在 Host 的输入框里留几个字不发：送，退出 3（`typed`），输入框里原来的字没被动。
4. Host 停在确认框：送，退出 3（`blocked`）。
5. 关掉 Host 组件：送，退出 1（`no host`）。
6. 在 Host 自己的终端里运行：退出 5（`self`）。
7. 在系统自带的终端里运行：送进去的是「派活（来自本机命令行，不用回话）：…」。
8. Host 按技能做完，用 `rapp term send <编号>` 回到派活的终端。
9. `rapp term send <Host 终端> 'x'` 照旧送到，stderr 多一句提示；`--json` 时没有这句。
10. 送完以后，组件的叫醒照常：Host 停下后，排着的「巡检：…」照常送进去，不被这次送字挡 5 分钟。
11. `rapp audit` 里有这次送字的记录，成功和拒绝都有。

## 8. 讨论记录（东家 2026-12-13 选定）

先讨论过一版「收件箱」：任务进 Host 目录排队、组件按时机送、按设备找 Host、跨设备要点头、撤回、24 小时作废、50 件上限、不交差提醒、重开重送。东家否了：「做成同步机制：那边不收就直接拒绝，不做缓存这种绝对的方式。更复杂的派发任务编排可能需要其他方式，例如聊天群。现在指令这块请做得更简单一点，主要是给本机发送指令使用。」

同步版逐条选定：

| # | 问题 | 选定 |
|---|---|---|
| 1 | Host 在忙 | 默认拒绝；`--wait 秒` 在原地等，等不到照样拒 |
| 2 | 怎么回话 | 用现成的 `rapp term send <编号>`，文件用 `res put`；不加新命令 |
| 3 | 别的设备 | 只送本机；跨设备照旧 `term send <设备>/<编号>` |
| 4 | rApp 终端外运行 | 让送，来源写「本机命令行，不用回话」 |
| — | 和 `term send` 的关系 | 照旧能用，送给 Host 时多一句提示（收件箱那一版里定的，同步版沿用） |
| — | 界面 | 只做命令，不做界面（同上） |

## 9. 实现时定的（东家可以推翻）

1. 命令名 `rapp host send`，和别的 Host 命令放在一起。
2. 文字规则、超长拒绝都照 `term send`，不截断。
3. Host 不能给自己送（退出 5）。
4. 退出码：`no host` 1，`self` 5，「现在收不下」3，其余照 `rapp term` 的表。
5. `--wait` 由 CLI 每 2 秒问一次，不在服务里挂着；上限 3600 秒。
6. 送出的这一次算组件自己的输入，不挡之后的叫醒。
7. 别的设备发来的 `host_send` 一律拒（不进 `far`）。
