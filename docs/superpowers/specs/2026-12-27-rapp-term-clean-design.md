# 一键清理空终端（term-clean）设计

日期：2026-12-27　分支：`feat/term-clean`　状态：东家点头的设计，按此实现

## 1 意图（东家原话）

> 还需要一个清理terminal的功能，很多临时推出的terminal或断开过的终端，会积累很多，需要有一键清理动作，把没有在工作的空终端一次性关闭，暂时不处理应用app

> 清理cli 可以由host安排资源清理时自己调用

森·太一给了设计。东家对「AI 停着等输入、很久没动的算不算空」选 A：**不算**。

## 2 目标

- 一个动作关掉这台设备上所有「空」终端，恢复框里断开过的一并拿掉。
- 东家在电脑和手机的终端列表上按；Host 做资源清理时用命令行自己清。
- 清错了能找回：关掉的按原编号、原目录重开 shell；拿掉的放回恢复框。
- 不删任何记录：关掉的进历史，拿掉的照旧在历史和归档里。

## 3 不做的

- 应用（`rapp app`、串流的桌面、app 窗口）一概不管。
- 不删记录文件、历史、归档。
- 不清别的设备的终端给 Host 用：Host 只清本机。
- 不改 `rapp term end` 的规矩：不是你开的终端，`end` 照旧报 5。

## 4 什么算空

### 4.1 活着的终端

同时满足下面每一条才算空：

1. 状态是 `idle`（开了以后一直没跑过东西）或 `done`（跑过的程序已经退出，回到了 shell）。没有状态的（shell 没装 rApp 的钩子）不算。
2. 在前台的是这个终端自己的 shell（`shell: true`，程序名是 zsh、bash、fish、sh、dash、ksh、tcsh、csh、cmd、powershell、pwsh 之一）。
3. shell 停在空的提示符上：`prompt` 不是 `false`（打了半行字的不算）。
4. shell 没在等人（没有 `need`），终端上没有 rApp 的确认卡（门禁在等东家点头）。
5. **没人连着**（`viewers` 为 0）。查过了：`viewers` 是 app 里打开着这个终端会话的连接数（总览、手机列表不占，只有打开的会话、标签页、布局格子占）。有人连着就不算空。【小弟定：这就是任务里问的「有人连着」的信号】
6. **3 分钟内没动过**：最后一次输出和最后一次输入都在 3 分钟以前。刚开的、刚用完的留着，免得 Host 清掉东家刚开、正要用的终端。【小弟定：3 分钟】
7. 不是下面 4.3 里任何一种。

为什么算空，分两种说法：

| 代号 | 中文 | English |
|---|---|---|
| `idle` | 只开着 shell，没跑过程序 | Only a shell, nothing ever ran |
| `done` | 程序已经退出，只剩 shell | The program has exited; only the shell is left |

### 4.2 恢复框里的

恢复框（「恢复终端」）列出的断开过的终端，都算，除了：

- 常驻的、交给 Host 接管的（它们由 rApp 自己重开）；
- 正在恢复、接回中的。

代号 `saved`：「断开过，在恢复框里」/ Disconnected, waiting in the restore list。

处理办法和点「清掉」一样（`forget`：快照上记 `cleared`）：从恢复框拿掉，记录照旧留在历史和归档里，以后还能找回、接上。

### 4.3 永远不清的

- AI 停着等输入的：状态 `done`，前台是 claude、codex、agy、opencode、dsh-tui、gemini 这类程序。不管多久没动（东家选 A）。4.1 第 2 条已经挡住：前台不是 shell。
- 常驻的、交给 Host 接管的、Host 自己的终端。
- 正在干活的（`working`）、在等东家点头或回答的（`blocked`，或终端上有 rApp 的确认卡）。
- **还没收回的小弟**：开它的终端还活着，就留给开它的那个用 `rapp term end --used` 收。Host 重开过、编号换了的，按名字认：开它的终端名字和现在 Host 终端的名字一样，也算 Host 的小弟。开它的终端在别的设备上，也不清（这里看不出那边还在不在）。【小弟定：不只 Host，任何还活着的终端开的都不清；开它的已经没了、又不是 Host 的，按东家的终端算】
- 运行 `rapp term clean` 的那个终端自己。
- 老版本的 rapp-term 开的终端（没有编号，结束不了）。

