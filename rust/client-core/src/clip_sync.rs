//! The clipboard between this device and one remote machine (SF-261212-04). rApp changes a clipboard only for what a
//! person does: a copy made there comes here while its window is in use, and this device's text goes there when the
//! person pastes there and this device holds the later copy. Whoever copied last is what a paste gives.
//! The same rules: gui/lib/embed/clip_sync.dart, Sources/RappSession/ClipSync.swift.

/// The most text carried either way, in UTF-8 bytes (the host sends no more).
pub const CLIP_TEXT_LIMIT: usize = 1 << 20;

/// Modifier bits as the wire carries them (macOS flags).
pub const CLIP_SHIFT: u64 = 1 << 17;
pub const CLIP_CONTROL: u64 = 1 << 18;
pub const CLIP_OPTION: u64 = 1 << 19;
pub const CLIP_COMMAND: u64 = 1 << 20;
const MODS: u64 = CLIP_SHIFT | CLIP_CONTROL | CLIP_OPTION | CLIP_COMMAND;

/// Mac key codes.
const KEY_X: u16 = 7;
const KEY_C: u16 = 8;
const KEY_V: u16 = 9;
const KEY_INSERT: u16 = 114;

/// How the remote machine reads the wire's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipKeys {
    /// A Mac: ⌘ is the shortcut key.
    Mac,
    /// Linux: ⌘ arrives as its Ctrl (⌃ as Super); ⇧Insert pastes too.
    Linux,
    /// Windows: ⌘ and ⌃ both arrive as its Ctrl; ⇧Insert pastes too.
    Windows,
}

impl ClipKeys {
    pub const ALL: [ClipKeys; 3] = [ClipKeys::Mac, ClipKeys::Linux, ClipKeys::Windows];
}

/// ⌘ (or ⌃ on Windows) and no ⌥: the remote's Ctrl, not AltGr.
fn primary(mods: u64, keys: ClipKeys) -> bool {
    mods & CLIP_OPTION == 0
        && if keys == ClipKeys::Windows {
            mods & (CLIP_COMMAND | CLIP_CONTROL) != 0
        } else {
            mods & (CLIP_COMMAND | CLIP_CONTROL) == CLIP_COMMAND
        }
}

/// A copy there: ⌘C / ⌘X, with or without ⇧ (a Linux terminal's copy); ⌃ as well on Windows.
pub fn is_copy_chord(code: u16, mods: u64, keys: ClipKeys) -> bool {
    (code == KEY_C || code == KEY_X) && primary(mods, keys)
}

/// Any paste there: ⌘V with or without ⇧ (a terminal's paste, paste and match style), ⌃V on Windows, ⇧Insert outside
/// a Mac. On a Mac ⌥⇧⌘V is paste and match style too.
pub fn is_paste_chord(code: u16, mods: u64, keys: ClipKeys) -> bool {
    if code == KEY_INSERT {
        return keys != ClipKeys::Mac && mods & MODS == CLIP_SHIFT;
    }
    if code != KEY_V {
        return false;
    }
    if keys == ClipKeys::Mac {
        return mods & (CLIP_COMMAND | CLIP_CONTROL) == CLIP_COMMAND;
    }
    primary(mods, keys)
}

/// The paste an older host does itself with `paste` (write, its own ⌘V or Ctrl+V, then the old clipboard back).
pub fn is_plain_paste(code: u16, mods: u64, keys: ClipKeys) -> bool {
    code == KEY_V
        && (mods & MODS == CLIP_COMMAND
            || (keys == ClipKeys::Windows && mods & MODS == CLIP_CONTROL))
}

/// What to do here about a change of the remote's clipboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteCopyStep {
    /// Not the person's copy: nothing here changes.
    Ignore,
    /// The person's copy: put its text on this clipboard.
    Write,
    /// The person's copy, but nothing to write (an image, files, a password not sent): this clipboard stays.
    Keep,
    /// The person's copy, text over [`CLIP_TEXT_LIMIT`]: this clipboard stays; say so.
    TooLong,
}

