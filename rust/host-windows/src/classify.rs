//! First-step window eligibility and classification (spec §6.5).

use rapp_host_core::protocol::WindowKind;

/// Standard Win32 window style constants (copied as plain u32 so this module is OS-independent).
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_DLGFRAME: u32 = 0x0040_0000;
pub const WS_THICKFRAME: u32 = 0x0004_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

/// Raw facts collected about a top-level Win32 window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowFacts {
    pub class: String,
    pub style: u32,
    pub ex_style: u32,
    pub has_owner: bool,
    pub visible: bool,
    pub cloaked: bool,
    pub minimized: bool,
    pub width: i32,
    pub height: i32,
    pub title_empty: bool,
}

/// Eligible windows are visible, not cloaked, not minimised, and larger than 4×4 pixels/points.
pub fn eligible(f: &WindowFacts) -> bool {
    f.visible && !f.cloaked && !f.minimized && f.width > 4 && f.height > 4
}

/// A minimized top-level window an open may restore: shown on the taskbar (visible, not cloaked,
/// no owner, not a tool window). Its rectangle is the parked one, so its size is not checked.
pub fn restorable(f: &WindowFacts) -> bool {
    f.visible && !f.cloaked && f.minimized && !f.has_owner && (f.ex_style & WS_EX_TOOLWINDOW) == 0
}

/// Step 1 classification (§6.5): maps Win32 facts to `WindowKind`. `Sheet` is never returned.
pub fn kind(f: &WindowFacts) -> WindowKind {
    if f.class == "#32768" {
        return WindowKind::Menu;
    }
    if f.class.eq_ignore_ascii_case("tooltips_class32") {
        return WindowKind::Tooltip;
    }
    if (f.ex_style & WS_EX_TOOLWINDOW) != 0 {
        return WindowKind::Floating;
    }
    if f.has_owner && ((f.style & WS_DLGFRAME) != 0 || f.class == "#32770") {
        return WindowKind::Dialog;
    }
    if f.has_owner && (f.style & WS_CAPTION) != WS_CAPTION {
        return WindowKind::Popover;
    }
    WindowKind::Normal
}

/// Windows belonging to the shell desktop/taskbar/overlay chrome that are never app windows.
pub fn is_system_surface(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
            | "Windows.UI.Core.CoreWindow"
            | "TaskListThumbnailWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelOverflowWindow"
            | "Shell_InputSwitchTopLevelWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "ApplicationManager_DesktopShellWindow"
            | "EdgeUiInputTopWndClass"
    )
}

/// For `explorer.exe`, only File Explorer folder windows (`CabinetWClass`) count as app windows.
pub fn explorer_window_counts(class: &str) -> bool {
    class == "CabinetWClass"
}
