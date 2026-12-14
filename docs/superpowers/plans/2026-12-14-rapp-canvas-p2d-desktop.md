# 项目画布第 2 段 D：Windows 和 Linux 的外壳 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Windows（WebView2）和 Linux（WebKitGTK）上也能打开项目的画布：画布页嵌在主窗口的主区域里，能分离成独立窗口、再放回；外壳只在人刚点过、刚拖过时接 `rapp-do:open`、`rapp-do:place`；缺网页组件时界面说清楚怎么装。做完后两个平台的 `PlatformCaps.canvas` 从 `none` 改成 `embedded`，入口出现。

**Architecture:** Flutter 在 Windows、Linux 桌面上没有 `AppKitView` 那样的原生视图嵌入，本仓库在这两个平台上也没有把原生控件嵌进 Flutter 窗口的先例（Linux 的串流独立窗口是 `rapp_windows.cc` 自己开的 GTK 窗口，Windows 的会话全在 Dart 里画）。所以外壳把网页视图做成主窗口里**盖在 Flutter 上面的原生子窗口**：Windows 是主窗口的一个子 HWND，里面放 WebView2 的 controller；Linux 是把 `FlView` 放进一个 `GtkOverlay`，`WebKitWebView` 作为浮在上面的子控件。Dart 里一个 `CanvasHole` 占住画布的位置，每帧把它在窗口里的矩形、该不该显示（上面有菜单、对话框、应用锁时不显示）经通道告诉原生。两个平台共用一个只依赖 C++17 标准库的头文件 `gui/desktop/canvas_rules.h`：导航的判断、页面文件的路径检查、运行脚本的拼法、「刚点过」的计时；它在 Mac 和 Linux 上都能编译、跑单测。通道、方法、事件照计划 C 的 `rapp/canvas`，只多 `create`、`frame` 两个方法。

**Tech Stack:** Dart/Flutter（`MethodChannel`、post-frame 回调）；Windows：C++17、Win32、WebView2 SDK `Microsoft.Web.WebView2` 1.0.4370.26（静态 loader）、WRL；Linux：C++17、GTK3、`webkit2gtk-4.1`、`dlopen`；测试：Dart `flutter_test`、头文件单测（`c++ -std=c++17`）、Linux 上 Xvfb 里跑的原生测试。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md`（§10、§10.1、§15 第 2 段验收、§18 的 U18、U21、D34、D35）；计划 B `docs/superpowers/plans/2026-12-14-rapp-canvas-p2b-page.md` 的「页面和外壳之间的约定」和 B15；计划 C `docs/superpowers/plans/2026-12-14-rapp-canvas-p2c-app.md`（Task 6 `CanvasPane` 和通道、Task 7 `CanvasDecide`/`CanvasPages` 的规矩、Task 9 macOS 外壳、C1–C3、C17–C20）；`CLAUDE.md`「合并与发版」。

本计划只做 D35 的 D 份，接在计划 C 合并之后。开工前核对：`gui/lib/canvas/canvas_pane.dart`、`gui/darwin/CanvasWeb.swift`、`gui/assets/pages/canvas/index.html` 都在，`PlatformCaps.canvas` 在 `windows`、`linux` 上是 `none`。

## 在哪台机器上做、怎么交接

这台 Mac 编不了 Windows、Linux 的原生代码。所以分三处做，每处各自合并，**不推分支**：

| 任务 | 机器 | 分支 | 合并到 | 谁推到 origin/main |
| --- | --- | --- | --- | --- |
| 1–4：Dart 的共用部分、共用头文件、交接说明 | Mac（`/Users/bruce/git/rapp/.worktrees/canvas-p2`） | `feat/canvas-p2` | Mac 的本机 `main` | 发版 session（照 CLAUDE.md，这是代码改动，会发一个补丁版本；Windows、Linux 上 `canvas` 还是 `none`，用户看不到变化） |
| 5–7：Windows 外壳 | Windows 机器（`D:\git\rapp`，worktree `.worktrees\canvas-win`） | `feat/canvas-win`，从含 Task 4 合并的 `origin/main` 开 | Windows 的本机 `main`，先过 `scripts\check-windows.ps1 -Build` | Windows 集成 session |
| 8–10：Linux 外壳 | Linux 机器 | `feat/canvas-linux`，从含 Task 4 合并的 `origin/main` 开 | Linux 的本机 `main` | Linux 机器照它现在的做法推 |

- 交接靠 `origin/main` 和 `tasks/todo.md`：Task 4 在任务单里写一节「项目画布第 2 段 D：交给 Windows、Linux 机器」，写明从哪一个合并提交开始、做本计划的哪几个任务、过哪些门禁。那两台机器上的 session 开工前先 `git fetch origin`，确认 `origin/main` 里有那个合并提交和 `gui/desktop/canvas_rules.h`。
- Windows 和 Linux 两支互不依赖，谁先做完谁先合。两支都改 `gui/lib/platform_caps.dart` 的一行，后合的一方照 CLAUDE.md「冲突由后推的一方解决」。
- **用户 2026-12-14 定了**：照本表不推分支。这样交接要等 Mac 的 `main` 推上去，那两台机器才拿得到。另一种做法是把 `feat/canvas-p2` 推到 origin，让那两台机器直接在这个分支上接着做；CLAUDE.md 不许做功能的 session 推送，所以要用户点头。本计划按不推分支写。另外要用户在 Windows、Linux 机器上各开一个 session，告诉它「照 `docs/superpowers/plans/2026-12-14-rapp-canvas-p2d-desktop.md` 做 Task 5–7（或 8–10）」。

## Global Constraints

- 画布页是内置浏览器里的一种内置页，和阅读页并列。页面不取数、不算布局、不存东西。（§10）
- 外壳现在对 `rapp-do:` 一律不接（§2）。只为画布页放开这 2 个动作，只在人刚点过、刚拖过时才接；阅读页、副本页、网页照旧不接。（§10）
- `open`：`rapp-do:open?node=<编号>`，人点了一张卡片；`place`：`rapp-do:place?node=<编号>&x=…&y=…&width=…&height=…`，人拖完或拉完一个容器。编号里的斜杠、空格和中文做百分号编码。（§10）
- 电脑和平板上能拖容器。手机上只看、只点。（§10、D17）
- U18：Mac 的画布页默认嵌在主窗口里，和串流窗口一样，顶栏菜单里能「分离成独立窗口」「放回主窗口」。（本计划在 Windows、Linux 上照做）
- U21：第 2 段全平台都做：Mac、iPhone、iPad、安卓、Windows、Linux。
- D34：Windows 用 WebView2，Linux 用 WebKitGTK，各写一个外壳，和 iOS、安卓一样只认 `rapp-do:open`、`rapp-do:place`。Windows 的部分要在 Windows 机器上过门禁再合并（CLAUDE.md）。
- 页面和外壳之间只有计划 B 的约定：外壳调 `window.rapp.set/patch/theme/fit/select`，页面加载完才调；页面回外壳只有两种导航。不加任何脚本消息通道（`gui/pages/test/guard.test.ts` 守着；本计划把 Windows、Linux 的 C++ 也加进去）。
- 通道照计划 C Task 6：`rapp/canvas`，场景、改动包、主题以 JSON 字符串传，原生回 Dart 只有 `event {id, what, url?}`；原生不重放，页面每次加载完发 `ready`，Dart 收到整张 `set`（C5）。
- 合并：做功能的 session 合并到自己这台机器的本机 `main`；不改版本号（`gui/pubspec.yaml` 的 `version`、`rust/Cargo.toml`、`Cargo.lock`）、不打 tag、不 `git push`、不动 `website/releases.json`。（CLAUDE.md）
- 给人看的字照 CLAUDE.md「写给用户看的文字」：中文、短句、不用行话、事实照抄、一句一件事。
- 机器的规矩：Mac 上 `flutter`、`npm`、`c++` 一律 `nice -n 19`，同一时间只跑一个重的；flutter 在 `~/development/flutter/bin/flutter`；同一个 worktree 里别的 agent 可能在跑，不碰本任务以外的文件；看图、截图交给子 agent，子 agent 先跑 `scripts/shrink-image.sh`，主会话不读图片。

## 计划里替规格做的决定（实现照此，合并时报给用户）

- DD1：嵌法是「盖在 Flutter 上面的原生子窗口」，位置由 Dart 的 `CanvasHole` 每帧报给原生；不用纹理截图（WebView2 的 composition 加截屏、WebKit 离屏渲染，都要自己转发鼠标键盘，代码多一个量级）。代价：Flutter 画在这块区域上面的东西会被网页视图盖住，所以有 DD2。
- DD2：`CanvasHole` 在这些时候让原生视图藏起来：它所在的路由不是最上面的（弹出菜单「▾」「⋯」、对话框、底部弹出都是路由）、应用锁锁着或正在倒数（`NativeCover`）、它被拆掉、它在 `TickerMode` 关着的子树里。藏起来时那块是主题的底色。不经路由的浮层（提示气泡）会被盖住，记进任务单，不处理。
- DD3：页面地址和 iOS、Mac 一样是 `rapp-app://canvas/index.html`：WebView2 用自定义 scheme（`ICoreWebView2EnvironmentOptions4::SetCustomSchemeRegistrations` 加 `WebResourceRequested`），WebKitGTK 用 `webkit_web_context_register_uri_scheme`。画布页的 CSP（B15）一个字不改，B15 说的「换 scheme 就改 CSP」用不上。Task 5 的验证要是证明 WebView2 在这个 CSP 下加载不了脚本，停下来报告，不在 Windows 机器上改页面。
- DD4：页面文件只从 `<程序目录>/data/flutter_assets/assets/pages/canvas/` 取，路径规矩照计划 C 的 `CanvasPages.file`（host 必须是 `canvas`，没有 `.`、`..`、空段、反斜杠、`%`，解开符号链接后还在这个目录下）。别的请求一律不给（Windows 回 404；Linux 只注册这一个 scheme，网络由 CSP 和导航判断挡住）。
- DD5：「刚点过」（照 C18）：Linux 是这个网页视图上最近 1 秒内有鼠标左键抬起、触摸结束、按过回车或空格，或者 WebKit 说这次导航带着用户手势；Windows 的输入在 WebView2 的进程里，本进程看不到抬起，所以是 `IsUserInitiated` 为真，或者宿主窗口收到过 `WM_PARENTNOTIFY`（按下）而左键在导航时已经松开（`GetAsyncKeyState`），这一次「按下又松开」只管 1 秒。
- DD6：画布的 `CanvasPane.canDetach` 在 Windows、Linux 也为真（把同一个网页视图换个父窗口，页面不重载）。它和 `PlatformCaps.canDetach`（会话窗口能不能离开主窗口：Linux 能，Windows 不能）是两回事，后者不动。
- DD7：Windows 的 SDK 由 CMake 在配置时下载 NuGet 包 `Microsoft.Web.WebView2` 1.0.4370.26（`https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.4370.26/microsoft.web.webview2.1.0.4370.26.nupkg`，SHA-256 `1c0dacac84b70109b3fd42f90c53a0ba942abc3a87590d7a4e0ccd86e4a06cf4`，2026-12-14 在 Mac 上下载核对过，许可是 BSD-3-Clause），用 `WebView2LoaderStatic.lib`，安装包里不多 DLL；环境变量 `RAPP_WEBVIEW2_NUPKG` 给一个本地的包就不下载（照 `fetch-conpty.ps1` 的 `-Cache`）。用户数据目录 `%LOCALAPPDATA%\rapp\WebView2`（程序目录在 Program Files 下写不了）。没有 WebView2 运行时只在打开画布时说，安装程序不带它。
- DD8：Linux 用 `webkit2gtk-4.1`（GTK3 版，和 Flutter 的 GTK3 一致；不用 GTK4 的 `webkitgtk-6.0`）。外壳编成单独的 `lib/librapp_canvas.so`，主程序打开画布时才 `dlopen` 它：系统里没装 WebKitGTK 时 rApp 照常启动，只有画布说缺什么。pacman 包把 `webkit2gtk-4.1` 写进 `optdepends`（用户 2026-12-14 定：可选，不装也能用 rApp，只是画布打不开）；便携包的说明里加上它。
- DD9：Windows、Linux 用计划 C 给 Mac 的那套界面（C1 主区域、C2 分离和占位、C3 进终端时嵌着的画布关掉、C17 汇报栏挤窄画布、C20 Mac 的栏）。Task 3 把计划 C 里按「是不是 macOS」分支的画布代码改成按 `caps.canvas == CanvasHost.embedded` 分支。
- DD10：原生视图的底色跟着 `frame` 里的 `bg`（主题的 `bg`），页面加载前不闪白。
- DD11：Windows 只在主窗口（不是 `--cm` 的连接管理窗口）登记画布通道；Linux 同样只给主窗口登记。

