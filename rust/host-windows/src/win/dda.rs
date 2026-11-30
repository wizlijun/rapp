//! DXGI Desktop Duplication source for a single monitor (Task 5).

use std::time::Duration;

use windows::core::Interface;
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_MODE_ROTATION, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_ROTATE180,
    DXGI_MODE_ROTATION_ROTATE270, DXGI_MODE_ROTATION_ROTATE90,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_REMOVED,
    DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_MODE_CHANGE_IN_PROGRESS, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO,
};

use crate::win::d3d::{Device, Pixels};
use crate::win::displays::PixelRect;

/// Why `ScreenSource::next` could not deliver a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lost {
    /// Transient loss (mode switch, display change, desktop switch): reopen and continue.
    Rebuild,
    /// Unrecoverable error.
    Gone(String),
}

/// DXGI Desktop Duplication capture for one monitor (pointer shapes are ignored).
pub struct ScreenSource {
    device: Device,
    dupl: IDXGIOutputDuplication,
    rotation: DXGI_MODE_ROTATION,
    width: i32,
    height: i32,
    latest: Option<Pixels>,
    have_first: bool,
}

// SAFETY: `ScreenSource` is created and moved onto the capture thread (exclusive `&mut self` access).
unsafe impl Send for ScreenSource {}

impl ScreenSource {
    pub fn open(display_id: u32) -> Result<Self, String> {
        let (device, output_opt) = Device::for_monitor(display_id)?;
        let output = output_opt.ok_or_else(|| format!("no DXGI output for display {display_id}"))?;
        let desc = unsafe { output.GetDesc() }.map_err(|e| format!("IDXGIOutput::GetDesc: {e}"))?;
        let output1: IDXGIOutput1 = output
            .cast()
            .map_err(|e| format!("cast IDXGIOutput1: {e}"))?;
        // Use 8-bit `DuplicateOutput` (not `DuplicateOutput1`) so Windows tone-maps HDR outputs.
        let dupl = unsafe { output1.DuplicateOutput(device.d3d()) }
            .map_err(|e| format!("DuplicateOutput: {e}"))?;

        let dupl_desc = unsafe { dupl.GetDesc() };
        let width = dupl_desc.ModeDesc.Width as i32;
        let height = dupl_desc.ModeDesc.Height as i32;
        if width <= 0 || height <= 0 {
            return Err("zero-sized duplication mode".to_string());
        }

        Ok(Self {
            device,
            dupl,
            rotation: desc.Rotation,
            width,
            height,
            latest: None,
            have_first: false,
        })
    }

    pub fn latest(&self) -> Option<&Pixels> {
        self.latest.as_ref()
    }

    /// Acquires the next changed desktop frame, waiting at most `wait`.
    /// Returns `Ok(None)` when nothing changed within `wait`.
    pub fn next(&mut self, wait: Duration) -> Result<Option<&Pixels>, Lost> {
        let wait_ms = wait.as_millis().min(u32::MAX as u128) as u32;
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;

        let hr = unsafe { self.dupl.AcquireNextFrame(wait_ms, &mut info, &mut resource) };
        if let Err(err) = hr {
            let code = err.code();
            if code == DXGI_ERROR_WAIT_TIMEOUT {
                return Ok(None);
            }
            if code == DXGI_ERROR_ACCESS_LOST
                || code == DXGI_ERROR_MODE_CHANGE_IN_PROGRESS
                || code == DXGI_ERROR_DEVICE_REMOVED
                || code == DXGI_ERROR_DEVICE_RESET
                || code == E_ACCESSDENIED
            {
                return Err(Lost::Rebuild);
            }
            return Err(Lost::Gone(format!("AcquireNextFrame: {err}")));
        }

        // Ignore pointer-only updates once we already have at least one frame.
        if info.LastPresentTime == 0 && self.have_first {
            let _ = unsafe { self.dupl.ReleaseFrame() };
            return Ok(None);
        }

        let read_res = (|| -> Result<Pixels, String> {
            let res = resource.ok_or_else(|| "AcquireNextFrame returned null resource".to_string())?;
            let tex: ID3D11Texture2D = res
                .cast()
                .map_err(|e| format!("cast ID3D11Texture2D: {e}"))?;
            let full = PixelRect { left: 0, top: 0, right: self.width, bottom: self.height };
            let raw = self.device.read(&tex, full)?;
            Ok(rotate_upright(raw, self.rotation))
        })();

        let _ = unsafe { self.dupl.ReleaseFrame() };

        match read_res {
            Ok(mut px) => {
                // Force opaque alpha on desktop frames.
                for p in px.bgra.as_chunks_mut::<4>().0 {
                    p[3] = 255;
                }
                self.have_first = true;
                self.latest = Some(px);
                Ok(self.latest.as_ref())
            }
            Err(e) => Err(Lost::Gone(e)),
        }
    }
}

fn rotate_upright(px: Pixels, rot: DXGI_MODE_ROTATION) -> Pixels {
    if rot == DXGI_MODE_ROTATION_IDENTITY || rot.0 == 0 {
        return px;
    }
    let (sw, sh) = (px.width, px.height);
    match rot {
        DXGI_MODE_ROTATION_ROTATE90 => {
            // Desktop is rotated 90° CW -> rotate 270° CW (90° CCW) to upright.
            let (dw, dh) = (sh, sw);
            let mut out = vec![0u8; dw * dh * 4];
            for y in 0..sh {
                for x in 0..sw {
                    let dx = y;
                    let dy = sw - 1 - x;
                    let si = y * px.stride + x * 4;
                    let di = (dy * dw + dx) * 4;
                    out[di..di + 4].copy_from_slice(&px.bgra[si..si + 4]);
                }
            }
            Pixels { bgra: out, width: dw, height: dh, stride: dw * 4 }
        }
        DXGI_MODE_ROTATION_ROTATE180 => {
            let mut out = vec![0u8; sw * sh * 4];
            for y in 0..sh {
                for x in 0..sw {
                    let dx = sw - 1 - x;
                    let dy = sh - 1 - y;
                    let si = y * px.stride + x * 4;
                    let di = (dy * sw + dx) * 4;
                    out[di..di + 4].copy_from_slice(&px.bgra[si..si + 4]);
                }
            }
            Pixels { bgra: out, width: sw, height: sh, stride: sw * 4 }
        }
        DXGI_MODE_ROTATION_ROTATE270 => {
            // Desktop is rotated 270° CW -> rotate 90° CW to upright.
            let (dw, dh) = (sh, sw);
            let mut out = vec![0u8; dw * dh * 4];
            for y in 0..sh {
                for x in 0..sw {
                    let dx = sh - 1 - y;
                    let dy = x;
                    let si = y * px.stride + x * 4;
                    let di = (dy * dw + dx) * 4;
                    out[di..di + 4].copy_from_slice(&px.bgra[si..si + 4]);
                }
            }
            Pixels { bgra: out, width: dw, height: dh, stride: dw * 4 }
        }
        _ => px,
    }
}
