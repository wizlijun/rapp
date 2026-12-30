//! Version directory layout, sibling executable lookup (never PATH), and local pipe names.

use crate::proto::Mode;
use std::path::{Path, PathBuf};

/// The directory holding `exe` (`<install>\app-<version>`).
/// Handles Windows-style backslash paths even when tested on Unix hosts.
pub fn version_dir_of(exe: &Path) -> Option<PathBuf> {
    if let Some(s) = exe.to_str() {
        if s.contains('\\') && !s.contains('/') {
            let trimmed = s.trim_end_matches('\\');
            let idx = trimmed.rfind('\\')?;
            if idx == 0 {
                return None;
            }
            return Some(PathBuf::from(&trimmed[..idx]));
        }
    }
    exe.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf)
}

/// `<version dir>\<name>.exe` beside `exe`; never resolves through PATH.
pub fn sibling(exe: &Path, name: &str) -> PathBuf {
    let filename = if name.ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    if let Some(dir) = version_dir_of(exe) {
        if let Some(ds) = dir.to_str() {
            if ds.contains('\\') && !ds.contains('/') {
                return PathBuf::from(format!("{ds}\\{filename}"));
            }
        }
        return dir.join(filename);
    }
    PathBuf::from(filename)
}

/// `<install>\app-<version>\rapp-svc.exe` inside the install root; never resolves through PATH.
pub fn install_svc_exe(install: &Path, version: &str) -> PathBuf {
    let ver_dir = crate::install::join_win(install, &format!("app-{version}"));
    crate::install::join_win(&ver_dir, "rapp-svc.exe")
}

/// Pipe name for the local control channel.
/// User mode: `\\.\pipe\rapp-svc.user.<sid>`; system mode: `\\.\pipe\rapp-svc`.
pub fn pipe_name(mode: Mode, user_sid: &str) -> String {
    match mode {
        Mode::User => format!(r"\\.\pipe\rapp-svc.user.{user_sid}"),
        Mode::System => r"\\.\pipe\rapp-svc".to_string(),
    }
}

/// The prelogin security event ledger (`%ProgramData%\rapp\sec`, security patrol spec §7.2.7): written by
/// `rapp-service --prelogin` (SYSTEM), read by the owner's `rapp-service` when it answers `sec_findings`.
/// Must match `rapp_service::sec::ledger::prelogin_dir`.
pub fn sec_dir_of(program_data: &Path) -> PathBuf {
    crate::install::join_win(&crate::install::join_win(program_data, "rapp"), "sec")
}

/// The protected DACL of the prelogin ledger directory, inherited by its files: SYSTEM and Administrators full
/// control, the owner (when a valid SID) read only.
pub fn sec_dir_sddl(owner: Option<&str>) -> String {
    let mut sddl = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)".to_string();
    if let Some(sid) = owner.filter(|s| crate::settings::valid_sid(s)) {
        sddl.push_str(&format!("(A;OICI;FR;;;{sid})"));
    }
    sddl
}

/// Arguments passed when supervising `rapp-service.exe`.
/// Passes `--supervised`, `--resident <system|user>`, and `--prelogin` when `prelogin` is true.
pub fn service_args(mode: Mode, prelogin: bool) -> Vec<String> {
    let resident = match mode {
        Mode::User => "user",
        Mode::System => "system",
    };
    let mut args = vec![
        "--supervised".to_string(),
        "--resident".to_string(),
        resident.to_string(),
    ];
    if prelogin {
        args.push("--prelogin".to_string());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_never_uses_path() {
        let exe = Path::new(r"C:\p q\app-0.1.0\rapp-svc.exe");
        assert_eq!(version_dir_of(exe), Some(PathBuf::from(r"C:\p q\app-0.1.0")));
        assert_eq!(sibling(exe, "rapp-service"), PathBuf::from(r"C:\p q\app-0.1.0\rapp-service.exe"));
        assert_eq!(sibling(exe, "rapp-service.exe"), PathBuf::from(r"C:\p q\app-0.1.0\rapp-service.exe"));
    }

    #[test]
    fn pipe_names() {
        assert_eq!(pipe_name(Mode::User, "S-1-5-21-123-1001"), r"\\.\pipe\rapp-svc.user.S-1-5-21-123-1001");
        assert_eq!(pipe_name(Mode::System, "S-1-5-21-123-1001"), r"\\.\pipe\rapp-svc");
    }

    #[test]
    fn sec_dir_is_beside_the_logs_and_the_owner_only_reads() {
        assert_eq!(sec_dir_of(Path::new(r"C:\ProgramData")), PathBuf::from(r"C:\ProgramData\rapp\sec"));
        let sid = "S-1-5-21-1-2-3-1001";
        assert_eq!(sec_dir_sddl(Some(sid)), format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;{sid})"));
        // No owner, or one that is not a SID, reads nothing.
        assert_eq!(sec_dir_sddl(None), "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
        assert_eq!(sec_dir_sddl(Some("S-1-5-21-1)(A;;FA;;;WD")), "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
    }

    #[test]
    fn service_args_include_resident_and_prelogin() {
        assert_eq!(service_args(Mode::User, false), vec!["--supervised", "--resident", "user"]);
        assert_eq!(service_args(Mode::System, false), vec!["--supervised", "--resident", "system"]);
        assert_eq!(
            service_args(Mode::System, true),
            vec!["--supervised", "--resident", "system", "--prelogin"]
        );
    }
}
