//! The pieces of `rapp-service`'s start that differ by how it is run (spec §5.3; macOS system
//! mode, design §5): arguments, "the supervisor went away" (`--supervised`, Windows), the
//! single-instance name and the update cache.
//! No `cfg` here, so all of it is tested on every system.

use std::path::PathBuf;
use tokio::io::AsyncReadExt;

/// How the service is installed / supervised (`--resident <system|user>`): Windows, and macOS
/// system mode (`system` when started by `rapp-daemon` or its LaunchAgent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resident {
    System,
    User,
}

impl Resident {
    pub fn as_str(self) -> &'static str {
        match self {
            Resident::System => "system",
            Resident::User => "user",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Started by `rapp-svc`: stdin is the supervisor's pipe, and its end means stop.
    pub supervised: bool,
    /// Resident mode (`--resident system|user`): Windows, and macOS system mode; omitted on
    /// Linux, the macOS user mode and manual runs.
    pub resident: Option<Resident>,
    /// Pre-login desktop-only instance (Windows system service phase F; macOS `rapp-daemon`).
    pub prelogin: bool,
    /// Pre-login console is currently occupied by another user (`--occupied`, phase F).
    pub occupied: bool,
}

const USAGE_UNIX: &str = "usage: rapp-service [--resident <system|user>] [--prelogin] [--occupied]   (data root: $RAPP_HOME, data-root pointer or ~/rapp)";
const USAGE_WINDOWS: &str =
    r"usage: rapp-service [--supervised] [--resident <system|user>] [--prelogin] [--occupied]   (data root: %RAPP_HOME%, data-root pointer or %USERPROFILE%\rapp)";

/// The arguments after the program name. `windows` is `cfg!(windows)` at the call site.
/// `--resident`, `--prelogin` and `--occupied` work everywhere (macOS system mode runs them from
/// `rapp-daemon`); `--supervised` is Windows only. `Err` is the usage line.
pub fn parse_args(args: &[String], windows: bool) -> Result<Args, String> {
    let usage = || if windows { USAGE_WINDOWS } else { USAGE_UNIX }.to_string();
    let mut parsed = Args::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--supervised" if windows && !parsed.supervised => {
                parsed.supervised = true;
                i += 1;
            }
            "--prelogin" if !parsed.prelogin => {
                parsed.prelogin = true;
                i += 1;
            }
            "--occupied" if !parsed.occupied => {
                parsed.occupied = true;
                i += 1;
            }
            "--resident" if parsed.resident.is_none() => {
                parsed.resident = match args.get(i + 1).map(String::as_str) {
                    Some("system") => Some(Resident::System),
                    Some("user") => Some(Resident::User),
                    _ => return Err(usage()),
                };
                i += 2;
            }
            _ => return Err(usage()),
        }
    }
    if parsed.occupied && !parsed.prelogin {
        return Err(usage());
    }
    Ok(parsed)
}

