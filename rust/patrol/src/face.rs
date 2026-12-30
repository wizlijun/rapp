//! The Host's identity card (host-face spec 2026-12-30 §2, §3.3, §6): what of its looks never changes, what changes slowly
//! and only by the owner, its main colour and its style. Pure: the shape, the checks, the main colour shared out, the
//! memory points compared with the others', the painter's brief and each step from a draft to a sealed card. The service
//! keeps the cards in the center service (`host-face`) and a copy on disk; nothing here reads or writes either.
//!
//! A card is JSON (spec §2.2). Keys are English and the program reads only keys; values may be Chinese or English.

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// The steps of a card (spec §2.2): drafted, three candidates drawn, the owner picked one, the sheets drawn and checked by a
/// third Host, sealed by the owner. `retired`: this device has another Host now; the card is kept, not used.
pub const STATUSES: [&str; 6] = ["draft", "candidates", "picked", "sheets", "sealed", "retired"];
/// The style every card is drawn in until the owner says otherwise (spec §2.1: the squad's 3D style).
pub const STYLE: &str = "squad-3d-v1";
/// Two main colours at least this far apart in hue (the round table's `placeholder.ts` `AWAY`), or else [`LIGHT_AWAY`]
/// apart in lightness (spec §2.4, 12-30 revision).
pub const AWAY: f64 = 30.0;
/// Two main colours this far apart in lightness (HSL L, 0..1) are told apart even when their hues are near (峻哥 12-30, F0:
/// 老布's brown and 高桥's orange are one hue, one dark and one light).
pub const LIGHT_AWAY: f64 = 0.12;
/// The seven Hosts the owner settled in F0 (峻哥 12-30; 森·太一 12-31): device and the main colour settled for it. Three
/// pairs of them are too near by [`color_clash`] (小布×老庇, 小红B×高桥·健二, 高桥·健二×小三); the owner kept the colours
/// and told them apart by marks and hair. Between two of these, each with its own colour here, a colour too near is said
/// and not refused ([`SETTLED_NOTE`]); a new Host, or one of them gone off its colour, is refused as anyone. Fixed: a Host
/// who comes later is not added here.
pub const SETTLED: [(&str, &str); 7] = [
    ("183996212", "#2F6FB5"), // 小布
    ("250068177", "#2F5D3A"), // 森·太一
    ("297283213", "#7A5230"), // 老布
    ("343758121", "#C0392B"), // 小红B
    ("462920235", "#1F9AA0"), // 老庇
    ("537063009", "#D9772B"), // 高桥·健二
    ("785642303", "#D9A520"), // 小三
];
/// Before a colour too near between two of [`SETTLED`]: said, the draft taken.
pub const SETTLED_NOTE: &str = "东家定过，照收：";
/// Below this saturation a colour is grey: no colour to keep away from (`placeholder.ts`), and none to give.
pub const GREY: f64 = 0.15;
/// How many candidates at most (spec §3.2).
pub const OPTIONS_MAX: usize = 3;
/// How many emblems a card has (spec §2.1: one or two, on every outfit).
pub const EMBLEMS: std::ops::RangeInclusive<usize> = 1..=2;
/// A voice sample at most (round-table data spec 2026-12-31 §3.1).
pub const VOICE_MAX: usize = 1 << 20;

/// Why a step was refused: a word for the asker (`Usage`), the clashes with the others (`Clash`), or a code.
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    Usage(String),
    Clash(Vec<String>),
    Code(&'static str),
}

const ID_ABC: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// A card's own number, `hf-` and 8 of `[a-z2-7]`, from `seed` (the service gives the device, the time and some noise).
/// Lower case: a document name of the center service is `[a-z][a-z0-9-]`.
pub fn new_id(seed: &[u8]) -> String {
    let d = Sha256::digest(seed);
    let bits = d[..5].iter().fold(0u64, |a, b| (a << 8) | u64::from(*b));
    let s: String = (0..8).map(|i| ID_ABC[((bits >> (35 - 5 * i)) & 31) as usize] as char).collect();
    format!("hf-{s}")
}

/// Whether `s` is a card's number as [`new_id`] makes them.
pub fn is_id(s: &str) -> bool {
    s.len() == 11 && s.starts_with("hf-") && s[3..].bytes().all(|b| ID_ABC.contains(&b))
}

