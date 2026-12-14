//! Automated Phase F architectural & security boundary checks (Plan F Task 8 Step 2,
//! spec §5.3 Boundary 3, §18.2 #3, #9). Runs on every OS (macOS, Linux, Windows).

use std::fs;
use std::path::{Path, PathBuf};

use rapp_svc_windows::proto::Request;

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

#[test]
fn only_elevate_rs_starts_processes_across_sessions() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let rust_root = crate_dir.parent().expect("rust/ workspace root");
    let elevate_rs = crate_dir.join("src").join("elevate.rs");
    assert!(elevate_rs.is_file(), "expected {}", elevate_rs.display());

    let apis = [
        "CreateProcessAsUserW",
        "WTSQueryUserToken",
        "SetTokenInformation",
        "DuplicateTokenEx",
        "LogonUser",
    ];

    let mut checked = 0usize;
    for entry in fs::read_dir(rust_root).expect("read rust/").flatten() {
        let src_dir = entry.path().join("src");
        if !src_dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_rs(&src_dir, &mut files);
        for file in files {
            checked += 1;
            let body = fs::read_to_string(&file).expect("read .rs");
            if file == elevate_rs {
                continue;
            }
            for api in apis {
                assert!(
                    !body.contains(api),
                    "Boundary 3 violation: `{api}` found outside rust/svc-windows/src/elevate.rs in {}",
                    file.display()
                );
            }
        }
    }
    assert!(checked > 20, "expected to scan workspace crates, only saw {checked} files");
}

#[test]
fn helper_server_has_no_file_network_or_process_calls() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let rust_root = crate_dir.parent().expect("rust/ workspace root");
    let server_rs = rust_root
        .join("host-windows")
        .join("src")
        .join("helper")
        .join("server.rs");
    let body = fs::read_to_string(&server_rs).expect("read host-windows/src/helper/server.rs");

    let forbidden = [
        "std::fs",
        "std::net",
        "tokio::net",
        "Command",
        "CreateProcess",
        "TerminateProcess",
    ];
    for pat in forbidden {
        assert!(
            !body.contains(pat),
            "helper/server.rs boundary violation (§18.2 #9): found `{pat}`"
        );
    }
}

fn check_no_identity_keys(v: &serde_json::Value, variant_desc: &str) {
    let forbidden_keys = ["sid", "user", "session", "path", "exe"];
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map {
                assert!(
                    !forbidden_keys.iter().any(|fk| k.eq_ignore_ascii_case(fk)),
                    "Request::{variant_desc} serialized forbidden identity key `{k}`"
                );
                check_no_identity_keys(val, variant_desc);
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                check_no_identity_keys(item, variant_desc);
            }
        }
        _ => {}
    }
}

#[test]
fn requests_carry_no_identity() {
    let variants = vec![
        Request::Status,
        Request::Start,
        Request::Stop,
        Request::Restart,
        Request::ClaimOwner,
        Request::Helper { pipe: r"\\.\pipe\rapp-helper.1.2.0123456789abcdef0123456789abcdef".into() },
        Request::SpawnHost { args: vec!["serve".into(), "--app".into(), "desktop:".into()] },
        Request::SpawnTerm { args: vec!["run".into()], cwd: Some(r"C:\work".into()), background: true },
        Request::Sas,
        Request::Reattach,
        Request::FetchUpdate { version: "0.16.0".into(), proxy: None },
        Request::ApplyUpdate { version: "0.16.0".into(), confirm: true },
        Request::Rollback,
    ];

    for req in &variants {
        // Exhaustive match so adding a new Request variant fails to compile until covered here.
        let name = match req {
            Request::Status => "Status",
            Request::Start => "Start",
            Request::Stop => "Stop",
            Request::Restart => "Restart",
            Request::ClaimOwner => "ClaimOwner",
            Request::Helper { .. } => "Helper",
            Request::SpawnHost { .. } => "SpawnHost",
            Request::SpawnTerm { .. } => "SpawnTerm",
            Request::Sas => "Sas",
            Request::Reattach => "Reattach",
            Request::FetchUpdate { .. } => "FetchUpdate",
            Request::ApplyUpdate { .. } => "ApplyUpdate",
            Request::Rollback => "Rollback",
        };
        let val = serde_json::to_value(req).expect("serialize Request");
        check_no_identity_keys(&val, name);
    }
}

