# Host 组件：开机上岗、按时巡检、卡住提醒

> 2026-12-09 起，`2026-12-09-rapp-host-agent-terminal-design.md` 改了本文 3 处：定时送的话由用户写（`say` 取代 `patrol_minutes`，rapp 不带默认的话）；去掉停在确认框的提醒（`blocked_minutes`），只留「定时送话停了」那一种，`key` 改成 `host-say-stuck`；Host 终端在列表里有标记。写到这 3 处的地方以新规格为准。

来源：RAPP-261207-03、RAPP-261207-04。方案见任务单（sotvault `project/rapp/2026-12-07-claude-rapp-host-support-one-shot-tasklist.md` 第 1、4 节）；用户让执行任务单就是批准。标【任务单】的是任务单里定的，用户没有逐条确认；标【实现时定】的是执行的会话定的。

## 决定

1. **Host 的终端可以自己把命令跑起来**，别的终端仍然是“命令填好，按回车才跑”（恢复规格的 R4）。例外只给 `host` 组件配置里那一个名字的终端。【任务单】
2. 由服务里的组件 `host` 来开，**默认关**。【任务单】
3. 回到岗位时开新会话，不接旧会话。【任务单】
4. 巡检由组件按时往终端送“巡检”2 个字。【任务单】
5. 停在确认框满 `blocked_minutes`（默认 2），发 1 次“在问你”的提醒。【任务单】默认值的依据见下一节。
6. 先只支持 macOS；Windows 和 Linux 上显示为不支持。【任务单】Windows 在 2026-12-08 打开（46d893a39）。**2026-12-29 起 Linux 也打开**（东家：树莓派上设不了 Host，报「这台设备不支持」）：三个平台都支持。Linux 上和 macOS 不一样的地方：
   - **终端开在哪**：没有桌面的（无界面包、树莓派）开在 tmux 里（无界面规格 §3），要先装 tmux，`install.sh` 会查；ssh 上去 `tmux ls` 能看到，`tmux attach -t <名字>` 能一起看。有桌面的 Linux 开在它的终端软件里，不保证不抢到前台。tmux 没装、也没有桌面时，组件状态里是 rapp-term 打不开终端的原因。
   - **沙箱**：Claude Code 在 Linux 上的沙箱靠 bubblewrap 和 socat，要先装（`sudo apt-get install bubblewrap socat`）。没装时 Claude Code 照样起来，只是命令不进沙箱（官方文档：除非设了 `sandbox.failIfUnavailable`）；rApp 的检查只看设置里 `sandbox.enabled`，不看沙箱真起没起。
   - **沙箱里连不上 rApp**：Claude Code 在 Linux 上不认 `sandbox.network.allowUnixSockets`（只有全放的 `allowAllUnixSockets`）。所以 Host 和带 `--sandbox` 的小弟在沙箱里跑 `rapp …` 连不上 `local/ipc.sock`，Claude Code 会请东家点头，把这条命令放到沙箱外跑。**已知问题，不解决**（2026-12-29 定）：Linux 上先不支持 Claude Code 在沙箱里用 `rapp …`，也不放开全部 Unix 套接字（`allowAllUnixSockets`），这件事不再往下做。巡检、叫醒、送话由服务直接往终端里打字，不受影响。
   - **定时任务里的命令**：macOS 上在 `sandbox-exec` 里跑；Linux 上 2026-12-31 起在 bubblewrap 里跑（linux-parity）：`local/` 盖成空的，只放回 `ipc.token`、`ipc.sock`；没有 `bwrap` 就不跑，和 macOS 没有 `sandbox-exec` 一样（`cron.rs` 的 `walled`、`bwrap_wall`）。
   - **在线升级**：无界面包（`linux-arm64-headless`）有在线升级，「新版本叫醒 Host 升级」照样做；有桌面的 Linux 包没有在线升级，不叫。
   - `osascript` 的提醒只在 macOS 上说。

## 确认框的现状（2026-12-07 实测，0.15.142）

- Host 的终端弹出权限确认时，状态是 `blocked` / `permission`，几秒内发到中心服务。4 秒后另一台 Mac 打开了这个终端，再过 6 秒确认框没了；是谁答的，日志里没有。
- 从代码看，`blocked` 的终端会进「需要你」，手机首页有一张能直接答复的卡片。**Host 的权限确认在手机上有没有出现、显不显眼、能不能直接答复，没有确认**：第 2 次测试的命令被直接放行，没有弹框；用户那时在手机上看到并答复的，多半是执行会话自己的提问（另一个终端）。
- 任务单定的是：确认手机上本来就有这一条，默认值才改成 0，否则保持 2。没有确认，所以保持 2。代价是手机上可能重复一条。

## 组件

`id` 是 `host`；名字「Host」；说明「开机后让这台电脑的 Host 回到岗位，按时巡检，卡住时提醒你」；默认关；`config_version` 1；`supported` 在 macOS、Windows、Linux 上为真（见决定 6）。