## Review Focus

1. 画布嵌在主窗口里时应用锁锁上，或者开始锁定前的倒数：网页视图必须马上藏起来，不能盖在锁屏上面让人看见画布。→ Task 1 `the hole hides under the app lock`、`LockGate covers native views while blocked or counting down`。
2. 在画布上打开「▾」换画布、「⋯」菜单或任何对话框：菜单开着时网页视图藏起来（否则菜单被盖住点不到），关了马上回来。→ Task 1 `the hole hides while a menu or dialog is open`。
3. Windows 缩放 150%、Linux 缩放 2 倍的屏幕：网页视图和 Flutter 留出来的那块严丝合缝（Windows 给物理像素，GTK 给逻辑像素）。→ Task 1 `frames are physical pixels on Windows and logical on Linux`。
4. 像动作又不是动作的地址（`RAPP-DO:open` 大小写、`rapp-do:open/../x`、`rapp-do:openx`、子框架里的导航、带查询串的页面地址），和想跳出页面目录的文件请求（`..`、`%2e%2e`、反斜杠、符号链接）：前者照规矩判，后者一律不给。→ Task 2 `decide refuses look-alikes`、`asset paths never leave the folder`。
5. 记录的标题、会话名里有引号、反斜杠、换行、U+2028、emoji、`</script>`：拼进 `rapp.set(JSON.parse("…"))` 的脚本以后页面拿到的 JSON 和原文一字不差，脚本不会断开。→ Task 2 `script strings survive quotes, line separators and emoji`。

---

### Task 1（Mac）: `CanvasHole`、`NativeCover`、`ChannelCanvasPane` 的桌面分支

**Files:**
- Create: `gui/lib/canvas/canvas_hole.dart`、`gui/lib/ui/native_cover.dart`
- Modify: `gui/lib/canvas/canvas_pane.dart`、`gui/lib/app_lock/lock_screen.dart`（`LockGate`）
- Test: `gui/test/canvas/canvas_hole_test.dart`、`gui/test/canvas/canvas_pane_test.dart`、`gui/test/app_lock/lock_screen_test.dart`

**Interfaces:**
- Consumes: 计划 C Task 6 的 `CanvasPane`、`ChannelCanvasPane`、`CanvasEvent`、通道协议。
- Produces（`canvas_hole.dart`）：
  - `class CanvasFrame { const CanvasFrame({required this.x, required this.y, required this.width, required this.height, required this.shown, required this.bg}); final int x, y, width, height; final bool shown; final String bg; Map<String, Object?> toJson(); }`，按值相等（`==`、`hashCode`）；`toJson` 的键 `x y width height shown bg`；`bg` 写成 `#rrggbb`
  - `CanvasFrame holeFrame(Rect r, {required double dpr, required bool physical, required bool shown, required String bg})`：`physical` 时四条边各乘 `dpr` 再 `round()`，否则直接 `round()`；`width = right - left`、`height = bottom - top`（先取整边再相减，相邻两块不会差一像素）
  - `bool holeShown({required bool routeCurrent, required bool tickerOn, required bool covered, required Size size})`：`routeCurrent && tickerOn && !covered`，且宽高都至少 1
  - `class CanvasHole extends StatefulWidget { const CanvasHole({super.key, required this.onFrame}); final ValueChanged<CanvasFrame> onFrame; }`：画一块 `RappTokens.of(context).bg` 的 `ColoredBox`；每帧结束后（`addPostFrameCallback`，回调里再登记下一次；它自己不要帧）算 `holeFrame(自己的全局矩形, dpr: View.of(context).devicePixelRatio, physical: defaultTargetPlatform == TargetPlatform.windows, shown: holeShown(routeCurrent: ModalRoute.of(context)?.isCurrent ?? true, tickerOn: TickerMode.of(context), covered: NativeCover.of(context), size: 自己的大小), bg: …)`，和上一次发的不同才 `onFrame`；`dispose` 时把上一次的矩形配 `shown: false` 发一次
