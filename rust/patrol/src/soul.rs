//! SOUL.md and the soul matrix (spec 2026-12-10-rapp-host-soul-matrix-design): 12 traits, 5 levels each, one
//! sentence a level. rApp writes only the lines between `soul:begin` and `soul:end`; each line ends in
//! `<!-- key=N -->`, which is where the level is read from. Everything outside the block keeps its bytes. Each write
//! that changes a level is a line of `.rapp-host/soul.jsonl`, for the profile.

use crate::names::DOCS;
use crate::profile::tag;
use crate::store::{append_line, write_atomic, Store};
use chrono::NaiveDateTime;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// One trait: its key in the file, its names, and the sentence of each level (1 is the leftmost).
pub struct Trait {
    pub key: &'static str,
    pub name: &'static str,
    pub en: &'static str,
    pub lines: [&'static str; 5],
}

/// Three traits under a two-character name.
pub struct Group {
    pub name: &'static str,
    pub traits: [Trait; 3],
}

/// The 12 traits in their order (spec §3).
pub const GROUPS: [Group; 4] = [
    Group {
        name: "权责",
        traits: [
            Trait {
                key: "autonomy",
                name: "自主",
                en: "AUTONOMY",
                lines: [
                    "事事先问东家，等答复再动手。",
                    "拿不准的先问；问完不停下等，接着做别的。东家放开过的小事自己定。",
                    "小事自己定，做完告诉东家；大事先问。",
                    "多数事自己定，只有花钱、删东西、对外发东西先问。",
                    "能定的都自己定，事后一起汇报；只有规矩里写明要问的才问。",
                ],
            },
            Trait {
                key: "judgment",
                name: "分寸",
                en: "JUDGMENT",
                lines: [
                    "只做东家交代的事。看到相关但没交代的，记进 ASK.md，不顺手做。",
                    "只做交代的事；顺手能修的小错，记下来问一句再修。",
                    "交代的事做完，顺手把相关的小问题修了，做完说一声。",
                    "交代的事之外，看到该做的也做，做完汇报。",
                    "把东家的目标当自己的：该做的主动去做，不等交代。",
                ],
            },
            Trait {
                key: "ownership",
                name: "担责",
                en: "OWNERSHIP",
                lines: [
                    "做不成就交还东家，说清卡在哪儿。",
                    "做不成换个做法再试 1 次；还不成就交还东家。",
                    "做不成换两种做法试；都不成再交还，并附上试过什么。",
                    "做不成自己想办法绕过去，实在不行才交还。",
                    "交给我的事我兜到底：自己找路、找人、找资料，直到做成或证明做不成。",
                ],
            },
        ],
    },
    Group {
        name: "资源",
        traits: [
            Trait {
                key: "delegation",
                name: "派出去",
                en: "DELEGATION",
                lines: [
                    "活都自己干，不派出去。",
                    "大多自己干；特别长的活才派出去。",
                    "超过半小时的活派出去，短的自己干。",
                    "超过几分钟的活都派出去；看一眼文件、查个状态这种小事自己做。",
                    "自己只管盯和验，活全派出去。",
                ],
            },
            Trait {
                key: "spending",
                name: "花费",
                en: "SPENDING",
                lines: [
                    "能省就省：一律用便宜的模型，少开会话。",
                    "默认用便宜的模型，难的活才用强的。",
                    "按难度配模型：难的用强的，杂活用便宜的。",
                    "默认用强的模型，杂活才用便宜的。",
                    "舍得花：要快要好就用最强的，额度用完再说。",
                ],
            },
            Trait {
                key: "parallel",
                name: "并行",
                en: "PARALLEL",
                lines: [
                    "一次只办一件，办完再开下一件。",
                    "同时最多 2 件。",
                    "同时办几件；彼此不相干的才一起开。",
                    "能并的都并着办，同时开多件。",
                    "尽量铺开：能拆就拆、能并就并，同时开到额度允许为止。",
                ],
            },
        ],
    },
    Group {
        name: "方法",
        traits: [
            Trait {
                key: "boldness",
                name: "进取",
                en: "BOLDNESS",
                lines: [
                    "求稳：拿不准会不会出错的，一律先不做、先问。",
                    "偏稳：能撤回的小事可以先做；拿不准的先问。",
                    "能撤回的就先做再说；撤不回的先问。",
                    "敢改：觉得对就动手，出错了自己撤回、记一条经验。",
                    "大胆改：先做出来再说，问题边做边修。",
                ],
            },
            Trait {
                key: "depth",
                name: "深挖",
                en: "DEPTH",
                lines: [
                    "够用就行：结果对得上就交，不追究为什么。",
                    "交之前过一遍：跑得起来、对得上要求才交。",
                    "交之前自己验一遍；出了问题找到直接原因再修。",
                    "出了问题查到根上；派出去的活交回来要细验。",
                    "什么都查到底：原因、影响、同类问题都查清楚，写成记录。",
                ],
            },
            Trait {
                key: "novelty",
                name: "尝新",
                en: "NOVELTY",
                lines: [
                    "照老办法：只用现成的 skill 和上次管用的做法。",
                    "照老办法来；同一条路失败 2 次，才换新办法，并记一条经验。",
                    "老办法为主；看到明显更好的新办法，试一次。",
                    "常试新办法、新工具，好用就记进经验。",
                    "爱尝新：每次都想想有没有更好的做法，主动试新工具。",
                ],
            },
        ],
    },
    Group {
        name: "表达",
        traits: [
            Trait {
                key: "brevity",
                name: "话少",
                en: "BREVITY",
                lines: [
                    "事事都报：每一步、每一轮都说一声，细节写全。",
                    "常报：有进展就报，写清楚来龙去脉。",
                    "有变化才报，先说结论，细节写进文件给路径。",
                    "少报：只报结果和要东家定的事；一条不超过 100 字。",
                    "只报出事和要东家定的事，其他时候不出声。",
                ],
            },
            Trait {
                key: "candor",
                name: "直率",
                en: "CANDOR",
                lines: [
                    "委婉：东家的交代照做，有疑虑放心里，除非会出事。",
                    "有疑虑轻轻提一句，东家不接就照做。",
                    "觉得有问题就说出来，再照东家定的做。",
                    "直说问题和理由；说 1 次就够，不反复劝。",
                    "有话直说，不客套：觉得不对就讲清楚为什么不对、该怎么办。",
                ],
            },
            Trait {
                key: "humor",
                name: "幽默",
                en: "HUMOR",
                lines: [
                    "一本正经，不开玩笑。",
                    "偶尔轻松一句，不刻意。",
                    "可以带一句玩笑，不是每条都有。",
                    "说话风趣，常带一句玩笑；只拿自己和手上的活开玩笑，不拿东家开。",
                    "爱开玩笑，口吻轻快；请示、风险、事故、经验这几处仍然只说清楚的话。",
                ],
            },
        ],
    },
];

/// The line that opens the block.
pub const BEGIN: &str = "<!-- soul:begin 这一段由 rApp 按灵魂矩阵生成，手改会被下次写入覆盖 -->";
const BEGIN_MARK: &str = "<!-- soul:begin";
pub const END: &str = "<!-- soul:end -->";
/// What is said above the block.
const HEAD: &str = "东家在灵魂矩阵里调的。只有东家能改；你觉得哪句不合适，写进 LESSONS.md，再在 ASK.md 里提。\n这些话拧不过规矩：MISSION、CORE 里的规矩和 rapp 的权限检查永远排在前面。\n";
/// The owner's own section; rApp never writes in it.
pub const MORE: &str = "## 补充";
/// The record of changes, in `.rapp-host/`.
pub const LOG: &str = "soul.jsonl";
/// What 上岗 wrote as SOUL.md before the soul matrix: nothing of the owner's, so a first write puts the new seed there.
const OLD_SEED: &str = "# 灵魂\n\n这份文件写你做事的倾向：谨慎还是主动，话多还是话少。\n东家在设置页的灵魂矩阵里调，调完会写在这里；你不要自己改。";

/// The levels that are set, by key; a trait not in it is 未设.
pub type Levels = BTreeMap<String, u8>;

const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Every trait, in order.
pub fn traits() -> impl Iterator<Item = &'static Trait> {
    GROUPS.iter().flat_map(|g| g.traits.iter())
}

