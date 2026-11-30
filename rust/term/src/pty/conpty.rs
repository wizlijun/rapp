//! Direct loader for the bundled `conpty.dll` + `OpenConsole.exe` (probe T1).
//!
//! Using `LoadLibraryExW(<dir>\conpty.dll, LOAD_WITH_ALTERED_SEARCH_PATH)` with `dwFlags = 0` avoids both
//! system `kernel32` ConPTY (which mangles OSC 1 titles and rewrites screen bytes) and `portable-pty`'s
//! hardcoded `PSEUDOCONSOLE_INHERIT_CURSOR` 1 s startup stall.

#![cfg(windows)]

use super::launch_win::join_command_line;
use anyhow::{anyhow, bail, Context};
use std::collections::BTreeMap;
use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, FALSE, HANDLE, HMODULE, INVALID_HANDLE_VALUE, STILL_ACTIVE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Console::{COORD, HPCON};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess, InitializeProcThreadAttributeList,
    TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
    STARTUPINFOEXW,
};

/// Exact error message when bundled `conpty.dll` is missing next to `rapp-term.exe`.
pub const MISSING_DLL: &str = "conpty.dll not found beside rapp-term.exe";

const PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE: usize = 0x0002_0016;

type CreatePseudoConsoleFn = unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut HPCON) -> i32;
type ResizePseudoConsoleFn = unsafe extern "system" fn(HPCON, COORD) -> i32;
type ClosePseudoConsoleFn = unsafe extern "system" fn(HPCON);

struct ConPtyLib {
    module: HMODULE,
    create: CreatePseudoConsoleFn,
    resize: ResizePseudoConsoleFn,
    close: ClosePseudoConsoleFn,
}

// SAFETY: HMODULE and resolved Win32 function pointers are process-wide and thread-safe.
unsafe impl Send for ConPtyLib {}
unsafe impl Sync for ConPtyLib {}

impl Drop for ConPtyLib {
    fn drop(&mut self) {
        if !self.module.is_null() {
            unsafe { FreeLibrary(self.module) };
        }
    }
}

impl ConPtyLib {
    fn load(dll_path: &Path) -> anyhow::Result<Arc<Self>> {
        if !dll_path.is_file() {
            bail!("{MISSING_DLL}");
        }
        let wide: Vec<u16> = dll_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() {
            return Err(std::io::Error::last_os_error())
                .with_context(|| format!("cannot load {}", dll_path.display()));
        }
        let get = |names: &[&[u8]]| -> anyhow::Result<unsafe extern "system" fn() -> isize> {
            for &name in names {
                let p = unsafe { GetProcAddress(module, name.as_ptr()) };
                if let Some(f) = p {
                    return Ok(f);
                }
            }
            bail!("missing ConPTY symbol in {}", dll_path.display());
        };
        let create = match get(&[b"ConptyCreatePseudoConsole\0", b"CreatePseudoConsole\0"]) {
            Ok(f) => unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, CreatePseudoConsoleFn>(f) },
            Err(e) => {
                unsafe { FreeLibrary(module) };
                return Err(e);
            }
        };
        let resize = match get(&[b"ConptyResizePseudoConsole\0", b"ResizePseudoConsole\0"]) {
            Ok(f) => unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, ResizePseudoConsoleFn>(f) },
            Err(e) => {
                unsafe { FreeLibrary(module) };
                return Err(e);
            }
        };
        let close = match get(&[b"ConptyClosePseudoConsole\0", b"ClosePseudoConsole\0"]) {
            Ok(f) => unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, ClosePseudoConsoleFn>(f) },
            Err(e) => {
                unsafe { FreeLibrary(module) };
                return Err(e);
            }
        };
        Ok(Arc::new(ConPtyLib { module, create, resize, close }))
    }
}

/// Path to `conpty.dll` beside the current executable.
pub fn bundled_dll_path() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot find current executable")?;
    let dir = exe.parent().ok_or_else(|| anyhow!(MISSING_DLL))?;
    Ok(dir.join("conpty.dll"))
}

/// A live bundled ConPTY instance.
pub struct ConPty {
    /// Closed at most once (explicitly on shutdown or on drop) while `_lib` is still loaded.
    hpc: Mutex<Option<HPCON>>,
    lib: Arc<ConPtyLib>,
    out_read: Option<File>,
    in_write: Option<File>,
}

// SAFETY: HPCON is an opaque kernel/conpty handle synchronized via `Mutex`.
unsafe impl Send for ConPty {}
unsafe impl Sync for ConPty {}

