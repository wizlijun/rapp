# 阅读页顶栏和系统操作统一 实施计划

规格：`docs/superpowers/specs/2026-12-10-rapp-reader-toolbar-design.md`。分支 `feat/reader-toolbar`，worktree `.worktrees/reader-toolbar`。每一步测试先行；编译和测试都 `nice -n 19`，同时最多两件。

## Task 0：改之前的截图
- `gui/lib/dev/reader_demo.dart`：开发入口（规格 §7）。
- iOS 模拟器、安卓模拟器各截主程序、阅读页，放 `docs/superpowers/specs/2026-12-10-rapp-reader-toolbar-shots/before-*.png`。

## Task 1：页面（gui/pages）
测试先改（`test/reader.test.ts`）：
- 页面里没有 `#bar`、没有 `rapp-do:`；
- `panel('outline')` 打开大纲、`panel('card')` 打开卡片、`panel(null)` 全关；没有卡片时 `panel('card')` 不开；
- `show(doc, base, theme)` 把颜色写进 `:root` 的 CSS 变量；`theme.dark` 决定图表和代码高亮的那一组；不给 `theme` 用深色默认。
再改 `src/reader.ts`、`src/main.ts`、`static/reader.css`（去掉 `prefers-color-scheme`、`#bar`；highlight 两套样式挂在 `html[data-dark]` 下），`npm run build` 重打包，`npm test`。

## Task 2：BarIcon、操作表、DocBar（Dart）
- 测试 `test/view/doc_actions_test.dart`：DocBar 高 56、底色 t.bg、下边 t.line；每个操作的图标、tooltip、key；onTap 为 null 时禁用；TopBar 的按钮就是 BarIcon。
- 实现 `lib/ui/bar_icon.dart`（从 `TopBar._icon` 提出），`lib/view/doc_actions.dart`。

## Task 3：DocCompanions（Dart）
- 测试 `test/view/doc_companions_test.dart`：从 `reader_test.dart` 和 `viewer_page_test.dart` 里搬卡片/大纲用例。
- 实现 `lib/view/doc_companions.dart`；查看页改用它和 DocBar（`viewer_page_test` 的 key 跟着改）。

## Task 4：iOS 外壳改成平台视图
- `RunnerTests`：导航表 `rapp-do:` 一律取消；真加载那条改用 `ReaderPane`。
- 新 `Runner/ReaderView.swift`（工厂 + ReaderPane），`WebPreview` 去掉阅读页部分；`IosPlugin` 去掉 openReader/readerTell，加 readerPanel，登记工厂。
- `ios_channel.dart`、`mobile_channel.dart` 的接口跟着改。

## Task 5：安卓外壳改成平台视图
- `WebPreviewTest.kt`：同上。
- 新 `ReaderView.kt`，`WebPreview.kt` 只剩副本页，`RappApplication` 登记工厂、改消息。
- `android_channel.dart` 跟着改。

## Task 6：ReaderPage（Dart）
- 测试 `test/view/reader_test.dart`：push 出 ReaderPage，顶上是 DocBar；创建参数里有 doc、theme；大纲按钮按标题数/toc 出现；点大纲发 readerPanel；readerOpen 开下一页；readerFailed 换成查看页；返回 pop。
- 实现：`lib/view/reader.dart`。

## Task 7：验证
- `npm test`、`flutter analyze`、`flutter test`、iOS RunnerTests、安卓 JVM 单测、`scripts/build-android.sh debug`。
- 两个模拟器截「改之后」。
- 规格 §9 填实现时定的；`tasks/todo.md` 加真机清单。

## Task 8：评审、合并
- 独立评审代理看整个分支，修重要问题。
- `git merge main` → 本机 main `git merge --no-ff`；交付总结 + `rapp res add`。
