# 阅读页顶栏和系统操作统一（reader-toolbar）设计

2026-12-10。任务单：Host 派的「reader-toolbar」。东家要求做到合并本机 main，中途不停。上一段：内置浏览器第 1 段（`2026-12-09-rapp-built-in-browser-design.md`，下称「浏览器规格」，§15 是第 1 段实现时定的）。

## 1. 要什么，为什么

东家看了阅读页：顶上那排按钮是网页自己画的，和主程序的工具栏不像一家；「返回」「大纲」「生成卡片」在 Flutter 查看页和阅读页各有一套，样子、位置、什么时候能点都不一样。

要的是：

1. 阅读页顶上就是主程序那种工具栏：**固定在最上面一栏**，高度、底色、分隔线、图标按钮的大小和点按区域都一样。
2. 返回、大纲、卡片、生成卡片、分享这些**系统操作在应用里只有一套**：定义一次（图标、文字、什么时候能点、点了做什么），Flutter 查看页和阅读页都从这里取。
3. 阅读页的颜色跟主程序的主题走，不再按系统深浅色各一套（浏览器规格 §15 第 5 条作废）。

**不做**：不改主程序工具栏（`TopBar`）本身的布局；不动副本页（别的设备取来的 HTML，`WebPreview` 的 copy 类）；不做第 2 段（图片页、一叠页）；不加页面到应用的新通道。

**反目标**（任何一条出现都算失败，原样继承浏览器规格 §3）：

1. 页面里有脚本通道通向应用（iOS 无 `WKScriptMessageHandler`，安卓无 `addJavascriptInterface`/消息端口）。
2. 阅读页发了任何网络请求。
3. Markdown 里的脚本被执行。
4. 页面不经人点就让应用做了事。这一版更严：`rapp-do:` 一律不接（见 §4.3）。

## 2. 现状

### 2.1 主程序的工具栏

- `gui/lib/ui/top_bar.dart:29` `TopBar`：一个 `Container`，高 `topBarHeight`（`gui/lib/ui/tokens.dart:164`，56），底色 `t.bg`，下边一条 `t.line`（`top_bar.dart:132-138`）。
- 按钮都是 `_icon`（`top_bar.dart:409-417`）：`IconButton`，图标 20（`iconSize`，`:407`），最小 48×48，有 `tooltip`，`onPressed` 为 null 时变灰。返回/前进用 `Icons.chevron_left/right`（`:153`、`:215`）。
- 只有 Flutter 画；手机外壳（`gui/lib/phone/`）各页面也是 Flutter。

### 2.2 Flutter 查看页（图片、阅读页打不开时的退路）

- `gui/lib/view/viewer_page.dart:371-424`：自己画一行文字按钮 `_button`（`:360`）：「返回」「大纲」「原图」「分享」，下面另起一行 `_cardRow`（`:344-358`）放「卡片」「生成卡片」或一句话。不是 `TopBar` 的样子，没有底色和统一高度。
- 卡片、大纲的取法（`_look`、`_bring`、`_askForCard`、5 秒一查查 3 分钟）在这个文件里写了一遍。

### 2.3 阅读页

- 原生外壳整屏盖在 Flutter 上：iOS `gui/ios/Runner/WebPreview.swift:9` 是 `UINavigationController`，`overFullScreen` 弹出（`:76`），导航条上「完成」「分享」是 UIKit 的（`page()`，`:153-187`）；安卓 `gui/android/app/src/main/kotlin/com/rapphub/rapp/WebPreview.kt:141` 是整屏 `Dialog`，顶上一行 `LinearLayout` 两个 `Button`（`:160-173`）。Flutter 画不到它们上面。
- 网页里还有自己的一栏：`gui/pages/src/reader.ts:72-75` 建 `header#bar`（「卡片」/「生成卡片」/一句话、「大纲」按钮），`drawBar`（`:212-228`）；样式 `gui/pages/static/reader.css` 的 `#bar`（sticky）。「生成卡片」是页面里的 `rapp-do:ask-card` 链接（`reader.ts:220`），外壳按「人刚点过」放行（iOS `WebPreview.swift:226`，安卓 `WebPreview.kt:96`）。
- 所以阅读页上下有两栏：原生的「完成/分享」和网页的「卡片/大纲」。
- 卡片、大纲的取法在 `gui/lib/view/reader.dart:94-265` `ReaderSession` 又写了一遍（照 viewer_page 抄的）。
- 颜色：`reader.css` 按 `prefers-color-scheme` 两套中性色；图表 `reader.ts:51-64` 也按系统深浅色。主程序只有深色主题（`RappTokens`）。

