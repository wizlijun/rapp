# 内置浏览器 · 一个浏览器（手机和平板）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 手机和平板上，网址、阅读页、取来的 HTML、查看页都放进同一叠 Flutter 页面（一个浏览器），顶栏都是 DocBar；网页用留登录的仓，文件页用不留的仓。

**Architecture:** 叠由 Flutter 叠（规格 §16「和前面几节不同的地方」）：现有 Navigator 上的一组路由，由 `BrowserStack` 记账、限 20 页、「完成」一次拿掉。原生只提供三种平台视图：`rapp/reader`（已有）、`rapp/copy`（新，替掉 `WebPreview` 的原生整屏外壳）、`rapp/web`（新）。所有「在这个浏览器里开网址」都走 `openLink(context, url, {device})`。

**Tech Stack:** Flutter（UiKitView / AndroidView TLHC）、Swift WKWebView、Kotlin WebView + `androidx.webkit`（Profile）、vitest（guard）。

**Spec:** `docs/superpowers/specs/2026-12-09-rapp-built-in-browser-design.md` §16（背景 §4–§7、§15），以及 `docs/superpowers/specs/2026-12-10-rapp-reader-toolbar-design.md`（阅读页已是 `ReaderPage` + 平台视图 + DocBar）。

## Global Constraints

- 只做 iOS、iPadOS、安卓（手机和平板）。Mac、Linux、Windows 不动；`cfg(windows)` 的代码不改。
- 给用户看的字全是中文、短、用界面上的词。本计划里写死的文字照抄，不要改写。
- 不改版本号、不打 tag、不 push。
- 这台 Mac 负载重：每个编译、测试都加 `nice -n 19`，同时最多 1–2 件重活。
- PATH 要有 `~/.cargo/bin` 和 `/Users/bruce/development/flutter/bin`。Dart 测试：`cd gui && nice -n 19 flutter test <file>`。
- iOS 原生测试：先 `nice -n 19 scripts/build-ios.sh sim`，再 `nice -n 19 xcodebuild test -workspace gui/ios/Runner.xcworkspace -scheme Runner -destination 'platform=iOS Simulator,id=BB700080-C048-48C8-8B0D-A79D86EF42EA' -only-testing:RunnerTests`。
- 安卓 JVM 测试：`cd gui/android && nice -n 19 ./gradlew :app:testDebugUnitTest`；改了 `gui/android/` 合并前跑 `nice -n 19 scripts/build-android.sh debug`。
- `gui/pages/src`、`static` 本计划不改；若改了必须 `npm run build`（`pages_digest_test`）。`gui/pages/test/guard.test.ts` 不在摘要里，改它不用重打包。
- 内置页（阅读页、副本页）不发网络请求；没有脚本消息通道（iOS 无 `WKScriptMessageHandler`，安卓无 `addJavascriptInterface` / 消息端口），网页视图同样不加。
- §4.4 拦截表照旧（脚本自己跳的不理、`file:` 和别的应用不理、证书坏的不开、话筒相机定位拒绝、对话框取消、下载不接）。
- iOS 不新建 Swift 文件（要改 Xcode 工程文件，阅读页顶栏 §9 第 4 条同理）：新类都放进 `gui/ios/Runner/WebPreview.swift`。
- 测试先行；每个任务结束提交，信息结尾 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。

## Review Focus

1. **叠满 20 页时被拿掉的那页**：它的平台视图要释放（原生 `dispose` 被调），`openView` 的 Future 要结束，不能挂着。测在 Task 2。
2. **网页能退时按安卓返回键 / 点「返回」**：只让网页后退，不拿掉这页；退到头再按才拿掉。测在 Task 3。
3. **安卓不支持多份数据的设备**：网页和文件页共用默认那份；一叠里还有页开着时不能清，全关掉才清。测在 Task 7（`DefaultWebData` 计数）。
4. **别的设备的本机地址**：`http://127.0.0.1:3000`、`http://localhost`、`http://[::1]:8080`、`http://0.0.0.0`、`http://foo.localhost` 从别的设备来时不开页、只提示；`http://192.168.1.2` 照常开。测在 Task 3。
5. **副本页里脚本自己跳到网址**：不放网页、不交给 Dart；人点的才放。测在 Task 6、7（原生 decide 表）。

---

## 新文件

`gui/lib/view/browser.dart`（叠）、`web_page.dart`（网页和 `openLink`）、`copy_page.dart`（副本页）、`web_data_row.dart`（清除网页数据）；安卓 `PagePanes.kt`（`CopyPane`、`WebPane`、两个仓）。iOS 不加文件。各任务的 Files 写全了要改的地方。

## 通道约定（所有任务共用）

平台视图（创建参数都用 `StandardMessageCodec`）：

| 视图 | 创建参数 | 外壳 → Dart | Dart → 外壳 |
| --- | --- | --- | --- |
| `rapp/reader`（已有） | `id`、`path`、`doc`、`theme` | `readerOpen{id,rel}`、`readerFailed{id}`、**新** `pageUrl{id,url}` | `readerBeside`、`readerPanel` |
| `rapp/copy`（新） | `id`、`path`（`files/from/` 下的副本） | `pageUrl{id,url}`、`webState{id,url,canBack,canForward}`、`pageFailed{id}` | `pageBack{id}` |
| `rapp/web`（新） | `id`、`url` | `webState{…}`、`webTell{id,text}`、`pageFailed{id}` | `pageBack{id}`、`pageForward{id}` |

通道方法（`rapp/ios`、`rapp/android`）：去掉 `openHtml`；加 `pageBack{id}`、`pageForward{id}`、`shareUrl{url}`、`clearWebData`（清完才返回）、`webKeepsLogin` → bool（iOS 恒 true；安卓 = 支持 `MULTI_PROFILE`）。原生 → Dart 的方法名以 `reader`、`page`、`web` 开头的，都进 `pageEvents`。

