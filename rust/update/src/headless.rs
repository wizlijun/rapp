//! The headless Linux package's install layout (headless design §2, §5): one `<root>/<version>/` per version
//! (`/opt/rapp` on a real install), `current` and `previous` links to them, and the `rolled-back` file the automatic
//! rollback (`rollback.sh`, run by systemd when the new version keeps crashing) leaves. Only file operations and two
//! programs (`tar`, the new `rapp-service --version`) through a [`Runner`]: tested on any Unix.

use crate::runner::Runner;
use crate::said;
use crate::{canonical_version, parse_version};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The asset name in `latest.json`; only the headless package's service asks for it.
pub const PLATFORM: &str = crate::LINUX_ARM64_HEADLESS_PLATFORM;
pub const CURRENT: &str = "current";
pub const PREVIOUS: &str = "previous";
/// One line: the version the automatic rollback left. Never installed automatically again.
pub const ROLLED_BACK: &str = "rolled-back";
/// What every version directory holds; the center service since 2026-12-29 (Linux alignment check #8).
pub const PROGRAMS: [&str; 4] = ["rapp-service", "rapp-term", "rapp-cli", "rapp-center"];

/// `rapp-<version>-linux-arm64-headless`: the directory in the archive.
pub fn dir_name(version: &str) -> String {
    format!("rapp-{version}-{PLATFORM}")
}

/// The version a link in `root` points at, when it points at a version directory.
pub fn linked(root: &Path, link: &str) -> Option<String> {
    let to = std::fs::read_link(root.join(link)).ok()?;
    let name = to.file_name()?.to_str()?;
    parse_version(name)?;
    canonical_version(name)
}

/// The install root when `exe` (the resolved path of the running program) is `<root>/<version>/rapp-service` and
/// `<root>/current` is a link: only then does this service update itself.
pub fn root_of(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    parse_version(dir.file_name()?.to_str()?)?;
    let root = dir.parent()?;
    let meta = std::fs::symlink_metadata(root.join(CURRENT)).ok()?;
    meta.file_type().is_symlink().then(|| root.to_path_buf())
}

/// The version the automatic rollback left, if it left one.
pub fn rolled_back(root: &Path) -> Option<String> {
    let s = std::fs::read_to_string(root.join(ROLLED_BACK)).ok()?;
    canonical_version(s.trim())
}

/// What `rollback.sh` writes (tests, and the Rust side never writes it otherwise).
pub fn mark_rolled_back(root: &Path, version: &str) -> std::io::Result<()> {
    std::fs::write(root.join(ROLLED_BACK), format!("{version}\n"))
}

fn tar() -> &'static str {
    ["/usr/bin/tar", "/bin/tar"].into_iter().find(|p| Path::new(p).exists()).unwrap_or("tar")
}

