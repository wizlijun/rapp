//! Request lines shared by service and hub (spec §2.2, §2.3).
//! Replies are plain `serde_json::Value`s built with `line::ok` / `line::err`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A key that must never reach a log: it travels in a request, and its `Debug` shows nothing of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    // B → A
    Auth {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
        /// Self-declared device name ("自称", observability spec §4); never trusted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    ListApps,
    /// The apps installed on the device, running or not (plan 2026-12-04-rapp-installed-apps): `{"ok":true,"apps":[{"app",
    /// "name","uses"?,"last"?}]}`. Asked only of a device whose `list_apps` capabilities carry `installed` (macOS);
    /// an older device answers "unknown op".
    ListInstalled,
    /// 看一眼 (peek spec): what `app` is doing, for a card of it that is not open on the asking device. In use: who
    /// has it; else, with `rules` (the asker's state-rules pack for it, JSON), the first state the rules read off
    /// it in a short quiet look. Old devices answer `unknown op`.
    Peek {
        app: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        rules: String,
    },
    /// Read this device's logs (log screen spec §3); answered from `State::log_dir`.
    Logs(crate::logq::LogQuery),
    /// Presence probe: answered ok, never logged, starts nothing.
    Ping,
    Open {
        app: String,
        /// A file-transfer side connection, not a viewing session (kept out of 访问记录).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        side: bool,
        /// `desktop:` only, opt-in: show whatever is on the Mac's screen (follow-the-screen spec §4), asked only of a
        /// device whose `list_apps` capabilities carry `follows_screen`. Without it (every older client) the
        /// owner's own desktop, as before.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow: bool,
    },
    /// Who is on the Mac's screen now and whenever it changes, until the stream closes (follow-the-screen spec §4):
    /// `{"ok":true,"screen":{"who":"loginwindow"|"user"|"unclear","name"?,"own","installed","owner"?}}`. `name`: the
    /// account on the screen; `own`: that is the owner; `installed`: the system component that shows another
    /// session is there (without it `who` still says who is on the screen, and `open` gives the owner's own
    /// desktop); `owner`: the owner file's name, whoever is on the screen. A line goes out before the sessions that
    /// follow the screen are ended for a change. Asked only of a device whose `list_apps` capabilities carry
    /// `follows_screen`; an older device answers "unknown op".
    WatchScreen,
    /// Give the Mac's screen to the login window while the owner is on it: `{"ok":true}`, or why not.
    HandOver,
    /// The device's terminal sessions, once.
    ListTerms,
    /// The device's terminal sessions now and whenever they change, until the stream closes.
    WatchTerms,
    /// A new text terminal: a window on this device that runs `rapp-term run`, started with `app`; `shell` is one
    /// of the device's listed shells (none: its default).
    OpenTerm {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        /// A terminal session id: the new one opens beside it (same directory).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        app: String,
        /// A terminal session id that is gone: its label (title and note) moves to the new terminal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label_from: Option<String>,
    },
    /// End terminal session `term`.
    EndTerm { term: String },
    /// Mark terminal session `term` 外部风险, or with `off` take the mark off (external-risk card spec §3.2): `{"ok":true,
    /// "term","risk"}`. `via` is how it was asked: `app` a person in the app, which a paired device has done at once; `cli` a
    /// command. A mark is put on for anyone; it is taken off at once only for `app` from a paired device, else once a person
    /// allows it on a card there (asked once: the answer is `waiting`). An older device answers "unknown op".
    RiskTerm {
        term: String,
        #[serde(default)]
        off: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<String>,
    },
    /// Hand terminal session `term` to the device's Host, or with `off` take it back (adopt-term spec §2.3): `{"ok":true,
    /// "term","adopted","changed"}`. `via`: `app` a person in the app, done at once from a paired device; anything else waits
    /// on a card there for a person (the answer now is `waiting`). A guest is refused (`only person`). An older device answers
    /// "unknown op"; the app offers it only where the list says `adopt`.
    AdoptTerm {
        term: String,
        #[serde(default)]
        off: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<String>,
    },
    /// Text, then Return, then keys into terminal session `term`, with no view (so no resize).
    /// With `seq`, only while the session's program status is still that snapshot.
    ReplyTerm {
        term: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seq: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        enter: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        keys: Vec<String>,
    },
    /// `rapp term` from a terminal of another device: `cmd` is `ls`, `find`, `open`, `send`, `read` or `end`, `args` what it
    /// takes; `caller` is the terminal it was typed in. `host_send` (`rapp host send --on`) is a line to the Host of the
    /// device, `args` `{"text"}`. An older device answers "unknown op" and does nothing.
    TermCmd {
        cmd: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caller: Option<FarCaller>,
        args: Value,
    },
    /// `rapp app` from a terminal of another device, for an app on this Mac: `verb` is `ls`, `send`, `wait` or `read`,
    /// `args` what it takes (the app, the text, the chat). An older device answers "unknown op" and does nothing.
    AppCmd { verb: String, args: Value },
    /// Restore saved terminals (those of `keys`; none given: all of them), opened with `app`.
    RestoreTerms {
        #[serde(default)]
        keys: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
    },
    /// Forget saved terminals (those of `keys`; none given: all of them).
    ForgetTerms {
        #[serde(default)]
        keys: Vec<String>,
    },
    /// A person closes the empty terminals (term-clean spec): with `dry` only which they are, `{"ok":true,"terms","saved"}`;
    /// else the live ones of `terms` and those of `keys` in the restore list that are still empty, `{"ok":true,"closed",
    /// "forgot","skipped"}`. None given closes none. An older device answers "unknown op"; the app offers it only where the
    /// list says `clean`.
    CleanTerms {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dry: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        terms: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        keys: Vec<String>,
    },
    /// A person undoes what a clean did to `keys`: those it closed opened again in a window of `app` when the device has that
    /// one, those it took out of the restore list put back: `{"ok":true,"reopened","restored","failed"}`.
    CleanUndo {
        #[serde(default)]
        keys: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
    },
    /// A person puts terminal session `term` away, whoever opened it; with `force` also while its program works or asks:
    /// `{"ok":true}`. An older device answers "unknown op".
    ParkTerm {
        term: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        force: bool,
    },
    /// A person takes a terminal that is not alive up again, named by its key, in a window of `app` when the device has
    /// that one: `{"ok":true,"term","convo"?}`. An older device answers "unknown op".
    ResumeTerm {
        term: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
    },
    /// The terminals that are not alive, as another device may see them: those put away (`parked`) or the others, a page
    /// from the `from`th on: `{"ok":true,"rows","next"?}`. An older device answers "unknown op".
    EndedTerms {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        parked: bool,
        #[serde(default, skip_serializing_if = "is_zero")]
        from: u64,
    },
    /// The record of terminal `term`, as another device may see it, with a page of its timeline from the byte `from` on:
    /// `{"ok":true,"term","live","row","lines","next"?}`. An older device answers "unknown op".
    TermRecord {
        term: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        from: u64,
        /// The page holds about the last this many bytes instead (chat); the answer says `"tail":true`. An older device
        /// does not know it and answers the page from `from`, without `tail`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<u64>,
    },
    /// Give terminal session `term` the name `name`.
    RenameTerm { term: String, name: String },
    /// Keep the terminal apps of the device asked in this order: new terminals open in the first one it has. A device
    /// whose terminal list has no `ordered` is older and answers "unknown op".
    SetTermApps { apps: Vec<String> },
    /// What terminal session `term` has handed over. `dirs`: the asker knows folders, so they are on the list too; an
    /// older device leaves them out all the same.
    ResList {
        term: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dirs: bool,
    },
    /// What is right in the folder `path` of the list of `term`, one level: `{"ok":true,"path","items":[{"name","path",
    /// "dir"?,"size"?,"mtime","enter"?}],"more"?}`, `path` the folder's with links followed, `enter` on a folder that is
    /// on the list itself, and `more` how many are left out. Listing it counts as a person's tap on the folder. An older
    /// device answers "unknown op".
    ResDir { term: String, path: String },
    /// What `path`, written as a person saw it in what session `term` said (its Host's answers in the round table, the
    /// owner's own lines to it, or its screen and history: rt-doc-open), is on the device asked: a relative path from the
    /// session's directories, `~/` from that device's home. Found, it goes on the list as one found on the screen, for the
    /// person who tapped it: `{"ok":true,"path","addr","dir"?}`. Refused as `res_get` is (`not handed over`: it was not
    /// said there; `gone`: nothing is there; `denied`; `no session`). An older device answers "unknown op".
    ResFind { term: String, path: String },
    /// The bytes of `path`, which `term` has handed over, from `offset` on. `ui`: a person tapped it.
    ResGet {
        term: String,
        path: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        offset: u64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ui: bool,
    },
    /// A smaller copy of the picture or video `path`, which `term` has handed over, from `offset` on, made there first.
    /// The reply is `res_get`'s with `orig` (the original's size) and `w`/`h` (the copy's pixels, when known), `size` the
    /// copy's and `mtime` the original's; or `making` with `pct` and `ahead` (files before it), to be asked again; or
    /// `original`: get that one. An older device answers "unknown op".
    ResPreview {
        term: String,
        path: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        offset: u64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ui: bool,
    },
    /// Open `path`, which `term` has handed over, on the device asked, in its default app, for a person who wants to see
    /// it there: the reply names that `app`. A device that can says `opens` in its `res_list`.
    ResOpen { term: String, path: String },
    /// Make `path`, which `term` has handed over, a public link, on the device asked: it sends the file to the sharing
    /// service at `base` with `key`, for `days` days (0: for good). The reply has the `url`. An older device answers
    /// "unknown op".
    ResLink {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        term: String,
        path: String,
        base: String,
        key: Secret,
        #[serde(default)]
        days: u16,
    },
    /// A file for `term`: `size` bytes follow the reply, from `offset` on. `mtime` (ms) is the source file's
    /// modification time, so a resumed upload never continues a different file of the same name and size.
    /// `again`: not the first one of this file, and none before succeeded for the sender. When one was taken, the reply has
    /// all of it and its path follows; an older device does not know the field, and takes the file once more.
    ResPut {
        term: String,
        name: String,
        size: u64,
        #[serde(default, skip_serializing_if = "is_zero")]
        offset: u64,
        #[serde(default, skip_serializing_if = "is_zero")]
        mtime: u64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        again: bool,
    },
    /// How the document `path` that session `term` handed over is, and again whenever that changes, until the stream closes
    /// (live documents spec §5.2): `{"ok":true,"doc","epoch","n","rev","size","at","state","can"}`, then lines with what is
    /// new, and `{"ok":true,"beat":true}` when nothing was for a while. Never the text itself. `have`: the `rev` of the copy
    /// the asker has; nothing goes by it yet. An older device answers `unknown op`, one with 「实时文档」 off `component_off`.
    DocWatch {
        term: String,
        path: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        have: String,
        /// 2: the asker knows step 2 of live documents, and hears `more` too (step 2 spec §13.2); 3: step 3 too, and `more`
        /// has `home`, `held`, `moved` and `merge` (step 3 spec §12.2); 0: it does not.
        #[serde(default, skip_serializing_if = "is_zero")]
        v: u64,
    },
    /// The notes on the document `path` of session `term` (live documents step 2, §13.1): `{"ok":true,"note_rev","home",
    /// "items"}`. An older device answers `unknown op` to this and to every `doc_*` below.
    DocNotes { term: String, path: String },
    /// Its last versions, the newest first: `{"ok":true,"rows":[{"n","rev","at","how","by","bytes"}]}`.
    DocLog {
        term: String,
        path: String,
        /// 3: each row says too from which terminal and computer, and which parts changed (step 3 spec §8); 0: as in step 2.
        #[serde(default, skip_serializing_if = "is_zero")]
        v: u64,
    },
    /// One version of it, `rev` (empty: as it is now): `{"ok":true,"size","rev"}`, then its bytes.
    DocGet { term: String, path: String, rev: String },
    /// What waits for a person: `{"ok":true,"conflicts":[…],"covered":[…]}`.
    DocAsks { term: String, path: String },
    /// The documents that are kept open there: `{"ok":true,"docs":[{"path","term","title","at","n","rev"}]}`.
    DocList,
    /// Change one paragraph, seen at version `base`: `{"ok":true,"n","rev"}`, or `conflict` with the id of the copy kept.
    /// `mid` is the change's own id, here and below: the same one again is answered the same, and nothing is done twice.
    /// `redo`: it brings back that change, which was overwritten.
    /// Step 3 (spec §5.2, §12.1): `whole` instead of `edit` hands over the whole document, sent before in `doc_up` pieces, to
    /// be merged on `base`; `exact`: not merged when `base` is not what it is now, `stale` then. Both or neither of `edit`
    /// and `whole` is `bad_args`. A device of step 2 does not read one without `edit`.
    DocPut {
        term: String,
        path: String,
        mid: String,
        base: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edit: Option<DocEdit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        whole: Option<DocWhole>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exact: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        redo: Option<String>,
    },
    /// Do `act` to the notes: `{"ok":true,"key","state"}`. It stays raw JSON: `docs::notes` of the service reads it.
    DocNote { term: String, path: String, mid: String, act: Value },
    /// Settle the conflict `id`: `take` is `mine`, `now`, `both` or `file`. The reply is `doc_put`'s.
    DocPick { term: String, path: String, mid: String, id: String, take: String },
    /// Put version `rev` back. The reply is `doc_put`'s.
    DocRestore { term: String, path: String, mid: String, rev: String },
    /// Do not ask again about the change `of`, which was overwritten.
    DocSkip { term: String, path: String, mid: String, of: String },
    /// One piece of a whole document for a `doc_put` with `whole` (step 3 spec §5.2): `text` from byte `at` on, cut where a
    /// letter ends. `{"ok":true,"have":<bytes so far>}`; the same piece again is answered the same.
    DocUp { term: String, path: String, up: String, at: u64, text: String },
    /// Someone is changing `part` on a phone (§6.3), said again every 10 seconds; `off`: no more. `{"ok":true}`. Not a write.
    DocHold {
        term: String,
        path: String,
        part: DocPart,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        off: bool,
    },
    /// Where this device has the document that is `home` (§11.2): `{"ok":true,"path","rev","n","size","at"}` or `not here`.
    DocFind { home: DocHome },
    /// This device keeps `path` from now on, instead of `from` (§11.4): `{"ok":true,"addr","rev","n"}`. Writes no file.
    DocTake { term: String, path: String, from: DocFrom },
    /// The document `path` here is kept on `to` now (§11.5); null: here again. `{"ok":true}`.
    DocMoved {
        term: String,
        path: String,
        #[serde(default)]
        to: Option<DocTo>,
    },
    /// A command on the asking computer asks `ask`, one of the `doc_*` above, as `by` (its AI tool or `--by`) in its terminal
    /// `term` (by name) (step 3 spec §5.4). Which computer that is, the connection says. The reply is that of `ask`.
    DocBy {
        by: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        term: String,
        ask: Box<Op>,
    },
    /// The device's session labels now and whenever they change (the whole table each time), until the stream closes.
    WatchLabels,
    /// Label session `app` (a bundle id or a terminal id) with `title` and `note`; both empty clears it.
    SetLabel { app: String, title: String, note: String },
    /// Clear session `app`'s label; a missing one is not an error.
    ResetLabel { app: String },
    /// The asking phone's push registration here (push spec §3.1, §6): `on` with the gateway's `ticket` and the phone's
    /// `key` for the card reference, its quiet hours (`[from, to]`, minutes of its day), its `tz` (minutes east of UTC)
    /// and the sessions it muted; `on:false` takes it off (ticket and key with it).
    PushReg {
        on: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ticket: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quiet: Option<(u16, u16)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tz: Option<i32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        muted: Vec<String>,
    },
    /// The ports this device shares with the caller.
    ListShares,
    /// Open a TCP forward to one of the ports this device shares with the caller.
    Forward { port: u16 },
    /// The UDP half of a KVM share's session (rapp-edge design §4): the stream then carries datagrams in frames
    /// (`rapp_ports::kvm`). An older device answers "unknown op", and the share is carried as plain TCP.
    KvmUdp { port: u16 },
    /// Turn this connection into a multiplexed channel carrying many streams.
    Mux,
    /// This device's whole share table (for a device that is allowed to set it).
    Shares,
    /// Share `ports`. `ports` and `allow` stay raw JSON: a bad one is answered "bad port" by sharing.rs, not "unknown op".
    Share {
        #[serde(default)]
        ports: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        #[serde(default, skip_serializing_if = "Value::is_null")]
        allow: Value,
        /// What the share speaks (`http`, `https`, `tcp`, `ssh`); a bad one is answered "bad proto".
        /// Left out of the wire when None, so an older device sees the request it knows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proto: Option<String>,
        /// A temporary share for a link tapped on another device; raw JSON (`{"term":..}`), a bad one is
        /// answered "bad lease" by sharing.rs. Left out of the wire when None.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lease: Option<Value>,
    },
    Unshare {
        #[serde(default)]
        port: Value,
        /// Take back a lease only; left out of the wire when false.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        lease: bool,
    },
    /// "Device `id` has a state service on its port `port`" (`on: false`: no longer). A device that
    /// learns of one tells the devices it knows; an older device answers "unknown op".
    StateSink { id: String, port: u16, on: bool },
    /// Turn the companion service `name` (`"state"`) of the device asked on or off; without `on`,
    /// only ask for its status. Same rule as `Share`: a key-trusted device only. An older device
    /// answers "unknown op".
    SetService {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on: Option<bool>,
    },
    /// This device's load (device-load spec §10), once: `history` adds the last hour, `top` the busiest processes.
    Load {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        history: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        top: bool,
    },
    /// This device's load with its history, then one line per sample, until the stream closes.
    WatchLoad,
    /// 不锁屏 of the device asked: turn it on or off; without `on`, only ask where it stands. The reply is
    /// `{"ok":true,"no_lock":bool,"no_lock_held":bool}`. Same rule as `SetService`: a key-trusted device only.
    /// An older device answers "unknown op".
    NoLock {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on: Option<bool>,
    },
    /// The pass pack this device was given (auth spec §5): `{"ok":true,"env","ca"?,"keys"?,"until","ports":[{"port","local"?}]}`,
    /// or `no pass`. Who asks is the fingerprint of the connection. An older device answers "unknown op".
    AuthGet,
    /// The components of the device asked (components spec §8.1): `{"ok":true,"components":[..]}`. An older device
    /// answers "unknown op": it has no components, only the device load.
    Components,
    /// The device's components, then the whole list again each time one is switched, set up or changes status, until
    /// the stream closes.
    WatchComponents,
    /// Switch a component on or off and/or replace its settings (`config` whole, with the `rev` it was read at).
    /// Same rule as `NoLock`: a key-trusted device only.
    /// AI usage (AI usage spec §15): the device's snapshot once (quota, today, this week and month).
    AiUsage,
    /// The snapshot, then again whenever it changes, until the stream closes.
    WatchAiUsage,
    /// The tasks active since `since` (unix seconds), until `until`. A key-trusted device only.
    AiUsageTasks {
        since: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
    },
    /// The last `days` daily rows.
    AiUsageDaily { days: u64 },
    /// Read the files again now; the snapshot after.
    AiUsageRefresh,
    /// Link (`on`) or unlink a CLI's status bar to get its quota (`claude`, `agy`). A key-trusted device only.
    AiUsageLink { provider: String, on: bool },
    /// Drop the device's AI usage records. A key-trusted device only.
    AiUsageClear,
    /// The Host's profile (Host profile spec 2026-12-10 §4.7): what `rapp host profile --json` prints, with
    /// `"avatar": {"tag","mime","data"?}` (data in base64, left out when `avatar` is the tag the asker has already).
    /// `component_off` while the Host component is off. A key-trusted device only. An older device answers "unknown op".
    HostProfile {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        avatar: Option<String>,
    },
    /// The Host's `rapp-host.json` (Host settings spec 2026-12-10 §6):
    /// `{"ok":true,"dir","config","rev","harnesses","tools","soul"}`, `config` and `rev` null while the directory has none;
    /// `soul`: SOUL.md's `{file, rev, levels}` (every trait, null when not set), `{error}` when it cannot be read;
    /// `models`: MODELS.md's `{file, rev, rows: [{vendor, model, effort, tier}], uses, confirmed, draft, errors: [{line,
    /// text, why}]}` (model tier spec §5), the draft written first where a Host has none, `{error}` when it cannot be read;
    /// `tools`: the table of AI tools (`rapp_patrol::tools`), each `{program, name, skills, found}`; `harnesses`: the
    /// programs this device has, the table's then the Host's own start program when the table does not have it;
    /// `model_list`: where the Host's own tool runs more than one maker's models (opencode, agy), the models it lists
    /// itself, `{prog, models: [{id, name}]}` (`name` null where the tool shows none), left out when it is not read;
    /// `scope`: the 「## 范围」 section of CORE.md, `{file, rev, text}` (who-directory spec §5.5), `{error}` when it cannot
    /// be read.
    /// Read in the directory the Host component is set to, else its default, also while it is off. A key-trusted device
    /// only. An older device answers "unknown op".
    HostGet,
    /// Change the Host's `rapp-host.json`, in this order: `avatar` (PNG or JPEG in base64) is written beside it and
    /// `set.profile.avatar` names it; `set` (top-level keys, each whole) needs the `rev` it was read at, or `call` alone
    /// sets `profile.call` with no `rev`; `install` (a program's name, `rapp_patrol::tools::valid_program`) writes its skills. `{"ok":true,"rev"}`,
    /// or `{"ok":false,"error":"stale","rev","config"}` with nothing written. A key-trusted device only.
    HostSet {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        avatar: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        install: Option<String>,
        /// The soul matrix (soul matrix spec §5): `{rev, levels: {key: 1–5}}`, the changed traits only, `rev` that of
        /// SOUL.md as `host_get` read it. Sent alone. `{"ok":true,"soul"}`, or `{"ok":false,"error":"stale","soul"}` with
        /// nothing written. An older device ignores it: send it only to one whose `host_get` has `soul`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        soul: Option<Value>,
        /// The model policy (model tier spec §5): `{rev, rows?: [{vendor, model, effort, tier}], uses?, confirm?}`, `rev`
        /// that of MODELS.md as `host_get` read it. Sent alone. `rows` and `uses` rewrite their part of the file;
        /// `confirm` then records its rows as the owner's. `{"ok":true,"models"}`, or `{"ok":false,"error":"stale","models"}`
        /// with nothing written. An older device ignores it: send it only to one whose `host_get` has `models`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        models: Option<Value>,
        /// The scope (who-directory spec §5.5): `{rev, text}`, the whole text of CORE.md's 「## 范围」, `rev` that of
        /// CORE.md as `host_get` read it. Sent alone. `{"ok":true,"scope"}`, or `{"ok":false,"error":"stale","scope"}` with
        /// nothing written; once written it goes into the directory at once. An older device ignores it: send it only to
        /// one whose `host_get` has `scope`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<Value>,
    },
    /// Put a Host to work in `dir` (Host settings spec §5): the directory, `rapp-host.json` with the profile, the
    /// documents, the skills of `harness`, the Host component on. `{"ok","steps":[{"step","ok","why"?,"note"?}]}`, ending
    /// at the first step that failed; nothing there is overwritten. A key-trusted device only.
    HostInit {
        dir: String,
        harness: String,
        name: String,
        /// `YYYY-MM-DD`.
        since: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        avatar: Option<String>,
        /// 上岗's note for the first version (empty by default): a new profile starts with `versions: [{since, note}]`.
        /// None (a directory move): no versions are written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// The Host's scheduled jobs (cron spec 2026-12-10 §7, §10): `act` is `list`; `put` (the owner's whole list,
    /// `jobs`, at `rev`, `""` while there is no `cron.json`), `approve`, `reject` or `run` (job `job`; not `id`, which the hub takes for the device's). The answer is
    /// `{"ok":true,"rev","skipMissed","jobs"}` (each job with its `state`, `when`, `what`, a command's `approval` and
    /// `sig`), or `stale` with the same fields and nothing written. `approve` is refused from the local IPC (the Host's
    /// harness reaches it): this machine's app writes the approval itself. A key-trusted device only. An older device
    /// answers "unknown op".
    HostCron {
        act: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        job: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        jobs: Option<Value>,
        /// Where an `approve` was pressed, as the app says: `desktop`, `phone` or `tablet`. Only recorded, for the owner
        /// to read; it decides nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ui: Option<String>,
    },
    /// Have the Host component act now (Host apply-now spec 2026-12-11): `act` is `apply` (after a write: look now, a
    /// round now when `parts` has `patrol`, a line to the Host for the parts it reads itself), `onboard` (立即上岗: open its
    /// terminal now) or `restart` (重新上岗: end its terminal and open it again, taking up its conversation). The answer
    /// comes once it took effect, `{"ok":true,…}`, or `{"ok":false,"error"}` in plain words after a bounded wait;
    /// `component_off` while the component is off. A key-trusted device only. An older device answers "unknown op".
    HostAct {
        act: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parts: Option<Vec<String>>,
    },
    /// 主机资源诊断 (resource-diag spec 2026-12-13 §8): `act` is `start` (`tool`?: open a terminal running the user's AI
    /// tool on this device's `TASK.md`), `show` (`run`?, else the newest), `apply` (`run`, `plan` from 1, `sig` as
    /// `show` gave it), `log`, `prompt_get` or `prompt_set` (`text`, empty: back to the default). `via` is how the person
    /// asked (`app` or `cli`); a device that gets it from another records `remote` whatever it says. Every answer has the
    /// `act`. macOS only for `start` (`not_supported` elsewhere). A key-trusted device only. An older device answers
    /// "unknown op".
    Diag {
        act: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plan: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sig: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<String>,
    },
    /// What is open for the Host Agent terminal, the 4 classes there are, and the audit lines of the last 7 days
    /// (exec-permission spec §4.3, §4.9): `{"ok":true,"open":[..],"builtin":[..],"recent":[..],"why"?}`. A key-trusted
    /// device only: the lines have what was run, word for word.
    Trust,
    /// Open or close a kind for the Host Agent terminal: only a person does that, so a key-trusted device only. `text`:
    /// a literal kind's own line.
    SetTrust {
        kind: String,
        open: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// What the person is doing with an allow: see `mark`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mark: Option<String>,
        /// The audit line (its `ts`) the mark is about.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        of: Option<u64>,
    },
    /// Take away the rule `id` of `approve.json` (approve-tier spec §3.8): what a person let an AI tool's questions through
    /// for beyond once. A key-trusted device only, as `set_trust`; answered with the page, as `trust` is. The rules come in
    /// that page, under `approve`.
    SetApprove { id: String },
    SetComponent {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        config: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<u64>,
    },
    /// The canvases of `project` in its repo on the device asked (canvas spec §9, D27):
    /// `{"ok":true,"canvas_dir":"canvas/"|null,"canvases":["canvas/progress.canvas",…]}`, `canvas_dir` null and
    /// `canvases` empty when the entry table names no canvas directory. A key-trusted device only. An older device
    /// answers "unknown op".
    CanvasList { project: String },
    /// The files canvas `file` (relative to the repo root) is drawn from, in one package (D30):
    /// `{"ok":true,"digest","bundle"}`, or `{"ok":true,"digest","unchanged":true}` when `digest` is the package's still.
    /// A key-trusted device only. An older device answers "unknown op".
    CanvasFiles {
        project: String,
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        digest: Option<String>,
    },
    /// One file of `project`'s repo, by its path in the repo, as bytes (D31: nothing outside the repo):
    /// `{"ok":true,"path","size","data":"<base64>"}`. A key-trusted device only. An older device answers "unknown op".
    ProjectFile { project: String, path: String },
    /// Move or resize container `node` of canvas `file`: only its four numbers change in the source (§10 `place`):
    /// `{"ok":true,"digest"}`, the package's digest after the write. A key-trusted device only. An older device
    /// answers "unknown op".
    CanvasPlace { project: String, file: String, node: String, x: i64, y: i64, width: i64, height: i64 },
    /// `rapp chat` from a phone or tablet (round-table spec §7, §11): `act` is `ls`, `log`, `seen`, `seat`, `say` or `stop`, and
    /// `args` the IPC command's own fields (`device`, `limit`, `text`, `queue`, `op`, `order`, `sent`). Every answer
    /// names its `act`. What a paired device says is the owner's: no source at its end. A key-trusted device only, never a
    /// guest. An older device answers "unknown op".
    Chat {
        act: String,
        #[serde(default, skip_serializing_if = "Value::is_null")]
        args: Value,
    },
    /// The security check (security patrol spec §7.2): what this computer's own ledger of security events gives of the
    /// last `since` minutes (1–43200): `{"ok":true,"local":{device,findings,counts,coverage}}`, its own findings and the
    /// hourly counts the computer that sums up runs the family's rules on. A paired key-trusted device only, never a
    /// guest. An older device answers "unknown op".
    SecFindings { since: u32 },
    /// 现在查一次 on the computer that sums up: `{"ok":true,"report","status"}`. Another answers `{"ok":false,"error":
    /// "not_summarizer","summarizer":{device,name}}` (`summarizer` null when nobody does), one already running
    /// `{"ok":false,"error":"busy"}`. A paired key-trusted device only.
    SecScan,
    /// The security check's findings of the last `days` (7 by default, at most 90), the allow list and the status:
    /// `{"ok":true,"findings","allow","status"}`. A paired key-trusted device only.
    SecLs {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        days: Option<u32>,
    },
    /// A finding's button on the computer that sums up: `act` is `ok` (正常, for `days`, 90 by default), `quiet` (30 天别报),
    /// `mine` (是我加的) or `seen` (已看). `{"ok":true,"finding"}`. A paired key-trusted device only.
    SecAct {
        id: String,
        act: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        days: Option<u32>,
    },
}

impl Op {
    /// Whether it may go out at most once: done twice, an `open` makes two terminals, a `send` types twice and a `host_send`
    /// says its line twice; a second `host_act` restarts the Host again or runs another round; an app's `send` says the same
    /// thing twice, and its `clear` and `key` press keys twice.
    pub fn once(&self) -> bool {
        match self {
            Op::TermCmd { cmd, .. } => matches!(cmd.as_str(), "open" | "send" | "end" | "park" | "resume" | "host_send"),
            Op::AppCmd { verb, .. } => matches!(verb.as_str(), "send" | "clear" | "key"),
            Op::ResLink { .. } => true,
            Op::HostAct { .. } => true,
            // A second `start` opens a second terminal; a second `apply` is refused, but is recorded as a failure.
            Op::Diag { act, .. } => matches!(act.as_str(), "start" | "apply"),
            // A line said twice, or a second Esc; an onboarding started twice, three more asked twice, a pick made twice.
            Op::Chat { act, .. } => matches!(act.as_str(), "say" | "stop" | "unsay" | "onboard_start" | "onboard_again" | "onboard_pick"),
            _ => false,
        }
    }

    /// Whether it is one of step 2 of live documents: each is one question and one answer. `doc_watch` is not.
    pub fn is_doc(&self) -> bool {
        matches!(
            self,
            Op::DocNotes { .. }
                | Op::DocLog { .. }
                | Op::DocGet { .. }
                | Op::DocAsks { .. }
                | Op::DocList
                | Op::DocPut { .. }
                | Op::DocNote { .. }
                | Op::DocPick { .. }
                | Op::DocRestore { .. }
                | Op::DocSkip { .. }
                | Op::DocUp { .. }
                | Op::DocHold { .. }
                | Op::DocFind { .. }
                | Op::DocTake { .. }
                | Op::DocMoved { .. }
                | Op::DocBy { .. }
        )
    }
}

/// One paragraph as it is to be changed (live documents step 2, §7.1): `old` is what it says, without the marks of notes,
/// `new` what it is to say (empty: it goes). `heading` is the nearest one above, `before` and `after` what is around it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocEdit {
    #[serde(default)]
    pub heading: String,
    pub old: String,
    pub new: String,
    #[serde(default)]
    pub before: String,
    #[serde(default)]
    pub after: String,
}

