//! The system's proxy setting, for when `rapp update proxy` has not set one (reliability step 1 §5.4).
//! macOS: `scutil --proxy`; Windows: the user's Internet Settings (`reg query`); elsewhere `HTTPS_PROXY`.
//! Every result goes through [`validate_proxy`]; one that does not pass is no proxy.

use crate::fetch::validate_proxy;
use crate::runner::Runner;

/// The proxy the system is set to use for HTTPS, as a curl `--proxy` URL; `None` when it uses none or it
/// cannot be read.
pub fn system_proxy(r: &dyn Runner) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let o = r.run(crate::runner::SCUTIL, &["--proxy".to_string()]).ok().filter(|o| o.code == 0)?;
        parse_scutil(&o.stdout)
    }
    #[cfg(windows)]
    {
        let args = ["query".to_string(), r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings".to_string()];
        let o = r.run(&crate::runner::reg(), &args).ok().filter(|o| o.code == 0)?;
        parse_win_proxy(&o.stdout)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = r;
        from_env(|k| std::env::var(k).ok())
    }
}

/// `host` and an optional port as a URL with `scheme`; an IPv6 host goes in brackets.
fn proxy_url(scheme: &str, host: &str, port: Option<&str>) -> Option<String> {
    let host = host.trim();
    if host.is_empty() || host.starts_with('-') {
        return None;
    }
    let host = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_string() };
    let url = match port.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) if p.bytes().all(|b| b.is_ascii_digit()) => format!("{scheme}://{host}:{p}"),
        Some(_) => return None,
        None => format!("{scheme}://{host}"),
    };
    validate_proxy(&url).ok()
}

/// `scutil --proxy`'s `Key : value` lines: the HTTPS proxy when on, else the HTTP one, else SOCKS.
pub fn parse_scutil(out: &str) -> Option<String> {
    let get = |k: &str| {
        out.lines().find_map(|l| {
            let (key, v) = l.split_once(" : ")?;
            (key.trim() == k).then(|| v.trim())
        })
    };
    let on = |k: &str| get(&format!("{k}Enable")) == Some("1");
    let pick = |k: &str, scheme: &str| {
        if !on(k) {
            return None;
        }
        proxy_url(scheme, get(&format!("{k}Proxy"))?, get(&format!("{k}Port")))
    };
    pick("HTTPS", "http").or_else(|| pick("HTTP", "http")).or_else(|| pick("SOCKS", "socks5h"))
}

/// `reg query …\Internet Settings`: `ProxyServer` when `ProxyEnable` is `0x1`. `ProxyServer` is `host:port`
/// for every protocol, or `http=host:port;https=host:port;…`, where the `https` entry comes first, then `http`.
pub fn parse_win_proxy(out: &str) -> Option<String> {
    let get = |k: &str| {
        out.lines().find_map(|l| {
            let mut it = l.split_whitespace();
            (it.next()? == k).then(|| it.nth(1).map(str::to_string)).flatten()
        })
    };
    if !get("ProxyEnable")?.eq_ignore_ascii_case("0x1") {
        return None;
    }
    let server = get("ProxyServer")?;
    let one = |v: &str| {
        if v.contains("://") {
            return validate_proxy(v).ok();
        }
        let (host, port) = match v.rsplit_once(':') {
            Some((h, p)) if !h.ends_with(':') => (h.trim_start_matches('[').trim_end_matches(']'), Some(p)),
            _ => (v, None),
        };
        proxy_url("http", host, port)
    };
    if !server.contains('=') {
        return one(&server);
    }
    let entry = |proto: &str| {
        server.split(';').find_map(|e| {
            let (k, v) = e.split_once('=')?;
            k.trim().eq_ignore_ascii_case(proto).then(|| v.trim().to_string())
        })
    };
    entry("https").and_then(|v| one(&v)).or_else(|| entry("http").and_then(|v| one(&v)))
}

