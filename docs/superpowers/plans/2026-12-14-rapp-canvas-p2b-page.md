# 项目画布第 2 段 B：画布页（gui/pages）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 内置浏览器里的第二种内置页「画布页」：照计划 A 推导出来的场景（JSON Canvas）画出容器、栏、卡片、正在工作的会话卡片、文本图和连线；能平移缩放、适合窗口、手机上缩小时叠上看得清的容器名；电脑和平板上能拖动、拉大容器；点卡片、拖完容器时只用 `rapp-do:` 导航告诉外壳。外加打包、摘要、守卫和测试的配套，让 `gui/assets/pages/canvas/` 和阅读页一样提交进仓库。

**Architecture:** 页面只画：不取数、不算卡片的位置、不存东西（规格 §10）。外壳在页面里运行 `window.rapp.set/patch/theme/fit/select`；页面回外壳只有两种导航 `rapp-do:open`、`rapp-do:place`。DOM 是一层 `.world`（CSS transform 做平移缩放），里面分容器层、连线层（一个 SVG）、节点层；每个节点一个元素，带 `data-node`，改动包只换被点名的元素。文本图用阅读页已有的 `renderPeleSvg`；主题色和阅读页共用一份 `src/theme.ts`。

**Tech Stack:** TypeScript（不用 Svelte、不用画布库），esbuild 0.28.2，vitest 5.1.2 + jsdom 31.0.1，pele 1.13.0（已有），marked/DOMPurify（已有的 `renderMarkdown`）。

**Spec:** `docs/superpowers/specs/2026-12-13-rapp-project-canvas-design.md`（§7.3、§8、§10、§10.1、§15 第 2 段验收 1–14、§17、§18 的 U17–U21 和 D27–D35）；schema 目录 `docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/`（`canvas.schema.json` 含 `live`、`patch.schema.json`、`examples/progress.scene.canvas`、`examples/patch.json`）；效果图 `docs/superpowers/specs/2026-12-14-rapp-project-canvas-mocks/`（看 `mock.js`、`mock.css`、`index.html` 的说明，**不要打开 PNG**）；场景的形状和节点编号见计划 A `docs/superpowers/plans/2026-12-14-rapp-canvas-p2a-rust.md` 的 Task 8（场景的组装、卡片节点、栏节点、文本图 `<容器>/d`、「+N」`<容器>/more`、推导的边）和 A10、A13、A16；代码调研 `.superpowers/canvas-p2-research.md` §2、§3、§7。

本计划只做 D35 的 B 份：只改 `gui/pages/`、`gui/assets/pages/`、`gui/test/pages_digest_test.dart`、`gui/pubspec.yaml` 的资源一行。不写外壳（Swift、Kotlin、C++）、不写 Dart 的应用代码：那是计划 C、D。计划 B 接在计划 A 之后、在同一个分支 `feat/canvas-p2` 上做。

## Global Constraints

- 画布页是内置浏览器里的一种内置页，和阅读页并列。源码在 `gui/pages/`，产物在 `gui/assets/pages/canvas/`；TypeScript 直接写，不用 Svelte，也不用画布库。（§10、D16）
- 页面不取数、不算布局、不存东西。文本图容器用阅读页已有的 Pele 渲染。（§10）
- 应用到页面：`set` 一份完整的场景（打开画布）；`patch` 一个改动包，`upsert` 里是新增或改了的节点和边，`remove` 里是要去掉的编号。改动包里没提到的节点不动。（§10、`patch.schema.json`）
- 「新记录在 3 秒内显示、1 秒内的多次变化合成 1 个改动包」是应用的事；页面收到就立刻画，不再等、不再合并。（§10、D18）
- 页面到应用：`open` 写 `rapp-do:open?node=<编号>`（人点了一张卡片）；`place` 写 `rapp-do:place?node=<编号>&x=…&y=…&width=…&height=…`（人拖完或拉完一个容器）。编号里的斜杠、空格和中文做百分号编码。（§10）
- 只有导航这一条路：不加任何脚本消息通道（`gui/pages/test/guard.test.ts` 守着 iOS 的 `messageHandlers`、安卓的 `addJavascriptInterface` 等）。（浏览器规格 §4.4）
- 电脑和平板上能拖容器；手机上只看、只点。（§10、D17）
- 个人层的卡片带标记，一眼分得出。（§10、U7）
- 正在工作的卡片（场景里带 `rapp.live`）画成当前的会话卡片：名字、状态、最近一句话；最上面多一行小字写这件事的标题，下面照总览的会话卡片（§10.1、U19）。`live` 只换卡片的画法，不换位置和大小（§10.1、U4）。画布页自己照 `live` 画，不嵌应用的控件（§10.1）。
- 一个容器最多 200 张卡片，更早的折叠成一张「+N」（§9）；一张画布有好几个容器。页面按这个量设计：每个节点一个元素、事件委托、画的时候不读布局。
- 栏头「数量 / 上限」，超了变色（§8、验收 8；计划 A A13：数量**大于**上限才算超）。
- 容器角上显示「N 条，最新 <时间>」（§9）；文本图容器写「改于 <时间>」（效果图 2）。
- 第 2 段全平台都做（U21）：同一份页面给 Mac、iPhone、iPad、安卓、Windows、Linux 的外壳用；打包目标照阅读页 `safari16`、`chrome100`。
- 给人看的字照 CLAUDE.md「写给用户看的文字」：中文、短句、不用行话、事实照抄。
- 机器的规矩：`npm`、`vitest`、`flutter test` 一律 `nice -n 19`，同一时间只跑一个；同一个 worktree 里别的 agent 可能在跑 Rust，不碰 `rust/`；不改版本号、不打 tag、不推送。
- 改了 `gui/pages` 要 `npm ci && npm run build` 并提交产物，否则 `test/build.test.ts` 和 `gui/test/pages_digest_test.dart` 不过（`build.mjs` 第 1–2 行）。

## 页面和外壳之间的约定（计划 C、D 照这个写外壳）

**页面的地址**：iOS/Mac `rapp-app://canvas/index.html`（`AppPages` 的 host 换成 `canvas`）；安卓 `file:///android_asset/flutter_assets/assets/pages/canvas/index.html`。页面加载完（`didFinish` / `onPageFinished`）才调用下面的函数，同阅读页。

**外壳调页面**（`window.rapp`，参数都是 JSON 能表示的值；iOS `callAsyncJavaScript("rapp.set(JSON.parse(s), JSON.parse(o))", ["s": scene, "o": opts])`，安卓 `evaluateJavascript` 加 `jsString`）：

| 函数 | 参数 | 做什么 |
| --- | --- | --- |
| `set(scene, opts?)` | `scene`：一份场景（计划 A 的 `canvas_derive` 回的 `scene`，应用加好 `live`）；`opts`：`{theme?, drag?, touch?}` | 整张重画。第一次 `set`、或 `scene.rapp.from` 和上一次不同时适合窗口；否则保持现在的平移缩放 |
| `patch(p)` | 一个改动包（计划 A 的 `canvas_diff` 回的 `patch`） | 先 `remove` 后 `upsert`；不看 `seq` |
| `theme(t)` | `CanvasTheme` | 换颜色，文本图重画 |
| `fit()` | 无 | 整张画布缩进窗口（应用顶栏的「适合窗口」） |
| `select(id)` | 节点编号或 `null` | 给这张卡片描白边（应用打开它的汇报时）；`null` 去掉 |

- `opts.drag`：`true` 时能拖、能拉容器（电脑、平板）；不写或 `false` 时只看、只点（手机，D17）。
- `set(scene)` 不带 `opts`：保留上一次的主题、`drag`、`touch`。`set(scene, {})`：主题照旧，`drag`、`touch` 都回到 `false`。所以外壳每次 `set` 要么不给 `opts`，要么给全 `drag`、`touch`。
- `opts.touch`：`true` 时（手机、平板）第一次手势之前在下面显示一行操作提示。
- `CanvasTheme`：阅读页的 7 个键 `bg text muted line raise link warn`（`gui/lib/view/reader.dart` 的 `pageTheme`），另加 6 个可选键 `on panel ok attention danger tint`，取 `RappTokens` 的同名色（`panel` 取 `panel.first`；`tint` 带透明度，写成 `rgba(r,g,b,a)`）。没给的退回：`on`←`text`，`panel`←`raise`，`ok`←`link`，`attention`←`text`，`danger`←`warn`，`tint`←`raise`。
- 颜色的写法（U22 起）：不透明的写 `#rrggbb`，带透明度的写 `rgba(r,g,b,a)`（Hologram 的 `line`、`panel` 是半透明的；以前一律写成 `#rrggbb`，透明度丢了，卡片变成白底）。`tint` 照旧总写 `rgba`。
- 外观（U22，Dart `canvasTheme(tokens, CanvasLook)`，`gui/lib/canvas/canvas_pane.dart`）：再加 18 个可选键，都是字符串。没给的照下表退回，所以只给前 13 个键（老版本的应用）时画布和以前一样。
  | 键 | 含义 | 没给时 |
  | --- | --- | --- |
  | `boxes` | `solid`：容器、卡片、便签是实心的（系统的浅色、深色），页面根元素加 `.solid`；`glass`：一层薄薄的主题色，透出底下（rApp 外观；容器 6%、卡片便签 10%、在干活 14%，见 `canvas_glass_test.dart`） | `glass` |
  | `scheme` | `light` 或 `dark`：页面的 `color-scheme`，文本图按浅色还是深色画 | `dark` |
  | `font` | 正文的 font-family 列表（Terminal 给等宽的）。页面加载不了应用自带的字体（CSP 没有 `font-src`），所以只给系统里有的字体 | 系统字体 |
  | `mono` | 等宽的 font-family 列表（数值、刻度、出处小框、缩放比例） | 系统等宽字体 |
  | `radius` | 圆角，像素数 | `0` |
  | `stroke` | 框线、分隔线的宽度，像素数（Paper `2`）。时间刻度、行线平时是细线；`flat` 时也用这个宽度、实线（墨水屏上更细的线会丢） | `1` |
  | `flat` | `true`：墨水屏（Paper）。不透明、没有阴影、没有光晕、不动（在干活的底边是一条不动的线）、彩色的字加粗、选中的卡片是实心块（`text` 底、`bg` 字）；页面根元素加 `.flat` | `false` |
  | `glow` | 在干活的灯的光晕颜色；`none` 不要 | `on` |
  | `textGlow` | 所有字的 text-shadow（Terminal 的辉光）；`none` 不要 | 不要 |
  | `shadow` | 卡片、文本节点、缩放条的 box-shadow；`none` 不要（rApp 的主题都不要，系统的浅色、深色有一层浅阴影） | 不要 |
  | `panelFill` | 卡片、栏头的底，CSS background（一色，或 `linear-gradient(上, 下)`） | `panel` |
  | `raiseFill` | 在干活的卡片、被选中的卡片的底，同上 | `raise` |
  | `info` | 链接 | `link` |
  | `fault` | 出错的灯、读不出的容器的字 | `danger` |
  | `select` | 被选中（汇报打开着）的卡片的框，宽 `stroke` 的两倍 | `text` |
  | `attentionInk` | 警示色块（超限的栏头小框）上的字 | `bg` |
  | `heading` | 容器名、文本节点的标题、缩小时浮在上面的容器名、「个人」 | `on` |
  | `attentionText` | `attention` 当字用时的颜色（「等确认」）：浅色的系统橙当字只有约 2:1，字用深一点的橙 | `attention` |
  | `warnText` | `warn` 当字用时的颜色（超限的栏头、文本图画不出的说明） | `warn` |
