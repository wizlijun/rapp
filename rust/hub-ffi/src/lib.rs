//! The hub in-process for iOS (spec 2026-11-17-rapp-ipad-duo-design §6.1): `rapp_hub::run` on an in-memory
//! pipe pair behind C functions (`include/rapp_hub.h`). The hub's own code is unchanged.
//!
//! The lines go out one of two ways. `rapp_hub_start` calls a C function (iOS: a Dart
//! `NativeCallable.listener`). `rapp_hub_start_port` posts them to a Dart port with
//! `Dart_PostCObject` (Android): there the engine's isolate can die while the process, and the hub
//! in it, live on (an Activity rebuilt by the system), and calling a deleted `NativeCallable`
//! aborts the process, while a post to a closed port only answers false.

// With the `speech-xasr` feature this library also carries the speech engine's C functions (`xasr_*`, called by
// the app's SpeechEngineXasr.swift), since iOS links a single Rust static library.
#[cfg(feature = "speech-xasr")]
pub use rapp_speech_xasr;

use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rapp_net::log::{Log, Lvl};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

pub type OnLine = extern "C" fn(*const c_char);

/// `Dart_PostCObject` (dart_native_api.h), as Dart's `NativeApi.postCObject` hands it over. Any thread;
/// false when the port is closed (its isolate is gone), and then nothing is delivered. The message is
/// copied before it returns.
pub type PostCObject = unsafe extern "C" fn(port: i64, message: *mut DartCObject) -> bool;

/// `Dart_CObject_Type`: the ones used here.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CObjectKind(pub i32);

impl CObjectKind {
    pub const NULL: Self = Self(0);
    pub const INT64: Self = Self(3);
    pub const STRING: Self = Self(5);
}

/// `Dart_CObject`.
#[repr(C)]
pub struct DartCObject {
    pub kind: CObjectKind,
    pub value: CObjectValue,
}

/// The part of `Dart_CObject`'s value union used here, at its full size.
#[repr(C)]
#[derive(Clone, Copy)]
pub union CObjectValue {
    pub as_int64: i64,
    pub as_string: *const c_char,
    _size: [u64; 5],
}

/// Where the hub's lines go.
#[derive(Clone, Copy)]
enum Out {
    Call(OnLine),
    Port(PostCObject, i64),
}

impl Out {
    fn post(post: PostCObject, port: i64, kind: CObjectKind, value: CObjectValue) -> bool {
        let mut m = DartCObject { kind, value };
        unsafe { post(port, &mut m) }
    }

    /// One line. To a closed port it is dropped.
    fn line(self, line: String) {
        let Ok(c) = std::ffi::CString::new(line) else { return };
        match self {
            // Ownership goes to the callee: Dart's listener reads the line later, then frees it.
            Out::Call(f) => f(c.into_raw()),
            // Copied by the post; `c` is freed here.
            Out::Port(post, port) => {
                Out::post(post, port, CObjectKind::STRING, CObjectValue { as_string: c.as_ptr() });
            }
        }
    }

    /// The end: NULL, or a null message.
    fn end(self) {
        match self {
            Out::Call(f) => f(ptr::null()),
            Out::Port(post, port) => {
                Out::post(post, port, CObjectKind::NULL, CObjectValue { as_int64: 0 });
            }
        }
    }

    /// A port whose isolate is gone: probed with an int, which the receiver ignores. A callback is never gone.
    fn gone(self) -> bool {
        match self {
            Out::Call(_) => false,
            Out::Port(post, port) => !Out::post(post, port, CObjectKind::INT64, CObjectValue { as_int64: 0 }),
        }
    }
}

/// A running hub: its runtime, the writer of its input and the task running it (and, last, signalling the end).
struct Running {
    rt: tokio::runtime::Runtime,
    input: mpsc::UnboundedSender<String>,
    hub: tokio::task::JoinHandle<()>,
    /// Set once the hub has ended (before the NULL line); `send` then answers -3.
    exited: Arc<AtomicBool>,
    out: Out,
}

static HUB: Mutex<Option<Running>> = Mutex::new(None);

/// Test hook: the next hub run panics instead of starting.
#[cfg(test)]
static FORCE_PANIC: AtomicBool = AtomicBool::new(false);

/// Tests: the next C entry point that checks it panics in its own body (one-shot).
#[cfg(test)]
static PANIC_IN_CALL: AtomicBool = AtomicBool::new(false);

