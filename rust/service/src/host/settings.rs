//! `host_get`, `host_set` and `host_init` (Host settings spec 2026-12-10 §5, §6): the Host's `rapp-host.json` read and
//! changed, and a new Host put to work, for a key-trusted device (`peer.rs`) and the local IPC (`ipc.rs`). The Host's
//! directory is the one the Host component is set to, else its default, also while the component is off. What is
//! written never goes to the log: only which keys, and how it ended.

use super::component::{off_thread_for, term_rows};
use super::serve::{READ_WAIT, SLOW};
use crate::components::Coded;
use crate::forward::{admit, Caller};
use crate::sharing::By;
use crate::state::{Peer, State};
use anyhow::Result;
use chrono::{Local, NaiveDate, NaiveDateTime};
use rapp_net::line::{err, write_json};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_patrol::config::{Config, FILE};
use rapp_patrol::edit::{self, Set};
use rapp_patrol::install::{self, Harness};
use rapp_patrol::profile::{tag, Profile, NAME_MAX};
use rapp_patrol::store::{write_atomic, Store};
use rapp_patrol::tools::{self, PROGRAM_RULE, TOOLS};
use rapp_patrol::terms::Row;
use rapp_patrol::{decide, models, round, scaffold, scope, soul};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

const ID: &str = "host";
/// A write not done in time: it goes on behind, so it may well be done (the app reads again, `hostWriteSlow`).
pub(crate) const WRITE_SLOW: &str = "写得太慢，没等到结果：可能已经写进去了，刷新看看";
/// [`WRITE_SLOW`]'s code: the app checks it to read again.
pub(crate) const WRITE_SLOW_CODE: &str = "hset_write_slow";

/// Words for the app (i18n spec §2.3): the Chinese `say`, and the code that says it in the app's language when there
/// is one (words from elsewhere, `rapp_patrol`'s, have none yet). It reads as its words (`Deref`, `Display`, equal
/// to the same words), as `Why` does: the code only says them again. Used by the other service replies too (diag,
/// labels, AI usage, the center service).
#[derive(Debug, Clone)]
pub struct Said {
    pub say: String,
    pub code: Option<Coded>,
}

impl Said {
    pub fn coded(code: &str, args: Value, say: impl Into<String>) -> Said {
        Said { say: say.into(), code: Some(Coded::new(code, args)) }
    }

    /// `{"ok":false,"error":say,"code":…,"args":{…}}` (no `code` without one).
    pub fn err(&self) -> Value {
        let mut v = err(&self.say);
        if let Some(c) = &self.code {
            (v["code"], v["args"]) = (json!(c.code), c.args.clone());
        }
        v
    }

    /// `field` = the words into `v`, `<field>_code` / `<field>_args` beside them.
    pub fn put(&self, v: &mut Value, field: &str) {
        v[field] = json!(self.say);
        if let Some(c) = &self.code {
            v[format!("{field}_code")] = json!(c.code);
            v[format!("{field}_args")] = c.args.clone();
        }
    }
}

impl PartialEq for Said {
    fn eq(&self, o: &Said) -> bool {
        self.say == o.say
    }
}

impl PartialEq<&str> for Said {
    fn eq(&self, o: &&str) -> bool {
        self.say == *o
    }
}

impl PartialEq<String> for Said {
    fn eq(&self, o: &String) -> bool {
        self.say == *o
    }
}

impl std::ops::Deref for Said {
    type Target = str;
    fn deref(&self) -> &str {
        &self.say
    }
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.say)
    }
}

impl From<String> for Said {
    fn from(say: String) -> Said {
        Said { say, code: None }
    }
}

impl From<&str> for Said {
    fn from(say: &str) -> Said {
        Said { say: say.into(), code: None }
    }
}

/// The failure reply of coded words.
pub(crate) fn fail(code: &str, args: Value, say: &str) -> Value {
    Said::coded(code, args, say).err()
}

/// `{FILE} 读不了：{e}`.
fn unreadable(e: impl std::fmt::Display) -> Said {
    Said::coded("hset_file_unreadable", json!({"file": FILE, "error": e.to_string()}), format!("{FILE} 读不了：{e}"))
}

/// `{FILE} 不是合法的 JSON：{e}`.
fn bad_json(e: impl std::fmt::Display) -> Said {
    Said::coded("hset_file_bad_json", json!({"file": FILE, "error": e.to_string()}), format!("{FILE} 不是合法的 JSON：{e}"))
}

/// 「Host 目录还不在」.
fn no_host_dir() -> Value {
    fail("hset_no_dir", json!({}), "Host 目录还不在")
}

/// rApp's `local/` of this service (its device key, trust, audit, IPC token): what the Host is kept off.
fn data_local() -> PathBuf {
    rapp_net::config::local(&rapp_net::config::home())
}

/// `out` of a `host_set`: one that ran out of time says it may have been written.
fn slow_write(out: Value) -> Value {
    if out["error"] == SLOW {
        fail(WRITE_SLOW_CODE, json!({}), WRITE_SLOW)
    } else {
        out
    }
}
/// Neither set nor default: the Host component names no directory and the device has no id.
pub const NO_DIR: &str = "no host dir";
/// The note of the `config` step when the profile was there already.
pub const KEPT: &str = "已有档案，没改";
/// [`KEPT`]'s code.
pub const KEPT_CODE: &str = "hset_kept";
/// The steps of `host_init` on files, in their order; `component` comes last.
const FILE_STEPS: [&str; 4] = ["dir", "config", "docs", "skills"];

/// The Host's first line after `host_init`: the component sends it once the Host is there, then deletes it.
pub(super) fn greet_path(dir: &Path) -> PathBuf {
    Store::of(dir).root.join("greet")
}

/// The first line; `call` is how the Host calls its owner, else 东家.
fn greet_line(call: Option<&str>) -> String {
    let who = call.filter(|c| !c.is_empty()).unwrap_or("东家");
    format!("你刚上岗。读 MISSION.md、CORE.md、SOUL.md，然后用你自己的口吻跟{who}打个招呼，一两句就好")
}

/// The Host component's start command as set; none when it names none.
pub(crate) fn host_start(state: &State) -> Vec<String> {
    let list = state.components.list_json();
    let item = list.as_array().into_iter().flatten().find(|c| c["id"] == ID);
    item.and_then(|c| c["config"]["start"].as_array()).into_iter().flatten().filter_map(|w| w.as_str().map(String::from)).collect()
}

/// The Host's directory: the Host component's `dir`, else its default (`<data root>/agent/<device id>`).
pub(crate) fn host_dir(state: &State) -> Option<PathBuf> {
    let list = state.components.list_json();
    let set = list.as_array().into_iter().flatten().find(|c| c["id"] == ID).and_then(|c| c["config"]["dir"].as_str().map(PathBuf::from));
    set.or_else(|| {
        let id = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone().filter(|id| !id.is_empty())?;
        Some(state.own_name.data_root()?.join("agent").join(id))
    })
}

/// `f` off the async threads, or `SLOW` after `READ_WAIT`.
async fn within<T: Send + 'static>(f: impl FnOnce() -> Result<T, Said> + Send + 'static) -> Result<T, Said> {
    off_thread_for(READ_WAIT, f).await.unwrap_or_else(|| Err(Said::coded(super::serve::SLOW_CODE, json!({}), SLOW)))
}

fn reply(r: Result<Value, Said>) -> Value {
    r.unwrap_or_else(|e| e.err())
}

// ---- host_get ----

pub async fn get(state: &Arc<State>) -> Value {
    let Some(dir) = host_dir(state) else { return err(NO_DIR) };
    let home = rapp_net::config::user_home().unwrap_or_default();
    let start = host_start(state);
    let approved = super::cron::approved_path(state);
    let program = start.first().map(|p| rapp_term::gate::split::prog_name(p).to_ascii_lowercase()).unwrap_or_default();
    let maze_dir = dir.clone();
    let mut v = reply(
        within(move || {
            let mut v = get_at(&dir, &home, &start)?;
            // The scheduled jobs (cron spec §7); a `cron.json` that cannot be read leaves the rest as it is.
            v["cron"] = super::cron::view(&dir, approved.as_deref()).unwrap_or_else(|e| json!({"error": e}));
            if let Some(list) = model_list(&home, &start) {
                v["model_list"] = list;
            }
            Ok(v)
        })
        .await,
    );
    // The maze (host roles and maze spec §11): also when the component is off or the Host has no role. A center service
    // that keeps it waiting leaves it out: the settings page then shows no status line.
    if v["error"].is_null() {
        let view = tokio::time::timeout(MAZE_WAIT, super::maze::run::view_now(state, &maze_dir, &program)).await;
        if let Ok(m) = view {
            v["maze"] = m;
        }
    }
    v
}

/// The most `host_get` waits for the maze's view.
const MAZE_WAIT: std::time::Duration = std::time::Duration::from_secs(4);

