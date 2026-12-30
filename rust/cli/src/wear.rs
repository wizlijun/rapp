//! `rapp host wear` (round-table data spec 2026-12-31 §3.2): the Hosts' wardrobes in the center service. Anybody reads them;
//! a Host changes its own; `--on` another Host's is the owner's (the owner's token, as `rapp host face seal`).
//! `import` puts in what the round table kept on this computer.

use crate::face::{put, refused, OWNER_LINE};
use crate::ipc::{self, Gone};
use crate::pack;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const CALL: Duration = Duration::from_secs(180);

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Ls,
    Get { outfit: Option<String>, to: Option<PathBuf> },
    Add { dir: PathBuf, wear: bool },
    Use(String),
    Back,
    Hold(bool),
    Off,
    Rm(String),
    /// `from`: the round table's own folder.
    Import { from: Option<PathBuf> },
}

#[derive(Debug, PartialEq, Default)]
pub struct Opts {
    pub on: Option<String>,
    /// `--by`: whose doing it is, `owner` or `host`. Unsaid: the owner's with the owner's token, else the Host's.
    pub by: Option<&'static str>,
    pub json: bool,
}

pub const USAGE: &str = "要写 ls、get、add、use、back、hold、unhold、off、rm 或 import";
const OLD_SERVICE: &str = "没做 · 本机的 rApp 服务太旧，不认 host wear；先升级";

/// `args`: what follows `rapp host wear`.
pub fn parse(args: &[String]) -> Result<(Cmd, Opts), String> {
    let (mut o, mut words, mut to, mut from, mut wear) = (Opts::default(), Vec::new(), None, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().filter(|v| !v.is_empty()).cloned().ok_or_else(|| format!("{a} 后面要写东西"));
        match a.as_str() {
            "--json" => o.json = true,
            "--wear" => wear = true,
            "--on" => o.on = Some(value()?),
            "--to" => to = Some(PathBuf::from(value()?)),
            "--from" => from = Some(PathBuf::from(value()?)),
            "--by" => {
                o.by = match value()?.as_str() {
                    "host" => Some("host"),
                    "owner" => Some("owner"),
                    v => return Err(format!("--by 后面写 host 或 owner：{v}")),
                }
            }
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            _ => words.push(a.clone()),
        }
    }
    let Some((verb, rest)) = words.split_first() else { return Err(USAGE.into()) };
    let outfit = || rest.first().cloned().ok_or_else(|| "要写哪一身（rapp host wear ls 看）".to_string());
    let (cmd, most) = match verb.as_str() {
        "ls" => (Cmd::Ls, 0),
        "get" => (Cmd::Get { outfit: rest.first().cloned(), to: to.take() }, 1),
        "add" => (Cmd::Add { dir: rest.first().map(PathBuf::from).ok_or("要写角色包的目录：rapp host wear add <目录>")?, wear: std::mem::take(&mut wear) }, 1),
        "use" => (Cmd::Use(outfit()?), 1),
        "back" => (Cmd::Back, 0),
        "hold" => (Cmd::Hold(true), 0),
        "unhold" => (Cmd::Hold(false), 0),
        "off" => (Cmd::Off, 0),
        "rm" => (Cmd::Rm(outfit()?), 1),
        "import" => (Cmd::Import { from: from.take() }, 0),
        v => return Err(format!("不认识的命令：host wear {v}")),
    };
    if let Some(w) = rest.get(most) {
        return Err(format!("多写了：{w}"));
    }
    for (left, flag) in [(to.is_some(), "--to"), (from.is_some(), "--from"), (wear, "--wear")] {
        if left {
            return Err(format!("{verb} 用不上 {flag}"));
        }
    }
    Ok((cmd, o))
}

