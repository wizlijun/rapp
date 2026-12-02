//! Persistent Windows speech worker (`rapp-speech.exe`):
//! - Uses WeChat offline ASR (`rapp-speech-wx`) once downloaded & loaded.
//! - Falls back to Windows system speech recognition (SAPI 5) until the model is ready (or on non-AVX2 CPUs).
//! - Exposes the exact `engine` / `status` / `download` / `start` / `stop` / `cancel` semantics of macOS `SpeechEngineAuto`.

mod audio;
mod download;
mod plan;
mod sapi;

use anyhow::Result;
use audio::{run_wasapi_capture, CaptureStart};
use download::{clean_stale, download_and_unpack, has_disk_room};
use plan::{ActiveEngine, BackgroundWork, WxPackInfo, WxPaths, WxPlan, WxStatus};
use rapp_speech_wx::{Model, Session};
use sapi::run_sapi_recording;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const DENIED_TEXT: &str = "需要麦克风权限，请在 Windows 设置 → 隐私和安全性 → 麦克风 中允许应用访问";
const UNAVAILABLE_TEXT: &str = "Windows 语音识别暂不可用，请检查麦克风和系统语音设置";

pub fn emit(value: Value) {
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{value}");
    let _ = stdout.flush();
}

struct ModelState {
    supported: bool,
    pack: WxPackInfo,
    paths: Option<WxPaths>,
    model: Option<Arc<Model>>,
    loading: bool,
    downloading: bool,
    received: Option<u64>,
    unpacking: bool,
    failure: Option<String>,
    disk_short: bool,
}

impl ModelState {
    fn new() -> Self {
        Self {
            supported: rapp_speech_wx::wx_supported(),
            pack: WxPackInfo::official(),
            paths: None,
            model: None,
            loading: false,
            downloading: false,
            received: None,
            unpacking: false,
            failure: None,
            disk_short: false,
        }
    }

    fn busy(&self) -> bool {
        self.loading || self.downloading
    }

    fn files_present(&self) -> bool {
        self.paths.as_ref().is_some_and(WxPaths::files_present)
    }

    fn status(&self) -> WxStatus {
        WxStatus::of(
            self.supported,
            self.model.is_some(),
            self.loading,
            self.received,
            self.unpacking,
            self.files_present(),
            self.failure.as_deref(),
            self.disk_short,
            Some(self.pack.size),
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
                let (name, dart_wait_ms, should_load) = {
                    let mut st = state.lock().unwrap();
                    if let Some(dir) = local_dir {
                        if st.paths.is_none() {
                            let paths = WxPaths::from_local_dir(&dir);
                            if !st.downloading {
                                clean_stale(&paths);
                            }
                            st.paths = Some(paths);
                        }
                    }
                    let work = WxPlan::launch(
                        st.supported,
                        st.model.is_some(),
                        st.busy(),
                        st.files_present(),
                    );
                    let wait_ms = if st.supported { 5100 } else { 1500 };
                    let name = if st.model.is_some() { "wx" } else { "system" };
                    (name, wait_ms, work == BackgroundWork::Load)
                };
                if should_load {
                    start_load(state.clone());
                } else {
                    state.lock().unwrap().emit_status();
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
            "download" => {
                trigger_download_or_load(state.clone());
            }
            "start" => {
                // Cancel any previous run silently.
                if let Some(prev) = active_run.take() {
                    prev.cancel_flag.store(true, Ordering::Relaxed);
                    prev.stop_flag.store(true, Ordering::Relaxed);
                }
                let gen = gen_counter.fetch_add(1, Ordering::SeqCst) + 1;

                let (chosen_engine, model_arc, model_dir, work, room_short) = {
                    let mut st = state.lock().unwrap();
                    let mut short = false;
                    let paths_clone = st.paths.clone();
                    let pack_size = st.pack.room_needed();
                    let plan = WxPlan::press(
                        st.supported,
                        st.model.is_some(),
                        st.busy(),
                        st.files_present(),
                        || {
                            if let Some(ref p) = paths_clone {
                                short = !has_disk_room(&p.model, pack_size);
                                !short
                            } else {
                                false
                            }
                        },
                    );
                    if short {
                        st.disk_short = true;
                        st.emit_status();
                    }
                    let model_dir = st.paths.as_ref().map(|p| p.model.clone());
                    (plan.engine, st.model.clone(), model_dir, plan.work, short)
                };

                if room_short {
                    emit(json!({
                        "event": "log",
                        "line": "voice wx: too little free space for speech pack; using Windows system recognizer"
                    }));
                }
                match work {
                    BackgroundWork::Load => start_load(state.clone()),
                    BackgroundWork::Download => start_download(state.clone()),
                    BackgroundWork::None => {}
                }

                let stop_flag = Arc::new(AtomicBool::new(false));
                let cancel_flag = Arc::new(AtomicBool::new(false));
                let stopped_at = Arc::new(Mutex::new(None));
                let run_handle = ActiveRun {
                    stop_flag: stop_flag.clone(),
                    cancel_flag: cancel_flag.clone(),
                    stopped_at: stopped_at.clone(),
                };
                active_run = Some(run_handle);

                match (chosen_engine, model_arc) {
                    (ActiveEngine::Wx, Some(model)) => {
                        spawn_wx_recording(
                            req_id,
                            gen,
                            gen_counter.clone(),
                            model,
                            model_dir,
                            ActiveRun {
                                stop_flag,
                                cancel_flag,
                                stopped_at,
                            },
                        );
                    }
                    _ => {
                        spawn_sapi_recording(
                            req_id,
                            gen,
                            gen_counter.clone(),
                            stop_flag,
                            cancel_flag,
                            stopped_at,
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

    // Cleanly stop any live recording when GUI exits (stdin EOF).
    if let Some(prev) = active_run.take() {
        prev.cancel_flag.store(true, Ordering::Relaxed);
        prev.stop_flag.store(true, Ordering::Relaxed);
    }
    Ok(())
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
                "line": "voice wx: too little free space for speech pack; download skipped"
            }));
            return;
        } else {
            BackgroundWork::Download
        }
    };
    match action {
        BackgroundWork::Load => start_load(state),
        BackgroundWork::Download => start_download(state),
        BackgroundWork::None => {}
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
                    "line": format!("voice wx: model loaded in {ms}ms from {}", model_dir.display())
                }));
            }
            Err(e) => {
                // Corrupt files that fail to load are removed so next press/retry downloads cleanly.
                if rapp_speech_wx::wx_supported() && model_dir.exists() {
                    let _ = std::fs::remove_dir_all(&model_dir);
                }
                let mut st = state.lock().unwrap();
                st.loading = false;
                st.failure = Some("load".to_string());
                st.emit_status();
                emit(json!({
                    "event": "log",
                    "line": format!("voice wx: model load failed in {ms}ms ({e:#}); files deleted")
                }));
            }
        }
    });
}

