# Windows 上 rApp 快捷键和系统切输入法的键对照（fb-win-ime，2026-12-31）

东家 12-31 口述问题 3：「win 用过 输入法快捷键有些问题 linux用得少」。不知道是哪个键，也不知道 Windows 是主控还是被控。这份文档把 rApp 在 Windows 上用到的键列全，和系统切输入法的键对一遍。东家 08:47 追加：不再等东家指认，请老庇在 WinMan 上实测（§5）。**确认撞了、而且表现不对的才修**（先写会失败的测试）；没确认的只留在表里。写这份文档时还没有实测结果，所以**这一版没改行为**。

依据分三种，表里每格都标了：

- **代码**：读代码得出，写了文件位置。
- **探针**：本机 Flutter 测试跑过（见 §4），证明 rApp 发给远端的是哪些键。
- **待实测**：要在 Windows 上看（§5 给老庇的步骤）。主要是 Windows 自己怎么反应：系统热键会不会被中间按的键取消、SendInput 注入的键会不会触发语言热键。

## 1. Windows 切输入法的键（中文简体系统的常见默认）

以实测机器上的设置为准（§5 第 0 步先抄下来）。

| 键 | Windows 做什么 | 什么时候才起作用 |
|---|---|---|
| Win+Space | 在已装的输入法 / 键盘布局之间切换 | 系统级，应用收不到 Space |
| 左 Alt+Shift | 在输入语言之间切换（「高级键盘设置 › 输入语言热键」） | 装了两种以上**语言**（比如「中文」+「English (US)」）；松开时触发，中间按了别的键一般不触发（待实测） |
| Ctrl+Shift | 在同一语言的键盘布局之间切换 | 同一语言下有两个以上布局 |
| Ctrl+Space | 中文（简体）输入法 / 非输入法切换 | 当前是中文输入法 |
| 单按 Shift | 微软拼音中 / 英模式切换（可改成 Ctrl 或关掉）；搜狗、微信输入法默认也是 Shift | 当前是中文输入法 |
| 微软拼音自带 | Ctrl+Shift+F 简繁切换、Shift+Space 全 / 半角、Ctrl+. 中英文标点 | 看微软拼音「按键」设置 |

## 2. Windows 当主控（坐在 Windows 前，用 rApp 连别的机器或开文本终端）

### 2.1 rApp 在 Windows 上的快捷键

| rApp 的键 | 做什么 / 什么时候有效 | 位置 | 和系统键重叠 | 可能的表现 | 依据 |
|---|---|---|---|---|---|
| **Alt+Shift+← / →** | 按菜单顺序切项目范围；有项目时才有效 | `gui/lib/ui/scope_keys.dart` | 含左 Alt+Shift | ① 本机：切了范围，本机的输入语言可能也跟着切。② 画面有焦点时：**远端收到不带方向键的 Alt 按下、Shift 按下、Shift 松开、Alt 松开**，远端是 Windows 且装了两种语言时，远端输入语言会切 | ① 待实测（todo「范围切换快捷键」一节那条一直没验）；② 探针 + 代码（`picture.dart` 先给 `scopeShortcut`，Alt、Shift 早一步发出去了），远端反应待实测 |
| **Ctrl+Alt+Shift+1–4 / ⏎** | 切焦点格、放大；载入布局时才有效 | `gui/lib/layout/layout_keys.dart` | 含 Ctrl+Shift、Alt+Shift | 同上：本机可能切布局 / 语言；画面有焦点时远端收到不带数字的 Ctrl、Alt、Shift 按下和松开 | 代码（和上一行同一条路：`layoutShortcut` 先拿走数字）；远端反应待实测 |
| Ctrl+Shift+C / V / T / W | 文本终端：复制、粘贴、新终端、结束 | `gui/lib/term/term_keys.dart` `_shortcut` | 含 Ctrl+Shift，中间有字母 | 一般不切；要实测 | 待实测 |
| Ctrl+Shift+F、Ctrl+Shift+= / - | 文本终端留给 rApp（查找、字号），不发给程序 | 同上 | **微软拼音 Ctrl+Shift+F 简繁切换** | 中文输入法开着时，按了以后可能变成繁体 | 待实测 |
| Ctrl+V、Shift+Insert；有选区时 Ctrl+C、Ctrl+Insert | 文本终端粘贴、复制 | `term_keys.dart`、`term_stage.dart` | 无 | — | 代码 |
| Ctrl+Enter（可在「全局设置」改） | 打开写作面板 / 回到画面 | `gui/lib/embed/composer_hotkey.dart` | 无；不许用 Win 键 | — | 代码 |
| Ctrl+[ / Ctrl+] / Ctrl+O / F11 / Esc | 后退、前进、总览、全屏、退一层 | `gui/lib/ui/main_window.dart` | 无 | — | 代码 |
| 按住右 Alt（默认，可改） | 按住说话 | `gui/lib/embed/voice_key_gate.dart` | 无（语言热键是**左** Alt+Shift） | — | 代码 |
| 写作面板里 ⏎ / Shift+⏎ / 方向键 | 发送、换行；组字时让给输入法 | `gui/lib/embed/flutter_editor.dart` | 无 | — | 代码 |