- 外观有三种（菜单「外观」：rApp / 浅色 / 深色，存在 `gui.json` 的 `canvas_look`，所有画布一起换）：rApp 跟着应用的主题；浅色、深色是固定的两套系统配色（macOS / iOS 的系统色），和应用的主题无关。换外观、换应用的主题都只调 `theme(t)`，不重新加载页面。
- `rapp.live` 里页面读的键：`state`（必有）、`kind`、`name`、`msg`（规格），外加应用加的 3 个可选键：`word`（总览卡片第二行的状态字，即 Dart `programPart(ps)` 的文字，如「等确认」「在干活 40%」）、`app`（程序名，如 `claude`）、`device`（设备的显示名）。schema 的 `live` 不禁止多的键。有 `word` 用 `word`，没有时页面只按 `state` 退回一个状态字（预检 R11，不抄 `programPart` 的表）。
- 正在工作的卡片的排法以预检 R4 为准（56 高里 3 行：标题小字；灯、状态字、名字、`>_ <app> · <device>`、`›`；最近一句），B3 里「高度小于 68 不显示 `msg`」不再适用：最近一句总在第 3 行。状态字排在名字前面、不被截断（§10.1），名字和 `>_` 那一段放不下时省略；没有 app 也没有 device 时不写 `>_`。`aria-label` 是「进入终端：<名字>，<状态字>，<app · device>，<最近一句>」（缺的不写），完整的最近一句也在 `title` 里。

**页面到外壳**（只有导航；外壳在 `decidePolicyFor` / `shouldOverrideUrlLoading` 拦下，只认这两种，其余一律取消）：

| 导航 | 什么时候 | 写法 |
| --- | --- | --- |
| `rapp-do:open?node=<编号>` | 人点了一张卡片（历史的或正在工作的，外壳按场景里有没有 `live` 决定进终端还是看汇报）、一个 JSON Canvas 的 `file` 节点或 `link` 节点 | 卡片本身就是 `<a href="rapp-do:open?node=…">`：一次真的点击，键盘回车也行 |
| `rapp-do:place?node=<编号>&x=<整数>&y=<整数>&width=<整数>&height=<整数>` | 人在容器的标题栏上拖完、或在右下角拉完，松手时位置或大小变了 | 页面在 `pointerup` 的处理函数里同步调用 `location.assign` |

- 编号用 `encodeURIComponent` 编码（斜杠 `%2F`、空格 `%20`、中文、`:` `?` `&` `#` `+` `%` 都编码）。外壳用标准的查询参数解码（Dart `Uri.queryParameters`、Swift `URLComponents`、Kotlin `Uri.getQueryParameter`）就拿回原样的编号。参数次序固定 `node, x, y, width, height`；数是十进制整数，`x`、`y` 可以是负数。拉大小时 `width` 至少 200、`height` 至少 120；只拖动时宽高照源文件原样发回（源文件里比这小的也不改）。
- `place` 之后页面已经把容器和它里面的东西挪到新位置（乐观地）。外壳写回源文件成功后，应用照常发改动包；**写回失败时应用要再 `set` 一次原来的场景**，页面才会挪回去。
- 页面里别的链接都没有 `href`（文本节点里的 Markdown 链接也去掉），不会发出别的导航。

---

## 计划里替规格做的决定（实现照此，合并时报给用户）

- B1：页面的 API 和两种导航照上面的约定。`open` 也给 JSON Canvas 的 `file`、`link` 节点（人写的）；栏、容器、文本图、「+N」不是链接。
- B2：汇报栏（效果图 7）、手机上「画面来自 mini-mac」那一条、没有画布时的空页（效果图 5）、入口（效果图 1）都是应用原生画的（计划 C）。页面只给 `select(id)` 描白边。页面只在拿到一张**没有任何节点**的场景时写一行「这张画布上还没有图。在电脑上运行 rapp canvas add 加一个。」：只有页面知道场景是空的。
- B3：正在工作的卡片照效果图 6 加 U19：最上面一行小字是 `data.title`；第二行灯、名字（`live.name`，没有用标题）、`›`；第三行 `>_ <app> · <状态字> · <device>`（缺的部分不写，不出现「undefined」）；第四行 `msg`。卡片框不变大：高度小于 68 的卡片不显示 `msg` 那一行（这一句和四行的排法已被预检 R4 取代：56 高里排 3 行，最近一句在第 3 行）。在干活的底边有流光；等确认的白边、底色、菱形灯（`blocked`）。个人层的标记照留。
- B4：时间轴的刻度由页面画：用容器 `rapp.data.x`（或 `data.y`）的 `from`、`to`，和计划 A Task 8 同一个 `pos(t)` 公式；这根轴的两端 `lo`、`hi` 从场景里取（有另一根轴的栏时，`lo` = 那些栏的右边 + `GAP` 12，否则 `lo` = 容器左边 + `PAD` 20；`hi` = 容器右边 − `PAD` 20；纵向同理用上下边和 `LABEL` 40、`HEAD_H` 32）。常数在 `src/canvas/layout.ts` 注明「和 rust/canvas/src/derive.rs 的同名常数一致，改要一起改」。刻度最多 8 个，按本地时区对齐。刻度只是装饰，不决定任何卡片的位置。
- B5：时间都按设备的本地时区写，以场景的 `rapp.at` 为「今天」：同一天写 `HH:MM`，同一年写 `MM-DD HH:MM`，否则 `YYYY-MM-DD HH:MM`。
- B6：文本图容器的角上写「改于 <时间>」用文本图节点的 `rapp.data.modified`（Unix 秒）。计划 A 的 `Bundle` 带 `modified`（按 `files` 的键，文件的修改时间，Unix 秒，读盘时填），推导把它写进文本图节点的 `data.modified`；没有这个键时（文件不在、或包里没给）角上写文件路径 `data.path`。
- B7：容器标题旁的小框写模板的中文名：`lanes` 时间线、`board` 看板、`release` 发布就绪、`incident` 事故时间线、`risk` 风险矩阵、`metrics` 数值、`mermaid` 文本图；别的写模板名（路径取文件名、去掉 `.yaml`）。
- B8：里程碑不画成菱形（效果图 2 里那个）：页面不按种类词画不同的形状（规格反目标「为某一种图写专用的代码」）。里程碑就是一张普通卡片。
- B9：卡片第二行：有 `value` 时先写大字的数值和单位；然后是 `sub`，没有 `sub` 时写 `data.at` 的时间；最右边是出处小框：`ref.session` 写 `>_`，`ref.commit` 写 `#` 加前 7 位，`ref.file` 写「文件」，`ref.url` 写「网址」。`badge` 在右上角。颜色条按 `rapp.style.tone`（`idle` 没有色条）。
- B10：平移缩放：滚轮（触控板两指）平移；`ctrl`/`⌘` 加滚轮、Safari 的 `gesturechange`（Mac 触控板捏合）、两指捏合缩放，缩放时手指或光标下的那一点不动；在空白处或卡片上按住拖动平移，移动超过 6 像素就不再算点击；缩放范围 0.05–4；右下角的小条「− 74% + 适合」每次乘或除 1.25。视口 `user-scalable=no`，页面自己处理捏合。
- B11：适合窗口：所有节点的外框四周各留 24 像素，最大不超过 100%。窗口大小变了：人还没动过平移缩放就重新适合，动过就保持。
- B12：比例小于 0.5 时（手机上看整张），卡片只画成色块，容器标题栏和栏头的字藏起来，另在上面叠一层不随缩放变小的容器名和「N 条，最新 <时间>」（效果图 3a）。
- B13：拖动：按住容器标题栏拖、按住右下角的角拉大小；原来的位置留虚线框，提示「松手就放在这里，别的不动」；容器里的栏、卡片、文本图、推导的边跟着一起挪（拉大小时不动，等应用重新推导）。松手时数没变就不导航。`Esc` 或 `pointercancel` 放弃。拖的过程中来了改动包照常应用，不打断拖动。
- B14：打包：`build(root)` 一次出两页 `assets/pages/reader/`、`assets/pages/canvas/`；两页共用一个源码摘要（同一个 `source.sha256` 写进两个目录），`digest.mjs` 的算法不变；画布页没有字体目录。
- B15：画布页的 CSP 比阅读页少 `font-src`、`img-src`：`default-src 'none'; script-src rapp-app: file:; style-src rapp-app: file: 'unsafe-inline'; base-uri 'none'; form-action 'none'`。计划 D 的 Windows、Linux 外壳要是用别的 scheme 装页面，在计划 D 里同时改这一行和守卫测试。
- B16：人写的文本节点用阅读页的 `renderMarkdown` 画（同一份清洗），链接去掉 `href`。画布页的 CSS 不带 KaTeX 和代码高亮的样式。
- B17：主题：`Theme`、`DEFAULT_THEME`、`appearance` 从 `reader.ts` 挪进 `src/theme.ts`，阅读页和画布页共用；画布页多 6 个可选色（约定里的 `CanvasTheme`）。
- B18：产物只在 Task 1 和 Task 8 重新打包、提交。Task 2–7 只跑自己的测试文件；这几步提交后 `test/build.test.ts` 和 `pages_digest_test.dart` 是红的，Task 8 打包后变绿。原因：每个任务提交一份 1 MB 多的 `canvas.js` 会把仓库撑大。
- B19：测试的时区固定成 `Asia/Shanghai`（`vitest.config.ts` 的 `test.env.TZ`），时间的期望值按 +08:00 写。

