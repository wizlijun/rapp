# 安卓平板 P2：补齐 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** P1 的调试包补上 P2 的七样（规格 §14.4）：图片剪贴板两个方向都通；传文件能选、能收，收到的进系统「下载/rApp/」，那一行能「打开」「分享」，「显示位置」打开系统「下载」列表；日志能分享出去；A 的解锁口令用 Keystore 存住、重开 App 还在；端口共享在前台能用、后台被拒；语音按五条规矩判断能不能用，能用时分段连续识别，3 s 没回调就记下「不能用」；系统缺内存时丢掉不在台上的会话画面。在模拟器 34、36 上验收，分支不合并。

**Architecture:** 都照 iPad 的表现、用现有的共用代码。会话包保持 P1 的 `NativeCallable.listener` + `rapp_session_free`（规格 §6.2，hub 的代码不改）；只补 P1 留下的三件小事（Task 1）。改走 Dart 端口推迟到 P3（只在调试热重启时会中止，Task 11 写进待办）。Kotlin 壳加三块：`Files.kt`（分享、打开、下载列表、发布到下载、选文件、图片剪贴板，`FileProvider` 给地址）、`UnlockHost.kt`（`rapp/unlock`，Keystore AES-GCM）、`SpeechHost.kt`（`rapp/speech`，方法、事件和 iOS 同名，多一个 `available`）。Dart 侧只动通道（`AndroidChannel`、`AndroidSessionHost`）、能力位和几处写死的 iOS 判断；共用的传文件只加一个「落地后」钩子 `SessionHost.landed`。

**Tech Stack:** Kotlin（Flutter 的 Android 模板，`android.speech`、`MediaStore`、`AndroidKeyStore`、`androidx.core` 的 `FileProvider`——Flutter 自己已经带进来，不算新依赖，Task 2 第 1 步核对）、Rust（只动 `rust/android-ffi` 的注释和测试、`rust/hub/tests/quiet.rs`）、Flutter/Dart（`MethodChannel` 测试替身、`fake_async`）。

**Spec:** `docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md`（§6.4、§6.5、§6.6、§8.5、§8.6、§9.3、§10、§11、§14.4、§14.6 第 5、13 条、附录 A）；`docs/superpowers/specs/2026-11-27-rapp-android-p0-findings.md` §6；前置计划 `docs/superpowers/plans/2026-11-27-rapp-android-p1b-android-app.md`。做出来和规格字面不一样的五处，Task 10 最后一步改规格（§15.3）。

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
  - 本计划动到的共用代码只有：`platform_caps.dart`、`mobile_channel.dart`、`ios_channel.dart`（加接口方法，行为不变）、`main_mobile.dart`（iOS 也走它的入口：加一个可选的 `voice` 参数，iOS 不传）、`main_window.dart` / `data_section.dart` 的「打开文件夹」改收 `mobileChannel`、`session_host.dart` / `linux_session_host.dart` / `linux_transfer.dart` / `worker_session_port.dart` 的 `landed` 钩子（Linux 恒等），以及跟着改的 `test/embed/fake_session_link.dart`（`FakeHost`）和 `test/embed/linux_transfer_test.dart` 的三处构造、`resources_tab.dart` 的两个按钮（只在 `caps.fileActions`）、`main_state.dart` 的两个动作和内存警告的一行日志、`unlock.dart` / `main_state.dart` 的「钥匙串」字样、`voice_input.dart` / `voice_button.dart` / `composer_panel.dart` 的 iOS 判断、`log_model.dart`、`rust/hub/tests/quiet.rs`。`rust/hub-ffi` 不动。
- Secrets: relay address and key only through pipes and jq, never in args, output, commits, screenshots or the repo. The real tablet's serial only in a shell variable, never printed. Emulators are always addressed with `-s emulator-NNNN`.
- Use `/usr/bin/grep` (plain `grep` is ugrep here). Flutter: `~/development/flutter/bin/flutter`. Run `git checkout gui/pubspec.lock` after flutter commands. Mac gate exactly as in the P1b plan:
  ```bash
  swift build -c release && swift test
  cd rust && cargo test --workspace --no-fail-fast
  cd rust && cargo clippy --workspace --all-targets -- -D warnings
  cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test
  git checkout gui/pubspec.lock
  ```
  已知的本机失败：`linux_detach_test` 两条、`service_client_test` 的「ServiceMonitor share…」。
