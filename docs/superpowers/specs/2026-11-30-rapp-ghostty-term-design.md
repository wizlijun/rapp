# 文本终端支持 macOS 上的 Ghostty

2026-11-30。改的是文本终端规格 `2026-11-16-rapp-text-terminal-design.md` 和入口规格 `2026-11-16-rapp-term-entry-design.md` §2.3（终端 app）。

## 1. 为什么

用户要求文本终端支持 Ghostty。Linux 上已经支持（`LINUX_APPS` 里有 `ghostty`，走 `-e` 开新窗口）。macOS 上被控端只认 Terminal 和 iTerm（`rust/term/src/pty/launch.rs` 的 `known` / `launchers`），Ghostty 只能「只能用画面看」。

目标：在 macOS 被控端上，Ghostty 和 Terminal 一样好用。

- 新建：第一个开新窗口，之后的（⌘T、新建、恢复）开成标签页，开在来源终端或 rApp 开过的窗口旁边。
- 「在被控端打开」（`front`）能把那个标签页调到最前。
- macOS 要问「允许 rApp 控制 Ghostty」时，立刻在那台 Mac 上弹授权，远端提示去 Mac 上点，和 Terminal 现在一样。

非目标：

- iTerm 的标签页和 front（以后再说）。
- Ghostty 自带的 shell 集成（shell 由 `rapp-term run` 起，Ghostty 不注入）。
- 窗口跟随主控台大小（ESC[8t）：Ghostty 不支持，和 Linux 一样退回缩放显示，不提示（term-fit 规格 §5 已写）。
- 协议改动：不改 wire 协议。

反目标（做出来也算失败）：

- 远端点新建后，Mac 上弹出一个远端点不到的框，新建卡住。
- 新建一次开出两个终端（脚本超时后又补开窗口）。

## 2. 做法（已定：B）

| | 做法 | 取舍 |
|---|---|---|
| A | `open -na Ghostty --args -e /bin/sh <file>` | 一行；每个终端一个独立 Ghostty 进程和 Dock 图标；可能弹「允许 Ghostty 执行」框，远端点不到。否决 |
| **B** | AppleScript（Ghostty ≥ 1.3 有，1.4 加了 terminal 的 `tty` / `pid`） | 能开标签页、能按 tty 找到并调到前面；只要「控制 Ghostty」一个授权（Terminal 还要 System Events，因为它没有新建标签页命令）。要求 Ghostty ≥ 1.4 |
| C | B + iTerm 补齐 | 一致，工作量翻倍；需求没提 iTerm |

用户选 B（2026-11-30）。

## 3. Ghostty 的 AppleScript（官方文档 + sdef，未在本机验证）

- 层级 application → windows → tabs → terminals。
- terminal：`id`、`name`、`working directory`、`pid`、`tty`（1.4）。
- `new window with configuration cfg`，`new tab in w with configuration cfg`，`focus t`（带窗口到最前），`select tab`，`activate window`，`input text "…" to t`。
- `new surface configuration` 字段：`command`、`initial input`、`initial working directory`、`wait after command`、`environment variables`、`font size`。
- `macos-applescript = false` 可关掉；受 macOS 自动化授权保护。

## 4. 设计

### 4.1 能不能列为可选终端 app

`launchers()` 在 macOS 上：Ghostty 装了、版本 ≥ 1.4、没被 `macos-applescript = false` 关掉（关掉的情况如果查不到就不查，脚本失败时按 4.5 报错）才列出 `"Ghostty"`。`known()` 的 macOS 白名单加 `"Ghostty"`。

- 找 app 和读版本：按 bundle id `com.mitchellh.ghostty` 找到 .app，读 Info.plist 的 `CFBundleShortVersionString`。不能为了读版本去启动 Ghostty。具体用什么调用【实现者定】。
- 版本低于 1.4：不列，主控台照旧把它算在「只能用画面看」里。

主控台的「终端 app」选项来自 `launchers`，不用改就会多出 Ghostty。

### 4.2 新建：标签页优先

和 Terminal 的 `TERMINAL_TAB` 同一套结果约定（`tab` 才算开了；超时算 `Unsure`，不能再补开窗口）。

脚本 `GHOSTTY_TAB`，参数：要跑的文件、来源 tty、rApp 开过的终端的 tty 列表。

1. Ghostty 没在跑 → 返回 `none`（走 4.3 开窗口）。
2. 有来源 tty：找 `tty` 等于它的 terminal，取它所在的窗口。
3. 没有：找 tty 在列表里的 terminal 的窗口（代替 Terminal 脚本里按 `rapp-term` 进程名找，因为 Ghostty 的 `pid` 只是前台进程）。tty 列表由 serve 从活着的 pty 会话里取。
4. 都没有 → `none`。
5. `new tab in w with configuration cfg`，返回 `tab`。

### 4.3 新建：开窗口

Ghostty 在跑：`new window with configuration cfg`。没在跑：要先启动它，启动时 Ghostty 会自己开一个默认窗口（还要看它「恢复上次窗口」的设置），怎么避免多一个空窗口由探查定（§6 第 4 条）。

### 4.4 cfg 怎么跑起 `rapp-term run`

首选 `command` = `/bin/sh '<file>'`（不经过用户的 shell）。如果探查发现 `command` 会弹「允许 Ghostty 执行」框，改用 `initial input` = ` exec /bin/sh '<file>'` 加回车，和 Terminal 的 `do script` 一样（开头空格不进历史）。文件路径一律 `quoted form`，不拼 peer 给的字符串。

### 4.5 授权

`consent.rs` 现在只认 Terminal + System Events。改成按 app：

- Terminal：照旧（Terminal、System Events）。
- Ghostty：只有 `com.mitchellh.ghostty`。

Ghostty 没在跑时 macOS 答 `procNotFound`，问不出来；而 4.3 开窗口一定会和 Ghostty 说话。所以 Ghostty 没在跑时先启动它（不抢焦点）再问，具体由探查定。

报错文字：被控端现在的 `ASKING` / `NO_ANSWER` 写死 Terminal，主控台 `MainState.isConsentAsk` 认 `whether rApp may control Terminal`。改成：

- 被控端按 app 写名字：`… whether rApp may control Ghostty …`；Terminal 的文字不变。
- 主控台认 `whether rApp may control `（不带 app 名），提示里写对应的 app 名。
- 旧主控台连新被控端开 Ghostty 遇到授权：看到的是原样英文报错，不是授权提示。可以接受。

### 4.6 调到前面（front）

`front` 现在不管终端开在哪个 app，一律跑 Terminal 脚本。要知道这个终端在哪个 app：

- holder 启动时读一次自己的 `TERM_PROGRAM`（Terminal 是 `Apple_Terminal`，Ghostty 是 `ghostty`，iTerm 是 `iTerm.app`），和 `tty` 一起放进 pty 状态。这是 holder 到 serve 的本机状态，不是 wire 协议。
- serve 的 `front` 按它选脚本：Ghostty 用 `GHOSTTY_FRONT`（找 `tty` 相等的 terminal，`focus`，`activate`，返回 `front`）；其他照旧。
- 读不到（旧 holder 还活着）：照旧按 Terminal 走。

授权和 Terminal 的 front 一样：先问，要问就返回 `Consent`，拒绝过就 `Denied`。

### 4.7 恢复

`restore` 按 `app` 一个一个开，走 4.2 / 4.3，不用另写。

## 5. 测试

- 两段脚本 `osacompile` 能编译（和 Terminal 的一样，macOS 才跑）。
- 结果解析：只有 `tab` / `front` 算成功，超时不补开。
- `known("Ghostty")` 在 macOS 上为真；版本判断：1.3.x 不列，1.4.0 列。
- holder 状态带上 `TERM_PROGRAM`，front 按它选脚本（用 `launch_with` 测试启动器）。
- testkit：`open_term` 带 `"app":"Ghostty"` 走通。
- 主控台：`isConsentAsk` 认 Ghostty 的文字，提示里写 Ghostty。

## 6. 探查结果（2026-11-30，本机 macOS 27，Ghostty 1.4.0 用 brew 装）

1. **sdef 对得上 §3。** terminal 有 `id`、`name`、`working directory`、`pid`、`tty`；`new surface configuration` 要写在 `tell application "Ghostty"` 里面，然后 `set command of cfg to …`。
2. **`command` 不弹「允许执行」。** `set command of cfg to "/bin/sh " & quoted form of f`，`new window` / `new tab in w` 都直接跑起来，路径带空格和单引号也对。所以用 `command`，不用 `initial input`。新开的 shell 里 `TERM_PROGRAM=ghostty`。
3. **按 tty 找得到。** `every terminal whose tty is "/dev/ttys037"` 在 application 层可用，找不到时是空列表（不报错）。拿到 terminal 后要找它的窗口，就遍历 windows → tabs → terminals 比 tty。`new tab in w` 开在同一个窗口里。`focus t` + `activate` 后，`frontmost` 为真，`front window` 的当前标签页就是 t。
4. **Ghostty 没在跑：** `open -ga Ghostty`（后台、不抢焦点）启动后**一个窗口都没有**，再 `new window` 只有 rApp 这一个窗口。直接 `tell application "Ghostty"` 也会启动它，但先用 `open -ga` 更稳（还能先问授权，见第 5 条）。
5. **授权：** Ghostty 没在跑时 `AEDeterminePermissionToAutomateTarget` 答 `-600`（procNotFound），问不出来；`open -ga Ghostty` 之后答 `-1744`（会问）或 `0`（已允许）。带 ask 时弹「“…”想要控制“Ghostty”」，和 Terminal 一样。所以：Ghostty 没在跑就先 `open -ga Ghostty`，等它跑起来（最多约 5 秒），再按 Terminal 的办法问。不需要 System Events。
6. **退出与恢复：**
   - 程序退出后，Ghostty 那一格停在「Process exited. Press any key to close the terminal.」，`wait after command = false` 也一样。和 Terminal 默认的「[进程已完成]」一样，不另处理。
   - 有程序在跑时退出 Ghostty，它会弹「确定退出吗」，和 Terminal 一样。
   - 默认 `window-save-state = default`，跟系统「退出 app 时关闭窗口」走（系统默认是关），不会自己恢复窗口，所以不会和 rApp 的恢复开成两份。用户自己设成 `always` 时，Ghostty 恢复的是普通 shell 窗口，rApp 的终端照样开成标签页，多出来的是用户自己的窗口，不处理。
   - 只关掉进程已退出的窗口时，Ghostty 不确认。

由此对 §4 的修正：

- §4.3：Ghostty 没在跑 → `open -ga Ghostty`，等它跑起来，再 `new window with configuration cfg`。在跑 → 直接 `new window`。新窗口和 Terminal 一样到最前（`activate`）。
- §4.4：用 `command`。
- §4.5：Ghostty 没在跑时先 `open -ga` 再问；只问 Ghostty。

## 7. 实机检查（合并后写进 `tasks/todo.md`）

1. 「终端 app」里出现 Ghostty（装了 1.4 才有；1.3 不出现）。
2. 选 Ghostty，新建：Ghostty 开一个窗口，主控台直接是它。
3. ⌘T：在同一个 Ghostty 窗口开标签页。
4. 「在被控端打开」：Ghostty 那个标签页到最前。
5. 第一次控制 Ghostty：Mac 上立刻弹授权，主控台提示去 Mac 上点；拒绝后提示去「系统设置 › 隐私与安全性 › 自动化」。
6. 重启被控端后恢复：多个终端开成 Ghostty 标签页，没有重复。
7. Terminal 照旧：新建、⌘T、front、授权都不变。
