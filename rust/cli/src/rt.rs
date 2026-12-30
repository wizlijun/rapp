//! `rapp rt` (round-table data spec 2026-12-31 §2, §5): the round table's themes and recruits in the center service.
//! Anybody reads them and puts a candidate in; `save`, `keep`, `use` and `rm` are the owner's (the owner's token).
//! `pull` fetches what every device shows into a folder of the asker's, for the round table's window.

use crate::face::{put, refused, OWNER_LINE};
use crate::ipc::{self, Gone};
use crate::pack::{self, read_file, STATES};
use crate::webp::to_webp;
use rapp_patrol::rtset::{Kind, PARTS};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const CALL: Duration = Duration::from_secs(180);

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Ls(Kind),
    Get { kind: Kind, id: Option<String>, to: Option<PathBuf> },
    /// `kept`: the owner's `save`; `now`: used at once.
    Put { kind: Kind, dir: PathBuf, name: String, base: Option<String>, kept: bool, now: bool },
    Keep(Kind, String),
    /// None: what ships with the app.
    Use(Kind, Option<String>),
    Rm(Kind, String),
    Pull { to: PathBuf },
}

pub const USAGE: &str = "要写 rapp rt theme … 、rapp rt recruit … 或 rapp rt pull --to <目录>";
const OLD_SERVICE: &str = "没做 · 本机的 rApp 服务太旧，不认 rapp rt；先升级";

fn word(k: Kind) -> &'static str {
    match k {
        Kind::Theme => "theme",
        Kind::Recruit => "recruit",
    }
}

fn config_name(k: Kind) -> &'static str {
    match k {
        Kind::Theme => "theme.json",
        Kind::Recruit => "character.json",
    }
}

/// `args`: what follows `rapp rt`.
pub fn parse(args: &[String]) -> Result<(Cmd, bool), String> {
    let (mut json, mut words) = (false, Vec::new());
    let (mut to, mut name, mut base, mut now, mut default) = (None, None, None, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().filter(|v| !v.is_empty()).cloned().ok_or_else(|| format!("{a} 后面要写东西"));
        match a.as_str() {
            "--json" => json = true,
            "--use" => now = true,
            "--default" => default = true,
            "--to" => to = Some(PathBuf::from(value()?)),
            "--name" => name = Some(value()?),
            "--base" => base = Some(value()?),
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            _ => words.push(a.clone()),
        }
    }
    let mut words = words.into_iter();
    let first = words.next().ok_or(USAGE)?;
    let (cmd, what) = if first == "pull" {
        (Cmd::Pull { to: to.take().ok_or("要写放到哪：rapp rt pull --to <目录>")? }, "pull".to_string())
    } else {
        let kind = Kind::parse(&first).ok_or_else(|| format!("不认识的命令：rt {first}"))?;
        let verb = words.next().ok_or_else(|| format!("rt {first} 后面要写 ls、get、submit、save、keep、use 或 rm"))?;
        let mut which = || words.next().ok_or_else(|| format!("要写哪一个（rapp rt {first} ls 看）"));
        let cmd = match verb.as_str() {
            "ls" => Cmd::Ls(kind),
            "get" => Cmd::Get { kind, id: words.next(), to: to.take() },
            "submit" | "save" => Cmd::Put {
                kind,
                dir: words.next().map(PathBuf::from).ok_or_else(|| format!("要写放图的目录：rapp rt {first} {verb} <目录> --name <名字>"))?,
                name: name.take().ok_or("要起个名字：--name <名字>")?,
                base: base.take(),
                kept: verb == "save",
                now: verb == "save" && std::mem::take(&mut now),
            },
            "keep" => Cmd::Keep(kind, which()?),
            "use" if std::mem::take(&mut default) => Cmd::Use(kind, None),
            "use" => Cmd::Use(kind, Some(which()?)),
            "rm" => Cmd::Rm(kind, which()?),
            v => return Err(format!("不认识的命令：rt {first} {v}")),
        };
        (cmd, verb)
    };
    if let Some(w) = words.next() {
        return Err(format!("多写了：{w}"));
    }
    for (left, flag) in [(to.is_some(), "--to"), (name.is_some(), "--name"), (base.is_some(), "--base"), (now, "--use"), (default, "--default")] {
        if left {
            return Err(format!("{what} 用不上 {flag}"));
        }
    }
    Ok((cmd, json))
}

