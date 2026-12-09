# 会话资源 §18：取文件的进度，图片和视频先看预览 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every get a person starts shows how far it is, how fast and how long is left; on a phone or tablet a tapped picture or video first shows a clear, small preview that the Mac it is on makes once and keeps, with 「原图」/「原视频」 to get the file itself.

**Architecture:** A new device op `res_preview` beside `res_get` (old devices answer `unknown op`). The getting core (`rapp_conn::res::fetch`) learns to ask it, to poll while the other device is still making the preview, and to report bytes as they come (`Giver::progress`). On the giving side a new `rust/service/src/res/preview.rs` makes previews one at a time with `sips` / `avconvert` behind an injected `Convert` trait and keeps them in `local/previews/`. The hub (phones, tablets) gets `res_preview` and progress events; the service IPC `res_get` gets progress lines as `res_put` has them. The app turns them into one line of words, opens previews in the viewer (pictures) or a new video page, and gets the original from there.

**Tech Stack:** Rust (tokio, serde_json), macOS `/usr/bin/sips`, `/usr/bin/avconvert`, `/usr/sbin/taskpolicy`; Dart/Flutter; Swift (iOS plugin); Android resource XML.

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §18 (what exists: §14–§17)

## Global Constraints

- 不改版本号，不打 tag，不推送，不发版。
- 给用户看的字都是中文，短，用界面上的词；只用 `RappTokens`，手机上能点的至少 `phoneTap` 高。
- 文件内容、路径不进运行日志和访问记录；路径只进 `res-log`。转换命令的输出也不进日志（里面有路径）。
- Every read of a handed-over file, a preview's source included, goes through `rust/service/src/res/local.rs::open` (`may_read`). No second check.
- Wire changes are additive: an older device answers `unknown op` and the app gets the original as today. New fields are left out of the wire when unset.
- Nothing inside `cfg(windows)` changes (it would need the Windows gate). Windows and Linux givers answer `no preview`; the converter exists only under `cfg(target_os = "macos")`.
- Tests never need `sips` or `avconvert`: the converter is injected. At most one test, `#[cfg(target_os = "macos")]`, runs `sips` on a tiny file it writes itself. No test runs `avconvert`.
- Shared, loaded Mac: every build and test with `nice -n 19`, one at a time, no stress tests. Flutter is `/Users/bruce/development/flutter/bin/flutter`.
- A branch that touches `gui/android/` runs `scripts/build-android.sh debug` before it merges (Task 7).
- `rust/host-core` mirrors nothing of `res_*` (checked: no `Res` op there; `PORTING.md` lists only `rapp-host open-file` as not on Windows). `res_preview` is answered by `rust/service`, not by `Sources/rapp-host`, so host-core and its samples do not change.
- Comments say what the code cannot; follow the density and style of each file.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. The source file is replaced, grown or swapped for a link while it is being converted, or between two polls: no preview of any other file ever leaves the device, and a changed file gets a new preview. (Task 2: `a_file_swapped_while_it_is_made_gives_no_preview`, `a_changed_file_is_made_again`)
2. The getting side keeps polling a device that went offline, restarted, or says `making` forever: the tap ends with words (or the old preview, with its time) and never loops for ever. (Task 1: `polling_ends_when_the_device_is_gone`, `polling_gives_up_after_15_minutes`)
3. Odd pictures: 1×100000 strips, 0×0 answers, a broken PNG, a converter that writes nothing: the scale is never 0, nothing panics, and the person gets the original. (Task 2: `scale_table`, `a_converter_that_writes_nothing_is_no_preview`)
4. The preview cache over 2 GB: pruning deletes only what is in `local/previews/`, never the one just made or being sent, and follows no link out. (Task 2: `pruning_keeps_the_newest_and_stays_inside`)
5. Tap, cancel, tap again, or two phones on the same video: one conversion, the second tap picks up where the job is. (Task 2: `the_same_file_is_made_once`; Task 5: `a_tap_after_cancel_asks_again`)

---

### Task 1: The op, and getting a preview with progress (`rapp_conn`)

