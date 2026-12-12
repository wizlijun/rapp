# 模型档位标记 · 实现计划（SF-261212-19）

日期：2026-12-12　依据：`docs/superpowers/specs/2026-12-12-rapp-model-tier-marks-design.md`（确定版）
分支：`feat/model-tier-marks`，工作目录 `.worktrees/model-tier`。

## 摸底结论（写计划前核对过的）

- **为什么会沿用**：Claude Code 的 `/model` 会把选择写进 `~/.claude/settings.json` 的 `model`，`/effort` 写进 `modelSettings.<模型>.effortLevel`，之后所有新会话都用它。codex 的 `model`/`model_reasoning_effort` 在 `~/.codex/config.toml`（本机现在是 gpt-6-luna），agy 的 `model` 在 `~/.gemini/antigravity-cli/settings.json`（本机现在是 Claude Sonnet 5.5 (Medium)）。rApp 新建的文本终端只是一个 shell，人敲 `claude` 时就吃到了这些保存的选择。
- **优先级**（Claude Code 文档）：模型 `/model` > `--model` > `ANTHROPIC_MODEL` > settings；深度 `CLAUDE_CODE_EFFORT_LEVEL` > 会话里的 /effort > `--effort` > settings。所以默认用**命令行参数**带上（`--model`、`--effort`），会话里人再改照样生效；不用环境变量（`CLAUDE_CODE_EFFORT_LEVEL` 会压过会话里的 /effort）。
- **读当前模型**：Claude Code 的状态栏输入带 `model.id` 和 `effort.level`（文档 statusline.md），rApp 已经接管了状态栏命令（`rapp statusline`），它运行时环境里有 `RAPP_TERM`，能按终端记。agy 的状态栏同样走 `rapp statusline --agy`。codex、opencode 没有状态栏：读前台进程的命令行参数，再读各自的配置文件。
- **各 CLI 的启动参数**：claude `--model <id> --effort <low|medium|high|xhigh|max>`；codex `-m <slug> -c model_reasoning_effort=<lvl>`；agy `--model <id>`（id 自带深度，如 `gemini-4-neon-high`，`agy models` 列出）；opencode `-m provider/model#variant`。
- **套餐能不能用**：codex 的 `~/.codex/models_cache.json` 是按账户取回的可用模型表（本机今天取回，里面**没有** GPT-6.2 Sol）；agy 要跑 `agy models`（联网、要 10 秒），不能每次开终端都跑。

## 分段

每段：先写测试，再实现；段末跑这一段涉及的测试（`nice -n 19`），过了提交，再开下一段。

### 第 1 段：对照表和纯逻辑

- 数据文件 `gui/assets/model_tiers.json`（pubspec 加进 assets）：表头日期；每家：名字、每个型号（id、显示名、卡片简写、所在档、认它的写法）、四档各用哪个「型号·深度」、默认档；每个 CLI 怎么写模型和深度参数。Rust 用 `include_str!` 读同一个文件（rapp-term 里的 `model_tiers.rs`），不在代码里写第二份。
- Dart `gui/lib/model_tier.dart`：
  - `Vendor`（anthropic/openai/google/deepseek）、`Tier`（top/strong/mid/light，顶级/强/中/轻）、`Effort`（0/L/M/H/XH/MX）。
  - `parseEffort`：low/medium/high/xhigh/extra/max/none/minimal/off 及 agy 的 `(High)`、`-high` 后缀。
  - `identify(String raw)` → 厂家、型号（表里的或不认得）、从名字里带出的深度。认 `claude-opus-5-5`、`claude-opus-5-5[1m]`、带日期尾巴、别名 opus/sonnet、agy 的 `gemini-4-neon-high` 和「Claude Sonnet 5.5 (Medium)」、opencode 的 `deepseek/deepseek-v4-pro`、codex 的 `gpt-6.2-sol`。
  - `ModelPolicy`：一组 (厂家, 型号, 深度) → 档；默认 = 对照表四档；`tierOf(run)`：先查「型号·深度」，没有就按型号所在的档。
  - `ModelMarkInfo markOf(AiRun?)`：简写、深度缩写、档、贵（顶级或 MX）、读不到（`?`）、厂家图标。
  - `pickerOrder(options)`：强·H、中·H 最前；次常用照常；MX、0、L 收进「更多」。
- Rust `rust/term/src/model_tiers.rs`：解析同一个 JSON；给第 4 段用的「某个 CLI 的默认参数」和「默认型号的显示名」。
- 测试：Dart `gui/test/model_tier_test.dart`，Rust 单元测试；两边都核对表里每家默认是强档·H，和 spec 第二节的表一致。

### 第 2 段：每个终端在用哪个模型（被控端）

- `rapp statusline`：照旧写 `claude.json`/`agy.json`；另外按 `RAPP_TERM` 写 `~/.config/rapp/statusline/term/<key>.json`：`{at, prog, model, effort}`（Claude：`model.id`、`effort.level`；agy：从它的输入里找 model/effort 字段）。key 只收 16 位十六进制。
- rapp-term 持有者：前台程序变了（pgrp 变了）时读一次「启动时的说法」：命令行参数（`--model`/`-m`/`-c model=…`/`--effort`/`-c model_reasoning_effort=…`/opencode 的 `#variant`），再读配置文件（Claude settings 的 `model` 和 `modelSettings.<model>.effortLevel`，codex 的 config.toml，agy 的 settings.json，opencode.json）。状态栏的记录比前台程序开始得晚才算数，有就用它（它跟着会话里的 /model、/effort 变）。
- `Status` 和 `TermRow` 加 `ai: {prog, model?, effort?}`，只在前台是 claude/codex/agy/opencode 时有；`far.rs` 的 ROW、`outbox/diff.rs` 带上；GUI 的 `TermRow.ai`、手机 `home_model` 解析。
- 测试：参数解析、配置文件读取、状态栏记录新旧、`told` 带 `ai`。

