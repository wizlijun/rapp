//! Pure state-machine rules for Windows WeChat offline ASR + Windows system fallback,
//! aligned 1:1 with macOS `Sources/RappSession/SpeechWx.swift`.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WxPackInfo {
    pub url: String,
    pub size: u64,
    pub md5: String,
}

impl WxPackInfo {
    pub fn official() -> Self {
        Self {
            url: rapp_speech_wx::pack::URL.to_string(),
            size: rapp_speech_wx::pack::SIZE,
            md5: rapp_speech_wx::pack::MD5.to_ascii_lowercase(),
        }
    }

    /// Free space needed before downloading: `.part` + inner zip + unpacked model coexist on disk.
    pub fn room_needed(&self) -> u64 {
        self.size.saturating_mul(3)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WxPaths {
    pub model: PathBuf,
    pub part: PathBuf,
    pub tmp: PathBuf,
}

impl WxPaths {
    pub fn from_local_dir(local_dir: &Path) -> Self {
        Self {
            model: local_dir.join("wx-asr"),
            part: local_dir.join("wx-asr.part"),
            tmp: local_dir.join("wx-asr.tmp"),
        }
    }

    pub fn files_present(&self) -> bool {
        self.model.is_dir()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveEngine {
    Wx,
    System,
}

impl ActiveEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wx => "wx",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundWork {
    None,
    Load,
    Download,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PressPlan {
    pub engine: ActiveEngine,
    pub work: BackgroundWork,
}

pub struct WxPlan;

impl WxPlan {
    /// On launch (`engine` call): load existing model files; never auto-download until first press or explicit click.
    pub fn launch(supported: bool, loaded: bool, busy: bool, files_present: bool) -> BackgroundWork {
        if supported && !loaded && !busy && files_present {
            BackgroundWork::Load
        } else {
            BackgroundWork::None
        }
    }

    /// On hold-to-talk press: use `wx` once loaded, otherwise fall back to Windows system recognizer
    /// while starting at most one background load/download job.
    pub fn press<F: FnOnce() -> bool>(
        supported: bool,
        loaded: bool,
        busy: bool,
        files_present: bool,
        room: F,
    ) -> PressPlan {
        if !supported {
            return PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::None,
            };
        }
        if loaded {
            return PressPlan {
                engine: ActiveEngine::Wx,
                work: BackgroundWork::None,
            };
        }
        if busy {
            return PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::None,
            };
        }
        if files_present {
            return PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::Load,
            };
        }
        PressPlan {
            engine: ActiveEngine::System,
            work: if room() {
                BackgroundWork::Download
            } else {
                BackgroundWork::None
            },
        }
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
pub struct WxStatus {
    pub engine: ActiveEngine,
    pub model: ModelState,
    pub size: Option<u64>,
}

impl WxStatus {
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
    ) -> Self {
        let sys = |model: ModelState| Self {
            engine: ActiveEngine::System,
            model,
            size,
        };
        if !supported {
            return sys(ModelState::Unsupported);
        }
        if loaded {
            return Self {
                engine: ActiveEngine::Wx,
                model: ModelState::Ready,
                size,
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
    fn launch_loads_only_existing_files_and_never_downloads() {
        assert_eq!(WxPlan::launch(true, false, false, true), BackgroundWork::Load);
        assert_eq!(WxPlan::launch(true, false, false, false), BackgroundWork::None);
        assert_eq!(WxPlan::launch(true, true, false, true), BackgroundWork::None);
        assert_eq!(WxPlan::launch(true, false, true, true), BackgroundWork::None);
        assert_eq!(WxPlan::launch(false, false, false, true), BackgroundWork::None);
    }

    #[test]
    fn press_selects_wx_when_loaded_and_system_otherwise() {
        let mut room_called = false;
        let p = WxPlan::press(true, true, false, true, || {
            room_called = true;
            true
        });
        assert_eq!(
            p,
            PressPlan {
                engine: ActiveEngine::Wx,
                work: BackgroundWork::None
            }
        );
        assert!(!room_called);

        let p = WxPlan::press(true, false, false, false, || {
            room_called = true;
            true
        });
        assert_eq!(
            p,
            PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::Download
            }
        );
        assert!(room_called);

        let p = WxPlan::press(true, false, false, false, || false);
        assert_eq!(
            p,
            PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::None
            }
        );

        let p = WxPlan::press(true, false, false, true, || panic!("room must not be checked"));
        assert_eq!(
            p,
            PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::Load
            }
        );

        let p = WxPlan::press(false, false, false, false, || panic!("room must not be checked"));
        assert_eq!(
            p,
            PressPlan {
                engine: ActiveEngine::System,
                work: BackgroundWork::None
            }
        );
    }

    #[test]
    fn status_matches_macos_contract() {
        let sz = Some(102_920_639);
        assert_eq!(
            WxStatus::of(false, false, false, None, false, false, None, false, sz).to_channel_json(),
            json!({"engine": "system", "model": "unsupported", "size": 102_920_639})
        );
        assert_eq!(
            WxStatus::of(true, true, false, None, false, true, None, false, sz).to_channel_json(),
            json!({"engine": "wx", "model": "ready", "size": 102_920_639})
        );
        assert_eq!(
            WxStatus::of(true, false, false, Some(4096), false, false, None, false, sz).to_channel_json(),
            json!({"engine": "system", "model": "downloading", "received": 4096, "total": 102_920_639, "size": 102_920_639})
        );
        assert_eq!(
            WxStatus::of(true, false, false, Some(102_920_639), true, false, None, false, sz).to_channel_json(),
            json!({"engine": "system", "model": "unpacking", "size": 102_920_639})
        );
        assert_eq!(
            WxStatus::of(true, false, false, None, false, false, Some("network"), false, sz).to_channel_json(),
            json!({"engine": "system", "model": "failed", "error": "network", "size": 102_920_639})
        );
        assert_eq!(
            WxStatus::of(true, false, false, None, false, false, None, true, sz).to_channel_json(),
            json!({"engine": "system", "model": "disk_short", "size": 102_920_639})
        );
        assert_eq!(
            WxStatus::of(true, false, false, None, false, false, None, false, sz).to_channel_json(),
            json!({"engine": "system", "model": "missing", "size": 102_920_639})
        );
    }

    #[test]
    fn official_pack_info_is_valid() {
        let info = WxPackInfo::official();
        assert!(info.url.starts_with("https://"));
        assert!(info.size > 0);
        assert_eq!(info.md5.len(), 32);
        assert_eq!(info.room_needed(), info.size * 3);
    }
}
