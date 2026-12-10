# 会话历史第 2 段：探查 P1–P5

2026-12-10，macOS 27.0.1，装着的 rApp 0.15.172；claude 2.1.341、codex-cli 0.172.0、opencode 2.4.5、agy 1.5.27。窗口 120×30。没有编译，没有改代码。

## 结论

| # | 程序 | 过没过 | 能填的栏和确切写法 |
| --- | --- | --- | --- |
| P1 | claude | 过 | 带编号：`--session-id <UUID>`；按编号接：`--resume <UUID>` |
| P2 | claude | 编号在 `/clear` 以后**不指向**当前对话 | 照 §7.2：发过 `/clear` 就作废 `id`。`--resume <原 UUID>` 接回的是 `/clear` 之前那段 |
| P3 | claude | 改名过；按名字接**有条件地过** | 改名：送 `/rename rapp-<编号>` 加回车；按名字接：`--resume rapp-<编号>`。**名字找不到时不退出，停在选择框里**，所以 rapp 要先确认名字在，或者先把名字查成 UUID 再 `--resume <UUID>`（见 P3） |
| P4 | codex | 过（改名、按名字接）；带编号**没有** | 改名：送 `/rename rapp-<编号>` 加回车；按名字接：`codex resume rapp-<编号>`（后面照常带 `-a/-s/-m/-c`）。带编号、按编号接两栏空着 |
| P5 | opencode | 带编号、按编号接**过**；改名能改，按名字接**不行** | 带编号：`--session ses_<自己生成的串>`（必须以 `ses` 开头）；按编号接：同一个参数。改名 `/rename rapp-<编号>` 能改，但 `-s` 只认编号，按名字接一栏空着 |
| P5 | agy | 带编号**没有**；改名能改；按名字接**不能直接接** | 改名：`/rename rapp-<编号>`；按编号接：`--conversation=<ID>`。名字要先用 `agy conversations list --limit 0` 查成 ID。直接 `--conversation rapp-x` 开的是一个空的新对话 |
| 附 | claude | 同目录两个会话各贴各的标签，各自接回自己的：过 | — |

`--resume` 找不到对话时：

| 程序 | 怎么表现 | 退出码 |
| --- | --- | --- |
| claude，编号 | 打印 `No conversation found with session ID: <UUID>`，退出 | 1 |
| claude，名字 | **不退出**：全屏「Resume session」选择框，搜索框里填着名字，写 `No sessions match "rapp-nosuch".`，等人按键。rapp 报 `working` | — |
| codex，编号或名字 | 打印 `ERROR: No saved session found with ID <名字或编号>. Run \`codex resume\` without an ID to choose from existing sessions.`，退出 | 1 |
| opencode，`ses` 开头的编号 | 用这个编号**新建**一个对话（帮助里就这么写，实测也是） | — |
| opencode，不是 `ses` 开头 | 打印 `Error: Expected a string starting with "ses"` / `at ["sessionID"]`，退出 | 非 0（回到了 shell） |
| agy，编号或名字 | 交互模式**不报错**，开一个空的新对话；不发话就退出时不留下记录 | 0 |

## P1 claude：开的时候定编号，按编号接

怎么做：

1. `rapp term open --name p2-c1b --cwd …/p2probe/claude --hold 300 -- claude --model haiku --permission-mode manual --session-id 22c8464d-35c8-454b-9bfe-739267c093a4`
2. 第一次进目录问信不信任，东家在手机上选了「Yes, I trust this folder」。
3. `rapp term send`「请记住这个暗号：蓝色长颈鹿 7341。只回一个字「好」。」→ `⏺ 好`；再送 `/exit`。
4. 往同一个终端的 shell 送 `claude --model haiku --permission-mode manual --resume 22c8464d-…`，屏上直接出现上一段对话。
5. 问「我刚才说的暗号是什么？只回暗号。」→ `⏺ 蓝色长颈鹿 7341`。

结果：过。`~/.claude/projects/<目录>/` 下只有一个 `22c8464d-….jsonl`，接回后的话也写在这个文件里，编号没变。

退出时 claude 自己打印接回的命令，带着当前编号：

```
Resume this session with:
CLAUDE_CODE_EXPERIMENTAL_CODE_MODE=1 claude --model haiku --permission-mode manual --resume 22c8464d-35c8-454b-9bfe-739267c093a4
```

找不到编号时（`--resume 11111111-2222-4333-8444-555555555555`）：

```
No conversation found with session ID: 11111111-2222-4333-8444-555555555555
RC=1
```

## P2 claude：`/clear` 以后编号还指不指向当前对话

