//! The round table's themes and recruits in the center service (round-table data spec 2026-12-31 §2), the rules alone. The
//! list, `rt-theme` or `rt-recruit`: `{"v": 1, "use": id | null, "items": {id: {"name", "status": "candidate" | "kept",
//! "by": device, "at", "bytes"}}, "log": [{"at", "what", "id"}]}`; each item on its own in `rt-theme-<id>` or
//! `rt-recruit-<id>`, `{"v": 1, "id", "config", "files"}` (a recruit's config is its `character.json`).
//!
//! Anybody puts a candidate in; keeping one, choosing which is used and taking one out are the owner's. `use` null is what
//! ships with the app. [`PARTS`] is the one list of what a theme is made of: `docs/roundtable/theme-spec.md` tells it to
//! people and their AIs, [`check`] holds a theme to it.

use crate::face::new_id;
use crate::pic::Size;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const ITEMS_MAX: usize = 40;
/// Candidates waiting for the owner, at most, so that they never fill the list.
pub const CANDIDATES_MAX: usize = 12;
pub const LOG_MAX: usize = 50;
/// A config as JSON, at most.
pub const CONFIG_MAX: usize = 64 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Theme,
    Recruit,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "theme" => Some(Kind::Theme),
            "recruit" => Some(Kind::Recruit),
            _ => None,
        }
    }

    /// The list's document.
    pub fn doc(self) -> &'static str {
        match self {
            Kind::Theme => "rt-theme",
            Kind::Recruit => "rt-recruit",
        }
    }

    pub fn item_doc(self, id: &str) -> String {
        format!("{}-{id}", self.doc())
    }

    fn prefix(self) -> &'static str {
        match self {
            Kind::Theme => "th-",
            Kind::Recruit => "rc-",
        }
    }

    pub fn new_id(self, seed: &[u8]) -> String {
        format!("{}{}", self.prefix(), &new_id(seed)[3..])
    }
}

/// One picture of a theme: `<name>.webp`, exactly `w` × `h`; `alpha`: it has to be see-through where nothing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub name: &'static str,
    pub frame: &'static str,
    pub w: u32,
    pub h: u32,
    pub alpha: bool,
    /// A theme without it is no theme.
    pub need: bool,
}

const fn part(name: &'static str, frame: &'static str, w: u32, h: u32, alpha: bool, need: bool) -> Part {
    Part { name, frame, w, h, alpha, need }
}

pub const PARTS: &[Part] = &[
    part("table-bg", "table", 3072, 1728, false, true),
    part("table-fg", "table", 3072, 1728, true, true),
    part("table-chair", "table", 3072, 1728, true, false),
    part("docs-1", "docs", 512, 320, true, false),
    part("docs-2", "docs", 512, 320, true, false),
    part("docs-3", "docs", 512, 320, true, false),
    part("tv-frame", "tv", 3072, 1728, true, false),
    part("talk-box", "talk", 1536, 512, true, false),
    part("fx-ring", "fx", 512, 512, true, false),
    // The onboarding page's background (round table v0.3.22): without it the page has its own.
    part("onboard-bg", "onboard", 3072, 1728, false, false),
];

/// A recruit's pictures, as every character's: four states of this size, see-through around the figure.
pub const STATES: [&str; 4] = ["idle", "work", "report", "wait"];
pub const FIGURE: (u32, u32) = (1536, 2048);

/// What is wrong with an item, a line each; empty: nothing. `files`: each picture's name (`table-bg.webp`) and size, none
/// when it does not open.
pub fn check(kind: Kind, config: &Value, files: &BTreeMap<String, Option<Size>>) -> Vec<String> {
    let mut bad = Vec::new();
    if !config.is_object() {
        bad.push("配置不是一个 JSON 对象".into());
        return bad;
    }
    if config.to_string().len() > CONFIG_MAX {
        bad.push("配置太大：最多 64 KB".into());
    }
    match kind {
        Kind::Theme => {
            theme_files(files, &mut bad);
            theme_config(config, &mut bad);
        }
        Kind::Recruit => {
            recruit_files(files, &mut bad);
            recruit_config(config, files, &mut bad);
        }
    }
    bad
}

