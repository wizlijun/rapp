//! Which versions of the documents stay (spec §5.3).

use crate::log::Row;
use std::collections::{HashMap, HashSet};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// Versions older than a day are thinned to the last one of each stretch this long.
const BUCKET_MS: u64 = 10 * 60 * 1000;
/// After that, one stays when it is one of the last `LAST`, or not older than `DAYS`.
const LAST: usize = 200;
const DAYS: u64 = 30;

/// The `n` of the versions of one document that stay at `now_ms`, lowest first. `rows` are in the order of the log. The
/// last one always stays.
pub fn keep(rows: &[Row], now_ms: u64) -> Vec<u64> {
    let age = |r: &Row| now_ms.saturating_sub(r.at);
    let thinned: Vec<&Row> = rows
        .iter()
        .enumerate()
        .filter(|(i, r)| {
            let same = |next: &Row| next.at / BUCKET_MS == r.at / BUCKET_MS;
            age(r) <= DAY_MS || !rows[i + 1..].iter().take(1).any(same)
        })
        .map(|(_, r)| r)
        .collect();
    let first_of_last = thinned.len().saturating_sub(LAST);
    let stays = |(i, r): (usize, &&Row)| (i >= first_of_last || age(r) <= DAYS * DAY_MS).then_some(r.n);
    thinned.iter().enumerate().filter_map(stays).collect()
}

/// The `(document, n)` to drop, oldest first, for all of `docs` to take `cap` bytes at most; the last version of each
/// stays, even when that is still too much. Versions of a document with the same content are one file and count once.
pub fn over(docs: &[(String, Vec<Row>)], cap: u64) -> Vec<(String, u64)> {
    // How many rows use each content.
    let mut uses: HashMap<(usize, &str), usize> = HashMap::new();
    let mut total = 0u64;
    for (d, (_, rows)) in docs.iter().enumerate() {
        for r in rows {
            let n = uses.entry((d, &r.rev)).or_default();
            *n += 1;
            if *n == 1 {
                total += r.bytes;
            }
        }
    }
    let mut old: Vec<(usize, &Row)> = docs
        .iter()
        .enumerate()
        .flat_map(|(d, (_, rows))| rows[..rows.len().saturating_sub(1)].iter().map(move |r| (d, r)))
        .collect();
    old.sort_by_key(|(d, r)| (r.at, *d, r.n));
    let mut gone = vec![];
    for (d, r) in old {
        if total <= cap {
            break;
        }
        gone.push((docs[d].0.clone(), r.n));
        let n = uses.get_mut(&(d, r.rev.as_str())).expect("counted above");
        *n -= 1;
        if *n == 0 {
            total -= r.bytes;
        }
    }
    gone
}

/// The `rev`s that `rows` still use: the content files that must stay.
pub fn used(rows: &[Row]) -> HashSet<&str> {
    rows.iter().map(|r| r.rev.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::How;

    const MIN: u64 = 60_000;
    const DAY: u64 = 24 * 60 * MIN;
    const NOW: u64 = 1_797_822_000_000;

    fn row(n: u64, at: u64) -> Row {
        Row { n, rev: format!("r{n}"), prev: None, at, how: How::External, by: None, mid: None, bytes: 10, term: None, from: None }
    }

    #[test]
    fn three_hundred_versions() {
        let rows: Vec<Row> = (1..=300).map(|n| row(n, NOW - (300 - n) * 2 * MIN)).collect();
        assert_eq!(keep(&rows, NOW), (1..=300).collect::<Vec<u64>>());
    }

    #[test]
    fn a_day_old_keeps_the_last_of_ten_minutes() {
        let start = (NOW - 2 * DAY) / (10 * MIN) * (10 * MIN);
        let mut rows: Vec<Row> = (1..=5).map(|n| row(n, start + n * MIN)).collect();
        rows.push(row(6, NOW));
        rows[4].how = How::App;
        assert_eq!(keep(&rows, NOW), [5, 6]);
    }

    #[test]
    fn old_ones_keep_two_hundred() {
        let rows: Vec<Row> = (1..=300).map(|n| row(n, NOW - 40 * DAY - (300 - n) * 20 * MIN)).collect();
        assert_eq!(keep(&rows, NOW), (101..=300).collect::<Vec<u64>>());
    }

    #[test]
    fn over_the_cap_takes_the_oldest_but_never_a_last_one() {
        let a = ("a".to_string(), vec![row(1, NOW - 9 * DAY)]);
        let b = ("b".to_string(), (1..=5).map(|n| row(n, NOW - (6 - n) * DAY)).collect());
        // 60 bytes: three have to go for 30.
        let gone = over(&[a.clone(), b.clone()], 30);
        assert_eq!(gone, [("b".to_string(), 1), ("b".to_string(), 2), ("b".to_string(), 3)]);
        assert_eq!(over(&[a.clone(), b.clone()], 0).len(), 4, "the last one of each stays");
        assert!(over(&[a, b], 60).is_empty());
    }

    /// The same content is one file: it counts once, and a row that shares it frees nothing.
    #[test]
    fn the_same_content_counts_once() {
        let mut rows: Vec<Row> = (1..=4).map(|n| row(n, NOW - (5 - n) * DAY)).collect();
        rows[2].rev = "r1".into();
        let b = [("b".to_string(), rows)];
        assert!(over(&b, 30).is_empty());
        // r1 is still used by the third row after the first has gone, so the second goes too.
        assert_eq!(over(&b, 20), [("b".to_string(), 1), ("b".to_string(), 2)]);
    }
}
