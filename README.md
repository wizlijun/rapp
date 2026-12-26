# rApp

**Five agents. One screen. Approve from your phone.**

Claude Code, Codex, Antigravity (agy), OpenCode and dsh-tui (pre-release), on all your computers. See what each one is doing. When one asks to run a command, allow it with one tap on your phone.

You can also open apps on a remote Mac and use them from where you are.

Free during the public beta · Open source (GPL-3.0) · No account

[Website & downloads](https://rapphub.com) · [Releases](https://github.com/wizlijun/rapp/releases) · [简体中文](README.zh-CN.md)

## Install

Tip: an Omarchy tablet makes a good screen to watch and approve from.

| Platform | Installation |
| --- | --- |
| macOS 14+ · Apple silicon | Download and open the `.pkg`. Supports hosting and controlling apps. |
| Omarchy / Arch · x86_64 | Install the matching `.pkg.tar.zst` with `sudo pacman -U ./rapp-omarchy-*.pkg.tar.zst`. Controls Mac apps and desktops; also serves text terminals and shared ports. |
| Windows 11 / Server 2022 · x64 | Download and run `rapp-<version>-windows-x64-setup.exe`. Supports hosting and controlling apps, with two install modes: **System service (recommended)** (`带系统服务`) and **Current user only** (`只为我安装`). Unsigned: Windows warns on first run — choose “Run anyway”. Silent install switches: `/VERYSILENT /CURRENTUSER /MODE=user` or `/VERYSILENT /MODE=system /OWNER=<account>`. |
| Android tablet · Android 14+ · arm64 | Download `rapp-<version>-android-arm64.apk` from the releases page and open it. The first time, the system takes you to 「安装未知应用」 (Install unknown apps; on Honor 「安装外部来源应用」). Turn it on for your browser or file manager, then go back to continue. Later, update in 「全局设置 › 版本与升级」 (Global settings › Version and upgrade); the first update needs the same switch turned on for rApp on that page. After installing, rApp returns to the home screen. Tap it again to open. |
| iPhone / iPad · iOS / iPadOS 17+ | Join the [TestFlight public beta](https://testflight.apple.com/join/mfmv8HYv) (1000 spots). Install Apple’s TestFlight app first, then open the link. |

Install rApp on your Mac (the remote computer) and on the controlling computer. Add the remote computer in rApp. Keep the remote computer awake.

What each macOS permission on the remote computer is for:

- Text terminals and approvals need no extra permission
- Seeing and controlling Mac apps or the desktop needs Screen Recording and Accessibility
- New terminals open as Terminal tabs with Accessibility; without it, each opens in its own window
- If Terminal is already open, the first new terminal makes macOS ask once whether rApp may control Terminal. Click Allow on the Mac

When the last remote app closes, the remote computer locks itself; the next time you open an app, the controlling computer asks for the remote computer's system password (or types the remembered one). Turn this off under This Mac (本机). The login window after a restart and sleep are still not supported.

### Start your agents in an rApp terminal

- Status and one-tap approvals work only for agents running in an rApp terminal
- On your phone or tablet: tap the remote computer's 「终端」 (Terminals), then 「新建」 (New). Run `claude`, `codex`, `agy` or `opencode` in the new terminal
- On the Mac, in a terminal you already use (Terminal, iTerm, Ghostty): run `/Applications/rapp.app/Contents/MacOS/rapp-term run -- claude`. It stays in that window, and rApp sees it too. `rapp-term` is not on your PATH, so type the full path
- Sessions you started before, in iTerm, tmux or anywhere else, do not show up. Start them again in an rApp terminal; `claude --continue` picks up the conversation
- Agents inside tmux report no status, even in an rApp terminal
- When this computer runs a Host, `claude` and `codex` started in an rApp terminal are told how to reach it (`rapp host send`) and how to see which device does what (`rapp who ls`). The Host's own terminal is not. To turn it off, put `"hostHint": false` in `local/term.json`. To add a tool of your own, add a row to `"hostHintTools"`, such as `{"tool": "mytool", "how": "arg", "name": "--system-prompt"}`. agy, OpenCode and dsh-tui have no official way to take it yet, so they get nothing

Type Chinese and other IME text on the controlling computer: the writing panel composes it locally and sends it whole, while the remote computer stays in English. For the smoothest input, use the [Fcitx5](https://github.com/fcitx/fcitx5) input method; on macOS its candidates appear right under the writing panel, in the panel's own font. See [writing panel design](docs/writing-panel.md) (Chinese).

For macOS on Apple silicon, download the companion [Fcitx5 for Sumi 0.5.0.15 installer (.pkg)](https://github.com/wizlijun/rapp/releases/download/v0.10.7/Fcitx5-for-Sumi-0.5.0.15-arm64.pkg).

For access across networks, see [self-hosted relay setup](docker/relay/README.md). E2E relay connections require rApp 0.6+ on both ends; Linux v0.5.2 uses the legacy connection path. Downloads are selected separately for each platform.

Linux v0.5.2 cannot connect to macOS remote computers running 0.8+. Linux and macOS now share the workspace release version and app protocol 16; update both ends together. Build and package this source if the release page does not yet offer the matching Linux assets. Older explicit `protocol=4/5/6` addresses are rejected.

Linux supports embedded sessions, detach/reattach into native windows, and the standalone GTK client. The main window retains the last picture and draft while reconnecting. The standalone client, like its Mac counterpart, exits on an ordinary disconnect and offers an explicit take-back after takeover. Text, images and file transfers use the same current protocol as the picture connection.

Linux can share full desktops over the existing LAN/direct/relay connections on Omarchy/Hyprland, compatible wlroots compositors and X11. Hyprland toplevel export/mapping and X11 Composite also support isolated application sharing across monitors, including window focus/move/resize/close and cover protection. Remote-computer features include clipboard observation, text/image/file/typed-data paste and transfer with resume, cropped views, adaptive network saving, input-source selection, AT-SPI menus and focus/password-field hints. These interfaces are exercised on isolated Xvfb, labwc and nested Hyprland desktops. X11 text insertion requires `xdotool`; use `rapp-host check --json` to inspect availability and restart the service after upgrading.

Native support depends on the compositor and application: Hyprland's toplevel export clips popups to the parent surface; X11 can include separate popup surfaces. Menus/focus hints require AT-SPI metadata. Password entry requires confirmed Hyprland lock notifications and a same-session hyprlock/swaylock; other lockers require local unlock. GNOME/KDE Wayland portal hosting remains unavailable. Text-terminal windows require a supported terminal, a graphical login and a systemd user manager, and survive service restarts. `rapp` opens the GUI; `rapp hosts`, `rapp share`, `rapp unshare` and `rapp pipe` run the CLI. Linux updates use the package manager or replacement portable bundle.

For direct connections, allow inbound **UDP 22028** (or the service's configured UDP port) from the intended peers. Do not open an entire `2202x` range: TCP 22029 is localhost-only IPC; TCP 28000–28999 are localhost-only port mappings carried over the existing rApp connection. Neither needs a LAN firewall exception. UDP 22026 belongs to a separately deployed relay, not a normal rApp device. The Linux Local page shows the actual UDP listener, offers a read-only check of recent UFW block logs, and provides a command restricted to one peer IP. A timeout or an empty log alone does not establish whether a firewall blocked the connection.

Program status: in an rApp terminal (see [Start your agents in an rApp terminal](#start-your-agents-in-an-rapp-terminal)), CLIs that report their state over OSC 7501 show it in the session list (working, waiting for approval, asking, error), and sessions waiting for you appear in 需要你. rApp only reads the reports and answers the CLI's probe; it types into the CLI only what you send or tap. This needs Claude Code ≥ 2.1.295, Codex ≥ 0.163.0, agy ≥ 1.4.0 or OpenCode ≥ 2.4.5 on the remote computer. OpenCode does not report what it asks, so rApp reads the command off its screen; the phone shows the same buttons as its screen. "Always allow" first shows which commands it will stop asking about, then you confirm. Open the session to allow file edits and commands that cannot be shown in full. Set `"programStatus": false` in `local/term.json` to turn it off for new sessions.

Multiple text terminals: press ⌘T (Ctrl+Shift+T on non-macOS) in a text terminal to open a new one in the same directory and shell; on the remote Mac it is a new Terminal tab titled `<dir> · <prog>`. ⌘W or 结束终端 in the session menu ends the terminal (with a confirm if a program is running) and its tab closes by itself; 关闭 only stops viewing and leaves the terminal running on the remote computer.

Upgrades preserve the data directory and saved remote computers. The legacy relay configuration from 0.5.x is retired by the mainline migration; enter a current relay key to use the new relay. This is separate from preserving local data.

### Pick up your text terminals after a restart

- After the remote computer restarts, reopen your text terminals in the same directories. Where possible, the command that was running is already filled in. Click 「恢复…」 (Restore) in the device's terminal list, or run `rapp term restore` on the remote computer
- Return to the exact session you left, even with two open in one directory, when the program tells rApp how to resume it (macOS and Linux remote computers). Otherwise, for Claude Code, Codex, OpenCode and Antigravity (agy), rApp fills in the command that continues the latest conversation
- The command never runs by itself: read it, then press Enter
- Run only programs you trust: rApp trusts every program under your user account, and any of them can change the command that is filled in
- Set `"programResume": false` in `local/term.json` on the remote computer to stop using commands that programs report; this applies to terminals opened afterwards

### See what a terminal did, even after it ended

- Find a terminal you closed, with what it was for and how it ended: run `rapp term hist` on the remote computer (macOS or Linux)
- Read back what you sent, and the screen each time the program finished or asked you something: `rapp term show <id>`. It works for open terminals too. The screens need a program that reports its state, such as Claude Code, Codex or OpenCode
- The record stays on that computer and is never synced. Common keys are masked and input at password prompts is left out, but some can slip through
- Delete one for good with `rapp term restore --forget <id>`
- To stop recording, turn off 「记录终端历史」 (Record terminal history) in 「全局设置」 (Global settings) on that computer

### Put a terminal away, pick it up later

- Free the memory of a terminal you are not using, and come back to the same directory and the same conversation later: `rapp term park <session>` puts it away, `rapp term resume <session>` brings it back with the same id
- Works only on terminals opened with `rapp term open`, and only from the terminal that opened them. A terminal you opened yourself in a terminal app cannot be put away
- `park` refuses while the program is working or waiting for you; add `--force` to put it away anyway. `resume` fills in the command and waits for you to press Enter; add `--run` to run it at once
- Sometimes only the latest conversation in that directory can be picked up, and it may not be the one you left. rApp says so when that happens
- Not on Windows yet

### One Mac, several people at once

- Give each person a macOS account; each signs in, opens rApp and enters their own relay and key
- To hand an account to someone, click 「复制连接串」 (copy connect string) on its 「本机」 page and send it to them; they paste it under 「添加设备」 (add device) and are connected (the first time, on the same LAN). The string is as good as the password: send it to that person only
- Each account is a device of its own: its own apps, terminals and ports, unseen by the others
- No need to log out when switching users: text terminals and port sharing keep working in the background
- An account switched to the background can still be worked remotely, each account on its own; its rApp device password is enough (its login password is not asked), so give each account its own device password
- The Mac's owner sees whatever is on the screen: from the owner's account, 「桌面」 shows the login window or the other account on screen, and you can work it. Install it once on that Mac with `sudo rapp screen install`
- From the owner's 「桌面」 menu, 「登录窗口」 sends the screen to the login window without logging the owner out; 「看 <owner> 的桌面」 goes back to your own desktop
- The first time another account is on the screen, allow rApp to record the screen once in that account; the person there sees only the screen-recording icon in the menu bar
- Other accounts still see only their own desktop
- macOS only

### Check a computer with one command

- Run `rapp doctor`. One line per part: the service, upgrades, the data directory, disk space, the relay, the center service, terminals, the Host and its skills
- Each line that is not fine says what to do after the arrow
- `rapp doctor --net` also asks every device this one knows: online or not, which way, its version, its clock
- Exit code 0 means all fine, 8 means something to look at, 1 means something is broken. `--json` gives the same for scripts

### Windows 11 / Server 2022 (x64)

Windows supports both hosting and controlling (full desktop and single-app sharing, multi-monitor, clipboard and file transfers, text terminals, port sharing, stay-awake / no-lock, and online updates). The installer offers two resident modes:

- **System service (recommended)** (`带系统服务`): installs into `%ProgramFiles%\rapp\`, starts at boot, and supports pre-login remote sign-in, remote unlock, auto-lock, elevated windows, and UAC prompts. Security trade-offs (stated explicitly):
  1. Adds a resident `SYSTEM`-privileged service process (required for pre-login, lock screen, and UAC).
  2. With the system service installed, programs running as the machine owner can effectively drive UAC prompts through the helper.
  3. Before sign-in, the network-facing pre-login process runs as `SYSTEM` (restricted to full-desktop sharing only).
  4. The system Software SAS (`Ctrl+Alt+Del`) policy is enabled (restored to its pre-install value on uninstall).
  5. Machines that do not want these trade-offs should choose **Current user only** (`只为我安装`).
- **Current user only** (`只为我安装`): requires no administrator rights, installs into `%LOCALAPPDATA%\Programs\rapp\`, and starts after sign-in for the current user only.

**Known limits:**

1. Headless machines with no display attached have no picture (text terminals and port sharing still work).
2. In current-user mode: no pre-login connection; lock screen and UAC prompts are not visible; no remote unlock; elevated windows cannot be operated. In system-service mode, elevated windows can be operated, but focus panels and password-field hints do not apply to them.
3. Newly installed machines must be signed into once to configure relay and devices in the GUI (not CLI-only).
4. While another Windows user is actively signed in at the console, the owner cannot view desktop or app sessions.
5. No menu-bar mirroring, detached native windows, taskbar jump lists, or native inline text input.
6. Microsoft Store apps whose real process cannot be identified cannot be shared individually (they remain usable in a full-desktop session).
7. Terminal windows on the remote computer may not resize to follow the controller; the window title directory may remain at the starting directory.
8. System-intercepted keys on the controller (`Alt+Tab`, `Win` combos, `Ctrl+Alt+Del`) are sent via the key bar or window menu.
9. Built-in state rules and app profiles do not yet include Windows app entries.
10. The Windows installer is not code-signed, so Windows SmartScreen prompts on first run.
11. Local voice input on Windows is pending for a later release.

## 给 agent 的说明 (Notes for agents)

- `rapp load [设备…] [--top] [--json]`: each device's headroom (余力, 0-100), CPU, GPU, free memory, heat, tightest disk and warnings; offline devices say 不在线, old ones 版本太旧，不支持.
- `rapp load pick [--json]`: the online device that can run terminals, has no 危险 warning and the highest headroom (ties go to the lower CPU use). Exit 4 and `no_device` when none fits; exit 3 when the local service is not running.
- `--json` fields: `rapp load` prints `{ok, devices:[{id, name, local?, load:{at, headroom, tightest, term, items, disks, warnings}} | {id, name, error}]}`; `rapp load pick` prints `{ok, id, name, headroom, tightest, reason}`. `error` is `offline`, `old version` or `no data`.
- `rapp load` says 未开启 (`error: "component_off"`) for a device whose 系统资源 is switched off; `rapp load pick` skips it.
- `rapp components [device] [--json]`: a device's components (系统资源, AI 用量) with their switch and status. `rapp components on|off <component> [device]` switches one; `rapp components set <component> <json> [device]` replaces its settings. Exit 3: local service not running; exit 5: device too old, or no such component.
- `rapp tokens [device…] [--refresh] [--json]`: each device's AI subscriptions — how much of each quota window is used and when it resets (one line per account, even when several devices share it) — and today's tasks, busy time, work time, tokens and cost. Devices with AI 用量 off say 未开启 AI 用量.
- `rapp tokens tasks [device] [--today|--week|--days N]` and `rapp tokens daily [device] [--days N]`: the work sheet per task and per day. Other devices' tasks are shown only to a device that logged in with the key.
- `rapp tokens pick [--json]`: the subscription with the most quota left, on an online device that can run terminals and is not in 危险; `{ok, device, name, provider, left_pct, resets_at, reason}`. Exit 4 and `no_device` when none fits.
- `rapp tokens budget [--maze] [--json]`: this device's daily AI budget, the average tokens a day (input + cache writes + output) over the 7 days before the current share began. A share runs from noon to noon. `--maze` prints the part the Host may spend in the maze: the 「额度」 (Quota) set in Host settings, off or 5% to 30% of the daily budget. `--json` prints `{ok, week, daily, share, maze, window:{from, until}}`. 本机的日预算：这一份额度开始前 7 天每天平均用的 token（输入 + 缓存写入 + 输出），一份从中午 12 点算到第二天中午 12 点；`--maze` 打印 Host 在迷宫里能用的那一份，就是 Host 设置里的「额度」（关，或日预算的 5%–30%）。
- `rapp center backup`: this computer's copies of the center service's data. Every computer keeps the light tier (settings, device names, state rules, the directory) by default, 7 copies, one a day; the computer that runs the center keeps both tiers. `rapp center backup off|on` stops or resumes it; `rapp center backup full on` also keeps input history, pinned texts, project data and locations (3 copies; only from your own terminal, not the Host's); `rapp center backup now` takes one at once. Copies are under `local/center-backups/<store>/`. 中心服务的备份：每台电脑默认留轻的那一档，开着中心服务的那台两档都留；`full on` 也留输入历史这些。
- `rapp center restore <dir> [--yes]`: puts a copy back and runs the center service on this computer. It says first what the copy holds and what will not come back, and asks once. The data there before is renamed to `center.replaced-<time>/`, never deleted. Only from your own terminal. 用一份备份恢复中心服务，原来的数据改名留着。

## Build

Requires Rust/Cargo and Flutter with Dart 3.12.1+.

```sh
git clone https://github.com/wizlijun/rapp.git
cd rapp
```

**macOS:** Apple silicon, macOS 14+, and Xcode.

```sh
RAPP_ALLOW_ADHOC=1 ./scripts/package-macos.sh
```

Packages are written to `dist/`. Ad-hoc signing is allowed for local builds; see the [script](scripts/package-macos.sh) for signing and notarization options.

**Omarchy / Arch:** x86_64 with SSE4.2, Python 3.11+, GTK4 ≥ 4.12, GTK3, at-spi2-core, libxkbcommon, clang, cmake, ninja, pkgconf, libayatana-appindicator, libpulse, and stable Flutter ≥ 3.50.0. Set `FLUTTER=/path/to/flutter/bin/flutter` to select an isolated SDK. Older Linux engines have a GTK/OpenGL crash path fixed upstream in Flutter #192137. Packages record the selected SDK in `FLUTTER-INFO.json` and its engine digest in `BUILD-INFO.json`.

```sh
./scripts/build-linux.sh
./gui/build/linux/x64/release/bundle/rapp
```

To create Linux packages, run `./scripts/package-linux.sh` from a clean checkout; it also requires makepkg, fakeroot, and zstd. Outputs go to `dist/`. For a package-only revision, use `PKGREL=2 ./scripts/package-linux.sh`; revised artifacts go to `dist/pkgrel-2/`, retaining the earlier artifacts. `DIST_DIR` can override the output directory.

Linux 0.14.13 adds local hold-to-talk on app and terminal stages: hold Right Alt or the voice button, release to send, Esc to cancel, Tab to edit. First use downloads a verified ~142 MB model; audio is never saved or uploaded. Recognition follows the system language and needs PulseAudio or PipeWire PulseAudio. See [Linux voice behavior and verification limits](docs/superpowers/specs/2026-11-18-rapp-linux-voice-design.md).

The 0.15.2 source also includes tray sessions grouped by remote computer and favorites, screen selection in the window menu, and input history that preserves unfinished drafts and works with recording disabled. On Linux, Ctrl+V, Shift+Insert and the input panel's context-menu Paste all use the application clipboard pipeline for text and attachment blocks. Detached windows leave history and send keys to the input method while it is composing. See [macOS 0.15.1 parity and Linux validation](docs/superpowers/plans/2026-11-20-linux-0151-parity.md).

Linux 0.15.4 includes the macOS 0.15.3 single-row input history, with actions in the ⋮ / right-click menu, full-text hover previews and compact scope buttons. The time column also shrinks in narrow panels so multiline drafts retain their line count, unsent badge and menu without overflowing. See [0.15.3 parity and Linux 0.15.4 release validation](docs/superpowers/plans/2026-11-20-linux-0154-parity.md).

## License

[GNU GPL v3](LICENSE), with an [additional permission](LICENSE-APP-STORE.md) for the App Store and TestFlight.

## Acknowledgments

Thanks to the open-source projects that informed or support rApp:

- [RustDesk](https://github.com/rustdesk/rustdesk) — device connection and self-hosted relay design references.
- [Sunshine](https://github.com/SunshineStream/Sunshine) — a reference for streaming research.
- [hurryvc](https://github.com/swigger/hurryvc) — the design reference for text terminals on macOS and Windows (pseudo-terminal plus screen-state sync).
- [ConPTY](https://github.com/microsoft/terminal) (MIT, Microsoft) — bundled pseudo-console runtime (`conpty.dll` and `OpenConsole.exe`) used by Windows text terminals.
- [gascity](https://github.com/gastownhall/gascity) — the OSC 7501 probe answer and stream scanner in `rapp-term` are ported from its program-status relay, along with its recorded test captures (MIT, Copyright (c) 2026 Gas City Contributors).
- [zellij](https://github.com/zellij-org/zellij) — the program-status report parser, limits and record table in `rapp-term` are ported from its OSC 7501 implementation (MIT, Copyright (c) 2020 Zellij contributors).
- [X-ASR](https://github.com/Gilgamesh-J/X-ASR) (Apache-2.0) — the offline Chinese and English speech model on macOS, iPhone, iPad and Android. No rApp package contains it; it is downloaded to your device only when you tap Download (下载) under Speech recognition (语音识别) in settings.
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0, k2-fsa) — hosts the converted X-ASR model, and is the reference for how rApp decodes it.
- [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT, Microsoft) and [ort](https://github.com/pykeio/ort) (MIT / Apache-2.0, pyke) — run the speech model on your device.
- [voicekey](https://github.com/J3n5en/voicekey) (Apache-2.0, Copyright 2026 J3n5en) — Android's recording and recognition interface and Windows' offline recognition are adapted from it.
- [OpenASR](https://github.com/QuintinShaw/openasr) — a reference when choosing the speech model.
- [Fcitx5](https://github.com/fcitx/fcitx5) — the input method behind rApp's smooth writing-panel input.
- [markdown](https://github.com/dart-lang/tools/tree/main/pkgs/markdown) (BSD-3-Clause, the Dart project authors) — parses the Markdown documents shown on phones and tablets.
- [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (OFL-1.1, JetBrains) — the bundled terminal font.
- [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts) (MIT, Ryan L McIntyre; each icon set keeps its own licence) — the bundled Symbols Nerd Font Mono, for icons and Powerline signs in terminals.
- [Flutter](https://github.com/flutter/flutter) and [GTK](https://www.gtk.org/) — user interfaces.
- [Tokio](https://github.com/tokio-rs/tokio), [Quinn](https://github.com/quinn-rs/quinn), and [rustls](https://github.com/rustls/rustls) — networking foundations.
