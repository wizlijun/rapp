//! Speech recognition with WeChat IME's offline model (wx offline ASR design, docs/superpowers/specs/
//! 2026-11-28-rapp-wx-offline-asr-design.md). The engine (`fbank`, `kernels`, `model`, `stream`, `xnet`, `pack`)
//! is voicekey's `crates/wtlocal`, copied unchanged but for the dotprod dispatch in `kernels` (official design,
//! docs/superpowers/specs/2026-12-01-rapp-wx-official-design.md §3) and the final's audio in `stream` (short-utterance
//! design, docs/superpowers/specs/2026-12-02-rapp-wx-short-utterance-design.md), which [`edges`] shapes; this file
//! adds [`Session`], which carries voicekey's `LocalEngine` pacing rules over unchanged and can keep its recordings
//! ([`capture`]), and the C interface the app calls.
//!
//! The model directory holds the official speech pack's `.xnet` file and `dict.decoder.utf8.txt`; it lives on
//! the user's machine only, never in the repository or an install package: the app downloads the pack from
//! WeChat's own address ([`wx_pack_info`]) and unpacks it ([`wx_unpack`]).
pub mod capture;
pub mod edges;
// voicekey's files stay as copied (their headers say what changed), so this repository's lints do not apply to them.
#[allow(clippy::all)]
#[rustfmt::skip]
mod fbank;
#[allow(clippy::all)]
#[rustfmt::skip]
mod kernels;
#[allow(clippy::all)]
#[rustfmt::skip]
mod model;
#[cfg(feature = "pack")]
#[allow(clippy::all)]
#[rustfmt::skip]
pub mod pack;
#[allow(clippy::all)]
#[rustfmt::skip]
mod stream;
#[allow(clippy::all)]
#[rustfmt::skip]
mod xnet;

pub use model::Model;
pub use stream::Stream;

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// voicekey `LocalEngine`: the least new audio between two partials (feature frames, 10 ms each); a partial
/// also waits at least three times as long as the last one took, so slow machines compute them less often.
const PARTIAL_EVERY: usize = 30;

/// One recording: the stream plus voicekey `LocalEngine`'s partial pacing and its "only when changed" rule.
pub struct Session {
    s: Stream,
    last: String,
    done: Instant,
    cost: Duration,
    /// Where [`capture`] keeps this recording, when the user asked for it.
    keep: Option<PathBuf>,
}

impl Session {
    pub fn new(m: Arc<Model>) -> Self {
        Session {
            s: Stream::new(m),
            last: String::new(),
            done: Instant::now(),
            cost: Duration::ZERO,
            keep: None,
        }
    }

    /// Keeps the recording at the end when the model in `model_dir` has a capture folder next to it.
    pub fn capture_for(mut self, model_dir: &Path) -> Self {
        self.keep = capture::dir_for(model_dir);
        self
    }

    /// 16 kHz mono samples.
    pub fn push(&mut self, pcm: &[i16]) {
        self.s.push(pcm);
    }

    /// A new partial when one is due by the pacing rules and differs from the last (and is not empty).
    /// voicekey asks after each batch of pushed audio; callers do the same.
    pub fn partial(&mut self) -> Option<String> {
        if self.s.fresh() < PARTIAL_EVERY || self.done.elapsed() < self.cost * 3 {
            return None;
        }
        let t0 = Instant::now();
        let t = self.s.partial();
        (self.done, self.cost) = (Instant::now(), t0.elapsed());
        if t.is_empty() || t == self.last {
            return None;
        }
        self.last = t.clone();
        Some(t)
    }

    pub fn finish(self) -> String {
        let Some(dir) = self.keep else {
            return self.s.finish();
        };
        let audio = self.s.audio().to_vec();
        let text = self.s.finish();
        let _ = capture::save(&dir, &audio, &text);
        text
    }
}

// MARK: - C interface. Every pointer argument may be null (the call then does nothing or returns null).
// A handle is used from one thread at a time; the model may be shared by sessions on any thread.

fn into_c(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).map_or(ptr::null_mut(), CString::into_raw)
}