/// A panic must not cross the C boundary (that aborts the process): it becomes `fallback`.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

fn panic_if_forced() {
    #[cfg(test)]
    if PANIC_IN_CALL.swap(false, Ordering::SeqCst) {
        panic!("forced panic in the call");
    }
}

fn text(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(p) }.to_str().ok().map(str::to_owned)
}

#[no_mangle]
pub extern "C" fn rapp_hub_start(
    home: *const c_char,
    log_dir: *const c_char,
    name: *const c_char,
    on_line: OnLine,
) -> i32 {
    guard(-4, || start_hub(home, log_dir, name, Out::Call(on_line)))
}

/// Like `rapp_hub_start`, but each line is posted to the Dart port `port` as a string, and the end as
/// null (`include/rapp_hub.h`). While a hub runs whose port is closed (the isolate that started it is
/// gone), this stops that hub and starts a new one.
#[no_mangle]
pub extern "C" fn rapp_hub_start_port(
    home: *const c_char,
    log_dir: *const c_char,
    name: *const c_char,
    post: Option<PostCObject>,
    port: i64,
) -> i32 {
    guard(-4, || match post {
        Some(post) => start_hub(home, log_dir, name, Out::Port(post, port)),
        None => -2,
    })
}

fn start_hub(home: *const c_char, log_dir: *const c_char, name: *const c_char, out: Out) -> i32 {
    panic_if_forced();
    let stale = {
        let mut slot = HUB.lock().unwrap_or_else(|e| e.into_inner());
        match slot.as_ref() {
            None => None,
            Some(r) if r.out.gone() => slot.take(),
            Some(_) => return -1,
        }
    };
    if let Some(r) = stale {
        end(r);
    }
    let mut slot = HUB.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return -1;
    }
    let (Some(home), Some(log_dir), Some(name)) = (text(home), text(log_dir), text(name)) else { return -2 };
    let log = Log::file(&PathBuf::from(&log_dir), "hub.log");
    // `home` is the data root's `local/`; the marks live one level above the data root.
    let Some(marker_dir) = PathBuf::from(&home).parent().and_then(|root| root.parent()).map(PathBuf::from) else { return -2 };
    // An interrupted wipe is finished before the hub starts: it must not come up as the old device.
    if let Some(left) = rapp_applock::wipe::resume_if_marked(&marker_dir).filter(|l| !l.is_empty()) {
        log.msg(Lvl::Error, format_args!("previous wipe unfinished: {}", left.join("; ")));
        log.flush();
        return -5;
    }
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread().enable_all().thread_name("rapp-hub").build() else {
        return -3;
    };
    let (input, mut commands) = mpsc::unbounded_channel::<String>();
    let (mut to_hub, hub_in) = tokio::io::duplex(1 << 16);
    let (hub_out, from_hub) = tokio::io::duplex(1 << 16);
    // Commands → the hub's input; the input ends (EOF) once every sender is gone.
    rt.spawn(async move {
        while let Some(line) = commands.recv().await {
            if to_hub.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    // The hub's output → on_line, one line at a time; ends when the hub drops its output.
    let forwarder = rt.spawn(async move {
        let mut lines = BufReader::new(from_hub).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            out.line(line);
        }
    });
    let opts = rapp_hub::Opts {
        home: PathBuf::from(home),
        bin_dir: None,
        log: log.clone(),
        presence_every: Some(Duration::from_secs(30)),
        upgrade: rapp_hub::UpgradeTimes::default(),
        name: Some(name),
        owns_access: true,
        embed_only: true,
        dual_stack: true,
        log_dir: Some(PathBuf::from(&log_dir)),
        // No service in the app: the hub listens on the share numbers itself, for the app only.
        map_ports: Some((rapp_ports::FIRST, rapp_ports::COUNT)),
        // Android: in the background the hub holds no connection at all (Android spec §2.3). iOS keeps
        // its connections and lets the system suspend it.
        quiet_paused: cfg!(target_os = "android"),
        await_folded: true,
        marker_dir,
    };
    let exited = Arc::new(AtomicBool::new(false));
    let done = exited.clone();
    let hub = rt.spawn(async move {
        // Error first into hub.log, then all output lines, then the one NULL.
        // `run` is its own task so a panic in it is caught here and ends the hub like any other exit.
        let run = tokio::spawn(async move {
            #[cfg(test)]
            if FORCE_PANIC.swap(false, Ordering::SeqCst) {
                panic!("forced hub panic");
            }
            rapp_hub::run(opts, hub_in, hub_out).await
        });
        match run.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => log.msg(Lvl::Error, format_args!("{e:#}")),
            Err(e) => log.msg(Lvl::Error, format_args!("hub task failed: {e}")),
        }
        log.flush();
        done.store(true, Ordering::SeqCst);
        let _ = forwarder.await;
        out.end();
    });
    *slot = Some(Running { rt, input, hub, exited, out });
    0
}

