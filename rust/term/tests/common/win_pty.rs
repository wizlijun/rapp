//! Windows terminal test harness: runs `rapp-term.exe run` inside a bundled ConPTY created by the test,
//! and provides a `WinViewer` speaking the loopback TCP local protocol.

#![cfg(windows)]
#![allow(dead_code)]

use rapp_term::pty::conpty::{ConPty, ConPtyChild};
use rapp_term::pty::local::{self, Status};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

pub const BIN: &str = env!("CARGO_BIN_EXE_rapp-term");
pub const WAIT: Duration = Duration::from_secs(10);

/// Locates the fetched `conpty.dll` + `OpenConsole.exe` directory.
pub fn conpty_source_dir() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(td) = std::env::var("CARGO_TARGET_DIR") {
        candidates.push(PathBuf::from(td).join("conpty"));
    }
    if let Some(target_dir) = Path::new(BIN).parent().and_then(Path::parent) {
        candidates.push(target_dir.join("conpty"));
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(rust_dir) = manifest_dir.parent() {
        candidates.push(rust_dir.join("target").join("conpty"));
    }
    for dir in &candidates {
        if dir.join("conpty.dll").is_file() && dir.join("OpenConsole.exe").is_file() {
            return dir.clone();
        }
    }
    panic!(
        "bundled ConPTY files not found in {:?}; run scripts\\fetch-conpty.ps1 first",
        candidates
    );
}

/// Ensures `conpty.dll` and `OpenConsole.exe` are staged next to `rapp-term.exe` so tests can launch it.
pub fn ensure_conpty_beside_bin() -> PathBuf {
    static ONCE: Once = Once::new();
    let bin_dir = Path::new(BIN).parent().expect("BIN has parent").to_path_buf();
    ONCE.call_once(|| {
        let src = conpty_source_dir();
        for name in ["conpty.dll", "OpenConsole.exe"] {
            let from = src.join(name);
            let to = bin_dir.join(name);
            if !to.is_file() {
                let _ = std::fs::copy(&from, &to);
            }
        }
    });
    bin_dir.join("conpty.dll")
}