怎么做：`--session-id 840e4324-7753-4eab-b579-eace2a6fa6fb` 开（终端 `p2-c2`），说暗号 A「紫色土拨鼠 5208」，送 `/clear`，说暗号 B「橙色海象 9164」，`/exit`；再 `--resume 840e4324-…`，问暗号。

结果：**不指向**。

- `/clear` 以后 claude 换了一个新编号 `9574c090-14dc-4a36-aa7a-b4ef3b8e46d3`，新文件里有一条 `derived-from`。暗号 B 在新文件里。
- 退出时打印的是新编号：`--resume 9574c090-14dc-4a36-a…`。
- `--resume 840e4324-…` 接回的是 A 那段，屏上只有 A 的问答；问暗号答 `⏺ 紫色土拨鼠 5208`。

所以照 §7.2 的写法：发过 `/clear` 就作废 `id`，退到 3 或 4。

## P3 claude：`/rename rapp-x` 以后按名字接

怎么做（同一个终端 `p2-c2`，命令都是 `claude --model haiku --permission-mode manual …`）：

1. `-n mine-p2` 开，当作「用户以前起的名字」。提示框上沿右边显示 `mine-p2`。
2. 说暗号 C「绿色企鹅 4417」。
3. `rapp term send p2-c2 /rename rapp-x`（文字加回车，和 rapp 以后要做的一样）。屏上：`❯ /rename rapp-x` / `⎿  Session renamed to: rapp-x`，提示框上沿改成 `rapp-x`。这一步不用东家批：程序停在空的输入框，送的是文字。
4. `/exit`，再 `--resume rapp-x`：屏上是 C 那段，上沿是 `rapp-x`；问暗号答 `⏺ C：绿色企鹅 4417`。
5. `--resume mine-p2`：**接不回**，停在选择框：

```
  Resume session
  ⌕ mine-p2
  No sessions match "mine-p2".
  esc to clear
```

结果：

- 改名、按名字接：过。
- **用户以前起的名字被盖掉了**：会话文件里先有 3 条 `customTitle":"mine-p2"`，后面 1 条 `customTitle":"rapp-x"`，按最后一条算。
- 终端标题：`rapp term ls` 里的名字不变（命名的 `p2-c2`、没命名的 `zsh-5` / `zsh-8` 都没变）。`rapp term ls` 和 `read` 看不到程序设的窗口标题。claude 只在自己的提示框上沿显示名字。
- 名字找不到时不退出（见结论第 2 张表）：`--resume rapp-nosuch` 一直停在选择框，rapp 报 `working`。所以 rapp 不能「先按名字接，不行再退回最近一次」。可行的做法是先在 `~/.claude/projects/<目录>/*.jsonl` 里找最后一条 `"customTitle":"rapp-<编号>"`，拿到文件名里的 UUID，再 `--resume <UUID>`。找不到 UUID 时 claude 打印 `No conversation found…` 并以退出码 1 退出，可以退到 4。（查文件这一步没有实际做成接回，只核对了文件里有这条记录。）

### 同一个目录两个会话，各贴各的标签

- 终端 A（`rapp term open` 没给名字，rapp 叫它 `zsh-5`）：claude，说暗号 D「白色骆驼 6620」，`/rename rapp-p2a`，`/exit`。编号 `67994162-…`。
- 终端 B（`zsh-8`）：claude，说暗号 E「黑色火烈鸟 3095」，`/rename rapp-p2b`，`/exit`。编号 `9b32ddaf-…`。B 比 A 晚，是这个目录「最近一次」。
- 在 A 里 `--resume rapp-p2a` → 答 `⏺ 白色骆驼 6620`；在 B 里 `--resume rapp-p2b` → 答 `⏺ 黑色火烈鸟 3095`。

结果：过。A 不是最近一次，也接到了自己的那段。

## P4 codex：`/rename` 和 `codex resume <名字>`

启动参数：`codex -a on-request -s read-only -m gpt-6-luna -c 'projects."<目录>".trust_level="trusted"' -c 'model_reasoning_effort="low"' -c check_for_update_on_startup=false`。

最后一个 `-c` 是后加的：第一次不带它，codex 一开就是升级框（`Update available · 0.172.0 → 0.175.0`，1 是 `Update now`，会跑 `curl … install.sh`）。没有按任何键，结束了那个终端，加上这个参数重开。

怎么做：

1. 终端 `p2-x2` 开 codex，说暗号 F「银色犀牛 8852」→ `• 好`。
2. 送 `/rename rapp-x`：底部状态行从第一句话变成 `… · rapp-x`。
3. `/exit`，屏上：

```
To continue this session, run:
  codex resume 01a25d55-43f6-7193-91d7-391d3a4fed02
Or run codex resume and select rapp-x.
```