/// Resolves when `r` reaches end of input or fails. Bytes read are thrown away.
pub async fn closed<R: tokio::io::AsyncRead + Unpin>(mut r: R) {
    let mut buf = [0u8; 256];
    loop {
        match r.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

/// The single-instance name. `prelogin` is false for user sessions, true for the pre-login instance.
pub fn mutex_name(session: u32, prelogin: bool) -> String {
    let mut name = format!(r"Local\com.rapp.service.{session}");
    if prelogin {
        name.push_str(".prelogin");
    }
    name
}

/// Where downloaded updates wait. `system_mode`: installed with the system service
/// (`%ProgramData%\rapp\update`); otherwise `%LOCALAPPDATA%\rapp\update`, else
/// `%USERPROFILE%\AppData\Local\rapp\update`, else the temporary directory's `rapp\update`.
pub fn update_cache_dir_from(env: &dyn Fn(&str) -> Option<PathBuf>, system_mode: bool) -> PathBuf {
    let var = |k: &str| env(k).filter(|p| !p.as_os_str().is_empty());
    let base = if system_mode {
        var("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
    } else {
        var("LOCALAPPDATA")
            .or_else(|| var("USERPROFILE").map(|u| u.join("AppData").join("Local")))
            .unwrap_or_else(std::env::temp_dir)
    };
    base.join("rapp").join("update")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn arguments() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_args(&s(&[]), false).unwrap(), Args::default());
        assert!(parse_args(&s(&["--supervised"]), false).is_err()); // Windows only
        // macOS system mode (rapp-daemon): --prelogin, --occupied, --resident, any order.
        let a = parse_args(&s(&["--prelogin", "--resident", "system"]), false).unwrap();
        assert!(a.prelogin && a.resident == Some(Resident::System) && !a.supervised && !a.occupied);
        assert_eq!(
            parse_args(&s(&["--occupied", "--resident", "system", "--prelogin"]), false).unwrap(),
            Args { supervised: false, resident: Some(Resident::System), prelogin: true, occupied: true }
        );
        assert_eq!(
            parse_args(&s(&["--resident", "user"]), false).unwrap(),
            Args { supervised: false, resident: Some(Resident::User), prelogin: false, occupied: false }
        );
        assert!(parse_args(&s(&["--supervised", "--prelogin"]), false).is_err());
        assert!(parse_args(&s(&["--occupied"]), false).is_err());
        assert!(parse_args(&s(&["--resident"]), false).is_err());
        assert!(parse_args(&s(&["--resident", "other"]), false).is_err());
        assert!(parse_args(&s(&["--prelogin", "--prelogin"]), false).is_err());
        assert_eq!(parse_args(&s(&["x"]), false).unwrap_err(), USAGE_UNIX);
        assert!(USAGE_UNIX.contains("--prelogin") && !USAGE_UNIX.contains("--supervised"));

        assert_eq!(parse_args(&s(&[]), true).unwrap(), Args::default());
        assert_eq!(
            parse_args(&s(&["--supervised"]), true).unwrap(),
            Args { supervised: true, resident: None, prelogin: false, occupied: false }
        );
        assert_eq!(
            parse_args(&s(&["--supervised", "--resident", "user"]), true).unwrap(),
            Args { supervised: true, resident: Some(Resident::User), prelogin: false, occupied: false }
        );
        assert_eq!(
            parse_args(&s(&["--supervised", "--resident", "system", "--prelogin"]), true).unwrap(),
            Args { supervised: true, resident: Some(Resident::System), prelogin: true, occupied: false }
        );
        assert_eq!(
            parse_args(&s(&["--supervised", "--resident", "system", "--prelogin", "--occupied"]), true).unwrap(),
            Args { supervised: true, resident: Some(Resident::System), prelogin: true, occupied: true }
        );
        assert!(parse_args(&s(&["--occupied"]), true).is_err());
        assert!(parse_args(&s(&["--resident"]), true).is_err());
        assert!(parse_args(&s(&["--resident", "other"]), true).is_err());
        assert!(parse_args(&s(&["--supervised", "--supervised"]), true).is_err());
        assert!(parse_args(&s(&["--prelogin", "--prelogin"]), true).is_err());
        assert_eq!(
            parse_args(&s(&["x"]), true).unwrap_err(),
            USAGE_WINDOWS
        );
    }

    #[tokio::test]
    async fn closed_waits_for_end_of_input() {
        // Review Focus 5: input alone is not the end; only the pipe closing is.
        let (mut w, r) = tokio::io::duplex(64);
        let c = tokio::spawn(closed(r));
        w.write_all(b"junk\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!c.is_finished());
        drop(w);
        tokio::time::timeout(Duration::from_secs(1), c).await.expect("closed finishes").unwrap();
    }

    #[test]
    fn names() {
        assert_eq!(mutex_name(3, false), r"Local\com.rapp.service.3");
        assert_eq!(mutex_name(0, true), r"Local\com.rapp.service.0.prelogin");
    }

    #[test]
    fn cache_dirs() {
        let (p, l, u) = (Path::new("P"), Path::new("L"), Path::new("U"));
        let env = |vars: Vec<(&'static str, PathBuf)>| move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        let all = || vec![("ProgramData", p.to_path_buf()), ("LOCALAPPDATA", l.to_path_buf()), ("USERPROFILE", u.to_path_buf())];
        let update = |b: &Path| b.join("rapp").join("update");

        assert_eq!(update_cache_dir_from(&env(all()), true), update(p));
        let no_program_data = vec![("LOCALAPPDATA", l.to_path_buf()), ("USERPROFILE", u.to_path_buf())];
        assert_eq!(update_cache_dir_from(&env(no_program_data), true), update(Path::new(r"C:\ProgramData")));
        assert_eq!(update_cache_dir_from(&env(all()), false), update(l));
        let no_local = vec![("USERPROFILE", u.to_path_buf())];
        assert_eq!(update_cache_dir_from(&env(no_local), false), u.join("AppData").join("Local").join("rapp").join("update"));
        let empty: Vec<(&'static str, PathBuf)> = vec![];
        assert_eq!(update_cache_dir_from(&env(empty), false), update(&std::env::temp_dir()));
    }
}
