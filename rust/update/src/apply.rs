//! Verifying a downloaded app, swapping it into place, and the marker the next service reads.

use crate::fetch::{Failure, Stage};
use crate::runner::{Runner, CODESIGN, DITTO, LSREGISTER, PLUTIL};
use crate::{canonical_version, parse_dr};
use crate::{clock, said};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io;
use std::path::{Path, PathBuf};

pub const MARKER: &str = "update-applied.json";

/// The kept version's name in `previous/`. Not `.app`: moved out of /Applications by rename, a
/// `rapp.app` kept Launch Services' record, and login reopened it next to the new version.
const PREVIOUS_APP: &str = "rapp.backup";
/// Where versions before 0.15.25 kept it.
const LEGACY_PREVIOUS_APP: &str = "rapp.app";
/// The old previous set aside during a swap (not `.app` either).
pub const ASIDE: &str = ".rapp-old.backup";
/// The aside name before 0.15.25; a leftover by that name still blocks installs.
pub const LEGACY_ASIDE: &str = ".rapp-old.app";

pub fn previous_app(previous_dir: &Path) -> PathBuf {
    previous_dir.join(PREVIOUS_APP)
}

/// Drops Launch Services' record of `app`, so nothing opens it by bundle id. Best effort.
fn unregister(r: &dyn Runner, app: &Path) {
    let _ = r.run(LSREGISTER, &["-u".into(), s(app)]);
}