/// `#RRGGBB` as hue (degrees), saturation and lightness (HSL, 0..1); none for anything else.
pub fn hue_sat(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| f64::from(v) / 255.0);
    let (r, g, b) = (c(0)?, c(2)?, c(4)?);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return Some((0.0, 0.0, l));
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let hue = if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    Some(((hue + 360.0) % 360.0, s, l))
}

/// How far apart two hues are, the short way round.
pub fn hue_gap(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

/// The hue of a colour that counts as one (not grey, `placeholder.ts`).
fn hue_of(hex: &str) -> Option<f64> {
    hue_sat(hex).filter(|x| x.1 >= GREY).map(|x| x.0)
}

/// A main colour that may be given (spec §2.4): `#RRGGBB`, not grey, neither too dark nor too light to be seen on a dark
/// and on a light ground.
pub fn check_color(hex: &str) -> Result<(), String> {
    let Some((_, s, l)) = hue_sat(hex) else { return Err(format!("主色要写成 #RRGGBB：{hex}")) };
    if s < 0.25 {
        return Err(format!("主色不能是灰色：{hex}"));
    }
    if !(0.25..=0.70).contains(&l) {
        return Err(format!("主色太暗或太亮，深色底、浅色底上看不清：{hex}"));
    }
    Ok(())
}

/// HSL to `#RRGGBB`.
fn hex_of(h: f64, s: f64, l: f64) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let v = |f: f64| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", v(r), v(g), v(b))
}

/// A main colour for a new card (spec §2.4): the hue furthest from every colour `taken` (greys do not count), at least
/// [`AWAY`] from each; none when there is no room. With nothing taken, a purple.
///
/// The rule two colours are checked by ([`color_clash`]) is「色相差 ≥[`AWAY`] 或明度差 ≥[`LIGHT_AWAY`]」(12-30). This picks
/// by hue alone, at one lightness: a colour it gives is clear by hue, so it passes that check whatever the others'
/// lightness. With no hue room left it gives none, even where a darker or lighter colour would pass; the Host writes one.
pub fn pick_color(taken: &[String]) -> Option<String> {
    let hues: Vec<f64> = taken.iter().filter_map(|c| hue_of(c)).collect();
    let best = (0..360)
        .map(|h| (h, hues.iter().map(|k| hue_gap(f64::from(h), *k)).fold(f64::MAX, f64::min)))
        .filter(|(_, gap)| *gap >= AWAY)
        // The widest room; of two as wide, the lower hue.
        .fold(None::<(i32, f64)>, |best, (h, gap)| match best {
            Some((_, g)) if g >= gap => best,
            _ => Some((h, gap)),
        });
    let h = if hues.is_empty() { 270 } else { best?.0 };
    Some(hex_of(f64::from(h), 0.45, 0.5))
}

/// A word as compared: lower case, spaces made one, no spaces at the ends.
fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn text(v: &Value) -> String {
    v.as_str().map(norm).unwrap_or_default()
}

/// The four memory points (spec §2.1, birth spec §4.2) as compared: hair outline and colour, the mark or emblems, height
/// and build, the main colour.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Points {
    pub hair: String,
    pub hair_color: String,
    /// The kind of mark (`none` without one) and the emblems, sorted.
    pub mark: String,
    pub height: String,
    pub build: String,
    pub color: String,
}

pub fn points(card: &Value) -> Points {
    let slow = &card["slow"];
    let mut emblems: Vec<String> = slow["emblems"].as_array().map(|a| a.iter().map(text).filter(|e| !e.is_empty()).collect()).unwrap_or_default();
    emblems.sort();
    let kind = match text(&slow["mark"]["kind"]) {
        k if k.is_empty() => "none".to_string(),
        k => k,
    };
    Points {
        hair: text(&slow["hair"]["silhouette"]),
        hair_color: text(&slow["hair"]["color"]),
        mark: format!("{kind}|{}", emblems.join("|")),
        height: text(&card["body"]["height"]),
        build: text(&card["body"]["build"]),
        color: card["color"].as_str().unwrap_or_default().to_uppercase(),
    }
}

/// The name a card goes by now: its last name.
pub fn name_of(card: &Value) -> String {
    card["names"].as_array().and_then(|n| n.last()).and_then(|n| n["name"].as_str()).unwrap_or_default().to_string()
}

