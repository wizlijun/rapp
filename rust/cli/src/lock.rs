//! `rapp lock [set|off|public on|off]` and `rapp wipe` (app-lock spec §3): the rules and the wiping are
//! `rapp-applock`'s; this is the command line around them. The password is read from the terminal without
//! an echo, or one line of stdin when stdin is not a terminal (for scripts); it is never an argument.

use crate::ipc;
use crate::out::Out;
use rapp_applock::wipe::{self, Places};
use rapp_applock::{Checked, Lock, Owner, State, Status};
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use std::time::Duration;

const CALL: Duration = Duration::from_secs(10);
/// How long the running service gets to stop, wipe and go.
const SERVICE_DONE: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq)]
pub enum What {
    Status,
    Set,
    Off,
    Public(bool),
}

pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let json = args.iter().any(|a| a == "--json");
    let words: Vec<&str> = args
        .iter()
        .filter(|a| *a != "--json")
        .map(String::as_str)
        .collect();
    if let Some(flag) = words.iter().find(|a| a.starts_with('-')) {
        return Err(format!("不认识的选项：{flag}"));
    }
    let what = match words.as_slice() {
        [] => What::Status,
        ["set"] => What::Set,
        ["off"] => What::Off,
        ["public", "on"] => What::Public(true),
        ["public", "off"] => What::Public(false),
        ["public"] | ["public", _] => return Err("要写 on 或 off：rapp lock public on|off".into()),
        ["set" | "off", extra, ..] | ["public", _, extra, ..] => {
            return Err(format!("多写了：{extra}"))
        }
        [w, ..] => return Err(format!("不认识的命令：lock {w}")),
    };
    Ok((what, json))
}

fn state_name(s: State) -> &'static str {
    match s {
        State::None => "none",
        State::Skipped => "skipped",
        State::Locked => "locked",
        State::Waiting => "waiting",
        State::Broken => "broken",
    }
}

fn owner_name(o: Option<Owner>) -> Value {
    match o {
        Some(Owner::Mine) => json!("mine"),
        Some(Owner::Public) => json!("public"),
        Some(Owner::Skipped) => json!("skipped"),
        None => Value::Null,
    }
}

pub fn status_json(s: &Status) -> Value {
    json!({
        "state": state_name(s.state), "owner": owner_name(s.owner), "fails": s.fails, "wait_secs": s.wait_secs,
        "lock_after_secs": s.lock_after_secs, "idle_after_secs": s.idle_after_secs,
    })
}

/// "5 分钟", "90 秒".
fn span(secs: u64) -> String {
    if secs.is_multiple_of(60) {
        format!("{} 分钟", secs / 60)
    } else {
        format!("{secs} 秒")
    }
}

/// The status in words, one or two sentences.
pub fn status_line(s: &Status) -> String {
    let who = match s.owner {
        Some(Owner::Public) => "这台有锁，是公共电脑。",
        _ => "这台有锁，是你自己的电脑。",
    };
    // When it locks by itself: away so long, or open with nobody using it so long.
    let who = if s.lock_after_secs > 0 && s.idle_after_secs > 0 {
        format!(
            "{who}\n离开 {}，或 {}没操作，就锁上。",
            span(s.lock_after_secs),
            span(s.idle_after_secs)
        )
    } else {
        who.to_string()
    };
    match s.state {
        State::None | State::Skipped => "这台没有上锁。".into(),
        State::Locked => who,
        State::Waiting => format!("{who}\n连错 {} 次，还要等 {} 秒。", s.fails, s.wait_secs),
        State::Broken => "这台的锁记录坏了，只能清除（rapp wipe）。".into(),
    }
}

/// The device ID the lock is tied to: `id` in `<local>/service.json`.
fn device_id(local: &Path) -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(local.join("service.json")).ok()?).ok()?;
    match &v["id"] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A password: from the terminal without an echo, else one line of stdin.