fn picture(name: &str, size: Option<Size>, w: u32, h: u32, alpha: bool, bad: &mut Vec<String>) {
    match size {
        None => bad.push(format!("{name} 打不开")),
        Some(s) if (s.w, s.h) != (w, h) => bad.push(format!("{name} 是 {}×{}，要 {w}×{h}", s.w, s.h)),
        Some(s) if alpha && !s.alpha => bad.push(format!("{name} 没有透明通道，要透明底")),
        Some(_) => {}
    }
}

fn theme_files(files: &BTreeMap<String, Option<Size>>, bad: &mut Vec<String>) {
    for (name, size) in files {
        match PARTS.iter().find(|p| name.strip_suffix(".webp") == Some(p.name)) {
            Some(p) => picture(name, *size, p.w, p.h, p.alpha, bad),
            None => bad.push(format!("{name} 不在主题的部件清单里")),
        }
    }
    let has = |n: &str| files.contains_key(&format!("{n}.webp"));
    for p in PARTS.iter().filter(|p| p.need && !has(p.name)) {
        bad.push(format!("缺 {}.webp", p.name));
    }
    let docs = PARTS.iter().filter(|p| p.frame == "docs");
    let there = docs.clone().filter(|p| has(p.name)).count();
    if there != 0 && there != docs.count() {
        bad.push("docs-1、docs-2、docs-3 要么三张都有，要么都没有".into());
    }
}

fn recruit_files(files: &BTreeMap<String, Option<Size>>, bad: &mut Vec<String>) {
    let (w, h) = FIGURE;
    for (name, size) in files {
        let mask = name.strip_prefix("tint/");
        let state = mask.unwrap_or(name).strip_suffix(".webp").filter(|s| STATES.contains(s));
        match state {
            Some(_) => picture(name, *size, w, h, mask.is_none(), bad),
            None => bad.push(format!("{name} 不是四种状态的图，也不是它们的蒙版")),
        }
    }
    for s in STATES.iter().filter(|s| !files.contains_key(&format!("{s}.webp"))) {
        bad.push(format!("缺 {s}.webp"));
    }
    let masks = files.keys().filter(|n| n.starts_with("tint/")).count();
    if masks != 0 && masks != STATES.len() {
        bad.push("蒙版要四张都有，或者都没有".into());
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite())
}

fn within(v: &Value, lo: f64, hi: f64) -> bool {
    num(v).is_some_and(|n| (lo..=hi).contains(&n))
}

/// Exactly `n` numbers, each 0 to 1.
fn fractions(v: &Value, n: usize) -> Option<Vec<f64>> {
    let a = v.as_array().filter(|a| a.len() == n)?;
    a.iter().map(|x| num(x).filter(|x| (0.0..=1.0).contains(x))).collect()
}

/// A line across the picture: two points or more, each inside it, from left to right.
fn line(v: &Value) -> bool {
    let Some(points) = v.as_array().filter(|a| a.len() >= 2) else { return false };
    let points: Option<Vec<Vec<f64>>> = points.iter().map(|p| fractions(p, 2)).collect();
    points.is_some_and(|p| p.windows(2).all(|w| w[0][0] < w[1][0]))
}

/// `#RRGGBB`, or `#RRGGBBAA`.
fn color(v: &Value) -> bool {
    v.as_str().and_then(|s| s.strip_prefix('#')).is_some_and(|h| matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Left, top, right, bottom, inside the picture and the right way round.
fn edges(v: &Value) -> bool {
    fractions(v, 4).is_some_and(|e| e[0] < e[2] && e[1] < e[3])
}

/// What `light` is made of (`rapp-roundtable/web/src/look.ts`).
const LIGHT: [&str; 13] =
    ["white", "shadow_lift", "lift_tint", "gamma", "contrast", "saturation", "sun_gain", "sun_mix", "sun_wash", "back_tint", "back_mix", "rim_strength", "rim_color"];

fn light_value(v: &Value) -> bool {
    num(v).is_some() || v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|x| num(x).is_some()))
}

