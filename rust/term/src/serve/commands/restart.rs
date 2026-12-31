//! Kept terminals opened again (kept-restart spec): one that was taken away (a signal, a restart of the machine or of the service),
//! not ended by anyone, comes back as it was, with the same id, and what it ran runs again through the gates. So do the terminals
//! the machine took away when it went down (boot-resume spec), on Windows too (§9).

use super::*;
use crate::pty::resume;
use crate::serve::boot::{self, Kind};
use crate::serve::kept::{May, MOST};
use crate::serve::{lock, may_come, starting, unix_now, LAUNCH_KEEP, NO_LAUNCHER, NO_SHELL};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// How often the kept terminals are looked at: the first time this long after serve starts.
pub const EVERY: Duration = Duration::from_secs(2);
/// After a window that did not open: the first wait before the next try, doubled each time up to the last.
const RETRY_FIRST: Duration = Duration::from_secs(30);
const RETRY_MOST: Duration = Duration::from_secs(300);

/// The kept terminals being opened again now, and those whose window did not open: when to try again, and the wait after.
#[derive(Default)]
pub(crate) struct Tries {
    busy: HashSet<String>,
    after: HashMap<String, (std::time::Instant, Duration)>,
}

impl Worker {
    /// The terminals serve opens again when they are taken away (adopt-term spec §2.4): those opened to stay and those handed to
    /// the Host. Every place that opens again, or keeps count of it, goes by this one.
    pub(crate) fn restart_set(&self) -> std::collections::BTreeSet<String> {
        let mut set = lock(&self.kept).clone();
        set.extend(lock(&self.adopted).keys().cloned());
        set
    }

    /// Forgets what came of opening again every terminal no longer in [`Worker::restart_set`], nor on this start's list.
    pub(crate) fn restart_retain(&self) {
        let mut set = self.restart_set();
        set.extend(self.boot_ids().0);
        self.restart.retain(&set);
    }

    /// The ids on this start's list ([`boot`]), and those of it still to be opened again: the crew and the owner's that were not
    /// opened for it yet (boot-resume spec §3.4). Opened once, they do not come back again.
    pub(crate) fn boot_ids(&self) -> (std::collections::BTreeSet<String>, std::collections::BTreeSet<String>) {
        let b = lock(&self.boot);
        let Some(b) = b.as_ref() else { return Default::default() };
        let due = b.rows.iter().filter(|r| !r.opened && matches!(r.kind, Kind::Crew | Kind::Owner)).map(|r| r.id.clone()).collect();
        (b.rows.iter().map(|r| r.id.clone()).collect(), due)
    }

    /// This start's list, at the first look of this serve (boot-resume spec §3.1), out of `snaps`, the terminals to restore: the
    /// one a serve before made, when it is of this start; else made now. None with no boot time: nothing comes back for it.
    fn boot_batch(&self, snaps: &[Snapshot]) {
        if lock(&self.boot).is_some() {
            return;
        }
        let b = match self.boot_time() {
            Some(at) => {
                let dir = self.opts.pty_dir.clone();
                let kept = lock(&self.kept).clone();
                let adopted = lock(&self.adopted).keys().cloned().collect();
                let now = unix_now();
                let b = boot::ensure(&dir, at, crate::pty::saved::boot_id().as_deref(), || boot::pick(snaps, at, now, &boot::hosts(&dir), &kept, &adopted));
                eprintln!("{{\"ev\":\"boot_list\",\"n\":{},\"over\":{}}}", b.rows.len(), b.over);
                b
            }
            None => boot::Batch::default(),
        };
        *lock(&self.boot) = Some(b);
    }

    /// Notes that `id` was opened again: on this start's list, it is not opened for it again, and the first one opened starts the
    /// time the Host waits for (spec §7.1).
    fn boot_opened(&self, id: &str) {
        let mut g = lock(&self.boot);
        let Some(b) = g.as_mut() else { return };
        let Some(r) = b.rows.iter_mut().find(|r| r.id == id) else { return };
        r.opened = true;
        b.first.get_or_insert(unix_now());
        boot::save(&self.opts.pty_dir, b);
    }

