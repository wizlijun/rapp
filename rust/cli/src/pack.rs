//! A character's folder as the round table has it (`character.json`, the four states' pictures, `tint/` masks) read for the
//! center service: the pictures as WebP under their states' names, and the manifest naming them so. The recruit is the
//! example every one goes by (round-table data spec 2026-12-31 §5).

use crate::webp::to_webp;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const STATES: [&str; 4] = ["idle", "work", "report", "wait"];
/// One picture as drawn, at most.
const PIC_MAX: u64 = 16 << 20;

#[derive(Debug)]
pub struct Pack {
    pub manifest: Value,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// The files as a request has them.
pub fn to_json(files: &BTreeMap<String, Vec<u8>>) -> Value {
    Value::Object(files.iter().map(|(n, b)| (n.clone(), json!(data_encoding::BASE64.encode(b)))).collect())
}

/// A file's own name in its folder: no folder, nothing above, nothing hidden.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':'])
}

/// The bytes of `p`, a plain file and no link.
pub(crate) fn read_file(p: &Path) -> Result<Option<Vec<u8>>, String> {
    let m = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("读不了 {}：{e}", p.display())),
    };
    if !m.is_file() {
        return Err(format!("{} 不是普通文件", p.display()));
    }
    if m.len() > PIC_MAX {
        return Err(format!("{} 太大：最多 16 MB", p.display()));
    }
    std::fs::read(p).map(Some).map_err(|e| format!("读不了 {}：{e}", p.display()))
}

pub fn read(dir: &Path) -> Result<Pack, String> {
    let at = dir.join("character.json");
    let text = read_file(&at)?.ok_or_else(|| format!("没有 {}", at.display()))?;
    let mut manifest: Value = serde_json::from_slice(&text).map_err(|e| format!("character.json 不是 JSON：{e}"))?;
    if !manifest.is_object() {
        return Err("character.json 不是一个对象".into());
    }
    if manifest["kind"].as_str().is_some_and(|k| k != "stills") {
        return Err("现在只存四张图的角色包（stills），会动的还存不了".into());
    }
    let bad = rapp_patrol::rtset::character(&manifest);
    if !bad.is_empty() {
        return Err(bad.join("；"));
    }
    let (mut files, mut size) = (BTreeMap::new(), None);
    let mut put = |name: String, bytes: Vec<u8>, what: String, lossless: bool| {
        let b = to_webp(&bytes, lossless).map_err(|e| format!("{what} {e}"))?;
        let s = rapp_patrol::pic::size(&b).ok_or_else(|| format!("{what} 打不开"))?;
        let first = *size.get_or_insert((s.w, s.h));
        if (s.w, s.h) != first {
            return Err(format!("{what} 是 {}×{}，idle 是 {}×{}，要一样大", s.w, s.h, first.0, first.1));
        }
        if !lossless && !s.alpha {
            return Err(format!("{what} 没有透明通道，要透明底"));
        }
        files.insert(name, b);
        Ok(())
    };
    for st in STATES {
        let Some(name) = manifest["states"][st].as_str().map(String::from) else { return Err(format!("缺 {st} 这张图")) };
        if !plain(&name) {
            return Err(format!("{st} 的文件名不对：{name}（要和 character.json 在同一个目录）"));
        }
        let bytes = read_file(&dir.join(&name))?.ok_or_else(|| format!("缺 {st} 这张图（{name}）"))?;
        put(format!("{st}.webp"), bytes, st.to_string(), false)?;
        if let Some(mask) = read_file(&dir.join("tint").join(&name))? {
            put(format!("tint/{st}.webp"), mask, format!("{st} 的蒙版"), true)?;
        }
        manifest["states"][st] = json!(format!("{st}.webp"));
    }
    if let Some((w, h)) = size.filter(|(w, h)| (i64::from(*w) * 4 - i64::from(*h) * 3).abs() * 100 > i64::from(*h) * 3) {
        return Err(format!("画布 {w}×{h} 不是竖幅 3:4"));
    }
    let masks = files.keys().filter(|k| k.starts_with("tint/")).count();
    if masks != 0 && masks != STATES.len() {
        return Err("蒙版要四张都有或都没有".into());
    }
    Ok(Pack { manifest, files })
}

