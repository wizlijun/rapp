//! Putting a terminal away (`park`), to take it up again later: it ends like `end`, but is told as `parked`. A program that
//! names its conversations and rests at an empty prompt is first given a tag, `rapp-<key>`, that its conversation is taken up by.
//! Nothing is typed over what the user has begun; nor does it wait for long: then it is taken up as the last one there.

use super::reply;
use super::{convo, holder, input_box, resume, saved, Heard, Shared};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// How long the timeline's thread gets to have taken what it was told, for the handle to be up to date.
const SYNC_WAIT: Duration = Duration::from_millis(500);
/// After the tag is sent, the end waits for the screen to show it took, for so long without output, and for the program not to
/// be `working`...
const QUIET: Duration = Duration::from_millis(300);
/// ... but no longer than this, from when the tag is sent.
const SETTLE_MAX: Duration = Duration::from_secs(3);
/// Of a program that takes up only an id, its list of conversations is asked for the one the tag named, for so long at most
/// from when the screen showed it took: the whole of it stays within what `local::park` waits for an answer.
const LOOKUP_MAX: Duration = Duration::from_millis(1500);
/// Between two askings.
const LOOKUP_EVERY: Duration = Duration::from_millis(300);
/// The whole of a park, from when it began, that the lookup may not go past: `local::park` waits 6 s for the answer.
const PARK_MAX: Duration = Duration::from_secs(5);
/// Between the tag and its Enter. A program that reads key by key may take keys that come at once with an Enter among them for a
/// paste, whose Enter is a new line in its box (codex): the Enter comes on its own, as a person would press it.
const ENTER_GAP: Duration = Duration::from_millis(200);

/// What a tag is sent by: the terminal as it is at the moment.
pub struct Moment<'a> {
    /// The program that runs: what the shell's hook reported, else the one in front.
    pub prog: Option<&'a str>,
    /// Its state ([`super::st::St`]).
    pub state: Option<&'a str>,
    /// Somebody typed since it stopped.
    pub typed_since_stop: bool,
    /// Somebody typed since it last went to work: a draft typed while it worked is older than its stop.
    pub typed_since_working: bool,
    /// Whether its input box is on the screen with nothing in it; none when that cannot be told (all but Claude Code).
    pub box_empty: Option<bool>,
    /// What is typed is not shown: it may be a password.
    pub hides: bool,
    pub now: &'a convo::Now,
}

/// The line to send, `/rename rapp-<key>`, for the program to have its conversation tagged; none when nothing is to be sent:
/// it names none, does not rest at an empty prompt, or the conversation has a handle or a name of the user's already.
pub fn tag_now(m: &Moment, key: &str) -> Option<String> {
    let prog = m.prog?;
    let rename = resume::rename_of(prog)?;
    let at_rest = matches!(m.state, Some("idle" | "done" | "error"));
    // Only Claude Code's box can be read; of another one, that nobody typed since it stopped, nor since it last went to work
    // (a draft typed meanwhile is in the box still), has to do. A message typed and sent in the window came before the work.
    let box_ok = match (prog, m.box_empty) {
        ("claude", b) => b == Some(true),
        (_, Some(b)) => b,
        (_, None) => !m.typed_since_working,
    };
    // A handle of another program, that ran before, is none of this one's; nor is a name the user gave that one.
    let theirs = m.now.known.as_ref().is_some_and(|c| c.prog != prog);
    let free = theirs || m.now.known.is_none() && !m.now.no_tag;
    (at_rest && !m.typed_since_stop && box_ok && !m.hides && free).then(|| format!("{rename} rapp-{key}"))
}

