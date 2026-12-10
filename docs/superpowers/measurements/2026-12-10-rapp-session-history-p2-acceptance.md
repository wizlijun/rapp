# 会话历史第 2 段：实机验收

2026-12-10，rApp 0.15.176（本机），claude 2.1.341、codex-cli 0.172.0、opencode 2.4.5。调用方终端 zsh-14（`term:pty:f057aa5b7866c396`）。没有编译，没有改代码。

## 结论

| # | 过没过 | 一句话 |
| --- | --- | --- |
| 1 | 过 | 同目录两个 `open -- claude`，各自带上 `--session-id`；各自 park、`resume --run` 是 `convo=id`，各答各的暗号 |
| 2 | 过 | A 开的 shell 里手敲 claude，park 时屏上 `Session renamed to: rapp-<编号>`，`convo=tag`，答得出暗号；人开的终端回 not own，没有 RAPP_TERM 回 no caller |
| 3a | **不过** | codex 手敲：park 送了 `/rename` 但没生效，`resume` 报 `convo=tag`，codex 打印 `No saved session found` 退回 shell（2 次都这样） |
| 3b | 过 | codex 干活时敲草稿，停下后 park：没送 `/rename`；`resume` 是 `convo=latest`，stderr 有那句提醒，接回答得出暗号 |
| 3c | 没测成 | opencode 按说明用 `env XDG_…=… opencode` 开：rapp 不给带 `env` 的命令加编号，验不到 `convo=id`；接回时还把 `env` 丢了（见问题 2、3） |
| 4 前半 | 过 | 用 send 送 `/clear` 后 park：`convo=tag`（不是 id），接回的是 `/clear` 之后那段 |
| 4 后半 | 没测 | 要在 Terminal 窗口里直接敲键 |
| 5 | 过 | 干活中 park：退出码 3、终端还在；`--force` 收掉 |
| 6 | 过 | `rapp term end` 结束的和收起的都能 `resume`；`rapp term restore --list` 回「没有可以恢复的终端」 |
| 6b、7 | 没测 | 要看界面 |
| 8 | 没测 | `rapp hosts` 回「（没有主机）」，没有别的在线设备 |

## 1. 两个同目录的 claude（convo=id）

命令（都在 zsh-14 里）：

```
rapp term open --name acc-c1b --cwd …/accept-p2/c1 --hold 300 -- claude --model haiku --permission-mode manual   → 1796881615T00
rapp term open --name acc-c1c --cwd …/accept-p2/c1 --hold 300 -- claude --model haiku --permission-mode manual   → 1796881642T00
```

两个都要东家在手机上批（13 秒、95 秒）。实际进程：

```
claude --session-id 45769d29-f6b4-44f6-ac95-6c2356fdd610 --model haiku --permission-mode manual
claude --session-id ee8a0d61-58b5-4ec6-9b26-4a8c6b26407c --model haiku --permission-mode manual
```

暗号：c1b「紫色灯塔 3861」，c1c「橘色风铃 5092」。`rapp term park` 两个，再 `rapp term resume <编号> --run`：

```
250068177/term:pty:1796881615T00
convo=id
250068177/term:pty:1796881642T00
convo=id
```

接回的进程是 `claude --model haiku --permission-mode manual --resume 45769d29-…` 和 `--resume ee8a0d61-…`。接回不用批，0.3 秒就回了。屏上有原来的对话，问暗号：`⏺ 紫色灯塔 3861`、`⏺ 橘色风铃 5092`。

时间线（c1b，没有送 `/rename`，有编号就不贴标签）：

```
14:47:07 in cmd claude --model haiku --permission-mode manual
14:49:04 in text 请记住这个暗号：紫色灯塔 3861。只回一个字「好」。
14:49:09 stop done - claude-code
14:49:32 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:49:33 resume 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:49:33 prog zsh
14:49:33 in cmd claude --model haiku --permission-mode manual
14:49:34 prog claude
```

