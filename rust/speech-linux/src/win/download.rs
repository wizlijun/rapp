//! Official X-ASR speech pack download (WinHTTP via rapphub.com redirect with HTTP Range resume),
//! SHA-256 verification (BCrypt), disk space check, legacy WeChat model cleanup, and unpacking
//! (`rapp_speech_xasr::pack::unpack`).

use super::plan::{PartState, XasrPackInfo, XasrPaths};
use anyhow::{Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, URL_COMPONENTS,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
    WINHTTP_FLAG_SECURE, WINHTTP_INTERNET_SCHEME, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
    BCryptHashData, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE,
    BCRYPT_SHA256_ALGORITHM,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

#[derive(Debug, Clone)]
pub struct DownloadError {
    pub code: &'static str,
    pub detail: String,
}

impl DownloadError {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn path_wide_null(p: &Path) -> Vec<u16> {
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Cleans leftover `.tmp` unpack dir and invalid (empty or oversized) `.part` files,
/// while preserving valid partial/complete `.part` files so interrupted downloads resume cleanly.
pub fn clean_stale(paths: &XasrPaths, expected_size: u64) {
    let _ = fs::remove_dir_all(&paths.tmp);
    if paths.part.exists() && paths.part_state(expected_size) == PartState::Empty {
        let _ = fs::remove_file(&paths.part);
    }
}

/// Removes legacy WeChat model files (`local/wx-asr`, `.part`, `.tmp`) left by versions <= 0.15.147.
pub fn clean_legacy(paths: &XasrPaths) {
    for old in &paths.old {
        if old.is_dir() {
            let _ = fs::remove_dir_all(old);
        } else if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

/// Checks if the volume hosting `dir` (or its nearest existing ancestor) has at least `needed` free bytes.
pub fn has_disk_room(dir: &Path, needed: u64) -> bool {
    let mut probe = dir.to_path_buf();
    while !probe.exists() {
        let Some(parent) = probe.parent() else {
            return true;
        };
        probe = parent.to_path_buf();
    }
    let wide = path_wide_null(&probe);
    let mut free_avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free_avail),
            None,
            None,
        )
    };
    match ok {
        Ok(()) => free_avail >= needed,
        Err(_) => true,
    }
}

/// Computes lowercase hex SHA-256 of a file in 1 MiB streaming chunks via Windows BCrypt.
pub fn sha256_hex_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut alg = BCRYPT_ALG_HANDLE::default();
    unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            PCWSTR::null(),
            Default::default(),
        )
        .ok()
        .context("BCryptOpenAlgorithmProvider(SHA256)")?;
    }
    struct AlgGuard(BCRYPT_ALG_HANDLE);
    impl Drop for AlgGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = BCryptCloseAlgorithmProvider(self.0, 0);
            }
        }
    }
    let _alg_guard = AlgGuard(alg);

    let mut hash = BCRYPT_HASH_HANDLE::default();
    unsafe {
        BCryptCreateHash(alg, &mut hash, None, None, 0)
            .ok()
            .context("BCryptCreateHash(SHA256)")?;
    }
    struct HashGuard(BCRYPT_HASH_HANDLE);
    impl Drop for HashGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = BCryptDestroyHash(self.0);
            }
        }
    }
    let _hash_guard = HashGuard(hash);

    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        unsafe {
            BCryptHashData(hash, &buf[..n], 0)
                .ok()
                .context("BCryptHashData")?;
        }
    }

    let mut digest = [0u8; 32];
    unsafe {
        BCryptFinishHash(hash, &mut digest, 0)
            .ok()
            .context("BCryptFinishHash")?;
    }
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