- Acceptance against this Mac: single-app sessions only. Keep a holder session (Calculator) on the other AVD so the Mac doesn't auto-lock (it locks 10 s after the last session ends). If the Mac is locked → BLOCKED; never type a password.
- Implementers never ask the user. They report, and the controller rules (the user's standing 「全部做完，中途不用问我」).
- Real-device-only checks go into todo 「未经实机验证」. The user has no time for acceptance now.
- The final acceptance task is emulator-only (34 AOSP without Google, 36 google_apis). It ends with the branch unmerged: merging waits for P1a and P1b to be in main.
- Gradle 每条命令单独带 `JAVA_HOME`：
  ```bash
  JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home ~/development/flutter/bin/flutter build apk --debug --target-platform android-arm64
  ```
  打包一律用 `scripts/build-android.sh debug`（它先建 `.so`、核对导出、再打 APK）。`.so` 单独建：`cd rust && ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358 cargo ndk -t arm64-v8a -P 34 build --release -p rapp-android-ffi`，产物在 `gui/android/app/src/main/jniLibs/arm64-v8a/`（不进 git）。导出数不变：脚本打印 `exports: 10 rapp_* (5 hub, 5 session)`。
- 模拟器：AVD `rapp-p0-34`、`rapp-p0-36`。用 Bash 工具的 `run_in_background` 起：`"$ANDROID_HOME/emulator/emulator" -avd rapp-p0-34 -no-snapshot -no-boot-anim`；等开完机：`"$adb" -s emulator-5554 wait-for-device shell 'while [ "$(getprop sys.boot_completed)" != 1 ]; do sleep 1; done'`；装、起：`"$adb" -s emulator-5554 install -r gui/build/app/outputs/flutter-apk/app-debug.apk; "$adb" -s emulator-5554 shell am start -n com.rapphub.rapp/.MainActivity`。两台同开时第二台是 `emulator-5556`，先 `"$adb" devices` 只看 `emulator-` 开头的行确认。
- 每个 Kotlin 任务的「跑一遍」：`scripts/build-android.sh debug` 过，装到 36 上，`"$adb" -s emulator-NNNN logcat -d -s flutter:I rapp:I` 里看任务写的那几行。
- 探查代码只用 `git show cfd7997e:<path>` 看。语音的探查 Kotlin 在 `git show cfd7997e:gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt` 约 104–251 行（`rapp/p0speech`），只当参考，不搬通道名、不搬日志。
- 安卓上 `stderr` 到不了 logcat：Dart 的日志用 `debugPrint`，Kotlin 用 `android.util.Log`（tag `rapp`）。
- 表现以 iPad 为准、做法沿用 Linux（规格 §15.2 第 17 条）。`gui/lib/` 里唯一的 `Platform.isAndroid` 仍是 `main.dart` 那一行（附录 A）；本计划不新加。安卓独有的东西由 `main_android.dart` 传参数、或由能力位决定。
- 测试里换全局的 `caps` / `mobileChannel`，照 `gui/test/term/term_stage_test.dart:63-83` 的写法：先存旧值，`addTearDown` 里还回去；`AndroidChannel` 用测试自己的 `MethodChannel('test/android')`，在 `TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger`（`testWidgets` 里是 `tester.binding.defaultBinaryMessenger`）上设假 handler。
- 各任务改同一个 Kotlin `when(method)` 和同一个 `AndroidChannel`：按顺序一个一个做，不并行派。
- 提交时 `git add` 只写任务 Files 里列的文件，不写目录（免得带上 `pubspec.lock`、生成的插件注册文件）。
- 搜代码用 `/usr/bin/grep`。不读不搜 `docs/archives/`。

## Review Focus

1. **按下语音后、3 s 到之前松手；或者 `onReadyForSpeech` 恰好在 3 s 那一刻来**：`start` 只回一次；松手的那次回 `cancelled`，不写「不能用」；3 s 判了失败之后再来的回调不起作用。→ Dart 一侧：Task 10 的 `'events after noresponse are ignored'`，和现有的 `'release while starting: no disc, no hint, no send; the start is stopped'`（`voice_button_test.dart`，逻辑不分平台）。Kotlin 一侧（3 s 判完之后迟到的回调、3 s 内的 `cancel`）没有自动测试（Kotlin 不加测试框架），由 Task 11 第 14 项的 `release-early` 和第 15 项在模拟器上验。
2. **发布到「下载」失败**（MediaStore 拒了、存储满、文件被别的 App 占着名字）：文件留在落脚处，那一行照样有「打开」「分享」，不丢文件、不报「收失败」。→ Task 5 的 `'landed that throws keeps the local path'`、`'android landed falls back to the local path on a platform error'`。
3. **会话在帧还在路上、或 ack 刚放出一个等着的事件时被关掉；`kill` 时 close 出错**：会话恰好结束一次（kind 2 一次、最后一个），close 的错误不变成未处理的异步错误。→ Task 1 的 `close_right_after_an_ack_that_released_a_waiting_event_ends_once`、`'kill whose close throws still ends with -1 and leaks no error'`，和现有的 `close_on_an_unacked_frame_still_ends_with_kind_2_once`。调试热重启时 Rust 线程回调进已经没了的 isolate：推迟到 P3（Task 11 写进待办），本计划不碰。
4. **剪贴板里是 App 读不了的东西**（别的 App 给的不能解码的图片、一个文件地址、读的时候抛错）：粘贴时退回文字，没有文字就什么都不发，不崩。→ Task 3 的 `'a clipboardRead error falls back to text'`、`'an image the platform cannot read falls back to text'`。
5. **Keystore 读不出口令**（密文坏了、密钥没了）：和 iPad 读不了钥匙串一样提示「无法读取系统密钥库；可以手动输入密码」，手动输入后能再记住。→ Task 7 的 `'android words say 系统密钥库'`，和 Task 11 第 9 项的「把密文改坏再开」。

---

### Task 1: 会话 FFI 小事：kill 接住错误、AssertUnwindSafe 说明、ack 后关闭补测

P1 整支审查留下的三件（todo「安卓平板」）：`kill()` 里 `native.close` 没有 `catchError`；`guard` 的 `AssertUnwindSafe` 没有说明；「ack 后关闭」没有补测。「空闲关闭」已经有了（`rust/android-ffi/src/lib.rs:688` 的 `close_on_an_idle_session_ends_promptly_with_kind_2`，它 ack 时没有东西在等），新测的是 ack 放出一个等在闸门后面的事件、紧接着关。会话包还是 P1 的 `NativeCallable.listener` + `rapp_session_free`（规格 §6.2），导出数不变（10 个）。

**Files:**
- Modify: `gui/lib/embed/session_ffi.dart`（`kill()`）
- Modify: `rust/android-ffi/src/lib.rs`（`guard` 和会话线程里两处 `catch_unwind(AssertUnwindSafe(..))` 的说明；tests 里加一条）
- Test: `gui/test/embed/session_ffi_test.dart`（`FakeNative` 就在这个文件里，加 `closeError`）、`rust/android-ffi/src/lib.rs` 的 tests

**Interfaces:**
- Consumes: P1 的 `FfiSessionLink`、`SessionNative`、`Gate`、`SESSIONS`、`lock()`（`lib.rs:50`，忽略 poison）；tests 里现成的 `serial()`、`fake_a()`、`open(port)`、`ready()`、`tiny_frame`、`p::packet`、`story(id)`、`got(id)`、`wait_end(id, limit)`
- Produces: 无新接口。`scripts/build-android.sh` 不改，仍打印 `exports: 10 rapp_* (5 hub, 5 session)`。

- [ ] **Step 1: 写失败的测试**

`gui/test/embed/session_ffi_test.dart`：`FakeNative` 加一个字段，`close` 先记下再按它抛：
```dart
  Object? closeError;

  @override
  Future<void> close(int id) async {
    closed.add(id);
    if (closeError != null) throw closeError!;
  }
```
加一条（和 `'kill that never sees kind 2 keeps the callable open'` 同样用 `fakeAsync`、`.then` 接结果，不在 fakeAsync 里放异步匹配器）：
```dart
  test('kill whose close throws still ends with -1 and leaks no error', () {
    fakeAsync((t) {
      native.closeError = StateError('gone');
      int? code;
      link.send('{"start":1}');
      link.exitCode.then((c) => code = c);
      link.kill();
      t.elapse(const Duration(seconds: 3));
      t.flushMicrotasks();
      expect(code, -1);
      expect(native.closed, [7]);
    });
  });
```
今天这条红：`close` 抛的错没人接，成了 fakeAsync 里未处理的异步错误，测试失败。

`rust/android-ffi/src/lib.rs` 的 tests，放在 `close_on_an_idle_session_ends_promptly_with_kind_2` 后面：
```rust
    /// ack 放出了等在闸门后面的事件，紧接着 close：结束恰好一次，事件在 kind 2 之前到，之后什么都没有。
    /// 和 close_on_an_idle_session_ends_promptly_with_kind_2 不同：那条 ack 时没有东西在等。
    #[test]
    fn close_right_after_an_ack_that_released_a_waiting_event_ends_once() {
        let _g = serial();
        let (port, a) = fake_a();
        let id = open(port);
        assert_ne!(id, 0);
        let mut a = a.recv_timeout(Duration::from_secs(10)).expect("connected");
        let mut z = flate2::Compress::new(flate2::Compression::fast(), true);
        a.write_all(&ready()).unwrap();
        a.write_all(&tiny_frame(&mut z, true, 1)).unwrap();
        a.write_all(&p::packet(33, vec![1])).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(story(id).len(), 2, "ready and the frame; the weak event waits on the gate");
        rapp_session_ack(id);
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 3 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = story(id);
        assert!(s.len() == 3 && s[2].0 == 0, "the ack let the waiting event through: {s:?}");
        let started = Instant::now();
        rapp_session_close(id);
        assert!(started.elapsed() < Duration::from_secs(1), "nothing waits on the gate any more");
        assert!(wait_end(id, Duration::from_millis(2500)), "kind 2 within 2.5 s of the close");
        std::thread::sleep(Duration::from_millis(300));
        let all = got(id);
        assert_eq!(all.iter().filter(|g| g.0 == 2).count(), 1);
        assert_eq!(all.last().unwrap().0, 2, "kind 2 is the last callback");
        assert_eq!(story(id).len(), 4, "ready, frame, event, kind 2: {:?}", story(id));
        drop(a);
    }
```
这条是补测，今天应当就过。不过就是真问题：停下报告，不改测试去迁就。

- [ ] **Step 2: 跑，看 Dart 那条失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/session_ffi_test.dart; git checkout gui/pubspec.lock` 和 `cd rust && cargo test -p rapp-android-ffi`
Expected: Dart 的新测 FAIL（未处理的 `StateError: gone`）；Rust 全 PASS（含新的那条）

- [ ] **Step 3: 实现**

- `session_ffi.dart` 的 `kill()`：`unawaited(_native.close(_id));` → `unawaited(_native.close(_id).catchError((Object _) {}));`。
- `lib.rs` 的 `guard`（`:301-304`）文档注释后面补几行，大意：「`AssertUnwindSafe` 在这里成立：panic 被接住之后，`f` 借过的东西只有 `SESSIONS` 和会话的 `Gate` 还会再用，两者都经 `lock()`，它不理 poison；它们的内容在任何能 panic 的地方都是完整的（每次改动是一次插入、删除或一个字段的写）。」会话线程里的两处（`serve` 外面那个、`lock(&SESSIONS).remove(&id)` 外面那个）各加一行：「panic 之后这个会话就结束了（随后 kind 2），没有人再读它半截的状态。」只加注释，不改代码。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的两条，加 `cd rust && cargo clippy -p rapp-android-ffi --all-targets -- -D warnings`；`scripts/build-android.sh debug`，装到 36，进一个单应用会话拖几下，再结束会话。
Expected: 全 PASS；脚本打印 `exports: 10 rapp_* (5 hub, 5 session)`；画面照常，结束会话不崩。

- [ ] **Step 5: Commit**

```bash
git add gui/lib/embed/session_ffi.dart gui/test/embed/session_ffi_test.dart rust/android-ffi/src/lib.rs
git commit -m "fix(android): kill 不再漏错误；AssertUnwindSafe 说明和 ack 后关闭补测"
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
  // MobileChannel 加两个（IosChannel 的 share 已有，补 @override；openFile 在 iOS 上就是 share，没有调用方）
  Future<void> share(String path);    // 文件或文件夹
  Future<void> openFile(String path); // 没有能打开的 App：PlatformException(code: 'no_app')
  // AndroidChannel 另有
  Future<void> showDownloads();
  // PlatformCaps 加两位
  final bool fileActions;     // 收到的文件那一行有「打开」「分享」：默认 false，只有 android 为 true
  final bool sharesDataRoot;  // 「打开数据目录」：默认 true，android 为 false
  // android 的能力：hubInProcess, systemOpen: true, secretStore: memory（Task 7 改）, systemLinks, opensFolders: true, fileActions: true, sharesDataRoot: false
  ```
  为什么 `sharesDataRoot` 不并进 `opensFolders`：安卓上 `opensFolders` 要是 true（日志、`shared/`、访问记录的「打开文件夹」按下是分享），而数据根不能给出去（里面有身份密钥，§12），两者在安卓上不一样。
  `systemOpen` 的文档注释改成：「Folder opens hand off to the system through [mobileChannel] (iOS share sheet / Android share), not a child process.」
  Kotlin：`object Files { fun uriFor(ctx: Context, path: String): Uri }`——只认 `filesDir`、`cacheDir` 下 `file_paths.xml` 列出的目录，走 `FileProvider`（authority `com.rapphub.rapp.files`）；别处的抛 `IllegalArgumentException`（回 `bad_path`）。「下载/rApp/」那一支 Task 5 再加（那时才有东西落在那里）。

- [ ] **Step 1: 核对 `androidx.core` 已在依赖里**

Run: `cd gui/android && JAVA_HOME=/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home ./gradlew -q :app:dependencies --configuration debugCompileClasspath | /usr/bin/grep -m1 'androidx.core:core:'`
Expected: 打印一行（Flutter embedding 带进来的）。没有：停下报告，不加依赖。

- [ ] **Step 2: 写失败的测试**

`android_channel_test.dart`（用文件里现成的 `channel`、`calls`、`ch`）：
```dart
  test('share, openFile and showDownloads go over the channel', () async {
    await ch.share('/data/f/rapp/logs');
    await ch.openFile('/data/f/rapp/files/transfers/a.txt');
    await ch.showDownloads();
    expect(calls.map((c) => [c.$1, c.$2]), [
      ['share', {'path': '/data/f/rapp/logs'}],
      ['openFile', {'path': '/data/f/rapp/files/transfers/a.txt'}],
      ['showDownloads', null],
    ]);
  });
```
`platform_caps_test.dart`：
- `'android caps'` 的第一个 `expect` 改成 `[true, false, false, true, true, true, false]`（`systemOpen`、`opensFolders` 变 true），另加 `expect([c.fileActions, c.sharesDataRoot], [true, false]);`。`secretStore` 那行 Task 7 改。
- `'links open through the system on iOS and Android only; folders open everywhere but Android'` 改名 `'links open through the system on iOS and Android only; folders open everywhere; only android hides the data root and has file actions'`，原有两个循环留着，最后一行换成：
  ```dart
    for (final os in ['ios', 'android', 'macos', 'linux', 'windows']) {
      final c = PlatformCaps.forOs(os);
      expect(c.opensFolders, isTrue, reason: os);
      expect([c.fileActions, c.sharesDataRoot], os == 'android' ? [true, false] : [false, true], reason: os);
    }
  ```

`data_section_test.dart`：现有的 `'android caps: no 打开数据目录 button, the path is still shown'` 不改——它今天过，`opensFolders` 翻成 true 之后要靠 `sharesDataRoot` 才继续过，就是这一步要钉住的。旁边加一条 iOS 的，照它的样子：
```dart
  testWidgets('ios caps: 打开数据目录 is there', (t) async {
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    final tmp = Directory.systemTemp.createTempSync('rapp-data-section');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final d = DataDir(tmp.path);
    Directory(d.localDir).createSync(recursive: true);
    await t.pumpWidget(wrap(SizedBox(width: 600, child: DataSection(data: d))));
    expect(find.text('打开数据目录'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });
```

- [ ] **Step 3: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/android_channel_test.dart test/platform_caps_test.dart test/data_section_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（`share` / `openFile` / `showDownloads`、`fileActions` / `sharesDataRoot` 不存在，编译不过）

- [ ] **Step 4: 实现**

- Dart：`main_window._openFolder`（`:47`）和 `data_section.openFolderDefault`（`:54`）里的 `iosChannel.share` 换成 `mobileChannel.share`（iOS 上 `mobileChannel` 就是 `iosChannel`，行为不变），旁边写着 iOS 的注释改成「iOS / Android: the share sheet」。`data_section.dart:190` 的条件加 `&& caps.sharesDataRoot`。`platform_caps.dart`：两位新字段、android 那组、`systemOpen` 的注释（见 Interfaces）。
- Kotlin `Files`：`share {path}`——文件夹先打成 `cacheDir/share/<文件夹名>.zip`（覆盖同名），`ACTION_SEND`、`EXTRA_STREAM`、`FLAG_GRANT_READ_URI_PERMISSION`，包一层 `Intent.createChooser`；MIME 按扩展名（`MimeTypeMap`），取不到 `application/octet-stream`。`openFile {path}`——`ACTION_VIEW` + 同样的授权，`resolveActivity` 为空回 `no_app`。`showDownloads`——`DownloadManager.ACTION_VIEW_DOWNLOADS`。打包、拷贝在一个单线程 `Executor` 上做，`result` 回主线程。
- 清单：`<provider android:name="androidx.core.content.FileProvider" android:authorities="com.rapphub.rapp.files" android:exported="false" android:grantUriPermissions="true">`，`file_paths.xml` 只放 `<files-path name="transfers" path="rapp/files/transfers/"/>`、`<files-path name="logs" path="rapp/logs/"/>`、`<cache-path name="cache" path="."/>`（不放整个数据根：身份密钥不给出去）。
- 现在日志页、App 配置、访问记录的「打开文件夹」在安卓上出现，按下是分享（iPad 一样）。

- [ ] **Step 5: 跑，看它通过，再在 36 上点一下**

Run: Step 3 的命令加 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug`，装到 36，日志页点「打开文件夹」。
Expected: PASS；36 上弹出系统分享面板，里面是 `logs.zip`。

- [ ] **Step 6: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt gui/android/app/src/main/res/xml/file_paths.xml gui/android/app/src/main/AndroidManifest.xml gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt gui/lib/mobile_channel.dart gui/lib/ios_channel.dart gui/lib/android_channel.dart gui/lib/platform_caps.dart gui/lib/ui/main_window.dart gui/lib/pages/data_section.dart gui/test/android_channel_test.dart gui/test/platform_caps_test.dart gui/test/data_section_test.dart
git commit -m "feat(android): 分享、打开文件、系统下载列表；日志能分享出去"
```

### Task 3: 图片剪贴板

§8.5：图片两个方向都通；只在用户粘贴时读。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt`（`clipboardRead`、`clipboardWrite`）
- Modify: `gui/lib/android_channel.dart`、`gui/lib/embed/android_session_host.dart`、`gui/lib/main_android.dart`
- Test: `gui/test/embed/android_session_host_test.dart`、`gui/test/android_channel_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `Files.uriFor`、`FileProvider`、`Executor`
- Produces:
  ```dart
  // AndroidChannel
  Future<SessionCopy?> clipboardRead();               // 只有图片：SessionCopy('image', bytes:, uti: 'public.png')；没有图片 → null
  Future<bool> clipboardWrite(Uint8List png);         // 写成剪贴板上的一张图片；平台回 null 当 false
  // AndroidSessionHost
  AndroidSessionHost(String root, AndroidChannel channel);
  ```
  通道格式：`clipboardRead` 回 `{kind: 'image', uti: 'public.png', bytes: Uint8List}` 或 `null`（Dart 用现成的 `SessionCopy.fromMap`，它已经认 `image` + `bytes`，`uti` 缺省就是 `public.png`）；`clipboardWrite {bytes}` 回 `bool`。

- [ ] **Step 1: 写失败的测试**

`android_session_host_test.dart` 改成共用的假通道（两个 handler 都在 `setUp` 里设）：
```dart
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('test/android');
  final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  String? board;
  late List<String> calls;
  Object? Function(MethodCall c)? native; // 每条测试自己定平台回什么
  final png = Uint8List.fromList([137, 80, 78, 71]);

  setUp(() {
    board = null;
    calls = [];
    native = null;
    m.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      switch (call.method) {
        case 'Clipboard.setData':
          board = (call.arguments as Map)['text'] as String?;
          return null;
        case 'Clipboard.getData':
          return board == null ? null : {'text': board};
      }
      return null;
    });
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      return native?.call(c);
    });
  });
  tearDown(() {
    m.setMockMethodCallHandler(SystemChannels.platform, null);
    m.setMockMethodCallHandler(channel, null);
  });

  AndroidSessionHost host() => AndroidSessionHost('/r', AndroidChannel(channel));
