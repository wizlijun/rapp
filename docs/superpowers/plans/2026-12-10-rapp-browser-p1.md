# 内置浏览器第 1 段（外壳和阅读页，iOS + 安卓）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机和平板上的 Markdown、纯文本改由应用自带的阅读页（网页视图）显示：marked + KaTeX + highlight.js，mermaid 用 pele 画成行内 SVG；大纲、卡片、「生成卡片」挪进页面。

**Architecture:** 页面源码在 `gui/pages/`（TypeScript，esbuild 打包），产物提交在 `gui/assets/pages/reader/`，随 Flutter 资源进包。原生外壳从 `WebPreview.swift`、`WebPreview.kt` 改：同一个类开两类页（副本页＝现在的行为，内置页＝阅读页）。Dart 读文档和卡片、大纲的文字，经通道交给外壳，外壳用脚本塞进页面；页面要应用做事只有 `rapp-do:` 链接。卡片和大纲的逻辑在新的 `gui/lib/view/reader.dart`，用 `beside.dart`（不改）。

**Tech Stack:** TypeScript、esbuild、vitest + jsdom（Node 跑）、WKWebView、Android WebView、Flutter MethodChannel。

**Spec:** `docs/superpowers/specs/2026-12-09-rapp-built-in-browser-design.md`（§4.4、§5.1、§5.3、§6、§10 第 1 段、§13）；资源规格 `2026-12-07-rapp-session-resources-design.md` §6.2、§16、§17。

## Global Constraints

- 组件版本写死（package.json 精确版本 + package-lock.json）：pele 1.13.0、marked 18.4.1、highlight.js 11.12.0、dompurify 3.5.1、marked-katex-extension 5.1.13、marked-highlight 2.2.4、katex 0.16.47、esbuild 0.28.2、typescript 7.0.2。另加 marked-footnote 1.4.0（脚注，验收第 2 条要；MIT）。测试用 vitest 5.1.2、jsdom 31.0.1。
- 不加 androidx.webkit；不引第三方网页视图插件；不用 @moraya/core。
- iOS 不加 WKScriptMessageHandler，安卓不加 addJavascriptInterface（也不用 WebMessagePort / addWebMessageListener）。
- 阅读页不发任何网络请求；Markdown 里的脚本不执行。
- `rapp-do:` 只在内置页、人刚点过（iOS `Taps.justNow`，安卓 `hasGesture()`）时接；这一版只有 `ask-card`。
- 副本页（取来的 HTML）的现有限制一条不松。
- `viewer_page.dart`、`md_view.dart`、`md_blocks.dart`、`beside.dart` 不删；`beside.dart` 不改。图片仍走 Flutter 的查看页。
- 从 note.md（提交 060974be8）搬来的文件在文件头注明出处；第三方许可证文本放 `licenses/`。
- 不改版本号、不打 tag、不 push。合并前跑 `scripts/build-android.sh debug`。负载：长测试 `nice -n 19`，不并行跑多个重活。

## Review Focus

1. 文档里的相对链接带 `..` 时，iOS 的 `rapp-copy://page/` 会把它夹到根上，变成同目录里另一个同名文件 —— 页面要先按文字判断「出了目录」，出了就不给链接、点了说「这里打不开这个链接」。（Task 2 的 links 测试）
2. 1 MB 的 Markdown：先画开头，其余分批画，2 秒内看得到开头。（Task 2 的分批测试 + 实机清单）
3. 文档早于页面脚本就绪时到达、或者网页进程被杀后重载：外壳要在页面加载完成后再塞一次最新的内容。（Task 4/5）
4. 深浅色切换时图表重画；屏幕转向时按新宽度重画。（Task 2 的主题测试）
5. 中文段落里的折行不能多出空格；英文之间要留一个空格。（Task 1 的 joinSoftBreaks 测试）

---

### Task 1: 页面工具链和搬来的渲染管线

