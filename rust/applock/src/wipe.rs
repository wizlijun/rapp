//! 清除本机数据：所有调用方（命令行、service、hub、界面）共用这一套。
//!
//! 先写「正在清除」标记（里面存完整的 `Places`），再删，全删掉才删标记。中途被杀，
//! 下次谁先启动谁调 `resume_if_marked` 接着清，且要在任何数据迁移之前。
//! 系统钥匙串里的解锁口令不在这里删：它是平台代码的事。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::said::{self, Said};

const WIPING: &str = "wiping.json";
const PUBLIC: &str = "public";
/// 公共电脑上 rApp 正在用（hub 启动时写下，里面是进程号）。清除最后才删它；下次启动它还在，就是上次没清除就退出了。
const IN_USE: &str = "public-in-use";
/// 数据根下要删的子目录。`agent/` 和其它文件不动。
const ROOT_DIRS: [&str; 5] = ["local", "shared", "devices", "files", "clipboard"];
/// 旧配置目录里要删的文件，免得迁移又把旧数据拷回来。
const LEGACY_FILES: [&str; 2] = ["hosts.json", "service.json"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places {
    pub data_root: PathBuf,
    /// 放「正在清除」和公共电脑标记的目录（数据根之外）。
    pub marker_dir: PathBuf,
    pub log_dir: PathBuf,
    pub legacy_dir: PathBuf,
}

/// 要删的路径，按顺序。数据根、标记目录、旧目录本身和它们的上级、`agent/` 里的东西，不会出现在里面。
pub fn plan(p: &Places) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = ROOT_DIRS.iter().map(|d| p.data_root.join(d)).collect();
    out.push(p.log_dir.clone());
    out.extend(LEGACY_FILES.iter().map(|f| p.legacy_dir.join(f)));
    let mut seen: Vec<PathBuf> = Vec::new();
    out.retain(|x| {
        // 日志目录配错成数据根、标记目录、旧目录或它们的上级时，宁可不删。
        let protected = [&p.data_root, &p.marker_dir, &p.legacy_dir]
            .iter()
            .any(|k| k.starts_with(x))
            || x.starts_with(p.data_root.join("agent"));
        let dup = seen.contains(x);
        seen.push(x.clone());
        !protected && !dup
    });
    out
}

fn marker(dir: &Path) -> PathBuf {
    dir.join(WIPING)
}

