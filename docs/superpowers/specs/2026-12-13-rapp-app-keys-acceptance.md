# rapp app 第二期第一段：清空、按键的真机验收（2026-12-13）

规格 `docs/superpowers/specs/2026-12-13-rapp-app-keys-design.md` §7，计划 `docs/superpowers/plans/2026-12-13-rapp-app-keys.md` Task 8。真机验收由主会话做；这份清单写好时一项都还没测。

## 怎么测

两种办法选一种，都在 rApp 的一个终端里跑（`clear`、`key` 不在 rApp 的终端里会回 5）：

- **发版前**：用本分支编出来的 `rapp`、服务、`rapp-term` 和 release 版 `rapp-host`，在临时数据目录里起一套，办法照 `rust/testkit/tests/app_real.rs`（手动跑的 `#[ignore]` 测试；它现在只走 `ls`、`send`、`wait`、`read`，`clear`、`key` 在同样起好的一套里手动跑）。卡片由测试自己回答时，记下这一点。
- **合并发版后**：用装好的 rApp。

```
cd rust && RAPP_REAL_HOST=<rapp-host> RAPP_REAL_ACTIONS=<gui/assets/app_actions.json> RAPP_REAL_APP=<app> RAPP_REAL_CHAT=<对话> RAPP_REAL_TEXT='…' nice -n 19 cargo test -p rapp-testkit --test app_real -- --ignored --nocapture
```

三个 app 各用一个试验对话：

- Claude：「ACC-2 回复测试」
- Antigravity：「rapp-probe」
- Grok Bot：它的试验对话。额度用完（界面写着 Monthly spend limit reached）时，这一项记下来另测，不算失败。

「Host 留下的字」的造法：`rapp app send <app> --chat <对话> '<一句话>'`，在它往框里写字时动一下鼠标，回 10，框里留下半截或整句。之后各项都从这一步开始。

## 结果

编号照规格 §7（第 7 项放在最后）。结果列空着，测的时候填。

| 项 | 命令 | 要看到的结果 | 结果 |
| --- | --- | --- | --- |
| 1 | `send` 中途动鼠标造出 Host 留下的字（回 10），再 `rapp app clear <app> --chat <对话>`；三个 app 各 3 次 | 0「清掉了 N 个字」，框空了 | |
| 2 | 手动在框里打几个字，再分别跑 `clear`、`rapp app key <app> --chat <对话> delete`、`rapp app key <app> --chat <对话> enter` | 三个都回 2「框里不是你留下的字…」，框里的字一个没少，回车没按 | |
| 3 | 留下字后直接 `send` 一句新话 | 0，对话里只有新话，没有旧的半截 | |
| 4 | 留下字后 `key … delete,delete`；接着 `clear` | `key` 回 0「按了 2 个键，输入框里还有 M 个字」，框里少了最后两个字；`clear` 仍回 0 | |
| 5 | 留下字后 `key … enter`；点允许；再 `wait`、`read` | Claude、Antigravity 第一次出卡（按钮「允许使用」），Grok Bot 每次出卡（按钮「允许发送」）；卡片上是框里的字；点允许后 0「…发出去了」；`wait`、`read` 取回回复 | |
| 6 | 留下字后一次按几个键（比如 `key … delete,delete,delete,delete`），中途动鼠标 | 10，说明里写按到了第几个、前面按了几个 | |
| 8 | 留下字后 `key … enter`，卡片出来后、点允许前手动改框里的字，再点允许；之后重跑 `key … enter` | 2「框里的字变了，没按回车」，回车没按 | |
| 9 | Claude 窗口最小化，框里有 Host 留下的字，`key … delete` | 还原、激活一次再切回，删掉一个字，最后又最小化；前台 app 没变 | |
| 7 | 前台是别的 app（比如 Finder）时 `key … delete` | 前台不变，键只落在目标 app 的输入框 | |

## 另外要真机定的

- **设空值能不能清干净**（规格 §9）：Claude、Grok Bot 上 `clear` 设空值后框是不是真的空了。清不干净就要补删除键，这时回到计划 Task 3，先加一个测试再改。
- **回车是不是发送**：三个 app 上，框里有字时按回车，是发出去，还是换行。
- **记录**：`local/app-log` 里，`clear` 两端都有清掉的原文；`key` 只在 app 所在设备有按之前、之后框里的字；服务日志里没有一个字的正文。


## 2026-12-13 真机结果（执行层，直接调 `rapp-host app`；卡片那一步在服务的端到端测试里测过，真机要等发版）

| app | 结果 |
| --- | --- |
| Claude（「ACC-2 回复测试」） | 删两个字对；删完回车发出，wait/read 取回 OK-101；清空 Host 的字对；框里是别人的字时 clear、delete、esc 都回 2，字没动；空框 Esc 对；留下字后 send 先清后发，取回 OK-103；前台是 Finder 时按键，前台不变 |
| Grok Bot（「test」） | 第一次：后台删除键不进框（停下回 13，没动别的）→ 改成设值删字；改后删两个字、清空都对 |
| Claude（改后） | 设值删字 + 回车改成按发送按钮：发出，取回 OK-110 |
| Antigravity | 没测完：测试时它停在东家的对话上、正在干活（Agent working 二十多分钟），不切对话、不再动 |
| Antigravity（「rapp-probe」，装好的 0.15.222，空框） | clear 0（already）、esc 0、delete 0（keysPressed 0）、enter 2「输入框是空的」、send 出卡后发出、wait/read 取回 OK-121；和另一个终端同时跑时一次 delete 回 3（单独重跑 0） |

没测到：窗口最小化时按键（这台 Mac 上的探针工具最小化不了 Claude、Grok 的窗口；只有自动测试）；Antigravity 的删除和按发送按钮；Grok 的回车（当月额度用完）。

事故：测 Antigravity 前没先核对对话名，探针工具往东家的对话「Silicon-Based Human Vs Hu...」输入框里打了一段测试字（没发出去），随后按 27 次删除；按 Antigravity 的读法框里已空，已通过 Host 告诉东家去看一眼。以后放测试字之前先用 `peek` 核对对话名和空框。