## 5 谁能清

| 谁 | `--dry-run`（只列） | 真关 |
|---|---|---|
| 东家在 app 里按（已配对、不是访客） | 能 | 能，本机和别的设备都行 |
| 本机 app 经服务 IPC 按（`term_clean_app`，发命令的进程不在 rApp 终端里） | 能 | 能，只清本机 |
| 本机的 Host 终端 | 能 | 能，只清本机 |
| 东家开的终端里运行的命令（开它的是人） | 能 | 能，只清本机 |
| rApp 终端以外的进程（普通终端窗口里的人） | 能 | 能，只清本机 |
| 小弟（开它的是另一个终端） | 能 | 不能：`only host`，退出码 5 |
| 命令行对别的设备 | 能 | 不能：`far clean`，退出码 5；去 app 里按，或让那台的 Host 清 |
| 访客 | 不能 | 不能 |

- 「不是你开的终端不能结束（退出码 5）」这条只对 clean、只对 4.1 算空的放开。`rapp term end` 对东家的终端照旧报 5。【小弟定：小弟不能清；人开的终端里跑的命令当东家本人算，和门禁按「不是 Host 的」算一致】
- 命令行看不出是人还是 AI 在敲，所以别的设备只能 `--dry-run`；真关别的设备要东家在 app 里亲手确认。【小弟定】

## 6 命令行

```
rapp term clean [<设备>] [--dry-run] [--json]
rapp term clean --undo <编号>… [--json]
```

- 不带 `--dry-run` 就直接关，不再问：Host 清理时不用东家逐个确认。
- 输出每行一个，用 Tab 分开：编号（`rapp term hist` 的第 1 列）、名字、为什么算空、找回用的命令。
  ```
  1796734500T00	临时	只开着 shell，没跑过程序	rapp term clean --undo 1796734500T00
  ```
- 一个都没有：打印「没有空终端」，退出码 0。
- `--dry-run` 时末尾在 stderr 加一行「只列出，没有关」。
- `--json`：`{"ok":true,"closed":[…],"forgot":[…],"skipped":[…]}`，每项 `{"key","id","name","why"}`；`--dry-run` 时键名是 `terms` 和 `saved`。
- **找回用的命令是 `rapp term clean --undo <编号>`**。【小弟定，理由】现有的命令接不回来：`rapp term resume` 只认开它的那个终端（东家开的终端，Host 和东家的 shell 都会报 5）；`rapp term restore` 不认已经「清掉」的。所以加 `--undo`：
  - 只认 clean 自己关掉、拿掉的编号（记在 `term/cleaned.json`）；别的编号报「不是清理关掉的」。
  - 关掉的：按原编号、原目录重开 shell，什么命令都不预先打。
  - 拿掉的：放回恢复框（去掉 `cleared`）。
  - 谁能 `--undo` 和谁能清一样（第 5 节）。
  - `cleaned.json` 留 30 天、最多 500 条，旧的先去掉。这只是「哪些编号是清理关的」，删了不影响历史。
- 退出码：`only host`、`far clean` 是 5；`not cleaned` 是 1；其余照现有的。

## 7 界面

### 7.1 在哪按

- **电脑，本机那一组**：组头「新建」旁边加「清理」(Clean up)。
- **电脑，别的设备**：设备那一列标题的「⋯」菜单里加「清理空终端」(Clean up empty terminals)。
- **手机**：设备列表里每台设备那一行的右边加「清理」。
- 只在这台设备的 rApp 认得清理时显示（终端列表里带 `clean: true`）；老版本不显示。
- 本机那一组走服务 IPC（`term_clean_app`、`term_clean_undo_app`，和「退出」本机终端走的 `term_close` 一样）；别的设备走 hub（`clean_terms`、`clean_undo`）。IPC 这两条只认 rApp 终端以外的进程，在 rApp 终端里跑的命令发来就回 `only person`，免得小弟冒充 app。【小弟定】