## Review Focus

1. 编号里有 `/`、`:`、空格、中文、`?`、`&`、`#`、`+`、`%`（`key` 是人和 Host 随便写的）：`open`、`place` 的地址用标准解码拿回原样的编号，不被 `+` 当空格、不被 `&` 截断。→ Task 2 `open and place urls survive every reserved character`。
2. 在卡片上按住拖动平移、或两指捏合从一张卡片开始：松手后不应打开这张卡片。→ Task 6 `a pan that starts on a card does not open it`。
3. 记录的标题、说明、会话名里写着 HTML 或 Markdown（`<img src=x onerror=…>`、`**粗**`）：照字面显示，不变成元素。→ Task 3 `record text is text, not markup`。
4. 应用给的 `live` 只有 `state`（老版本的应用、会话还没起名字）：卡片照画，名字退回标题，不出现「undefined」「null」或多余的「 · 」。→ Task 4 `a live card with only a state`。
5. 拖着容器时来了改动包（新记录进了这个容器，或者这个容器本身被重发）：拖动不断，松手发出的 `place` 仍按按下时的位置加上移动的距离算，新进来的卡片也跟着一起挪。→ Task 7 `a patch during a drag does not drop the drag`。


## 执行前定的（预检，2026-12-14）

这些压过下面各任务里和它冲突的写法。

- R1：「+N」节点按 `rapp.record === ''` 认，不按编号结尾 `/more`（卡片编号可以以 /more 结尾）。
- R2：文本图容器按 `rapp.source.file` 认，不按 `template === 'mermaid'`；没有 `count` 时右上角不写字。
- R3：时间刻度和卡片用同一种映射（点卡片在 `[lo, hi − CARD_W]` 上，和 Rust 的 derive 一致）；`layout.ts` 加 `CARD_W`、`CARD_H`，数值照 rust/canvas/src/derive.rs。
- R4（取代 B3 的「小于 68 不显示 msg」和四行排法）：正在工作的卡片在 56 高里排 3 行：第 1 行标题小字（U19），第 2 行状态灯 + 状态词 + 名字 + `>_ app · device`（全面审阅后改：状态词在名字前、不截断，见上面的约定），第 3 行最近一句（一行，超出省略）；完整的最近一句也放进 `title`/`aria-label`。§10.1 要的「最近一句话」在卡片上看得见。
- R5：`select` 选中的节点在 `set` 之后如果还在，保留选中框。
- R6：`set(scene, opts)` 一进来先应用 `opts.theme`、`opts.drag`、`opts.touch`（Task 2 做，带一条测试）；后面的任务直接用。
- R7：Task 8 在审阅修改或 `git merge main` 之后，从它的第 1 步重新打包并重新提交 `gui/assets/pages/`，再跑测试。
- R8：加一份真推导出来的场景做测试样本（`rapp canvas show -o` 或 rust/canvas/tests/example.rs 写出的 progress.scene.canvas），一条冒烟测试用它；Task 8 的截图也用它。
- R9：「今天」从可注入的 `deps.now()` 取，不从场景的 `rapp.at` 取（改动包不带它）。
- R10：Task 6 滚轮那条测试的期望值 (640, 330) 只在新 `mount()` 之后成立；测试里先重新 mount 再测。
- R11：`liveWord` 没有 `word` 时只按 `state` 退回，不抄 Dart 的 `programPart` 表。
- R12：不用 `CSS.escape`；元素按 Map 和 `dataset.node` 找。
- R13：容器标题栏右端给「+N」留位置，不和右上角的字叠在一起。
- R14：卡片的 `data.value` 不是文字或数字时，用 `JSON.stringify` 显示。
- R15：1000 张卡片那条测试顺带断言没有读 `offsetWidth`/`offsetHeight`（可选）。
- R16：Task 2 先画一条占位的连线路径，Task 3 换成真的。
- 文字更正：Task 8 的测试文件是 9 个；`defs` 归 Task 3；Kotlin 的 `Uri.getQueryParameter` 遇到这些地址会抛错，安卓外壳要自己解码（计划 C 照此做）。

---

### Task 1: 多页打包、共用主题、画布页的骨架

**Files:**
- Modify: `gui/pages/build.mjs`（多页）、`gui/pages/test/build.test.ts`（两页都比）、`gui/pages/test/guard.test.ts`（画布页的 CSP 和 CSS）、`gui/test/pages_digest_test.dart`（两个 `source.sha256` 都核）、`gui/pubspec.yaml`（`assets/pages/reader/fonts/` 下面加一行 `    - assets/pages/canvas/`，注释改成「The built-in pages, built from gui/pages (npm run build there).」）、`gui/pages/vitest.config.ts`（`test.env: { TZ: 'Asia/Shanghai' }`）、`gui/pages/package.json`（`description` 改成「rApp's built-in pages (the reader, the canvas). …」）、`gui/pages/src/reader.ts`（改用 `src/theme.ts`）
- Create: `gui/pages/src/theme.ts`、`gui/pages/src/canvas/main.ts`、`gui/pages/src/canvas/canvas.ts`（骨架）、`gui/pages/src/canvas/types.ts`、`gui/pages/static/canvas.html`、`gui/pages/static/canvas.css`、`gui/pages/test/raw.d.ts`、`gui/pages/test/canvas-theme.test.ts`
- Create（产物）：`gui/assets/pages/canvas/{index.html,canvas.js,canvas.css,source.sha256}`；`gui/assets/pages/reader/` 重新打包

**Interfaces:**
- Produces（`src/theme.ts`）：
  - `export interface Theme { bg; text; muted; line; raise; link; warn: string }`（从 `reader.ts` 原样挪来）、`export const DEFAULT_THEME: Theme`、`export function appearance(t: Theme): NonNullable<PeleRenderOptions['appearance']>`
  - `export interface CanvasTheme extends Theme { on?: string; panel?: string; ok?: string; attention?: string; danger?: string; tint?: string }`
  - `export function applyTheme(style: CSSStyleDeclaration, t: Theme): void`：写 `--bg` 等 7 个变量（阅读页用，行为和现在的 `setTheme` 一样）
  - `export function applyCanvasTheme(style: CSSStyleDeclaration, t: CanvasTheme): void`：7 个之外再写 `--on --panel --ok --attention --danger --tint`，没给的按约定退回
- Produces（`src/canvas/types.ts`）：
  - `export type Tone = 'ok' | 'warn' | 'bad' | 'idle'`
  - `export interface Live { state: 'working' | 'blocked' | 'done' | 'error' | 'idle'; kind?: string; name?: string; msg?: string; word?: string; app?: string; device?: string }`
  - `export interface NodeExt { v: 1; role: string; frame?: string; template?: string; record?: string; key?: string; axis?: 'x' | 'y'; value?: string | number; data?: Record<string, unknown>; style?: { tone?: Tone; personal?: boolean; fresh?: boolean }; ref?: { session?: string; url?: string; file?: string; commit?: string }; live?: Live; [k: string]: unknown }`
  - `export interface CanvasNode { id: string; type: string; x: number; y: number; width: number; height: number; color?: string; text?: string; file?: string; url?: string; label?: string; rapp?: NodeExt; [k: string]: unknown }`
  - `export interface CanvasEdge { id: string; fromNode: string; toNode: string; fromSide?: Side; toSide?: Side; fromEnd?: 'none' | 'arrow'; toEnd?: 'none' | 'arrow'; color?: string; label?: string; rapp?: { v: 1; role: 'link'; record?: string; rel?: string } }`，`export type Side = 'top' | 'right' | 'bottom' | 'left'`
  - `export interface Scene { nodes: CanvasNode[]; edges: CanvasEdge[]; rapp?: { v: 1; kind: string; from?: string; at?: number; seq?: number } }`
  - `export interface Patch { v: 1; seq: number; upsert?: { nodes?: CanvasNode[]; edges?: CanvasEdge[] }; remove?: { nodes?: string[]; edges?: string[] } }`
  - `export interface SetOptions { theme?: CanvasTheme; drag?: boolean; touch?: boolean }`
  - `export interface CanvasApi { set(scene: Scene, opts?: SetOptions): void; patch(p: Patch): void; theme(t: CanvasTheme): void; fit(): void; select(id: string | null): void }`
