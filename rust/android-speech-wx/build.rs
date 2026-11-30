// Export only this crate's JNI entry points: rapp-speech-wx's own C interface (wx_*) lives in an
// archive of the build and --exclude-libs keeps it out of the dynamic symbol table.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--exclude-libs,ALL");
    }
}
