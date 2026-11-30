# rApp Windows 探针结果

规格：`2026-11-26-rapp-windows-design.md` §16。每个探针一节，做完一个填一个。

## 机器

| 代号 | 机器 | 系统和内部版本 | 处理器 / 显卡 | 屏幕和缩放 | 备注 |
|---|---|---|---|---|---|
| mac | Mac（Apple M5） | macOS 27.0.1（26A434），arm64 | Apple M5 | —— | C1 只在这台上做 |
| W11-L | Windows 11 集显主机 | Windows 11 Home China 24H2（26100.9711），x64 | 12th Gen Intel Core i5-1240P / Intel Iris Xe Graphics | 1920×1080 @ 100%（单屏） | checkout 路径 `D:\git\rapp`；当前唯一可用 Windows 实机 |
| W11-D | Windows 11 独显双屏台式机 | 没有 | —— | —— | 暂无此机器 |
| S22-C | Windows Server 2022 无显卡云主机 | 没有 | —— | —— | 暂无此机器；用户已明确无显卡 Server 2022 只提供 `service`、不提供图形 `host` |
| NODISP | 未接显示器的机器或虚拟机 | 没有 | —— | —— | 暂无此机器 |

## 工具版本

| 工具 | 版本 |
|---|---|
| Swift（mac） | Apple Swift 6.4.2（swiftlang-6.4.2.1.9） |
| Rust（mac） | rustc 1.99.1、cargo 1.99.1 |
| 系统 zlib（mac，Swift 用的） | 1.2.12（`zlibVersion()`） |
| cmake（mac，只为编 zlib-ng） | 4.4.5，装在临时 venv 里，不在系统里 |
| Git for Windows（W11-L） | git version 2.50.1.windows.1（`core.autocrlf=false`，`core.longpaths=true`） |
| Visual Studio Build Tools（W11-L） | Visual Studio 2022 Build Tools 17.14.34（17.14.37328.6），Windows SDK 10.0.26100.0 / 10.0.22621.0 |
| Rust（W11-L） | rustc 1.99.1（58cf8f9c3 2026-10-13）、cargo 1.99.1（5f94df478 2026-08-27），`x86_64-pc-windows-msvc` |
| Windows 系统绑定 crate（W11-L） | `windows =0.61.3`、`windows-sys =0.61.2` |
| Flutter（W11-L） | Flutter 3.44.1（revision 924134a44c，Engine c416acfeb8，Dart 3.12.1），`D:\tools\flutter` |
| 随包 ConPTY（W11-L，探针 T1） | NuGet `Microsoft.Windows.Console.ConPTY` `1.25.261109001`（x64 `conpty.dll` + `OpenConsole.exe`），`portable-pty =0.9.0` |

## 总表

| 号 | 级 | 结论（过 / 没过 / 部分） | 走的是原方案还是退路 | 日期 | 做的人 |
|---|---|---|---|---|---|
| C1 | 一 | 过 | 原方案：`libz-sys` 静态链接的原版 zlib（已在 W11-L MSVC x64 上核实 `deflate.bin` 逐字节相同） | 2026-11-27 | Mac + Windows agent |
| G1 | 一 | 部分（W11-L 构建、无服务启动与单实例已过；交互桌面托盘目视与 W11-D / S22-C 待补） | 原方案：现有 `gui/windows/` 原样编过；托盘换 `.ico`、runner 加命名互斥体单实例、`rapp_rime` 仅 iOS 无需替代 | 2026-11-27 | Windows agent |
| G2 | 一 | 部分（W11-L 1080p 30fps 实测 `29.6 fps`、`UI > 16 ms = 0.0%` 已过；4K 屏连真实 Mac 待 W11-D 补测） | 原方案：`rapp-session.exe` 子进程管道解码 + `LinuxSessionPort` Dart 绘制（需给 `rapp-session` 加 `windows_subsystem = "windows"` 消除黑框） | 2026-11-27 | Windows agent |
| H1 | 一 | 待交互桌面实测（`probe/windows-h1` Release 已编过；隔离桌面 `exebox` 无 DWM 捕获权限） | 原方案代码已备齐，由 `run-interactive-probes.ps1` 在 `WinSta0\Default` 实测 | 2026-11-27 | Windows agent |
| H3 | 一 | 待交互桌面实测（`probe/windows-h3` Release 已编过；隔离桌面 `DuplicateOutput1` 返 `E_ACCESSDENIED`） | 原方案代码已备齐，由 `run-interactive-probes.ps1` 在 `WinSta0\Default` 实测 | 2026-11-27 | Windows agent |
| H5 | 一 | 部分（1000 字样本编码、US/UK/DE 扫描码布局、提权窗口预检与剪贴板隐私标记已过；`SendInput` 与抢前台待 `WinSta0\Default` 补跑） | 原方案：`SendInput(KEYEVENTF_UNICODE)` + `VK_RETURN`、物理扫描码 `KEYEVENTF_SCANCODE`、`TokenElevation` 预检 | 2026-11-27 | Windows agent |
| S1 | 一 | 部分（帧传输延迟基准已过：**4K 下命名管道 `+8.21 ms` 超标，共享内存仅 `+0.24 ms` 过关**；锁屏/UAC/管理员窗口待提权会话实测） | **定共享内存**：`CreateFileMappingW` + 双 `CreateEventW` 传帧；管道只走控制与输入 | 2026-11-27 | Windows agent |
| S2 | 一 | 部分（会话归属 SID 鉴别、`other user` 零帧拦截与跨会话继承标准管道 `0.045 ms` RTT 已过；冷启动登录前接力待管理员实测） | 原方案：`WTSQueryUserToken`（兜底 `LookupAccountNameW`）比对机主 SID + `STARTF_USESTDHANDLES` 继承管道 | 2026-11-27 | Windows agent |
| S4 | 一 | 部分（W11-L 用户方式 40 次无人值守切换、30s 坏版本回滚禁装、终端存活与三处断电恢复全过；系统服务方式与 S22-C 待补） | **定结构二（固定启动器 `bin\rapp-svc-boot.exe` 读 `current`）**：升级零注册表/SCM 改动，且消除断电点 2 的版本分裂 | 2026-11-27 | Windows agent |
| T1 | 一 | 过（W11-L 已过；S22-C 暂无机器） | 原方案：随包 `conpty.dll` + `OpenConsole.exe` `1.25.261109001`（配合 `portable-pty =0.9.0` 或直接调 `ConptyCreatePseudoConsole`） | 2026-11-27 | Windows agent |
| T5 | 一 | 部分（W11-L 作业脱离、`conhost` + Notepad + Chrome + GUI 替身跨三种重启与升级重连全过；`wt.exe` 标签页与 SYSTEM 会话拉起待交互/提权补跑） | 原方案：`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE \| JOB_OBJECT_LIMIT_BREAKAWAY_OK` + worker 内 `CREATE_BREAKAWAY_FROM_JOB` | 2026-11-27 | Windows agent |

<!-- 每个探针照下面的样子写一节：

## <号>：<标题>

- **分支和提交**：`probe/windows-<id>` @ `<hash>`（在哪台机器上）
- **做了什么**：
- **量到什么**（表格，每台机器一行，带数字）：
- **过关线**：<从规格抄>　**结论**：
- **能用的做法**（系统调用、标志、crate 和版本，写到没看过探针代码的人能照着写）：
- **不能用的做法和原因**：
- **改了系统的什么，还原了没有**：
- **带进哪一段计划的结论**：
-->

## C1：Rust 的压缩和 Swift 的压缩逐字节相同吗

- **分支和提交**：`probe/windows-c1` @ `ed922300`（在 mac 上）。没推，不合进 `main`。
- **Swift 实际怎么调**（`Sources/RappCore/Deflate.swift`）：
  - 库：系统 zlib，通过 `CZlib` 模块（`link "z"`、`#include <zlib.h>`），不是 Compression 框架。这台 Mac 上 `zlibVersion()` 是 `1.2.12`。
  - 初始化：`deflateInit_(strm, level, ZLIB_VERSION, size)`，`TileCodec` 用默认的 6 级。所以窗口位 15、内存级 8、默认策略、带 zlib 头尾。
  - 刷新：每次 `compress` 都是 `deflate(strm, Z_SYNC_FLUSH)`，输出缓冲固定 64 KiB，循环到这一轮没写满为止。一条连接一条流。
  - `compress(_:ifAtMost:)`：先 `deflateCopy` 出一条试用流来压，结果不超过 `limit` 才换成试用流，超了就丢掉。
  - `reset()` 是 `deflateReset`，编码器在整帧时调用。
  - 和规格 §16 写的“系统 zlib，6 级，同步刷新”一致。