/// What a card must have (spec §2.1, §2.2). One line saying the first thing wrong.
pub fn check(card: &Value) -> Result<(), String> {
    if !card.is_object() {
        return Err("身份卡要是一个 JSON 对象".into());
    }
    if card["v"] != 1 {
        return Err("身份卡的 v 要是 1".into());
    }
    if !card["id"].as_str().is_some_and(is_id) {
        return Err("id 不对：要是 hf- 加 8 个小写字母或数字".into());
    }
    if card["device"].as_str().is_none_or(str::is_empty) {
        return Err("要写 device：这位 Host 在哪台设备上".into());
    }
    let names = card["names"].as_array().map(Vec::as_slice).unwrap_or_default();
    if names.is_empty() || names.iter().any(|n| n["name"].as_str().is_none_or(|s| s.trim().is_empty())) {
        return Err("要写 names：[{\"name\": 名字, \"from\": 日期}]".into());
    }
    if !card["status"].as_str().is_some_and(|s| STATUSES.contains(&s)) {
        return Err(format!("status 只能是 {}", STATUSES.join("、")));
    }
    if card["style"]["key"].as_str().is_none_or(str::is_empty) {
        return Err("要写 style.key：画风版本".into());
    }
    let body = &card["body"];
    for k in ["sex", "height", "build"] {
        if body[k].as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(format!("要写 body.{k}"));
        }
    }
    match body["age"].as_array().map(|a| a.iter().map(Value::as_u64).collect::<Option<Vec<u64>>>()) {
        Some(Some(a)) if a.len() == 2 && a[0] <= a[1] && a[1] <= 120 => {}
        _ => return Err("body.age 要写成 [从, 到]，比如 [30, 35]".into()),
    }
    if !body["skin"].as_u64().is_some_and(|s| (1..=10).contains(&s)) {
        return Err("body.skin 要是 1 到 10 的一档".into());
    }
    let slow = &card["slow"];
    for k in ["silhouette", "color"] {
        if slow["hair"][k].as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(format!("要写 slow.hair.{k}"));
        }
    }
    if !(slow["mark"].is_null() || slow["mark"]["kind"].as_str().is_some_and(|s| !s.trim().is_empty())) {
        return Err("slow.mark 要么不写，要么写 {\"kind\": …}".into());
    }
    let emblems = slow["emblems"].as_array().map(Vec::as_slice).unwrap_or_default();
    if !EMBLEMS.contains(&emblems.len()) || emblems.iter().any(|e| e.as_str().is_none_or(|s| s.trim().is_empty())) {
        return Err("slow.emblems 要写 1 到 2 件标志物".into());
    }
    let Some(color) = card["color"].as_str() else { return Err("要写 color：主色 #RRGGBB".into()) };
    check_color(color)
}

/// Why main colour `a` is too near `name`'s `b` (spec §2.4, §3.3): hues less than [`AWAY`] apart and lightness less than
/// [`LIGHT_AWAY`] apart. None: told apart (a grey counts as no colour, as on the round table). The one place this rule
/// lives; the service and `rapp host face` get it through [`clashes`].
pub fn color_clash(name: &str, a: &str, b: &str) -> Option<String> {
    let (ha, _, la) = hue_sat(a).filter(|x| x.1 >= GREY)?;
    let (hb, _, lb) = hue_sat(b).filter(|x| x.1 >= GREY)?;
    let (gap, light) = (hue_gap(ha, hb), (la - lb).abs());
    (gap < AWAY && light < LIGHT_AWAY).then(|| {
        format!("主色和{name}太近：色相只差 {gap:.0}°，明度只差 {light:.2}；要色相差 {AWAY:.0}° 以上，或者明度差 {LIGHT_AWAY:.2} 以上")
    })
}

/// Whether `color` is the colour the owner settled for a Host of [`SETTLED`]: on `device`; with no device (a pack's colour
/// given by hand), on any of them.
fn settled(device: Option<&str>, color: &str) -> bool {
    SETTLED.iter().any(|(d, c)| c.eq_ignore_ascii_case(color) && device.is_none_or(|x| x == *d))
}

/// A colour to keep away from: whose (a name), the colour, and the device when it is a card's.
type Near = (String, String, Option<String>);

