//! `rapp-host open-file <path> [--json]` on Windows (session-resources spec §16).
//!
//! Resolves the default application via `AssocQueryStringW`, refuses apps that execute or install
//! what they open, and opens the file via `ShellExecuteW` on an STA thread (20 s timeout).
//! Never echoes the file path in stdout, stderr, or error reasons.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use rapp_host_core::cli::{exit_code, WorkerEvent};
use serde_json::json;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    AssocQueryStringW, ShellExecuteW, ASSOCF, ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_NOTRUNCATE,
    ASSOCSTR, ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::appid::{app_id, fallback_name};
use crate::win::displays::utf16_slice_to_string;
use crate::win::windows::exe_metadata;

/// How long `open-file` waits for `ShellExecuteW` before giving up (matches macOS).
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);

/// Executables that run, install, script, or unpack what they open (all lower case).
const RUNNERS: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wt.exe",
    "windowsterminal.exe",
    "conhost.exe",
    "openconsole.exe",
    "bash.exe",
    "sh.exe",
    "wsl.exe",
    "git-bash.exe",
    "mintty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "kitty.exe",
    "hyper.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
    "msiexec.exe",
    "regedit.exe",
    "reg.exe",
    "rundll32.exe",
    "control.exe",
    "mmc.exe",
    "javaw.exe",
    "java.exe",
    "py.exe",
    "python.exe",
    "pythonw.exe",
    "node.exe",
    "hh.exe",
    "installutil.exe",
    "certutil.exe",
    "bitsadmin.exe",
    "schtasks.exe",
];

/// Whether `open-file` refuses to open a file whose default handler is `id`.
pub fn runs_what_it_opens(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    RUNNERS.contains(&lower.as_str())
}

/// Whether `id` is Windows' generic "Choose an app" picker rather than a real association.
fn is_no_app_handler(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.is_empty() || lower == "openwith.exe" || lower == "shell32.dll"
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn assoc_query(ext: &str, kind: ASSOCSTR) -> Option<String> {
    let ext_w = to_wide_null(ext);
    let verb_w = to_wide_null("open");
    let flags = ASSOCF(ASSOCF_NOTRUNCATE.0 | ASSOCF_INIT_IGNOREUNKNOWN.0);
    let mut len: u32 = 0;
    let hr = unsafe {
        AssocQueryStringW(
            flags,
            kind,
            PCWSTR(ext_w.as_ptr()),
            PCWSTR(verb_w.as_ptr()),
            None,
            &mut len,
        )
    };
    if len == 0 || hr.is_err() {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let hr = unsafe {
        AssocQueryStringW(
            flags,
            kind,
            PCWSTR(ext_w.as_ptr()),
            PCWSTR(verb_w.as_ptr()),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    };
    if hr.is_err() {
        return None;
    }
    let s = utf16_slice_to_string(&buf).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Extracts a leading `.ext` from `path` (e.g. `".pdf"`), stripping trailing dots/spaces per Windows rules.
fn dot_extension(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    let trimmed = name.trim_end_matches(['.', ' ']);
    let (_, ext) = trimmed.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(format!(".{ext}"))
}

/// Opens `path` with the default app for its extension: `(app_id, display_name)`, or a short
/// error code (`"no app"`, `"runnable"`, `"failed"`) without ever naming the path.
pub fn open_file(path: &str) -> Result<(String, String), &'static str> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err("failed");
    }
    let ext = dot_extension(p).ok_or("no app")?;
    let exe = assoc_query(&ext, ASSOCSTR_EXECUTABLE).ok_or("no app")?;
    let id = app_id(&exe);
    if is_no_app_handler(&id) {
        return Err("no app");
    }
    if runs_what_it_opens(&id) {
        return Err("runnable");
    }
    let name = assoc_query(&ext, ASSOCSTR_FRIENDLYAPPNAME)
        .or_else(|| exe_metadata(&exe).0)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name(&id));

    let path_owned = path.to_string();
    let (tx, rx) = mpsc::channel::<Result<(), &'static str>>();
    std::thread::spawn(move || {
        let sta_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let verb_w = to_wide_null("open");
        let file_w = to_wide_null(&path_owned);
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb_w.as_ptr()),
                PCWSTR(file_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if sta_ok {
            unsafe { CoUninitialize() };
        }
        let code = res.0 as isize;
        let out = if code > 32 {
            Ok(())
        } else if code == 31 {
            // SE_ERR_NOASSOC
            Err("no app")
        } else {
            Err("failed")
        };
        let _ = tx.send(out);
    });

    match rx.recv_timeout(OPEN_TIMEOUT) {
        Ok(Ok(())) => Ok((id, name)),
        Ok(Err(why)) => Err(why),
        Err(_) => Err("failed"),
    }
}

/// CLI entrypoint for `rapp-host open-file <path> [--json]`.
pub fn run_open_file(path: &str, json_mode: bool) -> i32 {
    match open_file(path) {
        Ok((app, name)) => {
            if json_mode {
                println!("{}", json!({ "app": app, "name": name }));
                println!("{}", WorkerEvent::Exit { code: exit_code::OK, reason: "done".into() }.json_line());
            } else {
                println!("{app}\t{name}");
            }
            exit_code::OK
        }
        Err(why) => {
            if json_mode {
                println!("{}", json!({ "error": why }));
                eprintln!("{why}");
                println!(
                    "{}",
                    WorkerEvent::Exit { code: exit_code::RUNTIME, reason: why.into() }.json_line()
                );
            } else {
                println!("open-file: {why}");
                eprintln!("{why}");
            }
            exit_code::RUNTIME
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runners_are_refused_case_insensitively() {
        for id in ["cmd.exe", "CMD.EXE", "PowerShell.exe", "pwsh.exe", "wscript.exe", "msiexec.exe", "python.exe"] {
            assert!(runs_what_it_opens(id), "{id}");
        }
        for id in ["notepad.exe", "msedge.exe", "code.exe", "Acrobat.exe", "Photos.exe"] {
            assert!(!runs_what_it_opens(id), "{id}");
        }
    }

    #[test]
    fn no_app_handlers_are_detected() {
        assert!(is_no_app_handler(""));
        assert!(is_no_app_handler("OpenWith.exe"));
        assert!(is_no_app_handler("shell32.dll"));
        assert!(!is_no_app_handler("notepad.exe"));
    }

    #[test]
    fn dot_extension_trims_windows_trailing_dots_and_spaces() {
        assert_eq!(dot_extension(Path::new(r"C:\work\report.pdf")), Some(".pdf".into()));
        assert_eq!(dot_extension(Path::new(r"C:\work\a.txt. .")), Some(".txt".into()));
        assert_eq!(dot_extension(Path::new(r"C:\work\README")), None);
        assert_eq!(dot_extension(Path::new(r"C:\work\a.")), None);
    }

    #[test]
    fn missing_or_unassociated_files_fail_without_leaking_path() {
        assert_eq!(open_file(r"C:\nonexistent-rapp-secret-path-12345\report.pdf"), Err("failed"));
        let dir = tempfile::tempdir().unwrap();
        let no_ext = dir.path().join("secret-no-ext");
        std::fs::write(&no_ext, "hi").unwrap();
        assert_eq!(open_file(no_ext.to_str().unwrap()), Err("no app"));
        let unknown = dir.path().join("secret.rapp_unknown_ext_99999");
        std::fs::write(&unknown, "hi").unwrap();
        assert_eq!(open_file(unknown.to_str().unwrap()), Err("no app"));
    }
}