`webTell` 只有两句，原生写死：下载 → `这里不能下载，点「在浏览器打开」`；证书有问题 → `这个网站的证书有问题，没有打开`。

---

### Task 1：通道：PageEvent 和新方法（Dart）

**Files:**
- Modify: `gui/lib/mobile_channel.dart`、`gui/lib/ios_channel.dart`、`gui/lib/android_channel.dart`、`gui/lib/view/reader.dart`（只改名）
- Test: `gui/test/ios_channel_test.dart`、`gui/test/android_channel_test.dart`、`gui/test/mobile_channel_test.dart`（新）、`gui/test/view/reader_test.dart`（改名）

**Interfaces:**
- Produces:
  - `sealed class PageEvent { final String id; static PageEvent? of(String method, Object? arguments); }`（`ReaderEvent` 改名，全仓库跟着改）
  - 子类：`ReaderOpen(id, rel)`、`ReaderFailed(id)`（不变）；`PageUrl(id, String url)`；`PageFailed(id)`；`WebState(id, {required String url, required bool canBack, required bool canForward})`；`WebTell(id, String text)`
  - `MobileChannel`：`Stream<PageEvent> get pageEvents`（替 `readerEvents`）、`Future<void> pageBack(String id)`、`Future<void> pageForward(String id)`、`Future<void> shareUrl(String url)`、`Future<void> clearWebData()`、`Future<bool> webKeepsLogin()`。`openHtml` 这一步**先留着**（Task 4 去掉）。
  - 安卓的 `shareUrl` 包在 `withSystemUi(..., hold: _held)` 里（同 `share`）；`pageBack`、`pageForward`、`clearWebData`、`webKeepsLogin` 不包。`webKeepsLogin` 遇 `MissingPluginException` 或 null 答 false（安卓）/ true（iOS）。

- [ ] **Step 1: 写失败的测试**
  - `mobile_channel_test.dart` `PageEvent.of parses every event the shells send`：
    - `of('pageUrl', {'id':'w1','url':'https://e.test/a'})` 是 `PageUrl`，`url == 'https://e.test/a'`
    - `of('webState', {'id':'w1','url':'https://e.test/','canBack':true,'canForward':false})` → `WebState`，三个字段对上
    - `of('webTell', {'id':'w1','text':'x'})` → `WebTell`；`of('pageFailed', {'id':'w1'})` → `PageFailed`
    - `of('pageUrl', {'id':'w1'})`（缺 url）、`of('webState', {'url':'x'})`（缺 id）、`of('other', {'id':'w1'})` 都是 null；`webState` 缺 `canBack` 时当 false。
  - `ios_channel_test.dart` / `android_channel_test.dart`：调 `pageBack('w1')`、`pageForward('w1')`、`shareUrl('https://e.test')`、`clearWebData()` 后，记下的调用依次是 `('pageBack', {'id':'w1'})`、`('pageForward', {'id':'w1'})`、`('shareUrl', {'url':'https://e.test'})`、`('clearWebData', null)`；原生调 `webState` 时 `pageEvents` 收到一个 `WebState`，`events` 什么都没收到；安卓 `shareUrl` 之后 `systemUiActive == true`。
- [ ] **Step 2: 跑测试，确认失败**（`flutter test test/mobile_channel_test.dart test/ios_channel_test.dart test/android_channel_test.dart`，编译错误：没有 PageEvent）
- [ ] **Step 3: 实现**。分发条件从 `startsWith('reader')` 改成 `RegExp(r'^(reader|page|web)[A-Z]')`。`reader.dart` 里 `readerEvents` → `pageEvents`，`switch` 加 `_ => {}`；`reader_test.dart` 的假通道跟着改名。
- [ ] **Step 4: 跑这三个和 `test/view/reader_test.dart`，全过；`flutter analyze` 无新问题**
- [ ] **Step 5: 提交** `feat(gui): 页面事件改名 PageEvent，通道加 pageBack/pageForward/shareUrl/clearWebData/webKeepsLogin`

### Task 2：一叠页 BrowserStack 和 DocBar 的新动作（Dart）

**Files:**
- Create: `gui/lib/view/browser.dart`
- Modify: `gui/lib/view/doc_actions.dart`、`gui/lib/view/reader.dart`（`openView`、`openReader`、DocBar）、`gui/lib/view/viewer_page.dart`（`openViewer`、DocBar）、`video_page.dart`（有返回按钮才加「完成」）
- Test: `gui/test/view/browser_test.dart`（新）、`gui/test/view/doc_actions_test.dart`

**Interfaces:**
- Produces（`browser.dart`）：
  - `const browserCap = 20;`
  - `class BrowserStack { static BrowserStack of(NavigatorState nav); int get depth; bool get open; Future<void> push(WidgetBuilder page); void replace(Route<dynamic> old, WidgetBuilder page); void done(); }`，每个 NavigatorState 一个（`Expando`）。
  - `Future<void> openInBrowser(BuildContext context, WidgetBuilder page)` = `BrowserStack.of(Navigator.of(context)).push(page)`；Future 在这一页离开（被 pop、被「完成」拿掉、被上限挤掉）时结束。
  - `void closeBrowser(BuildContext context)` = 当前 Navigator 的 `done()`。
- Produces（`doc_actions.dart`）：`DocAction.forward('forward', Icons.chevron_right, '前进')`、`DocAction.browser('browser', Icons.open_in_browser, '在浏览器打开')`、`DocAction.done('done', Icons.close, '完成')`；`DocBar({..., VoidCallback? onDone})`：非 null 时「完成」放在最右，在 `items` 之后。
- Consumes：无。

