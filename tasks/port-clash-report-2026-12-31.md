# fb-ports 报告：东家 12-31 问题 2「抢端口」

日期 2026-12-31。分支 **fix/port-clash**（worktree `/Users/bruce/git/rapp/.claude/worktrees/port-clash`），从本机 main 37895f661 拉出。**没有合进 main**，没推送，没发版，没改版本号。

## 一句话

东家机器上的日志我这边读不了（规矩），实例还没找到。已经做的：代码里把「谁会占本机端口」五条路查全了，排除了两条；给剩下几条加了诊断日志，下次再出现时日志里会写清谁占了哪个号；还写了一个复现「常驻终端重开撞端口」的测试，要在沙箱外跑。两份给 zsh-3 的命令已经备好，见最后。

## 实例

**没找到，原因是还没拿到东家机器上的现场。** 这一份 session 不读 `~/rapp/local`、`~/Library/Logs/rapp`，所以写成了两份给 zsh-3 的命令：

1. `/Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3.sh`：只读。grep service.log / hub.log 里所有端口事件（`map_port_taken`、`share_number_taken`、`share_renumbered`、`map_refused`、`lease_end`、中心服务端口被占、`service_start` 的端口组）；cat `maps.json`（看 `wanted` 和 `local` 不一样的行，就是界面上「这台上是 X（Y 被占）」）、`ports.json`、`term/restart.json`；lsof 列出本机在听的端口，再用 ps 看父进程（ppid 是 1 的是终端结束后留下的孤儿）；`rapp who scan`、`rapp term hist`、`rapp term ls`、`rapp doctor`。不跑 `rapp hosts`：它会顺手重排映射，算不上只读。
2. `/Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-2.sh`：在测试终端里跑，不碰东家的 rApp。A 是挂断实验（shell 被 SIGHUP / SIGKILL 后，后台起的程序留不留）；B 是新写的复现测试；C 是原有的常驻重开测试，做对照；D 是沙箱里跑不了的两个服务单元测试。

跑法：`zsh <脚本> 2>&1 | tee <同名>.out`，把输出原样交回。

## 谁会占本机端口：五条路，逐条查

