//! `rapp-cli share|unshare|hosts|pipe|update` — talks to the local service's IPC only.

// The JetKVM build (`--no-default-features --features edge`, rapp-edge design §3.1) leaves out whole commands; what only
// they used is left over there, on purpose.
#![cfg_attr(not(feature = "full"), allow(dead_code, unused_imports, unused_variables, unused_mut))]
//! The service's `local/` directory is found the way the service finds it (`$RAPP_HOME`, the
//! `data-root` pointer, `~/rapp`); `$RAPP_LOCAL` names it directly (for tests).

mod app;
mod args;
mod auth;
mod backup;
#[cfg(feature = "full")]
mod canvas;
mod center;
#[cfg(feature = "full")]
mod chat;
#[cfg(feature = "full")]
mod tv;
#[cfg(feature = "full")]
mod rt;
mod emit;
mod face;
#[cfg(feature = "full")]
mod gather;
// Called on Windows only; its tests run everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
mod gui;
#[cfg(feature = "full")]
mod host;
#[cfg(feature = "full")]
mod host_cron;
#[cfg(feature = "full")]
mod onboard;
#[cfg(feature = "full")]
mod pack;
#[cfg(feature = "full")]
mod wear;
#[cfg(feature = "full")]
mod webp;
#[cfg(feature = "full")]
mod mcp;
#[cfg(feature = "full")]
mod mcp_check;
#[cfg(feature = "full")]
mod mcp_conf;
#[cfg(feature = "full")]
mod mcp_proc;
mod ipc;
mod components;
#[cfg(feature = "full")]
mod ctx;
#[cfg(feature = "full")]
mod ctx_pm;
#[cfg(feature = "full")]
mod diag;
mod doctor;
#[cfg(feature = "full")]
mod doc;
#[cfg(feature = "full")]
mod ctx_table;
#[cfg(feature = "full")]
mod ctx_store;
mod statusline;
mod tokens;
mod load;
#[cfg(feature = "full")]
mod lock;
mod metric;
mod out;
// Pure; called on macOS only, its tests run everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod owner;
mod res;
mod res_beside;
mod say;
// Called on macOS only, its tests run everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod screen;
mod session;
mod setup;
mod term;
mod trust;
mod audit;
mod sec;
#[cfg(feature = "full")]
mod update;
#[cfg(feature = "full")]
mod view;
#[cfg(feature = "full")]
mod who;
#[cfg(feature = "full")]
mod voice;
#[cfg(feature = "full")]
mod speak;
#[cfg(feature = "full")]
mod speak_check;
#[cfg(feature = "full")]
mod speak_wav;

use args::Cmd;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";

fn fail(line: &str) -> ! {
    eprintln!("{line}");
    std::process::exit(1)
}

/// Sends `cmd` and reads its one reply line; the reader is returned for `pipe`, whose stream
/// follows the reply. The service not answering exits 3.
async fn call(cmd: Value) -> (Value, ipc::Reader, ipc::Writer) {
    match ipc::open(cmd).await {
        Ok(r) => r,
        Err(ipc::Gone) => {
            eprintln!("{NOT_RUNNING}");
            std::process::exit(out::exit_code("not_running"))
        }
    }
}

fn error_of(reply: &Value) -> &str {
    reply["error"].as_str().unwrap_or("")
}

