//! The canvas file channel (canvas spec §9, D27, D30, D31): the canvases of a project's repo on this device, the files
//! one is drawn from in one package with its digest, one file of the repo by its path, and moving or resizing a
//! container. Asked by another device with the four `Op`s, by this device's app and commands over the IPC; the repo is
//! the project's directory in this device's `ctx.json`, and nothing outside it is read or written.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use rapp_canvas::edit::{self, EditErr};
use rapp_canvas::fs;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json, FILES_LINE};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::forward::{admit, Caller};
use crate::sharing::By;
use crate::state::{Peer, State};

/// The most one `project_file` may be.
pub const PROJECT_FILE_MAX: u64 = 768 * 1024;
/// The most a `bundle`'s JSON may be, leaving room in the 1 MiB line (`FILES_LINE`).
pub const BUNDLE_MAX: usize = 900 * 1024;
/// How long an answer may take before the asker is told `slow`.
const SLOW: Duration = Duration::from_secs(5);

/// What one of the four ops gets, read from (or, for `canvas_place`, written to) the repo of its project; `home` is the
/// data root (`ctx.json` is in its `local/`). Plain file I/O: call it off the async threads.
pub fn reply(home: &Path, op: &Op) -> Value {
    let got = match op {
        Op::CanvasList { project } => repo(home, project).and_then(|r| list(&r)),
        Op::CanvasFiles { project, file, digest } => repo(home, project).and_then(|r| files(&r, file, digest.as_deref())),
        Op::ProjectFile { project, path } => repo(home, project).and_then(|r| one_file(&r, path)),
        Op::CanvasPlace { project, file, node, x, y, width, height } => {
            repo(home, project).and_then(|r| place(&r, file, node, [*x, *y, *width, *height]))
        }
        _ => Err("unknown op"),
    };
    got.unwrap_or_else(err)
}

/// The project's directory on this device.
fn repo(home: &Path, project: &str) -> Result<PathBuf, &'static str> {
    let dir = rapp_ctx::local::load_local(home).remove(project).map(|h| PathBuf::from(h.dir));
    dir.filter(|d| d.is_dir()).ok_or("no_dir")
}

fn list(repo: &Path) -> Result<Value, &'static str> {
    let dir = rapp_ctx::canvas_dir(repo).map_err(|_| "bad_table")?;
    let canvases = dir.as_deref().map(|d| fs::canvases(repo, d)).unwrap_or_default();
    Ok(ok(json!({"canvas_dir": dir, "canvases": canvases})))
}

fn files(repo: &Path, file: &str, have: Option<&str>) -> Result<Value, &'static str> {
    let bundle = fs::load(repo, file).map_err(|e| e.word())?;
    let digest = bundle.digest();
    if have == Some(digest.as_str()) {
        return Ok(ok(json!({"digest": digest, "unchanged": true})));
    }
    let body = serde_json::to_value(&bundle).map_err(|_| "io")?;
    if serde_json::to_vec(&body).map_or(usize::MAX, |b| b.len()) > BUNDLE_MAX {
        return Err("too_big");
    }
    Ok(ok(json!({"digest": digest, "bundle": body})))
}

/// A file as bytes (a picture too). One whose reply would not fit in a `FILES_LINE` is `too_big` as well: in base64
/// a file of `PROJECT_FILE_MAX` is the whole line by itself.
fn one_file(repo: &Path, path: &str) -> Result<Value, &'static str> {
    let bytes = fs::read_bytes(repo, path, PROJECT_FILE_MAX).map_err(|e| e.word())?;
    let r = ok(json!({"path": path, "size": bytes.len(), "data": data_encoding::BASE64.encode(&bytes)}));
    if serde_json::to_vec(&r).map_or(usize::MAX, |b| b.len()) > FILES_LINE {
        return Err("too_big");
    }
    Ok(r)
}

