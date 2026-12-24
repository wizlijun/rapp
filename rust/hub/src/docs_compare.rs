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

/// So many versions between the two are looked at at most to say who changed a part (§9.2); with more, nobody is said.
pub(crate) const MOST_VERSIONS: u64 = 50;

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
    let compared = compare(&first, &second);
    let who = who(hub, a, ra, &rb, &first, &second, &compared.parts).await.unwrap_or_default();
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

/// For each part that is not the same, the last version from \`ra\` to \`rb\` that changed it: \`{"part","n","by","term","from",
/// "how","at"}\`. None when that cannot be said of any: there are too many versions between them, or one of them is gone.
async fn who(hub: &Hub, a: &Asked<'_>, ra: &str, rb: &str, first: &str, last: &str, parts: &[Part]) -> Option<Vec<Value>> {
    if !parts.iter().any(|p| p.what != Do::Same) {
        return Some(vec![]);
    }
    let op = Op::DocLog { term: a.term.clone(), path: a.path.clone() };
    let (_, log, _) = BESIDE.scope(true, hub.request(&a.host, &op)).await.map_err(|e| why(&e)).ok()?;
    let rows: HashMap<u64, Value> = log["rows"].as_array()?.iter().filter_map(|r| Some((r["n"].as_u64()?, r.clone()))).collect();
    let n_of = |rev: &str| rows.values().filter(|r| r["rev"] == rev).filter_map(|r| r["n"].as_u64()).max();
    let (na, nb) = (n_of(ra)?, n_of(rb)?);
    if nb <= na || nb - na > MOST_VERSIONS {
        return None;
    }
    // The blocks of every version from a to b.
    let mut seen = vec![blocks_of(first)];
    for n in na + 1..nb {
        let rev = rows.get(&n)?["rev"].as_str()?.to_string();
        let (_, bytes) = version(hub, &a.host, Op::DocGet { term: a.term.clone(), path: a.path.clone(), rev }).await.ok()?;
        seen.push(blocks_of(&String::from_utf8(bytes).ok()?));
    }
    seen.push(blocks_of(last));
    let mut out = vec![];
    for (i, p) in parts.iter().enumerate() {
        let Some(key) = (match p.what {
            Do::Same => None,
            Do::Changed | Do::Added => p.b.as_deref(),
            Do::Removed => p.a.as_deref(),
        }) else {
            continue;
        };
        // Going back from b, the first version where it was not as it is in b: the one after that made it so.
        let there = seen[seen.len() - 1].contains(key);
        let Some(j) = (0..seen.len() - 1).rev().find(|&j| seen[j].contains(key) != there) else { continue };
        let Some(row) = rows.get(&(na + j as u64 + 1)) else { continue };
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
