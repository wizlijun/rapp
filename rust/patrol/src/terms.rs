//! The terminals, as `rapp term ls` has them, and how a round compares them with the last (as `diff` of bin/host).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    /// What the program says, or `-`.
    pub state: String,
    pub seq: String,
    pub fg: String,
    pub cwd: String,
    /// Who opened it: `dev/term(name)`, or `-`.
    pub by: String,
    /// The Host's own terminal (`host_agent` in `rapp term ls`).
    #[serde(default)]
    pub host_agent: bool,
    /// A question to a person (a rApp ask, a permission, a question, an auth): the Host does not answer it.
    #[serde(default)]
    pub ask_like: bool,
    /// Why its shell did not start an AI CLI and waits for a person (`need` in `rapp term ls`): not signed in, say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need: Option<String>,
    /// Handed to the Host by the owner (adopt-term spec §2.1): its stops wake the Host, but a question goes to the owner.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adopted: bool,
    /// Marked 外部风险.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub risk: bool,
    /// When serve opened it again (Unix seconds); 0 when it did not.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub restarted: u64,
    /// What came of what it ran then (`convo`, `shell`, `waiting`, `host`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_ran: Option<String>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// What `rapp term ls --json` says besides the rows, for the Host (adopt-term spec §2.4, §2.1.1 C1): the terminals handed to it
/// that are not opened again any more (id, name), and when a list of them that could not be read was put aside.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notes {
    pub stopped: Vec<(String, String)>,
    pub adopt_bad: Option<u64>,
}

/// The [`Notes`] of a `term_ls` reply (or rapp-term's `told`).
pub fn notes_from_ls(v: &Value) -> Notes {
    let stopped = v["stopped"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["adopted"] == true)
        .filter_map(|s| Some((s["id"].as_str()?.to_string(), s["name"].as_str().unwrap_or_default().to_string())))
        .collect();
    Notes { stopped, adopt_bad: v["adopt_bad"].as_u64() }
}

/// The rows of a `term_ls` reply (or rapp-term's `told`).
pub fn rows_from_ls(v: &Value) -> Vec<Row> {
    let cell = |v: &Value| match v {
        Value::String(s) if !s.is_empty() => s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect(),
        Value::Number(n) => n.to_string(),
        _ => "-".to_string(),
    };
    let row = |t: &Value| {
        let by = match &t["by"] {
            Value::Null => "-".into(),
            b => format!("{}/{}({})", cell(&b["dev"]), cell(&b["term"]), cell(&b["name"])),
        };
        Row {
            id: cell(&t["id"]),
            name: cell(&t["name"]),
            state: cell(&t["st"]["state"]),
            seq: cell(&t["st"]["seq"]),
            fg: cell(&t["fg"]),
            cwd: cell(&t["cwd"]),
            by,
            host_agent: t["host_agent"] == true,
            ask_like: ask_like(&t["ps"]),
            need: Some(cell(&t["need"])).filter(|n| n != "-"),
            adopted: t["adopted"] == true,
            risk: t["risk"] == true,
            restarted: t["restarted"].as_u64().unwrap_or(0),
            restart_ran: t["restart_ran"].as_str().map(String::from),
        }
    };
    v["terms"].as_array().into_iter().flatten().map(row).collect()
}

/// Whether a `ps` (the program's own words) is a question for a person.
fn ask_like(ps: &Value) -> bool {
    ps["app"] == "rapp" || !ps["ask"].is_null() || matches!(ps["kind"].as_str(), Some("permission" | "question" | "auth"))
}

/// The terminal in a `by` (`dev/term(name)`), if any.
fn by_term(by: &str) -> Option<&str> {
    let rest = by.split_once('/')?.1;
    Some(rest.split_once('(').map_or(rest, |p| p.0))
}

/// The crew: the Host's terminals on this device (adopt-term spec §2.1.3, [`crate::people`]): those its `by` chain leads (in 8
/// steps at most) to the Host's terminal, which is not one itself, or that were handed to it, and those they opened. Empty when
/// no Host terminal is in the list.
pub fn crew(rows: &[Row]) -> BTreeSet<String> {
    crew_with(rows, &[])
}