/// `rapp-host.json` of `dir` as it is and its revision (both null when there is none); the table of AI tools, each
/// with whether it is found for `home`; and the programs found (`harnesses`): the table's, then the one `start`
/// runs when the table does not have it.
fn get_at(dir: &Path, home: &Path, start: &[String]) -> Result<Value, Said> {
    let on_path = |p: &str| crate::ai_usage::config::on_path(p, home);
    let table: Vec<Value> = TOOLS
        .iter()
        .map(|t| json!({"program": t.program, "name": t.name, "skills": t.skills.place(), "found": on_path(t.program)}))
        .collect();
    let mut harnesses: Vec<String> = TOOLS.iter().filter(|t| on_path(t.program)).map(|t| t.program.to_string()).collect();
    let own = start.first().map(|p| rapp_term::pty::fg::prog_name(p));
    if let Some(p) = own.filter(|p| tools::find(p).is_none() && tools::valid_program(p) && on_path(p)) {
        harnesses.push(p);
    }
    let (config, rev) = match std::fs::read(dir.join(FILE)) {
        Ok(b) => {
            let v: Value = serde_json::from_slice(&b).map_err(bad_json)?;
            (v, json!(tag(&b)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Value::Null, Value::Null),
        Err(e) => return Err(unreadable(e)),
    };
    let last = round::last_round(dir).filter(|r| r.epoch > 0).map(|r| json!({"at": r.at, "epoch": r.epoch}));
    let (ask_file, ask_open) = match config.is_null() {
        true => (Value::Null, Value::Null),
        false => asks(dir),
    };
    let soul = match soul::read(dir) {
        Ok(s) => soul::json(&s),
        Err(e) => json!({"error": e}),
    };
    let models = models_json(dir, !config.is_null());
    let scope = match scope::read(dir) {
        Ok(s) => scope_json(&s),
        Err(e) => json!({"error": e}),
    };
    Ok(json!({
        "ok": true, "dir": dir, "config": config, "rev": rev, "harnesses": harnesses, "tools": table,
        "round": last, "ask_file": ask_file, "ask_open": ask_open, "soul": soul, "models": models, "scope": scope,
    }))
}

/// The models the Host's own AI tool lists (SF-261214-02), when it is one with a list of its own (opencode, agy) and
/// the list is read; none otherwise, and the app chooses from its own table.
fn model_list(home: &Path, start: &[String]) -> Option<Value> {
    use super::harness_models::{json, list, PROGS, WAIT};
    let first = start.first()?;
    let prog = rapp_term::pty::fg::prog_name(first);
    let prog = PROGS.into_iter().find(|p| *p == prog)?;
    // Started by its path: that one.
    let given = Path::new(first);
    let exe = match given.is_absolute() && given.is_file() {
        true => given.to_path_buf(),
        false => crate::ai_usage::config::find_program(prog, home)?,
    };
    Some(json(prog, &list(&exe, WAIT)?))
}

/// MODELS.md as `host_get` gives it (model tier spec §5); a Host's directory that has none gets the draft first.
fn models_json(dir: &Path, host: bool) -> Value {
    if host {
        if let Err(e) = models::ensure_draft(dir) {
            return json!({"error": e});
        }
    }
    match models::read(dir) {
        Ok(v) => models::json(&v),
        Err(e) => json!({"error": e}),
    }
}

/// The ASK file in use (its old name while only that one is there) and how many of its items wait for the owner, as
/// the patrol reads them; nulls when the config cannot be read.
fn asks(dir: &Path) -> (Value, Value) {
    let Ok(cfg) = Config::load(dir) else { return (Value::Null, Value::Null) };
    let open = cfg
        .file(dir, &cfg.files.decide)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or(0, |t| decide::parse(&t).iter().filter(|i| !i.done).count());
    (json!(cfg.file_name(dir, &cfg.files.decide)), json!(open))
}

// ---- host_set ----

/// What `host_set` asks, the avatar decoded.
struct SetReq {
    rev: Option<String>,
    set: Option<Value>,
    call: Option<String>,
    avatar: Option<Vec<u8>>,
    install: Option<String>,
    /// The soul matrix's `{rev, levels}`: sent alone.
    soul: Option<Value>,
    /// The model policy's `{rev, rows?, uses?, confirm?}`: sent alone.
    models: Option<Value>,
    /// The scope's `{rev, text}`: sent alone.
    scope: Option<Value>,
}

impl SetReq {
    /// The keys it changes, for the log: never what they are set to.
    fn keys(&self) -> Vec<String> {
        let mut k: Vec<String> = self.set.as_ref().and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
        let given = [("call", self.call.is_some()), ("avatar", self.avatar.is_some()), ("install", self.install.is_some()), ("soul", self.soul.is_some()), ("models", self.models.is_some()), ("scope", self.scope.is_some())];
        for (name, given) in given {
            if given {
                k.push(name.into());
            }
        }
        k
    }
}

fn decode(avatar: Option<&str>) -> Result<Option<Vec<u8>>, Said> {
    let bad = || Said::coded("hset_avatar_not_base64", json!({}), "头像不是 base64");
    avatar.map(|a| data_encoding::BASE64.decode(a.as_bytes()).map_err(|_| bad())).transpose()
}

async fn set(state: &State, op: Op, by: Value) -> Value {
    let Op::HostSet { rev, set, call, avatar, install, soul, models, scope } = op else { return err("unknown op") };
    let r = match decode(avatar.as_deref()) {
        Ok(avatar) => SetReq { rev, set, call, avatar, install, soul, models, scope },
        Err(e) => return e.err(),
    };
    let mut fields = by;
    fields["keys"] = json!(r.keys());
    let out = match host_dir(state) {
        Some(dir) if r.models.is_some() => reply(within(move || Ok(models_at(&dir, r))).await),
        Some(dir) if r.soul.is_some() => reply(within(move || Ok(soul_at(&dir, r, Local::now().naive_local()))).await),
        Some(dir) if r.scope.is_some() => reply(within(move || Ok(scope_at(&dir, r))).await),
        Some(dir) => reply(within(move || Ok(set_at(&dir, r, Local::now().date_naive()))).await),
        None => err(NO_DIR),
    };
    let out = slow_write(out);
    fields["result"] = json!(match (out["ok"] == true, out["error"] == "stale") {
        (true, _) => "ok",
        (_, true) => "stale",
        _ => "failed",
    });
    state.log.event(if out["ok"] == true { Lvl::Info } else { Lvl::Warn }, "host_set", fields);
    out
}

/// `host_set` in `dir`: the avatar, then `set` (at `rev`) and/or `call`, then the skills.
fn set_at(dir: &Path, r: SetReq, today: NaiveDate) -> Value {
    let harness = match r.install.as_deref().map(|h| Harness::parse(h).ok_or(PROGRAM_RULE)).transpose() {
        Ok(h) => h,
        Err(e) => return fail("hset_program_rule", json!({}), e),
    };
    let mut set = r.set;
    // The Host's name is saved on one line (rapp_net::name); the rest of `set` as it came.
    if let Some(n) = set.as_mut().and_then(|s| s.get_mut("profile")).and_then(|p| p.get_mut("name")).filter(|n| n.is_string()) {
        *n = json!(rapp_net::name::one_line(n.as_str().unwrap_or_default()));
    }
    if (set.is_some() || r.avatar.is_some()) && r.rev.is_none() {
        return err("rev required");
    }
    // The picture is written only after the config naming it was taken: a stale or bad request leaves both as they were.
    if let Some(bytes) = &r.avatar {
        let name = match edit::avatar_name(bytes) {
            Ok(n) => n,
            Err(e) => return err(&e),
        };
        let s = set.get_or_insert_with(|| json!({}));
        if !s.is_object() {
            return fail("hset_set_not_object", json!({}), "要改的内容得是一个对象");
        }
        if !s["profile"].is_object() {
            s["profile"] = match profile_now(dir) {
                Ok(p) => p,
                Err(e) => return e.err(),
            };
        }
        s["profile"]["avatar"] = json!(name);
    }
    if let (Some(set), Some(rev)) = (&set, &r.rev) {
        match edit::set(dir, rev, set, today) {
            Ok(Set::Done { .. }) => {}
            Ok(Set::Stale { rev, config }) => return json!({"ok": false, "error": "stale", "rev": rev, "config": config}),
            Err(e) => return err(&e),
        }
    }
    if let Some(bytes) = &r.avatar {
        if let Err(e) = edit::save_avatar(dir, bytes) {
            return err(&e);
        }
    }
    if let Some(call) = &r.call {
        if let Err(e) = edit::set_call(dir, call, today) {
            return err(&e);
        }
    }
    let mut warnings = Vec::new();
    if let Some(h) = harness {
        match install::install(dir, &h, Some(&data_local())) {
            Ok(i) => warnings = i.warnings,
            Err(e) => return err(&e),
        }
    }
    let mut out = json!({"ok": true, "rev": edit::rev(dir).ok()});
    // What the install could not add to the tool's settings: said, the write done (review I1).
    if !warnings.is_empty() {
        out["warnings"] = json!(warnings);
    }
    out
}

/// `host_set` with `soul` in `dir` (soul matrix spec §5): SOUL.md only, at its own revision; `now` is local time.
fn soul_at(dir: &Path, r: SetReq, now: NaiveDateTime) -> Value {
    if r.set.is_some() || r.call.is_some() || r.avatar.is_some() || r.install.is_some() || r.models.is_some() || r.scope.is_some() {
        return fail("hset_soul_alone", json!({}), "灵魂矩阵要单独写");
    }
    let Some(s) = r.soul else { return err("unknown op") };
    let Some(rev) = s["rev"].as_str() else { return err("rev required") };
    let Some(given) = s["levels"].as_object() else { return fail("hset_levels_not_object", json!({}), "levels 要是一个对象") };
    let mut levels = soul::Levels::new();
    for (k, n) in given {
        match n.as_u64().and_then(|n| u8::try_from(n).ok()) {
            Some(n) => levels.insert(k.clone(), n),
            None => return fail("hset_level_range", json!({"key": k}), &format!("{k} 的档位要是 1 到 5 的整数")),
        };
    }
    if !dir.is_dir() {
        return no_host_dir();
    }
    match soul::set(dir, rev, &levels, now) {
        Ok(soul::Write::Done(s)) => json!({"ok": true, "soul": soul::json(&s)}),
        Ok(soul::Write::Stale(s)) => json!({"ok": false, "error": "stale", "soul": soul::json(&s)}),
        Err(e) => err(&e),
    }
}

/// `host_set` with `models` in `dir` (model tier spec §5): MODELS.md only, at its own revision. `rows` and `uses` rewrite
/// their part of the file; `confirm` then records the rows in it as the owner's.
fn models_at(dir: &Path, r: SetReq) -> Value {
    if r.set.is_some() || r.call.is_some() || r.avatar.is_some() || r.install.is_some() || r.soul.is_some() || r.scope.is_some() {
        return fail("hset_models_alone", json!({}), "模型策略要单独写");
    }
    let Some(m) = r.models else { return err("unknown op") };
    let Some(rev) = m["rev"].as_str() else { return err("rev required") };
    let rows = match m.get("rows") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => match a.iter().map(models::Row::of_json).collect::<Result<Vec<_>, _>>() {
            Ok(rows) => Some(rows),
            Err(e) => return err(&e),
        },
        Some(_) => return fail("hset_rows_not_list", json!({}), "rows 要是一个列表"),
    };
    let uses = match m.get("uses") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return fail("hset_uses_not_text", json!({}), "uses 要是文字"),
    };
    let flag = |k: &str| match m.get(k) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(Said::coded("hset_flag_not_bool", json!({"key": k}), format!("{k} 要是 true 或 false"))),
    };
    let (confirm, drop_unreadable) = match (flag("confirm"), flag("drop_unreadable")) {
        (Ok(c), Ok(d)) => (c, d),
        (Err(e), _) | (_, Err(e)) => return e.err(),
    };
    if !dir.is_dir() {
        return no_host_dir();
    }
    match models::set(dir, rev, &models::Change { rows, uses, confirm, drop_unreadable }) {
        Ok(models::Write::Done(v)) => json!({"ok": true, "models": models::json(&v)}),
        Ok(models::Write::Stale(v)) => json!({"ok": false, "error": "stale", "models": models::json(&v)}),
        Err(e) => err(&e),
    }
}

