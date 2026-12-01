//! Local speech worker. JSON lines on stdin/stdout; audio never leaves memory.
#[cfg(target_os = "linux")]
mod speech;
#[cfg(target_os = "windows")]
mod win;

fn main() {
    #[cfg(target_os = "linux")]
    if let Err(error) = speech::run() {
        eprintln!("rapp-speech: {error:#}");
        speech::emit(serde_json::json!({"event":"error","code":"unavailable"}));
        std::process::exit(1);
    }
    #[cfg(target_os = "windows")]
    if let Err(error) = win::run() {
        eprintln!("rapp-speech: {error:#}");
        win::emit(serde_json::json!({"event":"error","code":"unavailable"}));
        std::process::exit(1);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        eprintln!("rapp-speech requires Linux or Windows");
        std::process::exit(2);
    }
}