/// [`clashes`], and what is only said: the colours too near between two of [`SETTLED`].
fn sort_clashes(card: &Value, others: &[(String, Value)], avoid: &[Near]) -> (Vec<String>, Vec<String>) {
    let me = points(card);
    let mine = settled(card["device"].as_str(), &me.color);
    let (mut out, mut said) = (Vec::new(), Vec::new());
    let mut near = |name: &str, color: &str, device: Option<&str>, out: &mut Vec<String>| {
        if let Some(why) = color_clash(name, &me.color, color) {
            if mine && settled(device, color) {
                said.push(format!("{SETTLED_NOTE}{why}"));
            } else {
                out.push(why);
            }
        }
    };
    for (name, other) in others {
        let o = points(other);
        near(name, &o.color, Some(other["device"].as_str().unwrap_or_default()), &mut out);
        if !me.hair.is_empty() && me.hair == o.hair {
            out.push(format!("发型和{name}一样（{}）", me.hair));
        }
        if me.mark == o.mark && me.height == o.height && me.build == o.build {
            out.push(format!("记号、标志物和身高体格都和{name}一样：至少改一样"));
        }
    }
    for (name, color, device) in avoid {
        near(name, color, device.as_deref(), &mut out);
    }
    (out, said)
}

/// How `card` clashes with each of `others` (name, card) and with the colours `avoid` (name, colour; a character pack's
/// colour, say) (spec §3.3): the main colour too near ([`color_clash`]), the same hair outline, and both the marks and the height and
/// build the same. Empty: told apart from all.
pub fn clashes(card: &Value, others: &[(String, Value)], avoid: &[(String, String)]) -> Vec<String> {
    let avoid: Vec<Near> = avoid.iter().map(|(n, c)| (n.clone(), c.clone(), None)).collect();
    sort_clashes(card, others, &avoid).0
}

/// The candidates of a draft as whole cards: each option over the card; the card itself when it has none.
pub fn variants(card: &Value) -> Vec<Value> {
    match card["options"].as_array() {
        Some(o) if !o.is_empty() => (1..=o.len()).filter_map(|n| merged(card, n)).collect(),
        _ => vec![card.clone()],
    }
}

/// Option `n` (from 1) over the card: its `body` and `slow` keys over the card's, and its `color` when it has one. A card
/// with no options is its own option 1.
pub fn merged(card: &Value, n: usize) -> Option<Value> {
    let opts = card["options"].as_array().map(Vec::as_slice).unwrap_or_default();
    if opts.is_empty() {
        return (n == 1).then(|| card.clone());
    }
    let opt = opts.get(n.checked_sub(1)?)?;
    let mut out = card.clone();
    for part in ["body", "slow"] {
        if let Some(o) = opt[part].as_object() {
            if !out[part].is_object() {
                out[part] = json!({});
            }
            for (k, v) in o {
                out[part][k] = v.clone();
            }
        }
    }
    if opt["color"].is_string() {
        out["color"] = opt["color"].clone();
    }
    Some(out)
}