**Files:**
- Create: `gui/pages/package.json`、`package-lock.json`、`tsconfig.json`、`vitest.config.ts`、`.gitignore`（node_modules）
- Create: `gui/pages/src/render.ts`（搬 host-render-html.ts，去掉 blockCitationExtension 和 toDisplayMarkdown，以及只给 note.md 用的 inlineImages/buildPdfTitle/Tauri 部分）
- Create: `gui/pages/src/pele-renderer.ts`、`src/headings.ts`、`src/clean-line.ts`（cleanLineText，来自 note.md `src/lib/search/preview.ts`）
- Test: `gui/pages/test/render.test.ts`、`pele-renderer.test.ts`（搬）、`headings.test.ts`（搬）
- Create: `licenses/` 下 marked、katex、highlight.js、dompurify、pele、marked-katex-extension、marked-highlight、marked-footnote 的许可证文本，以及 note.md 的 Apache-2.0。

**Interfaces — Produces:**
- `renderMarkdown(md: string): string` —— 已清洗的 HTML 片段；mermaid 围栏块输出 `<pre class="diagram-src"><code>源码</code></pre>`。
- `renderText(text: string, ext: string): string` —— `<pre><code class="hljs">`，超过 256 KB 不上色。
- `splitFrontmatter(md: string): {yaml: string | null, body: string}`
- `joinSoftBreaks(root: Element): void` —— 段内折行：两边都是中文（U+2E80–U+9FFF、U+F900–U+FAFF、U+FF00–U+FF60，同 md_blocks.dart 的 `_chinese`）就去掉，否则一个空格；不进 pre/code/svg/.katex。
- `sanitize(html: string): string` —— DOMPurify；禁 script、style、iframe、object、embed、form、link、meta、base、video、audio、source、track、picture、input、button、textarea、select；禁属性 srcset、background、poster、action、formaction、ping、所有 on*；style 属性里有 `url(`、`image-set`、`image(`、`@import`、反斜杠的删掉。原始 HTML 记号先用更严的一套（再禁 style 属性）清一遍。
- `renderPeleSvg`（同 note.md）、`extractTocHeadings`（同 note.md）。

- [ ] **Step 1:** 建 `gui/pages`，精确版本装依赖（`npm install --save-exact`），确认 `npm ls` 里 katex 是 0.16.47。
- [ ] **Step 2: 写失败的测试** `render.test.ts`：
  - `<script>alert(1)</script>`、`<img src=x onerror=alert(1)>`、`<a href="javascript:alert(1)">`、`<iframe src="https://e.test">`、`<div style="background:url(https://e.test/x)">` → 输出里没有 script、onerror、javascript:、iframe、e.test。
  - `$E=mc^2$` → 有 `.katex`；rust 围栏 → 有 `hljs-keyword`；GFM 表格 → `<table>`；`- [x] done` → checkbox；`[^1]` 脚注 → 有脚注区；mermaid 围栏 → `pre.diagram-src`，源码原样（不上色）。
  - `splitFrontmatter`：`---\na: 1\n---\n# T` → yaml `a: 1`、body `# T`；没有收尾 `---` 时不当 frontmatter。
  - `joinSoftBreaks`：两行中文 → 中间没有空格；`a\nb` → `a b`；中文接英文 → 一个空格；`<pre>` 里的不动；跨元素（`<b>中</b>` 换行 `文`）→ 没有空格。
- [ ] **Step 3:** 搬 pele-renderer、headings 和它们的测试（vitest + jsdom，原样），文件头写出处：`来自 note.md（~/git/note.md，提交 060974be8）src/lib/…，Apache-2.0`。
- [ ] **Step 4: 实现** render.ts：Marked(`{gfm: true, breaks: false}`) + markedHighlight（mermaid 原样返回）+ markedKatex(`{throwOnError: false}`) + markedFootnote + note.md 的 highlightCaret/highlightEq/criticAnnotation；code 渲染器只接 mermaid。highlight.js 用 `highlight.js/lib/common` 再加 dart、dockerfile、powershell、protobuf、nginx（§13：包体）。
- [ ] **Step 5:** `npm test` 全过；`npx tsc --noEmit` 干净（TS 7 跑不起来就在规格末节记下并只用 esbuild）。
- [ ] **Step 6:** 提交。

### Task 2: 阅读页

**Files:**
- Create: `gui/pages/src/links.ts`、`src/reader.ts`、`static/index.html`、`static/reader.css`
- Test: `gui/pages/test/links.test.ts`、`test/reader.test.ts`

