//! The price table (AI usage spec §9.3): official API prices per million tokens, matched by model-name prefix, with the
//! date they were copied. Costs are counted in US dollars when the usage comes in and kept as counted: a later table
//! never changes the past. The exchange rates for showing other currencies live here too.

/// When the table below was copied from the vendors' pricing pages.
pub const PRICED_AT: &str = "2026-12-01";

/// US dollars per million tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub input: f64,
    /// Claude's 5-minute cache write (1.25 × input).
    pub write_5m: f64,
    /// Claude's 1-hour cache write (2 × input).
    pub write_1h: f64,
    pub cache_read: f64,
    pub output: f64,
}

const fn claude(input: f64, cache_read: f64, output: f64) -> Price {
    Price { input, write_5m: input * 1.25, write_1h: input * 2.0, cache_read, output }
}

const fn openai(input: f64, cached: f64, output: f64) -> Price {
    Price { input, write_5m: 0.0, write_1h: 0.0, cache_read: cached, output }
}

const fn gemini(input: f64, cached: f64, output: f64) -> Price {
    Price { input, write_5m: 0.0, write_1h: 0.0, cache_read: cached, output }
}

/// Longest prefix first: `claude-opus-4-8` before `claude-opus-4`, `gpt-5-3-codex` before `gpt-5`,
/// `gemini-pro-orchestrator-neon` before `gemini-pro-orchestrator`. Keys are in canonical dashed form (`normalize`).
const TABLE: &[(&str, Price)] = &[
    ("claude-fable-5-2", claude(8.0, 0.20, 40.0)),
    ("claude-mythos-5-2", claude(8.0, 0.20, 40.0)),
    ("claude-fable-5-1", claude(10.0, 1.0, 50.0)),
    ("claude-mythos-5-1", claude(10.0, 1.0, 50.0)),
    ("claude-fable-5", claude(10.0, 1.0, 50.0)),
    ("claude-opus-5-5", claude(4.0, 0.20, 20.0)),
    ("claude-opus-5", claude(5.0, 0.50, 25.0)),
    ("claude-opus-4-8", claude(5.0, 0.50, 25.0)),
    ("claude-opus-4-7", claude(5.0, 0.50, 25.0)),
    ("claude-opus-4-6", claude(5.0, 0.50, 25.0)),
    ("claude-opus-4-5", claude(5.0, 0.50, 25.0)),
    ("claude-opus-4", claude(15.0, 1.50, 75.0)),
    ("claude-sonnet-5-5", claude(2.0, 0.10, 10.0)),
    ("claude-sonnet-5", claude(2.0, 0.20, 10.0)),
    ("claude-sonnet-4", claude(3.0, 0.30, 15.0)),
    ("claude-haiku-5-5", claude(0.10, 0.01, 0.50)),
    ("claude-haiku-4-5", claude(1.0, 0.10, 5.0)),
    ("claude-3-5-haiku", claude(0.80, 0.08, 4.0)),
    ("gpt-5-5", openai(5.0, 0.50, 30.0)),
    ("gpt-5-3-codex", openai(1.75, 0.175, 14.0)),
    ("gpt-5-2", openai(1.75, 0.175, 14.0)),
    ("gpt-5-mini", openai(0.25, 0.025, 2.0)),
    ("gpt-5-nano", openai(0.05, 0.005, 0.40)),
    ("gpt-5-1-codex-mini", openai(0.25, 0.025, 2.0)),
    ("gpt-5-codex-mini", openai(0.25, 0.025, 2.0)),
    ("gpt-5-1", openai(1.25, 0.125, 10.0)),
    ("gpt-5", openai(1.25, 0.125, 10.0)),
    // Gemini 4 (agy): Neon and Hydrogen as the third-party price lists agree (2026-12-18); Carbon at its price from
    // 2026-12-01 ($2 / $10 before). Not checked against Google's own page. 3.5 Flash-Lite has no source, and the two
    // Orchestrators are priced as the Carbon / Neon they run on (a guess).
    ("gemini-4-carbon", gemini(4.0, 0.20, 20.0)),
    ("gemini-4-neon", gemini(3.0, 0.15, 15.0)),
    ("gemini-4-hydrogen", gemini(1.5, 0.075, 7.5)),
    ("gemini-3-5-flash-lite", gemini(0.30, 0.03, 2.50)),
    ("gemini-pro-orchestrator-neon", gemini(3.0, 0.15, 15.0)),
    ("gemini-pro-orchestrator", gemini(4.0, 0.20, 20.0)),
    ("orchestrator-neon", gemini(3.0, 0.15, 15.0)),
    ("orchestrator-carbon", gemini(4.0, 0.20, 20.0)),
];