| # | 可能 | 查了什么 | 结论 |
|---|---|---|---|
| 1 | 两台设备把服务映射到本机同一个号 | `ports/src/maps.rs` `place`；`service/src/numbers.rs` `saw` | 按设计处理：两个分享方号码相同，ID 大的那台换号（`share_renumbered`，界面「{from} 和 {clash} 撞了，换成 {to}」）；访问方让开，用别的号（界面「这台上是 X（Y 被占）」）。**以前让号时什么日志都不写**，只能从 `maps.json` 的 `wanted` 看出来，也查不到 Y 被谁占着。已补诊断，见下。 |
| 2 | 常驻终端重开以后，原来的号被上一个进程占着 | `term/src/pty/holder.rs` 结束路径；`term/src/serve/kept.rs` 自动重开 | **有一条可疑的路，等复现**：holder 结束时给 shell 发 SIGHUP，1 秒（`KILL_WAIT`）不退再 SIGKILL shell，只等 shell 退，不等 shell 底下的程序退；serve 每 2 秒看一次，常驻终端没了就重开，再敲原来的命令。上一个服务收到挂断后要过几秒才退（先关连接），或者干脆不理挂断（nohup、把 HUP 当「重新加载」的守护程序），新一遍就会撞上「端口已被占用」。东家的 rapp-llm（node）对 SIGHUP 走默认处理，会马上退，所以它本身不一定撞；别的服务说不准。复现测试 `a_kept_server_slow_to_stop_has_its_port_back_when_it_comes_again` 已写好（`rust/term/tests/serve.rs` 末尾），要开 pty，沙箱里跑不了，交给 zsh-3（第二份脚本 B）。 |
| 3 | 本机别的程序先占了 | `maps.rs` `listen`/`free`，`service/src/own.rs`，`companion.rs` | 按设计让开，不去抢：映射换号；自己分享的号被占时只报不抢（`share_number_taken`，界面「本机上 {local} 被别的程序占着」）；中心服务的端口被别的账户占了往上挪，被自己的孤儿进程占了就报「端口 8102 被占用」。另外，**临时借的端口（lease）会占对方原来的端口号**，比如本机 localhost:5173。借的时候 5173 空着，借走以后东家自己在本机起 5173 就会被 rApp 挡住。这条要看第一份脚本第 5、6、8 段。 |
| 4 | 断线重连以后旧的转发没收干净 | fix/forward-lan 的 diff（`conn/src/dial.rs`、`mux.rs`）；`rg TcpListener::bind` | **forward-lan 不是原因，排除。** 它只决定新的流走局域网还是中继，退下来的中继连接让旧流跑完；本机端口不归连接管，归映射的监听管。`rust/conn` 除了测试，没有地方在本机开端口（`hub/src/session.rs` 开的是系统随机端口）。断线时真正会留下来的是**临时借的端口**：问不到对方就不刷新映射表（`share_cmds::shares` 出错就直接返回；hub 那边测试 `an_offline_device_keeps_its_maps` 写明按设计保留）。对方那边临时分享已经结束（终端没了，或者 2 小时没人用），这边映射还占着原来的号，要等下一次问到对方才放。这和第 3 条那种借端口是同一件事。 |
| 5 | rApp 自己跟自己抢（Mac 上 GUI 和服务） | `hub/src/lib.rs` `map_ports`，`gui/lib/main.dart` | **排除。** Mac 上 GUI 跑的是 `rapp-hub` 子进程，`map_ports: None`，不开 28000 段端口；只有 iOS / 安卓的内嵌 hub（hub-ffi）才开。 |

另外看到的，没改：`rapp_ports::bind_error_reason`（会给出「端口已被占用」这句话）除了测试没人调用，任务单里写的那条线索在现在的代码里不起作用。

## 根因

**还没定。** 按规矩，没有实例，也没复现，所以没改任何行为。还在候选里的是第 2 条（常驻终端重开撞端口），和第 3、4 条里临时借的端口占号。哪一条成立，要看两份脚本的输出：

- 第一份第 9 段有 ppid=1 的监听进程，正好是常驻终端里跑的那个服务；或者第二份 B 失败、日志里有 `in use`：就是第 2 条。
- 第一份第 5 段有 lease，第 8 段 rApp 的服务在听一个常用开发端口（3000、5173、8000 这类），东家自己的程序又起不来：就是借端口占号。
- 日志里有 `share_renumbered` / `map_port_taken`，`maps.json` 有 `wanted`：就是第 1、3 条按设计让号。那就不是毛病，是界面上的提示让人以为「抢端口」。

## 改了什么（只加诊断，不改行为）

1. `rust/ports/src/moves.rs`（新）：每轮放置前后比一次映射表，**变了才记**，所以每分钟问一次也不会刷屏：
   - `map_yielded`（warn）：映射没拿到自己的号。字段 `id, port, wanted, local, lease, by, at`。`by` 是占着那个号的东西：`own_share`（本机自己的分享）、`map`（另一条映射，带 `by_id`、`by_port`）、`program`（有程序在那个号上答应）、`none_answers`（现在没人答应：刚关的监听、系统保留的号）。
   - `map_number_back`：回到了自己的号，`from` 是原来让到的号。
   - `lease_mapped` / `lease_map_gone`：借的端口占上了，或者放掉了。
   - `at`：`ensure` / `lease` / `refresh` / `unlease`，说明是哪一步。
   - 只记设备编号、端口号和占号的是哪一类，不记转发的内容，不记密钥。
