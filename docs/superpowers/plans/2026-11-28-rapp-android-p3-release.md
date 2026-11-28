# 安卓平板 P3：发布 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 安卓平板能随发版一起出包、自己更新（规格 §14.5）。
- 发版多一个资源 `rapp-<版本>-android-arm64.apk`。`latest.json` 带 `android-arm64` 一项，网站下载页多一行「安卓」。
- `build-android.sh release` 用一把固定密钥签名。
- 「全局设置」里有「版本与升级」一节：查、下、验、装，每个状态都有一行字和一个按钮。
- `CLAUDE.md` 的发版步骤和 README 的安装说明跟着改。

在模拟器 34、36 上验收：更新后数据还在；哈希不对时报失败、不调安装。分支不合并。

**Architecture:**
- 安卓没有 `rapp-service`，更新逻辑全在 Dart。新文件 `gui/lib/android_update.dart` 是一个 `ChangeNotifier`：读清单、下载、边下边算 SHA-256、落盘「正在装」。界面是 `gui/lib/pages/android_update_section.dart`，放在侧边面板「全局设置」的 `settings:` 位（iOS 放内置输入法设置的那个位置）。
- Kotlin 壳新加 `Installer.kt`。它用 `PackageInstaller` 会话交给系统，接收器挂在 `Application` 上、不跟 Activity。写会话时出错就 `abandon()`，拷贝放在后台线程。
- 清单由 `scripts/lib/release.sh` 的 `write_manifest` 多带一项安卓。`package-macos.sh` 多收一个可选的 APK 路径；它先核对 APK 的文件名、`versionName` 和 `versionCode` 都和 pubspec 一致，才写进清单。
- 验收用本机 HTTP 服务。清单地址只有调试包能改（`files/rapp-update-test`，照 P2 `rapp-speech-test` 的写法，挡在 `FLAG_DEBUGGABLE` 后面），正式包永远用真地址。所以 App 内更新整条路在调试包对上走；正式签名的两个包用 `adb install -r` 证明签名连得上、数据还在（见「已定」第 1 条）。
- macOS 的更新器（`update.dart` 的 `updateView`、`UpdateAction`、`updateBadge`，`rust/update`）行为一点不变。只把 `update.dart` 私有的 `_newer` 改名为公开的 `isNewerVersion`，给安卓复用；只改名，不改逻辑。

**Tech Stack:**
- Kotlin：`android.content.pm.PackageInstaller`、`BroadcastReceiver`。
- Dart：`dart:io` 的 `HttpClient`，`package:crypto`（已在依赖里）。
- bash：`keytool`、`apksigner`、`aapt2`、`zipalign`，都来自已装的 JDK 21 和 build-tools 36.0.0。
- Node：`node:test`，网站。
- Rust：`rust/update` 只加一条测试。

**Spec:** `docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md`，涉及 §13.1–§13.5、§14.5、§14.6 第 7、10 条、§6.4（`installApk`、`canInstall`、`openInstallSettings`、`REQUEST_INSTALL_PACKAGES`）、§6.5（`onlineUpdate`）、附录 A。还有 `docs/superpowers/specs/2026-11-27-rapp-android-p0-findings.md` §7（自己装自己）。做出来和规格字面不一样的几处，Task 7 最后一步改规格。

**前置条件：**
- `feat/android-p3` 从 `feat/android-p2`（`4cdaa9be`）开，P2 在那里做完、验收过。
- P1a（`cab34ce3`）、P1b（`f8b76a1f`）、P2 都还没进 main。
- P3 可以做完、验收，但三者都进 main 之前不合并（Task 9）。

## Global Constraints

- **分支和 worktree：** 分支 `feat/android-p3`，worktree `/Users/bruce/git/rapp/.worktrees/android-p3`（已建好）。
  - 所有命令都在这个 worktree 里跑。
  - 不碰 `/Users/bruce/git/rapp`（主 checkout）和别的 worktree。只读的 `git -C /Users/bruce/git/rapp merge-base` 除外（Task 9）。
- **每个 shell 先带这三行**（工具里每次调用的 shell 是新的，每条命令前都要有）：
  ```bash
  export ANDROID_HOME=$HOME/Library/Android/sdk
  export PATH=$HOME/.cargo/bin:$PATH
  adb=$ANDROID_HOME/platform-tools/adb
  ```
  - adb 一律写 `"$adb"`，不用 PATH 上 Homebrew 的那个。
  - `flutter` 写全路径 `~/development/flutter/bin/flutter`。
  - build-tools 用 `$ANDROID_HOME/build-tools/36.0.0/` 下的 `aapt2`、`apksigner`、`zipalign`。
- **安卓构建：** No Google dependency (U3). minSdk 34. No new Gradle dependency unless the plan justifies it.
  - 本计划不加 Gradle 依赖。`PackageInstaller` 是系统 API。
  - Kotlin 没有单元测试框架（加 JUnit 就是新依赖）。Kotlin 的逻辑写成小函数，由 Dart 通道测试和模拟器验收来证明。
- **自己装自己**照 P0 结果 §7：
  - 接安装结果的接收器在 `Application` 里注册（`RECEIVER_NOT_EXPORTED`），不跟着 Activity 活。
  - 写安装会话出错时 `abandon()`。
  - 拷贝在后台线程做，不在 UI 线程上。
  - `PendingIntent` 要 `FLAG_MUTABLE`，intent 要 `setPackage(packageName)`。
  - `STATUS_PENDING_USER_ACTION`（-1）时取 `EXTRA_INTENT`，加 `FLAG_ACTIVITY_NEW_TASK` 拉起来。
- **做功能的 session 的限制：**
  - 不改版本号（pubspec、`Cargo.toml`、`Cargo.lock`）。不打 tag、不推、不发 release。
  - 不改 `website/releases.json` 的数据，不部署网站。
  - `CLAUDE.md` 只在 Task 7 按规格 §13.5 改，随分支合并才生效。
  - 不改 rApp 的 macOS 部分，除非是规格要求的共用代码。macOS 更新器的行为不能变。
  - 本计划动到的共用代码只有这几处：
    - `scripts/lib/release.sh`：`write_manifest` 不带安卓参数时输出逐字节不变，Task 1 有测试；
    - `scripts/package-macos.sh`：不带参数时行为不变；
    - `gui/lib/update.dart`：只改名 `_newer` → `isNewerVersion`；
    - `gui/lib/main_mobile.dart`：加一个可选参数 `update`，iOS 不传；
    - `gui/lib/ui/main_window.dart`：加一个可选的 `androidUpdate`，不传时和现在一样；
    - `rust/update`：只加测试；
    - `website/releases.mjs`、`website/app.js`。
- **测试构建可以临时改版本号：** 测试包用 `--build-name` / `--build-number` 在构建时覆盖版本，pubspec 永远不改。
  - 覆盖只给测试包用。脚本在 stderr 打一行「测试构建：版本号被覆盖，这个包不能发」。
  - `package-macos.sh` 会拒收版本对不上 pubspec 的 APK（Task 1）。
- **秘密：**
  - relay 地址和密钥只走管道和 jq，不进参数、输出、提交、截图和仓库。本计划的验收不开会话，用不到它们。
  - 签名口令不进输出、仓库、日志和命令参数。Gradle 和脚本都从 properties 文件里读。
    - `keytool` 用 `-storepass:env` / `-keypass:env`。
    - 写文件用 shell 内建的 `printf`。
    - 不 `cat` properties 文件。
    - 测试要核对口令没漏出来时，只用 bash 的 `[[ $out != *"$pw"* ]]` 比，不打印。
  - 没有实体平板的事：不往它上面装。模拟器一律带 `-s emulator-NNNN`。
- **工具：**
  - 用 `/usr/bin/grep`（直接写 `grep` 在这里是 ugrep）。
  - Flutter：`~/development/flutter/bin/flutter`。每次构建后跑 `git checkout gui/pubspec.lock rust/Cargo.lock`（已知会漂）。
- **Mac 门禁**，和 P2 计划一模一样：
  ```bash
  swift build -c release && swift test
  cd rust && cargo test --workspace --no-fail-fast
  cd rust && cargo clippy --workspace --all-targets -- -D warnings
  cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test
  git checkout gui/pubspec.lock
  ```
  - 已知的本机失败：`linux_detach_test` 两条、`service_client_test` 的「ServiceMonitor share…」、`voice_desktop_test` 的「macOS: press shows 正在听… then send」（整套跑时偶发，单独跑过）。
- **脚本测试**（不在门禁里，涉及的任务自己跑）：`bash scripts/test-package.sh` 最后一行是 `ALL OK`；`bash scripts/test-build-android.sh` 最后一行是 `ALL OK`（Task 3 新建）；`node --test website/releases.test.mjs` 全过。
- **对着这台 Mac 验收：** 更新的验收不需要 Mac 会话，本计划的验收一个会话都不开，所以不用占位会话，也碰不到 Mac 锁屏。如果实施时发现非开会话不可：
  - 只开单应用会话；
  - 另一台 AVD 上开一个占位会话（「计算器」），它要和被测的不是同一个 App，因为同一个 App 在第二台设备上打开会把第一台的会话接管走；
  - Mac 锁了就 BLOCKED，停下报告，不输密码。
- **验收用的更新服务器：** 本机 `python3 -m http.server 8765 --bind 127.0.0.1 --directory <scratchpad>/p3-srv`（Bash 工具的 `run_in_background`），加 `"$adb" -s emulator-NNNN reverse tcp:8765 tcp:8765`。
  - 清单地址只在调试包里能改：Kotlin 在 `FLAG_DEBUGGABLE` 时才读 `files/rapp-update-test` 的第一行，Dart 在 `kReleaseMode` 时再挡一次。
  - 正式包永远用 `https://github.com/wizlijun/rapp/releases/latest/download/latest.json`。
  - 网络安全配置已经只对 `localhost`、`127.0.0.1` 放行明文（规格 §6.4），正式包里也一样，不用改。
- **流程：**
  - 实施者从不问用户。他们只回报，由控制方定（用户的长期指示「全部做完，中途不用问我」）。
  - 只有 Task 8（生成发版密钥）由控制方自己做，先用 AskUserQuestion 告诉用户（见 Task 8）。
  - 只能在实机上验的项写进待办「未经实机验证」。
  - 最后的验收只在模拟器上做（34 是不带 Google 的 AOSP，36 是 google_apis）。验收完分支不合并：要等 P1a、P1b、P2 都进 main。
- **Gradle：** 每条命令单独带 `JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home`。打包一律走 `scripts/build-android.sh`。导出数不变：脚本打印 `exports: 10 rapp_* (5 hub, 5 session)`。
- **模拟器：**
  - AVD 是 `rapp-p0-34`、`rapp-p0-36`。
  - 用 Bash 工具的 `run_in_background` 起：`"$ANDROID_HOME/emulator/emulator" -avd rapp-p0-34 -no-snapshot -no-boot-anim`。
  - 等开完机：`"$adb" -s emulator-5554 wait-for-device shell 'while [ "$(getprop sys.boot_completed)" != 1 ]; do sleep 1; done'`。
  - 两台同开时第二台是 `emulator-5556`。先跑 `"$adb" devices`，只看 `emulator-` 开头的行确认。
