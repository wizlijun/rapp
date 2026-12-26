//! The Host's profile in numbers (spec 2026-12-10-rapp-host-profile-p1 §4.5, §4.6): build works the JSON out of the
//! config and the ledger files; text lays it out for rapp host profile. Today and now are the caller's.

use crate::config::Config;
use crate::ledger::{self, Back, DayRow, Gap, Why};
use crate::{decide, profile, soul};
use chrono::{Local, NaiveDate, TimeZone};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const RECENT: usize = 14;
/// Days on each side of the last soul change that the profile compares (soul matrix spec §7).
const SOUL_WEEK: i64 = 7;

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}

/// Percent up of a set of rows: up / (up + service + term); off is not in it. None when nothing was counted.
fn up_pct<'a>(rows: impl Iterator<Item = &'a DayRow>) -> Option<u64> {
    let (mut up, mut down) = (0u64, 0u64);
    for r in rows {
        let Some(u) = r.up_min else { continue };
        let d = r.down_min.clone().unwrap_or_default();
        up += u;
        down += d.service + d.term;
    }
    (up + down > 0).then(|| (up as f64 * 100.0 / (up + down) as f64).round() as u64)
}

fn sum_f(rows: &[&DayRow], f: impl Fn(&DayRow) -> Option<f64>) -> Option<f64> {
    let v: Vec<f64> = rows.iter().filter_map(|r| f(r)).collect();
    (!v.is_empty()).then(|| v.iter().sum())
}

/// The numbers of the days from `from` to `to`.
fn tense(all: &[(NaiveDate, &DayRow)], gaps: &[Gap], from: NaiveDate, to: NaiveDate) -> Value {
    let rows: Vec<&DayRow> = all.iter().filter(|(d, _)| *d >= from && *d <= to).map(|(_, r)| *r).collect();
    let (a, b) = (ledger::day_start(from), ledger::day_end(to));
    let mine: Vec<&Gap> = gaps.iter().filter(|g| g.why == Why::Term && g.from >= a && g.from < b).collect();
    let sum_u = |f: fn(&DayRow) -> Option<u64>| {
        let v: Vec<u64> = rows.iter().filter_map(|r| f(r)).collect();
        (!v.is_empty()).then(|| v.iter().sum::<u64>())
    };
    let (work, busy) = (sum_u(|r| r.work_min), sum_u(|r| r.busy_min));
    let own: u64 = rows.iter().filter(|r| r.work_min.is_some()).filter_map(|r| r.self_min).sum();
    let usd = sum_f(&rows, |r| r.usd);
    let fee = sum_f(&rows, |r| r.fee_usd);
    let device = sum_f(&rows, |r| r.device_usd);
    let over = |x: Option<f64>| match (x, fee) {
        (Some(x), Some(f)) if f > 0.0 => Some(round(x / f, 1)),
        _ => None,
    };
    json!({
        "days": rows.iter().filter(|r| r.up_min.unwrap_or(0) > 0).count(),
        "up_pct": up_pct(rows.iter().copied()),
        "drops": mine.len(),
        "drops_back": mine.iter().filter(|g| g.back == Some(Back::Rapp)).count(),
        "work_min": work,
        "busy_min": busy,
        "sent_pct": work.filter(|w| *w > 0).map(|w| (w.saturating_sub(own) as f64 * 100.0 / w as f64).round() as u64),
        "usd": usd.map(|x| round(x, 2)),
        "partial": rows.iter().any(|r| r.partial),
        "fee_usd": fee.map(|x| round(x, 2)),
        "fill": over(usd),
        "device_fill": over(device),
    })
}