/// A whole document sent in `doc_up` pieces under the id `up` (step 3 spec §5.2): how long it is, and its `rev`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocWhole {
    pub up: String,
    pub size: u64,
    pub rev: String,
}

/// The paragraph or section someone is changing on a phone, without the marks of notes, and the heading it is under.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocPart {
    #[serde(default)]
    pub heading: String,
    pub old: String,
}

/// Which document it is on any device (step 3 spec §11.2): its path `rel` in the vault `vault` (its `.notemd/vault-id`), or
/// in the Git repository whose `origin` is `git` (no user, no `.git`, small letters).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocHome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    pub rel: String,
}

/// Where a document was kept before a `doc_take`: the device, its name, the path there and the last version seen of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocFrom {
    pub device: String,
    pub name: String,
    pub path: String,
    pub rev: String,
    pub n: u64,
}

/// Where a document is kept since a `doc_moved`, and since when (Unix milliseconds).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocTo {
    pub device: String,
    pub name: String,
    pub path: String,
    pub at: u64,
}

/// The terminal a `term_cmd` comes from, as its own device knows it. Which device that is, the hello says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FarCaller {
    pub term: String,
    /// What it is called now.
    pub name: String,
    /// A terminal of the same device that is gone: the caller may take over what that one opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
}

