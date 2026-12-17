# 项目画布第 2 段：交接说明（2026-12-14）

接手的人从这里开始。规格：`docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md`（§18 是第 2 段开工前定的：U17–U21、D27–D35）。

## 现在到哪了

| 计划 | 文件 | 状态 |
| --- | --- | --- |
| A Rust（rapp-ctx、rapp-canvas、`rapp canvas`、`gather add --session`、取画布文件的通道、hub 推导） | `2026-12-14-rapp-canvas-p2a-rust.md` | 做完，已合进本机 main `bb4aceac` |
| B 画布页（`gui/pages`，打包进 `gui/assets/pages/canvas`） | `2026-12-14-rapp-canvas-p2b-page.md` | 做完，已合进本机 main `8a5d1491` |
| C 应用（Dart `gui/lib/canvas/`、全景和手机首页的入口、iOS/安卓/macOS 外壳） | `2026-12-14-rapp-canvas-p2c-app.md` | 做完；最后审阅的第 1、2 条修了（`48d5b40a`、`6f5e1597`），第 3、4 条和小问题记进 `tasks/todo.md`；已合进本机 main |
| D Windows（WebView2）和 Linux（WebKitGTK）外壳 | `2026-12-14-rapp-canvas-p2d-desktop.md` | Mac 上的 Task 1–4 做完、审过，合进本机 main；Windows 的 Task 5–7、Linux 的 Task 8–10 没开始，交接写在 `tasks/todo.md`「项目画布第 2 段 D：交给 Windows、Linux 机器」 |

分支 `feat/canvas-p2`（worktree `.worktrees/canvas-p2`），写这份说明时 HEAD 是 `b4fd678e`。已推到 GitHub 的 `origin/feat/canvas-p2`（用户 2026-12-14 要求，算 CLAUDE.md「功能分支不推」的一次例外）。别的电脑：`git fetch origin && git switch feat/canvas-p2`。注意：计划 A、B 的合并提交只在这台 Mac 的本机 main 上，发版 session 推 main 之前远端 main 里没有它们。

计划 C 的门禁（第 12 个任务跑的，在 `b4fd678` 上）：`flutter analyze` 无问题；`flutter test` +8727 全过；`gui/pages` vitest 258/258；iOS RunnerTests 37/37；安卓 Kotlin 单测 25/25、`scripts/build-android.sh debug` 编过；`flutter build macos --debug`（`FLUTTER_XCODE_RAPP_SPEECH=apple`，这个 worktree 没有 xasr 的库）编过。没改 Rust。

## 接着做什么

1. ~~计划 C 收尾~~：2026-12-14 做完，合进本机 main。
2. **真机验收**：`tasks/todo.md` 里「项目画布第 2 段 C 的设备验收」「第 2 段 B」「第 2 段 A」三节。
3. **计划 D**：用户 2026-12-14 定了开工前的两件事：
   - 跨机器交接：不推功能分支。Mac 上做 D 的任务 1–4 合进 main，Windows 机器做 5–7，Linux 机器做 8–10，各自从 main 开分支。
   - Linux 的 pacman 包把 `webkit2gtk-4.1` 列成可选依赖：不装也能用 rApp，只是没有画布入口。
   - 在 D 做完之前，`PlatformCaps.canvas` 在 Windows、Linux 上是 `none`，入口不显示。

## 计划 C 之后加的：画布外观（U22，2026-12-15）

画布的颜色、字体、圆角、线宽跟着 rApp 主题走（Hologram 半透明、Paper 墨水屏规则、Terminal 发光都照 app），另加系统风格的「浅色」「深色」。画布菜单里「外观」：rApp / 浅色 / 深色，全应用一个选择，存在 gui.json 的 `canvas_look`，默认 rApp，换了马上生效不重载页面。提交 `6252e574`…`92f5873b`，审过、修过一轮；`flutter test` 全过（+8738），pages 267/267。页面约定里新加的键都是可选的，见计划 B「页面和外壳之间的约定」。