- Produces（`native_cover.dart`）：`class NativeCover extends InheritedWidget { const NativeCover({super.key, required this.covered, required super.child}); final bool covered; static bool of(BuildContext context); }`（上面没有它时 `false`）
- Produces（`lock_screen.dart`）：`LockGate` 把 `child` 包进 `NativeCover(covered: blocked || lock.idleNotice.value != null)`（多一层 `ValueListenableBuilder` 听 `lock.idleNotice`）
- Produces（`canvas_pane.dart`）：
  - `CanvasFailed` 加 `final String? why;`（`const CanvasFailed({this.why})`）；原生 `{what: failed, why: 'runtime'}` → `CanvasFailed(why: 'runtime')`
  - 顶层 `bool get canvasNativeChild`：`defaultTargetPlatform` 是 `windows` 或 `linux`
  - `ChannelCanvasPane`：`canvasNativeChild` 时构造就发 `create {id}`；`view()` 回 `CanvasHole(onFrame: (f) => 发 frame {id, ...f.toJson()})`；`canDetach` 在 `macOS`、`windows`、`linux` 为真
  - 通道比计划 C 多两个方法：`create {id}`、`frame {id, x, y, width, height, shown, bg}`。原生在 `detach` 之后、`attach` 之前收到的 `frame` 一律不理（分离时占位页把 `CanvasHole` 拆掉，会发一次 `shown: false`）

- [ ] **Step 1: 写测试**
  - `canvas_hole_test.dart`：
    - `frames are physical pixels on Windows and logical on Linux`：`r = Rect.fromLTRB(10.3, 20.5, 310.5, 220.5)`；`holeFrame(r, dpr: 1.5, physical: true, …)` 是 `x 15, y 31, width 451, height 300`；`physical: false` 是 `x 10, y 21, width 301, height 200`。
    - `holeShown needs all four`：四个条件各缺一个都是 `false`；`Size(0, 300)` 是 `false`。
    - `the hole reports its place once`（`debugDefaultTargetPlatformOverride = TargetPlatform.windows`，`tester.view.devicePixelRatio = 2`）：`Padding(left 40, top 60)` 里一个 400×300 的 `CanvasHole` → 最后一帧 `x 80, y 120, width 800, height 600, shown true`；再 `pump` 两次，`onFrame` 只被调过 1 次。
    - `the hole hides while a menu or dialog is open`：`showMenu` 后 `pumpAndSettle` → 最后一帧 `shown false`；关掉菜单 → `shown true`；`showDialog` 同样。
    - `the hole hides under the app lock`：外面包 `NativeCover(covered: true)` → `shown false`；换成 `false` → `shown true`。
    - `the hole goes away hidden`：把 `CanvasHole` 从树里拿掉 → 最后一帧 `shown false`，矩形和之前一样。
  - `lock_screen_test.dart` 的 `LockGate covers native views while blocked or counting down`：`child` 里放一个读 `NativeCover.of` 的小部件；锁着 → `true`；开着、`idleNotice.value = 20` → `true`；开着、`idleNotice.value = null` → `false`。
  - `canvas_pane_test.dart`（拦 `rapp/canvas`）：
    - `a desktop pane creates its view and sends frames`：`linux` 下 `ChannelCanvasPane()` 发出 `create {id}`；`view()` 是 `CanvasHole`；挂上去以后发出 `frame`，参数有 `id x y width height shown bg`。`macos` 下不发 `create`。
    - `canDetach on the three computers only`：`macos`、`windows`、`linux` 为真，`ios`、`android` 为假（替换计划 C「只在 macOS 为真」的那条断言）。
    - `failed carries why`：`{what: 'failed', why: 'runtime'}` → `CanvasFailed` 的 `why == 'runtime'`；不带 `why` → `null`。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/canvas/canvas_hole_test.dart test/canvas/canvas_pane_test.dart test/app_lock/lock_screen_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同一条命令通过；`flutter analyze` 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 桌面外壳的占位和遮挡（Dart）`。

### Task 2（Mac）: 共用的 `gui/desktop/canvas_rules.h` 和守卫

**Files:**
- Create: `gui/desktop/canvas_rules.h`（只 `#include` 标准库，全部 `inline`，C++17）、`gui/desktop/tests/canvas_rules_test.cc`、`scripts/test-canvas-rules.sh`
- Modify: `gui/pages/test/guard.test.ts`
- Test: `gui/desktop/tests/canvas_rules_test.cc`、`gui/pages/test/guard.test.ts`

**Interfaces:**
- Produces（`namespace rapp::canvas`）：
  - `enum class Nav { allow, cancel, act };`、`inline constexpr const char *kPage = "rapp-app://canvas/index.html";`
  - `std::string action(std::string_view url)`：`rapp-do:` 开头（不分大小写），从冒号后到第一个 `?`（或结尾）恰好是 `open` 或 `place` 就回它，否则 `""`（同计划 C 的 `CanvasDecide.action`）
  - `bool is_page(std::string_view url)`：scheme、host 不分大小写，等于 `kPage`，后面没有 `?`、`#`
  - `Nav decide(std::string_view url, bool main_frame, bool tapped)`：不是主框架 → `cancel`；`is_page` → `allow`；`action` 不空且 `tapped` → `act`；其余（含 http、https）→ `cancel`
  - `std::optional<std::string> asset(std::string_view url)`：`rapp-app://canvas/` 开头（不分大小写），去掉 `?`、`#` 及以后，剩下的路径不空、不含 `%`、反斜杠、NUL，每一段都不是空、`.`、`..` → 回这个相对路径，否则 `nullopt`
  - `std::optional<std::filesystem::path> file(std::string_view url, const std::filesystem::path &root)`：`asset` 过了，`root / 相对路径`（UTF-8 用 `std::filesystem::u8path`）`weakly_canonical` 以后在 `weakly_canonical(root)` 下面、是普通文件 → 回它
  - `const char *mime(const std::filesystem::path &p)`：`.html` `text/html; charset=utf-8`、`.js` `text/javascript; charset=utf-8`、`.css` `text/css; charset=utf-8`，别的 `application/octet-stream`
  - `std::string js_string(std::string_view utf8)`：带双引号的 JS 字符串字面量；转义双引号、反斜杠、小于 0x20 的字节（写成 `\u00XX`）、U+2028、U+2029（写成 `\u2028`、`\u2029`）；别的字节原样
  - `std::string script(std::string_view method, const std::map<std::string, std::string> &args)`：`set` → `rapp.set(JSON.parse(<scene>), JSON.parse(<opts>))`、`patch` → `rapp.patch(JSON.parse(<patch>))`、`theme` → `rapp.theme(JSON.parse(<theme>))`、`fit` → `rapp.fit()`、`select` → `rapp.select(<node>)`（没有 `node` 写 `null`）；尖括号里的都过 `js_string`；缺参数或别的方法 → `""`
  - `struct Taps { void down(int64_t ms); void up(int64_t ms); void lift_if_released(bool button_down, int64_t ms); bool just_now(int64_t ms) const; }`：`down` 记下「按着」；`up` 记下时刻、清掉「按着」；`lift_if_released`：按着且 `!button_down` → `up(ms)`；`just_now`：有过 `up` 且 `ms - 那一刻 < 1000`