/// Writes a pack an answer gave (`manifest`, `files` by name) into `dir`, as `read` reads it.
pub fn write(dir: &Path, name: &str, manifest: &Value, files: &Value) -> Result<Vec<String>, String> {
    let put = |p: &Path, b: &[u8]| {
        p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(p, b)).map_err(|e| format!("写不了 {}：{e}", p.display()))
    };
    let mut out = Vec::new();
    for (n, f) in files.as_object().into_iter().flatten() {
        if !n.split('/').all(plain) || n.split('/').count() > 2 {
            return Err(format!("文件名不对：{n}"));
        }
        let bytes = f["data"].as_str().and_then(|d| data_encoding::BASE64.decode(d.as_bytes()).ok()).ok_or_else(|| format!("{n} 收坏了"))?;
        put(&dir.join(n), &bytes)?;
        out.push(n.clone());
    }
    put(&dir.join(name), format!("{:#}\n", manifest).as_bytes())?;
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::webp::tests::png_of;

    pub(crate) fn pack_in(dir: &Path, shade: u8, outfit: Option<(u8, &str)>, made_at: &str) {
        std::fs::create_dir_all(dir.join("tint")).unwrap();
        for (n, st) in STATES.iter().enumerate() {
            std::fs::write(dir.join(format!("{st}.png")), png_of(48, 64, [shade, 40 * n as u8, 9, 255])).unwrap();
            std::fs::write(dir.join(format!("tint/{st}.png")), png_of(48, 64, [255, 255, 255, 255])).unwrap();
        }
        let states: Value = STATES.iter().map(|s| (s.to_string(), json!(format!("{s}.png")))).collect::<serde_json::Map<_, _>>().into();
        let mut m = json!({"v": 1, "kind": "stills", "name": "托尼", "color": "#112233", "states": states, "framing": {"x": 0.5, "y": 0.2, "scale": 1.0}, "source": {"made_at": made_at, "rights": "测试用"}});
        if let Some((level, kind)) = outfit {
            m["outfit"] = json!({"level": level, "kind": kind});
        }
        std::fs::write(dir.join("character.json"), m.to_string()).unwrap();
    }

    #[test]
    fn a_pack_is_read_as_webp_under_its_states_names() {
        let t = tempfile::tempdir().unwrap();
        pack_in(t.path(), 10, None, "2026-12-28");
        // A PNG that calls itself .webp is told by its bytes.
        std::fs::rename(t.path().join("wait.png"), t.path().join("wait.webp")).unwrap();
        std::fs::rename(t.path().join("tint/wait.png"), t.path().join("tint/wait.webp")).unwrap();
        let at = t.path().join("character.json");
        std::fs::write(&at, std::fs::read_to_string(&at).unwrap().replace("wait.png", "wait.webp")).unwrap();
        let p = read(t.path()).unwrap();
        assert_eq!(p.files.keys().map(String::as_str).collect::<Vec<_>>(), ["idle.webp", "report.webp", "tint/idle.webp", "tint/report.webp", "tint/wait.webp", "tint/work.webp", "wait.webp", "work.webp"]);
        assert!(p.files.values().all(|b| &b[8..12] == b"WEBP"));
        assert_eq!(p.manifest["states"], json!({"idle": "idle.webp", "work": "work.webp", "report": "report.webp", "wait": "wait.webp"}));
        assert_eq!(p.manifest["framing"], json!({"x": 0.5, "y": 0.2, "scale": 1.0}));
        // Written out, it reads the same.
        let files: Value = p.files.iter().map(|(n, b)| (n.clone(), json!({"data": data_encoding::BASE64.encode(b)}))).collect::<serde_json::Map<_, _>>().into();
        let to = t.path().join("out");
        assert_eq!(write(&to, "character.json", &p.manifest, &files).unwrap().len(), 8);
        let again = read(&to).unwrap();
        assert_eq!((again.manifest, again.files), (p.manifest, p.files));
        assert!(write(&to, "character.json", &json!({}), &json!({"../x.webp": {"data": ""}})).unwrap_err().contains("../x.webp"));
    }

    #[test]
    fn what_is_wrong_is_said() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("p");
        let at = d.join("character.json");
        let says = |edit: &dyn Fn()| {
            let _ = std::fs::remove_dir_all(&d);
            pack_in(&d, 10, None, "2026-12-28");
            edit();
            read(&d).unwrap_err()
        };
        let sub = |a: &str, b: &str| std::fs::write(&at, std::fs::read_to_string(&at).unwrap().replace(a, b)).unwrap();
        assert_eq!(says(&|| std::fs::remove_file(d.join("wait.png")).unwrap()), "缺 wait 这张图（wait.png）");
        assert_eq!(says(&|| sub("\"wait\":\"wait.png\"", "\"x\":1")), "缺 wait 这张图");
        assert_eq!(says(&|| sub("\"wait.png\"", "\"../x.png\"")), "wait 的文件名不对：../x.png（要和 character.json 在同一个目录）");
        assert_eq!(says(&|| std::fs::write(d.join("work.png"), png_of(60, 80, [1, 2, 3, 255])).unwrap()), "work 是 60×80，idle 是 48×64，要一样大");
        assert_eq!(says(&|| std::fs::remove_file(d.join("tint/work.png")).unwrap()), "蒙版要四张都有或都没有");
        assert_eq!(says(&|| std::fs::write(d.join("idle.png"), b"GIF89a").unwrap()), "idle 只收 PNG 和 WebP");
        assert_eq!(says(&|| sub("测试用", "")), "character.json 要写 source.rights：图从哪来，谁有权用");
        assert_eq!(says(&|| sub("stills", "live")), "现在只存四张图的角色包（stills），会动的还存不了");
        assert!(says(&|| std::fs::remove_file(&at).unwrap()).starts_with("没有 "));
        #[cfg(unix)]
        assert!(says(&|| {
            std::fs::remove_file(d.join("idle.png")).unwrap();
            std::os::unix::fs::symlink("/etc/hosts", d.join("idle.png")).unwrap();
        })
        .ends_with("不是普通文件"));
    }
}