**Interfaces — Produces（外壳调用的页面接口，全在 `window.rapp` 上）:**
- `rapp.show(doc: {kind: 'markdown' | 'text', name: string, ext: string, text: string}, base: string): void` —— base 是文档所在目录的 URL，以 `/` 结尾（iOS `rapp-copy://page/`，安卓 `file:///…/dir/`）。
- `rapp.beside(s: {card: {text: string, old: boolean} | null, toc: {text: string, old: boolean} | null, ask: 'can' | 'asking' | null, said: string | null}): void`
- `rapp.tell(text: string): void` —— 底部一条提示，3 秒后消失。
- 页面到应用：只有 `<a href="rapp-do:ask-card">`。

**Interfaces — links.ts:**
- `resolveRef(ref: string, base: string): {kind: 'anchor', name: string} | {kind: 'web', url: string} | {kind: 'in', url: string} | {kind: 'out'} | {kind: 'other'}` —— 按文字解析（`%` 解码失败就当名字里的字），段里的 `..` 走出 base 就是 `out`；`in` 的 url 是 base + 逐段 encodeURIComponent 的规整路径（不含 `..`、`.`）。

- [ ] **Step 1: 写失败的测试** links.test.ts：`a.md`、`sub/图 1.png`、`./x/../a.md` → in；`../a.md`、`/etc/hosts`、`sub/../../a` → out；`https://x` → web；`#标题` → anchor；`mailto:`、`file:///x`、`javascript:x` → other；`a%2.md` 不抛。
- [ ] **Step 2: 写失败的测试** reader.test.ts（jsdom，加载 reader.ts 后调 `rapp.show`）：
  - 图片：`![](a.png)` → `img.src` 是 base+`a.png`；`![](https://e.test/x.png)` → 没有指向 e.test 的 img，有一行文字链接；`![](../x.png)` → 缺图占位（`.missing`）。
  - 整个 DOM 里没有任何 `src`/`href`/`xlink:href` 指向 http(s) 的非 `<a>` 元素（反目标 3）。
  - `<script>` 不出现，`<img src=x onerror="window.pwned=1">` 之后 `window.pwned` 没被设。
  - frontmatter → `details.frontmatter`，默认收起。
  - mermaid → `figure.diagram svg`；坏的 mermaid → 原代码块 + `.diagram-error` 一行原因；超过 5 万字 → 同样退回。
  - 深浅色：把 matchMedia 改成 dark 并发 change → 图表的 `--pele-bg` 变了。
  - 大纲：有标题时「大纲」按钮出现，列表项数 = extractTocHeadings 的数；点一项调用了目标标题的 scrollIntoView。`rapp.beside({toc: …})` 后大纲显示 .toc.md 的内容，其中 `#名字` 链接点了滚到那个标题（名字规则同 md_blocks.dart 的 headingNames：小写、空格变 `-`、去掉别的符号、重名加 `-1`）。
  - 卡片：`card` 有 → 「卡片」按钮，点开显示卡片，`old` 时有「文档后来改过」；`card: null, ask: 'can'` → 「生成卡片」是 `a[href="rapp-do:ask-card"]`；`ask: 'asking'` → 按钮不可点；`said` → 显示那句话。
  - 出了目录的链接：点了不导航，`rapp.tell` 出「这里打不开这个链接」。
  - 分批：1 MB 的文档 `rapp.show` 同步返回时第一批已在 DOM 里、而且不是全文；等计时器跑完后全文都在。
  - 纯文本：`kind: 'text', ext: 'rs'` → 有 hljs 上色，不解析 Markdown（`# x` 原样）。
- [ ] **Step 3: 实现** reader.ts：页面顶上一行页内工具条（左：卡片 / 生成卡片 / 那句话；右：大纲）。大纲宽度 ≥ 700px 在右边、否则从下面弹出（§5.1）。分批：先 lex 全文，第一批到约 32 KB 原文为止同步画，其余每批约 64 KB 用 `setTimeout(0)` 接着画（§13 和验收第 10 条）。图表宽度取正文宽度；`matchMedia('(prefers-color-scheme: dark)')` 变了或宽度变了（防抖 200 ms）就用留着的源码重画。滚动时把当前标题在大纲里标出来。
- [ ] **Step 4: 实现** index.html：CSP 照抄下面这一行，脚本、样式都是外链文件，没有行内脚本：
  `default-src 'none'; script-src rapp-app: file:; style-src rapp-app: file: 'unsafe-inline'; font-src rapp-app: file:; img-src rapp-copy: file: data:; base-uri 'none'; form-action 'none'`
  reader.css：颜色和字体取设计语言的值，深浅色跟系统，`-webkit-text-size-adjust: 100%`，图表 `max-width: 100%; height: auto`。
