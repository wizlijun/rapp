//! Windows platform backend (compiled only on Windows).

#[cfg(not(windows))]
pub fn run_main() -> i32 {
    eprintln!("rapp-host: 只支持 Windows");
    2
}

#[cfg(windows)]
pub fn run_main() -> i32 {
    eprintln!("rapp-host: 这一版还不能当被控端");
    1
}