## 2. 手敲的 claude（convo=tag）和只认自己开的

1. `rapp term open --name acc-c1a --cwd …/c1`（不带命令，不用批）→ `1796881334T00`。
2. `rapp term send 1796881334T00 'claude --model haiku --permission-mode manual' --hold 300`：东家 156 秒后批了。目录信任框也是东家在手机上答的（时间线 `14:45:06 in keys -`）。
3. 暗号「青色海豹 4417」→ `⏺ 好`。
4. `rapp term park 1796881334T00`，退出码 0。时间线里收起前那一屏：

```
❯ /rename rapp-1796881334T00
  ⎿  Session renamed to: rapp-1796881334T00
…──── rapp-1796881334T00 ─
```

5. `rapp term resume 1796881334T00 --run` → `convo=tag`。进程：`claude --model haiku --permission-mode manual --resume rapp-1796881334T00`。问暗号：`⏺ 青色海豹 4417`。

前提那几条：

| 做法 | 回 | 退出码 |
| --- | --- | --- |
| `rapp term park term:pty:5b99b2e604afedb9`（人开的 zsh，「谁开的」是 `-`） | 这个终端不是当前终端开的；收起、接回、结束和答复，要在开它的那个终端里运行 | 5 |
| `rapp term resume 1796871850T00`（别人的、结束了的 zsh-4） | 同上 | 5 |
| `env -u RAPP_TERM rapp term park 1796881334T00`（当作普通 Terminal） | 不知道是哪个终端在运行这条命令；收起、接回、结束和答复，要在开它的那个 rApp 终端里运行 | 5 |
| `env -u RAPP_TERM rapp term resume 1796881334T00`（收起以后） | 同上 | 5 |

先看了代码：`park_cmd` 先查是谁开的，再动手，所以拿人开的终端试 park 不会误收。

## 3. codex 和 opencode

codex 启动命令（手敲，用 send 送进 shell）：

```
codex -a on-request -s read-only -m gpt-6-luna -c 'projects."/private/tmp/claude-501/s/899599603736/scratchpad/accept-p2/x1".trust_level="trusted"' -c check_for_update_on_startup=false
```

终端 `acc-x1`（`1796881864T00`），shell 是 `rapp term open` 不带命令开的。

### 3a. 手敲的 codex，收起再接回：不过

第一次：暗号「棕色水獭 6153」→ `• 好`。`rapp term park` 退出码 0；`rapp term resume --run` → `convo=tag`。屏上：

```
ERROR: No saved session found with ID rapp-1796881864T00. Run `codex resume` without an ID to choose from existing sessions.
➜  x1
```

第二次：暗号「蓝色蜗牛 2846」，答完以后等了 10 秒再 park，结果一样。

时间线（第二次）：

```
14:57:00 in text 请记住这个暗号：蓝色蜗牛 2846。只回「好」。
14:57:03 stop done - codex
14:57:14 in text /rename rapp-1796881864T00
14:57:14 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:57:15 resume 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:57:15 in cmd codex -a on-request … （时间线里看不到 resume rapp-… 这一段）
14:57:16 prog codex
14:57:18 prog zsh
```

`~/.codex/session_index.jsonl` 里这两次只有 codex 自己起的名字（`记住暗号棕色水獭6153`、`记住暗号`），没有 `rapp-1796881864T00`。claude 那边收起前有一行 `stop done`，codex 这边 `/rename` 和 `end parked` 在同一秒，中间没有 stop。

### 3b. codex 干活时敲草稿：过

1. 再开 codex，暗号「黄色犀鸟 9307」。
2. 送「写一首 30 行的现代诗…」；1.5 秒后 `rapp term ls` 是 `working`，这时 `rapp term send … '这是一段草稿还没发' --no-enter`。
3. 等到 `done`，屏上输入框里是 `› 这是一段草稿还没发`。`rapp term park` 退出码 0，时间线里**没有** `/rename`。
4. `rapp term resume --run`：