/// What a refusal says.
pub fn line_of(r: &Value) -> String {
    let mb = |v: &Value| format!("{:.1} MB", v.as_f64().unwrap_or(0.0) / 1_048_576.0);
    match r["error"].as_str().unwrap_or("") {
        "refused" if r["kept"] == true => format!("没换上 · {}。这一身已经放进衣橱（{}），过后再换", r["message"].as_str().unwrap_or(""), r["outfit"].as_str().unwrap_or("")),
        "refused" => format!("没做 · {}", r["message"].as_str().unwrap_or("")),
        "no_center" => "没写 · 这台没有接中心服务：衣橱放在中心服务里".into(),
        "center_down" => "中心服务连不上，什么也没写；过一会再来".into(),
        "no card" => "这位 Host 还没有身份卡，衣橱跟着身份卡走（它自己先 rapp host face draft）".into(),
        "too_big" if r["max"].is_u64() => format!("没存 · 图太大：转成 WebP 后一共 {}，最多 {}", mb(&r["size"]), mb(&r["max"])),
        "too_big" | "too_many" => "没存 · 太大了".into(),
        "missing" => format!("没存 · 缺 {}", r["file"].as_str().unwrap_or("一张图")),
        "bad_name" | "not_webp" => format!("没存 · 文件不对：{}", r["file"].as_str().unwrap_or("")),
        "broken" => "取不齐：中心服务里有一块是坏的，先用别的一身".into(),
        "stale" => "没做 · 别人正在改同一个衣橱；再来一次".into(),
        "too_old" => "没做 · 中心服务太旧，先升级".into(),
        "owner only" => OWNER_LINE.into(),
        "unknown cmd" => OLD_SERVICE.into(),
        "usage" => format!("没做 · {}", r["message"].as_str().unwrap_or("character.json 里的 outfit 不对：level 是 0 到 9，kind 是小写字母、数字和 -")),
        "not_running" => "rApp 服务没在运行".into(),
        e => format!("没做成：{e}"),
    }
}

/// The request for `body` (`op` and what it takes). Reading, and this device's own Host's: `host_wear`. With `--on`, a
/// change is the owner's; without the owner's token it goes as this device's own and the service says whose it is.
pub fn request(mut body: Value, o: &Opts, local: &Path) -> Value {
    let reads = matches!(body["op"].as_str(), Some("ls" | "get"));
    body["cmd"] = json!("host_wear");
    if !reads {
        body["by"] = json!(o.by.unwrap_or("host"));
    }
    let Some(on) = &o.on else { return body };
    body["device"] = json!(on);
    if reads {
        return body;
    }
    let mut any = body.clone();
    any["cmd"] = json!("host_wear_any");
    any["by"] = json!(o.by.unwrap_or("owner"));
    ipc::with_owner_in(any, local).unwrap_or(body)
}

fn add_body(p: &pack::Pack, wear: bool) -> Value {
    json!({"op": "add", "manifest": p.manifest, "files": pack::to_json(&p.files), "wear": wear})
}

async fn ask(body: Value, o: &Opts) -> Value {
    match ipc::call(request(body, o, &ipc::local_dir()), CALL).await {
        Ok(r) => r,
        Err(Gone) => json!({"ok": false, "error": "not_running"}),
    }
}

fn stop(o: &Opts, r: &Value) -> ! {
    let code = r["error"].as_str().unwrap_or("").to_string();
    refused(o.json, &code, &line_of(r), r)
}

/// An outfit in a line: its name, when it was made, whether it is worn, its number.
fn outfit_line(id: &str, out: &Value, worn: Option<&str>) -> String {
    let now = if worn == Some(id) {
        "穿着"
    } else if out["replaced"] == true {
        "换掉的旧图"
    } else {
        ""
    };
    format!("{}\t{}\t{now}\t{id}", out["name"].as_str().unwrap_or("?"), out["made_at"].as_str().unwrap_or(""))
}

pub fn list_lines(r: &Value) -> Vec<String> {
    let w = &r["wardrobe"];
    let worn = w["worn"]["outfit"].as_str();
    let mut all: Vec<(&String, &Value)> = w["outfits"].as_object().into_iter().flatten().collect();
    all.sort_by_key(|(_, o)| std::cmp::Reverse((o["added_at"].as_str().unwrap_or(""), o["name"].as_str().unwrap_or(""))));
    let mut lines: Vec<String> = all.iter().map(|(id, o)| outfit_line(id, o, worn)).collect();
    if lines.is_empty() {
        lines.push("衣橱是空的".into());
    }
    if worn.is_none() {
        lines.push("现在没穿自己的，桌上是新人的样子".into());
    }
    if w["hold"] == true {
        lines.push("东家说了先别换".into());
    }
    if r["center"] == false {
        lines.push("（读不到中心服务：这是本机的副本）".into());
    }
    lines
}

