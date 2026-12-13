//! `rapp gather add|link|move|ls|watch` (project-canvas spec §6.3): parsing the command line and
//! building the records. What a record leaves out (`id`, `by.device`, `by.who` when not given,
//! `by.name`, `ref.session`) the local service fills before it checks (plan P3); `at` is always set here.

use crate::out::Out;
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Layer {
    Project,
    /// The default (spec §6.3): a wrong guess only shows the writer one more card.
    #[default]
    Personal,
}

impl Layer {
    pub fn word(self) -> &'static str {
        match self {
            Layer::Project => "project",
            Layer::Personal => "personal",
        }
    }

    fn parse(s: &str) -> Result<Layer, String> {
        match s {
            "project" => Ok(Layer::Project),
            "personal" => Ok(Layer::Personal),
            _ => Err(format!("--layer 只能是 project 或 personal，不是：{s}")),
        }
    }
}

/// `add` with options; `scope` is what was written (a name or an id), resolved later.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AddArgs {
    pub scope: String,
    pub layer: Layer,
    pub kind: String,
    pub title: String,
    pub key: Option<String>,
    pub state: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
    pub file: Option<String>,
    pub commit: Option<String>,
    pub src: Option<String>,
    pub at: Option<u64>,
    pub until: Option<u64>,
    pub value: Option<f64>,
    pub unit: Option<String>,
    pub who: Option<String>,
    pub strict: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LsArgs {
    pub scope: String,
    pub layer: Option<Layer>,
    pub kind: Vec<String>,
    /// A prefix of `key` (plan P5).
    pub key: Option<String>,
    /// Seconds back from now.
    pub last: Option<u64>,
    pub md: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// Boxed as `host_cron` does: the other commands are much smaller.
    Add(Box<AddArgs>),
    /// One JSON record a line on stdin; `scope` fills records that have none.
    AddStdin { scope: Option<String>, strict: bool },
    Link { scope: String, from: String, to: String, rel: String, text: Option<String>, layer: Layer, strict: bool },
    Move { id: String, layer: Layer },
    Ls(LsArgs),
    Watch { scope: String },
}

/// Options that take a value, and those that do not.
const VALUED: &[&str] = &[
    "--scope", "--layer", "--kind", "--title", "--key", "--state", "--text", "--url", "--file", "--commit", "--src", "--at",
    "--until", "--value", "--unit", "--who", "--from", "--to", "--rel", "--last",
];
const FLAGS: &[&str] = &["--json", "--strict", "--stdin", "--md"];

/// What each command takes, besides `--json`.
fn takes(sub: &str) -> &'static [&'static str] {
    match sub {
        "add" => &[
            "--scope", "--layer", "--kind", "--title", "--key", "--state", "--text", "--url", "--file", "--commit", "--src", "--at",
            "--until", "--value", "--unit", "--who", "--strict", "--stdin",
        ],
        "link" => &["--scope", "--from", "--to", "--rel", "--text", "--layer", "--strict"],
        "move" => &["--layer"],
        "ls" => &["--scope", "--layer", "--kind", "--key", "--last", "--md"],
        _ => &["--scope"],
    }
}

/// The options as written, in order; a repeated one keeps its last value, except `ls --kind`.
struct Opts {
    vals: Vec<(&'static str, String)>,
    flags: Vec<&'static str>,
    words: Vec<String>,
}

impl Opts {
    fn get(&self, k: &str) -> Option<String> {
        self.vals.iter().rev().find(|(o, _)| *o == k).map(|(_, v)| v.clone())
    }

    fn all(&self, k: &str) -> Vec<String> {
        self.vals.iter().filter(|(o, _)| *o == k).map(|(_, v)| v.clone()).collect()
    }

    fn need(&self, k: &str) -> Result<String, String> {
        self.get(k).ok_or_else(|| format!("要写 {k}"))
    }

