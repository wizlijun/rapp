# 项目画布第 2 段 C：应用（Mac、iPhone、iPad、安卓的外壳和 Dart）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 应用里能打开项目的画布：Mac 和 iPad 的项目视角、手机首页各有一个入口；画布页由各平台的网页视图外壳装载，应用自己找有仓库的设备取画布文件、从中心服务拉记录、经 hub 推导和比出改动包、按会话状态加上 `live`，3 秒内把变化送进页面；点卡片进终端或看汇报，拖容器写回源文件；Mac 上的画布能分离成独立窗口再放回。

**Architecture:** 全部逻辑在平台无关的 Dart 里（`gui/lib/canvas/`）：`CanvasLink`（取文件、推导、比较，本机走 IPC、别的设备走 hub）、`GatherRecords`（中心服务的记录，按项目缓存）、`CanvasIndex`（找有仓库的设备、入口上的摘要、文件缓存）、`withLive`（纯函数加 `live`）、`CanvasController`（一张开着的画布的全部节奏）。页面装在一个抽象的 `CanvasPane` 里：本计划给 iOS、安卓、macOS 各写一个经同一条通道 `rapp/canvas` 说话的原生外壳；计划 D 给 Windows、Linux 实现同一个 `CanvasPane`。界面（画布页、汇报、空页、入口）是 Flutter 画的，页面只画画布本身。

**Tech Stack:** Dart/Flutter（`MethodChannel`、`UiKitView`/`AndroidView`/`AppKitView`、fake_async），Swift（WebKit，iOS 和 macOS 两个 Runner 共用一个文件），Kotlin（`android.webkit.WebView`），计划 A 的 hub 命令和 IPC，计划 B 的画布页（`gui/assets/pages/canvas/`）。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md`（§7、§9、§10、§10.1、§15 第 2 段验收 1–14、§16、§17、§18 的 U17–U21 和 D27–D35）；效果图 `docs/superpowers/specs/2026-12-14-rapp-project-canvas-mocks/`（读 `index.html` 的说明和 `mock.js`、`mock.css`，**不要打开 PNG**）；计划 A `docs/superpowers/plans/2026-12-14-rapp-canvas-p2a-rust.md`（Task 6 `Bundle`、Task 8 场景、Task 9 改动包、Task 13 取文件的 4 个操作和错误词、Task 14 hub 的 6 条命令）；计划 B `docs/superpowers/plans/2026-12-14-rapp-canvas-p2b-page.md` 的「页面和外壳之间的约定」和 B1–B19；代码调研 `.superpowers/canvas-p2-research.md`（§1、§2、§3、§4、§5、§8、§11、§12；行号在 main f97779bd 上读的，动手前核对自己用到的那几处）。

本计划只做 D35 的 C 份：改 `gui/lib/`、`gui/test/`、`gui/ios/`、`gui/android/`、`gui/macos/`，新建 `gui/darwin/`；不改 `rust/`、`gui/pages/`、`gui/assets/pages/`（计划 A、B 已做完并合并）。在同一个分支 `feat/canvas-p2` 上接着计划 B 做；开工前核对 `gui/assets/pages/canvas/index.html` 在、`rust/hub/src/canvas.rs` 在。

## Global Constraints

- 画布开着时，新记录在 3 秒内显示出来。应用把 1 秒内的多次变化合成 1 个改动包。（§10、D18）
- 改动包里没提到的节点不动。（§10）
- 外壳现在对 `rapp-do:` 一律不接。只为画布页放开 `open`、`place` 这 2 个动作，只在人刚点过、刚拖过时才接；阅读页、副本页、网页照旧不接。（§10）
- `open`：正在工作的卡片，直接进入它的终端；历史的卡片，只显示这件事的汇报。（§10、§10.1）
- `place`：只对容器有效。应用把新的位置和大小写回源文件，git diff 只有这个容器的 4 个数。（§10）
- 电脑和平板上能拖容器。手机上只看、只点。（§10、D17）
- 正在工作的卡片：会话现在还开着，并且这张卡片是这个会话在这个容器里最新的一条；历史的卡片：其余所有的（会话已经结束、同一个会话更早的记录、没有 `ref.session` 的）。（§10.1）
- `live` 不来自记录，也不进项目数据服务。应用从它已有的会话状态里取，和总览里的会话卡片是同一个来源。（§10.1、D24）
- 会话的状态变了，应用发一个改动包，只换这张卡片的 `live`。会话结束了，改动包去掉 `live`，卡片变回历史的卡片。都在 3 秒内。`live` 只换卡片的画法，不换位置和大小。（§10.1）
- 会话在别的设备上也一样。进入终端走现有的打开远端会话的路。会话所在的设备不在线时，卡片算历史的卡片。（§10.1、D33）
- 汇报是这条记录自己的内容：`title`、`text`、时间、谁做的、会话编号，加上它的链接。`file` 在阅读页里开，`url` 在内置浏览器里开，`commit` 显示提交号。会话结束以后没有进入终端的入口。（§10.1）
- 汇报里，§5.3 约定的种类词和状态词显示中文；不认识的词原样显示。（U20）
- 应用自己从中心服务拉记录、收 `gather.added`，再交给 hub 推导和比出改动包。向有项目目录的设备要画布目录里的文件，场景在本地算。那台设备不在线时，用上次取到的文件照样随记录更新。（D27）
- 应用按中心服务 `context` 文档里这个项目的 `devices` 找在线的设备要文件；列表空时再问贴了这个项目「#」的设备。（D28）
- 别的设备每 3 秒问一次文件变没变（带上次的摘要，没变只回一句）。（D30）
- 手机上点汇报里的文件，向有仓库的设备取这个文件（只许取项目目录里的），在阅读页里开。（D31）
- 空画布页上不写「跟 Host 说」。（D32）
- iPhone 的入口：手机首页「在干活」下面加一段「画布」，每个有画布的项目一行。（U17）
- Mac 的画布页默认嵌在主窗口里，和串流窗口一样，顶栏菜单里能「分离成独立窗口」「放回主窗口」。（U18）
- 第 2 段全平台都做（U21）；本计划做 Mac、iPhone、iPad、安卓，Windows、Linux 是计划 D（D34、D35）。
- 没有画布目录的项目，界面写明怎么建，不报错。（验收 10）
- 页面和外壳之间只有计划 B 的约定：外壳调 `window.rapp.set/patch/theme/fit/select`；页面回外壳只有两种导航。不加脚本消息通道（`gui/pages/test/guard.test.ts` 守着）。
- 给人看的字照 CLAUDE.md「写给用户看的文字」：中文、短句、不用行话、事实照抄、一句一件事；用界面上的词。
- 机器的规矩：`flutter test`、`flutter analyze`、`xcodebuild`、`gradlew`、`cargo`、`scripts/build-android.sh` 一律 `nice -n 19`，同一时间只跑一个重的；flutter 在 `~/development/flutter/bin/flutter`；不动这台 Mac 上已装、正在用的 rapp-service 和中心服务；不改版本号（`gui/pubspec.yaml` 的 `version`、`rust/Cargo.toml`、`Cargo.lock`）、不打 tag、不推送；看图、截图一律交给子 agent，子 agent 看图前先跑 `scripts/shrink-image.sh`，主会话不读图片。

## 计划里替规格做的决定（实现照此，合并时报给用户）

- C1：Mac 上画布占主窗口的主区域（和全景、舞台并列的第三种），顶上是画布自己的栏；iPad、iPhone、安卓上画布是内置浏览器那一叠里的一页（`openInBrowser`），和阅读页一样。原因：Mac 没有浏览器那一叠，主区域就是「嵌在主窗口里」；平板和手机已有那一叠，返回、完成都现成。
- C2：分离：原生把同一个网页视图从主窗口里挪进一个自己的 `NSWindow`，放回时再挪回来，页面不重载、平移缩放不变。分离后主窗口的画布区域留着栏、条子和汇报，中间写「画布在独立窗口里」，有「切到窗口」「放回主窗口」两个按钮（照串流的占位，`gui/lib/layout/cell_body.dart:208`）。点独立窗口的关闭按钮是关掉画布（照串流的独立窗口，`DetachedWindow.swift:357`）。在独立窗口里点历史的卡片，汇报出在主窗口的画布区域，主窗口提到前面。
- C3：在嵌着的画布里点正在工作的卡片进终端，画布关掉、主区域换成舞台（和点总览卡片一样）；分离着的画布不关。
- C4：Swift 只共用一个文件 `gui/darwin/CanvasWeb.swift`（只引 Foundation 和 WebKit）：导航的判断 `CanvasDecide`、页面文件 `CanvasPages`、网页视图的主人 `CanvasWeb`。两个 Xcode 工程都把它编进 Runner。阅读页、副本页、网页的 Swift（`WebPreview.swift`）仍只在 iOS 工程里；浏览器规格 §8.3「两个工程共用同一份源文件」只对画布做到。iOS 的 `WebPreview.decide` 加 `Kind.canvas`，直接用 `CanvasDecide` 的结果，所以一张表里能看到所有页面的规矩。
- C5：所有平台用同一条通道 `rapp/canvas` 和同一个视图类型 `rapp/canvas`；场景、改动包、主题都以 JSON 字符串传。原生不重放：页面每次加载完（第一次、进程崩了重载）都告诉 Dart `ready`，Dart 收到就整张 `set` 一次。计划 D 不走这条通道也行，只要实现 `CanvasPane`。
- C6：找有仓库的设备，按这个次序问：本机（有本机服务的电脑，走 IPC）→ `context` 文档里这个项目的 `devices` → 这个项目的 `Project.devices`；去重，不在线的跳过；回 `no_dir` 或「对方版本旧」的接着问下一台；第一台回了画布列表的就是它。本机放最前：不走网络，而且仓库就在这里时不会被一份旧的设备列表带到别的机器上去。
- C7：记录：每个被看着的项目（开着的画布、入口上有画布的项目）一个游标，`GET /gather/v1/since?scope=<项目>&seq=<n>&limit=5000`，`more` 为真接着拉；同一个 `id` 后来的取代先来的；`store` 变了这个项目从 0 重拉；每个项目存一份在 `<local>/gather-cache/<项目 id 编码>.json`（`{"store","seq","records"}`），最多每 5 秒写一次。没有中心服务时用存着的。
- C8：节奏：本机有仓库时每 1 秒问一次文件（D30「有仓库的设备按 1 秒看」），别的设备每 3 秒；记录变了、文件变了、会话状态变了都只是「有变化」，第一个变化立刻处理，之后 1 秒内的变化攒到这一秒结束时一起处理成 1 个改动包。只是 `live` 变了不重新推导，在上次的场景上重新加 `live` 再比。
- C9：同一时间整个应用只开一张画布（`MainState.canvas`）；它的推导和比较一个接一个跑（hub 的回复按事件名对，不会串）；每次换画布、关画布都加一代，旧一代的回复丢掉。
- C10：`live` 的取法：这台设备的终端列表（本机的从本机服务，别的从 hub）里有这一行、没结束、设备在线，才有 `live`。`state`、`kind`、`msg`、`app` 取这一行程序报的状态；程序没报状态时 `state` 是 `idle`。`word` 是总览卡片第二行的状态字：有程序状态时 `programPart(ps).text`，没有时 `lampWord(termLamp(row, now))`。`name` 是总览卡片的标题（会话开着的用 `entryFor(key)` 那张卡片的标题，没开的用标签，再没有用 `termDisplayName(row.shown, row.host)`）。`device` 是 `deviceName(device)`。同一个容器里同一个会话的卡片按 `(data.at, 节点 id)` 取最大的那张。
- C11：汇报里的会话一行写「<设备名> · <编号>」（编号去掉 `term:pty:`），后面一行小字：会话还开着写「还开着」、结束了写「已经结束」、设备不在线写「设备不在线」。历史的卡片不管会话开没开，汇报里都没有进终端的按钮（§10.1）。
- C12：U20 的词表（Task 10 的 `kindWord`、`stateWord`）。谁做的：`by.name`，没有时 `host` 写「Host」、`person` 写「有人」、`program` 写「程序」。
- C13：汇报里的文件：每个平台都经 `project_file` 取到 `files/from/<设备 id>/project/<项目 id>/<路径>`，再 `openView`。手机、平板是阅读页；Mac 没有阅读页（`readerHere` 只在 iOS、安卓），是 Flutter 的查看页，按钮写「打开 ›」，别处写「在阅读页打开 ›」。网址照 `openLink`：手机、平板进内置浏览器，Mac 交给系统浏览器。提交号显示前 8 位，「复制」复制整个。
- C14：入口。Mac、iPad：项目范围（不是「全部」，不是「自由区」）的全景第一行，「项目」后面一格「画布」，任何项目都有，按摘要写（Task 11）。手机：首页「画布」一段只列有画布的项目，每个项目一行（多张画布的写名字排第一的那张，进去以后在 ▾ 里换），超过 3 行收起成「还有 N 个」；一个都没有就不出这一段。摘要每 60 秒刷新一次，回到前台、项目变了、连上中心服务时马上刷新，存盘，启动时就有。「N 个图」是源文件里容器的个数；「最新」是这个项目里最晚一条卡片记录（不算 `gone`）的时间。
- C15：手机首页没有画布的项目不出现，所以手机上的空页只在「这一行点进去时画布已经没了」才看得到；验收 10 在 Mac、iPad 上验。
- C16：条子（效果图 3）：文件来自别的设备时才有。在线写「<项目名> 的画布 · 画面来自 <设备名>」；那台不在线写「<设备名> 不在线，这是 <时间> 的样子」（时间是最后一次取到文件的时刻，同一天 `HH:MM`，同一年 `MM-DD HH:MM`，否则 `YYYY-MM-DD HH:MM`，照 B5）；中心服务没有 `gather` 时再加一行「中心服务要升级，画布上才有卡片」。
- C17：Mac 上汇报栏把画布挤窄（宽 360，右边滑出），不盖在网页视图上面。
- C18：「刚点过」：iOS 用 `WebPreview.swift` 已有的 `Taps`（最近 1 秒内有触摸结束）；macOS 是这个网页视图所在窗口最近 1 秒内有鼠标左键抬起，或按过回车、空格；安卓是 `request.hasGesture()`，或这个网页视图最近 1 秒内有手指抬起（拖完容器发的导航是脚本在 `pointerup` 里发的，`hasGesture()` 不一定为真）。
- C19：Windows、Linux 在计划 D 之前没有入口：`PlatformCaps` 加 `canvas`（`CanvasHost.none | embedded | browser`），macOS `embedded`，iOS、安卓 `browser`，其余 `none`；入口只在不是 `none` 时出现。
- C20：画布页的栏：Mac 是「‹」（回全景）、标题 ▾、「适合窗口」、「⋯」（「分离成独立窗口」或「放回主窗口」）；iPad、手机、安卓是现有的 `DocBar`（返回、标题 ▾、「适合窗口」、「完成」）。标题是画布名（文件名去掉 `.canvas`）；只有一张画布时没有 ▾。

## Review Focus

1. 有仓库的设备在画布开着时掉线，或者手机冷启动时它就不在线：照样用存着的文件，新记录照样进来，条子写「不在线，这是几点的样子」；这时拖容器（平板）不写、退回原位、说原因。→ Task 5 `offline repo device keeps the cached canvas and updates it from records`。
2. 同一个会话在一个容器里最新的那条带了 `gone`（推导不出它的卡片），或者同一个会话的卡片分在两个容器：`live` 落在这个容器里**画出来的**最新一张上，每个容器各算各的。→ Task 4 `live goes to the newest card shown in each frame`。
3. 两秒内来了 50 个 `gather.added`（Host 批量推）：推导最多两三次，每秒最多一个改动包，最后一份和全部记录推导的一样。→ Task 5 `a burst of records is merged into one patch a second`。
4. 取文件、推导还没回来时人换了画布或关了画布：旧画布的回复不能 `set` 到新画布上，也不能在关掉以后再动页面。→ Task 5 `a reply for the canvas left behind is dropped`。
5. 中心服务换了（`store` 变了）或这次连不上：记录从 0 重拉、卡片不重复；连不上时用存着的记录，不清空画布。→ Task 2 `new store resets the project's records`、`no center keeps what was kept`。