/// What the round table kept for one Host.
#[derive(Default)]
pub struct Kept {
    /// Oldest first.
    pub packs: Vec<pack::Pack>,
    /// Its `state.json`.
    pub state: Value,
    /// The outfits that cannot be read, and why.
    pub bad: Vec<String>,
}

/// What the round table kept for `device` under `home`. With no wardrobe, the pack in `characters/` is the one outfit, worn.
pub fn kept(home: &Path, device: &str) -> Result<Kept, String> {
    let dir = home.join("wardrobe").join(device);
    let (mut packs, mut bad) = (Vec::new(), Vec::new());
    if let Ok(rd) = std::fs::read_dir(dir.join("outfits")) {
        for e in rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.path().is_dir()) {
            match pack::read(&e.path()) {
                Ok(p) => packs.push(p),
                Err(w) => bad.push(format!("{}\t没搬：{w}", e.file_name().to_string_lossy())),
            }
        }
    }
    let mut state = pack::read_file(&dir.join("state.json"))?.and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or(json!({}));
    // The round table took its own off for the center service's: this is what it wore until then.
    if let Some(was) = state.get("handed").filter(|h| h.is_object() && state["wearing"].is_null()).cloned() {
        (state["wearing"], state["since"]) = (was["outfit"].clone(), was["since"].clone());
    }
    if packs.is_empty() && bad.is_empty() {
        let worn = home.join("characters").join(device);
        // With the round table's mark on it, it came from the center service.
        if !worn.is_dir() || worn.join(".center.json").exists() {
            return Err(format!("{} 里没有 {device} 的角色包", home.display()));
        }
        let p = pack::read(&worn).map_err(|w| format!("{}：{w}", worn.display()))?;
        state["wearing"] = json!(name_of(&p.manifest));
        packs.push(p);
    }
    packs.sort_by_key(|p| (made(&p.manifest), name_of(&p.manifest)));
    bad.sort();
    Ok(Kept { packs, state, bad })
}

fn made(manifest: &Value) -> String {
    manifest["source"]["made_at"].as_str().unwrap_or("").into()
}

/// An outfit's name, as the round table and the service both make it.
fn name_of(manifest: &Value) -> String {
    match (manifest["outfit"]["level"].as_u64(), manifest["outfit"]["kind"].as_str()) {
        (Some(l), Some(k)) => format!("l{l}-{k}"),
        _ => "legacy".into(),
    }
}

/// Whether a refusal is about the one outfit, and the others can go on.
fn only_this(r: &Value) -> bool {
    matches!(r["error"].as_str(), Some("too_big" | "missing" | "bad_name" | "not_webp" | "usage"))
}

/// The round table's own folder: `RAPP_ROUNDTABLE_HOME`, else `~/.rapp-roundtable`.
fn roundtable_home() -> Result<PathBuf, String> {
    if let Some(h) = std::env::var_os("RAPP_ROUNDTABLE_HOME").filter(|h| !h.is_empty()) {
        return Ok(h.into());
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).ok_or("找不到家目录，用 --from 写圆桌的目录")?;
    Ok(PathBuf::from(home).join(".rapp-roundtable"))
}