做法：叠在调用方原来用的 Navigator 上（`Navigator.of(context)`），不另套。路由是 `MaterialPageRoute<void>` 的子类 `_BrowserRoute`，`didPop`、`dispose` 时从账上去掉。`push` 先推，`depth > browserCap` 就 `removeRoute` 最底下那页；`done()` 把其余 `removeRoute`、最上面那页 `pop`；`replace` 占原来的位置（阅读页 `ReaderFailed` 换查看页用）。返回键、右滑是普通 pop。

- [ ] **Step 1: 写失败的测试**（`browser_test.dart`，页面用一个会记 `dispose` 的 `_Page(n)`）
  - `opening while it is open puts the page on top`：开 `_Page(1)`，再从 `_Page(1)` 的 context 开 `_Page(2)` → `depth == 2`，屏上是 2；pop → 屏上是 1，`depth == 1`。
  - `it holds 20 pages and lets the bottom one go`：连开 21 页 → `depth == 20`；`_Page(1)` 的 State 已 dispose；第 1 页的 `openInBrowser` Future 已完成；第 2 页还在。
  - `done closes them all and leaves what was under`：底下是 `Text('home')`，开 3 页，`closeBrowser` 后 `pumpAndSettle` → 只剩 'home'，`depth == 0`、`open == false`，三页都 dispose。
  - `the system back takes one page`：开 2 页，`tester.binding.handlePopRoute()` → `depth == 1`。
  - `doc_actions_test.dart`：`onDone` 非 null 时 `doc-done` 在最后一个 item 右边（`getTopLeft().dx`），tooltip `完成`；null 时没有。「每个动作」那条遍历 `values`，自动覆盖新动作。
  - `reader_test.dart` / `viewer_page_test.dart` 各加一条：页上有 `doc-done`，点了回到底下的 'home'。
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现** `browser.dart`、新动作；`openReader`、`openViewer` 改用 `openInBrowser`；`ReaderPage`、`ViewerPage` 的 DocBar 传 `onDone: () => closeBrowser(context)`；`ReaderFailed` 改用 `BrowserStack.replace`。
- [ ] **Step 4: 跑 `test/view/` 整个目录，全过**
- [ ] **Step 5: 提交** `feat(gui): 一个浏览器：阅读页和查看页放进同一叠，最多 20 页，「完成」一次关掉`

### Task 3：网页 WebPage 和入口 openLink（Dart）

**Files:**
- Create: `gui/lib/view/web_page.dart`
- Test: `gui/test/view/web_page_test.dart`（新）

**Interfaces:**
- Consumes：Task 1 的 `PageEvent`、`pageBack`、`pageForward`、`shareUrl`；Task 2 的 `openInBrowser`、`closeBrowser`、`DocAction`。
- Produces：
  - `@visibleForTesting bool browserHere = Platform.isIOS || Platform.isAndroid;`
  - `@visibleForTesting Widget Function(Map<String, Object?> params) webView`（viewType `rapp/web`，做法同 `reader.dart` 的 `_platformView`）
  - `@visibleForTesting Future<void> Function(String url) systemBrowser = openUrl;`
  - `bool isLoopback(String host)`：`localhost`、`*.localhost`、`127.0.0.0/8`、`::1`（带不带方括号）、`0.0.0.0`，不分大小写。
  - `String webTitle(String url)`：`Uri.host`，去掉开头的 `www.`；解析不了就原样。
  - `String loopbackWords(String device)`：`device` 非空 → `'这个地址在 $device 上，这里打不开'`；空 → `'这个地址在那台设备上，这里打不开'`。
  - `Future<void> openLink(BuildContext context, String url, {String? device, MobileChannel? channel})`：
① `!browserHere` 或不是 http/https → `systemBrowser(url)`；② `device != null`（来自别的设备；名字不知道传 ''）且 `isLoopback(host)` → SnackBar `loopbackWords(device)`，不开页（以后「临时借端口」挂在这一步前）；③ 否则 `openInBrowser(context, (_) => WebPage(url, channel: …))`。
  - `class WebPage extends StatefulWidget { const WebPage(this.url, {super.key, required this.channel}); }`

WebPage 的样子：`Scaffold(bg: t.bg)` → `KeepKeys` → `SafeArea` → Column：DocBar（title `webTitle(当前网址)`，items：`forward`（`canForward` 为 false 时灰）、`browser`、`share`，`onDone`）、`Expanded(webView({'id': id, 'url': url}))`。外面一层 `PopScope(canPop: !_canBack, onPopInvokedWithResult: (didPop, _) { if (!didPop) channel.pageBack(id); })`；「返回」= `Navigator.maybePop`，和安卓返回键、iOS 右滑同一条路（网页能退时右滑归 WKWebView 自己的手势）。「当前网址」= 最近一个 `WebState.url`，没有就是打开时的 `url`；「在浏览器打开」「分享」都用它。`WebTell` → SnackBar 原文；`PageFailed` → 这一页 pop，并 `systemBrowser(当前网址)`。id：`'w${microsecondsSinceEpoch}-${n++}'`。

