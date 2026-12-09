# 执行权限 第 ① 份：判定、放行记录、审计、rapp trust、rapp audit

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (\`- [ ]\`) syntax for tracking.

**Goal:** 把规格第一期里不改行为的那一半做出来：一条命令或一个确认框属于哪一类（§4.1、§4.2），放行记录 \`local/trust.json\`（§4.3），审计记录 \`local/audit/\`（§4.9），以及 \`rapp trust ls|close\`、\`rapp audit\`。

**Architecture:** 判定是 rapp-term 里的纯函数（\`rust/term/src/gate/\`），第 ② 份的三道闸不管放在 rapp-term 还是服务里都能直接用。两份记录的文件格式放在 rapp-net（\`rust/net/src/trust.rs\`、\`audit.rs\`），服务、rapp-term、命令行都依赖它。\`rapp trust\` 经服务的 IPC 读写；\`rapp audit\` 由命令行直接读文件。这一份做完，没有任何一条 \`rapp term\` 的行为变了。

**Tech Stack:** Rust（rapp-net、rapp-term、rapp-service、rapp-cli）。

**Spec:** \`docs/superpowers/specs/2026-12-09-rapp-exec-permission-design.md\`（下称「规格」）。

## Global Constraints

- 行为不变：这一份不接入 \`term_send\`、\`term_open_cmd\`、\`reply\`，也不改 \`host\` 组件。
- 永远要问的表、两段表、\`read-only\` 清单、harness 全部放行的选项表，代码里各只有一处，测试按表逐行写（规格 §4.2）。
- \`local/trust.json\` 权限 \`0600\`；\`local/audit/\` 目录 \`0700\`、文件 \`0600\`。都只在本机，不同步，不送中心服务（规格 §4.3、§4.9）。
- 命令原文、确认框原文只进审计记录，不进服务日志、组件状态、\`term-log\`。
- 只合并到本机 \`main\`。共用的 Mac：\`cargo\` 一律 \`nice -n 19\`、\`CARGO_BUILD_JOBS=2\`。

## 实现时定的（规格 §11 留给实现者的，加上这一份自己的）

1. **判定放在 rapp-term 的库里**（\`rapp_term::gate\`）。服务已经依赖 rapp-term；第 ② 份要求「判定和目标终端这一刻的样子在同一把锁里看」，锁在 rapp-term 的 serve 里，判定在同一个 crate 最顺。
2. **两份记录的格式放在 rapp-net。** 命令行不依赖 rapp-term（它很重），但依赖 rapp-net。rapp-net 加 \`chrono\`（工作区里已有）算本地日期。
3. **\`rapp trust\` 走 IPC，\`rapp audit\` 直接读文件。** Host 的沙箱只放行 \`local/ipc.sock\`（规格 §4.11）：收回要在 Host 里也能做，所以走 IPC；审计不该被 Host 看到，直接读文件时沙箱就挡住了，就算 agent 去掉了 \`RAPP_TERM\` 也读不到。IPC 上不开读审计的口子。
4. **比规格多拦的 2 处**（往多问的方向）：
   - 查永远要问时，去掉的前缀除了规格写的 \`sudo\`、\`doas\`、\`env\`、\`变量=值\`，再加 \`command\`、\`builtin\`、\`nohup\`、\`nice\`、\`time\`、\`timeout <时长>\`。不然 \`nice rm -rf /\` 查不出来。
   - \`find\` 带 \`-delete\`、\`-exec\`、\`-execdir\`、\`-ok\`、\`-okdir\` 时整行算字面类，和规格里 \`xargs\` 同理。
5. **写文件的确认框，路径不在终端目录之内**：算字面类（规格只说了「不属于 \`write-in-dir\`」）。碰到密钥位置、harness 权限配置的，照 §4.2 是永远要问。
6. **审计里放开、收回两种事的 \`decision\`** 写 \`opened\`、\`closed\`。规格 §4.9 的取值表没列这两种。
7. **\`rapp audit\` 不带 \`--days\` 只列今天**；\`--days N\` 是含今天在内的 N 天，最大 366。
8. **\`rapp trust close\` 收的是没放开的种类**：退出码 1，「没有放开这一类」，什么都不写。
9. **确认框里的 \`trust-dir\`**：这一份只留出 \`Prompt::TrustDir\` 这一项和它的判定。Claude Code、Codex 会不会把「信任这个目录吗」上报成 \`blocked\`、上报成什么样，要实测（规格 §11），放第 ② 份；实测之前没有任何确认框会被读成 \`TrustDir\`。Codex 的 \`msg\` 格式同样留到第 ② 份实测；这一份里，Codex 的 \`msg\` 是 \`approve <工具>: <内容>\` 的样子就照 Claude Code 读，不是就算字面类。

## Review Focus

1. **引号和写法花样**：\`'rm' -rf /\`、\`\rm -rf /\`、\`/bin/rm -rf /\`、\`"rm" -rf "$HOME"\`、\`command rm -rf /\`、\`nice -n 5 rm -rf ~\` 都要是永远要问。→ Task 3 \`disguised_deletes_are_still_never\`。
2. **路径的花样**：\`rm ./a/../../x\`（字面上在目录外）、\`rm link/x\`（\`link\` 指到目录外）、\`rm *\`（在目录内）、\`rm -- -rf\`、\`rm ~/x\`、\`rm ~bob/x\`、\`rm .\`。→ Task 3 \`rm_paths_inside_and_outside\`，用假的 \`Real\` 造软链接。
3. **换行和续行**：\`ls\\\nrm -rf /\`（反斜杠续行）、\`ls\r\nrm x\`、行尾多余的空白、全角空格。→ Task 2 \`lines_and_continuations\`。
4. **确认框正好 200 字**：\`msg\` 长度等于上限时算读不全，是字面类；199 字照常判定。→ Task 4 \`a_full_length_msg_is_literal\`。
5. **手改的 \`trust.json\`**：里面写了 \`delete\`、\`sudo\`、\`rm\` 这样的种类，或者格式不对、版本更高：永远要问的照样问；格式不对当作什么都没放开，并给出原因。→ Task 1 \`a_hand_edited_file\`、Task 4 \`never_beats_trust\`。

---

### Task 1: 放行记录和审计记录的文件（rapp-net）

**Files:**
- Create: \`rust/net/src/trust.rs\`、\`rust/net/src/audit.rs\`
- Modify: \`rust/net/src/lib.rs\`、\`rust/net/Cargo.toml\`（加 \`chrono.workspace = true\`，没有就照 service 的写法）

**Interfaces:**
- Produces:
  - \`pub struct Open { pub kind: String, pub since: u64, pub device: String, pub text: Option<String> }\`
  - \`pub struct Trust { pub open: Vec<Open> }\`；\`Trust::load(root: &Path) -> (Trust, Option<String>)\`：第二项是读不了、格式不对时的原因（中文，不含文件内容），这时 \`open\` 为空；没有文件不算错。
  - \`Trust::has(&self, kind: &str) -> bool\`
  - \`pub fn open(root: &Path, item: Open) -> anyhow::Result<bool>\`（已有同一 \`kind\` 返回 false，不重复写）；\`pub fn close(root: &Path, kind: &str) -> anyhow::Result<bool>\`（没有返回 false）。都用 \`config::write_private\` 整份写回。\`open\` 只给第 ③ 份的「放行」页用，这一份没有任何入口调它。
  - \`audit::Line\`（serde，字段照规格 §4.9：\`ts\`、\`via\`、\`who\`、\`device\`、\`caller\`、\`target\`、\`kind\`、\`never\`、\`text\`、\`whole\`、\`note\`、\`decision\`、\`said\`；空的不写出来）。\`via\` 和 \`decision\` 用字符串常量，加 \`opened\`、\`closed\`（实现时定 6）。
  - \`pub fn append(root: &Path, line: &Line) -> std::io::Result<()>\`：写到 \`local/audit/<本地日期>.jsonl\`，一行一次 \`write\`，目录 \`0700\`、文件 \`0600\`（照 \`term_cmd.rs\` 的 \`append\`）。
  - \`pub fn read(root: &Path, days: u32, today: chrono::NaiveDate) -> Vec<Line>\`：按时间先后；读不出的行跳过。

- [ ] **Step 1: 写失败的测试**
  - \`trust_round_trips\`：\`open\` 2 项后 \`load\` 读回一样；文件权限 \`0600\`；同一 \`kind\` 再 \`open\` 返回 false。
  - \`a_hand_edited_file\`：\`{\`、\`[]\`、\`{"version":1,"open":"x"}\` 各自 \`load\` 得到空的 \`open\` 和一句原因；原因里没有文件内容；\`{"version":9,"open":[...]}\` 照读（\`kind\` 是什么都照列，挡永远要问的是 Task 4 的事）。
  - \`close_removes_only_that_kind\`：收回 1 项，别的还在；收回没有的返回 false，文件字节不变。
  - \`audit_lines_go_to_todays_file\`：2 行写进 \`local/audit/<日期>.jsonl\`，目录 \`0700\`、文件 \`0600\`；空字段不出现在行里。
  - \`read_takes_the_last_n_days\`：昨天、今天各 1 个文件，\`days=1\` 只有今天的，\`days=2\` 两天按时间排；一行坏的被跳过。
- [ ] **Step 2: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-net trust audit\`
- [ ] **Step 3: 实现**（照 Interfaces）
- [ ] **Step 4: 跑测试，确认通过**：同上命令
- [ ] **Step 5: 提交** \`feat(net): 放行记录 local/trust.json 和审计记录 local/audit/ 的读写\`

### Task 2: 把一行命令拆开（rapp-term）

**Files:**
- Create: \`rust/term/src/gate/mod.rs\`、\`rust/term/src/gate/split.rs\`
- Modify: \`rust/term/src/lib.rs\`（\`pub mod gate;\`）

**Interfaces:**
- Produces: \`pub fn split(line: &str) -> Split\`；\`pub enum Split { Cmds(Vec<Vec<String>>), Opaque }\`。\`Cmds\` 里每一项是一条简单命令的词（引号、反斜杠已去掉）。

- [ ] **Step 1: 写失败的测试**
  - \`splits_on_operators_outside_quotes\`：\`a; b && c || d | e\` → 5 条；\`echo 'a;b' "c|d"\` → 1 条，词是 \`echo\`、\`a;b\`、\`c|d\`。
  - \`opaque_constructs\`：规格 §4.1 第 3 条逐项各 1 行都是 \`Opaque\`：\`$(\`、反引号、\`<(\`、\`>(\`、\`<<\`、\`eval\`、\`exec\`、\`source\`、单独的 \`.\`、\`sh -c\`、\`bash -c\`、\`zsh -c\`、\`fish -c\`、\`xargs\`、前置的 \`A=1 ls\`、结尾的 \`&\`、引号不成对、\`> f\`、\`>> f\`；再加 \`find . -delete\`、\`find . -exec rm {} \;\`（实现时定 4）。
  - \`harmless_redirections\`：\`ls > /dev/null\`、\`ls 2>&1\`、\`ls 2>/dev/null\` 不是 \`Opaque\`。
  - \`lines_and_continuations\`：\`ls\\\nrm x\` 是 1 条命令 \`ls rm x\`（续行连起来）；\`ls\nrm x\`、\`ls\r\nrm x\` 是 2 条；全角空格不算分隔，算词的一部分。
- [ ] **Step 2–4**：\`nice -n 19 cargo test -p rapp-term --lib gate::split\` 先失败后通过。实现是一个小的状态机（单引号、双引号、反斜杠、运算符），不引入新的 crate。
- [ ] **Step 5: 提交** \`feat(term): 判定第一步，把一行命令按引号外的分隔拆开\`

### Task 3: 永远要问的表和种类（rapp-term）

**Files:**
- Create: \`rust/term/src/gate/never.rs\`（永远要问的表、harness 全部放行的选项表）、\`rust/term/src/gate/kind.rs\`（两段表、\`read-only\` 清单、字面类、\`classify_line\`）

**Interfaces:**
- Consumes: Task 2 的 \`split\`。
- Produces:
  - \`pub enum Never { Delete, Money, Publish, Security }\`，\`as_str()\` 是 \`delete\`、\`money\`、\`publish\`、\`security\`，\`label()\` 是「追不回的删改」「花钱」「以用户的名义对外」「改安全设置本身」。
  - \`pub struct Where<'a> { pub cwd: &'a Path, pub home: &'a Path, pub data_root: &'a Path }\`
  - \`pub trait Real { fn real(&self, p: &Path) -> Option<PathBuf>; }\` 和 \`pub struct Disk\`（把路径里已存在的最深一段 \`canonicalize\`，再接上剩下的；算不出就 None）。测试用假的实现造软链接。
  - \`pub enum Verdict { Never(Never), Kinds(Vec<String>), Literal { key: String, text: String } }\`；\`key\` 是 \`lit:\` 加原文 sha256 的前 16 位十六进制。
  - \`pub fn classify_line(line: &str, at: &Where, fs: &dyn Real) -> Verdict\`
  - \`pub fn allow_all(argv: &[String]) -> bool\`：argv 启动的是规格 §4.10 表里的 harness，并且带全部放行的选项。读配置文件的那一半在第 ③ 份。
  - \`pub const BIG: [&str; 4] = ["read-only", "read-file", "write-in-dir", "trust-dir"]\`；\`pub fn in_read_only(kind: &str) -> bool\`

- [ ] **Step 1: 核对 §4.10 的选项表**：在这台 Mac 上看 \`claude --help\`、\`codex --help\`、\`opencode --help\`（3 个都装了），再对一遍各家当前的文档。对不上的以文档为准，改动写进本计划这一步下面，测试按核对后的表写。
- [ ] **Step 2: 写失败的测试**（\`at\` 统一用 \`cwd=/w/p\`、\`home=/u\`、\`data_root=/u/rapp\`）
  - \`never_table_row_by_row\`：§4.2 每一行至少 1 条命中、1 条贴边不命中。贴边的例子：\`rm ./a\`（在目录内，种类 \`rm\`）对 \`rm ../a\`（\`delete\`）；\`rm .\`（就是当前目录，\`delete\`）；\`git push\`（种类 \`git push\`）对 \`git push -f\`、\`git push origin +main\`、\`git push origin :old\`（\`delete\`）；\`psql -c 'select 1'\` 对 \`psql -c 'DROP TABLE t'\`；\`diskutil list\` 对 \`diskutil eraseDisk ...\`；\`gh repo view\` 对 \`gh pr create\`（\`publish\`）；\`cat ./notes\` 对 \`cat ~/.ssh/config\`、\`cat /u/rapp/local/x\`（\`security\`）；\`rapp trust ls\`、\`rapp trust close x\`（种类 \`rapp trust\`）对 \`rapp trust open x\`（\`security\`）；\`rapp components\` 对 \`rapp components set host {}\`（\`security\`）；\`vim .claude/settings.json\` → \`security\`；\`claude\`（种类 \`claude\`）对 \`claude --dangerously-skip-permissions\`（\`security\`）。
  - \`disguised_deletes_are_still_never\`：Review Focus 1 的 6 条。
  - \`rm_paths_inside_and_outside\`：Review Focus 2 的 7 条；\`rm link/x\` 在假 \`Real\` 里 \`link\` 指到 \`/etc\`，是 \`delete\`。
  - \`kinds_are_one_or_two_words\`：\`git status -s\` → \`git status\`；\`cargo +nightly test\` → \`cargo test\`（选项不算）；\`/usr/bin/ls -la\` → \`ls\`；\`ls && cargo test\` → \`[ls, cargo test]\`。
  - \`what_cannot_be_seen_through_is_literal\`：\`echo $(date)\` → \`Literal\`，\`key\` 是 \`lit:\` 加 16 位、\`text\` 是原文；同一原文同一 \`key\`，差一个空格不同。
  - \`never_wins_over_literal\`：\`sudo $(x)\`、\`rm -rf / && echo $(date)\` 是 \`Never\`，不是 \`Literal\`。
  - \`read_only_list\`：规格 §4.1 \`read-only\` 清单逐项 \`in_read_only\` 为真；\`find\`、\`git push\`、\`rm\` 为假。
- [ ] **Step 3: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-term --lib gate\`
- [ ] **Step 4: 实现**。顺序照规格 §4.1：拆 → 每条简单命令原样、去前缀（实现时定 4）各查一遍永远要问 → 看不透的算字面类 → 定种类。查永远要问在看不透之前做，所以 \`Opaque\` 的行也要先尽力按词查一遍永远要问（拆不开的整行按空白切词查）。
- [ ] **Step 5: 跑测试，确认通过**；\`nice -n 19 cargo clippy -p rapp-term --all-targets -- -D warnings\`
- [ ] **Step 6: 提交** \`feat(term): 判定一行命令：永远要问的 4 类、种类、字面类\`

### Task 4: 确认框的判定和「算不算已放开」（rapp-term）

**Files:**
- Create: \`rust/term/src/gate/prompt.rs\`、\`rust/term/src/gate/decide.rs\`

**Interfaces:**
- Consumes: Task 3 的 \`classify_line\`、\`Verdict\`、\`Where\`、\`Real\`；Task 1 的 \`Trust\`；\`rapp_term::pty::ask::Ask\`。
- Produces:
  - \`pub const MSG_MAX: usize = 200\`（和上报的上限同一个数，引用 ps.rs 里那个常量，没有就在 ps.rs 里定义并导出）
  - \`pub fn classify_prompt(app: Option<&str>, msg: Option<&str>, ask: Option<&Ask>, at: &Where, fs: &dyn Real) -> Verdict\`
  - \`pub enum Decision { Open, Ask, Never(Never) }\`；\`pub fn decide(v: &Verdict, trust: &Trust, host: bool) -> Decision\`

- [ ] **Step 1: 写失败的测试**
  - \`claude_code_prompts\`：\`approve Bash: ls -la\` → \`Kinds([ls])\`；\`approve Bash: rm -rf /\` → \`Never(Delete)\`；\`approve Read: /w/p/a.txt\` → \`Kinds([read-file])\`；\`approve Read: /u/.ssh/id_rsa\` → \`Never(Security)\`；\`approve Write: /w/p/b.txt\`、\`approve Edit: /w/p/b.txt\` → \`Kinds([write-in-dir])\`；\`approve Write: /tmp/b.txt\` → \`Literal\`（实现时定 5）；\`approve Edit: /w/p/.claude/settings.json\` → \`Never(Security)\`；格式对不上（\`allow this?\`）→ \`Literal\`。
  - \`opencode_prompts\`：\`Ask { kind: "command", text: "cargo test", whole: true }\` → \`Kinds([cargo test])\`；\`kind: "edit"\` 照写文件；\`whole: false\` → \`Literal\`。
  - \`a_full_length_msg_is_literal\`：Review Focus 4。
  - \`never_beats_trust\`：放行记录里手写了 \`delete\`、\`rm\`、\`sudo\`，\`decide\` 对 \`rm -rf /\`、\`sudo ls\` 仍是 \`Never\`。
  - \`only_the_host_gets_what_is_open\`：\`read-only\` 已放开：\`ls\` 在 \`host=true\` 时 \`Open\`、\`host=false\` 时 \`Ask\`；\`ls && cargo test\` 只放开了 \`read-only\` 时 \`Ask\`，再放开 \`cargo test\` 后 \`Open\`；\`Literal\` 只有放行记录里有同一个 \`lit:\` 才 \`Open\`；\`read-file\` 的确认框要 \`read-file\` 已放开。
  - \`nothing_open_without_a_file\`：空的 \`Trust\` 对任何判定都不是 \`Open\`。
- [ ] **Step 2–4**：\`nice -n 19 cargo test -p rapp-term --lib gate\` 先失败后通过。
- [ ] **Step 5: 提交** \`feat(term): 判定确认框，按放行记录算这一次放不放\`

### Task 5: 服务的 IPC 和 \`rapp trust\`、\`rapp audit\`

**Files:**
- Modify: \`rust/service/src/ipc.rs\`（加 \`trust_ls\`、\`trust_close\`）
- Create: \`rust/service/src/trust_cmd.rs\`；\`rust/cli/src/trust.rs\`、\`rust/cli/src/audit.rs\`
- Modify: \`rust/cli/src/args.rs\`、\`rust/cli/src/main.rs\`（把 \`res_beside.rs\` 里的 \`data_root()\` 挪成两处共用）
- Test: 各文件里的单元测试；\`rust/testkit/tests/trust_audit.rs\`

**Interfaces:**
- Consumes: Task 1 的 \`trust::{Trust, close}\`、\`audit::{Line, append, read}\`。
- Produces:
  - IPC \`{"cmd":"trust_ls"}\` → \`{"ok":true,"open":[{kind,since,device,text?}],"why":<读不了的原因，可无>}\`
  - IPC \`{"cmd":"trust_close","kind":"..","caller":<RAPP_TERM 或 null>}\` → \`{"ok":true,"closed":true|false}\`；收回了就记 1 行审计：\`via=trust\`、\`who=term\`、\`decision=closed\`、\`kind=[..]\`、\`caller\`。服务里一把锁管 \`trust.json\` 的读写。
  - \`rapp trust ls [--json]\`：每行 \`种类\t放开的时间\t在哪台设备上点的\`；一项都没有时打印「还没有放开任何一类」。读不了时把原因印到标准错误，退出码 0。
  - \`rapp trust close <种类> [--json]\`：没放开的退出码 1（实现时定 8）。没有 \`rapp trust open\`：\`rapp trust open x\` 是用法错误，退出码 2，提示「放开只能在 rApp 的『全局设置 › 放行』里做」。
  - \`rapp audit [--days N] [--json]\`：\`RAPP_TERM\` 有值时退出码 5、「不能在 rApp 的终端里看审计记录」。不然直接读 \`local/audit/\`；每行 \`时间\t谁\t经由\t目标终端\t种类\t结果\t原文\`，原文里的控制字符照 \`say::plain\` 去掉；\`--json\` 原样给出行的数组。

- [ ] **Step 1: 写失败的测试**
  - 命令行解析：\`trust ls\`、\`trust close cargo test\`（种类可以是 2 个词，引号里或分开写都认）、\`trust open x\` 报错、\`audit --days 0\`、\`--days 367\` 报错。
  - \`trust_audit.rs\`（端到端，服务真跑）：手放一份 \`trust.json\`；\`trust_ls\` 列出来；\`trust_close\` 一项后文件里没了，\`local/audit/\` 当天的文件里多 1 行 \`decision=closed\`；再收同一项 \`closed:false\`、审计不多。服务日志里没有种类以外的原文。
  - \`rapp audit\` 在设了 \`RAPP_TERM\` 的环境里退出码 5；没设时列出上面那行。
- [ ] **Step 2: 跑测试，确认失败**：\`nice -n 19 cargo test -p rapp-cli\`；\`nice -n 19 cargo test -p rapp-testkit --test trust_audit\`
- [ ] **Step 3: 实现**（照 Interfaces）
- [ ] **Step 4: 跑测试，确认通过**；\`nice -n 19 cargo clippy --workspace --all-targets -- -D warnings\`
- [ ] **Step 5: 提交** \`feat: rapp trust ls|close 和 rapp audit\`

### Task 6: 文档和合并

**Files:**
- Modify: \`docs/superpowers/specs/2026-11-13-rapp-config-reference.md\`（加 \`local/trust.json\`、\`local/audit/\`）
- Modify: \`docs/superpowers/specs/2026-12-09-rapp-exec-permission-design.md\`（§11 后面记下本计划「实现时定的」9 条和 §4.10 核对的结果）
- Modify: \`tasks/todo.md\`（这一份没有实机检查；记下第 ②、③ 份还没做）

- [ ] **Step 1: 改文档。**
- [ ] **Step 2: 全量**：\`nice -n 19 cargo test -p rapp-net -p rapp-term -p rapp-service -p rapp-cli --no-fail-fast\`、\`-p rapp-testkit --test trust_audit\`，clippy \`-D warnings\`。
- [ ] **Step 3: 合并**：分支上 \`git merge main\`，main 上 \`git merge --no-ff\`，提交信息 \`merge: 执行权限 ①：判定、放行记录、审计、rapp trust、rapp audit（<分支>）\`；删掉 worktree 和分支。