## 计划 C 合并前要修的（最后审阅，2026-12-14）

审阅结论：修完 1、2 就能合；3、4 记进 todo 以后做。

1. **中心服务连不上时，忘了有仓库的那台设备。** `gui/lib/canvas/canvas_index.dart:40` 的 `repoCandidates` 只问本机、中心服务 `context` 里的设备、贴了「#」的设备，从不问缓存里记着的 `cache(project).device`。`_canvasContext`（`main_state.dart:10521`）在中心服务没连上时返回 `{}`。结果：手机上没贴「#」的项目，开着的画布变成「找不到仓库」，首页的「画布」一行也消失。改法：把 `cache(project).device` 加进候选，排在 `context` 之后、贴标签的设备之前；配一条测试。
2. **空页上给的命令不能直接粘贴。** `gui/lib/canvas/canvas_empty.dart:32` 写的是 `rapp ctx here <项目名>`。名字带空格或者和别的项目重名时，这条命令就不对。改法：照 CLI 的规则（`rust/cli/src/ctx.rs:514` 的 `ask_word`），名字是一个词且不重名才用名字，否则用项目 id。
3. （可以等）`canvas_controller.dart:237–259`：两次快速拖动的 `place` 可能乱序，后到的第一次会把框拉回去；超时的 `place` 也可能晚到再挪一次。改法：在控制器里把 `place` 串起来。
4. （可以等）`canvas_controller.dart:324`：应用在后台时，开着的画布照样每 3 秒轮询。改法：`paused` 时停，回到前台补一轮。

小问题：`io`/`slow`/`bad reply` 在首开没缓存时只转圈不说话（`canvas_controller.dart:358`）；空页的离线说明没区分 hub 断了（`canvas_empty.dart:35`）；浏览器页没建起来时画布一直轮询（`canvas_entry.dart:63`）；汇报里「会话」显示原始终端编号、`person` 显示成「有人」（`canvas_report.dart:116,120`）。

## 合并和发版时要说的

- **兼容**：旧版 rapp 不认 CONTEXT.md 里的 `class` 行。对一个仓库跑过 `rapp canvas new` 以后，没升级的机器上 `rapp ctx ls/here` 会报错。发版说明要写一句。
- **第 1 段的问题顺手修了**：汇聚记录的 id 只有 24 位随机数，短时间连发会撞，中心服务会悄悄覆盖。在计划 A 里修好了。
- **阅读页的断网规则以前一直没生效**（WebKit 的规则不认 `|`），计划 C 修好了。页面自己的 CSP 本来就挡着，用户看不出差别。
- **时间轴容器**：去掉 `last`、`from`、`to` 窗口以后，一条比已有卡片都早或都晚的记录会让整个轴重新排。内置模板都带窗口。
- **正在工作的卡片**：56 高里排 3 行（标题、状态灯 + 状态字 + 名字 + 程序和设备、最近一句）。取代了计划 B 原来的 B3。程序名和状态字的来源和总览卡片一样。
- **Cargo.lock**：yaml-rust2 让已有的 hashbrown 0.17.1 多了 foldhash 依赖；yaml-rust2 要 Rust ≥ 1.85（Linux 构建机注意）。

## 执行中替用户定的（Ruling）

