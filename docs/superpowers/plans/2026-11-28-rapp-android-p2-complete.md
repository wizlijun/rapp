# 安卓平板 P2：补齐 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** P1 的调试包补上 P2 的七样（规格 §14.4）：图片剪贴板两个方向都通；传文件能选、能收，收到的进系统「下载/rApp/」，那一行能「打开」「分享」，「显示位置」打开系统「下载」列表；日志能分享出去；A 的解锁口令用 Keystore 存住、重开 App 还在；端口共享在前台能用、后台被拒；语音按五条规矩判断能不能用，能用时分段连续识别，3 s 没回调就记下「不能用」；系统缺内存时丢掉不在台上的会话画面。在模拟器 34、36 上验收，分支不合并。

**Architecture:** 都照 iPad 的表现、用现有的共用代码。会话包先改走和 hub 一样的 Dart 端口（P1 留下的小事，传文件前要做）。Kotlin 壳加三块：`Files.kt`（分享、打开、下载列表、发布到下载、选文件、图片剪贴板，`FileProvider` 给地址）、`UnlockHost.kt`（`rapp/unlock`，Keystore AES-GCM）、`SpeechHost.kt`（`rapp/speech`，方法、事件和 iOS 同名，多一个 `available`）。Dart 侧只动通道（`AndroidChannel`、`AndroidSessionHost`）、能力位和几处写死的 iOS 判断；共用的传文件只加一个「落地后」钩子 `SessionHost.landed`。

**Tech Stack:** Kotlin（Flutter 的 Android 模板，`android.speech`、`MediaStore`、`AndroidKeyStore`、`androidx.core` 的 `FileProvider`——Flutter 自己已经带进来，不算新依赖，Task 2 第 1 步核对）、Rust（`rust/android-ffi`、`rust/hub-ffi`）、Flutter/Dart（`dart:ffi`、`ReceivePort`、`MethodChannel` 测试替身）。

**Spec:** `docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md`（§6.4、§6.6、§8.5、§8.6、§9.3、§10、§11、§14.4、§14.6 第 5、13 条、附录 A）；`docs/superpowers/specs/2026-11-27-rapp-android-p0-findings.md` §6；前置计划 `docs/superpowers/plans/2026-11-27-rapp-android-p1b-android-app.md`。

**前置条件：** `feat/android-p2` 从 `feat/android-p1`（`f8b76a1f`）开，P1 在那里做完、验收过。P1a（`cab34ce3`）和 P1b 都还没进 main。P2 可以做完、验收，但两者都进 main 之前不合并（Task 11）。

## Global Constraints

- 分支 `feat/android-p2`，worktree `/Users/bruce/git/rapp/.worktrees/android-p2`（已建好）。所有命令都在这个 worktree 里跑；不碰 `/Users/bruce/git/rapp`（主 checkout）和别的 worktree（只读的 `git -C /Users/bruce/git/rapp merge-base` 除外，Task 11）。
- 每个 shell 先带这三行（工具里每次调用的 shell 是新的，每条命令前都要有）：
  ```bash
  export ANDROID_HOME=$HOME/Library/Android/sdk
  export PATH=$HOME/.cargo/bin:$PATH
  adb=$ANDROID_HOME/platform-tools/adb
  ```
  adb 一律是 `"$adb"`，不用 PATH 上 Homebrew 的那个。`flutter` 写全路径 `~/development/flutter/bin/flutter`。
- No Google dependency (U3). minSdk 34. System recognizer only (U6). No new Gradle dependency unless the plan justifies it.
  - 本计划不加 Gradle 依赖。`FileProvider` 来自 `androidx.core`，它已经在 Flutter embedding 的依赖里（Task 2 第 1 步用命令核对；不在就停下报告，不自己加）。Kotlin 没有单元测试框架（加 JUnit 就是新依赖）：Kotlin 的逻辑写成小的纯函数，由 Dart 通道测试和模拟器验收证明。
- Feature-session limits: no version bumps (pubspec, Cargo.toml, Cargo.lock), no tag, no push, no release, no `website/releases.json`, no CLAUDE.md edits. Don't change the macOS side of rApp beyond shared code the spec requires.
  - 本计划动到的共用代码只有：`platform_caps.dart`、`mobile_channel.dart`、`ios_channel.dart`（加接口方法，行为不变）、`main_window.dart` / `data_section.dart` 的「打开文件夹」改收 `mobileChannel`、`session_host.dart` / `linux_session_host.dart` / `linux_transfer.dart` / `worker_session_port.dart` 的 `landed` 钩子（Linux 恒等）、`resources_tab.dart` 的两个按钮（只在 `caps.fileActions`）、`main_state.dart` 的两个动作和内存警告的一行日志、`unlock.dart` / `main_state.dart` 的「钥匙串」字样、`voice_input.dart` / `voice_button.dart` / `composer_panel.dart` 的 iOS 判断、`log_model.dart`、`rust/hub-ffi` 的 C 对象类型、`rust/hub/tests/quiet.rs`。
- Secrets: relay address and key only through pipes and jq, never in args, output, commits, screenshots or the repo. The real tablet's serial only in a shell variable, never printed. Emulators are always addressed with `-s emulator-NNNN`.
- Use `/usr/bin/grep` (plain `grep` is ugrep here). Flutter: `~/development/flutter/bin/flutter`. Run `git checkout gui/pubspec.lock` after flutter commands. Mac gate exactly as in the P1b plan:
  ```bash
  swift build -c release && swift test
  cd rust && cargo test --workspace --no-fail-fast
  cd rust && cargo clippy --workspace --all-targets -- -D warnings
  cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test
  git checkout gui/pubspec.lock
  cd rust && cargo build --release -p rapp-hub-ffi --target aarch64-apple-ios-sim
  ```
  最后一条本计划必跑（Task 1 动了 `rust/hub-ffi`）。已知的本机失败：`linux_detach_test` 两条、`service_client_test` 的「ServiceMonitor share…」。
