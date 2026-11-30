//! `rapp-svc`: the Windows supervisor (spec §7).
//! Subcommands: `service | user | ctl | install | uninstall | claim-owner | take-over`.

#[cfg(windows)]
fn install_cmd(args: &[String]) -> i32 {
    use rapp_svc_windows::install::{install_with_report, Plan};
    use rapp_svc_windows::layout;
    use rapp_svc_windows::proto::Mode;
    use rapp_svc_windows::settings;
    use rapp_svc_windows::system::WinSystem;

    let mut mode: Option<Mode> = None;
    let mut owner_arg: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc install --mode system|user [--owner <account>]");
                    return 2;
                };
                mode = match v.as_str() {
                    "system" => Some(Mode::System),
                    "user" => Some(Mode::User),
                    _ => {
                        eprintln!("rapp-svc install: invalid mode '{v}'");
                        return 2;
                    }
                };
                i += 2;
            }
            "--owner" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc install --mode system|user [--owner <account>]");
                    return 2;
                };
                owner_arg = Some(v.clone());
                i += 2;
            }
            other => {
                eprintln!("rapp-svc install: unknown argument '{other}'");
                return 2;
            }
        }
    }
    let Some(mode) = mode else {
        eprintln!("usage: rapp-svc install --mode system|user [--owner <account>]");
        return 2;
    };

    let owner = if let Some(acct) = owner_arg {
        match settings::lookup_account_sid(&acct) {
            Ok(sid) => Some(sid),
            Err(e) => {
                eprintln!("FAILED: owner ({acct}): {e}");
                return 1;
            }
        }
    } else {
        None
    };

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("FAILED: current_exe: {e}");
            return 1;
        }
    };
    let ver_dir = match layout::version_dir_of(&exe) {
        Some(d) => d,
        None => {
            eprintln!("FAILED: cannot determine version directory");
            return 1;
        }
    };
    let version = ver_dir
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("app-"))
        .map(str::to_string)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let install_dir = ver_dir
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| ver_dir.clone());

    let plan = Plan {
        mode,
        install: install_dir.clone(),
        version: version.clone(),
        owner,
    };

    let mut sys = WinSystem;
    let res = install_with_report(&mut sys, &plan, &mut |item, r| match r {
        Ok(()) => println!("ok\t{item}"),
        Err(e) => eprintln!("FAILED: {item}: {e}"),
    });
    match res {
        Ok(()) => {
            // Ensure bin\rapp.exe and current exist immediately after `install` so `rapp` is
            // runnable on PATH right away even before `take-over` runs.
            let cli_src = layout::sibling(&exe, "rapp-cli");
            let bin_dst = install_dir.join("bin").join("rapp.exe");
            if cli_src.is_file() && !bin_dst.exists() {
                let _ = std::fs::copy(&cli_src, &bin_dst);
            }
            let cur_file = install_dir.join("current");
            if !cur_file.exists() {
                let _ = std::fs::write(&cur_file, format!("app-{version}"));
            }
            0
        }
        Err(e) => {
            eprintln!("FAILED: {e}");
            1
        }
    }
}

#[cfg(windows)]
fn uninstall_cmd(args: &[String]) -> i32 {
    use rapp_svc_windows::install::{
        uninstall_checked, RegValue, System, UninstallOutcome, SETTINGS_KEY,
    };
    use rapp_svc_windows::layout;
    use rapp_svc_windows::proto::Mode;
    use rapp_svc_windows::system::WinSystem;

    let mut list_only = false;
    let mut end_terminals = false;
    let mut mode_override: Option<Mode> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--list-terminals" => {
                list_only = true;
                i += 1;
            }
            "--end-terminals" => {
                end_terminals = true;
                i += 1;
            }
            "--mode" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc uninstall [--list-terminals] [--end-terminals] [--mode system|user]");
                    return 2;
                };
                mode_override = match v.as_str() {
                    "system" => Some(Mode::System),
                    "user" => Some(Mode::User),
                    _ => return 2,
                };
                i += 2;
            }
            other => {
                eprintln!("rapp-svc uninstall: unknown argument '{other}'");
                return 2;
            }
        }
    }

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("FAILED: current_exe: {e}");
            return 1;
        }
    };
    let install_dir = layout::version_dir_of(&exe)
        .and_then(|d| d.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| exe.parent().unwrap_or(std::path::Path::new(".")).to_path_buf());

    let mut sys = WinSystem;
    let mode = mode_override.unwrap_or_else(|| {
        if sys.service().is_some()
            || sys.reg_get(SETTINGS_KEY, "Mode") == Some(RegValue::Sz("system".into()))
        {
            Mode::System
        } else {
            Mode::User
        }
    });

    if list_only {
        for t in sys.list_terminals(&install_dir, mode) {
            println!("{}\t{}\t{}", t.pid, t.user, t.title);
        }
        return 0;
    }

    // In user mode, ask any running user supervisor to stop before removing files.
    if mode == Mode::User {
        if let Ok(sid) = rapp_net::win::current_user_sid() {
            let pipe = layout::pipe_name(Mode::User, &sid);
            let _ = rapp_svc_windows::client::request(
                &pipe,
                &rapp_svc_windows::proto::Request::Stop,
                std::time::Duration::from_secs(3),
            );
        }
    }

    match uninstall_checked(&mut sys, mode, &install_dir, end_terminals, &mut |item, r| {
        match r {
            Ok(()) => println!("ok\t{item}"),
            Err(e) => eprintln!("FAILED: {item}: {e}"),
        }
    }) {
        UninstallOutcome::Ok => 0,
        UninstallOutcome::TerminalsRunning(terms) => {
            for t in terms {
                println!("{}\t{}\t{}", t.pid, t.user, t.title);
            }
            eprintln!("rapp-svc uninstall: running text terminals found (pass --end-terminals to close them)");
            3
        }
        UninstallOutcome::Errors(_) => 1,
    }
}