- **每个 Kotlin 任务的「跑一遍」：** `scripts/build-android.sh debug` 过，装到 36 上，在 `"$adb" -s emulator-5556 logcat -d -s flutter:I rapp:I` 里看任务写的那几行。
- **探查代码只用 `git show cfd7997e:<path>` 看。** 安装的探查 Kotlin 在 `git show cfd7997e:gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt` 约 31–94 行、260–272 行。只当参考，不搬通道名、不搬日志。
- **日志：** 安卓上 `stderr` 到不了 logcat。Dart 用 `debugPrint`，Kotlin 用 `android.util.Log`（tag `rapp`）。
- **`Platform.isAndroid`：** `gui/lib/` 里唯一的一处仍是 `main.dart` 那一行（附录 A），本计划不新加。安卓独有的东西由 `main_android.dart` 传参数决定。`caps.onlineUpdate` 在安卓上保持 `false`（「已定」第 2 条）。
- **测试写法：** 测试里换全局的 `caps`，照 `gui/test/term/term_stage_test.dart:63-83` 的写法：先存旧值，`addTearDown` 里还回去。`AndroidChannel` 用测试自己的 `MethodChannel('test/android')`，照 `gui/test/android_channel_test.dart` 的写法设假 handler。
- **用户看得到的字**（界面的一行字、按钮、README、网站）按 `CLAUDE.md`「写给用户看的文字」写。本计划里写死的文案照抄，不自己改。
- **提交：** `git add` 只写任务 Files 里列的文件，不写目录（免得带上 `pubspec.lock`、`Cargo.lock`、生成的插件注册文件）。
- 搜代码用 `/usr/bin/grep`。不读、不搜 `docs/archives/`。

## Review Focus

1. **下载半路出岔子：** 网断了、服务器多给或少给了字节、回了 404，或者重定向到了别处。
   - 期望：「下载失败」或「校验不对」，带「重试」。
   - `.part` 被删掉，安装一次都不调。多给的字节一超过清单里的大小就停下，不读到底。
   - → 测试在 Task 5：`'server sends more bytes than the manifest: 校验不对, reading stops'`、`'a 404 or a dropped connection: 下载失败, nothing left'`、`'wrong sha256: 校验不对, the file is deleted and installApk is never called'`。
2. **App 在下载或安装途中被杀：** 用户划掉了，或者系统确认框还开着的时候进程没了。下次启动不能卡在「正在安装」，不能留下几十 MB 的残包；状态文件读坏了，就当没有。
   - → Task 5：`'start with a pending install and a higher versionCode clears the record and cacheDir/update'`、`'start with a pending install but the same versionCode also clears'`、`'start without a pending install deletes leftovers'`、`'an unreadable state file counts as empty'`。
3. **用户反悔：**
   - 在系统确认框点了取消：回到「y 已下载」+「安装」，包还在。
   - 去了设置但没开开关就回来：留在「需要允许 rApp 安装应用」，不自动再开设置页，不进安装。
   - → Task 5：`'installResult cancelled goes back to ready and keeps the apk'`、`'resumed without permission stays at needsPermission and opens nothing'`。
4. **测试包被当成发版资源传上去：** 覆盖过版本号的包，或者和 pubspec 对不上的包。`package-macos.sh` 要停下，不写清单。
   - → Task 1：`apk_badging_check` 的三条（versionName 不对、versionCode 不对、都对），和 `apk_asset_check` 的文件名、空文件两条。
5. **正式包里的测试后门：**
   - 正式包里有 `files/rapp-update-test` 也不读；
   - 清单里的 APK 地址是 `http://` 时，只有在用了测试地址的前提下、而且是 `127.0.0.1`，才接受；
   - Kotlin 只装 `cacheDir/update/` 下的文件。
   - → Task 5：`'http asset url is refused unless local http is allowed, and then only 127.0.0.1'`；Task 4：`installApk` 收到别处的路径就回 `bad_path`，由 Task 9 第 13 项、第 3 项的 logcat 证明；Task 9 第 13 项：正式包放了钩子文件，本机服务器一次请求都没收到。

---

### Task 1: 清单带安卓项；`package-macos.sh` 收 APK

规格 §13.1。

**Files:**
- Modify: `scripts/lib/release.sh`
  - `write_manifest` 加三个可选参数。
  - 新加 `apk_asset_check`、`apk_badging_check`。
- Modify: `scripts/package-macos.sh`
  - 可选的第一个参数是 APK 路径。
  - 在 `rm -rf "$DIST"` 之前把它拷到一边。
- Modify: `scripts/test-package.sh`
- Modify: `rust/update/src/lib.rs`（tests 里加一条）

**Interfaces:**
- Produces:
  - `write_manifest <out> <version> <url> <sha256> <size> <notes> <published_at> [<apk_url> <apk_sha256> <apk_size>]`：三个都给，就在 `assets` 里 `macos-arm64` 之后多写一项 `"android-arm64": {"url", "sha256", "size"}`；不给就和现在逐字节一样。
  - `apk_asset_check <apk> <version>`：文件不存在、空文件、或者文件名不是 `rapp-<version>-android-arm64.apk` 时，在 stderr 说明，返回 1。
  - `apk_badging_check <badging-first-line> <version> <code>`：参数是 `aapt2 dump badging` 的第一行。`versionName` 等于 `<version>`、`versionCode` 等于 `<code>` 时返回 0，否则在 stderr 说明、返回 1。
  - `package-macos.sh [<apk>]`：给了 APK 时，`dist/` 里多一个 `rapp-<版本>-android-arm64.apk`；`latest.json` 带 `android-arm64`，地址是 `$RELEASE_BASE/rapp-$VERSION-android-arm64.apk`；最后那行 `publish:` 提示里带上这个 APK。
  - Task 3 的 `build-android.sh release`、Task 7 的 `CLAUDE.md`、Task 9 的验收清单都用这三个函数。

- [ ] **Step 1: 先写测试（`scripts/test-package.sh`，加在 `manifest_ok` 那段后面、`echo "ALL OK"` 前面）**

```bash
A64=$(printf 'a%.0s' $(seq 64)); B64=$(printf 'b%.0s' $(seq 64))
manifest_android() {
    local f=$T/a.json
    write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z https://x/rapp-0.5.0-android-arm64.apk "$B64" 456
    plutil -convert xml1 -o /dev/null "$f" &&
        [ "$(plutil -extract assets.macos-arm64.size raw -o - "$f")" = 123 ] &&
        [ "$(plutil -extract assets.android-arm64.url raw -o - "$f")" = https://x/rapp-0.5.0-android-arm64.apk ] &&
        [ "$(plutil -extract assets.android-arm64.sha256 raw -o - "$f")" = "$B64" ] &&
        [ "$(plutil -extract assets.android-arm64.size raw -o - "$f")" = 456 ]
}
check "manifest carries android-arm64 when given" manifest_android
manifest_no_android() {
    local f=$T/n.json
    write_manifest "$f" 0.5.0 https://x/r.zip "$A64" 123 "" 2026-11-20T08:00:00Z
    ! /usr/bin/grep -q android "$f"
}
check "manifest without apk args has no android key" manifest_no_android
mkdir -p "$T/apk"; printf x >"$T/apk/rapp-0.5.0-android-arm64.apk"; : >"$T/apk/rapp-0.5.1-android-arm64.apk"
printf x >"$T/apk/app-release.apk"
check "apk name and content ok" apk_asset_check "$T/apk/rapp-0.5.0-android-arm64.apk" 0.5.0
check "apk of another version refused" not apk_asset_check "$T/apk/rapp-0.5.0-android-arm64.apk" 0.5.1
check "empty apk refused" not apk_asset_check "$T/apk/rapp-0.5.1-android-arm64.apk" 0.5.1
check "apk of another name refused" not apk_asset_check "$T/apk/app-release.apk" 0.5.0
BADGE="package: name='com.rapphub.rapp' versionCode='127' versionName='0.15.71' platformBuildVersionName='16' compileSdkVersion='36'"
check "badging matches pubspec" apk_badging_check "$BADGE" 0.15.71 127
check "badging versionName mismatch refused" not apk_badging_check "$BADGE" 0.0.1 127
check "badging versionCode mismatch refused" not apk_badging_check "$BADGE" 0.15.71 9001
apk_copied_before_wipe() {
    local copy wipe
    copy=$(/usr/bin/grep -n 'APK_STASH' scripts/package-macos.sh | head -1 | cut -d: -f1)
    wipe=$(/usr/bin/grep -n 'rm -rf "\$DIST"' scripts/package-macos.sh | head -1 | cut -d: -f1)
    [ -n "$copy" ] && [ -n "$wipe" ] && [ "$copy" -lt "$wipe" ]
}
check "package-macos stashes the apk before wiping dist" apk_copied_before_wipe
check "publish line names the apk" /usr/bin/grep -q 'publish: .*android-arm64.apk' scripts/package-macos.sh
```

`apk_copied_before_wipe` 只认变量名 `APK_STASH`：`package-macos.sh` 里拷到一边的那个临时路径就叫这个名字。

- [ ] **Step 2: 跑，看它失败**

Run: `bash scripts/test-package.sh`
Expected: `FAIL: manifest carries android-arm64 when given`

- [ ] **Step 3: 实现 `release.sh` 的三个函数**

- `write_manifest`：在第 7 个参数之后读 `${8-}` `${9-}` `${10-}`。三个都非空时多写一项，写法和 `macos-arm64` 那项一样（`json_escape`，`size` 不加引号）。只给了一两个时返回 1，stderr 写 `write_manifest: apk 的地址、哈希、大小要一起给`。
- `apk_badging_check`：用 `sed` 从那一行里取 `versionName='…'` 和 `versionCode='…'`，和参数比。

- [ ] **Step 4: 改 `package-macos.sh`**

- 在 `rm -rf "$DIST"` 之前：
  ```bash
  APK_ARG=${1:-}
  if [ -n "$APK_ARG" ]; then
    [ -f "$APK_ARG" ] || { echo "没有这个 APK：$APK_ARG" >&2; exit 1; }
    APK_STASH=$(mktemp -d)/$(basename "$APK_ARG")
    cp "$APK_ARG" "$APK_STASH"
  fi
  ```
  第 1 行的说明里加一句：可选参数是 `build-android.sh release` 出的 APK。
- `VERSION=` 那行之后，紧跟着做核对（核对不过就 exit 1，不往下打包）：
  - `CODE=$(sed -n 's/^version: [0-9.]*+\([0-9]*\).*/\1/p' gui/pubspec.yaml)`；
  - `apk_asset_check "$APK_STASH" "$VERSION"`；
  - `apk_badging_check "$("$AAPT2" dump badging "$APK_STASH" | head -1)" "$VERSION" "$CODE"`，其中 `AAPT2=${AAPT2:-$HOME/Library/Android/sdk/build-tools/36.0.0/aapt2}`。
- 「release outputs」那一段：
  - `mv "$APK_STASH" "$DIST/"`；
  - `write_manifest` 后面多传 `"$RELEASE_BASE/rapp-$VERSION-android-arm64.apk"`、APK 的 `shasum -a 256`、`stat -f %z`；
  - `publish:` 那行在 `"$PKG"` 后面加上 `"$DIST/rapp-$VERSION-android-arm64.apk"`。没给 APK 时，那一行写成 `(no android apk)`，但模式 `publish: .*android-arm64.apk` 要能在源码里找到。最简单的写法：用变量 `APK_OUT` 拼进去，源码那一行里写着 `android-arm64.apk`。