- `scripts/test-canvas-rules.sh`：`${CXX:-c++} -std=c++17 -Wall -Wextra -Werror -Igui/desktop gui/desktop/tests/canvas_rules_test.cc -o <临时目录>/t && <临时目录>/t`，临时目录用完删；Mac 和 Linux 都跑它。

- [ ] **Step 1: 写测试**（`canvas_rules_test.cc`，`assert`，最后打一行 `PASS canvas rules`，照 `gui/linux/runner/tests/` 的写法）：
  - `decide takes only open and place right after a tap`：照计划 C `testCanvasTakesOnlyOpenAndPlaceRightAfterATap` 的同一张表（`rapp-do:open?node=c2%2Fk%2Fitem%3A1`、`rapp-do:place?node=c1&x=0&y=0&width=960&height=320` 点过 → `act`、没点过 → `cancel`；`kPage` → `allow`；子框架 → `cancel`）。
  - `decide refuses look-alikes`：`RAPP-DO:open?node=a` 点过 → `act`；`rapp-do:open/../x?node=a`、`rapp-do:openx?node=a`、`rapp-do:run`、`rapp-do:`、`rapp-do://open?node=a`、`https://example.com`、`rapp-app://canvas/index.html?x=1`、`rapp-app://canvas/index.html#a`、`rapp-app://reader/index.html`、`file:///etc/hosts` → 点过也 `cancel`；`RAPP-APP://CANVAS/index.html` → `allow`。
  - `asset paths never leave the folder`：临时目录 `root` 里放 `index.html`、`canvas.js`，外面放 `secret`，`root/out` 是指向 `../secret` 的符号链接 → `file("rapp-app://canvas/canvas.js?v=1", root)` 是那个文件；`rapp-app://reader/canvas.js`、`rapp-app://canvas/../secret`、`rapp-app://canvas/%2e%2e/secret`、`rapp-app://canvas/a\..\..\secret`（反斜杠）、`rapp-app://canvas//canvas.js`、`rapp-app://canvas/out`、`rapp-app://canvas/none.js`、`rapp-app://canvas/` → 都是 `nullopt`；`mime` 测三种加一个 `.bin`。
  - `script strings survive quotes, line separators and emoji`：输入是 `{"t":"a"b\c<换行></script><U+2028>😀中"}`（双引号、反斜杠、换行、U+2028 用 UTF-8 字节写进 C++ 字符串）→ `js_string` 的结果里没有裸的换行字节和 U+2028 的三个字节，双引号、反斜杠前面都有反斜杠，`</script>`、emoji、中文的字节原样；`script("set", {{"scene", "{}"}, {"opts", "{}"}})` 恰好是 `rapp.set(JSON.parse("{}"), JSON.parse("{}"))`；`select` 没有 `node` → `rapp.select(null)`；`script("run", {})` 和缺 `opts` 的 `set` → `""`。
  - `taps last one second`：没输入 → `false`；`up(1000)` 后 `just_now(1999)` 真、`just_now(2000)` 假；`down(0)` 后 `lift_if_released(true, 30000)` 不算（`just_now(30000)` 假），`lift_if_released(false, 30010)` 后 `just_now(30500)` 真。
- [ ] **Step 2:** `nice -n 19 scripts/test-canvas-rules.sh` 失败（头文件还没有）。
- [ ] **Step 3:** 写 `canvas_rules.h`。
- [ ] **Step 4:** `nice -n 19 scripts/test-canvas-rules.sh` 打出 `PASS canvas rules`。
- [ ] **Step 5: 守卫**：`guard.test.ts` 的「no script channel into the app」加 `Windows and Linux shells add no script channel`：扫 `gui/windows/runner`、`gui/linux/runner`、`gui/desktop` 下的 `.cpp`、`.cc`、`.h`（文件数大于 0），不许出现 `add_WebMessageReceived`、`PostWebMessageAsJson`、`PostWebMessageAsString`、`AddHostObjectToScript`、`register_script_message_handler`、`script-message-received`。`cd gui/pages && nice -n 19 npm test` 通过；源码摘要要是变了（`test/build.test.ts` 或 `gui/test/pages_digest_test.dart` 红），`npm run build` 后连产物一起提交。
- [ ] **Step 6:** 提交 `feat(canvas): Windows、Linux 外壳共用的导航和文件规矩`。

### Task 3（Mac）: Windows、Linux 用「嵌在主窗口里」那套界面；缺网页组件的话；开源许可

**Files:**
- Create: `gui/lib/canvas/canvas_runtime.dart`、`gui/assets/licenses/webview2.txt`
- Modify: `gui/lib/canvas/canvas_page.dart`（`CanvasFailed` 带 `why == 'runtime'` 时主体换成 `CanvasNoRuntime`）、计划 C 里按 macOS 分支的画布代码（`gui/lib/ui/main_state.dart`、`gui/lib/ui/main_window.dart`、`gui/lib/ui/overview.dart`、`gui/lib/canvas/`，只改审到的地方）、`gui/lib/pages/licenses_page.dart`
- Test: `gui/test/canvas/canvas_page_test.dart`、`gui/test/ui/overview_test.dart`、`gui/test/licenses_page_test.dart`

**Interfaces:**
- Consumes: Task 1 `CanvasFailed.why`、`canDetach`；计划 C 的 `CanvasPage`、`EnterTerm`、`openCanvas`、`PlatformCaps.canvas`、`openLink`。
- Produces：
  - `class CanvasNoRuntime extends StatelessWidget { const CanvasNoRuntime({super.key, required this.platform}); final TargetPlatform platform; }`，字照抄：
    - Windows：标题「这台电脑缺少 WebView2」；「画布要用微软的 WebView2 来显示。Windows 11 自带，有的 Windows 10 没有。」；按钮「去微软网站下载 ›」（`key: canvas-get-runtime`，`openLink(context, 'https://developer.microsoft.com/microsoft-edge/webview2/')`）；「装好以后，关掉画布再开一次。」
    - Linux：标题「这台电脑缺少 WebKitGTK」；「画布要用 WebKitGTK 来显示。在终端运行：」；命令 `sudo pacman -S --needed webkit2gtk-4.1` 和「复制」（`key: canvas-copy-cmd`，复制后说「已复制」）；「装好以后，关掉画布再开一次。」
  - 审计的规矩（DD9）：画布相关的分支（`openCanvas` 的 `drag`/`touch`、`EnterTerm` 用哪一种、主区域放不放 `CanvasPage`、栏用哪一种、汇报是侧栏还是底部弹出）只看 `caps.canvas`：`embedded` 就是 Mac 那一套（`drag: true, touch: false`；本机的会话 `frontLocalTerm`，`overview.dart` 已经在 macOS、Linux、Windows 上给本机终端行接了它）。用 `grep -n "macOS\|isMacOS" gui/lib/canvas gui/lib/ui/main_state.dart gui/lib/ui/main_window.dart gui/lib/ui/overview.dart` 找计划 C 加的那几处。
  - 开源许可：`_projects` 在 ConPTY 后面加 `OpenProject('WebView2 SDK（Microsoft）', 'Windows 上显示项目画布', 'BSD-3-Clause', 'https://www.nuget.org/packages/Microsoft.Web.WebView2', on: {TargetPlatform.windows})` 和 `OpenProject('WebKitGTK', 'Linux 上显示项目画布，用的是系统装的', 'LGPL-2.1 / BSD-2-Clause', 'https://webkitgtk.org', on: {TargetPlatform.linux})`；`_texts` 加 `'WebView2 SDK（Microsoft）': ['webview2']`；`webview2.txt` 是 DD7 那个包里 `LICENSE.txt` 的原文（下载到 scratchpad 里单独的空目录，核对 SHA-256，`unzip -p <包> LICENSE.txt`）。`pubspec.yaml` 已有整个 `assets/licenses/`，不用改。

