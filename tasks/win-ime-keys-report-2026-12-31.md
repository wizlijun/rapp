# 报告：问题 3，Windows 上的输入法快捷键（fb-win-ime）

**分支 `fix/win-ime-keys`**（worktree `.claude/worktrees/win-ime-keys`）。它从 `docs/win-ime-keys` 拉出来，包含那个分支的全部提交，以后以 `fix/win-ime-keys` 为准。**没有合进 main，没推送。** 改到了 `cfg(windows)`，**合并前要过 Windows 门禁**。给 Windows 跑门禁的 bundle：`/Users/bruce/rapp/agent/250068177/crew/fb-win-ime-keys.bundle`（`main..fix/win-ime-keys`，基于 37895f661）。森·太一另外以 38c047d21 为底重打了一份门禁包，已经发给老庇，以那份为准。

提交：
- `1deb2e07f` 任务单原样拷进分支
- `280725536` 任务单换成带 08:47 追加的最新版
- `e02425b80` 对照表 `tasks/fb-win-ime-keys-2026-12-31.md`：主控、被控各一张，每格标了依据
- `059290094` fix(host)：切英文失败时日志写明原因，切了没生效也记一行
- `a3114e4ed` docs(tasks)：表里补上 Brece M4 的 Caps Lock 设置

**请转：**
- 给老布、老庇，Mac 主控配合 9、11、12 步：`/Users/bruce/rapp/agent/250068177/crew/fb-win-ime-mac-steps.md`。每步写了老布按什么，老庇读什么、回什么。
- 原来给老庇的全套步骤留着备查：`fb-win-ime-laopi-steps.md`。老庇说做不了的第 1、7、8、10 步和「另加英文语言」那一遍，这次不做。

## 实例

WinMan 只装了 zh-Hans-CN + 微软拼音，没有英文布局（老庇第 0 步）。service.log 有 2 行 `could not select input source (ASCII layout)`：
- 2026-12-30T13:19:48.291Z：用户的服务，`desktop:` 会话。
- 2026-12-27T07:43:09.582Z：登录前，SYSTEM。

这是 rApp「先把远端切成英文」失败的实例。东家碰到的是不是这个，不知道。

## 根因：查到哪了

- **「没有英文布局时把微软拼音切到英文模式」本来就有**（`rust/host-windows/src/win/ime.rs` `select_english`）：给前台窗口的输入法窗口发 `WM_IME_CONTROL`，把输入法关上，并清掉中文模式位。
- rapp-host 和前台程序不是一个进程。`ImmGetContext` / `ImmSetConversionStatus` 拿不到别的进程窗口的输入上下文，从外面改只能走 `WM_IME_CONTROL`。所以建议的方向就是现在的写法，换 API 没有依据。
- **那两行是兜底本身失败了。** 旧日志只写「失败了」，不写在哪一步。可能的几种：前台窗口为空（登录界面那一行很可能是这个）、拿不到输入法窗口、`SendMessageTimeoutW` 50 ms 超时、前台是管理员程序被 UIPI 挡住。都没有证据。
- 日志里一共只有 2 行，说明兜底多数时候能发出去。但「发出去了、输入法没理」旧日志看不见。
- **失败以后会怎样**（按代码，没实测）：远端报回还是中文，触发切换的那个键照样注进去，进了微软拼音的组字。下一个键前 rApp 再试一次。所以东家看到的应该是：第一个字母进了拼音候选。Mac 第 9a 步会证实或推翻这一点。

## 改了什么

只加诊断，没改切换的做法。原因不明，按规矩不凭猜改行为。

- `InputSourceOps::last_failure`：新加，默认 `None`，Mac 和 Linux 不变。Windows 写明失败在哪一步：没有前台窗口、没有输入法窗口、`WM_IME_CONTROL` 的错误码（1460 = 超时，5 = 被拒绝），再加前台窗口的类名。只记状态，不记标题，不记打的字。
- 失败的那一行变成：`could not select input source (ASCII layout): no English layout; IME mode: open: …, conversion: …; front window <类名>`。
- 平台说切了、0.3 秒后还不是英文时，新记一行 `input source still <id> 0.3 s after selecting (ASCII layout)`。同样的情况一直重复时只记一次。
- 发给主控的内容不变。PORTING.md 第 4 节记了这个和 Swift 不一样的地方。

## 测试和门禁

- 新测试先红后绿：`host_session::a_failed_english_switch_says_why`、`host_session::an_english_switch_that_does_not_take_is_logged_once`。
- 原来的 `input_source_is_reported_and_selected` 加了一条断言：切换成功时，两种新日志都不写。
- `cargo clippy --workspace --all-targets -- -D warnings`：过。
- Windows 交叉：`cargo clippy -p rapp-host-windows -p rapp-host-core -p rapp-testkit --target x86_64-pc-windows-gnu --all-targets -- -D warnings`：过。msvc 目标编不了，ring 缺 `assert.h`，和以前一样。
- `cargo test -p rapp-host-core -p rapp-host-windows`：全过。`cargo test -p rapp-testkit --test host_session`：84 过。
- 没跑 `cargo test --workspace`：改动只在 host-core、host-windows 和 testkit 的假平台，跑的是用到它们的这几个。Windows 门禁要在 Windows 上跑，用上面的 bundle。
- `flutter analyze` 和相关的 5 个 Flutter 测试文件，前一轮已过，96 过、0 失败。这一轮没改 Dart。
- 沙箱里写不了 `rust/target`，用的是 scratchpad 里自己的 target 目录，没碰 main 的。

## 原来要问东家的，我按证据定了

1. 主控还是被控：两种都列表、都实测。WinMan 现在只能当被控，所以先做被控第 9、11、12 步。
2. 修不修第 13 条：只加诊断，不改切换的做法。现有做法就是正确的那一种，失败原因还没有证据。
3. 分支：改名为 `fix/win-ime-keys`，`docs/win-ime-keys` 留着没删，内容是它的前 3 个提交。

## 还差的现场

- **Mac 第 9、11、12 步这次没做。**
  - Brece M4 锁着屏。老布的终端没有辅助功能权限。rapp CLI 也没有往串流窗口发按键的办法。
  - 森·太一不替峻哥操作那台 Mac 的桌面。
- **要峻哥亲手在一台 Mac 上连 WinMan**，照 `/Users/bruce/rapp/agent/250068177/crew/fb-win-ime-mac-steps.md` 做，老庇配合读状态。
- 第 9a 步决定那两次失败以后，字母是不是进了拼音候选。第 11 步决定 Caps Lock 那一格。
- Brece M4 现在的输入法（老布查的）：
  - 当前是 ABC，启用了 ABC 和系统简体拼音。
  - `AppleCapsLockPressAndHoldToggleOff=0`，表示用 Caps Lock 切 ABC 开着。
  - 已经写进表里：这台 Mac 上 Caps Lock 是用来切 ABC 的，按下时会不会转发到远端，待实测。
- **Windows 门禁**：森·太一重打的包已经发给老庇，结果还没回来。

## 没解决的

- 第 13 条两次失败的原因：要等合进去、发了版、WinMan 装上新版以后，日志里才有原因。在那之前，靠 Mac 第 9 步现场，加老庇实时读状态。
- 「切了没生效」有没有发生过：同上。
- 表里其他标「待实测」的格（Alt+Shift+← 让远端切语言、Caps Lock 把远端变成大写等）：等 Mac 第 9、11 步的结果。主控那几条要真人坐在 Windows 前按物理键盘，这次做不了。
- 哪一条被确认「撞了而且表现不对」，就在这个分支上先写会失败的测试再修。

**没有合进 main。**