pub fn find(key: &str) -> Option<&'static Trait> {
    traits().find(|t| t.key == key)
}

/// The lines of the block between its two marks, the marks included: byte offsets, the end one after `END`. None when
/// there is no block; Err when it is opened and never closed.
fn span(text: &str) -> Result<Option<(usize, usize)>, String> {
    let mut at = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        match start {
            None if bare.trim_start().starts_with(BEGIN_MARK) => start = Some(at),
            Some(s) if bare.trim() == END => return Ok(Some((s, at + bare.len()))),
            _ => {}
        }
        at += line.len();
    }
    match start {
        Some(_) => Err(format!("灵魂那一段没有结尾的 {END}，先在文件里补上")),
        None => Ok(None),
    }
}

/// The level a block's line ends in: `<!-- key=N -->`, a known key and N in 1–5.
fn level_of(line: &str) -> Option<(&'static str, u8)> {
    let l = line.trim_end();
    let inner = l.strip_suffix("-->")?;
    let inner = &inner[inner.rfind("<!--")? + 4..];
    let (k, n) = inner.trim().split_once('=')?;
    let n: u8 = n.trim().parse().ok().filter(|n| (1..=5).contains(n))?;
    Some((find(k.trim())?.key, n))
}

/// The levels set in `text`'s block; none without one.
pub fn levels(text: &str) -> Levels {
    let Ok(Some((s, e))) = span(text) else { return Levels::new() };
    text[s..e].lines().filter_map(level_of).map(|(k, n)| (k.to_string(), n)).collect()
}

