//! `rapp doctor [--net] [--json]` (reliability step 1 §7, §7.7): one command that says whether this device is healthy. Each
//! check is judged by a function that does no IO, from the IPC replies the command gathered ([`Got`]; None: not had in
//! time); every one that is not good carries what to do, from one table ([`FIXES`]). Exit: 0 all good, 8 something to
//! look at, 1 something broken, 2 bad usage. Another device being away is not this one's problem (`--net`).

use serde_json::{json, Value};
use std::time::Duration;

/// How long each check may wait.
const WAIT: Duration = Duration::from_secs(5);
/// Less free space than this on the data root's volume is to look at; less than [`DISK_FAIL`] is broken.
const DISK_WARN: u64 = 5 << 30;
const DISK_FAIL: u64 = 1 << 30;
/// The Host's turn at work this long is to look at (§6.1's 10 minutes).
const HOST_LONG: u64 = 10 * 60;
/// A switch of the center service this recent is to look at.
const SWITCH_RECENT: u64 = 3600;
/// Another device's clock this far off is to look at (§7.4).
const SKEW_WARN_MS: i64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
    Skip,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Warn => "warn",
            Level::Fail => "fail",
            Level::Skip => "skip",
        }
    }

    pub(crate) fn mark(self) -> &'static str {
        match self {
            Level::Ok => "✓",
            Level::Warn => "!",
            Level::Fail => "✗",
            Level::Skip => "?",
        }
    }
}

/// One line of the check table.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub id: &'static str,
    pub level: Level,
    /// What is looked at, as the person reads it.
    pub what: &'static str,
    /// What was found.
    pub why: String,
    /// The code of what was found when it is not good (`doc_…`); its words to do are in [`FIXES`].
    pub code: Option<&'static str>,
    pub args: Value,
}

impl Check {
    fn ok(id: &'static str, what: &'static str, why: impl Into<String>) -> Check {
        Check { id, level: Level::Ok, what, why: why.into(), code: None, args: json!({}) }
    }

    fn bad(id: &'static str, level: Level, what: &'static str, why: impl Into<String>, code: &'static str, args: Value) -> Check {
        Check { id, level, what, why: why.into(), code: Some(code), args }
    }

    /// Not had in time: said, never taken for good (§3, anti-goal 4).
    fn skip(id: &'static str, what: &'static str, why: impl Into<String>) -> Check {
        Check { id, level: Level::Skip, what, why: why.into(), code: Some("doc_not_checked"), args: json!({}) }
    }

    /// What to do, with the code's arguments put in; none for a good one.
    pub fn fix(&self) -> Option<String> {
        let code = self.code?;
        let (_, text) = FIXES.iter().find(|(c, _)| *c == code)?;
        let mut t = text.to_string();
        if let Some(m) = self.args.as_object() {
            for (k, v) in m {
                let v = v.as_str().map(String::from).unwrap_or_else(|| v.to_string());
                t = t.replace(&format!("<{k}>"), &v);
            }
        }
        Some(t)
    }
}

/// What to do, by code: one place to change each (§7.3).
pub const FIXES: &[(&str, &str)] = &[
    ("doc_not_checked", "过一会儿再运行 rapp doctor"),
    ("doc_service_down", "打开 rApp；还不行就重新安装 rApp"),
    ("doc_service_old", "本机的 rApp 升级以后再看"),
    ("doc_update_clock", "把系统时间改成自动设置，改好后 rApp 会自己装"),
    ("doc_update_signature", "在 rApp 的「版本与升级」里点「仍然安装」，或运行 rapp update --yes"),
    ("doc_update_failed", "不用管，rApp 会再试；急的话运行 rapp update --yes"),
    ("doc_update_off", "要升就运行 rapp update"),
    ("doc_data_sandbox", "在自己的终端里运行 rapp doctor 再看"),
    ("doc_data_unwritable", "检查磁盘还有没有地方、数据目录的权限对不对"),
    ("doc_data_paired", "已登录设备的名单读不了，各设备要重新输一次密码；文件在数据目录的 local/paired.json"),
    ("doc_data_components", "组件的设置文件 local/components.json 读不了，组件先按默认的跑；在 rApp 里改一次组件设置就会重写它"),
    ("doc_disk_low", "清一些文件，或运行 rapp diag 找出是什么占了地方"),
    ("doc_perms_missing", "在「系统设置 › 隐私与安全性」里给 rApp 打开<which>"),
    ("doc_perms_lost", "升级以后权限掉了：在「系统设置 › 隐私与安全性」里把 rApp 关掉再打开"),
    ("doc_relay_bad_key", "中继不认这把 key → 在「本机」里重新填 key"),
    ("doc_relay_id_taken", "中继上另有一台用着这个设备号：在那台上看一眼，留一台"),
    ("doc_relay_error", "检查中继的地址（rapp relay）和这台的网络"),
    ("doc_relay_connecting", "过一会儿再运行 rapp doctor；一直这样就检查中继的地址（rapp relay）和这台的网络"),
    ("doc_relay_out", "检查这台的网络；rApp 每 15 秒会再试一次"),
    ("doc_center_down", "看 <who> 那台开着没有、rApp 在不在跑"),
    ("doc_center_many", "<list> 上都开着中心服务，各设备可能连到不同的那个 → 留一个，在另一台上运行 rapp center off"),
    ("doc_center_kept", "不用管；一直这样就在 <who> 那台运行 rapp center off 再 on"),
    ("doc_center_switched", "不用管；一个小时里换了好几次的话，运行 rapp center 看各台在不在"),
    ("doc_term_invalid", "把 local/term.json 改对，或删掉它用默认的"),
    ("doc_term_busy", "关掉卡住的终端窗口再试"),
    ("doc_host_starting", "等一两分钟；一直这样就在「Host」设置里点「重新上岗」"),
    ("doc_host_down", "Host 的程序没在跑 → 在「Host」设置里点「重新上岗」"),
    ("doc_host_blocked", "进它的终端看一眼，它在等人回答"),
    ("doc_host_long", "进它的终端看一眼"),
    ("doc_skills_changed", "要换成新的，运行 rapp host install --harness <program>（会盖掉你的改动）"),
    ("doc_skills_old", "重启 rApp 的服务就会换"),
    ("doc_system", "这台重启以后可能连不上：在 rApp 的「全局设置」里看「重启以后」那一节"),
    ("doc_system_linux", "在这台上看 systemctl status rapp.service 和 journalctl -u rapp；开机自启是 sudo systemctl enable rapp.service，装 tmux 是 sudo apt-get install -y tmux，对时间是 sudo timedatectl set-ntp true"),
    ("doc_system_linux_desktop", "在这台上看 systemctl --user status rapp-service.service 和 journalctl --user -u rapp-service；开机自启在 rApp 的「本机」里点「启动」，装沙箱是 sudo pacman -S --needed bubblewrap socat，对时间是 sudo timedatectl set-ntp true"),
    ("doc_net_skew", "对方电脑的时间不对：把它改成自动设置"),
];

