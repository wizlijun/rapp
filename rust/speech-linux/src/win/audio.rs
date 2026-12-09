//! WASAPI shared-mode default microphone capture -> 16 kHz mono i16 PCM + RMS loudness level.

use anyhow::{bail, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, AudioCategory_Communications, AudioClientProperties,
    IAudioCaptureClient, IAudioClient, IAudioClient2, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMOPTIONS_NONE, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_SZ,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

pub const TARGET_RATE: u32 = 16_000;
const WAVE_FORMAT_PCM: u16 = 1;
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

/// Microphone loudness 0.0..=1.0, matching macOS `SpeechPlugin.level(rms:)`.
pub fn level_from_rms(rms: f32) -> f64 {
    let db = 20.0 * (rms.max(1e-7) as f64).log10();
    ((db + 50.0) / 50.0).clamp(0.0, 1.0)
}

pub fn rms_f32(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|&v| v * v).sum();
    (sum / samples.len() as f32).sqrt()
}

fn consent_store_denied(root: HKEY, subkey_str: &str) -> bool {
    let subkey: Vec<u16> = subkey_str.encode_utf16().chain(std::iter::once(0)).collect();
    let val_name: Vec<u16> = "Value\0".encode_utf16().collect();
    let mut hkey = HKEY::default();
    let open =
        unsafe { RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), Some(0), KEY_READ, &mut hkey) };
    if open.is_err() {
        return false;
    }
    let mut typ = Default::default();
    let mut buf = [0u8; 64];
    let mut len = buf.len() as u32;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut typ),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if res.is_err() || typ != REG_SZ || len < 2 {
        return false;
    }
    let units: Vec<u16> = buf[..len as usize]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units).eq_ignore_ascii_case("Deny")
}

/// Checks Windows microphone privacy toggles (device-wide HKLM, user HKCU, and Win32 NonPackaged).
/// Returns `true` when any toggle explicitly denies microphone access.
pub fn microphone_privacy_denied() -> bool {
    const BASE: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone";
    const NON_PACKAGED: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone\\NonPackaged";
    consent_store_denied(HKEY_LOCAL_MACHINE, BASE)
        || consent_store_denied(HKEY_CURRENT_USER, BASE)
        || consent_store_denied(HKEY_CURRENT_USER, NON_PACKAGED)
}

/// Stateful linear resampler from arbitrary sample rate -> 16 kHz mono i16.
pub struct Resampler {
    in_rate: f64,
    phase: f64,
    prev: f32,
    has_prev: bool,
}

impl Resampler {
    pub fn new(in_rate: u32) -> Self {
        Self {
            in_rate: in_rate.max(1) as f64,
            phase: 0.0,
            prev: 0.0,
            has_prev: false,
        }
    }

    pub fn push(&mut self, mono: &[f32], out: &mut Vec<i16>) {
        if mono.is_empty() {
            return;
        }
        if (self.in_rate - TARGET_RATE as f64).abs() < 1.0 {
            out.reserve(mono.len());
            for &s in mono {
                out.push((s.clamp(-1.0, 1.0) * 32767.0).round() as i16);
            }
            return;
        }
        let step = self.in_rate / TARGET_RATE as f64;
        if !self.has_prev {
            self.prev = mono[0];
            self.has_prev = true;
        }
        // Index -1 refers to `self.prev`, indices 0..mono.len() refer to `mono`.
        while self.phase < mono.len() as f64 {
            let idx = self.phase.floor() as isize;
            let frac = (self.phase - idx as f64) as f32;
            let s0 = if idx < 0 {
                self.prev
            } else {
                mono[idx as usize]
            };
            let s1 = if (idx + 1) as usize >= mono.len() {
                mono[mono.len() - 1]
            } else if idx + 1 < 0 {
                self.prev
            } else {
                mono[(idx + 1) as usize]
            };
            let v = s0 + (s1 - s0) * frac;
            out.push((v.clamp(-1.0, 1.0) * 32767.0).round() as i16);
            self.phase += step;
        }
        self.phase -= mono.len() as f64;
        self.prev = mono[mono.len() - 1];
    }
}

#[derive(Clone, Copy)]
enum SampleKind {
    F32,
    I16,
    I32,
}

#[derive(Clone, Copy)]
struct FormatInfo {
    sample_rate: u32,
    channels: usize,
    kind: SampleKind,
    block_align: usize,
}

