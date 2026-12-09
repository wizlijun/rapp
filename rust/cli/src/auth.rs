//! `rapp auth give|take|ls|run` (auth spec §3): hand a device a pass to the key vault on this computer, and run commands
//! with one. The service keeps the packs; here are the files it is made from, the note in the center service of which device
//! has the vault, and the command itself.
//!
//! Nothing of `env` but its names' line numbers is ever printed.

use crate::center::{self, Why};
use crate::ipc;
use crate::out::Out;
use crate::say::{columns, plain};
use rapp_net::auth_pack;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub enum What {
    /// `moving`: the vault was on another device until now.
    Give { to: String, dir: String, secs: u64, moving: bool },
    Take { to: String },
    Ls { log: bool },
    Run { from: Option<String>, cmd: Vec<String> },
}

const FOR_ERROR: &str = "--for 后面写时长，比如 30m、8h、3d，最短 1 分钟，最长 90 天";
const WEEK: u64 = 7 * 86_400;
/// The center service's document that says which device has the vault: `{"v":1,"vault":"<id>"}`.
const DOC: &str = "auth";
/// How long the service has for one command: it waits 10 s for the other device itself.
const WAIT: Duration = Duration::from_secs(25);
/// How long `run` waits for the center service: it may be on the very computer that sleeps.
const CENTER_WAIT: Duration = Duration::from_secs(8);
/// The exit code of `run` when the command did not run: one that commands themselves hardly use.
const NOT_RUN: i32 = 125;

/// The command after `auth`, and whether `--json` was there.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let Some((name, rest)) = args.split_first() else { return Err("要写 give、take、ls 或 run".into()) };
    if name == "run" {
        return parse_run(rest).map(|w| (w, false));
    }
    if !["give", "take", "ls"].contains(&name.as_str()) {
        return Err(format!("不认识的命令：auth {name}"));
    }
    let (mut json, mut log, mut moving, mut secs, mut words) = (false, false, false, WEEK, Vec::new());
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--log" if name == "ls" => log = true,
            "--move" if name == "give" => moving = true,
            "--for" if name == "give" => secs = it.next().and_then(|v| seconds(v)).ok_or(FOR_ERROR)?,
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            _ => words.push(a.clone()),
        }
    }
    let (count, missing) = match name.as_str() {
        "give" => (2, "要写设备和目录"),
        "take" => (1, "要写设备"),
        _ => (0, ""),
    };
    if let Some(extra) = words.get(count) {
        return Err(format!("多写了：{extra}"));
    }
    if words.len() < count {
        return Err(missing.into());
    }
    let mut w = words.into_iter();
    let mut word = || w.next().unwrap_or_default();
    Ok((
        match name.as_str() {
            "give" => What::Give { to: word(), dir: word(), secs, moving },
            "take" => What::Take { to: word() },
            _ => What::Ls { log },
        },
        json,
    ))
}

fn parse_run(args: &[String]) -> Result<What, String> {
    let at = args.iter().position(|a| a == "--").ok_or("命令前面要写 --")?;
    let (mut from, mut it) = (None, args[..at].iter());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" => from = Some(it.next().ok_or("--from 后面要写设备")?.clone()),
            flag if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            extra => return Err(format!("多写了：{extra}")),
        }
    }
    let cmd = args[at + 1..].to_vec();
    if cmd.is_empty() {
        return Err("-- 后面要写命令".into());
    }
    Ok(What::Run { from, cmd })
}