- [ ] **Step 1: 写失败的测试**（假通道记下 `pageBack` / `pageForward` / `shareUrl`；`webView` 换成记参数的 `SizedBox`；`systemBrowser` 换成记网址的）
  - `isLoopback`：true —— `localhost`、`LOCALHOST`、`foo.localhost`、`127.0.0.1`、`127.5.0.1`、`::1`、`[::1]`、`0.0.0.0`；false —— `192.168.1.2`、`10.0.0.1`、`example.com`、`localhost.example.com`、`128.0.0.1`。
  - `webTitle`：`'https://www.example.com/a?b'` → `'example.com'`；`'https://WWW.Example.com'` → `'example.com'`；`'https://docs.flutter.dev/x'` → `'docs.flutter.dev'`；`'http://[::1]:8080/'` → `'::1'`。
  - `a loopback address of another device is not opened`：`openLink(c, 'http://127.0.0.1:3000/', device: 'mac-mini')` → 屏上有 `'这个地址在 mac-mini 上，这里打不开'`，没有 WebPage，`webView` 没被调；`device: ''` → `'这个地址在那台设备上，这里打不开'`；`'http://localhost:5173'` 不带 `device` → 开了 WebPage。
  - `elsewhere and for other schemes the system browser opens it`：`browserHere = false` 时 `'https://e.test'` → `systemBrowser` 收到它；`browserHere = true` 时 `'mailto:a@b.c'` → 同样交给它。
  - `the bar says the domain and follows the page`：开 `'https://www.example.com/a'` → 标题 'example.com'，创建参数 `{'id': <String>, 'url': 'https://www.example.com/a'}`；`doc-forward` 灰；推 `WebState(id, url: 'https://m.test/b', canBack: true, canForward: true)` → 标题 'm.test'，`doc-forward` 能点，点了 `pageForward(id)`。
  - `back goes back in the page first`：canBack true 时点 `doc-back` → 记下 `pageBack(id)`、页还在；`handlePopRoute()` 同样；推 canBack false 后再点 → 页没了。
  - `open in browser and share use the page's address now`：推 `WebState(url: 'https://m.test/b')` 后点 `doc-browser` → `systemBrowser` 收到 `'https://m.test/b'`；点 `doc-share` → `shareUrl('https://m.test/b')`。
  - `what the shell tells is shown, and a page that cannot be goes to the system browser`：`WebTell(id, '这里不能下载，点「在浏览器打开」')` → 屏上有这句；`PageFailed(id)` → 页没了，`systemBrowser` 收到当前网址；别的 id 的事件不理。
  - `done closes the whole stack`：底下 'home'，开一张 WebPage 再从它开一张 → 点 `doc-done` → 只剩 'home'。
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现**
- [ ] **Step 4: 跑 `test/view/web_page_test.dart`，全过**
- [ ] **Step 5: 提交** `feat(gui): 内置浏览器里的网页：顶栏写域名，返回先在网页里退；别的设备的本机地址先提示`

### Task 4：副本页 CopyPage，HTML 进这一叠（Dart）

**Files:**
- Create: `gui/lib/view/copy_page.dart`
- Modify: `gui/lib/view/show_copy.dart`（HTML 走 `view`）、`gui/lib/view/reader.dart`（`openView` 分派 HTML）、`mobile_channel.dart` / `ios_channel.dart` / `android_channel.dart`（去掉 `openHtml`；安卓 `systemUi` 的注释跟着改）
- Test: `gui/test/view/copy_page_test.dart`（新）、`gui/test/view/show_copy_test.dart`、`gui/test/term/open_file_test.dart`（`openHtml` 那几条，约 847–893 行）、两个 channel 测试（删 `openHtml` 用例）

**Interfaces:**
- Consumes：Task 1–3。
- Produces：
  - `@visibleForTesting Widget Function(Map<String, Object?> params) copyView`（viewType `rapp/copy`，同 `webView` 的做法）
  - `class CopyPage extends StatefulWidget { const CopyPage(this.file, {super.key, required this.channel}); final ViewFile file; }`
  - `openView(context, f)` 的分派（`reader.dart`）：markdown/text → 阅读页（打不开退查看页，同现在）；image、视频预览 → `openViewer`；html → `CopyPage`（`!readerHere` 时走 `mobileChannel.openFile`，同 `_openBySystem`）。
  - `showCopy`：`ViewKind.html` → `await view(f)`（不再 `openHtml`）。

CopyPage：DocBar（title `nameOf(file.source)`，items：`share`（`channel.share(file.path)`），`onDone`），有 `staleLine` 时栏下一行 `t.warn`（同 ReaderPage），下面 `copyView({'id': id, 'path': file.path})`。返回同 WebPage：`PopScope` + `WebState.canBack` → `pageBack`。`PageUrl` → `openLink(context, url, device: file.deviceName)`（`deviceName` 在 Task 5 加；本任务先传 `''`，Task 5 换掉）。`PageFailed` → pop，再 `channel.openFile(file.path)`，抛 `PlatformException(no_app)` 就 `share`（同 `_openBySystem`）。

- [ ] **Step 1: 写失败的测试**
  - `copy_page_test.dart`：开 `ViewFile(path: '$dir/a.html', source: '/w/a.html', device: '1', staleLine: '这是 12月9日 10:00 取的')` → 标题 'a.html'、那行字在、创建参数 `{'id': <String>, 'path': '$dir/a.html'}`；点 `doc-share` → `share('$dir/a.html')`；`PageUrl(id, 'https://e.test/x')` → 叠上多一张 WebPage（`depth == 2`，标题 'e.test'）；`WebState(canBack: true)` 后点返回 → `pageBack`、页还在；`PageFailed` → 页没了、`openFile('$dir/a.html')` 被调。
  - `show_copy_test.dart`：一个 `.html` 副本 → `view` 被调一次、通道上没有 `openHtml`；通过 `openView` 开它 → 屏上是 CopyPage。
  - `open_file_test.dart`：原来断言 `[('openHtml', …)]` 的几条改成断言 `view` 收到这个 HTML；原来「openHtml 失败退到 openFile、再退到 share」的两条删掉（退路挪到了 CopyPage 的 `PageFailed`，由上面那条测）。
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现**；`grep -rn openHtml gui/lib gui/test` 应为空。
- [ ] **Step 4: 跑 `test/view/ test/term/open_file_test.dart test/ios_channel_test.dart test/android_channel_test.dart`，全过**
- [ ] **Step 5: 提交** `feat(gui): 取来的 HTML 放进同一个浏览器，顶栏用 DocBar`