/// A `previous/rapp.app` kept by an older version: unregistered, then renamed to the backup name
/// unless a backup is already there (then it stays put; nothing is deleted).
pub fn adopt_legacy_previous(r: &dyn Runner, previous_dir: &Path) {
    let legacy = previous_dir.join(LEGACY_PREVIOUS_APP);
    if !legacy.is_dir() {
        return;
    }
    unregister(r, &legacy);
    let backup = previous_app(previous_dir);
    if !backup.exists() {
        let _ = std::fs::rename(&legacy, &backup);
    }
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

fn fail(reason: impl Into<String>) -> Failure {
    Failure { stage: Stage::Verify, reason: reason.into() }
}

/// Fixed words with their code (no blanks).
fn say(code: &str, zh: &str) -> String {
    said::say(code, json!({}), zh)
}

fn remove_dir(p: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// `CFBundleShortVersionString` via plutil (works on binary plists too).
pub fn bundle_version(r: &dyn Runner, app: &Path) -> Option<String> {
    let plist = app.join("Contents/Info.plist");
    let args = ["-extract", "CFBundleShortVersionString", "raw", "-o", "-"].iter().map(|a| a.to_string());
    let o = r.run(PLUTIL, &args.chain([s(&plist)]).collect::<Vec<_>>()).ok().filter(|o| o.code == 0)?;
    let v = o.stdout.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// The designated requirement; codesign prints it on either stream depending on version.
pub fn designated(r: &dyn Runner, app: &Path) -> Option<String> {
    designated_and_clock(r, app).0
}

/// [`designated`], and whether codesign said this computer's clock is behind the signature (sf-clock).
pub fn designated_and_clock(r: &dyn Runner, app: &Path) -> (Option<String>, bool) {
    let Ok(o) = r.run(CODESIGN, &["-d".into(), "-r-".into(), s(app)]) else { return (None, false) };
    let both = format!("{}\n{}", o.stdout, o.stderr);
    (parse_dr(&both), clock::clock_said(&both))
}

/// The new version may replace the current one only if both carry the same designated requirement,
/// or the new one differs only by the one-way bundle id switch `LEGACY_BUNDLE_ID` →
/// `APP_STORE_BUNDLE_ID`: the same `identifier "…" and …` shape with everything after the
/// identifier (anchor, certificates, team) byte for byte the same.
pub fn same_signer(current_dr: &str, new_dr: &str) -> bool {
    if current_dr.is_empty() {
        return false;
    }
    if current_dr == new_dr {
        return true;
    }
    let old = format!("identifier \"{}\" and ", crate::LEGACY_BUNDLE_ID);
    let new = format!("identifier \"{}\" and ", crate::APP_STORE_BUNDLE_ID);
    match (current_dr.strip_prefix(&old), new_dr.strip_prefix(&new)) {
        (Some(a), Some(b)) => !a.is_empty() && a == b,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub app: PathBuf,
    /// The new app's designated requirement differs from the running one: manual install only.
    pub signature_changed: bool,
    /// codesign said this computer's clock is behind the signature (sf-clock): what it said of the signature is not to
    /// be trusted, so `signature_changed` stays false and nothing goes in until the clock is right.
    pub clock: bool,
}

/// Unpacks `zip` into `<dir>/<x.y.z>/` and checks signature, version and designated requirement.
pub fn verify(r: &dyn Runner, zip: &Path, dir: &Path, version: &str, current_dr: &str) -> Result<Verified, Failure> {
    let v = canonical_version(version).ok_or_else(|| fail(say("upd_bad_version", "版本号无法解析")))?;
    let dest = dir.join(&v);
    remove_dir(&dest).map_err(|_| fail(say("upd_old_unzip_dir", "清不掉旧的解压目录")))?;
    let o = r.run(DITTO, &["-x".into(), "-k".into(), s(zip), s(&dest)]).map_err(|_| fail(say("upd_no_ditto", "无法运行 ditto")))?;
    if o.code != 0 {
        return Err(fail(said::say(
            "upd_unzip_failed",
            json!({"exit": o.code.to_string()}),
            format!("解压失败（ditto 退出码 {}）", o.code),
        )));
    }
    let app = dest.join("rapp.app");
    if !app.is_dir() {
        return Err(fail(say("upd_no_app_in_zip", "包里没有 rapp.app")));
    }
    let clock_verify = check_signature(r, &app)?;
    let got = bundle_version(r, &app).ok_or_else(|| fail(say("upd_new_version_unreadable", "读不到新版的版本号")))?;
    if got != v {
        let got: String = got.chars().take(32).collect();
        return Err(fail(said::say("upd_zip_version", json!({"got": &got, "want": &v}), format!("包里的版本是 {got}，不是 {v}"))));
    }
    let (dr, clock_dr) = designated_and_clock(r, &app);
    let clock = clock_verify || clock_dr;
    let signature_changed = !clock && !same_signer(current_dr, dr.as_deref().unwrap_or_default());
    Ok(Verified { app, signature_changed, clock })
}

/// `codesign --verify`: Ok(true) when it failed, or warned, because this computer's clock is behind the signature
/// (sf-clock); a failure for anything else is a bad signature.
fn check_signature(r: &dyn Runner, app: &Path) -> Result<bool, Failure> {
    let args = ["--verify".into(), "--deep".into(), "--strict".into(), s(app)];
    let o = r.run(CODESIGN, &args).map_err(|_| fail(say("upd_no_codesign", "无法运行 codesign")))?;
    let clock = clock::clock_said(&format!("{}\n{}", o.stdout, o.stderr));
    if o.code != 0 && !clock {
        return Err(fail(say("upd_bad_signature", "签名校验没通过")));
    }
    Ok(clock)
}

/// Signature check only: used for going back to `previous/`, an app this machine already ran.
pub fn verify_local(r: &dyn Runner, app: &Path) -> Result<(), Failure> {
    let args = ["--verify".into(), "--deep".into(), "--strict".into(), s(app)];
    let o = r.run(CODESIGN, &args).map_err(|_| fail(say("upd_no_codesign", "无法运行 codesign")))?;
    if o.code != 0 {
        return Err(fail(say("upd_bad_signature", "签名校验没通过")));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// The bundle or its folder is not writable by this user.
    NeedsAdmin,
    Failed(String),
}

/// Rename; across volumes (EXDEV) copy with ditto and delete the source. If the source can't be
/// fully deleted, the copy is put back over it and removed, so `from` stays whole. Never writes
/// into an existing `to` (a ditto there would merge two versions).
fn move_dir(r: &dyn Runner, from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    match r.rename(from, to) {
        Err(e) if e.raw_os_error() == Some(18) => {
            let o = r.run(DITTO, &[s(from), s(to)])?;
            if o.code != 0 {
                let _ = remove_dir(to);
                return Err(io::Error::other(format!("ditto 退出码 {}", o.code)));
            }
            if let Err(e) = std::fs::remove_dir_all(from) {
                if matches!(r.run(DITTO, &[s(to), s(from)]), Ok(o) if o.code == 0) {
                    let _ = remove_dir(to);
                }
                return Err(e);
            }
            Ok(())
        }
        res => res,
    }
}

/// Copies `from` to a missing `to` with ditto, leaving `from` whole; a partial copy is removed.
fn copy_back(r: &dyn Runner, from: &Path, to: &Path) -> bool {
    match r.run(DITTO, &[s(from), s(to)]) {
        Ok(o) if o.code == 0 => true,
        _ => {
            let _ = remove_dir(to);
            false
        }
    }
}

/// Swaps `new_app` into `bundle`, keeping the replaced app as [`previous_app`] (K12), unregistered.
/// Rolling back is the same call with `new_app = previous_app(previous_dir)` (K13).
///
/// Failure paths never delete anything that may be the only whole copy of a version: putting a
/// complete app back at `bundle` comes first, then the old previous and the staged app go back
/// where they were; whatever can't go back is left in place and named in the reason.
pub fn install(r: &dyn Runner, new_app: &Path, bundle: &Path, previous_dir: &Path) -> Result<(), InstallError> {
    let failed = |m: &str| InstallError::Failed(m.to_string());
    let admin_or = |e: &io::Error, m: &str| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            InstallError::NeedsAdmin
        } else {
            failed(m)
        }
    };
    let staging = bundle.parent().ok_or_else(|| failed(&say("upd_bad_location", "安装位置不对")))?.join(".rapp-new.app");
    let prev = previous_app(previous_dir);
    // The old previous waits here until the swap has succeeded.
    let aside = previous_dir.join(ASIDE);

    // ① stage the new app next to the bundle, on the same volume. move_dir cleans up after itself.
    remove_dir(&staging).map_err(|e| admin_or(&e, &say("upd_staging_stuck", "清不掉上次留下的 .rapp-new.app")))?;
    move_dir(r, new_app, &staging).map_err(|e| admin_or(&e, &say("upd_cannot_move_new", "搬不动新版")))?;

    // Puts the old previous and the staged app back; `e` decides NeedsAdmin only when nothing is left over.
    let undo = |m: &str, e: Option<&io::Error>| {
        let mut left = Vec::new();
        if aside.exists() && (prev.exists() || std::fs::rename(&aside, &prev).is_err()) {
            left.push(say("upd_left_old_previous", "原来的上一版留在 previous/.rapp-old.backup"));
        }
        if move_dir(r, &staging, new_app).is_err() {
            left.push(say("upd_left_new", "要装的那一版留在 .rapp-new.app"));
        }
        match e {
            _ if !left.is_empty() => {
                let parts: Vec<&str> = std::iter::once(m).chain(left.iter().map(String::as_str)).collect();
                InstallError::Failed(said::join(&parts, "；"))
            }
            Some(e) => admin_or(e, m),
            None => failed(m),
        }
    };

    // ② keep only one previous version: set the old one aside (deleted only after ④).
    let cleared = remove_dir(&aside).and_then(|_| std::fs::create_dir_all(previous_dir)).and_then(|_| {
        match std::fs::rename(&prev, &aside) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            res => res,
        }
    });
    if cleared.is_err() {
        return Err(undo(&say("upd_previous_stuck", "清不掉 previous 里的旧版"), None));
    }

    // ③ move the current app aside. If move_dir left a copy at `prev`, `bundle` may be incomplete.
    if let Err(e) = move_dir(r, bundle, &prev) {
        if prev.exists() {
            return Err(undo(&say("upd_current_partial", "当前版没搬完整，完整的一份在 previous 里"), None));
        }
        return Err(undo(&say("upd_cannot_move_current", "搬不动当前版"), Some(&e)));
    }

    // ④ the atomic swap; on failure put the current app back at `bundle` first. Whatever else
    // fails, `bundle` must not stay empty: the system service's launchd jobs point into it.
    if r.rename(&staging, bundle).is_err() {
        let m = if move_dir(r, &prev, bundle).is_ok() {
            say("upd_swap_restored", "换上新版失败，已还原")
        } else if std::fs::symlink_metadata(bundle).is_ok() {
            // move_dir could not clean up after itself; leave what is there alone.
            say("upd_swap_left_previous", "换上新版失败，当前版留在 previous 里")
        } else if copy_back(r, &prev, bundle) {
            say("upd_swap_copied_back", "换上新版失败，已从 previous 复制还原")
        } else if r.rename(&staging, bundle).is_ok() {
            // Nothing could put the current app back; the new one is a whole app too.
            let _ = remove_dir(&aside);
            unregister(r, &prev);
            return Ok(());
        } else {
            say("upd_swap_left_previous", "换上新版失败，当前版留在 previous 里")
        };
        return Err(undo(&m, None));
    }
    let _ = remove_dir(&aside);
    unregister(r, &prev);
    Ok(())
}

/// `<configDir>/update-applied.json`, read by the service that starts after the swap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub from: String,
    pub to: String,
    pub at: u64,
    pub gui_was_open: bool,
    pub mode: String,
    #[serde(default)]
    pub perms_before: serde_json::Value,
    /// Who asked: `gui`, `cli` or `auto` (empty in a marker from before cli-update).
    #[serde(default)]
    pub by: String,
}

pub fn write_marker(home: &Path, m: &Marker) -> io::Result<()> {
    rapp_net::config::write_json(&home.join(MARKER), m).map_err(|e| io::Error::other(e.to_string()))
}

/// A marker that can't be parsed is deleted.
pub fn read_marker(home: &Path) -> Option<Marker> {
    let p = home.join(MARKER);
    let b = std::fs::read(&p).ok()?;
    let m = serde_json::from_slice(&b).ok();
    if m.is_none() {
        let _ = std::fs::remove_file(&p);
    }
    m
}

pub fn clear_marker(home: &Path) {
    let _ = std::fs::remove_file(home.join(MARKER));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeRunner;
    use crate::runner::{Out, CODESIGN, DITTO, LSREGISTER, PLUTIL};
    use std::path::PathBuf;

    const DR: &str = "identifier \"com.rapp.rapp\" and certificate leaf[subject.CN] = \"Apple Development: a (B)\"";

    fn make_app(app: &Path, marker: &str) {
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/marker"), marker).unwrap();
    }

    fn marker_of(app: &Path) -> String {
        std::fs::read_to_string(app.join("Contents/marker")).unwrap()
    }

    struct Env {
        _d: tempfile::TempDir,
        bundle: PathBuf,
        previous: PathBuf,
        new_app: PathBuf,
    }

    impl Env {
        fn new() -> Env {
            let d = tempfile::tempdir().unwrap();
            let bundle = d.path().join("Applications/rapp.app");
            let previous = d.path().join("home/previous");
            let new_app = d.path().join("cache/0.5.0/rapp.app");
            make_app(&bundle, "current");
            make_app(&new_app, "new");
            Env { _d: d, bundle, previous, new_app }
        }

        fn staging(&self) -> PathBuf {
            self.bundle.parent().unwrap().join(".rapp-new.app")
        }

        fn aside(&self) -> PathBuf {
            self.previous.join(".rapp-old.backup")
        }
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let dest = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy_dir(&e.path(), &dest);
            } else {
                std::fs::copy(e.path(), dest).unwrap();
            }
        }
    }

    /// ditto that unpacks a fake rapp.app, codesign whose verify exits `verify_code`
    /// and whose designated requirement is `dr`, plutil that reports `version`.
    fn verifier(verify_code: i32, dr: &'static str, version: &'static str) -> FakeRunner {
        FakeRunner::new()
            .on(DITTO, |a| {
                assert_eq!(&a[..2], ["-x", "-k"]);
                std::fs::create_dir_all(Path::new(&a[3]).join("rapp.app/Contents")).unwrap();
                Out::ok("")
            })
            .on(CODESIGN, move |a| match a[0].as_str() {
                "--verify" => {
                    assert_eq!(&a[..3], ["--verify", "--deep", "--strict"]);
                    Out { code: verify_code, ..Default::default() }
                }
                "-d" => Out {
                    code: 0,
                    stdout: String::new(),
                    stderr: format!("Executable=/x/rapp.app/Contents/MacOS/rapp\ndesignated => {dr}\n"),
                },
                _ => Out::fail(2, "bad args"),
            })
            .on(PLUTIL, move |a| {
                assert_eq!(&a[..5], ["-extract", "CFBundleShortVersionString", "raw", "-o", "-"]);
                assert!(Path::new(&a[5]).ends_with("rapp.app/Contents/Info.plist"), "{a:?}");
                Out::ok(format!("{version}\n"))
            })
    }

    #[test]
    fn verify_happy_path() {
        let d = tempfile::tempdir().unwrap();
        let stale = d.path().join("0.5.0/stale");
        std::fs::create_dir_all(&stale).unwrap();
        let r = verifier(0, DR, "0.5.0");
        let v = verify(&r, &d.path().join("rapp-0.5.0.zip"), d.path(), "0.5.0", DR).unwrap();
        assert_eq!(v, Verified { app: d.path().join("0.5.0/rapp.app"), signature_changed: false, clock: false });
        assert!(!stale.exists(), "the old unpack dir is removed first");
    }

    #[test]
    fn verify_lets_the_bundle_id_switch_through() {
        let d = tempfile::tempdir().unwrap();
        let old = r#"identifier "com.rapp.rapp" and anchor apple generic and certificate leaf[subject.OU] = T5G56DH47L"#;
        let new = r#"identifier "com.rapphub.rapp" and anchor apple generic and certificate leaf[subject.OU] = T5G56DH47L"#;
        let r = verifier(0, new, "0.5.0");
        let v = verify(&r, &d.path().join("rapp-0.5.0.zip"), d.path(), "0.5.0", old).unwrap();
        assert!(!v.signature_changed);
        let other = r#"identifier "com.rapphub.rapp" and anchor apple generic and certificate leaf[subject.OU] = OTHER"#;
        let r = verifier(0, other, "0.5.0");
        assert!(verify(&r, &d.path().join("rapp-0.5.0.zip"), d.path(), "0.5.0", old).unwrap().signature_changed);
    }

    #[test]
    fn verify_uses_canonical_version() {
        let d = tempfile::tempdir().unwrap();
        let r = verifier(0, DR, "0.5.0");
        let v = verify(&r, &d.path().join("rapp-0.5.0.zip"), d.path(), "v0.05.0", DR).unwrap();
        assert_eq!(v.app, d.path().join("0.5.0/rapp.app"));
    }

    #[test]
    fn different_dr_needs_confirm() {
        let d = tempfile::tempdir().unwrap();
        let r = verifier(0, "cdhash H\"dee3c9\"", "0.5.0");
        let v = verify(&r, &d.path().join("rapp-0.5.0.zip"), d.path(), "0.5.0", DR).unwrap();
        assert!(v.signature_changed);
    }

    /// [`verifier`] whose codesign answers `verify` and `display` (`-d -r-`) as given.
    fn clock_verifier(verify: Out, display: Out) -> FakeRunner {
        FakeRunner::new()
            .on(DITTO, |a| {
                std::fs::create_dir_all(Path::new(&a[3]).join("rapp.app/Contents")).unwrap();
                Out::ok("")
            })
            .on(CODESIGN, move |a| if a[0] == "--verify" { verify.clone() } else { display.clone() })
            .on(PLUTIL, |_| Out::ok("0.5.0\n"))
    }

    /// sf-clock (东家 12-26): this computer's clock 7–8 hours behind. codesign says the signature is from the future, on
    /// either call: that is a wrong clock, not a changed signature.
    #[test]
    fn a_postdated_signature_is_the_clock_not_a_new_signature() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("rapp-0.5.0.zip");
        let app = d.path().join("0.5.0/rapp.app");
        let dr = Out { code: 0, stdout: String::new(), stderr: format!("designated => {DR}\n") };
        let postdated = |what: &str| Out::fail(1, format!("{}: postdated {what} or bad system clock\n", app.display()));
        // The display fails and gives no requirement: before sf-clock this read as a changed signature.
        let v = verify(&clock_verifier(Out::ok(""), postdated("timestamp")), &zip, d.path(), "0.5.0", DR).unwrap();
        assert_eq!(v, Verified { app: app.clone(), signature_changed: false, clock: true });
        // The verify itself fails for the clock: not 「签名校验没通过」.
        let v = verify(&clock_verifier(postdated("signing date"), dr.clone()), &zip, d.path(), "0.5.0", DR).unwrap();
        assert_eq!(v, Verified { app: app.clone(), signature_changed: false, clock: true });
        // A warning on a verify that passed.
        let warn = Out { code: 0, stdout: String::new(), stderr: "rapp.app: WARNING: local time diverges from timestamp by 27000 seconds - check your system clock\n".into() };
        assert!(verify(&clock_verifier(warn, dr.clone()), &zip, d.path(), "0.5.0", DR).unwrap().clock);
        let not_yet = Out::fail(1, "rapp.app: CSSMERR_TP_CERT_NOT_VALID_YET\n");
        assert!(verify(&clock_verifier(not_yet, dr.clone()), &zip, d.path(), "0.5.0", DR).unwrap().clock);
        // Another signer with a wrong clock: not judged until the clock is right.
        let other = Out { code: 0, stdout: String::new(), stderr: "designated => cdhash H\"dee3c9\"\nrapp.app: postdated timestamp or bad system clock\n".into() };
        assert_eq!(verify(&clock_verifier(Out::ok(""), other), &zip, d.path(), "0.5.0", DR).unwrap(), Verified { app: app.clone(), signature_changed: false, clock: true });
        // Any other failure of the verify is still a bad signature, and the clock is right when nothing says otherwise.
        let f = verify(&clock_verifier(Out::fail(1, "rapp.app: a sealed resource is missing or invalid\n"), dr.clone()), &zip, d.path(), "0.5.0", DR).unwrap_err();
        assert_eq!(said::parts_of(&f.reason).unwrap()[0].code, "upd_bad_signature");
        assert!(!verify(&clock_verifier(Out::ok(""), dr), &zip, d.path(), "0.5.0", DR).unwrap().clock);
    }

    #[test]
    fn verify_rejects_bad_signature_and_wrong_version() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("rapp-0.5.0.zip");
        let f = verify(&verifier(1, DR, "0.5.0"), &zip, d.path(), "0.5.0", DR).unwrap_err();
        assert_eq!(f.stage, Stage::Verify);
        let f = verify(&verifier(0, DR, "0.4.9"), &zip, d.path(), "0.5.0", DR).unwrap_err();
        assert_eq!(f.stage, Stage::Verify);
        assert!(f.reason.contains("0.4.9"), "{}", f.reason);
    }

    #[test]
    fn verify_rejects_zip_without_app() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(DITTO, |a| {
            std::fs::create_dir_all(Path::new(&a[3]).join("other.app")).unwrap();
            Out::ok("")
        });
        let f = verify(&r, &d.path().join("rapp-0.5.0.zip"), d.path(), "0.5.0", DR).unwrap_err();
        assert_eq!(f.stage, Stage::Verify);
    }

    #[test]
    fn verify_local_only_runs_codesign_verify() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("rapp.app");
        let r = verifier(0, DR, "9.9.9");
        verify_local(&r, &app).unwrap();
        let calls = r.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1[..3], ["--verify", "--deep", "--strict"]);
        assert_eq!(verify_local(&verifier(1, DR, "0.5.0"), &app).unwrap_err().stage, Stage::Verify);
    }

    #[test]
    fn bundle_version_and_designated() {
        let d = tempfile::tempdir().unwrap();
        let r = verifier(0, DR, "0.5.0");
        assert_eq!(bundle_version(&r, &d.path().join("rapp.app")).as_deref(), Some("0.5.0"));
        assert_eq!(designated(&r, &d.path().join("rapp.app")).as_deref(), Some(DR));
        assert_eq!(bundle_version(&FakeRunner::new(), d.path()), None);
        assert_eq!(designated(&FakeRunner::new(), d.path()), None);
    }

    #[test]
    fn install_swaps_and_keeps_one_previous() {
        let e = Env::new();
        make_app(&e.previous.join("rapp.backup"), "old0");
        install(&FakeRunner::new(), &e.new_app, &e.bundle, &e.previous).unwrap();
        assert_eq!(marker_of(&e.bundle), "new");
        assert_eq!(marker_of(&e.previous.join("rapp.backup")), "current");
        assert!(!e.staging().exists());
        assert!(!e.new_app.exists());
        assert!(!e.aside().exists());
    }

    #[test]
    fn second_rename_failure_restores_old_app() {
        let e = Env::new();
        let r = FakeRunner::new().rename_fails(3, io::Error::other("boom"));
        let err = install(&r, &e.new_app, &e.bundle, &e.previous).unwrap_err();
        assert!(matches!(err, InstallError::Failed(_)), "{err:?}");
        assert_eq!(marker_of(&e.bundle), "current");
        assert!(!e.staging().exists());
        assert!(!e.previous.join("rapp.backup").exists());
        assert_eq!(marker_of(&e.new_app), "new");
    }

    #[test]
    fn fourth_step_failure_puts_old_previous_back() {
        let e = Env::new();
        make_app(&e.previous.join("rapp.backup"), "old0");
        let r = FakeRunner::new().rename_fails(3, io::Error::other("boom"));
        assert_eq!(
            install(&r, &e.new_app, &e.bundle, &e.previous),
            Err(InstallError::Failed("换上新版失败，已还原".into()))
        );
        assert_eq!(marker_of(&e.bundle), "current");
        assert_eq!(marker_of(&e.previous.join("rapp.backup")), "old0");
        assert_eq!(marker_of(&e.new_app), "new");
        assert!(!e.staging().exists());
        assert!(!e.aside().exists());
    }

    #[test]
    fn double_rename_failure_on_install_loses_no_version() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old0");
        // Every way back fails: the move back, the copy back (no ditto) and ④ once more.
        let r = FakeRunner::new()
            .rename_fails(3, io::Error::other("④"))
            .rename_fails(4, io::Error::other("restore"))
            .rename_fails(5, io::Error::other("④ again"));
        let err = install(&r, &e.new_app, &e.bundle, &e.previous).unwrap_err();
        let InstallError::Failed(reason) = err else { panic!("{err:?}") };
        assert!(reason.contains(".rapp-old.backup"), "{reason}");
        assert!(!reason.contains("http"), "{reason}");
        assert!(!e.bundle.exists(), "nothing could restore it");
        assert_eq!(marker_of(&prev), "current");
        assert_eq!(marker_of(&e.aside()), "old0");
        assert_eq!(marker_of(&e.new_app), "new");
        assert!(!e.staging().exists());
    }

    #[test]
    fn double_rename_failure_on_rollback_loses_no_version() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old");
        let r = FakeRunner::new()
            .rename_fails(3, io::Error::other("④"))
            .rename_fails(4, io::Error::other("restore"))
            .rename_fails(5, io::Error::other("④ again"));
        let err = install(&r, &prev, &e.bundle, &e.previous).unwrap_err();
        let InstallError::Failed(reason) = err else { panic!("{err:?}") };
        assert!(reason.contains(".rapp-new.app"), "{reason}");
        assert!(!e.bundle.exists(), "nothing could restore it");
        assert_eq!(marker_of(&prev), "current");
        assert_eq!(marker_of(&e.staging()), "old", "the only copy of the old version is kept");
    }

    #[test]
    fn rollback_unstage_never_merges_into_occupied_previous() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old");
        let r = FakeRunner::new()
            .rename_fails(3, io::Error::other("④"))
            .rename_fails(4, io::Error::other("restore"))
            .rename_fails(5, io::Error::from_raw_os_error(18))
            .on(DITTO, |a| {
                copy_dir(Path::new(&a[0]), Path::new(&a[1]));
                Out::ok("")
            });
        assert!(install(&r, &prev, &e.bundle, &e.previous).is_err());
        assert_eq!(marker_of(&prev), "current");
        assert_eq!(marker_of(&e.staging()), "old");
        // The only ditto is the copy back to the empty bundle, never into `previous/`.
        let dittos: Vec<_> = r.calls().into_iter().filter(|(p, _)| p == DITTO).collect();
        assert!(dittos.iter().all(|(_, a)| Path::new(&a[1]) == e.bundle), "{dittos:?}");
        assert_eq!(marker_of(&e.bundle), "current");
    }

    /// ④ and the move back both fail: a copy of the current app goes back to `bundle`, so the
    /// app is never missing (F3). `previous/` keeps its whole copy too.
    #[test]
    fn failed_restore_copies_the_current_app_back() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        let r = FakeRunner::new()
            .rename_fails(3, io::Error::other("④"))
            .rename_fails(4, io::Error::other("restore"))
            .on(DITTO, |a| {
                copy_dir(Path::new(&a[0]), Path::new(&a[1]));
                Out::ok("")
            });
        let err = install(&r, &e.new_app, &e.bundle, &e.previous).unwrap_err();
        assert!(matches!(err, InstallError::Failed(_)), "{err:?}");
        assert_eq!(marker_of(&e.bundle), "current", "the app is missing after a failed swap");
        assert_eq!(marker_of(&prev), "current");
        assert_eq!(marker_of(&e.new_app), "new");
        assert!(!e.staging().exists());
    }

    /// ④, the move back and the copy back all fail: try ④ once more rather than leave no app.
    #[test]
    fn failed_restore_and_copy_retry_the_new_app() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old0");
        let r = FakeRunner::new()
            .rename_fails(3, io::Error::other("④"))
            .rename_fails(4, io::Error::other("restore"))
            .on(DITTO, |_| Out::fail(1, "no"));
        install(&r, &e.new_app, &e.bundle, &e.previous).unwrap();
        assert_eq!(marker_of(&e.bundle), "new", "the app is missing after a failed swap");
        assert_eq!(marker_of(&prev), "current");
        assert!(!e.staging().exists());
        assert!(!e.aside().exists());
    }

    #[test]
    fn rollback_failed_restore_still_leaves_an_app() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old");
        let r = FakeRunner::new()
            .rename_fails(3, io::Error::other("④"))
            .rename_fails(4, io::Error::other("restore"));
        install(&r, &prev, &e.bundle, &e.previous).unwrap();
        assert_eq!(marker_of(&e.bundle), "old");
        assert_eq!(marker_of(&prev), "current");
        assert!(!e.staging().exists());
    }

    #[test]
    fn rollback_fourth_step_failure_restores_both() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old");
        let r = FakeRunner::new().rename_fails(3, io::Error::other("④"));
        assert!(install(&r, &prev, &e.bundle, &e.previous).is_err());
        assert_eq!(marker_of(&e.bundle), "current");
        assert_eq!(marker_of(&prev), "old");
        assert!(!e.staging().exists());
    }

    #[test]
    fn exdev_falls_back_to_ditto() {
        let e = Env::new();
        let r = FakeRunner::new().rename_fails(2, io::Error::from_raw_os_error(18)).on(DITTO, |a| {
            copy_dir(Path::new(&a[0]), Path::new(&a[1]));
            Out::ok("")
        });
        install(&r, &e.new_app, &e.bundle, &e.previous).unwrap();
        let prev = e.previous.join("rapp.backup");
        let want = (DITTO.to_string(), vec![e.bundle.display().to_string(), prev.display().to_string()]);
        assert!(r.calls().contains(&want), "{:?}", r.calls());
        assert_eq!(marker_of(&prev), "current");
        assert_eq!(marker_of(&e.bundle), "new", "the old bundle was removed and the new one renamed in");
        assert!(!e.staging().exists());
    }

    // A read-only directory does not stop deleting what is inside it on Windows; applying an
    // update there is phase G.
    #[cfg(unix)]
    #[test]
    fn exdev_copy_with_failed_delete_keeps_bundle_whole() {
        use std::os::unix::fs::PermissionsExt;
        let e = Env::new();
        let locked = e.bundle.join("Contents/locked");
        make_app(&locked, "x");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = FakeRunner::new().rename_fails(2, io::Error::from_raw_os_error(18)).on(DITTO, |a| {
            copy_dir(Path::new(&a[0]), Path::new(&a[1]));
            Out::ok("")
        });
        let res = install(&r, &e.new_app, &e.bundle, &e.previous);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(res, Err(InstallError::NeedsAdmin));
        assert_eq!(marker_of(&e.bundle), "current");
        assert_eq!(marker_of(&locked), "x");
        assert!(!e.previous.join("rapp.backup").exists());
        assert!(!e.staging().exists());
        assert_eq!(marker_of(&e.new_app), "new");
    }

    #[test]
    fn permission_denied_is_needs_admin_and_cleans_up() {
        let e = Env::new();
        let r = FakeRunner::new().rename_fails(2, io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(install(&r, &e.new_app, &e.bundle, &e.previous), Err(InstallError::NeedsAdmin));
        assert_eq!(marker_of(&e.bundle), "current");
        assert!(!e.staging().exists());
    }

    #[test]
    fn permission_denied_on_first_move_is_needs_admin() {
        let e = Env::new();
        let r = FakeRunner::new().rename_fails(1, io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(install(&r, &e.new_app, &e.bundle, &e.previous), Err(InstallError::NeedsAdmin));
        assert_eq!(marker_of(&e.bundle), "current");
        assert!(!e.staging().exists());
    }

    #[test]
    fn rollback_swaps_current_and_previous() {
        let e = Env::new();
        let prev = e.previous.join("rapp.backup");
        make_app(&prev, "old");
        install(&FakeRunner::new(), &prev, &e.bundle, &e.previous).unwrap();
        assert_eq!(marker_of(&e.bundle), "old");
        assert_eq!(marker_of(&prev), "current");
        assert!(!e.staging().exists());
    }

    /// The kept version is no `.app` and is unregistered: Launch Services followed it out of
    /// /Applications and opened it at login next to the new one.
    #[test]
    fn install_leaves_the_previous_version_unlaunchable() {
        let e = Env::new();
        let r = FakeRunner::new();
        install(&r, &e.new_app, &e.bundle, &e.previous).unwrap();
        let prev = previous_app(&e.previous);
        assert_eq!(prev, e.previous.join("rapp.backup"));
        assert_eq!(marker_of(&prev), "current");
        assert!(!e.previous.join("rapp.app").exists());
        let want = (LSREGISTER.to_string(), vec!["-u".to_string(), prev.display().to_string()]);
        assert!(r.calls().contains(&want), "{:?}", r.calls());
    }

    #[test]
    fn legacy_previous_app_is_renamed_and_unregistered() {
        let e = Env::new();
        let legacy = e.previous.join("rapp.app");
        make_app(&legacy, "old");
        let r = FakeRunner::new();
        adopt_legacy_previous(&r, &e.previous);
        assert!(!legacy.exists());
        assert_eq!(marker_of(&previous_app(&e.previous)), "old");
        let u = |p: &Path| (LSREGISTER.to_string(), vec!["-u".to_string(), p.display().to_string()]);
        assert_eq!(r.calls(), vec![u(&legacy)], "unregistered while it still has its .app name");
    }

    #[test]
    fn legacy_previous_never_overwrites_the_backup() {
        let e = Env::new();
        make_app(&e.previous.join("rapp.app"), "older");
        make_app(&previous_app(&e.previous), "kept");
        adopt_legacy_previous(&FakeRunner::new(), &e.previous);
        assert_eq!(marker_of(&previous_app(&e.previous)), "kept");
        assert_eq!(marker_of(&e.previous.join("rapp.app")), "older", "nothing is deleted");
    }

    #[test]
    fn nothing_to_adopt_runs_nothing() {
        let e = Env::new();
        let r = FakeRunner::new();
        adopt_legacy_previous(&r, &e.previous);
        assert!(r.calls().is_empty(), "{:?}", r.calls());
    }

    #[test]
    fn marker_roundtrip_and_corrupt_is_removed() {
        let d = tempfile::tempdir().unwrap();
        let m = Marker {
            from: "0.4.1".into(),
            to: "0.5.0".into(),
            at: 42,
            gui_was_open: true,
            mode: "auto".into(),
            perms_before: serde_json::json!({"screen": true}),
            by: "cli".into(),
        };
        write_marker(d.path(), &m).unwrap();
        assert_eq!(read_marker(d.path()), Some(m));
        clear_marker(d.path());
        assert_eq!(read_marker(d.path()), None);
        let p = d.path().join(MARKER);
        std::fs::write(&p, "{x").unwrap();
        assert_eq!(read_marker(d.path()), None);
        assert!(!p.exists());
    }

    #[test]
    fn marker_without_perms_before_reads() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(MARKER),
            r#"{"from":"0.4.1","to":"0.5.0","at":1,"gui_was_open":false,"mode":"rollback"}"#,
        )
        .unwrap();
        let m = read_marker(d.path()).unwrap();
        assert_eq!(m.perms_before, serde_json::Value::Null);
        assert_eq!(m.mode, "rollback");
    }
}