```
接的是这个目录最近一次对话，可能不是原来那次        ← stderr
250068177/term:pty:1796881864T00
convo=latest
```

进程 `codex resume --last -a on-request …`。屏上是那首诗，问暗号答 `• 黄色犀鸟 9307`。草稿没跟回来。

时间线：

```
15:00:47 in text 请写一首 30 行的现代诗，题目是「雨后的车站」，直接写，不要用工具。
15:00:49 in text 这是一段草稿还没发
15:00:55 stop done - codex
15:00:57 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
15:00:57 resume 250068177/term:pty:f057aa5b7866c396(zsh-14)
15:00:57 in cmd codex resume --last -a on-request -s read-only -m gpt-6-luna -c '…' -c check_for_update_on_startup=false
```

### 3c. opencode：没测成

`rapp term open --name acc-o1 --cwd …/o1 --hold 300 -- env XDG_CONFIG_HOME=…/o1/xdg/config XDG_DATA_HOME=…/o1/xdg/data XDG_STATE_HOME=…/o1/xdg/state XDG_CACHE_HOME=…/o1/xdg/cache opencode --standalone`（东家批了，55 秒）。

- 进程是 `opencode --standalone`，**没有** `--session ses_rapp…`。`resume::pin` 只看命令的第一个词，第一个词是 `env`，不在表里。
- 没发话（免费额度今天用完了）就 park，紧接着 `resume --run`：回「这个终端还开着，不用接回」，退出码 3（见问题 4）。
- 隔几秒再 `resume --run`：`convo=latest`，stderr 有提醒。进程是 `opencode --standalone --continue`，时间线 `in cmd opencode --standalone --continue`。**XDG 那 4 个环境变量没了**：`~/.local/share/opencode/log/opencode.log` 里 06:03:24Z 起有 `event.location.directory=…/accept-p2/o1` 的记录，说明接回后的 opencode 用的是用户自己的数据目录。5 秒后就结束了，没发话。
- `rapp term open` 不传调用方的环境变量（拿 `ACC_P2_ENVTEST=yes rapp term open` 试过，新 shell 里没有这个变量）。所以按说明的写法，没办法既不碰用户目录又让 rapp 给 opencode 带编号。`convo=id` 和「接回同一个会话」都没验到。

## 4 前半. 发过 /clear 的 claude

用 1 的 c1b 接回以后那个：`rapp term send 1796881615T00 /clear`，再说暗号「灰色松鼠 7720」，park，`resume --run`：

```
250068177/term:pty:1796881615T00
convo=tag
```

收起前屏上 `⎿  Session renamed to: rapp-1796881615T00`。接回的进程 `claude … --resume rapp-1796881615T00`，问暗号答 `⏺ 灰色松鼠 7720`，是 `/clear` 以后那段。

时间线：

```
14:49:57 in text /clear
14:50:01 in text 请记住这个暗号：灰色松鼠 7720。只回一个字「好」。
14:50:04 stop done - claude-code
14:50:05 in text /rename rapp-1796881615T00
14:50:05 stop done - claude-code
14:50:05 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:50:06 resume 250068177/term:pty:f057aa5b7866c396(zsh-14)
```

`rapp term show` 的「起因」也变成了 `/clear` 以后那句（原来是「紫色灯塔」那句）。

## 5. 收起正在干活的

用 2 的 acc-c1a：送「写一篇 1500 字左右的短文…」，2.5 秒后 `rapp term ls` 是 `working`。

```
$ rapp term park 1796881334T00
程序还在干活或在等确认，没有收起；等它停下（rapp term wait）再收，或者加 --force
[exit 3]
$ rapp term ls   → acc-c1a  working  6  claude …（还在）
$ rapp term park 1796881334T00 --force
250068177/term:pty:1796881334T00      [exit 0]
```

