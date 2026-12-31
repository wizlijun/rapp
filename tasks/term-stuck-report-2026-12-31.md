# fb-term-stuck 报告：文本终端偶尔因为权限卡住（东家 12-31 口述问题 4）

分支 `fix/term-stuck`（worktree `/Users/bruce/git/rapp/.claude/worktrees/term-stuck`，从本机 main 37895f661 拉出），5 个提交，最新 b39acd93d。**没有合进 main**，没推送，没发版。

## 一句话

还没找到实例，原因定不下来，所以**没改行为**。查的时候发现日志有两处缺口，卡住的那种情况很可能根本没留下记录。两处都补了诊断。东家机器上的日志写成了给 zsh-3 的只读脚本，输出还没回来。

## 1. 实例

**还没找到。** 东家机器上的日志按规矩不读，查日志的事写成了 zsh-3 脚本：

```
zsh /Users/bruce/rapp/agent/250068177/crew/fb-term-stuck-zsh3.sh 2>&1 | tee /Users/bruce/rapp/agent/250068177/crew/fb-term-stuck-zsh3.out
```

脚本只读这几处：service.log / hub.log（含 `.1`）、`~/Library/Logs/rapp`、系统 tccd 日志（`log show --last 3d`）、授权表（`sqlite3 -readonly`，没有完全磁盘访问权限会报错，报错就算了）、`rapp doctor`（doctor 会在数据目录写一个探测文件，随即删掉）。它不改设置，不重启服务，不往终端送字。

脚本查这些：
1. 日志盖到哪天（service.log 满 5 MB 就轮换，只留一份旧的，可能只盖几天）；
2. 每次服务启动时的版本，好看出事时装没装上那几个修复；
3. 开终端、恢复、接回、撤销清理没成的记录，按错误原文计数；
4. 每天开终端多少次、没成多少次；
5. 没成的那几分钟里和终端、授权有关的别的行；
6. tccd 有没有「不弹框直接拒」（`Policy disallows prompt`、缺 entitlement）；
7. 现在授权表里 rApp 能控制哪些 app（`auth_value` 2 是允许，0 是拒绝）。

**输出回来以后照下面这张表对，就知道是哪一种。** 错误原文和分支的对应关系是读代码定的（`rust/term/src/pty/launch.rs` 开头那几个常量，`rust/term/src/serve.rs` `wait_for`）：

| `result` 原文开头 | 是哪一种 |
|---|---|
| `macOS is asking on that Mac whether rApp may control …` | fix/term-consent：真弹了授权框，要去点 |
| `… needs permission on that Mac, but no prompt is on the screen …` | fix/term-consent-entitlement 一类：macOS 说要问，屏幕上却没框 |
| `a system dialog is up on that Mac (…)` | fix/term-system-dialog：系统框挡住了 |
| `rApp may not control Ghostty/iTerm/Terminal …` | fix/app-apple-events / fix/term-fallback：被拒了 |
| `Terminal/Ghostty/iTerm did not answer: … allow rApp …` | 脚本被掐，查下来权限缺 |
| `… did not answer in time: that Mac is busy …` | **第五种**：权限都在，机器太忙（12-08 23:54 那次就是） |
| `this account is not on the screen of that Mac …` | **第五种**：账户不在屏幕上（fix/term-offscreen-consent） |
| `terminal launcher did not respond within 5 s`、`the terminal window did not start in 10 s`、`could not open the terminal window` | **第五种**：和权限无关的启动失败、启动慢 |
| tccd 里有 `Policy disallows prompt` / `requires entitlement … missing` | 签名缺 entitlement，现在的包不该再有（见第 3 节） |

## 2. 根因

**还定不了，**没有实例。读代码排除了一件、发现了两件：

- **排除**：现在装的 0.15.303，签名缺 entitlement 这一种不会再有。`rapp`、`rapp-service`、`rapp-term` 三个都签了 `com.apple.security.automation.apple-events`（第 3 节实测）。只有 0.15.303 之前、修好以前的版本才会这样。zsh-3 脚本第 2、6 段能看出事时装的是哪一版、tccd 有没有这样拒过。
- **缺口 1**：从别的设备开终端，service.log 每次只记一行 `request`，写着 `result`。**开成了、只是等了很久的，只记 `ok`，没有耗时。** 各步耗时（`took`：看框 / 起窗口 / 等 shell）只在回给 GUI 的答复里，没进日志。东家说的「卡住」要是「等了很久才开出来」，日志里就看不见。（`rust/service/src/term.rs` `request`；`rust/service/src/peer.rs:536` `log_request`）
- **缺口 2（更大）**：**本机 app 自己开终端，service.log 里一行都没有。** ⌘T、「新建」、「恢复所选」、撤销清理在本机上走 IPC 的 `term_open` / `term_restore` / `term_clean_undo_app`（`gui/lib/ui/main_state.dart:7888` → `gui/lib/service_client.dart:1078` → `rust/service/src/ipc.rs` → `term::local`），这条路成了不记，失败也不记。东家在自己 Mac 上卡住的那几次，日志里很可能什么都没有。