struct WinHttpHandle(*mut core::ffi::c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn fetch_url_to_file<F>(
    url: &str,
    max_bytes: u64,
    resume_from: u64,
    dest: &Path,
    mut on_progress: F,
) -> Result<u64, DownloadError>
where
    F: FnMut(u64),
{
    let url_w = wide_null(url);
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };
    unsafe {
        WinHttpCrackUrl(&url_w[..url_w.len() - 1], 0, &mut comps)
            .map_err(|e| DownloadError::new("network", format!("WinHttpCrackUrl: {e}")))?;
    }
    host_buf.truncate(comps.dwHostNameLength as usize);
    host_buf.push(0);
    path_buf.truncate(comps.dwUrlPathLength as usize);
    path_buf.push(0);

    let agent = wide_null("rapp-speech/1.0");
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err(DownloadError::new("network", "WinHttpOpen failed"));
    }
    let session = WinHttpHandle(session);
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 30_000, 30_000, 30_000, 30_000);
    }

    let connect = unsafe { WinHttpConnect(session.0, PCWSTR(host_buf.as_ptr()), comps.nPort, 0) };
    if connect.is_null() {
        return Err(DownloadError::new("network", "WinHttpConnect failed"));
    }
    let connect = WinHttpHandle(connect);

    let method = wide_null("GET");
    let flags = if comps.nScheme == WINHTTP_INTERNET_SCHEME(2) {
        WINHTTP_FLAG_SECURE
    } else {
        WINHTTP_OPEN_REQUEST_FLAGS(0)
    };
    let request = unsafe {
        WinHttpOpenRequest(
            connect.0,
            PCWSTR(method.as_ptr()),
            PCWSTR(path_buf.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    };
    if request.is_null() {
        return Err(DownloadError::new("network", "WinHttpOpenRequest failed"));
    }
    let request = WinHttpHandle(request);

    if resume_from > 0 {
        let range_hdr: Vec<u16> = format!("Range: bytes={resume_from}-\r\n")
            .encode_utf16()
            .collect();
        unsafe {
            let _ = WinHttpAddRequestHeaders(
                request.0,
                &range_hdr,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            );
        }
    }

    unsafe {
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|e| DownloadError::new("network", format!("WinHttpSendRequest: {e}")))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| DownloadError::new("network", format!("WinHttpReceiveResponse: {e}")))?;
    }

    let mut status_code: u32 = 0;
    let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut core::ffi::c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|e| DownloadError::new("network", format!("WinHttpQueryHeaders: {e}")))?;
    }

    let resuming = resume_from > 0 && status_code == 206;
    if status_code == 416 && resume_from > 0 {
        let _ = fs::remove_file(dest);
        return Err(DownloadError::new("network", "HTTP 416 range not satisfiable"));
    }
    if status_code != 200 && !resuming {
        return Err(DownloadError::new("network", format!("HTTP {status_code}")));
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| DownloadError::new("disk", format!("create_dir_all: {e}")))?;
    }
    let mut file = if resuming {
        OpenOptions::new()
            .append(true)
            .open(dest)
            .map_err(|e| DownloadError::new("disk", format!("open part file for append: {e}")))?
    } else {
        File::create(dest)
            .map_err(|e| DownloadError::new("disk", format!("create part file: {e}")))?
    };

    let mut total_read: u64 = if resuming { resume_from } else { 0 };
    if resuming {
        on_progress(total_read);
    }
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut buf = vec![0u8; 64 * 1024];

    loop {
        let mut avail: u32 = 0;
        unsafe {
            WinHttpQueryDataAvailable(request.0, &mut avail)
                .map_err(|e| DownloadError::new("network", format!("WinHttpQueryDataAvailable: {e}")))?;
        }
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(buf.len()) as u32;
        let mut read: u32 = 0;
        unsafe {
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                to_read,
                &mut read,
            )
            .map_err(|e| DownloadError::new("network", format!("WinHttpReadData: {e}")))?;
        }
        if read == 0 {
            break;
        }
        total_read = total_read.saturating_add(read as u64);
        if total_read > max_bytes {
            return Err(DownloadError::new(
                "check",
                format!("download exceeded expected size {max_bytes}"),
            ));
        }
        file.write_all(&buf[..read as usize])
            .map_err(|e| DownloadError::new("disk", format!("write part file: {e}")))?;
        if last_emit.elapsed() >= Duration::from_millis(250) {
            last_emit = Instant::now();
            on_progress(total_read);
        }
    }
    file.flush()
        .map_err(|e| DownloadError::new("disk", format!("flush part file: {e}")))?;
    on_progress(total_read);
    Ok(total_read)
}