### 计划 A
- | T15 | gate + merge — controller does Steps 4–5 (review, merge) | Ruling: implementer does gate+todo only; controller runs final review and merge — cost: none |
- Ruling: refuse class: canvas with kind other than dir in parse (one-line check + test), carried into Task 2 — keeps add_canvas_row and canvas_dir agreeing — cost: a hand-written non-dir canvas row errors loudly.
- Ruling: plan A amended before Tasks 6/8 — Bundle gains modified (file mtimes) and diagram data.modified, for plan B's 改于 corner (B6) — cost: one field.
- Task 6: Ruling: Important #1 (skipped canvas-dir template silently falls back to built-in, partly plan-mandated) — fix: Bundle gains #[serde(default)] unreadable: BTreeMap<String,String> (key→Chinese reason) for templates that exist but can't be packed; template::resolve errors with that reason instead of falling back (A3 beats the brief's 'skip') — cost: one more Bundle field. FIFO open (minor 2) and stale lib doc (minor 3) ride along.
- Task 8: Ruling: plan-mandated Important (recent cards pile at clamp x on windowed time axis) — fix: (1) time→position maps into [lo, hi - card length] so latest time lands at the edge without clamping; (2) the other-axis sub-row is first-fit in seq order (arrival order) among cards of the same cell — a card takes the first sub-row where it doesn't overlap already-placed cards, else the least-crowded one (ties: lower index) — earlier cards never move when later records arrive, same records → same positions; overlap only when k sub-rows are all full. Replaces the fnv hash row (A11 amended) — cost if wrong: dense lanes still overlap when k=1; plan B/C can revisit on device.
- Task 9: Ruling: Important #1 — card data gains lane: {x?, y?} (lane values) in derive; export matches lane heads by value, not position; Task 9 implementer fixes both. Ruling: folded cards behind +N are not exported — exports mirror what the canvas shows (spec §12 exports a container as shown) — cost: someone wanting all records uses rapp gather ls --md. Ruling: A19 export-list check belongs to the rapp canvas export command (Task 12) — carried.
- Task 14: complete (commits 6cceb79..def9662, review clean). Ruling: CanvasList also FILES_LINE (controller carry-over; harmless; asker-side limit only). Carried to T15: add the four canvas requests to link.rs aside (a failed background fetch must not end a session link); derive now/at accept floats (truncate) or say bad now; scripts/build-android.sh debug before merge.
- Final review A: 0 Critical, 2 Important (old rapp refuses class row → report + todo; serde/yaml English leaks), minors triaged. Ruling: windowless time axis rescaling (A11) parked — built-in time templates carry last/window by default; a person who removes the window gets rescaling; report to user — cost: cards move on such custom frames, conflicts with acceptance 2 there.
- Ruling: main gained the user's U16 (没有记录的会话不上画布, 204668f2) which collides with my §18 U16–U20 — renumber mine to U17–U21 across spec and plans B/C/D before merging main — cost: none (labels only).

### 计划 B
- Preflight: 59-row table in preflight.md. Ruling: accept R1–R3, R5–R16 as proposed — they align plan B with the real derive output and plan C — cost: small rework if a proposed fix is wrong.
- Ruling: R4 differs from the proposal — live cards keep §10.1's latest sentence visible: 3 lines in 56 px (title small, lamp+name+word, msg one line ellipsis), full msg in title/aria-label — why: spec §10.1 names the latest sentence; U19 adds the title — cost: tight typography, may need taller live cards later.
- Task 2: complete (commits 5b8f1a2..61650df, review clean). Ruling: set(scene) without opts keeps previous theme/drag/touch; set(scene, {}) resets drag/touch to false — plan C always sends opts, so the shells are unaffected; Task 8 notes it in the contract section — cost: none for C. Minors: members/Changed.frames untested (Task 3/7 exercise); pointer() dispatches+returns (tell Tasks 6–7); placeUrl Infinity → Task 7 uses Number.isFinite; go unused till Task 7; redrawn edges append.
- Final review B: 0 Critical, 3 Important (status word cut off; ctrl-wheel 2.7x per notch; Mac double-zoom device check not in todo). Ruling: live card line 2 = lamp, word, name, then '>_ app · device' — amends R4's order to meet §10.1 — cost: none (same size).