fn read_secret(prompt: &str) -> Result<String, String> {
    if std::io::stdin().is_terminal() {
        return rpassword::prompt_password(prompt).map_err(|e| format!("读不了密码：{e}"));
    }
    read_line()
}

fn read_line() -> Result<String, String> {
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) => Err("没有读到输入".into()),
        Ok(_) => Ok(line.trim_end_matches(['\r', '\n']).to_string()),
        Err(e) => Err(format!("读不了输入：{e}")),
    }
}

/// An interrupted wipe is finished before anything else: it is not done while it leaves things behind. Not under a
/// running app: it says to quit it first.
fn finish_interrupted(out: &Out, marker_dir: &Path) {
    if wipe::marked(marker_dir) && rapp_applock::hublock::held(&ipc::local_dir()) {
        out.fail("failed", QUIT_APP, None);
    }
    if let Some(left) = wipe::resume_if_marked(marker_dir) {
        if !left.is_empty() {
            out.fail_with(
                "failed",
                &format!("上一次清除没做完：\n{}", left.join("\n")),
                json!({"left": left}),
            );
        }
    }
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    let marker_dir = rapp_net::config::platform_config_dir();
    finish_interrupted(&out, &marker_dir);
    let local = ipc::local_dir();
    if what == What::Status {
        let s = Lock::new(&local, "").status();
        out.ok(status_json(&s), &status_line(&s));
    }
    let Some(id) = device_id(&local) else {
        out.fail("failed", "这台还没有设备 ID，先打开一次 rApp", None);
    };
    let lock = Lock::new(&local, &id);
    let st = lock.status();
    match what {
        What::Status => unreachable!(),
        What::Set => set(&out, &lock, &st, &marker_dir).await,
        What::Off => {
            if matches!(st.state, State::None | State::Skipped) {
                out.ok(json!({"state": "none"}), "这台没有上锁。");
            }
            let pin = need_pin(&out, &lock, &st, &marker_dir, "密码：").await;
            match lock.off(&pin) {
                Ok(Checked::Open) => {}
                Ok(c) => refused(&out, &st, c, &marker_dir).await,
                Err(e) => out.fail("failed", &format!("没有成功：{e}"), None),
            }
            // A device without a lock is nobody's public machine: the service lets people in again.
            if let Err(e) = wipe::set_public(&marker_dir, false) {
                out.fail(
                    "failed",
                    &format!("锁关了，但公共电脑标记没能去掉：{e}"),
                    None,
                );
            }
            out.ok(json!({"state": "skipped"}), "已关掉锁。");
        }
        What::Public(on) => {
            if matches!(st.state, State::None | State::Skipped) {
                out.fail("failed", "这台还没有设密码，先用 rapp lock set", None);
            }
            let pin = need_pin(&out, &lock, &st, &marker_dir, "密码：").await;
            let owner = if on { Owner::Public } else { Owner::Mine };
            match lock.set_owner(owner, &pin) {
                Ok(Checked::Open) => {}
                Ok(c) => refused(&out, &st, c, &marker_dir).await,
                Err(e) => out.fail("failed", &format!("没有成功：{e}"), None),
            }
            if let Err(e) = wipe::set_public(&marker_dir, on) {
                out.fail(
                    "failed",
                    &format!("归属改了，但公共电脑标记没能写下：{e}"),
                    None,
                );
            }
            let line = if on {
                "这台现在是公共电脑。"
            } else {
                "这台现在是你自己的电脑。"
            };
            out.ok(json!({"owner": if on { "public" } else { "mine" }}), line);
        }
    }
}

/// Whose a device set up from nothing is: public where the public mark is, else yours.
fn first_owner(marker_dir: &Path) -> Owner {
    if wipe::is_public(marker_dir) {
        Owner::Public
    } else {
        Owner::Mine
    }
}