| 字段 | 含义 | 默认 |
| --- | --- | --- |
| `dir` | Host 的目录，在这里启动 | `<数据目录>/agent/<设备 id>` |
| `start` | 启动命令，字符串数组。第 1 个是程序本身，用它认前台程序。用 OpenCode 写 `["opencode"]`（它读目录里的 `AGENTS.md`） | `["claude"]` |
| `name` | 终端的名字 | `host` |
| `patrol_minutes` | 每隔几分钟送一次“巡检”，0 是不送 | 15 |
| `blocked_minutes` | 停在确认框几分钟后提醒，0 是不提醒 | 2 |

`check` 拒绝：不是对象、有不认识的字段、类型不对；`start` 为空、第 1 个为空、含控制字符；`dir` 不是绝对路径、不存在、含控制字符；2 个分钟数为负或不是整数；`name` 经 `session_name` 会变样（那样永远对不上名字）；`cd` 加启动命令超过 2000 字节。错误文字不带配置里的值（它会进日志）。

**存着的配置**在启动时另查一遍，只是不查 `dir` 在不在：目录暂时不见（外接盘没挂上）不能变成“用默认配置开一个叫 host 的终端”，而是显示原因，目录回来就接着做。存着的配置真的有错时，组件什么都不做，状态显示“配置有误”。【实现时定】

## 判断（每 30 秒，纯函数）

`fn next(cfg: &HostCfg, terms: &[TermRow], mem: &Mem, now: u64) -> Vec<Action>`

| 动作 | 什么时候 |
| --- | --- |
| `Open` | 没有名字完全相同的终端，`dir` 在，而且过了上次开窗口的等待时间 |
| `Type` | 有这个终端，前台是它自己的 shell，停在空的提示符 |
| `Nudge` | 组件最近开的那个终端，前台是 shell，开窗头几秒以后没人打过字，开窗满 5 秒、命令行不空满 3 秒，还没送过启动命令：读屏幕，确实是空提示符就送 1 个回车（见「终端名跟着名字走」一节） |
| `Push` | Host 的程序在前台，有状态且不是 `blocked`，到了巡检的时间；正在干活（`working`）就等它停下；这一段 `working` 满了 1 个间隔就照送 |
| `Remind` | 这一次 `blocked` 已满 `blocked_minutes`，还没有提醒过；或者巡检因为没发出去的字停了 10 分钟，5 分钟内没人打字，还没有提醒过 |
| `Clear` | 提醒过的那一次 `blocked` 结束了，或者巡检恢复了（包括终端没了、组件被关掉） |
| `Degraded(原因)` | 见下面 |

### 4 条不能出事的

1. **不替人答复。** `blocked` 时不送“巡检”。送的时候带上刚看到的 `ps.seq`：holder 在锁里核对，状态变了、或者这个状态开始后有人打过字，就拒绝（`reply.rs` 现有的规则），下一次再试。窗口自己送来的焦点、鼠标和查询应答不算打字，不然有人点一下 Host 的窗口，巡检就一直被拒绝。程序没有状态（`ps` 为空）就看不出是不是确认框，也不送。正在干活时，确认框可能已经弹出来、状态还没报到，所以先等它停下；`working` 已经持续满 1 个巡检间隔才照送，免得状态卡住时再也不巡检。
2. **名字被别的程序占用。** 前台不是 shell，也不是 `start[0]` 的文件名：什么都不送，`Degraded`。
3. **同名的 `-2`。** 只认名字完全相同的那一个。
4. **不接在半截命令后面。** 启动命令用带条件的 `reply`（`when: "prompt"`）送：holder 在送的那一刻再核对一次“前台是 shell、停在空的提示符”，不是就拒绝。恢复出来的终端里有预填的命令，不算空。

### 打过字，但输入框是空的（2026-12-09，用户同意修）

打了字又删掉、打开 `/resume` 又取消，都不会让状态变。以前只按“这个状态开始后有人打过字”拒绝，巡检就一直停着（2026-12-08 22:39 起停过一次，靠手动送“巡检”才恢复）。现在 `reply` 因为 `typed` 被拒绝后，组件再读一次屏幕（`read`）：

- 看到 Claude Code 的空输入框，就用 `say` 送“巡检”，带上读屏幕时的 `st.seq`。状态变了或者正在问，holder 照样拒绝。
- 空输入框的认法在 `rust/term/src/pty/input_box.rs`：光标那一行只有 `❯`，光标在第 3 列，上下都是横线。灰色的建议不算字。照 Claude Code 2.1.339 的 18 种画面核对过：打了一半、光标移回行首、粘贴、多行、`!`、`/resume` 和 `/model` 的菜单都不算空。
- 认不出来（别的程序、Claude Code 改了样子、旧版本开的终端）就和以前一样：不送，10 分钟后说明原因，并往手机发 1 次提醒。

已知的缺口：读屏幕和送“巡检”之间的一瞬间有人打字，会和“巡检”连在一起发出去。这之前 5 分钟没人打过字，才会走到这一步。【实现时定】

