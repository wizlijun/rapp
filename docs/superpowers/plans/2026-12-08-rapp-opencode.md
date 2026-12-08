# rapp 适配 OpenCode CLI 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 rapp 里用 OpenCode v2 的全屏界面，和用 Claude Code、Codex、agy 没有落差。

**Architecture:** 只读屏和 OSC 7501，不碰 OpenCode 的文件和服务接口。先在本机探查（P0），实测值落进记录文档和样本；P1–P4 只用实测过的值，各自单独合并。

**Tech Stack:** Rust（`rust/term`）、Dart/Flutter（`gui/`）、Python 3 标准库 + tmux（探查脚本）。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-opencode-design.md`

## Global Constraints

- 只适配 OpenCode v2 的全屏界面；不做 v1，不给 `opencode mini` 做卡片和状态。
- 不读 `opencode.db`、配置、日志；不接它的本地服务接口和 ACP；不写它的配置、不装插件。
- 不做自动回应。认不出来就不给按钮。
- 不升协议号；新字段都可缺省。
- 另外三家的全部现有测试不改一行照样过。
- 改到 `host-core` 对照表引用的文件，同一个提交里看 `host-core` 要不要跟。
- 分支 `feat/opencode`，worktree `.worktrees/opencode`；不改版本号、不推送、不发版。
- 这台 Mac 多个 session 共用：长测试 `nice -n 19`，最多 1–2 路。

## 关卡

**P0 的结果和规格对不上时：先改规格、找用户确认，再做 P1 以后的。** P1–P4 的任务在 Task 4 里按实测值写细，之前不开工。

---

## P0 探查

探查一律用隔离的目录（`XDG_CONFIG_HOME`、`XDG_DATA_HOME`、`XDG_STATE_HOME`、`XDG_CACHE_HOME` 都指到临时目录），不动用户自己的 OpenCode。模型用不用登录的免费模型。工作目录只放玩具文件。

### Task 1: 探查工具

**Files:**
- Create: `probes/opencode-p0/probe.py`（从 `probe/phone-v1a-2` 的同名脚本改：根目录、尺寸可配、隔离目录）
- Create: `probes/opencode-p0/rec.py`（pty 录制：原样转发，另存程序的每次输出和每次的字节数）

- [x] 起一个 `rapp-term run -- opencode`，`probe.py screen` 看得到首屏，`probe.py ps` 看得到 `fg`
- [x] `rec.py` 录一段，`.reads` 的总和等于 `.bin` 的长度

### Task 2: 量十件事（规格 §6 P0）

**Files:**
- Create: `docs/superpowers/measurements/2026-12-08-rapp-opencode-p0.md`

每一件写清：做法、次数、屏幕原文、结论、没验过的。

- [x] 1 状态：一轮普通对话、一轮放行、一轮提问、一轮子 agent、一轮出错，各自的 7501 原文
- [x] 2 退出：在 shell 里起 OpenCode，干净退出和被杀各一次，看 `ps` 和 `fg`
- [x] 3 前台程序名：`status` 里的 `fg`，默认方式和 `--standalone` 各一次
- [x] 4 确认框：命令、改文件各看一次屏；允许一次、拒绝、Esc 各重复 5 次，用文件在不在判断成败；「总是允许」1 次
- [x] 5 提问框：单选、多选、一次几个问题
- [x] 6 窄屏：40、50、60、120 列的首屏、回答完、确认框（回答中没单独录）
- [x] 7 命令：逐个试压缩、用量、搜历史，复核 `/new`、`/models`、`/sessions`、⇧Tab
- [x] 8 恢复：有历史、没有历史、带目录三种 `--continue`；从 `--help` 抄带值的选项
- [x] 9 发送：多行括号粘贴加回车，5 次
- [x] 10 Host：`start` 设成 `["opencode"]`，用私有的数据目录走一遍巡检和提醒（只走了组件发的请求，没跑组件本身，见记录）

### Task 3: 样本

**Files:**
- Create: `rust/term/testdata/ps/opencode-turns.bin`、`opencode-turns.reads`
- Modify: `rust/term/testdata/ps/README.md`（写明这一份是自己录的）
- Create: `gui/test/term/opencode_samples/opencode-*.json`

- [x] 状态样本含：启动、干活、等放行、干活、做完、退出
- [x] 屏幕样本含：120 列和窄屏的回答、确认框、提问框
- [x] 搜一遍样本，没有邮箱、家目录、UUID、密钥

### Task 4: 对照规格，写细 P1–P4

- [x] 逐条对照规格 §5、§6、§7，对不上的改规格，并在规格里标明「P0 改」
- [x] 找用户确认改过的规格（2026-12-08，三件都确认了）
- [x] 按确认后的规格把 P1–P4 写成带测试和签名的任务（含 Review Focus），补进本文

---

## Review Focus

- 鼠标移过「总是允许」后从手机点「允许」→ 什么都不按，手机写没成功。（Task 7）
- 两个放行请求接连出现，OpenCode 不重新上报 → 第二个是新的 `seq`，卡片换成第二条命令。（Task 7）
- 命令自己的文字里画了一个假的确认框或按钮行 → 仍按真框的内容显示。（Task 6）
- 手机打开会话让窗口变窄，框里的字重新折行 → 还是同一次提问，不重复提醒。（Task 7）
- Claude Code、Codex 的屏幕里出现 `┃` 或 `╹▀▀` → 重排结果和现在一样。（Task 9）

---

## P1 状态、恢复、命令条

### Task 5: 回放测试、恢复、命令条

**Files:** Modify `rust/term/src/pty/ps.rs`（只加测试）、`rust/term/src/pty/resume.rs`、`gui/lib/embed/strip_cmds.dart`、`gui/test/embed/strip_cmds_test.dart`（OpenCode 的两行断言）

- [x] `ps.rs`：`recordings_split_as_recorded_match_whole` 的清单加 `opencode-turns`；探测次数断言 1；新测试 `golden_opencode_turns`：`trace` 是 `probe, idle, working, blocked:permission, working, idle, working, blocked:question, working, idle, -`（相邻相同的由 `trace` 自己合并，以录到的为准核对）；`blocked_msgs` 是 `permission|Permission needs input` 和 `question|Input needs response`
- [x] `resume.rs` 先写测试：
  - `opencode` → `opencode --continue`
  - `opencode ~/proj --auto` → `opencode ~/proj --auto --continue`
  - `opencode ~/proj -p 'fix it'`、`--prompt 'fix it'`、`--prompt=x` → `opencode ~/proj --continue`
  - `opencode --server http://h:1 ~/proj` → 原样加 `--continue`
  - 已有 `-c`、`--continue`、`-s id`、`--session=id` 的不动
  - `opencode run 'x'`、`opencode mini`、`opencode auth login`、`opencode serve --port 1` 不动
