//! Windows preview converter: native WIC (Windows Imaging Component) for images and `ffmpeg` (when installed) for videos.

use super::preview::{scaled, Convert};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::core::{Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::VARIANT;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetThreadPriority, SetThreadPriority, BELOW_NORMAL_PRIORITY_CLASS,
    CREATE_NO_WINDOW, THREAD_PRIORITY_BELOW_NORMAL,
};

const THREAD_PRIORITY_ERROR_RETURN: i32 = i32::MAX;

pub struct WinConvert;

struct ComGuard(bool);

impl ComGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self(false))
        } else {
            Err(format!("CoInitializeEx: {hr}"))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

struct LowPriorityGuard(Option<i32>);

impl LowPriorityGuard {
    fn enter() -> Self {
        let h = unsafe { GetCurrentThread() };
        let prev = unsafe { GetThreadPriority(h) };
        if prev != THREAD_PRIORITY_ERROR_RETURN
            && unsafe { SetThreadPriority(h, THREAD_PRIORITY_BELOW_NORMAL) } != 0
        {
            Self(Some(prev))
        } else {
            Self(None)
        }
    }
}

impl Drop for LowPriorityGuard {
    fn drop(&mut self) {
        if let Some(prev) = self.0 {
            let h = unsafe { GetCurrentThread() };
            let _ = unsafe { SetThreadPriority(h, prev) };
        }
    }
}

fn wic_factory() -> Result<IWICImagingFactory, String> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| format!("WIC factory: {e}"))
}

impl Convert for WinConvert {
    fn image_size(&self, src: &Path) -> Result<(u32, u32), String> {
        let _com = ComGuard::init()?;
        let factory = wic_factory()?;
        let src_w = HSTRING::from(src);
        let decoder = unsafe {
            factory.CreateDecoderFromFilename(
                &src_w,
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
        }
        .map_err(|e| format!("WIC decode: {e}"))?;
        let frame = unsafe { decoder.GetFrame(0) }.map_err(|e| format!("WIC frame: {e}"))?;
        let (mut w, mut h) = (0u32, 0u32);
        unsafe { frame.GetSize(&mut w, &mut h) }.map_err(|e| format!("WIC size: {e}"))?;
        if w == 0 || h == 0 {
            return Err("no size".into());
        }
        Ok((w, h))
    }

    fn image(&self, src: &Path, dst: &Path, longest: Option<u32>, until: Instant) -> Result<(), String> {
        if Instant::now() >= until {
            return Err("too long".into());
        }
        let _prio = LowPriorityGuard::enter();
        let _com = ComGuard::init()?;
        let factory = wic_factory()?;

        let src_w = HSTRING::from(src);
        let decoder = unsafe {
            factory.CreateDecoderFromFilename(
                &src_w,
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
        }
        .map_err(|e| format!("WIC decode: {e}"))?;
        let frame = unsafe { decoder.GetFrame(0) }.map_err(|e| format!("WIC frame: {e}"))?;
        let (mut w, mut h) = (0u32, 0u32);
        unsafe { frame.GetSize(&mut w, &mut h) }.map_err(|e| format!("WIC size: {e}"))?;
        if w == 0 || h == 0 {
            return Err("no size".into());
        }

        let (nw, nh) = longest.map_or((w, h), |z| scaled(w, h, z));
        let mut source: IWICBitmapSource = frame.cast().map_err(|e| format!("WIC cast: {e}"))?;
        if (nw, nh) != (w, h) {
            let scaler = unsafe { factory.CreateBitmapScaler() }.map_err(|e| format!("WIC scaler: {e}"))?;
            unsafe { scaler.Initialize(&source, nw, nh, WICBitmapInterpolationModeFant) }
                .map_err(|e| format!("WIC scale init: {e}"))?;
            source = scaler.cast().map_err(|e| format!("WIC scaler cast: {e}"))?;
        }
        let conv = unsafe { factory.CreateFormatConverter() }.map_err(|e| format!("WIC conv: {e}"))?;
        unsafe {
            conv.Initialize(
                &source,
                &GUID_WICPixelFormat24bppBGR,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
        }
        .map_err(|e| format!("WIC conv init: {e}"))?;
        let source: IWICBitmapSource = conv.cast().map_err(|e| format!("WIC conv cast: {e}"))?;

        let stream = unsafe { factory.CreateStream() }.map_err(|e| format!("WIC stream: {e}"))?;
        let dst_w = HSTRING::from(dst);
        unsafe { stream.InitializeFromFilename(&dst_w, GENERIC_WRITE.0) }
            .map_err(|e| format!("WIC stream open: {e}"))?;
        let encoder = unsafe { factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()) }
            .map_err(|e| format!("WIC encoder: {e}"))?;
        unsafe { encoder.Initialize(&stream, WICBitmapEncoderNoCache) }
            .map_err(|e| format!("WIC encoder init: {e}"))?;

        let mut frame_enc = None;
        let mut props = None;
        unsafe { encoder.CreateNewFrame(&mut frame_enc, &mut props) }
            .map_err(|e| format!("WIC new frame: {e}"))?;
        let frame_enc = frame_enc.ok_or_else(|| "WIC missing frame encoder".to_string())?;
        if let Some(bag) = &props {
            let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let opt = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            let val = VARIANT::from(0.85_f32);
            let _ = unsafe { bag.Write(1, &opt, &val) };
        }
        unsafe { frame_enc.Initialize(props.as_ref()) }.map_err(|e| format!("WIC frame init: {e}"))?;
        unsafe { frame_enc.SetSize(nw, nh) }.map_err(|e| format!("WIC set size: {e}"))?;
        unsafe { frame_enc.WriteSource(&source, std::ptr::null()) }
            .map_err(|e| format!("WIC write: {e}"))?;
        unsafe { frame_enc.Commit() }.map_err(|e| format!("WIC frame commit: {e}"))?;
        unsafe { encoder.Commit() }.map_err(|e| format!("WIC encoder commit: {e}"))?;
        Ok(())
    }

    fn video(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String> {
        let mut cmd = Command::new("ffmpeg");
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
            .args([
                "-nostdin",
                "-y",
                "-v",
                "info",
                "-i",
            ])
            .arg(src)
            .args([
                "-vf",
                "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                "24",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-progress",
                "pipe:1",
            ])
            .arg(dst)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| e.kind().to_string())?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let total_us = AtomicU64::new(0);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                if let Some(err) = stderr {
                    read_lines(err, |line| {
                        if total_us.load(Ordering::Relaxed) == 0 {
                            if let Some(us) = ffmpeg_duration_us(line) {
                                total_us.store(us, Ordering::Relaxed);
                            }
                        }
                    });
                }
            });
            scope.spawn(|| {
                if let Some(out) = stdout {
                    read_lines(out, |line| {
                        let total = total_us.load(Ordering::Relaxed);
                        if let Some(p) = ffmpeg_progress_pct(line, total) {
                            pct(p);
                        }
                    });
                }
            });
            let ended = loop {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => break Ok(()),
                    Ok(Some(status)) => break Err(status.to_string()),
                    Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(200)),
                    Ok(None) => break Err("too long".to_string()),
                    Err(e) => break Err(e.kind().to_string()),
                }
            };
            if ended.is_err() {
                let _ = child.kill();
                let _ = child.wait();
            }
            ended
        })
    }
}