#[cfg(windows)]
fn take_over_cmd(args: &[String]) -> i32 {
    use rapp_net::log::{Log, Lvl};
    use rapp_svc_windows::client;
    use rapp_svc_windows::install::{RegValue, System, SETTINGS_KEY};
    use rapp_svc_windows::layout;
    use rapp_svc_windows::proto::{Mode, Request};
    use rapp_svc_windows::switch::{self, Layout, Outcome};
    use rapp_svc_windows::system::WinSystem;
    use serde_json::json;
    use std::time::{Duration, Instant};

    let mut is_install = false;
    let mut from_arg: Option<String> = None;
    let mut mode_arg: Option<Mode> = None;
    let mut wait_pid: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--install" => {
                is_install = true;
                i += 1;
            }
            "--from" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc take-over [--install] [--from <v>] [--mode system|user] [--wait-pid <pid>]");
                    return 2;
                };
                from_arg = Some(v.clone());
                i += 2;
            }
            "--mode" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc take-over [--install] [--from <v>] [--mode system|user] [--wait-pid <pid>]");
                    return 2;
                };
                mode_arg = match v.as_str() {
                    "system" => Some(Mode::System),
                    "user" => Some(Mode::User),
                    _ => return 2,
                };
                i += 2;
            }
            "--wait-pid" => {
                let Some(v) = args.get(i + 1) else {
                    return 2;
                };
                wait_pid = v.parse::<u32>().ok();
                i += 2;
            }
            other => {
                eprintln!("rapp-svc take-over: unknown argument '{other}'");
                return 2;
            }
        }
    }

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("rapp-svc take-over: current_exe: {e}");
            return 1;
        }
    };
    let Some((layout, to_version)) = Layout::of_exe(&exe) else {
        eprintln!("rapp-svc take-over: must run from <install>\\app-<version>\\rapp-svc.exe");
        return 1;
    };

    let mut sys = WinSystem;
    let mode = mode_arg.unwrap_or_else(|| {
        if sys.service().is_some()
            || sys.reg_get(SETTINGS_KEY, "Mode") == Some(RegValue::Sz("system".into()))
        {
            Mode::System
        } else {
            Mode::User
        }
    });

    let log_dir = match mode {
        Mode::System => rapp_svc_windows::service::system_log_dir(),
        Mode::User => rapp_net::log::log_dir(),
    };
    let log = Log::file(&log_dir, "svc.log");

    let mut from = from_arg;
    if is_install && from.is_none() {
        if let Some(cur) = switch::start_entry_version(&sys, mode) {
            if cur != to_version {
                from = Some(cur);
            }
        }
        // `rapp-svc install` runs before `take-over --install` and repoints the start entry to
        // `to_version`; recover the prior version from `<install>\current` if it differs.
        if from.is_none() {
            if let Ok(cur_txt) = std::fs::read_to_string(layout.current_file()) {
                if let Some(prev) = cur_txt.trim().strip_prefix("app-") {
                    if prev != to_version
                        && switch::version_ok(prev)
                        && layout
                            .version_dir(prev)
                            .join(rapp_update::winpkg::COMPLETE_MARK)
                            .is_file()
                    {
                        from = Some(prev.to_string());
                    }
                }
            }
        }
    }

    // In user mode `--install`, stop any already-running user supervisor cleanly even if
    // `--wait-pid` was not passed (e.g. upgrading via setup.exe over a running install).
    // In system mode `--install`, also stop any running user-mode supervisor for the current
    // account so the newly started Windows service does not collide on UDP 22028 / IPC 22029.
    let sid = rapp_net::win::current_user_sid().unwrap_or_default();
    let pipe = layout::pipe_name(mode, &sid);
    if is_install && mode == Mode::User && wait_pid.is_none() {
        if let Some(old_pid) = client::server_pid(&pipe) {
            if old_pid != std::process::id() {
                let _ = client::request(&pipe, &Request::Stop, Duration::from_secs(3));
                wait_pid = Some(old_pid);
                if from.is_none() {
                    // StopOld should still run so the old user supervisor releases its mutex.
                    let _ = sys.stop_pid(old_pid, Duration::from_secs(5));
                }
            }
        }
    }
    if is_install && mode == Mode::System {
        let _ = stop_running_user_supervisor(&mut sys);
        if from.is_none() {
            // If the service is already running (e.g. same-version reinstall), stop it before StartNew.
            if sys.service().is_some_and(|s| s.running) {
                let _ = sys.service_stop(Duration::from_secs(20));
            }
        }
    }

    let to_for_check = to_version.clone();
    let pipe_for_check = pipe.clone();
    let last_probe_err: std::sync::Arc<std::sync::Mutex<Option<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let last_err_for_check = last_probe_err.clone();
    let healthy = move |timeout: Duration| -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match client::request(&pipe_for_check, &Request::Status, Duration::from_secs(2)) {
                Ok(resp) => {
                    if resp.ok {
                        if let Some(st) = resp.status {
                            if st.version == to_for_check
                                && (st.running
                                    || (is_install && mode == Mode::System && st.owner.is_none()))
                            {
                                return true;
                            }
                            *last_err_for_check.lock().unwrap() = Some(format!(
                                "status not ready: version={} running={} owner={}",
                                st.version,
                                st.running,
                                st.owner.is_some()
                            ));
                        }
                    } else {
                        *last_err_for_check.lock().unwrap() = Some(format!(
                            "status error: {}",
                            resp.error.unwrap_or_else(|| "unknown".into())
                        ));
                    }
                }
                Err(e) => {
                    *last_err_for_check.lock().unwrap() = Some(e.to_string());
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        false
    };

    log.event(
        Lvl::Info,
        "svc_take_over_start",
        json!({"from": from, "to": to_version, "mode": mode, "install": is_install}),
    );

    let outcome = switch::take_over_with_pid(
        &mut sys,
        &layout,
        mode,
        from.as_deref(),
        &to_version,
        wait_pid,
        &healthy,
    );
    match outcome {
        Outcome::Switched => {
            log.event(Lvl::Info, "svc_take_over_ok", json!({"to": to_version}));
            log.flush();
            0
        }
        Outcome::WentBack { why } => {
            let detail = last_probe_err.lock().unwrap().clone();
            let msg = match detail {
                Some(d) => format!("{why} ({d})"),
                None => why,
            };
            log.event(
                Lvl::Warn,
                "svc_take_over_went_back",
                json!({"to": to_version, "from": from, "why": msg}),
            );
            log.flush();
            eprintln!("rapp-svc take-over: went back: {msg}");
            1
        }
        Outcome::Stuck { why } => {
            let detail = last_probe_err.lock().unwrap().clone();
            let msg = match detail {
                Some(d) => format!("{why} ({d})"),
                None => why,
            };
            log.event(
                Lvl::Error,
                "svc_take_over_stuck",
                json!({"to": to_version, "from": from, "why": msg}),
            );
            log.flush();
            eprintln!("rapp-svc take-over: stuck: {msg}");
            1
        }
    }
}

