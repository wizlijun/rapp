//! rApp for Android in one `.so` (spec 2026-11-27-rapp-android-tablet-design §6.2): the hub of
//! `rapp-hub-ffi` and the session loop of `rapp_client_core::session`, behind C functions.
//!
//! A session runs `session::serve` on a thread of its own. Its input is a channel (the start line,
//! then each `rapp_session_send`); its output goes to a gated writer that hands each packet of the
//! pipe format to the sink in memory from `libc::malloc`, and after a frame waits for
//! `rapp_session_ack` before handing over the next packet: one frame in flight, like a full pipe.
//!
//! Two things a caller must know:
//! - The sink may be called before `rapp_session_open` returns (an early event, or kind 2 of a
//!   session that failed at once): the caller cannot route callbacks by the id it gets back.
//! - `rapp_session_close` waits at most 2 s for the session's thread; kind 2 may come after it returns.
//!
//! Tracing (`session::trace_to`) is never turned on here (P1). It is a process-wide first-call-wins
//! `OnceLock`: whoever turns it on later must call it first.
//!
//! Windows builds of the workspace compile this crate empty, with no dependencies.
#![cfg(not(windows))]

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr};
use std::io::{self, BufRead, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{self, NonNull};
#[cfg(test)]
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use rapp_client_core::session;

pub use rapp_hub_ffi::{rapp_hub_free_line, rapp_hub_send, rapp_hub_start, rapp_hub_start_port, rapp_hub_stop};

/// Called on a library thread. kind 0 is an event, 1 a frame: `ptr`/`len` is one whole packet of the
/// pipe format (first byte 0 or 1, then the event's JSON or the 24-byte frame header and BGRA), from
/// `libc::malloc`, returned with `rapp_session_free`. kind 2 is the session's end: null, 0, exactly
/// once per session and its last callback.
pub type Sink = extern "C" fn(id: u64, kind: u8, ptr: *mut u8, len: usize);

/// Tests: the next `rapp_session_open` starts a session thread that panics before `serve` (one-shot).
#[cfg(test)]
static PANIC_IN_SESSION: AtomicBool = AtomicBool::new(false);
/// Tests: the next `rapp_session_send` panics in its own body (one-shot).
#[cfg(test)]
static PANIC_IN_CALL: AtomicBool = AtomicBool::new(false);

/// Locks, ignoring a poison: a panic elsewhere must not stop the session table or a gate.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GateState {
    Open,
    Shut,
    Dead,
}

/// Open: the next packet goes to the sink. Shut: a frame is in flight; the next waits for `open`.
/// Dead (`close`): every write fails, a waiting one too. Dead is final.
struct Gate {
    state: Mutex<GateState>,
    wake: Condvar,
    /// Held while a packet is handed to the sink, so `end` can wait for one in progress.
    handing: Mutex<()>,
    /// Tests: writers waiting on a shut gate. Changed and read under `state`.
    #[cfg(test)]
    waiting: AtomicUsize,
}

impl Gate {
    fn new() -> Self {
        Gate {
            state: Mutex::new(GateState::Open),
            wake: Condvar::new(),
            handing: Mutex::new(()),
            #[cfg(test)]
            waiting: AtomicUsize::new(0),
        }
    }

    /// Tests: true once a writer waits on the shut gate, within `limit`. No sleeping: it waits on `wake`.
    #[cfg(test)]
    fn wait_until_blocked(&self, limit: Duration) -> bool {
        let s = lock(&self.state);
        let (_s, r) = self
            .wake
            .wait_timeout_while(s, limit, |_| self.waiting.load(Ordering::SeqCst) == 0)
            .unwrap_or_else(|e| e.into_inner());
        !r.timed_out()
    }

    /// The ack: the frame in flight is done with.
    fn open(&self) {
        let mut s = lock(&self.state);
        if *s == GateState::Shut {
            *s = GateState::Open;
            self.wake.notify_all();
        }
    }

    fn close(&self) {
        *lock(&self.state) = GateState::Dead;
        self.wake.notify_all();
    }