/// What [`ClipSync::remote_copy`] decided; with [`RemoteCopyStep::Write`] and [`RemoteCopyStep::Keep`],
/// [`ClipSync::settled`] must follow with the ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteCopy {
    pub step: RemoteCopyStep,
    pub ticket: u64,
}

/// What a paste there needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PastePlan {
    /// The paste key as it is: the remote already holds the last copy.
    Key,
    /// Put the text on the remote's clipboard, then the paste key.
    Push(String),
    /// Read this device's clipboard, then ask [`ClipSync::with_local`].
    Read,
    /// No paste: why, for the person.
    Refuse(&'static str),
}

pub const PASTE_SECRET_WHY: &str = "本机复制的是密码，没有粘到远程";
pub const PASTE_TOO_LONG_WHY: &str = "本机复制的文字超过 1 MB，没有粘到远程";
pub const PASTE_NOT_TEXT_WHY: &str = "本机复制的不是文字，现在只能把文字粘到远程";
pub const COPY_TOO_LONG_WHY: &str = "远程复制的文字超过 1 MB，没有拿到本机";

/// This device's clipboard stamp: changes whenever this device's clipboard does (a change number, or what it holds in
/// short). None when unknown, which counts as changed.
pub type Stamp = Option<u64>;

/// What the remote's clipboard holds that a person put there: the last copy made there, or this device's text
/// pasted there. `stamp`: this device's clipboard stamp right after; while it is the same, nothing was copied here
/// since. `waiting`: the copy is still being written here, so its stamp is not known yet. `stale`: a program
/// changed the remote's clipboard since.
struct Held {
    text: Option<String>,
    stamp: Stamp,
    waiting: bool,
    stale: bool,
}

/// One remote machine's side of the clipboard, seen from this device. Time (milliseconds of a monotonic clock) only
/// settles what happens around switching windows.
pub struct ClipSync {
    now: Box<dyn Fn() -> i64>,
    active_at: Option<i64>,
    left_at: Option<i64>,
    copy_at: Option<i64>,
    held: Option<Held>,
    ticket: u64,
}

impl Default for ClipSync {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipSync {
    /// A change that arrives this soon after the window became active happened before it.
    pub const SETTLE_MS: i64 = 500;
    /// After a copy key there, a paste this soon is that copy's, even before the remote's change arrives.
    pub const ANSWER_MS: i64 = 1500;
    /// Copy, then leave at once: the remote's change may arrive this late.
    pub const LATE_MS: i64 = 1000;

    /// On the process's monotonic clock.
    pub fn new() -> Self {
        let start = std::time::Instant::now();
        Self::with_clock(move || start.elapsed().as_millis() as i64)
    }

    /// `now`: milliseconds of a monotonic clock.
    pub fn with_clock(now: impl Fn() -> i64 + 'static) -> Self {
        Self {
            now: Box::new(now),
            active_at: None,
            left_at: None,
            copy_at: None,
            held: None,
            ticket: 0,
        }
    }

    /// The window of this machine is the one in use (in front, and this app in front).
    pub fn active(&self) -> bool {
        self.active_at.is_some()
    }

    pub fn set_active(&mut self, on: bool) {
        if on == self.active() {
            return;
        }
        if on {
            self.active_at = Some((self.now)());
        } else {
            self.active_at = None;
            self.left_at = Some((self.now)());
        }
    }

    /// A copy key went there.
    pub fn copy_key(&mut self) {
        self.copy_at = Some((self.now)());
    }

    /// The remote's clipboard changed: `text` when it is text (`truncated`: the host cut it), None for anything else.
    pub fn remote_copy(&mut self, text: Option<&str>, truncated: bool) -> RemoteCopy {
        let (now, since, left, copy) = ((self.now)(), self.active_at, self.left_at, self.copy_at);
        let person = match since {
            Some(since) => now - since >= Self::SETTLE_MS || copy.is_some_and(|c| c >= since),
            None => match (left, copy) {
                (Some(left), Some(copy)) => {
                    copy <= left && left - copy <= Self::LATE_MS && now - left <= Self::LATE_MS
                }
                _ => false,
            },
        };
        self.copy_at = None;
        if !person {
            if let Some(h) = &mut self.held {
                h.stale = true;
            }
            return RemoteCopy {
                step: RemoteCopyStep::Ignore,
                ticket: self.ticket,
            };
        }
        let text = text.filter(|t| !t.is_empty());
        let fits = text.is_some_and(|t| !truncated && t.len() <= CLIP_TEXT_LIMIT);
        self.held = Some(Held {
            text: if fits { text.map(String::from) } else { None },
            stamp: None,
            waiting: true,
            stale: false,
        });
        let step = if fits {
            RemoteCopyStep::Write
        } else if text.is_some() {
            RemoteCopyStep::TooLong
        } else {
            RemoteCopyStep::Keep
        };
        self.ticket += 1;
        RemoteCopy {
            step,
            ticket: self.ticket,
        }
    }