- 不给参数时，其他行为一点不变。

- [ ] **Step 5: Rust 加一条测试（`rust/update/src/lib.rs` 的 tests，挨着 `manifest_without_platform_is_none`）**

```rust
#[test]
fn manifest_with_android_item_still_reads_macos() {
    let extra = format!(r#"}},"android-arm64":{{"url":"https://x/rapp-0.5.0-android-arm64.apk","sha256":"{SHA}","size":7"#);
    let m = parse_manifest(manifest(&extra).as_bytes()).unwrap().unwrap();
    assert_eq!(m.asset.size, 31457280);
    assert!(m.asset.url.ends_with("macos-arm64.zip"));
}
```

`manifest(extra)` 把 `extra` 拼在 `macos-arm64` 的 `size` 后面。上面 `extra` 先用 `}}` 把这项合上、再开安卓项，最后由模板自己补的 `}}` 合上安卓项。拼出来不是合法 JSON 就改 `extra`，不改模板。这条测试今天就过（`parse_manifest` 只取 `PLATFORM`）；它钉住的是「多一项不影响 macOS」。

- [ ] **Step 6: 跑**

Run: `bash scripts/test-package.sh && (cd rust && cargo test -p rapp-update)`
Expected: `ALL OK`；`rapp-update` 全过，其中有 `manifest_with_android_item_still_reads_macos`。

- [ ] **Step 7: 提交**

```bash
git add scripts/lib/release.sh scripts/package-macos.sh scripts/test-package.sh rust/update/src/lib.rs
git commit -m "feat(release): latest.json 带 android-arm64，package-macos 收 APK 并核对版本"
```

---

### Task 2: 网站下载页多一行「安卓」

规格 §13.1 最后一段。只改脚本和页面，`website/releases.json` 的数据不动（它由发版 session 刷新）。测试用固定的 fixture。

**Files:**
- Modify: `website/releases.mjs`
  - `rules` 加 `android: { preferred: /^rapp-.*-android-arm64\.apk$/i }`。
  - 新导出 `PLATFORMS = ['macos', 'linux', 'windows', 'android']`。
- Modify: `website/app.js`
  - 三种语言各加 `android` 和 `androidArch` 两个词。
  - 平台那一排改成循环 `PLATFORMS`。
  - 新加 `arch(name)`，取代两处 `name === 'macos' ? t.apple : t.linuxArch`。
- Test: `website/releases.test.mjs`

**Interfaces:**
- Produces: `selectDownloads(releases).android`，形状和其他平台一样，没有时是 `null`。`PLATFORMS`。
- 不变：`detectOS` 对 Android、iPad 照样回 `null`。主下载按钮只给桌面系统，安卓只出现在下面那一排（「已定」第 6 条）。

- [ ] **Step 1: 先写测试**

```js
test('finds the Android apk as its own row, newest first', () => {
  const result = selectDownloads([
    release('v2.0.0', '2026-03-02T00:00:00Z', ['rapp-2.0.0.pkg', 'rapp-2.0.0-android-arm64.apk', 'latest.json']),
    release('v1.0.0', '2026-01-01T00:00:00Z', ['rapp-1.0.0-android-arm64.apk']),
  ]);
  assert.equal(result.android.version, 'v2.0.0');
  assert.equal(result.android.name, 'rapp-2.0.0-android-arm64.apk');
});

test('other apk names are not the Android download', () => {
  const result = selectDownloads([release('v2.0.0', '2026-03-02T00:00:00Z', ['app-release.apk', 'rapp-2.0.0-android-x86_64.apk'])]);
  assert.equal(result.android, null);
});

test('every platform row has a selection rule', () => {
  assert.deepEqual(Object.keys(selectDownloads([])).sort(), [...PLATFORMS].sort());
});
```

现有的 `'finds the latest package independently for every platform'` 里加一行 `assert.equal(result.android, null);`（它的 fixture 里没有 APK）。import 那行加上 `PLATFORMS`。

- [ ] **Step 2: 跑，看它失败**

Run: `node --test website/releases.test.mjs`
Expected: FAIL（`PLATFORMS` 没有导出，`result.android` 是 `undefined`）

- [ ] **Step 3: 实现**

- `releases.mjs` 按 Files 改。
- `app.js`：
  - 三种语言的词：
    - en：`android:'Android', androidArch:'arm64 · Android 14+'`；
    - ja：`android:'Android', androidArch:'arm64 · Android 14 以降'`；
    - zh：`android:'安卓', androidArch:'arm64 · Android 14 及以上'`。
  - `arch` 写在 `render` 里：`const arch = name => name === 'macos' ? t.apple : name === 'android' ? t.androidArch : t.linuxArch;`。
  - `#download-meta` 和平台那一排的 `title` 都用它。
  - 平台那一排 `for (const name of PLATFORMS)`。没有 APK 时这一行显示 `安卓 — 暂未提供`（现有的 `unavailable` 写法）。
  - `apple_mobile` 那句「即将推出」不动。

- [ ] **Step 4: 跑**

Run: `node --test website/releases.test.mjs && node --check website/app.js && node website/build.mjs && rm -rf website/dist`
Expected: 全部 `ok`；最后一行是 `Prepared <N> public website files in website/dist/`，N 和改之前一样（没加新文件）。

`website/dist/` 不进仓库，用完就删。

- [ ] **Step 5: 提交**

```bash
git add website/releases.mjs website/app.js website/releases.test.mjs
git commit -m "feat(website): 下载页多一行安卓"
```

---

### Task 3: `build-android.sh release`、发版签名、生成密钥的脚本

规格 §13.3、§13.4。todo「安卓平板」里属于这些文件的三件小事一起做掉：NDK 路径报错文字、模板里的 TODO、正式签名。

这个任务不用真密钥：
- 测签名时用 scratchpad 里一把一次性的密钥（`RAPP_ANDROID_KEY_PROPS` 指过去）；
- 真密钥在 Task 8 由控制方生成；
- 没有密钥时，除了 `release`，其他一切照常。

**Files:**
- Modify: `scripts/build-android.sh`
- Create: `scripts/android-keygen.sh`
- Create: `scripts/test-build-android.sh`
- Modify: `gui/android/app/build.gradle.kts`

**Interfaces:**
- Produces:
  - `build-android.sh [debug|release] [--install <序列号>] [--build-name <x.y.z> --build-number <N>]`：
    - `debug`：调试签名，出 `gui/build/app/outputs/flutter-apk/app-debug.apk`，最后一行打印它的路径。
    - `release`：发版签名，出 `dist/rapp-<版本>-android-arm64.apk`。版本是 `--build-name`，没给就是 pubspec 的版本。最后三行依次是 `sha256 <64 位>`、`size <字节数>` 和 APK 的路径。
    - `--install <序列号>`：打完 `"$adb" -s <序列号> install -r <apk>`。序列号不打印。
    - `--build-name` 和 `--build-number` 要一起给，原样传给 `flutter build apk`。给了就在 stderr 写 `测试构建：版本号被覆盖，这个包不能发`。
    - 退出码：用法不对是 2；没有发版密钥、找不到 NDK、对齐不对、签名是调试证书，都是 1。
  - 密钥位置：`RAPP_ANDROID_KEY_PROPS`，没设就是 `$HOME/.rapp/android-release.properties`。文件里有四个键：`storeFile`（绝对路径）、`storePassword`、`keyAlias`、`keyPassword`。
  - `android-keygen.sh [<目录>]`：目录默认 `$HOME/.rapp`。
    - 生成 `<目录>/android-release.jks` 和 `<目录>/android-release.properties`，两个都是 600，目录是 700。
    - 已经有其中任何一个，就拒绝（exit 1，什么都不改）。
    - 只打印这两个路径和证书的 SHA-256 指纹，不打印口令。
  - Task 8、Task 9 用 `android-keygen.sh` 和 `release`。

- [ ] **Step 1: 先写 `scripts/test-build-android.sh`（照 `test-package.sh` 的 `check`、`eq`、`not` 写法，最后一行 `ALL OK`）**

每条都在 `T=$(mktemp -d)` 里做，`trap` 删掉。`CARGO` 指向一个假 cargo：`printf '#!/bin/sh\ntouch "%s/cargo-ran"\nexit 1\n' "$T" > "$T/cargo"; chmod +x "$T/cargo"`。下面这些都不会跑到 Gradle：

```bash
bad_usage() { CARGO=$T/cargo bash scripts/build-android.sh bogus >/dev/null 2>&1; [ $? = 2 ]; }
check "unknown mode is exit 2" bad_usage
half_override() { CARGO=$T/cargo bash scripts/build-android.sh debug --build-name 0.0.1 >/dev/null 2>&1; [ $? = 2 ]; }
check "--build-name without --build-number is exit 2" half_override
no_key() {
    local err rc=0
    err=$(RAPP_ANDROID_KEY_PROPS=$T/none.properties CARGO=$T/cargo bash scripts/build-android.sh release 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *没有发版密钥* ]] && [ ! -e "$T/cargo-ran" ]
}
check "release without the key fails before building" no_key
no_store() {
    local err rc=0
    printf 'storeFile=%s\n' "$T/missing.jks" >"$T/p.properties"
    err=$(RAPP_ANDROID_KEY_PROPS=$T/p.properties CARGO=$T/cargo bash scripts/build-android.sh release 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *没有发版密钥* ]] && [ ! -e "$T/cargo-ran" ]
}
check "release with a properties file but no keystore fails the same way" no_store
no_ndk() {
    local err rc=0
    err=$(ANDROID_NDK_HOME=$T/nondk CARGO=$T/cargo bash scripts/build-android.sh debug 2>&1 >/dev/null) || rc=$?
    [ "$rc" = 1 ] && [[ $err == *找不到\ NDK* ]] && [ ! -e "$T/cargo-ran" ]
}
check "missing NDK is a clear message" no_ndk
keygen() {
    local out pw
    out=$(bash scripts/android-keygen.sh "$T/k") || return 1
    pw=$(sed -n 's/^storePassword=//p' "$T/k/android-release.properties")
    [ -n "$pw" ] && [[ $out != *"$pw"* ]] &&
        [ "$(stat -f %Lp "$T/k/android-release.properties")" = 600 ] &&
        [ "$(stat -f %Lp "$T/k/android-release.jks")" = 600 ] &&
        [ "$(stat -f %Lp "$T/k")" = 700 ] &&
        [[ $out == *SHA256* ]] &&
        /usr/bin/grep -q '^keyAlias=rapp$' "$T/k/android-release.properties"
}
check "keygen writes 600 files and never prints the password" keygen
keygen_again() {
    local before
    before=$(shasum "$T/k/android-release.jks")
    ! bash scripts/android-keygen.sh "$T/k" >/dev/null 2>&1 && [ "$(shasum "$T/k/android-release.jks")" = "$before" ]
}
check "keygen refuses to overwrite" keygen_again
```

`keygen` 要用到 `keytool`。脚本自己按 `build-android.sh` 的写法补 `JAVA_HOME`，用 `$JAVA_HOME/bin/keytool`。

- [ ] **Step 2: 跑，看它失败**

Run: `bash scripts/test-build-android.sh`
Expected: `FAIL: unknown mode is exit 2`（现在的脚本对 `bogus` 也是 2，那就是 `FAIL: --build-name without --build-number is exit 2`），总之停在前几条。

- [ ] **Step 3: 写 `scripts/android-keygen.sh`**

