//! Which lessons the Host used (spec 2026-12-13-rapp-host-lesson-used-design): it says so when it ends a terminal it
//! opened (`rapp term end <id> --used 3,4`), one line per end goes to `.rapp-host/used.jsonl`, and `rapp host lessons`
//! counts them. Only the entries of the lessons file headed `## <number>` count; the file is never written here.

use crate::config::{Config, LessonRules};
use crate::store::{append_line, STATE};
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// In `.rapp-host/`.
pub const USED: &str = "used.jsonl";
/// What `--used` takes for none of them.
pub const NONE: &str = "none";

/// One entry of the lessons file: `## <n> <title>`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub n: u32,
    pub title: String,
}

/// The numbered entries of a lessons file, in its order. A heading is `## ` at the start of a line and a number that ends
/// the line, or is followed by white space or one of `.、:：)）-`; what is left after those is the title. The first of two
/// with one number is the one. Nothing inside a code block counts.
pub fn entries(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let Some(rest) = line.strip_prefix("## ") else { continue };
        let rest = rest.trim_start();
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let (num, after) = rest.split_at(digits);
        if !(after.is_empty() || after.starts_with(|c: char| c.is_whitespace() || ".、:：)）-".contains(c))) {
            continue;
        }
        let Ok(n) = num.parse::<u32>() else { continue };
        let title = after.trim_start_matches(|c: char| c.is_whitespace() || ".、:：)）-".contains(c)).trim_end().to_string();
        if !out.iter().any(|e| e.n == n) {
            out.push(Entry { n, title });
        }
    }
    out
}

/// The lessons file of `dir` under `cfg`, if one is named.
pub fn file(dir: &Path, cfg: &Config) -> Option<PathBuf> {
    cfg.file(dir, &cfg.files.lessons)
}

/// The numbered entries of `dir`'s lessons file; none when there is no such file or it cannot be read.
pub fn read_entries(dir: &Path, cfg: &Config) -> Vec<Entry> {
    file(dir, cfg).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| entries(&t)).unwrap_or_default()
}

/// What the Host in `dir` must say when it ends a terminal it opened: the entries it may name. None when it is not asked:
/// no `rapp-host.json` (or one that cannot be read), `lessons.ask` false, no lessons file, or one without numbered entries.
pub fn asked(dir: &Path) -> Option<Vec<Entry>> {
    let cfg = Config::load(dir).ok()?;
    if !cfg.lessons.ask {
        return None;
    }
    Some(read_entries(dir, &cfg)).filter(|e| !e.is_empty())
}

/// `--used` as it was written: `none` (any case) for none, else numbers apart by commas (`,` `，`), `、` or white space.
/// Sorted, each once.
pub fn parse_used(s: &str) -> Result<Vec<u32>, String> {
    const HOW: &str = "--used 后面写用到的经验序号，用逗号分开，比如 --used 3,4；一条也没用到写 --used none";
    if s.trim().eq_ignore_ascii_case(NONE) {
        return Ok(Vec::new());
    }
    let mut out = BTreeSet::new();
    for part in s.split(|c: char| c == ',' || c == '，' || c == '、' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        let n = part.parse::<u32>().ok().filter(|_| part.chars().all(|c| c.is_ascii_digit())).ok_or(HOW)?;
        out.insert(n);
    }
    if out.is_empty() {
        return Err(HOW.into());
    }
    Ok(out.into_iter().collect())
}

/// The numbers of `used` that `entries` has not.
pub fn unknown(used: &[u32], entries: &[Entry]) -> Vec<u32> {
    used.iter().copied().filter(|n| !entries.iter().any(|e| e.n == *n)).collect()
}

/// One end of a terminal, as `used.jsonl` has it (spec §2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub at_ms: i64,
    /// The device's local day.
    pub day: String,
    pub term: String,
    pub name: String,
    pub lessons: Vec<u32>,
    /// The titles as they were, by number.
    pub titles: BTreeMap<String, String>,
}

impl Record {
    /// The line for the end at `at` of the terminal `term` named `name`, which used `used` of `entries`.
    pub fn new<Tz: TimeZone>(at: &DateTime<Tz>, term: &str, name: &str, used: &[u32], entries: &[Entry]) -> Record
    where
        Tz::Offset: std::fmt::Display,
    {
        let titles = used.iter().filter_map(|n| entries.iter().find(|e| e.n == *n)).map(|e| (e.n.to_string(), e.title.clone())).collect();
        Record { at_ms: at.timestamp_millis(), day: at.format("%Y-%m-%d").to_string(), term: term.into(), name: name.into(), lessons: used.to_vec(), titles }
    }
}

