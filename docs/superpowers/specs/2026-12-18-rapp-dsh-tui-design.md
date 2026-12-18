# rApp 接入 dsh-tui（DeepSeek Harness 终端版）设计草稿

- 日期：2026-12-18
- 状态：**草稿**，还没定要不要做；不改代码。
- 来源：高桥·健二（Host 537063009）12-17 的初步方案和源码剖析报告（只当参考）；本机小弟 12-18 在隔离 HOME 里重新实测、对源码。
- 实测对象：`feuvan/dsh-tui/dsh-tui` 0.3.0-rc.3-20261217.1（brew 装在 `/opt/homebrew/Cellar/dsh-tui/0.3.0-rc.3-20261217.1`），内核 `0.3.0-rc.3`，源码 `feuvan/deepseek-harness` 标签 `dsh-tui-v0.3.0-rc.3-20261217.1`（提交 35d9f9e）。高桥看的是 rc.2，下文行号都按 rc.3。
- 对照：rApp main ff9e11ffa；OpenCode 接入规格 `2026-12-08-rapp-opencode-design.md`。

## 1. 结论

- **值得接，但当第五家「DeepSeek 专用」工具接，不替代 OpenCode。** OpenCode 还管别家模型（规格 §1 说的 Qwen 等），而且本机 OpenCode 已经能跑 DeepSeek（`ones/deepseek-v4.1-flash`、`opencode/deepseek-v4.1-flash-free`）。
- **它比 OpenCode 好接的地方**：自己报 OSC 7501（idle / working / blocked / clear，实测四种都有）；不进备用屏，普通滚动历史，手机阅读不用专门重排；会话 id 启动时就印在屏幕顶上，退出时印恢复命令；会话有明文 JSON，带 token 用量和模型。
- **比 OpenCode 难的地方**：确认框和提问框在 7501 里分不开（都报 `kind=question`），而 rApp 现在把 question 当成"文字就是答案"直接放过 Gate Two——**不先改门禁就不能让 Host 用它**；没有 `--model`/`--effort`；没有 Windows 包；还是预发布版（rc，一天出两版）。
- **真模型没跑过**（本机没有能用的 DeepSeek 凭据，见 §7）。所有状态和框是用本机假接口（只回固定 SSE 的 Anthropic Messages 替身）跑出来的；接之前要东家给一个能用的凭据再跑一次。

## 2. 实测事实（rc.3）

| 项 | 结果 | 证据 |
|---|---|---|
| 安装 | brew 装上（第一次下载 SSL 断，重试成功）；包 195.6MB；包装脚本 `exec "$root/dsh-tui" tui "$@"`，只有 `plugin` 不加 `tui` | `brew info`、`bin/dsh-tui` 原文 |
| 7501 探测 | 启动发 `ESC]7501;?ESC\\`；rApp 回的 `ESC]7501;?ESC\\`（`rust/term/src/pty/ps.rs:547`）它认 | PTY 原始字节 |
| idle | `ESC]7501;state=idle:app=dsh ESC\\` | 同上 |
| working | `state=working:app=dsh:msg=V29ya2luZ+KApg==`（Working…）；中文界面 `msg=6L+Q6KGM5Lit4oCm`（运行中…） | 同上 |
| blocked | 提问框和确认框**同一串**：`state=blocked:app=dsh:kind=question:msg=V2FpdGluZyBmb3IgeW91ciBpbnB1dOKApg==`（Waiting for your input…） | 同上；源码 `packages/tui/tui/src/lifecycle.ts:2755-2756` |
| clear | 退出时 `state=clear:app=dsh`，然后 `?2004l` | 同上；`lifecycle.ts:381` |
| 备用屏 | 默认 inline，全程没有 `?1049h`；但配置 `screen: fullscreen` 会进备用屏并开鼠标（`packages/tui/tui/src/config.ts:87`） | 原始字节；源码 |
| bracketed paste | 启动 `?2004h`，退出 `?2004l`；`ESC[200~…ESC[201~` 加回车能发出去 | 原始字节 |
| OSC 9;4 | 也报进度条（`9;4;3` 忙、`9;4;0` 闲），忙时每秒一次 | 原始字节 |
| OSC 7577 | 不报（源码里也没有） | 原始字节；源码 grep |
| AGENTS.md / CLAUDE.md | 都读进了系统提示 | 假接口收到的请求里有两个标记 |
| skills | `<git 根>/.agents/skills/<名>/SKILL.md` 的描述进了请求；正文按需由 `skill` 工具读；默认监听文件变化（`skill-filesystem/src/index.ts:113`，`discover.ts:184-185`） | 请求里有描述标记 |
| 接回 | `dsh-tui --resume session-<uuid>` 接回同一会话（第 4 轮，用量接着累加）；启动时屏幕第二行就是 `deepseek-flash • session-<uuid>`；退出印 `Resume this session with: dsh-tui --resume session-<uuid>` | 原始屏幕 |
| 会话文件 | `~/.dsh/sessions/--<cwd 把 / 换成 ->--/session-<uuid>/session.v4.jsonl.zstd`（0600）+ `session.lock`；明文 `~/.dsh/storages/session_projcache/sessions/session-<uuid>.json`（0600） | `find` |
| 用量 | 明文 JSON 的 `rows.tokenUsage.val.totals` = {uncachedInputTokens, outputTokens, cacheReadTokens, cacheWriteTokens}，和假接口发的数对得上（5 次×123 = 615 等）；生成标题那一次不算 | JSON 原文 |
| 模型 | 默认 `deepseek-flash`（显示名 DeepSeek-V4.1-Flash）、effort `high`；另一个是 `deepseek-v4-pro`；明文 JSON 的 `rows.modelSelection.val.lastUsed` | 请求体；`llm-deepseek/src/models.ts:10,19` |
| 未登录 | 没有凭据时整屏「Connect a model / 连接模型」向导，7501 报 **idle**；跳过以后发话报 `Turn failed: MISSING_CREDENTIAL: …`，也回 idle | 原始屏幕 |

