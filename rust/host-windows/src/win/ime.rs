//! Keyboard layout and IME status/switching (Task 7, Probe H6).
//!
//! Never installs a keyboard layout (Plan D Constraint): either switches to an already installed
//! English layout via `WM_INPUTLANGCHANGEREQUEST` or toggles the active IME open status and
//! `IME_CMODE_NATIVE` bit via `WM_IME_CONTROL`.

use rapp_host_core::platform::{InputSource, InputSourceOps};
use windows::Win32::Foundation::{GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::{ImmGetDefaultIMEWnd, IMC_SETOPENSTATUS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW,
    SendMessageTimeoutW, GUITHREADINFO, SMTO_ABORTIFHUNG, WM_IME_CONTROL,
    WM_INPUTLANGCHANGEREQUEST,
};

const LANG_ENGLISH: u16 = 0x09;
const IMC_GETCONVERSIONMODE: u32 = 0x0001;
const IMC_SETCONVERSIONMODE: u32 = 0x0002;
const IMC_GETOPENSTATUS: u32 = 0x0005;
const IME_CMODE_NATIVE_BIT: usize = 0x0001;

pub struct WinInputSourceOps {
    /// Why the last `select` / `select_english` that returned false failed (fb-win-ime).
    last_failure: Option<String>,
}

impl WinInputSourceOps {
    pub fn new() -> Self {
        Self { last_failure: None }
    }

    /// The window's class (`Notepad`, `Chrome_WidgetWin_1`…): which kind of window refused,
    /// never its title.
    fn class_of(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len <= 0 {
            return "?".to_string();
        }
        String::from_utf16_lossy(&buf[..len as usize])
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

    /// `WM_IME_CONTROL` to [target]'s default IME window; the error says which step failed
    /// (`SendMessageTimeoutW`'s last error: 1460 timed out, 5 access denied).
    fn ime_control(target: HWND, cmd: u32, param: usize) -> Result<usize, String> {
        if target.0.is_null() {
            return Err("no window".to_string());
        }
        let ime_wnd = unsafe { ImmGetDefaultIMEWnd(target) };
        if ime_wnd.0.is_null() {
            return Err("no IME window".to_string());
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
        if ok.0 != 0 {
            Ok(result)
        } else {
            Err(format!("WM_IME_CONTROL error {}", unsafe { GetLastError() }.0))
        }
    }

    fn ime_open_status(target: HWND) -> Option<bool> {
        Self::ime_control(target, IMC_GETOPENSTATUS, 0).ok().map(|v| v != 0)
    }

    fn ime_conversion_mode(target: HWND) -> Option<usize> {
        Self::ime_control(target, IMC_GETCONVERSIONMODE, 0).ok()
    }

    /// Either half going out is enough, as before; when neither does, both reasons.
    fn set_ime_mode(target: HWND, native_mode: bool) -> Result<(), String> {
        let open = Self::ime_control(target, IMC_SETOPENSTATUS, usize::from(native_mode));
        let conv = Self::ime_control(target, IMC_GETCONVERSIONMODE, 0).and_then(|mut conv| {
            if native_mode {
                conv |= IME_CMODE_NATIVE_BIT;
            } else {
                conv &= !IME_CMODE_NATIVE_BIT;
            }
            Self::ime_control(target, IMC_SETCONVERSIONMODE, conv)
        });
        match (open, conv) {
            (Err(o), Err(c)) => Err(format!("open: {o}, conversion: {c}")),
            _ => Ok(()),
        }
    }

    /// [set_ime_mode] on the focused window, then on the front window when they differ; the
    /// failure names both and the front window's class.
    fn set_ime_mode_either(target: HWND, fg: HWND, native_mode: bool) -> Result<(), String> {
        let first = Self::set_ime_mode(target, native_mode);
        let res = match first {
            Err(e) if target != fg => {
                Self::set_ime_mode(fg, native_mode).map_err(|f| format!("focus {e}; front {f}"))
            }
            other => other,
        };
        res.map_err(|e| format!("{e}; front window {}", Self::class_of(fg)))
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
        self.last_failure = None;
        let Some((hkl, want_english)) = Self::parse_source_id(id) else {
            self.last_failure = Some("not a Windows input source id".to_string());
            return false;
        };
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            self.last_failure = Some("no foreground window".to_string());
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
            let mode = Self::set_ime_mode_either(target, fg, !want_english);
            let mode_ok = mode.is_ok();
            if let Err(e) = mode {
                self.last_failure = Some(format!("IME mode: {e}"));
            }
            if cur_hkl == hkl {
                return mode_ok;
            }
            return ok || mode_ok;
        }
        if !ok {
            self.last_failure = Some(format!("WM_INPUTLANGCHANGEREQUEST error {}", unsafe { GetLastError() }.0));
        }
        ok
    }

    fn select_english(&mut self) -> bool {
        self.last_failure = None;
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            self.last_failure = Some("no foreground window".to_string());
            return false;
        }
        if let Some(en_hkl) = Self::installed_hkls()
            .into_iter()
            .find(|&h| Self::primary_lang(h) == LANG_ENGLISH)
        {
            let ok = unsafe {
                PostMessageW(
                    Some(fg),
                    WM_INPUTLANGCHANGEREQUEST,
                    WPARAM(0),
                    LPARAM(en_hkl.0 as isize),
                )
                .is_ok()
            };
            if !ok {
                self.last_failure = Some(format!(
                    "WM_INPUTLANGCHANGEREQUEST error {}; front window {}",
                    unsafe { GetLastError() }.0,
                    Self::class_of(fg)
                ));
            }
            return ok;
        }
        // No English layout installed: switch active IME to ASCII mode without installing a layout.
        let tid = unsafe { GetWindowThreadProcessId(fg, None) };
        let target = Self::target_ime_hwnd(fg, tid);
        match Self::set_ime_mode_either(target, fg, false) {
            Ok(()) => true,
            Err(e) => {
                self.last_failure = Some(format!("no English layout; IME mode: {e}"));
                false
            }
        }
    }

    fn last_failure(&mut self) -> Option<String> {
        self.last_failure.clone()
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