/// Between the candidates of one draft (spec §3.2): of hair, mark and emblems, every two differ in at least two.
pub fn option_clashes(card: &Value) -> Vec<String> {
    let vs = variants(card);
    let mut out = Vec::new();
    for i in 0..vs.len() {
        for j in i + 1..vs.len() {
            let (a, b) = (&vs[i]["slow"], &vs[j]["slow"]);
            let differ = [text(&a["hair"]["silhouette"]) != text(&b["hair"]["silhouette"]), text(&a["mark"]["kind"]) != text(&b["mark"]["kind"]), points(&vs[i]).mark.split('|').skip(1).collect::<Vec<_>>() != points(&vs[j]).mark.split('|').skip(1).collect::<Vec<_>>()];
            if differ.iter().filter(|d| **d).count() < 2 {
                out.push(format!("第 {} 个和第 {} 个候选太像：发型、记号、标志物三样里至少两样要不同", i + 1, j + 1));
            }
        }
    }
    out
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The painter's brief out of the card (spec §2.2 `brief`): one paragraph in English for the model that draws, one in
/// Chinese for people.
pub fn brief(card: &Value) -> Value {
    let (b, w) = (&card["body"], &card["slow"]);
    let age = |i: usize| b["age"][i].as_u64().unwrap_or(0);
    let emblems = w["emblems"].as_array().map(|a| a.iter().map(s).collect::<Vec<_>>()).unwrap_or_default();
    let mark = |none: &str| match w["mark"]["kind"].as_str() {
        Some(k) => [k, s(&w["mark"]["where"]), s(&w["mark"]["how"])].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", "),
        None => none.to_string(),
    };
    let extra = |k: &str| [s(&b[k])].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("");
    let en = format!(
        "An original, ordinary-looking {sex}, aged {a} to {z}, skin tone {skin}/10{under}; {face}{eyes}height {height}, {build} build. Hair: {hair}, {hc}. Mark: {mark}. Always carries: {em}. Main colour {color} on at least one piece of clothing. Bearing: {bearing}. Style: {style}. Never covers the hair, the mark or the emblems; no helmet, no hood; no text, watermark or real brand.",
        sex = s(&b["sex"]), a = age(0), z = age(1), skin = b["skin"], under = if extra("undertone").is_empty() { String::new() } else { format!(", {} undertone", extra("undertone")) },
        face = if extra("face_shape").is_empty() { String::new() } else { format!("{} face, ", extra("face_shape")) },
        eyes = if extra("eyes").is_empty() { String::new() } else { format!("eyes {}, ", extra("eyes")) },
        height = s(&b["height"]), build = s(&b["build"]), hair = s(&w["hair"]["silhouette"]), hc = s(&w["hair"]["color"]), mark = mark("none"),
        em = emblems.join("; "), color = s(&card["color"]), bearing = card["bearing"].as_str().unwrap_or("calm"), style = s(&card["style"]["key"]),
    );
    let zh = format!(
        "原创、看着普通的人：{sex}，{a}–{z} 岁，肤色 {skin}/10；身高 {height}，体格 {build}。发型 {hair}，发色 {hc}。记号：{mark}。每一身都带着：{em}。主色 {color}，至少一件衣物用它。神态：{bearing}。画风：{style}。发型、记号、标志物都不许挡住；不戴头盔、不戴兜帽；画面里没有文字、水印、真实品牌。",
        sex = s(&b["sex"]), a = age(0), z = age(1), skin = b["skin"], height = s(&b["height"]), build = s(&b["build"]), hair = s(&w["hair"]["silhouette"]),
        hc = s(&w["hair"]["color"]), mark = mark("无"), em = emblems.join("；"), color = s(&card["color"]), bearing = card["bearing"].as_str().unwrap_or("平静"), style = s(&card["style"]["key"]),
    );
    json!({"en": en, "zh": zh})
}

/// The cards of the document `host-face` (`{"v":1,"cards":{"<id>": card}}`) that are cards: a broken one is passed over.
pub fn cards(doc: &Value) -> Vec<Value> {
    doc["cards"].as_object().map(|m| m.iter().filter(|(id, c)| is_draft_shaped(id, c)).map(|(_, c)| c.clone()).collect()).unwrap_or_default()
}

/// A draft with candidates may not be a whole card on its own (the options carry what differs): its number, device and
/// status are enough to be listed.
fn is_draft_shaped(id: &str, c: &Value) -> bool {
    c["id"] == id && is_id(id) && c["device"].as_str().is_some_and(|d| !d.is_empty()) && c["status"].as_str().is_some_and(|s| STATUSES.contains(&s))
}

/// The card of the Host on `device` now: not retired.
pub fn card_of(doc: &Value, device: &str) -> Option<Value> {
    cards(doc).into_iter().find(|c| c["device"] == device && c["status"] != "retired")
}

/// A row of `rapp host face ls`: who, where, how far, and the four memory points to compare a draft with (spec §3.3).
pub fn ls_row(card: &Value) -> Value {
    let p = points(card);
    json!({"id": card["id"], "device": card["device"], "name": name_of(card), "status": card["status"], "version": card["version"], "color": card["color"],
        "points": {"hair": card["slow"]["hair"]["silhouette"], "hair_color": card["slow"]["hair"]["color"], "mark": card["slow"]["mark"], "emblems": card["slow"]["emblems"],
            "height": card["body"]["height"], "build": card["body"]["build"], "color": p.color}})
}

/// `face` of a Host in `chat ls` (spec §8.1): never the pictures, only how to get them.
pub fn ls_face(card: &Value) -> Value {
    let sha = card["sheets"]["face"]["sha256"].as_str();
    json!({"id": card["id"], "status": card["status"], "version": card["version"], "color": card["color"], "face_sha256": sha, "ready": sha.is_some(),
        "get": format!("rapp host face get {}", s(&card["device"]))})
}

