//! IPC `sec_revoke {target}` (P4 plan design 3): the owner revokes a device of the family from this computer, through
//! the relay's `revoke`. `target` is an ID, a fingerprint or a prefix of one, or a name this machine knows
//! (`super::known`), which becomes its ID here. Owner only (`ipc::OWNER_ONLY`); a card marked 外部风险 never gets this
//! far (`origin::gate`).
//!
//! The relay's list of revoked fingerprints (`Pushed::Revoked`) is kept in `local/relay-revoked.json`, for
//! `sec_status`'s `revoked`.

use crate::state::State;
use rapp_net::log::Lvl;
use rapp_wire::msg::is_valid_id;
use rapp_wire::Fp;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

/// In `local/`: the relay's list of revoked fingerprints, as last pushed.
pub const REVOKED_FILE: &str = "relay-revoked.json";

/// What an old relay's `bad request` means here.
pub const OLD_RELAY: &str = "中继还没升级，吊销不了。请中继管理员升级中继，或者在中继上用 rapp-relay revoke 吊销";

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
struct OnFile {
    fps: Vec<String>,
}

/// Keeps `fps` as the relay's list (the whole file is replaced).
pub fn save_revoked(home: &Path, fps: &[Fp]) -> anyhow::Result<()> {
    let f = OnFile { fps: fps.iter().map(|f| f.to_string()).collect() };
    rapp_net::config::write_json(&home.join(REVOKED_FILE), &f)
}

/// Adds `fp` (a whole fingerprint) to the list kept, for a device just revoked here: the relay's own list comes on
/// another connection, maybe after its answer, and replaces the file then.
pub fn note_revoked(home: &Path, fp: &str) {
    let Ok(fp) = fp.parse::<Fp>() else { return };
    let mut fps: Vec<Fp> = load_revoked(home).iter().filter_map(|f| f.parse().ok()).collect();
    if !fps.contains(&fp) {
        fps.push(fp);
        let _ = save_revoked(home, &fps);
    }
}

/// The relay's list as last kept; empty when there is none.
pub fn load_revoked(home: &Path) -> Vec<String> {
    rapp_net::config::read_json::<OnFile>(&home.join(REVOKED_FILE)).ok().flatten().unwrap_or_default().fps
}

fn no(code: &str, msg: &str) -> Value {
    json!({"ok": false, "error": code, "msg": msg})
}

