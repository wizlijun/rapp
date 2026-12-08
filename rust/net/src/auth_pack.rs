//! A pass pack (auth spec §2): what lets another device's programs go through the key vault of this one. A directory with
//! `env` (environment variables with placeholders), `ca.pem` (the vault's certificate) and maybe `keys` (the hosts the
//! vault has a key for). The service and the command line read it the same way, here.
//!
//! The values of `env` hold the pass: no error, log line or `Debug` of this module shows one.

use std::path::{Path, PathBuf};

/// The most bytes `env`, `ca.pem` and `keys` have together: a pack goes over in one line.
pub const MAX: usize = 32 * 1024;

/// Where the system's root certificates may be, tried in order: macOS and Alpine; Debian, Ubuntu and Arch; SUSE; the RHEL
/// family.
pub const ROOTS: [&str; 4] =
    ["/etc/ssl/cert.pem", "/etc/ssl/certs/ca-certificates.crt", "/etc/ssl/ca-bundle.pem", "/etc/pki/tls/certs/ca-bundle.crt"];

const DIR: &str = "{dir}";
const VAULT: &str = "{vault:";

enum Part {
    Text(String),
    /// `{vault:N}`: where the vault's port N is reached.
    Vault(u16),
    /// `{dir}`: the pack's directory.
    Dir,
}

/// The variables of an `env`, in its order.
pub struct Env(Vec<(String, Vec<Part>)>);

/// What is wrong with an `env`: the line (from 1; 0 is the file as a whole) and why, without anything the line says.
#[derive(Debug, PartialEq)]
pub struct Bad {
    pub line: usize,
    pub why: &'static str,
}

pub fn parse(text: &str) -> Result<Env, Bad> {
    let mut vars: Vec<(String, Vec<Part>)> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let bad = |why| Bad { line: i + 1, why };
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) = line.split_once('=').ok_or_else(|| bad("没有等号"))?;
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(bad("名字不对"));
        }
        if vars.iter().any(|(n, _)| n == name) {
            return Err(bad("这个名字写过了"));
        }
        if value.chars().any(char::is_control) {
            return Err(bad("有控制字符"));
        }
        vars.push((name.to_string(), parts(value).ok_or_else(|| bad("{vault:端口} 写得不对"))?));
    }
    let env = Env(vars);
    if env.ports().is_empty() {
        return Err(Bad { line: 0, why: "没有 {vault:端口}" });
    }
    Ok(env)
}

/// None: a `{vault:` without a port.
fn parts(mut rest: &str) -> Option<Vec<Part>> {
    let mut out = Vec::new();
    loop {
        let at = [rest.find(DIR), rest.find(VAULT)].into_iter().flatten().min();
        let Some(at) = at else {
            out.push(Part::Text(rest.to_string()));
            return Some(out);
        };
        out.push(Part::Text(rest[..at].to_string()));
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix(DIR) {
            out.push(Part::Dir);
            rest = after;
        } else {
            let (port, after) = rest[VAULT.len()..].split_once('}')?;
            // `parse` alone would take a sign.
            let port = port.bytes().all(|b| b.is_ascii_digit()).then(|| port.parse::<u16>().ok())?.filter(|&p| p != 0)?;
            out.push(Part::Vault(port));
            rest = after;
        }
    }
}

impl Env {
    /// The vault's ports it names, sorted, each once.
    pub fn ports(&self) -> Vec<u16> {
        let mut ports: Vec<u16> = self.all().filter_map(|p| if let Part::Vault(n) = p { Some(*n) } else { None }).collect();
        ports.sort_unstable();
        ports.dedup();
        ports
    }

    pub fn uses_dir(&self) -> bool {
        self.all().any(|p| matches!(p, Part::Dir))
    }

    fn all(&self) -> impl Iterator<Item = &Part> {
        self.0.iter().flat_map(|(_, v)| v)
    }

    /// The variables as they are on this device: `dir` is the pack's directory, `addr` where a vault port is reached. Err: the
    /// port `addr` does not know.
    pub fn fill(&self, dir: &str, addr: &dyn Fn(u16) -> Option<String>) -> Result<Vec<(String, String)>, u16> {
        self.0
            .iter()
            .map(|(name, value)| {
                let mut v = String::new();
                for p in value {
                    match p {
                        Part::Text(t) => v.push_str(t),
                        Part::Dir => v.push_str(dir),
                        Part::Vault(n) => v.push_str(&addr(*n).ok_or(*n)?),
                    }
                }
                Ok((name.clone(), v))
            })
            .collect()
    }
}

