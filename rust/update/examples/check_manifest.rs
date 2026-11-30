//! Verifies a `latest.json` manifest for a given platform key (default: `windows-x64`).
//! Usage: `cargo run -p rapp-update --example check_manifest -- <path> [platform]`

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: check_manifest <latest.json> [platform]");
        std::process::exit(2);
    };
    let platform = args
        .get(1)
        .map(String::as_str)
        .unwrap_or(rapp_update::WINDOWS_PLATFORM);
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("read {path}: {e}");
            std::process::exit(1);
        }
    };
    match rapp_update::parse_manifest_for(&bytes, platform) {
        Ok(Some(m)) => {
            println!("ok {} {} {}", m.version, m.asset.size, m.asset.sha256);
        }
        Ok(None) => {
            eprintln!("manifest has no asset for platform {platform}");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("invalid manifest: {e}");
            std::process::exit(1);
        }
    }
}