/// The numbers of `theme.json`, as the window's page reads them (`rapp-roundtable/web/src/theme.ts`): every place a fraction
/// of the background.
fn theme_config(c: &Value, bad: &mut Vec<String>) {
    let mut want = |ok: bool, what: &str| {
        if !ok {
            bad.push(format!("theme.json 的 {what}"));
        }
    };
    let bg = &PARTS[0];
    want(c["size"] == json!([bg.w, bg.h]), &format!("size 要是 [{}, {}]，和底图一样大", bg.w, bg.h));
    want(line(&c["rim"]), "rim（桌沿）要两个点以上，从左到右，每个数 0 到 1");
    want(c["wood"].is_null() || line(&c["wood"]), "wood（桌面边）要两个点以上，从左到右，每个数 0 到 1");
    want(fractions(&c["span"], 2).is_some_and(|s| s[0] < s[1]), "span（座位区）要 [左, 右]，0 到 1，左比右小");
    want(fractions(&c["head"], 2).is_some(), "head 要两个 0 到 1 的数");
    for row in ["one", "two"] {
        let r = &c[row];
        let ok = within(&r["height"], 0.01, 1.0) && within(&r["top"], 0.0, 1.0) && within(&r["spacing"], 0.01, 1.0);
        want(ok, &format!("{row} 要有 height、top、spacing，都在 0 到 1 之间"));
    }
    let two = &c["two"];
    want(within(&two["back"], 0.1, 1.0), "two.back 要写，在 0.1 到 1 之间");
    let haze = two["haze"].as_array();
    want(haze.is_some_and(|h| h.len() == 4 && h[..3].iter().all(|x| within(x, 0.0, 255.0)) && within(&h[3], 0.0, 1.0)), "two.haze 要 [红, 绿, 蓝, 浓淡]，前三个 0 到 255，最后一个 0 到 1");
    let light = &c["light"];
    want(light.is_null() || light.is_object(), "light 要是一个对象");
    if light.is_object() && light["on"] != false {
        // One missing, and the window lights nobody.
        for k in LIGHT {
            want(light_value(&light[k]), &format!("light.{k} 要是一个数，或三个数；light 要写就写全"));
        }
    }
    want(c["sit"].is_null() || within(&c["sit"], 0.3, 1.0), "sit 要在 0.3 到 1 之间");
    want(c["near"].is_null() || within(&c["near"], 1.0, 1.3), "near 要在 1 到 1.3 之间");
    let screen = |v: &Value| fractions(v, 4).is_some_and(|s| s[2] > 0.01 && s[3] > 0.01 && s[0] + s[2] <= 1.0 && s[1] + s[3] <= 1.0);
    want(c["screen"].is_null() || screen(&c["screen"]), "screen（电视）要 [左, 上, 宽, 高]，0 到 1，不出底图");
    let s = &c["screens"];
    let screens = within(&s["top"], 0.0, 0.5) && within(&s["height"], 0.02, 0.5) && within(&s["aspect"], 0.3, 2.0) && within(&s["gap"], 0.0, 1.0);
    want(s.is_null() || screens, "screens 要有 top（0 到 0.5）、height（0.02 到 0.5）、aspect（0.3 到 2）、gap（0 到 1）");
    // The frames' own entries: each may be left out, and is then as the app has it.
    for f in ["docs", "talk", "fx"] {
        want(c[f].is_null() || c[f].is_object(), &format!("{f} 要是一个对象"));
    }
    let docs = &c["docs"];
    want(docs["paper"].is_null() || docs["paper"].as_array().is_some_and(|p| p.len() == 3 && p.iter().all(edges)), "docs.paper 要三项，每项 [左, 上, 右, 下]，0 到 1");
    want(docs["width"].is_null() || within(&docs["width"], 0.05, 1.0), "docs.width 要在 0.05 到 1 之间");
    let talk = &c["talk"];
    for k in ["fill", "line", "ink"] {
        want(talk[k].is_null() || color(&talk[k]), &format!("talk.{k} 要是 #RRGGBB 或 #RRGGBBAA"));
    }
    want(talk["inset"].is_null() || edges(&talk["inset"]), "talk.inset 要 [左, 上, 右, 下]，0 到 1");
    for k in ["ring", "link"] {
        want(c["fx"][k].is_null() || within(&c["fx"][k], 0.0, 1.0), &format!("fx.{k} 要在 0 到 1 之间"));
    }
}