#[cfg(windows)]
fn stop_running_user_supervisor(sys: &mut rapp_svc_windows::system::WinSystem) -> Option<u32> {
    use rapp_svc_windows::client;
    use rapp_svc_windows::install::System;
    use rapp_svc_windows::layout;
    use rapp_svc_windows::proto::{Mode, Request};
    use std::time::Duration;

    let sid = rapp_net::win::current_user_sid().ok()?;
    let user_pipe = layout::pipe_name(Mode::User, &sid);
    let old_pid = client::server_pid(&user_pipe)?;
    if old_pid == std::process::id() {
        return None;
    }
    let _ = client::request(&user_pipe, &Request::Stop, Duration::from_secs(3));
    let _ = sys.stop_pid(old_pid, Duration::from_secs(5));
    Some(old_pid)
}

#[cfg(windows)]
fn stop_for_reinstall_cmd(args: &[String]) -> i32 {
    use rapp_svc_windows::install::System;
    use rapp_svc_windows::proto::Mode;
    use rapp_svc_windows::system::{stop_processes_in_dir, WinSystem};
    use std::path::PathBuf;
    use std::time::Duration;

    let mut mode = Mode::System;
    let mut target_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc stop-for-reinstall --mode system|user [--dir <path>]");
                    return 2;
                };
                mode = match v.as_str() {
                    "system" => Mode::System,
                    "user" => Mode::User,
                    _ => return 2,
                };
                i += 2;
            }
            "--dir" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("usage: rapp-svc stop-for-reinstall --mode system|user [--dir <path>]");
                    return 2;
                };
                target_dir = Some(PathBuf::from(v));
                i += 2;
            }
            other => {
                eprintln!("rapp-svc stop-for-reinstall: unknown argument '{other}'");
                return 2;
            }
        }
    }

    let mut sys = WinSystem;
    // Always stop any running user-mode supervisor for this user cleanly.
    let _ = stop_running_user_supervisor(&mut sys);
    if mode == Mode::System && sys.service().is_some() {
        // Stop via SCM cleanly so failure-action auto-restart is NOT triggered.
        let _ = sys.service_stop(Duration::from_secs(20));
    }
    if let Some(dir) = target_dir {
        if dir.is_dir() {
            // Preserve live text terminals (`rapp-term.exe` and its ConPTY `OpenConsole.exe`).
            stop_processes_in_dir(
                &dir,
                &["rapp-term.exe", "openconsole.exe"],
                Duration::from_secs(5),
            );
        }
    }
    0
}

