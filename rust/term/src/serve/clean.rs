//! Closing the empty terminals at once (term-clean spec): which are empty (§4), who may close them (§5), what is noted so
//! that it can be undone (§6), and the `clean` and `clean_undo` requests.

use super::pty_id;
use crate::pty::local::Status;
use crate::pty::saved::Snapshot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How long a terminal must have had no output and no input to count as empty, in seconds (spec §4.1 ⑥): one just
/// opened, or just used, stays.
pub(crate) const QUIET: u64 = 180;

/// Why a terminal counts as empty.
pub(crate) mod why {
    /// Only a shell; nothing ever ran in it.
    pub const IDLE: &str = "idle";
    /// What ran has exited; only the shell is left.
    pub const DONE: &str = "done";
    /// Cut off, and offered in the restore list.
    pub const SAVED: &str = "saved";
}

/// An empty terminal, as a list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub key: String,
    pub id: String,
    pub name: String,
    pub why: &'static str,
}

/// What [`empty_live`] and [`empty_saved`] look at besides the terminals: this device's id, the Host's terminal and its
/// name, the terminal the command was run in, and which terminals stay, are handed to the Host, or have a card of rApp's.
pub(crate) struct Ctx<'a> {
    pub here: Option<&'a str>,
    pub host: Option<&'a str>,
    pub host_name: Option<&'a str>,
    pub caller: Option<&'a str>,
    pub kept: &'a dyn Fn(&str) -> bool,
    pub adopted: &'a dyn Fn(&str) -> bool,
    pub carded: &'a dyn Fn(&str) -> bool,
    /// The Unix second.
    pub now: u64,
}

impl Ctx<'_> {
    /// Whether the terminal `id` is never cleaned, whatever it shows: one that stays, one handed to the Host, the Host's own,
    /// and the caller.
    fn spared(&self, id: &str) -> bool {
        (self.kept)(id) || (self.adopted)(id) || self.host == Some(id) || self.caller == Some(id)
    }
}

/// Of the live terminals `live`, those that are empty (spec §4.1, §4.3), in their order.
pub(crate) fn empty_live(live: &[Status], cx: &Ctx) -> Vec<Found> {
    live.iter().filter_map(|s| Some(found(s, why_empty(s, live, cx)?))).collect()
}

fn found(s: &Status, why: &'static str) -> Found {
    Found { key: s.key.clone().unwrap_or_default(), id: pty_id(s), name: s.name.clone(), why }
}

/// Why `s` is empty; none when it is not.
fn why_empty(s: &Status, live: &[Status], cx: &Ctx) -> Option<&'static str> {
    let id = pty_id(s);
    // One of an old run cannot be ended, nor told apart.
    if s.key.is_none() || !s.new_holder() || cx.spared(&id) || (cx.carded)(&id) {
        return None;
    }
    let why = match s.st()?.state.as_str() {
        "idle" => why::IDLE,
        "done" => why::DONE,
        _ => return None,
    };
    let own_shell = s.shell == Some(true) && s.fg.as_deref().is_some_and(crate::pty::holder::is_shell);
    if !own_shell || s.prompt() == Some(false) || s.need.is_some() || s.viewers > 0 {
        return None;
    }
    let input = s.input.max(s.typed.unwrap_or(0));
    if cx.now.saturating_sub(s.activity.max(input)) < QUIET {
        return None;
    }
    if let Some(by) = s.by() {
        // Another device's: whether that one still lives cannot be told here.
        let far = cx.here.is_none_or(|h| h != by.dev);
        let opener_lives = live.iter().any(|o| pty_id(o) == by.term);
        let hosts = cx.host == Some(by.term.as_str()) || cx.host_name == Some(by.name.as_str());
        if far || opener_lives || hosts {
            return None;
        }
    }
    Some(why)
}