2. 服务（`service/src/maps.rs`、`share_cmds.rs`）：在 ensure_all、place_lease、refresh、unlease 前后记。**macOS 上 `by: program` 再用 `lsof -Fpc` 带上 `pid` 和程序名 `comm`**（等最多 2 秒，只在刚让号的那一刻问一次）。
3. hub（`hub/src/ports.rs`）：同样四处，记进 hub.log（手机、平板）。
4. `rust/term/tests/serve.rs`：复现测试（见上面第 2 条）。它在没改过行为的代码上写的，**现在可能是红的**，红了就是复现。

## 测试

新加的：
- `rapp-ports` `moves::tests` 6 个：让号说出占号的是谁、另一条映射有名有号、不变不记、回到原号和挪开原号、借端口占号和放号、没号的映射不算让号。
- testkit：`share_numbers` 两个测试加了断言：让号的日志 `by: program`，问第二次不多写；回到原号的日志。`share_lease` 两个加了断言：借端口让号；`lease_mapped`、`lease_map_gone`。`hub_ports` 一个加了断言：hub.log 里有借端口让号和放号。
- `rapp-service` `maps::tests::lsof_listener_reads_the_first_process`。
- `rapp-term` 复现测试 1 个（沙箱里跑不了）。

先写测试再写代码：testkit 和 hub 的断言等的是以前没有的事件，不加代码一定超时失败。

## 门禁（这台 Mac，沙箱里）

- `cargo clippy --workspace --all-targets -- -D warnings`：干净。
- Windows 交叉：`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --exclude rapp-relay --exclude rapp-host-linux --exclude rapp-client-gtk --exclude rapp-hub-ffi -- -D warnings`（排除表照 `scripts/check-windows.ps1:32`）：干净。第一次跑出两条只在非 macOS 才有的警告：`json` 没用上、`mut` 多余，已修。`x86_64-pc-windows-msvc` 编不过，是 ring 缺 Windows 头文件，老问题，和这次无关。
- `cargo test -p rapp-ports -p rapp-hub -p rapp-service --no-fail-fast`：ports 63+4 个过，hub 全过；service lib 1729 个过，**2 个失败，都是沙箱造成的**：`who::tests::this_device_has_a_process_table`（沙箱里 `ps` 读不到）、`res::preview::tests::sips_reads_and_scales_a_bmp`（`sips` 退出码 70）。这次没碰这两块，第二份脚本 D 在沙箱外重跑。
- `cargo test -p rapp-testkit --test maps --test share_numbers --test share_lease --test hub_ports --test forward`：10 / 19 / 17 / 10 / 71 个全过。
- `flutter analyze`：No issues found。`flutter test test/shares_test.dart test/ui/shares_section_test.dart`：35 个全过。这次没改 Dart。
- 没跑完整的 `cargo test --workspace`：pty 那几组测试在沙箱里开不了 pty。
- **改到的代码里没有 `cfg(windows)`**。只有一段 `cfg(target_os = "macos")`（lsof），加了 `cfg_attr(not(macos), allow(dead_code))`。按规矩，合并前仍要在 Windows 机器上过一遍 `scripts/check-windows.ps1`（service、hub、ports 这几个 crate 都是共用的）。

构建：worktree 的 `rust/target` 被人改成了指向 `/Volumes/Build/cargo/port-clash` 的链接，沙箱不让写那里，所以我用了 `CARGO_TARGET_DIR=/private/tmp/claude-501/port-clash-target`。链接没动。zsh-3 的脚本用的也是这个目录，不用重新编译。

## 自己定的（东家 08:47 追加：按证据自己定）

