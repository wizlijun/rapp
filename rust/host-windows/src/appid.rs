//! Executable path -> app id, UWP frame-host rule, and system-process exclusions (spec §6.3, §6.4, §6.8).

/// Processes the host must never ask to close via `dismissCover`.
pub const NEVER_CLOSE: &[&str] = &[
    "explorer.exe",
    "consent.exe",
    "logonui.exe",
    "lockapp.exe",
    "dwm.exe",
    "taskmgr.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
];

/// Converts a Windows (or forward-slash) executable path to its protocol app id:
/// the file name in lower case, keeping `.exe`.
pub fn app_id(exe_path: &str) -> String {
    let file = exe_path
        .rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or(exe_path);
    file.to_ascii_lowercase()
}

/// ASCII case-insensitive comparison for Windows app ids.
pub fn same_app(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Display name fallback when an executable's version resource has no `FileDescription`:
/// strips a trailing `.exe` (case-insensitive).
pub fn fallback_name(app_id: &str) -> String {
    if app_id.len() >= 4 && app_id[app_id.len() - 4..].eq_ignore_ascii_case(".exe") {
        app_id[..app_id.len() - 4].to_string()
    } else {
        app_id.to_string()
    }
}

/// True when `app_id` is the UWP frame host (`applicationframehost.exe`).
pub fn is_frame_host(app_id: &str) -> bool {
    same_app(app_id, "applicationframehost.exe")
}

/// True when `app_id` is on the never-close list.
pub fn is_never_close(id: &str) -> bool {
    NEVER_CLOSE.iter().any(|p| same_app(id, p))
}
