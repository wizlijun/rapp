//! 开机接回 (boot-resume spec): which terminals that the machine took away when it went down come back once it is up again.
//! The list is made once for each start of the machine, at the first look of a serve started after it, and kept in
//! `boot.json` beside the snapshots, so that a serve started again later in the same run of the machine does not make it again.
//! The Host terminals marked here are kept in `hosts.json`: the ones a Host opened are told by them after a restart.

use crate::pty::saved::Snapshot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Seconds before the moment the machine went down within which a terminal ended by a signal went with it (spec §3.1): a window
/// a person closed earlier stays away.
pub const SPREAD: u64 = 180;
/// The crew and the owner's terminals come back only when they were taken away within this many seconds (spec §3.2).
pub const DAY: u64 = 86_400;
/// At most so many of the crew and the owner's terminals come back, the newest (spec §3.2).
pub const MOST: usize = 20;
/// The Host is woken this long after the first of the list was opened again, at the latest (spec §7.1).
pub const SETTLE: u64 = 180;
/// ... and this long after the list was made, when none was opened again.
pub const GIVE_UP: u64 = 600;
/// How many Host terminals `hosts.json` keeps.
pub const HOSTS_KEPT: usize = 16;
/// Two boot times this close are of one start of the machine (Windows works its own out from the uptime).
const SAME_BOOT: u64 = 120;

/// Why a terminal is on the list.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Opened to stay (kept-restart spec).
    Kept,
    /// Handed to the Host (adopt-term spec).
    Adopted,
    /// Opened by a Host terminal of this machine.
    Crew,
    /// Anyone else's: the owner's own, or one opened by a terminal that was no Host.
    Owner,
}

/// One terminal on the list.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// When it was taken away ([`cut_at`]).
    pub cut: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The program it ran, as its snapshot has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prog: Option<String>,
    /// It was opened again for this list: it does not come back again (it is not kept).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opened: bool,
}

/// The list of one start of the machine.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Batch {
    /// The boot time it is of.
    pub boot: u64,
    /// The kernel's id of that start (Linux: `/proc/sys/kernel/random/boot_id`), when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
    /// When it was made.
    pub at: u64,
    pub rows: Vec<Row>,
    /// How many of the crew and the owner's would have come back but for [`MOST`]: they stay in the restore box.
    #[serde(default)]
    pub over: usize,
    /// The Host terminal marked last before the machine started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_old: Option<String>,
    /// When the first of it was opened again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<u64>,
    /// The Host was woken with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub told: bool,
}

/// A terminal marked as the Host's, and when.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Marked {
    pub id: String,
    pub at: u64,
}

fn id_of(key: &str) -> String {
    format!("term:pty:{key}")
}

/// When the terminal of `s` was taken away: when it ended, or, when its holder had no time to say, its last snapshot.
pub fn cut_at(s: &Snapshot) -> u64 {
    s.end.as_ref().map_or(s.saved, |e| e.at)
}

/// Whether something ran in it: a command, a program, or one that told how it is taken up.
fn busy(s: &Snapshot) -> bool {
    s.cmd.is_some() || s.prog.is_some() || s.resume.is_some()
}

/// The list for the machine started at `boot`, now `now`, out of the snapshots of the terminals that are not alive (spec §3):
/// those taken away when it went down; of the crew (opened by one of `hosts`) and the owner's, those within [`DAY`] and the
/// [`MOST`] newest, an owner's only when something ran in it; never a Host terminal itself.
pub fn pick(snaps: &[Snapshot], boot: u64, now: u64, hosts: &[Marked], kept: &BTreeSet<String>, adopted: &BTreeSet<String>) -> Batch {
    let before: Vec<&Snapshot> = snaps.iter().filter(|s| s.restorable() && s.saved < boot && cut_at(s) < boot).collect();
    // The moment the machine went down, as the terminals that heard of it say.
    let down = before.iter().filter_map(|s| s.end.as_ref()).filter(|e| e.how == "signal").map(|e| e.at).max();
    let with_it = |s: &Snapshot| match &s.end {
        Some(e) => down.is_some_and(|d| e.at + SPREAD >= d),
        None => true,
    };
    let host_ids: BTreeSet<&str> = hosts.iter().map(|m| m.id.as_str()).collect();
    let row = |s: &Snapshot, kind: Kind| Row {
        id: id_of(&s.key),
        name: s.name.clone(),
        kind,
        cut: cut_at(s),
        cwd: s.cwd.clone(),
        prog: s.prog.clone(),
        opened: false,
    };
    let mut rows = Vec::new();
    let mut others = Vec::new();
    for s in before.into_iter().filter(|s| with_it(s)) {
        let id = id_of(&s.key);
        if kept.contains(&id) {
            rows.push(row(s, Kind::Kept));
        } else if adopted.contains(&id) {
            rows.push(row(s, Kind::Adopted));
        } else if host_ids.contains(id.as_str()) || cut_at(s) + DAY < now {
            continue;
        } else if s.by.as_ref().is_some_and(|b| host_ids.contains(b.term.as_str())) {
            others.push(row(s, Kind::Crew));
        } else if busy(s) {
            others.push(row(s, Kind::Owner));
        }
    }
    others.sort_by(|a, b| b.cut.cmp(&a.cut).then_with(|| a.id.cmp(&b.id)));
    let over = others.len().saturating_sub(MOST);
    others.truncate(MOST);
    rows.extend(others);
    let host_old = hosts.iter().rfind(|m| m.at < boot).map(|m| m.id.clone());
    Batch { boot, boot_id: None, at: now, rows, over, host_old, first: None, told: false }
}