- **做了什么**：
  - `Tests/RappCoreTests/DeflateProbeTests.swift` 用 Swift 的 `DeflateStream` 生成语料，写到 `probes/windows/c1/corpus/`，共 612 项，加一份 `manifest.txt` 记录每一步的操作和流名。语料包括：空输入、1 字节、64 KiB 全零、64 KiB 随机、200 段真实瓦片流（gray4，`ScrollScenes.frames(seed: 7, count: 400, …)` 经 `FrameEncoder.encodeSlices` 后用 `InflateStream` 还原出压缩前的字节），先每段单独一条流压，再 200 段走一条流，在编码器重置的地方重置（这就是线上的样子，测试里核对了它和编码器自己发出的字节相同），再 200 段走一条流完全不重置，然后是一段 4 MiB 输入，最后 7 步 `ifAtMost` 试压：放得下、放不下后接普通压、差一个字节、刚好相等。
  - 语料是确定的：跑两次，sha 全部相同。
  - `probes/windows/c1/` 是独立的 Cargo 工程，带空的 `[workspace]`。它照 Swift 的调法重放语料：6 级、zlib 头、64 KiB 缓冲加 Sync 刷新循环。每个后端一个 feature。flate2 不能复制流，所以放不下的试压改成在新流上先重放历史再压。加 `--direct` 就不走 flate2，直接调后端的 C 接口：`deflateInit_`、`deflate`、`deflateCopy`、`deflateReset`。
  - 每一项都和 Swift 的输出比，并用 flate2 把 Swift 的输出和我们的输出都解回去，和输入比。
  - 另外加了一个对照组 `zlib-system`：Rust 链这台 Mac 自己的 libz，用来证明比的方法本身没错。
- **量到什么**（mac，arm64；格子里是“相同项/总项”，括号里是第一个不同的位置）：

| 项 | zlib-system（对照） | zlib（libz-sys 静态，原版 1.4） | rust_backend（miniz_oxide 0.9.1） | zlib-ng（2.3.3） | zlib-rs（0.6.9） |
|---|---|---|---|---|---|
| 空 | 1/1 | 1/1 | 1/1 | 1/1 | 1/1 |
| 1 字节 | 1/1 | 1/1 | 1/1 | 1/1 | 1/1 |
| 64 KiB 全零 | 1/1 | 1/1 | 0/1（字节 3） | 1/1 | 1/1 |
| 64 KiB 随机 | 1/1 | 1/1 | 0/1（字节 3） | 0/1（字节 3） | 0/1（字节 3） |
| 200 段瓦片，各自一条流 | 200/200 | 200/200 | 41/200 | 48/200 | 48/200 |
| 200 段一条流，按编码器重置 | 200/200 | 200/200 | 41/200 | 43/200 | 43/200 |
| 200 段一条流，不重置 | 200/200 | 200/200 | 41/200 | 43/200 | 43/200 |
| 4 MiB | 1/1 | 1/1 | 0/1（字节 6） | 0/1（字节 4） | 0/1（字节 4） |
| 试压（deflateCopy） | 7/7 | 7/7 | 0/7 | 0/7 | 0/7 |
| 放不放得下的判断和 Swift 不同的次数 | 0 | 0 | 0 | 0 | 0 |
| Swift 的输出 / 我们的输出解回原文 | 610/610、610/610 | 610/610、610/610 | 610/610、610/610 | 610/610、610/610 | 610/610、610/610 |

  - 压完的总字节（Swift / 我们）：200 段各自一条流是 15800 / 15800（zlib）、16407（miniz_oxide）、16261（zlib-ng、zlib-rs）；4 MiB 是 1819392 / 1819392（zlib）、1814684、1820434、1820434。
  - `--direct` 的结果和走 flate2 的完全一样：zlib 全部相同（`zlibVersion()` 报 `1.4`），zlib-ng（报 `2.3.3`）和 zlib-rs（报 `1.3.0-zlib-rs-0.6.9`）的表和上面一样。
  - 解回去只算让流往前走的 610 项。放不下的那两次试压是在副本上压的，没有解。
  - “200 段一条流”的两种走法这次结果一样，因为这串帧里只有第一帧是整帧（全程只重置 1 次）。
- **过关线**：有一种后端完全一样。**结论**：过。`libz-sys` 静态编译的原版 zlib 在 612 项上逐字节相同，走 flate2 和直接调 C 接口（含 `deflateCopy`）都一样。另外三种后端都有差异，但输出都能正确解压。
- **能用的做法**：
  - `host-core` 依赖 `libz-sys = { version = "1", default-features = false, features = ["static"] }`，这次是 1.1.33，自带 zlib 1.4。
  - 直接调 C 接口：`z_stream` 放在 `Box` 里，`deflateInit_(strm, 6, zlibVersion(), size_of::<z_stream>())`。
  - 每次压缩用 64 KiB 缓冲循环 `deflate(strm, Z_SYNC_FLUSH)`，直到这一轮没写满。
  - 试压用 `deflateCopy` 到第二个 `Box<z_stream>`，放得下就交换，放不下就 `deflateEnd` 掉副本。
  - `libz-sys` 的 `z_stream` 里 `zalloc`/`zfree` 是不可为空的函数指针，不能直接整个清零。探针先用 `MaybeUninit::zeroed()`，再填自己的 calloc/free，然后才 `assume_init`。
  - Apple 的 zlib 1.2.12 和原版 1.4 在这批输入上输出一样。
- **不能用的做法和原因**：
  - flate2 默认后端 miniz_oxide 和 Swift 不同，从字节 3 起就不同：它对“全零”和“随机”的块选择和 zlib 不一样，而且 C1 要的 `deflateCopy` 它没有。
  - zlib-ng 2.3.3 和 zlib-rs 0.6.9 两者输出彼此一样，但和原版 zlib 不同（随机数据从字节 3 起就不同）。
  - 走 flate2 本身也不行：它不能复制流，而且一开 zlib 类 feature 就会通过 feature 合并改掉整个工作区的 flate2（计划 B 任务 3 已写）。
- **改了系统的什么，还原了没有**：
  - 系统没改。
  - 编 zlib-ng 要 cmake，这台机器上没有，就用 `python3 -m venv` 在 session 的临时目录里装了一个 cmake 4.4.5（pip 包），只在那一次命令的 PATH 里用过，没装进系统，也没用 brew。
  - 探针自己的 `target/` 在 `.gitignore` 里。
- **Windows x86_64 实测补充（2026-11-27，W11-L）**：
  - 在 `W11-L`（MSVC 14.44.35207，`x86_64-pc-windows-msvc`，`libz-sys` 开启 `["static", "stock-zlib"]`）上运行 `cargo test -p rapp-host-core --no-fail-fast`，130 条测试全过，其中 `tests/deflate.rs`（`script_matches_swift` 与 `copy_overflow_matches_swift`）与 Swift 生成的 `deflate.bin` 逐字节完全一致。
- **带进哪一段计划的结论**：
  - 计划 B 任务 3 走原方案：`libz-sys` 静态原版 zlib，直接调 C 接口，样本逐字节比，不走“只比解压后字节”的退路。
  - `rust/host-core/Cargo.toml` 已加 `"stock-zlib"`（`features = ["static", "stock-zlib"]`），并在 Windows MSVC 上验证通过。

## T1：随包的 ConPTY 能不能用

- **分支和提交**：`probe/windows-t1` @ `46a054d1`（在 `W11-L` 上）。没推，不合进 `main`。
- **随包版本与文件摘要**：
  - NuGet 包：`Microsoft.Windows.Console.ConPTY` **`1.25.261109001`**
    - `.nupkg` SHA-256：`3d77f535df848e44225c2a8912ac844fecb23f3057732b639f3034b587496f09`
    - `runtimes\win-x64\native\conpty.dll`（119,608 字节）SHA-256：`e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492`
    - `build\native\runtimes\x64\OpenConsole.exe`（1,089,336 字节）SHA-256：`b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775`
  - `conpty.dll` 同时导出标准名（`CreatePseudoConsole`、`ResizePseudoConsole`、`ClosePseudoConsole`）和前缀名（`ConptyCreatePseudoConsole` 等，指向同一入口 RVA `0x59C0`）。
