# rapp 适配 OpenCode CLI（设计）

- 日期：2026-12-08
- 状态：用户已确认（2026-12-08）。**P0 已做完，和原文对不上的地方改在下面，标「P0 改」；其中三件大的用户当天逐件确认过（§3）。** 实测见 `docs/superpowers/measurements/2026-12-08-rapp-opencode-p0.md`。
- 相关规格：程序状态（`2026-11-25-rapp-program-status-design.md`）、常用语条命令（`2026-11-26-rapp-strip-commands-design.md`）、手机界面（`2026-11-27-rapp-phone-ui-design.md`）、汇报卡片规则（`2026-11-28-rapp-report-card-rules-design.md`）、AI 用量（`2026-12-01-rapp-device-tokens-design.md`）。

## 1. 为什么做

用户想用 DeepSeek、Qwen 这类开源模型，又要 Claude Code、agy 那样的终端体验。调研结论是 OpenCode 综合最强（MIT、模型无关、功能最接近）。所以 rapp 要让 OpenCode 和现有三家（Claude Code、Codex、agy）一样好用。

## 2. 目标、不做、不能发生

**目标**：在 rapp 里用 OpenCode，和用另外三家没有落差。

1. 主控台和手机上看得到它在干活、在等你、做完了。
2. 手机上能直接回它的确认框。
3. 终端还原后，一回车就接着上次的会话。
4. 常用语条上的命令齐全且不发错。
5. 手机上能读它的回答。
6. 它能当 Host 的大脑。

**不做**（用户已定，见 §3）：

- 不读 OpenCode 自己的任何数据（`opencode.db`、配置、日志）。所以 **AI 用量不做**，设置页继续写「暂不支持统计」。
- 不接它的本地服务接口和 ACP。
- 不适配 v1（npm 上的 `opencode-ai`）。
- `opencode mini` 不做卡片和状态。它和全屏界面同名，命令条照常出现，仅此而已。
- 不做自动回应。

**不能发生**：

- rapp 往 OpenCode 的配置里写东西、给它装插件。
- 读屏认错了，替用户按下「允许」。
- 改坏另外三家现有的行为。

## 3. 走法：问过用户的三件事

| 问题 | 选项 | 用户选的 |
|---|---|---|
| 适配哪个版本 | 只 v2 / v1 也做 | **只 v2**（我提的，用户没有反对）。v1 没有 7501 状态信号，官方文档已转向 v2 |
| 内容从哪取 | 1 只读屏 / 2 读屏加只读它的数据库 / 3 接它的本地服务接口 | **1 只读屏**。和另外三家同一种做法，不碰它的文件。代价：用量做不了，长回答只取当前一屏 |
| 适配哪个界面 | 1 全屏界面 / 2 `opencode mini` / 3 两个都做 | **1 全屏界面**。它是直接敲 `opencode` 出来的那个，状态信号也在它上面 |

P0 之后又问了三件（2026-12-08）：

| 问题 | 用户选的 |
|---|---|
| 手机上怎么批确认框 | **电脑端看准了再按**（另外两个选项：只能拒绝；不给按钮） |
| 手机阅读 | **沿用重排**，不改备用屏的规则 |
| 「做完」卡片带不带回答内容 | **不带**，写「做完了」；出错也会显示成做完，接受 |

## 4. 约束

- 沿用程序状态规格 §7.2 的七条线：官方原版程序、人直接驾驶、rapp 自己不产生输入、不改 CLI 的环境变量和配置。
- 状态要和屏幕互相印证，不能只信 7501 一头（已有原则）。
- 不升协议号；新字段都可缺省。
- 改 `rust/host-core` 对照表引用到的文件时，同一个提交里看 `host-core` 要不要跟（仓库 `CLAUDE.md`）。

## 5. 现状

OpenCode 在 rapp 里已经有一部分：

