//! The `rapp-term` command. Unix: `unix_main`. Windows: `win_main`.

#[cfg(unix)]
mod unix_main;
#[cfg(windows)]
mod win_main;

fn main() {
    #[cfg(unix)]
    unix_main::main();
    #[cfg(windows)]
    win_main::main();
}
