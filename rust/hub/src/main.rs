//! `rapp-hub` — no arguments. JSON-line commands on stdin, events on stdout (spec §4).
//! Env: `RAPP_HOME` (data root: `$RAPP_HOME`, the `data-root` pointer or `~/rapp`),
//! `RAPP_BIN_DIR` (where rapp-client lives),
//! `RAPP_LOG_DIR` (where `hub.log` goes; see `rapp_net::log::log_dir`).

use rapp_net::log::{Log, Lvl};

#[tokio::main]
async fn main() {
    if std::env::args().len() > 1 {
        eprintln!("usage: rapp-hub   (JSON lines on stdin/stdout; data root: $RAPP_HOME, data-root pointer or ~/rapp)");
        std::process::exit(2);
    }
    // An interrupted wipe is finished before anything else, the data migration included: it would bring the old data back.
    let marker_dir = rapp_net::config::platform_config_dir();
    if let Some(left) = rapp_applock::wipe::resume_if_marked(&marker_dir).filter(|l| !l.is_empty()) {
        eprintln!("rapp-hub: 上一次清除没做完：{}", left.join("；"));
        std::process::exit(1);
    }
    let root = rapp_net::config::home();
    if let Err(e) = rapp_net::datadir::prepare(&root, &rapp_net::config::legacy_dir()) {
        eprintln!("rapp-hub: 数据目录 {}: {e:#}", root.display());
        std::process::exit(1);
    }
    let log = Log::file(&rapp_net::log::log_dir(), "hub.log");
    let opts = rapp_hub::Opts {
        home: rapp_net::config::local(&root),
        bin_dir: rapp_net::bins::bin_dir_from_env(),
        log: log.clone(),
        presence_every: Some(std::time::Duration::from_secs(30)),
        upgrade: rapp_hub::UpgradeTimes::default(),
        name: None,
        owns_access: false,
        embed_only: false,
        dual_stack: false,
        log_dir: Some(rapp_net::log::log_dir()),
        // The service on this machine listens on them, for the whole system.
        map_ports: None,
        quiet_paused: false,
        await_folded: true,
        marker_dir,
    };
    if let Err(e) = rapp_hub::run(opts, tokio::io::stdin(), tokio::io::stdout()).await {
        log.msg(Lvl::Error, format_args!("{e:#}"));
        log.flush();
        eprintln!("rapp-hub: {e:#}");
        std::process::exit(1);
    }
}
