//! `term.json`: whether terminal sessions are allowed, whether program status (`programStatus`) is read, whether
//! programs may say how to take them up again (`programResume`), whether shells start through the shell hook
//! (`shellHook`), whether the terminals' timelines are kept (`history`), and the order of the terminal apps (`apps`).
//! The `tmux` and `targets` of older versions are ignored.

use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

/// What every request says while terminal sessions are off.
pub const OFF: &str = "terminal sessions are off";
/// Why a `term.json` that cannot be used is refused (the reason never carries the file's content).
pub const INVALID: &str = "term.json is invalid";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TermConfig {
    pub allow: bool,
    /// Answer the OSC 7501 probe and track program status.
    #[serde(rename = "programStatus")]
    pub program_status: bool,
    /// Give programs an OSC 7577 token and take their reports. Nothing on Windows yet.
    #[serde(rename = "programResume")]
    pub program_resume: bool,
    /// Start zsh, bash and fish through the shell hook, which reports the directory, venv and command.
    #[serde(rename = "shellHook")]
    pub shell_hook: bool,
    /// Keep what is said in the terminals and the screens their programs stop with (`pty::record`). The one that is looked at
    /// while a terminal runs. Nothing on Windows yet.
    pub history: bool,
    /// The terminal apps in the order a person put them; the first one there is opens new terminals. Empty: never
    /// ordered. Anything in it that is no name is passed over: an order never makes terminals unusable.
    #[serde(deserialize_with = "names", skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    /// AI tools started in a terminal are told how to reach this device's Host (reliability step 1 §10). On unless false.
    #[serde(rename = "hostHint")]
    pub host_hint: bool,
    /// The person's own words for it, in place of rApp's (`ai_start::HOST_HINT`); none that is not a string.
    #[serde(rename = "hostHintText", deserialize_with = "text", skip_serializing_if = "Option::is_none")]
    pub host_hint_text: Option<String>,
    /// The person's own rows of the table (`ai_start::hint_row`), kept as written: one that is no row is passed over there.
    #[serde(rename = "hostHintTools", deserialize_with = "rows", skip_serializing_if = "Vec::is_empty")]
    pub host_hint_tools: Vec<serde_json::Value>,
}

fn text<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_str().map(String::from))
}

fn rows<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<serde_json::Value>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_array().cloned().unwrap_or_default())
}

fn names<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect())
}

impl Default for TermConfig {
    fn default() -> TermConfig {
        TermConfig {
            allow: true,
            program_status: true,
            program_resume: true,
            shell_hook: true,
            history: true,
            apps: Vec::new(),
            host_hint: true,
            host_hint_text: None,
            host_hint_tools: Vec::new(),
        }
    }
}

/// The `term.json` next to the `term` directory.
pub fn beside(term_dir: &Path) -> PathBuf {
    term_dir.parent().unwrap_or(term_dir).join("term.json")
}