/// The first of `dir` and the pack's files in it that others may open, with the mode it should have. None when there is none, when
/// `dir` is not there, and off unix.
pub fn too_open(dir: &Path) -> Option<(PathBuf, u32)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let open = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o077 != 0);
        if open(dir) {
            return Some((dir.to_path_buf(), 0o700));
        }
        ["env", "ca.pem", "keys", "roots-plus.pem", "pack.json"].iter().map(|f| dir.join(f)).find(|p| open(p)).map(|p| (p, 0o600))
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        None
    }
}

/// Whether `keys` (a host per line, `*.` for all below one) names the host of `url`.
pub fn has_key(keys: &str, url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    !host.is_empty()
        && keys.lines().map(|l| l.trim().to_ascii_lowercase()).filter(|l| !l.is_empty() && !l.starts_with('#')).any(|k| match k.strip_prefix("*.") {
            Some(base) => host.strip_suffix(base).is_some_and(|sub| sub.len() > 1 && sub.ends_with('.')),
            None => k == host,
        })
}

/// The `keys` of the pack this device may use at `now` (seconds): the one it fetched, or the one it gave itself. `local` is
/// the device's `local/`.
pub fn keys_here(local: &Path, now: u64) -> Option<String> {
    let auth = local.join("auth");
    let given = std::fs::read_dir(auth.join("out")).into_iter().flatten().flatten().map(|e| e.path());
    std::iter::once(auth.join("in")).chain(given).find_map(|dir| {
        let meta: serde_json::Value = crate::config::read_json(&dir.join("pack.json")).ok().flatten()?;
        // With a fingerprint it is another device's.
        (meta["fp"].is_null() && meta["until"].as_u64()? > now).then(|| std::fs::read_to_string(dir.join("keys")).ok()).flatten()
    })
}

