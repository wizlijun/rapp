# 会话资源 §19：终端里的文件夹点开看 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A folder written on a terminal's screen (or handed over with `rapp res add <文件夹>`) is underlined like a file; a tap opens one folder page (phone, tablet, computer) that lists that one level, opens its files exactly as a terminal tap does, and enters only subfolders that are themselves on the session's list.

**Architecture:** A list item may be a folder (`Grant.dir`, wire `"dir": true`), found by the screen look and `res_add`, listed only to an asker that says `dirs`. A new op `res_dir` lists one folder behind the same gate and check point; the check point lets a person's tap read a non-hidden file whose real parent is a tapped folder item, and that file then joins the list as a tapped `screen` item. The app gets `FilesApi.listDir` and a `FolderPage`; `openTarget` sends folder targets there, and files on the page go through the same `FileOpener.open`.

**Tech Stack:** Rust (tokio, serde_json); Dart/Flutter.

**Spec:** `docs/superpowers/specs/2026-12-07-rapp-session-resources-design.md` §19 (what exists: §4.4, §14, §16–§18)

## Global Constraints

- 不改版本号，不打 tag，不推送，不发版。
- 给用户看的字都是中文，短，用界面上的词；只用 `RappTokens`，手机上能点的至少 `phoneTap` 高。
- File contents and paths never go into the run log or the access record (`log_request` gets the op and result only); paths go only into `res-log`.
- Every read of a file goes through `rust/service/src/res/local.rs::open` (`may_read`); every folder listing through the new `may_list`. No second check anywhere.
- Wire changes are additive: older devices ignore `dirs` and answer `res_dir` with `unknown op`; new fields are left out when unset (`skip_serializing_if`).
- Nothing inside `cfg(windows)` changes. Windows rules are plain text functions with a `windows: bool` parameter (as `screen.rs::resolve_on`), tested on every platform.
- Tests that use real paths (tempdirs, links, canonicalize) are `#[cfg(unix)]`: on Windows canonical paths are `\\?\C:\…` and break them. `rust/testkit/tests/res.rs` is already `#![cfg(unix)]`.
- Shared, loaded Mac: every build and test with `nice -n 19`, one at a time, no stress tests. `cargo` (`~/.cargo/bin`) runs in `rust/`; `flutter` is `/Users/bruce/development/flutter/bin/flutter`, run in `gui/`.
- No task touches `gui/android/` or `rust/android-ffi/`; if one ends up doing so, run `scripts/build-android.sh debug` before the merge.
- `rust/host-core` mirrors no `res_*` op (checked: `rg "res_|Res[A-Z]" rust/host-core` is empty); `res_dir` is answered by `rust/service`, so host-core and its samples do not change.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A link inside a tapped folder that leads out of it, or a folder replaced by a link after it was listed: nothing outside the folder's real path is read. (Task 2: `a_file_in_a_tapped_folder` rows 6–7; Task 4: `entries_table` skips links; `may_list_table` link row)
2. A folder of 100 000 entries, or one on a mount whose server is gone: the page gets 1000 rows and 「还有 N 项没列出」 or 「这个文件夹读不了」 within 10 s; the session's list is never held up. (Task 4: `a_folder_that_hangs_answers_cannot_read`, `entries_table` cap rows)
3. Mixed versions: an old app never sees a folder item (it would tap it as a file); a new app on an old device shows no folder underline and the page says 「对方版本太旧」. (Task 3: `folders_only_for_who_asks`; Task 4: `old_device_has_no_res_dir`; Task 5: `list_dir_words`)
4. Words on the screen that are home, root or system folders (`~/`, `/`, `/usr/bin`, `/Applications`), `Foo.app`, and `and/or`-like text: no underline and no `rapp res add`. (Task 2: `excluded_table`; Task 3: `no_system_folder_or_bundle_is_listed`)
5. Names with blanks, Chinese, a leading `-`, or bytes that are not UTF-8: the first three list, open and join the list under their real path; the last is skipped. (Task 4: `entries_table`)

---

### Task 1: The terminal worker writes folders as candidates

**Files:**
- Modify: `rust/term/src/paths.rs` (`keep`, tests)

**Interfaces:**
- Produces: `written(text, cols, windows)` unchanged in signature; it now also gives folder-like writings. The service decides what is real.