#[test]
fn inno_script_changes_no_system_setting() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = crate_dir
        .parent()
        .and_then(Path::parent)
        .expect("repo root");
    let iss = repo_root.join("installer").join("windows").join("rapp.iss");
    let body = fs::read_to_string(&iss).expect("read installer/windows/rapp.iss");
    let lower = body.to_ascii_lowercase();

    for section in ["[registry]", "[icons]", "[ini]"] {
        assert!(
            !lower.contains(section),
            "rapp.iss boundary violation (§18.1 #6): forbidden section {section}"
        );
    }
    for word in ["sc.exe", "netsh", "reg add", "setx", "regwrite"] {
        assert!(
            !lower.contains(word),
            "rapp.iss boundary violation (§18.1 #6): forbidden token `{word}`"
        );
    }

    // Default double-click installs with the Windows system service (no Inno `dialog` override,
    // which would silently trap upgrades from a prior HKCU per-user install back into user mode).
    assert!(
        lower.contains("privilegesrequired=admin"),
        "rapp.iss must default to admin (system service) mode"
    );
    assert!(
        lower.contains("privilegesrequiredoverridesallowed=commandline")
            && !lower.contains("privilegesrequiredoverridesallowed=dialog"),
        "rapp.iss must only allow commandline /CURRENTUSER override, not dialog"
    );
    assert!(
        lower.contains("usepreviousprivileges=no"),
        "rapp.iss must set UsePreviousPrivileges=no so prior HKCU installs never override admin mode"
    );
    assert!(
        lower.contains("preparetoinstall"),
        "rapp.iss must stop running services before overwriting an existing version directory"
    );
}

#[test]
fn only_system32_tools_are_run() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let rust_root = crate_dir.parent().expect("rust/ root");

    // 1. Verify System32 helpers use GetSystemDirectoryW (never PATH / env vars).
    let update_runner = fs::read_to_string(rust_root.join("update").join("src").join("runner.rs"))
        .expect("read rust/update/src/runner.rs");
    assert!(update_runner.contains("GetSystemDirectoryW"));
    assert!(update_runner.contains("curl.exe"));
    assert!(update_runner.contains("tar.exe"));

    let svc_system = fs::read_to_string(crate_dir.join("src").join("system.rs"))
        .expect("read rust/svc-windows/src/system.rs");
    assert!(svc_system.contains("GetSystemDirectoryW"));
    assert!(svc_system.contains("netsh.exe"));

    // 2. Scan non-test source of `rust/svc-windows/src` and `rust/update/src` for any direct
    //    `Command::new` or `rapp_net::proc::command` invocation.
    let allowed_args = [
        "rapp_net::proc::command(&netsh)",
        "rapp_net::proc::command(exe)",
        "rapp_net::proc::command(&exe)",
        "rapp_net::proc::command(prog)",
    ];
    let forbidden_bare = [
        "Command::new(\"curl",
        "Command::new(\"tar",
        "Command::new(\"netsh",
        "Command::new(\"sc",
        "Command::new(\"cmd",
        "Command::new(\"powershell",
        "command(\"curl",
        "command(\"tar",
        "command(\"netsh",
        "command(\"sc",
        "command(\"cmd",
        "command(\"powershell",
    ];

    for dir in [crate_dir.join("src"), rust_root.join("update").join("src")] {
        let mut files = Vec::new();
        collect_rs(&dir, &mut files);
        for file in files {
            let full = fs::read_to_string(&file).expect("read .rs");
            // Only scan non-test production code (before `#[cfg(test)]`).
            let prod = full.split("#[cfg(test)]").next().unwrap_or(&full);
            for pat in forbidden_bare {
                assert!(
                    !prod.contains(pat),
                    "forbidden bare process invocation `{pat}` in {}",
                    file.display()
                );
            }
            for (lineno, line) in prod.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with("//") {
                    continue;
                }
                assert!(
                    !trimmed.contains("Command::new("),
                    "use rapp_net::proc::command with full path instead of Command::new in {}:{}",
                    file.display(),
                    lineno + 1
                );
                if trimmed.contains("rapp_net::proc::command(") {
                    assert!(
                        allowed_args.iter().any(|ok| trimmed.contains(ok)),
                        "unexpected process launch `{trimmed}` in {}:{}",
                        file.display(),
                        lineno + 1
                    );
                }
            }
        }
    }
}

#[test]
fn update_requests_carry_only_a_version() {
    let cases = vec![
        Request::FetchUpdate {
            version: "0.16.3".into(),
            proxy: None,
        },
        Request::FetchUpdate {
            version: "0.16.3".into(),
            proxy: Some("socks5://127.0.0.1:1080".into()),
        },
        Request::ApplyUpdate {
            version: "0.16.3".into(),
            confirm: false,
        },
        Request::ApplyUpdate {
            version: "0.16.3".into(),
            confirm: true,
        },
        Request::Rollback,
    ];
    let allowed = ["op", "version", "confirm", "proxy"];
    for req in cases {
        let val = serde_json::to_value(&req).expect("serialize update Request");
        let obj = val.as_object().expect("Request serializes as JSON object");
        for k in obj.keys() {
            assert!(
                allowed.contains(&k.as_str()),
                "update request {req:?} serialized unexpected key `{k}`"
            );
        }
    }
}