    /// Those of this start's list still to be opened that cannot be any more: not to be restored (alive again, ended, cleared)
    /// and not being opened now. They are not looked for again; the list says what became of them.
    fn boot_drop_gone(&self, snaps: &[Snapshot]) {
        let due = self.boot_ids().1;
        let gone: Vec<String> = due
            .into_iter()
            .filter(|id| !snaps.iter().any(|s| id_of(&s.key) == *id))
            .filter(|id| !self.tries(|t| t.busy.contains(id) || t.after.contains_key(id)))
            .collect();
        if gone.is_empty() {
            return;
        }
        let mut g = lock(&self.boot);
        let Some(b) = g.as_mut() else { return };
        for r in b.rows.iter_mut().filter(|r| gone.contains(&r.id)) {
            r.opened = true;
        }
        boot::save(&self.opts.pty_dir, b);
    }

    /// Whether `snap` is of a terminal on this start's list whose program takes up the last conversation where it starts (agy,
    /// gemini), the only one of that program there in its directory (spec §5).
    fn alone(&self, snap: &Snapshot) -> bool {
        let b = lock(&self.boot);
        let prog = alone_prog(snap);
        b.as_ref().zip(prog).is_some_and(|(b, p)| b.rows.iter().any(|r| r.id == id_of(&snap.key)) && boot::alone(b, p, snap.cwd.as_deref()))
    }

    /// The list of this start and what came of each of it now (spec §7.2), for the Host component.
    pub(crate) async fn boot_reply(&self) -> Value {
        let Some(b) = lock(&self.boot).clone() else { return json!({"ok": true, "made": false}) };
        let (live, _) = self.pty_scan().await;
        let now = unix_now();
        let mut settled = HashMap::new();
        let rows: Vec<Value> = b
            .rows
            .iter()
            .map(|r| {
                let e = self.restart.entry(&r.id);
                let alive = live.iter().find(|s| pty_id(s) == r.id);
                let ours = alive.is_some_and(|s| e.pid == Some(s.pid));
                let trying = self.tries(|t| t.busy.contains(&r.id) || t.after.contains_key(&r.id));
                let (ran, how, why) = if ours { (e.ran, e.how, e.why) } else { (None, None, None) };
                let now = boot::Now { alive: alive.is_some(), ours, trying, stopped: e.stopped.is_some(), opened: r.opened, ran: ran.as_deref() };
                let (state, done) = now.state();
                settled.insert(r.id.clone(), done);
                json!({"id": r.id, "name": crate::serve::plain(r.name.clone()), "kind": r.kind, "state": state, "prog": r.prog, "ran": ran, "how": how, "why": why})
            })
            .collect();
        let done = boot::done(&b, |r| settled.get(&r.id) == Some(&true), now);
        let host = json!({"old": b.host_old, "new": lock(&self.host).clone()});
        json!({"ok": true, "made": true, "boot": b.boot, "done": done, "told": b.told, "over": b.over, "host": host, "rows": rows})
    }

    /// The Host was woken with the list of the start at `at`: it is not told again.
    pub(crate) fn boot_told(&self, at: u64) -> Value {
        let mut g = lock(&self.boot);
        match g.as_mut() {
            Some(b) if b.boot != 0 && boot::same_boot(b.boot, at) => {
                b.told = true;
                boot::save(&self.opts.pty_dir, b);
                json!({"ok": true})
            }
            _ => json!({"error": code::NOT_FOUND}),
        }
    }

    fn tries<T>(&self, f: impl FnOnce(&mut Tries) -> T) -> T {
        f(&mut lock(&self.tries))
    }

