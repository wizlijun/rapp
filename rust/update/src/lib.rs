//! Pure logic for rapp's online update: versions, manifest, cache and check rules.
//! Synchronous; callers run it inside `spawn_blocking`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub mod apply;
pub mod clock;
pub mod fake;
pub mod fetch;
#[cfg(unix)]
pub mod headless;
pub mod runner;
pub mod proxy;
pub mod said;
pub mod winpkg;

pub use apply::{
    adopt_legacy_previous, bundle_version, clear_marker, designated, install, previous_app, read_marker, same_signer, verify,
    verify_local, write_marker, InstallError, Marker, Verified, ASIDE, LEGACY_ASIDE, MARKER,
};
pub use fetch::{
    download, download_dated, download_with_proxy, fetch_manifest, fetch_manifest_any, fetch_manifest_any_dated,
    fetch_manifest_for, fetch_manifest_for_with_proxy,
    free_bytes, part_path, sha256_file, validate_proxy, zip_path, Failure, Stage,
};
pub use proxy::system_proxy;
pub use runner::{Out, Runner, SystemRunner};

/// The Mac app's bundle id up to the switch to the one App Store record shared with iOS.
pub const LEGACY_BUNDLE_ID: &str = "com.rapp.rapp";
/// The bundle id of the App Store record (iPhone, iPad and Mac).
pub const APP_STORE_BUNDLE_ID: &str = "com.rapphub.rapp";
pub const BUNDLE_ID: &str = APP_STORE_BUNDLE_ID;
pub const MACOS_ARM64_PLATFORM: &str = "macos-arm64";
pub const MACOS_X86_64_PLATFORM: &str = "macos-x86_64";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub const MACOS_PLATFORM: &str = MACOS_X86_64_PLATFORM;
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
pub const MACOS_PLATFORM: &str = MACOS_ARM64_PLATFORM;
pub const WINDOWS_PLATFORM: &str = "windows-x64";
/// The headless Linux ARM64 package (headless design §5). Only that package's service asks for it: `PLATFORM` and
/// `MACOS_PLATFORM` stay what they were, so the Mac app and the Omarchy build never look for it.
pub const LINUX_ARM64_HEADLESS_PLATFORM: &str = "linux-arm64-headless";
pub const WINDOWS_URL: &str = "https://github.com/wizlijun/rapp/releases/download/update-windows/latest.json";

#[cfg(windows)]
pub const DEFAULT_URL: &str = WINDOWS_URL;
#[cfg(not(windows))]
pub const DEFAULT_URL: &str = "https://github.com/wizlijun/rapp/releases/latest/download/latest.json";

/// Where the manifest is asked for, in order (reliability step 1 §5.3): the website first, which every release
/// deploys anyway, then GitHub. [`fetch_manifest_any`] goes on to the next when one is behind or cannot be reached.
#[cfg(windows)]
pub const MANIFEST_URLS: &[&str] = &["https://rapphub.com/update/windows/latest.json", WINDOWS_URL];
#[cfg(not(windows))]
pub const MANIFEST_URLS: &[&str] = &["https://rapphub.com/update/latest.json", DEFAULT_URL];

/// The longest `host` line kept from a manifest, in characters.
pub const MAX_HOST_CHARS: usize = 200;

#[cfg(windows)]
pub const PLATFORM: &str = WINDOWS_PLATFORM;
#[cfg(not(windows))]
pub const PLATFORM: &str = MACOS_PLATFORM;

pub const CHECK_EVERY_SECS: u64 = 20 * 3600;
/// On a device whose Host component is on (update-notify, SF-261214-03): the updater's timer comes this often, and
/// fetches `latest.json` when the last fetch is [`HOST_CHECK_EVERY_SECS`] old. A release is known within one timer
/// plus a fetch (`curl --max-time 30`): 270 s at most.
pub const HOST_TICK_SECS: u64 = 240;
pub const HOST_CHECK_EVERY_SECS: u64 = 230;