    fn has(&self, f: &str) -> bool {
        self.flags.contains(&f)
    }
}

fn opts(sub: &str, args: &[String]) -> Result<Opts, String> {
    let mut o = Opts { vals: vec![], flags: vec![], words: vec![] };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            o.words.push(a.clone());
            continue;
        }
        let known = VALUED.iter().chain(FLAGS).find(|k| **k == a.as_str());
        let Some(&k) = known else { return Err(format!("不认识的选项：{a}")) };
        if k != "--json" && !takes(sub).contains(&k) {
            return Err(format!("gather {sub} 不用 {k}"));
        }
        if FLAGS.contains(&k) {
            o.flags.push(k);
            continue;
        }
        // One that looks like another option is a missing value; "-3" is a value.
        match it.next() {
            Some(v) if !v.starts_with("--") => o.vals.push((k, v.clone())),
            _ => return Err(format!("{k} 后面要写值")),
        }
    }
    Ok(o)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn who(s: String) -> Result<String, String> {
    if matches!(s.as_str(), "host" | "person" | "program") {
        Ok(s)
    } else {
        Err(format!("--who 只能是 host、person 或 program，不是：{s}"))
    }
}

/// `gather add|link|move|ls|watch …`; the bool is `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (sub, rest) = args.split_first().ok_or("要写 add、link、move、ls 或 watch")?;
    let sub = sub.as_str();
    if !matches!(sub, "add" | "link" | "move" | "ls" | "watch") {
        return Err(format!("不认识的命令：gather {sub}"));
    }
    let o = opts(sub, rest)?;
    let json = o.has("--json");
    let strict = o.has("--strict");
    let layer = o.get("--layer").map(|l| Layer::parse(&l)).transpose()?;
    if let Some(w) = o.words.get(usize::from(sub == "move")) {
        return Err(format!("多写了：{w}"));
    }
    let what = match sub {
        "add" if o.has("--stdin") => {
            if let Some((k, _)) = o.vals.iter().find(|(k, _)| *k != "--scope") {
                return Err(format!("用了 --stdin 就不要再写 {k}"));
            }
            What::AddStdin { scope: o.get("--scope"), strict }
        }
        "add" => {
            let t = now();
            let when = |k: &str| o.get(k).map(|v| parse_when(&v, t)).transpose();
            let value = match o.get("--value") {
                None => None,
                Some(v) => Some(v.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or(format!("--value 要写一个数，不是：{v}"))?),
            };
            let unit = o.get("--unit");
            if value.is_some() != unit.is_some() {
                return Err("--value 和 --unit 要一起写".into());
            }
            What::Add(Box::new(AddArgs {
                scope: o.need("--scope")?,
                layer: layer.unwrap_or_default(),
                kind: o.need("--kind")?,
                title: o.need("--title")?,
                key: o.get("--key"),
                state: o.get("--state"),
                text: o.get("--text"),
                url: o.get("--url"),
                file: o.get("--file"),
                commit: o.get("--commit"),
                src: o.get("--src"),
                at: when("--at")?,
                until: when("--until")?,
                value,
                unit,
                who: o.get("--who").map(who).transpose()?,
                strict,
            }))
        }
        "link" => What::Link {
            scope: o.need("--scope")?,
            from: o.need("--from")?,
            to: o.need("--to")?,
            rel: o.get("--rel").unwrap_or_else(|| "depends".into()),
            text: o.get("--text"),
            layer: layer.unwrap_or_default(),
            strict,
        },
        "move" => What::Move {
            id: o.words.first().ok_or("要写记录的 id")?.clone(),
            layer: layer.ok_or("要写 --layer project 或 --layer personal")?,
        },
        "ls" => {
            let md = o.has("--md");
            if md && json {
                return Err("--json 和 --md 只能选一个".into());
            }
            What::Ls(LsArgs {
                scope: o.need("--scope")?,
                layer,
                kind: o.all("--kind"),
                key: o.get("--key"),
                last: o.get("--last").map(|l| parse_last(&l)).transpose()?,
                md,
            })
        }
        _ => What::Watch { scope: o.need("--scope")? },
    };
    Ok((what, json))
}

/// A time on the command line (plan P5): Unix seconds, `now`, or RFC 3339.
pub fn parse_when(s: &str, now: u64) -> Result<u64, String> {
    if s == "now" {
        return Ok(now);
    }
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(n) = s.parse::<u64>() {
            return Ok(n);
        }
    }
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .and_then(|t| u64::try_from(t.timestamp()).ok())
        .ok_or_else(|| format!("时间要写 Unix 秒、now，或像 2026-12-13T20:00:00+09:00 这样，不是：{s}"))
}