async fn set(out: &Out, lock: &Lock, st: &Status, marker_dir: &Path) -> ! {
    let old = match st.state {
        State::None | State::Skipped => None,
        _ => Some(need_pin(out, lock, st, marker_dir, "旧密码：").await),
    };
    let new = read_secret("新密码：").unwrap_or_else(|e| out.fail("failed", &e, None));
    let warn = match rapp_applock::check_rules(&new) {
        Err(_) => out.fail("failed", "密码要 4 到 20 个字符", None),
        Ok(w) => w,
    };
    let again = read_secret("再输一遍：").unwrap_or_else(|e| out.fail("failed", &e, None));
    if again != new {
        out.fail("failed", "两次输入不一样", None);
    }
    let done = match &old {
        Some(old) => lock.change(old, &new),
        // A public computer (its mark outlives a wipe) is set up as one again; `rapp lock public off` changes that.
        None => lock
            .setup(first_owner(marker_dir), Some(&new))
            .map(|()| Checked::Open),
    };
    match done {
        // The reminder rides along: in words on stderr, or as `warn` in the one JSON result.
        Ok(Checked::Open) => {
            if let Some(w) = warn {
                out.progress(&format!("提醒：{w}"));
            }
            out.ok(json!({"state": "locked", "warn": warn}), "密码设好了。")
        }
        Ok(c) => refused(out, st, c, marker_dir).await,
        Err(e) => out.fail("failed", &format!("没有成功：{e}"), None),
    }
}

/// Reads the password and has the lock check it, which counts a wrong one. Returns it when right.
async fn need_pin(out: &Out, lock: &Lock, st: &Status, marker_dir: &Path, prompt: &str) -> String {
    match st.state {
        State::Broken => out.fail("failed", &status_line(st), None),
        State::Waiting => out.fail(
            "waiting",
            &format!("连错 {} 次，还要等 {} 秒。", st.fails, st.wait_secs),
            None,
        ),
        _ => {}
    }
    let pin = read_secret(prompt).unwrap_or_else(|e| out.fail("failed", &e, None));
    match lock.check(&pin) {
        Checked::Open => pin,
        c => refused(out, st, c, marker_dir).await,
    }
}

/// A password the lock did not take (a check, or a change whose own check counted it): says why and exits; the
/// fifth wrong one on a public computer wipes it.
async fn refused(out: &Out, st: &Status, c: Checked, marker_dir: &Path) -> ! {
    match c {
        Checked::Open => out.fail("failed", "没有成功", None),
        Checked::Wrong { left_before_wait } => {
            let rest = if st.owner == Some(Owner::Public) {
                format!("再错 {left_before_wait} 次，这台会被清除。")
            } else {
                format!("再错 {left_before_wait} 次要等一会儿。")
            };
            out.fail("wrong_pin", &format!("密码不对。{rest}"), None)
        }
        Checked::Waiting { secs } => {
            out.fail("waiting", &format!("连错太多次，还要等 {secs} 秒。"), None)
        }
        Checked::Wipe => do_wipe(out, marker_dir, true).await,
        Checked::Broken => out.fail("failed", "这台的锁记录坏了，只能清除（rapp wipe）。", None),
        Checked::NotAllowed => out.fail("failed", "没有成功：这里不能这样验证", None),
    }
}

pub async fn wipe(yes: bool, json: bool) {
    let out = Out { json };
    let marker_dir = rapp_net::config::platform_config_dir();
    finish_interrupted(&out, &marker_dir);
    if !yes {
        eprint!("要清除本机 rApp 的数据，下次打开是一台新设备。要继续，请输入 wipe：");
        let _ = std::io::stderr().flush();
        if read_line().map(|l| l.trim() != "wipe").unwrap_or(true) {
            out.fail("failed", "没有清除", None);
        }
    }
    do_wipe(&out, &marker_dir, false).await
}

const OLD_SERVICE: &str = "后台服务版本太旧，先升级 rApp 再清除";
const QUIT_APP: &str = "先退出 rApp 再清除";
/// How long the app's hub gets to let go of its lock: the app stops it just before it starts `rapp wipe`.
const APP_GONE: Duration = Duration::from_secs(8);
const NOT_FINISHED: &str = "后台服务没清完，再运行一次 rapp wipe";
const HUNG: &str = "后台服务没有回应，先退出 rApp 再试";
const SERVICE_TIMEOUT: &str = "后台服务没在 30 秒内清完";

