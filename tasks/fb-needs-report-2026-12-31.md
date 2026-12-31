# fb-needs 报告：「需要你」里有时候没有 agy 在等的事（东家 12-31 口述问题 1）

分支 `fix/needs-agy`（worktree `/Users/bruce/git/rapp/.claude/worktrees/needs-agy`），5 个提交，最后一个 `f60c88895`。**没有合进 main**，没有推送，没有发版。

一句话结论：rApp 自己有三处会把 agy「在等你」弄丢，都用照 agy 1.6.6 格式造的样本证明了，已修。还有一种是 agy 自己就不报 blocked：子 agent 在等批准时，主会话报的是 working。这一种改用 agy 状态行里的 `tool_confirmation_pending` 补上。东家机器上的现场这次拿不到，所以「东家碰到的那几次是哪一种」还没对上。诊断已经加上，下次再出现会留下原因。

## 1. 实例

- **找到一个实例（13 天，状态不变）**：本机终端 `term:pty:1797521170T00`。前台是 agy，交给 Host 接管。rApp 记的状态从 **12-18 08:13 起一直是 working**（seq 6）。它的状态行记录 `~/.config/rapp/statusline/term/1797521170T00.json` 今天 09:36 还在更新，所以这个 agy 是活着的，一直在刷状态行，可 13 天里没有一条 7501 报告被 rApp 收下。
  - 依据：沙箱里跑的只读 `rapp term ls --json`（ps.since=1797552793，seq=6），和状态行记录文件的 `at`（只读了 prog 和 at）。
  - 是 agy 不报了，还是报了被 rApp 扔了，现在分不出来：那个 holder 是 12-17 起的旧版，没有新诊断。下面第 2 节的 L1、L3 都能造成这个样子。
  - 它屏幕上有没有确认框，没看到（要读别的终端的屏幕，见第 9 节第 1 条）。
- 另外两个 agy 终端是正常的：`1797519926T00` 今天 07:40 报 done，`1797949173T00` 12-27 报 idle。
- **没拿到的**：东家最近几天的提醒日志、终端时间线、agy 自己的记录，这次转不出去（森·太一 12-31）。命令都写好了，见第 9 节。

## 2. 一路上哪里会丢（agy → 状态行 / 7501 → holder → 服务 → hub → 电脑列表 → 手机列表）

