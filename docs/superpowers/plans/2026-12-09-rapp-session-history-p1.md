# 会话编号和终端历史，第 1 段：编号和记录 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 每个新终端有一个带时间的编号；终端结束以后，在那台机器上用 `rapp term hist`、`rapp term show` 还查得到用户说过什么、程序每次停在哪一屏。

**Architecture:** 编号由 `rapp-term run`（下称 holder）在名字锁里发，靠独占创建 `hist/<编号>.jsonl` 占号。打字和出字的路上只往一个 256 条的队列里放小消息；一个单独的线程收消息、等屏幕安静、取屏、打码、写时间线。门牌沿用 `saved/<编号>.json`，结束时写上 `end`，不再删；`rapp-term serve` 用一份内存里的索引读门牌，供恢复提示和历史共用。

**Tech Stack:** Rust（`rapp-term`、`rapp-service`、`rapp-cli`），Flutter（一个开关）。不加新依赖。

**Spec:** `docs/superpowers/specs/2026-12-08-rapp-session-history-design.md`，做 §4、§5、§6（「收起」除外）、§7.1 的 `hist` 和 `show`、§8、§11 第 1 段。不做：`park`、`resume`、`convo` 字段、探查 P1–P5（第 2 段），盘点清单和 `TermRow` 加 `first`（第 3 段）。

## Global Constraints

- **用户 2026-12-09 让这台 Mac 停掉编译、测试、打包和模拟器。用户说可以之前，不跑下面任何 `cargo`、`flutter` 命令。** 任务 1 的核对和任务 2 的探查不用编译。恢复以后：`nice -n 19`，同时最多 1 个，不做并行压力测试。
- `cargo` 在 `rust/` 里跑（`~/.cargo/bin`），`flutter` 在 `gui/` 里跑（`~/development/flutter/bin`）。
- 编号：`^[0-9]{10}[TG][0-9A-Z]{2}$`，13 位，大写存和显示，命令行输入大小写都认。旧的 16 位小写十六进制照认，不迁移。
- 进 pty、出 pty 的两条路上，为记录只做一件事：往队列放一条小消息，放不进就丢。不读写文件、不取屏幕、不等新的锁。
- 队列 256 条。`stop` 等安静 300 毫秒、最多 1 秒；最多 200 行、16 KB，从前面截。`Text` 最多 8 KB。起因最多 80 个字。记录最多 5000 份。
- 时间线、起因、屏幕文字不进日志、事件、`term-log` 和别的设备。目录 0700，文件 0600。
- 关掉开关后，进出终端的字节和现在一样。
- Windows 只换编号：不记历史，结束时照旧删门牌。
- 在 `.worktrees/session-history`（分支 `feat/session-history`）里做，只合进本机 `main`。不改版本号和 `Cargo.lock`。测试不碰真的终端 app 和真的数据目录。

## 计划里定下来的

读代码（main 58ca61bc）以后定的。**标「改规格」的和规格写的不同，要用户点头；点头后在任务 10 回填规格。**

1. **写记录用单独的线程，不用 `keep_snapshot` 那种任务。（改规格 §8.1 第 2 条）** holder 的运行时是单线程的，`keep_snapshot` 又是同步写盘：照它的写法，写盘卡 500 毫秒，查看端的画面和打字就跟着卡，F4 过不了。
2. **恢复提示仍然只列 30 天内、最新的 50 份；超出的不再删文件，在 `hist` 里看。（改规格 §5.2）** 终端列表一行最多 64 KB，`serve.rs` 的 `fit` 先放可恢复的、再放活着的。去掉这个上限，可恢复的多了会把活着的终端挤出列表。
3. **shell 停在提示符时，从输入板送进去的文字不记 `text`，只记钩子报上来的 `cmd`。（改规格 §5.4）** 否则同一条命令记两遍，而且 `clean_cmd` 特意丢掉的 `mysql -p密码` 会从 `text` 这条路记下来。没有钩子、或钩子报不了命令的 shell，照旧记 `text`。
4. **起因跳过光是启动程序的命令。（改规格 §5.2）** 照原文，手敲 `claude` 再说话，起因永远是「claude」。改成：命令的程序在 `resume.rs` 的表里时，取它后面带的提示词；没带就不算，等下一条。`/clear`、`/new` 之后重新取。
5. **一份时间线最多 20 MB。（规格没写）** 一个每秒乱跳状态的程序，按每条 16 KB 算，一天能写 1 GB 多。到了 20 MB 记一条 `full`，之后只记 `resume` 和 `end`。
6. **`hist`、`show` 这一段只管本机。（规格 §7.1 的跨设备往后放）** 写别的设备，和现在别的命令一样回 `other device`。跨设备等 `feat/term-commands-p2` 合并后，在它的 `term_cmd` 里加两个词，不另造一条设备间指令。
7. **「清掉」只是以后不再提示，绝不动历史**：不管带不带编号，只给门牌写 `cleared`（2026-12-09 审查后改：app 里的「全部清掉」是带编号发的，照编号删会删到历史）。Windows 不留历史，照旧删。要删某一份历史：`rapp term restore --forget <编号>…`，门牌和时间线一起删。
8. 发号从「上一个」的下一个序号试起，不总从 00 试：刚删掉的编号不会再发出去。`hist/` 不能写时终端照样要开出来：在名字锁里挑一个活着的和 `saved/` 里都没有的编号，这个终端不记时间线。
9. 开关对开着的终端也生效，最多晚 1 秒：写记录的线程每秒看一次 `term.json`。文件坏了就保持原来的开关。
10. 打码先于截断，并先把折行的两行接起来。否则长密钥折到第二行的那半截、或者截断后剩下的尾巴会漏出来。