## 3. 高桥的 5 处差异，逐条核实

1. **确认框和提问框都报 kind=question —— 对。** 实测两种框的 7501 一字不差；只能从屏幕上分：确认框标题 `Approval required`/`需要审批`，按键 `[a] Allow once [r] Reject`/`允许一次`、`拒绝`（`copy.ts:157-161,1013-1015`）；提问框标题 `Question · <header>`/`问题`。
   - 对 rApp 的影响（代码确认）：`gated.rs:748-751` 对 question 只拦 `--allow-once/--deny`，带 `--answer` 的普通文字和按键放行；`commands.rs:196-198` 让文字整串加回车送进去；`gated.rs:187-189` 不记审计。也就是开这个终端的人（Host 开的小弟终端就是 Host）可以用 `rapp term send <会话> a --no-enter --answer <状态号>` 替东家点「允许一次」。
   - 现场实测：`--allow-once`、`--keys` 两次都因为终端状态被别人先改了（返回「终端的状态变了」），没测成；绕过这条靠上面的代码证据。
2. **命令行没有 --model / --effort、模型名对不上 —— 对，细节有出入。**
   - `dsh-tui --help` 只有 `--resume`、`--preset`。
   - `--patch` 只写 `model` 时整块替换，报 `$.provider missing required value`，卡在 `waiting for service: agentDefaultModel`；**连 provider 一起写**（`provider: deepseek-official` + `model: deepseek-v4-pro`）就能用，请求里的 model 变成 `deepseek-v4-pro`。所以模型能在启动时定，effort 不能（只能会话里 `/effort` 或 Ctrl+T，按会话存）。
   - 模型名：dsh 用 `deepseek-flash`；rApp `gui/assets/model_tiers.json:196-200` 的 Flash 条目 id 是 `deepseek-v4.1-flash`、匹配 `^deepseek-v4(-[0-9]+)?-flash`，**认不出 `deepseek-flash`**。但不该像高桥说的把 id 改掉：本机 OpenCode 的模型就叫 `deepseek-v4.1-flash`。应该是匹配式加上 `deepseek-flash`。
3. **配置能写 JS、有全放开模式 —— 对，而且比写的更宽。**
   - `~/.dsh/profiles/tui/cordis.patch.yml` 里的 `!!js` 启动时就执行：实测写一个文件成功。
   - `DSH_PERMISSION_MODE=danger-full-access`：实测页脚显示 danger-full-access，要求提权的命令不弹框直接跑了。
   - **高桥没写到**：会话里打 `/permission danger-full-access` 会写进 `cordis.patch.yml` 的 `defaultPreset: danger-full-access`，**之后所有新会话都默认全放开**（实测新开会话页脚就是 danger-full-access）。