/// Puts the terminal away, for whose command `by` it is (none for a person's). The answer is `{"ok":true}`, and then the
/// caller ends the run; or `{"error":"busy","state":…}`: the program works or asks (unless `force`), or it is being put away
/// already; or `{"error":"ended"}`: an `end` came while it waited, and it ends as that.
pub async fn park(shared: &Arc<Shared>, by: Option<crate::by::By>, force: bool) -> Value {
    let st = {
        let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
        let line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
        shared.st_told(&ps, &line)
    };
    let state = st.as_ref().map(|s| s.state.clone());
    let began = tokio::time::Instant::now();
    let busy = matches!(state.as_deref(), Some("working" | "blocked")) && !force;
    if busy || shared.parking.swap(true, Ordering::AcqRel) {
        return json!({ "error": "busy", "state": state });
    }
    if let Some(tap) = shared.tap.get() {
        tap.sync(SYNC_WAIT).await;
    }
    if let Some(known) = tag(shared, began + PARK_MAX).await {
        shared.convo.lock().unwrap_or_else(|e| e.into_inner()).known = known;
        shared.touch();
    }
    // The end takes the handle from here: the last snapshot may be from before the program ran, or was tagged. One of a program
    // that does not run any more is none.
    let prog = prog_now(shared, &shared.shell.lock().unwrap_or_else(|e| e.into_inner()));
    let mut now = shared.convo.lock().unwrap_or_else(|e| e.into_inner());
    if now.known.as_ref().is_some_and(|c| prog.as_deref() != Some(c.prog.as_str())) {
        now.known = None;
    }
    drop(now);
    // Whoever is first: an `end` that came while this waited ends it as `ended`.
    if shared.end_by.set(by).is_err() {
        return json!({ "error": "ended" });
    }
    shared.parked.store(true, Ordering::Release);
    json!({ "ok": true })
}

/// Gives the conversation its tag when [`tag_now`] says so, as a park and the start of a program do (boot-resume spec §4.1): none
/// when nothing was sent; else the handle it is to be taken up by, none when the program did not show it took (one not shown
/// is not trusted: it would not find a conversation by it). An id looked up in the program's list not past `until`.
pub(super) async fn tag(shared: &Arc<Shared>, until: tokio::time::Instant) -> Option<Option<saved::Convo>> {
    let mut rev = shared.rev.subscribe();
    rev.mark_unchanged();
    let end = tokio::time::Instant::now() + SETTLE_MAX;
    let sent = send_tag(shared)?;
    let took = press_enter(shared, sent.at).await && settle(shared, rev, &sent, end).await;
    // What the timeline's thread made of the tag is in before it is put right.
    if let Some(tap) = shared.tap.get() {
        tap.sync(SYNC_WAIT).await;
    }
    Some(if took { handle(shared, sent.convo, until).await } else { None })
}

/// [`Moment`] of the terminal now, given to `f`; none while a command pre-typed to be taken up again does not run yet.
pub(super) fn moment<T>(shared: &Shared, f: impl FnOnce(&Moment) -> T) -> Option<T> {
    let now = shared.convo.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    let st = shared.st_told(&ps, &line);
    let prog = line.pending.is_none().then(|| prog_now(shared, &line)).flatten()?;
    drop((ps, line));
    let box_empty = (prog == "claude").then(|| claude_box_empty(shared)).flatten();
    let m = Moment {
        prog: Some(&prog),
        state: st.as_ref().map(|s| s.state.as_str()),
        typed_since_stop: reply::typed_since(shared),
        typed_since_working: typed_since_working(shared),
        box_empty,
        hides: shared.hides_input(),
        now: &now,
    };
    Some(f(&m))
}

/// A tag that was typed, its Enter still to come.
struct Sent {
    /// The handle it is, once it took.
    convo: saved::Convo,
    /// The rows that showed it before ([`shows`]): they do not tell it took.
    before: Vec<String>,
    /// The command it was typed with (`/rename`).
    rename: &'static str,
    /// The `input_ms` it was typed at.
    at: u64,
}