- [ ] **Step 5:** `npm test` 全过；提交。

### Task 3: 打包、产物、摘要核对、守门测试

**Files:**
- Create: `gui/pages/build.mjs`、`gui/pages/digest.mjs`
- Create（产物，提交）: `gui/assets/pages/reader/index.html`、`reader.js`、`reader.css`、`fonts/*.woff2`、`source.sha256`
- Modify: `gui/pubspec.yaml`（assets 加 `assets/pages/reader/`、`assets/pages/reader/fonts/`）
- Test: `gui/pages/test/build.test.ts`、`gui/pages/test/guard.test.ts`、`gui/test/pages_digest_test.dart`

**Interfaces — Produces:** 摘要算法（Node 和 Dart 两边一样）：取 `gui/pages/` 下 `package.json`、`package-lock.json`、`build.mjs`、`digest.mjs`、`tsconfig.json`、`src/**`、`static/**` 的文件，按 posix 相对路径排序，每个拼成 `<路径>\0<内容的 sha256 十六进制>\n`，整体再取 sha256，写进 `source.sha256`（一行，十六进制）。

- [ ] **Step 1: 写失败的测试**：Dart `pages_digest_test.dart` 按上面算法算出的值 == `gui/assets/pages/reader/source.sha256`，不等时提示「改了 gui/pages 没有重新打包：cd gui/pages && npm run build」。Node `build.test.ts` 打包到临时目录，逐字节和提交的产物一样。
- [ ] **Step 2: 写失败的测试** guard.test.ts（§3 反目标，扫源码）：`gui/ios/Runner/**/*.swift` 没有 `WKScriptMessageHandler`、`addScriptMessageHandler`、`messageHandlers`；`gui/android/**/*.kt` 没有 `addJavascriptInterface`、`addWebMessageListener`、`createWebMessageChannel`、`postWebMessage`；`gui/android/**/build.gradle*` 没有 `androidx.webkit`；`gui/pubspec.yaml` 没有 `webview_flutter`、`flutter_inappwebview`、`webview`；`gui/pages/package.json` 没有 `@moraya`；产物 index.html 的 CSP 就是 Task 2 那一行，`img-src` 里没有 http、https、`*`。
- [ ] **Step 3: 实现** build.mjs：esbuild 打 `src/reader.ts` → `reader.js`（iife、minify、`legalComments: 'none'`，许可证在 `licenses/`）；CSS 打包时 woff2 用 file loader 放进 `fonts/`、woff 和 ttf 用 empty loader；拷 index.html；写 source.sha256。产物不带时间戳和随机名（`assetNames: 'fonts/[name]'`）。
- [ ] **Step 4:** `npm run build`，Node 和 Dart 的测试都过；提交（产物一起）。

### Task 4: iOS 外壳

**Files:**
- Modify: `gui/ios/Runner/WebPreview.swift`、`gui/ios/Runner/IosPlugin.swift`
- Test: `gui/ios/RunnerTests/RunnerTests.swift`

**Interfaces — Produces（通道 `rapp/ios`，Dart → 原生）:**
- `openReader {id: String, path: String, note: String?, doc: String(JSON)}` → 页面起来了返回 true，否则 FlutterError。path 要在 `files/from/` 下（同 openHtml 的检查）。
- `readerBeside {id, state: String(JSON)}`、`readerTell {id, text}` —— 页没了就当没说。
- 原生 → Dart：`readerOpen {id, rel}`（rel：相对文档目录、逐段百分号编码）、`readerAsk {id}`、`readerClosed {id}`。

