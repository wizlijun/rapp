#![cfg(any(target_vendor = "apple", target_os = "android"))]
// Adapted from voicekey (https://github.com/J3n5en/voicekey), android/rust/src/lib.rs and crates/wtlocal/src/lib.rs at commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License, Version 2.0 (licenses/voicekey-APACHE-2.0.txt).
// Changed: the X-ASR engine instead of the offline one there; std thread instead of tokio; JNI names for rapp.

use jni::objects::{GlobalRef, JClass, JFloatArray, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE, JNI_VERSION_1_6};
use jni::{JNIEnv, JavaVM};
use rapp_speech_xasr::{pack, Model, Stream};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};

const PARTIAL: i32 = 0;
const FINAL: i32 = 1;
const ERROR: i32 = 2;

static VM: OnceLock<JavaVM> = OnceLock::new();

/// voicekey crates/core/src/audio.rs `to_i16`, unchanged.
fn to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// What the worker needs from the engine; `Stream` is the real one, tests use a fake.
trait Recognizer: Send + 'static {
    fn push(&mut self, pcm: &[i16]) -> anyhow::Result<()>;
    fn partial(&mut self) -> Option<String>;
    fn finish(self) -> anyhow::Result<String>;
}

impl Recognizer for Stream {
    fn push(&mut self, pcm: &[i16]) -> anyhow::Result<()> {
        Stream::push(self, pcm)
    }
    fn partial(&mut self) -> Option<String> {
        Stream::partial(self)
    }
    fn finish(self) -> anyhow::Result<String> {
        Stream::finish(self)
    }
}