/// `edit::place` on the source, written back where it is; the reply has the package's digest after the write.
fn place(repo: &Path, file: &str, node: &str, [x, y, width, height]: [i64; 4]) -> Result<Value, &'static str> {
    let path = fs::inside(repo, file).map_err(|e| e.word())?;
    let text = fs::read_text(repo, file, fs::FILE_MAX).map_err(|e| e.word())?;
    let out = edit::place(&text, node, x, y, width, height).map_err(|e| match e {
        EditErr::NotFound => "not_found",
        EditErr::NotFrame => "not_frame",
        EditErr::BadSize => "bad_size",
        EditErr::BadJson(_) | EditErr::NotInteger(_) => "bad_canvas",
    })?;
    if out != text {
        write_over(&path, out.as_bytes()).map_err(|_| "io")?;
    }
    let digest = fs::load(repo, file).map_err(|e| e.word())?.digest();
    Ok(ok(json!({"digest": digest})))
}

/// Writes into the file that is there, not a new one put in its place: its owner and permissions stay (the service
/// may run as another account than the repo's).
fn write_over(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// The op's name on the wire, for the log.
fn name(op: &Op) -> &'static str {
    match op {
        Op::CanvasList { .. } => "canvas_list",
        Op::CanvasFiles { .. } => "canvas_files",
        Op::ProjectFile { .. } => "project_file",
        Op::CanvasPlace { .. } => "canvas_place",
        _ => "",
    }
}

/// `reply` on a thread of its own, from the service's data root; `slow` after `SLOW`.
async fn answer(state: &State, op: Op) -> Value {
    let Some(root) = state.own_name.data_root().map(Path::to_path_buf) else { return err("no_dir") };
    match tokio::time::timeout(SLOW, tokio::task::spawn_blocking(move || reply(&root, &op))).await {
        Ok(Ok(v)) => v,
        Ok(Err(_)) => err("io"),
        Err(_) => err("slow"),
    }
}

/// The log line, with the op's name and counts only, never the project, a path or a node. `canvas_list` and
/// `canvas_files` are asked every few seconds: a success writes nothing (as `logs`).
fn note(state: &State, by: By<'_>, op: &Op, r: &Value) {
    let mut f = json!({"op": name(op)});
    match (op, r["error"].as_str()) {
        (_, Some(e)) => f["error"] = json!(e),
        (Op::ProjectFile { .. }, None) => f["bytes"] = r["size"].clone(),
        (Op::CanvasPlace { .. }, None) => f["result"] = json!("ok"),
        _ => return,
    }
    let lvl = if r["ok"] == true { Lvl::Info } else { Lvl::Warn };
    state.log.event(lvl, "canvas", by.fields(f));
}

/// From another device: a key-trusted one only, as for the Host's settings.
pub(crate) async fn request(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> Result<()> {
    let r = match admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        Ok(_) => {
            let what = op.clone();
            let r = answer(state, op).await;
            note(state, By::Remote(peer), &what, &r);
            r
        }
        Err(d) => {
            state.log.event(Lvl::Warn, "canvas_refused", By::Remote(peer).fields(json!({"op": name(&op), "reason": d.as_str()})));
            err(d.as_str())
        }
    };
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    Ok(())
}

