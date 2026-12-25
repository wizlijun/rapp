# CLAUDE.md

## 文档目录

- `docs/archives/` 是**归档**：旧草稿、已过时的设计稿和一次性文稿。**不要读取、不要搜索、不要据此判断现状**；只有用户明确点名某个归档文件时才打开它。
- 当前有效的规格在 `docs/superpowers/specs/`，计划在 `docs/superpowers/plans/`，待办在 `tasks/todo.md`。判断"现在是怎么做的"要看代码和这几处，不要看归档。
- **悬而未决的内容不进本仓库。** 个人的思考和不成熟的想法写进 sotvault 的 `project/rapp/`；团队的头脑风暴和用户反馈记成 issue，先放在 sotvault 的 `project/rapp/issues/`。本仓库只留确定的结论、工程必备的文档和 spec 的决策记录。`specs/` 里更早的讨论稿还没清理，新的不要再往里加。

## 图片（效果图、截图）

API 的限制：会话里图片多了以后（大约 20 张以上），只要有一张的任意一边超过 2000 像素，请求就报 400。那张图留在历史里，之后每次请求都失败。所以**图片不进主会话的上下文**。

- **生成效果图、看图，都派子 agent 去做。** 出 mock、截图、前后对比、多主题多机型、核对渲染结果，整件事交给子 agent：它生成、它检查，只把文件路径和文字结论交回来。主会话不用 Read 打开任何图片。
- **效果图是给人看的。** 交回路径以后直接报给用户，让用户自己看；不要为了"确认一下"再读一遍。要确认生成成功，查文件在不在、尺寸对不对（`sips -g pixelWidth -g pixelHeight <图片>`）。
- **子 agent 看图前先缩小。** 先跑 `scripts/shrink-image.sh <图片>…`，读它打印出来的路径。长边不超过 1600 的原样返回；超过的在临时目录出一份缩小的副本，原图不动。给子 agent 的任务说明里要写上这一条。
- **已经报错了**：按两次 Esc 回退到读图之前，或者 `/clear` 开新会话。不要反复重试，`/compact` 多半也过不去。

## 写给用户看的文字

changelog、发版说明（`RAPP_RELEASE_NOTES`，会进 GitHub Release、`latest.json` 和 app 里的更新提示）、README、网站文案，都按这一条写。rApp 在界面上给人看的字（卡片、通知、组件给的原因）也按这一条，再加：不用行话，像一个人对另一个人说话；事实照抄；不客套；一句一件事。

把自己当成资深产品经理：站在用户这边，先讲用户得到什么。

- **先说价值，再说用法。** 第一行讲用户能多做什么、少麻烦什么。不讲实现：不写分支名、文件名、函数、协议字段。
- **短句。** 一句只说一件事。能删的字都删。
- **结构化。** 一句话标题，然后是要点列表。每条要点用用户的动作或结果开头。一屏扫得完。
- **重要的放前面。** 用户通常只读前两三条。同类的合并，一般不超过 5 条。
- **用界面上的词。** 写用户在屏幕上看到的名字，比如「常用语▾」「全局设置」。不用内部代号。
- **需要用户动手的，单独一条。** 比如要先升级中心服务、要重新授权，就放在显眼的位置，写清楚做什么。
- **前后对比，只在会让人困惑时用。** 东西挪了位置、去掉了，用「以前…，现在…」一句讲清楚。
- **兼容性放最后，只写一句。**
- **每一句都要对得上代码。** 写之前看一眼提交，别为了好读把范围说大。

**英文优先**（峻哥 12-19 定，长期有效）：首页、changelog、发版说明一律先写英文，中文附在后面。界面上的词照用户屏幕上看到的写；界面还只有中文时，写中文原词加英文注，比如「全局设置」(Global settings)。

发版说明的样子：