#[tokio::main]
async fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    // Windows: UTF-8 on the console, and no subcommand starts the interface (spec §5.1).
    #[cfg(windows)]
    {
        rapp_net::win::console_utf8();
        if let Some(gui_args) = gui::launch_args(&argv) {
            let own = std::env::current_exe().unwrap_or_default();
            match gui::gui_exe(&own, &|p| p.is_file(), &|p| std::fs::read_to_string(p).ok()) {
                Ok(p) => {
                    use std::process::Stdio;
                    let started = std::process::Command::new(&p)
                        .args(&gui_args)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                    if let Err(e) = started {
                        fail(&format!("rApp 的界面程序没有启动（{}：{e}）", p.display()));
                    }
                    std::process::exit(0);
                }
                Err(p) => fail(&format!("找不到 rApp 的界面程序（{}）", p.display())),
            }
        }
    }
    if argv == ["--version"] {
        println!("rapp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if argv.is_empty() || argv[0] == "-h" || argv[0] == "--help" {
        // This device's Host first, when it has one (reliability step 1 §10.3): asked for 1 s at most, never holding the help up.
        if let Ok(r) = ipc::call(json!({"cmd": "host_health"}), std::time::Duration::from_secs(1)).await {
            if let Some(head) = args::help_head(&r) {
                println!("{head}\n");
            }
        }
        println!("{}", args::USAGE);
        return;
    }
    let cmd = match args::parse(&argv) {
        Ok(c) => c,
        Err(line) => {
            // `rapp speak` tells its usage errors as its other failures (spec R3.10 note): stdout may be the sound.
            #[cfg(feature = "full")]
            if argv.first().is_some_and(|a| a == "speak") {
                speak::bad_usage(&argv[1..], &line);
            }
            if let Some(json) = term::asked(&argv) {
                term::bad_usage(json, &line);
            }
            if let Some(json) = app::asked(&argv) {
                app::bad_usage(json, &line);
            }
            // An agent asking for JSON gets its usage error as JSON too.
            let own = argv.iter().take_while(|a| *a != "--").any(|a| a == "--json");
            if matches!(argv.first().map(String::as_str), Some("update" | "load" | "emit" | "components" | "tokens" | "ctx" | "auth" | "trust" | "audit" | "host" | "lock" | "wipe" | "diag" | "gather" | "canvas" | "who" | "doc" | "doctor" | "view" | "sec" | "tv")) && own {
                out::Out { json: true }.fail("usage", &line, None);
            }
            eprintln!("{line}\n{}", args::USAGE);
            std::process::exit(2);
        }
    };
    match cmd {
        Cmd::Share { ports, .. } if ports.is_empty() => {
            let (r, ..) = call(json!({"cmd":"shares"})).await;
            if r["ok"] != true {
                fail(&format!("没有成功：{}", error_of(&r)));
            }
            print!("{}", say::table(&r));
        }
        Cmd::Share { ports, allow, raw, note, proto } => {
            // What is not written is not sent: the service keeps what the port's share has now.
            let mut c = json!({"cmd":"share","ports":ports});
            if raw {
                c["raw"] = json!(true);
            }
            if !allow.is_empty() {
                c["allow"] = json!(allow);
            }
            if let Some(n) = note {
                c["note"] = json!(n);
            }
            if let Some(p) = proto {
                c["proto"] = json!(p);
            }
            let (r, ..) = call(c).await;
            if r["ok"] != true {
                fail(&say::share_error(error_of(&r)));
            }
            print!("{}", say::shared(&r));
        }
        Cmd::Unshare { port } => {
            let (r, ..) = call(json!({"cmd":"unshare","port":port})).await;
            if r["ok"] != true {
                fail(&say::share_error(error_of(&r)));
            }
            if r["was"] == true {
                println!("已取消分享 {port}");
            } else {
                println!("{port} 本来就没有分享");
            }
        }
        Cmd::Hosts { fresh } => {
            let (r, ..) = call(json!({"cmd":"hosts","fresh":fresh})).await;
            if r["ok"] != true {
                fail(&format!("没有成功：{}", error_of(&r)));
            }
            print!("{}", say::hosts(&r));
        }
        Cmd::Connect => {
            let cmd = ipc::with_owner(json!({"cmd":"connect"})).unwrap_or_else(|e| fail(&e));
            let (r, ..) = call(cmd).await;
            match r["text"].as_str() {
                // The string alone on stdout, so it can be piped; the warning goes beside it.
                Some(text) => {
                    println!("{text}");
                    eprintln!("它等同于密码，只发给本人");
                }
                None if error_of(&r) == "unknown cmd" => fail("先升级本机的 rApp 服务"),
                None if error_of(&r) == ipc::OWNER_REFUSED => fail(ipc::OWNER_ONLY_LINE),
                None => fail(&format!("没有成功：{}", error_of(&r))),
            }
        }
        Cmd::Center { on } => {
            let mut c = json!({"cmd":"state"});
            if let Some(on) = on {
                c["on"] = json!(on);
            }
            let (r, ..) = call(c).await;
            if r["ok"] != true {
                fail(&format!("没有成功：{}", error_of(&r)));
            }
            match on {
                Some(true) if r["running"] != true => {
                    let e = r["error"].as_str().unwrap_or("");
                    fail(&format!("没有成功：{}", if e.is_empty() { "中心服务没有起来" } else { e }));
                }
                Some(true) => {
                    println!("已打开中心服务");
                    if let Some(w) = say::other_centers(&r) {
                        println!("{w}");
                    }
                }
                Some(false) => println!("已关掉中心服务"),
                None => {}
            }
            print!("{}", say::state(&r));
        }
        Cmd::CenterPrefs => center::prefs().await,
        Cmd::CenterBackup(what) => backup::run(what).await,
        Cmd::Pipe { to, port } => pipe(to, port).await,
        Cmd::Load { .. } | Cmd::LoadPick { .. } => load::run(cmd).await,
        Cmd::Components { what, device, json } => components::run(what, device, json).await,
        Cmd::Auth { what, json } => auth::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Ctx { what, json } => ctx::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Gather { what, json } => gather::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Canvas { what, json } => canvas::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Who { what, json } => std::process::exit(who::run(what, json).await),
        #[cfg(feature = "full")]
        Cmd::Chat { what, json } => chat::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Tv { what, json } => tv::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Rt { what, json } => rt::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Mcp(what) => mcp::run(what).await,
        #[cfg(feature = "full")]
        Cmd::Voice { what, json } => voice::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Speak(what) => speak::run(what).await,
        Cmd::Tokens { what, json } => tokens::run(what, json).await,
        Cmd::Metric { what, json } => metric::run(what, json).await,
        Cmd::Trust { what, json } => trust::run(what, json).await,
        Cmd::Audit { days, json } => audit::run(days, json),
        Cmd::Sec(s) => sec::run(s).await,
        #[cfg(feature = "full")]
        Cmd::Lock { what, json } => lock::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Wipe { yes, json } => lock::wipe(yes, json).await,
        #[cfg(feature = "full")]
        Cmd::Diag { what, device, json } => diag::run(what, device, json).await,
        Cmd::Doctor { net, json } => std::process::exit(doctor::run(net, json).await),
        #[cfg(feature = "full")]
        Cmd::View(ask) => std::process::exit(view::run(ask).await),
        #[cfg(feature = "full")]
        Cmd::Host { what, opts } => host::run(what, opts).await,
        Cmd::Statusline { agy } => statusline::run(agy),
        Cmd::Emit { .. } => emit::run(cmd).await,
        Cmd::Res { what, json } => res::run(what, json).await,
        #[cfg(feature = "full")]
        Cmd::Doc { what, json } => doc::run(what, json).await,
        Cmd::Term { what, json } => term::run(what, json).await,
        Cmd::App { what, json } => app::run(what, json).await,
        Cmd::TermRestore { list, forget, picks } => term_restore(list, forget, picks).await,
        #[cfg(feature = "full")]
        Cmd::Update { what, yes, timeout, proxy, json } => update::run(what, yes, timeout, proxy, out::Out { json }).await,
        Cmd::Owner { name } => owner_cmd(name),
        Cmd::PasswordSet { stdin } => setup::password_set(stdin).await,
        Cmd::Relay { set } => setup::relay(set).await,
        #[cfg(feature = "full")]
        Cmd::UpdateProxy { proxy } => setup::update_proxy(proxy).await,
        Cmd::Screen { what } => screen_cmd(what),
    }
}

