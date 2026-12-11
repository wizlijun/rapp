# Linux / Omarchy vs macOS 功能对齐缺口清单与实施状态（基线 `v0.15.192`）

审计范围：对比近期 macOS（至 `v0.15.192` / `589ef35d`）全部新功能以及 `rust/`、`gui/lib/`、`gui/linux/` 中的平台门控（`target_os = "macos"` / `Platform.isMacOS` / `TargetPlatform.macOS`）。

## 缺口清单与补全状态

| # | 缺口 | 现状 / 根因 | 补全实现与状态 |
| --- | --- | --- | --- |
| 1 | **图片/视频压缩预览 (`res_preview`)** | `rust/service/src/res/preview.rs` 仅 macOS/Windows 有转换器，Linux `convert = None`。 | **已完成**：新增 `#[cfg(target_os = "linux")] LinuxConvert`（`ffprobe` + `ffmpeg` + `nice -n 10` + `-protocol_whitelist file`，JPEG q=85 短边 ≤1536 / ≤12MP，视频 720p H.264/AAC `faststart` MP4 + 实时 `pct` 进度；未装 `ffmpeg` 优雅回退）。 |
| 2 | **远端默认应用打开文件 (`res_open` / `open-file`)** | `workers.rs` `opens_files()` 不含 Linux，`rust/host-linux` 无 `open-file`。 | **已完成**：新增 `rust/host-linux/src/desktop_apps.rs` 与 `rapp-host open-file <path>`（`gio`/`xdg-mime` 解析默认 `.desktop`、拦截终端/解释器/打包器等 `RUNNERS`、`gio open`/`xdg-open` 启动并关联窗口），`workers.rs` 与 `testkit/tests/res.rs` 开放 Linux。 |
| 3 | **本机终端窗口置顶 (`rapp-term front` + 总览/AI 用量卡片点击跳转)** | `launch.rs` `front()` 在 Linux 返回 `Unsupported`；`overview.dart` / `ai_usage_card.dart` 仅允许 macOS/Windows。 | **已完成**：`launch.rs` 新增 `front_linux()`（`DESKTOP_ENV` 补入 `HYPRLAND_INSTANCE_SIGNATURE`，通过 `/proc` 从 `tty` 溯源祖先窗口 PID，支持 Hyprland `hyprctl` 与 X11 `xdotool`），开放 `overview.dart` / `ai_usage_card.dart` 并更新 `overview_test.dart`。 |
| 4 | **「打开应用」列举 Linux 已安装应用 (`list-installed` / `desktop-app:` 启动)** | `workers.rs` `with_installed()` 仅对 macOS 广播，`rust/host-linux` 无 `list-installed` 与未运行应用启动。 | **已完成**：`desktop_apps.rs` 扫描 XDG `.desktop` 应用目录（去重、过滤 `Hidden`/`NoDisplay`/`Terminal`/自身）、暴露 `rapp-host list-installed`，`server.rs` 支持 `serve --app desktop-app:<id>` 自动关联已运行或拉起新窗口，`workers.rs` 对图形化 Linux 主机开启 `installed: true`。 |
| 5 | **内置语音开关与 Linux 语音听写应用检测 (`voiceSwitchable`)** | `main_state.dart` `voiceSwitchable` 仅允许 macOS/Windows，`voice_ime.dart` 在 Linux 返回空目录。 | **已完成**：`voice_ime.dart` 增加 Linux XDG `.desktop` 目录及 `superwhisper`/`voxtype`/`nerd-dictation`/`hyprvoice` 检测，`main_state.dart` 对 Linux 放开 `voiceSwitchable`，更新 `voice_ime_test.dart` 与 `builtin_voice_test.dart`。 |
| 6 | **桌面端拖放文件到终端/写作区 (`FileDrops` on Linux GTK)** | `main.dart` 仅 macOS 监听 `FileDrops()`，`rapp_desktop.cc` 未派发 `rapp/attach` 拖放事件。 | **已完成**：`gui/linux/runner/rapp_desktop.cc` 注册 `rapp/attach` 频道（`drag`/`drag_end`/`drop` 携带坐标和路径，若终端未接管则自动回落到原 `drop_files` 串流应用路径），`main.dart` 对 Linux 启用 `FileDrops().listen()`。 |
| 7 | **自定义写作区快捷键 (`setComposerHotkey`)** | 审计发现 `main_state.dart` 仅 macOS 调 `port?.setComposerHotkey(...)`。 | **已确认无缺口**：Linux/Windows 的键盘事件由 Flutter `main_window.dart` / `WorkerSessionPort` / `FlutterEditor` 直接处理（无需 macOS 原生 Swift runner 预拦截）。 |
| 8 | **后台应用静默状态探测 (`QUIET_HOST` / `peek.rs`)** | `host-linux` 已有 `ProbeMarks` 静默会话基础设施，但尚未实现 Vision/OCR `StateRules` 规则评估引擎。 | **暂不强行开启（诚实留白）**：无规则评估器时开启会导致每次 `peek` 白等 6s 超时；需后续独立引入 Linux OCR/规则引擎后再开放 `QUIET_HOST`。 |

## 非缺口（macOS 系统/硬件固有项，Linux 不适用）

- macOS 登录窗口 pre-login 守护进程（`rapp screen install` / `/dev/console` 多账户跟随）
- macOS Ghostty AppleScript 标签级窗口缩放
- macOS Dock 图标频道 / APFS `com.apple.lastuseddate#PS` 属性
- WeChat X-ASR Apple Silicon `aarch64` 专用内核（Linux 使用本地 Whisper GGML）
- Claude Code `Bash(osascript *)` 权限提醒（macOS 专有风险）
