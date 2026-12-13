//! The remote context menu's "Paste" (SF-261212-06): B hands over the text its own paste would
//! push (`clipHold`, 46) when the right press that opens a menu goes out; A holds it in memory and
//! writes it to the clipboard only when the next left press lands on a "Paste" item of that menu,
//! just before the press reaches the menu. The right press itself never writes the clipboard.
//!
//! Pure logic, the same rules as Swift's: the caller passes the session clock's `now` and asks
//! the platform whether a point is a "Paste" item only when the rules need it.

use crate::protocol::MouseButton;

/// A held text is given up this many seconds after it arrived.
pub const HOLD_SECONDS: f64 = 10.0;
/// Held text above this many UTF-8 bytes is dropped (B sends only below it).
pub const MAX_HOLD_BYTES: usize = 60_000;

/// Menu item titles that paste the clipboard's text, after `normalize_title`.
pub const PASTE_TITLES: &[&str] = &[
    "paste",
    "paste and match style",
    "paste and match format",
    "paste and go",
    "paste and search",
    "paste as plain text",
    "粘贴",
    "粘贴并匹配样式",
    "粘贴并前往",
    "粘贴并搜索",
    "粘贴为纯文本",
    "貼上",
    "貼り付け",
    "ペースト",
    "붙여넣기",
];

/// A menu item's title as the paste titles are compared: the shortcut after a tab cut off,
/// trailing "…"/"...", a trailing access key such as "(&P)" and every other "&" removed,
/// trimmed and lowercased.
pub fn normalize_title(title: &str) -> String {
    // 1. Windows menus put the shortcut's text after a tab.
    let mut s = match title.find('\t') {
        Some(i) => &title[..i],
        None => title,
    };
    // 2.
    s = s.trim();
    // 3. Trailing ellipses, as many as there are.
    loop {
        if let Some(rest) = s.strip_suffix('…') {
            s = rest;
        } else if let Some(rest) = s.strip_suffix("...") {
            s = rest;
        } else {
            break;
        }
    }
    // 4. A trailing access key: optional white space, "(", optional "&", one ASCII letter or digit, ")".
    s = strip_access_key(s);
    // 5, 6.
    s.replace('&', "").trim().to_lowercase()
}

fn strip_access_key(s: &str) -> &str {
    let Some(body) = s.strip_suffix(')') else { return s };
    let mut chars = body.chars();
    let Some(key) = chars.next_back() else { return s };
    if !key.is_ascii_alphanumeric() {
        return s;
    }
    let mut rest = chars.as_str();
    rest = rest.strip_suffix('&').unwrap_or(rest);
    match rest.strip_suffix('(') {
        Some(before) => before.trim_end(),
        None => s,
    }
}

/// Whether a menu item's title is one of the paste titles.
pub fn is_paste_title(title: &str) -> bool {
    let n = normalize_title(title);
    PASTE_TITLES.contains(&n.as_str())
}

#[derive(Debug, Clone, PartialEq)]
struct Held {
    text: String,
    at: f64,
    /// The right press that opens the menu has gone through.
    armed: bool,
}

/// The held text and where it is in the menu's life.
#[derive(Debug, Default)]
pub struct MenuPaste {
    held: Option<Held>,
}

impl MenuPaste {
    pub fn new() -> Self {
        MenuPaste::default()
    }

    /// Whether a text is held.
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// `clipHold`: holds `text`, unarmed. Empty, too long, or a session without a clipboard
    /// (another screen's desktop, an app not attached yet) drops what was held instead.
    pub fn hold(&mut self, text: String, has_clipboard: bool, now: f64) {
        self.held = if text.is_empty() || text.len() > MAX_HOLD_BYTES || !has_clipboard {
            None
        } else {
            Some(Held { text, at: now, armed: false })
        };
    }

    /// A mouse press, before it is injected. The first right press arms the held text (it opens
    /// the menu); any other press drops it. A left press on an armed text within `HOLD_SECONDS`
    /// that `paste_item_at` says is on a "Paste" item gives the text back: write it to the
    /// clipboard, then inject the press. `paste_item_at` is asked only then.
    pub fn mouse_down(&mut self, button: MouseButton, now: f64, paste_item_at: impl FnOnce() -> bool) -> Option<String> {
        let held = self.held.as_mut()?;
        if button == MouseButton::Right && !held.armed {
            held.armed = true;
            return None;
        }
        let h = self.held.take()?;
        if button == MouseButton::Left && h.armed && now - h.at <= HOLD_SECONDS && paste_item_at() {
            return Some(h.text);
        }
        None
    }

    /// Any key press or typed text (`text`): Esc closes the menu, arrows and Return pick from it (not recognised).
    pub fn key_down(&mut self) {
        self.held = None;
    }