/// Types the tag when [`tag_now`] says so, as `rapp term send` types a text (in a paste's brackets when the program asked for
/// them), without its Enter.
fn send_tag(shared: &Shared) -> Option<Sent> {
    let modes = shared.emu.lock().unwrap_or_else(|e| e.into_inner()).modes();
    let now = shared.convo.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // Both held until the bytes are queued, as in `reply::say`: what is looked at is what they go to.
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    let st = shared.st_told(&ps, &line);
    // A command pre-typed to be taken up again does not run yet: the tag would go behind it, to the shell.
    let prog = line.pending.is_none().then(|| prog_now(shared, &line)).flatten();
    let box_empty = (prog.as_deref() == Some("claude")).then(|| claude_box_empty(shared)).flatten();
    let m = Moment {
        prog: prog.as_deref(),
        state: st.as_ref().map(|s| s.state.as_str()),
        typed_since_stop: reply::typed_since(shared),
        typed_since_working: typed_since_working(shared),
        box_empty,
        hides: shared.hides_input(),
        now: &now,
    };
    let text = tag_now(&m, &shared.meta.key)?;
    // The program's own command for it, which [`tag_now`] typed.
    let rename = prog.as_deref().and_then(resume::rename_of)?;
    let value = text.strip_prefix(rename)?.strip_prefix(' ')?.to_string();
    let b = reply::bytes(Some(&text), false, &[], modes).ok()?;
    let before = shared.on_page(|p| shows(&p.text, &value, rename)).unwrap_or_default();
    shared.hear(&line, Heard::Text(&text));
    reply::send(shared, &mut line, b).ok()?;
    let at = shared.input_ms.load(Ordering::Relaxed);
    Some(Sent { convo: saved::Convo { prog: prog?, how: "tag".into(), value }, before, rename, at })
}

/// Presses Enter behind the tag typed at `at`, once [`ENTER_GAP`] is over; not when anybody typed since: that would go too.
/// Whether it did.
async fn press_enter(shared: &Shared, at: u64) -> bool {
    tokio::time::sleep(ENTER_GAP).await;
    let _ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    // Part of the text that was heard: no keys of its own.
    shared.input_ms.load(Ordering::Relaxed) == at && reply::send(shared, &mut line, b"\r".to_vec()).is_ok()
}

/// The rows of `screen` that show the tag `value`: not the one it was typed in, with `rename` before it.
fn shows(screen: &str, value: &str, rename: &str) -> Vec<String> {
    screen.lines().map(str::trim_end).filter(|r| r.contains(value) && !r.contains(rename)).map(String::from).collect()
}

/// Whether `screen` shows the tag of `sent` took: a row with it that was not there before it was typed (claude's `Session
/// renamed to: …`, the name in codex's status line).
fn took(sent: &Sent, screen: &str) -> bool {
    shows(screen, &sent.convo.value, sent.rename).iter().any(|r| !sent.before.contains(r))
}

/// What a tag that took is kept as: itself; of a program that takes up an id only, the id of the conversation of that name
/// in the program's own list ([`resume::list_of`]), asked as the terminal runs it: the same file, directory and environment
/// (where that cannot be read, this one's with the variables its command line set). None when it is not found there in time:
/// taken up as the last one there. Not past `until`.
async fn handle(shared: &Shared, tag: saved::Convo, until: tokio::time::Instant) -> Option<saved::Convo> {
    let Some(args) = resume::list_of(&tag.prog) else { return Some(tag) };
    let end = (tokio::time::Instant::now() + LOOKUP_MAX).min(until);
    // The program just answered, so it is in front; what was probed may be from before it started (once a second).
    super::holder::fresh_fg(shared);
    let pid = shared.fg.lock().unwrap_or_else(|e| e.into_inner()).pgrp?;
    let cwd = super::fg::cwd(pid);
    let exe = super::fg::program_path(pid, &tag.prog, cwd.as_deref())?;
    let env = super::fg::program_env(pid);
    let vars = shared.shell.lock().unwrap_or_else(|e| e.into_inner()).running.as_deref().map(resume::variables).unwrap_or_default();
    loop {
        let mut c = rapp_net::proc::tokio_command(&exe);
        match &env {
            Some(env) => c.env_clear().envs(env.iter().map(|(n, v)| (n, v))),
            None => c.envs(vars.iter().map(|(n, v)| (n, v))),
        };
        c.args(args).stdin(std::process::Stdio::null());
        c.stderr(std::process::Stdio::null()).kill_on_drop(true);
        if let Some(d) = &cwd {
            c.current_dir(d);
        }
        match tokio::time::timeout_at(end, c.output()).await {
            Ok(Ok(out)) => {
                if let Some(id) = resume::id_named(&String::from_utf8_lossy(&out.stdout), &tag.value) {
                    return Some(saved::Convo { prog: tag.prog, how: "id".into(), value: id });
                }
            }
            // It does not start: it will not.
            Ok(Err(_)) => return None,
            Err(_) => {}
        }
        if tokio::time::Instant::now() + LOOKUP_EVERY >= end {
            return None;
        }
        tokio::time::sleep(LOOKUP_EVERY).await;
    }
}