### 2.2 不是 rApp 的快捷键，但按的时候 rApp 会转发或会插手

| 用户按的键 | 画面有焦点时 rApp 做什么 | 可能的表现 | 依据 |
|---|---|---|---|
| **单按 Shift** | 发给远端（Shift 按下、松开） | 本机输入法和远端输入法**一起**切中 / 英。远端切到中文后，rApp 在下一个键前自动把远端切回英文（`_englishFirst`，除非开了「用远端输入法」） | 探针 + 代码（`worker_session_port.dart` `_remoteKey`、`_englishFirst`）；两头的反应待实测 |
| Ctrl+Shift（不按别的） | 发给远端 | 本机、远端都可能切键盘布局 | 探针；反应待实测 |
| Alt+Shift（不按别的） | 发给远端 | 本机、远端都可能切输入语言 | 探针；反应待实测 |
| Ctrl+Space | 发给远端（Ctrl 是按 ⌘ 发的，被控端 Windows 再换回 Ctrl）；文本终端里发给程序当 Ctrl-Space | 本机中文输入法的热键可能先吃掉它：本机输入法开关一次，程序收不到 Ctrl-Space；漏过去的话远端输入法也开关一次 | 探针（rApp 这一层照发）；系统先不先吃待实测 |
| Win+Space | **留在本机**，一个键也不发 | 只切本机；从主控**切不了远端**的输入法（只能用串流菜单或远端的 Shift） | 探针 + 代码（`_remoteKey`：按着 Win 就不发） |

### 2.3 rApp 自己切本机输入法的时候（不是按键，但用户会觉得是「快捷键不灵」）

| 什么时候 | 做什么 | 可能的表现 | 依据 |
|---|---|---|---|
| 光标进写作面板 / 离开写作面板（「全局设置」里的输入法开关开着） | 进去切中文，离开 0.2 秒后切英文。Windows 上装了英文布局就换布局（`ActivateKeyboardLayout`），没装就把中文输入法设成英文模式 | 用户刚用 Win+Space 或 Shift 切好，光标一进出写作面板又被 rApp 改掉 | 代码（`gui/lib/ui/ime_intent.dart`、`gui/windows/runner/local_ime_channel.cpp`） |
| 应用锁、被控端密码框有焦点 | 切英文，离开切回 | 输完密码以后输入法状态不对（todo「应用锁」那几条一直没验） | 代码（`gui/lib/app_lock/pin_input.dart`、`secure_text_field.dart`）；待实测 |
| 文本终端里每个键 | 先查本机输入法；是中文就把这个字母交给写作条，不发给终端 | 中文状态下按字母弹出写作条，不进终端 | 代码（`term_stage.dart` `_termKey` → `refreshLocalAscii`） |

## 3. Windows 当被控（从 Mac、手机、另一台 Windows 连进来）