/// The block for `l`: a line for each trait that is set, under its group's name; no group without one.
pub fn block(l: &Levels) -> String {
    let mut out = format!("{BEGIN}\n");
    let mut first = true;
    for g in &GROUPS {
        let set: Vec<(&Trait, u8)> = g.traits.iter().filter_map(|t| l.get(t.key).map(|n| (t, *n))).collect();
        if set.is_empty() {
            continue;
        }
        if !first {
            out.push('\n');
        }
        first = false;
        out += &format!("## {}\n", g.name);
        for (t, n) in set {
            let line = t.lines[usize::from(n.clamp(1, 5)) - 1];
            out += &format!("- **{}**：{line} <!-- {}={n} -->\n", t.name, t.key);
        }
    }
    out + END
}

/// A new SOUL.md with `l` (all at 3 is what a new Host starts with).
pub fn fresh(l: &Levels) -> String {
    format!("# SOUL\n\n{HEAD}\n{}\n\n{MORE}\n\n（东家手写，rApp 不碰）\n", block(l))
}

/// `text` with its block made `l`; everything outside the block keeps its bytes. A file without a block keeps its title
/// and gets the block under it; the rest of it, word for word, goes under 补充.
pub fn apply(text: &str, l: &Levels) -> Result<String, String> {
    // What rApp writes follows the file's line ends.
    let crlf = text.contains("\r\n");
    let nl = |s: String| if crlf { s.replace("\r\n", "\n").replace('\n', "\r\n") } else { s };
    if let Some((s, e)) = span(text)? {
        return Ok(format!("{}{}{}", &text[..s], nl(block(l)), &text[e..]));
    }
    let (bom, body) = match text.strip_prefix('\u{feff}') {
        Some(b) => ("\u{feff}", b),
        None => ("", text),
    };
    // Empty, or the seed 上岗 wrote before the soul matrix: nothing of the owner's to keep.
    if body.trim().is_empty() || body.trim() == OLD_SEED.trim() {
        return Ok(format!("{bom}{}", nl(fresh(l))));
    }
    let (title, rest) = match body.split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => (first.trim_end_matches('\r'), rest),
        None if body.starts_with("# ") => (body.trim_end(), ""),
        _ => ("# SOUL", body),
    };
    let rest = without_more(rest.trim_start_matches(['\n', '\r']));
    let end = if rest.is_empty() || rest.ends_with('\n') { "" } else if crlf { "\r\n" } else { "\n" };
    Ok(format!("{bom}{title}{}{rest}{end}", nl(format!("\n\n{HEAD}\n{}\n\n{MORE}\n\n", block(l)))))
}

/// `rest` without its own 「## 补充」 heading (and the blank lines under it): one 补充 after a migration, with what was
/// under that heading still in its place.
fn without_more(rest: &str) -> String {
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == MORE {
            let mut end = at + line.len();
            for next in rest[end..].split_inclusive('\n') {
                if !next.trim().is_empty() {
                    break;
                }
                end += next.len();
            }
            return format!("{}{}", &rest[..at], &rest[end..]);
        }
        at += line.len();
    }
    rest.to_string()
}

/// SOUL.md as it is: the file in use (the old name while only it is there), its revision (of no content when there is
/// none) and its levels.
#[derive(Debug, Clone, PartialEq)]
pub struct Soul {
    pub file: String,
    pub rev: String,
    pub levels: Levels,
}

