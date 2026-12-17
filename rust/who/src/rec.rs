//! Ids and record checks (spec §5). `base_check` is all the center service checks; `check_service` and
//! `check_duty` are the CLI's, with reasons in Chinese for whoever wrote the record.

use serde_json::{Map, Value};

/// What an entry's id names: a Host (`host:<device>`) or one of its services (`svc:<device>:<name>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Id {
    Host { device: String },
    Svc { device: String, name: String },
}

impl Id {
    /// The device the entry belongs to.
    pub fn device(&self) -> &str {
        match self {
            Id::Host { device } | Id::Svc { device, .. } => device,
        }
    }
}

/// The id as spec §5.1 / §5.2 shape it, or None.
pub fn parse_id(s: &str) -> Option<Id> {
    if let Some(device) = s.strip_prefix("host:") {
        return is_device(device).then(|| Id::Host { device: device.to_string() });
    }
    let (device, name) = s.strip_prefix("svc:")?.split_once(':')?;
    (is_device(device) && is_short_name(name)).then(|| Id::Svc { device: device.to_string(), name: name.to_string() })
}

pub fn host_id(device: &str) -> String {
    format!("host:{device}")
}

pub fn svc_id(device: &str, name: &str) -> String {
    format!("svc:{device}:{name}")
}

/// A service's or a duty's short name: 1–40 of `[a-z0-9-]`, not starting with `-`.
pub fn is_short_name(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A device number: 9 digits.
pub fn is_device(s: &str) -> bool {
    s.len() == 9 && s.bytes().all(|b| b.is_ascii_digit())
}

/// The center service's check of a write (spec §6.1): the id is well formed, `device` matches it, and a service's
/// `name` matches its short name. Field contents are left to the CLI.
pub fn base_check(id: &str, rec: &Map<String, Value>) -> Result<(), &'static str> {
    let id = parse_id(id).ok_or("bad id")?;
    if rec.get("device").and_then(Value::as_str) != Some(id.device()) {
        return Err("device does not match id");
    }
    if let Id::Svc { name, .. } = &id {
        if rec.get("name").and_then(Value::as_str) != Some(name.as_str()) {
            return Err("name does not match id");
        }
    }
    Ok(())
}

/// How to tell a service is alive (spec §5.2 `check`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// This local port accepts a connection.
    Port(u16),
    /// A terminal with this name (or number) is open.
    Term(String),
    /// This app is running.
    App(String),
    /// A process with this name exists.
    Process(String),
}

impl Check {
    /// An object with exactly one of `port` (1–65535), `term`, `app`, `process` (non-empty text).
    pub fn from_value(v: &Value) -> Option<Check> {
        let o = v.as_object()?;
        if o.len() != 1 {
            return None;
        }
        let (k, v) = o.iter().next()?;
        if k == "port" {
            return u16::try_from(v.as_u64()?).ok().filter(|p| *p != 0).map(Check::Port);
        }
        let s = v.as_str().filter(|s| !s.trim().is_empty())?.to_string();
        match k.as_str() {
            "term" => Some(Check::Term(s)),
            "app" => Some(Check::App(s)),
            "process" => Some(Check::Process(s)),
            _ => None,
        }
    }
}

fn text<'a>(rec: &'a Map<String, Value>, f: &str) -> Option<&'a str> {
    rec.get(f).and_then(Value::as_str).filter(|s| !s.trim().is_empty())
}

/// The key, when `o` is exactly one of `keys` and its value is blank text.
fn empty_one<'a>(o: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    let (k, v) = o.iter().next().filter(|_| o.len() == 1)?;
    (keys.contains(&k.as_str()) && v.as_str().is_some_and(|s| s.trim().is_empty())).then_some(k.as_str())
}