    /// This device's clipboard stamp once the copy of `ticket` was dealt with (written here, or left alone).
    pub fn settled(&mut self, ticket: u64, stamp: Stamp) {
        if ticket != self.ticket {
            return;
        }
        if let Some(h) = self.held.as_mut().filter(|h| h.waiting) {
            h.stamp = stamp;
            h.waiting = false;
        }
    }

    /// A paste key there. `stamp`: this device's clipboard stamp now.
    pub fn plan(&self, stamp: Stamp) -> PastePlan {
        let now = (self.now)();
        // Copied there a moment ago and pasting there now: the remote's change is still on its way.
        if let (Some(copy), Some(since)) = (self.copy_at, self.active_at) {
            if copy >= since && now - copy < Self::ANSWER_MS {
                return PastePlan::Key;
            }
        }
        if let Some(h) = &self.held {
            if !h.waiting && stamp.is_some() && h.stamp == stamp {
                if !h.stale {
                    return PastePlan::Key;
                }
                // A program replaced it there since; the person's text is put back.
                return match &h.text {
                    Some(text) => PastePlan::Push(text.clone()),
                    None => PastePlan::Key,
                };
            }
        }
        PastePlan::Read
    }

    /// After [`PastePlan::Read`]: this device's clipboard holds `text` (None without any), `other` content that is
    /// not text, and is `concealed` (a password manager's).
    pub fn with_local(&self, text: Option<&str>, other: bool, concealed: bool) -> PastePlan {
        if concealed {
            return PastePlan::Refuse(PASTE_SECRET_WHY);
        }
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            if text.len() > CLIP_TEXT_LIMIT {
                return PastePlan::Refuse(PASTE_TOO_LONG_WHY);
            }
            if self
                .held
                .as_ref()
                .is_some_and(|h| !h.waiting && !h.stale && h.text.as_deref() == Some(text))
            {
                return PastePlan::Key;
            }
            return PastePlan::Push(text.to_owned());
        }
        if other {
            return PastePlan::Refuse(PASTE_NOT_TEXT_WHY);
        }
        PastePlan::Key
    }