时间线最后两行：`14:46:36 in text 请写一篇…` / `14:46:39 end parked …`；「结束」一行是 `parked，…，状态 working`。没有送 `/rename`（程序在干活）。后来接回仍是 `convo=tag`（用前面贴过的标签），答得出「青色海豹 4417」。

## 6. 结束的和收起的都能接回

- `rapp term end 1796881615T00`、`rapp term end 1796881642T00` → `hist` 里是 `ended`；acc-c1a 是 `parked`。
- `rapp term restore --list`：`没有可以恢复的终端`（这时有 1 个收起的、2 个结束的）。
- `rapp term resume 1796881642T00 --run` → `convo=id`，答 `⏺ 橘色风铃 5092`；`rapp term resume 1796881334T00 --run` → `convo=tag`，答 `⏺ 青色海豹 4417`。

时间线（acc-c1c）：

```
14:50:37 end ended 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:50:38 resume 250068177/term:pty:f057aa5b7866c396(zsh-14)
14:50:38 in cmd claude --model haiku --permission-mode manual
14:50:45 in text 我刚才说的暗号是什么？只回暗号。
14:50:49 stop done - claude-code
14:50:55 end ended 250068177/term:pty:f057aa5b7866c396(zsh-14)
```

最后 `rapp term hist`：

```
1796882493T00	acc-o1	ended	idle	2026-12-10 15:03:28	-
1796882586T00	acc-envtest	ended	-	2026-12-10 15:03:21	-
1796881864T00	acc-x1	ended	done	2026-12-10 15:01:32	请记住这个暗号：棕色水獭 6153。只回「好」。
1796881334T00	acc-c1a	ended	done	2026-12-10 14:50:56	请记住这个暗号：青色海豹 4417。只回一个字「好」。
1796881642T00	acc-c1c	ended	done	2026-12-10 14:50:55	请记住这个暗号：橘色风铃 5092。只回一个字「好」。
1796881615T00	acc-c1b	ended	done	2026-12-10 14:50:37	请记住这个暗号：灰色松鼠 7720。只回一个字「好」。
1796880952T00	acc-c1a	ended	-	2026-12-10 14:41:35	-
1796880883T00	acc-c1a	ended	-	2026-12-10 14:35:13	-
```

收起中途的 `hist` 一行是这样：`1796881334T00	acc-c1a	parked	working	2026-12-10 14:46:39	请记住这个暗号：青色海豹 4417。…`。接回再结束以后变成 `ended`。

## 执行权限的放行卡片（顺带）

一共 10 张，8 张东家批了（13–167 秒），2 张作废，都是开头两次 `open -- claude`：

```
1796880883T00: 14:34:43 open / prog zsh / 14:35:13 in keys - / 14:35:13 end ended   （等了 30 秒，退出码 6）
1796880952T00: 14:35:52 open / prog zsh / 14:41:35 in keys - / 14:41:35 end ended   （第一次 --hold 300 退出码 7，同样参数再跑，36 秒后退出码 6）
```

回的是「卡片作废了：等东家答复的时候那个终端变了（有人打了字、状态变了或终端没了），什么都没有送」，rapp 把新开的终端结束了。和探查里记的 R12 一样，作废那一刻有 `in keys -`。之后同样的 `open -- claude` 两次都批成了。

## 没测的

- 4 后半（在 Terminal 窗口里直接敲 `/clear`）：子 agent 没法在窗口里敲键。
- 6b、7：要看界面上的恢复和提示行。
- 8：`rapp hosts` 回「（没有主机）」，没有别的设备。按说明不做。
- 6 里「界面『结束终端』」那半：用 `rapp term end` 代替。
- 3c opencode 的 `convo=id`：见上面 3c 和问题 2。
- R7、性能重测、R12：不在这次范围（R12 顺带复现了，见上一节）。

## 发现的问题