- Produces（`src/canvas/canvas.ts`）：`export function createCanvas(document: Document, deps?: { go?: (url: string) => void }): CanvasApi`。这一步只建 DOM 骨架：`body > #stage > .world > (.frames, svg.edges, .nodes)`，`#stage` 里另有 `.labels`、`.zoom`、`.hint`（`hidden`）；`theme()` 调 `applyCanvasTheme(document.documentElement.style, t)`；其余 4 个函数 Task 2、6 填。`go` 默认 `url => document.defaultView!.location.assign(url)`。
- Produces（`src/canvas/main.ts`）：`window.rapp = createCanvas(document)`，window 上别的什么都不放（同 `src/main.ts`）。
- Produces（`build.mjs`）：`export async function build(root = join(pages, '../assets/pages')): Promise<void>`，按表 `PAGES = [{ name: 'reader', js: 'src/main.ts', css: 'static/reader.css', html: 'static/index.html', fonts: true }, { name: 'canvas', js: 'src/canvas/main.ts', css: 'static/canvas.css', html: 'static/canvas.html', fonts: false }]` 逐页：清空 `<root>/<name>/`（只清这一页的目录），出 `<name>.js`、`<name>.css`、`index.html`、`source.sha256`（同一个 `sourceDigest(pages)`）。阅读页的字体处理照旧。
- `static/canvas.html`：同阅读页的结构，`<link rel="stylesheet" href="canvas.css">`、`<script src="canvas.js" defer>`，CSP 用 B15 那一行，视口 `width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover`，`<html lang="zh-CN">`、`color-scheme dark`。
- `static/canvas.css`：这一步只写变量（13 个颜色的默认值同 `DEFAULT_THEME` 和退回规则）、`html, body` 占满不滚动、`#stage` 占满并 `touch-action: none`、`.world` `transform-origin: 0 0`。不许 `url(`、`@import`。

- [ ] **Step 1: 装依赖**：`cd gui/pages && nice -n 19 npm ci`（worktree 里还没有 `node_modules`）。
- [ ] **Step 2: 写测试**：
  - `test/build.test.ts`：`shipped` 改成 `join(pages, '../assets/pages')`；`it.each(['reader', 'canvas'])('the digest of the source is the one shipped in %s', …)`；`a build now gives the same bytes` 改成 `await build(out)` 后对 `reader`、`canvas` 两个子目录各比文件列表和每个文件的字节。
  - `test/guard.test.ts` 加 `describe('the shipped canvas loads nothing from the network')`：`assets/pages/canvas/index.html` 的 CSP 恰好等于 B15 那一行；每一段不含 `https?:`、`*`、`'unsafe-eval'`；没有内联脚本；`canvas.css` 不匹配 `url\(`、`@import`；`assets/pages/canvas/` 下没有 `fonts` 目录。
  - `gui/test/pages_digest_test.dart`：一个 `for (final page in ['reader', 'canvas'])` 生成两条测试 `'the shipped $page is built from the source in gui/pages'`，各读 `assets/pages/$page/source.sha256`。
  - `test/canvas-theme.test.ts`：`applyCanvasTheme` 给全 13 个键时 `--ok` 等于给的值；只给阅读页的 7 个键时 `--panel` 等于 `raise`、`--ok` 等于 `link`、`--danger` 等于 `warn`、`--on` 等于 `text`；`applyTheme` 只写 7 个（`--ok` 是空串）；`createCanvas(document)` 之后 `#stage .world .frames`、`#stage .world svg.edges`、`#stage .world .nodes`、`#stage .labels`、`#stage .zoom` 都在。
  - `test/raw.d.ts`：`declare module '*?raw' { const text: string; export default text }`（后面的测试用 `?raw` 读 schema 目录的样例）。
- [ ] **Step 3:** `nice -n 19 npx vitest run test/canvas-theme.test.ts test/build.test.ts test/guard.test.ts`：预期失败（没有 `theme.ts`、没有 canvas 目录）。
- [ ] **Step 4:** 实现上面的文件；`reader.ts` 删掉自己的 `Theme`、`DEFAULT_THEME`、`appearance`、`COLOURS`，改从 `./theme` 引，`setTheme` 里改调 `applyTheme`；`Theme` 仍从 `reader.ts` 再导出一次（`export type { Theme } from './theme'`），别处的引用不用改。
- [ ] **Step 5:** `nice -n 19 npm run build`；`nice -n 19 npx vitest run`（全部，含阅读页原有的测试）全过；`nice -n 19 npm run typecheck` 无错。
- [ ] **Step 6:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/pages_digest_test.dart`：两条都过。
- [ ] **Step 7:** 提交 `feat(pages): 画布页的骨架，打包改成多页`（源码、两页的产物、`pubspec.yaml`、Dart 测试）。

### Task 2: 场景的存放、`set`/`patch`、两种导航地址

**Files:**
- Create: `gui/pages/src/canvas/urls.ts`、`gui/pages/src/canvas/store.ts`、`gui/pages/test/canvas-helpers.ts`、`gui/pages/test/canvas-urls.test.ts`、`gui/pages/test/canvas-store.test.ts`
- Modify: `gui/pages/src/canvas/canvas.ts`

**Interfaces:**
- Consumes: Task 1 的类型和骨架。
- Produces（`urls.ts`）：
  - `export function openUrl(id: string): string` → `'rapp-do:open?node=' + encodeURIComponent(id)`
  - `export function placeUrl(id: string, r: { x: number; y: number; width: number; height: number }): string` → `rapp-do:place?node=<enc>&x=<n>&y=<n>&width=<n>&height=<n>`，4 个数都 `Math.round`
- Produces（`store.ts`）：`export class Store`：`nodes: Map<string, CanvasNode>`（按场景次序）、`edges: Map<string, CanvasEdge>`；`members(frameId): string[]`（`rapp.frame` 等于它的节点）；`edgesOf(nodeId): string[]`；`set(scene)`；`apply(p: Patch): { nodes: string[]; edges: string[]; frames: Set<string> }`（回被换、加、去掉的编号，和要重画装饰的容器：被 upsert 或 remove 的容器本身、被 upsert 或 remove 的节点所属的容器）。
- Produces（`canvas.ts`）：`set`、`patch` 真正工作；每个节点一个元素，带 `data-node=<编号>`，`style.left/top/width/height` 用场景的整数（`px`）；容器（`type: "group"`）进 `.frames`，别的进 `.nodes`；边是 `svg.edges` 里的 `g.edge[data-edge]`。这一步节点的内容先用 `textContent = node.label ?? node.text ?? ''` 占位，卡片（`rapp.role === 'card'` 且不是 `/more`）是 `a.card[href=openUrl(id)]`，Task 3 换成真正的画法（`drawNode`）。`patch`：先 `remove.edges`、`remove.nodes`，再 `upsert.nodes`（已有的元素用 `replaceWith` 原地换掉，保持层里的次序；新的追加到层末尾），再 `upsert.edges`；然后重画所有端点被动过的边。
- Produces（`test/canvas-helpers.ts`）：`exampleScene(): Scene`（`progress.scene.canvas?raw` 解析后的深拷贝）、`examplePatch(): Patch`、`mount(opts?: SetOptions & { width?: number; height?: number }): { api: CanvasApi; go: Mock; stage: HTMLElement }`（`document.body` 清空后 `createCanvas(document, { go })`，给 `#stage` 定义 `clientWidth`、`clientHeight`，默认 1000×800，再 `set(exampleScene(), opts)`）、`bigScene(frames: number, cards: number): Scene`（每个容器 1000×800 竖着排开，卡片 `<f>/r/<i>`，200×56）、`el(id): HTMLElement | null`（`[data-node="<CSS.escape(id)>"]`）、`pointer(type, target, init)`（`new PointerEvent`，jsdom 没有时退回带 `pointerId`、`pointerType`、`isPrimary` 的 `MouseEvent`）、`viewOf(): { x: number; y: number; scale: number }`（解析 `.world` 的 `transform`）。

- [ ] **Step 1: 写测试** `test/canvas-urls.test.ts`：
  - `open and place urls survive every reserved character`：`id = 'c2/k/item:RAPP 1/中文?&#+%'` → `openUrl(id) === 'rapp-do:open?node=c2%2Fk%2Fitem%3ARAPP%201%2F%E4%B8%AD%E6%96%87%3F%26%23%2B%25'`；`new URL(openUrl(id)).searchParams.get('node') === id`；`placeUrl(id, {x: -40, y: 360.4, width: 1000, height: 330})` 的 `searchParams` 依次是 `node, x, y, width, height`，值 `id, '-40', '360', '1000', '330'`。
  - `place of a frame named with a slash and 中文`：`placeUrl('c/画布 1', {x: 0, y: 0, width: 960, height: 300}) === 'rapp-do:place?node=c%2F%E7%94%BB%E5%B8%83%201&x=0&y=0&width=960&height=300'`。
- [ ] **Step 2: 写测试** `test/canvas-store.test.ts`（用 `mount()`）：
  - `set draws one element per node`：样例场景 → `[data-node]` 15 个，编号集合等于场景的；`.frames > [data-node]` 是 `c1`、`c2`；`a.card` 5 个，`c2/k/item:RAPP-261213-01` 的 `href` 是 `openUrl` 的结果；`c1` 的 `style.left/top/width/height` 是 `0px/0px/960px/300px`；`g.edge[data-edge="c2/l/250068177-1797160200-01"]` 1 个。
  - `patch replaces the named nodes and leaves the rest alone`：记下全部元素，应用 `examplePatch()` → 3 个点名的元素是新对象，`c2/k/item:RAPP-261213-01` 的 `left` 是 `500px`；其余 12 个元素 `toBe` 原来的对象；DOM 里的次序不变；那条边的 `path` 的 `d` 变了（端点挪了）。
  - `patch adds and removes`：`upsert` 一张新卡片 `c2/k/new` → 多一个 `a.card`，在 `.nodes` 末尾；`remove: {nodes: ['c2/k/item:RAPP-261213-02'], edges: ['c2/l/250068177-1797160200-01']}` → 那张卡片和那条边都没了；只 `remove` 卡片不 `remove` 边 → 边也不画（缺一端的边不画）。
  - `unknown keys and roles do not break it`：节点带 `"x-foo": {}`、`rapp.role: "gizmo"` → 照画成一个 `[data-node]`（普通文字），不抛错。
  - `a thousand cards: set reads no layout, a patch touches one card`：`bigScene(5, 200)` → `a.card` 1000 个；`set` 期间 `Element.prototype.getBoundingClientRect` 的调用次数是 0（`vi.spyOn`）；之后 upsert 一张卡片，用 `MutationObserver({subtree: true, childList: true, attributes: true})` 收集变动：涉及的 `a.card` 只有被换掉的旧元素和它的新元素。
  - `set again keeps nothing of the old scene`：再 `set` 一份只有 `t1` 的场景 → `[data-node]` 只剩 1 个、`g.edge` 0 个。
