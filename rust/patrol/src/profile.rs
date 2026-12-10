//! The Host's profile (spec 2026-12-10-rapp-host-profile-p1-design §4.1): the `profile` of `rapp-host.json`, written by
//! the owner. Its dates are local dates `YYYY-MM-DD`.

use crate::config::rel;
use chrono::NaiveDate;
use serde_json::Value;
use std::path::Path;

pub const NAME_MAX: usize = 40;
pub const NOTE_MAX: usize = 60;
pub const CALL_MAX: usize = 20;
pub const VERSIONS_MAX: usize = 50;
pub const AVATAR_MAX: u64 = 524_288;

#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub since: NaiveDate,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    pub name: Option<String>,
    /// What the Host calls its owner; the owner writes it.
    pub call: Option<String>,
    pub since: Option<NaiveDate>,
    pub avatar: Option<String>,
    pub versions: Vec<Version>,
}

/// An avatar file that was read and looks like what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Avatar {
    pub tag: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

fn date(v: &Value, name: &str) -> Result<NaiveDate, String> {
    let s = v.as_str().ok_or(format!("{name} 要是 YYYY-MM-DD 的日期"))?;
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|_| s.len() == 10)
        .ok_or(format!("{name} 要写成 YYYY-MM-DD，现在是 {s:?}"))
}

fn text(v: &Value, name: &str, max: usize) -> Result<String, String> {
    let s = v.as_str().ok_or(format!("{name} 要是文字"))?;
    if s.chars().count() > max {
        return Err(format!("{name} 最多 {max} 个字"));
    }
    Ok(s.to_string())
}

impl Profile {
    /// `today` is the local date: a `since` after it is refused.
    pub fn parse(v: &Value, today: NaiveDate) -> Result<Profile, String> {
        let o = v.as_object().ok_or("profile 要是一个 JSON 对象")?;
        let mut p = Profile::default();
        for (k, v) in o {
            match k.as_str() {
                "name" => p.name = Some(text(v, "profile.name", NAME_MAX)?),
                "call" => {
                    let s = text(v, "profile.call", CALL_MAX)?;
                    if s.chars().any(|c| c.is_control()) {
                        return Err("profile.call 不能有换行等控制字符".into());
                    }
                    p.call = Some(s);
                }
                "since" => {
                    let d = date(v, "profile.since")?;
                    if d > today {
                        return Err(format!("profile.since 不能晚于今天（{today}）"));
                    }
                    p.since = Some(d);
                }
                "avatar" => {
                    let s = v.as_str().ok_or("profile.avatar 要是文字")?;
                    rel(Path::new(""), s).map_err(|e| format!("profile.avatar：{e}"))?;
                    p.avatar = Some(s.to_string());
                }
                "versions" => {
                    let a = v.as_array().ok_or("profile.versions 要是列表")?;
                    if a.len() > VERSIONS_MAX {
                        return Err(format!("profile.versions 最多 {VERSIONS_MAX} 条"));
                    }
                    for (i, e) in a.iter().enumerate() {
                        let o = e.as_object().ok_or(format!("profile.versions[{i}] 要是一个 JSON 对象"))?;
                        let (mut since, mut note) = (None, None);
                        for (k, v) in o {
                            match k.as_str() {
                                "since" => {
                                    let n = format!("profile.versions[{i}].since");
                                    let d = date(v, &n)?;
                                    if d > today {
                                        return Err(format!("{n} 不能晚于今天（{today}）"));
                                    }
                                    since = Some(d);
                                }
                                "note" => note = Some(text(v, &format!("profile.versions[{i}].note"), NOTE_MAX)?),
                                _ => return Err(format!("不认识 profile.versions[{i}].{k}")),
                            }
                        }
                        let since = since.ok_or(format!("profile.versions[{i}].since 没写"))?;
                        p.versions.push(Version { since, note: note.unwrap_or_default() });
                    }
                }
                _ => return Err(format!("不认识 profile.{k}")),
            }
        }
        for (i, w) in p.versions.windows(2).enumerate() {
            if w[1].since < w[0].since {
                return Err(format!("profile.versions[{}].since 早于前一条，要从早到晚写", i + 1));
            }
        }
        if let (Some(s), Some(f)) = (p.since, p.versions.first()) {
            if f.since < s {
                return Err("profile.versions[0].since 不能早于入职日 profile.since".into());
            }
        }
        Ok(p)
    }