fn status_in(card: &Value, ok: &[&str]) -> Result<(), Fail> {
    if ok.contains(&s(&card["status"])) {
        Ok(())
    } else {
        Err(Fail::Code("state"))
    }
}

fn candidates_count(card: &Value) -> usize {
    card["options"].as_array().map_or(0, Vec::len).max(1)
}

/// What a draft may take of the cards there (spec §2.5, §3): `card` written for the Host on `me`, into the document `doc`.
/// The same device's card not retired keeps its number, so writing one twice leaves one; a sealed one is not drafted
/// again (`sealed`; changing it is the owner's, later). No main colour: one is given, away from every card and `avoid`.
/// Each candidate is checked and compared with the others. Gives the document and the card as written.
pub fn draft_into(doc: &Value, mut card: Value, me: &str, avoid: &[(String, String)], now: &str, seed: &[u8]) -> Result<(Value, Value), Fail> {
    if !card.is_object() {
        return Err(Fail::Usage("身份卡要是一个 JSON 对象".into()));
    }
    if card["device"].as_str().is_some_and(|d| d != me) {
        return Err(Fail::Usage("只能起草这台设备上的 Host 的身份卡".into()));
    }
    let before = card_of(doc, me);
    if before.as_ref().is_some_and(|c| c["status"] == "sealed") {
        return Err(Fail::Code("sealed"));
    }
    let id = before.as_ref().and_then(|c| c["id"].as_str().map(String::from)).unwrap_or_else(|| new_id(seed));
    let opts = card["options"].as_array().map_or(0, Vec::len);
    if opts > OPTIONS_MAX {
        return Err(Fail::Usage(format!("候选最多 {OPTIONS_MAX} 个")));
    }
    for k in ["candidates", "picked", "sheets", "sheets_by", "review", "sealed", "history", "candidates_by", "voice", "voice_round"] {
        if let Some(o) = card.as_object_mut() {
            o.remove(k);
        }
    }
    // The voice stored, and its round (onboard spec §3), are not of the looks: drafted again they stay.
    for k in ["voice", "voice_round"] {
        if let Some(v) = before.as_ref().map(|b| &b[k]).filter(|v| v.is_object()) {
            card[k] = v.clone();
        }
    }
    card["v"] = json!(1);
    card["id"] = json!(id);
    card["device"] = json!(me);
    card["status"] = json!("draft");
    card["version"] = before.as_ref().map_or(json!(1), |c| c["version"].clone());
    if card["style"]["key"].as_str().is_none_or(str::is_empty) {
        card["style"] = json!({"key": STYLE});
    }
    if card["names"].as_array().is_none_or(Vec::is_empty) {
        if let Some(b) = &before {
            card["names"] = b["names"].clone();
        }
    }
    // Compared with: those whose looks are settled (picked or later) in full; the others still drafting, by their colour.
    let rest: Vec<Value> = cards(doc).into_iter().filter(|c| c["id"] != card["id"] && c["status"] != "retired").collect();
    let others: Vec<(String, Value)> = rest.iter().filter(|c| !matches!(s(&c["status"]), "draft" | "candidates")).map(|c| (name_of(c), c.clone())).collect();
    let mut avoid: Vec<Near> = avoid.iter().map(|(n, c)| (n.clone(), c.clone(), None)).collect();
    avoid.extend(rest.iter().filter(|c| matches!(s(&c["status"]), "draft" | "candidates")).filter_map(|c| Some((name_of(c), c["color"].as_str()?.to_string(), c["device"].as_str().map(String::from)))));
    let avoid = avoid.as_slice();
    if card["color"].as_str().is_none() {
        let mut taken: Vec<String> = others.iter().filter_map(|(_, c)| c["color"].as_str().map(String::from)).collect();
        taken.extend(avoid.iter().map(|a| a.1.clone()));
        card["color"] = json!(pick_color(&taken).ok_or(Fail::Code("no_color"))?);
    }
    let vs = variants(&card);
    let (mut clash, mut said) = (Vec::new(), Vec::new());
    for (n, v) in vs.iter().enumerate() {
        let head = if opts > 0 { format!("第 {} 个候选：", n + 1) } else { String::new() };
        check(v).map_err(|e| Fail::Usage(format!("{head}{e}")))?;
        let (no, say) = sort_clashes(v, &others, avoid);
        clash.extend(no.into_iter().map(|c| format!("{head}{c}")));
        // The same colour in each candidate: said once.
        said.extend(say.into_iter().filter(|c| !said.contains(c)).collect::<Vec<_>>());
    }
    clash.extend(option_clashes(&card));
    if !clash.is_empty() {
        return Err(Fail::Clash(clash));
    }
    if opts > 0 {
        for (n, v) in vs.iter().enumerate() {
            card["options"][n]["brief"] = brief(v);
        }
        card["brief"] = Value::Null;
    } else {
        card["brief"] = brief(&card);
    }
    card["drafted"] = json!({"by": me, "at": now});
    if !said.is_empty() {
        card["drafted"]["noted"] = json!(said);
    }
    // The document as it was but this card: the other cards are kept.
    let mut doc = cards_doc(doc);
    doc["cards"][&id] = card.clone();
    Ok((doc, card))
}