/// Why a file could not be written in the data root.
#[derive(Debug, Clone, PartialEq)]
pub enum Wrote {
    /// This process may not (a sandbox, as the Host's): the service may well; not checked.
    Denied(String),
    /// Anything else: the data root is not writable.
    Failed(String),
}

/// What the command gathered: each IPC reply, None when it did not come in time.
#[derive(Debug, Default)]
pub struct Got {
    pub status: Option<Value>,
    /// `relay_check`; asked only with a relay set.
    pub relay_check: Option<Value>,
    pub state: Option<Value>,
    /// `GET /v1/health` of the center service in use: its reply, or why none.
    pub center_health: Option<Result<Value, String>>,
    pub terms: Option<Value>,
    pub host: Option<Value>,
    /// Free bytes on the data root's volume.
    pub disk_free: Option<u64>,
    /// Writing a file in the data root: done, or why not ([`Wrote`]).
    pub data_write: Option<Result<(), Wrote>>,
    /// Device names by id (`hosts.json`), for the center service's lines.
    pub names: Vec<(String, String)>,
    pub now: u64,
    pub macos: bool,
}

impl Got {
    fn name_of(&self, id: &str) -> String {
        let own = self.status.as_ref().and_then(|s| s["id"].as_str()).is_some_and(|o| o == id);
        if own {
            return "本机".into();
        }
        self.names.iter().find(|(i, _)| i == id).map(|(_, n)| crate::say::plain(n)).filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_string())
    }
}

/// The check table, in the order of §7.2. Without the service only its line.
pub fn checks(g: &Got) -> Vec<Check> {
    let Some(st) = g.status.as_ref() else {
        return vec![Check::bad("service", Level::Fail, "本机服务", "连不上", "doc_service_down", json!({}))];
    };
    let mut out = vec![Check::ok("service", "本机服务", "在跑")];
    out.push(update(&st["update"]));
    out.push(data(st, g.data_write.as_ref()));
    out.push(disk(g.disk_free));
    if g.macos {
        out.push(perms(st));
    }
    out.push(relay(st));
    if let Some(c) = relay_out(st, g.relay_check.as_ref()) {
        out.push(c);
    }
    out.push(center(g));
    out.push(term(g.terms.as_ref()));
    out.push(host(g.host.as_ref()));
    if let Some(c) = host_skills(g.host.as_ref()) {
        out.push(c);
    }
    // Only macOS system mode and the headless Linux package say them.
    if let Some(c) = system(st) {
        out.push(c);
    }
    out
}

const UPDATE: &str = "升级";

fn update(u: &Value) -> Check {
    if !u.is_object() {
        return Check::skip("update", UPDATE, "没查到升级的状态");
    }
    let s = |k: &str| u[k].as_str().map(crate::say::plain).filter(|v| !v.is_empty());
    let (cur, latest) = (s("current"), s("latest"));
    let newer = latest.as_ref().filter(|l| Some(*l) != cur.as_ref());
    if u["clock_wrong"] == true {
        return Check::bad("update", Level::Warn, UPDATE, "这台电脑的时间不对，新版本没装", "doc_update_clock", json!({}));
    }
    if let (true, Some(v)) = (u["needs_confirm"] == true, newer) {
        return Check::bad("update", Level::Warn, UPDATE, format!("新版本 {v} 的签名和原来的不一样，没装"), "doc_update_signature", json!({"version": v}));
    }
    if u["state"] == "failed" {
        let why = s("error").unwrap_or_else(|| "原因不明".into());
        return Check::bad("update", Level::Warn, UPDATE, format!("上一次升级没成功：{why}"), "doc_update_failed", json!({"error": why}));
    }
    if let (true, Some(v)) = (u["auto_update"] == false, newer) {
        return Check::bad("update", Level::Warn, UPDATE, format!("有新版本 {v}，自动升级关着"), "doc_update_off", json!({"version": v}));
    }
    match (u["state"].as_str(), newer) {
        (Some("downloading"), Some(v)) => Check::ok("update", UPDATE, format!("正在下载 {v}")),
        (Some("ready"), Some(v)) => Check::ok("update", UPDATE, format!("{v} 下载好了，等着装")),
        _ => Check::ok("update", UPDATE, cur.unwrap_or_else(|| "看不出版本".into())),
    }
}

const DATA: &str = "数据目录";

fn data(st: &Value, write: Option<&Result<(), Wrote>>) -> Check {
    if let Some(Err(Wrote::Failed(e))) = write {
        return Check::bad("data", Level::Fail, DATA, format!("写不进：{e}"), "doc_data_unwritable", json!({"error": e}));
    }
    if st["paired_unreadable"] == true {
        return Check::bad("data", Level::Warn, DATA, "已登录设备的名单 paired.json 读不了", "doc_data_paired", json!({}));
    }
    if st["components_unreadable"] == true {
        return Check::bad("data", Level::Warn, DATA, "组件的设置文件 components.json 读不了", "doc_data_components", json!({}));
    }
    match write {
        Some(Ok(())) => Check::ok("data", DATA, "能读能写"),
        // Said as not checked, never as broken: the service writes it, not this terminal.
        Some(Err(Wrote::Denied(_))) => {
            let mut c = Check::skip("data", DATA, "这个终端没有写数据目录的权限（可能在沙箱里），没试出来");
            c.code = Some("doc_data_sandbox");
            c
        }
        _ => Check::skip("data", DATA, "没试出能不能写"),
    }
}

/// Bytes as the person reads them: GB with one decimal under 10.
fn gb(bytes: u64) -> String {
    let g = bytes as f64 / (1u64 << 30) as f64;
    if g < 10.0 { format!("{g:.1} GB") } else { format!("{} GB", g.round() as u64) }
}

fn disk(free: Option<u64>) -> Check {
    const WHAT: &str = "磁盘";
    match free {
        None => Check::skip("disk", WHAT, "没量出还有多少地方"),
        Some(f) if f < DISK_FAIL => Check::bad("disk", Level::Fail, WHAT, format!("只剩 {}", gb(f)), "doc_disk_low", json!({"free": f})),
        Some(f) if f < DISK_WARN => Check::bad("disk", Level::Warn, WHAT, format!("只剩 {}", gb(f)), "doc_disk_low", json!({"free": f})),
        Some(f) => Check::ok("disk", WHAT, format!("还有 {}", gb(f))),
    }
}