/// The library's string as a Rust one, freeing it; None for null.
#[cfg(test)]
unsafe fn take(s: *mut c_char) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let t = CStr::from_ptr(s).to_string_lossy().into_owned();
    wx_string_free(s);
    Some(t)
}

/// [`Model::load`], refused on a CPU without the fast kernel (`fast` = [`kernels::fast`]): the scalar fallback
/// would never keep up with speech, and the app uses the system's recogniser there instead.
fn load(dir: &Path, fast: bool) -> anyhow::Result<Model> {
    if !fast {
        anyhow::bail!("this CPU has no dotprod: the offline model would be too slow");
    }
    Model::load(dir)
}

/// Whether this device can run the model: the CPU has dotprod (aarch64; AVX2 on x86_64). Checked at run
/// time; where it is false, no `sdot` ever runs and `wx_load` refuses. The app asks before anything else.
#[no_mangle]
pub extern "C" fn wx_supported() -> bool {
    kernels::fast()
}

/// What `wx_load` hands out: the model and the directory it came from (a recording's capture folder is next to it).
pub struct Loaded {
    model: Arc<Model>,
    dir: PathBuf,
}

/// Loads the model in `dir` (UTF-8 path). Null on failure, with the reason in `*err` (free with
/// `wx_string_free`) when `err` is not null.
///
/// # Safety
/// `dir` is a NUL-terminated string or null; `err` is null or points to writable storage for one pointer.
#[no_mangle]
pub unsafe extern "C" fn wx_load(dir: *const c_char, err: *mut *mut c_char) -> *mut Loaded {
    let fail = |e: String| {
        if !err.is_null() {
            *err = into_c(e);
        }
        ptr::null_mut()
    };
    if dir.is_null() {
        return fail("no model directory".into());
    }
    let dir = CStr::from_ptr(dir).to_string_lossy().into_owned();
    match catch_unwind(|| load(Path::new(&dir), kernels::fast())) {
        Ok(Ok(m)) => Box::into_raw(Box::new(Loaded {
            model: Arc::new(m),
            dir: PathBuf::from(dir),
        })),
        Ok(Err(e)) => fail(format!("{e:#}")),
        Err(_) => fail("model load panicked".into()),
    }
}

/// # Safety
/// `model` is null or came from `wx_load` and was not freed. Sessions keep their own reference.
#[no_mangle]
pub unsafe extern "C" fn wx_model_free(model: *mut Loaded) {
    if !model.is_null() {
        drop(Box::from_raw(model));
    }
}

/// Starts a recording on `model`.
///
/// # Safety
/// `model` is null or a live handle from `wx_load`.
#[no_mangle]
pub unsafe extern "C" fn wx_stream_new(model: *const Loaded) -> *mut Session {
    match model.as_ref() {
        Some(m) => Box::into_raw(Box::new(Session::new(m.model.clone()).capture_for(&m.dir))),
        None => ptr::null_mut(),
    }
}

/// Feeds `n` samples: 16 kHz, mono, 16-bit.
///
/// # Safety
/// `stream` is null or a live handle from `wx_stream_new`; `pcm` points to `n` samples (or `n` is 0).
#[no_mangle]
pub unsafe extern "C" fn wx_push(stream: *mut Session, pcm: *const i16, n: usize) {
    let Some(s) = stream.as_mut() else { return };
    if pcm.is_null() || n == 0 {
        return;
    }
    let pcm = std::slice::from_raw_parts(pcm, n);
    let _ = catch_unwind(AssertUnwindSafe(|| s.push(pcm)));
}

/// The new partial text (UTF-8, free with `wx_string_free`), or null when none is due or it has not changed.
///
/// # Safety
/// `stream` is null or a live handle from `wx_stream_new`.
#[no_mangle]
pub unsafe extern "C" fn wx_partial(stream: *mut Session) -> *mut c_char {
    let Some(s) = stream.as_mut() else {
        return ptr::null_mut();
    };
    match catch_unwind(AssertUnwindSafe(|| s.partial())) {
        Ok(Some(t)) => into_c(t),
        _ => ptr::null_mut(),
    }
}