- [ ] **Step 1: 写测试**
  - `canvas_page_test.dart`：
    - `missing WebView2 says what to get`（`windows`，假 pane 发 `CanvasFailed(why: 'runtime')`）→ 有「这台电脑缺少 WebView2」；点 `canvas-get-runtime` → `openLink` 收到上面的地址；没有「画布页出错了」。
    - `missing WebKitGTK gives the pacman command`（`linux`）→ 有 `sudo pacman -S --needed webkit2gtk-4.1`；点 `canvas-copy-cmd` → 剪贴板是这条命令。
    - `a crash without why still says to reopen`：`CanvasFailed()` → 「画布页出错了，关掉再开一次」（计划 C 的字不变）。
  - `overview_test.dart` 的 `画布 on Linux and Windows opens in the main area and can detach`：平台覆盖成 `linux`、再 `windows`，`caps` 覆盖成 `canvas: embedded`，假 pane 的 `canDetach` 为真 → 点 `count-canvas` 后主区域里是 `CanvasPage`、`openCanvas` 收到 `drag: true, touch: false`；`canvas-more` 里有「分离成独立窗口」。
  - `licenses_page_test.dart`：`openProjects(TargetPlatform.windows)` 有「WebView2 SDK（Microsoft）」、没有「WebKitGTK」；`linux` 反过来；`macOS` 两个都没有；`projectLicenses(TargetPlatform.windows)` 里有一段以 `Copyright (C) Microsoft Corporation.` 开头。
- [ ] **Step 2:** `flutter test test/canvas/canvas_page_test.dart test/ui/overview_test.dart test/licenses_page_test.dart` 失败。
- [ ] **Step 3:** 实现；取 `webview2.txt`。
- [ ] **Step 4:** 测试通过；`nice -n 19 ~/development/flutter/bin/flutter test` 全部照过；`flutter analyze` 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): Windows、Linux 用嵌在主窗口里的画布界面，缺网页组件时说怎么装`。

### Task 4（Mac）: 交接说明、审阅、合并

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1: 门禁**（一次一个，都 `nice -n 19`）：`cd gui && flutter analyze`；`flutter test`；`cd gui/pages && npm test`；`scripts/test-canvas-rules.sh`；`flutter build macos --debug`（Task 1 改了 `LockGate`，确认 Mac 照常编过）。
- [ ] **Step 2: 任务单**：在「项目画布第 2 段：应用」那一节后面加「项目画布第 2 段 D：交给 Windows、Linux 机器」，写：
  - 共用部分是哪个合并提交（Step 4 合并后回填，单独一个 `docs(todo)` 提交）。
  - Windows 机器：从含这个提交的 `origin/main` 开 `feat/canvas-win`，做本计划 Task 5–7，过 `scripts\check-windows.ps1 -Build` 再合并，Windows 集成 session 推送。
  - Linux 机器：开 `feat/canvas-linux`，做 Task 8–10，跑 Task 10 的门禁再合并、推送。
  - 两台的设备验收（Task 7 Step 3、Task 10 Step 3）做完在这里打勾。
  - 已知限制：不经路由的浮层（提示气泡）在 Windows、Linux 上会被画布盖住（DD2）。
- [ ] **Step 3:** 整段（从计划 C 合并之后算起）交给一个新的审阅 agent（opus），按规格 §10、§18 的 U18、U21、D34，计划 B 的约定，计划 C 的 C1–C5、C18–C20 和本计划的 DD1–DD11、Review Focus 核对；改完再跑 Step 1。
- [ ] **Step 4:** `git merge main` 解冲突，再跑 `flutter analyze`、`flutter test`；在本机 `main`（`/Users/bruce/git/rapp`）`git merge --no-ff feat/canvas-p2 -m "merge: 项目画布第 2 段 D：Windows、Linux 外壳的共用部分（feat/canvas-p2）"`。不推送：发版 session 会把 `main` 推上去。回填 Step 2 的提交号。

### Task 5（Windows 机器）: WebView2 进 CMake；网页视图嵌进主窗口、装上画布页、运行脚本

**Files:**
- Create: `gui/windows/runner/webview2.cmake`、`gui/windows/runner/canvas_channel.h`、`gui/windows/runner/canvas_channel.cpp`
- Modify: `gui/windows/runner/CMakeLists.txt`（加 `canvas_channel.cpp`、`include(webview2.cmake)`、include 目录 `${CMAKE_SOURCE_DIR}/../desktop` 和 `${RAPP_WEBVIEW2_INCLUDE}`、链接 `${RAPP_WEBVIEW2_LIB}` `shlwapi.lib` `version.lib`）、`gui/windows/CMakeLists.txt`（`install(FILES "${RAPP_WEBVIEW2_LICENSE}" DESTINATION "${CMAKE_INSTALL_PREFIX}" RENAME LICENSE.WebView2.txt COMPONENT Runtime)`）、`gui/windows/runner/flutter_window.h`、`flutter_window.cpp`、`gui/lib/platform_caps.dart`（`windows` 加 `canvas: CanvasHost.embedded`）、`gui/test/platform_caps_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `create`、`frame` 和计划 C 的通道协议；Task 2 的 `kPage`、`file`、`mime`、`script`。
- Produces（`webview2.cmake`）：`RAPP_WEBVIEW2_VERSION 1.0.4370.26`、`RAPP_WEBVIEW2_SHA256 1c0dacac84b70109b3fd42f90c53a0ba942abc3a87590d7a4e0ccd86e4a06cf4`；有环境变量 `RAPP_WEBVIEW2_NUPKG` 就用那个文件，否则 `file(DOWNLOAD … EXPECTED_HASH SHA256=…)` 到 `${CMAKE_BINARY_DIR}/webview2/`；两种都核对 SHA-256，不对就 `message(FATAL_ERROR)` 写明期望和实际的值；`file(ARCHIVE_EXTRACT)` 只解 `build/native/include/`、`build/native/<x64|arm64>/WebView2LoaderStatic.lib`、`LICENSE.txt`（`CMAKE_GENERATOR_PLATFORM` 或 `CMAKE_SYSTEM_PROCESSOR` 是 ARM64 时 `arm64`，否则 `x64`）；导出 `RAPP_WEBVIEW2_INCLUDE`、`RAPP_WEBVIEW2_LIB`、`RAPP_WEBVIEW2_LICENSE`
- Produces（`canvas_channel.h`）：`namespace rapp { class CanvasChannel { public: CanvasChannel(flutter::BinaryMessenger *messenger, HWND main); ~CanvasChannel(); void ParentMoved(); }; }`；通道 `rapp/canvas`（`StandardMethodCodec`）；每个 `id` 一份：宿主子窗口、environment、controller、webview、`ready`、最近一次 `frame`、`rapp::canvas::Taps`、分离时的窗口
- 行为：
  - `create {id}`：先 `GetAvailableCoreWebView2BrowserVersionString(nullptr, &v)`，失败或 `v` 为空 → `event {id, what: failed, why: runtime}`。否则建宿主子窗口（窗口类 `RappCanvasHost`，`WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN`，父窗口是主窗口，先藏着，`SetWindowPos(HWND_TOP)`）；`CreateCoreWebView2EnvironmentWithOptions(nullptr, <%LOCALAPPDATA%\rapp\WebView2>, options, …)`，`options` 经 `ICoreWebView2EnvironmentOptions4::SetCustomSchemeRegistrations` 登记 `rapp-app`（`TreatAsSecure`、`HasAuthorityComponent` 为真）和 `rapp-do`（`HasAuthorityComponent` 为假）；controller 建好后关掉这些设置：`IsWebMessageEnabled`、`AreHostObjectsAllowed`、`AreDevToolsEnabled`、`AreDefaultContextMenusEnabled`、`IsStatusBarEnabled`、`IsZoomControlEnabled`、`AreBrowserAcceleratorKeysEnabled`、`IsPinchZoomEnabled`、`IsSwipeNavigationEnabled`、`IsPasswordAutosaveEnabled`、`IsGeneralAutofillEnabled`；`AddWebResourceRequestedFilter(L"*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)`：`file(uri, root)` 有 → `SHCreateStreamOnFileEx`，回 200 和 `Content-Type: <mime>`；没有 → 空的 404；`Navigate(kPage)`；`NavigationCompleted` 成功且地址是页面 → `ready = true`、`event {what: ready}`。环境或 controller 建不起来 → `event {what: failed}`（不带 `why`）。
  - `root`：`GetModuleFileNameW` 的目录下 `data\flutter_assets\assets\pages\canvas`
  - `frame {…}`：存起来，controller 没好就等好了再用；没分离时 `SetWindowPos(host, HWND_TOP, x, y, width, height, SWP_NOACTIVATE | (shown ? SWP_SHOWWINDOW : SWP_HIDEWINDOW))`、`put_Bounds({0, 0, width, height})`、`put_IsVisible(shown)`；`bg` 变了 → `ICoreWebView2Controller2::put_DefaultBackgroundColor`（不透明）
  - `set`、`patch`、`theme`、`fit`、`select`：`ready` 时 `ExecuteScript(<script(method, args) 转 UTF-16>)`，否则丢掉（C5）
  - `close {id}`：`controller->Close()`，销毁宿主和分离的窗口，去掉这一项
  - `ParentMoved()`：每个 controller `NotifyParentWindowPositionChanged()`；`FlutterWindow::MessageHandler` 在 `WM_MOVE` 时调
  - `FlutterWindow::OnCreate`：`!is_cm_` 时在别的通道后面建 `canvas_channel_`；`OnDestroy` 里在 `flutter_controller_` 之前释放它