| # | 在哪一段 | 什么条件下丢 | 依据 | 现在 |
|---|---|---|---|---|
| L1 | holder 解析 7501（`rust/term/src/pty/ps.rs` `parse`、`decode_text`） | `msg` 或 `title` 里有控制字符（换行、Tab），解出来超过 2048 / 192 字节，不是标准 base64，不是 UTF-8：**整条报告扔掉，状态也不要了**。agy 把要确认的整条命令放在 msg 里（多行命令、heredoc 很常见），1.6.1 起每条报告都带会话标题 | 测试 `agy_asks_about_a_command_of_two_lines`、`agy_asks_about_a_long_command`、`agy_asks_in_a_conversation_with_a_long_title`，修之前都红（`fb-needs/red-ps.txt`） | **修了**：只丢这一项，状态照收 |
| L2 | holder 扫描器（`Scanner`） | 一条 7501 报告超过 4096 字节（msg 编码后约 3000 字节以上），**连扫都不扫**，状态丢 | 同上，4000 字符命令那一例 | **修了**：上限提到 16 KiB；再长整条丢，记原因 `too_long` |
| L3 | holder 状态机（`Tracker::feed`） | 输出里**任何一个** OSC 133;A（别的 shell 集成、程序自己输出里带的）都把 blocked 清掉 | 测试 `a_prompt_mark_of_someone_else_leaves_a_question_alone`，修之前红 | **修了**：只有 rApp 钩子自己的标记（`133;A;rapp=1`）清 blocked，别的只清 idle、working |
| L4 | agy 本身 | 子 agent、`/swarm`、`run_workflow` 的批准排着时，主会话 7501 报 working（agy 1.5.10 的更新记录：等后台子 agent 时一直报 working）；状态行数据里 `tool_confirmation_pending` 是 true（1.5.28） | agy 1.6.6 二进制里带的更新记录；rApp 全仓库没人读这个字段（`rg -c tool_confirmation_pending` 修之前是 0）；测试 `the_terminal_record_says_when_agy_waits_for_an_approval` 修之前红（`fb-needs/red-statusline.txt`） | **修了**：见第 4 节第 2 条 |
| L5 | holder 状态机 | shell 连着 2 次探测都在前台（A2 规则）、rApp 自己的提示符标记、程序自己发 clear：清掉 blocked | `st.rs`、`holder.rs` `drop_stale` | 对的，不改；**加了诊断**（`shell_back`、`prompt`、`clear`） |
| L6 | holder → 服务 → hub | 列表按变化推，blocked 时 key 里带 seq（`rust/service/src/outbox/diff.rs`），不按采样，长时间的 blocked 不会漏 | 读代码 | 没问题 |
| L7 | 电脑列表（`gui/lib/ui/main_state.dart` `_allNeeds`） | 只认 `ps.state == 'blocked'`；终端死了；设备折叠了，连「已忽略」都不出（SF-261212-11） | 读代码 | 按设计，不改 |
| L8 | 电脑列表 | 是 Host 开的小弟，blocked 又没有 permission / question / auth 这几种 kind（也没读到屏幕上的框）：给 Host，不给东家（`isAskLike`） | `gui/lib/ui/crew.dart` | 按设计，不改。agy 哪几种等待不带 kind，没量过（第 9 节第 2 条） |
| L9 | 电脑列表 | 东家点过这个终端的「这类以后不提醒」：以后它的所有提问都进折起来的「已忽略」 | `NeedItem.key` 是 `term\n设备\n终端`，`needsQuiet.muted(key)` | 按设计。东家的提醒日志能查有没有点过（第 9 节第 1 条） |
| L10 | 电脑列表 | 设备掉线：它最后一份列表里的不算提问；中心服务有的照样出，带灰字 | `_serviceNeeds` | 按设计 |
| L11 | 手机列表 | 和电脑用同一份 `needs`（`gui/lib/phone/home_model.dart`），没有另外的过滤 | 读代码 | 没问题 |

以前的测试为什么没抓到：
- `rust/term/testdata/ps/` 里有 claude、codex、opencode、gemini 的录制，**没有 agy 的**，没人用 agy 的格式（带标题、msg 是整条命令）喂过解析器。
- `parse_drops_whole` 是从 gascity 抄来的，把「msg 不合格就整条丢」当成了对的。
- `tracker_prompt_drops_blocked` 用的正好是别人的 133;A，断言它清掉 blocked。
- 状态行只拿来读型号和额度，没人看 agy 状态行数据里的别的字段。

## 3. agy 会停下来等人的情形

agy 那一栏的依据，是本机 agy 1.6.6 二进制里带的更新记录，和 `gate/prompt.rs`、`gated.rs` 里 2026-11-27 量过的消息。标「没量过」的，要第 9 节第 3 条的录制才能定。