/// Ends the recording: frees `stream` and returns the final text (UTF-8, free with `wx_string_free`;
/// null only if decoding failed).
///
/// # Safety
/// `stream` is null or a live handle from `wx_stream_new`; it must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn wx_finish(stream: *mut Session) -> *mut c_char {
    if stream.is_null() {
        return ptr::null_mut();
    }
    let s = Box::from_raw(stream);
    match catch_unwind(AssertUnwindSafe(|| s.finish())) {
        Ok(t) => into_c(t),
        Err(_) => ptr::null_mut(),
    }
}

/// Drops a recording without decoding it (a cancel).
///
/// # Safety
/// `stream` is null or a live handle from `wx_stream_new`; it must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn wx_stream_free(stream: *mut Session) {
    if !stream.is_null() {
        drop(Box::from_raw(stream));
    }
}

/// The official speech pack: "{URL}\n{SIZE}\n{MD5}" (size in bytes, MD5 in lower-case hex). Free with
/// `wx_string_free`.
#[cfg(feature = "pack")]
#[no_mangle]
pub extern "C" fn wx_pack_info() -> *mut c_char {
    into_c(format!("{}\n{}\n{}", pack::URL, pack::SIZE, pack::MD5))
}

/// Unpacks the downloaded speech pack at `pack` into the model directory `dir` (both UTF-8 paths). Null on
/// success; otherwise the reason (free with `wx_string_free`), and nothing is left behind: unpack's work
/// directory (`dir` with the extension `tmp`) is removed, and an existing `dir` stays as it was.
///
/// # Safety
/// `pack` and `dir` are NUL-terminated strings or null.
#[cfg(feature = "pack")]
#[no_mangle]
pub unsafe extern "C" fn wx_unpack(pack: *const c_char, dir: *const c_char) -> *mut c_char {
    if pack.is_null() || dir.is_null() {
        return into_c("no pack or model directory".into());
    }
    let pack = PathBuf::from(CStr::from_ptr(pack).to_string_lossy().into_owned());
    let dir = PathBuf::from(CStr::from_ptr(dir).to_string_lossy().into_owned());
    let r = catch_unwind(|| self::pack::unpack(&pack, &dir));
    let why = match r {
        Ok(Ok(())) => return ptr::null_mut(),
        Ok(Err(e)) => format!("{e:#}"),
        Err(_) => "unpack panicked".into(),
    };
    // pack::unpack works in `dir.tmp` and renames it to `dir` only once the model loads.
    let _ = std::fs::remove_dir_all(dir.with_extension("tmp"));
    into_c(why)
}

