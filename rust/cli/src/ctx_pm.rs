//! The project manager (项目经理): each project's responsible Host, named by its device's id. It is kept in the center
//! service's `context` document beside the project's repo (`projects.<id>.pm`), so every device of the key reads
//! the same one. `rapp ctx pm` sets, clears and shows it; `rapp ctx ls` shows it beside the context; `rapp host send --project`
//! sends to its Host. Only the id is kept: the device's name, its Host's name and whether it is online are asked each time.

use crate::center::Why;
use crate::ctx_store::{pick, Project};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// How long one device is asked for its terminals, to find its Host's name and whether it is online.
const LOOK_WAIT: Duration = Duration::from_secs(8);

/// The usage line for a device id that is not one.
pub const BAD_ID: &str = "设备号是 9 位数字，比如 250068177；rapp hosts 列出各设备的设备号";

/// The project manager's device id in the `context` document, by project id. Only well-formed ids count.
pub fn pms_from(data: &Value) -> BTreeMap<String, String> {
    let Some(projects) = data.get("projects").and_then(Value::as_object) else { return BTreeMap::new() };
    projects
        .iter()
        .filter_map(|(id, e)| {
            let d = e.get("pm")?.as_str()?;
            rapp_net::crypto::is_valid_id(d).then(|| (id.clone(), d.to_string()))
        })
        .collect()
}

/// `doc` with the project's `pm` set to `device`, or removed for None; every other project and field stays. A null or
/// non-object document starts as `{"v":1,"projects":{}}`; removing from a project that has nothing else leaves it empty.
pub fn change_pm(doc: Value, id: &str, device: Option<&str>) -> Value {
    let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "projects": {}}) };
    if !doc.get("projects").is_some_and(Value::is_object) {
        doc["projects"] = json!({});
    }
    match device {
        Some(d) => {
            let slot = &mut doc["projects"][id];
            if !slot.is_object() {
                *slot = json!({});
            }
            slot["pm"] = json!(d);
        }
        None => {
            if let Some(o) = doc["projects"].get_mut(id).and_then(Value::as_object_mut) {
                o.remove("pm");
            }
        }
    }
    doc
}

/// What is known about a project manager now. None: not known (not asked, or no answer).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pm {
    pub device: String,
    pub device_name: Option<String>,
    pub host_name: Option<String>,
    pub online: Option<bool>,
    /// It is this device.
    pub here: bool,
}

impl Pm {
    pub fn json(&self) -> Value {
        json!({"device": self.device, "device_name": self.device_name, "host_name": self.host_name, "online": self.online, "here": self.here})
    }

    /// One line: the Host's name, the device's name and id, whether it is online.
    pub fn words(&self) -> String {
        let plain = crate::say::plain;
        let dev = match &self.device_name {
            Some(n) if n != &self.device => format!("{}（{}）", plain(n), self.device),
            _ => self.device.clone(),
        };
        let here = if self.here { "，就是这台" } else { "" };
        let state = match (self.online, &self.host_name) {
            (Some(false), _) => "，不在线".to_string(),
            (Some(true), None) => "，在线，但没有在岗的 Host".to_string(),
            (Some(true), Some(_)) => "，在线".to_string(),
            (None, _) => "，不知道在不在线".to_string(),
        };
        match &self.host_name {
            Some(h) => format!("{} · {dev}{here}{state}", plain(h)),
            None => format!("{dev}{here}{state}"),
        }
    }

    /// The line `rapp ctx ls` adds under the project's name.
    pub fn line(&self) -> String {
        format!("项目经理    {}", self.words())
    }
}

/// The line under a project's name in `ls` output: `text` with `line` put after its first line.
pub fn put_under_name(text: &str, line: &str) -> String {
    match text.split_once('\n') {
        Some((first, rest)) => format!("{first}\n{line}\n{rest}"),
        None => format!("{text}\n{line}"),
    }
}