| 情形 | agy 报不报、报什么 | rApp 收到以后 | 进不进「需要你」、写什么 |
|---|---|---|---|
| 跑命令、读文件、写文件要确认 | `blocked`，kind=permission，msg `Approve Bash: …`、`Approve ReadFile: Read: …`、`Approve Edit: Write|Edit: …` | 认得出是哪一类（`prompt.rs`），给「允许」(1) 和「拒绝」(Esc；改文件是 2) | 进；「<终端> 在 <设备> 等你确认 · <命令>」。**修之前**：命令带换行、超过 2048 字节、标题太长，就一直是 working，不进 |
| 同上，但说明文字不能留（多行、太长） | 同上 | **修之后**：状态照收，msg 不要 | 进；「等你确认」，只有「去看看」，不给远端答复按钮（没字说它问的是什么）。测试 `agy waiting with no words to show is go-look only` |
| 信任这个目录 | blocked，msg `Trust this folder?` | trust-dir，允许是 Enter | 进 |
| 子 agent、/swarm、workflow 的批准 | 主会话报 **working**；状态行 `tool_confirmation_pending: true`（1.5.28 起） | **修之前**：working，不进。**修之后**：状态行记录说在等、又比最后一条 7501 新，就当 blocked:permission | 进；「等你确认」，只能去看（不知道屏幕上是哪个框，不替它按键） |
| 计划等确认 | 二进制里有 `Approve plan`；kind 没量过 | kind 是 permission：进，没有按钮（agy 的计划卡没做） | 带 kind 就进。不带 kind、又是 Host 的小弟：给 Host（L8） |
| 向人提问（ask_question） | 有这个工具；7501 的 kind 没量过（多半是 question） | 同上 | 带 kind 就进，没有答案按钮（agy 的选项没做） |
| 要登录（Sign in required） | 1.6.5：启动时真要登录就报 blocked，msg `Sign in required`；kind 没量过 | blocked | 进；kind 是 auth 写「等你登录」 |
| MCP 的 OAuth 登录 | 1.6.3 起报 blocked | blocked | 进 |
| 额度用完 | 7501 怎么报没量过；状态行里有额度 | 额度走「AI 用量」（`aiQuotaNeeds`） | 额度低时，「需要你」里有一条额度的提醒（不在终端那一行） |
| 出错停住 | 1.6.5：没恢复的错误报 `error` | error | **不进**（只有 blocked 进），卡片上有灯。东家没提到这一种，不改 |
| 一轮做完，等下一句 | `done`（带回复的第一行） | done | 不进，按设计是「未读」 |
| 后台任务、定时器在跑 | working | working | 不进，对的 |

## 4. 改了什么

1. **一部分不合格不再扔掉整条报告**（`e513933b1`，`rust/term/src/pty/ps.rs`）
   - `parse_why`：msg、title 不合格只丢这一项，并说丢了哪项；整条丢的，说为什么（`no_state`、`state`、`key`、`id`、`app`）。`parse` 照旧给别处用。
   - 7501 报告的上限 `MAX_REPORT` = 16 KiB；别的 OSC 还是 4096。超了发 `Event::Overlong`，记 `too_long`。
   - 不是 rApp 自己的 133;A 只清 idle、working（`Records::drop_unasked`）。
2. **agy 状态行说「有批准在等」时也算在等你**（`587259eb3`）
   - `rust/cli/src/statusline.rs`：agy 的数据里 `tool_confirmation_pending == true`，这个终端的记录就写 `"asks": true`。
   - `rust/term/src/pty/ai.rs` `Watch::asks`：记录是这一次 agy 的、又说在等，就给出它的时间。
   - `Tracker::statusline_asks`：比 agy 最后一条 7501 报告**晚**（同一秒不算），就加一条 blocked:permission。这一条没有说明文字，也不带程序名，所以 `allow_keys` 不会替它按键，界面上也只有「去看看」。agy 一来新报告，这一条就去掉，以 agy 为准。
   - `holder.rs` `follow_asks`：每秒的前台检查里看一次。只在 macOS、Linux 上；Windows 那一路本来就不读状态行记录。
3. **诊断：只记原因和状态，不记内容**
   - 报告被扔、被扔一部分（`msg`、`title`），提问被 rApp 的提示符标记、shell 回到前台、程序的 clear 结束：
     - 终端的时间线加一行 `{"t":"ps_lost","at":…,"why":…,"state":…,"prog":…}`。连着一样的只写一次。`rapp term show <终端>` 显示成 `ps_lost <why> <state> <prog>`。
     - 状态里带最近 8 条和总数：`rapp term ls --json` 的 `ps_lost`。
   - zsh-3 用的 `fb-needs/evidence.py` 和 `terms.py` 已经会把这两处打出来。

### 定下的取舍（原来要问东家的，按证据自己定了）