fn read_lines(mut r: impl Read, mut on_line: impl FnMut(&str)) {
    const LIMIT: usize = 64 << 10;
    let (mut line, mut buf) = (String::new(), [0u8; 4096]);
    while let Ok(n @ 1..) = r.read(&mut buf) {
        line.push_str(&String::from_utf8_lossy(&buf[..n]));
        while let Some(pos) = line.find(['\r', '\n']) {
            let chunk = &line[..pos];
            if !chunk.is_empty() {
                on_line(chunk);
            }
            line.drain(..=pos);
        }
        if line.len() > LIMIT {
            line.clear();
        }
    }
    if !line.is_empty() {
        on_line(&line);
    }
}

/// Parses `Duration: HH:MM:SS.xx` from ffmpeg stderr into microseconds.
pub(crate) fn ffmpeg_duration_us(line: &str) -> Option<u64> {
    let after = line.split_once("Duration:")?.1.trim_start();
    let ts = after.split([',', ' ']).next()?;
    parse_hms_us(ts)
}

/// Parses `out_time_us=<n>`, `out_time=HH:MM:SS.xxxxxx`, or `progress=end` from ffmpeg `-progress pipe:1`.
pub(crate) fn ffmpeg_progress_pct(line: &str, total_us: u64) -> Option<u8> {
    let trimmed = line.trim();
    if trimmed == "progress=end" {
        return Some(100);
    }
    if total_us == 0 {
        return None;
    }
    let cur_us = if let Some(v) = trimmed.strip_prefix("out_time_us=") {
        v.trim().parse::<u64>().ok()?
    } else {
        let v = trimmed.strip_prefix("out_time=")?;
        parse_hms_us(v.trim())?
    };
    let p = (cur_us.saturating_mul(100) / total_us).min(99);
    Some(p as u8)
}

