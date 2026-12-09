//! Pure state-machine rules for Windows X-ASR offline speech + Windows system (SAPI 5) fallback,
//! aligned 1:1 with macOS `Sources/RappSession/SpeechXasr.swift` and `SpeechPlugin.swift`.
//!
//! Only the user starts a download (全局设置 -> 语音识别 -> 下载); a hold-to-talk press never does.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::Time::{GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION};

/// Whether a Windows time-zone key name or localized standard name is mainland China's.
/// Distinct from Taipei (`Taipei Standard Time` / `台北标准时间`).
pub fn is_china_tz_name(key: &str, standard: &str) -> bool {
    key == "China Standard Time"
        || standard == "China Standard Time"
        || standard == "中国标准时间"
}

fn wide_to_str(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Whether this Windows machine's system time zone is mainland China's (`China Standard Time`).
pub fn on_china_time() -> bool {
    let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
    let res = unsafe { GetDynamicTimeZoneInformation(&mut info) };
    if res == u32::MAX {
        return false;
    }
    let key = wide_to_str(&info.TimeZoneKeyName);
    let standard = wide_to_str(&info.StandardName);
    is_china_tz_name(&key, &standard)
}

/// Microphone voice-processing mode (`standard` or `isolation` = Windows Communications APO noise suppression).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MicMode {
    #[default]
    Standard,
    Isolation,
}