/// The scope as `host_get` and `host_set` give it: `{file, rev, text}`.
fn scope_json(s: &scope::Scope) -> Value {
    json!({"file": s.file, "rev": s.rev, "text": s.text})
}

/// `host_set` with `scope` in `dir` (who-directory spec §5.5): the 「## 范围」 section of CORE.md only, at the file's
/// revision; every other byte stays.
fn scope_at(dir: &Path, r: SetReq) -> Value {
    if r.set.is_some() || r.call.is_some() || r.avatar.is_some() || r.install.is_some() || r.soul.is_some() || r.models.is_some() {
        return fail("hset_scope_alone", json!({}), "范围要单独写");
    }
    let Some(s) = r.scope else { return err("unknown op") };
    let Some(rev) = s["rev"].as_str() else { return err("rev required") };
    let Some(text) = s["text"].as_str() else { return fail("hset_scope_not_text", json!({}), "范围要是文字") };
    if !dir.is_dir() {
        return no_host_dir();
    }
    match scope::set(dir, rev, text) {
        Ok(scope::Write::Done(s)) => json!({"ok": true, "scope": scope_json(&s)}),
        Ok(scope::Write::Stale(s)) => json!({"ok": false, "error": "stale", "scope": scope_json(&s)}),
        Err(e) => err(&e),
    }
}

/// A scope just written goes into the directory at once (who-directory spec §5.5), behind the reply: a slow or absent
/// center service never holds the settings page. The next patrol round copies it anyway.
fn sync_scope(state: &Arc<State>) {
    let Some(dir) = host_dir(state) else { return };
    let state = state.clone();
    tokio::spawn(async move {
        let fields = match crate::who::sync_host(&state, &dir).await {
            Ok(wrote) => json!({"ok": true, "wrote": wrote}),
            Err(why) => json!({"ok": false, "why": why}),
        };
        let lvl = if fields["ok"] == true { Lvl::Info } else { Lvl::Warn };
        state.log.event(lvl, "host_scope_sync", fields);
    });
}

/// The `profile` of `rapp-host.json` as it is; none is an empty one.
fn profile_now(dir: &Path) -> Result<Value, Said> {
    let b = std::fs::read(dir.join(FILE)).map_err(unreadable)?;
    let v: Value = serde_json::from_slice(&b).map_err(bad_json)?;
    Ok(match &v["profile"] {
        p @ Value::Object(_) => p.clone(),
        _ => json!({}),
    })
}

// ---- host_init ----

/// What `host_init` asks, checked.
struct InitReq {
    dir: PathBuf,
    harness: Harness,
    /// As given: the program of the start command.
    program: String,
    name: String,
    since: NaiveDate,
    /// `name`, `since`, `call` and the first version as `rapp-host.json` has them.
    profile: Value,
    avatar: Option<Vec<u8>>,
}

/// Checks what `host_init` was given, before anything is written: why not is the `dir` step's.
fn check_init(op: Op, today: NaiveDate) -> Result<InitReq, Said> {
    let Op::HostInit { dir, harness, name, since, call, avatar, note } = op else { return Err("unknown op".into()) };
    let h = Harness::parse(&harness).ok_or_else(|| Said::coded("hset_tool_program_rule", json!({}), format!("AI 工具的{PROGRAM_RULE}")))?;
    let path = PathBuf::from(&dir);
    if !path.is_absolute() || dir.chars().any(char::is_control) {
        return Err(Said::coded("hset_dir_not_full", json!({}), "目录要写完整的路径"));
    }
    // Saved on one line (rapp_net::name): a line break from an input method is a space.
    let name = rapp_net::name::one_line(&name);
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(Said::coded("hset_name_rule", json!({"max": NAME_MAX}), format!("名字要写，最多 {NAME_MAX} 个字")));
    }
    let mut profile = json!({"name": name, "since": since});
    if let Some(c) = call.filter(|c| !c.is_empty()) {
        profile["call"] = json!(c);
    }
    // 第 1 版, on the day the Host starts.
    if let Some(n) = note {
        profile["versions"] = json!([{"since": since, "note": n}]);
    }
    let p = Profile::parse(&profile, today)?;
    let since = p.since.ok_or_else(|| Said::coded("hset_since_required", json!({}), "入职日要写"))?;
    Ok(InitReq { dir: path, harness: h, program: harness, name, since, profile, avatar: decode(avatar.as_deref())? })
}

/// One step of `host_init` on files; a note when it did not do what it does.
fn file_step(step: &str, r: &InitReq, rows: &[Row], today: NaiveDate) -> Result<Option<Said>, Said> {
    let mkdir_failed = |e: std::io::Error| Said::coded("hset_mkdir_failed", json!({"error": e.to_string()}), format!("建不了目录：{e}"));
    match step {
        "dir" => std::fs::create_dir_all(&r.dir).map(|_| None).map_err(mkdir_failed),
        "config" => config_step(r, rows, today),
        "docs" => {
            let mut written = scaffold::scaffold(&r.dir)?;
            written.extend(models::ensure_draft(&r.dir)?);
            // The patrol wakes nobody for the Host's own new rules.
            round::refresh_rules(&r.dir, &written)?;
            Ok(None)
        }
        "skills" => install::install(&r.dir, &r.harness, Some(&data_local()))
            .map(|i| (!i.warnings.is_empty()).then(|| Said::from(i.warnings.join("；"))))
            .map_err(Said::from),
        _ => Err("unknown step".into()),
    }
}

/// `rapp-host.json`: written with the profile where there is none, given the profile where it has none, else left as it
/// is. Then the Host's first line, to the owner as the profile calls them.
fn config_step(r: &InitReq, rows: &[Row], today: NaiveDate) -> Result<Option<Said>, Said> {
    let mut note = None;
    match std::fs::read(r.dir.join(FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            round::init(&r.dir, rows, &r.name, r.since)?;
            if r.profile.get("call").is_some() || r.profile.get("versions").is_some() || r.avatar.is_some() {
                write_profile(r, today)?;
                // Part of the first round's file: it wakes nobody.
                round::refresh_rules(&r.dir, &[r.dir.join(FILE)])?;
            }
        }
        Err(e) => return Err(unreadable(e)),
        Ok(b) => {
            let v: Value = serde_json::from_slice(&b).map_err(bad_json)?;
            if v.get("profile").is_some_and(|p| !p.is_null()) {
                note = Some(Said::coded(KEPT_CODE, json!({}), KEPT));
            } else {
                write_profile(r, today)?;
            }
        }
    }
    let call = Config::load(&r.dir).ok().and_then(|c| c.profile).and_then(|p| p.call);
    write_atomic(&greet_path(&r.dir), greet_line(call.as_deref()).as_bytes())?;
    Ok(note)
}

