# 会话资源第 3 段：查看页、在远端打开、资源页 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A file a terminal session handed over can be read well on a phone, opened on the Mac it is on when it is big, and found again later on one page.

**Architecture:** The get path (`rapp_conn::res::fetch`, used by service and hub) also brings what a document refers to. A new device op `res_open` passes the same check as a read and lets `rapp-host open-file` open the file. The app gets a viewer page on iOS/Android (own Markdown renderer over the `markdown` parser, a native web view for HTML), a three-way question for big files, a count on the phone's cards, and a page over `files/from/`.

**Tech Stack:** Rust (tokio, serde_json), Swift (AppKit, WebKit), Kotlin (android.webkit), Dart/Flutter, pub package `markdown`.

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §4, §6, §10 part 3, §14, §16

## Global Constraints

- 不改版本号，不打 tag，不推送，不发版。
- 不读出也不打印 `local/ipc.token`、`~/.ssh`、`~/.rapp` 的内容。
- 文件内容、终端里的文字、路径不进运行日志和访问记录。路径只进 `res-log`。
- All reads of a handed-over file go through `rust/service/src/res/local.rs::open` / `check.rs::may_read`. No second check.
- Wire changes are additive: an older device answers `unknown op` or ignores the field, and the app then shows no new button. New fields are left out of the wire when unset.
- New code compiles on macOS, Linux, Windows, iOS and Android. Nothing new inside `cfg(windows)`.
- UI texts are Chinese, short, in the words of the app; tokens only (`RappTokens`), phone taps at least `phoneTap` high.
- Comments say what the code cannot: follow the density and style of the file.
- Shared Mac: `nice -n 19` for builds and tests, one at a time. Flutter is `~/development/flutter/bin/flutter`.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A document that refers outside its directory (`../../.ssh/id_rsa`, an absolute path, a link that leads out): never listed, never asked for, never shown. (Task 1, Task 6)
2. The other device goes offline between the document and its pictures: the document still opens, with missing pictures. (Task 1)
3. A huge or odd text (one 2 MB line, invalid UTF-8, CRLF, a table 30 columns wide): the viewer shows it or hands it to the system, and never freezes or overflows. (Task 5)
4. 「在远端打开」 on a `.command`, or on a file whose default app is Terminal: nothing runs, and the person is told. (Task 2)
5. Files in `files/from/` vanish or are being written while the page lists, deletes or clears: no exception reaches the person, and no running transfer is broken. (Task 7)

---

### Task 1: What a document refers to comes with it

**Files:**
- Create: `rust/conn/src/res/refs.rs` (move `refs`, `until`, `markdown_target`, `relative`, their constants and tests from `rust/cli/src/res.rs`)
- Modify: `rust/conn/src/res/mod.rs`, `rust/conn/src/res/fetch.rs`, `rust/cli/src/res.rs`, `rust/service/src/res/{local,fetch}.rs`, `rust/hub/src/res.rs`
- Test: unit tests beside the code; `rust/testkit/tests/res.rs`

**Interfaces:**
- Produces: `rapp_conn::res::refs::refs(file: &Path) -> Vec<PathBuf>` (unchanged behaviour); `rapp_conn::res::refs::named(text: &str, dir: &str) -> Vec<String>`: the source paths a document names by text alone, in or below `dir` (the directory of the document on its own device, `/` or `\\` separated), no `.`/`..` left in them, each once, at most 200; `rapp_conn::res::fetch::fetch_refs(data: &Path, device: &str, giver: &impl Giver, term: &str, path: &str, got: &Path) -> Vec<Value>` giving one trace line per file that moved bytes.
- Produces: `res_get` of service (IPC) and hub takes `"refs": true`. The reply and its fields stay as they are.