```
原来那条改名 `'AndroidSessionHost keeps text on the Flutter clipboard'`，用 `host()`，去掉自己设 handler 的几行，去掉「图片写入是 false」（`writeClipboard(SessionCopy('image', …))` 和紧跟的 `board` 那句）和 `chooseFiles` 为空两条断言（Task 4 接手）；其余照旧（`reveal('/r/files/transfers/a.txt')` 仍是 false：没有这个文件）。另加：
```dart
  test('an image goes to the channel and comes back from it', () async {
    Uint8List? stored;
    native = (c) {
      if (c.method == 'clipboardWrite') {
        stored = (c.arguments as Map)['bytes'] as Uint8List;
        return true;
      }
      if (c.method == 'clipboardRead') return stored == null ? null : {'kind': 'image', 'uti': 'public.png', 'bytes': stored};
      return null;
    };
    board = 'hi';
    final h = host();
    expect(await h.writeClipboard(SessionCopy('image', bytes: png, uti: 'public.png')), isTrue);
    final c = await h.readClipboard();
    expect([c?.kind, c?.uti, c?.bytes], ['image', 'public.png', png]);
    expect(board, 'hi', reason: 'the text board was not touched');
  });

  test('a clipboardRead error falls back to text', () async {
    native = (c) => c.method == 'clipboardRead' ? throw PlatformException(code: 'read') : null;
    board = 'hi';
    final c = await host().readClipboard();
    expect([c?.kind, c?.text], ['text', 'hi']);
  });

  test('an image the platform cannot read falls back to text', () async {
    native = (c) => null; // 解不开的图、文件地址：平台回 null
    board = 'hi';
    final c = await host().readClipboard();
    expect([c?.kind, c?.text], ['text', 'hi']);
    board = null;
    expect(await host().readClipboard(), isNull);
    expect(calls, ['clipboardRead', 'clipboardRead']);
  });

  test('files never go to the clipboard', () async {
    expect(await host().writeClipboard(const SessionCopy('files', files: ['/r/a'], uti: 'public.file-url')), isFalse);
    expect(calls, isEmpty);
  });
```
`android_channel_test.dart`（文件里的假 handler 对这两个回 null）：
```dart
  test('clipboardRead and clipboardWrite go over the channel', () async {
    final png = Uint8List.fromList([1, 2]);
    expect(await ch.clipboardRead(), isNull);
    expect(await ch.clipboardWrite(png), isFalse, reason: 'null from the platform is false');
    expect(calls.map((c) => c.$1), ['clipboardRead', 'clipboardWrite']);
    expect((calls[1].$2 as Map)['bytes'], png);
  });
