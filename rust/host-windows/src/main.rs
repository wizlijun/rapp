//! `rapp-host` on Windows (spec §5.3).

fn main() {
    std::process::exit(rapp_host_windows::win::run_main());
}
