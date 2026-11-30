fn main() {
    let code = match std::env::args().nth(1).as_deref() {
        Some("daemon") => daemon(),
        Some("agent") => 0, // implemented in a later task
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
