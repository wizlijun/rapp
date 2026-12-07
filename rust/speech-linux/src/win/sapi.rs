//! Windows system speech recognition fallback via SAPI 5 (`SpInprocRecognizer` dictation).
//! Works offline without requiring the Windows "Online speech recognition" privacy toggle.

use super::audio::{microphone_privacy_denied, CaptureStart};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_ACCESSDENIED, HANDLE, LPARAM};
use windows::Win32::Media::Speech::{
    ISpAudio, ISpObjectToken, ISpPhrase, ISpRecoContext, ISpRecoGrammar, ISpRecoResult,
    ISpRecognizer, SpInprocRecognizer, SpMMAudioIn, SPEVENT, SPEI_END_SR_STREAM, SPEI_HYPOTHESIS,
    SPEI_RECOGNITION, SPEI_SR_AUDIO_LEVEL, SPLO_STATIC, SPRS_ACTIVE, SPRS_INACTIVE, SPRST_ACTIVE,
    SPRST_INACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::WaitForSingleObject;

const FINAL_GRACE: Duration = Duration::from_millis(900);
const SP_GETWHOLEPHRASE: u32 = u32::MAX;

fn spfei(event_id: i32) -> u64 {
    (1u64 << (event_id as u32)) | (1u64 << 34)
}

unsafe fn extract_phrase_text(lparam: isize) -> Option<String> {
    if lparam == 0 {
        return None;
    }
    let raw = lparam as *mut core::ffi::c_void;
    let result: ISpRecoResult = ISpRecoResult::from_raw_borrowed(&raw)?.clone();
    let phrase: ISpPhrase = result.cast().ok()?;
    let mut text_ptr = PWSTR::null();
    phrase
        .GetText(
            SP_GETWHOLEPHRASE,
            SP_GETWHOLEPHRASE,
            true,
            &mut text_ptr,
            None,
        )
        .ok()?;
    if text_ptr.is_null() {
        return None;
    }
    let s = text_ptr.to_string().ok();
    CoTaskMemFree(Some(text_ptr.0 as *const core::ffi::c_void));
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Runs one SAPI 5 dictation recording on the calling thread.
/// - `stop_flag`: set when user releases hold (waits up to 900 ms for trailing final recognition).
/// - `cancel_flag`: set when user cancels/interrupts (exits immediately without emitting final).
pub fn run_sapi_recording<FR, FP, FL, FF>(
    stop_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    on_ready: FR,
    mut on_partial: FP,
    mut on_level: FL,
    on_final: FF,
) where
    FR: FnOnce(CaptureStart),
    FP: FnMut(String),
    FL: FnMut(f64),
    FF: FnOnce(String),
{
    if microphone_privacy_denied() {
        on_ready(CaptureStart::Denied);
        return;
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let com_inited = hr.is_ok();
    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }
    let _com = ComGuard(com_inited);

    let setup = unsafe { setup_sapi() };
    let (recognizer, context, grammar, notify_handle) = match setup {
        Ok(v) => v,
        Err((denied, msg)) => {
            if denied {
                on_ready(CaptureStart::Denied);
            } else {
                on_ready(CaptureStart::Unavailable(msg));
            }
            return;
        }
    };

    on_ready(CaptureStart::Ready);

    let mut committed = String::new();
    let mut latest_hyp = String::new();
    let mut stopping_at: Option<Instant> = None;
    let mut last_level = Instant::now() - Duration::from_secs(1);

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            break;
        }
        if stopping_at.is_none() && stop_flag.load(Ordering::Relaxed) {
            stopping_at = Some(Instant::now());
            // Stop dictation capture; SAPI flushes any in-flight utterance via SPEI_RECOGNITION.
            let _ = unsafe { grammar.SetDictationState(SPRS_INACTIVE) };
        }
        if let Some(t) = stopping_at {
            if t.elapsed() >= FINAL_GRACE {
                break;
            }
        }

        let _ = unsafe { WaitForSingleObject(notify_handle, 40) };
        let mut ended = false;
        loop {
            let mut ev = SPEVENT::default();
            let mut fetched = 0u32;
            let got = unsafe { context.GetEvents(1, &mut ev, &mut fetched) };
            if got.is_err() || fetched == 0 {
                break;
            }
            let id = ev._bitfield & 0xFFFF;
            if id == SPEI_SR_AUDIO_LEVEL.0 {
                if stopping_at.is_none() && last_level.elapsed() >= Duration::from_millis(50) {
                    last_level = Instant::now();
                    let v = (ev.wParam.0 as f64 / 100.0).clamp(0.0, 1.0);
                    on_level(v);
                }
            } else if id == SPEI_HYPOTHESIS.0 {
                if let Some(h) = unsafe { extract_phrase_text(ev.lParam.0) } {
                    latest_hyp = h;
                    let combined = combine_text(&committed, &latest_hyp);
                    if !combined.is_empty() {
                        on_partial(combined);
                    }
                }
            } else if id == SPEI_RECOGNITION.0 {
                if let Some(r) = unsafe { extract_phrase_text(ev.lParam.0) } {
                    committed = combine_text(&committed, &r);
                    latest_hyp.clear();
                    if !committed.is_empty() {
                        on_partial(committed.clone());
                    }
                }
                if stopping_at.is_some() {
                    ended = true;
                }
            } else if id == SPEI_END_SR_STREAM.0 && stopping_at.is_some() {
                ended = true;
            }
            unsafe { clear_spevent(&mut ev) };
            if ended {
                break;
            }
        }
        if ended {
            break;
        }
    }

    let _ = unsafe { grammar.SetDictationState(SPRS_INACTIVE) };
    let _ = unsafe { recognizer.SetRecoState(SPRST_INACTIVE) };

    if !cancel_flag.load(Ordering::Relaxed) {
        let final_text = combine_text(&committed, &latest_hyp);
        on_final(final_text);
    }
}

