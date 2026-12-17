//! Keyboard layout and IME status/switching (Task 7, Probe H6).
//!
//! Never installs a keyboard layout (Plan D Constraint): either switches to an already installed
//! English layout via `WM_INPUTLANGCHANGEREQUEST` or toggles the active IME open status and
//! `IME_CMODE_NATIVE` bit via `WM_IME_CONTROL`.

use rapp_host_core::platform::{InputSource, InputSourceOps};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::{ImmGetDefaultIMEWnd, IMC_SETOPENSTATUS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW,
    SendMessageTimeoutW, GUITHREADINFO, SMTO_ABORTIFHUNG, WM_IME_CONTROL,
    WM_INPUTLANGCHANGEREQUEST,
};

const LANG_ENGLISH: u16 = 0x09;
const IMC_GETCONVERSIONMODE: u32 = 0x0001;
const IMC_SETCONVERSIONMODE: u32 = 0x0002;
const IMC_GETOPENSTATUS: u32 = 0x0005;
const IME_CMODE_NATIVE_BIT: usize = 0x0001;

pub struct WinInputSourceOps;

impl WinInputSourceOps {
    pub fn new() -> Self {
        Self
    }

    fn hkl_id(hkl: HKL) -> String {
        format!("hkl:{:016x}", hkl.0 as usize)
    }

    /// Distinguishes a CJK keyboard layout currently in ASCII/English mode (`:en`) from its native
    /// IME mode so single-layout Chinese Windows hosts still let the client switch back to Chinese.
    fn format_source_id(hkl: HKL, primary_en: bool, english: bool) -> String {
        if !primary_en && english {
            format!("hkl:{:016x}:en", hkl.0 as usize)
        } else {
            Self::hkl_id(hkl)
        }
    }

    fn parse_source_id(id: &str) -> Option<(HKL, bool)> {
        let rest = id.strip_prefix("hkl:")?;
        let (hex, want_english) = match rest.strip_suffix(":en") {
            Some(h) => (h, true),
            None => (rest, false),
        };
        let val = usize::from_str_radix(hex, 16).ok()?;
        if val == 0 {
            return None;
        }
        Some((HKL(val as *mut std::ffi::c_void), want_english))
    }

    fn primary_lang(hkl: HKL) -> u16 {
        let lang_id = (hkl.0 as usize & 0xFFFF) as u16;
        lang_id & 0x03FF
    }

    fn ime_is_english(primary_en: bool, open: Option<bool>, conv: Option<usize>) -> bool {
        if primary_en {
            return true;
        }
        match open {
            Some(false) => true,
            Some(true) => conv.is_some_and(|c| (c & IME_CMODE_NATIVE_BIT) == 0),
            None => false,
        }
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

    fn target_ime_hwnd(fg: HWND, tid: u32) -> HWND {
        if tid != 0 {
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetGUIThreadInfo(tid, &mut info) }.is_ok() && !info.hwndFocus.0.is_null() {
                return info.hwndFocus;
            }
        }
        fg
    }