/// A fingerprint or a prefix of one, as the relay takes it.
fn is_fp_prefix(t: &str) -> bool {
    (8..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What to ask the relay for: an ID or a fingerprint (prefix) as it is; a name this machine knows (`names`: ID → name)
/// as that device's ID. Err with the answer when it names none, or more than one.
pub fn target_of(target: &str, names: &HashMap<String, String>) -> Result<String, Value> {
    let t = target.trim();
    if is_valid_id(t) || is_fp_prefix(t) {
        return Ok(t.to_string());
    }
    let mut ids: Vec<&String> = names.iter().filter(|(_, n)| n.trim() == t).map(|(id, _)| id).collect();
    if ids.is_empty() {
        ids = names.iter().filter(|(_, n)| !t.is_empty() && n.trim().to_lowercase() == t.to_lowercase()).map(|(id, _)| id).collect();
    }
    ids.sort();
    ids.dedup();
    match ids[..] {
        [id] => Ok(id.clone()),
        [] => Err(no("unknown_device", "找不到这台设备。看看编号或名字对不对")),
        _ => Err(no("ambiguous", "不止一台叫这个名字。请用编号")),
    }
}

/// What this machine calls the devices it knows: names by ID (`super::known`), and IDs and names by fingerprint (the
/// devices paired here, the hosts added here).
#[derive(Default)]
pub struct Labels {
    pub names: HashMap<String, String>,
    pub ids: HashMap<String, String>,
    pub fp_names: HashMap<String, String>,
}

/// The labels of this machine's devices.
fn labels(state: &State) -> Labels {
    let mut l = Labels { names: super::known(state).names, ..Labels::default() };
    for (fp, name) in state.paired.list() {
        if let Some(id) = state.paired.id_of(&fp) {
            l.ids.insert(fp.to_string(), id);
        }
        l.fp_names.insert(fp.to_string(), name);
    }
    for h in crate::pipe::known_hosts(&state.home) {
        if let Some(fp) = h.fp {
            l.ids.insert(fp.to_string(), h.id);
        }
    }
    l
}

/// How the answer names the device asked for (`asked`, as sent to the relay) whose fingerprint is `fp`: its name, else
/// 「编号 <ID>」, else 「指纹 <first 8 digits>」. Never the whole fingerprint.
pub fn label_of(asked: &str, fp: &str, l: &Labels) -> String {
    let id = Some(asked).filter(|a| is_valid_id(a)).map(str::to_string).or_else(|| l.ids.get(fp).cloned());
    let name = id.as_ref().and_then(|i| l.names.get(i)).or_else(|| l.fp_names.get(fp)).map(|n| n.trim()).filter(|n| !n.is_empty());
    match (name, id) {
        (Some(n), _) => n.to_string(),
        (None, Some(id)) => format!("编号 {id}"),
        (None, None) => {
            let f8: String = if fp.is_empty() { asked } else { fp }.chars().take(8).collect();
            format!("指纹 {f8}")
        }
    }
}

/// The answer to the relay's reply (or its refusal) for `asked` (the ID or fingerprint sent to the relay).
pub fn answer_of(asked: &str, got: anyhow::Result<Value>, labels: &Labels) -> Value {
    let e = match got {
        Ok(v) => {
            let (changed, fp) = (v["changed"] == true, v["fp"].as_str().unwrap_or_default().to_string());
            let who = label_of(asked, &fp, labels);
            let msg = if changed {
                format!("已吊销 {who}。它要重新添加才能再用")
            } else {
                format!("{who} 已经吊销过了")
            };
            return json!({"ok": true, "changed": changed, "fp": fp, "msg": msg});
        }
        Err(e) => e,
    };
    let said = |text: &str| rapp_conn::relay::relay_said_no(&e) && e.chain().any(|c| c.to_string() == text);
    if said("bad request") {
        no("old_relay", OLD_RELAY)
    } else if said("not a computer") {
        no("not_computer", "中继还不让这台电脑吊销：它在中继上还没登记成电脑，或者登记成电脑还不满 72 小时")
    } else if said("own device") {
        no("own_device", "这是本机，不能吊销自己")
    } else if said("unknown device") {
        no("unknown_device", "中继上没有这台设备。看看编号或名字对不对")
    } else if said("ambiguous") {
        no("ambiguous", "不止一台设备对得上。请用编号，或者更长的指纹")
    } else if said("limit") {
        no("limit", "吊销太多次了：一分钟里太多次，或者今天已经吊销了 3 台。过一阵再试")
    } else {
        no("failed", &format!("吊销没成：{e:#}"))
    }
}

/// IPC `sec_revoke {target}`.
pub async fn ipc(state: &State, cmd: &Value) -> Value {
    let target = cmd["target"].as_str().unwrap_or_default();
    let v = match super::road(state) {
        None => no("no_relay", "没有设中继，吊销不了"),
        Some((addr, key)) => {
            let labels = labels(state);
            match target_of(target, &labels.names) {
                Err(v) => v,
                Ok(t) => answer_of(&t, state.outbound.revoke(&addr, &key, &t).await, &labels),
            }
        }
    };
    if v["ok"] == true {
        note_revoked(&state.home, v["fp"].as_str().unwrap_or_default());
    }
    // The fingerprint's first 8 digits and the outcome only.
    let fp8: Option<String> = v["fp"].as_str().map(|f| f.chars().take(8).collect());
    let result = if v["ok"] == true { if v["changed"] == true { "revoked" } else { "already" } } else { v["error"].as_str().unwrap_or("failed") };
    state.log.event(Lvl::Info, "sec_revoke", json!({"fp8": fp8, "result": result}));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_conn::relay::RelaySaid;

    fn said(text: &str) -> anyhow::Result<Value> {
        Err(anyhow::Error::new(RelaySaid(text.into())))
    }

    #[test]
    fn a_name_becomes_its_id() {
        let names: HashMap<String, String> = [
            ("111111111".to_string(), "Duo".to_string()),
            ("222222222".to_string(), "MacBook".to_string()),
            ("333333333".to_string(), "MacBook".to_string()),
        ]
        .into();
        assert_eq!(target_of("Duo", &names), Ok("111111111".into()));
        assert_eq!(target_of(" duo ", &names), Ok("111111111".into()));
        assert_eq!(target_of("938893344", &names), Ok("938893344".into()), "an ID goes as it is");
        assert_eq!(target_of("90b4b70cAB", &names), Ok("90b4b70cAB".into()), "a fingerprint prefix too");
        assert_eq!(target_of("MacBook", &names).unwrap_err()["error"], "ambiguous");
        assert_eq!(target_of("iPad", &names).unwrap_err()["error"], "unknown_device");
        assert_eq!(target_of("", &names).unwrap_err()["error"], "unknown_device");
    }

    #[test]
    fn an_old_relay_says_it_is_not_upgraded() {
        let v = answer_of("Duo", said("bad request"), &Labels::default());
        assert_eq!((v["ok"].clone(), v["error"].clone()), (false.into(), "old_relay".into()));
        assert_eq!(v["msg"], OLD_RELAY);
        assert!(OLD_RELAY.starts_with("中继还没升级，吊销不了"));
    }

    #[test]
    fn the_relays_refusals_have_codes() {
        for (text, code) in [
            ("not a computer", "not_computer"),
            ("own device", "own_device"),
            ("unknown device", "unknown_device"),
            ("ambiguous", "ambiguous"),
            ("limit", "limit"),
            ("moved", "failed"),
        ] {
            let v = answer_of("Duo", said(text), &Labels::default());
            assert_eq!(v["error"], code, "{text}");
            assert!(v["msg"].as_str().is_some_and(|m| !m.is_empty()), "{text}");
        }
        let m = answer_of("Duo", said("not a computer"), &Labels::default())["msg"].as_str().unwrap().to_string();
        assert!(m.contains("登记成电脑还不满 72 小时") && !m.contains("入网"), "{m}");
        let m = answer_of("Duo", said("limit"), &Labels::default())["msg"].as_str().unwrap().to_string();
        assert!(m.contains("一分钟里") && m.contains("今天已经吊销了 3 台"), "{m}");
        // Not the relay saying it: the connection failed.
        let v = answer_of("Duo", Err(anyhow::anyhow!("unknown device")), &Labels::default());
        assert_eq!(v["error"], "failed");
        let v = answer_of("Duo", Ok(json!({"ok": true, "changed": true, "fp": "ab".repeat(32)})), &Labels::default());
        assert_eq!((v["ok"].clone(), v["changed"].clone(), v["fp"].clone()), (true.into(), true.into(), "ab".repeat(32).into()));
        assert!(v["msg"].as_str().unwrap().contains("重新添加"));
        assert_eq!(answer_of("Duo", Ok(json!({"ok": true, "changed": false, "fp": "x"})), &Labels::default())["changed"], false);
    }

    /// The answer names the device as this machine calls it: its name (by the ID asked for, or by the fingerprint the
    /// relay gave back), else its ID, else its fingerprint's first 8 digits; never the whole fingerprint.
    #[test]
    fn the_answer_names_the_device() {
        let fp = "90b4b70c".to_string() + &"ab".repeat(28);
        let other = "cd".repeat(32);
        let labels = Labels {
            names: [("111111111".to_string(), "Duo".to_string())].into(),
            ids: [(other.clone(), "222222222".to_string())].into(),
            fp_names: [("ef".repeat(32), "iPad".to_string())].into(),
        };
        let done = |asked: &str, fp: &str, changed: bool| {
            answer_of(asked, Ok(json!({"ok": true, "changed": changed, "fp": fp})), &labels)["msg"].as_str().unwrap().to_string()
        };
        assert_eq!(done("111111111", &fp, true), "已吊销 Duo。它要重新添加才能再用");
        assert_eq!(done("111111111", &fp, false), "Duo 已经吊销过了");
        assert_eq!(done(&fp, &fp, true), "已吊销 指纹 90b4b70c。它要重新添加才能再用", "no name, no ID");
        assert_eq!(done("90b4b70c", &fp, false), "指纹 90b4b70c 已经吊销过了");
        assert_eq!(done("333333333", &fp, true), "已吊销 编号 333333333。它要重新添加才能再用", "an ID with no name");
        assert_eq!(done("cdcdcdcd", &other, true), "已吊销 编号 222222222。它要重新添加才能再用", "the ID by its fingerprint");
        assert_eq!(done("efefefef", &"ef".repeat(32), true), "已吊销 iPad。它要重新添加才能再用", "the name by its fingerprint");
        assert!(!done(&fp, &fp, true).contains(&fp));
        assert_eq!(label_of("abcdef0123", "", &labels), "指纹 abcdef01", "no fingerprint back: what was asked");
    }

    #[test]
    fn the_relays_list_is_kept_whole() {
        let d = tempfile::tempdir().unwrap();
        assert!(load_revoked(d.path()).is_empty());
        let (a, b) = (Fp([1; 32]), Fp([2; 32]));
        save_revoked(d.path(), &[a, b]).unwrap();
        assert_eq!(load_revoked(d.path()), [a.to_string(), b.to_string()]);
        save_revoked(d.path(), &[b]).unwrap();
        assert_eq!(load_revoked(d.path()), [b.to_string()]);
        std::fs::write(d.path().join(REVOKED_FILE), b"junk").unwrap();
        assert!(load_revoked(d.path()).is_empty());
    }

    /// A device revoked here is on the list at once, before the relay's push comes (it comes on another connection, maybe
    /// after the answer): the device list reads it right after.
    #[test]
    fn a_device_revoked_here_is_on_the_list_at_once() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (Fp([1; 32]), Fp([2; 32]));
        note_revoked(d.path(), &b.to_string());
        assert_eq!(load_revoked(d.path()), [b.to_string()]);
        save_revoked(d.path(), &[a]).unwrap();
        note_revoked(d.path(), &b.to_string().to_uppercase());
        note_revoked(d.path(), &b.to_string());
        assert_eq!(load_revoked(d.path()), [a.to_string(), b.to_string()]);
        note_revoked(d.path(), "not a fingerprint");
        note_revoked(d.path(), "");
        assert_eq!(load_revoked(d.path()), [a.to_string(), b.to_string()]);
    }
}