- [ ] **Step 3:** `nice -n 19 npx vitest run test/canvas-urls.test.ts test/canvas-store.test.ts` 失败。
- [ ] **Step 4:** 实现。点击不在每个元素上挂监听（Task 6 在 `#stage` 上统一处理）。
- [ ] **Step 5:** 这两个文件和 `test/canvas-theme.test.ts` 全过；`nice -n 19 npm run typecheck` 无错。
- [ ] **Step 6:** 提交 `feat(pages): 画布页的 set、patch 和导航地址`（不重新打包，B18）。

### Task 3: 按角色画：容器、栏、卡片、人写的节点、连线

**Files:**
- Create: `gui/pages/src/canvas/draw.ts`、`gui/pages/src/canvas/time.ts`、`gui/pages/src/canvas/words.ts`、`gui/pages/src/canvas/layout.ts`、`gui/pages/test/canvas-draw.test.ts`、`gui/pages/test/canvas-time.test.ts`
- Modify: `gui/pages/src/canvas/canvas.ts`（用 `drawNode`、`drawFrame`、`drawEdge`；空场景那一行）、`gui/pages/static/canvas.css`

**Interfaces:**
- Consumes: Task 2 的 `Store`、`openUrl`；`renderMarkdown`（`src/render.ts`）。
- Produces（`layout.ts`）：`export const PAD = 20, LABEL = 40, HEAD_H = 32, GAP = 12`（注释：和 `rust/canvas/src/derive.rs` 一致）；`export function timeSpan(frame: CanvasNode, lanes: CanvasNode[], axis: 'x' | 'y'): { lo: number; hi: number } `（B4，坐标相对画布原点）；`export function pos(t: number, from: number, to: number, lo: number, hi: number): number`（`lo + Math.floor((clamp(t, from, to) - from) * (hi - lo) / (to - from))`，`to <= from` 时回 `lo`）。
- Produces（`time.ts`）：`export function localTime(t: number, ref: number): string`（B5）；`export function ticks(from: number, to: number): { at: number; label: string }[]`：步长取 `[1h, 3h, 6h, 12h, 1d, 2d, 7d, 14d, 1 个月, 3 个月]` 里第一个使 `(to - from) / 步长 <= 8` 的；刻度是 `[from, to]` 里按本地时间对齐到步长的时刻（小时步长对齐到本地 0 点起的整倍数，天对齐到 0 点，7 天对齐到星期一，月对齐到 1 号）；标签：步长小于 1 天时，第一个刻度和换了日期的刻度写 `MM-DD HH:MM`、其余 `HH:MM`；1 天到 14 天写 `MM-DD`；月写 `YYYY-MM`。
- Produces（`words.ts`）：`export function templateName(t: string): string`（B7）；`export function cornerText(frame: CanvasNode, diagram: CanvasNode | undefined, ref: number): string`：有 `data.error` 回 `''`；模板是 `mermaid` 时 `diagram?.rapp?.data?.modified` 是数就「改于 <localTime>」，否则 `diagram?.rapp?.data?.path ?? ''`；否则「<count> 条」，有 `latest` 时加「，最新 <localTime>」。
- Produces（`draw.ts`）：
  - `export interface DrawCtx { document: Document; ref: number /* scene.rapp.at，没有就是现在 */; drag: boolean }`
  - `export function drawFrame(frame: CanvasNode, lanes: CanvasNode[], diagram: CanvasNode | undefined, ctx: DrawCtx): HTMLElement`：`div.frame[data-node]`，里面 `.fh`（`ctx.drag` 时先有 `span.grip` ⠿，再 `span.lb` 标签、`span.chip` 模板名、`span.corner` 角上的字），`.deco`（时间刻度 `.tickline` + `.tick`；纵轴栏之间的 `.rowline`，从第 2 栏起在栏的上边；横轴栏之间的 `.coldiv`，从第 2 栏起在栏的左边；位置都相对容器），有 `data.error` 时 `.ferr` 写它；`ctx.drag` 时末尾一个 `.handle`。`frame.color` 是预设色或十六进制时给边框上色。
  - `export function drawNode(node: CanvasNode, ctx: DrawCtx): HTMLElement`：按 `rapp.role`：
    - `lane`：`div.lane.x` 或 `div.lane.y`；`.lb` 是 `data.label`，`.n` 是 `count`，有 `limit` 时「count / limit」；纵轴栏的 `.n` 后加「 条」；`count > limit` 或 `style.tone === 'bad'` 时加 class `over` 和 `span.ov`「超了 <count − limit> 张」（没有 `limit` 时只变色、不写 `.ov`）。
    - `card`，编号以 `/more` 结尾：`div.card.more`，字是 `data.title`（「+N」），不是链接。
    - `card`，有 `rapp.live`：交给 Task 4 的 `drawLive`（这一步先当历史的卡片画）。
    - `card`：`a.card[href=openUrl(id)]`，`aria-label` 是「看汇报：<title>」；有 `style.tone` 且不是 `idle` 时 `div.tone.<tone>`；`style.personal` 时 class `personal`、`div.ear`、`div.pc`「个人」；`data.badge` 时 `div.bd`；`div.t` 是 `data.title`；`div.s` 按 B9（`span.v` 数值、`span.u` 单位、`span.sub`、`span.lk > span` 出处）。
    - `diagram`：这一步先放 `pre > code` 源码，Task 5 换成 Pele。
    - 没有 `rapp`（人写的）：`type: "text"` → `div.tnode`，`innerHTML = renderMarkdown(text)`，再去掉里面所有 `a` 的 `href`；`type: "file"` → `a.fnode[href=openUrl(id)]`，写 `span.w`「文件」和路径；`type: "link"` → `a.lnode[href=openUrl(id)]`，写 `span.w`「网址」和网址文字；`color` 给边框上色。
    - 别的角色、别的类型：`div.tnode`，`textContent` 是 `text ?? label ?? ''`。
    - 记录来的字一律 `textContent`，不拼 HTML。
  - `export function drawEdge(e: CanvasEdge, from: CanvasNode, to: CanvasNode, document: Document): SVGGElement`：`g.edge[data-edge]`，`path` 从 `from` 的 `fromSide` 边中点到 `to` 的 `toSide` 边中点（没写边时按两个中心的相对位置取：横向差大取左右，否则上下），三次贝塞尔，两个控制点沿各自的边向外 60；`toEnd` 不写或 `arrow` 时 `marker-end="url(#arrow)"`，`fromEnd: "arrow"` 时 `marker-start`（箭头的 `marker` 定义放在 `svg.edges` 的 `defs` 里，Task 1 的骨架加上）；有 `label` 时中点一个 `text`；推导的边（`rapp.role === 'link'`）加 class `derived`。
- `canvas.ts`：场景没有节点时 `#stage` 里显示 `div.empty`「这张画布上还没有图。在电脑上运行 rapp canvas add 加一个。」，有节点时藏起来。容器装饰在 `Store.apply` 回的 `frames` 上重画（只换 `.fh .corner` 和 `.deco`，容器元素本身没被点名时保持原来的对象）。
- `canvas.css`：照 `mock.css` 的 `.frame .fh .chip .corner .grip .lane(=.colh/.lanehead) .over .ov .card .t .s .lk .bd .tone .personal .ear .pc .tnode .tick .tickline .rowline .coldiv` 写，颜色全用 Task 1 的变量（`.tone.ok` 用 `--ok`，`.tone.bad` 用 `--danger`，`.tone.warn` 和 `.over` 用 `--warn`，卡片底色 `--panel`）；JSON Canvas 预设色 1–6 依次是 `--danger`、`--warn`、`#e0c341`、`--ok`、`#4fc1c9`、`#a882ff`。字体用系统字体，同阅读页的 `--font`。

- [ ] **Step 1: 写测试** `test/canvas-time.test.ts`（时区是 `Asia/Shanghai`，B19）：
  - `local times against the scene's day`：`ref = 1797164000`（12-13 20:13）：`localTime(1797157200, ref) === '18:20'`；`localTime(1797120000 - 86400, ref) === '12-12 08:00'`；`localTime(1765000000, ref)` 以 `'2025-'` 开头。
  - `ticks of a day`：`ticks(1797120000, 1797206400)` 的 `label` 依次是 `['12-13 09:00', '12:00', '15:00', '18:00', '21:00', '12-14 00:00', '03:00', '06:00']`，第一个 `at` 是 `1797123600`。
  - `ticks of longer spans`：30 天的跨度步长是 7 天、标签都是 `MM-DD`、每个刻度是本地星期一 0 点；400 天的跨度步长是 3 个月，标签形如 `2026-04`。
  - `pos`：`pos(1797123600, 1797120000, 1797206400, 152, 940) === 184`；`t` 早于 `from` 时是 `lo`、晚于 `to` 时是 `hi`。
  - `corner texts`：样例的 `c1` → `'3 条，最新 18:20'`；`c2` → `'2 条，最新 20:06'`；`data: {count: 0}` → `'0 条'`；模板 `mermaid`、文本图节点 `data: {path: 'docs/arch.mmd'}` → `'docs/arch.mmd'`，加 `modified: 1797150000` → `'改于 16:20'`；有 `data.error` → `''`。
  - `template names`：`lanes` → 时间线，`board` → 看板，`mermaid` → 文本图，`templates/my-board.yaml` → `my-board`，`weird` → `weird`。