1. **forward-lan 不用改。** 依据：它不在本机开端口（上表第 4 条）。
2. **不改「问不到对方就保留映射」。** 依据：对正常分享，这是有意的设计，有测试 `an_offline_device_keeps_its_maps`，为的是对方离线时地址不变。借的端口要不要例外，要等第一份脚本的输出能证明东家碰到的就是它；先只加了 `lease_mapped` / `lease_map_gone` 的诊断。
3. **不改让号的规则，不改提示文字。** 依据：没有证据说规则错了；先让日志说清是谁占的。
4. **不改常驻终端的结束 / 重开流程，等复现测试。** 依据：规矩是先复现再改，复现测试要在沙箱外跑。**测试红了的话，打算这样修**：holder 结束终端时，记下当时在前台的那个进程组，发完挂断以后等它退，最多等几秒、不硬杀，再让 holder 退出。这样 serve 重开得晚一点，旧服务有时间放端口。不理挂断的（nohup 这类，本来就是想留着的）不杀，只记一条 warn 日志。到时候另起一个提交，复现测试变绿才算修好。

## 没解决的

- 实例：等两份脚本的输出。
- 第 2 条（常驻终端重开）有没有复现：等第二份脚本 B。
- 没跑完整的 `cargo test --workspace` 和 pty 测试：沙箱里开不了 pty。
- Windows 机器上的门禁没跑。

## 要东家答的

按 08:47 的追加，能按证据定的都自己定了。下面这条要东家这边的现场，一次问完，不挡别的：

1. 东家碰到「抢端口」时看到的是哪一种？（脚本输出能定的话，这条作废）
   - A. rApp 里一行「这台上是 28xxx（28yyy 被占）」或「撞了，换成…」
   - B. 自己在电脑上起服务（npm run dev 这类），说端口被占
   - C. 常驻终端重开以后，里面的服务没起来
   - D. 别的，或者记不清

## 分支

`fix/port-clash`，提交：
- 1f6ed6320 docs(tasks): 东家 12-31 口述的 4 个问题任务单
- 8e921facd docs(tasks): 任务单换成最新的（东家 08:47 追加）
- 7fa073b10 diag(ports): 本机端口让号、回到原号、借端口占号放号都记日志
- a0d618809 test(term): 常驻终端重开时上一个慢退的服务还占着端口（复现用）
- e273a3f2f diag(ports): 非 macOS 的 clippy；hub 日志的测试

**没有合进 main。**

## 第 2 轮（fb-ports-fix，2026-12-31）

### 复现结果

zsh-3 在沙箱外跑了第二份脚本（全文 `fb-ports-zsh3-2.out`）：

- **B 复现了。** `a_kept_server_slow_to_stop_has_its_port_back_when_it_comes_again` 是红的：服务写下 `["bound","hup","in use"]`。也就是常驻终端被拿走以后又自动重开，上一个服务收到挂断还没退完，新的一遍起来就撞上「端口已被占用」。**第 2 条（常驻终端重开撞端口）成立。**
- A 挂断实验：8 组全是 before=0 survived=0，后台起的程序都跟着退了。所以要等的只是**前台**那个程序，不用管后台的。
- C 原有常驻重开 3 个全过；D 两个服务单测（ps、sips）沙箱外都过。

### 改了什么

照第 6 节第 4 条的方案改（文件在 `rust/term/src/pty/front.rs`，新的）：