- `set -euo pipefail; umask 077`。
- 两个文件有一个已存在，就 `echo "已经有发版密钥：<路径>，不覆盖" >&2; exit 1`。
- `mkdir -p "$dir" && chmod 700 "$dir"`。
- 口令：`RAPP_KEY_PW=$(openssl rand -hex 24)`，`export` 给 keytool 用。
- 生成：
  ```bash
  "$JAVA_HOME/bin/keytool" -genkeypair -storetype PKCS12 -keystore "$dir/android-release.jks" \
    -alias rapp -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=rApp" \
    -storepass:env RAPP_KEY_PW -keypass:env RAPP_KEY_PW >/dev/null 2>&1
  ```
  PKCS12 的密钥口令和库口令必须相同，所以用同一个。
- properties 用 `printf` 写：`storeFile=<绝对路径>`、`storePassword=…`、`keyAlias=rapp`、`keyPassword=…`。然后对两个文件都 `chmod 600`。
- 打印：两个路径，加上 `keytool -list -v -keystore … -storepass:env RAPP_KEY_PW | /usr/bin/grep 'SHA256:'` 那一行。
- 最后一行提醒：`把这两个文件另存一份到这台 Mac 以外的地方；丢了以后的版本就装不上去，用户只能卸载重装。`

- [ ] **Step 4: 改 `scripts/build-android.sh`**

照 `scripts/build-ios.sh` 的写法改：

- 文件头的说明换成三行用法（和 Interfaces 一样）。删掉 `release 包在 P3` 那段。
- 解析参数：
  - 第一个是模式；后面 `--install <序列号>`、`--build-name <x>`、`--build-number <n>` 顺序随意。
  - 不认识的参数、缺值、或者覆盖只给了一个，都 `usage` 并 exit 2。
- `release` 时、在任何构建之前，先找密钥：
  - `props=${RAPP_ANDROID_KEY_PROPS:-$HOME/.rapp/android-release.properties}`；
  - 只用 `sed -n 's/^storeFile=//p'` 读 `storeFile` 一个键；
  - 文件不在、或者 `storeFile` 指的文件不在，就 `echo "没有发版密钥：$props（生成见 scripts/android-keygen.sh）" >&2; exit 1`；
  - 然后 `export RAPP_ANDROID_KEY_PROPS="$props"` 给 Gradle。
- `llvm=` 之前：`[ -d "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" ] || { echo "找不到 NDK：$ANDROID_NDK_HOME（装 ndk;28.2.13676358，或设 ANDROID_NDK_HOME）" >&2; exit 1; }`。这样就不会再出现 `echo …/*/bin` 没展开的那种看不懂的报错。
- `.so` 的构建、导出数、`LOAD` 对齐这几步不变。
- `flutter build apk --$mode --target-platform android-arm64`，有覆盖就加 `--build-name … --build-number …`。不传 `--dart-define`。
- `release` 之后再做这几件：
  - 签名核对：`apksigner verify --print-certs <apk>`，输出里有 `CN=Android Debug`，或者 verify 失败，都算 FAIL（exit 1）。
  - 16 KB 对齐：`zipalign -c -P 16 4 <apk>`，不过就 FAIL（exit 1）。如果失败只出在 Flutter 自己的 `libflutter.so` 上，实施者停下回报，不绕过。
  - `mkdir -p "$repo/dist"`，拷成 `dist/rapp-$name-android-arm64.apk`。
  - 打印 `sha256 $(shasum -a 256 … | cut -d' ' -f1)`、`size $(stat -f %z …)`、路径。
- `git checkout -- gui/pubspec.lock` 照旧。
- `--install` 放在最后做。

- [ ] **Step 5: 改 `gui/android/app/build.gradle.kts`**

- 删掉模板留下的三段注释：`// TODO: Specify your own unique Application ID …`、`// You can update the following values …` 那两行、`// TODO: Add your own signing config …` 那两行。
- 文件顶上读密钥。只读文件，不打印：
  ```kotlin
  val releaseKey = java.util.Properties().also { p ->
      val f = file(System.getenv("RAPP_ANDROID_KEY_PROPS") ?: "${System.getProperty("user.home")}/.rapp/android-release.properties")
      if (f.isFile) f.inputStream().use(p::load)
  }.takeIf { it.getProperty("storeFile") != null }
  ```
- `android { signingConfigs { if (releaseKey != null) create("release") { storeFile = file(…); storePassword = …; keyAlias = …; keyPassword = … } } }`。
- `buildTypes.release.signingConfig = signingConfigs.findByName("release")`。不再退回调试密钥（规格 §13.3：调试包和发版包不能互相覆盖安装）。
- `gradle.taskGraph.whenReady`：没有 `releaseKey`、而且图里有名字带 `Release` 的任务时，`throw GradleException("没有发版密钥：…（生成见 scripts/android-keygen.sh）")`。这是给直接跑 `flutter build apk --release` 的人的第二道闸。

- [ ] **Step 6: 跑脚本测试**

Run: `bash scripts/test-build-android.sh && bash scripts/test-package.sh`
Expected: 两个都是 `ALL OK`

- [ ] **Step 7: 真的打一遍（一次性密钥，scratchpad 里）**

1. `bash scripts/android-keygen.sh <scratchpad>/p3-throwaway-key`。
2. `scripts/build-android.sh debug`：最后一行是 `app-debug.apk` 的路径。`git checkout gui/pubspec.lock rust/Cargo.lock`。
3. `RAPP_ANDROID_KEY_PROPS=<scratchpad>/p3-throwaway-key/android-release.properties scripts/build-android.sh release --build-name 0.0.1 --build-number 9001`：
   - stderr 有「测试构建」那一句；
   - 最后三行是 `sha256 …`、`size …`、`…/dist/rapp-0.0.1-android-arm64.apk`。
   - 然后 `git checkout gui/pubspec.lock rust/Cargo.lock`。
4. `$ANDROID_HOME/build-tools/36.0.0/aapt2 dump badging dist/rapp-0.0.1-android-arm64.apk | head -1`：有 `versionCode='9001' versionName='0.0.1'`。
5. `$ANDROID_HOME/build-tools/36.0.0/apksigner verify --print-certs dist/rapp-0.0.1-android-arm64.apk | /usr/bin/grep DN`：是 `CN=rApp`。
6. 不设 `RAPP_ANDROID_KEY_PROPS`、`~/.rapp` 里也没有密钥时：
   - `cd gui && RAPP_ANDROID_KEY_PROPS=/nonexistent JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home ~/development/flutter/bin/flutter build apk --release --target-platform android-arm64`：失败，输出里有 `没有发版密钥`。
   - 然后 `git checkout gui/pubspec.lock rust/Cargo.lock`。
7. 正式包装到 36 上，确认它起得来：
   - `"$adb" -s emulator-5556 uninstall com.rapphub.rapp; "$adb" -s emulator-5556 install dist/rapp-0.0.1-android-arm64.apk && "$adb" -s emulator-5556 shell am start -n com.rapphub.rapp/.MainActivity`；
   - 10 s 后 `"$adb" -s emulator-5556 shell pidof com.rapphub.rapp` 非空；
   - `logcat -d -s rapp:I` 里没有 `FATAL`。
   - 这一步验的是 R8 裁剪后照样能起；正式包第一次真的跑。
   - 验完卸载：一次性密钥签的包，和后面真密钥签的包不能互相覆盖。
8. `rm -rf dist`。

- [ ] **Step 8: 提交**

```bash
git add scripts/build-android.sh scripts/android-keygen.sh scripts/test-build-android.sh gui/android/app/build.gradle.kts
git commit -m "feat(android): build-android.sh release 用发版密钥签名，缺密钥时说清楚"
```

---

### Task 4: Kotlin 安装器，通道上的五个方法

规格 §6.4、§13.2 第 4、5 步；P0 结果 §7。

**Files:**
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/Installer.kt`
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`
  - `onCreate` 里注册接收器。
  - `AndroidHost` 加 `installResult`。
  - `else ->` 那条链加上 `Installer.handle`。
- Modify: `gui/android/app/src/main/AndroidManifest.xml`（加 `REQUEST_INSTALL_PACKAGES`）
- Modify: `gui/lib/android_channel.dart`
- Test: `gui/test/android_channel_test.dart`

**Interfaces:**
- Produces (Kotlin，通道 `rapp/android`)：
  - `canInstall` → `Boolean`（`packageManager.canRequestPackageInstalls()`）。
  - `openInstallSettings` → `null`。用现有的 `start(...)` 打开 `Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:$packageName"))`。
  - `installApk {path}`：
    - `path` 不在 `cacheDir/update/` 下（用 `canonicalPath` 比），回 `error("bad_path")`，不建会话。
    - 否则在单线程 executor 上做这几步：
      1. 先 `abandonSession` 掉本包留下的 `mySessions`；
      2. `createSession(SessionParams(MODE_FULL_INSTALL))`；
      3. `openWrite("rapp.apk", 0, length)` 拷进去，`fsync`；
      4. `commit(PendingIntent.getBroadcast(app, 0, Intent(ACTION).setPackage(packageName), FLAG_UPDATE_CURRENT or FLAG_MUTABLE).intentSender)`。
    - 写的过程中任何异常都 `session.abandon()`，在主线程上回 `error("install_failed", 消息)`。
    - commit 之后在主线程上回 `success(null)`。
  - `versionCode` → `Long`（`getPackageInfo(packageName, 0).longVersionCode`）。
  - `updateTestUrl` → `String?`：`FLAG_DEBUGGABLE` 时，`files/rapp-update-test` 存在就回它去掉空白后的第一行；否则回 `null`。照 `SpeechHost.kt` 的 `debuggable()` 和 `TEST` 写。
  - 接收器：
    - `Installer.register(app) { status, message -> host.installResult(status, message) }`，在 `onCreate` 里、`host` 建好之后调用。
    - 动作是 `com.rapphub.rapp.INSTALL_RESULT`，注册时带 `RECEIVER_NOT_EXPORTED`。
    - `STATUS_PENDING_USER_ACTION` 时，取 `EXTRA_INTENT` 加 `FLAG_ACTIVITY_NEW_TASK`，用 `app.startActivity` 拉起，不回 Dart。
    - 其余状态交给 `host.installResult(status, EXTRA_STATUS_MESSAGE)`，它在主线程上 `channel.invokeMethod("installResult", mapOf("status" to s, "message" to m))`。
  - logcat（tag `rapp`）：
    - `install: start <字节数>`：每次 `installApk` 进来、路径核对过之后都打这一行。Task 9 拿它当「调没调安装」的证据。
    - `install: committed <sessionId>`、`install: abandoned <消息>`、`install: status <s>`。
- Produces (Dart，`AndroidChannel`)：
  ```dart
  Future<bool> canInstall();
  Future<void> openInstallSettings();           // withSystemUi, hold: _held
  Future<void> installApk(String path);         // withSystemUi, hold: _held
  Future<int> versionCode();
  Future<String?> updateTestUrl();
  Stream<InstallResult> get installResults;     // the `installResult` calls, and only those

  enum InstallOutcome { success, cancelled, failed }
  class InstallResult {
    const InstallResult(this.outcome, this.message);
    factory InstallResult.fromMap(Map<Object?, Object?> m);  // status 0 → success, 3 → cancelled, else failed
    final InstallOutcome outcome;
    final String message;
  }
  ```
  - `events` 和 `installResults` 共用一个 `setMethodCallHandler`：`installResult` 只进 `installResults`，其余照旧进 `events`。不管先听哪个流，另一个都不受影响。
  - 加了 `withSystemUi`，系统确认框、设置页盖住 App 时不当成进后台（和 P2 的分享、选文件一样）。
  - Task 5 只用这几个名字。