/// `rapp screen install|uninstall|status`: the script inside the app does the root work; status asks the
/// screen-only daemon.
#[cfg(target_os = "macos")]
fn screen_cmd(what: screen::What) {
    use rapp_svc_macos::{client, paths, proto::Request};
    use std::time::Duration;
    if what == screen::What::Status {
        let installed = std::path::Path::new("/Library/LaunchDaemons/com.rapp.screen-daemon.plist").exists();
        let owner = std::fs::read_to_string(paths::OWNER_FILE).ok().and_then(|f| screen::owner_name(&f));
        let daemon = client::request(&paths::screen_sock_path(), &Request::Status, Duration::from_secs(3))
            .map(|r| serde_json::to_value(r).unwrap_or_default());
        for l in screen::status_lines(installed, owner.as_deref(), &daemon) {
            println!("{l}");
        }
        return;
    }
    // SAFETY: geteuid has no preconditions.
    let euid = unsafe { libc::geteuid() };
    let owner = match screen::root_job(what, euid, std::env::var("SUDO_USER").ok().as_deref()) {
        Ok(o) => o,
        Err(said) => {
            eprintln!("{}", said.line);
            std::process::exit(said.code);
        }
    };
    let action = if what == screen::What::Install { "install" } else { "uninstall" };
    let script = format!("{}/Contents/Resources/screen-install.sh", paths::APP);
    match std::process::Command::new("/bin/bash").args([&script, action, paths::APP, &owner]).status() {
        Ok(s) if s.success() => println!("{}", if what == screen::What::Install { "已装上" } else { "已去掉" }),
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => fail(&format!("没有成功：跑不了 {script}（{e}）")),
    }
}