### 2.4 截图

见 `2026-12-10-rapp-reader-toolbar-shots/`（§9 列出哪几张、怎么截的）。

## 3. 统一模型

### 3.1 一份操作表（Dart）

新文件 `gui/lib/view/doc_actions.dart`：

```dart
enum DocAction { back, outline, card, askCard, original, share }
```

每个操作定义一次：`key`（测试用，`doc-<name>`）、图标、文字（同时是 tooltip 和读屏的名字）。「能不能点」「点了做什么」由页面给（`DocBarItem(action, onTap)`，`onTap == null` 就是灰的）。

| 操作 | 图标 | 文字 | 出现 / 能点 |
| --- | --- | --- | --- |
| back | `Icons.chevron_left`（同 TopBar 的「后退」） | 返回 | 一直在 |
| outline | `Icons.toc` | 大纲 | 有 `.toc.md`，或文档至少两个标题 |
| card | `Icons.style_outlined` | 卡片 | 卡片取来了 |
| askCard | `Icons.auto_awesome_outlined` | 生成卡片 | 会话说没有卡片、是 Markdown、能问；正在问时灰 |
| original | `Icons.hd_outlined` | 原图 | 看的是预览图；正在取时灰 |
| share | `Icons.ios_share` | 分享 | 一直在 |

### 3.2 一个工具栏组件

`DocBar`（同文件）：高 `topBarHeight`、底 `t.bg`、下边 `t.line`，左边「返回」，中间文件名（单行、省略），右边其余操作。图标按钮和 `TopBar` 用同一个组件：把 `TopBar._icon` 提成公开的 `BarIcon`（`gui/lib/ui/bar_icon.dart`），`TopBar` 和 `DocBar` 都用它。卡片状态的那句话（「已经请它写了…」「那个会话已经结束」）和「文档后来改过」照旧放在栏下面一行，`t.muted` / `t.warn`。

### 3.3 一份卡片、大纲逻辑

新文件 `gui/lib/view/doc_companions.dart` `DocCompanions extends ChangeNotifier`：把 `viewer_page.dart` 和 `reader.dart` 里那两份 `_look/_bring/_askForCard`、计时器合成一份。对外：`card`、`toc`（`{text, old, lines}`）、`canAsk`、`asking`、`said`、`look()`、`ask()`、`dispose()`；要告诉人的一句话用回调 `tell`。查看页拿到文字后自己解析成 `MdBlock`，阅读页把文字交给页面。

### 3.4 能不能点由应用算

文档是 Dart 读的。大纲能不能用：`toc != null`，或 `parseMarkdown` 出来的标题至少两个（和查看页同一个算法，放进 `compute` 里算，不卡界面）。卡片的几种状态全在 `DocCompanions` 里。页面不再自己判断要不要显示按钮。

## 4. 做法比较和推荐

### 4.1 三种做法

**A. 网页视图嵌进 Flutter（推荐）。** iOS 注册一个 `FlutterPlatformViewFactory`，Dart 用 `UiKitView`；安卓注册 `PlatformViewFactory`，Dart 用 `AndroidView`。阅读页变成一个普通的 Flutter 页面（路由）：上面 `DocBar`，下面网页视图。

**B. 原生外壳按 Dart 给的操作表画顶栏。** 外壳照旧整屏，Dart 发一张操作表（图标名、文字、能不能点），iOS 用 UIKit、安卓用 View 各画一遍。

**C. 外壳不盖整屏，只盖顶栏以下。** Flutter 画顶栏，原生网页视图按位置贴在 Flutter 上面。

### 4.2 比较

| | A 嵌进 Flutter | B 原生按表画 | C 贴在下面 |
| --- | --- | --- | --- |
| 「同一套实现」 | 是：就是 `DocBar` | 否：三套画法（Flutter、UIKit、View），样子只能尽量像 | 是 |
| 安全限制 | 网页视图的配置、导航判断、内容规则、`blockNetworkLoads` 原样搬进新的视图类，测试照旧跑 | 不变 | 不变 |
| Flutter 的弹层（提示、菜单） | 能盖在网页上 | 盖不上 | 盖不上，转屏、键盘时位置要原生自己跟 |
| 性能 | iOS 混合合成，网页视图本身不变；安卓 TLHC，滚动有一帧左右的合成开销 | 不变 | 不变 |
| 键盘和输入 | 阅读页没有输入框；硬件键由 Flutter 的 `KeepKeys` 留在本页，不漏到下面的终端 | 照旧靠 `next` 那套 | 两边都要管，容易漏 |
| iPad、安卓平板 | 跟 Flutter 布局走，分屏、转屏不用另写 | 原生各写 | 原生要跟 Flutter 的尺寸 |
| 深浅色 | 颜色从 `RappTokens` 取，交给页面 | 原生要另抄一份颜色 | 同 A |
| 一叠阅读页 | 就是 Navigator 里多一页 | 照旧原生叠 | 难 |
| 改动量 | 最大：两个外壳改成视图类，Dart 加页面 | 中 | 中，但最脆 |