4. 送 `codex resume rapp-x <同样的参数>` → 接回 F 那段；问暗号答 `• 银色犀牛 8852`。
5. 用户名字会不会被盖：新开一次 codex，说暗号 G「粉色袋鼠 2719」，先 `/rename mine-x` 再 `/rename rapp-x2`，退出。`codex resume mine-x` 报 `ERROR: No saved session found with ID mine-x. …`，退出码 1；`codex resume rapp-x2` 接回，答 `G：粉色袋鼠 2719`。

结果：

- 改名、按名字接：过。
- 用户以前起的名字会被盖掉。`~/.codex/session_index.jsonl` 同一个编号追加了三行：`记住暗号 G`（codex 自动起的）、`mine-x`、`rapp-x2`，按最后一行算。
- 终端标题：`rapp term ls` 的名字不变（`p2-x2`）；codex 只在底部状态行显示名字。
- 带编号：**没有**。`codex --help`、`codex resume --help`、`codex exec --help` 都没有启动时指定编号的参数。二进制里的 `--session-id` 是内部执行工具的参数，不是命令行参数。`codex resume` 认的是 UUID 或名字（`UUIDs take precedence if it parses`）。
- 找不到时：编号和名字都报 `ERROR: No saved session found with ID …`，退出码 1，可以直接退回 4。

## P5 opencode、agy

### opencode 2.4.5

帮助里有：`--session, -s string    Session ID to continue, or to create if it does not exist`。TUI 有 `/rename`（带参数）、`/new`、`/clear`、`/sessions`（别名 `resume`、`continue`）。按名字接的参数没有。

启动：`env XDG_CONFIG_HOME=… XDG_DATA_HOME=… XDG_STATE_HOME=… XDG_CACHE_HOME=… opencode --standalone …`，4 个目录都在 `p2probe/opencode/xdg` 下面。

1. `-s 797c67f9-a245-4d56-87fd-126c83b98e43`（UUID）：`Error: Expected a string starting with "ses"` / `at ["sessionID"]`，退回 shell。
2. `-s ses_rapp797c67f9a2454d5687fd126c83b98e43`：开出一个新会话，编号就是这个。说暗号 H「金色水母 5583」，**免费模型 Big Pickle 到了当天的上限**：`You've used today's free messages. They reset at 8:59 AM · 12/11/2026.`，还弹了 `don't show again / dismiss / subscribe` 的订阅框。没有按任何键，结束了终端，没有换付费模型。
3. `opencode session list` 和 `opencode session export`（同样的 XDG 目录）：会话 `ses_rapp797c…` 在，里面有暗号 H 那句话，回答是 `provider.free-limit` 错误。
4. 再开 `-s ses_rapp797c…`：屏上直接出现暗号 H 那句话，是同一个会话。**因为没有免费次数，没法问暗号，只能看屏上和导出里的记录**。
5. 送 `/rename rapp-x`：顶部标签改成 `rapp-x`，`session list` 里的标题也变成 `rapp-x`。
6. 送 `/new`：斜杠菜单开着，第一下回车没有生效。下一次送字以后，出了一个 `New session` 标签。这个新会话没发话，`session list` 里没有它，旧编号还指着 rapp-x 那段。opencode 的 `/new` 换不换编号，因为没法发话，**没有看实**。

结果：带编号、按编号接都过：`-s ses_<串>` 开的时候没有就新建，有就接回。改名能改，但 `-s` 只认 `ses` 开头的编号，所以按名字接一栏空着。opencode 用带编号就够了。

### agy 1.5.27

帮助里有 `--conversation`（别名 `-r`、`--resume`）`Resume a previous conversation by ID`。启动时指定编号的参数没有。changelog 里有 `/rename`。`agy conversations list` 列出 `ID  SIZE  MODIFIED  STATUS  TITLE`。

有改名这个候选，所以跑了一次：`rapp term open --name p2-a1 --cwd …/p2probe/agy -- agy --effort low`（默认是 Auto mode，只让它回话）。

1. 说暗号 I「灰色鹦鹉 6048」→ `好`；送 `/rename rapp-x` → `⎿  Conversation renamed to: rapp-x`。
2. `/exit` → `Resume with -c (or command below):` / `agy --conversation=43f7fc67-bf5b-4bf6-a730-c25fce6ecd51`。
3. `agy conversations list --limit 0 | grep rapp-x` → `43f7fc67-bf5b-4bf6-a730-c25fce6ecd51  480.0 KB  2026-12-10 09:39  idle    rapp-x`。
4. `agy --conversation rapp-x`：没有报错，开了一个**空的新对话**；不发话就 `/exit`，退出码 0，列表里也没有多出一条。
5. `agy --conversation 43f7fc67-…`：接回暗号 I 那段；问暗号答 `灰色鹦鹉 6048`。