fn perms(st: &Value) -> Check {
    const WHAT: &str = "权限";
    let p = &st["permissions"];
    if !p.is_object() {
        return Check::skip("perms", WHAT, "没查到权限");
    }
    if st["permissions_lost_after_update"] == true {
        return Check::bad("perms", Level::Warn, WHAT, "升级以后权限掉了", "doc_perms_lost", json!({}));
    }
    let mut missing = Vec::new();
    if p["screen_recording"] != true {
        missing.push("「屏幕录制」");
    }
    if p["accessibility"] != true {
        missing.push("「辅助功能」");
    }
    if missing.is_empty() {
        return Check::ok("perms", WHAT, "屏幕录制、辅助功能都给了");
    }
    let which = missing.join("和");
    Check::bad("perms", Level::Warn, WHAT, format!("{which}没给"), "doc_perms_missing", json!({"which": which}))
}

const RELAY: &str = "中继";

fn relay(st: &Value) -> Check {
    let Some(addr) = st["relay_addr"].as_str().filter(|a| !a.is_empty()).map(crate::say::plain) else {
        return Check::ok("relay", RELAY, "没设中继，只在局域网里用");
    };
    let err = st["relay_error"].as_str().map(crate::say::plain).filter(|e| !e.is_empty());
    match st["relay"].as_str().unwrap_or("") {
        "connected" => Check::ok("relay", RELAY, format!("连着 {addr}")),
        "off" => Check::ok("relay", RELAY, "中继关着"),
        "error" => {
            let e = err.unwrap_or_else(|| "原因不明".into());
            let code = if e == rapp_conn::relay::BAD_KEY {
                "doc_relay_bad_key"
            } else if e == "id taken" {
                "doc_relay_id_taken"
            } else {
                "doc_relay_error"
            };
            Check::bad("relay", Level::Fail, RELAY, format!("{addr} 连不上：{e}"), code, json!({"addr": addr, "error": e}))
        }
        _ => {
            let last = err.map(|e| format!("（上次：{e}）")).unwrap_or_default();
            Check::bad("relay", Level::Warn, RELAY, format!("还在连 {addr}{last}"), "doc_relay_connecting", json!({"addr": addr}))
        }
    }
}

/// None without a relay: [`relay`] said so already.
fn relay_out(st: &Value, check: Option<&Value>) -> Option<Check> {
    const WHAT: &str = "中继（出去的路）";
    st["relay_addr"].as_str().filter(|a| !a.is_empty())?;
    Some(match check {
        None => Check::skip("relay_out", WHAT, "试了，5 秒内没有结果"),
        Some(r) if r["ok"] == true => Check::ok("relay_out", WHAT, "通"),
        Some(r) if r["error"] == "relay not set" => return None,
        Some(r) => {
            let e = r["error"].as_str().map(crate::say::plain).filter(|e| !e.is_empty()).unwrap_or_else(|| "原因不明".into());
            Check::bad("relay_out", Level::Fail, WHAT, format!("连不上：{e}"), "doc_relay_out", json!({"error": e}))
        }
    })
}

const CENTER: &str = "中心服务";