### Task 5：网址都进这个浏览器；设置里「清除网页数据」（Dart）

**Files:**
- Create: `gui/lib/view/web_data_row.dart`
- Modify: `gui/lib/view/show_copy.dart`、`gui/lib/term/open_file.dart`（约 242、508 行）、`gui/lib/files/from_list.dart`（约 145 行）、`gui/lib/view/reader.dart`、`viewer_page.dart`（约 141、212、222 行）、`copy_page.dart`、`gui/lib/phone/settings_page.dart` 和 `gui/lib/ui/side_panel.dart`（都在 `FromSizeRow` 后；全局设置只在 iOS/安卓）
- Test: `gui/test/view/reader_test.dart`、`viewer_page_test.dart`、`gui/test/term/open_file_test.dart`、`gui/test/view/web_data_row_test.dart`（新）

**Interfaces:**
- Consumes：Task 3 的 `openLink`、`browserHere`、`systemBrowser`；Task 1 的 `clearWebData`、`webKeepsLogin`。
- Produces：
  - `ViewFile({..., this.deviceName = ''})`：那台设备叫什么；`''` 是不知道。`FileOpener` 造 ViewFile 时传 `deviceName`；`from_list.dart` 有现成的名字就传，没有传 ''；`_follow`、`viewer_page.dart:141` 往下传。
  - `openTarget` 的 `UrlTarget` → `unawaited(openLink(context, url, device: opener?.deviceName ?? ''))`（手机、平板上的会话都在别的设备上；电脑上行为不变）。
  - ReaderPage：`PageUrl` → `openLink(context, url, device: file.deviceName)`；`_follow` 的 `view` 改成 `(n) => openView(context, n, channel: _ch)`（图片不再交给系统预览，规格 §16 第 7 条）。
  - ViewerPage：`_follow` 的网址 → `openLink(context, ref, device: _file.deviceName)`；同目录文件 → `openView`。
  - CopyPage：`PageUrl` 的 `device` 换成 `file.deviceName`。
  - `class WebDataRow extends StatelessWidget { const WebDataRow({super.key, required this.style, this.channel}); }`：一行「清除网页数据」（key `web-data-clear`，高同旁边几行）。点了弹框：标题 `清除网页数据？`，正文 `网页里的登录会退出`，按钮 `取消`（key `web-data-cancel`）、`清除`（key `web-data-ok`）；清完 SnackBar `网页数据已清除`，失败 `没有清掉`。`webKeepsLogin()` 为 false 时行下一行 `t.muted`：`这台设备的网页不留登录，关掉浏览器就清掉`。

- [ ] **Step 1: 写失败的测试**
  - `reader_test.dart`：`PageUrl(id, 'https://e.test/a')` → 叠上多一张 WebPage，标题 'e.test'；`PageUrl(id, 'http://localhost:3000')`（文件 `deviceName: 'mac-mini'`）→ 屏上 `'这个地址在 mac-mini 上，这里打不开'`、没有 WebPage；`ReaderOpen(id, 'p.png')`（目录里有 p.png）→ 叠上多一张 ViewerPage、`openFile` 没被调。
  - `viewer_page_test.dart`：点正文里 `[x](https://e.test/a)` → WebPage。
  - `open_file_test.dart` `a tapped url opens in the browser here`：`browserHere = true`，`openTarget(c, UrlTarget('https://e.test'), opener)`（opener `deviceName: 'mac-mini'`）→ WebPage；`UrlTarget('http://127.0.0.1:8080')` → `'这个地址在 mac-mini 上，这里打不开'`；`browserHere = false` → `systemBrowser` 收到网址（原有那条换成这个）。
  - `web_data_row_test.dart`：点行 → 弹框；`web-data-cancel` → 没清；`web-data-ok` → `clearWebData` 调一次，屏上 `网页数据已清除`；`clearWebData` 抛错 → `没有清掉`；`webKeepsLogin` 为 false → 说明那行在，为 true → 不在。
- [ ] **Step 2: 跑，确认失败**
- [ ] **Step 3: 实现**
- [ ] **Step 4: 跑 `flutter analyze` 和整个 `flutter test`，全过**（整套跑一次，`nice -n 19`）
- [ ] **Step 5: 提交** `feat(gui): 终端、阅读视图、文档里的网址都在内置浏览器里开；设置加「清除网页数据」`

### Task 6：iOS 外壳：副本页、网页两种平台视图

**Files:**
- Modify: `gui/ios/Runner/WebPreview.swift`、`IosPlugin.swift`、`RappViewController.swift`（约 76 行 `keysCovered`）
- Test: `gui/ios/RunnerTests/RunnerTests.swift`（约 518–600 行）