## File Structure

| 文件 | 管什么 |
| --- | --- |
| `rust/term/src/key.rs`（新） | 编号的格式、解析、下一个编号。纯函数 |
| `rust/term/src/pty/hist.rs`（新） | `hist/` 目录：占号、`.last`、追加一行、分页读、删 |
| `rust/term/src/pty/mask.rs`（新） | 打码。纯函数 |
| `rust/term/src/pty/record.rs`（新） | 队列的入口 `Tap`、状态机 `Recorder`、写记录的线程 |
| `rust/term/src/pty/records.rs`（新） | 门牌索引 `Index`：可恢复的、结束了的、清理 |
| `rust/term/src/pty/{saved,holder,view,reply,mod,grid,resume,local}.rs` | 门牌加字段、接线 |
| `rust/term/src/{config,serve}.rs`、`rust/term/src/serve/commands.rs` | 开关；`hist`、`show`、`forget` |
| `rust/service/src/{term,term_cmd,ipc}.rs`、`rust/service/src/res/grants.rs` | 开关、新命令、认新编号 |
| `rust/cli/src/{args,term,main}.rs` | 命令 |
| `gui/lib/service_client.dart`、`gui/lib/ui/{main_state,side_panel}.dart` | 开关 |
| `rust/term/tests/{hist,perf}.rs`（新） | 真 holder 的验收；F1–F9 |
| `docs/superpowers/measurements/2026-12-09-rapp-session-history-p1.md`（新） | 核对、探查、性能的结果 |

## Review Focus

1. 折成两行的长密钥、被截断切开的密钥：时间线里两截都没有。（任务 5）
2. holder 被 `kill -9`、写到一半断电：时间线最后一行是半截。恢复后新的一行另起，`show` 跳过坏行，别的都在。（任务 5）
3. 用户点「清掉」恢复提示，或跑不带编号的 `--forget`：历史一份不少。（任务 4、8）
4. 磁盘满、`hist/` 没有写权限：终端照样能开、能打字、能结束，结束不多等 0.5 秒以上。（任务 3、6）
5. 升级前开着的旧终端、旧快照和新终端混在一起：都能看、能恢复，旧终端的资源清单不丢。（任务 3、4）

---

### Task 1: 核对有没有地方靠编号保密（规格 §4 第 4 条）

**Files:** Create `docs/superpowers/measurements/2026-12-09-rapp-session-history-p1.md`；Modify `rust/term/src/pty/local.rs`、`rust/term/src/serve.rs`

**Interfaces — Produces:** `local::random16() -> String`（现在 `new_key` 的内容），`ticket()` 用它。`local::new_key` 在任务 3 之前仍在，转调它。

- [ ] **Step 1: 列全。** 在 `rust/`、`gui/lib`、`Sources/`、`scripts/` 里搜 `new_key`、`RAPP_TERM`、`term:pty`、`meta.key`、`Caller`、`key_ok`、`fn random`。每一处写一行：谁拿得出一个编号、拿出来能得到什么、除了编号还过了哪道门（配对密码、IPC 口令、`pty.token`）
- [ ] **Step 2: 下结论。** 判断的标准只有一条：**一个猜中了编号、但别的门都没过的人，能不能多做到任何一件事。** 下面几处写计划时读过，要逐条证实或推翻：

| 处 | 初步看法 |
| --- | --- |
| `serve.rs` `ticket()` | 和编号共用 `new_key`，注释写「nobody could have guessed」。**必须拆开**，否则票据跟着变成可猜的 |
| `commands.rs` `check_own` | 调用方编号来自 `RAPP_TERM`，自己报的；`rapp term ls` 本来就列出所有编号。对一下命令规格 §5.3 |
| `res/serve.rs` `ResList/ResGet/ResPut` | `peer.rs` 的 `guest_may` 先挡掉没输过密码的设备 |
| `res/grants.rs` `random` | 要的是「不会再给别的会话」，不是保密。任务 3 改判断 |
| `rapp://<设备>/term:pty:…` 地址、标注、`emit` 的 `session`、输入历史、中心服务 | 没有读完。要查有没有只凭地址里的编号就给东西的入口 |

