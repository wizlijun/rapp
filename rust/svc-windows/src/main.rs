//! `rapp-svc`: the Windows supervisor (spec §7).
//! Subcommands: `service | user | ctl | install | uninstall | claim-owner`.

#[cfg(windows)]
fn main() {
    rapp_net::win::console_utf8();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("service") => rapp_svc_windows::service::run(),
        Some("user") => rapp_svc_windows::user::run(),
        Some("ctl") => rapp_svc_windows::ctl::run(&args[1..]),
        Some("claim-owner") => rapp_svc_windows::ctl::run(&["claim-owner".to_string()]),
        Some("install") | Some("uninstall") => {
            eprintln!("rapp-svc: not supported in this phase");
            1
        }
        _ => {
            eprintln!("usage: rapp-svc <user|ctl|service|install|uninstall|claim-owner>");
            2
        }
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("rapp-svc: 只支持 Windows");
    std::process::exit(2);
}