**Interfaces:**
- Consumes：「通道约定」。
- Produces：
  - `enum WebPreview`：原 `UINavigationController` 子类拆掉，只留命名空间。`enum Kind { case copy, reader, web }`；`enum Decision: Equatable { case allow, cancel; case web(URL); case open(rel: String) }`（`.browser` 改名 `.web` =「放一张网页」）；`decide`、`allowed`、`offline` 签名不变。`.web` 类：http/https（任何框架、不看点没点）→ `.allow`；子框架的 `about:`、`data:`、`blob:` → `.allow`；其余 `.cancel`。
  - `final class CopyPane: NSObject, FlutterPlatformView`，`init(_ file: URL)`：从原 `WebPreview.init` 搬（`.nonPersistent()`、`PageFiles(dir)`、`Taps`、边缘手势后退、新窗口在本页开、拒绝话筒相机）；`var told: (String, [String: Any]) -> Void`；`var tapped: () -> Bool`（默认 `taps.justNow || UIAccessibility.isVoiceOverRunning`，测试注入）；`.web(url)` → `told("pageUrl", ["url": …])`；`func back()`；KVO `url`、`canGoBack`、`canGoForward` → `webState`；进程退出重载一次，再退出 `pageFailed`。
  - `final class WebPane: NSObject, FlutterPlatformView`，`init(_ url: URL)`：`WKWebsiteDataStore.default()`，不设 scheme handler、不加内容规则；边缘手势后退；`back()`、`forward()`；`webState` 同上；`targetFrame == nil` 的 http/https 在本页 load，`createWebViewWith` 返回 nil。`static func isDownload(canShow: Bool, disposition: String?) -> Bool`（不能显示，或 disposition 以 `attachment` 开头，不分大小写）→ `.cancel` + `webTell` 下载那句。证书：`didReceive challenge` 一律 `.performDefaultHandling`；`didFailProvisionalNavigation` 的错误码在 `NSURLErrorServerCertificate*`、`NSURLErrorClientCertificateRejected`、`NSURLErrorSecureConnectionFailed` 里 → `webTell` 证书那句。alert/confirm/prompt 立刻 `()` / `(false)` / `(nil)`；话筒相机 `.deny`；进程退出同副本页。
  - `PaneFactory`（`ReaderFactory` 改名，三种视图共用）；`ReaderPane` 的 `.web(url)` → `told("pageUrl", …)`，去掉 `openInBrowser`。
  - `IosPlugin`：登记 `rapp/copy`（`fetched(path, in: fromOthers)` 过不了 → `pageFailed` + `NoReader`）、`rapp/web`（不是 http/https 同样）；copy/web 的 pane 放一个 `NSMapTable<NSString, AnyObject>.strongToWeakObjects()`；方法 `pageBack`、`pageForward`、`shareUrl`（`UIActivityViewController(activityItems: [URL])`，popover 同 `share`）、`clearWebData`（`default().removeData(ofTypes: allWebsiteDataTypes(), modifiedSince: .distantPast)` 完成后 `result(nil)`）、`webKeepsLogin` → true；删 `openHtml`。
  - `keysCovered` 去掉 `c is WebPreview`（页面在 Flutter 里，按键由 `KeepKeys` 管）。

- [ ] **Step 1: 写失败的测试**
  - `testAWebPageGoesAnywhereOnTheWebAndNowhereElse`：`decide("https://e.test/a", kind: .web, tapped: false)` → `.allow`；`http://e.test` 子框架 → `.allow`；`about:blank` 子框架 `.allow`、主框架 `.cancel`；`file:///etc/hosts`、`rapp-copy://page/a.html`、`rapp-app://reader/index.html`、`weixin://x`、`tel:1` → `.cancel`。
  - 原阅读页、副本页的表：`.browser(…)` 改 `.web(…)`，其余不变（脚本自己跳的仍 `.cancel`）。
  - `testTheTwoStoresAreApart`：`WebPane(…).web.configuration.websiteDataStore` `=== WKWebsiteDataStore.default()`、`isPersistent`；`CopyPane`、`ReaderPane` 的 `isPersistent == false`。
  - `@MainActor testACopyPageHandsATappedAddressToTheApp`：`tapped = { true }`，用 https 的假 `WKNavigationAction` 调 `decidePolicyFor` → `told` 收到 `("pageUrl", ["url": "https://e.test/x"])`，结果 `.cancel`；`tapped = { false }` → 没告诉、`.cancel`。`ReaderPane` 同一条。
  - `testAWebPageTakesNoDownload`：`isDownload(canShow: false, disposition: nil)`、`(true, "Attachment; filename=a.html")` 为 true；`(true, nil)`、`(true, "inline")` 为 false。
  - `testTheAppAsksForNoLocation`：Info.plist 没有 `NSLocationWhenInUseUsageDescription`、`NSLocationAlwaysAndWhenInUseUsageDescription`（网页要定位因此直接被拒）。
- [ ] **Step 2: `build-ios.sh sim` 编不过或测试失败**
- [ ] **Step 3: 实现**
- [ ] **Step 4: `build-ios.sh sim` + RunnerTests 全过；`cd gui/pages && nice -n 19 npm test` 过**
- [ ] **Step 5: 提交** `feat(ios): 副本页和网页做成平台视图，网页用留登录的默认仓`

### Task 7：安卓外壳：副本页、网页、两个仓