/// The marker is on disk before anything is deleted: the file and the rename are synced, so a power cut in the
/// middle of the wipe still finds it.
fn write_marker(p: &Places) -> Result<()> {
    std::fs::create_dir_all(&p.marker_dir)
        .with_context(|| format!("create {}", p.marker_dir.display()))?;
    let tmp = p.marker_dir.join("wiping.json.tmp");
    write_synced(&tmp, &serde_json::to_vec(p)?)?;
    std::fs::rename(&tmp, marker(&p.marker_dir))?;
    sync_dir(&p.marker_dir)?;
    Ok(())
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// A rename is durable once its directory is synced (Unix; Windows has no handle on a directory for this).
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// A wipe was started and has not finished (its marker is there).
pub fn marked(marker_dir: &Path) -> bool {
    marker(marker_dir).exists()
}

const RESULT: &str = "wipe-result.json";

/// How the last `rapp wipe` ended, for the app to say at its next start (the command runs on after the app quit,
/// so nobody sees its output). `failures` empty: done.
pub fn write_result(marker_dir: &Path, failures: &[String]) -> Result<()> {
    write_body(
        marker_dir,
        json!({"ok": failures.is_empty(), "failures": failures}),
    )
}

/// Code of 「没能写下清除记录，被中断后无法接着清：{error}」: the wipe could not write down that it started.
pub const NO_MARKER_CODE: &str = "wipe_no_marker";
/// Code of 「{path} 没能删掉：{error}」: one thing the wipe could not delete.
pub const NOT_DELETED_CODE: &str = "wipe_not_deleted";
/// Code of 「读不了清除记录 {path}：{error}」: an unfinished wipe's record could not be read.
pub const MARKER_UNREADABLE_CODE: &str = "wipe_marker_unreadable";
/// Code of 「清除记录 {path} 损坏，没法接着清」: an unfinished wipe's record is broken.
pub const MARKER_BROKEN_CODE: &str = "wipe_marker_broken";

fn no_marker(e: &dyn std::fmt::Display) -> Said {
    Said::with(
        NO_MARKER_CODE,
        json!({"error": e.to_string()}),
        format!("没能写下清除记录，被中断后无法接着清：{e}"),
    )
}

fn not_deleted(path: &Path, e: &std::io::Error) -> Said {
    Said::with(
        NOT_DELETED_CODE,
        json!({"path": path.display().to_string(), "error": e.to_string()}),
        format!("{} 没能删掉：{e}", path.display()),
    )
}

/// How the last `rapp wipe` ended, as [`write_result`], with each failure's code in `failure_codes` (the same order)
/// for the app to say in its language.
pub fn write_said(marker_dir: &Path, failures: &[Said]) -> Result<()> {
    write_body(
        marker_dir,
        json!({"ok": failures.is_empty(), "failures": said::texts(failures), "failure_codes": said::codes(failures)}),
    )
}

fn write_body(marker_dir: &Path, body: serde_json::Value) -> Result<()> {
    std::fs::create_dir_all(marker_dir)
        .with_context(|| format!("create {}", marker_dir.display()))?;
    let path = marker_dir.join(RESULT);
    std::fs::write(&path, body.to_string()).with_context(|| format!("write {}", path.display()))
}

/// 写标记 → 删 → 删标记。返回没删掉的（人话）；有没删掉的就留着标记，下次接着清。
/// 返回值非空表示清除没做完：调用方不能带着旧身份往下走。
pub fn run(p: &Places) -> Vec<String> {
    said::texts(&run_said(p))
}

/// [`run`], each leftover with its code.
pub fn run_said(p: &Places) -> Vec<Said> {
    let mut left = Vec::new();
    if let Err(e) = write_marker(p) {
        left.push(no_marker(&e));
    }
    left.extend(delete_all(p));
    if left.is_empty() {
        let _ = std::fs::remove_file(p.marker_dir.join(IN_USE));
        let _ = std::fs::remove_file(marker(&p.marker_dir));
    }
    left
}

fn delete_all(p: &Places) -> Vec<Said> {
    let mut left = Vec::new();
    for path in plan(p) {
        let r = match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path),
            _ => std::fs::remove_file(&path),
        };
        match r {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => left.push(not_deleted(&path, &e)),
        }
    }
    left
}

/// 有「正在清除」标记就按标记里的 `Places` 接着清，返回没删掉的；没有标记返回 `None`，什么都不碰。
/// `Some(非空)` 表示清除没做完：调用方不能带着旧身份（旧的 service.json、设备 ID）往下走。
pub fn resume_if_marked(marker_dir: &Path) -> Option<Vec<String>> {
    resume_said(marker_dir).map(|l| said::texts(&l))
}

/// [`resume_if_marked`], each leftover with its code.
pub fn resume_said(marker_dir: &Path) -> Option<Vec<Said>> {
    let path = marker(marker_dir);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            return Some(vec![Said::with(
                MARKER_UNREADABLE_CODE,
                json!({"path": path.display().to_string(), "error": e.to_string()}),
                format!("读不了清除记录 {}：{e}", path.display()),
            )])
        }
    };
    let Ok(p) = serde_json::from_slice::<Places>(&bytes) else {
        return Some(vec![Said::with(
            MARKER_BROKEN_CODE,
            json!({"path": path.display().to_string()}),
            format!("清除记录 {} 损坏，没法接着清", path.display()),
        )]);
    };
    let mut left = delete_all(&p);
    if left.is_empty() {
        let _ = std::fs::remove_file(marker_dir.join(IN_USE));
        if let Err(e) = std::fs::remove_file(&path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                left.push(not_deleted(&path, &e));
            }
        }
    }
    Some(left)
}

pub fn is_public(marker_dir: &Path) -> bool {
    marker_dir.join(PUBLIC).is_file()
}

