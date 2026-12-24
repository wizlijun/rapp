//! Two versions of a document side by side (spec 2026-12-24-rapp-live-doc-step3-design, §9.1): block by block as
//! [crate::merge] lines them up, and in a changed block sentence by sentence, then letter by letter (Chinese) or word by word
//! (Latin). Marks of notes and line ends do not count. Only computes.

use crate::merge::{self, Got, Seq};
use crate::{anchor, marks};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::ops::Range;

/// What became of a block, or of a piece of one.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Do {
    Same,
    Changed,
    Added,
    Removed,
}

/// A piece of a changed block: what is in both, or only in the one before (`removed`), or only in the one after (`added`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Bit {
    #[serde(rename = "do")]
    pub what: Do,
    pub t: String,
}

/// One block of the two versions, in the order of the second.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Part {
    #[serde(rename = "do")]
    pub what: Do,
    /// The nearest heading above it in `b` (its own, for a heading); none for one that is the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// As the first has it; none for one that is the same or added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<String>,
    /// As the second has it; none for one removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<String>,
    /// For a changed one: its pieces. Those not `added` put together are `a`, those not `removed` are `b`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<Vec<Bit>>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    pub changed: usize,
    pub added: usize,
    pub removed: usize,
}

/// Two versions side by side: what `compare` gives, as the phone gets it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    pub parts: Vec<Part>,
    pub sum: Sum,
}

/// A block a version changed, for the log (spec §8.2): `{"heading","do"}`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PartRow {
    pub heading: String,
    #[serde(rename = "do")]
    pub what: Do,
}

/// A block longer than this many letters is marked by sentences only.
pub const FINE: usize = 2000;

/// Versions `a` and `b` of a document side by side (spec §9.1).
pub fn compare(a: &str, b: &str) -> Compared {
    compared(a, b, true)
}

/// Which blocks `now` changed of `prev`, the one before it: at most `most`, and how many more there are.
pub fn parts(prev: &str, now: &str, most: usize) -> (Vec<PartRow>, usize) {
    let rows: Vec<PartRow> = compared(prev, now, false)
        .parts
        .into_iter()
        .filter(|p| p.what != Do::Same)
        .map(|p| PartRow { heading: p.heading.unwrap_or_default(), what: p.what })
        .collect();
    let more = rows.len().saturating_sub(most);
    (rows.into_iter().take(most).collect(), more)
}

fn compared(a: &str, b: &str, fine: bool) -> Compared {
    let (pa, pb) = (marks::plain(&merge::bare(a)).text, marks::plain(&merge::bare(b)).text);
    let (sa, sb) = (Seq::blocks(&pa), Seq::blocks(&pb));
    let side = merge::side(&sa.keys(), &sb.keys(), true);
    let headings = anchor::headings(&pb);
    // The last heading that starts before `at` in `b`.
    let heading = |at: usize| Some(headings[..headings.partition_point(|h| h.at < at)].last().map_or(String::new(), |h| h.text.clone()));
    let (mut parts, mut sum, mut cursor) = (vec![], Sum::default(), 0);
    let part = |what, heading, a: Option<&str>, b: Option<&str>| Part { what, heading, a: a.map(Into::into), b: b.map(Into::into), bits: None };
    for i in 0..=sa.len() {
        for &j in &side.ins[i] {
            cursor = sb.body[j].end;
            sum.added += 1;
            parts.push(part(Do::Added, heading(cursor), None, Some(sb.key(j))));
        }
        let Some(&got) = side.got.get(i) else { break };
        match got {
            Got::Same(j) => {
                cursor = sb.body[j].end;
                parts.push(part(Do::Same, None, None, Some(sb.key(j))));
            }
            Got::Changed(j) => {
                cursor = sb.body[j].end;
                sum.changed += 1;
                let mut p = part(Do::Changed, heading(cursor), Some(sa.key(i)), Some(sb.key(j)));
                if fine {
                    p.bits = Some(bits(sa.key(i), sb.key(j)));
                }
                parts.push(p);
            }
            Got::Gone => {
                sum.removed += 1;
                parts.push(part(Do::Removed, heading(cursor), Some(sa.key(i)), None));
            }
        }
    }
    Compared { parts, sum }
}

/// The pieces of block `a` that became `b`.
fn bits(a: &str, b: &str) -> Vec<Bit> {
    let fine = a.chars().count() <= FINE && b.chars().count() <= FINE;
    let (ua, ub) = (merge::units(a), merge::units(b));
    let (ka, kb): (Vec<&str>, Vec<&str>) = (ua.into_iter().map(|r| &a[r]).collect(), ub.into_iter().map(|r| &b[r]).collect());
    let side = merge::side(&ka, &kb, true);
    let mut out = vec![];
    for (i, &got) in side.got.iter().enumerate() {
        for &j in &side.ins[i] {
            push(&mut out, Do::Added, kb[j]);
        }
        match got {
            Got::Same(_) => push(&mut out, Do::Same, ka[i]),
            Got::Changed(j) if fine => words(ka[i], kb[j], &mut out),
            Got::Changed(j) => {
                push(&mut out, Do::Removed, ka[i]);
                push(&mut out, Do::Added, kb[j]);
            }
            Got::Gone => push(&mut out, Do::Removed, ka[i]),
        }
    }
    for &j in &side.ins[ka.len()] {
        push(&mut out, Do::Added, kb[j]);
    }
    out
}