| 能力 | 代码 | OpenCode 现在 |
|---|---|---|
| 认出工具 | `gui/lib/embed/strip_tools.dart` | 有。`apps: ['opencode']`，`progs: ['opencode']` |
| 命令条 | `gui/lib/embed/strip_cmds.dart` | 有 `/new`、⇧Tab、`/models`、`/sessions`；压缩、用量、搜历史是空 |
| 状态 | `rust/term/src/pty/ps.rs` | 解析是通用的，没有 OpenCode 的回归样本 |
| 恢复 | `rust/term/src/pty/resume.rs` | 没有 |
| 手机回复卡 | `gui/lib/phone/reply_table.dart` | 没有（`toolKeysOf` 返回空） |
| 手机阅读 | `gui/lib/phone/reading_view.dart`、`gui/lib/term/reflow.dart` | 重排是按三家往下滚的输出量的，没有全屏程序的分支 |
| AI 用量 | `rust/service/src/ai_usage/adapters.rs` | 在 `LATER` 里，只列不算 |
| Host | `rust/service/src/host/plan.rs` | `start` 可配，默认 `claude` |

OpenCode v2 这头（**P0 改**：2.4.5 本机实测）：

- 全屏界面报 OSC 7501，`app=opencode`，有 `idle`、`working`、`blocked`（`permission`、`question`）。没有 `done`、`error`：做完和出错都回 `idle`。正常退出会清状态。
- `msg` 是固定的字（`Permission needs input`、`Input needs response`），**不带命令，也不带问题**。
- 命令行：`opencode [目录]`，`--continue`/`-c` 接上次，`--session`/`-s <id>` 接指定会话。位置参数是项目目录，不是提示词。没有 `-m`、`--agent`、`--port`、`--hostname`。
- 确认框三个按钮：允许一次、总是允许（把规则存进项目）、拒绝。没有数字键，靠焦点加回车；鼠标移过就会换焦点。Esc 是拒绝，并结束这一轮。按官方文档，拒绝会连同这个会话里其他等着的请求一起拒掉。
- 确认框最多画 8 行内容（40 列时 6 行），多的不画，也没有记号。

## 6. 设计

分五期。每一期单独能合并、能发。

### P0 探查（先做，结果决定后面的细节）

在本机 Mac 上，装 OpenCode v2 当前版，跑在 `rapp-term run` 里，接一个便宜的模型。产出：

- 记录文档 `docs/superpowers/measurements/2026-12-xx-rapp-opencode-p0.md`
- 状态回归样本 `rust/term/testdata/ps/opencode-turns.bin`
- 屏幕样本 `gui/test/term/opencode_samples/opencode-*.json`（**P0 改**：单独一个目录，现有的重排测试数着 `reflow_samples` 里的份数）

要量的十件事：

1. **7501 实际报什么**：答了探测以后，一轮对话里各个状态的顺序；`blocked` 带不带 `kind`；`msg` 里是什么字；回合结束报 `done` 还是直接回 `idle`；子 agent 有没有子记录。
2. **退出不清状态**：OpenCode 退出、shell 回到前台时，rapp 现有的「出现新提示符就丢临时记录」盖不盖得住。
3. **前台程序名**：macOS 上是不是 `opencode`（会不会是 `node`、`bun` 或别的）。Linux、Windows 由各自的 session 补量。
4. **确认框**：屏幕上长什么样；允许一次、总是允许、拒绝各是什么键；Esc 是不是拒绝；焦点默认在哪一项。
5. **提问框**（它的提问工具）：选项怎么编号，能不能按数字选。
6. **窄屏重画**：宽度 40、50、60 列时布局怎么变；侧栏还在不在；回合结束那一刻，回答的结尾是不是在屏幕上。
7. **命令**：v2 有没有压缩、用量、搜历史对应的命令或按键；复核 `/new`、`/models`、`/sessions`、⇧Tab。
8. **恢复**：`opencode --continue` 在没有历史会话时怎么表现；哪些选项后面带值。
9. **发送**：括号粘贴加回车能不能正常发出一条多行消息。
10. **Host**：`start` 设成 `["opencode"]`，巡检和提醒走不走得通。

P0 发现和本文对不上的地方，回来改本文，再往下做。

### P1 状态、恢复、命令条

**状态**

- 解析和记录表不改。加 `opencode-turns` 的回放测试，和 `claude-turns`、`codex-turns` 并列（`ps.rs` 的样本清单和探测次数断言都要带上它）。
- 回合结束如果只回 `idle` 不报 `done`：现有引擎在「从 `working`、`blocked` 变成 `idle`」时已经产生回合结束事件，不另加逻辑。P0 第 1 项确认。
- `progs` 不改：前台程序名就是 `opencode`（**P0 改**）。
- 出错也回 `idle`，所以出错的回合在 rapp 里显示成做完。分不开，接受（**P0 改**）。