/// `crew`, with the last round's rows (`old`) to follow a chain through: a terminal that has gone is still crew.
pub fn crew_with(rows: &[Row], old: &[Row]) -> BTreeSet<String> {
    people_with(rows, old).into_keys().collect()
}

/// The Host's terminals as [`crew_with`] finds them, and how each is the Host's. Rows have ids of this device only, so no
/// step is looked at for its device.
pub fn people_with(rows: &[Row], old: &[Row]) -> BTreeMap<String, crate::people::Whose> {
    let node = |r: &Row| crate::people::Node {
        id: r.id.clone(),
        by: by_term(&r.by).map(|t| (r.by.split_once('/').map_or("", |p| p.0).to_string(), t.to_string())),
        host_agent: r.host_agent,
        adopted: r.adopted,
        dead: false,
    };
    let (rows, old): (Vec<_>, Vec<_>) = (rows.iter().map(node).collect(), old.iter().map(node).collect());
    crate::people::host_people(None, &rows, &old)
}

/// A terminal's shell, by the name of its foreground program (`.exe` and case aside).
pub fn is_shell(fg: &str) -> bool {
    let f = fg.to_ascii_lowercase();
    let f = f.strip_suffix(".exe").unwrap_or(&f);
    ["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "cmd", "powershell", "pwsh", "nu"].contains(&f)
}

fn is_bad(state: &str) -> bool {
    state == "blocked" || state == "error"
}

/// What a terminal is: its state, else `shell` or `run:<program>`.
pub fn kind(r: &Row) -> String {
    if r.state != "-" {
        return r.state.clone();
    }
    if is_shell(&r.fg) {
        "shell".into()
    } else {
        format!("run:{}", r.fg)
    }
}

fn label(k: &str) -> String {
    match k {
        "working" => "在忙".into(),
        "idle" => "空闲".into(),
        "shell" => "空的 shell".into(),
        k if k.starts_with("run:") => format!("在跑 {}", &k[4..]),
        k => k.into(),
    }
}

/// The name in a sentence of change: states as they are, shells and programs in words.
fn sname(k: &str) -> String {
    match k {
        "shell" => "空的 shell".into(),
        k if k.starts_with("run:") => format!("在跑 {}", &k[4..]),
        k => k.into(),
    }
}

/// `~` for the home directory.
pub fn short(path: &str) -> String {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\'])) => format!("~{rest}"),
        _ => path.into(),
    }
}

/// "2 个在忙，1 个 blocked…".
pub fn counts(rows: &[Row]) -> String {
    let mut c: BTreeMap<String, usize> = BTreeMap::new();
    for r in rows {
        *c.entry(kind(r)).or_default() += 1;
    }
    let order = ["working", "blocked", "error", "idle", "done", "shell"];
    let mut keys: Vec<String> = order.iter().filter(|k| c.contains_key(**k)).map(|k| k.to_string()).collect();
    keys.extend(c.keys().filter(|k| !order.contains(&k.as_str())).cloned());
    keys.iter()
        .map(|k| {
            let l = label(k);
            if l.chars().next().is_some_and(|c| c.is_ascii()) {
                format!("{} 个 {l}", c[k])
            } else {
                format!("{} 个{l}", c[k])
            }
        })
        .collect::<Vec<_>>()
        .join("，")
}

/// The last round's terminals, and for each one at a question how many rounds in a row it has been there at the same
/// number.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Snap {
    pub rows: Vec<Row>,
    #[serde(default)]
    pub streak: BTreeMap<String, u32>,
    /// The terminals handed to the Host it was told had stopped being opened again ([`Notes::stopped`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stopped: Vec<String>,
    /// The list put aside it was told of ([`Notes::adopt_bad`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adopt_bad: Option<u64>,
}