fn center(g: &Got) -> Check {
    let Some(st) = g.state.as_ref().filter(|s| s["ok"] == true) else {
        return Check::skip("center", CENTER, "没问到中心服务的情况");
    };
    let sinks: Vec<&Value> = st["sinks"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    if sinks.is_empty() {
        return Check::ok("center", CENTER, "没开中心服务，设置不在设备间同步");
    }
    let who = |s: &Value| if s["local"] == true { "本机".to_string() } else { g.name_of(s["id"].as_str().unwrap_or("")) };
    let chosen = sinks.iter().find(|s| s["chosen"] == true);
    let Some(c) = chosen else {
        return Check::skip("center", CENTER, "知道中心服务，但还没选定用哪个");
    };
    let at = who(c);
    match &g.center_health {
        Some(Err(e)) => {
            return Check::bad("center", Level::Fail, CENTER, format!("用的是 {at} 上的，但它不回：{e}"), "doc_center_down", json!({"who": at, "error": e}));
        }
        None => return Check::skip("center", CENTER, format!("用的是 {at} 上的，没问到它好不好")),
        Some(Ok(_)) => {}
    }
    if sinks.len() > 1 {
        let list: Vec<String> = sinks.iter().map(|s| who(s)).collect();
        let list = list.join(" 和 ");
        return Check::bad("center", Level::Warn, CENTER, format!("知道 {} 个：{list}；用的是 {at} 上的", sinks.len()), "doc_center_many", json!({"list": list}));
    }
    if c["kept"] == true {
        return Check::bad("center", Level::Warn, CENTER, format!("用的是 {at} 上的；中继的名单里现在没有它，但它还连得上"), "doc_center_kept", json!({"who": at}));
    }
    let sw = &st["switched"];
    if let Some(when) = sw["at"].as_u64().filter(|t| g.now.saturating_sub(*t) < SWITCH_RECENT) {
        let (from, to) = (g.name_of(sw["from"].as_str().unwrap_or("")), g.name_of(sw["to"].as_str().unwrap_or("")));
        let mins = g.now.saturating_sub(when) / 60;
        return Check::bad("center", Level::Warn, CENTER, format!("用的是 {at} 上的；{mins} 分钟前从 {from} 换过来"), "doc_center_switched", json!({"from": from, "to": to}));
    }
    Check::ok("center", CENTER, format!("用的是 {at} 上的"))
}

fn term(r: Option<&Value>) -> Check {
    const WHAT: &str = "终端";
    let Some(r) = r else { return Check::skip("term", WHAT, "没问到终端列表") };
    if r["ok"] != true {
        let e = r["error"].as_str().unwrap_or("");
        if e == "terminal sessions are off" {
            return Check::ok("term", WHAT, "终端功能关着");
        }
        if e.starts_with("term.json") {
            return Check::bad("term", Level::Fail, WHAT, "终端的设置文件 term.json 用不了", "doc_term_invalid", json!({}));
        }
        return Check::bad("term", Level::Fail, WHAT, format!("问不到：{}", crate::say::plain(e)), "doc_term_busy", json!({}));
    }
    let n = r["terms"].as_array().map_or(0, Vec::len);
    if r["busy"] == true && n == 0 {
        return Check::bad("term", Level::Fail, WHAT, "有终端不回", "doc_term_busy", json!({}));
    }
    match n {
        0 => Check::ok("term", WHAT, "能开"),
        n => Check::ok("term", WHAT, format!("能开（开着 {n} 个）")),
    }
}

fn host(r: Option<&Value>) -> Check {
    const WHAT: &str = "Host";
    let Some(r) = r else { return Check::skip("host", WHAT, "没问到 Host 的情况") };
    if r["ok"] != true {
        // A service from before `host_health`.
        let mut c = Check::skip("host", WHAT, "本机服务的版本旧，没报 Host 的情况");
        c.code = Some("doc_service_old");
        return c;
    }
    if r["on"] != true {
        return Check::ok("host", WHAT, "没开 Host 组件");
    }
    let h = &r["host"];
    if !h.is_object() {
        return Check::bad("host", Level::Warn, WHAT, "Host 组件开着，还没起来", "doc_host_starting", json!({}));
    }
    let name = crate::say::plain(h["name"].as_str().unwrap_or("Host"));
    if h["down"] == true {
        return Check::bad("host", Level::Fail, WHAT, format!("{name} 的程序没在跑"), "doc_host_down", json!({"name": name}));
    }
    match h["state"].as_str() {
        Some("blocked") => Check::bad("host", Level::Warn, WHAT, format!("{name} 在等人回答"), "doc_host_blocked", json!({"name": name})),
        Some("working") => {
            let secs = h["working_secs"].as_u64().unwrap_or(0);
            let cause = h["working_on"].as_str().map(|c| format!("：「{}」", crate::say::plain(c))).unwrap_or_default();
            if secs >= HOST_LONG {
                Check::bad("host", Level::Warn, WHAT, format!("{name} 这一轮已经 {} 分钟{cause}", secs / 60), "doc_host_long", json!({"name": name, "minutes": secs / 60}))
            } else {
                Check::ok("host", WHAT, format!("{name} 在干活"))
            }
        }
        _ if h["found"] == false => Check::bad("host", Level::Warn, WHAT, format!("{name} 的终端还没开"), "doc_host_starting", json!({})),
        _ => Check::ok("host", WHAT, format!("{name} 在岗")),
    }
}

/// None without a Host whose skills were read.
fn host_skills(r: Option<&Value>) -> Option<Check> {
    const WHAT: &str = "Host 的技能";
    let r = r.filter(|r| r["on"] == true)?;
    let rows = r["skills"].as_array()?;
    let named = |st: &str| -> Vec<String> {
        rows.iter().filter(|s| s["state"] == st).map(|s| crate::say::plain(s["name"].as_str().unwrap_or(""))).collect()
    };
    let (changed, old, deleted, missing) = (named("changed"), named("old"), named("deleted"), named("missing"));
    let program = r["host"]["program"].as_str().filter(|p| !p.is_empty()).unwrap_or("<程序名>").to_string();
    if !changed.is_empty() {
        return Some(Check::bad("host_skills", Level::Warn, WHAT, format!("{} 是旧的，你改过所以没换", changed.join("、")), "doc_skills_changed", json!({"program": program})));
    }
    if !old.is_empty() || !missing.is_empty() {
        let all: Vec<String> = old.into_iter().chain(missing).collect();
        return Some(Check::bad("host_skills", Level::Warn, WHAT, format!("{} 还不是这个版本的", all.join("、")), "doc_skills_old", json!({})));
    }
    let gone = if deleted.is_empty() { String::new() } else { format!("（{} 被删了，没补）", deleted.join("、")) };
    Some(Check::ok("host_skills", WHAT, format!("是这个版本的{gone}")))
}

/// macOS system mode, the headless Linux package and the Linux desktop only (`system_checks` in the status).
fn system(st: &Value) -> Option<Check> {
    const WHAT: &str = "重启以后";
    let c = st["system_checks"].as_object()?;
    if c.get("os") == Some(&json!("linux")) {
        return Some(linux_system(c));
    }
    let mut bad = Vec::new();
    if c.get("filevault") == Some(&json!(true)) {
        bad.push("开着 FileVault，开机要先输密码");
    }
    for (k, w) in [("daemon", "系统服务没在跑"), ("owner", "还没定机主"), ("data_readable", "登录前读不到数据目录"), ("autorestart", "停电后不会自己开机")] {
        if c.get(k) == Some(&json!(false)) {
            bad.push(w);
        }
    }
    Some(match bad.is_empty() {
        true => Check::ok("system", WHAT, "还连得上"),
        false => Check::bad("system", Level::Warn, WHAT, bad.join("；"), "doc_system", json!({})),
    })
}

/// The headless Linux package's `system_checks` (Linux alignment check #6), and the Linux desktop's (linux-parity #15).
fn linux_system(c: &serde_json::Map<String, Value>) -> Check {
    const WHAT: &str = "系统";
    let is = |k: &str, v: bool| c.get(k) == Some(&json!(v));
    if is("desktop", true) {
        let bad: Vec<&str> = [
            (is("unit_enabled", false), "rapp-service.service 登录后不会自己起"),
            (is("unit_active", false), "rapp-service.service 没在跑"),
            (is("bwrap", false), "没装 bubblewrap，Host 进不了沙箱"),
            (is("socat", false), "没装 socat，Host 进不了沙箱"),
            (is("ntp", false), "时间没跟网络对上"),
        ]
        .into_iter()
        .filter_map(|(b, w)| b.then_some(w))
        .collect();
        return match bad.is_empty() {
            true => Check::ok("system", WHAT, "rapp-service.service、沙箱、时间都正常"),
            false => Check::bad("system", Level::Warn, WHAT, bad.join("；"), "doc_system_linux_desktop", json!({})),
        };
    }
    let bad: Vec<&str> = [
        (is("unit_enabled", false), "rapp.service 开机不会自己起"),
        (is("unit_active", false), "rapp.service 没在跑"),
        (is("rolled_back", true), "新版本起不来，自动退回了上一版"),
        (is("tmux", false), "没装 tmux，开不了终端"),
        (is("ntp", false), "时间没跟网络对上"),
    ]
    .into_iter()
    .filter_map(|(b, w)| b.then_some(w))
    .collect();
    match bad.is_empty() {
        true => Check::ok("system", WHAT, "rapp.service、tmux、时间都正常"),
        false => Check::bad("system", Level::Warn, WHAT, bad.join("；"), "doc_system_linux", json!({})),
    }
}

/// How many are to look at and how many are broken (one not had in time is neither).
pub fn counts(checks: &[Check]) -> (usize, usize) {
    (checks.iter().filter(|c| c.level == Level::Warn).count(), checks.iter().filter(|c| c.level == Level::Fail).count())
}

/// 0 all good, 8 something to look at, 1 something broken.
pub fn exit_code(checks: &[Check]) -> i32 {
    match counts(checks) {
        (_, f) if f > 0 => 1,
        (w, _) if w > 0 => 8,
        _ => 0,
    }
}

/// One line a device of `--net` (`hosts_ping` rows): (the line, whether its clock is to look at).
pub fn net_line(row: &Value) -> (String, bool) {
    let name = crate::say::plain(row["name"].as_str().filter(|n| !n.is_empty()).or(row["id"].as_str()).unwrap_or(""));
    if row["ok"] != true {
        let e = row["error"].as_str().unwrap_or("");
        let why = match e {
            "offline" => "离线".to_string(),
            "relay unreachable" => "这台到中继的路不通，问不到".to_string(),
            "unknown name" | "no key" => "这台没设 key，问不到".to_string(),
            e if e.contains("password") => "要先输它的密码".to_string(),
            e => format!("问不到：{}", crate::say::plain(e)),
        };
        return (format!("· {name}  {why}"), false);
    }
    let path = match row["path"].as_str() {
        Some("lan") => "局域网",
        Some("relay") => "中继",
        Some(p) => p,
        None => "",
    };
    let ver = row["v"].as_str().map(crate::say::plain).unwrap_or_else(|| "对方版本旧，没报".into());
    let skew = row["skew_ms"].as_i64();
    let off = skew.is_some_and(|s| s.abs() > SKEW_WARN_MS);
    let clock = match skew {
        Some(s) if off => format!("，钟差 {} 秒 → {}", s / 1000, FIXES.iter().find(|(c, _)| *c == "doc_net_skew").map_or("", |(_, t)| t)),
        Some(s) => format!("，钟差 {} 秒", s / 1000),
        None => String::new(),
    };
    (format!("{} {name}  在线，走{path}，{ver}{clock}", if off { "!" } else { "✓" }), off)
}

/// Columns `s` takes in a terminal: two for each character outside ASCII (the labels are Chinese).
fn cols(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

/// What a person reads: the head, a line a check, the totals.
pub fn render(head: &str, checks: &[Check], net: Option<&[Value]>) -> String {
    let mut out = vec![head.to_string(), String::new()];
    let width = checks.iter().map(|c| cols(c.what)).max().unwrap_or(0);
    for c in checks {
        let pad = " ".repeat(width.saturating_sub(cols(c.what)) + 2);
        let fix = c.fix().filter(|_| c.level != Level::Ok).map(|f| format!(" → {f}")).unwrap_or_default();
        out.push(format!("{} {}{pad}{}{fix}", c.level.mark(), c.what, c.why));
    }
    if let Some(rows) = net {
        out.push(String::new());
        out.push(if rows.is_empty() { "别的设备：本机还不认识别的设备".into() } else { "别的设备：".into() });
        out.extend(rows.iter().map(|r| format!("  {}", net_line(r).0)));
    }
    out.push(String::new());
    let skipped = checks.iter().filter(|c| c.level == Level::Skip).count();
    let tail = if skipped > 0 { format!("；{skipped} 处没查到") } else { String::new() };
    out.push(match counts(checks) {
        (0, 0) => format!("都好{tail}"),
        (w, 0) => format!("{w} 处要留意{tail}"),
        (0, f) => format!("{f} 处不能用{tail}"),
        (w, f) => format!("{w} 处要留意，{f} 处不能用{tail}"),
    });
    out.join("\n")
}

/// `--json` (§7.1).
pub fn to_json(device: &Value, version: &str, checks: &[Check], net: Option<&[Value]>) -> Value {
    let (w, f) = counts(checks);
    let rows: Vec<Value> = checks
        .iter()
        .map(|c| json!({"id": c.id, "level": c.level.as_str(), "what": c.what, "why": c.why, "fix": c.fix().filter(|_| c.level != Level::Ok), "code": c.code, "args": c.args}))
        .collect();
    let mut v = json!({"ok": f == 0, "device": device, "version": version, "checks": rows, "warn": w, "fail": f});
    if let Some(n) = net {
        v["net"] = json!(n);
    }
    v
}

// ---------- IO ----------

/// One IPC reply in [`WAIT`], or None.
async fn ask(cmd: Value) -> Option<Value> {
    crate::ipc::call(cmd, WAIT).await.ok()
}

/// `GET <url>/v1/health` of a center service on this computer (`http://127.0.0.1:<port>`, `http://localhost:<port>`).
async fn health(url: &str) -> Result<Value, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url.strip_prefix("http://").ok_or("不是 http 地址")?;
    let (host, port) = rest.trim_end_matches('/').rsplit_once(':').ok_or("地址里没有端口")?;
    if !matches!(host, "127.0.0.1" | "localhost") {
        return Err("不是本机的地址".into());
    }
    let port: u16 = port.parse().map_err(|_| "端口不对")?;
    let go = async {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.map_err(|e| format!("连不上（{}）", e.kind()))?;
        s.write_all(format!("GET /v1/health HTTP/1.0\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n").as_bytes()).await.map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        s.take(1 << 20).read_to_end(&mut buf).await.map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&buf);
        let (head, body) = text.split_once("\r\n\r\n").ok_or("回的不是 HTTP")?;
        if !head.split_whitespace().nth(1).is_some_and(|c| c.starts_with('2')) {
            return Err(format!("回了 {}", head.lines().next().unwrap_or("")));
        }
        serde_json::from_str::<Value>(body.trim()).map_err(|_| "回的不是 JSON".to_string())
    };
    tokio::time::timeout(WAIT, go).await.map_err(|_| "5 秒内没回".to_string())?
}

