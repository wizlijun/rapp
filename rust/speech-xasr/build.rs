//! ONNX Runtime's Objective-C++ asks for the OS version through clang's runtime library, which rustc leaves out when it
//! links a program (the tests, the `xasr` tool). Xcode adds it by itself for the apps.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = Command::new("xcrun")
        .args(["clang", "--print-runtime-dir"])
        .output()
        .expect("xcrun clang");
    let dir = String::from_utf8_lossy(&out.stdout);
    println!("cargo:rustc-link-search=native={}", dir.trim());
    println!("cargo:rustc-link-lib=dylib=clang_rt.osx");
}