/// Unpacks the downloaded archive `tgz` into `<root>/<version>` and makes sure its service starts far enough to
/// say its version. Err: a reason for `update_failed`. The running version is never touched.
pub fn unpack(r: &dyn Runner, tgz: &Path, root: &Path, version: &str) -> Result<PathBuf, String> {
    let v = canonical_version(version).ok_or_else(bad_version)?;
    if linked(root, CURRENT).as_deref() == Some(v.as_str()) {
        return Err(say("upd_same_version", "已经是这个版本"));
    }
    let staging = root.join(format!(".staging-{v}"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| said::say("upd_no_unpack_dir", json!({"error": e.to_string()}), format!("建不了解包目录：{e}")))?;
    let done = (|| {
        let args = ["-xzf", &tgz.display().to_string(), "-C", &staging.display().to_string(), "--no-same-owner"]
            .map(String::from);
        match r.run(tar(), &args) {
            Ok(o) if o.code == 0 => {}
            _ => return Err(say("upd_cannot_unpack", "解不开下载的包")),
        }
        let want = dir_name(&v);
        let names: Vec<String> = std::fs::read_dir(&staging)
            .map_err(|_| say("upd_unpack_dir_unreadable", "读不了解包目录"))?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        if names != [want.clone()] {
            return Err(say("upd_package_wrong_dir", "包里的目录不对"));
        }
        let inner = staging.join(&want);
        if let Some(p) = PROGRAMS.iter().find(|p| !inner.join(p).is_file()) {
            return Err(said::say("upd_package_missing", json!({"name": p}), format!("包里少了 {p}")));
        }
        let svc = inner.join("rapp-service").display().to_string();
        let said = match r.run(&svc, &["--version".to_string()]) {
            Ok(o) if o.code == 0 => o.stdout,
            _ => return Err(say("upd_new_service_fails", "新版本的服务起不来")),
        };
        if said.split_whitespace().last().and_then(canonical_version).as_deref() != Some(v.as_str()) {
            return Err(say("upd_new_service_version", "新版本的服务报的版本号不对"));
        }
        let dest = root.join(&v);
        let _ = std::fs::remove_dir_all(&dest);
        r.rename(&inner, &dest).map_err(|e| {
            let path = dest.display().to_string();
            said::say("upd_cannot_place", json!({"path": &path, "error": e.to_string()}), format!("放不进 {path}：{e}"))
        })?;
        Ok(dest)
    })();
    let _ = std::fs::remove_dir_all(&staging);
    done
}

/// Fixed words with their code (no blanks).
fn say(code: &str, zh: &str) -> String {
    said::say(code, json!({}), zh)
}

fn bad_version() -> String {
    say("upd_version_invalid", "版本号不对")
}

/// 「改不了 previous：…」: the link (`previous` / `current`, a file name) could not be pointed.
fn cannot_point(link: &str, e: &std::io::Error) -> String {
    said::say("upd_cannot_point", json!({"link": link, "error": e.to_string()}), format!("改不了 {link}：{e}"))
}

/// Points `link` at `version` in one rename, so a reader never sees it missing.
fn point(root: &Path, link: &str, version: &str) -> std::io::Result<()> {
    let tmp = root.join(format!(".{link}.new"));
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(version, &tmp)?;
    std::fs::rename(&tmp, root.join(link))
}

/// Makes `version` (already unpacked) the current one: `previous` goes to the one running now, `rolled-back` is
/// forgotten, and version directories neither link points at are removed (a running terminal keeps its open
/// program). `previous` is set first, so a stop in between leaves both on the running version.
pub fn switch_to(root: &Path, version: &str) -> Result<(), String> {
    let v = canonical_version(version).ok_or_else(bad_version)?;
    if !root.join(&v).join("rapp-service").is_file() {
        return Err(said::say("upd_not_unpacked", json!({"version": &v}), format!("没有解好的 {v}")));
    }
    let now = linked(root, CURRENT);
    if let Some(now) = now.as_deref().filter(|n| *n != v) {
        point(root, PREVIOUS, now).map_err(|e| cannot_point(PREVIOUS, &e))?;
    }
    point(root, CURRENT, &v).map_err(|e| cannot_point(CURRENT, &e))?;
    let _ = std::fs::remove_file(root.join(ROLLED_BACK));
    prune(root);
    Ok(())
}

/// Swaps `current` and `previous`. Ok((from, to)).
pub fn roll_back(root: &Path) -> Result<(String, String), String> {
    let (Some(now), Some(prev)) = (linked(root, CURRENT), linked(root, PREVIOUS)) else {
        return Err(say("no_previous", "没有上一版"));
    };
    if !root.join(&prev).join("rapp-service").is_file() {
        return Err(say("upd_previous_gone", "上一版的程序不在了"));
    }
    point(root, PREVIOUS, &now).map_err(|e| cannot_point(PREVIOUS, &e))?;
    point(root, CURRENT, &prev).map_err(|e| cannot_point(CURRENT, &e))?;
    Ok((now, prev))
}

/// Removes version directories and staging leftovers that neither link points at.
pub fn prune(root: &Path) {
    let keep = [linked(root, CURRENT), linked(root, PREVIOUS)];
    let Ok(dir) = std::fs::read_dir(root) else { return };
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_dir() {
            continue;
        }
        let version = parse_version(&name).is_some().then(|| canonical_version(&name)).flatten();
        let stale = match version {
            Some(v) => !keep.iter().any(|k| k.as_deref() == Some(v.as_str())),
            None => name.starts_with(".staging-"),
        };
        if stale {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::SystemRunner;
    use std::os::unix::fs::PermissionsExt;

    /// A version directory whose `rapp-service --version` says `says`.
    fn programs(dir: &Path, says: &str) {
        std::fs::create_dir_all(dir).unwrap();
        for p in PROGRAMS {
            let f = dir.join(p);
            std::fs::write(&f, format!("#!/bin/sh\necho {p} {says}\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// `rapp-<v>-linux-arm64-headless.tar.gz` holding `inner` (as the dir name) whose service says `says`.
    fn archive(at: &Path, inner: &str, says: &str, drop: Option<&str>) -> PathBuf {
        let src = at.join("src");
        let _ = std::fs::remove_dir_all(&src);
        programs(&src.join(inner), says);
        if let Some(d) = drop {
            std::fs::remove_file(src.join(inner).join(d)).unwrap();
        }
        let tgz = at.join(format!("{inner}-{says}-{}.tar.gz", drop.unwrap_or("all")));
        let st = std::process::Command::new("tar").arg("-czf").arg(&tgz).arg("-C").arg(&src).arg(inner).status().unwrap();
        assert!(st.success());
        tgz
    }

    fn installed(root: &Path, v: &str) {
        programs(&root.join(v), v);
        point(root, CURRENT, v).unwrap();
    }

    #[test]
    fn unpacks_a_good_archive() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("opt");
        installed(&root, "0.15.242");
        let tgz = archive(t.path(), &dir_name("0.15.243"), "0.15.243", None);
        let dest = unpack(&SystemRunner, &tgz, &root, "v0.15.243").unwrap();
        assert_eq!(dest, root.join("0.15.243"));
        for p in PROGRAMS {
            assert!(dest.join(p).is_file());
        }
        assert!(!root.join(".staging-0.15.243").exists());
        assert_eq!(linked(&root, CURRENT).as_deref(), Some("0.15.242"), "the running version is not touched");
    }

    /// Linux alignment check #8: the center service comes in the package, so `rapp center on` and `rapp center restore`
    /// work there; a package without it is not installed.
    #[test]
    fn a_package_without_the_center_service_is_refused() {
        assert!(PROGRAMS.contains(&"rapp-center"));
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("opt");
        installed(&root, "0.15.242");
        let tgz = archive(t.path(), &dir_name("0.15.243"), "0.15.243", Some("rapp-center"));
        let e = unpack(&SystemRunner, &tgz, &root, "0.15.243").unwrap_err();
        assert!(e.contains("包里少了 rapp-center"), "{e}");
    }

    #[test]
    fn refuses_bad_archives() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("opt");
        installed(&root, "0.15.242");
        let v = "0.15.243";
        let cases = [
            (archive(t.path(), &dir_name(v), "0.15.244", None), "新版本的服务报的版本号不对"),
            (archive(t.path(), &dir_name(v), v, Some("rapp-term")), "包里少了 rapp-term"),
            (archive(t.path(), "rapp-0.15.243-omarchy-x86_64", v, None), "包里的目录不对"),
        ];
        for (tgz, why) in cases {
            assert_eq!(unpack(&SystemRunner, &tgz, &root, v), Err(why.to_string()));
            assert!(!root.join(v).exists());
            assert!(!root.join(".staging-0.15.243").exists());
        }
        let junk = t.path().join("junk.tar.gz");
        std::fs::write(&junk, b"not gzip").unwrap();
        assert_eq!(unpack(&SystemRunner, &junk, &root, v), Err("解不开下载的包".to_string()));
        assert_eq!(unpack(&SystemRunner, &junk, &root, "0.15.242"), Err("已经是这个版本".to_string()));
        assert_eq!(unpack(&SystemRunner, &junk, &root, "../x"), Err("版本号不对".to_string()));
    }

    #[test]
    fn a_service_that_cannot_start_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("opt");
        installed(&root, "0.15.242");
        let inner = dir_name("0.15.243");
        let tgz = archive(t.path(), &inner, "0.15.243", None);
        // Re-pack with a service that exits 1.
        let src = t.path().join("src").join(&inner);
        std::fs::write(src.join("rapp-service"), "#!/bin/sh\nexit 1\n").unwrap();
        let st = std::process::Command::new("tar")
            .arg("-czf")
            .arg(&tgz)
            .arg("-C")
            .arg(t.path().join("src"))
            .arg(&inner)
            .status()
            .unwrap();
        assert!(st.success());
        assert_eq!(unpack(&SystemRunner, &tgz, &root, "0.15.243"), Err("新版本的服务起不来".to_string()));
    }

    #[test]
    fn switch_keeps_one_previous_and_prunes_the_rest() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        installed(root, "0.15.240");
        for v in ["0.15.241", "0.15.242"] {
            programs(&root.join(v), v);
            switch_to(root, v).unwrap();
        }
        std::fs::create_dir_all(root.join(".staging-0.15.250")).unwrap();
        programs(&root.join("0.15.243"), "0.15.243");
        mark_rolled_back(root, "0.15.239").unwrap();
        switch_to(root, "0.15.243").unwrap();
        assert_eq!(linked(root, CURRENT).as_deref(), Some("0.15.243"));
        assert_eq!(linked(root, PREVIOUS).as_deref(), Some("0.15.242"));
        assert_eq!(std::fs::read_link(root.join(CURRENT)).unwrap(), PathBuf::from("0.15.243"), "relative link");
        let mut left: Vec<String> =
            std::fs::read_dir(root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["0.15.242", "0.15.243", CURRENT, PREVIOUS]);
        assert_eq!(rolled_back(root), None, "a new version forgets the rolled-back one");
        assert!(switch_to(root, "0.15.299").is_err());
    }

    #[test]
    fn roll_back_swaps_the_links() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        installed(root, "0.15.242");
        assert_eq!(roll_back(root), Err("没有上一版".to_string()));
        programs(&root.join("0.15.243"), "0.15.243");
        switch_to(root, "0.15.243").unwrap();
        assert_eq!(roll_back(root), Ok(("0.15.243".to_string(), "0.15.242".to_string())));
        assert_eq!(linked(root, CURRENT).as_deref(), Some("0.15.242"));
        assert_eq!(linked(root, PREVIOUS).as_deref(), Some("0.15.243"));
    }

    #[test]
    fn rolled_back_reads_what_rollback_sh_writes() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(rolled_back(t.path()), None);
        std::fs::write(t.path().join(ROLLED_BACK), "0.15.243\n").unwrap();
        assert_eq!(rolled_back(t.path()).as_deref(), Some("0.15.243"));
        std::fs::write(t.path().join(ROLLED_BACK), "../../etc\n").unwrap();
        assert_eq!(rolled_back(t.path()), None);
    }

    #[test]
    fn root_only_for_a_versioned_install() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        installed(root, "0.15.242");
        assert_eq!(root_of(&root.join("0.15.242/rapp-service")), Some(root.to_path_buf()));
        assert_eq!(root_of(&root.join("bin/rapp-service")), None);
        assert_eq!(root_of(Path::new("/usr/lib/rapp/rapp-service")), None);
        let other = tempfile::tempdir().unwrap();
        programs(&other.path().join("0.15.242"), "0.15.242");
        assert_eq!(root_of(&other.path().join("0.15.242/rapp-service")), None, "no current link");
    }
}