/// The certificates a program must trust to reach the vault and everything else: those of the first of `places` that has any,
/// then `ca`. The variables that name this file replace the system's certificates, so the vault's alone would not do.
pub fn roots_plus(places: &[&Path], ca: &str) -> Option<String> {
    let mut all = places.iter().filter_map(|p| std::fs::read_to_string(p).ok()).find(|t| t.contains("-----BEGIN CERTIFICATE-----"))?;
    if !all.ends_with('\n') {
        all.push('\n');
    }
    all.push_str(ca);
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "# 金库\n\nHTTPS_PROXY=http://x:aoc_test@{vault:10255}\r\nNO_PROXY=a,b=c\nSSL_CERT_FILE={dir}/roots-plus.pem\nBOTH={vault:10255} {vault:10256} {dir}{dir} {x} {vault} \"q\"\nEMPTY=\n";

    fn bad(text: &str) -> (usize, &'static str) {
        let b = parse(text).err().unwrap_or_else(|| panic!("taken: {text:?}"));
        (b.line, b.why)
    }

    #[test]
    fn reads_names_and_values_as_they_are() {
        let e = parse(GOOD).ok().unwrap();
        assert_eq!(e.ports(), [10255, 10256]);
        assert!(e.uses_dir());
        assert!(!parse("A={vault:1}").ok().unwrap().uses_dir());
        let got = e.fill("/d", &|p| Some(format!("localhost:{}", p + 1))).unwrap();
        let want = [
            ("HTTPS_PROXY", "http://x:aoc_test@localhost:10256"),
            ("NO_PROXY", "a,b=c"),
            ("SSL_CERT_FILE", "/d/roots-plus.pem"),
            ("BOTH", "localhost:10256 localhost:10257 /d/d {x} {vault} \"q\""),
            ("EMPTY", ""),
        ];
        assert_eq!(got, want.map(|(n, v)| (n.to_string(), v.to_string())));
        assert_eq!(e.fill("/d", &|p| (p != 10256).then(String::new)), Err(10256));
    }

    /// What a placeholder was replaced with is not looked at again.
    #[test]
    fn a_directory_with_braces_stays() {
        let e = parse("A={dir}|{vault:1}").ok().unwrap();
        assert_eq!(e.fill("/{vault:2}/{dir}", &|_| Some("h".into())).unwrap()[0].1, "/{vault:2}/{dir}|h");
    }

    #[test]
    fn says_the_line_and_never_the_value() {
        assert_eq!(bad("A={vault:1}\nsecret"), (2, "没有等号"));
        for name in ["1A", "A B", "", "A-B", "中", " A", "export A"] {
            assert_eq!(bad(&format!("\n{name}=secret")), (2, "名字不对"), "{name}");
        }
        assert_eq!(bad("A={vault:1}\nA=secret"), (2, "这个名字写过了"));
        assert_eq!(bad("A=sec\u{1b}ret"), (1, "有控制字符"));
        for p in ["0", "x", "70000", "", "-1", "+5", " 5"] {
            assert_eq!(bad(&format!("A=secret{{vault:{p}}}")), (1, "{vault:端口} 写得不对"), "{p}");
        }
        assert_eq!(bad("A=secret{vault:1"), (1, "{vault:端口} 写得不对"));
        assert_eq!(bad("A=secret\n"), (0, "没有 {vault:端口}"));
    }

    #[cfg(unix)]
    #[test]
    fn names_what_others_may_open() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let mode = |p: &Path, m: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        let env = t.path().join("env");
        std::fs::write(&env, "").unwrap();
        mode(&env, 0o644);
        mode(t.path(), 0o755);
        assert_eq!(too_open(t.path()), Some((t.path().to_path_buf(), 0o700)));
        mode(t.path(), 0o700);
        assert_eq!(too_open(t.path()), Some((env.clone(), 0o600)));
        mode(&env, 0o610);
        assert_eq!(too_open(t.path()), Some((env.clone(), 0o600)));
        mode(&env, 0o400);
        assert_eq!(too_open(t.path()), None);
        // Not a file of the pack (Finder leaves one like it).
        std::fs::write(t.path().join(".DS_Store"), "").unwrap();
        mode(&t.path().join(".DS_Store"), 0o644);
        assert_eq!(too_open(t.path()), None);
        assert_eq!(too_open(&t.path().join("nope")), None);
    }

    #[test]
    fn a_key_is_for_a_host() {
        let keys = "# 有钥匙的\nmcp.plain.com\n*.Example.com\r\n\n";
        for yes in ["https://mcp.plain.com/mcp", "https://MCP.plain.com:443", "http://a.b.example.com?x", "https://u@mcp.plain.com/"] {
            assert!(has_key(keys, yes), "{yes}");
        }
        for no in ["https://plain.com/mcp", "https://evilexample.com", "https://example.com", "https://mcp.plain.com.evil.io", "", "mcp.plain.com", "https://x.io/mcp.plain.com"] {
            assert!(!has_key(keys, no), "{no}");
        }
    }

    #[test]
    fn keys_of_the_pack_this_device_may_use_now() {
        let t = tempfile::tempdir().unwrap();
        let put = |dir: &str, meta: &str, keys: Option<&str>| {
            let d = t.path().join("auth").join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("pack.json"), meta).unwrap();
            if let Some(k) = keys {
                std::fs::write(d.join("keys"), k).unwrap();
            }
        };
        assert_eq!(keys_here(t.path(), 5), None);
        // Given to another device: not this one's.
        put("out/222222222", r#"{"fp":"ab","until":10}"#, Some("other"));
        assert_eq!(keys_here(t.path(), 5), None);
        put("out/111111111", r#"{"until":10}"#, Some("own"));
        assert_eq!(keys_here(t.path(), 5).as_deref(), Some("own"));
        assert_eq!(keys_here(t.path(), 10), None);
        put("in", r#"{"until":20}"#, None);
        assert_eq!(keys_here(t.path(), 10), None);
        put("in", r#"{"until":20}"#, Some("in"));
        assert_eq!(keys_here(t.path(), 10).as_deref(), Some("in"));
    }

    #[test]
    fn the_systems_roots_then_the_vaults() {
        let t = tempfile::tempdir().unwrap();
        let (none, empty, good) = (t.path().join("none"), t.path().join("empty"), t.path().join("good"));
        std::fs::write(&empty, "# nothing\n").unwrap();
        std::fs::write(&good, "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----").unwrap();
        assert_eq!(
            roots_plus(&[&none, &empty, &good], "CA\n").as_deref(),
            Some("-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\nCA\n")
        );
        assert_eq!(roots_plus(&[&none, &empty], "CA\n"), None);
    }
}
