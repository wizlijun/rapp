# rApp 认得 Gemini CLI（设计）

- 日期：2026-12-27
- 状态：东家 12-26 点头要做（「最值得做的十条」第 10 条），细节由小弟定，标【我定的】。
- 实测对象：Gemini CLI 0.74.1（npm `@google/gemini-cli`，装在临时目录）。
- 对照：OpenCode 接入（`2026-12-08-rapp-opencode-design.md`）、dsh-tui 接入（`2026-12-18-rapp-dsh-tui-design.md`）。

## 1. 要解决的问题

rApp 认得 Claude Code、Codex、agy、OpenCode、dsh-tui 在干活、在等你、做完了，手机上能一键批准。Gemini CLI 不认：它在 rApp 终端里只是一个普通文本终端，主控台和手机上看不出它在等批准。GitHub 上两条 30 来个赞的 issue 要的就是这个（google-gemini/gemini-cli #20782、#22559）。

## 2. 实测事实（0.74.1）

**录法。** 本机没有能用的 Gemini 账号；沙箱也不让开伪终端（tmux、Python 的 pty 都报错）。所以：

- 起一个本机假接口（`probes/gemini-p0/fake.mjs`），gemini 通过 `GOOGLE_GEMINI_BASE_URL` 连它。假接口照用户消息回固定的东西：`CMD <命令>` 回一次 `run_shell_command` 调用，`WRITE <文件>` 回 `write_file`，`ASK` 回 `ask_user`。
- gemini 的家目录指到临时目录（`GEMINI_CLI_HOME`），不碰东家的 `~/.gemini`。
- gemini 跑在管道上，预加载 `probes/gemini-p0/tty-shim.cjs`，让它以为连着终端（列数、行数照给）。`probes/gemini-p0/drive.mjs` 按步骤喂按键，录下它写出的每一段字节（`.bin` + `.reads`，和 `rust/term/testdata/ps` 一个格式）。
- 所以画面和标题是**真 gemini 画的**，模型是假的。没在真伪终端里跑过，也没接真模型。要东家真机看的列在 §8。

**状态从窗口标题来。** Gemini CLI 不报 OSC 7501（源码里没有）。它默认（`ui.dynamicWindowTitle`，默认开）用 OSC 0 把状态写进窗口标题，补空格到 80 个字（`packages/cli/src/utils/windowTitle.ts`）：

| 标题 | 意思 | 实测 |
|---|---|---|
| `◇  Ready (<目录名>)` | 空闲，等你说话 | 启动、每轮结束、拒绝以后 |
| `✦  Working… (<目录名>)` | 在干活；开了 `ui.showStatusInTitle` 时 `✦` 后面是它在想的事 | 每轮开始、批准以后 |
| `⏲  Working… (<目录名>)` | 在跑的命令很久没输出 | 源码有，没录到 |
| `✋  Action Required (<目录名>)` | 等你批准、等你回答；命令要输入时也会这样 | 每个确认框、提问框 |
| 空标题 | 退出 | `/quit`、两次 Ctrl+C |

- 一轮的顺序：Ready → Working → Action Required → Working → Ready。做完和出错都回 Ready，分不开（和 OpenCode 一样）。
- 接口出错（假接口回 500）时它自己重试，标题一直是 Working。
- 启动时的「信任这个目录吗」框，标题是 Ready，不是 Action Required。
- `CLI_TITLE` 环境变量换掉括号里的目录名，前面的字不变。
- 用户把 `ui.dynamicWindowTitle` 关了，标题固定是 `Gemini CLI (<目录名>)`；`ui.hideWindowTitle` 开了就没有标题。这两种 rApp 看不出状态。

**确认框。** 跑命令时：

```text
╭──────────────────────────────────────────────╮
│ ? Shell  touch a.txt                         │
│ ╭──────────────────────────────────────────╮ │
│ │ touch a.txt                              │ │
│ ╰──────────────────────────────────────────╯ │
│ Allow execution of [Shell]?                  │
│                                              │
│ ● 1. Allow once                              │
│   2. Allow for this session                  │
│   3. No, suggest changes (esc)               │
╰──────────────────────────────────────────────╯
```