被控端把收到的键用 SendInput 按扫描码注进去（`rust/host-windows/src/win/input.rs`，有帮手进程时走帮手，同一套）。⌘ 和 ⌃ 都变成 Ctrl，⌥ 变 Alt，⇧ 变 Shift，**没有 Win 键**（`rust/host-windows/src/keymap.rs` `mods_for`）。

| 从哪来、按了什么 | 被控端收到的键 | 可能的表现 | 依据 |
|---|---|---|---|
| Windows / Linux 主控按 Alt+Shift+← / →（有项目，画面有焦点） | 左 Alt、左 Shift 按下和松开，中间没有别的键 | 被控端装了两种语言时，切输入语言 | 探针；SendInput 注入的键触不触发语言热键待实测 |
| Windows / Linux 主控按 Ctrl+Alt+Shift+1–4 / ⏎（载入布局，画面有焦点） | Ctrl、Alt、Shift 按下和松开，中间没有数字 | 被控端可能切布局 / 语言 | 代码；待实测 |
| 任何主控单按 Shift（比如 Mac 上搜狗 / 微信用 Shift 切本机） | Shift 按下、松开 | 被控端微软拼音切中 / 英；下一个键前 rApp 又把它切回英文 | 探针（Windows / Linux 主控）、代码（Mac：`Sources/RappSession/KeyRouting.swift` 修饰键单独也转发）；待实测 |
| Mac 主控按 Caps Lock（macOS「用大写锁定键切换 ABC」） | Caps Lock | 被控端大写锁定被打开，之后打出大写字母 | 代码（`KeyRouting.swift` 转发 Caps Lock，`keymap.rs` 0x39 → 扫描码 0x3A）。Brece M4 现在用 ABC，启用了 ABC 和系统简体拼音，`AppleCapsLockPressAndHoldToggleOff=0`（老布查的，表示用 Caps Lock 切 ABC 开着）。所以这台 Mac 上 Caps Lock 是用来切 ABC 的，按下时会不会转发到远端，待实测 |
| Mac 主控按 ⌘Space / ⌃Space | 正常情况被 macOS 自己拿走（聚焦搜索 / 切输入法），不转发 | 关掉了 macOS 的这两个快捷键的话，被控端会收到 Ctrl+Space，输入法开关一次 | 代码；少见 |
| Windows / Linux 主控按 Win+Space | 收不到 | 主控这头切不了被控端的输入法 | 探针 |
| rApp 打开写作面板、发送、或者远端不是英文时打第一个键 | rApp 让被控端切英文：装了英文布局就切过去（`WM_INPUTLANGCHANGEREQUEST`），没装就把中文输入法设成英文模式 | 坐在被控端前的人发现输入法被切成英文；在被控端用 Shift 切了中文，打一个字就又变回英文（开「用远端输入法」才不切） | 代码（`rust/host-windows/src/win/ime.rs` `select_english`、`rust/host-core/src/session/input.rs` `select_input`、`worker_session_port.dart` `_englishFirst`） |
| **只装了微软拼音、没有英文布局**（WinMan 就是这样，老庇第 0 步） | 「切英文」走兜底：给前台窗口的输入法窗口发 `WM_IME_CONTROL`，把输入法关上、清掉中文模式位 | 兜底失败时 rApp 照样把触发它的那个键发过去，按代码看会进拼音组字。远端报的还是中文，下一个键前再试一次 | **实例**：WinMan 的 service.log 有 2 行 `could not select input source (ASCII layout)`：2026-12-30T13:19:48.291Z（用户的服务，`desktop:` 会话）和 2026-12-27T07:43:09.582Z（登录前，SYSTEM）。只有 2 行，说明兜底多数时候能发出去；失败在哪一步日志里没写。`fix/win-ime-keys` 加了诊断（§7）。失败以后的表现等 Mac 第 9 步 |
| 文本终端开在这台 Windows 上 | 按键按名字发过来，直接写进 ConPTY | 不经过被控端的输入法，不撞 | 代码 |

