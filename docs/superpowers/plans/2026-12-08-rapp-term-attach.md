# 终端输入框带附件 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Images and files can be added to a text terminal's writing panel on every platform; on send they are put on the terminal's device and their absolute paths go into the terminal in their place.

**Architecture:** The sender of `res_put` moves to `rapp_conn::res` so that the service (computers) and the hub (phones, tablets) share it. In the app, an `AttachStore` keeps a staged copy of each attachment per terminal; `TermSessionPort` puts them one after the other and then does one paste. Each platform only supplies "read the clipboard" and "pick" through one small interface.

**Tech Stack:** Rust (tokio), Flutter/Dart, Swift (AppKit, PhotosUI, UIKit), Kotlin.

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §15 (and §4.2 put, §6.4)

## Global Constraints

- 单个文件最多 256 MB（`256 * 1024 * 1024` 字节），不收文件夹。
- 没送成时终端里一个字都不出现；送到了的不再送第二遍。
- 应用会话的输入框不变。
- 文件内容、终端里的文字、路径不进运行日志和访问记录。路径只进 `res-log`。
- Every file that leaves a computer passes `res::send::source` → `fit` (the denied places). No new way around it.
- Works with older devices in both directions: a device without `res_put` answers `unknown op`; a service here older than the app ignores new fields.
- No new code inside `cfg(windows)`, `gui/windows/` or `gui/linux/` (neither can be built here). Windows rules are pure functions that are tested on every system.
- No new third-party dependencies, no version change, no tag, no push. App texts in Chinese, colours from `RappTokens`.
- Comments short, in the style of the file. Commit subjects as in `git log` (Chinese).
- Tools are not on PATH: `~/.cargo/bin/cargo`, `~/development/flutter/bin/flutter`. Long commands with `nice -n 19`; no parallel stress runs.
- Never read or print `~/.ssh`, `~/.rapp`, `local/ipc.token`, `docs/archives/`.

## Review Focus