**以前的测试为什么没抓到**：这几节修的都是「卡住时提示说对了没有」，测的是回给界面的话。没有一条测试看过日志里记没记、记得够不够，testkit 只断言了 `result == "ok"`。

**同类查了没有**：会开窗口的四种请求（开终端、恢复、接回、撤销清理）一起补了。`rapp term open` 这类命令行走 `term_cmd`，有它自己的记录，这次没动。

## 3. 这台 Mac 上做了的检查

装的是 0.15.303。不用点框就能做的，我自己做了：

- [x] 11-28 第 2 条：`codesign -d --entitlements -`。`rapp`、`rapp-service`、`rapp-term` 都有 `com.apple.security.automation.apple-events`。**过。**
- [x] 11-28 第 1 条里看得到的那一半：Info.plist 有 `NSAppleEventsUsageDescription`，写的是「新建文本终端时，在「终端」里开一个新标签页」。**过。**
- [x] 12-09 app-apple-events 签名那一条：主程序 `rapp` 有这条 entitlement（就是那次缺的）。**过。**
- 附带记一笔：`rapp-hub`、`rapp-host`、`rapp-daemon` 没有这条。11-28 第 3 条（rapp-host 拉起应用不多出授权框）要真机看，在下面第 4 步。

**要点系统框、要人操作的，写成步骤。** 下面几步会清掉 rApp 控制别的 app 的授权，做完要重新点「允许」。挑一段不急着用终端的时间做。另一台设备用 iPhone 或别的电脑都行。

1. 先记下现状：在「系统设置 › 隐私与安全性 › 自动化」里，看 rApp 下面列了哪些 app、各开没开。
2. **全新授权**（11-28 第 1 条，11-26 第 1、2、5 条）：在 zsh-3 跑 `tccutil reset AppleEvents com.rapphub.rapp`，再从另一台设备给这台 Mac 新建终端。
   - 1 秒内出提示「授权框」，并切到这台 Mac 的桌面；
   - 屏幕上弹「“rApp”想要控制“终端”」，理由那行写着开新标签页；
   - 点「允许」，可能连着两个（终端、System Events），再新建，开成新标签。
   - 本机给本机新建也做一次：只提示，不切桌面，框就在本机屏幕上。
3. **框还没点时连点新建**（11-26 第 3 条）：一直是同样的提示，不会堆出好几个框。
4. **拉起应用**（11-28 第 3 条）：打开应用菜单、共享一个没开着的应用的窗口，看会不会多弹授权框。
5. **点「不允许」**（11-26 第 4 条，11-28 第 4 条）：再 reset 一次，新建时点「不允许」，再新建。应该开成新窗口（不是标签），不卡；「到前面」提示去系统设置打开。
6. **恢复所选**（11-26 第 6 条）：在框还没点的时候点「恢复所选」，提示和切桌面同上。
7. **多屏**（11-26 第 7 条）：画面停在屏幕 2 时新建，不被切回主屏，提示「不在这块屏上就换一块屏看看」。
8. **系统框**（12-02 第 1–5 条）：rApp 的辅助功能开着，碰到授权框时，提示里带框里的原文和按钮名。关掉辅助功能再来一次，提示说「一个系统提示框」，照样切桌面。框点掉以后，刚才那个标签自己开出来，或者再按一次能开。开着一个不相干的系统框时新建，会被挡住，提示说出是哪个框，关掉后恢复。本机给本机，只提示，不切桌面。
9. **Ghostty**（12-09 第 1、2 条，term-fallback 实机 1、2）：终端 app 选 Ghostty，从另一台设备新建。弹「“rApp”想要控制“Ghostty”」，允许后开在 Ghostty 里，「终端」不用重新授权。在「自动化」里关掉 Ghostty 再新建，开在「终端」里，提示说明原因；再打开，回到 Ghostty。
10. 做完，按第 1 步记下的样子把「自动化」里的开关恢复。

哪条不过，记下是第几步、提示原文、等了几秒。装上本分支以后，service.log 里还会多一行带 `ms` 的记录（见第 4 节），一起看。

## 4. 改了什么