    /// Dead, and no packet is being handed over any more: the writer calls the sink no more after this.
    fn end(&self) {
        self.close();
        drop(lock(&self.handing));
    }

    fn is_dead(&self) -> bool {
        *lock(&self.state) == GateState::Dead
    }

    /// Waits until open, then runs `hand` (the sink call) for one packet; a frame shuts the gate
    /// behind it. Shutting comes before `hand`, so an ack can never come before the shut.
    fn pass(&self, frame: bool, hand: impl FnOnce()) -> io::Result<()> {
        let _handing = lock(&self.handing);
        {
            let mut s = lock(&self.state);
            if *s == GateState::Shut {
                // Under `state`, so `wait_until_blocked` cannot miss it; the writer this wakes waits on.
                #[cfg(test)]
                {
                    self.waiting.fetch_add(1, Ordering::SeqCst);
                    self.wake.notify_all();
                }
                while *s == GateState::Shut {
                    s = self.wake.wait(s).unwrap_or_else(|e| e.into_inner());
                }
                #[cfg(test)]
                self.waiting.fetch_sub(1, Ordering::SeqCst);
            }
            if *s == GateState::Dead {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if frame {
                *s = GateState::Shut;
            }
        }
        hand();
        Ok(())
    }
}

/// A packet body being filled, in memory from `libc::malloc` (the sink takes it as it is).
struct Body {
    ptr: NonNull<u8>,
    len: usize,
    filled: usize,
}

// The buffer is owned by this value alone until it is handed to the sink.
unsafe impl Send for Body {}

impl Body {
    fn new(len: usize) -> io::Result<Self> {
        let ptr = unsafe { libc::malloc(len) }.cast::<u8>();
        let ptr = NonNull::new(ptr).ok_or(io::ErrorKind::OutOfMemory)?;
        Ok(Body { ptr, len, filled: 0 })
    }

    fn fill(&mut self, bytes: &[u8]) -> usize {
        let n = bytes.len().min(self.len - self.filled);
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), self.ptr.as_ptr().add(self.filled), n) };
        self.filled += n;
        n
    }

    fn first(&self) -> u8 {
        unsafe { *self.ptr.as_ptr() }
    }

    /// Gives the memory away: from now on it is the sink's to free.
    fn into_raw(self) -> *mut u8 {
        let p = self.ptr.as_ptr();
        std::mem::forget(self);
        p
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        unsafe { libc::free(self.ptr.as_ptr().cast()) };
    }
}

/// `Output`'s writer: cuts the byte stream into packets ("4-byte little-endian length + packet"),
/// whatever the size of each `write`, and hands each whole packet to the sink through the gate.
struct GateWriter {
    id: u64,
    sink: Sink,
    gate: Arc<Gate>,
    head: [u8; 4],
    have: usize,
    body: Option<Body>,
}

impl GateWriter {
    fn new(id: u64, sink: Sink, gate: Arc<Gate>) -> Self {
        GateWriter { id, sink, gate, head: [0; 4], have: 0, body: None }
    }
}