- [ ] **Step 1: 先验证 4 件事**（一张临时的测试画布，结果写进本任务的提交说明）：(a) 主窗口里网页视图盖在 Flutter 上面，看得见、点得到，Flutter 重画时不把它盖掉；被盖掉就给 Flutter 的视图窗口（`flutter_controller_->view()->GetNativeWindow()`）加 `WS_CLIPSIBLINGS` 再试；还不行就停下来报告用户（退路是 Windows 上画布只开在独立窗口里，和 U18 不符，要用户定）。(b) `rapp-app://canvas/index.html` 和它引的脚本、样式在现在的 CSP 下都加载了（页面里有 `window.rapp`）；不行就停下来报告（DD3）。(c) 页面里 `location.assign('rapp-do:open?node=a')` 走到 `NavigationStarting`。(d) 点一张卡片、按住容器拖 6 秒再松手，`IsUserInitiated` 各是什么；宿主窗口收不收得到 `WM_PARENTNOTIFY`（`WM_LBUTTONDOWN`）。(c)、(d) Task 6 要用。
- [ ] **Step 2: 写测试**：`platform_caps_test.dart` 加 `Windows has the canvas in the main window`：`PlatformCaps.forOs('windows').canvas == CanvasHost.embedded`（计划 C 加的 `canvas` 断言按平台分开）。
- [ ] **Step 3:** 实现上面的接口和行为。
- [ ] **Step 4:** `cd gui; flutter test test\platform_caps_test.dart` 通过；`flutter build windows --debug` 编过（第一次会下载 SDK；下不了就设 `RAPP_WEBVIEW2_NUPKG`）；`dumpbin /dependents build\windows\x64\runner\Debug\rapp-gui.exe` 里没有 `WebView2Loader.dll`；`build\windows\x64\runner\Debug\LICENSE.WebView2.txt` 在。
- [ ] **Step 5: 手动冒烟**（调试包；测试数据照计划 C Task 11 Step 5：临时仓库、测试项目，测完解绑、删掉）：项目范围的全景点「画布」→ 主区域里看得到卡片；拉窄、拉宽主窗口，网页视图跟着；把主窗口拖到缩放不同的另一块屏，还对得齐；开「▾」菜单时画布藏起来、关了回来；应用锁锁上时看不到画布。
- [ ] **Step 6:** 提交 `feat(windows): 画布页嵌进主窗口（WebView2）`。

### Task 6（Windows 机器）: 只接刚点过的 `open`、`place`；分离和放回；进程崩了

**Files:**
- Modify: `gui/windows/runner/canvas_channel.h`、`gui/windows/runner/canvas_channel.cpp`

**Interfaces:**
- Consumes: Task 2 `decide`、`Taps`；Task 5 的每个 `id` 那一份。
- 行为：
  - `NavigationStarting`：先 `taps.lift_if_released(GetAsyncKeyState(VK_LBUTTON) & 0x8000, now)`，`tapped = IsUserInitiated || taps.just_now(now)`（`now` 是 `GetTickCount64()`）；`decide(uri, true, tapped)`：`allow` 放行；`cancel` 取消；`act` 取消并 `event {what: do, url: <uri 原样转 UTF-8>}`。
  - `FrameNavigationStarting` 一律取消；`NewWindowRequested` `put_Handled(TRUE)`、不给新窗口；`ICoreWebView2_18::add_LaunchingExternalUriScheme` 一律 `put_Cancel(TRUE)`（运行时没有这个接口就跳过）。
  - 宿主窗口和分离的窗口的窗口过程：`WM_PARENTNOTIFY` 且 `LOWORD(wParam)` 是 `WM_LBUTTONDOWN` 或 `WM_POINTERDOWN` → `taps.down(now)`。Task 5 Step 1 (d) 要是收不到 `WM_PARENTNOTIFY`，只用 `IsUserInitiated`，并把「拖得久了松手不算数」这种情况（如果有）记进任务单。
  - `detach {id, title}`：建顶层窗口（类 `RappCanvasWindow`，`WS_OVERLAPPEDWINDOW`，标题 `title`，客户区等于宿主现在的大小；放在主窗口右边，那块屏放不下就和主窗口错开 40、40），`put_ParentWindow(新窗口)`、`put_Bounds(客户区)`，藏起宿主，`ShowWindow` + `SetForegroundWindow`，`event {what: detached}`；之后的 `frame` 不理。新窗口 `WM_SIZE` → `put_Bounds`；`WM_MOVE` → `NotifyParentWindowPositionChanged`；`WM_CLOSE` → 不关，`event {what: closed}`（C2：Dart 关画布再发 `close`）。
  - `attach {id}`：`put_ParentWindow(宿主)`，销毁分离的窗口，宿主藏着等下一个 `frame`，`event {what: attached}`。
  - `raise {id}`：分离着 → 那个窗口 `SetForegroundWindow`；否则主窗口（最小化了先 `ShowWindow(SW_RESTORE)`）。
  - `ProcessFailed`：渲染进程没了，第一次 `Reload()`，再没了 `event {what: failed}`；浏览器进程没了，丢掉 controller 照 `create` 的流程重建一次（宿主不变），再没了 `failed`。

- [ ] **Step 1:** 实现。
- [ ] **Step 2:** `flutter build windows --debug` 编过。
- [ ] **Step 3: 手动验证**（同 Task 5 Step 5 的测试项目；每条结果写进提交说明）：
  - 点一张历史的卡片 → 汇报栏出来，卡片描白边；点开着的会话的卡片 → 进终端，嵌着的画布关掉（C3）。
  - 拖一个容器松手 → `git diff` 只有这个容器的 4 个数；按住拖 6 秒再松手，结果一样（做不到的按 Task 5 Step 1 (d) 记下）。
  - 没点过不接：临时在 `canvas_channel.cpp` 里让页面 `ready` 后 2 秒自己 `ExecuteScript("location.assign('rapp-do:open?node=a')")` → 什么都没发生；换成 `https://example.com` → 页面不走。验证完删掉这段。
  - 「⋯ → 分离成独立窗口」→ 画布到了新窗口，平移缩放没变；主窗口那块是「画布在独立窗口里」；点那个窗口的关闭按钮 → 画布关掉；再开一次，分离后「放回主窗口」→ 回到主区域，没重载。
  - 在任务管理器里结束 WebView2 的渲染进程 → 画布自己回来；连着结束两次 → 「画布页出错了，关掉再开一次」。
- [ ] **Step 4:** 提交 `feat(windows): 画布只接刚点过的 open 和 place，能分离和放回`。

### Task 7（Windows 机器）: 安装包、门禁、设备验收、合并