/// IPC `canvas_list`, `canvas_files`, `project_file` and `canvas_place`, with the op's fields: for this device's app and
/// commands, about this device's repos only.
pub(crate) async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let mut v = cmd.clone();
    v["op"] = cmd["cmd"].clone();
    let op = match serde_json::from_value::<Op>(v) {
        Ok(op @ (Op::CanvasList { .. } | Op::CanvasFiles { .. } | Op::ProjectFile { .. } | Op::CanvasPlace { .. })) => op,
        _ => return err("bad_args"),
    };
    let what = op.clone();
    let r = answer(state, op).await;
    note(state, By::Local, &what, &r);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_ctx::local::{save_local, Here};
    use std::collections::BTreeMap;
    use std::fs as stdfs;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const ARCH: &str = "graph TD\n  hub --> service\n";
    const TABLE: &str = "---\nentries:\n  - use: 画布\n    class: canvas\n    kind: dir\n    where: canvas/\n---\n";

    /// The sample source plus a container drawing `docs/arch.mmd`.
    fn source_text() -> String {
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        doc["nodes"].as_array_mut().unwrap().push(json!({
            "id": "c3", "type": "group", "x": 0, "y": 700, "width": 960, "height": 320, "label": "架构",
            "rapp": {"v": 1, "role": "frame", "template": "mermaid", "source": {"file": "docs/arch.mmd"}}
        }));
        serde_json::to_string_pretty(&doc).unwrap()
    }

    fn board() -> &'static str {
        rapp_canvas::template::BUILTIN.iter().find(|(id, _)| *id == "board").unwrap().1
    }

    /// A data root that knows project `p1`, and its repo.
    struct Fix {
        home: tempfile::TempDir,
        repo: tempfile::TempDir,
    }

    impl Fix {
        fn new() -> Fix {
            let (home, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let r = repo.path();
            stdfs::create_dir_all(r.join("canvas/templates")).unwrap();
            stdfs::create_dir_all(r.join("docs")).unwrap();
            stdfs::write(r.join("CONTEXT.md"), TABLE).unwrap();
            stdfs::write(r.join("canvas/progress.canvas"), source_text()).unwrap();
            stdfs::write(r.join("canvas/templates/board.yaml"), board()).unwrap();
            stdfs::write(r.join("docs/arch.mmd"), ARCH).unwrap();
            stdfs::write(r.join("docs/a.md"), "# 架构\n先做汇聚。\n").unwrap();
            let mut all = BTreeMap::new();
            all.insert("p1".to_string(), Here { dir: r.to_string_lossy().into_owned(), repo: "git@h:a/b.git".into() });
            save_local(home.path(), &all).unwrap();
            Fix { home, repo }
        }

        fn ask(&self, op: Op) -> Value {
            reply(self.home.path(), &op)
        }

        fn files(&self, file: &str, digest: Option<&str>) -> Value {
            self.ask(Op::CanvasFiles { project: "p1".into(), file: file.into(), digest: digest.map(Into::into) })
        }

        fn file(&self, path: &str) -> Value {
            self.ask(Op::ProjectFile { project: "p1".into(), path: path.into() })
        }

        fn place(&self, node: &str, x: i64, y: i64, width: i64, height: i64) -> Value {
            let file = "canvas/progress.canvas".to_string();
            self.ask(Op::CanvasPlace { project: "p1".into(), file, node: node.into(), x, y, width, height })
        }
    }

    #[test]
    fn list_names_the_canvases() {
        let f = Fix::new();
        let r = f.ask(Op::CanvasList { project: "p1".into() });
        assert_eq!(r, json!({"ok": true, "canvas_dir": "canvas/", "canvases": ["canvas/progress.canvas"]}));
        stdfs::write(f.repo.path().join("CONTEXT.md"), "---\nentries:\n  - use: 记录\n    kind: dir\n    where: notes/\n---\n").unwrap();
        let r = f.ask(Op::CanvasList { project: "p1".into() });
        assert_eq!(r, json!({"ok": true, "canvas_dir": null, "canvases": []}));
        stdfs::write(f.repo.path().join("CONTEXT.md"), "---\nentries:\n  - use: 画布\n    class: board\n    kind: dir\n    where: canvas/\n---\n").unwrap();
        assert_eq!(f.ask(Op::CanvasList { project: "p1".into() })["error"], "bad_table");
        assert_eq!(f.ask(Op::CanvasList { project: "p9".into() })["error"], "no_dir");
    }

    #[test]
    fn files_then_unchanged() {
        let f = Fix::new();
        let first = f.files("canvas/progress.canvas", None);
        assert_eq!(first["ok"], true, "{first}");
        let loaded = rapp_canvas::fs::load(f.repo.path(), "canvas/progress.canvas").unwrap();
        let got: rapp_canvas::bundle::Bundle = serde_json::from_value(first["bundle"].clone()).unwrap();
        assert_eq!(got, loaded);
        assert_eq!(first["digest"], loaded.digest());
        let d1 = first["digest"].as_str().unwrap().to_string();

        let again = f.files("canvas/progress.canvas", Some(&d1));
        assert_eq!(again, json!({"ok": true, "digest": d1, "unchanged": true}));
        // Someone else's digest gets the package.
        assert!(f.files("canvas/progress.canvas", Some("0000")).get("bundle").is_some());

        stdfs::write(f.repo.path().join("docs/arch.mmd"), "graph TD\n  hub --> center\n").unwrap();
        let after = f.files("canvas/progress.canvas", Some(&d1));
        let d2 = after["digest"].as_str().unwrap().to_string();
        assert_ne!(d2, d1);
        assert_eq!(after["bundle"]["files"]["docs/arch.mmd"], "graph TD\n  hub --> center\n");

        stdfs::write(f.repo.path().join("canvas/templates/board.yaml"), format!("{} ", board())).unwrap();
        let after = f.files("canvas/progress.canvas", Some(&d2));
        assert_ne!(after["digest"], d2);
        assert!(after.get("bundle").is_some());
    }

    #[test]
    fn files_refuse_outside_and_missing() {
        let f = Fix::new();
        assert_eq!(f.files("../x.canvas", None)["error"], "outside");
        assert_eq!(f.files("canvas/none.canvas", None)["error"], "not_found");
        let big = format!("{{\"nodes\":[],\"pad\":\"{}\"}}", "x".repeat(rapp_canvas::fs::FILE_MAX as usize));
        stdfs::write(f.repo.path().join("canvas/big.canvas"), big).unwrap();
        assert_eq!(f.files("canvas/big.canvas", None)["error"], "too_big");
        assert_eq!(f.ask(Op::CanvasFiles { project: "p9".into(), file: "canvas/progress.canvas".into(), digest: None })["error"], "no_dir");
    }

    #[test]
    fn project_file_refuses_escapes() {
        let f = Fix::new();
        stdfs::write(f.home.path().join("secret"), "s").unwrap();
        for path in ["../secret", "/etc/hosts", "~/x", "docs/../../secret"] {
            assert_eq!(f.file(path)["error"], "outside", "{path}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(f.home.path().join("secret"), f.repo.path().join("docs/link")).unwrap();
            assert_eq!(f.file("docs/link")["error"], "outside");
        }
        let r = f.file("docs/a.md");
        let want = stdfs::read(f.repo.path().join("docs/a.md")).unwrap();
        assert_eq!((r["ok"].clone(), r["path"].clone(), r["size"].clone()), (json!(true), json!("docs/a.md"), json!(want.len())));
        let data = data_encoding::BASE64.decode(r["data"].as_str().unwrap().as_bytes()).unwrap();
        assert_eq!(data, want);
        assert_eq!(f.file("docs/none.md")["error"], "not_found");

        // A picture is bytes, not text.
        let png = [b"\x89PNG\r\n\x1a\n".to_vec(), vec![0xff; 700 * 1024]].concat();
        stdfs::write(f.repo.path().join("docs/shot.png"), &png).unwrap();
        let r = f.file("docs/shot.png");
        assert_eq!(r["size"], png.len());
        assert!(serde_json::to_string(&r).unwrap().len() <= FILES_LINE);
        // The reply of one at the limit would not fit in a line the asker reads.
        stdfs::write(f.repo.path().join("docs/max.bin"), vec![1u8; PROJECT_FILE_MAX as usize]).unwrap();
        assert_eq!(f.file("docs/max.bin")["error"], "too_big");
        stdfs::write(f.repo.path().join("docs/big.bin"), vec![1u8; PROJECT_FILE_MAX as usize + 1]).unwrap();
        assert_eq!(f.file("docs/big.bin")["error"], "too_big");
    }

    #[test]
    fn place_writes_only_four_numbers() {
        let f = Fix::new();
        let path = f.repo.path().join("canvas/progress.canvas");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            stdfs::set_permissions(&path, stdfs::Permissions::from_mode(0o640)).unwrap();
        }
        let before = stdfs::read_to_string(&path).unwrap();
        let r = f.place("c1", 0, 0, 1200, 300);
        assert_eq!(r["ok"], true, "{r}");
        let after = stdfs::read_to_string(&path).unwrap();
        assert_eq!(after, rapp_canvas::edit::place(&before, "c1", 0, 0, 1200, 300).unwrap());
        assert_ne!(after, before);
        let loaded = rapp_canvas::fs::load(f.repo.path(), "canvas/progress.canvas").unwrap();
        assert_eq!(r, json!({"ok": true, "digest": loaded.digest()}));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(stdfs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
        }

        assert_eq!(f.place("t1", 0, 0, 10, 10)["error"], "not_frame");
        assert_eq!(f.place("c1", 0, 0, -1, 10)["error"], "bad_size");
        assert_eq!(f.place("c9", 0, 0, 10, 10)["error"], "not_found");
        stdfs::write(&path, "{ not json").unwrap();
        assert_eq!(f.place("c1", 0, 0, 10, 10)["error"], "bad_canvas");
        let outside = Op::CanvasPlace { project: "p1".into(), file: "../x.canvas".into(), node: "c1".into(), x: 0, y: 0, width: 1, height: 1 };
        assert_eq!(f.ask(outside)["error"], "outside");
        assert_eq!(stdfs::read_to_string(&path).unwrap(), "{ not json");
    }

    /// The four ops reach this module from another device (not "unknown op"), past the same gate as the Host's settings,
    /// and the IPC commands read the projects of the service's data root.
    #[tokio::test]
    async fn canvas_ops_are_dispatched() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let state = &d.svc.state;
        let ops = [
            Op::CanvasList { project: "p9".into() },
            Op::CanvasFiles { project: "p9".into(), file: "canvas/a.canvas".into(), digest: None },
            Op::ProjectFile { project: "p9".into(), path: "docs/a.md".into() },
            Op::CanvasPlace { project: "p9".into(), file: "canvas/a.canvas".into(), node: "c1".into(), x: 0, y: 0, width: 1, height: 1 },
        ];
        for (fp, want) in [(None, "not supported"), (Some(rapp_wire::Fp([7; 32])), "no_dir")] {
            for op in &ops {
                let peer = Peer { addr: String::new(), name: None, id: None, path: "lan", fp, guest: false };
                let (near, mut far) = tokio::io::duplex(1 << 16);
                let v = serde_json::to_value(op).unwrap();
                let (done, got) = tokio::join!(crate::peer::serve_value(state, Box::new(near), v, peer), rapp_net::line::read_json(&mut far));
                done.unwrap();
                assert_eq!(got.unwrap()["error"], want, "{op:?}");
            }
        }

        let f = Fix::new();
        let mut all = BTreeMap::new();
        all.insert("p1".to_string(), Here { dir: f.repo.path().to_string_lossy().into_owned(), repo: "git@h:a/b.git".into() });
        save_local(d.dir.path(), &all).unwrap();
        let r = ipc(state, &json!({"cmd": "canvas_list", "project": "p1"})).await;
        assert_eq!(r["canvases"], json!(["canvas/progress.canvas"]), "{r}");
        let r = ipc(state, &json!({"cmd": "canvas_files", "project": "p1", "file": "canvas/progress.canvas"})).await;
        let d1 = r["digest"].as_str().unwrap().to_string();
        let r = ipc(state, &json!({"cmd": "canvas_files", "project": "p1", "file": "canvas/progress.canvas", "digest": d1})).await;
        assert_eq!(r["unchanged"], true, "{r}");
        let r = ipc(state, &json!({"cmd": "project_file", "project": "p1", "path": "docs/a.md"})).await;
        assert_eq!(r["path"], "docs/a.md", "{r}");
        let place = json!({"cmd": "canvas_place", "project": "p1", "file": "canvas/progress.canvas", "node": "c1", "x": 0, "y": 0, "width": 1200, "height": 300});
        assert_eq!(ipc(state, &place).await["ok"], true);
        assert_eq!(ipc(state, &json!({"cmd": "canvas_list"})).await["error"], "bad_args");
    }
}
