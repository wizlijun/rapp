// Export only this crate's JNI entry points: rapp-speech-xasr's own C interface (xasr_*) and ONNX Runtime lives in an
// archive of the build and --exclude-libs keeps it out of the dynamic symbol table.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--exclude-libs,ALL");
        // The other half of the static C++ runtime (scripts/build-android.sh sets CXXSTDLIB=c++_static).
        println!("cargo:rustc-cdylib-link-arg=-lc++abi");
        // Kotlin loads "rapp_speech_xasr"; the build script copies the file to jniLibs/librapp_speech_xasr.so.
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,librapp_speech_xasr.so");
    }
}