1. The phone is locked, or the network drops, with an attachment in the panel (a reconnect is a new sid): the attachment is still there and can be sent. → Task 2, Task 3
2. The original is deleted, moved or changed between adding and sending (a screenshot's temporary file): what was added is sent. → Task 2
3. File names with blanks, quotes, `$( )`, `;` or Chinese: the program gets one path, and a shell runs nothing. → Task 2
4. Cancel, or a lost connection, while the second of three files is on its way: nothing is typed; a retry sends only what is missing. → Task 2
5. A drop in a split layout goes to the terminal under the pointer, not to the one that has the keys; a drop on an app session does nothing. → Task 4

---

### Task 1: put from a hub, with progress

**Files:**
- Create: `rust/conn/src/res/send.rs`
- Modify: `rust/conn/src/res/mod.rs`, `rust/service/src/res/{send,serve,mod}.rs`, `rust/service/src/ipc.rs`, `rust/hub/src/res.rs`, `rust/hub/src/lib.rs`
- Test: in those files; `rust/testkit/tests/res.rs`

**Interfaces:**
- Consumes: `Op::ResPut`, `store`, `IDLE`, `CHUNK`, `BROKEN`; the hub's `Gets`/`Stop`, `Other`, `why`, `note`.
- Produces:
  - `rapp_conn::res::send::{Taker, Source, put}`: `trait Taker` (like `fetch::Giver`: `ask`, `moves(sent: u64)`, `unwanted`); `struct Source { file: File, size: u64, mtime: u64, name: String }`; `async fn put(taker: &impl Taker, device: &str, term: &str, src: Source, moved: &mut u64) -> Result<Value, String>` giving `{"ok":true,"path","addr"}`.
  - IPC `res_put` `{"to","file","ui"?:true,"progress"?:true}`. With `progress`, lines `{"sent":n,"size":m}` come before the reply, at most 4 a second; `sent` counts what the other device already had. Without it, exactly one line, as now.
  - Hub `{"cmd":"res_put","id","term","file","tag"}` → `{"event":"res_put","id","tag","path","addr"}` or the usual error for that request; `{"event":"res_put_progress","tag","sent","size"}` at most 4 a second; `{"cmd":"res_stop","tag"}` breaks it off (`broken off`). `res_stop` with `addr` stays.

- [ ] **Step 1: Move the sender, behaviour unchanged.** `send` (serve.rs), `upload`, `hand`, `absolute` and their tests go to `rapp_conn::res::send`; the service keeps `put` (source, trace). `cargo test -p rapp-conn -p rapp-service res` and `-p rapp-testkit --test res` pass. Commit on its own.
- [ ] **Step 2: Failing tests**
  - `told_path_table`: `told_path(r"\\?\C:\a\b.png") == r"C:\a\b.png"`; `r"\\?\UNC\s\x"`, `"/a/b"`, `r"C:\a"` unchanged. The `path` in `take`'s reply goes through it; the grant keeps the canonical path.
  - A last line whose `path` has a control character is `bad reply`.
  - IPC: `progress` gives at least one `{"sent","size"}` line with `sent <= size` for a 3 MB file through a slow pipe, and the reply last; without `progress` the first line is the reply. `ui:true` is in both traces' `ui` only on the sending side.
  - Hub: a file put by a hub lands at `files/from/<hub id>/<day>/<name>` byte for byte and is on the list; one `put`/`out` trace line on the hub's device; `res_stop` by tag ends it with `broken off`, and the next put of the same file goes on from the part; in the background (`hushed`) it ends the same way; `unknown op` from an older device is the error `unknown op`; a put never closes a link that carries sessions.
  - Hub: only a regular file is sent; a directory is `not a file`, a missing one `no file` (the words `fit` uses: check them there and use those).
- [ ] **Step 3: Run them, see them fail. Step 4: Implement. Step 5: Run** the two crates, `-p rapp-hub`, `-p rapp-testkit --test res`, `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 6: Commit** `feat(res): 手机和平板也能往终端会话送文件，看得到进度`

### Task 2: attachments in the terminal port

**Files:**
- Create: `gui/lib/term/attach_store.dart`, `gui/lib/term/attach_source.dart`
- Modify: `gui/lib/term/files_api.dart`, `gui/lib/term/term_session_port.dart`, `gui/lib/service_client.dart`, `gui/lib/hub_client.dart`, `gui/lib/embed/session_port.dart` (`BlockChip.path`), `gui/lib/ui/main_state.dart`, `gui/lib/data_dir.dart` + `rust/net/src/datadir.rs` (README text, both the same)
- Test: `gui/test/term/attach_store_test.dart`, `gui/test/term/term_port_attach_test.dart`, the two clients' tests

**Interfaces:**
- Consumes: Task 1's IPC and hub commands; `SessionCopy`; `TransferStatusEvent`, `cancelTransfer(sid)`, `ComposerStateEvent`.
- Produces:
```dart
// files_api.dart
abstract class FilePut { Future<String> get done; /* the path there; fails with FileError */ void stop(); }
FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress}); // on FilesApi

// attach_source.dart: what a platform supplies
enum AttachKind { photos, camera, files }
abstract class AttachSource {
  Future<SessionCopy?> clipboard();                 // text, image or files
  Future<List<String>> pick(AttachKind kind);       // [] when cancelled
  List<AttachKind> get kinds;                       // computers: [files]
}

// attach_store.dart
const maxAttach = 256 * 1024 * 1024;
String quotedPath(String path);
class Attachment { final int n; final String name, staged; final String? origin; final int bytes; final bool image; String? remote; }
class AttachStore { // one per terminal (record key), outlives a reconnect
  Future<({List<Attachment> added, String? refusal})> addFiles(List<String> paths);
  Future<Attachment> addImage(Uint8List png);
  void drop(int n); void dispose(); // delete the staged copies
}

