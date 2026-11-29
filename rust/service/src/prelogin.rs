//! Pre-login desktop-only mode (`rapp-service --prelogin [--occupied]`, Plan F Task 7).
//!
//! Runs as SYSTEM before anyone logs in: strictly read-only on the owner's data root,
//! ignores `RAPP_BIN_DIR` and config paths, disables IPC/sync/autolock/outbox/term/ports/updates,
//! and serves only desktop sessions (or reports `"other user"` when occupied).

use std::pin::Pin;
use std::sync::Arc;

use anyhow::Result;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::config::Config;

pub const REASON_OCCUPIED: &str = "other user";

/// Pre-login runtime policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prelogin {
    pub occupied: bool,
}

impl Prelogin {
    /// Fixed capabilities advertised in `list_apps` while in prelogin mode.
    pub fn capabilities(self) -> Value {
        if self.occupied {
            json!({
                "graphical": false,
                "desktop": false,
                "applications": false,
                "terminal": false,
                "ports": false,
            })
        } else {
            json!({
                "graphical": true,
                "desktop": true,
                "applications": false,
                "terminal": false,
                "ports": false,
            })
        }
    }

    /// Fixed `permissions` object when another user occupies the physical console (spec §7.2).
    pub fn occupied_permissions() -> Value {
        json!({
            "screen_recording": false,
            "accessibility": true,
            "platform": "windows",
            "applications": false,
            "error": REASON_OCCUPIED,
        })
    }

    /// Checks whether `app` may be opened in this prelogin state.
    pub fn allows_app(self, app: &str) -> Result<(), &'static str> {
        if self.occupied {
            return Err(REASON_OCCUPIED);
        }
        if app == "desktop:" || app.starts_with("desktop:") {
            Ok(())
        } else {
            Err("prelogin only supports desktop sessions")
        }
    }
}

/// Returns a sanitized view of `full` containing ONLY relay, device identity, and peer port.
/// Clears every optional setting that controls updates, autolock, IPC, or logging behavior so
/// a SYSTEM prelogin process never trusts runnable/writable paths from the owner's data root.
///
/// Exhaustively destructures `Config` so adding any new field requires an explicit decision here.
pub fn allowed_config(full: &Config) -> Config {
    let Config {
        id,
        name,
        password,
        port,
        ipc_port: _,
        update_url: _,
        auto_update: _,
        check_updates: _,
        auto_lock: _,
        no_lock: _,
        relay,
        key,
        forward_log: _,
        legacy_dropped: _,
    } = full;
    Config {
        id: id.clone(),
        name: name.clone(),
        password: password.clone(),
        port: *port,
        ipc_port: None,
        update_url: None,
        auto_update: None,
        check_updates: None,
        auto_lock: None,
        no_lock: None,
        relay: relay.clone(),
        key: key.clone(),
        forward_log: None,
        legacy_dropped: false,
    }
}

/// A `rapp-host` process obtained through `spawn-host` (or an injectable fake in tests).
pub struct SpawnedHost {
    pub stdin: Pin<Box<dyn AsyncWrite + Send>>,
    pub stdout: Pin<Box<dyn AsyncRead + Send>>,
    pub stderr: Pin<Box<dyn AsyncRead + Send>>,
    /// Waits for exit (with 2 s grace termination on drop/stop); returns exit code if known.
    pub wait: Pin<Box<dyn std::future::Future<Output = Option<i32>> + Send>>,
}

/// Strategy for spawning console `rapp-host` workers in `--prelogin` mode.
pub trait HostSpawner: Send + Sync {
    fn spawn(&self, args: &[String]) -> Result<SpawnedHost>;
}

pub type SharedHostSpawner = Arc<dyn HostSpawner>;

/// Windows production spawner using `rapp-svc` `Request::SpawnHost` over `\\.\pipe\rapp-svc`.
#[cfg(windows)]
pub struct SvcHostSpawner;

#[cfg(windows)]
impl HostSpawner for SvcHostSpawner {
    fn spawn(&self, args: &[String]) -> Result<SpawnedHost> {
        use anyhow::{anyhow, bail};
        use rapp_svc_windows::client;
        use rapp_svc_windows::proto::Request;
        use std::os::windows::io::FromRawHandle;
        use std::time::Duration;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, TerminateProcess, WaitForSingleObject,
        };

