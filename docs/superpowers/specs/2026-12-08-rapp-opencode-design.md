# rapp 适配 OpenCode CLI（设计）

- 日期：2026-12-08
- 状态：**用户已确认（2026-12-08）**。下一步是写实施计划，从 P0 探查做起。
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

OpenCode v2 这头已知的（都来自公开资料，**没有在本机实测**，见 §9）：

- 全屏界面从 2.0.29 起报 OSC 7501，`app=opencode`，有 `idle`、`working`、`blocked`（权限、提问）。`done`、`error` 还在补；退出时不清状态。
- 命令行：`opencode [project]`，`--continue`/`-c` 接上次，`--session`/`-s <id>` 接指定会话。**位置参数是项目目录，不是提示词。**
- 确认框三个结果：允许一次、总是允许（把规则存进项目）、拒绝。**拒绝会连同这个会话里其他等着的请求一起拒掉。**

## 6. 设计

分五期。每一期单独能合并、能发。

### P0 探查（先做，结果决定后面的细节）

在本机 Mac 上，装 OpenCode v2 当前版，跑在 `rapp-term run` 里，接一个便宜的模型。产出：

- 记录文档 `docs/superpowers/measurements/2026-12-xx-rapp-opencode-p0.md`
- 状态回归样本 `rust/term/testdata/ps/opencode-turns.bin`
- 屏幕样本 `gui/test/term/reflow_samples/opencode-*.json`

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
- `gui/lib/embed/strip_tools.dart` 的 `progs`：按 P0 第 3 项补名字（如果不止 `opencode`）。

**恢复**

- `resume.rs` 的表加一行：程序 `opencode`，追加 `--continue`；已经带 `-c`、`--continue`、`-s`、`--session` 的不动。
- **表要多一个开关：保留位置参数。** 现在的逻辑会丢掉位置参数（对 Claude Code、Codex 那是提示词，不能重发）；OpenCode 的位置参数是项目目录，丢了会开错地方。
- 带值的选项清单按 P0 第 8 项填（已知有 `-m`/`--model`、`-s`/`--session`、`--agent`、`--prompt`、`--port`、`--hostname`）。`--prompt` 和它的值要丢掉，理由同提示词。

**命令条**

- `builtinCmds` 里 OpenCode 的压缩、用量、搜历史，按 P0 第 7 项填。**查不到就留空**；标准不变：会做坏事的才必须留空，只是没反应不算。
- 已知 ⌃R 在 OpenCode 里是改会话名，搜历史不能填 ⌃R。

### P2 手机回复卡

- `reply_table.dart` 加 OpenCode 的键表和 `parseAsk` 分支，值来自 P0 第 4、5 项。
- **卡片上只给两个按钮：允许一次、拒绝。** 「总是允许」会把规则存进项目，这种长期生效的决定留在终端里做【我定的】。
- **拒绝按钮旁边写明**：会一起拒掉这个会话里其他等着的请求。
- 7501 的 `msg` 认不出格式时，退成薄卡片：只显示「等确认」和屏幕上光标附近几行，不给按钮（和现在 Codex 的做法一样）。
- 发键之前照旧核对 `seq`，确认还是同一次提问。

### P3 手机阅读和卡片内容（全屏）

**阅读**

- 会话在备用屏幕上（`alt` 为真）时，阅读入口**不重排，直接看原画面**。全屏程序会按手机宽度自己重画，不需要 rapp 再排一遍。
- 这条对所有全屏程序生效，不只是 OpenCode【我定的】。
- 看前面的内容，用 OpenCode 自己的翻页键；按键条上已有的上下翻页照常送过去。

**卡片内容**

- 「等你」「做完」卡片上的那几行字，取自那一刻的整屏纯文字（程序状态规格 §6 的 `tail`）。OpenCode 的一屏里有输入框、状态栏，可能还有侧栏，要先切掉。
- 新加一个切屏函数（放在 `gui/lib/phone/` 下，纯函数，输入屏幕行、输出回答区的行），用 P0 第 6 项的样本做测试。
- **切不出来就整屏不切，宁可多不可错。** 切出来的字只给人看，不触发任何输入。

### P4 Host、文档、文案

- **Host**：不改代码。P0 第 10 项通过后，在 Host 的说明里写一句「`start` 可以设成 `opencode`」。不通过就把原因记进本文，另开一项。
- **计划要点**：`integrations/AGENTS-plan-points.md` 的标题加上 OpenCode（它也读项目的 `AGENTS.md`）。
- **汇报卡片规则**：R1 的安装器还没做。它落地时 OpenCode 作为第四家加进去，全局指令文件的位置到时再核对。本期不做。
- **文案**：README 两份、网站、`cmds_page.dart` 底部那句提示、Linux 包的说明，把 OpenCode 列进支持的工具。照仓库 `CLAUDE.md`「写给用户看的文字」那一节写，每一句对得上代码。
- **Linux、Windows**：各自的 session 按惯例对齐，不在本文展开。

## 7. 验收

1. `rapp-term run -- opencode` 里跑一轮：主控台依次显示在干活、等确认、做完；手机收到「等你」。
2. 手机上点「允许一次」，OpenCode 继续；点「拒绝」，它停下。认不出格式时没有按钮。
3. 还原一个跑过 `opencode ~/proj -m x/y` 的终端，预填的是 `opencode ~/proj -m x/y --continue`。
4. 常用语条在 OpenCode 上只出现它有的命令，逐个点一遍都对。
5. 手机上打开 OpenCode 会话的阅读，看到的是按手机宽度重画的原画面，字不串行。
6. OpenCode 退出后，这个终端不再显示它的状态。
7. 另外三家的全部现有测试不改一行照样过。

## 8. 留给实现的人定

- 切屏函数的具体规则（按 P0 的样本）。
- 键表和 `msg` 的正则（按 P0 的实测）。
- `resume.rs` 里「保留位置参数」开关的写法。
- 每一期怎么拆任务。

## 9. 没有核实的

- §5 里 OpenCode v2 的行为都来自官方文档、issue 和第三方页面，**没有在本机跑过**。P0 就是为了核实它们。
- 「全屏程序按宽度自己重画，所以手机上不用重排」是我的推断。
- 「回合结束只回 `idle` 时现有引擎已经够用」是我读规格得出的，没有读到对应的测试。
- OpenCode 的全局指令文件位置没有查。
- `opencode mini` 报不报状态，只知道 2.2.5 时不报，之后没查。

## 10. 出处

查于 2026-12-08。

- OpenCode 命令行：<https://opencode.ai/docs/cli>、<https://opencode.ai/v2/docs/cli/commands/>
- OpenCode 界面和命令：<https://opencode.ai/docs/tui/>
- OpenCode 权限：<https://opencode.ai/v2/docs/permissions/>
- 7501 支持情况：<https://areweosc7501yet.com/>；<https://github.com/anomalyco/opencode/issues/65596>（v2 从 2.0.29 起支持，v1 没有）；<https://github.com/anomalyco/opencode/issues/60466>（退出不清状态）；<https://github.com/anomalyco/opencode/issues/61191>（mini 不报状态）
- 数据库位置（只为说明「不读」的是什么）：<https://promptgenius.net/tools/opencode/tutorials/usage-stats-plugin>