- [ ] **Step 1: Failing tests.** In `the_four_ways_to_write_a_path` move `"and/or"`, `"docs/"`, `"1/2"` out of the `no` list. New `folders_are_written_four_ways`: each of `docs/`, `out/images`, `/tmp/x`, `~/proj`, `out/images/` in `"see {p} now"` gives exactly `[p]`; `"docs/."` and `"(docs/)"` give `["docs/"]`. Still nothing for `reports`, `a.md`, `/`, `~/`, `./`, `../`, `//a/b`, `https://x.com/a/`. Windows (`written(_, 80, true)`): `r"C:\a\b\"` gives `[r"C:\a\b\"]`, `r"out\img"` gives `[r"out\img"]`.
- [ ] **Step 2: Run, see them fail.** `nice -n 19 cargo test -p rapp-term paths`
- [ ] **Step 3: Implement in `keep`.** A trailing separator no longer refuses; a string that is only a prefix (`/`, `~/`, `./`, `../`, or only separators) is refused; a relative string with a separator anywhere is kept (the "last part has an extension" rule goes). Bare names stay out. Keep `MAX`, `MAX_LEN`, URL and `//` rules.
- [ ] **Step 4: Run, see them pass** (same command, whole module green).
- [ ] **Step 5: Commit** `feat(term): 屏幕上像文件夹的写法也交给服务去认`

### Task 2: Folder items, excluded folders, and the check point (pure units)

**Files:**
- Modify: `rust/service/src/res/grants.rs`, `rust/service/src/res/check.rs`; every `Grant { … }` literal in `rust/service/src/res/{there,serve,screen,local,check,grants}.rs` adds `dir: false`

**Interfaces:**
- `Grant` gains `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub dir: bool`. `Grants::said` no longer counts `dir` items. `Grants::mark_ok(term, path)` also marks a `dir` item of any `how` that is not `ok` yet (true only the first time; bumps `turn`). New `pub fn add_tapped(&self, term: &str, path: PathBuf, at: u64) -> bool`: a file a person opened from a folder page joins as `Grant { how: Screen, ok: true, dir: false, by: term, seen: None }`; already listed: as `mark_ok`; full list: drops as a handed-over add does; bumps `turn` (it is kept in the file).
- Produces in `check`: `pub fn excluded_dir(canon: &Path, home: &Path) -> bool` = `excluded_on(&canon.to_string_lossy(), &home.to_string_lossy(), cfg!(windows), cfg!(any(target_os = "macos", windows)))`; `fn excluded_on(path: &str, home: &str, windows: bool, blind: bool) -> bool` by text: strip a `\\?\` drive prefix, split on `/` (and `\` when `windows`), drop empty parts, lowercase when `blind`, compare part lists. The folders are exactly those in `excluded_table` below (spec §19 item 1); `/usr/local` and below are not excluded.
- Produces in `check`: `may_read` keeps its signature. Row 3 becomes: a non-`dir` item with the canonical path, **or** `a.ui` and the file name does not start with `.` and `canon.parent()` is a `dir` item with `ok`. Only that parent: a grandchild is not. When the file is gone, the same parent rule (on `lexical`/`nearest`) gives `Gone` instead of `NotHandedOver`. Rows 4–6 unchanged.
- Produces in `check`: `pub fn may_list(a: &Ask) -> Result<PathBuf, Refuse>` (`a.ui` ignored): `NoSession`; canonicalize fails → `Gone` when a `dir` item has the lexical/nearest path, else `NotHandedOver`; no `dir` item with the canonical path → `NotHandedOver`; `denied` or `excluded_dir` → `Denied`; not a directory now → `Gone`; else `Ok(canon)`.

- [ ] **Step 1: Failing tests.**
  - grants: `said_counts_no_folders` (said `/a` file + said `/d` with `dir: true` → `said == 1`); `a_folder_is_kept_with_dir` (a save of a `dir` item writes `"dir":true`, a file item writes no `dir` key; a file without `dir` loads as `dir: false`, in the style of the existing load tests); `mark_ok_marks_a_handed_over_folder` (said `dir` item: first `mark_ok` true and `ok`, second false; a said file item: false); `add_tapped_table` (new path → true, `Screen`, `ok`, `unsaved()`; untapped `Screen` item → true, now `ok`; said item → false, unchanged; 500 said items → true, `/s0` gone).
  - check: `excluded_table` with `excluded_on` (`blind: false`, home `/Users/u`) true for `/ /Users /Users/u /home /Library /Applications /private /private/var /var /opt /Volumes /System /System/Library/Fonts /usr /usr/bin /bin /sbin/x /etc /private/etc/ssh /dev /proc/1 /sys/class`; false for `/usr/local /usr/local/lib /tmp/x /private/tmp/x /Users/u/proj /Library/Fonts /opt/homebrew /Volumes/USB /var/log`. `windows: true, blind: true`, home `C:\Users\u`: true for `C:\` `D:\` `C:\Windows` `c:\windows\system32` `C:\Program Files` `C:\Program Files (x86)` `C:\Users` `C:\Users\u` `\\?\C:\Windows`; false for `C:\Program Files\App` `C:\Users\u\proj` `D:\work`. With `blind: true` on unix text `/SYSTEM/x` is true, with `false` it is false.
  - check, `#[cfg(unix)]` `a_file_in_a_tapped_folder` (env as the existing tests; `d/b.md` and `d/x/c.md` exist, the list holds only `dir(root/d, Screen, ok: true)`): 1 `b.md` with `ui` → `Ok(root/d/b.md)`; 2 without `ui` → `NotHandedOver`; 3 the folder not `ok` → `NotHandedOver`; 4 `d/x/c.md` → `NotHandedOver`; 5 `d/.env` → `NotHandedOver`; 6 link `d/l.md` → `root/e/o.md` → `NotHandedOver`; 7 link `d/m.md` → `d/b.md` → `Ok(root/d/b.md)`; 8 a said `dir` item with `ok` works as 1; 9 `b.md` removed → `Gone`; 10 `d/x` itself → `Gone` (not a file).
  - check, `#[cfg(unix)]` `may_list_table`: untapped `dir` item `root/d` → `Ok(root/d)`; `root/e` unlisted → `NotHandedOver`; `root/d` listed as a file item → `NotHandedOver`; `d/x` (parent tapped) → `NotHandedOver`; not alive → `NoSession`; `d` removed → `Gone`; `d` replaced by a file → `Gone`; `dir` item on `data/local` → `Denied`; asked through link `root/l` → `root/d` → `Ok(root/d)`.