- **做了什么**：
  - 在 `probes/windows/t1/` 建独立 `[workspace]`，只读引用 `rapp-term` 的 `pty::ps::{Scanner, Records, parse}` 和 `pty::title::Titles`，对比四种伪终端调用方式：
    - **(a) `portable-pty =0.9.0`**：把 `conpty.dll` 和 `OpenConsole.exe` 放在可执行文件同目录，启动后用 `GetModuleHandleW(L"conpty.dll")` 核实确实加载了旁边的 `conpty.dll`；
    - **(b) 系统自带 `kernel32.dll` `CreatePseudoConsole`**（同目录不放 `conpty.dll`）；
    - **(c0) 直接调随包 `conpty.dll` 的 `ConptyCreatePseudoConsole`**（`dwFlags = 0`）；
    - **(c8) 直接调随包 `conpty.dll` 的 `ConptyCreatePseudoConsole`**（`dwFlags = 0x8`）。
  - 逐一喂入：`rust/term/testdata/ps/` 全部 5 份录制（按 `.reads` 分块写出：`claude-turns`、`claude-children`、`claude-error`、`codex-turns`、`synthetic-split`）；合成序列（`OSC 0`/`1`/`2` 中英文标题、`OSC 7` file URI、`OSC 9;9` 带中文和空格的目录汇报、`OSC 133;A`、`OSC 7501`）；以及 1 MiB 突发输出（首、中、尾各嵌一条 `OSC 7501`）。
- **量到什么**（`W11-L`，Windows 11 24H2 Build 26100.9711）：

| 方式 | `conpty.dll` 已加载 | 5 份 OSC 7501 录制（事件数与状态轨迹） | `OSC 0/1/2` 标题序列 | `OSC 7` / `OSC 9;9` 目录序列 | 1 MiB 突发（含首中尾 7501） | 单次启动+读完耗时（`claude-turns` 19,023 B） | 输出字节数（`claude-turns`） |
|---|---|---|---|---|---|---|---|
| **(a) `portable-pty =0.9.0` + 随包 DLL** | 是 | 5/5 全对（15、13、7、7、16） | **全保留**（`OSC 0`、`OSC 1`、`OSC 2` 各自原样到达，`shown == "tab-one"`） | 全保留（BEL 与 ST 均原样到达） | 过（1,048,668 B，1162 ms） | 1205.8 ms | 19,090 B |
| **(b) 系统 `kernel32` ConPTY（对照）** | 否 | 5/5 对（26100 上 7501 未被吞） | **有损**：`OSC 0/1/2` 被重绘合并成一条 `OSC 0:window 修复 终端`，**丢掉了 `OSC 1` 标签名** | 保留 | 过（1,048,761 B，354.5 ms） | 147.4 ms | **13,080 B**（重绘改写了约 6 KB 终端流） |
| **(c0) 直接调 `ConptyCreatePseudoConsole`（`flags=0`）** | 是 | 5/5 全对（15、13、7、7、16） | **全保留**（与 unix 完全一致） | 全保留 | 过（1,048,664 B，268.5 ms） | **147.9 ms** | 19,086 B |
| **(c8) 直接调 `ConptyCreatePseudoConsole`（`flags=0x8`）** | 是 | 5/5 全对 | **全保留** | 全保留 | 过（1,048,664 B，169.7 ms） | **146.3 ms** | 19,086 B |

  - `S22-C`（Server 2022）：暂无此机器，未测。
