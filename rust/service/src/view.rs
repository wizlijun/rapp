//! `rapp view <target>` (rapp-view spec): a program on this computer has rApp's window show a file of this computer in its
//! reader or viewer, or a web address. The service checks the target (§4) and hands it to the windows that asked for views
//! when they subscribed (`{"cmd":"subscribe","views":true}` with the owner's token, so only rApp's own window); the first
//! answer is the reply (§3).

use crate::res::check::{denied, lexical, nearest, under};
use crate::state::State;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, oneshot};

/// How long a window has to answer once it has the target.
pub const ANSWER_WAIT: Duration = Duration::from_secs(15);
/// The longest a `view` waits for a window to be there (`wait_gui_ms`): rApp was just opened.
pub const MAX_WINDOW_WAIT: Duration = Duration::from_secs(60);
/// How often it looks meanwhile.
const WINDOW_POLL: Duration = Duration::from_millis(200);
/// The longest web address taken.
const MAX_URL: usize = 8192;

/// The windows that take views, and the views handed to them that wait for an answer.
pub struct Views {
    tx: broadcast::Sender<Value>,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
}

impl Default for Views {
    fn default() -> Self {
        Views { tx: broadcast::channel(16).0, next: AtomicU64::new(1), waiting: Mutex::default() }
    }
}

/// Forgets a view that waits, however its wait ends.
struct Forget<'a>(&'a Views, u64);

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        self.0.waiting.lock().unwrap().remove(&self.1);
    }
}

impl Views {
    /// For a window's subscription: every view handed out from now on.
    pub fn listen(&self) -> broadcast::Receiver<Value> {
        self.tx.subscribe()
    }

    /// How many windows take views now.
    pub fn windows(&self) -> usize {
        self.tx.receiver_count()
    }

    /// Whether a window takes views within `wait`; looked at every [`WINDOW_POLL`].
    pub async fn window_within(&self, wait: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            if self.windows() > 0 {
                return true;
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return false;
            }
            tokio::time::sleep(WINDOW_POLL.min(deadline - now)).await;
        }
    }

    /// Hands `ask` to the windows with an `id` of its own: the first answer, or None when none came within `wait` (or no
    /// window took it).
    pub async fn hand(&self, mut ask: Value, wait: Duration) -> Option<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        ask["id"] = json!(id);
        let (tell, answer) = oneshot::channel();
        self.waiting.lock().unwrap().insert(id, tell);
        let _forget = Forget(self, id);
        self.tx.send(ask).ok()?;
        tokio::time::timeout(wait, answer).await.ok()?.ok()
    }

    /// A window's answer to view `id`: false when nobody waits for it (any more).
    pub fn answer(&self, id: u64, v: Value) -> bool {
        let tell = self.waiting.lock().unwrap().remove(&id);
        tell.is_some_and(|t| t.send(v).is_ok())
    }
}

/// What may be shown.
#[derive(Debug, PartialEq)]
pub enum Target {
    /// An http or https address, as it was written.
    Url(String),
    /// A file of this computer, links followed.
    File(PathBuf),
}

/// Why a target is not shown: each is a `code` of the reply (§5).
#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// Not a target at all; the words say what was wrong.
    Usage(&'static str),
    NotFound,
    /// `why`: `scheme`, `folder`, `not_file` or `runnable`.
    Unsupported(&'static str),
    /// In a place nobody may read from (rApp's `local/`, `.ssh`, …: `res::check::denied`).
    Denied,
}

impl Refusal {
    /// The reply: `code`, Chinese words in `error`, and `why` for `unsupported`.
    pub fn reply(&self) -> Value {
        match self {
            Refusal::Usage(words) => json!({"ok": false, "code": "usage", "error": words}),
            Refusal::NotFound => json!({"ok": false, "code": "not_found", "error": "没有这个文件"}),
            Refusal::Unsupported(why) => {
                let words = match *why {
                    "scheme" => "只能打开 http、https 网址和本机的文件",
                    "folder" => "这是文件夹：只能打开文件",
                    "runnable" => "这个文件能运行程序，不打开它",
                    _ => "这不是普通文件",
                };
                json!({"ok": false, "code": "unsupported", "why": why, "error": words})
            }
            Refusal::Denied => json!({"ok": false, "code": "denied", "error": "这个位置的文件不给打开（rApp 的数据目录、.ssh 这类地方）"}),
        }
    }
}

/// The scheme `s` begins with (`http` of `http://…`), in small letters; none for a path (`C:\\…` on Windows included).
fn scheme_of(s: &str) -> Option<String> {
    let (head, _) = s.split_once(':')?;
    let mut chars = head.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return None;
    }
    // A drive letter: `C:\\x`, `C:/x`.
    if head.len() == 1 && s[2..].starts_with(['\\', '/']) {
        return None;
    }
    Some(head.to_ascii_lowercase())
}