/// `--last`: a positive number and m, h, d or w; in seconds.
pub fn parse_last(s: &str) -> Result<u64, String> {
    let bad = || format!("--last 要写成 30m、8h、7d、2w 这样，不是：{s}");
    let unit = match s.chars().last() {
        Some('m') => 60,
        Some('h') => 3600,
        Some('d') => 86_400,
        Some('w') => 604_800,
        _ => return Err(bad()),
    };
    let n = &s[..s.len() - 1];
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    n.parse::<u64>().ok().filter(|&n| n > 0).and_then(|n| n.checked_mul(unit)).ok_or_else(bad)
}

/// Puts `v` under `k` when there is one.
fn put<T: Into<Value>>(m: &mut Map<String, Value>, k: &str, v: Option<T>) {
    if let Some(v) = v {
        m.insert(k.into(), v.into());
    }
}

/// The record `add` sends: only what was given, `at` defaulting to `now`, `by` only with `--who`.
pub fn card(a: &AddArgs, scope_id: &str, now: u64) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("v".into(), json!(1));
    r.insert("at".into(), json!(a.at.unwrap_or(now)));
    r.insert("scope".into(), json!(scope_id));
    r.insert("layer".into(), json!(a.layer.word()));
    r.insert("kind".into(), json!(a.kind));
    r.insert("title".into(), json!(a.title));
    put(&mut r, "key", a.key.clone());
    put(&mut r, "state", a.state.clone());
    put(&mut r, "text", a.text.clone());
    put(&mut r, "until", a.until);
    put(&mut r, "value", a.value);
    put(&mut r, "unit", a.unit.clone());
    put(&mut r, "src", a.src.clone());
    let mut rf = Map::new();
    put(&mut rf, "url", a.url.clone());
    put(&mut rf, "file", a.file.clone());
    put(&mut rf, "commit", a.commit.clone());
    if !rf.is_empty() {
        r.insert("ref".into(), Value::Object(rf));
    }
    if let Some(w) = &a.who {
        r.insert("by".into(), json!({ "who": w }));
    }
    r
}

/// The record `link` sends: `from` → `to` with `rel`, at `now`.
pub fn link(scope_id: &str, from: &str, to: &str, rel: &str, text: Option<&str>, layer: Layer, now: u64) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("v".into(), json!(1));
    r.insert("type".into(), json!("link"));
    r.insert("at".into(), json!(now));
    r.insert("scope".into(), json!(scope_id));
    r.insert("layer".into(), json!(layer.word()));
    r.insert("link".into(), json!({ "from": from, "to": to, "rel": rel }));
    put(&mut r, "text", text);
    r
}

/// `RAPP_TERM`: set but empty is not being in a terminal.
pub fn session_env(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty())
}