**选 A。** 理由：东家要的是「同一套实现」，只有 A 和 C 真做到；C 在转屏、分屏、键盘时位置靠原生追 Flutter，最脆。A 的风险在平台视图本身（触摸、安卓合成），都是 Flutter 官方的标准用法（`webview_flutter` 就这么做），而安全相关的部分（配置、导航判断、离线规则）是原样搬家，不是重写。

### 4.3 A 的细节

**原生（iOS）**：新 `gui/ios/Runner/ReaderView.swift`：`ReaderViewFactory`（`FlutterPlatformViewFactory`，id `rapp/reader`）造 `ReaderPane`（`FlutterPlatformView`）。`ReaderPane` 拿 `WebPreview` 里阅读页那部分：`nonPersistent` 数据、`PageFiles(imagesOnly: true)`、`AppPages`、离线内容规则、`Taps` 识别器、`decidePolicyFor`、拒绝麦克风相机、进程退出重载一次。`WebPreview` 只剩副本页。`WebPreview.decide`、`PageFiles`、`AppPages`、`offline` 留在原处共用。在 `IosPlugin.register` 里 `registrar.register(factory, withId: "rapp/reader")`。

**原生（安卓）**：新 `ReaderView.kt`：`ReaderViewFactory`（`PlatformViewFactory`）造 `ReaderPane`（`PlatformView`），网页设置原样（`blockNetworkLoads`、`shouldInterceptRequest` 用 `readerMayLoad`、`Quiet` 不弹框、关掉时 `destroy` 并清网页数据）。在注册 `rapp/android` 通道的地方登记工厂。`WebPreview.kt` 只剩副本页。

**消息**（浏览器规格 §15 第 6 条改成这样）：

| 方向 | 名字 | 字段 | 变化 |
| --- | --- | --- | --- |
| Dart → 外壳 | 创建参数 | `id`、`path`、`doc`、`theme`（JSON） | 代替 `openReader` |
| Dart → 外壳 | `readerBeside` | `id`、`state`（`card`、`toc`） | 去掉 `ask`、`said`：页面不管按钮 |
| Dart → 外壳 | `readerPanel` | `id`、`panel`（`outline`、`card` 或空） | 新：开关页面里的大纲、卡片面板 |
| 外壳 → Dart | `readerOpen` | `id`、`rel` | 不变，仍只在人点过时 |
| 外壳 → Dart | `readerFailed` | `id` | 新：网页视图造不出来（安卓没有 WebView 等），Dart 换成查看页 |

去掉：`openReader`、`readerTell`（提示改用 Flutter 的 SnackBar）、`readerAsk`、`readerClosed`（页面关了 Flutter 自己知道）。

**rapp-do:**：页面里不再有「生成卡片」链接，外壳对 `rapp-do:` 一律取消（`Decision.act` 去掉）。原来「点过才接」的测试改成「点过也不接」，比原来严。

**页面**（`gui/pages`）：去掉 `#bar` 和它的样式；`window.rapp` 变成 `show(doc, base, theme)`、`beside({card, toc})`、`panel(name | null)`；`tell` 去掉。大纲面板和卡片面板仍是页面画（大纲要知道读到哪个标题、卡片要和正文同一套渲染），由 `panel` 开关；面板里的「关闭」按钮还在页面里（只关面板，不通向应用）。

**主题**：Dart 从 `RappTokens` 取 `bg、text、muted、line、raise(float.first)、link(accent)、warn`，加 `dark: true`，作为 `theme` 交给页面。页面把它写进 CSS 变量；`reader.css` 不再用 `prefers-color-scheme`，highlight.js 和图表按 `theme.dark` 选。默认值（没给 `theme` 时）是现在的深色一组。