pub fn line_of(r: &Value) -> String {
    let mb = |v: &Value| format!("{:.1} MB", v.as_f64().unwrap_or(0.0) / 1_048_576.0);
    match r["error"].as_str().unwrap_or("") {
        "check" => {
            let all: Vec<&str> = r["problems"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            format!("没存 · 有 {} 处不合规范：\n{}", all.len(), all.join("\n"))
        }
        "unknown" => "没有这一个（先 ls 看有哪些）".into(),
        "several" => "没做 · 叫这个名字的有好几个；先 ls，再写编号".into(),
        "candidate" => "没换 · 它还是候选，先 keep 留下".into(),
        "in_use" => "没删 · 正在用它；先换成别的，或者 use --default 换回自带的".into(),
        "too_many" => "没存 · 已经放满了，先删掉几个".into(),
        "too_big" if r["max"].is_u64() => format!("没存 · 图太大：转成 WebP 后一共 {}，最多 {}", mb(&r["size"]), mb(&r["max"])),
        "too_big" => "没存 · 太大了".into(),
        "bad_name" | "not_webp" => format!("没存 · 文件不对：{}", r["file"].as_str().unwrap_or("")),
        "no_center" => "没写 · 这台没有接中心服务：主题和新人放在中心服务里".into(),
        "center_down" => "中心服务连不上；过一会再来".into(),
        "broken" => "取不齐：中心服务里有一块是坏的，先用别的".into(),
        "stale" => "没做 · 别人正在改同一份清单；再来一次".into(),
        "too_old" => "没做 · 中心服务太旧，先升级".into(),
        "owner only" => OWNER_LINE.into(),
        "unknown cmd" => OLD_SERVICE.into(),
        "not_running" => "rApp 服务没在运行".into(),
        "usage" => "没做 · 名字要 1 到 40 个字".into(),
        e => format!("没做成：{e}"),
    }
}

/// The request for `body`: the owner's ones with the owner's token, or why there is none.
pub fn request(mut body: Value, local: &Path) -> Result<Value, String> {
    if matches!(body["op"].as_str(), Some("save" | "keep" | "use" | "rm")) {
        body["cmd"] = json!("rt_set_own");
        return ipc::with_owner_in(body, local).map_err(|e| e.to_string());
    }
    body["cmd"] = json!("rt_set");
    Ok(body)
}

async fn call(cmd: Value) -> Value {
    match ipc::call(cmd, CALL).await {
        Ok(r) => r,
        Err(Gone) => json!({"ok": false, "error": "not_running"}),
    }
}

fn stop(json: bool, r: &Value) -> ! {
    let code = match r["error"].as_str().unwrap_or("") {
        "unknown cmd" => "unsupported",
        c => c,
    };
    refused(json, code, &line_of(r), r)
}

type Files = BTreeMap<String, Vec<u8>>;

/// The picture `name` (no ending) of `dir`, PNG or WebP, as WebP.
fn picture(dir: &Path, name: &str, lossless: bool) -> Result<Option<Vec<u8>>, String> {
    for end in ["webp", "png"] {
        if let Some(b) = read_file(&dir.join(format!("{name}.{end}")))? {
            return to_webp(&b, lossless).map(Some).map_err(|e| format!("{name} {e}"));
        }
    }
    Ok(None)
}

fn config_of(dir: &Path, kind: Kind) -> Result<Value, String> {
    let name = config_name(kind);
    match read_file(&dir.join(name))? {
        None => Ok(Value::Null),
        Some(b) => serde_json::from_slice(&b).map_err(|e| format!("{name} 不是 JSON：{e}")),
    }
}

/// What a folder gives of an item. `based`: the rest comes from another one, so it may have only the parts that change.
pub fn gather(kind: Kind, dir: &Path, based: bool) -> Result<(Value, Files), String> {
    let mut files = Files::new();
    if kind == Kind::Recruit {
        if !based {
            return pack::read(dir).map(|p| (p.manifest, p.files));
        }
        let mut config = config_of(dir, kind)?;
        for s in STATES {
            if let Some(b) = picture(dir, s, false)? {
                files.insert(format!("{s}.webp"), b);
            }
            if let Some(b) = picture(&dir.join("tint"), s, true)? {
                files.insert(format!("tint/{s}.webp"), b);
            }
            if config.is_object() {
                config["states"][s] = json!(format!("{s}.webp"));
            }
        }
        return some(config, files, dir);
    }
    let config = config_of(dir, kind)?;
    if config.is_null() && !based {
        return Err(format!("没有 {}", dir.join("theme.json").display()));
    }
    let names = std::fs::read_dir(dir).map_err(|e| format!("读不了 {}：{e}", dir.display()))?;
    for name in names.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')) {
        let Some(stem) = name.strip_suffix(".webp").or_else(|| name.strip_suffix(".png")) else { continue };
        // What the window called the sheets before they had this name.
        let part = stem.strip_prefix("table-").filter(|s| s.starts_with("docs-")).unwrap_or(stem);
        if !PARTS.iter().any(|p| p.name == part) {
            return Err(format!("{name} 不在主题的部件清单里（见 docs/roundtable/theme-spec.md）"));
        }
        if files.contains_key(&format!("{part}.webp")) {
            return Err(format!("{part} 有两张图，只留一张"));
        }
        if let Some(b) = picture(dir, stem, false)? {
            files.insert(format!("{part}.webp"), b);
        }
    }
    some(config, files, dir)
}