- [ ] **Step 1: Failing tests.** In `refs.rs`: `named("![a](img/a.png) [b](../x.md) <img src=\"/etc/passwd\"> ![c](./img/../c.png) ![u](https://h/x.png)", "/t/docs")` is `["/t/docs/img/a.png", "/t/docs/c.png"]`; percent-encoded blanks are decoded as `relative` does; `C:\\t\\docs` gives `C:\\t\\docs\\img\\a.png`. In `testkit/tests/res.rs`: (a) `a.md` with `![](img/p.png)` is only on the screen, got with `ui` and `refs`: both copies are under `files/from/<A>/…` at the same relative place; (b) a reference outside the directory, and one that is a link leading outside, is neither listed nor copied; (c) a get without `refs` copies one file; (d) the device goes away after the document: the reply is still `ok`.
- [ ] **Step 2: Run them, see them fail.** `cd rust && nice -n 19 cargo test -p rapp-conn refs && nice -n 19 cargo test -p rapp-testkit --test res`
- [ ] **Step 3: Move `refs`** and make `rapp res add` use it.
- [ ] **Step 4: The giving side.** In `local::open`, when `ui` and `mark_ok` was true for a `.md`/`.html`: each of `refs(&path)` that `fit`s goes on the list as `Grant { how: How::Screen, ok: false, by: <as screen.rs does>, seen: None }`. A listed one stays as it is.
- [ ] **Step 5: The getting side.** After a get that ended `ok` and not `stale`, with `refs` true, of a `.md`/`.html` of another device: `named` on the copy's text (nothing over 16 MiB is looked through), then each through `fetch` with `ui: true`, 4 at a time, 200 files, 20 MB together (`ask_over` = what is left of it), 15 s together. Any failure is skipped. Each that moved bytes is a `got` line in the trace. A `res_stop` or a gone asker ends it, and the document's own reply stays `ok`.
- [ ] **Step 6: Run all of Step 2 again, plus `cargo test -p rapp-service res`, `-p rapp-hub res`, `-p rapp-cli res`; clippy `-D warnings` on the touched crates.**
- [ ] **Step 7: Commit** `feat(res): 取文档时，它引用的文件一起取`

### Task 2: 在远端打开

**Files:**
- Modify: `Sources/rapp-host/main.swift` and the `HostCommand` parser in `Sources/RappCore` (with its tests), `rust/net/src/msg.rs`, `rust/service/src/{peer,relay_link,workers,ipc}.rs`, `rust/service/src/res/{serve,local,log}.rs`, `rust/hub/src/{lib,res}.rs`
- Create: `rust/service/src/res/there.rs`

**Interfaces:**
- Produces: `Op::ResOpen { term: String, path: String }`, wire `{"op":"res_open","term","path"}`; reply `{"ok":true,"app":"<bundle id>","name":"<app name>"}` or `{"error": …}` with the read refusals, `runnable`, `no app`, `not supported`.
- Produces: `"opens": true` in the `res_list` / `res_ls` reply of a macOS device; left out elsewhere. The hub passes it on in its `res_ls` event as it does `looked`.
- Produces: hub command `{"cmd":"res_open","id","addr"}` → `{"event":"res_open","id","app","name"}`; IPC `{"cmd":"res_open","addr"}` → the device's reply.
- Produces: `rapp-host open-file <path> --json` → `{"app","name"}`, exit 0; `{"error":"no app"|"runnable"}` otherwise.

- [ ] **Step 1: Failing tests.** `msg.rs` round trip. `there.rs`: `runnable(path)` is true for every extension of `_runs` in `gui/lib/term/open_file.dart` (copy the list, and say in a comment at both places that the other must follow), for a file with an execute bit, and false for `a.md`, `a.pdf`, `a.png`. With a fake worker: a handed-over file gives app and name, one not on the list `not handed over`, one in `.ssh` `denied`, a `.command` `runnable` without the worker being started. Swift: the parser takes `open-file /p --json`, and refuses it without a path.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: `rapp-host open-file`.** `NSWorkspace.shared.urlForApplication(toOpen:)`; none: `no app`. Bundle id in `com.apple.Terminal`, `com.googlecode.iterm2`, `com.mitchellh.ghostty`, `com.apple.installer`, `com.apple.ScriptEditor2`, `com.apple.DiskImageMounter`, `com.apple.archiveutility`: `runnable`. Else `open([url], withApplicationAt:, configuration:)`, waiting for its completion, 20 s at most.
- [ ] **Step 4: The service.** `there::open_there(state, term, path, from)` behind `term::allowed`: `local::open(…, ui: true, …)` first (the one check; it also marks the tap), drop the handle, `runnable`, then the worker on the path `open` gave back. `cfg(not(target_os = "macos"))`: `not supported`. The access record has the op and the result only. One trace line, `"op":"open"`, `"ui":true`, `"bytes":0`.
- [ ] **Step 5: `opens` on the list, the hub command, the IPC command.**
- [ ] **Step 6: Run** `swift test`, the Rust tests of net, service, hub, clippy; `cargo check` for the Linux and Windows targets the way the repo's scripts do, if those targets are installed.
- [ ] **Step 7: Commit** `feat(res): 在远端用默认应用打开交出来的文件`

