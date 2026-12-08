# OpenCode P0 探查结果

规格：`docs/superpowers/specs/2026-12-08-rapp-opencode-design.md` §6 P0。计划：`docs/superpowers/plans/2026-12-08-rapp-opencode.md`。脚本：`probes/opencode-p0/`。

**结论：状态、恢复、命令条、发送、窄屏、Host 的信号都走得通。手机上的「允许一次」不能照原方案做：按原方案会在用户不知情时按下「总是允许」，已经重现。**

## 机器和做法

| 项 | 值 |
|---|---|
| OpenCode | 2.4.5（Homebrew `opencode-v2`），免费模型 Big Pickle，没登录 |
| rapp | 0.15.147（`/Applications/rapp.app` 里的 `rapp-term`，未改） |
| 外面的窗口 | 私有 tmux 3.8，`TERM=xterm-256color`；里面是 `rapp-term run`，私有的终端目录 |

- 配置、数据、状态、缓存四个 XDG 目录都指到临时目录，没动用户的 OpenCode。
- OpenCode 默认什么都放行，不问。除第 1 件的第一轮外，都在临时配置里把 `shell`、`edit` 设成 `ask`。
- 状态每 100 ms 从本地 socket 取一次；7501 原文从原始输出里解。

## 1 状态

| 时刻 | 根记录 | 子记录（`id=ses_…`） |
|---|---|---|
| 启动 | 探测一次，`idle` | 无 |
| 干活 | `working`，带 `title`（会话标题） | 同样一条 `working` |
| 等放行 | `blocked`，`kind=permission`，`msg` **固定是** `Permission needs input` | 同样一条 |
| 等回答 | `blocked`，`kind=question`，`msg` **固定是** `Input needs response` | 同样一条 |
| 回合结束 | `idle`，没有 `done` | `clear` |
| 打断、拒绝 | `idle` | `clear` |
| 出错（接口回 401） | `idle`，**没有 `error`**，屏幕上是 “Error: bad key” | `clear` |
| 连不上模型 | 一直 `working`，屏幕上是 “Retrying in 11s · attempt 10”（看了约 75 秒，还没停） | 同左 |

- rapp 在 `working`/`blocked` → `idle` 时更新了 `stopped`，回合结束不用另加逻辑。
- 出错和做完从 7501 上分不开。
- 子 agent 没有自己的记录。它要放行时，根记录变 `blocked`，框出在主界面上。
- **同时有两个放行请求时，批掉第一个，第二个框马上出来，但 OpenCode 不重新上报，`seq` 不变**（1 次）。

## 2 退出

- `/exit`：发 `state=clear`，`ps` 没了，`fg` 回到 `zsh`。规格引的“退出不清状态”在 2.4.5 上没有出现。
- 停在确认框时 `kill -9`：新提示符一出来，`ps` 就没了。现有逻辑盖得住。
- 各 1 次。

## 3 前台程序名

`opencode`。默认方式（连后台服务）和 `--standalone` 都是。Linux、Windows 没量。

## 4 确认框

```text
┃  △ Permission required
┃
┃  $ touch b1.txt
┃
┃
┃   Allow once   Always allow   Reject        ctrl+f fullscreen  ⇆ select  enter confirm
```

改文件时标题下一行是 `→ Edit note.txt`，再下面是 diff。

| 键 | 结果 |
|---|---|
| `Enter`（焦点没动过） | 允许一次。命令 5/5，改文件 5/5 |
| `Esc` | 拒绝，这一轮结束，`idle`。命令 5/5，改文件 5/5 |
| `Right Right Enter` | 拒绝，同上。1 次 |
| 数字 `1` | 没反应 |
| 左右键 | 移焦点，**到头会绕回** |

- 焦点每次从 “Allow once” 开始，只用底色区分：三个按钮里底色和另外两个不同的就是焦点。
- **鼠标移过按钮，焦点就跟过去，移开也不回来。** rapp 不把鼠标当成打字，`seq` 也不变。
- **重现**：框出来后鼠标移过 “Always allow”，再用 `reply` 带着正确的 `seq` 发 `Enter`，`rapp-term` 回 `ok`。下一轮同一条命令不再问。也就是按下了「总是允许」。
- **框里只放得下 8 行（40 列时 6 行），多出来的直接不画，没有省略号。** 一条 40 多行、末尾是 `rm -f` 的命令，框里看不到那个 `rm`。窗口高 24、40、60 行都一样。

## 5 提问框

- 单选一个问题：`1. Red / 2. Blue / 3. Green / 4. Type your own answer`，底下是 `↑↓ select  enter submit  esc dismiss`。按数字直接选中并交（2 次）。
- 一次几个问题：顶上一排标签，末尾是 `Submit`，底下有 `⇆ tab`。数字答完一个跳到下一个，`seq` 不变。
- 多选：选项前有 `[ ]`，数字只是打勾，底下是 `enter toggle`。
- `Esc`：取消，`idle`。

## 6 窄屏