**Dart 页面**：`gui/lib/view/reader.dart` 的 `ReaderPage`（`StatefulWidget`）：`Scaffold(bg: t.bg)` → `SafeArea` → `DocBar`、提示行、`Expanded(平台视图)`，外面包 `KeepKeys`。`openReader` 改为 push 这个页面。`openView` 的退路：Linux 和缺 WebView2 的 Windows 直接查看页（2026-12-28 起 Mac、有 WebView2 的 Windows 也用阅读页，浏览器规格 §17；以前是「非 iOS/安卓直接查看页」）；读文件失败照旧查看页；收到 `readerFailed` 就把当前页换成查看页。阅读页里点同目录的 Markdown，再 push 一个 `ReaderPage`。

**Flutter 查看页**：顶上换成 `DocBar`，「原图」「分享」「大纲」「卡片」「生成卡片」都从操作表取，卡片逻辑用 `DocCompanions`。

## 5. 迁移和测试计划

**要改的现有测试（不删，跟着改）**

- `gui/pages/test/reader.test.ts`：栏相关的用例改成查 `panel`；深浅色的用例改成按 `theme`；「生成卡片链接」的用例改成「页面里没有任何 `rapp-do:`」。
- `gui/pages/test/guard.test.ts`：全部照旧；守门的源文件列表加上 `ReaderView.swift`、`ReaderView.kt`（仍不许 `WKScriptMessageHandler`、`addJavascriptInterface`、消息端口）。
- `gui/ios/RunnerTests/RunnerTests.swift` `ReaderTests`：导航表（`rapp-do:` 一律取消）、`AppPages`、真加载那条改成用 `ReaderPane` 加载，断言不变（图画出来、脚本没跑、没有 http(s)、`fetch` 被挡）。
- `gui/android/app/src/test/.../WebPreviewTest.kt`：导航表同上。
- `gui/test/view/reader_test.dart`：改成测 `ReaderPage` + 假通道；`gui/test/view/viewer_page_test.dart`：按钮的 key 改成 `doc-*`。
- `gui/test/pages_digest_test.dart`：重打包后自动对上。

**新加的**

- `gui/test/view/doc_actions_test.dart`：`DocBar` 高 56、底色、分隔线、每个操作的图标/文字/灰不灰；和 `TopBar` 用同一个 `BarIcon`。
- `gui/test/view/doc_companions_test.dart`：从两份旧测试里合并来的卡片、大纲用例（查一次、5 秒一查、3 分钟停、会话结束、取不来）。
- `reader.test.ts`：`theme` 写进 CSS 变量；`panel` 开关；页面里没有 `#bar`。

**跑什么**：页面 `npm test`（Node）；`flutter analyze`、`flutter test`；iOS `RunnerTests`（模拟器）；安卓 JVM 单测和 `scripts/build-android.sh debug`；两个模拟器上打开阅读页截图。全部用 `nice -n 19`，同时最多两件。

## 6. 真机要看的（写进 tasks/todo.md）

1. iPhone、iPad：阅读页顶栏和主程序一样高、一样颜色；返回、大纲、卡片能点；滑动流畅。
2. 安卓平板：同上；TLHC 下网页滚动不卡、不花屏；转屏后网页大小对。
3. 网页里的点按：链接（同目录的 `.md`、网址）在平台视图里一点就开，长按选字不误开。
4. iPad 接键盘：阅读页开着时打字不进下面的终端。
5. Safari Web 检查器 / `chrome://inspect`：阅读页没有任何请求。
6. 「生成卡片」整条：会话收到一句话、卡片写好后顶栏出现「卡片」。

## 7. 截图

`2026-12-10-rapp-reader-toolbar-shots/`：改之前、改之后，iOS 模拟器和安卓模拟器各一张主程序、一张阅读页。阅读页要有别的设备取来的副本才能开，模拟器上没有，所以用一个只给开发用的入口 `gui/lib/dev/reader_demo.dart`（`flutter run -t`）：把一份示例 Markdown 写进副本目录再调 `openView`，走的是正式的代码路径。截不了的在 §9 写明。

## 8. 留给实现时定的

- `BarIcon` 放哪个文件、`DocBar` 在很窄时的取舍（先藏文件名）。
- 安卓用 `AndroidView`（TLHC）还是 `PlatformViewLink` + 混合合成：先 TLHC，真机不行再换。
- `compute` 数标题的时机和缓存。

## 9. 实现时定的（2026-12-10，feat/reader-toolbar）

东家让实现者自己定，没有逐条确认。不同意就改。