### Task 3: How many files a session handed over

**Files:**
- Modify: `rust/service/src/res/grants.rs`, `rust/service/src/term.rs`, `gui/lib/hub_client.dart` (`TermRow`), `gui/lib/term/files_api.dart`, `gui/lib/phone/{home_model,home_screen,widgets}.dart`
- Create: `gui/lib/phone/files_sheet.dart`

**Interfaces:**
- Produces: a session row of `list_terms` / `watch_terms` (and of the local watch) has `"files": N` when N > 0. N is `Grants::said(term, data) -> usize`: `How::Said` items not under the data root. A watch sends its last list again when a count changed.
- Produces: `TermRow.files` (int, 0 by default), `HomeItem.files`, `TermFile.how` (String, `''` when not told), `TermFile.at` (int?, ms).
- Produces: `Future<void> showFilesSheet(BuildContext context, {required MainState state, required String device, required String term})`.

- [ ] **Step 1: Failing tests.** Rust: `said` counts 2 of `Said, Said, Put, Screen`, and not one under the data root; a watch that had `files` absent sends a line with `"files":1` after `res_add` with no change from the worker. Dart: `TermRow` parses `files`; `buildHome` carries it onto the waiting, error and done items of a terminal; the card shows 「这个会话交出了 3 个文件」 for 3 and nothing for 0; a tap opens the sheet, which lists only `how == 'said'`, newest first, each with name, size and time; a tap on a row opens the file; a list that fails says 「没有取到清单」 with 「再试一次」.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement the count and its wake-up** (a `tokio::sync::watch` or `Notify` in `Grants`, fired only when a count can have changed).
- [ ] **Step 4: Implement the card line and the sheet.** The sheet opens files through the same `FileOpener` path as a terminal's tap; a session that is not open has none yet, so `MainState.fileOpenerFor(String device, String term)` makes one by key.
- [ ] **Step 5: Run the Rust tests of service, `flutter analyze`, the touched Dart tests.**
- [ ] **Step 6: Commit** `feat(phone): 首页卡片写出这个会话交出了几个文件`

### Task 4: The question for a big file, and its setting

**Files:**
- Modify: `gui/lib/term/{files_api,open_file,term_files}.dart`, `gui/lib/service_client.dart`, `gui/lib/hub_client.dart`, `gui/lib/ui/main_state.dart`, the `UiPrefs` class, the computer's global settings page, `gui/lib/phone/settings_page.dart`

**Interfaces:**
- Consumes: Task 1 `refs`, Task 2 `res_open` and `opens`.
- Produces: `FilesApi.openThere(String device, String addr) -> Future<({String app, String name})>` (fails with `FileError`); `FileList.opens` (bool); `FilesApi.get(…, {int? askOver, bool refs = false})`; `UiPrefs.askOverMb` (int; 1, 5, 20 or 100; default 5; anything else in the file reads as 5); `enum BigFile { there, download, cancel }`; `FileOpener.open(t, confirm: Future<BigFile> Function(TermFile f, {required bool there}))`.

