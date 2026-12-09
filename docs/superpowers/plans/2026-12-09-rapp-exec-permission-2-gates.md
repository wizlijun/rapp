# 执行权限 第 ② 份：三道闸、放行卡片、send 的新选项和退出码、初审意见

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 规格 §4.4–§4.8：命令行经 `rapp term send`、`open` 让别的终端做事，先过闸；没放开的出放行卡片，人在手机或电脑上答；权限确认框改用 `--allow-once`、`--deny`；Host 能附初审意见；每一次进审计。

**Architecture:** 三道闸都在 rapp-term 的 serve 里（`rust/term/src/serve/gate.rs`），和「目标终端这一刻的样子」在同一把锁里看。放行卡片是 serve 内存里的一项，挂在目标终端上：这个终端的各种行（列表、watch、`told`、`named`）里，`ps` 换成一个 `app` 为 `rapp`、`state` 为 `blocked` 的提问，`ps.ask` 里是命令原文和卡片的其他内容。人答卡片走现有的 `reply_term` → serve 的 `reply`，用 2 个假键 `Rapp-Allow-Once`、`Rapp-Deny`（和 OpenCode 的 `Opencode-Allow-Once` 同一个办法），serve 拦下，一个字节都不进终端。命令行等结果最多 `--hold` 秒，没等到退出码 7，再运行同样的命令接上同一张卡片。

**Tech Stack:** Rust（rapp-term、rapp-service、rapp-cli、rapp-net）、Flutter（手机卡片、电脑的答复区）。

**Spec:** `docs/superpowers/specs/2026-12-09-rapp-exec-permission-design.md`；第 ① 份的计划 `2026-12-09-rapp-exec-permission-1-rules.md`（判定 `rapp_term::gate`、`rapp_net::{trust,audit}` 已在 main）。

## Global Constraints

- 闸只拦命令行来的：serve 的 `say`、`open_cmd`。app 和手机来的 `reply` 不过闸（人）；Host 组件自己的 `reply`（启动命令）也不过。
- 别的设备来的（带 `far`）在目标这台过闸，用这台的放行记录和审计；发起的不是本机终端，一律当作没放开。
- 已放开只对本机 Host Agent 终端生效：发起的终端编号等于 serve 里记着的 Host 标记（`MarkHost`）。
- 退出码：6 = 人没放行或只有人能做；7 = 还在等人。`--hold` 默认 100 秒，最大 600。卡片 60 分钟过期；结果留 10 分钟、只给 1 次。
- 命令原文、确认框原文只进 `local/audit/`，不进服务日志、`term-log`。
- 共用的 Mac：`cargo` `nice -n 19`、`CARGO_BUILD_JOBS=2`；`flutter test` 只跑改到的文件。

## 实现时定的

1. **卡片的 `ps`**：`state=blocked`、`kind=permission`、`app=rapp`、`msg`=「<发起的终端名> 要在 <目标终端名> 里运行」、`since`=出卡片的时刻、`seq`=目标终端当时的 `seq`+1。`ps.ask`：`kind=command`、`text`=命令原文、`whole=true`、`buttons=["允许这一次","拒绝"]`，再加 `rapp` 一项：`cwd`、`kinds`、`never`（类名和中文）、`by`（发起的终端名）、`notes`。`Ask` 加一个可选字段，旧版本照常读。
2. **答卡片的假键**：`Rapp-Allow-Once`、`Rapp-Deny`；拒绝时 `reply` 的 `text` 是人写的那句话。卡片在时，对这个终端别的 `reply` 一律拒（`asking`），什么都不送。
3. **各程序答权限确认框的键**（规格 §11 要实测的）：Claude Code 允许这一次是 `1`、拒绝是 `Esc`，和手机现在用的一样（`gui/lib/phone/reply_table.dart`，0.15.x 起实机用着）；OpenCode 用 serve 已有的 `Opencode-Allow-Once`、`Opencode-Reject`；Codex 和别的没测过：`--allow-once` 退出码 6，`--deny` 送 `Esc`。实测记录写进 `docs/superpowers/measurements/2026-12-09-rapp-exec-permission-keys.md`。
4. **`trust-dir`**：实测 Claude Code 2.1.340 启动时的「信任这个目录吗」会不会上报成 `blocked`，结果写进同一份实测记录。不上报就照规格「范围和缺口」那一条，`trust-dir` 这一类没有确认框能命中。
5. **初审意见**挂在目标终端这一行上（`notes: [{"by": 名字, "text": 意见}]`，和当时的 `seq` 一起记，`seq` 变了就清掉），harness 自己的确认框和 rapp 的卡片都显示。
6. **接着等的认法**：同一个发起的终端、同一个目标、同一段文字（`open` 是同样的 `name`、`cwd`、`argv`）。
7. **作废的查法**：serve 每秒看一次有卡片的终端：状态号变了、有人打了字（`input` 变了）、终端没了、发起的终端没了，都作废。