fn combine_text(committed: &str, tail: &str) -> String {
    match (committed.is_empty(), tail.is_empty()) {
        (true, true) => String::new(),
        (false, true) => committed.to_string(),
        (true, false) => tail.to_string(),
        (false, false) => format!("{committed}{tail}"),
    }
}

unsafe fn clear_spevent(ev: &mut SPEVENT) {
    // SPEVENT._bitfield: low 16 bits = eEventId, high 16 bits = elParamType.
    // SPET_LPARAM_IS_OBJECT (4) or SPET_LPARAM_IS_UNKNOWN (5): release COM refcount.
    let lparam_type = (ev._bitfield >> 16) & 0xFFFF;
    if (lparam_type == 4 || lparam_type == 5) && ev.lParam.0 != 0 {
        let unk: windows::core::IUnknown =
            windows::core::IUnknown::from_raw(ev.lParam.0 as *mut core::ffi::c_void);
        drop(unk);
        ev.lParam = LPARAM(0);
    } else if (lparam_type == 2 || lparam_type == 3) && ev.lParam.0 != 0 {
        // SPET_LPARAM_IS_POINTER / SPET_LPARAM_IS_STRING
        CoTaskMemFree(Some(ev.lParam.0 as *const core::ffi::c_void));
        ev.lParam = LPARAM(0);
    }
}

unsafe fn setup_sapi() -> Result<(ISpRecognizer, ISpRecoContext, ISpRecoGrammar, HANDLE), (bool, String)>
{
    let recognizer: ISpRecognizer =
        CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)
            .map_err(|e| (e.code() == E_ACCESSDENIED, format!("SpInprocRecognizer: {e}")))?;

    // Bind default audio input (SpMMAudioIn).
    let audio: ISpAudio = CoCreateInstance(&SpMMAudioIn, None, CLSCTX_ALL).map_err(|e| {
        let denied = e.code() == E_ACCESSDENIED;
        (denied, format!("SpMMAudioIn: {e}"))
    })?;
    let _token: Option<ISpObjectToken> = recognizer.GetRecognizer().ok();
    recognizer.SetInput(&audio, true).map_err(|e| {
        let denied = e.code() == E_ACCESSDENIED;
        (denied, format!("ISpRecognizer::SetInput: {e}"))
    })?;

    let context: ISpRecoContext = recognizer
        .CreateRecoContext()
        .map_err(|e| (e.code() == E_ACCESSDENIED, format!("CreateRecoContext: {e}")))?;

    let interest = spfei(SPEI_HYPOTHESIS.0)
        | spfei(SPEI_RECOGNITION.0)
        | spfei(SPEI_SR_AUDIO_LEVEL.0)
        | spfei(SPEI_END_SR_STREAM.0);
    context
        .SetInterest(interest, interest)
        .map_err(|e| (false, format!("SetInterest: {e}")))?;
    context
        .SetNotifyWin32Event()
        .map_err(|e| (false, format!("SetNotifyWin32Event: {e}")))?;
    let handle = context.GetNotifyEventHandle();
    if handle.is_invalid() {
        return Err((false, "GetNotifyEventHandle returned invalid handle".into()));
    }

    let grammar: ISpRecoGrammar = context
        .CreateGrammar(1)
        .map_err(|e| (e.code() == E_ACCESSDENIED, format!("CreateGrammar: {e}")))?;
    grammar
        .LoadDictation(PCWSTR::null(), SPLO_STATIC)
        .map_err(|e| (e.code() == E_ACCESSDENIED, format!("LoadDictation: {e}")))?;
    let _ = recognizer.SetRecoState(SPRST_ACTIVE);
    grammar
        .SetDictationState(SPRS_ACTIVE)
        .map_err(|e| (e.code() == E_ACCESSDENIED, format!("SetDictationState(ACTIVE): {e}")))?;
    Ok((recognizer, context, grammar, handle))
}
