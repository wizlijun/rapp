//! Keyboard layout and IME status/switching (Task 7, Probe H6).
//!
//! Never installs a keyboard layout (Plan D Constraint): either switches to an already installed
//! English layout via `WM_INPUTLANGCHANGEREQUEST` or closes the active IME open status via
//! `WM_IME_CONTROL` / `IMC_SETOPENSTATUS`.

use rapp_host_core::platform::{InputSource, InputSourceOps};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::{ImmGetDefaultIMEWnd, IMC_SETOPENSTATUS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, SendMessageTimeoutW,
    SMTO_ABORTIFHUNG, WM_IME_CONTROL, WM_INPUTLANGCHANGEREQUEST,
};

const LANG_ENGLISH: u16 = 0x09;
const IMC_GETOPENSTATUS: u32 = 0x0005;

pub struct WinInputSourceOps;

impl WinInputSourceOps {
    pub fn new() -> Self {
        Self
    }

    fn hkl_id(hkl: HKL) -> String {
        format!("hkl:{:016x}", hkl.0 as usize)
    }

    fn parse_hkl_id(id: &str) -> Option<HKL> {
        let hex = id.strip_prefix("hkl:")?;
        let val = usize::from_str_radix(hex, 16).ok()?;
        if val == 0 {
            return None;
        }
        Some(HKL(val as *mut std::ffi::c_void))
    }

    fn primary_lang(hkl: HKL) -> u16 {
        let lang_id = (hkl.0 as usize & 0xFFFF) as u16;
        lang_id & 0x03FF
    }

    fn hkl_name(hkl: HKL) -> String {
        let lang_id = (hkl.0 as usize & 0xFFFF) as u16;
        match lang_id {
            0x0409 => "English (US)".to_string(),
            0x0809 => "English (UK)".to_string(),
            0x0804 => "中文（简体）".to_string(),
            0x0404 => "中文（繁體）".to_string(),
            0x0411 => "日本語".to_string(),
            0x0412 => "한국어".to_string(),
            0x0407 => "Deutsch".to_string(),
            0x040C => "Français".to_string(),
            _ => match lang_id & 0x03FF {
                LANG_ENGLISH => format!("English (0x{lang_id:04X})"),
                _ => format!("Layout 0x{lang_id:04X}"),
            },
        }
    }

    fn ime_open_status(fg: HWND) -> Option<bool> {
        if fg.0.is_null() {
            return None;
        }
        let ime_wnd = unsafe { ImmGetDefaultIMEWnd(fg) };
        if ime_wnd.0.is_null() {
            return None;
        }
        let mut result: usize = 0;
        let ok = unsafe {
            SendMessageTimeoutW(
                ime_wnd,
                WM_IME_CONTROL,
                WPARAM(IMC_GETOPENSTATUS as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut result),
            )
        };
        if ok.0 != 0 {
            Some(result != 0)
        } else {
            None
        }
    }

    fn close_ime(fg: HWND) -> bool {
        if fg.0.is_null() {
            return false;
        }
        let ime_wnd = unsafe { ImmGetDefaultIMEWnd(fg) };
        if ime_wnd.0.is_null() {
            return false;
        }
        let mut result: usize = 0;
        let ok = unsafe {
            SendMessageTimeoutW(
                ime_wnd,
                WM_IME_CONTROL,
                WPARAM(IMC_SETOPENSTATUS as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut result),
            )
        };
        ok.0 != 0
    }

    fn installed_hkls() -> Vec<HKL> {
        let count = unsafe { GetKeyboardLayoutList(None) };
        if count <= 0 {
            return Vec::new();
        }
        let mut list = vec![HKL::default(); count as usize];
        let got = unsafe { GetKeyboardLayoutList(Some(&mut list)) };
        if got <= 0 {
            return Vec::new();
        }
        list.truncate(got as usize);
        list
    }
}

impl Default for WinInputSourceOps {
    fn default() -> Self {
        Self::new()
    }
}

impl InputSourceOps for WinInputSourceOps {
    fn current(&mut self) -> Option<InputSource> {
        let fg = unsafe { GetForegroundWindow() };
        let tid = if !fg.0.is_null() {
            unsafe { GetWindowThreadProcessId(fg, None) }
        } else {
            0
        };
        let hkl = unsafe { GetKeyboardLayout(tid) };
        if hkl.0.is_null() {
            return None;
        }
        let primary_en = Self::primary_lang(hkl) == LANG_ENGLISH;
        let english = primary_en || Self::ime_open_status(fg) == Some(false);
        Some(InputSource {
            id: Self::hkl_id(hkl),
            name: Self::hkl_name(hkl),
            english,
        })
    }

    fn list(&mut self) -> Vec<InputSource> {
        Self::installed_hkls()
            .into_iter()
            .map(|hkl| InputSource {
                id: Self::hkl_id(hkl),
                name: Self::hkl_name(hkl),
                english: Self::primary_lang(hkl) == LANG_ENGLISH,
            })
            .collect()
    }

    fn select(&mut self, id: &str) -> bool {
        let Some(hkl) = Self::parse_hkl_id(id) else {
            return false;
        };
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return false;
        }
        unsafe {
            PostMessageW(
                Some(fg),
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0),
                LPARAM(hkl.0 as isize),
            )
            .is_ok()
        }
    }

    fn select_english(&mut self) -> bool {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return false;
        }
        if let Some(en_hkl) = Self::installed_hkls()
            .into_iter()
            .find(|&h| Self::primary_lang(h) == LANG_ENGLISH)
        {
            return unsafe {
                PostMessageW(
                    Some(fg),
                    WM_INPUTLANGCHANGEREQUEST,
                    WPARAM(0),
                    LPARAM(en_hkl.0 as isize),
                )
                .is_ok()
            };
        }
        // No English layout installed: close IME open status without installing a layout.
        Self::close_ime(fg)
    }
}