**恢复**

- `resume.rs` 的表加一行：程序 `opencode`，追加 `--continue`；已经带 `-c`、`--continue`、`-s`、`--session` 的不动。
- **表要多一个开关：保留位置参数。** 现在的逻辑会丢掉位置参数（对 Claude Code、Codex 那是提示词，不能重发）；OpenCode 的位置参数是项目目录，丢了会开错地方。
- 带值的选项（**P0 改**）：`--server`、`-s`/`--session`、`-p`/`--prompt`、`--log-level`。`-p`、`--prompt` 和它的值要丢掉，理由同提示词。
- 第一个位置参数是子命令（`run`、`mini`、`serve`、`auth` 等）时，整条不动（**P0 改**）。

**命令条**

- 压缩填 `/compact`，用量填 `/usage`，搜历史留空：⌃R 在 OpenCode 里是改会话名（**P0 改**，三项都实测过）。

### P2 手机回复卡

**P0 改，整节重写。** 原来的做法是手机照 `msg` 出按钮，核对 `seq` 后发键。实测行不通：`msg` 里没有命令；鼠标移过「总是允许」之后，`seq` 没变，回车按下的就是「总是允许」；两个请求接连出现时 `seq` 也不变。

改成由被控端的 `rapp-term` 读确认框：

- `blocked` 时，`rapp-term` 从屏幕上认出确认框或提问框，把内容放进 `ps` 的新字段（可缺省）：要跑的命令或要改的文件、提问和选项、内容全不全。内容一变，`seq` 就加一，所以接连两个请求是两次提问。
- **允许一次**：手机送一个专用的键名，不是真的键。中间各层原样转发，旧版 `rapp-term` 不认识它，会拒掉，什么都不按。新版在发键的同一把锁里再看一遍屏幕：还是这个框、焦点在「允许一次」上，才按回车。有一条不对就不按，手机上写「没成功，进去看看」。
- **命令占 6 行或更多，不给「允许」**，因为后面可能还有没画出来的。只给「拒绝」和「进去看」。
- **宽窗口（实机检查后改）**：121 列起 OpenCode 在右边多画一栏。读框、读正文都先把它切掉。
- **改文件不给「允许」（评审后改）**：一个补丁可以改、删好几个文件，框里只显示第一个，从屏幕上分不出来。评审时用真 OpenCode 重现过：卡片写 `note.txt`，点允许后另一个文件被删。只给「拒绝」和「进去看」。
- **命令里有不寻常的字符，不给「允许」（评审后改）**：有的字符会把后面的分号吃掉。只放行 ASCII、带音标的拉丁字母、中日韩文字和常用全角标点。
- **内容逐字比（评审后改）**：同样宽度下差一个空格也算另一次提问；宽度变了，只允许换行的位置不同。
- **拒绝**：手机送专用的键名，`rapp-term` 发 Esc，照旧核对 `seq`。子 agent 的请求按 Esc 后会再问一句「换个做法？」，3 秒内出现、没人打过字，就替用户补一个回车（**评审后改**）。按钮旁边写明：会一起拒掉这个会话里其他等着的请求。
- **已知的限制**：
  - 两条一模一样的请求接连出现，OpenCode 不重画，分不出第二条。点第二次会写「没成功，进去看看」，不会按错。
  - 子 agent 的框有时只写模式（`- touch …`），有的命令的框没有「总是允许」，这两种都没有按钮，只能进去看。
  - OpenCode 自己不画的字符（零宽、控制字符），电脑屏幕上也看不到，rapp 同样看不到。
- **不给「总是允许」**：长期生效的决定留在终端里做【我定的】。
- **提问**：只有一个问题、单选时给选项按钮，发数字。几个问题或多选，只有「进去看」。
- 认不出来，或者对面是旧版本：没有按钮，只有「进去看」。卡片上写我们自己的话，不显示那句固定的英文。

### P3 手机阅读和卡片内容（全屏）

**阅读**

