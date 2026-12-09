//! Offline Chinese + English speech recognition with X-ASR-zh-en (Gilgamesh-J/X-ASR, Apache-2.0) on ONNX Runtime
//! (design: docs/superpowers/specs/2026-12-08-rapp-xasr-design.md). The decoding follows sherpa-onnx's streaming
//! Zipformer2 transducer (Apache-2.0). The C functions are for the Apple apps (gui/macos/Runner/SpeechXasr.h).
//! Apple, Android, and Windows only: empty on Linux.
#![cfg(any(target_vendor = "apple", target_os = "android", windows))]

mod fbank;
mod model;
pub mod pack;
mod stream;

pub use model::{runtime_available, Model};
pub use stream::Stream;

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::ptr;
use std::sync::Arc;

pub struct XasrModel(Arc<Model>);

fn into_c(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).map_or(ptr::null_mut(), CString::into_raw)
}

unsafe fn path(p: *const c_char) -> Option<PathBuf> {
    (!p.is_null()).then(|| PathBuf::from(CStr::from_ptr(p).to_string_lossy().into_owned()))
}

/// `f`'s result, with a panic as an error.
fn guard<T>(f: impl FnOnce() -> anyhow::Result<T>) -> Result<T, String> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r.map_err(|e| format!("{e:#}")),
        Err(_) => Err("the speech engine panicked".into()),
    }
}

/// "URL\nSIZE\nSHA256" of the model's download.
#[no_mangle]
pub extern "C" fn xasr_pack_info() -> *mut c_char {
    into_c(format!("{}\n{}\n{}", pack::URL, pack::SIZE, pack::SHA256))
}

/// Null on success, else the reason.
///
/// # Safety
/// `pack` and `dir` are NUL-terminated strings or null.
#[no_mangle]
pub unsafe extern "C" fn xasr_unpack(pack: *const c_char, dir: *const c_char) -> *mut c_char {
    let (Some(pack), Some(dir)) = (path(pack), path(dir)) else {
        return into_c("no pack or model directory".into());
    };
    match guard(|| pack::unpack(&pack, &dir)) {
        Ok(()) => ptr::null_mut(),
        Err(why) => into_c(why),
    }
}

/// Null on failure, with the reason in `*err`.
///
/// # Safety
/// `dir` is a NUL-terminated string or null; `err` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn xasr_load(dir: *const c_char, err: *mut *mut c_char) -> *mut XasrModel {
    let r = match path(dir) {
        Some(dir) => guard(|| Model::load(&dir)),
        None => Err("no model directory".into()),
    };
    match r {
        Ok(m) => Box::into_raw(Box::new(XasrModel(Arc::new(m)))),
        Err(why) => {
            if !err.is_null() {
                *err = into_c(why);
            }
            ptr::null_mut()
        }
    }
}

/// # Safety
/// `m` is null or from `xasr_load`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn xasr_model_free(m: *mut XasrModel) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// Null when it cannot start. Keeps its own reference to the model.
///
/// # Safety
/// `m` is null or a live model.
#[no_mangle]
pub unsafe extern "C" fn xasr_stream_new(m: *const XasrModel) -> *mut Stream {
    let Some(m) = m.as_ref() else {
        return ptr::null_mut();
    };
    guard(|| Stream::new(m.0.clone())).map_or(ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
}

/// False when decoding failed.
///
/// # Safety
/// `s` is null or a live stream used by one thread at a time; `pcm` has `n` samples.
#[no_mangle]
pub unsafe extern "C" fn xasr_push(s: *mut Stream, pcm: *const i16, n: usize) -> bool {
    let Some(s) = s.as_mut() else {
        return false;
    };
    if pcm.is_null() || n == 0 {
        return true;
    }
    let pcm = std::slice::from_raw_parts(pcm, n);
    guard(|| s.push(pcm)).is_ok()
}

/// The text so far, or null when it has not changed.
///
/// # Safety
/// As `xasr_push`.
#[no_mangle]
pub unsafe extern "C" fn xasr_partial(s: *mut Stream) -> *mut c_char {
    let Some(s) = s.as_mut() else {
        return ptr::null_mut();
    };
    match guard(|| Ok(s.partial())) {
        Ok(Some(t)) => into_c(t),
        _ => ptr::null_mut(),
    }
}

/// Ends and frees the stream; null when decoding failed.
///
/// # Safety
/// `s` is null or a live stream; it is gone afterwards.
#[no_mangle]
pub unsafe extern "C" fn xasr_finish(s: *mut Stream) -> *mut c_char {
    if s.is_null() {
        return ptr::null_mut();
    }
    let s = Box::from_raw(s);
    guard(|| s.finish()).map_or(ptr::null_mut(), into_c)
}

/// # Safety
/// `s` is null or a live stream; it is gone afterwards.
#[no_mangle]
pub unsafe extern "C" fn xasr_stream_free(s: *mut Stream) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// # Safety
/// `s` is null or a string from this library, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn xasr_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_handles_are_harmless() {
        unsafe {
            let mut why = ptr::null_mut();
            assert!(xasr_load(ptr::null(), &mut why).is_null());
            assert!(!why.is_null());
            xasr_string_free(why);
            assert!(xasr_stream_new(ptr::null()).is_null());
            assert!(!xasr_push(ptr::null_mut(), ptr::null(), 0));
            assert!(xasr_partial(ptr::null_mut()).is_null());
            assert!(xasr_finish(ptr::null_mut()).is_null());
            xasr_stream_free(ptr::null_mut());
            xasr_model_free(ptr::null_mut());
            xasr_string_free(ptr::null_mut());
        }
    }

    #[test]
    fn pack_info_is_url_size_sha256() {
        let info = xasr_pack_info();
        let text = unsafe { CStr::from_ptr(info) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { xasr_string_free(info) };
        let parts: Vec<&str> = text.split('\n').collect();
        assert_eq!(parts, [pack::URL, &pack::SIZE.to_string(), pack::SHA256]);
        assert!(parts[0].starts_with("https://") && parts[2].len() == 64);
    }
}
