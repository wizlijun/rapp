//! The Worker's HTTP, through curl (the same program the updater uses, so no HTTP stack is added). The key and the
//! edit token go to curl on stdin as a config, never in argv; the body is a file, the reply a file.

use super::Fail;
use rand::Rng;
use rapp_net::msg::Secret;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::AsyncWriteExt;

/// What the Worker said, as a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WErr {
    /// 409: the page name is taken by another edit token.
    Conflict,
    /// 401.
    BadKey,
    /// 404 or 405: something answers, but it is not the Worker.
    NotWorker,
    /// 415.
    Unsupported,
    /// 413.
    TooBig,
    /// curl got no answer at all.
    NoWorker,
    /// Anything else, an unreadable 200 too.
    Failed,
}

impl From<WErr> for Fail {
    /// `TooBig` carries no name here; the caller that knows the file's name puts it in.
    fn from(e: WErr) -> Fail {
        match e {
            WErr::Conflict | WErr::Failed => Fail::WorkerFailed,
            WErr::BadKey => Fail::BadKey,
            WErr::NotWorker => Fail::NotWorker,
            WErr::Unsupported => Fail::Kind,
            WErr::TooBig => Fail::TooBig(String::new()),
            WErr::NoWorker => Fail::NoWorker,
        }
    }
}

/// A file the Worker took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    pub id: String,
    pub ext: String,
    pub url: String,
}

pub struct Worker {
    base: String,
    key: Secret,
    tmp: PathBuf,
}

impl std::fmt::Debug for Worker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Worker").field("base", &self.base).finish_non_exhaustive()
    }
}

/// Files made for one request; they are removed when it is over, however it ends.
struct Scratch(Vec<PathBuf>);

impl Drop for Scratch {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Only https, or http to this machine (a test, a Worker run by hand).
fn base_ok(base: &str) -> Option<String> {
    let base = base.trim().trim_end_matches('/');
    let (scheme, after) = base.split_once("://")?;
    let https = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let rest = after;
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', ' ']) || !rest.is_ascii() {
        return None;
    }
    let host = if let Some(v6) = rest.strip_prefix('[') { v6.split(']').next()? } else { rest.split(':').next()? };
    if host.is_empty() {
        return None;
    }
    if !https && !matches!(host.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "::1") {
        return None;
    }
    Some(format!("{}://{after}", scheme.to_ascii_lowercase()))
}

fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o
}

impl Worker {
    pub fn new(base: &str, key: Secret, tmp: PathBuf) -> Result<Worker, Fail> {
        let base = base_ok(base).ok_or(Fail::BadSettings)?;
        if key.0.is_empty() || key.0.chars().any(char::is_control) {
            return Err(Fail::BadSettings);
        }
        Ok(Worker { base, key, tmp })
    }

    /// The address it was given, as it is used: lowercase scheme, no trailing `/`.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The page `slug` with `html`, for `ttl` seconds. The reply's address.
    pub async fn publish(&self, slug: &str, token: &str, html: &str, ttl: u64, name: &str) -> Result<String, WErr> {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let body = json!({
            "slug": slug,
            "edit_token": token,
            "html": html,
            "expires_in_seconds": ttl,
            "metadata": {"original_filename": name, "source_ext": ext, "src": ""},
        });
        let mut scratch = Scratch(Vec::new());
        let file = self.scratch_file(&mut scratch, "json")?;
        write_private(&file, body.to_string().as_bytes()).map_err(|_| WErr::Failed)?;
        let v = self.post("/publish", "application/json", &file, token, &[], &mut scratch).await?;
        v["url"].as_str().filter(|u| !u.is_empty()).map(str::to_string).ok_or(WErr::Failed)
    }

