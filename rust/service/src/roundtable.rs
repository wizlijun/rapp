//! The round table's window that rapp.app carries in Contents/Helpers (rt-mac-pack spec §3), and copies of it put in
//! by hand (~/Applications, /Applications): which version each one is, for `update_status` and so `rapp update`
//! (rt-update). rApp opens only the one it carries; the others are not updated with rApp and are only told about.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The window's app, by the name rApp carries it under and people install it under.
pub const APP: &str = "rapp-roundtable.app";

/// `<key>key</key><string>value</string>` in an XML plist; None for a binary plist or a key that is not there.
pub fn plist_string(xml: &str, key: &str) -> Option<String> {
    let k = format!("<key>{key}</key>");
    let rest = &xml[xml.find(&k)? + k.len()..];
    let rest = rest.trim_start().strip_prefix("<string>")?;
    let v = rest[..rest.find("</string>")?].trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// The app's version: CFBundleShortVersionString, else the public build's `rapp-public.json` version.
pub fn version_of(app: &Path) -> Option<String> {
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).ok();
    plist.and_then(|x| plist_string(&x, "CFBundleShortVersionString")).or_else(|| {
        let s = std::fs::read_to_string(app.join("Contents/Resources/rapp-public.json")).ok()?;
        let v: Value = serde_json::from_str(&s).ok()?;
        v["version"].as_str().filter(|s| !s.is_empty()).map(str::to_string)
    })
}

fn about(app: &Path) -> Value {
    json!({"path": app.display().to_string(), "version": version_of(app)})
}

/// The one `bundle` (rapp.app) carries: `{path, version}` (version null when unreadable), or null when it has none.
pub fn carried(bundle: &Path) -> Value {
    let app = bundle.join("Contents/Helpers").join(APP);
    if app.is_dir() { about(&app) } else { Value::Null }
}

/// Copies put in by hand under `home`/Applications and `system` (/Applications), each `{path, version}`.
pub fn others(home: Option<&Path>, system: &Path) -> Vec<Value> {
    let mut at: Vec<PathBuf> = home.map(|h| h.join("Applications").join(APP)).into_iter().collect();
    at.push(system.join(APP));
    at.iter().filter(|p| p.is_dir()).map(|p| about(p)).collect()
}

/// [`others`] on this Mac; none elsewhere (Windows and Linux carry the window beside rapp, nothing to install by hand).
pub fn others_here() -> Vec<Value> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| !h.as_os_str().is_empty());
    others(home.as_deref(), Path::new("/Applications"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>app.rapp.roundtable</string>
	<key>CFBundleShortVersionString</key>
	<string>0.3.6</string>
	<key>LSRequiresCarbon</key>
	<true/>
</dict>
</plist>"#;

    fn app(dir: &Path, plist: Option<&str>, public: Option<&str>) -> PathBuf {
        let a = dir.join(APP);
        std::fs::create_dir_all(a.join("Contents/Resources")).unwrap();
        if let Some(p) = plist {
            std::fs::write(a.join("Contents/Info.plist"), p).unwrap();
        }
        if let Some(p) = public {
            std::fs::write(a.join("Contents/Resources/rapp-public.json"), p).unwrap();
        }
        a
    }

    #[test]
    fn plist_strings() {
        assert_eq!(plist_string(PLIST, "CFBundleShortVersionString").as_deref(), Some("0.3.6"));
        assert_eq!(plist_string(PLIST, "CFBundleIdentifier").as_deref(), Some("app.rapp.roundtable"));
        assert_eq!(plist_string(PLIST, "LSRequiresCarbon"), None, "not a string");
        assert_eq!(plist_string(PLIST, "CFBundleVersion"), None);
        assert_eq!(plist_string("bplist00\u{1}\u{2}", "CFBundleShortVersionString"), None);
        assert_eq!(plist_string("<key>A</key><string> </string>", "A"), None, "blank");
    }

    #[test]
    fn version_from_the_plist_then_the_public_mark() {
        let d = tempfile::tempdir().unwrap();
        let a = app(&d.path().join("1"), Some(PLIST), Some(r#"{"public":true,"version":"0.3.5"}"#));
        assert_eq!(version_of(&a).as_deref(), Some("0.3.6"));
        let b = app(&d.path().join("2"), Some("bplist00"), Some(r#"{"public":true,"version":"0.3.5"}"#));
        assert_eq!(version_of(&b).as_deref(), Some("0.3.5"));
        let c = app(&d.path().join("3"), None, Some("not json"));
        assert_eq!(version_of(&c), None);
    }

    #[test]
    fn the_carried_one_is_in_helpers() {
        let d = tempfile::tempdir().unwrap();
        let bundle = d.path().join("rapp.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        assert_eq!(carried(&bundle), Value::Null, "a build without the window");
        let a = app(&bundle.join("Contents/Helpers"), Some(PLIST), None);
        assert_eq!(carried(&bundle), json!({"path": a.display().to_string(), "version": "0.3.6"}));
        std::fs::remove_file(a.join("Contents/Info.plist")).unwrap();
        assert_eq!(carried(&bundle)["version"], Value::Null, "there, version unreadable");
    }

    #[test]
    fn copies_put_in_by_hand() {
        let d = tempfile::tempdir().unwrap();
        let (home, system) = (d.path().join("home"), d.path().join("Applications"));
        std::fs::create_dir_all(&system).unwrap();
        assert!(others(Some(&home), &system).is_empty());
        let mine = app(&home.join("Applications"), Some(PLIST), None);
        let all = app(&system, None, Some(r#"{"version":"0.2.0"}"#));
        assert_eq!(
            others(Some(&home), &system),
            vec![
                json!({"path": mine.display().to_string(), "version": "0.3.6"}),
                json!({"path": all.display().to_string(), "version": "0.2.0"}),
            ]
        );
        assert_eq!(others(None, &system).len(), 1);
    }
}