impl Drop for ConPty {
    fn drop(&mut self) {
        self.close();
    }
}

impl ConPty {
    /// Opens a ConPTY using `conpty.dll` beside the current executable.
    /// Fails with [`MISSING_DLL`] if the bundled DLL is absent.
    pub fn open_beside_exe(cols: u16, rows: u16) -> anyhow::Result<Self> {
        let dll = bundled_dll_path()?;
        Self::open_with_dll(&dll, cols, rows)
    }

    /// Opens a ConPTY using the specified `conpty.dll` path (useful in tests).
    pub fn open_with_dll(dll_path: &Path, cols: u16, rows: u16) -> anyhow::Result<Self> {
        let lib = ConPtyLib::load(dll_path)?;
        let mut in_read: HANDLE = std::ptr::null_mut();
        let mut in_write: HANDLE = std::ptr::null_mut();
        let mut out_read: HANDLE = std::ptr::null_mut();
        let mut out_write: HANDLE = std::ptr::null_mut();
        if unsafe { CreatePipe(&mut in_read, &mut in_write, std::ptr::null(), 0) } == 0 {
            return Err(std::io::Error::last_os_error()).context("CreatePipe(in) failed");
        }
        if unsafe { CreatePipe(&mut out_read, &mut out_write, std::ptr::null(), 0) } == 0 {
            let err = std::io::Error::last_os_error();
            unsafe {
                CloseHandle(in_read);
                CloseHandle(in_write);
            }
            return Err(err).context("CreatePipe(out) failed");
        }
        let size = COORD { X: cols.max(1) as i16, Y: rows.max(1) as i16 };
        let mut hpc: HPCON = 0;
        // dwFlags = 0: no PSEUDOCONSOLE_INHERIT_CURSOR (eliminates the 1 s ESC[6n stall found in T1).
        let hr = unsafe { (lib.create)(size, in_read, out_write, 0, &mut hpc) };
        // Close the ends owned by ConPTY immediately in the parent.
        unsafe {
            CloseHandle(in_read);
            CloseHandle(out_write);
        }
        if hr < 0 {
            unsafe {
                CloseHandle(in_write);
                CloseHandle(out_read);
            }
            bail!("ConptyCreatePseudoConsole failed: HRESULT 0x{:08x}", hr as u32);
        }
        let out_file = unsafe { File::from_raw_handle(out_read as _) };
        let in_file = unsafe { File::from_raw_handle(in_write as _) };
        Ok(ConPty { hpc: Mutex::new(Some(hpc)), lib, out_read: Some(out_file), in_write: Some(in_file) })
    }

    /// Takes the output reader (bytes emitted by ConPTY). May be called once.
    pub fn take_reader(&mut self) -> Option<File> {
        self.out_read.take()
    }

    /// Takes the input writer (bytes sent into ConPTY). May be called once.
    pub fn take_writer(&mut self) -> Option<File> {
        self.in_write.take()
    }

    /// Resizes the pseudo console.
    pub fn resize(&self, cols: u16, rows: u16) -> anyhow::Result<()> {
        let guard = self.hpc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(hpc) = *guard else { return Ok(()) };
        let size = COORD { X: cols.max(1) as i16, Y: rows.max(1) as i16 };
        let hr = unsafe { (self.lib.resize)(hpc, size) };
        if hr < 0 {
            bail!("ConptyResizePseudoConsole failed: HRESULT 0x{:08x}", hr as u32);
        }
        Ok(())
    }

    /// Closes the pseudo console, flushing output and signalling attached processes to exit.
    /// Idempotent and safe to call while a reader thread drains `out_read`.
    pub fn close(&self) {
        let hpc = self.hpc.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(h) = hpc {
            unsafe { (self.lib.close)(h) };
        }
    }

