fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match args.as_slice() {
        ["daemon"] => daemon(false),
        ["daemon", "--screen-only"] => daemon(true),
        ["agent"] => agent(false),
        ["agent", "--hand-only"] => agent(true),
        _ => {
            eprintln!("usage: rapp-daemon <daemon [--screen-only] | agent [--hand-only]>");
            2
        }
    };
    std::process::exit(code);
}

#[cfg(target_os = "macos")]
fn daemon(screen_only: bool) -> i32 {
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("rapp-daemon: runtime: {e}");
            return 1;
        }
    };
    let opts = if screen_only {
        rapp_svc_macos::daemon::DaemonOpts::screen_only()
    } else {
        rapp_svc_macos::daemon::DaemonOpts::production()
    };
    match rt.block_on(rapp_svc_macos::daemon::run(opts)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("rapp-daemon: {e:#}");
            1
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn daemon(_screen_only: bool) -> i32 {
    eprintln!("rapp-daemon daemon: macOS only");
    2
}

#[cfg(target_os = "macos")]
fn agent(hand_only: bool) -> i32 {
    use rapp_svc_macos::agent::{hand, hand_log_dir, home_of, role, Role};
    use rapp_svc_macos::owner::read_owner;
    use rapp_svc_macos::paths::{screen_sock_path, sock_path, APP, OWNER_FILE};
    use std::os::unix::process::CommandExt;
    use std::path::Path;

    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    let owner = read_owner(Path::new(OWNER_FILE));
    match role(uid, owner.as_ref(), hand_only) {
        Role::Hand => {
            // The plist names no log (the owner's copy of this job is rapp-service, which logs under
            // ~/Library/Logs/rapp): open hand.log before anything is written to stderr. Root's is in
            // LOG_DIR; a hand in a person's session (--hand-only) keeps it under their own home.
            match hand_log_dir(uid, home_of) {
                Some(dir) => {
                    let opened = std::fs::create_dir_all(&dir)
                        .and_then(|()| rapp_svc_macos::agent::hand_log_to_stderr(&dir));
                    if let Err(e) = opened {
                        eprintln!("rapp-daemon agent: {}/hand.log: {e}", dir.display());
                    }
                }
                None => eprintln!("rapp-daemon agent: no home for uid {uid}; logging to stderr"),
            }
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("rapp-daemon agent: runtime: {e}");
                    return 1;
                }
            };
            let host = Path::new(APP).join("Contents/MacOS/rapp-host");
            let sock = if hand_only {
                screen_sock_path()
            } else {
                sock_path()
            };
            match rt.block_on(hand(&sock, &host)) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("rapp-daemon agent: {e:#}");
                    1
                }
            }
        }
        Role::Service => {
            // The plist names no log; keep the owner's launchd.log as user mode had it. Never block on it.
            if let Err(e) = rapp_svc_macos::agent::service_log_to_stdio(uid) {
                eprintln!("rapp-daemon agent: launchd.log: {e}");
            }
            let exe = Path::new(APP).join("Contents/MacOS/rapp-service");
            let err = std::process::Command::new(&exe)
                .arg0("rapp-service")
                .args(["--resident", "system"])
                .exec();
            eprintln!("rapp-daemon agent: exec {}: {err}", exe.display());
            1
        }
        Role::Other if hand_only => {
            eprintln!("rapp-daemon agent: uid {uid} is the owner or a system account; no hand here; exiting");
            0
        }
        Role::Other => {
            eprintln!("rapp-daemon agent: uid {uid} is not the owner; exiting");
            0
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn agent(_hand_only: bool) -> i32 {
    eprintln!("rapp-daemon agent: macOS only");
    2
}