- [ ] **Step 1: 先写 Dart 通道测试（`gui/test/android_channel_test.dart`）**

```dart
test('canInstall, versionCode and updateTestUrl ask the platform', () async {
  // handler answers canInstall → true, versionCode → 9001, updateTestUrl → null
  expect(await ch.canInstall(), isTrue);
  expect(await ch.versionCode(), 9001);
  expect(await ch.updateTestUrl(), isNull);
  expect(calls.map((c) => c.method), ['canInstall', 'versionCode', 'updateTestUrl']);
});

test('installApk sends the path and holds the system UI', () async {
  await ch.installApk('/c/update/rapp-0.0.2.apk');
  expect(calls.single.method, 'installApk');
  expect(calls.single.arguments, {'path': '/c/update/rapp-0.0.2.apk'});
  // same check as the existing share/openFile tests: systemUiActive is true while the call is out
});

test('installResult from the platform arrives on installResults, not on events', () async {
  final results = <InstallResult>[], events = <String>[];
  ch.installResults.listen(results.add);
  ch.events.listen(events.add);
  // m.handlePlatformMessage(... encodeMethodCall(MethodCall('installResult', {'status': 3, 'message': 'INSTALL_FAILED_ABORTED'})) ...)
  // then a 'pathChanged'
  await pumpEventQueue();
  expect(results.single.outcome, InstallOutcome.cancelled);
  expect(results.single.message, 'INSTALL_FAILED_ABORTED');
  expect(events, ['pathChanged']);
});

test('InstallResult.fromMap: 0 success, 3 cancelled, anything else failed', () {
  expect(InstallResult.fromMap({'status': 0}).outcome, InstallOutcome.success);
  expect(InstallResult.fromMap({'status': 3}).outcome, InstallOutcome.cancelled);
  expect(InstallResult.fromMap({'status': 4, 'message': 'x'}).outcome, InstallOutcome.failed);
  expect(InstallResult.fromMap({}).outcome, InstallOutcome.failed);
});
```

「holds the system UI」照这个文件里现有 `share` 那条测试的断言写。

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/android_channel_test.dart`
Expected: 编译失败（`canInstall`、`InstallResult` 都没有定义）

- [ ] **Step 3: 实现 Dart 一侧，然后跑通**

Run: 同上。Expected: 全过。`git checkout gui/pubspec.lock`

- [ ] **Step 4: 实现 Kotlin 一侧和清单权限**

`Installer` 是一个 `object`，形状照 `Files.kt`：`fun handle(app: Application, start: (Intent) -> Unit, call: MethodCall, result: MethodChannel.Result): Boolean`，认得的方法回 `true`。`AndroidManifest.xml` 加 `<uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />`。

- [ ] **Step 5: 跑一遍（36）**

1. `scripts/build-android.sh debug`，装到 36，起。
2. `$ANDROID_HOME/build-tools/36.0.0/aapt2 dump permissions gui/build/app/outputs/flutter-apk/app-debug.apk | /usr/bin/grep -c REQUEST_INSTALL_PACKAGES` 是 `1`。
3. 这时界面还没有入口（Task 6 才有），这一步只证明包能编、能起，`logcat -d -s rapp:I` 里没有 `FATAL`。几个方法的真实行为在 Task 6 第 5 步验。
4. `git checkout gui/pubspec.lock rust/Cargo.lock`。

- [ ] **Step 6: 提交**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/Installer.kt gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt gui/android/app/src/main/AndroidManifest.xml gui/lib/android_channel.dart gui/test/android_channel_test.dart
git commit -m "feat(android): PackageInstaller 安装器和通道上的 installApk、canInstall、openInstallSettings"
```

---

### Task 5: 更新器 `AndroidUpdate`

规格 §13.2 第 1–7 步。纯 Dart，一个 `ChangeNotifier`。

**Files:**
- Create: `gui/lib/android_update.dart`
- Modify: `gui/lib/update.dart`（只改名：`_newer` → `isNewerVersion`，两处调用跟着改）
- Test: `gui/test/android_update_test.dart`

**Interfaces:**
- Consumes：Task 4 的 `AndroidChannel` 方法、`InstallResult`、`InstallOutcome`；`AndroidChannel.version()`（versionName，已有）；`isNewerVersion(String? a, String b)`。
- Produces:
  ```dart
  const androidManifestUrl = 'https://github.com/wizlijun/rapp/releases/latest/download/latest.json';
  const androidInstallNote = '系统可能要你勾选一项风险提示、输入锁屏密码。装完会回到桌面，请再打开 rApp。';

  class AndroidRelease {
    const AndroidRelease({required this.version, required this.url, required this.sha256, required this.size});
    final String version, url, sha256;
    final int size;
  }
  /// null when the manifest has no `android-arm64`. FormatException when it is unreadable:
  /// not JSON, no X.Y.Z version, url not https (http only with [allowLocalHttp] and host 127.0.0.1),
  /// sha256 not 64 hex, size not a positive int.
  AndroidRelease? parseAndroidManifest(String body, {bool allowLocalHttp = false});

  enum AndroidUpdateState { idle, checking, upToDate, available, downloading, needsPermission, ready, installing, failed }
  enum AndroidUpdateFailure { check, download, hash, rejected }
  class AndroidUpdateStatus {
    const AndroidUpdateStatus(this.state, {required this.current, this.latest, this.received = 0, this.failure});
    final AndroidUpdateState state;
    final String current;            // versionName
    final AndroidRelease? latest;
    final int received;              // bytes, while downloading
    final AndroidUpdateFailure? failure;
  }
  enum AndroidUpdateAction { check, update, cancel, openSettings, install, retry }
  ({String line, List<AndroidUpdateAction> actions, String? note}) androidUpdateView(AndroidUpdateStatus s);

  class AndroidUpdate extends ChangeNotifier {
    AndroidUpdate({required AndroidChannel channel, required String cacheDir, required String stateFile, DateTime Function()? now});
    AndroidUpdateStatus get status;
    bool get badge;                         // available, downloading, needsPermission, ready, installing
    Future<void> start();                   // once, at launch
    Future<void> resumed();                 // every return to the foreground
    Future<void> run(AndroidUpdateAction a); // what the section's buttons call
    @visibleForTesting
    void debugSetStatus(AndroidUpdateStatus s);
  }
  ```
  - Task 6 只用 `status`、`badge`、`start`、`resumed`、`run`、`androidUpdateView`、`debugSetStatus`、`AndroidUpdateAction`、`androidInstallNote`。

**`androidUpdateView` 的文案**（`x` 是 `current`，`y` 是 `latest.version`）：

| 状态 | line | actions |
|---|---|---|
| idle | `当前 x` | check |
| upToDate | `当前 x · 已是最新` | check |
| checking | `当前 x · 正在检查` | — |
| available | `当前 x · 有新版本 y（N.N MB）`，大小是 `(size / 1e6).toStringAsFixed(1)` | update |
| downloading | `正在下载 y · P%`，`P = received * 100 ~/ size` | cancel |
| needsPermission | `需要允许 rApp 安装应用` | openSettings |
| ready | `y 已下载` | install |
| installing | `正在安装 y` | install |
| failed | check `检查失败`、download `下载失败`、hash `校验不对`、rejected `被系统拒绝` | retry |

- `note`：actions 里有 update、openSettings 或 install 时是 `androidInstallNote`，否则是 `null`。
- 按钮的字：检查更新、更新、取消、去设置、安装、重试。
- 哪儿都没有「自动安装」字样。

**行为（实施者照这个写，测试钉住每一条）：**
- 文件：
  - 下载目录是 `$cacheDir/update/`，边下边写 `rapp-<y>.apk.part`，对上了改名成 `rapp-<y>.apk`。
  - 状态文件是 `stateFile`（Task 6 传 `<数据根>/local/android-update.json`），内容 `{"checked_at": ISO-8601, "installing": {"version": y, "from_code": N}}`，两项都可以没有。读不出来就当空的。
- `start()`：
  1. 先读 `versionName`、`versionCode`。
  2. 状态文件里有 `installing`：不管 `versionCode > from_code`（装成了）还是没变（没装成），都删掉 `installing` 和整个 `cacheDir/update/`，从 idle 开始。没有 `installing`：也删 `cacheDir/update/`，清掉上次被杀时留下的残包。
  3. 订阅 `installResults`。
  4. 调一次 `resumed()`。
- `resumed()`：
  - 在 needsPermission，而且 `canInstall()` 已经是真：接着 `install`。不是真就什么都不做，不再打开设置页。
  - 在 idle、upToDate 或 failed(check)，而且距 `checked_at` 满 20 小时（或者从没查过）：调 `check`。
  - 其他状态什么都不做。
- `check`：
  - 地址：`kReleaseMode` 时永远用 `androidManifestUrl`；否则 `updateTestUrl()` 有值就用它，并允许 `http://127.0.0.1`。
  - `HttpClient`：`connectionTimeout` 10 s，正文最多读 64 KiB，状态码不是 200 就算失败。
  - 结果：
    - 有安卓项、而且 `isNewerVersion(y, x)`：available；
    - 没有安卓项，或者不比当前新：upToDate；
    - 出错：failed(check)。
  - 只有成功时才写 `checked_at`。
- `update`：从 available，或者 latest 已知时的 failed(download/hash/rejected) 开始。
  - 下载用同一套超时，中间 30 s 没收到字节也算失败。
  - 边下边喂 `sha256.startChunkedConversion`。进度每多 1% 才 `notifyListeners` 一次。
  - 累计字节一超过 `size` 就停下：failed(hash)。
  - 下完时大小不等或哈希不等：failed(hash)。非 200、连接断了、超时：failed(download)。这两种都先关掉文件、再删 `.part`。
  - 对上了：`canInstall()` 是真就 ready，否则 needsPermission。
- `cancel`：只在 downloading 时有用。中止请求，删掉 `.part`，回到 available。
- `openSettings`：`openInstallSettings()`，状态不变，回来由 `resumed()` 接着做。
- `install`：
  1. 先把 `installing: {version: y, from_code: versionCode}` 写进状态文件，再调 `installApk(<apk 路径>)`，进 installing。
  2. `installApk` 抛错：failed(rejected)，删包、删 `installing`。
  3. `installResults` 来了：
     - `cancelled`：回 ready，包留着，删 `installing`。
     - `failed`：failed(rejected)，删包、删 `installing`。
     - `success`：什么都不做，等进程被杀，下次启动再判。
- `retry`：latest 已知时调 `update`，否则调 `check`。
- 更新不看有没有会话开着（第 6 步）。

- [ ] **Step 1: 先写测试（`gui/test/android_update_test.dart`）**

准备：
- 用 `TestWidgetsFlutterBinding.ensureInitialized()`。
- `AndroidChannel(MethodChannel('test/android'))` 的假 handler 回这几样：`version` → `'0.0.1'`，`versionCode` → `9001`，`canInstall` → 变量 `canInstall`，`updateTestUrl` → `'http://127.0.0.1:$port/latest.json'`，`installApk` → 记下调用（`installCalls`），同时记下那一刻状态文件的内容。
- `HttpServer.bind('127.0.0.1', 0)`，按测试回清单和 APK 字节。清单用 `jsonEncode` 拼，形状和 `write_manifest` 一样。
- `cacheDir`、`stateFile` 在 `Directory.systemTemp.createTempSync()` 里。
- 时间用可调的 `now`。