- **msg 不合格时，是不留还是截一段？** 定了：不留。截一段，人看到的是「ls…」，按「允许」放过去的却是后面还有一行的整条命令；GUI 的风险检查也看不到被截掉的那部分。依据：`gui/lib/phone/reply_model.dart` 的 `_risk` 只看能看见的那部分。
- **别人的 133;A 还清不清 blocked？** 定了：不清。代价是在 ssh 里，远端程序等你的时候被强杀，又没发 clear，这个「在等你」会多挂一会儿。东家的毛病是「没提醒、忘了」，多挂一会儿比漏掉好。本机 shell 的情况有 A2 规则兜着（shell 连着 2 次在前台就清）。
- **只修漏洞够不够，要不要做「状态规则兜底识别」（读屏猜状态）？** 定了：这次不做。
  1. 找到的丢失点，三处是 rApp 自己处理 agy 的协议输出出错，一处是 agy 状态行里本来就有、rApp 没读。都不用读屏就修了。
  2. 12-08 东家定过 U4：终端里只认协议，读屏只补「问了什么」（OSC 7501 规格 §4.1）。这次没有反过来的证据。
  3. agy 更新很快（一个月从 1.4 到 1.6.6），屏幕规则会跟着坏。
  4. 改变主意的条件：诊断显示 agy 真的在等，却一条 7501 都没报，状态行也没说。到时候先找 agy 自己有没有别的结构化数据（比如 Agent View 的 `--needs-you`），最后才考虑读屏。

## 5. 测试

先写会失败的测试，看它红，再改，看它绿。红的输出存在 `/Users/bruce/rapp/agent/250068177/crew/fb-needs/red-ps.txt` 和 `red-statusline.txt`。

- `rust/term/src/pty/ps.rs` 新加：`agy_asks_about_a_command_of_two_lines`、`agy_asks_about_a_long_command`、`agy_asks_in_a_conversation_with_a_long_title`、`a_prompt_mark_of_someone_else_leaves_a_question_alone`、`a_dropped_report_says_why_and_nothing_of_what_it_said`、`a_question_the_shell_coming_back_ends_says_so`、`what_was_lost_since_is_what_was_begun_since`、`agy_waits_for_a_subagent_s_approval_its_status_line_tells`、`parse_drops_a_message_or_title_it_cannot_keep_and_keeps_the_rest`、`a_report_over_max_report_is_dropped_and_said_so`（替掉 `over_4096_bytes_is_dropped`）。改了 `parse_drops_whole`（msg 那几例挪到新测试）和 `tracker_prompt_drops_blocked`（换成 rApp 自己的标记）。
- `rust/term/src/pty/record.rs`：`what_was_lost_is_a_line_of_its_own`。
- `rust/term/src/pty/ai.rs`：`the_watch_tells_when_agy_s_record_says_it_waits`。
- `rust/term/src/pty/holder.rs`：`agy_s_status_line_saying_an_approval_waits_is_a_question`。
- `rust/cli/src/statusline.rs`：`the_terminal_record_says_when_agy_waits_for_an_approval`。
- `gui/test/phone/reply_model_test.dart`：`agy waiting with no words to show is go-look only (fb-needs)`。界面没改，这条测试把「没说明文字就不给按钮」钉住。

## 6. 门禁（输出在 `fb-needs/gate-*.txt`）

