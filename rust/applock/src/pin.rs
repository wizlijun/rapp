//! 密码规则和 Argon2id 哈希。

use argon2::{Algorithm, Argon2, Version};

use crate::record::{Params, Record};

/// The reminder for a short all-digit password (it is let through).
pub const SHORT_PIN: &str = "这么短的密码容易被试出来";
/// Code of [`SHORT_PIN`].
pub const SHORT_PIN_CODE: &str = "lock_short_pin";

#[derive(Debug, PartialEq, Eq)]
pub enum PinError {
    TooShort,
    TooLong,
}

/// 4–20 个字符（按 Unicode 字符数）。全数字且少于 6 位时返回提醒，不拦。
pub fn check_rules(pin: &str) -> Result<Option<&'static str>, PinError> {
    let n = pin.chars().count();
    if n < 4 {
        return Err(PinError::TooShort);
    }
    if n > 20 {
        return Err(PinError::TooLong);
    }
    if n < 6 && pin.chars().all(|c| c.is_ascii_digit()) {
        return Ok(Some(SHORT_PIN));
    }
    Ok(None)
}

/// `Argon2id(密码, 盐 ‖ 设备 ID)` 的 32 字节输出。
pub fn hash(pin: &str, salt: &[u8; 32], device_id: &str, p: &Params) -> [u8; 32] {
    let params = argon2::Params::new(p.m_kib, p.t, p.p, Some(32)).expect("argon2 params");
    let a = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut full_salt = Vec::with_capacity(32 + device_id.len());
    full_salt.extend_from_slice(salt);
    full_salt.extend_from_slice(device_id.as_bytes());
    let mut out = [0u8; 32];
    a.hash_password_into(pin.as_bytes(), &full_salt, &mut out)
        .expect("argon2 hash");
    out
}

/// 常量时间比对。用记录里存的设备 ID；记录没有时才退回 `current_device_id`。
/// 记录没有盐或 hash 时一律不匹配。
pub fn matches(pin: &str, r: &Record, current_device_id: &str) -> bool {
    if !r.params.is_valid() {
        return false;
    }
    let (Some(salt), Some(want)) = (r.salt.as_ref(), r.hash.as_ref()) else {
        return false;
    };
    let id = r.device_id.as_deref().unwrap_or(current_device_id);
    let got = hash(pin, salt, id, &r.params);
    got.iter()
        .zip(want.iter())
        .fold(0u8, |a, (x, y)| a | (x ^ y))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Owner;

    const FAST: Params = Params {
        m_kib: 64,
        t: 1,
        p: 1,
    };

    #[test]
    fn rules() {
        assert_eq!(check_rules("123"), Err(PinError::TooShort));
        assert_eq!(check_rules(&"a".repeat(21)), Err(PinError::TooLong));
        assert_eq!(check_rules(&"a".repeat(20)), Ok(None));
        assert_eq!(check_rules("1234"), Ok(Some("这么短的密码容易被试出来")));
        assert_eq!(check_rules("123456"), Ok(None));
        assert!(check_rules("中文密码").is_ok());
        assert_eq!(check_rules("中文密"), Err(PinError::TooShort));
    }

    #[test]
    fn default_params() {
        assert_eq!(
            Params::default(),
            Params {
                m_kib: 19456,
                t: 2,
                p: 1
            }
        );
    }

    #[test]
    fn hash_deterministic_and_sensitive() {
        let s = [1u8; 32];
        let h = hash("abcd", &s, "id1", &FAST);
        assert_eq!(h, hash("abcd", &s, "id1", &FAST));
        assert_ne!(h, hash("abce", &s, "id1", &FAST));
        assert_ne!(h, hash("abcd", &[2u8; 32], "id1", &FAST));
        assert_ne!(h, hash("abcd", &s, "id2", &FAST));
    }

    fn rec(device_id: Option<&str>) -> Record {
        let s = [3u8; 32];
        Record {
            owner: Owner::Mine,
            salt: Some(s),
            hash: Some(hash("secret", &s, "id1", &FAST)),
            params: FAST,
            fails: 0,
            wait_until: None,
            quick: false,
            device_id: device_id.map(String::from),
        }
    }

    #[test]
    fn matches_uses_stored_device_id() {
        let r = rec(Some("id1"));
        assert!(matches("secret", &r, "id1"));
        assert!(matches("secret", &r, "id2"));
        assert!(!matches("wrong!", &r, "id1"));
    }

    #[test]
    fn matches_falls_back_without_stored_id() {
        let r = rec(None);
        assert!(matches("secret", &r, "id1"));
        assert!(!matches("secret", &r, "id2"));
    }

    #[test]
    fn invalid_params_never_panic() {
        let mut r = rec(Some("id1"));
        r.params = Params {
            m_kib: 0,
            t: 0,
            p: 0,
        };
        assert!(!matches("secret", &r, "id1"));
    }

    #[test]
    fn no_hash_never_matches() {
        let mut r = rec(Some("id1"));
        r.hash = None;
        assert!(!matches("secret", &r, "id1"));
    }
}