## Review Focus

1. **人答之前终端被动过**：卡片在时有人在那个 shell 里打了一个字，人随后点「允许」：什么都不送，命令行拿到 6。→ Task 2 `typing_voids_the_card`。
2. **同一个终端两张卡片**：一张在等时另一条 `send` 来了：报 `asking`，不出第二张。→ Task 2 `one_card_a_terminal`。
3. **人点允许时状态号已经不是卡片的**：`reply` 带的 `seq` 不是卡片的，或者卡片刚作废：不送，回 `changed`。→ Task 2 `a_stale_answer_sends_nothing`。
4. **结果只给 1 次**：等到 7 之后人允许了，命令行再运行 2 次：第 1 次 0，第 2 次当作新的一条（出新卡片）。→ Task 2 `a_result_is_given_once`。
5. **对 rapp 卡片 `--answer`**：任何终端，包括 Host、包括开它的终端：6，卡片还在。→ Task 3 `nobody_answers_a_card_from_a_terminal`。

---

### Task 1: 卡片、意见、审计的骨架（rapp-term）

**Files:** Create `rust/term/src/serve/gate.rs`；Modify `rust/term/src/serve.rs`（`Worker` 加 `gate: gate::Gate`，各种行套上卡片和意见）、`rust/term/src/pty/ask.rs`（`Ask.rapp: Option<RappCard>`）、`rust/term/src/list.rs`（`TermRow.notes`）。

**Interfaces:**
- `pub struct Card { id: u64, target: String, caller: Option<Caller>, caller_name: String, text: String, enter: bool, keys: Vec<String>, cwd: Option<String>, verdict: Verdict, seq: u64, input: u64, since: u64, result: Option<Outcome> }`
- `pub enum Outcome { Allowed, Denied(Option<String>), Void, Expired }`
- `Gate::card_ps(&self, target: &str) -> Option<Ps>`；`Gate::notes(&self, target: &str, seq: u64) -> Vec<Note>`
- `fn audit_root(config: &Path) -> Option<PathBuf>`（`local/term.json` 往上 2 层），`Gate::audit(&self, line: Line)`：写不了只记日志事件 `audit_failed`。
- [ ] 测试 `a_card_shows_as_a_question_of_rapp`：有卡片的目标，`list`、`told`、`named` 里 `ps.app=rapp`、`state=blocked`、`ask.text` 是原文；别的终端不变；卡片没了恢复原样。
- [ ] 实现，测试通过，提交 `feat(term): 放行卡片挂在目标终端上`

### Task 2: 闸一，往终端里送（rapp-term）

**Files:** Modify `rust/term/src/serve/commands.rs`（`say` 先过 `gate::check_send`）、`gate.rs`、`serve.rs`（`Req::Reply` 先问卡片）。

**Interfaces:**
- `Text` 加 `hold: Option<u64>`、`note: Option<String>`、`allow_once: bool`、`deny: bool`。
- 回给命令的新错误：`denied`（带 `said`、`why`：`denied`|`void`|`expired`）→ 退出码 6；`waiting` → 7。
- [ ] 测试（`rust/term/tests/serve.rs`，用真的 `run` 和 `cat`、`sh`）：规格 §4.4 表里 7 种目标各 1 条（上报状态不是 `blocked` 直接送；`blocked` 报 `asking`；空提示符 + 回车出卡片；`--keys ctrl-c` 直接送、别的键出卡片；提示符上有字报 `typed`；不上报的程序出卡片；没钩子的 shell 出卡片）；`allow_reaches_the_terminal`、`deny_says_why`、`typing_voids_the_card`、`one_card_a_terminal`、`a_stale_answer_sends_nothing`、`a_result_is_given_once`、`hold_then_attach`、`only_the_host_gets_what_is_open`（写一份 `trust.json`，Host 标记对上时直接送、对不上出卡片）、`never_is_asked_even_when_open`；每条各有 1 行审计。
- [ ] 实现，测试通过，提交 `feat(term): 闸一：命令行往 shell 里送命令先过放行`