/// The profile of the Host in `dir` as of `now` (`today` is its local date). `fallback_name` is the name when the
/// profile has none. Err is `config::NO_CONFIG` when there is no rapp-host.json.
pub fn build(dir: &Path, today: NaiveDate, now: u64, fallback_name: &str) -> Result<Value, String> {
    let cfg = Config::load(dir)?;
    let p = cfg.profile.clone().unwrap_or_default();
    let rows = ledger::days(dir);
    let gaps = ledger::gaps(dir);
    let dated: Vec<(NaiveDate, &DayRow)> =
        rows.iter().filter_map(|r| NaiveDate::parse_from_str(&r.date, "%Y-%m-%d").ok().map(|d| (d, r))).collect();

    let version = match (p.versions.last(), p.since) {
        (Some(v), _) => Some(json!({"n": p.versions.len(), "since": v.since.to_string(), "note": v.note})),
        (None, Some(s)) => Some(json!({"n": 1, "since": s.to_string(), "note": null})),
        _ => None,
    };
    let (avatar, avatar_problem) = match profile::avatar(dir, &p) {
        Ok(Some(a)) => (json!({"tag": a.tag, "mime": a.mime}), Value::Null),
        Ok(None) => (Value::Null, Value::Null),
        Err(e) => (Value::Null, json!(e)),
    };
    let souls = soul::changes(dir);
    let mut newest: Vec<&(NaiveDate, &DayRow)> = dated.iter().collect();
    newest.sort_by_key(|a| std::cmp::Reverse(a.0));
    let recent: Vec<Value> = newest
        .iter()
        .take(RECENT)
        .map(|(d, r)| {
            let mut v = json!({"date": d.to_string(), "up_pct": up_pct(std::iter::once(*r)), "work_min": r.work_min, "usd": r.usd});
            if let Some(w) = soul_of_day(&souls, *d) {
                v["soul"] = json!(w);
            }
            v
        })
        .collect();
    let soul_last = souls.last().map(|c| json!({"date": c.at.date().to_string(), "words": soul::words(&c.from, &c.to)}));
    let soul_compare = souls.last().map(|c| {
        let asks: Vec<NaiveDate> = cfg
            .file(dir, &cfg.files.decide)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| decide::parse(&t).iter().filter_map(|i| i.text.get(..10).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())).collect())
            .unwrap_or_default();
        let at = c.at.date();
        let done = ((today - at).num_days() - 1).clamp(0, SOUL_WEEK);
        json!({
            "date": at.to_string(),
            "missing": SOUL_WEEK - done,
            "before": soul_window(&dated, &asks, at - chrono::Days::new(SOUL_WEEK as u64), at - chrono::Days::new(1)),
            "after": soul_window(&dated, &asks, at + chrono::Days::new(1), at + chrono::Days::new(done as u64)),
        })
    });

    Ok(json!({
        "name": p.name.clone().unwrap_or_else(|| rapp_net::name::one_line(fallback_name)),
        "named": p.name.is_some(),
        "call": p.call,
        "since": p.since.map(|s| s.to_string()),
        "day": p.since.map(|s| (today - s).num_days() + 1),
        "version": version,
        "avatar": avatar,
        "avatar_problem": avatar_problem,
        "ledger": !rows.is_empty(),
        "at": now,
        "today": tense(&dated, &gaps, today, today),
        "period": p.period_from().map(|f| tense(&dated, &gaps, f, today)),
        "total": p.since.map(|s| tense(&dated, &gaps, s, today)),
        "recent": recent,
        "soul_last": soul_last,
        "soul_compare": soul_compare,
    }))
}

/// What the soul changes of `day` came to, from the first level to the last (「话少 2→4」); none when nothing changed.
fn soul_of_day(changes: &[soul::Change], day: NaiveDate) -> Option<String> {
    let (mut from, mut to) = (BTreeMap::new(), soul::Levels::new());
    for c in changes.iter().filter(|c| c.at.date() == day) {
        for (k, n) in &c.to {
            from.entry(k.clone()).or_insert_with(|| c.from.get(k).copied().flatten());
            to.insert(k.clone(), *n);
        }
    }
    to.retain(|k, n| from.get(k) != Some(&Some(*n)));
    (!to.is_empty()).then(|| soul::words(&from, &to))
}