- [ ] **Step 3: 写失败的测试** `serve.rs::tickets_are_not_keys`：1000 个 `ticket()` 互不相同、都是 16 位十六进制，都来自 `local::random16` 而不是 `new_key`
- [ ] **Step 4: 拆开 `ticket()`。** 改 `Status::key` 的注释：编号能猜，不能当凭据
- [ ] **Step 5: 除 `ticket()` 外还查出别的靠编号保密的地方：停下，报告用户**，先改那一处再做任务 3
- [ ] **Step 6: 跑** `nice -n 19 cargo test -p rapp-term ticket`，通过。提交 `refactor(term): 票据不再和终端编号共用一个函数；核对结果`

### Task 2: 探查 P6、P7（规格 §7.3）

**Files:** Modify 上面的 measurements 文件；Create `scripts/probe-session-history/termios.py`

不编译，用装着的 rApp。**不输入任何真密码**：到提示就看，看完按 Ctrl-C。不改 `sudoers`、不开远程登录；缺条件的格子写「没试」和原因，要用户在场的攒到一起问一次。

- [ ] **Step 1: P6。** 在草稿目录里用 `rapp term open --name p6-<程序> -- <程序>` 各开一个 claude、codex、opencode，记下版本。每个程序做 3 种停法：
  - `blocked`：让它运行一条要确认的命令（`touch x`）
  - `done`：一个短回答；再一个超过一屏的长回答
  - `error`：带 `HTTPS_PROXY=http://127.0.0.1:9` 启动，再发一句
- [ ] **Step 2:** 每次 `rapp term wait` 返回后，在 0、300、1000 毫秒各 `rapp term read --json` 一次。记 3 件事：那一屏里有没有它问的问题或结论的最后一段；300 毫秒时的文字和 1000 毫秒时是不是一样；用户刚说的话在不在屏上。做完 `rapp term end`
- [ ] **Step 3: P6 的判断。** 每个程序每种停法都有问题或结论的最后一段，算过。报不出 `error` 的程序单独写明，不算不过
- [ ] **Step 4: P7 的脚本。** `termios.py [--keys <文字>] -- <命令…>`：开一个 pty 跑命令，每 100 毫秒从主端 `tcgetattr`，`ECHO`、`ICANON` 变了就打印一行；`--keys` 先送一段（用来在 ssh 里敲 `sudo -k; sudo -v`）
- [ ] **Step 5: P7 的表。**「判成密码」＝ `ECHO` 关而且 `ICANON` 开

| 应该判成密码 | 不该判成密码 |
| --- | --- |
| macOS 的 `sudo -v`；Linux 的 `sudo -v` | zsh、bash、fish 的提示符 |
| 开了 `pwfeedback` 的 sudo（打星号） | 普通命令等输入：`cat` |
| `ssh` 问登录密码；`ssh-keygen -y` 问钥匙口令 | claude、codex、opencode 的输入框 |
| zsh 和 bash 的 `read -s`；Python `getpass` | `vim`、`less` |
| **ssh 到另一台机器以后，在那边 `sudo`** | ssh 到另一台机器以后的提示符 |

- [ ] **Step 6: P7 的判断。** 右边一格都不许判错；左边判错的逐条列出。粗体那一格和 `pwfeedback` 预计会漏：ssh 在本机这一侧是原样透传，看不到对面关了回显。漏了就不能照 §5.4 做，建议的补法是再加一条「光标那一行以 password、passphrase、密码、口令、PIN 加冒号结尾，也当作在输密码」，用同一张表再判一遍
- [ ] **Step 7: 结果写进 measurements，回填规格 §7.3。P6 或 P7 没过：停下，带着建议的改法问用户**，改完 §5.3 或 §5.4 再做任务 6。任务 3 到 5 不受影响。提交 `docs: 会话历史的探查 P6、P7`

### Task 3: 新编号

**Files:** Create `rust/term/src/key.rs`、`rust/term/src/pty/hist.rs`；Modify `lib.rs`、`pty/{mod,saved,local,holder}.rs`、`serve/commands.rs`、`rust/service/src/res/grants.rs`；Test 各自的 `mod tests`、`rust/term/tests/pty.rs`

**Interfaces — Produces:**
- `key::ok(&str) -> bool`：新旧两种都认；`saved::key_ok` 转调它
- `key::typed(&str) -> Option<String>`：命令行写的新编号，前面可以有 `term:pty:`，大小写都认，返回大写的编号
- `key::after(last: Option<&str>, now: u64) -> String`：比 `last` 大的下一个 T 编号。秒数取两者较大的；同一秒序号加 1，`ZZ` 之后秒数加 1；`last` 不合格式当没有
- `hist::claim(term_dir: &Path, now: u64) -> std::io::Result<String>`：在名字锁里调。独占创建 `hist/<编号>.jsonl`，写 `hist/.last`
- `hist::path(term_dir: &Path, key: &str) -> PathBuf`