/// Whether `a` and `b` are the boot time of one start of the machine.
pub fn same_boot(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= SAME_BOOT
}

/// Whether `b` is the list of the start at `boot` whose kernel id is `id`: by the ids when both have one (a machine
/// with no clock of its own, a Raspberry Pi, has its boot time move when the network sets the clock: Linux alignment
/// check #5); else by [`same_boot`].
pub fn same_start(b: &Batch, boot: u64, id: Option<&str>) -> bool {
    match (b.boot_id.as_deref(), id) {
        (Some(was), Some(now)) => was == now,
        _ => same_boot(b.boot, boot),
    }
}

/// The list of the machine started at `boot` (kernel id `id`): the one in `boot.json` when it is of that start
/// ([`same_start`]); else the one `make` makes, with `id`, written down first.
pub fn ensure(dir: &Path, boot: u64, id: Option<&str>, make: impl FnOnce() -> Batch) -> Batch {
    if let Some(b) = load(dir).filter(|b| same_start(b, boot, id)) {
        return b;
    }
    let mut b = make();
    if b.boot_id.is_none() {
        b.boot_id = id.map(String::from);
    }
    save(dir, &b);
    b
}

pub fn load(dir: &Path) -> Option<Batch> {
    serde_json::from_slice(&std::fs::read(dir.join("boot.json")).ok()?).ok()
}

/// Writes `b` to `boot.json`, whole or not at all.
pub fn save(dir: &Path, b: &Batch) {
    write(dir, "boot.json", &serde_json::to_vec(b).expect("always serializes"));
}