/// A terminal that is back, or gone while it was at a question or an error.
#[derive(Debug, Clone, PartialEq)]
pub struct Back {
    pub row: Row,
    pub was: String,
    pub gone: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Diff {
    pub changes: Vec<String>,
    /// Newly at a question or an error, as `blocked_rounds` counts it.
    pub bad: Vec<Row>,
    pub back: Vec<Back>,
    /// Changed into `done` from something else.
    pub done: Vec<Row>,
    pub streak: BTreeMap<String, u32>,
}

/// `new` against `old`; none: the first round, which reports nothing.
pub fn diff(old: Option<&Snap>, new: &[Row], blocked_rounds: u32) -> Diff {
    let mut d = Diff::default();
    for r in new.iter().filter(|r| r.state == "blocked") {
        let was = old.and_then(|o| o.rows.iter().find(|o| o.id == r.id));
        let n = match was {
            Some(w) if w.state == "blocked" && w.seq == r.seq => old.and_then(|o| o.streak.get(&r.id)).copied().unwrap_or(0) + 1,
            _ => 0,
        };
        d.streak.insert(r.id.clone(), n);
    }
    let Some(old) = old else {
        d.changes.push("第一次，没有上一轮可比".into());
        return d;
    };
    let find = |rows: &[Row], id: &str| rows.iter().position(|r| r.id == id);
    // With rounds to wait, a question counts once it has stood that many, at the same number.
    let late = |r: &Row| blocked_rounds > 0 && r.state == "blocked" && d.streak.get(&r.id) == Some(&blocked_rounds);
    let soon = |r: &Row| is_bad(&r.state) && (r.state == "error" || blocked_rounds == 0);
    // A question that waited for rounds and was never said is not said to be over either.
    let said = |r: &Row| r.state != "blocked" || blocked_rounds == 0 || old.streak.get(&r.id).is_some_and(|n| *n >= blocked_rounds);
    let gone: Vec<&Row> = old.rows.iter().filter(|o| find(new, &o.id).is_none()).collect();
    for r in &gone {
        d.changes.push(format!("{} 没了", r.name));
    }
    for r in new.iter().filter(|r| find(&old.rows, &r.id).is_none()) {
        let by = if r.by == "-" { String::new() } else { format!("，{} 开的", r.by.rsplit('(').next().unwrap_or("").trim_end_matches(')')) };
        d.changes.push(format!("多了 {}（{}，{}，{}{by}）", r.name, r.fg, label(&kind(r)), short(&r.cwd)));
        if soon(r) {
            d.bad.push(r.clone());
        }
    }
    for b in new {
        let Some(i) = find(&old.rows, &b.id) else { continue };
        let a = &old.rows[i];
        let (ka, kb) = (kind(a), kind(b));
        if ka != kb {
            d.changes.push(format!("{} 从 {} 变成 {}", b.name, sname(&ka), sname(&kb)));
            if soon(b) {
                d.bad.push(b.clone());
            }
            if b.state == "done" {
                d.done.push(b.clone());
            }
            if is_bad(&a.state) && !is_bad(&b.state) && said(a) {
                d.back.push(Back { row: b.clone(), was: a.state.clone(), gone: false });
            }
        } else if b.state == "blocked" && a.seq != b.seq {
            d.changes.push(format!("{} 还是 blocked，状态号从 {} 变成 {}", b.name, a.seq, b.seq));
        }
    }
    for r in new.iter().filter(|r| late(r)) {
        if !d.bad.iter().any(|b| b.id == r.id) {
            d.bad.push(r.clone());
        }
    }
    for r in gone.into_iter().filter(|r| is_bad(&r.state) && said(r)) {
        d.back.push(Back { row: r.clone(), was: r.state.clone(), gone: true });
    }
    d
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub fn row(id: &str, state: &str, seq: &str, fg: &str) -> Row {
        Row { id: id.into(), name: format!("n{id}"), state: state.into(), seq: seq.into(), fg: fg.into(), cwd: "/w".into(), by: "-".into(), ..Row::default() }
    }

    /// A row opened by terminal `by` (or nobody), maybe the Host's own.
    pub fn crew_row(id: &str, state: &str, by: Option<&str>, host: bool) -> Row {
        Row { by: by.map_or("-".into(), |b| format!("1/{b}(x)")), host_agent: host, ..row(id, state, "1", "claude") }
    }

    fn snap(rows: Vec<Row>) -> Snap {
        Snap { rows, ..Snap::default() }
    }

    #[test]
    fn rows_from_ls_as_term_ls_prints_them() {
        let v = json!({"terms": [
            {"id": "term:pty:a", "name": "w", "st": {"state": "working", "seq": 12}, "fg": "claude", "cwd": "/x",
             "by": {"dev": "1", "term": "term:pty:b", "name": "boss"}},
            {"id": "term:pty:b", "name": "b\tq", "fg": "", "cwd": "/a"},
        ]});
        let r = rows_from_ls(&v);
        assert_eq!(r[0], Row { id: "term:pty:a".into(), name: "w".into(), state: "working".into(), seq: "12".into(), fg: "claude".into(), cwd: "/x".into(), by: "1/term:pty:b(boss)".into(), ..Row::default() });
        assert_eq!((r[1].name.as_str(), r[1].state.as_str(), r[1].fg.as_str(), r[1].by.as_str()), ("b q", "-", "-", "-"));
    }

    #[test]
    fn rows_from_ls_reads_host_agent() {
        let v = json!({"terms": [{"id": "h", "host_agent": true}, {"id": "a"}]});
        let r = rows_from_ls(&v);
        assert!(r[0].host_agent && !r[1].host_agent);
    }

    #[test]
    fn rows_from_ls_reads_ask_like() {
        let v = json!({"terms": [
            {"id": "a", "ps": {"app": "rapp"}}, {"id": "b", "ps": {"ask": {"q": 1}}}, {"id": "c", "ps": {"kind": "permission"}},
            {"id": "d", "ps": {"kind": "auth"}}, {"id": "e", "ps": {"kind": "work", "ask": null}}, {"id": "f"},
        ]});
        let r: Vec<bool> = rows_from_ls(&v).iter().map(|r| r.ask_like).collect();
        assert_eq!(r, [true, true, true, true, false, false]);
    }

    #[test]
    fn old_snapshot_reads() {
        let s: Snap = serde_json::from_str(r#"{"rows":[{"id":"a","name":"a","state":"-","seq":"-","fg":"-","cwd":"/","by":"-"}]}"#).unwrap();
        assert!(!s.rows[0].host_agent && !s.rows[0].ask_like);
    }

    #[test]
    fn crew_follows_by_chain() {
        let rows = [
            crew_row("h", "idle", None, true),
            crew_row("a", "idle", Some("h"), false),
            crew_row("b", "idle", Some("a"), false),
            crew_row("c", "idle", None, false),
            crew_row("d", "idle", Some("x"), false),
        ];
        assert_eq!(crew(&rows), ["a".to_string(), "b".into()].into());
    }

    #[test]
    fn crew_empty_without_host() {
        assert!(crew(&[crew_row("a", "idle", Some("b"), false), crew_row("b", "idle", Some("a"), false)]).is_empty());
    }

    #[test]
    fn crew_chain_stops_at_eight_hops() {
        let mut rows = vec![crew_row("h", "idle", None, true)];
        for i in 1..=9 {
            let by = if i == 1 { "h".to_string() } else { format!("r{}", i - 1) };
            rows.push(crew_row(&format!("r{i}"), "idle", Some(&by), false));
        }
        let c = crew(&rows);
        assert!((1..=8).all(|i| c.contains(&format!("r{i}"))) && !c.contains("r9"), "{c:?}");
    }

    #[test]
    fn crew_goes_through_old_rows() {
        let old = [crew_row("a", "blocked", Some("h"), false)];
        let rows = [crew_row("h", "idle", None, true), crew_row("b", "idle", Some("a"), false)];
        assert_eq!(crew_with(&rows, &old), ["a".to_string(), "b".into()].into());
        assert!(crew_with(&[crew_row("x", "idle", None, false)], &old).is_empty(), "no Host now: no crew");
    }

    #[test]
    fn crew_stops_on_loop() {
        let rows = [crew_row("h", "idle", None, true), crew_row("a", "idle", Some("b"), false), crew_row("b", "idle", Some("a"), false)];
        assert!(crew(&rows).is_empty());
    }

    #[test]
    fn shell_names_windows() {
        for s in ["zsh", "pwsh.exe", "PowerShell.EXE", "cmd.exe", "bash"] {
            assert!(is_shell(s), "{s}");
        }
        assert!(!is_shell("claude") && !is_shell("node.exe"));
        assert_eq!(kind(&row("a", "-", "-", "pwsh.exe")), "shell");
        assert_eq!(kind(&row("a", "-", "-", "node")), "run:node");
    }

    #[test]
    fn diff_matches_bin_host() {
        let old = snap(vec![row("1", "working", "1", "claude"), row("2", "blocked", "5", "claude"), row("3", "error", "2", "claude"), row("4", "-", "-", "zsh"), row("5", "blocked", "7", "claude")]);
        let new = vec![row("1", "blocked", "3", "claude"), row("2", "working", "6", "claude"), row("4", "-", "-", "node"), row("5", "blocked", "8", "claude"), row("6", "error", "1", "claude")];
        let d = diff(Some(&old), &new, 0);
        assert_eq!(
            d.changes,
            [
                "n3 没了",
                "多了 n6（claude，error，/w）",
                "n1 从 working 变成 blocked",
                "n2 从 blocked 变成 working",
                "n4 从 空的 shell 变成 在跑 node",
                "n5 还是 blocked，状态号从 7 变成 8",
            ]
        );
        assert_eq!(d.bad.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["6", "1"]);
        assert_eq!(d.back, [Back { row: new[1].clone(), was: "blocked".into(), gone: false }, Back { row: old.rows[2].clone(), was: "error".into(), gone: true }]);
        assert_eq!(counts(&new), "1 个在忙，2 个 blocked，1 个 error，1 个在跑 node");
    }

    #[test]
    fn first_round_reports_nothing() {
        let d = diff(None, &[row("1", "blocked", "3", "claude"), row("2", "error", "1", "x")], 0);
        assert_eq!(d.changes, ["第一次，没有上一轮可比"]);
        assert!(d.bad.is_empty() && d.back.is_empty());
    }

    #[test]
    fn blocked_rounds_waits() {
        let s0 = snap(vec![row("1", "working", "1", "claude")]);
        let r1 = vec![row("1", "blocked", "3", "claude")];
        let d1 = diff(Some(&s0), &r1, 1);
        assert!(d1.bad.is_empty(), "not yet");
        let s1 = Snap { rows: r1.clone(), streak: d1.streak, ..Snap::default() };
        let d2 = diff(Some(&s1), &r1, 1);
        assert_eq!(d2.bad.len(), 1, "it stood one round");
        let s2 = Snap { rows: r1.clone(), streak: d2.streak, ..Snap::default() };
        assert!(diff(Some(&s2), &r1, 1).bad.is_empty(), "said once");
        // Another question resets it.
        let r3 = vec![row("1", "blocked", "4", "claude")];
        assert!(diff(Some(&s2), &r3, 1).bad.is_empty());
        // An error is said at once all the same.
        assert_eq!(diff(Some(&s0), &[row("1", "error", "3", "claude")], 1).bad.len(), 1);
        // Over before it was said: not said to be over.
        assert!(diff(Some(&s1), &[row("1", "idle", "5", "claude")], 1).back.is_empty());
        assert!(diff(Some(&s1), &[], 1).back.is_empty());
        assert_eq!(diff(Some(&s2), &[row("1", "idle", "5", "claude")], 1).back.len(), 1);
    }

    #[test]
    fn short_home() {
        let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap();
        assert_eq!(short(&format!("{home}/x")), "~/x");
        assert_eq!(short(&format!("{home}x")), format!("{home}x"));
    }
}