/// Of the terminals offered in the restore list, `saved`, those to take out of it (spec §4.2): not one that stays or is handed
/// to the Host, nor one being restored (`starting`).
pub(crate) fn empty_saved(saved: &[Snapshot], starting: &dyn Fn(&str) -> bool, cx: &Ctx) -> Vec<Found> {
    saved
        .iter()
        .filter(|s| s.restorable() && !starting(&s.key))
        .filter(|s| {
            let id = super::commands::id_of(&s.key);
            !(cx.kept)(&id) && !(cx.adopted)(&id)
        })
        .map(|s| Found { key: s.key.clone(), id: super::commands::id_of(&s.key), name: s.name.clone(), why: why::SAVED })
        .collect()
}

/// What a clean did to a terminal, as [`Book`] keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum How {
    /// A live one was ended.
    Closed,
    /// One in the restore list was taken out of it.
    Forgot,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Noted {
    how: How,
    at: u64,
}

/// The terminals a clean closed or took out of the restore list, by key (`term/cleaned.json`): only these can be undone
/// (spec §6). Those of the last 30 days, at most 500. Only which keys: the records themselves stay where they are.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Book(BTreeMap<String, Noted>);

/// How long, and how many, [`Book`] keeps.
const BOOK_DAYS: u64 = 30;
const BOOK_MAX: usize = 500;
const BOOK_FILE: &str = "cleaned.json";

impl Book {
    fn path(dir: &Path) -> PathBuf {
        dir.join(BOOK_FILE)
    }

    /// The book in the `term` directory `dir`; an empty one when there is none, or it cannot be read.
    pub(crate) fn load(dir: &Path) -> Book {
        let read = std::fs::read(Self::path(dir)).ok().and_then(|b| serde_json::from_slice::<BTreeMap<String, Noted>>(&b).ok());
        Book(read.unwrap_or_default())
    }

