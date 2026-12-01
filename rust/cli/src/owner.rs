//! `rapp owner [名字]` (macOS system mode): show or change who owns this Mac's rApp. The daemon
//! answers; this only turns its replies into lines. Pure, so it tests on every system.

use serde_json::Value;

/// A line to print and the exit code. `err` lines go to stderr.
#[derive(Debug, PartialEq)]
pub struct Said {
    pub line: String,
    pub err: bool,
    pub code: i32,
}

fn ok(line: String) -> Said {
    Said { line, err: false, code: 0 }
}

fn bad(line: String) -> Said {
    Said { line, err: true, code: 1 }
}

pub const NO_DAEMON: &str = "没装系统服务";

/// `rapp owner`: the daemon's `status` reply, or why it could not be asked.
pub fn show(reply: Result<Value, String>) -> Said {
    let Ok(r) = reply else { return bad(NO_DAEMON.into()) };
    if r["ok"] != true {
        return bad(format!("没有成功：{}", r["error"].as_str().unwrap_or("")));
    }
    match r["owner"]["name"].as_str() {
        Some(name) => ok(name.to_string()),
        None => ok("还没指定机主：sudo rapp owner <名字>".into()),
    }
}

/// `rapp owner <name>`: root only, so without sudo nothing is sent.
pub fn set(name: &str, euid: u32, send: impl FnOnce(&str) -> Result<Value, String>) -> Said {
    if euid != 0 {
        return bad(format!("要用 sudo：sudo rapp owner {name}"));
    }
    let r = match send(name) {
        Ok(r) => r,
        Err(e) if e == "连不上 rapp-daemon" => return bad(NO_DAEMON.into()),
        Err(e) => return bad(format!("没有成功：{e}")),
    };
    if r["ok"] == true {
        let now = r["owner"]["name"].as_str().unwrap_or(name);
        return ok(format!("机主已改成 {now}"));
    }
    match r["error"].as_str().unwrap_or("") {
        "no such user" => bad(format!("这台 Mac 上没有这个用户：{name}")),
        e => bad(format!("没有成功：{e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn show_owner() {
        let r = json!({"ok":true,"owner":{"uid":501,"name":"bruce"}});
        assert_eq!(show(Ok(r)), ok("bruce".into()));
        assert_eq!(show(Ok(json!({"ok":true,"owner":null}))).line, "还没指定机主：sudo rapp owner <名字>");
        assert_eq!(show(Err("连不上 rapp-daemon".into())), Said { line: "没装系统服务".into(), err: true, code: 1 });
        assert_eq!(show(Err("rapp-daemon 没有回应".into())).code, 1);
        assert_eq!(show(Ok(json!({"ok":false,"error":"x"}))), bad("没有成功：x".into()));
    }

    #[test]
    fn set_needs_sudo_and_sends_nothing() {
        let s = set("bob", 501, |_| panic!("sent without sudo"));
        assert_eq!(s, Said { line: "要用 sudo：sudo rapp owner bob".into(), err: true, code: 1 });
    }

    #[test]
    fn set_replies() {
        let s = set("Bob", 0, |n| {
            assert_eq!(n, "Bob");
            Ok(json!({"ok":true,"owner":{"uid":502,"name":"bob"}}))
        });
        assert_eq!(s, ok("机主已改成 bob".into()));
        assert_eq!(
            set("zz", 0, |_| Ok(json!({"ok":false,"error":"no such user"}))),
            bad("这台 Mac 上没有这个用户：zz".into())
        );
        assert_eq!(set("zz", 0, |_| Ok(json!({"ok":false,"error":"root only"}))), bad("没有成功：root only".into()));
        assert_eq!(set("zz", 0, |_| Err("连不上 rapp-daemon".into())), bad("没装系统服务".into()));
        assert_eq!(set("zz", 0, |_| Err("rapp-daemon 没有回应".into())), bad("没有成功：rapp-daemon 没有回应".into()));
    }
}