    /// Where "this period" starts: the last version's `since`, else the start day.
    pub fn period_from(&self) -> Option<NaiveDate> {
        self.versions.last().map(|v| v.since).or(self.since)
    }
}

/// FNV-1a 64 of `bytes`, as 16 lowercase hex digits.
pub fn tag(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The avatar file of `p` in the Host's directory. `Ok(None)` when none is written; `Err` is why the file is no
/// good (missing, too big, not PNG or JPEG): the profile still stands, without an avatar.
pub fn avatar(dir: &Path, p: &Profile) -> Result<Option<Avatar>, String> {
    let Some(name) = &p.avatar else { return Ok(None) };
    let path = rel(dir, name)?;
    let meta = std::fs::metadata(&path).map_err(|e| format!("头像 {name} 读不了：{e}"))?;
    if !meta.is_file() {
        return Err(format!("头像 {name} 不是文件"));
    }
    if meta.len() > AVATAR_MAX {
        return Err(format!("头像 {name} 超过 512 KB"));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("头像 {name} 读不了：{e}"))?;
    if bytes.len() as u64 > AVATAR_MAX {
        return Err(format!("头像 {name} 超过 512 KB"));
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        return Err(format!("头像 {name} 不是 PNG 或 JPEG"));
    };
    Ok(Some(Avatar { tag: tag(&bytes), mime, bytes }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, FILE};
    use serde_json::json;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn full() -> Value {
        json!({"name": "Taichi Mori", "since": "2026-12-04", "avatar": "avatar.png", "versions": [
            {"since": "2026-12-04", "note": "Claude Code，Opus 5.5"},
            {"since": "2026-12-07", "note": "换成 Fable 5.2"}]})
    }

    #[test]
    fn profile_reads_all_fields() {
        let p = Profile::parse(&full(), today()).unwrap();
        assert_eq!(p.name.as_deref(), Some("Taichi Mori"));
        assert_eq!(p.since, Some(d(2026, 12, 4)));
        assert_eq!(p.avatar.as_deref(), Some("avatar.png"));
        assert_eq!(p.versions.len(), 2);
        assert_eq!(p.period_from(), Some(d(2026, 12, 7)));
    }

    #[test]
    fn profile_refuses() {
        let with = |k: &str, v: Value| {
            let mut o = full();
            o[k] = v;
            o
        };
        let cases = vec![
            (with("since", json!("2026/12/04")), "since"),
            (with("since", json!("2026-12-11")), "since"),
            (with("versions", json!([{"since": "2026-12-07", "note": "a"}, {"since": "2026-12-05", "note": "b"}])), "versions[1]"),
            (with("versions", json!([{"since": "2026-12-03", "note": "a"}])), "versions[0]"),
            (with("versions", json!([{"since": "2026-12-11", "note": "x"}])), "versions[0].since"),
            (with("avatar", json!("/x.png")), "avatar"),
            (with("avatar", json!("../x.png")), "avatar"),
            (with("name", json!("名".repeat(41))), "name"),
            (with("versions", json!([{"since": "2026-12-05", "note": "字".repeat(61)}])), "note"),
            (with("versions", json!(vec![json!({"since": "2026-12-05", "note": "a"}); 51])), "versions"),
            (with("zq", json!(1)), "profile.zq"),
            (with("versions", json!([{"since": "2026-12-05", "zq": 1}])), "versions[0].zq"),
        ];
        for (v, field) in cases {
            let e = Profile::parse(&v, today()).unwrap_err();
            assert!(e.contains(field), "{e} / {field}");
        }
        let ok = json!({"name": "名".repeat(40), "versions": vec![json!({"since": "2026-12-05", "note": "字".repeat(60)}); 50]});
        assert!(Profile::parse(&ok, today()).is_ok());
    }

    #[test]
    fn call_parsed_and_limited() {
        let p = Profile::parse(&json!({"call": "峻哥"}), today()).unwrap();
        assert_eq!(p.call.as_deref(), Some("峻哥"));
        assert!(Profile::parse(&json!({"call": "名".repeat(20)}), today()).is_ok());
        let e = Profile::parse(&json!({"call": "名".repeat(21)}), today()).unwrap_err();
        assert!(e.contains("profile.call 最多 20 个字"), "{e}");
        assert!(Profile::parse(&json!({"call": "a\nb"}), today()).is_err());
    }

    #[test]
    fn same_day_versions_are_fine() {
        let v = json!({"versions": [{"since": "2026-12-07", "note": "a"}, {"since": "2026-12-07", "note": "b"}]});
        assert!(Profile::parse(&v, today()).is_ok());
    }

    #[test]
    fn no_since_no_versions_has_no_period() {
        assert_eq!(Profile::parse(&json!({"name": "x"}), today()).unwrap().period_from(), None);
        assert_eq!(Profile::parse(&json!({"since": "2026-12-04"}), today()).unwrap().period_from(), Some(d(2026, 12, 4)));
    }

    #[test]
    fn avatar_problems_do_not_fail_the_config() {
        let t = tempfile::tempdir().unwrap();
        let png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut big = png.clone();
        big.resize(524_289, 0);
        let mut jpg = vec![0xFF, 0xD8, 0xFF];
        jpg.extend_from_slice(b"rest");
        for (name, bytes) in [("big.png", big), ("gif.png", b"GIF89a....".to_vec()), ("ok.png", png.clone()), ("ok.jpg", jpg)] {
            std::fs::write(t.path().join(name), bytes).unwrap();
        }
        for (name, ok) in [("missing.png", false), ("big.png", false), ("gif.png", false), ("ok.png", true), ("ok.jpg", true)] {
            let cfg = json!({"profile": {"avatar": name}});
            std::fs::write(t.path().join(FILE), cfg.to_string()).unwrap();
            let c = Config::load(t.path()).unwrap();
            let r = avatar(t.path(), c.profile.as_ref().unwrap());
            assert_eq!(r.is_ok(), ok, "{name}: {r:?}");
        }
        let c = Config::parse_at(&json!({"profile": {"avatar": "ok.png"}}), today()).unwrap();
        let a = avatar(t.path(), c.profile.as_ref().unwrap()).unwrap().unwrap();
        assert_eq!((a.mime, a.tag.len()), ("image/png", 16));
        let c = Config::parse_at(&json!({"profile": {"avatar": "ok.jpg"}}), today()).unwrap();
        assert_eq!(avatar(t.path(), c.profile.as_ref().unwrap()).unwrap().unwrap().mime, "image/jpeg");
        assert_eq!(avatar(t.path(), &Profile::default()), Ok(None));
    }

    #[test]
    fn tag_is_fnv1a() {
        assert_eq!(tag(b""), "cbf29ce484222325");
        assert_eq!(tag(b"a"), "af63dc4c8601ec8c");
    }

    #[test]
    fn default_json_with_has_profile() {
        let v: Value = serde_json::from_str(&Config::default_json_with("host", today())).unwrap();
        assert_eq!(v["profile"]["name"], "host");
        assert_eq!(v["profile"]["since"], "2026-12-10");
        let c = Config::parse_at(&v, today()).unwrap();
        assert_eq!(c.profile.unwrap().since, Some(today()));
    }

    #[test]
    fn default_json_with_cuts_a_long_name() {
        // A terminal's name may be 64 long; the profile takes 40.
        let long = "名".repeat(64);
        let v: Value = serde_json::from_str(&Config::default_json_with(&long, today())).unwrap();
        assert_eq!(v["profile"]["name"].as_str().unwrap().chars().count(), NAME_MAX);
        assert!(Config::parse_at(&v, today()).is_ok());
    }
}