/// The names the center service keeps for the devices of the key, by id. Err: not asked (an old service has none).
pub(crate) async fn center_devices(url: &str) -> Result<BTreeMap<String, String>, Why> {
    let all = crate::center::get_path(url, "/devices/v1/all").await?;
    Ok(all["devices"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, d)| Some((id.clone(), d["name"].as_str()?.to_string())))
        .collect())
}

/// What a `term_ls` answer says of the device: whether it is online (None: not known), its Host's name, its name.
pub fn from_term_ls(r: &Value) -> (Option<bool>, Option<String>, Option<String>) {
    let name = r["device_name"].as_str().filter(|n| !n.is_empty()).map(String::from);
    if r["ok"] != true {
        let online = match r["error"].as_str() {
            Some("offline" | "unknown device" | "old device") => Some(false),
            _ => None,
        };
        return (online, None, name);
    }
    let host = r["terms"].as_array().into_iter().flatten().find(|t| t["host_agent"] == true).and_then(|t| t["name"].as_str()).map(String::from);
    (Some(true), host, name)
}

/// Asks this device's service for the terminals of `device` (this one: `here`) and fills in what the answer says.
async fn look(device: &str, here: bool, names: &BTreeMap<String, String>) -> Pm {
    let cmd = if here { json!({"cmd": "term_ls"}) } else { json!({"cmd": "term_ls", "device": device}) };
    let (online, host_name, said_name) = match crate::ipc::call(cmd, LOOK_WAIT).await {
        Ok(r) => from_term_ls(&r),
        Err(_) => (None, None, None),
    };
    let device_name = names.get(device).cloned().or(said_name).filter(|n| n != device);
    Pm { device: device.to_string(), device_name, host_name, online, here }
}

/// Each of `devices` looked up at the same time, by id.
pub(crate) async fn look_all(devices: BTreeSet<String>, center: Option<&str>) -> BTreeMap<String, Pm> {
    if devices.is_empty() {
        return BTreeMap::new();
    }
    let names = match center {
        Some(url) => center_devices(url).await.unwrap_or_default(),
        None => BTreeMap::new(),
    };
    let own = crate::ctx_store::own_device_id(&crate::ipc::local_dir());
    let asks = devices.into_iter().map(|d| {
        let here = own.as_deref() == Some(d.as_str());
        let names = &names;
        async move { (d.clone(), look(&d, here, names).await) }
    });
    let mut out = BTreeMap::new();
    for (d, pm) in join_all(asks).await {
        out.insert(d, pm);
    }
    out
}

/// All of `futs` at the same time, their results in order.
async fn join_all<F: std::future::Future>(futs: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut set: Vec<std::pin::Pin<Box<F>>> = futs.into_iter().map(Box::pin).collect();
    let mut out: Vec<Option<F::Output>> = (0..set.len()).map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut left = false;
        for (i, f) in set.iter_mut().enumerate() {
            if out[i].is_none() {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => out[i] = Some(v),
                    std::task::Poll::Pending => left = true,
                }
            }
        }
        if left { std::task::Poll::Pending } else { std::task::Poll::Ready(()) }
    })
    .await;
    out.into_iter().map(|o| o.expect("every one ran to its end")).collect()
}

/// Why a project manager was not set, cleared or found: the error code and the lines.
#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub code: &'static str,
    pub line: String,
    pub project: Option<Project>,
}

fn refusal(code: &'static str, line: String) -> Refusal {
    Refusal { code, line, project: None }
}

/// The line for a center service that could not be asked, for `what` (a verb phrase).
pub(crate) fn unreachable(why: &Why, what: &str) -> Refusal {
    let said = crate::say::plain(&why.to_string());
    match why {
        // Without a center service this device has no key group to share it with: not allowed, not offline.
        Why::NoCenter => refusal(
            "no_center",
            format!("{said}，{what}。\n项目经理记在中心服务上，只有同一把钥匙、用着同一个中心服务的设备能设、能看。"),
        ),
        Why::TooOld => refusal("center_unreachable", format!("{said}，{what}。先升级中心服务。")),
        _ => refusal("center_unreachable", format!("{said}，{what}。连上以后再试一次。")),
    }
}

