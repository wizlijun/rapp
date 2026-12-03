use rapp_host_core::protocol::WindowKind;
use rapp_host_windows::classify::{
    eligible, explorer_window_counts, is_system_surface, kind, restorable, WindowFacts,
    WS_CAPTION, WS_DLGFRAME, WS_EX_TOOLWINDOW, WS_POPUP,
};

fn base() -> WindowFacts {
    WindowFacts {
        class: "MyAppWindow".to_string(),
        style: WS_CAPTION,
        ex_style: 0,
        has_owner: false,
        visible: true,
        cloaked: false,
        minimized: false,
        width: 800,
        height: 600,
        title_empty: false,
    }
}

#[test]
fn classify_table() {
    assert_eq!(kind(&base()), WindowKind::Normal);

    let mut menu = base();
    menu.class = "#32768".to_string();
    assert_eq!(kind(&menu), WindowKind::Menu);

    let mut tip = base();
    tip.class = "tooltips_class32".to_string();
    assert_eq!(kind(&tip), WindowKind::Tooltip);

    let mut tool = base();
    tool.ex_style = WS_EX_TOOLWINDOW;
    assert_eq!(kind(&tool), WindowKind::Floating);

    let mut dlg_by_style = base();
    dlg_by_style.has_owner = true;
    dlg_by_style.style = WS_DLGFRAME;
    assert_eq!(kind(&dlg_by_style), WindowKind::Dialog);

    let mut dlg_by_class = base();
    dlg_by_class.has_owner = true;
    dlg_by_class.style = WS_POPUP;
    dlg_by_class.class = "#32770".to_string();
    assert_eq!(kind(&dlg_by_class), WindowKind::Dialog);

    let mut popup = base();
    popup.has_owner = true;
    popup.style = WS_POPUP;
    assert_eq!(kind(&popup), WindowKind::Popover);

    // Eligibility checks
    assert!(eligible(&base()));

    let mut cloaked = base();
    cloaked.cloaked = true;
    assert!(!eligible(&cloaked));

    let mut hidden = base();
    hidden.visible = false;
    assert!(!eligible(&hidden));

    let mut mini = base();
    mini.minimized = true;
    assert!(!eligible(&mini));

    let mut small = base();
    small.width = 4;
    small.height = 4;
    assert!(!eligible(&small));

    let mut ok_small = base();
    ok_small.width = 5;
    ok_small.height = 5;
    assert!(eligible(&ok_small));
}

#[test]
fn only_minimized_taskbar_windows_are_restorable() {
    let mut mini = base();
    mini.minimized = true;
    // A minimized window is parked off screen at a small size; size does not matter.
    mini.width = 0;
    mini.height = 0;
    assert!(restorable(&mini));

    assert!(!restorable(&base()), "not minimized");

    let mut owned = mini.clone();
    owned.has_owner = true;
    assert!(!restorable(&owned), "a dialog comes back with its owner");

    let mut tool = mini.clone();
    tool.ex_style = WS_EX_TOOLWINDOW;
    assert!(!restorable(&tool), "not on the taskbar");

    let mut hidden = mini.clone();
    hidden.visible = false;
    assert!(!restorable(&hidden));

    let mut cloaked = mini;
    cloaked.cloaked = true;
    assert!(!restorable(&cloaked));
}

#[test]
fn system_surfaces_and_explorer() {
    assert!(is_system_surface("Shell_TrayWnd"));
    assert!(is_system_surface("Shell_SecondaryTrayWnd"));
    assert!(is_system_surface("Progman"));
    assert!(is_system_surface("WorkerW"));
    assert!(is_system_surface("Windows.UI.Core.CoreWindow"));
    assert!(!is_system_surface("CabinetWClass"));
    assert!(!is_system_surface("Notepad"));

    assert!(explorer_window_counts("CabinetWClass"));
    assert!(!explorer_window_counts("Shell_TrayWnd"));
    assert!(!explorer_window_counts("Progman"));
}