fn write(dir: &Path, name: &str, body: &[u8]) {
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, dir.join(name))).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The Host terminals marked here, the last one last.
pub fn hosts(dir: &Path) -> Vec<Marked> {
    std::fs::read(dir.join("hosts.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Notes that `id` was marked as the Host's at `at`: the last of [`hosts`], which keeps the last [`HOSTS_KEPT`].
pub fn note_host(dir: &Path, id: &str, at: u64) {
    let mut all = hosts(dir);
    if all.last().is_some_and(|m| m.id == id) {
        return;
    }
    all.retain(|m| m.id != id);
    all.push(Marked { id: id.into(), at });
    let drop = all.len().saturating_sub(HOSTS_KEPT);
    all.drain(..drop);
    write(dir, "hosts.json", &serde_json::to_vec(&all).expect("always serializes"));
}

/// Whether the terminal of `prog` in `cwd` is the only one of that program on the list there, `prog` being one whose last
/// conversation where it starts is then its (spec §5: agy, gemini; [`resume::alone`](crate::pty::resume::alone)).
pub fn alone(b: &Batch, prog: &str, cwd: Option<&str>) -> bool {
    let same = |r: &&Row| r.prog.as_deref().and_then(crate::pty::resume::alone) == Some(prog);
    b.rows.iter().filter(same).filter(|r| r.cwd.as_deref() == cwd).count() == 1
}

/// Whether the Host is to be woken with the list now (spec §7.1): each of it `settled`, or [`SETTLE`] after the first was
/// opened again, or [`GIVE_UP`] after it was made.
/// A row of this start's list as it is now (spec §7.1).
#[derive(Debug, Clone, Copy)]
pub struct Now<'a> {
    pub alive: bool,
    /// Alive with the holder this serve opened it with.
    pub ours: bool,
    /// Being opened here, or waiting to be tried again.
    pub trying: bool,
    pub stopped: bool,
    pub opened: bool,
    /// What came of what it runs, of `ours`.
    pub ran: Option<&'a str>,
}

impl Now<'_> {
    /// Its state word, and whether nothing more is to come of it here. Alive and not `ours` while it is being opened here is
    /// this serve's, whose holder is not noted yet; else it is a person's, who opened it meanwhile.
    pub fn state(&self) -> (&'static str, bool) {
        match self {
            Now { alive: true, ours: true, ran, .. } => ("open", ran.is_some_and(|r| r != "host")),
            Now { alive: true, trying, .. } => ("open", !trying),
            Now { stopped: true, .. } => ("stopped", true),
            Now { trying: true, .. } => ("retry", false),
            Now { opened: true, .. } => ("gone", true),
            _ => ("pending", false),
        }
    }
}

pub fn done(b: &Batch, settled: impl Fn(&Row) -> bool, now: u64) -> bool {
    b.rows.iter().all(settled) || b.first.is_some_and(|f| now >= f + SETTLE) || now >= b.at + GIVE_UP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::by::By;
    use crate::pty::saved::End;

    const BOOT: u64 = 1_000_000;
    const DOWN: u64 = BOOT - 10;

    fn key(n: u64) -> String {
        format!("{n:016x}")
    }

    fn snap(n: u64, end: Option<(&str, u64)>, cmd: Option<&str>) -> Snapshot {
        let at = end.map_or(DOWN - 1, |(_, at)| at);
        Snapshot {
            v: 1,
            key: key(n),
            name: format!("t{n}"),
            shell: "/bin/zsh".into(),
            cwd: Some("/w".into()),
            cmd: cmd.map(String::from),
            prog: cmd.and_then(|c| c.split_whitespace().next()).map(String::from),
            started: 1,
            saved: at,
            end: end.map(|(how, at)| End { how: how.into(), at, ..Default::default() }),
            ..Default::default()
        }
    }

    fn by(term: &str) -> Option<By> {
        Some(By { dev: "d".into(), term: term.into(), name: "boss".into() })
    }

    fn host(n: u64, at: u64) -> Marked {
        Marked { id: id_of(&key(n)), at }
    }

    fn kinds(b: &Batch) -> Vec<(String, Kind)> {
        b.rows.iter().map(|r| (r.name.clone(), r.kind)).collect()
    }

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    #[test]
    fn crew_and_owner_with_a_program_come_back_an_empty_shell_does_not() {
        let hosts = [host(9, 50)];
        let crew = Snapshot { by: by(&id_of(&key(9))), ..snap(1, Some(("signal", DOWN)), Some("claude --model x")) };
        // An idle crew comes back too: the Host knows what it was for.
        let idle_crew = Snapshot { by: by(&id_of(&key(9))), ..snap(4, Some(("signal", DOWN)), None) };
        let owner = snap(2, Some(("signal", DOWN)), Some("npm run dev"));
        let shell = snap(3, Some(("signal", DOWN)), None);
        let b = pick(&[crew, owner, shell, idle_crew], BOOT, BOOT + 5, &hosts, &none(), &none());
        let mut got = kinds(&b);
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got, [("t1".into(), Kind::Crew), ("t2".into(), Kind::Owner), ("t4".into(), Kind::Crew)]);
        assert_eq!((b.boot, b.at, b.over, b.first, b.told), (BOOT, BOOT + 5, 0, None, false));
        assert_eq!(b.rows.iter().find(|r| r.name == "t2").map(|r| (r.cwd.as_deref(), r.prog.as_deref())), Some((Some("/w"), Some("npm"))));
    }

    #[test]
    fn what_a_person_ended_or_cleared_stays_away() {
        let mut snaps: Vec<Snapshot> =
            ["ended", "parked", "exited"].iter().enumerate().map(|(i, h)| snap(i as u64, Some((h, DOWN)), Some("npm run dev"))).collect();
        snaps.push(Snapshot { cleared: true, ..snap(7, Some(("signal", DOWN)), Some("npm run dev")) });
        assert!(pick(&snaps, BOOT, BOOT + 5, &[], &none(), &none()).rows.is_empty());
    }

    #[test]
    fn a_window_closed_long_before_the_shutdown_stays_away() {
        let snaps = [
            snap(1, Some(("signal", DOWN)), Some("a")),
            snap(2, Some(("signal", DOWN - SPREAD)), Some("b")),
            snap(3, Some(("signal", DOWN - SPREAD - 1)), Some("c")),
            // Its holder had no time to say: no person closed it.
            Snapshot { saved: BOOT - 50_000, ..snap(4, None, Some("d")) },
        ];
        let mut got: Vec<String> = pick(&snaps, BOOT, BOOT + 5, &[], &none(), &none()).rows.into_iter().map(|r| r.name).collect();
        got.sort();
        assert_eq!(got, ["t1", "t2", "t4"]);
    }

    #[test]
    fn older_than_a_day_and_after_the_boot_stay_away() {
        let now = BOOT + 60;
        let snaps = [
            Snapshot { saved: now - DAY - 1, ..snap(1, None, Some("old")) },
            Snapshot { saved: now - DAY, ..snap(2, None, Some("day")) },
            // Saved since the machine started: not one it took away.
            Snapshot { saved: BOOT + 1, ..snap(3, None, Some("new")) },
        ];
        let got: Vec<String> = pick(&snaps, BOOT, now, &[], &none(), &none()).rows.into_iter().map(|r| r.name).collect();
        assert_eq!(got, ["t2"]);
    }

    #[test]
    fn twenty_newest_and_the_rest_counted() {
        let snaps: Vec<Snapshot> = (0..25).map(|n| snap(n, Some(("signal", DOWN - n)), Some("x"))).collect();
        let b = pick(&snaps, BOOT, BOOT + 5, &[], &none(), &none());
        assert_eq!((b.rows.len(), b.over), (20, 5));
        assert_eq!(b.rows.first().map(|r| r.cut), Some(DOWN));
        assert!(b.rows.iter().all(|r| r.cut > DOWN - 20), "the newest");
    }

    #[test]
    fn kept_and_adopted_have_no_day_nor_twenty_nor_need_a_program() {
        let old = BOOT - 3 * DAY;
        let mut snaps: Vec<Snapshot> = (0..25).map(|n| snap(n, Some(("signal", old - n)), Some("x"))).collect();
        snaps.push(snap(30, Some(("signal", old)), None));
        snaps.push(snap(31, Some(("signal", old)), Some("y")));
        let (kept, adopted) = ([id_of(&key(30))].into(), [id_of(&key(31))].into());
        let b = pick(&snaps, BOOT, BOOT + 5, &[], &kept, &adopted);
        // Three days ago they all went down: the crew and the owner's are too old.
        assert_eq!(kinds(&b), [("t30".into(), Kind::Kept), ("t31".into(), Kind::Adopted)]);
        assert_eq!(b.over, 0);
    }

    #[test]
    fn the_hosts_own_terminal_is_not_opened() {
        let hosts = [host(1, 50)];
        let b = pick(&[snap(1, Some(("signal", DOWN)), Some("claude"))], BOOT, BOOT + 5, &hosts, &none(), &none());
        assert!(b.rows.is_empty());
        assert_eq!(b.host_old, Some(id_of(&key(1))));
    }

    #[test]
    fn the_old_host_is_the_last_marked_before_boot() {
        // The new Host was marked before serve made the list.
        let hosts = [host(1, 100), host(2, 200), host(3, BOOT + 20)];
        let b = pick(&[], BOOT, BOOT + 30, &hosts, &none(), &none());
        assert_eq!(b.host_old, Some(id_of(&key(2))));
        assert_eq!(pick(&[], BOOT, BOOT + 30, &[], &none(), &none()).host_old, None);
    }

    #[test]
    fn the_same_boot_keeps_its_batch() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), None);
        let first = ensure(d.path(), BOOT, None, || Batch { boot: BOOT, at: 7, ..Default::default() });
        assert_eq!(first.at, 7);
        // A second worked out from the uptime is the same start.
        let again = ensure(d.path(), BOOT + 1, None, || panic!("made again"));
        assert_eq!(again, first);
        let next = ensure(d.path(), BOOT + 5000, None, || Batch { boot: BOOT + 5000, at: 9, ..Default::default() });
        assert_eq!((load(d.path()).unwrap().at, next.at), (9, 9));
    }

    /// Linux alignment check #5: a Raspberry Pi has no clock of its own, so its boot time moves when the network sets the
    /// clock; the kernel's boot id says whether `boot.json` is of this start. A list without one (an older version's)
    /// goes by the time.
    #[test]
    fn the_boot_id_tells_one_start_when_there_is_one() {
        let d = tempfile::tempdir().unwrap();
        let first = ensure(d.path(), BOOT, Some("a"), || Batch { boot: BOOT, at: 7, ..Default::default() });
        assert_eq!((first.at, first.boot_id.as_deref()), (7, Some("a")));
        assert_eq!(load(d.path()).unwrap().boot_id.as_deref(), Some("a"));
        // The clock was set since: hours off, the same start.
        assert_eq!(ensure(d.path(), BOOT + 5000, Some("a"), || panic!("made again")).at, 7);
        // Another start a minute later: not the same.
        let next = ensure(d.path(), BOOT + 60, Some("b"), || Batch { boot: BOOT + 60, at: 9, ..Default::default() });
        assert_eq!((next.at, next.boot_id.as_deref()), (9, Some("b")));
        save(d.path(), &Batch { boot: BOOT, at: 3, ..Default::default() });
        assert_eq!(ensure(d.path(), BOOT + 5, Some("c"), || panic!("made again")).at, 3);
        assert_eq!(ensure(d.path(), BOOT + 5000, Some("c"), || Batch { boot: BOOT + 5000, at: 11, ..Default::default() }).at, 11);
    }

    #[test]
    fn hosts_keep_the_last_sixteen() {
        let d = tempfile::tempdir().unwrap();
        for n in 0..20 {
            note_host(d.path(), &id_of(&key(n)), n);
        }
        let h = hosts(d.path());
        assert_eq!(h.len(), HOSTS_KEPT);
        assert_eq!((h[0].id.clone(), h.last().unwrap().id.clone()), (id_of(&key(4)), id_of(&key(19))));
        // Marked again: the last one, at its new time.
        note_host(d.path(), &id_of(&key(5)), 99);
        let h = hosts(d.path());
        assert_eq!((h.len(), h.last().unwrap().clone()), (HOSTS_KEPT, host(5, 99)));
        // The same as the last: nothing changes.
        note_host(d.path(), &id_of(&key(5)), 120);
        assert_eq!(hosts(d.path()).last().unwrap().at, 99);
    }

    #[test]
    fn alone_in_its_directory() {
        let a = |n, cwd: &str, prog: &str| Row {
            id: id_of(&key(n)),
            name: "a".into(),
            kind: Kind::Owner,
            cut: 1,
            cwd: Some(cwd.into()),
            prog: Some(prog.into()),
            opened: false,
        };
        let b = Batch {
            rows: vec![
                a(1, "/w", "agy"),
                a(2, "/w", "/usr/local/bin/agy"),
                a(3, "/v", "agy"),
                a(4, "/u", "codex"),
                a(5, "/v", "gemini"),
                a(6, "/t", "gemini"),
                a(7, "/t", "/opt/bin/gemini"),
                a(8, "/s", "gemini.cmd"),
            ],
            ..Default::default()
        };
        assert!(!alone(&b, "agy", Some("/w")));
        assert!(alone(&b, "agy", Some("/v")), "a gemini there is another program");
        assert!(!alone(&b, "agy", Some("/u")), "no agy there");
        assert!(alone(&b, "gemini", Some("/v")));
        assert!(!alone(&b, "gemini", Some("/t")));
        assert!(alone(&b, "gemini", Some("/s")), "npm's shim on Windows");
        assert!(!alone(&b, "codex", Some("/u")), "codex is told by its tag, never by the last one");
    }

    #[test]
    fn done_when_all_settled_or_in_time() {
        let row = Row { id: "i".into(), name: "n".into(), kind: Kind::Owner, cut: 1, cwd: None, prog: None, opened: false };
        let mut b = Batch { at: 1000, rows: vec![row], ..Default::default() };
        assert!(!done(&b, |_| false, 1000 + GIVE_UP - 1));
        assert!(done(&b, |_| false, 1000 + GIVE_UP));
        assert!(done(&b, |_| true, 1000));
        b.first = Some(1100);
        assert!(!done(&b, |_| false, 1100 + SETTLE - 1));
        assert!(done(&b, |_| false, 1100 + SETTLE));
        assert!(done(&Batch::default(), |_| false, 0), "an empty list");
    }
    /// Spec §7.1: a row is over once what it runs is known, or a person has it; not while it is being opened here, alive before
    /// this serve noted its holder.
    #[test]
    fn a_row_is_not_over_while_it_is_being_opened_here() {
        let now = |alive, ours, trying, ran| Now { alive, ours, trying, stopped: false, opened: false, ran }.state();
        assert_eq!(now(true, false, true, None), ("open", false), "alive, its holder not noted yet");
        assert_eq!(now(true, true, false, None), ("open", false), "what it runs not known yet");
        assert_eq!(now(true, true, false, Some("host")), ("open", false), "waits for the Host");
        assert_eq!(now(true, true, false, Some("convo")), ("open", true));
        assert_eq!(now(true, false, false, None), ("open", true), "a person's");
        assert_eq!(now(false, false, true, None), ("retry", false));
        let gone = Now { alive: false, ours: false, trying: false, stopped: false, opened: true, ran: None };
        assert_eq!(gone.state(), ("gone", true));
        assert_eq!(Now { stopped: true, ..gone }.state(), ("stopped", true));
        assert_eq!(Now { opened: false, ..gone }.state(), ("pending", false));
    }
}