/// What a `set_trust` is about besides the kind.
pub mod mark {
    /// A person said no to a proposal.
    pub const DECLINE: &str = "decline";
    /// A person took back an allow.
    pub const REGRET: &str = "regret";
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn risk_term_round_trips() {
        let op = Op::RiskTerm { term: "term:pty:k".into(), off: true, via: Some("app".into()) };
        let j = json!({"op":"risk_term","term":"term:pty:k","off":true,"via":"app"});
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
        // What the app's hub passes on has more fields; an old one has no `off` or `via`.
        let bare = json!({"op":"risk_term","term":"t","id":"123456789","req":3});
        assert_eq!(serde_json::from_value::<Op>(bare).unwrap(), Op::RiskTerm { term: "t".into(), off: false, via: None });
        assert_eq!(serde_json::to_value(Op::RiskTerm { term: "t".into(), off: false, via: None }).unwrap(), json!({"op":"risk_term","term":"t","off":false}));
        // Either way it does the same again: it may go out twice.
        assert!(!op.once());
    }

    #[test]
    fn diag_round_trips_and_goes_once_only_to_start_or_apply() {
        let apply = Op::Diag {
            act: "apply".into(),
            run: Some("20261213-101500".into()),
            plan: Some(2),
            sig: Some("0123456789abcdef".into()),
            tool: None,
            text: None,
            via: Some("app".into()),
        };
        let j = json!({"op":"diag","act":"apply","run":"20261213-101500","plan":2,"sig":"0123456789abcdef","via":"app"});
        assert_eq!(serde_json::to_value(&apply).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), apply);
        let bare = |act: &str| Op::Diag { act: act.into(), run: None, plan: None, sig: None, tool: None, text: None, via: None };
        assert_eq!(serde_json::to_value(bare("show")).unwrap(), json!({"op":"diag","act":"show"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"diag","act":"log"})).unwrap(), bare("log"));
        let set = json!({"op":"diag","act":"prompt_set","text":""});
        assert!(matches!(serde_json::from_value::<Op>(set).unwrap(), Op::Diag { text: Some(t), .. } if t.is_empty()));
        let start = json!({"op":"diag","act":"start","tool":"codex"});
        assert!(serde_json::from_value::<Op>(start).unwrap().once());
        assert!(apply.once());
        for act in ["show", "log", "prompt_get", "prompt_set"] {
            assert!(!bare(act).once(), "{act}");
        }
    }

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

    use serde_json::json;

    #[test]
    fn wire_format() {
        let v = serde_json::to_value(Op::Auth { password: None, name: None }).unwrap();
        assert_eq!(v, json!({"op":"auth"}));
        assert_eq!(serde_json::to_value(Op::ListApps).unwrap(), json!({"op":"list_apps"}));
        assert_eq!(serde_json::to_value(Op::ListInstalled).unwrap(), json!({"op":"list_installed"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"list_installed"})).unwrap(), Op::ListInstalled);
        assert_eq!(
            serde_json::to_value(Op::Peek { app: "com.x".into(), rules: String::new() }).unwrap(),
            json!({"op":"peek","app":"com.x"})
        );
        assert_eq!(
            serde_json::from_value::<Op>(json!({"op":"peek","app":"com.x","rules":"{}"})).unwrap(),
            Op::Peek { app: "com.x".into(), rules: "{}".into() }
        );
        assert_eq!(serde_json::to_value(Op::Ping).unwrap(), json!({"op":"ping"}));
        let op: Op = serde_json::from_value(json!({"op":"auth","password":"p"})).unwrap();
        assert_eq!(op, Op::Auth { password: Some("p".into()), name: None });
    }

    #[test]
    fn logs_op_wire() {
        use crate::logq::LogQuery;
        assert_eq!(serde_json::to_value(Op::Logs(LogQuery::default())).unwrap(), json!({"op":"logs"}));
        let q = LogQuery { limit: Some(5), problems: true, ..Default::default() };
        let v = json!({"op":"logs","limit":5,"problems":true});
        assert_eq!(serde_json::to_value(Op::Logs(q.clone())).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), Op::Logs(q));
    }

    #[test]
    fn mux_op() {
        assert_eq!(serde_json::to_value(Op::Mux).unwrap(), json!({"op":"mux"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"mux"})).unwrap(), Op::Mux);
    }

    #[test]
    fn share_requests() {
        assert_eq!(serde_json::to_value(Op::ListShares).unwrap(), json!({"op":"list_shares"}));
        assert_eq!(serde_json::to_value(Op::Forward { port: 8000 }).unwrap(), json!({"op":"forward","port":8000}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"forward","port":22})).unwrap(), Op::Forward { port: 22 });
        assert_eq!(serde_json::to_value(Op::KvmUdp { port: 80 }).unwrap(), json!({"op":"kvm_udp","port":80}));
        assert!(serde_json::from_value::<Op>(json!({"op":"forward","port":70000})).is_err());
        assert!(serde_json::from_value::<Op>(json!({"op":"forward"})).is_err());
        assert_eq!(serde_json::to_value(Op::Shares).unwrap(), json!({"op":"shares"}));
        assert_eq!(
            serde_json::from_value::<Op>(json!({"op":"share","ports":[8000],"note":"jupyter"})).unwrap(),
            Op::Share { ports: json!([8000]), note: Some("jupyter".into()), allow: Value::Null, proto: None, lease: None }
        );
        // A bad port still parses: sharing.rs answers "bad port", not peer.rs "unknown op".
        assert!(serde_json::from_value::<Op>(json!({"op":"share","ports":[70000]})).is_ok());
        assert!(serde_json::from_value::<Op>(json!({"op":"unshare","port":"x"})).is_ok());
        assert_eq!(
            serde_json::to_value(Op::Share { ports: json!([22]), note: None, allow: Value::Null, proto: None, lease: None }).unwrap(),
            json!({"op":"share","ports":[22]})
        );
    }

    /// A share request without a protocol is the one an older device knows: `proto` is not written.
    #[test]
    fn share_proto_is_written_only_when_given() {
        let none = Op::Share { ports: json!([22]), note: None, allow: json!([]), proto: None, lease: None };
        assert_eq!(serde_json::to_value(none).unwrap(), json!({"op":"share","ports":[22],"allow":[]}));
        let some = Op::Share { ports: json!([22]), note: None, allow: Value::Null, proto: Some("tcp".into()), lease: None };
        assert_eq!(serde_json::to_value(&some).unwrap(), json!({"op":"share","ports":[22],"proto":"tcp"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"share","ports":[22],"proto":"tcp"})).unwrap(), some);
    }

    #[test]
    fn share_lease_is_written_only_when_given() {
        let op = Op::Share {
            ports: json!([53428]),
            note: None,
            allow: Value::Null,
            proto: Some("http".into()),
            lease: Some(json!({"term":"term:pty:a"})),
        };
        let v = json!({"op":"share","ports":[53428],"proto":"http","lease":{"term":"term:pty:a"}});
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        let none = Op::Share { ports: json!([1]), note: None, allow: Value::Null, proto: None, lease: None };
        assert_eq!(serde_json::to_value(none).unwrap(), json!({"op":"share","ports":[1]}));
        assert!(serde_json::from_value::<Op>(json!({"op":"share","ports":[1],"lease":5})).is_ok());
        assert_eq!(
            serde_json::to_value(Op::Unshare { port: json!(8000), lease: false }).unwrap(),
            json!({"op":"unshare","port":8000})
        );
        assert_eq!(
            serde_json::to_value(Op::Unshare { port: json!(8000), lease: true }).unwrap(),
            json!({"op":"unshare","port":8000,"lease":true})
        );
    }

    #[test]
    fn state_sink_wire() {
        let op = Op::StateSink { id: "123456789".into(), port: 8102, on: true };
        let v = json!({"op":"state_sink","id":"123456789","port":8102,"on":true});
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
    }

    #[test]
    fn res_ops_round_trip() {
        let v = json!({"op":"res_get","term":"term:pty:a","path":"/tmp/a.md"});
        let get = Op::ResGet { term: "term:pty:a".into(), path: "/tmp/a.md".into(), offset: 0, ui: false };
        assert_eq!(serde_json::from_value::<Op>(v.clone()).unwrap(), get);
        assert_eq!(serde_json::to_value(&get).unwrap(), v);
        let get = Op::ResGet { term: "t".into(), path: "/p".into(), offset: 5, ui: true };
        assert_eq!(serde_json::to_value(&get).unwrap(), json!({"op":"res_get","term":"t","path":"/p","offset":5,"ui":true}));
        let v = json!({"op":"res_preview","term":"t","path":"/p","offset":5,"ui":true});
        let preview = Op::ResPreview { term: "t".into(), path: "/p".into(), offset: 5, ui: true };
        assert_eq!(serde_json::to_value(&preview).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), preview);
        let v = json!({"op":"res_preview","term":"t","path":"/p"});
        let bare = Op::ResPreview { term: "t".into(), path: "/p".into(), offset: 0, ui: false };
        assert_eq!(serde_json::to_value(&bare).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), bare);
        let list = json!({"op":"res_list","term":"t"});
        assert_eq!(serde_json::from_value::<Op>(list.clone()).unwrap(), Op::ResList { term: "t".into(), dirs: false });
        assert_eq!(serde_json::to_value(Op::ResList { term: "t".into(), dirs: false }).unwrap(), list);
        let dirs = json!({"op":"res_list","term":"t","dirs":true});
        assert_eq!(serde_json::from_value::<Op>(dirs.clone()).unwrap(), Op::ResList { term: "t".into(), dirs: true });
        assert_eq!(serde_json::to_value(Op::ResList { term: "t".into(), dirs: true }).unwrap(), dirs);
        let dir = json!({"op":"res_dir","term":"t","path":"/p"});
        assert_eq!(serde_json::from_value::<Op>(dir.clone()).unwrap(), Op::ResDir { term: "t".into(), path: "/p".into() });
        assert_eq!(serde_json::to_value(Op::ResDir { term: "t".into(), path: "/p".into() }).unwrap(), dir);
        let find = json!({"op":"res_find","term":"t","path":"docs/周报.md"});
        assert_eq!(serde_json::from_value::<Op>(find.clone()).unwrap(), Op::ResFind { term: "t".into(), path: "docs/周报.md".into() });
        assert_eq!(serde_json::to_value(Op::ResFind { term: "t".into(), path: "docs/周报.md".into() }).unwrap(), find);
        let open = json!({"op":"res_open","term":"t","path":"/p"});
        // (res_link has its own test below)
        assert_eq!(serde_json::from_value::<Op>(open.clone()).unwrap(), Op::ResOpen { term: "t".into(), path: "/p".into() });
        assert_eq!(serde_json::to_value(Op::ResOpen { term: "t".into(), path: "/p".into() }).unwrap(), open);
        let put = json!({"op":"res_put","term":"t","name":"a.png","size":9});
        let bare = Op::ResPut { term: "t".into(), name: "a.png".into(), size: 9, offset: 0, mtime: 0, again: false };
        assert_eq!(serde_json::from_value::<Op>(put.clone()).unwrap(), bare);
        assert_eq!(serde_json::to_value(&bare).unwrap(), put);
        let resumed = Op::ResPut { term: "t".into(), name: "a.png".into(), size: 9, offset: 4, mtime: 1700, again: true };
        let v = json!({"op":"res_put","term":"t","name":"a.png","size":9,"offset":4,"mtime":1700,"again":true});
        assert_eq!(serde_json::to_value(&resumed).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), resumed);
        assert!(serde_json::from_value::<Op>(json!({"op":"res_put","term":"t","name":"a.png"})).is_err()); // size is required
        // A field from a later version is ignored, as `again` is by a device from before it.
        let later = json!({"op":"res_put","term":"t","name":"a.png","size":9,"later":true});
        assert_eq!(serde_json::from_value::<Op>(later).unwrap(), bare);
    }

    #[test]
    fn set_term_apps_wire() {
        let op = Op::SetTermApps { apps: vec!["Ghostty".into(), "Terminal".into()] };
        let v = json!({"op":"set_term_apps","apps":["Ghostty","Terminal"]});
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        assert!(serde_json::from_value::<Op>(json!({"op":"set_term_apps"})).is_err());
    }

    #[test]
    fn set_service_wire() {
        let on: Op = serde_json::from_str(r#"{"op":"set_service","name":"state","on":true}"#).unwrap();
        assert_eq!(on, Op::SetService { name: "state".into(), on: Some(true) });
        let ask: Op = serde_json::from_str(r#"{"op":"set_service","name":"state"}"#).unwrap();
        assert_eq!(serde_json::to_value(&ask).unwrap(), json!({"op":"set_service","name":"state"}));
    }

    #[test]
    fn no_lock_shapes() {
        assert_eq!(serde_json::to_value(Op::NoLock { on: None }).unwrap(), json!({"op":"no_lock"}));
        assert_eq!(serde_json::to_value(Op::NoLock { on: Some(true) }).unwrap(), json!({"op":"no_lock","on":true}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"no_lock"})).unwrap(), Op::NoLock { on: None });
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"no_lock","on":false})).unwrap(), Op::NoLock { on: Some(false) });
    }

    #[test]
    fn auth_get_shape() {
        assert_eq!(serde_json::to_value(Op::AuthGet).unwrap(), json!({"op":"auth_get"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"auth_get"})).unwrap(), Op::AuthGet);
    }

    #[test]
    fn terminal_requests() {
        assert_eq!(serde_json::to_value(Op::ListTerms).unwrap(), json!({"op":"list_terms"}));
        assert_eq!(serde_json::to_value(Op::WatchTerms).unwrap(), json!({"op":"watch_terms"}));
        let op = Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: None };
        assert_eq!(serde_json::to_value(&op).unwrap(), json!({"op":"open_term","app":"Terminal"}));
        let op = Op::OpenTerm { shell: Some("zsh".into()), from: None, app: "iTerm".into(), label_from: None };
        assert_eq!(serde_json::to_value(&op).unwrap(), json!({"op":"open_term","shell":"zsh","app":"iTerm"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"open_term","shell":"zsh","app":"iTerm"})).unwrap(), op);
        // An old GUI's cwd, name and command are ignored.
        let old = json!({"op":"open_term","cwd":"/x","name":"n","command":"claude","app":"Terminal"});
        assert_eq!(serde_json::from_value::<Op>(old).unwrap(), Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: None });
        let rename = Op::RenameTerm { term: "term:pty:k".into(), name: "n".into() };
        assert_eq!(serde_json::to_value(&rename).unwrap(), json!({"op":"rename_term","term":"term:pty:k","name":"n"}));
        assert_eq!(serde_json::from_value::<Op>(serde_json::to_value(&rename).unwrap()).unwrap(), rename);
    }

    #[test]
    fn load_requests() {
        assert_eq!(serde_json::to_value(Op::Load { history: false, top: false }).unwrap(), json!({"op":"load"}));
        assert_eq!(serde_json::to_value(Op::Load { history: true, top: false }).unwrap(), json!({"op":"load","history":true}));
        assert_eq!(serde_json::to_value(Op::Load { history: false, top: true }).unwrap(), json!({"op":"load","top":true}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"load"})).unwrap(), Op::Load { history: false, top: false });
        assert_eq!(serde_json::to_value(Op::WatchLoad).unwrap(), json!({"op":"watch_load"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"watch_load"})).unwrap(), Op::WatchLoad);
        assert_eq!(serde_json::to_value(Op::Components).unwrap(), json!({"op":"components"}));
        assert_eq!(serde_json::to_value(Op::WatchComponents).unwrap(), json!({"op":"watch_components"}));
        assert_eq!(
            serde_json::to_value(Op::SetComponent { id: "load".into(), on: Some(false), config: None, rev: None }).unwrap(),
            json!({"op":"set_component","id":"load","on":false})
        );
        assert_eq!(
            serde_json::from_value::<Op>(json!({"op":"set_component","id":"ai_usage","config":{"a":1},"rev":3})).unwrap(),
            Op::SetComponent { id: "ai_usage".into(), on: None, config: Some(json!({"a":1})), rev: Some(3) }
        );
    }

    #[test]
    fn host_profile_roundtrip() {
        assert_eq!(serde_json::to_value(Op::HostProfile { avatar: None }).unwrap(), json!({"op":"host_profile"}));
        let op = Op::HostProfile { avatar: Some("0123456789abcdef".into()) };
        let j = json!({"op":"host_profile","avatar":"0123456789abcdef"});
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"host_profile"})).unwrap(), Op::HostProfile { avatar: None });
    }

    #[test]
    fn canvas_ops_round_trip() {
        let both = |op: Op, j: Value| {
            assert_eq!(serde_json::to_value(&op).unwrap(), j);
            assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
        };
        both(Op::CanvasList { project: "p".into() }, json!({"op":"canvas_list","project":"p"}));
        both(
            Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: None },
            json!({"op":"canvas_files","project":"p","file":"canvas/a.canvas"}),
        );
        both(
            Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: Some("ab".into()) },
            json!({"op":"canvas_files","project":"p","file":"canvas/a.canvas","digest":"ab"}),
        );
        both(
            Op::ProjectFile { project: "p".into(), path: "docs/a.md".into() },
            json!({"op":"project_file","project":"p","path":"docs/a.md"}),
        );
        both(
            Op::CanvasPlace { project: "p".into(), file: "canvas/a.canvas".into(), node: "c1".into(), x: 0, y: 0, width: 960, height: 300 },
            json!({"op":"canvas_place","project":"p","file":"canvas/a.canvas","node":"c1","x":0,"y":0,"width":960,"height":300}),
        );
    }

    #[test]
    fn host_get_roundtrip() {
        assert_eq!(serde_json::to_value(Op::HostGet).unwrap(), json!({"op":"host_get"}));
        let cron = Op::HostCron { act: "put".into(), job: None, rev: Some(String::new()), jobs: Some(json!([])), ui: None };
        assert_eq!(serde_json::to_value(&cron).unwrap(), json!({"op":"host_cron","act":"put","rev":"","jobs":[]}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"host_cron","act":"list"})).unwrap(), Op::HostCron { act: "list".into(), job: None, rev: None, jobs: None, ui: None });
        let approve = json!({"op":"host_cron","act":"approve","job":"b","rev":"s","ui":"desktop"});
        assert_eq!(serde_json::to_value(serde_json::from_value::<Op>(approve.clone()).unwrap()).unwrap(), approve);
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"host_get"})).unwrap(), Op::HostGet);
    }

    #[test]
    fn sec_roundtrip() {
        let cases = [
            (Op::SecFindings { since: 60 }, json!({"op":"sec_findings","since":60})),
            (Op::SecScan, json!({"op":"sec_scan"})),
            (Op::SecLs { days: None }, json!({"op":"sec_ls"})),
            (Op::SecLs { days: Some(30) }, json!({"op":"sec_ls","days":30})),
            (Op::SecAct { id: "a1b2c3d4e5f6".into(), act: "ok".into(), days: Some(90) }, json!({"op":"sec_act","id":"a1b2c3d4e5f6","act":"ok","days":90})),
            (Op::SecAct { id: "a1".into(), act: "seen".into(), days: None }, json!({"op":"sec_act","id":"a1","act":"seen"})),
        ];
        for (op, j) in cases {
            assert_eq!(serde_json::to_value(&op).unwrap(), j);
            assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
        }
        assert!(serde_json::from_value::<Op>(json!({"op":"sec_findings"})).is_err(), "since is needed");
        assert!(serde_json::from_value::<Op>(json!({"op":"sec_act","id":"a"})).is_err(), "act is needed");
        assert!(!Op::SecAct { id: "a".into(), act: "ok".into(), days: None }.once());
    }

    #[test]
    fn chat_roundtrip() {
        let say = Op::Chat { act: "say".into(), args: json!({"device": "d", "text": "hi", "queue": true}) };
        let j = json!({"op": "chat", "act": "say", "args": {"device": "d", "text": "hi", "queue": true}});
        assert_eq!(serde_json::to_value(&say).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), say);
        let ls = Op::Chat { act: "ls".into(), args: Value::Null };
        assert_eq!(serde_json::to_value(&ls).unwrap(), json!({"op": "chat", "act": "ls"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op": "chat", "act": "ls"})).unwrap(), ls);
        assert!(say.once() && Op::Chat { act: "stop".into(), args: Value::Null }.once());
        assert!(!ls.once() && !Op::Chat { act: "log".into(), args: Value::Null }.once());
        // rt-ios-onboard: what the phone's onboarding writes is asked once; what it reads may be asked again.
        for act in ["onboard_start", "onboard_again", "onboard_pick"] {
            assert!(Op::Chat { act: act.into(), args: Value::Null }.once(), "{act}");
        }
        assert!(!Op::Chat { act: "onboard_show".into(), args: Value::Null }.once());
    }

    #[test]
    fn host_act_roundtrip() {
        let apply = Op::HostAct { act: "apply".into(), parts: Some(vec!["patrol".into(), "call".into()]) };
        let j = json!({"op":"host_act","act":"apply","parts":["patrol","call"]});
        assert_eq!((serde_json::to_value(&apply).unwrap(), serde_json::from_value::<Op>(j.clone()).unwrap()), (j, apply.clone()));
        let restart = Op::HostAct { act: "restart".into(), parts: None };
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"host_act","act":"restart"})).unwrap(), restart);
        // Done twice, a restart ends the terminal it just opened; an apply runs a second round and an onboard waits
        // again: none is sent a second time after it may have arrived.
        let onboard = Op::HostAct { act: "onboard".into(), parts: None };
        assert!(restart.once() && apply.once() && onboard.once());
    }

    #[test]
    fn host_set_roundtrip() {
        let none = Op::HostSet { rev: None, set: None, call: None, avatar: None, install: None, soul: None, models: None, scope: None };
        assert_eq!(serde_json::to_value(&none).unwrap(), json!({"op":"host_set"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"host_set"})).unwrap(), none);
        let op = Op::HostSet {
            rev: Some("r1".into()),
            set: Some(json!({"every_minutes": 30})),
            call: Some("峻哥".into()),
            avatar: Some("aGk=".into()),
            install: Some("codex".into()),
            soul: None,
            models: None,
            scope: None,
        };
        let j = json!({"op":"host_set","rev":"r1","set":{"every_minutes":30},"call":"峻哥","avatar":"aGk=","install":"codex"});
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
        let soul = Op::HostSet { rev: None, set: None, call: None, avatar: None, install: None, soul: Some(json!({"rev": "s1", "levels": {"brevity": 4}})), models: None, scope: None };
        let j = json!({"op":"host_set","soul":{"rev":"s1","levels":{"brevity":4}}});
        assert_eq!(serde_json::to_value(&soul).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), soul);
        let models = Op::HostSet { rev: None, set: None, call: None, avatar: None, install: None, soul: None, models: Some(json!({"rev": "m1", "confirm": true})), scope: None };
        let j = json!({"op":"host_set","models":{"rev":"m1","confirm":true}});
        assert_eq!(serde_json::to_value(&models).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), models);
        let scope = Op::HostSet { rev: None, set: None, call: None, avatar: None, install: None, soul: None, models: None, scope: Some(json!({"rev": "c1", "text": "公司电脑"})) };
        let j = json!({"op":"host_set","scope":{"rev":"c1","text":"公司电脑"}});
        assert_eq!(serde_json::to_value(&scope).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), scope);
    }

    #[test]
    fn host_init_roundtrip() {
        let op = Op::HostInit {
            dir: "/h".into(),
            harness: "claude".into(),
            name: "Host".into(),
            since: "2026-12-10".into(),
            call: None,
            avatar: None,
            note: None,
        };
        let j = json!({"op":"host_init","dir":"/h","harness":"claude","name":"Host","since":"2026-12-10"});
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
        let full = Op::HostInit {
            dir: "/h".into(),
            harness: "claude".into(),
            name: "Host".into(),
            since: "2026-12-10".into(),
            call: Some("峻哥".into()),
            avatar: Some("aGk=".into()),
            note: Some(String::new()),
        };
        let j = json!({"op":"host_init","dir":"/h","harness":"claude","name":"Host","since":"2026-12-10","call":"峻哥","avatar":"aGk=","note":""});
        assert_eq!(serde_json::to_value(&full).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), full);
    }

    #[test]
    fn trust_ops_have_their_json_shape() {
        assert_eq!(serde_json::to_value(Op::Trust).unwrap(), json!({"op":"trust"}));
        assert_eq!(
            serde_json::to_value(Op::SetTrust { kind: "read-only".into(), open: true, text: None, mark: None, of: None }).unwrap(),
            json!({"op":"set_trust","kind":"read-only","open":true})
        );
    }

    #[test]
    fn set_approve_has_its_json_shape() {
        let op = Op::SetApprove { id: "p:/w/a:cargo test".into() };
        let j = json!({"op":"set_approve","id":"p:/w/a:cargo test"});
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
    }

    #[test]
    fn set_trust_with_mark() {
        let op = Op::SetTrust { kind: "touch".into(), open: false, text: None, mark: Some(mark::REGRET.into()), of: Some(7) };
        let j = json!({"op":"set_trust","kind":"touch","open":false,"mark":"regret","of":7});
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert_eq!(serde_json::from_value::<Op>(j).unwrap(), op);
    }

    #[test]
    fn doc_watch_round_trips() {
        for j in [
            json!({"op":"doc_watch","term":"pty:k","path":"/a.md"}),
            json!({"op":"doc_watch","term":"pty:k","path":"/a.md","have":"9f2c"}),
        ] {
            let op = serde_json::from_value::<Op>(j.clone()).unwrap();
            assert_eq!(serde_json::to_value(&op).unwrap(), j);
        }
    }

    /// Live documents, step 2 (spec §7.1, §7.4, §8, §9.3, §13.1). Without `v` a `doc_watch` is, byte for byte, the one of
    /// step 1.
    #[test]
    fn doc_requests_round_trip() {
        let edit = json!({"heading":"2. 上线步骤","old":"先换缓存。","new":"先换缓存，观察一天。","before":"…","after":"…"});
        let act = json!({"do":"add","kind":"question","quote":"先换缓存","heading":"2","before":"","after":"","text":"能不能再拆小"});
        let all = [
            json!({"op":"doc_notes","term":"pty:k","path":"/a.md"}),
            json!({"op":"doc_log","term":"pty:k","path":"/a.md"}),
            json!({"op":"doc_get","term":"pty:k","path":"/a.md","rev":""}),
            json!({"op":"doc_asks","term":"pty:k","path":"/a.md"}),
            json!({"op":"doc_list"}),
            json!({"op":"doc_put","term":"pty:k","path":"/a.md","mid":"m-1","base":"9f2c","edit":edit}),
            json!({"op":"doc_put","term":"pty:k","path":"/a.md","mid":"m-2","base":"9f2c","edit":edit,"redo":"m-1"}),
            json!({"op":"doc_note","term":"pty:k","path":"/a.md","mid":"m-3","act":act}),
            json!({"op":"doc_pick","term":"pty:k","path":"/a.md","mid":"m-4","id":"c_1","take":"both"}),
            json!({"op":"doc_restore","term":"pty:k","path":"/a.md","mid":"m-5","rev":"9f2c"}),
            json!({"op":"doc_skip","term":"pty:k","path":"/a.md","mid":"m-6","of":"m-1"}),
        ];
        for j in all {
            let op = serde_json::from_value::<Op>(j.clone()).unwrap_or_else(|e| panic!("{j}: {e}"));
            assert_eq!(serde_json::to_value(&op).unwrap(), j);
            assert!(op.is_doc(), "{j}");
            assert!(!op.once(), "a second one with the same mid does nothing: {j}");
        }
        let watch = |v| Op::DocWatch { term: "pty:k".into(), path: "/a.md".into(), have: String::new(), v };
        assert_eq!(serde_json::to_string(&watch(0)).unwrap(), r#"{"op":"doc_watch","term":"pty:k","path":"/a.md"}"#);
        assert_eq!(serde_json::to_value(watch(2)).unwrap(), json!({"op":"doc_watch","term":"pty:k","path":"/a.md","v":2}));
        assert!(!watch(2).is_doc() && !Op::Ping.is_doc());
    }

    /// Step 3 (spec §12.1): a `doc_put` of step 2 is read as it was, and written again to the byte.
    #[test]
    fn a_doc_put_of_step_2_is_as_it_was() {
        let line = r#"{"op":"doc_put","term":"pty:k","path":"/a.md","mid":"m-2","base":"9f2c","edit":{"heading":"2. 上线步骤","old":"先换缓存。","new":"先换缓存，观察一天。","before":"…","after":"…"},"redo":"m-1"}"#;
        let op: Op = serde_json::from_str(line).unwrap();
        let edit = DocEdit { heading: "2. 上线步骤".into(), old: "先换缓存。".into(), new: "先换缓存，观察一天。".into(), before: "…".into(), after: "…".into() };
        let want = Op::DocPut {
            term: "pty:k".into(),
            path: "/a.md".into(),
            mid: "m-2".into(),
            base: "9f2c".into(),
            edit: Some(edit),
            whole: None,
            exact: false,
            redo: Some("m-1".into()),
        };
        assert_eq!(op, want);
        assert_eq!(serde_json::to_string(&op).unwrap(), line);
        let line = r#"{"op":"doc_put","term":"","path":"/a.md","mid":"m","base":"","edit":{"heading":"","old":"a","new":"b","before":"","after":""}}"#;
        assert_eq!(serde_json::to_string(&serde_json::from_str::<Op>(line).unwrap()).unwrap(), line);
    }

    /// The requests of step 3 (spec §12.1, §12.2).
    #[test]
    fn doc_requests_of_step_3_round_trip() {
        let all = [
            json!({"op":"doc_up","term":"","path":"/a.md","up":"u_3f","at":49152,"text":"……"}),
            json!({"op":"doc_put","term":"","path":"/a.md","mid":"cli-1","base":"9f2c","whole":{"up":"u_3f","size":62301,"rev":"c07b"}}),
            json!({"op":"doc_put","term":"","path":"/a.md","mid":"cli-2","base":"9f2c","whole":{"up":"u_3f","size":1,"rev":"c0"},"exact":true}),
            json!({"op":"doc_hold","term":"pty:k","path":"/a.md","part":{"heading":"2. 上线步骤","old":"先换缓存。"}}),
            json!({"op":"doc_hold","term":"pty:k","path":"/a.md","part":{"heading":"","old":"x"},"off":true}),
            json!({"op":"doc_find","home":{"vault":"v-1","rel":"project/rapp/a.md"}}),
            json!({"op":"doc_find","home":{"git":"github.com/x/y","rel":"docs/a.md"}}),
            json!({"op":"doc_take","term":"","path":"/b/a.md","from":{"device":"d1","name":"Mac mini","path":"/a/a.md","rev":"9f","n":42}}),
            json!({"op":"doc_moved","term":"","path":"/a/a.md","to":{"device":"d2","name":"MacBook Air","path":"/b/a.md","at":1766000000000u64}}),
            json!({"op":"doc_moved","term":"","path":"/a/a.md","to":null}),
        ];
        for j in all {
            let op = serde_json::from_value::<Op>(j.clone()).unwrap_or_else(|e| panic!("{j}: {e}"));
            assert_eq!(serde_json::to_value(&op).unwrap(), j);
            assert!(op.is_doc(), "{j}");
            assert!(!op.once(), "{j}");
        }
        // Neither an edit nor the whole: read, and refused by the device.
        let bare = serde_json::from_value::<Op>(json!({"op":"doc_put","term":"","path":"/a.md","mid":"m","base":""})).unwrap();
        assert!(matches!(bare, Op::DocPut { edit: None, whole: None, exact: false, .. }));
        let watch = Op::DocWatch { term: "pty:k".into(), path: "/a.md".into(), have: String::new(), v: 3 };
        assert_eq!(serde_json::to_value(&watch).unwrap(), json!({"op":"doc_watch","term":"pty:k","path":"/a.md","v":3}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"doc_watch","term":"pty:k","path":"/a.md","v":3})).unwrap(), watch);
    }

    /// A command on another computer (step 3 spec §5.4): who it is, and what it asks.
    #[test]
    fn a_doc_request_as_a_command_of_another_computer() {
        let j = json!({"op":"doc_by","by":"claude","term":"rapp-3","ask":{"op":"doc_put","term":"","path":"/a.md","mid":"cli-1","base":"9f","whole":{"up":"u_1","size":3,"rev":"c0"}}});
        let op = serde_json::from_value::<Op>(j.clone()).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(&op, Op::DocBy { by, ask, .. } if by == "claude" && matches!(**ask, Op::DocPut { .. })));
        assert_eq!(serde_json::to_value(&op).unwrap(), j);
        assert!(op.is_doc() && !op.once());
        let bare = json!({"op":"doc_by","by":"x","ask":{"op":"doc_list"}});
        assert_eq!(serde_json::to_value(serde_json::from_value::<Op>(bare.clone()).unwrap()).unwrap(), bare);
    }

    #[test]
    fn label_ops_have_their_json_shape() {
        assert_eq!(serde_json::to_value(Op::WatchLabels).unwrap(), json!({"op":"watch_labels"}));
        let off = Op::PushReg { on: false, ticket: None, key: None, quiet: None, tz: None, muted: vec![] };
        assert_eq!(serde_json::to_value(&off).unwrap(), json!({"op":"push_reg","on":false}));
        let on: Op = serde_json::from_value(json!({"op":"push_reg","on":true,"ticket":"t","key":"k","quiet":[1380,480],"tz":480,"muted":["a"]})).unwrap();
        assert!(matches!(on, Op::PushReg { on: true, quiet: Some((1380, 480)), tz: Some(480), .. }));
        let set = Op::SetLabel { app: "term:pty:k".into(), title: "后端".into(), note: "n".into() };
        assert_eq!(serde_json::to_value(&set).unwrap(), json!({"op":"set_label","app":"term:pty:k","title":"后端","note":"n"}));
        assert_eq!(serde_json::from_value::<Op>(serde_json::to_value(&set).unwrap()).unwrap(), set);
        let reset = Op::ResetLabel { app: "com.apple.Safari".into() };
        assert_eq!(serde_json::to_value(&reset).unwrap(), json!({"op":"reset_label","app":"com.apple.Safari"}));
        let op = Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: Some("term:pty:old".into()) };
        assert_eq!(serde_json::to_value(&op).unwrap(), json!({"op":"open_term","app":"Terminal","label_from":"term:pty:old"}));
        assert_eq!(serde_json::from_value::<Op>(serde_json::to_value(&op).unwrap()).unwrap(), op);
    }

    #[test]
    fn end_term_roundtrip() {
        let op = Op::EndTerm { term: "term:pty:k".into() };
        assert_eq!(serde_json::to_value(&op).unwrap(), json!({"op":"end_term","term":"term:pty:k"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"end_term","term":"term:pty:k"})).unwrap(), op);
    }

    #[test]
    fn reply_term_roundtrip() {
        let v = json!({"op":"reply_term","term":"term:pty:k","seq":3,"text":"y","enter":true,"keys":["Enter"]});
        let op = Op::ReplyTerm { term: "term:pty:k".into(), seq: Some(3), text: Some("y".into()), enter: true, keys: vec!["Enter".into()] };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        // The fewest fields: what is none, false or empty is not written.
        let v = json!({"op":"reply_term","term":"term:pty:k","keys":["Enter"]});
        let op = Op::ReplyTerm { term: "term:pty:k".into(), seq: None, text: None, enter: false, keys: vec!["Enter".into()] };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        let v = json!({"op":"reply_term","term":"term:pty:k"});
        let op = Op::ReplyTerm { term: "term:pty:k".into(), seq: None, text: None, enter: false, keys: vec![] };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
    }

    #[test]
    fn term_cmd_wire() {
        for cmd in ["ls", "find", "open", "send", "read", "end", "park", "resume", "host_send"] {
            let v = json!({"op":"term_cmd","cmd":cmd,"args":{"name":"w"}});
            let op = Op::TermCmd { cmd: cmd.into(), caller: None, args: json!({"name":"w"}) };
            assert_eq!(serde_json::to_value(&op).unwrap(), v);
            assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
            assert_eq!(op.once(), matches!(cmd, "open" | "send" | "end" | "park" | "resume" | "host_send"), "{cmd}");
        }
        let v = json!({"op":"term_cmd","cmd":"end","caller":{"term":"term:pty:a","name":"boss"},"args":{"term":"term:pty:k"}});
        let caller = FarCaller { term: "term:pty:a".into(), name: "boss".into(), gone: None };
        let op = Op::TermCmd { cmd: "end".into(), caller: Some(caller.clone()), args: json!({"term":"term:pty:k"}) };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        let v = json!({"op":"term_cmd","cmd":"end","caller":{"term":"term:pty:a","name":"boss","gone":"term:pty:z"},"args":{}});
        let op = Op::TermCmd { cmd: "end".into(), caller: Some(FarCaller { gone: Some("term:pty:z".into()), ..caller }), args: json!({}) };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        // What else changes something goes as it did.
        assert!(!Op::ResPut { term: "t".into(), name: "a".into(), size: 1, offset: 0, mtime: 0, again: false }.once());
    }

    #[test]
    fn app_cmd_wire() {
        for verb in ["ls", "send", "wait", "read", "clear", "key", "peek"] {
            let v = json!({"op":"app_cmd","verb":verb,"args":{"app":"claude","text":"hi","chat":"c"}});
            let op = Op::AppCmd { verb: verb.into(), args: json!({"app":"claude","text":"hi","chat":"c"}) };
            assert_eq!(serde_json::to_value(&op).unwrap(), v);
            assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
            // A `send`, a `clear` and a `key` change the app: done twice, a send says the same thing twice and a key
            // presses twice.
            assert_eq!(op.once(), matches!(verb, "send" | "clear" | "key"), "{verb}");
        }
        let v = json!({"op":"app_cmd","verb":"ls","args":{}});
        let op = Op::AppCmd { verb: "ls".into(), args: json!({}) };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
    }

    #[test]
    fn restore_and_forget_terms_roundtrip() {
        let v = json!({"op":"restore_terms","keys":["k"],"app":"Terminal"});
        let op = Op::RestoreTerms { keys: vec!["k".into()], app: Some("Terminal".into()) };
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        let bare = serde_json::from_value::<Op>(json!({"op":"restore_terms"})).unwrap();
        assert_eq!(bare, Op::RestoreTerms { keys: vec![], app: None });
        assert_eq!(serde_json::to_value(&bare).unwrap(), json!({"op":"restore_terms","keys":[]}));
        let f = json!({"op":"forget_terms","keys":["a","b"]});
        let op = Op::ForgetTerms { keys: vec!["a".into(), "b".into()] };
        assert_eq!(serde_json::to_value(&op).unwrap(), f);
        assert_eq!(serde_json::from_value::<Op>(f).unwrap(), op);
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"forget_terms"})).unwrap(), Op::ForgetTerms { keys: vec![] });
        // `saved` is local to serve and no Op.
        assert!(serde_json::from_value::<Op>(json!({"op":"saved"})).is_err());
    }

    #[test]
    fn clean_terms_roundtrip() {
        for (v, op) in [
            (json!({"op":"clean_terms","dry":true}), Op::CleanTerms { dry: true, terms: vec![], keys: vec![] }),
            (json!({"op":"clean_terms","terms":["term:pty:a"],"keys":["b"]}), Op::CleanTerms { dry: false, terms: vec!["term:pty:a".into()], keys: vec!["b".into()] }),
            (json!({"op":"clean_undo","keys":["b"]}), Op::CleanUndo { keys: vec!["b".into()], app: None }),
        ] {
            assert_eq!(serde_json::to_value(&op).unwrap(), v);
            assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        }
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"clean_terms"})).unwrap(), Op::CleanTerms { dry: false, terms: vec![], keys: vec![] });
    }

    #[test]
    fn the_inventory_ops_round_trip() {
        for op in [
            Op::ParkTerm { term: "t".into(), force: true },
            Op::ResumeTerm { term: "1796734500T00".into(), app: Some("Terminal".into()) },
            Op::EndedTerms { parked: true, from: 3 },
            Op::TermRecord { term: "t".into(), from: 5, tail: None },
            Op::TermRecord { term: "t".into(), from: 0, tail: Some(9) },
        ] {
            let v = serde_json::to_value(&op).unwrap();
            assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        }
        let park = serde_json::from_value::<Op>(json!({"op":"park_term","term":"t"})).unwrap();
        assert_eq!(park, Op::ParkTerm { term: "t".into(), force: false });
        assert_eq!(serde_json::to_value(&park).unwrap(), json!({"op":"park_term","term":"t"}));
        let resume = serde_json::from_value::<Op>(json!({"op":"resume_term","term":"t"})).unwrap();
        assert_eq!(serde_json::to_value(&resume).unwrap(), json!({"op":"resume_term","term":"t"}));
        let ended = serde_json::from_value::<Op>(json!({"op":"ended_terms"})).unwrap();
        assert_eq!(ended, Op::EndedTerms { parked: false, from: 0 });
        assert_eq!(serde_json::to_value(&ended).unwrap(), json!({"op":"ended_terms"}));
        let record = serde_json::from_value::<Op>(json!({"op":"term_record","term":"t"})).unwrap();
        assert_eq!(record, Op::TermRecord { term: "t".into(), from: 0, tail: None });
        assert_eq!(serde_json::to_value(&record).unwrap(), json!({"op":"term_record","term":"t"}));
    }

    #[test]
    fn open_term_from_is_optional() {
        let old = json!({"op":"open_term","app":"Terminal"});
        assert_eq!(serde_json::from_value::<Op>(old).unwrap(), Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: None });
        let op = Op::OpenTerm { shell: None, from: Some("term:pty:k".into()), app: "Terminal".into(), label_from: None };
        assert_eq!(serde_json::to_value(&op).unwrap(), json!({"op":"open_term","from":"term:pty:k","app":"Terminal"}));
        assert_eq!(serde_json::from_value::<Op>(serde_json::to_value(&op).unwrap()).unwrap(), op);
    }

    #[test]
    fn the_tmux_and_target_ops_are_gone() {
        for op in [
            json!({"op":"new_term","command":["claude"],"cols":120,"rows":40}),
            json!({"op":"add_term_target","name":"gpu1","target":"me@gpu1"}),
            json!({"op":"remove_term_target","name":"gpu1"}),
        ] {
            assert!(serde_json::from_value::<Op>(op.clone()).is_err(), "{op}");
        }
    }

    #[test]
    fn old_token_field_is_ignored() {
        let op: Op = serde_json::from_value(json!({"op":"auth","token":"t"})).unwrap();
        assert_eq!(op, Op::Auth { password: None, name: None });
    }

    #[test]
    fn name_and_side_are_optional_on_the_wire() {
        // Old peers omit them; new peers only send them when set.
        let op: Op = serde_json::from_value(json!({"op":"open","app":"Calculator"})).unwrap();
        assert_eq!(op, Op::Open { app: "Calculator".into(), side: false, follow: false });
        let v = serde_json::to_value(Op::Open { app: "Calculator".into(), side: false, follow: false }).unwrap();
        assert_eq!(v, json!({"op":"open","app":"Calculator"}));
        let v = serde_json::to_value(Op::Open { app: "Calculator".into(), side: true, follow: false }).unwrap();
        assert_eq!(v, json!({"op":"open","app":"Calculator","side":true}));
        let auth = Op::Auth { password: Some("p".into()), name: Some("mbp".into()) };
        assert_eq!(serde_json::to_value(auth).unwrap(), json!({"op":"auth","password":"p","name":"mbp"}));
    }

    /// `follow`: opt-in, so an older client (which never sends it) keeps the owner's own desktop; a new one writes it
    /// only when set. An `own` from a client of the opt-out draft is ignored.
    #[test]
    fn open_follow_roundtrip() {
        let op = Op::Open { app: "desktop:".into(), side: false, follow: true };
        let v = json!({"op":"open","app":"desktop:","follow":true});
        assert_eq!(serde_json::to_value(&op).unwrap(), v);
        assert_eq!(serde_json::from_value::<Op>(v).unwrap(), op);
        let old: Op = serde_json::from_value(json!({"op":"open","app":"desktop:"})).unwrap();
        assert_eq!(old, Op::Open { app: "desktop:".into(), side: false, follow: false });
        let v = serde_json::to_value(Op::Open { app: "desktop:".into(), side: false, follow: false }).unwrap();
        assert_eq!(v, json!({"op":"open","app":"desktop:"}));
        let draft: Op = serde_json::from_value(json!({"op":"open","app":"desktop:","own":true})).unwrap();
        assert_eq!(draft, Op::Open { app: "desktop:".into(), side: false, follow: false });
    }

    #[test]
    fn watch_screen_and_hand_over_names() {
        assert_eq!(serde_json::to_value(Op::WatchScreen).unwrap(), json!({"op":"watch_screen"}));
        assert_eq!(serde_json::to_value(Op::HandOver).unwrap(), json!({"op":"hand_over"}));
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"watch_screen"})).unwrap(), Op::WatchScreen);
        assert_eq!(serde_json::from_value::<Op>(json!({"op":"hand_over"})).unwrap(), Op::HandOver);
    }
}