/// `30m`, `8h`, `3d` in seconds, from a minute to 90 days.
fn seconds(s: &str) -> Option<u64> {
    let unit = match s.chars().last()? {
        'm' => 60,
        'h' => 3600,
        'd' => 86_400,
        _ => return None,
    };
    let n = &s[..s.len() - 1];
    let n: u64 = n.bytes().all(|b| b.is_ascii_digit()).then(|| n.parse().ok())??;
    n.checked_mul(unit).filter(|secs| (60..=90 * 86_400).contains(secs))
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    match what {
        What::Give { to, dir, secs, moving } => give(out, &to, Path::new(&dir), secs, moving).await,
        What::Take { to } => take(out, &to).await,
        What::Ls { log: false } => {
            let r = ask(out, json!({"cmd":"auth_ls"})).await;
            out.ok(json!({"given": r["given"], "broken": r["broken"], "have": r["have"]}), list_text(&r, now(), &minute).trim_end())
        }
        What::Ls { log: true } => {
            let r = ask(out, json!({"cmd":"auth_log"})).await;
            out.ok(json!({"log": r["log"]}), log_text(&r, &second).trim_end())
        }
        What::Run { from, cmd } => run_with(from, cmd).await,
    }
}

/// One command to the service; any failure ends here.
async fn ask(out: Out, cmd: Value) -> Value {
    let Ok(r) = ipc::call(cmd, WAIT).await else { out.fail("not_running", crate::NOT_RUNNING, None) };
    if r["ok"] != true {
        let (code, mut line) = said(crate::error_of(&r));
        let known: Vec<String> = r["known"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(plain)).collect();
        if !known.is_empty() {
            line.push_str(&format!("\n登录过的有：{}", known.join("、")));
        }
        out.fail(code, &line, None);
    }
    r
}

// ---- which device has the vault ----

fn vault_in(doc: &Value) -> Option<String> {
    doc["vault"].as_str().filter(|id| rapp_net::crypto::is_valid_id(id)).map(str::to_string)
}

async fn vault() -> Result<Option<String>, Why> {
    let url = center::url().await?;
    Ok(vault_in(&center::get_doc(&url, DOC).await?.1))
}

/// Writes down that `me` has the vault, unless it says so already or names another device (`moving`: over that too).
async fn record(url: &str, me: &str, moving: bool) -> Result<(), Why> {
    edit(url, &|now| now.is_none() || (moving && now != Some(me)), &json!({"v": 1, "vault": me})).await
}

/// Takes the note away, if it is about `me`.
async fn clear(url: &str, me: &str) -> Result<(), Why> {
    edit(url, &|now| now == Some(me), &json!({"v": 1})).await
}

/// Makes the document `next` if `when` takes the vault it names.
async fn edit(url: &str, when: &dyn Fn(Option<&str>) -> bool, next: &Value) -> Result<(), Why> {
    let fits = |doc: &Value| when(vault_in(doc).as_deref());
    if !fits(&center::get_doc(url, DOC).await?.1) {
        return Ok(());
    }
    // Changed meanwhile: looked at again.
    center::edit_doc(url, DOC, now() * 1000, &|doc| if fits(&doc) { next.clone() } else { doc }).await
}

// ---- give, take ----