4. **没登录时报 idle —— 对。** 中英文向导原文都拿到了（§2）。向导里按键会选登录方式，所以不能当输入框发话。
5. **没有 Windows 包 —— 对。** rc.3 的 Release 只有 linux-arm64/x64、macos-arm64/x64 和 install.sh（`gh api` 列表）；`release-dsh-tui.yml` 的矩阵也只有这四个。上游有 `windows-package.yml`、`ci-windows.yml`，那是桌面版，没看是不是带命令行。

## 4. 高桥没写到的

- `/permission danger-full-access` 会把整个配置改成默认全放开（见 §3.3）。Host 自检只看启动参数不够，要读 `cordis.patch.yml`。
- 补全弹出时 Enter 是「插入」不是「执行」：`/permission danger-full-access` 加一次回车只插入补全，要再按一次才执行。rApp 的命令条按钮要按两次或先 Esc。
- 默认带遥测：`session-telemetry-otel`，`mode: FEEDBACK_ONLY`，地址 `https://dsh-otel-collector.deepseeksvc.com/v1/logs`（默认配置第 121-138 行）。FEEDBACK_ONLY 具体发什么，源码没看，不知道。
- 默认联网查更新（GitHub/Homebrew），`DSH_TUI_UPDATE_CHECK=0` 关（`update-check.ts:245`）。
- 进度条 OSC 9;4 忙时每秒重发一次（rApp 不用它，只是多一点字节）。
- 有 `screen: fullscreen` 配置，打开就进备用屏，和"不进备用屏"的前提冲突；rApp 要么不管（读屏会坏），要么检查配置。
- 每次回合会多一次请求生成标题（不进用量）。
- 还是 rc：rc.2 和 rc.3 是同一天（12-17）出的，fork 维护者是个人（feuvan）。

## 5. 和 OpenCode 比

| rApp 要的 | OpenCode（已接） | dsh-tui（实测） | 谁好 |
|---|---|---|---|
| 状态 | 7501，但只报固定字样，内容靠读屏（`ask.rs` `opencode()`） | 7501 四种状态都报，也是固定字样；不进备用屏 | dsh 略好：滚动历史在、阅读不用专门重排 |
| 确认框 / 提问框 | 读屏分得清，按钮照屏幕 | 7501 分不清，必须读屏；确认框只有「允许一次 / 拒绝」，没有「总是允许」 | 打平（都要读屏）；dsh 不先改门禁有口子 |
| 安全门禁 | `--auto` 拦（`never.rs:242`）；写 `opencode.json(c)` 永远要问 | `DSH_PERMISSION_MODE`、`/permission` 写进配置、`!!js` | OpenCode 好管 |
| 加模型 | 命令行 `-m`；多家模型 | 只有 DeepSeek 两个；启动换模型只能 `--patch` 整块写 | OpenCode 好 |
| 接回对话 | rApp 先定 id（`-s ses_rapp…`，`resume.rs:114-128`） | 不能先定 id；但启动就印 id、退出印恢复命令、明文 JSON 有 cwd | OpenCode 好一点（不用找） |
| 用量 | 只列不计（`adapters.rs:28` LATER） | 明文 JSON 有每会话累计 token | dsh 好 |
| Host 技能 | 写进 AGENTS.md | 读 AGENTS.md 也读 .agents/skills，改了不用重启 | dsh 略好 |
| 登录检测 | 读屏 `Error:` | 读屏：向导标题、`MISSING_CREDENTIAL` 等错误码 | 打平 |
| Windows | 有 | 没有 | OpenCode 好 |
| 成熟度 | v2 正式版 | 0.3.0-rc | OpenCode 好 |

## 6. 要改哪些地方（对照 OpenCode 当初改的）

OpenCode 是 5 个合并做完的：1562eead9（状态、手机回复、阅读、恢复、命令条）、99350aeef（宽屏）、1b332f2a8（按钮照屏幕）、b2a613997（Host 工具表）、4991c1520（Host 模型列表）。dsh-tui 建议分四段，第一段做完就能让东家自己试，第二段做完才让 Host 用。