1. **codex 收起时贴的标签没生效，接回失败。** 复现：A 里 `rapp term open` 开 B，往 B 送 codex 命令，说一句话，等 `done`（等 10 秒也一样），A 里 `rapp term park B`，再 `rapp term resume B --run`。看到的：`convo=tag`，codex 打印 `ERROR: No saved session found with ID rapp-<编号>`，退回 shell；`~/.codex/session_index.jsonl` 里没有 `rapp-<编号>`；时间线 `in text /rename …` 和 `end parked` 在同一秒，中间没有 stop。期望：标签生效再结束，或者没生效就不记 `tag`、接回退到 `latest`。猜测：`send_tag` 一次写 `/rename …\r`，codex 可能当成粘贴，回车没有提交；而且 `settle` 静了 300 ms 就算完。探查 P4 里 `/rename` 和回车是 `rapp term send` 分开送的，所以当时过了。
2. **接回把命令前面的 `env VAR=…` 丢了。** 复现：`rapp term open -- env XDG_DATA_HOME=… opencode --standalone`，park，再 `resume --run`。看到的：时间线和进程都是 `opencode --standalone --continue`，环境变量没了，opencode 用的是用户自己的 `~/.local/share/opencode`（日志里有 o1 目录）。期望：照原样带上 `env …`（规格写的是原目录、原环境）。
3. **命令用 `env …` 开头时不带对话编号。** 复现：`rapp term open -- env X=1 opencode …`（claude 也一样）。看到的：进程里没有 `--session`/`--session-id`，以后只能接 `latest`。原因：`resume::pin` 只看第一个词。期望：跳过 `env` 和它后面的 `X=…` 再认程序，或者在规格里写明不支持。Host 要隔离程序数据时多半会这么写。
4. **park 刚回成功就 resume，会回「这个终端还开着」。** 复现：opencode（`env …` 开的）停在空首页，`rapp term park` 退出码 0，紧接着 `rapp term resume --run`。看到的：`这个终端还开着，不用接回`，退出码 3；几秒后再 resume 就成了。claude、codex 没遇到。期望：park 等进程真的退出再回，或者 resume 认得「正在收起」并等一下。
5. **开终端的卡片作废（R12）又出现了 2 次。** 复现和时间线见上一节。期望：东家批了就送进去，不作废。
6. 小问题：`convo=id`/`tag` 接回时，时间线 `in cmd` 只写原命令，不写加上去的 `--resume …`/`resume rapp-…`；`latest` 却写了 `codex resume --last`、`--continue`。问题 1 那样接回失败时，从时间线看不出实际跑的是什么。
7. 小问题：没有调用方（`env -u RAPP_TERM`）时，对还开着的终端 `resume` 先回「这个终端还开着，不用接回」（退出码 3），没先回 no caller。

## 留下的东西

- 本文件。
- rApp 终端：`acc-c1a`（3 个）、`acc-c1b`、`acc-c1c`、`acc-x1`、`acc-o1`、`acc-envtest` 都结束了，`rapp term ls` 里没有剩下的，`rapp term hist` 里有记录。
- claude 的对话：`~/.claude/projects/-private-tmp-claude-501-s-899599603736-scratchpad-accept-p2-c1/` 下 4 个 jsonl：`45769d29…`（c1b，`/clear` 前）、`ee8a0d61…`（c1c）、`d4d10a16…`（acc-c1a，标题 `rapp-1796881334T00`）、`709e1fe5…`（c1b `/clear` 以后那段，标题 `rapp-1796881615T00`），还有同名子目录和 `memory/`。
- `~/.claude.json`：多了 `…/accept-p2/c1` 的信任记录（东家在手机上答的信任框）。
- codex 的对话：`~/.codex/sessions/2026/12/10/` 下 `…01a25e83…`、`…01a25e86…`、`…01a25e8a…` 3 个，`session_index.jsonl` 追加了对应几行。没改 `config.toml`。
- opencode：`accept-p2/o1/xdg/` 下的数据。**另外问题 2 那次接回用了用户自己的 opencode 目录**：`~/.local/share/opencode/log/opencode.log` 多了几行，`opencode.db-wal` 15:03 有写入（同时还有别的 opencode 进程在跑，分不清是谁写的）。没发话，大概没有新会话。
- 东家多批了一张卡片：我往已经退回 shell 的 acc-x1 送了问暗号那句，被当成 shell 命令，东家批了，结果 `zsh: command not found`，没有别的影响。
- 没登录，没装东西，没跑编译和测试。