```
（两个测试文件缺 `dart:typed_data` 就补上。）

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/android_session_host_test.dart test/android_channel_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（构造参数不对、没有 `clipboardRead`）

- [ ] **Step 3: 实现**

- Dart：`readClipboard` 先问 `channel.clipboardRead()`（出错当 null），有图就用，没有就走原来的文字；`writeClipboard`：`text` 照旧，`image` 且有 `bytes` → `clipboardWrite(bytes)`，其他回 false、不调通道。`main_android.dart` 传 `AndroidSessionHost(root, channel)`。类注释里的「The clipboard carries text only」跟着改。
- Kotlin `clipboardRead`：主剪贴板第一项有 `uri` 且 `clipDescription` 有 `image/*` → 读流、`BitmapFactory` 解开、压成 PNG 回字节；解不开、没有图、读时抛错 → `null`（不报错）。`clipboardWrite {bytes}`：写到 `cacheDir/clip/<毫秒时间>.png`（只留最近 3 个），`ClipData.newUri(contentResolver, "rApp", uri)` 设为主剪贴板，回 true；失败回 false。在 Task 2 的 `Executor` 上做。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令加 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug` 过。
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
- Consumes: Task 3 的 `AndroidSessionHost(root, channel)` 和测试里的 `host()`、`native`、`calls`
- Produces:
  ```dart
  Future<List<String>> pickFiles(); // AndroidChannel；取消 → []；平台回 null → []
  ```
  Kotlin：`AndroidHost.onActivityResult(requestCode: Int, resultCode: Int, data: Intent?)`，请求码 `PICK_FILES = 7101`；同时只有一个选文件在等（第二个回 `busy`）。

- [ ] **Step 1: 写失败的测试**

`android_session_host_test.dart`：
```dart
  test('chooseFiles gives what the picker copied', () async {
    native = (c) => c.method == 'pickFiles' ? ['/c/picked/1/a.txt', '/c/picked/1/b.png'] : null;
    expect(await host().chooseFiles(), ['/c/picked/1/a.txt', '/c/picked/1/b.png']);
    expect(calls, ['pickFiles']);
  });

  test('chooseFiles is empty when the picker is cancelled, fails or is busy', () async {
    native = (c) => <String>[];
    expect(await host().chooseFiles(), isEmpty);
    native = (c) => throw PlatformException(code: 'busy');
    expect(await host().chooseFiles(), isEmpty);
    expect(calls, ['pickFiles', 'pickFiles']);
  });
```
`android_channel_test.dart`：
```dart
  test('pickFiles goes over the channel; null from the platform is []', () async {
    expect(await ch.pickFiles(), isEmpty);
    expect(calls.map((c) => c.$1), ['pickFiles']);
  });
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/android_session_host_test.dart test/android_channel_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（没有 `pickFiles`；`chooseFiles` 今天不问通道）

- [ ] **Step 3: 实现**

- Kotlin：`pickFiles` 用 `activity.startActivityForResult(Intent(ACTION_OPEN_DOCUMENT).addCategory(CATEGORY_OPENABLE).setType("*/*").putExtra(EXTRA_ALLOW_MULTIPLE, true), PICK_FILES)`；没有 Activity 回 `no_activity`。回来后在 `Executor` 上把每个 `uri` 拷到 `cacheDir/picked/<毫秒时间>/<显示名>`（显示名取 `OpenableColumns.DISPLAY_NAME`，去掉 `/`；同一批重名照 Linux 规则加 ` (n)`），回路径列表；取消回 `[]`。`MainActivity.onActivityResult` 先 `super`，再交给 `host`。
- Dart：`chooseFiles` 调 `pickFiles`，出错回 `[]`。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令加 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt gui/lib/android_channel.dart gui/lib/embed/android_session_host.dart gui/test/embed/android_session_host_test.dart gui/test/android_channel_test.dart
git commit -m "feat(android): 输入块的附件按钮能选文件发给 A"
```

### Task 5: 收文件进「下载/rApp/」，那一行能打开、分享、显示位置

§6.6、§8.6：收完从落脚处 `filesDir/rapp/files/transfers/` 经 MediaStore 放进「下载/rApp/」，落脚处那份删掉；「显示位置」在安卓上打开系统「下载」列表。重名交给 MediaStore（它起的名字就是 `名字 (1).扩展名`，和 Linux 的 `unusedTransferPath` 一个样子），回来的路径按它实际起的名字。

**Files:**
- Modify: `gui/lib/embed/session_host.dart`（加 `landed`）、`gui/lib/embed/linux_session_host.dart`、`gui/test/embed/fake_session_link.dart`（`FakeHost`；`OrderHost` 继承它，不用改）
- Modify: `gui/lib/embed/linux_transfer.dart:73-83,239-320`（构造要 `landed`；`toDisk` 那支落地后调它）、`gui/lib/embed/worker_session_port.dart:819-822`
- Modify: `gui/lib/embed/android_session_host.dart`、`gui/lib/android_channel.dart`、`gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt`（`publishDownload`；`uriFor` 加「下载/rApp/」那一支）
- Modify: `gui/lib/ui/resources_tab.dart:312-323`、`gui/lib/ui/main_state.dart`（`reveal` 旁边，`:5837` 附近）
- Test: `gui/test/embed/linux_transfer_test.dart`（新测两条；现有三处 `LinuxTransfers(`（`:24`、`:86`、`:155`）补 `landed: (p) async => p`）、`gui/test/embed/android_session_host_test.dart`、`gui/test/ui/resources_tab_test.dart`

**Interfaces:**
- Consumes: Task 2 的 `MobileChannel.share` / `openFile`、`AndroidChannel.showDownloads`、`caps.fileActions`；Task 3 测试里的 `host()`、`native`、`calls`
- Produces:
  ```dart
  // SessionHost
  /// A file has landed at [path] in downloads(): where it lives now. Linux: [path] itself.
  Future<String> landed(String path);
  // LinuxTransfers：landed 是必填的，只在这一处兜错
  LinuxTransfers(int port, String token, {required String Function() downloads, required void Function(LinuxTransferProgress) progress,
      List<Duration> retryDelays = …, required Future<String> Function(String path) landed});
  // AndroidChannel
  Future<String> publishDownload(String path); // 回发布后的路径 /storage/emulated/0/Download/rApp/<名字>；平台回 null → StateError
  // MainState
  Future<void> openTransfer(TransferRow t);
  Future<void> shareTransfer(TransferRow t);
  ```
  按钮 key：`open-${seq}`、`share-${seq}`，文字「打开」「分享」，和「显示位置」同一行、同样的条件（`done && x.down && x.path != null`），只在 `caps.fileActions`。提示：文件没了 →「文件不在了：<名字>」（和 `reveal` 一样）；`no_app` →「没有能打开它的应用」；别的 `PlatformException` 记一行 `_log`，不提示。
  `openTransfer` / `shareTransfer` 直接调 `mobileChannel`（不像 `reveal` 那样绕 `port.reveal` → `host.reveal`：打开、分享只有安卓有，不给 `SessionPort` 加两个方法）；文件在不在用 `File(path).existsSync()` 看。测试换 `mobileChannel`（Global Constraints 那条写法）。

- [ ] **Step 1: 写失败的测试**

`linux_transfer_test.dart`（照 `'cancelled download keeps its partial file and resumes on the next request'` 的收包写法）：
```dart
  Future<(String, List<LinuxTransferProgress>)> landOne(Future<String> Function(String) landed) async {
    final server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    final progress = <LinuxTransferProgress>[];
    final transfers = LinuxTransfers(server.port, 't',
        downloads: () => dir.path, progress: progress.add, retryDelays: const [], landed: landed);
    final download = transfers.download(clip: 1, index: 0, name: 'a.txt', total: 3, toDisk: true);
    final socket = await server.first;
    final input = StreamIterator(wire.packets(socket));
    try {
      expect(await input.moveNext(), true);
      socket.add(wire.packet(24, wire.u64(3)));
      socket.add(wire.packet(25, [1, 2, 3]));
      return (await download.timeout(const Duration(seconds: 3)) as String, progress);
    } finally {
      transfers.close();
      socket.destroy();
      await input.cancel();
      await server.close();
    }
  }

  test('a file that landed is reported where landed puts it', () async {
    final (path, progress) = await landOne((p) async => '/pub/${p.split('/').last}');
    expect(path, '/pub/a.txt');
    expect([progress.last.state, progress.last.path], ['done', '/pub/a.txt']);
  });

  test('landed that throws keeps the local path', () async {
    final (path, progress) = await landOne((p) async => throw StateError('publish_failed'));
    expect(path, '${dir.path}/a.txt');
    expect(File(path).readAsBytesSync(), [1, 2, 3]);
    expect([progress.last.state, progress.last.path], ['done', '${dir.path}/a.txt']);
    expect(progress.where((p) => p.state == 'failed'), isEmpty);
  });
```
`android_session_host_test.dart`：
```dart
  test('android landed publishes and gives the new path', () async {
    native = (c) => c.method == 'publishDownload' ? '/storage/emulated/0/Download/rApp/a (1).txt' : null;
    expect(await host().landed('/r/files/transfers/a.txt'), '/storage/emulated/0/Download/rApp/a (1).txt');
    expect(calls, ['publishDownload']);
  });

  test('android landed falls back to the local path on a platform error', () async {
    native = (c) => throw PlatformException(code: 'publish_failed');
    expect(await host().landed('/r/files/transfers/a.txt'), '/r/files/transfers/a.txt');
  });

  test('reveal opens the downloads list for a file that is there', () async {
    final tmp = Directory.systemTemp.createTempSync('rapp-reveal');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final f = File('${tmp.path}/a.txt')..writeAsStringSync('x');
    expect(await host().reveal(f.path), isTrue);
    expect(calls, ['showDownloads']);
    f.deleteSync();
    expect(await host().reveal(f.path), isFalse);
    expect(calls, ['showDownloads'], reason: 'no call for a missing file');
  });
```
`resources_tab_test.dart`（用文件里的 `boot`、`show`、`settle`、`port`、`s`、`tmp`；补 `platform_caps`、`mobile_channel`、`android_channel` 和 `flutter/services` 的 import，analyze 说多余的就去掉）：
```dart
  /// android caps and an AndroidChannel on 'test/android' that records calls; [reply] answers them.
  List<List<Object?>> androidRows(WidgetTester tester, {Object? Function(MethodCall c)? reply}) {
    final savedCaps = caps, savedChannel = mobileChannel;
    const ch = MethodChannel('test/android');
    final got = <List<Object?>>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
      got.add([c.method, c.arguments]);
      return reply?.call(c);
    });
    caps = PlatformCaps.forOs('android');
    mobileChannel = AndroidChannel(ch);
    addTearDown(() {
      caps = savedCaps;
      mobileChannel = savedChannel;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, null);
    });
    return got;
  }

  testWidgets('a received file has 打开 and 分享 where caps has file actions', (tester) async {
    final got = androidRows(tester);
    await boot(tester);
    final f = File('${tmp.path}/a.log')..writeAsStringSync('x');
    port.emit(TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, f.path, null));
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('reveal-1')), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-1')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('share-1')));
    await settle(tester);
    expect(got, [
      ['openFile', {'path': f.path}],
      ['share', {'path': f.path}],
    ]);
  });

  testWidgets('打开 says when no app opens it; both say when the file is gone', (tester) async {
    final got = androidRows(tester, reply: (c) => c.method == 'openFile' ? throw PlatformException(code: 'no_app') : null);
    await boot(tester);
    final f = File('${tmp.path}/a.log')..writeAsStringSync('x');
    port.emit(TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, f.path, null));
    await show(tester);
    await settle(tester);
    await tester.tap(find.byKey(const Key('open-1')));
    await settle(tester);
    expect(s.hint, '没有能打开它的应用');
    f.deleteSync();
    await tester.tap(find.byKey(const Key('share-1')));
    await settle(tester);
    expect(s.hint, '文件不在了：a.log');
    expect(got.map((c) => c[0]), ['openFile'], reason: 'share never ran for a missing file');
  });

  testWidgets('desktop rows have 显示位置 only', (tester) async {
    final saved = caps;
    caps = PlatformCaps.forOs('macos');
    addTearDown(() => caps = saved);
    await boot(tester);
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, '/tmp/rapp-x/a.log', null));
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('reveal-1')), findsOneWidget);
    expect(find.byKey(const Key('open-1')), findsNothing);
    expect(find.byKey(const Key('share-1')), findsNothing);
  });
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/linux_transfer_test.dart test/embed/android_session_host_test.dart test/ui/resources_tab_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（没有 `landed`、`publishDownload`、`open-1` / `share-1`）