### 空的提示符

holder 在收到 shell 钩子自己的提示符标记（`OSC 133;A;rapp=1`，钩子只在新的一行、而且行里没有字时这样写）时记下“空”；别的 `OSC 133;A` 不算，提示符自己也可能带标记，重画一次就来一次，那时行里可能已经有字；之后有任何输入（键盘、观看者、`reply`）、预填了命令、或者钩子报告开始跑命令，就不再是“空”。没有钩子的 shell 永远不算。bash 的 Ctrl-O 跑完一行，会在标记之后把历史里的下一行放进新的一行：holder 记着这个键，那一行跑掉或丢掉之前都不算空。命令还在跑时抢先打了半行字（终端按行收字，字不是以回车或 ^C 结尾），接下来的那一行不算空。已知的缺口：程序还在跑时提前按的 Ctrl-O 看不出来；按下回车、shell 还没来得及切换的一瞬间单独打的键看不出来；程序结束后才到的终端查询应答会落进下一行，弄坏 1 次启动命令，下一次就好；用户自己的配置在标记之后往行里放字（比如 zsh 的 `zle-line-init`），也看不出来。【实现时定】

这个状态只在 holder 的 `status` 里（`prompt`，只在 unix 上有），不进 `TermRow`：不发给别的设备，列表也不会因为打字而反复变。

### 时间【实现时定】

- **开窗口：** 看不清有没有（有 holder 没来得及应答）就不开，持续 2 分钟就说明原因。`open_named` 回的是“忙”或“名字已经有了”时不算失败，下一次再看（后一种偶尔是窗口开好时名字刚被别人占了，会多一个 `-2`，下一次就能看到占名字的那个）。失败后等 1、2、5、5… 分钟再试；成功后 60 秒内不再开。说是开成功了、60 秒里却一直没看到这个终端，也算失败，照样越等越久：终端活着而扫描不到时，不会每分钟多开一个窗口。看到终端、并且它留了 60 秒以上，次数才清零。
- **启动：** 送过启动命令后 30 秒内不再送。连续 3 次启动、每次都没跑满 60 秒，就 `Degraded`，10 分钟后再试。
- **巡检：** Host 在组件眼前启动的，跑满 20 秒就送第 1 次；组件启动时它已经在跑，就先等满 1 个间隔。`Push` 被明确拒绝（`changed`、`typed`、终端没了、旧版本）不算送过；没有应答、说不清送到没有的，算送过，不然机器慢时会每 30 秒多送一次。别人 5 分钟内打过字（`named` 里的 `input`，不算组件自己送的）就先等着：字可能还没发出去。已知的缺口：Host 在干活时打了字、放着超过 5 分钟没发，会和“巡检”一起发出去。
- **`blocked` 多久：** 用 `ps.since`。同一段 `blocked`（`since` 不变）只提醒 1 次。没有中心服务可发时不算提醒过，下次再试。组件刚启动时不知道以前提醒过没有，第 1 次看到不是 `blocked` 就发 1 次 `clear`（`blocked_minutes` 和 `patrol_minutes` 都为 0 时不发）。

### `Degraded` 的原因（用户看得到）

- Host 的目录不见了
- 桌面没有登录，开不出终端窗口
- 终端窗口没有开出来，<等多久>后再试
- 系统在问能不能控制终端，请在这台电脑上点允许（rapp-term 说正在问、或者一直没等到答复时）
- 这台电脑上弹出了系统的询问，请去看一下（rapp-term 说弹着系统的框，但说不准问的是什么时）
- 系统不让 rApp 控制终端，请在“系统设置 › 隐私与安全性 › 自动化”里允许（被拒绝过时）
- 有终端没有应答，看不清 Host 在不在，先不开新的（持续 2 分钟以上）
- 叫这个名字的终端里在跑别的程序
- 有不止一个终端叫这个名字
- 命令行里有没执行的字，或者看不出是不是空的，没有启动 Host（持续 60 秒以上才说）
- 这个终端是旧版本开的，关掉它就会重新开一个
- 启动命令连续 3 次没能跑起来，10 分钟后再试
- 看不到 Host 的状态，没有送巡检（跑了 2 分钟还没有状态）
- Host 的输入框里有没发出去的字，巡检先停了（因为有人打过字被拒绝，持续 10 分钟以上）
- 文字终端没有打开（`term.json`）

开过、送过之后的 30 秒里不报“别的程序”和“没执行的字”：shell 正在启动。

## 动作怎么做

