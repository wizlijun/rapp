//! A Host's wardrobe in the center service (round-table data spec 2026-12-31 §3.2), the rules alone: document
//! `host-wear-<card id>`, `{"v": 1, "id", "worn": {"outfit", "since", "by"} | null, "outfits": {"of-…": {"name", "level",
//! "kind", "made_at", "added_at", "by", "replaced", "manifest", "files"}}, "log": [{"outfit", "from", "to", "by"}], "hold",
//! "avoid": [{"outfit", "name", "until"}], "last_host"}`.
//!
//! The wardrobe is the Host's own. What it changes by itself is held back as the round table's own wardrobe did it: not
//! while the owner holds, once a local day, not what the owner sent back in the last 7 days. The owner's changes are not
//! held back, and one made while the Host was at it stands (`OwnerFirst`). Nothing is lost by a change: an outfit drawn
//! again keeps the one before as `replaced`, what was worn goes to `log`; only `rm` takes something away.

use crate::face::new_id;
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, SecondsFormat, Utc};
use serde_json::{json, Map, Value};

pub const OUTFITS_MAX: usize = 60;
pub const LOG_MAX: usize = 20;
pub const AVOID_DAYS: i64 = 7;

/// Who started a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Host,
    Owner,
}

impl By {
    pub fn as_str(self) -> &'static str {
        match self {
            By::Host => "host",
            By::Owner => "owner",
        }
    }

    pub fn parse(s: &str) -> Option<By> {
        match s {
            "host" => Some(By::Host),
            "owner" => Some(By::Owner),
            _ => None,
        }
    }
}

/// Now, and this computer's offset from UTC ("once a day" goes by the local date).
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub utc: DateTime<Utc>,
    pub offset: FixedOffset,
}

impl Now {
    pub fn local() -> Now {
        let l = chrono::Local::now();
        Now { utc: l.with_timezone(&Utc), offset: *l.offset() }
    }

    fn day(&self, t: DateTime<Utc>) -> NaiveDate {
        t.with_timezone(&self.offset).date_naive()
    }

    pub fn iso(&self) -> String {
        iso(self.utc)
    }
}

fn iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn time(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()?.parse().ok()
}

/// Why a change was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Hold,
    Daily,
    Avoid,
    OwnerFirst,
    UnknownOutfit,
    NothingBefore,
    Worn,
    TooMany,
}

impl Refused {
    pub fn key(self) -> &'static str {
        match self {
            Refused::Hold => "hold",
            Refused::Daily => "daily",
            Refused::Avoid => "avoid",
            Refused::OwnerFirst => "owner_first",
            Refused::UnknownOutfit => "unknown-outfit",
            Refused::NothingBefore => "nothing-before",
            Refused::Worn => "worn",
            Refused::TooMany => "too_many",
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Refused::Hold => "东家说了先别换（hold），这一身不换",
            Refused::Daily => "今天已经自己换过一次了，明天再换",
            Refused::Avoid => "东家刚把这一身换回去，7 天内不自己换上",
            Refused::OwnerFirst => "东家刚换过，按东家的来",
            Refused::UnknownOutfit => "衣橱里没有这一身",
            Refused::NothingBefore => "没有上一身可以换回去",
            Refused::Worn => "正穿着，先换一身再删",
            Refused::TooMany => "衣橱满了（60 身），先删几身",
        }
    }
}

/// An outfit's own number.
pub fn new_outfit_id(seed: &[u8]) -> String {
    format!("of-{}", &new_id(seed)[3..])
}

/// The document of card `card`, whatever of it is there.
fn whole(doc: &Value, card: &str) -> Value {
    let mut d = if doc.is_object() { doc.clone() } else { json!({}) };
    d["v"] = json!(1);
    d["id"] = json!(card);
    if !d["worn"].is_object() {
        d["worn"] = Value::Null;
    }
    for (k, empty) in [("outfits", json!({})), ("log", json!([])), ("avoid", json!([]))] {
        if d[k].is_null() {
            d[k] = empty;
        }
    }
    if !d["hold"].is_boolean() {
        d["hold"] = json!(false);
    }
    d
}