impl Write for GateWriter {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        if self.gate.is_dead() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let total = bytes.len();
        while !bytes.is_empty() {
            let Some(body) = &mut self.body else {
                let n = (4 - self.have).min(bytes.len());
                self.head[self.have..self.have + n].copy_from_slice(&bytes[..n]);
                self.have += n;
                bytes = &bytes[n..];
                if self.have == 4 {
                    self.have = 0;
                    let len = u32::from_le_bytes(self.head) as usize;
                    if len == 0 {
                        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty packet"));
                    }
                    self.body = Some(Body::new(len)?);
                }
                continue;
            };
            bytes = &bytes[body.fill(bytes)..];
            if body.filled == body.len {
                let body = self.body.take().expect("a body is being filled");
                let (id, sink, kind, len) = (self.id, self.sink, body.first(), body.len);
                // Not passed (closed): the closure, and the body with it, is dropped and freed.
                self.gate.pass(kind == 1, move || sink(id, kind, body.into_raw(), len))?;
            }
        }
        Ok(total)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The session's input: lines from a channel. Ends (EOF) once the sender is gone or the gate dead,
/// so nothing sent before a close reaches A after it.
struct Lines {
    rx: mpsc::Receiver<Vec<u8>>,
    gate: Arc<Gate>,
    buf: Vec<u8>,
    at: usize,
}

impl Read for Lines {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = {
            let b = self.fill_buf()?;
            let n = b.len().min(out.len());
            out[..n].copy_from_slice(&b[..n]);
            n
        };
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Lines {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        while self.at >= self.buf.len() {
            if self.gate.is_dead() {
                return Ok(&[]);
            }
            match self.rx.recv() {
                Ok(b) => {
                    self.buf = b;
                    self.at = 0;
                }
                Err(_) => return Ok(&[]),
            }
        }
        Ok(&self.buf[self.at..])
    }

    fn consume(&mut self, n: usize) {
        self.at = (self.at + n).min(self.buf.len());
    }
}

struct Session {
    input: mpsc::Sender<Vec<u8>>,
    gate: Arc<Gate>,
    thread: JoinHandle<()>,
    /// Disconnected once the thread has sent kind 2.
    done: mpsc::Receiver<()>,
}

static SESSIONS: LazyLock<Mutex<HashMap<u64, Session>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Runs `f`; a panic becomes `fallback` instead of crossing into C.
///
/// `AssertUnwindSafe` holds here: once the panic is caught, the only things `f` borrowed that are
/// used again are `SESSIONS` and a session's `Gate`. Both go through `lock()`, which ignores
/// poison, and their contents are whole at every point that can panic (each change is one insert,
/// one remove or one field write).
fn guard<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

fn line(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut s = unsafe { CStr::from_ptr(p) }.to_str().ok()?.to_owned();
    if !s.ends_with('\n') {
        s.push('\n');
    }
    Some(s)
}

/// Opens a session. `start` is the start JSON (the first line `serve` reads). Returns the session
/// number, 0 on failure (then the sink is never called).
///
/// The sink may be called before this returns, kind 2 included: route callbacks by what they carry,
/// not by waiting for the id.
#[no_mangle]
pub extern "C" fn rapp_session_open(start: *const c_char, sink: Sink) -> u64 {
    guard(0, || {
        let Some(start) = line(start) else { return 0 };
        #[cfg(test)]
        let boom = PANIC_IN_SESSION.swap(false, Ordering::SeqCst);
        #[cfg(not(test))]
        let boom = false;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let gate = Arc::new(Gate::new());
        let (input, rx) = mpsc::channel();
        if input.send(start.into_bytes()).is_err() {
            return 0;
        }
        let lines = Lines { rx, gate: gate.clone(), buf: Vec::new(), at: 0 };
        let writer = GateWriter::new(id, sink, gate.clone());
        let ending = gate.clone();
        let (done_tx, done) = mpsc::channel::<()>();
        // The table is held across the spawn: the thread's own removal waits for this insert.
        let mut table = lock(&SESSIONS);
        let spawned = std::thread::Builder::new().name(format!("rapp-session-{id}")).spawn(move || {
            // After a panic the session is over (kind 2 follows); nobody reads its half-done state.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                if boom {
                    panic!("forced panic before serve");
                }
                session::serve(lines, writer)
            }));
            // `serve` has joined its writer; after a panic it may not have, and the writer must not
            // call the sink after kind 2. So: end the gate, leave the table, then kind 2.
            ending.end();
            // After a panic the session is over (kind 2 follows); nobody reads its half-done state.
            let _ = catch_unwind(AssertUnwindSafe(|| lock(&SESSIONS).remove(&id)));
            sink(id, 2, ptr::null_mut(), 0);
            drop(done_tx);
        });
        let Ok(thread) = spawned else { return 0 };
        table.insert(id, Session { input, gate, thread, done });
        id
    })
}