- `Open`：`rapp-term serve` 新请求 `open_named {name, cwd}`，和 `rapp term open` 用同一份开窗口的实现（第一个可用的终端 app，默认 shell，登录 shell，不把终端 app 带到前台：Ghostty 开成标签页，Terminal 只能开成单独的窗口），多带 `run --name`。和 `Saved` 一样只给本机服务用，不从别的设备转发。在“一次只开一个”的锁里再看一次，名字已经有了就不开。它不带启动命令：命令不写进启动文件，开好以后由 `Type` 送。开成功后 2 秒、5 秒、10 秒各多判断一次，不等 30 秒。（《终端命令》`2026-12-07-rapp-term-commands-design.md` 第 3 段改的，以前会跳到前台。）
- `Type`：`cd <dir> && <start>` 加回车，每个词用单引号包好。加 `cd` 是因为终端可能早就换了目录。
- `Push`：“巡检”加回车，带 `seq`。组件自己上一次送的“巡检”也算输入：对同一个 `seq` 因此被拒绝时，不说“有没发出去的字”。
- 看终端：新请求 `named {name}`，回名字完全相同的终端和 `busy`（有 holder 没应答，或者应答的不是状态）。也只给本机用。
- `Remind`：`outbox.emit`，`level` 是 `ask`，`key` 是 `host-blocked`，文字“<终端名> 停在确认框，等你答复”，带上终端的 `session`。巡检停了的提醒用同一个 `key`，文字“<终端名> 的巡检停了，输入框里可能有没发出去的字，请去看一下”：2 种情况不会同时有，一个 `clear` 就够。
- `Clear`：同一个 `key` 发 `clear`。手机按秒比先后，同一秒里的 `ask` 会被 `clear` 盖掉：发过 `clear` 的那一次判断、组件启动后的第 1 次判断都不发 `Remind`，留给下一次。已知的缺口：`key` 不分设备，2 台电脑都开 Host 时，一台的 `clear` 会盖掉另一台的提醒。
- 组件被关掉：停止判断，提醒过就发 `clear`，不结束 Host 的终端。“关了”应答之后不再往终端里送字：已经在送的先等它有结果。正在开的窗口可能还会出来，只是一个空的 shell。改了配置也一样：先 `clear`，再从头记起，旧配置的失败次数和时间都不带过去。

## 不写进日志的

终端里显示的内容、送进去的文字、启动命令、目录。日志只有 `host_open`、`host_type`、`host_push`、`host_remind`、`host_clear` 和结果；2026-12-29 起还有 `host_term_adopt`、`host_nudge`、`host_type_held`（只记原因代码）和临时的 `host_first_input`（只记字节的类别和个数）。

## 旧版本开的终端

旧 holder 不认识 `when`，会把它当成没有条件直接送。所以 `serve` 看到 `status` 里没有 `prompt` 就拒绝带条件的 `reply`。旧 holder 里正在跑的 Host 照常收巡检（`seq` 旧版本就支持），只是退出以后组件不能在原地重启它。

## AI 工具要重新登录（2026-12-11，东家定的规则）

AI 工具要重新登录时（没登录、登录过期、token 失效、快到期），Host 自己办不了，也不能换办法绕，只能如实找东家：哪台设备、哪个工具、东家要运行的命令。分两层：

**小弟的：Host 报。** 上岗样板 `CORE.md` 的底线下面加一句；技能 `rapp-host-patrol`（第 1 步「看到小弟要重新登录」）和 `rapp-host-dispatch`（规则）各加一条：写进 ASK.md，马上 `rapp host emit decide-<序号> … --level ask`，不自己试；用中文说，不原样贴英文报错。Host 自己的不用它报（组件报，免得东家收到两条）。组件不管小弟的登录。

**Host 自己的：组件报。** Host 的 CLI 掉线了它什么都做不了，所以由组件读 Host 终端的屏幕（`host/login.rs`，纯函数）。

### 怎么认

- 什么时候读：每次判断，名字对得上的终端只有一个、它的状态不是 `working`，并且启动命令的程序在下表里。用 rapp-term 的 `read`（只要可见的屏幕，不要历史）。
- 只看屏幕最后 10 个非空行，只在行首对齐比较（去空白、转小写，折行也对得上），不做任意位置的子串匹配。三种都算：
  1. **登录页面**（`menu`）：某一行以表里「登录页面」那一列开头。东家只能在 Host 的终端里登录（别处登录，这一页也不会走），提示说「停在登录页面……到 Host 的终端里登录」。
  2. **报错**：某一行以该工具自己的报错标记开头，紧跟表里的一句开头；这一行连同它折进去的最多 3 行（到下一个带标记的行为止）里要有登录办法。
  3. **输入框下面的提示**（只有 Claude Code）：最后一个 `❯` 行之后那条横线下面的行里有 `Not logged in` 和 `/login`。只有工具自己画那里，东家在输入框里打的字不算。
- 工具自己说的话（Claude Code 以 `⏺`、Codex 以 `•` 开头的行）在它下面的，不算：那是 Host 读来的小弟屏幕或者 Host 后来说过话。没有报错标记的行（Host 引用的原文、命令输出的续行）都不算。`gh auth status` 的 "You are not logged into…"、输入框里打的字、API 返回里的 "Invalid API key" 都不算（单测）。
- 两次判断一致才算：连续 2 次看到才算要登录，连续 2 次没看到才算好了；没读（在干活、有终端没应答、不止一个同名终端、读失败）不打断计数。Host 的终端不在了，算一次没看到。启动程序换成不在表里的，马上算好了。组件刚起来、还没有 2 次一致时什么都不变。