### 段 1：认识它 + 关上门禁口子（先做，必须）

- `rust/term/src/serve/commands/gated.rs:748-751`：`app=dsh` 的 question，只有读屏读到提问框标题（`Question`/`问题`）才当提问；读不到或读到 `Approval required`/`需要审批` 一律当 permission（宁可多拦）。同步改 `commands.rs:196-198` `takes_a_key`、`gated.rs:187-189` `answers_permission`、`serve.rs:829-840` 的审计。更省事的做法是在 `ps` 进来时就按屏幕改写 kind（`ps.rs` 解析处），三处都不用动——要实测哪种稳。
- `rust/term/src/pty/ps.rs:612-614` `reads_screen`：加 `"dsh"`。`rust/term/src/pty/mod.rs:396-403` `asks`：加 `Some("dsh") => ask::dsh(..)`。`rust/term/src/pty/ask.rs`：新写 `dsh()`，认底部面板（inline，面板在最下面，标题行 + `Tool / <工具>` + `$ <命令>` + 理由 + 按键行）。
- `rust/term/src/gate/never.rs:91-92` `HARNESS_FILES`：加 `.dsh/profiles`（`cordis.patch.yml`、`cordis.yml`、`package.json`）；`never.rs:88` `SECRET_DIRS` 考虑加 `.dsh/.credentials.yaml`。
- `never.rs:216-247` `allow_all`：加 `"dsh-tui"`：环境里 `DSH_PERMISSION_MODE=danger-full-access`（要确认 `unwrap` 看不看得到 `env X=Y` 前缀）、`--patch` 文件里出现 `danger-full-access` 或 `never`。发给它的文字里有 `/permission danger-full-access` 也要当全放开拦。
- `rust/service/src/host/check.rs:59-63`：加 `"dsh-tui"`：读 `~/.dsh/profiles/tui/cordis.patch.yml`，有 `defaultPreset: danger-full-access`、`approval: never` 判 AllowAll；有 `!!js` 判 Unknown（算不出来）。
- 认名字：`gated.rs:38` `AGENTS` 加 `"dsh-tui"`；`rust/term/src/gate/words.rs:68-71` 卡片标题；`rust/term/src/pty/ai.rs:13` `PROGS`；`gui/lib/embed/strip_tools.dart:15-21` 加 `AgentTool('dsh', 'DeepSeek Harness', apps: ['dsh'], progs: ['dsh-tui'])`；`gui/lib/model_tier.dart:187` `vendorOfProg` 加 `'dsh-tui' => Vendor.deepseek`，`model_tier.dart:215` `aiClis`。
- `rust/net/src/trust.rs:18-23` `DEFAULTS`：要不要默认放开 Host 开 dsh-tui，**东家定**；加的话 `DEFAULTS_VERSION` 提到 2。
- `gui/assets/model_tiers.json:200`：Flash 的 match 加上 `^deepseek-flash`，id 不动。

### 段 2：手机上答确认框和提问

- `gated.rs:136-150` `allow_keys`：`Some("dsh") if ps.ask.is_some()` → `a`；`gated.rs:152-159` `deny_keys`：`r`（Esc、Ctrl+C 也是拒绝，实测 Ctrl+C 关框后回到 working→idle）。
- `rust/term/src/gate/prompt.rs:24-74` `classify_prompt`：从读屏结果出 `Ask{kind:"command", whole}`；确认框没有「总是允许」，不出那个按钮。
- `gui/lib/phone/reply_model.dart:165-167` 加 `_dsh`；`gui/lib/phone/reply_table.dart:27-40`；`rust/term/src/pty/reply.rs:26-34` 照 OpenCode 的伪按键或通用化。
- `gui/lib/hub_client.dart:484-485`、`rust/service/src/outbox/diff.rs:27-37`：去掉固定字样 `Waiting for your input…`/`等待你的输入…`、`Working…`/`运行中…`。

### 段 3：接回、用量、模型