/// The center service's address and the project `word` names there.
pub(crate) async fn project_at(word: &str, what: &str) -> Result<(String, Project), Refusal> {
    let center = crate::center::url().await;
    let url = center.clone().map_err(|why| unreachable(&why, what))?;
    let (all, no_projects) = crate::ctx::known_projects(&rapp_net::config::home(), &center).await;
    match pick(&all, word) {
        Ok(p) => Ok((url, p.clone())),
        Err(why) => {
            let (code, line) = crate::ctx::pick_failure(Some(word), &all, &why, no_projects.as_ref());
            Err(refusal(code, line))
        }
    }
}

/// The project manager of `project` on record now; None: it has none.
pub(crate) async fn pm_of(url: &str, project: &Project, what: &str) -> Result<Option<String>, Refusal> {
    let (_, data) = crate::center::get_doc(url, "context").await.map_err(|why| unreachable(&why, what))?;
    Ok(pms_from(&data).remove(&project.id))
}

/// What to type to set one, safe to paste: the name when it is a plain word, otherwise the id.
pub fn set_hint(p: &Project) -> String {
    let word = !p.name.is_empty() && !p.name.starts_with('-') && p.name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    format!("rapp ctx pm {} <设备号>", crate::say::plain(if word { &p.name } else { &p.id }))
}

/// The refusal for a project without a project manager.
pub fn none_yet(p: &Project) -> Refusal {
    Refusal {
        code: "no_pm",
        line: format!("{} 还没有项目经理。\n设一个：{}（设备号用 rapp hosts 看）", crate::say::plain(&p.name), set_hint(p)),
        project: Some(p.clone()),
    }
}