unsafe fn parse_format(ptr: *const WAVEFORMATEX) -> Result<FormatInfo> {
    let wf = &*ptr;
    let channels = wf.nChannels.max(1) as usize;
    let sample_rate = wf.nSamplesPerSec;
    let block_align = wf.nBlockAlign as usize;
    let tag = wf.wFormatTag;
    let bits = wf.wBitsPerSample;

    let kind = if tag == WAVE_FORMAT_IEEE_FLOAT as u16 && bits == 32 {
        SampleKind::F32
    } else if tag == WAVE_FORMAT_PCM && bits == 16 {
        SampleKind::I16
    } else if tag == WAVE_FORMAT_PCM && bits == 32 {
        SampleKind::I32
    } else if tag == WAVE_FORMAT_EXTENSIBLE as u16 {
        let ext = &*(ptr as *const WAVEFORMATEXTENSIBLE);
        let sub: GUID = ext.SubFormat;
        if sub == SUBTYPE_IEEE_FLOAT && bits == 32 {
            SampleKind::F32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 16 {
            SampleKind::I16
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 32 {
            SampleKind::I32
        } else {
            bail!("unsupported extensible WASAPI format: bits={bits}");
        }
    } else {
        bail!("unsupported WASAPI format: tag={tag}, bits={bits}");
    };
    if sample_rate == 0 || block_align == 0 {
        bail!("invalid WASAPI sample_rate/block_align");
    }
    Ok(FormatInfo {
        sample_rate,
        channels,
        kind,
        block_align,
    })
}

fn decode_mono(bytes: &[u8], frames: usize, fmt: FormatInfo, mono: &mut Vec<f32>) {
    mono.clear();
    mono.reserve(frames);
    let ch = fmt.channels;
    for f in 0..frames {
        let base = f * fmt.block_align;
        let mut acc = 0.0f32;
        match fmt.kind {
            SampleKind::F32 => {
                for c in 0..ch {
                    let off = base + c * 4;
                    if off + 4 <= bytes.len() {
                        acc += f32::from_le_bytes([
                            bytes[off],
                            bytes[off + 1],
                            bytes[off + 2],
                            bytes[off + 3],
                        ]);
                    }
                }
            }
            SampleKind::I16 => {
                for c in 0..ch {
                    let off = base + c * 2;
                    if off + 2 <= bytes.len() {
                        acc += i16::from_le_bytes([bytes[off], bytes[off + 1]]) as f32 / 32768.0;
                    }
                }
            }
            SampleKind::I32 => {
                for c in 0..ch {
                    let off = base + c * 4;
                    if off + 4 <= bytes.len() {
                        acc += i32::from_le_bytes([
                            bytes[off],
                            bytes[off + 1],
                            bytes[off + 2],
                            bytes[off + 3],
                        ]) as f32
                            / 2147483648.0;
                    }
                }
            }
        }
        mono.push(acc / ch as f32);
    }
}

pub enum CaptureStart {
    Ready,
    Denied,
    Unavailable(String),
}

/// Runs WASAPI capture on the calling thread until `stop_flag` becomes true.
/// When `voice_isolation` is true, prefers the Communications role and configures `AudioCategory_Communications`
/// so Windows applies Voice Clarity / noise suppression / echo cancellation on supported devices.
/// Signals `on_ready` as soon as the microphone stream starts (or fails).
pub fn run_wasapi_capture<FR, FP, FL>(
    voice_isolation: bool,
    stop_flag: Arc<AtomicBool>,
    on_ready: FR,
    mut on_pcm: FP,
    mut on_level: FL,
) where
    FR: FnOnce(CaptureStart),
    FP: FnMut(&[i16]),
    FL: FnMut(f64),
{
    if microphone_privacy_denied() {
        on_ready(CaptureStart::Denied);
        return;
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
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

    let setup = unsafe { setup_wasapi(voice_isolation) };
    let (client, capture, event, fmt) = match setup {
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

    struct EventGuard(windows::Win32::Foundation::HANDLE);
    impl Drop for EventGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let _event_guard = EventGuard(event);

    on_ready(CaptureStart::Ready);

    let mut resampler = Resampler::new(fmt.sample_rate);
    let mut mono = Vec::<f32>::new();
    let mut pcm16 = Vec::<i16>::new();
    let mut last_level = Instant::now() - Duration::from_secs(1);

    while !stop_flag.load(Ordering::Relaxed) {
        let _ = unsafe { WaitForSingleObject(event, 40) };
        loop {
            let packet_frames = match unsafe { capture.GetNextPacketSize() } {
                Ok(n) => n,
                Err(_) => break,
            };
            if packet_frames == 0 {
                break;
            }
            let mut data_ptr = std::ptr::null_mut();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            if unsafe { capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None) }
                .is_err()
            {
                break;
            }
            let frames = num_frames as usize;
            if frames > 0 {
                if (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null() {
                    mono.clear();
                    mono.resize(frames, 0.0);
                } else {
                    let slice = unsafe {
                        std::slice::from_raw_parts(data_ptr, frames * fmt.block_align)
                    };
                    decode_mono(slice, frames, fmt, &mut mono);
                }
                if last_level.elapsed() >= Duration::from_millis(50) {
                    last_level = Instant::now();
                    on_level(level_from_rms(rms_f32(&mono)));
                }
                pcm16.clear();
                resampler.push(&mono, &mut pcm16);
                if !pcm16.is_empty() {
                    on_pcm(&pcm16);
                }
            }
            let _ = unsafe { capture.ReleaseBuffer(num_frames) };
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
        }
    }

    let _ = unsafe { client.Stop() };
}

unsafe fn setup_wasapi(voice_isolation: bool) -> std::result::Result<
    (
        IAudioClient,
        IAudioCaptureClient,
        windows::Win32::Foundation::HANDLE,
        FormatInfo,
    ),
    (bool, String),
> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .map_err(|e| (false, format!("MMDeviceEnumerator: {e}")))?;
    let device = if voice_isolation {
        enumerator
            .GetDefaultAudioEndpoint(eCapture, eCommunications)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eConsole))
    } else {
        enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)
    }
    .map_err(|e| {
        let denied = e.code() == E_ACCESSDENIED;
        (denied, format!("GetDefaultAudioEndpoint: {e}"))
    })?;
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(|e| {
        let denied = e.code() == E_ACCESSDENIED;
        (denied, format!("Activate(IAudioClient): {e}"))
    })?;
    if voice_isolation {
        if let Ok(client2) = client.cast::<IAudioClient2>() {
            let props = AudioClientProperties {
                cbSize: std::mem::size_of::<AudioClientProperties>() as u32,
                bIsOffload: false.into(),
                eCategory: AudioCategory_Communications,
                Options: AUDCLNT_STREAMOPTIONS_NONE,
            };
            // Best-effort: devices without Communications APO simply continue with standard capture.
            let _ = client2.SetClientProperties(&props);
        }
    }
    let mix_ptr = client
        .GetMixFormat()
        .map_err(|e| (false, format!("GetMixFormat: {e}")))?;
    let fmt = parse_format(mix_ptr).map_err(|e| {
        CoTaskMemFree(Some(mix_ptr as *const core::ffi::c_void));
        (false, format!("{e:#}"))
    })?;
    // 20 ms buffer (200_000 in 100-ns units), matching macOS preferred IO buffer duration.
    let init_res = client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        200_000,
        0,
        mix_ptr,
        None,
    );
    CoTaskMemFree(Some(mix_ptr as *const core::ffi::c_void));
    init_res.map_err(|e| {
        let denied = e.code() == E_ACCESSDENIED;
        (denied, format!("IAudioClient::Initialize: {e}"))
    })?;

    let event = CreateEventW(None, false, false, PCWSTR::null())
        .map_err(|e| (false, format!("CreateEventW: {e}")))?;
    if let Err(e) = client.SetEventHandle(event) {
        let _ = CloseHandle(event);
        return Err((false, format!("SetEventHandle: {e}")));
    }
    let capture: IAudioCaptureClient = match client.GetService() {
        Ok(c) => c,
        Err(e) => {
            let _ = CloseHandle(event);
            return Err((false, format!("GetService(IAudioCaptureClient): {e}")));
        }
    };
    if let Err(e) = client.Start() {
        let _ = CloseHandle(event);
        return Err((e.code() == E_ACCESSDENIED, format!("IAudioClient::Start: {e}")));
    }
    Ok((client, capture, event, fmt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_48k_to_16k_produces_expected_length() {
        let mut r = Resampler::new(48_000);
        let input: Vec<f32> = (0..4800).map(|i| (i as f32 / 4800.0).sin() * 0.5).collect();
        let mut out = Vec::new();
        r.push(&input, &mut out);
        assert_eq!(out.len(), 1600);
    }

    #[test]
    fn resampler_passthrough_at_16k() {
        let mut r = Resampler::new(16_000);
        let mut out = Vec::new();
        r.push(&[0.0, 1.0, -1.0], &mut out);
        assert_eq!(out, vec![0, 32767, -32767]);
    }

    #[test]
    fn level_curve_matches_macos() {
        assert!((level_from_rms(0.0) - 0.0).abs() < 1e-6);
        assert!((level_from_rms(1.0) - 1.0).abs() < 1e-6);
        let mid = level_from_rms(0.1); // -20 dB => (-20+50)/50 = 0.6
        assert!((mid - 0.6).abs() < 1e-3);
    }
}
