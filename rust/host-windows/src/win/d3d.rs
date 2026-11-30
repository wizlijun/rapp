//! Direct3D 11 device creation (hardware adapter for monitor, WARP fallback) and BGRA staging readback (Task 5).

use std::sync::{Arc, Mutex};

use windows::core::Interface;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Foundation::{HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_11_0,
    D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIOutput,
    DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;

use crate::win::displays::{find_monitor, utf16_slice_to_string, PixelRect};

/// Tightly packed CPU-side BGRA pixel buffer.
#[derive(Debug, Clone)]
pub struct Pixels {
    pub bgra: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
}

struct StagingCache {
    tex: ID3D11Texture2D,
    width: u32,
    height: u32,
}

struct DeviceInner {
    d3d: ID3D11Device,
    ctx: ID3D11DeviceContext,
    staging: Mutex<Option<StagingCache>>,
    luid: LUID,
    is_warp: bool,
}

/// Thread-safe handle to a D3D11 device + immediate context + reusable staging texture.
#[derive(Clone)]
pub struct Device {
    inner: Arc<DeviceInner>,
}

// SAFETY: `ID3D11Device` is thread-safe; immediate context & staging copy are serialized under `staging` mutex.
unsafe impl Send for Device {}
unsafe impl Sync for Device {}

impl Device {
    /// Creates a D3D11 device on the hardware adapter owning `display_id`, falling back to WARP.
    pub fn for_monitor(display_id: u32) -> Result<(Device, Option<IDXGIOutput>), String> {
        let monitor = find_monitor(Some(display_id));
        let target_hmon = monitor.as_ref().map(|m| HMONITOR(m.hmonitor as *mut std::ffi::c_void));
        let target_name = monitor.as_ref().map(|m| m.device_name.clone());

        let factory: IDXGIFactory1 =
            unsafe { CreateDXGIFactory1() }.map_err(|e| format!("CreateDXGIFactory1: {e}"))?;

        let mut matched: Option<(IDXGIAdapter1, IDXGIOutput, LUID)> = None;
        let mut fallback_hw: Option<(IDXGIAdapter1, LUID)> = None;

        let mut adapter_idx = 0u32;
        while let Ok(adapter) = unsafe { factory.EnumAdapters1(adapter_idx) } {
            adapter_idx += 1;
            let Ok(adesc) = (unsafe { adapter.GetDesc1() }) else {
                continue;
            };
            if (adesc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) == 0 && fallback_hw.is_none() {
                fallback_hw = Some((adapter.clone(), adesc.AdapterLuid));
            }
            let mut out_idx = 0u32;
            while let Ok(output) = unsafe { adapter.EnumOutputs(out_idx) } {
                out_idx += 1;
                let Ok(odesc) = (unsafe { output.GetDesc() }) else {
                    continue;
                };
                let by_hmon = target_hmon.is_some_and(|h| odesc.Monitor == h);
                let by_name = target_name.as_deref().is_some_and(|n| {
                    utf16_slice_to_string(&odesc.DeviceName).eq_ignore_ascii_case(n)
                });
                if by_hmon || by_name || (target_hmon.is_none() && matched.is_none()) {
                    matched = Some((adapter.clone(), output, adesc.AdapterLuid));
                    break;
                }
            }
            if matched.is_some() {
                break;
            }
        }

        if let Some((adapter, output, luid)) = matched {
            if let Ok((d3d, ctx)) = create_d3d_on_adapter(Some(&adapter), false) {
                return Ok((
                    Device {
                        inner: Arc::new(DeviceInner {
                            d3d,
                            ctx,
                            staging: Mutex::new(None),
                            luid,
                            is_warp: false,
                        }),
                    },
                    Some(output),
                ));
            }
        }

        if let Some((adapter, luid)) = fallback_hw {
            if let Ok((d3d, ctx)) = create_d3d_on_adapter(Some(&adapter), false) {
                return Ok((
                    Device {
                        inner: Arc::new(DeviceInner {
                            d3d,
                            ctx,
                            staging: Mutex::new(None),
                            luid,
                            is_warp: false,
                        }),
                    },
                    None,
                ));
            }
        }

        let (d3d, ctx) = create_d3d_on_adapter(None, true)
            .map_err(|e| format!("WARP D3D11CreateDevice failed: {e}"))?;
        Ok((
            Device {
                inner: Arc::new(DeviceInner {
                    d3d,
                    ctx,
                    staging: Mutex::new(None),
                    luid: LUID::default(),
                    is_warp: true,
                }),
            },
            None,
        ))
    }

    pub fn d3d(&self) -> &ID3D11Device {
        &self.inner.d3d
    }

    pub fn is_warp(&self) -> bool {
        self.inner.is_warp
    }

    pub fn luid(&self) -> LUID {
        self.inner.luid
    }

    /// Wraps the underlying DXGI device as a WinRT `IDirect3DDevice` for Windows.Graphics.Capture.
    pub fn winrt_device(&self) -> Result<IDirect3DDevice, String> {
        let dxgi: IDXGIDevice = self
            .inner
            .d3d
            .cast()
            .map_err(|e| format!("cast IDXGIDevice: {e}"))?;
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .map_err(|e| format!("CreateDirect3D11DeviceFromDXGIDevice: {e}"))?;
        inspectable
            .cast()
            .map_err(|e| format!("cast IDirect3DDevice: {e}"))
    }

    /// Copies `rect` from `tex` into a CPU staging texture and returns tightly packed BGRA pixels.
    pub fn read(&self, tex: &ID3D11Texture2D, rect: PixelRect) -> Result<Pixels, String> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { tex.GetDesc(&mut desc) };
        let tex_w = desc.Width as i32;
        let tex_h = desc.Height as i32;
        if tex_w <= 0 || tex_h <= 0 {
            return Err("empty source texture".to_string());
        }

        let left = rect.left.clamp(0, tex_w);
        let top = rect.top.clamp(0, tex_h);
        let right = rect.right.clamp(left, tex_w);
        let bottom = rect.bottom.clamp(top, tex_h);
        let w = (right - left) as u32;
        let h = (bottom - top) as u32;
        if w == 0 || h == 0 {
            return Err("empty read rect".to_string());
        }

        let mut cache = self.inner.staging.lock().unwrap_or_else(|e| e.into_inner());
        let needs_new = cache
            .as_ref()
            .is_none_or(|c| c.width != w || c.height != h);
        if needs_new {
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut st_tex: Option<ID3D11Texture2D> = None;
            unsafe { self.inner.d3d.CreateTexture2D(&staging_desc, None, Some(&mut st_tex)) }
                .map_err(|e| format!("CreateTexture2D staging: {e}"))?;
            *cache = Some(StagingCache {
                tex: st_tex.ok_or_else(|| "staging texture null".to_string())?,
                width: w,
                height: h,
            });
        }
        let st = &cache.as_ref().unwrap().tex;

        let src_box = D3D11_BOX {
            left: left as u32,
            top: top as u32,
            front: 0,
            right: right as u32,
            bottom: bottom as u32,
            back: 1,
        };
        unsafe {
            self.inner
                .ctx
                .CopySubresourceRegion(st, 0, 0, 0, 0, tex, 0, Some(&src_box));
        }

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { self.inner.ctx.Map(st, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
            .map_err(|e| format!("Map staging: {e}"))?;

        let width = w as usize;
        let height = h as usize;
        let row_bytes = width * 4;
        let src_pitch = mapped.RowPitch as usize;
        let mut bgra = vec![0u8; row_bytes * height];

        if !mapped.pData.is_null() && src_pitch >= row_bytes {
            let src_ptr = mapped.pData as *const u8;
            for y in 0..height {
                let src_row = unsafe { std::slice::from_raw_parts(src_ptr.add(y * src_pitch), row_bytes) };
                bgra[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(src_row);
            }
        }
        unsafe { self.inner.ctx.Unmap(st, 0) };

        Ok(Pixels { bgra, width, height, stride: row_bytes })
    }
}

fn create_d3d_on_adapter(
    adapter: Option<&IDXGIAdapter1>,
    warp: bool,
) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
    let mut device: Option<ID3D11Device> = None;
    let mut ctx: Option<ID3D11DeviceContext> = None;
    let mut chosen = D3D_FEATURE_LEVEL(0);

    let driver_type = if warp { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_UNKNOWN };
    let adapter_ref = adapter.map(|a| a.cast::<windows::Win32::Graphics::Dxgi::IDXGIAdapter>().unwrap());

    unsafe {
        D3D11CreateDevice(
            adapter_ref.as_ref(),
            driver_type,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut chosen),
            Some(&mut ctx),
        )?;
    }
    Ok((device.unwrap(), ctx.unwrap()))
}
