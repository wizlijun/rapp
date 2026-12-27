//! The `rapp-term` command on Windows: version, run, serve.
//!
//! Exit codes: 0 ok, 1 a runtime error, 2 an argument error or `run` without a terminal. `run` otherwise exits as
//! its program did, 0 when ended via local `end`, or 129 when its window was closed (see `pty::holder`). Errors go
//! to stderr as one line and never carry the command, the screen or the input.

use rapp_term::config;
use rapp_term::id::session_name;
use rapp_term::proto::PROTO;
use rapp_term::pty::conpty;
use rapp_term::pty::holder::{self, NoTerminal, RunOpts};
use rapp_term::pty::{local, saved};
use rapp_term::serve::{self, ServeOpts};
use serde::Serialize;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

const USAGE: &str = "\
usage: rapp-term version [--json]
       rapp-term run [--name N] [--cwd DIR] [--dir DIR] [--ticket T] [--restore KEY [--enter | --bare]] [-- COMMAND...]
       rapp-term serve --token-env <variable> --config <path> [--bind <address>] [--port <port>] [--json]";

/// Why the command stopped.
enum Fail {
    /// Exit 2.
    Usage(String),
    /// Exit 1.
    Runtime(String),
    /// Exit 1 with exact message (no prefix rewrite).
    ExactRuntime(String),
    /// Exit 2: `run` started without a terminal.
    Terminal(String),
}

fn usage(m: impl Into<String>) -> Fail {
    Fail::Usage(m.into())
}

fn runtime(m: impl Into<String>) -> Fail {
    Fail::Runtime(m.into())
}

type Res<T> = Result<T, Fail>;

/// The parsed options of one subcommand.
#[derive(Default)]
struct Args {
    json: bool,
    name: Option<String>,
    token_env: Option<String>,
    config: Option<String>,
    bind: Option<String>,
    port: Option<String>,
    cwd: Option<String>,
    dir: Option<String>,
    ticket: Option<String>,
    /// The key of the terminal to restore.
    restore: Option<String>,
    /// Run the pre-typed command of a restored terminal at once (`--enter`).
    enter: bool,
    /// A restored terminal pre-types nothing (`--bare`): `serve` types what it ran, through the gates (boot-resume spec §9).
    bare: bool,
    /// Who opened this terminal (`By` JSON, passed when spawning across `rapp-svc`).
    by: Option<String>,
    /// Hidden: the program `serve` runs to open a window instead of WT/conhost, for tests.
    launch_with: Option<String>,
    /// For tests of other things: the gates (exec-permission spec §4.4–§4.6) off.
    no_gates: bool,
    /// For tests of the gates: the data root, for `local/trust.json` and `local/audit/`.
    data_root: Option<String>,
    /// Arguments that are not options.
    pos: Vec<String>,
    /// Everything after `--`.
    command: Option<Vec<String>>,
}

fn parse_args(allowed: &[&str], argv: &[String]) -> Res<Args> {
    let mut a = Args::default();
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        if arg == "--" {
            if !allowed.contains(&"--") {
                return Err(usage("unexpected --"));
            }
            a.command = Some(it.cloned().collect());
            break;
        }
        let Some(opt) = arg.strip_prefix("--") else {
            if arg.starts_with('-') && arg.len() > 1 {
                return Err(usage("unknown option"));
            }
            a.pos.push(arg.clone());
            continue;
        };
        if !allowed.contains(&opt) {
            return Err(usage("unknown option"));
        }
        if opt == "json" {
            a.json = true;
            continue;
        }
        if opt == "no-gates" {
            a.no_gates = true;
            continue;
        }
        if opt == "enter" {
            a.enter = true;
            continue;
        }
        if opt == "bare" {
            a.bare = true;
            continue;
        }
        let slot = match opt {
            "name" => &mut a.name,
            "token-env" => &mut a.token_env,
            "config" => &mut a.config,
            "bind" => &mut a.bind,
            "port" => &mut a.port,
            "cwd" => &mut a.cwd,
            "dir" => &mut a.dir,
            "ticket" => &mut a.ticket,
            "restore" => &mut a.restore,
            "by" => &mut a.by,
            "launch-with" => &mut a.launch_with,
            "data-root" => &mut a.data_root,
            _ => return Err(usage("unknown option")),
        };
        let Some(v) = it.next() else {
            return Err(usage(format!("--{opt} needs a value")));
        };
        *slot = Some(v.clone());
    }
    Ok(a)
}