**Files:**
- Modify: `rust/net/src/msg.rs` (`Op::ResPreview`, round-trip test), `rust/conn/src/res/fetch.rs`, `rust/conn/src/res/store.rs`, `rust/conn/src/res/mod.rs`, `rust/service/src/peer.rs:336` (route), `rust/service/src/relay_link.rs:437` (paced like `ResGet`), `rust/hub/src/link.rs:172` (`aside`), `rust/service/src/res/serve.rs` (answers `no preview` until Task 2; `keep`'s `fill` call), `rust/service/src/res/fetch.rs` and `rust/hub/src/res.rs` (`Want` literals get `preview: false`)
- Create: `rust/conn/src/res/preview.rs`

**Interfaces:**
- Produces: `Op::ResPreview { term: String, path: String, #[serde(default, skip_serializing_if = "is_zero")] offset: u64, #[serde(default, skip_serializing_if = "Not::not")] ui: bool }`, wire `{"op":"res_preview","term","path","offset"?,"ui"?}`. Replies: ready `{"ok":true,"size","mtime","orig","w"?,"h"?}` followed by the preview's bytes from `offset` (as `res_get`; `size` is the preview's, `mtime` the original's, `orig` the original's size, `w`/`h` the preview's pixels when known); `{"ok":true,"making":true,"pct":0..=100,"ahead":N}` with no bytes; `{"ok":true,"original":true}` with no bytes; `{"error":"no preview"}`; and every refusal `res_get` has.
- Produces in `rapp_conn::res::preview`: `pub enum Kind { Image, Video }` with `fn ext(self) -> &'static str` (`jpg`, `mp4`) and `fn as_str(self)` (`image`, `video`); `pub fn kind_of(path: &str) -> Option<Kind>` by extension, any case: `png jpg jpeg webp bmp heic` image, `mp4 mov m4v` video, everything else (`gif` too) none; `pub const NO_PREVIEW: &str = "no preview"`; `pub async fn fetch_preview(data: &Path, device: &str, giver: &impl Giver, want: &Want<'_>, making: impl FnMut(u8, u32), moved: &mut u64) -> Value`.
- Produces in `store`: `pub fn preview_path(data: &Path, device: &str, src: &str, kind: Kind) -> Result<PathBuf, &'static str>` = `<data>/files/previews/<device>/<below(src)>.<ext>`.
- Produces in `fetch`: `Want` gains `pub preview: bool` (every existing `Want { … }` literal adds `preview: false`). `Giver` gains `fn progress(&self, _got: u64, _size: u64) {}` (default does nothing): `got` bytes of the file of `size` are here. `fill`'s `moves` becomes `impl Fn(u64)`, given the bytes this fill has written so far (`serve.rs::keep` passes `|_| activity.touch()`).
- `fetch_preview` gives: `{"ok":true,"path","bytes","fresh","orig","w"?,"h"?}`; `{"ok":true,"original":true}`; stale as `fetch` (`stale`, `why`, `at`, the path of the old preview); or `err` (`no preview`, `unknown op`, `broken off`, refusals). `making(pct, ahead)` is called for each `making` reply.

- [ ] **Step 1: Failing tests.** `msg.rs`: `{"op":"res_preview","term":"t","path":"/p","offset":5,"ui":true}` round-trips; with `offset: 0, ui: false` both fields are left out. `preview.rs`: `kind_of_table` (`/a/B.PNG` image, `/a/c.heic` image, `/a/v.MOV` video, `/a/x.gif`, `/a/png`, `/a/.mp4` none). `store.rs`: `preview_path(t, "123456789", "/d/a.png", Image)` is `t/files/previews/123456789/d/a.png.jpg`; `/C:/x/v.mov` gives `…/C/x/v.mov.mp4`; `/d/..` is `bad address`. In `fetch.rs` tests, with a fake giver that answers `ResPreview` from a script:
  - `a_preview_comes_after_it_is_made`: replies `making 0 ahead 1`, `making 40 ahead 0`, then ready with 5 bytes, `orig: 6_500_000, w: 2048, h: 1536`: `making` saw `[(0,1),(40,0)]`, the reply has `orig`, `w`, `h`, the copy is at `preview_path` with the original's mtime; paused time shows 1 s between asks.
  - `the_original_is_wanted`: `original` gives `{"ok":true,"original":true}` and writes nothing; `no preview` and `unknown op` come back as those errors.
  - `a_preview_that_is_here_is_not_sent_again`: the second fetch asks with the copy's size as `offset`, gets `fresh: false`, no bytes.
  - `polling_ends_when_the_device_is_gone`: `making` then `offline` gives `stale` when an older preview is here, else `offline`; `unwanted` during the wait between polls ends it at once with `broken off`.
  - `polling_gives_up_after_15_minutes`: a giver that says `making` for ever gives `no preview` after 15 min (paused time).
  - `progress_is_told_as_bytes_come`: a get of 300 000 bytes with a part of 100 000 calls `progress` first with `(100_000, 300_000)`, then rising, last `(300_000, 300_000)`; `fetch_refs` calls no `progress` of the giver it wraps (`Limited` keeps the default).
- [ ] **Step 2: Run, see them fail.** `cd rust && nice -n 19 cargo test -p rapp-net msg && nice -n 19 cargo test -p rapp-conn res`
- [ ] **Step 3: Implement.** `bring` builds `Op::ResPreview` when `want.preview`, else `Op::ResGet` as now. A head with `making` or `original` ends `bring` with new `Brought` variants before any size check; `fetch` turns them into the replies above and copies `orig`, `w`, `h` (numbers only; `w`/`h` at most 100 000) from the head into an `ok` reply. `receive` calls `giver.progress(have, size)` before the first byte and `giver.progress(have + n, size)` from `fill`'s `moves`. `fetch_preview` = `preview_path` by `kind_of` (none: `no preview`), then `fetch` with `preview: true` in a loop: on `making` it calls `making` and waits `POLL_EVERY = 1 s` or `giver.unwanted()`; `MAKING_MOST = 15 min` from the first ask.
- [ ] **Step 4: Route the op.** `peer.rs` sends `ResPreview` to `res::serve::request`; `relay_link.rs` paces it with `Forward | ResGet | ResPut`; hub `aside` includes it (its `repeatable` already does). `serve::request` answers `err(NO_PREVIEW)` for now (Task 2 replaces it). Test in `link.rs`: `aside` is true for `ResPreview`.
- [ ] **Step 5: Run** Step 2 again, plus `-p rapp-service res`, `-p rapp-hub`, clippy `-D warnings` on net, conn, service, hub.
- [ ] **Step 6: Commit** `feat(res): 取文件报进度，新请求「要预览」`

### Task 2: The giving side makes previews (macOS)

**Files:**
- Create: `rust/service/src/res/preview.rs`
- Modify: `rust/service/src/res/{mod,serve}.rs`, `rust/service/src/state.rs:162` (field), `rust/service/src/lib.rs:665` (made with `Default::default()` like `res`)

**Interfaces:**
- Consumes: Task 1 `Op::ResPreview`, `preview::{Kind, kind_of, NO_PREVIEW}`, `store::below`, `local::open`, `rapp_net::config::local`.
- Produces: `pub trait Convert: Send + Sync` with `fn image_size(&self, src: &Path) -> Result<(u32, u32), String>`, `fn image(&self, src: &Path, dst: &Path, longest: Option<u32>, until: Instant) -> Result<(), String>` (JPEG, quality 85; `None`: same size), `fn video(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String>`. `#[cfg(target_os = "macos")] pub struct MacConvert` implements it.
- Produces: `pub struct Previews`; `impl Default` (macOS: `MacConvert`; elsewhere none); `Previews::with(convert: Option<Arc<dyn Convert>>, limits: Limits)` for tests, and `#[cfg(test)] pub fn use_for_tests(&self, convert: Option<Arc<dyn Convert>>, limits: Limits)` to swap them inside a `State` made by `dev`; `pub struct Limits { pub wait: Duration /* 10 min */, pub most: u64 /* 2 GiB */ }`; `pub async fn answer(&self, root: &Path, src: &Open) -> Answer` where `root` is `local/previews` and `pub enum Answer { Ready { file: File, size: u64, w: Option<u32>, h: Option<u32> }, Making { pct: u8, ahead: u32 }, Original, Cannot }`.
- Produces: `pub fn scale(w: u32, h: u32) -> Option<u32>` (the `-Z` value), `fn sips_size(out: &str) -> Option<(u32, u32)>`, `fn avconvert_pct(chunk: &str) -> Option<u8>`, `fn mp4_size(bytes: &[u8]) -> Option<(u32, u32)>`.
- `State.previews: crate::res::preview::Previews`.

- [ ] **Step 1: Failing pure tests.**
  - `scale_table`: the factor is `min(1, 1536 / short side, sqrt(12_000_000 / (w*h)))`, and the `-Z` value is `floor(long side × factor)`, at least 1. `(4000, 3000)` → `Some(2048)`; `(1170, 12000)` → `Some(11094)`; `(3000, 3000)` → `Some(1536)`; `(1000, 800)`, `(1536, 7000)` → `None`; `(1, 100_000)` → `Some(n)` with `n ≥ 1`; `(0, 0)` → `None`.
  - `sips_size_table`: `"/p/a.png\n  pixelWidth: 4000\n  pixelHeight: 3000\n"` → `(4000, 3000)`; missing a line, `<nil>`, or 0 → `None`.
  - `avconvert_pct_table`: avconvert prints `<name> progress:  40.00% complete` (format `"%@ progress:  %3.2f%% complete"` in the binary), maybe several in one chunk split by `\r` or `\n`: the last one counts. `"x progress:  40.00% complete"` → 40; `"…  5.50% complete\r…  12.25% complete"` → 12; `100.00%` → 100; above 100 → 100; `"Output URL: …"` → `None`.
  - `mp4_size_table`: hand-built `moov/trak/tkhd` boxes. Version 0: width and height are the 16.16 numbers at bytes 76..84 of the box body (after size and type); version 1: at 88..96. An audio `trak` (0×0) before the video one is skipped. A box whose size runs past the end, a 64-bit size, and no `moov` give `None` or the right answer, never a panic.
- [ ] **Step 2: Failing tests of `Previews` with a fake `Convert`** that writes a given number of bytes, counts its calls and the most at once, and can block, fail, or write nothing. Each test makes an `Open` of a temp file.
  - `small_files_are_their_own_preview`: an image under 1 MiB and a video under 10 MiB are `Original`; the converter is not called.
  - `a_preview_is_made_once_and_kept`: a 6 MB `a.png`: first `Making { pct: 0, ahead: 0 }`, then `Ready` with the fake's bytes, at `root/<below(path)>.jpg` with `root/<below(path)>.jpg.json` beside it (`{"size","mtime","w","h"}` of the original, preview pixels); a second `answer` is `Ready` without a call. A new `Previews` on the same `root` (a restart) finds it.
  - `a_changed_file_is_made_again`: another mtime or size of the original → `Making` again, a second call.
  - `a_preview_not_30_percent_smaller_is_the_original`: 6 MB in, 4.3 MB out → `Original`, the output deleted, remembered in the `.json` (`"original": true`): the next answer calls nothing.
  - `a_failure_is_no_preview_until_the_file_changes`: converter error → `Cannot`, also on the next ask; after the file changes it is tried again. Kept in memory only.
  - `a_converter_that_writes_nothing_is_no_preview`, `one_past_its_time_is_no_preview` (`Limits { wait: 50 ms }`, the fake blocks; its `until` is the job's start + `wait`).
  - `one_at_a_time_and_the_queue_is_told`: three videos asked at once: at most 1 call runs; the answers are `Making{_, 0}`, `Making{0, 1}`, `Making{0, 2}`; the fake's `pct(40)` shows as `Making { pct: 40, ahead: 0 }`.
  - `the_same_file_is_made_once`: two asks of one file while it is made: one call.
  - `a_file_swapped_while_it_is_made_gives_no_preview`: the fake replaces the source (another inode, or a link) while it runs → `Cannot`, nothing left in `root`.
  - `pruning_keeps_the_newest_and_stays_inside`: `Limits { most: 10 KB }`, three previews of 4 KB used in the order a, b, c, then a again, then a fourth made: b goes first, then c; the new one and a stay; a link in `root` that leads out is neither followed nor its target touched; `.json` files go with their preview.
  - `no_converter_no_preview`: `Previews::with(None, …)` answers `Cannot` for a 6 MB png.
- [ ] **Step 3: Failing tests of the op** (`serve.rs` tests, with `crate::term_cmd::tests::dev` as `an_update_waits_while_a_file_is_got_from_here` does, and a fake converter put into `state.previews`): a handed-over 6 MB png asked with `ui` gives `making` then, asked again, the head and the bytes; the trace (`res-log`) has one line `"op":"preview"` with the bytes and none for the `making` asks; the access record has one `res_preview` entry, none for `making`; a file not on the list is `not handed over` and nothing is converted; a `.txt` is `no preview`; an `offset` at the end sends no bytes and writes no line.
- [ ] **Step 4: Run, see them fail.** `cd rust && nice -n 19 cargo test -p rapp-service res::`
- [ ] **Step 5: Implement `Previews`.** A `Mutex` over a queue (`VecDeque` of jobs keyed by the cache path), the running job's `pct`, and the failures (`HashMap<PathBuf, (u64, u64)>`); one worker task, started on the first job, runs one job at a time in `spawn_blocking` and ends when the queue is empty. A job: check the source is still the file `open` gave (same device and inode as the held `File`, not a link, same size and mtime), convert into `<preview>.part.<ext>` (avconvert takes the file type from the extension), check the source again, compare sizes (≥ 70 % of the original: `original`), rename into place, write the `.json` last, then prune. Image: `image_size` → `scale` → `image`; its `w`/`h` are the scaled ones. Video: `video`, then `mp4_size` of the first 4 MiB of the output (none: no `w`/`h`). The directory is `store::private_dir`. Using a preview sets its `.json`'s mtime to now; pruning removes the least recently used pairs until the total is under `most`, never the one just written, reading the directory with `symlink_metadata` only.
- [ ] **Step 6: Implement `MacConvert`.** Every command runs as `/usr/sbin/taskpolicy -b <tool> …` (background priority for CPU and disk), stdin closed, output captured, never logged; a child past `until` is killed (poll `try_wait` every 200 ms). `image_size`: `/usr/bin/sips -g pixelWidth -g pixelHeight <src>`. `image`: `/usr/bin/sips -s format jpeg -s formatOptions 85 [-Z <longest>] <src> --out <dst>`. `video`: `/usr/bin/avconvert -p Preset1280x720 -s <src> -o <dst> --progress --replace` (it never scales up: a smaller video keeps its size), stdout read on a thread and fed to `avconvert_pct`. A non-zero exit is an error.
- [ ] **Step 7: The op.** `serve::request`: `Op::ResPreview { term, path, offset, ui }` → `preview::give(state, s, peer, (&term, &path), offset, ui)`. `give`: `term::allowed`, then `local::open` in `in_time(ANSWER_WAIT, …)` (the one check; it marks the tap), then `kind_of` (none: `no preview`), then `state.previews.answer(&local(&data).join("previews"), &open)`. `Ready` is sent as `serve::give` sends a file: move the sending half of `give` into one function both use, with the trace's `op` as a parameter (`get` / `preview`), rather than copy it.
- [ ] **Step 8: One test on this Mac only.** `#[cfg(target_os = "macos")] fn sips_reads_and_scales_a_bmp`: write a 300×200 24-bit BMP by hand (54-byte header, rows padded to 4 bytes) into a temp dir; `MacConvert.image_size` is `(300, 200)`; `image(…, Some(150), now + 30 s)` writes a JPEG (starts with `FF D8`) whose `image_size` is `(150, 100)`.
- [ ] **Step 9: Run** Step 4 again, `-p rapp-testkit --test res`, clippy `-D warnings` on service; `cargo check` for the Linux and Windows targets the way the repo's scripts do, if installed.
- [ ] **Step 10: Commit** `feat(res): Mac 上现做图片和视频的预览，做完记住`

### Task 3: Progress and previews reach the hub and the IPC

**Files:**
- Modify: `rust/hub/src/res.rs`, `rust/hub/src/lib.rs:591-595` (dispatch), `rust/service/src/res/fetch.rs`, `rust/service/src/ipc.rs` (the `"res_get"` arm), `rust/conn/src/res/log.rs`
- Test: unit tests beside the code; `rust/testkit/tests/res.rs`

**Interfaces:**
- Consumes: Task 1 `fetch_preview`, `Giver::progress`, `kind_of`; `rapp_conn::res::send::telling` (as it is: it reports any `(u64, u64)` watch at most 4 times a second).
- Produces, hub: `res_get` emits `{"event":"res_get_progress","addr","got","size"}` for the document only (not its references). New `{"cmd":"res_preview","id","addr"}` → `{"event":"res_preview_progress","addr","pct","ahead"}` (only when either changed), the same `res_get_progress`, and at the end `{"event":"res_preview","id","path","bytes","fresh","kind":"image"|"video","orig","w"?,"h"?,"stale"?,"why"?,"at"?}` or `{"event":"res_preview","id","original":true}` (get the original as usual), or a failure as other commands fail. `res_stop` with `addr` stops it (`Runs::read` takes `res_preview` by `addr`).
- Produces, IPC: `{"cmd":"res_get",…,"progress":true}` writes `{"got","size"}` lines before the reply, as `res_put` writes `{"sent","size"}`.
- Produces: `log::got` gains nothing; the hub's preview line is `log::got(…)` with `line["op"] = "preview"`.
- Produces: `fn preview_event(id: &str, kind: Kind, r: &Value) -> Result<Value>` (pure, in `hub/src/res.rs`).

- [ ] **Step 1: Failing tests.** Hub: `preview_event` maps `original`, `no preview` and `unknown op` to `original: true`, an `ok` reply to the fields above with `kind`, a stale one keeps `stale`, `why`, `at`, any other error fails; `a_stop_is_for_the_gets_of_its_address` grows a `res_preview` of the same address that is stopped with them. Service: `Other::progress` puts `(got, size)` in its watch (as `an_update_waits_while_a_file_goes` does for put). Testkit (two services, as the other `res` tests): a 3 MiB handed-over file got over IPC with `progress: true` gives at least one `{"got","size":3145728}` line with `got` never falling and never above `size`, then the reply; without `progress` only the reply; an IPC `res_get` of a `.md` with `refs` reports only the document's size.
- [ ] **Step 2: Run, see them fail.** `cd rust && nice -n 19 cargo test -p rapp-hub res && nice -n 19 cargo test -p rapp-service res && nice -n 19 cargo test -p rapp-testkit --test res`
- [ ] **Step 3: Implement the hub.** `Other` gets `far: Option<watch::Sender<(u64, u64)>>` and overrides `progress`. `get` wraps only its `fetch` in `telling`. `preview`: like `get` (place, host, data root). First, when `store::look(&local_path).0` is some, one `fetch` of the original with `ask_over: Some(0)`: an `ok` that is not `stale` means the copy here is the file as it is now, so the answer is `original: true` and no line is written; anything else goes on. Then `fetch_preview` with `Want { ui: true, ask_over: None, preview: true }`, its `making` emitting `res_preview_progress` (not the reply to the request, so without `req`, as `res_put_progress`), the bytes through `telling`. One trace line when bytes came or it failed, none for `original`.
- [ ] **Step 4: Implement the IPC.** `fetch::get` takes a `far: watch::Sender<(u64, u64)>` like `send::put`; the `"res_get"` arm in `ipc.rs` is shaped like `"res_put"`'s, with `{"got": got, "size": size}` lines when `cmd["progress"] == true`. `rapp res get` (CLI) does not ask for them.
- [ ] **Step 5: Run** Step 2 again, clippy `-D warnings` on hub and service.
- [ ] **Step 6: Commit** `feat(res): hub 和本机服务把取文件的进度和预览交给应用`

### Task 4: The app says how far a get is

**Files:**
- Create: `gui/lib/term/get_progress.dart`, `gui/test/term/get_progress_test.dart`
- Modify: `gui/lib/term/files_api.dart`, `gui/lib/service_client.dart` (`ServiceFiles`, `_ServiceGet`), `gui/lib/hub_client.dart` (`_onLine`, `HubFiles`, `_HubGet`), `gui/lib/term/open_file.dart`, every `implements FilesApi` fake (`test/term/open_file_test.dart`, `test/term/term_files_state_test.dart`, and any other the analyzer finds)
- Test: `test/service_client_test.dart`, `test/hub_client_test.dart`, `test/term/open_file_test.dart`

**Interfaces:**
- Consumes: Task 3 events and IPC lines.
- Produces in `files_api.dart`: `FilesApi.get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress})` (told at most 4 times a second, or never: an older service); `FilePreviewGet FilesApi.preview(String device, String addr, {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress})`; `abstract class FilePreviewGet { Future<GotPreview?> get done; void stop(); }` (null: get the original; fails with `FileError`); `class GotPreview extends GotFile { final PreviewKind kind; final int bytes, orig; final int? width, height; }` with `fromJson` (a `kind` it does not know: `bad reply`). `ServiceFiles.preview` completes with null at once (computers show originals).
- Produces in `get_progress.dart`: `class GetRate { void add(int got, Duration at); double? get perSecond; }` (bytes a second over the last 3 s; null with less than 1 s of samples); `String gettingWords(String name, int got, int size, double? rate)`; `String makingWords(String name, int pct, int ahead)`.
- `PreviewKind` is Task 5's `enum PreviewKind { image, video }` in `view/show_copy.dart`: define it here, in `show_copy.dart`, with `PreviewKind? previewKindOf(String path)` (the lists of `kind_of` in `rust/conn/src/res/preview.rs`; a comment at both says the other must follow). Task 5 uses both.

- [ ] **Step 1: Failing tests** (`get_progress_test.dart`):
  - `gettingWords('a.png', 3355443, 12582912, 1153433)` is `'a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒'`; with rate null `'a.png 3.2 / 12 MB'`; rate 0 the same; `512000` of `921600` is `'500 / 900 KB'` (both in the unit of the size, by `memBytes`' rules); 90 s left `'还要 2 分钟'` (minutes rounded up), 3 h left `'还要 3 小时'` (from 2 h on), under 1 s `'还要 1 秒'`; size 0 is just the name.
  - `makingWords('a.mov', 40, 0)` is `'正在压缩 a.mov 40%'`; `makingWords('a.mov', 0, 1)` is `'排队压缩 a.mov（前面还有 1 个）'`.
  - `GetRate`: 0 MB at 0 s, 1 MB at 1 s, 2 MB at 2 s → 1 MB/s; then 2 MB still at 5.5 s → 0; samples older than 3 s do not count; one sample → null.
- [ ] **Step 2: Failing client tests.** Service: `get` sends `'progress': true`, passes `{'got','size'}` lines to `onProgress`, then gives the reply; an older service that sends only the reply works and calls nothing; `big` and errors as before. Hub: `res_get_progress` of its address reaches the get, one of another address does not, and no listener is told (as `res_put_progress`); `preview` sends `{'cmd':'res_preview','id','addr'}`, passes `res_preview_progress` to `onMaking`, completes with a `GotPreview`, or null for `original: true`; `stop` sends `res_stop` with the address.
- [ ] **Step 3: Failing `FileOpener` tests** (`open_file_test.dart`, fake clock): after 300 ms the note is `'正在取 a.png…（点这里取消）'` as today; progress turns it into `'正在取 a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒（点这里取消）'`; a get that ends within 300 ms says nothing even with progress; the second get after a size question has progress too.
- [ ] **Step 4: Run, see them fail.** `cd gui && nice -n 19 /Users/bruce/development/flutter/bin/flutter test test/term/get_progress_test.dart test/term/open_file_test.dart test/service_client_test.dart test/hub_client_test.dart`
- [ ] **Step 5: Implement.** `_ServiceGet` reads with `c.watch(cmd)` as `_ServicePut` does; a stream that ends without a reply is `brokenOff`. `HubClient` keeps `_gets` and `_previews` by address beside `_puts`. `FileOpener` keeps one `GetRate` per get and only changes the note once the 300 ms line is up.
- [ ] **Step 6: Run** Step 4 again and `flutter analyze`.
- [ ] **Step 7: Commit** `feat(term): 取文件时写出进度、速度和还要多久`

### Task 5: Pictures open as a preview, with 「原图」

**Files:**
- Modify: `gui/lib/view/show_copy.dart`, `gui/lib/view/viewer_page.dart`, `gui/lib/term/open_file.dart`, `gui/lib/ui/main_state.dart:701,757` (both `FileOpener(` calls get `previews: caps.systemOpen`)
- Test: `test/term/open_file_test.dart`, `test/view/viewer_page_test.dart`

**Interfaces:**
- Consumes: Task 4 `FilesApi.preview`, `GotPreview`, `gettingWords`, `makingWords`.
- Consumes: Task 4 `PreviewKind`, `previewKindOf`.
- Produces in `show_copy.dart`: `class PreviewOf { final PreviewKind kind; final int bytes, orig; final int? width, height; final bool opens; final Original original; }`; `ViewFile` gains `final PreviewOf? preview`; `abstract class Original { ValueListenable<String?> get note; Future<String?> fetch({required Future<bool> Function(int size) confirm}); void stop(); Future<String?> openThere(); }` (`fetch`: the path of the original here, or null when it was stopped, refused at the question or failed, with the words in `note`; `openThere`: what to tell, or null when the app went to that session).
- Produces: `FileOpener({…, bool previews = false})`.

- [ ] **Step 1: Failing `FileOpener` tests.**
  - `a_picture_is_previewed_on_a_phone`: `previews: true`, `a.png`: `preview` is asked, `get` is not, no size question; `view` gets a `ViewFile` with the preview's path, the source path and `preview.orig`; while it is made the note is `'正在压缩 a.png 40%（点这里取消）'`, queued `'排队压缩 a.png（前面还有 1 个）'`; bytes give the getting words.
  - `no_preview_means_the_original_as_before`: `done` null → `get` with `askOver` and `refs`, the three-button question when big, as today.
  - `a_computer_never_asks_for_a_preview` (`previews: false`), and `.gif`, `.pdf` never do.
  - `a_tap_after_cancel_asks_again`: stopping while it is made calls `stop` on the preview and says nothing; the next tap asks `preview` again.
  - A stale preview carries `staleLine`; a `FileError` from `preview` is said in the words of `_words`.
  - `Original.fetch`: over `askOver` it calls `confirm(size)` first (false: null, nothing got); progress goes to `note` as `gettingWords(name, got, size, rate)`; it gets with `refs: false`; `stop` breaks it off.
- [ ] **Step 2: Failing `ViewerPage` tests** with a fake `Original`: a picture with an image `preview` shows `'预览图 · 原图 6.2 MB'` and the button 「原图」 (`Key('viewer-original')`) in the top row; 「在远端打开」 (`Key('viewer-there')`) only with `opens`; a tap on 「原图」 over the limit shows `'a.png 有 6.2 MB'` with 「取消」「仍然下载」 only (no 「在远端打开」: it is on the page); while it comes the line shows `note` and a 「取消」 (`Key('viewer-original-stop')`); when it is here the picture is the original, the line and the button are gone, and 「分享」 shares the original; a failure leaves the preview and shows the words; at text scale 2.0 on a 320-wide screen the top row does not overflow (the label line wraps). A picture without `preview` looks as before.
- [ ] **Step 3: Run, see them fail.** `flutter test test/term/open_file_test.dart test/view/viewer_page_test.dart` (with `nice -n 19` and the full flutter path)
- [ ] **Step 4: Implement.** In `FileOpener.open`, after `meant`: when `previews` and `previewKindOf(f.path) != null`, the preview first; null → the code of today. The `Original` is a private class over the opener's `api`, `device`, `askOver`, `opens`, `openApp` and the `TermFile` (its 「在远端打开」 is `_openThere`'s logic). `showCopy` sends a video `preview` to `view` (Task 6 shows it); an image preview takes the usual way, so one too high (`isTooHigh`) goes to the system's preview without 「原图」. In the viewer the page's file becomes the original's `ViewFile` once it is here.
- [ ] **Step 5: Run** Step 3 again, `flutter analyze`.
- [ ] **Step 6: Commit** `feat(view): 手机和平板上点图片先看预览图，「原图」再取原文件`

### Task 6: The video preview page

**Files:**
- Create: `gui/lib/view/video_page.dart`, `gui/test/view/video_page_test.dart`
- Modify: `gui/lib/view/viewer_page.dart` (`openViewer` pushes `VideoPreviewPage` for a video `preview`)

**Interfaces:**
- Consumes: Task 5 `ViewFile.preview`, `PreviewOf`, `Original`; `mobileChannel.openFile`, `mobileChannel.share`.
- Produces: `class VideoPreviewPage extends StatefulWidget { const VideoPreviewPage(this.file, {super.key, this.play}); final ViewFile file; final Future<void> Function(String path)? play; }` (`play` null: `mobileChannel.openFile`).

- [ ] **Step 1: Failing tests.** The page shows the name, `'预览视频 · 720p · 12 MB（原视频 340 MB）'` (`720p` is the shorter of `width`/`height`; left out when they are unknown: `'预览视频 · 12 MB（原视频 340 MB）'`), the stale line when there is one, and the buttons 「播放」 (`Key('video-play')`), 「原视频」 (`Key('video-original')`), 「在远端打开」 only with `opens`, 「分享」 in the top row. 「播放」 plays the preview's path. 「原视频」 asks over the limit (`'a.mov 有 340 MB'`, 「取消」「仍然下载」), shows the progress line with 「取消」, and when it is here plays the original and the line says `'原视频取到了'`; then 「播放」 plays the original and 「原视频」 is gone. A `PlatformException` from playing says `'没有能播放它的应用'`. Every button is at least `phoneTap` high, and at text scale 2.0 on a 320-wide screen nothing overflows. Keys typed while it is up do not reach the session (`KeepKeys`, as the viewer).
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement** with the viewer's top row and tokens; the buttons wrap in a `Wrap`.
- [ ] **Step 4: Run** the new tests, `viewer_page_test.dart`, `flutter analyze`.
- [ ] **Step 5: Commit** `feat(view): 视频先看压缩版，能播放，「原视频」再取原文件`

### Task 7: Where previews may be opened, and what they take up

**Files:**
- Modify: `gui/ios/Runner/IosPlugin.swift` (`openFile`, `fromOthers` at line 209), `gui/ios/RunnerTests/RunnerTests.swift`, `gui/android/app/src/main/res/xml/file_paths.xml`, `gui/lib/files/from_store.dart`, `gui/lib/files/from_list.dart` (the words of 清空 only if they name 取来和送来 alone)
- Test: `test/files/from_store_test.dart`, `test/files/from_list_test.dart`

**Interfaces:**
- Produces: iOS `openFile` (and `share`, which takes any path today) accept a file below `Application Support/rapp/files/previews/` as they do one below `files/from/`: `static var gotHere: [URL]` with both, `fetched(path, in:)` tried for each. `openHtml` stays `files/from/` only. Android: `<files-path name="previews" path="rapp/files/previews/"/>`.
- Produces: `FromStore.bytes()` counts `files/from/` and `files/previews/`; `FromStore.clear()` empties both, with the same rules (a `.rapp-part` written in the last 10 minutes stays; nothing through a link); `list()` and `delete()` see `files/from/` only.

- [ ] **Step 1: Failing tests.** Dart: with a 3-byte copy in `files/from/1/d/a.png` and a 5-byte preview in `files/previews/1/d/a.png.jpg`, `list()` has one file, `bytes()` is 8, `clear()` frees 8 and leaves both trees empty; a fresh `.rapp-part` in `files/previews/` stays; a link in `files/previews/` to a file outside is removed as a link and its target is untouched; no `files/previews/` at all changes nothing. The settings row 「取到本机的文件 · 8 B」. Swift (RunnerTests, as the `fetched` tests there): a file in `previews/` opens, `previews/../x` and a link out of it do not.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Build and run.** `flutter test test/files`; `nice -n 19 scripts/build-android.sh debug`; the iOS RunnerTests the way the repo runs them (simulator), if this Mac's load allows, else write in the commit message that they were not run.
- [ ] **Step 5: Commit** `feat(files): 预览能用系统打开，算进占用的空间，清空时一起删`

### Task 8: Real-machine checks in the todo list

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1: Add a section** `## 会话资源 · 预览和进度（feat/res-preview，2026-12-10）` above `## 会话资源第 4 段`, shaped like it: the spec line, the plan line, one `[x]` line of what is done, then the checks (A is the Mac with the file, B looks at it; both on the same new version):
  - [ ] 1 A 的终端里做一张 12 MB 的 PNG（截一张长图，或 `sips -z 4000 6000` 放大一张），交出来。iPhone 上点它：一两秒内看到预览图，上面写「预览图 · 原图 12 MB」，小字看得清。点「原图」：写出进度、速度、还要多久，取到后就地换成原图，按钮没了
  - [ ] 2 同一张图再点一次：马上出来，不再压缩。A 上改一下这张图再点：重新做了一张
  - [ ] 3 A 上录一段 1 分钟以上的屏（几百 MB 的 `.mov`），交出来。手机点它：写「正在压缩 … 40%」，做完出现视频页，「播放」能播；「原视频」先问大小，取的时候有进度。压缩时取消，过一会再点：不用从头等
  - [ ] 4 连点两个大视频：第二个写「排队压缩 …（前面还有 1 个）」。压缩时 A 上正在干活的 AI 不明显变慢（活动监视器里 `avconvert` 是低优先级）
  - [ ] 5 Mac 上点 A 的一个 50 MB 文件：提示里有「3.2 / 50 MB · 速度 · 还要 N 秒」，点提示取消；再点一次接着传
  - [ ] 6 对方是 Linux 或 Windows 的终端：手机点图片照旧取原文件，有进度
  - [ ] 7 A 离线后在手机上点取过预览的图：打开以前的预览，写明是什么时候取的
  - [ ] 8 iPad、安卓各做一次第 1、3 条；安卓上「播放」用系统播放器
  - [ ] 9 设置里「取到本机的文件」的大小算上了预览；「清空」后预览也没了，「取到本机的文件」列表里从来没有预览
  - [ ] 10 A 的 `~/rapp/local/previews/` 超过 2 GB 时，最久没看过的先删
  - [ ] 11 对方装的是上一个版本：手机点图片照旧取原文件，有进度
  - Then the known limits: no previews made on Linux and Windows; a computer always gets originals; a GIF has no preview; the first tap on a long video waits for it to be made; a `rapp res get` from the command line shows no progress.
- [ ] **Step 2: Commit** `docs(todo): 会话资源预览和进度的实机检查`

### After the tasks

- [ ] Whole-branch review, then the full gate one at a time with `nice -n 19`: swift, `cargo test --workspace --no-fail-fast`, clippy `-D warnings`, `flutter analyze`, `flutter test`, Android debug, iOS simulator; then `git merge main` into the branch and `git merge --no-ff feat/res-preview` into local `main` with `merge: 取文件的进度，图片和视频先看预览（feat/res-preview）`.

## Rulings

Settled without anyone to ask; each with what it costs if it is wrong.

1. **Wire names.** `res_preview` with `offset`/`ui`; replies `making`+`pct`+`ahead`, `original`, `no preview`, or the `res_get` head plus `orig`/`w`/`h`. Wrong: a rename later needs both names accepted for a release.
2. **A preview copy is known by the preview's size and the original's mtime.** The getter re-gets when the original changed. Wrong: a preview remade with exactly the same byte size for the same original is not fetched again; it shows the same picture anyway.
3. **The giver's cache mirrors the path** (`local/previews/<below(path)>.<ext>` + `.json`), no hash: the service has no hashing crate. Wrong: very long paths may hit the file-name limit; those files get `no preview` and the original.
4. **“不值得做” is remembered on disk, failures only in memory** until the file changes or the service restarts. Wrong: a passing failure (disk full) stays until then; the person still gets the original.
5. **The converter reads the path `open` gave**, with a same-file check (device, inode, size, mtime, no link) before and after. Wrong: a swap and swap-back inside one conversion goes unseen; the window is seconds and only a program on that Mac could do it.
6. **Low priority is `taskpolicy -b`** (background CPU and disk), not `nice`. Wrong: conversions take longer on a busy Mac; the person sees the percentage.
7. **Polls that only say `making` write no trace line and no access record**; the end writes one of each. Wrong: the trace cannot show how long a person waited.
8. **The hub first checks a copy of the original that is already here** (`ask_over: 0`) and opens that instead of a preview. Wrong: one more round trip when a stale copy exists.
9. **The getter polls once a second and gives up after 15 minutes** of `making` (the giver's own limit is 10 minutes from its turn; a queue can add more). Wrong: a long queue on a slow Mac ends in “做不了” and the size question.
10. **「在远端打开」 leaves the size question only where the question comes from a preview page**; files without previews keep the three buttons. Wrong: one more place to change.
11. **The quiet time stays 300 ms** (“不到 1 秒的取照旧什么都不说” read as “as today”). Wrong: one constant.
12. **Speed is over the last 3 s; minutes are rounded up; hours from 2 h.** Wrong: words change, nothing else.
13. **The video’s “720p” comes from the MP4’s own track header**, left out when it cannot be read. Wrong: a label goes missing.
14. **Deleting an original in 「取到本机的文件」 leaves its preview**; previews go with 「清空」 and count in the size. Wrong: a few MB stay until 清空.
15. **No previews in the CLI, on computers, or from 资源页** (spec 不做). `rapp res get` gets no progress either. Wrong: a later small change.