只加诊断，**不改行为**：
- 别的设备的 `open_term` / `restore_terms` / `resume_term` / `clean_undo`：`request` 行加 `ms`（整次花了多少毫秒）。开终端成了的，再加 `took`（`look` / `launch` / `run` / `all`，只留数字）；改开在「终端」里的，加 `instead_of`（原来要开的 app 名）。
- 本机 app 的 `term_open` / `term_restore` / `term_clean_undo_app`：新写一行 `"ev":"app_request"`，字段和 `request` 行一样：`op`（同名）、`app`、`from` 只记种类（`last` / `term`）、`keys` 只记个数、`ms`、`took`、`instead_of`、`result`。失败的记成 `warn`。
- 不记终端 id、名字、目录、key，也不记终端里的内容。单测里专门放了带 `secret` 的 id 和 key，确认它们进不了日志。
- 文件：`rust/service/src/term.rs`（`timed`、`local_logged`、`local_fields`）、`rust/service/src/ipc.rs`（三处改调 `local_logged`）、`rust/testkit/tests/term.rs`、`tasks/todo.md`（新加一节）。
- zsh-3 脚本也一起认 `app_request`，第 6b 段专找超过 5 秒的。要等东家装上带这次改动的版本才有。

## 5. 测试和门禁

- 新单测 2 条，先红后绿：`an_open_logs_how_long_it_took_in_numbers_only`、`the_apps_own_opens_are_logged_as_a_devices_are`。`instead_of` 那一条断言是和实现一起加的，没先看它红。
- testkit `--test term`：29 条全过。新加 3 处断言：本机 `app_request` 带 `ms`；远程 `open_term`、`restore_terms` 带 `ms`；`forget_terms` 不带。
- `cargo test -p rapp-service --no-fail-fast`：1730 过，2 败。两条都是沙箱造成的，和这次改动无关：`who::tests::this_device_has_a_process_table`（沙箱里跑不了 `ps`），`res::preview::tests::sips_reads_and_scales_a_bmp`（沙箱里 `sips` 退出码 70）。**要 zsh-3 在沙箱外重跑这两条**：
  `cd /Users/bruce/git/rapp/.claude/worktrees/term-stuck/rust && CARGO_TARGET_DIR=/tmp/claude-501/term-stuck-target cargo test -p rapp-service --lib -- who::tests::this_device_has_a_process_table res::preview::tests::sips_reads_and_scales_a_bmp`
- clippy `-D warnings`：Mac `--workspace --all-targets` 干净。Windows 交叉用 `x86_64-pc-windows-gnu`，排除表照 `check-windows.ps1`（relay、host-linux、client-gtk、hub-ffi），`--workspace --all-targets` 干净。`x86_64-pc-windows-msvc` 在这台 Mac 上编不过 `ring` 的 C 代码（找不到 `assert.h`），这是交叉编译环境的问题，不是代码的问题。
- `flutter analyze`：没有问题。这次没改 Dart，没跑 flutter test。
- 没跑 `cargo test --workspace` 全量，只改了 rapp-service。
- **Windows**：没改 `cfg(windows)` 的代码，改的是共用的 rapp-service。按 CLAUDE.md 这算 macOS 的改动，**不用先在 Windows 机器上过门禁**。
- 编译用的是 `/tmp/claude-501/term-stuck-target`：worktree 里的 `rust/target` 链到 `/Volumes/Build/cargo/term-stuck`，沙箱写不进去。

## 6. 自己定了的事（东家 08:47「全部做完，中途不用问我」）

- **不改行为**：没有实例、没有日志能证明是哪一种，四个老修复的逻辑一律不动。依据：任务单「先有证据，再改」。
- **诊断只加这两处**：都是读代码能证实的缺口（第 2 节），记的都是状态和原因，不记内容。
- **Windows 门禁不挡合并**：没有 `cfg(windows)` 改动，windows-gnu 交叉 clippy 已过。
- **授权清零那几步不由我做**：`tccutil reset` 会清掉东家已经给过的授权，还得有人点框。写成了第 3 节的步骤，不自己点。

## 7. 没解决的

- 实例和根因：等 zsh-3 的输出（`fb-term-stuck-zsh3.out`），按第 1 节的表对。
  - 对上前四种之一：看那一节的修复在事时的版本里有没有，有了还出，就照那条原文复现、先写会失败的测试再改。
  - 是「太忙」或者「账户不在屏幕上」：那是第五种，不是权限，提示应当已经说对了，要看提示有没有被当成权限问题。
  - 日志里一条都没有：多半是本机开的（缺口 2）。装上本分支以后再出现，就有记录了。
- 第 3 节的真机步骤。
- 别的 Mac 上卡住的，记在那台 Mac 自己的 service.log 里。这台没有实例的话，同一个脚本要在那台上也跑一遍。
- 沙箱里没过的两条测试，要 zsh-3 重跑。

## 8. 要东家答的

只有一题，不答也不挡别的：

1. 最近一次卡住，是在哪台设备上点的新建、要开在哪台电脑上？
   - 1）在这台 Mac 上给它自己开（⌘T、「新建」、「恢复所选」）
   - 2）在 iPhone / 别的电脑上给这台 Mac 开
   - 3）给别的 Mac 开（请说是哪台，脚本要在那台上也跑一遍）
   - 4）记不清了，就等下次：装上本分支以后，日志里会有记录

## 分支

`fix/term-stuck`。**没有合进 main**，等东家点头再合。