## 执行前定的（预检，2026-12-14）

这些压过下面各任务里和它冲突的写法（全文和行号在执行目录的 preflight.md）。

- **P2** (med): `now: clock().millisecondsSinceEpoch ~/ 1000`; T5 fake asserts it is seconds
- **P4** (med): `AppCanvasLink`: `HubException(msg)` → `CanvasFail(msg)` verbatim (words already match the service's); add a T1 test with hub `error` `no_dir` → `CanvasFail('no_dir')`
- **P5** (med): `canvasCall` uses `requestRaw` (returns the map) or `AppCanvasLink` catches `ServiceException` and uses `.message` as the word; `unknown cmd`→`unsupported`; test the real `ServiceMonitor` path once (service_client_test fake socket)
- **P6** (med): `CanvasIndex` keeps a `Set<String> _watching`: `watch` once when a project first has canvases, `unwatch` when it loses them or on `stop()`
- **P8** (med): `find`: any `CanvasFail` except `offline` → try next, remember the last word; `bad_table` alone → `empty` (CanvasEmpty shows the "new" command). T5 `files`: `not_found` → re-`list` (switch to first / `empty`, C15); `too_big` → keep cache, `say` one line
- **P12** (med): T5 always calls `pane.set(shown, opts)` with the full `{theme, drag, touch}` (contract-safe; `rapp.from` unchanged so no re-fit)
- **P14** (high): Split: `raise()` = canvas window front; add `showMain()` (`showMain {id}` → `mainWindow.makeKeyAndOrderFront`) for the report; T10 report path = `state.showCanvas()` + `pane.showMain()`; plan D implements both
- **P18** (med): Add `ReaderView.kt`, `PagePanes.kt` to T8 Files: `is Decision.Act -> true` (cancel)
- **P20** (high): Close in `_showStage`/`_showOverview` only when `canvasShown && !canvasDetached` (embedded host); browser hosts close from `CanvasPage.dispose` only
- **T1** (med): Per P5. Also reset `gather` with the other flags at the top of `health()` and in its `catch` (state_link.dart:83, :111).
- **T5** (med): Per P3, P8, P11, P12.
- **T8** (med): Per P18.
- **T9** (med): Wrap in `if !SingleInstance.isConnectionManager`; teardown only removes `web` if its superview is this host view; per P14.
- **T10** (high): Test asserts `find.textContaining('跟 Host 说')` finds nothing
- **R1** (med): Allow C one test-only edit: guard's iOS case walks `gui/ios`, `gui/darwin`, `gui/macos` (source digest covers `src/`,`static/` only, no rebuild)

Low-severity rows have a proposed ruling in their row; they can be accepted as a batch.

---

### Task 1: `CanvasLink`：hub 和本机服务的画布命令，`StateLink` 认 `gather`

**Files:**
- Create: `gui/lib/canvas/canvas_link.dart`
- Modify: `gui/lib/hub_client.dart`（6 个方法）、`gui/lib/service_client.dart`（`ServiceMonitor.canvasCall`）、`gui/lib/state/state_link.dart`（`gather` 标志，和 `inputs` 一样读 `/v1/routes`）、`gui/lib/platform_caps.dart`（`canvas`，C19）
- Test: `gui/test/canvas/canvas_link_test.dart`、`gui/test/state/state_link_test.dart`（加一条）、`gui/test/platform_caps_test.dart`（加一条）

**Interfaces:**
- Consumes: 计划 A Task 14 的 hub 命令 `canvas_derive`、`canvas_diff`、`canvas_list`、`canvas_files`、`project_file`、`canvas_place`（回同名事件，去掉 `ok`；对方旧回 `unsupported: true`）；计划 A Task 13 的 IPC 同名 4 条（回 `{"ok":…}`，失败 `error` 是 `no_dir`、`bad_table`、`not_found`、`outside`、`too_big`、`not_text`、`not_frame`、`bad_canvas`、`bad_size`、`slow`、`io`）。
- Produces（`hub_client.dart`，都经 `_request`，回复是事件去掉 `event`）：
  - `Future<Map<String, dynamic>> canvasDerive({required Map<String, Object?> bundle, required List<Map<String, Object?>> records, required String scope, required int now})`
  - `Future<Map<String, dynamic>> canvasDiff(Map<String, Object?> prev, Map<String, Object?> next)`
  - `Future<Map<String, dynamic>> canvasList(String id, String project)`、`canvasFiles(String id, String project, String file, {String? digest})`、`projectFile(String id, String project, String path)`、`canvasPlace(String id, String project, String file, String node, int x, int y, int width, int height)`
- Produces（`service_client.dart`）：`Future<Map<String, dynamic>> canvasCall(Map<String, dynamic> cmd)`（`cmd` 是 IPC 的 4 条之一，经 `_remoteRequest`）
- Produces（`state_link.dart`）：`bool gather = false;`（`has('gather')`；`health()` 开头和失败时复位）
- Produces（`platform_caps.dart`）：`enum CanvasHost { none, embedded, browser }`、`final CanvasHost canvas;`（默认 `none`；`macos` `embedded`；`ios`、`android` `browser`）
- Produces（`canvas_link.dart`）：
  - `class CanvasFail implements Exception { const CanvasFail(this.word); final String word; }`：`word` 是上面的错误词，另加 `offline`（连不上、离线、hub 报 offline）、`unsupported`（对方版本旧，或本机服务回「unknown cmd」）、`no_link`（没有 hub 也没有本机服务）
  - `class CanvasRect { const CanvasRect(this.x, this.y, this.width, this.height); final int x, y, width, height; }`
  - `class ListReply { final String? canvasDir; final List<String> canvases; }`
  - `class FilesReply { final String digest; final Map<String, Object?>? bundle; bool get unchanged => bundle == null; }`
  - `abstract class CanvasLink`：`String? get localId`（有本机服务的电脑上是本机设备 id，否则 null）；`bool online(String device)`；`Future<ListReply> list(String device, String project)`；`Future<FilesReply> files(String device, String project, String file, {String? digest})`；`Future<Uint8List> projectFile(String device, String project, String path)`；`Future<String> place(String device, String project, String file, String node, CanvasRect r)`（回写完后的摘要）；`Future<({Map<String, Object?> scene, List<Map<String, Object?>> problems})> derive({required Map<String, Object?> bundle, required List<Map<String, Object?>> records, required String scope, required int now})`；`Future<Map<String, Object?>> diff(Map<String, Object?> prev, Map<String, Object?> next)`。失败一律抛 `CanvasFail`。
  - `class AppCanvasLink implements CanvasLink { AppCanvasLink({required HubClient? Function() hub, required ServiceMonitor? Function() monitor, required bool Function(String id) online}); }`：`device == localId` 的 4 条文件命令走 `monitor.canvasCall`，别的走 hub；`derive`、`diff` 总走 hub；`projectFile` 把 `data` 用 base64 解开。

- [ ] **Step 1: 写测试**（hub 的部分照 `gui/test/hub_client_test.dart` 的假传输写法；本机服务照 `gui/test/service_client_test.dart`）：
  - `hub canvas commands send plan A's shapes`：`canvasFiles('d1', 'p', 'canvas/进度.canvas', digest: 'ab')` 发出的一行等于 `{"cmd":"canvas_files","id":"d1","project":"p","file":"canvas/进度.canvas","digest":"ab", "req":…}`（`req` 照现有写法）；不带 `digest` 时没有这个键；`canvasPlace(…, 'c1', -40, 0, 960, 320)` 带全部 7 个字段；`canvasDerive` 带 `bundle`、`records`、`scope`、`now`，没有 `id`。
  - `an old device is unsupported`：hub 回 `{"event":"canvas_files","id":"d1","unsupported":true}` → `AppCanvasLink.files` 抛 `CanvasFail('unsupported')`；hub 回 `error` 事件 `offline` → `CanvasFail('offline')`。
  - `the local device goes through the service`：`localId == 'm1'`，`files('m1', …)` 只调了 `monitor.canvasCall({'cmd':'canvas_files',…})`、没碰 hub；回 `{"ok":false,"error":"no_dir"}` → `CanvasFail('no_dir')`；回 `{"ok":true,"digest":"x","unchanged":true}` → `FilesReply.unchanged`。
  - `project file comes back as bytes`：`data` 是 `base64('# 标题')` → `projectFile` 的结果 `utf8.decode` 等于 `# 标题`。
  - `state_link_test.dart` 的 `health reads gather`：`/v1/routes` 有 `{"name":"gather","kind":"builtin","v":1}` → `gather` 为真；没有这一项、或 `v` 是 2 → 假。
  - `platform_caps_test.dart` 的 `canvas host per platform`：`macos` `embedded`，`ios`、`android` `browser`，`windows`、`linux` `none`。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/canvas/canvas_link_test.dart test/state/state_link_test.dart test/platform_caps_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 同一条命令全过；`nice -n 19 ~/development/flutter/bin/flutter analyze` 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 应用一侧的画布命令和 gather 标志`。

### Task 2: `GatherRecords`：按项目从中心服务拉记录

**Files:**
- Create: `gui/lib/canvas/gather_records.dart`
- Modify: `gui/lib/ui/main_state.dart`（在建 `inputsSync` 的地方（约 10313 行）建 `gatherRecords`，同样 `addListener`、`stateSync?.addPart`；在拆 `inputsSync` 的地方一起拆）
- Test: `gui/test/canvas/gather_records_test.dart`

**Interfaces:**
- Consumes: Task 1 `StateLink.gather`；`CenterPart`（`gui/lib/state/center_part.dart`）；`StateLink.call('GET', '/gather/v1/since', query: …)`（回 `{"store","seq","more","records":[{…,"seq":n}]}`，见 `services/center/api/gather.md`）；`SyncLog`。
- Produces：
  - `class GatherRecords extends CenterPart`：`GatherRecords({required String localDir, SyncLog? log, DateTime Function() clock = DateTime.now, Duration save = const Duration(seconds: 5)})`
  - `void watch(String project)`、`void unwatch(String project)`（按次数计，最后一次 `unwatch` 才停）；`watch` 时先读盘上那份，连着中心服务就马上拉一次
  - `List<Map<String, Object?>> of(String project)`：按 `seq` 从小到大，同一个 `id` 只留最新的
  - `int? latest(String project)`：没有 `link`、没有 `gone` 的记录里最大的 `at`
  - `bool get supported`（连着的中心服务有 `gather`）、`bool get attached`
  - `Stream<String> get changed`：记录变了的项目 id
  - `items`：`SyncItem('画布的数据', …)`，状态照 `InputsSync` 的写法
  - `onPush`：`what == 'gather.added'` 时，把每个被看着的项目排进拉取（一个接一个，照 `InputsSync._queue`）

- [ ] **Step 1: 写测试**（假的 `StateLink`：记下每次 `call` 的路径和参数，按顺序回预先放好的回复；`localDir` 用临时目录）：
  - `pulls a watched project by scope until more is false`：`watch('p')` 后发了 `seq=0&limit=5000&scope=p`；回 `more: true, seq: 2` 再发 `seq=2`；回 `more: false` 停；`of('p')` 是 3 条，按 `seq`。没被看着的项目一次都不拉。
  - `same id replaces`：两次拉取里同一个 `id`，`seq` 3 和 7 → `of('p')` 只有 `seq` 7 那条，排在最后。
  - `gather.added pulls again`：`onPush({'what':'gather.added','seq':9})` → 从上次的 `seq` 接着拉，`changed` 发出 `'p'`；回的记录和原来一样时不发 `changed`。
  - `new store resets the project's records`：第二次回的 `store` 不同 → 立刻用 `seq=0` 重拉，`of('p')` 只有新服务的记录，没有重复。
  - `kept on disk and read back`：拉过以后等 5 秒（fake_async）→ `<localDir>/gather-cache/p.json` 有 `store`、`seq`、`records`；新建一个 `GatherRecords`、`watch('p')`、不 `attach` → `of('p')` 等于原来的。项目 id 里有 `/` 时文件名用 `Uri.encodeComponent`。
  - `no center keeps what was kept`：`detach(reachable: false)` 后 `of('p')` 不变；`attach` 一个 `gather == false` 的 link → 一次都不拉、`supported` 为假、`of('p')` 仍是盘上那份。
  - `latest skips links and gone`：记录 `at` 100（卡片）、200（`gone: true`）、300（带 `link` 的关系）→ `latest('p') == 100`。
- [ ] **Step 2:** `nice -n 19 ~/development/flutter/bin/flutter test test/canvas/gather_records_test.dart` 失败。
- [ ] **Step 3:** 实现；接进 `MainState`。
- [ ] **Step 4:** 测试通过；`flutter test test/state/` 照过；analyze 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 按项目从中心服务拉记录`。

### Task 3: `CanvasIndex`：找有仓库的设备、文件缓存、入口上的摘要

**Files:**
- Create: `gui/lib/canvas/canvas_index.dart`
- Modify: `gui/lib/ui/main_state.dart`（建 `canvasLink = AppCanvasLink(…)`、`canvasIndex`；回到前台、项目列表变了、`stateSync` 连上时 `canvasIndex.refresh()`；加 `bool deviceOnline(String id)`：本机 id 为真，否则 `_seenOnline.contains(id) && !_offlineSince.containsKey(id)`，即 2294 行那个闭包挪成方法；`MainState` 建好后 `canvasIndex.start()`、`dispose` 里 `stop()`）
- Test: `gui/test/canvas/canvas_index_test.dart`

**Interfaces:**
- Consumes: Task 1 `CanvasLink`、`ListReply`、`FilesReply`、`CanvasFail`；Task 2 `GatherRecords`；`Project`（`gui/lib/ui/workspace_store.dart`，`devices`）；`StateLink.call('GET', '/prefs/v1/context')`（回 `{"at","data"}`，`data` 是 `{"v":1,"projects":{"<项目>":{"repo","devices":[…]}}}`，计划 A Task 2）。
- Produces：
  - `Map<String, List<String>> contextDevicesOf(Object? data)`：只收字符串元素；形状不对给空表
  - `List<String> repoCandidates({required String project, String? localId, required Map<String, List<String>> context, required List<String> tagged})`：C6 的次序，去重
  - `class CachedBundle { final String digest; final Map<String, Object?> bundle; final int at; }`（`at`：取到的时刻，Unix 秒）
  - `class CanvasCache { String? device; String? canvasDir; List<String> canvases; Map<String, CachedBundle> files; }`，存在 `<local>/canvas-cache/<项目 id 编码>.json`
  - `enum SummaryState { loading, ready, none, noRepo, offline }`
  - `class CanvasSummary { final String project; final SummaryState state; final String? device; final List<String> canvases; final int frames; final int? latest; }`：`frames` 是排第一的画布源文件里 `rapp.role == "frame"` 的节点数
  - `String canvasName(String file)`：`canvas/进度.canvas` → `进度`
  - `class CanvasIndex extends ChangeNotifier`：`CanvasIndex({required CanvasLink link, required GatherRecords records, required String localDir, required Future<Map<String, List<String>>> Function() context, required List<Project> Function() projects, Duration every = const Duration(seconds: 60), DateTime Function() clock = DateTime.now})`；`CanvasSummary? of(String project)`；`List<CanvasSummary> get withCanvases`（`state == ready` 且 `canvases` 不空，按 `projects()` 的次序）；`Future<void> refresh([String? project])`；`Future<({String device, ListReply list})?> find(String project)`（C6）；`CanvasCache cache(String project)`、`void keep(String project, CanvasCache c)`；`void start()`（读盘、开 60 秒的定时器）、`void stop()`
  - `refresh` 对每个项目：`find` → 有就记下设备、画布列表，对排第一的画布 `files`（带缓存的摘要），`records.watch(project)`；`find` 找不到时：缓存里有设备且它不在线 → `offline`（摘要照缓存写），候选一个都没有或都回 `no_dir` → `noRepo`；列表空 → `none`。

- [ ] **Step 1: 写测试**（假的 `CanvasLink`：每台设备在线与否、`list`/`files` 回什么都能设，记下调用）：
  - `contextDevicesOf reads string ids only`：`{"projects":{"a":{"repo":"r","devices":["1",2,"3"]},"b":{"devices":"x"}}}` → `{"a":["1","3"]}`（`b` 不出现或为空表都算对，测试写成 `isEmpty`）；`null`、`[]` → 空表。
  - `candidates put this device first then context then tags without repeats`：`localId 'm'`、`context ['x','m']`、`tagged ['y','x']` → `['m','x','y']`；没有 `localId` → `['x','m','y']`。
  - `an offline device is skipped and no_dir falls through`：候选 `x`（不在线）、`y`（回 `no_dir`）、`z`（回 `unsupported`）、`w`（回列表）→ `find` 回 `w`，没问过 `x`。
  - `summary words come from the first canvas and the records`：`w` 回 `canvases ['canvas/进度.canvas','canvas/发布.canvas']`，进度的源文件有 3 个容器 → `of('p')` 是 `ready`、`frames == 3`、`latest` 等于 `records.latest('p')`。
  - `withCanvases lists only projects with canvases`：`p` 有、`q` 列表空（`none`）、`r` 没有仓库（`noRepo`）→ `withCanvases` 只有 `p`。
  - `cache survives a restart and an offline device`：刷新过一次后新建 `CanvasIndex`、`start()`、设备都不在线 → `of('p')` 是 `offline`、`canvases` 和 `frames` 照旧；`cache('p').files` 有那份 `bundle`。
  - `unchanged files keep the bundle`：第二次 `files` 回 `unchanged` → 缓存里的 `bundle` 不变、`at` 更新。
  - `refreshes every 60 s`（fake_async）：`start()` 后 59 秒没有第二次 `list`，61 秒有。
- [ ] **Step 2:** `flutter test test/canvas/canvas_index_test.dart` 失败。
- [ ] **Step 3:** 实现；接进 `MainState`（`context` 闭包：有 `stateSync` 的 link 就 GET `/prefs/v1/context`，404 或失败给空表）。
- [ ] **Step 4:** 测试通过；analyze 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 找有仓库的设备和入口的摘要`。

### Task 4: `live`：按会话状态给卡片加上会话卡片的样子

**Files:**
- Create: `gui/lib/canvas/live.dart`
- Modify: `gui/lib/ui/main_state.dart`（`CanvasLive? canvasLive(String device, String term)`）
- Test: `gui/test/canvas/live_test.dart`

**Interfaces:**
- Consumes: `TermRow`、`TermPs`（`gui/lib/hub_client.dart`）；`programPart`（`gui/lib/ui/card_lines.dart`）；`termLamp`（`gui/lib/ui/term_status.dart`）、`lampWord`（`gui/lib/ui/lamp.dart`）；`termDisplayName`（`gui/lib/term/term_id.dart`）；`MainState._termListOf`、`entryFor`、`deviceName`；Task 3 `deviceOnline`。
- Produces（`live.dart`）：
  - `class CanvasLive { const CanvasLive({required this.state, this.kind, required this.name, this.msg, required this.word, this.app, required this.device}); Map<String, Object?> toJson(); }`：`toJson` 只写有值的键（`state`、`kind`、`name`、`msg`、`word`、`app`、`device`，计划 B 约定里的 7 个）
  - `typedef LiveOf = CanvasLive? Function(String device, String term);`
  - `({String device, String term})? sessionOf(Object? session)`：按第一个 `/` 拆；不是字符串、没有 `/`、两边有空的回 null
  - `Map<String, Object?> withLive(Map<String, Object?> scene, LiveOf liveOf)`：回一份新场景（不改传进来的）。先去掉所有卡片上原有的 `rapp.live`；再对每个容器（按 `rapp.frame` 分组）里 `rapp.role == "card"`、`rapp.ref.session` 能拆开、`rapp.record` 不是空串（不是「+N」）的卡片，按会话分组，每组取 `(data.at, 节点 id)` 最大的一张，`liveOf` 不是 null 就写进 `rapp.live`
- Produces（`main_state.dart`）：`CanvasLive? canvasLive(String device, String term)`：C10；`isTermApp(term)` 为假、`deviceOnline(device)` 为假、列表里没有这一行或 `dead` → null

- [ ] **Step 1: 写测试**（`live_test.dart`；场景用小的手写 JSON：容器 `c1`、`c2`，卡片带 `rapp.frame`、`rapp.record`、`rapp.data.at`、`rapp.ref.session`）：
  - `three records of one session: only the newest is live`：`c1/r/a`（at 100）、`c1/r/b`（at 300）、`c1/r/c`（at 200），都是 `d1/term:pty:1`，`liveOf` 回 `working` → 只有 `c1/r/b` 有 `rapp.live`，`live.state == 'working'`；三张的 `x`、`y`、`width`、`height` 都没变。同 `at` 时取节点 id 大的。
  - `live goes to the newest card shown in each frame`（Review Focus 2）：同一个会话 `c1` 里 at 100、`c2` 里 at 50 → 两张都有 `live`；场景里没有 at 300 那条（推导因为 `gone` 没出它）时，`c1` 里仍是 at 100 那张有 `live`。
  - `an offline device gives no live`：`liveOf` 对 `d2` 回 null → `d2` 的卡片都没有 `live`。
  - `a session that ended drops an old live`：传进来的场景里某张卡片带着旧的 `live`，`liveOf` 回 null → 结果里没有 `live`；传进来的那份没被改。
  - `cards without a session and the +N card are left alone`：没有 `ref`、`ref.session` 是 `"abc"`、`c1/more`（`record: ""`）→ 都没有 `live`；栏、容器、文本图节点原样。
  - `live json writes only what is there`：`CanvasLive(state: 'idle', name: 'x', word: '空闲', device: 'mini')` 的 `toJson()` 恰好 4 个键。
  - `canvasLive matches the overview words`（用 `gui/test/fakes.dart` 里现成的假 hub 给 `MainState` 放一份 `termLists['d1']`）：一行 `ps.state == 'blocked'`、`kind == 'permission'` → `word == programPart(ps).text == '等确认'`、`kind == 'permission'`；`working`、`progress 40` → `word == '在干活 40%'`；这一行没有 `ps` → `state == 'idle'`、`word == lampWord(termLamp(row, now))`；`name == termDisplayName(row.shown, row.host)`（没有标签、没打开时）；`device == state.deviceName('d1')`；行 `dead` → null；设备掉线（`_offlineSince` 有它）→ null；不是终端的 `app`（`desktop:`）→ null；本机（`monitor.status.id`）的终端从 `monitor.localTerms` 取。
- [ ] **Step 2:** `flutter test test/canvas/live_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；analyze 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 正在工作的卡片取会话的状态`。

### Task 5: `CanvasController`：一张开着的画布

**Files:**
- Create: `gui/lib/canvas/canvas_controller.dart`
- Test: `gui/test/canvas/canvas_controller_test.dart`、`gui/test/canvas/fake_canvas.dart`（假的 `CanvasLink` 和 `CanvasPane`：`derive` 把记录变成每条一张卡片 `c1/r/<id>`，带 `rapp.data.at`、`rapp.ref`、`rapp.record`，`rapp.from` 是 `bundle.source.path`；`diff` 按整节点比，回 `{"upsert":{"nodes":[…],"edges":[]},"remove":{"nodes":[…],"edges":[]}}`；记下每次调用和时刻）

**Interfaces:**
- Consumes: Task 1–4；Task 6 的 `CanvasPane`、`CanvasOpts`、`CanvasEvent`、`CanvasDo`（这个任务的测试只用假 pane；Task 6 先做也行，接口照 Task 6）。
- Produces：
  - `enum CanvasStatus { finding, noRepo, offline, empty, ready }`（`offline`：有仓库的设备不在线，也没有缓存；`empty`：仓库里没有画布目录或没有画布）
  - `sealed class CanvasOpen`：`OpenTerminal(String device, String term, String name)`、`OpenReport(CanvasReport report)`、`OpenFile(String path)`（JSON Canvas 的 `file` 节点，路径相对仓库根）、`OpenLink(String url)`
  - `class CanvasReport { final String node; final Map<String, Object?>? record; final Map<String, Object?> card; }`（`record` 按卡片的 `rapp.record` 在 `GatherRecords.of(project)` 里找，找不到是 null）
  - `class CanvasController extends ChangeNotifier`：
    `CanvasController({required String project, required String projectName, String? file, required CanvasLink link, required GatherRecords records, required CanvasIndex index, required LiveOf liveOf, required Listenable sessions, required CanvasPane pane, required bool drag, required bool touch, required Map<String, String> Function() theme, required String Function(String id) deviceName, required void Function(String words) say, DateTime Function() clock = DateTime.now, Duration merge = const Duration(seconds: 1), Duration pollLocal = const Duration(seconds: 1), Duration pollRemote = const Duration(seconds: 3)})`
  - `void Function(CanvasOpen)? onOpen;`：画布页在 `initState` 里设上、`dispose` 里清掉（导航要 `BuildContext`）
  - 读：`CanvasStatus get status`、`String? get file`、`List<String> get canvases`、`String? get canvasDir`、`String? get device`、`bool get local`、`bool get stale`（文件来自缓存、有仓库的设备不在线）、`int? get fetchedAt`、`String? get strip`（C16 的字，没有是 null）、`Map<String, Object?>? get shown`（页面现在的样子，带 `live`）
  - 写：`Future<void> open()`、`Future<void> switchTo(String file)`、`Future<void> theme()`（主题变了，`pane.theme`）、`Future<String?> place(String node, CanvasRect r)`（成功 null，失败回给人看的一句并已 `set` 回原样）、`Future<ViewFile> fetchFile(String path, {required String dataRoot})`（C13）、`void dispose()`
  - 节奏（C8、C9）：
    - `open`：`records.watch(project)`；缓存里有这个项目的文件就先推导、等 `ready` 后 `set`；`index.find` → `list`（`canvasDir == null` 或 `canvases` 空 → `empty`；`file` 不在列表里换成排第一的）→ `files`（带缓存的摘要）→ 有新的就存进 `index.keep`、标「有变化」；找不到设备：有缓存就 `stale = true` 照样画，没有缓存按 `index` 的结果给 `noRepo` 或 `offline`。
    - 轮询：`local` 每 `pollLocal`、否则每 `pollRemote` 一次 `files(digest:)`；`CanvasFail('offline')` → `stale = true`、通知界面、下一轮先重新 `find`。
    - 「有变化」（文件、`records.changed` 里有这个项目、`sessions` 通知后 `withLive` 的 `live` 和上次不同）：空闲时马上处理，否则这一秒结束时处理一次。处理：文件或记录变了才 `derive`（`now` 取 `clock`），然后 `withLive`，`diff(shown, next)`，补丁不空才 `pane.patch`，`shown = next`。
    - `ready` 事件：`pane.set(shown, opts)`（`opts` 是 `{theme, drag, touch}`），之后才发补丁；`ready` 之前的变化只更新 `shown`。
    - `CanvasDoUrl` 事件：`CanvasDo.parse`；`open` → 在 `shown` 里找节点：有 `rapp.live` 且 `ref.session` 拆得开 → `OpenTerminal(device, term, live.name)`；`rapp.role == "card"` 且 `rapp.record` 不是空串 → `OpenReport`；`type == "file"` → `OpenFile(node.file)`；`type == "link"` → `OpenLink(node.url)`；别的（「+N」、找不到）什么都不做。`place` → `drag` 为假时不理；否则 `place(…)`，失败的那句交给 `say`。
    - `place`：`device` 为 null 或 `stale` → 不发、`pane.set(shown)`、回「没放成：<设备名> 不在线」；`link.place` 失败 → `pane.set(shown)`，`offline` 回「没放成：<设备名> 不在线」，`unsupported` 回「没放成：<设备名> 上的 rApp 版本旧」，别的回「没放成：画布文件没改成」；成功 → 马上 `files` 一次（不等轮询）。
    - `switchTo`、`dispose` 各加一代；回来的结果不是这一代的丢掉；`dispose` 后停掉定时器、`records.unwatch`、不再碰 `pane`。

- [ ] **Step 1: 写测试**（fake_async；`liveOf` 和 `sessions` 用一个可改的表和一个 `ChangeNotifier`）：
  - `opens from the cache at once then from the repo device`：缓存里有 `bundle` A，设备回 `bundle` B → `ready` 后第一次 `set` 的场景来自 A，随后来了一个补丁（B 和 A 推导的差）；没有缓存时第一次 `set` 来自 B。
  - `a new record shows within 3 s and moves nothing else`：开着时 `records` 多一条、发 `changed` → 3 秒内 `pane.patch` 被调用一次，`upsert.nodes` 的 id 只有 `c1/r/<新 id>`、`remove` 空。
  - `a burst of records is merged into one patch a second`（Review Focus 3）：2 秒内每 40 毫秒加一条（50 条）→ `derive` 调用不超过 3 次，任意 1 秒的时间窗里 `patch` 不超过 1 次；最后 `shown` 的卡片 id 集合等于 50 条全部。
  - `a state change patches only that card's live`：两张卡片各属一个开着的会话，只把一个的状态从 `working` 改成 `blocked` 再通知 → 3 秒内一个补丁，`upsert.nodes` 只有那一张、它的 `live.state == 'blocked'`、`x`、`y` 不变；`derive` 没有再被调用。
  - `a session that ends loses its live within 3 s`：`liveOf` 对它改回 null 再通知 → 补丁里这张卡片没有 `rapp.live`。
  - `three records of one session show one live card`：一个会话 3 条记录 → `shown` 里只有 at 最大的一张有 `live`。
  - `offline repo device keeps the cached canvas and updates it from records`（Review Focus 1）：缓存有、设备不在线 → `status == ready`、`stale` 为真、`strip == '<设备名> 不在线，这是 09:30 的样子'`（`clock` 和缓存 `at` 同一天）；加一条记录 → 3 秒内有补丁；`place` → 回「没放成：<设备名> 不在线」、`link.place` 没被调用、`pane.set` 又被调用一次。
  - `place writes to the repo device and a failure sets the scene again`：`link.place` 收到 `('d1','p','canvas/进度.canvas','c1',CanvasRect(0,0,1200,300))`、成功后不到 1 秒就 `files` 一次；`link.place` 抛 `CanvasFail('io')` → `pane.set` 用的还是原来的 `shown`、`say('没放成：画布文件没改成')`；`drag: false` 时 `rapp-do:place` 不调用 `link.place`。
  - `open routes each kind of node`：带 `live` 的卡片 → `OpenTerminal('d1','term:pty:1', live 的 name)`；没 `live` 的卡片 → `OpenReport`，`record` 是 `GatherRecords` 里那条；`type: file` 的节点 → `OpenFile('docs/a.md')`；`type: link` → `OpenLink('https://x')`；`c1/more`、不存在的 id → `onOpen` 没被调用。
  - `a reply for the canvas left behind is dropped`（Review Focus 4）：`files` 挂着不回时 `switchTo('canvas/发布.canvas')`，然后让旧的那次回来 → `pane.set` 只用过新画布的场景（`rapp.from` 是新文件）；`dispose` 后让挂着的 `derive` 回来 → `pane` 没再被调用。
  - `no canvas dir is the empty state; no repo device is noRepo`：`list` 回 `canvasDir: null` → `status == empty`；所有候选都回 `no_dir`、没有缓存 → `noRepo`；唯一的候选不在线、没有缓存 → `offline`。
  - `polls local every second and remote every 3 s while open`：本机仓库 10 秒内 `files` 约 10 次（9–11）；别的设备 10 秒内 3–4 次；`dispose` 后 10 秒 0 次。
  - `ready again sets the whole scene again`：第二个 `CanvasReady`（页面重载）→ 再 `set` 一次当前的 `shown`。
  - `strip words`：本机仓库 → `strip == null`；别的设备在线 → `'rapp 的画布 · 画面来自 mini-mac'`；`records.supported` 为假 → 末尾多一行 `'\n中心服务要升级，画布上才有卡片'`。
- [ ] **Step 2:** `flutter test test/canvas/canvas_controller_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；analyze 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 开着的画布：取文件、推导、加 live、合并改动`。

### Task 6: `CanvasPane`：Dart 一侧的外壳接口和通道

**Files:**
- Create: `gui/lib/canvas/canvas_pane.dart`
- Test: `gui/test/canvas/canvas_pane_test.dart`

**Interfaces:**
- Produces：
  - `class CanvasOpts { const CanvasOpts({required this.theme, required this.drag, required this.touch}); Map<String, Object?> toJson(); }`
  - `sealed class CanvasEvent`：`CanvasReady()`、`CanvasDoUrl(String url)`、`CanvasFailed()`、`CanvasDetached(bool detached)`、`CanvasWindowClosed()`
  - `abstract class CanvasPane`：`Widget view()`、`Stream<CanvasEvent> get events`、`Future<void> set(Map<String, Object?> scene, CanvasOpts opts)`、`patch(Map<String, Object?> p)`、`theme(Map<String, String> t)`、`fit()`、`select(String? node)`、`bool get canDetach`、`detach(String title)`、`attach()`、`raise()`、`Future<void> close()`
  - 原生的 `what` 对应：`ready` → `CanvasReady`，`do` → `CanvasDoUrl(url)`，`failed` → `CanvasFailed`，`detached` → `CanvasDetached(true)`，`attached` → `CanvasDetached(false)`，`closed` → `CanvasWindowClosed`
  - `CanvasPane Function() newCanvasPane = ChannelCanvasPane.new;`（测试和计划 D 换掉它）
  - `class ChannelCanvasPane implements CanvasPane`：`id` 是 `canvas-<递增数>`；通道 `MethodChannel('rapp/canvas')`，方法和参数：`set {id, scene: <JSON 字符串>, opts: <JSON 字符串>}`、`patch {id, patch: <JSON>}`、`theme {id, theme: <JSON>}`、`fit {id}`、`select {id, node?}`、`detach {id, title}`、`attach {id}`、`raise {id}`、`close {id}`；原生回 Dart 只有一个方法 `event {id, what: ready|do|failed|detached|attached|closed, url?}`，按 `id` 分给对应的 pane。`view()`：iOS `UiKitView`、安卓 `AndroidView`（都照 `platformPane` 的手势写法）、macOS `AppKitView`，`viewType: 'rapp/canvas'`，`creationParams: {'id': id}`。`canDetach` 只在 macOS 为真。
  - `sealed class CanvasDo`：`CanvasDoOpen(String node)`、`CanvasDoPlace(String node, CanvasRect r)`；`static CanvasDo? parse(String url)`：`Uri.parse`；`scheme == 'rapp-do'`，`path` 是 `open` 或 `place`；`node` 必须有且不空；`place` 的 4 个数都要是十进制整数（`int.tryParse`，带小数点、空的都不算），否则 null
  - `Map<String, String> canvasTheme(RappTokens t)`：`pageTheme(t)` 的 7 个键，加 `on`（`t.on`）、`panel`（`t.panel.first`）、`ok`（`t.ok`）、`attention`（`t.attention`）、`danger`（`t.danger`）、`tint`（`t.tint`，写成 `rgba(r,g,b,a)`，`a` 保留两位小数）

- [ ] **Step 1: 写测试**：
  - `parse survives every reserved character`：节点 `c2/k/item:a b&c#d+e%f?中`，用 `Uri.encodeComponent`（和页面的 `encodeURIComponent` 结果相同）拼成 `rapp-do:open?node=…` → `CanvasDoOpen` 的 `node` 原样；`rapp-do:place?node=c1&x=-40&y=0&width=960&height=320` → `CanvasRect(-40, 0, 960, 320)`。
  - `bad urls are nothing`：`rapp-do:run?node=a`、`rapp-do:open`、`rapp-do:open?node=`、`rapp-do:place?node=c1&x=1&y=2&width=3.5&height=4`、少 `height` 的、`https://x/open?node=a` → 都是 null。
  - `theme has the 13 keys`：`canvasTheme(某个主题)` 的键集合恰好是 `bg text muted line raise link warn on panel ok attention danger tint`；`tint` 匹配 `^rgba\(\d+,\d+,\d+,(0|1|0\.\d{1,2})\)$`，其余匹配 `^#[0-9a-f]{6}$`。
  - `the channel pane sends json strings and hears its own events`（`TestDefaultBinaryMessengerBinding` 拦 `rapp/canvas`）：`set(scene, opts)` 发出 `set`，参数 `scene` 是字符串且 `jsonDecode` 等于 `scene`；两个 pane 各自只收到 `id` 是自己的 `event`；`{what: 'do', url: 'rapp-do:open?node=a'}` → `CanvasDoUrl('rapp-do:open?node=a')`。
- [ ] **Step 2:** `flutter test test/canvas/canvas_pane_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；analyze 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 画布外壳的 Dart 接口和通道`。

### Task 7: iOS 外壳：共用的 `CanvasWeb.swift`、`CanvasPlugin`、`WebPreview.decide` 的 `canvas`

**Files:**
- Create: `gui/darwin/CanvasWeb.swift`（只 `import Foundation`、`import WebKit`）、`gui/ios/Runner/CanvasPlugin.swift`
- Modify: `gui/ios/Runner/WebPreview.swift`（`Kind` 加 `canvas`、`Decision` 加 `act(URL)`、`decide` 加一支）、`gui/ios/Runner/IosPlugin.swift`（注册 `CanvasPlugin`，和 `rapp/reader` 同一处）、`gui/ios/Runner.xcodeproj/project.pbxproj`（两个文件进 Runner 的 Sources：照 `WebPreview.swift` 那几处加 `PBXBuildFile`、`PBXFileReference`、组里的一项和 Sources 里的一项；`CanvasWeb.swift` 的 `path` 是 `../darwin/CanvasWeb.swift`、`sourceTree = SOURCE_ROOT`，放进一个新组 `darwin`；对象 id 用 24 位十六进制、不和已有的重）
- Test: `gui/ios/RunnerTests/RunnerTests.swift`

**Interfaces:**
- Produces（`gui/darwin/CanvasWeb.swift`）：
  - `enum CanvasNav: Equatable { case allow, cancel, act(URL) }`
  - `enum CanvasDecide { static func action(_ url: URL) -> String?; static func decide(_ url: URL, mainFrame: Bool, tapped: Bool) -> CanvasNav }`：`action`：`scheme` 小写是 `rapp-do` 时，`absoluteString` 去掉 `rapp-do:` 到第一个 `?` 之前的那段是 `open` 或 `place` 就回它，否则 nil。`decide`：不是主框架 → `cancel`；`CanvasPages.isPage(url)` → `allow`；`action` 不是 nil 且 `tapped` → `act(url)`；其余 `cancel`（http、https 也 `cancel`：画布页没有往外的链接，B1）
  - `final class CanvasPages: NSObject, WKURLSchemeHandler`：`static let scheme = "rapp-app"`、`static let page = URL(string: "rapp-app://canvas/index.html")!`、`init(root: URL?)`、`static func isPage(_ url: URL) -> Bool`（host `canvas`、path `/index.html`、没有 query）、`static func file(_ url: URL, in root: URL) -> URL?`（host 不是 `canvas`、路径段有 `..` 或 `.`、`resolvingSymlinksInPath` 后不在 `root` 下面都回 nil）；`Content-Type` 按扩展名：`html` `text/html; charset=utf-8`、`js` `text/javascript; charset=utf-8`、`css` `text/css; charset=utf-8`，别的 `application/octet-stream`
  - `final class CanvasWeb: NSObject, WKNavigationDelegate`：`init(id: String, root: URL?, tapped: @escaping () -> Bool, tell: @escaping ([String: Any]) -> Void)`；`let web: WKWebView`（`websiteDataStore = .nonPersistent()`、装 `CanvasPages`、编一份挡网络的 `WKContentRuleList`（和 `WebPreview.offline` 同一段 JSON，名字 `rapp-canvas-offline`）、加载 `CanvasPages.page`）；`func call(_ method: String, _ args: [String: Any])`：`set` → `callAsyncJavaScript("rapp.set(JSON.parse(s), JSON.parse(o))", arguments: ["s": scene, "o": opts])`，`patch` → `rapp.patch(JSON.parse(p))`，`theme` → `rapp.theme(JSON.parse(t))`，`fit` → `rapp.fit()`，`select` → `rapp.select(n)`（`n` 是字符串或 `NSNull`）；页面没加载完时这些调用丢掉（C5）；`didFinish` → `tell(["what": "ready"])`；导航按 `CanvasDecide.decide(url, mainFrame:, tapped: tapped())`：`act` → `tell(["what": "do", "url": url.absoluteString])` 后取消；网页进程崩了先 `reload` 一次，再崩 `tell(["what": "failed"])`
- Produces（`gui/ios/Runner/CanvasPlugin.swift`）：`final class CanvasPlugin: NSObject, FlutterPlatformViewFactory`，`static func register(with registrar: FlutterPluginRegistrar)`：注册视图 `rapp/canvas` 和通道 `rapp/canvas`；`[String: CanvasWeb]` 按 `id` 存；视图是一个 `UIView`，里面放 `web`，加一个 `Taps`（`WebPreview.swift` 里的），`tapped = { taps.justNow || UIAccessibility.isVoiceOverRunning }`（同 `ReaderPane`）；`close` 时去掉；`detach`、`attach`、`raise` 回 `FlutterMethodNotImplemented`。根目录：`FlutterDartProject.lookupKey(forAsset: "assets/pages/canvas/index.html")` 在 `Bundle.main` 里的那个文件的目录。
- Produces（`WebPreview.swift`）：`case canvas`；`decide(_, kind: .canvas, mainFrame:, tapped:, dir:)` 回 `CanvasDecide.decide` 对应的 `.allow`、`.cancel`、`.act(url)`；`.reader`、`.copy`、`.web` 三支一个字不改。

- [ ] **Step 1: 写测试**（`RunnerTests.swift`，照文件里已有的 `decide` 帮手写）：
  - `testCanvasTakesOnlyOpenAndPlaceRightAfterATap`：`kind: .canvas`、`tapped: true`：`rapp-do:open?node=c2%2Fk%2Fitem%3A1` → `.act(那个 URL)`；`rapp-do:place?node=c1&x=0&y=0&width=960&height=320` → `.act`；同样两个 `tapped: false` → `.cancel`；`rapp-do:run`、`rapp-do:openx?node=a`、`rapp-do:` → `.cancel`；`https://example.com` → `.cancel`；`rapp-app://canvas/index.html` → `.allow`；`rapp-app://canvas/index.html?x=1`、`rapp-app://reader/index.html`、`file:///etc/hosts` → `.cancel`；`rapp-do:open?node=a` 在子框架（`mainFrame: false`）→ `.cancel`。
  - `testOtherPagesStillRefuseCanvasActions`：`rapp-do:open?node=a`、`rapp-do:place?node=a&x=0&y=0&width=200&height=120` 在 `.reader`、`.copy`、`.web` 下 `tapped: true` 都是 `.cancel`（原有的 `rapp-do` 用例照过）。
  - `testCanvasPagesServeOnlyTheCanvasFolder`：临时目录 `root` 里放 `index.html`、`canvas.js`，外面放 `secret`，`root` 里一个指向 `../secret` 的符号链接 `out` → `file(rapp-app://canvas/canvas.js)` 是那个文件；`rapp-app://reader/canvas.js`、`rapp-app://canvas/../secret`、`rapp-app://canvas/out`、`rapp-app://canvas/none.js` 都是 nil。
  - `testCanvasPageLoadsAndTakesASet`：用打进 App 的页面（`CanvasPlugin` 的根目录）建 `CanvasWeb`，等 `ready`（最多 10 秒），`call("set", ["scene": <schema 目录 examples/progress.scene.canvas 的原文，测试里内联一份最小的两节点场景也可以>, "opts": "{}"])`，再跑 `return document.querySelectorAll('[data-node]').length` 大于 0（照文件 773 行附近 `js(…)` 的写法）。
- [ ] **Step 2:** 先给模拟器编 hub 和配置：`cd rust && nice -n 19 ~/.cargo/bin/cargo build --release -p rapp-hub-ffi --target aarch64-apple-ios-sim --features speech-xasr`；`cd gui && nice -n 19 ~/development/flutter/bin/flutter build ios --simulator --debug --config-only`；再 `nice -n 19 xcodebuild test -workspace gui/ios/Runner.xcworkspace -scheme Runner -destination 'platform=iOS Simulator,name=<xcrun simctl list 里有的 iPhone>' -only-testing:RunnerTests -derivedDataPath <scratchpad>/dd`：新测试编不过或失败。
- [ ] **Step 3:** 实现；改 pbxproj。
- [ ] **Step 4:** 同一条 `xcodebuild test` → `** TEST SUCCEEDED **`，原有的 RunnerTests 全过。
- [ ] **Step 5:** 提交 `feat(ios): 画布页的外壳`。

### Task 8: 安卓外壳：`CanvasView.kt`、`decide` 的 `CANVAS`

**Files:**
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/CanvasView.kt`
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/WebPreview.kt`（`PageKind.CANVAS`、`Decision.Act`、`CANVAS_DIR`、`CANVAS_URL`、`canvasAction`、`decide` 加一支）、`gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`（`registerViewFactory("rapp/canvas", …)`、通道 `rapp/canvas`，和 `rapp/reader` 同一处）
- Test: `gui/android/app/src/test/kotlin/com/rapphub/rapp/WebPreviewTest.kt`

**Interfaces:**
- Produces（`WebPreview.kt`）：
  - `const val CANVAS_DIR = "/android_asset/flutter_assets/assets/pages/canvas/"`、`const val CANVAS_URL = "file://" + CANVAS_DIR + "index.html"`
  - `data class Act(val url: String) : Decision`（照 `Decision` 现有的写法）
  - `internal fun canvasAction(url: String): String?`：小写的 `rapp-do:` 开头，到第一个 `?` 之前是 `open` 或 `place` 就回它，否则 null（`Uri.getQueryParameter` 对 `rapp-do:open?…` 这种不透明的地址会抛，所以外壳不解析参数，参数由 Dart 解）
  - `decide(PageKind.CANVAS, …)`：`!mainFrame` → `Cancel`；`scheme == "file" && path == CANVAS_DIR + "index.html"` → `Allow`；`scheme == "rapp-do" && gesture && canvasAction(url) != null` → `Act(url)`；其余 `Cancel`。`COPY`、`READER`、`WEB` 一个字不改。
- Produces（`CanvasView.kt`）：`class CanvasPane(context: Context, val id: String, private val tell: (Map<String, Any?>) -> Unit) : PlatformView`：设置照 `ReaderView.kt:68-88`（`blockNetworkLoads = true`、不开 DOM 存储、不许 file URL 互访）；加载 `CANVAS_URL`；`onPageFinished` 的 URL 以 `CANVAS_URL` 开头才 `tell(mapOf("what" to "ready"))`；`fun call(method: String, args: Map<String, Any?>)` 照 iOS 的 5 个方法拼脚本，字符串都过 `jsString`（`WebPreview.kt:107`），页面没好时丢掉；`shouldOverrideUrlLoading` → `decide(PageKind.CANVAS, …, gesture = request.hasGesture() || SystemClock.uptimeMillis() - lastUp < 1000)`，`lastUp` 由 `setOnTouchListener`（`ACTION_UP` 时记下，回 `false`）更新；`Act` → `tell(mapOf("what" to "do", "url" to url))`；渲染进程没了（`onRenderProcessGone`）先重建一次，再没了 `tell("failed")`。`class CanvasFactory` 照 `ReaderFactory`。

- [ ] **Step 1: 写测试**（`WebPreviewTest.kt`，照文件里 `reader(…)` 帮手加一个 `canvas(url, scheme, path, mainFrame = true, gesture = true)`）：
  - `canvasTakesOnlyOpenAndPlaceAfterAGesture`：`rapp-do:open?node=c2%2Fk%2Fitem%3A1` → `Act(url)`；`rapp-do:place?node=c1&x=0&y=0&width=960&height=320` → `Act`；同样两个 `gesture = false` → `Cancel`；`rapp-do:run`、`rapp-do:openx?node=a`、`rapp-do:` → `Cancel`；`https://example.com` → `Cancel`；`CANVAS_URL` → `Allow`；`file:///android_asset/flutter_assets/assets/pages/reader/index.html`、`file:///etc/hosts` → `Cancel`；子框架的 `rapp-do:open?node=a` → `Cancel`。
  - `otherPagesStillRefuseCanvasActions`：`rapp-do:open?node=a` 在 `READER`、`COPY`、`WEB` 下 `gesture = true` 都是 `Cancel`。
  - `canvasActionReadsTheWord`：`rapp-do:open?node=a` → `"open"`；`rapp-do:place?node=a&x=1` → `"place"`；`rapp-do:open` → `"open"`；`rapp-do:openx`、`rapp-do:`、`https://open?x` → null。
- [ ] **Step 2:** `cd gui/android && nice -n 19 ./gradlew :app:testDebugUnitTest` 失败（没有 `gradlew` 就先跑一次 `nice -n 19 scripts/build-android.sh debug` 生成）。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `./gradlew :app:testDebugUnitTest` 全过；`nice -n 19 scripts/build-android.sh debug` 出包（CLAUDE.md：改了 `gui/android/` 合并前要跑）。
- [ ] **Step 5:** 提交 `feat(android): 画布页的外壳`。

### Task 9: macOS 外壳：嵌在主窗口里，能分离、能放回

**Files:**
- Create: `gui/macos/Runner/CanvasPlugin.swift`
- Modify: `gui/macos/Runner/MainFlutterWindow.swift`（`CanvasPlugin.register(with: flutterViewController.registrar(forPlugin: "RappCanvas"), window: self)`，放在 `ComposerPlugin.register` 旁边，只在 `!SingleInstance.isConnectionManager` 时）、`gui/macos/Runner.xcodeproj/project.pbxproj`（`CanvasPlugin.swift` 和 `../darwin/CanvasWeb.swift` 进 Runner 的 Sources，照 `ComposerPlugin.swift` 那几处，写法同 Task 7）
- Test: 无单元测试（判断逻辑在 Task 7 的 `CanvasDecide` 里，iOS 的 RunnerTests 测过）；Step 2 的编译、Task 11 Step 5 的冒烟和 Task 12 的设备检查是证据

**Interfaces:**
- Consumes: Task 7 `CanvasWeb`、`CanvasDecide`、`CanvasPages`；Task 6 的通道协议。
- Produces（`CanvasPlugin.swift`）：
  - `final class CanvasPlugin: NSObject, FlutterPlatformViewFactory`，`static func register(with registrar: FlutterPluginRegistrar, window: NSWindow)`：视图 `rapp/canvas`、通道 `rapp/canvas`；`[String: CanvasWeb]` 按 `id` 存，**网页视图的寿命跟 `id` 走，不跟视图走**：`create` 回一个 `CanvasHostView: NSView`，把 `webs[id]`（没有就新建）的 `web` 放进去、铺满；这个视图被 Flutter 拆掉时只把 `web` 拿出来，不关它；`close {id}` 才真的去掉（还在独立窗口里的连窗口一起关）
  - 根目录：`Bundle.main.privateFrameworksURL` 下 `App.framework/Resources/flutter_assets/assets/pages/canvas`（Step 4 用 `ls` 核对打出来的 App 里有这个目录）
  - 「刚点过」（C18）：`NSEvent.addLocalMonitorForEvents(matching: [.leftMouseUp, .keyDown])`：事件的 `window` 是这个 `web` 所在的窗口、鼠标抬起时位置在 `web` 里面、按键是回车（36、76）或空格（49）时记下时刻；`tapped = { now - last < 1 }`；事件原样放过
  - `detach {id, title}`：建 `CanvasWindow`（`NSWindow`，`[.titled, .closable, .miniaturizable, .resizable]`，`isReleasedWhenClosed = false`、`isRestorable = false`、`tabbingMode = .disallowed`，标题是 `title`，内容大小等于 `web` 现在的大小，放在主窗口右边、屏幕放不下就和主窗口错开 40 点），把 `web` 挪进去、`makeKeyAndOrderFront`，`tell(["what": "detached"])`
  - `attach {id}`：把 `web` 从窗口里拿出来、关窗口，`tell(["what": "attached"])`；Dart 随后重建 `AppKitView`，`create` 把同一个 `web` 放回去
  - `raise {id}`：独立窗口在就 `makeKeyAndOrderFront`，不在就把主窗口提到前面（在独立窗口里点了历史的卡片时，Dart 用它把主窗口提上来，C2）
  - `CanvasWindow` 的关闭按钮：`windowShouldClose` 回 `false`，`tell(["what": "closed"])`，由 Dart 关画布再 `close {id}`（C2）

- [ ] **Step 1:** 实现 `CanvasPlugin.swift`、注册、改 pbxproj。
- [ ] **Step 2:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter build macos --debug` 编过；`ls build/macos/Build/Products/Debug/*.app/Contents/Frameworks/App.framework/Resources/flutter_assets/assets/pages/canvas/index.html` 有。
- [ ] **Step 3:** `flutter build ios --simulator --debug --config-only` 照过（两个工程都引用 `gui/darwin/`，确认 pbxproj 没弄坏）。真机上的冒烟在 Task 11 Step 5（那时才有入口）。
- [ ] **Step 4:** 提交 `feat(macos): 画布页的外壳，能分离成独立窗口`。

### Task 10: 画布页、汇报、空页（Flutter）

**Files:**
- Create: `gui/lib/canvas/canvas_page.dart`（`CanvasPage`）、`gui/lib/canvas/canvas_report.dart`（汇报栏和底部升起的汇报、词表）、`gui/lib/canvas/canvas_empty.dart`（空页）
- Modify: `gui/lib/view/doc_actions.dart`（`DocBar` 加 `final Widget? titleChild;`，给了就用它代替标题的 `Text`；`DocAction` 加 `fit`：图标 `Icons.fit_screen_outlined`、字「适合窗口」、键 `doc-fit`）
- Test: `gui/test/canvas/canvas_report_test.dart`、`gui/test/canvas/canvas_page_test.dart`、`gui/test/view/doc_actions_test.dart`（加一条）

**Interfaces:**
- Consumes: Task 5 `CanvasController`（`status`、`strip`、`canvases`、`file`、`switchTo`、`fetchFile`、`CanvasOpen`、`CanvasReport`）；Task 6 `CanvasPane.view`、`fit`、`select`、`detach`、`attach`、`raise`；`openView`（`gui/lib/view/reader.dart`）、`openLink`（`gui/lib/view/web_page.dart`）、`closeBrowser`（`gui/lib/view/browser.dart`）、`DocBar`。
- Produces：
  - `typedef EnterTerm = void Function(BuildContext context, String device, String term, String name);`
  - `class CanvasPage extends StatefulWidget { const CanvasPage({super.key, required this.state, required this.controller, required this.host, required this.onEnter, this.onBack}); }`：`host` 是 `CanvasHost.embedded`（Mac，C20 的栏）或 `browser`（`DocBar`，`onDone: () => closeBrowser(context)`）。从上到下：栏、条子（`controller.strip` 不是 null 时一行，`key: canvas-strip`）、主体：`status` 是 `ready` 时 `pane.view()`（分离着时是占位，C2，`key: canvas-away`，字「画布在独立窗口里」，按钮「切到窗口」`canvas-raise`、「放回主窗口」`canvas-attach`），否则 `CanvasEmpty`；Mac 上右边是汇报栏（C17）。`onOpen`：`OpenTerminal` → `onEnter`；`OpenReport` → Mac 开汇报栏（分离着时先 `pane.raise()`）、别处 `showModalBottomSheet`，都先 `pane.select(node)`，关的时候 `select(null)`；`OpenFile` → `fetchFile` 后 `openView`，失败按下面的词说；`OpenLink` → `openLink(context, url)`。主题变了（`didChangeDependencies` 里 `RappTokens` 不同）调 `controller.theme()`。收到 `CanvasFailed`：主体换成一行「画布页出错了，关掉再开一次」。
  - 栏：标题是 `canvasName(controller.file)`，`canvases.length > 1` 时后面一个「▾」（`key: canvas-switch`），点开列出每张画布的名字（`key: canvas-pick-<文件>`），选了 `switchTo`；「适合窗口」→ `pane.fit()`；Mac 的「⋯」（`key: canvas-more`）里一项：没分离写「分离成独立窗口」（`key: canvas-detach`），分离着写「放回主窗口」（同一个键）。
  - `String kindWord(String kind)`、`String stateWord(String state)`（C12、U20）：

    | 词 | 中文 | 词 | 中文 | 词 | 中文 |
    | --- | --- | --- | --- | --- | --- |
    | `delivery` | 交付 | `milestone` | 里程碑 | `item` | 工作项 |
    | `gate` | 验收 | `defect` | 缺陷 | `testrun` | 测试 |
    | `alert` | 告警 | `deploy` | 部署 | `action` | 处置 |
    | `message` | 消息 | `recovery` | 恢复 | `risk` | 风险 |
    | `metric` | 指标 | `slo` | SLO | | |
    | `done` | 完成 | `blocked` | 卡住了 | `planned` | 计划中 |
    | `hit` | 达成 | `missed` | 没赶上 | `todo` | 待办 |
    | `doing` | 进行中 | `review` | 评审 | `pass` | 通过 |
    | `fail` | 没通过 | `waived` | 豁免 | `open` | 未解决 |
    | `fixed` | 已修复 | `closed` | 已关闭 | `passed` | 通过 |
    | `failed` | 没通过 | `mitigating` | 处理中 | `ok` | 正常 |
    | `warn` | 要留意 | `breach` | 超标 | | |

    （前 14 个是种类词，给 `kindWord`；其余是状态词，给 `stateWord`；不在表里的原样回）
  - `class CanvasReportView extends StatelessWidget`（汇报的内容，Mac 栏和手机底部共用）：从上到下：「这件事的汇报」和 ✕（`canvas-report-close`）；标题；一行小框：状态（`stateWord`，颜色按卡片的 `rapp.style.tone`）、种类（`kindWord`）、个人层的写「个人」；`text`（没有就不写）；表：「时间」（`at`，有 `until` 写「<at> 到 <until>」，格式同 C16）、「谁做的」（C12）、「会话」（C11，没有 `ref.session` 不写这一行）、「提交」（前 8 位和「复制」`canvas-copy-commit`，复制整个，之后说「已复制」）；链接：「文件」<路径>「在阅读页打开 ›」或 Mac 上「打开 ›」（`canvas-open-file`）、「网址」<地址>「在浏览器打开 ›」（`canvas-open-url`）。**没有进终端的按钮**。记录找不到时（`record == null`）只写卡片的标题和时间。
  - 取文件失败的话（交给 `state.say`）：`offline`「<设备名> 不在线，取不到这个文件」；`not_found`「仓库里没有这个文件」；`outside`「这个文件不在项目里，不能取」；`too_big`「文件太大，超过 768 KB」；`unsupported`「<设备名> 上的 rApp 版本旧，取不到文件」；别的「没取到这个文件」。
  - `class CanvasEmpty extends StatelessWidget`（C15、D32、效果图 5）：
    - `empty`：标题「<项目名> 还没有画布」；「画布把 Host 和你做完的事排成时间线和看板，点一张卡片就能看到当时的汇报。」；电脑上「在 <项目名> 的仓库里打开终端，运行：」，手机上「手机上建不了。在一台有 <项目名> 仓库的电脑上，进到仓库里运行：」；命令 `rapp canvas new <画布目录，没有时 canvas/>进度.canvas` 和「复制」（`canvas-copy-cmd`）；「建好以后，这里会自动显示。」不写「跟 Host 说」。
    - `noRepo`：标题「找不到 <项目名> 的仓库」；「在有这个仓库的电脑上，进到仓库里运行：」；命令 `rapp ctx here <项目名>` 和「复制」；「运行以后，这里会自动显示。」
    - `offline`：标题「<设备名> 不在线」；「画布的文件在它上面。它上线以后，这里会自动显示。」
    - `finding`：只有一个转圈（`BusyMark`）。

- [ ] **Step 1: 写测试**：
  - `canvas_report_test.dart` 的 `report words: known kinds and states in Chinese, unknown as they are`：`kindWord('delivery') == '交付'`、`kindWord('testrun') == '测试'`、`stateWord('blocked') == '卡住了'`、`stateWord('breach') == '超标'`、`kindWord('x-ticket') == 'x-ticket'`、`stateWord('') == ''`；表里每一个词都有、都不等于原词（`slo` 除外）。
  - `report shows the record and no way into the terminal`：记录 `{title:'Windows 门禁跑通', kind:'delivery', state:'done', text:'…', at:<12-13 18:20>, by:{name:'Windows 上的 Host'}, ref:{session:'462920235/term:pty:1797150900T02', commit:'3cf4f2801234', file:'docs/a.md', url:'https://ci.example.com/7731'}}`，会话已结束 → 看得到「交付」「完成」「Windows 上的 Host」「462920235 的设备名 · 1797150900T02」「已经结束」「3cf4f280」「在阅读页打开 ›」「在浏览器打开 ›」；找不到「进入」「进终端」「切到」这些字；会话还开着时写「还开着」，设备不在线写「设备不在线」。
  - `commit copies the whole hash`：点 `canvas-copy-commit` → 剪贴板是 `3cf4f2801234`、说了「已复制」。
  - `file opens through project_file`：点 `canvas-open-file` → 假 `CanvasLink.projectFile('d1','p','docs/a.md')` 被调用，`openView` 收到的 `ViewFile.path` 以 `files/from/d1/project/p/docs/a.md` 结尾、`source == 'docs/a.md'`；`projectFile` 抛 `CanvasFail('outside')` → 说「这个文件不在项目里，不能取」。
  - `canvas_page_test.dart`（假 pane 的 `view()` 是一个 `SizedBox(key: Key('fake-pane'))`）：
    - `empty state on a computer names the command and copies it`：`status == empty`、`canvasDir == 'canvas/'` → 有「rapp 还没有画布」、`rapp canvas new canvas/进度.canvas`；点 `canvas-copy-cmd` → 剪贴板是这条命令；页面里没有「Host」这个词。
    - `empty state on a phone says to do it on a computer`：`touch` 为真（手机）→ 有「手机上建不了。」
    - `no repo says rapp ctx here`：`noRepo` → 有 `rapp ctx here rapp`。
    - `strip names the device; offline says the time`：`strip` 是 `'rapp 的画布 · 画面来自 mini-mac'` → `canvas-strip` 里是这句；`null` → 没有 `canvas-strip`。
    - `switcher lists canvases`：两张画布 → 有 `canvas-switch`，点开、点 `canvas-pick-canvas/发布.canvas` → `switchTo('canvas/发布.canvas')`；一张画布 → 没有 `canvas-switch`。
    - `Mac menu detaches then attaches`：`host: embedded`，点 `canvas-more` 看到「分离成独立窗口」，点了 → `pane.detach('rapp · 进度')`；假 pane 发 `CanvasDetached(true)` → 主体是 `canvas-away`，菜单里是「放回主窗口」；点 `canvas-attach` → `pane.attach()`。
    - `a history card opens the report and outlines the card`：假 pane 发 `CanvasDoUrl('rapp-do:open?node=c1%2Fr%2Fa')` → `pane.select('c1/r/a')`，汇报出现；关掉 → `pane.select(null)`。
    - `a live card enters its terminal`：带 `live` 的卡片 → `onEnter(context, 'd1', 'term:pty:1', 'canvas-derive')`，汇报没出现。
  - `doc_actions_test.dart` 的 `title child replaces the title`：`DocBar(titleChild: Text('进度 ▾'))` 里有「进度 ▾」；没给时照旧显示 `title`。
- [ ] **Step 2:** `flutter test test/canvas/canvas_report_test.dart test/canvas/canvas_page_test.dart test/view/doc_actions_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；analyze 无告警。
- [ ] **Step 5:** 提交 `feat(canvas): 画布页、汇报和空页`。

### Task 11: 入口和接线：Mac、iPad 的全景，手机首页，Mac 的主区域

**Files:**
- Modify: `gui/lib/ui/main_state.dart`（`canvas`、`canvasDetached`、`openCanvas`、`closeCanvas`；`_showStage()`、`_showOverview()` 里没分离的画布关掉，C3）、`gui/lib/ui/main_window.dart`（主区域：`state.canvas != null && state.canvasShown` 时是 `CanvasPage(host: embedded)`，放在 `state.logs` 之后、`state.overview` 之前）、`gui/lib/ui/overview.dart`（`_MetricsRow` 里「项目」后面一格）、`gui/lib/phone/home_screen.dart`（「画布」一段）
- Test: `gui/test/canvas/canvas_entry_test.dart`（入口的模型和小部件）、`gui/test/ui/overview_test.dart`、`gui/test/phone/home_screen_test.dart`（各加几条）

**Interfaces:**
- Consumes: Task 3 `CanvasIndex`、`CanvasSummary`、`canvasName`；Task 5 `CanvasController`；Task 6 `newCanvasPane`、`canvasTheme`；Task 10 `CanvasPage`、`EnterTerm`；`PlatformCaps.canvas`；`openInBrowser`、`closeBrowser`；`EnterWhenOpen`、`PhoneNav`；`openOrSwitch`、`frontLocalTerm`。
- Produces（`main_state.dart`）：
  - `CanvasController? canvas;`、`bool canvasDetached = false;`、`bool canvasShown = false;`（Mac 上主区域正显示画布）
  - `CanvasController openCanvas(String project, {String? file, required bool drag, required bool touch})`：关掉旧的（C9），建新的（`pane: newCanvasPane()`、`liveOf: canvasLive`、`sessions: this`、`theme`：当前主题的 `canvasTheme`），`open()`；Mac 上 `canvasShown = true`、`panel = null`、`notifyListeners`
  - `void closeCanvas()`：`pane.close()`、`dispose`、全部复位
  - `void showCanvas()`（Mac：画布还在（分离着）时让主区域回到它的占位）
  - Mac 收到 `CanvasDetached` 改 `canvasDetached`；收到 `CanvasWindowClosed` → `closeCanvas()`（C2）
- Produces（`overview.dart`）：`_MetricsRow` 在 `count-project` 后面加 `_MetricCell(cellKey: 'count-canvas', mark: Icon(Icons.dashboard_outlined, size: 14, color: t.muted), title: '画布', small: true, name: true, …)`，只在 `state.currentProject != null`（项目范围）且 `caps.canvas != CanvasHost.none` 时有。字按摘要：

    | 摘要 | `value` | `sub` |
    | --- | --- | --- |
    | `ready` | 排第一的画布名 | `<frames> 个图 · 最新 <时间>`；没有记录时 `<frames> 个图` |
    | `none` | 还没有 | 点开看怎么建 |
    | `noRepo` | 画布 | 找不到仓库 |
    | `offline` | 排第一的画布名（没有时「画布」） | 有仓库的设备不在线 |
    | `loading` 或没有摘要 | 画布 | （空） |
    | 画布分离着 | 画布名 | 在独立窗口里 |

    点：Mac（`embedded`）`state.openCanvas(id, …)`（分离着的就 `showCanvas()` 加 `pane.raise()`）；iPad（`browser`）先 `final c = state.openCanvas(id, drag: true, touch: true)`，再 `openInBrowser(context, (_) => CanvasPage(controller: c, host: browser, …))`；页面 `dispose` 时 `state.canvas` 还是它就 `closeCanvas()`。
- Produces（`home_screen.dart`）：在 `_working`/`_done` 那一列后面、「我的设备」前面一段：标题「画布」，每个 `canvasIndex.withCanvases` 一行（`key: home-canvas-<项目 id>`）：图标、`<项目名> · <画布名>`、第二行同上表 `ready` 的 `sub`、「›」；多于 3 行时只显示前 3 行和一行「还有 N 个」（`home-canvas-more`），点了全部展开。点一行 → 同 iPad 的写法，`openCanvas(项目, drag: false, touch: true)`。`withCanvases` 空时整段不出。
- `EnterTerm` 的三种（C3）：
  - Mac：`device == monitor?.status?.id` → `state.frontLocalTerm(term)`；否则 `state.openOrSwitch(device, term, name, tagCurrentProject: false)`（它走 `_showStage`，嵌着的画布随之关掉，分离的留着）
  - iPad：`closeBrowser(context)` 后 `state.openOrSwitch(device, term, name, tagCurrentProject: false)`
  - iPhone、安卓手机：`closeBrowser(context)`；`key = '$device/$term'`；`enter.isOpen(key) && state.currentKey == key` → `nav.enter(key)`，否则 `state.openOrSwitch(…)` 再 `enter.arm(device: device, key: key)`（照 `home_screen.dart` 的 `_goLook`）
- `drag`、`touch`：Mac `drag: true, touch: false`；iPad 和安卓平板（`MainWindow` 里）`drag: true, touch: true`；手机 `drag: false, touch: true`。

- [ ] **Step 1: 写测试**：
  - `canvas_entry_test.dart` 的 `block words follow the summary`：上表每一行（用一个能放摘要的假 `CanvasIndex`）→ `value`、`sub` 恰好是表里的字（时间按 B5：和 `clock` 同一天写 `HH:MM`）。
  - `overview_test.dart`：
    - `画布 sits after 项目 in a project scope only`：项目范围 → `count-canvas` 在、在 `count-project` 的右边；「全部」和「自由区」→ 没有 `count-canvas`；`caps.canvas == none` → 没有。
    - `tapping 画布 on a computer opens it in the main area`（`caps.canvas == embedded`，假 pane）→ `state.canvas != null`、`state.canvasShown`、主区域里有 `CanvasPage`；再 `state.select(某个会话)` → `state.canvas == null`；分离着时 `select` → `state.canvas` 还在。
  - `home_screen_test.dart`：
    - `画布 sits between 在干活 and 我的设备 with one row per project with a canvas`：两个项目有画布、一个没有 → 两行 `home-canvas-…`，「画布」标题在最后一行在干活的会话下面；没有在干活、做完的会话时（这时才有「我的设备」），它在「我的设备」上面；第二行写「3 个图 · 最新 01:20」。
    - `no section when no project has a canvas`：`withCanvases` 空 → 没有「画布」这个标题。
    - `more than three folds`：5 个 → 3 行和「还有 2 个」，点了 5 行。
    - `a row opens the canvas page without dragging`：点一行 → 推出 `CanvasPage`，`openCanvas` 收到 `drag: false`、`touch: true`。
- [ ] **Step 2:** `flutter test test/canvas/ test/ui/overview_test.dart test/phone/home_screen_test.dart` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** 测试通过；`nice -n 19 ~/development/flutter/bin/flutter test` 全部照过；analyze 无告警。
- [ ] **Step 5: Mac 冒烟**（调试包，只读这台已装的服务；不推记录到东家的项目，用 `--scope free` 的不会进项目画布，所以拿 worktree 自己建一张测试画布：在临时目录 `git init`、写 `CONTEXT.md`、`rapp ctx here <一个测试项目>`、`rapp canvas new canvas/进度.canvas`、`rapp canvas add … --template board`；测完 `rapp ctx` 解绑、删临时目录）：打开项目范围 → 「画布」一格 → 画布显示；拖一个容器 → `git diff` 只有 4 个数；「⋯ → 分离成独立窗口」再「放回主窗口」；点独立窗口的关闭按钮 → 画布关掉。截图交给子 agent 看（先 `scripts/shrink-image.sh`），主会话只收文字结论。做不了的写进 Task 12 的任务单。
- [ ] **Step 6:** 提交 `feat(canvas): 全景和手机首页的画布入口`。

### Task 12: 门禁、任务单、审阅、合并

**Files:**
- Modify: `tasks/todo.md`：「未经实机验证」下、「项目画布第 1 段」那一节前面加「项目画布第 2 段：应用（feat/canvas-p2）」一节

- [ ] **Step 1: 门禁**（一次一个，都 `nice -n 19`）：`cd gui && flutter analyze`；`flutter test`；`cd gui/pages && npm ci && npm test`（计划 C 没改页面，确认产物摘要照过）；`flutter build macos --debug`；iOS：Task 7 Step 2 的三条（hub-ffi 模拟器包、`--config-only`、`xcodebuild test … -only-testing:RunnerTests`）；安卓：`cd gui/android && ./gradlew :app:testDebugUnitTest`，`scripts/build-android.sh debug`。计划 C 没改 Rust，不跑 cargo；要是哪一步逼着改了 `rust/`，再跑那个 crate 的 `cargo test` 和 `cargo clippy -- -D warnings`。负载导致的偶发失败单独重跑一次，并在提交里写明。
- [ ] **Step 2: 写任务单**。这一节写：规格 §15 第 2 段 14 条里，7 和 3 的 Rust 一半计划 A 测过，下面在设备上做（每条写明 Mac、iPhone、iPad、安卓哪几台要做）。测试数据用 Task 11 Step 5 那种临时仓库和测试项目，别往东家的项目里推测试记录：
  - 1（Mac、iPad、iPhone、安卓）打开画布看到 2 个容器，卡片的位置由数据决定。
  - 2（Mac、iPhone）`rapp gather add` 推一条，开着的画布 3 秒内多一张卡片，别的卡片和容器不动。
  - 3（Mac、iPad）拖一个容器，`git diff` 只有它的 4 个数；关掉重开位置还在；有仓库的设备离线时在 iPad 上拖，退回原位、说「没放成：… 不在线」。
  - 4（Mac、iPhone、安卓）点历史的卡片看到汇报，不进终端；网址能打开；文件在阅读页（Mac 是查看页）打开；提交号能复制。
  - 5（iPhone、安卓手机）能看、能点，拖不动容器。
  - 6（Mac 改文件，Mac 和 iPhone 看）改仓库里的 Mermaid 文件，Mac 上 3 秒内更新；iPhone 上记下实际用了几秒（3 秒一问，C8）。
  - 8（任一台）看板「进行中」超上限，栏头变色。
  - 9（任一台）个人层的卡片有标记。
  - 10（Mac、iPad）没有画布目录的项目点「画布」，写明怎么建、命令能复制；没 `rapp ctx here` 过的项目写「找不到仓库」。
  - 11（Mac、iPhone、iPad、安卓）卡片指的会话开着时显示成会话卡片，状态字和总览那张一样；点了进终端（Mac 本机的会话是把终端窗口提到前面；手机上进会话页）。
  - 12（Mac、iPhone）会话状态变了（让 Claude Code 等确认），卡片 3 秒内跟着变，位置不动。
  - 13（Mac、iPhone）结束会话，3 秒内卡片变回历史的卡片，点它只看到汇报；会话所在设备断网，卡片也变回历史的。
  - 14（任一台）同一个会话推 3 条，只有最新一条是会话卡片。
  - U17、U18：手机首页「画布」一段在「在干活」和「我的设备」之间；Mac 上分离、放回、关独立窗口。
  - 另记：C15（手机上的空页几乎看不到）；C13（Mac 没有阅读页）；Task 11 Step 5 没做成的冒烟（如有）。
  提交 `docs(todo): 项目画布第 2 段 C 的设备验收`。
- [ ] **Step 3:** 整支分支（从计划 B 合并之后算起）交给一个新的审阅 agent（opus），按规格 §9、§10、§10.1、§15、§18 和本计划（含 C1–C20 和 Review Focus）核对；改完再跑 Step 1。
- [ ] **Step 4:** `git merge main` 解冲突，再跑 Step 1 的 `flutter analyze`、`flutter test`、`build-android.sh debug`；然后在本机 `main`（`/Users/bruce/git/rapp`）`git merge --no-ff feat/canvas-p2 -m "merge: 项目画布第 2 段 C：应用里的画布（feat/canvas-p2）"`。不改版本号、不打 tag、不推送。分支留着，计划 D 接着在上面做（D35）。