```
Commands and phrases have separate menus now, so they are quicker to find
- The quick area's first row has two menus: 「命令▾」 (Commands) holds /new, /compact and history search; 「常用语▾」 (Phrases) holds what you send often
- Each menu has its own settings page. Add or remove items there
- Keyboard layout moved to its own page in 「全局设置」 (Global settings)
- 「按键动作」 (Key actions) is gone. History search moved into 「命令▾」, and your stars and counts are kept
- Works with 0.15.35 and later

命令和常用语分开了，找起来更快
- 快捷区第一行有两个菜单：「命令▾」放 /new、/compact 和搜历史，「常用语▾」放你常发的话
- 两个菜单各有设置页，想加想删直接改
- 键盘布局挪到「全局设置」，单独一页
- 「按键动作」去掉了；搜历史挪进「命令▾」，原来的星标和次数都还在
- 和 0.15.35 以后的版本互通
```

只给开发者看的文档（`docs/superpowers/` 下的规格和计划、`tasks/todo.md`、提交信息）不受这一条约束，照常写清楚就行。

## 合并与发版（多 session 协作）

有一个专门的**发版 session** 持续监控 `main`，一有新合并就自动发版。其他 session 只管做功能、合并，不碰发版。

### 其他 session（做功能的）

1. 在分支上开发，最好用 `.worktrees/` 下的 worktree；不要把任务直接提交到 main。
2. 完成且自测通过后，**合并到自己这台机器的本机 `main` 即可**（Mac 上是 `/Users/bruce/git/rapp`，Windows 机器上是 `D:\git\rapp`）：
   - 先 `git merge main` 到自己的分支解决冲突，再在 main 上 `git merge --no-ff <branch>`；
   - 提交信息用 `merge: <中文说明>（<branch>）`。
3. **不要**做这些事，它们归发版 session：
   - 改版本号：`gui/pubspec.yaml` 的 `version`、`rust/Cargo.toml` 的 workspace version、`Cargo.lock`；
   - 打 tag、`git push`、建 GitHub release；
   - 改 `website/releases.json`、部署网站、给 iPhone 装包。
4. 合并后可以删掉自己的 worktree 和分支。如果合并的东西暂时不能发，在 main 上留言写进 `tasks/todo.md`，或者别合并。
5. 改了 `gui/android/` 或 `rust/android-ffi/` 的分支，合并前本机跑一次 `scripts/build-android.sh debug`。
6. Windows 相关：改了 `cfg(windows)` 里的代码，要在 Windows 机器上过了 Windows 的门禁（`scripts/check-windows.ps1`）再合并；给协议加被控端行为时，`host-core` 和它的样本在同一个提交里改；改了 `Sources/rapp-host/` 里被 `host-core` 对照表引用的文件，同一个提交里看 `host-core` 要不要跟着改，并更新对照表里的摘要。

### 发版 session

- 每 60 秒检查本机 `main` 和 `origin/main`。出现新的代码合并就发下一个补丁版本，不用先问。跳过以下提交，避免自己触发自己：
  - `release: x.y.z`
  - `docs(website): snapshot …`
  - 发版时合并 origin/main 产生的 `merge:` 提交