### 认出来以后

- 组件状态 `degraded`，原因「Host 用的 <工具> 要重新登录」（登录页面：「停在登录页面」），`fix`「运行 <命令>」（Claude Code 多一句「或者在 Host 的终端里输入 /login」；登录页面：「到 Host 的终端里登录」）。这条原因排在所有别的原因前面。
- 往中心服务发一次 `ask`，`key` 是 `host-relogin`，文字「<设备名> 上的 Host 用的 <工具> 要重新登录，Host 自己登录不了。在<设备名> 上运行 <命令>。」；设备名还没读到时说「Host 用的 <工具> 要重新登录……在 Host 所在的电脑上运行 <命令>。」。带 Host 终端的 `session`（标记过时）。
- **不往 Host 的终端打任何字**（复审后，2026-12-11）：唤醒（Wake）、定时任务的话（Push）、上岗后的第一句都不送，留在队里，不算送到。开终端、打启动命令照旧（那是在 shell 里）。停在登录页面时连下面说的这一句也不送：回车会替东家选一种登录方式。
- 怎么知道登录好了（不是登录页面时）：
  - 有状态命令的工具（下表），每 2 分钟在终端外面跑一次：在用户的 HOME 里（不在 Host 目录：Host 能改那里的设置文件）、用这个用户、15 秒超时（超时连它开的整组进程一起杀掉，包括 node 这类孙进程）、标准输入输出都关掉，只读不改登录状态。程序按启动命令的第一个词找：是路径就用它；否则在服务的 PATH、`~/.local/bin`、`/opt/homebrew/bin`、`/usr/local/bin` 里找。退出码 0 是登录了，1 是没登录，别的（找不到、超时、其他退出码）算说不准。
  - 它说登录了：送一句光秃秃的「巡检」试一下（二次复审 N1）。排队的唤醒原因、定时任务的话都不跟着送、不出队：Host 回了话、读屏确认报错没了（2 次判断）、提示撤掉以后，它们才照常送。Host 还是报错（比如 token 在别处被吊销，状态命令本地查不出来）也不丢任何东西。试过以后，下一次试至少隔 10 分钟。
  - 没有状态命令（OpenCode），或者状态命令说不准：只有本次读到的屏幕上报错就是最后的东西、输入框是空的（`plan::empty_box`，目前只认得 Claude Code 的输入框）时，才同样送一句「巡检」试，最多 10 分钟一次。OpenCode 的输入框认不出来，所以只能等东家在 Host 的终端里动一下。
- 因为不再定时往 Host 里送「巡检」，Host 的状态不会在 error 和 working 之间每几分钟来回翻（复审 R4），会话事件也不会因此多出来；只有放行的那一句会让它干一次活。
- 发过什么记在数据目录的 `local/host-relogin.json`（`{"text": …}`，没发就没有这个文件），组件和服务重启后照样认得：同样的文字不再发；好了就撤。读不了这个文件时当作不知道，发一次（`ask` 或 `clear` 都是幂等的）。
- 撤（同一个 `key` 发 `clear`）：屏幕上不再有了；Host 的终端不在了；启动程序换成不在表里的；组件被关掉（包括「下岗」）。
- 日志只有 `host_relogin`、`host_relogin_clear`、`host_relogin_kept`（文件写不进）、`host_try_sign_in`，不写屏幕内容。

### 各工具（2026-12-11 本机查证）

| 程序 | 工具 | 东家运行 | 状态命令 | 登录页面（行首） | 报错标记 | 报错开头 | 还要有 | 自己说的话 |
|---|---|---|---|---|---|---|---|---|
| `claude` | Claude Code | `claude auth login`，或在 Host 终端里 `/login` | `claude auth status` | `Select login method` | `⎿` | `Not logged in`、`Invalid API key`、`OAuth token revoked`、`OAuth token has expired`、`OAuth refresh token is no longer valid`、`Login expired`、`API Error: 401`、`Failed to authenticate`、`Your sign-in ended`、`Your sign-in wasn't accepted`、`Your session has expired`、`Your login has expired`、`Please run /login` | `/login`、`log in again`、`claude auth login` | `⏺` |
| `codex` | Codex | `codex login` | `codex login status` | `Choose how you want to use Codex`、`Sign in with ChatGPT to use Codex` | `■` | `unexpected status 401 Unauthorized`、`Your access token could not be refreshed` | `Missing bearer or basic authentication`、`sign in again`、`codex login` | `•` |
| `opencode` | OpenCode | `opencode auth login` | 没有 | — | `Error:`（不用 `┃`：它每块话左边都有，自己的回答也有） | `Sign in again to keep using`、`Your session has expired. Please reauthenticate`、`Claude Code is not logged in` | `Sign in again`、`reauthenticate`、`claude auth login` | — |
| `agy` | Antigravity | `agy login` | `agy login --status` | `Welcome back! You are currently not signed in`、`You are currently not signed in` | `Error:`、`error:`、`✗`、`⚠` | `not signed in; run`、`not signed in (`、`stored CLI credentials are expired or revoked`、`authentication expired; please sign in again` | `sign in`、`agy login` | — |

