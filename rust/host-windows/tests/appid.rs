use rapp_host_windows::appid::{app_id, fallback_name, is_frame_host, is_never_close, same_app, NEVER_CLOSE};

#[test]
fn app_id_extracts_lowercased_filename() {
    assert_eq!(
        app_id(r"C:\Program Files\Google\Chrome\Application\CHROME.EXE"),
        "chrome.exe"
    );
    assert_eq!(app_id("C:/Windows/System32/Notepad.exe"), "notepad.exe");
    assert_eq!(app_id("Code.EXE"), "code.exe");
}

#[test]
fn same_app_is_ascii_case_insensitive() {
    assert!(same_app("Chrome.exe", "chrome.EXE"));
    assert!(!same_app("chrome.exe", "msedge.exe"));
}

#[test]
fn fallback_name_strips_exe() {
    assert_eq!(fallback_name("chrome.exe"), "chrome");
    assert_eq!(fallback_name("Notepad.EXE"), "Notepad");
    assert_eq!(fallback_name("custom"), "custom");
}

#[test]
fn frame_host_and_never_close() {
    assert!(is_frame_host("ApplicationFrameHost.exe"));
    assert!(is_frame_host("applicationframehost.exe"));
    assert!(!is_frame_host("calc.exe"));

    for &proc_name in NEVER_CLOSE {
        assert!(is_never_close(proc_name));
        assert!(is_never_close(&proc_name.to_uppercase()));
    }
    assert!(is_never_close("explorer.exe"));
    assert!(is_never_close("consent.exe"));
    assert!(!is_never_close("notepad.exe"));
}