- [x] 实现：`struct Resume` 加 `positional: Positional`，`enum Positional { Prompt, Dir { subs: &'static [&'static str] } }`，和 `drop_options: &'static [&'static str]`（连值一起丢）。子命令清单抄 `--help`：`upgrade update uninstall acp api debug auth mcp plugin models stats mini run session service reload machine pair serve`
- [x] `builtinCmds`：`compact` 加 `'opencode': CmdText('/compact')`，`usage` 加 `'opencode': CmdText('/usage')`；`search` 不加
- [x] `cargo test -p rapp-term ps:: resume::`、`flutter test test/embed` 过；提交

## P2 手机回复卡

### Task 6: 认框（纯函数）

**Files:** Create `rust/term/src/pty/ask.rs`；Modify `rust/term/src/pty/mod.rs`

**Produces:**
```rust
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ask { pub kind: String /* command | edit | question */, pub text: String,
                 pub options: Vec<String> /* question only */, pub whole: bool }
pub struct Seen { pub ask: Ask, pub allow_focused: bool }
impl Ask { pub fn same(&self, o: &Ask) -> bool } // 去掉所有空白后比 kind、text、options
pub fn opencode(lines: &[String]) -> Option<Seen>   // 带 SGR 的屏幕行
```

规则：
- 框是屏幕最底下那段连续的、以 `┃` 开头的行。标题必须是这段里第一个非空行，所以命令自己的文字冒充不了。
- `△ Permission required`：从下往上第一个依次含 `Allow once`、`Always allow`、`Reject` 的行是按钮行。标题和按钮行之间是内容。
  - 第一行以 `$ ` 开头：`command`，`text` 是去掉 `$ ` 的各行；`whole` = 内容不到 6 行。
  - 第一行以 `→ Edit ` 开头：`edit`，`text` 是路径，`whole` = true。
  - 其他：None（没量过）。