| 项 | 结果 |
|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings`（Mac） | 通过 |
| 同上，`--target x86_64-pc-windows-gnu`，排除 rapp-relay、rapp-host-linux、rapp-client-gtk、rapp-hub-ffi（照 `check-windows.ps1`） | 通过。它抓到一处 `term/tests/win_local.rs` 少了新字段，已补。`x86_64-pc-windows-msvc` 这台缺 C 头文件（ring 要 `assert.h`），编不了，别的分支也是用 gnu |
| `cargo test -p rapp-cli` | 全过 |
| `cargo test -p rapp-term --lib` | 1045 过、2 败。main 上一样是这 2 条（1033 过、2 败）：`boot_time_is_in_the_past`（沙箱不让读开机时间）、`a_say_for_the_prompt_waits_until_the_shell_reads_keys`（要 pty） |
| `cargo test -p rapp-term --tests`（集成测试） | 沙箱里开不了 pty（`failed to openpty: Operation not permitted`，306 次）。失败数和 main 一样（29、4、12、65、28、162、31），见 `gate-term-tests.txt` 和 `gate-baseline-main.txt`。**要在 zsh-3 上跑**（第 9 节第 4 条） |
| `cargo test -p rapp-service --lib` | 1728 过、2 败，main 上也是这 2 条：`sips_reads_and_scales_a_bmp`、`this_device_has_a_process_table`（沙箱不让跑 sips、看不到进程表） |
| `flutter analyze` | No issues found |
| `flutter test test/phone/reply_model_test.dart test/needs_you_answer_test.dart` | 全过 |
| swift | 没改 Swift，没跑 |

**合并前要过 Windows 门禁**：改了只在 Windows 上编译的 `rust/term/tests/win_local.rs`，状态结构也是两边共用的。`Tracker` 的改动两边都走。

## 7. 同类：Claude Code、Codex、Gemini CLI、OpenCode、dsh-tui

依据是代码和 `rust/term/testdata/ps/` 里的录制。

| | 怎么报 | 权限确认 | 提问 | 别的等待 | L1/L2 会不会碰到 | L3 会不会碰到 | L4（自己不报）有没有 |
|---|---|---|---|---|---|---|---|
| Claude Code | 7501（录制 `claude-turns`、`claude-children`、`claude-error`） | blocked:permission `approve Bash: …`，给 1 / Esc | blocked:question `answer: … (A · B)`，给选项 | 计划 `approve plan`（有要点时给审阅）；信任目录；子 agent 用 `id=` 子记录，子记录 blocked 会顶上来 | 会：msg 带换行或太长也会被整条扔（录制里的都很短）。修法通用 | 会，修法通用 | 没发现：子 agent 的提问它自己报成子记录 |
| Codex | 7501（`codex-turns`），blocked:permission **不带 msg**（0.172.0） | 从屏幕读命令（`pty::ask::codex`），读到才给 y / Esc；读不到只能去看 | 没录到 | — | 不带 msg，碰不到 | 会，修法通用 | 没查到 |
| Gemini CLI | **不报 7501**，看窗口标题（0.74.1，`gemini-turns`） | 「Action Required」→ blocked:permission，从屏幕读框 | 提问也是「Action Required」，屏幕上读出是提问再改 | 退出时空标题 → 清 | 不走 7501，碰不到 | 不走提示符规则（标题只清自己的） | 标题只有那几种，别的等待认不出 |
| OpenCode | 7501（`opencode-turns`），msg 是固定的 `Permission needs input` / `Input needs response` | 从屏幕读框，给它自己的按钮 | 同左 | — | msg 固定且短，碰不到 | 会，修法通用 | 已知：同一目录开两个会串（7577 规格 §9 第 3 条，`tasks/todo.md` 里有） |
| dsh-tui | 7501 app=dsh，msg 固定 | 先当 permission，屏幕读到是提问才改成 question | 同左 | — | 碰不到 | 会，修法通用 | 没查到 |

结论：L1、L2、L3 的修法对所有报 7501 的程序都管用。L4 是 agy 特有的，只有 agy 的状态行有这个字段。Claude Code 的状态行没有，也不需要，它自己会报子记录。

## 8. 没解决的

- 东家碰到的那几次是哪一种，没对上（缺现场，第 9 节）。
- `1797521170T00` 的 13 天 working：原因没定。那个 holder 是旧版，要这个终端重开（或者 rapp-term 升级以后新开的终端）才有新诊断。
- agy 的「计划等确认」「ask_question」「要登录」报不报 kind、报哪个，没量过。这决定 L8：Host 的小弟里，它们给 Host 还是给东家。
- agy 的计划卡、提问的选项，rApp 都没做远端答复，只能去看。这次不做，没在单子上。
- L4 的补法要靠 rApp 的状态行。没接状态行的 agy（别的机器、东家拔掉了）没有这份数据。东家这台已经接了：有 `agy.orig.json`，3 个 agy 终端都有记录。
- Windows 不读状态行记录，L4 在 Windows 上没补。

## 9. 还差的现场（要谁做、跑什么、为什么）

都是只读。脚本在 `/Users/bruce/rapp/agent/250068177/crew/fb-needs/`，只打状态、时间、种类和标记词，不打屏幕原文和提问原文。命令全文在 `/Users/bruce/rapp/agent/250068177/crew/fb-needs-zsh3.md`。

1. **zsh-3，第 1 轮（几秒钟）**：`python3 …/evidence.py 5`（最近 5 天 agy 终端的时间线 + 「需要你」提醒日志里的 shown / gone / ignore + 服务日志的行数），`python3 …/terms.py`，`rapp term read term:pty:1797521170T00 --lines 40 --json` 只取标记词，`rapp term show term:pty:1797521170T00 --json` 只取状态，`ps` 看 agy 进程的起始时间，agy 目录的表结构和 `cli.log` 里跟 OSC 有关的行。
   为什么：对出「agy 在等、列表里没有」的那几次：时间线里 working 之后东家打了字、中间没有 blocked 的，就是候选；再对提醒日志，看那时有没有出现、是不是被「这类以后不提醒」收起来了（L9）。看那个 13 天的终端屏幕上是不是挂着确认框。
2. **zsh-3，第 2 轮（有人在 agy 里打字，约 5 分钟）**：在测试终端里用 `rec.py` 录一段 agy 1.6.6，照文件里的 7 步让它出确认框、提问、长命令、计划。每一步先别答，记下「需要你」里有没有，再跑 `osc7501.py rec.bin`。
   为什么：拿到 agy 真实的 7501 字节，定第 3 节「没量过」的几格；录下来的进 `testdata/ps/agy-turns` 当回归样本（进仓库前查有没有账号、邮箱）。
3. **zsh-3，装了这个分支的包以后（东家点头合并以后）**：哪次又觉得漏了，跑 `python3 …/terms.py | grep -A1 fg=agy`，再跑 `rapp term show <那个终端> | grep ps_lost`。
   为什么：看 rApp 有没有扔 agy 的报告、扔了哪一项。
4. **zsh-3，沙箱外的测试**：`cd /Users/bruce/git/rapp/.claude/worktrees/needs-agy/rust && CARGO_TARGET_DIR=$TMPDIR/needs-agy-target cargo test -p rapp-term --tests --no-fail-fast`，再加 `cargo test -p rapp-term --lib -- boot_time_is_in_the_past a_say_for_the_prompt_waits_until_the_shell_reads_keys` 和 `cargo test -p rapp-service --lib -- sips_reads_and_scales_a_bmp this_device_has_a_process_table`。
   为什么：这些要 pty、sips、进程表，沙箱里跑不了。
5. **Windows 机器**：`scripts/check-windows.ps1`。为什么：见第 6 节。

## 10. 真定不了的，留给东家（不挡别的）

1. **出错停住（agy 报 error）要不要也进「需要你」？**
   - A. 不进，维持现在：只有「在等你」才进，出错只在卡片上亮灯。
   - B. 进，写「出错停了」。
   - C. 只有 Host 的小弟出错才进。
   - 现在按 A，没改。东家只说了「等我处理」，没提出错。
2. **一轮做完（done）要不要进？**
   - A. 不进，维持现在的「未读」。
   - B. 进，但只算交给 Host 接管的终端。
   - C. 进，所有 AI 终端都算。
   - 现在按 A。「消息不发过来就忘掉了」也可能是在说这一种，现场对上以后再定。

分支：`fix/needs-agy`。**没有合进 main。**
