//! The snapshot a holder keeps of its terminal (`saved/<key>.json`), so the terminal can be restored after an upgrade
//! or a reboot: directory, environments, title and the last command. It stays when the terminal ends, with how it did.
//! Secrets never reach the file: `clean_cmd` drops any command line that might hold one (over-blocking is intended).

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{Read as _, Write as _};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

const MAX_CMD: usize = 1000;
/// Characters in one word of a reported command, and in all of them.
const MAX_ARG: usize = 1000;
const MAX_ARGV: usize = 4096;
/// Bytes in the directory kept with it: as much as Linux takes for a path (macOS takes 1024).
const MAX_CWD: usize = 4096;
const MAX_FILE: u64 = 64 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub named: bool,
    #[serde(default)]
    pub shell: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venv: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conda: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conda_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prog: Option<String>,
    #[serde(default)]
    pub started: u64,
    #[serde(default)]
    pub saved: u64,
    /// The pid of the holder that wrote it, to tell a busy holder from a dead one. Older snapshots have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The terminal that opened it with a command; none when a person did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<crate::by::By>,
    /// The name it was to have, when another had it and it got a number behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The command the program itself reported to take its session up again with.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "resume_or_none")]
    pub resume: Option<Resume>,
    /// The conversation its program had, to take that one up again; none when that is not known for sure.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "convo_or_none")]
    pub convo: Option<Convo>,
    /// How the terminal ended; none while it lives, and when its holder had no time to say.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "end_or_unknown")]
    pub end: Option<End>,
    /// What it was opened for: the first thing the user said in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    /// The user does not want to be asked about it any more. It stays in the history.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cleared: bool,
    /// It was read from the archive (term-archive spec): never written to a file.
    #[serde(skip)]
    pub archived: bool,
}

/// How a terminal ended.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct End {
    /// `exited`: its program did by itself. `ended`: somebody ended it. `parked`: somebody put it away, to take it up
    /// again later. `signal`: a closed window, a shutdown, a kill.
    #[serde(default)]
    pub how: String,
    /// The Unix second.
    #[serde(default)]
    pub at: u64,
    /// The program's status just before ([`super::ps::Ps::state`]); none when it had none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The terminal whose command ended it; none when a person did, or nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<crate::by::By>,
    /// The program in front when it was stopped was still there after the hangup and the wait for it
    /// ([`super::front::FRONT_WAIT`]): it may still hold what it had, a port say. It was not killed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub front_left: bool,
}

impl Snapshot {
    /// Whether the terminal was cut off, so that the user is asked whether to restore it, and has not cleared it.
    pub fn restorable(&self) -> bool {
        !self.cleared && self.end.as_ref().is_none_or(|e| e.how == "signal")
    }
}

/// A command a program reported (OSC 7577), and where to run it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Resume {
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The Unix second it was reported.
    #[serde(default)]
    pub at: u64,
}

impl Resume {
    /// What is kept of a report; none when it is not [`Resume::ok`].
    pub fn of(argv: &[String], cwd: Option<&str>, at: u64) -> Option<Resume> {
        Some(Resume { argv: argv.to_vec(), cwd: cwd.map(Into::into), at }).filter(Resume::ok)
    }

    /// Whether it may be stored: `resume_ok`, and not with a directory that is too long or has control characters (one
    /// read from the system may hold anything). Without its directory the session would not be found.
    pub fn ok(&self) -> bool {
        resume_ok(&self.argv) && self.cwd.as_ref().is_none_or(|d| d.len() <= MAX_CWD && !d.chars().any(char::is_control))
    }
}

/// The handle of a conversation of a program in [`super::resume`]'s table.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Convo {
    /// The program's name in the table.
    pub prog: String,
    /// `id`: the id the program knows it by. `tag`: a name it was given.
    pub how: String,
    pub value: String,
}

/// One that cannot be read (of a later version, or edited), or of another kind, is none, and the rest is still good.
fn convo_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Convo>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Convo>(v).ok().filter(|c| ["id", "tag"].contains(&c.how.as_str())))
}

/// One that cannot be read (of a later version, or edited) is none, and the rest of the snapshot is still good.
fn resume_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Resume>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Resume>(v).ok().filter(|r| !r.argv.is_empty()))
}

/// One that cannot be read (of a later version, or edited) is an end all the same, so that the terminal is not offered to a
/// user who ended it.
fn end_or_unknown<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<End>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.map(|v| serde_json::from_value(v).unwrap_or_default()))
}

/// Whether `key` is a terminal's ([`crate::key::ok`]). Guards file names against `../x`.
pub fn key_ok(key: &str) -> bool {
    crate::key::ok(key)
}

/// Option-name parts that mark the value as a secret.
const SECRET_NAMES: [&str; 9] = ["key", "token", "secret", "password", "passwd", "pass", "pwd", "auth", "credential"];
/// Programs whose `-p…` is a password.
const PASSWORD_P: [&str; 5] = ["mysql", "mysqldump", "mysqladmin", "psql", "sshpass"];
/// Word prefixes of well-known token formats.
pub(super) const SECRET_PREFIXES: [&str; 8] = ["sk-", "ghp_", "gho_", "github_pat_", "xox", "AKIA", "eyJ", "Bearer"];

/// Whether the value of a variable, as written, is a path: where a program is to keep its files (`XDG_DATA_HOME=/x`). Any other
/// value may be a password, which nothing tells from another word (`K=hunter2`).
fn is_path(value: &str) -> bool {
    let v = value.trim_start_matches(['\'', '"']);
    v.starts_with('/') || v.starts_with('~') || v.starts_with("./") || v.starts_with("../")
}

fn has_url_password(line: &str) -> bool {
    line.match_indices("://").any(|(i, _)| {
        let rest = &line[i + 3..];
        let auth = rest.split(|c: char| c == '/' || c.is_whitespace()).next().unwrap_or("");
        auth.split_once('@').is_some_and(|(user, _)| user.contains(':'))
    })
}

fn known_token(w: &str) -> bool {
    let w = w.trim_start_matches(['\'', '"']);
    SECRET_PREFIXES.iter().any(|p| w.starts_with(p))
}