/// The candidates drawn (spec §3.2): one picture for each option, by their sums; by the device `me`.
pub fn candidates_into(mut card: Value, shas: &[String], me: &str, now: &str) -> Result<Value, Fail> {
    status_in(&card, &["draft", "candidates"])?;
    let want = candidates_count(&card);
    if shas.len() != want {
        return Err(Fail::Usage(format!("要交 {want} 张候选，一个候选一张")));
    }
    card["candidates"] = json!(shas.iter().enumerate().map(|(n, s)| json!({"n": n + 1, "sha256": s})).collect::<Vec<_>>());
    card["candidates_by"] = json!({"by": me, "at": now});
    card["status"] = json!("candidates");
    Ok(card)
}

/// The owner picked candidate `n` (spec §3.2), maybe with words of what to change: that option goes into the card. Again
/// before the sheets is a new pick; the sheets drawn for another are dropped.
pub fn pick_into(card: Value, n: usize, words: Option<&str>, now: &str) -> Result<Value, Fail> {
    status_in(&card, &["candidates", "picked"])?;
    let mut c = merged(&card, n).ok_or_else(|| Fail::Usage(format!("只有 {} 个候选", candidates_count(&card))))?;
    for k in ["sheets", "sheets_by", "review"] {
        if let Some(o) = c.as_object_mut() {
            o.remove(k);
        }
    }
    c["picked"] = json!({"n": n, "words": words, "at": now});
    c["status"] = json!("picked");
    c["brief"] = brief(&c);
    Ok(c)
}

/// The sheets drawn (spec §4.1): `face`, `turn`, `full`, each `{"sha256", "w"?, "h"?}`; by the device `me`. Not yet
/// checked: the card stays `picked` until a third Host passes them.
pub fn sheets_into(mut card: Value, sheets: Value, me: &str, now: &str) -> Result<Value, Fail> {
    status_in(&card, &["picked", "sheets"])?;
    for k in ["face", "turn", "full"] {
        if sheets[k]["sha256"].as_str().is_none() {
            return Err(Fail::Usage(format!("要交三张定妆稿：face、turn、full，少了 {k}")));
        }
    }
    card["sheets"] = sheets;
    card["sheets_by"] = json!({"by": me, "at": now});
    if let Some(o) = card.as_object_mut() {
        o.remove("review");
    }
    card["status"] = json!("picked");
    Ok(card)
}

/// A third Host's look at the sheets (spec §4.3): not this Host, not the one who drew them. Passed after the owner's pick:
/// sealed at once, by the owner through that pick (onboard spec §8.2, `via: "pick"`); passed on a card with no pick on
/// it: `sheets`, for the owner to seal; not passed: it stays `picked` for the painter.
pub fn review_into(mut card: Value, pass: bool, note: Option<&str>, me: &str, now: &str) -> Result<Value, Fail> {
    status_in(&card, &["picked", "sheets"])?;
    if card["sheets"].is_null() {
        return Err(Fail::Code("no_sheets"));
    }
    if card["device"] == me || card["sheets_by"]["by"] == me {
        return Err(Fail::Code("self_review"));
    }
    card["review"] = json!({"by": me, "at": now, "ok": pass, "note": note});
    card["status"] = json!(if pass { "sheets" } else { "picked" });
    if pass && card["picked"].is_object() {
        return Ok(sealed(card, now, Some("pick")));
    }
    Ok(card)
}

/// The owner sealed the card (spec §2.5, §6.1): from `sheets` only. What never changes is fixed from now; the history
/// has its first line.
pub fn seal_into(card: Value, now: &str) -> Result<Value, Fail> {
    status_in(&card, &["sheets"])?;
    Ok(sealed(card, now, None))
}