/// Sentence `a` that became `b`, in pieces: words of Latin letters, every other letter on its own.
fn words(a: &str, b: &str, out: &mut Vec<Bit>) {
    let (ta, tb) = (tokens(a), tokens(b));
    let (mut i, mut j) = (0, 0);
    for (x, y) in merge::same(&ta, &tb).into_iter().chain([(ta.len(), tb.len())]) {
        for t in &ta[i..x] {
            push(out, Do::Removed, t);
        }
        for t in &tb[j..y] {
            push(out, Do::Added, t);
        }
        if x < ta.len() {
            push(out, Do::Same, ta[x]);
        }
        (i, j) = (x + 1, y + 1);
    }
}

fn tokens(s: &str) -> Vec<&str> {
    let latin = |c: char| c == '_' || c.is_alphanumeric() && (c as u32) <= 0x24f;
    let mut out = vec![];
    let mut from = None;
    for (i, c) in s.char_indices() {
        match (from, latin(c)) {
            (None, true) => from = Some(i),
            (Some(_), true) => {}
            (f, false) => {
                if let Some(f) = f {
                    out.push(&s[f..i]);
                }
                from = None;
                out.push(&s[i..i + c.len_utf8()]);
            }
        }
    }
    if let Some(f) = from {
        out.push(&s[f..]);
    }
    out
}