/// Frees a line `on_line` handed over. Null is ignored.
///
/// # Safety
/// `line` must be null or a pointer `on_line` received, not yet freed. Anything else is a double or foreign free.
#[no_mangle]
pub unsafe extern "C" fn rapp_hub_free_line(line: *mut c_char) {
    guard((), || {
        if !line.is_null() {
            drop(unsafe { std::ffi::CString::from_raw(line) });
        }
    })
}

#[no_mangle]
pub extern "C" fn rapp_hub_send(line: *const c_char) -> i32 {
    guard(-4, || send_line(line))
}

fn send_line(line: *const c_char) -> i32 {
    panic_if_forced();
    let slot = HUB.lock().unwrap_or_else(|e| e.into_inner());
    let Some(running) = slot.as_ref() else { return -1 };
    if running.exited.load(Ordering::SeqCst) {
        return -3;
    }
    let Some(mut line) = text(line) else { return -2 };
    if !line.ends_with('\n') {
        line.push('\n');
    }
    if running.input.send(line).is_err() {
        return -3;
    }
    0
}

#[no_mangle]
pub extern "C" fn rapp_hub_stop() {
    guard((), stop)
}

fn stop() {
    let running = HUB.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(r) = running {
        end(r);
    }
}

fn end(running: Running) {
    let Running { rt, input, hub, .. } = running;
    drop(input);
    // The hub task ends after the forwarder has delivered everything, so nothing is pending afterwards.
    let _ = rt.block_on(async { tokio::time::timeout(Duration::from_secs(2), hub).await });
    rt.shutdown_timeout(Duration::from_secs(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::time::Instant;

    /// Serialises the tests: the hub is a process-wide singleton.
    static TEST_LOCK: Mutex<()> = Mutex::new(());
    /// Lines as the callback got them; None is the exit signal.
    static LINES: Mutex<Vec<Option<String>>> = Mutex::new(Vec::new());

    extern "C" fn collect(line: *const c_char) {
        if line.is_null() {
            LINES.lock().unwrap().push(None);
            return;
        }
        let s = unsafe { CStr::from_ptr(line) }.to_string_lossy().into_owned();
        unsafe { rapp_hub_free_line(line as *mut c_char) };
        LINES.lock().unwrap().push(Some(s));
    }

    fn count() -> usize {
        LINES.lock().unwrap().len()
    }

    fn start_named(home: &std::path::Path, log_dir: &std::path::Path, name: &str) -> i32 {
        LINES.lock().unwrap().clear();
        let h = CString::new(home.to_str().unwrap()).unwrap();
        let l = CString::new(log_dir.to_str().unwrap()).unwrap();
        let n = CString::new(name).unwrap();
        rapp_hub_start(h.as_ptr(), l.as_ptr(), n.as_ptr(), collect)
    }

    fn start(home: &std::path::Path) -> i32 {
        start_named(home, &home.join("logs"), "test")
    }

    fn send(line: &str) -> i32 {
        rapp_hub_send(CString::new(line).unwrap().as_ptr())
    }

    /// True once a line matching `f` is among those collected within `limit`.
    fn wait_for(f: impl Fn(&str) -> bool, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if LINES.lock().unwrap().iter().flatten().any(|l| f(l)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn hosts_round_trip_then_restart() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let hosts = |l: &str| l.contains(r#""event":"hosts""#);
        assert_eq!(start(home.path()), 0);
        assert_eq!(start(home.path()), -1, "already running");
        assert_eq!(send(r#"{"cmd":"hosts"}"#), 0);
        assert!(wait_for(hosts, Duration::from_secs(5)), "first hosts answer");
        rapp_hub_stop();
        assert_eq!(send(r#"{"cmd":"hosts"}"#), -1, "stopped");
        assert_eq!(start(home.path()), 0, "starts again after a stop");
        assert_eq!(send("{\"cmd\":\"hosts\"}\n"), 0);
        assert!(wait_for(hosts, Duration::from_secs(5)), "hosts answer after restart");
        rapp_hub_stop();
    }

    #[test]
    fn an_unfinished_wipe_is_finished_before_start_and_a_leftover_stops_it() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("root");
        std::fs::create_dir_all(root.join("local")).unwrap();
        std::fs::create_dir_all(root.join("shared")).unwrap();
        // Marks sit one level above the data root.
        let marks = rapp_applock::wipe::Places {
            data_root: root.clone(),
            marker_dir: t.path().to_path_buf(),
            log_dir: t.path().join("logs"),
            legacy_dir: t.path().join("legacy"),
        };
        std::fs::write(t.path().join("wiping.json"), serde_json::to_vec(&marks).unwrap()).unwrap();
        let home = root.join("local");
        // The hub starts after the wipe is done; the old data is gone, the mark too.
        assert_eq!(start_named(&home, &t.path().join("logs"), "test"), 0);
        rapp_hub_stop();
        assert!(!root.join("shared").exists());
        assert!(!t.path().join("wiping.json").exists());
        // A marker that cannot be followed: no start.
        std::fs::write(t.path().join("wiping.json"), "{half").unwrap();
        assert_eq!(start_named(&home, &t.path().join("logs"), "test"), -5);
        assert!(HUB.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    }

    #[test]
    fn the_hub_holds_its_lock_file_from_start_to_stop() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        assert_eq!(start(home.path()), 0);
        assert_eq!(send(r#"{"cmd":"hosts"}"#), 0);
        assert!(wait_for(|l| l.contains(r#""event":"hosts""#), Duration::from_secs(5)));
        assert!(rapp_applock::hublock::held(home.path()), "held while it runs");
        rapp_hub_stop();
        let end = Instant::now() + Duration::from_secs(5);
        while rapp_applock::hublock::held(home.path()) {
            assert!(Instant::now() < end, "let go after the stop");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn start_that_panics_answers_minus_4() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        PANIC_IN_CALL.store(true, Ordering::SeqCst);
        assert_eq!(start(home.path()), -4);
        assert!(HUB.lock().unwrap_or_else(|e| e.into_inner()).is_none(), "nothing started");
        assert_eq!(start(home.path()), 0, "the flag is one-shot: the next start works");
        rapp_hub_stop();
    }

    #[test]
    fn send_that_panics_answers_minus_4() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        PANIC_IN_CALL.store(true, Ordering::SeqCst);
        // No hub is running: the panic comes before the HUB lock, so it is -4, not -1.
        assert_eq!(send(r#"{"cmd":"hosts"}"#), -4);
        assert_eq!(send(r#"{"cmd":"hosts"}"#), -1, "then the usual answer");
    }

    #[test]
    fn send_before_start_is_minus_one() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(send(r#"{"cmd":"hosts"}"#), -1);
    }

    #[test]
    fn exit_signals_null_and_send_is_minus_three() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-a-dir");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(start_named(&file, &dir.path().join("logs"), "test"), 0);
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end && !matches!(LINES.lock().unwrap().last(), Some(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(LINES.lock().unwrap().last(), Some(&None), "NULL after the hub exited");
        assert_eq!(send(r#"{"cmd":"hosts"}"#), -3);
        let log = std::fs::read_to_string(dir.path().join("logs").join("hub.log")).unwrap_or_default();
        assert!(log.contains("device key"), "error is in hub.log: {log}");
        rapp_hub_stop();
    }

    #[test]
    fn stop_waits_for_forwarder() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        assert_eq!(start(home.path()), 0);
        assert_eq!(send(r#"{"cmd":"hosts"}"#), 0);
        rapp_hub_stop();
        {
            let lines = LINES.lock().unwrap();
            assert!(
                lines.iter().flatten().any(|l| l.contains(r#""event":"hosts""#)),
                "the hosts answer was delivered before stop returned"
            );
            assert_eq!(lines.last(), Some(&None), "stop returns after the NULL");
        }
        let before = count();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(count(), before, "nothing arrives after stop returned");
    }

    #[test]
    fn name_reaches_access() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        assert_eq!(start_named(home.path(), &home.path().join("logs"), "iPad"), 0);
        assert_eq!(send(r#"{"cmd":"access"}"#), 0);
        assert!(
            wait_for(|l| l.contains(r#""event":"access""#) && l.contains(r#""name":"iPad""#), Duration::from_secs(5)),
            "access event carries the name"
        );
        rapp_hub_stop();
    }

    #[test]
    fn hub_panic_signals_null_and_send_is_minus_three() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        FORCE_PANIC.store(true, Ordering::SeqCst);
        assert_eq!(start(home.path()), 0);
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end && !matches!(LINES.lock().unwrap().last(), Some(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(LINES.lock().unwrap().last(), Some(&None), "NULL after the hub panicked");
        assert_eq!(send(r#"{"cmd":"hosts"}"#), -3);
        let log = std::fs::read_to_string(home.path().join("logs").join("hub.log")).unwrap_or_default();
        assert!(log.contains("panic"), "panic is in hub.log: {log}");
        rapp_hub_stop();
    }

    /// Ports the fake `Dart_PostCObject` delivers to; any other is a closed port (its isolate died).
    static OPEN_PORTS: Mutex<Vec<i64>> = Mutex::new(Vec::new());
    /// What reached each port: a line, or None for the end.
    static POSTED: Mutex<Vec<(i64, Option<String>)>> = Mutex::new(Vec::new());

    /// Like `Dart_PostCObject`: false for a closed port, and the message is not looked at.
    unsafe extern "C" fn fake_post(port: i64, msg: *mut DartCObject) -> bool {
        if !OPEN_PORTS.lock().unwrap().contains(&port) {
            return false;
        }
        let m = unsafe { &*msg };
        match m.kind {
            CObjectKind::NULL => POSTED.lock().unwrap().push((port, None)),
            CObjectKind::STRING => {
                let s = unsafe { CStr::from_ptr(m.value.as_string) }.to_string_lossy().into_owned();
                POSTED.lock().unwrap().push((port, Some(s)));
            }
            _ => {}
        }
        true
    }

    fn start_port(home: &std::path::Path, port: i64) -> i32 {
        let h = CString::new(home.to_str().unwrap()).unwrap();
        let l = CString::new(home.join("logs").to_str().unwrap()).unwrap();
        let n = CString::new("test").unwrap();
        rapp_hub_start_port(h.as_ptr(), l.as_ptr(), n.as_ptr(), Some(fake_post), port)
    }

    fn posted_to(port: i64, f: impl Fn(&str) -> bool, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if POSTED.lock().unwrap().iter().any(|(p, l)| *p == port && l.as_deref().is_some_and(&f)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// Android (the isolate that started the hub can die while the process, and the hub, live on): lines
    /// go to a Dart port, never into the isolate's code. A closed port drops them; the next isolate's start
    /// takes the hub over.
    #[test]
    fn lines_to_a_closed_port_are_dropped_and_the_next_start_takes_over() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let hosts = |l: &str| l.contains(r#""event":"hosts""#);
        POSTED.lock().unwrap().clear();
        *OPEN_PORTS.lock().unwrap() = vec![1];
        assert_eq!(start_port(home.path(), 1), 0);
        assert_eq!(start_port(home.path(), 2), -1, "the first isolate is alive: already running");
        assert_eq!(send(r#"{"cmd":"hosts"}"#), 0);
        assert!(posted_to(1, hosts, Duration::from_secs(5)), "hosts answer on port 1");

        // The isolate dies: its port closes, the hub lives on and keeps writing.
        OPEN_PORTS.lock().unwrap().clear();
        let before = POSTED.lock().unwrap().len();
        assert_eq!(send(r#"{"cmd":"hosts"}"#), 0);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(POSTED.lock().unwrap().len(), before, "nothing delivered to a closed port");

        // The next isolate starts: the old hub is stopped and a new one answers on its port.
        *OPEN_PORTS.lock().unwrap() = vec![2];
        assert_eq!(start_port(home.path(), 2), 0, "takes over the hub whose port is closed");
        assert_eq!(send(r#"{"cmd":"hosts"}"#), 0);
        assert!(posted_to(2, hosts, Duration::from_secs(5)), "hosts answer on port 2");
        rapp_hub_stop();
        assert_eq!(POSTED.lock().unwrap().last(), Some(&(2, None)), "the end goes to port 2");
    }

    /// The callback start (iOS) is not taken over: a second start is -1 as before.
    #[test]
    fn callback_hub_is_never_taken_over() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        *OPEN_PORTS.lock().unwrap() = vec![];
        assert_eq!(start(home.path()), 0);
        assert_eq!(start_port(home.path(), 3), -1);
        rapp_hub_stop();
    }
}