/// Not written yet: says so and exits.
pub async fn run(_what: What, json: bool) {
    Out { json }.fail("failed", "还没做好", None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn p(line: &str) -> Result<(What, bool), String> {
        parse(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn parses_add_with_flags() {
        let (w, json) =
            parse(&s(&["add", "--scope", "rapp", "--kind", "delivery", "--title", "做完了", "--state", "done", "--url", "https://x", "--json"]))
                .unwrap();
        assert!(json);
        let What::Add(a) = w else { panic!("not add: {w:?}") };
        assert_eq!(a.layer, Layer::Personal);
        assert_eq!((a.scope.as_str(), a.kind.as_str(), a.title.as_str()), ("rapp", "delivery", "做完了"));
        assert_eq!(a.state.as_deref(), Some("done"));
        assert_eq!(a.url.as_deref(), Some("https://x"));
        assert_eq!((a.key, a.text, a.who, a.at, a.value), (None, None, None, None, None));
        assert!(!a.strict);

        let (w, _) = p("add --scope rapp --kind item --title t --layer project --who host --at 1797150000 --until now --strict").unwrap();
        let What::Add(a) = w else { panic!() };
        assert_eq!(a.layer, Layer::Project);
        assert_eq!(a.who.as_deref(), Some("host"));
        assert_eq!(a.at, Some(1_797_150_000));
        assert!(a.until.is_some_and(|u| u > 1_797_150_000));
        assert!(a.strict);

        assert_eq!(p("add --stdin --scope rapp --strict"), Ok((What::AddStdin { scope: Some("rapp".into()), strict: true }, false)));
        assert_eq!(p("add --stdin --json"), Ok((What::AddStdin { scope: None, strict: false }, true)));
        assert!(p("add --stdin --title t").is_err());
    }

    #[test]
    fn value_needs_unit() {
        assert!(p("add --scope rapp --kind testrun --title t --value 0.93").is_err());
        assert!(p("add --scope rapp --kind testrun --title t --unit %").is_err());
        assert!(p("add --scope rapp --kind testrun --title t --value abc --unit %").is_err());
        let (w, _) = p("add --scope rapp --kind testrun --title t --value 0.93 --unit %").unwrap();
        let What::Add(a) = w else { panic!() };
        assert_eq!((a.value, a.unit.as_deref()), (Some(0.93), Some("%")));
    }

    #[test]
    fn parses_link_move_ls_watch() {
        assert_eq!(
            p("link --scope rapp --from a --to b"),
            Ok((
                What::Link { scope: "rapp".into(), from: "a".into(), to: "b".into(), rel: "depends".into(), text: None, layer: Layer::Personal, strict: false },
                false
            ))
        );
        assert_eq!(
            p("link --scope rapp --from a --to b --rel parent --text 属于 --layer project --json"),
            Ok((
                What::Link { scope: "rapp".into(), from: "a".into(), to: "b".into(), rel: "parent".into(), text: Some("属于".into()), layer: Layer::Project, strict: false },
                true
            ))
        );
        assert_eq!(p("move m1-1797150000-a1b2c3 --layer project"), Ok((What::Move { id: "m1-1797150000-a1b2c3".into(), layer: Layer::Project }, false)));
        assert_eq!(
            p("ls --scope rapp --kind item --kind risk --last 7d --md"),
            Ok((
                What::Ls(LsArgs { scope: "rapp".into(), layer: None, kind: vec!["item".into(), "risk".into()], key: None, last: Some(604_800), md: true }),
                false
            ))
        );
        assert_eq!(
            p("ls --scope free --layer personal --key item: --json"),
            Ok((What::Ls(LsArgs { scope: "free".into(), layer: Some(Layer::Personal), kind: vec![], key: Some("item:".into()), last: None, md: false }), true))
        );
        assert_eq!(p("watch --scope rapp --json"), Ok((What::Watch { scope: "rapp".into() }, true)));
    }

    #[test]
    fn refuses_bad_usage() {
        for bad in [
            "",
            "push --scope rapp",
            "add --kind item --title t",
            "add --scope rapp --kind item",
            "add --scope rapp --title t",
            "add --scope rapp --kind item --title t --layer team",
            "add --scope rapp --kind item --title t --who robot",
            "add --scope rapp --kind item --title t --at 昨天",
            "add --scope rapp --kind item --title t --bogus",
            "add --scope rapp --kind item --title t extra",
            "add --scope --kind item --title t",
            "link --scope rapp --from a",
            "link --from a --to b",
            "move --layer project",
            "move a b --layer project",
            "move a",
            "move a --layer team",
            "ls --scope rapp --json --md",
            "ls --kind item",
            "ls --scope rapp --last 7",
            "ls --scope rapp --title t",
            "watch",
            "watch --scope rapp --md",
        ] {
            assert!(p(bad).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn when_formats() {
        assert_eq!(parse_when("now", 100), Ok(100));
        assert_eq!(parse_when("1797150000", 100), Ok(1_797_150_000));
        assert_eq!(parse_when("2026-12-13T20:00:00+09:00", 100), Ok(1_797_159_600));
        assert_eq!(parse_when("2026-12-13T11:00:00Z", 100), Ok(1_797_159_600));
        assert!(parse_when("昨天", 100).is_err());
        assert!(parse_when("-5", 100).is_err());
        assert!(parse_when("1969-12-31T23:59:59Z", 100).is_err());
        assert_eq!(parse_last("30m"), Ok(1800));
        assert_eq!(parse_last("8h"), Ok(28_800));
        assert_eq!(parse_last("7d"), Ok(604_800));
        assert_eq!(parse_last("2w"), Ok(1_209_600));
        for bad in ["7", "d", "0d", "7y", "-1d", "99999999999999999999w"] {
            assert!(parse_last(bad).is_err(), "{bad}");
        }
    }

    /// What the local service fills before checking (plan P3).
    fn filled(mut r: Map<String, Value>) -> Map<String, Value> {
        r.insert("id".into(), json!("250068177-1797150000-a1b2c3"));
        let by = r.entry("by").or_insert_with(|| json!({})).as_object_mut().unwrap();
        by.insert("device".into(), json!("250068177"));
        by.entry("who").or_insert(json!("person"));
        r
    }

    #[test]
    fn card_shape() {
        let a = AddArgs {
            scope: "rapp".into(),
            kind: "delivery".into(),
            title: "做完了".into(),
            state: Some("done".into()),
            url: Some("https://x".into()),
            ..AddArgs::default()
        };
        let r = card(&a, "proj-1", 1_797_150_000);
        assert_eq!(
            Value::Object(r.clone()),
            json!({"v":1,"at":1_797_150_000u64,"scope":"proj-1","layer":"personal","kind":"delivery","title":"做完了","state":"done","ref":{"url":"https://x"}})
        );
        assert_eq!(rapp_gather::check(&filled(r)).map_err(|b| b.why), Ok(()));

        let a = AddArgs {
            scope: "rapp".into(),
            layer: Layer::Project,
            kind: "testrun".into(),
            title: "回归".into(),
            key: Some("testrun:42".into()),
            text: Some("全过".into()),
            file: Some("report.html".into()),
            commit: Some("499576b4".into()),
            src: Some("ci".into()),
            at: Some(5),
            until: Some(9),
            value: Some(0.93),
            unit: Some("%".into()),
            who: Some("host".into()),
            ..AddArgs::default()
        };
        let r = card(&a, "proj-1", 1_797_150_000);
        assert_eq!(r["at"], json!(5));
        assert_eq!(r["until"], json!(9));
        assert_eq!(r["value"], json!(0.93));
        assert_eq!(r["layer"], json!("project"));
        assert_eq!(r["by"], json!({"who":"host"}));
        assert_eq!(r["ref"], json!({"file":"report.html","commit":"499576b4"}));
        assert_eq!((r["key"].as_str(), r["text"].as_str(), r["src"].as_str(), r["unit"].as_str()), (Some("testrun:42"), Some("全过"), Some("ci"), Some("%")));
        assert_eq!(rapp_gather::check(&filled(r)).map_err(|b| b.why), Ok(()));

        let l = link("proj-1", "item:1", "item:2", "depends", None, Layer::Personal, 7);
        assert_eq!(Value::Object(l.clone()), json!({"v":1,"type":"link","at":7,"scope":"proj-1","layer":"personal","link":{"from":"item:1","to":"item:2","rel":"depends"}}));
        assert!(rapp_gather::is_link(&l));
        assert_eq!(rapp_gather::check(&filled(l)).map_err(|b| b.why), Ok(()));
        let l = link("free", "a", "b", "parent", Some("属于"), Layer::Personal, 7);
        assert_eq!(l["text"], json!("属于"));
        assert_eq!(rapp_gather::check(&filled(l)).map_err(|b| b.why), Ok(()));
    }

    #[test]
    fn empty_rapp_term_is_no_session() {
        assert_eq!(session_env(Some("".into())), None);
        assert_eq!(session_env(None), None);
        assert_eq!(session_env(Some("term:pty:a".into())), Some("term:pty:a".into()));
    }

    #[test]
    fn usage_lists_gather() {
        for v in ["add", "link", "move", "ls", "watch"] {
            assert!(crate::args::USAGE.contains(&format!("\nrapp gather {v} ")), "{v}");
        }
        assert!(crate::args::USAGE.contains("rapp gather add --stdin"));
    }
}