fn parse_hms_us(s: &str) -> Option<u64> {
    let mut parts = s.split(':');
    let h: u64 = parts.next()?.parse().ok()?;
    let m: u64 = parts.next()?.parse().ok()?;
    let sec = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let (whole, frac) = match sec.split_once('.') {
        Some((w, f)) => (w.parse::<u64>().ok()?, f),
        None => (sec.parse::<u64>().ok()?, ""),
    };
    let mut frac_us = 0u64;
    let mut weight = 100_000u64;
    for b in frac.bytes().take(6) {
        if !b.is_ascii_digit() {
            return None;
        }
        frac_us += u64::from(b - b'0') * weight;
        weight /= 10;
    }
    let total_secs = h.checked_mul(3600)?.checked_add(m.checked_mul(60)?)?.checked_add(whole)?;
    total_secs.checked_mul(1_000_000)?.checked_add(frac_us)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_duration_and_progress_table() {
        assert_eq!(ffmpeg_duration_us("  Duration: 00:01:30.50, start: 0.000000, bitrate: 1234 kb/s"), Some(90_500_000));
        assert_eq!(ffmpeg_duration_us("  Duration: N/A, bitrate: N/A"), None);
        assert_eq!(ffmpeg_progress_pct("out_time_us=45250000", 90_500_000), Some(50));
        assert_eq!(ffmpeg_progress_pct("out_time=00:01:30.500000", 90_500_000), Some(99));
        assert_eq!(ffmpeg_progress_pct("progress=end", 90_500_000), Some(100));
        assert_eq!(ffmpeg_progress_pct("out_time_us=1000", 0), None);
    }

    /// Writes a minimal uncompressed 24-bit BMP of `w`×`h` pixels (no external crate needed).
    fn write_bmp(path: &Path, w: u32, h: u32) {
        let row_stride = (w * 3).div_ceil(4) * 4;
        let pixel_bytes = row_stride * h;
        let file_size = 54 + pixel_bytes;
        let mut buf = Vec::with_capacity(file_size as usize);
        buf.extend_from_slice(b"BM");
        buf.extend_from_slice(&file_size.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&54u32.to_le_bytes());
        // BITMAPINFOHEADER
        buf.extend_from_slice(&40u32.to_le_bytes());
        buf.extend_from_slice(&(w as i32).to_le_bytes());
        buf.extend_from_slice(&(h as i32).to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&24u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&pixel_bytes.to_le_bytes());
        buf.extend_from_slice(&2835i32.to_le_bytes());
        buf.extend_from_slice(&2835i32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.resize(file_size as usize, 0x42);
        std::fs::write(path, buf).unwrap();
    }

    #[test]
    fn win_convert_measures_and_scales_real_image() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("big.bmp");
        let dst = dir.path().join("out.jpg");
        write_bmp(&src, 3000, 2000);
        let c = WinConvert;
        assert_eq!(c.image_size(&src).unwrap(), (3000, 2000));
        let longest = super::super::preview::scale(3000, 2000);
        assert_eq!(longest, Some(2304));
        c.image(&src, &dst, longest, Instant::now() + Duration::from_secs(30)).unwrap();
        assert_eq!(c.image_size(&dst).unwrap(), (2304, 1536));
        assert!(std::fs::metadata(&dst).unwrap().len() < std::fs::metadata(&src).unwrap().len() / 10);
    }

    #[tokio::test]
    async fn previews_default_works_end_to_end_with_canonical_windows_path() {
        use super::super::local::Open;
        use super::super::preview::{Answer, Previews};
        use super::super::store;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("previews");
        let src = dir.path().join("photo.bmp");
        write_bmp(&src, 2000, 1200);
        let canon = std::fs::canonicalize(&src).unwrap();
        let meta = std::fs::metadata(&canon).unwrap();
        let make_open = || Open {
            file: std::fs::File::open(&canon).unwrap(),
            path: canon.clone(),
            size: meta.len(),
            mtime: store::mtime_ms(&meta),
        };

        let p = Previews::default();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match p.answer(&root, &make_open()).await {
                Answer::Making { .. } => {
                    assert!(Instant::now() < deadline, "preview timed out");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Answer::Ready { size, w, h, .. } => {
                    assert!(size > 0 && size < meta.len());
                    assert_eq!((w, h), (Some(2000), Some(1200)));
                    break;
                }
                other => panic!("expected Ready, got {other:?}"),
            }
        }
    }
}