/// `rapp-term.exe run --dir <dir> <args…>` running inside a 100×30 bundled ConPTY held by the test.
pub struct WinWindow {
    pty: Option<ConPty>,
    child: ConPtyChild,
    writer: Option<std::fs::File>,
    out: Arc<Mutex<Vec<u8>>>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl WinWindow {
    pub fn start(dir: &Path, args: &[&str]) -> Self {
        Self::start_with_size(dir, args, 100, 30, &[])
    }

    pub fn start_with_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Self {
        Self::start_with_size(dir, args, 100, 30, env)
    }

    pub fn start_with_size(dir: &Path, args: &[&str], cols: u16, rows: u16, env: &[(&str, &str)]) -> Self {
        let dll = ensure_conpty_beside_bin();
        let mut pty = ConPty::open_with_dll(&dll, cols, rows).expect("open outer test ConPTY");
        let mut argv: Vec<String> = vec!["run".into(), "--dir".into(), dir.to_string_lossy().into_owned()];
        argv.extend(args.iter().map(|s| (*s).to_string()));
        let env_set: Vec<(String, String)> = env.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        let child = pty.spawn(BIN, &argv, None, &env_set, &[]).expect("spawn rapp-term run in outer ConPTY");
        let mut reader = pty.take_reader().expect("outer reader");
        let writer = pty.take_writer().expect("outer writer");
        let out = Arc::new(Mutex::new(Vec::new()));
        let sink = out.clone();
        let handle = std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sink.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&buf[..n]),
                }
            }
        });
        WinWindow { pty: Some(pty), child, writer: Some(writer), out, reader: Some(handle) }
    }

    /// Spawns an arbitrary program directly inside an outer test ConPTY (used e.g. for console mode restore checks).
    pub fn spawn_raw(program: &str, args: &[String], cols: u16, rows: u16, env: &[(&str, &str)]) -> Self {
        let dll = ensure_conpty_beside_bin();
        let mut pty = ConPty::open_with_dll(&dll, cols, rows).expect("open outer test ConPTY");
        let env_set: Vec<(String, String)> = env.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        let child = pty.spawn(program, args, None, &env_set, &[]).expect("spawn program in outer ConPTY");
        let mut reader = pty.take_reader().expect("outer reader");
        let writer = pty.take_writer().expect("outer writer");
        let out = Arc::new(Mutex::new(Vec::new()));
        let sink = out.clone();
        let handle = std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sink.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&buf[..n]),
                }
            }
        });
        WinWindow { pty: Some(pty), child, writer: Some(writer), out, reader: Some(handle) }
    }

    pub fn pid(&self) -> u32 {
        self.child.pid()
    }

    pub fn output_bytes(&self) -> Vec<u8> {
        self.out.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn output(&self) -> String {
        String::from_utf8_lossy(&self.output_bytes()).into_owned()
    }

    pub fn wait_output(&self, text: &str) {
        let end = Instant::now() + WAIT;
        while !self.output().contains(text) {
            assert!(Instant::now() < end, "outer window never showed {text:?}: {:?}", self.output());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn type_in(&mut self, bytes: &[u8]) {
        let w = self.writer.as_mut().expect("outer window is open");
        w.write_all(bytes).unwrap();
        w.flush().unwrap();
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        self.pty.as_ref().expect("outer window is open").resize(cols, rows).unwrap();
    }

    /// Closes the outer ConPTY (as clicking the terminal window close button does).
    pub fn close(&mut self) {
        self.writer = None;
        if let Some(p) = self.pty.take() {
            p.close();
        }
    }

    pub fn wait_exit(&mut self) -> u32 {
        let end = Instant::now() + WAIT;
        loop {
            if let Some(code) = self.child.try_wait().unwrap() {
                // Close outer ConPTY so the reader thread drains and finishes cleanly.
                self.close();
                if let Some(r) = self.reader.take() {
                    let _ = r.join();
                }
                return code;
            }
            assert!(Instant::now() < end, "child did not exit within {WAIT:?}; output: {:?}", self.output());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for WinWindow {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("outer window showed: {:?}", self.output());
        }
        self.writer = None;
        if let Some(p) = self.pty.take() {
            p.close();
        }
        let end = Instant::now() + Duration::from_secs(2);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        if matches!(self.child.try_wait(), Ok(None)) {
            self.child.terminate();
        }
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
    }
}

/// Waits for a `run` named `name` to register in `dir`.
pub async fn wait_status(dir: &Path, name: &str) -> Status {
    local::ensure_dirs(dir).unwrap();
    let token = local::token(dir).unwrap();
    let end = Instant::now() + WAIT;
    loop {
        if let Some(s) = local::scan(dir, &token).await.into_iter().find(|s| s.name == name) {
            return s;
        }
        assert!(Instant::now() < end, "no run named {name} came up in {}", dir.display());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits for a `run` with `pid` to register in `dir`.
pub async fn wait_status_pid(dir: &Path, pid: u32) -> Status {
    local::ensure_dirs(dir).unwrap();
    let token = local::token(dir).unwrap();
    let end = Instant::now() + WAIT;
    loop {
        if let Some(s) = local::scan(dir, &token).await.into_iter().find(|s| s.pid == pid) {
            return s;
        }
        assert!(Instant::now() < end, "no run with pid {pid} came up in {}", dir.display());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub fn endpoint_of(dir: &Path, pid: u32) -> PathBuf {
    local::endpoint_path(dir, pid).unwrap()
}

/// One viewer on the local TCP protocol, keeping the reconstructed screen lines.
pub struct WinViewer {
    r: BufReader<OwnedReadHalf>,
    w: OwnedWriteHalf,
    pub cols: u16,
    pub rows: u16,
    pub lines: BTreeMap<u16, String>,
    mid: bool,
}

impl WinViewer {
    pub async fn connect_pid(dir: &Path, pid: u32) -> Self {
        let token = local::token(dir).unwrap();
        let stream = local::connect(&endpoint_of(dir, pid), "view", &token).await.unwrap();
        let (r, w) = stream.into_split();
        WinViewer { r: BufReader::new(r), w, cols: 0, rows: 0, lines: BTreeMap::new(), mid: false }
    }

    pub async fn next(&mut self) -> Value {
        let mut s = String::new();
        let n = tokio::time::timeout(WAIT, self.r.read_line(&mut s))
            .await
            .expect("timed out waiting for viewer line")
            .unwrap();
        if n == 0 {
            return Value::Null;
        }
        let v: Value = serde_json::from_str(&s).unwrap();
        if v["t"] == "screen" {
            self.apply(&v).await;
        }
        v
    }

    async fn apply(&mut self, v: &Value) {
        if v["full"] == true && !self.mid {
            self.lines.clear();
        }
        self.cols = v["cols"].as_u64().unwrap() as u16;
        self.rows = v["rows"].as_u64().unwrap() as u16;
        for l in v["lines"].as_array().unwrap() {
            self.lines.insert(l[0].as_u64().unwrap() as u16, l[1].as_str().unwrap().to_string());
        }
        self.mid = v["more"] == true;
        if !self.mid {
            let _ = self.w.write_all(format!("{}\n", json!({"t":"ack","rev":v["rev"]})).as_bytes()).await;
        }
    }

    pub async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    pub async fn open(&mut self) -> Value {
        let hello = self.next().await;
        assert_eq!((hello["t"].as_str(), hello["backend"].as_str()), (Some("hello"), Some("pty")), "{hello}");
        assert_eq!(self.next().await["t"], "panes");
        self.send(json!({"t":"view","pane":"%0","cols":80,"rows":24})).await;
        loop {
            let v = self.next().await;
            if v["t"] == "screen" {
                return v;
            }
        }
    }

    pub fn screen_text(&self) -> String {
        self.lines.values().cloned().collect::<Vec<_>>().join("\n")
    }

    pub async fn wait_text(&mut self, needle: &str) {
        if self.screen_text().contains(needle) {
            return;
        }
        let end = Instant::now() + WAIT;
        loop {
            assert!(Instant::now() < end, "screen never showed {needle:?}; lines: {:?}", self.lines);
            let v = self.next().await;
            if self.screen_text().contains(needle) {
                return;
            }
            assert!(!v.is_null(), "stream ended before {needle:?}; lines: {:?}", self.lines);
        }
    }
}