/// `%xx` turned back into bytes; None when one is cut, not hex, or what comes out is not UTF-8 or holds a NUL.
fn unpercent(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok().filter(|t| !t.contains('\0'))
}

/// The path of a `file:` address: `file:///p` or `file://localhost/p`, without its query or fragment. On Windows
/// `file:///C:/x` is `C:/x`.
pub(crate) fn file_url_path(s: &str) -> Result<String, Refusal> {
    const BAD: Refusal = Refusal::Usage("file:// 网址写得不对：要写 file:///绝对路径");
    let rest = s.get(5..).and_then(|r| r.strip_prefix("//")).ok_or(BAD)?;
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => return Err(BAD),
    };
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return Err(Refusal::Usage("file:// 网址只能是本机的文件"));
    }
    let path = unpercent(path).ok_or(BAD)?;
    let b = path.as_bytes();
    // `/C:/x`: a drive.
    if cfg!(windows) && b.len() >= 3 && b[1].is_ascii_alphabetic() && b[2] == b':' {
        return Ok(path[1..].to_string());
    }
    Ok(path)
}

/// Whether `url` is an http(s) address that can be handed on as it is: something after `//`, no blanks or control
/// characters, not too long.
fn plain_url(url: &str) -> bool {
    let after = url.split_once("://").map(|(_, r)| r).unwrap_or("");
    url.len() <= MAX_URL && !after.is_empty() && !after.starts_with('/') && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Whether `p` (resolved) is in a place nobody may read from: `res::check::denied`'s, and the service's own `local`
/// directory under whatever name it has.
fn shut(p: &Path, home: &Path, data: &Path, local: &Path) -> bool {
    denied(p, home, data) || under(p, local) || std::fs::canonicalize(local).is_ok_and(|l| under(p, &l))
}

/// The target `asked`, checked (§4): an http(s) address, or a file of this computer that may be read, by its real path.
/// `home` is this user's, `data` the data root above `local/`, `local` the service's own directory. Blocks (it looks at
/// the file system).
pub fn check(asked: &str, home: &Path, data: &Path, local: &Path) -> Result<Target, Refusal> {
    if asked.is_empty() {
        return Err(Refusal::Usage("要写文件路径或网址"));
    }
    let path = match scheme_of(asked).as_deref() {
        Some("http" | "https") => {
            return if plain_url(asked) { Ok(Target::Url(asked.to_string())) } else { Err(Refusal::Usage("网址写得不对")) };
        }
        Some("file") => file_url_path(asked)?,
        Some(_) => return Err(Refusal::Unsupported("scheme")),
        None if asked.contains('\0') => return Err(Refusal::Usage("路径里不能有 NUL")),
        None => asked.to_string(),
    };
    let path = match path.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with(['/', '\\']) => home.join(&rest[1..]),
        Some(_) => return Err(Refusal::Usage("~ 后面只能跟 /：写 ~/路径")),
        None => PathBuf::from(path),
    };
    if !path.is_absolute() {
        return Err(Refusal::Usage("要写绝对路径、~/ 开头的路径、file:// 或 http(s):// 网址"));
    }
    let canon = match std::fs::canonicalize(&path) {
        Ok(c) => c,
        // Where a denied place's file would be is not told either.
        Err(_) if shut(&nearest(&lexical(&path)), home, data, local) => return Err(Refusal::Denied),
        Err(_) => return Err(Refusal::NotFound),
    };
    if shut(&canon, home, data, local) {
        return Err(Refusal::Denied);
    }
    let meta = std::fs::metadata(&canon).map_err(|_| Refusal::NotFound)?;
    if meta.is_dir() {
        return Err(Refusal::Unsupported("folder"));
    }
    // The window gets the path as text.
    if !meta.is_file() || canon.to_str().is_none() {
        return Err(Refusal::Unsupported("not_file"));
    }
    if crate::res::there::runnable(&canon) {
        return Err(Refusal::Unsupported("runnable"));
    }
    Ok(Target::File(canon))
}

