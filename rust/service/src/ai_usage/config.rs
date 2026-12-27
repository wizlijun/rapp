//! The component's settings (AI usage spec §6): which subscriptions this device uses, their plans and monthly fees,
//! and the currency to show. No settings saved yet means: every CLI found on this device, plans recognised.

use super::adapters::{Provider, LATER};
use super::price::CURRENCIES;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const VERSION: u64 = 1;

/// The plans a user may pick, per provider (`auto` and `api` / `none` for all).
pub fn plans(p: Provider) -> &'static [&'static str] {
    match p {
        Provider::Claude => &["claude-pro", "claude-max-5x", "claude-max-20x", "claude-team", "claude-enterprise"],
        Provider::Codex => &["chatgpt-plus", "chatgpt-pro", "chatgpt-business", "chatgpt-enterprise"],
        Provider::Agy => &["google-ai-pro", "google-ai-ultra"],
        Provider::Gemini => &[],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sub {
    pub provider: Provider,
    pub on: bool,
    /// `auto`, `api`, `none` or one of `plans`.
    pub plan: String,
    /// `(amount, currency)`.
    pub monthly_fee: Option<(f64, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub subs: Vec<Sub>,
    pub currency: String,
    /// Nothing was saved: this is what was found.
    pub detected: bool,
}

impl Config {
    pub fn sub(&self, p: Provider) -> Option<&Sub> {
        self.subs.iter().find(|s| s.provider == p)
    }

    pub fn on(&self, p: Provider) -> bool {
        self.sub(p).is_some_and(|s| s.on)
    }

    pub fn json(&self) -> Value {
        let mut subs: Vec<Value> = self
            .subs
            .iter()
            .map(|s| {
                let mut v = json!({"provider": s.provider.id(), "on": s.on, "plan": s.plan});
                if let Some((a, c)) = &s.monthly_fee {
                    v["monthly_fee"] = json!({"amount": a, "currency": c});
                }
                v
            })
            .collect();
        subs.extend(LATER.iter().map(|(id, _)| json!({"provider": id, "on": false})));
        json!({"version": VERSION, "subscriptions": subs, "currency": self.currency})
    }
}

/// Checks settings given whole (`set_component`); Err says why.
pub fn check(v: &Value) -> Result<(), String> {
    if v.is_null() {
        return Ok(());
    }
    let o = v.as_object().ok_or("settings must be an object")?;
    if o.get("version").and_then(Value::as_u64).is_some_and(|n| n > VERSION) {
        return Err("settings from a newer version".into());
    }
    if let Some(c) = o.get("currency") {
        if !c.as_str().is_some_and(|c| CURRENCIES.contains(&c)) {
            return Err("currency must be USD, CNY or JPY".into());
        }
    }
    let Some(subs) = o.get("subscriptions") else { return Ok(()) };
    for s in subs.as_array().ok_or("subscriptions must be a list")? {
        let id = s["provider"].as_str().ok_or("a subscription needs its provider")?;
        let Some(p) = Provider::of(id) else {
            if LATER.iter().any(|(l, _)| *l == id) {
                if s["on"] == true {
                    return Err(format!("{id} cannot be counted yet"));
                }
                continue;
            }
            return Err(format!("unknown provider {id}"));
        };
        if s.get("on").is_some_and(|on| !on.is_boolean()) {
            return Err("on must be true or false".into());
        }
        if let Some(plan) = s.get("plan") {
            let plan = plan.as_str().ok_or("plan must be text")?;
            if !matches!(plan, "auto" | "api" | "none") && !plans(p).contains(&plan) {
                return Err(format!("unknown plan {plan} for {id}"));
            }
        }
        if let Some(fee) = s.get("monthly_fee").filter(|f| !f.is_null()) {
            let ok = fee["amount"].as_f64().is_some_and(|a| a >= 0.0) && fee["currency"].as_str().is_some_and(|c| CURRENCIES.contains(&c));
            if !ok {
                return Err("monthly_fee needs an amount and a currency (USD, CNY or JPY)".into());
            }
        }
    }
    Ok(())
}

/// The settings to run with: `saved` (checked already), or when there are none, what `found` says is here.
pub fn effective(saved: &Value, found: impl Fn(Provider) -> bool) -> Config {
    if saved.is_null() {
        let subs = super::adapters::ALL.into_iter().map(|p| Sub { provider: p, on: found(p), plan: "auto".into(), monthly_fee: None }).collect();
        return Config { subs, currency: "USD".into(), detected: true };
    }
    let list = saved["subscriptions"].as_array().cloned().unwrap_or_default();
    let subs = super::adapters::ALL
        .into_iter()
        .map(|p| {
            let s = list.iter().find(|s| s["provider"] == p.id());
            Sub {
                provider: p,
                on: s.map_or_else(|| found(p), |s| s["on"].as_bool().unwrap_or(true)),
                plan: s.and_then(|s| s["plan"].as_str()).unwrap_or("auto").to_string(),
                monthly_fee: s.and_then(|s| Some((s["monthly_fee"]["amount"].as_f64()?, s["monthly_fee"]["currency"].as_str()?.to_string()))),
            }
        })
        .collect();
    Config { subs, currency: saved["currency"].as_str().unwrap_or("USD").to_string(), detected: false }
}

/// Where a provider keeps its data under `home` (the user's home directory).
pub fn data_dir(p: Provider, home: &Path) -> PathBuf {
    match p {
        Provider::Claude => home.join(".claude"),
        Provider::Codex => home.join(".codex"),
        Provider::Agy => home.join(".gemini").join("antigravity-cli"),
        Provider::Gemini => home.join(".gemini").join("tmp"),
    }
}

/// Where a CLI that is listed but not counted keeps its data: opencode's, which is looked for for each of them.
fn later_dir(_id: &str, home: &Path) -> PathBuf {
    home.join(".local").join("share").join("opencode")
}

/// Whether the executable `name` is on this user's usual paths.
pub fn on_path(name: &str, home: &Path) -> bool {
    find_program(name, home).is_some()
}

/// Where `name` is: on `PATH`, else where the CLIs' installers put it under `home` (opencode's in `.opencode/bin`), else
/// the usual system places.
pub fn find_program(name: &str, home: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for d in [".local/bin", ".npm-global/bin", ".bun/bin", ".cargo/bin", ".claude/local", ".opencode/bin"] {
        dirs.push(home.join(d));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    dirs.iter().find_map(|d| {
        let names = [Some(exe.clone()), cfg!(windows).then(|| format!("{name}.cmd"))];
        names.into_iter().flatten().map(|n| d.join(n)).find(|p| p.is_file())
    })
}

/// The newest modification time of anything right under `dir` and one level below.
pub fn last_used(dir: &Path) -> Option<i64> {
    let mut best: Option<i64> = None;
    let mut look = |p: &Path| {
        if let Some(t) = std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
            best = Some(best.map_or(t.as_secs() as i64, |b| b.max(t.as_secs() as i64)));
        }
    };
    let Ok(entries) = std::fs::read_dir(dir) else { return None };
    for e in entries.flatten() {
        look(&e.path());
        if let Ok(inner) = std::fs::read_dir(e.path()) {
            for i in inner.flatten().take(500) {
                look(&i.path());
            }
        }
    }
    best
}

/// What the settings page shows of each CLI: found or not, last used (§6.2: found = on the path, or data used in the
/// last 30 days).
pub fn detect(home: &Path, now: i64) -> Vec<Value> {
    let mut out: Vec<Value> = super::adapters::ALL
        .into_iter()
        .map(|p| {
            let dir = data_dir(p, home);
            let used = match p {
                Provider::Claude => last_used(&dir.join("projects")),
                Provider::Codex => last_used(&dir.join("sessions")),
                Provider::Agy => [last_used(&dir.join("brain")), last_used(&dir.join("conversations")), last_used(&dir)]
                    .into_iter()
                    .flatten()
                    .max(),
                Provider::Gemini => last_used(&dir),
            };
            let found = on_path(p.exe(), home) || used.is_some_and(|u| now - u < 30 * 86400);
            json!({"provider": p.id(), "name": p.name(), "found": found, "last_used": used, "supported": true, "caps": p.caps()})
        })
        .collect();
    for (id, name) in LATER {
        let found = on_path(id, home) || later_dir(id, home).is_dir();
        out.push(json!({"provider": id, "name": name, "found": found, "supported": false, "caps": []}));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks() {
        assert!(check(&Value::Null).is_ok());
        assert!(check(&json!({"version":1,"subscriptions":[{"provider":"claude","on":true,"plan":"claude-max-20x","monthly_fee":{"amount":200,"currency":"USD"}}],"currency":"CNY"})).is_ok());
        assert!(check(&json!({"subscriptions":[{"provider":"gemini","on":true}]})).is_ok());
        assert!(check(&json!({"subscriptions":[{"provider":"opencode","on":false}]})).is_ok());
        assert!(check(&json!({"subscriptions":[{"provider":"opencode","on":true}]})).is_err());
        assert!(check(&json!({"subscriptions":[{"provider":"claude","plan":"chatgpt-pro"}]})).is_err());
        assert!(check(&json!({"subscriptions":[{"provider":"nope"}]})).is_err());
        assert!(check(&json!({"currency":"EUR"})).is_err());
        assert!(check(&json!({"subscriptions":[{"provider":"codex","monthly_fee":{"amount":-1,"currency":"USD"}}]})).is_err());
        assert!(check(&json!({"version":2})).is_err());
        assert!(check(&json!([1])).is_err());
    }

    #[test]
    fn nothing_saved_follows_what_is_found() {
        let c = effective(&Value::Null, |p| p == Provider::Codex);
        assert!(c.detected && c.on(Provider::Codex) && !c.on(Provider::Claude));
        assert_eq!(c.sub(Provider::Codex).unwrap().plan, "auto");
    }

    #[test]
    fn saved_settings_win() {
        let saved = json!({"subscriptions":[{"provider":"claude","on":false},{"provider":"codex","on":true,"plan":"api"}],"currency":"JPY"});
        let c = effective(&saved, |_| true);
        assert!(!c.on(Provider::Claude) && c.on(Provider::Codex));
        assert_eq!(c.sub(Provider::Codex).unwrap().plan, "api");
        assert!(c.on(Provider::Agy), "a provider the settings do not name follows detection");
        assert_eq!(c.currency, "JPY");
        // Four counted, two only listed (opencode, dsh-tui).
        assert_eq!(c.json()["subscriptions"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn detection_reads_the_data_dirs() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".claude/projects/x")).unwrap();
        std::fs::write(d.path().join(".claude/projects/x/a.jsonl"), "{}").unwrap();
        let now = super::super::time::now();
        let found = detect(d.path(), now);
        let claude = found.iter().find(|v| v["provider"] == "claude").unwrap();
        assert_eq!(claude["found"], true);
        assert!(claude["last_used"].as_i64().is_some_and(|t| now - t < 60));
        assert_eq!(found.iter().find(|v| v["provider"] == "gemini").unwrap()["supported"], true);
        assert_eq!(found.iter().find(|v| v["provider"] == "opencode").unwrap()["supported"], false);
    }
}
