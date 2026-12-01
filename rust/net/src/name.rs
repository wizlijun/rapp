//! The rule for a device's name, the same as the center service's `clean_name`
//! (`services/center/src/devices/mod.rs`): trimmed, 1 to 64 characters, no control characters.

pub const NAME_MAX: usize = 64;

/// The name as it is stored, or None when it does not pass.
pub fn clean_device_name(s: &str) -> Option<String> {
    let t = s.trim();
    let n = t.chars().count();
    (1..=NAME_MAX).contains(&n).then_some(())?;
    (!t.chars().any(char::is_control)).then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_shared_samples() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../services/center/api/samples/device-names.json");
        let cases: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(cases.len() >= 9);
        for c in cases {
            let want = c["out"].as_str().map(str::to_string);
            assert_eq!(clean_device_name(c["in"].as_str().unwrap()), want, "{}", c["in"]);
        }
    }
}