    /// A picture or video as it is.
    pub async fn upload(&self, file: &Path, mime: &str, token: &str, ttl: u64, name: &str) -> Result<Uploaded, WErr> {
        let mut headers = vec![("X-Expires-In", ttl.to_string())];
        if !name.is_empty() && name.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            headers.push(("X-Filename", name.to_string()));
        }
        let mut scratch = Scratch(Vec::new());
        let v = self.post("/upload", mime, file, token, &headers, &mut scratch).await?;
        let s = |k: &str| v[k].as_str().filter(|x| !x.is_empty()).map(str::to_string);
        Ok(Uploaded { id: s("id").ok_or(WErr::Failed)?, ext: s("ext").ok_or(WErr::Failed)?, url: s("url").ok_or(WErr::Failed)? })
    }

    fn scratch_file(&self, scratch: &mut Scratch, ext: &str) -> Result<PathBuf, WErr> {
        make_dir(&self.tmp).map_err(|_| WErr::Failed)?;
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let r: u32 = rand::rng().random();
        let p = self.tmp.join(format!("link-{}-{n}-{r:08x}.{ext}", std::process::id()));
        scratch.0.push(p.clone());
        Ok(p)
    }

    async fn post(
        &self,
        path: &str,
        content_type: &str,
        body: &Path,
        token: &str,
        headers: &[(&str, String)],
        scratch: &mut Scratch,
    ) -> Result<Value, WErr> {
        let out = self.scratch_file(scratch, "out")?;
        let mut cmd = rapp_net::proc::tokio_command(rapp_update::runner::curl());
        cmd.args(self.args(path, content_type, body, &out, headers))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|_| WErr::Failed)?;
        let mut stdin = child.stdin.take().ok_or(WErr::Failed)?;
        let config = self.config(token);
        // curl reads the whole config before it connects; a write that fails means curl is already gone.
        let _ = stdin.write_all(config.as_bytes()).await;
        drop(stdin);
        let done = child.wait_with_output().await.map_err(|_| WErr::Failed)?;
        let status: u16 = String::from_utf8_lossy(&done.stdout).trim().parse().unwrap_or(0);
        match status {
            0 => Err(WErr::NoWorker),
            200 => {
                let bytes = std::fs::read(&out).map_err(|_| WErr::Failed)?;
                serde_json::from_slice::<Value>(&bytes).ok().filter(Value::is_object).ok_or(WErr::Failed)
            }
            401 => Err(WErr::BadKey),
            404 | 405 => Err(WErr::NotWorker),
            409 => Err(WErr::Conflict),
            413 => Err(WErr::TooBig),
            415 => Err(WErr::Unsupported),
            _ => Err(WErr::Failed),
        }
    }

    /// curl's arguments. Nothing secret: the key and the token go in `config`.
    fn args(&self, path: &str, content_type: &str, body: &Path, out: &Path, headers: &[(&str, String)]) -> Vec<String> {
        let mut a: Vec<String> = ["-sS", "--proto", "=https,http", "--max-time", "240", "-K", "-", "-o"].map(String::from).into();
        a.push(out.to_string_lossy().into_owned());
        a.extend(["-w", "%{http_code}", "-X", "POST", "-H"].map(String::from));
        a.push(format!("Content-Type: {content_type}"));
        for (k, v) in headers {
            a.push("-H".into());
            a.push(format!("{k}: {v}"));
        }
        a.push("--data-binary".into());
        a.push(format!("@{}", body.to_string_lossy()));
        a.push(format!("{}{path}", self.base));
        a
    }

    /// What goes to curl's stdin.
    fn config(&self, token: &str) -> String {
        format!(
            "header = \"Authorization: Bearer {}\"\nheader = \"X-Edit-Token: {}\"\n",
            quote(&self.key.0),
            quote(token)
        )
    }
}

fn make_dir(p: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p)?;
        if std::fs::metadata(p)?.permissions().mode() & 0o777 != 0o700 {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        std::fs::create_dir_all(p)?;
        rapp_net::private::dir(p)
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::create_dir_all(p)
    }
}

