//! The packs given away (auth spec §3.1): `local/auth/out/<device id>/`, each with its own `pack.json`, so a pack and whose
//! it is never come apart. Read from disk each time; `super::Auth` lets one at a time in.

use anyhow::{Context, Result};
use rapp_net::config::{read_json, write_json, write_private};
use rapp_net::crypto::is_valid_id;
use rapp_wire::Fp;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const META: &str = "pack.json";
pub const ROOTS: &str = "roots-plus.pem";

/// `pack.json`. Without `fp` it is this device's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    /// The directory's name.
    #[serde(skip)]
    pub dir: String,
    /// The only thing that says whose it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<Fp>,
    pub name: String,
    pub given: u64,
    /// Not to be used from this second on.
    pub until: u64,
    pub ports: Vec<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched: Option<u64>,
    /// It ran out and was cleared away; what is left is this line in the list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expired: bool,
}

/// What is handed over. No `Debug`: `env` holds the pass.
pub struct Files {
    pub env: String,
    pub ca: Option<String>,
    pub keys: Option<String>,
}

impl Files {
    pub fn named(&self) -> [(&'static str, Option<&str>); 3] {
        [("env", Some(&self.env)), ("ca.pem", self.ca.as_deref()), ("keys", self.keys.as_deref())]
    }
}

/// Every pack, the first given first. `auth` is `local/auth`.
pub fn list(auth: &Path) -> Vec<Pack> {
    let dirs = std::fs::read_dir(auth.join("out")).into_iter().flatten().flatten();
    let mut packs: Vec<Pack> = dirs
        .filter_map(|e| {
            let mut p: Pack = read_json(&e.path().join(META)).ok().flatten()?;
            p.dir = e.file_name().to_str()?.to_string();
            Some(p)
        })
        .collect();
    packs.sort_by(|a, b| (a.given, &a.dir).cmp(&(b.given, &b.dir)));
    packs
}

/// The directories whose `pack.json` is missing or cannot be read: nothing says whose they are.
pub fn broken(auth: &Path) -> Vec<String> {
    let dirs = std::fs::read_dir(auth.join("out")).into_iter().flatten().flatten().filter(|e| e.path().is_dir());
    let mut names: Vec<String> =
        dirs.filter(|e| !matches!(read_json::<Pack>(&e.path().join(META)), Ok(Some(_)))).filter_map(|e| e.file_name().into_string().ok()).collect();
    names.sort();
    names
}

/// The directory's name for a device that has no pack yet: the ID it says it has, unless that is this device's own or another
/// pack's. An ID is only said; one device must not push out another's pack with it.
pub fn dir_for(packs: &[Pack], own: &str, fp: &Fp, id: Option<&str>) -> String {
    match id {
        Some(id) if is_valid_id(id) && id != own && !packs.iter().any(|p| p.dir == id) => id.to_string(),
        _ => fp.to_string()[..16].to_string(),
    }
}

pub fn path(auth: &Path, pack: &Pack) -> PathBuf {
    auth.join("out").join(&pack.dir)
}

pub fn put(auth: &Path, pack: &Pack, files: &Files) -> Result<()> {
    let dir = path(auth, pack);
    for d in [auth, &auth.join("out"), &dir] {
        private_dir(d)?;
    }
    for (name, text) in files.named() {
        put_file(&dir.join(name), text)?;
    }
    save(auth, pack)
}

pub fn save(auth: &Path, pack: &Pack) -> Result<()> {
    write_json(&path(auth, pack).join(META), pack)
}

pub fn files(auth: &Path, pack: &Pack) -> Result<Files> {
    let dir = path(auth, pack);
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    Ok(Files { env: read("env").context("env")?, ca: read("ca.pem"), keys: read("keys") })
}

/// Leaves `pack.json` alone.
pub fn strip(auth: &Path, pack: &Pack) -> Result<()> {
    let dir = path(auth, pack);
    ["env", "ca.pem", "keys", ROOTS].iter().try_for_each(|name| put_file(&dir.join(name), None))
}

pub fn remove(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("remove {}", dir.display())),
        _ => Ok(()),
    }
}

pub fn private_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).and_then(|_| rapp_net::private::dir(dir)).with_context(|| format!("create {}", dir.display()))
}

/// Makes `path` hold `text` (None: not be there). One that holds it already is not touched, and a new one takes the old
/// one's place in one step: a program started with the pack may be reading it.
pub fn put_file(path: &Path, text: Option<&str>) -> Result<()> {
    match text {
        Some(t) if std::fs::read(path).is_ok_and(|b| b == t.as_bytes()) => Ok(()),
        Some(t) => write_private(path, t.as_bytes()),
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("remove {}", path.display())),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_cannot_take_anothers_directory_by_its_id() {
        let fp = Fp([0xcd; 32]);
        let there = Pack { dir: "222222222".into(), fp: Some(Fp([1; 32])), name: "x".into(), given: 1, until: 2, ports: vec![], fetched: None, expired: false };
        let name = |id| dir_for(std::slice::from_ref(&there), "111111111", &fp, id);
        assert_eq!(name(Some("333333333")), "333333333");
        for bad in [None, Some("111111111"), Some("222222222"), Some("../../../x"), Some("")] {
            assert_eq!(name(bad), "cdcdcdcdcdcdcdcd", "{bad:?}");
        }
    }
}