1. **做法选 A**（§4.2）：网页视图嵌进 Flutter，iOS `UiKitView`、安卓 `AndroidView`（TLHC），视图类型 `rapp/reader`，手势全给网页（`EagerGestureRecognizer`）。
2. **按钮大小同 TopBar**：`barIcon`（`gui/lib/ui/bar_icon.dart`）是函数不是组件，key 落在 `IconButton` 上，TopBar 原有测试不用改。点按区 48×48、图标 20，和 TopBar 一样；原来查看页文字按钮的 56（`phoneTap`）不再用，测试改成查 `barIconTap`。
3. **按钮全是图标 + 提示文字**（tooltip 和读屏名都是中文词），不再是文字按钮；图标见 §3.1 的表。「卡片」「生成卡片」从栏下面那一行挪进顶栏，栏下只留「文档后来改过」以外的一句话（「已经请它写了…」等）和「这是…取的」。
4. **iOS 的新类放在 `WebPreview.swift` 里**（`ReaderPane`、`ReaderFactory`、`NoReader`），没有新建 `ReaderView.swift`：新文件要改 Xcode 工程文件，收益不大。安卓新建了 `ReaderView.kt`。
5. **插件对阅读页只留弱引用**（iOS `NSMapTable` strongToWeak；安卓在 `dispose` 里移除），页面关了 Flutter 释放视图，原生跟着没了，不再需要 `readerClosed`。
6. **主题只给颜色，不给深浅**：应用的三套主题全是深色（`themeDataFor` 一律 `ColorScheme.dark`），页面固定用深色的代码高亮和图表，颜色取 `bg、text、muted、line、float.first（raise）、accent（link）、warn`。浏览器规格 §15 第 5 条作废。主题在打开时给一次；阅读页开着时换主题，要关了再开才变。
7. **大纲能不能用**：Dart 用 `hasOutline` 粗数 ATX 和 setext 标题（跳过围栏代码），够两个就有「大纲」；页面自己列出真正的标题。和页面的算法差在 HTML 写的标题、引用块里的标题这类边角，最多是按钮多出来、点开只有一项。
8. **面板开关是切换**：`rapp.panel('outline')` 已经开着就关；顶栏按钮不显示开没开。
9. **页面里的「这里打不开这个链接」仍由页面自己提示**（出目录的链接，页面判断，不经过应用）；应用说的话改用 Flutter 的 SnackBar。
10. **网页视图背景透明**，加载前透出 Flutter 的底色，没有白闪。
11. **打不开就退回**：非 iOS/安卓、文件读不了 → 直接 Flutter 查看页；原生造不出视图或网页进程连挂两次 → `readerFailed`，当前页换成查看页。
12. **副本页（HTML）不动**，仍是原生整屏外壳和原生的「完成/分享」。它的栏和 DocBar 不一样，留到第 2 段（一叠页）一起改。
13. **开发入口** `gui/lib/dev/reader_demo.dart` 留在仓库里（不进正式包的入口，只有 `flutter run -t` 才用），截图和以后在模拟器上看阅读页都靠它。

## 10. 截图

用 `gui/lib/dev/reader_demo.dart` 打开同一份示例文档。iOS 是 iPhone 18 Pro 模拟器；安卓是用 rapp-small-36 同一个系统镜像临时建的模拟器（已有的两个模拟器里装着别的签名的 rApp，没动它们，截完就删了）。安卓「改之前，主程序」截到的是启动画面，主程序这次没改，看「改之后」那张即可。

| | iOS 模拟器 | 安卓模拟器 |
| --- | --- | --- |
| 改之前，主程序 | ![](2026-12-10-rapp-reader-toolbar-shots/before-ios-main.png) | ![](2026-12-10-rapp-reader-toolbar-shots/before-android-main.png) |
| 改之前，阅读页：原生一栏 + 网页一栏 | ![](2026-12-10-rapp-reader-toolbar-shots/before-ios-reader.png) | ![](2026-12-10-rapp-reader-toolbar-shots/before-android-reader.png) |
| 改之后，主程序 | ![](2026-12-10-rapp-reader-toolbar-shots/after-ios-main.png) | ![](2026-12-10-rapp-reader-toolbar-shots/after-android-main.png) |
| 改之后，阅读页：一条 DocBar，颜色跟主题 | ![](2026-12-10-rapp-reader-toolbar-shots/after-ios-reader.png) | ![](2026-12-10-rapp-reader-toolbar-shots/after-android-reader.png) |
| 改之后，点顶栏「大纲」 | — | ![](2026-12-10-rapp-reader-toolbar-shots/after-android-outline.png) |

顺带看到的（不是这次的事）：示例里的行内公式 `$E = mc^2$` 两个平台改前改后都没排成公式，原样显示。记进 todo。
