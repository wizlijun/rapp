# rApp

**5 家 Agent，一个屏幕。手机上点一下就批。**

Claude Code、Codex、Antigravity（agy）、OpenCode、dsh-tui（预发布版），不管在哪台电脑上跑，都能看到它在干什么。它要跑命令时，在手机上点一下就允许。

远程 Mac 上的应用，也能打开，在手边直接用。

公测期间免费 · 开源（GPL-3.0）· 没有账号

[官网与下载](https://rapphub.com/?lang=zh) · [发布记录](https://github.com/wizlijun/rapp/releases) · [English](README.md)

## 安装

小建议：拿 Omarchy 平板电脑来看和批，很合适。

| 平台 | 安装方式 |
| --- | --- |
| macOS 14+ · Apple 芯片 | 下载并打开 `.pkg`。支持被控端和控制端。 |
| Omarchy / Arch · x86_64 | 下载 `.pkg.tar.zst`，运行 `sudo pacman -U ./rapp-omarchy-*.pkg.tar.zst`。可控制 Mac 应用和桌面，也可提供文本终端及端口共享。 |
| Windows 11 / Server 2022 · x64 | 下载并运行 `rapp-<版本>-windows-x64-setup.exe`。支持被控端和控制端，提供「带系统服务（推荐）」与「只为我安装」两种方式。未签名：首次运行时 Windows 会提示，选“仍要运行”。静默安装：`/VERYSILENT /CURRENTUSER /MODE=user` 或 `/VERYSILENT /MODE=system /OWNER=<账户>`。 |
| 安卓平板 · Android 14 及以上 · arm64 | 在发布页下载 `rapp-<版本>-android-arm64.apk`，点开安装。第一次装时，系统会带你去「安装未知应用」（荣耀上叫「安装外部来源应用」），给浏览器或文件管理器打开，再返回继续。以后在「全局设置 › 版本与升级」里更新；第一次更新也要在同一页给 rApp 打开。装完 rApp 会回到桌面，再点一下打开。 |
| iPhone / iPad · iOS / iPadOS 17 及以上 | 加入 [TestFlight 公开测试](https://testflight.apple.com/join/mfmv8HYv)，限 1000 人。先装苹果的 TestFlight，再点这个链接。 |

在被控 Mac 和控制端电脑上安装 rApp，在 rApp 中添加该设备。被控端要保持不睡眠。

被控 Mac 上的 macOS 授权，各管什么：

- 文本终端和确认框：不用额外授权
- 看和操作 Mac 上的 app、整个桌面：要屏幕录制和辅助功能
- 新终端开成「终端」的新标签页：要辅助功能；没有的话，每个新终端开一个新窗口
- 「终端」已经开着时，第一次新建终端，macOS 会问一次能不能让 rApp 控制「终端」。在 Mac 上点「允许」

远程 app 全部关闭后，被控 Mac 会自动锁屏，下次打开 app 时在控制端输入被控 Mac 的系统密码解锁（可在「本机」里关掉）；开机后的登录窗口和睡眠仍不支持。

### 在 rApp 终端里开 Agent

- 状态和手机上一点就批，只对 rApp 终端里的 Agent 有用
- 在手机或平板上：点那台电脑的「终端」，再点「新建」。在新终端里运行 `claude`、`codex`、`agy` 或 `opencode`
- 在 Mac 上、你平时用的终端里（「终端」、iTerm、Ghostty）：运行 `/Applications/rapp.app/Contents/MacOS/rapp-term run -- claude`。它还在这个窗口里，rApp 也看得到。`rapp-term` 不在 PATH 里，要写完整路径
- 之前在 iTerm、tmux 或别处开着的会话，rApp 看不到。要在 rApp 终端里重开；`claude --continue` 能接着原来的对话
- 在 tmux 里跑的 Agent 不报状态，在 rApp 终端里也一样
- 这台电脑有 Host 时，在 rApp 终端里开的 `claude`、`codex` 会被告知怎么找它（`rapp host send`）、怎么看哪台设备能做什么（`rapp who ls`）。Host 自己的终端不带。不要就在 `local/term.json` 写 `"hostHint": false`；要给自己的工具也带上，在 `"hostHintTools"` 里加一行，比如 `{"tool": "mytool", "how": "arg", "name": "--system-prompt"}`。agy、OpenCode、dsh-tui 还没有正式的办法收这句话，所以不带

中文等需要输入法的文字在控制端输入：输入板在本机组字后整段发送，被控端始终保持英文输入。想要最流畅的输入体验，推荐使用 [Fcitx5](https://github.com/fcitx/fcitx5) 输入法；在 macOS 上，候选词会直接显示在输入板下方，字体与正文一致。详见[输入板设计说明](docs/writing-panel.md)。

macOS Apple 芯片用户可下载配套的 [Fcitx5 for Sumi 0.5.0.15 安装包（.pkg）](https://github.com/wizlijun/rapp/releases/download/v0.10.7/Fcitx5-for-Sumi-0.5.0.15-arm64.pkg)。

跨网络连接可参考[自建中继说明](docker/relay/README.md)。E2E 中继要求两端均为 rApp 0.6+；Linux v0.5.2 使用旧连接方式。各平台分别选择对应的下载版本。

Linux v0.5.2 无法连接 macOS 0.8+ 被控端。当前 Linux 与 macOS 共用工作区版本号和应用协议 v16，请同步升级两端。若发布页还没有对应版本的 Linux 安装包，可从当前源码构建。

Linux 支持内嵌会话、拆分及合回原生窗口、独立 GTK 客户端，以及文本、图片和文件传输。Linux 现在可以作为整桌面被控端：其他同协议版本的 client 可通过现有局域网、直连或中继连接“桌面”，支持多屏、鼠标键盘和文本输入。支持 Omarchy/Hyprland、提供 wlr screencopy 与虚拟输入协议的 Wayland 合成器，以及 X11（文本输入需安装 `xdotool`）。GNOME/KDE Wayland 的 portal 后端、单应用共享、Linux host 的剪贴板/文件传输及自动输入解锁密码尚未实现；锁屏阻止采集时需在本机解锁。安装新版 Linux 包或运行 `scripts/build-linux.sh` 会包含 `rapp-host`；原有安装升级后需重启服务。运行 `rapp-host check --json` 可检查桌面是否可用。文本终端需要已安装的受支持终端、图形登录会话和 systemd 用户管理器。终端独立运行，重启 rApp 服务不会结束它。Linux 更新通过包管理器安装，或替换完整便携包。

### 重启后，接着用原来的文本终端

- 被控端重启后，在原来的目录里重新打开文本终端。能填的，当时在跑的命令已经替你填好。在设备的终端列表里点「恢复…」，或者在被控端运行 `rapp term restore`
- 回到你离开的那个会话，同一个目录里开着两个也不会弄混：程序要告诉 rApp 怎么接回（被控端是 macOS 或 Linux）。没告诉的，Claude Code、Codex、OpenCode、Antigravity（agy）会填好接着最近一次对话的命令
- 命令不会自己跑：看清楚，再按回车
- 只运行你信得过的程序：rApp 信任你这个用户下的所有程序，它们都能改掉填好的命令
- 不想用程序报的命令，在被控端的 `local/term.json` 里写 `"programResume": false`，对之后新开的终端生效

### 终端关了，也查得到它干过什么

- 找回关掉的终端，看它当时是为了什么事、怎么结束的：在被控端（macOS 或 Linux）运行 `rapp term hist`
- 回看你发过的话，和程序每次做完、问你时的那一屏：`rapp term show <编号>`，开着的终端也能看。那一屏要程序会报状态才有，比如 Claude Code、Codex、OpenCode
- 记录只存在那台电脑上，不同步。常见的密钥会打码，密码提示下输入的不记；但不保证一个不漏
- 彻底删掉一份：`rapp term restore --forget <编号>`
- 不想记，在那台电脑的「全局设置」里关掉「记录终端历史」

### 不用的终端先收起，以后接回

- 暂时不用的终端可以收起来，内存放掉；以后接回，还是原来的目录、原来的对话：`rapp term park <会话>` 收起，`rapp term resume <会话>` 接回，编号不变
- 只管用 `rapp term open` 开的终端，而且要在开它的那个终端里运行。自己在终端 app 里开的，收不了
- 程序在干活或等你时不收，加 `--force` 照收。接回时命令先填好，等你按回车；加 `--run` 直接跑
- 有时只能接这个目录最近一次对话，可能不是你离开时那次。出现这种情况会提醒你
- Windows 上还不支持

### 一台 Mac，几个人同时用

- 给每个人建一个 macOS 账户，各自登录，各自打开 rApp、填自己的中继和 key
- 把一个账户交给别人用：在它的「本机」页点「复制连接串」发给对方，对方在「添加设备」里粘贴就能连上（第一次要在同一个局域网）。连接串等同于密码，只发给本人
- 每个账户是一台独立的设备：各看各的应用、终端和端口，互相看不到
- 切换用户不用退出：切走以后，终端和端口共享照常能用
- 切到后台的账户也能从远处照常操作，各用各的；知道这个账户的 rApp 设备密码就能操作，不需要它的登录密码，所以每个账户请设不同的设备密码
- 机主能看到屏幕上的一切：在机主的账户里，「桌面」显示的是屏幕上正在显示的东西——登录窗口或别的账户——也能直接操作。在那台 Mac 上装一次：`sudo rapp screen install`
- 机主「桌面」的菜单里点「登录窗口」，屏幕就退到登录窗口，机主不会注销；点「看 <机主> 的桌面」回到自己的桌面
- 别的账户第一次出现在屏幕上时，要在那个账户里允许 rApp 录屏一次；那边的人只会看到菜单栏的录屏标志
- 别的账户仍然只看到自己的桌面
- 只支持 macOS

### 一条命令看这台电脑哪里坏了

- 运行 `rapp doctor`。一项一行：本机服务、升级、数据目录、磁盘、中继、中心服务、终端、Host 和它的技能
- 不好的那行，箭头后面写着怎么办
- `rapp doctor --net` 再问一声本机认识的每台设备：在不在线、走哪条路、什么版本、钟差多少
- 退出码 0 是都好，8 是有要留意的，1 是有不能用的。`--json` 给脚本用

### Windows 11 / Server 2022（x64）说明

Windows 支持作为控制端与被控端（整桌面与单应用共享、多屏、剪贴板与文件传输、文本终端、端口共享、不锁屏及在线升级）。安装程序提供两种常驻方式：

- **带系统服务（推荐）**：安装到 `%ProgramFiles%\rapp\`，开机自动运行，支持登录前远程登录、锁屏远程解锁、自动锁屏、管理员窗口与 UAC 操作。安全上的代价（明说）：
  1. 多了一个常驻的系统权限进程（SYSTEM，用于登录前、锁屏、UAC 能用）。
  2. 装了系统服务以后，能以机主身份运行代码的程序，实际上也能操作 UAC 提示（请帮手往安全桌面上发输入）。
  3. 登录前，对着网络的那个进程是 SYSTEM 身份（能力限制在整桌面一项）。
  4. Ctrl+Alt+Del 的系统策略会被打开（卸载时还原为安装前的状态）。
  5. 不想要这些的机器，选「只为我安装」。
- **只为我安装**：无需管理员权限，安装到 `%LOCALAPPDATA%\Programs\rapp\`，登录后自启动，仅对当前用户生效。

**已知限制：**

1. 没接显示器的机器没有画面。
2. 「只为我安装」时：登录前连不上；锁屏、UAC 看不到；不能远程解锁；管理员身份的窗口操作不了。带系统服务时管理员窗口能操作，但焦点面板、密码框提示对它们不起作用。
3. 新装的机器要登录一次，在界面里配好 relay 和设备；不能只靠命令行配。
4. 别的用户坐在这台机器前登录着的时候，机主连上来没有桌面和 app。
5. 没有菜单栏镜像、拆出独立窗口、任务栏跳转列表、原生输入框。
6. 认不出真正程序的微软商店应用不能单独分享（整桌面会话里照样能用）。
7. 终端窗口可能不跟着控制端变大小；标题里的目录可能停在启动目录。
8. 控制端上被本机系统截走的键（Alt+Tab、Win 组合键、Ctrl+Alt+Del）要用键栏和菜单发。
9. 随包的状态规则和应用档案里还没有 Windows app 的内容。
10. Windows 安装包没有代码签名，首次运行时 Windows SmartScreen 会提示。
11. Windows 本机语音输入暂未开放（后续版本补齐）。

## 编译

需要 Rust/Cargo，以及附带 Dart 3.12.1+ 的 Flutter。

```sh
git clone https://github.com/wizlijun/rapp.git
cd rapp
```

**macOS：** Apple 芯片、macOS 14+、Xcode。

```sh
RAPP_ALLOW_ADHOC=1 ./scripts/package-macos.sh
```

安装包输出到 `dist/`。本地构建允许 ad-hoc 签名；正式签名和公证选项见[打包脚本](scripts/package-macos.sh)。

**Omarchy / Arch：** 支持 SSE4.2 的 x86_64、Python 3.11+、GTK4 ≥ 4.12、GTK3、clang、cmake、ninja、pkgconf、libayatana-appindicator、libpulse，以及稳定版 Flutter ≥ 3.50.0。可用 `FLUTTER=/path/to/flutter/bin/flutter` 指定独立 SDK。旧 Linux 引擎存在 GTK/OpenGL 崩溃路径，上游 Flutter #192137 已修复；安装包通过 `FLUTTER-INFO.json` 和 `BUILD-INFO.json` 记录实际 SDK、引擎提交及引擎文件摘要。

```sh
./scripts/build-linux.sh
./gui/build/linux/x64/release/bundle/rapp
```

生成 Linux 安装包：在干净的工作区运行 `./scripts/package-linux.sh`，另需 makepkg、fakeroot、zstd。产物输出到 `dist/`。

Linux 0.14.13 在应用画面和文字终端支持本地按住说话：长按右 Alt 或语音按钮，松开发送、Esc 取消、Tab 编辑。首次使用下载约 142MB 的校验模型，录音不保存、不上传；识别语言跟随系统，需要 PulseAudio 或 PipeWire PulseAudio 服务。详见 [Linux 语音行为与验证边界](docs/superpowers/specs/2026-11-18-rapp-linux-voice-design.md)。

程序状态：在 rApp 终端里（怎么开见[在 rApp 终端里开 Agent](#在-rapp-终端里开-agent)），通过 OSC 7501 报告状态的 CLI，其状态（在干活、等确认、在提问、出错）显示在会话列表里，等你处理的会话进“需要你”。rApp 只读报告、答 CLI 的探测；只有你发的话、点的按钮才会输入到 CLI 里。被控端上需要 Claude Code ≥ 2.1.295、Codex ≥ 0.163.0、agy ≥ 1.4.0 或 OpenCode ≥ 2.4.5。OpenCode 不报告要你确认什么，rApp 从它的屏幕上读出命令；手机上的按钮和它屏幕上的一样；点「总是允许」，先看清以后不再问哪些命令，再确定。改文件和显示不全的命令，要打开会话再允许。在 `local/term.json` 里写 `"programStatus": false` 可对新开的会话关掉。

多个文字终端：在文字终端里按 ⌘T（非 macOS 为 Ctrl+Shift+T），在同一目录、同一个 shell 里新开一个终端，被控 Mac 上是 Terminal 的新标签页，标题为 `<目录> · <程序>`。⌘W 或会话菜单的「结束终端」会结束这个终端（有程序在跑时先确认），标签页随之自动关闭；「关闭」只是不再查看，终端继续在被控端运行。

## 许可证

[GNU GPL v3](LICENSE)，另有一条允许经 App Store 和 TestFlight 分发的[附加许可](LICENSE-APP-STORE.md)。

## 致谢

感谢为 rApp 提供设计参考或技术支持的开源项目：

- [RustDesk](https://github.com/rustdesk/rustdesk)：设备连接与自建中继的设计参考。
- [Sunshine](https://github.com/SunshineStream/Sunshine)：串流技术研究参考。
- [gascity](https://github.com/gastownhall/gascity)：OSC 7501 探测回答和流式扫描器移植自它的程序状态中继，并带上它录下的测试录制文件（MIT，Copyright (c) 2026 Gas City Contributors）。
- [zellij](https://github.com/zellij-org/zellij)：程序状态报告的解析、限制常量和记录表移植自它的 OSC 7501 实现（MIT，Copyright (c) 2020 Zellij contributors）。
- [hurryvc](https://github.com/swigger/hurryvc)：macOS、Windows 上文本终端（伪终端加屏幕状态同步）的设计参考。
- [ConPTY](https://github.com/microsoft/terminal)（MIT，Microsoft）：Windows 文本终端随包使用的伪终端运行时（`conpty.dll` 与 `OpenConsole.exe`）。
- [X-ASR](https://github.com/Gilgamesh-J/X-ASR)（Apache-2.0）：macOS、iPhone、iPad、安卓上的离线中英文语音识别模型。安装包里没有模型；你在设置的「语音识别」里点「下载」，才会下载到自己的设备上。
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx)（Apache-2.0，k2-fsa）：提供转换好的 X-ASR 模型下载，识别的解码方法也参考了它。
- [ONNX Runtime](https://github.com/microsoft/onnxruntime)（MIT，Microsoft）和 [ort](https://github.com/pykeio/ort)（MIT / Apache-2.0，pyke）：在本机运行语音模型。
- [voicekey](https://github.com/J3n5en/voicekey)（Apache-2.0，Copyright 2026 J3n5en）：安卓的录音和识别接口、Windows 的离线识别，改自它。
- [OpenASR](https://github.com/QuintinShaw/openasr)：选语音模型时的参考。
- [Fcitx5](https://github.com/fcitx/fcitx5)：输入法，带来输入板流畅的输入体验。
- [markdown](https://github.com/dart-lang/tools/tree/main/pkgs/markdown)（BSD-3-Clause，the Dart project authors）：解析手机和平板上查看的 Markdown 文档。
- [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono)（OFL-1.1，JetBrains）：随包带的终端字体。
- [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts)（MIT，Ryan L McIntyre；其中各套图标保留各自的许可）：随包带的 Symbols Nerd Font Mono，终端里的图标和 Powerline 符号。
- [Flutter](https://github.com/flutter/flutter)、[GTK](https://www.gtk.org/)：用户界面。
- [Tokio](https://github.com/tokio-rs/tokio)、[Quinn](https://github.com/quinn-rs/quinn)、[rustls](https://github.com/rustls/rustls)：网络基础。
