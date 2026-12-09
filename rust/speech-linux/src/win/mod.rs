//! Persistent Windows speech worker (`rapp-speech.exe`):
//! - Uses X-ASR offline ASR (`rapp-speech-xasr` + dynamically loaded `onnxruntime.dll`) once downloaded & loaded.
//! - Falls back to Windows system speech recognition (SAPI 5) until the model is ready (or if `onnxruntime.dll` is absent).
//! - Supports Windows Communications APO voice isolation (`mic_mode`: `standard` / `isolation`) and HTTP Range resume.
//! - Exposes the exact `engine` / `status` / `download` / `delete` / `mic_mode` / `start` / `stop` / `cancel` semantics of macOS `SpeechPlugin`.
//! - Never auto-downloads on press; only explicit `download` starts downloading from `rapphub.com`.

mod audio;
mod download;
mod plan;
mod sapi;

use anyhow::Result;
use audio::{microphone_privacy_denied, run_wasapi_capture, CaptureStart};
use download::{clean_legacy, clean_stale, download_and_unpack, has_disk_room};
use plan::{BackgroundWork, MicMode, PartState, XasrPackInfo, XasrPaths, XasrPlan, XasrStatus};
use rapp_speech_xasr::{Model, Stream};
use sapi::run_sapi_recording;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const DENIED_TEXT: &str = "需要麦克风权限，点「去设置」允许桌面应用访问，或检查安全软件拦截";
const UNAVAILABLE_TEXT: &str = "Windows 语音识别暂不可用，请检查麦克风和系统语音设置";

pub fn emit(value: Value) {
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{value}");
    let _ = stdout.flush();
}

struct ModelState {
    supported: bool,
    pack: XasrPackInfo,
    paths: Option<XasrPaths>,
    model: Option<Arc<Model>>,
    loading: bool,
    downloading: bool,
    received: Option<u64>,
    unpacking: bool,
    failure: Option<String>,
    disk_short: bool,
    attempt: u32,
    mic_mode: MicMode,
}

impl ModelState {
    fn new() -> Self {
        Self {
            supported: rapp_speech_xasr::runtime_available(),
            pack: XasrPackInfo::official(),
            paths: None,
            model: None,
            loading: false,
            downloading: false,
            received: None,
            unpacking: false,
            failure: None,
            disk_short: false,
            attempt: 0,
            mic_mode: MicMode::Standard,
        }
    }

    fn busy(&self) -> bool {
        self.loading || self.downloading
    }

    fn files_present(&self) -> bool {
        self.paths.as_ref().is_some_and(XasrPaths::files_present)
    }

    fn status(&self) -> XasrStatus {
        XasrStatus::of(
            self.supported,
            self.model.is_some(),
            self.loading,
            self.received,
            self.unpacking,
            self.files_present(),
            self.failure.as_deref(),
            self.disk_short,
            Some(self.pack.size),
            self.mic_mode,
        )
    }

    fn emit_status(&self) {
        emit(json!({
            "event": "status",
            "status": self.status().to_channel_json(),
        }));
    }
}

struct ActiveRun {
    stop_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    stopped_at: Arc<Mutex<Option<Instant>>>,
    done_flag: Arc<AtomicBool>,
}