/// voicekey `LocalEngine::run`: block for a chunk, drain what is queued, push, ask for a partial; when the
/// channel closes, emit the one final.
fn run<R: Recognizer>(mut r: R, audio: mpsc::Receiver<Vec<i16>>, mut emit: impl FnMut(i32, &str)) -> anyhow::Result<()> {
    while let Ok(f) = audio.recv() {
        r.push(&f)?;
        while let Ok(f) = audio.try_recv() {
            r.push(&f)?;
        }
        if let Some(t) = r.partial() {
            emit(PARTIAL, &t);
        }
    }
    emit(FINAL, &r.finish()?);
    Ok(())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// voicekey `wtlocal::load`'s CACHE: the model is loaded once per directory.
static CACHE: Mutex<Option<(PathBuf, Arc<Model>)>> = Mutex::new(None);

fn load(dir: &Path) -> anyhow::Result<Arc<Model>> {
    let mut c = lock(&CACHE);
    if let Some((d, m)) = c.as_ref() {
        if d == dir {
            return Ok(m.clone());
        }
    }
    let m = Arc::new(Model::load(dir)?);
    *c = Some((dir.to_path_buf(), m.clone()));
    Ok(m)
}

/// The handle `start` returns: the audio channel's sender, gone after `finish`.
struct Handle(Mutex<Option<mpsc::Sender<Vec<i16>>>>);

/// Calls Listener.onEvent(kind, text) on the worker thread.
struct Sink(GlobalRef);

impl Sink {
    fn emit(&self, kind: i32, text: &str) {
        let Some(vm) = VM.get() else { return };
        let Ok(mut env) = vm.attach_current_thread_as_daemon() else { return };
        if let Ok(s) = env.new_string(text) {
            let _ = env.call_method(&self.0, "onEvent", "(ILjava/lang/String;)V", &[JValue::Int(kind), JValue::Object(&s)]);
            let _ = env.delete_local_ref(s);
        }
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
}

/// The worker thread's body: load, then recognize; every failure becomes an ERROR event.
fn work(dir: PathBuf, rx: mpsc::Receiver<Vec<i16>>, sink: Sink) {
    let done = catch_unwind(AssertUnwindSafe(|| run(Stream::new(load(&dir)?)?, rx, |k, t| sink.emit(k, t))));
    match done {
        Ok(Ok(())) => {}
        Ok(Err(e)) => sink.emit(ERROR, &format!("{e:#}")),
        Err(_) => sink.emit(ERROR, "panic"),
    }
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    env.get_string(s).ok().map(Into::into)
}

/// `s` as a Java string. When that fails, null goes back with a Java exception pending (the one `new_string`
/// raised, else a RuntimeException): `prepare` and `unpack` read null as success, so a bare null would lie.
fn jstring_or_throw(env: &mut JNIEnv, s: &str) -> jstring {
    match env.new_string(s) {
        Ok(v) => v.into_raw(),
        Err(_) => {
            if !env.exception_check().unwrap_or(false) {
                let _ = env.throw_new("java/lang/RuntimeException", "rapp_speech_xasr: cannot make a Java string");
            }
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn JNI_OnLoad(vm: JavaVM, _: *mut c_void) -> jint {
    let _ = VM.set(vm);
    JNI_VERSION_1_6
}

/// Loads the model (cached); null on success, the reason otherwise (or a thrown exception, see `jstring_or_throw`).
#[no_mangle]
pub extern "system" fn Java_com_rapphub_rapp_XasrNative_prepare(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let r = catch_unwind(AssertUnwindSafe(|| match string(&mut env, &dir) {
        Some(d) => load(Path::new(&d)).err().map(|e| format!("{e:#}")),
        None => Some("bad argument".to_string()),
    }));
    match r.unwrap_or_else(|_| Some("panic".to_string())) {
        Some(reason) => jstring_or_throw(&mut env, &reason),
        None => std::ptr::null_mut(),
    }
}

/// Lets go of the loaded model, before its files are deleted; a recording under way keeps its own reference.
#[no_mangle]
pub extern "system" fn Java_com_rapphub_rapp_XasrNative_unload(_: JNIEnv, _: JClass) {
    let _ = catch_unwind(AssertUnwindSafe(|| drop(lock(&CACHE).take())));
}

/// Starts one recording; 0 on failure.
#[no_mangle]
pub extern "system" fn Java_com_rapphub_rapp_XasrNative_start(mut env: JNIEnv, _: JClass, dir: JString, listener: JObject) -> jlong {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(dir) = string(&mut env, &dir) else { return 0 };
        let Ok(cb) = env.new_global_ref(listener) else { return 0 };
        let (tx, rx) = mpsc::channel();
        let sink = Sink(cb);
        let spawned = std::thread::Builder::new().name("rapp-xasr".into()).spawn(move || work(PathBuf::from(dir), rx, sink));
        if spawned.is_err() {
            return 0;
        }
        Box::into_raw(Box::new(Handle(Mutex::new(Some(tx))))) as jlong
    }))
    .unwrap_or(0)
}

/// 16 kHz mono floats.
///
/// # Safety
/// `h` is 0 or a handle from `start` that `free` has not yet released.
#[no_mangle]
pub unsafe extern "system" fn Java_com_rapphub_rapp_XasrNative_push(env: JNIEnv, _: JClass, h: jlong, pcm: JFloatArray, n: jint) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(s) = (h as *const Handle).as_ref() else { return };
        let mut buf = vec![0f32; n.max(0) as usize];
        if buf.is_empty() || env.get_float_array_region(&pcm, 0, &mut buf).is_err() {
            return;
        }
        if let Some(tx) = lock(&s.0).as_ref() {
            let _ = tx.send(buf.into_iter().map(to_i16).collect());
        }
    }));
}

/// Closes the audio channel; the worker then emits FINAL.
///
/// # Safety
/// `h` is 0 or a handle from `start` that `free` has not yet released.
#[no_mangle]
pub unsafe extern "system" fn Java_com_rapphub_rapp_XasrNative_finish(_: JNIEnv, _: JClass, h: jlong) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(s) = (h as *const Handle).as_ref() {
            lock(&s.0).take();
        }
    }));
}

/// Finishes first when needed. Events may still arrive; Kotlin drops stale ones by generation.
///
/// # Safety
/// `h` is 0 or a handle from `start`; it is released here, once.
#[no_mangle]
pub unsafe extern "system" fn Java_com_rapphub_rapp_XasrNative_free(env: JNIEnv, c: JClass, h: jlong) {
    if h != 0 {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            Java_com_rapphub_rapp_XasrNative_finish(env, c, h);
            drop(Box::from_raw(h as *mut Handle));
        }));
    }
}