#[cfg(not(target_os = "macos"))]
fn screen_cmd(_what: screen::What) {
    eprintln!("rapp screen 只用于 macOS");
    std::process::exit(2);
}

/// `rapp owner [名字]`: asks `rapp-daemon` directly (the service is not involved).
#[cfg(target_os = "macos")]
fn owner_cmd(name: Option<String>) {
    use rapp_svc_macos::{client, paths, proto::Request};
    use std::time::Duration;
    let ask = |req: &Request, wait: Duration| {
        client::request(&paths::sock_path(), req, wait).map(|r| serde_json::to_value(r).unwrap_or_default())
    };
    let said = match name {
        None => owner::show(ask(&Request::Status, Duration::from_secs(3))),
        Some(n) => {
            // SAFETY: geteuid has no preconditions.
            let euid = unsafe { libc::geteuid() };
            owner::set(&n, euid, |n| ask(&Request::SetOwner { name: n.to_string() }, Duration::from_secs(10)))
        }
    };
    if said.err {
        eprintln!("{}", said.line);
    } else {
        println!("{}", said.line);
    }
    std::process::exit(said.code);
}

#[cfg(not(target_os = "macos"))]
fn owner_cmd(_name: Option<String>) {
    eprintln!("rapp owner 只用于 macOS");
    std::process::exit(2);
}

/// `rapp term restore`: always sends explicit keys, resolved from one `term_saved` call, so what is restored is
/// what `--list` shows. `--forget` with picks, which are keys, deletes those records.
async fn term_restore(list: bool, forget: bool, picks: Vec<String>) {
    if forget && !picks.is_empty() {
        let (r, ..) = call(json!({"cmd":"term_delete","keys":picks})).await;
        if r["ok"] != true {
            fail(&say::forget_error(error_of(&r)));
        }
        let (n, left) = (r["deleted"].as_u64().unwrap_or(0), say::not_deleted(&r));
        if n == 0 && left.is_empty() {
            fail("没有成功：一份也没有删掉");
        }
        println!("已删掉 {n} 份");
        if !left.is_empty() {
            fail(&left.join("\n"));
        }
        return;
    }
    if forget {
        let (r, ..) = call(json!({"cmd":"term_forget"})).await;
        if r["ok"] != true {
            fail(&say::forget_error(error_of(&r)));
        }
        println!("已清掉 {} 个", r["forgot"].as_u64().unwrap_or(0));
        return;
    }
    let (saved, ..) = call(json!({"cmd":"term_saved"})).await;
    if saved["ok"] != true {
        fail(&format!("没有成功：{}", say::plain(error_of(&saved))));
    }
    if list {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        print!("{}", say::saved_table(&saved, now));
        return;
    }
    if saved["saved"].as_array().is_none_or(Vec::is_empty) {
        println!("没有可以恢复的终端");
        return;
    }
    let keys = match say::pick_keys(&saved, &picks) {
        Ok(k) => k,
        Err(line) => {
            eprintln!("{line}");
            std::process::exit(2);
        }
    };
    let (r, ..) = call(json!({"cmd":"term_restore","keys":keys})).await;
    let (line, failed) = say::restored(&r);
    if failed {
        fail(&line);
    }
    println!("{line}");
}

/// Stdin to the port and the port to stdout; either end finishing is passed on as a half-close.
async fn pipe(to: String, port: u16) {
    let (r, mut from_port, mut to_port) = call(json!({"cmd":"pipe","to":to,"port":port})).await;
    if r["ok"] != true {
        fail(&say::pipe_error(&to, port, error_of(&r)));
    }
    let up = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut tokio::io::stdin(), &mut to_port).await;
        let _ = to_port.shutdown().await;
    });
    let down = tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        let _ = tokio::io::copy(&mut from_port, &mut out).await;
        let _ = out.flush().await;
    });
    let _ = down.await;
    let _ = up.await;
    // A blocking read of stdin must not keep the runtime from ending.
    std::process::exit(0);
}
