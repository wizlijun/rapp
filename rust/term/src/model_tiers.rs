//! The model tier table (model-tier spec §2): which model and effort each maker's tiers use, and how each AI CLI is told
//! them. Read from `gui/assets/model_tiers.json`, the one copy the GUI reads too; nothing of it is written here again.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The table as the GUI ships it.
const TABLE: &str = include_str!("../../../gui/assets/model_tiers.json");

/// The whole table.
#[derive(Deserialize, Debug)]
pub struct Table {
    /// The day it was last checked, like `2026-12-12`.
    pub date: String,
    pub vendors: Vec<Vendor>,
    pub clis: Vec<Cli>,
}

/// One maker of models.
#[derive(Deserialize, Debug)]
pub struct Vendor {
    pub id: String,
    pub name: String,
    pub models: Vec<Model>,
    /// Each tier's model id and effort (`H`, `MX`, …).
    pub tiers: BTreeMap<String, (String, String)>,
    /// The tier new terminals use.
    pub default: String,
}

/// One model in the table.
#[derive(Deserialize, Debug)]
pub struct Model {
    pub id: String,
    /// How a person calls it, like `Opus 5.5`.
    pub name: String,
    /// What a card shows, like `Op`.
    pub short: String,
    pub tier: String,
}

/// One AI CLI: whose models it runs and how they are given to it.
#[derive(Deserialize, Debug)]
pub struct Cli {
    /// The program's name, as the foreground program goes by.
    pub prog: String,
    pub vendor: String,
    /// The arguments that pick a model and effort: `{model}`, `{model_dashed}` (dots as dashes) and `{effort}` filled in.
    pub args: Vec<String>,
    /// The flags with which a person picks a model himself.
    pub model_flags: Vec<String>,
    /// The CLI's word for each effort.
    pub efforts: BTreeMap<String, String>,
}

/// The table; none if the file does not parse (a test keeps that from shipping).
pub fn table() -> Option<&'static Table> {
    static T: OnceLock<Option<Table>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(TABLE).ok()).as_ref()
}

impl Table {
    pub fn vendor(&self, id: &str) -> Option<&Vendor> {
        self.vendors.iter().find(|v| v.id == id)
    }

    pub fn cli(&self, prog: &str) -> Option<&Cli> {
        self.clis.iter().find(|c| c.prog == prog)
    }

    /// The model and effort the CLI `prog` gets by default: its maker's default tier.
    pub fn default_of(&self, prog: &str) -> Option<(&Cli, &Model, &str)> {
        let cli = self.cli(prog)?;
        let vendor = self.vendor(&cli.vendor)?;
        let (id, effort) = vendor.tiers.get(&vendor.default)?;
        let model = vendor.models.iter().find(|m| &m.id == id)?;
        Some((cli, model, effort.as_str()))
    }
}

/// The arguments that start `prog` on its default model and effort, like `--model claude-opus-5-5 --effort high`; none for
/// a CLI the table does not know.
pub fn default_args(prog: &str) -> Option<Vec<String>> {
    let (cli, model, effort) = table()?.default_of(prog)?;
    args_for(cli, &model.id, effort)
}

/// The arguments that start `cli` on the model `model` at the effort `effort` (`H`, …); none for an effort it has no word for.
pub fn args_for(cli: &Cli, model: &str, effort: &str) -> Option<Vec<String>> {
    let effort = cli.efforts.get(effort)?;
    let dashed = model.replace('.', "-");
    Some(cli.args.iter().map(|a| a.replace("{model_dashed}", &dashed).replace("{model}", model).replace("{effort}", effort)).collect())
}

/// What a person reads for the default of `prog`, like `Opus 5.5 · H`.
pub fn default_text(prog: &str) -> Option<String> {
    let (_, model, effort) = table()?.default_of(prog)?;
    Some(format!("{} · {effort}", model.name))
}

