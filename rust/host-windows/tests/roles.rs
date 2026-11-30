use rapp_host_windows::roles::{
    role, UIA_DOCUMENT, UIA_EDIT, UIA_GROUP, UIA_LIST, UIA_PANE, UIA_TAB, UIA_TABLE, UIA_TOOLBAR,
    UIA_TREE, UIA_WINDOW,
};

#[test]
fn core_uia_control_types_map_to_ax_roles() {
    assert_eq!(role(UIA_EDIT), "AXTextField");
    assert_eq!(role(UIA_DOCUMENT), "AXWebArea");
    assert_eq!(role(UIA_PANE), "AXScrollArea");
    assert_eq!(role(UIA_WINDOW), "AXWindow");
    assert_eq!(role(UIA_LIST), "AXList");
    assert_eq!(role(UIA_TREE), "AXOutline");
    assert_eq!(role(UIA_TABLE), "AXTable");
    assert_eq!(role(UIA_GROUP), "AXGroup");
    assert_eq!(role(UIA_TAB), "AXTabGroup");
    assert_eq!(role(UIA_TOOLBAR), "AXToolbar");
    assert_eq!(role(99999), "AXUnknown");
}