- [ ] **Step 3: 实现**

- `LinuxTransfers`：构造加 `required this.landed`。`download` 的 `toDisk` 那支：改名到位之后（`return fresh;` 在 `:317`、`return path;` 在 `:320`，两处都改）走同一个小函数：`try { return await landed(p); } catch (_) { return p; }`（用 `try`，同步抛的也接住）。`_enqueue` 拿返回值报 `done` 的 `path`，不用改。`worker_session_port.dart:819` 传 `landed: host.landed`。`LinuxSessionHost.landed` 和 `FakeHost.landed` 原样返回 `path`。
- `AndroidSessionHost.landed`：`channel.publishDownload(path)`，出错回原路径。`reveal(path)`：`File(path).existsSync()` 就 `showDownloads()` 回 true，否则 false、不调通道。
- Kotlin `publishDownload {path}`：`MediaStore.Downloads.EXTERNAL_CONTENT_URI` 插一行（`DISPLAY_NAME` = 文件名，`RELATIVE_PATH` = `Download/rApp/`，`MIME_TYPE` 按扩展名，`IS_PENDING` = 1），拷内容，`IS_PENDING` = 0，读回这一行的 `DISPLAY_NAME`，删落脚处那份，回 `Environment.getExternalStoragePublicDirectory(DIRECTORY_DOWNLOADS)/rApp/<名字>`。中途失败：删掉插的那行，报 `publish_failed`，落脚处那份不动。
- Kotlin `Files.uriFor` 加一支：`/storage/emulated/0/Download/rApp/` 下的，按 `RELATIVE_PATH = 'Download/rApp/'` 和 `DISPLAY_NAME` 查 `MediaStore.Downloads` 拿 content 地址；查不到抛 `IllegalArgumentException`（`bad_path`）。
- `MainState.openTransfer` / `shareTransfer`：路径为空或 `!File(path).existsSync()` → `hint = '文件不在了：${t.name}'`；否则 `mobileChannel.openFile` / `share`；`no_app` → `hint = '没有能打开它的应用'`；别的 `PlatformException` 记一行 `_log`。
- `resources_tab.dart`：「显示位置」那一行在 `caps.fileActions` 时前面加「打开」「分享」两个 `RappButton.secondary`（key 见 Interfaces），按下调 `state.openTransfer(x)` / `state.shareTransfer(x)`。
- 收到的文件是自己用 MediaStore 建的，Dart 能直接用路径读（`File(path).exists()`、粘回 A、钉住时拷贝都照常）。Task 11 第 4 项核对这一点；不行就回报，不绕。

- [ ] **Step 4: 跑，看它通过**

Run: Step 2 的命令，加 `test/embed/worker_session_port_test.dart`（`FakeHost` 改了，那边要照常过）和 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/lib/embed/session_host.dart gui/lib/embed/linux_session_host.dart gui/lib/embed/linux_transfer.dart gui/lib/embed/worker_session_port.dart gui/lib/embed/android_session_host.dart gui/lib/android_channel.dart gui/android/app/src/main/kotlin/com/rapphub/rapp/Files.kt gui/lib/ui/resources_tab.dart gui/lib/ui/main_state.dart gui/test/embed/fake_session_link.dart gui/test/embed/linux_transfer_test.dart gui/test/embed/android_session_host_test.dart gui/test/ui/resources_tab_test.dart
git commit -m "feat(android): 收到的文件进「下载/rApp/」，能打开、分享、显示位置"
```

### Task 6: 日志页在后台被拒的三件小事

todo「安卓平板」里的三条：`quiet.rs` 断言完整文字；日志第一页在后台被拒后要点 ⟳；`_first(quiet)` 没测。

**Files:**
- Modify: `rust/hub/tests/quiet.rs:127`
- Modify: `gui/lib/ui/log_model.dart`（`_first` 的 catch）
- Test: `gui/test/ui/log_screen_test.dart`

**Interfaces:**
- Consumes: `LogModel(fetch:)`、`HubException`、`rust/hub/src/pause.rs:33` 的 `offline: in the background`；`log_screen_test.dart` 里的 `Fake`（`reply`、`calls`）、`show(t)`、`end(t, m)`、`first({events})`、`route`（`at` 是 `u1`）
- Produces: 无新接口

- [ ] **Step 1: 写失败的测试**

`quiet.rs:127` 的 `assert!(error.starts_with("offline") && error.contains("background"), "{answer}");` 改成 `assert!(error.starts_with("offline: in the background"), "{answer}");`（这条现在就过，它是钉住文字，不是红灯）。

`log_screen_test.dart`（和 `'a poll the hub refuses as in the background skips its tick: no error, polling on'` 一样用 `testWidgets`、5 s 一拍）：
```dart
  testWidgets('a first page refused in the background is asked for again by the next tick', (t) async {
    f.reply = (id, q) async => throw HubException('offline: in the background');
    final m = await show(t);
    expect(m.error, isNull);
    f.reply = (id, q) async => first(events: [route]);
    await t.pump(const Duration(seconds: 5));
    await t.pump();
    expect(m.rows.map((e) => e.at), ['u1']);
    expect(m.error, isNull);
    await end(t, m);
  });

  testWidgets('a quiet first page refused in the background keeps polling with no error', (t) async {
    f.reply = (id, q) async => first(events: const []);
    final m = await show(t);
    f.reply = (id, q) async => throw HubException('offline: in the background');
    await t.pump(const Duration(seconds: 5));
    await t.pump();
    expect(m.error, isNull);
    f.reply = (id, q) async => first(events: [route]);
    await t.pump(const Duration(seconds: 5));
    await t.pump();
    expect(m.rows.map((e) => e.at), ['u1']);
    await end(t, m);
  });

  testWidgets('a quiet first page that fails for another reason shows it and stops', (t) async {
    f.reply = (id, q) async => first(events: const []);
    final m = await show(t);
    f.reply = (id, q) async => throw HubException('boom');
    await t.pump(const Duration(seconds: 5));
    await t.pump();
    expect(m.error, contains('boom'));
    final n = f.calls.length;
    await t.pump(const Duration(seconds: 30));
    await t.pump();
    expect(f.calls.length, n, reason: 'halted until ⟳');
    await end(t, m);
  });
```
（空的第一页没有 `newer`，下一拍就是安静地再要第一页，`_first(quiet: true)` 就是这样走到的。）

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/log_screen_test.dart; git checkout gui/pubspec.lock`
Expected: 第一条 FAIL（现在显示错误并停轮询），后两条 PASS（补测）

- [ ] **Step 3: 实现**

`_first` 的 catch：`!quiet && _away(e)` 时照原样清空行和光标、`_resets++`，但不设 `_error`、不设 `_halted`，于是下一次 `poll` 看到 `_newer == null` 就静静地再要第一页。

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
- Modify: `gui/lib/platform_caps.dart`（`SecretStore.keystore`；android 用它；`secretStoreName`）
- Modify: `gui/lib/ui/unlock.dart:16-17,43,139,167`、`gui/lib/ui/main_state.dart:4526,4577`
- Test: `gui/test/ui/unlock_test.dart`、`gui/test/platform_caps_test.dart`

**Interfaces:**
- Consumes: `UnlockStore`、`UnlockDialog`、`caps`
- Produces:
  ```dart
  enum SecretStore { none, memory, keychain, keystore }
  /// 界面上叫它什么：keystore → '系统密钥库'，其余 → '钥匙串'。
  String get secretStoreName; // platform_caps.dart，读全局 caps
  ```
  `UnlockStore` 不用改逻辑：`memory = caps.secretStore == SecretStore.memory`、`supported = != none`，安卓自然变成 `(supported: true, memory: false)`；`unlock.dart:219` 的「记住密码」/「本次运行期间记住密码」跟着 `store.memory` 自己翻过来。
  Kotlin `UnlockHost(app, messenger)`，通道 `rapp/unlock`：
  - `read {device}` → `{password, auto}` 或 `null`；`save {device, password, auto}`；`forget {device}`。
  - 参数不对：`bad_args`（「设备标识无效」/「密码参数无效」，和 Swift 一样；密码 UTF-8 超过 1024 字节也算）。存取出错：`keystore`（「无法访问系统密钥库」）。
  - 密钥：`AndroidKeyStore` 别名 `rapp-unlock`，AES 256，`GCM`、`NoPadding`，不要求用户验证。
  - 文件：`filesDir/rapp-unlock/<device 的 SHA-256 十六进制>.bin` = 12 字节 IV ‖ 密文（含 tag）；明文是 `{"password":…,"auto":…}` 的 UTF-8。写先写 `.tmp` 再改名。
  - 都在后台线程做，`result` 回主线程。

- [ ] **Step 1: 写失败的测试**