/// `HTTPS_PROXY`, then `https_proxy`; one without a scheme is `http://`.
pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Option<String> {
    let v = ["HTTPS_PROXY", "https_proxy"].iter().find_map(|k| get(k).filter(|v| !v.trim().is_empty()))?;
    let v = v.trim();
    let url = if v.contains("://") { v.to_string() } else { format!("http://{v}") };
    validate_proxy(&url).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeRunner;
    use crate::runner::Out;

    const SCUTIL_ALL: &str = "<dictionary> {
  ExceptionsList : <array> {
    0 : *.local
    1 : 169.254/16
  }
  FTPPassive : 1
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7891
  HTTPSProxy : proxy.example
  SOCKSEnable : 1
  SOCKSPort : 7892
  SOCKSProxy : 127.0.0.1
}
";

    #[test]
    fn scutil_output_gives_the_proxy() {
        assert_eq!(parse_scutil(SCUTIL_ALL).as_deref(), Some("http://proxy.example:7891"), "HTTPS first");
        let http_only = SCUTIL_ALL.replace("HTTPSEnable : 1", "HTTPSEnable : 0");
        assert_eq!(parse_scutil(&http_only).as_deref(), Some("http://127.0.0.1:7890"), "then HTTP");
        let socks_only = http_only.replace("HTTPEnable : 1", "HTTPEnable : 0");
        assert_eq!(parse_scutil(&socks_only).as_deref(), Some("socks5h://127.0.0.1:7892"), "then SOCKS");
        let v6 = "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSPort : 8080\n  HTTPSProxy : ::1\n}\n";
        assert_eq!(parse_scutil(v6).as_deref(), Some("http://[::1]:8080"));
        let no_port = "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSProxy : 10.0.0.1\n}\n";
        assert_eq!(parse_scutil(no_port).as_deref(), Some("http://10.0.0.1"));
    }

    #[test]
    fn windows_proxy_settings_give_the_proxy() {
        let reg = |server: &str| {
            format!(
                "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\r\n    \
                 IE5_UA_Backup_Flag    REG_SZ    5.0\r\n    ProxyEnable    REG_DWORD    0x1\r\n    \
                 ProxyServer    REG_SZ    {server}\r\n    ProxyOverride    REG_SZ    <local>\r\n"
            )
        };
        assert_eq!(parse_win_proxy(&reg("127.0.0.1:7890")).as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(
            parse_win_proxy(&reg("http=127.0.0.1:7890;https=10.0.0.2:8443;ftp=x:21")).as_deref(),
            Some("http://10.0.0.2:8443"),
            "the HTTPS entry first"
        );
        assert_eq!(parse_win_proxy(&reg("ftp=x:21;http=127.0.0.1:7890")).as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(parse_win_proxy(&reg("http://127.0.0.1:7890")).as_deref(), Some("http://127.0.0.1:7890"));
    }

    #[test]
    fn no_proxy_when_disabled() {
        let off = SCUTIL_ALL.replace("Enable : 1", "Enable : 0");
        assert_eq!(parse_scutil(&off), None);
        assert_eq!(parse_scutil("<dictionary> {\n  HTTPSEnable : 1\n}\n"), None, "on but no host");
        assert_eq!(parse_scutil("<dictionary> {\n  HTTPSEnable : 1\n  HTTPSProxy : -x\n}\n"), None, "not a host");
        assert_eq!(parse_scutil(""), None);

        let win = "    ProxyEnable    REG_DWORD    0x0\r\n    ProxyServer    REG_SZ    127.0.0.1:7890\r\n";
        assert_eq!(parse_win_proxy(win), None);
        assert_eq!(parse_win_proxy("    ProxyEnable    REG_DWORD    0x1\r\n"), None, "on but no server");
        assert_eq!(parse_win_proxy("    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    ftp=x:21\r\n"), None);
        assert_eq!(parse_win_proxy(""), None);

        let env = |vars: &'static [(&'static str, &'static str)]| {
            move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        assert_eq!(from_env(env(&[])), None);
        assert_eq!(from_env(env(&[("HTTPS_PROXY", "")])), None);
        assert_eq!(from_env(env(&[("https_proxy", "127.0.0.1:7890")])).as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(
            from_env(env(&[("HTTPS_PROXY", "socks5h://10.0.0.1:1080"), ("https_proxy", "http://x:1")])).as_deref(),
            Some("socks5h://10.0.0.1:1080")
        );
        assert_eq!(from_env(env(&[("HTTPS_PROXY", "http://bad host:1")])), None);
    }

    /// The one this build reads (macOS: `scutil --proxy`; Windows: `reg query`); a failed read is no proxy.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn the_system_setting_is_read_through_the_runner() {
        #[cfg(target_os = "macos")]
        let (prog, out) = (crate::runner::SCUTIL.to_string(), SCUTIL_ALL.to_string());
        #[cfg(windows)]
        let (prog, out) = (
            crate::runner::reg(),
            "    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    proxy.example:7891\r\n".to_string(),
        );
        let r = FakeRunner::new().on(&prog, move |_| Out::ok(out.clone()));
        assert_eq!(system_proxy(&r).as_deref(), Some("http://proxy.example:7891"));
        assert_eq!(system_proxy(&FakeRunner::new().on(&prog, |_| Out::fail(1, ""))), None);
        assert_eq!(system_proxy(&FakeRunner::new()), None);
    }
}