- [ ] **Step 1: 写失败的测试**
  - `key.rs`：`ok` 认 `1796734500T00`、`1796734500GZZ`、`0123456789abcdef`；不认 `1796734500t00`、`1796734500X00`、12 和 14 位、`../x`。`typed("term:pty:1796734500t0a") == Some("1796734500T0A")`
  - `key.rs::after_goes_up`：`after(None, 1796734500)` 是 `1796734500T00`；`…T09` 后是 `…T0A`，`…T0Z` 后是 `…T10`，`1796734500TZZ` 后是 `1796734501T00`；时钟回拨 3600 秒仍比 `last` 大；连取 3000 个，按字节排序就是先后
  - `hist.rs`：同一秒 `claim` 3 次，序号连着；删掉第 3 个文件再 `claim`，不重发；`.last` 是乱码照样发；两个线程各 `claim` 200 次没有重的；目录 0700、文件 0600；`hist` 是符号链接时报错
  - `grants.rs`：新编号的清单存盘、重启后还在；旧编号照旧；名字当编号的旧 holder 照旧不存
  - `tests/pty.rs`：新 holder 的 `RAPP_TERM` 和 `Status::key` 是新格式；`--restore` 旧编号，编号不变；`hist/` 没有写权限时终端照样起来，编号合格式
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term -p rapp-service -- key hist grants`
- [ ] **Step 3: 实现。** `holder::run` 里 `key` 那一行改成先 `claim`，失败走决定 8；这一步还在名字锁里。`grants::random` 改名 `lasting`，用 `key::ok`。`resolve` 先试 `key::typed`，再按原来的规则。删掉 `local::new_key`。目录的权限照 `saved::write` 现有的两个平台的做法，抽成 `saved::private_dir(&Path) -> io::Result<()>` 共用
- [ ] **Step 4: 跑，通过。** 再跑 `cargo test -p rapp-term` 全部，按长度 16 判断的旧测试改成两种都认
- [ ] **Step 5: 提交** `feat(term): 终端编号带时间，按文字排序就是先后`

### Task 4: 门牌：结束了也留着

**Files:** Create `rust/term/src/pty/records.rs`；Modify `pty/{mod,saved,holder,local}.rs`、`serve.rs`、`serve/commands.rs`；Test `mod tests`、`tests/pty.rs`、`tests/serve.rs`

**Interfaces — Consumes:** `hist::path`

**Produces:**
- `saved::End { how: String, at: u64, state: Option<String>, by: Option<By> }`；`Snapshot` 加 `end: Option<End>`、`first: Option<String>`、`cleared: bool`（用户在恢复提示里清掉过），都是 `default`、空的不写
- `Shared.first: Mutex<Option<String>>`：恢复时从门牌带过来，`snapshot_of` 带上它。这个任务里还没有人写它，任务 6 写
- `Snapshot::restorable(&self) -> bool`：没有 `cleared`，而且没有 `end` 或 `how == "signal"`
- `holder::finish_record(end: &End, shared: &Shared, dir: &Path, by: Option<By>, state: Option<String>)`，代替 `finish_snapshot`（这里的 `End` 是 holder 自己的枚举）
- `records::Index`（`Default`），`serve` 的 `Worker` 里放一个：
  - `restorable(&mut self, dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> Vec<Snapshot>`：30 天内、最新 50 份，最早开的在前
  - `ended(&mut self, dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> Vec<Snapshot>`：所有不活着的，结束时间新的在前
  - `clear(&mut self, dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64, keys: &[String]) -> usize`：恢复提示里的「清掉」。只给现在还可恢复的门牌写 `cleared`，不删文件；`keys` 为空＝提示里的全部
  - `delete(&mut self, dir: &Path, live: &HashSet<String>, boot: Option<u64>, keys: &[String]) -> usize`：写明编号的删除，门牌和时间线一起删；`keys` 为空什么都不做
- 本地协议的 `end` 多一个可选的 `by`；`local::end(path: &Path, token: &str, by: Option<&By>)`

- [ ] **Step 1: 写失败的测试**
  - `saved.rs`：没有新字段的旧文件照样读；新字段来回一致；空的不写进文件
  - `tests/pty.rs`：把 `exit_removes_snapshot` 和 `sigterm_keeps_and_end_removes_the_snapshot` 改成新规则：`exit` → `exited`，`end` → `ended`，SIGTERM、SIGHUP、子进程被杀 → `signal`。`end.state` 是动手结束之前的状态。恢复以后门牌上没有 `end`，`first` 还在
  - `records.rs`：`exited`、`ended` 不在 `restorable` 里、在 `ended` 里；60 份断掉的，`restorable` 给最新 50 份，60 个文件都在；31 天前的不提示、文件在；5003 份不活着的，删掉最旧 3 份的门牌和时间线；活着的和 `held` 的不算、不删；读不了的不删
  - `records.rs::unchanged_files_are_not_read_again`：数读文件的次数：目录没变时第二次是 0；改一份只读 1 份
  - `records.rs::clearing_leaves_history`：`clear` 之后不再提示，门牌和时间线一份不少，`ended` 里都还有；`delete` 写明编号时，结束了的和它的时间线都删；活着的、正在恢复的不动
  - `tests/serve.rs`：300 份断掉的加 20 个活着的，列表里 20 个活着的都在；用命令收回的，`end.by` 是调用方；人点「结束终端」的没有 `by`
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term -- saved records snapshot`
- [ ] **Step 3: 实现。** `finish_record` 读回最后一份门牌，补上现在的名字和 `first`，写 `end`，`saved` 改成结束的时间；读不回来就用 `snapshot_of`。有 `end` 的不再看 `held`（pid 会被别的终端重用）。`Index` 先看 `saved/` 的修改时间，没变就用内存里的；变了才逐个 `stat`，修改时间、大小或 inode 变了的才重读。`saved::restorable` 保留签名，里面用一次性的 `Index`。Windows 上 `finish_record` 照旧删门牌，连占号的空文件一起删
- [ ] **Step 4: 跑，通过。提交** `feat(term): 终端结束后门牌留着，写明怎么结束的`

### Task 5: 时间线文件和打码

**Files:** Create `rust/term/src/pty/mask.rs`；Modify `pty/{mod,hist,grid,saved}.rs`

**Interfaces — Produces:**
- `hist::Line`，`serde(tag = "t")`，`at` 都是 Unix 秒，带 `?` 的没有就不写：

| `t` | 字段 |
| --- | --- |
| `open`、`resume` | `at`、`by?` |
| `in` | `at`、`src`（`text`、`cmd`、`keys`）、`text?`、`cut?`。没有 `text` 的 `cmd` ＝「有一条命令没记」 |
| `prog` | `at`、`prog` |
| `stop` | `at`、`state`、`kind?`、`seq`、`prog?`、`text`、`cut?` |
| `end` | `at`、`how`、`by?` |
| `lost` | `at`、`n` |
| `full` | `at` |

- `hist::Log::open(term_dir: &Path, key: &str) -> io::Result<Log>`、`Log::add(&mut self, l: &Line) -> io::Result<()>`、`Log::sync(&mut self) -> io::Result<()>`。`MAX_LOG: u64 = 20 << 20`
- `hist::page(term_dir: &Path, key: &str, from: u64) -> io::Result<(Vec<Value>, Option<u64>)>`：从第 `from` 个字节起最多 2 MB，第二个值是下一页的起点
- `mask::mask(s: &str) -> String`
- `Emu::plain(&self) -> Vec<(String, bool)>`：`page(0)` 的那些行，外加「下一行是不是接着它」
- `hist::shot(rows: Vec<(String, bool)>) -> (String, bool)`：接行、打码、截到 200 行和 16 KB；折行接起来以后就是一行，不再拆开；第二个值是 `cut`

- [ ] **Step 1: 写失败的测试**
  - `mask.rs`：表里 8 种前缀各一条，出现在行首、引号里、`KEY=` 后、JSON 里，都换成 `‹密钥›`；`Authorization: Bearer abc` 的 `abc` 没了；`https://u:p@h/x` 的 `u:p` 没了，`h/x` 还在；40 位提交号、长路径、`sk-` 三个字符本身、`task-force` 不动
  - `hist.rs`：120 个字符的 `sk-…` 在 80 列里折成两行，`shot` 里一截都没有；密钥正好跨在 16 KB 的切口上，也没有；中文在切口上不切坏；250 行留后 200 行，`cut` 为真；末尾空行去掉
  - `hist.rs`：文件末尾是半行 `{"t":"in`，`Log::open` 后再加一行，`page` 读出别的所有行和新的一行；过了 20 MB 只多一条 `full`，`resume`、`end` 仍能写；`page` 一页一页接起来和整个文件一样，不切开一行
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term -- mask hist`
- [ ] **Step 3: 实现。** 密钥从前缀起取连续的 `[A-Za-z0-9_.+/=-]`，前一个字符不是字母、数字、`_`、`-` 才算开头，总长不到 12 个字符的不算；`Authorization:`、`Bearer` 后面的那个词不管多长都换。前缀表用 `saved.rs` 里那一份，不抄第二份。`add` 一次 `write_all` 写整行，不刷盘
- [ ] **Step 4: 跑，通过。提交** `feat(term): 时间线文件、打码`

### Task 6: 记录线程，接上输入和状态

**Files:** Create `rust/term/src/pty/record.rs`、`rust/term/tests/hist.rs`；Modify `pty/{mod,holder,view,reply,resume}.rs`

**Interfaces — Consumes:** 任务 4 的 `Shared.first`、`finish_record`；任务 5 的 `Line`、`Log`、`mask`、`shot`、`Emu::plain`

**Produces:**
- `record::Tap`，`Shared` 里是 `pub tap: OnceLock<Tap>`：
  - `text(&self, t: &str)`、`cmd(&self, raw: &str)`、`keys(&self)`、`prog(&self, p: Option<&str>)`、`state(&self, ps: Option<&Ps>)`：都不等待；队列满了只给丢的数加 1；开关关着时立刻返回
  - `close(&self, end: hist::Line, wait: Duration)`：走单独的通道，不受队列满的影响
- `record::Recorder`：不碰线程和时钟的状态机。`on(&mut self, n: Note, now: Duration) -> Vec<Act>`、`output(&mut self, now: Duration)`（有新输出）、`tick(&mut self, now: Duration) -> Vec<Act>`、`due(&self) -> Option<Duration>`；`Act` 是 `Shoot`、`Write(Line)`、`First(Option<String>)`
- `record::spawn(shared: Arc<Shared>, dir: PathBuf, start: hist::Line)`
- `Shared::hides_input(&self) -> bool`：规格 §5.4 的两条。第 2 条读原子量 `Shared.asks`
- `grid::asks(before: &str) -> bool`：纯函数，去掉末尾的空格和 `*`，以 `:` 或 `：` 结尾，冒号前至少 2 个字符。`pump_output` 处理完一块输出、还拿着 `emu` 的锁时，用光标那一行光标前面的字算一次，存进 `Shared.asks: AtomicBool`。打字的路上不锁 `emu`
- `resume::asked(cmd: &str) -> Asked`：`Other` 或 `Program(Option<String>)`（表里的程序，和它带的提示词）

- [ ] **Step 1: 写 `Recorder` 的失败测试**（假时钟）
  - `done` 后输出停了：300 毫秒时取 1 次屏；输出一直不停：1 秒时取；等的时候状态变了：当时就取
  - 同一个 `seq` 来两次，1 条 `stop`；`working` 不产生任何一行；`working` → `idle`、`blocked` → `idle` 各 1 条 `stop`（`state` 是 `idle`）；`done` → `idle`、`error` → `idle`、一开始就是 `idle` 都没有
  - 每秒 100 次状态变化、连续 10 秒：`stop` 在 1 到 10 条之间，最后一条是最新的那次
  - 键盘：停下后的第一下记 1 条，再敲 50 下不记，下一次停下后又记 1 条
  - 起因：`claude` 不算，下一条 `text` 算；`claude '修崩溃'` 是「修崩溃」；`cargo test` 算；`/clear`、`/new` 之后换成再下一条；取打码以后的前 80 个字
  - 丢了 7 条：下一次写之前有 `lost`，`n` 是 7
- [ ] **Step 2: 写真 holder 的失败测试** `tests/hist.rs`，程序用 `sh` 脚本按 OSC 7501 报状态
  - 规格 §11 第 1 段第 3 条：查看端分 3 块发一句话，程序 `working`、出 50 行、`done`。时间线是 `open`、1 条 `in`、可有的 `prog`、1 条 `stop`，没有别的；`stop` 里有最后一屏，`in` 是拼齐的整句
  - 第 5 条：`stty -echo; read x` 时发 `hunter2`，再从窗口敲 `hunter3`：`hist/` 和 `saved/` 里搜不到，也没有 `keys`
  - 规格 §5.4 第 2 条：`stty -echo -icanon; printf "[sudo] password for x: "; …` 时发 `hunter4`，提示后面已经有 `***` 时发 `hunter5`：都搜不到。光标前是 `$ `、`❯ ` 时照常记。`grid::asks` 用实测 3.3 的两张表逐行测
  - 第 6 条：发一段带 `sk-` 长串的话，时间线里是 `‹密钥›`
  - 有钩子的 zsh：从查看端发 `echo hi` 加回车，只有 1 条 `cmd`、没有 `text`；发 `mysql -phunter2`，有一条没有文字的 `cmd`，搜不到 `hunter2`
  - `say`、`reply` 的文字都记 `text`；只有按键的记 `keys`；恢复时预填的命令不记
  - `done` 后立刻 `exit`：那条 `stop` 还在，最后一行是 `end`
  - 时间线文件在运行中变成不能写：打字、出字、结束照常，结束不多等 0.5 秒以上
- [ ] **Step 3: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --lib record`、`nice -n 19 cargo test -p rapp-term --test hist`
- [ ] **Step 4: 实现。** 线程里跑一个自己的单线程 tokio 运行时，收 `mpsc::channel(256)`，用 `shared.rev` 看输出停没停，取屏时锁 `emu` 一次、锁里只调 `Emu::plain`。接线：
  - `Tap::state` 在 `Shared::put_ps`；`Tap::prog` 在 `probe_fg` 里程序名变了时；`Tap::cmd` 在 `pump_output` 收到 `Report::Run` 时，`clean_cmd` 在线程里做
  - `Tap::text` 在 `view.rs` 的 `PasteStep::Ready`、`reply.rs` 的 `apply` 和 `say`，**字节送进 pty 之前**看 `hides_input`；先截到 8 KB 再放进队列
  - 停在提示符的判断（决定 3，2026-12-09 审查后改）：`hooked && marked && !ran && !norun`，而且 `tcgetpgrp` 说前台就是这个终端自己的 shell：bash 的 `ignoreboth` 不报重复的命令，只信钩子会漏掉整段对话
  - 有钩子的 shell 正在跑一条命令、而且 `ICANON` 开着时送来的文字，是提前敲的下一条命令：过一遍 `clean_cmd`，被丢掉的只记「有输入」，不记文字，也不当起因
  - `Tap::keys` 在调 `note_input` 的地方。先看「这次停下后记过没有」的原子量，记过就返回，不每一下都 `tcgetattr`
  - 主循环退出后、杀程序之前取 `end.state`；`finish_record` 之后 `Tap::close`，最多等 500 毫秒，刷一次盘
- [ ] **Step 5: 跑，通过。** 再跑 `cargo test -p rapp-term` 全部。提交 `feat(term): 记下用户的输入和程序每次停下的那一屏`

### Task 7: 开关「记录终端历史」

**Files:** Modify `rust/term/src/config.rs`、`pty/record.rs`、`rust/service/src/term.rs`、`gui/lib/service_client.dart`、`gui/lib/ui/{main_state,side_panel}.dart`；Test `config.rs`、`tests/hist.rs`、`service/src/term.rs`、`gui/test/ui/side_panel_test.dart`

**Interfaces — Produces:** `TermConfig.history: bool`（`term.json` 的 `history`，默认真）；IPC `term` 的回应多 `history`，`set_term` 收可选的 `history`，只写收到的字段；`ServiceMonitor.setTermHistory(bool)`、`MainState.termHistory`（`bool?`，空＝没有本机服务或服务旧）

- [ ] **Step 1: 写失败的测试**
  - `config.rs`：默认开；`{"history":false}` 读得出；别的字段不动
  - `service/src/term.rs`：`set_term {"history":false}` 不改 `allow`，不停掉终端服务；`history` 不是真假值就报错
  - `tests/hist.rs::off_changes_no_byte`：同一串输入在开和关下各跑一遍，窗口收到的字节、程序收到的字节完全一样；关着时时间线是空文件，门牌有 `end`、没有 `first`
  - `tests/hist.rs`：运行中关掉，2 秒后发的话不在时间线里；再打开，之后的在；`term.json` 写坏，保持原样
  - `side_panel_test.dart`：有本机服务时有这一行，拨动后发 `set_term`；失败时拨回去；`termHistory` 为空和 Windows 上没有这一行
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term --test hist`、`nice -n 19 cargo test -p rapp-service term`、`nice -n 19 flutter test test/ui/side_panel_test.dart`
- [ ] **Step 3: 实现。** 界面放在「记下提醒和我的处理」下面：标题「记录终端历史」，说明「这台电脑上的终端：你说过的话和程序每次停下的那一屏。只存在这台电脑上」
- [ ] **Step 4: 跑同样的命令，通过；`flutter analyze` 干净。提交** `feat: 全局设置里加「记录终端历史」`

### Task 8: `rapp term hist`、`rapp term show`

**Files:** Modify `rust/term/src/serve.rs`、`serve/commands.rs`、`rust/service/src/{term_cmd,ipc}.rs`、`rust/cli/src/{args,term,main}.rs`；Test 各自的 `mod tests`、`rust/term/tests/serve.rs`、`rust/cli/tests/term.rs`

**Interfaces — Consumes:** `Index::ended`、`Index::clear`、`Index::delete`、`hist::page`、`key::typed`

**Produces:**
- `serve`：`{"op":"hist"}` → `{"ok":true,"hist":[{key,name,started,saved,prog?,first?,by?,end?}]}`；`{"op":"show","term","from"?}` → `{"ok":true,"term","live":bool,"snap":{…},"lines":[…],"next":<字节>|null}`；`{"op":"forget","keys":[…]}` 是「清掉」，走 `Index::clear`；`{"op":"delete","keys":[…]}` 走 `Index::delete`，只有本机命令行发
- IPC：`term_hist`、`term_show` 走 `term_cmd::handle`，不写 `term-log`；`term_forget` 不变（「清掉」）；新的 `term_delete` 收 `keys`，不能为空，别的设备没有这条
- `What::Hist { device: Option<String> }`、`What::Show { at: Session }`；`TermRestore` 的 `forget` 可以带编号

- [ ] **Step 1: 写失败的测试**
  - `hist` 新的在前，有断掉的（第 3 列 `-`）、`signal`、`ended`、`exited`，没有活着的；每行 6 列，制表符分开：编号、名字、怎么结束的、结束时状态、结束时间、起因；没有的写 `-`；名字和起因里的制表符、换行、控制字符不打乱列
  - `show`：活着的、结束了的、旧编号的都能看；编号小写也行；按名字找先找活着的，再找结束了的，结束了的重名报 `ambiguous` 和编号；没有的是 `not found`、退出码 1
  - `show` 5 MB 的时间线：分页取全；`--json` 标准输出正好 1 个对象 `{ok,device,term,live,snap,lines}`
  - `show` 的文字版：先一段门牌（编号、名字、目录、起因、怎么结束的），再一行一件事；`stop` 的那一屏缩进 4 格跟在下面；控制字符去掉
  - `hist 别的设备` 报 `other device`；`--forget 1796734500t00` 只删那一份；不带编号的 `--forget` 之后 `hist` 里 `exited` 的一份不少
  - 服务的日志和 `term-log` 里搜不到起因和屏幕文字
- [ ] **Step 2: 跑，确认失败**：`nice -n 19 cargo test -p rapp-term -p rapp-service -p rapp-cli term`
- [ ] **Step 3: 实现。** `hist` 只读 `Index`，不开时间线。时间用 `cli/src/center.rs` 的 `local_time`。`USAGE` 和「要写 ls、open…」那句加上两个词
- [ ] **Step 4: 跑，通过。提交** `feat(cli): rapp term hist 和 show，看终端干过什么`

### Task 9: 性能（规格 §8.2）

**Files:** Create `rust/term/tests/perf.rs`；Modify `rust/term/Cargo.toml`（特性 `slow-hist`）、`pty/record.rs`、measurements

每条都是 `#[ignore]` 的测试，用 release 跑：`cargo test --release -p rapp-term --test perf -- --ignored --nocapture --test-threads 1`。这一条不加 `nice`，否则量不准；**跑之前先问用户，等机器闲着。**

- [ ] **Step 1: 写 F1–F8**，怎么量、过线的数照规格的表。开和关交替各跑 5 次取中间值。F4 用特性 `slow-hist` 编出来的 holder：写之前睡 `RAPP_HIST_SLOW_MS` 毫秒；正式包不带这个特性，里面没有这段代码。F6、F7 先造 5000 份门牌和时间线
- [ ] **Step 2: 多量一条 F9**（规格没有；记录从 50 份变成 5000 份带来的）：`serve` 每 2 秒列一次终端，5000 份记录时，门牌没变读索引不超过 5 毫秒，变了 1 份不超过 50 毫秒
- [ ] **Step 3: 先跑「关对关」。** 两组的差超过 1%（F1）或 0.5 毫秒（F2），说明机器太吵，这一轮作废
- [ ] **Step 4: 跑全部，结果写进 measurements。** 哪一条没过：改做法再量；要改线，停下问用户。没全过不合并
- [ ] **Step 5: 提交** `test(term): 终端历史的性能，F1–F9`

### Task 10: 收尾

**Files:** Modify 规格、`README.md`、`README.zh-CN.md`、`tasks/todo.md`

- [ ] **Step 1: 回填规格**：用户点过头的「改规格」各条、§7.3 的 P6 和 P7、§8.2 的实测
- [ ] **Step 2: README** 在 `rapp term` 那一节加两条命令，按 `CLAUDE.md`「写给用户看的文字」写
- [ ] **Step 3: 全部门禁**：`cargo test --workspace --no-fail-fast`、`cargo clippy --workspace --all-targets -- -D warnings`、`flutter analyze`、`flutter test`。`bare_id_prefers_lan`、`forcing_moves_new_requests_off_the_lan` 在这台 Mac 上本来就失败
- [ ] **Step 4: Windows**：`private_dir` 动了 `cfg(windows)` 的代码，要在 Windows 机器上过 `scripts/check-windows.ps1` 才能合并
- [ ] **Step 5: 用 superpowers:requesting-code-review 审一遍整个分支**，Review Focus 5 条逐条看
- [ ] **Step 6: `tasks/todo.md` 加实机检查**：规格 §11 第 1 段的 1 到 8；升级前开着的终端照常用；重启后恢复提示里没有自己结束的；真的 claude 干一轮活，`rapp term show` 看得懂
- [ ] **Step 7:** `git merge main` 解决冲突，再合进本机 `main`。`feat/term-commands-p2` 也改 `serve.rs` 和 `serve/commands.rs`，谁后合谁解决