## 重测（0.15.179）

2026-12-10 23:53–00:00，rApp 0.15.179（本机，带规格 D54–D58 的修复），claude 2.1.341、codex-cli 0.172.0、opencode 2.4.5。调用方终端仍是 zsh-14（`term:pty:f057aa5b7866c396`）。没有编译，没有改代码。

| 项 | 过没过 | 一句话 |
| --- | --- | --- |
| A codex 手敲（第 3 条） | 过（2/2） | park 时 `/rename` 生效（`session_index.jsonl` 有 `rapp-<编号>`，接回后状态行是这个名字），`convo=tag`，进程 `codex resume rapp-<编号> …`，两次都答得出暗号 |
| B env 前缀（opencode） | 过 | 开的进程是 `opencode -s ses_rapp… --standalone`，带着 4 个 XDG；接回 `convo=id`，时间线 resume 行和 `in cmd` 都带 `env XDG_…`，进程环境里有那 4 个变量，屏上是同一个会话；`~/.local/share/opencode` 没多东西 |
| C 刚收起马上接回 | 过（3/3） | codex（A 第 2 次）、opencode（B）、claude（D）都是 park 回来立刻 resume，0.3–0.4 秒回 `convo=…`，没再报「还开着」 |
| D 回归第 1 条（claude） | 过 | `--session-id` 带上，park、立刻 `resume --run` 是 `convo=id`，答 `⏺ 紫色犀牛 6728` |

### A. 手敲的 codex（x2）

启动命令（用 send 送进 `rapp term open` 不带命令开的 shell）：

```
codex -a on-request -s read-only -m gpt-6-luna -c 'projects."…/accept-p2/x2".trust_level="trusted"' -c check_for_update_on_startup=false
```

两次的 send 都要东家批（8 秒、15 秒）。

**第 1 次**：`acc-x2`（`1796914410T00`），暗号「银色鹦鹉 5274」→ `• 好`。等 18 秒再 `rapp term park`（0.6 秒回，退出码 0），隔 7 秒 `rapp term resume 1796914410T00 --run`：

```
250068177/term:pty:1796914410T00
convo=tag
```

进程 `codex resume rapp-1796914410T00 -a on-request …`。`~/.codex/session_index.jsonl` 同一个 id 追加了一行 `"thread_name":"rapp-1796914410T00"`（14:54:31Z，原来是 codex 自己起的「记住暗号」）。接回后的屏：

```
› 请记住这个暗号：银色鹦鹉 5274。只回「好」。
• 好
…
  GPT-6-Luna high · …/accept-p2/x2 · rapp-1796914410T00
```

问暗号答 `• 银色鹦鹉 5274`。时间线：

```
23:54:02 in text 请记住这个暗号：银色鹦鹉 5274。只回「好」。
23:54:12 stop done - codex
23:54:30 in text /rename rapp-1796914410T00
23:54:31 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
23:54:38 resume 250068177/term:pty:f057aa5b7866c396(zsh-14) convo=tag codex -a on-request -s read-only -m gpt-6-luna -c '…' -c check_for_update_on_startup=false
23:54:38 prog zsh
23:54:38 in cmd codex -a on-request … -c check_for_update_on_startup=false
23:54:39 prog codex
23:54:48 in text 我刚才说的暗号是什么？只回暗号。
23:54:54 stop done - codex
```