`platform_caps_test.dart`：`'android caps'` 里 `expect(c.secretStore, SecretStore.memory);`（`:40`）改成 `SecretStore.keystore`；再加一条：
```dart
  test('the secret store is called 系统密钥库 on android, 钥匙串 elsewhere', () {
    final saved = caps;
    addTearDown(() => caps = saved);
    for (final (os, name) in [('android', '系统密钥库'), ('ios', '钥匙串'), ('macos', '钥匙串'), ('linux', '钥匙串')]) {
      caps = PlatformCaps.forOs(os);
      expect(secretStoreName, name, reason: os);
    }
  });
```
`unlock_test.dart`：
- `:43` 那条改名 `'by capability: Linux keeps it in memory; macOS, iOS and android use the system store; Windows has none'`，android 那一行改成 `('android', true, false)`。
- 加（用文件里的 `channel`，即 `MethodChannel('rapp/unlock')`）：
```dart
  test('android reads and saves over rapp/unlock, not memory', () async {
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs('android');
    final calls = <MethodCall>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return null;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    final s = UnlockStore();
    expect([s.supported, s.memory], [true, false]);
    await s.save('d1', 'pw', auto: true);
    expect(await s.read('d1'), isNull);
    expect(calls.map((c) => [c.method, c.arguments]), [
      ['save', {'device': 'd1', 'password': 'pw', 'auto': true}],
      ['read', {'device': 'd1'}],
    ]);
  });

  Future<void> readFails(WidgetTester tester, String os) async {
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs(os);
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        channel, (c) async => throw PlatformException(code: 'keystore', message: '无法访问系统密钥库'));
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, null));
    await tester.pumpWidget(wrap(UnlockDialog(store: UnlockStore(), device: 'A')));
    await tester.pump();
  }

  testWidgets('android words say 系统密钥库', (tester) async {
    await readFails(tester, 'android');
    expect(find.text('无法读取系统密钥库；可以手动输入密码'), findsOneWidget);
    expect(find.text('记住密码'), findsOneWidget);
    expect(find.text('本次运行期间记住密码'), findsNothing);
  });

  testWidgets('ios words still say 钥匙串', (tester) async {
    await readFails(tester, 'ios');
    expect(find.text('无法读取钥匙串；可以手动输入密码'), findsOneWidget);
  });
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/unlock_test.dart test/platform_caps_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（没有 `SecretStore.keystore`、`secretStoreName`）

- [ ] **Step 3: 实现**

- `platform_caps.dart`：枚举加 `keystore`，android 那组用它，加 `secretStoreName`。
- 五处字样改成 `'…$secretStoreName…'`：`unlock.dart:43`（`throw const FormatException('钥匙串中的密码记录无效')` 去掉 `const`，插值的字符串不能是常量）、`:139`、`:167`，`main_state.dart:4526`、`:4577` 两句。
- `unlock.dart:16-17` 的类注释改成：「The macOS and iOS runners keep both fields in a local, non-syncing Keychain item, the Android shell in a file sealed with an AndroidKeyStore key. Linux keeps them in memory for this run only; other platforms have no backend.」
- Kotlin 照上面的接口写。

- [ ] **Step 4: 跑，看它通过，再在 36 上存一次**

Run: Step 2 的命令加 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug`，装到 36；`"$adb" -s emulator-NNNN shell run-as com.rapphub.rapp ls files/rapp-unlock` 在 Task 11 第 9 项看。
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/UnlockHost.kt gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt gui/lib/platform_caps.dart gui/lib/ui/unlock.dart gui/lib/ui/main_state.dart gui/test/ui/unlock_test.dart gui/test/platform_caps_test.dart
git commit -m "feat(android): A 的解锁口令存进系统密钥库"
```

### Task 8: 内存警告

§9.3、§6.3：收到 `memoryWarning` 丢掉不在台上的会话的画面，表现同 iPad。Dart 这边已经全有（`background.dart` 收到事件调 `state.memoryWarning()`，`WorkerSessionPort.dropTextures` 在 P1a 写好）；只差 Kotlin 发事件。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt`（`onTrimMemory`、`onLowMemory`；`AndroidHost.memoryWarning()`）
- Modify: `gui/lib/ui/main_state.dart`（`memoryWarning`，`:3533-3542`：记一行日志；文档注释的「(iOS)」改「(iOS, Android)」）
- Test: `gui/test/ui/main_state_test.dart`（`:2934` 的 `'memory warning drops the pictures of frozen sessions only, not the one on the stage'`）

**Interfaces:**
- Consumes: `AndroidHost` 的 `channel`；`main_state_test.dart` 里 `env(body, {sessions, log, …})`（`:677`）
- Produces: Kotlin `fun memoryWarns(level: Int): Boolean`——`level == TRIM_MEMORY_RUNNING_CRITICAL (15)` 或 `level >= TRIM_MEMORY_BACKGROUND (40)` 为 true；`UI_HIDDEN (20)`、`RUNNING_MODERATE (5)`、`RUNNING_LOW (10)` 为 false。`onLowMemory` 总是发。事件经 `channel.invokeMethod("memoryWarning", null)`，在主线程。

- [ ] **Step 1: 写失败的测试**

`main_state_test.dart:2934` 那条：`env` 前面加 `final logs = <String>[];`，调用改成 `env((a, t, port, st, hints) { … }, sessions: 3, log: logs.add);`，`body` 最后加：
```dart
          expect(logs, contains('memory warning: 1 off-stage session let go of its picture'));
```
（丢了几个就写几；0 个也记一行 `memory warning: 0 off-stage sessions let go of their pictures`。）

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/ui/main_state_test.dart --plain-name 'memory warning'; git checkout gui/pubspec.lock`
Expected: FAIL（没有这行日志）。输出里要看到跑了 1 条（`+0 -1`）；跑了 0 条说明过滤词不对，先改过滤词。

- [ ] **Step 3: 实现**

`MainState.memoryWarning` 数一下丢了几个，`_log('memory warning: $n off-stage session${n == 1 ? '' : 's'} let go of ${n == 1 ? 'its picture' : 'their pictures'}')`。Kotlin 照接口写；`level` 的取法写在注释里：API 34 起系统只发 `UI_HIDDEN` 和 `BACKGROUND`，`UI_HIDDEN` 只是界面看不见了、不是缺内存；`RUNNING_CRITICAL` 留给 `am send-trim-memory` 和以后。

- [ ] **Step 4: 跑，看它通过，再在 36 上发一次**

Run: Step 2 的命令；装到 36 后 `"$adb" -s emulator-NNNN shell am send-trim-memory com.rapphub.rapp RUNNING_CRITICAL`，再 `… HIDDEN`；`"$adb" -s emulator-NNNN logcat -d -s flutter:I | /usr/bin/grep 'memory warning'`
Expected: PASS（`+1`）；logcat 里恰好一行（`HIDDEN` 那次没有）

- [ ] **Step 5: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt gui/lib/ui/main_state.dart gui/test/ui/main_state_test.dart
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
- Consumes: 现有 `VoiceInput({MethodChannel? channel, Duration finalWait, Duration maxLength})`、`MainState(voice:)`（`main_state.dart:208`，`voice ?? 平台默认`）
- Produces:
  ```dart
  /// rapp/speech 的 available：出错、没实现、回 null 都算不能用。
  Future<bool> voiceAvailable([MethodChannel? channel]);
  // mainMobile 加（iOS 不传）
  Future<VoiceInput?>? voice, // Android：启动时问过的答案；null 时 MainState 照旧按平台默认
  ```
  `main_android.dart`：在 `mainMobile` 之前开始问，整体封顶 12 s（两次 `checkRecognitionSupport` 各 10 s 时不让冷启动白屏 20 s）：
  ```dart
  final voice = voiceAvailable()
      .timeout(const Duration(seconds: 12), onTimeout: () {
        debugPrint('rapp: speech available: timed out, off for this run');
        return false;
      })
      .then((ok) => ok ? VoiceInput(finalWait: const Duration(seconds: 2)) : null);
  ```
  超时只是「这次启动不能用」，不写 `rapp-speech-dead`（Dart 不碰那个文件；Kotlin 的 10 s 超时也只按「不支持」算，不写它）。`mainMobile` 建 `MainState` 时 `await`。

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

`voice_input_test.dart`（用文件里的 `messenger`）：
```dart
  group('voiceAvailable', () {
    const speech = MethodChannel('test/speech');
    tearDown(() => messenger.setMockMethodCallHandler(speech, null));

    test('voiceAvailable is what the channel says', () async {
      final asked = <String>[];
      messenger.setMockMethodCallHandler(speech, (c) async {
        asked.add(c.method);
        return true;
      });
      expect(await voiceAvailable(speech), isTrue);
      messenger.setMockMethodCallHandler(speech, (c) async => false);
      expect(await voiceAvailable(speech), isFalse);
      expect(asked, ['available']);
    });

    test('voiceAvailable is false on an error, a null or no implementation', () async {
      messenger.setMockMethodCallHandler(speech, (c) async => throw PlatformException(code: 'x'));
      expect(await voiceAvailable(speech), isFalse);
      messenger.setMockMethodCallHandler(speech, (c) async => null);
      expect(await voiceAvailable(speech), isFalse);
      messenger.setMockMethodCallHandler(speech, null); // MissingPluginException
      expect(await voiceAvailable(speech), isFalse);
    });
  });
```

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/voice_input_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（没有 `voiceAvailable`）

- [ ] **Step 3: 实现**

照接口写。`mainMobile` 里 `MainState(…, voice: voice == null ? null : await voice)`（`MainState` 的 `voice ?? 平台默认` 不改；安卓的平台默认本来就是 null）。

- [ ] **Step 4: 跑，看它通过，再在两台上看判词**

Run: Step 2 的命令加 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug`，34、36 各装一次、启动，`"$adb" -s emulator-NNNN logcat -d -s rapp:I | /usr/bin/grep 'speech available'`
Expected: PASS；34 判到第 3 条（没有识别服务）、36 判到第 4 条（14）；两台都没有语音按钮；启动没有因为问语音多等（判词在几百毫秒内出来）。和 P0 结果 §6 不符就停下报告。