    /// Writes it, in one step (a whole file or the one before), for this user only.
    pub(crate) fn save(&self, dir: &Path) -> std::io::Result<()> {
        let text = serde_json::to_vec(&self.0).map_err(std::io::Error::other)?;
        let tmp = dir.join(format!(".{BOOK_FILE}.{}", std::process::id()));
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        std::io::Write::write_all(&mut open.open(&tmp)?, &text)?;
        std::fs::rename(&tmp, Self::path(dir)).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Notes that a clean did `how` to `key` at `now`; the oldest go past 30 days and past 500.
    pub(crate) fn note(&mut self, key: &str, how: How, now: u64) {
        self.0.insert(key.to_string(), Noted { how, at: now });
        self.0.retain(|_, n| now.saturating_sub(n.at) <= BOOK_DAYS * 86_400);
        while self.0.len() > BOOK_MAX {
            let Some(oldest) = self.0.iter().min_by_key(|(k, n)| (n.at, (*k).clone())).map(|(k, _)| k.clone()) else { break };
            self.0.remove(&oldest);
        }
    }

    /// What a clean did to `key`; none when it did nothing it can undo.
    pub(crate) fn get(&self, key: &str) -> Option<How> {
        self.0.get(key).map(|n| n.how)
    }

    /// `key` is undone.
    pub(crate) fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn the_book_keeps_30_days_and_500() {
        let d = tempfile::tempdir().unwrap();
        let mut b = Book::default();
        b.note("old", How::Forgot, NOW - 31 * 86_400);
        b.note("a", How::Closed, NOW - 30 * 86_400);
        assert_eq!((b.get("old"), b.get("a")), (Some(How::Forgot), Some(How::Closed)));
        b.note("b", How::Forgot, NOW);
        assert_eq!((b.get("old"), b.get("a"), b.get("b")), (None, Some(How::Closed), Some(How::Forgot)));
        for n in 0..BOOK_MAX {
            b.note(&format!("k{n:03}"), How::Closed, NOW + n as u64);
        }
        assert_eq!((b.0.len(), b.get("a"), b.get("b"), b.get("k000")), (BOOK_MAX, None, None, Some(How::Closed)));
        b.save(d.path()).unwrap();
        let again = Book::load(d.path());
        assert_eq!(again, b);
        b.forget("k000");
        assert_eq!(b.get("k000"), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(d.path().join(BOOK_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_bad_book_is_an_empty_one() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Book::load(d.path()), Book::default());
        std::fs::write(d.path().join(BOOK_FILE), "{not json").unwrap();
        assert_eq!(Book::load(d.path()), Book::default());
        std::fs::write(d.path().join(BOOK_FILE), r#"{"a":{"how":"lost","at":1}}"#).unwrap();
        assert_eq!(Book::load(d.path()), Book::default());
    }

    const NOW: u64 = 1_800_000_000;
    const HERE: &str = "123456789";

    fn status(key: &str, more: Value) -> Status {
        let mut v = json!({"v": 2, "name": key, "command": "zsh -l", "cols": 80, "rows": 24, "activity": NOW - 600, "viewers": 0,
            "pid": 7, "key": key, "say": true, "prompt": true, "shell": true, "fg": "zsh", "input": NOW - 600,
            "st": {"state": "idle", "seq": 1}});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        serde_json::from_value(v).unwrap()
    }

    fn id(key: &str) -> String {
        format!("term:pty:{key}")
    }

    fn no(_: &str) -> bool {
        false
    }

    fn cx<'a>(kept: &'a dyn Fn(&str) -> bool, adopted: &'a dyn Fn(&str) -> bool, carded: &'a dyn Fn(&str) -> bool) -> Ctx<'a> {
        Ctx { here: Some(HERE), host: None, host_name: None, caller: None, kept, adopted, carded, now: NOW }
    }

    fn keys(f: &[Found]) -> Vec<&str> {
        f.iter().map(|f| f.key.as_str()).collect()
    }

    #[test]
    fn an_idle_shell_and_an_exited_program_are_empty() {
        let live = [status("a", json!({})), status("b", json!({"st": {"state": "done", "seq": 4}}))];
        let got = empty_live(&live, &cx(&no, &no, &no));
        assert_eq!(got, [
            Found { key: "a".into(), id: id("a"), name: "a".into(), why: why::IDLE },
            Found { key: "b".into(), id: id("b"), name: "b".into(), why: why::DONE },
        ]);
    }

    #[test]
    fn an_ai_waiting_is_never_empty() {
        for prog in ["claude", "codex", "agy", "opencode", "dsh-tui", "gemini", "node"] {
            let s = status("a", json!({"st": {"state": "done", "seq": 4}, "fg": prog, "shell": false, "activity": 0, "input": 0}));
            assert_eq!(empty_live(&[s], &cx(&no, &no, &no)), [], "{prog}");
        }
        // A program in front, though the shell is said to be.
        let s = status("a", json!({"fg": "claude"}));
        assert_eq!(empty_live(&[s], &cx(&no, &no, &no)), []);
    }

    #[test]
    fn working_blocked_and_carded_are_not_empty() {
        for st in ["working", "blocked", "error"] {
            let s = status("a", json!({"st": {"state": st, "seq": 2}}));
            assert_eq!(empty_live(&[s], &cx(&no, &no, &no)), [], "{st}");
        }
        let carded = |t: &str| t == id("a");
        assert_eq!(empty_live(&[status("a", json!({}))], &cx(&no, &no, &carded)), []);
        assert_eq!(empty_live(&[status("a", json!({"need": "model"}))], &cx(&no, &no, &no)), []);
    }

    #[test]
    fn kept_adopted_host_and_caller_are_not_empty() {
        let live = [status("a", json!({})), status("b", json!({})), status("c", json!({})), status("d", json!({})), status("e", json!({}))];
        let kept = |t: &str| t == id("a");
        let adopted = |t: &str| t == id("b");
        let (host, caller) = (id("c"), id("d"));
        let mut c = cx(&kept, &adopted, &no);
        (c.host, c.caller) = (Some(host.as_str()), Some(caller.as_str()));
        assert_eq!(keys(&empty_live(&live, &c)), ["e"]);
    }

    #[test]
    fn a_crew_whose_opener_lives_is_not_empty() {
        let by = |dev: &str, key: &str, name: &str| json!({"by": {"dev": dev, "term": id(key), "name": name}});
        let host = id("h");
        let mut c = cx(&no, &no, &no);
        (c.host, c.host_name) = (Some(host.as_str()), Some("森·太一"));
        let live = [
            status("h", json!({"st": {"state": "working", "seq": 1}})),
            status("p", json!({"st": {"state": "working", "seq": 1}})),
            // Opened by the Host; by one that lives; by the Host before it was opened again; on another device; by one gone.
            status("k1", by(HERE, "h", "森·太一")),
            status("k2", by(HERE, "p", "boss")),
            status("k3", by(HERE, "old", "森·太一")),
            status("k4", by("987654321", "gone", "far")),
            status("k5", by(HERE, "gone", "boss")),
        ];
        assert_eq!(keys(&empty_live(&live, &c)), ["k5"]);
    }

    #[test]
    fn someone_viewing_is_not_empty() {
        assert_eq!(empty_live(&[status("a", json!({"viewers": 1}))], &cx(&no, &no, &no)), []);
    }

    #[test]
    fn a_half_typed_line_is_not_empty() {
        assert_eq!(empty_live(&[status("a", json!({"prompt": false}))], &cx(&no, &no, &no)), []);
        // An old holder does not say: its state does.
        assert_eq!(keys(&empty_live(&[status("a", json!({"prompt": null}))], &cx(&no, &no, &no))), ["a"]);
    }

    #[test]
    fn a_new_shell_waits_three_minutes() {
        let c = cx(&no, &no, &no);
        for (k, at) in [("activity", NOW - QUIET + 1), ("input", NOW - QUIET + 1), ("typed", NOW - QUIET + 1)] {
            assert_eq!(empty_live(&[status("a", json!({k: at}))], &c), [], "{k}");
        }
        let old = json!({"activity": NOW - QUIET - 1, "input": NOW - QUIET - 1, "typed": NOW - QUIET - 1});
        assert_eq!(keys(&empty_live(&[status("a", old)], &c)), ["a"]);
    }

    #[test]
    fn no_state_or_no_key_is_not_empty() {
        let c = cx(&no, &no, &no);
        for more in [json!({"st": null}), json!({"key": null}), json!({"say": false}), json!({"shell": false}), json!({"fg": null})] {
            assert_eq!(empty_live(&[status("a", more.clone())], &c), [], "{more}");
        }
    }

    #[test]
    fn saved_ones_but_kept_adopted_and_starting() {
        let snap = |key: &str, more: Value| {
            let mut v = json!({"v": 1, "key": key, "name": format!("n-{key}"), "shell": "/bin/zsh", "saved": NOW - 60});
            for (k, x) in more.as_object().unwrap() {
                v[k] = x.clone();
            }
            serde_json::from_value::<Snapshot>(v).unwrap()
        };
        let saved = [
            snap("1796734500T01", json!({})),
            snap("1796734500T02", json!({})),
            snap("1796734500T03", json!({})),
            snap("1796734500T04", json!({})),
            snap("1796734500T05", json!({"cleared": true})),
            snap("1796734500T06", json!({"end": {"how": "ended", "at": NOW}})),
        ];
        let kept = |t: &str| t == id("1796734500T02");
        let adopted = |t: &str| t == id("1796734500T03");
        let starting = |k: &str| k == "1796734500T04";
        let got = empty_saved(&saved, &starting, &cx(&kept, &adopted, &no));
        assert_eq!(got, [Found { key: "1796734500T01".into(), id: id("1796734500T01"), name: "n-1796734500T01".into(), why: why::SAVED }]);
    }
}