    /// The session ended.
    pub fn end(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const L: MouseButton = MouseButton::Left;
    const R: MouseButton = MouseButton::Right;

    fn held(text: &str) -> MenuPaste {
        let mut m = MenuPaste::new();
        m.hold(text.to_string(), true, 0.0);
        m
    }

    #[test]
    fn sf_261212_06_right_press_only_arms() {
        let mut m = held("local");
        let asked = Cell::new(false);
        assert_eq!(m.mouse_down(R, 0.5, || { asked.set(true); true }), None);
        assert!(m.holding());
        assert!(!asked.get(), "the right press never asks the platform");
    }

    #[test]
    fn sf_261212_06_left_on_paste_gives_the_text() {
        let mut m = held("local");
        m.mouse_down(R, 0.5, || false);
        assert_eq!(m.mouse_down(L, 1.0, || true), Some("local".to_string()));
        assert!(!m.holding());
        // Given once.
        assert_eq!(m.mouse_down(L, 1.1, || true), None);
    }

    #[test]
    fn sf_261212_06_another_item_or_outside_drops() {
        let mut m = held("local");
        m.mouse_down(R, 0.5, || false);
        assert_eq!(m.mouse_down(L, 1.0, || false), None);
        assert!(!m.holding());
        assert_eq!(m.mouse_down(L, 1.1, || true), None);
    }

    #[test]
    fn sf_261212_06_a_key_drops() {
        let mut m = held("local");
        m.mouse_down(R, 0.5, || false);
        m.key_down();
        assert!(!m.holding());
        assert_eq!(m.mouse_down(L, 1.0, || true), None);
    }

    #[test]
    fn sf_261212_06_ten_seconds_then_dropped() {
        let mut m = held("local");
        m.mouse_down(R, 0.5, || false);
        let asked = Cell::new(false);
        assert_eq!(m.mouse_down(L, 10.01, || { asked.set(true); true }), None);
        assert!(!asked.get());
        assert!(!m.holding());
        // Exactly 10 s still counts.
        let mut m = held("local");
        m.mouse_down(R, 0.5, || false);
        assert_eq!(m.mouse_down(L, 10.0, || true), Some("local".to_string()));
    }

    #[test]
    fn sf_261212_06_left_without_right_drops() {
        let mut m = held("local");
        let asked = Cell::new(false);
        assert_eq!(m.mouse_down(L, 0.5, || { asked.set(true); true }), None);
        assert!(!asked.get());
        assert!(!m.holding());
    }

    #[test]
    fn sf_261212_06_second_right_press_drops() {
        let mut m = held("local");
        m.mouse_down(R, 0.5, || false);
        assert_eq!(m.mouse_down(R, 0.6, || true), None);
        assert!(!m.holding());
    }

    #[test]
    fn sf_261212_06_empty_long_or_no_clipboard_holds_nothing() {
        let mut m = MenuPaste::new();
        m.hold(String::new(), true, 0.0);
        assert!(!m.holding());
        m.hold("x".repeat(MAX_HOLD_BYTES + 1), true, 0.0);
        assert!(!m.holding());
        m.hold("x".repeat(MAX_HOLD_BYTES), true, 0.0);
        assert!(m.holding());
        m.hold("x".to_string(), false, 0.0);
        assert!(!m.holding(), "a session without a clipboard drops what was held");
        // An empty clipHold drops a held text.
        let mut m = held("local");
        m.hold(String::new(), true, 1.0);
        assert!(!m.holding());
    }

    #[test]
    fn sf_261212_06_a_new_hold_starts_over() {
        let mut m = held("first");
        m.mouse_down(R, 0.5, || false);
        m.hold("second".to_string(), true, 9.0);
        // Unarmed again: this right press opens the new menu.
        assert_eq!(m.mouse_down(R, 9.5, || true), None);
        assert_eq!(m.mouse_down(L, 18.9, || true), Some("second".to_string()));
    }

    #[test]
    fn sf_261212_06_end_drops() {
        let mut m = held("local");
        m.end();
        assert!(!m.holding());
    }

    #[test]
    fn sf_261212_06_titles_normalize() {
        let cases = [
            ("Paste", "paste"),
            ("  Paste  ", "paste"),
            ("&Paste\tCtrl+V", "paste"),
            ("粘贴(&P)", "粘贴"),
            ("Paste (P)", "paste"),
            ("Paste (&P)\tCtrl+V", "paste"),
            ("粘贴(&P)...", "粘贴"),
            ("Paste…", "paste"),
            ("Paste......", "paste"),
            ("Paste ...", "paste"),
            ("Paste and Match Style", "paste and match style"),
            ("P&aste", "paste"),
            ("貼り付け(&P)", "貼り付け"),
            ("Paste (PP)", "paste (pp)"),
            ("Paste (中)", "paste (中)"),
            ("Paste()", "paste()"),
            ("", ""),
        ];
        for (title, want) in cases {
            assert_eq!(normalize_title(title), want, "{title:?}");
        }
    }

    #[test]
    fn sf_261212_06_paste_titles() {
        for t in ["Paste", "粘贴", "粘贴(&P)", "&Paste\tCtrl+V", "Paste and Match Style", "Paste as Plain Text", "貼上", "ペースト", "붙여넣기", "粘贴为纯文本", "Paste and Go"] {
            assert!(is_paste_title(t), "{t:?}");
        }
        for t in ["Paste Item", "粘贴项目", "Paste Style", "粘贴选定内容", "Copy", "Cut", "Pasted", ""] {
            assert!(!is_paste_title(t), "{t:?}");
        }
    }
}