查证方法（都在临时 HOME 里，没碰用户的登录）：
- Claude Code 2.1.345：`claude -p hi` 打印 `Not logged in · Please run /login`；`claude auth status` 打印 JSON（`"loggedIn": false`），退出码 1。在 pty 里启动：没走完引导时先是选主题、再到登录；走完引导（`hasCompletedOnboarding`、目录已信任）时直接进主界面，输入框是空的，下面一行写 `Not logged in · run /login`。其余报错开头取自二进制里以 `/login`、`log in again` 收尾的原文。
- Codex 0.172.0：`codex exec` 打印 `unexpected status 401 Unauthorized: Missing bearer or basic authentication in header`；`codex login status` 打印 `Not logged in`，退出码 1。在 pty 里启动停在 "Welcome to Codex … Choose how you want to use Codex. > 1. Sign in with ChatGPT … Press enter to continue"。
- agy：`agy login --status` 的 `--help` 写着「0 if signed in, 1 otherwise」；没跑（它会复用钥匙串里的登录）。报错原文取自二进制。
- OpenCode 2.4.5：`opencode auth list` 列出所有凭据、默认连用户自己的后台服务，说不出 Host 用的那家登没登录，所以不用；报错原文取自二进制，没跑。

已知的限制：
- Codex、OpenCode、agy 的报错标记、agy 的登录页面没在真机上看过（todo 里核对）。工具改了措辞或排版就认不出来，表要跟着版本更新。
- 状态命令只看本地：token 在别处被吊销时它可能还说登录了。那样 Host 每 10 分钟收到一句「巡检」、再报一次错，排队的东西不丢。
- 启动命令里自带环境变量的（比如 `env CLAUDE_CONFIG_DIR=… claude`）第一个词不是工具名，整套都不做。
- Host 用一条命令读到小弟的报错、然后什么都不说就停住，会被当成 Host 自己要登录（极少见）。
- Windows 上用 npm 装的 `claude.cmd`、`codex.cmd`、`opencode.cmd`：程序名只去掉 `.exe`，带 `.cmd` 的不在表里，不读屏、不报。状态命令在 Windows 上找不到不带 `.exe` 的文件，算说不准，退回读屏办法。
- 手机上对这条 ask 的回复会送进 Host 的终端（带了 `session`），这时它在登录报错或登录页面上。
- 组件把 Host 的终端关掉又重开时，会先撤、再在新终端里认出来再发，东家会收到两条（复审 R5）。读写 `local/host-relogin.json` 没走 `off_thread`（复审 R6，本地盘）。

## 新版本叫醒 Host 升级（2026-12-14，SF-261214-03，Host 定的做法 A）

东家要：一有新版本发布，各台的 Host 就运行 `rapp update` 升上去。不靠 Host 之间发信：每台设备自己的 rApp 发现新版本，就叫醒这台的 Host。

- **谁叫**：Host 组件在每次看（30 秒一次）里，巡检开着、Host 目录在时，问升级模块有没有可装的新版本（`update::offered`：比正在跑的新、没被「跳过这个版本」、在线升级开着、不是别的账户装的、服务由 launchd / rapp-svc 启动）。有就排一条叫醒原因：「新版本 <新> 发布了（现在 <旧>），运行 rapp update --yes 升级，完了说一句结果」，照常和别的原因一起以「巡检：…」送进 Host 的终端。
- **一个版本只叫一次**：叫过的版本记在 Host 目录的 `.rapp-host/update.json`（`told`），和排队在同一把锁下写。再出更新的版本才再叫。巡检关着、Host 组件关着：不叫，也不记。
- **多快知道**：以前每小时看一次，离上次取 `latest.json` 满 20 小时才取，发版后最慢约 21 小时才知道。现在这台的 Host 组件在跑时，升级模块的计时器缩到 4 分钟（`HOST_TICK_SECS` = 240），离上次取满 230 秒就取：发版后最慢 240 秒 + 一次取（curl 最多 30 秒）= 270 秒知道，再加组件下一次看（30 秒）叫醒 Host，共 5 分钟以内。没有 Host 组件的设备不变（每小时一次、20 小时取一次）。没有中心服务或别的推送能用：中心服务是每台自己的本机服务，不知道发版。
- **多花的网络**：取一次 `latest.json` 实测正文 1436 字节、响应头约 12 KB（两次跳转）、两次 TLS 握手，合计约 25 KB。每 4 分钟一次，一天 360 次，约 9 MB/天、270 MB/月，只在开着 Host 组件的设备上。下载失败（状态「失败」，停在下载）也会跟着每 4 分钟重试一次，以前是每小时。
- **和自动升级并存**：rApp 自己的「自动升级」不关，条件照旧（下载好、没人用这台电脑 10 分钟、没有远程窗口、没有别的 rApp 进程）。Host 运行 `rapp update --yes` 时：rApp 正在下载，命令等同一个下载（升级模块一次只跑一条流水线，不会下第二份）；rApp 正在装，命令打印「已经在装了，等它装好…」，不再发安装，等新版本起来，照常报「已升级到 …」。Host 的 `rapp update` 不等「没人用」：它会让这台的 rApp 窗口退出再装，装完再打开；文本终端不受影响。
- **Host 那边**：巡检技能（`integrations/host/rapp-host-patrol.md`）第 1 步加了「新版本 …」这一条：运行 `rapp update --yes --timeout 900`；退出码 0 说一句结果；5 不算失败，`rapp update status` 还在下载或安装就用 `rapp host cron add --at 15m` 定一次提醒再做一遍；别的退出码按第 2 步报给东家。
- 不碰 Host 之间发信，不用 PEERS.md。有桌面的 Linux 包没有在线升级，不叫；无界面包有，照叫（决定 6）。