/// How a wipe ended: what is left (empty: done), or why it was not done.
#[derive(Debug, PartialEq)]
enum Wiped {
    Left(Vec<String>),
    Refused(String),
}

/// The app's hub still holds its lock after `wait` (tried every 100 ms): the app is open.
async fn app_open(local: &Path, wait: Duration) -> bool {
    let end = std::time::Instant::now() + wait;
    loop {
        if !rapp_applock::hublock::held(local) {
            return false;
        }
        if std::time::Instant::now() >= end {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The running service wipes itself (it must stop first: it would migrate the old data back); with none
/// running, this does it. Nothing is ever deleted here while a service answers or sits there silent, or while the
/// app is open (its hub holds `hub.lock`; `app_wait` is how long it gets to let go).
/// `ask` is how long the service gets to take the command, `wait` how long to stop and wipe.
async fn wipe_core(
    local: &Path,
    p: &Places,
    (app_wait, ask, wait): (Duration, Duration, Duration),
    keychain: impl Fn() -> Vec<String>,
) -> Wiped {
    if app_open(local, app_wait).await {
        return Wiped::Refused(QUIT_APP.into());
    }
    let token = std::fs::read_to_string(local.join("ipc.token")).ok();
    let id = device_id(local);
    let mut left = match ipc::call_why(local, json!({"cmd": "wipe"}), ask).await {
        Ok(r) if r["ok"] == true => {
            if !wait_service_gone(local, token, wait).await {
                return Wiped::Refused(SERVICE_TIMEOUT.into());
            }
            // Its reply is no proof: it may have died before it wrote anything down.
            if let Some(left) = wipe::resume_if_marked(&p.marker_dir).filter(|l| !l.is_empty()) {
                return Wiped::Refused(format!("后台服务没清完：\n{}", left.join("\n")));
            }
            if id.is_some() && device_id(local) == id {
                return Wiped::Refused(NOT_FINISHED.into());
            }
            Vec::new()
        }
        Ok(r) if r["error"] == "unknown cmd" => return Wiped::Refused(OLD_SERVICE.into()),
        Ok(r) => {
            let e = r["error"].as_str().unwrap_or("");
            return Wiped::Refused(format!("后台服务没有清除：{e}"));
        }
        Err(ipc::Silence::Hung) => return Wiped::Refused(HUNG.into()),
        Err(ipc::Silence::NoOne) => wipe_here(p, &keychain),
    };
    if left.is_empty() {
        // The service's wipe leaves the keychain to us; a wipe that ran here has done it already (idempotent).
        left = keychain();
    }
    Wiped::Left(left)
}

/// `wrong_pin`: the wipe is the fifth wrong password's; it is done, and the exit still says the password was wrong.
/// How it ended is also written down for the app's next start (the app starts this and quits, so nobody reads it).
async fn do_wipe(out: &Out, marker_dir: &Path, wrong_pin: bool) -> ! {
    let local = ipc::local_dir();
    let got = wipe_core(
        &local,
        &places(marker_dir),
        (APP_GONE, CALL, SERVICE_DONE),
        forget_unlock,
    )
    .await;
    let failures = match &got {
        Wiped::Refused(why) => vec![why.clone()],
        Wiped::Left(left) => left.clone(),
    };
    if let Err(e) = wipe::write_result(marker_dir, &failures) {
        out.progress(&format!("没能记下清除结果：{e:#}"));
    }
    match got {
        Wiped::Refused(why) => out.fail("failed", &why, None),
        Wiped::Left(left) if left.is_empty() && wrong_pin => out.fail_with(
            "wrong_pin",
            "密码连错 5 次，已清除本机数据",
            json!({"wiped": true, "left": []}),
        ),
        Wiped::Left(left) if left.is_empty() => {
            out.ok(json!({"left": []}), "已清除，下次打开是一台新设备。")
        }
        Wiped::Left(left) => out.fail_with(
            "failed",
            &format!("没有清除干净：\n{}", left.join("\n")),
            json!({"left": left}),
        ),
    }
}

fn places(marker_dir: &Path) -> Places {
    Places {
        data_root: ipc::data_root().unwrap_or_else(rapp_net::config::home),
        marker_dir: marker_dir.to_path_buf(),
        log_dir: rapp_net::log::log_dir(),
        legacy_dir: rapp_net::config::legacy_dir(),
    }
}

/// The wipe with no service running; `keychain` forgets what the system keeps. What is left comes back.
fn wipe_here(p: &Places, keychain: impl FnOnce() -> Vec<String>) -> Vec<String> {
    let mut left = wipe::run(p);
    left.extend(keychain());
    left
}

/// The service stops and comes back as a new device: gone from the socket, or answering with another token.
/// False when it is still the same one after `wait`.
async fn wait_service_gone(local: &Path, token: Option<String>, wait: Duration) -> bool {
    let end = std::time::Instant::now() + wait;
    while std::time::Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let now = std::fs::read_to_string(local.join("ipc.token")).ok();
        if now != token
            || ipc::call_at(local, json!({"cmd": "state"}), Duration::from_secs(2))
                .await
                .is_err()
        {
            return true;
        }
    }
    false
}

/// The unlock passwords the system keeps for remote devices; what could not be forgotten, in words.
/// (A debug build skips them when `RAPP_TEST_NO_KEYCHAIN` is set, so tests never touch the real keychain.)
fn forget_unlock() -> Vec<String> {
    if cfg!(debug_assertions) && std::env::var_os("RAPP_TEST_NO_KEYCHAIN").is_some() {
        return Vec::new();
    }
    forget_system_unlock()
}

#[cfg(target_os = "macos")]
fn forget_system_unlock() -> Vec<String> {
    const SERVICE: &str = "com.rapp.rapp.system-password";
    // errSecItemNotFound: nothing more of ours.
    const NOT_FOUND: i32 = 44;
    for _ in 0..500 {
        match std::process::Command::new("security")
            .args(["delete-generic-password", "-s", SERVICE])
            .output()
        {
            Ok(o) if o.status.success() => {}
            Ok(o) if o.status.code() == Some(NOT_FOUND) => return Vec::new(),
            Ok(o) => {
                return vec![format!(
                    "钥匙串里记住的远端密码没能删掉：{}",
                    String::from_utf8_lossy(&o.stderr).trim()
                )]
            }
            Err(e) => {
                return vec![format!(
                    "钥匙串里记住的远端密码没能删掉：跑不了 security（{e}）"
                )]
            }
        }
    }
    vec!["钥匙串里记住的远端密码没删完".into()]
}

#[cfg(windows)]
fn forget_system_unlock() -> Vec<String> {
    let listed = match std::process::Command::new("cmdkey").arg("/list").output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(e) => {
            return vec![format!(
                "凭据管理器里记住的远端密码没能删掉：跑不了 cmdkey（{e}）"
            )]
        }
    };
    let mut left = Vec::new();
    for target in unlock_targets(&listed) {
        match std::process::Command::new("cmdkey")
            .arg(format!("/delete:{target}"))
            .output()
        {
            Ok(o) if o.status.success() => {}
            _ => left.push(format!("凭据 {target} 没能删掉，请在 rApp 里清")),
        }
    }
    left
}

/// Linux keeps no unlock passwords.
#[cfg(not(any(target_os = "macos", windows)))]
fn forget_system_unlock() -> Vec<String> {
    Vec::new()
}

/// The targets `rapp/unlock/…` in the output of `cmdkey /list`.
#[cfg_attr(not(windows), allow(dead_code))]
fn unlock_targets(listed: &str) -> Vec<String> {
    const PREFIX: &str = "rapp/unlock/";
    listed
        .lines()
        .filter_map(|l| {
            let at = l.find(PREFIX)?;
            l[at..].split_whitespace().next().map(str::to_string)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(state: State, owner: Option<Owner>, fails: u32, wait_secs: u64) -> Status {
        Status {
            state,
            owner,
            fails,
            wait_secs,
            lock_after_secs: 0,
            idle_after_secs: 0,
            quick: false,
        }
    }

    #[test]
    fn every_status_has_its_sentence() {
        assert_eq!(status_line(&st(State::None, None, 0, 0)), "这台没有上锁。");
        assert_eq!(
            status_line(&st(State::Skipped, Some(Owner::Skipped), 0, 0)),
            "这台没有上锁。"
        );
        assert_eq!(
            status_line(&st(State::Locked, Some(Owner::Mine), 0, 0)),
            "这台有锁，是你自己的电脑。"
        );
        assert_eq!(
            status_line(&st(State::Locked, Some(Owner::Public), 0, 0)),
            "这台有锁，是公共电脑。"
        );
        assert_eq!(
            status_line(&st(State::Waiting, Some(Owner::Mine), 5, 30)),
            "这台有锁，是你自己的电脑。\n连错 5 次，还要等 30 秒。"
        );
        assert!(status_line(&st(State::Broken, None, 0, 0)).contains("rapp wipe"));
        let mine = Status {
            lock_after_secs: 300,
            idle_after_secs: 600,
            ..st(State::Locked, Some(Owner::Mine), 0, 0)
        };
        assert_eq!(
            status_line(&mine),
            "这台有锁，是你自己的电脑。\n离开 5 分钟，或 10 分钟没操作，就锁上。"
        );
    }

    #[test]
    fn status_json_has_its_fields() {
        let public = Status {
            lock_after_secs: 60,
            idle_after_secs: 180,
            ..st(State::Waiting, Some(Owner::Public), 6, 60)
        };
        assert_eq!(
            status_json(&public),
            json!({"state": "waiting", "owner": "public", "fails": 6, "wait_secs": 60,
                "lock_after_secs": 60, "idle_after_secs": 180})
        );
        assert_eq!(
            status_json(&st(State::None, None, 0, 0)),
            json!({"state": "none", "owner": null, "fails": 0, "wait_secs": 0,
                "lock_after_secs": 0, "idle_after_secs": 0})
        );
    }

    #[test]
    fn device_id_comes_from_service_json() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(device_id(t.path()), None);
        std::fs::write(
            t.path().join("service.json"),
            r#"{"id":"123456789","secret":"s"}"#,
        )
        .unwrap();
        assert_eq!(device_id(t.path()).as_deref(), Some("123456789"));
        std::fs::write(t.path().join("service.json"), r#"{"id":""}"#).unwrap();
        assert_eq!(device_id(t.path()), None);
    }

    #[test]
    fn unlock_targets_are_found_in_cmdkey_output() {
        let listed = "Currently stored credentials:\n\n    Target: LegacyGeneric:target=rapp/unlock/12345\n    Type: Generic\n\n    Target: Domain:target=other\n";
        assert_eq!(
            unlock_targets(listed),
            vec!["rapp/unlock/12345".to_string()]
        );
    }

    /// A service that answers `wipe` with `wipe_reply` and `state` with ok; with `vanish` it is gone after the wipe reply.
    async fn fake_service(
        local: &Path,
        wipe_reply: Value,
        vanish: bool,
        removes: Option<std::path::PathBuf>,
    ) -> tokio::task::JoinHandle<()> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        std::fs::write(local.join("ipc.token"), "tok").unwrap();
        std::fs::write(
            local.join("ports.json"),
            json!({"ipc_port": l.local_addr().unwrap().port()}).to_string(),
        )
        .unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((s, _)) = l.accept().await else { return };
                let (r, mut w) = s.into_split();
                let mut lines = BufReader::new(r).lines();
                let _token = lines.next_line().await;
                let Ok(Some(cmd)) = lines.next_line().await else {
                    continue;
                };
                let wiping = cmd.contains("wipe");
                if wiping && wipe_reply.is_null() {
                    // Present, and says nothing.
                    std::future::pending::<()>().await;
                }
                let reply = if wiping {
                    wipe_reply.clone()
                } else {
                    json!({"ok": true})
                };
                let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
                if wiping {
                    if let Some(f) = &removes {
                        let _ = std::fs::remove_file(f);
                    }
                }
                if wiping && vanish {
                    return;
                }
            }
        })
    }

    fn here(t: &Path) -> Places {
        let p = Places {
            data_root: t.join("root"),
            marker_dir: t.join("cfg"),
            log_dir: t.join("logs"),
            legacy_dir: t.join("legacy"),
        };
        std::fs::create_dir_all(p.data_root.join("local")).unwrap();
        std::fs::write(p.data_root.join("local/service.json"), r#"{"id":"111"}"#).unwrap();
        p
    }

    #[tokio::test]
    async fn a_service_that_wipes_itself_is_waited_for_and_left_alone() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let _s = fake_service(
            &local,
            json!({"ok": true}),
            true,
            Some(local.join("service.json")),
        )
        .await;
        let asked = std::cell::Cell::new(0);
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_secs(5),
                Duration::from_secs(5),
            ),
            || {
                asked.set(asked.get() + 1);
                Vec::new()
            },
        )
        .await;
        assert_eq!(got, Wiped::Left(vec![]));
        assert_eq!(asked.get(), 1, "the keychain is ours to clear");
        assert!(!local.join("service.json").exists());
    }

    #[tokio::test]
    async fn a_service_that_cannot_wipe_is_not_wiped_under() {
        for (reply, said) in [
            (
                json!({"ok": false, "error": "wipe not available"}),
                "后台服务没有清除：wipe not available",
            ),
            (json!({"ok": false, "error": "unknown cmd"}), OLD_SERVICE),
        ] {
            let t = tempfile::tempdir().unwrap();
            let p = here(t.path());
            let local = p.data_root.join("local");
            let _s = fake_service(&local, reply, false, None).await;
            let got = wipe_core(
                &local,
                &p,
                (
                    Duration::ZERO,
                    Duration::from_secs(5),
                    Duration::from_secs(5),
                ),
                || panic!("no keychain"),
            )
            .await;
            assert_eq!(got, Wiped::Refused(said.into()));
            assert!(local.join("service.json").exists());
        }
    }

    #[tokio::test]
    async fn a_service_that_does_not_finish_in_time_is_a_failure() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let _s = fake_service(&local, json!({"ok": true}), false, None).await;
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_secs(5),
                Duration::from_millis(600),
            ),
            || panic!("no keychain"),
        )
        .await;
        assert_eq!(got, Wiped::Refused(SERVICE_TIMEOUT.into()));
        assert!(local.join("service.json").exists());
    }

    #[tokio::test]
    async fn with_no_service_it_wipes_here() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_secs(1),
                Duration::from_secs(1),
            ),
            Vec::new,
        )
        .await;
        assert_eq!(got, Wiped::Left(vec![]));
        assert!(!local.exists());
    }

    #[tokio::test]
    async fn a_stale_token_with_nobody_listening_is_no_service() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        std::fs::write(local.join("ipc.token"), "old").unwrap();
        std::fs::write(
            local.join("ports.json"),
            json!({"ipc_port": port}).to_string(),
        )
        .unwrap();
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_secs(1),
                Duration::from_secs(1),
            ),
            Vec::new,
        )
        .await;
        assert_eq!(got, Wiped::Left(vec![]));
        assert!(!local.exists());
    }

    #[tokio::test]
    async fn a_service_that_is_there_and_silent_is_not_wiped_under() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let _s = fake_service(&local, Value::Null, false, None).await;
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_millis(500),
                Duration::from_secs(1),
            ),
            || panic!("no keychain"),
        )
        .await;
        assert_eq!(got, Wiped::Refused(HUNG.into()));
        assert!(local.join("service.json").exists());
    }

    #[tokio::test]
    async fn a_service_that_vanished_without_wiping_is_a_failure() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        // It said ok and was gone, and service.json is as it was.
        let _s = fake_service(&local, json!({"ok": true}), true, None).await;
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_secs(5),
                Duration::from_secs(5),
            ),
            || panic!("no keychain"),
        )
        .await;
        assert_eq!(got, Wiped::Refused(NOT_FINISHED.into()));
        assert!(local.join("service.json").exists());
    }

    #[tokio::test]
    async fn a_marker_it_left_unfinished_is_a_failure() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        std::fs::create_dir_all(&p.marker_dir).unwrap();
        std::fs::write(p.marker_dir.join("wiping.json"), "{half").unwrap();
        let _s = fake_service(
            &local,
            json!({"ok": true}),
            true,
            Some(local.join("service.json")),
        )
        .await;
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::ZERO,
                Duration::from_secs(5),
                Duration::from_secs(5),
            ),
            || panic!("no keychain"),
        )
        .await;
        assert!(
            matches!(got, Wiped::Refused(ref m) if m.starts_with("后台服务没清完")),
            "{got:?}"
        );
    }

    #[tokio::test]
    async fn an_open_app_is_never_wiped_under() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let _app = rapp_applock::hublock::hold(&local).unwrap();
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::from_millis(300),
                Duration::from_secs(1),
                Duration::from_secs(1),
            ),
            || panic!("no keychain"),
        )
        .await;
        assert_eq!(got, Wiped::Refused(QUIT_APP.into()));
        assert!(local.join("service.json").exists());
    }

    #[tokio::test]
    async fn an_app_that_just_stopped_is_waited_for() {
        let t = tempfile::tempdir().unwrap();
        let p = here(t.path());
        let local = p.data_root.join("local");
        let app = rapp_applock::hublock::hold(&local).unwrap();
        // The app stops its hub right before it starts `rapp wipe`: the hub lets go a moment later.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(app);
        });
        let got = wipe_core(
            &local,
            &p,
            (
                Duration::from_secs(5),
                Duration::from_secs(1),
                Duration::from_secs(1),
            ),
            Vec::new,
        )
        .await;
        assert_eq!(got, Wiped::Left(vec![]));
        assert!(!local.exists());
    }

    #[test]
    fn a_device_set_up_from_nothing_is_public_where_the_mark_is() {
        let t = tempfile::tempdir().unwrap();
        let cfg = t.path().join("cfg");
        assert_eq!(first_owner(&cfg), Owner::Mine);
        wipe::set_public(&cfg, true).unwrap();
        assert_eq!(first_owner(&cfg), Owner::Public);
        // What `rapp lock set` then saves.
        let local = t.path().join("local");
        let lock = Lock::new(&local, "111").with_params(rapp_applock::Params {
            m_kib: 64,
            t: 1,
            p: 1,
        });
        lock.setup(first_owner(&cfg), Some("hunter22")).unwrap();
        assert_eq!(lock.status().owner, Some(Owner::Public));
    }

    #[test]
    fn wipe_here_wipes_and_adds_what_the_keychain_could_not() {
        let t = tempfile::tempdir().unwrap();
        let p = Places {
            data_root: t.path().join("root"),
            marker_dir: t.path().join("cfg"),
            log_dir: t.path().join("logs"),
            legacy_dir: t.path().join("legacy"),
        };
        std::fs::create_dir_all(p.data_root.join("local")).unwrap();
        std::fs::write(p.data_root.join("local/service.json"), "{}").unwrap();
        assert_eq!(
            wipe_here(&p, || vec!["钥匙串没删掉".into()]),
            vec!["钥匙串没删掉".to_string()]
        );
        assert!(!p.data_root.join("local").exists());
        assert!(p.data_root.is_dir());
    }
}