- [ ] **Step 2: Run, see them fail.** `nice -n 19 cargo test -p rapp-service res::`
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4: Run, see them pass** (same command; all of `res::` green).
- [ ] **Step 5: Commit** `feat(res): 清单里可以有文件夹，点开过的文件夹里的文件人点了能取`

### Task 3: Folders on the screen and from `rapp res add` reach the list, for who asks

**Files:**
- Modify: `rust/service/src/res/local.rs` (`fit_dir`, `Disk`, `add`, `list`/`list_on`), `rust/service/src/res/screen.rs` (`Shown`, `found`, `look`), `rust/net/src/msg.rs` (`Op::ResList`), `rust/conn/src/res/fetch.rs` (`made_anew`, `referred`), `rust/service/src/res/serve.rs` (`request`, `list_of`), `rust/service/src/ipc.rs` (`res_ls`), `rust/hub/src/res.rs` (`list`), `rust/cli/src/res.rs` (`ls`, `table`); every `Op::ResList { term }` pattern/literal (`rust/conn/src/dial.rs`, `rust/hub/src/link.rs` tests)

**Interfaces:**
- Consumes: Task 2's `Grant.dir`, `excluded_dir`, `said`.
- Produces: `Op::ResList { term: String, #[serde(default, skip_serializing_if = "std::ops::Not::not")] dirs: bool }`, wire `{"op":"res_list","term","dirs"?:true}`.
- Produces in `local`: `pub(super) fn fit_dir(path: &Path, home: &Path, data: &Path) -> Result<PathBuf, &'static str>`: not absolute or no such path → `no file`; `denied` (told first, as `fit`) or `excluded_dir` → `denied`; not UTF-8 → `no file`; not a directory, or a directory whose name ends in `.app` (any case) → `not a file`; else the canonical path. `Disk` gains `fit_dir: FitDir` (`type FitDir` = `fit_dir`'s signature) and `dir_there: fn(&Path) -> bool` (a directory still at that canonical path; a link in its place is not). `pub async fn list(state, term: &str, dirs: bool) -> Value`; `list_on(disk, state, term, dirs)`.
- `add`: tries `fit`; on `not a file` tries `fit_dir`; a folder is added as `Said` with `dir: true` and its `added` entry has `"dir": true`; the trace line is the same.
- `screen::found`: same fallback; `Shown` gains `dir: bool`; a folder is `Shown { size: Some(0), dir: true, … }` and goes on the list with `dir: true`. `MAX_FILES` counts folders too.
- List item of a folder: `{"addr","path","how","by","at","size":null,"exists":<dir_there>,"dir":true,"seen"?}`; only when `dirs`. Untapped and handed-over folders not on the screen are checked with `dir_there` in the same `sizes` turn.
- `made_anew` keeps `"dir": true` when the device wrote exactly `true`. `referred` asks with `dirs: false`.
- IPC `res_ls` passes `cmd["dirs"] == true` to `local::list` and `serve::list_of(state, id, term, dirs)`. Hub `{"cmd":"res_ls","id","term","dirs"?}` passes it on. The CLI sends `"dirs": true`; `table` writes `文件夹` in the size column of a folder (`文件夹没了` when `exists` is false).

- [ ] **Step 1: Failing tests.**
  - msg: `{"op":"res_list","term":"t","dirs":true}` round-trips; `dirs: false` is left out; `{"op":"res_list","term":"t"}` parses with `dirs: false`.
  - local, `#[cfg(unix)]` `folders_only_for_who_asks`: worker answers `paths ["docs/", "out/images", "./a.md"]` with `cwd` a tempdir holding `docs/`, `out/images/`, `a.md`; `list_on(…, dirs: true)` items by name: `docs` (`size` null, `exists` true, `dir` true, `seen ["docs/"]`), `images` (`seen ["out/images"]`), `a.md` (size 1); with `dirs: false` only `a.md`, and `state.res.list(T)` still has 3.
  - local, `#[cfg(unix)]` `no_system_folder_or_bundle_is_listed`: paths `["/usr/bin", "/", "~/", "./Foo.app"]` with `Foo.app/` in cwd → no items with `dirs: true`; `add` of `Foo.app` → skipped `not a file`; `add` of `/usr` → skipped `denied`.
  - local, `#[cfg(unix)]` `a_handed_over_folder`: `add` of `<tmp>/out` → `added[0]["dir"] == true`, `said == 0`; after `rmdir` the item has `exists: false`.
  - fetch: `made_anew` keeps `"dir": true`, drops `"dir": "yes"`.
  - cli: `table` of a folder item gives a row with `文件夹`.
- [ ] **Step 2: Run, see them fail.** `nice -n 19 cargo test -p rapp-net msg`, then `-p rapp-service res::`, `-p rapp-conn res`, `-p rapp-cli res`
- [ ] **Step 3: Implement** as in Interfaces; update every `Disk { fit, size_of }` (now with `fit_dir, dir_there`) and `Op::ResList` site.
- [ ] **Step 4: Run, see them pass**, plus `nice -n 19 cargo test -p rapp-hub` and `-p rapp-testkit --test res` (the old list tests must stay green: none of them asks for `dirs`).
- [ ] **Step 5: Commit** `feat(res): 屏幕上的文件夹和交出的文件夹进清单，只列给认识文件夹的一方`

### Task 4: `res_dir` lists one folder; files opened from it join the list

**Files:**
- Create: `rust/service/src/res/dir.rs`, `rust/conn/src/res/dir.rs`
- Modify: `rust/net/src/msg.rs` (`Op::ResDir`), `rust/service/src/res/{mod,serve,local}.rs`, `rust/service/src/peer.rs:336`, `rust/service/src/ipc.rs` (`res_dir`), `rust/conn/src/res/mod.rs`, `rust/conn/src/dial.rs` (`reply_limit`), `rust/hub/src/link.rs` (`reply_limit`, `aside`), `rust/hub/src/res.rs`, `rust/hub/src/lib.rs`, `rust/service/src/workers.rs` (comment), `rust/testkit/tests/res.rs`

**Interfaces:**
- Consumes: Task 2's `may_list`, `add_tapped`, `mark_ok`; Task 3's list.
- Produces: `Op::ResDir { term: String, path: String }`, wire `{"op":"res_dir","term","path"}`; no `ui`. Reply `{"ok":true,"path":<canonical folder>,"items":[{"name","path","dir"?:true,"size"?,"mtime","enter"?:true}],"more"?:N}` or a refusal (`no session`, `not handed over`, `denied`, `gone`, `cannot read`, the terminal gate's).
- Produces in `rapp_conn::res::dir`: `pub const MAX_ENTRIES: usize = 1000`; `pub const RES_DIR_LINE: usize = 8 << 20`; `pub fn listed_anew(reply: &Value, id: &str, term: &str) -> Value`: `{"ok":true,"path","items":[{"name","path","addr","dir"?,"size"?,"mtime"?,"enter"?}],"more"}`, keeping an entry only when `name` is non-empty, has no `/` or `\`, does not start with `.`, and `path` ends with `name`; `size` only on files, `enter` only on folders; at most `MAX_ENTRIES` (the rest go into `more`); a refusal as `err(word)`.
- Produces in service `dir`: `pub async fn list(state: &Arc<State>, term: &str, path: &str, from: (&'static str, Option<String>)) -> Value`, testable as `list_on(read: Read, …)` with `type Read = fn(&Path, &[Grant]) -> std::io::Result<(Vec<Value>, u64)>`; `fn entries(dir: &Path, grants: &[Grant]) -> std::io::Result<(Vec<Value>, u64)>` (blocking). `const DIR_WAIT: Duration = Duration::from_secs(10)`: `may_list` + read in `spawn_blocking`; over the wait → `cannot read`. Then `mark_ok(term, canon)` — the first time also `log::tapped` — and one trace line every time, refusals too: `{"ts","op":"dir","dir":<from.0>,"peer":<from.1>,"term","path","bytes":0,"how":<the item's how or null>,"ui":true,"result":<"ok" or the refusal>}`; then `saved`.
- `entries`: kind from `DirEntry::file_type()` (links not followed); skip links, names starting with `.`, names that are not UTF-8, anything not a regular file or directory, directories ending in `.app` (any case); unreadable entries are skipped. Folders first, then files, each by name lowercased then as is. Only the kept first `MAX_ENTRIES` are `stat`ed (`size` for files, `mtime` ms for both); `more` = the rest. `enter: true` on a folder whose path is a `dir` item of the list. Entry `path` = folder canonical path joined with the name.
- `local::open`: after `may_read` with `ui`, `if mark_ok(…) || add_tapped(…)` → `log::tapped` + `save` (one condition, so one `ok` line).
- `serve::request`: `Op::ResDir` behind `crate::term::allowed`, `in_time(ANSWER_WAIT, …)`, `log_request(state, peer, json!({"op": "res_dir"}), &r)` (op and result only), `from = ("out", peer.id)`. `peer.rs` routes `ResDir` with the other `Res*`. `dial.rs`/`link.rs` `reply_limit`: `ResDir → RES_DIR_LINE`; `link.rs::aside` includes `ResDir`.
- IPC `{"cmd":"res_dir","addr"}`: address of this device → `dir::list(…, ("local", None))`; another → `crate::pipe::request(state, id, &Op::ResDir{…})` within 25 s (`no reply` after), the reply through `listed_anew`; `unknown op` passes as is. This device's own answer goes through `listed_anew` too.
- Hub `{"cmd":"res_dir","id","addr"}` → `{"event":"res_dir","id","path","items","more"}`; a refusal bails with its word (`unknown op` included).

- [ ] **Step 1: Failing tests.**
  - msg: `{"op":"res_dir","term":"t","path":"/p"}` round-trips.
  - conn dir: `listed_anew_table`: entries `{"name":"a.md","path":"/d/a.md","size":3,"mtime":5}` kept with `addr == res_addr::format(id, term, "/d/a.md")`; `{"name":"sub","path":"/d/sub","dir":true,"enter":true,"size":9}` kept without `size`; dropped: name `""`, `".env"`, `"a/b"`, path `/d/x.md` with name `y.md`; `enter` on a file is dropped; 1003 good entries → 1000 and `more == 3 + given more`; `{"error":"unknown op"}` → `err("unknown op")`.
  - service dir, `#[cfg(unix)]` `entries_table`: a folder with `b.md` (3 bytes), `A.txt`, `报告 1.md`, `-x.md`, `.env`, `sub/`, `Zed/`, `Foo.app/`, link `l.md → b.md`, and a file named with bytes `[0x66, 0xff]` (only where the file system takes it: APFS refuses, then that part is skipped); list holds `sub` as a `dir` item → names in order `["sub", "Zed", "-x.md", "A.txt", "b.md", "报告 1.md"]` (folders first; files by lowercase name, as Rust orders `str`), `sub.enter` true, `Zed` without `enter`, `b.md.size == 3`, every `mtime > 0`, `more == 0`. With 1001 files and 2 folders: 1000 entries, both folders first, `more == 3`.
  - service dir, `a_listing_is_a_tap` (`#[cfg(unix)]`, local.rs's `service` helper): an untapped screen `dir` item → `ok`; trace has one `ok` line and one `dir` line `{"op":"dir","dir":"local","peer":null,"term":T,"path":<canon>,"bytes":0,"how":"screen","ui":true,"result":"ok"}` (`ts` aside); a second listing adds only a `dir` line; an unlisted folder → `not handed over` and a `dir` line with that result.
  - service dir, `a_folder_that_hangs_answers_cannot_read`: a `Read` that blocks while `<folder>.hold` exists (as `held` in local.rs tests), paused time → `err("cannot read")` after `DIR_WAIT`; the session's `list_on` still answers meanwhile.
  - testkit `a_folder_on_the_screen_opens_one_level` (A with the real worker, C another device; new `Rig::shows_dirs` = `shows` asking with `"dirs": true`): A shows `docs/` (holding `a.md`, `.env`, `sub/`); C `res_ls` with `dirs` has `docs` with `"dir":true`, `"seen":["docs/"]`, without `dirs` none; C `res_dir` → names `["sub", "a.md"]`, `sub` without `enter`; C `res_get` of `docs/a.md` without `ui` → `not handed over`; with `ui` → ok and the bytes; then A's `res_ls` has `a.md` as `screen` with `ok` in `kept()`, and a plain get now works; `.env` with `ui` → `not handed over`; `res_dir` of `docs/sub` → `not handed over`; A's trace has `dir` and `ok` lines; `a.log_has_no("a.md")`.
  - testkit `old_device_has_no_res_dir`: `fake_device` answering `unknown op` → C's IPC `res_dir` gives `err("unknown op")`.
- [ ] **Step 2: Run, see them fail.** `nice -n 19 cargo test -p rapp-net msg`, `-p rapp-conn res`, `-p rapp-service res::`, `-p rapp-testkit --test res folder`, `-p rapp-testkit --test res res_dir`
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4: Run, see them pass**, then `-p rapp-hub` and the whole `-p rapp-testkit --test res` once.
- [ ] **Step 5: Commit** `feat(res): 列文件夹（res_dir），从文件夹页取的文件进清单`

### Task 5: The app knows folders (`FilesApi`)

**Files:**
- Modify: `gui/lib/term/files_api.dart`, `gui/lib/service_client.dart` (`ServiceFiles`), `gui/lib/hub_client.dart` (`HubFiles`), `gui/lib/term/term_files.dart` (`_merge`), the fakes that implement `FilesApi`: `gui/test/phone/files_sheet_test.dart`, `gui/test/view/beside_test.dart`, `gui/test/term/term_port_attach_test.dart`, `gui/test/term/open_file_test.dart`, `gui/test/term/term_files_state_test.dart`
- Test: `gui/test/service_client_test.dart`, `gui/test/hub_client_test.dart`, `gui/test/term/term_files_test.dart`, `gui/test/term/files_api_test.dart` (create)

**Interfaces:**
- Consumes: Task 3/4 wire shapes.
- Produces: `TermFile` gains `final bool dir` (`this.dir = false`; `fromJson`: `v['dir'] == true`; in `==`/`hashCode`). `TermFiles._merge` carries `dir` in all three `TermFile(…)` it builds.
- `class DirEntry { final String name, path, addr; final bool dir, enter; final int? size, mtime; }`; `class DirListing { final String path; final List<DirEntry> entries; final int more; static DirListing from(Map<String, dynamic> m) }` — throws `FileError('bad reply')` without a `path` string or an `items` list; an entry without `name`/`path`/`addr` strings is left out.
- `FilesApi.listDir(String device, String addr) → Future<DirListing>`, fails with `FileError`. `ServiceFiles`: `{'cmd':'res_dir','addr'}` on its own connection; `unknown cmd` → `FileError(oldService)`, other refusals → `FileError(word)`. `HubFiles`: `_request({'cmd':'res_dir','id':device,'addr':addr}, 'res_dir')`, `HubException` → `FileError(e.message)`. Both `list` calls now send `'dirs': true`.
- Each test fake gets `listDir` that throws `FileError('unknown op')` unless the test needs more.

- [ ] **Step 1: Failing tests.** `files_api_test`: `TermFile.fromJson({'addr':'a','path':'/d','dir':true}).dir` is true, `'dir':'yes'` false; `DirListing.from` of a reply with two entries (`sub` folder with `enter`, `a.md` size 3 mtime 5) and `more: 2` gives them in order and `more == 2`; missing `more` → 0; `{'items':[]}` without `path` throws `FileError` `bad reply`. `service_client_test`: `list` sends `dirs: true`; `listDir` sends `{'cmd':'res_dir','addr':'rapp://…'}`; an `unknown cmd` refusal fails with `oldService`. `hub_client_test`: `listDir` sends the hub command with `id` and `addr` and maps a `res_dir` event; an error `unknown op` fails with `FileError('unknown op')`; `list` sends `dirs: true`. `term_files_test`: an answer whose item has `dir: true` gives a `files` entry with `dir` true.
- [ ] **Step 2: Run, see them fail.** `nice -n 19 flutter test test/term/files_api_test.dart test/service_client_test.dart test/hub_client_test.dart test/term/term_files_test.dart`
- [ ] **Step 3: Implement** as in Interfaces; update the fakes.
- [ ] **Step 4: Run, see them pass**, plus `nice -n 19 flutter analyze`.
- [ ] **Step 5: Commit** `feat(app): 文件清单认识文件夹，能问一个文件夹里有什么`

### Task 6: The folder page, and taps that lead to it

**Files:**
- Create: `gui/lib/term/folder_page.dart`, `gui/lib/term/file_row.dart`, `gui/test/term/folder_page_test.dart`
- Modify: `gui/lib/term/open_file.dart` (`openTarget`, `FileOpener`), `gui/lib/term/term_select.dart` (`FileTarget`), `gui/lib/ui/main_state.dart` (both `FileOpener(` sites), `gui/lib/phone/files_sheet.dart` (row only), `gui/test/term/open_file_test.dart`, `gui/test/term/term_select_test.dart`

**Interfaces:**
- Consumes: Task 5's `TermFile.dir`, `DirListing`, `FilesApi.listDir`.
- Produces: `FileTarget(this.file, this.written, {this.inFolder = false})`: from a folder page; `FileOpener.open` then skips `meant` (it is on no screen). `FileOpener` gains `final String deviceName` (`this.deviceName = ''`; `main_state` passes `deviceName(id)` / `deviceName(device)`) and `Future<DirListing> listDir(String addr) => api.listDir(device, addr)`.
- `openTarget`: `case FileTarget(:final file) when file.dir` → `openFolder(context, opener, file, phoneEnter: phoneEnter)` (nothing when `opener` is null), before the file case.
- `Future<void> openFolder(BuildContext context, FileOpener opener, TermFile folder, {void Function(String key)? phoneEnter})` pushes `MaterialPageRoute(builder: (_) => FolderPage(…))` on `Navigator.of(context)` (phone, tablet and computer alike; the computer pushes pages this way already, e.g. `HostProfilePage`).
- `FolderPage({required FileOpener opener, required TermFile folder, void Function(String key)? phoneEnter})`: top: 「返回」, the folder's name (last part of `path`, trailing separators cut), `opener.deviceName` muted. Body while asked: empty; failed: the words below and 「再试一次」; empty: 「这个文件夹是空的」; rows in the order given; after them, when `more > 0`: 「还有 ${more} 项没列出」. Bottom: `opener.note` as in the files sheet (tap = `opener.stop`), and for 5 s the page's own hint.
- A file row: name; muted `memBytes(size)` and `phoneWhen(mtime ~/ 1000, now)`; tap → `openTarget(context, FileTarget(TermFile(addr, path, size), path, inFolder: true), opener, phoneEnter: phoneEnter)` — so progress, the size question, previews and 「在远端打开」 are the terminal's. A folder row: name; muted time; with `enter` a tap pushes `FolderPage` for `TermFile(addr, path, dir: true)` (back pops one level); without, `t.muted` text and a tap shows 「这个文件夹没在屏幕上出现过」.
- `FileRow({Key? key, required String name, required String detail, VoidCallback? onTap, bool greyed = false})` in `file_row.dart`, at least `phoneTap` high on a phone; `files_sheet.dart` rows use it (one row design).
- Words of a failed listing, `String dirWords(String? why)`: `unknown op`/`old version` → 「对方版本太旧」; `oldService` → 「本机的 rApp 服务太旧，重启 rApp 再试」; `not handed over`/`needs a person` → 「这个文件夹不在清单里了」; `gone` → 「文件夹已经不在了」; `denied` → 「这个位置的文件夹不能看」; `cannot read` → 「这个文件夹读不了」; `offline` → 「连不上对方」; `no session` → 「那个终端已经结束」; else 「没有列出来」.

- [ ] **Step 1: Failing tests.**
  - `term_select_test`: with a `TermFile(dir: true, seen: ['docs/'])`, `targetsIn('see docs/ now', files: …)` has one `FileTarget` at 4–9 whose `file.dir` is true.
  - `folder_page_test` (fake `FilesApi` answering `listDir`): header shows `report` for `/w/out/report/` and the device name; rows `sub`, `old`, `a.png` in that order; `a.png` row shows its size; `more: 3` shows 「还有 3 项没列出」; empty shows 「这个文件夹是空的」; `unknown op` shows 「对方版本太旧」 and 「再试一次」 asks again; tap on `old` (no `enter`) shows 「这个文件夹没在屏幕上出现过」 and asks nothing; tap on `sub` asks `listDir` for its `addr` on a new page, 「返回」 shows `report` again; tap on `a.png` calls `api.get` with `a.png`'s `addr` and the fake's `meant` is never called; with `textScaler` 2.0 on a 320-wide phone nothing overflows.
  - `open_file_test`: `openTarget` with a `FileTarget` whose file has `dir: true` pushes a `FolderPage` and gets nothing; with `opener` null does nothing.
  - `files_sheet_test` stays green on `FileRow`.
- [ ] **Step 2: Run, see them fail.** `nice -n 19 flutter test test/term/folder_page_test.dart test/term/open_file_test.dart test/term/term_select_test.dart test/phone/files_sheet_test.dart`
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4: Run, see them pass**, plus `nice -n 19 flutter analyze` and `flutter test test/term test/phone`.
- [ ] **Step 5: Commit** `feat(app): 文件夹页：点终端里的文件夹看这一层，点文件和终端里一样打开`

### Task 7: The phone's list sheet shows folders

**Files:**
- Modify: `gui/lib/phone/files_sheet.dart`, `gui/test/phone/files_sheet_test.dart`

**Interfaces:**
- Consumes: Task 5 `TermFile.dir`, Task 6 `openFolder`, `FileRow`.
- The sheet keeps `how == 'said' && !own`, folders included, newest first. A folder row's detail is `文件夹` and its time; tap → `openFolder(context, opener, f, phoneEnter: …)` with the same `phoneEnter` as files (pops the sheet, then `enter`). The card line 「这个会话交出了 N 个文件」 is unchanged (the service no longer counts folders, Task 2), so a session that handed over only folders shows no line.

- [ ] **Step 1: Failing test** `a_folder_in_the_list_opens_the_folder_page`: a list with said `/w/out` (`dir`) and said `/w/a.md` shows both, `out` with 「文件夹」; tap `out` pushes `FolderPage` and calls `listDir` with its `addr`.
- [ ] **Step 2: Run, see it fail.** `nice -n 19 flutter test test/phone/files_sheet_test.dart`
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run, see it pass**, plus `flutter analyze`.
- [ ] **Step 5: Commit** `feat(phone): 交出的清单里列出文件夹，点了进文件夹页`

### Task 8: Real-machine checks in the todo list

**Files:**
- Modify: `tasks/todo.md`

- [ ] **Step 1: Add a section** `## 会话资源 · 文件夹（feat/res-folders，2026-12-10）` above `## 会话资源 · 预览和进度`, shaped like it (spec line, plan line, one `[x]` of what is done), then the checks (A: the Mac with the terminal, B: the one looking; same new version; terminals reopened after the update):
  - [ ] 1 A 的终端里出现「内容在 out/report/ 下」（目录真实存在）：B（Mac）上它带下划线；点开是文件夹页，顶上是 `report` 和 A 的名字，先文件夹后文件，没有 `.` 开头的
  - [ ] 2 页里点一张 PNG：Mac 上有进度，用默认应用打开；iPhone 上先看预览图；6 MB 的先问，「在远端打开」可用
  - [ ] 3 屏幕上没出现过的子文件夹是灰的，点了提示「这个文件夹没在屏幕上出现过」；A 的终端里 `ls` 它以后返回再进：能进，「返回」回上一层
  - [ ] 4 `~/`、`/`、`/usr/bin`、`/Applications`、`Foo.app`、`and/or` 不带下划线；真实的 `/tmp/xxx` 带下划线、点得开；`rapp res add ~` 说不能交出
  - [ ] 5 `rapp res get` 取页里没点过的文件：没有交出；点过的能取，`rapp res ls` 里是「屏幕上的」
  - [ ] 6 `rapp res add out/report`：`rapp res ls` 写「文件夹」；手机卡片「交出了 N 个文件」的 N 不变；清单里有它，点了进文件夹页
  - [ ] 7 1500 个文件：列 1000 项，末尾「还有 500 项没列出」，翻起来不卡；空文件夹写「这个文件夹是空的」
  - [ ] 8 B 是上一版：清单里没有文件夹，点文件照旧；A 是上一版：B 上文件夹不带下划线
  - [ ] 9 iPad、安卓各做第 1–3 条；最大字号下行放得下
  - [ ] 10 A 的 `res-log` 有 `dir` 和点开文件的 `ok`；运行日志、访问记录里没有路径
  - Then the known limits: one level (deeper only when on the screen); no download of a whole folder, search, delete or edit; links in a folder are not listed; a terminal opened before the update finds no folders until reopened; a session that handed over only folders has no 「交出了」 line.
- [ ] **Step 2: Commit** `docs(todo): 会话资源文件夹的实机检查`

### After the tasks

- [ ] Whole-branch review, then the full gate one at a time with `nice -n 19`: swift, `cargo test --workspace --no-fail-fast`, clippy `-D warnings`, `flutter analyze`, `flutter test`; then `git merge main` into the branch and `git merge --no-ff feat/res-folders` into local `main` with `merge: 终端里的文件夹点开看（feat/res-folders）`.

## Rulings

Settled without anyone to ask; each with what it costs if it is wrong.

1. **The asker says `dirs` on `res_list`** (IPC/hub `res_ls` too); the CLI asks and shows 「文件夹」. Wrong: a flag to rename while both are accepted.
2. **`res_dir` has no `ui` and no command**: a listing always counts as a person's tap. Wrong: a later `rapp res ls <文件夹>` adds the flag (old devices ignore it).
3. **Entries carry full paths** (no joining across OSes); `res_dir` lines may be 8 MiB. Wrong: about 1 MB per 1000 entries on slow links.
4. **Links, hidden and non-UTF-8 names, sockets/pipes and `.app` are not listed.** Wrong: a person misses an entry; nothing leaks (a linked file would be refused anyway).
5. **Folders first, then lowercased name; the first 1000 after sorting are kept.** Wrong: order on the page only.
6. **`mark_ok` also marks a handed-over folder, and the relaxed read needs it**: only a listing sets it. Wrong: none; it is the spec's "有人点过".
7. **A file opened from the page evicts like a handed-over one on a full list.** Wrong: browsing pushes out old handed-over files sooner (spec accepted).
8. **System folders → `denied`, `.app` → `not a file`; `/tmp` itself allowed; Windows also `Program Files (x86)`, `X:\Users`, any drive.** Wrong: one table.
9. **A gone file in a tapped folder answers `gone`.** Wrong: words only.
10. **Taps on the page skip `meant`** (`FileTarget.inFolder`). Wrong: none known; asking only adds wait.
11. **Every listing writes a `dir` trace line, refusals too; the first of an untapped screen folder also `ok`.** Wrong: a busier `res-log`.
12. **A listing has 10 s, then `cannot read`**, off the session's list turns. Wrong: a 12 s network folder shows an error; 「再试一次」.
13. **The page is pushed on the app's Navigator everywhere.** Wrong: on a computer it covers the session until 「返回」.
14. **An older service reading newer `res-lists.json` takes folder items as files**; a get answers `gone`. Wrong: words, only after a downgrade.
15. **One `FileRow` for the sheet and the page**; 资源页 rows untouched. Wrong: a small restyle.