    /// `text` was put on the remote's clipboard and stays there; this device's stamp was `stamp`.
    pub fn pushed(&mut self, text: &str, stamp: Stamp) {
        self.held = Some(Held {
            text: Some(text.to_owned()),
            stamp,
            waiting: false,
            stale: false,
        });
        self.copy_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    const CMD: u64 = CLIP_COMMAND;
    const CTRL: u64 = CLIP_CONTROL;
    const SHIFT: u64 = CLIP_SHIFT;
    const OPT: u64 = CLIP_OPTION;

    struct T {
        now: Rc<Cell<i64>>,
        sync: ClipSync,
    }

    fn setup() -> T {
        let now = Rc::new(Cell::new(0));
        let clock = now.clone();
        T {
            now,
            sync: ClipSync::with_clock(move || clock.get()),
        }
    }

    impl T {
        fn advance(&self, ms: i64) {
            self.now.set(self.now.get() + ms);
        }
        /// Active for a while, so a change is the person's.
        fn in_use(&mut self) {
            self.sync.set_active(true);
            self.advance(1000);
        }
        /// A copy made there, written (or not) here, leaving this device's clipboard at `stamp`.
        fn copy_there(
            &mut self,
            text: Option<&str>,
            stamp: Stamp,
            truncated: bool,
        ) -> RemoteCopyStep {
            let r = self.sync.remote_copy(text, truncated);
            self.sync.settled(r.ticket, stamp);
            r.step
        }
        fn step(&mut self, text: &str) -> RemoteCopyStep {
            self.sync.remote_copy(Some(text), false).step
        }
    }

    fn push(text: &str) -> PastePlan {
        PastePlan::Push(text.into())
    }

    // keys

    #[test]
    fn copy_cmd_c_cmd_x_everywhere_ctrl_only_on_windows_never_with_option() {
        for k in ClipKeys::ALL {
            assert!(is_copy_chord(8, CMD, k));
            assert!(is_copy_chord(7, CMD, k));
            assert!(is_copy_chord(8, CMD | SHIFT, k));
            assert!(!is_copy_chord(8, CMD | OPT, k));
            assert!(!is_copy_chord(8, 0, k));
            assert!(!is_copy_chord(9, CMD, k));
        }
        assert!(is_copy_chord(8, CTRL, ClipKeys::Windows));
        assert!(!is_copy_chord(8, CTRL, ClipKeys::Mac));
        assert!(!is_copy_chord(8, CTRL, ClipKeys::Linux));
    }

    #[test]
    fn paste_cmd_v_and_its_forms_on_a_mac_ctrl_v_and_shift_insert_on_windows_shift_insert_on_linux()
    {
        assert!(is_paste_chord(9, CMD, ClipKeys::Mac));
        assert!(is_paste_chord(9, CMD | SHIFT | OPT, ClipKeys::Mac));
        assert!(!is_paste_chord(9, CTRL, ClipKeys::Mac));
        assert!(!is_paste_chord(9, CMD | CTRL, ClipKeys::Mac));
        assert!(!is_paste_chord(114, SHIFT, ClipKeys::Mac));
        assert!(is_paste_chord(9, CTRL, ClipKeys::Windows));
        assert!(is_paste_chord(9, CMD | SHIFT, ClipKeys::Windows));
        assert!(
            !is_paste_chord(9, CTRL | OPT, ClipKeys::Windows),
            "AltGr+V types a character"
        );
        assert!(is_paste_chord(114, SHIFT, ClipKeys::Windows));
        assert!(is_paste_chord(114, SHIFT, ClipKeys::Linux));
        assert!(
            !is_paste_chord(9, CTRL, ClipKeys::Linux),
            "⌃ is Super there"
        );
        assert!(is_paste_chord(9, CMD | SHIFT, ClipKeys::Linux));
        assert!(!is_paste_chord(9, 0, ClipKeys::Mac));
    }

    #[test]
    fn an_older_host_pastes_only_plain_cmd_v_itself_ctrl_v_on_windows() {
        assert!(is_plain_paste(9, CMD, ClipKeys::Mac));
        assert!(!is_plain_paste(9, CMD | SHIFT, ClipKeys::Mac));
        assert!(is_plain_paste(9, CTRL, ClipKeys::Windows));
        assert!(!is_plain_paste(9, CTRL, ClipKeys::Linux));
        assert!(!is_plain_paste(114, SHIFT, ClipKeys::Windows));
    }

    // copies made there

    #[test]
    fn n2_in_use_the_text_is_written_here() {
        let mut t = setup();
        t.in_use();
        assert_eq!(
            t.copy_there(Some("A"), Some(1), false),
            RemoteCopyStep::Write
        );
    }

    #[test]
    fn n5_n7_not_in_use_nothing_here_and_nothing_later_when_it_comes_back() {
        let mut t = setup();
        assert_eq!(t.step("B"), RemoteCopyStep::Ignore);
        t.in_use();
        t.sync.set_active(false);
        t.advance(5000);
        assert_eq!(t.step("B"), RemoteCopyStep::Ignore);
        t.sync.set_active(true);
        assert_eq!(
            t.sync.plan(Some(9)),
            PastePlan::Read,
            "B is nowhere in what a paste knows"
        );
    }

    #[test]
    fn n6_in_use_and_untouched_a_programs_change_counts() {
        let mut t = setup();
        t.in_use();
        t.advance(60000);
        assert_eq!(t.step("P"), RemoteCopyStep::Write);
    }

    #[test]
    fn n4_a_change_arriving_just_after_switching_to_it_happened_before() {
        let mut t = setup();
        t.sync.set_active(true);
        t.advance(300);
        assert_eq!(t.step("old"), RemoteCopyStep::Ignore);
        t.advance(300);
        assert_eq!(t.step("new"), RemoteCopyStep::Write);
    }

    #[test]
    fn a_copy_key_right_after_switching_to_it_makes_the_next_change_the_persons() {
        let mut t = setup();
        t.sync.set_active(true);
        t.advance(100);
        t.sync.copy_key();
        t.advance(100);
        assert_eq!(t.step("A"), RemoteCopyStep::Write);
    }

    #[test]
    fn copy_then_leave_at_once_the_late_change_is_still_the_persons_not_later_not_without_the_key()
    {
        let mut t = setup();
        t.in_use();
        t.sync.copy_key();
        t.advance(200);
        t.sync.set_active(false);
        t.advance(500);
        assert_eq!(t.step("A"), RemoteCopyStep::Write);
        t.in_use();
        t.sync.copy_key();
        t.advance(200);
        t.sync.set_active(false);
        t.advance(1500);
        assert_eq!(t.step("B"), RemoteCopyStep::Ignore);
        t.in_use();
        t.sync.set_active(false);
        t.advance(100);
        assert_eq!(t.step("C"), RemoteCopyStep::Ignore);
    }

    #[test]
    fn n16_an_image_files_or_a_password_not_sent_kept_there_nothing_written_here() {
        let mut t = setup();
        t.in_use();
        assert_eq!(t.copy_there(None, Some(1), false), RemoteCopyStep::Keep);
    }

    #[test]
    fn n17_text_cut_by_the_host_or_over_1_mb_not_written_said() {
        let mut t = setup();
        t.in_use();
        assert_eq!(
            t.copy_there(Some("x"), Some(1), true),
            RemoteCopyStep::TooLong
        );
        assert_eq!(
            t.copy_there(Some(&"x".repeat(CLIP_TEXT_LIMIT + 1)), Some(1), false),
            RemoteCopyStep::TooLong
        );
        assert_eq!(
            t.copy_there(Some(&"x".repeat(CLIP_TEXT_LIMIT)), Some(1), false),
            RemoteCopyStep::Write
        );
    }

    // pastes there

    #[test]
    fn n1_nothing_copied_there_this_devices_clipboard_is_read_and_its_text_goes() {
        let mut t = setup();
        t.in_use();
        assert_eq!(t.sync.plan(Some(1)), PastePlan::Read);
        assert_eq!(t.sync.with_local(Some("L"), false, false), push("L"));
    }

    #[test]
    fn n3_n12_copied_there_pasted_there_the_key_alone() {
        let mut t = setup();
        t.in_use();
        t.copy_there(Some("A"), Some(2), false);
        assert_eq!(t.sync.plan(Some(2)), PastePlan::Key);
    }

    #[test]
    fn copied_there_a_moment_ago_its_change_not_here_yet_the_key_alone_without_reading_here() {
        let mut t = setup();
        t.in_use();
        t.sync.copy_key();
        t.advance(300);
        assert_eq!(t.sync.plan(Some(5)), PastePlan::Key);
        t.advance(1300);
        assert_eq!(t.sync.plan(Some(5)), PastePlan::Read);
    }

    #[test]
    fn n13_a_program_replaced_a_copied_text_while_away_the_persons_text_is_put_back() {
        let mut t = setup();
        t.in_use();
        t.copy_there(Some("A"), Some(2), false);
        t.sync.set_active(false);
        t.advance(5000);
        assert_eq!(t.step("B"), RemoteCopyStep::Ignore);
        t.in_use();
        assert_eq!(t.sync.plan(Some(2)), push("A"));
        t.sync.pushed("A", Some(2));
        assert_eq!(t.sync.plan(Some(2)), PastePlan::Key);
    }

    #[test]
    fn n13_for_an_image_there_it_cannot_be_put_back_the_key_alone() {
        let mut t = setup();
        t.in_use();
        t.copy_there(None, Some(2), false);
        t.sync.set_active(false);
        t.advance(5000);
        t.sync.remote_copy(Some("B"), false);
        t.in_use();
        assert_eq!(t.sync.plan(Some(2)), PastePlan::Key);
    }

    #[test]
    fn new_1_new_2_an_image_or_a_password_copied_there_away_and_back_still_the_key_alone() {
        let mut t = setup();
        t.in_use();
        t.copy_there(None, Some(7), false);
        t.sync.set_active(false);
        t.advance(60000);
        t.in_use();
        assert_eq!(t.sync.plan(Some(7)), PastePlan::Key);
    }

    #[test]
    fn new_3_an_image_there_then_text_copied_here_the_text_goes() {
        let mut t = setup();
        t.in_use();
        t.copy_there(None, Some(7), false);
        t.sync.set_active(false);
        t.advance(2000);
        t.in_use();
        assert_eq!(t.sync.plan(Some(8)), PastePlan::Read);
        assert_eq!(t.sync.with_local(Some("here"), false, false), push("here"));
    }

    #[test]
    fn the_same_text_there_and_here_the_key_alone() {
        let mut t = setup();
        t.in_use();
        t.copy_there(Some("A"), Some(2), false);
        assert_eq!(t.sync.plan(Some(3)), PastePlan::Read);
        assert_eq!(t.sync.with_local(Some("A"), false, false), PastePlan::Key);
    }

    #[test]
    fn a_pushed_text_stays_there_the_next_paste_is_the_key_alone_until_something_is_copied_here() {
        let mut t = setup();
        t.in_use();
        assert_eq!(t.sync.plan(Some(4)), PastePlan::Read);
        assert_eq!(t.sync.with_local(Some("L"), false, false), push("L"));
        t.sync.pushed("L", Some(4));
        assert_eq!(t.sync.plan(Some(4)), PastePlan::Key);
        assert_eq!(t.sync.plan(Some(5)), PastePlan::Read);
    }

    #[test]
    fn n15_a_password_here_is_refused() {
        let mut t = setup();
        t.in_use();
        assert_eq!(
            t.sync.with_local(Some("pw"), false, true),
            PastePlan::Refuse(PASTE_SECRET_WHY)
        );
    }

    #[test]
    fn n16_an_image_or_files_here_refused_the_remotes_own_is_not_pasted_in_their_place() {
        let mut t = setup();
        t.in_use();
        assert_eq!(
            t.sync.with_local(None, true, false),
            PastePlan::Refuse(PASTE_NOT_TEXT_WHY)
        );
        assert_eq!(
            t.sync.with_local(Some("caption"), true, false),
            push("caption"),
            "rich text goes as text"
        );
    }

    #[test]
    fn an_empty_clipboard_here_the_key_alone() {
        let mut t = setup();
        t.in_use();
        assert_eq!(t.sync.with_local(None, false, false), PastePlan::Key);
    }

    #[test]
    fn n17_over_1_mb_here_refused() {
        let mut t = setup();
        t.in_use();
        assert_eq!(
            t.sync
                .with_local(Some(&"x".repeat(CLIP_TEXT_LIMIT + 1)), false, false),
            PastePlan::Refuse(PASTE_TOO_LONG_WHY)
        );
    }

    #[test]
    fn an_unknown_stamp_counts_as_changed() {
        let mut t = setup();
        t.in_use();
        t.copy_there(Some("A"), None, false);
        assert_eq!(t.sync.plan(None), PastePlan::Read);
    }

    #[test]
    fn a_paste_while_the_copy_is_still_being_written_here_reads_this_device() {
        let mut t = setup();
        t.in_use();
        t.sync.remote_copy(Some("A"), false);
        assert_eq!(t.sync.plan(Some(1)), PastePlan::Read);
    }

    #[test]
    fn a_settle_of_an_older_copy_does_not_mark_the_newer_one() {
        let mut t = setup();
        t.in_use();
        let a = t.sync.remote_copy(Some("A"), false);
        let b = t.sync.remote_copy(Some("B"), false);
        t.sync.settled(a.ticket, Some(1));
        assert_eq!(t.sync.plan(Some(1)), PastePlan::Read);
        t.sync.settled(b.ticket, Some(2));
        assert_eq!(t.sync.plan(Some(2)), PastePlan::Key);
    }
}