pub fn used_path(dir: &Path) -> PathBuf {
    dir.join(STATE).join(USED)
}

/// `r` at the end of `dir`'s `used.jsonl`: only added to, never changed.
pub fn append(dir: &Path, r: &Record) -> Result<(), String> {
    let line = serde_json::to_string(r).map_err(|e| e.to_string())?;
    append_line(&used_path(dir), &line)
}

/// The lines of `dir`'s `used.jsonl`; those that cannot be read are left out.
pub fn load(dir: &Path) -> Vec<Record> {
    let Ok(text) = std::fs::read_to_string(used_path(dir)) else { return Vec::new() };
    text.lines().filter_map(|l| serde_json::from_str::<Record>(l).ok()).filter(|r| day_of(r).is_some()).collect()
}

fn day_of(r: &Record) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&r.day, "%Y-%m-%d").ok()
}

/// One entry as counted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Count {
    pub n: u32,
    pub title: String,
    /// Terminals whose end named it: one per terminal however often it was ended.
    pub uses: usize,
    /// Days of those, each terminal on the day of its first such end.
    pub days: usize,
    /// The day of the last end that named it.
    pub last: Option<String>,
    pub candidate: bool,
    /// Last used more than `demote_days` before today; one never used is not.
    pub stale: bool,
    /// Named in the records, no longer in the file.
    pub gone: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tally {
    pub lessons: Vec<Count>,
    /// Ends recorded, and of those the ones that named none.
    pub ends: usize,
    pub none: usize,
}

/// The entries of the file and those only in `records`, by number, counted under `rules` as of `today` (spec §3).
pub fn tally(records: &[Record], entries: &[Entry], rules: &LessonRules, today: NaiveDate) -> Tally {
    let mut numbers: BTreeSet<u32> = entries.iter().map(|e| e.n).collect();
    numbers.extend(records.iter().flat_map(|r| r.lessons.iter().copied()));
    let lessons = numbers
        .into_iter()
        .map(|n| {
            let with: Vec<&Record> = records.iter().filter(|r| r.lessons.contains(&n)).collect();
            // Each terminal on its first end that named it.
            let mut first: BTreeMap<&str, &Record> = BTreeMap::new();
            for r in &with {
                let e = first.entry(r.term.as_str()).or_insert(r);
                if r.at_ms < e.at_ms {
                    *e = r;
                }
            }
            let days: BTreeSet<&str> = first.values().map(|r| r.day.as_str()).collect();
            let last = with.iter().filter_map(|r| day_of(r)).max();
            let in_file = entries.iter().find(|e| e.n == n);
            let title = match in_file {
                Some(e) => e.title.clone(),
                None => with.iter().max_by_key(|r| r.at_ms).and_then(|r| r.titles.get(&n.to_string()).cloned()).unwrap_or_default(),
            };
            let (uses, days) = (first.len(), days.len());
            Count {
                n,
                title,
                uses,
                days,
                last: last.map(|d| d.format("%Y-%m-%d").to_string()),
                candidate: uses >= rules.uses as usize && days >= rules.days as usize,
                stale: last.is_some_and(|d| (today - d).num_days() > i64::from(rules.demote_days)),
                gone: in_file.is_none(),
            }
        })
        .collect();
    Tally { lessons, ends: records.len(), none: records.iter().filter(|r| r.lessons.is_empty()).count() }
}

/// `rapp host lessons` for `dir` as of `today`: the config must be there.
pub fn report(dir: &Path, today: NaiveDate) -> Result<(Tally, LessonRules), String> {
    let cfg = Config::load(dir)?;
    Ok((tally(&load(dir), &read_entries(dir, &cfg), &cfg.lessons, today), cfg.lessons))
}