**第 2 次**（同时测 C）：新开 `acc-x2b`（`1796914505T00`），暗号「绿色企鹅 8031」。收起前状态行是 codex 自起的长名字，窄到折成两行（`… · 请记住这个暗号：绿色企鹅 8031。只回` / `「好」。`），标签照样生效。park 0.6 秒回，紧接着 resume 0.35 秒回 `convo=tag`。接回后状态行 `· rapp-1796914505T00`，答 `• 绿色企鹅 8031`。时间线：

```
23:55:43 stop done - codex
23:55:50 in text /rename rapp-1796914505T00
23:55:51 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
23:55:51 resume 250068177/term:pty:f057aa5b7866c396(zsh-14) convo=tag codex -a on-request … 
23:55:52 prog codex
```

### B. env 前缀（opencode，o2）

```
rapp term open --name acc-o2 --cwd …/accept-p2/o2 --hold 300 -- env XDG_CONFIG_HOME=…/o2/xdg/config XDG_DATA_HOME=…/o2/xdg/data XDG_STATE_HOME=…/o2/xdg/state XDG_CACHE_HOME=…/o2/xdg/cache opencode --standalone
→ 1796914580T00（东家批，50 秒）
```

- 进程：`opencode -s ses_rapp40e51179fd20f7cd6622516b842fc421 --standalone`，`ps -wwE` 看到 4 个 XDG 都在。时间线 `in cmd env XDG_CONFIG_HOME=… opencode --standalone`（带 env，不带编号）。
- 发了一句暗号「粉色蜻蜓 3392」：免费额度用完，屏上出现订阅弹框（`You've used today's free messages…`、`don't show again / dismiss / subscribe`）。**按规矩没按任何键，直接 `rapp term end`。**
- 于是改成：结束以后 `rapp term resume --run`（第 6 条，结束的也能接回）→ `convo=id`，进程 `opencode --standalone -s ses_rapp40e5…`，环境里 4 个 XDG 都在；屏上是同一个会话，有那句 `请记住这个暗号：粉色蜻蜓 3392。…` 和额度提示，没有弹框。
- 再 `rapp term park`（0.09 秒，退出码 0），立刻 `resume --run`（0.33 秒）→ `convo=id`，进程、XDG、屏上都同上。
- 没验暗号：额度用完，没换付费模型。

时间线：

```
23:57:10 in cmd env XDG_CONFIG_HOME=…/o2/xdg/config XDG_DATA_HOME=…/o2/xdg/data XDG_STATE_HOME=…/o2/xdg/state XDG_CACHE_HOME=…/o2/xdg/cache opencode --standalone
23:57:11 prog opencode
23:57:28 in text 请记住这个暗号：粉色蜻蜓 3392。只回「好」。
23:57:30 stop idle - opencode
23:57:40 end ended 250068177/term:pty:f057aa5b7866c396(zsh-14)
23:57:49 resume 250068177/term:pty:f057aa5b7866c396(zsh-14) convo=id env XDG_CONFIG_HOME=… XDG_DATA_HOME=… XDG_STATE_HOME=… XDG_CACHE_HOME=… opencode --standalone
23:57:49 in cmd env XDG_CONFIG_HOME=… opencode --standalone
23:57:50 prog opencode
23:58:02 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
23:58:03 resume 250068177/term:pty:f057aa5b7866c396(zsh-14) convo=id env XDG_CONFIG_HOME=… opencode --standalone
23:58:03 prog opencode
```

`~/.local/share/opencode`：开始前（23:53）和结束后（23:58）对比，`opencode.db`、`log/opencode.log` 修改时间没变（23:09、22:59）；`opencode.db-wal` 从 23:49:37 变成 23:54:38，早于这次开 opencode（23:56:20），是一直在跑的 `opencode serve --service`（pid 65773，不是这次开的）写的。`find -newermt 23:56` 没有文件；`opencode.log` 里没有 `accept-p2/o2`。

### C. 刚收起马上接回

