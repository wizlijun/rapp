//! Pure Windows upgrade package naming, URL allow-list, and unpack-and-verify logic.
//! Compiles and tests on every OS (macOS, Linux, Windows).

use crate::fetch::{sha256_file, Failure, Stage};
use crate::runner::{tar, Runner};
use crate::said;
use serde_json::json;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

pub const RELEASE_PREFIX: &str = "https://github.com/wizlijun/rapp/releases/download/";
pub const COMPLETE_MARK: &str = ".complete";

/// Required files inside a Windows `app-<version>\` directory.
pub const REQUIRED: [&str; 13] = [
    "rapp-gui.exe",
    "rapp-svc.exe",
    "rapp-service.exe",
    "rapp-hub.exe",
    "rapp-host.exe",
    "rapp-session.exe",
    "rapp-term.exe",
    "rapp-center.exe",
    "rapp-speech.exe",
    "rapp-cli.exe",
    "conpty.dll",
    "OpenConsole.exe",
    "VERSION",
];

/// Expected archive name for a Windows release.
pub fn package_name(version: &str) -> String {
    format!("rapp-{version}-windows-x64.zip")
}

/// Returns `"https://<host>/"` (including optional `:port`) for a valid `https://` URL.
pub fn site_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let slash = rest.find('/')?;
    let auth = &rest[..slash];
    if auth.is_empty()
        || auth.bytes().any(|b| {
            b <= 0x20 || matches!(b, b'@' | b'?' | b'#' | b'\\' | b'/')
        })
    {
        return None;
    }
    Some(&url[..8 + slash + 1])
}

/// Checks whether `asset_url` is permitted for a Windows upgrade download.
/// Without an override, must start with [`RELEASE_PREFIX`]. With an override manifest URL,
/// must live on the exact same `https://<host>/` site as the override URL.
pub fn address_allowed(asset_url: &str, override_url: Option<&str>) -> bool {
    if asset_url.bytes().any(|b| b <= 0x20) {
        return false;
    }
    let Some(asset_site) = site_of(asset_url) else {
        return false;
    };
    match override_url.filter(|s| !s.is_empty()) {
        Some(ov) => {
            let Some(ov_site) = site_of(ov) else {
                return false;
            };
            asset_site == ov_site && asset_url.starts_with(ov_site)
        }
        None => asset_site == "https://github.com/" && asset_url.starts_with(RELEASE_PREFIX),
    }
}

fn valid_version_str(v: &str) -> bool {
    let mut count = 0usize;
    for g in v.split('.') {
        if g.is_empty() || g.len() > 6 || !g.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        count += 1;
    }
    (1..=4).contains(&count)
}

fn safe_rel_path(rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return None;
    }
    let normalized = rel.replace('\\', "/");
    let p = Path::new(&normalized);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn fail(stage: Stage, reason: impl Into<String>) -> Failure {
    Failure { stage, reason: reason.into() }
}

/// A failed check of the package: fixed words with their code.
fn bad(code: &str, zh: &str) -> Failure {
    fail(Stage::Verify, said::say(code, json!({}), zh))
}

/// 「升级包缺少 …」 (`name` is a file name).
fn missing(name: &str) -> Failure {
    fail(Stage::Verify, said::say("upd_pkg_missing", json!({"name": name}), format!("升级包缺少 {name}")))
}