/// Today on this device.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// The text of `rapp host lessons`: one line per entry, then the ends.
pub fn text(t: &Tally) -> String {
    let mut out = String::new();
    for c in &t.lessons {
        let gone = if c.gone { "（文件里没有了）" } else { "" };
        let title = crate::chars(&c.title.chars().map(|ch| if ch.is_control() { ' ' } else { ch }).collect::<String>(), 80);
        out += &format!("{} {gone}{title}：用到 {} 次", c.n, c.uses);
        if let Some(last) = &c.last {
            out += &format!("，{} 个日子，最后 {last}", c.days);
        }
        if c.candidate {
            out += "，够候选";
        }
        if c.stale {
            out += "，久没用到";
        }
        out += "\n";
    }
    if t.lessons.is_empty() {
        out += "经验文件里没有带序号的条目（## <序号> <题>），也还没有记录\n";
    }
    out += &format!("一共收了 {} 次活，{} 次报了「没有」\n", t.ends, t.none);
    out
}

/// What the Host is told when `--used` is missing or names what is not there: how to write it, and the entries.
pub fn list_line(entries: &[Entry]) -> String {
    entries.iter().map(|e| format!("{} {}", e.n, crate::chars(&e.title, 40))).collect::<Vec<_>>().join("；")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    const FILE: &str = "# 经验\n\n## 3 小弟一直在用 Sonnet\n原因……\n## 4. 测试全过就收了\n### 5 不算\n## 3D 打印不算\n\
                        ```\n## 6 代码块里不算\n```\n## 7：冒号\n## 3 重复的不算\n##8 没空格不算\n## 9\n";

    fn e(n: u32, t: &str) -> Entry {
        Entry { n, title: t.into() }
    }

    #[test]
    fn numbered_entries() {
        assert_eq!(entries(FILE), [e(3, "小弟一直在用 Sonnet"), e(4, "测试全过就收了"), e(7, "冒号"), e(9, "")]);
        let template = include_str!("../../../integrations/host/docs/LESSONS.md");
        assert!(entries(template).is_empty(), "the default template has none");
    }

    #[test]
    fn used_is_parsed() {
        assert_eq!(parse_used("none"), Ok(vec![]));
        assert_eq!(parse_used("NONE"), Ok(vec![]));
        assert_eq!(parse_used("4,3"), Ok(vec![3, 4]));
        assert_eq!(parse_used("3，4、5 6,3"), Ok(vec![3, 4, 5, 6]));
        for bad in ["", ",", "a", "3,x", "-1", "+3", "3.5", "99999999999"] {
            assert!(parse_used(bad).is_err(), "{bad}");
        }
        assert_eq!(unknown(&[3, 99, 4], &entries(FILE)), [99]);
    }

    fn rec(term: &str, day: &str, lessons: &[u32]) -> Record {
        let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
        let at = Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap()).unwrap();
        Record::new(&at, term, "w", lessons, &entries(FILE))
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn count(t: &Tally, n: u32) -> &Count {
        t.lessons.iter().find(|c| c.n == n).unwrap()
    }

    #[test]
    fn a_record_has_the_titles_of_then() {
        let r = rec("term:pty:a", "2026-12-13", &[3, 4]);
        assert_eq!((r.day.as_str(), r.lessons.clone()), ("2026-12-13", vec![3, 4]));
        assert_eq!(r.titles, BTreeMap::from([("3".into(), "小弟一直在用 Sonnet".into()), ("4".into(), "测试全过就收了".into())]));
        let v = serde_json::to_value(&r).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["at_ms", "day", "lessons", "name", "term", "titles"]);
    }

    #[test]
    fn three_terminals_over_two_days_is_a_candidate() {
        let rules = LessonRules::default();
        let rs = [rec("a", "2026-12-12", &[3]), rec("b", "2026-12-13", &[3, 4]), rec("c", "2026-12-13", &[3]), rec("d", "2026-12-13", &[])];
        let t = tally(&rs, &entries(FILE), &rules, day("2026-12-13"));
        let c = count(&t, 3);
        assert_eq!((c.uses, c.days, c.last.as_deref(), c.candidate, c.stale, c.gone), (3, 2, Some("2026-12-13"), true, false, false));
        assert!(!count(&t, 4).candidate);
        assert_eq!((t.ends, t.none), (4, 1));
        // Never used: listed, not stale.
        let c = count(&t, 7);
        assert_eq!((c.uses, c.days, c.last.clone(), c.candidate, c.stale), (0, 0, None, false, false));
    }

    #[test]
    fn one_terminal_three_times_counts_once() {
        let rs = [rec("a", "2026-12-11", &[3]), rec("a", "2026-12-12", &[3]), rec("a", "2026-12-13", &[3])];
        let t = tally(&rs, &entries(FILE), &LessonRules::default(), day("2026-12-13"));
        let c = count(&t, 3);
        // Its first end's day only.
        assert_eq!((c.uses, c.days, c.candidate, c.last.as_deref()), (1, 1, false, Some("2026-12-13")));
    }

    #[test]
    fn three_terminals_on_one_day_are_not_enough() {
        let rs = [rec("a", "2026-12-13", &[3]), rec("b", "2026-12-13", &[3]), rec("c", "2026-12-13", &[3])];
        let c = tally(&rs, &entries(FILE), &LessonRules::default(), day("2026-12-13")).lessons[0].clone();
        assert_eq!((c.n, c.uses, c.days, c.candidate), (3, 3, 1, false));
        // The rules are the config's.
        let loose = LessonRules { days: 1, ..LessonRules::default() };
        assert!(tally(&rs, &entries(FILE), &loose, day("2026-12-13")).lessons[0].candidate);
    }

    #[test]
    fn last_used_91_days_ago_is_stale() {
        let today = day("2026-12-13");
        let at = |n: i64| (today - Duration::days(n)).format("%Y-%m-%d").to_string();
        let rs = [rec("a", &at(91), &[3]), rec("b", &at(90), &[4])];
        let t = tally(&rs, &entries(FILE), &LessonRules::default(), today);
        assert!(count(&t, 3).stale);
        assert!(!count(&t, 4).stale, "90 days is not more than 90");
    }

    #[test]
    fn a_number_no_longer_in_the_file_keeps_its_last_title() {
        let mut old = rec("a", "2026-12-01", &[12]);
        old.titles.insert("12".into(), "旧题".into());
        let mut newer = rec("b", "2026-12-02", &[12]);
        newer.titles.insert("12".into(), "新一点的题".into());
        let t = tally(&[newer, old], &entries(FILE), &LessonRules::default(), day("2026-12-13"));
        let c = count(&t, 12);
        assert_eq!((c.title.as_str(), c.gone, c.uses), ("新一点的题", true, 2));
        let shown = text(&t);
        assert!(shown.contains("12 （文件里没有了）新一点的题：用到 2 次，2 个日子，最后 2026-12-02"), "{shown}");
        assert!(shown.contains("7 冒号：用到 0 次\n"), "{shown}");
        assert!(shown.ends_with("一共收了 2 次活，0 次报了「没有」\n"), "{shown}");
    }

    #[test]
    fn appended_lines_are_read_back_and_bad_ones_skipped() {
        let t = tempfile::tempdir().unwrap();
        let a = rec("a", "2026-12-13", &[3]);
        append(t.path(), &a).unwrap();
        std::fs::OpenOptions::new().append(true).open(used_path(t.path())).and_then(|mut f| std::io::Write::write_all(&mut f, b"{bad\n")).unwrap();
        append(t.path(), &rec("b", "2026-12-13", &[])).unwrap();
        let got = load(t.path());
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], a);
        assert!(used_path(t.path()).ends_with(".rapp-host/used.jsonl"));
    }

    #[test]
    fn asked_only_with_numbered_entries_and_ask_on() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        assert_eq!(asked(d), None, "not a Host directory");
        std::fs::write(d.join(crate::config::FILE), "{}").unwrap();
        assert_eq!(asked(d), None, "no lessons file");
        std::fs::write(d.join("LESSONS.md"), include_str!("../../../integrations/host/docs/LESSONS.md")).unwrap();
        assert_eq!(asked(d), None, "the default template");
        std::fs::write(d.join("LESSONS.md"), FILE).unwrap();
        assert_eq!(asked(d).map(|e| e.len()), Some(4));
        std::fs::write(d.join(crate::config::FILE), r#"{"lessons": {"ask": false}}"#).unwrap();
        assert_eq!(asked(d), None, "ask is false");
        std::fs::write(d.join(crate::config::FILE), r#"{"files": {"lessons": null}}"#).unwrap();
        assert_eq!(asked(d), None, "no lessons file named");
        // The old name, as for the other files.
        std::fs::remove_file(d.join("LESSONS.md")).unwrap();
        std::fs::write(d.join(crate::config::FILE), "{}").unwrap();
        std::fs::write(d.join("经验.md"), FILE).unwrap();
        assert_eq!(asked(d).map(|e| e.len()), Some(4));
    }
}