/// The flags with which a model is picked by hand for `prog`, like `--model`.
pub fn model_flags(prog: &str) -> Option<&'static [String]> {
    Some(&table()?.cli(prog)?.model_flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn the_table_parses_and_has_a_date() {
        let t = table().expect("gui/assets/model_tiers.json parses");
        assert_eq!(t.date.len(), 10, "{}", t.date);
        assert_eq!(t.vendors.len(), 4);
    }

    /// Spec §2: every maker's default is its 强 tier at H.
    #[test]
    fn every_default_is_the_strong_tier_at_h() {
        let t = table().unwrap();
        let want = [
            ("anthropic", "claude-opus-5-5"),
            ("openai", "gpt-6.2-sol"),
            ("google", "gemini-4-neon"),
            ("deepseek", "deepseek-v4-pro"),
        ];
        for (vendor, model) in want {
            let v = t.vendor(vendor).unwrap();
            assert_eq!(v.default, "strong", "{vendor}");
            assert_eq!(v.tiers["strong"], (model.to_string(), "H".to_string()), "{vendor}");
            assert!(v.models.iter().any(|m| m.id == model && m.tier == "strong"), "{vendor}");
        }
    }

    #[test]
    fn the_rest_of_the_spec_table() {
        let t = table().unwrap();
        let tier = |v: &str, k: &str| {
            let (m, e) = &t.vendor(v).unwrap().tiers[k];
            format!("{m}·{e}")
        };
        assert_eq!(tier("anthropic", "top"), "claude-fable-5-2·H");
        assert_eq!(tier("anthropic", "mid"), "claude-sonnet-5-5·H");
        assert_eq!(tier("anthropic", "light"), "claude-haiku-5-5·M");
        assert_eq!(tier("openai", "mid"), "gpt-6.2-sol·M");
        assert_eq!(tier("deepseek", "top"), "deepseek-v4-pro·MX");
        assert_eq!(tier("deepseek", "light"), "deepseek-v4.1-flash·L");
    }

    #[test]
    fn default_args_of_each_cli() {
        assert_eq!(default_args("claude").unwrap(), s(&["--model", "claude-opus-5-5", "--effort", "high"]));
        assert_eq!(default_args("codex").unwrap(), s(&["-m", "gpt-6.2-sol", "-c", "model_reasoning_effort=high"]));
        assert_eq!(default_args("agy").unwrap(), s(&["--model", "gemini-4-neon-high"]));
        assert_eq!(default_args("opencode"), None);
        assert_eq!(default_args("vim"), None);
    }

    #[test]
    fn default_text_and_flags() {
        assert_eq!(default_text("claude").as_deref(), Some("Opus 5.5 · H"));
        assert_eq!(default_text("codex").as_deref(), Some("GPT-6.2 Sol · H"));
        assert_eq!(default_text("agy").as_deref(), Some("Gemini 4 Neon · H"));
        assert_eq!(model_flags("codex").unwrap(), s(&["-m", "--model"]).as_slice());
        assert_eq!(model_flags("claude").unwrap(), s(&["--model"]).as_slice());
        assert_eq!(model_flags("vim"), None);
    }

    /// A dot in a model id becomes a dash where the CLI wants it so; an effort the CLI has no word for gives nothing.
    #[test]
    fn model_dashed_turns_dots_into_dashes() {
        let t = table().unwrap();
        let agy = t.cli("agy").unwrap();
        assert_eq!(args_for(agy, "gemini-3.5-flash-lite", "M").unwrap(), s(&["--model", "gemini-3-5-flash-lite-medium"]));
        assert_eq!(args_for(agy, "gemini-4-neon", "MX"), None);
        // Where the CLI takes the id as it is, the dots stay.
        assert_eq!(args_for(t.cli("codex").unwrap(), "gpt-6.2-astra", "XH").unwrap(), s(&["-m", "gpt-6.2-astra", "-c", "model_reasoning_effort=xhigh"]));
    }
}