- [ ] **Step 5: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/SpeechHost.kt gui/android/app/src/main/AndroidManifest.xml gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt gui/lib/embed/voice_input.dart gui/lib/main_mobile.dart gui/lib/main_android.dart gui/test/embed/voice_input_test.dart
git commit -m "feat(android): 启动时按五条规矩判断语音能不能用"
```

### Task 10: 语音识别：分段、权限、3 s 没回应；规格跟着改

§11「识别中」和第 5 条。方法、事件和 iOS 的一样，Dart 侧 `VoiceInput` 已经会处理；加一个回复 `noresponse`，按钮那边把写死的 iOS 改成触屏平台。最后一步把本计划和规格字面不一样的五处写回规格（§15.3）。

**Files:**
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/SpeechHost.kt`（`start`、`stop`、`cancel`）
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt`（`onRequestPermissionsResult` 转给 `host`）
- Modify: `gui/lib/embed/voice_input.dart`（`VoiceStart.noResponse`）
- Modify: `gui/lib/embed/voice_button.dart:61,100-106,276,292-297,332,554,576`、`gui/lib/embed/composer_panel.dart:892`
- Modify: `docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md`（Step 7）
- Test: `gui/test/embed/voice_input_test.dart`、`gui/test/embed/voice_button_test.dart`

**Interfaces:**
- Consumes: Task 9 的 `SpeechHost`、记下的识别器、`speechIntent()`；`voice_button_test.dart` 里的 `iosTest`（`:154`）、`layer()`（经 `composerLayer` 建台上的输入块，所以会走 `composer_panel.dart:892`）、`hold`（`Key('voice-hold')`）、`ringFinder`、`press`、`voice`（`FakeVoice`，`startResult`）
- Produces:
  ```dart
  enum VoiceStart { ok, asked, denied, unavailable, preparing, cancelled, noResponse } // 回复 'noresponse'
  const voiceNoResponse = '这台设备的语音识别没有回应，请用输入法上的语音键';
  ```
  `start {hotwords}` 的回复（只回一次）：
  - 没有麦克风权限、从没问过 → 用 Activity 问（请求码 `MIC = 7102`），记 `filesDir/rapp-mic-asked`，立刻回 `asked`。
  - 没有权限、问过了 → `denied`。
  - 有权限 → 开识别器，`onReadyForSpeech` 或 `onBeginningOfSpeech` 先到的那个回 `ok`；3 s 两个都没来 → 回 `noresponse`，写 `filesDir/rapp-speech-dead`，`destroy` 识别器；3 s 内 `cancel` → 回 `cancelled`，不写。回复用一个「已回」标记守着，3 s 定时器、两个回调、`cancel` 谁先到算谁。
  事件（经 `channel.invokeMethod`，主线程）：`partial {text}`（整段累计文字）、`level {value}`（`onRmsChanged` 的 dB 按 `(rms + 2) / 12` 夹到 0..1）、`timing {first_partial_ms, final_ms}`（在 `final` 之前）、`final {text}`、`error {code}`。

- [ ] **Step 1: 写失败的测试**

`voice_input_test.dart`（用文件里的 `mock`）：
```dart
  Future<Object?> noResponse(MethodCall c) async => c.method == 'start' ? 'noresponse' : null;

  test('noresponse from start is VoiceStart.noResponse and leaves it idle', () async {
    mock(noResponse);
    final v = VoiceInput();
    addTearDown(v.dispose);
    expect(await v.start(), VoiceStart.noResponse);
    expect(v.phase, VoicePhase.idle);
  });

  test('events after noresponse are ignored', () async {
    mock(noResponse);
    final v = VoiceInput();
    addTearDown(v.dispose);
    await v.start();
    var notified = 0;
    v.addListener(() => notified++);
    v.handle(const MethodCall('partial', {'text': '晚了'}));
    expect(v.text, isEmpty);
    expect(notified, 0);
  });
```
（第二条今天就过：空闲时 `handle` 本来就不理事件。它钉住 Dart 这一侧；Kotlin 那一侧迟到的回调见 Review Focus 1。）

`voice_button_test.dart`：在 `iosTest` 旁边加一个一样的 `androidTest`（只把 `TargetPlatform.iOS` 换成 `TargetPlatform.android`），再加：
```dart
  androidTest('android with a voice input gets hold to talk on the stage', (tester) async {
    await tester.pumpWidget(layer());
    expect(hold, findsOneWidget);
  });

  androidTest('noresponse: its hint for 4 s, no 去设置', (tester) async {
    voice.startResult = VoiceStart.noResponse;
    await tester.pumpWidget(layer());
    final g = await press(tester);
    await g.up();
    await tester.pump();
    expect(ringFinder, findsNothing);
    expect(find.text(voiceNoResponse), findsOneWidget);
    expect(find.text('去设置'), findsNothing);
    await tester.pump(const Duration(milliseconds: 3600));
    expect(find.text(voiceNoResponse), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text(voiceNoResponse), findsNothing);
  });

  androidTest('denied on android: 去设置 opens the app settings through mobileChannel', (tester) async {
    final saved = mobileChannel;
    const ch = MethodChannel('test/android');
    final got = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
      got.add(c.method);
      return null;
    });
    mobileChannel = AndroidChannel(ch);
    addTearDown(() {
      mobileChannel = saved;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, null);
    });
    voice.startResult = VoiceStart.denied;
    await tester.pumpWidget(layer());
    final g = await press(tester);
    await g.up();
    await tester.pump();
    expect(find.text('需要麦克风和语音识别权限'), findsOneWidget);
    await tester.tap(find.byKey(const Key('voice-settings')));
    await tester.pump();
    expect(got, ['openSettings']);
  });
```
（补 `mobile_channel`、`android_channel` 的 import；`MethodChannel` 文件里已经有 `services`。）

- [ ] **Step 2: 跑，看它失败**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/voice_input_test.dart test/embed/voice_button_test.dart; git checkout gui/pubspec.lock`
Expected: FAIL（没有 `VoiceStart.noResponse`、`voiceNoResponse`；安卓上今天没有 `voice-hold`）

- [ ] **Step 3: 实现 Dart**

- `voice_input.dart`：`start` 的 `switch` 加 `'noresponse' => VoiceStart.noResponse`。
- `voice_button.dart`：`_ios` 换成 `bool get _touch => touchPlatform(defaultTargetPlatform)`，用在 `:276`、`:332`（触感）、`:554`（「去设置」出不出现）、`:576`（`去设置`：`_touch ? mobileChannel.openSettings() : openVoiceSettings(…)`）；`:449` 的语言提示保持只在 iOS（还用 `defaultTargetPlatform == TargetPlatform.iOS`）。`start` 的 `switch` 加 `VoiceStart.noResponse` → `_pressed = false; _setHint(voiceNoResponse); _end(null);`，没有 settings。`_life`（`:100-106`）给 `voiceNoResponse` 4 s（和 `linuxVoiceUnavailable` 一样长）。
- `composer_panel.dart:892`：`defaultTargetPlatform == TargetPlatform.iOS` → `touchPlatform(defaultTargetPlatform)`。

- [ ] **Step 4: 实现 Kotlin**

- 识别器：Task 9 记下「用设备上的」就 `createOnDeviceSpeechRecognizer`，否则 `createSpeechRecognizer`（默认的）。每次按住一个新对象，带代号；回调先比代号，旧的一概不理。
- intent：`speechIntent()` 加 `EXTRA_PARTIAL_RESULTS = true`、`EXTRA_BIASING_STRINGS = hotwords`（有就加）、`EXTRA_SEGMENTED_SESSION = EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS`、`EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS = 2000`（`Int`，不是 `Long`：36 的识别器拒 `Long`）。
- 分段：`onSegmentResults` 把这段接到累计文字后面，发 `partial`；`onPartialResults` 发「累计 + 这段的半句」；`onEndOfSegmentedSession` → 发 `timing`、`final`。识别器不支持分段（不回 `onSegmentResults`、直接 `onResults`；或者 `error 6/7` 而手还按着）：把这段接上，马上同一个识别器再 `startListening` 下一段；`stop` 之后的那个 `onResults` / 错误才发 `final`。
- `stop`：`stopListening`；`cancel`：`cancel` + `destroy`，不发 `final`。错误：手还按着时的 `12`、`13` 和其他码（6/7 的接续除外）→ `error {code: 'failed'}`；松手之后的 → `final`（有多少字给多少）。
- 调试钩子 `silent`：`start` 不调 `startListening`，于是 3 s 后回 `noresponse`（Task 11 用它验第 5 条）。
- 每次按住一行 `Log.i("rapp", "speech start: …")`、结束一行 `speech end: …`（只写回复和事件名，不写识别出的字）。

- [ ] **Step 5: 跑，看它通过**

Run: Step 2 的命令，加 `test/embed/composer_panel_test.dart`（`:892` 改了，那边照常过）和 `~/development/flutter/bin/flutter analyze`；`scripts/build-android.sh debug` 过。
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add gui/android/app/src/main/kotlin/com/rapphub/rapp/SpeechHost.kt gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt gui/lib/embed/voice_input.dart gui/lib/embed/voice_button.dart gui/lib/embed/composer_panel.dart gui/test/embed/voice_input_test.dart gui/test/embed/voice_button_test.dart
git commit -m "feat(android): 按住说话：分段连续识别，3 秒没回应就记下不能用"
```

- [ ] **Step 7: 规格跟着做出来的改（§15.3）**

只改下面这几行，别的不动（行号是 `b6d14e37` 时的，先用 `/usr/bin/grep -n` 找到再改）：

1. §6.4 表（`:303`）`publishDownload` 那行的说明改成：「把一个文件经 MediaStore 放进系统「下载/rApp/」，返回发布后的路径（`/storage/emulated/0/Download/rApp/<名字>`，重名由 MediaStore 起成 `名字 (1).扩展名`）；失败时文件留在落脚处，那一行照样能打开、分享」。
2. §6.4 表（`:309`）事件 `memoryWarning` 那行改成：「`onTrimMemory` 的 level 是 `RUNNING_CRITICAL`（15）或不小于 `BACKGROUND`（40），以及 `onLowMemory`；`UI_HIDDEN`（20）不算（API 34 起系统只发 `UI_HIDDEN` 和 `BACKGROUND`，`UI_HIDDEN` 只是界面看不见了）」。
3. §6.5 代码块（`:326`、`:328`）：注释 `// systemOpen：等安卓的打开文件、分享通道接上再开` 改成 `// systemOpen：打开文件夹交给系统（iOS 分享面板 / 安卓分享），P2 接上；fileActions：收到的文件那一行有「打开」「分享」；sharesDataRoot：数据根里有身份密钥，安卓上不给「打开数据目录」`；android 那行改成 `'android' => const PlatformCaps(hubInProcess: true, systemOpen: true, secretStore: SecretStore.keystore, systemLinks: true, opensFolders: true, fileActions: true, sharesDataRoot: false),`。
4. §6.5（`:331`）那段改成：「`systemOpen` 只有两处用：`main_window.dart` 的 `_openFolder` 和 `data_section.dart` 的 `openFolderDefault`，P2 起都走 `mobileChannel.share`；`term_stage.dart:50`、`local_section.dart:43` 用的是 `systemLinks`。安卓 P2 接上分享通道后开了这一位。（P0 结果 §3）」
5. §6.6 表（`:354`）日志那行的第三格改成：「日志页「打开文件夹」把整个日志文件夹打成 zip 分享出去（和 iPad 一样，没有另起「分享」按钮）」。
6. §14.4（`:615`）验收句改成：「验收：每项在模拟器上走一遍。语音：P0 结果里两个镜像都判不能用（34 第 3 条、36 第 4 条），验判词和「按钮不出现」；「能用」那一支在 36 上用调试钩子（只在调试包里起作用）走识别和第 5 条的 3 s，真的「能用」留到实机（§14.6 第 5 条）。」

