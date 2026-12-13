//! 锁记录 `<local>/app_lock.json`。损坏、为空、只写了一半都算 `Broken`（仍是锁着），绝不当成没设锁。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    Mine,
    Public,
    Skipped,
}

/// Argon2id 参数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Params {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl Params {
    /// argon2 接受且在合理范围内（内存不超过 1 GiB，t 不超过 10，p 不超过 8）。
    pub fn is_valid(&self) -> bool {
        self.m_kib <= 1_048_576
            && self.t <= 10
            && self.p <= 8
            && argon2::Params::new(self.m_kib, self.t, self.p, Some(32)).is_ok()
    }
}

impl Default for Params {
    fn default() -> Self {
        Params {
            m_kib: 19456,
            t: 2,
            p: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub owner: Owner,
    pub salt: Option<[u8; 32]>,
    pub hash: Option<[u8; 32]>,
    pub params: Params,
    pub fails: u32,
    /// unix 秒
    pub wait_until: Option<u64>,
    pub quick: bool,
    /// 设密码时用的设备 ID；比对用它，之后设备 ID 变了也不会把机主锁在外面。
    pub device_id: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Load {
    Missing,
    Broken,
    Ok(Record),
}

#[derive(Serialize, Deserialize)]
struct Disk {
    owner: Owner,
    #[serde(default)]
    salt: Option<String>,
    #[serde(default)]
    hash: Option<String>,
    params: Params,
    #[serde(default)]
    fails: u32,
    #[serde(default)]
    wait_until: Option<u64>,
    #[serde(default)]
    quick: bool,
    #[serde(default)]
    device_id: Option<String>,
}

pub fn path(local: &Path) -> PathBuf {
    local.join("app_lock.json")
}

fn to_hex(b: &[u8; 32]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

pub fn load(local: &Path) -> Load {
    let text = match std::fs::read_to_string(path(local)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Load::Missing,
        Err(_) => return Load::Broken,
    };
    let Ok(d) = serde_json::from_str::<Disk>(&text) else {
        return Load::Broken;
    };
    if !d.params.is_valid() {
        return Load::Broken;
    }
    let salt = match d.salt.as_deref().map(from_hex) {
        None => None,
        Some(Some(s)) => Some(s),
        Some(None) => return Load::Broken,
    };
    let hash = match d.hash.as_deref().map(from_hex) {
        None => None,
        Some(Some(h)) => Some(h),
        Some(None) => return Load::Broken,
    };
    // 设了锁（不是 skipped）却没有盐或没有 hash：只写了一半。
    if d.owner != Owner::Skipped && (salt.is_none() || hash.is_none()) {
        return Load::Broken;
    }
    Load::Ok(Record {
        owner: d.owner,
        salt,
        hash,
        params: d.params,
        fails: d.fails,
        wait_until: d.wait_until,
        quick: d.quick,
        device_id: d.device_id,
    })
}

/// 临时文件 + rename；unix 下 0600。
pub fn save(local: &Path, r: &Record) -> anyhow::Result<()> {
    let d = Disk {
        owner: r.owner,
        salt: r.salt.as_ref().map(to_hex),
        hash: r.hash.as_ref().map(to_hex),
        params: r.params,
        fails: r.fails,
        wait_until: r.wait_until,
        quick: r.quick,
        device_id: r.device_id.clone(),
    };
    std::fs::create_dir_all(local)?;
    let target = path(local);
    let tmp = local.join("app_lock.json.tmp");
    let bytes = serde_json::to_vec_pretty(&d)?;
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Record {
        Record {
            owner: Owner::Mine,
            salt: Some([7; 32]),
            hash: Some([9; 32]),
            params: Params {
                m_kib: 64,
                t: 1,
                p: 1,
            },
            fails: 3,
            wait_until: Some(1_800_000_000),
            quick: true,
            device_id: Some("id1".into()),
        }
    }

    #[test]
    fn save_then_load_equal() {
        let t = tempfile::tempdir().unwrap();
        save(t.path(), &sample()).unwrap();
        assert_eq!(load(t.path()), Load::Ok(sample()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(path(t.path()))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
    }

    #[test]
    fn skipped_without_hash_is_ok() {
        let t = tempfile::tempdir().unwrap();
        let r = Record {
            owner: Owner::Skipped,
            salt: None,
            hash: None,
            fails: 0,
            wait_until: None,
            quick: false,
            device_id: None,
            ..sample()
        };
        save(t.path(), &r).unwrap();
        assert_eq!(load(t.path()), Load::Ok(r));
    }

    #[test]
    fn missing_file() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(load(t.path()), Load::Missing);
    }

    #[test]
    fn only_tmp_is_missing() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("app_lock.json.tmp"), "{}").unwrap();
        assert_eq!(load(t.path()), Load::Missing);
    }

    #[test]
    fn broken_cases() {
        let t = tempfile::tempdir().unwrap();
        for text in [
            "{nope",
            "",
            r#"{"owner":"mine","params":{"m_kib":64,"t":1,"p":1}}"#,
            r#"{"owner":"public","salt":"00","hash":"00","params":{"m_kib":64,"t":1,"p":1}}"#,
        ] {
            std::fs::write(path(t.path()), text).unwrap();
            assert_eq!(load(t.path()), Load::Broken, "{text}");
        }
        // 有盐没 hash
        let mut r = sample();
        r.hash = None;
        save(t.path(), &r).unwrap();
        assert_eq!(load(t.path()), Load::Broken);
    }

    #[test]
    fn file_has_no_plain_pin() {
        let t = tempfile::tempdir().unwrap();
        let mut r = sample();
        let salt = r.salt.unwrap();
        r.hash = Some(crate::pin::hash("secret-pin", &salt, "id1", &r.params));
        save(t.path(), &r).unwrap();
        let s = std::fs::read_to_string(path(t.path())).unwrap();
        assert!(!s.contains("secret-pin"));
        assert_eq!(load(t.path()), Load::Ok(r));
    }

    #[test]
    fn tampered_params_are_broken() {
        let t = tempfile::tempdir().unwrap();
        for (m, tt, p) in [
            (0, 1, 1),
            (4, 1, 1),
            (64, 0, 1),
            (64, 1, 0),
            (1_048_577, 1, 1),
            (64, 11, 1),
            (64, 1, 9),
            (u32::MAX, 1, 1),
        ] {
            let mut r = sample();
            r.params = Params { m_kib: m, t: tt, p };
            save(t.path(), &r).unwrap();
            assert_eq!(load(t.path()), Load::Broken, "{m} {tt} {p}");
        }
        let mut r = sample();
        r.params = Params {
            m_kib: 1_048_576,
            t: 10,
            p: 8,
        };
        save(t.path(), &r).unwrap();
        assert!(matches!(load(t.path()), Load::Ok(_)));
    }
}