fn some(config: Value, files: Files, dir: &Path) -> Result<(Value, Files), String> {
    if config.is_null() && files.is_empty() {
        return Err(format!("{} 里没有要存的东西", dir.display()));
    }
    Ok((config, files))
}

pub fn list_lines(kind: Kind, r: &Value) -> Vec<String> {
    let set = &r["set"];
    let used = rapp_patrol::rtset::used(set);
    let mut all: Vec<(&String, &Value)> = set["items"].as_object().into_iter().flatten().collect();
    all.sort_by_key(|(_, i)| std::cmp::Reverse(i["at"].as_str().unwrap_or("").to_string()));
    let mut lines: Vec<String> = all
        .iter()
        .map(|(id, i)| {
            let now = match (used == Some(id.as_str()), i["status"] == "kept") {
                (true, _) => "在用",
                (_, true) => "",
                _ => "候选",
            };
            format!("{}\t{}\t{now}\t{id}", i["name"].as_str().unwrap_or("?"), i["at"].as_str().unwrap_or(""))
        })
        .collect();
    if used.is_none() {
        lines.push(match kind {
            Kind::Theme => "现在用的是自带的主题".into(),
            Kind::Recruit => "现在用的是自带的新人".into(),
        });
    }
    if r["center"] == false {
        lines.push("（读不到中心服务：这是本机的副本）".into());
    }
    lines
}

/// A number that changes with what it is made of; it fits a JavaScript number.
fn version_of(v: &Value) -> u64 {
    let h = v.to_string().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    h & ((1 << 52) - 1)
}

/// The files of an item as the index has them.
fn index_files(files: &Value) -> Value {
    let one = |(n, f): (&String, &Value)| (n.clone(), json!({"sha256": f["sha256"], "bytes": f["size"]}));
    Value::Object(files.as_object().into_iter().flatten().map(one).collect())
}

/// A character of the index, the shape the window's own export gives it. `outfit`: which one it is, in the center service.
fn pack_entry(device: &str, outfit: &Value, name: &Value, m: &Value, files: &Value) -> Value {
    let has = |n: &str| files[n].is_object();
    let of = |pre: &str| -> Map<String, Value> { STATES.iter().map(|s| (s, format!("{pre}{s}.webp"))).filter(|(_, n)| has(n)).map(|(s, n)| (s.to_string(), json!(n))).collect() };
    let f = &m["framing"];
    let files = index_files(files);
    let mut e = json!({
        "device": device, "outfit_id": outfit, "ok": true, "problems": [], "kind": "stills",
        "name": if m["name"].is_string() { &m["name"] } else { name }, "color": m["color"], "framing": [f["x"], f["y"], f["scale"]],
        "states": of(""), "tint": of("tint/"), "light": m["light"], "version": version_of(&json!([m, files])), "model": null, "clips": {},
        "files": files, "manifest": m,
    });
    if m["outfit"].is_object() {
        e["outfit"] = m["outfit"].clone();
    }
    e
}

/// One thing `pull` fetches: what asks for it, and its files as `now` names them.
struct Item<'a> {
    ask: Value,
    files: &'a Value,
    entry: Value,
}