impl MicMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Isolation => "isolation",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "isolation" => Self::Isolation,
            _ => Self::Standard,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Standard => Self::Isolation,
            Self::Isolation => Self::Standard,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XasrPackInfo {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

impl XasrPackInfo {
    pub fn official() -> Self {
        Self {
            url: rapp_speech_xasr::pack::URL.to_string(),
            size: rapp_speech_xasr::pack::SIZE,
            sha256: rapp_speech_xasr::pack::SHA256.to_ascii_lowercase(),
        }
    }

    /// Where the `attempt`th try downloads from: after a failure our site starts from another source (`?n=`).
    /// `cn`: this device is on mainland China's time (`on_china_time`), so the copies there come first even behind
    /// a proxy (`?cn=1`).
    pub fn url_for_attempt(&self, attempt: u32, cn: bool) -> String {
        let mut params = Vec::with_capacity(2);
        if cn {
            params.push("cn=1".to_string());
        }
        if attempt > 0 {
            params.push(format!("n={}", attempt % 1000));
        }
        if params.is_empty() {
            return self.url.clone();
        }
        let sep = if self.url.contains('?') { '&' } else { '?' };
        format!("{}{}{}", self.url, sep, params.join("&"))
    }

    /// Free space needed before downloading: `.part` + unpacked ONNX graphs + converted ORT graphs
    /// coexist on disk (3.6x the download; matches macOS `SpeechXasr.swift` and Dart `voiceModelNote`).
    pub fn room_needed(&self) -> u64 {
        self.size.saturating_mul(4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartState {
    Empty,
    Partial(u64),
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XasrPaths {
    pub model: PathBuf,
    pub part: PathBuf,
    pub tmp: PathBuf,
    pub mic_mode: PathBuf,
    /// WeChat's model, which versions up to 0.15.147 downloaded and nothing reads any more.
    pub old: [PathBuf; 3],
}

impl XasrPaths {
    pub fn from_local_dir(local_dir: &Path) -> Self {
        Self {
            model: local_dir.join("x-asr"),
            part: local_dir.join("x-asr.part"),
            tmp: local_dir.join("x-asr.tmp"),
            mic_mode: local_dir.join("mic-mode"),
            old: [
                local_dir.join("wx-asr"),
                local_dir.join("wx-asr.part"),
                local_dir.join("wx-asr.tmp"),
            ],
        }
    }

    pub fn files_present(&self) -> bool {
        self.model.join("encoder.ort").is_file()
            && self.model.join("decoder.ort").is_file()
            && self.model.join("joiner.ort").is_file()
            && self.model.join("tokens.txt").is_file()
    }

    pub fn part_state(&self, expected_size: u64) -> PartState {
        match fs::metadata(&self.part) {
            Ok(m) if m.is_file() => {
                let len = m.len();
                if len == expected_size && expected_size > 0 {
                    PartState::Complete
                } else if len > 0 && len < expected_size {
                    PartState::Partial(len)
                } else {
                    PartState::Empty
                }
            }
            _ => PartState::Empty,
        }
    }

    pub fn load_mic_mode(&self) -> MicMode {
        fs::read_to_string(&self.mic_mode)
            .map(|s| MicMode::parse(&s))
            .unwrap_or_default()
    }

    pub fn save_mic_mode(&self, mode: MicMode) {
        if let Some(parent) = self.mic_mode.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&self.mic_mode, mode.as_str());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveEngine {
    Xasr,
    System,
}

impl ActiveEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xasr => "xasr",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundWork {
    Load,
    Download,
}

pub struct XasrPlan;

impl XasrPlan {
    /// Launch or a hold-to-talk press when the model is not yet loaded: load existing files on disk,
    /// never auto-download.
    pub fn should_load(supported: bool, loaded: bool, busy: bool, files_present: bool) -> bool {
        supported && !loaded && !busy && files_present
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelState {
    Ready,
    Missing,
    Loading,
    Unpacking,
    Unsupported,
    DiskShort,
    Downloading { received: u64, total: u64 },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XasrStatus {
    pub engine: ActiveEngine,
    pub model: ModelState,
    pub size: Option<u64>,
    pub mic_mode: MicMode,
}

impl XasrStatus {
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        supported: bool,
        loaded: bool,
        loading: bool,
        received: Option<u64>,
        unpacking: bool,
        files_present: bool,
        failure: Option<&str>,
        disk_short: bool,
        size: Option<u64>,
        mic_mode: MicMode,
    ) -> Self {
        let sys = |model: ModelState| Self {
            engine: ActiveEngine::System,
            model,
            size,
            mic_mode,
        };
        if !supported {
            return sys(ModelState::Unsupported);
        }
        if loaded {
            return Self {
                engine: ActiveEngine::Xasr,
                model: ModelState::Ready,
                size,
                mic_mode,
            };
        }
        if unpacking {
            return sys(ModelState::Unpacking);
        }
        if let Some(received) = received {
            return sys(ModelState::Downloading {
                received,
                total: size.unwrap_or(0),
            });
        }
        if loading {
            return sys(ModelState::Loading);
        }
        if let Some(code) = failure {
            return sys(ModelState::Failed(code.to_string()));
        }
        if disk_short {
            return sys(ModelState::DiskShort);
        }
        sys(if files_present {
            ModelState::Loading
        } else {
            ModelState::Missing
        })
    }

    pub fn to_channel_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("engine".into(), json!(self.engine.as_str()));
        map.insert("kind".into(), json!("xasr"));
        map.insert("mic_mode".into(), json!(self.mic_mode.as_str()));
        if let Some(size) = self.size {
            map.insert("size".into(), json!(size));
        }
        match &self.model {
            ModelState::Ready => {
                map.insert("model".into(), json!("ready"));
            }
            ModelState::Missing => {
                map.insert("model".into(), json!("missing"));
            }
            ModelState::Loading => {
                map.insert("model".into(), json!("loading"));
            }
            ModelState::Unpacking => {
                map.insert("model".into(), json!("unpacking"));
            }
            ModelState::Unsupported => {
                map.insert("model".into(), json!("unsupported"));
            }
            ModelState::DiskShort => {
                map.insert("model".into(), json!("disk_short"));
            }
            ModelState::Downloading { received, total } => {
                map.insert("model".into(), json!("downloading"));
                map.insert("received".into(), json!(received));
                map.insert("total".into(), json!(total));
            }
            ModelState::Failed(code) => {
                map.insert("model".into(), json!("failed"));
                map.insert("error".into(), json!(code));
            }
        }
        Value::Object(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_load_only_when_supported_idle_and_files_present() {
        assert!(XasrPlan::should_load(true, false, false, true));
        assert!(!XasrPlan::should_load(true, false, false, false));
        assert!(!XasrPlan::should_load(true, true, false, true));
        assert!(!XasrPlan::should_load(true, false, true, true));
        assert!(!XasrPlan::should_load(false, false, false, true));
    }

    #[test]
    fn status_matches_macos_xasr_contract() {
        let sz = Some(133_895_136);
        assert_eq!(
            XasrStatus::of(false, false, false, None, false, false, None, false, sz, MicMode::Standard).to_channel_json(),
            json!({"engine": "system", "kind": "xasr", "mic_mode": "standard", "model": "unsupported", "size": 133_895_136})
        );
        assert_eq!(
            XasrStatus::of(true, true, false, None, false, true, None, false, sz, MicMode::Isolation).to_channel_json(),
            json!({"engine": "xasr", "kind": "xasr", "mic_mode": "isolation", "model": "ready", "size": 133_895_136})
        );
        assert_eq!(
            XasrStatus::of(true, false, false, Some(4096), false, false, None, false, sz, MicMode::Standard).to_channel_json(),
            json!({"engine": "system", "kind": "xasr", "mic_mode": "standard", "model": "downloading", "received": 4096, "total": 133_895_136, "size": 133_895_136})
        );
        assert_eq!(
            XasrStatus::of(true, false, false, Some(133_895_136), true, false, None, false, sz, MicMode::Standard).to_channel_json(),
            json!({"engine": "system", "kind": "xasr", "mic_mode": "standard", "model": "unpacking", "size": 133_895_136})
        );
        assert_eq!(
            XasrStatus::of(true, false, false, None, false, false, Some("stopped"), false, sz, MicMode::Standard).to_channel_json(),
            json!({"engine": "system", "kind": "xasr", "mic_mode": "standard", "model": "failed", "error": "stopped", "size": 133_895_136})
        );
        assert_eq!(
            XasrStatus::of(true, false, false, None, false, false, None, true, sz, MicMode::Standard).to_channel_json(),
            json!({"engine": "system", "kind": "xasr", "mic_mode": "standard", "model": "disk_short", "size": 133_895_136})
        );
        assert_eq!(
            XasrStatus::of(true, false, false, None, false, false, None, false, sz, MicMode::Standard).to_channel_json(),
            json!({"engine": "system", "kind": "xasr", "mic_mode": "standard", "model": "missing", "size": 133_895_136})
        );
    }

    #[test]
    fn official_pack_info_and_retry_url_are_valid() {
        let info = XasrPackInfo::official();
        assert!(info.url.starts_with("https://rapphub.com/dl/"));
        assert!(info.size > 0);
        assert_eq!(info.sha256.len(), 64);
        assert_eq!(info.room_needed(), info.size * 4);
        assert_eq!(info.url_for_attempt(0, false), info.url);
        assert_eq!(info.url_for_attempt(0, true), format!("{}?cn=1", info.url));
        assert_eq!(info.url_for_attempt(1, false), format!("{}?n=1", info.url));
        assert_eq!(info.url_for_attempt(1, true), format!("{}?cn=1&n=1", info.url));
        assert_eq!(info.url_for_attempt(1002, true), format!("{}?cn=1&n=2", info.url));
    }

    #[test]
    fn china_tz_name_matches_mainland_only() {
        assert!(is_china_tz_name("China Standard Time", "China Standard Time"));
        assert!(is_china_tz_name("China Standard Time", "中国标准时间"));
        assert!(is_china_tz_name("", "中国标准时间"));
        assert!(!is_china_tz_name("Taipei Standard Time", "Taipei Standard Time"));
        assert!(!is_china_tz_name("Taipei Standard Time", "台北标准时间"));
        assert!(!is_china_tz_name("Tokyo Standard Time", "Tokyo Standard Time"));
        assert!(!is_china_tz_name("UTC", "Coordinated Universal Time"));
    }

    #[test]
    fn mic_mode_roundtrips_and_toggles() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = XasrPaths::from_local_dir(tmp.path());
        assert_eq!(paths.load_mic_mode(), MicMode::Standard);
        assert_eq!(MicMode::Standard.toggle(), MicMode::Isolation);
        assert_eq!(MicMode::Isolation.toggle(), MicMode::Standard);
        paths.save_mic_mode(MicMode::Isolation);
        assert_eq!(paths.load_mic_mode(), MicMode::Isolation);
        paths.save_mic_mode(MicMode::Standard);
        assert_eq!(paths.load_mic_mode(), MicMode::Standard);
    }

    #[test]
    fn part_state_distinguishes_empty_partial_and_complete() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = XasrPaths::from_local_dir(tmp.path());
        assert_eq!(paths.part_state(10), PartState::Empty);
        fs::write(&paths.part, b"").unwrap();
        assert_eq!(paths.part_state(10), PartState::Empty);
        fs::write(&paths.part, b"1234").unwrap();
        assert_eq!(paths.part_state(10), PartState::Partial(4));
        fs::write(&paths.part, b"0123456789").unwrap();
        assert_eq!(paths.part_state(10), PartState::Complete);
        fs::write(&paths.part, b"01234567890").unwrap();
        assert_eq!(paths.part_state(10), PartState::Empty);
    }

    #[test]
    fn files_present_checks_all_four_installed_files() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = XasrPaths::from_local_dir(tmp.path());
        assert!(!paths.files_present());
        std::fs::create_dir_all(&paths.model).unwrap();
        for f in ["encoder.ort", "decoder.ort", "joiner.ort"] {
            std::fs::write(paths.model.join(f), b"x").unwrap();
        }
        assert!(!paths.files_present());
        std::fs::write(paths.model.join("tokens.txt"), b"x").unwrap();
        assert!(paths.files_present());
    }
}