fn outfits(doc: &Value) -> Option<&Map<String, Value>> {
    doc["outfits"].as_object()
}

/// The outfit worn, if one is.
pub fn worn(doc: &Value) -> Option<&str> {
    doc["worn"]["outfit"].as_str()
}

/// The id of `outfit`, given as its id or its name; by name, the one no newer drawing replaced.
pub fn find(doc: &Value, outfit: &str) -> Option<String> {
    let all = outfits(doc)?;
    if all.contains_key(outfit) {
        return Some(outfit.into());
    }
    all.iter().find(|(_, o)| o["name"] == outfit && o["replaced"] != true).map(|(id, _)| id.clone())
}

/// Puts `outfit` (`name`, `level`, `kind`, `made_at`, `manifest`, `files`) in as `id`. One of the same name before it is
/// kept as `replaced`; the very same pictures under that name are that outfit, with the new manifest. The owner's new
/// drawing of what is worn is worn at once, which is no change; the Host's goes on at its next allowed `wear`.
pub fn add(doc: &Value, card: &str, mut outfit: Value, id: &str, by: By, now: &Now) -> Result<Value, Refused> {
    let mut d = whole(doc, card);
    let before = outfit["name"].as_str().and_then(|n| find(&d, n));
    if let Some(old) = before.as_ref().filter(|b| d["outfits"][b.as_str()]["files"] == outfit["files"]) {
        d["outfits"][old.as_str()]["manifest"] = outfit["manifest"].take();
        return Ok(d);
    }
    if outfits(&d).map_or(0, Map::len) >= OUTFITS_MAX {
        return Err(Refused::TooMany);
    }
    outfit["added_at"] = json!(now.iso());
    outfit["by"] = json!(by.as_str());
    outfit["replaced"] = json!(false);
    if let Some(old) = before {
        d["outfits"][old.as_str()]["replaced"] = json!(true);
        if by == By::Owner && worn(&d) == Some(&old) {
            d["worn"]["outfit"] = json!(id);
        }
    }
    d["outfits"][id] = outfit;
    Ok(d)
}

/// Puts in what the round table kept on some computer (`rapp host wear import`), and gives its id. Computers come in any
/// order, so nothing worn is touched and the newest drawing of a name stays the one of that name; the older go in as
/// `replaced`. The very same pictures under that name are in already.
pub fn bring(doc: &Value, card: &str, mut outfit: Value, id: &str, now: &Now) -> Result<(Value, String), Refused> {
    let mut d = whole(doc, card);
    let there = outfits(&d).into_iter().flatten().find(|(_, o)| o["name"] == outfit["name"] && o["files"] == outfit["files"]);
    if let Some(there) = there.map(|(id, _)| id.clone()) {
        return Ok((d, there));
    }
    if outfits(&d).map_or(0, Map::len) >= OUTFITS_MAX {
        return Err(Refused::TooMany);
    }
    let before = outfit["name"].as_str().and_then(|n| find(&d, n));
    let made = |o: &Value| o["made_at"].as_str().unwrap_or("").to_string();
    let older = before.as_ref().is_some_and(|b| made(&d["outfits"][b.as_str()]) >= made(&outfit));
    outfit["added_at"] = json!(now.iso());
    outfit["by"] = json!(By::Owner.as_str());
    outfit["replaced"] = json!(older);
    if let Some(b) = before.filter(|_| !older) {
        d["outfits"][b.as_str()]["replaced"] = json!(true);
    }
    d["outfits"][id] = outfit;
    Ok((d, id.into()))
}

/// Puts on what a computer wore since `since`, as of then; what the wardrobe says was put on (or taken off) later stays.
pub fn bring_on(doc: &Value, outfit: &str, since: Option<&str>, now: &Now) -> Result<Value, Refused> {
    let id = find(doc, outfit).ok_or(Refused::UnknownOutfit)?;
    let mut d = whole(doc, doc["id"].as_str().unwrap_or_default());
    let since = since.and_then(|s| s.parse::<DateTime<Utc>>().ok()).map(|t| t.min(now.utc));
    if d["worn"].is_object() && since.is_none_or(|here| time(&d["worn"]["since"]).is_none_or(|there| here <= there)) {
        return Ok(d);
    }
    if worn(&d) != Some(&id) {
        change(&mut d, Some(&id), By::Owner, &Now { utc: since.unwrap_or(now.utc), offset: now.offset }, true);
    }
    Ok(d)
}