/// The days from `from` to `to`: how many have a row, the average hours worked a day, the fill, and the asks dated in it.
fn soul_window(all: &[(NaiveDate, &DayRow)], asks: &[NaiveDate], from: NaiveDate, to: NaiveDate) -> Value {
    let rows: Vec<&DayRow> = all.iter().filter(|(d, _)| *d >= from && *d <= to).map(|(_, r)| *r).collect();
    let work: Vec<u64> = rows.iter().filter_map(|r| r.work_min).collect();
    let fill = match (sum_f(&rows, |r| r.usd), sum_f(&rows, |r| r.fee_usd)) {
        (Some(u), Some(f)) if f > 0.0 => Some(round(u / f, 1)),
        _ => None,
    };
    json!({
        "days": rows.len(),
        "work_h": (!work.is_empty()).then(|| round(work.iter().sum::<u64>() as f64 / work.len() as f64 / 60.0, 1)),
        "fill": fill,
        "asks": asks.iter().filter(|d| **d >= from && **d <= to).count(),
    })
}

/// Width of `s` on a terminal: Chinese characters take two columns.
fn width(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() || c == '≈' || c == '·' || c == '—' { 1 } else { 2 }).sum()
}

fn pad(s: &str, w: usize) -> String {
    format!("{s}{}", " ".repeat(w.saturating_sub(width(s))))
}

/// Under 100 dollars one decimal, from 100 whole dollars.
fn money(x: f64) -> String {
    if x >= 100.0 {
        format!("{x:.0}")
    } else {
        format!("{x:.1}")
    }
}

fn hours(min: &Value) -> String {
    min.as_f64().map_or("—".into(), |m| format!("{:.1}h", m / 60.0))
}

fn times(x: &Value) -> String {
    x.as_f64().map_or("—".into(), |f| format!("{f:.1} 倍"))
}

fn pct(x: &Value) -> Option<String> {
    x.as_u64().map(|p| format!("{p}%"))
}

fn dollars(x: &Value, mark: &str) -> String {
    x.as_f64().map_or("—".into(), |f| format!("{mark}\u{24}{}", money(f)))
}

/// One cell of the table: what the row `key` shows for the tense `t`; `today` is the first column.
fn cell(key: &str, t: &Value, today: bool) -> String {
    match key {
        "出勤" if today => pct(&t["up_pct"]).map_or("—".into(), |p| format!("在岗 {p}")),
        "出勤" => format!("{} 天 {}", t["days"], pct(&t["up_pct"]).unwrap_or("—".into())),
        "掉线" => match t["drops"].as_u64().unwrap_or(0) {
            0 => "0".into(),
            n => format!("{n}（自己回来 {}）", t["drops_back"]),
        },
        "工时" => hours(&t["work_min"]),
        "忙碌时长" => hours(&t["busy_min"]),
        "派出去的" => pct(&t["sent_pct"]).unwrap_or("—".into()),
        "工作量" => dollars(&t["usd"], "≈"),
        "工资" => dollars(&t["fee_usd"], ""),
        "用满率" => times(&t["fill"]),
        _ => times(&t["device_fill"]),
    }
}

