//! Listing one folder of a session's list on another device (`res_dir`, spec §19): its reply with nothing taken at its word.

use rapp_net::line::{err, ok};
use serde_json::{json, Value};

/// Most entries of one folder that are told; the rest are only counted (`more`).
pub const MAX_ENTRIES: usize = 1000;
/// Longest reply to `res_dir`: `MAX_ENTRIES` entries, each with a path of up to 1 KiB, where every byte may take three.
pub const RES_DIR_LINE: usize = 8 << 20;

/// The reply of device `id` to `res_dir` in session `term`: `{"ok":true,"path","items":[{"name","path","addr","dir"?,
/// "size"?,"mtime"?,"enter"?}],"more"}`, or its refusal. An entry is kept only with a name that is one, not hidden, and
/// the last part of its path; `size` only on a file, `enter` only on a folder. Past `MAX_ENTRIES` they are counted.
pub fn listed_anew(reply: &Value, id: &str, term: &str) -> Value {
    if reply["ok"] != true {
        return err(reply["error"].as_str().unwrap_or("bad reply"));
    }
    let (Some(path), Some(items)) = (reply["path"].as_str(), reply["items"].as_array()) else { return err("bad reply") };
    let entries: Vec<Value> = items.iter().filter_map(|i| entry(i, id, term)).collect();
    let more = reply["more"].as_u64().unwrap_or(0) + entries.len().saturating_sub(MAX_ENTRIES) as u64;
    ok(json!({"path": path, "items": entries.into_iter().take(MAX_ENTRIES).collect::<Vec<Value>>(), "more": more}))
}

/// One entry, made anew; None when it is not one.
fn entry(i: &Value, id: &str, term: &str) -> Option<Value> {
    let name = i["name"].as_str().filter(|n| !n.is_empty() && !n.starts_with('.') && !n.contains(['/', '\\']))?;
    let path = i["path"].as_str().filter(|p| p.strip_suffix(name).is_some_and(|up| up.ends_with(['/', '\\'])))?;
    let dir = i["dir"] == true;
    let mut e = json!({"name": name, "path": path, "addr": rapp_net::res_addr::format(id, term, path)});
    if dir {
        e["dir"] = json!(true);
        if i["enter"] == true {
            e["enter"] = json!(true);
        }
    } else if let Some(size) = i["size"].as_u64() {
        e["size"] = json!(size);
    }
    if let Some(mtime) = i["mtime"].as_u64() {
        e["mtime"] = json!(mtime);
    }
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_net::line::ok;
    use serde_json::json;

    const ID: &str = "123456789";

    fn anew(items: Vec<Value>, more: Value) -> Value {
        listed_anew(&ok(json!({"path": "/d", "items": items, "more": more})), ID, "t")
    }

    #[test]
    fn listed_anew_table() {
        let file = json!({"name": "a.md", "path": "/d/a.md", "size": 3, "mtime": 5});
        let folder = json!({"name": "sub", "path": "/d/sub", "dir": true, "enter": true, "size": 9});
        let dropped = [
            json!({"name": "", "path": "/d/"}),
            json!({"name": ".env", "path": "/d/.env"}),
            json!({"name": "a/b", "path": "/d/a/b"}),
            json!({"name": "a\\b", "path": "/d/a\\b"}),
            json!({"name": "y.md", "path": "/d/x.md"}),
            json!({"name": "a.md", "path": "/d/xa.md"}),
            json!({"path": "/d/n.md"}),
            json!(5),
        ];
        let r = anew([vec![file, folder], dropped.to_vec()].concat(), json!(null));
        let want_file = json!({"name": "a.md", "path": "/d/a.md", "addr": rapp_net::res_addr::format(ID, "t", "/d/a.md"), "size": 3, "mtime": 5});
        let want_folder = json!({"name": "sub", "path": "/d/sub", "addr": rapp_net::res_addr::format(ID, "t", "/d/sub"), "dir": true, "enter": true});
        assert_eq!(r, json!({"ok": true, "path": "/d", "items": [want_file, want_folder], "more": 0}));
        // `enter` is for folders only.
        let r = anew(vec![json!({"name": "a.md", "path": "/d/a.md", "enter": true})], json!(0));
        assert_eq!(r["items"][0].get("enter"), None, "{r}");
        // A Windows path.
        let r = anew(vec![json!({"name": "a.md", "path": "C:\\d\\a.md"})], json!(0));
        assert_eq!(r["items"][0]["name"], "a.md", "{r}");
        // At most `MAX_ENTRIES`: the rest are counted.
        let many: Vec<Value> = (0..MAX_ENTRIES + 3).map(|i| json!({"name": format!("{i}.md"), "path": format!("/d/{i}.md")})).collect();
        let r = anew(many, json!(7));
        assert_eq!((r["items"].as_array().unwrap().len(), &r["more"]), (MAX_ENTRIES, &json!(10)));
        assert_eq!(listed_anew(&json!({"error": "unknown op"}), ID, "t"), err("unknown op"));
        assert_eq!(listed_anew(&json!({"ok": true, "items": []}), ID, "t"), err("bad reply"));
        assert_eq!(listed_anew(&json!({"ok": true, "path": "/d"}), ID, "t"), err("bad reply"));
    }
}