| 程序 | park 用时 | park 回到 resume 回 | 结果 |
| --- | --- | --- | --- |
| codex（A 第 2 次） | 0.62 秒 | 0.35 秒 | `convo=tag`，退出码 0 |
| opencode（B） | 0.09 秒 | 0.33 秒 | `convo=id`，退出码 0 |
| claude（D） | 0.08 秒 | 0.38 秒 | `convo=id`，退出码 0 |

都没有「这个终端还开着」。

### D. 回归第 1 条（claude，c3）

```
rapp term open --name acc-c3 --cwd …/accept-p2/c3 --hold 300 -- claude --model haiku --permission-mode manual
→ 1796914709T00（东家批，26 秒）
```

进程 `claude --session-id 03ce5070-f60a-49c5-a345-5057d9633e1d --model haiku --permission-mode manual`。目录信任框不是我答的：时间线 `23:58:56 stop blocked permission`、`23:59:01 in keys -`（应是东家在手机上答的）。暗号「紫色犀牛 6728」→ `⏺ 好`；park、立刻 `resume --run`：

```
250068177/term:pty:1796914709T00
convo=id
```

进程 `claude --model haiku --permission-mode manual --resume 03ce5070-…`，屏上有原来那两行，问暗号答 `⏺ 紫色犀牛 6728`。时间线：

```
23:59:25 in text 请记住这个暗号：紫色犀牛 6728。只回一个字「好」。
23:59:30 stop done - claude-code
23:59:32 end parked 250068177/term:pty:f057aa5b7866c396(zsh-14)
23:59:32 resume 250068177/term:pty:f057aa5b7866c396(zsh-14) convo=id claude --model haiku --permission-mode manual
23:59:33 prog claude
23:59:45 in text 我刚才说的暗号是什么？只回暗号。
23:59:47 stop done - claude-code
```

最后 `rapp term hist`：

```
1796914709T00	acc-c3	ended	done	2026-12-10 23:59:47	请记住这个暗号：紫色犀牛 6728。只回一个字「好」。
1796914580T00	acc-o2	ended	idle	2026-12-10 23:58:20	请记住这个暗号：粉色蜻蜓 3392。只回「好」。
1796914505T00	acc-x2b	ended	done	2026-12-10 23:56:20	请记住这个暗号：绿色企鹅 8031。只回「好」。
1796914410T00	acc-x2	ended	done	2026-12-10 23:55:05	请记住这个暗号：银色鹦鹉 5274。只回「好」。
```

`rapp term restore --list`：`没有可以恢复的终端`。

### 新发现的问题

没有新的问题。上一轮的问题 1–4、6 这次都没再出现。顺带记两点：

- codex 的 `/rename` 生效以后，codex 没有再出一行 stop，时间线里看不到改名后的那屏（`in text /rename …` 下一行就是 `end parked`）。生效要看 `session_index.jsonl` 或接回后的状态行。
- B 没能先 park：第一句话就弹了订阅框，按规矩直接 end 了。「收起 → 接回」是在「结束 → 接回」以后接着测的，接回的屏上已经没有弹框。

### 留下的东西（重测）

- 本节。
- rApp 终端 `acc-x2`、`acc-x2b`、`acc-o2`、`acc-c3` 都结束了，`rapp term ls` 里没有剩下的，`rapp term hist` 里有记录。
- claude：`~/.claude/projects/-private-tmp-claude-501-s-899599603736-scratchpad-accept-p2-c3/` 下 `03ce5070-….jsonl` 和 `memory/`；`~/.claude.json` 多了 `…/accept-p2/c3` 的信任记录（不是我答的）。
- codex：`~/.codex/sessions/2026/12/10/` 下 `rollout-…-01a26072-….jsonl`、`rollout-…-01a26073-….jsonl`；`session_index.jsonl` 追加 4 行（每个会话一行自起名、一行 `rapp-<编号>`）。没改 `config.toml`。
- opencode：`accept-p2/o2/xdg/` 下 15 MB 数据（会话 `ses_rapp40e5…`）。用户自己的 opencode 目录没动。
- 没登录，没装东西，没跑编译和测试，没提交。