/// Whether `device` may be made a project manager: this device, or one the center service of the key knows. Err says why not.
pub fn may_be_pm(device: &str, own: Option<&str>, known: &BTreeMap<String, String>) -> Result<(), String> {
    if own == Some(device) || known.contains_key(device) {
        return Ok(());
    }
    Err(format!(
        "设备号 {device} 不是这把钥匙下的设备，没有设。\n项目经理只能是同一把钥匙下的设备；rapp hosts 列出它们的设备号。"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_well_formed_pms() {
        let data = json!({"v":1,"projects":{
            "a":{"repo":"r","pm":"250068177"},
            "b":{"pm":"12345"},
            "c":{"pm":250068177},
            "d":{"repo":"r2"},
            "e":"not an object"}});
        assert_eq!(pms_from(&data), BTreeMap::from([("a".to_string(), "250068177".to_string())]));
        assert!(pms_from(&json!(null)).is_empty());
        assert!(pms_from(&json!({"projects":[]})).is_empty());
    }

    #[test]
    fn setting_and_clearing_keep_everything_else() {
        let doc = json!({"v":1,"x":true,"projects":{"a":{"repo":"r","devices":["1"]},"b":{"repo":"s"}}});
        let set = change_pm(doc.clone(), "a", Some("250068177"));
        assert_eq!(set, json!({"v":1,"x":true,"projects":{"a":{"repo":"r","devices":["1"],"pm":"250068177"},"b":{"repo":"s"}}}));
        let again = change_pm(set.clone(), "a", Some("537063009"));
        assert_eq!(again["projects"]["a"]["pm"], "537063009");
        assert_eq!(change_pm(set, "a", None), doc);
        // Clearing what is not there changes nothing.
        assert_eq!(change_pm(doc.clone(), "zz", None)["projects"], doc["projects"]);
        // A project with nothing yet, in a document with nothing yet.
        assert_eq!(change_pm(Value::Null, "n", Some("250068177")), json!({"v":1,"projects":{"n":{"pm":"250068177"}}}));
        assert_eq!(change_pm(json!({"projects":"bad"}), "n", Some("250068177"))["projects"], json!({"n":{"pm":"250068177"}}));
    }

    #[test]
    fn only_devices_of_the_key_may_be_pm() {
        let known = BTreeMap::from([("537063009".to_string(), "Mac-B".to_string())]);
        assert_eq!(may_be_pm("250068177", Some("250068177"), &known), Ok(()));
        assert_eq!(may_be_pm("537063009", Some("250068177"), &known), Ok(()));
        let e = may_be_pm("999999999", Some("250068177"), &known).unwrap_err();
        assert!(e.contains("999999999") && e.contains("同一把钥匙"), "{e}");
        assert!(may_be_pm("999999999", None, &BTreeMap::new()).is_err());
    }

    #[test]
    fn term_ls_says_online_and_the_host() {
        let r = json!({"ok":true,"device":"537063009","device_name":"Mac-B","terms":[
            {"id":"a","name":"w"},{"id":"b","name":"高桥·健二","host_agent":true}]});
        assert_eq!(from_term_ls(&r), (Some(true), Some("高桥·健二".into()), Some("Mac-B".into())));
        assert_eq!(from_term_ls(&json!({"ok":true,"terms":[]})), (Some(true), None, None));
        assert_eq!(from_term_ls(&json!({"ok":false,"error":"offline","device_name":"Mac-B"})), (Some(false), None, Some("Mac-B".into())));
        assert_eq!(from_term_ls(&json!({"ok":false,"error":"busy"})), (None, None, None));
    }

    #[test]
    fn the_line_says_who_where_and_whether_online() {
        let mut pm = Pm { device: "250068177".into(), device_name: Some("Mac-A".into()), host_name: Some("森·太一".into()), online: Some(true), here: false };
        assert_eq!(pm.line(), "项目经理    森·太一 · Mac-A（250068177），在线");
        pm.here = true;
        assert_eq!(pm.words(), "森·太一 · Mac-A（250068177），就是这台，在线");
        let pm = Pm { device: "537063009".into(), online: Some(false), ..Default::default() };
        assert_eq!(pm.words(), "537063009，不在线");
        let pm = Pm { device: "537063009".into(), online: Some(true), ..Default::default() };
        assert_eq!(pm.words(), "537063009，在线，但没有在岗的 Host");
        let pm = Pm { device: "537063009".into(), ..Default::default() };
        assert_eq!(pm.words(), "537063009，不知道在不在线");
        assert_eq!(pm.json(), json!({"device":"537063009","device_name":null,"host_name":null,"online":null,"here":false}));
    }

    #[test]
    fn a_name_with_a_terminal_escape_is_shown_plain() {
        let pm = Pm { device: "537063009".into(), host_name: Some("x\u{1b}]0;evil\u{7}".into()), online: Some(true), ..Default::default() };
        assert!(!pm.words().contains('\u{1b}'), "{}", pm.words());
    }

    #[test]
    fn the_line_goes_under_the_name() {
        assert_eq!(put_under_name("hemory\n上下文仓库  r\n", "项目经理    x"), "hemory\n项目经理    x\n上下文仓库  r\n");
        assert_eq!(put_under_name("hemory", "项目经理    x"), "hemory\n项目经理    x");
    }

    #[test]
    fn the_hint_is_safe_to_paste() {
        let p = |name: &str| Project { id: "abcd1234".into(), name: name.into() };
        assert_eq!(set_hint(&p("hemory")), "rapp ctx pm hemory <设备号>");
        assert_eq!(set_hint(&p("我的 项目; rm")), "rapp ctx pm abcd1234 <设备号>");
        let r = none_yet(&p("hemory"));
        assert_eq!(r.code, "no_pm");
        assert!(r.line.contains("rapp ctx pm hemory <设备号>"), "{}", r.line);
    }
}