- Acceptance against this Mac: single-app sessions only. Keep a holder session (Calculator) on the other AVD so the Mac doesn't auto-lock (it locks 10 s after the last session ends). If the Mac is locked → BLOCKED; never type a password.
- Implementers never ask the user. They report, and the controller rules (the user's standing 「全部做完，中途不用问我」).
- Real-device-only checks go into todo 「未经实机验证」. The user has no time for acceptance now.
- The final acceptance task is emulator-only (34 AOSP without Google, 36 google_apis). It ends with the branch unmerged: merging waits for P1a and P1b to be in main.
- Gradle 每条命令单独带 `JAVA_HOME`：
  ```bash
  JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home ~/development/flutter/bin/flutter build apk --debug --target-platform android-arm64
  ```
  打包一律用 `scripts/build-android.sh debug`（它先建 `.so`、核对导出、再打 APK）。`.so` 单独建：`cd rust && ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358 cargo ndk -t arm64-v8a -P 34 build --release -p rapp-android-ffi`，产物在 `gui/android/app/src/main/jniLibs/arm64-v8a/`（不进 git）。
- 模拟器：AVD `rapp-p0-34`、`rapp-p0-36`。用 Bash 工具的 `run_in_background` 起：`"$ANDROID_HOME/emulator/emulator" -avd rapp-p0-34 -no-snapshot -no-boot-anim`；等开完机：`"$adb" -s emulator-5554 wait-for-device shell 'while [ "$(getprop sys.boot_completed)" != 1 ]; do sleep 1; done'`；装、起：`"$adb" -s emulator-5554 install -r gui/build/app/outputs/flutter-apk/app-debug.apk; "$adb" -s emulator-5554 shell am start -n com.rapphub.rapp/.MainActivity`。两台同开时第二台是 `emulator-5556`，先 `"$adb" devices` 只看 `emulator-` 开头的行确认。
- 每个 Kotlin 任务的「跑一遍」：`scripts/build-android.sh debug` 过，装到 36 上，`"$adb" -s emulator-NNNN logcat -d -s flutter:I rapp:I` 里看任务写的那几行。
- 探查代码只用 `git show cfd7997e:<path>` 看。语音的探查 Kotlin 在 `git show cfd7997e:gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt` 约 104–251 行（`rapp/p0speech`），只当参考，不搬通道名、不搬日志。
- 安卓上 `stderr` 到不了 logcat：Dart 的日志用 `debugPrint`，Kotlin 用 `android.util.Log`（tag `rapp`）。
- 表现以 iPad 为准、做法沿用 Linux（规格 §15.2 第 17 条）。`gui/lib/` 里唯一的 `Platform.isAndroid` 仍是 `main.dart` 那一行（附录 A）；本计划不新加。安卓独有的东西由 `main_android.dart` 传参数、或由能力位决定。
- 搜代码用 `/usr/bin/grep`。不读不搜 `docs/archives/`。

## Review Focus

1. **按下语音后、3 s 到之前松手；或者 `onReadyForSpeech` 恰好在 3 s 那一刻来**：`start` 只回一次；松手的那次回 `cancelled`，不写「不能用」；3 s 判了失败之后再来的回调不起作用。→ Task 10 的 `'release while starting cancels and never shows the no-response hint'`、`'a late ok after noresponse is ignored'`，和 Task 11 第 13 项的 `release-early`。
2. **发布到「下载」失败**（MediaStore 拒了、存储满、文件被别的 App 占着名字）：文件留在落脚处，那一行照样有「打开」「分享」，不丢文件、不报「收失败」。→ Task 5 的 `'landed that throws keeps the local path'`、`'android landed falls back to the local path on a platform error'`。
3. **会话在帧还在路上时被关掉**（结束会话、热重启、App 被杀）：会话恰好结束一次，Rust 线程不再往已关的端口里塞东西，不崩、不漏。→ Task 1 的 `a_closed_port_ends_the_session`、`packets_to_a_port_arrive_as_bytes_and_end_with_null_once`、`'kill whose close throws reports nothing'`。
4. **剪贴板里是 App 读不了的东西**（别的 App 给的不能解码的图片、一个文件地址、读的时候抛错）：粘贴时退回文字，没有文字就什么都不发，不崩。→ Task 3 的 `'a clipboardRead error falls back to text'`、`'an image the platform cannot read falls back to text'`。
5. **Keystore 读不出口令**（密文坏了、密钥没了）：和 iPad 读不了钥匙串一样提示「无法读取系统密钥库；可以手动输入密码」，手动输入后能再记住。→ Task 7 的 `'android words say 系统密钥库'`，和 Task 11 第 9 项的「把密文改坏再开」。

---

### Task 1: 会话包改走 Dart 端口

P1 留下的小事（todo「安卓平板」整支审查）：会话回调还是 `NativeCallable.listener`，热重启后 Rust 线程回调进已经没了的 isolate 会中止进程。改成和 hub 一样往 Dart 端口 `post`；`kill()` 补 `catchError`；顺手补两条 Rust 测试和 `AssertUnwindSafe` 的说明。

**Files:**
- Modify: `rust/hub-ffi/src/lib.rs`（C 对象加 typed data；公开 `post_bytes`、`post_null`）
- Modify: `rust/android-ffi/src/lib.rs`（`Out`、`rapp_session_open_port`）
- Modify: `gui/lib/embed/session_ffi.dart`（`_LibSessionNative` 改用 `ReceivePort`；`kill()`）
- Modify: `scripts/build-android.sh`（导出数 10 → 11：5 hub + 6 session）
- Test: `rust/hub-ffi/src/lib.rs` 的 tests、`rust/android-ffi/src/lib.rs` 的 tests、`gui/test/embed/session_ffi_test.dart`

**Interfaces:**
- Consumes: P1 的 `Gate`、`GateWriter`、`SESSIONS`、`rapp_session_open`（保留，Rust 测试用）
- Produces:
  ```rust
  // rapp_hub_ffi
  impl CObjectKind { pub const TYPED_DATA: Self = Self(7); }
  pub const TYPED_DATA_UINT8: i32 = 2;
  #[repr(C)] #[derive(Clone, Copy)]
  pub struct TypedData { pub kind: i32, pub length: isize, pub values: *const u8 }
  // CObjectValue 加字段 pub as_typed_data: TypedData（大小仍由 _size: [u64; 5] 定）
  /// 拷一份字节发过去；端口关了返回 false。
  pub fn post_bytes(post: PostCObject, port: i64, bytes: &[u8]) -> bool;
  pub fn post_null(post: PostCObject, port: i64) -> bool;

  // rapp_android
  #[no_mangle]
  pub extern "C" fn rapp_session_open_port(start: *const c_char, post: Option<PostCObject>, port: i64) -> u64;
  ```
  Dart 侧 `SessionNative` 接口不变（`open(start, sink)`、`release(sink)`）；`release` 现在关的是那次 `open` 建的 `ReceivePort`。端口上的消息：`Uint8List` = 一个包（首字节是 kind，0 事件、1 帧），`null` = 结束（kind 2），其他忽略。

- [ ] **Step 1: 写失败的测试**

`rust/hub-ffi`（扩 `fake_post`，让它也记 typed data 的字节）：
```rust
#[test]
fn post_bytes_sends_uint8_typed_data_and_says_false_on_a_closed_port() {
    open_port(41);
    assert!(post_bytes(fake_post, 41, &[1, 2, 3]));
    assert_eq!(posted_bytes(41), vec![vec![1, 2, 3]]);
    close_port(41);
    assert!(!post_bytes(fake_post, 41, &[4]));
}
```
`rust/android-ffi`（同样的假 `post`，记 `(port, kind, bytes)`）：
```rust
#[test]
fn packets_to_a_port_arrive_as_bytes_and_end_with_null_once() {
    // 和 session_over_loopback_ends_with_kind_2_exactly_once 同一条回环会话，换成 rapp_session_open_port
    // 断言：收到的每条 bytes 首字节是 0 或 1；ack 之前最多一帧在路上；最后恰好一条 NULL，之后再没有消息
}
#[test]
fn a_closed_port_ends_the_session() {
    // 开一个会话，关掉它的端口（假 post 对它返回 false），让对方再发一帧：
    // 会话线程退出，SESSIONS 里没有这个 id，rapp_session_send 返回 -1
}
#[test]
fn idle_close_ends_once() { /* 开了什么都不发就 close：结束恰好一次 */ }
#[test]
fn close_after_ack_ends_once() { /* 收一帧、ack、close：结束恰好一次，不再有帧 */ }
#[test]
fn open_port_without_post_answers_0() { /* post = None → 0 */ }
```
`gui/test/embed/session_ffi_test.dart`：
```dart
test('kill whose close throws reports nothing', () {
  fakeAsync((async) {
    final native = FakeNative()..closeError = StateError('gone');
    final link = FfiSessionLink(native)..send('{"start":1}');
    link.kill();
    async.elapse(const Duration(seconds: 4));
    expect(link.exitCode, completion(-1));
  }); // 没有未处理的异步错误
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd rust && cargo test -p rapp-hub-ffi -p rapp-android-ffi` 和 `cd gui && ~/development/flutter/bin/flutter test test/embed/session_ffi_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（`post_bytes`、`rapp_session_open_port` 没有；`kill` 的错误没人接）

- [ ] **Step 3: 实现**

- hub-ffi：`post_bytes` 建 `DartCObject { kind: TYPED_DATA, value: as_typed_data { kind: TYPED_DATA_UINT8, length, values } }` 交给 `post`（Dart 会拷，返回后 Rust 自己的字节照常释放）；`post_null` 发 `NULL`。hub 自己的 `Out::end` 改调 `post_null`。
- android-ffi：`enum Out { Call(Sink), Port(PostCObject, i64) }` 放进 `GateWriter`。一个包：`Call` 照旧交指针；`Port` 调 `post_bytes(&body)`，返回 false 时 `write` 返回 `BrokenPipe`（`Gate::pass` 的闭包改成返回 `io::Result<()>`）。会话线程结束时 `Call` 照旧 `sink(id, 2, null, 0)`，`Port` 调 `post_null`。每个 `catch_unwind(AssertUnwindSafe(..))` 上写一行为什么可以（todo 里那条）。
- Dart：`open` 建一个 `ReceivePort`，`listen`：`Uint8List m` → `sink(m[0], m)`；`null` → `sink(2, null)`；把它记在 `_ports[sink]`；调 `rapp_session_open_port(s, NativeApi.postCObject.cast(), port.sendPort.nativePort)`。`release` 关端口。`rapp_session_free` 不再查（端口消息是 Dart 自己的内存）。`kill()` 里 `unawaited(_native.close(_id).catchError((_) {}))`。
- `scripts/build-android.sh`：导出核对改成 11 个（5 hub、6 session），报错文字跟着改。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的两条，加 `cd rust && cargo clippy -p rapp-hub-ffi -p rapp-android-ffi --all-targets -- -D warnings` 和 `cd rust && cargo build --release -p rapp-hub-ffi --target aarch64-apple-ios-sim`；`scripts/build-android.sh debug`，装到 36，进一个单应用会话拖几下。
Expected: 全 PASS；脚本打印 `exports: 11 rapp_* (5 hub, 6 session)`；画面照常。

- [ ] **Step 5: Commit**

```bash
git add rust/hub-ffi/src/lib.rs rust/android-ffi/src/lib.rs gui/lib/embed/session_ffi.dart gui/test/embed/session_ffi_test.dart scripts/build-android.sh
git commit -m "fix(android): 会话包改走 Dart 端口，kill 不再漏错误"
```

### Task 2: 分享、打开、下载列表；日志能分享出去

`FileProvider` 给地址；`share` 给文件或文件夹（文件夹先打成 zip），`openFile` 用系统里能开它的 App 打开，`showDownloads` 打开系统「下载」。日志导出用 iPad 现成的那条路：日志页「打开文件夹」在 iOS 上就是分享整个日志文件夹（`main_window.dart:47`），安卓同样走 `share`。

**Files:**
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt`
- Create: `gui/android/app/src/main/res/xml/file_paths.xml`
- Modify: `gui/android/app/src/main/AndroidManifest.xml`（`<provider>`；`<queries>` 加 `ACTION_VIEW` 和 `ACTION_SEND` 的 `*/*`）
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`（`handle` 转给 `Files`；启动时清 `cacheDir/share`、`cacheDir/picked` 下 24 小时前的东西）
- Modify: `gui/lib/mobile_channel.dart`、`gui/lib/ios_channel.dart`、`gui/lib/android_channel.dart`
- Modify: `gui/lib/platform_caps.dart`、`gui/lib/ui/main_window.dart:46-50`、`gui/lib/pages/data_section.dart:53-57,190`
- Test: `gui/test/android_channel_test.dart`、`gui/test/platform_caps_test.dart`、`gui/test/data_section_test.dart`

**Interfaces:**
- Consumes: P1 的 `AndroidHost`、`MobileChannel`、全局 `mobileChannel`
- Produces:
  ```dart
  // MobileChannel 加两个（IosChannel 的 share 已有；openFile 在 iOS 上就是 share，没有调用方）
  Future<void> share(String path);    // 文件或文件夹
  Future<void> openFile(String path); // 没有能打开的 App：PlatformException(code: 'no_app')
  // AndroidChannel 另有
  Future<void> showDownloads();
  // PlatformCaps 加两位
  final bool fileActions;     // 收到的文件那一行有「打开」「分享」：只有 android 为 true
  final bool sharesDataRoot;  // 「打开数据目录」：默认 true，android 为 false
  // android 的能力：hubInProcess, systemOpen: true, secretStore: memory（Task 7 改）, systemLinks, opensFolders: true, fileActions: true, sharesDataRoot: false
  ```
  Kotlin：`object Files { fun uriFor(ctx: Context, path: String): Uri }`——`filesDir`、`cacheDir` 下的走 `FileProvider`（authority `com.rapphub.rapp.files`），`Download/rApp/` 下的查 MediaStore 拿 content 地址；别处的抛 `IllegalArgumentException`（回 `bad_path`）。

- [ ] **Step 1: 核对 `androidx.core` 已在依赖里**

Run: `cd gui/android && JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home ./gradlew -q :app:dependencies --configuration debugCompileClasspath | /usr/bin/grep -m1 'androidx.core:core:'`
Expected: 打印一行（Flutter embedding 带进来的）。没有：停下报告，不加依赖。

- [ ] **Step 2: 写失败的测试**

```dart
// android_channel_test.dart
test('share, openFile and showDownloads go over the channel', () async {
  await ch.share('/data/f/rapp/logs');
  await ch.openFile('/storage/emulated/0/Download/rApp/a.txt');
  await ch.showDownloads();
  expect(calls.map((c) => [c.$1, c.$2]), [
    ['share', {'path': '/data/f/rapp/logs'}],
    ['openFile', {'path': '/storage/emulated/0/Download/rApp/a.txt'}],
    ['showDownloads', null],
  ]);
});
// platform_caps_test.dart：'android caps' 改成上面那组；
// 'links open through the system on iOS and Android only; folders open everywhere but Android'
//   改名 'folders open everywhere; only android hides the data root and has file actions'
// data_section_test.dart
testWidgets('the data root button hides where sharesDataRoot is false', (t) async {
  caps = PlatformCaps.forOs('android');
  // pump DataSection → find.text('打开数据目录') findsNothing；caps = forOs('ios') → findsOneWidget
});
```

- [ ] **Step 3: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/android_channel_test.dart test/platform_caps_test.dart test/data_section_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL

- [ ] **Step 4: 实现**

- Dart：`main_window._openFolder` 和 `data_section.openFolderDefault` 里的 `iosChannel.share` 换成 `mobileChannel.share`（iOS 上 `mobileChannel` 就是 `iosChannel`，行为不变）。`data_section.dart:190` 的条件加 `&& caps.sharesDataRoot`。
- Kotlin `Files`：`share {path}`——文件夹先打成 `cacheDir/share/<文件夹名>.zip`（覆盖同名），`ACTION_SEND`、`EXTRA_STREAM`、`FLAG_GRANT_READ_URI_PERMISSION`，包一层 `Intent.createChooser`；MIME 按扩展名（`MimeTypeMap`），取不到 `application/octet-stream`。`openFile {path}`——`ACTION_VIEW` + 同样的授权，`resolveActivity` 为空回 `no_app`。`showDownloads`——`DownloadManager.ACTION_VIEW_DOWNLOADS`。打包、拷贝在一个单线程 `Executor` 上做，`result` 回主线程。
- 清单：`<provider android:name="androidx.core.content.FileProvider" android:authorities="com.rapphub.rapp.files" android:exported="false" android:grantUriPermissions="true">`，`file_paths.xml` 只放 `<files-path name="transfers" path="rapp/files/transfers/"/>`、`<files-path name="logs" path="rapp/logs/"/>`、`<cache-path name="cache" path="."/>`（不放整个数据根：身份密钥不给出去）。
- 现在日志页、App 配置、访问记录的「打开文件夹」在安卓上出现，按下是分享（iPad 一样）。

- [ ] **Step 5: 跑，看它通过，再在 36 上点一下**

Run: Step 3 的命令加 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug`，装到 36，日志页点「打开文件夹」。
Expected: PASS；36 上弹出系统分享面板，里面是 `logs.zip`。

- [ ] **Step 6: Commit**

```bash
git add gui/android gui/lib/mobile_channel.dart gui/lib/ios_channel.dart gui/lib/android_channel.dart gui/lib/platform_caps.dart gui/lib/ui/main_window.dart gui/lib/pages/data_section.dart gui/test/android_channel_test.dart gui/test/platform_caps_test.dart gui/test/data_section_test.dart
git commit -m "feat(android): 分享、打开文件、系统下载列表；日志能分享出去"
```

### Task 3: 图片剪贴板

§8.5：图片两个方向都通；只在用户粘贴时读。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt`（`clipboardRead`、`clipboardWrite`）
- Modify: `gui/lib/android_channel.dart`、`gui/lib/embed/android_session_host.dart`、`gui/lib/main_android.dart`
- Test: `gui/test/embed/android_session_host_test.dart`、`gui/test/android_channel_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `Files.uriFor`、`FileProvider`
- Produces:
  ```dart
  // AndroidChannel
  Future<SessionCopy?> clipboardRead();               // 只有图片：SessionCopy('image', bytes:, uti: 'public.png')；没有图片 → null
  Future<bool> clipboardWrite(Uint8List png);         // 写成剪贴板上的一张图片
  // AndroidSessionHost
  AndroidSessionHost(String root, AndroidChannel channel);
  ```
  通道格式：`clipboardRead` 回 `{kind: 'image', uti: 'public.png', bytes: Uint8List}` 或 `null`（Dart 用 `SessionCopy.fromMap`）；`clipboardWrite {bytes}` 回 `bool`。

- [ ] **Step 1: 写失败的测试**

`android_session_host_test.dart`：原来那条改名 `'AndroidSessionHost keeps text on the Flutter clipboard'`，去掉「图片写入是 false」和 `chooseFiles` 为空两条断言（Task 4 接手）；另加：
```dart
test('an image goes to the channel and comes back from it', () async {
  // 假通道：clipboardWrite 记下 bytes 回 true；clipboardRead 回 {kind:'image', uti:'public.png', bytes: 那份}
  expect(await h.writeClipboard(SessionCopy('image', bytes: png, uti: 'public.png')), isTrue);
  final c = await h.readClipboard();
  expect([c?.kind, c?.uti, c?.bytes], ['image', 'public.png', png]);
  expect(board, 'hi', reason: 'the text board was not touched');
});
test('a clipboardRead error falls back to text', () async {
  // clipboardRead 抛 PlatformException → readClipboard 回 Flutter 剪贴板上的文字
});
test('an image the platform cannot read falls back to text', () async {
  // clipboardRead 回 null（解不开的图、文件地址）→ 文字；也没有文字 → null
});
test('files never go to the clipboard', () async {
  expect(await h.writeClipboard(const SessionCopy('files', files: ['/r/a'], uti: 'public.file-url')), isFalse);
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/android_session_host_test.dart test/android_channel_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（构造参数不对、没有 `clipboardRead`）

- [ ] **Step 3: 实现**

- Dart：`readClipboard` 先问 `channel.clipboardRead()`（出错当 null），有图就用，没有就走原来的文字；`writeClipboard`：`text` 照旧，`image` → `clipboardWrite(bytes)`，其他回 false。`main_android.dart` 传 `AndroidSessionHost(root, channel)`。
- Kotlin `clipboardRead`：主剪贴板第一项有 `uri` 且 `clipDescription` 有 `image/*` → 读流、`BitmapFactory` 解开、压成 PNG 回字节；解不开、没有图、读时抛错 → `null`（不报错）。`clipboardWrite {bytes}`：写到 `cacheDir/clip/<毫秒时间>.png`（只留最近 3 个），`ClipData.newUri(contentResolver, "rApp", uri)` 设为主剪贴板，回 true；失败回 false。在 Task 2 的 `Executor` 上做。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令加 `flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt gui/lib/android_channel.dart gui/lib/embed/android_session_host.dart gui/lib/main_android.dart gui/test/embed/android_session_host_test.dart gui/test/android_channel_test.dart
git commit -m "feat(android): 图片剪贴板两个方向都通"
```

### Task 4: 选文件发给 A

§8.6：输入块的附件按钮 → `pickFiles`（`ACTION_OPEN_DOCUMENT`，可多选，拷到缓存目录）。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt`（`pickFiles`）
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt`（`onActivityResult` 转给 `host`）
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`
- Modify: `gui/lib/android_channel.dart`、`gui/lib/embed/android_session_host.dart`
- Test: `gui/test/embed/android_session_host_test.dart`、`gui/test/android_channel_test.dart`

**Interfaces:**
- Consumes: Task 3 的 `AndroidSessionHost(root, channel)`
- Produces:
  ```dart
  Future<List<String>> pickFiles(); // AndroidChannel；取消 → []
  ```
  Kotlin：`AndroidHost.onActivityResult(requestCode: Int, resultCode: Int, data: Intent?)`，请求码 `PICK_FILES = 7101`；同时只有一个选文件在等（第二个回 `busy`）。

- [ ] **Step 1: 写失败的测试**

```dart
test('chooseFiles gives what the picker copied', () async {
  // 假通道 pickFiles → ['/c/picked/1/a.txt', '/c/picked/1/b.png']
  expect(await h.chooseFiles(), ['/c/picked/1/a.txt', '/c/picked/1/b.png']);
});
test('chooseFiles is empty when the picker fails or is busy', () async {
  // pickFiles 抛 PlatformException(code: 'busy') → []
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/android_session_host_test.dart test/android_channel_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL

- [ ] **Step 3: 实现**

- Kotlin：`pickFiles` 用 `activity.startActivityForResult(Intent(ACTION_OPEN_DOCUMENT).addCategory(CATEGORY_OPENABLE).setType("*/*").putExtra(EXTRA_ALLOW_MULTIPLE, true), PICK_FILES)`；没有 Activity 回 `no_activity`。回来后在 `Executor` 上把每个 `uri` 拷到 `cacheDir/picked/<毫秒时间>/<显示名>`（显示名取 `OpenableColumns.DISPLAY_NAME`，去掉 `/`；同一批重名照 Linux 规则加 ` (n)`），回路径列表；取消回 `[]`。`MainActivity.onActivityResult` 先 `super`，再交给 `host`。
- Dart：`chooseFiles` 调 `pickFiles`，出错回 `[]`。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令加 `flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/android gui/lib/android_channel.dart gui/lib/embed/android_session_host.dart gui/test/embed/android_session_host_test.dart gui/test/android_channel_test.dart
git commit -m "feat(android): 输入块的附件按钮能选文件发给 A"
```

### Task 5: 收文件进「下载/rApp/」，那一行能打开、分享、显示位置

§6.6、§8.6：收完从落脚处 `filesDir/rapp/files/transfers/` 经 MediaStore 放进「下载/rApp/」，落脚处那份删掉；「显示位置」在安卓上打开系统「下载」列表。重名交给 MediaStore（它起的名字就是 `名字 (1).扩展名`，和 Linux 的 `unusedTransferPath` 一个样子），回来的路径按它实际起的名字。

**Files:**
- Modify: `gui/lib/embed/session_host.dart`（加 `landed`）、`gui/lib/embed/linux_session_host.dart`、`gui/test/embed/fake_session_link.dart`（`FakeHost`）
- Modify: `gui/lib/embed/linux_transfer.dart:239-323`（`toDisk` 那支落地后调钩子）、`gui/lib/embed/worker_session_port.dart:819`
- Modify: `gui/lib/embed/android_session_host.dart`、`gui/lib/android_channel.dart`、`Files.kt`（`publishDownload`）
- Modify: `gui/lib/ui/resources_tab.dart:312-323`、`gui/lib/ui/main_state.dart`（`reveal` 旁边）
- Test: `gui/test/embed/linux_transfer_test.dart`、`gui/test/embed/android_session_host_test.dart`、`gui/test/ui/resources_tab_test.dart`、`gui/test/ui/main_state_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `MobileChannel.share` / `openFile`、`AndroidChannel.showDownloads`、`caps.fileActions`
- Produces:
  ```dart
  // SessionHost
  /// A file has landed at [path] in downloads(): where it lives now. Linux: [path] itself.
  Future<String> landed(String path);
  // LinuxTransfers
  LinuxTransfers(port, token, {required downloads, required progress, retryDelays, Future<String> Function(String path)? landed});
  // AndroidChannel
  Future<String> publishDownload(String path); // 回发布后的路径 /storage/emulated/0/Download/rApp/<名字>
  // MainState
  Future<void> openTransfer(TransferRow t);
  Future<void> shareTransfer(TransferRow t);
  ```
  按钮 key：`open-${seq}`、`share-${seq}`，文字「打开」「分享」，和「显示位置」同一行、同样的条件（`done && x.down && x.path != null`），只在 `caps.fileActions`。提示：文件没了 →「文件不在了：<名字>」（和 `reveal` 一样）；`no_app` →「没有能打开它的应用」。

- [ ] **Step 1: 写失败的测试**

```dart
// linux_transfer_test.dart
test('a file that landed is reported where landed puts it', () async {
  // landed: (p) async => '/pub/${basename(p)}'；收一个文件 → download 回 '/pub/a.txt'，progress 的 done 带同一个路径
});
test('landed that throws keeps the local path', () async {
  // landed 抛 → 回落脚处的路径，done 照常，没有 failed
});
// android_session_host_test.dart
test('android landed publishes and gives the new path', () async {
  // publishDownload → '/storage/emulated/0/Download/rApp/a (1).txt'；landed('/r/files/transfers/a.txt') 回它
});
test('android landed falls back to the local path on a platform error', () async { /* PlatformException → 原路径 */ });
test('reveal opens the downloads list for a file that is there', () async {
  // 临时文件在 → reveal 回 true，通道收到 showDownloads；不在 → false，没有调用
});
// resources_tab_test.dart
testWidgets('a received file has 打开 and 分享 where caps has file actions', (t) async {
  caps = PlatformCaps.forOs('android');
  // done 的 down 行 → find.byKey(Key('open-1')), Key('share-1'), Key('reveal-1') 各一个；caps = forOs('macos') → 前两个 findsNothing
});
// main_state_test.dart
test('openTransfer says when no app opens it and when the file is gone', () async {
  // 假 mobileChannel.openFile 抛 PlatformException(code: 'no_app') → hint '没有能打开它的应用'
  // 路径不存在 → hint '文件不在了：a.txt'，openFile 没被调
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/linux_transfer_test.dart test/embed/android_session_host_test.dart test/ui/resources_tab_test.dart test/ui/main_state_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL

- [ ] **Step 3: 实现**

- `LinuxTransfers.download` 的 `toDisk` 那支：改名到位之后 `return landed == null ? p : await landed(p).catchError((_) => p)`（`:316`、`:319` 两处都走这一句）。`worker_session_port.dart:819` 传 `landed: host.landed`。`LinuxSessionHost.landed` 和 `FakeHost.landed` 原样返回。
- `AndroidSessionHost.landed`：`publishDownload(path)`，出错回原路径。`reveal(path)`：文件在就 `showDownloads()` 回 true，否则 false。
- Kotlin `publishDownload {path}`：`MediaStore.Downloads.EXTERNAL_CONTENT_URI` 插一行（`DISPLAY_NAME` = 文件名，`RELATIVE_PATH` = `Download/rApp/`，`MIME_TYPE` 按扩展名，`IS_PENDING` = 1），拷内容，`IS_PENDING` = 0，读回这一行的 `DISPLAY_NAME`，删落脚处那份，回 `Environment.getExternalStoragePublicDirectory(DIRECTORY_DOWNLOADS)/rApp/<名字>`。中途失败：删掉插的那行，报 `publish_failed`，落脚处那份不动。`Files.uriFor` 认这个目录（Task 2）。
- `MainState.openTransfer` / `shareTransfer`：路径不在 → 和 `reveal` 一样的提示；否则 `mobileChannel.openFile` / `share`，`no_app` → 提示。
- 收到的文件是自己用 MediaStore 建的，Dart 能直接用路径读（`File(path).exists()`、粘回 A、钉住时拷贝都照常）。Task 11 第 4 项核对这一点；不行就回报，不绕。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令加 `flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/lib gui/test gui/android
git commit -m "feat(android): 收到的文件进「下载/rApp/」，能打开、分享、显示位置"
```

### Task 6: 日志页在后台被拒的三件小事

todo「安卓平板」里的三条：`quiet.rs` 断言完整文字；日志第一页在后台被拒后要点 ⟳；`_first(quiet)` 没测。

**Files:**
- Modify: `rust/hub/tests/quiet.rs:127`
- Modify: `gui/lib/ui/log_model.dart`（`_first` 的 catch）
- Test: `gui/test/ui/log_screen_test.dart`

**Interfaces:**
- Consumes: `LogModel(fetch:, poll:)`、`HubException`、`rust/hub/src/pause.rs:33` 的 `offline: in the background`
- Produces: 无新接口

- [ ] **Step 1: 写失败的测试**

`quiet.rs:127` 改成 `assert!(error.starts_with("offline: in the background"), "{answer}");`（Rust 这条现在就过，它是钉住文字，不是红灯）。

```dart
test('a first page refused in the background is fetched by the next poll', () {
  fakeAsync((async) {
    // fetch 第一次抛 HubException('offline: in the background')，之后回一页两行
    // m.open(null) → error 为 null，halted 为 false；elapse(5 s) → 两行都在，error 仍为 null
  });
});
test('a quiet first page refused in the background keeps the rows and shows no error', () {
  fakeAsync((async) {
    // 先回一页（有行、没有 newer 光标），再抛 offline: in the background
    // elapse(5 s) → 行还在，error 为 null；再 elapse(5 s)、fetch 回新页 → 新行到了
  });
});
test('a quiet first page that fails for another reason halts and shows it', () {
  // 抛 HubException('boom') → error 是 'boom'，之后不再轮询（直到 ⟳）
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/log_screen_test.dart; git checkout gui/pubspec.lock`
Expected: 第一条 FAIL（现在显示错误并停轮询），后两条 PASS（补测）

- [ ] **Step 3: 实现**

`_first` 的 catch：`!quiet && _away(e)` 时照原样清空行和光标，但不设 `_error`、不设 `_halted`，于是下一次 `poll` 看到 `_newer == null` 就静静地再要第一页。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令；`cd rust && cargo test -p rapp-hub --test quiet`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/hub/tests/quiet.rs gui/lib/ui/log_model.dart gui/test/ui/log_screen_test.dart
git commit -m "fix(log): 后台被拒的第一页回前台后自己补上"
```

### Task 7: A 的解锁口令存进 Keystore

§6.4、§9.3：`rapp/unlock` 方法、参数、错误码和 iOS 同名同样（`gui/macos/Runner/UnlockPlugin.swift`）；口令用 Keystore 里的 AES-GCM 密钥加密，密文放 `filesDir`。界面上的「钥匙串」在安卓上说「系统密钥库」。

**Files:**
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/UnlockHost.kt`
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`（建 `UnlockHost`）
- Modify: `gui/lib/platform_caps.dart`（`SecretStore.keystore`；android 用它）
- Modify: `gui/lib/ui/unlock.dart:43,139,167`、`gui/lib/ui/main_state.dart:4526,4577`
- Test: `gui/test/ui/unlock_test.dart`、`gui/test/platform_caps_test.dart`

**Interfaces:**
- Consumes: `UnlockStore`、`caps`
- Produces:
  ```dart
  enum SecretStore { none, memory, keychain, keystore }
  /// 界面上叫它什么：keystore → '系统密钥库'，其余 → '钥匙串'。
  String get secretStoreName; // platform_caps.dart
  ```
  Kotlin `UnlockHost(app, messenger)`，通道 `rapp/unlock`：
  - `read {device}` → `{password, auto}` 或 `null`；`save {device, password, auto}`；`forget {device}`。
  - 参数不对：`bad_args`（「设备标识无效」/「密码参数无效」，和 Swift 一样；密码 UTF-8 超过 1024 字节也算）。存取出错：`keystore`（「无法访问系统密钥库」）。
  - 密钥：`AndroidKeyStore` 别名 `rapp-unlock`，AES 256，`GCM`、`NoPadding`，不要求用户验证。
  - 文件：`filesDir/rapp-unlock/<device 的 SHA-256 十六进制>.bin` = 12 字节 IV ‖ 密文（含 tag）；明文是 `{"password":…,"auto":…}` 的 UTF-8。写先写 `.tmp` 再改名。
  - 都在后台线程做，`result` 回主线程。

- [ ] **Step 1: 写失败的测试**

```dart
// platform_caps_test.dart：'android caps' 里 secretStore 是 SecretStore.keystore
// unlock_test.dart
test('android reads and saves over rapp/unlock, not memory', () async {
  caps = PlatformCaps.forOs('android');
  final s = UnlockStore(channel: fake);
  expect([s.supported, s.memory], [true, false]);
  await s.save('d1', 'pw', auto: true);
  expect(fakeCalls.last, ['save', {'device': 'd1', 'password': 'pw', 'auto': true}]);
});
testWidgets('android words say 系统密钥库', (t) async {
  caps = PlatformCaps.forOs('android');
  // read 抛 PlatformException(code: 'keystore') → 界面上是 '无法读取系统密钥库；可以手动输入密码'
  // 「记住密码」那一项的文字是 '记住密码'（不是「本次运行期间」）
});
testWidgets('ios words still say 钥匙串', (t) async { /* 同样的错误 → '无法读取钥匙串；可以手动输入密码' */ });
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/unlock_test.dart test/platform_caps_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL

- [ ] **Step 3: 实现**

五处字样改成 `'…$secretStoreName…'`（`unlock.dart:43` 的 FormatException、`:139`、`:167`，`main_state.dart:4526`、`:4577` 两句）。Kotlin 照上面的接口写。

- [ ] **Step 4: 跑，看它通过，再在 36 上存一次**

Run: Step 2 的命令加 `flutter analyze`；`scripts/build-android.sh debug`，装到 36；`"$adb" -s emulator-NNNN shell run-as com.rapphub.rapp ls files/rapp-unlock` 在 Task 11 第 9 项看。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/android gui/lib/platform_caps.dart gui/lib/ui/unlock.dart gui/lib/ui/main_state.dart gui/test/ui/unlock_test.dart gui/test/platform_caps_test.dart
git commit -m "feat(android): A 的解锁口令存进系统密钥库"
```

### Task 8: 内存警告

§9.3、§6.3：收到 `memoryWarning` 丢掉不在台上的会话的画面，表现同 iPad。Dart 这边已经全有（`background.dart` 收到事件调 `state.memoryWarning()`，`WorkerSessionPort.dropTextures` 在 P1a 写好）；只差 Kotlin 发事件。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`（`onTrimMemory`、`onLowMemory`；`AndroidHost.memoryWarning()`）
- Modify: `gui/lib/ui/main_state.dart`（`memoryWarning` 记一行日志）
- Test: `gui/test/ui/main_state_test.dart`（`:2943` 附近那条）

**Interfaces:**
- Consumes: `AndroidHost` 的 `channel`
- Produces: Kotlin `fun memoryWarns(level: Int): Boolean`——`level == TRIM_MEMORY_RUNNING_CRITICAL (15)` 或 `level >= TRIM_MEMORY_BACKGROUND (40)` 为 true；`UI_HIDDEN (20)`、`RUNNING_MODERATE (5)`、`RUNNING_LOW (10)` 为 false。`onLowMemory` 总是发。事件经 `channel.invokeMethod("memoryWarning", null)`，在主线程。

- [ ] **Step 1: 写失败的测试**

`main_state_test.dart` 现有的内存警告测试里加：`expect(logs, contains('memory warning: 1 off-stage session let go of its picture'))`（丢了几个就写几；0 个也记一行 `memory warning: 0 …`）。

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/main_state_test.dart --plain-name memoryWarning; git checkout gui/pubspec.lock`
Expected: FAIL（没有这行日志）

- [ ] **Step 3: 实现**

`MainState.memoryWarning` 数一下丢了几个，`_log('memory warning: $n off-stage session${n == 1 ? '' : 's'} let go of ${n == 1 ? 'its picture' : 'their pictures'}')`。Kotlin 照接口写；`level` 的取法写在注释里：API 34 起系统只发 `UI_HIDDEN` 和 `BACKGROUND`，`RUNNING_CRITICAL` 留给 `am send-trim-memory` 和以后。

- [ ] **Step 4: 跑，看它通过，再在 36 上发一次**

Run: Step 2 的命令；装到 36 后 `"$adb" -s emulator-NNNN shell am send-trim-memory com.rapphub.rapp RUNNING_CRITICAL`，再 `… HIDDEN`；`"$adb" -s emulator-NNNN logcat -d -s flutter:I | /usr/bin/grep 'memory warning'`
Expected: PASS；logcat 里恰好一行（`HIDDEN` 那次没有）

- [ ] **Step 5: Commit**

```bash
git add gui/android gui/lib/ui/main_state.dart gui/test/ui/main_state_test.dart
git commit -m "feat(android): 系统缺内存时丢掉台下会话的画面"
```

### Task 9: 语音能不能用（启动时问一次）

§11 的五条规矩里，1–4 和第 5 条的「下次启动直接判不能用」在这里；第 5 条的 3 s 在 Task 10。`MainState.voice` 构造时定死（规格不改它）：`main_android.dart` 一开始就问，答案交给 `mainMobile`。

**Files:**
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/SpeechHost.kt`
- Modify: `gui/android/app/src/main/AndroidManifest.xml`（`RECORD_AUDIO`；`<queries>` 加 `<intent><action android:name="android.speech.RecognitionService"/></intent>`）
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`（建 `SpeechHost`）
- Modify: `gui/lib/embed/voice_input.dart`（`voiceAvailable`）、`gui/lib/main_mobile.dart`（`voice` 参数）、`gui/lib/main_android.dart`
- Test: `gui/test/embed/voice_input_test.dart`

**Interfaces:**
- Consumes: 现有 `VoiceInput({MethodChannel? channel, Duration finalWait, Duration maxLength})`
- Produces:
  ```dart
  /// rapp/speech 的 available：出错、没实现都算不能用。
  Future<bool> voiceAvailable([MethodChannel? channel]);
  // mainMobile 加
  Future<VoiceInput?>? voice, // Android：启动时问过的答案；null 时 MainState 照旧按平台默认
  ```
  `main_android.dart`：`final voice = voiceAvailable().then((ok) => ok ? VoiceInput(finalWait: const Duration(seconds: 2)) : null);` 在 `mainMobile` 之前开始，`mainMobile` 建 `MainState` 时 `await`。

  Kotlin `SpeechHost(app, messenger, host)`，通道 `rapp/speech`，`available` 回 `bool`，答一次：
  1. `filesDir/rapp-speech-dead` 在 → false（第 5 条记下的）。
  2. `queryIntentServices(Intent(RecognitionService.SERVICE_INTERFACE), 0)` 为空 → false（34 走这里，第 3 条）。
  3. `isOnDeviceRecognitionAvailable` 为真（并 try/catch `createOnDeviceSpeechRecognizer`）且 `checkRecognitionSupport` 的 `installedOnDeviceLanguages` 里有中文 → true，记下「用设备上的」（第 1 条）。
  4. 否则 `isRecognitionAvailable` 为真且 `checkRecognitionSupport` 的 `supportedOnDeviceLanguages`、`onlineLanguages`、`installedOnDeviceLanguages` 任一有中文 → true，记下「用默认的」（第 2 条）。
  5. `onError(ERROR_CANNOT_CHECK_SUPPORT = 14)` 或其他错 → 照下一条走，最后 false（第 4 条）。
  6. 每次 `checkRecognitionSupport` 10 s 超时，超时按不支持；回调和超时只认先到的一个。
  - 中文：`fun isChinese(tag: String)` = 小写后以 `cmn` 或 `zh` 开头。
  - intent：`ACTION_RECOGNIZE_SPEECH`，`EXTRA_LANGUAGE = "cmn-Hans-CN"`，`EXTRA_LANGUAGE_MODEL = LANGUAGE_MODEL_FREE_FORM`；查和识别用同一个（`fun speechIntent(): Intent`）。
  - 每步一行 `Log.i("rapp", "speech available: …")`，写判到第几条（Task 11 按这行验）。
  - 调试钩子（只在 `ApplicationInfo.FLAG_DEBUGGABLE` 时读）：`filesDir/rapp-speech-test` 的内容 `use-default` → 跳过 1–6 直接 true、用默认识别器；`silent` → 同样 true，但 Task 10 的 `start` 不真的开识别器。正式包里这个文件不起作用。

- [ ] **Step 1: 写失败的测试**

```dart
test('voiceAvailable is what the channel says', () async {
  // 假 'test/speech' 回 true → true；回 false → false
});
test('voiceAvailable is false on an error or no implementation', () async {
  // 抛 PlatformException → false；不设 handler（MissingPluginException）→ false
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/voice_input_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL

- [ ] **Step 3: 实现**

照接口写。`mainMobile` 里 `MainState(…, voice: voice == null ? null : await voice)`（`MainState` 的 `voice ?? 平台默认` 不改；安卓的平台默认本来就是 null）。

- [ ] **Step 4: 跑，看它通过，再在两台上看判词**

Run: Step 2 的命令加 `flutter analyze`；`scripts/build-android.sh debug`，34、36 各装一次、启动，`"$adb" -s emulator-NNNN logcat -d -s rapp:I | /usr/bin/grep 'speech available'`
Expected: PASS；34 判到第 3 条（没有识别服务）、36 判到第 4 条（14）；两台都没有语音按钮。和 P0 结果 §6 不符就停下报告。

- [ ] **Step 5: Commit**

```bash
git add gui/android gui/lib/embed/voice_input.dart gui/lib/main_mobile.dart gui/lib/main_android.dart gui/test/embed/voice_input_test.dart
git commit -m "feat(android): 启动时按五条规矩判断语音能不能用"
```

### Task 10: 语音识别：分段、权限、3 s 没回应

§11「识别中」和第 5 条。方法、事件和 iOS 的一样，Dart 侧 `VoiceInput` 已经会处理；加一个回复 `noresponse`，按钮那边把写死的 iOS 改成触屏平台。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/SpeechHost.kt`（`start`、`stop`、`cancel`）
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt`（`onRequestPermissionsResult` 转给 `host`）
- Modify: `gui/lib/embed/voice_input.dart`（`VoiceStart.noResponse`）
- Modify: `gui/lib/embed/voice_button.dart:61,276,292-297,332,554,576`、`gui/lib/embed/composer_panel.dart:892`
- Test: `gui/test/embed/voice_input_test.dart`、`gui/test/embed/voice_button_test.dart`、`gui/test/embed/composer_panel_test.dart`

**Interfaces:**
- Consumes: Task 9 的 `SpeechHost`、记下的识别器、`speechIntent()`
- Produces:
  ```dart
  enum VoiceStart { ok, asked, denied, unavailable, preparing, cancelled, noResponse } // 回复 'noresponse'
  const voiceNoResponse = '这台设备的语音识别没有回应，请用输入法上的语音键';
  ```
  `start {hotwords}` 的回复（只回一次）：
  - 没有麦克风权限、从没问过 → 用 Activity 问（请求码 `MIC = 7102`），记 `filesDir/rapp-mic-asked`，立刻回 `asked`。
  - 没有权限、问过了 → `denied`。
  - 有权限 → 开识别器，`onReadyForSpeech` 或 `onBeginningOfSpeech` 先到的那个回 `ok`；3 s 两个都没来 → 回 `noresponse`，写 `filesDir/rapp-speech-dead`，`destroy` 识别器；3 s 内 `cancel` → 回 `cancelled`，不写。
  事件（经 `channel.invokeMethod`，主线程）：`partial {text}`（整段累计文字）、`level {value}`（`onRmsChanged` 的 dB 按 `(rms + 2) / 12` 夹到 0..1）、`timing {first_partial_ms, final_ms}`（在 `final` 之前）、`final {text}`、`error {code}`。

- [ ] **Step 1: 写失败的测试**

```dart
// voice_input_test.dart
test('noresponse from start is VoiceStart.noResponse and leaves it idle', () async {
  // 假通道 start → 'noresponse'；expect(await v.start(), VoiceStart.noResponse); phase 是 idle
});
test('a late ok after noresponse is ignored', () async {
  // start 回 'noresponse' 之后来 partial {text: '晚了'} → text 仍为空，没有通知
});
// voice_button_test.dart（debugDefaultTargetPlatformOverride = TargetPlatform.android）
testWidgets('noresponse shows its hint with no settings button', (t) async {
  // 按住 → start 回 'noresponse' → find.text(voiceNoResponse) 一个；find.byKey(Key('voice-settings')) 没有
});
testWidgets('denied on android offers 去设置 through mobileChannel', (t) async {
  // start 回 'denied' → 点 Key('voice-settings') → 假 mobileChannel 收到 openSettings
});
testWidgets('release while starting cancels and never shows the no-response hint', (t) async {
  // start 挂着不回；松手 → 通道收到 cancel，start 回 'cancelled'；没有 voiceNoResponse
});
// composer_panel_test.dart
testWidgets('android with state.voice gets hold to talk on the stage', (t) async {
  // TargetPlatform.android + 给 MainState 一个 VoiceInput → 台上有按住说话的按钮（和 iOS 那条同一个 key）
});
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/voice_input_test.dart test/embed/voice_button_test.dart test/embed/composer_panel_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL

- [ ] **Step 3: 实现 Dart**

- `voice_input.dart`：`'noresponse' => VoiceStart.noResponse`。
- `voice_button.dart`：`_ios` 换成 `bool get _touch => touchPlatform(defaultTargetPlatform)`，用在 `:276`、`:332`（触感）、`:554`、`:576`（`去设置` → `mobileChannel.openSettings()`）；`:449` 的语言提示保持只在 iOS。`switch` 里 `VoiceStart.noResponse` → `_setHint(voiceNoResponse)`，没有 settings。`voiceHintDuration` 给它 4 s（和「不可用」那句一样长）。
- `composer_panel.dart:892`：`defaultTargetPlatform == TargetPlatform.iOS` → `touchPlatform(defaultTargetPlatform)`。

- [ ] **Step 4: 实现 Kotlin**

- 识别器：Task 9 记下「用设备上的」就 `createOnDeviceSpeechRecognizer`，否则 `createSpeechRecognizer`（默认的）。每次按住一个新对象，带代号；回调先比代号，旧的一概不理。
- intent：`speechIntent()` 加 `EXTRA_PARTIAL_RESULTS = true`、`EXTRA_BIASING_STRINGS = hotwords`（有就加）、`EXTRA_SEGMENTED_SESSION = EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS`、`EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS = 2000`（`Int`，不是 `Long`：36 的识别器拒 `Long`）。
- 分段：`onSegmentResults` 把这段接到累计文字后面，发 `partial`；`onPartialResults` 发「累计 + 这段的半句」；`onEndOfSegmentedSession` → 发 `timing`、`final`。识别器不支持分段（不回 `onSegmentResults`、直接 `onResults`；或者 `error 6/7` 而手还按着）：把这段接上，马上同一个识别器再 `startListening` 下一段；`stop` 之后的那个 `onResults` / 错误才发 `final`。
- `stop`：`stopListening`；`cancel`：`cancel` + `destroy`，不发 `final`。错误：手还按着时的 `12`、`13` 和其他码（6/7 的接续除外）→ `error {code: 'failed'}`；松手之后的 → `final`（有多少字给多少）。
- 调试钩子 `silent`：`start` 不调 `startListening`，于是 3 s 后回 `noresponse`（Task 11 用它验第 5 条）。
- 每次按住一行 `Log.i("rapp", "speech start: …")`、结束一行 `speech end: …`（只写回复和事件名，不写识别出的字）。

- [ ] **Step 5: 跑，看它通过**

Run: Step 2 的命令加 `flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add gui/android gui/lib/embed/voice_input.dart gui/lib/embed/voice_button.dart gui/lib/embed/composer_panel.dart gui/test/embed
git commit -m "feat(android): 按住说话：分段连续识别，3 秒没回应就记下不能用"
```

### Task 11: 模拟器验收（34、36）

**Files:**
- Modify: `tasks/todo.md`（「安卓平板」一节记结果、划掉本计划做掉的小事）

**Interfaces:**
- Consumes: Task 1–10 的全部
- Produces: 验收记录；待办里一行「P2 验收过，未合」；不合并

每台模拟器从卸载开始（`"$adb" -s emulator-NNNN uninstall com.rapphub.rapp`），`scripts/build-android.sh debug` 的同一个包。另一台 AVD 上开一个「计算器」单应用会话当占位，整个验收期间不关（Mac 在最后一个会话结束 10 s 后锁屏）；Mac 锁了就 BLOCKED，停下报告，不输密码。证据（截图、命令输出）只放 scratchpad；带 relay、密钥的东西不留。接入照 P1b Task 11 第 1–3 项（relay 和密钥的注入命令照抄在表下）。

- [ ] **Step 1: 逐项走（34 和 36 各一遍，第 13 项按表里写的分台）**

| # | 做法 | 过的标准 |
|---|---|---|
| 1 | 图片 A → B：Mac 上 `osascript -e 'set the clipboard to (read (POSIX file "<scratchpad>/p.png") as «class PNGf»)'`，在安卓会话里取 A 的剪贴板（和 Linux 版同一处） | `"$adb" -s … shell run-as com.rapphub.rapp ls cache/clip` 有一个新的 `.png` |
| 2 | 图片 B → A：Mac 上 `osascript -e 'set the clipboard to ""'`，安卓会话里粘贴（Ctrl+V 或输入块的粘贴） | Mac 上 `osascript -e 'clipboard info'` 里有 `«class PNGf»` |
| 3 | 选文件：`"$adb" -s … push <scratchpad>/a.txt /sdcard/Download/`；输入块附件 → 系统选择器里点它（坐标用 `"$adb" -s … shell uiautomator dump` 找）→ 发送 | 文件到了 Mac（看 Mac 收文件的位置），内容一样 |
| 4 | 收文件：Mac 上 Finder 复制 `<scratchpad>/b.txt`，安卓「资源」里取这一条 | 行显示完成；`"$adb" -s … shell ls /sdcard/Download/rApp/` 有 `b.txt`；`run-as … ls files/rapp/files/transfers` 里没有它；再收一次得到 `b (1).txt` |
| 5 | 那一行点「打开」 | 系统弹出能打开文本的 App（34 上没有就是「没有能打开它的应用」，记下是哪种） |
| 6 | 那一行点「分享」、点「显示位置」 | 分享面板出来；「显示位置」打开系统「下载」；把文件在「下载」里删掉后再点「显示位置」→「文件不在了：b.txt」 |
| 7 | 日志页「打开文件夹」 | 分享面板里是 `logs.zip`；`run-as … unzip -l cache/share/logs.zip` 里有今天的日志 |
| 8 | 「打开数据目录」 | 安卓上没有这个按钮 |
| 9 | 解锁口令：让 Mac 那边需要解锁的那一步出现时（单应用会话里能走到就走，走不到就只做下面的存取）勾「记住密码」存一次；`am force-stop` 再开 | `run-as … ls files/rapp-unlock` 有一个 `.bin`，里面没有明文（`run-as … cat` 过 `/usr/bin/grep -c` 口令前几个字为 0，命令里不写口令本身：用 scratchpad 里一个测试口令，不是用户的）；重开后记住的还在；把 `.bin` 截掉几个字节再开 →「无法读取系统密钥库；可以手动输入密码」 |
| 10 | 内存警告：开两个会话，一个在台上、一个断开冻结在台下；`am send-trim-memory com.rapphub.rapp RUNNING_CRITICAL`；再 `HIDDEN` | logcat 里 `memory warning: 1 …` 恰好一行；台上的画面还在；`HIDDEN` 那次没有 |
| 11 | 端口共享，前台：Mac 上 `python3 -m http.server 18765 --bind 127.0.0.1`（`run_in_background`），`rapp share 18765`，记下它说的分享号 N；安卓上 `"$adb" -s … shell "printf 'GET / HTTP/1.0\r\n\r\n' \| toybox nc 127.0.0.1 N"` | 回来 `HTTP/1.0 200` 开头 |
| 12 | 端口共享，后台：`input keyevent HOME`，等 2 s，同一条命令；再看 `/proc/net/tcp*` 里本 uid 的行 | 没有 HTTP 回应；本 uid 只有 `0A`（LISTEN）的行，没有 `01`（ESTABLISHED）的。验完 `rapp unshare 18765`，停掉 http.server |
| 13 | 语音：34 和 36 上看 Task 9 的判词，再看台上有没有按住说话的按钮 | 34：第 3 条、无按钮；36：第 4 条、无按钮 |
| 14 | 语音，只在 36：`run-as … sh -c 'echo use-default > files/rapp-speech-test'`，重开；按住说话 2 s（`input swipe x y x y 2000`）；`release-early`：再按住 1 s 松开 | 有按钮；logcat 里 `speech start: ok`（`onReadyForSpeech` 或 `onBeginningOfSpeech` 到了），之后 `level` 事件，结束时 `final` 或 `error failed`（模拟器上没有中文模型，12/13 也算过，记下是哪个）；`release-early` 那次回 `cancelled`，没有 `rapp-speech-dead` |
| 15 | 语音第 5 条，只在 36：把钩子改成 `silent`，重开；按住 4 s | 3 s 左右出现「这台设备的语音识别没有回应，请用输入法上的语音键」；`run-as … ls files/rapp-speech-dead` 在；删掉钩子文件、重开 → 判词「dead」、没有按钮。验完 `pm clear` 或卸载重装 |
| 16 | 麦克风权限，只在 36（接第 14 项，先 `pm revoke com.rapphub.rapp android.permission.RECORD_AUDIO`、删 `files/rapp-mic-asked`）：按一次 → 系统问；拒绝；再按 | 第一次系统弹框；第二次「需要麦克风和语音识别权限」带「去设置」，点了打开本 App 的系统设置页 |

relay 和密钥的注入（照抄 P1b，不加 `echo`、不加 `-x`）：

```bash
f=/data/user/0/com.rapphub.rapp/files/rapp/local/service.json
"$adb" -s emulator-NNNN shell am force-stop com.rapphub.rapp
{ "$adb" -s emulator-NNNN exec-out run-as com.rapphub.rapp cat "$f"; jq '{relay, key}' ~/rapp/local/service.json; } \
  | jq -s '.[0] * .[1]' \
  | "$adb" -s emulator-NNNN shell "run-as com.rapphub.rapp sh -c 'cat > $f'" >/dev/null 2>&1
"$adb" -s emulator-NNNN exec-out run-as com.rapphub.rapp cat "$f" | jq 'has("relay") and has("key")'
```

最后一条只打印 `true`/`false`，不打印值。

- [ ] **Step 2: 门禁、待办，不合并**

1. 查两个前置在不在 main：`git -C /Users/bruce/git/rapp merge-base --is-ancestor cab34ce3 main && echo p1a-in-main || echo p1a-not-in-main`；`git -C /Users/bruce/git/rapp merge-base --is-ancestor f8b76a1f main && echo p1b-in-main || echo p1b-not-in-main`。
2. 跑 Global Constraints 里的整套 Mac 门禁（含 iOS 模拟器那条）。
3. `tasks/todo.md`「安卓平板」：
   - 加一行「P2 验收过，未合（等 P1a、P1b 进 main）。feat/android-p2 @ <`git rev-parse --short HEAD`>。模拟器 34、36 验收结果：…」，第 5、13、14 项各写实际看到的。
   - 整支审查小事里划掉本计划做掉的：会话回调改走 Dart 端口、`kill()` 的 `catchError`、`quiet.rs` 完整文字、日志第一页在后台被拒要点 ⟳、`_first(quiet)` 没测、`AssertUnwindSafe` 说明、空闲关闭 / ack 后关闭的补测。
   - 加一行 Linux 回归：「`landed` 钩子进了共用的 `linux_transfer.dart`（Linux 上恒等），P1a 的 Linux 回归里收一个文件时顺便看路径对」。
   - 提交 `docs(todo): 安卓 P2 模拟器验收`。
4. 不合并，不论第 1 步结果（两个都 in-main 时也不在本计划里合：告诉控制方可以合了，由它决定）。

任何一项不过：停下，回报哪一项、证据在 scratchpad 哪里。

### Task 12: 实机清单写进待办（用户现在没空做）

**Files:**
- Modify: `tasks/todo.md`（「未经实机验证」）

**Interfaces:**
- Consumes: Task 11 验收过的调试包
- Produces: 待办里的清单

- [ ] **Step 1: 改「未经实机验证」**

- 第 13 条去掉「（P1 包里没有，等 P2）」，补「P2 包里有：看 logcat 的 `speech available` 判到第几条；有按钮就按住说话，3 s 没回应会提示并记下不能用（重装或清数据恢复）」。
- 新加（编号接在后面，注明「P2」）：
  - 规格 §14.6 第 5 条：语音按钮出不出现、识别准不准。
  - 图片剪贴板两个方向，以及在别的 App（相册、备忘录）里粘贴 rApp 写进去的图片。
  - 收文件进「下载/rApp/」后，在系统「文件」里看得到、能用别的 App 打开；「分享」到微信等。
  - 选文件从荣耀自己的文件管理器、云盘里选。
  - 解锁口令记住后重启平板还在。
  - 浏览器（平板自带的）打开 `localhost:2800N` 能看 A 共享的网页；切到后台再回来还能用。
- 平板能连上时不装包（用户没空）；只在待办里写「下一次装包带上 P2」。

- [ ] **Step 2: 提交**

```bash
git add tasks/todo.md
git commit -m "docs(todo): 安卓 P2 实机清单"
```

## 待用户定的（不在本计划里做，列着以免漏掉）

- 建议 1：§14.4 要「语音在两个镜像上分别是能用和按钮不出现」，但 P0 结果 §6 里两个镜像都判不能用（34 第 3 条、36 第 4 条）。本计划按判词验，「能用」那一支用调试钩子在 36 上走（Task 11 第 14、15 项），真的「能用」留到实机（Task 12）。规格 §14.4 的验收句要按这个改。
- 建议 2：日志导出沿用 iPad 的「打开文件夹」按钮（按下就是分享），没有另起一个叫「分享」的按钮（§6.6 写的是「分享」导出）。
- 建议 3：「打开数据目录」在安卓上不出现（数据根里有身份密钥，§12）；iPad 上照旧。

## Self-review（写完后自查，已就地改过）

- 规格覆盖：§8.5 → Task 3；§8.6 选 → Task 4，收 / 发布 / 打开 / 分享 / 显示位置 → Task 2、5；§6.6 日志「分享」→ Task 2；§6.4 `rapp/unlock`、§9.3 口令 → Task 7；§10 端口共享 → 代码已在 hub-ffi（`map_ports`），Task 11 第 11、12 项验前台能用、后台被拒；§11 第 1–4 条和第 5 条的落盘判定 → Task 9，识别中、权限、第 5 条的 3 s → Task 10；§9.3、§6.3 内存 → Task 8；§6.4 的 `<queries>`、`RECORD_AUDIO` → Task 9；§14.4 验收 → Task 11（语音那句见待定建议 1）；§14.6 第 5、13 条 → Task 12。`installApk`、`canInstall`、`REQUEST_INSTALL_PACKAGES` 是 P3，不在这里。
- todo「安卓平板」里属于本计划文件的小事：Task 1（端口、`catchError`、`AssertUnwindSafe`、两条补测）、Task 6（三条）。被捕获的 panic 不记日志要先定日志往哪写，不在本计划。
- `Platform.isAndroid`：没有新加。安卓的差别由 `main_android.dart`（`AndroidSessionHost(root, channel)`、`voice:`）和能力位（`fileActions`、`sharesDataRoot`、`SecretStore.keystore`、`systemOpen`、`opensFolders`）决定；语音按钮的 iOS 判断改成 `touchPlatform`。
- 类型一致：`post_bytes` / `post_null` / `rapp_session_open_port`（Task 1）；`MobileChannel.share` / `openFile`、`AndroidChannel.showDownloads`（Task 2）；`clipboardRead` / `clipboardWrite`、`AndroidSessionHost(root, channel)`（Task 3）；`pickFiles`（Task 4）；`SessionHost.landed`、`LinuxTransfers(landed:)`、`publishDownload`、`MainState.openTransfer` / `shareTransfer`（Task 5）；`SecretStore.keystore`、`secretStoreName`（Task 7）；`memoryWarns`（Task 8）；`voiceAvailable`、`mainMobile(voice:)`（Task 9）；`VoiceStart.noResponse`、`voiceNoResponse`（Task 10）。各任务里写法一致。
- 秘密：relay、密钥只走管道（Task 11 表下）；平板序号不出现（Task 12 不装包）；验口令用测试口令；计划里不写任何地址、密钥、序号。
- 比例：代码块是接口、测试断言和命令；Kotlin 和 Dart 的函数体留给实施者，只写死了规格定的值（语言前缀、静音 2000 的 `Int`、3 s、10 s、文件名、提示文字）。