**Files:**
- Modify: `scripts/test-windows-package.ps1`、`tasks/todo.md`（Task 4 那一节的 Windows 几条）

- [ ] **Step 1:** `test-windows-package.ps1` 照 `LICENSE.ConPTY.txt` 那条加一条：包里有 `LICENSE.WebView2.txt`、开头是 `Copyright (C) Microsoft Corporation.`；包里没有 `WebView2Loader.dll`。
- [ ] **Step 2: 门禁**：`scripts\check-windows.ps1 -Build`，屏幕上每步 `ok`，日志最后一行 `EXIT=0`。
- [ ] **Step 3: 设备验收**（照规格 §15 第 2 段，在 Windows 上做，结果写进任务单）：1 打开看到 2 个容器；2 推一条记录 3 秒内多一张卡片；3 拖容器只改 4 个数，重开位置还在；4 历史的卡片只看汇报，网址交给系统浏览器，文件在查看页打开；6 本机有仓库时改 Mermaid 文件 3 秒内更新；8 看板超上限栏头变色；9 个人层的标记；10 没有画布目录时写明怎么建；11、12、13 会话卡片跟着会话变，结束后变回历史的卡片；U18 分离、放回、关独立窗口；没有 WebView2 运行时（找一台没装的机器；找不到就写「没验」）显示「这台电脑缺少 WebView2」。
- [ ] **Step 4:** `git fetch origin; git merge origin/main` 进 `feat/canvas-win`，再跑 Step 2；在 `D:\git\rapp` 的 `main` 上 `git merge --no-ff feat/canvas-win -m "merge: 项目画布 Windows 外壳（feat/canvas-win）"`。由 Windows 集成 session 推到 `origin/main`（`platform_caps.dart` 是共用的 Dart，发版 session 会算一次 macOS 改动）。不改版本号、不打 tag。

### Task 8（Linux 机器）: `FlView` 进 `GtkOverlay`；`librapp_canvas.so` 的装载和缺 WebKitGTK 时的退路；网页视图嵌进主窗口

**Files:**
- Create: `gui/linux/runner/rapp_canvas.h`、`gui/linux/runner/rapp_canvas.cc`（主程序里：登记通道、`dlopen`、退路）、`gui/linux/runner/canvas/rapp_canvas_web.h`、`gui/linux/runner/canvas/rapp_canvas_web.cc`（`librapp_canvas.so`：WebKitGTK 的外壳）、`gui/linux/runner/tests/canvas_web_test.cc`、`scripts/test-linux-canvas.sh`
- Modify: `gui/linux/runner/my_application.cc`、`gui/linux/runner/CMakeLists.txt`、`gui/linux/CMakeLists.txt`、`gui/lib/platform_caps.dart`（`linux` 加 `canvas: CanvasHost.embedded`）、`gui/test/platform_caps_test.dart`

**Interfaces:**
- Consumes: Task 1 的 `create`、`frame`；Task 2 的 `kPage`、`file`、`mime`、`script`。
- Produces：
  - `my_application.cc`：`show_window` 里 `GtkWidget *overlay = gtk_overlay_new()`，`FlView` 加进 `overlay`，`overlay` 加进窗口（都 `gtk_widget_show`）；只在 `!connection_manager` 时 `rapp_canvas_register(fl_engine_get_binary_messenger(fl_view_get_engine(view)), GTK_OVERLAY(overlay), window)`。别的照旧（`rapp_desktop_register(view, window)` 不变）。
  - `rapp_canvas.h`：`void rapp_canvas_register(FlBinaryMessenger *messenger, GtkOverlay *overlay, GtkWindow *main);`：库的路径取环境变量 `RAPP_CANVAS_LIB`（测试用），否则 `/proc/self/exe` 所在目录下的 `lib/librapp_canvas.so`；`dlopen(RTLD_NOW | RTLD_LOCAL)` 后 `dlsym("rapp_canvas_web_register")`；成功就交给它；失败就自己登记 `rapp/canvas`：`create {id}` → 回成功，再发 `event {id, what: failed, why: runtime}`，别的方法回成功、什么都不做；`dlerror()` 写一行到标准错误。
  - `rapp_canvas_web.h`：`extern "C" void rapp_canvas_web_register(FlBinaryMessenger *messenger, GtkOverlay *overlay, GtkWindow *main);`；测试用 `extern "C" WebKitWebView *rapp_canvas_web_view_for_test(const char *id);`
  - `rapp_canvas_web.cc`（本任务做到这里）：每个 `id` 一个 `WebKitWebView`：`webkit_web_context_new_ephemeral()`，在这个 context 上 `webkit_web_context_register_uri_scheme("rapp-app", …)`（`file(uri, root)` 有就整个读进 `GBytes`、`webkit_uri_scheme_request_finish(…, mime)`；没有就 `webkit_uri_scheme_request_finish_error`，`G_IO_ERROR_NOT_FOUND`），`webkit_security_manager_register_uri_scheme_as_secure(…, "rapp-app")`；`WebKitSettings` 关掉 `enable-developer-extras`、`enable-html5-local-storage`、`enable-html5-database`、`javascript-can-open-windows-automatically`、`enable-back-forward-navigation-gestures`、`allow-file-access-from-file-urls`、`allow-universal-access-from-file-urls`；`context-menu` 信号回 `TRUE`。`root` 取环境变量 `RAPP_CANVAS_ROOT`（测试用），否则 `<程序目录>/data/flutter_assets/assets/pages/canvas`。`gtk_overlay_add_overlay` 加进去，位置由 `overlay` 的 `get-child-position` 信号按最近的 `frame` 给，先藏着；`webkit_web_view_load_uri(kPage)`；`load-changed` 到 `WEBKIT_LOAD_FINISHED` 且 `webkit_web_view_get_uri` 是页面 → `ready`、`event {what: ready}`。`frame` → 存起来、`gtk_widget_queue_resize`、按 `shown` `gtk_widget_show`/`hide`；`bg` → `webkit_web_view_set_background_color`。`set`、`patch`、`theme`、`fit`、`select` → `ready` 时 `webkit_web_view_evaluate_javascript(web, script(…).c_str(), -1, nullptr, nullptr, nullptr, nullptr, nullptr)`，否则丢掉。`close` → 从父控件拿下、销毁。导航判断、分离在 Task 9。
  - `gui/linux/CMakeLists.txt`：`pkg_check_modules(WEBKIT REQUIRED IMPORTED_TARGET webkit2gtk-4.1)`；`install(TARGETS rapp_canvas_web LIBRARY DESTINATION "${INSTALL_BUNDLE_LIB_DIR}" COMPONENT Runtime)`
  - `gui/linux/runner/CMakeLists.txt`：主程序加 `rapp_canvas.cc`、链接 `${CMAKE_DL_LIBS}`、include `${CMAKE_SOURCE_DIR}/../desktop`；`add_library(rapp_canvas_web SHARED canvas/rapp_canvas_web.cc)`，`OUTPUT_NAME rapp_canvas`、`INSTALL_RPATH "$ORIGIN"`、`apply_standard_settings`、`cxx_std_17`，链接 `flutter`、`PkgConfig::GTK`、`PkgConfig::WEBKIT`，include 同上
  - `scripts/test-linux-canvas.sh`（照 `scripts/test-linux-desktop.sh`）：`c++ -std=c++17 -Wall -Wextra -Werror` 把 `canvas_web_test.cc`、`rapp_canvas.cc` 编成测试程序；`rapp_canvas_web.cc` 另编成一个临时的 `librapp_canvas.so`，用 `RAPP_CANVAS_LIB` 指给测试程序（「装载成功」那条路）；都用 `pkg-config gtk+-3.0 webkit2gtk-4.1`，链 `gui/linux/flutter/ephemeral` 的 `libflutter_linux_gtk`；`RAPP_CANVAS_ROOT=<仓库>/gui/assets/pages/canvas`；在 `xvfb-run -a dbus-run-session --` 里跑，`G_DEBUG=fatal-criticals`