- [ ] **Step 1: Failing tests.** A 6 MB file asks, with three buttons 「在远端打开」「仍然下载」「取消」 when `opens` and the device is another one, else without the first; 「在远端打开」 calls `openThere`, gets nothing, then opens the app's session by `openOrSwitch(device, app, name)`; on the phone the session is entered once it is open (`EnterWhenOpen`); `runnable` says 「这个文件能运行，没有在远端打开」, `no app` 「那台设备上没有能打开它的应用」, `unknown op` 「对方版本太旧」; every get of a tap has `refs: true`; the threshold follows the setting at the time of the tap; `UiPrefs` keeps and reads `askOverMb`.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** The setting is one row, 「超过多大先问」, with the four sizes, where the computer's and the phone's settings keep such rows.
- [ ] **Step 4: Run `flutter analyze` and `flutter test` for the touched files.**
- [ ] **Step 5: Commit** `feat(term): 大文件可以在远端打开，先问的大小可以改`

### Task 5: The viewer page

**Files:**
- Create: `gui/lib/view/{viewer_page,md_blocks,md_view}.dart`
- Modify: `gui/pubspec.yaml` (`markdown: ^7.3.0`, or the newest that resolves), `gui/lib/term/open_file.dart`, the licences list if the repo keeps one by hand

**Interfaces:**
- Produces: `enum ViewKind { markdown, image, text, html, system }`; `ViewKind viewKindOf(String path, int size)`; `Future<void> openViewer(BuildContext context, ViewFile f)`; `class ViewFile { String path; String source; String device; String? staleLine; }` (`path`: the copy here; `source`: its path there).
- Produces: `List<MdBlock> parseMarkdown(String text)`, where a heading has `level` and `title`; `MdView(blocks:, dir:, controller:)`; `MdController.jumpTo(int block)`.
- `FileOpener` on iOS/Android calls an injected `view(ViewFile)`; HTML goes to `mobileChannel.openHtml(path)` (Task 6), `system` to `mobileChannel.openFile` as today.

- [ ] **Step 1: Failing tests.** `viewKindOf`: `.md`/`.markdown` markdown; `png jpg jpeg gif webp bmp` image; `txt log json yaml yml toml csv rs dart swift kt py js ts go c h cpp java sh css xml ini conf diff patch` and no extension text; `html htm` html; pdf, heic, svg and the rest system; markdown and text over 2 MB system; what `runnable` takes never gets here. Widget tests: headings, nested lists, task lists, a table wider than the screen scrolls sideways, code blocks in the mono font scroll sideways, a relative image inside `dir` shows, one outside `dir`, a missing one and an `https` one show 「缺图：<名字>」 and no request is made; an `https` link opens the browser, a relative link to a copy that is there opens it in the viewer; 「大纲」 is there only with 2 headings or more, lists them indented by level, and a tap brings that heading to the top, in a document of 2,000 blocks too; `staleLine` stands at the top; invalid UTF-8 and CRLF show; text can be selected; 「分享」 shares the copy.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** The list is lazy. Jumping uses a `CustomScrollView` with a `center` sliver at the target block, so nothing above has to be laid out. Parsing over 200 KB runs in an isolate. Images decode at the width they are shown at; the image page zooms with `InteractiveViewer`.
- [ ] **Step 4: Keys.** While the page is up, no key reaches the session below: test with the terminal stage under the route.
- [ ] **Step 5: Run `flutter analyze`, the new tests, `open_file` tests.**
- [ ] **Step 6: Commit** `feat(view): 手机和平板上的查看页，Markdown 带大纲和图片`

### Task 6: HTML in the app

**Files:**
- Create: `gui/ios/Runner/WebPreview.swift`, `gui/android/app/src/main/kotlin/com/rapphub/rapp/WebPreview.kt`
- Modify: `gui/ios/Runner/IosPlugin.swift`, the Xcode project, `Files.kt` or where the channel dispatches, `gui/lib/{mobile_channel,ios_channel,android_channel}.dart`, `gui/lib/term/open_file.dart`

**Interfaces:**
- Produces: `MobileChannel.openHtml(String path)`: the page over the whole screen with 「完成」 and 「分享」; returns once it is up.