- [ ] **Step 2: 写测试** `test/canvas-draw.test.ts`（`mount()`，样例场景）：
  - `frames have a header`：`c1` 的 `.fh .lb` 是「谁在何时交付」、`.chip` 是「时间线」、`.corner` 是「3 条，最新 18:20」；`c2` 的 `.chip` 是「看板」；没给 `drag` 时没有 `.grip`、没有 `.handle`。
  - `time ticks and lane lines`：`c1 .deco .tick` 8 个，第一个的文字「12-13 09:00」、`style.left` 是 `184px`，最后一个「06:00」、`874px`；`c1 .rowline` 2 条，`top` 是 `120px`、`200px`；`c2 .coldiv` 3 条，`left` 是 `240px`、`480px`、`720px`；`c2` 没有 `.tick`。
  - `lane heads count and limit`：`c2/x/doing` 的 `.lb`「进行中」、`.n`「1 / 3」、没有 `over`；`c1/y/你` 的 `.n`「1 条」；patch 把 `c2/x/doing` 换成 `count: 4, limit: 3`、`style: {tone: 'bad'}`、`color: '1'` → class `over`、`.ov`「超了 1 张」、`.n`「4 / 3」。
  - `historic cards`：`c2/k/item:RAPP-261213-01` 的 `.t`「中心服务加 gather」、`.s .sub`「Mac 上的 Host」、`.bd`「High」、`aria-label`「看汇报：中心服务加 gather」；`c1/r/462920235-1797153600-01` 有 `.tone.ok`、`.bd`「delivery」，`.lk span` 依次「>_」「#3cf4f28」；样例的 `data` 没有 `at`（手写的），所以没有 `.sub`；patch 给它加 `data.at: 1797153600` 后 `.s .sub` 是「17:20」（没有 `sub` 写时间）；`c2/k/item:RAPP-261213-02` 没有 `.tone`。
  - `value, unit and every ref`：一张 `data: {title: '主干的测试', value: 97.5, unit: '%', sub: '目标 99'}`、`ref: {session, commit, file, url}` 的卡片 → `.v`「97.5」、`.u`「%」、`.sub`「目标 99」、`.lk span` 4 个依次「>_」「#」加 7 位、「文件」「网址」。
  - `personal cards are marked`：`style: {personal: true}` 的卡片有 class `personal`、`.ear`、`.pc`「个人」；别的卡片没有。
  - `the +N card is not a link`：`c1/more`（`data: {title: '+3', more: 3}`）→ `div.card.more`，文字「+3」，没有 `href`。
  - `human nodes`：`t1` → `.tnode h2` 的文字「0.16」；文本里的 `[x](https://e.test)` 画出来的 `a` 没有 `href`；`{type: 'file', file: 'docs/a.md'}` → `a.fnode`，`href` 是 `openUrl`；`{type: 'link', url: 'https://e.test'}` → `a.lnode`。
  - `edges`：推导的那条 `g.edge.derived` 的 `path` 有 `marker-end`、`text` 是「depends」；加一条人画的 `{id: 'e1', fromNode: 't1', toNode: 'c1', toEnd: 'none'}` → 没有 `marker-end`、没有 `derived`；`toNode` 不存在的边不画。
  - `record text is text, not markup`：卡片标题 `<img src=x onerror="alert(1)">**粗**`、`sub` `<b>x</b>` → 卡片里没有 `img`、`b` 元素，`.t` 的 `textContent` 原样。
  - `an error frame says why`：容器 `data: {count: 0, error: '没有叫 nope 的模板'}` → `.ferr` 是这句、`.corner` 为空。
  - `an empty scene says so`：`set({nodes: [], edges: []})` → `.empty` 可见、文字含「还没有图」；再 `set` 样例 → `.empty` 藏起来。
  - `frame decoration follows its lanes`：patch 去掉 `c1/y/你` → `c1 .rowline` 剩 1 条，`c1` 元素还是原来的对象。
- [ ] **Step 3:** `nice -n 19 npx vitest run test/canvas-time.test.ts test/canvas-draw.test.ts` 失败。
- [ ] **Step 4:** 实现。
- [ ] **Step 5:** `nice -n 19 npx vitest run test/canvas-*.test.ts` 全过；typecheck 无错。
- [ ] **Step 6:** 提交 `feat(pages): 画布页按角色画容器、栏、卡片和连线`。

### Task 4: 正在工作的卡片（§10.1、U19）

**Files:**
- Create: `gui/pages/src/canvas/live.ts`、`gui/pages/test/canvas-live.test.ts`
- Modify: `gui/pages/src/canvas/draw.ts`（`card` 带 `live` 时调 `drawLive`）、`gui/pages/src/canvas/words.ts`、`gui/pages/static/canvas.css`

**Interfaces:**
- Consumes: Task 3 的 `DrawCtx`、`openUrl`。
- Produces（`words.ts`）：`export function liveWord(l: Live): string`：有非空的 `word` 回它；否则 `blocked` 按 `kind`：`permission` 等确认、`question` 在提问、`auth` 要登录、别的在等你；`working` 在干活；`error` 出错；`done` 完成；`idle` 空闲；不认识的 `state` 在干活（同 Dart `programPart`，`gui/lib/ui/card_lines.dart`）。`export function lampOf(state: string): 'on' | 'wait' | 'idle' | 'err'`：`working` on、`blocked` wait、`error` err、其余 idle。
- Produces（`live.ts`）：`export function drawLive(card: CanvasNode, ctx: DrawCtx): HTMLAnchorElement`：`a.card.live[href=openUrl(id)]`（`blocked` 再加 class `blocked`；高度小于 68 加 class `short`；个人层照加 `personal`、`.ear`、`.pc`）；子元素依次：`div.lt` 小字标题（`data.title`）；`div.t`：`span.lamp.<lampOf>`、`span.nm`（`live.name`，空就用 `data.title`）、`span.go`「›」；`div.s`：`>_ ` 后接 `[app, 状态字, device]` 里非空的，用「 · 」连，`blocked` 时状态字包在 `span.att` 里；`div.m`：`msg`（空就不放这个元素）；`working` 时末尾 `div.flow`。`aria-label`：「进入终端：<名字>，<状态字>」。没有色条（`.tone`）。
- `canvas.css`：`.card.live`（底色 `--raise`、边框 `--text`）、`.card.live.blocked`（边框 `--attention`，底色叠 `--tint`）、`.lamp.on/.wait/.idle/.err`（照 `mock.css`；`err` 用 `--danger`）、`.lt`（10.5px，`--muted`）、`.att`（`--attention`）、`.flow`（2px 底边流光，`@keyframes` 左右移动；`prefers-reduced-motion` 时不动）、`.card.short .m { display: none }`。

- [ ] **Step 1: 写测试** `test/canvas-live.test.ts`：
  - `a working card looks like the overview card`：patch `c2/k/item:RAPP-261213-01`（高 64，加高到 70 再测一次 `msg`）`live: {state: 'working', name: 'canvas-derive', msg: '在跑 cargo test，过了 212 条', app: 'claude', device: 'mini-mac', word: '在干活 40%'}` → `a.card.live`，`left/top/width/height` 和原来一样；`.lt`「中心服务加 gather」；`.t .lamp.on`、`.nm`「canvas-derive」、`.go`「›」；`.s` 的 `textContent`「>_ claude · 在干活 40% · mini-mac」；高 70 时 `.m` 是那句话，高 64 时有 class `short`；有 `.flow`；`href` 仍是 `openUrl(id)`；`aria-label`「进入终端：canvas-derive，在干活 40%」；没有 `.tone`、没有 `.bd`。
  - `a blocked card asks for you`：`{state: 'blocked', kind: 'permission', name: 'canvas-page', app: 'codex', device: 'MacBook'}`（不给 `word`）→ class `blocked`、`.lamp.wait`、`.s .att`「等确认」、没有 `.flow`；`kind: 'question'` →「在提问」，`kind: 'auth'` →「要登录」，没有 `kind` →「在等你」。
  - `state words without word`：`liveWord` 对 `working`、`error`、`done`、`idle`、`zzz` 依次是在干活、出错、完成、空闲、在干活；`lampOf('error') === 'err'`。
  - `a live card with only a state`：`live: {state: 'idle'}` → `.nm` 是标题、`.s` 的 `textContent` 恰好是「>_ 空闲」、没有 `.m`；整张卡片的 `textContent` 不含 `undefined`、`null`、`· ·`。
  - `live comes and goes without moving`：先 patch 加 `live`，再 patch 去掉 `live`（会话结束，验收 13）→ 又是历史的卡片（没有 `.live`，有原来的 `.bd`「High」），4 个数一直不变；别的卡片元素 `toBe` 原来的对象。
  - `personal live card keeps its mark`：`style.personal` 加 `live` → 有 `.pc`「个人」。
- [ ] **Step 2:** `nice -n 19 npx vitest run test/canvas-live.test.ts` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `nice -n 19 npx vitest run test/canvas-*.test.ts` 全过；typecheck 无错。
- [ ] **Step 5:** 提交 `feat(pages): 画布页的会话卡片`。

### Task 5: 文本图（Pele）和换主题