async fn give(out: Out, to: &str, dir: &Path, secs: u64, moving: bool) {
    let shown = |p: &Path| plain(&p.display().to_string());
    if !dir.is_dir() {
        out.fail("failed", &format!("没有这个目录：{}", shown(dir)), None);
    }
    if let Some(line) = too_open(dir) {
        out.fail("too_open", &line, None);
    }
    let read = |name: &str| match std::fs::read(dir.join(name)) {
        Ok(b) => match String::from_utf8(b) {
            Ok(t) => Some(t),
            Err(_) => out.fail("failed", &format!("{} 不是 UTF-8 文字", shown(&dir.join(name))), None),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => out.fail("failed", &format!("读不了 {}：{}", shown(&dir.join(name)), e.kind()), None),
    };
    let Some(env) = read("env") else { out.fail("failed", &format!("目录里没有 env：{}", shown(dir)), None) };
    let status = ask(out, json!({"cmd":"status"})).await;
    let me = status["id"].as_str().unwrap_or("").to_string();
    // Asked before anything is done: there is one vault.
    let known = vault().await;
    if let Ok(Some(other)) = &known {
        if *other != me && !moving {
            out.fail("other_vault", &format!("金库记在另一台设备上（{other}）。金库换到这台了，就加上 --move；那台还在的话，先在那台逐台 rapp auth take"), None);
        }
    }
    let r = ask(out, json!({"cmd":"auth_give","to":to,"env":env,"ca":read("ca.pem"),"keys":read("keys"),"secs":secs})).await;
    let noted = match known {
        Ok(Some(v)) if v == me => Ok(()),
        Ok(_) => note_vault(&me, moving).await,
        Err(why) => Err(why),
    };
    let mut text = match r["self"] == true {
        true => format!("已给本机，到 {} 为止", minute(r["until"].as_u64().unwrap_or(0))),
        false => format!("已给 {}，到 {} 为止", plain(r["name"].as_str().unwrap_or("")), minute(r["until"].as_u64().unwrap_or(0))),
    };
    for p in r["ports"].as_array().into_iter().flatten() {
        match (r["self"] == true, p["local"].as_u64()) {
            (true, _) => {}
            (_, Some(n)) => text.push_str(&format!("\n端口 {} 分享给它了，分享号 {n}", p["port"])),
            (_, None) => text.push_str(&format!("\n端口 {} 分享给它了（没有空的分享号）", p["port"])),
        }
    }
    let from = noted.is_err().then(|| format!("rapp auth run --from {me} -- <命令>"));
    if let (Err(why), Some(from)) = (&noted, &from) {
        text.push_str(&format!("\n没能记下金库在这台（{}）。对方第一次要这样运行：{from}", plain(&why.to_string())));
    }
    let more = json!({"id": r["id"], "name": r["name"], "self": r["self"], "until": r["until"], "ports": r["ports"], "recorded": noted.is_ok()});
    out.ok(more, &text)
}

async fn note_vault(me: &str, moving: bool) -> Result<(), Why> {
    record(&center::url().await?, me, moving).await
}

async fn take(out: Out, to: &str) {
    let r = ask(out, json!({"cmd":"auth_take","to":to})).await;
    let name = plain(r["name"].as_str().unwrap_or(""));
    let mut text = match r["broken"] == true {
        true => format!("已删掉通行包 {name}，看不出原来给了谁\n给它开的端口没有关，运行 rapp share 看一下分享给了谁\n通行证本身还有效，要在金库里撤掉"),
        false => format!("已收回 {name} 的通行包\n通行证本身还有效，要在金库里撤掉"),
    };
    for port in r["open"].as_array().into_iter().flatten() {
        text.push_str(&format!("\n端口 {port} 现在分享给所有设备，那台还连得上；不想这样就运行 rapp unshare {port}"));
    }
    if r["left"] == 0 {
        let cleared = async {
            let status = ipc::call(json!({"cmd":"status"}), CENTER_WAIT).await.map_err(|_| Why::NoService)?;
            clear(&center::url().await?, status["id"].as_str().unwrap_or("")).await
        };
        // Without a center service there is no note to take away.
        if let Err(why @ (Why::Offline(_) | Why::Reply(_))) = cleared.await {
            text.push_str(&format!("\n中心服务里还记着金库在这台（{}）", plain(&why.to_string())));
        }
    }
    out.ok(json!({"id": r["id"], "name": r["name"], "left": r["left"], "open": r["open"], "broken": r["broken"] == true}), &text)
}

/// What to say when others may open `dir` or a file of the pack in it.
fn too_open(dir: &Path) -> Option<String> {
    let (path, mode) = auth_pack::too_open(dir)?;
    let path = plain(&path.display().to_string());
    Some(format!("别的用户也打得开这里：{path}\n先运行：chmod {mode:o} '{path}'"))
}

// ---- run ----

async fn run_with(from: Option<String>, cmd: Vec<String>) {
    if cfg!(windows) {
        not_run("Windows 上暂不支持 rapp auth run");
    }
    let auth = ipc::local_dir().join("auth");
    // Before asking: what comes is written with the right mode, and would hide that the file was open until now.
    if let Some(line) = too_open(&auth.join("in")) {
        not_run(&line);
    }
    let get = |more: Value| async move {
        let mut cmd = json!({"cmd":"auth_get"});
        cmd.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        ipc::call(cmd, WAIT).await.unwrap_or_else(|_| not_run(crate::NOT_RUNNING))
    };
    // Asked at the same time: a word about it is only needed when the vault has no answer, and that takes as long.
    let center = from.is_none().then(|| tokio::spawn(tokio::time::timeout(CENTER_WAIT, vault())));
    let mut r = get(from.map_or(json!({}), |f| json!({"from": f}))).await;
    if let (Some(center), false) = (center, r["ok"] == true) {
        let first = crate::error_of(&r) == "no vault";
        let named = match center.await {
            Ok(Ok(named)) => named,
            _ => Err(Why::Offline("中心服务没有回答".into())),
        };
        match named {
            Ok(Some(id)) if first => r = get(json!({"center": id})).await,
            Ok(None) if first => not_run(&format!("{}\n中心服务也没有记", said("no vault").1)),
            Err(why) if first => not_run(&format!("{}\n{}", said("no vault").1, plain(&why.to_string()))),
            Ok(Some(id)) if !std::fs::read_to_string(auth.join("from")).unwrap_or_default().starts_with(&id) => {
                not_run(&format!("{}\n中心服务记的金库是另一台（{id}）。金库换过的话，这样运行一次：rapp auth run --from {id} -- <命令>", said(crate::error_of(&r)).1))
            }
            _ => {}
        }
    }
    if r["ok"] != true {
        not_run(&said(crate::error_of(&r)).1);
    }
    let dir = PathBuf::from(r["dir"].as_str().unwrap_or(""));
    if let Some(line) = too_open(&dir) {
        not_run(&line);
    }
    let addr = |port: u16| r["ports"].as_array()?.iter().find(|p| p["port"] == port)?["addr"].as_str().map(str::to_string);
    let vars = std::fs::read_to_string(dir.join("env")).ok().and_then(|t| auth_pack::parse(&t).ok()?.fill(dir.to_str()?, &addr).ok());
    // Taken back or given anew in this very moment.
    let Some(vars) = vars else { not_run("通行包刚刚变了，再运行一次") };
    become_cmd(&cmd, vars)
}

fn not_run(line: &str) -> ! {
    eprintln!("{line}\n命令没有运行");
    std::process::exit(NOT_RUN)
}

/// Puts the command in this process's place, so its exit code, its signals and its terminal are its own.
#[cfg(unix)]
fn become_cmd(cmd: &[String], vars: Vec<(String, String)>) -> ! {
    use std::os::unix::process::CommandExt;
    let e = std::process::Command::new(&cmd[0]).args(&cmd[1..]).envs(vars).exec();
    let found = e.kind() != std::io::ErrorKind::NotFound;
    eprintln!("{}：{}", if found { "不能运行这条命令" } else { "找不到这条命令" }, plain(&cmd[0]));
    // As a shell says it.
    std::process::exit(if found { 126 } else { 127 })
}

#[cfg(not(unix))]
fn become_cmd(_cmd: &[String], _vars: Vec<(String, String)>) -> ! {
    not_run("这个系统上暂不支持 rapp auth run")
}

// ---- what is printed ----

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn second(secs: u64) -> String {
    center::local_time(secs.saturating_mul(1000))
}

/// Without the seconds (and, where the time is UTC, still saying so).
fn minute(secs: u64) -> String {
    let t = second(secs);
    format!("{}{}", t.get(..16).unwrap_or(&t), t.get(19..).unwrap_or(""))
}

fn list_text(r: &Value, now: u64, time: &dyn Fn(u64) -> String) -> String {
    let text = |v: &Value| plain(v.as_str().unwrap_or(""));
    let when = |v: &Value| time(v.as_u64().unwrap_or(0));
    let mut out = String::new();
    let given = r["given"].as_array().filter(|g| !g.is_empty());
    if let Some(given) = given {
        let mut rows = vec![["设备", "给的时间", "到期", "端口（分享号）", "最后来取"].map(String::from).to_vec()];
        for g in given {
            let port = |p: &Value| p["local"].as_u64().map_or_else(|| p["port"].to_string(), |n| format!("{}（{n}）", p["port"]));
            rows.push(vec![
                text(&g["name"]) + if g["self"] == true { "（本机）" } else { "" },
                when(&g["given"]),
                if g["expired"] == true { "已到期，记得在金库里撤".into() } else { when(&g["until"]) },
                g["ports"].as_array().into_iter().flatten().map(port).collect::<Vec<_>>().join("，"),
                if g["fetched"].is_u64() { when(&g["fetched"]) } else { "还没来取".into() },
            ]);
        }
        out.push_str(&columns(&rows));
    }
    let ports = given.into_iter().flatten().flat_map(|g| g["ports"].as_array().into_iter().flatten());
    let open: std::collections::BTreeSet<u64> = ports.filter(|p| p["open"] == true).filter_map(|p| p["port"].as_u64()).collect();
    for port in open {
        out.push_str(&format!("端口 {port} 现在分享给所有设备，收回和到期都关不掉；不想这样就运行 rapp unshare {port}\n"));
    }
    let broken = r["broken"].as_array().filter(|b| !b.is_empty());
    for dir in broken.into_iter().flatten().map(text) {
        out.push_str(&format!("通行包 {dir} 的记录坏了，看不出给了谁。删掉它：rapp auth take {dir}\n"));
    }
    let have = &r["have"];
    if have.is_object() {
        let until = if have["until"].as_u64().unwrap_or(0) > now { format!("到 {} 为止", when(&have["until"])) } else { "已到期".into() };
        out.push_str(&format!("通行包来自 {}（{}），取于 {}，{until}\n", text(&have["name"]), text(&have["id"]), when(&have["fetched"])));
    } else if given.is_none() && broken.is_none() {
        out.push_str("这台没有给出通行包，也没有收到通行包\n");
    }
    out
}

fn log_text(r: &Value, time: &dyn Fn(u64) -> String) -> String {
    let Some(log) = r["log"].as_array().filter(|l| !l.is_empty()) else { return "还没有记录\n".into() };
    let rows: Vec<Vec<String>> = log
        .iter()
        .map(|l| {
            let what = match l["what"].as_str().unwrap_or("") {
                "give" => "给",
                "take" => "收回",
                "fetch" => "来取",
                "refuse" => "拒绝",
                "expire" => "到期",
                other => other,
            };
            let mut row = vec![time(l["ts"].as_u64().unwrap_or(0)), plain(what), plain(l["device"].as_str().unwrap_or(""))];
            row.extend(l["fp"].as_str().map(plain));
            if let Some(n) = l["n"].as_u64() {
                row.resize(4, String::new());
                row.push(format!("共 {n} 次"));
            }
            row
        })
        .collect();
    columns(&rows)
}

/// The error code and the line for what the service answered.
fn said(error: &str) -> (&'static str, String) {
    const LOGIN: &str = "在金库那台运行 rapp connect，把连接串粘贴到另一台的「添加设备」里，连上一次";
    let failed = |line: String| ("failed", line);
    let (what, arg) = error.split_once(": ").map_or((error, String::new()), |(w, a)| (w, plain(a)));
    match what {
        "no pass" => ("no_pass", "这台没有通行包：没给过、收回了，或者到期了。让金库那台运行 rapp auth give".into()),
        "no vault" => ("no_vault", "不知道金库在哪台。写明是哪台：rapp auth run --from <设备> -- <命令>".into()),
        "offline" => ("offline", "金库那台连不上，可能睡了".into()),
        "old version" => ("unsupported", "金库那台的 rapp 太旧，先升级它".into()),
        "password required" => ("needs_login", format!("要先用密码登录金库那台：{LOGIN}")),
        "unconfirmed" => (
            "no_vault",
            format!("中心服务说金库在 {arg}，可这台的设备列表里没有它。确定是它，就这样运行一次：rapp auth run --from {arg} -- <命令>"),
        ),
        "other device" | "host key mismatch" => ("no_vault", "回答的不是上次那台金库（那台重装过也会这样）。确定没错，就这样运行一次：rapp auth run --from <设备> -- <命令>".into()),
        "no key" => failed("本机还没有填中继的 key，连不到别的设备".into()),
        "unknown name" => ("no_device", "不认识设备。rapp hosts 列出认识的；也可以写 9 位 ID".into()),
        "unknown device" => ("no_device", format!("不认识设备：{arg}。要写用密码登录过本机的设备的名字，或指纹的前 8 位\n还没登录过：{LOGIN}，再运行 give")),
        "ambiguous device" => failed(format!("有不止一台设备叫 {arg}，请写指纹的前 8 位")),
        "not given" => failed(format!("没有给过 {arg}。rapp auth ls 列出给过的")),
        "not listening" => failed(format!("本机的 {arg} 端口没有服务，金库开着吗？什么都没有给出去")),
        "exposed" => failed(format!("金库的 {arg} 端口别的电脑也连得到。让它只听 127.0.0.1，再运行 give")),
        "open share" => failed(format!("{arg} 端口现在分享给所有设备。先运行 rapp unshare {arg}，再运行 give")),
        "not shared" => failed(format!("金库那台不再分享 {arg} 端口。让它再运行一次 rapp auth give")),
        "bad env" => match arg.split_once(": ") {
            Some(("0", why)) => failed(format!("env 里{why}")),
            Some((line, why)) => failed(format!("env 第 {line} 行：{why}")),
            None => failed("env 写得不对".into()),
        },
        "no ca" => failed("env 里用了 {dir}，目录里却没有 ca.pem".into()),
        "bad ca" => failed("ca.pem 不对：要金库的证书，而且只要公开的那一半".into()),
        "too big" => failed("通行包太大，三个文件加起来最多 32 KiB".into()),
        "limit" => failed("最多分享 64 个端口".into()),
        "no roots" => failed("找不到这台系统的根证书。Linux 上装 ca-certificates".into()),
        "no local port" => failed("本机没有空的端口接到金库".into()),
        "unknown cmd" => failed("先升级本机的 rApp 服务".into()),
        _ => failed(format!("没有成功：{}", plain(error))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn give_and_take() {
        let give = |secs| Ok((What::Give { to: "yi".into(), dir: "d".into(), secs, moving: false }, false));
        assert_eq!(p("give yi d --move"), Ok((What::Give { to: "yi".into(), dir: "d".into(), secs: WEEK, moving: true }, false)));
        assert_eq!(p("give yi d"), give(7 * 86_400));
        assert_eq!(p("give yi d --for 8h"), give(8 * 3600));
        assert_eq!(p("give --for 90d yi d"), give(90 * 86_400));
        assert_eq!(p("give yi d --for 1m"), give(60));
        for bad in ["0m", "91d", "8", "h", "8s", "-1h", "+1h", "1.5h", "99999999999999999999d", "400000000000000000d", "1时"] {
            assert_eq!(p(&format!("give yi d --for {bad}")), Err(FOR_ERROR.into()), "{bad}");
        }
        assert_eq!(p("give yi d --for"), Err(FOR_ERROR.into()));
        assert_eq!(p("give yi"), Err("要写设备和目录".into()));
        assert_eq!(p("give yi d e"), Err("多写了：e".into()));
        assert_eq!(p("give yi d --all"), Err("不认识的选项：--all".into()));
        assert_eq!(p("take yi --json"), Ok((What::Take { to: "yi".into() }, true)));
        assert_eq!(p("take"), Err("要写设备".into()));
        assert_eq!(p("ls --log --json"), Ok((What::Ls { log: true }, true)));
        assert_eq!(p("ls yi"), Err("多写了：yi".into()));
        assert_eq!(p(""), Err("要写 give、take、ls 或 run".into()));
        assert_eq!(p("x"), Err("不认识的命令：auth x".into()));
    }

    /// What follows `--` is the command's own.
    #[test]
    fn run_takes_a_command() {
        let run = |from: Option<&str>, cmd: &[&str]| Ok((What::Run { from: from.map(String::from), cmd: cmd.iter().map(|s| s.to_string()).collect() }, false));
        assert_eq!(p("run -- curl --json --from x -- y"), run(None, &["curl", "--json", "--from", "x", "--", "y"]));
        assert_eq!(p("run --from jia -- ls"), run(Some("jia"), &["ls"]));
        assert_eq!(p("run ls"), Err("命令前面要写 --".into()));
        assert_eq!(p("run"), Err("命令前面要写 --".into()));
        assert_eq!(p("run --"), Err("-- 后面要写命令".into()));
        assert_eq!(p("run --from -- ls"), Err("--from 后面要写设备".into()));
        assert_eq!(p("run --json -- ls"), Err("不认识的选项：--json".into()));
    }

    #[test]
    fn the_vault_the_center_names() {
        assert_eq!(vault_in(&json!({"v":1,"vault":"123456789"})).as_deref(), Some("123456789"));
        for none in [json!(null), json!({"v":1}), json!({"v":1,"vault":""}), json!({"vault":"nobody"}), json!([])] {
            assert_eq!(vault_in(&none), None, "{none}");
        }
    }

    #[tokio::test]
    async fn the_document_is_written_and_cleared_by_its_vault_alone() {
        use crate::center::testsrv::*;
        let doc = |vault: &str| ok_json(&json!({"at":5,"data":{"v":1,"vault":vault}}).to_string());
        let (url, seen) = serve(vec![doc("222222222"), ok_json(r#"{"at":0,"data":null}"#), ok_json(r#"{"at":0,"data":null}"#), no_content(), doc("111111111"), doc("111111111"), no_content(), doc("222222222"), doc("222222222"), doc("222222222"), no_content()]).await;
        // Another device's: neither call writes.
        clear(&url, "111111111").await.unwrap();
        record(&url, "111111111", false).await.unwrap();
        clear(&url, "111111111").await.unwrap();
        record(&url, "111111111", false).await.unwrap();
        record(&url, "111111111", true).await.unwrap();
        let seen = seen.lock().unwrap();
        let puts: Vec<Value> = seen.iter().filter(|r| r.starts_with("PUT /prefs/v1/auth ")).map(|r| body_of(r)["data"].clone()).collect();
        let mine = json!({"v":1,"vault":"111111111"});
        assert_eq!(puts, [mine.clone(), json!({"v":1}), mine], "over another device's only when moving");
    }

    fn at(secs: u64) -> String {
        format!("T{secs}")
    }

    #[test]
    fn the_list_on_the_vault() {
        let r = json!({"given":[
            {"id":"2","name":"yi\u{1b}","self":false,"given":10,"until":100,"expired":false,"ports":[{"port":10255,"local":28003}],"fetched":20},
            {"id":"3","name":"bing","self":false,"given":11,"until":100,"expired":false,"ports":[{"port":10255}]},
            {"id":"4","name":"ding","self":false,"given":12,"until":30,"expired":true,"ports":[{"port":10255}],"fetched":20},
            {"id":"1","name":"jia","self":true,"given":13,"until":100,"expired":false,"ports":[{"port":10255}]}],"have":null});
        assert_eq!(list_text(&r, 50, &at), "\
设备         给的时间  到期                    端口（分享号）  最后来取
yi           T10       T100                    10255（28003）  T20
bing         T11       T100                    10255           还没来取
ding         T12       已到期，记得在金库里撤  10255           T20
jia（本机）  T13       T100                    10255           还没来取
");
    }

    #[test]
    fn the_list_says_what_needs_a_hand() {
        let row = |name: &str| json!({"id":"2","name":name,"self":false,"given":10,"until":100,"expired":false,"ports":[{"port":10255,"open":true}]});
        let text = list_text(&json!({"given":[row("yi"),row("bing")],"broken":["222222222"],"have":null}), 50, &at);
        let lines: Vec<&str> = text.lines().skip(3).collect();
        assert_eq!(lines, [
            "端口 10255 现在分享给所有设备，收回和到期都关不掉；不想这样就运行 rapp unshare 10255",
            "通行包 222222222 的记录坏了，看不出给了谁。删掉它：rapp auth take 222222222",
        ]);
        assert_eq!(list_text(&json!({"given":[],"broken":["2"],"have":null}), 50, &at), "通行包 2 的记录坏了，看不出给了谁。删掉它：rapp auth take 2\n");
    }

    #[test]
    fn the_list_elsewhere() {
        let have = |until: u64| json!({"given":[],"have":{"id":"123456789","name":"jia","fetched":10,"until":until}});
        assert_eq!(list_text(&have(100), 50, &at), "通行包来自 jia（123456789），取于 T10，到 T100 为止\n");
        assert_eq!(list_text(&have(50), 50, &at), "通行包来自 jia（123456789），取于 T10，已到期\n");
        assert_eq!(list_text(&json!({"given":[],"have":null}), 50, &at), "这台没有给出通行包，也没有收到通行包\n");
    }

    #[test]
    fn the_log() {
        let r = json!({"log":[{"ts":1,"what":"give","device":"yi","fp":"abababab"},{"ts":2,"what":"refuse","device":"bing","fp":"cdcdcdcd"},{"ts":3,"what":"fetch","device":"jia"}]});
        assert_eq!(log_text(&r, &at), "T1  给    yi    abababab\nT2  拒绝  bing  cdcdcdcd\nT3  来取  jia\n");
        let r = json!({"log":[{"ts":1,"what":"refuse","device":"bing","fp":"cdcdcdcd","n":12},{"ts":3,"what":"fetch","device":"jia","n":2}]});
        assert_eq!(log_text(&r, &at), "T1  拒绝  bing  cdcdcdcd  共 12 次\nT3  来取  jia             共 2 次\n");
        assert_eq!(log_text(&json!({"log":[]}), &at), "还没有记录\n");
    }

    #[test]
    fn every_error_says_what_to_do() {
        for (error, code, has) in [
            ("no pass", "no_pass", "这台没有通行包"),
            ("no vault", "no_vault", "--from"),
            ("offline", "offline", "金库那台连不上，可能睡了"),
            ("old version", "unsupported", "金库那台的 rapp 太旧"),
            ("password required", "needs_login", "要先用密码登录金库那台"),
            ("unconfirmed: 123456789", "no_vault", "--from 123456789"),
            ("other device", "no_vault", "--from"),
            ("no key", "failed", "key"),
            ("unknown name", "no_device", "不认识设备"),
            ("unknown device: yi", "no_device", "rapp connect"),
            ("ambiguous device: yi", "failed", "指纹的前 8 位"),
            ("not given: yi", "failed", "没有给过 yi"),
            ("not listening: 10255", "failed", "10255"),
            ("exposed: 10255", "failed", "127.0.0.1"),
            ("open share: 10255", "failed", "rapp unshare 10255"),
            ("not shared: 10255", "failed", "rapp auth give"),
            ("bad env: 3: 没有等号", "failed", "env 第 3 行：没有等号"),
            ("bad env: 0: 没有 {vault:端口}", "failed", "env 里没有 {vault:端口}"),
            ("no ca", "failed", "ca.pem"),
            ("bad ca", "failed", "ca.pem"),
            ("too big", "failed", "32 KiB"),
            ("limit", "failed", "64"),
            ("no roots", "failed", "根证书"),
            ("unknown cmd", "failed", "先升级本机的 rApp 服务"),
            ("so\u{1b}mething", "failed", "没有成功：something"),
        ] {
            let (c, line) = said(error);
            assert!(c == code && line.contains(has), "{error}: {c} {line}");
        }
    }
}