/// The CLI's check of a service record (spec §5.2, §7.2). `device` is the CLI's to fill, so it is only checked when
/// present.
pub fn check_service(rec: &Map<String, Value>) -> Result<(), String> {
    if let Some(d) = rec.get("device") {
        if !d.as_str().is_some_and(is_device) {
            return Err("device 要是 9 位数字的设备编号".into());
        }
    }
    if !rec.get("name").and_then(Value::as_str).is_some_and(is_short_name) {
        return Err("name 要是短名：小写英文、数字和 -，1 到 40 个字，不以 - 开头".into());
    }
    for (f, what) in [("title", "几个字的名字"), ("does", "一句话：能做什么")] {
        if text(rec, f).is_none() {
            return Err(format!("缺 {f}：{what}"));
        }
    }
    match rec.get("runs_in").and_then(Value::as_object) {
        None => return Err("缺 runs_in：在哪跑，term、app、other 三种写一种".into()),
        Some(o) => {
            if let Some(k) = empty_one(o, &["term", "app", "other"]) {
                return Err(format!("runs_in 的 {k} 不能是空的"));
            }
            let ok = o.len() == 1
                && o.iter().all(|(k, v)| ["term", "app", "other"].contains(&k.as_str()) && v.is_string());
            if !ok {
                return Err("runs_in 只写一种：term、app、other 之一，值是一段字".into());
            }
        }
    }
    match rec.get("check") {
        None => return Err("缺 check：怎么确认它活着".into()),
        Some(c) if Check::from_value(c).is_none() => {
            if let Some(k) = c.as_object().and_then(|o| empty_one(o, &["term", "app", "process"])) {
                return Err(format!("check 的 {k} 不能是空的"));
            }
            return Err("check 只写一种：port（1 到 65535）、term、app、process 之一".into());
        }
        Some(_) => {}
    }
    if let Some(p) = rec.get("ports") {
        let ok = p.as_array().is_some_and(|a| a.iter().all(|n| n.as_u64().is_some_and(|n| (1..=65535).contains(&n))));
        if !ok {
            return Err("ports 要是端口号的列表，每个 1 到 65535".into());
        }
    }
    for f in ["input", "output", "start", "how"] {
        if rec.get(f).is_some_and(|v| !v.is_string()) {
            return Err(format!("{f} 要是一段字"));
        }
    }
    if rec.get("duty").is_some_and(|v| !v.as_str().is_some_and(is_short_name)) {
        return Err("duty 要是这台的一条职责的短名".into());
    }
    if rec.get("ask_owner").is_some_and(|v| !v.is_boolean()) {
        return Err("ask_owner 只能是 true 或 false".into());
    }
    Ok(())
}