**Files:**
- Create: `gui/pages/src/canvas/diagram.ts`、`gui/pages/test/canvas-diagram.test.ts`
- Modify: `gui/pages/src/canvas/draw.ts`（`diagram` 调 `drawDiagram`）、`gui/pages/src/canvas/canvas.ts`（`theme()` 和 `set(…, {theme})` 之后重画所有文本图）、`gui/pages/static/canvas.css`

**Interfaces:**
- Consumes: `renderPeleSvg`（`src/pele-renderer.ts`）、Task 1 的 `appearance`、`CanvasTheme`。
- Produces（`diagram.ts`）：`export function drawDiagram(node: CanvasNode, theme: CanvasTheme, document: Document): HTMLElement`：`div.diagram[data-node]`；源码取 `rapp.data.source`（不是字符串时取 `text` 去掉 Mermaid 围栏）；`renderPeleSvg(source, { maxWidth: node.width, appearance: appearance(theme) })` 的结果放进去，SVG 按节点的框等比缩放（CSS `max-width: 100%; max-height: 100%`）；抛错时放 `pre > code`（源码）和 `p.diagram-error`「图画不出来：<错误的话>」，同阅读页。
- `draw.ts`：`DrawCtx` 加 `theme: CanvasTheme`（当前主题），`diagram` 角色调 `drawDiagram(node, ctx.theme, ctx.document)`。
- `canvas.ts`：记住当前主题；`theme(t)` 先 `applyCanvasTheme`，再把每个 `div.diagram` 用 `drawDiagram` 原地换掉；别的元素不动。

- [ ] **Step 1: 写测试** `test/canvas-diagram.test.ts`（`vi.mock('../src/pele-renderer', { spy: true })`；`beforeAll` 里 `HTMLCanvasElement.prototype.getContext` 回 `null`，同 `pele-renderer.test.ts`）：
  - `a diagram frame shows the drawing`：场景加一个容器 `d1`（模板 `mermaid`）和 `d1/d`（`rapp: {v: 1, role: 'diagram', frame: 'd1', data: {format: 'mermaid', path: 'docs/arch.mmd', source: 'flowchart LR\n A[源系统] --> B[Host]'}}`，300×600）→ `.diagram svg` 在、文字含「源系统」；`renderPeleSvg` 收到的 `maxWidth` 是 300、`appearance.themeVariables.background` 是主题的 `bg`；`d1` 的 `.chip`「文本图」、`.corner`「docs/arch.mmd」。
  - `diagram falls back to source text on render error`：`vi.mocked(renderPeleSvg).mockImplementationOnce(() => { throw new Error('坏了') })` → `.diagram pre code` 的文字是源码、`.diagram-error` 是「图画不出来：坏了」。
  - `a patch with new source redraws only the diagram`：patch `d1/d` 的 `source` 改成别的 → `renderPeleSvg` 多调一次、收到新源码；卡片元素 `toBe` 原来的对象（验收 6 的页面一半）。
  - `theme changes colours and redraws diagrams`：`api.theme({...t, bg: '#000001'})` → `document.documentElement.style.getPropertyValue('--bg') === '#000001'`；`renderPeleSvg` 最后一次收到的 `background` 是 `#000001`；卡片元素 `toBe` 原来的对象。
- [ ] **Step 2:** `nice -n 19 npx vitest run test/canvas-diagram.test.ts` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `nice -n 19 npx vitest run test/canvas-*.test.ts` 全过；typecheck 无错。
- [ ] **Step 5:** 提交 `feat(pages): 画布页的文本图和换主题`。

### Task 6: 平移、缩放、适合窗口、手机上缩小时的容器名、选中

**Files:**
- Create: `gui/pages/src/canvas/view.ts`、`gui/pages/test/canvas-view.test.ts`
- Modify: `gui/pages/src/canvas/canvas.ts`（`fit`、`select`、点击的处理、`.labels`、`.zoom`、`.hint`）、`gui/pages/static/canvas.css`

**Interfaces:**
- Consumes: Task 2 的 `Store`；Task 3 的 `cornerText`。
- Produces（`view.ts`）：
  - `export const MIN_SCALE = 0.05, MAX_SCALE = 4, STEP = 1.25, LOD_BELOW = 0.5, PAN_SLOP = 6, FIT_MARGIN = 24`
  - `export interface View { x: number; y: number; scale: number }`（屏幕坐标 = `x + 世界坐标 * scale`）
  - `export function fitView(bounds: { x: number; y: number; width: number; height: number }, w: number, h: number): View`：`scale = clamp(min((w − 48) / bw, (h − 48) / bh, 1), MIN_SCALE, MAX_SCALE)`，居中；`bounds` 空（宽或高是 0）时回 `{x: 0, y: 0, scale: 1}`
  - `export function zoomAt(v: View, factor: number, sx: number, sy: number): View`：新的 `scale` 夹在范围里，`(sx, sy)` 下的世界坐标不变
  - `export function createView(stage: HTMLElement, world: HTMLElement, onChange: (v: View) => void): { get(): View; set(v: View): void; touched(): boolean; fitTo(bounds): void }`：在 `stage` 上挂 `wheel`（`passive: false`；`ctrlKey` 或 `metaKey` 时 `zoomAt(v, Math.exp(-deltaY * 0.01), …)`，否则平移 `-deltaX, -deltaY`；`deltaMode === 1` 乘 16）、`gesturestart/gesturechange`（Safari，按 `e.scale` 的比值缩放，`preventDefault`）、`pointerdown/move/up/cancel`（一指：移动超过 `PAN_SLOP` 后平移；两指：按两指距离的比值缩放、以中点为准；拖动容器的指针由 Task 7 接走，这里不管）。每次变化写 `world.style.transform = translate(<x>px, <y>px) scale(<s>)`，`stage` 的 class `lod` 在 `scale < LOD_BELOW` 时有；`touched()` 在人第一次平移或缩放后为真。
- `canvas.ts`：
  - `set`：第一次、或 `scene.rapp.from` 变了，就 `fitTo(所有节点的外框)`；`fit()` 同样。`window` 的 `resize`：`!touched()` 时重新适合，否则保持。
  - 点击：`#stage` 上一个捕获阶段的 `click` 监听：刚刚发生过平移或捏合（这一次按下以后移动超过 `PAN_SLOP`）时 `preventDefault()` 并 `stopPropagation()`；否则不管，让 `a.card` 自己导航。
  - `.zoom`：4 个 `button`：「−」「<百分比>%」（`Math.round(scale * 100)`，点了不做事）「+」「适合」；「−」「+」以 `stage` 中心 `zoomAt` 除或乘 `STEP`，「适合」等于 `fit()`。
  - `.labels`（B12）：`lod` 时每个容器一个 `div.flabel`（`div.a` 标签、`div.b` 角上的字），`left = v.x + f.x * s`、`top = v.y + f.y * s`、`maxWidth = f.width * s`；不是 `lod` 时清空。随每次视图变化和 `patch` 更新。
  - `.hint`：`opts.touch` 时显示两行「两指张开放大，拖动平移」「点卡片看汇报；正在干活的卡片点了进终端」，人第一次平移或缩放后藏起来，之后的 `set` 不再显示。
  - `select(id)`：给这个元素加 class `picked`（白边），别的去掉；`patch` 换掉这个元素后新元素照样有 `picked`；`null` 去掉。
- `canvas.css`：`.lod` 下藏 `.fh`、`.card > *`、`.lane`、`.tick`、`.tnode > *`（`visibility: hidden`，卡片按色条的颜色留色块）；`.flabel`（11px 和 10px，底色 `--panel`）；`.zoom`、`.hint` 照 `mock.js`/`mock.css`；`.picked`（2px `--attention` 边框）；`.zoom` 和 `.hint` 离下边至少 `env(safe-area-inset-bottom)`。

- [ ] **Step 1: 写测试** `test/canvas-view.test.ts`：
  - `set fits the whole canvas`：`mount()`（1000×800）→ `viewOf()` 的 `scale ≈ 0.74375`、`x ≈ 24`、`y ≈ 154.5625`（`toBeCloseTo(…, 4)`）；`.zoom` 的百分比按钮「74%」；没有 `lod`。
  - `a phone sees labels over a small canvas`：`mount({width: 390, height: 700, touch: true})` → `scale ≈ 0.2671875`、`#stage` 有 `lod`；`.flabel` 2 个，第二个 `.a`「0.16 的工作项」、`.b`「2 条，最新 20:06」、`top ≈ 352.671875px`、`left` `24px`；`.hint` 可见、含「两指张开放大」。
  - `wheel pans, ctrl-wheel zooms about the pointer`：`wheel` `{deltaX: 30, deltaY: 50}` → `x`、`y` 各减 30、50，`scale` 不变；`{deltaY: -100, ctrlKey: true, clientX: 500, clientY: 400}` → `scale` 变大，`((500 − x) / scale, (400 − y) / scale)` 前后相同（都是 `(640, 330)`）；事件被 `preventDefault`。
  - `Safari pinch zooms`：`gesturestart` 后 `gesturechange`（`scale: 2`、`clientX/Y` 在中心）→ `scale` 翻倍。
  - `two fingers pinch`：两个 `pointerdown`（`pointerType: 'touch'`，距离 100）后一个 `pointermove` 让距离变成 200 → `scale` 翻倍；之后 `.hint` 藏起来。
  - `zoom buttons`：点「+」→「93%」；点「适合」→ 回到「74%」；缩放夹在 `[0.05, 4]`：连点「+」20 次后 `scale` 是 4。
  - `a pan that starts on a card does not open it`：在 `c2/k/item:RAPP-261213-01` 上 `pointerdown`（10, 10），`pointermove` 到（40, 40），`pointerup`，再在这张卡片上派发 `click`（`cancelable`）→ `defaultPrevented === true`；不移动的一次按下、抬起、点击 → `defaultPrevented === false`；两指捏合以后的 `click` 也被拦下。
  - `resize refits until the person moves`：改 `clientWidth` 为 2000 后派发 `resize` → `scale` 是 1；平移一次后再改尺寸、派发 `resize` → 视图不变。
  - `set again keeps the view for the same canvas`：平移后 `set`（同一个 `rapp.from`）→ 视图不变；`rapp.from` 换了 → 重新适合。
  - `select marks one card and survives a patch`：`select('c2/k/item:RAPP-261213-01')` → 它有 `picked`；`examplePatch()` 换掉它以后新元素仍有 `picked`；`select(null)` → 没有 `picked`。
  - `fitView and zoomAt`：`fitView({x: 0, y: 0, width: 0, height: 0}, 100, 100)` 是 `{x: 0, y: 0, scale: 1}`；`zoomAt` 把 `scale` 夹在 `[0.05, 4]`。