/// What the pkg's installer sets up that a zip upgrade cannot carry (install-level spec). Raise it
/// together with the number `scripts/pkg/postinstall` writes whenever the installer gains a step.
pub const INSTALL_LEVEL: u32 = 1;
/// Where the installer writes its level.
pub const INSTALL_LEVEL_FILE: &str = "/Library/Application Support/rapp/install-level";
/// Where to get the pkg when the running app needs it run again.
/// Where the pkg links the bundled rapp-cli. ps shows a process started through it by this path,
/// not the bundle's; it never blocks an install (cli-update §5.1: `rapp update` runs through it).
pub const CLI_LINK: &str = "/usr/local/bin/rapp";
pub const RELEASES_PAGE: &str = "https://github.com/wizlijun/rapp/releases/latest";

/// The arguments `runner::IOREG` is run with.
pub const IOREG_ARGS: [&str; 6] = ["-c", "IOHIDSystem", "-d", "4", "-k", "HIDIdleTime"];

/// The first `"HIDIdleTime" = <ns>` in ioreg's output.
pub fn parse_hid_idle(out: &str) -> Option<std::time::Duration> {
    out.lines().find_map(|l| {
        let (_, rest) = l.split_once("\"HIDIdleTime\" = ")?;
        rest.trim().parse::<u64>().ok().map(std::time::Duration::from_nanos)
    })
}

/// True when the installer that ran here is older than this build: no level file, one that is not
/// a number, or a number below [INSTALL_LEVEL].
pub fn needs_reinstall(level_file: Option<&str>) -> bool {
    level_file.and_then(|s| s.trim().parse::<u32>().ok()).is_none_or(|n| n < INSTALL_LEVEL)
}

/// `x.y.z` with an optional leading `v`. Anything else (suffixes, path characters, whitespace) is `None`.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.strip_prefix('v').unwrap_or(s);
    let mut it = s.split('.');
    let mut next = || {
        let p = it.next()?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse::<u64>().ok()
    };
    let v = (next()?, next()?, next()?);
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

/// `x.y.z` rebuilt from the parsed numbers (`v0.05.0` → `0.5.0`): the only form used in file names.
pub fn canonical_version(s: &str) -> Option<String> {
    parse_version(s).map(|(a, b, c)| format!("{a}.{b}.{c}"))
}

/// True only when both parse and `latest > current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    /// Where to download from, in order: `url` first, then the manifest's `urls` that are `https://` and not
    /// already here. All of them are the same file; [`download_with_proxy`] goes to the next when one is too slow.
    pub urls: Vec<String>,
    pub sha256: String,
    pub size: u64,
}