fn version(a: &Args) {
    #[derive(Serialize)]
    struct V {
        version: &'static str,
        proto: u32,
    }
    if a.json {
        let v = V { version: env!("CARGO_PKG_VERSION"), proto: PROTO };
        println!("{}", serde_json::to_string(&v).expect("always serializes"));
    } else {
        println!("rapp-term {} (protocol {PROTO})", env!("CARGO_PKG_VERSION"));
    }
}

const RUN_ALLOWED: &[&str] = &["name", "cwd", "dir", "ticket", "restore", "enter", "bare", "by", "--"];

fn run_opts(a: &Args) -> Res<RunOpts> {
    if !a.pos.is_empty() {
        return Err(usage("unexpected argument: the command goes after --"));
    }
    if a.name.as_deref().is_some_and(|n| session_name(n).is_none()) {
        return Err(usage("invalid session name"));
    }
    if a.cwd.as_deref().is_some_and(|d| !Path::new(d).is_dir()) {
        return Err(usage("--cwd is not a directory"));
    }
    if a.restore.as_deref().is_some_and(|k| !saved::key_ok(k)) {
        return Err(usage("invalid --restore key"));
    }
    if a.enter && a.restore.is_none() {
        return Err(usage("--enter goes with --restore"));
    }
    if a.bare && (a.restore.is_none() || a.enter) {
        return Err(usage("--bare goes with --restore, without --enter"));
    }
    let by = a.by.as_deref().and_then(|s| serde_json::from_str::<rapp_term::by::By>(s).ok());
    let dir = a.dir.as_ref().map_or_else(local::default_dir, PathBuf::from);
    let read = config::load(&config::beside(&dir));
    let history = read.as_ref().is_ok_and(|c| c.history);
    let cfg = read.unwrap_or_default();
    Ok(RunOpts {
        name: a.name.clone(),
        cwd: a.cwd.as_ref().map(PathBuf::from),
        dir,
        ticket: a.ticket.clone(),
        command: a.command.clone().unwrap_or_default(),
        program_status: cfg.program_status,
        program_resume: cfg.program_resume,
        shell_hook: cfg.shell_hook,
        history,
        restore: a.restore.clone(),
        enter: a.enter,
        bare: a.bare,
        by,
    })
}

async fn run(a: &Args) -> Res<i32> {
    let opts = run_opts(a)?;
    holder::run(opts).await.map_err(|e| {
        if let Some(n) = e.downcast_ref::<NoTerminal>() {
            return Fail::Terminal(n.to_string());
        }
        let msg = format!("{e:#}");
        if msg == conpty::MISSING_DLL {
            return Fail::ExactRuntime(msg);
        }
        runtime(format!("run stopped: {msg}"))
    })
}

fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

fn event(json: bool, v: &serde_json::Value) {
    if json {
        return say(&v.to_string());
    }
    match v["event"].as_str() {
        Some("listening") => say(&format!("listening on port {}", v["port"])),
        Some("ended") => say(&format!("a view of {} ended after {} inputs", v["term"], v["inputs"])),
        _ => say(&v.to_string()),
    }
}

