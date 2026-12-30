//! Owner / console watch and the prelogin child (design §5.3): every `poll` (or when woken) read
//! the world, decide with `policy::want`, and make the `rapp-service --prelogin` child match.

use super::Shared;
use crate::console::System;
use crate::datadir::owner_data_root;
use crate::owner::{read_owner, Owner};
use crate::policy::{want, Console, Want};
use crate::prelogin_child::{Backoff, Child, Spec};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The prelogin supervisor; held across the stop/start awaits so hello and the loop serialize.
pub(super) struct Sup {
    child: Option<Child>,
    backoff: Backoff,
    next_start: Option<Instant>,
    note: String,
}

impl Sup {
    pub(super) fn new(backoff_first: Duration) -> Sup {
        Sup {
            child: None,
            backoff: Backoff::new(backoff_first),
            next_start: None,
            note: String::new(),
        }
    }
}

/// What the system says this tick (gathered off the async threads: `launchctl`, file reads).
struct Inputs {
    owner: Option<Owner>,
    home: Option<PathBuf>,
    data_root: Option<PathBuf>,
    readable: bool,
    console: Console,
    session: bool,
    /// Who is on the screen (`screen_only` only; `None` otherwise).
    screen: Option<u32>,
}

/// The owner's `data-root` pointer file, read without following a final symlink. It must be a
/// plain file the owner owns with no second hard link, or someone else could plant or alias it.
fn read_pointer(p: &Path, owner_uid: u32) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(p)
        .ok()?;
    let m = f.metadata().ok()?; // fstat on the open file: no race with the path
    if !m.is_file() || m.uid() != owner_uid || m.nlink() != 1 {
        return None;
    }
    let mut s = String::new();
    f.take(4096).read_to_string(&mut s).ok()?;
    Some(s)
}

/// `online_uids`: uids with a live hello; the owner's session check is skipped when theirs is one,
/// and always in `screen_only` (nothing there depends on it).
fn gather(sys: &dyn System, owner_file: &Path, online_uids: &[u32], screen_only: bool) -> Inputs {
    let owner = read_owner(owner_file);
    let home = owner.as_ref().and_then(|o| sys.home(o.uid));
    let data_root = match (&home, &owner) {
        (Some(h), Some(o)) => Some(owner_data_root(h, &|p: &Path| read_pointer(p, o.uid))),
        _ => None,
    };
    let readable = data_root.as_ref().is_some_and(|r| sys.readable(r));
    let (console, session) = match &owner {
        Some(o) => (
            sys.console(o.uid),
            !screen_only && !online_uids.contains(&o.uid) && sys.owner_session(o.uid),
        ),
        None => (Console::LoginWindow, false),
    };
    Inputs {
        owner,
        home,
        data_root,
        readable,
        console,
        session,
        screen: if screen_only { sys.screen_uid() } else { None },
    }
}

/// Keep ticking; `next` is when the tick that ran before this loop wants to look again.
pub(super) async fn main_loop(sh: Arc<Shared>, mut next: Instant) {
    loop {
        tokio::select! {
            () = tokio::time::sleep_until(next.into()) => {}
            () = sh.wake.notified() => {}
        }
        next = tick(&sh).await;
    }
}