/// What `now` says there is: the theme, then the characters (the recruit is `@default`).
fn wanted(now: &Value) -> (Option<Item<'_>>, Vec<Item<'_>>) {
    let theme = &now["theme"];
    let theme = theme["id"].is_string().then(|| {
        let files = index_files(&theme["files"]);
        let entry = json!({"id": theme["id"], "name": theme["name"], "config": theme["config"], "version": version_of(&json!([theme["config"], files])), "files": files});
        Item { ask: json!({"cmd": "rt_set", "op": "get", "kind": "theme", "id": theme["id"]}), files: &theme["files"], entry }
    });
    let mut packs = Vec::new();
    let r = &now["recruit"];
    if r["id"].is_string() {
        packs.push(Item { ask: json!({"cmd": "rt_set", "op": "get", "kind": "recruit", "id": r["id"]}), files: &r["files"], entry: pack_entry("@default", &r["id"], &r["name"], &r["config"], &r["files"]) });
    }
    for h in now["hosts"].as_array().into_iter().flatten() {
        let Some(device) = h["device"].as_str() else { continue };
        packs.push(Item { ask: json!({"cmd": "host_wear", "op": "get", "device": device, "outfit": h["outfit"]}), files: &h["files"], entry: pack_entry(device, &h["outfit"], &h["name"], &h["manifest"], &h["files"]) });
    }
    (theme, packs)
}

fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn write_whole(p: &Path, b: &[u8]) -> Result<(), String> {
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, b).and_then(|()| std::fs::rename(&tmp, p)).map_err(|e| format!("写不了 {}：{e}", p.display()))
}

/// The files of `entries` that `dir` does not have whole.
fn lacking(dir: &Path, entries: &Value) -> Vec<String> {
    let all = entries.as_object().into_iter().flatten();
    all.filter_map(|(_, f)| Some((f["sha256"].as_str().filter(|s| is_sha(s))?, f["size"].as_u64()?)))
        .filter(|(sha, size)| std::fs::metadata(dir.join(format!("{sha}.webp"))).map_or(true, |m| m.len() != *size))
        .map(|(sha, _)| sha.to_string())
        .collect()
}

/// Fetches what `dir` lacks of an item: false, it could not be had whole.
async fn fetch<F: AsyncFn(Value) -> Value>(ask: &F, dir: &Path, item: &Item<'_>) -> Result<bool, String> {
    let Some(all) = item.files.as_object().filter(|m| !m.is_empty()) else { return Ok(false) };
    if !all.values().all(|f| f["sha256"].as_str().is_some_and(is_sha) && f["size"].is_u64()) {
        return Ok(false);
    }
    let need = lacking(dir, item.files);
    if need.is_empty() {
        return Ok(true);
    }
    let have: Vec<&Value> = all.values().map(|f| &f["sha256"]).filter(|s| !need.iter().any(|n| *s == n)).collect();
    let mut cmd = item.ask.clone();
    cmd["have"] = json!(have);
    let r = ask(cmd).await;
    if r["ok"] != true {
        return Ok(false);
    }
    for f in r["files"].as_object().into_iter().flatten().map(|(_, f)| f) {
        let (Some(sha), Some(data)) = (f["sha256"].as_str().filter(|s| need.iter().any(|n| n == s)), f["data"].as_str()) else { continue };
        if let Ok(b) = data_encoding::BASE64.decode(data.as_bytes()) {
            write_whole(&dir.join(format!("{sha}.webp")), &b)?;
        }
    }
    Ok(lacking(dir, item.files).is_empty())
}

/// An index without what says only when it was made.
fn same(v: &Value) -> Value {
    let mut v = v.clone();
    for k in ["made_at", "by", "center"] {
        v[k] = Value::Null;
    }
    v
}