## 终端名跟着名字走（2026-12-29，host-rename-fix）

**Windows 上的启动命令（win-host-launch，2026-12-31）。** 组件按终端前台的 shell 写这一行（`rapp_term::pty::win_words`）：Windows PowerShell 5.1 和 PowerShell 7 把一个词交给程序时，词里的 `"` 不转义（5.1 一直这样，7 的 Legacy 方式也这样，7.3+ 调 `.cmd` 也用 Legacy），agy 的 `--settings` JSON 到 agy.exe 手里引号全没了，agy 报错退回提示符。现在带 `"` 的词先写成程序该看到的命令行写法（`"` 写成 `\"`，空格放在 `"` 里），PowerShell 7 在这一条命令里用 Legacy 方式（`& { $PSNativeCommandArgumentPassing = 'Legacy'; … }`），空词写成 `""`。5.1 数所有 `"` 找空格，词里奇数个 `"` 后面的空格（`x="1 2"`）它交不过去：这样的命令放在 `--%` 后面：词先放进 `$env:RAPP_ARGS`，行尾是 `& <程序> --% %RAPP_ARGS%`（5.1 先找 `|` 再展开，只展开一次），`Set-Location … -ErrorAction Stop;` 在前。这个变量留在 Host 的 shell 里。cmd 照 C 运行库的写法，再给 cmd 自己的字符加 `^`。前台不知道是哪个时按 PowerShell 7 的写法，两个版本都认（除了要 `--%` 的那种）。PowerShell 的每一行（普通的、Legacy 的、`--%` 的，`rapp term open --` 和开机接回也一样）里，裸名的程序（没有目录、没有扩展名）写成 `$((@(Get-Command -Name '<名>' -CommandType Application -TotalCount 1 -ErrorAction Ignore) + '<名>')[0])`：用 `Get-Command` 找到的第一个 `.exe`/`.cmd`，找不到才用名字本身。原因：npm 在 `claude.cmd` 旁边放了 `claude.ps1`，PowerShell 按名字先找到脚本，Windows 默认的执行策略 Restricted 不让脚本跑（WinMan 实测），脚本也收不到 `--%`。带目录或扩展名的程序照原样写。

出过的事：Windows 上峻哥在设置页改了「终端名」。组件只按配置里的 `name` 认 Host 的终端，换了名字就认不出老终端，开了一个新的；老终端里的 agy 照常干活，没人管。新终端停在 PowerShell，启动命令一直没敲进去：窗口刚开时自己送来的字节被当成了打字，命令行再也不算空。原因报告在 crew 目录的 `host-rename-win-report.md`。

### 终端名跟着名字

- 设置页「岗位」里的「终端名」(Terminal name) 只读，下面一句「跟着「档案」里的名字走」(Follows the Host’s name in 「Profile」)。
- 改名只走「档案」的「名字」(Name)：组件先把终端改名，再把新名字写进配置（name-line，`follow_name`）。

### 改名不开新终端

旧版的 app 还会把新名字直接写进组件配置。组件的兜底：

- 每次看，组件记下 Host 的终端：名字、目录和终端编号。只有一个同名的就记它；有几个就记标着 Host 的那个。这份记录跟着组件对象，配置换了、组件重跑也还在；服务重启就没了。
- 新的一轮第一次看：配置里的名字和记录不一样、目录一样，新名字下没有终端，老名字下那个编号的终端还在，就把它改成新名字（`rename`），不开新的。日志 `host_term_adopt`，只记成没成。
- 改名失败，或者老终端不在了，照原来的规矩开新终端。有 holder 没应答时，这一次看不开新终端，等下一次看再决定。
- 目录也换了就不接管：那个终端里的 Host 在旧目录干活，接过来不对。这时还会多出一个终端，和以前一样（已知的缺口）。

