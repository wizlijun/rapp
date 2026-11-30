# Android wx offline ASR (validation build) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `RAPP_SPEECH=wx scripts/build-android.sh` builds an Android APK whose hold-to-talk voice button recognises Chinese offline with the WeChat model (downloaded in the app on first press), while the default build stays exactly as today.

**Architecture:** A separate cdylib `librapp_speech_wx.so` (new crate `rust/android-speech-wx`, JNI shaped like voicekey's `android/rust/src/lib.rs`, built with `+dotprod`) wraps `rapp-speech-wx`'s `Session`. Kotlin gets two source dirs picked by a Gradle property: `src/system` (hands the channel to the untouched `SpeechHost`) and `src/wx` (`SpeechHostWx` + voicekey's `Recorder` + voicekey's `WtOffline` download, adapted). The build script adds the second Rust build, the Gradle/Dart switches, a separate output name, and guards so the official APK can never carry wx.

**Tech Stack:** Rust (`jni` 0.21, `std::thread` + `mpsc`), Kotlin (AudioRecord, HttpURLConnection), Gradle Kotlin DSL, bash, Dart/Flutter.

**Spec:** `docs/superpowers/specs/2026-11-30-rapp-android-wx-asr-design.md`

**voicekey reference copy (read-only, never committed):** `/private/tmp/claude-501/-Users-bruce-git-rapp/e8c16ab1-bb63-4517-8eef-707cc91367ec/scratchpad/vk/src` — files: `android/rust/src/lib.rs`, `android/app/src/main/java/j3/voicekey/{Recorder,WtOffline,Native}.kt`, `crates/core/src/audio.rs` (`to_i16`, level). Commit `65bb5cff8929b84e45b0dc31d04d105e7c36e64c`.

## Global Constraints

- Worktree `/Users/bruce/git/rapp/.worktrees/android-wx`, branch `feat/android-wx`. Never touch the main checkout.
- Default build (`RAPP_SPEECH` unset or anything but `wx`) behaves exactly as today: `SpeechHost.kt` is not edited; no wx Kotlin class, no `librapp_speech_wx.so` in its APK; `engine` stays `notImplemented`.
- The model and dictionary never go in the repo, an APK or a release. The app downloads them at run time from `pack::URL`.
- Copied voicekey code starts with: `// Adapted from voicekey (https://github.com/J3n5en/voicekey), <path> at commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License, Version 2.0 (licenses/voicekey-APACHE-2.0.txt).` plus one line on what was changed.
- Kotlin package `com.rapphub.rapp`; JNI class `com.rapphub.rapp.WxNative`; library name `rapp_speech_wx`.
- `engine` reply in wx: `{name: "wx", final_wait_ms: 5100, denied: "需要麦克风权限", unavailable: <text>}`; texts: no dotprod 「这台手机跑不了离线语音模型」, library load failed 「离线语音模型加载失败」, otherwise 「离线语音模型没准备好，连上网再按一次」.
- Model dir `filesDir/wx-asr`; download temp `filesDir/wx-asr.part`.
- Event kinds: PARTIAL=0, FINAL=1, ERROR=2.
- Kotlin final grace 5 s (`FINAL_GRACE_MS = 5_000L`); Dart waits 5.1 s.
- Logs go to logcat tag `rapp`, lines start `voice wx: `.
- wx APK output `dist/wx/rapp-<版本>-wx-android-arm64.apk`; same versionName/versionCode as pubspec.
- Tools: `export PATH="$HOME/.cargo/bin:$PATH"`; flutter `~/development/flutter/bin/flutter`, run from `gui/`; revert `gui/pubspec.lock` if it changes; `/usr/bin/grep`, never bare `grep`.
- Device: only `-s emulator-5562`. Never `adb devices`, never install on a real device.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. No version bumps, tags or pushes.

## Review Focus

1. Press, release, press again fast while the previous final is still decoding: the second press must not receive the first press's PARTIAL/FINAL (Kotlin drops events whose `gen` is stale). Covered in Task 3 Step 4 (emulator) and Task 1's worker tests (events stop after the channel closes).
2. Press while the model is downloading or loading: `start` replies `preparing`, no crash, no second download. Task 3.
3. Download interrupted (network drop, wrong MD5): `.part` deleted, next press re-downloads; a half-unpacked dir never counts as ready (`pack::unpack` renames atomically). Task 3.
4. A phone without dotprod: library never loaded, hint shown. Task 3 debug hook `nodotprod`.
5. Default build picking up a stale `librapp_speech_wx.so` from an earlier wx build in `jniLibs`. Task 4 guard + check.

---

### Task 1: Rust JNI crate `rapp-android-speech-wx`

**Files:**
- Modify: `rust/speech-wx/Cargo.toml` (features), `rust/speech-wx/src/lib.rs:18` (`#[cfg(feature = "tool")]` on `pack` → `"pack"`)
- Create: `rust/android-speech-wx/Cargo.toml`, `rust/android-speech-wx/src/lib.rs`
- Modify: `rust/Cargo.toml` (add `"android-speech-wx"` to members), `rust/Cargo.lock` (dependency additions only)

**Interfaces:**
- Produces (JNI on `com.rapphub.rapp.WxNative`, all `extern "system"`, every body in `catch_unwind`):
  - `prepare(dir: String): String?` — load the model (cached per dir, like voicekey `wtlocal::load`'s `CACHE`), null on success else reason
  - `start(dir: String, listener: WxNative.Listener): Long` — 0 on failure
  - `push(h: Long, pcm: FloatArray, n: Int)`
  - `finish(h: Long)`
  - `free(h: Long)`
  - `ready(dir: String): Boolean` — `dir` is a directory
  - `unpack(apk: String, dir: String): String?` — `pack::unpack`, null on success
  - `info(): String` — `"{URL}\n{SIZE}\n{MD5}"` from `pack`
  - Listener method `onEvent(int, String)` signature `(ILjava/lang/String;)V`
- `JNI_OnLoad` stores the `JavaVM` in a `OnceLock`, returns `JNI_VERSION_1_6`.

- [ ] **Step 1: Split the feature.** In `rust/speech-wx/Cargo.toml`: `pack = ["dep:zip"]`, `tool = ["pack", "dep:hound"]`; gate `pub mod pack` on `feature = "pack"`. Run `cargo build -p rapp-speech-wx --features tool --bin wxasr` and `cargo test -p rapp-speech-wx` — both pass.

- [ ] **Step 2: Write the failing worker tests** in `rust/android-speech-wx/src/lib.rs` (`#[cfg(test)]`). The worker is generic so it tests without a model:

```rust
trait Recognizer: Send + 'static {
    fn push(&mut self, pcm: &[i16]);
    fn partial(&mut self) -> Option<String>;
    fn finish(self) -> String;
}
fn run<R: Recognizer>(r: R, audio: mpsc::Receiver<Vec<i16>>, emit: impl FnMut(i32, &str));
fn to_i16(s: f32) -> i16; // voicekey crates/core/src/audio.rs, unchanged
```

Tests (a `Fake` recognizer records pushes, returns a scripted partial once, finish returns the concatenated sample count as text):
  - `to_i16_clamps`: `to_i16(2.0) == 32767`, `to_i16(-2.0) == -32767`, `to_i16(0.0) == 0`.
  - `run_emits_partials_then_one_final`: send two chunks, drop the sender; emitted == `[(0, "p"), (1, "<n>")]`, the final last and exactly once.
  - `run_drains_queued_chunks_before_partial`: three chunks queued before `run` starts → `push` called three times before the first `partial` call (voicekey's `try_recv` drain).
  - `run_final_when_no_audio`: sender dropped at once → exactly `[(1, "0")]`.

- [ ] **Step 3: Run** `cd rust && cargo test -p rapp-android-speech-wx` — FAIL (no crate / not implemented).

- [ ] **Step 4: Implement.** `Cargo.toml`: package `rapp-android-speech-wx`, `[lib] name = "rapp_speech_wx"`, `crate-type = ["cdylib", "rlib"]` (rlib so `cargo test` links), deps under `[target.'cfg(not(windows))'.dependencies]`: `rapp-speech-wx = { path = "../speech-wx", features = ["pack"] }`, `jni = "0.21"`, `anyhow.workspace = true`. `lib.rs` starts with `#![cfg(not(windows))]` and the voicekey header (source `android/rust/src/lib.rs`, "kept only the wetypeoffline path; std thread instead of tokio; JNI names for rapp"). `impl Recognizer for rapp_speech_wx::Session`. `start` spawns `std::thread::Builder::new().name("rapp-wx")` running `run`; the handle is `Box<Mutex<Option<mpsc::Sender<Vec<i16>>>>>` (voicekey's `Session(Mutex<Option<(tx, framer)>>)` minus the framer — audio already arrives at 16 kHz); `finish` takes the sender; `free` = finish + drop the box. Callback = voicekey's `Sink::emit` (attach as daemon, call `onEvent`, clear any exception). Load errors in the thread → `emit(2, reason)`.

- [ ] **Step 5: Run** `cargo test -p rapp-android-speech-wx` — PASS; `cargo clippy --workspace --all-targets -- -D warnings` — clean; `cargo test --workspace --no-fail-fast` — PASS.

- [ ] **Step 6: Cross-build check** `cd rust && CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C target-feature=+dotprod" cargo ndk -t arm64-v8a -P 34 build --release -p rapp-android-speech-wx` (with `ANDROID_NDK_HOME=$HOME/Library/Android/sdk/ndk/28.2.13676358`); `llvm-nm -D --defined-only` shows exactly the 8 `Java_com_rapphub_rapp_WxNative_*` plus `JNI_OnLoad`; `llvm-objdump -d … | /usr/bin/grep -c sdot` > 0.

- [ ] **Step 7: Commit** `feat(rust): android-speech-wx JNI crate after voicekey's Android lib`.

### Task 2: Kotlin engine split and wx engine

**Files:**
- Modify: `gui/android/app/build.gradle.kts` (source dir switch)
- Create: `gui/android/app/src/main/kotlin/com/rapphub/rapp/Speech.kt`
- Create: `gui/android/app/src/system/kotlin/com/rapphub/rapp/SpeechSelect.kt`
- Create: `gui/android/app/src/wx/kotlin/com/rapphub/rapp/{SpeechSelect,SpeechHostWx,WxNative,WxRecorder,WxDownload}.kt`
- Modify: `RappApplication.kt:41,51` (type `Speech`, call `speechHost(...)`); `MainActivity.kt` unchanged in behaviour.

**Interfaces:**
- Consumes: Task 1's JNI functions.
- Produces:
  - `interface Speech { fun attach(a: Activity); fun detach(a: Activity); fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray); fun interrupt() }` in `src/main`.
  - `fun speechHost(app: Application, messenger: BinaryMessenger, host: AndroidHost): Speech` — top-level in each `SpeechSelect.kt`. The system one wraps `SpeechHost` in an `object : Speech` that forwards the four calls (`SpeechHost.kt` is not edited).
  - `object WxNative` — `init { System.loadLibrary("rapp_speech_wx") }` is NOT used; `SpeechHostWx` calls `System.loadLibrary` itself after the dotprod check. `interface Listener { fun onEvent(kind: Int, text: String) }`.
  - `fun hasAsimddp(cpuinfo: String): Boolean` in `SpeechHostWx.kt` — true when any `Features` line's whitespace-split tokens contain `asimddp`.
  - `class WxRecorder(onPcm: (FloatArray, Int) -> Unit, onLevel: (Float) -> Unit)` — voicekey `Recorder.kt` adapted: thread name `rapp-mic`, `stop()`, throws on init failure; its silence detection only logs `voice wx: recording is all zeros`.
  - `object WxDownload { fun start(app: Context, done: (String?) -> Unit): Boolean }` — voicekey `WtOffline.install()` adapted: `false` if already running; writes `wx-asr.part`, MD5 check, `WxNative.unpack(part, dir)`, deletes `.part` in every case; `done(null)` or `done(reason)` on its own thread; drops Compose state and the progress field.

- [ ] **Step 1: Gradle switch.** In `android {}`: `val speech = (project.findProperty("rapp.speech") as String?) ?: "system"`; `sourceSets["main"].kotlin.srcDir(if (speech == "wx") "src/wx/kotlin" else "src/system/kotlin")`. Gradle property name exactly `rapp.speech`.

- [ ] **Step 2: `Speech`, system `SpeechSelect`, `RappApplication`.** Build `cd gui && ~/development/flutter/bin/flutter build apk --debug --target-platform android-arm64` — succeeds; revert `pubspec.lock`.

- [ ] **Step 3: wx files.** `SpeechHostWx` behaviour is spec §5.3 ("`SpeechHostWx` 的行为"); its permission handling is `SpeechHost.start`'s block copied (same `MIC_ASKED` file name `rapp-mic-asked`, request code, replies `asked`/`denied`). Values to use:
  - `available` → `true`. `engine` → check dotprod (debug builds: file `filesDir/rapp-speech-test` containing `nodotprod` forces false, like `SpeechHost`'s `silent`), then `System.loadLibrary("rapp_speech_wx")` in try/catch (`UnsatisfiedLinkError` → library-failed text), then if `WxNative.ready(dir)` queue `prepare` on the single-thread executor; reply the map from Global Constraints.
  - `start`: cancel the previous press (reply `cancelled`); not usable → `unavailable`; permission; model dir missing → `WxDownload.start` (log `voice wx: downloading <SIZE> bytes`), reply `preparing`; download or load running → `preparing`; last download/load failed and nothing running → retry it, reply `preparing`; else `WxNative.start` + `WxRecorder`, reply `ok`. Recorder init failure → `unavailable`.
  - Events: hop to the main `Handler`, drop when `gen` is stale; PARTIAL → `partial {text}`; FINAL → `timing {first_partial_ms, final_ms}` then `final {text}` (formats as `SpeechHost.finish`); ERROR → `error {code:"failed"}` and log the reason. `level` → `{value: Double}` from the recorder.
  - `stop`: before `ok` = cancel; stop the recorder, `WxNative.finish`, post `FINAL_GRACE_MS` fallback emitting the last partial as final. Log `voice wx: %.1fs of audio, final decoded in %dms` on FINAL.
  - `cancel` / `interrupt`: stop the recorder, `WxNative.free`, no final; `interrupt` emits `error {code:"interrupted"}` when live and ok, keeps a stopped press (as `SpeechHost.interrupt`).
  - Load done log `voice wx: model loaded in <N>ms`, failure `voice wx: load failed: <reason>`; download done `voice wx: model ready in <N>s`, failure `voice wx: download failed: <reason>`.
  - `free` the handle after FINAL or grace, exactly once per press.

- [ ] **Step 4: Compile the wx variant** `cd gui && ~/development/flutter/bin/flutter build apk --debug --target-platform android-arm64 --android-project-arg rapp.speech=wx` — succeeds (no `.so` yet is fine for compiling); revert `pubspec.lock`.

- [ ] **Step 5: Commit** `feat(android): wx speech engine (voicekey recorder + download) behind rapp.speech`.

### Task 3: Build script, guards, Dart switch, emulator run

**Files:**
- Modify: `scripts/build-android.sh`, `scripts/lib/release.sh` (new `apk_no_wx_check`), `scripts/package-macos.sh` (call it), `scripts/test-package.sh` (tests)
- Modify: `gui/lib/android_voice.dart`, `gui/lib/main_android.dart`
- Test: `gui/test/android_voice_test.dart` (create, or extend if one exists)

**Interfaces:**
- Consumes: Task 1 crate, Task 2 Gradle property `rapp.speech`.
- Produces: `apk_no_wx_check <apk>` — fails (message 「APK 里有微信离线语音，不能发」) when `unzip -l` lists `lib/arm64-v8a/librapp_speech_wx.so` or `unzip -l` fails; `const androidWxLanguageHint = '用的是离线语音模型，只认中文';` `VoiceInput androidVoiceInput({bool wx = false})`; `const androidSpeechWx = String.fromEnvironment('RAPP_SPEECH') == 'wx';`.

- [ ] **Step 1: Failing tests.**
  - `scripts/test-package.sh`: build two real zips in `$T/apk` with `zip`: one containing `lib/arm64-v8a/librapp_android.so` → `check "apk without wx passes" apk_no_wx_check …`; one also containing `lib/arm64-v8a/librapp_speech_wx.so` → `check "apk with wx refused" not apk_no_wx_check …`; `printf x` file → `not`. Plus `check "package-macos refuses a wx apk" …` that `/usr/bin/grep -q apk_no_wx_check scripts/package-macos.sh` inside the `APK_ARG` guard (the existing `apk_checks_guarded` covers placement).
  - Dart: `androidVoiceInput().languageHint == androidVoiceLanguageHint`; `androidVoiceInput(wx: true).languageHint == androidWxLanguageHint`; `androidVoiceInput(wx: true).finalWait == const Duration(milliseconds: 5100)`.
  Run `scripts/test-package.sh` and `cd gui && flutter test test/android_voice_test.dart` — FAIL.

- [ ] **Step 2: Implement.**
  - `release.sh`/`package-macos.sh`: `apk_no_wx_check "$APK_STASH" || exit 1` right after `apk_asset_check`.
  - Dart: `main_android.dart` passes `androidVoiceInput(wx: androidSpeechWx)` and `update: androidSpeechWx ? null : (data, paths, log) => AndroidUpdate(...)`.
  - `build-android.sh`: `wx=0; [ "${RAPP_SPEECH:-}" = wx ] && wx=1`. Always `rm -f "$dst/librapp_speech_wx.so"` before the flutter build. When wx: second `cargo ndk … -p rapp-android-speech-wx` with `CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C target-feature=+dotprod"` only on that command; copy `librapp_speech_wx.so`; check exports exactly 8 `Java_com_rapphub_rapp_WxNative_` + `JNI_OnLoad`, `sdot` count > 0, LOAD 0x4000; flutter gets `--android-project-arg rapp.speech=wx --dart-define=RAPP_SPEECH=wx`. After the build: not wx → `unzip -l "$apk"` must not list `librapp_speech_wx.so`, and `"$bt/dexdump" "$apk"` (or `apkanalyzer dex packages`) must not mention `WxNative` or `SpeechHostWx`; wx → the APK must list it. Release + wx: output `dist/wx/rapp-$ver-wx-android-arm64.apk` instead of `dist/rapp-…`. Print `speech: wx` / `speech: system`.
  - Run Step 1's tests — PASS.

- [ ] **Step 3: Builds.** `scripts/build-android.sh debug` → default checks pass, prints `speech: system`. `RAPP_SPEECH=wx scripts/build-android.sh debug` → wx checks pass. Revert `pubspec.lock` if needed.

- [ ] **Step 4: Emulator run** on `emulator-5562` (debug wx APK; uninstall first if signatures differ: `adb -s emulator-5562 uninstall com.rapphub.rapp` only on the emulator). `adb -s emulator-5562 logcat -s rapp` while doing spec §6 items 1–5:
  1. first press → hint 「正在准备语音识别，请稍后再试」, log `voice wx: downloading`; then `model ready` and `model loaded`;
  2. press, speak Chinese (Mac mic) → partials then final; log `final decoded in`;
  3. cancel mid-press → no text;
  4. five quick presses → no stale text, no error lines;
  5. 「全局设置」 has no 「版本与升级」;
  6. `echo nodotprod > filesDir/rapp-speech-test` via `adb -s emulator-5562 shell run-as com.rapphub.rapp sh -c '…'`, force-stop, relaunch, press → 「这台手机跑不了离线语音模型」; remove the file.
  If the emulator cannot reach the WeChat CDN, record it and push nothing; report BLOCKED with the log line.

- [ ] **Step 5: Gates** `cargo test --workspace --no-fail-fast`, clippy `-D warnings`, `flutter analyze`, `flutter test` — all pass.

- [ ] **Step 6: todo.** `tasks/todo.md`: replace the line 「微信离线语音的安卓版：先不做…」 with one pointing to the spec and saying how to build (`RAPP_SPEECH=wx scripts/build-android.sh release`, output path, model downloads on first press, auto-update off); add a section 「安卓微信版实机检查」: real-phone speed (first partial, final decode), heat, memory, a phone without dotprod, install over the official build keeps devices and settings.

- [ ] **Step 7: Commit** `feat(android): RAPP_SPEECH=wx build switch, wx-free guards for the official APK`.
