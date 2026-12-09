//! System dialogs on this Mac's screen that stop a new terminal: an Apple Events or accessibility prompt, a
//! "downloaded from the internet" check, a password prompt. macOS shows them from its own agents, not from the app
//! that caused them, so a new terminal can wait on one with nothing on the screen of the person asking for it. Seen
//! from the window list (owner names need no permission) and read through accessibility when rApp has it, so the
//! person is told what the prompt says and goes to answer it. One that was there before the open may be about anything
//! (a firewall question of some program) and stops nothing: see [`Blamed`].

use std::time::{Duration, Instant};

/// The start of the error a new terminal fails with while one is up; the GUI keys on it.
pub const PREFIX: &str = "a system dialog is up on that Mac";

/// The longest text kept from a prompt.
const MAX_TEXT: usize = 300;

/// The processes macOS puts its prompts up from (by the window list's owner name).
const OWNERS: &[&str] = &["UserNotificationCenter", "universalAccessAuthWarn", "CoreServicesUIAgent", "SecurityAgent"];

/// One prompt on the screen: its window, who shows it and what it says (empty when it could not be read; with more
/// prompts of one process, what they all say).
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub id: u32,
    pub owner: String,
    pub text: String,
}

/// Whether a window of `owner` this size is a prompt (tiny ones are status items, not prompts).
pub fn is_prompt(owner: &str, width: f64, height: f64) -> bool {
    OWNERS.contains(&owner) && width >= 40.0 && height >= 40.0
}

/// The words read from a prompt, on one line: its static texts, then its buttons in 「」.
pub fn text_of(statics: &[String], buttons: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for s in statics {
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if !s.is_empty() && !parts.contains(&s) {
            parts.push(s);
        }
    }
    let buttons: Vec<String> =
        buttons.iter().map(|b| b.trim()).filter(|b| !b.is_empty()).map(|b| format!("「{b}」")).collect();
    let mut t = parts.join(" ");
    if !buttons.is_empty() {
        if !t.is_empty() {
            t.push(' ');
        }
        t.push_str(&buttons.join(""));
    }
    if t.chars().count() > MAX_TEXT {
        t = t.chars().take(MAX_TEXT).collect::<String>() + "…";
    }
    t
}

/// The error for `dialogs` (the first one with words, else the first): `<PREFIX> (<owner>): <text>`, or without
/// `: <text>` when nothing could be read. None when there are none.
pub fn message(dialogs: &[Dialog]) -> Option<String> {
    let d = dialogs.iter().find(|d| !d.text.is_empty()).or(dialogs.first())?;
    Some(if d.text.is_empty() { format!("{PREFIX} ({})", d.owner) } else { format!("{PREFIX} ({}): {}", d.owner, d.text) })
}

/// Those of `now` that were not up `before`.
pub fn fresh(before: &[Dialog], now: Vec<Dialog>) -> Vec<Dialog> {
    now.into_iter().filter(|d| !before.iter().any(|b| b.id == d.id)).collect()
}

/// The prompts a new terminal failed over. While one of them is up the next would only wait on it too, and every one of
/// them would come once it is answered; but not for ever, as it may have been up by chance.
#[derive(Debug, Default)]
pub struct Blamed(Option<(Instant, Vec<u32>)>);

impl Blamed {
    pub fn set(&mut self, dialogs: &[Dialog], now: Instant) {
        self.0 = Some((now, dialogs.iter().map(|d| d.id).collect()));
    }

    /// Those of `up` that are to blame, for `keep` after the failure.
    pub fn of(&self, up: &[Dialog], now: Instant, keep: Duration) -> Vec<Dialog> {
        let Some((_, ids)) = self.0.as_ref().filter(|(at, _)| now.duration_since(*at) <= keep) else { return Vec::new() };
        up.iter().filter(|d| ids.contains(&d.id)).cloned().collect()
    }
}