pub fn set_public(marker_dir: &Path, on: bool) -> Result<()> {
    let path = marker_dir.join(PUBLIC);
    if on {
        std::fs::create_dir_all(marker_dir)
            .with_context(|| format!("create {}", marker_dir.display()))?;
        std::fs::write(&path, b"").with_context(|| format!("write {}", path.display()))?;
    } else {
        for f in [path, marker_dir.join(IN_USE)] {
            if let Err(e) = std::fs::remove_file(&f) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(e).with_context(|| format!("remove {}", f.display()));
                }
            }
        }
    }
    Ok(())
}

/// 本进程的记号：进程号加一个随机数。只用进程号的话，被强杀后新进程碰巧拿到同一个号，就看不出来了。
fn this_run() -> String {
    static TOKEN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    format!(
        "{} {:016x}",
        std::process::id(),
        TOKEN.get_or_init(rand::random)
    )
}

/// 公共电脑上 rApp 开始用了：写下本进程的记号。退出时的清除会删掉它。
pub fn mark_in_use(marker_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(marker_dir)
        .with_context(|| format!("create {}", marker_dir.display()))?;
    let path = marker_dir.join(IN_USE);
    std::fs::write(&path, this_run()).with_context(|| format!("write {}", path.display()))
}

/// 「正在用」标记是本进程写的。
pub fn mark_is_ours(marker_dir: &Path) -> bool {
    std::fs::read_to_string(marker_dir.join(IN_USE)).is_ok_and(|s| s.trim() == this_run())
}