/// The data root above `local/`: the one the service says, else the parent of its own `local/`.
fn data_root(state: &State) -> PathBuf {
    match state.own_name.data_root() {
        Some(d) => d.to_path_buf(),
        None => state.home.parent().unwrap_or(&state.home).to_path_buf(),
    }
}

/// A failure the window or the wait gives: its `code` and the Chinese words.
fn failed(code: &str, words: &str) -> Value {
    json!({"ok": false, "code": code, "error": words})
}

/// The scheme of a file a terminal session handed over (`rapp_net::res_addr`).
const ADDR: &str = "rapp://";

/// Why a file of an address was not got (`res_get`'s `error`), as a failure of the view: `not_found` when it is not on
/// that session's list or not there any more, `denied`, `offline` when its device could not be asked, else `failed`.
pub fn not_got(error: &str) -> Value {
    match error {
        "not handed over" | "gone" | "no session" | "bad address" | "bad name" => failed("not_found", "Host 交出的文件里没有它，或者它已经不在了"),
        "denied" => Refusal::Denied.reply(),
        e if e == "offline" || e == "unsure" || e == "no key" || rapp_conn::res::fetch::ANSWERS.contains(&e) => failed("offline", "那台设备现在连不上，取不到这个文件"),
        _ => failed("failed", "没能取到这个文件"),
    }
}

/// IPC `view` `{"target", "wait_gui_ms"?, "from"?}` (§3); with `from` (a device, the owner's token only) the target is what
/// that device's Host said ([`said_by`], rt-doc-open): checks the target, waits up to `wait_gui_ms` (at most
/// [`MAX_WINDOW_WAIT`]) for a window when there is none, hands it over and gives the window's answer:
/// `{"ok":true,"kind":"file","path"|"kind":"url","url","shown","locked"?}`, or `{"ok":false,"code","error","why"?}`.
/// A `rapp://` address (rt-docs) is a file a session handed over, of this device or another one: got as the file list gets
/// it, for a person, and shown from here (`path`, with the `addr`); that, or a file of this device that a session
/// handed over shown by its path, is the owner opening it ([`crate::res::local::opened_here`]). `asker`: the program that
/// asked, for as long as it is there (a file on its way is given up when it goes).
pub async fn ipc(state: &Arc<State>, cmd: &Value, asker: crate::ipc::Asker) -> Value {
    let Some(asked) = cmd["target"].as_str().map(str::to_string) else { return Refusal::Usage("要写文件路径或网址").reply() };
    let wait = Duration::from_millis(cmd["wait_gui_ms"].as_u64().unwrap_or(0)).min(MAX_WINDOW_WAIT);
    if asked.starts_with(ADDR) {
        return by_address(state, &asked, wait, asker).await;
    }
    // What a Host said, on its own device (rt-doc-open): a web address is one anywhere.
    if let (Some(from), false) = (cmd["from"].as_str(), matches!(scheme_of(&asked).as_deref(), Some("http" | "https"))) {
        return said_by(state, from, &asked, wait, asker).await;
    }
    let Ok(home) = crate::res::local::user_home() else { return failed("failed", "找不到这个用户的家目录") };
    let (data, local) = (data_root(state), state.home.clone());
    let checked = tokio::task::spawn_blocking(move || check(&asked, &home, &data, &local)).await;
    let target = match checked {
        Ok(Ok(t)) => t,
        Ok(Err(r)) => {
            let code = r.reply()["code"].clone();
            state.log.event(Lvl::Info, "view_refused", json!({"code": code}));
            return r.reply();
        }
        Err(_) => return failed("failed", "检查文件时出错"),
    };
    if !state.views.window_within(wait).await {
        return failed("no_window", "rApp 窗口没开");
    }
    let ask = match &target {
        Target::Url(u) => json!({"kind": "url", "url": u}),
        Target::File(p) => json!({"kind": "file", "path": p.to_string_lossy()}),
    };
    let r = shown(state, ask).await;
    if let (Target::File(p), true) = (&target, r["ok"] == true) {
        crate::res::local::opened_here(state, p.clone()).await;
    }
    r
}