/// `t` added to the end of `out`, with the piece before it when that is of the same kind.
fn push(out: &mut Vec<Bit>, what: Do, t: &str) {
    if t.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(last) if last.what == what => last.t.push_str(t),
        _ => out.push(Bit { what, t: t.into() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const A: &str = "# Plan\n\n## 2. 上线步骤\n\n先换缓存。\n\n## 3. 收尾\n\n散会。\n";
    const B: &str = "# Plan\n\n## 2. 上线步骤\n\n先换缓存，观察一天。\n\n## 3. 收尾\n\n写总结。\n";

    #[test]
    fn two_versions_compare_as_in_the_spec() {
        let c = compare(A, B);
        assert_eq!(
            serde_json::to_value(&c).unwrap(),
            json!({"parts":[
                {"do":"same","b":"# Plan"},
                {"do":"same","b":"## 2. 上线步骤"},
                {"do":"changed","heading":"2. 上线步骤","a":"先换缓存。","b":"先换缓存，观察一天。",
                 "bits":[{"do":"same","t":"先换缓存"},{"do":"added","t":"，观察一天"},{"do":"same","t":"。"}]},
                {"do":"same","b":"## 3. 收尾"},
                {"do":"removed","heading":"3. 收尾","a":"散会。"},
                {"do":"added","heading":"3. 收尾","b":"写总结。"}
            ],"sum":{"changed":1,"added":1,"removed":1}})
        );
        assert_eq!(compare(A, A).sum, Sum::default());
    }

    #[test]
    fn marks_and_line_ends_are_no_change() {
        let marked = "\u{feff}# Plan\r\n\r\n## 2. 上线步骤\r\n\r\n先换{==缓存==}{>>为什么<<}。\r\n\r\n## 3. 收尾\r\n\r\n散会。{>>好<<}\r\n";
        let c = compare(A, marked);
        assert_eq!(c.sum, Sum::default());
        assert!(c.parts.iter().all(|p| p.what == Do::Same && p.a.is_none() && p.heading.is_none()));
    }

    #[test]
    fn words_of_latin_and_letters_of_chinese() {
        let c = compare("Check the logs. Then wait.", "Check all the logs. Then wait.");
        let bits = c.parts[0].bits.as_ref().unwrap();
        let t = |d: Do| bits.iter().filter(|b| b.what != d).map(|b| b.t.as_str()).collect::<String>();
        assert_eq!((t(Do::Added), t(Do::Removed)), ("Check the logs. Then wait.".to_string(), "Check all the logs. Then wait.".to_string()));
        assert_eq!(bits.iter().filter(|b| b.what == Do::Added).map(|b| b.t.as_str()).collect::<String>().trim(), "all");
        // One letter.
        let c = compare("先换缓存。", "先换缓冲。");
        let bits = &c.parts[0].bits.as_ref().unwrap()[..];
        assert_eq!(bits.iter().map(|b| (b.what, b.t.as_str())).collect::<Vec<_>>(), [(Do::Same, "先换缓"), (Do::Removed, "存"), (Do::Added, "冲"), (Do::Same, "。")]);
        // Past 2000 letters, by sentences only.
        let long = format!("{}。短的。", "长".repeat(2100));
        let c = compare(&long, &long.replace("短的。", "短的呢。"));
        let bits = c.parts[0].bits.as_ref().unwrap();
        assert_eq!(bits.iter().map(|b| (b.what, b.t.chars().count())).collect::<Vec<_>>(), [(Do::Same, 2101), (Do::Removed, 3), (Do::Added, 4)]);
    }

    #[test]
    fn bits_put_together_are_both_sides() {
        let mut seed = 5u64;
        let mut roll = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        const BITS: &[&str] = &["a", "bc", "先", "换", "。", ". ", "! ", "Then ", " ", "\n", "- ", "|", "de", "é"];
        for _ in 0..2000 {
            let mut some = || (0..1 + roll(30)).map(|_| BITS[roll(BITS.len())]).collect::<String>();
            let (a, b) = (some(), some());
            for p in compare(&a, &b).parts.iter().filter(|p| p.what == Do::Changed) {
                let bits = p.bits.as_ref().unwrap();
                let side = |d: Do| bits.iter().filter(|b| b.what != d).map(|b| b.t.as_str()).collect::<String>();
                assert_eq!((side(Do::Added), side(Do::Removed)), (p.a.clone().unwrap(), p.b.clone().unwrap()), "{a:?} {b:?}");
                assert!(bits.windows(2).all(|w| w[0].what != w[1].what));
            }
        }
    }

    #[test]
    fn parts_say_where_a_version_changed() {
        assert_eq!(parts(A, B, 5), (vec![
            PartRow { heading: "2. 上线步骤".into(), what: Do::Changed },
            PartRow { heading: "3. 收尾".into(), what: Do::Removed },
            PartRow { heading: "3. 收尾".into(), what: Do::Added },
        ], 0));
        assert_eq!(parts(A, B, 1), (vec![PartRow { heading: "2. 上线步骤".into(), what: Do::Changed }], 2));
        assert_eq!(parts(A, A, 5), (vec![], 0));
        assert_eq!(serde_json::to_value(&parts(A, B, 1).0).unwrap(), json!([{"heading":"2. 上线步骤","do":"changed"}]));
    }

    /// Every Markdown file under $RAPP_SPLIT_SAMPLES, read only, all .notemd/ left out: each block in sentences put together
    /// is the block again; and a sentence added on each side in two blocks comes together.
    #[test]
    #[ignore = "reads real documents: RAPP_SPLIT_SAMPLES=<dir> cargo test --release -p rapp-docs -- --ignored real_documents --nocapture"]
    fn real_documents_split_and_join_back() {
        let Ok(root) = std::env::var("RAPP_SPLIT_SAMPLES") else { return };
        let (mut docs, mut blocks_seen, mut not_text, mut bad, mut merges, mut bad_merges) = (0, 0, 0, vec![], 0, vec![]);
        let mut dirs = vec![std::path::PathBuf::from(root)];
        while let Some(dir) = dirs.pop() {
            let Ok(all) = std::fs::read_dir(&dir) else { continue };
            for e in all.flatten() {
                let (path, Ok(kind)) = (e.path(), e.file_type()) else { continue };
                if kind.is_dir() && e.file_name() != ".notemd" {
                    dirs.push(path);
                } else if kind.is_file() && path.extension().is_some_and(|x| x == "md") {
                    let Ok(text) = std::fs::read(&path).map(String::from_utf8) else { continue };
                    let Ok(text) = text else {
                        not_text += 1;
                        continue;
                    };
                    docs += 1;
                    let md = merge::bare(&text);
                    let all = merge::blocks(&md);
                    blocks_seen += all.len();
                    let ok = all.windows(2).all(|w| w[0].end < w[1].start)
                        && all.iter().all(|b| merge::units(&md[b.clone()]).into_iter().map(|r| md[b.clone()][r].to_string()).collect::<String>() == md[b.clone()]);
                    if !ok {
                        bad.push(path.display().to_string());
                        continue;
                    }
                    // Two blocks of words apart: one side adds a sentence to each.
                    let plain = crate::marks::plain(&md).text;
                    let words: Vec<Range<usize>> = merge::blocks(&plain).into_iter().filter(|b| !merge::by_lines(&plain[b.clone()])).collect();
                    if words.len() >= 3 {
                        let (x, y) = (words[0].clone(), words[words.len() - 1].clone());
                        let add = |r: &Range<usize>, s: &str| format!("{}{s}{}", &plain[..r.end], &plain[r.end..]);
                        let now = add(&x, " Zq1x now.");
                        let mine = add(&y, " Zq2x mine.");
                        let m = merge::merge(&plain, &now, &mine);
                        merges += 1;
                        if !m.clashes.is_empty() || !m.text.contains("Zq1x now.") || !m.text.contains("Zq2x mine.") || m.text.len() != plain.len() + 21 {
                            bad_merges.push(path.display().to_string());
                        }
                    }
                }
            }
        }
        println!("{docs} documents, {blocks_seen} blocks, {not_text} not UTF-8; split wrong: {}; merges {merges}, wrong: {}", bad.len(), bad_merges.len());
        for p in bad.iter().chain(&bad_merges).take(20) {
            println!("  {p}");
        }
        assert!(bad.is_empty() && bad_merges.is_empty());
    }
}
