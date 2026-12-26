//! Fetching the manifest and downloading the asset into the cache, resumably.

use crate::runner::{curl, Runner};
use crate::{clock, said};
use crate::{canonical_version, is_newer, parse_manifest_for, Manifest, PLATFORM};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Download,
    Verify,
    Install,
    Restart,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Download => "download",
            Stage::Verify => "verify",
            Stage::Install => "install",
            Stage::Restart => "restart",
        }
    }
}

/// `reason` is a short fixed phrase or an exit code; never a URL, path or hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub stage: Stage,
    pub reason: String,
}

fn fail(stage: Stage, reason: impl Into<String>) -> Failure {
    Failure { stage, reason: reason.into() }
}

impl Failure {
    /// `reason`'s codes for the app (i18n spec §2.3), when it was made with [`said::say`].
    pub fn codes(&self) -> Option<Vec<said::Part>> {
        said::parts_of(&self.reason)
    }
}

/// Fixed words with their code (no blanks).
fn say(code: &str, zh: &str) -> String {
    said::say(code, json!({}), zh)
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

/// HTTP status from curl's `-f` message ("returned error: 404"), never the URL.
/// curl 8.7 reports this as exit 56, older ones as 22.
fn http_status(stderr: &str) -> Option<u16> {
    let rest = stderr.split("returned error: ").nth(1)?;
    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

fn curl_reason(o: &crate::runner::Out) -> String {
    match http_status(&o.stderr) {
        Some(n) => said::say("upd_http", json!({"status": n.to_string()}), format!("升级源返回 HTTP {n}")),
        None => said::say("upd_curl_exit", json!({"exit": o.code.to_string()}), format!("curl 退出码 {}", o.code)),
    }
}

const MAX_PROXY_LEN: usize = 2048;

/// Validates an explicit `--proxy` URL for `curl` (`http://`, `https://`, `socks5://`, `socks5h://`).
/// Rejects empty values, whitespace/control chars, leading `-`, and missing hosts so nothing can be
/// read as a curl flag or malformed URL. Errors never echo the proxy URL or credentials.
pub fn validate_proxy(raw: &str) -> Result<String, String> {
    if raw.is_empty()
        || raw.len() > MAX_PROXY_LEN
        || raw.starts_with('-')
        || raw.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(say("upd_bad_proxy", "代理地址不对"));
    }
    let Some((scheme, rest)) = raw.split_once("://") else {
        return Err(say("upd_bad_proxy", "代理地址不对"));
    };
    let scheme_lc = scheme.to_ascii_lowercase();
    if !matches!(scheme_lc.as_str(), "http" | "https" | "socks5" | "socks5h") {
        return Err(say("upd_bad_proxy", "代理地址不对"));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let hostport = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(after) = hostport.strip_prefix('[') {
        let Some((ipv6, _)) = after.split_once(']') else {
            return Err(say("upd_bad_proxy", "代理地址不对"));
        };
        ipv6
    } else {
        hostport.split_once(':').map_or(hostport, |(h, _)| h)
    };
    if host.is_empty() {
        return Err(say("upd_bad_proxy", "代理地址不对"));
    }
    Ok(format!("{scheme_lc}://{rest}"))
}

fn push_proxy_args(args: &mut Vec<String>, proxy: Option<&str>) -> Result<(), String> {
    if let Some(p) = proxy {
        let valid = validate_proxy(p)?;
        args.push("--proxy".to_string());
        args.push(valid);
    }
    Ok(())
}

/// `Ok(None)`: the manifest has no asset for this platform. Errors never carry the URL.
pub fn fetch_manifest(r: &dyn Runner, url: &str, cache_dir: &Path) -> Result<Option<Manifest>, String> {
    fetch_manifest_for(r, url, cache_dir, PLATFORM)
}

/// `Ok(None)`: the manifest has no asset for `platform`. Errors never carry the URL.
pub fn fetch_manifest_for(
    r: &dyn Runner,
    url: &str,
    cache_dir: &Path,
    platform: &str,
) -> Result<Option<Manifest>, String> {
    fetch_manifest_for_with_proxy(r, url, cache_dir, platform, None)
}

/// Like [`fetch_manifest_for`], optionally routing curl through `proxy` (`http://`, `https://`,
/// `socks5://`, or `socks5h://`). Errors never carry the URL or proxy address.
pub fn fetch_manifest_for_with_proxy(
    r: &dyn Runner,
    url: &str,
    cache_dir: &Path,
    platform: &str,
    proxy: Option<&str>,
) -> Result<Option<Manifest>, String> {
    fetch_one(r, url, cache_dir, platform, proxy).0
}

/// curl's `-D` file for a download into `out`: the response headers, read for their `Date` (sf-clock).
fn head_path(out: &Path) -> PathBuf {
    PathBuf::from(format!("{}.head", out.display()))
}

/// The `Date` of the last response in `head` (none: no judgement of the clock), and the file gone.
fn take_date(head: &Path) -> Option<u64> {
    let date = std::fs::read_to_string(head).ok().and_then(|h| clock::header_date(&h));
    let _ = std::fs::remove_file(head);
    date
}

/// One manifest, and the `Date` its server answered with, when it did.
fn fetch_one(
    r: &dyn Runner,
    url: &str,
    cache_dir: &Path,
    platform: &str,
    proxy: Option<&str>,
) -> (Result<Option<Manifest>, String>, Option<u64>) {
    let mut args: Vec<String> = ["-fsSL", "--proto-redir", "=https", "--max-time", "30", "--max-filesize", "65536"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    if let Err(e) = push_proxy_args(&mut args, proxy) {
        return (Err(e), None);
    }
    if std::fs::create_dir_all(cache_dir).is_err() {
        return (Err(say("upd_no_cache_dir", "建不了缓存目录")), None);
    }
    let tmp = cache_dir.join("latest.json.tmp");
    let head = head_path(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_file(&head);
    args.push("-D".to_string());
    args.push(s(&head));
    args.push("-o".to_string());
    args.push(s(&tmp));
    args.push(url.to_string());
    let curl_prog = curl();
    let out = r.run(&curl_prog, &args).map_err(|_| say("upd_no_curl", "无法运行 curl"));
    let bytes = match out {
        Ok(o) if o.code == 0 => std::fs::read(&tmp).map_err(|_| say("upd_manifest_unreadable", "读不到 manifest")),
        Ok(o) if http_status(&o.stderr) == Some(404) => Err(say("upd_no_latest_json", "最新的 Release 里没有 latest.json（404）")),
        Ok(o) => Err(curl_reason(&o)),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&tmp);
    let date = take_date(&head);
    (bytes.and_then(|b| parse_manifest_for(&b, platform)), date)
}

/// Asks `urls` in order (reliability step 1 §5.3, usually [`crate::MANIFEST_URLS`]). The first manifest newer
/// than `current` is used and the rest are not asked; one that is not newer (a website not deployed yet, say) is
/// kept and the next is asked. When none is newer: the newest one fetched; `Ok(None)` when the ones that answered
/// had no asset for `platform`; the last error when none answered. Errors never carry the URL.
pub fn fetch_manifest_any(
    r: &dyn Runner,
    urls: &[&str],
    cache_dir: &Path,
    platform: &str,
    proxy: Option<&str>,
    current: &str,
) -> Result<Option<Manifest>, String> {
    fetch_manifest_any_dated(r, urls, cache_dir, platform, proxy, current).map(|(m, _)| m)
}

/// [`fetch_manifest_any`], with the `Date` of the last response that carried one (sf-clock: how far this computer's
/// clock is off, from a request made anyway). None: no server said; the clock is not judged.
pub fn fetch_manifest_any_dated(
    r: &dyn Runner,
    urls: &[&str],
    cache_dir: &Path,
    platform: &str,
    proxy: Option<&str>,
    current: &str,
) -> Result<(Option<Manifest>, Option<u64>), String> {
    let mut best: Option<Manifest> = None;
    let mut answered = false;
    let mut last_err = None;
    let mut date = None;
    for url in urls {
        let (got, d) = fetch_one(r, url, cache_dir, platform, proxy);
        date = d.or(date);
        match got {
            Ok(Some(m)) if is_newer(&m.version, current) => return Ok((Some(m), date)),
            Ok(Some(m)) => {
                if best.as_ref().is_none_or(|b| is_newer(&m.version, &b.version)) {
                    best = Some(m);
                }
            }
            Ok(None) => answered = true,
            Err(e) => last_err = Some(e),
        }
    }
    match (best, last_err) {
        (Some(m), _) => Ok((Some(m), date)),
        (None, Some(e)) if !answered => Err(e),
        _ => Ok((None, date)),
    }
}

/// Available bytes on `dir`'s volume (`df -k` on Unix; `GetDiskFreeSpaceExW` on Windows `SystemRunner`).
pub fn free_bytes(r: &dyn Runner, dir: &Path) -> Option<u64> {
    r.free_bytes(dir)
}

/// File names use the canonical `x.y.z`; anything unparseable becomes `invalid`, never a path.
fn name(v: &str) -> String {
    canonical_version(v).unwrap_or_else(|| "invalid".into())
}

pub fn part_path(dir: &Path, v: &str) -> PathBuf {
    dir.join(format!("rapp-{}.zip.part", name(v)))
}

pub fn zip_path(dir: &Path, v: &str) -> PathBuf {
    dir.join(format!("rapp-{}.zip", name(v)))
}

/// Lowercase hex, read in chunks.
pub fn sha256_file(p: &Path) -> io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn sha_matches(p: &Path, want: &str) -> io::Result<bool> {
    Ok(sha256_file(p)?.eq_ignore_ascii_case(want))
}

fn len_of(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// Downloads into `<dir>/rapp-<v>.zip.part` (resuming), checks size and sha256, then renames
/// to `.zip`. The asset's sources are tried in order (reliability step 1 §5.3): one that fails, or stays under
/// 50 KB/s for 30 s (curl exit 28), hands over to the next, which goes on from the `.part`. When all fail this call
/// fails with the last one's reason; the next call starts again at the first. Returns the zip and the bytes fetched by this call. Progress is the `.part` size.
pub fn download(r: &dyn Runner, dir: &Path, m: &Manifest) -> Result<(PathBuf, u64), Failure> {
    download_with_proxy(r, dir, m, None)
}

/// Like [`download`], optionally routing curl through `proxy` (`http://`, `https://`, `socks5://`,
/// or `socks5h://`). Errors never carry the URL or proxy address.
pub fn download_with_proxy(
    r: &dyn Runner,
    dir: &Path,
    m: &Manifest,
    proxy: Option<&str>,
) -> Result<(PathBuf, u64), Failure> {
    download_dated(r, dir, m, proxy).map(|(zip, bytes, _)| (zip, bytes))
}

/// [`download_with_proxy`], with the `Date` of the last response that carried one (sf-clock); None when nothing was
/// fetched (the zip was here already) or no server said.
pub fn download_dated(
    r: &dyn Runner,
    dir: &Path,
    m: &Manifest,
    proxy: Option<&str>,
) -> Result<(PathBuf, u64, Option<u64>), Failure> {
    let d = Stage::Download;
    let valid_proxy = match proxy {
        Some(p) => Some(validate_proxy(p).map_err(|reason| fail(d, reason))?),
        None => None,
    };
    let v = canonical_version(&m.version).ok_or_else(|| fail(d, say("upd_bad_version", "版本号无法解析")))?;
    let a = &m.asset;
    std::fs::create_dir_all(dir).map_err(|_| fail(d, say("upd_no_cache_dir", "建不了缓存目录")))?;
    let zip = zip_path(dir, &v);
    if zip.exists() {
        if sha_matches(&zip, &a.sha256).unwrap_or(false) {
            return Ok((zip, 0, None));
        }
        let _ = std::fs::remove_file(&zip);
    }
    let free = free_bytes(r, dir).ok_or_else(|| fail(d, say("upd_no_free_space_info", "读不到可用空间")))?;
    if free < a.size.saturating_mul(3) {
        return Err(fail(d, say("upd_no_space", "可用空间不够")));
    }
    let part = part_path(dir, &v);
    let mut before = len_of(&part);
    let mut date = None;
    if before > a.size {
        std::fs::remove_file(&part).map_err(|_| fail(d, say("upd_old_part", "删不掉旧的下载文件")))?;
        before = 0;
    }
    if before < a.size {
        let sources = a.sources();
        let mut failed = None;
        for (i, url) in sources.iter().enumerate() {
            let o = curl_part(r, &part, url, valid_proxy.as_deref(), i + 1 == sources.len())
                .map_err(|_| fail(d, say("upd_no_curl", "无法运行 curl")))?;
            date = take_date(&head_path(&part)).or(date);
            if o.code == 0 {
                failed = None;
                break;
            }
            if o.code == 33 {
                let _ = std::fs::remove_file(&part);
            }
            failed = Some(fail(d, curl_reason(&o)));
        }
        if let Some(f) = failed {
            return Err(f);
        }
    }
    let after = len_of(&part);
    if after != a.size {
        if after > a.size {
            let _ = std::fs::remove_file(&part);
        }
        return Err(fail(d, say("upd_wrong_size", "大小不对")));
    }
    if !sha_matches(&part, &a.sha256).map_err(|_| fail(d, say("upd_download_unreadable", "读不了下载的文件")))? {
        let _ = std::fs::remove_file(&part);
        return Err(fail(d, say("upd_wrong_sha", "sha256 不对")));
    }
    std::fs::rename(&part, &zip).map_err(|_| fail(d, say("upd_rename_failed", "下载完了但改名失败")))?;
    Ok((zip, after.saturating_sub(before), date))
}

/// Under [`SLOW_BYTES_PER_SEC`] (50 KB/s) for [`SLOW_SECS`], curl gives up with exit 28 and the next source is
/// tried (reliability step 1 §5.3).
const SLOW_BYTES_PER_SEC: &str = "51200";
const SLOW_SECS: &str = "30";

/// One curl run appending `url` to `part` (`-C -`). Only the last source retries by itself; the others hand over.
fn curl_part(r: &dyn Runner, part: &Path, url: &str, proxy: Option<&str>, last: bool) -> io::Result<crate::runner::Out> {
    let mut args: Vec<String> = ["-fL", "--proto-redir", "=https"].iter().map(|a| a.to_string()).collect();
    if last {
        args.extend(["--retry".to_string(), "3".to_string()]);
    }
    args.extend(
        ["-C", "-", "--speed-limit", SLOW_BYTES_PER_SEC, "--speed-time", SLOW_SECS].iter().map(|a| a.to_string()),
    );
    if let Some(p) = proxy {
        args.push("--proxy".to_string());
        args.push(p.to_string());
    }
    let head = head_path(part);
    let _ = std::fs::remove_file(&head);
    args.push("-D".to_string());
    args.push(s(&head));
    args.push("-o".to_string());
    args.push(s(part));
    args.push(url.to_string());
    r.run(&curl(), &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{arg_after, FakeRunner};
    use crate::runner::{curl, Out, SystemRunner, DF};
    use crate::{Asset, Manifest};
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    use std::sync::Arc;

    const SAMPLE: &str = r#"{"version":"0.5.0","published_at":"2026-11-20T08:00:00Z","notes":"一句话说明，GUI 原样显示",
      "assets":{"macos-arm64":{"url":"https://github.com/wizlijun/rapp/releases/download/v0.5.0/rapp-0.5.0-macos-arm64.zip",
      "sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","size":31457280},
      "windows-x64":{"url":"https://github.com/wizlijun/rapp/releases/download/v0.5.0/rapp-0.5.0-windows-x64.zip",
      "sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","size":31457280}}}"#;
    const DF_PLENTY: &str =
        "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 1000000 50 900000 1% /\n";

    fn data() -> Vec<u8> {
        (0..5000u32).map(|i| (i * 7 % 251) as u8).collect()
    }

    fn hex(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    fn manifest(version: &str, url: &str, d: &[u8]) -> Manifest {
        Manifest {
            version: version.into(),
            published_at: None,
            notes: None,
            host: None,
            asset: Asset { url: url.into(), urls: vec![url.into()], sha256: hex(d), size: d.len() as u64 },
        }
    }

    fn manifest_from(version: &str, urls: &[&str], d: &[u8]) -> Manifest {
        let mut m = manifest(version, urls[0], d);
        m.asset.urls = urls.iter().map(|u| u.to_string()).collect();
        m
    }

    fn has(args: &[String], s: &str) -> bool {
        args.iter().any(|a| a == s)
    }

    fn curl_calls(r: &FakeRunner) -> Vec<Vec<String>> {
        let c = curl();
        r.calls().into_iter().filter(|(p, _)| p == &c).map(|(_, a)| a).collect()
    }

    /// A fake curl that appends `body` to its `-o` file, after `check` sees the args.
    fn appending_curl(body: Vec<u8>, check: impl Fn(&[String]) + Send + Sync + 'static) -> FakeRunner {
        FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), move |a| {
            check(a);
            let mut f =
                std::fs::OpenOptions::new().create(true).append(true).open(arg_after(a, "-o").unwrap()).unwrap();
            f.write_all(&body).unwrap();
            Out::ok("")
        })
    }

    /// sf-clock: the `Date` of a response the update fetched anyway comes back with the manifest and with the download;
    /// curl's `-D` file does not stay. No headers (a fake curl, a cached zip): no date, so no judgement.
    #[test]
    fn the_server_date_comes_with_the_manifest_and_the_download() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(&curl(), |a| {
            let head = "HTTP/2 302\r\ndate: Sat, 26 Dec 2026 05:59:59 GMT\r\n\r\nHTTP/2 200\r\ndate: Sat, 26 Dec 2026 06:00:00 GMT\r\n\r\n";
            std::fs::write(arg_after(a, "-D").unwrap(), head).unwrap();
            std::fs::write(arg_after(a, "-o").unwrap(), SAMPLE).unwrap();
            Out::ok("")
        });
        let urls = ["https://x/latest.json"];
        let (m, date) = fetch_manifest_any_dated(&r, &urls, d.path(), "macos-arm64", None, "0.4.0").unwrap();
        assert_eq!((m.unwrap().version.as_str(), date), ("0.5.0", Some(1_798_264_800)));
        assert!(std::fs::read_dir(d.path()).unwrap().next().is_none(), "nothing is left in the cache");
        let plain = FakeRunner::new().on(&curl(), |a| {
            std::fs::write(arg_after(a, "-o").unwrap(), SAMPLE).unwrap();
            Out::ok("")
        });
        assert_eq!(fetch_manifest_any_dated(&plain, &urls, d.path(), "macos-arm64", None, "0.4.0").unwrap().1, None);

        let body = data();
        let r = FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), move |a| {
            std::fs::write(arg_after(a, "-D").unwrap(), "HTTP/1.1 200 OK\r\nDate: Sat, 26 Dec 2026 06:00:02 GMT\r\n\r\n").unwrap();
            std::fs::write(arg_after(a, "-o").unwrap(), &body).unwrap();
            Out::ok("")
        });
        let m = manifest("0.5.0", "https://x/rapp-0.5.0.zip", &data());
        let (zip, _, date) = download_dated(&r, d.path(), &m, None).unwrap();
        assert_eq!((zip, date), (zip_path(d.path(), "0.5.0"), Some(1_798_264_802)));
        assert!(!head_path(&part_path(d.path(), "0.5.0")).exists());
        assert_eq!(download_dated(&r, d.path(), &m, None).unwrap().2, None, "the zip was here: nothing fetched");
    }

    #[test]
    fn fetch_manifest_uses_fixed_flags() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(&curl(), |a| {
            std::fs::write(arg_after(a, "-o").unwrap(), SAMPLE).unwrap();
            Out::ok("")
        });
        let m = fetch_manifest(&r, "https://x/latest.json", d.path()).unwrap().unwrap();
        assert_eq!(m.version, "0.5.0");
        let a = &curl_calls(&r)[0];
        for f in ["-fsSL", "--max-time", "30", "--max-filesize", "65536", "--proto-redir", "=https"] {
            assert!(has(a, f), "{f} missing from {a:?}");
        }
        assert_eq!(arg_after(a, "--max-time"), Some("30"));
        assert_eq!(arg_after(a, "--max-filesize"), Some("65536"));
        assert_eq!(arg_after(a, "--proto-redir"), Some("=https"));
        assert!(!has(a, "--proto"));
        assert_eq!(a.last().map(String::as_str), Some("https://x/latest.json"));
        assert!(!d.path().join("latest.json.tmp").exists());
    }

    #[test]
    fn fetch_failure_reason_has_no_url() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new()
            .on(&curl(), |_| Out::fail(22, "The requested URL returned error: 404 https://x/latest.json?token=1"));
        let e = fetch_manifest(&r, "https://x/latest.json?token=1", d.path()).unwrap_err();
        assert_eq!(e, "最新的 Release 里没有 latest.json（404）");
        assert!(!e.contains("http"));
    }

    #[test]
    fn curl_56_with_http_404_reads_as_missing_manifest() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(&curl(), |_| Out::fail(56, "curl: (56) The requested URL returned error: 404"));
        let e = fetch_manifest(&r, "https://x/latest.json", d.path()).unwrap_err();
        assert_eq!(e, "最新的 Release 里没有 latest.json（404）");
    }

    #[test]
    fn other_http_error_names_the_status_only() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(&curl(), |_| Out::fail(56, "curl: (56) The requested URL returned error: 503 https://x/"));
        let e = fetch_manifest(&r, "https://x/latest.json", d.path()).unwrap_err();
        assert_eq!(e, "升级源返回 HTTP 503");
    }

    #[test]
    fn download_http_404_names_the_status_only() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let r = FakeRunner::new()
            .on(DF, |_| Out::ok(DF_PLENTY))
            .on(&curl(), |_| Out::fail(56, "curl: (56) The requested URL returned error: 404 https://x/a.zip"));
        let f = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap_err();
        assert_eq!(f.reason, "升级源返回 HTTP 404");
    }

    #[test]
    fn manifest_version_is_canonical_in_file_names() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(part_path(d.path(), "v0.05.0"), d.path().join("rapp-0.5.0.zip.part"));
        assert_eq!(zip_path(d.path(), "v0.05.0"), d.path().join("rapp-0.5.0.zip"));
        let body = data();
        let want = d.path().join("rapp-0.5.0.zip.part");
        let r = appending_curl(body.clone(), move |a| assert_eq!(arg_after(a, "-o"), want.to_str()));
        let (zip, _) = download(&r, d.path(), &manifest("v0.05.0", "https://x/a.zip", &body)).unwrap();
        assert_eq!(zip, d.path().join("rapp-0.5.0.zip"));
    }

    #[test]
    fn bad_sha_deletes_part_and_fails() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let r = appending_curl(vec![0u8; body.len()], |_| {});
        let m = manifest("0.5.0", "https://x/a.zip", &body);
        let f = download(&r, d.path(), &m).unwrap_err();
        assert_eq!(f, Failure { stage: Stage::Download, reason: "sha256 不对".into() });
        assert!(!part_path(d.path(), "0.5.0").exists());
        assert!(!zip_path(d.path(), "0.5.0").exists());
    }

    #[test]
    fn wrong_size_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let r = appending_curl(body[..body.len() - 1].to_vec(), |_| {});
        let f = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap_err();
        assert_eq!(f, Failure { stage: Stage::Download, reason: "大小不对".into() });
        assert!(part_path(d.path(), "0.5.0").exists());
    }

    #[test]
    fn partial_part_resumes_with_c_dash() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let half = body.len() / 2;
        std::fs::write(part_path(d.path(), "0.5.0"), &body[..half]).unwrap();
        let r = appending_curl(body[half..].to_vec(), |a| {
            assert_eq!(arg_after(a, "-C"), Some("-"));
            for f in ["-fL", "--retry", "--speed-limit", "--speed-time", "--proto-redir"] {
                assert!(has(a, f), "{f} missing from {a:?}");
            }
            assert_eq!(arg_after(a, "--proto-redir"), Some("=https"));
            assert_eq!(arg_after(a, "--retry"), Some("3"));
            // Reliability step 1 §5.3: under 50 KB/s for 30 s is too slow (was 1024 B/s for 60 s).
            assert_eq!(arg_after(a, "--speed-limit"), Some("51200"));
            assert_eq!(arg_after(a, "--speed-time"), Some("30"));
            assert!(!has(a, "--proto"));
        });
        let (zip, bytes) = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap();
        assert_eq!(bytes, (body.len() - half) as u64);
        assert_eq!(zip, zip_path(d.path(), "0.5.0"));
        assert_eq!(sha256_file(&zip).unwrap(), hex(&body));
        assert!(!part_path(d.path(), "0.5.0").exists());
    }

    #[test]
    fn full_part_skips_curl() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        std::fs::write(part_path(d.path(), "0.5.0"), &body).unwrap();
        let r = appending_curl(vec![], |_| {});
        let (zip, bytes) = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap();
        assert_eq!(bytes, 0);
        assert!(zip.exists());
        assert!(curl_calls(&r).is_empty());
    }

    #[test]
    fn existing_good_zip_is_reused() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        std::fs::write(zip_path(d.path(), "0.5.0"), &body).unwrap();
        let r = appending_curl(vec![], |_| {});
        let (zip, bytes) = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap();
        assert_eq!((zip, bytes), (zip_path(d.path(), "0.5.0"), 0));
        assert!(curl_calls(&r).is_empty());
    }

    #[test]
    fn oversized_part_is_deleted() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let part = part_path(d.path(), "0.5.0");
        std::fs::write(&part, [body.as_slice(), b"extra"].concat()).unwrap();
        let p = part.clone();
        let r = appending_curl(body.clone(), move |_| assert!(!p.exists(), ".part should be gone before curl"));
        download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap();
        assert_eq!(curl_calls(&r).len(), 1);
    }

    #[test]
    fn curl_33_deletes_part() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let part = part_path(d.path(), "0.5.0");
        std::fs::write(&part, &body[..10]).unwrap();
        let r = FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), |_| Out::fail(33, "range"));
        let f = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap_err();
        assert_eq!(f, Failure { stage: Stage::Download, reason: "curl 退出码 33".into() });
        assert!(!part.exists());
    }

    #[test]
    fn other_curl_failure_keeps_part_and_hides_url() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let part = part_path(d.path(), "0.5.0");
        std::fs::write(&part, &body[..10]).unwrap();
        let r =
            FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), |_| Out::fail(28, "https://x/a.zip timed out"));
        let f = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap_err();
        assert_eq!(f.reason, "curl 退出码 28");
        assert!(part.exists());
    }

    #[test]
    fn not_enough_space_does_not_download() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let r = FakeRunner::new()
            .on(DF, |_| {
                Out::ok("Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 100 50 10 50% /")
            })
            .on(&curl(), |_| Out::ok(""));
        let f = download(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body)).unwrap_err();
        assert_eq!(f.stage, Stage::Download);
        assert!(f.reason.starts_with("可用空间不够"), "{}", f.reason);
        assert!(curl_calls(&r).is_empty());
    }

    /// Reliability step 1 §11.1 item 11: a source under 50 KB/s hands over to the next, which goes on from the
    /// `.part`; the sha256 still has to match.
    #[test]
    fn a_slow_first_source_hands_over_and_resumes() {
        let d = tempfile::tempdir().unwrap();
        let body = data();
        let half = body.len() / 2;
        let (b, h) = (body.clone(), half);
        let r = FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), move |a| {
            assert_eq!(arg_after(a, "-C"), Some("-"));
            assert_eq!(arg_after(a, "--speed-limit"), Some("51200"));
            assert_eq!(arg_after(a, "--speed-time"), Some("30"));
            let part = arg_after(a, "-o").unwrap();
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(part).unwrap();
            if a.last().unwrap() == "https://one.example/a.zip" {
                f.write_all(&b[..h]).unwrap();
                return Out::fail(28, "curl: (28) Operation too slow");
            }
            assert_eq!(std::fs::metadata(part).unwrap().len(), h as u64, "the second source goes on from the .part");
            f.write_all(&b[h..]).unwrap();
            Out::ok("")
        });
        let m = manifest_from("0.5.0", &["https://one.example/a.zip", "https://two.example/a.zip"], &body);
        let (zip, bytes) = download(&r, d.path(), &m).unwrap();
        assert_eq!(sha256_file(&zip).unwrap(), hex(&body));
        assert_eq!(bytes, body.len() as u64);
        let urls: Vec<String> = curl_calls(&r).iter().map(|a| a.last().unwrap().clone()).collect();
        assert_eq!(urls, ["https://one.example/a.zip", "https://two.example/a.zip"]);
        // Only the last source retries on its own; the others hand over.
        assert!(!has(&curl_calls(&r)[0], "--retry"));
        assert_eq!(arg_after(&curl_calls(&r)[1], "--retry"), Some("3"));

        // Both too slow: this round fails, the .part stays for the next one, which starts again at the first.
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), |a| {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(arg_after(a, "-o").unwrap()).unwrap();
            f.write_all(b"xy").unwrap();
            Out::fail(28, "curl: (28) Operation too slow https://two.example/a.zip")
        });
        let f = download(&r, d.path(), &m).unwrap_err();
        assert_eq!(f, Failure { stage: Stage::Download, reason: "curl 退出码 28".into() });
        assert_eq!(curl_calls(&r).len(), 2);
        assert_eq!(len_of(&part_path(d.path(), "0.5.0")), 4);
        download(&r, d.path(), &m).unwrap_err();
        assert_eq!(curl_calls(&r)[2].last().map(String::as_str), Some("https://one.example/a.zip"));

        // A wrong file from a later source is still caught by the sha256.
        let d = tempfile::tempdir().unwrap();
        let wrong = vec![0u8; body.len()];
        let r = FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY)).on(&curl(), move |a| {
            if a.last().unwrap() == "https://one.example/a.zip" {
                return Out::fail(7, "curl: (7) Failed to connect");
            }
            std::fs::write(arg_after(a, "-o").unwrap(), &wrong).unwrap();
            Out::ok("")
        });
        let f = download(&r, d.path(), &m).unwrap_err();
        assert_eq!(f.reason, "sha256 不对");
        assert!(!part_path(d.path(), "0.5.0").exists());
    }

    fn manifest_json(version: &str) -> String {
        format!(
            r#"{{"version":"{version}","assets":{{"{PLATFORM}":{{"url":"https://x/rapp-{version}.zip","sha256":"{}","size":1}}}}}}"#,
            "0".repeat(64)
        )
    }

    /// Plan review focus 5: a website manifest that is behind must not stop the device from seeing GitHub's.
    #[test]
    fn a_stale_first_manifest_does_not_hide_a_newer_one() {
        const SITE: &str = "https://site.example/update/latest.json";
        const GH: &str = "https://gh.example/latest.json";
        // `None`: the source cannot be reached; `Some("")`: a manifest without this platform.
        let runner = |site: Option<&'static str>, gh: Option<&'static str>| {
            FakeRunner::new().on(&curl(), move |a| {
                let v = if a.last().unwrap() == SITE { site } else { gh };
                match v {
                    None => Out::fail(7, "curl: (7) Failed to connect"),
                    Some("") => {
                        std::fs::write(arg_after(a, "-o").unwrap(), r#"{"version":"9.9.9","assets":{}}"#).unwrap();
                        Out::ok("")
                    }
                    Some(v) => {
                        std::fs::write(arg_after(a, "-o").unwrap(), manifest_json(v)).unwrap();
                        Out::ok("")
                    }
                }
            })
        };
        let d = tempfile::tempdir().unwrap();
        let ask = |r: &FakeRunner| {
            fetch_manifest_any(r, &[SITE, GH], d.path(), PLATFORM, None, "0.5.0").map(|m| m.map(|m| m.version))
        };
        let asked = |r: &FakeRunner| curl_calls(r).iter().map(|a| a.last().unwrap().clone()).collect::<Vec<_>>();

        let r = runner(Some("0.5.0"), Some("0.6.0"));
        assert_eq!(ask(&r), Ok(Some("0.6.0".into())), "the website has this version, GitHub a newer one");
        assert_eq!(asked(&r), [SITE, GH]);

        let r = runner(None, Some("0.6.0"));
        assert_eq!(ask(&r), Ok(Some("0.6.0".into())), "the website cannot be reached");

        let r = runner(Some("0.7.0"), Some("0.6.0"));
        assert_eq!(ask(&r), Ok(Some("0.7.0".into())), "the website is newer");
        assert_eq!(asked(&r), [SITE], "GitHub is not asked");

        let r = runner(Some("0.5.0"), Some("0.4.0"));
        assert_eq!(ask(&r), Ok(Some("0.5.0".into())), "nothing newer: the newest one seen");

        let r = runner(Some("0.5.0"), None);
        assert_eq!(ask(&r), Ok(Some("0.5.0".into())), "GitHub cannot be reached: what the website said");

        let r = runner(Some(""), Some("0.6.0"));
        assert_eq!(ask(&r), Ok(Some("0.6.0".into())), "the website has nothing for this platform");

        let r = runner(Some(""), None);
        assert_eq!(ask(&r), Ok(None), "no asset for this platform is not an error");

        let r = FakeRunner::new().on(&curl(), |a| {
            if a.last().unwrap() == SITE {
                Out::fail(7, "curl: (7) Failed to connect")
            } else {
                Out::fail(56, "curl: (56) The requested URL returned error: 503")
            }
        });
        assert_eq!(ask(&r), Err("升级源返回 HTTP 503".into()), "all failed: the last error");
    }

    #[test]
    fn free_bytes_reads_available_column() {
        let d = tempfile::tempdir().unwrap();
        let r = FakeRunner::new().on(DF, |_| Out::ok(DF_PLENTY));
        assert_eq!(free_bytes(&r, d.path()), Some(900000 * 1024));
        assert_eq!(free_bytes(&FakeRunner::new().on(DF, |_| Out::fail(1, "")), d.path()), None);
        assert_eq!(free_bytes(&FakeRunner::new(), d.path()), None);
    }

    #[test]
    fn stage_names() {
        let s: Vec<&str> =
            [Stage::Download, Stage::Verify, Stage::Install, Stage::Restart].iter().map(|s| s.as_str()).collect();
        assert_eq!(s, ["download", "verify", "install", "restart"]);
    }

    /// Serves `body` on 127.0.0.1, honouring `Range: bytes=N-`; reports each Range header it saw.
    fn serve(body: Vec<u8>) -> (u16, std::sync::mpsc::Receiver<Option<String>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let body = Arc::new(body);
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { return };
                let mut req = Vec::new();
                let mut b = [0u8; 1024];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => req.extend_from_slice(&b[..n]),
                    }
                }
                let req = String::from_utf8_lossy(&req).into_owned();
                let range = req
                    .lines()
                    .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("range")))
                    .map(|(_, v)| v.trim().to_string());
                let start = range
                    .as_deref()
                    .and_then(|r| r.strip_prefix("bytes="))
                    .and_then(|r| r.strip_suffix('-'))
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(0);
                let _ = tx.send(range);
                let rest = &body[start.min(body.len())..];
                let head = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                        rest.len(),
                        start,
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", rest.len())
                };
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(rest);
            }
        });
        (port, rx)
    }

    #[test]
    fn real_curl_resumes_from_local_server() {
        let curl_prog = curl();
        if !Path::new(&curl_prog).exists() {
            eprintln!("skip: {curl_prog} not found");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let body: Vec<u8> = (0..4000u32).map(|i| (i * 13 % 256) as u8).collect();
        std::fs::write(part_path(d.path(), "0.5.0"), &body[..1000]).unwrap();
        let (port, rx) = serve(body.clone());
        let m = manifest("0.5.0", &format!("http://127.0.0.1:{port}/a.zip"), &body);
        struct DirectLocalhost;
        impl Runner for DirectLocalhost {
            fn run(&self, prog: &str, args: &[String]) -> io::Result<Out> {
                let mut a = vec!["--noproxy".to_string(), "127.0.0.1".to_string()];
                a.extend_from_slice(args);
                SystemRunner.run(prog, &a)
            }
            fn free_bytes(&self, dir: &Path) -> Option<u64> {
                SystemRunner.free_bytes(dir)
            }
        }
        let (zip, bytes) = download(&DirectLocalhost, d.path(), &m).unwrap();
        assert_eq!(bytes, 3000);
        assert_eq!(sha256_file(&zip).unwrap(), hex(&body));
        let range = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_eq!(range.as_deref(), Some("bytes=1000-"));
    }

    #[test]
    fn validate_proxy_accepts_http_and_socks5() {
        for (raw, want) in [
            ("http://127.0.0.1:7890", "http://127.0.0.1:7890"),
            ("https://proxy.example:8443", "https://proxy.example:8443"),
            ("socks5://127.0.0.1:1080", "socks5://127.0.0.1:1080"),
            ("socks5h://user:pass@127.0.0.1:1080", "socks5h://user:pass@127.0.0.1:1080"),
            ("SOCKS5://[::1]:1080", "socks5://[::1]:1080"),
            ("HTTP://localhost:8080", "http://localhost:8080"),
        ] {
            assert_eq!(validate_proxy(raw).unwrap(), want, "{raw}");
        }
        for bad in [
            "",
            "-x",
            "127.0.0.1:1080",
            "ftp://127.0.0.1:21",
            "socks4://127.0.0.1:1080",
            "http://",
            "socks5://:1080",
            "http://user@",
            "http://[::1",
            "http://127.0.0.1:1080 bad",
            "http://127.0.0.1:1080\n",
        ] {
            let err = validate_proxy(bad).unwrap_err();
            assert_eq!(err, "代理地址不对", "{bad:?}");
        }
    }

    #[test]
    fn fetch_and_download_forward_proxy_to_curl() {
        let d = tempfile::tempdir().unwrap();
        for proxy in ["http://127.0.0.1:7890", "socks5://127.0.0.1:1080", "socks5h://127.0.0.1:1080"] {
            let r = FakeRunner::new().on(&curl(), |a| {
                std::fs::write(arg_after(a, "-o").unwrap(), SAMPLE).unwrap();
                Out::ok("")
            });
            let m = fetch_manifest_for_with_proxy(&r, "https://x/latest.json", d.path(), PLATFORM, Some(proxy))
                .unwrap()
                .unwrap();
            assert_eq!(m.version, "0.5.0");
            assert_eq!(arg_after(&curl_calls(&r)[0], "--proxy"), Some(proxy));

            let body = data();
            let dir = tempfile::tempdir().unwrap();
            let want = proxy.to_string();
            let r = appending_curl(body.clone(), move |a| {
                assert_eq!(arg_after(a, "--proxy"), Some(want.as_str()));
            });
            download_with_proxy(&r, dir.path(), &manifest("0.5.0", "https://x/a.zip", &body), Some(proxy)).unwrap();
        }

        let r = FakeRunner::new().on(&curl(), |_| Out::ok(""));
        assert_eq!(
            fetch_manifest_for_with_proxy(&r, "https://x/latest.json", d.path(), PLATFORM, Some("ftp://127.0.0.1:21"))
                .unwrap_err(),
            "代理地址不对"
        );
        assert!(curl_calls(&r).is_empty());

        let body = data();
        let err = download_with_proxy(&r, d.path(), &manifest("0.5.0", "https://x/a.zip", &body), Some("--bad"))
            .unwrap_err();
        assert_eq!(err, Failure { stage: Stage::Download, reason: "代理地址不对".into() });
        assert!(curl_calls(&r).is_empty());
    }
}
