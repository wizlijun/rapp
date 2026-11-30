//! UI Automation `ControlTypeId` -> Accessibility role names used by focus queries (spec §6.8).

// Standard Win32 UI Automation ControlTypeId constants (UIAutomationClient.h).
pub const UIA_BUTTON: i32 = 50000;
pub const UIA_CALENDAR: i32 = 50001;
pub const UIA_CHECKBOX: i32 = 50002;
pub const UIA_COMBOBOX: i32 = 50003;
pub const UIA_EDIT: i32 = 50004;
pub const UIA_HYPERLINK: i32 = 50005;
pub const UIA_IMAGE: i32 = 50006;
pub const UIA_LIST_ITEM: i32 = 50007;
pub const UIA_LIST: i32 = 50008;
pub const UIA_MENU: i32 = 50009;
pub const UIA_MENU_BAR: i32 = 50010;
pub const UIA_MENU_ITEM: i32 = 50011;
pub const UIA_PROGRESS_BAR: i32 = 50012;
pub const UIA_RADIO_BUTTON: i32 = 50013;
pub const UIA_SCROLL_BAR: i32 = 50014;
pub const UIA_SLIDER: i32 = 50015;
pub const UIA_SPINNER: i32 = 50016;
pub const UIA_STATUS_BAR: i32 = 50017;
pub const UIA_TAB: i32 = 50018;
pub const UIA_TAB_ITEM: i32 = 50019;
pub const UIA_TEXT: i32 = 50020;
pub const UIA_TOOLBAR: i32 = 50021;
pub const UIA_TOOLTIP: i32 = 50022;
pub const UIA_TREE: i32 = 50023;
pub const UIA_TREE_ITEM: i32 = 50024;
pub const UIA_CUSTOM: i32 = 50025;
pub const UIA_GROUP: i32 = 50026;
pub const UIA_THUMB: i32 = 50027;
pub const UIA_DATA_GRID: i32 = 50028;
pub const UIA_DATA_ITEM: i32 = 50029;
pub const UIA_DOCUMENT: i32 = 50030;
pub const UIA_SPLIT_BUTTON: i32 = 50031;
pub const UIA_WINDOW: i32 = 50032;
pub const UIA_PANE: i32 = 50033;
pub const UIA_HEADER: i32 = 50034;
pub const UIA_HEADER_ITEM: i32 = 50035;
pub const UIA_TABLE: i32 = 50036;
pub const UIA_TITLE_BAR: i32 = 50037;
pub const UIA_SEPARATOR: i32 = 50038;

/// Maps a Windows UI Automation `ControlTypeId` to the corresponding accessibility role name.
pub fn role(control_type_id: i32) -> &'static str {
    match control_type_id {
        UIA_BUTTON => "AXButton",
        UIA_CHECKBOX => "AXCheckBox",
        UIA_COMBOBOX => "AXComboBox",
        UIA_EDIT => "AXTextField",
        UIA_HYPERLINK => "AXLink",
        UIA_IMAGE => "AXImage",
        UIA_LIST_ITEM | UIA_TREE_ITEM | UIA_DATA_ITEM => "AXRow",
        UIA_LIST => "AXList",
        UIA_MENU => "AXMenu",
        UIA_MENU_BAR => "AXMenuBar",
        UIA_MENU_ITEM => "AXMenuItem",
        UIA_PROGRESS_BAR => "AXProgressIndicator",
        UIA_RADIO_BUTTON | UIA_TAB_ITEM => "AXRadioButton",
        UIA_SCROLL_BAR => "AXScrollBar",
        UIA_SLIDER => "AXSlider",
        UIA_SPINNER => "AXIncrementor",
        UIA_TAB => "AXTabGroup",
        UIA_TEXT => "AXStaticText",
        UIA_TOOLBAR => "AXToolbar",
        UIA_TOOLTIP => "AXHelpTag",
        UIA_TREE => "AXOutline",
        UIA_DOCUMENT => "AXWebArea",
        UIA_SPLIT_BUTTON => "AXMenuButton",
        UIA_WINDOW => "AXWindow",
        UIA_PANE => "AXScrollArea",
        UIA_HEADER_ITEM => "AXColumn",
        UIA_TABLE | UIA_DATA_GRID => "AXTable",
        UIA_SEPARATOR => "AXSplitter",
        UIA_CALENDAR | UIA_STATUS_BAR | UIA_CUSTOM | UIA_GROUP | UIA_THUMB | UIA_HEADER | UIA_TITLE_BAR => "AXGroup",
        _ => "AXUnknown",
    }
}