- 按数字直接选中并生效：`1` 允许一次，回 Ready 或 Working（实测多次）。`Esc` 拒绝，这一轮结束，回 Ready（实测多次）。
- 第一项永远是 `Allow once`（源码 `ToolConfirmationMessage` 的 `getOptions`：命令、改文件、MCP、扩权限四种框都是）。
- **回车不一定是允许一次。** 设置 `security.autoAddToPolicyByDefault` 开着时，焦点一开始就在「以后都允许」上（源码 `initialIndex`）。所以只按数字，不按回车。
- 改文件（`write_file`、`replace`）的框标题是文件，下面是 diff；选项多一个「用外部编辑器改」。
- 只读的命令（`echo`、`ls` 这类）它自己放行，不弹框。
- `ask_user` 的提问框：问题加编号选项，按数字选。

## 3. 做法

### 3.1 状态（`rust/term/src/pty/ps.rs`）

- `Tracker` 认 Gemini CLI 的窗口标题，把它当成一条 7501 记录：Ready → `idle`，Working（`✦`、`⏲`）→ `working`，Action Required → `blocked`、`kind=permission`。`app` 写 `gemini`，没有 `msg`。
- 空标题：当前记录是 gemini 的才清掉。shell 回到提示符时照旧丢掉临时记录，gemini 崩了也盖得住。
- **只认它自己的样子**【我定的】：开头是上表四种之一（图标后两个空格），而且整条正好 80 个 UTF-16 字（它补空格补到 80）。别的程序设的标题不会被当成状态。Gemini 哪天改了样子，结果是 rApp 看不出状态，不会认错；录的样本测试会先失败。
- 回合结束：`working`/`blocked` → `idle` 时现有逻辑已经记 `stopped`，不另加。
- `kind` 一律 `permission`【我定的】：标题分不出是批准还是提问，当成批准，只有人能答（和 dsh-tui 一样宁可多拦）。

### 3.2 读确认框（`rust/term/src/pty/ask.rs`、`mod.rs`）

- `Ps::reads_screen` 加上 `gemini`；`Shared::asks` 加 `Some("gemini") => ask::gemini(..)`。
- `ask::gemini` 读最下面那个圆角框：
  - `? Shell  <命令>` 加 `Allow execution of`：`kind=command`，命令取里面那个小框的行。
  - 改文件的框：`kind=edit`，内容是文件名。
  - `ask_user`：`kind=question`，问题加选项。
  - 按钮照框里写的读（`Allow once`、`Allow for this session`……），放进 `buttons`。
  - 别的样子都不认，返回空。
- `whole`（内容全不全）：命令外面那个小框的下边框画出来了、命令不超过 6 行、每个字都是照原样画出来的那一类（和 OpenCode 用同一张字表），才算全。
  - 实测：40×24 的窗口里，7 行的命令它只画前 2 行，后面连同小框的下边框一起不画，也没有任何记号。所以看下边框。
  - 实测：框的标题行写的是模型给这条命令的说明（`? Shell  probe command`），不一定是命令本身，命令只从小框里读。
  - 宽了窄了它都按词折行，折出来的几行原样放进 `text`，手机上照行显示；查危险命令时把几行可能的接法都试一遍（和 OpenCode 一样）。
- 已知的限制：它在跑一条要输入的命令、而你没点进去时，标题也会变成 Action Required。那时屏幕最下面是命令的输出框；命令的输出要是一字不差地画出一个确认框，手机上的「允许」会把 `1` 送进那条命令。要画得一模一样（外框、小框、问句、编号、第一项 `Allow once`）才会这样。

### 3.3 一键批准（`rust/term/src/serve/commands/gated.rs`、`gui/lib/phone/reply_model.dart`）

- 允许一次：`1`。只在读到的是命令（`kind=command`）时给【我定的】。改文件的框不给「允许」，只给「拒绝」和「进去看」，和 OpenCode、网站上写的一致（「涉及长命令或文件编辑需点进会话内确认」）。
- 拒绝：`Esc`。
- 手机卡片照 Codex、dsh-tui 的样子：命令全的才有「允许」，不全的写「命令可能没显示全」。
- 「允许这一会话」「以后都允许」手机上不给【我定的】：这两项以后不再问，按规矩要先列出以后不问什么，Gemini 的框里没有这份清单。要用就进去在电脑上按。
- 提问框：一个问题、单选时给选项按钮，按数字。别的只有「进去看」。

### 3.4 用量