### 计划 C
- Preflight C: 60 rows in preflight.md. Ruling: accept every proposed ruling (P2, P4–P6, P8, P12, P14, P18, P20, T8–T10, R1, plan-D seam, lows) — they match plan C to the real merged code — cost: small rework if one is wrong. Summary copied into plan C header 执行前定的.
- Task 3: Ruling: withCanvases also lists projects whose repo device is offline but whose canvas files are cached (spec §9 offline line + Review Focus 1) — cost: a phone row that opens an older picture, which the strip labels.
- Task 4: Ruling: live fields match the overview card exactly (acceptance 11): app = row.fg ?? ps?.app; local terminals' word from localTermLamp like the 本机 column — cost: none.
- Ruling: run Task 6 before Task 5 (P11) — T5 consumes T6's CanvasPane/CanvasOpts/CanvasEvent/CanvasDo — cost: none.
- Task 5: Ruling: strip on a local repo shows the 中心服务要升级 line alone when the center lacks gather (C16 deviation accepted: without it the person sees an empty canvas with no reason) — cost: one line on local repos with old centers.
- Task 5: Ruling: accept the new wordings 现在连不上，这是 … 的样子 / 没放成：现在连不上 / 这张画布的文件太大，打不开 / 没放成：有仓库的设备不在线 — they follow CLAUDE.md plain-words rules — cost: wording tweaks later.
- Task 8: Ruling: renderer-crash rebuild budget = one rebuild, refilled only after the page has stayed alive 30 s since its last load (my earlier 'clear on every load' carry-over caused a crash loop) — same rule for iOS in Task 9 — cost: a page that crashes every ~minute rebuilds each time.
- Task 10: Ruling: iPad empty page uses the phone wording (do it on a computer) — an iPad can't run rapp canvas new locally — cost: none.

## 留到以后的小问题