1. **holder 结束终端时等前台的程序退。** 结束、关窗、关机发的 SIGTERM，走的都是同一段。发挂断前先用 `tcgetpgrp` 记下 pty 前台的进程组（shell 自己在前台、也就是停在提示符时不记）。shell 退了以后，再每 50 毫秒问一次这个进程组还在不在（`kill(-pgrp, 0)`），**最多等 8 秒**（`FRONT_WAIT`），然后才记档、放 endpoint、退出。serve 要等 endpoint 没了才算常驻终端没了，所以重开会晚一点，上一个服务有时间放端口。
2. **不硬杀。** 8 秒后还在的（nohup、把 HUP 当「重新加载」的守护程序，本来就是要留着的），holder 照常退，只在 end 记录里记 `front_left: true`。
3. **warn 日志。** serve 重开这个常驻终端时，如果上一次的 end 记录里有 `front_left`，就在 `kept_restarted` 后面多记一条 `{"ev":"kept_front_left","lvl":"warn","state":<上一次的程序状态>,"why":"in_front_after_hangup"}`。只记状态和原因，不记命令、不记 pid。
4. **Windows（ConPTY）也改了。** 那边关伪控制台以后，shell 只等 2 秒（`WIN_KILL_WAIT`），不退就 `TerminateProcess` 掉 shell。挂在控制台上的服务收到的是关闭事件，Windows 要等几秒才结束它，所以同样会出现「holder 先退、服务还占着端口」。改法一样：关之前用 `fg::foreground(child_pid)` 记下 shell 底下最新的那个程序（就是 shell 自己的话不记），关了以后用 `OpenProcess(PROCESS_SYNCHRONIZE)` 加 `WaitForSingleObject` 等它退，最多 8 秒。改的是 `cfg(windows)` 的代码，要老庇过一遍门禁。
5. `saved::End` 加了字段 `front_left`（是 false 就不写进文件，老记录照样读）。`finish_record` 多了一个参数。

**自己定的**（东家 08:47：按证据定）：等多久定成 8 秒。依据：复现测试里的服务退出要 6 秒；Windows 在关闭事件后最多等 5 秒左右也会结束它；几秒以内的慢退都能等到。代价：一个不理挂断的前台程序会让「结束终端」多等 8 秒才从列表里消失，只有这一种情况会多等。

### 测试

- 新加的单测（Mac 沙箱里跑过，全过）：
  - `pty::front::tests::the_program_itself_init_and_none_are_not_one_in_front`：shell 自己、init、取不到的都不算前台的程序。
  - `pty::front::tests::a_group_that_goes_is_waited_for_and_one_that_stays_is_left`：0.3 秒后退的进程组等得到，等的时间不到 4 秒；不退的到点就返回 false，而且没被杀。
  - `pty::holder::tests::the_end_says_whether_what_ran_in_front_stayed`：`front_left` 进 end 记录；false 不写进文件。
- `cargo test -p rapp-term --lib`：1036 个过，2 个失败，都是沙箱造成的，和这次的改动无关：`pty::reply::tests::a_say_for_the_prompt_waits_until_the_shell_reads_keys`（沙箱里 `openpty` 返回 -1）、`pty::saved::tests::boot_time_is_in_the_past`（沙箱里读不到开机时间）。
- **复现测试变绿没有，要看 zsh-3。** pty 测试沙箱里开不了。
- 没写「不理挂断的服务 → serve 记 warn」的集成测试：它也要开 pty，等 8 秒，先等 B 变绿再说。

### 门禁（这台 Mac，沙箱里）

- `cargo clippy --workspace --all-targets -- -D warnings`：干净。
- Windows 交叉：`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --exclude rapp-relay --exclude rapp-host-linux --exclude rapp-client-gtk --exclude rapp-hub-ffi -- -D warnings`：干净（`front.rs` 里 Windows 那一段编过了）。

### 没提交，要在沙箱外做

**这一份 session 提交不了**：沙箱不让写这个 worktree 的 git 元数据（`git commit` 报 `.git/worktrees/port-clash/index.lock: Operation not permitted`）。改动都在 worktree 里，没提交。提交信息已经写好。在沙箱外（zsh-3 或东家自己的终端）按顺序跑：

```
cd /Users/bruce/git/rapp/.claude/worktrees/port-clash
git add rust/term/src/pty/front.rs rust/term/src/pty/holder.rs rust/term/src/pty/mod.rs rust/term/src/pty/saved.rs rust/term/src/serve.rs rust/term/src/serve/commands.rs rust/term/src/serve/commands/restart.rs
git commit -F /Users/bruce/rapp/agent/250068177/crew/port-clash-fix-commit-msg.txt
git add tasks/port-clash-report-2026-12-31.md
git commit -F /Users/bruce/rapp/agent/250068177/crew/port-clash-report-commit-msg.txt
git bundle create /Users/bruce/rapp/agent/250068177/crew/port-clash-2.bundle 5f461864a..fix/port-clash
```