/// Downloads (resuming from an existing `.part` via HTTP Range when possible), verifies (size + SHA-256),
/// and unpacks/converts the official X-ASR speech pack.
pub fn download_and_unpack<FP, FU>(
    pack: &XasrPackInfo,
    attempt: u32,
    paths: &XasrPaths,
    mut on_progress: FP,
    mut on_unpacking: FU,
) -> std::result::Result<(), DownloadError>
where
    FP: FnMut(u64),
    FU: FnMut(),
{
    let part_state = paths.part_state(pack.size);
    if part_state == PartState::Empty && paths.part.exists() {
        let _ = fs::remove_file(&paths.part);
    }

    let url = pack.url_for_attempt(attempt, super::plan::on_china_time());
    let res = (|| -> std::result::Result<(), DownloadError> {
        let bytes = match part_state {
            PartState::Complete => {
                on_progress(pack.size);
                pack.size
            }
            PartState::Partial(existing) => {
                fetch_url_to_file(&url, pack.size, existing, &paths.part, &mut on_progress)?
            }
            PartState::Empty => {
                fetch_url_to_file(&url, pack.size, 0, &paths.part, &mut on_progress)?
            }
        };
        on_unpacking();
        if bytes != pack.size {
            return Err(DownloadError::new(
                "check",
                format!("downloaded {bytes} bytes, expected {}", pack.size),
            ));
        }
        let got_sha = sha256_hex_file(&paths.part)
            .map_err(|e| DownloadError::new("check", format!("sha256 failed: {e:#}")))?;
        if got_sha != pack.sha256 {
            return Err(DownloadError::new(
                "check",
                format!("SHA-256 mismatch: got {got_sha}, expected {}", pack.sha256),
            ));
        }
        rapp_speech_xasr::pack::unpack(&paths.part, &paths.model)
            .map_err(|e| DownloadError::new("unpack", format!("{e:#}")))?;
        Ok(())
    })();

    // Keep `.part` after a network hiccup so clicking 重试 resumes via HTTP Range;
    // remove `.part` once unpacked or when verification/unpacking failed.
    let keep_part = matches!(&res, Err(e) if e.code == "network");
    if !keep_part {
        let _ = fs::remove_file(&paths.part);
    }
    if res.is_err() {
        let _ = fs::remove_dir_all(&paths.tmp);
    }
    res
}

/// Verifies a local `.part` file against `pack` and unpacks it (exposed for tests).
#[cfg(test)]
fn verify_and_unpack_local(pack: &XasrPackInfo, paths: &XasrPaths) -> Result<()> {
    let meta = fs::metadata(&paths.part)?;
    if meta.len() != pack.size {
        anyhow::bail!("size mismatch: {} != {}", meta.len(), pack.size);
    }
    let sha = sha256_hex_file(&paths.part)?;
    if sha != pack.sha256 {
        return Err(anyhow::anyhow!("SHA-256 mismatch: {sha} != {}", pack.sha256));
    }
    rapp_speech_xasr::pack::unpack(&paths.part, &paths.model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_vector() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("vec.bin");
        fs::write(&f, b"hello world").unwrap();
        assert_eq!(
            sha256_hex_file(&f).unwrap(),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }

    #[test]
    fn disk_room_check_handles_nonexistent_subdir() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("a").join("b").join("x-asr");
        assert!(has_disk_room(&nested, 1024));
        assert!(!has_disk_room(&nested, u64::MAX));
    }

    #[test]
    fn verify_rejects_wrong_size_or_sha256() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = XasrPaths::from_local_dir(tmp.path());
        fs::write(&paths.part, b"abc").unwrap();
        let pack = XasrPackInfo {
            url: "https://example.com/x.tar.bz2".into(),
            size: 4,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(verify_and_unpack_local(&pack, &paths).is_err());

        let pack2 = XasrPackInfo {
            url: "https://example.com/x.tar.bz2".into(),
            size: 3,
            sha256: "0000000000000000000000000000000000000000000000000000000000000000".into(),
        };
        assert!(verify_and_unpack_local(&pack2, &paths).is_err());
    }

    #[test]
    fn clean_stale_keeps_resumable_part_and_drops_tmp_and_bad_part() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = XasrPaths::from_local_dir(tmp.path());
        fs::create_dir_all(&paths.tmp).unwrap();
        fs::write(&paths.part, b"partial").unwrap();
        clean_stale(&paths, 100);
        assert!(!paths.tmp.exists());
        assert!(paths.part.exists());

        // Oversized or empty `.part` is removed.
        fs::write(&paths.part, b"").unwrap();
        clean_stale(&paths, 100);
        assert!(!paths.part.exists());

        fs::write(&paths.part, b"toolong").unwrap();
        clean_stale(&paths, 3);
        assert!(!paths.part.exists());
    }

    #[test]
    fn clean_legacy_removes_old_wx_artifacts() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = XasrPaths::from_local_dir(tmp.path());
        fs::create_dir_all(&paths.old[0]).unwrap();
        fs::write(paths.old[0].join("a"), b"1").unwrap();
        fs::write(&paths.old[1], b"2").unwrap();
        fs::create_dir_all(&paths.old[2]).unwrap();
        clean_legacy(&paths);
        for old in &paths.old {
            assert!(!old.exists(), "{} still exists", old.display());
        }
    }
}