/// 有「正在用」标记，且不是本进程写的：上次用完没清除就退出了（被强杀、崩溃、断电）。
/// 本进程写的不算（手机上同一个进程里重启 hub）。
pub fn in_use(marker_dir: &Path) -> bool {
    match std::fs::read_to_string(marker_dir.join(IN_USE)) {
        Ok(s) => s.trim() != this_run(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    /// 数据根 + 旁边的标记目录、日志目录、旧目录，各放一些东西。
    fn setup(t: &Path) -> Places {
        let p = Places {
            data_root: t.join("root"),
            marker_dir: t.join("cfg"),
            log_dir: t.join("logs"),
            legacy_dir: t.join("legacy"),
        };
        for d in ROOT_DIRS {
            put(&p.data_root.join(d).join("x/f.txt"), "x");
        }
        put(&p.data_root.join("agent/x/notes.md"), "keep");
        put(&p.data_root.join("myfile.txt"), "keep");
        put(&p.log_dir.join("a.log"), "log");
        put(&p.legacy_dir.join("hosts.json"), "{}");
        put(
            &p.legacy_dir.join("service.json"),
            r#"{"id":"123456789","secret":"s"}"#,
        );
        put(&p.legacy_dir.join("other.txt"), "keep");
        set_public(&p.marker_dir, true).unwrap();
        p
    }

    fn assert_wiped(p: &Places) {
        for d in ROOT_DIRS {
            assert!(!p.data_root.join(d).exists(), "{d}");
        }
        assert!(!p.log_dir.exists());
        assert!(!p.legacy_dir.join("hosts.json").exists());
        assert!(!p.legacy_dir.join("service.json").exists());
        assert!(!p.marker_dir.join(WIPING).exists());
        assert!(p.data_root.is_dir());
        assert!(p.data_root.join("agent/x/notes.md").is_file());
        assert!(p.data_root.join("myfile.txt").is_file());
        assert!(p.legacy_dir.join("other.txt").is_file());
        assert!(is_public(&p.marker_dir));
    }

    #[test]
    fn run_wipes_and_keeps_the_rest() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        assert!(run(&p).is_empty());
        assert_wiped(&p);
    }

    #[test]
    fn legacy_dir_equal_to_data_root_only_loses_children() {
        let t = tempfile::tempdir().unwrap();
        let mut p = setup(t.path());
        p.legacy_dir = p.data_root.clone();
        put(&p.data_root.join("hosts.json"), "{}");
        put(&p.data_root.join("service.json"), "{}");
        assert!(run(&p).is_empty());
        assert!(p.data_root.is_dir());
        assert!(p.data_root.join("agent/x/notes.md").is_file());
        assert!(p.data_root.join("myfile.txt").is_file());
        assert!(
            !p.data_root.join("hosts.json").exists() && !p.data_root.join("service.json").exists()
        );
        assert!(!p.data_root.join("local").exists());
        assert!(!p.marker_dir.join(WIPING).exists());
    }

    #[test]
    fn plan_never_lists_the_roots_themselves() {
        let t = tempfile::tempdir().unwrap();
        let mut p = setup(t.path());
        let bad = [
            p.data_root.clone(),
            p.legacy_dir.clone(),
            p.marker_dir.clone(),
            p.data_root.parent().unwrap().to_path_buf(),
            p.data_root.join("agent"),
            p.data_root.join("agent/x"),
        ];
        for log in bad {
            p.log_dir = log.clone();
            let plan = plan(&p);
            assert!(!plan.contains(&log), "{}", log.display());
            assert!(plan
                .iter()
                .all(|x| !x.starts_with(p.data_root.join("agent"))));
            assert!(
                !plan.contains(&p.data_root)
                    && !plan.contains(&p.legacy_dir)
                    && !plan.contains(&p.marker_dir)
            );
        }
        p.log_dir = p.data_root.join("local/logs");
        let plan = plan(&p);
        assert_eq!(
            plan.len(),
            plan.iter().collect::<std::collections::HashSet<_>>().len()
        );
    }

    #[test]
    fn old_service_json_does_not_come_back_through_prepare() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        // 对照：不清除时 prepare 会把旧的 service.json 拷回来
        let control = t.path().join("control");
        rapp_net::datadir::prepare(&control, &p.legacy_dir).unwrap();
        assert!(rapp_net::config::local(&control)
            .join("service.json")
            .exists());
        assert!(run(&p).is_empty());
        rapp_net::datadir::prepare(&p.data_root, &p.legacy_dir).unwrap();
        assert!(!rapp_net::config::local(&p.data_root)
            .join("service.json")
            .exists());
        assert!(!rapp_net::config::local(&p.data_root)
            .join("hosts.json")
            .exists());
    }

    #[test]
    fn resume_finishes_a_half_done_wipe() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        write_marker(&p).unwrap();
        std::fs::remove_dir_all(p.data_root.join("local")).unwrap();
        std::fs::remove_dir_all(&p.log_dir).unwrap();
        assert_eq!(resume_if_marked(&p.marker_dir), Some(vec![]));
        assert_wiped(&p);
        assert_eq!(resume_if_marked(&p.marker_dir), None);
    }

    #[test]
    fn resume_without_marker_touches_nothing() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        assert_eq!(resume_if_marked(&p.marker_dir), None);
        for d in ROOT_DIRS {
            assert!(p.data_root.join(d).is_dir());
        }
        assert!(p.log_dir.join("a.log").is_file());
        assert!(p.legacy_dir.join("service.json").is_file());
    }

    #[test]
    fn corrupt_marker_is_reported_and_kept() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        put(&p.marker_dir.join(WIPING), "{half");
        let left = resume_if_marked(&p.marker_dir).unwrap();
        assert_eq!(left.len(), 1);
        assert!(p.marker_dir.join(WIPING).exists());
        assert!(p.data_root.join("local").is_dir());
        // The same words, with the code the app says them by.
        let said = resume_said(&p.marker_dir).unwrap();
        let path = p.marker_dir.join(WIPING).display().to_string();
        assert_eq!(said::texts(&said), left);
        assert_eq!(left[0], format!("清除记录 {path} 损坏，没法接着清"));
        assert_eq!(
            said::codes(&said),
            json!([{"code": "wipe_marker_broken", "args": {"path": path}}])
        );
    }

    #[test]
    fn the_result_can_carry_codes() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("cfg");
        let e = std::io::Error::other("busy");
        write_said(&dir, &[not_deleted(Path::new("/a"), &e)]).unwrap();
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(RESULT)).unwrap()).unwrap();
        assert_eq!(
            v,
            json!({"ok": false, "failures": ["/a 没能删掉：busy"],
                "failure_codes": [{"code": "wipe_not_deleted", "args": {"path": "/a", "error": "busy"}}]})
        );
        assert_eq!(
            no_marker(&e).text,
            "没能写下清除记录，被中断后无法接着清：busy"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_undeletable_item_is_reported_and_the_rest_still_goes() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        let stuck = p.data_root.join("shared/x");
        std::fs::set_permissions(&stuck, std::fs::Permissions::from_mode(0o500)).unwrap();
        let left = run(&p);
        std::fs::set_permissions(&stuck, std::fs::Permissions::from_mode(0o700)).unwrap();
        if std::fs::metadata(&stuck).is_err() {
            return; // root 删得掉，没法测
        }
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(left[0].contains("shared"));
        assert!(!p.data_root.join("local").exists() && !p.log_dir.exists());
        assert!(!p.legacy_dir.join("service.json").exists());
        assert!(p.marker_dir.join(WIPING).exists(), "没清完就留着标记");
    }

    #[test]
    fn in_use_is_another_run_and_goes_with_the_wipe() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        assert!(!in_use(&p.marker_dir));
        mark_in_use(&p.marker_dir).unwrap();
        assert!(!in_use(&p.marker_dir), "本进程写的不算");
        put(&p.marker_dir.join(IN_USE), "1");
        assert!(in_use(&p.marker_dir), "别的进程留下的算");
        // 同一个进程号、别的随机数：进程号被重用也看得出是另一次运行。
        put(
            &p.marker_dir.join(IN_USE),
            &format!("{} 0000000000000000", std::process::id()),
        );
        assert!(in_use(&p.marker_dir), "进程号重用也算");
        assert!(run(&p).is_empty());
        assert!(!in_use(&p.marker_dir) && !p.marker_dir.join(IN_USE).exists());
        assert!(is_public(&p.marker_dir));
    }

    #[test]
    fn a_resumed_wipe_drops_in_use_too() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        put(&p.marker_dir.join(IN_USE), "1");
        write_marker(&p).unwrap();
        assert!(in_use(&p.marker_dir));
        assert_eq!(resume_if_marked(&p.marker_dir), Some(vec![]));
        assert!(!p.marker_dir.join(IN_USE).exists());
    }

    #[test]
    fn not_public_any_more_drops_in_use() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        put(&p.marker_dir.join(IN_USE), "1");
        set_public(&p.marker_dir, false).unwrap();
        assert!(!in_use(&p.marker_dir));
    }

    #[test]
    fn marked_while_a_wipe_is_unfinished() {
        let t = tempfile::tempdir().unwrap();
        let p = setup(t.path());
        assert!(!marked(&p.marker_dir));
        write_marker(&p).unwrap();
        assert!(marked(&p.marker_dir));
        assert!(!p.marker_dir.join("wiping.json.tmp").exists());
        assert!(run(&p).is_empty());
        assert!(!marked(&p.marker_dir));
    }

    #[test]
    fn the_result_says_ok_or_what_was_left() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("cfg");
        write_result(&dir, &[]).unwrap();
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(RESULT)).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({"ok": true, "failures": []}));
        write_result(&dir, &["a 没能删掉".to_string()]).unwrap();
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(RESULT)).unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"ok": false, "failures": ["a 没能删掉"]})
        );
    }

    #[test]
    fn public_marker_roundtrip() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("cfg/deeper");
        assert!(!is_public(&dir));
        set_public(&dir, true).unwrap();
        assert!(is_public(&dir));
        assert!(
            !dir.join(IN_USE).exists(),
            "设公共本身不算正在用：命令行设完就走，不能让下次启动去清"
        );
        mark_in_use(&dir).unwrap();
        assert!(mark_is_ours(&dir) && !in_use(&dir), "本进程写的");
        set_public(&dir, false).unwrap();
        set_public(&dir, false).unwrap();
        assert!(!is_public(&dir));
    }
}