### 7.2 按下以后

1. 先问一遍这台设备（只列不关）。
2. 一个都没有：提示「没有空终端」(No empty terminals)。
3. 有：弹一张单子，标题「关掉 N 个空终端？」(Close N empty terminals?)，每个一行：名字、为什么算空。按钮「取消」「关掉」。默认在「取消」上。【小弟定：单子不带勾选，全关或不关；不对就取消】
4. 东家点「关掉」才关：只关单子上的；关的那一刻再看一遍，已经不空的跳过。
5. 关完底部出一条「关掉了 N 个空终端」(Closed N empty terminals)，带「撤销」(Undo)，5 秒后消失。跳过了的加一句「M 个刚有动静，留着」。
6. 点「撤销」：把刚关的按原编号、原目录重开 shell，拿掉的放回恢复框。和 `--undo` 走同一条路。5 秒过了，还能用命令行 `--undo`，或在「结束了的」里接回。

## 8 Host

- Host 做资源清理时（终端太多、内存紧、东家说清一下）直接跑 `rapp term clean`，先 `--dry-run` 看一眼。范围和东家按按钮一样：东家自己开的空终端也算。
- 清完给东家发一条（`rapp host emit term-clean '…'`）：关了哪几个、为什么算空、要接回用哪条命令。
- 技能改 `integrations/host/rapp-host-patrol.md`：加「清理空终端」一节；「规矩」里「不结束不是自己开的终端」补一句「清理空终端除外」。技能源在仓库里随版本发，不动 Host 目录里的副本。

## 9 审计

每次真关了、拿掉了东西，记一行到 `local/audit/<日期>.jsonl`（`rapp audit` 能看）：

- `via`: `clean`；`who`: `person`（app 里按的，带 `device`）或 `term`（命令，带 `caller`）；Host 调的带 `host: true`；
- `targets`：关掉、拿掉的每一个（编号、名字）——`Line` 新加的字段；
- `decision`: `closed`；`text`：一句话「关掉 2 个、拿掉 1 个」。

撤销也记一行：`via` `clean_undo`，`decision` `reopened`。服务的终端操作记录（`term-log`）照现有的写法多一种 `clean`。

## 10 Windows

同一套：终端列表、clean、撤销都走 rapp-term serve 里不分平台的那部分（列状态、`end`、`forget`、`--restore` 重开）。差别：Windows 开窗还没有 `--bare`（kept-restart §8，boot-resume 在补），撤销重开时会把上一条命令打在提示符上、不运行；boot-resume 合进来以后就和 Mac 一样。

## 11 和别的分支

- `feat/boot-resume` 也改 `rust/term` 的 serve、恢复相关的代码。本分支只加新的请求（`clean`、`clean_undo`）、新文件 `serve/clean.rs`，`serve.rs` 只在 `Req` 和分发里各加一段、`NewTerm` 不动。boot-resume 开机接回的范围是「没在恢复框里清掉的」，clean 拿掉的正好不会被开机接回。
- 撤销重开用的是 `resume` 那条路（`resume_key`），加一个「不预先打命令」的开关。

## 12 小弟定的（汇总）

1. 「有人连着」= `viewers > 0`，有就不算空。
2. 3 分钟内有输出或有输入的不算空。
3. 任何还活着的终端开的终端都不清；开它的在别的设备上也不清；Host 重开换号后按名字认。
4. 小弟不能清（`only host`，5）；人开的终端、rApp 以外的进程当东家算。
5. 命令行对别的设备只能 `--dry-run`（`far clean`，5）。
6. 找回用新加的 `rapp term clean --undo <编号>`，`cleaned.json` 留 30 天、最多 500 条。
7. 撤销重开不预先打命令（Windows 暂时会打上、不运行）。
8. 单子不带勾选；关的那一刻再看一遍，不空了就跳过。
9. 界面按钮只在设备认得清理时显示。
10. 审计 `Line` 加 `targets` 字段。