/// The card sealed by the owner, by hand or through their pick (`via`).
fn sealed(mut card: Value, now: &str, via: Option<&str>) -> Value {
    card["status"] = json!("sealed");
    card["sealed"] = match via {
        Some(via) => json!({"at": now, "by": "owner", "via": via}),
        None => json!({"at": now, "by": "owner"}),
    };
    let line = json!({"version": card["version"], "at": now, "by": "owner", "change": "定脸", "why": "入职", "sheets": {"face": card["sheets"]["face"]["sha256"]}});
    match card["history"].as_array_mut() {
        Some(h) => h.push(line),
        None => card["history"] = json!([line]),
    }
    card
}

/// `doc` with a `cards` object to write into, all else as it was.
fn cards_doc(doc: &Value) -> Value {
    let mut doc = if doc.is_object() { doc.clone() } else { json!({}) };
    doc["v"] = json!(1);
    if !doc["cards"].is_object() {
        doc["cards"] = Value::Object(Map::new());
    }
    doc
}

/// The voice sample (round-table data spec 2026-12-31 §3.1): `voice` is its `{"sha256", "mime", "size"}`. This device's
/// Host (`me`) stores its own until the card is sealed; from then on, and any other's, only the owner does. Of a sealed
/// card the history says which sample was put aside. One the owner put there (picked, onboard spec §3) is not the Host's
/// to replace (`voice_picked`).
pub fn voice_into(mut card: Value, voice: Value, me: &str, owner: bool, now: &str) -> Result<Value, Fail> {
    if !owner && (card["device"] != me || card["status"] == "sealed") {
        return Err(Fail::Code("owner only"));
    }
    if !owner && card["voice"]["by"] == "owner" {
        return Err(Fail::Code("voice_picked"));
    }
    let before = card["voice"]["sha256"].clone();
    if card["status"] == "sealed" && before.is_string() && before != voice["sha256"] {
        let line = json!({"version": card["version"], "at": now, "by": "owner", "change": "换声音", "voice": before});
        match card["history"].as_array_mut() {
            Some(h) => h.push(line),
            None => card["history"] = json!([line]),
        }
    }
    card["voice"] = json!({"sha256": voice["sha256"], "mime": voice["mime"], "size": voice["size"], "at": now, "by": if owner { "owner" } else { me }});
    Ok(card)
}

/// The types a voice sample may have and the extension each is saved with.
pub const SOUNDS: [(&str, &str); 4] = [("audio/wav", "wav"), ("audio/mpeg", "mp3"), ("audio/mp4", "m4a"), ("audio/ogg", "ogg")];

/// The type of a WAV, MP3, M4A or OGG by its first bytes, one of [`SOUNDS`].
pub fn sound_of(b: &[u8]) -> Option<(&'static str, &'static str)> {
    // An MPEG frame, layer III, with a bit rate and a sample rate that exist (AAC's own frames have layer 0).
    let frame = || b.len() >= 4 && b[0] == 0xff && b[1] & 0xe6 == 0xe2 && b[2] >> 4 != 15 && (b[2] >> 2) & 3 != 3;
    // An MP4 of a kind that carries sound; a HEIC picture is one too, of another.
    let mp4 = || b.len() >= 12 && &b[4..8] == b"ftyp" && [b"M4A ", b"M4B ", b"mp41", b"mp42", b"isom", b"iso2"].iter().any(|k| &b[8..12] == *k);
    if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WAVE" {
        Some(SOUNDS[0])
    } else if b.starts_with(b"ID3") || frame() {
        Some(SOUNDS[1])
    } else if mp4() {
        Some(SOUNDS[2])
    } else if b.starts_with(b"OggS") {
        Some(SOUNDS[3])
    } else {
        None
    }
}

/// The extension a sound of type `mime` is saved with.
pub fn sound_ext(mime: &str) -> Option<&'static str> {
    SOUNDS.iter().find(|s| s.0 == mime).map(|s| s.1)
}

/// The card `card` put back into `doc` under its number.
pub fn put(doc: &Value, card: &Value) -> Value {
    let mut doc = cards_doc(doc);
    if let Some(id) = card["id"].as_str() {
        doc["cards"][id] = card.clone();
    }
    doc
}

pub mod voice;

#[cfg(test)]
mod tests;
