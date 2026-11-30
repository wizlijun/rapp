use rapp_host_windows::launchplan::{sources, valid_app_id, Source};

#[test]
fn sources_order() {
    assert_eq!(sources(), [Source::AppPaths, Source::StartMenu, Source::Path]);
}

#[test]
fn valid_app_id_checks() {
    assert!(valid_app_id("chrome.exe"));
    assert!(valid_app_id("Code.EXE"));
    assert!(valid_app_id("my-app_1.2.exe"));

    assert!(!valid_app_id(""));
    assert!(!valid_app_id(".exe"));
    assert!(!valid_app_id(r"..\x.exe"));
    assert!(!valid_app_id("a/b.exe"));
    assert!(!valid_app_id(r"a\b.exe"));
    assert!(!valid_app_id("cmd"));
    assert!(!valid_app_id("C:cmd.exe"));
    let long = format!("{}.exe", "a".repeat(296));
    assert!(!valid_app_id(&long));
}