#[cfg(windows)]
fn claim_owner_cmd() -> i32 {
    use rapp_svc_windows::client;
    use rapp_svc_windows::install::cleanup_user_mode_leftovers;
    use rapp_svc_windows::layout::pipe_name;
    use rapp_svc_windows::proto::{Mode, Request, Response};
    use rapp_svc_windows::system::WinSystem;
    use std::time::{Duration, Instant};

    // Runs as the original interactive user via `ExecAsOriginalUser`: ensure any
    // previous user-mode supervisor and HKCU autostart for THIS user are stopped
    // and removed before claiming ownership of the newly installed system service.
    let mut sys = WinSystem;
    let _ = stop_running_user_supervisor(&mut sys);
    cleanup_user_mode_leftovers(&mut sys);

    let pipe = pipe_name(Mode::System, "");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last_res = Err(client::ClientError::NotListening);
    while Instant::now() < deadline {
        last_res = client::request(&pipe, &Request::ClaimOwner, Duration::from_secs(5));
        if last_res.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    match last_res {
        Ok(resp) => {
            let line = serde_json::to_string(&resp).unwrap_or_default();
            println!("{line}");
            if resp.ok {
                // Wait briefly for `rapp-svc` to reopen its tightened pipe and start `rapp-service`.
                let wait_end = Instant::now() + Duration::from_secs(5);
                while Instant::now() < wait_end {
                    if let Ok(st_resp) =
                        client::request(&pipe, &Request::Status, Duration::from_secs(2))
                    {
                        if st_resp.ok && st_resp.status.as_ref().is_some_and(|s| s.running) {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                0
            } else if resp.error.as_deref() == Some("owner already set") {
                // Reinstall / upgrade over an already-owned machine is idempotent.
                0
            } else {
                1
            }
        }
        Err(e) => {
            let line = serde_json::to_string(&Response::err(&e.to_string())).unwrap_or_default();
            println!("{line}");
            1
        }
    }
}

#[cfg(windows)]
fn main() {
    rapp_net::win::console_utf8();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("service") => rapp_svc_windows::service::run(),
        Some("user") => rapp_svc_windows::user::run(),
        Some("ctl") => rapp_svc_windows::ctl::run(&args[1..]),
        Some("claim-owner") => claim_owner_cmd(),
        Some("install") => install_cmd(&args[1..]),
        Some("uninstall") => uninstall_cmd(&args[1..]),
        Some("take-over") => take_over_cmd(&args[1..]),
        Some("stop-for-reinstall") => stop_for_reinstall_cmd(&args[1..]),
        _ => {
            eprintln!("usage: rapp-svc <user|ctl|service|install|uninstall|claim-owner|take-over|stop-for-reinstall>");
            2
        }
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("rapp-svc: 只支持 Windows");
    std::process::exit(2);
}