- 焦点：三个按钮首字母处最后一个 SGR 序列，只有一个和另外两个不同时，它是焦点。
- `Questions`：选项行 `N. 字` 从 1 连号，最后一项必须是 `Type your own answer`（去掉），剩 2–4 项；提示里有 `submit`，没有 `⇆`、`toggle`，选项没有 `[ ]`、`[✓]`。否则 None。
- `text` 最多 2000 字符，超了截断并 `whole=false`。

- [x] 测试用 `gui/test/term/opencode_samples/`：permission-120/40 → `touch …`、whole、焦点在允许；permission-always → 焦点不在；permission-long → whole=false；edit → `note.txt`；question-120/40 → 三个选项；questions → None；answer-120/40 → None
- [x] 测试假框：内容里夹 `△ Permission required`、`$ ls`、`Allow once Always allow Reject` → `text` 仍以真命令开头
- [x] 实现；提交

### Task 7: 状态带上内容，「允许」核对后才按

**Files:** Modify `rust/term/src/pty/ps.rs`、`holder.rs`、`reply.rs`；三处测试里的 `Ps { … }` 字面量补 `ask: None`（断言不动）

**Produces:** `Ps.ask: Option<Ask>`（可缺省）；`Tracker::saw(&mut self, ask: Ask) -> bool`；`pub const ALLOW_ONCE: &str = "Opencode-Allow-Once"`

- `saw`：不在 `blocked` 或 `app` 不是 `opencode` → false。原来没有 → 填上，`seq` 不变。和原来 `same` → 不变。不同 → 换掉，`seq` 加一。读不出来时不调用，留着上一次的。
- `feed` 换快照时：同一次提问（`state` 没变、不是新提问）保留 `ask`，否则清掉。
- 输出泵：喂完仿真器、放开它的锁之后，`ps` 是 opencode 的 `blocked` 时读屏并 `saw`。同步更新没结束（`sync_pending`）不读；`tick_sync` 放出画面后由下一次输出补上（等待时有转圈，一直有输出）。
- `apply`：`keys == [ALLOW_ONCE]` 时必须有 `seq`，不能带 `text`、`enter`。过了原有的 `seq`、`typed` 检查后，在同样的锁里读屏：没有同步更新在等、读得出、和 `ps.ask` `same`、`whole`、`kind` 是 command 或 edit、焦点在允许 → 送 `\r`。否则 `{"error":"changed","seq":…,"state":…}`。锁的顺序 `ps` → `shell` → `emu`；先确认没有地方拿着 `emu` 去拿 `ps`。

- [x] 测试：焦点在允许 → 收到 `\r`；焦点在总是允许 → 拒、没有字节；屏幕换成另一条命令 → 拒；长命令 → 拒；没带 `seq` → 拒；`ALLOW_ONCE` 混在别的键里 → `unknown key`
- [x] 测试：`saw` 三种情形的 `seq`；只是折行不同 → `seq` 不变；回合结束后 `ask` 没了
- [x] `cargo test -p rapp-term` 过；提交

### Task 8: 手机卡片

**Files:** Modify `gui/lib/hub_client.dart`、`gui/lib/phone/reply_model.dart`、`gui/lib/phone/reply_card.dart`、`rust/service/src/outbox/diff.rs`；Test `gui/test/phone/reply_model_test.dart`、`reply_card_test.dart`、`gui/test/hub_client_test.dart`（或现有放 `termPs` 测试的文件）

- `class TermAsk { kind, text, options, whole }`，`TermPs.ask`。`termPs`：`app` 是 `opencode` 且 `blocked` 时，`msg` 换成 `ask.text`，没有 `ask` 就是 null（不显示那句固定的英文）。
- `replyOf`：OpenCode 走自己的一支，不进 `toolKeysOf`、`parseAsk`。command/edit → `approve`，`allow` 在 `whole` 时是 `['Opencode-Allow-Once']`，否则 null；`deny` 是 `['Esc']`；`risk` 对原文和把换行换成空格的各查一遍。question → `options`。没有 `ask` → none。
- `CardReply.note`：拒绝会连带的那句「拒绝会一起拒掉这个会话里其他等着的请求」；内容不全时前面加「命令太长，这里看不全，进去看了再允许」。
- 卡片：`allow` 是 null 时只画「拒绝」。`note` 画在按钮上面，`muted`。
- `diff.rs`：有 `ps.ask.text` 时用它当 `msg`（同样截到 `MSG_MAX`），中心服务的提醒才看得懂。