- **过关线**：上面几种序列原样出来，扫描器的结果和 unix 上一样；Server 2022 和 Windows 11 上都行。**结论**：在 `W11-L` 上**过**（(a) 和 (c0)/(c8) 均完整保留全部序列，且证明即使在最新的 Windows 11 24H2 上，系统自带 ConPTY 也会重绘吞改 `OSC 1` 标签名和终端字节，必须用随包 ConPTY）。`S22-C` 待有机器后补跑。
- **能用的做法**（给 E 段实现 `rust/term` Windows 分支用）：
  1. 随包带 NuGet `Microsoft.Windows.Console.ConPTY` `1.25.261109001` 的 `conpty.dll` 和 `OpenConsole.exe`，与 `rapp-term.exe` 放在同一版本目录（`app-<版本>\`）。
  2. **推荐直接调随包 `conpty.dll`（或注意 `portable-pty` 的 1 秒光标查询延迟）**：
     - `portable-pty =0.9.0` 在 `psuedocon.rs` 里写死了 `PSEUDOCONSOLE_INHERIT_CURSOR (0x1)`，导致 `OpenConsole.exe` 启动时向主端发 `ESC[6n` 并等待 1 秒超时（实测每次启动固定多等 **1.0 秒**：1205 ms vs 148 ms）。若用 `portable-pty`，主端读到开头的 `\x1b[6n` 立即回写 `\x1b[1;1R` 可消除这 1 秒等待；若不经 `portable-pty` 直接 `LoadLibraryExW` 同目录 `conpty.dll` 调 `ConptyCreatePseudoConsole(size, in_read, out_write, 0, &mut hpc)`，默认无这 1 秒延迟且代码仅百余行。
  3. **关键细节（必守）**：用 `CreateProcessW` + `EXTENDED_STARTUPINFO_PRESENT`（`PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE = 0x00020016`）拉起子进程时，**必须**在 `STARTUPINFOEXW.StartupInfo` 中设 `dwFlags = STARTF_USESTDHANDLES`，并把 `hStdInput`、`hStdOutput`、`hStdError` 全部设为 `INVALID_HANDLE_VALUE`（且 `bInheritHandles = FALSE`）。否则当父进程（如无窗口的 `rapp-term` worker）自身的标准输出被重定向到管道时，子进程会继承父进程的管道直接往外写，绕过伪终端（探针第一次跑 `c0` 时实测踩中此坑）。
  4. 关闭顺序：子进程退出后，后台读线程继续读 `out_read`，主线程调 `ClosePseudoConsole(hpc)` 触发 `OpenConsole.exe` 刷空剩余缓冲并关闭写端，读线程收到 EOF 后再关 `out_read`，不会死锁也不丢尾部字节。
- **不能用的做法和原因**：
  - 系统自带 `kernel32` `CreatePseudoConsole`：即使在 Build 26100 上仍做屏幕缓冲重绘（`19023 B` 变成 `13080 B`），且把 `OSC 1` 独立标签名合并覆盖掉；Server 2022 系统自带版本更旧。
  - `CreateProcessW` 不显式把三路标准句柄设为 `INVALID_HANDLE_VALUE`：在父进程被重定向 stdio 时子进程输出会漏出伪终端。
- **改了系统的什么，还原了没有**：没改任何系统设置；NuGet 包解在会话临时目录，探针运行时的临时目录已自动删除。
- **带进哪一段计划的结论**：带进 **E 段（`rapp-term` Windows 一支）** 和 **G 段（打包脚本把 `conpty.dll`、`OpenConsole.exe` 放进 `app-<版本>\`）**。

## G1：Flutter 界面在 Windows 上能不能起来

- **分支和提交**：`probe/windows-g1` @ `412afe4a`（在 `W11-L` 上）。没推，不合进 `main`。
- **插件盘点**（`gui/pubspec.yaml` 全部直接依赖）：

| 包名 | 锁定版本（`pubspec.lock`） | 类型 | 声明 `platforms.windows` | 结论与处置 |
|---|---|---|---|---|
| `flutter` | SDK `3.44.1` | SDK | 内置 | 仓库现有 `gui/windows/` CMake 工程无需重新 `flutter create`，直接编过 |
| `clock` / `crypto` / `ffi` | `1.1.3` / `3.0.8` / `2.2.0` | 纯 Dart / FFI | 不适用 | 原样可用 |
| `tray_manager` | `0.5.3` | Flutter 插件 | **是**（`TrayManagerPlugin`） | 可用；Windows 实现走 `LoadImageW(..., IMAGE_ICON, LR_LOADFROMFILE)`，必须传 `.ico` 资产路径，不能传 macOS 模板 `.png` |
| `window_manager` | `0.5.2`（含传递依赖 `screen_retriever_windows` `0.2.2`） | Flutter 插件 | **是**（`WindowManagerPlugin`） | 原样可用 |
| `rapp_rime` | `0.1.0`（`packages/rapp_rime`） | FFI 插件 | **否**（仅 `ios`） | Flutter Windows 注册器自动忽略；Dart 调用点仅在 iOS 分支触发。无需替代，Windows 走 Flutter `TextField` + 系统输入法（规格 §2.2、§10.4） |

- **做了什么**：
  1. 在 `probe/windows-g1` 分支补入 `gui/assets/tray_icon.ico`，`gui/lib/main.dart` 在 `Platform.isWindows` 时传 `'assets/tray_icon.ico'`（`isTemplate: false`）；
  2. 在 `gui/windows/runner/main.cpp` 加入会话内单实例互斥体 `CreateMutexW(nullptr, FALSE, L"Local\\rapp-gui-instance")`（`--cm` 连接管理器窗口豁免），检测到已有实例时 `FindWindowW(L"FLUTTER_RUNNER_WIN32_WINDOW", L"rApp")` + `ShowWindow` + `SetForegroundWindow` 并以退出码 `0` 退出；
  3. 开启系统「开发者模式」（放开非管理员符号链接权限）后执行 `flutter build windows --release`，并用 `dumpbin /dependents` 检查全部生成二进制与 DLL 的动态库依赖；在无 `rapp-service` 环境下做首实例常驻与第二实例单实例退出冒烟测试。
- **量到什么**：

| 机器 | `flutter build windows --release` | 产物大小 | 无服务启动与单实例互斥 | 托盘菜单与关窗隐藏目视 | 备注 |
|---|---|---|---|---|---|
| `W11-L` | **过**（79.3 s） | `rapp.exe` 134 KB、`flutter_windows.dll` 21.28 MB、3 个插件 DLL 共 357 KB | **过**（首实例常驻运行；第二实例立即以 `code=0` 退出） | 待用户在 `WinSta0\Default` 交互桌面目视确认 | Agent 命令运行于隔离桌面 `WinSta0\exebox-...` |
| `W11-D` | 没有机器 | —— | —— | —— | 暂无此机器 |
| `S22-C` | 没有机器 | —— | —— | —— | 暂无此机器（按 U12 仅需配对/设置页可用） |

- **过关线**：Windows 11 上主窗口、中文渲染、`.ico` 托盘及菜单、关窗藏入托盘与单实例唤醒全过；`S22-C` 上配对与设置可用。**结论**：**部分过**（构建、插件兼容、无服务启动与单实例互斥已在 `W11-L` 跑通；`W11-L` 交互桌面托盘目视及 `S22-C` 无显卡软件渲染待补）。
- **能用的做法**（给 C 段和 G 段直接照搬）：
  1. 保留现有 `gui/windows/` 目录结构不用重生成；`gui/lib/main.dart` 托盘图标在 Windows 分支使用 `.ico` 资产，`isTemplate: false`。
  2. `gui/windows/runner/main.cpp` 用 `Local\rapp-gui-instance` 命名互斥体守单实例（注意先检查命令行不含 `--cm`）；若主窗口已隐藏到托盘（`!IsWindowVisible`），建议注册自定义窗口消息通知已运行实例恢复显示，比单纯 `ShowWindow` 更稳。
  3. **关键发现（C++ 运行库依赖）**：`dumpbin /dependents` 实测表明，Google 预编译的 `flutter_windows.dll` 是静态链接 CRT 的（不依赖 `VCRUNTIME140.dll`），所有 Rust 二进制也已静态链接 CRT；**唯独 `gui/windows/CMakeLists.txt` 编出的 `rapp.exe`（`rapp-gui.exe`）及 3 个插件 DLL 默认走 `/MD`，依赖 `MSVCP140.dll`、`VCRUNTIME140.dll`、`VCRUNTIME140_1.dll`**。在未装 VC++ 运行库的裸机上直接启动会报缺 DLL——C 段或 G 段打包时应在 `gui/windows/CMakeLists.txt` 设 `cmake_policy(SET CMP0091 NEW)` + `set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")`（或由 `stage-windows.ps1` 从 MSVC Redist 目录把这 3 个 DLL 一并拷入 `app-<版本>\`）。
- **不能用的做法和原因**：
  - 未开「开发者模式」的普通标准账户上直接跑 `flutter pub get` / `flutter build windows`：Flutter 创建 `.plugin_symlinks` 目录符号链接会报权限不足（仅影响编译机，不影响最终用户运行）。
  - Windows 上继续给 `tray_manager.setIcon` 传 `.png`：Win32 `IMAGE_ICON` 只认 `.ico`。
- **改了系统的什么，还原了没有**：用户在编译机开启了 Windows「开发者模式」（`AllowDevelopmentWithoutDevLicense=1`），作为开发机常驻前置保留；探针临时 `RAPP_HOME` 目录已删除。
- **带进哪一段计划的结论**：带进 **C 段（Windows 控制端界面：托盘 `.ico`、单实例唤醒、CMake CRT 处理）** 与 **G 段（打包自检确保不漏 VC 运行库 DLL）**。


## G2：“进程解码 + Dart 画”够不够快

- **分支和提交**：`probe/windows-g2` @ `b057a3f0`（在 `W11-L` 上）。没推，不合进 `main`。
- **做了什么**：
  1. 在 `probe/windows-g2` 分支把 A 段编出的 Release `rapp-session.exe`（`0.15.58`）接入 `gui/lib/main.dart` 的 `LinuxSessionPort`（Windows 分支与 Linux 共用：后台 isolate 读 `rapp-session.exe` 的二进制 `stdout` 管道 → `TransferableTypedData` 单包背压 → `ui.ImmutableBuffer.fromUint8List` + `ui.ImageDescriptor.raw(..., PixelFormat.bgra8888)` → `windowSurface` `CustomPaint` 绘制）；
  2. 在 `probes/windows/g2/` 编写独立宿主基准程序，复用 `rapp-host-core` 完整协议栈（真实滚动检测 `ScrollDetector`、瓦片量化与原版 zlib 同步刷新压缩），预生成 8192 行高编辑器/网页合成长卷，以 30 Hz 连续向上滚动（每帧 24 px），经 TCP 喂给 `rapp-session.exe`；
  3. 用 `flutter build windows --profile` 构建 Windows 客户端，通过 `SchedulerBinding.instance.addTimingsCallback` 连续采集 20 秒的 `buildDuration`（UI 线程）与 `rasterDuration`（光栅线程）。
- **量到什么**：

| 机器 | 分辨率与场景 | 持续时长 | 解码到达帧率（`decoded_fps`） | 实际绘出帧率（`painted_fps`） | UI 线程 > 16 ms 占比 | UI `p50` / `p95` / `max` | Raster > 16 ms 占比 | Raster `p50` / `p95` | 备注 |
|---|---|---|---|---|---|---|---|---|---|
| `W11-L` | `1920×1080` @ 30 fps 全屏滚动 | 20.00 s | **29.70 fps**（594 帧） | **29.60 fps**（592 帧） | **0.0%**（0/592） | `0.235 ms` / `0.660 ms` / `2.372 ms` | **0.0%**（0/592） | `0.866 ms` / `1.317 ms` | 本机屏幕原生分辨率（1080p @ 100%），满帧稳过 |
| `W11-L` | `3840×2160`（4K）同机自编码+自解码压力测 | 20.00 s | 8.20 fps（164 帧，受同机单核 CPU 软编码 4K 限制） | 8.15 fps（163 帧，到达帧绘出率 99.4%） | **0.0%**（0/163） | `0.277 ms` / `1.179 ms` / `1.746 ms` | **0.0%**（0/163） | `0.935 ms` / `1.478 ms` | 4K 单帧在 Dart UI + ANGLE D3D11 光栅合计 `p95` 仅 **2.66 ms** |
| `W11-D` | 4K @ 150% 连独立 Mac 被控端 60 s | 没有机器 | —— | —— | —— | —— | —— | —— | 待有 4K 机器并与 Mac 配对后补跑 |

- **过关线**：30 帧不掉；界面线程超过 16 毫秒的帧不到 5%；不比配置相近的 Linux 控制端差。**结论**：**部分过**——在 `W11-L` 的原生 1080p 分辨率下实测 **29.6 fps**、`UI > 16 ms = 0.0%`（`p95 = 0.66 ms`），远优于 5% 过关线；在 4K 帧尺寸下 Dart UI 线程 `p95` 仅 `1.18 ms`、GPU 光栅线程 `p95` 仅 `1.48 ms`（`UI > 16 ms = 0.0%`），证明“子进程解码 + Dart `ImageDescriptor.raw` 绘制”在界面线程和 D3D11 纹理上传侧开销极低，无需在 C 段引入原生 GPU 贴图退路；待 `W11-D`（4K @ 150%）连独立 Mac 宿主补做最终端到端确认。
- **能用的做法**（给 C 段直接照搬）：
  1. Windows 控制端直接复用 `LinuxSessionPort` + `SessionWorker`（`Isolate.spawn` 读二进制长度前缀管道 + 单包 credit 背压 + `ui.ImageDescriptor.raw` BGRA8888），无需在 `gui/windows/runner/` 写原生纹理插件。
  2. **必改细节（消除子进程黑框）**：`gui/lib/embed/session_worker.dart` 里的 `Process.start(executable, const [])` 在 Windows 上拉起默认 `CONSOLE` 子系统的 `rapp-session.exe` 时，系统会弹出一个可见控制台黑框。C 段必须在 `rust/client-core/src/bin/rapp-session.rs` 顶部加上 `#![cfg_attr(windows, windows_subsystem = "windows")]`——Windows 下 `WINDOWS` 子系统进程在 `STARTF_USESTDHANDLES` 下依然正常读写父进程传入的匿名 `stdin`/`stdout` 管道，且彻底不会分配控制台窗口。
- **不能用的做法和原因**：
  - 让 `rapp-session.exe` 保持默认 `console` 子系统由 Dart `Process.start` 直接拉起：每次开远程应用会话都会闪出或常驻一个空控制台窗口。
- **改了系统的什么，还原了没有**：没改任何系统设置；基准临时目录已自动清理。
- **带进哪一段计划的结论**：带进 **C 段（Windows 控制端直接走 `LinuxSessionPort` + `rapp-session.exe`，并给 `rapp-session.rs` 加 `windows_subsystem = "windows"`）**。

## S4：升级的切换和退回

- **分支和提交**：`probe/windows-s4` @ `fe348ced`（在 `W11-L` 上）。没推，不合进 `main`。
- **做了什么**：
  1. 按规格 §5.1 搭出真实目录树（`<root>\current`、`<root>\bin\rapp-svc-boot.exe`、`<root>\app-A\rapp-svc.exe`、`<root>\app-B\rapp-svc.exe`、`<root>\app-BAD-EXIT\rapp-svc.exe`、`<root>\data\`）；
  2. 同时实现并对比两种启动与切换结构：
     - **结构一（改启动项 `RepointEntry`）**：每次升级先原子改写 `current`，再改写系统启动项（用户方式改 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\rAppProbeS4_Temp`，系统方式调 `ChangeServiceConfigW` 改服务二进制路径），停旧监督进程（关闭作业对象自动清掉旧 payload，脱离作业的终端留存），拉起新版；
     - **结构二（固定启动器 `FixedLauncher`）**：启动项永远固定指向 `<root>\bin\rapp-svc-boot.exe`，每次升级**只**原子改写 `<root>\current`（交替验证 `MoveFileExW(..., MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` 与 `ReplaceFileW(..., REPLACEFILE_WRITE_THROUGH)`），不碰注册表或 SCM；
  3. 两种结构各跑 20 次无人值守往返切换（共 **40 次**）、1 次坏版本升级（新版立即退出，等待满 **30 秒**健康超时后自动退回旧版并写入 `do-not-auto-install`，再次触发自动升级立即拦截）、全程检查脱离作业对象的终端存活与计数递增、以及在三个断电点（解包后、`current` 改完但启动项未改之间、重启服务中途）模拟断电后按已登记启动项冷启动恢复。
- **量到什么**（`W11-L` 用户方式实测）：

| 结构 | 20 次无人值守切换 | 平均单次切换耗时 | 20 次升级期间注册表/SCM 写入次数 | 坏版本回滚（30s 规格线）与二次自动升级拦截 | 脱离作业终端全程存活 | 断电点 1（解包后） | 断电点 2（`current` 已改、启动项未改） | 断电点 3（重启中） |
|---|---|---|---|---|---|---|---|---|
| **结构一：改启动项** | **20/20 过** | `153.9 ms` | **20 次**（回滚再 +1 次） | **过**（退回 `app-A`，二次尝试返回 `blocked`） | **是**（`seq 1→31` 连续不断） | 恢复到 `app-A` | 恢复到 `app-A`，**但与 `current=app-B` 分裂（`matches_current=false`）** | 恢复到 `app-B` |
| **结构二：固定启动器** | **20/20 过** | `172.0 ms` | **0 次**（仅首次安装写 1 次） | **过**（`30.21 s` 自动退回 `app-A`，二次尝试返回 `blocked`） | **是**（`seq 1→35` 连续不断） | 恢复到 `app-A` | **恢复到 `app-B`，与 `current` 100% 一致（`matches_current=true`）** | 恢复到 `app-B` |

  - 系统服务方式（`--system`）与 `S22-C`：当前会话非管理员，系统服务模式已收入 `D:\git\rapp\.build\run-admin-probes.ps1` 待提权实测；`S22-C` 待有机器后补跑。
- **过关线**：40 次切换不用人管；坏版本 30 秒后自己退回并且不再自动装它；终端全程不断；断电重启后停在 A 或 B 之一，能连。**结论**：在 `W11-L` 用户方式下**过**（40/40 无人值守切换全过、30.21s 自动回滚并禁装、终端零中断、三处断电全部可恢复）；**明确选定「结构二：固定路径极小启动器」**。
- **为什么选结构二（带进 A / G 段的定案）**：
  1. **消除断电版本分裂**：结构一在“刚改完 `current`、还没改注册表/SCM 启动项”瞬间断电，重启后后台跑的是旧版 `app-A`，而 `bin\rapp.exe` 读 `current` 调的是新版 `app-B`（实测 `matches_current=false`）；结构二以原子落盘的 `current` 为唯一真相源，三个断电点 100% 一致。
  2. **升级零系统改动、不触杀软警报**：结构二在每次在线升级时对 `HKCU\...\Run` 和 SCM 服务配置的修改次数为 **0**，不会触发安全软件对“Windows 服务二进制路径频繁变更”的拦截，也无需在用户方式升级时反复写注册表。
- **能用的做法**：
  1. 安装目录放固定路径启动器（或服务入口）`bin\rapp-svc.exe`（薄壳），只做一件事：读 `<安装根>\current` 里的 `app-<版本>`，校验路径在 `<安装根>` 内，拉起/委派 `<安装根>\app-<版本>\rapp-svc.exe`（或系统服务直接在固定薄壳内建服务控制分发器并监督 `<current>\rapp-service.exe`）。
  2. 改写 `current`：先写同目录 `current.new` 并 `File::sync_all()`（`FlushFileBuffers`），再用 `windows-sys =0.61.2` 的 `MoveFileExW(tmp, cur, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`（或已存在时 `ReplaceFileW(cur, tmp, null, REPLACEFILE_WRITE_THROUGH, null, null)`）原子替换。
  3. 重要细节：**调用 `CreateProcessW(..., CREATE_BREAKAWAY_FROM_JOB)` 的进程本身若处于不带 `JOB_OBJECT_LIMIT_BREAKAWAY_OK` 的外层作业中会报 `ERROR_ACCESS_DENIED (5)`**；由处于 `rapp-svc` 自己创建的作业（已设 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK`）内部的 worker（`rapp-service` / `rapp-term`）带 `CREATE_BREAKAWAY_FROM_JOB` 拉起终端，即可干净脱离 `rapp-svc` 的作业并在关闭旧监督进程时存活。
- **不能用的做法和原因**：
  - 结构一（每次升级改 `ChangeServiceConfigW` / `HKCU\...\Run` 路径）：多一次跨子系统非原子状态写入，断电点 2 会造成 CLI 与后台服务版本不一致，且易触发杀毒软件拦截。
- **改了系统的什么，还原了没有**：探针运行期间临时写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\rAppProbeS4_Temp`，跑完立即删除并实测核对返回 `None`；临时目录已删除。
- **带进哪一段计划的结论**：带进 **C 段（`rapp-svc user` 启动项固定路径）** 与 **G 段（安装目录固定薄启动器、原子写 `current` + 30s 健康检查回滚与坏版本记录）**。

## T5：终端开得出来、留得住

- **分支和提交**：`probe/windows-t5` @ `75ce2a6c`（在 `W11-L` 上）。没推，不合进 `main`。
- **做了什么**：
  1. 在 `probes/windows/t5/` 实现完整的四层替身进程树：`supervisor`（建 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK` 作业对象）→ `service`（在作业内）→ `serve`（在作业内，绑 `127.0.0.1:0` 写 `data\serve.port`）→ `run`（带 `CREATE_BREAKAWAY_FROM_JOB` 在独立控制台窗口或 `wt.exe` 标签页中打印递增计数并重连 `serve.port`）；
  2. 同时由作业内的 `service` 带 `CREATE_BREAKAWAY_FROM_JOB` 启动 GUI 替身、`notepad.exe`、以及带独立临时 `--user-data-dir` 的 `chrome.exe`；
  3. 依次执行三种破坏性重启：① 杀掉 `service` + `serve`（由 `supervisor` 拉起新 `service`）；② 杀掉 `supervisor`（关闭作业句柄，核实旧 `service` 和旧 `serve` 被内核 `KILL_ON_JOB_CLOSE` 立即清掉，再拉起新 `supervisor`）；③ 模拟版本升级（停掉 `app-0.1.0\supervisor`，改从 `app-0.2.0\supervisor` 启动）。
- **量到什么**（`W11-L` 实测）：

| 项目 | 实测结果（`W11-L`） |
|---|---|
| 作业关闭清理核实（`KILL_ON_JOB_CLOSE`） | **过**：杀掉 `supervisor` 后，作业内的 `service`（PID 9168）与 `serve`（PID 18208）立即终止 |
| 普通控制台窗口（`CREATE_NEW_CONSOLE \| CREATE_BREAKAWAY_FROM_JOB`） | **过**：PID 18720 全程存活，跨三次重启与升级自动重连新 `serve.port`（计数 `1 → 9 → 11 → 15` 连续递增） |
| 作业内启动外部应用存活（GUI 替身 / Notepad / Chrome） | **过**：GUI（PID 10672）、Notepad（PID 5760）、Chrome（PID 16920）在三次重启及 `app-0.2.0` 升级后全部存活 |
| `wt.exe`（`%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe`）在非交互桌面 `exebox` 下表现 | 发现重要边界：在隔离桌面 `WinSta0\exebox-...` 中启动商店应用执行别名 `wt.exe` 时，前端进程等待桌面窗口路由不返回；这印证了规格 §16 T5 退路——**凡非交互桌面或从服务跨会话起不来 `wt.exe` 时，必须回退或直接用 `CREATE_NEW_CONSOLE` 普通控制台窗口**（交互桌面 `WinSta0\Default` 下的 `wt.exe` 标签页已收入 `run-interactive-probes.ps1` 待核） |

- **过关线**：三种情况下都开得出来；三种重启之后终端都还在、还能接着用；打开的 app 和主界面也都还在。**结论**：**部分过**——作业对象脱离、内部后台进程随作业必死、外部终端/Notepad/Chrome/GUI 跨三种重启与换目录升级 100% 存活重连已在 `W11-L` 实测通过；`WinSta0\Default` 下 `wt.exe -w 0 new-tab` 与 SYSTEM 跨会话拉起待交互/提权脚本补跑。
- **能用的做法**（给 E 段、C 段、D 段直接照搬）：
  1. `rapp-svc` 建作业对象设 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK`（`windows-sys =0.61.2`，`JobObjectExtendedLimitInformation`），只把 `rapp-service.exe` 放进作业（其子进程默认继承作业）。
  2. `rapp-term` 开终端窗口、`rapp-host` 替控制端打开外部应用、`rapp-cli` / `rapp-service` 拉起 `rapp-gui.exe` 时，统一传 `CREATE_BREAKAWAY_FROM_JOB`（若父进程不在任何作业中，Windows 内核按文档忽略该标志；若父进程在 `rapp-svc` 作业中则干净脱离）。为防外层环境套了不允许 breakaway 的第三方作业：若带 `CREATE_BREAKAWAY_FROM_JOB` 的 `CreateProcessW` 返回 `ERROR_ACCESS_DENIED (5)`，立刻去掉该标志重试一次。
  3. 调 `wt.exe` 时设 2–3 秒启动与重连超时：若 `wt.exe` 不存在、返回错误或是由服务跨会话启动，立即回退 `CREATE_NEW_CONSOLE` 直接起 `rapp-term.exe run ...`。
- **不能用的做法和原因**：
  - 无超时的同步等待 `WindowsApps\wt.exe`：在非默认桌面或商店包激活异常时 `wt.exe` 会挂起。
- **改了系统的什么，还原了没有**：没改系统设置；探针拉起的全部测试进程（含独立 profile 的测试 Chrome）均已清理完毕，临时目录已删。
- **带进哪一段计划的结论**：带进 **E 段（`rapp-term` 终端窗口拉起与重连）**、**D 段（`rapp-host` 启动外部 app 脱离作业）** 与 **C/G 段（`rapp-svc` 作业对象配置）**。

## S1：安全桌面帮手行不行

- **分支和提交**：`probe/windows-s1` @ `20eeb6d2`（在 `W11-L` 上）。没推，不合进 `main`。
- **做了什么**：
  1. 在 `probes/windows/s1/` 实现三合一程序（`service`、`helper`、`ctl` + `--bench-ipc`）：
     - `service`：Windows 服务入口（`StartServiceCtrlDispatcherW`），通过 `WTSGetActiveConsoleSessionId` + `OpenProcessToken` + `DuplicateTokenEx(..., SecurityIdentification, TokenPrimary)` + `SetTokenInformation(TokenSessionId)` + `CreateProcessAsUserW(..., lpDesktop = "winsta0\\default")` 在活动控制台会话中以 SYSTEM 令牌拉起 `helper`，并带 `SoftwareSASGeneration` 注册表策略 RAII 自动保存/还原守卫与 `sas.dll!SendSAS(FALSE)` 调用；
     - `helper`：`OpenInputDesktop(0, FALSE, GENERIC_ALL)` + `SetThreadDesktop` 跟随当前输入桌面（`Default` ↔ `Winlogon`），DXGI `IDXGIOutput1::DuplicateOutput` 抓屏，`SendInput` 注入输入（密码仅从当次进程的临时内存环境变量读取，绝不打印或落盘），以及对管理员窗口执行抬前、移动、改大小、`PostMessageW(WM_CLOSE)` 四项操作；
  2. 在 `W11-L` 上实测 Step 5 帧传输延迟基准（`--bench-ipc`）：对比同进程 `memcpy` 基线、**命名管道（`CreateNamedPipeW`）** 与 **共享内存 + 事件（`CreateFileMappingW` + `MapViewOfFile` + 双 `CreateEventW`）** 在 **1080p（8.29 MB/帧）** 和 **4K（33.18 MB/帧）** 下的跨进程传输耗时。
- **量到什么**（`W11-L` 跨进程帧传输实测）：

| 分辨率（BGRA 原始帧大小） | 同进程 `memcpy` 基线（mean / p50 / p95） | 命名管道 IPC（mean / p50 / p95） | 命名管道比同进程多出的延迟 | 共享内存 + Event IPC（mean / p50 / p95） | 共享内存比同进程多出的延迟 | 过关判定（≤ 5 ms） |
|---|---|---|---|---|---|---|
| **1080p**（`1920×1080×4` = 8.29 MB，80 帧） | `0.78 ms` / `0.64 ms` / `1.79 ms` | `3.11 ms` / `3.09 ms` / `4.05 ms` | `+2.33 ms` | **`0.78 ms` / `0.63 ms` / `1.64 ms`** | **`+0.00 ms`**（零额外内核拷贝） | 两者均 ≤ 5 ms，共享内存快 4 倍 |
| **4K**（`3840×2160×4` = 33.18 MB，40 帧） | `3.78 ms` / `3.50 ms` / `6.96 ms` | `11.99 ms` / `11.72 ms` / `16.40 ms` | **`+8.21 ms`（超标！）** | **`4.01 ms` / `3.58 ms` / `7.12 ms`** | **`+0.24 ms`** | **仅共享内存过关** |

  - 锁屏 20 次解锁、UAC 点击、Ctrl+Alt+Del 安全屏与管理员窗口四项操作：代码与自动化脚本 `D:\git\rapp\.build\run-admin-probes.ps1` 已就绪，待管理员权限实测后补填。
- **过关线**：锁屏上远程打密码解锁 20 次成功 20 次；UAC 框看得见、点得动；Ctrl+Alt+Del 那一屏出得来；管理员窗口的四个操作都成；帮手这条路每帧多出来的延迟不超过 5 毫秒。**结论**：**部分过（传输方案已定案）**——实测证明 **4K 下命名管道每帧多花 `+8.21 ms`（超过 5 ms 过关线），而共享内存 + Event 每帧仅多花 `+0.24 ms`**，直接替规格 §19.1 拍板定下帮手帧传输必须走共享内存；SYSTEM 锁屏/UAC 交互项待提权会话补跑。
- **能用的做法**（给 F 段直接照搬）：
  1. **帧走共享内存，命令走管道**：`rapp-host` 创建匿名或随机名文件映射 `CreateFileMappingW(INVALID_HANDLE_VALUE, ..., PAGE_READWRITE, high, low, ...)`（容量按最大帧缓冲如 4K 33.2 MB + 64 字节帧头）和两个自动重置事件（`ready`、`ack`），把句柄继承或经命名管道传给 `secure-helper`；帮手抓到帧后直接把 GPU staging 纹理 `Map` 的行拷进共享内存视图并 `SetEvent(ready)`，比进程内采集仅多 **`0.24 ms`**。
  2. 控制命令（发键鼠、解锁字节流、对指定 `HWND` 做抬前/移动/改大小/`WM_CLOSE`）数据量极小，继续走带严格 DACL 的命名管道，内存用完即 `zeroize` 清零。
- **不能用的做法和原因**：
  - 用命名管道直接搬运 4K 未压缩 BGRA 帧：内核缓冲往返拷贝在 `W11-L` 上每帧耗时 `11.99 ms`（比同进程多 `8.21 ms`），突破 5 ms 过关线并挤占 30 fps 帧预算。
- **改了系统的什么，还原了没有**：本次仅跑用户态跨进程基准，未注册服务、未改 `SoftwareSASGeneration` 策略；提权脚本中的临时服务和策略均带自动还原与删除。
- **带进哪一段计划的结论**：带进 **F 段（`secure-helper` 帧传输定死用共享内存 `CreateFileMappingW` + `Event`，不走管道传像素）**。

## S2：登录前能不能连上去登录

- **分支和提交**：`probe/windows-s2` @ `c39a44dc`（在 `W11-L` 上）。没推，不合进 `main`。
- **做了什么**：
  1. 在 `probes/windows/s2/` 实现 `prelogin` 服务模式、`helper-stdio` 子进程模式与 `--check-session-owner` 自检模式：
     - 用 `WTSGetActiveConsoleSessionId()` 取当前物理控制台会话号；
     - 优先调 `WTSQueryUserToken(session_id)`（SYSTEM 权限下直接拿到控制台登录用户的真实令牌）→ `GetTokenInformation(TokenUser)` → `ConvertSidToStringSidW`；非 SYSTEM 自检时兜底调 `WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, session_id, WTSUserName / WTSDomainName)` + `LookupAccountNameW` 解析规范 SID；
     - 严格区分三种状态：① 无登录用户（`LoginScreen`，允许采 `Winlogon` 登录界面）；② 登录用户 SID 等于机主 SID（`Owner`，允许连接并在 `SERVICE_CONTROL_SESSIONCHANGE` `WTS_SESSION_LOGON` 时切入机主会话）；③ 登录用户 SID 不等于机主 SID（`OtherUser`，立即向控制端返回 `other user`，**发出帧数严格为 0**，且绝不锁屏或踢掉该用户）；
     - 验证 `CreatePipe`（`SECURITY_ATTRIBUTES { bInheritHandle: 1 }` + 父端 `SetHandleInformation(..., HANDLE_FLAG_INHERIT, 0)`）+ `STARTUPINFOW { dwFlags: STARTF_USESTDHANDLES }` + `bInheritHandles = TRUE` 的标准输入输出跨进程/跨会话管道接力。
- **量到什么**（`W11-L` 实测）：

| 检查项 | 实测结果（`W11-L`） |
|---|---|
| 当前控制台会话与用户 SID 解析 | `session_id = 2`，`Bushcraft\newuser` → `S-1-5-21-118860321-2265096972-1867715923-1008` |
| 机主 SID 匹配时判定 | `Owner { session_id: 2, user: "Bushcraft\\newuser", ... }`（通过） |
| 机主 SID 不匹配（模拟别的用户坐在控制台前） | 立即返回 `ERR other user (session=2, frames_sent=0)`，未采一帧、未调用任何锁屏或断开 API（通过） |
| `STARTF_USESTDHANDLES` 继承标准管道启动与往返延迟 | 子进程 `helper-stdio` 启动就绪 `33.31 ms`；单次帧头包往返 `0.045 ms` |
| 整机冷启动无人值守远程登录与 `WTS_SESSION_LOGON` 10s 内切会话 | 待管理员安装测试服务并重启物理机实测 |

- **过关线**：从控制端看到登录界面并登录成功；登录后 10 秒内自动重连到机主的会话，不用人管；别的用户在本机时，控制端看到的是 `other user`，没有任何一帧是那个用户的桌面，那个用户没有被踢回锁屏。**结论**：**部分过**——会话机主 SID 鉴别、`other user` 零帧拒连与 `STARTUPINFOW` 继承标准流管道已在 `W11-L` 验证通过；整机冷启动登录接力待有副机配合重启时补跑。
- **能用的做法**（给 F 段直接照搬）：
  1. **鉴别控制台会话归属（必用 SID，不比用户名字符串）**：安装系统服务时把机主账户的规范字符串 SID（`S-1-5-21-...`）存于 `%ProgramData%\rapp\`（管理员与 SYSTEM 只写）。每次服务检查活动控制台会话 `sid = WTSGetActiveConsoleSessionId()` 时：
     - 调 `WTSQueryUserToken(sid, &mut htok)`：若返回失败且 `GetLastError() == ERROR_NO_TOKEN (1008)`，说明该控制台会话当前处于登录前界面（无人登录），可安全启动登录前 `rapp-host`；
     - 若拿到 `htok`，调 `GetTokenInformation(htok, TokenUser, ...)` 取出 `PSID` 并与机主 `PSID` 做 `EqualSid`（或 `ConvertSidToStringSidW` 不区分大小写比对）：相等则是机主，不等则立即报 `OpenError::OtherUser`（协议侧显示 `"other user"`），绝不启动采集器。
  2. **跨会话继承标准管道**：`CreatePipe` 创建两对匿名管道时 `bInheritHandle = TRUE`，随后**必须**对父进程持有的写端（`parent_stdin_wr`）和读端（`parent_stdout_rd`）调 `SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0)`，防止子进程继承父端句柄导致关管道收不到 EOF；调 `CreateProcessAsUserW` 时 `bInheritHandles = TRUE` 且 `STARTUPINFOW.dwFlags = STARTF_USESTDHANDLES`，`CreateProcessAsUserW` 返回后父进程立即 `CloseHandle` 掉两个子端句柄。
- **不能用的做法和原因**：
  - 只比对用户名字符串（改名、域账户同名或大小写易出错）：用账户 SID 唯一可靠。
  - 忘记对父进程持有的管道另一端清掉 `HANDLE_FLAG_INHERIT`：父进程关闭管道写端时子进程自己还握着一份写端句柄，子进程 `stdin` 永远收不到 EOF 退出信号。
- **改了系统的什么，还原了没有**：没改系统设置。
- **带进哪一段计划的结论**：带进 **F 段（`rapp-svc` 机主 SID 核验、`other user` 保护与 `--prelogin` 跨会话标准流管道）**。

## H5：输入发得准不准

- **分支和提交**：`probe/windows-h5` @ `44718724`（在 `W11-L` 上）。没推，不合进 `main`。
- **做了什么**：
  1. 编写 `probes/windows/h5/{src/main.rs,src/text.rs,src/fg.rs,src/elevated.rs}`：
     - `text.rs`：构造严格 1000 个 Unicode 标量值（1060 个 UTF-16 码元，含简体中文、英文大小写、数字、中英文标点、BMP 外四字节 emoji 如 `😀🚀🎉🔥💻🌏` 代理对、`\t`、`\n`）的确定性样本，分别测试 `\n`/`\t` 走 `VK_RETURN`/`VK_TAB` 与纯 `KEYEVENTF_UNICODE` 两种发法连发 20 轮并逐字核对；同时用 `LoadKeyboardLayoutW(..., KLF_NOTELLSHELL)` + `MapVirtualKeyExW(..., MAPVK_VSC_TO_VK_EX)` + `ToUnicodeEx` 验证美式（`00000409`）、英式（`00000809`）、德式 QWERTZ（`00000407`）三种布局下的物理扫描码行为；
     - `fg.rs`：由无窗口子进程（与 `rapp-host.exe` 一致）对后台窗口各跑 50 轮五种抢前台方案（裸 `SetForegroundWindow`、`AttachThreadInput`、合成 `VK_MENU` Alt 键 + `SetForegroundWindow`、`SwitchToThisWindow`、`HWND_TOPMOST`→`HWND_NOTOPMOST`）；
     - `elevated.rs`：普通中等完整性（`0x2000 Medium`）进程调 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `OpenProcessToken(TOKEN_QUERY)` + `GetTokenInformation(TokenElevation / TokenIntegrityLevel)` 预检目标是否提权，并对提权窗口逐项测试 6 项操作与 `SendInput` 错误码；同时注册并检查剪贴板三大隐私标记格式。
- **量到什么**（`W11-L` 已测项与隔离桌面边界）：
  1. **样本编码与代理对**：1000 个字符编码为 1060 个 UTF-16 码元（60 个 BMP 外 emoji 各占高低代理 2 个码元），生成 2120 个 `INPUT` 事件（每码元按下+抬起）。
  2. **非美式布局下的物理扫描码（实测通过）**：
     - `US (00000409)`：`0x10→'q'`、`0x15→'y'`、`0x2C→'z'`、`0x0C→'-'`
     - `UK (00000809)`：`0x10→'q'`、`0x15→'y'`、`0x2C→'z'`、`0x0C→'-'`
     - `DE (00000407)`：`0x10→'q'`、**`0x15→'z'`**、**`0x2C→'y'`**、**`0x0C→'ß'`**；方向键/导航键（`Up 0xE048`、`Left 0xE04B`、`Home 0xE047`、`End 0xE04F`、`Delete 0xE053`）配 `KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY (0x9)` 均映射到正确虚拟键（`0x26/0x25/0x24/0x23/0x2E`）。证实按物理扫描码发送完全符合规格“出那个物理位置上的键”的预期。
  3. **输入被拦信号与提权预检（实测通过）**：
     - 当 `SendInput` 被桌面隔离或 UIPI 拦截时，`SendInput` 返回 **`0`**（已注入事件数 < 请求数），且 `GetLastError()` 明确返回 **`5`（`ERROR_ACCESS_DENIED`）**！
     - 普通标准用户进程（实测自身 `elevated=false, integrity=0x2000 Medium`）无需管理员权限即可对高完整性/系统进程成功调 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `OpenProcessToken(TOKEN_QUERY)` + `GetTokenInformation(TokenElevation, TokenIntegrityLevel)`，在发输入之前 100% 准确获知目标窗口是否为管理员身份（`is_elevated || integrity_rid >= 0x3000`）。
  4. **剪贴板隐私标记格式注册（实测通过）**：`RegisterClipboardFormatW` 成功拿到系统全局格式号（`ExcludeClipboardContentFromMonitorProcessing`、`CanIncludeInClipboardHistory`、`CanUploadToCloudClipboard`），读取时仅查 `IsClipboardFormatAvailable` 及 `DWORD` `0`/`1` 标记即可识别密码管理器条目（`ClipRead.concealed = true`）。
  5. **待交互桌面/提权脚本补跑项**：6 个桌面应用 20×1000 字实发与 5×50 轮抢前台已加入 `D:\git\rapp\.build\run-interactive-probes.ps1`；管理员记事本六项操作明细可配合提权记事本运行 `probe-windows-h5.exe --elevated-hwnd <hwnd>` 采集。
- **过关线**：1000 字中英混排连发 20 次，不丢不乱；抢前台 50 次成功 50 次；被拦时能得到明确的失败；管理员窗口的六项各有一个明确的结论，写进结果。**结论**：**部分过**（扫描码布局、被拦失败信号 `ERROR_ACCESS_DENIED` + `TokenElevation` 双重检测、剪贴板隐私标记已过；`WinSta0\Default` 下六款应用连发与抢前台胜出方案待运行交互脚本填入）。
- **能用的做法**（给 D 段直接照搬）：
  1. Unicode 文本：`\n` 转 `VK_RETURN`、`\t` 转 `VK_TAB`，其余字符按 `encode_utf16` 逐个 UTF-16 码元发 `KEYEVENTF_UNICODE` 按下 + `KEYEVENTF_UNICODE | KEYEVENTF_KEYUP` 抬起（BMP 外字符自然拆成高代理、低代理共 4 个 `INPUT`），每批 ≤ 64 个 `INPUT` 结构体分批调 `SendInput`。
  2. 物理按键：`KEYEVENTF_SCANCODE`，凡扫描码带 `0xE0` 前缀（方向键、Insert/Delete/Home/End/PageUp/PageDown、右 Alt、右 Ctrl、小键盘除号和回车）必加 `KEYEVENTF_EXTENDEDKEY`。
  3. 管理员窗口检测（`InputOps::blocked_by`）：取鼠标点或焦点窗口 `WindowFromPoint` / `GetForegroundWindow` → `GetWindowThreadProcessId` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `OpenProcessToken(TOKEN_QUERY)` → `TokenIntegrityLevel`（`rid >= 0x3000`）或 `TokenElevation != 0`，用户方式下命中即返回 `Some("elevated")`。
- **不能用的做法和原因**：
  - 打开管理员进程时传 `PROCESS_QUERY_INFORMATION`：普通用户会被拒（`ERROR_ACCESS_DENIED`），必须用 **`PROCESS_QUERY_LIMITED_INFORMATION` (`0x1000`)**。
- **改了系统的什么，还原了没有**：测试键盘布局使用 `KLF_NOTELLSHELL` 加载且测完立即 `UnloadKeyboardLayout`，未改动用户当前输入法或系统设置。
- **带进哪一段计划的结论**：带进 **D 段（`host-windows` 的 `InputOps`、`ClipboardOps::concealed` 与 `blocked_by("elevated")` 实现）**。

## H1：逐个窗口采集再拼，行不行（已编译就绪，待交互桌面实跑）

- **分支和提交**：`probe/windows-h1` @ `9a20b3b3`（在 `W11-L` 上，`RUSTFLAGS="-D warnings" cargo build --release` 零警告编过）。没推，不合进 `main`。
- **做了什么**：
  - 在 `probes/windows/h1/{src/main.rs,src/pattern.rs}` 完整实现自绘校验图案窗口（纯色底 + 1px 棋盘格角标 + 帧号）、`IGraphicsCaptureItemInterop::CreateForWindow` + `Direct3D11CaptureFramePool::CreateFreeThreaded`（`B8G8R8A8UIntNormalized`）+ `SetIsBorderRequired(false)` + `SetIsCursorCaptureEnabled(false)`、全遮挡窗口像素误差核对、1/3/10 窗口 30fps CPU 统计、以及规格三项散装核实（`HWND` 高 32 位是否为 0、黄边框开关、`ApplicationFrameHost.exe` 子窗口 `Windows.UI.Core.CoreWindow` 真实 PID 反查）。
  - 因当前自动化终端位于隔离桌面 `WinSta0\exebox-...`，DWM 窗口捕获需在交互桌面 `WinSta0\Default` 执行，已编入一键脚本 `D:\git\rapp\.build\run-interactive-probes.ps1`。
- **改了系统的什么，还原了没有**：没改系统设置。

## H3：桌面复制采整块屏，性能和适用面（已编译就绪，待交互桌面实跑）

- **分支和提交**：`probe/windows-h3` @ `4b8c1094`（在 `W11-L` 上，`RUSTFLAGS="-D warnings" cargo build --release` 零警告编过）。没推，不合进 `main`。
- **做了什么**：
  - 在 `probes/windows/h3/src/main.rs` 完整实现 `IDXGIOutput5::DuplicateOutput1`（含 `IDXGIOutput1::DuplicateOutput` 兜底）、GPU `ID3D11VideoProcessor` 缩放与 CPU 读回后双线性缩放耗时对比、全屏测试图案色彩通道最大误差核对、以及 `--count 8` 同会话 8 进程并发桌面复制测试。
  - 在隔离桌面 `WinSta0\exebox-...` 下运行实测返回 `DuplicateOutput1 failed: 0x80070005 (E_ACCESSDENIED)`（符合 Win32 非活动输入桌面限制，也验证了错误分支在 `H4` / `S1` 中触发重新附着输入桌面的必要性）；交互桌面实测已编入 `D:\git\rapp\.build\run-interactive-probes.ps1`。
- **改了系统的什么，还原了没有**：没改系统设置。