/// The CLI's check of a duty (spec §5.1, §7.2): a short name, one sentence, and an approval date no later than today.
pub fn check_duty(id: &str, text: &str, approved: &str, today: chrono::NaiveDate) -> Result<(), String> {
    if !is_short_name(id) {
        return Err("职责的短名只能用小写英文、数字和 -，1 到 40 个字，不以 - 开头".into());
    }
    if text.trim().is_empty() {
        return Err("职责要写一句话：这类事归我".into());
    }
    let well_formed = approved.len() == 10
        && approved.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    let day = well_formed.then(|| chrono::NaiveDate::parse_from_str(approved, "%Y-%m-%d").ok()).flatten();
    let Some(day) = day else {
        return Err(format!("批准日期要写成 YYYY-MM-DD，比如 {}", today.format("%Y-%m-%d")));
    };
    if day > today {
        return Err(format!("批准日期 {approved} 还没到，不能晚于今天"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn svc() -> Value {
        json!({"device":"250068177","name":"asr","title":"语音转文字","does":"把录音转成文字",
               "runs_in":{"term":"asr"},"check":{"port":8790},"ports":[8790]})
    }

    #[test]
    fn ids_round_trip() {
        assert_eq!(parse_id("svc:250068177:asr"), Some(Id::Svc { device: "250068177".into(), name: "asr".into() }));
        assert_eq!(parse_id("host:250068177"), Some(Id::Host { device: "250068177".into() }));
        assert_eq!(parse_id(&svc_id("250068177", "asr")), Some(Id::Svc { device: "250068177".into(), name: "asr".into() }));
        assert_eq!(parse_id(&host_id("250068177")), Some(Id::Host { device: "250068177".into() }));
        for bad in ["svc:25006817:asr", "svc:250068177:-a", "svc:250068177:A", "host:x", "svc:250068177:", "svc:250068177:a:b",
                    "host:250068177:asr", "who:250068177", "", "host:2500681770"] {
            assert_eq!(parse_id(bad), None, "{bad}");
        }
        assert!(is_short_name("a-1"));
        assert!(is_short_name(&"a".repeat(40)));
        assert!(!is_short_name(&"a".repeat(41)));
        assert!(!is_short_name(""));
        assert!(!is_short_name("a_b"));
        assert!(is_device("250068177"));
        assert!(!is_device("25006817a"));
    }

    #[test]
    fn base_check_wants_device_match() {
        assert!(base_check("host:250068177", &obj(json!({"device":"250068177"}))).is_ok());
        assert!(base_check("host:250068177", &obj(json!({"device":"111111111"}))).is_err());
        assert!(base_check("host:250068177", &obj(json!({}))).is_err());
        assert!(base_check("host:x", &obj(json!({"device":"250068177"}))).is_err());
        assert!(base_check("svc:250068177:asr", &obj(svc())).is_ok());
        let mut other = svc();
        other["name"] = json!("ocr");
        assert!(base_check("svc:250068177:asr", &obj(other)).is_err());
    }

    #[test]
    fn check_from_value() {
        assert_eq!(Check::from_value(&json!({"port":8790})), Some(Check::Port(8790)));
        assert_eq!(Check::from_value(&json!({"term":"asr"})), Some(Check::Term("asr".into())));
        assert_eq!(Check::from_value(&json!({"app":"Mail"})), Some(Check::App("Mail".into())));
        assert_eq!(Check::from_value(&json!({"process":"ollama"})), Some(Check::Process("ollama".into())));
        for bad in [json!({"port":0}), json!({"port":70000}), json!({"port":"80"}), json!({"term":""}), json!({}),
                    json!({"port":80,"term":"a"}), json!({"pid":1}), json!("port")] {
            assert_eq!(Check::from_value(&bad), None, "{bad}");
        }
    }

    #[test]
    fn check_service_needs_fields() {
        assert_eq!(check_service(&obj(svc())), Ok(()));
        for f in ["title", "does", "runs_in", "check"] {
            let mut r = obj(svc());
            r.remove(f);
            let e = check_service(&r).unwrap_err();
            assert!(e.contains(f), "{f}: {e}");
        }
        let mut both = svc();
        both["runs_in"] = json!({"term":"asr","app":"Mail"});
        assert!(check_service(&obj(both)).is_err());
        for port in [0, 70000] {
            let mut r = svc();
            r["check"] = json!({"port": port});
            assert!(check_service(&obj(r)).unwrap_err().contains("check"));
        }
        let mut bad_name = svc();
        bad_name["name"] = json!("ASR");
        assert!(check_service(&obj(bad_name)).unwrap_err().contains("name"));
        let mut bad_ports = svc();
        bad_ports["ports"] = json!([8790, "x"]);
        assert!(check_service(&obj(bad_ports)).unwrap_err().contains("ports"));
        let mut bad_ask = svc();
        bad_ask["ask_owner"] = json!("yes");
        assert!(check_service(&obj(bad_ask)).unwrap_err().contains("ask_owner"));
    }

    #[test]
    fn blank_values_say_so() {
        for (f, v) in [("runs_in", json!({"term":""})), ("runs_in", json!({"other":"  "})), ("check", json!({"term":""})),
                       ("check", json!({"process":" "}))] {
            let mut r = svc();
            r[f] = v.clone();
            let e = check_service(&obj(r)).unwrap_err();
            assert!(e.contains("不能是空的") && e.starts_with(f), "{v}: {e}");
        }
        let mut two = svc();
        two["runs_in"] = json!({"term":"","app":"Mail"});
        assert!(check_service(&obj(two)).unwrap_err().contains("只写一种"));
    }

    #[test]
    fn port_edges() {
        for p in [1, 65535] {
            assert_eq!(Check::from_value(&json!({"port": p})), Some(Check::Port(p)));
            let mut r = svc();
            r["check"] = json!({"port": p});
            r["ports"] = json!([p]);
            assert_eq!(check_service(&obj(r)), Ok(()), "{p}");
        }
        for p in [0, 65536] {
            let mut r = svc();
            r["ports"] = json!([p]);
            assert!(check_service(&obj(r)).unwrap_err().contains("ports"), "{p}");
        }
    }

    #[test]
    fn check_duty_date() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(check_duty("terms", "这台 Mac 上的终端归我管", "2026-12-14", today), Ok(()));
        assert!(check_duty("terms", "这台 Mac 上的终端归我管", "2026-12-15", today).is_err());
        for bad in ["2026-12-1", "2026/12/14", "14-12-2026", "2026-13-01", ""] {
            assert!(check_duty("terms", "x", bad, today).is_err(), "{bad}");
        }
        assert!(check_duty("Terms", "x", "2026-12-14", today).is_err());
        assert!(check_duty("terms", "  ", "2026-12-14", today).is_err());
    }
}