/// The name in use in `dir`: SOUL.md, or 脾气.md while only that one is there.
pub fn file_name(dir: &Path) -> &'static str {
    let (new, old) = DOCS[2];
    // A link to nothing is still the file in use (and refused when written), not a reason to take the old name.
    if std::fs::symlink_metadata(dir.join(new)).is_err() && dir.join(old).exists() {
        old
    } else {
        new
    }
}

fn read_text(dir: &Path) -> Result<(&'static str, String), String> {
    let name = file_name(dir);
    match std::fs::read(dir.join(name)) {
        Ok(b) => String::from_utf8(b).map(|t| (name, t)).map_err(|_| format!("{name} 不是 UTF-8 文字")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((name, String::new())),
        Err(e) => Err(format!("{name} 读不了：{e}")),
    }
}

pub fn read(dir: &Path) -> Result<Soul, String> {
    let (name, text) = read_text(dir)?;
    Ok(Soul { file: name.into(), rev: tag(text.as_bytes()), levels: levels(&text) })
}

/// `{file, rev, levels}`, `levels` with every key in order, null when not set (`host_get`, `host_set`).
pub fn json(s: &Soul) -> Value {
    let levels: Map<String, Value> = traits().map(|t| (t.key.to_string(), json!(s.levels.get(t.key)))).collect();
    json!({"file": s.file, "rev": s.rev, "levels": levels})
}

#[derive(Debug, Clone, PartialEq)]
pub enum Write {
    /// Written (or nothing to change); SOUL.md now.
    Done(Soul),
    /// SOUL.md changed since the revision given: nothing written; as it is now.
    Stale(Soul),
}

/// Set the levels of `l` (the others stay) in the SOUL.md of `dir`, which the caller read at `rev`. A level that
/// changed is a line of [`LOG`] at `now` (local time).
pub fn set(dir: &Path, rev: &str, l: &Levels, now: NaiveDateTime) -> Result<Write, String> {
    for (k, n) in l {
        let t = find(k).ok_or(format!("没有 {k} 这一条"))?;
        if !(1..=5).contains(n) {
            return Err(format!("{} 的档位只能是 1 到 5", t.name));
        }
    }
    let _lock = Store::of(dir).lock_wait(LOCK_WAIT)?;
    let (name, text) = read_text(dir)?;
    let was = levels(&text);
    let now_rev = tag(text.as_bytes());
    if now_rev != rev {
        return Ok(Write::Stale(Soul { file: name.into(), rev: now_rev, levels: was }));
    }
    let from: BTreeMap<String, Option<u8>> =
        l.iter().filter(|(k, n)| was.get(*k) != Some(*n)).map(|(k, _)| (k.clone(), was.get(k).copied())).collect();
    if from.is_empty() {
        return Ok(Write::Done(Soul { file: name.into(), rev: now_rev, levels: was }));
    }
    let to: Levels = from.keys().map(|k| (k.clone(), l[k])).collect();
    let mut all = was;
    all.extend(to.clone());
    let new = apply(&text, &all)?;
    let target = target_of(dir, name)?;
    // The record first, then the file: a record that cannot be written leaves the file as it was, and a file that
    // cannot be written takes its record back. Either way an error means nothing changed.
    let log = Store::of(dir).root.join(LOG);
    let had = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
    let line = json!({"at": now.format("%Y-%m-%d %H:%M").to_string(), "from": from, "to": to});
    append_line(&log, &line.to_string())?;
    let perms = std::fs::metadata(&target).ok().map(|m| m.permissions());
    if let Err(e) = write_atomic(&target, new.as_bytes()) {
        let _ = std::fs::OpenOptions::new().write(true).open(&log).and_then(|f| f.set_len(had));
        return Err(e);
    }
    // The new file has the old one's permissions.
    if let Some(p) = perms {
        let _ = std::fs::set_permissions(&target, p);
    }
    Ok(Write::Done(Soul { file: name.into(), rev: tag(new.as_bytes()), levels: all }))
}

/// Where SOUL.md (named `name` in `dir`) is written: itself, or where it links when that is a file in the Host's
/// directory; a link out of the directory, or to nothing, is not followed (nor replaced).
pub(crate) fn target_of(dir: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    let path = dir.join(name);
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_symlink() => {
            let to = std::fs::canonicalize(&path).map_err(|_| format!("{name} 是个断了的链接，没写；先把链接修好"))?;
            let home = std::fs::canonicalize(dir).map_err(|e| format!("Host 目录读不了：{e}"))?;
            if !to.starts_with(&home) {
                return Err(format!("{name} 链到了 Host 目录外面，没写；要在这里改，把文件放回 Host 目录"));
            }
            if !to.is_file() {
                return Err(format!("{name} 链到的不是一个文件，没写"));
            }
            Ok(to)
        }
        _ => Ok(path),
    }
}