/// The profile of `r` into `rapp-host.json`, its avatar written beside it.
fn write_profile(r: &InitReq, today: NaiveDate) -> Result<(), Said> {
    let mut p = r.profile.clone();
    if let Some(bytes) = &r.avatar {
        p["avatar"] = json!(edit::save_avatar(&r.dir, bytes)?);
    }
    match edit::set(&r.dir, &edit::rev(&r.dir)?, &json!({"profile": p}), today)? {
        Set::Done { .. } => Ok(()),
        Set::Stale { .. } => Err(Said::coded("hset_file_changed", json!({"file": FILE}), format!("{FILE} 刚被改过，再上岗一次"))),
    }
}

/// One step as `host_init` answers it: `note` / `why` with their codes (`note_code`, `why_code` and their args).
fn step_json(step: &str, r: &Result<Option<Said>, Said>) -> Value {
    let mut v = json!({"step": step, "ok": r.is_ok()});
    match r {
        Ok(Some(note)) => note.put(&mut v, "note"),
        Err(why) => why.put(&mut v, "why"),
        Ok(None) => {}
    }
    v
}

async fn init(state: &Arc<State>, op: Op, by: Value) -> Value {
    let today = Local::now().date_naive();
    let mut steps = Vec::new();
    let done = 'steps: {
        let r = match check_init(op, today) {
            Ok(r) => Arc::new(r),
            Err(why) => {
                steps.push(step_json("dir", &Err(why)));
                break 'steps false;
            }
        };
        let rows = Arc::new(term_rows(state).await);
        for step in FILE_STEPS {
            let (r, rows) = (r.clone(), rows.clone());
            let out = within(move || file_step(step, &r, &rows, today)).await;
            steps.push(step_json(step, &out));
            if out.is_err() {
                break 'steps false;
            }
        }
        let out = component_step(state, &r, by.clone()).await;
        steps.push(step_json("component", &out));
        out.is_ok()
    };
    let mut fields = by;
    fields["ok"] = json!(done);
    if let Some(failed) = steps.iter().find(|s| s["ok"] != true) {
        fields["step"] = failed["step"].clone();
    }
    state.log.event(if done { Lvl::Info } else { Lvl::Warn }, "host_init", fields);
    json!({"ok": done, "steps": steps})
}

/// Antigravity's default session settings for a Host:
/// - `toolPermission: "request-review"` keeps the Host out of `always-proceed` even when
///   `~/.gemini/antigravity-cli/settings.json` sets it;
/// - `agentMode: "accept-edits"` + `enableTerminalSandbox: false` avoids agy's OS terminal sandbox blocking
///   `rapp` from reaching `<local>/ipc.token` and `<local>/ipc.sock` (which otherwise fails with
///   "本机的 rApp 服务没有在运行"), while still auto-approving workspace edits;
/// - `permissions.allow: ["command(rapp)"]` lets `rapp` CLI run without prompting while every other shell
///   command still asks for approval.
const AGY_DEFAULT_SETTINGS: &str = r#"{"agentMode":"accept-edits","enableTerminalSandbox":false,"toolPermission":"request-review","permissions":{"allow":["command(rapp)"]}}"#;

/// The default start command for `program`.
fn default_start(program: &str) -> Vec<String> {
    if rapp_term::pty::fg::prog_name(program).eq_ignore_ascii_case("agy") {
        vec![program.to_string(), "--settings".into(), AGY_DEFAULT_SETTINGS.into()]
    } else {
        vec![program.to_string()]
    }
}

/// The Host component on, set to the Host's directory, its harness and the patrol; its line to send now and again kept.
/// The terminal is called as the Host when that name can be a terminal's, else as before.
async fn component_step(state: &Arc<State>, r: &InitReq, by: Value) -> Result<Option<Said>, Said> {
    let list = state.components.list_json();
    let Some(item) = list.as_array().into_iter().flatten().find(|c| c["id"] == ID) else {
        return Err(Said::coded("hset_no_component", json!({}), "这台设备没有 Host 组件"));
    };
    let now = &item["config"];
    let mut config = json!({"dir": r.dir, "start": default_start(&r.program), "patrol": true});
    if rapp_term::id::session_name(&r.name).as_deref() == Some(r.name.as_str()) {
        config["name"] = json!(r.name);
    } else if let Some(n) = now["name"].as_str() {
        config["name"] = json!(n);
    }
    if !now["say"].is_null() {
        config["say"] = now["say"].clone();
    }
    let out = state.components.set(state, ID, Some(true), Some(config), item["rev"].as_u64(), by).await;
    match out["ok"] == true {
        true => Ok(None),
        false => Err(Said {
            say: out["error"].as_str().unwrap_or("failed").to_string(),
            code: out["code"].as_str().map(|c| Coded::new(c, out["args"].clone())),
        }),
    }
}

// ---- requests ----

/// The answer to `op` (`host_get`, `host_set`, `host_init`, `host_cron` or `host_act`) for whoever `by` says (an object of log
/// fields).
pub async fn answer(state: &Arc<State>, op: Op, by: Value) -> Value {
    match op {
        Op::HostGet => get(state).await,
        op @ Op::HostSet { .. } => {
            let scope = matches!(op, Op::HostSet { scope: Some(_), .. });
            let out = set(state, op, by).await;
            if scope && out["ok"] == true {
                sync_scope(state);
            }
            out
        }
        op @ Op::HostInit { .. } => init(state, op, by).await,
        op @ Op::HostAct { .. } => super::act::answer(state, op, by).await,
        op @ Op::HostCron { .. } => {
            let local = by["by"] == "local";
            let act = match &op {
                Op::HostCron { act, job, .. } => json!({"act": act, "job": job}),
                _ => Value::Null,
            };
            let out = super::cron::answer(state, host_dir(state), op, local, &by).await;
            let mut fields = by;
            (fields["act"], fields["job"], fields["ok"]) = (act["act"].clone(), act["job"].clone(), json!(out["ok"] == true));
            state.log.event(if out["ok"] == true { Lvl::Info } else { Lvl::Warn }, "host_cron", fields);
            out
        }
        _ => err("unknown op"),
    }
}

/// The request of an IPC command `{"cmd":"host_get"|"host_set"|"host_init"|"host_cron"|"host_act",…}`: the same fields as
/// the request.
pub fn op_of(cmd: &Value) -> Result<Op, String> {
    let mut v = cmd.clone();
    v["op"] = cmd["cmd"].clone();
    match serde_json::from_value(v) {
        Ok(op @ (Op::HostGet | Op::HostSet { .. } | Op::HostInit { .. } | Op::HostCron { .. } | Op::HostAct { .. })) => Ok(op),
        _ => Err("bad request".into()),
    }
}

/// The local IPC's: the user of this device.
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    match op_of(cmd) {
        Ok(op) => answer(state, op, By::Local.fields(json!({}))).await,
        Err(e) => err(&e),
    }
}