        let resp = client::request(
            r"\\.\pipe\rapp-svc",
            &Request::SpawnHost { args: args.to_vec() },
            Duration::from_secs(10),
        )
        .map_err(|e| anyhow!("spawn-host rpc: {e}"))?;
        if !resp.ok {
            bail!("{}", resp.error.unwrap_or_else(|| "spawn-host refused".into()));
        }
        let sp = resp.spawned.ok_or_else(|| anyhow!("spawn-host missing handles"))?;

        struct OwnedProc(HANDLE);
        // SAFETY: Win32 process handle is thread-safe for wait/terminate and closed once on final Drop.
        unsafe impl Send for OwnedProc {}
        unsafe impl Sync for OwnedProc {}
        impl Drop for OwnedProc {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        CloseHandle(self.0);
                    }
                }
            }
        }

        // SAFETY: `rapp-svc` duplicated these handles directly into our process.
        let stdin_file = unsafe { std::fs::File::from_raw_handle(sp.stdin as *mut _) };
        let stdout_file = unsafe { std::fs::File::from_raw_handle(sp.stdout as *mut _) };
        let stderr_file = unsafe { std::fs::File::from_raw_handle(sp.stderr as *mut _) };
        let proc_arc = Arc::new(OwnedProc(sp.process as HANDLE));
        let proc_for_stdin = proc_arc.clone();

        // Bridge blocking anonymous pipe handles to async tokio duplex streams so
        // closing stdin cleanly drops the OS write end and triggers EOF on the child.
        let (stdin_tx, mut stdin_rx) = tokio::io::duplex(16 * 1024);
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = [0u8; 4096];
            let mut file = Some(stdin_file);
            loop {
                match stdin_rx.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let chunk = buf[..n].to_vec();
                        let Some(mut f) = file.take() else { break };
                        let res = tokio::task::spawn_blocking(move || {
                            use std::io::Write;
                            let ok = f.write_all(&chunk).is_ok();
                            (f, ok)
                        })
                        .await;
                        match res {
                            Ok((f, true)) => file = Some(f),
                            _ => break,
                        }
                    }
                }
            }
            drop(file);
            // Dropping `file` closes the write end of stdin -> child sees EOF.
            // Give child 2 s to exit cleanly, then TerminateProcess (Plan F Task 7).
            let _ = tokio::task::spawn_blocking(move || unsafe {
                if WaitForSingleObject(proc_for_stdin.0, 2_000) != WAIT_OBJECT_0 {
                    TerminateProcess(proc_for_stdin.0, 1);
                }
            })
            .await;
        });

        let (mut stdout_wr, stdout_rd) = tokio::io::duplex(64 * 1024);
        let rt_handle = tokio::runtime::Handle::current();
        let rt_out = rt_handle.clone();
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut file = stdout_file;
            let mut buf = [0u8; 4096];
            loop {
                match file.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = buf[..n].to_vec();
                        let ok = rt_out.block_on(async {
                            use tokio::io::AsyncWriteExt;
                            stdout_wr.write_all(&data).await.is_ok()
                        });
                        if !ok {
                            break;
                        }
                    }
                }
            }
        });

        let (mut stderr_wr, stderr_rd) = tokio::io::duplex(16 * 1024);
        let rt_err = rt_handle;
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut file = stderr_file;
            let mut buf = [0u8; 4096];
            loop {
                match file.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = buf[..n].to_vec();
                        let ok = rt_err.block_on(async {
                            use tokio::io::AsyncWriteExt;
                            stderr_wr.write_all(&data).await.is_ok()
                        });
                        if !ok {
                            break;
                        }
                    }
                }
            }
        });

        let wait = Box::pin(async move {
            tokio::task::spawn_blocking(move || unsafe {
                WaitForSingleObject(proc_arc.0, u32::MAX);
                let mut c = 0u32;
                let ok = GetExitCodeProcess(proc_arc.0, &mut c) != 0;
                ok.then_some(c as i32)
            })
            .await
            .ok()
            .flatten()
        });

        Ok(SpawnedHost {
            stdin: Box::pin(stdin_tx),
            stdout: Box::pin(stdout_rd),
            stderr: Box::pin(stderr_rd),
            wait,
        })
    }
}