**P0 改。** 原来写「备用屏一律不重排」，对所有全屏程序生效。但 Claude Code、Codex 默认也在备用屏上（手机 V1a 探查 3），照做会让它们的阅读退回原画面，违反 §2「不能改坏另外三家」。而现有的重排用在 OpenCode 上，正文、表格、代码都对。

- 照旧重排，给 `reflow.dart` 加 OpenCode 的写法：切掉第一行会话标签和底部输入框，认出 `┃` 开头的「我说的」，`Build · 模型 · 用时` 当成小字。
- 只在认出是 OpenCode 的画面时生效。认不出来就照现在的走，宁可多不可错。
- 「看原样」照旧。看前面的内容，用 OpenCode 自己的翻页键。

**卡片内容**

**P0 改。** 原来要从 `tail`（那一刻的整屏文字）里切，但 `tail` 只写在程序状态规格里，没有做。

- 「等你」卡片：用 P2 的新字段。
- 「做完」卡片：写「做完了」，和现在的 Claude Code 一样。不另加切屏函数。

### P4 Host、文档、文案

- **Host**：不改代码。启动、巡检、等确认的信号在 P0 里都走通了（没有跑组件本身），在 Host 的说明里写一句「`start` 可以设成 `opencode`」。
- **计划要点**：`integrations/AGENTS-plan-points.md` 的标题加上 OpenCode（它也读项目的 `AGENTS.md`）。
- **汇报卡片规则**：R1 的安装器还没做。它落地时 OpenCode 作为第四家加进去，全局指令文件的位置到时再核对。本期不做。
- **文案**：README 两份、网站、`cmds_page.dart` 底部那句提示、Linux 包的说明，把 OpenCode 列进支持的工具。照仓库 `CLAUDE.md`「写给用户看的文字」那一节写，每一句对得上代码。
- **Linux、Windows**：各自的 session 按惯例对齐，不在本文展开。

## 7. 验收

1. `rapp-term run -- opencode` 里跑一轮：主控台依次显示在干活、等确认、做完；手机收到「等你」。
2. 手机上对命令点「允许一次」，OpenCode 继续；点「拒绝」，它停下。认不出格式时没有按钮。鼠标移到「总是允许」上再从手机点「允许一次」，什么都没按下（**P0 改**）。
3. 还原一个跑过 `opencode ~/proj --auto` 的终端，预填的是 `opencode ~/proj --auto --continue`（**P0 改**：全屏界面没有 `-m`）。
4. 常用语条在 OpenCode 上只出现它有的命令，逐个点一遍都对。
5. 手机上打开 OpenCode 会话的阅读，看到的是重排好的回答，没有标签行和输入框，字不串行（**P0 改**）。
6. OpenCode 退出后，这个终端不再显示它的状态。
7. 另外三家的全部现有测试不改一行照样过。

## 8. 留给实现的人定

- 认确认框、提问框和重排的具体规则（按 P0 的样本）。
- `ps` 新字段和「允许」请求的写法。
- `resume.rs` 里「保留位置参数」开关的写法。
- 每一期怎么拆任务。

## 9. 没有核实的

**P0 改**，P0 之后还剩：

- Linux、Windows 上的前台程序名和画面。
- 用户改过 OpenCode 的主题或按键之后，认不认得出确认框和焦点。
- 从别处（网页、另一个终端）批掉请求时，这边的画面怎么变。
- 「拒绝会连带拒掉其他请求」来自官方文档，没实测。
- OpenCode 的全局指令文件位置没有查。

## 10. 出处

查于 2026-12-08。

- OpenCode 命令行：<https://opencode.ai/docs/cli>、<https://opencode.ai/v2/docs/cli/commands/>
- OpenCode 界面和命令：<https://opencode.ai/docs/tui/>
- OpenCode 权限：<https://opencode.ai/v2/docs/permissions/>
- 7501 支持情况：<https://areweosc7501yet.com/>；<https://github.com/anomalyco/opencode/issues/65596>（v2 从 2.0.29 起支持，v1 没有）；<https://github.com/anomalyco/opencode/issues/60466>（退出不清状态）；<https://github.com/anomalyco/opencode/issues/61191>（mini 不报状态）
- 数据库位置（只为说明「不读」的是什么）：<https://promptgenius.net/tools/opencode/tutorials/usage-stats-plugin>