/// What is wrong with a `character.json` whoever's it is, but for its pictures: what the window would not take
/// (`rapp-roundtable/crates/pack/src/manifest.rs`).
pub fn character(c: &Value) -> Vec<String> {
    let mut bad = Vec::new();
    if c["kind"] != "stills" {
        bad.push("character.json 的 kind 要是 stills".into());
    }
    if !c["name"].as_str().is_some_and(|n| !n.trim().is_empty()) {
        bad.push("character.json 要写 name".into());
    }
    if !(color(&c["color"]) && c["color"].as_str().is_some_and(|s| s.len() == 7)) {
        bad.push("character.json 的 color 要是 #RRGGBB".into());
    }
    let f = &c["framing"];
    if !(within(&f["x"], 0.0, 1.0) && within(&f["y"], 0.0, 1.0) && within(&f["scale"], 0.1, 4.0)) {
        bad.push("character.json 的 framing 要有 x、y（0 到 1）和 scale（0.1 到 4）".into());
    }
    if !c["source"]["rights"].as_str().is_some_and(|r| !r.is_empty()) {
        bad.push("character.json 要写 source.rights：图从哪来，谁有权用".into());
    }
    let light = &c["light"];
    if !(light.is_null() || light.as_object().is_some_and(|o| o.values().all(light_value))) {
        bad.push("character.json 的 light 里每项要是一个数，或三个数".into());
    }
    bad
}

fn recruit_config(c: &Value, files: &BTreeMap<String, Option<Size>>, bad: &mut Vec<String>) {
    bad.extend(character(c));
    for s in STATES {
        let name = format!("{s}.webp");
        if files.contains_key(&name) && c["states"][s] != name.as_str() {
            bad.push(format!("character.json 的 states.{s} 要是 {name}"));
        }
    }
}

/// Why a change of the list was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    Unknown,
    Candidate,
    InUse,
    TooMany,
    /// A name several have.
    Several,
}

impl No {
    pub fn key(self) -> &'static str {
        match self {
            No::Unknown => "unknown",
            No::Candidate => "candidate",
            No::InUse => "in_use",
            No::TooMany => "too_many",
            No::Several => "several",
        }
    }
}

fn whole(doc: &Value) -> Value {
    let mut d = if doc.is_object() { doc.clone() } else { json!({}) };
    d["v"] = json!(1);
    if !d["use"].is_string() {
        d["use"] = Value::Null;
    }
    if !d["items"].is_object() {
        d["items"] = json!({});
    }
    if !d["log"].is_array() {
        d["log"] = json!([]);
    }
    d
}

fn logged(mut d: Value, at: &str, what: &str, id: Option<&str>) -> Value {
    if let Some(log) = d["log"].as_array_mut() {
        log.push(json!({"at": at, "what": what, "id": id}));
        let over = log.len().saturating_sub(LOG_MAX);
        log.drain(..over);
    }
    d
}

fn items(doc: &Value) -> Option<&Map<String, Value>> {
    doc["items"].as_object()
}

/// The item used, when there is one: not one the list no longer has.
pub fn used(doc: &Value) -> Option<&str> {
    doc["use"].as_str().filter(|id| doc["items"][*id].is_object())
}

/// The id of `which`, an id or a name. Of several of one name the one with `status`, when it is the only one; else the
/// asker has to give the id, as a Host may submit a candidate under any name.
pub fn find(doc: &Value, which: &str, status: Option<&str>) -> Result<String, No> {
    let all = items(doc).ok_or(No::Unknown)?;
    if all.contains_key(which) {
        return Ok(which.into());
    }
    let named: Vec<_> = all.iter().filter(|(_, i)| i["name"] == which).collect();
    let such: Vec<_> = named.iter().filter(|(_, i)| status.is_some_and(|s| i["status"] == s)).collect();
    match (named.as_slice(), such.as_slice()) {
        ([], _) => Err(No::Unknown),
        ([(id, _)], _) | (_, [(id, _)]) => Ok((*id).clone()),
        _ => Err(No::Several),
    }
}

/// Puts an item in: a candidate, or (the owner's `save`) kept at once.
pub fn submit(doc: &Value, id: &str, name: &str, by: &str, at: &str, bytes: usize, kept: bool) -> Result<Value, No> {
    let mut d = whole(doc);
    let all = items(&d).map_or(0, Map::len);
    let waiting = items(&d).into_iter().flatten().filter(|(_, i)| i["status"] != "kept").count();
    if all >= ITEMS_MAX || !kept && waiting >= CANDIDATES_MAX {
        return Err(No::TooMany);
    }
    d["items"][id] = json!({"name": name, "status": if kept { "kept" } else { "candidate" }, "by": by, "at": at, "bytes": bytes});
    Ok(logged(d, at, if kept { "save" } else { "submit" }, Some(id)))
}

