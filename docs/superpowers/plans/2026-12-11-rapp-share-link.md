# 分享外链 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A file a terminal session handed over (or a copy kept here) becomes a public web link through the user's own NoteMD Worker: the device that has the file renders and uploads it, the app copies the link and says until when it works.

**Architecture:** A new device request `res_link` (protocol `Op::ResLink`, IPC `res_link`, hub `res_link`) carries the path and the settings (address, key, days). The service of the device that has the file does the work in a new module `rust/service/src/res/link/`: Markdown → HTML with its local pictures and videos uploaded and rewritten, HTML as it is, pictures/videos uploaded directly, all through `curl` against the Worker's `/publish` and `/upload`; slug/edit-token records stay in the device's `local/` folder. `rapp res link <文件>` reads the settings from the center's `share-link` prefs document and asks the local service. The app keeps the settings as a synced prefs document (`ShareLinkDoc`, local fallback), edits them in a dialog opened from the 「中心服务」 card and on first use, and offers 「分享外链」 in the 分享 menu of the document pages, the video page, 取到本机的文件 and the 资源页 transfers.

**Tech Stack:** Rust (tokio, serde_json, new dependency `pulldown-cmark`, the system `curl` as `rapp-update` uses it), Flutter/Dart.

**Spec:** `docs/superpowers/specs/2026-12-11-rapp-share-link-design.md` (with 431eb664: the settings row is in the 「中心服务」 card, not in 全局设置).

## Global Constraints