### 给 zsh-3 的命令

`zsh /Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-3.sh 2>&1 | tee /Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-3.out`

只跑测试，提交前提交后都能跑。B 是复现测试，修好了应当 ok（日志是 bound、hup、bound，没有 in use）。C 是原有常驻重开的对照。E 是 `--test serve` 全量。F 是 `--test pty` 全量：结束终端现在会多等前台的程序，看有没有因为等太久而超时变红的。G 是沙箱里跑不了的那两条单测。

### 给老庇的（Windows）

上面的 bundle 打好以后：

```
git fetch <bundle 路径> fix/port-clash:fix/port-clash
git checkout fix/port-clash
scripts/check-windows.ps1
```

要看的：`win_run`、`win_serve` 这几组测试过不过；结束一个在跑服务的终端以后，服务是不是先退、终端再消失。

### 还没解决的

- 复现测试变绿没有、pty 全量过不过：等 zsh-3 跑第三份脚本。
- 没提交，也就还没有 bundle：等沙箱外跑上面那几行。
- Windows 门禁：等老庇。
- 第 3、4 条里借端口占号的那一条，还在等第一份脚本（`fb-ports-zsh3.sh`）的输出，这一轮没碰。
- **没合进 main**（任务单写了今天不合），没推送，没发版。

## 第 3 轮（2026-12-31，zsh-3 跑了第三份脚本以后）

zsh-3 替我提交了第 2 轮：代码 8f7de72a6，报告 66e03b588。第三份脚本的结果（全文 `fb-ports-zsh3-3.out`）：B 还是红的，但换了地方；C 3/0；E `--test serve` 全量 177 过 40 挂；F `--test pty` 66/0；G 单测 1038/0。

### 1. B 挂在 `serve.rs:4640`：等的是 holder，是测试的时限跟不上修法，不是修法等错了

- 4640 是 `gone_within`，由 `take_away` 调用。`take_away` 给常驻终端的 **holder** 发 SIGTERM（模拟关机），再等 **holder 的 pid** 没了，只给 5 秒。
- 改了以后，holder 要等前台的服务退了才退。测试里的服务 `portd` 收到挂断以后要 6 秒才退，所以 holder 大约 6 秒以后才走，5 秒的时限先到了。修法之前 holder 1 秒内就退，所以这一步以前能过。
- **等的是 `portd`，不是 `cat`。** `cat` 收到挂断马上就退，等它不会超过 5 秒；能超过 5 秒，说明等的正是那个要 6 秒才退的服务。失败信息里的「窗口标题 ~ · cat」是测试里另一个窗口 `boss`（它跑的是 `cat`），不是常驻终端。另外，holder 只记 pty 前台那个进程组，shell 自己在前台时不记（`front::other`），所以 shell 停在提示符时什么都不等。
- **改测试，不改修法**（新的提交）：加了 `take_away_within(w, id, most)`，`take_away` 还是 5 秒，别的测试不变。复现测试给 15 秒（6 秒退出 + 最多 8 秒的等待 + 余量），**并且要求 holder 至少等了 5 秒**才退，证明它确实在等前台的服务；等不到就说「the holder did not wait for the server in front」。后面检查重开撞不撞端口的那一步照旧。
- 沙箱里 `cargo clippy -p rapp-term --tests -- -D warnings` 干净。pty 测试还是要 zsh-3 跑。

### 2. E 的 40 条：先比基线

挂的地方大多是 `common/pty.rs:95`（`openpty().unwrap()`，打不开新的 pty）和 `common/pty.rs:256`（`wait_status`：终端没起来），其余是 `serve.rs:5680`（open 没成功）、`6119`（没回来）、`2134`、`1202`、`1271`、`4829`、`4888`、`5006`。打不开 pty，说明 pty 或文件描述符用光了。这和并发数、`ulimit -n` 有关，也可能是结束终端多等前台程序，让 pty 占得更久。