/// Whether the Host changed by itself today already.
fn host_changed_today(doc: &Value, now: &Now) -> bool {
    let today = |v: &Value| time(v).is_some_and(|t| now.day(t) == now.day(now.utc));
    today(&doc["last_host"])
        || doc["worn"]["by"] == "host" && today(&doc["worn"]["since"])
        || doc["log"].as_array().is_some_and(|l| l.iter().any(|e| e["by"] == "host" && today(&e["from"])))
}

/// What holds back any change the Host makes by itself. `seen`: what was worn when the Host's change began.
fn gate(doc: &Value, now: &Now, seen: Option<&Value>) -> Result<(), Refused> {
    if doc["hold"] == true {
        return Err(Refused::Hold);
    }
    if seen.is_some_and(|s| *s != doc["worn"]) && doc["worn"]["by"] == "owner" {
        return Err(Refused::OwnerFirst);
    }
    if host_changed_today(doc, now) {
        return Err(Refused::Daily);
    }
    Ok(())
}

fn change(d: &mut Value, outfit: Option<&str>, by: By, now: &Now, record: bool) {
    if by == By::Host {
        d["last_host"] = json!(now.iso());
    }
    if let (true, Some(old)) = (record, worn(d).map(String::from)) {
        let e = json!({"outfit": old, "from": d["worn"]["since"], "to": now.iso(), "by": d["worn"]["by"]});
        if let Some(log) = d["log"].as_array_mut() {
            log.push(e);
            let over = log.len().saturating_sub(LOG_MAX);
            log.drain(..over);
        }
    }
    d["worn"] = json!({"outfit": outfit, "since": now.iso(), "by": by.as_str()});
}

fn drop_old_avoids(d: &mut Value, now: &Now) {
    if let Some(a) = d["avoid"].as_array_mut() {
        a.retain(|a| time(&a["until"]).is_some_and(|u| u > now.utc));
    }
}

/// Wears `outfit` (id or name). `seen`: `worn` as the Host's change found it; none, not looked at.
pub fn wear(doc: &Value, outfit: &str, by: By, now: &Now, seen: Option<&Value>) -> Result<Value, Refused> {
    let id = find(doc, outfit).ok_or(Refused::UnknownOutfit)?;
    let mut d = whole(doc, doc["id"].as_str().unwrap_or_default());
    if worn(&d) == Some(&id) {
        return Ok(d);
    }
    drop_old_avoids(&mut d, now);
    if by == By::Host {
        gate(&d, now, seen)?;
        let name = &d["outfits"][id.as_str()]["name"];
        if d["avoid"].as_array().is_some_and(|a| a.iter().any(|a| a["outfit"] == id.as_str() || a["name"] == *name)) {
            return Err(Refused::Avoid);
        }
    }
    change(&mut d, Some(&id), by, now, true);
    Ok(d)
}

/// Back to the outfit before, the owner's doing: what it takes off the Host does not put on again for 7 days. Twice goes
/// back two; one taken out of the wardrobe since is passed over.
pub fn back(doc: &Value, now: &Now) -> Result<Value, Refused> {
    let mut d = whole(doc, doc["id"].as_str().unwrap_or_default());
    let target = loop {
        let e = d["log"].as_array_mut().and_then(Vec::pop).ok_or(Refused::NothingBefore)?;
        if let Some(id) = e["outfit"].as_str().filter(|id| outfits(&d).is_some_and(|o| o.contains_key(*id))) {
            break id.to_string();
        }
    };
    drop_old_avoids(&mut d, now);
    if let Some(off) = worn(&d).map(String::from) {
        let a = json!({"outfit": off, "name": d["outfits"][off.as_str()]["name"], "until": iso(now.utc + Duration::days(AVOID_DAYS))});
        if let Some(list) = d["avoid"].as_array_mut() {
            list.retain(|x| x["outfit"] != off.as_str());
            list.push(a);
        }
    }
    change(&mut d, Some(&target), By::Owner, now, false);
    Ok(d)
}

