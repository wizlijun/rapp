fn main() {
    let code = match std::env::args().nth(1).as_deref() {
        Some("daemon") => daemon(),
        Some("agent") => agent(),
        _ => {
            eprintln!("usage: rapp-daemon <daemon|agent>");
            2
        }
    };
    std::process::exit(code);
}

#[cfg(target_os = "macos")]
fn daemon() -> i32 {
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("rapp-daemon: runtime: {e}");
            return 1;
        }
    };
    match rt.block_on(rapp_svc_macos::daemon::run(
        rapp_svc_macos::daemon::DaemonOpts::production(),
    )) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("rapp-daemon: {e:#}");
            1
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn daemon() -> i32 {
    eprintln!("rapp-daemon daemon: macOS only");
    2
}

#[cfg(target_os = "macos")]
fn agent() -> i32 {
    use rapp_svc_macos::agent::{hand, role, Role};
    use rapp_svc_macos::owner::read_owner;
    use rapp_svc_macos::paths::{sock_path, APP, LOG_DIR, OWNER_FILE};
    use std::os::unix::process::CommandExt;
    use std::path::Path;

    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    let owner = read_owner(Path::new(OWNER_FILE));
    match role(uid, owner.as_ref()) {
        Role::Hand => {
            // The plist names no log (the owner's copy of this job is rapp-service, which logs under
            // ~/Library/Logs/rapp): open LOG_DIR/hand.log before anything is written to stderr.
            if let Err(e) = rapp_svc_macos::agent::hand_log_to_stderr(Path::new(LOG_DIR)) {
                eprintln!("rapp-daemon agent: {LOG_DIR}/hand.log: {e}");
            }
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("rapp-daemon agent: runtime: {e}");
                    return 1;
                }
            };
            let host = Path::new(APP).join("Contents/MacOS/rapp-host");
            match rt.block_on(hand(&sock_path(), &host)) {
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
        Role::Other => {
            eprintln!("rapp-daemon agent: uid {uid} is not the owner; exiting");
            0
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn agent() -> i32 {
    eprintln!("rapp-daemon agent: macOS only");
    2
}