/// `rapp view rapp://…` (rt-docs): the window first, then the file, got as the file list gets it when a person taps it
/// (`res_get` with `ui`: that is what tells its device the owner opened it, and what it refers to comes along).
async fn by_address(state: &Arc<State>, addr: &str, wait: Duration, asker: crate::ipc::Asker) -> Value {
    if crate::res::fetch::addressed(&json!({"addr": addr})).is_none() {
        return Refusal::Usage("rapp:// 地址写得不对").reply();
    }
    if !state.views.window_within(wait).await {
        return failed("no_window", "rApp 窗口没开");
    }
    let (far, _) = tokio::sync::watch::channel((0, 0));
    let got = crate::res::fetch::get(state, &json!({"addr": addr, "ui": true, "refs": true}), far, asker).await;
    let Some(path) = got["path"].as_str().filter(|_| got["ok"] == true) else {
        let r = not_got(got["error"].as_str().unwrap_or("failed"));
        state.log.event(Lvl::Info, "view_refused", json!({"code": r["code"], "addr": true}));
        return r;
    };
    // Never a folder, and what runs is not opened, as for a path (§4).
    let p = PathBuf::from(path);
    let checked = tokio::task::spawn_blocking(move || match std::fs::metadata(&p) {
        Ok(m) if m.is_dir() => Err(Refusal::Unsupported("folder")),
        Ok(m) if !m.is_file() => Err(Refusal::Unsupported("not_file")),
        Ok(_) if crate::res::there::runnable(&p) => Err(Refusal::Unsupported("runnable")),
        Ok(_) => Ok(()),
        Err(_) => Err(Refusal::NotFound),
    })
    .await;
    match checked {
        Ok(Ok(())) => {}
        Ok(Err(r)) => return r.reply(),
        Err(_) => return failed("failed", "检查文件时出错"),
    }
    let mut r = shown(state, json!({"kind": "file", "path": path, "addr": addr})).await;
    if r["ok"] == true {
        r["addr"] = json!(addr);
    }
    r
}

/// The words of a failure about the file `device` (its name) has: `not_found`, `denied`, `offline`, `unsupported` (`why`:
/// `old`, `folder`) or `failed`. `error` is that device's refusal of `res_find`, or why it could not be asked.
pub fn not_found_there(error: &str, device: &str) -> Value {
    match error {
        "not handed over" => failed("denied", &format!("在 {device} 的 Host 说过的话里找不到这个文件，不给打开")),
        "gone" => failed("not_found", &format!("{device} 上没有这个文件，可能已经删了或挪走了")),
        "no session" => failed("not_found", &format!("{device} 的 Host 终端已经关了，打不开它说过的文件")),
        "denied" => Refusal::Denied.reply(),
        "unknown op" | "old version" => {
            json!({"ok": false, "code": "unsupported", "why": "old", "error": format!("{device} 上的 rApp 太旧，先升级它才能打开这个文件")})
        }
        e if e == "offline" || e == "unsure" || e == "no key" || e == "unknown name" || rapp_conn::res::fetch::ANSWERS.contains(&e) => {
            failed("offline", &format!("{device} 现在连不上，取不到这个文件"))
        }
        _ => failed("failed", &format!("没能从 {device} 取到这个文件")),
    }
}