    /// Spawns `program` with `args` attached to this pseudo console.
    /// Sets `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE` for all three standard handles so a redirected
    /// parent stdio never leaks past ConPTY (probe T1).
    pub fn spawn(
        &self,
        program: &str,
        args: &[String],
        cwd: Option<&Path>,
        env_set: &[(String, String)],
        env_unset: &[String],
    ) -> anyhow::Result<ConPtyChild> {
        let guard = self.hpc.lock().unwrap_or_else(|e| e.into_inner());
        let hpc = (*guard).ok_or_else(|| anyhow!("ConPTY is already closed"))?;

        let cmdline = join_command_line(program, args);
        let mut cmd_w: Vec<u16> = OsStr::new(&cmdline).encode_wide().chain(std::iter::once(0)).collect();
        let cwd_w: Option<Vec<u16>> = cwd.map(|p| p.as_os_str().encode_wide().chain(std::iter::once(0)).collect());
        let cwd_ptr = cwd_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        let env_block = build_env_block(env_set, env_unset);

        let mut attr_size: usize = 0;
        unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut attr_size) };
        if attr_size == 0 {
            return Err(std::io::Error::last_os_error()).context("InitializeProcThreadAttributeList size failed");
        }
        let mut attr_buf = vec![0usize; attr_size.div_ceil(std::mem::size_of::<usize>())];
        let attr_list = attr_buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if unsafe { InitializeProcThreadAttributeList(attr_list, 1, 0, &mut attr_size) } == 0 {
            return Err(std::io::Error::last_os_error()).context("InitializeProcThreadAttributeList failed");
        }
        struct AttrGuard(LPPROC_THREAD_ATTRIBUTE_LIST);
        impl Drop for AttrGuard {
            fn drop(&mut self) {
                unsafe { DeleteProcThreadAttributeList(self.0) };
            }
        }
        let _attr_guard = AttrGuard(attr_list);

        if unsafe {
            UpdateProcThreadAttribute(
                attr_list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                hpc as *const c_void,
                std::mem::size_of::<HPCON>(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error()).context("UpdateProcThreadAttribute(PSEUDOCONSOLE) failed");
        }

        let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        si.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        si.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        si.lpAttributeList = attr_list;

        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            CreateProcessW(
                std::ptr::null(),
                cmd_w.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                FALSE,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                env_block.as_ptr().cast(),
                cwd_ptr,
                &si.StartupInfo,
                &mut pi,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error()).context("CreateProcessW failed");
        }
        unsafe { CloseHandle(pi.hThread) };
        Ok(ConPtyChild { handle: pi.hProcess, pid: pi.dwProcessId })
    }
}

/// Builds a Windows UTF-16 `CREATE_UNICODE_ENVIRONMENT` block sorted case-insensitively by variable name.
fn build_env_block(env_set: &[(String, String)], env_unset: &[String]) -> Vec<u16> {
    // Keyed by uppercase name so Windows case-insensitive overrides replace existing entries cleanly.
    let mut map: BTreeMap<String, (OsString, OsString)> = BTreeMap::new();
    for (k, v) in std::env::vars_os() {
        let up = k.to_string_lossy().to_uppercase();
        map.insert(up, (k, v));
    }
    for k in env_unset {
        map.remove(&k.to_uppercase());
    }
    for (k, v) in env_set {
        map.insert(k.to_uppercase(), (OsString::from(k), OsString::from(v)));
    }
    let mut block = Vec::new();
    for (_, (k, v)) in map {
        block.extend(k.encode_wide());
        block.push(b'=' as u16);
        block.extend(v.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

/// A child process running inside a [`ConPty`].
pub struct ConPtyChild {
    handle: HANDLE,
    pid: u32,
}

// SAFETY: A Win32 process handle may be waited on or terminated from any thread.
unsafe impl Send for ConPtyChild {}
unsafe impl Sync for ConPtyChild {}

impl Drop for ConPtyChild {
    fn drop(&mut self) {
        if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.handle) };
        }
    }
}

impl ConPtyChild {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Blocks until the process exits and returns its exit code.
    pub fn wait(&self) -> std::io::Result<u32> {
        let r = unsafe { WaitForSingleObject(self.handle, INFINITE) };
        if r != WAIT_OBJECT_0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut code = 1u32;
        if unsafe { GetExitCodeProcess(self.handle, &mut code) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(code)
    }

    /// Returns `Some(exit_code)` if the process has exited, `None` if still running.
    pub fn try_wait(&self) -> std::io::Result<Option<u32>> {
        let r = unsafe { WaitForSingleObject(self.handle, 0) };
        if r == WAIT_OBJECT_0 {
            let mut code = 1u32;
            if unsafe { GetExitCodeProcess(self.handle, &mut code) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            if code == STILL_ACTIVE as u32 {
                return Ok(None);
            }
            return Ok(Some(code));
        }
        Ok(None)
    }

    /// Forcefully terminates the process.
    pub fn terminate(&self) {
        unsafe { TerminateProcess(self.handle, 1) };
    }
}