/// Whether somebody typed since the program last went to `working`; not when it never did.
fn typed_since_working(shared: &Shared) -> bool {
    let at = shared.working_ms.load(Ordering::Relaxed);
    at != 0 && shared.input_ms.load(Ordering::Relaxed) >= at
}

/// Which program the command is for, as the snapshot has it ([`holder::runs_now`]), for who has `shell` locked (`line`).
pub(super) fn prog_now(shared: &Shared, line: &super::shell::ShellState) -> Option<String> {
    holder::runs_now(line, &shared.fg.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Whether Claude Code's input box is on the screen with nothing in it; none while a redraw is under way.
fn claude_box_empty(shared: &Shared) -> Option<bool> {
    shared.on_page(|p| input_box::is_empty(&p.text, p.cx, p.cy))
}

/// Waits until the screen shows the tag of `sent` took ([`took`]), there was no output for `QUIET`, and the program is not
/// `working`; until `end` at most. Whether it took. `rev` is the output's.
async fn settle(shared: &Shared, mut rev: tokio::sync::watch::Receiver<u64>, sent: &Sent, end: tokio::time::Instant) -> bool {
    let took_now = || shared.on_page(|p| took(sent, &p.text)) == Some(true);
    loop {
        let quiet = (tokio::time::Instant::now() + QUIET).min(end);
        match tokio::time::timeout_at(quiet, rev.changed()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return took_now(),
            Err(_) if shared.st().is_none_or(|s| s.state != "working") && took_now() => return true,
            Err(_) => {}
        }
        if tokio::time::Instant::now() >= end {
            return took_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "1796734500T00";

    fn base(now: &convo::Now) -> Moment<'_> {
        Moment {
            prog: Some("claude"),
            state: Some("done"),
            typed_since_stop: false,
            typed_since_working: false,
            box_empty: Some(true),
            hides: false,
            now,
        }
    }

    #[test]
    fn tag_only_at_rest() {
        let none = convo::Now::default();
        assert_eq!(tag_now(&base(&none), KEY).as_deref(), Some("/rename rapp-1796734500T00"));
        for state in ["idle", "error"] {
            assert!(tag_now(&Moment { state: Some(state), ..base(&none) }, KEY).is_some(), "{state}");
        }
        // Each program is tagged by its own command for it.
        for prog in ["claude", "codex"] {
            let m = Moment { prog: Some(prog), box_empty: (prog == "claude").then_some(true), ..base(&none) };
            assert_eq!(tag_now(&m, KEY).zip(resume::rename_of(prog)).map(|(t, r)| t.starts_with(&format!("{r} "))), Some(true), "{prog}");
        }
        // Codex has no box that can be read: nobody typed since it stopped has to do.
        let codex = Moment { prog: Some("codex"), box_empty: None, ..base(&none) };
        assert_eq!(tag_now(&codex, KEY).as_deref(), Some("/rename rapp-1796734500T00"));
        // A draft typed while it worked: codex's box cannot be read, so it is taken to be there still. Claude's box is read.
        assert_eq!(tag_now(&Moment { typed_since_working: true, ..codex }, KEY), None);
        assert!(tag_now(&Moment { typed_since_working: true, ..base(&none) }, KEY).is_some());

        let id = convo::Now { known: Some(saved::Convo { prog: "claude".into(), how: "id".into(), value: "u".into() }), no_tag: false };
        let tag = convo::Now { known: Some(saved::Convo { prog: "claude".into(), how: "tag".into(), value: "mine".into() }), no_tag: true };
        let named = convo::Now { known: None, no_tag: true };
        for (what, m) in [
            ("working", Moment { state: Some("working"), ..base(&none) }),
            ("blocked", Moment { state: Some("blocked"), ..base(&none) }),
            ("no state", Moment { state: None, ..base(&none) }),
            ("typed", Moment { typed_since_stop: true, ..base(&none) }),
            ("a draft in the box", Moment { box_empty: Some(false), ..base(&none) }),
            ("claude's box not known", Moment { box_empty: None, ..base(&none) }),
            ("a password", Moment { hides: true, ..base(&none) }),
            ("an id", base(&id)),
            ("a tag", base(&tag)),
            ("named by the user", base(&named)),
            ("opencode", Moment { prog: Some("opencode"), ..base(&none) }),
            ("npm", Moment { prog: Some("npm"), ..base(&none) }),
            ("no program", Moment { prog: None, ..base(&none) }),
        ] {
            assert_eq!(tag_now(&m, KEY), None, "{what}");
        }
        // What another program that ran before left is none of this one's: neither its handle nor the name given to it.
        let codex = |now| Moment { prog: Some("codex"), box_empty: None, ..base(now) };
        for (what, now) in [("an id", &id), ("a tag", &tag)] {
            assert_eq!(tag_now(&codex(now), KEY).as_deref(), Some("/rename rapp-1796734500T00"), "{what}");
        }
    }

    /// 验收第 1 条: only a row that shows the name, and was not there before it was typed, tells it took.
    #[test]
    fn a_tag_took_when_a_new_row_shows_it() {
        let tag = format!("rapp-{KEY}");
        let screen = |rows: &[&str]| rows.join("\n");
        let sent = |before: &str| Sent {
            convo: saved::Convo { prog: "codex".into(), how: "tag".into(), value: tag.clone() },
            before: shows(before, &tag, "/rename"),
            rename: "/rename",
            at: 0,
        };
        let shell = format!("% codex resume {tag} -a on-request");
        let s = sent(&screen(&[&shell, "› "]));
        // Typed, its Enter taken for a new line: no.
        assert!(!took(&s, &screen(&[&shell, &format!("› /rename {tag}"), "  "])));
        // What was there before tells nothing.
        assert!(!took(&s, &screen(&[&shell, "› "])));
        // Claude's answer, codex's status line.
        assert!(took(&s, &screen(&[&shell, &format!("❯ /rename {tag}"), &format!("  ⎿  Session renamed to: {tag}")])));
        assert!(took(&s, &screen(&[&shell, "› ", &format!("  gpt-6-luna · 100% left · {tag}  ")])));
        // Another key that only begins like it is not it.
        assert!(!took(&sent(""), &format!("renamed to rapp-{}", &KEY[..8])));
    }

    #[test]
    fn a_draft_typed_while_it_works_is_typed_since_working() {
        let (sh, _rx) = reply::tests::shared();
        let ps = |state: &str, seq: u64| serde_json::from_value::<super::super::ps::Ps>(json!({"state": state, "seq": seq})).unwrap();
        // A message typed and sent in the window, then the work it started.
        sh.note_input();
        assert!(!typed_since_working(&sh), "never worked");
        sh.set_ps(Some(ps("working", 1)));
        assert!(!typed_since_working(&sh));
        // A draft while it works; it stops later, so its stop is newer than the draft. (Its work began a millisecond after the
        // message at the least.)
        std::thread::sleep(std::time::Duration::from_millis(3));
        sh.note_input();
        sh.set_ps(Some(ps("done", 2)));
        assert!(!reply::typed_since(&sh));
        assert!(typed_since_working(&sh));
        // The next message sent starts the next work: nothing is typed since that.
        std::thread::sleep(std::time::Duration::from_millis(3));
        sh.note_input();
        sh.set_ps(Some(ps("working", 3)));
        sh.set_ps(Some(ps("done", 4)));
        assert!(!typed_since_working(&sh));
    }

    #[test]
    fn claude_box_empty_reads_the_screen() {
        let (sh, _rx) = reply::tests::shared();
        let rule = "─".repeat(30);
        let show = |rows: &[&str], cx: u16| {
            let mut e = sh.emu.lock().unwrap();
            e.feed(b"\x1b[2J\x1b[H");
            e.feed(rows.join("\r\n").as_bytes());
            e.feed(format!("\x1b[2;{}H", cx + 1).as_bytes());
        };
        show(&[&rule, "❯ ", &rule], 2);
        assert_eq!(claude_box_empty(&sh), Some(true));
        // A draft: no tag goes behind it.
        show(&[&rule, "❯ half a line", &rule], 13);
        assert_eq!(claude_box_empty(&sh), Some(false));
        let none = convo::Now::default();
        let m = Moment { box_empty: claude_box_empty(&sh), ..base(&none) };
        assert_eq!(tag_now(&m, KEY), None);
    }
}