清单解析：
- `'parseAndroidManifest reads the android-arm64 item'`：version、url、sha256、size 都对。
- `'no android-arm64 item is null'`：只有 `macos-arm64` 时回 `null`。
- `'http asset url is refused unless local http is allowed, and then only 127.0.0.1'`：
  - `http://127.0.0.1:1/a.apk` 不带 `allowLocalHttp` 时是 FormatException，带了就通过；
  - `http://10.0.2.2/a.apk` 带了也是 FormatException。
- `'bad sha256, zero size or a bad version is a FormatException'`：三种各一条。

界面文案：
- `'androidUpdateView: line and buttons for every state'`：上面那张表一行一个 `expect`，大小用 12345678 字节 → `（12.3 MB）`，进度用 received 6172839 → `45%`。
- `'the install note goes with 更新, 去设置 and 安装 only'`：available、needsPermission、ready、installing 有 `androidInstallNote`；idle、upToDate、checking、downloading、failed 是 `null`。

检查：
- `'check with no android item: 已是最新'`。
- `'check finds a newer version: available, and badge is on'`。
- `'same version: 已是最新'`：清单里是 0.0.1。
- `'check failure: 检查失败; 重试 checks again'`：第一次回 500，第二次正常，`run(retry)` 之后是 available。
- `'resumed checks again only after 20 hours'`：`start` 查了一次；`now` + 19 h 时 `resumed` 不发请求（服务器计数不变）；+ 20 h 时发。
- `'a failed check does not move checked_at'`。

下载：
- `'download verifies and becomes ready; without permission it is needsPermission'`：两种 `canInstall` 各跑一遍；`rapp-0.0.2.apk` 在，`.part` 不在。
- `'wrong sha256: 校验不对, the file is deleted and installApk is never called'`：`cacheDir/update` 空，`installCalls` 空。
- `'server sends more bytes than the manifest: 校验不对, reading stops'`：服务器先给 `size + 1` 字节，再挂住不结束。测试在 2 s 内结束，证明它没等到底。
- `'a 404 or a dropped connection: 下载失败, nothing left'`：两种各一条。
- `'cancel while downloading: back to available, nothing left'`：服务器给一半就停住。

安装：
- `'install writes the pending record before installApk is called'`：installApk 被调的那一刻，状态文件里有 `installing: {version: 0.0.2, from_code: 9001}`。
- `'installApk error: 被系统拒绝, apk and record removed'`。
- `'installResult cancelled goes back to ready and keeps the apk'`。
- `'installResult failed: 被系统拒绝'`。
- `'resumed with permission now granted goes on to install'`：needsPermission → `canInstall` 改成真 → `resumed()` → installApk 被调。
- `'resumed without permission stays at needsPermission and opens nothing'`：没有 `openInstallSettings` 调用，也没有 `installApk`。

启动：
- `'start with a pending install and a higher versionCode clears the record and cacheDir/update'`：versionCode 回 9002。
- `'start with a pending install but the same versionCode also clears'`。
- `'start without a pending install deletes leftovers'`：`cacheDir/update` 里预先放 `rapp-0.0.2.apk.part`。
- `'an unreadable state file counts as empty'`：状态文件里写 `{oops`，`start` 不抛错，照常检查。

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/android_update_test.dart`
Expected: 编译失败（`android_update.dart` 不存在）

- [ ] **Step 3: `update.dart` 改名，实现 `android_update.dart`**

`isNewerVersion` 的说明照抄 `_newer` 的那一行。

- [ ] **Step 4: 跑**

Run: `cd gui && ~/development/flutter/bin/flutter test test/android_update_test.dart test/update_test.dart && ~/development/flutter/bin/flutter analyze`
Expected: 全过，analyze 没有问题。然后 `git checkout gui/pubspec.lock`。

- [ ] **Step 5: 提交**

```bash
git add gui/lib/android_update.dart gui/lib/update.dart gui/test/android_update_test.dart
git commit -m "feat(android): App 内更新的模型：查、下、验、装，下次启动判成败"
```

---

### Task 6: 「版本与升级」一节、本机红点、接到入口

规格 §13.2「界面在哪」。

**Files:**
- Create: `gui/lib/pages/android_update_section.dart`
- Modify: `gui/lib/ui/main_window.dart`
  - 加参数 `final AndroidUpdate? androidUpdate`。
  - 改 `settings:` 和 `localBadge`（约 432–455 行）。
- Modify: `gui/lib/main_mobile.dart`
  - 加可选参数 `AndroidUpdate Function(DataDir data, MobilePaths paths)? update`。
  - 建好后 `start()`，挂上 `AppLifecycleListener(onResume: u.resumed)`，传给 `MainWindow`。
- Modify: `gui/lib/main_android.dart`
  - 传 `update: (data, paths) => AndroidUpdate(channel: channel, cacheDir: (paths as AndroidPaths).cache, stateFile: '${data.localDir}/android-update.json')`。
- Test: `gui/test/pages/android_update_section_test.dart`、`gui/test/ui/main_window_test.dart`

**Interfaces:**
- Consumes：Task 5 的 `AndroidUpdate`（`status`、`badge`、`run`、`debugSetStatus`），`androidUpdateView`，`androidInstallNote`，`AndroidUpdateAction`。
- Produces:
  - `AndroidUpdateSection({required AndroidUpdate update})`：
    - 标题「版本与升级」，一行字，一个按钮。
    - 有 `note` 时，在按钮下面放一行小字，用 `RappTokens` 的次要文字色。
    - 按钮用 `RappButton.secondary`，key 是 `ValueKey('android-update-${action.name}')`。
    - 样子照 `pages/update_section.dart`。
  - `MainWindow` 不传 `androidUpdate` 时，行为和现在一模一样。
    - `settings:`：`androidUpdate != null` 时是 `AndroidUpdateSection`；否则走原来的分支。
    - `localBadge:`：`caps.onlineUpdate && updateBadge(...) || (widget.androidUpdate?.badge ?? false)`。
    - 包它的 `ListenableBuilder` 改成 `Listenable.merge([widget.monitor, widget.androidUpdate])`。
  - `caps.onlineUpdate` 在安卓上仍然是 `false`（`platform_caps_test.dart:14` 不改）。

- [ ] **Step 1: 先写测试**

`gui/test/pages/android_update_section_test.dart`：
- `'each state shows its line and button, and taps reach the model'`：
  - 用 `debugSetStatus` 依次设 available → 找到 `当前 0.0.1 · 有新版本 0.0.2（12.3 MB）` 和 key `android-update-update`；点它，模型收到 `run(update)`。
  - 测试里用一个 `AndroidUpdate` 的子类，覆写 `run` 只记录。
- `'the note shows under 更新 and 安装, not under 检查更新'`：available、ready 时 `find.text(androidInstallNote)` 找到一个；idle 时找不到。
- `'no 自动安装 anywhere'`：所有状态下 `find.textContaining('自动')` 都找不到。

`gui/test/ui/main_window_test.dart`（挨着 iOS 那组，换 `caps` 为 `PlatformCaps.of('android')`）：
- `'android: 全局设置 has 版本与升级, and 本机 lights for a new version'`：
  - 传入的 `androidUpdate` 先 `debugSetStatus(available)`；
  - `tester.widget<SidePanel>(find.byType(SidePanel)).settings` 是 `AndroidUpdateSection`；
  - 「本机」有 `'本机，有新版本'` 的语义标签；
  - 再设成 upToDate，红点没了。
- `'without androidUpdate the settings slot is unchanged'`：iOS 那条现有测试原样过，不用改。

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/pages/android_update_section_test.dart test/ui/main_window_test.dart`
Expected: 编译失败

- [ ] **Step 3: 实现，然后跑通**

Run: 同上，再加 `~/development/flutter/bin/flutter analyze`。Expected: 全过。`git checkout gui/pubspec.lock`

- [ ] **Step 4: 本机服务器（为第 5 步准备，Task 9 照用）**

1. `mkdir -p <scratchpad>/p3-srv`。
2. 用 `--build-name 0.0.2 --build-number 9002` 打一个调试包，拷成 `<scratchpad>/p3-srv/rapp-0.0.2-android-arm64.apk`。
3. 用 `--build-name 0.0.1 --build-number 9001` 再打一个，拷成 `<scratchpad>/p3-v1.apk`。
4. 每次打完都 `git checkout gui/pubspec.lock rust/Cargo.lock`。
5. 清单用 `write_manifest` 写，macOS 那一项随便填，安卓那一项是真的：
   ```bash
   source scripts/lib/release.sh
   a=<scratchpad>/p3-srv/rapp-0.0.2-android-arm64.apk
   write_manifest <scratchpad>/p3-srv/latest.json 0.0.2 https://x/r.zip "$(printf 'a%.0s' $(seq 64))" 1 "" 2026-11-28T00:00:00Z \
     http://127.0.0.1:8765/rapp-0.0.2-android-arm64.apk "$(shasum -a 256 "$a" | cut -d' ' -f1)" "$(stat -f %z "$a")"
   ```
6. 起服务器（`run_in_background`），然后 `"$adb" -s emulator-5556 reverse tcp:8765 tcp:8765`。

- [ ] **Step 5: 跑一遍（36）**

1. 卸载，装 `p3-v1.apk`，起。
2. 写钩子：`"$adb" -s emulator-5556 shell "run-as com.rapphub.rapp sh -c 'echo http://127.0.0.1:8765/latest.json > files/rapp-update-test'"`。
3. 重开：`am force-stop`，再 `am start`。
4. 侧边面板「全局设置」：应该是 `当前 0.0.1 · 有新版本 0.0.2（…MB）` 加「更新」，下面有那一行小字，「本机」有红点。点击用 `uiautomator dump` 找坐标。
5. 只看到这里就行，整条路在 Task 9 走。
6. 截图放 scratchpad。

- [ ] **Step 6: 提交**

```bash
git add gui/lib/pages/android_update_section.dart gui/lib/ui/main_window.dart gui/lib/main_mobile.dart gui/lib/main_android.dart gui/test/pages/android_update_section_test.dart gui/test/ui/main_window_test.dart
git commit -m "feat(android): 全局设置里的「版本与升级」，有新版本时本机亮红点"
```

---

### Task 7: 文档：`CLAUDE.md` 发版步骤、README 安装说明；规格跟着改

规格 §13.5、§14.5。这个任务在分支上改，随分支合并才生效。发版 session 现在照旧，合并前它看不到这些改动。

**Files:**
- Modify: `CLAUDE.md`（「合并与发版」一节）
- Modify: `README.md`、`README.zh-CN.md`（安装表）
- Modify: `website/README.md`（第 16 行那段里「There is currently no Windows package.」那一句）
- Modify: `docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md`

**Interfaces:**
- Consumes：Task 1 的 `package-macos.sh [<apk>]`，Task 3 的 `build-android.sh release`、`android-keygen.sh`，Task 5 的状态名。

- [ ] **Step 1: `CLAUDE.md`**

改「发版 session」的发版步骤和规矩，照下面写：