/// Unpacks `zip` into `<install>\.incoming-<version>`, checks `VERSION`, [`REQUIRED`], and
/// `FILES.sha256`, writes [`COMPLETE_MARK`], and renames to `<install>\app-<version>`.
/// If `<install>\app-<version>` already has [`COMPLETE_MARK`], returns it without running `tar`.
pub fn unpack(r: &dyn Runner, zip: &Path, install: &Path, version: &str) -> Result<PathBuf, Failure> {
    if !valid_version_str(version) {
        return Err(bad("upd_version_invalid", "版本号不对"));
    }
    let final_dir = install.join(format!("app-{version}"));
    if final_dir.join(COMPLETE_MARK).is_file() {
        return Ok(final_dir);
    }

    let incoming = install.join(format!(".incoming-{version}"));
    let cleanup = |p: &Path| {
        let _ = std::fs::remove_dir_all(p);
    };
    cleanup(&incoming);
    std::fs::create_dir_all(&incoming).map_err(|_| bad("upd_no_temp_dir", "建不了临时目录"))?;

    let args = vec![
        "-xf".to_string(),
        zip.display().to_string(),
        "-C".to_string(),
        incoming.display().to_string(),
    ];
    let out = match r.run(&tar(), &args) {
        Ok(o) => o,
        Err(_) => {
            cleanup(&incoming);
            return Err(bad("upd_no_tar", "无法运行 tar"));
        }
    };
    if out.code != 0 {
        cleanup(&incoming);
        return Err(fail(
            Stage::Verify,
            said::say("upd_untar_failed", json!({"exit": out.code.to_string()}), format!("解包失败（退出码 {}）", out.code)),
        ));
    }

    let got_version = match std::fs::read_to_string(incoming.join("VERSION")) {
        Ok(s) => s.trim().to_string(),
        Err(_) => {
            cleanup(&incoming);
            return Err(missing("VERSION"));
        }
    };
    if got_version != version {
        cleanup(&incoming);
        return Err(bad("upd_pkg_version_mismatch", "包里的版本号不匹配"));
    }

    for name in REQUIRED {
        if !incoming.join(name).is_file() {
            cleanup(&incoming);
            return Err(missing(name));
        }
    }

    let sums_text = match std::fs::read_to_string(incoming.join("FILES.sha256")) {
        Ok(s) => s,
        Err(_) => {
            cleanup(&incoming);
            return Err(missing("FILES.sha256"));
        }
    };

    let mut verified_files = HashSet::new();
    let mut entries = 0usize;
    for raw_line in sums_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((hash, rest)) = line.split_once(char::is_whitespace) else {
            cleanup(&incoming);
            return Err(bad("upd_sums_bad_line", "FILES.sha256 格式不对"));
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            cleanup(&incoming);
            return Err(bad("upd_sums_bad_hash", "FILES.sha256 摘要格式不对"));
        }
        let rel_str = rest.trim_start().strip_prefix('*').unwrap_or(rest.trim_start());
        let Some(rel) = safe_rel_path(rel_str) else {
            cleanup(&incoming);
            return Err(bad("upd_sums_bad_path", "FILES.sha256 路径非法"));
        };
        let target = incoming.join(&rel);
        let actual = match sha256_file(&target) {
            Ok(h) => h,
            Err(_) => {
                cleanup(&incoming);
                return Err(bad("upd_sums_unreadable_file", "FILES.sha256 列出的文件读不到"));
            }
        };
        if !actual.eq_ignore_ascii_case(hash) {
            cleanup(&incoming);
            return Err(bad("upd_pkg_check_failed", "升级包文件校验失败"));
        }
        verified_files.insert(rel_str.replace('\\', "/"));
        entries += 1;
    }
    if entries == 0 {
        cleanup(&incoming);
        return Err(bad("upd_sums_empty", "FILES.sha256 为空"));
    }
    for name in REQUIRED {
        if !verified_files.contains(name) {
            cleanup(&incoming);
            return Err(fail(Stage::Verify, said::say("upd_sums_missing", json!({"name": name}), format!("FILES.sha256 未覆盖 {name}"))));
        }
    }

    if std::fs::write(incoming.join(COMPLETE_MARK), format!("{version}\n")).is_err() {
        cleanup(&incoming);
        return Err(bad("upd_mark_failed", "写完成标记失败"));
    }

    if final_dir.exists() {
        let _ = std::fs::remove_dir_all(&final_dir);
    }
    if r.rename(&incoming, &final_dir).is_err() {
        cleanup(&incoming);
        return Err(fail(Stage::Install, said::say("upd_move_version_dir", json!({}), "移动版本目录失败")));
    }

    Ok(final_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{arg_after, FakeRunner};
    use crate::runner::Out;

    fn populate_good(dir: &Path, version: &str) {
        let mut sums = String::new();
        for name in REQUIRED {
            let content = if name == "VERSION" {
                format!("{version}\n")
            } else {
                format!("binary-{name}-{version}")
            };
            let p = dir.join(name);
            std::fs::write(&p, &content).unwrap();
            let h = sha256_file(&p).unwrap();
            sums.push_str(&format!("{h}  {name}\n"));
        }
        std::fs::write(dir.join("FILES.sha256"), sums).unwrap();
    }

    #[test]
    fn package_name_format() {
        assert_eq!(package_name("0.16.3"), "rapp-0.16.3-windows-x64.zip");
    }

    #[test]
    fn address_allowed_table() {
        // Default release prefix
        assert!(address_allowed(
            "https://github.com/wizlijun/rapp/releases/download/v0.16.3/rapp-0.16.3-windows-x64.zip",
            None
        ));
        assert!(!address_allowed(
            "https://github.com/wizlijun/rapp-evil/releases/download/v0.16.3/rapp-0.16.3-windows-x64.zip",
            None
        ));
        assert!(!address_allowed(
            "http://github.com/wizlijun/rapp/releases/download/v0.16.3/rapp-0.16.3-windows-x64.zip",
            None
        ));
        assert!(!address_allowed(
            "https://evil.example/wizlijun/rapp/releases/download/v0.16.3/rapp.zip",
            None
        ));

        // Override site
        let ov = Some("https://mirror.example/x/latest.json");
        assert!(address_allowed("https://mirror.example/y.zip", ov));
        assert!(!address_allowed(
            "https://github.com/wizlijun/rapp/releases/download/v0.16.3/rapp.zip",
            ov
        ));
        assert!(!address_allowed("https://mirror.example.evil/y.zip", ov));
        assert!(!address_allowed("http://mirror.example/y.zip", ov));
        assert!(!address_allowed("https://user@mirror.example/y.zip", ov));

        // Port-bearing local HTTPS test server
        let local_ov = Some("https://127.0.0.1:8443/latest.json");
        assert!(address_allowed("https://127.0.0.1:8443/rapp-0.16.3-windows-x64.zip", local_ov));
        assert!(!address_allowed("https://127.0.0.1:9999/rapp-0.16.3-windows-x64.zip", local_ov));
    }

    #[test]
    fn unpack_checks() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("pkg.zip");
        std::fs::write(&zip, b"fakezip").unwrap();
        let tar_bin = tar();

        // 1. VERSION mismatch -> Verify failure and incoming removed
        let r = FakeRunner::new().on(&tar_bin, |a| {
            let out_dir = Path::new(arg_after(a, "-C").unwrap());
            populate_good(out_dir, "0.99.9");
            Out::ok("")
        });
        let err = unpack(&r, &zip, d.path(), "0.16.3").unwrap_err();
        assert_eq!(err.stage, Stage::Verify);
        assert!(!d.path().join(".incoming-0.16.3").exists());
        assert!(!d.path().join("app-0.16.3").exists());

        // 2. Missing required file -> Verify failure and incoming removed
        let r = FakeRunner::new().on(&tar_bin, |a| {
            let out_dir = Path::new(arg_after(a, "-C").unwrap());
            populate_good(out_dir, "0.16.3");
            std::fs::remove_file(out_dir.join("conpty.dll")).unwrap();
            Out::ok("")
        });
        let err = unpack(&r, &zip, d.path(), "0.16.3").unwrap_err();
        assert_eq!(err.stage, Stage::Verify);
        assert!(!d.path().join(".incoming-0.16.3").exists());

        // 3. Corrupted hash in FILES.sha256 -> Verify failure and incoming removed
        let r = FakeRunner::new().on(&tar_bin, |a| {
            let out_dir = Path::new(arg_after(a, "-C").unwrap());
            populate_good(out_dir, "0.16.3");
            std::fs::write(out_dir.join("rapp-cli.exe"), b"tampered").unwrap();
            Out::ok("")
        });
        let err = unpack(&r, &zip, d.path(), "0.16.3").unwrap_err();
        assert_eq!(err.stage, Stage::Verify);
        assert!(!d.path().join(".incoming-0.16.3").exists());

        // 4. Good package -> renamed to app-0.16.3 with COMPLETE_MARK
        let r = FakeRunner::new().on(&tar_bin, |a| {
            let out_dir = Path::new(arg_after(a, "-C").unwrap());
            populate_good(out_dir, "0.16.3");
            Out::ok("")
        });
        let got = unpack(&r, &zip, d.path(), "0.16.3").unwrap();
        assert_eq!(got, d.path().join("app-0.16.3"));
        assert!(got.join(COMPLETE_MARK).is_file());
        assert!(!d.path().join(".incoming-0.16.3").exists());
    }

    #[test]
    fn unpack_refuses_existing_complete_version() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("pkg.zip");
        let existing = d.path().join("app-0.16.3");
        std::fs::create_dir_all(&existing).unwrap();
        std::fs::write(existing.join(COMPLETE_MARK), "0.16.3\n").unwrap();

        let r = FakeRunner::new(); // tar not scripted: any call would fail
        let got = unpack(&r, &zip, d.path(), "0.16.3").unwrap();
        assert_eq!(got, existing);
        assert!(r.calls().is_empty());
    }
}