/// The JSON of build as the text of rapp host profile.
pub fn text(v: &Value) -> String {
    let mut head = v["name"].as_str().unwrap_or("").to_string();
    match v["since"].as_str() {
        Some(s) => {
            head += &format!("    入职 {s} · 第 {} 天", v["day"]);
            if let Some(n) = v["version"]["n"].as_u64() {
                head += &format!(" · 第 {n} 版");
                if let (Some(since), Some(note)) = (v["version"]["since"].as_str(), v["version"]["note"].as_str()) {
                    head += &format!("（{since} 起：{note}）");
                }
            }
        }
        None => head += "    入职日没写",
    }
    let call = v["call"].as_str().unwrap_or("东家");
    let mut out = format!("{head}\n称呼东家：{call}\n");
    if let (Some(d), Some(w)) = (v["soul_last"]["date"].as_str(), v["soul_last"]["words"].as_str()) {
        out += &format!("灵魂上次改：{}，{w}\n", d.get(5..).unwrap_or(d));
    }
    if v["ledger"] != json!(true) {
        return out + "\n还没有日账\n";
    }
    let cols: Vec<(&str, &Value)> = [("今天", &v["today"]), ("这一期", &v["period"]), ("累计", &v["total"])]
        .into_iter()
        .filter(|(_, t)| !t.is_null())
        .collect();
    let (lw, cw) = (14, 16);
    out += "\n";
    out += &pad("", lw);
    for (name, _) in &cols {
        out += &pad(name, cw);
    }
    out = out.trim_end().to_string() + "\n";
    for key in ["出勤", "掉线", "工时", "忙碌时长", "派出去的", "工作量", "工资", "用满率", "整台设备"] {
        out += &pad(key, lw);
        for (i, (_, t)) in cols.iter().enumerate() {
            out += &pad(&cell(key, t, i == 0), cw);
        }
        out = out.trim_end().to_string() + "\n";
    }
    let hhmm = v["at"].as_i64().and_then(|a| Local.timestamp_opt(a, 0).earliest()).map_or("--:--".into(), |t| t.format("%H:%M").to_string());
    out + &format!("\n数算到 {hhmm}。工资是这台设备订阅的全部月费，没有按 Host 和你拆。\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn at(day: &str, h: u32, m: u32) -> u64 {
        let n = date(day).and_hms_opt(h, m, 0).unwrap();
        Local.from_local_datetime(&n).earliest().unwrap().timestamp() as u64
    }

    fn config(dir: &Path, json: &str) {
        std::fs::write(dir.join("rapp-host.json"), json).unwrap();
    }

    fn put(dir: &Path, name: &str, rows: &[Value]) {
        let p: PathBuf = dir.join(".rapp-host").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(p, text).unwrap();
    }

    const PROFILE: &str = r#"{"profile":{"name":"Taichi Mori","since":"2026-12-04","versions":[
        {"since":"2026-12-04","note":"Claude Code，Opus 5.5"},{"since":"2026-12-07","note":"换成 Fable 5.2"}]}}"#;

    /// name-line: `rapp host profile` shows an old file's name with a line break in it on one line, and leaves the file.
    #[test]
    fn a_name_with_a_line_break_is_shown_on_one_line() {
        let t = tempfile::tempdir().unwrap();
        let file = "{\"profile\":{\"name\":\"小三\u{2028}xi 小加\",\"since\":\"2026-12-04\"}}";
        config(t.path(), file);
        let v = build(t.path(), date("2026-12-10"), at("2026-12-10", 9, 0), "host").unwrap();
        assert_eq!(v["name"], "小三 xi 小加");
        let shown = text(&v);
        assert!(shown.starts_with("小三 xi 小加    入职") && !shown.contains('\u{2028}'), "{shown}");
        assert!(!v.to_string().contains('\u{2028}'));
        assert_eq!(std::fs::read_to_string(t.path().join("rapp-host.json")).unwrap(), file);
        // No name of its own: the stand-in's, on one line too.
        config(t.path(), "{}");
        assert_eq!(build(t.path(), date("2026-12-10"), at("2026-12-10", 9, 0), "a\nb").unwrap()["name"], "a b");
    }

    fn full_row(day: &str) -> Value {
        json!({"date": day, "work_min": 60, "busy_min": 30, "self_min": 20, "tasks": 2, "usd": 10.0, "fee_usd": 2.0,
               "device_usd": 14.0, "up_min": 1000, "down_min": {"service": 0, "term": 10, "off": 0}, "at": at(day, 23, 59)})
    }

    #[test]
    fn tenses_add_up() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        let rows: Vec<Value> = (4..=10).map(|d| full_row(&format!("2026-12-{d:02}"))).collect();
        put(t.path(), "days.jsonl", &rows);
        let v = build(t.path(), date("2026-12-10"), at("2026-12-10", 10, 15), "host").unwrap();
        assert_eq!(v["day"], 7);
        assert_eq!(v["version"]["n"], 2);
        assert_eq!(v["version"]["note"], "换成 Fable 5.2");
        assert_eq!(v["period"]["days"], 4);
        assert_eq!(v["total"]["work_min"], 420);
        assert_eq!(v["total"]["days"], 7);
        assert_eq!(v["today"]["sent_pct"], 67);
        assert_eq!(v["recent"].as_array().unwrap().len(), 7);
        assert_eq!(v["recent"][0]["date"], "2026-12-10");
        // Up 90, service 5, term 5, off 100: off is not counted.
        let mut r = full_row("2026-12-10");
        r["up_min"] = json!(90);
        r["down_min"] = json!({"service": 5, "term": 5, "off": 100});
        put(t.path(), "days.jsonl", &[r]);
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert_eq!(v["today"]["up_pct"], 90);
    }

    #[test]
    fn summary_has_call() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), r#"{"profile":{"call":"峻哥"}}"#);
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert_eq!(v["call"], "峻哥");
        assert!(text(&v).contains("称呼东家：峻哥"));
        config(t.path(), "{}");
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert!(v["call"].is_null());
        assert!(text(&v).contains("称呼东家：东家"));
    }

    #[test]
    fn soul_changes_in_profile() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        let mut rows: Vec<Value> = (1..=10).map(|d| full_row(&format!("2026-12-{d:02}"))).collect();
        rows[7]["work_min"] = json!(120);
        put(t.path(), "days.jsonl", &rows);
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert!(v["soul_last"].is_null() && v["soul_compare"].is_null(), "{v}");
        assert!(!text(&v).contains("灵魂"));
        put(t.path(), "soul.jsonl", &[
            json!({"at": "2026-12-06 09:00", "from": {"brevity": 2}, "to": {"brevity": 3}}),
            json!({"at": "2026-12-06 18:00", "from": {"brevity": 3}, "to": {"brevity": 4}}),
        ]);
        std::fs::write(t.path().join("ASK.md"), "- [ ] 2026-12-01 a\n- [x] 2026-12-05 b 答复：好\n- [ ] 2026-12-07 c\n- [ ] 没日期\n").unwrap();
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        let day = |d: &str| v["recent"].as_array().unwrap().iter().find(|r| r["date"] == d).unwrap().clone();
        assert_eq!(day("2026-12-06")["soul"], "话少 2→4", "{v}");
        assert!(day("2026-12-07")["soul"].is_null());
        assert_eq!(v["soul_last"], json!({"date": "2026-12-06", "words": "话少 3→4"}));
        assert_eq!(
            v["soul_compare"],
            json!({"date": "2026-12-06", "missing": 4,
                   "before": {"days": 5, "work_h": 1.0, "fill": 5.0, "asks": 2},
                   "after": {"days": 3, "work_h": 1.3, "fill": 5.0, "asks": 1}})
        );
        assert!(text(&v).contains("\n灵魂上次改：12-06，话少 3→4\n"), "{}", text(&v));
        // A week after, nothing is missing; the day of the change is in neither week.
        let v = build(t.path(), date("2026-12-20"), 0, "host").unwrap();
        assert_eq!((&v["soul_compare"]["missing"], &v["soul_compare"]["after"]["days"]), (&json!(0), &json!(4)));
    }

    #[test]
    fn recent_is_14_newest_first() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), "{}");
        let rows: Vec<Value> = (1..=20).map(|d| full_row(&format!("2026-11-{d:02}"))).collect();
        put(t.path(), "days.jsonl", &rows);
        let v = build(t.path(), date("2026-11-20"), 0, "host").unwrap();
        let r = v["recent"].as_array().unwrap();
        assert_eq!((r.len(), r[0]["date"].clone(), r[13]["date"].clone()), (14, json!("2026-11-20"), json!("2026-11-07")));
    }

    #[test]
    fn drops_count_term_gaps_in_range() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        put(t.path(), "days.jsonl", &[full_row("2026-12-10")]);
        let gap = |from: u64, why: &str, back: Option<&str>| json!({"from": from, "to": from + 600, "why": why, "back": back});
        put(t.path(), "attendance.jsonl", &[
            gap(at("2026-12-05", 9, 0), "term", Some("rapp")),
            gap(at("2026-12-10", 9, 0), "term", Some("rapp")),
            gap(at("2026-12-10", 11, 0), "term", Some("start")),
            gap(at("2026-12-10", 12, 0), "off", None),
        ]);
        let v = build(t.path(), date("2026-12-10"), at("2026-12-10", 13, 0), "host").unwrap();
        assert_eq!((v["today"]["drops"].clone(), v["today"]["drops_back"].clone()), (json!(2), json!(1)));
        assert_eq!(v["period"]["drops"], 2);
        assert_eq!(v["total"]["drops"], 3);
    }

    #[test]
    fn fill_is_usd_over_fee() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        let mut r = full_row("2026-12-10");
        r["usd"] = json!(41.3);
        r["fee_usd"] = json!(6.45);
        r["device_usd"] = json!(58.0);
        put(t.path(), "days.jsonl", &[r]);
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert_eq!(v["today"]["fill"], 6.4);
        assert_eq!(v["today"]["device_fill"], 9.0);
        assert_eq!(v["today"]["fee_usd"], 6.45);
    }

    #[test]
    fn no_work_numbers_show_dash() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        put(t.path(), "days.jsonl", &[json!({"date": "2026-12-10", "up_min": 600, "at": 5})]);
        let v = build(t.path(), date("2026-12-10"), at("2026-12-10", 10, 15), "host").unwrap();
        for k in ["usd", "fill", "sent_pct", "fee_usd"] {
            assert!(v["today"][k].is_null(), "{k}");
        }
        let s = text(&v);
        let line = |k: &str| s.lines().find(|l| l.starts_with(k)).unwrap().to_string();
        assert!(line("工作量").contains('—') && line("用满率").contains('—') && line("派出去的").contains('—'), "{s}");
        assert!(line("工时").contains('—') && line("忙碌时长").contains('—'), "{s}");
        assert!(v["today"]["work_min"].is_null() && v["today"]["busy_min"].is_null());
        assert!(line("掉线").trim_end().ends_with('0'), "{s}");
    }

    #[test]
    fn no_profile_uses_fallback_name() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), "{}");
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert_eq!(v["name"], "host");
        assert_eq!(v["named"], false);
        assert!(v["total"].is_null() && v["day"].is_null() && v["period"].is_null());
        assert!(text(&v).contains("入职日没写"));
    }

    #[test]
    fn no_config_is_an_error() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(build(t.path(), date("2026-12-10"), 0, "host").err().as_deref(), Some(crate::config::NO_CONFIG));
    }

    #[test]
    fn no_ledger_says_so() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        let v = build(t.path(), date("2026-12-10"), 0, "host").unwrap();
        assert_eq!(v["ledger"], false);
        let s = text(&v);
        assert!(s.contains("还没有日账") && s.contains("Taichi Mori"), "{s}");
    }

    #[test]
    fn text_matches_spec_layout() {
        let t = tempfile::tempdir().unwrap();
        config(t.path(), PROFILE);
        let mut rows: Vec<Value> = (4..=9).map(|d| full_row(&format!("2026-12-{d:02}"))).collect();
        let mut today = full_row("2026-12-10");
        today["usd"] = json!(41.3);
        today["fee_usd"] = json!(6.45);
        today["device_usd"] = json!(58.0);
        today["down_min"] = json!({"service": 0, "term": 0, "off": 0});
        rows.push(today);
        put(t.path(), "days.jsonl", &rows);
        let v = build(t.path(), date("2026-12-10"), at("2026-12-10", 10, 15), "host").unwrap();
        let s = text(&v);
        let words = |l: &str| l.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert!(s.lines().next().unwrap().starts_with("Taichi Mori    入职 2026-12-04 · 第 7 天 · 第 2 版（2026-12-07 起：换成 Fable 5.2）"), "{s}");
        assert_eq!(words(s.lines().nth(3).unwrap()), ["今天", "这一期", "累计"], "{s}");
        assert!(s.contains("派出去的") && s.contains("整台设备"), "{s}");
        assert_eq!(s.lines().last().unwrap(), "数算到 10:15。工资是这台设备订阅的全部月费，没有按 Host 和你拆。");
        let line = |k: &str| words(s.lines().find(|l| l.starts_with(k)).unwrap());
        assert_eq!(line("出勤")[1..3], ["在岗", "100%"], "{s}");
        assert_eq!(line("工作量")[1], "≈\u{24}41.3");
        assert_eq!(line("工资")[1], "\u{24}6.5");
        assert_eq!(line("用满率")[1..3], ["6.4", "倍"]);
        assert_eq!(line("工作量")[3], "≈\u{24}101");
        assert_eq!(line("工时")[1], "1.0h");
        // 100 and over are whole dollars.
        assert_eq!(money(182.0), "182");
        assert_eq!(money(25.84), "25.8");
    }
}