// TermSessionPort
void bind(Object sid, {required String key, required String device, required String term, required bool here});
void release(String key);                              // the record is gone
Future<PasteResult> composerAttachKind(Object sid, AttachKind kind);
Future<PasteResult> addDropped(Object sid, List<String> paths);
bool holdsAttachments(Object sid);
List<AttachKind> attachKinds(Object sid);              // [] when it cannot take any
```
- `BlockChip`: `kind: 'image'` label `[图片 #n]`, `kind: 'file'` label `[<name>]`, both with `path` (the staged copy), `bytes`, `name`.

- [ ] **Step 1: Failing tests, store**
  - A file is copied when added; deleting or rewriting the original afterwards changes nothing. The staged name is the original's (each in a directory of its own under `files/pasted/`, mode 700).
  - `maxAttach` bytes pass, one more is refused `太大了，最多 256 MB`; a folder `不支持文件夹：<name>`; a missing one `文件已经不在了：<name>`; the others of the same pick are still added.
  - `quotedPath` table: `/a/b.png` and `/a/报价.pdf` as they are; `/a b/c` → `'/a b/c'`; `/a/it's.md` → `'/a/it'\''s.md'`; `/a/$(x);y.md` → single quotes; `C:\Users\A B\c.png` → double quotes; `C:\a\b.png` as it is.
- [ ] **Step 2: Failing tests, port** (fake `FilesApi`, fake link)
  - `看 `+image+`改` pastes exactly `看 /far/image.png 改` in one paste: one blank on each side where there is neither whitespace nor the text's end; two attachments side by side have one blank between.
  - Two files: the paste goes out only after both puts. The second put fails: no paste, `done(0, why)`; a retry puts only the second.
  - `cancelTransfer` while one is on its way: `stop()` is called, no paste, `done(0, '已取消')`. A session that is lost meanwhile: the same with its reason.
  - Status while sending: `正在送 1/2 报价.pdf 40%`; null at the end, whatever the end.
  - `here: true`: no put; a picked file goes in by its origin (the staged copy when the origin is gone), a pasted image by its staged copy, which is not deleted.
  - A new sid bound to the same key has the old one's blocks, numbers go on, and a file already put is not put again. `release` deletes the staged copies.
  - Clipboard: image → one image block; files → one block each; text as now (W14); nothing → `剪贴板里没有能贴的东西`.
  - Words: `unknown op`/`old version`/`unknown cmd` → `对方的 rApp 太旧，收不了附件，先升级` (an old service here: `本机的 rApp 服务太旧，重启 rApp 再试`), `offline` → `连不上对方`, `denied` → `这个位置的文件不能送`, `no space` → `对方空间不够`, `no session` → `那个终端已经结束`, `broken off` → `传到一半断了，重试会接着传`, others → `附件没有送到`.
- [ ] **Step 3: See them fail. Step 4: Implement.** MainState binds each terminal sid from its record, releases with the record, and on a reconnect the composer keeps its chips for terminals (`adoptFrom(old, keepBlocks: true)`: draft marks, failed rows and the row in flight with their blocks; app sessions as now).
- [ ] **Step 5: Run** the new tests, `test/term`, `test/embed`, `test/ui`, both client tests, `flutter analyze`, `cargo test -p rapp-net`. **Step 6: Commit** `feat(term): 终端输入框收图片和文件，发送时先送到对方再贴路径`

### Task 3: the row of attachments, and the ＋ menu

**Files:**
- Create: `gui/lib/embed/attach_strip.dart`; Test: `gui/test/embed/attach_strip_test.dart`
- Modify: `gui/lib/embed/composer_model.dart`, `composer_panel.dart`, `composer_plus.dart`, the voice send path in `main_state.dart`

**Interfaces:**
- Consumes: Task 2's port methods, `BlockChip.path/kind/name`.
- Produces: `AttachStrip({required ComposerModel model})`; `ComposerModel.attachments` (held `image`/`file` blocks whose mark is in the text, in text order), `ComposerModel.removeBlock(int n)`.

- [ ] **Step 1: Failing tests**
  - The strip shows for terminals only, above the box, one row that scrolls sideways; image: 48 high thumbnail decoded at that size (`cacheHeight`), a broken image falls back to the icon; file: icon by type and name, cut in the middle so that the extension shows; ✕ with a 48 touch area on touch platforms and the label `去掉 <name>`.
  - ✕ takes the mark out of the text and leaves the rest and the caret (where the editor can tell it); Backspace over a chip takes it off the strip; undo brings both back.
  - After a failed send, 放回输入框 brings the strip back.
  - ＋ menu in a terminal: one row per kind (`附件…` on computers; `照片`, `拍照`, `文件` on touch); greyed with `对方版本太旧` when the device's capabilities are known and lack `res`; pressable when they are not known.
  - A terminal with attachments held: spoken words go into the panel behind what is there and are not sent, on every platform; without attachments as now. App sessions as now.
  - A panel with only an attachment sends it (not a bare Return).
- [ ] **Step 2: See them fail. Step 3: Implement. Step 4: Run** `test/embed`, `test/ui`, `test/term`, analyze. **Step 5: Commit** `feat(gui): 附件在输入框上方排一排，图片有缩略图`

### Task 4: macOS: clipboard, picker, drop

**Files:**
- Create: `gui/macos/Runner/AttachPlugin.swift` (+ `project.pbxproj`), `gui/lib/term/attach_source_mac.dart`
- Modify: `gui/macos/Runner/MainFlutterWindow.swift`, `ComposerNative.m` (a file dropped on the editor goes the same way), `gui/lib/main.dart`, `gui/lib/term/term_stage.dart`, `gui/lib/layout/cell_body.dart` if the cell must be found there
- Test: `gui/test/term/attach_source_mac_test.dart`, `gui/test/ui/attach_drop_test.dart`

**Interfaces:**
- Consumes: `AttachSource`, `addDropped`; `LocalPasteboard`, `pasteDecision` (RappSession).
- Produces: channel `rapp/attach`: `clipboard` → a `SessionCopy` map; `pick` → paths (`NSOpenPanel`, several files, no folders); native → Dart `drag` `{"x","y"}` / `drag_end` / `drop` `{"x","y","paths"}` in Flutter's logical coordinates. Linux, Windows and Android get an adapter over their existing `readClipboard`/`chooseFiles`.

- [ ] **Step 1: Failing Dart tests**: the maps become `SessionCopy`; a drop at a point inside a terminal's stage or its writing panel adds to that terminal and opens its panel, also when another cell has the keys; on an app session, the overview, or a frozen terminal it does nothing; while a drag is over a terminal it shows `松手加为附件`, and that goes with `drag_end`.
- [ ] **Step 2: See them fail. Step 3: Implement.** The drop view never takes mouse events; text drags into the editor stay as they are. **Step 4: Run** the tests, analyze, `flutter build macos --debug` (no install). **Step 5: Commit** `feat(macos): 终端输入框能贴图、选文件、拖文件进来`

### Task 5: iOS and Android: photos, camera, files, clipboard

**Files:**
- Create: `gui/ios/Runner/AttachPicker.swift` (+ `project.pbxproj`), `gui/lib/term/attach_source_mobile.dart`
- Modify: `gui/ios/Runner/IosPlugin.swift`, `Info.plist`, `gui/lib/{ios,android,mobile}_channel.dart`, `gui/lib/main_mobile.dart`, `gui/android/.../Files.kt`, `MainActivity.kt`, `RappApplication.kt`, `res/xml/file_paths.xml`
- Test: `gui/test/term/attach_source_mobile_test.dart`, `gui/ios/RunnerTests/RunnerTests.swift`

**Interfaces:**
- Consumes: `AttachSource`, `SystemUiScope.withSystemUi`.
- Produces: `MobileChannel.pickAttachments(AttachKind kind) -> Future<List<String>>`, `readClipboardCopy() -> Future<SessionCopy?>`; `kinds` without `camera` when the device has none.

- [ ] **Step 1: Failing tests** (channel maps, cancel → `[]`, `busy` → `[]`, a failure → a `PlatformException` the port turns into `没有加上，再试一次`; Swift: `AttachPicker.jpeg(from:)` turns a HEIC into a JPEG of the same size in points, upright, and names it `.jpg`).
- [ ] **Step 2: Implement iOS.** `PHPickerViewController` (no photo library permission, several, `preferredAssetRepresentationMode = .compatible`; what is still HEIC is converted), `UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)`, `UIImagePickerController` camera → JPEG. Copies go to `tmp/picked/<uuid>/<name>`. `NSCameraUsageDescription`: `拍照后作为附件发给远程终端`. Presented as the file preview is, so that the sessions stay; hardware keys do not reach the session meanwhile. A video is taken as a file.
- [ ] **Step 3: Implement Android.** `MediaStore.ACTION_PICK_IMAGES` where there is one, else `ACTION_OPEN_DOCUMENT` with `image/*`; `ACTION_IMAGE_CAPTURE` into `cacheDir/picked/` through the FileProvider; HEIC → JPEG with `ImageDecoder`. A picked file over 256 MB is not copied to its end: it is refused with the store's words.
- [ ] **Step 4: Run** the Dart tests, analyze, `scripts/build-ios.sh sim`, `scripts/build-android.sh debug`. **Step 5: Commit** `feat(mobile): 从照片、相机、文件里加附件`

### Task 6: the ＋ beside 按住说话

**Files:**
- Modify: `gui/lib/phone/reply_bar.dart`, `gui/lib/phone/session_view.dart`; Create: `gui/lib/phone/attach_sheet.dart`
- Test: `gui/test/phone/attach_sheet_test.dart`, `gui/test/phone/session_view_test.dart` (or the file that tests it now)

**Interfaces:**
- Consumes: `attachKinds`, `composerAttachKind`, `holdsAttachments`, `ComposerModel.apply`.
- Produces: `showAttachSheet(BuildContext, {required List<AttachKind> kinds}) -> Future<AttachKind?>`.

- [ ] **Step 1: Failing tests**
  - A terminal session has a 64 square ＋ (`加附件`) left of the hold bar, also without a recogniser (then it stands alone); an app session's picture has none.
  - ＋ → 照片 / 拍照 / 文件, each at least `phoneTap` high; a pick puts the chips into the panel and opens it; a cancelled one changes nothing and opens nothing.
  - With attachments held, what is said goes into the panel on both voice paths (the reply path and the session's own), nothing is sent, the panel is open.
  - In the reading view the newest line stays above the panel with its strip; nothing overflows at 320 wide with the keyboard up.
- [ ] **Step 2: See them fail. Step 3: Implement. Step 4: Run** `test/phone`, `test/embed`, analyze. **Step 5: Commit** `feat(phone): 「按住说话」旁边加「＋」，带照片和文件`

### Task 7: todo, gate, review, merge

- [ ] **Step 1:** `tasks/todo.md`: a section 「终端输入框带附件」 in the style of 「终端里的文件点一下就打开」 with the spec's 5 acceptance checks as real-machine checks, plus: a screenshot on the Desktop pasted and attached on a Mac; a drop in a split layout; Claude Code reads an attached image; iPad with the keyboard attached, picker open, typing does not reach the terminal; Linux and Windows paste and pick. Tick the `\\?\` line of part 1's list.
- [ ] **Step 2:** merge `main`; gate: clippy, `cargo test --workspace --no-fail-fast`, analyze, full `flutter test`, `swift build` and `swift test` if `Sources/` changed, both mobile builds, macOS debug build.
- [ ] **Step 3:** whole-branch review, one fix wave, scoped re-review.
- [ ] **Step 4:** merge into local `main`: `merge: 终端输入框带附件（feat/term-attach）`; delete the worktree and the branch; report.