被控端每 0.25 秒报一次当前输入法（`INPUT_SOURCE_EVERY`），主控据此决定要不要切英文。rApp **不记**成功的输入法切换，也不记按键。只有切失败时，会话日志里有一行 `could not select input source …`。所以日志里找不到这类实例，只能靠东家回忆加复现。

## 4. 探针（本机跑过，没有提交）

模拟 Windows 主控、画面有焦点、有两个项目，按 `picture.dart` 的顺序走：先 `scopeShortcut`，再 `WorkerSessionPort.handleKeyEvent`。记下发给远端的 `key` 命令，键码是 macOS 键码：58 = 左 ⌥（Alt），56 = 左 ⇧，55 = 左 ⌘（Windows 的 Ctrl 按这个发），49 = Space。

```
PROBE sent: 58d/524288 56d/655360 56u/524288 58u/0      ← Alt+Shift+←：方向键被 rApp 拿走，Alt、Shift 照发
            56d/131072 56u/0                             ← 单按 Shift
            55d/1048576 49d/1048576 49u/1048576 55u/0    ← Ctrl+Space
            55d/1048576 56d/1179648 56u/1048576 55u/0    ← Ctrl+Shift
                                                         ← Win+Space：什么都没发
            58d/524288 56d/655360 56u/524288 58u/0      ← Alt+Shift
PROBE local: scope:Arrow Left:KeyDownEvent scope:Arrow Left:KeyUpEvent local:Meta Left:… local: :… (Space) …
```

测试文件放在 crew 目录的 `fb-win-ime-probe_test.dart.txt`，没进仓库。放回 `gui/test/embed/` 就能跑：`flutter test test/embed/zz_probe_ime_keys_test.dart`。

## 5. 给老庇的实测步骤（Windows 机器）

**第 0 步：抄设置。** 记下这几样：
- 「设置 › 时间和语言 › 语言和区域」装了哪些语言、每种语言下哪些键盘。
- 「高级键盘设置 › 输入语言热键」的列表，截图。
- 微软拼音「按键」页：中 / 英切换用哪个键、简繁切换、全 / 半角。

下面每一步做两遍：**A** 只装「中文-微软拼音」；**B** 另加「English (US)」语言（会让左 Alt+Shift 起作用）。每一步记三样：主控任务栏的输入法指示（中 / 英 / 布局名）、被控任务栏的指示、rApp 里发生了什么。

**主控 = 这台 Windows**（连一台 Mac，或者另一台 Windows）

1. 建两个项目。在总览上（没有画面焦点）按 Alt+Shift+←、Alt+Shift+→：范围切了吗？本机输入法变了吗？
2. 打开一个远端画面（记事本之类），点一下让画面拿到键盘，再按 Alt+Shift+←：范围切了吗？本机、远端的输入法各变了吗？
3. 载入一个两格布局，画面有焦点时按 Ctrl+Alt+Shift+1、Ctrl+Alt+Shift+2：格子换了吗？本机、远端的输入法变了吗？
4. 微软拼音停在「中」，在画面上单按一次 Shift：本机变了吗？远端变了吗？再按一个字母，远端最后是中还是英？在串流菜单打开「用远端输入法」再做一遍。
5. 画面有焦点时按 Ctrl+Space、Win+Space：本机、远端各变了吗？
6. 开一个文本终端（PowerShell），跑 `while($true){$k=[Console]::ReadKey($true); "$($k.Key) $($k.Modifiers) $([int]$k.KeyChar)"}`。微软拼音停在「中」，依次按 Ctrl+Space、Shift、Ctrl+Shift+F、Ctrl+Shift+C：终端打出了什么？本机输入法变了吗？有没有变成繁体？按 Ctrl+C 退出。
7. 「全局设置」里输入法开关开着：用 Win+Space 切到英文，点开写作面板，再回到画面。每一步之后输入法指示是什么？
8. 设好应用锁，微软拼音停在「中」，按 todo「应用锁」一节第 1、5 条做一遍。

**被控 = 这台 Windows**（从 Mac 连进来；有第二台 Windows 也从它连一遍）