    /// One look (spec §2): every kept terminal that is not alive, was taken away and not ended by anyone, is opened again, each
    /// in a task of its own; unless it is being restored or taken up by hand, waits to be tried again, or stopped (§5). One
    /// alive that a person opened again after it stopped starts over.
    pub(crate) async fn restart_round(self: &Arc<Self>) {
        // Kept, or handed to the Host (adopt-term spec §2.4): one set, everywhere. The first look of a serve makes this start's
        // list (boot-resume spec §3.1).
        let first = lock(&self.boot).is_none();
        if !first && self.restart_set().is_empty() && self.boot_ids().1.is_empty() {
            return;
        }
        let (live, _) = self.pty_scan().await;
        // Those handed over that ended go from the list first (§2.1.1).
        self.prune_adopted(&live);
        let snaps = self.restorable(&live).await;
        if first {
            self.boot_batch(&snaps);
        }
        self.boot_drop_gone(&snaps);
        let mut kept = self.restart_set();
        kept.extend(self.boot_ids().1);
        let mut changed = false;
        for s in live.iter().filter(|s| kept.contains(&pty_id(s))) {
            changed |= self.restart.alive(&pty_id(s), s.pid);
        }
        let now = unix_now();
        for snap in snaps {
            let id = id_of(&snap.key);
            if !kept.contains(&id) || starting(&mut lock(&self.restoring), Instant::now()).contains_key(&snap.key) {
                continue;
            }
            let due = self.tries(|t| !t.busy.contains(&id) && t.after.get(&id).is_none_or(|(at, _)| Instant::now() >= *at));
            if !due {
                continue;
            }
            match self.restart.may(&id, now) {
                May::Open => {}
                May::StopsNow => {
                    eprintln!("{{\"ev\":\"kept_restart_stopped\",\"n\":{}}}", MOST);
                    changed = true;
                    continue;
                }
                May::Stopped => continue,
            }
            self.tries(|t| t.busy.insert(id.clone()));
            let w = self.clone();
            tokio::spawn(async move {
                let opened = w.restart_one(&snap).await;
                w.tries(|t| {
                    t.busy.remove(&id);
                    match &opened {
                        Err(_) => {
                            let gap = t.after.get(&id).map_or(RETRY_FIRST, |(_, g)| (*g * 2).min(RETRY_MOST));
                            t.after.insert(id.clone(), (Instant::now() + gap, gap));
                        }
                        Ok(_) => {
                            t.after.remove(&id);
                        }
                    }
                });
                if let Ok(Some((st, shell))) = opened {
                    w.restart_run(&snap, &st, &shell).await;
                }
            });
        }
        if changed {
            self.rescan.send_modify(|g| *g += 1);
        }
    }