```mermaid
flowchart TD
    A[配置换了名字，新的一轮第一次看] --> B{记录里的名字和配置不一样<br/>而且目录一样?}
    B -- 否 --> N[照常：按配置的名字找终端]
    B -- 是 --> C{新名字下有终端?}
    C -- 有 --> N
    C -- 没有 --> D{老名字下记着的那个终端还在?}
    D -- 不在 --> N
    D -- 有 holder 没应答 --> W[下一次看再决定]
    D -- 在 --> E[把它改成新名字]
    E -- 成了 --> F[host_term_adopt ok<br/>Host 在老终端里接着干]
    E -- 没成 --> G[host_term_adopt 失败<br/>照常开新终端]
```

### 新窗口回报不算打字

- holder 从窗口键盘收到的一段，整段都是窗口回报（`reports::only_reports`）时，照样送给程序，但**不清掉「空提示符」**，也不记打字。以前先清掉再判断，两个平台都这样。
- 回报表新加两种，宁可少认：
  - `ESC[1;1R`：光标在第 1 行第 1 列。Shift/Alt/Ctrl+F3 是 `ESC[1;<2~16>R`，不带修饰键的 F3 不会是 `1;1R`，所以只有这一种算回报，第 1 行别的列照旧算打字。
  - Windows 的 win32-input-mode（`ESC[Vk;Sc;Uc;Kd;Cs;Rc_`，6 个数都写着）：松开键（`Kd` 是 0），或者单按 Shift、Ctrl、Alt、Win、几个锁定键（`Uc` 是 0）。按下别的键照旧算打字，数不全的也算打字。
- 已知的缺口：回报不再挡住启动命令。程序结束后才到的回报要是被 shell 当成字放进了行里（`4;80R` 一类），屏幕上有字，holder 却还算空：启动命令会接在它后面，这次启动失败，30 秒后再敲一次就好，算 3 次里的 1 次。以前这时一直不敲，只说「命令行里有没执行的字」。
- 已知的缺口（推断，没有实测）：要是 Windows 新窗口送来的正是 `ESC[1;1R`，它进了 ConPTY 可能被当成 F3；PSReadLine 的 F3 会等下一个字，启动命令的第一个字会被吃掉，这次启动失败，30 秒后再敲一次就好。到底送的是什么，看下面的临时诊断。

```mermaid
flowchart LR
    K[窗口键盘的一段字节] --> R{整段都是回报?}
    R -- 是 --> S[送给程序<br/>不清空提示符，不记打字]
    R -- 否 --> T[清空提示符，记打字<br/>再送给程序]
```

### 保险：补一个回车

- 条件（`Mem::may_nudge`）：终端是组件最近开的那个（开之后才第一次看到），前台是 shell，开窗以后 3 秒以外没有输入（窗口自己送的字节都在头 2 秒；有人从手机打过字就不补），开窗满 5 秒、命令行不空满 3 秒（2026-12-31 以前要不空满 `settle` 30 秒，WinMan 上 Host 因此晚起来 31 秒），开出来以后没送过启动命令，给这个终端还没补过。
- 屏幕上还不是空提示符（shell 还在启动）就不送，也不算补过：下一次判断再读，开窗满 `settle` 以后那一次没成才算补过（`Mem::nudge_missed`）。
- 做法：先读屏幕（`read`）。光标那一行以提示符结尾（`>`、`$`、`#`、`%`、`❯`、`›`，而且这个字符在行里只出现一次）、光标在它后面、下面没有字，才用 `reply` 送 1 个回车；2 秒后再看一次，新提示符是空的，就照常敲启动命令。看着不像空提示符就不送。
- 每开一个终端只补一次，送没送都记 `host_nudge`（`empty` 和 `ok`）。这个回车算组件自己的输入，不算有人打字。补过还是不空，命令行不空满 60 秒（从它变成不空算起）照旧说「命令行里有没执行的字…」。
- 已知的缺口：读屏幕和送回车之间没有锁。这一瞬间有人打字，回车会把它当命令送出去；前面要求了开窗以后没人打过字，才会走到这一步。

### 日志

- `host_type_held`：组件第一次因为「命令行里有没执行的字」或「旧版本开的终端」没敲启动命令，记一条，只有原因代码（`comp_line_not_empty` / `comp_old_terminal`），每一轮每种一次。
- `host_first_input`（临时，查清以后去掉）：holder 记下开窗后 2 秒内窗口送来的字节，只记类别和个数，分「钩子的第一个提示符之前」和「之后」两组（`report`、`cursor_1_1`、`w32_up`、`w32_mod`、`w32_key`、`csi`、`esc`、`cut`、`enter`、`ctrl`、`text`），放进状态的 `first_in`，经 `named` 带给组件。组件对每个 Host 终端记一次（记得最近 16 个，配置换了也不重记）。

## 谁能改

组件的配置可以由别的设备改（组件框架现有的规则）。能改的设备本来就能在这台上开终端打字，没有多给权限。文字终端关着时，组件什么都做不了。