**Files:**
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/PagePanes.kt`
- Modify: `WebPreview.kt`（删 Dialog 类 `WebPreview`，留 `fileIn`、`allowed`、`PageKind`、`Decision`、`decide`、`readerMayLoad`、`jsString`、`forgetWebData`、`QuietChrome`）、`ReaderView.kt`、`RappApplication.kt`（删 `openHtml`、`pages`、`open`，约 104–129、201、223、258–270 行）、`gui/android/app/build.gradle.kts`、`gui/pages/test/guard.test.ts`
- Test: `gui/android/app/src/test/kotlin/com/rapphub/rapp/WebPreviewTest.kt`、`PagePanesTest.kt`（新）

**Interfaces:**
- Consumes：「通道约定」。
- Produces：
  - `PageKind.WEB`；`Decision.Browser` 改名 `Decision.Web(url)`。`decide(WEB, …)`：http/https → `Allow`（不看手势、框架）；非主框架的 `about`、`data`、`blob` → `Allow`；其余 `Cancel`。
  - `internal const val WEB_PROFILE = "rapp-web"`
  - `internal object DefaultWebData { var open: Int; fun opened(clear: () -> Unit = ::forgetWebData); fun closed(clear: () -> Unit) }`：0→1 时先 `clear()`（上次被杀留下的），1→0 时 `clear()`，不减到负数。阅读页、副本页、没有多份数据时的网页：造出时 `opened`，`dispose` 或进程退出时 `closed { if (!dead) web.clearCache(true); forgetWebData() }`。`ReaderPane` 原来每次 `load`/`dispose` 的 `forgetWebData()` 去掉（§16 第 5 条）。
  - `internal object WebData { fun keepsLogin(): Boolean; fun clear(context: Context) }`：`keepsLogin` = `WebViewFeature.isFeatureSupported(MULTI_PROFILE)`。`clear`：支持时清 `ProfileStore.getInstance().getOrCreateProfile(WEB_PROFILE)` 的 `cookieManager`、`webStorage`，再临时造一个 `setProfile` 过的 WebView `clearCache(true)` 后 `destroy()`；不支持时只在 `DefaultWebData.open == 0` 时 `forgetWebData()`。
  - `internal class CopyPane(context, file, leave, told, gone) : PlatformView`：设置照原 Dialog 的 `load()`；客户端照原 `Client`，`Decision.Web` → `told("pageUrl", mapOf("url" to …))`；`doUpdateVisitedHistory` → `webState`；`onRenderProcessGone` → `dead = true`、`pageFailed`、返回 true；`back()`。
  - `internal class WebPane(context, url, told, gone) : PlatformView`：构造后**第一件事**：支持多份数据就 `WebViewCompat.setProfile(web, WEB_PROFILE)`（先 `getOrCreateProfile`），否则 `DefaultWebData.opened()`。JS、DOM storage 开；`allowFileAccess`、`allowContentAccess` 关。`shouldOverrideUrlLoading` 按 `decide(WEB)`；`onReceivedSslError` → `handler.cancel()` + `webTell` 证书那句；`setDownloadListener` → `webTell` 下载那句；`webState`、进程退出同副本页。`QuietChrome` 改成 `internal open class`（原单例处用 `QuietChrome()`），`WebChrome : QuietChrome` 加 `onPermissionRequest { it.deny() }`、`onGeolocationPermissionsShowPrompt` → `callback(origin, false, false)`。`back()`、`forward()`。
  - `RappApplication`：登记 `rapp/copy`、`rapp/web`（同 `reader`：参数不对或造不出 WebView → 主线程 `pageFailed` + `NoReader`）；`panes: MutableMap<String, PlatformView>`；方法 `pageBack`、`pageForward`、`shareUrl`（`ACTION_SEND`、`text/plain`、`EXTRA_TEXT`、`createChooser`，走 `leave`）、`clearWebData`、`webKeepsLogin`。`ReaderPane` 的 `Decision.Web` → `told("pageUrl", …)`。
  - `build.gradle.kts`：`implementation("androidx.webkit:webkit:<版本>")`，版本取动手那天 `https://dl.google.com/android/maven2/androidx/webkit/webkit/maven-metadata.xml` 最新稳定版（无 alpha/beta/rc），写进提交信息。
  - `guard.test.ts`：「Android has no androidx.webkit yet」改成 `Android uses androidx.webkit only for profiles`：`androidx.webkit` 只在 `gui/android/app/build.gradle.kts`，那一行匹配 `/"androidx\.webkit:webkit:\d+\.\d+\.\d+"/`；Kotlin 的 `import androidx.webkit.` 只有 `WebViewCompat`、`WebViewFeature`、`ProfileStore`、`Profile`。文件头注释跟着改。

- [ ] **Step 1: 写失败的测试**
  - `WebPreviewTest.aWebPageGoesAnywhereOnTheWebAndNowhereElse`：`decide(WEB, "https://e.test/a", "https", "/a", main = true, gesture = false, dir)` → `Allow`；`about:blank` 非主框架 `Allow`、主框架 `Cancel`；`file`（asset 和目录里的都算）、`intent`、`weixin`、`tel` → `Cancel`。原两条的 `Decision.Browser` 改 `Decision.Web`。
  - `PagePanesTest.defaultDataIsClearedOnlyWhenTheLastPageCloses`（每条前 `open = 0`）：`opened{c++}` → c == 1；再 `opened{c++}` → 1；`closed{c++}` → 1；`closed{c++}` → 2；多余的 `closed{c++}` → 2、`open == 0`。
  - `guard.test.ts` 新那条：没加依赖时 `npm test` 失败。
- [ ] **Step 2: `./gradlew :app:testDebugUnitTest` 失败**
- [ ] **Step 3: 实现**
- [ ] **Step 4: JVM 测试全过；`cd gui/pages && nice -n 19 npm test` 过；`nice -n 19 scripts/build-android.sh debug` 出 APK**
- [ ] **Step 5: 提交** `feat(android): 副本页和网页做成平台视图；网页用带名字的数据仓，文件页整叠关掉才清`

### Task 8：验证、记录、真机清单、合并

**Files:**
- Modify: `docs/superpowers/specs/2026-12-09-rapp-built-in-browser-design.md`（§16 末尾加「实现时定的」，照下面「Rulings」摘几条，一条一行）、`tasks/todo.md`

- [ ] **Step 1: 全套门禁（一次一件）**：`flutter analyze`；`flutter test`；`cd gui/pages && npm test`；`build-ios.sh sim` + RunnerTests；`./gradlew :app:testDebugUnitTest`；`build-android.sh debug`。负载导致的偶发失败单独重跑一次并记下。
- [ ] **Step 2: 模拟器上看一眼**（iOS 模拟器用 `gui/lib/dev/reader_demo.dart`：示例 Markdown 里加一个 `https://example.com` 链接，点开应在叠上放一张网页、顶栏写 example.com、「完成」回到原处）。截不了的写进 todo。
- [ ] **Step 3: `tasks/todo.md`**：在第一个「## 未经实机验证（交给用户验收）」下面最前面加一节：

