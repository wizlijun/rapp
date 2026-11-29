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
        Request::Sas,
        Request::Reattach,
        Request::FetchUpdate { version: "0.16.0".into() },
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