- [x] 上面每条一个测试；另外三家的测试不动；提交

## P3 手机阅读

### Task 9: 重排认识 OpenCode

**Files:** Modify `gui/lib/term/reflow.dart`；Create `gui/test/term/reflow_opencode_test.dart`

- 认法：屏幕最后 4 个非空行里，有一行是 `╹` 后面跟 6 个以上 `▀`。只有认出来才走下面的规则。
- 去掉屏幕第一行，如果它以 `+` 或 `+ New session` 结尾；去掉最底下那段 `┃` 和 `╹▀`，以及再往下的一行。
- 内容里连续的 `┃` 段：去掉 `┃`，首个非空行以转圈字符或 `# ` 开头的当工具，其余当「我说的」。
- `Build · …`（`^\S+ · .+ · [\d.]+m?s`）和 `+ 1 thought, 1 read` 当小字。

- [x] 测试 answer-120/40：第一块不含 `+` 标签行；没有 `╹`、没有 `ctrl+p`；结尾的小字以 `Build ·` 开头；表格是 raw
- [x] 测试：一段「我说的」`speaker` 是 me、没有 `┃`
- [x] 测试：`reflow_samples` 里每一份都不被认成 OpenCode；`reflow_test.dart` 一行不改照样过
- [x] 提交

## P4 Host、文档、文案

### Task 10: 文档和文案

**Files:** `README.md`、`README.zh-CN.md`（程序状态那段的版本要求加 OpenCode ≥ 2.4.5，只写实测过的版本）、`gui/lib/pages/cmds_page.dart` 底部提示、`integrations/AGENTS-plan-points.md` 标题、`docs/superpowers/specs/2026-12-07-rapp-host-component-design.md` 的 `start` 一行、`scripts/package-linux.sh`、`rust/term/testdata/ps/README.md`（已写）、`tasks/todo.md`（实机检查项）

- [x] 照仓库 `CLAUDE.md`「写给用户看的文字」写，每句对得上代码；网站没有列支持的工具，不改；提交

### Task 11: 收尾

- [x] 用分支编出的 `rapp-term` 重跑探查：允许 1 次成、鼠标移过后被拒、接连两个请求各批各的、长命令被拒
- [ ] `git merge main`，`nice -n 19` 跑 `cargo test --workspace --no-fail-fast`、clippy `-D warnings`、`flutter analyze`、`flutter test`
- [ ] 新开一个评审看整条分支，改完再合并到本机 `main`

## P5 按钮照屏幕来（规格 §6 P2「按钮照屏幕来」，用户 2026-12-08 确认）

### Task 12: 读按钮和范围（`rust/term/src/pty/ask.rs`）

- `Ask.buttons: Vec<String>`（空的不写），`Seen.focus: Option<usize>` 取代 `allow_focused`；新的 `kind: "scope"`，`text` 一行一条范围
- [x] 测试：两个、三个按钮；焦点在三处；范围 1、3 条完整，4、9 条不完整；40 列和 141 列

### Task 13: 按下去（`rust/term/src/pty/reply.rs`）

- 范围带着它的命令 `Ask.of`，同一问的起点 `Ps.asked`（评审后加，`ps.rs` 的 `Tracker::saw`、`unread`）
- 键名 `Opencode-Press:<按钮原文>`、`Opencode-Back`；`Opencode-Allow-Once` 等于按 `Allow once`；`Shared.next` 取代 `refusing`
- [x] 测试：焦点在别处先移再按；内容变了、有人打字、超时不按；「总是允许」在范围出来之前怎么都不按回车；范围不完整不按

### Task 14: 不重复提醒（`rust/service/src/outbox/diff.rs`、`main_state.dart` 按 `asked` 算）

- [x] 测试：命令 → 范围 → 同一条命令，没有新事件；范围之后换了命令，有

### Task 15: 手机卡片（`hub_client.dart`、`reply_model.dart`、`reply_card.dart`、`reflow.dart`）

- [x] 测试：按钮数量和顺序、不认识的按钮显示原文、范围卡、范围不全、旧电脑还是两个按钮；320 宽不溢出

### Task 16: 收尾

- [x] 真 OpenCode 重跑；README、实机检查项
- [ ] 评审；门禁；合并到本机 `main`