pub fn run() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!(
            "{}",
            json!({
                "program": "rapp-speech",
                "version": env!("CARGO_PKG_VERSION"),
                "platform": "windows",
            })
        );
        return Ok(());
    }

    let state = Arc::new(Mutex::new(ModelState::new()));
    let gen_counter = Arc::new(AtomicU64::new(0));
    let mut active_run: Option<ActiveRun> = None;

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let cmd = msg["cmd"].as_str().unwrap_or("");
        let req_id = msg["id"].as_u64().unwrap_or(0);

        match cmd {
            "engine" => {
                let local_dir = msg["local_dir"].as_str().map(PathBuf::from);
                let (name, dart_wait_ms, startup_work) = {
                    let mut st = state.lock().unwrap();
                    if let Some(dir) = local_dir {
                        if st.paths.is_none() {
                            let paths = XasrPaths::from_local_dir(&dir);
                            st.mic_mode = paths.load_mic_mode();
                            if !st.downloading {
                                clean_stale(&paths, st.pack.size);
                            }
                            clean_legacy(&paths);
                            st.paths = Some(paths);
                        }
                    }
                    let work = if XasrPlan::should_load(
                        st.supported,
                        st.model.is_some(),
                        st.busy(),
                        st.files_present(),
                    ) {
                        Some(BackgroundWork::Load)
                    } else if st.supported && !st.model.is_some() && !st.busy() && !st.files_present() {
                        match st.paths.as_ref().map(|p| p.part_state(st.pack.size)) {
                            // Download finished before exit but hadn't unpacked yet: resume unpacking now.
                            Some(PartState::Complete) => Some(BackgroundWork::Download),
                            // Download interrupted mid-way: tell the UI so 「重试」 resumes via HTTP Range.
                            Some(PartState::Partial(_)) => {
                                st.failure = Some("stopped".to_string());
                                None
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let wait_ms = if st.supported { 5100 } else { 1500 };
                    let name = if st.model.is_some() { "xasr" } else { "system" };
                    (name, wait_ms, work)
                };
                match startup_work {
                    Some(BackgroundWork::Load) => start_load(state.clone()),
                    Some(BackgroundWork::Download) => start_download(state.clone()),
                    None => state.lock().unwrap().emit_status(),
                }
                emit(json!({
                    "event": "engine",
                    "id": req_id,
                    "name": name,
                    "final_wait_ms": dart_wait_ms,
                    "denied": DENIED_TEXT,
                    "unavailable": UNAVAILABLE_TEXT,
                }));
            }
            "status" => {
                let status_json = state.lock().unwrap().status().to_channel_json();
                emit(json!({
                    "event": "status_reply",
                    "id": req_id,
                    "status": status_json,
                }));
            }
            "mic_mode" => {
                if microphone_privacy_denied() {
                    emit(json!({
                        "event": "mic_mode_reply",
                        "id": req_id,
                        "result": "denied",
                    }));
                } else {
                    let mut st = state.lock().unwrap();
                    st.mic_mode = st.mic_mode.toggle();
                    if let Some(ref p) = st.paths {
                        p.save_mic_mode(st.mic_mode);
                    }
                    let mode_str = st.mic_mode.as_str();
                    st.emit_status();
                    drop(st);
                    emit(json!({
                        "event": "log",
                        "line": format!("voice xasr: mic_mode switched to {mode_str}")
                    }));
                    emit(json!({
                        "event": "mic_mode_reply",
                        "id": req_id,
                        "result": "ok",
                    }));
                }
            }
            "download" => {
                trigger_download_or_load(state.clone());
            }
            "delete" => {
                // Cancel any active recording and wait briefly so mmap handles on the model files are dropped.
                gen_counter.fetch_add(1, Ordering::SeqCst);
                if let Some(prev) = active_run.take() {
                    prev.cancel_flag.store(true, Ordering::Relaxed);
                    prev.stop_flag.store(true, Ordering::Relaxed);
                    let deadline = Instant::now() + Duration::from_secs(2);
                    while !prev.done_flag.load(Ordering::Acquire) && Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                let deleted = delete_model(&state);
                emit(json!({
                    "event": "delete_reply",
                    "id": req_id,
                    "ok": deleted,
                }));
            }
            "start" => {
                if let Some(prev) = active_run.take() {
                    prev.cancel_flag.store(true, Ordering::Relaxed);
                    prev.stop_flag.store(true, Ordering::Relaxed);
                }
                let gen = gen_counter.fetch_add(1, Ordering::SeqCst) + 1;

                let (model_arc, should_load, voice_isolation) = {
                    let st = state.lock().unwrap();
                    let load = XasrPlan::should_load(
                        st.supported,
                        st.model.is_some(),
                        st.busy(),
                        st.files_present(),
                    );
                    (st.model.clone(), load, st.mic_mode == MicMode::Isolation)
                };

                if should_load {
                    start_load(state.clone());
                }

                let stop_flag = Arc::new(AtomicBool::new(false));
                let cancel_flag = Arc::new(AtomicBool::new(false));
                let stopped_at = Arc::new(Mutex::new(None));
                let done_flag = Arc::new(AtomicBool::new(false));
                active_run = Some(ActiveRun {
                    stop_flag: stop_flag.clone(),
                    cancel_flag: cancel_flag.clone(),
                    stopped_at: stopped_at.clone(),
                    done_flag: done_flag.clone(),
                });

                match model_arc {
                    Some(model) => {
                        spawn_xasr_recording(
                            req_id,
                            gen,
                            gen_counter.clone(),
                            model,
                            voice_isolation,
                            ActiveRun {
                                stop_flag,
                                cancel_flag,
                                stopped_at,
                                done_flag,
                            },
                        );
                    }
                    None => {
                        spawn_sapi_recording(
                            req_id,
                            gen,
                            gen_counter.clone(),
                            stop_flag,
                            cancel_flag,
                            stopped_at,
                            done_flag,
                        );
                    }
                }
            }
            "stop" => {
                if let Some(ref r) = active_run {
                    let mut guard = r.stopped_at.lock().unwrap();
                    if guard.is_none() {
                        *guard = Some(Instant::now());
                    }
                    r.stop_flag.store(true, Ordering::Relaxed);
                }
            }
            "cancel" => {
                gen_counter.fetch_add(1, Ordering::SeqCst);
                if let Some(prev) = active_run.take() {
                    prev.cancel_flag.store(true, Ordering::Relaxed);
                    prev.stop_flag.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }

    if let Some(prev) = active_run.take() {
        prev.cancel_flag.store(true, Ordering::Relaxed);
        prev.stop_flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

fn delete_model(state: &Arc<Mutex<ModelState>>) -> bool {
    let paths = {
        let mut st = state.lock().unwrap();
        if st.busy() {
            return false;
        }
        // Drop our Arc<Model> so ONNX Runtime unmaps encoder.ort/decoder.ort/joiner.ort before removal.
        st.model = None;
        st.failure = None;
        st.disk_short = false;
        st.paths.clone()
    };

    let mut ok = true;
    if let Some(ref p) = paths {
        let _ = std::fs::remove_file(&p.part);
        let _ = std::fs::remove_dir_all(&p.tmp);
        if p.model.exists() {
            // Retry briefly in case a cancelling thread is still releasing its last Arc<Model>.
            ok = false;
            for _ in 0..10 {
                if std::fs::remove_dir_all(&p.model).is_ok() || !p.model.exists() {
                    ok = true;
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        emit(json!({
            "event": "log",
            "line": if ok {
                format!("voice xasr: model deleted from {}", p.model.display())
            } else {
                format!("voice xasr: failed to delete model dir {}", p.model.display())
            }
        }));
    }

    state.lock().unwrap().emit_status();
    ok
}

fn trigger_download_or_load(state: Arc<Mutex<ModelState>>) {
    let action = {
        let mut st = state.lock().unwrap();
        if !st.supported || st.model.is_some() || st.busy() {
            return;
        }
        let Some(ref paths) = st.paths else {
            return;
        };
        if paths.files_present() {
            BackgroundWork::Load
        } else if !has_disk_room(&paths.model, st.pack.room_needed()) {
            st.disk_short = true;
            st.emit_status();
            emit(json!({
                "event": "log",
                "line": "voice xasr: too little free space for speech pack; download skipped"
            }));
            return;
        } else {
            BackgroundWork::Download
        }
    };
    match action {
        BackgroundWork::Load => start_load(state),
        BackgroundWork::Download => start_download(state),
    }
}

fn start_load(state: Arc<Mutex<ModelState>>) {
    let model_dir = {
        let mut st = state.lock().unwrap();
        if st.loading || st.model.is_some() || !st.supported {
            return;
        }
        let Some(model_dir) = st.paths.as_ref().map(|p| p.model.clone()) else {
            return;
        };
        st.loading = true;
        st.failure = None;
        st.disk_short = false;
        st.emit_status();
        model_dir
    };

    thread::spawn(move || {
        let t0 = Instant::now();
        let res = Model::load(&model_dir);
        let ms = t0.elapsed().as_millis();
        match res {
            Ok(model) => {
                let mut st = state.lock().unwrap();
                st.model = Some(Arc::new(model));
                st.loading = false;
                st.failure = None;
                st.emit_status();
                emit(json!({
                    "event": "log",
                    "line": format!("voice xasr: model loaded in {ms}ms from {}", model_dir.display())
                }));
            }
            Err(e) => {
                if rapp_speech_xasr::runtime_available() && model_dir.exists() {
                    let _ = std::fs::remove_dir_all(&model_dir);
                }
                let mut st = state.lock().unwrap();
                st.loading = false;
                st.failure = Some("load".to_string());
                st.emit_status();
                emit(json!({
                    "event": "log",
                    "line": format!("voice xasr: model load failed in {ms}ms ({e:#}); files deleted")
                }));
            }
        }
    });
}

fn start_download(state: Arc<Mutex<ModelState>>) {
    let (pack, paths, attempt) = {
        let mut st = state.lock().unwrap();
        if st.downloading || st.loading || st.model.is_some() || !st.supported {
            return;
        }
        let Some(paths) = st.paths.clone() else {
            return;
        };
        let initial = match paths.part_state(st.pack.size) {
            PartState::Partial(n) => n,
            PartState::Complete => st.pack.size,
            PartState::Empty => 0,
        };
        st.downloading = true;
        st.received = Some(initial);
        st.unpacking = false;
        st.failure = None;
        st.disk_short = false;
        st.emit_status();
        (st.pack.clone(), paths, st.attempt)
    };

    emit(json!({
        "event": "log",
        "line": format!("voice xasr: downloading speech pack ({} MB, attempt {}); using Windows system recognizer until ready", pack.size / 1_000_000, attempt)
    }));

    thread::spawn(move || {
        let t0 = Instant::now();
        let state_p = state.clone();
        let state_u = state.clone();
        let res = download_and_unpack(
            &pack,
            attempt,
            &paths,
            move |received| {
                let mut st = state_p.lock().unwrap();
                st.received = Some(received);
                st.emit_status();
            },
            move || {
                let mut st = state_u.lock().unwrap();
                st.unpacking = true;
                st.emit_status();
            },
        );
        let secs = t0.elapsed().as_secs();
        match res {
            Ok(()) => {
                {
                    let mut st = state.lock().unwrap();
                    st.downloading = false;
                    st.received = None;
                    st.unpacking = false;
                    st.attempt = 0;
                }
                emit(json!({
                    "event": "log",
                    "line": format!("voice xasr: speech pack downloaded and unpacked in {secs}s")
                }));
                start_load(state);
            }
            Err(err) => {
                let mut st = state.lock().unwrap();
                st.downloading = false;
                st.received = None;
                st.unpacking = false;
                st.attempt = st.attempt.wrapping_add(1);
                st.failure = Some(err.code.to_string());
                st.emit_status();
                emit(json!({
                    "event": "log",
                    "line": format!("voice xasr: download failed after {secs}s ({}): {}", err.code, err.detail)
                }));
            }
        }
    });
}

fn spawn_xasr_recording(
    req_id: u64,
    gen: u64,
    gen_counter: Arc<AtomicU64>,
    model: Arc<Model>,
    voice_isolation: bool,
    run: ActiveRun,
) {
    let ActiveRun {
        stop_flag,
        cancel_flag,
        stopped_at,
        done_flag,
    } = run;
    thread::spawn(move || {
        struct DoneGuard(Arc<AtomicBool>);
        impl Drop for DoneGuard {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let _done = DoneGuard(done_flag);

        let started_at = Instant::now();
        let first_partial_ms: Arc<Mutex<Option<u64>>> = Arc::new(Mutex::new(None));
        let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<i16>>(64);

        let dec_gen_counter = gen_counter.clone();
        let dec_cancel = cancel_flag.clone();
        let dec_first = first_partial_ms.clone();
        let dec_stopped_at = stopped_at.clone();

        let decoder = thread::spawn(move || {
            let mut stream = match Stream::new(model) {
                Ok(s) => s,
                Err(e) => {
                    emit(json!({"event": "log", "line": format!("voice xasr: stream init failed: {e:#}")}));
                    if dec_gen_counter.load(Ordering::SeqCst) == gen && !dec_cancel.load(Ordering::Relaxed) {
                        emit(json!({"event": "error", "gen": gen, "code": "unavailable"}));
                    }
                    return;
                }
            };
            let mut last_partial = String::new();
            while let Ok(chunk) = pcm_rx.recv() {
                if dec_cancel.load(Ordering::Relaxed)
                    || dec_gen_counter.load(Ordering::SeqCst) != gen
                {
                    return;
                }
                if let Err(e) = stream.push(&chunk) {
                    emit(json!({"event": "log", "line": format!("voice xasr: decode push failed: {e:#}")}));
                    return;
                }
                if let Some(p) = stream.partial() {
                    if dec_cancel.load(Ordering::Relaxed)
                        || dec_gen_counter.load(Ordering::SeqCst) != gen
                    {
                        return;
                    }
                    if !p.is_empty() {
                        let mut fp = dec_first.lock().unwrap();
                        if fp.is_none() {
                            *fp = Some(started_at.elapsed().as_millis() as u64);
                        }
                    }
                    last_partial = p.clone();
                    emit(json!({"event": "partial", "gen": gen, "text": p}));
                }
            }
            if dec_cancel.load(Ordering::Relaxed) || dec_gen_counter.load(Ordering::SeqCst) != gen {
                return;
            }
            let text = match stream.finish() {
                Ok(t) => t,
                Err(e) => {
                    emit(json!({"event": "log", "line": format!("voice xasr: finish failed: {e:#}")}));
                    String::new()
                }
            };
            let final_text = if text.is_empty() { last_partial } else { text };
            let final_ms = dec_stopped_at
                .lock()
                .unwrap()
                .map(|t| t.elapsed().as_millis() as u64);
            let first_ms = *dec_first.lock().unwrap();
            if dec_cancel.load(Ordering::Relaxed) || dec_gen_counter.load(Ordering::SeqCst) != gen {
                return;
            }
            emit(json!({
                "event": "timing",
                "gen": gen,
                "first_partial_ms": first_ms,
                "final_ms": final_ms,
            }));
            emit(json!({"event": "final", "gen": gen, "text": final_text}));
        });

        let ready_gen_counter = gen_counter.clone();
        let level_gen_counter = gen_counter.clone();
        let pcm_cancel = cancel_flag.clone();
        let mut started_ok = false;

        run_wasapi_capture(
            voice_isolation,
            stop_flag,
            |status| {
                let current = ready_gen_counter.load(Ordering::SeqCst) == gen;
                if !current {
                    emit(json!({"event": "start_reply", "id": req_id, "result": "cancelled"}));
                    return;
                }
                match status {
                    CaptureStart::Ready => {
                        started_ok = true;
                        emit(json!({"event": "start_reply", "id": req_id, "result": "ok"}));
                    }
                    CaptureStart::Denied => {
                        emit(json!({"event": "start_reply", "id": req_id, "result": "denied"}));
                    }
                    CaptureStart::Unavailable(why) => {
                        emit(json!({"event": "log", "line": format!("voice xasr: audio unavailable: {why}")}));
                        emit(json!({"event": "start_reply", "id": req_id, "result": "unavailable"}));
                    }
                }
            },
            |pcm| {
                if !pcm_cancel.load(Ordering::Relaxed) {
                    let _ = pcm_tx.try_send(pcm.to_vec());
                }
            },
            |lvl| {
                if level_gen_counter.load(Ordering::SeqCst) == gen {
                    emit(json!({"event": "level", "gen": gen, "value": lvl}));
                }
            },
        );

        drop(pcm_tx);
        if !started_ok {
            cancel_flag.store(true, Ordering::Relaxed);
        }
        let _ = decoder.join();
    });
}

fn spawn_sapi_recording(
    req_id: u64,
    gen: u64,
    gen_counter: Arc<AtomicU64>,
    stop_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    stopped_at: Arc<Mutex<Option<Instant>>>,
    done_flag: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        struct DoneGuard(Arc<AtomicBool>);
        impl Drop for DoneGuard {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let _done = DoneGuard(done_flag);

        let started_at = Instant::now();
        let first_partial_ms: Mutex<Option<u64>> = Mutex::new(None);

        run_sapi_recording(
            stop_flag,
            cancel_flag.clone(),
            |status| {
                if gen_counter.load(Ordering::SeqCst) != gen {
                    emit(json!({"event": "start_reply", "id": req_id, "result": "cancelled"}));
                    return;
                }
                match status {
                    CaptureStart::Ready => {
                        emit(json!({"event": "start_reply", "id": req_id, "result": "ok"}));
                    }
                    CaptureStart::Denied => {
                        emit(json!({"event": "start_reply", "id": req_id, "result": "denied"}));
                    }
                    CaptureStart::Unavailable(why) => {
                        emit(json!({"event": "log", "line": format!("voice system: SAPI5 unavailable: {why}")}));
                        emit(json!({"event": "start_reply", "id": req_id, "result": "unavailable"}));
                    }
                }
            },
            |text| {
                if gen_counter.load(Ordering::SeqCst) == gen {
                    if !text.is_empty() {
                        let mut fp = first_partial_ms.lock().unwrap();
                        if fp.is_none() {
                            *fp = Some(started_at.elapsed().as_millis() as u64);
                        }
                    }
                    emit(json!({"event": "partial", "gen": gen, "text": text}));
                }
            },
            |lvl| {
                if gen_counter.load(Ordering::SeqCst) == gen {
                    emit(json!({"event": "level", "gen": gen, "value": lvl}));
                }
            },
            |text| {
                if gen_counter.load(Ordering::SeqCst) != gen || cancel_flag.load(Ordering::Relaxed)
                {
                    return;
                }
                let final_ms = stopped_at
                    .lock()
                    .unwrap()
                    .map(|t| t.elapsed().as_millis() as u64);
                let first_ms = *first_partial_ms.lock().unwrap();
                emit(json!({
                    "event": "timing",
                    "gen": gen,
                    "first_partial_ms": first_ms,
                    "final_ms": final_ms,
                }));
                emit(json!({"event": "final", "gen": gen, "text": text}));
            },
        );
    });
}