fn start_download(state: Arc<Mutex<ModelState>>) {
    let (pack, paths) = {
        let mut st = state.lock().unwrap();
        if st.downloading || st.loading || st.model.is_some() || !st.supported {
            return;
        }
        let Some(paths) = st.paths.clone() else {
            return;
        };
        st.downloading = true;
        st.received = Some(0);
        st.unpacking = false;
        st.failure = None;
        st.disk_short = false;
        st.emit_status();
        (st.pack.clone(), paths)
    };

    emit(json!({
        "event": "log",
        "line": format!("voice wx: downloading official speech pack ({} MB); using Windows system recognizer until ready", pack.size / 1_000_000)
    }));

    thread::spawn(move || {
        let t0 = Instant::now();
        let state_p = state.clone();
        let state_u = state.clone();
        let res = download_and_unpack(
            &pack,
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
                }
                emit(json!({
                    "event": "log",
                    "line": format!("voice wx: speech pack downloaded and unpacked in {secs}s")
                }));
                start_load(state);
            }
            Err(err) => {
                let mut st = state.lock().unwrap();
                st.downloading = false;
                st.received = None;
                st.unpacking = false;
                st.failure = Some(err.code.to_string());
                st.emit_status();
                emit(json!({
                    "event": "log",
                    "line": format!("voice wx: download failed after {secs}s ({}): {}", err.code, err.detail)
                }));
            }
        }
    });
}

fn spawn_wx_recording(
    req_id: u64,
    gen: u64,
    gen_counter: Arc<AtomicU64>,
    model: Arc<Model>,
    model_dir: Option<PathBuf>,
    run: ActiveRun,
) {
    let ActiveRun {
        stop_flag,
        cancel_flag,
        stopped_at,
    } = run;
    thread::spawn(move || {
        let started_at = Instant::now();
        let first_partial_ms: Arc<Mutex<Option<u64>>> = Arc::new(Mutex::new(None));
        let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<i16>>(64);

        let dec_gen_counter = gen_counter.clone();
        let dec_cancel = cancel_flag.clone();
        let dec_first = first_partial_ms.clone();
        let dec_stopped_at = stopped_at.clone();

        let decoder = thread::spawn(move || {
            let mut session = Session::new(model);
            if let Some(dir) = model_dir {
                session = session.capture_for(&dir);
            }
            let mut last_partial = String::new();
            while let Ok(chunk) = pcm_rx.recv() {
                if dec_cancel.load(Ordering::Relaxed)
                    || dec_gen_counter.load(Ordering::SeqCst) != gen
                {
                    return;
                }
                session.push(&chunk);
                if let Some(p) = session.partial() {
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
            let text = session.finish();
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
                        emit(json!({"event": "log", "line": format!("voice wx: audio unavailable: {why}")}));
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
        if started_ok {
            let _ = decoder.join();
        } else {
            cancel_flag.store(true, Ordering::Relaxed);
            let _ = decoder.join();
        }
    });
}

fn spawn_sapi_recording(
    req_id: u64,
    gen: u64,
    gen_counter: Arc<AtomicU64>,
    stop_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    stopped_at: Arc<Mutex<Option<Instant>>>,
) {
    thread::spawn(move || {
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

#[allow(dead_code)]
fn _keep_duration_used() -> Duration {
    Duration::from_millis(1)
}
