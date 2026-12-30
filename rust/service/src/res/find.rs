//! A file or folder a session named in what it said (rt-doc-open): the round table makes the paths in a Host's answers
//! links, and the owner taps one there, on any device. `find` is this device's answer for one of its own sessions: whether
//! it was said there, what it is here, and then it is on the session's list as one found on its screen, which a person's
//! `res_get` opens as a tap on the screen does. Asked by another device (`Op::ResFind`), by `rapp view --from` and by the
//! app (`res_find`), all of them the owner's.

use super::check::{denied, lexical, nearest, Refuse};
use super::grants::{Grant, How};
use super::local::{alive, fit, fit_dir, here, in_turn, now_ms, user_home};
use super::screen::{pick, resolve, starts, HISTORY_LINES, LOOK_WAIT};
use crate::chat::{fetch, turns};
use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_net::res_addr::plain_drive;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::time::{timeout_at, Instant};

/// The longest written path taken.
const MAX_WRITTEN: usize = 4096;

/// What `written` (as the person saw it) is in session `term` of this device: `{"ok":true,"path","addr","dir"?}`, and on the
/// session's list; or the refusal. It must be said there first: in an answer of the session's program, or a line of the
/// owner's to it, in its timeline as `rapp chat log` reads it (this terminal and, for the Host, its earlier ones); or on its
/// screen or in its history, as a tap on the terminal is checked; or be on its list already. Only then is it looked for: an
/// absolute one, one from `~/` (this device's home), a relative one in the session's directories as on its screen
/// (`screen::starts`). The rules of `res/check.rs` hold as for anything on a list.
pub async fn find(state: &Arc<State>, term: &str, written: &str) -> Value {
    let (data, device) = match here(state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let Ok(home) = user_home() else { return err("not supported") };
    let Some(asked) = cleaned(written) else { return err("bad path") };
    if let Err(r) = alive(state, term).await {
        return r;
    }
    let until = Instant::now() + LOOK_WAIT;
    let req = json!({"op": "paths", "term": term, "lines": HISTORY_LINES, "name": name_of(&asked)});
    let r = timeout_at(until, crate::term::local(state, &req, LOOK_WAIT)).await.unwrap_or_default();
    let same = |w: &str| one_path(w, &asked, cfg!(windows));
    let on_screen = r["ok"] == true && r["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).any(same);
    // Newer workers say every directory a relative path may be written from; an older one only the program's.
    let dirs: Vec<PathBuf> = match r["cwds"].as_array() {
        Some(d) => d.iter().filter_map(Value::as_str).map(PathBuf::from).collect(),
        None => r["cwd"].as_str().map(PathBuf::from).into_iter().collect(),
    };
    let host = crate::host::settings::host_dir(state);
    let what = asked.clone();
    let work = move || {
        let starts = starts(&dirs, &home, host.as_deref());
        let Some(path) = pick(&what, &starts, &home) else {
            // Where a denied place's file would be is not told either.
            let would = resolve(&what, starts.first().map(PathBuf::as_path), &home);
            return Err(match would {
                Some(p) if denied(&nearest(&lexical(&p)), &home, &data) => Refuse::Denied.as_str(),
                _ => Refuse::Gone.as_str(),
            });
        };
        match fit(&path, &home, &data) {
            Err("not a file") => fit_dir(&path, &home, &data).map(|p| (p, true)),
            f => f.map(|(p, _)| (p, false)),
        }
        .map_err(|why| if why == "no file" { Refuse::Gone.as_str() } else { why })
    };
    let Some(found) = in_turn(Instant::now() + LOOK_WAIT, state.res.turns(term).screen, work).await else {
        return err("the disk did not answer");
    };
    let listed = |p: &Path| state.res.list(term).iter().any(|g| g.path == p);
    // As it was written (`\\?\C:\…` too), or as it is cleaned.
    let forms = [written.trim(), asked.as_str()];
    let said = on_screen || found.as_ref().is_ok_and(|(p, _)| listed(p)) || said_in(state, term, &forms).await;
    if !said {
        return err(Refuse::NotHandedOver.as_str());
    }
    let (path, dir) = match found {
        Ok(f) => f,
        Err(why) => return err(why),
    };
    state.res.add(term, Grant { path: path.clone(), how: How::Screen, by: term.into(), at: now_ms(), seen: Some(asked), ok: false, dir, opened: false });
    let text = path.to_string_lossy();
    let mut r = ok(json!({"path": text, "addr": rapp_net::res_addr::format(&device, term, &text)}));
    if dir {
        r["dir"] = json!(true);
    }
    r
}

/// How long another device has for `res_find`: its own wait for the disk and the terminal, and the way to it.
const FIND_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// [`find`] in session `term` of the device `device` (this one, or another one asked with `Op::ResFind`): its answer, or
/// why it could not be asked as the error (`offline`, `old version`, …).
pub async fn on(state: &Arc<State>, device: &str, term: &str, written: &str) -> Value {
    if crate::sink::own_id(state).is_some_and(|me| me == device) {
        return find(state, term, written).await;
    }
    let op = rapp_net::msg::Op::ResFind { term: term.to_string(), path: written.to_string() };
    match tokio::time::timeout(FIND_WAIT, crate::pipe::request(state, device, &op)).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => err(&super::fetch::unasked(e)),
        Err(_) => err("offline"),
    }
}

/// IPC `res_find` `{"device","term","path"}` (the app; the owner's only): [`on`].
pub async fn ask(state: &Arc<State>, cmd: &Value) -> Value {
    match (cmd["device"].as_str(), cmd["term"].as_str(), cmd["path"].as_str()) {
        (Some(d), Some(t), Some(p)) if rapp_net::crypto::is_valid_id(d) => on(state, d, &rapp_term::key::stored_id(t), p).await,
        _ => err("usage"),
    }
}

/// `written` as a path: trimmed, a `file://` address as its path, a Windows drive without the `\\?\` that following links puts
/// before it; none when it is empty, too long or has a control character.
fn cleaned(written: &str) -> Option<String> {
    let w = written.trim();
    if w.is_empty() || w.len() > MAX_WRITTEN || w.chars().any(char::is_control) {
        return None;
    }
    let w = match w.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("file://")) {
        true => crate::view::file_url_path(w).ok()?,
        false => w.to_string(),
    };
    Some(plain_drive(&w).to_string())
}