/// Read `path`. No file is the default; a file that cannot be read or is not JSON is an error whose text says why
/// and nothing of what the file holds.
pub fn load(path: &Path) -> Result<TermConfig, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(TermConfig::default()),
        Err(e) => return Err(format!("{INVALID}: cannot read it ({})", e.kind())),
    };
    // serde_json's own message can quote the offending value, so only its category is kept.
    serde_json::from_str(&text).map_err(|e| format!("{INVALID}: not the expected JSON ({:?})", e.classify()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_status_defaults_on_and_reads_camel_case() {
        assert!(TermConfig::default().program_status);
        let (_d, p) = write(r#"{"allow":true}"#);
        assert!(load(&p).unwrap().program_status);
        let (_d, p) = write(r#"{"programStatus":false}"#);
        let c = load(&p).unwrap();
        assert!(!c.program_status && c.allow);
    }

    #[test]
    fn program_resume_defaults_on_and_reads_camel_case() {
        assert!(TermConfig::default().program_resume);
        let (_d, p) = write(r#"{"allow":true}"#);
        assert!(load(&p).unwrap().program_resume);
        let (_d, p) = write(r#"{"programResume":false}"#);
        let c = load(&p).unwrap();
        assert!(!c.program_resume && c.allow && c.program_status);
        assert!(serde_json::to_string(&c).unwrap().contains(r#""programResume":false"#));
    }

    #[test]
    fn config_shell_hook_defaults_on() {
        assert!(TermConfig::default().shell_hook);
        let (_d, p) = write(r#"{"allow":true}"#);
        assert!(load(&p).unwrap().shell_hook);
        let (_d, p) = write(r#"{"shellHook":false}"#);
        let c = load(&p).unwrap();
        assert!(!c.shell_hook && c.allow && c.program_status);
        assert!(serde_json::to_string(&c).unwrap().contains(r#""shellHook":false"#));
    }

    #[test]
    fn history_defaults_on() {
        assert!(TermConfig::default().history);
        let (_d, p) = write(r#"{"allow":true}"#);
        assert!(load(&p).unwrap().history);
        let (_d, p) = write(r#"{"history":false}"#);
        let c = load(&p).unwrap();
        assert_eq!(c, TermConfig { history: false, ..Default::default() });
        assert!(serde_json::to_string(&c).unwrap().contains(r#""history":false"#));
    }

    #[test]
    fn apps_are_read_and_a_bad_one_is_no_order() {
        let apps = |text: &str| {
            let (_d, p) = write(text);
            let c = load(&p).expect(text);
            assert!(c.allow, "{text}");
            c.apps
        };
        assert_eq!(apps(r#"{"apps":["Ghostty","Terminal"]}"#), ["Ghostty", "Terminal"]);
        assert_eq!(apps(r#"{"apps":[1,"iTerm"]}"#), ["iTerm"]);
        for none in ["{}", r#"{"apps":5}"#, r#"{"apps":null}"#, r#"{"apps":{"a":1}}"#] {
            assert!(apps(none).is_empty(), "{none}");
        }
        assert!(!serde_json::to_string(&TermConfig::default()).unwrap().contains("apps"));
    }

    /// Reliability step 1 §10.7: on unless false; the person's words and rows kept as written, through a save too.
    #[test]
    fn the_host_line_is_on_and_kept_as_written() {
        let (_d, p) = write(r#"{"hostHint":false,"hostHintText":"Ask.","hostHintTools":[{"tool":"x","how":"arg","name":"--s"},5]}"#);
        let c = load(&p).unwrap();
        assert!(!c.host_hint && c.allow);
        assert_eq!(c.host_hint_text.as_deref(), Some("Ask."));
        assert_eq!(c.host_hint_tools.len(), 2);
        let back: TermConfig = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        // Not a string, not a list: as if not written, the file still good.
        let (_d, p) = write(r#"{"hostHintText":3,"hostHintTools":{"a":1}}"#);
        let c = load(&p).unwrap();
        assert!(c.host_hint && c.host_hint_text.is_none() && c.host_hint_tools.is_empty());
        assert!(!serde_json::to_string(&TermConfig::default()).unwrap().contains("hostHintText"));
    }

    #[test]
    fn beside_is_next_to_the_term_dir() {
        assert_eq!(beside(Path::new("/r/local/term")), PathBuf::from("/r/local/term.json"));
    }

    fn write(text: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("term.json");
        std::fs::write(&p, text).unwrap();
        (d, p)
    }

    #[test]
    fn a_missing_file_is_the_default_and_the_default_allows() {
        let d = tempfile::tempdir().unwrap();
        let c = load(&d.path().join("term.json")).unwrap();
        assert_eq!(c, TermConfig::default());
        assert!(c.allow && c.program_status && c.program_resume && c.shell_hook && c.history && c.host_hint && c.apps.is_empty());
    }

    #[test]
    fn a_file_round_trips_and_unknown_fields_are_ignored() {
        let (_d, p) = write(r#"{"allow":false,"later":1}"#);
        let c = load(&p).unwrap();
        assert!(!c.allow);
        let out = serde_json::to_string(&c).unwrap();
        assert!(!out.contains("later"));
        assert_eq!(serde_json::from_str::<TermConfig>(&out).unwrap(), c);
    }

    #[test]
    fn old_fields_are_ignored() {
        let (_d, p) = write(r#"{"allow":true,"tmux":"/x","targets":[{"name":"g","target":"me@g"}]}"#);
        assert!(load(&p).unwrap().allow);
        // A target that used to be refused is just as unused now.
        let (_d, p) = write(r#"{"targets":[{"name":"a:b","target":"-oProxyCommand=x"}]}"#);
        assert!(load(&p).unwrap().allow);
    }

    #[test]
    fn bad_files_are_refused_without_quoting_them() {
        for f in ["{not json", "[1]", r#"{"allow":"yes"}"#] {
            let (_d, p) = write(f);
            let e = load(&p).expect_err(f);
            assert!(e.starts_with(INVALID), "{e}");
            assert!(!e.contains(f), "{e}");
        }
    }
}
