fn main() {
    let code = match std::env::args().nth(1).as_deref() {
        Some("daemon") | Some("agent") => 0, // implemented in later tasks
        _ => {
            eprintln!("usage: rapp-daemon <daemon|agent>");
            2
        }
    };
    std::process::exit(code);
}
