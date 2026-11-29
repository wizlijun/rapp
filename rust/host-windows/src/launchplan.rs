//! App launch lookup order and app-id validation (spec §6.4).

/// Sources searched when locating an executable by app id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    AppPaths,
    StartMenu,
    Path,
}

/// Returns the lookup sources in spec §6.4 order: App Paths, Start Menu, PATH.
pub fn sources() -> [Source; 3] {
    [Source::AppPaths, Source::StartMenu, Source::Path]
}

/// Validates an app id before searching or launching:
/// ends with `.exe` (case-insensitive), has a non-empty stem, no path separators, no `..`, ≤ 260 chars.
pub fn valid_app_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 260 {
        return false;
    }
    if id.len() <= 4 || !id[id.len() - 4..].eq_ignore_ascii_case(".exe") {
        return false;
    }
    if id.contains("..") {
        return false;
    }
    if id.chars().any(|c| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) {
        return false;
    }
    true
}