/// From another device: a key-trusted one only, as `host_profile`.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &Peer, op: Op) -> Result<()> {
    let r = match admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        Ok(_) => answer(state, op, By::Remote(peer).fields(json!({}))).await,
        Err(d) => {
            let ev = match op {
                Op::HostGet => "host_get_refused",
                Op::HostSet { .. } => "host_set_refused",
                Op::HostCron { .. } => "host_cron_refused",
                Op::HostAct { .. } => "host_act_refused",
                _ => "host_init_refused",
            };
            state.log.event(Lvl::Warn, ev, By::Remote(peer).fields(json!({"reason": d.as_str()})));
            err(d.as_str())
        }
    };
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Review: a write past its time goes on behind; the answer says so, in the app's words too.
    #[test]
    fn a_slow_write_says_it_may_be_written() {
        let out = super::slow_write(err(SLOW));
        assert_eq!(out, json!({"ok": false, "error": WRITE_SLOW, "code": "hset_write_slow", "args": {}}));
        assert!(WRITE_SLOW.contains("可能已经写进去了"));
        assert_eq!(super::slow_write(err("别的")), err("别的"));
        let dart = include_str!("../../../../gui/lib/host_settings_model.dart");
        assert!(dart.contains(&format!("'{WRITE_SLOW}'")), "hostWriteSlow in host_settings_model.dart");
        assert!(dart.contains(&format!("'{SLOW}'")), "an older service's words too");
    }

    use super::*;
    use rapp_patrol::names::DOCS;

    const FIXTURE: &str = "{\n  \"version\": 1,\n  \"every_minutes\": 15,\n  \"max_events\": 50\n}\n";

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()
    }

    fn host(text: &str) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(FILE), text).unwrap();
        t
    }

    fn req(rev: Option<&str>, set: Option<Value>) -> SetReq {
        SetReq { rev: rev.map(String::from), set, call: None, avatar: None, install: None, soul: None, models: None, scope: None }
    }

    fn init_op(dir: &Path, harness: &str, call: Option<&str>) -> Op {
        Op::HostInit {
            dir: dir.to_string_lossy().into(),
            harness: harness.into(),
            name: "小汇".into(),
            since: "2026-12-10".into(),
            call: call.map(String::from),
            avatar: None,
            note: None,
        }
    }

    /// The file steps as `init` runs them, on this thread.
    fn init_files(op: Op) -> Vec<Value> {
        let r = match check_init(op, today()) {
            Ok(r) => r,
            Err(why) => return vec![step_json("dir", &Err(why))],
        };
        let mut steps = Vec::new();
        for step in FILE_STEPS {
            let out = file_step(step, &r, &[], today());
            steps.push(step_json(step, &out));
            if out.is_err() {
                break;
            }
        }
        steps
    }

    #[test]
    fn get_without_config() {
        let t = tempfile::tempdir().unwrap();
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        assert_eq!((&v["ok"], &v["config"], &v["rev"]), (&json!(true), &Value::Null, &Value::Null), "{v}");
        assert_eq!(v["dir"], json!(t.path()));
        assert!(v["harnesses"].is_array());
    }

    #[cfg(unix)]
    #[test]
    fn model_list_is_the_own_tools_list() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("opencode");
        std::fs::write(&exe, "#!/bin/sh\necho opencode/claude-opus-5-5\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let v = model_list(t.path(), &[exe.to_string_lossy().into_owned(), "--a".into()]).unwrap();
        assert_eq!(v, json!({"prog": "opencode", "models": [{"id": "opencode/claude-opus-5-5", "name": null}]}));
        // A tool of one maker has none: the app's table is its list.
        let claude = t.path().join("claude");
        std::fs::copy(&exe, &claude).unwrap();
        assert_eq!(model_list(t.path(), &[claude.to_string_lossy().into_owned()]), None);
        assert_eq!(model_list(t.path(), &[]), None);
    }

    #[test]
    fn get_lists_the_table_and_the_own_program() {
        let t = tempfile::tempdir().unwrap();
        let bin = t.path().join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join(if cfg!(windows) { "zqtool.exe" } else { "zqtool" }), "").unwrap();
        let v = get_at(t.path(), t.path(), &["/x/zqtool".into(), "--a".into()]).unwrap();
        let tools = v["tools"].as_array().unwrap();
        let rows: Vec<_> = tools.iter().map(|r| (r["program"].as_str().unwrap(), r["name"].as_str().unwrap(), r["skills"].as_str().unwrap())).collect();
        assert_eq!(
            rows,
            [
                ("claude", "Claude Code", ".claude/skills"),
                ("codex", "Codex", "AGENTS.md"),
                ("opencode", "OpenCode", "AGENTS.md"),
                ("agy", "Antigravity", ".agents/skills"),
                ("dsh-tui", "DeepSeek Harness", ".agents/skills")
            ]
        );
        let h = v["harnesses"].as_array().unwrap();
        assert_eq!(h.last(), Some(&json!("zqtool")), "{v}");
        for r in tools {
            assert_eq!(r["found"].as_bool().unwrap(), h.contains(&r["program"]), "{r}");
        }
        // One not found is not listed, nor one that is no program's name.
        for start in [vec!["zqgone".to_string()], vec!["zq tool".into()], vec![]] {
            let v = get_at(t.path(), t.path(), &start).unwrap();
            assert!(v["harnesses"].as_array().unwrap().iter().all(|p| rapp_patrol::tools::find(p.as_str().unwrap()).is_some()), "{v}");
        }
    }

    #[test]
    fn init_agy_and_one_of_the_users() {
        let t = tempfile::tempdir().unwrap();
        let steps = init_files(init_op(&t.path().join("a"), "agy", None));
        assert!(steps.iter().all(|s| s["ok"] == true), "{steps:?}");
        assert!(t.path().join("a/.agents/skills/rapp-host-patrol/SKILL.md").is_file());
        let steps = init_files(init_op(&t.path().join("q"), "qwen", None));
        assert!(steps.iter().all(|s| s["ok"] == true), "{steps:?}");
        assert!(t.path().join("q/AGENTS.md").is_file());
    }

    #[test]
    fn get_round_and_open_asks() {
        let t = host(FIXTURE);
        // No round yet, no ASK.md yet: no round, nothing open.
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        assert_eq!((&v["round"], &v["ask_open"], &v["ask_file"]), (&Value::Null, &json!(0), &json!("ASK.md")), "{v}");
        let store = Store::of(t.path()).root;
        std::fs::create_dir_all(&store).unwrap();
        let round = json!({"at": "2026-12-11 09:30", "epoch": 1_800_000_000u64, "who": "component", "line": "ok"});
        std::fs::write(store.join(round::ROUND), round.to_string()).unwrap();
        std::fs::write(t.path().join("ASK.md"), "# ASK\n\n- [ ] 一\n- [x] 二 答复：好\n- [ ] 三\n  - [ ] 缩进的不算\n").unwrap();
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        assert_eq!(v["round"], json!({"at": "2026-12-11 09:30", "epoch": 1_800_000_000u64}), "{v}");
        assert_eq!(v["ask_open"], 2);
        // The old Chinese name is the one in use while only it is there.
        let old = host(FIXTURE);
        std::fs::write(old.path().join("等你定.md"), "- [ ] 一\n").unwrap();
        let v = get_at(old.path(), old.path(), &[]).unwrap();
        assert_eq!((&v["ask_open"], &v["ask_file"]), (&json!(1), &json!("等你定.md")), "{v}");
        // Without rapp-host.json there is nothing to count.
        let none = tempfile::tempdir().unwrap();
        let v = get_at(none.path(), none.path(), &[]).unwrap();
        assert_eq!((&v["round"], &v["ask_open"], &v["ask_file"]), (&Value::Null, &Value::Null, &Value::Null), "{v}");
    }

    #[test]
    fn set_then_get_rev_matches() {
        let t = host(FIXTURE);
        let got = get_at(t.path(), t.path(), &[]).unwrap();
        let rev = got["rev"].as_str().unwrap().to_string();
        assert_eq!(got["config"]["every_minutes"], 15);
        let r = set_at(t.path(), req(Some(&rev), Some(json!({"every_minutes": 30}))), today());
        assert_eq!(r["ok"], true, "{r}");
        let again = get_at(t.path(), t.path(), &[]).unwrap();
        assert_eq!(again["rev"], r["rev"]);
        assert_ne!(again["rev"], json!(rev));
        assert_eq!((&again["config"]["every_minutes"], &again["config"]["max_events"]), (&json!(30), &json!(50)));
    }

    fn soul_req(soul: Value) -> SetReq {
        SetReq { soul: Some(soul), ..req(None, None) }
    }

    fn noon() -> NaiveDateTime {
        today().and_hms_opt(12, 0, 0).unwrap()
    }

    #[test]
    fn get_and_set_the_soul() {
        let t = host(FIXTURE);
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        let s = &v["soul"];
        assert_eq!((&s["file"], s["levels"].as_object().unwrap().len()), (&json!("SOUL.md"), 12), "{v}");
        assert!(s["levels"].as_object().unwrap().values().all(Value::is_null));
        let rev = s["rev"].as_str().unwrap().to_string();
        let out = soul_at(t.path(), soul_req(json!({"rev": rev, "levels": {"brevity": 4}})), noon());
        assert_eq!((&out["ok"], &out["soul"]["levels"]["brevity"]), (&json!(true), &json!(4)), "{out}");
        let again = get_at(t.path(), t.path(), &[]).unwrap();
        assert_eq!(again["soul"], out["soul"]);
        assert!(std::fs::read_to_string(t.path().join("SOUL.md")).unwrap().contains("<!-- brevity=4 -->"));
        // rapp-host.json is not touched.
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
        // At the old revision: stale, with SOUL.md as it is now.
        let stale = soul_at(t.path(), soul_req(json!({"rev": rev, "levels": {"brevity": 2}})), noon());
        assert_eq!((&stale["ok"], &stale["error"], &stale["soul"]), (&json!(false), &json!("stale"), &out["soul"]), "{stale}");
    }

    fn models_req(models: Value) -> SetReq {
        SetReq { models: Some(models), ..req(None, None) }
    }

    fn models_rev(dir: &Path) -> String {
        get_at(dir, dir, &[]).unwrap()["models"]["rev"].as_str().unwrap().to_string()
    }

    #[test]
    fn get_writes_the_models_draft_once() {
        let t = host(FIXTURE);
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        let m = &v["models"];
        assert_eq!((&m["file"], m["rows"].as_array().unwrap().len(), &m["draft"], &m["confirmed"]), (&json!("MODELS.md"), 16, &json!(true), &json!(false)), "{v}");
        assert_eq!(m["rows"][1], json!({"vendor": "anthropic", "model": "claude-opus-5-5", "effort": "H", "tier": "strong"}));
        assert!(m["uses"].as_str().unwrap().contains("写代码：强"), "{m}");
        assert_eq!(m["errors"], json!([]));
        // rapp-host.json is not touched.
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
        // The Host's own version stays, and is no longer the draft.
        std::fs::write(t.path().join("MODELS.md"), "| Anthropic | claude-opus-5-5 | H | 强 |\n| x | y | H | 什么 |\n").unwrap();
        let m = get_at(t.path(), t.path(), &[]).unwrap()["models"].clone();
        assert_eq!((m["rows"].as_array().unwrap().len(), &m["draft"], &m["uses"]), (1, &json!(false), &Value::Null), "{m}");
        assert_eq!((&m["errors"][0]["line"], &m["errors"][0]["text"]), (&json!(2), &json!("| x | y | H | 什么 |")));
        // Not a Host's directory yet: nothing written.
        let bare = tempfile::tempdir().unwrap();
        let m = get_at(bare.path(), bare.path(), &[]).unwrap()["models"].clone();
        assert_eq!((&m["rows"], &m["draft"]), (&json!([]), &json!(false)));
        assert!(!bare.path().join("MODELS.md").exists());
    }

    #[test]
    fn set_models_at_rev_and_confirm() {
        let t = host(FIXTURE);
        let rev = models_rev(t.path());
        let rows = json!([{"vendor": "Anthropic", "model": "claude-opus-5-5", "effort": "high", "tier": "强"}]);
        let out = models_at(t.path(), models_req(json!({"rev": rev, "rows": rows, "uses": "- 都用强", "confirm": true})));
        assert_eq!((&out["ok"], &out["models"]["confirmed"], &out["models"]["rows"][0]["effort"]), (&json!(true), &json!(true), &json!("H")), "{out}");
        assert_eq!(out["models"]["uses"], "- 都用强");
        assert!(t.path().join(".rapp-host/models-confirmed").is_file());
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE, "rapp-host.json is not touched");
        assert_eq!(get_at(t.path(), t.path(), &[]).unwrap()["models"], out["models"]);
        // At the old revision: stale, with MODELS.md as it is now, and nothing written.
        let stale = models_at(t.path(), models_req(json!({"rev": rev, "rows": [], "confirm": true})));
        assert_eq!((&stale["ok"], &stale["error"], &stale["models"]), (&json!(false), &json!("stale"), &out["models"]), "{stale}");
        // The Host edits a row: no longer confirmed.
        let text = std::fs::read_to_string(t.path().join("MODELS.md")).unwrap().replace("| H | 强 |", "| M | 强 |");
        std::fs::write(t.path().join("MODELS.md"), text).unwrap();
        let m = get_at(t.path(), t.path(), &[]).unwrap()["models"].clone();
        assert_eq!(m["confirmed"], false, "{m}");
        // A bare confirm takes the file as it is.
        let out = models_at(t.path(), models_req(json!({"rev": m["rev"], "confirm": true})));
        assert_eq!((&out["ok"], &out["models"]["confirmed"], &out["models"]["rows"][0]["effort"]), (&json!(true), &json!(true), &json!("M")), "{out}");
    }

    /// Rows are not written over lines the device could not read, unless the request says to drop them
    /// (「删掉读不懂的行」 sends `drop_unreadable`).
    #[test]
    fn set_models_drops_unread_lines_only_when_asked() {
        let t = host(FIXTURE);
        std::fs::write(t.path().join("MODELS.md"), "| Anthropic | claude-opus-5-5 | H | 强 |\n| x | y | H | 什么 |\n\n| 别的 | 表 |\n").unwrap();
        let rev = models_rev(t.path());
        let rows = json!([{"vendor": "anthropic", "model": "claude-opus-5-5", "effort": "H", "tier": "strong"}]);
        let out = models_at(t.path(), models_req(json!({"rev": rev, "rows": rows})));
        assert!(out["ok"] == false && out["error"].as_str().unwrap().contains("读不懂"), "{out}");
        assert_eq!(models_rev(t.path()), rev);
        assert_eq!(models_at(t.path(), models_req(json!({"rev": rev, "rows": rows, "drop_unreadable": "yes"})))["ok"], false);
        let out = models_at(t.path(), models_req(json!({"rev": rev, "rows": rows, "drop_unreadable": true})));
        assert_eq!((&out["ok"], &out["models"]["errors"]), (&json!(true), &json!([])), "{out}");
        // Only the bad line went; the other table stays.
        let text = std::fs::read_to_string(t.path().join("MODELS.md")).unwrap();
        assert!(!text.contains("| x | y |") && text.contains("| 别的 | 表 |"), "{text}");
    }

    #[test]
    fn models_alone_and_well_formed() {
        let t = host(FIXTURE);
        let rev = models_rev(t.path());
        let ok = json!({"rev": rev, "confirm": true});
        assert_eq!(models_at(t.path(), SetReq { call: Some("峻哥".into()), ..models_req(ok.clone()) })["ok"], false);
        assert_eq!(models_at(t.path(), SetReq { soul: Some(json!({"rev": "x", "levels": {}})), ..models_req(ok.clone()) })["ok"], false);
        let with_models = SetReq { models: Some(ok.clone()), ..soul_req(json!({"rev": "x", "levels": {}})) };
        assert_eq!(soul_at(t.path(), with_models, noon())["ok"], false);
        let bad_rows = [json!({"rev": rev, "rows": "x"}), json!({"rev": rev, "rows": [{"vendor": "a", "model": "b", "effort": "H"}]})];
        let bad = [json!({"confirm": true}), json!({"rev": rev, "confirm": "yes"}), json!({"rev": rev, "uses": 3}), json!({"rev": rev})];
        for b in bad_rows.iter().chain(&bad) {
            let out = models_at(t.path(), models_req(b.clone()));
            assert_eq!(out["ok"], false, "{b}: {out}");
        }
        assert!(!t.path().join(".rapp-host/models-confirmed").exists());
        assert_eq!(models_rev(t.path()), rev);
        // Not into a directory that is not there.
        let gone = t.path().join("gone");
        assert_eq!(models_at(&gone, models_req(ok))["ok"], false);
        assert!(!gone.exists());
        // Only which keys go to the log.
        assert_eq!(models_req(json!({"rev": rev})).keys(), vec!["models".to_string()]);
    }

    fn scope_req(scope: Value) -> SetReq {
        SetReq { scope: Some(scope), ..req(None, None) }
    }

    /// The scope (who-directory spec §5.5): read with host_get, written at CORE.md's revision; only the section changes.
    #[test]
    fn scope_get_and_set() {
        let t = host(FIXTURE);
        let core = "# 责任\n\n开头。\n\n## 东家的习惯\n\n- x\n";
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        let s = &v["scope"];
        assert_eq!((&s["file"], &s["text"]), (&json!("CORE.md"), &json!("")), "{v}");
        let rev = s["rev"].as_str().unwrap().to_string();
        let out = scope_at(t.path(), scope_req(json!({"rev": rev, "text": "公司电脑，跑 A 公司的项目"})));
        assert_eq!((&out["ok"], &out["scope"]["text"]), (&json!(true), &json!("公司电脑，跑 A 公司的项目")), "{out}");
        assert_eq!(get_at(t.path(), t.path(), &[]).unwrap()["scope"], out["scope"]);
        // CORE.md only gained the section; rapp-host.json is not touched.
        let now = std::fs::read_to_string(t.path().join("CORE.md")).unwrap();
        assert_eq!(now, "# 责任\n\n开头。\n\n## 范围\n\n公司电脑，跑 A 公司的项目\n\n## 东家的习惯\n\n- x\n");
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
        // At the old revision: stale, with the scope as it is now, and nothing written.
        let stale = scope_at(t.path(), scope_req(json!({"rev": rev, "text": "个人电脑"})));
        assert_eq!((&stale["ok"], &stale["error"], &stale["scope"]), (&json!(false), &json!("stale"), &out["scope"]), "{stale}");
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), now);
        // CORE.md that cannot be read: {error}, the rest of host_get as it was.
        std::fs::write(t.path().join("CORE.md"), [0xff, 0xfe]).unwrap();
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        assert!(v["scope"]["error"].is_string() && v["ok"] == true, "{v}");
    }

    #[test]
    fn scope_alone_and_well_formed() {
        let t = host(FIXTURE);
        let rev = get_at(t.path(), t.path(), &[]).unwrap()["scope"]["rev"].as_str().unwrap().to_string();
        let ok = json!({"rev": rev, "text": "公司电脑"});
        assert_eq!(scope_at(t.path(), SetReq { call: Some("峻哥".into()), ..scope_req(ok.clone()) })["ok"], false);
        assert_eq!(scope_at(t.path(), SetReq { soul: Some(json!({"rev": "x", "levels": {}})), ..scope_req(ok.clone()) })["ok"], false);
        assert_eq!(scope_at(t.path(), SetReq { models: Some(json!({"rev": "x"})), ..scope_req(ok.clone()) })["ok"], false);
        assert_eq!(soul_at(t.path(), SetReq { scope: Some(ok.clone()), ..soul_req(json!({"rev": "x", "levels": {}})) }, noon())["ok"], false);
        assert_eq!(models_at(t.path(), SetReq { scope: Some(ok.clone()), ..models_req(json!({"rev": "x"})) })["ok"], false);
        for bad in [json!({"text": "公司电脑"}), json!({"rev": rev}), json!({"rev": rev, "text": 3}), json!({"rev": rev, "text": "公司\n## 别的"})] {
            let out = scope_at(t.path(), scope_req(bad.clone()));
            assert_eq!(out["ok"], false, "{bad}: {out}");
        }
        assert!(!t.path().join("CORE.md").exists());
        // Not into a directory that is not there.
        let gone = t.path().join("gone");
        assert_eq!(scope_at(&gone, scope_req(ok))["ok"], false);
        assert!(!gone.exists());
        // Only which keys go to the log.
        assert_eq!(scope_req(json!({"rev": rev})).keys(), vec!["scope".to_string()]);
    }

    #[test]
    fn soul_alone_and_well_formed() {
        let t = host(FIXTURE);
        let rev = get_at(t.path(), t.path(), &[]).unwrap()["soul"]["rev"].as_str().unwrap().to_string();
        let ok = json!({"rev": rev, "levels": {"humor": 2}});
        let with_set = SetReq { set: Some(json!({"every_minutes": 30})), rev: Some("x".into()), ..soul_req(ok.clone()) };
        assert_eq!(soul_at(t.path(), with_set, noon())["ok"], false);
        assert_eq!(soul_at(t.path(), SetReq { call: Some("峻哥".into()), ..soul_req(ok.clone()) }, noon())["ok"], false);
        for bad in [json!({"levels": {"humor": 2}}), json!({"rev": rev, "levels": {"humor": 9}}), json!({"rev": rev, "levels": {"humor": "2"}}), json!({"rev": rev, "levels": {"nosuch": 2}}), json!({"rev": rev})] {
            let out = soul_at(t.path(), soul_req(bad.clone()), noon());
            assert_eq!(out["ok"], false, "{bad}: {out}");
        }
        assert!(!t.path().join("SOUL.md").exists());
        // Not into a directory that is not there.
        let gone = t.path().join("gone");
        assert_eq!(soul_at(&gone, soul_req(ok), noon())["ok"], false);
        assert!(!gone.exists());
    }

    #[test]
    fn set_stale_reply() {
        let t = host(FIXTURE);
        let r = set_at(t.path(), req(Some("nope"), Some(json!({"every_minutes": 30}))), today());
        assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("stale")), "{r}");
        assert_eq!(r["config"]["every_minutes"], 15);
        assert_eq!(r["rev"], get_at(t.path(), t.path(), &[]).unwrap()["rev"]);
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
        // `set` without the revision it was read at is not taken.
        assert_eq!(set_at(t.path(), req(None, Some(json!({"every_minutes": 30}))), today()), err("rev required"));
    }

    #[test]
    fn set_stale_or_bad_with_avatar_writes_nothing() {
        let t = host(FIXTURE);
        let jpg = vec![0xff, 0xd8, 0xff, 0xe0, 0];
        std::fs::write(t.path().join("avatar.jpg"), &jpg).unwrap();
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let rev = get_at(t.path(), t.path(), &[]).unwrap()["rev"].as_str().unwrap().to_string();
        let cases = [
            (req(Some("nope"), None), "stale"),
            (req(Some(&rev), Some(json!({"nosuchkey": 1}))), "bad key"),
            (req(Some(&rev), Some(json!({"every_minutes": "x"}))), "invalid result"),
        ];
        for (r, what) in cases {
            let out = set_at(t.path(), SetReq { avatar: Some(png.clone()), ..r }, today());
            assert_eq!(out["ok"], false, "{what}: {out}");
            assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE, "{what}");
            assert_eq!(std::fs::read(t.path().join("avatar.jpg")).unwrap(), jpg, "{what}");
            assert!(!t.path().join("avatar.png").exists(), "{what}");
        }
    }

    /// Review I1: settings the install cannot add to are said, and the write is still done.
    #[test]
    fn an_install_says_what_it_could_not_add() {
        let t = host(FIXTURE);
        std::fs::create_dir_all(t.path().join(".claude")).unwrap();
        std::fs::write(t.path().join(".claude/settings.json"), "{broken").unwrap();
        let out = set_at(t.path(), SetReq { install: Some("claude".into()), ..req(None, None) }, today());
        assert_eq!(out["ok"], true, "{out}");
        assert!(out["warnings"][0].as_str().is_some_and(|w| w.contains("读不懂")), "{out}");
        let steps = InitReq { dir: t.path().to_path_buf(), harness: Harness::parse("claude").unwrap(), program: "claude".into(), name: "H".into(), since: today(), profile: json!({}), avatar: None };
        assert!(file_step("skills", &steps, &[], today()).unwrap().is_some_and(|n| n.say.contains("读不懂") && n.code.is_none()));
    }

    #[test]
    fn set_avatar_call_and_install() {
        let t = host(FIXTURE);
        let rev = get_at(t.path(), t.path(), &[]).unwrap()["rev"].as_str().unwrap().to_string();
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let r = SetReq { avatar: Some(png.clone()), call: Some("峻哥".into()), install: Some("claude".into()), ..req(Some(&rev), None) };
        let out = set_at(t.path(), r, today());
        assert_eq!(out["ok"], true, "{out}");
        let v = get_at(t.path(), t.path(), &[]).unwrap();
        assert_eq!(v["config"]["profile"], json!({"avatar": "avatar.png", "call": "峻哥"}));
        assert_eq!(v["rev"], out["rev"]);
        assert_eq!(std::fs::read(t.path().join("avatar.png")).unwrap(), png);
        assert!(t.path().join(".claude/skills").is_dir());
        // The call alone takes no revision.
        let out = set_at(t.path(), SetReq { call: Some(String::new()), ..req(None, None) }, today());
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(get_at(t.path(), t.path(), &[]).unwrap()["config"]["profile"], json!({"avatar": "avatar.png"}));
        let bad = set_at(t.path(), SetReq { install: Some("x;rm".into()), ..req(None, None) }, today());
        assert_eq!(bad["ok"], false, "{bad}");
        assert!(bad["error"].as_str().unwrap().contains("程序名"), "{bad}");
        // One the table does not have: its skills go into AGENTS.md.
        let out = set_at(t.path(), SetReq { install: Some("gemini".into()), ..req(None, None) }, today());
        assert_eq!(out["ok"], true, "{out}");
        assert!(std::fs::read_to_string(t.path().join("AGENTS.md")).unwrap().contains(install::BEGIN));
    }

    #[test]
    fn init_never_overwrites() {
        let text = "{\n  \"version\": 1,\n  \"profile\": {\"name\": \"老汇\", \"since\": \"2026-11-01\"}\n}\n";
        let t = host(text);
        std::fs::write(t.path().join("CORE.md"), "我的").unwrap();
        let steps = init_files(init_op(t.path(), "claude", Some("峻哥")));
        assert_eq!(steps.len(), 4, "{steps:?}");
        assert!(steps.iter().all(|s| s["ok"] == true), "{steps:?}");
        assert_eq!(steps[1]["note"], KEPT);
        assert_eq!((&steps[1]["note_code"], &steps[1]["note_args"]), (&json!("hset_kept"), &json!({})), "{steps:?}");
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), text);
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), "我的");
        // The Host greets whom its own profile names: nobody, so 东家.
        assert!(std::fs::read_to_string(greet_path(t.path())).unwrap().contains("跟东家打个招呼"));
    }

    #[test]
    fn init_fresh_dir() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("agent").join("7");
        let steps = init_files(init_op(&dir, "claude", Some("峻哥")));
        assert_eq!(steps.iter().map(|s| s["step"].as_str().unwrap()).collect::<Vec<_>>(), FILE_STEPS);
        assert!(steps.iter().all(|s| s["ok"] == true && s.get("note").is_none()), "{steps:?}");
        let v: Value = serde_json::from_slice(&std::fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"], json!({"name": "小汇", "since": "2026-12-10", "call": "峻哥"}));
        Config::parse_at(&v, today()).unwrap();
        for (new, _) in DOCS {
            assert!(dir.join(new).is_file(), "{new}");
        }
        assert!(dir.join(".claude/skills").is_dir());
        // The model policy's draft, as the first round's: it wakes nobody either.
        assert!(models::read(&dir).unwrap().draft);
        let greet = std::fs::read_to_string(greet_path(&dir)).unwrap();
        assert_eq!(greet, "你刚上岗。读 MISSION.md、CORE.md、SOUL.md，然后用你自己的口吻跟峻哥打个招呼，一两句就好");
        // The new documents wake nobody: the patrol takes them as they are.
        assert_eq!(round::view_rules(&dir).unwrap(), Vec::<String>::new());
    }

    /// name-line: the Host's name is saved on one line, whichever way it is written.
    #[test]
    fn the_name_is_saved_on_one_line() {
        let t = host(FIXTURE);
        let rev = get_at(t.path(), t.path(), &[]).unwrap()["rev"].as_str().unwrap().to_string();
        let out = set_at(t.path(), req(Some(&rev), Some(json!({"profile": {"name": "小三\u{2028}xi 小加", "since": "2026-12-01"}}))), today());
        assert_eq!(out["ok"], true, "{out}");
        let bytes = std::fs::read(t.path().join(FILE)).unwrap();
        assert!(!bytes.windows(3).any(|w| w == [0xe2, 0x80, 0xa8]), "{}", String::from_utf8_lossy(&bytes));
        assert_eq!(get_at(t.path(), t.path(), &[]).unwrap()["config"]["profile"]["name"], "小三 xi 小加");
        assert_eq!(Config::load(t.path()).unwrap().profile.unwrap().name.as_deref(), Some("小三 xi 小加"));
        // 上岗 too.
        let dir = tempfile::tempdir().unwrap();
        let op = Op::HostInit {
            dir: dir.path().join("h").to_string_lossy().into(),
            harness: "claude".into(),
            name: " 小三\u{2028}xi\r\n小加\t".into(),
            since: "2026-12-10".into(),
            call: None,
            avatar: None,
            note: None,
        };
        let r = check_init(op, today()).unwrap();
        assert_eq!((r.name.as_str(), &r.profile["name"]), ("小三 xi 小加", &json!("小三 xi 小加")));
        let blank = Op::HostInit { dir: dir.path().join("b").to_string_lossy().into(), harness: "claude".into(), name: "\u{2028}\n".into(), since: "2026-12-10".into(), call: None, avatar: None, note: None };
        assert!(check_init(blank, today()).is_err());
    }

    #[test]
    fn init_first_version() {
        // 上岗 gives the first version's note (empty by default): a new profile starts with version 1 on the day it starts.
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("h");
        let op = |dir: &Path, note: Option<&str>| Op::HostInit {
            dir: dir.to_string_lossy().into(),
            harness: "claude".into(),
            name: "小汇".into(),
            since: "2026-12-10".into(),
            call: None,
            avatar: None,
            note: note.map(String::from),
        };
        let steps = init_files(op(&dir, Some("先管巡检")));
        assert!(steps.iter().all(|s| s["ok"] == true), "{steps:?}");
        let v: Value = serde_json::from_slice(&std::fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"], json!({"name": "小汇", "since": "2026-12-10", "versions": [{"since": "2026-12-10", "note": "先管巡检"}]}));
        Config::parse_at(&v, today()).unwrap();
        // An empty note is still version 1.
        let empty = t.path().join("e");
        init_files(op(&empty, Some("")));
        let v: Value = serde_json::from_slice(&std::fs::read(empty.join(FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"]["versions"], json!([{"since": "2026-12-10", "note": ""}]));
        // A file without a profile gets the new one, versions and all.
        let bare = host(FIXTURE);
        init_files(op(bare.path(), Some("")));
        let v: Value = serde_json::from_slice(&std::fs::read(bare.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"]["versions"], json!([{"since": "2026-12-10", "note": ""}]));
        // A profile already there is kept as it is.
        let text = "{\n  \"version\": 1,\n  \"profile\": {\"name\": \"老汇\", \"since\": \"2026-11-01\"}\n}\n";
        let kept = host(text);
        let steps = init_files(op(kept.path(), Some("新的")));
        assert_eq!(steps[1]["note"], KEPT);
        assert_eq!(std::fs::read_to_string(kept.path().join(FILE)).unwrap(), text);
        // Without a note (a directory move takes the profile as it is): no versions.
        let moved = t.path().join("m");
        init_files(op(&moved, None));
        let v: Value = serde_json::from_slice(&std::fs::read(moved.join(FILE)).unwrap()).unwrap();
        assert!(v["profile"].get("versions").is_none(), "{v}");
        // A note longer than a version's is refused before anything is written.
        let long = t.path().join("l");
        let steps = init_files(op(&long, Some(&"字".repeat(61))));
        assert_eq!((&steps[0]["step"], &steps[0]["ok"]), (&json!("dir"), &json!(false)), "{steps:?}");
        assert!(!long.exists());
    }

    #[test]
    fn init_bad_harness() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("h");
        let steps = init_files(init_op(&dir, "a b", None));
        assert_eq!(steps.len(), 1);
        assert_eq!((&steps[0]["step"], &steps[0]["ok"]), (&json!("dir"), &json!(false)));
        assert!(steps[0]["why"].as_str().unwrap().contains("程序名"), "{steps:?}");
        assert_eq!((&steps[0]["why_code"], &steps[0]["why_args"]), (&json!("hset_tool_program_rule"), &json!({})), "{steps:?}");
        assert!(!dir.exists());
        // Neither a relative directory nor a date to come.
        let rel = init_files(init_op(Path::new("rel"), "claude", None));
        assert_eq!((&rel[0]["ok"], &rel[0]["why"], &rel[0]["why_code"]), (&json!(false), &json!("目录要写完整的路径"), &json!("hset_dir_not_full")));
        let later = Op::HostInit {
            dir: dir.to_string_lossy().into(),
            harness: "codex".into(),
            name: "小汇".into(),
            since: "2099-01-01".into(),
            call: None,
            avatar: None,
            note: None,
        };
        assert_eq!(init_files(later)[0]["ok"], false);
    }

    /// i18n spec §2.3: a failure of `host_set` says its code (and blanks) beside the Chinese.
    #[test]
    fn set_failures_carry_codes() {
        let t = host(FIXTURE);
        let soul = soul_at(t.path(), SetReq { soul: Some(json!({"rev": "r", "levels": {"warm": "x"}})), ..req(None, None) }, noon());
        assert_eq!(soul, json!({"ok": false, "error": "warm 的档位要是 1 到 5 的整数", "code": "hset_level_range", "args": {"key": "warm"}}));
        let flag = models_at(t.path(), SetReq { models: Some(json!({"rev": "r", "confirm": "yes"})), ..req(None, None) });
        assert_eq!(flag, json!({"ok": false, "error": "confirm 要是 true 或 false", "code": "hset_flag_not_bool", "args": {"key": "confirm"}}));
        let gone = scope_at(&t.path().join("none"), SetReq { scope: Some(json!({"rev": "r", "text": "x"})), ..req(None, None) });
        assert_eq!(gone, json!({"ok": false, "error": "Host 目录还不在", "code": "hset_no_dir", "args": {}}));
        let broken = host("{broken");
        let e = get_at(broken.path(), broken.path(), &[]).unwrap_err();
        assert!(e.say.starts_with("rapp-host.json 不是合法的 JSON："), "{e:?}");
        let c = e.code.unwrap();
        assert_eq!((c.code.as_str(), &c.args["file"]), ("hset_file_bad_json", &json!("rapp-host.json")));
        assert_eq!(e.say, format!("rapp-host.json 不是合法的 JSON：{}", c.args["error"].as_str().unwrap()));
        assert_eq!(decode(Some("!!")).unwrap_err().err()["code"], "hset_avatar_not_base64");
    }

    #[test]
    fn ipc_commands_are_the_requests() {
        assert_eq!(op_of(&json!({"cmd": "host_get", "device": "d"})), Ok(Op::HostGet));
        assert_eq!(
            op_of(&json!({"cmd": "host_set", "call": "峻哥"})),
            Ok(Op::HostSet { rev: None, set: None, call: Some("峻哥".into()), avatar: None, install: None, soul: None, models: None, scope: None })
        );
        assert!(matches!(op_of(&json!({"cmd": "host_set", "models": {"rev": "r", "confirm": true}})), Ok(Op::HostSet { models: Some(_), .. })));
        assert!(matches!(op_of(&json!({"cmd": "host_set", "soul": {"rev": "r", "levels": {}}})), Ok(Op::HostSet { soul: Some(_), .. })));
        assert!(matches!(op_of(&json!({"cmd": "host_set", "scope": {"rev": "r", "text": "公司电脑"}})), Ok(Op::HostSet { scope: Some(_), .. })));
        assert!(op_of(&json!({"cmd": "host_init", "dir": "/h"})).is_err());
        assert!(op_of(&json!({"cmd": "host_profile"})).is_err());
    }

    #[test]
    fn agy_default_start_overrides_user_always_proceed() {
        assert_eq!(default_start("claude"), vec!["claude"]);
        assert_eq!(default_start("codex"), vec!["codex"]);
        let start = default_start("agy");
        assert_eq!(start, vec!["agy", "--settings", AGY_DEFAULT_SETTINGS]);
        assert!(!AGY_DEFAULT_SETTINGS.chars().any(char::is_whitespace), "must survive whitespace split in Host settings");
        let parsed: Value = serde_json::from_str(AGY_DEFAULT_SETTINGS).unwrap();
        assert_eq!(parsed["enableTerminalSandbox"], false);
        assert_eq!(parsed["agentMode"], "accept-edits");
        assert_eq!(parsed["toolPermission"], "request-review");
        assert_eq!(parsed["permissions"]["allow"], json!(["command(rapp)"]));
        let dart = include_str!("../../../../gui/lib/host_settings_model.dart");
        assert!(dart.contains(&format!("'{AGY_DEFAULT_SETTINGS}'")), "agyDefaultSettings in host_settings_model.dart must match");
        assert_eq!(default_start("AGY"), vec!["AGY", "--settings", AGY_DEFAULT_SETTINGS]);
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        let user = home.join(".gemini/antigravity-cli/settings.json");
        std::fs::create_dir_all(user.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&user, r#"{"toolPermission":"always-proceed"}"#).unwrap();
        assert_eq!(super::super::check::check(&start, &dir, &home), super::super::check::Check::Fine);
    }
}