### 第 3 段：卡片上的标记（界面）

- `gui/lib/ui/vendor_mark_paths.dart`：四家图标的路径数据原样照抄（Claude 星芒、Gemini 四角星、DeepSeek 鲸鱼：Simple Icons 16.40.0 CC0；OpenAI：Lobe Icons 1.107.0 MIT，evenOdd），写明来源和版本，照 `os_mark_paths.dart`。
- `gui/lib/ui/model_mark.dart`：`ModelMark` = `[贵] [图标] [模型·深度]`。小块高 17、字 12、字重 500、左右 4，圆角 = min(主题圆角, 3)；四档的底/框/字按 spec 表；轻档虚线框；`?` 用 warn 45% 框、85% 字；图标 13 px、跟 muted、Gemini ×1.1、离小块 4；「贵」11 px 加粗 muted、在图标左边 5。
- `SessionCard` 第一行：标题在左（Expanded，放不下先截标题），标记在右，右边距和第二行的「⋯」对齐（离边框 8），标题和标记之间至少 8。适用：Host 卡、小弟卡、前台跑着 AI CLI 的文本终端卡。
- `HostTitle` 去掉「名字（模型）」：标题只写名字，模型挪进标记。
- 手机首页的卡片同样带标记（`phone/card_kit.dart` 一类，若和桌面共用 `SessionCard` 就自然带上）。
- 截图：子 agent 用 widget 测试的 golden/截图在三套主题、列宽 256/220 出图，放 `/Users/bruce/rapp/agent/250068177/crew/sf-261212-19-shots/`，对照 v2 效果图写结论。
- 测试：每档的样式、贵、`?`、截标题不截标记、Host 卡不带括号。

### 第 4 段：新建终端、Host、小弟都用默认，不沿用

- rApp 的 shell 钩子（`rust/term/src/pty/hook/rapp.zsh`、`rapp.bash`、`rapp.fish`）给 `claude`、`codex`、`agy` 加同名函数：人没写模型参数时，在参数前面带上默认的模型和深度，并先打一行「rApp：这次用 Opus 5.5 · H（默认）」；写了模型参数就原样运行。默认参数由持有者按对照表算好放进环境变量（`RAPP_AI_CLAUDE` 等）。
- 套餐用不了默认模型（codex：`models_cache.json` 里有模型表、却没有默认的那个）：不启动，打一行说明，并让这个终端进「需要你」（终端的程序状态报「等你」+ 原因）；人写明模型就照常启动。
- Host 自己：Host 组件发启动命令时，命令是 claude/codex/agy 且没写模型，就补上默认参数；codex 用不了默认时，组件报原因，不启动。
- 小弟：Host 终端用 `rapp term open -- <AI CLI> …` 开终端时必须写模型参数，没写就拒绝，告诉它怎么写；`integrations/host/rapp-host-dispatch.md` 写明：按模型策略选档、命令里写模型和深度。
- 测试：钩子函数（zsh/bash 实跑）、默认参数、Host 启动命令补参数、`term open` 拒绝没写模型的。

### 第 5 段：Host 设置页的「模型策略」

- 存放：确认过的标记放 `rapp-host.json` 的 `models`（`{confirmed, rows:[{vendor, model, effort, tier}]}`）；「哪类活用哪一档」是 Host 目录里的 `MODELS.md`（Host 自己的规矩文件，人和 Host 都能改）。
- 没有 `models` 时，由服务按对照表写一版草稿（记为 Host 标的、未确认）；Host 的技能说明里写：看一遍草稿，按这台机器能用的型号改，写好「哪类活用哪一档」，等东家确认。
- `host_get` 带 `models`（草稿或确认过的、版本号、MODELS.md 的内容）；`host_set` 带 `models` 单独写（像灵魂矩阵）。
- 设置页加一页「模型」：列出每家每个「型号·深度」和它的档、改档、加一行（选择器按 `pickerOrder` 排，「更多」收起少用的）、「哪类活用哪一档」文字、未确认时顶上「Host 标的，确认后生效」+「确认」。
- 卡片的档：这台设备的 Host 确认过的策略，否则对照表。MainState 记各设备取到的策略。
- 测试：Rust 草稿/读写/版本冲突；Dart 页面和排序。

### 第 6 段：项目最低档提醒

- 项目加「至少用哪一档」（`Project.extra['min_tier']`，跟着项目同步）；项目菜单里设。
- 这个项目里的 AI 终端（属于项目的卡片）在用的档低于它：「需要你」提醒一次，不拦着；✕ 或看过后同一终端同一个模型不再提。
- 测试：低于才提、只提一次、换了模型再提。

## 收尾

- 全量门禁：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace -- -D warnings`、`flutter analyze`、`flutter test`（都 `nice -n 19`）；swift 门禁不涉及（没改 Swift）。
- 合并最新 main，在 main 上 `git merge --no-ff`，删工作目录和分支；`tasks/small-fixes.md` 改成已完成。