fn is_effort(s: &str) -> bool {
    matches!(
        s,
        "none" | "minimal" | "off" | "0" | "low" | "l" | "medium" | "med" | "m" | "high" | "h" | "xhigh" | "extra"
            | "extra-high" | "x-high" | "xh" | "max" | "mx"
    )
}

/// Normalises CLI slugs (`gemini-4-neon-high`, `gemini-3-5-flash-lite-medium`, `google/gemini-4-carbon`) and display
/// names (`Gemini 4 Carbon (High)`, `Gemini 3.5 Flash-Lite · M`, `Claude Opus 5.5 (Low)`, `Orchestrator (Neon)`) into
/// one canonical dashed form for prefix matching.
pub fn normalize(model: &str) -> String {
    let mut s = model.trim().to_ascii_lowercase();
    if let Some((before, _)) = s.split_once('#') {
        s = before.trim().to_string();
    }
    if let Some((_, after)) = s.rsplit_once('/') {
        s = after.trim().to_string();
    }
    if s.ends_with(']') {
        if let Some(i) = s.rfind('[') {
            s.truncate(i);
            s = s.trim().to_string();
        }
    }
    if s.ends_with(')') {
        if let Some(i) = s.rfind('(') {
            let head = s[..i].trim();
            let inner = s[i + 1..s.len() - 1].trim();
            if head == "orchestrator" && matches!(inner, "neon" | "carbon") {
                s = format!("orchestrator-{inner}");
            } else if is_effort(inner) {
                s = head.to_string();
            }
        }
    }
    if let Some((before, after)) = s.split_once('·') {
        if is_effort(after.trim()) {
            s = before.trim().to_string();
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut dash = false;
    for ch in s.chars() {
        if ch.is_ascii_whitespace() || matches!(ch, '_' | '.' | '-') {
            if !out.is_empty() {
                dash = true;
            }
        } else {
            if dash {
                out.push('-');
                dash = false;
            }
            out.push(ch);
        }
    }
    out
}

/// The price of `model`, by the longest prefix in the table that its normalised name starts with.
pub fn of(model: &str) -> Option<Price> {
    let m = normalize(model);
    if m.is_empty() {
        return None;
    }
    TABLE.iter().filter(|(p, _)| m.starts_with(p)).max_by_key(|(p, _)| p.len()).map(|(_, price)| *price)
}

/// Tokens of one message (or the sum of several) as the cost table counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tokens {
    #[serde(default)]
    pub input: u64,
    /// Cache writes, both kinds (`write_1h` of them at the 1-hour price).
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub write_1h: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub output: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Tokens {
    pub fn add(&mut self, o: &Tokens) {
        self.input += o.input;
        self.cache_write += o.cache_write;
        self.write_1h += o.write_1h;
        self.cache_read += o.cache_read;
        self.output += o.output;
    }

    /// Input, cache writes and output: what the summaries call 「token」 (cache reads are shown apart).
    pub fn main(&self) -> u64 {
        self.input + self.cache_write + self.output
    }

    pub fn is_empty(&self) -> bool {
        self.main() + self.cache_read == 0
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({"input": self.input, "cache_write": self.cache_write, "cache_read": self.cache_read, "output": self.output})
    }
}

/// What `t` costs at `p`, in US dollars.
pub fn cost(p: &Price, t: &Tokens) -> f64 {
    let write_5m = t.cache_write.saturating_sub(t.write_1h);
    (t.input as f64 * p.input
        + write_5m as f64 * p.write_5m
        + t.write_1h as f64 * p.write_1h
        + t.cache_read as f64 * p.cache_read
        + t.output as f64 * p.output)
        / 1_000_000.0
}

/// The currencies a summary may be shown in.
pub const CURRENCIES: &[&str] = &["USD", "CNY", "JPY"];

/// How many of `currency` one US dollar is, fixed with the table (shown as 「约」).
pub fn per_usd(currency: &str) -> Option<f64> {
    match currency {
        "USD" => Some(1.0),
        "CNY" => Some(7.1),
        "JPY" => Some(150.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_prefix_wins() {
        assert_eq!(of("claude-opus-4-8-20260101").unwrap().input, 5.0);
        assert_eq!(of("claude-opus-4-1").unwrap().input, 15.0);
        assert_eq!(of("gpt-5.3-codex").unwrap().output, 14.0);
        assert_eq!(of("gpt-5-codex").unwrap().output, 10.0);
        assert_eq!(of("GPT-5.1-Codex-Mini").unwrap().input, 0.25);
        assert!(of("gemini-3-pro").is_none());
        assert!(of("").is_none());
    }

    #[test]
    fn each_kind_has_its_price() {
        let p = of("claude-opus-5-5").unwrap();
        let t = Tokens { input: 1_000_000, cache_write: 2_000_000, write_1h: 1_000_000, cache_read: 1_000_000, output: 1_000_000 };
        // 4 + 5 (5 min) + 8 (1 h) + 0.2 + 20
        assert!((cost(&p, &t) - 37.2).abs() < 1e-9, "{}", cost(&p, &t));
    }

    #[test]
    fn gemini_and_agy_model_variants_and_cache_discounts() {
        for m in ["gemini-4-carbon", "gemini-4-carbon-high", "gemini-4-carbon-low", "Gemini 4 Carbon (High)", "Gemini 4 Carbon · H", "gemini-pro-orchestrator", "Orchestrator (Carbon)"] {
            let p = of(m).unwrap_or_else(|| panic!("unpriced: {m}"));
            assert_eq!((p.input, p.cache_read, p.output), (4.0, 0.20, 20.0), "{m}");
        }
        for m in ["gemini-4-neon", "gemini-4-neon-high", "gemini-4-neon-xhigh", "Gemini 4 Neon (XHigh)", "Gemini 4 Neon · H", "google/gemini-4-neon-medium", "gemini-pro-orchestrator-neon", "Orchestrator (Neon)"] {
            let p = of(m).unwrap_or_else(|| panic!("unpriced: {m}"));
            assert_eq!((p.input, p.cache_read, p.output), (3.0, 0.15, 15.0), "{m}");
        }
        for m in ["gemini-4-hydrogen", "gemini-4-hydrogen-high", "gemini-4-hydrogen-tiered-high", "Gemini 4 Hydrogen (Medium)", "Gemini 4 Hydrogen (XHigh)"] {
            let p = of(m).unwrap_or_else(|| panic!("unpriced: {m}"));
            assert_eq!((p.input, p.cache_read, p.output), (1.5, 0.075, 7.5), "{m}");
        }
        for m in ["gemini-3.5-flash-lite", "gemini-3-5-flash-lite", "gemini-3-5-flash-lite-medium", "Gemini 3.5 Flash-Lite", "Gemini 3.5 Flash-Lite (Medium)", "Gemini 3.5 Flash-Lite · M"] {
            let p = of(m).unwrap_or_else(|| panic!("unpriced: {m}"));
            assert_eq!((p.input, p.cache_read, p.output), (0.30, 0.03, 2.50), "{m}");
        }
        // Third-party display names and dashed effort forms in agy.
        assert_eq!(of("Claude Opus 5.5 (High)").unwrap().output, 20.0);
        assert_eq!(of("claude-opus-5-5-low").unwrap().input, 4.0);
        assert_eq!(of("Claude Sonnet 5.5 (Medium)").unwrap().cache_read, 0.10);

        // Cache discount verification: 1M input + 10M cached read + 0.5M output on Gemini 4 Carbon = 4.0 + 2.0 + 10.0 = $16.0.
        let carbon = of("gemini-4-carbon-high").unwrap();
        let t = Tokens { input: 1_000_000, cache_read: 10_000_000, output: 500_000, ..Default::default() };
        assert!((cost(&carbon, &t) - 16.0).abs() < 1e-9);
    }

    #[test]
    fn rates() {
        assert_eq!(per_usd("USD"), Some(1.0));
        assert!(per_usd("EUR").is_none());
    }
}