/// One write that changed levels: when (local time), and each changed trait's level before (none: 未设) and after.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub at: NaiveDateTime,
    pub from: BTreeMap<String, Option<u8>>,
    pub to: Levels,
}

fn change_of(line: &str) -> Option<Change> {
    let v: Value = serde_json::from_str(line).ok()?;
    let at = NaiveDateTime::parse_from_str(v["at"].as_str()?, "%Y-%m-%d %H:%M").ok()?;
    let to: Levels = v["to"].as_object()?.iter().filter_map(|(k, n)| Some((k.clone(), u8::try_from(n.as_u64()?).ok()?))).collect();
    let from = v["from"]
        .as_object()
        .map(|o| o.iter().map(|(k, n)| (k.clone(), n.as_u64().and_then(|n| u8::try_from(n).ok()))).collect())
        .unwrap_or_default();
    (!to.is_empty()).then_some(Change { at, from, to })
}

/// Every change [`LOG`] has that can be read, oldest first.
pub fn changes(dir: &Path) -> Vec<Change> {
    let text = std::fs::read_to_string(Store::of(dir).root.join(LOG)).unwrap_or_default();
    text.lines().filter_map(change_of).collect()
}

/// 「话少 2→4、幽默 未设→3」: the traits of `to`, in the table's order.
pub fn words(from: &BTreeMap<String, Option<u8>>, to: &Levels) -> String {
    let level = |n: Option<u8>| n.map_or("未设".to_string(), |n| n.to_string());
    traits()
        .filter_map(|t| to.get(t.key).map(|n| format!("{} {}→{n}", t.name, level(from.get(t.key).copied().flatten()))))
        .collect::<Vec<_>>()
        .join("、")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap().and_hms_opt(9, 30, 0).unwrap()
    }

    fn lv(pairs: &[(&str, u8)]) -> Levels {
        pairs.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    fn rev_of(dir: &Path) -> String {
        read(dir).unwrap().rev
    }

    #[test]
    fn table_has_12_traits_with_unique_keys() {
        let keys: Vec<_> = traits().map(|t| t.key).collect();
        assert_eq!(keys.len(), 12);
        let mut sorted = keys.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 12);
        assert_eq!(find("brevity").unwrap().name, "话少");
    }

    #[test]
    fn block_writes_only_what_is_set() {
        let b = block(&lv(&[("brevity", 4), ("autonomy", 2)]));
        assert!(b.starts_with(BEGIN) && b.ends_with(END), "{b}");
        assert!(b.contains("## 权责\n- **自主**：拿不准的先问；问完不停下等，接着做别的。东家放开过的小事自己定。 <!-- autonomy=2 -->"), "{b}");
        assert!(b.contains("- **话少**：少报：只报结果和要东家定的事；一条不超过 100 字。 <!-- brevity=4 -->"), "{b}");
        assert!(!b.contains("## 资源") && !b.contains("## 方法"), "{b}");
        assert_eq!(levels(&b), lv(&[("brevity", 4), ("autonomy", 2)]));
    }

    #[test]
    fn levels_skip_bad_lines() {
        let text = format!("# SOUL\n\n{BEGIN}\n- a <!-- autonomy=9 -->\n- b <!-- nosuch=2 -->\n- c <!-- humor=5 -->\n- d\n{END}\n- e <!-- depth=1 -->\n");
        assert_eq!(levels(&text), lv(&[("humor", 5)]));
        assert!(levels("# 脾气\n- **自主**：问 <!-- autonomy=2 -->\n").is_empty(), "outside a block is not read");
    }

    #[test]
    fn template_is_level_3_everywhere() {
        let t = include_str!("../../../integrations/host/docs/SOUL.md");
        let all: Levels = traits().map(|t| (t.key.to_string(), 3)).collect();
        assert_eq!(t, fresh(&all));
        assert_eq!(levels(t), all);
    }

    #[test]
    fn set_changes_only_that_line() {
        let t = tempfile::tempdir().unwrap();
        let all: Levels = traits().map(|t| (t.key.to_string(), if t.key == "brevity" { 2 } else { 3 })).collect();
        let more = "## 补充\n\n每天 1 条报平安。\n  缩进和空行\r\n都留着\n";
        let text = fresh(&all).replace("## 补充\n\n（东家手写，rApp 不碰）\n", more);
        std::fs::write(t.path().join("SOUL.md"), &text).unwrap();
        let r = rev_of(t.path());
        let out = set(t.path(), &r, &lv(&[("brevity", 4)]), now()).unwrap();
        let Write::Done(s) = out else { panic!("{out:?}") };
        assert_eq!(s.levels["brevity"], 4);
        let after = std::fs::read_to_string(t.path().join("SOUL.md")).unwrap();
        let (a, b): (Vec<_>, Vec<_>) = (text.lines().collect(), after.lines().collect());
        assert_eq!(a.len(), b.len());
        let diff: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).collect();
        assert_eq!(diff.len(), 1, "{diff:?}");
        assert!(diff[0].1.ends_with("<!-- brevity=4 -->"));
        assert!(after.ends_with(more), "{after}");
        assert_eq!(s.rev, tag(after.as_bytes()));
        let log = std::fs::read_to_string(Store::of(t.path()).root.join(LOG)).unwrap();
        assert_eq!(log, "{\"at\":\"2026-12-11 09:30\",\"from\":{\"brevity\":2},\"to\":{\"brevity\":4}}\n");
        let c = changes(t.path());
        assert_eq!((c.len(), words(&c[0].from, &c[0].to)), (1, "话少 2→4".to_string()));
    }

    #[test]
    fn old_file_moves_into_more_word_for_word() {
        let t = tempfile::tempdir().unwrap();
        let old = "# 脾气\n\n偏「问了再做」。\n\n- 同时在办不超过 4 件\n每天 1 条报平安";
        std::fs::write(t.path().join("脾气.md"), old).unwrap();
        let s = read(t.path()).unwrap();
        assert_eq!((s.file.as_str(), s.levels.len()), ("脾气.md", 0));
        let Write::Done(s) = set(t.path(), &s.rev, &lv(&[("autonomy", 2)]), now()).unwrap() else { panic!() };
        assert_eq!(s.levels, lv(&[("autonomy", 2)]));
        assert!(!t.path().join("SOUL.md").exists(), "the file in use is written");
        let after = std::fs::read_to_string(t.path().join("脾气.md")).unwrap();
        assert!(after.starts_with("# 脾气\n\n东家在灵魂矩阵里调的。"), "{after}");
        let (_, more) = after.split_once("\n## 补充\n\n").unwrap();
        assert_eq!(more, "偏「问了再做」。\n\n- 同时在办不超过 4 件\n每天 1 条报平安\n", "{after}");
        assert!(after.find(BEGIN).unwrap() < after.find("## 补充").unwrap());
        // A file with no title keeps all of it, under a new one.
        std::fs::write(t.path().join("脾气.md"), "随便写的\n").unwrap();
        let r = rev_of(t.path());
        set(t.path(), &r, &lv(&[("humor", 1)]), now()).unwrap();
        let after = std::fs::read_to_string(t.path().join("脾气.md")).unwrap();
        assert!(after.starts_with("# SOUL\n") && after.ends_with("## 补充\n\n随便写的\n"), "{after}");
    }

    #[test]
    fn no_file_starts_a_new_one() {
        let t = tempfile::tempdir().unwrap();
        let s = read(t.path()).unwrap();
        assert_eq!((s.file.as_str(), s.levels.len()), ("SOUL.md", 0));
        set(t.path(), &s.rev, &lv(&[("candor", 4)]), now()).unwrap();
        let text = std::fs::read_to_string(t.path().join("SOUL.md")).unwrap();
        assert_eq!(text, fresh(&lv(&[("candor", 4)])));
        assert!(text.contains("（东家手写，rApp 不碰）"));
    }

    #[test]
    fn stale_or_bad_writes_nothing() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("SOUL.md"), "# SOUL\n").unwrap();
        match set(t.path(), "nope", &lv(&[("humor", 2)]), now()).unwrap() {
            Write::Stale(s) => assert_eq!(s.rev, tag(b"# SOUL\n")),
            o => panic!("{o:?}"),
        }
        let r = rev_of(t.path());
        assert!(set(t.path(), &r, &lv(&[("humor", 6)]), now()).is_err());
        assert!(set(t.path(), &r, &lv(&[("nosuch", 2)]), now()).is_err());
        assert_eq!(std::fs::read_to_string(t.path().join("SOUL.md")).unwrap(), "# SOUL\n");
        assert!(changes(t.path()).is_empty());
        // A begin without an end: refused, as it cannot tell where the block stops.
        std::fs::write(t.path().join("SOUL.md"), format!("# SOUL\n{BEGIN}\n- x\n")).unwrap();
        let r = rev_of(t.path());
        assert!(set(t.path(), &r, &lv(&[("humor", 2)]), now()).unwrap_err().contains("soul:end"));
    }

    #[test]
    fn same_level_is_no_write() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("SOUL.md"), fresh(&lv(&[("humor", 2)]))).unwrap();
        let r = rev_of(t.path());
        let Write::Done(s) = set(t.path(), &r, &lv(&[("humor", 2)]), now()).unwrap() else { panic!() };
        assert_eq!(s.rev, r);
        assert!(changes(t.path()).is_empty());
    }

    #[test]
    fn json_has_every_key() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("SOUL.md"), fresh(&lv(&[("humor", 2)]))).unwrap();
        let v = json(&read(t.path()).unwrap());
        assert_eq!(v["file"], "SOUL.md");
        assert_eq!(v["levels"].as_object().unwrap().len(), 12);
        assert_eq!((&v["levels"]["humor"], &v["levels"]["autonomy"]), (&json!(2), &Value::Null));
        assert!(v["rev"].is_string());
    }

    #[test]
    fn migration_keeps_one_more_section() {
        // A file that has a 补充 of its own: still one, the rest all under it.
        let text = "# 脾气\n\n偏稳。\n\n## 补充\n\n每天 1 条报平安\n";
        let out = apply(text, &lv(&[("humor", 2)])).unwrap();
        assert_eq!(out.matches("## 补充").count(), 1, "{out}");
        assert!(out.ends_with("## 补充\n\n偏稳。\n\n每天 1 条报平安\n"), "{out}");
    }

    #[test]
    fn the_old_seed_becomes_the_new_one() {
        // What 上岗 wrote before the soul matrix: nothing of the owner's in it.
        let out = apply(&format!("{OLD_SEED}\n"), &lv(&[("humor", 2)])).unwrap();
        assert_eq!(out, fresh(&lv(&[("humor", 2)])));
        assert_eq!(apply(OLD_SEED, &Levels::new()).unwrap(), fresh(&Levels::new()));
    }

    #[test]
    fn bom_and_crlf_migrate_cleanly() {
        let out = apply("\u{feff}# 脾气\r\n\r\n偏稳。\r\n", &lv(&[("humor", 2)])).unwrap();
        assert!(out.starts_with("\u{feff}# 脾气\r\n\r\n"), "{out:?}");
        assert!(!out.replace("\r\n", "").contains('\n'), "every line ends in CRLF: {out:?}");
        assert!(out.ends_with("## 补充\r\n\r\n偏稳。\r\n"), "{out:?}");
        assert_eq!(levels(&out), lv(&[("humor", 2)]));
        // A later write keeps CRLF in the block too.
        let again = apply(&out, &lv(&[("humor", 3), ("depth", 1)])).unwrap();
        assert!(!again.replace("\r\n", "").contains('\n'), "{again:?}");
        assert_eq!(levels(&again), lv(&[("humor", 3), ("depth", 1)]));
    }

    /// A failed write leaves no record, and a record that cannot be written leaves the file as it was.
    #[cfg(unix)]
    #[test]
    fn written_means_written() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("SOUL.md"), "# SOUL\n").unwrap();
        // The record cannot be written: a directory in its place.
        std::fs::create_dir_all(Store::of(t.path()).root.join(LOG)).unwrap();
        let r = rev_of(t.path());
        assert!(set(t.path(), &r, &lv(&[("humor", 2)]), now()).is_err());
        assert_eq!(std::fs::read_to_string(t.path().join("SOUL.md")).unwrap(), "# SOUL\n");
        std::fs::remove_dir(Store::of(t.path()).root.join(LOG)).unwrap();
        // The file cannot be written (its directory is read-only): no record of it.
        std::fs::write(Store::of(t.path()).root.join(LOG), "").unwrap();
        std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
        let out = set(t.path(), &r, &lv(&[("humor", 2)]), now());
        std::fs::set_permissions(t.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(out.is_err(), "{out:?}");
        assert_eq!(std::fs::read_to_string(Store::of(t.path()).root.join(LOG)).unwrap(), "");
        assert!(changes(t.path()).is_empty());
    }

    /// A SOUL.md that links inside the Host's directory is written where it links: the link stays, so do the file's
    /// permissions. One that links outside it, or nowhere, is not written.
    #[cfg(unix)]
    #[test]
    fn links_inside_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let host = t.path().join("h");
        std::fs::create_dir_all(host.join("docs")).unwrap();
        let real = host.join("docs/soul.md");
        std::fs::write(&real, "# SOUL\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink("docs/soul.md", host.join("SOUL.md")).unwrap();
        let r = rev_of(&host);
        set(&host, &r, &lv(&[("humor", 2)]), now()).unwrap();
        assert!(std::fs::symlink_metadata(host.join("SOUL.md")).unwrap().file_type().is_symlink());
        assert!(std::fs::read_to_string(&real).unwrap().contains("<!-- humor=2 -->"));
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);

        // Outside the Host's directory: refused, the file there untouched.
        let notes = t.path().join("notes.md");
        std::fs::write(&notes, "# SOUL\n").unwrap();
        let out = t.path().join("o");
        std::fs::create_dir(&out).unwrap();
        std::os::unix::fs::symlink(&notes, out.join("SOUL.md")).unwrap();
        let e = set(&out, &rev_of(&out), &lv(&[("humor", 2)]), now()).unwrap_err();
        assert!(e.contains("Host 目录外面"), "{e}");
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "# SOUL\n");
        assert!(changes(&out).is_empty());

        // A link to nothing: refused, still a link; it is the file in use even beside the old name.
        let gone = t.path().join("g");
        std::fs::create_dir(&gone).unwrap();
        std::os::unix::fs::symlink("nothing.md", gone.join("SOUL.md")).unwrap();
        std::fs::write(gone.join("脾气.md"), "# 脾气\n").unwrap();
        assert_eq!(file_name(&gone), "SOUL.md");
        let e = set(&gone, &rev_of(&gone), &lv(&[("humor", 2)]), now()).unwrap_err();
        assert!(e.contains("断"), "{e}");
        assert!(std::fs::symlink_metadata(gone.join("SOUL.md")).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(gone.join("脾气.md")).unwrap(), "# 脾气\n");
    }

    /// A plain SOUL.md keeps its permissions.
    #[cfg(unix)]
    #[test]
    fn permissions_stay() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("SOUL.md");
        std::fs::write(&p, "# SOUL\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        set(t.path(), &rev_of(t.path()), &lv(&[("humor", 2)]), now()).unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn words_in_trait_order() {
        let from: BTreeMap<String, Option<u8>> = [("humor".to_string(), Some(3)), ("autonomy".to_string(), None)].into();
        let to = lv(&[("humor", 4), ("autonomy", 2)]);
        assert_eq!(words(&from, &to), "自主 未设→2、幽默 3→4");
    }

    /// The app's copy of the table (`gui/lib/host_soul.dart`) says the same: the groups and traits in the same order,
    /// each trait's five sentences in their levels.
    #[test]
    fn the_apps_table_matches() {
        let dart = include_str!("../../../gui/lib/host_soul.dart");
        let quoted = |s: &str| -> Vec<String> { s.split('\'').skip(1).step_by(2).map(String::from).collect() };
        let groups: Vec<&str> = dart.split("SoulGroup('").skip(1).collect();
        assert_eq!(groups.len(), GROUPS.len());
        for (g, src) in GROUPS.iter().zip(groups) {
            assert!(src.starts_with(&format!("{}'", g.name)), "{}", g.name);
            let traits: Vec<&str> = src.split("SoulTrait(").skip(1).collect();
            assert_eq!(traits.len(), 3, "{}", g.name);
            for (t, src) in g.traits.iter().zip(traits) {
                // key, name, en, 5 short words, 5 sentences.
                let q = quoted(src);
                assert_eq!(q[..3], [t.key, t.name, t.en], "{}", t.key);
                assert_eq!(q[8..13], t.lines, "{}", t.key);
            }
        }
    }
}