这一轮还分不清是哪一种，所以写了第四份脚本：同样条件（`ulimit -n 4096`、`RUST_TEST_THREADS=4`），**先在本机 main（e5f5792bf，没有我的改动）跑一遍，再在分支跑一遍**，一个跑完再跑另一个。脚本列出两边各挂了哪些、挂在哪一行、开始和结束时 `/dev/ttys*` 有几个，再列出「只在分支上挂的」，把这几个用 `RUST_TEST_THREADS=1` 单跑一遍。

我的判断，等对照来验：分支只在**前台的程序挂断以后还不退**时才多等。测试里前台跑的大多是 `cat`、`sh -c`、假的 AI 命令，收到挂断都会马上退，所以应当不会让 pty 占久。对照里两边挂的差不多，就是并发和 fd 的问题，和这次的改动无关；只在分支上挂、单跑也挂的，就是我的问题，我再看。

### 给 zsh-3 的

先提交（测试改动和这一节报告；报告在 worktree 里已经更新好了）：

```
cd /Users/bruce/git/rapp/.claude/worktrees/port-clash
git add rust/term/tests/serve.rs tasks/port-clash-report-2026-12-31.md
git commit -F /Users/bruce/rapp/agent/250068177/crew/port-clash-test-commit-msg.txt
```

再跑对照（main 那份要在 `/private/tmp/claude-501/pc-main` 临时建一个 detached worktree，用自己的 target 目录，所以要整编一遍；跑完脚本自己删掉那个 worktree）：

`zsh /Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-4.sh 2>&1 | tee /Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-4.out`

每一边的全文在 `/Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-4/`。

### 给老庇的

**先不发**（森·太一说的）。等 B 绿了、E 的对照分清了，再重打 bundle：`git bundle create /Users/bruce/rapp/agent/250068177/crew/port-clash-2.bundle 5f461864a..fix/port-clash`。

### 还没解决的

- B 改了时限以后绿不绿、E 是不是我的改动造成的：等第四份脚本。
- Windows 门禁：bundle 暂不发。
- **没合进 main**，没推送，没发版。

## 第 4 轮结果（2026-12-31，zsh-3 跑 fb-ports-zsh3-4.sh、老庇跑 Windows 门禁；森·太一补记）

- **复现测试 B 绿了**：`a_kept_server_slow_to_stop_has_its_port_back_when_it_comes_again` 1/1 过（13.21s），holder 等了 6.06 秒才退，服务写的是 ["bound","hup","bound"]，没有 in use。全文 /Users/bruce/rapp/agent/250068177/crew/fb-ports-zsh3-4.out。
- **serve 那 40 条不是这次改的**：同样条件（ulimit -n 4096、RUST_TEST_THREADS=4、kern.tty.ptmx_max=511）下，main（e5f5792bf）serve 全量 215 过 1 挂，分支（52f811407）216 过 1 挂，挂的是同一条本机固有的 serve.rs:5006；只在分支上挂的 0 条。第 3 份脚本那 40 条是没设 fd 上限和并发数、pty 用光了。
- **Windows 门禁过了**（老庇，52f811407）：rapp-term --lib 878/878、win_fg 4/4、win_local 8/8、win_run 11/11、win_serve 4/4，hub_ports / share_kind / share_lease / share_numbers / share_set 全 0 失败，workspace clippy 0 告警，flutter analyze 0 问题；全量 check-windows.ps1 剩下的失败是既有 Idle 并发和环境基线。实机 ConPTY：结束一个跑 python HTTP 服务的终端，服务 49ms 退出并放掉端口，rapp-term 139ms 后退出、删 .port 文件（exit 0），服务先退、终端后消失。报告 port-clash-win/report-windows.md。
- **还没合进 main**：等东家一句话。