能读就读：Gemini CLI 把每条回答的 token 数和模型写在 `~/.gemini/tmp/<项目>/chats/session-*.jsonl` 里（实测，字段 `tokens.input/output/cached/thoughts/tool/total`、`model`）。

- **做了**：`ai_usage` 加 `Provider::Gemini`，只读 `~/.gemini/tmp/*/chats/session-*.jsonl`，不碰凭据和别的文件。每条回答按 `id` 只算一次（它带上工具调用时会把同一条再写一遍）。`input` 里含读缓存的部分，算成 `cache_read`；`thoughts` 算输出，`tool` 算输入【我定的】。会话名取第一句真话（开头那条 `<session_context>` 不算），目录取 `.project_root`。
- 设置页上它从「暂不支持」挪到能统计的一栏，名字叫「Gemini CLI」。没有可选的套餐，只有自动、按量、不算钱三种。
- Gemini 的新模型（`gemini-3.1-pro-preview` 这类）价格表里没有，只记 token、不估钱【我定的】：价格要照官方价目表核过才能加，本期没查。
- 订阅额度（还剩多少）不做：要用 Google 账号的凭据去问，规矩不碰凭据。

## 4. 不做

- 不改 Gemini CLI 的配置（不替用户开 `dynamicWindowTitle`），不给它装扩展、钩子。
- 不读 `~/.gemini` 里除会话记录以外的任何文件（`oauth_creds.json`、`settings.json` 等）。
- 不接它的 ACP（`--experimental-acp`）。
- 不做终端还原后自动接回会话（`--resume`）。以后另开一条。
- 不做 Host 用 Gemini CLI 当大脑；Host 的工具表、巡检不改。
- 不做「信任这个目录吗」框的手机按钮：它报的是 Ready，rApp 不提醒。
- 不做自动回应。

## 5. 和别的模块的边界

- **审批分档（approve-tier）**：本期只加 Gemini 的「允许一次 = 1、拒绝 = Esc」，不碰分档的规则。「危险命令照样问」照旧由 gated.rs 的现有检查管，本期不动。两边都改 `gated.rs` 的话，冲突由合 main 的人处理；我这边只在 `allow_keys`、`deny_keys` 里各加一行。
- **手机推送（push）**：Gemini 变成 `blocked` 以后走现有的「需要你」，推送那边不用为它改。
- **名字清洗（name-line）**：不相干。
- **Windows**：`ps.rs`、`ask.rs` 是共用代码，Windows 上的 rapp-term 一样走。打 bundle 送 Windows 门禁。
- **host-core 对照表**：本期没改 `Sources/rapp-host/`，不涉及。

## 6. 约束

- 不升协议号；新加的都是可缺省的字段值（`app=gemini`）。
- 另外五家的现有测试一行不改照样过。
- 状态和屏幕互相印证：标题说等你，读不到框就只给「进去看」。

## 7. 验收

1. 回放录下的 `gemini-turns`：依次是 idle、working、blocked、working、idle……，每次从 working/blocked 回到 idle 记一次 `stopped`，退出时状态清掉。
2. 回放到确认框那一刻：读出命令 `touch a.txt`、`whole`、四个按钮里有 `Allow once`；改文件读成 `edit`；提问读成 `question` 加三个选项。
3. 60 列、40 列的画面也读得出命令；被截断的长命令不算全。
4. 手机上：Gemini 等批准时卡片有「允许」「拒绝」，按的是 `1`、`Esc`；改文件的没有「允许」。
5. 别的程序设成 `◇ Ready` 样子但长度不对的标题，不出状态。

## 8. 没核实的（要东家真机看）

- 真伪终端里跑：前台程序名（应该是 `node`）、标题顺序、确认框画面和这里录的一样。
- 真模型：一轮对话、长回答、出错时屏幕和标题。
- Linux、Windows 上的样子。
- 开了 `ui.showStatusInTitle` 的标题、`⏲` 那一种。

## 9. 出处

查于 2026-12-26、27。

- 源码：npm `@google/gemini-cli@0.74.1` 的 bundle（`windowTitle.ts`、`ToolConfirmationMessage`、`AppContainer`、settings schema）。
- 需求：<https://github.com/google-gemini/gemini-cli/issues/20782>、<https://github.com/google-gemini/gemini-cli/issues/22559>。
- 录像：`probes/gemini-p0/`；样本 `rust/term/testdata/ps/gemini-*.bin`。