结果：带编号没有；改名能改；名字不能直接接，要先查列表换成 ID。agy 找不到编号时也不报错（交互模式开空对话，退出码 0），所以 rapp 只能靠查列表判断能不能接。终端标题：`rapp term ls` 名字不变，agy 屏上不显示对话名。

## 顺带看到的

- **东家批的卡片常常作废。** 0.15.172 起带命令开终端、往 shell 送命令都要东家在手机上批。这次结果：
  - `rapp term open … -- claude …`、`-- codex …`、`-- env … opencode …`、`-- agy …` 这种直接带程序的，批了就成，一共 7 次。
  - `rapp term open … -- zsh -c '<一串命令>; exec zsh -i'` 3 次全作废：`卡片作废了：等东家答复的时候那个终端变了（有人打了字、状态变了或终端没了），什么都没有送`，rapp 还替开它的终端把新开的终端结束了。`rapp term show` 里在作废那一刻有一行 `in keys -`。
  - 只按键（`send '' --no-enter --keys esc`，用来关 claude 的选择框和 codex 的升级框）5 次全作废，有的十几秒，有的一百秒。屏幕看着没变。
  - 往空闲的 shell 送一串命令：第一次作废（`in keys -` 以后屏上多了一个空提示符），其余 6 次成了。
  - 第一次 `open` 等了 100 秒退出码 7（还在等），用同样的参数再跑一次，结果作废，终端被结束。
  - 往停在空输入框的 claude、codex、opencode、agy 送文字（暗号、`/rename`、`/exit`）都不用批，这和 rapp 收起时贴标签的做法一样。
- claude 的信任框是 `blocked`。`--allow-once` 不让 Host 答，回 `这件事只有东家能做`，东家在手机上答了。
- 往 zsh 送 `echo ==RC=$?` 会被 zsh 当成 `=` 展开，整行停掉（`zsh: =RC=0 not found`）。这是脚本自己的错，改成 `echo RC=$?` 就好了。
- claude 退出时打印的接回命令前面带 `CLAUDE_CODE_EXPERIMENTAL_CODE_MODE=1`，是从当前环境带过去的。
- opencode 的斜杠命令：`/rename rapp-x` 一次就成；`/new` 送过去时斜杠菜单还开着，回车没生效。rapp 贴标签时最好送完读一次屏，看到改名的回显再算成。
- codex 和 opencode 都自带升级提示：codex 是一开就弹的框，opencode 是首页一行 `/update to install v2.5.1`。Host 用 rapp 开 codex 时会被这个框挡住，`-c check_for_update_on_startup=false` 能避开。

## 留下的东西

- 我建的文件：本文件；`p2probe/opencode/xdg/` 下 opencode 的数据（`opencode.db` 里有会话 `ses_rapp797c67f9a2454d5687fd126c83b98e43`，标题 `rapp-x`）。查字符串时临时写的 `opencode-strings.txt` 已删。
- `~/.claude.json`：多了一条草稿目录 `/private/tmp/claude-501/s/899599603736/scratchpad/p2probe/claude` 的信任记录（东家答「信任」留下的）。
- claude 的对话：`~/.claude/projects/-private-tmp-claude-501-s-899599603736-scratchpad-p2probe-claude/` 下 6 个：`22c8464d…`（P1）、`840e4324…`（P2 的 A）、`9574c090…`（P2 `/clear` 以后的 B）、`673a817d…`（`mine-p2` → `rapp-x`）、`67994162…`（`rapp-p2a`）、`9b32ddaf…`（`rapp-p2b`），还有几个同名的子目录和 `memory/`。
- codex 的对话：`~/.codex/sessions/2026/12/10/` 下 `rollout-…-01a25d55-43f6-7193-91d7-391d3a4fed02.jsonl`（rapp-x）和 `rollout-…-01a25d58-9c28-7db0-a520-4c9e2c02ac8e.jsonl`（rapp-x2）；`~/.codex/session_index.jsonl` 追加了对应的几行。`config.toml` 没动，参数都用 `-c` 给。
- agy 的对话：`43f7fc67-bf5b-4bf6-a730-c25fce6ecd51`，标题 `rapp-x`（在 agy 自己的对话目录里，`agy conversations list` 能看到）。
- rApp 的终端：开过的 `p2-c1`、`p2-c1b`、`p2-c2`（4 次）、`zsh-5`、`zsh-8`、`p2-x1`、`p2-x2`、`p2-o1`、`p2-o2`、`p2-a1` 都结束了，`rapp term ls` 里没有剩下的。它们在 `rapp term hist` 里有记录。
- 没登录，没装东西，没改 `~/.claude`、`~/.codex`、opencode 用户目录的设置。
