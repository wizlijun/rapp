//! Kept terminals opened again (kept-restart spec): one that was taken away (a signal, a restart of the machine or of the service),
//! not ended by anyone, comes back as it was, with the same id, and what it ran runs again through the gates. Only here, not on
//! Windows (§8): it needs `run --bare`.

use super::*;
use crate::pty::resume;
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

    /// Forgets what came of opening again every terminal no longer in [`Worker::restart_set`].
    pub(crate) fn restart_retain(&self) {
        self.restart.retain(&self.restart_set());
    }

    fn tries<T>(&self, f: impl FnOnce(&mut Tries) -> T) -> T {
        f(&mut lock(&self.tries))
    }

    /// One look (spec §2): every kept terminal that is not alive, was taken away and not ended by anyone, is opened again, each
    /// in a task of its own; unless it is being restored or taken up by hand, waits to be tried again, or stopped (§5). One
    /// alive that a person opened again after it stopped starts over.
    pub(crate) async fn restart_round(self: &Arc<Self>) {
        // Kept, or handed to the Host (adopt-term spec §2.4): one set, everywhere.
        if self.restart_set().is_empty() {
            return;
        }
        let (live, _) = self.pty_scan().await;
        // Those handed over that ended go from the list first (§2.1.1).
        self.prune_adopted(&live);
        let kept = self.restart_set();
        let mut changed = false;
        for s in live.iter().filter(|s| kept.contains(&pty_id(s))) {
            changed |= self.restart.alive(&pty_id(s), s.pid);
        }
        let now = unix_now();
        for snap in self.restorable(&live).await {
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
        if !self.restart_set().contains(&id) || !saved::read(&self.opts.pty_dir, key).is_some_and(|s| s.restorable()) {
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
                self.rescan.send_modify(|g| *g += 1);
                eprintln!("{{\"ev\":\"kept_restarted\"}}");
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
        let Some(fill) = fill.filter(|f| f.how != "latest") else { return ran("shell") };
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        let cwd = [fill.cwd.as_ref(), snap.cwd.as_ref()].into_iter().flatten().map(std::path::PathBuf::from).find(|p| p.is_dir());
        let cwd = cwd.unwrap_or(home);
        let id = pty_id(st);
        let host_now = lock(&self.host).clone();
        let mut host = self.restart.entry(&id).host || snap.by.as_ref().is_some_and(|b| host_now.as_deref() == Some(b.term.as_str()));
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
                match self.type_first(st, &fill.text, gone).await {
                    Ok(()) => ran("convo"),
                    Err(e) => {
                        eprintln!("{{\"ev\":\"kept_restart_untyped\",\"err\":{}}}", json!(e));
                        ran("shell")
                    }
                }
            }
            Ok(false) => ran("waiting"),
            Err(e) => {
                eprintln!("{{\"ev\":\"kept_restart_ungated\",\"err\":{}}}", json!(e));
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