/// Sends one command (a line of JSON; the newline is optional). 0 sent, -1 no such session (or it is
/// ending), -2 `line` is null or not UTF-8, -3 internal error (a panic).
#[no_mangle]
pub extern "C" fn rapp_session_send(id: u64, line_ptr: *const c_char) -> i32 {
    guard(-3, || {
        #[cfg(test)]
        if PANIC_IN_CALL.swap(false, Ordering::SeqCst) {
            panic!("forced panic in the call");
        }
        let table = lock(&SESSIONS);
        let Some(s) = table.get(&id) else { return -1 };
        let Some(text) = line(line_ptr) else { return -2 };
        if s.input.send(text.into_bytes()).is_err() {
            return -1;
        }
        0
    })
}

/// The frame handed over last is done with (made into a picture or dropped): the next packet may go.
/// After a close, or for no such session, it does nothing.
#[no_mangle]
pub extern "C" fn rapp_session_ack(id: u64) {
    guard((), || {
        if let Some(s) = lock(&SESSIONS).get(&id) {
            s.gate.open();
        }
    })
}

/// Ends the session: no more output, no more input (the input's EOF ends `serve`); a writer stuck on
/// an unacked frame is released. Waits at most 2 s for the session's thread, so its kind 2 may come
/// after this returns; it still comes exactly once. A second close, or one after the end, does nothing.
#[no_mangle]
pub extern "C" fn rapp_session_close(id: u64) {
    guard((), || {
        let Some(s) = lock(&SESSIONS).remove(&id) else { return };
        let Session { input, gate, thread, done } = s;
        gate.close();
        drop(input);
        if let Err(mpsc::RecvTimeoutError::Disconnected) = done.recv_timeout(Duration::from_secs(2)) {
            let _ = thread.join();
        }
    })
}