async fn import(from: Option<PathBuf>, o: &Opts) -> ! {
    let bad = |e: String| -> ! { refused(o.json, "usage", &e, &json!({})) };
    let home = from.map_or_else(roundtable_home, Ok).unwrap_or_else(|e| bad(e));
    let now = ask(json!({"op": "ls"}), o).await;
    if now["ok"] != true {
        stop(o, &now);
    }
    if now["center"] == false {
        stop(o, &json!({"error": "center_down"}));
    }
    let Kept { packs, state, bad: mut lines } = kept(&home, now["device"].as_str().unwrap_or("")).unwrap_or_else(|e| bad(e));
    // Moving house is the owner's doing: not gated, and no change of the Host's own. Which drawing of a name is the newest
    // and what goes on being worn, the service says from the wardrobe as it is then: other computers move theirs in too.
    let mine = Opts { on: o.on.clone(), by: Some("owner"), json: o.json };
    let (mut skipped, mut put_in, mut worn_id) = (lines.len(), Vec::new(), None);
    for p in &packs {
        let name = name_of(&p.manifest);
        let mut body = add_body(p, false);
        body["moved"] = json!(true);
        let r = ask(body, &mine).await;
        if only_this(&r) {
            lines.push(format!("{name}\t{}", line_of(&r)));
            skipped += 1;
            continue;
        }
        if r["ok"] != true {
            stop(o, &r);
        }
        if state["wearing"] == name.as_str() {
            worn_id = r["outfit"].as_str().map(String::from);
        }
        lines.push(format!("{name}\t存好了"));
        put_in.push(json!(name));
    }
    let mut put_on = None;
    if let Some(id) = worn_id {
        let r = ask(json!({"op": "wear", "outfit": id, "since": state["since"], "moved": true}), &mine).await;
        if r["ok"] != true {
            stop(o, &r);
        }
        put_on = state["wearing"].as_str().filter(|_| r["outfit"] == id.as_str());
        lines.push(match put_on {
            Some(name) => format!("现在穿的是 {name}"),
            None => "现穿的没动：中心服务里的是后来换的".into(),
        });
    } else {
        lines.push("现穿的没动：这台没穿自己的，或者穿的那一身没搬成".into());
    }
    if state["hold"] == true && (now["wardrobe"]["hold"].is_null() || put_on.is_some()) {
        let r = ask(json!({"op": "hold", "on": true}), &mine).await;
        if r["ok"] != true {
            stop(o, &r);
        }
        lines.push("「先别换」也带过去了".into());
    }
    put(o.json, &json!({"ok": true, "id": now["id"], "device": now["device"], "imported": put_in, "skipped": skipped, "worn": put_on}), &lines)
}