**Interfaces — WebPreview:**
- `enum Kind { case copy, reader }`；`init(_ file: URL, note: String?, kind: Kind, id: String? = nil)`
- `static func decide(_ url: URL, kind: Kind, mainFrame: Bool, tapped: Bool, dir: URL) -> Decision`，`enum Decision: Equatable { case allow, cancel, browser(URL), open(rel: String), act(String) }`。内置页：主框架的 `rapp-app` 只放 index.html；http(s) 点过 → browser，没点 → cancel；`rapp-copy` 在目录里、点过 → open；`rapp-do:ask-card` 点过 → act("ask-card")；别的、子框架 → cancel。副本页：和现在完全一样（`rapp-do:` 落到 cancel）。
- `AppPages`：`WKURLSchemeHandler`，scheme `rapp-app`、host `reader`，从 `FlutterDartProject.lookupKey(forAsset: "assets/pages/reader/…")` 给文件；只给这个目录里的，路径带 `..` 的不给。
- `PageFiles` 加 `imagesOnly: Bool`：阅读页只给 png/jpg/jpeg/gif/webp/bmp/svg。
- 阅读页的网页视图另加一份 `WKContentRuleList`：`^(https?|wss?|ftp):` 一律 block；规则编好了再加载页面。
- 页面 `didFinish` 后用 `callAsyncJavaScript("rapp.show(JSON.parse(d), b)", arguments: ["d": doc, "b": "rapp-copy://page/"])` 塞文档；有 beside 就接着塞；进程被杀重载后再塞一次。
- `IosPlugin.preview` 改成在最上面一层上弹（阅读页上点图片链接时走系统预览）。

- [ ] **Step 1: 写失败的测试**（RunnerTests）：`decide` 的整张表（内置页 × {rapp-app index、rapp-app 别的、https 点过/没点、rapp-copy 目录里点过/没点/目录外、rapp-do:ask-card 点过/没点、rapp-do:别的、file:、子框架}；副本页的 rapp-do: 是 cancel、其余同现有 `allowed`）。`PageFiles(imagesOnly:)` 不给 .md/.js/.html。`AppPages` 不给 `..`。
- [ ] **Step 2: 写失败的测试**（RunnerTests，真加载）：建阅读页，`rapp.show` 一份带 mermaid、公式、`<img src=x onerror=…>`、`![](https://e.test/a.png)` 的文档，等到 `figure.diagram svg` 出现；`window.pwned` 没有；`performance.getEntries()` 里没有 http(s)。
- [ ] **Step 3: 实现**；`xcodebuild test -workspace gui/ios/Runner.xcworkspace -scheme Runner -destination 'platform=iOS Simulator,name=iPhone 17e' -derivedDataPath <scratchpad>/dd` → `** TEST SUCCEEDED **`（nice -n 19）。
- [ ] **Step 4:** 提交。

### Task 5: 安卓外壳

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/WebPreview.kt`、`RappApplication.kt`
- Test: `gui/android/app/src/test/kotlin/com/rapphub/rapp/WebPreviewTest.kt`

**Interfaces — Produces（通道 `rapp/android`，同 Task 4 的 5 个名字和字段）。**
- `internal enum class PageKind { COPY, READER }`
- `internal sealed interface Decision { Allow; Cancel; Browser(url: String); Open(rel: String); Act(name: String) }`
- `internal fun decide(kind: PageKind, scheme: String?, path: String?, ssp: String?, mainFrame: Boolean, gesture: Boolean, dir: File): Decision` —— 规则同 iOS；`file` 在目录里（`fileIn`）就是 `Open(rel)`。
- `internal fun readerMayLoad(scheme: String?, path: String?, dir: File): Boolean` —— 阅读页的子资源：目录里的图片文件（同 iOS 的后缀）、data、blob；http(s) 和别的都不行。
- `internal fun jsString(s: String): String` —— 一个 JS 字符串字面量（转义反斜杠、双引号、控制字符、U+2028/U+2029、`</`）。
- 阅读页：`settings.blockNetworkLoads = true`；加载 `file:///android_asset/flutter_assets/assets/pages/reader/index.html`；`onPageFinished` 后 `evaluateJavascript("rapp.show(JSON.parse(" + jsString(doc) + "), " + jsString(base) + ")")`。
- `AndroidHost`：`page` 改成一叠（`MutableList<WebPreview>`），阅读页上再开阅读页、HTML 不把下面的关掉；Activity 没了全关。关掉时只清临时数据（和现在一样，应用里只有这一类）。