- `rust/term/src/pty/resume.rs:66-176` 加一行：`back: Opt{opt:"--resume"}`，`pin: None`（tui 不能先定 id），`how` 无（没有"接上一个"）。id 从哪来：启动屏幕第二行 `<模型> • session-<uuid>`，或明文 JSON 里 `identity.cwd` 等于终端目录、`createdAt` 晚于终端开的那个。退出横幅也行但不能等退出。
- `rust/term/src/pty/convo.rs` / `resume.rs:211` `STARTS_OVER`：加 dsh 的 `/clear`、`/resume`、`/sessions`（换会话的命令，按 `--help` 和 `/help` 核对）。
- `rust/service/src/ai_usage/adapters.rs:19-28`：先放进 `LATER` 只列；第二步加 `Provider::Dsh` 读 `tokenUsage.totals`（是会话累计，按天算要自己记上次的数做差）。
- `rust/term/src/ai_start.rs:13`：dsh 没有参数可塞；要给默认档就生成一份完整的 `agent-default-model` patch（带 provider）用 `--patch` 传，effort 给不了。`rust/term/src/pty/ai.rs` 的 `from_config`：模型读明文 JSON 的 `modelSelection.lastUsed` 或页脚。
- `gui/lib/embed/strip_cmds.dart:118-168`：dsh 的命令条（`/model`、`/effort`、`/compact`、`/sessions`、`/status`、`/account` 等），注意补全弹出时第一次回车只插入。

### 段 4：Host、诊断、安装

- `rust/patrol/src/tools.rs:37-42` `TOOLS`：加 `Tool { program: "dsh-tui", name: "DeepSeek Harness", skills: Skills::AgentsSkills }`（它两种都读，选一种别重复）。
- `rust/service/src/host/login.rs:51-125` 加一行：`need: "在 dsh-tui 里 /login"`；读屏标志：`Connect a model`/`连接模型` 向导，`MISSING_CREDENTIAL`、`ACCOUNT_SIGN_IN_REQUIRED`、`ACCOUNT_TOKEN_INVALID`、`INVALID_CREDENTIAL`（后三个是高桥从源码读的，没实测）；`status: None`。
- `rust/service/src/diag/mod.rs:131-140` `argv_for`：dsh 不能带第一句话启动，要等 idle 再送，或者 diag 不选它。
- `integrations/host/rapp-host-patrol.md:23`、`rapp-host-dispatch.md:19`：补登录说法。
- 启动环境：rApp 开它时带 `DSH_TUI_UPDATE_CHECK=0`，要不要关遥测（`DSH_TELEMETRY_OTLP_URL`），**东家定**。
- Windows：没有包，表里只在 macOS/Linux 列它。

### 可选：请上游改

确认框报 `kind=permission` 带工具和命令摘要；tui 加 `--model`、`--effort`、`--session-id`；报 OSC 7577。上游改了 rApp 会简单很多，但 rApp 不能等它：段 1 的读屏兜底要留着（旧版本二进制还会报 question）。

## 7. 还没验证、要东家做的

- **真模型**：本机没有能给 dsh-tui 用的 DeepSeek 凭据。查过的路：
  - rapp-llm 网关（localhost:28001）：活着（healthz 200），但所有模型接口不带 key 都 401；是 OpenAI 格式、模型名 text-lite/text-pro，dsh 的官方路由要 Anthropic 格式（`api.deepseek.com/anthropic` 或 `DEEPSEEK_BASE_URL`）。没用 key，没试。
  - OpenCode：`opencode models` 列出 `ones/deepseek-v4.1-flash`（自建 provider，配置在 `~/.config/opencode/opencode.jsonc`，按规矩没读）和 `opencode/deepseek-v4.1-flash-free`（OpenCode 自家免费额度，dsh 用不了）。
  - 东家可选：自己在一个终端里开 dsh-tui 走 `/login` 浏览器登录（会写 `~/.dsh/.credentials.yaml`）；或者给一个 DeepSeek API key 放环境变量；或者告诉我们 `ones` 那个 provider 有没有 Anthropic 格式的入口。
- 门禁绕过的现场实测（代码证据够了，但没跑成一次）。
- `ACCOUNT_*`、`INVALID_CREDENTIAL` 这几种报错屏幕。
- `FEEDBACK_ONLY` 遥测到底发什么。
- Linux 包。

## 8. 待东家定

1. 接不接；接的话先做段 1 让你试，还是四段一起排。
2. Host 能不能默认开 dsh-tui（`trust.rs` DEFAULTS）。
3. rApp 开它时要不要关更新检查和遥测。
4. 要不要去请上游改（确认框 kind、`--model`）。