#[no_mangle]
pub extern "system" fn Java_com_rapphub_rapp_XasrNative_ready(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    let ok = catch_unwind(AssertUnwindSafe(|| string(&mut env, &dir).is_some_and(|d| Path::new(&d).is_dir()))).unwrap_or(false);
    if ok { JNI_TRUE } else { JNI_FALSE }
}

/// Unpacks the speech pack into `dir`; null on success, the reason otherwise (or a thrown exception).
#[no_mangle]
pub extern "system" fn Java_com_rapphub_rapp_XasrNative_unpack(mut env: JNIEnv, _: JClass, apk: JString, dir: JString) -> jstring {
    let r = catch_unwind(AssertUnwindSafe(|| match (string(&mut env, &apk), string(&mut env, &dir)) {
        (Some(a), Some(d)) => pack::unpack(Path::new(&a), Path::new(&d)).err().map(|e| format!("{e:#}")),
        _ => Some("bad argument".to_string()),
    }));
    match r.unwrap_or_else(|_| Some("panic".to_string())) {
        Some(reason) => jstring_or_throw(&mut env, &reason),
        None => std::ptr::null_mut(),
    }
}

/// "{URL}\n{SIZE}\n{SHA256}"
#[no_mangle]
pub extern "system" fn Java_com_rapphub_rapp_XasrNative_info(mut env: JNIEnv, _: JClass) -> jstring {
    let s = format!("{}\n{}\n{}", pack::URL, pack::SIZE, pack::SHA256);
    jstring_or_throw(&mut env, &s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    struct Fake {
        log: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        n: usize,
        said: bool,
    }
    impl Recognizer for Fake {
        fn push(&mut self, pcm: &[i16]) -> anyhow::Result<()> {
            anyhow::ensure!(!pcm.is_empty(), "empty");
            self.n += pcm.len();
            self.log.lock().unwrap().push("push".into());
            Ok(())
        }
        fn partial(&mut self) -> Option<String> {
            self.log.lock().unwrap().push("partial".into());
            if self.said {
                None
            } else {
                self.said = true;
                Some("p".into())
            }
        }
        fn finish(self) -> anyhow::Result<String> {
            Ok(self.n.to_string())
        }
    }
    fn fake() -> (Fake, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        (Fake { log: log.clone(), n: 0, said: false }, log)
    }
    fn collect(f: Fake, rx: mpsc::Receiver<Vec<i16>>) -> Vec<(i32, String)> {
        let mut out = Vec::new();
        run(f, rx, |k, t| out.push((k, t.to_string()))).unwrap();
        out
    }

    #[test]
    fn to_i16_clamps() {
        assert_eq!(to_i16(2.0), 32767);
        assert_eq!(to_i16(-2.0), -32767);
        assert_eq!(to_i16(0.0), 0);
    }

    #[test]
    fn run_emits_partials_then_one_final() {
        let (f, _) = fake();
        let (tx, rx) = mpsc::channel();
        tx.send(vec![0; 3]).unwrap();
        tx.send(vec![0; 4]).unwrap();
        drop(tx);
        assert_eq!(collect(f, rx), vec![(0, "p".to_string()), (1, "7".to_string())]);
    }

    #[test]
    fn run_drains_queued_chunks_before_partial() {
        let (f, log) = fake();
        let (tx, rx) = mpsc::channel();
        for _ in 0..3 {
            tx.send(vec![0; 2]).unwrap();
        }
        drop(tx);
        collect(f, rx);
        let l = log.lock().unwrap();
        assert_eq!(l[..4], ["push", "push", "push", "partial"]);
    }

    #[test]
    fn run_ends_without_a_final_when_decoding_fails() {
        let (f, _) = fake();
        let (tx, rx) = mpsc::channel();
        tx.send(vec![]).unwrap();
        drop(tx);
        let mut out = Vec::new();
        assert!(run(f, rx, |k, t| out.push((k, t.to_string()))).is_err());
        assert!(out.is_empty());
    }

    #[test]
    fn run_final_when_no_audio() {
        let (f, _) = fake();
        let (tx, rx) = mpsc::channel();
        drop(tx);
        assert_eq!(collect(f, rx), vec![(1, "0".to_string())]);
    }
}