/// Whether `e` is a [message].
pub fn is_message(e: &str) -> bool {
    e.starts_with(PREFIX)
}

/// The prompts on the screen now. Off macOS none.
pub fn on_screen() -> Vec<Dialog> {
    #[cfg(target_os = "macos")]
    {
        mac::on_screen()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod mac {
    use super::{is_prompt, text_of, Dialog};
    use std::ffi::{c_char, c_void};

    pub(crate) type CFTypeRef = *const c_void;
    type CFIndex = isize;

    #[repr(C)]
    #[derive(Default)]
    struct CGRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    const UTF8: u32 = 0x0800_0100;
    const NUMBER_SINT64: CFIndex = 4;
    const ON_SCREEN_ONLY: u32 = 1;
    const EXCLUDE_DESKTOP: u32 = 16;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(a: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(a: CFTypeRef, i: CFIndex) -> CFTypeRef;
        fn CFDictionaryGetValue(d: CFTypeRef, k: CFTypeRef) -> CFTypeRef;
        fn CFStringGetLength(s: CFTypeRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(len: CFIndex, enc: u32) -> CFIndex;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: CFIndex, enc: u32) -> u8;
        fn CFStringCreateWithBytes(alloc: CFTypeRef, b: *const u8, n: CFIndex, enc: u32, ext: u8) -> CFTypeRef;
        fn CFNumberGetValue(n: CFTypeRef, t: CFIndex, out: *mut c_void) -> u8;
        fn CFGetTypeID(x: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFArrayGetTypeID() -> usize;
        fn CFRelease(x: CFTypeRef);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFTypeRef;
        fn CGRectMakeWithDictionaryRepresentation(d: CFTypeRef, rect: *mut CGRect) -> bool;
        static kCGWindowOwnerName: CFTypeRef;
        static kCGWindowOwnerPID: CFTypeRef;
        static kCGWindowNumber: CFTypeRef;
        static kCGWindowBounds: CFTypeRef;
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
        fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
        fn AXUIElementCopyAttributeValue(e: CFTypeRef, attr: CFTypeRef, out: *mut CFTypeRef) -> i32;
        fn AXUIElementSetMessagingTimeout(e: CFTypeRef, seconds: f32) -> i32;
    }

    /// A CFString made from `s`, released when dropped.
    pub(crate) struct Str(pub(crate) CFTypeRef);
    impl Str {
        pub(crate) fn new(s: &str) -> Str {
            // SAFETY: the bytes outlive the call, which copies them.
            Str(unsafe { CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as CFIndex, UTF8, 0) })
        }
    }
    impl Drop for Str {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: made by a Create call above, released once.
                unsafe { CFRelease(self.0) }
            }
        }
    }

    /// A value got from a Copy call, released when dropped.
    pub(crate) struct Owned(pub(crate) CFTypeRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: got from a Copy or Create call, released once.
                unsafe { CFRelease(self.0) }
            }
        }
    }

    /// `v` as a Rust string, when it is a CFString.
    pub(crate) fn string(v: CFTypeRef) -> Option<String> {
        // SAFETY: `v` is a live CF object (checked for null, then for its type); the buffer is sized for it.
        unsafe {
            if v.is_null() || CFGetTypeID(v) != CFStringGetTypeID() {
                return None;
            }
            let size = CFStringGetMaximumSizeForEncoding(CFStringGetLength(v), UTF8) + 1;
            let mut buf = vec![0u8; size as usize];
            if CFStringGetCString(v, buf.as_mut_ptr().cast(), size, UTF8) == 0 {
                return None;
            }
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            Some(String::from_utf8_lossy(&buf[..end]).into_owned())
        }
    }

    /// An attribute of an accessibility element (owned), or null.
    pub(crate) fn attr(e: CFTypeRef, name: &str) -> Owned {
        let n = Str::new(name);
        let mut out: CFTypeRef = std::ptr::null();
        // SAFETY: `e` is a live AXUIElement; `out` is written only on success.
        let r = unsafe { AXUIElementCopyAttributeValue(e, n.0, &mut out) };
        Owned(if r == 0 { out } else { std::ptr::null() })
    }

    /// The elements of a CFArray `a` (borrowed from it), none when it is not one.
    pub(crate) fn items(a: CFTypeRef) -> Vec<CFTypeRef> {
        // SAFETY: `a` is checked to be a live CFArray; its items stay alive while it does.
        unsafe {
            if a.is_null() || CFGetTypeID(a) != CFArrayGetTypeID() {
                return Vec::new();
            }
            (0..CFArrayGetCount(a)).map(|i| CFArrayGetValueAtIndex(a, i)).collect()
        }
    }

    /// The static texts and button titles under `e`, at most `left` elements deep-first. Never a text field's
    /// contents: a password prompt's field is not read.
    fn collect(e: CFTypeRef, depth: u32, left: &mut u32, statics: &mut Vec<String>, buttons: &mut Vec<String>) {
        if *left == 0 || depth > 8 {
            return;
        }
        *left -= 1;
        let role = string(attr(e, "AXRole").0).unwrap_or_default();
        match role.as_str() {
            "AXStaticText" => statics.extend(string(attr(e, "AXValue").0)),
            "AXButton" => buttons.extend(string(attr(e, "AXTitle").0)),
            "AXTextField" | "AXSecureTextField" | "AXTextArea" => return,
            _ => {}
        }
        let children = attr(e, "AXChildren");
        for c in items(children.0) {
            collect(c, depth + 1, left, statics, buttons);
        }
    }

    /// What the prompts of `pid` say, read through accessibility; empty without it.
    fn read(pid: i32) -> String {
        // SAFETY: plain query.
        if unsafe { AXIsProcessTrusted() } == 0 {
            return String::new();
        }
        // SAFETY: creates an element for `pid` (owned); a busy agent is given half a second per question.
        let app = Owned(unsafe { AXUIElementCreateApplication(pid) });
        if app.0.is_null() {
            return String::new();
        }
        unsafe { AXUIElementSetMessagingTimeout(app.0, 0.5) };
        let (mut statics, mut buttons, mut left) = (Vec::new(), Vec::new(), 200);
        let windows = attr(app.0, "AXWindows");
        for w in items(windows.0) {
            collect(w, 0, &mut left, &mut statics, &mut buttons);
        }
        text_of(&statics, &buttons)
    }

    pub fn on_screen() -> Vec<Dialog> {
        // SAFETY: the list is owned and released by `Owned`; values read from it are borrowed while it lives.
        let list = Owned(unsafe { CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0) });
        let mut seen: Vec<Dialog> = Vec::new();
        let mut texts: Vec<(i32, String)> = Vec::new();
        for w in items(list.0) {
            let (id, owner, pid, rect) = unsafe {
                let owner = string(CFDictionaryGetValue(w, kCGWindowOwnerName)).unwrap_or_default();
                let number = |key: CFTypeRef| {
                    let mut v: i64 = 0;
                    let n = CFDictionaryGetValue(w, key);
                    if !n.is_null() {
                        CFNumberGetValue(n, NUMBER_SINT64, (&mut v as *mut i64).cast());
                    }
                    v
                };
                let (id, pid) = (number(kCGWindowNumber), number(kCGWindowOwnerPID));
                let mut rect = CGRect::default();
                let b = CFDictionaryGetValue(w, kCGWindowBounds);
                if !b.is_null() {
                    CGRectMakeWithDictionaryRepresentation(b, &mut rect);
                }
                (id as u32, owner, pid as i32, rect)
            };
            if !is_prompt(&owner, rect.w, rect.h) {
                continue;
            }
            // Read once for each process.
            let text = match texts.iter().find(|(p, _)| *p == pid) {
                Some((_, t)) => t.clone(),
                None => {
                    let t = read(pid);
                    texts.push((pid, t.clone()));
                    t
                }
            };
            seen.push(Dialog { id, owner, text });
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test -p rapp-term --lib -- --ignored sysdialog_probe --nocapture` with a prompt up: what is seen.
    #[test]
    #[ignore]
    fn sysdialog_probe() {
        println!("{:?}", on_screen());
        println!("{:?}", message(&on_screen()));
    }

    #[test]
    fn only_macos_prompt_agents_count_and_not_tiny_windows() {
        assert!(is_prompt("UserNotificationCenter", 420.0, 180.0));
        assert!(is_prompt("universalAccessAuthWarn", 420.0, 180.0));
        assert!(!is_prompt("UserNotificationCenter", 20.0, 20.0));
        assert!(!is_prompt("Terminal", 800.0, 600.0));
        assert!(!is_prompt("NotificationCenter", 400.0, 80.0), "banners are not prompts");
    }

    #[test]
    fn the_text_is_one_line_with_the_buttons_last() {
        let statics = vec!["“rApp”想要控制“终端”。".to_string(), "允许后可以\n开新标签页。".into(), "  ".into()];
        let buttons = vec!["不允许".to_string(), "允许".into()];
        assert_eq!(text_of(&statics, &buttons), "“rApp”想要控制“终端”。 允许后可以 开新标签页。 「不允许」「允许」");
        assert_eq!(text_of(&[], &["好".into()]), "「好」");
        assert_eq!(text_of(&[], &[]), "");
    }

    #[test]
    fn repeated_texts_are_said_once_and_long_ones_cut() {
        assert_eq!(text_of(&["a".into(), "a".into()], &[]), "a");
        let long = "字".repeat(400);
        let t = text_of(&[long], &[]);
        assert_eq!(t.chars().count(), MAX_TEXT + 1);
        assert!(t.ends_with('…'));
    }

    fn up(ids: &[u32]) -> Vec<Dialog> {
        ids.iter().map(|&id| Dialog { id, owner: "UserNotificationCenter".into(), text: String::new() }).collect()
    }

    #[test]
    fn only_a_prompt_that_was_not_there_is_fresh() {
        assert_eq!(fresh(&up(&[1, 2]), up(&[2, 3])), up(&[3]), "two of one process are two");
        assert_eq!(fresh(&up(&[1]), up(&[1])), []);
        assert_eq!(fresh(&[], up(&[1])), up(&[1]));
    }

    #[test]
    fn a_prompt_is_blamed_while_it_is_up_and_not_for_ever() {
        let (t, keep) = (Instant::now(), Duration::from_secs(300));
        let mut b = Blamed::default();
        assert_eq!(b.of(&up(&[1]), t, keep), []);
        b.set(&up(&[1, 2]), t);
        assert_eq!(b.of(&up(&[2, 3]), t + keep, keep), up(&[2]));
        assert_eq!(b.of(&up(&[3]), t, keep), [], "answered");
        assert_eq!(b.of(&up(&[2]), t + keep + Duration::from_secs(1), keep), []);
    }

    #[test]
    fn the_message_names_the_prompt_with_words_first() {
        assert_eq!(message(&[]), None);
        let blank = Dialog { id: 1, owner: "CoreServicesUIAgent".into(), text: String::new() };
        let worded = Dialog { id: 2, owner: "UserNotificationCenter".into(), text: "“rApp”想要控制“终端”。「允许」".into() };
        assert_eq!(message(std::slice::from_ref(&blank)).unwrap(), format!("{PREFIX} (CoreServicesUIAgent)"));
        let m = message(&[blank, worded]).unwrap();
        assert_eq!(m, format!("{PREFIX} (UserNotificationCenter): “rApp”想要控制“终端”。「允许」"));
        assert!(is_message(&m));
        assert!(!is_message(crate::pty::launch::NO_ANSWER));
    }
}