    fn ime_control(target: HWND, cmd: u32, param: usize) -> Option<usize> {
        if target.0.is_null() {
            return None;
        }
        let ime_wnd = unsafe { ImmGetDefaultIMEWnd(target) };
        if ime_wnd.0.is_null() {
            return None;
        }
        let mut result: usize = 0;
        let ok = unsafe {
            SendMessageTimeoutW(
                ime_wnd,
                WM_IME_CONTROL,
                WPARAM(cmd as usize),
                LPARAM(param as isize),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut result),
            )
        };
        if ok.0 != 0 { Some(result) } else { None }
    }

    fn ime_open_status(target: HWND) -> Option<bool> {
        Self::ime_control(target, IMC_GETOPENSTATUS, 0).map(|v| v != 0)
    }

    fn ime_conversion_mode(target: HWND) -> Option<usize> {
        Self::ime_control(target, IMC_GETCONVERSIONMODE, 0)
    }

    fn set_ime_mode(target: HWND, native_mode: bool) -> bool {
        let open_ok =
            Self::ime_control(target, IMC_SETOPENSTATUS, usize::from(native_mode)).is_some();
        let conv_ok = if let Some(mut conv) = Self::ime_conversion_mode(target) {
            if native_mode {
                conv |= IME_CMODE_NATIVE_BIT;
            } else {
                conv &= !IME_CMODE_NATIVE_BIT;
            }
            Self::ime_control(target, IMC_SETCONVERSIONMODE, conv).is_some()
        } else {
            false
        };
        open_ok || conv_ok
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
        let target = Self::target_ime_hwnd(fg, tid);
        let (open, conv) = if primary_en {
            (None, None)
        } else {
            let o = Self::ime_open_status(target)
                .or_else(|| if target != fg { Self::ime_open_status(fg) } else { None });
            let c = if o == Some(true) {
                Self::ime_conversion_mode(target)
                    .or_else(|| if target != fg { Self::ime_conversion_mode(fg) } else { None })
            } else {
                None
            };
            (o, c)
        };
        let english = Self::ime_is_english(primary_en, open, conv);
        Some(InputSource {
            id: Self::format_source_id(hkl, primary_en, english),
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
        let Some((hkl, want_english)) = Self::parse_source_id(id) else {
            return false;
        };
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return false;
        }
        let tid = unsafe { GetWindowThreadProcessId(fg, None) };
        let cur_hkl = unsafe { GetKeyboardLayout(tid) };
        let mut ok = true;
        if cur_hkl != hkl {
            ok = unsafe {
                PostMessageW(
                    Some(fg),
                    WM_INPUTLANGCHANGEREQUEST,
                    WPARAM(0),
                    LPARAM(hkl.0 as isize),
                )
                .is_ok()
            };
        }
        if Self::primary_lang(hkl) != LANG_ENGLISH {
            let target = Self::target_ime_hwnd(fg, tid);
            let native_mode = !want_english;
            let mode_ok = Self::set_ime_mode(target, native_mode)
                || (target != fg && Self::set_ime_mode(fg, native_mode));
            if cur_hkl == hkl {
                return mode_ok;
            }
            return ok || mode_ok;
        }
        ok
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
        // No English layout installed: switch active IME to ASCII mode without installing a layout.
        let tid = unsafe { GetWindowThreadProcessId(fg, None) };
        let target = Self::target_ime_hwnd(fg, tid);
        Self::set_ime_mode(target, false) || (target != fg && Self::set_ime_mode(fg, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_hkl(raw: usize) -> HKL {
        HKL(raw as *mut std::ffi::c_void)
    }

    #[test]
    fn source_id_distinguishes_cjk_english_mode_from_native_mode() {
        let zh = fake_hkl(0x0804_0804);
        let en = fake_hkl(0x0409_0409);

        let zh_native = WinInputSourceOps::format_source_id(zh, false, false);
        let zh_ascii = WinInputSourceOps::format_source_id(zh, false, true);
        let en_id = WinInputSourceOps::format_source_id(en, true, true);

        assert_eq!(zh_native, "hkl:0000000008040804");
        assert_eq!(zh_ascii, "hkl:0000000008040804:en");
        assert_eq!(en_id, "hkl:0000000004090409");
        assert_ne!(zh_native, zh_ascii);

        assert_eq!(WinInputSourceOps::parse_source_id(&zh_native), Some((zh, false)));
        assert_eq!(WinInputSourceOps::parse_source_id(&zh_ascii), Some((zh, true)));
        assert_eq!(WinInputSourceOps::parse_source_id("hkl:0"), None);
        assert_eq!(WinInputSourceOps::parse_source_id("bad"), None);
    }

    #[test]
    fn ime_is_english_respects_open_status_and_native_conversion_bit() {
        assert!(WinInputSourceOps::ime_is_english(true, None, None));
        assert!(WinInputSourceOps::ime_is_english(false, Some(false), None));
        // Microsoft Pinyin / Weasel Shift-toggled to English keeps open=true with IME_CMODE_NATIVE=0.
        assert!(WinInputSourceOps::ime_is_english(false, Some(true), Some(0)));
        assert!(!WinInputSourceOps::ime_is_english(
            false,
            Some(true),
            Some(IME_CMODE_NATIVE_BIT)
        ));
        assert!(!WinInputSourceOps::ime_is_english(false, Some(true), None));
        assert!(!WinInputSourceOps::ime_is_english(false, None, None));
    }
}