pub async fn run(cmd: Cmd, o: Opts) -> ! {
    let body = match &cmd {
        Cmd::Ls => json!({"op": "ls"}),
        Cmd::Get { outfit, .. } => json!({"op": "get", "outfit": outfit}),
        Cmd::Add { dir, wear } => match pack::read(dir) {
            Ok(p) => add_body(&p, *wear),
            Err(e) => refused(o.json, "check", &format!("没存 · {e}"), &json!({})),
        },
        Cmd::Use(outfit) => json!({"op": "wear", "outfit": outfit}),
        Cmd::Back => json!({"op": "back"}),
        Cmd::Hold(on) => json!({"op": "hold", "on": on}),
        Cmd::Off => json!({"op": "off"}),
        Cmd::Rm(outfit) => json!({"op": "rm", "outfit": outfit}),
        Cmd::Import { from } => import(from.clone(), &o).await,
    };
    let r = ask(body, &o).await;
    if r["ok"] != true {
        stop(&o, &r);
    }
    let lines = match cmd {
        Cmd::Ls => list_lines(&r),
        Cmd::Get { to, .. } => {
            if r["outfit"].is_null() {
                put(o.json, &r, &["现在没穿自己的，桌上是新人的样子".into()]);
            }
            let dir = to.unwrap_or_else(|| PathBuf::from(r["outfit"].as_str().unwrap_or("outfit")));
            let names = match pack::write(&dir, "character.json", &r["manifest"], &r["files"]) {
                Ok(n) => n,
                Err(e) => refused(o.json, "write", &e, &json!({})),
            };
            let mut lines = vec![format!("{} 张图写到 {}", names.len(), dir.display())];
            if r["center"] == false {
                lines.push("（读不到中心服务：这是本机的副本）".into());
            }
            put(o.json, &json!({"ok": true, "id": r["id"], "device": r["device"], "outfit": r["outfit"], "dir": dir, "files": names, "center": r["center"]}), &lines)
        }
        Cmd::Add { wear: true, .. } => vec![format!("存好了，也换上了：{}", r["name"].as_str().unwrap_or(""))],
        Cmd::Add { .. } => vec![format!("存进衣橱了：{}（{}）", r["name"].as_str().unwrap_or(""), r["outfit"].as_str().unwrap_or(""))],
        Cmd::Use(w) => vec![format!("换上了 {w}")],
        Cmd::Back => vec!["换回上一身了；换下来的这身，7 天内 Host 不会自己再穿".into()],
        Cmd::Hold(true) => vec!["记下了：先别换".into()],
        Cmd::Hold(false) => vec!["可以换了".into()],
        Cmd::Off => vec!["脱下来了，桌上是新人的样子".into()],
        Cmd::Rm(w) => vec![format!("删掉了 {w}")],
        Cmd::Import { .. } => Vec::new(),
    };
    put(o.json, &r, &lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::exit_of;
    use crate::pack::tests::pack_in;

    fn p(s: &str) -> Result<(Cmd, Opts), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn wear_parses() {
        assert_eq!(p("ls --json").unwrap(), (Cmd::Ls, Opts { json: true, ..Opts::default() }));
        assert_eq!(p("get --on 托尼 --to out").unwrap(), (Cmd::Get { outfit: None, to: Some("out".into()) }, Opts { on: Some("托尼".into()), ..Opts::default() }));
        assert_eq!(p("get l3-dev").unwrap().0, Cmd::Get { outfit: Some("l3-dev".into()), to: None });
        assert_eq!(p("add d --wear --by owner").unwrap(), (Cmd::Add { dir: "d".into(), wear: true }, Opts { by: Some("owner"), ..Opts::default() }));
        assert_eq!(p("use l3-dev --by host").unwrap(), (Cmd::Use("l3-dev".into()), Opts { by: Some("host"), ..Opts::default() }));
        assert_eq!(p("back").unwrap().0, Cmd::Back);
        assert_eq!((p("hold").unwrap().0, p("unhold").unwrap().0), (Cmd::Hold(true), Cmd::Hold(false)));
        assert_eq!(p("off").unwrap().0, Cmd::Off);
        assert_eq!(p("rm of-abcd2345").unwrap().0, Cmd::Rm("of-abcd2345".into()));
        assert_eq!(p("import --from x").unwrap().0, Cmd::Import { from: Some("x".into()) });
        for (bad, why) in [
            ("", USAGE),
            ("x", "不认识的命令：host wear x"),
            ("ls a", "多写了：a"),
            ("add", "要写角色包的目录：rapp host wear add <目录>"),
            ("add a b", "多写了：b"),
            ("use", "要写哪一身（rapp host wear ls 看）"),
            ("rm", "要写哪一身（rapp host wear ls 看）"),
            ("use a --wear", "use 用不上 --wear"),
            ("ls --to x", "ls 用不上 --to"),
            ("back --from x", "back 用不上 --from"),
            ("ls --by cat", "--by 后面写 host 或 owner：cat"),
            ("ls --on", "--on 后面要写东西"),
            ("ls --x", "不认识的选项：--x"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    #[test]
    fn another_hosts_wardrobe_takes_the_owners_token() {
        let t = tempfile::tempdir().unwrap();
        let on = Opts { on: Some("591813612".into()), ..Opts::default() };
        let back = || json!({"op": "back"});
        assert_eq!(request(back(), &Opts::default(), t.path()), json!({"cmd": "host_wear", "op": "back", "by": "host"}));
        // No token to be had (a Host's terminal): the service says whether it is its own.
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        assert_eq!(request(back(), &on, t.path()), json!({"cmd": "host_wear", "op": "back", "by": "host", "device": "591813612"}));
        std::fs::write(t.path().join("owner.token"), "fake-owner\n").unwrap();
        let any = |by: &str| json!({"cmd": "host_wear_any", "op": "back", "by": by, "device": "591813612", "owner": "fake-owner"});
        assert_eq!(request(back(), &on, t.path()), any("owner"), "with the owner's token it is the owner");
        assert_eq!(request(back(), &Opts { by: Some("host"), ..on }, t.path()), any("host"), "unless a Host says it is its own: then it is held to its rules");
        let on = Opts { on: Some("托尼".into()), ..Opts::default() };
        assert_eq!(request(json!({"op": "ls"}), &on, t.path()), json!({"cmd": "host_wear", "op": "ls", "device": "托尼"}), "reading takes no token");
        assert_eq!((exit_of("owner only"), exit_of("center_down"), exit_of("refused")), (5, 4, 1));
    }

    #[test]
    fn refusals_say_what_to_do() {
        assert_eq!(line_of(&json!({"error": "refused", "reason": "hold", "message": "东家说了先别换（hold），这一身不换"})), "没做 · 东家说了先别换（hold），这一身不换");
        assert_eq!(line_of(&json!({"error": "refused", "message": "今天已经自己换过一次了，明天再换", "kept": true, "outfit": "of-abcd2345"})), "没换上 · 今天已经自己换过一次了，明天再换。这一身已经放进衣橱（of-abcd2345），过后再换");
        assert_eq!(line_of(&json!({"error": "too_big", "size": 3145728, "max": 2097152})), "没存 · 图太大：转成 WebP 后一共 3.0 MB，最多 2.0 MB");
        assert_eq!(line_of(&json!({"error": "unknown cmd"})), OLD_SERVICE);
    }

    #[test]
    fn a_wardrobe_in_lines() {
        let r = json!({"center": false, "wardrobe": {"worn": {"outfit": "of-b"}, "hold": true, "outfits": {
            "of-a": {"name": "legacy", "made_at": "2026-12-28", "added_at": "1", "replaced": false},
            "of-b": {"name": "l3-dev", "made_at": "2026-12-30", "added_at": "2", "replaced": false}}}});
        assert_eq!(list_lines(&r), ["l3-dev\t2026-12-30\t穿着\tof-b", "legacy\t2026-12-28\t\tof-a", "东家说了先别换", "（读不到中心服务：这是本机的副本）"]);
        assert_eq!(list_lines(&json!({"center": true, "wardrobe": null})), ["衣橱是空的", "现在没穿自己的，桌上是新人的样子"]);
    }

    #[test]
    fn what_the_round_table_kept_goes_oldest_first() {
        let t = tempfile::tempdir().unwrap();
        let w = t.path().join("wardrobe/591813612");
        pack_in(&w.join("outfits/l3-dev"), 10, Some((3, "dev")), "2026-12-30");
        pack_in(&w.join("outfits/legacy"), 90, None, "2026-12-28");
        pack_in(&w.join("outfits/.l3-dev.tmp"), 10, Some((3, "dev")), "2026-12-30");
        std::fs::write(w.join("state.json"), r#"{"v":1,"wearing":"l3-dev","since":"2026-12-30T00:00:00Z","by":"host"}"#).unwrap();
        std::fs::create_dir_all(w.join("outfits/l4-ops")).unwrap();
        let Kept { packs, state, bad } = kept(t.path(), "591813612").unwrap();
        assert!(bad.len() == 1 && bad[0].starts_with("l4-ops\t没搬："), "one that cannot be read does not stop the others: {bad:?}");
        assert_eq!(packs.iter().map(|p| name_of(&p.manifest)).collect::<Vec<_>>(), ["legacy", "l3-dev"]);
        assert_eq!(state["wearing"], "l3-dev");
        // The center service's went on in its place meanwhile: what this computer wore until then, and since when.
        std::fs::write(w.join("state.json"), r#"{"v":1,"wearing":null,"since":"2026-12-31T00:00:00Z","by":"owner","handed":{"outfit":"legacy","since":"2026-12-29T00:10:00Z"}}"#).unwrap();
        let state = kept(t.path(), "591813612").unwrap().state;
        assert_eq!((state["wearing"].clone(), state["since"].clone()), (json!("legacy"), json!("2026-12-29T00:10:00Z")));
        // A copy of the center service's is not this computer's own.
        pack_in(&t.path().join("characters/100200301"), 5, None, "2026-12-27");
        std::fs::write(t.path().join("characters/100200301/.center.json"), "{}").unwrap();
        assert!(kept(t.path(), "100200301").is_err());
        // Before the wardrobe there was only what is worn.
        pack_in(&t.path().join("characters/785642303"), 5, None, "2026-12-27");
        let Kept { packs, state, .. } = kept(t.path(), "785642303").unwrap();
        assert_eq!((packs.len(), state["wearing"].clone()), (1, json!("legacy")));
        assert!(kept(t.path(), "100200300").err().unwrap().ends_with("里没有 100200300 的角色包"));
    }
}
