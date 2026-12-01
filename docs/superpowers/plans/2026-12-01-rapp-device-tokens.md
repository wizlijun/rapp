# AI 用量组件 实现记录

**规格：** `docs/superpowers/specs/2026-12-01-rapp-device-tokens-design.md`（下文「§」指它）；组件框架见 `2026-12-01-rapp-service-components-design.md` 和计划 `2026-12-01-rapp-service-components.md`。

**分支：** `feat/service-components`（和组件框架、组件设置页同一个分支）。

## 服务（`rust/service/src/ai_usage/`）

| 文件 | 内容 |
|---|---|
| `mod.rs` | 组件 `ai_usage`（默认关，`RunAs::User`，配置版本 1）、运行循环、快照、用户目录、终端标签匹配 |
| `adapters.rs` | Claude Code / Codex / agy 的增量读取：偏移表、换文件（inode）重读并跳过已取过的事件、半行等下次、Claude 同一消息多行只算一次、Codex 累计值相减 |
| `store.rs` | 任务（工作段、按天按模型的用量、子任务）、每天汇总、保留 90 天 / 2 年、`tasks.jsonl` / `daily.jsonl` |
| `quota.rs` | 额度窗口、级别（80% 注意 / 95% 危险）、过了恢复时间算已恢复、30 分钟速度预测、状态栏记录的解析 |
| `price.rs` | 价格表（按模型名前缀，带日期 `PRICED_AT`）、四类计价（Claude 两种缓存写入）、汇率 |
| `config.rs` | 配置校验、没存配置时按探测结果、探测（PATH + 数据目录 30 天内） |
| `link.rs` | 接入 / 还原状态栏：没改过别的就逐字节还原，改过就只放回 `statusLine`；有注释、只读时拒绝 |
| `serve.rs` | `ai_usage`、`watch_ai_usage`、`ai_usage_tasks`、`ai_usage_daily`、`ai_usage_refresh`、`ai_usage_link`、`ai_usage_clear`（设备之间和 IPC） |

- 读的时机：每 5 秒看一遍文件的大小和修改时间，变了才读新增部分（规格允许通知不可用时轮询；5 秒比 30 秒更新）。首次回填每轮读 8 MB，轮间隔 50 ms，回填完之前快照里 `backfilling: true`。
- 成本按美元、按当时的价格算进任务，存四位小数；显示时按订阅含义分成实付（`api`）和折算（订阅类、`auto` 认不出），`none` 不算。
- 权限：快照和每天汇总，能 `list_apps` 的设备都能读；任务（标题是用户对 agent 说的第一句话）、接入、清除只给拿着同一把钥匙登录过的设备。
- 运行身份：服务以用户身份运行时读 `$HOME`；macOS 系统身份时读控制台用户（`/dev/console` 的属主）的目录，写的文件交还给这个用户；Windows 系统服务模式暂不支持（组件 `degraded`，原因写明），见待办。
- 任务名字：任务最近 10 分钟有活动、并且同目录下有个 rapp 文本终端前台跑着这个 CLI，就用这个终端的标签命名（D4），任务里带 `term`。

## hub（`rust/hub/src/ai_usage.rs`）

- `watch_components` 列出 `ai_usage` 开着才开 `watch_ai_usage`；关掉发 `{"event":"ai_usage","id","off":true}`，离线 / 暂停发 `gone`，老设备 `unsupported`。
- 命令：`ai_usage_tasks`、`ai_usage_daily`、`ai_usage_refresh`、`ai_usage_link`、`ai_usage_clear`。

## 命令行（`rust/cli`）

- `rapp tokens [设备…] [--refresh]`：每台今天的工时单；额度按账号合并，取读到时间最新的那份，后面写「（…共用）」。
- `rapp tokens tasks|daily [设备]`、`rapp tokens pick`（退出码 4 没有合适的）。
- `rapp statusline [--agy]`：状态栏中转，记录到 `~/.config/rapp/statusline/<claude|agy>.json`，原命令 1 秒内转发输出。

## 界面（`gui/`）

设备列的 token 卡片、明细（概览 · 任务 · 每天）、设置页（注册在 `componentSettingsPages['ai_usage']`）、「需要你」的额度行（按账号合并）。

## 和规格不同、或要知道的

- **agy 真机核实（Bruce 的 Mac，agy 1.5.21）**：会话在 `conversations/*.db`（SQLite，步骤是没有字段名的 protobuf），没有可靠的 token 字段，所以只统计任务和工时（§7.4 的退路）。任务来自 `history.jsonl`（`display`、`timestamp` 毫秒、`workspace`、`conversationId`）和会话库的修改时间。状态栏在 `settings.json` 的 `statusLine`（有 `stack_with_default`），额度是按模型分的 bucket，但字段名没能从程序里确认：中转把 agy 给的整份 JSON 存下，解析时宽松地找带模型名和已用/剩余比例的对象。等接入后看到真实的 JSON 再收紧。
- **Claude 订阅**：除了邮箱，还从 `~/.claude.json` 的 `oauthAccount` 读了限额档位（`userRateLimitTier` 等）来认 Pro / Max；不碰 token。
- **Codex 账号**：会话文件里没有账号，多设备合并按「订阅 + 设备」（规格 §12 的退路）。
- **价格表**：Claude 按官方价；OpenAI 的 gpt-5.3-codex / gpt-5.2 / gpt-5.5 来自定价页片段，发版前再核一次；Gemini 暂不需要（agy 没有 token）。
- **状态栏中转的目录**：所有平台都用 `~/.config/rapp/statusline/`（规格写 Windows 用 `%APPDATA%`；Windows 系统服务模式本来就暂不支持，先统一）。
