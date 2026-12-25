//! Two versions of a document side by side on the phone (live documents step 3 spec §9.2, §12.3): both are got the way a
//! version is (step 2, \`doc_get\`), [rapp_docs::diff::compare] puts them side by side here, and for each part that is not the
//! same the versions between them are looked at, one by one, to say which of them changed it last. The device is asked
//! nothing new: one of step 2 is compared too (§14.1).

use crate::docs_out::version;
use crate::link::BESIDE;
use crate::res::{why, Asked};
use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_conn::res::store;
use rapp_docs::diff::{compare, Do, Part};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::time::timeout;

/// So many versions between the two are looked at at most to say who changed a part (§9.2); with more, nobody is said.
pub(crate) const MOST_VERSIONS: u64 = 50;
/// And for so long at most.
const WHO_WAIT: Duration = Duration::from_secs(15);

fn good_rev(r: &str) -> bool {
    r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit())
}

/// \`a\` and \`b\` of the document \`a\` asks about; \`b\` empty: the copy here, which is what the page shows.
pub(crate) async fn read(hub: &Hub, a: &Asked<'_>, ra: &str, rb: &str) -> Result<Value> {
    if !good_rev(ra) || !(rb.is_empty() || good_rev(rb)) {
        bail!("bad rev");
    }
    let get = |rev: &str| version(hub, &a.host, Op::DocGet { term: a.term.clone(), path: a.path.clone(), rev: rev.into() });
    let (_, first) = get(ra).await?;
    let (rb, second) = if rb.is_empty() {
        let copy = store::local_path(&a.data, a.id, &a.path).map_err(|e| anyhow::anyhow!(e))?;
        let bytes = tokio::task::spawn_blocking(move || std::fs::read(copy)).await?.context("no copy")?;
        (rapp_docs::rev(&bytes), bytes)
    } else {
        get(rb).await?
    };
    let (first, second) = (text(first)?, text(second)?);
    let (f, s) = (first.clone(), second.clone());
    let compared = tokio::task::spawn_blocking(move || compare(&f, &s)).await?;
    // Who changed what is said only when that can be found out soon enough (§9.2).
    let who = timeout(WHO_WAIT, who(hub, a, ra, &rb, first, &compared.parts)).await.ok().flatten().unwrap_or_default();
    Ok(json!({"a": ra, "b": rb, "parts": compared.parts, "sum": compared.sum, "who": who}))
}

fn text(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).ok().context("not text")
}

/// The blocks of \`text\` as the comparison has them: without the signs of notes.
pub(crate) fn blocks_of(text: &str) -> HashSet<String> {
    let plain = rapp_docs::marks::plain(&rapp_docs::merge::bare(text)).text;
    rapp_docs::merge::blocks(&plain).into_iter().map(|r| plain[r].to_string()).collect()
}

/// For each part that is not the same, the last version from `ra` to `rb` that changed it: `{"part","n","by","term","from",
/// "how","at"}`. None when that cannot be said of any: there are too many versions between them, or one of them is gone.
/// The versions are looked at one after the other, the oldest first; only the blocks of the one before are kept.
async fn who(hub: &Hub, a: &Asked<'_>, ra: &str, rb: &str, first: String, parts: &[Part]) -> Option<Vec<Value>> {
    // What each part is, as a block, and whether it is so in b.
    let keys: Vec<(usize, String, bool)> = parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p.what {
            Do::Same => None,
            Do::Changed | Do::Added => Some((i, p.b.clone()?, true)),
            Do::Removed => Some((i, p.a.clone()?, false)),
        })
        .collect();
    if keys.is_empty() {
        return Some(vec![]);
    }
    let op = Op::DocLog { term: a.term.clone(), path: a.path.clone(), v: 3 };
    let (_, log, _) = BESIDE.scope(true, hub.request(&a.host, &op)).await.map_err(|e| why(&e)).ok()?;
    let rows: HashMap<u64, Value> = log["rows"].as_array()?.iter().filter_map(|r| Some((r["n"].as_u64()?, r.clone()))).collect();
    let n_of = |rev: &str| rows.values().filter(|r| r["rev"] == rev).filter_map(|r| r["n"].as_u64()).max();
    let (na, nb) = (n_of(ra)?, n_of(rb)?);
    if nb <= na || nb - na > MOST_VERSIONS {
        return None;
    }
    let blocks = |text: String| async move { tokio::task::spawn_blocking(move || blocks_of(&text)).await.ok() };
    let mut before = blocks(first).await?;
    // The last version that changed each part, by its place in \`keys\`.
    let mut last: Vec<Option<u64>> = vec![None; keys.len()];
    for n in na + 1..=nb {
        let rev = rows.get(&n)?["rev"].as_str()?.to_string();
        let (_, bytes) = version(hub, &a.host, Op::DocGet { term: a.term.clone(), path: a.path.clone(), rev }).await.ok()?;
        let now = blocks(String::from_utf8(bytes).ok()?).await?;
        for (k, (_, key, _)) in keys.iter().enumerate() {
            if before.contains(key) != now.contains(key) {
                last[k] = Some(n);
            }
        }
        before = now;
    }
    let mut out = vec![];
    for ((i, _, _), n) in keys.iter().zip(last) {
        let Some(row) = n.and_then(|n| rows.get(&n)) else { continue };
        let mut w = json!({"part": i, "n": row["n"], "how": row["how"], "at": row["at"]});
        for k in ["by", "term", "from"] {
            if let Some(s) = row[k].as_str().filter(|s| !s.is_empty()) {
                w[k] = json!(s);
            }
        }
        out.push(w);
    }
    Some(out)
}