fn token_like(w: &str) -> bool {
    let w = w.trim_matches(|c| c == '\'' || c == '"');
    known_token(w) || (w.len() >= 32 && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
}

fn secret_name(name: &str) -> bool {
    let name = name.trim_start_matches('-').to_ascii_lowercase();
    SECRET_NAMES.iter().any(|s| name.contains(s))
}

fn is_secret(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    if lower.contains("authorization:") || lower.contains("bearer ") || has_url_password(line) {
        return true;
    }
    let words: Vec<&str> =
        line.split_whitespace().map(|w| w.trim_matches(|c| c == '\'' || c == '"')).collect();
    let base = |w: &str| w.rsplit('/').next().unwrap_or(w).to_string();
    let has_prog = |names: &[&str]| words.iter().any(|w| names.contains(&base(w).as_str()));
    let pass_p = has_prog(&PASSWORD_P);
    let curl = has_prog(&["curl"]);
    let redis = has_prog(&["redis-cli"]);
    // `docker login -p x` (podman's too); `docker run -p 80:80` is a port.
    let login = has_prog(&["docker", "podman"]) && words.contains(&"login");
    for w in &words {
        if token_like(w) {
            return true;
        }
        if (pass_p || login) && w.starts_with("-p") {
            return true;
        }
        if curl && (w.starts_with("-u") || *w == "--user") {
            return true;
        }
        if redis && *w == "-a" {
            return true;
        }
        if let Some(h) = w.strip_suffix(':') {
            if secret_name(h) {
                return true;
            }
        }
        if let Some((name, value)) = w.split_once('=') {
            if secret_name(name) || token_like(value) {
                return true;
            }
        } else if w.starts_with('-') && secret_name(w) {
            return true;
        }
    }
    false
}

/// `(cmd, prog)` for a command line about to be saved: `cmd` is None when the line may hold a secret or is not a plain line;
/// `prog` is the basename of the first word behind the leading assignments (none for an empty line). The assignments, and an
/// `env` before them, stay in `cmd` when each sets a path ([`is_path`]): the program is to run with them again. Else they are
/// all left out, as any other value may be a password.
pub fn clean_cmd(raw: &str) -> (Option<String>, Option<String>) {
    let bad_chars = raw.chars().any(|c| c.is_control());
    let whole = raw.trim();
    let base = |line: &str| {
        let first = line.split_whitespace().next().map(|w| w.trim_matches(|c| c == '\'' || c == '"'));
        first.map(|w| w.rsplit('/').next().unwrap_or(w).chars().filter(|c| !c.is_control()).collect::<String>()).filter(|p| !p.is_empty())
    };
    // Where the program starts is told as the table tells it: an `env` given an option is not followed, and nothing of it kept.
    let Some((values, rest)) = super::resume::behind_variables(whole) else { return (None, base(whole)) };
    let rest = rest.trim();
    let prog = base(rest);
    if rest.is_empty() {
        return (None, None);
    }
    let paths = values.iter().all(|v| is_path(v)) && !is_secret(&whole[..whole.len() - rest.len()]);
    let line = if paths { whole } else { rest };
    if bad_chars || raw.chars().count() > MAX_CMD || is_secret(line) {
        return (None, prog);
    }
    (Some(line.to_string()), prog)
}

/// [`secret_name`] for a reported command: of a URL the name in its query, of a path the last part (npm's
/// `--//registry.npmjs.org/:_authToken`), and the word `bypass` is no `pass`
/// (`codex --dangerously-bypass-approvals-and-sandbox`).
fn secret_option(name: &str) -> bool {
    let name = name.rsplit(['?', '&', '/']).next().unwrap_or_default();
    let part = |p: &str| !p.eq_ignore_ascii_case("bypass") && secret_name(p);
    name.split(|c: char| !c.is_ascii_alphanumeric()).any(part)
}

/// Whether `w`, the word behind `prev`, has the name of a secret before a colon: a header's (`X-Api-Key: x`,
/// `-H X-Api-Key:x`) or a JSON member's (`{"apiKey":"x"}`). Any other colon may be a host's or a path's.
fn secret_field(prev: &str, w: &str) -> bool {
    let header = ["-H", "--header"].contains(&prev) || w.starts_with("-H") || w.starts_with("--header=");
    let name = w.strip_suffix(':').or_else(|| w.split_once(':').map(|(name, _)| name).filter(|_| header));
    let member = |(i, _)| secret_option(w[..i].rsplit('"').next().unwrap_or_default());
    name.is_some_and(secret_option) || w.match_indices("\":").any(member)
}

/// Whether a reported command may be stored: not too long, and without a known kind of secret. Narrower than
/// `clean_cmd`, to which a session id, a long word of letters and digits, is a secret too. A word of `argv` may be a
/// command line itself (`sh -c`), so the words in it are looked at.
pub fn resume_ok(argv: &[String]) -> bool {
    let lens = || argv.iter().map(|a| a.chars().count());
    let secret = |w: &str| {
        let names = w.rsplit_once('=').map(|(names, _)| names).or(w.starts_with('-').then_some(w));
        names.is_some_and(|n| n.split('=').any(secret_option)) || w.split('=').any(known_token)
    };
    let words = || argv.iter().flat_map(|a| a.split_whitespace());
    lens().all(|n| n <= MAX_ARG)
        && lens().sum::<usize>() <= MAX_ARGV
        && !argv.iter().any(|a| has_url_password(a))
        && !words().any(secret)
        && !std::iter::once("").chain(words()).zip(words()).any(|(prev, w)| secret_field(prev, w))
}

pub(super) fn dir(term_dir: &Path) -> PathBuf {
    term_dir.join("saved")
}

pub fn path(term_dir: &Path, key: &str) -> PathBuf {
    dir(term_dir).join(format!("{key}.json"))
}

/// Makes the directory `d` unless it is there, and lets only this user in: 0700, or a private ACL on Windows. A link to one
/// is refused.
pub fn private_dir(d: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(d)?;
    let meta = std::fs::symlink_metadata(d)?;
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a real directory"));
    }
    #[cfg(unix)]
    std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700))?;
    #[cfg(windows)]
    rapp_net::private::dir(d)?;
    Ok(())
}

/// Writes the snapshot to a 0600 (or private ACL on Windows) temporary file in `saved/` and renames it over `saved/<key>.json`.
pub fn write(term_dir: &Path, s: &Snapshot) -> std::io::Result<()> {
    replace(term_dir, s, true)
}