/// # Safety
/// `s` is null or a string this library returned, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn wx_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_reports_why_it_failed() {
        let dir = CString::new("/nonexistent/wx-asr").unwrap();
        let mut err = ptr::null_mut();
        let m = unsafe { wx_load(dir.as_ptr(), &mut err) };
        assert!(m.is_null());
        assert!(!err.is_null());
        let why = unsafe { CStr::from_ptr(err) }
            .to_string_lossy()
            .into_owned();
        assert!(!why.is_empty());
        unsafe { wx_string_free(err) };
    }

    #[test]
    fn supported_is_the_fast_kernel_check() {
        assert_eq!(wx_supported(), kernels::fast());
        // Every Apple silicon Mac (and the test machines) has dotprod.
        #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
        assert!(wx_supported());
    }

    #[test]
    fn load_refuses_a_cpu_without_the_fast_kernel() {
        let why = match load(Path::new("/nonexistent/wx-asr"), false) {
            Ok(_) => panic!("loaded"),
            Err(e) => format!("{e:#}"),
        };
        assert!(why.contains("dotprod"), "{why}");
    }

    #[test]
    fn pack_info_is_url_size_md5() {
        let info = unsafe { take(wx_pack_info()) }.expect("info");
        let parts: Vec<&str> = info.split('\n').collect();
        assert_eq!(parts, [pack::URL, &pack::SIZE.to_string(), pack::MD5]);
        assert!(parts[0].starts_with("https://"));
        assert_eq!(parts[2].len(), 32);
    }

    fn unpack_c(pack: &Path, dir: &Path) -> Option<String> {
        let p = CString::new(pack.to_str().unwrap()).unwrap();
        let d = CString::new(dir.to_str().unwrap()).unwrap();
        unsafe { take(wx_unpack(p.as_ptr(), d.as_ptr())) }
    }

    #[test]
    fn unpack_of_junk_fails_and_leaves_nothing() {
        let t = tempfile::tempdir().unwrap();
        let junk = t.path().join("wx-asr.part");
        std::fs::write(&junk, b"not a zip").unwrap();
        let dir = t.path().join("wx-asr");
        assert!(unpack_c(&junk, &dir).is_some());
        assert!(!dir.exists());
        assert!(!t.path().join("wx-asr.tmp").exists());
    }

    #[test]
    fn unpack_of_an_incomplete_pack_fails_and_leaves_nothing() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        let t = tempfile::tempdir().unwrap();
        // The official layout, minus the dictionary: an outer zip holding ime_asr_decoder_model.zip.
        let mut inner = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        inner
            .start_file("model/a.xnet", SimpleFileOptions::default())
            .unwrap();
        inner.write_all(b"x").unwrap();
        let inner = inner.finish().unwrap().into_inner();
        let pack = t.path().join("wx-asr.part");
        let mut outer = zip::ZipWriter::new(std::fs::File::create(&pack).unwrap());
        outer
            .start_file("ime_asr_decoder_model.zip", SimpleFileOptions::default())
            .unwrap();
        outer.write_all(&inner).unwrap();
        outer.finish().unwrap();
        let dir = t.path().join("wx-asr");
        let why = unpack_c(&pack, &dir).expect("an error");
        assert!(why.contains("不完整"), "{why}");
        assert!(!dir.exists());
        assert!(!t.path().join("wx-asr.tmp").exists());
    }

    #[test]
    fn unpack_reads_a_complete_pack_and_keeps_entries_inside() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        let t = tempfile::tempdir().unwrap();
        // The official layout with every file the unpacker wants (deflated), plus an entry that tries to climb out.
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut inner = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in ["model/a.xnet", "model/dict.decoder.utf8.txt", "../../escape.xnet"] {
            inner.start_file(name, opts).unwrap();
            inner.write_all(b"not a real model").unwrap();
        }
        let inner = inner.finish().unwrap().into_inner();
        let pack = t.path().join("wx-asr.part");
        let mut outer = zip::ZipWriter::new(std::fs::File::create(&pack).unwrap());
        outer.start_file("ime_asr_decoder_model.zip", opts).unwrap();
        outer.write_all(&inner).unwrap();
        outer.finish().unwrap();
        let dir = t.path().join("wx-asr");
        // Both zips open and every wanted file comes out; only loading the fake model fails.
        let why = unpack_c(&pack, &dir).expect("the fake model does not load");
        assert!(!why.contains("不完整"), "{why}");
        assert!(!dir.exists());
        assert!(!t.path().join("escape.xnet").exists());
        assert!(!t.path().parent().unwrap().join("escape.xnet").exists());
    }

    #[test]
    fn unpack_keeps_an_existing_model_when_the_new_pack_is_bad() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("wx-asr");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("dict.decoder.utf8.txt"), b"x").unwrap();
        let junk = t.path().join("wx-asr.part");
        std::fs::write(&junk, b"junk").unwrap();
        assert!(unpack_c(&junk, &dir).is_some());
        assert!(dir.join("dict.decoder.utf8.txt").is_file());
    }

    #[test]
    fn null_handles_are_harmless() {
        unsafe {
            assert!(wx_load(ptr::null(), ptr::null_mut()).is_null());
            assert!(wx_stream_new(ptr::null()).is_null());
            wx_push(ptr::null_mut(), ptr::null(), 0);
            assert!(wx_partial(ptr::null_mut()).is_null());
            assert!(wx_finish(ptr::null_mut()).is_null());
            wx_stream_free(ptr::null_mut());
            wx_model_free(ptr::null_mut());
            wx_string_free(ptr::null_mut());
            let why = take(wx_unpack(ptr::null(), ptr::null())).expect("an error");
            assert!(!why.is_empty());
        }
    }
}