/// Fetches what every device shows into `to`: `files/<sha256>.webp`, then `index.json` naming them. What cannot be had
/// whole stays as the index there had it (`missing` names it). The center service out of reach, an index there is left alone.
pub async fn pull<F: AsyncFn(Value) -> Value>(ask: F, to: &Path, made_at: &str) -> Result<Value, Value> {
    let now = ask(json!({"cmd": "rt_set", "op": "now"})).await;
    if now["ok"] != true {
        return Err(now);
    }
    let at = to.join("index.json");
    let old: Value = std::fs::read(&at).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let (theme, packs) = wanted(&now);
    if now["center"] != true && (old.is_object() || theme.is_none() && packs.is_empty()) {
        return Err(json!({"ok": false, "error": "center_down"}));
    }
    let bad = |e: String| json!({"ok": false, "error": "write", "message": e});
    let dir = to.join("files");
    std::fs::create_dir_all(&dir).map_err(|e| bad(format!("写不了 {}：{e}", dir.display())))?;
    let mut missing: Vec<Value> = Vec::new();
    let mut new = json!({"v": 1, "made_at": made_at, "by": "rapp", "center": now["center"], "theme": null, "packs": [], "faces": {}});
    if let Some(t) = theme {
        new["theme"] = if fetch(&ask, &dir, &t).await.map_err(bad)? {
            t.entry
        } else {
            missing.push(json!("theme"));
            old["theme"].clone()
        };
    }
    let mut list = Vec::new();
    for p in packs {
        if fetch(&ask, &dir, &p).await.map_err(bad)? {
            list.push(p.entry);
            continue;
        }
        let device = p.entry["device"].clone();
        list.extend(old["packs"].as_array().into_iter().flatten().find(|o| o["device"] == device).cloned());
        missing.push(device);
    }
    new["packs"] = json!(list);
    let changed = same(&new) != same(&old);
    if changed {
        write_whole(&at, new.to_string().as_bytes()).map_err(bad)?;
        prune(&dir, &new);
    }
    Ok(json!({"ok": true, "changed": changed, "center": now["center"], "missing": missing}))
}