- [ ] **Step 1: Failing tests.** Dart: an `.html` copy goes to `openHtml`, and a `PlatformException` falls back to `openFile`. iOS RunnerTests and an Android unit test, where those suites exist: the one function that decides whether a URL may load, `allowed(url, dir)`: files in or below `dir` with links resolved yes, `..` out of it and a link leading out no, `https`/`http`/`data`/`blob` subresources yes, any other scheme no.
- [ ] **Step 2: iOS.** `WKWebView`, `loadFileURL(_:allowingReadAccessTo: dir)`, non-persistent data store, `overFullScreen`, only for files under `files/from/` (`IosPlugin.fetched`), presses swallowed as `FilePreview` does. A tapped `http(s)` link opens the browser. No script message handlers.
- [ ] **Step 3: Android.** A full-screen `Dialog` with a `WebView` in the running Activity, so the app does not go to the background. JavaScript on, `allowFileAccessFromFileURLs` and `allowUniversalAccessFromFileURLs` off, `allowContentAccess` off, `shouldInterceptRequest` answers a `file:` URL outside `dir` with 403. No `addJavascriptInterface`. Back goes back in the page, then closes. Cookies and storage are cleared when it closes.
- [ ] **Step 4: Build.** `scripts/build-android.sh debug`; the iOS simulator build the way the repo does it; `flutter test`.
- [ ] **Step 5: Commit** `feat(view): HTML 在应用里打开`

### Task 7: The page of files got here

**Files:**
- Create: `gui/lib/files/from_store.dart`, `gui/lib/files/from_list.dart`, `gui/lib/phone/files_page.dart`
- Modify: `gui/lib/ui/resources_tab.dart`, `gui/lib/phone/{phone_nav,phone_shell,sheet,settings_page}.dart`, the computer's and tablet's settings page, `gui/lib/ui/main_state.dart`

**Interfaces:**
- Produces: `class FromFile { String device; String path; String? source; DateTime at; int size; }` (`source` null: sent here); `class FromStore { FromStore(String dataRoot); Future<List<FromFile>> list(); Future<int> bytes(); Future<bool> delete(FromFile f); Future<int> clear({DateTime? now}); }` (`clear` gives the bytes freed).

- [ ] **Step 1: Failing tests** on a temporary directory. `<9 digits>/tmp/a.md` has source `/tmp/a.md`; `<id>/C/a/b.md` has `C:\\a\\b.md`; `<id>/20261209/x.png` is sent here; `.rapp-part` and links are not listed, and nothing outside `files/from/` is ever deleted through a link; a directory that vanishes while it is listed is skipped; `delete` removes the file and the directories it leaves empty, up to `files/from/`; `clear` keeps a `.rapp-part` changed less than 10 minutes ago and removes an older one; 5,000 files list off the UI isolate. Widgets: grouped by device with its name, newest first, 100 a device and then 「还有 N 个」; each row has name, device, original path or 「送来的」, time, size; 「打开」「分享」「删除」 (a computer has 「显示位置」 for 「分享」); deleting asks 「删掉本机这一份？」; opening on a phone uses the viewer with 「这是 M月D日 HH:MM 取的」, on a computer what `FileOpener` uses, runnable files only shown.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** Computer and tablet: a section 「取到本机的文件」 in the 资源 tab. Phone: `PhoneView.files`, 「资源」 in the bottom sheet between 助理 and 设备. Settings: 「取到本机的文件 · <大小>」 with 「清空」, which asks 「清空取来和送来的文件？原设备上的不动」. The list is read when the page opens and after a get ends, never on a timer.
- [ ] **Step 4: Run `flutter analyze` and the whole `flutter test`.**
- [ ] **Step 5: Commit** `feat(files): 取到本机的文件列在一处，能打开、分享、删除`

### After the tasks

- [ ] `tasks/todo.md`: a section 「会话资源第 3 段」 with the real-machine checks of spec §10 part 3 and of what no test here can see (web view, rapp-host on a real desktop, iPad keyboard), and what is left for later; tick 「5 MB 的设置」「在远端打开」「Markdown 查看页和配图」 where part 1 and §14 left them open.
- [ ] Whole-branch review, full gate (swift, `cargo test --workspace --no-fail-fast`, clippy `-D warnings`, `flutter analyze`, `flutter test`, Android debug, iOS simulator, macOS debug), then merge into local `main`.