/// The owner's "don't change" (on) and "you may" (off).
pub fn hold(doc: &Value, card: &str, on: bool) -> Value {
    let mut d = whole(doc, card);
    d["hold"] = json!(on);
    d
}

/// Takes off what is worn: the table shows the recruit. For the Host a change like any other.
pub fn off(doc: &Value, by: By, now: &Now, seen: Option<&Value>) -> Result<Value, Refused> {
    let mut d = whole(doc, doc["id"].as_str().unwrap_or_default());
    if worn(&d).is_none() {
        return Ok(d);
    }
    if by == By::Host {
        gate(&d, now, seen)?;
    }
    change(&mut d, None, by, now, true);
    Ok(d)
}

/// Takes `outfit` out for good; gives its `files` too, whose pieces are to be cleared.
pub fn rm(doc: &Value, outfit: &str) -> Result<(Value, Value), Refused> {
    let id = find(doc, outfit).ok_or(Refused::UnknownOutfit)?;
    if worn(doc) == Some(&id) {
        return Err(Refused::Worn);
    }
    let mut d = doc.clone();
    let gone = d["outfits"].as_object_mut().and_then(|o| o.remove(&id)).unwrap_or(Value::Null);
    Ok((d, gone["files"].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = "hf-abcd2345";

    /// `h` hours after 2026-12-31 09:00 in Tokyo.
    fn at(h: i64) -> Now {
        Now { utc: "2026-12-31T00:00:00Z".parse::<DateTime<Utc>>().unwrap() + Duration::hours(h), offset: FixedOffset::east_opt(9 * 3600).unwrap() }
    }

    fn outfit(name: &str, sha: &str) -> Value {
        json!({"name": name, "level": 3, "kind": "dev", "made_at": "2026-12-30", "manifest": {"v": 1, "name": name}, "files": {"idle.webp": {"sha256": sha}}})
    }

    /// Three outfits a, b, c in; the owner put a on.
    fn abc() -> Value {
        let mut d = Value::Null;
        for n in ["a", "b", "c"] {
            d = add(&d, CARD, outfit(n, n), &format!("of-{n}"), By::Host, &at(0)).unwrap();
        }
        wear(&d, "a", By::Owner, &at(0), None).unwrap()
    }

    #[test]
    fn a_name_drawn_again_keeps_the_one_before() {
        let d = add(&abc(), CARD, outfit("b", "b2"), "of-b2", By::Host, &at(1)).unwrap();
        assert_eq!((d["outfits"]["of-b"]["replaced"].clone(), d["outfits"]["of-b2"]["replaced"].clone()), (json!(true), json!(false)));
        assert_eq!(find(&d, "b").as_deref(), Some("of-b2"));
        assert_eq!(find(&d, "of-b").as_deref(), Some("of-b"), "still there by its number");
        // The very same pictures again are the same outfit (a send that broke off, done again).
        let mut again = outfit("b", "b2");
        again["manifest"]["name"] = json!("新名字");
        let e = add(&d, CARD, again, "of-b3", By::Host, &at(2)).unwrap();
        assert_eq!(outfits(&e).unwrap().len(), 4);
        assert_eq!(e["outfits"]["of-b2"]["manifest"]["name"], "新名字");
    }

    #[test]
    fn a_new_drawing_of_what_is_worn() {
        let host = add(&abc(), CARD, outfit("a", "a2"), "of-a2", By::Host, &at(1)).unwrap();
        assert_eq!(worn(&host), Some("of-a"), "the Host's waits for its next change");
        let owner = add(&abc(), CARD, outfit("a", "a2"), "of-a2", By::Owner, &at(1)).unwrap();
        assert_eq!(worn(&owner), Some("of-a2"));
        assert_eq!((owner["log"].clone(), owner["worn"]["since"].clone()), (json!([]), abc()["worn"]["since"].clone()), "no change");
    }

    #[test]
    fn the_host_changes_once_a_local_day() {
        let d = wear(&abc(), "b", By::Host, &at(1), None).unwrap();
        assert_eq!((worn(&d), d["worn"]["by"].clone(), d["log"][0]["outfit"].clone()), (Some("of-b"), json!("host"), json!("of-a")));
        assert_eq!(wear(&d, "c", By::Host, &at(14), None), Err(Refused::Daily), "23:00 the same day in Tokyo");
        assert!(wear(&d, "c", By::Host, &at(15), None).is_ok(), "midnight there");
        assert_eq!(wear(&d, "b", By::Host, &at(2), None).as_ref().map(worn), Ok(Some("of-b")), "worn already: not a change");
        // The owner in between gives it no second one.
        let d = wear(&d, "a", By::Owner, &at(2), None).unwrap();
        assert_eq!(wear(&d, "c", By::Host, &at(3), None), Err(Refused::Daily));
        assert_eq!(off(&d, By::Host, &at(3), None), Err(Refused::Daily));
    }

    #[test]
    fn hold_stops_the_host_and_not_the_owner() {
        let d = hold(&abc(), CARD, true);
        assert_eq!(wear(&d, "b", By::Host, &at(1), None), Err(Refused::Hold));
        assert_eq!(off(&d, By::Host, &at(1), None), Err(Refused::Hold));
        assert_eq!(worn(&wear(&d, "b", By::Owner, &at(1), None).unwrap()), Some("of-b"));
        assert!(wear(&hold(&d, CARD, false), "b", By::Host, &at(1), None).is_ok());
        assert_eq!(hold(&Value::Null, CARD, true)["id"], CARD, "before there is any outfit");
    }

    #[test]
    fn what_the_owner_sent_back_stays_off_for_seven_days() {
        let d = wear(&abc(), "b", By::Host, &at(1), None).unwrap();
        let d = back(&d, &at(2)).unwrap();
        assert_eq!((worn(&d), d["worn"]["by"].clone()), (Some("of-a"), json!("owner")));
        assert_eq!(wear(&d, "c", By::Host, &at(3), None), Err(Refused::Daily), "no second change by being sent back");
        assert_eq!(wear(&d, "b", By::Host, &at(30), None), Err(Refused::Avoid));
        let again = add(&d, CARD, outfit("b", "b2"), "of-b2", By::Host, &at(30)).unwrap();
        assert_eq!(wear(&again, "b", By::Host, &at(30), None), Err(Refused::Avoid), "drawn again under the same name");
        assert!(wear(&d, "c", By::Host, &at(30), None).is_ok());
        assert!(wear(&d, "b", By::Owner, &at(3), None).is_ok(), "the owner names it");
        assert!(wear(&d, "b", By::Host, &at(2 + 7 * 24 + 1), None).is_ok());
    }

    #[test]
    fn back_twice_goes_back_two() {
        let d = wear(&abc(), "b", By::Owner, &at(1), None).unwrap();
        let d = wear(&d, "c", By::Owner, &at(2), None).unwrap();
        let one = back(&d, &at(3)).unwrap();
        let two = back(&one, &at(4)).unwrap();
        assert_eq!((worn(&one), worn(&two)), (Some("of-b"), Some("of-a")));
        assert_eq!(back(&two, &at(5)), Err(Refused::NothingBefore));
        // b taken out meanwhile: passed over.
        let (gone, files) = rm(&d, "b").unwrap();
        assert_eq!(files["idle.webp"]["sha256"], "b");
        assert_eq!(worn(&back(&gone, &at(3)).unwrap()), Some("of-a"));
    }

    #[test]
    fn the_owner_changing_meanwhile_stands() {
        let d = abc();
        let seen = d["worn"].clone();
        let owner = wear(&d, "b", By::Owner, &at(1), None).unwrap();
        assert_eq!(wear(&owner, "c", By::Host, &at(1), Some(&seen)), Err(Refused::OwnerFirst));
        let taken_off = off(&d, By::Owner, &at(1), None).unwrap();
        assert_eq!(wear(&taken_off, "c", By::Host, &at(1), Some(&seen)), Err(Refused::OwnerFirst));
        assert!(wear(&owner, "c", By::Host, &at(1), Some(&owner["worn"])).is_ok(), "seen, then its own change");
        assert!(wear(&owner, "c", By::Owner, &at(1), Some(&seen)).is_ok());
    }

    #[test]
    fn what_several_computers_kept() {
        let made = |sha: &str, day: &str| {
            let mut o = outfit("legacy", sha);
            o["made_at"] = json!(day);
            o
        };
        let (d, a) = bring(&Value::Null, CARD, made("a", "2026-12-28"), "of-1", &at(0)).unwrap();
        let d = bring_on(&d, &a, Some("2026-12-29T00:10:00Z"), &at(0)).unwrap();
        assert_eq!((worn(&d), d["worn"]["since"].as_str()), (Some("of-1"), Some("2026-12-29T00:10:00Z")), "since then, not since the move");
        // Drawn the same day, other pictures: kept, not in the place of what is worn; worn earlier, it does not go on.
        let (d, b) = bring(&d, CARD, made("b", "2026-12-28"), "of-2", &at(1)).unwrap();
        assert_eq!((worn(&d), d["outfits"]["of-2"]["replaced"].clone(), find(&d, "legacy").as_deref()), (Some("of-1"), json!(true), Some("of-1")));
        assert_eq!(worn(&bring_on(&d, &b, Some("2026-12-29T00:09:00Z"), &at(1)).unwrap()), Some("of-1"));
        assert_eq!(worn(&bring_on(&d, &b, None, &at(1)).unwrap()), Some("of-1"), "no telling since when");
        // Worn later there: that is what goes on, though moved after.
        let on = bring_on(&d, &b, Some("2026-12-29T10:48:23Z"), &at(1)).unwrap();
        assert_eq!((worn(&on), on["log"][0]["outfit"].clone(), on["log"][0]["to"].clone()), (Some("of-2"), json!("of-1"), json!("2026-12-29T10:48:23Z")));
        // A newer drawing takes the name and not the place.
        let (new, c) = bring(&d, CARD, made("c", "2026-12-30"), "of-3", &at(2)).unwrap();
        assert_eq!((worn(&new), find(&new, "legacy"), new["outfits"]["of-1"]["replaced"].clone()), (Some("of-1"), Some(c), json!(true)));
        // Done again: nothing twice, the replaced one found too.
        assert_eq!(bring(&new, CARD, made("b", "2026-12-28"), "of-4", &at(3)).unwrap(), (new.clone(), "of-2".into()));
        // Taken off later than that: stays off. A clock ahead does not reach past now.
        let bare = off(&d, By::Owner, &at(3), None).unwrap();
        assert_eq!(worn(&bring_on(&bare, "of-2", Some("2026-12-29T10:48:23Z"), &at(4)).unwrap()), None);
        assert_eq!(bring_on(&bare, "of-2", Some("2036-01-01T00:00:00Z"), &at(4)).unwrap()["worn"]["since"], json!(at(4).iso()));
    }

    #[test]
    fn what_is_worn_is_not_taken_out() {
        assert_eq!(rm(&abc(), "a"), Err(Refused::Worn));
        assert_eq!(rm(&abc(), "zzz"), Err(Refused::UnknownOutfit));
        assert_eq!(wear(&Value::Null, "a", By::Owner, &at(0), None), Err(Refused::UnknownOutfit));
    }

    #[test]
    fn sixty_and_no_more() {
        let mut d = Value::Null;
        for n in 0..OUTFITS_MAX {
            d = add(&d, CARD, outfit(&format!("l1-{n}"), &n.to_string()), &format!("of-{n}"), By::Host, &at(0)).unwrap();
        }
        assert_eq!(add(&d, CARD, outfit("x", "x"), "of-x", By::Host, &at(0)), Err(Refused::TooMany));
    }

    #[test]
    fn the_log_stays_short() {
        let mut d = abc();
        for n in 0..30 {
            d = wear(&d, if n % 2 == 0 { "b" } else { "c" }, By::Owner, &at(n), None).unwrap();
        }
        assert_eq!(d["log"].as_array().unwrap().len(), LOG_MAX);
    }
}