/// A file only this user can read: it holds the edit token.
fn write_private(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(p)?;
    #[cfg(windows)]
    if let Err(e) = rapp_net::private::file(p) {
        drop(f);
        let _ = std::fs::remove_file(p);
        return Err(e);
    }
    f.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeWorker;
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    /// A folder of its own for one test, removed with it.
    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn png(d: &Path) -> PathBuf {
        let p = d.join("a.png");
        std::fs::write(&p, b"\x89PNG\r\n\x1a\nxxxx").unwrap();
        p
    }

    fn client(w: &FakeWorker, d: &Path) -> Worker {
        Worker::new(&w.base, Secret("K3y".into()), d.join("tmp")).unwrap()
    }

    #[tokio::test]
    async fn publishes_and_uploads_with_the_key_on_stdin_only() {
        let d = dir();
        let w = FakeWorker::start("K3y").await;
        let c = client(&w, d.path());
        assert_eq!(
            c.publish("2026-12-11-a-abc", TOKEN, "<p>x</p>", 2_592_000, "a.md").await.unwrap(),
            format!("{}/2026-12-11-a-abc", w.base)
        );
        let img = png(d.path());
        let up = c.upload(&img, "image/png", TOKEN, 3_153_600_000, "a.png").await.unwrap();
        assert!(up.url.starts_with(&format!("{}/f/", w.base)) && up.ext == "png");
        assert_eq!(up.id.len(), 12);
        let s = w.seen();
        assert_eq!((s[0].auth.as_str(), s[1].edit_token.as_str(), s[1].expires_in), ("Bearer K3y", TOKEN, Some(3_153_600_000)));
        assert_eq!(s[1].filename.as_deref(), Some("a.png"));
        let body: Value = serde_json::from_slice(&s[0].body).unwrap();
        assert_eq!((body["html"].as_str(), body["expires_in_seconds"].as_u64()), (Some("<p>x</p>"), Some(2_592_000)));
        assert_eq!(body["metadata"]["source_ext"], "md");
        let argv = c.args("/upload", "image/png", &img, &d.path().join("out"), &[]).join(" ");
        assert!(!argv.contains("Bearer") && !argv.contains(TOKEN) && !argv.contains("K3y"));
        // Nothing of the request stays behind.
        assert_eq!(std::fs::read_dir(d.path().join("tmp")).unwrap().count(), 0);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn scratch_is_private() {
        let d = dir();
        let tmp = d.path().join("tmp");
        std::fs::create_dir(&tmp).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        make_dir(&tmp).unwrap();
        let f = tmp.join("x");
        write_private(&f, b"t").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&tmp).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        }
        #[cfg(windows)]
        {
            let want = rapp_net::private::private_acl().unwrap();
            assert_eq!(rapp_net::private::acl(&tmp).unwrap(), want);
            assert_eq!(rapp_net::private::acl(&f).unwrap(), want);
        }
    }

    #[tokio::test]
    async fn what_the_worker_answers_becomes_a_word() {
        let d = dir();
        let img = png(d.path());
        let w = FakeWorker::start("K3y").await;
        let c = client(&w, d.path());
        let bad = Worker::new(&w.base, Secret("other".into()), d.path().join("tmp")).unwrap();
        assert_eq!(bad.publish("2026-12-11-a-abc", TOKEN, "x", 60, "a.md").await, Err(WErr::BadKey));
        w.next(409, r#"{"error":"slug_conflict"}"#);
        assert_eq!(c.publish("2026-12-11-a-abc", TOKEN, "x", 60, "a.md").await, Err(WErr::Conflict));
        w.next(413, "too big");
        assert_eq!(c.upload(&img, "image/png", TOKEN, 60, "a.png").await.unwrap_err(), WErr::TooBig);
        w.next(415, "no");
        assert_eq!(c.upload(&img, "image/png", TOKEN, 60, "a.png").await.unwrap_err(), WErr::Unsupported);
        w.next(503, "down");
        assert_eq!(c.upload(&img, "image/png", TOKEN, 60, "a.png").await.unwrap_err(), WErr::Failed);
        w.next(200, "<html>");
        assert_eq!(c.publish("2026-12-11-a-abc", TOKEN, "x", 60, "a.md").await, Err(WErr::Failed));
        w.next(404, "nope");
        assert_eq!(c.publish("2026-12-11-a-abc", TOKEN, "x", 60, "a.md").await, Err(WErr::NotWorker));
        w.next(405, "nope");
        assert_eq!(c.publish("2026-12-11-a-abc", TOKEN, "x", 60, "a.md").await, Err(WErr::NotWorker));
        // A Chinese name sends no X-Filename; an ASCII one does.
        c.upload(&img, "image/png", TOKEN, 60, "图.png").await.unwrap();
        c.upload(&img, "image/png", TOKEN, 60, "b.png").await.unwrap();
        let s = w.seen();
        let n = s.len();
        assert_eq!((s[n - 2].filename.clone(), s[n - 1].filename.clone()), (None, Some("b.png".to_string())));
        // A page taken by another token conflicts for real, too.
        c.publish("2026-12-11-z-abc", TOKEN, "x", 60, "z.md").await.unwrap();
        assert_eq!(c.publish("2026-12-11-z-abc", "ffffffffffffffffffffffffffffffff", "y", 60, "z.md").await, Err(WErr::Conflict));
        // Nobody listens.
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let none = Worker::new(&format!("http://127.0.0.1:{port}"), Secret("K3y".into()), d.path().join("tmp")).unwrap();
        assert_eq!(none.publish("2026-12-11-a-abc", TOKEN, "x", 60, "a.md").await, Err(WErr::NoWorker));
    }

    #[test]
    fn only_https_or_loopback_http() {
        let t = || PathBuf::from("t");
        for ok in ["https://s.example", "https://s.example/", "http://127.0.0.1:9", "http://localhost:9", "HTTPS://s.example", "Http://127.0.0.1:9"] {
            assert!(Worker::new(ok, Secret("k".into()), t()).is_ok(), "{ok}");
        }
        for no in ["http://s.example", "HTTP://s.example", "ftp://x", "s.example", "", "https://"] {
            assert!(Worker::new(no, Secret("k".into()), t()).is_err(), "{no}");
        }
        assert_eq!(Worker::new("HTTPS://s.example/", Secret("k".into()), t()).unwrap().base, "https://s.example");
        assert!(Worker::new("https://s", Secret(String::new()), t()).is_err());
        assert!(!format!("{:?}", Worker::new("https://s", Secret("SECRETKEY".into()), t()).unwrap()).contains("SECRETKEY"));
    }

    #[test]
    fn config_escapes() {
        let c = Worker::new("https://s", Secret(r#"a"b\c"#.into()), PathBuf::from("t")).unwrap();
        assert_eq!(c.config("t"), "header = \"Authorization: Bearer a\\\"b\\\\c\"\nheader = \"X-Edit-Token: t\"\n");
        assert!(Worker::new("https://s", Secret("a\nb".into()), PathBuf::from("t")).is_err());
    }

    #[test]
    fn errors_become_fails() {
        for (e, word) in [
            (WErr::Conflict, "worker failed"),
            (WErr::BadKey, "bad key"),
            (WErr::NotWorker, "not a worker"),
            (WErr::Unsupported, "unsupported kind"),
            (WErr::TooBig, "too big"),
            (WErr::NoWorker, "no worker"),
            (WErr::Failed, "worker failed"),
        ] {
            assert_eq!(Fail::from(e).word(), word, "{e:?}");
        }
    }
}