- 只改文档（`*.md`、`docs/`、`tasks/`）不发版，攒到下一次代码改动。只影响 Linux 的改动（`cfg(target_os = "linux")` 等）也不发 macOS 版，也就不出 APK；无界面 Linux ARM64 包也跟着下一次 macOS 发版一起出，不单独发。
- 只影响 Windows 的改动（`rust/host-windows/`、`rust/svc-windows/`、`gui/windows/`、`scripts/` 里 Windows 的脚本、`cfg(windows)` 里的代码）也不发 macOS 版（也就不出 APK），但要过门禁并立刻推到 `origin/main`，Windows 机器等着用。只改文档的合并同样立刻推。改到共用代码（`rust/host-core/`、`rapp-service` 这些 crate 里不带 `cfg(windows)` 的部分、共用的 Dart）照常算 macOS 的改动。
- 只影响安卓的改动（`gui/android/`、`rust/android-ffi/`、`scripts/build-android.sh`）也照常发一个完整的补丁版本，macOS 包照打。只有一份清单、一条流程，代价是 macOS 用户收到一次内容没变的更新。
- 发版密钥是 `~/.rapp/android-release.jks` 和 `~/.rapp/android-release.properties`，只在发版的这台 Mac 上。不进仓库，不打印，不 `cat`。丢了以后的版本就装不上去，用户只能卸载重装，所以要另存一份在别处。
- **版本号协调**：另一台机器的 Linux 也往 `origin/main` 推送，也会占用补丁号。选版本号之前先 `git fetch origin`、合并 origin/main，取 `max(本地 tag, 远端 tag, pubspec)` + 1。pubspec 的 build 号（`+N`）每次加 1。
- gate 和打包都在专用的 detached worktree `.worktrees/release` 里做，先切到要发的那个提交。不要在主 checkout 里做：别的 session 随时会往里合并，测试跑到一半代码就变了。
- 发版步骤：
  1. 在合并后的 main 上跑完整门禁：swift、`cargo test --workspace --no-fail-fast`、clippy `-D warnings`、`flutter analyze` + `flutter test`，再加无界面 Linux 包的冒烟测试：`DIST_DIR=<家目录下的临时目录> scripts/package-linux-headless.sh`，然后 `scripts/test-linux-headless.sh <那个 tar.gz>`（Docker 里 Ubuntu 20.04、22.04 各一遍；colima 没起就 `colima start`）。真失败就停下来报告用户。负载导致的偶发失败先单独重跑，并在 release 提交里注明。
  2. 提交 `release: x.y.z`（改 pubspec / Cargo.toml / Cargo.lock），打 tag。
  3. 先 `scripts/build-android.sh release`，出 `dist/rapp-<版本>-android-arm64.apk`，它会打印 sha256 和大小。编不过、或者没有密钥，就是门禁失败：停下来报告用户。再 `scripts/package-linux-headless.sh`，出 `dist/rapp-<版本>-linux-arm64-headless.tar.gz` 和 `…-SHA256SUMS`（Docker 里编，打印 sha256 和大小）。再 `RAPP_LINUX_HEADLESS=dist/rapp-<版本>-linux-arm64-headless.tar.gz scripts/package-macos.sh dist/rapp-<版本>-android-arm64.apk`，打 macOS Apple 芯片包（zip、pkg、带 `android-arm64` 和 `linux-arm64-headless` 的 latest.json）。它一开始就核对 APK 的文件名、版本名和构建号是不是和 pubspec 一致，对不上就停下、不打包（测试包、上一版的包都过不去）；对上了，先把 APK 拷到一边，再清空 `dist/`。无界面 Linux 包也一样：先核对文件名、版本、SHA256SUMS 和包里的东西，拷到一边，清空后放回。这一版升级以后要 Host 做一件事（比如重装技能），打包前设 `RAPP_HOST_NOTE=<一句话>`，它进 latest.json 的 `host`；不设就没有。
  4. 建 draft release，上传资源（zip、pkg、APK、无界面 Linux 包的 tar.gz 和 SHA256SUMS、latest.json；走 en0 绕开代理），核对 digest（APK 的值和 `plutil -extract assets.android-arm64.sha256 raw -o - dist/latest.json` 对一遍，tar.gz 的值和 `assets.linux-arm64-headless.sha256` 对一遍），再 undraft `--latest`。
  5. 更新 `website/releases.json`，把 `dist/latest.json` 拷成 `website/update/latest.json`（客户端先问官网这份清单），部署网站用 Cloudflare 的新 CLI `cf`（不再用 wrangler）：`cd website && npm ci --no-audit --no-fund && node build.mjs && npx cf deploy --prebuilt`（`build.mjs` 会同时生成 `dist/` 和包含 `worker.mjs` 激活页接口的 `.cloudflare/output/v1/`，不要退回 `cf deploy ./dist` 否则会丢掉 `/api/activate`）。配置在 `website/cloudflare.config.ts`，`cf` 版本钉在 `website/package.json`；升级 cf 就改那里的版本号。没登录先 `npx cf auth login`。
  6. 推送：先 fetch，先推 main，再推 tag。
  7. iOS：iPhone Duo 能连上时，用 `scripts/build-ios.sh device --install <udid>` 装上同版本。连不上就记下来，等它能连上再装。

### Windows 集成 session（首发前）

- Windows 机器上常开一个 session：本机 `main` 有新合并，就 `git fetch origin`、合并 `origin/main`、跑 Windows 的门禁、推到 `origin/main`；推被拒就再 fetch、合并、重跑。
- 首发前它只是**集成** session：不改版本号、不打 tag、不建 release、不动 `website/releases.json`。要给自己人装，就按需打内部 zip。
- 冲突由后推的一方解决；不强推。