/// Returns memory the sink got. Null is ignored.
///
/// # Safety
/// `ptr` must be null or a pointer the sink got, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn rapp_session_free(ptr: *mut c_void) {
    guard((), || unsafe { libc::free(ptr) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// Serialises the tests that open sessions or send: PANIC_IN_SESSION and PANIC_IN_CALL are process-wide.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn serial() -> MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Everything the test sink got, as (id, kind, the whole packet).
    static GOT: Mutex<Vec<(u64, u8, Vec<u8>)>> = Mutex::new(Vec::new());

    extern "C" fn record(id: u64, kind: u8, ptr: *mut u8, len: usize) {
        let bytes = if ptr.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec() };
        unsafe { rapp_session_free(ptr.cast()) };
        GOT.lock().unwrap().push((id, kind, bytes));
    }

    fn got(id: u64) -> Vec<(u8, Vec<u8>)> {
        GOT.lock().unwrap().iter().filter(|g| g.0 == id).map(|g| (g.1, g.2.clone())).collect()
    }

    /// Waits up to `limit` for `id` to have `n` callbacks.
    fn wait_count(id: u64, n: usize, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if got(id).len() >= n {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// One packet as `Output` writes it: 4-byte little-endian length, kind, body.
    fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
        let mut p = ((body.len() + 1) as u32).to_le_bytes().to_vec();
        p.push(kind);
        p.extend(body);
        p
    }

    #[test]
    fn gate_holds_the_next_packet_until_ack() {
        const ID: u64 = 1_000_001;
        let gate = Arc::new(Gate::new());
        let mut w = GateWriter::new(ID, record, gate.clone());
        let a = br#"{"event":"a"}"#;
        let f = [7u8; 24 + 4];
        let b = br#"{"event":"b"}"#;
        let all = [packet(0, a), packet(1, &f), packet(0, b)].concat();
        // Odd write sizes: the writer frames packets itself.
        let t = std::thread::spawn(move || -> std::io::Result<()> {
            for chunk in all.chunks(5) {
                w.write_all(chunk)?;
            }
            Ok(())
        });
        assert!(gate.wait_until_blocked(Duration::from_secs(5)), "b waits on the shut gate");
        assert_eq!(got(ID), vec![(0, [&[0u8][..], a].concat()), (1, [&[1u8][..], &f].concat())]);
        gate.open();
        assert!(wait_count(ID, 3, Duration::from_secs(5)), "b after the ack");
        assert_eq!(got(ID)[2], (0, [&[0u8][..], b].concat()));
        t.join().unwrap().unwrap();
    }

    #[test]
    fn close_releases_a_writer_stuck_on_the_gate() {
        const ID: u64 = 1_000_002;
        let gate = Arc::new(Gate::new());
        let mut w = GateWriter::new(ID, record, gate.clone());
        let (done, result) = mpsc::channel();
        std::thread::spawn(move || {
            let r = w.write_all(&packet(1, &[9u8; 28])).and_then(|()| w.write_all(&packet(0, b"{}")));
            done.send(r).unwrap();
        });
        assert!(gate.wait_until_blocked(Duration::from_secs(5)), "the event waits on the gate");
        assert_eq!(got(ID).len(), 1, "the frame went");
        assert!(result.try_recv().is_err(), "the writer is still stuck");
        gate.close();
        let r = result.recv_timeout(Duration::from_secs(5)).expect("released");
        assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::BrokenPipe);
        assert_eq!(got(ID).len(), 1, "nothing after the frame");
    }

    // Copied from `rapp_client_core::session`'s tests (private there).
    fn tiny_frame(z: &mut flate2::Compress, full: bool, value: u8) -> Vec<u8> {
        let body = [1, 0, 0, 0, 0, value];
        let mut data = Vec::with_capacity(64);
        z.compress_vec(&body, &mut data, flate2::FlushCompress::Sync).unwrap();
        let mut b = vec![0];
        for f in [0f32, 0., 8., 8.] {
            b.extend(f.to_le_bytes());
        }
        b.extend(8u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        if full {
            b.push(0x07);
        } else {
            b.push(0x06);
            b.extend([0u8; 8]);
        }
        b.extend(data);
        p::packet(4, b)
    }
    fn ready() -> Vec<u8> {
        let mut b = Vec::new();
        p::string(&mut b, "app");
        b.extend(8u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        p::packet(2, b)
    }
    use rapp_client_core::protocol as p;

    /// A fake A on loopback that accepted the session and read its hello.
    fn fake_a() -> (u16, mpsc::Receiver<TcpStream>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut a, _) = listener.accept().unwrap();
            a.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut h = [0; 5];
            a.read_exact(&mut h).unwrap();
            assert_eq!(h[0], 1, "hello");
            let mut hello = vec![0; u32::from_le_bytes(h[1..].try_into().unwrap()) as usize];
            a.read_exact(&mut hello).unwrap();
            tx.send(a).unwrap();
        });
        (port, rx)
    }

    fn open(port: u16) -> u64 {
        let start = format!(r#"{{"cmd":"start","sid":"s1","port":{port},"token":"t","mode":"color16","fps":30,"density":1.0}}"#);
        rapp_session_open(CString::new(start).unwrap().as_ptr(), record)
    }

    /// The callbacks without the timed ones (traffic every second, probe results).
    fn story(id: u64) -> Vec<(u8, Vec<u8>)> {
        let timed = |b: &[u8]| {
            let s = String::from_utf8_lossy(b);
            [r#""event":"traffic""#, r#""event":"rtt""#, r#""event":"stalled""#].iter().any(|t| s.contains(t))
        };
        got(id).into_iter().filter(|(k, b)| !(*k == 0 && timed(b))).collect()
    }

    fn has(b: &[u8], needle: &str) -> bool {
        String::from_utf8_lossy(b).contains(needle)
    }

    /// Waits up to `limit` for `id`'s kind 2.
    fn wait_end(id: u64, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if got(id).iter().any(|g| g.0 == 2) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn session_over_loopback_ends_with_kind_2_exactly_once() {
        let _g = serial();
        let (port, a) = fake_a();
        let id = open(port);
        assert_ne!(id, 0);
        let mut a = a.recv_timeout(Duration::from_secs(10)).expect("the session connected and said hello");
        let mut z = flate2::Compress::new(flate2::Compression::fast(), true);
        a.write_all(&ready()).unwrap();
        a.write_all(&tiny_frame(&mut z, true, 1)).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = story(id);
        assert_eq!(s.len(), 2, "ready and the frame: {s:?}");
        assert_eq!(s[0].0, 0);
        assert_eq!(s[0].1[0], 0);
        assert!(has(&s[0].1, r#""event":"ready""#));
        assert_eq!(s[1].0, 1);
        assert_eq!(s[1].1.len(), 1 + 24 + 8 * 8 * 4);
        assert_eq!(s[1].1[0], 1);
        assert_eq!(rapp_session_send(id, CString::new(r#"{"cmd":"select_window","window":1}"#).unwrap().as_ptr()), 0);
        rapp_session_ack(id);
        drop(a);
        assert!(wait_end(id, Duration::from_secs(10)), "kind 2 after A left");
        std::thread::sleep(Duration::from_millis(300));
        let s = story(id);
        assert_eq!(s.len(), 4, "{s:?}");
        assert!(s[2].0 == 0 && has(&s[2].1, r#""event":"disconnected""#), "{s:?}");
        assert_eq!(s[3], (2, Vec::new()));
        let all = got(id);
        assert_eq!(all.iter().filter(|g| g.0 == 2).count(), 1);
        assert_eq!(all.last().unwrap().0, 2, "kind 2 is the last callback");
        assert_eq!(rapp_session_send(id, CString::new(r#"{"cmd":"select_window","window":1}"#).unwrap().as_ptr()), -1);
        rapp_session_close(id);
        assert_eq!(got(id).len(), all.len(), "close after the end calls nothing");
    }

    #[test]
    fn close_on_an_unacked_frame_still_ends_with_kind_2_once() {
        let _g = serial();
        let (port, a) = fake_a();
        let id = open(port);
        assert_ne!(id, 0);
        let mut a = a.recv_timeout(Duration::from_secs(10)).expect("connected");
        let mut z = flate2::Compress::new(flate2::Compression::fast(), true);
        a.write_all(&ready()).unwrap();
        a.write_all(&tiny_frame(&mut z, true, 1)).unwrap();
        a.write_all(&p::packet(33, vec![1])).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(story(id).len(), 2, "ready and the frame; the weak event waits on the gate");
        assert_eq!(rapp_session_send(id, c"\xff\n".as_ptr()), -2, "not UTF-8");
        let started = Instant::now();
        rapp_session_close(id);
        assert!(started.elapsed() < Duration::from_millis(2500), "close waits at most 2 s");
        assert!(wait_end(id, Duration::from_secs(10)), "kind 2 after close");
        std::thread::sleep(Duration::from_millis(300));
        let all = got(id);
        assert_eq!(all.iter().filter(|g| g.0 == 2).count(), 1);
        assert_eq!(all.last().unwrap().0, 2);
        assert_eq!(story(id).len(), 3, "nothing between the frame and kind 2: {:?}", story(id));
        drop(a);
    }

    #[test]
    fn a_panicking_session_ends_with_kind_2_once() {
        let _g = serial();
        PANIC_IN_SESSION.store(true, Ordering::SeqCst);
        // Port 1: nothing listens there, but the thread panics before it would connect.
        let id = open(1);
        assert_ne!(id, 0);
        assert!(wait_end(id, Duration::from_secs(5)), "kind 2 after the panic");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(got(id), vec![(2, Vec::new())], "no event before it: serve never ran");
        assert_eq!(rapp_session_send(id, c"{}".as_ptr()), -1, "gone from the table");
    }

    #[test]
    fn send_that_panics_answers_minus_3() {
        let _g = serial();
        PANIC_IN_CALL.store(true, Ordering::SeqCst);
        // No such session either: the panic comes before the table lookup, so it is -3, not -1.
        assert_eq!(rapp_session_send(999_999, c"{}".as_ptr()), -3);
        assert_eq!(rapp_session_send(999_999, c"{}".as_ptr()), -1, "the flag is one-shot");
    }

    #[test]
    fn send_to_no_session_answers_minus_1() {
        let _g = serial();
        assert_eq!(rapp_session_send(999_999, c"{}".as_ptr()), -1);
        // -2 (not UTF-8) needs a live session: it is in close_on_an_unacked_frame_still_ends_with_kind_2_once.
    }

    /// 这条钉住 P1a 终审第 11 条：关输入（丢掉 `Lines` 的发送端）就是 EOF，`serve` 的读线程随之 `shutdown`，
    /// 空闲的会话（A 不说话、没有帧在路上）马上结束：`close` 不到 1 s 就返回（等不到 2 s 的上限），
    /// kind 2 随后就来。`close` 要是留着发送端，会话要等 2 s 的上限过了才结束，这里就会失败。
    #[test]
    fn close_on_an_idle_session_ends_promptly_with_kind_2() {
        let _g = serial();
        let (port, a) = fake_a();
        let id = open(port);
        assert_ne!(id, 0);
        let mut a = a.recv_timeout(Duration::from_secs(10)).expect("connected");
        let mut z = flate2::Compress::new(flate2::Compression::fast(), true);
        a.write_all(&ready()).unwrap();
        a.write_all(&tiny_frame(&mut z, true, 1)).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(story(id).len(), 2, "ready and the frame");
        rapp_session_ack(id);
        // A stays connected and silent: only closing the input can end this session.
        let started = Instant::now();
        rapp_session_close(id);
        assert!(started.elapsed() < Duration::from_secs(1), "closing the input ends the idle session at once");
        assert!(wait_end(id, Duration::from_millis(2500)), "kind 2 within 2.5 s of the close");
        std::thread::sleep(Duration::from_millis(300));
        let all = got(id);
        assert_eq!(all.iter().filter(|g| g.0 == 2).count(), 1);
        assert_eq!(all.last().unwrap().0, 2, "kind 2 is the last callback");
        drop(a);
    }

    /// ack 放出了等在闸门后面的事件，紧接着 close：结束恰好一次，事件在 kind 2 之前到，之后什么都没有。
    /// 和 close_on_an_idle_session_ends_promptly_with_kind_2 不同：那条 ack 时没有东西在等。
    #[test]
    fn close_right_after_an_ack_that_released_a_waiting_event_ends_once() {
        let _g = serial();
        let (port, a) = fake_a();
        let id = open(port);
        assert_ne!(id, 0);
        let mut a = a.recv_timeout(Duration::from_secs(10)).expect("connected");
        let mut z = flate2::Compress::new(flate2::Compression::fast(), true);
        a.write_all(&ready()).unwrap();
        a.write_all(&tiny_frame(&mut z, true, 1)).unwrap();
        a.write_all(&p::packet(33, vec![1])).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(story(id).len(), 2, "ready and the frame; the weak event waits on the gate");
        rapp_session_ack(id);
        let end = Instant::now() + Duration::from_secs(10);
        while story(id).len() < 3 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = story(id);
        assert!(s.len() == 3 && s[2].0 == 0, "the ack let the waiting event through: {s:?}");
        let started = Instant::now();
        rapp_session_close(id);
        assert!(started.elapsed() < Duration::from_secs(1), "nothing waits on the gate any more");
        assert!(wait_end(id, Duration::from_millis(2500)), "kind 2 within 2.5 s of the close");
        std::thread::sleep(Duration::from_millis(300));
        let all = got(id);
        assert_eq!(all.iter().filter(|g| g.0 == 2).count(), 1);
        assert_eq!(all.last().unwrap().0, 2, "kind 2 is the last callback");
        assert_eq!(story(id).len(), 4, "ready, frame, event, kind 2: {:?}", story(id));
        drop(a);
    }
}