- [ ] **Step 1: 写失败的测试**：`decide` 整张表（同 Task 4）；`readerMayLoad` 对 .md/.js/目录外/https 是 false，对目录里的 .png 是 true；`jsString` 对含 U+2028、`</script>`、反斜杠的字符串转出来没有原样的这些字符。
- [ ] **Step 2: 实现**；`cd gui/android && nice -n 19 ./gradlew :app:testDebugUnitTest` 通过。
- [ ] **Step 3:** 提交。

### Task 6: Dart：通道、阅读页的会话、改道

**Files:**
- Modify: `gui/lib/mobile_channel.dart`、`gui/lib/ios_channel.dart`、`gui/lib/android_channel.dart`、`gui/lib/view/show_copy.dart`
- Create: `gui/lib/view/reader.dart`
- Test: `gui/test/view/reader_test.dart`、`gui/test/view/show_copy_test.dart`（已有就改）

**Interfaces — Produces:**
- `MobileChannel` 加：`Future<void> openReader(String id, String path, {String? note, required String doc})`、`Future<void> readerBeside(String id, String state)`、`Future<void> readerTell(String id, String text)`、`Stream<ReaderEvent> get readerEvents`；`sealed class ReaderEvent { String id }` 子类 `ReaderOpen(id, rel)`、`ReaderAsk(id)`、`ReaderClosed(id)`。iOS 的事件处理和 `events` 共用一个 handler（谁先听都装上）。
- `reader.dart`：`Future<void> openReader(ViewFile f, ViewKind kind, {MobileChannel? channel})`。读文字（UTF-8 容错、去 BOM、CRLF 变 LF），开页；然后跑 `ReaderSession`：照 viewer_page 的 `_look`、`_bring`、`_askForCard`（每 5 秒、最多 3 分钟，关了就停）、`_follow`（`copyAt(dir, rel)`；没有 → 「这个文件没有取来」；有 → `showCopy`，Markdown/纯文本再开一张阅读页，图片 → 系统预览 `openFile`）。给页面的消息全走 `readerBeside` / `readerTell`。
- `showCopy`：`ViewKind.markdown`、`ViewKind.text` 改成 `openReader`；打不开（PlatformException）退回原来的 `view`（Flutter 查看页）。图片照旧 `view`。

- [ ] **Step 1: 写失败的测试** reader_test.dart（假通道 + 假 Beside）：开页时 doc JSON 有 kind/name/ext/text（BOM 去掉、CRLF 变 LF）；Beside 给卡片 → `readerBeside` 的 state 里 card.text 对、old 对；没有卡片 → ask 'can'；收到 `ReaderAsk` 且 whyNotAsk 有话 → `readerTell` 说那句话、不调 askForCard；能问 → 先 'asking'，再 said「已经请它写了，写好会出现在这里」；fake_async 过 3 分钟 → said「还没有写好，可以去那个会话看看」；`ReaderClosed` 后计时器停；`ReaderOpen` 一个没取来的 rel → tell「这个文件没有取来」。
- [ ] **Step 2: 写失败的测试** show_copy：手机上 .md、.txt 调 openReader；openReader 抛 PlatformException 时退回 view；.png 照旧 view。
- [ ] **Step 3: 实现**；`flutter analyze` 干净、`flutter test` 全过（`git checkout -- gui/pubspec.lock` 如果被改了）。
- [ ] **Step 4:** 提交。

### Task 7: 文档、门禁、合并

- [ ] 规格末尾加「§15 第 1 段实现时定的」（§13 里和这一段有关的几条，加上实现中定的）。
- [ ] `tasks/todo.md`：第 1 段的实机检查清单（验收 1–10 里自动测不了的部分 + 安卓整条链路）。
- [ ] 门禁：`gui/pages` 的 `npm test`；RunnerTests；Kotlin 单测；`flutter analyze`、`flutter test`；`swift test`（根目录）；`scripts/build-android.sh debug`。
- [ ] 请一个评审代理看整个分支，按 receiving-code-review 处理意见。
- [ ] `git merge main` 到分支，再到本机 main `git merge --no-ff feat/browser-p1`，信息 `merge: 手机上的 Markdown 改用内置阅读页（feat/browser-p1）`。