/// One pass: read the world, decide, make the prelogin child match (screen-only: end the screen
/// hosts of sessions that left the screen). Returns when to look again.
pub(super) async fn tick(sh: &Arc<Shared>) -> Instant {
    let sys = sh.opts.sys.clone();
    let owner_file = sh.opts.owner_file.clone();
    let online_uids = sh.st().hello_uids();
    let screen_only = sh.opts.screen_only;
    let inp = match tokio::task::spawn_blocking(move || {
        gather(&*sys, &owner_file, &online_uids, screen_only)
    })
    .await
    {
        Ok(i) => i,
        Err(e) => {
            sh.log.line(&format!("state read failed: {e}"));
            return Instant::now() + sh.opts.poll;
        }
    };

    let mut sup = sh.sup.lock().await;
    let now = Instant::now();
    // Read hello state inside the supervisor lock: hello bumps it before taking the lock.
    let (online, grace_end) = {
        let mut st = sh.st();
        if inp.owner.is_some() && st.owner != inp.owner {
            st.owner = inp.owner.clone();
            st.kick_foreign_hellos();
        }
        st.owner = inp.owner.clone();
        st.data_root = inp.data_root.clone();
        st.data_readable = inp.readable;
        st.owner_session = inp.session;
        (
            st.owner_online(),
            st.last_disconnect
                .map(|t| t + sh.opts.grace)
                .filter(|end| *end > now),
        )
    };

    let (w, note) = match (&inp.owner, &inp.home, &inp.data_root) {
        _ if sh.opts.screen_only => (Want::Off, "off: screen only, no prelogin".to_string()),
        (None, _, _) => (
            Want::Off,
            format!(
                "idle: no valid owner in {} (owner missing or unreadable)",
                sh.opts.owner_file.display()
            ),
        ),
        (Some(o), None, _) | (Some(o), _, None) => (
            Want::Off,
            format!(
                "idle: owner uid {} ({}) has no home directory",
                o.uid, o.name
            ),
        ),
        (Some(_), Some(_), Some(root)) if !inp.readable => (
            Want::Off,
            format!("idle: owner data root {} is not readable", root.display()),
        ),
        (Some(_), Some(_), Some(_)) => {
            let session = online || grace_end.is_some() || inp.session;
            let w = want(session, inp.console, true);
            let why = match w {
                Want::Prelogin { occupied } => format!("prelogin wanted (occupied={occupied})"),
                Want::Off if online => "off: owner service online".into(),
                Want::Off if grace_end.is_some() => "off: owner service handoff grace".into(),
                Want::Off => format!("off: owner session, console {:?}", inp.console),
            };
            (w, why)
        }
    };
    sh.st().want_prelogin = matches!(w, Want::Prelogin { .. });
    if sh.opts.screen_only {
        super::hand::kill_off_screen(sh, inp.screen);
    }
    if note != sup.note {
        sh.log.line(&note);
        sup.note = note;
    }

    if let Some(how) = sup.child.as_ref().and_then(Child::exited) {
        let c = sup.child.take().expect("checked");
        let delay = sup.backoff.after_exit(c.ran());
        sup.next_start = Some(now + delay);
        sh.log.line(&format!(
            "prelogin pid {} exited ({how}) after {:?}; restart in {delay:?}",
            c.pid(),
            c.ran()
        ));
    }

    let marker_dir = inp.home.as_ref().map(|h| {
        let h = h.as_os_str().to_owned();
        rapp_net::config::platform_config_dir_from(&|k| (k == "HOME").then(|| h.clone()), "macos")
    });
    let owner_name = inp.owner.as_ref().map(|o| o.name.clone());
    match (w, inp.data_root) {
        (Want::Prelogin { occupied }, Some(data_root)) => {
            let spec = Spec {
                exe: sh.opts.service_exe.clone(),
                occupied,
                data_root,
                log_dir: sh.opts.log_dir.clone(),
                marker_dir,
                sec_dir: crate::paths::sec_dir_in(&sh.opts.support_dir),
            };
            if sup.child.as_ref().is_some_and(|c| *c.spec() != spec) {
                let why = format!("restarting with new settings (occupied={occupied})");
                stop_child(sh, &mut sup, &why).await;
                sup.next_start = None;
            }
            if sup.child.is_none() && sup.next_start.is_none_or(|t| now >= t) {
                // Its security event ledger, the owner reading it (security patrol spec §7.2.7). Best effort: the
                // ledger never stops the desktop service before login.
                if let Err(e) = crate::sec_dir::prepare(&spec.sec_dir, owner_name.as_deref()) {
                    sh.log.line(&format!("sec dir {}: {e}", spec.sec_dir.display()));
                }
                match Child::start(&spec, sh.wake.clone()) {
                    Ok(c) => {
                        sh.log.line(&format!(
                            "prelogin started, pid {} (occupied={occupied})",
                            c.pid()
                        ));
                        sup.child = Some(c);
                        sup.next_start = None;
                    }
                    Err(e) => {
                        let delay = sup.backoff.after_exit(Duration::ZERO);
                        sup.next_start = Some(Instant::now() + delay);
                        sh.log.line(&format!(
                            "prelogin start {} failed: {e}; retry in {delay:?}",
                            spec.exe.display()
                        ));
                    }
                }
            }
        }
        _ => {
            stop_child(sh, &mut sup, "not wanted").await;
            sup.next_start = None;
            sup.backoff.reset();
        }
    }
    sh.st().prelogin = sup.child.as_ref().map(|c| (c.pid(), c.spec().occupied));

    let mut next = Instant::now() + sh.opts.poll;
    for t in [sup.next_start, grace_end].into_iter().flatten() {
        next = next.min(t);
    }
    next
}

/// §5.3 handoff: the owner's service is online, so stop (and reap) prelogin now.
pub(super) async fn stop_for_owner(sh: &Shared) {
    let mut sup = sh.sup.lock().await;
    stop_child(sh, &mut sup, "owner service said hello").await;
    sup.next_start = None;
    sup.backoff.reset();
}

/// The daemon is exiting: stop (and reap) prelogin; nothing restarts it, the loop is gone.
pub(super) async fn stop_for_shutdown(sh: &Shared) {
    let mut sup = sh.sup.lock().await;
    stop_child(sh, &mut sup, "daemon shutting down").await;
    sup.next_start = None;
}

async fn stop_child(sh: &Shared, sup: &mut Sup, why: &str) {
    if let Some(c) = sup.child.take() {
        let pid = c.pid();
        sh.log.line(&format!("stopping prelogin pid {pid}: {why}"));
        let how = c.stop(sh.opts.stop_grace).await;
        sh.log.line(&format!("prelogin pid {pid} stopped ({how})"));
    }
    sh.st().prelogin = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_is_not_followed_through_a_symlink() {
        let me = unsafe { libc::getuid() };
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("secret");
        std::fs::write(&target, "/etc\n").unwrap();
        let link = d.path().join("data-root");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(read_pointer(&link, me), None);
        assert_eq!(read_pointer(&target, me).as_deref(), Some("/etc\n"));
        assert_eq!(read_pointer(d.path(), me), None);
        assert_eq!(read_pointer(&d.path().join("nope"), me), None);
    }

    #[test]
    fn pointer_must_belong_to_the_owner() {
        let me = unsafe { libc::getuid() };
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data-root");
        std::fs::write(&p, "/Users/me/rapp\n").unwrap();
        assert_eq!(read_pointer(&p, me).as_deref(), Some("/Users/me/rapp\n"));
        assert_eq!(read_pointer(&p, me + 1), None, "a pointer owned by someone else was trusted");
    }

    #[test]
    fn pointer_with_a_second_hard_link_is_refused() {
        let me = unsafe { libc::getuid() };
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data-root");
        std::fs::write(&p, "/x\n").unwrap();
        std::fs::hard_link(&p, d.path().join("other-name")).unwrap();
        assert_eq!(read_pointer(&p, me), None, "a hard-linked pointer was trusted");
    }
}