- 第 3 步改成两句：
  - 先 `scripts/build-android.sh release`，出 `dist/rapp-<版本>-android-arm64.apk`，它会打印 sha256 和大小。编不过、或者没有密钥，就是门禁失败：停下来报告用户。
  - 再 `scripts/package-macos.sh dist/rapp-<版本>-android-arm64.apk`，打 macOS Apple 芯片包（zip、pkg、带 `android-arm64` 的 latest.json）。`package-macos.sh` 会先清空 `dist/`，APK 它自己先拷到一边。
- 第 4 步：上传的资源里加上 APK。核对 digest 时，APK 的值和 `plutil -extract assets.android-arm64.sha256 raw -o - dist/latest.json` 对一遍。
- 「只影响 Linux」「只影响 Windows」那两条各加半句：也就不出 APK。
- 新加一条：只影响安卓的改动（`gui/android/`、`rust/android-ffi/`、`scripts/build-android.sh`）也照常发一个完整的补丁版本，macOS 包照打。只有一份清单、一条流程，代价是 macOS 用户收到一次内容没变的更新。
- 新加一条：发版密钥是 `~/.rapp/android-release.jks` 和 `~/.rapp/android-release.properties`，只在发版的这台 Mac 上。不进仓库，不打印，不 `cat`。丢了以后的版本就装不上去，用户只能卸载重装，所以要另存一份在别处。
- 「其他 session（做功能的）」第 5 条前面加一条：改了 `gui/android/` 或 `rust/android-ffi/` 的分支，合并前本机跑一次 `scripts/build-android.sh debug`。

- [ ] **Step 2: README**

安装表在 iPhone Duo 那一行前面加一行。
- `README.zh-CN.md`：
  ```
  | 安卓平板 · Android 14 及以上 · arm64 | 在发布页下载 `rapp-<版本>-android-arm64.apk`，点开安装。第一次装时，系统会要你给浏览器或文件管理器打开「允许安装未知应用」，打开后返回继续。以后在「全局设置 › 版本与升级」里更新；第一次更新也要给 rApp 打开同一项。装完 rApp 会回到桌面，再点一下打开。 |
  ```
- `README.md` 写意思一样的英文。界面上的词照写中文，后面括号里写英文意思：「允许安装未知应用」(Install unknown apps)、「全局设置 › 版本与升级」。
- `website/README.md`：把「There is currently no Windows package.」换成「There is currently no Windows package. The Android tablet package, `rapp-<version>-android-arm64.apk` (Android 14+, arm64), gets its own row; it is never the main download, which only offers desktop systems.」

- [ ] **Step 3: 提交文档**

```bash
git add CLAUDE.md README.md README.zh-CN.md website/README.md
git commit -m "docs: 发版步骤带上安卓 APK，README 写安卓平板怎么装"
```

- [ ] **Step 4: 规格按做出来的改**

- §6.5：注释「onlineUpdate：P3 做 App 内更新时再开」改成：「onlineUpdate 在安卓上保持 false：它说的是由 service 驱动的更新（`UpdateSection`）；安卓的更新由 `main_android.dart` 传进 `MainWindow`」。
- §13.1：补一句「`package-macos.sh` 收到的 APK，文件名、`versionName`、`versionCode` 要和 pubspec 一致，否则停下；它清空 `dist/` 之前先把 APK 拷到一边」。
- §13.2：
  - 状态写成做出来的九个：`idle`、`checking`、`upToDate`、`available`、`downloading`、`needsPermission`、`ready`、`installing`、`failed`。
  - 表里补三行：「正在安装 y | 安装」「检查失败 | 重试」「当前 x · 已是最新 | 检查更新」。
  - 第 7 步的小字写成最终文案 `androidInstallNote`。
  - `main_window.dart:391` 改成现在的行号。
  - 补一句：没装成，下次启动也清状态、删包。
- §13.4：用法补 `--build-name`、`--build-number`（只给测试包用），补 `RAPP_ANDROID_KEY_PROPS`、`android-keygen.sh`，补 `apksigner` 和 `zipalign -P 16` 两项核对。
- §13.5：在末尾加一句「已在 P3 落进 `CLAUDE.md`」。
- §14.5：补一句验收怎么做（调试对走 App 内更新，正式对用 `adb install -r`），理由见本计划「已定」第 1 条。

```bash
git add docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md
git commit -m "docs(spec): 安卓 P3 按做出来的改规格"
```

---

### Task 8: 生成发版密钥（控制方做，不派实施者）

规格 §13.3。第一次需要真密钥的地方是 Task 9 的正式包对（B 组），所以放在这里。Task 1–7 都不需要它。

**Files:** 不改仓库。生成 `~/.rapp/android-release.jks` 和 `~/.rapp/android-release.properties`。

- [ ] **Step 1: 先确认还没有密钥**

Run: `ls -la ~/.rapp/android-release.jks ~/.rapp/android-release.properties 2>&1 | /usr/bin/grep -c 'No such file'`
Expected: `2`。不是 2 就不生成，告诉用户已经有了，问要不要用现有的；`android-keygen.sh` 本来也拒绝覆盖。

- [ ] **Step 2: 用 AskUserQuestion 告诉用户（第 1/1 件，中文）**

问题：「要生成安卓发版密钥了。这把密钥丢了，之后的版本就装不上去，所有用户只能卸载重装、数据全丢。生成后请把 `~/.rapp/android-release.jks` 和 `~/.rapp/android-release.properties` 两个文件另存一份到这台 Mac 以外的地方（比如密码管理器、加密的移动硬盘）。口令只在 properties 文件里，我不会打印它。现在生成吗？」

选项：
- 「现在生成，我会另存」
- 「先不生成」：Task 9 只做 A 组，B 组记成 BLOCKED，待办里写一行

- [ ] **Step 3: 生成**

Run: `bash scripts/android-keygen.sh`
Expected: 输出只有两个路径、一行 `SHA256: …` 和那句另存提醒。

再核对：`stat -f '%Lp %N' ~/.rapp ~/.rapp/android-release.jks ~/.rapp/android-release.properties`，依次是 `700`、`600`、`600`。

- [ ] **Step 4: 把结果告诉用户**

告诉用户这三样：两个路径、证书指纹、「请现在另存」。不打印口令，不 `cat` properties 文件。指纹写进待办「安卓平板」，用来以后核对另存的那份是不是同一把。

---

### Task 9: 模拟器验收（34、36）

规格 §14.5。

**Files:**
- Modify: `tasks/todo.md`（「安卓平板」一节）

**Interfaces:**
- Consumes：Task 1–8 的全部。
- Produces：验收记录；待办里一行「P3 验收过，未合」；不合并。

两组，34 和 36 各做一遍。这个验收不开会话，不用 relay、不用 Mac 会话，所以不需要占位会话。

- **A 组：调试包对。** 用 Task 6 第 4 步的 `p3-v1.apk`（0.0.1 / 9001）和服务器上的 0.0.2 / 9002，走 App 内更新的整条路。
- **B 组：正式包对。** 真密钥（Task 8），`scripts/build-android.sh release --build-name 0.0.1 --build-number 9001`，同样再打一个 0.0.2 / 9002，各自拷到 scratchpad，然后 `rm -rf dist`、`git checkout gui/pubspec.lock rust/Cargo.lock`。证明发版签名前后连得上、数据还在，以及正式包不认测试钩子。

证据（截图、命令输出）只放 scratchpad。点击坐标用 `"$adb" -s … shell uiautomator dump` 找。

数据还在的证据：
- 设备 id 的哈希：`"$adb" -s … exec-out run-as com.rapphub.rapp cat files/rapp/local/service.json | jq -r .id | shasum`，B 组在 `adb root` 后直接读 `/data/user/0/com.rapphub.rapp/files/rapp/local/service.json`；
- 一个标记文件 `files/rapp/p3-marker`（内容 `p3`）。

- [ ] **Step 1: 逐项走**

| # | 做法 | 过的标准 |
|---|---|---|
| 1 | A：卸载，`install p3-v1.apk`，起；记下 id 的哈希，写标记文件。侧边面板「全局设置」 | 有「版本与升级」，一行 `当前 0.0.1`，按钮「检查更新」；整页没有「自动」字样 |
| 2 | A：服务器上的 `latest.json` 换成不带安卓项的（`write_manifest` 只给前 7 个参数）；写钩子（Task 6 第 5 步），重开 | 启动时自己查了一次（服务器日志一条 `GET /latest.json`）；`当前 0.0.1 · 已是最新`；没有红点 |
| 3 | A：清单换成带安卓项、但 sha256 是 64 个 `0`；点「检查更新」→「更新」 | 先 `有新版本 0.0.2（…MB）`、红点亮，下载时 `正在下载 0.0.2 · N%`；完了 `校验不对` 加「重试」；`run-as … ls cache/update` 是空的；`logcat -d -s rapp:I` 里没有 `install: start`；`dumpsys window \| /usr/bin/grep mCurrentFocus` 还是 `com.rapphub.rapp`；`dumpsys package com.rapphub.rapp \| /usr/bin/grep versionCode` 还是 9001 |
| 4 | A：取消。服务器换成 scratchpad 里一个慢服务：Python 写的，每 64 KB 停 50 ms，同一端口。清单改回正确的哈希；「重试」→ 下载中点「取消」 | 回到 `有新版本 0.0.2（…MB）`；`cache/update` 是空的。验完换回普通的 `http.server` |
| 5 | A：「更新」，下完 | `需要允许 rApp 安装应用` 加「去设置」，下面一段小字是 `androidInstallNote` 原文 |
| 6 | A：「去设置」→ 系统页 `Install unknown apps`，打开 `Allow from this source` →`input keyevent BACK` | 自己接着装：系统框 `Do you want to update this app?`；这时 `run-as … cat files/rapp/local/android-update.json \| jq -c .installing` 是 `{"version":"0.0.2","from_code":9001}`；logcat 有 `install: start` |
| 7 | A：先点 `CANCEL` | 回到 `0.0.2 已下载` 加「安装」；`cache/update` 里有 `rapp-0.0.2.apk`；`installing` 没了；logcat 有 `install: status 3` |
| 8 | A：「安装」→ `UPDATE` | 2 s 后 `pidof com.rapphub.rapp` 是空的；回到桌面；versionCode 9002 |
| 9 | A：`am start` 打开 | `当前 0.0.2`；`android-update.json` 里没有 `installing`；`cache/update` 不在或者是空的；id 的哈希和第 1 项一样；标记文件在；没有红点 |
| 10 | B：卸载，`install` 正式包 0.0.1，起；`"$adb" -s … root`，记下 id 的哈希，写标记文件，`dumpsys package com.rapphub.rapp \| /usr/bin/grep firstInstallTime` | 起得来，「版本与升级」是 `当前 0.0.1`；`aapt2 dump permissions` 里有 `REQUEST_INSTALL_PACKAGES`；`apksigner verify --print-certs` 的 DN 是 `CN=rApp`，SHA-256 和 Task 8 记下的指纹一样 |
| 11 | B：「检查更新」（真地址） | `当前 0.0.1 · 已是最新`（现在的真 `latest.json` 没有安卓项）或 `检查失败`（模拟器连不上 GitHub），记下是哪种，两种都算过 |
| 12 | B：钩子文件用 root 写进 `/data/user/0/com.rapphub.rapp/files/rapp-update-test`，`chown` 成这个 App 的 uid（`stat -c %u` 读 `files`），`restorecon`；服务器起着；重开，点「检查更新」 | 本机服务器日志里一条请求都没有 |
| 13 | B：`"$adb" -s … install -r` 正式包 0.0.2，起 | `Success`；versionCode 9002；`firstInstallTime` 和第 10 项一样；id 的哈希一样；标记文件在；`当前 0.0.2` |
| 14 | B：`"$adb" -s … install -r p3-v1.apk`（调试签名） | 失败，`INSTALL_FAILED_UPDATE_INCOMPATIBLE`（签名不同，规格 §13.3）。然后 `"$adb" -s … unroot`，卸载 |

