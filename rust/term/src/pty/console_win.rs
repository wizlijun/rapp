//! Windows pass-through outer console (`WinConsole`):
//! - VT input mode only (`ENABLE_VIRTUAL_TERMINAL_INPUT`) so Ctrl+C arrives as 0x03 and keys arrive as VT sequences.
//! - VT output mode (`ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN`).
//! - Code pages 65001 (UTF-8) on input and output; all modes and code pages restored on drop.
//! - 100 ms `GetConsoleScreenBufferInfo` polling for resize events (avoids enabling `ENABLE_WINDOW_INPUT`).
//! - `SetConsoleCtrlHandler` for `CTRL_CLOSE_EVENT` / `CTRL_LOGOFF_EVENT` / `CTRL_SHUTDOWN_EVENT`, blocking the
//!   handler thread until clean-up finishes so `run` exits cleanly with code 129 within Windows's 5 s budget.

#![cfg(windows)]

use super::{Console, ConsoleEvent};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use windows_sys::Win32::Foundation::{CloseHandle, FALSE, HANDLE, INVALID_HANDLE_VALUE, TRUE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{
    GetConsoleCP, GetConsoleMode, GetConsoleOutputCP, GetConsoleScreenBufferInfo, GetConsoleWindow, GetStdHandle,
    SetConsoleCP, SetConsoleCtrlHandler, SetConsoleMode, SetConsoleOutputCP, CONSOLE_SCREEN_BUFFER_INFO,
    CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT, DISABLE_NEWLINE_AUTO_RETURN, ENABLE_PROCESSED_OUTPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

const CP_UTF8: u32 = 65001;
const RESIZE_POLL: Duration = Duration::from_millis(100);
/// Budget inside `ctrl_handler` while the main thread cleans up and calls `exit(129)`.
const CLOSE_BUDGET: Duration = Duration::from_millis(4500);

struct CtrlState {
    tx: UnboundedSender<ConsoleEvent>,
    /// Set true once a close/logoff/shutdown event arrived.
    triggered: AtomicBool,
    /// Kept open until process exit when triggered, so Windows does not kill the process before `exit(129)`.
    hold: (Mutex<bool>, Condvar),
}

static CTRL_STATE: Mutex<Option<Arc<CtrlState>>> = Mutex::new(None);

unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> i32 {
    if !matches!(ctrl_type, CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT) {
        return FALSE;
    }
    let state = CTRL_STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(st) = state {
        st.triggered.store(true, Ordering::SeqCst);
        let _ = st.tx.send(ConsoleEvent::Closed);
        let (lock, cv) = &st.hold;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = cv.wait_timeout_while(guard, CLOSE_BUDGET, |done| !*done);
    }
    TRUE
}

fn valid_handle(h: HANDLE) -> Option<HANDLE> {
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(h)
    }
}

fn is_console_handle(std_id: u32) -> bool {
    let Some(h) = valid_handle(unsafe { GetStdHandle(std_id) }) else {
        return false;
    };
    let mut mode = 0u32;
    unsafe { GetConsoleMode(h, &mut mode) != 0 }
}

pub fn is_stdout_terminal() -> bool {
    is_console_handle(STD_OUTPUT_HANDLE)
}

fn query_size() -> Option<(u16, u16)> {
    let h = valid_handle(unsafe { GetStdHandle(STD_OUTPUT_HANDLE) })?;
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    if unsafe { GetConsoleScreenBufferInfo(h, &mut info) } == 0 {
        return None;
    }
    let cols = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
    let rows = i32::from(info.srWindow.Bottom) - i32::from(info.srWindow.Top) + 1;
    if cols > 0 && rows > 0 {
        Some((rows as u16, cols as u16))
    } else {
        None
    }
}

struct SavedConsole {
    h_in: HANDLE,
    h_out: HANDLE,
    in_mode: u32,
    out_mode: u32,
    in_cp: u32,
    out_cp: u32,
}

// SAFETY: Standard console handles are process-global pseudo/kernel handles.
unsafe impl Send for SavedConsole {}

#[derive(Default)]
pub struct WinConsole {
    saved: Option<SavedConsole>,
    stop_poll: Option<Arc<AtomicBool>>,
    ctrl_installed: bool,
    ctrl_state: Option<Arc<CtrlState>>,
}

impl Drop for WinConsole {
    fn drop(&mut self) {
        if let Some(stop) = self.stop_poll.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(s) = self.saved.take() {
            unsafe {
                SetConsoleMode(s.h_in, s.in_mode);
                SetConsoleMode(s.h_out, s.out_mode);
                SetConsoleCP(s.in_cp);
                SetConsoleOutputCP(s.out_cp);
            }
        }
        if self.ctrl_installed {
            let triggered = self.ctrl_state.as_ref().is_some_and(|st| st.triggered.load(Ordering::SeqCst));
            if !triggered {
                unsafe { SetConsoleCtrlHandler(Some(ctrl_handler), FALSE) };
                *CTRL_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            // If triggered by CTRL_CLOSE_EVENT, leave `ctrl_handler` blocked until the process calls `exit(129)`,
            // so csrss.exe does not kill us with STATUS_CONTROL_C_EXIT before exit(129) runs.
        }
    }
}

impl Console for WinConsole {
    fn is_terminal() -> bool {
        is_console_handle(STD_INPUT_HANDLE)
    }

    fn enter_raw(&mut self) -> std::io::Result<()> {
        let h_in = valid_handle(unsafe { GetStdHandle(STD_INPUT_HANDLE) })
            .ok_or_else(|| std::io::Error::other("no stdin handle"))?;
        let h_out = valid_handle(unsafe { GetStdHandle(STD_OUTPUT_HANDLE) })
            .ok_or_else(|| std::io::Error::other("no stdout handle"))?;

        let mut in_mode = 0u32;
        if unsafe { GetConsoleMode(h_in, &mut in_mode) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut out_mode = 0u32;
        if unsafe { GetConsoleMode(h_out, &mut out_mode) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let in_cp = unsafe { GetConsoleCP() };
        let out_cp = unsafe { GetConsoleOutputCP() };

        // Input: ENABLE_VIRTUAL_TERMINAL_INPUT only (no line input, echo, processed input, mouse, or window input).
        if unsafe { SetConsoleMode(h_in, ENABLE_VIRTUAL_TERMINAL_INPUT) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        // Output: VT processing without auto-newline wrap.
        let want_out = ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN;
        if unsafe { SetConsoleMode(h_out, want_out) } == 0 {
            unsafe { SetConsoleMode(h_in, in_mode) };
            return Err(std::io::Error::last_os_error());
        }
        unsafe {
            SetConsoleCP(CP_UTF8);
            SetConsoleOutputCP(CP_UTF8);
        }
        self.saved = Some(SavedConsole { h_in, h_out, in_mode, out_mode, in_cp, out_cp });
        Ok(())
    }

    fn size(&self) -> Option<(u16, u16)> {
        query_size()
    }

    fn events(&mut self) -> UnboundedReceiver<ConsoleEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let state = Arc::new(CtrlState {
            tx: tx.clone(),
            triggered: AtomicBool::new(false),
            hold: (Mutex::new(false), Condvar::new()),
        });
        *CTRL_STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(state.clone());
        if unsafe { SetConsoleCtrlHandler(Some(ctrl_handler), TRUE) } != 0 {
            self.ctrl_installed = true;
            self.ctrl_state = Some(state);
        }

        let stop = Arc::new(AtomicBool::new(false));
        self.stop_poll = Some(stop.clone());
        let initial = query_size();
        std::thread::spawn(move || {
            let mut last = initial;
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(RESIZE_POLL);
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let cur = query_size();
                if cur.is_some() && cur != last {
                    last = cur;
                    if let Some((rows, cols)) = cur {
                        if tx.send(ConsoleEvent::Resized { rows, cols }).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        rx
    }

    fn name(&self) -> Option<String> {
        let hwnd = unsafe { GetConsoleWindow() } as usize;
        (hwnd != 0).then(|| format!("hwnd:{hwnd:#x}"))
    }
}

/// Raw byte writer to Windows standard output via `WriteFile`.
///
/// Rust's `std::io::Stdout` calls `WriteConsoleW` when stdout is a console, which rejects invalid UTF-8 bytes and
/// multi-byte UTF-8 characters split across writes. Writing raw bytes via `WriteFile` under CP 65001 passes them
/// byte-for-byte to the outer ConPTY / Windows Terminal / conhost decoder.
pub struct WinStdout;

impl Write for WinStdout {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let h = valid_handle(unsafe { GetStdHandle(STD_OUTPUT_HANDLE) })
            .ok_or_else(|| std::io::Error::other("no stdout handle"))?;
        let to_write = buf.len().min(u32::MAX as usize) as u32;
        let mut written = 0u32;
        let ok = unsafe { WriteFile(h, buf.as_ptr(), to_write, &mut written, std::ptr::null_mut()) };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(written as usize)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Hard-terminates `pid` on Windows when `hard` is true.
pub fn kill_tree(pid: u32, hard: bool) {
    if !hard || pid == 0 {
        return;
    }
    let h = unsafe { OpenProcess(PROCESS_TERMINATE, FALSE, pid) };
    if let Some(h) = valid_handle(h) {
        unsafe {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}