- UI copy, verbatim: 「分享外链」 (menu item, 中心服务 row, sync item label); 「链接已复制，N 天后失效」 with N the days used (7, 30 or 90 — the spec's example is the default 30); 永久: 「链接已复制」; 「这种文件还不能生成链接」; 「对方的 rApp 要升级才能生成外链」; the CLI without settings: 「先在 rApp 的中心服务设置里填分享外链」.
- Expiry choices 永久 / 7 天 / 30 天 / 90 天, default 30 天. Wire value `days`: 0 (永久), 7, 30, 90; anything else is `bad settings`.
- Kinds, by extension in any case: Markdown `md markdown`; HTML `html htm`; media `jpg jpeg png gif webp svg avif heic heif mp4 webm mov` → MIME `image/jpeg image/jpeg image/png image/gif image/webp image/svg+xml image/avif image/heic image/heif video/mp4 video/webm video/quicktime`. Anything else: 「这种文件还不能生成链接」.
- Limits (the Worker's): a page ≤ 25 MiB (`25 * 1024 * 1024` bytes of HTML), a picture/video ≤ 50 MiB (`50 * 1024 * 1024`). Checked on the device before sending.
- The key is never logged, printed, put in a process's argv, written anywhere but `<data>/local/`, or put on a session's file list. Edit tokens: never in argv or logs either. The `Debug` of anything holding the key prints `Secret(…)`.
- The Worker (`~/git/note.md/worker`) and NoteMD are read-only references. No test reaches the network: Rust tests use `FakeWorker` (Task 4) on 127.0.0.1, Dart tests use fakes.
- Builds and tests: `nice -n 19`, at most two heavy jobs at a time. Flutter is `~/development/flutter/bin/flutter`.
- Platforms: no `cfg` needed — curl is `rapp_update::runner::curl()` (`<System32>\curl.exe` on Windows, `/usr/bin/curl` elsewhere); `pulldown-cmark` is pure Rust. iOS and Android never generate (no service): they ask the device. `gui/android/`, `gui/ios/` and `rust/host-core/` need no change (checked: none of them handles `res_*` ops; the clipboard is Flutter's; the share sheet is the existing `mobileChannel.shareUrl`).
- Do not touch version numbers, tags or releases (CLAUDE.md).

## Rulings

- Ruling: 永久 is sent as `expires_in_seconds: 3153600000` (100 years) and `X-Expires-In: 3153600000`: the Worker turns a missing or null expiry of a plain publish into 7 days (NoteMD's own "never" is in fact 7 days). Records keep `expires_at: null`.
- Ruling: Transport is the system `curl` (what `rapp-update` already runs), not a new HTTP/TLS stack. `Authorization` and `X-Edit-Token` go in a curl config read from stdin (`-K -`); bodies go from files in `<data>/local/share-link-tmp/`, removed after. New crate dependency: `pulldown-cmark = { version = "0.13", default-features = false, features = ["html"] }` in `rust/service/Cargo.toml` (the workspace has no Markdown renderer; `hyper` has no TLS connector here).
- Ruling: Wire — `Op::ResLink { term: String /* "" = any live session's list */, path, base, key: Secret, days: u16 }`; IPC `{"cmd":"res_link","device"?,"term"?,"path","base","key","days"}`; hub `{"cmd":"res_link","id","term"?,"path","base","key","days"}` → `{"event":"res_link","id","url","expires_at","updated"}`. The device's success reply is `{"ok":true,"url","expires_at":ms|null,"updated":bool}`.
- Ruling: Gates. From another device: terminals allowed (`crate::term::allowed`) and the file passes `res::local::open(state, term, path, true, ("out", peer))` — handed over by a live session; with `term` empty, the first live session whose list has it (new `Grants::terms_with`; that is how 取到本机的文件, which keeps no session, asks). From this device's own IPC (the app, the CLI — same user): `res::local::fit` only (no `.ssh`, `data/local` …). A picture/video a Markdown file refers to is uploaded when it resolves (percent-decoded, relative to the document) to a regular file in the document's folder or below that passes `fit` — the rule `rapp_conn::res::refs` already applies; anything else stays as written.
- Ruling: Rewriting covers Markdown image syntax and raw-HTML `src="…"`/`src='…'`; a Markdown image that is a video becomes `<video controls preload="metadata" src="URL"></video>`. Links (`](x.pdf)`) and web addresses stay. HTML files go up unchanged (spec: 不做).
- Ruling: Slug as NoteMD's `generateSlug`: `<YYYY-MM-DD, local>-<ASCII slug of the stem, ≤ 40>-<3 base62>`; a stem without ASCII letters or digits (Chinese names) gives `untitled-<first 8 hex of FNV-1a-64 of the file name>`. On 409 for a new page: a fresh tail, at most 3 tries (NoteMD's `-2` retry fails the Worker's `SLUG_RE` when the tail has a capital). On 409 for an update (token no longer taken): forget the record and publish as a new page. Edit token: 32 lowercase hex from 16 random bytes.
- Ruling: Records in `<data>/local/share-links.json`: `{"v":1,"pages":{path:{base,slug,token,url,expires_at}},"media":{path:{base,id,ext,token,url,expires_at,size,mtime}}}`, keyed by canonical path. A page record is used when its `base` matches. A media record is used when `base`, `size` and `mtime` match and its `expires_at` is null or not before the new expiry; otherwise the file goes up again (new URL). Old uploads are never deleted (no 撤回). One `tokio::sync::Mutex` runs one link at a time per service.
- Ruling: Settings document: center prefs name `share-link`, data `{"base","key","days","set"}` (`set` in ms; a merge keeps the later `set`, theirs on a tie — as `HostCallDoc`). Kept here in `<data>/local/share-link.json` as `{"at","doc"}`: `local/` is a place `res` refuses, so the key can never be handed over. `base` must start with `https://` (the device also takes `http://127.0.0.1` and `http://localhost`, for tests); a trailing `/` is dropped.
- Ruling: The 「中心服务」 card (`StateSection`) gets an optional `shareLink` and shows the row wherever the card shows (desktop 本机, the iPad column, global sections, the phone's 设置). Where the card is hidden (no `stateSync`), the first-use dialog is the way in.
- Ruling: Entry points: the 分享 control opens a two-item menu 「分享文件」 (the old action, unchanged) / 「分享外链」 when there is a link target; without one it acts as before. Targets: document pages and the video page (`ViewFile.link`), 取到本机的文件 rows with a `source` (copies sent here have none), and 资源页 transfers that arrived here — those only where the app has a service (`caps.hasService`: the computer links its own file). No per-share expiry picker: the default is used.
- Ruling: Dart gets a separate `LinkApi` interface implemented by `ServiceFiles` and `HubFiles` (a new member on `FilesApi` would break its seven test fakes).
- Ruling: The toast's 「分享」 button (system share sheet, `mobileChannel.shareUrl`) shows where `caps.systemOpen` (iOS, Android); macOS has no share-sheet channel and the link is already in the clipboard.
- Ruling: `Op::ResLink` is `once()` and not `repeatable` (a second try would upload 50 MB again), and it is `aside`. `rapp_conn::dial::reply_wait` and the hub's `reply_wait` give it `RES_LINK_WAIT = 300 s`; the device bounds its work at 280 s and each curl call at `--max-time 240`. The CLI waits 300 s.
- Ruling: Error words (device/hub → app and CLI): `unsupported kind` (also the Worker's 415) 「这种文件还不能生成链接」; `unknown op` / `old version` 「对方的 rApp 要升级才能生成外链」; this computer's service `unknown cmd` 「本机的 rApp 服务太旧，重启 rApp 再试」; `too big` + `name` 「<name> 太大了：网页最多 25 MB，图片和视频最多 50 MB」; `bad key` (401) 「分享外链的密钥不对，在中心服务设置里改」; `not a worker` (404/405) 「分享外链的服务地址不对，在中心服务设置里改」; `no worker` (curl could not connect or timed out) 「连不上分享外链的服务」; `worker failed` (5xx, other statuses, an unreadable reply) 「分享外链的服务出错了，等一会再试」; `bad settings` 「分享外链的设置不对，在中心服务设置里改」; the res words (`not handed over`, `gone`, `denied`, `offline`, `no session` …) reuse the texts of `open_file.dart`'s `_words`; anything else 「没有生成链接」.

## Review Focus

1. A Markdown file with a Chinese name and Chinese picture names (`![](图/截图 1.png)`, percent-encoded or not): the slug must still match the Worker's `SLUG_RE`, and the pictures must be found and rewritten. (Task 2 slug test, Task 3 locals test.)
2. The key leaking: `ps` while curl runs, the service log, the hub log, the `Debug` of `Op`, the CLI's `--json`, a session's file list. (Task 1 Debug test, Task 4 argv test, Task 6 `log_has_no(KEY)`, Task 7 output test.)
3. A document that refers outside its folder (`../secret.png`, an absolute `~/.ssh/…`, a symlink out): never uploaded, left as written. (Task 3.)
4. Sharing the same document again after editing it and one of its pictures: same page URL, the unchanged picture's URL kept, the changed one new; another Worker address gives a new page. (Task 5.)
5. The Worker answering something unexpected (an HTML error page, 200 without JSON, 409 on an update): a clear word, no panic, no record written. (Task 4, Task 5.)

---

### Task 1: Protocol — `Secret`, `Op::ResLink`, the waits

**Files:**
- Modify: `rust/net/src/msg.rs` (the `Op` enum after `ResOpen`, `Op::once`, tests)
- Modify: `rust/conn/src/dial.rs` (`RES_LINK_WAIT`, `reply_wait`, tests)
- Modify: `rust/hub/src/link.rs` (`reply_wait`, `repeatable`, `aside`, tests)

**Interfaces:**
- Produces: `rapp_net::msg::Secret(pub String)` — `#[serde(transparent)]`, `Clone, PartialEq, Eq`, a hand-written `Debug` printing `Secret(…)`; `Op::ResLink { term: String, path: String, base: String, key: Secret, days: u16 }` (`term` with `#[serde(default, skip_serializing_if = "String::is_empty")]`, `days` with `#[serde(default)]`; wire name `res_link`); `pub const RES_LINK_WAIT: Duration = Duration::from_secs(300)` in `rapp_conn::dial`.

- [ ] **Step 1: Write the failing tests**

```rust
// rust/net/src/msg.rs
#[test]
fn res_link_round_trips_and_hides_its_key() {
    let j = json!({"op":"res_link","term":"t","path":"/a.md","base":"https://s.example","key":"K3y","days":30});
    let op = Op::ResLink { term: "t".into(), path: "/a.md".into(), base: "https://s.example".into(), key: Secret("K3y".into()), days: 30 };
    assert_eq!(serde_json::from_value::<Op>(j.clone()).unwrap(), op);
    assert_eq!(serde_json::to_value(&op).unwrap(), j);
    let bare = json!({"op":"res_link","path":"/a.md","base":"b","key":"k"});
    let want = Op::ResLink { term: String::new(), path: "/a.md".into(), base: "b".into(), key: Secret("k".into()), days: 0 };
    assert_eq!(serde_json::from_value::<Op>(bare.clone()).unwrap(), want);
    assert_eq!(serde_json::to_value(&want).unwrap(), json!({"op":"res_link","path":"/a.md","base":"b","key":"k","days":0}));
    assert!(!format!("{op:?}").contains("K3y"));
    assert!(op.once());
}
// rust/conn/src/dial.rs:  assert_eq!(reply_wait(&link), RES_LINK_WAIT);
// rust/hub/src/link.rs:   assert_eq!(reply_wait(&link), RES_LINK_WAIT); assert!(!repeatable(&link)); assert!(aside(&link));
```

- [ ] **Step 2: Run them to see them fail** — `cd rust && nice -n 19 cargo test -p rapp-net res_link`, `nice -n 19 cargo test -p rapp-conn reply_wait`, `nice -n 19 cargo test -p rapp-hub reply_wait` → compile errors (no `ResLink`).
- [ ] **Step 3: Implement** the variant with a doc comment in the style of `ResOpen` (ending "An older device answers \"unknown op\"."), `Secret`, the `once()` arm, the three hub arms and the dial arm. Every exhaustive `match` on `Op` the compiler reports gets the new variant in its "unknown op" arm; the service's real dispatch comes in Task 6.
- [ ] **Step 4: Run** the three again → PASS; `nice -n 19 cargo build --workspace` → OK.
- [ ] **Step 5: Commit** — `git commit -m "feat(net): res_link 请求，把文件发成外链"`

### Task 2: Device core — kinds, slug, records

**Files:**
- Create: `rust/service/src/res/link/mod.rs` (module docs, `pub mod` lines, and `Fail` — see below), `link/kind.rs`, `link/slug.rs`, `link/records.rs`
- Modify: `rust/service/src/res/mod.rs` (`pub mod link;`, module doc mentions it)

**Interfaces:**
- Produces (`mod.rs`): `pub enum Fail { Kind, TooBig(String), BadKey, NotWorker, NoWorker, WorkerFailed, BadSettings, Res(&'static str) }` with `fn word(&self) -> &'static str` (`unsupported kind`, `too big`, `bad key`, `not a worker`, `no worker`, `worker failed`, `bad settings`, the res word) and `fn reply(&self) -> Value` (`err(word)`, plus `"name"` for `TooBig`).
- Produces (`kind.rs`): `pub enum Kind { Markdown, Html, Media { mime: &'static str, ext: &'static str } }`; `pub fn kind_of(path: &Path) -> Option<Kind>`; `pub const MEDIA: &[(&str, &str, &str)]` (extension, MIME, the Worker's ext — `jpeg` → `jpg`); `pub const MAX_PAGE: u64 = 25 << 20`; `pub const MAX_MEDIA: u64 = 50 << 20`; `pub fn ttl_secs(days: u16) -> u64` (0 → 3 153 600 000, else days × 86 400); `pub fn expires_at(days: u16, now_ms: u64) -> Option<u64>` (None for 0).
- Produces (`slug.rs`): `pub fn slug(file_name: &str, today: &str /* YYYY-MM-DD */, tail: &str) -> String`; `pub fn tail(rng: &mut impl rand::Rng) -> String` (3 base62, rejection sampling below 248 as NoteMD); `pub fn edit_token(rng: &mut impl rand::Rng) -> String` (32 hex); `pub fn valid(slug: &str) -> bool` (the Worker's `^\d{4}-\d{2}-\d{2}-[a-z0-9-]{1,50}(?:-[a-zA-Z0-9]{2,4})?$`, checked by hand — no regex dependency).
- Produces (`records.rs`): `#[derive(Serialize, Deserialize, Default, Debug, PartialEq)] pub struct Records { pages: BTreeMap<String, Page>, media: BTreeMap<String, Media> }`; `Page { base, slug, token, url, expires_at: Option<u64> }`; `Media { base, id, ext, token, url, expires_at: Option<u64>, size: u64, mtime: u64 }` (their `Debug` leaves out `token`); `pub fn file_in(data: &Path) -> PathBuf` = `data/local/share-links.json`; `pub fn load(path: &Path) -> Records` (missing, unreadable or `v` ≠ 1 → empty); `pub fn save(&self, path: &Path) -> std::io::Result<()>` (`.tmp` then rename; mode 0600 on unix); `pub fn page(&self, file: &Path, base: &str) -> Option<&Page>`; `pub fn media(&self, file: &Path, base: &str, size: u64, mtime: u64, until: Option<u64>) -> Option<&Media>` (the reuse rule of the Rulings); `put_page`, `put_media`, `forget_page`.

- [ ] **Step 1: Write the failing tests** (in each file)

```rust
#[test]
fn kinds_by_extension() {
    assert!(matches!(kind_of(Path::new("/a/B.MD")), Some(Kind::Markdown)));
    assert!(matches!(kind_of(Path::new("/a/x.htm")), Some(Kind::Html)));
    assert!(matches!(kind_of(Path::new("/a/x.MOV")), Some(Kind::Media { mime: "video/quicktime", ext: "mov" })));
    assert!(matches!(kind_of(Path::new("/a/x.jpeg")), Some(Kind::Media { mime: "image/jpeg", ext: "jpg" })));
    for no in ["/a/x.pdf", "/a/x.zip", "/a/md", "/a/x.md.txt"] {
        assert!(kind_of(Path::new(no)).is_none(), "{no}");
    }
    assert_eq!((ttl_secs(0), ttl_secs(30)), (3_153_600_000, 2_592_000));
    assert_eq!((expires_at(7, 1_000), expires_at(0, 1)), (Some(1_000 + 604_800_000), None));
}

/// Like there.rs's `the_list_is_the_app_s`: `const linkKinds = {…}` in gui/lib/view/share_link.dart (Task 11) is
/// md, markdown, html, htm and the extensions of MEDIA, in this order. #[ignore] until Task 11.
#[test]
fn the_kinds_are_the_app_s() { /* … */ }

#[test]
fn slugs_follow_notemd_and_the_worker() {
    assert_eq!(slug("My Report_v2.md", "2026-12-11", "aB3"), "2026-12-11-my-report-v2-aB3");
    assert_eq!(slug("2026-01-02-notes.md", "2026-12-11", "x1y"), "2026-01-02-notes-x1y");
    let cn = slug("周报.md", "2026-12-11", "Zz9");
    assert!(cn.starts_with("2026-12-11-untitled-") && cn.ends_with("-Zz9"), "{cn}");
    assert_eq!(cn.len(), "2026-12-11-untitled-".len() + 8 + 4);
    assert_eq!(cn, slug("周报.md", "2026-12-11", "Zz9"), "the same name gives the same slug");
    let long = slug(&format!("{}.md", "a".repeat(80)), "2026-12-11", "abc");
    for s in [&cn, &long, &slug("--.md", "2026-12-11", "q1w")] {
        assert!(valid(s), "{s}");
    }
    assert!(!valid("2026-12-11-a-aB3-2"), "NoteMD's -2 retry is refused by the Worker");
    let t = edit_token(&mut rand::rng());
    assert!(t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn records_round_trip_and_are_reused_by_the_rules() {
    // tempdir: put_page + put_media, save, load → equal; page(file, other base) → None;
    // media(...) only for the same base/size/mtime, and expires_at None or >= until;
    // a file with "v":2 loads empty; the saved file is 0o600 (unix); Debug of a Page has no token.
}
```

- [ ] **Step 2: Run** `cd rust && nice -n 19 cargo test -p rapp-service res::link::` → FAIL (missing items). Mark `the_kinds_are_the_app_s` `#[ignore]` (Task 11 removes it).
- [ ] **Step 3: Implement.** Slug per the Rulings; FNV-1a-64 as NoteMD's `_contentHashHex8`, over the file name's bytes; `today` comes from the caller.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** — `feat(res): 外链的文件种类、网址名和记录`

### Task 3: Device core — the Markdown page and its pictures

**Files:**
- Create: `rust/service/src/res/link/page.rs`
- Modify: `rust/service/Cargo.toml` (`pulldown-cmark = { version = "0.13", default-features = false, features = ["html"] }`), `rust/Cargo.lock` (the new crate only; the workspace version is not touched)

**Interfaces:**
- Consumes: `Kind`, `kind_of`, `MAX_MEDIA`, `Fail` (Task 2); `crate::res::local::fit`; `rapp_net::res_addr::decode`.
- Produces: `pub struct Local { pub path: PathBuf, pub kind: Kind, pub size: u64, pub mtime: u64 }`; `pub fn locals(doc: &Path, md: &str, home: &Path, data: &Path) -> Result<Vec<(String /* as written */, Local)>, Fail>` — every picture/video reference that resolves under the Rulings, in order of first appearance, one entry per spelling; one over `MAX_MEDIA` is `Err(Fail::TooBig(file name))`. `pub fn render(title: &str, md: &str, urls: &HashMap<String /* as written */, (String /* url */, bool /* video */)>) -> String` — the whole page. `pub fn rewrite_src(html: &str, f: &dyn Fn(&str) -> Option<String>) -> String`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn pictures_in_the_folder_are_found_and_nothing_else() {
    // tempdir d: d/doc.md, d/图/截图 1.png (PNG bytes), d/v.mp4, d/sub/x.webp; d/../o.png; home/.ssh/k.png; d/link.png -> ../o.png
    let md = "![a](图/截图%201.png) ![b](<图/截图 1.png>) ![v](v.mp4)\n<img src=\"sub/x.webp\">\n\
              ![o](../o.png) ![s](HOME/.ssh/k.png) ![l](link.png) ![w](https://x/y.png) ![d](data:image/png;base64,AA) [p](a.pdf)";
    let got = locals(&doc, &md.replace("HOME", home.to_str().unwrap()), &home, &data).unwrap();
    assert_eq!(written(&got), ["图/截图%201.png", "图/截图 1.png", "v.mp4", "sub/x.webp"]);
    assert_eq!(got[0].1.path, got[1].1.path);
}

#[test]
fn a_picture_over_50_mb_names_itself() { /* sparse file of 50 MiB + 1 → Err(Fail::TooBig("big.png")) */ }

#[test]
fn the_page_shows_its_pictures_and_videos_from_their_urls() {
    let urls = HashMap::from([("a.png".into(), ("https://s/f/aaaaaaaaaaaa.png".into(), false)),
                              ("v.mp4".into(), ("https://s/f/bbbbbbbbbbbb.mp4".into(), true))]);
    let html = render("周报", "# 标题\n\n![a](a.png)\n\n![v](v.mp4)\n\n<img src='a.png'>\n\n| x |\n|---|\n| 1 |\n", &urls);
    assert!(html.starts_with("<!doctype html>") && html.contains("<title>周报</title>"));
    assert!(html.contains(r#"src="https://s/f/aaaaaaaaaaaa.png""#) && html.contains("src='https://s/f/aaaaaaaaaaaa.png'"));
    assert!(html.contains(r#"<video controls preload="metadata" src="https://s/f/bbbbbbbbbbbb.mp4"></video>"#));
    assert!(html.contains("<table>") && html.contains("prefers-color-scheme: dark"));
    assert!(!html.contains(r#"="a.png""#) && !html.contains("='a.png'"));
    assert!(render("<x>&", "", &HashMap::new()).contains("<title>&lt;x&gt;&amp;</title>"));
}
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p rapp-service res::link::page` → FAIL.
- [ ] **Step 3: Implement.** Resolution: skip `#…`, `//…` and anything with `:` before its first `/` (schemes, `data:`); cut at `?`/`#`; decode with `rapp_net::res_addr::decode` (undecodable: as written); a relative one joins the document's folder; `canonicalize`; it must be under the canonical folder, pass `fit(&p, home, data)` and be `Kind::Media`. References come from `pulldown_cmark::Parser` events (`Tag::Image { dest_url, .. }`) and from `src=` values in `Event::Html`/`Event::InlineHtml` (the finder that `rewrite_src` uses). `render`: options tables, strikethrough, tasklists, footnotes; image events whose destination is in `urls` get the URL, a video's start…end become the one `<video>` HTML event; HTML events go through `rewrite_src`; `pulldown_cmark::html::push_html` into `<!doctype html><html lang="zh"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>…</title><style>…</style></head><body><article>…</article></body></html>`. The style is one `const` of about 25 lines: system fonts, `max-width: 46em`, line height 1.7, pictures and videos `max-width: 100%`, code, pre, table and blockquote, light colours and an `@media (prefers-color-scheme: dark)` block.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** — `feat(res): Markdown 转成网页，本地图片和视频换成外链`

### Task 4: The Worker client over curl, and the fake Worker

**Files:**
- Create: `rust/service/src/res/link/worker.rs`, `rust/service/src/res/link/fake.rs`
- Modify: `rust/service/src/lib.rs` (`#[doc(hidden)] pub use res::link::fake as link_fake;` — testkit starts one too, as `rapp_update::fake` is shared)

**Interfaces:**
- Produces (`worker.rs`): `pub struct Worker { base: String, key: Secret, tmp: PathBuf }` with a `Debug` without the key; `Worker::new(base: &str, key: Secret, tmp: PathBuf) -> Result<Worker, Fail>` (`Fail::BadSettings` for a base the Rulings refuse or an empty key); `pub async fn publish(&self, slug: &str, token: &str, html: &str, ttl: u64, name: &str) -> Result<String /* url */, WErr>` (body `{slug, edit_token, html, expires_in_seconds, metadata: {original_filename, source_ext, src: ""}}`); `pub async fn upload(&self, file: &Path, mime: &str, token: &str, ttl: u64, name: &str) -> Result<Uploaded, WErr>` with `Uploaded { id, ext, url }`; `pub enum WErr { Conflict, BadKey, NotWorker, Unsupported, TooBig, NoWorker, Failed }` (409, 401, 404/405, 415, 413, curl failing without a status, everything else including an unreadable 200) and `impl From<WErr> for Fail` (`Conflict` → `WorkerFailed` once retries are spent); `fn args(&self, path: &str, content_type: &str, body: &Path, out: &Path, headers: &[(&str, String)]) -> Vec<String>`; `fn config(&self, token: &str) -> String` (`header = "Authorization: Bearer …"` and `header = "X-Edit-Token: …"` lines, `\` and `"` escaped).
- Produces (`fake.rs`): `pub struct FakeWorker { pub base: String, … }`; `pub async fn start(key: &str) -> FakeWorker` (a tokio `TcpListener` on 127.0.0.1:0, minimal HTTP/1.1, `Connection: close`); `pub fn seen(&self) -> Vec<Seen>` with `Seen { path, auth, edit_token, expires_in: Option<u64>, filename: Option<String>, content_type, body: Vec<u8> }`; `pub fn next(&self, status: u16, body: &str)` scripts the next answer. Without a script it acts as the Worker: 401 for another Bearer; `/publish` keeps slug → token, 409 `{"error":"slug_conflict"}` for another token, else 200 `{slug, edit_token, url: base/slug}`; `/upload` answers 200 `{id: 12 of [a-z0-9], ext, url: base/f/id.ext, edit_token, expires_at, size_bytes}`, 415 for a type outside the list; 404 for other paths.

- [ ] **Step 1: Write the failing tests** (`worker.rs`)

```rust
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

#[tokio::test]
async fn publishes_and_uploads_with_the_key_on_stdin_only() {
    let w = FakeWorker::start("K3y").await;
    let c = Worker::new(&w.base, Secret("K3y".into()), tmp()).unwrap();
    assert_eq!(c.publish("2026-12-11-a-abc", TOKEN, "<p>x</p>", 2_592_000, "a.md").await.unwrap(), format!("{}/2026-12-11-a-abc", w.base));
    let up = c.upload(&png(), "image/png", TOKEN, 3_153_600_000, "a.png").await.unwrap();
    assert!(up.url.starts_with(&format!("{}/f/", w.base)) && up.ext == "png");
    let s = w.seen();
    assert_eq!((s[0].auth.as_str(), s[1].edit_token.as_str(), s[1].expires_in), ("Bearer K3y", TOKEN, Some(3_153_600_000)));
    let argv = c.args("/upload", "image/png", &png(), &out(), &[]).join(" ");
    assert!(!argv.contains("Bearer") && !argv.contains(TOKEN) && !argv.contains("K3y"));
}

#[tokio::test]
async fn what_the_worker_answers_becomes_a_word() {
    // another key → BadKey; next(409, slug_conflict) → Conflict; next(413) → TooBig; next(415) → Unsupported;
    // next(503) → Failed; next(200, "<html>") → Failed; next(404) → NotWorker; a base nobody listens on → NoWorker;
    // a Chinese name sends no X-Filename; an ASCII one does
}

#[test]
fn only_https_or_loopback_http() {
    for ok in ["https://s.example", "https://s.example/", "http://127.0.0.1:9", "http://localhost:9"] {
        assert!(Worker::new(ok, Secret("k".into()), tmp()).is_ok(), "{ok}");
    }
    for no in ["http://s.example", "ftp://x", "s.example", "", "https://"] {
        assert!(Worker::new(no, Secret("k".into()), tmp()).is_err(), "{no}");
    }
    assert!(Worker::new("https://s", Secret(String::new()), tmp()).is_err());
    assert!(!format!("{:?}", Worker::new("https://s", Secret("SECRETKEY".into()), tmp()).unwrap()).contains("SECRETKEY"));
}
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p rapp-service res::link::worker` → FAIL.
- [ ] **Step 3: Implement.** `tokio::process::Command::new(rapp_update::runner::curl())` (with whatever `rapp_net::proc::command` sets for Windows, e.g. no console window), `stdin(piped)`; args `-sS --proto =https,http --max-time 240 -K - -o <out> -w %{http_code} -X POST -H "Content-Type: …" [-H "X-Expires-In: …"] [-H "X-Filename: …" for printable-ASCII names only] --data-binary @<body> <base><path>`; write `config()` to stdin and close it; the status is curl's stdout, the reply body is `<out>`. Body and out files in `tmp` (created 0700, unique names, removed after, also on failure). JSON with `serde_json`.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** — `feat(res): 用 curl 调分享服务，附一个假的分享服务给测试`

### Task 5: Device core — making a link

**Files:**
- Modify: `rust/service/src/res/link/mod.rs`

**Interfaces:**
- Consumes: Tasks 2–4.
- Produces: `pub struct Settings { pub base: String, pub key: Secret, pub days: u16 }`; `Settings::from_json(v: &Value) -> Result<Settings, Fail>` (`base`, `key`, `days`; days outside {0, 7, 30, 90} or an empty key → `BadSettings`); `pub struct Made { pub url: String, pub expires_at: Option<u64>, pub updated: bool }` with `fn reply(&self) -> Value`; `pub struct Place { pub data: PathBuf, pub home: PathBuf }`; `pub async fn make(at: &Place, file: &Path, s: &Settings, now_ms: u64, today: &str) -> Result<Made, Fail>` — `file` has passed its gate and is canonical. `updated`: the page existed, or the media record was used.

- [ ] **Step 1: Write the failing tests** (`#[tokio::test]`, tempdir data and home, `FakeWorker`)

```rust
async fn a_document_goes_up_with_its_pictures_and_again_at_the_same_address() {
    // d/周报.md refers to a.png and b.png; days 30
    let m1 = make(&at, &md, &s30, NOW, "2026-12-11").await.unwrap();
    assert_eq!((m1.updated, m1.expires_at), (false, Some(NOW + 30 * 86_400_000)));
    assert_eq!(paths(&w), ["/upload", "/upload", "/publish"]);
    // the published html has both /f/ urls and no "a.png\""
    // change b.png and the text, share again
    let m2 = make(&at, &md, &s30, NOW + 1, "2026-12-12").await.unwrap();
    assert_eq!((m2.url == m1.url, m2.updated), (true, true));
    assert_eq!(paths(&w)[3..], ["/upload", "/publish"]);   // a.png kept, b.png new; same slug and token
    // another base → a new slug; days 90 after 30 → a.png goes up again (its expiry is shorter)
}
async fn pictures_and_videos_go_up_directly_and_are_kept_while_unchanged() {
    // x.mov: one /upload as video/quicktime; again: no request, same url, updated; touched: a new url
}
async fn html_goes_up_as_it_is() { /* the published html is the file's text, byte for byte */ }
async fn forever_is_a_hundred_years() { /* days 0 → expires_in_seconds 3153600000; Made.expires_at None */ }
async fn what_cannot_be_linked_says_why_and_keeps_no_record() {
    // a.pdf → Fail::Kind, no request; a 26 MiB html → TooBig("a.html"), no request; another key → BadKey;
    // next(200, "<html>") on /publish → WorkerFailed; share-links.json unchanged after each
}
async fn a_taken_name_gets_a_new_tail_and_a_lost_token_a_new_page() {
    // next(409) once on a new page → a second /publish with another slug, valid(); three 409s → WorkerFailed;
    // a record whose token the Worker no longer takes (409 on the update) → a new slug, the record replaced
}
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p rapp-service res::link::tests` → FAIL.
- [ ] **Step 3: Implement** `make` under a module `static LINKING: tokio::sync::Mutex<()>`: `kind_of` → size limits → (Markdown) `locals` → each picture/video from its record or uploaded → `render` (title: the file stem) → page size check → publish (a new page: `slug(file name, today, tail)` and a fresh token; an update: the record's) → write the records only after success. File reads in `spawn_blocking`. Uploads go one at a time.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** — `feat(res): 生成外链，网页、图片、视频，再分享用原网址`

### Task 6: Service wiring — IPC, other devices, the hub

**Files:**
- Modify: `rust/service/src/res/link/mod.rs` (`ask`, `serve`), `rust/service/src/res/grants.rs` (`terms_with`), `rust/service/src/res/serve.rs` (`Op::ResLink` arm, module doc), `rust/service/src/peer.rs` (the res dispatch arm), `rust/service/src/ipc.rs` (`"res_link" => crate::res::link::ask(state, &cmd).await`), `rust/service/src/workers.rs` (the comment listing res ops), `rust/hub/src/res.rs` (`link`, module doc), `rust/hub/src/lib.rs` (`Some("res_link") => res::link(self, v).await?`)
- Create: `rust/testkit/tests/res_link.rs` (helpers it needs from `tests/res.rs` move to `tests/common/`)

**Interfaces:**
- Consumes: `make`, `Settings`, `Fail`, `Made`, `Place` (Task 5); `Op::ResLink` (Task 1); `res::local::{here, open, fit, user_home, own_lack, in_time}`; `res::fetch::unasked`.
- Produces: IPC and hub `res_link` exactly as in the Rulings; `Grants::terms_with(&self, path: &Path) -> Vec<String>`; one trace line per link, `{"ts","op":"link","dir","peer","term","path","bytes":0,"ui":true,"result"}` through `super::log::noted` (no URL, no key); `log_request(state, peer, json!({"op":"res_link"}), &r)` for requests from other devices.

- [ ] **Step 1: Write the failing tests** (`rust/testkit/tests/res_link.rs`, with the `Rig`/`Phone`/`fake_device` helpers of `tests/res.rs` and `rapp_service::link_fake::FakeWorker`)

```rust
const KEY: &str = "sEcReT-kEy-123";

#[tokio::test]
async fn this_device_links_its_own_file() {
    let w = FakeWorker::start(KEY).await;
    let a = Rig::start_on(bins()).await;
    let f = a.file("周报.md", "# 周报\n\n![](图.png)\n");   // + 图.png beside it
    let r = a.ipc(json!({"cmd":"res_link","path":f,"base":w.base,"key":KEY,"days":30})).await;
    assert!(r["ok"] == true && r["url"].as_str().unwrap().starts_with(&w.base), "{r}");
    let ssh = a.home.join(".ssh/x.md"); // written first
    assert_eq!(a.ipc(json!({"cmd":"res_link","path":ssh,"base":w.base,"key":KEY,"days":30})).await, err("denied"));
    assert_eq!(a.ipc(json!({"cmd":"res_link","path":f,"base":w.base,"key":KEY,"days":5})).await, err("bad settings"));
    a.log_has_no(KEY);
    assert!(!std::fs::read_to_string(a.root.join("local/share-links.json")).unwrap().contains(KEY));
}

#[tokio::test]
async fn another_device_links_a_handed_over_file() {
    // pair(); a.hand(WORK, "a.md", …); b.ipc({"cmd":"res_link","device":a.id,"term":WORK,"path":f, settings}) → ok;
    // the same without "term" → ok (found on WORK's list); a file not handed over → err("not handed over");
    // a's trace has a "link" line with dir "out" and peer b.id; a.log_has_no(KEY); b.log_has_no(KEY)
}

#[tokio::test]
async fn the_phone_asks_through_its_hub() {
    // Phone::of(&a, &key).call({"cmd":"res_link","id":a.id,"term":WORK,"path":f, …, "days":0})
    //   == {"event":"res_link","id":a.id,"url":…,"expires_at":null,"updated":false};
    // a handed-over pdf → failed("unsupported kind"); p.log_has_no(KEY)
}

#[tokio::test]
async fn an_old_device_links_nothing() {
    // fake_device(&key, err("unknown op")): b.ipc(res_link to 123456789) == err("unknown op");
    // the phone's call == failed("unknown op")
}
```

- [ ] **Step 2: Run** `cd rust && nice -n 19 cargo build -p rapp-testkit --bins && nice -n 19 cargo test -p rapp-testkit --test res_link` → FAIL (`unknown cmd`).
- [ ] **Step 3: Implement.** `ask` (IPC): settings first (bad → `err("bad settings")` before anything else); no `device` or `device == own` → with `term`: `open(state, term, path, true, ("local", None))`, without: `fit(path, home, data)`; then `make` with `Place { data, home }` and today's `chrono::Local` date, bounded by `in_time(Duration::from_secs(280), …)`; another device → `pipe::request(state, &device, &Op::ResLink { … })`, its reply passed on, `unasked(e)` words when it could not be asked (as `there::ask`). `serve` (from another device): `term::allowed`, then `open` with the `term`, or, when it is empty, each of `state.res.terms_with(&canonical)` in turn (none: `not handed over`), then `make`. Hub `link`: like `res::open`, with `term`/`path` fields instead of an `addr`; the event carries `url`, `expires_at`, `updated`.
- [ ] **Step 4: Run** the testkit test and `nice -n 19 cargo test -p rapp-service res::` → PASS.
- [ ] **Step 5: Commit** — `feat(res): 设备之间的 res_link，本机 IPC 和手机的 hub 都能请`

### Task 7: `rapp res link <文件>`

**Files:**
- Modify: `rust/cli/src/res.rs` (`What::Link`, parse, run, words, tests), `rust/cli/src/args.rs` (help line after `res put`)

**Interfaces:**
- Consumes: IPC `res_link` (Task 6); `center::url()` and `center::get_doc(url, "share-link")`; the document Task 8 writes.
- Produces: `What::Link { file: String }`; `pub(crate) fn settings_of(doc: &Value) -> Option<Value>` (`{"base","key","days"}` when base and key are non-empty strings and days ∈ {0, 7, 30, 90}); `fn link_lines(r: &Value, days: u64) -> String`; `fn link_word(error: &str, name: Option<&str>) -> Option<(&'static str, String)>` (None: not a link word, `failure()` has it); `const NO_SETTINGS: &str = "先在 rApp 的中心服务设置里填分享外链"`; `const LINK_CALL: Duration = Duration::from_secs(300)`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn link_parses() {
    assert_eq!(p("link a.md"), Ok((What::Link { file: "a.md".into() }, false)));
    assert_eq!(p("link a.md --json"), Ok((What::Link { file: "a.md".into() }, true)));
    assert_eq!(p("link"), Err("要写文件".into()));
    assert_eq!(p("link a b"), Err("多写了：b".into()));
}

#[test]
fn settings_come_from_the_center_document() {
    let doc = json!({"base":"https://s","key":"k","days":30,"set":1});
    assert_eq!(settings_of(&doc), Some(json!({"base":"https://s","key":"k","days":30})));
    for no in [json!(null), json!({}), json!({"base":"","key":"k","days":30}), json!({"base":"https://s","key":"k","days":5})] {
        assert_eq!(settings_of(&no), None, "{no}");
    }
}

#[test]
fn what_is_printed() {
    assert_eq!(link_lines(&json!({"ok":true,"url":"https://s/x","expires_at":1}), 30), "https://s/x\n30 天后失效");
    assert_eq!(link_lines(&json!({"ok":true,"url":"https://s/x","expires_at":null}), 0), "https://s/x");
    assert_eq!(link_word("unsupported kind", None).unwrap().1, "这种文件还不能生成链接");
    assert_eq!(link_word("too big", Some("a.png")).unwrap().1, "a.png 太大了：网页最多 25 MB，图片和视频最多 50 MB");
    assert_eq!(link_word("bad key", None).unwrap().1, "分享外链的密钥不对，在中心服务设置里改");
    assert_eq!(link_word("unknown op", None).unwrap().1, "对方的 rApp 要升级才能生成外链");
    assert!(link_word("gone", None).is_none());
}
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p rapp-cli res::` → FAIL.
- [ ] **Step 3: Implement.** `run`: the path made absolute against the cwd (the service canonicalizes); `center::url()` → `get_doc` → `settings_of`: `Why::NoService` → not running; `NoCenter`, `TooOld` or no usable settings → `out.fail("usage", NO_SETTINGS, None)`; `Offline`/`Reply` → its text. IPC through `ipc::call(cmd, LINK_CALL)`. `--json` prints `{"url","expires_at","updated"}` only. Errors: `link_word`, else `failure()` (this computer's `unknown cmd` → the existing old-version line). Parse's usage line becomes 「要写 add、card、toc、ls、get、put 或 link」. Help: `rapp res link <文件> [--json]          把文件发成外链（用中心服务设置里的分享外链），打印网址`.
- [ ] **Step 4: Run** → PASS; `nice -n 19 cargo clippy -p rapp-cli -p rapp-service -p rapp-hub -p rapp-net -p rapp-conn --all-targets -- -D warnings` → clean.
- [ ] **Step 5: Commit** — `feat(cli): rapp res link 把文件发成外链`

### Task 8: Dart — the settings document

**Files:**
- Create: `gui/lib/state/share_link_doc.dart`, `gui/test/state/share_link_doc_test.dart`
- Modify: `gui/lib/ui/main_state.dart` (`late final ShareLinkDoc shareLinkDoc` built beside `hostCallDoc` with `localDir: () => data.localDir`; added to `DocSync(docs: [...])`; reloaded wherever `hostCallDoc.reload()` is called)

**Interfaces:**
- Produces: `enum ShareExpiry { never(0, '永久'), d7(7, '7 天'), d30(30, '30 天'), d90(90, '90 天') }` with `final int days; final String label; static ShareExpiry of(Object? days)` (unknown → `d30`); `class ShareLinkDoc extends SyncedDoc with ChangeNotifier` — `name 'share-link'`, `label '分享外链'`, `String base`, `String key`, `ShareExpiry expiry` (default `d30`), `bool get ready` (base and key non-empty), `void set({required String base, required String key, required ShareExpiry expiry})` (trims; drops a trailing `/` of base; stamps `set` and `at`; writes; `onChange`; notifies), `Map<String, Object> get wire` (`{'base', 'key', 'days'}`, what requests carry), file `share-link.json` in `localDir` as `{at, doc}`, `merge`/`readable`/`adopt` as `HostCallDoc` (adopt notifies too).

- [ ] **Step 1: Write the failing tests** (in the manner of `host_call_doc_test.dart`)

```dart
test('is not ready without an address and a key, and is 30 天 by default', () {
  final d = ShareLinkDoc(localDir: () => dir);
  expect((d.ready, d.expiry), (false, ShareExpiry.d30));
  d.set(base: ' https://s.example/ ', key: 'k', expiry: ShareExpiry.never);
  expect((d.ready, d.base, d.wire), (true, 'https://s.example', {'base': 'https://s.example', 'key': 'k', 'days': 0}));
  expect(ShareLinkDoc(localDir: () => dir).expiry, ShareExpiry.never, reason: 'read back from local/share-link.json');
});
test('the later one wins a merge, theirs on a tie; what is not one counts as missing', () { /* … */ });
test('the center copy is taken and saved, and not sent back', () { /* adopt → file has it, onChange not called, listeners told */ });
test('the four choices of the spec', () {
  expect([for (final e in ShareExpiry.values) e.label], ['永久', '7 天', '30 天', '90 天']);
});
```

- [ ] **Step 2: Run** `cd gui && nice -n 19 ~/development/flutter/bin/flutter test test/state/share_link_doc_test.dart` → FAIL.
- [ ] **Step 3: Implement**, and register it with `DocSync` (its 「同步」 list then shows 「分享外链」).
- [ ] **Step 4: Run** it and `test/state/` → PASS.
- [ ] **Step 5: Commit** — `feat(gui): 分享外链的设置，随中心服务同步`

### Task 9: Dart — `LinkApi` on the service and the hub

**Files:**
- Create: `gui/lib/term/link_api.dart`
- Modify: `gui/lib/service_client.dart` (`ServiceFiles implements FilesApi, LinkApi`), `gui/lib/hub_client.dart` (`HubFiles implements FilesApi, LinkApi`), `gui/lib/ui/main_state.dart` (`LinkApi? get linkApi` — `_filesApi` when it is one; `ShareLinkTarget? linkTarget(String device, String? term, String path)` — null without a `linkApi`)
- Test: `gui/test/service_client_test.dart`, `gui/test/hub_client_test.dart`

**Interfaces:**
- Produces: `class Linked { const Linked(this.url, {this.expiresAt, this.updated = false}); final String url; final int? expiresAt; final bool updated; }`; `class LinkError extends FileError { const LinkError(super.why, {this.name}); final String? name; }`; `abstract class LinkApi { Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}); }` (fails with a `FileError`/`LinkError` in the device's word; a reply without `url` is `bad reply`); `class ShareLinkTarget { const ShareLinkTarget({required this.api, required this.doc, required this.device, this.term, required this.path}); …; ShareLinkTarget withPath(String path); }`. `ServiceFiles`: IPC `{'cmd': 'res_link', 'device': device, 'term': ?term, 'path': path, ...settings}`, this computer's `unknown cmd` → `FileError(oldService)`. `HubFiles`: `_request({'cmd': 'res_link', 'id': device, 'term': ?term, 'path': path, ...settings}, 'res_link')`.

- [ ] **Step 1: Write the failing tests**

```dart
// service_client_test.dart, beside the res_open test (add 'res_link' to the fake's case at line ~182)
test('asks its service for a link, and says why not', () async {
  svc.replies['res_link'] = {'ok': true, 'url': 'https://s/x', 'expires_at': 5, 'updated': true};
  final l = await files.link('111', term: 't', path: '/w/a.md', settings: {'base': 'https://s', 'key': 'k', 'days': 30});
  expect((l.url, l.expiresAt, l.updated), ('https://s/x', 5, true));
  expect(svc.got.last, {'cmd': 'res_link', 'device': '111', 'term': 't', 'path': '/w/a.md', 'base': 'https://s', 'key': 'k', 'days': 30});
  svc.replies['res_link'] = {'ok': false, 'error': 'too big', 'name': 'a.png'};
  await expectLater(files.link('111', path: '/a', settings: s),
      throwsA(isA<LinkError>().having((e) => (e.why, e.name), 'why', ('too big', 'a.png'))));
  // 'unknown cmd' → why == oldService; {'ok': true} without url → 'bad reply'
});
// hub_client_test.dart, beside "has one opened on its device"
test('has a link made on its device, and says why not', () async {
  // sent == {'cmd': 'res_link', 'id': '111', 'path': '/a', 'base': 'https://s', 'key': 'k', 'days': 0, 'req': anything};
  // answer {'event': 'res_link', 'id': '111', 'url': 'https://s/x', 'expires_at': null, 'updated': false} → Linked;
  // {'event': 'error', 'error': 'unknown op'} → FileError('unknown op')
});
```

- [ ] **Step 2: Run** `nice -n 19 ~/development/flutter/bin/flutter test test/service_client_test.dart test/hub_client_test.dart` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** — `feat(gui): 向设备请外链，经本机服务或 hub`

### Task 10: Dart — the settings dialog and the 「中心服务」 row

**Files:**
- Create: `gui/lib/pages/share_link_dialog.dart`, `gui/test/pages/share_link_dialog_test.dart`
- Modify: `gui/lib/pages/state_section.dart` (optional `ShareLinkDoc? shareLink`) and its four callers: `gui/lib/ui/main_window.dart` (two), `gui/lib/pages/global_sections.dart` (takes a `shareLink` and its caller passes `state.shareLinkDoc`), `gui/lib/phone/settings_page.dart`; `gui/test/pages/state_section_test.dart`

**Interfaces:**
- Consumes: `ShareLinkDoc`, `ShareExpiry` (Task 8).
- Produces: `Future<bool> showShareLinkDialog(BuildContext context, ShareLinkDoc doc)` — true when saved. Title 「分享外链」; 「服务地址」 (hint `https://`, `Key('share-link-base')`), 「密钥」 (obscured, `Key('share-link-key')`), 「默认有效期」 with the four `ShareExpiry` choices (`Key('share-link-days-<days>')`); 「取消」 and 「保存」 (`Key('share-link-save')`). Errors under the fields: 「要写 https:// 开头的地址」, 「要填密钥」. Built like `gui/lib/ui/device_name_dialog.dart` (RappButton, tokens); the phone's sizes come from the page's `ControlMetrics`. The row in `StateSection` (`Key('share-link-row')`): 「分享外链」, below it 「默认 30 天」/「默认永久」 when ready and 「还没填」 when not; a trailing `RappButton.secondary` 「设置」 (`Key('share-link-edit')`) opens the dialog; it rebuilds on the doc's changes.

- [ ] **Step 1: Write the failing tests**

```dart
testWidgets('saves an address, a key and an expiry, after checking them', (t) async {
  // save with nothing → '要写 https:// 开头的地址' and '要填密钥'; http://x → the address error;
  // https://s.example/, a key, '永久' → save → true; doc.base == 'https://s.example', doc.expiry == ShareExpiry.never;
  // the key field has obscureText
});
testWidgets('取消 keeps what was there', (t) async { /* false; doc unchanged */ });
// state_section_test.dart
testWidgets('the 中心服务 card has a 分享外链 row that opens the dialog', (t) async {
  // StateSection(sync: fake, shareLink: doc) → '分享外链', '还没填'; tap 'share-link-edit' → the dialog;
  // after doc.set(…, ShareExpiry.d90) → '默认 90 天'; StateSection without shareLink → no row
});
```

- [ ] **Step 2: Run** `nice -n 19 ~/development/flutter/bin/flutter test test/pages/share_link_dialog_test.dart test/pages/state_section_test.dart` → FAIL.
- [ ] **Step 3: Implement**, passing `state.shareLinkDoc` at the four call sites.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** — `feat(gui): 中心服务那一栏能改分享外链`

### Task 11: Dart — the 分享外链 action and the 分享 menu

**Files:**
- Create: `gui/lib/view/share_link.dart`, `gui/test/view/share_link_test.dart`
- Modify: `rust/service/src/res/link/kind.rs` (drop `#[ignore]` from `the_kinds_are_the_app_s`)

**Interfaces:**
- Consumes: `ShareLinkTarget`, `LinkApi`, `LinkError`, `Linked` (Task 9); `showShareLinkDialog` (Task 10); `ShareLinkDoc`, `ShareExpiry` (Task 8); `showRappMenu`/`RappMenuItem` (`gui/lib/ui/controls.dart`).
- Produces: `const linkKinds = {'md', 'markdown', 'html', 'htm', 'jpg', 'jpeg', 'png', 'gif', 'webp', 'svg', 'avif', 'heic', 'heif', 'mp4', 'webm', 'mov'};` (the Rust test compares); `bool linkable(String path)`; `String linkWords(Object e)` (the Rulings' table); `String copiedWords(ShareExpiry e)`; `Future<void> shareAsLink(BuildContext context, ShareLinkTarget target, {void Function(String words)? tell, Future<void> Function(String url)? shareUrl, Future<void> Function(String text)? copy})` — test seams; by default `copy` is `Clipboard.setData` and `shareUrl` is `mobileChannel.shareUrl` where `caps.systemOpen`, else none; `Future<void> shareMenu(BuildContext context, {required Future<void> Function() file, ShareLinkTarget? link, Rect? at})` — without `link` it runs `file` at once; with one, `showRappMenu` with 「分享文件」 (`Key('share-file')`) and 「分享外链」 (`Key('share-link')`), at `at` (null: the top right, below the bar).

`shareAsLink`: not `linkable` → 「这种文件还不能生成链接」, nothing asked; the doc not ready → the dialog (false: stop there); 「正在生成链接…」 while it waits; success → copy, then `copiedWords(doc.expiry)` with `SnackBarAction(label: '分享')` when there is a `shareUrl`; failure → `linkWords(e)`. Words go to the `ScaffoldMessenger` when there is one, else to `tell`.

- [ ] **Step 1: Write the failing tests**

```dart
testWidgets('the first time asks for the settings, then copies the link and says until when', (t) async {
  // fake LinkApi answers Linked('https://s/x'); doc not ready → the dialog → fill, 30 天, 保存
  // → copied == ['https://s/x']; find.text('链接已复制，30 天后失效'); fake got settings {'base','key','days': 30}
  // a second time: no dialog
});
testWidgets('永久 only says it is copied; 分享 hands the link on', (t) async { /* '链接已复制'; tap '分享' → shared == ['https://s/x'] */ });
testWidgets('a pdf is refused at once and nobody is asked', (t) async { /* '这种文件还不能生成链接'; no call, no dialog */ });
test("what the device says, in the app's words", () {
  expect(linkWords(const FileError('unknown op')), '对方的 rApp 要升级才能生成外链');
  expect(linkWords(const FileError('old version')), '对方的 rApp 要升级才能生成外链');
  expect(linkWords(const FileError('unsupported kind')), '这种文件还不能生成链接');
  expect(linkWords(const FileError(oldService)), '本机的 rApp 服务太旧，重启 rApp 再试');
  expect(linkWords(const LinkError('too big', name: 'a.png')), 'a.png 太大了：网页最多 25 MB，图片和视频最多 50 MB');
  expect(linkWords(const FileError('bad key')), '分享外链的密钥不对，在中心服务设置里改');
  expect(linkWords(const FileError('zzz')), '没有生成链接');
  expect(copiedWords(ShareExpiry.d7), '链接已复制，7 天后失效');
  expect(copiedWords(ShareExpiry.never), '链接已复制');
});
testWidgets('the 分享 menu has both, or acts at once without a link', (t) async { /* … */ });
```

- [ ] **Step 2: Run** `nice -n 19 ~/development/flutter/bin/flutter test test/view/share_link_test.dart` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** it, and `cd rust && nice -n 19 cargo test -p rapp-service the_kinds_are_the_app_s` → PASS.
- [ ] **Step 5: Commit** — `feat(gui): 分享外链，复制网址并说几天后失效`

### Task 12: Dart — the entry points

**Files:**
- Modify: `gui/lib/view/show_copy.dart` (`ViewFile.link`); `gui/lib/term/open_file.dart` (`FileOpener.linkOf`; the `ViewFile` it opens gets `link: linkOf?.call(f.path)`); `gui/lib/ui/main_state.dart` (both `FileOpener(...)` get `linkOf: (source) => linkTarget(id, app, source)` / `linkTarget(device, term, source)`); `gui/lib/view/viewer_page.dart`, `reader.dart`, `copy_page.dart` (the DocBar 分享 → `shareMenu(context, file: _share, link: widget.file.link)`; a `ViewFile` made for a followed link gets `link: f.link?.withPath(source)`); `gui/lib/view/video_page.dart` (its top 分享, anchored at the button); `gui/lib/files/from_list.dart` (分享 → the menu with `link: f.source == null ? null : _state.linkTarget(f.device, null, f.source!)`; the `ViewFile` it opens carries the same); `gui/lib/ui/resources_tab.dart` (a transfer's 分享 → the menu with `link: caps.hasService && x.down && x.path != null ? state.linkTarget(state.data.deviceId()!, null, x.path!) : null`)
- Test: `gui/test/view/viewer_page_test.dart`, `reader_test.dart`, `video_page_test.dart`, `gui/test/files/from_list_test.dart`, `gui/test/term/open_file_test.dart`, `gui/test/ui/side_panel_test.dart`

**Interfaces:**
- Consumes: `shareMenu`, `shareAsLink`, `ShareLinkTarget`, `MainState.linkTarget`.
- Produces: `ViewFile({…, this.link})` with `final ShareLinkTarget? link;`; `FileOpener({…, this.linkOf})` with `final ShareLinkTarget? Function(String source)? linkOf;`.

- [ ] **Step 1: Write the failing tests** — one per entry, each with a fake `LinkApi` and a ready `ShareLinkDoc`:

```dart
testWidgets('the DocBar 分享 offers 分享外链 for a file of a session', (t) async {
  // ViewerPage(ViewFile(…, link: target('/w/a.md', term: 't'))) → tap Key('doc-share') → tap Key('share-link')
  // → fake.calls == [('111', 't', '/w/a.md')]; '链接已复制，30 天后失效'
});
testWidgets('without a link target 分享 shares the file at once', (t) async { /* as before, no menu */ });
// reader_test: a followed link keeps the target, with the new path
// video_page_test: the top 分享 → the menu → 分享外链 → a call with the video's source
// from_list_test: a copy with a source → the menu → a call ('<device>', null, source); a copy sent here → no 分享外链
// open_file_test: the ViewFile handed to openCopy has link.path == f.path and link.term == the opener's term
// side_panel_test: an arrived transfer offers 分享外链 for its local path where caps.hasService, and not on a phone
```

- [ ] **Step 2: Run** those files → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** them, then `nice -n 19 ~/development/flutter/bin/flutter analyze` → no issues.
- [ ] **Step 5: Commit** — `feat(gui): 看文件页、视频页、资源页的「分享」都能发外链`

### Task 13: The gate, and the checks left for the real devices

**Files:**
- Modify: `tasks/todo.md` (a 「分享外链」 block of real-device checks)

- [ ] **Step 1: Full gate**, one heavy job at a time: `cd rust && nice -n 19 cargo test --workspace --no-fail-fast`; `nice -n 19 cargo clippy --workspace --all-targets -- -D warnings`; `cd ../gui && nice -n 19 ~/development/flutter/bin/flutter analyze && nice -n 19 ~/development/flutter/bin/flutter test`. Expected: all pass (failures known on this Mac regardless of this branch are noted, not fixed here).
- [ ] **Step 2: Key sweep** — `rg -n 'key' rust/service/src/res/link rust/hub/src/res.rs rust/cli/src/res.rs | rg -i 'log|emit|print'` shows nothing that prints the key; `rg -n "'key'" gui/lib | rg -i 'log|print|debug'` shows nothing.
- [ ] **Step 3: Write the checks into `tasks/todo.md`** (no test called the live Worker): (1) Mac: the 「中心服务」 row → the NoteMD Worker's address and key → a session's Markdown with a picture → 分享外链 → the link opens in a browser, the picture shows, dark mode follows; (2) the same document edited → the same link, the new text; (3) 永久 on the live Worker: the page and a picture still open the next day (KV and R2 take the 100-year TTL); (4) iPhone Duo and the Android tablet: a document page → 分享外链 → the toast's 「分享」 opens the share sheet; (5) a jpg, an mp4 and a PDF from the 资源页; (6) the other device on an older version → 「对方的 rApp 要升级才能生成外链」; (7) `rapp res link <文件>` in a terminal, with and without the center document; (8) the Windows machine: `scripts/check-windows.ps1` (curl.exe path).
- [ ] **Step 4: Commit** — `docs(todo): 分享外链的实机检查`