/// The last name of `written`, which the terminal looks for in its history: after a `/` or a `\\`, as a path of any system
/// is written.
fn name_of(written: &str) -> &str {
    let sep = |c: char| c == '/' || c == '\\';
    written.trim_end_matches(sep).rsplit(sep).next().unwrap_or(written)
}

/// Whether `a` and `b` are written as one path: without the `\\?\` before a drive and a separator at the end; on Windows
/// (`windows`) `/` and `\` are one there, and so are a drive letter's two cases. Elsewhere `\` is a character of a name.
fn one_path(a: &str, b: &str, windows: bool) -> bool {
    let end = |c: char| c == '/' || (windows && c == '\\');
    let (a, b) = (plain_drive(a).trim_end_matches(end), plain_drive(b).trim_end_matches(end));
    if !windows {
        return a == b;
    }
    let drive = drive_at(a);
    a.len() == b.len() && a.bytes().zip(b.bytes()).enumerate().all(|(i, (x, y))| x == y || (slash(x) && slash(y)) || (drive == Some(i) && x.eq_ignore_ascii_case(&y)))
}

/// `/` or `\`.
fn slash(b: u8) -> bool {
    b == b'/' || b == b'\\'
}

/// Where the drive letter of `w` is, when it starts with one (`C:\…`, `C:/…`), also after a `\\?\`.
fn drive_at(w: &str) -> Option<usize> {
    let b = w.as_bytes();
    let at = if b.len() >= 4 && b[..4].iter().zip(br"\\?\").all(|(x, y)| x == y || (slash(*x) && slash(*y))) { 4 } else { 0 };
    matches!(b.get(at..at + 3), Some([d, b':', s]) if d.is_ascii_alphabetic() && slash(*s)).then_some(at)
}

/// Whether one of `forms` is said in session `term`'s timeline, as `rapp chat log` reads it: its end, and for this device's
/// Host the ends of its earlier terminals.
async fn said_in(state: &Arc<State>, term: &str, forms: &[&str]) -> bool {
    let me = fetch::Dev { id: crate::sink::own_id(state).unwrap_or_default(), name: String::new(), local: true };
    let mut keys = vec![term.to_string()];
    if let Ok(Some(row)) = fetch::host_of(state, &me).await {
        if let (Some(name), true) = (row["name"].as_str(), row["id"] == term) {
            keys.extend(fetch::ended_hosts(state, &me, name).await);
        }
    }
    for k in keys {
        let Ok(t) = fetch::tail(state, &me, &k, fetch::TAIL).await else { continue };
        if turns::rows(k.trim_start_matches("term:pty:"), &t.lines).iter().any(|r| forms.iter().any(|f| says(r, f, cfg!(windows)))) {
            return true;
        }
    }
    false
}

/// Whether the row says `asked`: the program's answer, or the owner's own line. Not a line another terminal sent (another
/// Host's, a crew member's): what it names is not the session's to show. `windows`: as [`mentions_on`].
fn says(row: &turns::Row, asked: &str, windows: bool) -> bool {
    let turns::Row::Turn(t) = row else { return false };
    let m = |text: &str| mentions_on(text, asked, windows);
    t.answer.as_ref().is_some_and(|a| m(&a.text)) || (t.who.is_me() && t.text.as_deref().is_some_and(m))
}

/// [`mentions`] as a path of this system is written: on Windows (`windows`) `C:\w\a.md`, `C:/w/a.md`, `c:\w/a.md` are one
/// file, so `/` and `\` are one in both, and so are the two cases of the drive letter `w` starts with. Elsewhere `\` is a
/// character of a name and `w` is looked for as it is.
fn mentions_on(text: &str, w: &str, windows: bool) -> bool {
    if !windows {
        return mentions(text, w);
    }
    // One byte for another: where `w` is in the one, it is in the other.
    let (text, w) = (text.replace('\\', "/"), w.replace('\\', "/"));
    let Some(at) = drive_at(&w) else { return mentions(&text, &w) };
    let d = w.as_bytes()[at] as char;
    let other = format!("{}{}{}", &w[..at], if d.is_ascii_uppercase() { d.to_ascii_lowercase() } else { d.to_ascii_uppercase() }, &w[at + 1..]);
    mentions(&text, &w) || mentions(&text, &other)
}

/// Whether `w` is in `text` as a path of its own: not a piece of a longer one (`a.md` of `/x/a.md` or of `a.md.bak`). A
/// full stop, a comma and the like may follow it, as they end a sentence.
pub(crate) fn mentions(text: &str, w: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '\\' | '_' | '-' | '~' | '.');
    !w.is_empty()
        && text.match_indices(w).any(|(i, _)| {
            let before = text[..i].chars().next_back();
            let rest = text[i + w.len()..].trim_start_matches(|c: char| ".,;:!?".contains(c));
            !before.is_some_and(part) && !rest.chars().next().is_some_and(part)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_said_on_its_own() {
        for (text, w, yes) in [
            ("见 docs/周报.md。", "docs/周报.md", true),
            ("写在 /x/a.md.", "/x/a.md", true),
            ("写在 /x/a.md, 还有", "/x/a.md", true),
            ("(stat/x.md)", "stat/x.md", true),
            ("「~/notes/a b.md」", "~/notes/a b.md", true),
            ("C:\\w\\a.md 里", "C:\\w\\a.md", true),
            ("/x/a.md", "a.md", false),
            // What following links puts before a drive of Windows: the path is the whole of it, not what follows.
            ("见 \\\\?\\C:\\w\\a.md", "C:\\w\\a.md", false),
            ("见 \\\\?\\C:\\w\\a.md", "\\\\?\\C:\\w\\a.md", true),
            ("x/a.md", "a.md", false),
            ("a.md.bak", "a.md", false),
            ("/x/a.mdx", "/x/a.md", false),
            ("nothing", "a.md", false),
            ("a.md", "", false),
        ] {
            assert_eq!(mentions(text, w), yes, "{text:?} {w:?}");
        }
    }

    /// On Windows a path is said with either separator and either case of its drive (rt-doc-open-win); elsewhere as it is.
    #[test]
    fn a_path_said_as_windows_writes_it() {
        for (text, w, win, other) in [
            ("写在 C:/w/a.md 了", r"C:\w\a.md", true, false),
            (r"写在 C:\w\a.md 了", "C:/w/a.md", true, false),
            (r"写在 c:\w/a.md。", r"C:\w\a.md", true, false),
            (r"写在 C:\w\a.md", r"c:\w\a.md", true, false),
            (r"见 \\?\C:\w\a.md", r"\\?\c:/w/a.md", true, false),
            (r"写在 C:\w\a.md", r"C:\w\a.md", true, true),
            // The rule of a piece holds: not a part of a longer one, nor what follows `\\?\`.
            ("写在 C:/w/a.md", r"w\a.md", false, false),
            (r"见 \\?\C:\w\a.md", "C:/w/a.md", false, false),
            ("写在 C:/w/a.md.bak", r"C:\w\a.md", false, false),
            // Another file, another drive, another case of a name: not it.
            ("写在 C:/w/b.md", r"C:\w\a.md", false, false),
            ("写在 D:/w/a.md", r"C:\w\a.md", false, false),
            ("写在 C:/W/a.md", r"C:\w\a.md", false, false),
            // A relative one too.
            ("见 docs/a.md", r"docs\a.md", true, false),
            // A `\` of a Mac or Linux is a character of a name.
            ("见 /x/a\\b.md", "/x/a/b.md", true, false),
        ] {
            assert_eq!((mentions_on(text, w, true), mentions_on(text, w, false)), (win, other), "{text:?} {w:?}");
        }
        for (a, b, win, other) in [
            (r"C:\w\a.md", "c:/w/a.md", true, false),
            (r"\\?\C:\w\out\", "C:/w/out", true, false),
            ("./a.md", "./a.md", true, true),
            (r"C:\w\a.md", "C:/w/b.md", false, false),
            (r"C:\W\a.md", "C:/w/a.md", false, false),
            ("/x/a\\b.md", "/x/a/b.md", true, false),
        ] {
            assert_eq!((one_path(a, b, true), one_path(a, b, false)), (win, other), "{a:?} {b:?}");
        }
        assert_eq!((drive_at(r"C:\w"), drive_at(r"\\?\d:/w"), drive_at("C:"), drive_at("/x"), drive_at("1:/x")), (Some(0), Some(4), None, None, None));
    }

    #[test]
    fn what_is_written_is_cleaned() {
        assert_eq!(cleaned("  docs/a.md "), Some("docs/a.md".into()));
        assert_eq!(cleaned("\\\\?\\C:\\w\\a.md"), Some("C:\\w\\a.md".into()));
        assert_eq!(cleaned("file:///x/a%20b.md"), Some("/x/a b.md".into()));
        assert_eq!(cleaned("a\nb"), None);
        assert_eq!(cleaned(""), None);
        assert_eq!(cleaned(&"a".repeat(MAX_WRITTEN + 1)), None);
        assert_eq!((name_of("docs/a.md"), name_of("C:\\w\\a.md"), name_of("out/"), name_of("a.md")), ("a.md", "a.md", "out", "a.md"));
    }
}