/// `view` with `from` without the owner's token: in a Host's or a crew's sandbox, or what they started.
pub const OWNER_VIEW: &str = "只有东家本人在圆桌窗口里点，才能打开 Host 说的文件";

/// `rapp view --from <device> <what its Host said>` (rt-doc-open): a path as the Host on `from` wrote it, there. That device
/// looks for it in its Host's session (`res::find`: said there, then found from its directories or home) and puts it on the
/// list; then it is got and shown as a file the Host handed over ([`by_address`]): a person's tap, the owner opening it. Only
/// the owner asks this (`ipc` checks the token).
async fn said_by(state: &Arc<State>, from: &str, written: &str, wait: Duration, asker: crate::ipc::Asker) -> Value {
    let Some(dev) = crate::chat::fetch::device(state, from) else { return Refusal::Usage("不认识这台设备").reply() };
    let name = if dev.name.is_empty() { dev.id.clone() } else { dev.name.clone() };
    let term = match crate::chat::fetch::host_of(state, &dev).await {
        Ok(Some(row)) => match row["id"].as_str() {
            Some(t) => t.to_string(),
            None => return not_found_there("no session", &name),
        },
        Ok(None) => return not_found_there("no session", &name),
        Err(e) => return not_found_there(&e, &name),
    };
    if !state.views.window_within(wait).await {
        return failed("no_window", "rApp 窗口没开");
    }
    let found = crate::res::find::on(state, &dev.id, &term, written).await;
    let Some(addr) = found["addr"].as_str().filter(|_| found["ok"] == true) else {
        let r = not_found_there(found["error"].as_str().unwrap_or("failed"), &name);
        state.log.event(Lvl::Info, "view_refused", json!({"code": r["code"], "from": true}));
        return r;
    };
    if found["dir"] == true {
        return Refusal::Unsupported("folder").reply();
    }
    let mut r = by_address(state, addr, Duration::ZERO, asker).await;
    if r["ok"] != true && r["code"] == "offline" {
        r = not_found_there("offline", &name);
    }
    r
}

/// `ask` handed to the windows: their answer as the reply (§3).
async fn shown(state: &Arc<State>, ask: Value) -> Value {
    let Some(answer) = state.views.hand(ask.clone(), ANSWER_WAIT).await else {
        state.log.event(Lvl::Warn, "view_no_answer", json!({"kind": ask["kind"]}));
        return failed("timeout", "rApp 窗口没有回话");
    };
    state.log.event(Lvl::Info, "view", json!({"kind": ask["kind"], "ok": answer["ok"], "shown": answer["shown"], "code": answer["code"]}));
    if answer["ok"] != true {
        let code = answer["code"].as_str().filter(|c| matches!(*c, "not_found" | "unsupported" | "failed")).unwrap_or("failed");
        let words = match code {
            "not_found" => "没有这个文件",
            "unsupported" => "rApp 打不开这种文件",
            _ => "rApp 没能打开它",
        };
        return failed(code, words);
    }
    let mut r = ask;
    if let Some(m) = r.as_object_mut() {
        m.remove("addr");
    }
    r["ok"] = json!(true);
    r["shown"] = json!(answer["shown"].as_str().unwrap_or("viewer"));
    if answer["locked"] == true {
        r["locked"] = json!(true);
    }
    r
}