/// Free bytes on the volume of `p`.
#[cfg(unix)]
fn free_bytes(p: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: c is a valid C string; s is written by statvfs.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    Some(s.f_bavail as u64 * s.f_frsize as u64)
}

#[cfg(windows)]
fn free_bytes(p: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free: u64 = 0;
    // SAFETY: w is NUL-terminated; free is written by the call.
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

/// Writes and removes a file in `dir`.
fn try_write(dir: &std::path::Path) -> Result<(), Wrote> {
    let p = dir.join(format!(".rapp-doctor-{}", std::process::id()));
    std::fs::write(&p, b"x").map_err(|e| {
        let why = format!("{}（{}）", dir.display(), e.kind());
        match e.kind() {
            std::io::ErrorKind::PermissionDenied => Wrote::Denied(why),
            _ => Wrote::Failed(why),
        }
    })?;
    let _ = std::fs::remove_file(&p);
    Ok(())
}

/// Device names by id, from `local/hosts.json`.
fn names(local: &std::path::Path) -> Vec<(String, String)> {
    let v: Value = std::fs::read(local.join("hosts.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.as_array().into_iter().flatten().filter_map(|h| Some((h["id"].as_str()?.to_string(), h["name"].as_str().unwrap_or("").to_string()))).collect()
}

/// `rapp doctor`: the exit code.
pub async fn run(net: bool, json: bool) -> i32 {
    let local = crate::ipc::local_dir();
    let status = ask(json!({"cmd": "status"})).await.filter(|s| s["ok"] == true);
    let mut g = Got {
        now: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        macos: cfg!(target_os = "macos"),
        names: names(&local),
        ..Default::default()
    };
    let mut net_rows: Option<Vec<Value>> = None;
    let mut net_note: Option<&str> = None;
    if let Some(st) = &status {
        let relay_set = st["relay_addr"].as_str().is_some_and(|a| !a.is_empty());
        let root = crate::ipc::data_root().unwrap_or_else(|| local.parent().map(std::path::PathBuf::from).unwrap_or_else(|| local.clone()));
        let (relay_check, state, terms, host, pinged) = tokio::join!(
            async {
                match relay_set {
                    true => ask(json!({"cmd": "relay_check"})).await,
                    false => None,
                }
            },
            ask(json!({"cmd": "state"})),
            ask(json!({"cmd": "term_ls"})),
            ask(json!({"cmd": "host_health"})),
            async {
                match net {
                    true => crate::ipc::call(json!({"cmd": "hosts_ping"}), WAIT + Duration::from_secs(3)).await.ok(),
                    false => None,
                }
            },
        );
        let url = state.as_ref().and_then(|s| s["url"].as_str().map(String::from));
        g.center_health = match url {
            Some(u) => Some(health(&u).await),
            None if state.as_ref().is_some_and(|s| s["sinks"].as_array().is_some_and(|a| a.iter().any(|x| x["chosen"] == true))) => {
                Some(Err("没有到它的端口".into()))
            }
            None => None,
        };
        let r = root.clone();
        (g.disk_free, g.data_write) = tokio::task::spawn_blocking(move || (free_bytes(&r), Some(try_write(&r)))).await.unwrap_or((None, None));
        (g.relay_check, g.state, g.terms, g.host) = (relay_check, state, terms, host);
        if net {
            match pinged.as_ref().filter(|p| p["ok"] == true).and_then(|p| p["hosts"].as_array()) {
                Some(rows) => net_rows = Some(rows.clone()),
                None if pinged.is_none() => net_note = Some("别的设备：没问到（本机服务 8 秒内没回）"),
                None => net_note = Some("别的设备：本机服务的版本旧，问不了；本机的 rApp 升级以后再看"),
            }
        }
    }
    g.status = status;
    let checks = checks(&g);
    let st = g.status.as_ref();
    let version = st.and_then(|s| s["update"]["current"].as_str()).unwrap_or(env!("CARGO_PKG_VERSION")).to_string();
    let device = json!({"id": st.and_then(|s| s["id"].as_str()), "name": st.and_then(|s| s["name"].as_str())});
    if json {
        let mut v = to_json(&device, &version, &checks, net_rows.as_deref());
        if let Some(n) = net_note {
            v["net_note"] = json!(n);
        }
        println!("{v}");
    } else {
        let who = match (device["name"].as_str(), device["id"].as_str()) {
            (Some(n), Some(i)) => format!("{} ({i})", crate::say::plain(n)),
            (None, Some(i)) => i.to_string(),
            _ => "本机".into(),
        };
        println!("{}", render(&format!("rApp 体检  {who}  {version}"), &checks, net_rows.as_deref()));
        if let Some(n) = net_note {
            println!("{n}");
        }
    }
    exit_code(&checks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_status() -> Value {
        json!({"ok": true, "id": "250068177", "name": "森的 MacBook",
            "update": {"state": "idle", "current": "0.15.280", "latest": "0.15.280", "auto_update": true},
            "permissions": {"screen_recording": true, "accessibility": true}, "permissions_lost_after_update": false,
            "paired_unreadable": false, "components_unreadable": false,
            "relay_addr": "relay.example:22026", "relay": "connected", "relay_error": null, "has_key": true})
    }

    fn good() -> Got {
        Got {
            status: Some(ok_status()),
            relay_check: Some(json!({"ok": true})),
            state: Some(json!({"ok": true, "url": "http://localhost:28003", "sinks": [{"id": "111111111", "port": 8102, "local": false, "chosen": true, "relay": true, "kept": false}]})),
            center_health: Some(Ok(json!({"ok": true}))),
            terms: Some(json!({"ok": true, "terms": [{"id": "a"}]})),
            host: Some(json!({"ok": true, "on": true, "host": {"name": "森·太一", "program": "claude", "state": "idle", "found": true, "down": false},
                "skills": [{"name": "rapp-host-patrol", "state": "current"}]})),
            disk_free: Some(212 << 30),
            data_write: Some(Ok(())),
            names: vec![("111111111".into(), "高桥".into()), ("222222222".into(), "mini".into())],
            now: 2_000_000_000,
            macos: true,
        }
    }

    fn level(g: &Got, id: &str) -> Option<Level> {
        checks(g).into_iter().find(|c| c.id == id).map(|c| c.level)
    }

    fn line(g: &Got, id: &str) -> Check {
        checks(g).into_iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no {id}"))
    }

    /// Item 19: all good is 0, and every line is good.
    #[test]
    fn all_good() {
        let g = good();
        let c = checks(&g);
        assert!(c.iter().all(|c| c.level == Level::Ok), "{c:#?}");
        assert_eq!(exit_code(&c), 0);
        assert_eq!(line(&g, "center").why, "用的是 高桥 上的");
        let text = render("rApp 体检  森的 MacBook (250068177)  0.15.280", &c, None);
        assert!(text.ends_with("\n都好"), "{text}");
        assert!(!text.contains("→"), "{text}");
        // The words after the labels line up, Chinese or not.
        let at: Vec<usize> = text.lines().filter(|l| l.starts_with('✓')).map(|l| cols(&l[..l.find("  ").unwrap()]) + l[l.find("  ").unwrap()..].chars().take_while(|c| *c == ' ').count()).collect();
        assert!(at.windows(2).all(|w| w[0] == w[1]), "{text}");
    }

    /// A terminal that may not write the data root (a sandbox) has not checked it; another failure is broken.
    #[test]
    fn a_sandbox_is_not_a_broken_data_root() {
        let mut g = good();
        g.data_write = Some(Err(Wrote::Denied("/r（permission denied）".into())));
        assert_eq!(level(&g, "data"), Some(Level::Skip));
        g.data_write = Some(Err(Wrote::Failed("/r（read-only filesystem）".into())));
        assert_eq!(level(&g, "data"), Some(Level::Fail));
        // An older service has no host_health: upgrade first.
        g.host = Some(json!({"ok": false, "error": "unknown cmd"}));
        assert_eq!(line(&g, "host").fix().unwrap(), "本机的 rApp 升级以后再看");
    }

    /// Item 20: the service not running is its line alone, broken.
    #[test]
    fn no_service_is_one_line() {
        let c = checks(&Got::default());
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].id, c[0].level), ("service", Level::Fail));
        assert_eq!(exit_code(&c), 1);
        assert!(c[0].fix().unwrap().contains("打开 rApp"));
    }

    /// Item 21: a relay that cannot be reached is broken, with why.
    #[test]
    fn a_relay_that_cannot_be_reached() {
        let mut g = good();
        g.status.as_mut().unwrap()["relay"] = json!("error");
        g.status.as_mut().unwrap()["relay_error"] = json!("dns error: failed to lookup address");
        g.relay_check = Some(json!({"ok": false, "error": "dns error: failed to lookup address"}));
        let r = line(&g, "relay");
        assert_eq!(r.level, Level::Fail);
        assert!(r.why.contains("dns error"), "{}", r.why);
        assert_eq!(line(&g, "relay_out").level, Level::Fail);
        assert_eq!(exit_code(&checks(&g)), 1);
        // A key the relay does not know: its own words.
        g.status.as_mut().unwrap()["relay_error"] = json!(rapp_conn::relay::BAD_KEY);
        assert!(line(&g, "relay").fix().unwrap().contains("重新填 key"));
        // Still connecting: to look at.
        g.status.as_mut().unwrap()["relay"] = json!("connecting");
        assert_eq!(level(&g, "relay"), Some(Level::Warn));
        // No relay: good, one sentence, and no line of the way out.
        let mut g = good();
        g.status.as_mut().unwrap()["relay_addr"] = Value::Null;
        assert_eq!(line(&g, "relay").why, "没设中继，只在局域网里用");
        assert_eq!(level(&g, "relay_out"), None);
    }

    /// Item 22: two center services are to look at, both named.
    #[test]
    fn two_center_services() {
        let mut g = good();
        g.state = Some(json!({"ok": true, "url": "http://localhost:28003", "sinks": [
            {"id": "111111111", "port": 8102, "local": false, "chosen": true},
            {"id": "222222222", "port": 8102, "local": false, "chosen": false}]}));
        let c = line(&g, "center");
        assert_eq!(c.level, Level::Warn);
        assert!(c.fix().unwrap().starts_with("高桥 和 mini 上都开着中心服务"), "{:?}", c.fix());
        assert_eq!(exit_code(&checks(&g)), 8);
        // In use and not answering: broken.
        let mut g = good();
        g.center_health = Some(Err("连不上（ConnectionRefused）".into()));
        assert_eq!(level(&g, "center"), Some(Level::Fail));
        // Kept by the tries alone; switched within the hour.
        let mut g = good();
        g.state.as_mut().unwrap()["sinks"][0]["kept"] = json!(true);
        assert!(line(&g, "center").why.contains("中继的名单里现在没有它"));
        let mut g = good();
        g.state.as_mut().unwrap()["switched"] = json!({"from": "222222222", "to": "111111111", "reason": "smaller", "at": 2_000_000_000 - 600});
        assert!(line(&g, "center").why.contains("10 分钟前从 mini 换过来"));
        g.state.as_mut().unwrap()["switched"]["at"] = json!(2_000_000_000 - 7200);
        assert_eq!(level(&g, "center"), Some(Level::Ok));
        // None at all: good, one sentence.
        let mut g = good();
        g.state = Some(json!({"ok": true, "sinks": []}));
        assert_eq!(line(&g, "center").why, "没开中心服务，设置不在设备间同步");
    }

    /// Item 23: what did not come in time is 没查到, the rest goes on, and it is never good.
    #[test]
    fn what_did_not_answer_is_not_checked() {
        let mut g = good();
        (g.state, g.terms, g.host, g.relay_check, g.center_health) = (None, None, None, None, None);
        let c = checks(&g);
        for id in ["center", "term", "host", "relay_out"] {
            assert_eq!(level(&g, id), Some(Level::Skip), "{id}");
        }
        assert_eq!(exit_code(&c), 0, "not checked is not a failure");
        assert!(render("h", &c, None).contains("4 处没查到"));
    }

    /// Item 25: the JSON's shape, and a code on each line that is not good.
    #[test]
    fn the_json_has_its_shape() {
        let mut g = good();
        g.disk_free = Some(3 << 30);
        let c = checks(&g);
        let v = to_json(&json!({"id": "250068177", "name": "森的 MacBook"}), "0.15.280", &c, None);
        assert_eq!((&v["ok"], &v["warn"], &v["fail"], &v["version"]), (&json!(true), &json!(1), &json!(0), &json!("0.15.280")));
        for row in v["checks"].as_array().unwrap() {
            for k in ["id", "level", "what", "why", "fix", "code", "args"] {
                assert!(row.get(k).is_some(), "{k}: {row}");
            }
            if row["level"] != "ok" {
                assert!(row["code"].as_str().is_some_and(|c| c.starts_with("doc_")), "{row}");
                assert!(row["fix"].is_string(), "{row}");
            }
        }
        assert!(v.get("net").is_none());
        // Every code has its words.
        for c in FIXES.iter().map(|(c, _)| *c) {
            assert!(c.starts_with("doc_"));
        }
    }

    #[test]
    fn disk_update_perms_host_and_skills() {
        let mut g = good();
        g.disk_free = Some(512 << 20);
        assert_eq!(level(&g, "disk"), Some(Level::Fail));
        g.disk_free = Some(3 << 30);
        assert_eq!(line(&g, "disk").why, "只剩 3.0 GB");
        let mut g = good();
        let u = &mut g.status.as_mut().unwrap()["update"];
        (u["latest"], u["auto_update"]) = (json!("0.15.281"), json!(false));
        assert_eq!(line(&g, "update").why, "有新版本 0.15.281，自动升级关着");
        g.status.as_mut().unwrap()["update"]["state"] = json!("failed");
        g.status.as_mut().unwrap()["update"]["error"] = json!("下载失败");
        assert_eq!(line(&g, "update").why, "上一次升级没成功：下载失败");
        g.status.as_mut().unwrap()["update"]["needs_confirm"] = json!(true);
        assert!(line(&g, "update").why.contains("签名"));
        g.status.as_mut().unwrap()["update"]["clock_wrong"] = json!(true);
        assert_eq!(line(&g, "update").code, Some("doc_update_clock"));
        let mut g = good();
        g.status.as_mut().unwrap()["permissions"]["accessibility"] = json!(false);
        assert_eq!(line(&g, "perms").fix().unwrap(), "在「系统设置 › 隐私与安全性」里给 rApp 打开「辅助功能」");
        g.macos = false;
        assert_eq!(level(&g, "perms"), None, "not on Windows and Linux");
        // The Host: down is broken; long at work, to look at, with the line it began with.
        let mut g = good();
        g.host.as_mut().unwrap()["host"]["down"] = json!(true);
        assert_eq!(level(&g, "host"), Some(Level::Fail));
        assert!(line(&g, "host").fix().unwrap().contains("重新上岗"));
        let mut g = good();
        let h = &mut g.host.as_mut().unwrap()["host"];
        (h["state"], h["working_secs"], h["working_on"]) = (json!("working"), json!(14 * 60), json!("巡检：看一下"));
        assert_eq!(line(&g, "host").why, "森·太一 这一轮已经 14 分钟：「巡检：看一下」");
        g.host.as_mut().unwrap()["host"]["working_secs"] = json!(5 * 60);
        assert_eq!(level(&g, "host"), Some(Level::Ok));
        // Off: good, one sentence, and no line of skills.
        let mut g = good();
        g.host = Some(json!({"ok": true, "on": false, "host": null, "skills": null}));
        assert_eq!(line(&g, "host").why, "没开 Host 组件");
        assert_eq!(level(&g, "host_skills"), None);
        // Skills: one the user changed is to look at, with the command; one taken away is said only.
        let mut g = good();
        g.host.as_mut().unwrap()["skills"] = json!([{"name": "rapp-host-who", "state": "changed"}, {"name": "rapp-host-maze", "state": "deleted"}]);
        let s = line(&g, "host_skills");
        assert_eq!(s.level, Level::Warn);
        assert_eq!(s.fix().unwrap(), "要换成新的，运行 rapp host install --harness claude（会盖掉你的改动）");
        g.host.as_mut().unwrap()["skills"] = json!([{"name": "rapp-host-maze", "state": "deleted"}]);
        assert_eq!(line(&g, "host_skills").why, "是这个版本的（rapp-host-maze 被删了，没补）");
        // macOS system mode.
        let mut g = good();
        g.status.as_mut().unwrap()["system_checks"] = json!({"filevault": true, "daemon": true, "owner": true, "data_readable": true, "autorestart": false});
        assert_eq!(line(&g, "system").why, "开着 FileVault，开机要先输密码；停电后不会自己开机");
        // The headless Linux package (Linux alignment check #6).
        let mut g = good();
        g.status.as_mut().unwrap()["system_checks"] = json!({"os": "linux", "unit_enabled": true, "unit_active": true, "rolled_back": false, "tmux": true, "ntp": true});
        assert_eq!((level(&g, "system"), line(&g, "system").what), (Some(Level::Ok), "系统"));
        g.status.as_mut().unwrap()["system_checks"] = json!({"os": "linux", "unit_enabled": false, "rolled_back": true, "tmux": false, "ntp": false});
        let s = line(&g, "system");
        assert_eq!(s.level, Level::Warn);
        assert_eq!(s.why, "rapp.service 开机不会自己起；新版本起不来，自动退回了上一版；没装 tmux，开不了终端；时间没跟网络对上");
        assert!(s.fix().unwrap().contains("systemctl status rapp.service"), "{:?}", s.fix());
        // The Linux desktop (linux-parity #15): the user service, the Host's sandbox, the clock.
        let mut g = good();
        g.status.as_mut().unwrap()["system_checks"] = json!({"os": "linux", "desktop": true, "unit_enabled": true, "unit_active": true, "bwrap": true, "socat": true, "ntp": true});
        assert_eq!(line(&g, "system").level, Level::Ok);
        g.status.as_mut().unwrap()["system_checks"] = json!({"os": "linux", "desktop": true, "unit_active": false, "bwrap": false, "socat": true, "ntp": true});
        let s = line(&g, "system");
        assert_eq!(s.level, Level::Warn);
        assert_eq!(s.why, "rapp-service.service 没在跑；没装 bubblewrap，Host 进不了沙箱");
        assert!(s.fix().unwrap().contains("systemctl --user status rapp-service.service") && s.fix().unwrap().contains("pacman"), "{:?}", s.fix());
        // Terminals off: good; term.json broken: not.
        let mut g = good();
        g.terms = Some(json!({"ok": false, "error": "terminal sessions are off"}));
        assert_eq!(level(&g, "term"), Some(Level::Ok));
        g.terms = Some(json!({"ok": false, "error": "term.json is invalid: not the expected JSON (Syntax)"}));
        assert_eq!(level(&g, "term"), Some(Level::Fail));
    }

    /// Item 24: one device online, one away, one too old to say its version; away does not count.
    #[test]
    fn net_lines() {
        let rows = [
            json!({"id": "111111111", "name": "高桥", "ok": true, "path": "lan", "v": "0.15.280", "skew_ms": 1500}),
            json!({"id": "222222222", "name": "mini", "ok": false, "error": "offline"}),
            json!({"id": "333333333", "name": "老的", "ok": true, "path": "relay"}),
            json!({"id": "444444444", "name": "钟慢", "ok": true, "path": "relay", "v": "0.15.280", "skew_ms": -7 * 3600 * 1000}),
        ];
        assert_eq!(net_line(&rows[0]), ("✓ 高桥  在线，走局域网，0.15.280，钟差 1 秒".into(), false));
        assert_eq!(net_line(&rows[1]).0, "· mini  离线");
        assert_eq!(net_line(&rows[2]).0, "✓ 老的  在线，走中继，对方版本旧，没报");
        assert!(net_line(&rows[3]).1 && net_line(&rows[3]).0.contains("对方电脑的时间不对"));
        let g = good();
        let c = checks(&g);
        assert_eq!(exit_code(&c), 0, "other devices do not count");
        let text = render("h", &c, Some(&rows));
        assert!(text.contains("别的设备：\n  ✓ 高桥") && text.contains("· mini  离线"), "{text}");
        let v = to_json(&json!({}), "x", &c, Some(&rows));
        assert_eq!(v["net"].as_array().map(Vec::len), Some(4));
    }

    #[tokio::test]
    async fn health_only_asks_this_computer() {
        assert!(health("http://10.0.0.2:8102").await.unwrap_err().contains("不是本机"));
        assert!(health("https://localhost:8102").await.is_err());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (mut s, _) = l.accept().await.unwrap();
            let mut b = [0u8; 512];
            let _ = s.read(&mut b).await;
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ok\":true}").await.unwrap();
        });
        assert_eq!(health(&format!("http://localhost:{port}")).await.unwrap(), json!({"ok": true}));
    }
}