- [ ] **Step 2:** `nice -n 19 npx vitest run test/canvas-view.test.ts` 失败。
- [ ] **Step 3:** 实现。指针用 `stage.setPointerCapture?.(id)`（jsdom 可能没有）；`world` 只在手势进行中加 `will-change: transform`。
- [ ] **Step 4:** `nice -n 19 npx vitest run test/canvas-*.test.ts` 全过；typecheck 无错。
- [ ] **Step 5:** 提交 `feat(pages): 画布页的平移缩放和手机上的缩略`。

### Task 7: 拖动和拉大容器，发出 `place`（只在电脑和平板）

**Files:**
- Create: `gui/pages/src/canvas/drag.ts`、`gui/pages/test/canvas-drag.test.ts`
- Modify: `gui/pages/src/canvas/canvas.ts`、`gui/pages/src/canvas/view.ts`（按在 `.fh` 或 `.handle` 上、并且能拖时，不当平移）、`gui/pages/static/canvas.css`

**Interfaces:**
- Consumes: Task 2 `placeUrl`、`Store.members`、`Store.edgesOf`；Task 6 的 `View`；`deps.go`。
- Produces（`drag.ts`）：
  - `export const MIN_W = 200, MIN_H = 120`
  - `export interface DragHost { stage: HTMLElement; view(): View; allowed(): boolean; frame(id: string): CanvasNode | undefined; element(id: string): HTMLElement | null; members(id: string): string[]; shift(ids: string[], dx: number, dy: number): void /* 改 Store 里的坐标并重画这些元素的位置和相关的边 */; resize(id: string, w: number, h: number): void; go(url: string): void; tip(text: string | null, sx?: number, sy?: number): void }`
  - `export function wireDrag(host: DragHost): { dragging(): string | null }`：`pointerdown`（主键或一指）落在 `.frame .fh` 或 `.frame .handle` 上、并且 `allowed()` 时开始；记下按下时容器的 `x y width height`（`start`）。移动中：标题栏拖 → 容器元素和它所有成员元素（`members`，包括拖动中途 `patch` 新加进来的）的 `style.transform = translate(dx·s⁻¹ px, dy·s⁻¹ px)`；角拖 → 容器元素的宽高跟着变，不小于 `MIN_W`×`MIN_H`；容器加 class `dragging`，原位置一个 `div.ghost`（`.frames` 里，虚线框），`tip('松手就放在这里，别的不动', …)` 放在容器右下角外侧。松手：`r = {x: round(start.x + dx/s), y: round(start.y + dy/s), width, height}`；`r` 和 `start` 相同就什么都不发；否则先 `shift`（或 `resize`）把场景里的坐标改好，再同步 `go(placeUrl(id, r))`。`Escape` 键、`pointercancel`：一切复原，不导航。
- `canvas.ts`：`set(…, {drag: true})` 时 `drawFrame` 的 `ctx.drag` 为真（有 `.grip` 和 `.handle`）；`drag` 不是 `true` 时按在标题栏上照常平移。拖动中 `patch`：照常应用，被换掉的成员元素和容器元素重新套上当前的 `transform` 和 `dragging`。
- `canvas.css`：`.ghost`、`.dragging`、`.handle`（能拖时一直在，平时 `--muted`，拖着时 `--text`）、`.tip` 照 `mock.css`；`.fh` 能拖时 `cursor: grab`，`.handle` `cursor: nwse-resize`。

- [ ] **Step 1: 写测试** `test/canvas-drag.test.ts`（`mount({width: 2000, height: 2000, drag: true})`：适合后 `scale` 是 1、`x` 360、`y` 670）：
  - `drop sends place with integer world numbers`：在 `c2 .fh` 上 `pointerdown`（460, 1020），`pointermove` 到（610, 1060），`pointerup` → `go` 恰好调一次，参数 `'rapp-do:place?node=c2&x=150&y=380&width=960&height=320'`；之后 `c2` 的 `left/top` 是 `150px/380px`、`c2/k/item:RAPP-261213-01` 的 `left` 是 `410px`（成员跟着挪）、那条边的 `d` 变了、`c1` 和它的卡片没动；没有 `.ghost`、没有 `.dragging`。
  - `at 80% the numbers are world numbers`：先点一次「−」（`scale` 0.8，以中心缩放），同样拖（150, 40）→ `place` 的 `x=188&y=390`。
  - `while dragging there is an outline and a tip`：`pointermove` 之后、`pointerup` 之前：`.ghost` 1 个、位置是 `c2` 原来的 `0/340/960/320`；`c2` 有 `dragging`；`.tip` 的文字「松手就放在这里，别的不动」。
  - `the corner resizes, not below the least`：在 `c2 .handle` 上按下、移动（+100, +50）、松开 → `width=1060&height=370`，`x=0&y=340`；另一次移动（−900, −300）→ `width=200&height=120`。
  - `no move, no place; Escape cancels`：按下抬起不动 → `go` 没被调；拖到一半按 `Escape` → `go` 没被调，`c2` 回到 `0px/340px`，成员的 `transform` 为空。
  - `drag disabled when the flag is off`：`mount({width: 2000, height: 2000})`（不给 `drag`）→ 没有 `.grip`、没有 `.handle`；在 `c2 .fh` 上同样拖 → `go` 没被调、`c2` 的 `left` 不变、视图平移了（`x` 变成 510）。
  - `a patch during a drag does not drop the drag`：拖到一半时 `patch` upsert `c2`（同样的数）和一张新卡片 `c2/k/new`（`rapp.frame: 'c2'`）→ `c2` 仍有 `dragging`、新卡片的 `transform` 和别的成员相同；松手后 `place` 仍是 `x=150&y=380`，新卡片的 `left` 是它原来的加 150。
  - `ids with a slash and 中文 are encoded`：容器编号 `c/画布 1` 的场景拖完 → `go` 的参数以 `'rapp-do:place?node=c%2F%E7%94%BB%E5%B8%83%201&'` 开头。
- [ ] **Step 2:** `nice -n 19 npx vitest run test/canvas-drag.test.ts` 失败。
- [ ] **Step 3:** 实现。
- [ ] **Step 4:** `nice -n 19 npx vitest run test/canvas-*.test.ts` 全过；typecheck 无错。
- [ ] **Step 5:** 提交 `feat(pages): 画布页拖动和拉大容器`。

### Task 8: 打包、全部测试、任务单、审阅、合并

**Files:**
- Modify（产物）：`gui/assets/pages/reader/*`、`gui/assets/pages/canvas/*`
- Modify: `tasks/todo.md`

- [ ] **Step 1:** `cd gui/pages && nice -n 19 npm ci && nice -n 19 npm run build`。`ls ../assets/pages/canvas` 恰好是 `canvas.css canvas.js index.html source.sha256`；两个 `source.sha256` 内容相同。
- [ ] **Step 2:** `nice -n 19 npx vitest run`：全部测试（阅读页的、`build.test.ts`、`guard.test.ts`、8 个画布页的文件）通过；`nice -n 19 npm run typecheck` 无错。
- [ ] **Step 3:** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/pages_digest_test.dart`：两条都过。
- [ ] **Step 4:** 看一眼真的样子（图片不进主会话，CLAUDE.md「图片」）：派一个子 agent，用无头 Chrome 打开 `file://…/gui/assets/pages/canvas/index.html`，在页面里运行 `rapp.set(<样例场景，给一张卡片加上 live>, {drag: true})`，截 1280×800 和 390×844（`touch: true`，不给 `drag`）两张图，先 `scripts/shrink-image.sh` 再看，对照效果图 2、3a、6（看 `mock.js`/`mock.css`，PNG 也先缩小），只交回图的路径和文字结论。明显不像的地方改了再回到 Step 1。
- [ ] **Step 5:** 写 `tasks/todo.md`：在项目画布第 2 段 A 那一节后面加「项目画布第 2 段 B：画布页（feat/canvas-p2）」：页面已在测试里验了验收 8（栏头变色）、9（个人层标记）、12 和 13 的页面一半（`live` 变了、去掉了位置不动），其余要外壳和应用，交给计划 C；B15 的 CSP 在计划 D 用别的 scheme 时要改；外壳要在 `place` 写回失败时重新 `set`。提交 `docs(todo): 项目画布第 2 段 B 的后续`。
- [ ] **Step 6:** 提交产物 `build(pages): 重新打包阅读页和画布页`（只含 `gui/assets/pages/`）。
- [ ] **Step 7:** 整支分支（计划 B 的提交）交给一个新的审阅 agent（opus），按规格 §10、§10.1、§15 第 2 段、§18 和本计划（含 B1–B19、Review Focus）核对；改完再跑 Step 1–3。
- [ ] **Step 8:** `git merge main` 解冲突，再跑 Step 2–3；然后在本机 `main`（`/Users/bruce/git/rapp`）`git merge --no-ff feat/canvas-p2 -m "merge: 项目画布第 2 段 B：画布页（feat/canvas-p2）"`。不改版本号、不打 tag、不推送。分支留着，计划 C 接着做（D35）。
