//! `rapp screen install|uninstall|status` (macOS): the system parts "follow the screen" needs. Install and
//! uninstall hand the work to `screen-install.sh` inside the app; status asks the screen-only daemon. The
//! decisions are pure, so they test on every system.

use crate::owner::Said;
use serde_json::Value;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum What {
    Install,
    Uninstall,
    Status,
}

pub fn parse(rest: &[String]) -> Result<What, String> {
    match rest {
        [w, extra, ..] if matches!(w.as_str(), "install" | "uninstall" | "status") => Err(format!("多写了：{extra}")),
        [w] if w == "install" => Ok(What::Install),
        [w] if w == "uninstall" => Ok(What::Uninstall),
        [w] if w == "status" => Ok(What::Status),
        [w, ..] => Err(format!("不认识的 rapp screen 子命令：{w}")),
        [] => Err("rapp screen 要接 install、uninstall 或 status".into()),
    }
}

/// Install and uninstall need root, and install needs the person who ran `sudo` as the owner. Returns the
/// owner name to pass to the script (empty for uninstall), or what to say instead.
pub fn root_job(what: What, euid: u32, sudo_user: Option<&str>) -> Result<String, Said> {
    let word = if what == What::Install { "install" } else { "uninstall" };
    if euid != 0 {
        return Err(Said { line: format!("要用 sudo：sudo rapp screen {word}"), err: true, code: 1 });
    }
    if what == What::Uninstall {
        return Ok(String::new());
    }
    match sudo_user {
        Some(u) if !u.is_empty() && u != "root" => Ok(u.to_string()),
        _ => Err(Said {
            line: "要从机主自己的账户用 sudo：sudo rapp screen install".into(),
            err: true,
            code: 1,
        }),
    }
}

/// The owner's name from the owner file's `name=` line.
pub fn owner_name(file: &str) -> Option<String> {
    file.lines().find_map(|l| l.strip_prefix("name=")).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}

/// The four `status` lines: installed, owner, daemon (does its socket answer `status`), hands (session uids;
/// 0 is the login window).
pub fn status_lines(installed: bool, owner: Option<&str>, daemon: &Result<Value, String>) -> Vec<String> {
    let up = matches!(daemon, Ok(r) if r["ok"] == true);
    let hands = match daemon {
        Ok(r) if up => {
            let mut v: Vec<String> =
                r["hands"].as_array().map(|a| a.iter().filter_map(|u| u.as_u64()).map(|u| u.to_string()).collect()).unwrap_or_default();
            v.sort_by_key(|u| u.parse::<u64>().unwrap_or(0));
            v.join(" ")
        }
        _ => String::new(),
    };
    vec![
        format!("installed: {}", if installed { "yes" } else { "no" }),
        format!("owner: {}", owner.unwrap_or("-")),
        format!("daemon: {}", if up { "running" } else { "not running" }),
        format!("hands: {}", if hands.is_empty() { "-" } else { &hands }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses() {
        assert_eq!(parse(&s(&["install"])), Ok(What::Install));
        assert_eq!(parse(&s(&["status"])), Ok(What::Status));
        assert_eq!(parse(&s(&["uninstall", "x"])), Err("多写了：x".into()));
        assert!(parse(&s(&["zz"])).is_err());
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn screen_install_needs_root() {
        let e = root_job(What::Install, 501, Some("bruce")).unwrap_err();
        assert_eq!((e.line.as_str(), e.err, e.code), ("要用 sudo：sudo rapp screen install", true, 1));
        assert_eq!(root_job(What::Uninstall, 501, None).unwrap_err().line, "要用 sudo：sudo rapp screen uninstall");
        assert_eq!(root_job(What::Install, 0, Some("bruce")), Ok("bruce".into()));
        // Real root with no SUDO_USER (or SUDO_USER=root) names nobody as owner.
        assert!(root_job(What::Install, 0, None).is_err());
        assert!(root_job(What::Install, 0, Some("root")).is_err());
        assert_eq!(root_job(What::Uninstall, 0, None), Ok(String::new()));
    }

    #[test]
    fn owner_file() {
        assert_eq!(owner_name("uid=501\nname=bruce\n"), Some("bruce".into()));
        assert_eq!(owner_name("uid=501\n"), None);
    }

    #[test]
    fn status_lines_cases() {
        let up = Ok(json!({"ok":true,"hands":[501,0,502]}));
        assert_eq!(
            status_lines(true, Some("bruce"), &up),
            ["installed: yes", "owner: bruce", "daemon: running", "hands: 0 501 502"]
        );
        let down = Err("连不上 rapp-daemon".to_string());
        assert_eq!(status_lines(false, None, &down), ["installed: no", "owner: -", "daemon: not running", "hands: -"]);
        // A real screen-only daemon reply (daemon.rs status_base): flat fields, hands sorted by uid.
        let real = Ok(json!({"ok":true,"version":"0.15.166","owner":{"uid":501,"name":"bruce"},"data_root":null,
            "data_readable":false,"prelogin":{"running":false,"pid":null,"occupied":false},"hand":true,
            "hands":[0,501],"owner_online":false}));
        assert_eq!(status_lines(true, Some("bruce"), &real)[3], "hands: 0 501");
        let bad = Ok(json!({"ok":false}));
        assert_eq!(status_lines(true, Some("a"), &bad)[2], "daemon: not running");
    }
}