/// IPC `view_done` `{"id", "ok", "shown"?, "code"?, "locked"?}`: a window's answer. Only from the owner (the window says
/// its token): `ipc` checks that.
pub fn done(state: &State, cmd: &Value) -> Value {
    let Some(id) = cmd["id"].as_u64() else { return rapp_net::line::err("id") };
    let mut answer = cmd.clone();
    if let Some(m) = answer.as_object_mut() {
        m.remove("cmd");
        m.remove("id");
        m.remove("owner");
    }
    if state.views.answer(id, answer) {
        rapp_net::line::ok(json!({}))
    } else {
        rapp_net::line::err("not waiting")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Env {
        _t: tempfile::TempDir,
        root: PathBuf,
        home: PathBuf,
        data: PathBuf,
    }

    /// A path as a person writes it: on Windows without the `\\?\` that canonicalizing puts in front.
    fn plain(p: PathBuf) -> PathBuf {
        match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
            Some(rest) => PathBuf::from(rest),
            None => p,
        }
    }

    /// `p` as a `file:` address: `file:///C:/x` on Windows, `file:///x` elsewhere.
    fn url_of(p: &Path) -> String {
        let s = plain(p.to_path_buf()).to_string_lossy().replace('\\', "/");
        if s.starts_with('/') {
            format!("file://{s}")
        } else {
            format!("file:///{s}")
        }
    }

    fn real(p: &Path) -> PathBuf {
        fs::canonicalize(p).unwrap()
    }

    fn env() -> Env {
        let t = tempfile::tempdir().unwrap();
        let root = plain(fs::canonicalize(t.path()).unwrap());
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::create_dir_all(home.join("docs")).unwrap();
        fs::create_dir_all(data.join("local")).unwrap();
        fs::write(home.join("docs/a.md"), "# a").unwrap();
        fs::write(home.join("docs/b c.md"), "# b").unwrap();
        fs::write(home.join(".ssh/id"), "k").unwrap();
        fs::write(data.join("local/ipc.token"), "t").unwrap();
        Env { _t: t, root, home, data }
    }

    fn run(e: &Env, s: &str) -> Result<Target, Refusal> {
        check(s, &e.home, &e.data, &e.root.join("svc-home"))
    }

    #[test]
    fn web_addresses() {
        let e = env();
        for u in ["https://example.com/a?b=1#c", "http://127.0.0.1:3000/", "HTTPS://Example.com"] {
            assert_eq!(run(&e, u), Ok(Target::Url(u.into())), "{u}");
        }
        for u in ["https://", "http:///x", "https://a b", "https://a\nb", "http:example.com"] {
            assert!(matches!(run(&e, u), Err(Refusal::Usage(_))), "{u}");
        }
        assert!(matches!(run(&e, &format!("https://a/{}", "x".repeat(MAX_URL))), Err(Refusal::Usage(_))));
    }

    #[test]
    fn other_schemes_are_refused() {
        let e = env();
        for u in ["javascript:alert(1)", "rapp-copy:abc", "JavaScript:x", "data:text/html,x", "vbscript:x", "ftp://a/b", "mailto:a@b", "x-y.z+w:1"] {
            assert_eq!(run(&e, u), Err(Refusal::Unsupported("scheme")), "{u}");
        }
    }

    #[test]
    fn paths_and_file_addresses() {
        let e = env();
        let a = e.home.join("docs").join("a.md");
        let want = Ok(Target::File(real(&a)));
        assert_eq!(run(&e, a.to_str().unwrap()), want);
        assert_eq!(run(&e, "~/docs/a.md"), want);
        assert_eq!(run(&e, &format!("{}/docs/../docs/./a.md", e.home.display())), want);
        assert_eq!(run(&e, &url_of(&a)), want);
        let local = url_of(&a).replacen("file://", "file://localhost", 1);
        assert_eq!(run(&e, &format!("{local}#top")), want);
        let bc = real(&e.home.join("docs").join("b c.md"));
        assert_eq!(run(&e, &format!("{}/docs/b%20c.md", url_of(&e.home))), Ok(Target::File(bc)));
        for bad in ["", "docs/a.md", "./a.md", "~root/x", "file://other/x", "file:x", "file://", "file:///a%2", "file:///a%00b"] {
            assert!(matches!(run(&e, bad), Err(Refusal::Usage(_))), "{bad:?}");
        }
    }

    #[test]
    fn what_is_not_there_or_not_a_file() {
        let e = env();
        assert_eq!(run(&e, &format!("{}/docs/none.md", e.home.display())), Err(Refusal::NotFound));
        assert_eq!(run(&e, "~/docs"), Err(Refusal::Unsupported("folder")));
        let sh = e.home.join("docs/x.command");
        fs::write(&sh, "echo").unwrap();
        assert_eq!(run(&e, sh.to_str().unwrap()), Err(Refusal::Unsupported("runnable")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let bin = e.home.join("docs/tool.md");
            fs::write(&bin, "x").unwrap();
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(run(&e, bin.to_str().unwrap()), Err(Refusal::Unsupported("runnable")));
        }
    }

    #[test]
    fn denied_places_are_refused_before_anything_is_told() {
        let e = env();
        let token = e.data.join("local").join("ipc.token");
        assert_eq!(run(&e, token.to_str().unwrap()), Err(Refusal::Denied));
        assert_eq!(run(&e, &url_of(&token)), Err(Refusal::Denied));
        // Not there either: the same answer, so nothing is learnt of what is in it.
        assert_eq!(run(&e, e.data.join("local").join("none").to_str().unwrap()), Err(Refusal::Denied));
        assert_eq!(run(&e, "~/.ssh/id"), Err(Refusal::Denied));
        assert_eq!(run(&e, "~/.ssh/../.ssh/none"), Err(Refusal::Denied));
        // The service's own directory, whatever it is called.
        fs::create_dir_all(e.root.join("svc-home")).unwrap();
        fs::write(e.root.join("svc-home/owner.token"), "o").unwrap();
        assert_eq!(run(&e, e.root.join("svc-home").join("owner.token").to_str().unwrap()), Err(Refusal::Denied));
        assert_eq!(run(&e, e.root.join("svc-home").join("none").to_str().unwrap()), Err(Refusal::Denied));
        #[cfg(unix)]
        {
            let link = e.root.join("link.md");
            std::os::unix::fs::symlink(&token, &link).unwrap();
            assert_eq!(run(&e, link.to_str().unwrap()), Err(Refusal::Denied));
        }
    }

    #[test]
    fn refusals_say_their_code() {
        assert_eq!(Refusal::NotFound.reply()["code"], "not_found");
        assert_eq!(Refusal::Denied.reply()["code"], "denied");
        let r = Refusal::Unsupported("scheme").reply();
        assert_eq!((&r["code"], &r["why"], &r["ok"]), (&json!("unsupported"), &json!("scheme"), &json!(false)));
        assert_eq!(Refusal::Usage("x").reply()["code"], "usage");
    }

    #[tokio::test]
    async fn a_view_goes_to_a_window_and_its_answer_comes_back() {
        let v = Arc::new(Views::default());
        assert_eq!(v.windows(), 0);
        assert!(!v.window_within(Duration::from_millis(50)).await);
        assert_eq!(v.hand(json!({"kind": "url"}), Duration::from_millis(50)).await, None);
        let mut rx = v.listen();
        assert!(v.window_within(Duration::ZERO).await);
        let w = v.clone();
        let window = tokio::spawn(async move {
            let ask = rx.recv().await.unwrap();
            assert_eq!(ask["kind"], "file");
            assert!(!w.answer(ask["id"].as_u64().unwrap() + 100, json!({"ok": false})));
            assert!(w.answer(ask["id"].as_u64().unwrap(), json!({"ok": true, "shown": "reader"})));
        });
        let answer = v.hand(json!({"kind": "file", "path": "/a.md"}), Duration::from_secs(5)).await;
        window.await.unwrap();
        assert_eq!(answer, Some(json!({"ok": true, "shown": "reader"})));
        assert!(v.waiting.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_window_that_does_not_answer_is_waited_for_only_so_long() {
        let v = Views::default();
        let mut rx = v.listen();
        assert_eq!(v.hand(json!({"kind": "url"}), Duration::from_millis(50)).await, None);
        let id = rx.recv().await.unwrap()["id"].as_u64().unwrap();
        // Too late: nobody waits for it.
        assert!(!v.answer(id, json!({"ok": true})));
        assert!(v.waiting.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_window_that_comes_is_waited_for() {
        let v = Arc::new(Views::default());
        let w = v.clone();
        let late = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let rx = w.listen();
            tokio::time::sleep(Duration::from_millis(500)).await;
            drop(rx);
        });
        assert!(v.window_within(Duration::from_secs(3)).await);
        late.await.unwrap();
    }
}