- 40、50、60 列都按宽度自己重排，正文、表格不串行。**没有侧栏**（120 列也没有）。代码行太长会被它硬折。
- 回合结束时，回答的结尾都在屏幕上，下面是 `Build · 模型 · 用时`，再下面是输入框。
- 第一行是会话标签，同一个目录的会话都在上面。
- 都在备用屏上，没有滚回。
- **现有的 `reflow` 直接用在它上面，正文、表格、代码都对**；差三样：第一行标签混进正文、底部输入框没切掉、`┃` 开头的“我说的”没认出来。

## 7 命令

| 意图 | 写法 | 结果 |
|---|---|---|
| 新对话 | `/new` | 对 |
| 换模型 | `/models` | 对 |
| 恢复 | `/sessions` | 对 |
| 压缩 | `/compact` | 对，报 `working` 再 `idle` |
| 用量 | `/usage` | 对。没登录它家账号时只有一句“先登录” |
| 切模式 | ⇧Tab | 对，Build ↔ Plan |
| 搜历史 | 没有 | ⌃R 是改会话名，确认 |

**回车和粘贴合在同一次写入里，斜杠命令不执行**，字留在输入框里（`/sessions` 4/4；`/compact`、`/new` 各 1 次也这样）。分两次写，隔 0 ms 也执行（16/16）。app 的常用语条是粘贴完再单独送回车，不受影响；`reply` 的 `enter` 是合在一起的，只能送普通的话。

## 8 恢复

- 全屏界面的选项：`--standalone`、`--server <值>`、`--auto`、`--continue`/`-c`、`--session`/`-s <值>`、`--prompt`/`-p <值>`、`--log-level <值>`、`--print-logs`。
- **没有 `-m`、`--agent`、`--port`、`--hostname`**：带 `-m` 只打印帮助就退出。
- `opencode <目录> --continue`：打开那个目录的上一个会话。
- 目录里没有历史：停在首页，右上角弹一句 `Expected a string starting with "ses"`，能正常用。
- 子命令（`run`、`mini`、`serve`、`auth` 等）和目录占同一个位置，恢复时要分开。
- OpenCode 会把自己的工作目录换到项目里。装了 shell 钩子时，快照存的是 shell 的目录，相对路径对得上；没有钩子时本来就不存命令。（读代码得出，没实测。）

## 9 发送

多行括号粘贴加回车：4/5 在回合结束 0.5 秒后在屏幕上看到了回答。没对上的是第 1 次，前面的 `/new` 卡在输入框里还没清掉，不算发送失败。

## 10 Host

没有跑组件本身（它会在桌面上开终端窗口）。用组件发的同样的请求，在私有终端里走了一遍：

- 提示符空着时送 `cd <目录> && 'opencode'`：起来了，`fg=opencode`，`idle`。
- 带 `seq` 送「巡检」：它读了目录里的 `AGENTS.md`，照着做。
- 停在确认框：`blocked`，有 `since`，提醒要的信息都有。

## 11 做完以后用真 OpenCode 再跑（2026-12-08，分支编出的 `rapp-term`）

请求直接送本地 socket，没有经过手机和 app。除注明的以外各 1 次。

| 做法 | 结果 |
|---|---|
| 允许一次（2 次，同一条命令） | 都跑了，第二次照样问。允许后马上再送一次，被拒 |
| 鼠标移过 “Always allow” 再允许 | 回 `other screen`，什么都没按；接着拒绝，文件没有建 |
| 同时两个请求 | 批掉第一个，`seq` 加 1，内容换成第二条；再批，两个文件都在 |
| 30 行的 heredoc | `whole` 是 false，允许被拒 |
| 一行 280 多个字符 | 框里折成 3 行，读出来是全的 |
| 停在框上，宽度 120 → 100 → 50 → 119 → 45 → 120 | `seq` 不变。第一次跑时变窄的一瞬读到截断的命令，`seq` 跳了 2；改成看框的右边缘后没有再出现 |
| 单选题送 `2` | 它收到 Blue |

评审之后又改了一轮，用本机的假模型（照单发出指定的命令）再跑：

| 做法 | 结果 |
|---|---|
| 60 多条带怪字符的命令 | 没有一条是分号或命令被藏住、还标成完整的。零宽、控制字符 OpenCode 自己不输出，读不到；制表符画成两个空格 |
| `echo hello<U+0600>; touch evil` | `whole` 是 false，允许被拒 |
| `touch ab.txt` 和 `touch a b.txt` 同时等，第一个用鼠标点掉 | `seq` 加 1；拿旧的 `seq` 允许被拒 |
| 写文件 | `whole` 是 false，允许被拒 |
| 子 agent 的请求，拒绝 | 4 次都停下，文件没有建。其中 3 次框里只写 `- touch …`，没有读出命令 |
| 一模一样的两条同时等 | 批掉第一条后，框不重画，`seq` 不变 |

## 没验过的

- Linux、Windows。真手机、真 app。
- 用户在 OpenCode 里改过按键、换过主题之后的样子。
- 从网页或另一个终端连同一个后台服务，在那边批掉请求时，这边怎么变。
- 连不上模型时最后会不会停下来。
- 提问框选项很多、放不下时的样子。