- [ ] **Step 1: 先验证**：只做 `GtkOverlay` 那一步，往 `overlay` 上临时放一个 `GtkLabel`，在 Omarchy（Wayland）上开调试包，看它盖在 Flutter 画面上面、Flutter 重画不把它盖掉。盖掉了就停下来报告用户（退路同 Task 5 Step 1 (a)）。看完拿掉。
- [ ] **Step 2: 写测试**：
  - `platform_caps_test.dart` 加 `Linux has the canvas in the main window`：`PlatformCaps.forOs('linux').canvas == CanvasHost.embedded`。
  - `canvas_web_test.cc`（假的 `FlBinaryMessenger` 照 `gui/linux/tests/windows_smoke.cc`：收下原生发给 Dart 的 `event`，也能把方法调用送进通道）：
    - `missing library says runtime`：`RAPP_CANVAS_LIB=/nonexistent`（测试里 `setenv` 后再 `rapp_canvas_register`）后送 `create {id: c1}` → 收到 `event {id: c1, what: failed, why: runtime}`。
    - `page loads and takes a set`：用临时的 `librapp_canvas.so`，`create` 后 10 秒内收到 `ready`；`set`，`scene` 是 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas` 的原文、`opts` 是 `{}`；跑 `document.querySelectorAll('[data-node]').length`，结果大于 0。
    - `frame places and hides the view`：`frame {x: 40, y: 60, width: 400, height: 300, shown: true}` 后网页视图的 allocation 是这个矩形、可见；`shown: false` 后不可见。
- [ ] **Step 3:** 写 `scripts/test-linux-canvas.sh` 并跑它，新测试失败。
- [ ] **Step 4:** 实现。
- [ ] **Step 5:** `scripts/test-linux-canvas.sh` 全过；`scripts/test-linux-desktop.sh` 照过；`flutter test test/platform_caps_test.dart` 通过；`flutter build linux --debug` 编过，`build/linux/x64/debug/bundle/lib/librapp_canvas.so` 在，`ldd` 里没有 `not found`。
- [ ] **Step 6:** 提交 `feat(linux): 画布页嵌进主窗口（WebKitGTK），缺 WebKitGTK 时照常启动`。

### Task 9（Linux 机器）: 只接刚点过的 `open`、`place`；分离和放回；进程崩了

**Files:**
- Modify: `gui/linux/runner/canvas/rapp_canvas_web.cc`
- Test: `gui/linux/runner/tests/canvas_web_test.cc`

**Interfaces:**
- Consumes: Task 2 `decide`、`Taps`；Task 8 的外壳和测试架子。
- 行为：
  - 网页视图接 `button-release-event`（左键）、`touch-event`（`GDK_TOUCH_END`）、`key-press-event`（`GDK_KEY_Return`、`GDK_KEY_KP_Enter`、`GDK_KEY_space`）→ `taps.up(g_get_monotonic_time() / 1000)`，都回 `FALSE`，事件照常往下走。
  - `decide-policy`：`WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION` 一律 `webkit_policy_decision_ignore`；`NAVIGATION_ACTION`：`webkit_navigation_action_get_frame_name` 不空按子框架算，`tapped = taps.just_now(now) || webkit_navigation_action_is_user_gesture(action)`，`decide(uri, 主框架, tapped)`：`allow` → `use`；`cancel` → `ignore`；`act` → `ignore` 并 `event {what: do, url}`。`RESPONSE` 照默认。
  - `detach {id, title}`：新 `GtkWindow`（标题 `title`，默认大小等于网页视图现在的 allocation，`gtk_window_move` 到主窗口右边，那块屏放不下就错开 40、40），`g_object_ref` 网页视图、从 `overlay` 拿下、放进新窗口、`gtk_widget_show_all`、`gtk_window_present`，`g_object_unref`，`event {what: detached}`；之后的 `frame` 不理。新窗口 `delete-event` 回 `TRUE` 并 `event {what: closed}`。
  - `attach {id}`：网页视图挪回 `overlay`（藏着等 `frame`），销毁新窗口，`event {what: attached}`。
  - `raise {id}`：分离着 `gtk_window_present(新窗口)`，否则 `gtk_window_present(main)`。
  - `web-process-terminated`：第一次 `webkit_web_view_reload`，再来一次 `event {what: failed}`。

- [ ] **Step 1: 写测试**（`canvas_web_test.cc`，接在 Task 8 的「page loads」之后）：
  - `no tap, no do`：跑 `location.assign('rapp-do:open?node=a')`，等 500 毫秒 → 没有 `do`。
  - `a click then do`：往网页视图送一个合成的 `GDK_BUTTON_RELEASE`（`button = 1`，`gtk_widget_event`），再跑 `location.assign('rapp-do:open?node=c2%2Fk%2Fitem%3A1')` → 收到 `do`，`url` 一字不差；1.2 秒后再 `assign` 一次 → 没有。
  - `look-alikes are dropped`：点过以后 `rapp-do:run?x`、`https://example.com`、`rapp-app://canvas/index.html?x=1` → 没有 `do`，`webkit_web_view_get_uri` 还是 `kPage`。
  - `detach and attach keep the page`：`set` 以后 `detach {title: 'rapp · 进度'}` → 收到 `detached`，网页视图的顶层窗口不是主窗口、标题是这个；节点数和分离前一样（没重载）；再送 `frame`，父控件不变；`attach` → 收到 `attached`，顶层又是主窗口。
  - `the close button asks the app`：分离后给新窗口送 `delete-event` → 收到 `closed`，窗口还在；`close {id}` 后窗口没了。
- [ ] **Step 2:** `scripts/test-linux-canvas.sh`，新测试失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `scripts/test-linux-canvas.sh` 全过。
- [ ] **Step 5: 手动验证**（调试包，Omarchy 上，测试项目同 Task 5 Step 5）：点历史的卡片看到汇报；拖容器只改 4 个数；开「▾」菜单时画布藏起来；应用锁锁上看不到画布；分离、放回、关独立窗口；缩放 2 倍的屏幕上对得齐。
- [ ] **Step 6:** 提交 `feat(linux): 画布只接刚点过的 open 和 place，能分离和放回`。

### Task 10（Linux 机器）: 打包、门禁、设备验收、合并

**Files:**
- Modify: `scripts/package-linux.sh`（`optdepends` 加 `'webkit2gtk-4.1: 项目画布'`（DD8，可选依赖；`depends` 不动）；`runtime_packages` 的 `pacman -Q` 不加它（构建机上没装也要能打包）；便携包说明里 `sudo pacman -S --needed …` 那行加 `webkit2gtk-4.1`，下面加一行「项目画布要用 WebKitGTK；没装时 rApp 照常能用，只有画布打不开。」）、`scripts/build-linux.sh`（第 4–5 行的依赖注释加 `webkit2gtk-4.1`）、`tasks/todo.md`（Task 4 那一节的 Linux 几条）

- [ ] **Step 1:** 改上面三个文件。
- [ ] **Step 2: 门禁**（一次一个）：`scripts/test-canvas-rules.sh`；`scripts/test-linux-canvas.sh`；`scripts/test-linux-desktop.sh`；`python3 scripts/test-linux-build.py`；`cd gui && flutter analyze && flutter test`；`scripts/build-linux.sh` 出包，`gui/build/linux/x64/release/bundle/lib/librapp_canvas.so` 在、`ldd` 干净；把这个 `.so` 临时改名后启动 `rapp-gui`，主窗口照常出来，打开画布显示「这台电脑缺少 WebKitGTK」，再改回来。
- [ ] **Step 3: 设备验收**：同 Task 7 Step 3 的条目，在 Omarchy 上做，结果写进任务单。
- [ ] **Step 4:** `git fetch origin && git merge origin/main` 进 `feat/canvas-linux`，再跑 Step 2 的前五条；合进 Linux 机器的本机 `main`：`git merge --no-ff feat/canvas-linux -m "merge: 项目画布 Linux 外壳（feat/canvas-linux）"`，照这台机器平时的做法推到 `origin/main`。不改版本号、不打 tag、不建 release。
