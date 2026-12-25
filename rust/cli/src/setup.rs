//! `rapp password set`, `rapp relay`, `rapp update proxy` (headless design §4, §5): what the app's settings do, from a
//! shell, for a machine with no screen. Each is one IPC call to the service.

use crate::ipc;
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal};
use std::time::Duration;

const CALL: Duration = Duration::from_secs(10);
const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1)
}

/// `cmd`, one of the commands only the owner may give (`connect`, `set_password`, `set_relay`): with the owner's token.
async fn owner_call(cmd: Value) -> Value {
    let cmd = ipc::with_owner(cmd).unwrap_or_else(|e| fail(&e));
    let r = call(cmd).await;
    if r["error"] == ipc::OWNER_REFUSED {
        fail(ipc::OWNER_ONLY_LINE);
    }
    r
}

async fn call(cmd: Value) -> Value {
    match ipc::call(cmd, CALL).await {
        Ok(v) => v,
        Err(ipc::Gone) => fail(NOT_RUNNING),
    }
}

/// The service's reply: on with nothing, or out with its error (an unknown command means an older service).
fn done(r: &Value, what: &str) {
    if r["ok"] == true {
        return;
    }
    match r["error"].as_str().unwrap_or("") {
        "unknown cmd" => fail("先升级本机的 rApp 服务"),
        e => fail(&format!("{what}没有成功：{e}")),
    }
}

/// One line of stdin, without its line end.
fn line() -> Result<String, String> {
    let mut s = String::new();
    match std::io::stdin().lock().read_line(&mut s) {
        Ok(0) => Err("没有读到输入".into()),
        Ok(_) => Ok(s.trim_end_matches(['\r', '\n']).to_string()),
        Err(e) => Err(format!("读不了输入：{e}")),
    }
}

/// The new password: one line of stdin with `--stdin`, else typed twice at the terminal with no echo.
pub fn new_password(stdin: bool) -> Result<String, String> {
    let p = if stdin {
        line()?
    } else {
        if !std::io::stdin().is_terminal() {
            return Err("不在终端里：用 --stdin 从标准输入给密码".into());
        }
        let a = rpassword::prompt_password("新密码：").map_err(|e| format!("读不了密码：{e}"))?;
        let b = rpassword::prompt_password("再输一遍：").map_err(|e| format!("读不了密码：{e}"))?;
        if a != b {
            return Err("两遍不一样，没有改".into());
        }
        a
    };
    if p.is_empty() {
        return Err("密码不能是空的".into());
    }
    Ok(p)
}

pub async fn password_set(stdin: bool) {
    let p = new_password(stdin).unwrap_or_else(|e| fail(&e));
    let r = owner_call(json!({"cmd": "set_password", "password": p})).await;
    done(&r, "改密码");
    println!("密码改好了。已经登录的设备要用新密码重新连。");
}

/// What `rapp relay` prints for the service's `status`.
pub fn relay_lines(st: &Value) -> String {
    let addr = st["relay_addr"].as_str().filter(|s| !s.is_empty());
    let Some(addr) = addr else { return "没有设中继".into() };
    let key = if st["has_key"] == true { "设了" } else { "没设（要和别的设备用同一个 key）" };
    let state = match st["relay"].as_str().unwrap_or("off") {
        "connected" => "连上了".to_string(),
        "connecting" => "正在连".to_string(),
        "error" => format!("连不上：{}", st["relay_error"].as_str().unwrap_or("")),
        _ => "没在连".to_string(),
    };
    format!("中继：{addr}\nkey：{key}\n状态：{state}")
}

pub async fn relay(set: Option<Option<(String, String)>>) {
    let Some(set) = set else {
        let st = call(json!({"cmd": "status"})).await;
        println!("{}", relay_lines(&st));
        return;
    };
    let (relay, key) = set.unwrap_or_default();
    let r = owner_call(json!({"cmd": "set_relay", "relay": relay, "key": key})).await;
    if r["error"] == "bad key" {
        fail("key 不对：要用 rApp「中继」设置里那一串");
    }
    if r["error"] == "bad address" {
        fail("中继地址不对：要写成 地址:端口");
    }
    done(&r, "设中继");
    println!("{}", if relay.is_empty() { "不用中继了" } else { "中继设好了，正在连" });
}

pub async fn update_proxy(proxy: Option<String>) {
    let r = call(json!({"cmd": "set_update_proxy", "proxy": proxy})).await;
    done(&r, "设代理");
    match proxy {
        Some(p) => println!("自动检查和下载新版本会走 {p}"),
        None => println!("自动检查和下载新版本不走代理了"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_lines_say_what_is_set() {
        assert_eq!(relay_lines(&json!({"relay": "off"})), "没有设中继");
        assert_eq!(
            relay_lines(&json!({"relay_addr": "r.example:22028", "has_key": true, "relay": "connected"})),
            "中继：r.example:22028\nkey：设了\n状态：连上了"
        );
        assert_eq!(
            relay_lines(&json!({"relay_addr": "r.example:22028", "has_key": false, "relay": "error", "relay_error": "timeout"})),
            "中继：r.example:22028\nkey：没设（要和别的设备用同一个 key）\n状态：连不上：timeout"
        );
    }
}