/// [`write`] that does not wait for the disk: everybody sees the snapshot, and after a power cut it may be gone until it is
/// [`sync`]ed.
pub(super) fn write_unsynced(term_dir: &Path, s: &Snapshot) -> std::io::Result<()> {
    replace(term_dir, s, false)
}

/// Waits until the snapshot of `key` is on the disk.
pub(super) fn sync(term_dir: &Path, key: &str) {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    opts.write(true);
    let _ = opts.open(path(term_dir, key)).and_then(|f| f.sync_all());
}

fn replace(term_dir: &Path, s: &Snapshot, sync: bool) -> std::io::Result<()> {
    let tmp = prepare(term_dir, s, sync)?;
    put(&tmp, &path(term_dir, &s.key))
}

/// Marks the snapshot `was` as [`cleared`](Snapshot::cleared), unless there is another by now; whether it did.
pub(super) fn mark_cleared(term_dir: &Path, was: &Snapshot) -> bool {
    let Ok(tmp) = prepare(term_dir, &Snapshot { cleared: true, ..was.clone() }, true) else { return false };
    let done = if_unchanged(term_dir, was, || put(&tmp, &path(term_dir, &was.key)));
    if !done {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Takes the [`cleared`](Snapshot::cleared) mark off the snapshot `was` again (a clean undone), unless there is another by now;
/// whether it did.
pub(super) fn mark_uncleared(term_dir: &Path, was: &Snapshot) -> bool {
    let Ok(tmp) = prepare(term_dir, &Snapshot { cleared: false, ..was.clone() }, true) else { return false };
    let done = if_unchanged(term_dir, was, || put(&tmp, &path(term_dir, &was.key)));
    if !done {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Does `f`, which replaces or deletes the snapshot `was`, unless a holder has written another since it was read. Whether it
/// was done. Holders take no lock to write, so this is for a terminal that has none, and gets none meanwhile: whoever does it
/// for the user holds the [`name_lock`](super::local::name_lock).
pub(super) fn if_unchanged(term_dir: &Path, was: &Snapshot, f: impl FnOnce() -> std::io::Result<()>) -> bool {
    read(term_dir, &was.key).as_ref() == Some(was) && f().is_ok()
}

#[cfg(test)]
thread_local!(pub(super) static SYNCED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// Writes `s` to its temporary file, with `sync` as far as the disk; the file.
fn prepare(term_dir: &Path, s: &Snapshot, sync: bool) -> std::io::Result<PathBuf> {
    if !key_ok(&s.key) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad key"));
    }
    let d = dir(term_dir);
    private_dir(&d)?;
    let tmp = d.join(format!(".{}.{}.tmp", s.key, std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let res = (|| {
        let mut s = s.clone();
        s.prog = s.prog.map(|p| p.chars().filter(|c| !c.is_control()).collect());
        #[cfg(unix)]
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        #[cfg(windows)]
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(&serde_json::to_vec(&s).map_err(std::io::Error::other)?)?;
        if sync {
            f.sync_all()?;
            #[cfg(test)]
            SYNCED.set(SYNCED.get() + 1);
        }
        drop(f);
        #[cfg(windows)]
        rapp_net::private::file(&tmp)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map(|()| tmp)
}

/// Renames `tmp` over `to`.
pub(super) fn put(tmp: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    let res = std::fs::rename(tmp, to);
    #[cfg(windows)]
    let res = super::local::imp::move_replace(tmp, to);
    if res.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    res
}

/// What reading `saved/<key>.json` found.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    Snap(Box<Snapshot>),
    /// No such file (or a key that names none).
    Missing,
    /// A file that never will be a snapshot of this key: too big, not one, or another key's. Safe to delete.
    Bad,
    /// The file is there but could not be read just now (out of descriptors, an I/O error, no permission): it may
    /// be a good one, so it is left alone.
    Unreadable,
}

/// Reads the snapshot of `key`, telling a bad file from one that could not be read.
pub fn load(term_dir: &Path, key: &str) -> Loaded {
    if !key_ok(key) {
        return Loaded::Missing;
    }
    let f = match std::fs::File::open(path(term_dir, key)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::Missing,
        Err(_) => return Loaded::Unreadable,
    };
    let mut buf = Vec::new();
    if std::io::Read::take(f, MAX_FILE + 1).read_to_end(&mut buf).is_err() {
        return Loaded::Unreadable;
    }
    if buf.len() as u64 > MAX_FILE {
        return Loaded::Bad;
    }
    match serde_json::from_slice::<Snapshot>(&buf) {
        Ok(s) if s.key == key => Loaded::Snap(Box::new(s)),
        _ => Loaded::Bad,
    }
}

/// The snapshot of `key`; None for a missing, bad or unreadable file.
pub fn read(term_dir: &Path, key: &str) -> Option<Snapshot> {
    match load(term_dir, key) {
        Loaded::Snap(s) => Some(*s),
        _ => None,
    }
}

/// The snapshot `run --restore <key>` takes over: None when there is none (or it is bad), so the terminal starts as
/// a new one. A file that cannot be read is tried `tries` times, `gap` apart, and then is an error: starting under
/// a new key would leave the old snapshot to be restored a second time.
pub fn to_restore(term_dir: &Path, key: &str, tries: u32, gap: std::time::Duration) -> anyhow::Result<Option<Snapshot>> {
    for n in 1..=tries.max(1) {
        match load(term_dir, key) {
            Loaded::Snap(s) => return Ok(Some(*s)),
            Loaded::Missing | Loaded::Bad => return Ok(None),
            Loaded::Unreadable if n < tries => std::thread::sleep(gap),
            Loaded::Unreadable => {}
        }
    }
    anyhow::bail!("the terminal to restore could not be read")
}

pub fn remove(term_dir: &Path, key: &str) {
    if key_ok(key) {
        let _ = std::fs::remove_file(path(term_dir, key));
    }
}

/// Whether a process with this pid exists (one of another user's counts).
#[cfg(unix)]
pub fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
    // SAFETY: signal 0 only checks that the process exists.
    let ok = unsafe { libc::kill(pid, 0) == 0 };
    ok || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Whether a process with this pid exists on Windows.
#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FALSE, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return false;
    }
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) };
    if h.is_null() {
        return std::io::Error::last_os_error().raw_os_error().map(|c| c as u32) == Some(ERROR_ACCESS_DENIED);
    }
    let mut code = 0u32;
    let ok = unsafe { GetExitCodeProcess(h, &mut code) } != 0;
    unsafe { CloseHandle(h) };
    ok && code == STILL_ACTIVE as u32
}

/// Whether the holder that wrote `s` looks alive still, though no scan heard from it (it was too busy to answer):
/// its pid is alive, its endpoint file is there and the snapshot is from this boot (`boot`, None when not known), so the
/// pid is not one reused since. Nor does it count once the holder wrote the terminal's end. Such a key is not deleted, offered
/// or restored.
pub fn held(term_dir: &Path, s: &Snapshot, boot: Option<u64>) -> bool {
    let Some(pid) = s.pid.filter(|_| s.end.is_none()) else { return false };
    boot.is_none_or(|b| s.saved >= b)
        && pid_alive(pid)
        && crate::pty::local::endpoint_path(term_dir, pid).is_ok_and(|p| p.exists())
}

/// What [`Index::restorable`](super::records::Index::restorable) gives, for who asks only once.
pub fn restorable(term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> Vec<Snapshot> {
    super::records::Index::default().restorable(term_dir, live, boot, now)
}

/// The Unix second the machine started.
#[cfg(target_os = "macos")]
pub fn boot_time() -> Option<u64> {
    let mut tv = libc::timeval { tv_sec: 0, tv_usec: 0 };
    let mut len = std::mem::size_of::<libc::timeval>();
    let name = std::ffi::CString::new("kern.boottime").ok()?;
    // SAFETY: `tv` and `len` are valid for the size given; the name is NUL-terminated.
    let r = unsafe {
        libc::sysctlbyname(name.as_ptr(), &mut tv as *mut _ as *mut libc::c_void, &mut len, std::ptr::null_mut(), 0)
    };
    (r == 0 && tv.tv_sec > 0).then_some(tv.tv_sec as u64)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn boot_time() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/stat").ok()?;
    s.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())
}

/// The kernel's id of this start of the machine (Linux alignment check #5): Linux has one; elsewhere None.
pub fn boot_id() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().to_string()).filter(|i| !i.is_empty())
}

#[cfg(windows)]
pub fn boot_time() -> Option<u64> {
    let up_secs = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(now.saturating_sub(up_secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;

    fn snap(key: &str, started: u64, saved: u64) -> Snapshot {
        Snapshot { v: 1, key: key.into(), name: "t".into(), shell: "/bin/zsh".into(), started, saved, ..Default::default() }
    }
    fn k(n: u64) -> String {
        format!("{n:016x}")
    }
    #[cfg(unix)]
    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn clean_cmd_strips_assignments_with_a_secret() {
        assert_eq!(
            clean_cmd("KEY=xx FOO='a b' claude --model x"),
            (Some("claude --model x".into()), Some("claude".into()))
        );
    }

    /// What the program is to run with is kept: taken up again without it, it would use other files (an `XDG_DATA_HOME` of its
    /// own), or another account.
    #[test]
    fn clean_cmd_keeps_the_variables_of_a_command() {
        let line = "env XDG_DATA_HOME=/x/o1/xdg/data XDG_STATE_HOME='/x/o 1' opencode --standalone";
        assert_eq!(clean_cmd(line), (Some(line.into()), Some("opencode".into())));
        // `env` by its path is `env` too, as to the table (`resume::pin`): the program behind it is the program.
        let by_path = "/usr/bin/env XDG_DATA_HOME=/p claude --model x";
        assert_eq!(clean_cmd(by_path), (Some(by_path.into()), Some("claude".into())));
        // An `env` given an option is not followed, as by the table: nothing of it is kept.
        for line in ["env -i K=hunter2 ls", "/usr/bin/env -u X K=hunter2 ls"] {
            assert_eq!(clean_cmd(line), (None, Some("env".into())), "{line}");
        }
        for kept in ["  HOME=~/h CODEX_HOME=./c X=../x claude -c ", "env ls"] {
            assert_eq!(clean_cmd(kept).0.as_deref(), Some(kept.trim()), "{kept}");
        }
        // A value that is not a path may be a password: all of them go.
        for (line, rest) in [
            ("XDG_DATA_HOME=/x FOO=1 claude -c", "claude -c"),
            ("env XDG_DATA_HOME=/x K=hunter2 ls", "ls"),
            ("API_KEY=/x claude", "claude"),
        ] {
            assert_eq!(clean_cmd(line).0.as_deref(), Some(rest), "{line}");
        }
    }

    #[test]
    fn clean_cmd_drops_and_keeps_prog() {
        let long_word = format!("x {}", "a".repeat(32));
        let long_line = format!("echo {}", "a b ".repeat(251));
        let cases: Vec<(&str, &str)> = vec![
            ("claude --api-key x", "claude"),
            ("tool --token=x", "tool"),
            ("mysql -u r -p", "mysql"),
            ("psql -p 5432 -U x", "psql"),
            ("curl -H 'Authorization: Bearer abc' u", "curl"),
            ("git clone https://u:p@h/r", "git"),
            ("x sk-abc", "x"),
            ("x ghp_abc", "x"),
            ("x github_pat_1", "x"),
            ("x xoxb-1", "x"),
            ("x AKIAABC", "x"),
            ("x eyJhbGci", "x"),
            (&long_word, "x"),
            ("a\nb", "a"),
            ("a\x1bb", "ab"),
            (&long_line, "echo"),
        ];
        assert!(long_line.len() > 1000);
        for (line, prog) in cases {
            assert_eq!(clean_cmd(line), (None, Some(prog.into())), "{line:?}");
        }
    }

    #[test]
    fn clean_cmd_closes_realistic_leaks() {
        let rows = [
            ("a", "curl -H \"X-Api-Key: abc\" u", "curl"),
            ("b", "curl -H 'x: BEARER abc' u", "curl"),
            ("c", "curl -u user:pass u", "curl"),
            ("c2", "curl --user user:pass u", "curl"),
            ("d", "sudo mysql -psecret", "sudo"),
            ("d2", "env X=1 psql -p", "psql"),
            ("d3", "sshpass -p x ssh h", "sshpass"),
            ("e", "redis-cli -a hunter2", "redis-cli"),
            ("f", "export DB_PASS=x", "export"),
            ("h", &format!("tool --opt={}", "a".repeat(40)), "tool"),
            ("h2", "export X=ghp_abc", "export"),
            ("i", "psql -p5432", "psql"),
            ("j", "ls --keyboard", "ls"),
            ("k", "docker login -u me -p hunter2 registry.example", "docker"),
            ("k2", "docker login -phunter2", "docker"),
            ("k3", "docker login --password hunter2 r.example", "docker"),
            ("k4", "sudo podman login -p hunter2", "sudo"),
        ];
        for (id, line, prog) in rows {
            assert_eq!(clean_cmd(line), (None, Some(prog.into())), "{id} {line:?}");
        }
        // (g) assignments after env are assignments.
        assert_eq!(clean_cmd("env FOO=x ls -l"), (Some("ls -l".into()), Some("ls".into())));
        // An escaped blank is part of the value.
        assert_eq!(clean_cmd("TOKEN=abc\\ def claude"), (Some("claude".into()), Some("claude".into())));
        assert_eq!(clean_cmd("A=x\\ y B=\"p q\" claude -c"), (Some("claude -c".into()), Some("claude".into())));
        // A -p of docker other than login's is no password.
        assert_eq!(clean_cmd("docker run -p 80:80 nginx"), (Some("docker run -p 80:80 nginx".into()), Some("docker".into())));
    }

    #[test]
    fn snapshot_hardening() {
        let d = tempfile::tempdir().unwrap();
        // a symlinked saved/ is refused
        #[cfg(unix)]
        {
            let real = d.path().join("elsewhere");
            std::fs::create_dir(&real).unwrap();
            std::os::unix::fs::symlink(&real, d.path().join("saved")).unwrap();
            assert!(write(d.path(), &snap(&k(1), 1, 2)).is_err());
            std::fs::remove_file(d.path().join("saved")).unwrap();
        }
        // control chars leave prog; an oversized file is junk
        let s = Snapshot { prog: Some("a\x1bb".into()), ..snap(&k(1), 1, 2) };
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &k(1)).unwrap().prog.as_deref(), Some("ab"));
        let big = format!("{{\"v\":1,\"key\":\"{}\",\"name\":\"{}\"}}", k(2), "x".repeat(70_000));
        std::fs::write(path(d.path(), &k(2)), big).unwrap();
        assert_eq!(read(d.path(), &k(2)), None);
        // a stale temp is swept, a fresh one stays
        let old = d.path().join("saved/.old.tmp");
        let fresh = d.path().join("saved/.fresh.tmp");
        std::fs::write(&old, "x").unwrap();
        std::fs::write(&fresh, "x").unwrap();
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(t).unwrap();
        restorable(d.path(), &HashSet::new(), None, 10);
        assert!(!old.exists() && fresh.exists());
    }

    #[test]
    fn clean_cmd_keeps_ordinary_lines() {
        for l in ["npm run dev", "python train.py --epochs 3", "cd ~/git/x", &format!("x {}", "a".repeat(31))] {
            assert_eq!(clean_cmd(l).0.as_deref(), Some(l));
        }
        assert_eq!(clean_cmd("  "), (None, None));
    }

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(Into::into).collect()
    }

    #[test]
    fn a_reported_command_with_a_session_id_may_be_stored() {
        for line in [
            "claude --resume 0b5c1d2e-3f4a-4b5c-8d6e-7f8091a2b3c4",
            "codex resume 0b5c1d2e3f4a4b5c8d6e7f8091a2b3c4 -c model=o3",
            "pi --session /Users/b/my/keys/0b5c.jsonl",
            "git clone https://h/r?x=1 me@h:r",
            "codex --dangerously-bypass-approvals-and-sandbox resume x",
            "tool --BYPASS=1 --no_bypass",
            "pi --session=/x/monkey/a=b",
            "cc -I/x/monkey/include",
            "npm --//registry.npmjs.org/:registry=https://h/",
            "scp keys.h:f monkey:x",
            "docker run -v /x/keys:/y keycloak:latest",
            "curl -H Accept:text/plain https://h/keys:x",
        ] {
            assert!(resume_ok(&words(line)), "{line}");
        }
        for word in [r#"{"model":"key","env":{"A":"token"}}"#, "Accept: text/plain", "fix: the key"] {
            assert!(resume_ok(&["x".into(), word.into()]), "{word}");
        }
    }

    #[test]
    fn a_reported_command_with_a_secret_may_not() {
        for line in [
            "claude --api-key x",
            "tool --token=x",
            "env API_KEY=x claude",
            "docker run --env=API_KEY=x i",
            "x sk-abc",
            "x --with=ghp_abc",
            "x --env=A=ghp_abc",
            "x --bypass-token y",
            "x --bypass-pass=y",
            "x --bypassword y",
            "x --file=/x/a=b=token=y",
            "curl https://h/r?a=1&api_key=y",
            "curl --url=https://h/r?token=y",
            "git clone https://u:p@h/",
            "npm --//registry.npmjs.org/:_authToken=VALUE",
            "npm --//registry.npmjs.org/:_authToken VALUE",
            "x --api-key:y",
            "curl -H X-Api-Key:a/b",
            "curl -HX-Api-Key:a/b",
            "curl --header X-Api-Key:a/b",
            "curl --header=X-Api-Key:a/b",
        ] {
            assert!(!resume_ok(&words(line)), "{line}");
        }
        // A command line inside a word.
        for word in ["tool --token x", "curl -H 'Bearer abc'", "A='sk-abc' tool", "curl -H 'X-Api-Key: x' u", "curl -H 'X-Api-Key:x' u"] {
            assert!(!resume_ok(&["sh".into(), "-c".into(), word.into()]), "{word}");
        }
        // A header, and a member of a JSON object.
        for (option, word) in [
            ("-H", "X-Api-Key: x"),
            ("-H", "Authorization: Basic x"),
            ("--header", "authorization: Basic x"),
            ("--settings", r#"{"apiKey":"x"}"#),
            ("--settings", r#"{"apiKey": "x"}"#),
            ("--settings", r#"{"model":"o3","env":{"API_KEY":"x"}}"#),
            ("--config", r#"{\"apiKey\":\"x\"}"#),
        ] {
            assert!(!resume_ok(&["x".into(), option.into(), word.into()]), "{word}");
        }
        assert!(!resume_ok(&words(r#"x --settings={"apiKey":"x"}"#)));
        assert!(!resume_ok(&["curl".into(), "--header=X-Api-Key: x".into()]));
    }

    #[test]
    fn a_reported_command_has_a_length() {
        // Characters, not bytes.
        let of = |lens: &[usize]| lens.iter().map(|n| "中".repeat(*n)).collect::<Vec<_>>();
        assert!(resume_ok(&of(&[1000])));
        assert!(!resume_ok(&of(&[1001])));
        assert!(resume_ok(&of(&[1000, 1000, 1000, 1000, 96])));
        assert!(!resume_ok(&of(&[1000, 1000, 1000, 1000, 97])));
    }

    #[test]
    fn a_resume_is_kept_and_a_strange_one_is_none() {
        let d = tempfile::tempdir().unwrap();
        let resume = Resume { argv: words("claude --resume x"), cwd: Some("/w".into()), at: 7 };
        let s = Snapshot { resume: Some(resume.clone()), ..snap(&k(1), 5, 6) };
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &s.key), Some(s.clone()));
        // Without one it is not in the file at all, as in those of older versions.
        write(d.path(), &snap(&k(2), 5, 6)).unwrap();
        assert!(!std::fs::read_to_string(path(d.path(), &k(2))).unwrap().contains("resume"));
        assert_eq!(read(d.path(), &k(2)), Some(snap(&k(2), 5, 6)));
        // One of a newer version, or edited by hand.
        let with = |resume: &str| {
            let text = serde_json::to_string(&snap(&k(3), 5, 6)).unwrap();
            std::fs::write(path(d.path(), &k(3)), format!("{},\"resume\":{resume}}}", text.strip_suffix('}').unwrap())).unwrap();
            read(d.path(), &k(3)).map(|s| (s.resume.clone(), Snapshot { resume: None, ..s }))
        };
        let rest = || snap(&k(3), 5, 6);
        let more = r#"{"argv":["claude","--resume","x"],"cwd":"/w","at":7,"later":{"a":[1]}}"#;
        assert_eq!(with(more), Some((Some(resume), rest())));
        assert_eq!(with(r#"{"argv":["a"]}"#), Some((Some(Resume { argv: words("a"), ..Default::default() }), rest())));
        for odd in [
            "5",
            "null",
            "[]",
            "{}",
            r#""claude""#,
            r#"{"argv":[]}"#,
            r#"{"argv":"claude"}"#,
            r#"{"argv":["a",1]}"#,
            r#"{"argv":["a"],"cwd":["/w"]}"#,
            r#"{"argv":["a"],"at":-1}"#,
            r#"{"argv":["a"],"at":99999999999999999999999999}"#,
        ] {
            assert_eq!(with(odd), Some((None, rest())), "{odd}");
        }
    }

    #[test]
    fn a_convo_is_kept_and_a_strange_one_is_none() {
        let d = tempfile::tempdir().unwrap();
        let convo = Convo { prog: "claude".into(), how: "id".into(), value: "22c8464d-35c8-454b-9bfe-739267c093a4".into() };
        let s = Snapshot { convo: Some(convo.clone()), cmd: Some("claude --model haiku".into()), ..snap(&k(1), 5, 6) };
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &s.key), Some(s.clone()));
        // Without one it is not in the file at all, as in those of older versions.
        write(d.path(), &snap(&k(2), 5, 6)).unwrap();
        assert!(!std::fs::read_to_string(path(d.path(), &k(2))).unwrap().contains("convo"));
        // One of a newer version, or edited by hand.
        let with = |convo: &str| {
            let text = serde_json::to_string(&snap(&k(3), 5, 6)).unwrap();
            std::fs::write(path(d.path(), &k(3)), format!("{},\"convo\":{convo}}}", text.strip_suffix('}').unwrap())).unwrap();
            read(d.path(), &k(3)).map(|s| (s.convo.clone(), Snapshot { convo: None, ..s }))
        };
        let rest = || snap(&k(3), 5, 6);
        let tag = Convo { prog: "codex".into(), how: "tag".into(), value: "rapp-1".into() };
        assert_eq!(with(r#"{"prog":"codex","how":"tag","value":"rapp-1","later":[1]}"#), Some((Some(tag), rest())));
        for odd in [
            r#""x""#,
            r#"{"prog":1}"#,
            "null",
            "5",
            "{}",
            r#"{"prog":"claude","how":"id"}"#,
            r#"{"prog":"claude","how":"latest","value":"x"}"#,
        ] {
            assert_eq!(with(odd), Some((None, rest())), "{odd}");
        }
        // One put away is not offered after a restart.
        assert!(!Snapshot { end: Some(End { how: "parked".into(), at: 9, ..Default::default() }), ..s }.restorable());
    }

    #[test]
    fn how_it_ended_is_kept_and_a_strange_end_is_one_all_the_same() {
        let d = tempfile::tempdir().unwrap();
        // One of an older version.
        std::fs::create_dir_all(d.path().join("saved")).unwrap();
        std::fs::write(path(d.path(), &k(1)), format!(r#"{{"v":1,"key":"{}","name":"t","started":5,"saved":6}}"#, k(1))).unwrap();
        let old = read(d.path(), &k(1)).unwrap();
        assert_eq!((&old.end, &old.first, old.cleared, old.restorable()), (&None, &None, false, true));
        // Without them they are not in the file at all.
        write(d.path(), &old).unwrap();
        let text = std::fs::read_to_string(path(d.path(), &k(1))).unwrap();
        assert!(!text.contains("\"end\"") && !text.contains("\"first\"") && !text.contains("cleared"), "{text}");
        let cleared = Snapshot { cleared: true, ..old };
        write(d.path(), &cleared).unwrap();
        assert_eq!(read(d.path(), &k(1)).as_ref(), Some(&cleared));
        assert!(!cleared.restorable());
        let by = crate::by::By { dev: "d1".into(), term: "term:pty:ab".into(), name: "boss".into() };
        let end = End { how: "ended".into(), at: 9, state: Some("done".into()), by: Some(by), front_left: false };
        let s = Snapshot { end: Some(end), first: Some("修崩溃".into()), ..snap(&k(2), 5, 9) };
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &k(2)), Some(s));
        write(d.path(), &Snapshot { end: Some(End { how: "exited".into(), at: 9, ..Default::default() }), ..snap(&k(2), 5, 9) }).unwrap();
        let text = std::fs::read_to_string(path(d.path(), &k(2))).unwrap();
        assert!(text.contains(r#""end":{"how":"exited","at":9}"#), "{text}");
        // Of a newer version, or edited by hand: it did end, so it is never offered; and the rest is still good.
        for (end, offered) in [
            ("null", true),
            (r#"{"how":"signal","at":9,"later":[1]}"#, true),
            (r#"{"how":"parked","at":9}"#, false),
            ("{}", false),
            ("5", false),
            (r#"{"how":"ended","at":9,"by":"me"}"#, false),
        ] {
            let text = serde_json::to_string(&snap(&k(3), 5, 6)).unwrap();
            std::fs::write(path(d.path(), &k(3)), format!("{},\"end\":{end}}}", text.strip_suffix('}').unwrap())).unwrap();
            let s = read(d.path(), &k(3)).unwrap_or_else(|| panic!("{end}"));
            assert_eq!((s.restorable(), Snapshot { end: None, ..s }), (offered, snap(&k(3), 5, 6)), "{end}");
        }
    }

    #[test]
    fn a_snapshot_written_meanwhile_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let (was, new) = (snap(&k(1), 1, 100), snap(&k(1), 1, 200));
        write(d.path(), &new).unwrap();
        assert!(!if_unchanged(d.path(), &was, || panic!("it is another one by now")));
        assert!(!mark_cleared(d.path(), &was));
        assert_eq!(read(d.path(), &k(1)).as_ref(), Some(&new));
        assert!(mark_cleared(d.path(), &new));
        assert_eq!(read(d.path(), &k(1)), Some(Snapshot { cleared: true, ..new }));
        remove(d.path(), &k(1));
        assert!(!mark_cleared(d.path(), &was));
        assert_eq!(std::fs::read_dir(d.path().join("saved")).unwrap().count(), 0, "nothing left over");
    }

    /// A holder writes on the thread that answers its viewers.
    #[cfg(unix)]
    #[test]
    fn a_write_waits_for_no_lock() {
        let d = tempfile::tempdir().unwrap();
        crate::pty::local::ensure_dirs(d.path()).unwrap();
        let _name = crate::pty::local::name_lock(d.path()).unwrap();
        let dir = std::fs::File::open(d.path().join("saved")).unwrap();
        dir.lock().unwrap();
        let t = std::time::Instant::now();
        for n in 1..=20 {
            write_unsynced(d.path(), &snap(&k(1), 1, n)).unwrap();
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(1), "{:?}", t.elapsed());
        assert_eq!(read(d.path(), &k(1)).unwrap().saved, 20);
    }

    #[test]
    fn secrets_never_reach_disk() {
        let d = tempfile::tempdir().unwrap();
        let (cmd, prog) = clean_cmd("KEY=s3cr3tvalue claude --api-key sk-zzz");
        let s = Snapshot { cmd, prog, ..snap(&k(1), 1, 2) };
        write(d.path(), &s).unwrap();
        let bytes = std::fs::read(path(d.path(), &s.key)).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("s3cr3tvalue") && !text.contains("sk-"));
        #[cfg(unix)]
        {
            assert_eq!(mode(&path(d.path(), &s.key)), 0o600);
            assert_eq!(mode(&d.path().join("saved")), 0o700);
        }
        #[cfg(windows)]
        {
            let want = rapp_net::private::private_acl().unwrap();
            assert_eq!(rapp_net::private::acl(&path(d.path(), &s.key)).unwrap(), want);
            assert_eq!(rapp_net::private::acl(&d.path().join("saved")).unwrap(), want);
        }
    }

    #[test]
    fn write_is_atomic_and_read_roundtrips() {
        let d = tempfile::tempdir().unwrap();
        let mut s = snap(&k(1), 5, 6);
        s.cwd = Some("/tmp/x".into());
        s.cmd = Some("npm run dev".into());
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &s.key), Some(s.clone()));
        let names: Vec<_> = std::fs::read_dir(d.path().join("saved")).unwrap().flatten().collect();
        assert_eq!(names.len(), 1, "no temp file left");
        s.name = "other".into();
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &s.key).unwrap().name, "other");
        remove(d.path(), &s.key);
        assert_eq!(read(d.path(), &s.key), None);
    }

    #[test]
    fn by_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let by = crate::by::By { dev: "d1".into(), term: "term:pty:ab".into(), name: "boss".into() };
        let s = Snapshot { by: Some(by), ..snap(&k(1), 5, 6) };
        write(d.path(), &s).unwrap();
        assert_eq!(read(d.path(), &s.key), Some(s));
        // Opened by a person: not in the file at all, as in those of older versions.
        write(d.path(), &snap(&k(2), 5, 6)).unwrap();
        assert!(!std::fs::read_to_string(path(d.path(), &k(2))).unwrap().contains("\"by\""));
        assert_eq!(read(d.path(), &k(2)).unwrap().by, None);
    }

    #[test]
    fn read_bad_json_is_none() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("saved")).unwrap();
        std::fs::write(path(d.path(), &k(1)), "{").unwrap();
        assert_eq!(read(d.path(), &k(1)), None);
        assert_eq!(read(d.path(), "../x"), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_snapshot_survives() {
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("note: root reads any file; the test is skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        write(d.path(), &snap(&k(1), 1, 100)).unwrap();
        write(d.path(), &snap(&k(2), 2, 100)).unwrap();
        let p = path(d.path(), &k(1));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(load(d.path(), &k(1)), Loaded::Unreadable);
        // Skipped this round, not deleted, and not offered.
        let got = restorable(d.path(), &HashSet::new(), None, 200);
        assert_eq!(got.iter().map(|s| s.key.clone()).collect::<Vec<_>>(), vec![k(2)]);
        assert!(p.exists());
        // Readable again: offered again.
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(restorable(d.path(), &HashSet::new(), None, 200).len(), 2);
        // A directory in a snapshot's place cannot be read either: left alone too.
        std::fs::create_dir(path(d.path(), &k(5))).unwrap();
        assert_eq!(load(d.path(), &k(5)), Loaded::Unreadable);
        assert_eq!(restorable(d.path(), &HashSet::new(), None, 200).len(), 2);
        assert!(path(d.path(), &k(5)).is_dir());
        // What tells a bad file from an unreadable one.
        assert_eq!(load(d.path(), &k(3)), Loaded::Missing);
        std::fs::write(path(d.path(), &k(3)), "{").unwrap();
        assert_eq!(load(d.path(), &k(3)), Loaded::Bad);
        std::fs::write(path(d.path(), &k(3)), serde_json::to_vec(&snap(&k(4), 1, 2)).unwrap()).unwrap();
        assert_eq!(load(d.path(), &k(3)), Loaded::Bad, "another key's snapshot");
    }

    #[cfg(unix)]
    #[test]
    fn restore_never_starts_fresh_over_an_unreadable_file() {
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("note: root reads any file; the test is skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let gap = std::time::Duration::from_millis(1);
        write(d.path(), &snap(&k(1), 1, 100)).unwrap();
        assert_eq!(to_restore(d.path(), &k(1), 3, gap).unwrap().map(|s| s.key), Some(k(1)));
        assert!(to_restore(d.path(), &k(2), 3, gap).unwrap().is_none(), "no snapshot: a new terminal");
        std::fs::write(path(d.path(), &k(3)), "{").unwrap();
        assert!(to_restore(d.path(), &k(3), 3, gap).unwrap().is_none(), "a bad one: a new terminal");
        let p = path(d.path(), &k(1));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(to_restore(d.path(), &k(1), 3, gap).is_err(), "unreadable: neither restored nor started afresh");
        assert!(p.exists());
    }

    /// A holder of this process's pid with its socket bound under `term`, so `held` sees it alive.
    #[cfg(unix)]
    fn holder_socket(term: &Path) -> std::os::unix::net::UnixListener {
        let sock = crate::pty::local::socket_path(term, std::process::id()).unwrap();
        std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
        std::os::unix::net::UnixListener::bind(sock).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn held_needs_a_live_pid_its_socket_and_a_save_since_boot() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let me = std::process::id();
        let s = Snapshot { pid: Some(me), ..snap(&k(1), 1, 100) };
        assert!(!held(d.path(), &s, Some(50)), "no socket");
        let _l = holder_socket(d.path());
        assert!(held(d.path(), &s, Some(50)));
        assert!(held(d.path(), &s, None), "boot time unknown");
        assert!(!held(d.path(), &s, Some(101)), "saved before this boot: that pid is another process now");
        assert!(!held(d.path(), &Snapshot { pid: None, ..s.clone() }, Some(50)), "an old snapshot without a pid");
        assert!(!held(d.path(), &Snapshot { end: Some(End::default()), ..s.clone() }, Some(50)), "it ended: another has the pid now");
        let mut c = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        let dead = c.id();
        c.wait().unwrap();
        assert!(!held(d.path(), &Snapshot { pid: Some(dead), ..s.clone() }, Some(50)), "a dead pid");
    }

    #[cfg(unix)]
    #[test]
    fn a_held_key_is_neither_pruned_nor_offered() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let _l = holder_socket(d.path());
        let now = 100 * DAY;
        // Busy, so not in `live`: older than 30 days and the oldest of 51.
        let busy = Snapshot { pid: Some(std::process::id()), ..snap(&k(0), 1, now - 40 * DAY) };
        write(d.path(), &busy).unwrap();
        for i in 1..=50 {
            write(d.path(), &snap(&k(i), i, now - i)).unwrap();
        }
        let got = restorable(d.path(), &HashSet::new(), Some(1), now);
        assert_eq!(got.len(), 50);
        assert!(got.iter().all(|s| s.key != k(0)), "not offered");
        assert_eq!(read(d.path(), &k(0)), Some(busy), "not pruned");
    }

    #[test]
    fn restorable_excludes_live_keys() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), &snap(&k(1), 1, 100)).unwrap();
        write(d.path(), &snap(&k(2), 2, 100)).unwrap();
        let live: HashSet<String> = [k(1)].into();
        let got = restorable(d.path(), &live, None, 200);
        assert_eq!(got.iter().map(|s| s.key.clone()).collect::<Vec<_>>(), vec![k(2)]);
        assert!(path(d.path(), &k(1)).exists());
    }

    #[test]
    fn prune_never_touches_live_keys() {
        let d = tempfile::tempdir().unwrap();
        let now = 100 * DAY;
        write(d.path(), &snap(&k(1), 1, now - 40 * DAY)).unwrap();
        let live: HashSet<String> = [k(1)].into();
        assert!(restorable(d.path(), &live, None, now).is_empty());
        assert!(path(d.path(), &k(1)).exists());
    }

    #[test]
    fn restorable_sorted_by_started() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), &snap(&k(1), 30, 100)).unwrap();
        write(d.path(), &snap(&k(2), 10, 100)).unwrap();
        write(d.path(), &snap(&k(3), 20, 100)).unwrap();
        let got: Vec<u64> = restorable(d.path(), &HashSet::new(), None, 200).iter().map(|s| s.started).collect();
        assert_eq!(got, vec![10, 20, 30]);
    }

    #[test]
    fn junk_files_removed() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("saved")).unwrap();
        std::fs::write(d.path().join("saved/notakey.json"), "{}").unwrap();
        std::fs::write(path(d.path(), &k(1)), "{").unwrap();
        assert!(restorable(d.path(), &HashSet::new(), None, 200).is_empty());
        assert_eq!(std::fs::read_dir(d.path().join("saved")).unwrap().count(), 0);
    }

    #[test]
    fn key_ok_rejects_paths() {
        assert!(key_ok("0123456789abcdef") && key_ok("1796734500T0A"));
        for b in ["../x", "../../etc", "1796734500t0a", "ABCDEF0123456789", "0123456789abcde", "0123456789abcdeg"] {
            assert!(!key_ok(b), "{b}");
        }
    }

    #[test]
    fn boot_time_is_in_the_past() {
        let t = boot_time().unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!(t > 1_000_000_000 && t <= now);
    }
}