impl Asset {
    /// [`Asset::urls`], or just `url` when it is empty (an `Asset` built by hand).
    pub fn sources(&self) -> Vec<&str> {
        if self.urls.is_empty() {
            vec![self.url.as_str()]
        } else {
            self.urls.iter().map(String::as_str).collect()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    pub published_at: Option<String>,
    pub notes: Option<String>,
    /// What the Host should do after this upgrade, in one line (reliability step 1 §5.2). Trimmed; an empty one
    /// is none; at most [`MAX_HOST_CHARS`].
    pub host: Option<String>,
    pub asset: Asset,
}

#[derive(Deserialize)]
struct RawManifest {
    version: Option<String>,
    published_at: Option<String>,
    notes: Option<String>,
    #[serde(default)]
    host: Option<serde_json::Value>,
    #[serde(default)]
    assets: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct RawAsset {
    url: Option<String>,
    #[serde(default)]
    urls: Option<serde_json::Value>,
    sha256: Option<String>,
    size: Option<u64>,
}

fn host_line(v: Option<&serde_json::Value>) -> Option<String> {
    let h = v?.as_str()?.trim();
    (!h.is_empty()).then(|| h.chars().take(MAX_HOST_CHARS).collect::<String>().trim_end().to_string())
}

/// `url`, then the `https://` strings in `urls` not seen yet. Anything else in `urls` is dropped, not an error.
fn asset_urls(url: &str, urls: Option<&serde_json::Value>) -> Vec<String> {
    let mut out = vec![url.to_string()];
    for u in urls.and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
        if u.starts_with("https://") && !out.iter().any(|o| o == u) {
            out.push(u.to_string());
        }
    }
    out
}

/// `Ok(None)` when the manifest has no asset for `platform`.
pub fn parse_manifest_for(bytes: &[u8], platform: &str) -> Result<Option<Manifest>, String> {
    let say = |code: &str, zh: &str| said::say(code, serde_json::json!({}), zh);
    let raw: RawManifest = serde_json::from_slice(bytes).map_err(|_| say("upd_manifest_not_json", "manifest 不是有效的 JSON"))?;
    let version = raw.version.ok_or_else(|| say("upd_manifest_no_version", "manifest 缺少 version"))?;
    if parse_version(&version).is_none() {
        return Err(say("upd_manifest_bad_version", "manifest 的版本号无法解析"));
    }
    let Some(a) = raw.assets.get(platform) else { return Ok(None) };
    let a: RawAsset =
        serde_json::from_value(a.clone()).map_err(|_| say("upd_manifest_bad_asset", "manifest 的 asset 格式不对"))?;
    let url = a.url.ok_or_else(|| say("upd_manifest_no_url", "manifest 缺少 asset url"))?;
    let sha256 = a.sha256.ok_or_else(|| say("upd_manifest_no_sha", "manifest 缺少 sha256"))?;
    let size = a.size.ok_or_else(|| say("upd_manifest_no_size", "manifest 缺少 size"))?;
    if !url.starts_with("https://") {
        return Err(say("upd_manifest_not_https", "asset url 不是 https"));
    }
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(say("upd_manifest_bad_sha", "sha256 不是 64 位十六进制"));
    }
    if size == 0 {
        return Err(say("upd_manifest_zero_size", "size 不能为 0"));
    }
    let urls = asset_urls(&url, a.urls.as_ref());
    Ok(Some(Manifest {
        version,
        published_at: raw.published_at,
        notes: raw.notes,
        host: host_line(raw.host.as_ref()),
        asset: Asset { url, urls, sha256, size },
    }))
}

/// `Ok(None)` when the manifest has no asset for this platform.
pub fn parse_manifest(bytes: &[u8]) -> Result<Option<Manifest>, String> {
    parse_manifest_for(bytes, PLATFORM)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cache {
    pub latest_version: Option<String>,
    pub last_checked_at: Option<u64>,
    pub dismissed_version: Option<String>,
    /// The latest manifest's `host` line, and the version it came with (reliability step 1 §5.2): once that
    /// version runs here, the Host is told this line.
    pub host: Option<String>,
    pub host_version: Option<String>,
    /// When `latest_version` was first fetched (reliability step 1 §5.2): a Host device that has not put it in 24 hours
    /// later tells its owner. Starts again with each new `latest_version`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_seen: Option<u64>,
    /// Failed downloads and installs of `latest_version` since it was first fetched; three tell a Host device's owner.
    #[serde(skip_serializing_if = "is_zero")]
    pub fails: u32,
    /// The version the owner was told this device could not upgrade to: once a version, taken back once it is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_told: Option<String>,
    /// The row told of `failed_told` says this computer's clock is wrong (sf-clock): taken back once the clock is right.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub failed_told_clock: bool,
    /// The version the owner was told waits because automatic upgrades are off: once a version (森·太一 12-25).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_told: Option<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Cache {
    /// Keeps `m`'s `host` line with `m`'s version; a manifest without one clears it.
    pub fn note_host(&mut self, m: &Manifest) {
        self.host = m.host.clone();
        self.host_version = Some(canonical_version(&m.version).unwrap_or_else(|| m.version.clone()));
    }
}

/// Never fails: a missing or corrupt file is an empty cache.
pub fn load_cache(path: &Path) -> Cache {
    rapp_net::config::read_json::<Cache>(path).ok().flatten().unwrap_or_default()
}

pub fn save_cache(path: &Path, c: &Cache) -> std::io::Result<()> {
    rapp_net::config::write_json(path, c).map_err(|e| std::io::Error::other(e.to_string()))
}

pub fn should_check(c: &Cache, now: u64) -> bool {
    should_check_every(c, now, CHECK_EVERY_SECS)
}

/// [`should_check`] with the time between two fetches given.
pub fn should_check_every(c: &Cache, now: u64, every: u64) -> bool {
    match c.last_checked_at {
        None => true,
        Some(last) => now < last || now - last >= every,
    }
}

/// The version to offer: newer than `current` and not dismissed.
pub fn offer(c: &Cache, current: &str) -> Option<String> {
    let latest = c.latest_version.as_deref()?;
    if !is_newer(latest, current) || c.dismissed_version.as_deref() == Some(latest) {
        return None;
    }
    Some(latest.to_string())
}

/// `<x>.app` when `exe` is `<x>.app/Contents/MacOS/<name>`.
pub fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    if macos.file_name()? != "MacOS" {
        return None;
    }
    let contents = macos.parent()?;
    if contents.file_name()? != "Contents" {
        return None;
    }
    let app = contents.parent()?;
    if app.extension()? != "app" {
        return None;
    }
    Some(app.to_path_buf())
}

/// The designated requirement from `codesign -d -r-` output.
pub fn parse_dr(codesign_output: &str) -> Option<String> {
    codesign_output.lines().find_map(|l| l.split_once("designated => ").map(|(_, r)| r.trim().to_string()))
}

/// Ad-hoc signatures pin to a `cdhash`, which changes on every build.
pub fn is_cdhash_requirement(dr: &str) -> bool {
    dr.trim_start().starts_with("cdhash H\"")
}

/// GitHub asset URLs map to their release page; anything else is returned as is.
pub fn release_page(asset_url: &str) -> String {
    if let Some(rest) = asset_url.strip_prefix("https://github.com/") {
        let p: Vec<&str> = rest.split('/').collect();
        if p.len() == 6
            && p[2] == "releases"
            && p[3] == "download"
            && !p[0].is_empty()
            && !p[1].is_empty()
            && !p[4].is_empty()
        {
            return format!("https://github.com/{}/{}/releases/tag/{}", p[0], p[1], p[4]);
        }
    }
    asset_url.to_string()
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn hid_idle_parses() {
        let out = "    | |     \"HIDIdleTime\" = 103471775250\n";
        assert_eq!(super::parse_hid_idle(out), Some(std::time::Duration::from_nanos(103471775250)));
        assert_eq!(super::parse_hid_idle(""), None);
        assert_eq!(super::parse_hid_idle("\"HIDIdleTime\" = x"), None);
    }

    #[test]
    fn reinstall_until_the_level_is_reached() {
        use super::needs_reinstall;
        assert!(needs_reinstall(None));
        assert!(needs_reinstall(Some("")));
        assert!(needs_reinstall(Some("one")));
        assert!(needs_reinstall(Some("0\n")));
        assert!(!needs_reinstall(Some("1\n")));
        assert!(!needs_reinstall(Some(" 2 ")));
    }

    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn manifest(extra: &str) -> String {
        format!(
            r#"{{"version":"0.5.0","published_at":"2026-11-20T08:00:00Z","notes":"一句话说明，GUI 原样显示","extra":1,
            "assets":{{"{PLATFORM}":{{"url":"https://github.com/wizlijun/rapp/releases/download/v0.5.0/rapp-0.5.0-{PLATFORM}.zip",
            "sha256":"{SHA}","size":31457280{extra}}}}}}}"#
        )
    }

    #[test]
    fn is_newer_compares_numerically() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("v0.5.0", "0.4.1"));
        assert!(!is_newer("0.4.1", "0.4.1"));
        assert!(!is_newer("0.4.0", "0.4.1"));
    }

    #[test]
    fn bad_or_suffixed_versions_are_not_newer() {
        for v in ["0.5.0-beta", "0.5", "", "0.5.0.1", "x.y.z"] {
            assert!(!is_newer(v, "0.4.1"), "{v}");
        }
        assert!(!is_newer("0.5.0", "dev"));
    }

    #[test]
    fn canonical_version_strips_prefix_and_zeros() {
        assert_eq!(canonical_version("v0.05.0").as_deref(), Some("0.5.0"));
        assert_eq!(canonical_version("0.5.0").as_deref(), Some("0.5.0"));
        assert_eq!(canonical_version("../0.5.0"), None);
    }

    #[test]
    fn version_with_path_chars_is_rejected() {
        for v in ["../0.5.0", "0.5.0/..", "0.5.0\n"] {
            assert_eq!(parse_version(v), None, "{v:?}");
        }
    }

    #[test]
    fn manifest_full_roundtrip() {
        let m = parse_manifest(manifest("").as_bytes()).unwrap().unwrap();
        assert_eq!(m.version, "0.5.0");
        assert_eq!(m.asset.size, 31457280);
        assert_eq!(m.asset.sha256, SHA);
        assert_eq!(m.published_at.as_deref(), Some("2026-11-20T08:00:00Z"));
        assert_eq!(m.notes.as_deref(), Some("一句话说明，GUI 原样显示"));
    }

    #[test]
    fn manifest_without_platform_is_none() {
        let other = if PLATFORM == MACOS_PLATFORM { WINDOWS_PLATFORM } else { MACOS_PLATFORM };
        let j = format!(
            r#"{{"version":"0.5.0","assets":{{"{other}":{{"url":"https://x/y.zip","sha256":"{SHA}","size":1}}}}}}"#
        );
        assert_eq!(parse_manifest(j.as_bytes()), Ok(None));
    }

    #[test]
    fn windows_manifest_parses() {
        let win_only = format!(
            r#"{{"version":"0.16.3","published_at":"2026-11-26T08:00:00Z","notes":"Win 首发",
            "assets":{{"windows-x64":{{"url":"https://github.com/wizlijun/rapp/releases/download/v0.16.3/rapp-0.16.3-windows-x64.zip",
            "sha256":"{SHA}","size":42000000}}}}}}"#
        );
        let m = parse_manifest_for(win_only.as_bytes(), WINDOWS_PLATFORM).unwrap().unwrap();
        assert_eq!(m.version, "0.16.3");
        assert_eq!(m.asset.size, 42000000);
        assert_eq!(parse_manifest_for(win_only.as_bytes(), MACOS_PLATFORM), Ok(None));

        let mac_only = format!(
            r#"{{"version":"0.16.3","assets":{{"macos-arm64":{{"url":"https://x/y.zip","sha256":"{SHA}","size":1}}}}}}"#
        );
        assert_eq!(parse_manifest_for(mac_only.as_bytes(), WINDOWS_PLATFORM), Ok(None));
        assert_eq!(parse_manifest_for(mac_only.as_bytes(), MACOS_X86_64_PLATFORM), Ok(None));
        assert!(parse_manifest_for(mac_only.as_bytes(), MACOS_ARM64_PLATFORM).unwrap().is_some());

        let mac_both = format!(
            r#"{{"version":"0.16.3","assets":{{"macos-arm64":{{"url":"https://x/rapp-0.16.3-macos-arm64.zip","sha256":"{SHA}","size":1}},"macos-x86_64":{{"url":"https://x/rapp-0.16.3-macos-x86_64.zip","sha256":"{SHA}","size":2}}}}}}"#
        );
        let arm = parse_manifest_for(mac_both.as_bytes(), MACOS_ARM64_PLATFORM).unwrap().unwrap();
        let x64 = parse_manifest_for(mac_both.as_bytes(), MACOS_X86_64_PLATFORM).unwrap().unwrap();
        assert_eq!(arm.asset.size, 1);
        assert!(arm.asset.url.ends_with("macos-arm64.zip"));
        assert_eq!(x64.asset.size, 2);
        assert!(x64.asset.url.ends_with("macos-x86_64.zip"));
    }

    #[test]
    fn manifest_with_android_item_still_reads_macos() {
        let extra = format!(r#"}},"android-arm64":{{"url":"https://x/rapp-0.5.0-android-arm64.apk","sha256":"{SHA}","size":7"#);
        let m = parse_manifest(manifest(&extra).as_bytes()).unwrap().unwrap();
        assert_eq!(m.asset.size, 31457280);
        assert!(m.asset.url.ends_with(&format!("{PLATFORM}.zip")));
        let mac_and_android = format!(
            r#"{{"version":"0.5.0","assets":{{"macos-arm64":{{"url":"https://x/rapp-0.5.0-macos-arm64.zip","sha256":"{SHA}","size":31457280}},"android-arm64":{{"url":"https://x/rapp-0.5.0-android-arm64.apk","sha256":"{SHA}","size":7}}}}}}"#
        );
        let mac = parse_manifest_for(mac_and_android.as_bytes(), MACOS_ARM64_PLATFORM).unwrap().unwrap();
        assert_eq!(mac.asset.size, 31457280);
        assert!(mac.asset.url.ends_with("macos-arm64.zip"));
    }

    /// Headless design, anti-goal: the Mac app and Omarchy must not change because `latest.json` gains an item.
    #[test]
    fn a_headless_item_changes_nothing_for_the_others() {
        assert_eq!(PLATFORM, if cfg!(windows) { WINDOWS_PLATFORM } else { MACOS_PLATFORM });
        assert_ne!(PLATFORM, LINUX_ARM64_HEADLESS_PLATFORM);
        let with = format!(
            r#"{{"version":"0.15.243","assets":{{"macos-arm64":{{"url":"https://x/rapp-0.15.243-macos-arm64.zip","sha256":"{SHA}","size":5}},"android-arm64":{{"url":"https://x/a.apk","sha256":"{SHA}","size":7}},"linux-arm64-headless":{{"url":"https://x/rapp-0.15.243-linux-arm64-headless.tar.gz","sha256":"{SHA}","size":9}}}}}}"#
        );
        let mac = parse_manifest_for(with.as_bytes(), MACOS_ARM64_PLATFORM).unwrap().unwrap();
        assert_eq!((mac.asset.size, mac.asset.url.ends_with("macos-arm64.zip")), (5, true));
        let headless = parse_manifest_for(with.as_bytes(), LINUX_ARM64_HEADLESS_PLATFORM).unwrap().unwrap();
        assert_eq!(headless.asset.size, 9);
        assert_eq!(parse_manifest_for(with.as_bytes(), WINDOWS_PLATFORM), Ok(None));
        let without = format!(
            r#"{{"version":"0.15.243","assets":{{"macos-arm64":{{"url":"https://x/y.zip","sha256":"{SHA}","size":5}}}}}}"#
        );
        assert_eq!(parse_manifest_for(without.as_bytes(), LINUX_ARM64_HEADLESS_PLATFORM), Ok(None));
    }

    #[test]
    fn manifest_missing_fields_is_err() {
        let ok = manifest("");
        let cases = [
            ok.replace(r#""version":"0.5.0","#, ""),
            ok.replace(&format!(r#""sha256":"{SHA}","#), ""),
            ok.replace(r#""size":31457280"#, r#""x":0"#),
            ok.replace(SHA, &SHA[..63]),
            ok.replace("https://github.com", "http://github.com"),
            ok.replace("31457280", "0"),
            "{x".to_string(),
        ];
        for c in cases {
            assert!(parse_manifest(c.as_bytes()).is_err(), "{c}");
        }
    }

    #[test]
    fn urls_are_tried_after_url_and_old_manifests_still_parse() {
        let m = parse_manifest(manifest("").as_bytes()).unwrap().unwrap();
        assert_eq!(m.asset.urls, vec![m.asset.url.clone()], "a manifest with only url");
        let first = format!("https://github.com/wizlijun/rapp/releases/download/v0.5.0/rapp-0.5.0-{PLATFORM}.zip");
        let extra = format!(
            r#","urls":["https://mirror.example/a.zip","http://plain.example/a.zip","{first}",7,"https://two.example/a.zip","https://mirror.example/a.zip"]"#
        );
        let m = parse_manifest(manifest(&extra).as_bytes()).unwrap().unwrap();
        assert_eq!(m.asset.url, first);
        assert_eq!(m.asset.urls, vec![first.clone(), "https://mirror.example/a.zip".into(), "https://two.example/a.zip".into()]);
        // `urls` that is not a list is ignored, not an error.
        let m = parse_manifest(manifest(r#","urls":"https://x/a.zip""#).as_bytes()).unwrap().unwrap();
        assert_eq!(m.asset.urls, vec![first]);
    }

    #[test]
    fn the_host_line_is_optional() {
        let with = |host: &str| manifest("").replacen(r#"{"version""#, &format!(r#"{{"host":{host},"version""#), 1);
        assert_eq!(parse_manifest(manifest("").as_bytes()).unwrap().unwrap().host, None);
        let m = parse_manifest(with(r#""  重装巡检技能  ""#).as_bytes()).unwrap().unwrap();
        assert_eq!(m.host.as_deref(), Some("重装巡检技能"));
        for empty in [r#""""#, r#""   ""#, "5", "null"] {
            assert_eq!(parse_manifest(with(empty).as_bytes()).unwrap().unwrap().host, None, "{empty}");
        }
        let long = format!("\"{}\"", "字".repeat(300));
        let m = parse_manifest(with(&long).as_bytes()).unwrap().unwrap();
        assert_eq!(m.host.as_deref().map(|h| h.chars().count()), Some(MAX_HOST_CHARS));
    }

    #[test]
    fn the_host_line_is_kept_with_its_version() {
        let with = manifest("").replacen(r#"{"version""#, r#"{"host":"重装巡检技能","version""#, 1);
        let mut c = Cache::default();
        c.note_host(&parse_manifest(with.as_bytes()).unwrap().unwrap());
        assert_eq!((c.host.as_deref(), c.host_version.as_deref()), (Some("重装巡检技能"), Some("0.5.0")));
        c.note_host(&parse_manifest(manifest("").as_bytes()).unwrap().unwrap());
        assert_eq!((c.host.as_deref(), c.host_version.as_deref()), (None, Some("0.5.0")));
        // An old cache file has neither.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("update.json");
        std::fs::write(&p, r#"{"latest_version":"0.5.0","last_checked_at":1}"#).unwrap();
        let c = load_cache(&p);
        assert_eq!((c.latest_version.as_deref(), c.host, c.host_version), (Some("0.5.0"), None, None));
    }

    /// A Host device's bookkeeping of a version that does not go in (reliability step 1 §5.2): an old cache file has none.
    #[test]
    fn an_old_cache_has_no_failures() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("update.json");
        std::fs::write(&p, r#"{"latest_version":"0.5.0","last_checked_at":1}"#).unwrap();
        let c = load_cache(&p);
        assert_eq!((c.first_seen, c.fails, c.failed_told, c.off_told), (None, 0, None, None));
        // Nothing of it is written while there is none.
        save_cache(&p, &Cache::default()).unwrap();
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(!raw.contains("fails") && !raw.contains("first_seen") && !raw.contains("_told"), "{raw}");
    }

    #[test]
    fn the_website_is_asked_first() {
        assert_eq!(MANIFEST_URLS.len(), 2);
        assert_eq!(MANIFEST_URLS[1], DEFAULT_URL);
        let site = if cfg!(windows) { "https://rapphub.com/update/windows/latest.json" } else { "https://rapphub.com/update/latest.json" };
        assert_eq!(MANIFEST_URLS[0], site);
    }

    #[test]
    fn cache_missing_or_corrupt_checks_now() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("update.json");
        assert_eq!(load_cache(&p), Cache::default());
        assert!(should_check(&load_cache(&p), 100));
        std::fs::write(&p, "{x").unwrap();
        assert_eq!(load_cache(&p), Cache::default());
        assert!(should_check(&load_cache(&p), 100));
    }

    #[test]
    fn twenty_hour_rule() {
        let last = 1_000_000;
        let c = Cache { last_checked_at: Some(last), ..Default::default() };
        assert!(!should_check(&c, last + 20 * 3600 - 1));
        assert!(should_check(&c, last + 20 * 3600));
        assert!(should_check(&c, last - 5));
    }

    /// With a Host on the device, a release is fetched at the next timer: within 4 minutes and a fetch.
    #[test]
    fn with_a_host_the_rule_is_minutes() {
        let last = 1_000_000;
        let c = Cache { last_checked_at: Some(last), ..Default::default() };
        assert!(!should_check_every(&c, last + HOST_CHECK_EVERY_SECS - 1, HOST_CHECK_EVERY_SECS));
        assert!(should_check_every(&c, last + HOST_TICK_SECS, HOST_CHECK_EVERY_SECS), "every timer fetches");
        const { assert!(HOST_CHECK_EVERY_SECS < HOST_TICK_SECS) };
        // The longest from a release to a fetch that sees it: one timer, then curl's --max-time.
        const { assert!(HOST_TICK_SECS + 30 <= 5 * 60) };
    }

    #[test]
    fn dismissed_only_hides_that_version() {
        let mut c = Cache {
            latest_version: Some("0.5.0".into()),
            dismissed_version: Some("0.5.0".into()),
            ..Default::default()
        };
        assert_eq!(offer(&c, "0.4.1"), None);
        c.latest_version = Some("0.5.1".into());
        assert_eq!(offer(&c, "0.4.1"), Some("0.5.1".into()));
        c.latest_version = Some("0.4.1".into());
        assert_eq!(offer(&c, "0.4.1"), None);
    }

    #[test]
    fn cache_save_load_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("update.json");
        let c = Cache {
            latest_version: Some("0.5.0".into()),
            last_checked_at: Some(42),
            dismissed_version: Some("0.4.9".into()),
            host: Some("重装巡检技能".into()),
            host_version: Some("0.5.0".into()),
            first_seen: Some(40),
            fails: 2,
            failed_told: Some("0.4.9".into()),
            failed_told_clock: true,
            off_told: Some("0.4.8".into()),
        };
        save_cache(&p, &c).unwrap();
        assert_eq!(load_cache(&p), c);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        #[cfg(windows)]
        assert_eq!(rapp_net::private::acl(&p).unwrap(), rapp_net::private::private_acl().unwrap());
    }

    #[test]
    fn bundle_of_only_inside_app() {
        assert_eq!(
            bundle_of(Path::new("/Applications/rapp.app/Contents/MacOS/rapp-service")),
            Some(PathBuf::from("/Applications/rapp.app"))
        );
        assert_eq!(bundle_of(Path::new("/x/rust/target/debug/rapp-service")), None);
        assert_eq!(bundle_of(Path::new("/x/rapp/Contents/MacOS/rapp-service")), None);
    }

    #[test]
    fn parse_dr_and_cdhash() {
        let dr = parse_dr("Executable=/x\ndesignated => cdhash H\"dee3c9\"\n").unwrap();
        assert!(is_cdhash_requirement(&dr));
        let dr = parse_dr("designated => identifier \"com.rapp.rapp\" and certificate leaf[subject.CN] = \"Apple Development: a (B)\"\n")
            .unwrap();
        assert!(!is_cdhash_requirement(&dr));
        assert_eq!(parse_dr("Executable=/x\n"), None);
    }

    #[test]
    fn release_page_from_github_asset() {
        assert_eq!(
            release_page(
                "https://github.com/wizlijun/rapp/releases/download/v0.5.0/rapp-0.5.0-macos-arm64.zip"
            ),
            "https://github.com/wizlijun/rapp/releases/tag/v0.5.0"
        );
        assert_eq!(release_page("https://vps.example/rapp/x.zip"), "https://vps.example/rapp/x.zip");
    }
}