第 6 项如果系统框没有自己出来（`resumed()` 没接上），记下来、点「安装」继续，这一项算不过，回报。第 8 项装完后 App 如果自己起来了，照实记下，不算不过（P0 里两台都没有自己起来）。

- [ ] **Step 2: 门禁、待办，不合并**

1. 查三个前置在不在 main：
   - `git -C /Users/bruce/git/rapp merge-base --is-ancestor cab34ce3 main && echo p1a-in-main || echo p1a-not-in-main`
   - `git -C /Users/bruce/git/rapp merge-base --is-ancestor f8b76a1f main && echo p1b-in-main || echo p1b-not-in-main`
   - `git -C /Users/bruce/git/rapp merge-base --is-ancestor feat/android-p2 main && echo p2-in-main || echo p2-not-in-main`
2. 跑 Global Constraints 里的整套 Mac 门禁，再跑三套脚本测试。
3. `tasks/todo.md`「安卓平板」：
   - 加一行「P3 验收过，未合（等 P1a、P1b、P2 进 main）。feat/android-p3 @ <`git rev-parse --short HEAD`>。模拟器 34、36 验收结果：…」，第 8、11 项写实际看到的。
   - 加一行发版密钥的指纹（Task 8）；没生成就写「发版密钥没生成，B 组 BLOCKED」。
   - 整支审查小事里划掉「NDK 路径报错文字、模板里的 TODO；正式签名留到 P3」（Task 3 做了）。
   - 「会话回调改走 Dart 端口推迟到 P3」那一条不划，改成：「会话回调改走 Dart 端口：P3 不做，以后单独做。只在调试热重启时会中止，正式使用碰不到；要改的是 `rust/android-ffi` 和 `session_ffi.dart`，不在 P3 的文件里；更新时进程本来就被杀掉，碰不到它。规格 §6.2 不变，到时只在 `android-ffi` 里做，不动 `hub-ffi`」。
   - 加一行：「合并后第一个发版：发版 session 要先有 `~/.rapp/android-release.*`；README 和网站会多出安卓，第一次发出 APK 时看一眼下载页那一行」。
   - 提交 `docs(todo): 安卓 P3 模拟器验收`，`git add tasks/todo.md`。
4. 不合并，不论第 1 步结果如何。三个都在 main 里时也不在本计划里合：告诉控制方可以合了，由它决定。

任何一项不过：停下，回报是哪一项、证据在 scratchpad 的哪里。

---

### Task 10: 实机清单写进待办

**Files:**
- Modify: `tasks/todo.md`（「未经实机验证」）

**Interfaces:**
- Consumes：Task 9 验收过的包。
- Produces：待办里的清单。

- [ ] **Step 1: 改「未经实机验证」**

- 第 10 条：「先重新打开「安装外部来源应用」（P1 包里没有，等 P3）」改成「P3 包里有：在「全局设置 › 版本与升级」里点「更新」，第一次会带你去「安装外部来源应用」」。
- 新加（编号接在后面，注明「P3」）：
  - 23（P3）：正式包第一次从网页装：平板自带浏览器下载 `rapp-<版本>-android-arm64.apk`，给浏览器开「允许安装未知应用」，装上能起。README 里那一段字和实际看到的对得上。
  - 24（P3）：从上一个正式包更新到新的正式包（发版后才有两个真版本）。荣耀的三层确认之后版本变新，数据还在；装完是回到桌面，还是 App 自己起来。
  - 25（P3）：没设锁屏密码的机器上更新是什么样。
  - 26（P3）：国内网络下「检查更新」和下载的速度，失败时是「检查失败」还是「下载失败」。
- 实体平板能连上时也不装包（用户没空）；只写「下一次装包带上 P3」。

- [ ] **Step 2: 提交**

```bash
git add tasks/todo.md
git commit -m "docs(todo): 安卓 P3 实机清单"
```

## 已定

1. **验收怎么既用正式签名、又测得了 App 内更新。** 清单地址的覆盖只在调试包里起作用：Kotlin 挡 `FLAG_DEBUGGABLE`，Dart 再挡 `kReleaseMode`。正式包没法覆盖，所以验收拆两组：
   - App 内更新的整条路（查、下、验、权限、系统框、被杀、下次启动判成败、哈希不对不调安装）在调试包对上走。代码和正式包是同一份。
   - 「从上一个发版包更新到新包，数据还在」用两个真密钥签的正式包，`adb install -r` 证明。签名连得上、`firstInstallTime` 不变、数据不动，走的是和 `PackageInstaller` 同一个系统升级路径。正式包的启动，以及它不认测试钩子，也在这一组看。
   - 不另做测试 flavor，也不用 `--dart-define`：前者让正式包多一套要维护的构建，后者违反规格 §13.4「不传 `--dart-define`」。
   - 两组都只用 `--build-name` / `--build-number` 在构建时覆盖版本号，pubspec 不动；`package-macos.sh` 会拒收这种包。
2. **`caps.onlineUpdate` 在安卓上保持 `false`。** 规格 §6.5 的注释说 P3 再开；但这个能力位的定义是「service 的版本与升级（`UpdateSection`）」，两处用法读的都是 `ServiceMonitor`。打开它在安卓上什么也不会多出来，反而误导人。安卓的更新器由 `main_android.dart` 传进 `MainWindow`。Task 7 改规格。
3. **状态多两个。** 规格表里有「有新版本」和「下好了，还没有安装权限」两行，但 `UpdateInfo` 的状态名里没有，做成 `available`、`needsPermission`。表里没写的三行补上：「正在安装 y」（按钮留「安装」，系统框被划掉时还能再点）、「检查失败」（加「重试」）、「当前 x · 已是最新」（查过以后）。
4. **成败靠 `versionCode` 判。** 清单里没有 `versionCode`，所以落盘的是 `from_code`（装之前的号），下次启动比 `>`。没装成也清状态、删包：下次检查照样会提示有新版本，不留着几十 MB。
5. **`package-macos.sh` 会先清空 `dist/`。** 它先把 APK 拷到一边，再核对文件名、`versionName`、`versionCode` 都和 pubspec 一致。这样测试包、版本对不上的包都上不了 release。
6. **网站的主下载按钮只给桌面系统。** `detectOS` 对安卓仍是 `null`，安卓只在下面那一排出现。在安卓平板上打开页面时，主按钮显示「选择下载版本」，下面有「安卓」那一行。
7. **会话回调改走 Dart 端口：P3 不做。** 理由：
   - 它不在 §14.5 的范围里；
   - 要改的是 `rust/android-ffi` 和 `session_ffi.dart`，不在 P3 的文件里；
   - 只影响调试热重启；
   - 更新时进程本来就被系统杀掉；
   - 在第一个公开 APK 的计划里改 FFI，只添风险。
   Task 9 把待办那一条改成「P3 不做，以后单独做」。
8. **密钥。** Task 3 用 scratchpad 里一把一次性密钥测签名；真密钥只在 Task 8 由控制方生成，先告诉用户要另存。生成用仓库里的 `scripts/android-keygen.sh`，两处共用：口令随机，只进 properties 文件，600 权限，不进参数、不打印。
9. **README 里的「允许安装未知应用」。** 第一次装是给浏览器或文件管理器开，第一次更新是给 rApp 开，两处都写。
10. **`isNewerVersion`。** 安卓复用 macOS 的版本比较：只改名，不改逻辑，`update.dart` 的测试原样过。

## Self-review（写完后自查，已就地改过）

- **规格覆盖：**
  - §13.1：APK 资源、`write_manifest`、`package-macos.sh` 的参数 → Task 1；网站一行 → Task 2；没有安卓项时显示「已是最新」→ Task 5 的测试、Task 9 第 2、11 项。versionName 和 versionCode 来自 pubspec → Task 1 的 `apk_badging_check`。
  - §13.2：表里每个状态 → Task 5 的 `androidUpdateView` 测试和 Task 6；第 1 步（20 小时、手动）、第 2 步（点了才下、进度、取消）、第 3 步（大小和哈希）、第 4 步（落盘、下次启动判、接收器、`abandon`、后台线程）、第 5 步（权限、回来接着装）、第 6 步（不看会话）、第 7 步（小字）→ Task 4、5、6、9。
  - §13.3 → Task 3、8；§13.4 → Task 3；§13.5 → Task 7。
  - §14.5 的两条验收 → Task 9 第 3 项（哈希不对）、第 9、13 项（数据还在）。
  - §14.6 第 7、10 条 → Task 10。
  - §6.4 的三个方法和权限 → Task 4。§6.5 → 「已定」第 2 条、Task 7。
- **待办「安卓平板」里属于本计划文件的事：** NDK 报错文字、模板 TODO、正式签名 → Task 3。会话回调改走 Dart 端口 → 不做，理由见「已定」第 7 条，Task 9 改那一条待办。「被捕获的 panic 不记日志」是 Rust 会话库的事，不在本计划。
- **`Platform.isAndroid`：** 没有新加。安卓的更新器只由 `main_android.dart` 传进来。
- **macOS 不变：**
  - `write_manifest` 不带安卓参数时输出不变，有测试；
  - `package-macos.sh` 不带参数时不变；
  - `update.dart` 只改名；
  - `MainWindow` 不传 `androidUpdate` 时不变，iOS 那条测试原样过；
  - `rust/update` 只加测试。
- **类型一致：** 下面这些名字在各任务里写法一致：
  - Task 1：`apk_asset_check`、`apk_badging_check`、`APK_STASH`；
  - Task 3：`RAPP_ANDROID_KEY_PROPS`、`android-keygen.sh`、`test-build-android.sh`；
  - Task 4：`installApk`、`canInstall`、`openInstallSettings`、`versionCode`、`updateTestUrl`、`installResults`、`InstallResult`、`InstallOutcome`、logcat 的 `install: start`；
  - Task 5：`AndroidUpdate`、`AndroidUpdateStatus`、`AndroidUpdateState`、`AndroidUpdateFailure`、`AndroidUpdateAction`、`androidUpdateView`、`androidInstallNote`、`androidManifestUrl`、`parseAndroidManifest`、`isNewerVersion`、`debugSetStatus`；
  - Task 6：`AndroidUpdateSection`、`MainWindow.androidUpdate`、`mainMobile(update:)`。
- **秘密：**
  - 口令只在 properties 文件里：keytool 走 `:env`，测试只做比较；
  - 计划里不写任何口令、relay、密钥或序列号；
  - 验收不开会话；
  - 不往实体平板装包。
- **比例：** 代码块只是接口、测试和命令，再加两段规格定死、实施者自己定不了的小片段（Gradle 读密钥、`APK_STASH`）。函数体留给实施者，计划只写死规格定的值：20 小时、10 s、30 s、64 KiB、文案、文件名、动作名。