```
### 内置浏览器 · 一个浏览器（feat/web-browser，2026-12-10）
iPhone、iPad、安卓手机、安卓平板各过一遍：
1. 终端里点 https://example.com：应用里开，顶栏写 example.com，有「前进」「在浏览器打开」「分享」「完成」；网页里的链接在本页走。
2. 网页里走几页后「返回」/安卓返回键/iOS 边缘右滑：先在网页里退，退到头才回终端。
3. Markdown 里点网址：网页压在阅读页上；「返回」回阅读页、位置还在；「完成」直接回终端。
4. 阅读页里点同目录的 .md、图片、.html：各放一页（图片带「原图」，HTML 顶栏是文件名）。
5. 取来的 HTML 里点网址：放一张网页；它的脚本自己跳网址不放。
6. 登录 GitHub，关浏览器、杀应用再开：还登录着（安卓设置里写了「不留登录」的设备除外）。
7. 「清除网页数据」→「清除」：再开已退出。手机在设置，平板在全局设置。
8. 别的设备的终端里点 http://localhost:3000：不开，提示「这个地址在〈设备名〉上，这里打不开」。
9. 连开 21 页：不卡不崩；返回到底是第 2 页。
10. 下载 zip：提示「这里不能下载…」；https://expired.badssl.com：不开，提示证书有问题。
11. 网页要相机、话筒、定位：都被拒，没有系统弹框。
12. iPad 接键盘：网页输入框能打字，字不进终端。
13. 安卓平板：网页滚动不卡不花屏，输入框能弹软键盘，转屏大小对。
14. Web 检查器 / chrome://inspect：副本页的 document.cookie 看不到网页登录的 Cookie。
```

- [ ] **Step 4: 提交** `docs: 内置浏览器一个浏览器的实现记录和真机清单`
- [ ] **Step 5: 评审**：派一个独立评审代理看整个分支（对照规格 §16 和本计划的 Review Focus），修掉重要问题，每处修了都重跑相关测试。
- [ ] **Step 6: 合并**（照 CLAUDE.md）：分支上 `git merge main` 解冲突、重跑 `flutter test` 和 `build-android.sh debug`；到 `/Users/bruce/git/rapp` 的 main 上 `git merge --no-ff feat/web-browser`，信息 `merge: 网址、文档、取来的 HTML 在同一个内置浏览器里开（feat/web-browser）`。不推、不发版。合并时别用管道吞掉 `git merge` 的退出码。

---

## Rulings

没人回答问题，由计划自己定；每条后面是定错的代价。

1. **叠就在原来的 Navigator 上**，`BrowserStack` 记账，不另套 Navigator。错：浏览器上的对话框、「完成」动画可能怪；改嵌套只动 `browser.dart`。
2. **`openView` 开的全进这一叠**（Markdown、文本、图片、视频预览、HTML），不只阅读页里点的图片。错：从终端开的图片也有「完成」；改回只差一处。
3. **副本页的「返回」也先在页里退**，沿用安卓现在的做法。错：多按几下才出来。
4. **按钮**：「完成」最右、`Icons.close`；「前进」`Icons.chevron_right`；「在浏览器打开」`Icons.open_in_browser`；只有一页时「完成」也照规格放。错：改图标一行。
5. **本机地址**多认 `*.localhost` 和整个 `127.0.0.0/8`。手机、平板上终端、阅读视图、文档都来自别的设备，一律带 `device`；名字不知道说「那台设备」。错：手机上本来就开不了的地址被拦，代价小。
6. **非 http/https**（mailto 等）照旧给系统；电脑上 `openLink` = `openUrl`（Mac 是第 4 段）。
7. **打不开**：网页 → 拿掉、交给系统浏览器；副本页 → 拿掉、系统打开（原 `openHtml` 失败的退路）；阅读页 → 换查看页（不变）。错：被带出应用一次。
8. **「在浏览器打开」「分享」用此刻的网址**；「原网址不变」理解为不改写。错：分享的是走了几步后的页。
9. **下载、证书坏**：不开，两句提示写死在原生；不做错误页。错：证书坏时是空白页加一句话。
10. **「清除网页数据」先问一次**（会退出登录）；手机在设置，平板在全局设置，只在 iOS/安卓。错：多点一下。
11. **安卓默认那份数据用计数器**：第一张文件页开时清上次剩的，最后一张关掉时清。错：别处若也用默认 WebView 数据会被清；现在没有别处。
12. **iOS 新类都进 `WebPreview.swift`**，`WebPreview` 变命名空间 `enum`。错：文件约 800 行，以后拆要改工程文件。
13. **事件名**保留 `readerOpen`、`readerFailed`，新加 `pageUrl`、`pageFailed`、`webState`、`webTell`；`ReaderEvent` 改名 `PageEvent`。错：只是名字。
14. **`ViewFile` 加 `deviceName`（默认 ''）**，给提示用。错：漏传的入口说「那台设备」。
15. **网页也包 `KeepKeys`**，输入框的字由网页视图自己收。错：iPad 键盘在网页里不灵，真机第 12 条会看出。
16. **`androidx.webkit` 取动手那天的最新稳定版**（规格 §5.3）；`MULTI_PROFILE` 要的 WebView 最低版本没查到，运行时判断。错：老设备网页不留登录，设置里有说明。
17. **压在下面的页不暂停**（`maintainState`，§16 第 8 条），满 20 页才释放最底下的。错：20 张网页占内存，真机第 9 条看。
