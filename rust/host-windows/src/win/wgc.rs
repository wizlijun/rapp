//! Per-window Windows.Graphics.Capture session (Task 6, Probe H1).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::core::{factory, Interface};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use crate::win::d3d::{Device, Pixels};
use crate::win::displays::PixelRect;

struct FrameSlot {
    pixels: Option<Pixels>,
    seq: u64,
    content_size: SizeInt32,
}

/// One live Windows.Graphics.Capture session bound to a single top-level `HWND`.
pub struct WindowSession {
    item: GraphicsCaptureItem,
    frame_pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    closed_token: i64,
    slot: Arc<(Mutex<FrameSlot>, Condvar)>,
    closed: Arc<AtomicBool>,
}

// SAFETY: WinRT capture objects are created free-threaded (`CreateFreeThreaded`) and owned exclusively by `AppCapture`.
unsafe impl Send for WindowSession {}

impl WindowSession {
    /// Opens a free-threaded WGC capture session for `hwnd`, with cursor capture and border disabled.
    pub fn open(hwnd: HWND, device: &Device) -> Result<Self, String> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| format!("IGraphicsCaptureItemInterop factory: {e}"))?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd) }
            .map_err(|e| format!("CreateForWindow: {e}"))?;
        let size = item.Size().map_err(|e| format!("item.Size: {e}"))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err("zero-sized capture item".to_string());
        }

        let winrt_device = device.winrt_device()?;
        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|e| format!("CreateFreeThreaded: {e}"))?;

        let session = frame_pool
            .CreateCaptureSession(&item)
            .map_err(|e| format!("CreateCaptureSession: {e}"))?;
        // Never capture the cursor; suppress the yellow border (supported from build 20348+).
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);

        let slot = Arc::new((
            Mutex::new(FrameSlot { pixels: None, seq: 0, content_size: size }),
            Condvar::new(),
        ));
        let closed = Arc::new(AtomicBool::new(false));

        let closed_flag = closed.clone();
        let closed_slot = slot.clone();
        let closed_handler = TypedEventHandler::<GraphicsCaptureItem, windows::core::IInspectable>::new(
            move |_, _| {
                closed_flag.store(true, Ordering::SeqCst);
                closed_slot.1.notify_all();
                Ok(())
            },
        );
        let closed_token = item
            .Closed(&closed_handler)
            .map_err(|e| format!("item.Closed: {e}"))?;

        let dev_cb = device.clone();
        let slot_cb = slot.clone();
        let closed_cb = closed.clone();
        let frame_handler = TypedEventHandler::<Direct3D11CaptureFramePool, windows::core::IInspectable>::new(
            move |pool_ref, _| {
                if closed_cb.load(Ordering::SeqCst) {
                    return Ok(());
                }
                let Some(pool) = pool_ref.as_ref() else {
                    return Ok(());
                };
                let Ok(frame) = pool.TryGetNextFrame() else {
                    return Ok(());
                };
                let new_size = frame.ContentSize().unwrap_or(SizeInt32 { Width: 0, Height: 0 });
                let surface_res = frame
                    .Surface()
                    .and_then(|s| s.cast::<IDirect3DDxgiInterfaceAccess>())
                    .and_then(|access| unsafe { access.GetInterface::<ID3D11Texture2D>() });

                if let Ok(tex) = surface_res {
                    let w = new_size.Width.max(1);
                    let h = new_size.Height.max(1);
                    let rect = PixelRect { left: 0, top: 0, right: w, bottom: h };
                    if let Ok(px) = dev_cb.read(&tex, rect) {
                        let (lock, cv) = &*slot_cb;
                        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                        let resized = new_size.Width > 0
                            && new_size.Height > 0
                            && (guard.content_size.Width != new_size.Width
                                || guard.content_size.Height != new_size.Height);
                        guard.pixels = Some(px);
                        guard.seq = guard.seq.wrapping_add(1);
                        if resized {
                            guard.content_size = new_size;
                        }
                        drop(guard);
                        if resized {
                            if let Ok(winrt_dev) = dev_cb.winrt_device() {
                                let _ = pool.Recreate(
                                    &winrt_dev,
                                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                                    2,
                                    new_size,
                                );
                            }
                        }
                        cv.notify_all();
                    }
                }
                let _ = frame.Close();
                Ok(())
            },
        );
        let frame_token = frame_pool
            .FrameArrived(&frame_handler)
            .map_err(|e| format!("FrameArrived: {e}"))?;

        session
            .StartCapture()
            .map_err(|e| format!("StartCapture: {e}"))?;

        Ok(Self {
            item,
            frame_pool,
            session,
            frame_token,
            closed_token,
            slot,
            closed,
        })
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn seq(&self) -> u64 {
        self.slot.0.lock().unwrap_or_else(|e| e.into_inner()).seq
    }

    pub fn latest_pixels(&self) -> Option<(u64, Pixels)> {
        let g = self.slot.0.lock().unwrap_or_else(|e| e.into_inner());
        g.pixels.as_ref().map(|p| (g.seq, p.clone()))
    }

    /// Waits up to `wait` for a frame newer than `last_seq` (or until closed).
    pub fn wait_next(&self, last_seq: u64, wait: Duration) -> bool {
        let deadline = Instant::now() + wait;
        let (lock, cv) = &*self.slot;
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        while g.seq == last_seq && !self.closed.load(Ordering::SeqCst) {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (ng, res) = cv.wait_timeout(g, rem).unwrap_or_else(|e| e.into_inner());
            g = ng;
            if res.timed_out() {
                break;
            }
        }
        g.seq != last_seq || self.closed.load(Ordering::SeqCst)
    }
}

impl Drop for WindowSession {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        let _ = self.frame_pool.RemoveFrameArrived(self.frame_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.frame_pool.Close();
        self.slot.1.notify_all();
    }
}