async fn serve(a: &Args) -> Res<()> {
    if !a.pos.is_empty() {
        return Err(usage("serve takes no arguments"));
    }
    let var = a.token_env.as_deref().ok_or_else(|| usage("serve needs --token-env"))?;
    let token = std::env::var(var).ok().filter(|t| !t.is_empty());
    let token = token.ok_or_else(|| usage("the --token-env variable is not set"))?;
    let config = a.config.as_deref().ok_or_else(|| usage("serve needs --config"))?;
    let ip: IpAddr = a.bind.as_deref().unwrap_or("127.0.0.1").parse().map_err(|_| usage("invalid --bind address"))?;
    let port: u16 = match &a.port {
        None => 0,
        Some(p) => p.parse().map_err(|_| usage("invalid --port"))?,
    };
    let listener = tokio::net::TcpListener::bind((ip, port)).await.map_err(|_| runtime("could not listen"))?;
    let port = listener.local_addr().map_err(|_| runtime("could not listen"))?.port();
    let opts =
        ServeOpts { launch_with: a.launch_with.as_ref().map(PathBuf::from), ..ServeOpts::new(PathBuf::from(config)) };
    let opts = ServeOpts {
        gates: !a.no_gates,
        data_root: a.data_root.as_ref().map(PathBuf::from).or_else(|| opts.data_root.clone()),
        ..opts
    };
    event(a.json, &serde_json::json!({ "event": "listening", "port": port }));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let json = a.json;
    let printer = tokio::spawn(async move {
        while let Some(v) = rx.recv().await {
            event(json, &v);
        }
    });
    let stop = async {
        use tokio::io::AsyncReadExt;
        let mut stdin = tokio::io::stdin();
        let mut buf = [0u8; 1024];
        while matches!(stdin.read(&mut buf).await, Ok(n) if n > 0) {}
    };
    serve::serve(listener, token, opts, tx, stop).await;
    let _ = printer.await;
    Ok(())
}

fn dispatch(argv: &[String]) -> Res<i32> {
    let Some((sub, rest)) = argv.split_first() else {
        return Err(usage("missing subcommand"));
    };
    let allowed: &[&str] = match sub.as_str() {
        "version" => &["json"],
        "run" => RUN_ALLOWED,
        "serve" => &["json", "token-env", "config", "bind", "port", "launch-with", "no-gates", "data-root"],
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            return Ok(0);
        }
        _ => return Err(usage("unknown subcommand")),
    };
    let a = parse_args(allowed, rest)?;
    if sub == "version" {
        if !a.pos.is_empty() {
            return Err(usage("version takes no arguments"));
        }
        version(&a);
        return Ok(0);
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| runtime("could not start the async runtime"))?;
    let res = rt.block_on(async {
        match sub.as_str() {
            "serve" => serve(&a).await.map(|()| 0),
            _ => run(&a).await,
        }
    });
    rt.shutdown_background();
    if sub == "serve" && a.json {
        let (code, reason) = match &res {
            Ok(_) => (0, "stdin closed"),
            Err(Fail::Usage(m) | Fail::Terminal(m)) => (2, m.as_str()),
            Err(Fail::Runtime(m) | Fail::ExactRuntime(m)) => (1, m.as_str()),
        };
        say(&serde_json::json!({ "event": "exit", "code": code, "reason": reason }).to_string());
    }
    res
}

pub fn main() {
    let argv: Option<Vec<String>> = std::env::args_os().skip(1).map(|s| s.into_string().ok()).collect();
    let res = match argv {
        Some(argv) => dispatch(&argv),
        None => Err(usage("arguments must be UTF-8")),
    };
    let code = match res {
        Ok(code) => code,
        Err(Fail::Usage(m)) => {
            eprintln!("rapp-term: {} (see rapp-term help)", m.replace('\n', " "));
            2
        }
        Err(Fail::Runtime(m)) => {
            eprintln!("rapp-term: {}", m.replace('\n', " "));
            1
        }
        Err(Fail::ExactRuntime(m)) => {
            eprintln!("{}", m.replace('\n', " "));
            1
        }
        Err(Fail::Terminal(m)) => {
            eprintln!("{m}");
            2
        }
    };
    let _ = std::io::stdout().flush();
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// Boot-resume spec §9: a terminal opened again on Windows pre-types nothing, only as one restored.
    #[test]
    fn bare_goes_only_with_restore_and_not_with_enter() {
        let a = parse_args(RUN_ALLOWED, &args(&["--restore", "0123456789abcdef", "--bare", "--", "cmd.exe"])).ok().unwrap();
        let o = run_opts(&a).ok().unwrap();
        assert!(o.bare && !o.enter);
        assert!(!run_opts(&parse_args(RUN_ALLOWED, &args(&[])).ok().unwrap()).ok().unwrap().bare);
        for bad in [&["--bare", "--", "cmd.exe"][..], &["--restore", "0123456789abcdef", "--bare", "--enter"][..]] {
            assert!(run_opts(&parse_args(RUN_ALLOWED, &args(bad)).ok().unwrap()).is_err(), "{bad:?}");
        }
    }
}