    /// Opens the kept terminal of `snap` again (spec §2): the same key, so the same id, name, directory, environments and
    /// opener; in a window of this machine's first terminal app, at the back, with nothing typed (`run --bare`). Its status and
    /// the shell it runs; none when it need not be opened any more (it came alive, is no longer kept, was ended or cleared
    /// meanwhile). The error: its window did not open.
    async fn restart_one(&self, snap: &Snapshot) -> Result<Option<(Status, String)>, String> {
        let key = snap.key.as_str();
        let id = id_of(key);
        let shells = self.shells();
        let shell = shells.iter().find(|s| s.path == snap.shell).or_else(|| shells.iter().find(|s| s.default));
        let shell = shell.map(|s| s.path.clone()).ok_or(NO_SHELL)?;
        let cwd = snap.cwd.as_ref().map(std::path::PathBuf::from).filter(|p| p.is_dir());
        let launchers = self.available_launchers().await;
        let app = self.first_app(&launchers).ok_or(NO_LAUNCHER)?;
        let one = self.opening.lock().await;
        match self.by_id(key).await {
            Ok(_) => return Ok(None),
            Err(true) => return Err(code::BUSY.into()),
            Err(false) => {}
        }
        if starting(&mut lock(&self.restoring), Instant::now()).contains_key(key) {
            return Ok(None);
        }
        // As it is now: ended, cleared, or no longer kept nor handed to the Host meanwhile.
        let wanted = self.restart_set().contains(&id) || self.boot_ids().1.contains(&id);
        if !wanted || !saved::read(&self.opts.pty_dir, key).is_some_and(|s| s.restorable()) {
            return Ok(None);
        }
        lock(&self.restoring).insert(key.to_string(), None);
        let new = NewTerm { background: true, bare: true, ..NewTerm::default() };
        let started = self.start_named(&app, &shell, cwd.as_deref(), Some(key), None, new).await;
        if let Ok(st) = &started {
            lock(&self.seen).insert(st.key.clone().unwrap_or_else(|| st.name.clone()), st.pid);
        }
        match &started {
            Err(e) if may_come(e) => {
                let until = Instant::now() + LAUNCH_KEEP;
                lock(&self.restoring).insert(key.to_string(), Some(until))
            }
            _ => lock(&self.restoring).remove(key),
        };
        drop(one);
        match started {
            Ok(st) if st.key.as_deref() == Some(key) => {
                self.restart.opened(&id, unix_now(), st.pid);
                self.boot_opened(&id);
                self.rescan.send_modify(|g| *g += 1);
                eprintln!("{{\"ev\":\"kept_restarted\"}}");
                // fb-ports: what ran in front last time took no notice of the hangup and may hold its port; only its status
                // and why, not the command.
                if let Some(e) = snap.end.as_ref().filter(|e| e.front_left) {
                    eprintln!("{{\"ev\":\"kept_front_left\",\"lvl\":\"warn\",\"state\":{},\"why\":\"in_front_after_hangup\"}}", json!(e.state));
                }
                Ok(Some((st, shell)))
            }
            // The key came alive between the look and the window: this one started as a new terminal, and goes again.
            Ok(st) => {
                self.end_new(&st).await;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// What the kept terminal `st`, just opened again from `snap` in `shell`, runs (spec §4, §6): the line a person's resume would
    /// pre-type; none for a shell, nor for an agent whose conversation is not known for sure (`latest`). Typed at its first prompt
    /// when the gates let it through as they would have let the open; else a card waits on it for a person.
    async fn restart_run(&self, snap: &Snapshot, st: &Status, shell: &str) {
        let locale = resume::locale(|k| Some(std::env::var_os(k)?.to_string_lossy().into_owned()));
        let fill = resume::fill(snap, shell, &|| resume::is_utf8(&locale), |d| std::path::Path::new(d).is_dir());
        let ran = |what: &str| {
            self.restart.set_ran(&pty_id(st), st.pid, what);
            self.rescan.send_modify(|g| *g += 1);
        };
        let note = |how: Option<&str>, why: Option<&str>| self.restart.note(&pty_id(st), st.pid, how, why);
        let Some(fill) = fill else {
            note(None, Some("nocmd"));
            return ran("shell");
        };
        // The last conversation there may be another (kept-restart spec §4); of an agy or a gemini alone there, it is its
        // (boot-resume §5).
        if fill.how == "latest" && !self.alone(snap) {
            let many = alone_prog(snap).is_some() && self.boot_ids().0.contains(&id_of(&snap.key));
            note(Some("latest"), Some(if many { "many" } else { "latest" }));
            return ran("shell");
        }
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        let cwd = [fill.cwd.as_ref(), snap.cwd.as_ref()].into_iter().flatten().map(std::path::PathBuf::from).find(|p| p.is_dir());
        let cwd = cwd.unwrap_or(home);
        let id = pty_id(st);
        let host_now = lock(&self.host).clone();
        // Opened by the Host at work, or by one that was the Host before the machine started (boot-resume spec §3.3).
        let hosts = boot::hosts(&self.opts.pty_dir);
        let by_host = |b: &crate::by::By| host_now.as_deref() == Some(b.term.as_str()) || hosts.iter().any(|m| m.id == b.term);
        let mut host = self.restart.entry(&id).host || snap.by.as_ref().is_some_and(by_host);
        // Handed to the Host (adopt-term spec §2.4, S1): the Host's while it is at work; at a start, waited for a while.
        if !host && self.opts.gates && self.is_adopted(&id) {
            host = host_now.is_some() || {
                ran("host");
                self.host_marked_within(self.opts.host_wait).await
            };
        }
        match self.restart_gated(st, &fill.text, &cwd, host).await {
            Ok(true) => {
                let gone = std::future::pending::<()>();
                tokio::pin!(gone);
                match self.type_first(st, &fill.text, gone, &mut super::Skips::default()).await {
                    Ok(()) => {
                        note(Some(fill.how), None);
                        ran("convo")
                    }
                    Err(e) => {
                        eprintln!("{{\"ev\":\"kept_restart_untyped\",\"err\":{}}}", json!(e));
                        note(None, Some("untyped"));
                        ran("shell")
                    }
                }
            }
            Ok(false) => {
                note(Some(fill.how), None);
                ran("waiting")
            }
            Err(e) => {
                eprintln!("{{\"ev\":\"kept_restart_ungated\",\"err\":{}}}", json!(e));
                note(None, Some("ungated"));
                ran("shell")
            }
        }
    }

    /// Whether this device's Host is marked, or is within `most`: looked at every second.
    async fn host_marked_within(&self, most: Duration) -> bool {
        let end = Instant::now() + most;
        loop {
            if lock(&self.host).is_some() {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            tokio::time::sleep(Duration::from_secs(1).min(end.saturating_duration_since(Instant::now()))).await;
        }
    }
}

/// The program of `snap`'s terminal, when it is one whose last conversation is taken up only alone in its directory (agy, gemini).
fn alone_prog(snap: &Snapshot) -> Option<&'static str> {
    snap.prog.as_deref().and_then(resume::alone)
}