### 计划 A
- Task 1: complete (commits 88b0ec2..d394402, review clean). Minors: class_word silent fallback; entries-with-space breaks add_canvas_row; canvas_dir read error = line 1; #[test] indent. Compat: older rapp rejects class key → rapp ctx ls fails on repos after rapp canvas new (merge report).
- Task 2: complete (commits d394402..4a76c52, review clean). Minors: here writes center every run even if unchanged (skip when doc unchanged); no wiring test for device-only write; change_context with no repo/device creates empty slot.
- Task 3: complete (commits 31f469a..d75cf56, review clean). Minors: oversized last wrong message; parse error appends serde English (user-facing, drop it); who-label dup; array clone; bad style disables whole frame; >i64 says 要是整数; {} round trip adds arrays.
- Task 4: complete (commits d75cf56..fe499b4, review clean; CRLF-preserving deviation accepted). Minors: BadJson English text (map in command layer); replace_node/add_node no id checks; tests use fixed line numbers; untested one-line array/escaped id.
- Task 5: complete (commits fe499b4..607c3a0, review clean). Minors: params errors blamed on template file → carried to Task 7 (word as 这个容器的 params：…); .export/tone.steps message paths; params can change id; Cargo.lock hashbrown gains foldhash dep (report at merge); yaml-rust2 needs Rust 1.85 (Task 14 checks).
- Task 6: complete (commits 607c3a0..6d22983). Minors: path template beyond cap now refused (doc it); FIFO test can hang on regression; ./templates path key spelling.
- Task 7: complete (commits 6d22983..ab19479, review clean). Minors: empty-string value collides with （无） lane → carried to T8; last-from-at untested; links returned without edges → T8 must check t.edges [carried]; remove #[allow(dead_code)] mod select [carried].
- Task 8: complete (commits ab19479..b9a3723). Minors: windowless time axis rescales on earlier/later-than-all record (A11, note to user); diagram/error frames no count; non-object rapp.data replaced; empty order value sorts first; folded cards hold sub-rows.
- Task 9: complete (commits b9a3723..24a2254). Minors: CSV \n not CRLF; missing at → 1970; empty timeline sections; repeated column logic; plan A9 card data list should mention lane (final review).
- Task 10: complete (commits 24a2254..e996ae8, review clean). Minors (for final fix wave): ref_session should pass term through rapp_term::key::stored_id (lowercase key won't match); --session "" silently ignored; link refusal test loose.
- Task 11: complete (commits e996ae8..7c7b061, review clean). Deviations: set --template "" refused (schema needs template); add refuses --template+--file; root canvas not registered; write_back de-symlinks. Minors (final wave): --file relative to repo root undocumented in USAGE; --class/--kind dropped with --file; built-in list keyed on message text; Io errors in add ignored; register untested; values starting with -- rejected.
- Task 12: complete (commits 7c7b061..f2294bd, review clean; canvas.rs → canvas/{mod,check,show}.rs split allowed by controller in dispatch). Minors (final wave): broken CONTEXT.md → wrong 'rapp ctx init' advice; segment-3 predicate duplicated check.rs:104 vs derive.rs:288; CONTEXT.md read duplicated; dead let _ = Path::new; show --json -o ok:true with exit 3; weak c1 lanes assertion; export error wording 场景里没有卡片.
- Task 13: complete (commits f2294bd..6cceb79, review clean). Data-root deviation correct (brief wrong). Effective project_file limit ~786,000 bytes (768 KiB unreachable after base64; note in API doc). Carried to T14: reply_limit FILES_LINE for CanvasFiles/ProjectFile in hub link.rs AND conn dial.rs. Carried to T15: flaky gather::tests::pending_goes_in_batches (2499 vs 2500, 1/3 alone) — root-cause and fix. Final wave: canvas_place per-file mutex / atomic write; slow place still writes (app re-fetches); BUNDLE_MAX branch untested; place limited to .canvas.
- Task 14: complete (commits 6cceb79..def9662, review clean). Ruling: CanvasList also FILES_LINE (controller carry-over; harmless; asker-side limit only). Carried to T15: add the four canvas requests to link.rs aside (a failed background fetch must not end a session link); derive now/at accept floats (truncate) or say bad now; scripts/build-android.sh debug before merge.
- Task 15: complete (commits def9662..ca97612, review clean). Carry-over fixes (aside, float now, id collision root cause — real bug in segment 1: 24-bit random ids collide in bursts — ref_session stored_id) were controller-assigned. Minors: id collision window between sent() and next pull; huge now saturates; bare lowercase key stays.
- Final review A: 0 Critical, 2 Important (old rapp refuses class row → report + todo; serde/yaml English leaks), minors triaged. Ruling: windowless time axis rescaling (A11) parked — built-in time templates carry last/window by default; a person who removes the window gets rescaling; report to user — cost: cards move on such custom frames, conflicts with acceptance 2 there.
- Final fix wave re-review: all 8 addressed; new minors: stamps taken after load (2 s RACY guard); one global lock; cache key spelling; mtime+size trust.

### 计划 B
- Task 1: complete (commits d4bcf5b..5b8f1a2, review clean). Minors: esbuild allowScripts warning (fresh clone); stale 'Used from Task 2' comment → Task 2 removes; thin theme() test; window.rapp loose type; extra asset folders unchecked.
- Task 2: complete (commits 5b8f1a2..61650df, review clean). Ruling: set(scene) without opts keeps previous theme/drag/touch; set(scene, {}) resets drag/touch to false — plan C always sends opts, so the shells are unaffected; Task 8 notes it in the contract section — cost: none for C. Minors: members/Changed.frames untested (Task 3/7 exercise); pointer() dispatches+returns (tell Tasks 6–7); placeUrl Infinity → Task 7 uses Number.isFinite; go unused till Task 7; redrawn edges append.
- Task 3: complete (commits 61650df..1ea38d0). Minors: frame ::before bg same as page bg (cosmetic); edge colour not on arrowheads; diagram 改于 redecorate untested; frame color untested; reader sanitizer keeps SVG links (final review).
- Task 4: complete (commits 1ea38d0..650445e, review clean). B3 (msg hidden below 68 px) superseded by R4 — report at merge. Carried to Task 5: .card .s flex leaks into live .t .s (no ellipsis, gap around 等确认); non-string app/device blank part. Minors: str dup + draw↔live circular import; no .att-absent test.
- Task 5: complete (commits 650445e..cfa4a53, review clean; vitest.config css.include change accepted). Carried to Task 6: theme() uses drawDiagram directly — switch to drawNode(n, ctx()) and carry per-element state (selection). Minors: draw↔diagram/live circular imports (make/place → dom.ts, final review); CRLF fence fallback; theme leaks between diagram tests.
- Task 6: complete (commits cfa4a53..76a3be2, review clean). Carried to Task 7: refit when the scene goes from empty to non-empty and the view is untouched; ignore pointerdown on .zoom buttons for panning. Device check (plan C todo): Mac trackpad pinch may zoom twice (gesturechange + ctrl-wheel). Minors: scale tests at 2 decimals; stale moved swallows AT click; resize listeners pile up in tests.
- Task 7: complete (commits 76a3be2..98d7f9a, review clean). Carried to Task 8: 6 screen-px dead zone before a drag looks/sends place (tablet tap jitter rewrote the file). Minors: scale frozen at press; one-end edges jump on drop; resize/patch redraw dup; stale/second pointer tests missing.
- Final fix wave B re-review: all addressed; new minors: long name can squeeze >_ app·device to zero; moved stays true after touch pan without click (one swallowed AT click).

### 计划 C
- Task 1: complete (commits 0f9355f..16f517a, review clean). Carried to Task 5: per-call timeout on canvas calls (C9 one-at-a-time stalls on a hung reply); strip must not say 设备不在线 when the hub itself is dead. Minors: _ask catch-all → canvasPlace; localId computed twice; 'bad reply' word undocumented; state_link reset test lacks gather.
- Task 2: complete (commits 16f517a..ebf0ca8). Extra gather.dropped re-pull accepted. Minors: sync _load on UI isolate; dropped+store double pull; unwatch/rewatch stray changed.
- Task 3: complete (commits ebf0ca8..b442d43). Extras accepted: missed(project), StateSync.link getter, refreshSoon. Carried to Task 5: cache at on disk can be older than last confirm — the offline strip time should come from the in-memory at. Minors: disk summary held ready all run if device never seen; on Exception misses Errors.
- Task 6: complete (commits d45f210..5b2c79c, review clean). Carried to Task 5: subscribe to pane.events before mounting view() (broadcast stream drops an early ready → blank canvas) with a test; catch PlatformException from pane calls. Minors: _open map leaks panes in tests; host none → AndroidView latent on Win/Linux; hex dup with reader.dart; uppercase RAPP-DO refused vs plan D accepts.
- Task 5: complete (commits 5b2c79c..17af2ab). Carried to Task 10/11 wiring: pass hubAlive: () => hub?.alive ?? false; after noRepo/empty the shell must re-send ready or the page re-set. Minors: _device ??= keeps a no_dir device when another candidate is offline (use =); one lost files call waits 15 s.
- Task 7: complete (commits 17af2ab..4f60ae9, review clean; guard.test R1 edit done here). Carried to Task 9: offline rule JSON duplicated with WebPreview — share one helper in gui/darwin; clear reloaded on didFinish (once per crash). Minors: empty id frees CanvasWeb silently; untested do-routing/crash/plugin channel paths; window.open counts as main frame.
- Task 8: complete (commits 4f60ae9..03eb501). Device checks: allowFileAccess=false page load; touch timing + rapp-do navigation.
- Task 9: complete (commits 03eb501..8804feb, review clean). Carried to Task 12 fixes: home closure returns true after close (use page.map{...} ?? false); refuse empty id; NSLog on rule compile failure; log pre-existing failing RunnerTest in todo.
- Task 10: complete (commits 8804feb..22d7a75). Minors: canvas switch closing report doesn't select(null); report column reuse may open old card's file.
- Task 11: complete (commits 22d7a75..3ea4a5f, review clean). Extras accepted: canvas_entry.dart, debugSummary, popupMotion + AnimatedSize fixes. Carried to Task 12: 需要你 row sets overview=true directly (use _showOverview); CanvasDetached(false) should route through showCanvas() (clear panel/logs); test for tablet openProjectCanvas branch; formatting nits; Mac smoke items into todo.
- Task 12: complete (commits 3ea4a5f..b4fd678, review clean). Minors: todo 上面→下面; ternary side-effect; Swift fixes untested; iOS empty-id differs.
