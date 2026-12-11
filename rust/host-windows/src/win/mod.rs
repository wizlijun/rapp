//! Windows platform backend (all `unsafe`, Win32, DXGI, D3D11, and WinRT calls live here).

#[cfg(windows)]
pub mod apps;
#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod d3d;
#[cfg(windows)]
pub mod dda;
#[cfg(windows)]
pub mod displays;
#[cfg(windows)]
pub mod ime;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod lock;
#[cfg(windows)]
pub mod ocr;
#[cfg(windows)]
pub mod open_file;
#[cfg(windows)]
pub mod platform;
#[cfg(windows)]
pub mod svc;
#[cfg(windows)]
pub mod uia;
#[cfg(windows)]
pub mod wgc;
#[cfg(windows)]
pub mod windows;

#[cfg(not(windows))]
pub fn run_main() -> i32 {
    eprintln!("rapp-host: 只支持 Windows");
    2
}

#[cfg(windows)]
pub fn run_main() -> i32 {
    use std::io::{self, BufReader};
    use std::sync::Arc;

    use rapp_host_core::{SystemClock, WorkerIo};
    use ::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use ::windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };

    // Per-Monitor-V2 DPI awareness before any window/monitor API call (Plan D Constraint).
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("secure-helper") {
        let code = crate::helper::server::run_secure_helper(&args[1..]);
        if com_ok {
            unsafe { CoUninitialize() };
        }
        return code;
    }
    let env = |k: &str| std::env::var(k).ok();
    if args.first().map(String::as_str) == Some("stay-awake") {
        if let Ok(rapp_host_core::cli::HostCommand::StayAwake { json }) =
            rapp_host_core::cli::parse_host_arguments(&args, &env)
        {
            let code = lock::run_stay_awake(json);
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return code;
        }
    }
    if args.first().map(String::as_str) == Some("open-file") {
        if let Ok(rapp_host_core::cli::HostCommand::OpenFile { path, json }) =
            rapp_host_core::cli::parse_host_arguments(&args, &env)
        {
            let code = open_file::run_open_file(&path, json);
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return code;
        }
    }
    if args.first().map(String::as_str) == Some("list-installed") {
        if let Ok(rapp_host_core::cli::HostCommand::ListInstalled { json }) =
            rapp_host_core::cli::parse_host_arguments(&args, &env)
        {
            let code = apps::run_list_installed(json);
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return code;
        }
    }
    let platform = Arc::new(platform::WindowsPlatform::new());
    let io = WorkerIo {
        stdin: Box::new(BufReader::new(io::stdin())),
        stdout: Box::new(io::stdout()),
        stderr: Box::new(io::stderr()),
    };
    let clock = Arc::new(SystemClock);
    let code = rapp_host_core::run(&args, &env, platform, io, clock);

    if com_ok {
        unsafe { CoUninitialize() };
    }
    code
}