Run: `git diff --stat docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md`
Expected: 只有这一个文件，改动在上面这几处。

```bash
git add docs/superpowers/specs/2026-11-27-rapp-android-tablet-design.md
git commit -m "docs(spec): 安卓 P2 按做出来的改规格"
```

### Task 11: 模拟器验收（34、36）

**Files:**
- Modify: `tasks/todo.md`（「安卓平板」一节记结果、划掉本计划做掉的小事、记下推迟到 P3 的一件）

**Interfaces:**
- Consumes: Task 1–10 的全部
- Produces: 验收记录；待办里一行「P2 验收过，未合」；不合并

每台模拟器从卸载开始（`"$adb" -s emulator-NNNN uninstall com.rapphub.rapp`），`scripts/build-android.sh debug` 的同一个包（脚本打印 `exports: 10 rapp_* (5 hub, 5 session)`）。另一台 AVD 上开一个「计算器」单应用会话当占位，整个验收期间不关（Mac 在最后一个会话结束 10 s 后锁屏）；Mac 锁了就 BLOCKED，停下报告，不输密码。证据（截图、命令输出）只放 scratchpad；带 relay、密钥的东西不留。接入照 P1b Task 11 第 1–3 项（relay 和密钥的注入命令照抄在表下）。

- [ ] **Step 1: 逐项走（34 和 36 各一遍，第 14–16 项按表里写的分台）**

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
| 12 | 端口共享，后台：`input keyevent HOME`，等 2 s，`"$adb" -s … shell "printf 'GET / HTTP/1.0\r\n\r\n' \| timeout 5 toybox nc 127.0.0.1 N"` | 5 s 内没有 HTTP 字节回来（输出为空，或 `timeout` 到点退出，都算过）。后台时监听口照样开着（`ports.rs:73`），连接可能被内核接下、socket 表里有 `01` / `08` 的行，这是正常的：不看 socket 状态。验完回前台、`rapp unshare 18765`，停掉 http.server |
| 13 | 语音：34 和 36 上看 Task 9 的判词，再看台上有没有按住说话的按钮 | 34：第 3 条、无按钮；36：第 4 条、无按钮 |
| 14 | 语音，只在 36：`run-as … sh -c 'echo use-default > files/rapp-speech-test'`，重开；按住说话 2 s（`input swipe x y x y 2000`）；`release-early`：再按住 1 s 松开 | 有按钮；logcat 里 `speech start: ok`（`onReadyForSpeech` 或 `onBeginningOfSpeech` 到了），之后 `level` 事件，结束时 `final` 或 `error failed`（模拟器上没有中文模型，12/13 也算过，记下是哪个）；`release-early` 那次回 `cancelled`（或 1 s 内已回 `ok`、随后正常结束，记下是哪种），没有 `rapp-speech-dead` |
| 15 | 语音第 5 条，只在 36：把钩子改成 `silent`，重开；按住 4 s | 3 s 左右出现「这台设备的语音识别没有回应，请用输入法上的语音键」；`run-as … ls files/rapp-speech-dead` 在；松手后 logcat 里这次按住只有一个回复（没有迟到的 `ok`）；删掉钩子文件、重开 → 判词「dead」、没有按钮。验完 `pm clear` 或卸载重装 |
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
2. 跑 Global Constraints 里的整套 Mac 门禁。
3. `tasks/todo.md`「安卓平板」：
   - 加一行「P2 验收过，未合（等 P1a、P1b 进 main）。feat/android-p2 @ <`git rev-parse --short HEAD`>。模拟器 34、36 验收结果：…」，第 5、13、14 项各写实际看到的。
   - 整支审查小事里划掉本计划做掉的：`kill()` 的 `catchError`、`quiet.rs` 完整文字、日志第一页在后台被拒要点 ⟳、`_first(quiet)` 没测、`AssertUnwindSafe` 说明、空闲关闭 / ack 后关闭的补测（空闲关闭 P1 已有，ack 后关闭 Task 1 补上）。
   - 「会话的回调还是 `NativeCallable.listener` … P2 传文件前改走和 hub 一样的 Dart 端口」那一条不划，改成：「会话回调改走 Dart 端口推迟到 P3（只在调试热重启时会中止；引擎缓存着，正式使用碰不到；规格 §6.2 不变，到时只在 `android-ffi` 里做，不动 `hub-ffi`）」。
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
- 记一句：语音的调试钩子 `files/rapp-speech-test`（`use-default` / `silent`）只在调试包里起作用（`FLAG_DEBUGGABLE`），正式包里没有这个功能；实机上要验真的「能用」，别放这个文件。
- 平板能连上时不装包（用户没空）；只在待办里写「下一次装包带上 P2」。

- [ ] **Step 2: 提交**

```bash
git add tasks/todo.md
git commit -m "docs(todo): 安卓 P2 实机清单"
```

## 已定（规格在 Task 10 第 7 步跟着改）

- §14.4 的语音验收：P0 结果里两个镜像都判不能用（34 第 3 条、36 第 4 条）。本计划按判词验，「能用」那一支用调试钩子在 36 上走（Task 11 第 14、15 项），真的「能用」留到实机（Task 12）。
- 日志导出沿用 iPad 的「打开文件夹」按钮（按下就是打成 zip 分享），不另起一个叫「分享」的按钮（§6.6）。
- 「打开数据目录」在安卓上不出现（数据根里有身份密钥，§12）；iPad 上照旧。用单独的 `sharesDataRoot`，因为安卓上 `opensFolders` 要是 true。
- `publishDownload` 回发布后的路径，不回 content 地址（§6.4）；内存警告的 level 是 `==15 || >=40 || onLowMemory`（§6.4）；`systemOpen` 的说明和用法（§6.5）。
- 会话回调改走 Dart 端口：推迟到 P3（Task 11 写进待办），规格 §6.2 不变。

## Self-review（写完后自查，已就地改过）

- 规格覆盖：§8.5 → Task 3；§8.6 选 → Task 4，收 / 发布 / 打开 / 分享 / 显示位置 → Task 2、5；§6.6 日志「分享」→ Task 2；§6.4 `rapp/unlock`、§9.3 口令 → Task 7；§10 端口共享 → 代码已在 hub-ffi（`map_ports`），Task 11 第 11、12 项验前台能用、后台没有数据回来；§11 第 1–4 条和第 5 条的落盘判定 → Task 9，识别中、权限、第 5 条的 3 s → Task 10；§9.3、§6.3 内存 → Task 8；§6.4 的 `<queries>`、`RECORD_AUDIO` → Task 9；§14.4 验收 → Task 11；§14.6 第 5、13 条 → Task 12；和规格字面不一样的五处 → Task 10 第 7 步。`installApk`、`canInstall`、`REQUEST_INSTALL_PACKAGES` 是 P3，不在这里。
- todo「安卓平板」里属于本计划文件的小事：Task 1（`catchError`、`AssertUnwindSafe`、ack 后关闭的补测；空闲关闭 P1 已有）、Task 6（三条）。会话回调改走 Dart 端口推迟到 P3（Task 11 改待办那一条）。被捕获的 panic 不记日志要先定日志往哪写，不在本计划。
- `Platform.isAndroid`：没有新加。安卓的差别由 `main_android.dart`（`AndroidSessionHost(root, channel)`、`voice:`）和能力位（`fileActions`、`sharesDataRoot`、`SecretStore.keystore`、`systemOpen`、`opensFolders`）决定；语音按钮和输入块的 iOS 判断改成 `touchPlatform`。
- 类型一致：`FakeNative.closeError`（Task 1）；`MobileChannel.share` / `openFile`、`AndroidChannel.showDownloads`、`PlatformCaps.fileActions` / `sharesDataRoot`（Task 2）；`clipboardRead` / `clipboardWrite`、`AndroidSessionHost(root, channel)`（Task 3）；`pickFiles`（Task 4）；`SessionHost.landed`、`LinuxTransfers(required landed:)`、`publishDownload`、`MainState.openTransfer` / `shareTransfer`、key `open-N` / `share-N`（Task 5）；`SecretStore.keystore`、`secretStoreName`（Task 7）；`memoryWarns`（Task 8）；`voiceAvailable`、`mainMobile(voice:)`（Task 9）；`VoiceStart.noResponse`、`voiceNoResponse`（Task 10）。各任务里写法一致。导出数全程是 10。
- 测试：每条新测试写出了准备、动作和断言；名字、假对象（`FakeNative`、`FakeHost`、`Fake`、`MemoryUnlockStore`、`FakeVoice`）、帮手（`env`、`show`、`boot`、`layer`、`press`、`iosTest`）都对过代码。今天就过的补测在各任务里写明了。
- 秘密：relay、密钥只走管道（Task 11 表下）；平板序号不出现（Task 12 不装包）；验口令用测试口令；计划里不写任何地址、密钥、序号。
- 比例：代码块是接口、测试和命令；Kotlin 和 Dart 的函数体留给实施者，只写死了规格定的值（语言前缀、静音 2000 的 `Int`、3 s、10 s、文件名、提示文字）。