/// The owner takes a candidate.
pub fn keep(doc: &Value, id: &str, at: &str) -> Result<Value, No> {
    let mut d = whole(doc);
    if !d["items"][id].is_object() {
        return Err(No::Unknown);
    }
    if d["items"][id]["status"] == "kept" {
        return Ok(d);
    }
    d["items"][id]["status"] = json!("kept");
    Ok(logged(d, at, "keep", Some(id)))
}

/// The owner chooses which one every device shows; none: what ships with the app.
pub fn use_(doc: &Value, id: Option<&str>, at: &str) -> Result<Value, No> {
    let mut d = whole(doc);
    if let Some(id) = id {
        match &d["items"][id] {
            i if !i.is_object() => return Err(No::Unknown),
            i if i["status"] != "kept" => return Err(No::Candidate),
            _ => {}
        }
    }
    if d["use"].as_str() == id {
        return Ok(d);
    }
    d["use"] = json!(id);
    Ok(logged(d, at, "use", id))
}

pub fn rm(doc: &Value, id: &str, at: &str) -> Result<Value, No> {
    let mut d = whole(doc);
    if !d["items"][id].is_object() {
        return Err(No::Unknown);
    }
    if d["use"] == id {
        return Err(No::InUse);
    }
    if let Some(m) = d["items"].as_object_mut() {
        m.remove(id);
    }
    Ok(logged(d, at, "rm", Some(id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "2026-12-31T00:00:00Z";

    fn all_parts() -> BTreeMap<String, Option<Size>> {
        PARTS.iter().map(|p| (format!("{}.webp", p.name), Some(Size { w: p.w, h: p.h, alpha: p.alpha }))).collect()
    }

    /// The numbers the window's own theme has today.
    fn config() -> Value {
        json!({"v": 1, "size": [3072, 1728], "rim": [[0, 0.736], [0.5, 0.635], [1, 0.736]], "wood": [[0, 0.736], [1, 0.736]], "span": [0.12, 0.88], "head": [0.5, 0.18],
            "one": {"height": 0.579, "top": 0.194, "spacing": 0.16}, "two": {"height": 0.519, "top": 0.25, "spacing": 0.13, "back": 0.74, "haze": [168, 198, 228, 0.06]},
            "light": LIGHT.iter().map(|k| (k.to_string(), json!(1))).collect::<Map<_, _>>(), "sit": 0.8, "near": 1.06, "screen": [0.0599, 0.0301, 0.306, 0.2176]})
    }

    fn put(path: &[&str], v: Value) -> Value {
        let mut c = config();
        let mut at = &mut c;
        for k in path {
            at = &mut at[*k];
        }
        *at = v;
        c
    }

    #[test]
    fn a_whole_theme_and_the_least_one_pass() {
        assert_eq!(check(Kind::Theme, &config(), &all_parts()), Vec::<String>::new());
        let least = all_parts().into_iter().filter(|(n, _)| n == "table-bg.webp" || n == "table-fg.webp").collect();
        assert_eq!(check(Kind::Theme, &config(), &least), Vec::<String>::new());
        let more = put(&["docs"], json!({"paper": [[0.176, 0.475, 0.812, 0.963], [0.176, 0.412, 0.887, 0.963], [0.176, 0.328, 0.953, 0.963]], "width": 0.2625}));
        assert_eq!(check(Kind::Theme, &more, &least), Vec::<String>::new());
        let more = put(&["talk"], json!({"fill": "#100d0afb", "line": "#ffffff29", "ink": "#ffffff", "inset": [0.1, 0.1, 0.9, 0.9]}));
        assert_eq!(check(Kind::Theme, &more, &least), Vec::<String>::new());
        assert_eq!(check(Kind::Theme, &put(&["fx"], json!({"ring": 0.5, "link": 1})), &least), Vec::<String>::new());
    }

    /// The onboarding page's background (round table v0.3.22): as big as the room, not see-through, and a theme may leave
    /// it out (the page has its own).
    #[test]
    fn the_onboarding_background_may_be_given() {
        let least: BTreeMap<String, Option<Size>> = all_parts().into_iter().filter(|(n, _)| n == "table-bg.webp" || n == "table-fg.webp").collect();
        assert!(!least.contains_key("onboard-bg.webp"));
        assert_eq!(check(Kind::Theme, &config(), &least), Vec::<String>::new(), "a theme without it");
        let with = |s: Option<Size>| {
            let mut f = least.clone();
            f.insert("onboard-bg.webp".into(), s);
            check(Kind::Theme, &config(), &f)
        };
        assert_eq!(with(Some(Size { w: 3072, h: 1728, alpha: false })), Vec::<String>::new(), "the right one");
        assert_eq!(with(Some(Size { w: 3072, h: 1728, alpha: true })), Vec::<String>::new(), "see-through is no harm, as for table-bg");
        assert_eq!(with(Some(Size { w: 1920, h: 1080, alpha: false })), ["onboard-bg.webp 是 1920×1080，要 3072×1728"]);
        assert_eq!(with(None), ["onboard-bg.webp 打不开"]);
        let p = PARTS.iter().find(|p| p.name == "onboard-bg").unwrap();
        assert_eq!((p.frame, p.w, p.h, p.alpha, p.need), ("onboard", 3072, 1728, false, false));
    }

    #[test]
    fn pictures_not_as_the_list_has_them() {
        let one = |n: &str, s: Option<Size>| {
            let mut f = all_parts();
            f.insert(n.into(), s);
            check(Kind::Theme, &config(), &f)
        };
        assert_eq!(one("table-top.webp", None), ["table-top.webp 不在主题的部件清单里"]);
        assert_eq!(one("table-bg.webp", None), ["table-bg.webp 打不开"]);
        assert_eq!(one("table-bg.webp", Some(Size { w: 1536, h: 864, alpha: false })), ["table-bg.webp 是 1536×864，要 3072×1728"]);
        assert_eq!(one("table-fg.webp", Some(Size { w: 3072, h: 1728, alpha: false })), ["table-fg.webp 没有透明通道，要透明底"]);
        let mut f = all_parts();
        f.remove("table-fg.webp");
        f.remove("docs-2.webp");
        assert_eq!(check(Kind::Theme, &config(), &f), ["缺 table-fg.webp", "docs-1、docs-2、docs-3 要么三张都有，要么都没有"]);
    }

    #[test]
    fn numbers_out_of_the_picture_are_said() {
        for (path, v, what) in [
            (&["size"][..], json!([100, 100]), "size"),
            (&["rim"], json!([[0, 0.7], [1.2, 0.7]]), "rim"),
            (&["rim"], json!([[0.5, 0.7], [0.5, 0.7]]), "rim"),
            (&["rim"], json!([[0, 0.7]]), "rim"),
            (&["wood"], json!("x"), "wood"),
            (&["span"], json!([0.9, 0.1]), "span"),
            (&["head"], Value::Null, "head"),
            (&["one", "height"], json!(0), "one"),
            (&["two", "back"], json!(2), "two.back"),
            (&["two", "haze"], json!([1, 2, 3]), "two.haze"),
            (&["two", "back"], Value::Null, "two.back"),
            (&["two", "haze"], Value::Null, "two.haze"),
            (&["light"], json!(1), "light"),
            (&["light", "gamma"], Value::Null, "light.gamma"),
            (&["light", "white"], json!([1, 1]), "light.white"),
            (&["sit"], json!(0.1), "sit"),
            (&["near"], json!(2), "near"),
            (&["screen"], json!([0.8, 0, 0.3, 0.2]), "screen"),
            (&["screens"], json!({"top": 0.1}), "screens"),
            (&["docs"], json!([]), "docs"),
            (&["docs"], json!({"paper": [[0, 0, 1, 1]]}), "docs.paper"),
            (&["docs"], json!({"paper": [[0, 0, 1, 1], [0, 0, 1, 1], [0.5, 0, 0.5, 1]]}), "docs.paper"),
            (&["docs"], json!({"width": 3}), "docs.width"),
            (&["talk"], json!({"fill": "red"}), "talk.fill"),
            (&["talk"], json!({"inset": [0, 0, 1, 1.1]}), "talk.inset"),
            (&["fx"], json!({"ring": -1}), "fx.ring"),
        ] {
            let bad = check(Kind::Theme, &put(path, v.clone()), &all_parts());
            assert_eq!(bad.len(), 1, "{path:?} {v}: {bad:?}");
            assert!(bad[0].starts_with(&format!("theme.json 的 {what}")), "{bad:?}");
        }
        assert_eq!(check(Kind::Theme, &put(&["light"], json!({"on": false})), &all_parts()), Vec::<String>::new());
        assert_eq!(check(Kind::Theme, &json!([]), &all_parts()), ["配置不是一个 JSON 对象"]);
        assert_eq!(check(Kind::Theme, &put(&["name"], json!("x".repeat(CONFIG_MAX))), &all_parts()), ["配置太大：最多 64 KB"]);
    }

    #[test]
    fn a_recruit_is_the_example() {
        let fig = |alpha| Some(Size { w: 1536, h: 2048, alpha });
        let mut files: BTreeMap<String, Option<Size>> = STATES.iter().map(|s| (format!("{s}.webp"), fig(true))).collect();
        let states: Map<String, Value> = STATES.iter().map(|s| (s.to_string(), json!(format!("{s}.webp")))).collect();
        let c = json!({"v": 1, "kind": "stills", "name": "新人", "color": "#8a8f98", "states": states, "framing": {"x": 0.5, "y": 0.12, "scale": 1.0}, "source": {"rights": "我自己画的"}});
        assert_eq!(check(Kind::Recruit, &c, &files), Vec::<String>::new());
        let mut dim = c.clone();
        dim["light"] = json!({"gamma": "1"});
        dim["framing"]["scale"] = json!(5);
        assert_eq!(check(Kind::Recruit, &dim, &files).len(), 2);
        files.insert("tint/idle.webp".into(), fig(false));
        assert_eq!(check(Kind::Recruit, &c, &files), ["蒙版要四张都有，或者都没有"]);
        for s in STATES {
            files.insert(format!("tint/{s}.webp"), fig(false));
        }
        assert_eq!(check(Kind::Recruit, &c, &files), Vec::<String>::new());
        files.remove("wait.webp");
        files.insert("work.webp".into(), Some(Size { w: 768, h: 1024, alpha: true }));
        files.insert("tint/face.webp".into(), fig(true));
        assert_eq!(check(Kind::Recruit, &c, &files), ["tint/face.webp 不是四种状态的图，也不是它们的蒙版", "work.webp 是 768×1024，要 1536×2048", "缺 wait.webp", "蒙版要四张都有，或者都没有"]);
        let bad = check(Kind::Recruit, &json!({"kind": "live", "color": "red", "states": {}}), &BTreeMap::from([("idle.webp".to_string(), fig(true))]));
        assert_eq!(bad.len(), 3 + 1 + 1 + 3 + 1, "{bad:?}");
    }

    const THEME_SPEC: &str = include_str!("../../../docs/roundtable/theme-spec.md");
    const RECRUIT_SPEC: &str = include_str!("../../../docs/roundtable/recruit-spec.md");

    /// The one JSON example in a document.
    fn example(doc: &str) -> Value {
        let mut all = doc.split("```json\n").skip(1).map(|r| r.split("```").next().unwrap());
        let one = serde_json::from_str(all.next().expect("an example")).unwrap();
        assert!(all.next().is_none(), "one example, the whole one");
        one
    }

    #[test]
    fn the_spec_lists_every_part() {
        for p in PARTS {
            let row = THEME_SPEC.lines().find(|l| l.starts_with(&format!("| `{}` |", p.name))).unwrap_or_else(|| panic!("{} is not in the spec", p.name));
            assert!(row.contains(&format!("{}×{}", p.w, p.h)), "{row}");
            assert!(row.contains(if p.alpha { "透明底" } else { "不透明" }), "{row}");
            assert!(row.contains(if p.need { "必须有" } else { "可以没有" }), "{row}");
        }
        for key in [
            "size", "rim", "wood", "span", "head", "one", "two", "two.back", "two.haze", "light", "sit", "near", "screen", "screens", "docs.paper", "docs.width",
            "talk.fill", "talk.line", "talk.ink", "talk.inset", "fx.ring", "fx.link",
        ] {
            assert!(THEME_SPEC.lines().any(|l| l.starts_with(&format!("| `{key}` |"))), "{key} is not in the spec");
        }
    }

    #[test]
    fn the_specs_examples_pass() {
        let theme = example(THEME_SPEC);
        assert_eq!(check(Kind::Theme, &theme, &all_parts()), Vec::<String>::new());
        for f in ["docs", "talk", "fx"] {
            assert!(theme[f].is_object(), "the example has {f} too");
        }
        // The CLI writes the states' names itself: the pictures handed in may be PNG.
        let mut recruit = example(RECRUIT_SPEC);
        let (w, h) = FIGURE;
        assert!(RECRUIT_SPEC.contains(&format!("{w}×{h}")));
        let mut files = BTreeMap::new();
        for s in STATES {
            assert!(RECRUIT_SPEC.lines().any(|l| l.starts_with(&format!("| `{s}` |"))), "{s} is not in the spec");
            assert_eq!(recruit["states"][s], format!("{s}.png"));
            recruit["states"][s] = json!(format!("{s}.webp"));
            files.insert(format!("{s}.webp"), Some(Size { w, h, alpha: true }));
            files.insert(format!("tint/{s}.webp"), Some(Size { w, h, alpha: false }));
        }
        assert_eq!(check(Kind::Recruit, &recruit, &files), Vec::<String>::new());
    }

    #[test]
    fn a_candidate_is_kept_before_it_is_used() {
        let d = submit(&Value::Null, "th-a", "夜里", "591813612", T, 9, false).unwrap();
        assert_eq!(d["items"]["th-a"], json!({"name": "夜里", "status": "candidate", "by": "591813612", "at": T, "bytes": 9}));
        assert_eq!((used(&d), use_(&d, Some("th-a"), T)), (None, Err(No::Candidate)));
        let d = keep(&d, "th-a", T).unwrap();
        let d = use_(&d, Some("th-a"), T).unwrap();
        assert_eq!(used(&d), Some("th-a"));
        assert_eq!(rm(&d, "th-a", T), Err(No::InUse));
        assert_eq!((keep(&d, "th-x", T), use_(&d, Some("th-x"), T), rm(&d, "th-x", T)), (Err(No::Unknown), Err(No::Unknown), Err(No::Unknown)));
        let whats: Vec<&str> = d["log"].as_array().unwrap().iter().map(|l| l["what"].as_str().unwrap()).collect();
        assert_eq!(whats, ["submit", "keep", "use"]);
        assert_eq!(use_(&d, Some("th-a"), T).unwrap(), d, "no change, no line");
        let d = rm(&use_(&d, None, T).unwrap(), "th-a", T).unwrap();
        assert_eq!((d["use"].clone(), d["items"].clone()), (Value::Null, json!({})));
    }

    #[test]
    fn found_by_name_and_no_more_than_fit() {
        let d = submit(&Value::Null, "th-a", "夜里", "1", T, 1, true).unwrap();
        let d = submit(&d, "th-b", "夜里", "1", "2026-12-31T01:00:00Z", 1, true).unwrap();
        assert_eq!((find(&d, "夜里", Some("kept")), find(&d, "th-a", None), find(&d, "x", None)), (Err(No::Several), Ok("th-a".into()), Err(No::Unknown)));
        // A candidate of the same name, put in later, is not what the owner used, and taking out by that name asks.
        let d = submit(&Value::Null, "th-a", "夜里", "1", T, 1, true).unwrap();
        let d = submit(&d, "th-c", "夜里", "2", "2026-12-31T02:00:00Z", 1, false).unwrap();
        assert_eq!((find(&d, "夜里", Some("kept")), find(&d, "夜里", Some("candidate")), find(&d, "夜里", None)), (Ok("th-a".into()), Ok("th-c".into()), Err(No::Several)));
        let mut d = Value::Null;
        for n in 0..CANDIDATES_MAX {
            d = submit(&d, &format!("th-{n}"), "x", "1", T, 1, false).unwrap();
        }
        assert_eq!(submit(&d, "th-more", "x", "1", T, 1, false), Err(No::TooMany));
        for n in CANDIDATES_MAX..ITEMS_MAX {
            d = submit(&d, &format!("th-{n}"), "x", "1", T, 1, true).unwrap();
        }
        assert_eq!(submit(&d, "th-more", "x", "1", T, 1, true), Err(No::TooMany));
        assert_eq!(d["log"].as_array().unwrap().len(), ITEMS_MAX);
    }
}