/// Takes away the pictures the index does not name.
fn prune(dir: &Path, index: &Value) {
    let packs = index["packs"].as_array().into_iter().flatten();
    let named: BTreeSet<&str> = std::iter::once(&index["theme"]).chain(packs).filter_map(|i| i["files"].as_object()).flat_map(|m| m.values()).filter_map(|f| f["sha256"].as_str()).collect();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name();
        if n.to_str().and_then(|n| n.strip_suffix(".webp")).is_some_and(|s| is_sha(s) && !named.contains(s)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub async fn run(cmd: Cmd, json: bool) -> ! {
    let body = match &cmd {
        Cmd::Pull { to } => {
            let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            match pull(call, to, &at).await {
                Ok(r) => {
                    let mut lines = vec![if r["changed"] == true { format!("取好了，放在 {}", to.display()) } else { "没有变化".into() }];
                    if r["missing"].as_array().is_some_and(|m| !m.is_empty()) {
                        lines.push("有几样没取全，先留着上一次的".into());
                    }
                    put(json, &r, &lines)
                }
                Err(r) if r["error"] == "write" => refused(json, "write", r["message"].as_str().unwrap_or(""), &json!({})),
                Err(r) => stop(json, &r),
            }
        }
        Cmd::Ls(k) => json!({"op": "ls", "kind": word(*k)}),
        Cmd::Get { kind, id, .. } => json!({"op": "get", "kind": word(*kind), "id": id}),
        Cmd::Put { kind, dir, name, base, kept, now } => match gather(*kind, dir, base.is_some()) {
            Ok((config, files)) => json!({"op": if *kept { "save" } else { "submit" }, "kind": word(*kind), "name": name, "base": base, "config": config, "files": pack::to_json(&files), "use": now}),
            Err(e) => refused(json, "check", &format!("没存 · {e}"), &json!({})),
        },
        Cmd::Keep(k, id) => json!({"op": "keep", "kind": word(*k), "id": id}),
        Cmd::Use(k, id) => json!({"op": "use", "kind": word(*k), "id": id, "default": id.is_none()}),
        Cmd::Rm(k, id) => json!({"op": "rm", "kind": word(*k), "id": id}),
    };
    let r = match request(body, &ipc::local_dir()) {
        Ok(c) => call(c).await,
        Err(e) => refused(json, "owner only", if e == ipc::OWNER_ONLY_LINE { OWNER_LINE } else { &e }, &json!({})),
    };
    if r["ok"] != true {
        stop(json, &r);
    }
    let id = r["id"].as_str().unwrap_or("");
    let lines = match cmd {
        Cmd::Ls(k) => list_lines(k, &r),
        Cmd::Get { kind, to, .. } => {
            if r["id"].is_null() {
                put(json, &r, &list_lines(kind, &json!({"center": r["center"]})));
            }
            let dir = to.unwrap_or_else(|| PathBuf::from(id));
            let names = match pack::write(&dir, config_name(kind), &r["config"], &r["files"]) {
                Ok(n) => n,
                Err(e) => refused(json, "write", &e, &json!({})),
            };
            let mut lines = vec![format!("{} 张图写到 {}", names.len(), dir.display())];
            if r["center"] == false {
                lines.push("（读不到中心服务：这是本机的副本）".into());
            }
            put(json, &json!({"ok": true, "kind": r["kind"], "id": r["id"], "name": r["name"], "status": r["status"], "dir": dir, "files": names, "center": r["center"]}), &lines)
        }
        Cmd::Put { name, kept: false, .. } => vec![format!("交上去了：{name}（{id}），等东家挑")],
        Cmd::Put { name, now: true, .. } => vec![format!("存好了，也换上了：{name}（{id}）")],
        Cmd::Put { name, .. } => vec![format!("存好了：{name}（{id}）")],
        Cmd::Keep(..) => vec!["留下了".into()],
        Cmd::Use(_, None) => vec!["换回自带的了".into()],
        Cmd::Use(_, Some(w)) => vec![format!("换上了 {w}，每台设备都会跟着换")],
        Cmd::Rm(_, w) => vec![format!("删掉了 {w}")],
        Cmd::Pull { .. } => Vec::new(),
    };
    put(json, &r, &lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::webp::tests::png_of;
    use std::cell::RefCell;

    fn p(s: &str) -> Result<(Cmd, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn rt_parses() {
        use Kind::{Recruit, Theme};
        assert_eq!(p("theme ls --json").unwrap(), (Cmd::Ls(Theme), true));
        assert_eq!(p("recruit get --to d").unwrap().0, Cmd::Get { kind: Recruit, id: None, to: Some("d".into()) });
        assert_eq!(p("theme submit d --name 夜里 --base th-a").unwrap().0, Cmd::Put { kind: Theme, dir: "d".into(), name: "夜里".into(), base: Some("th-a".into()), kept: false, now: false });
        assert_eq!(p("theme save d --name 夜里 --use").unwrap().0, Cmd::Put { kind: Theme, dir: "d".into(), name: "夜里".into(), base: None, kept: true, now: true });
        assert_eq!((p("theme keep a").unwrap().0, p("recruit rm a").unwrap().0), (Cmd::Keep(Theme, "a".into()), Cmd::Rm(Recruit, "a".into())));
        assert_eq!((p("theme use a").unwrap().0, p("theme use --default").unwrap().0), (Cmd::Use(Theme, Some("a".into())), Cmd::Use(Theme, None)));
        assert_eq!(p("pull --to d --json").unwrap(), (Cmd::Pull { to: "d".into() }, true));
        for (bad, why) in [
            ("", USAGE),
            ("x", "不认识的命令：rt x"),
            ("theme", "rt theme 后面要写 ls、get、submit、save、keep、use 或 rm"),
            ("theme fly", "不认识的命令：rt theme fly"),
            ("theme submit --name a", "要写放图的目录：rapp rt theme submit <目录> --name <名字>"),
            ("theme submit d", "要起个名字：--name <名字>"),
            ("theme submit d --name a --use", "submit 用不上 --use"),
            ("recruit use", "要写哪一个（rapp rt recruit ls 看）"),
            ("theme use a --default", "多写了：a"),
            ("theme ls --base a", "ls 用不上 --base"),
            ("pull", "要写放到哪：rapp rt pull --to <目录>"),
            ("pull --to", "--to 后面要写东西"),
            ("theme ls --x", "不认识的选项：--x"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    #[test]
    fn choosing_takes_the_owners_token() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(request(json!({"op": "submit"}), t.path()).unwrap(), json!({"op": "submit", "cmd": "rt_set"}));
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        for op in ["save", "keep", "use", "rm"] {
            assert!(request(json!({"op": op}), t.path()).is_err(), "{op}");
        }
        std::fs::write(t.path().join("owner.token"), "fake-owner\n").unwrap();
        assert_eq!(request(json!({"op": "use"}), t.path()).unwrap(), json!({"op": "use", "cmd": "rt_set_own", "owner": "fake-owner"}));
    }

    #[test]
    fn a_folder_gives_its_parts_by_name() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let pic = |n: &str| std::fs::write(d.join(n), png_of(8, 4, [1, 2, 3, 200])).unwrap();
        assert!(gather(Kind::Theme, d, false).unwrap_err().contains("theme.json"));
        assert!(gather(Kind::Theme, d, true).unwrap_err().ends_with("里没有要存的东西"));
        pic("table-bg.png");
        pic("table-docs-1.png");
        std::fs::write(d.join("说明.txt"), "x").unwrap();
        let (c, f) = gather(Kind::Theme, d, true).unwrap();
        assert_eq!((c, f.keys().map(String::as_str).collect::<Vec<_>>()), (Value::Null, vec!["docs-1.webp", "table-bg.webp"]));
        assert!(f.values().all(|b| &b[8..12] == b"WEBP"));
        std::fs::write(d.join("theme.json"), r#"{"v":1}"#).unwrap();
        assert_eq!(gather(Kind::Theme, d, false).unwrap().0, json!({"v": 1}));
        pic("docs-1.png");
        assert_eq!(gather(Kind::Theme, d, false).unwrap_err(), "docs-1 有两张图，只留一张");
        pic("table-top.png");
        std::fs::remove_file(d.join("docs-1.png")).unwrap();
        assert!(gather(Kind::Theme, d, false).unwrap_err().starts_with("table-top.png 不在主题的部件清单里"));
        let r = d.join("r");
        std::fs::create_dir_all(r.join("tint")).unwrap();
        std::fs::write(r.join("work.png"), png_of(48, 64, [1, 2, 3, 0])).unwrap();
        std::fs::write(r.join("tint/work.png"), png_of(48, 64, [1, 2, 3, 255])).unwrap();
        let (c, f) = gather(Kind::Recruit, &r, true).unwrap();
        assert_eq!((c, f.keys().map(String::as_str).collect::<Vec<_>>()), (Value::Null, vec!["tint/work.webp", "work.webp"]));
        assert!(gather(Kind::Recruit, &r, false).is_err());
    }

    #[test]
    fn a_list_and_the_refusals_in_lines() {
        let r = json!({"center": false, "set": {"use": "th-b", "items": {"th-a": {"name": "夜里", "status": "candidate", "at": "1"}, "th-b": {"name": "白天", "status": "kept", "at": "2"}}}});
        assert_eq!(list_lines(Kind::Theme, &r), ["白天\t2\t在用\tth-b", "夜里\t1\t候选\tth-a", "（读不到中心服务：这是本机的副本）"]);
        assert_eq!(list_lines(Kind::Recruit, &json!({"center": true, "set": null})), ["现在用的是自带的新人"]);
        assert_eq!(line_of(&json!({"error": "check", "problems": ["缺 a", "缺 b"]})), "没存 · 有 2 处不合规范：\n缺 a\n缺 b");
        assert_eq!(line_of(&json!({"error": "unknown cmd"})), OLD_SERVICE);
    }

    fn sha(n: u8) -> String {
        format!("{n:02x}").repeat(32)
    }

    fn entry(n: u8) -> Value {
        json!({"mime": "image/webp", "sha256": sha(n), "size": 3, "parts": 1})
    }

    /// A service with a theme (pictures 1, 2) and one Host's outfit (3, 4), or what a test makes of them.
    fn now() -> Value {
        json!({"ok": true, "center": true, "recruit": null, "theme": {"id": "th-a", "name": "白天", "config": {"v": 1}, "files": {"table-bg.webp": entry(1), "table-fg.webp": entry(2)}},
            "hosts": [{"device": "591813612", "name": "托尼 A", "outfit": "of-a", "files": {"idle.webp": entry(3), "tint/idle.webp": entry(4)},
                "manifest": {"name": "托尼", "color": "#112233", "framing": {"x": 0.5, "y": 0.2, "scale": 1.0}, "outfit": {"level": 3, "kind": "dev"}}}]})
    }

    struct Service {
        now: RefCell<Value>,
        /// Pictures that cannot be had.
        broken: RefCell<Vec<u8>>,
        gets: RefCell<Vec<Value>>,
    }

    impl Service {
        fn new() -> Service {
            Service { now: RefCell::new(now()), broken: RefCell::default(), gets: RefCell::default() }
        }

        fn answer(&self, cmd: Value) -> Value {
            if cmd["op"] == "now" {
                return self.now.borrow().clone();
            }
            let now = self.now.borrow();
            let files = if cmd["cmd"] == "rt_set" { &now["theme"]["files"] } else { &now["hosts"][0]["files"] };
            self.gets.borrow_mut().push(cmd.clone());
            let mut out = Map::new();
            for (n, f) in files.as_object().unwrap() {
                let mut f = f.clone();
                if self.broken.borrow().iter().any(|b| f["sha256"] == sha(*b)) {
                    return json!({"ok": false, "error": "broken"});
                }
                if !cmd["have"].as_array().unwrap().contains(&f["sha256"]) {
                    f["data"] = json!(data_encoding::BASE64.encode(b"abc"));
                }
                out.insert(n.clone(), f);
            }
            json!({"ok": true, "files": out})
        }

        async fn pull(&self, to: &Path, at: &str) -> Result<Value, Value> {
            pull(async |c| self.answer(c), to, at).await
        }
    }

    fn index(to: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(to.join("index.json")).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn pull_twice_fetches_once() {
        let t = tempfile::tempdir().unwrap();
        let (s, to) = (Service::new(), t.path().join("center"));
        assert_eq!(s.pull(&to, "a").await.unwrap(), json!({"ok": true, "changed": true, "center": true, "missing": []}));
        let i = index(&to);
        assert_eq!((i["theme"]["id"].clone(), i["theme"]["config"].clone(), i["theme"]["files"]["table-bg.webp"].clone()), (json!("th-a"), json!({"v": 1}), json!({"sha256": sha(1), "bytes": 3})));
        let e = &i["packs"][0];
        assert_eq!((e["device"].clone(), e["name"].clone(), e["framing"].clone(), e["states"].clone(), e["tint"].clone()), (json!("591813612"), json!("托尼"), json!([0.5, 0.2, 1.0]), json!({"idle": "idle.webp"}), json!({"idle": "tint/idle.webp"})));
        assert_eq!((e["outfit_id"].clone(), e["outfit"]["kind"].clone(), e["ok"].clone(), e["version"].is_u64()), (json!("of-a"), json!("dev"), json!(true), true));
        assert_eq!(std::fs::read(to.join(format!("files/{}.webp", sha(3)))).unwrap(), b"abc");
        assert_eq!(s.gets.borrow().len(), 2);
        assert_eq!(s.pull(&to, "b").await.unwrap()["changed"], false);
        assert_eq!((s.gets.borrow().len(), index(&to)["made_at"].clone()), (2, json!("a")), "nothing fetched, nothing written");
        // One picture changed: only that one comes; the one it replaces goes.
        s.now.borrow_mut()["theme"]["files"]["table-bg.webp"] = entry(5);
        assert_eq!(s.pull(&to, "c").await.unwrap()["changed"], true);
        assert_eq!(s.gets.borrow()[2]["have"], json!([sha(2)]));
        assert!(to.join(format!("files/{}.webp", sha(5))).is_file() && !to.join(format!("files/{}.webp", sha(1))).exists());
    }

    #[tokio::test]
    async fn what_is_not_whole_stays_as_it_was() {
        let t = tempfile::tempdir().unwrap();
        let (s, to) = (Service::new(), t.path().join("center"));
        s.pull(&to, "a").await.unwrap();
        let before = index(&to);
        s.now.borrow_mut()["hosts"][0]["files"]["idle.webp"] = entry(6);
        s.now.borrow_mut()["theme"]["files"] = Value::Null;
        s.broken.borrow_mut().push(6);
        assert_eq!(s.pull(&to, "b").await.unwrap(), json!({"ok": true, "changed": false, "center": true, "missing": ["theme", "591813612"]}));
        assert_eq!(index(&to), before);
        for n in 1..=4 {
            assert!(to.join(format!("files/{}.webp", sha(n))).is_file(), "{n}");
        }
        // Out of reach: the one there is left alone.
        s.now.borrow_mut()["center"] = json!(false);
        s.now.borrow_mut()["hosts"] = json!([]);
        assert_eq!(s.pull(&to, "c").await.unwrap_err()["error"], "center_down");
        assert_eq!(index(&to), before);
        // The owner back to what ships with the app.
        *s.now.borrow_mut() = json!({"ok": true, "center": true, "theme": null, "recruit": null, "hosts": []});
        assert_eq!(s.pull(&to, "d").await.unwrap()["changed"], true);
        assert_eq!((index(&to)["theme"].clone(), index(&to)["packs"].clone()), (Value::Null, json!([])));
        *s.now.borrow_mut() = json!({"ok": false, "error": "unknown cmd"});
        assert_eq!(s.pull(&to, "e").await.unwrap_err()["error"], "unknown cmd");
    }
}