9. 被控端前台开记事本，停在微软拼音「中」。主控在画面上单按 Shift：被控端指示变了吗？再打 `nihao`：出的是中文还是英文？
10. 主控是 Windows 时，重复第 2、3 步，只看**被控端**的指示（这一步验 SendInput 注入的 Alt+Shift 会不会触发语言热键）。
11. 主控是 Mac，打开「系统设置 › 键盘 › 输入法 › 用大写锁定键切换 ABC」，在画面上短按 Caps Lock：被控端的大写锁定灯亮了吗？打出的字母是大写吗？
12. 主控打开写作面板，发一句话。之后走到被控端前面看：输入法变成英文了吗？
13. 有被控端的会话日志的话，搜一下 `could not select input source`，有就原样贴回来。

## 7. 第 13 条的实例和诊断（fix/win-ime-keys）

**有的证据**：老庇第 0 步，WinMan 只有 zh-Hans-CN + 微软拼音，没有英文布局。第 13 条，两行 `could not select input source (ASCII layout)`。

**代码里切英文是怎么走的**（`rust/host-windows/src/win/ime.rs` `select_english`）：
- 装了英文布局：发 `WM_INPUTLANGCHANGEREQUEST`。
- 没装：取前台窗口线程的焦点窗口，用 `ImmGetDefaultIMEWnd` 找到它的输入法窗口，发 `WM_IME_CONTROL`（`IMC_SETOPENSTATUS` 0，再读 `IMC_GETCONVERSIONMODE` 去掉 `IME_CMODE_NATIVE` 写回 `IMC_SETCONVERSIONMODE`）。焦点窗口不行，再试前台窗口。

也就是说，「没有英文布局就把微软拼音切到英文模式」**本来就有**。rapp-host 和前台程序不是一个进程，`ImmGetContext` / `ImmSetConversionStatus` 拿不到别的进程窗口的输入上下文。从外面改只能发 `WM_IME_CONTROL`，现在的写法就是这么做的。

**那两行说明什么**：两条路都返回了失败。可能是这几种之一：
- 前台窗口为空（锁屏、登录界面）。
- 拿不到输入法窗口。
- `SendMessageTimeoutW` 超时（只等 50 ms）。
- 被 UIPI 拒绝：前台是管理员程序。

旧的日志分不出是哪一种。另外有一种情况旧日志根本看不见：消息发出去了，输入法没理。

**失败以后会怎样**（按代码，没实测）：
1. 主控在打第一个键前发 `select_input ""`（`worker_session_port.dart` `_englishFirst`）。
2. 被控端切失败，报回「还是中文」。
3. 这个键照样注进去，进了微软拼音的组字。
4. 下一个键前再试一次。

**改了什么**（只加诊断，没改切换的做法，也没改发给主控的内容）：
- `InputSourceOps::last_failure`，新加的，默认 `None`。Windows 实现写明失败在哪一步：`no foreground window`、`no IME window`、`WM_IME_CONTROL error <码>`，再加前台窗口的类名。不记标题，也不记打的字。
- 日志变成 `could not select input source (ASCII layout): no English layout; IME mode: open: …, conversion: …; front window Notepad`。
- 平台说「切了」，但 0.3 秒后还不是英文时，记一行 `input source still <id> 0.3 s after selecting (ASCII layout)`。同样的情况一直重复时只记一次。
- 测试：`host_session::a_failed_english_switch_says_why`、`host_session::an_english_switch_that_does_not_take_is_logged_once`，先红后绿。

**为什么不改切换的做法**：现在的做法和建议的方向是同一个。没有证据说明换一种调用会更好。原因要等诊断，或者等 Mac 第 9 步的现场。

## 6. 还不知道的

- 东家碰到的是哪一种：Windows 当主控还是被控，哪个键，什么表现。按追加不再问；两种都列了，实测两种都做。
- §1 的系统热键在「中间按了别的键」和「SendInput 注入」时到底触不触发：第 1、2、10 步。
- macOS 开着「用大写锁定键切换 ABC」时，rApp 还收不收得到 Caps Lock：第 11 步。
