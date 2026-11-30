//! Boundary invariants (spec §5.3, Plan D Task 13):
//! 1. No file under `host-windows/src/` outside `src/win/` contains `cfg(windows)`, `windows::` or `unsafe`.
//! 2. No file under `host-windows/src/` builds or parses wire/protocol bytes.
//! 3. `rust/host-core/src/` contains no `cfg(windows)` or `target_os`.

use std::fs;
use std::path::{Path, PathBuf};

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

fn strip_line_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn contains_standalone(haystack: &str, pat: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(rel) = haystack[start..].find(pat) {
        let idx = start + rel;
        let preceded_by_ident = idx > 0
            && (bytes[idx - 1].is_ascii_alphanumeric() || bytes[idx - 1] == b'_');
        if !preceded_by_ident {
            return true;
        }
        start = idx + 1;
    }
    false
}

#[test]
fn portable_src_has_no_windows_or_unsafe() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_dir = crate_dir.join("src");
    let win_dir = src_dir.join("win");
    let helper_dir = src_dir.join("helper");
    let helper_proto = helper_dir.join("proto.rs");

    let mut files = Vec::new();
    collect_rs(&src_dir, &mut files);
    assert!(!files.is_empty());

    let forbidden = ["cfg(windows)", "windows::", "unsafe"];
    for file in files {
        // `src/win/*` and Windows-only `src/helper/{mod,client,server}.rs` may use Win32/unsafe;
        // `src/helper/proto.rs` and every other crate-root module must stay strictly portable.
        if file.starts_with(&win_dir) || (file.starts_with(&helper_dir) && file != helper_proto) {
            continue;
        }
        let body = fs::read_to_string(&file).expect("read source file");
        let code = strip_line_comments(&body);
        for pat in forbidden {
            assert!(
                !contains_standalone(&code, pat),
                "portable file {} must not contain `{pat}`",
                file.display()
            );
        }
    }
}

#[test]
fn host_windows_never_builds_protocol_bytes() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_dir = crate_dir.join("src");

    let mut files = Vec::new();
    collect_rs(&src_dir, &mut files);

    let forbidden = [
        "rapp_wire",
        "Message::encode",
        "MessageParser",
        "FrameEncoder",
        "DeflateStream",
        "encode_frame",
        "wire::",
    ];
    for file in files {
        let body = fs::read_to_string(&file).expect("read source file");
        let code = strip_line_comments(&body);
        for pat in forbidden {
            assert!(
                !code.contains(pat),
                "host-windows file {} must not touch protocol/wire encoding (`{pat}`)",
                file.display()
            );
        }
    }
}

#[test]
fn host_core_has_no_os_checks() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let host_core_src = crate_dir.parent().unwrap().join("host-core").join("src");
    assert!(host_core_src.is_dir(), "expected {}", host_core_src.display());

    let mut files = Vec::new();
    collect_rs(&host_core_src, &mut files);
    assert!(!files.is_empty());

    let forbidden = ["cfg(windows)", "target_os", "windows::", "libc::"];
    for file in files {
        let body = fs::read_to_string(&file).expect("read host-core source");
        let code = strip_line_comments(&body);
        for pat in forbidden {
            assert!(
                !code.contains(pat),
                "host-core file {} must not contain `{pat}`",
                file.display()
            );
        }
    }
}