### Task 3: 闸二，答复确认框；初审意见（rapp-term）

- 规格 §4.5、§4.8：`question` 不变；`auth` 和 rapp 卡片 6；权限确认框带文字 6；`--allow-once` 4 个条件（本机 Host、读得出、全部已放开、知道键）；`--deny` 自己开的就行；只带 `--note` 不送任何东西，附到那一行；`--note` 和 `--allow-once`/`--deny` 一起只进审计。
- [ ] 测试：4 个条件各缺 1 条；`deny_always_works_for_ones_own`；`nobody_answers_a_card_from_a_terminal`；`a_note_shows_on_the_row_until_the_question_goes`；人经 `reply` 答权限确认框记 `answered`。
- [ ] 实现，测试通过，提交 `feat(term): 闸二：权限确认框只认 --allow-once、--deny；初审意见`

### Task 4: 闸三，开终端（rapp-term）

- 规格 §4.6：带命令的 `open` 开出 shell、等到第一个提示符，再把命令当一次闸一；放开了就送，没放开就在新终端上出卡片；拒绝、作废、过期就结束新终端，6；等着就 7，再运行同样的 `open` 接上，不开第二个。
- [ ] 测试：`open_with_a_command_asks_first`、`a_denied_open_ends_the_terminal`、`open_again_attaches`、`claude_with_skip_permissions_is_never`。
- [ ] 实现，测试通过，提交 `feat(term): 闸三：带命令开终端也先过放行`

### Task 5: 服务和命令行（rapp-service、rapp-cli）

- `term_send` 多带 `allow_once`、`deny`、`note`、`hold`；`term_open_cmd` 多带 `hold`；等的时间是 `hold` 加 20 秒；`far` 同样转。`KNOWN` 加 `denied`、`waiting`、`only_person`。
- `rapp term send` 加 `--allow-once`、`--deny`、`--note`、`--hold`；`rapp term open` 加 `--hold`。退出码 6、7 和规格 §4.4 的输出；`--json` 里带 `said`、`why`。用法说明照改。
- [ ] 测试：解析；`rust/cli/tests/term.rs` 里 6、7 的输出和退出码；服务转发带上新字段。
- [ ] 实现，测试通过，提交 `feat: rapp term send 的 --allow-once、--deny、--note、--hold 和退出码 6、7`

### Task 6: 手机和电脑上的卡片（gui）

- `app=rapp` 的提问：按钮「允许这一次」「拒绝」，键是 `Rapp-Allow-Once`、`Rapp-Deny`；「拒绝」旁可以写一句话，随 `reply` 的 `text` 送；卡片上列出命令原文（完整）、目录、种类（永远要问的写「永远要问：追不回的删改」）、「<名字> 说：…」、各条「<名字> 的意见：…」；看得出是 rapp 的，不是程序自己的确认框。
- harness 自己的确认框，有意见时也列出「<名字> 的意见：…」。
- [ ] 测试：`reply_model_test` 里 rapp 卡片的按钮和键；卡片 widget 测试里各行文字；拒绝带话时 `replyTerm` 收到 `text`。
- [ ] 实现，`flutter analyze`，测试通过，提交 `feat(gui): rapp 的放行卡片和初审意见`

### Task 7: 文档、实测记录、合并

- 命令规格 §4.2 退出码表加 6、7；`send` 的新选项；答复权限确认框的新写法。Host 规格 D1 那一行注明由执行权限规格接管。`tasks/todo.md` 加第 ② 份的实机检查（规格 §9 第 1–12、14、16、19 条）。实测记录。
- [ ] 全量：`cargo test -p rapp-term -p rapp-service -p rapp-cli --no-fail-fast`、testkit 里 `term_cmds`、`term_cmds_far`、`reply_term`、`host_component`；clippy；`flutter analyze` + 改过的测试。
- [ ] 合并到本机 main，删 worktree 和分支。
