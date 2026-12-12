//! [`ClipSync`] wired to a native client's input (the GTK client): a paste key there waits for this device's clipboard
//! to be looked at, and the input after it waits for the paste, in order. What a key, a remote copy or a paste's
//! answer leads to is decided here, so it is tested without a display; the client only reads and writes its clipboard
//! and sends what this returns.
use crate::clip_sync::{
    is_copy_chord, is_paste_chord, is_plain_paste, ClipKeys, ClipSync, PastePlan, RemoteCopy,
    RemoteCopyStep, Stamp,
};
use crate::protocol as p;
use std::{
    collections::{hash_map::DefaultHasher, HashMap, VecDeque},
    hash::{Hash, Hasher},
    time::Duration,
};

/// How long a `clip_set` may take before its paste is given up.
pub const ANSWER_TIMEOUT: Duration = Duration::from_millis(5000);

/// What the person sees when a paste there fails.
pub fn paste_failed_why(error: &str) -> String {
    format!("粘贴没成功：{error}")
}

/// This device's clipboard in short (Linux has no change number): its text, or the kinds it holds when it holds no
/// text. Two images, or two lists of files, look the same.
pub fn local_stamp(mimes: &[String], text: Option<&str>) -> u64 {
    let mut h = DefaultHasher::new();
    match text {
        Some(t) => {
            0u8.hash(&mut h);
            t.hash(&mut h);
        }
        None => {
            1u8.hash(&mut h);
            let mut m: Vec<&str> = mimes.iter().map(String::as_str).collect();
            m.sort_unstable();
            m.dedup();
            m.hash(&mut h);
        }
    }
    h.finish()
}

/// KeePassXC and other password managers put this beside a password (the Linux form of macOS's ConcealedType).
pub const CONCEALED_MIME: &str = "x-kde-passwordManagerHint";

/// What this device's clipboard holds, by its kinds, before reading any of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalKinds {
    /// A password manager's.
    pub concealed: bool,
    /// Files: they go as files or not at all, never as the paths' text.
    pub files: bool,
    /// Anything at all.
    pub any: bool,
}

pub fn local_kinds(mimes: &[String]) -> LocalKinds {
    LocalKinds {
        concealed: mimes.iter().any(|m| m == CONCEALED_MIME),
        files: mimes
            .iter()
            .any(|m| m == "text/uri-list" || m == "x-special/gnome-copied-files"),
        any: !mimes.is_empty(),
    }
}

/// How this device's text goes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushWay {
    /// `clip_set`, its answer, then the paste key.
    ClipSet,
    /// An older host: `paste`, which writes, presses its own paste key and puts its old clipboard back. The key is not
    /// sent.
    Paste,
    /// An older host and a paste it does not do itself (⇧⌘V): the key as it is, as before.
    Key,
}

/// A key press, as the client gets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    /// Send this now.
    Send(Vec<u8>),
    /// Nothing now: it waits for the paste in progress, or follows a paste that was not made.
    Wait,
    /// A paste: look at this device's clipboard (after [`ClipLink::settling`] is 0), then [`ClipLink::plan`].
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Waiting,
    Sent,
    Dropped,
}

enum Item {
    Bytes(Vec<u8>),
    /// A paste key's press or release: sent if the paste is.
    Key(u16, u64, bool),
}

#[derive(Default)]
enum Answer {
    #[default]
    None,
    Waiting(u32),
    Got(u32, String),
}

/// One remote machine's clipboard link, for one connection.
pub struct ClipLink {
    pub sync: ClipSync,
    /// How the remote reads keys.
    pub keys: ClipKeys,
    /// The host takes `clip_set`.
    pub clip_set: bool,
    settling: usize,
    /// The paste key being decided.
    paste: Option<(u16, u64)>,
    /// Paste keys down, by the client's own key number (a hardware code).
    down: HashMap<u32, Fate>,
    held: VecDeque<Item>,
    answer: Answer,
    /// `paste`s sent to an older host, for their failures.
    plain: Vec<u32>,
}

impl ClipLink {
    pub fn new(sync: ClipSync, keys: ClipKeys, clip_set: bool) -> Self {
        Self {
            sync,
            keys,
            clip_set,
            settling: 0,
            paste: None,
            down: HashMap::new(),
            held: VecDeque::new(),
            answer: Answer::None,
            plain: Vec::new(),
        }
    }

    /// A paste is being decided: input waits.
    pub fn pasting(&self) -> bool {
        self.paste.is_some()
    }

    /// Input for the remote: None when it waits behind a paste.
    pub fn input(&mut self, bytes: Vec<u8>) -> Option<Vec<u8>> {
        if self.pasting() {
            self.held.push_back(Item::Bytes(bytes));
            None
        } else {
            Some(bytes)
        }
    }

    /// A key pressed for the remote; `hw`: the client's number for the physical key (repeats share it).
    pub fn key_down(&mut self, hw: u32, code: u16, mods: u64) -> Press {
        if let Some(fate) = self.down.get(&hw).copied() {
            // A held paste key repeats: it follows its first press.
            return match fate {
                Fate::Sent => self.send(p::key(code, mods, true)),
                Fate::Dropped => Press::Wait,
                Fate::Waiting => {
                    self.held.push_back(Item::Key(code, mods, true));
                    Press::Wait
                }
            };
        }
        if is_copy_chord(code, mods, self.keys) {
            self.sync.copy_key();
        } else if is_paste_chord(code, mods, self.keys) {
            self.down.insert(hw, Fate::Waiting);
            self.held.push_back(Item::Key(code, mods, true));
            if self.pasting() {
                // Another paste while one is decided: it goes the way the first one goes.
                return Press::Wait;
            }
            self.paste = Some((code, mods));
            return Press::Paste;
        }
        self.send(p::key(code, mods, true))
    }

    /// A key released; None: nothing now.
    pub fn key_up(&mut self, hw: u32, code: u16, mods: u64) -> Option<Vec<u8>> {
        match self.down.remove(&hw) {
            Some(Fate::Dropped) => None,
            Some(Fate::Waiting) => {
                self.held.push_back(Item::Key(code, mods, false));
                None
            }
            Some(Fate::Sent) | None => self.input(p::key(code, mods, false)),
        }
    }

    /// A press and its release at once (clients that send both together).
    pub fn key_tap(&mut self, hw: u32, code: u16, mods: u64) -> (Press, Option<Vec<u8>>) {
        let press = self.key_down(hw, code, mods);
        (press, self.key_up(hw, code, mods))
    }

    fn send(&mut self, bytes: Vec<u8>) -> Press {
        match self.input(bytes) {
            Some(b) => Press::Send(b),
            None => Press::Wait,
        }
    }

    /// The remote's clipboard changed. Unless ignored, [`ClipLink::settled`] must follow.
    pub fn remote_copy(&mut self, text: Option<&str>, truncated: bool) -> RemoteCopy {
        let r = self.sync.remote_copy(text, truncated);
        if r.step != RemoteCopyStep::Ignore {
            self.settling += 1;
        }
        r
    }

    pub fn settled(&mut self, ticket: u64, stamp: Stamp) {
        self.settling = self.settling.saturating_sub(1);
        self.sync.settled(ticket, stamp);
    }

    /// Remote copies still being written here: a paste waits for them.
    pub fn settling(&self) -> usize {
        self.settling
    }

    pub fn plan(&self, stamp: Stamp) -> PastePlan {
        self.sync.plan(stamp)
    }

    /// How the text of a [`PastePlan::Push`] goes there.
    pub fn push_way(&self) -> PushWay {
        let Some((code, mods)) = self.paste else {
            return PushWay::Key;
        };
        if self.clip_set {
            PushWay::ClipSet
        } else if is_plain_paste(code, mods, self.keys) {
            PushWay::Paste
        } else {
            PushWay::Key
        }
    }

    /// The paste is decided: `send`, its key goes (with what waited behind it), or not. Returns what to send, in order.
    pub fn resolve(&mut self, send: bool) -> Vec<Vec<u8>> {
        self.paste = None;
        let fate = if send { Fate::Sent } else { Fate::Dropped };
        for f in self.down.values_mut().filter(|f| **f == Fate::Waiting) {
            *f = fate;
        }
        self.held
            .drain(..)
            .filter_map(|item| match item {
                Item::Bytes(b) => Some(b),
                Item::Key(code, mods, down) => send.then(|| p::key(code, mods, down)),
            })
            .collect()
    }

    /// A `clip_set` with `seq` went; its answer is awaited.
    pub fn await_answer(&mut self, seq: u32) {
        self.answer = Answer::Waiting(seq);
    }

    /// A `paste` with `seq` went to an older host.
    pub fn plain_sent(&mut self, seq: u32) {
        self.plain.push(seq);
        if self.plain.len() > 16 {
            self.plain.remove(0);
        }
    }

    /// The host answered `seq`. Some: a failed `paste` of ours, for the person.
    pub fn answered(&mut self, seq: u32, error: &str) -> Option<String> {
        if matches!(self.answer, Answer::Waiting(s) if s == seq) {
            self.answer = Answer::Got(seq, error.to_owned());
            return None;
        }
        let i = self.plain.iter().position(|s| *s == seq)?;
        self.plain.remove(i);
        (!error.is_empty()).then(|| paste_failed_why(error))
    }

    /// The answer to `seq` once it came: Ok, or the host's reason.
    pub fn take_answer(&mut self, seq: u32) -> Option<Result<(), String>> {
        match std::mem::take(&mut self.answer) {
            Answer::Got(s, e) if s == seq => Some(if e.is_empty() { Ok(()) } else { Err(e) }),
            other => {
                self.answer = other;
                None
            }
        }
    }

    /// No answer in time.
    pub fn give_up(&mut self, seq: u32) {
        if matches!(self.answer, Answer::Waiting(s) | Answer::Got(s, _) if s == seq) {
            self.answer = Answer::None;
        }
    }
}

/// `clip_set` (type 45): `paste`'s body, so it is prepared the same way (text from 60000 bytes is uploaded first).
/// Call off the UI thread.
pub fn prepare_clip_set(address: &p::Address, seq: u32, text: &str) -> anyhow::Result<Vec<u8>> {
    Ok(retype_clip_set(crate::text::prepare_paste(
        address, seq, text,
    )?))
}

fn retype_clip_set(mut paste: Vec<u8>) -> Vec<u8> {
    debug_assert_eq!(paste.first(), Some(&20));
    paste[0] = 45;
    paste
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip_sync::{CLIP_COMMAND, CLIP_SHIFT, PASTE_SECRET_WHY};
    use std::{cell::Cell, rc::Rc};

    const CMD: u64 = CLIP_COMMAND;
    const V: u16 = 9;
    const C: u16 = 8;
    const A: u16 = 0;

    fn link(clip_set: bool) -> (Rc<Cell<i64>>, ClipLink) {
        let now = Rc::new(Cell::new(0));
        let clock = now.clone();
        let mut l = ClipLink::new(
            ClipSync::with_clock(move || clock.get()),
            ClipKeys::Mac,
            clip_set,
        );
        l.sync.set_active(true);
        now.set(1000);
        (now, l)
    }

    fn down(code: u16, mods: u64) -> Vec<u8> {
        p::key(code, mods, true)
    }
    fn up(code: u16, mods: u64) -> Vec<u8> {
        p::key(code, mods, false)
    }

    #[test]
    fn plain_keys_go_at_once() {
        let (_, mut l) = link(true);
        assert_eq!(l.key_down(1, A, 0), Press::Send(down(A, 0)));
        assert_eq!(l.key_up(1, A, 0), Some(up(A, 0)));
        assert!(!l.pasting());
    }

    #[test]
    fn a_copy_key_goes_and_is_noted() {
        let (now, mut l) = link(true);
        assert_eq!(l.key_down(1, C, CMD), Press::Send(down(C, CMD)));
        now.set(1300);
        // Its change has not come yet: a paste now is that copy's.
        assert_eq!(l.key_down(2, V, CMD), Press::Paste);
        assert_eq!(l.plan(Some(1)), PastePlan::Key);
    }

    #[test]
    fn input_after_a_paste_key_waits_for_it_in_order_and_the_key_and_its_release_go_first() {
        let (_, mut l) = link(true);
        assert_eq!(l.key_down(7, V, CMD), Press::Paste);
        assert!(l.pasting());
        assert_eq!(l.key_down(1, A, 0), Press::Wait);
        assert_eq!(l.input(p::scroll(1, 0., 0., 0., 1.)), None);
        assert_eq!(l.key_up(7, V, CMD), None);
        assert_eq!(l.key_up(1, A, 0), None);
        assert_eq!(
            l.resolve(true),
            vec![
                down(V, CMD),
                down(A, 0),
                p::scroll(1, 0., 0., 0., 1.),
                up(V, CMD),
                up(A, 0)
            ]
        );
        assert!(!l.pasting());
        assert_eq!(l.key_down(1, A, 0), Press::Send(down(A, 0)));
    }

    #[test]
    fn a_refused_paste_drops_its_key_its_release_and_its_repeats_but_not_the_rest() {
        let (_, mut l) = link(true);
        assert_eq!(l.key_down(7, V, CMD), Press::Paste);
        assert_eq!(l.key_down(1, A, 0), Press::Wait);
        assert_eq!(l.resolve(false), vec![down(A, 0)]);
        // Held down: repeats follow the first press, so nothing; nor its release.
        assert_eq!(l.key_down(7, V, CMD), Press::Wait);
        assert_eq!(l.key_up(7, V, CMD), None);
        // The next press is a new paste.
        assert_eq!(l.key_down(7, V, CMD), Press::Paste);
    }

    #[test]
    fn a_sent_paste_key_repeats_and_releases_as_usual() {
        let (_, mut l) = link(true);
        assert_eq!(l.key_down(7, V, CMD), Press::Paste);
        assert_eq!(l.resolve(true), vec![down(V, CMD)]);
        assert_eq!(l.key_down(7, V, CMD), Press::Send(down(V, CMD)));
        assert_eq!(l.key_up(7, V, CMD), Some(up(V, CMD)));
    }

    #[test]
    fn a_second_paste_while_the_first_is_decided_goes_its_way() {
        let (_, mut l) = link(true);
        assert_eq!(l.key_tap(7, V, CMD), (Press::Paste, None));
        assert_eq!(l.key_tap(7, V, CMD), (Press::Wait, None));
        assert_eq!(
            l.resolve(true),
            vec![down(V, CMD), up(V, CMD), down(V, CMD), up(V, CMD)]
        );
        assert_eq!(l.key_tap(7, V, CMD), (Press::Paste, None));
        assert_eq!(l.key_tap(7, V, CMD), (Press::Wait, None));
        assert_eq!(l.resolve(false), Vec::<Vec<u8>>::new());
    }

    #[test]
    fn this_devices_text_goes_by_clip_set_when_the_host_takes_it() {
        let (_, mut l) = link(true);
        l.key_down(7, V, CMD | CLIP_SHIFT);
        assert_eq!(l.push_way(), PushWay::ClipSet);
    }

    #[test]
    fn an_older_host_pastes_plain_paste_itself_and_takes_other_pastes_as_keys() {
        let (_, mut l) = link(false);
        l.key_down(7, V, CMD);
        assert_eq!(l.push_way(), PushWay::Paste);
        l.resolve(false);
        l.key_up(7, V, CMD);
        l.key_down(7, V, CMD | CLIP_SHIFT);
        assert_eq!(l.push_way(), PushWay::Key);
    }

    #[test]
    fn a_paste_waits_while_a_remote_copy_is_being_written_here() {
        let (_, mut l) = link(true);
        let a = l.remote_copy(Some("A"), false);
        assert_eq!(a.step, RemoteCopyStep::Write);
        let b = l.remote_copy(None, false);
        assert_eq!(l.settling(), 2);
        l.settled(a.ticket, Some(1));
        l.settled(b.ticket, Some(2));
        assert_eq!(l.settling(), 0);
        assert_eq!(l.plan(Some(2)), PastePlan::Key);
        l.sync.set_active(false);
        // Not the person's: nothing to settle.
        assert_eq!(l.remote_copy(Some("P"), false).step, RemoteCopyStep::Ignore);
        assert_eq!(l.settling(), 0);
    }

    #[test]
    fn the_clip_set_answer_is_matched_by_seq_and_a_failed_plain_paste_is_told() {
        let (_, mut l) = link(true);
        l.await_answer(5);
        assert_eq!(l.take_answer(5), None);
        assert_eq!(l.answered(4, ""), None);
        assert_eq!(l.answered(5, "boom"), None);
        assert_eq!(l.take_answer(4), None);
        assert_eq!(l.take_answer(5), Some(Err("boom".into())));
        l.await_answer(6);
        l.give_up(6);
        assert_eq!(l.answered(6, ""), None);
        assert_eq!(l.take_answer(6), None);
        l.plain_sent(9);
        assert_eq!(
            l.answered(9, "没有权限"),
            Some("粘贴没成功：没有权限".into())
        );
        l.plain_sent(10);
        assert_eq!(l.answered(10, ""), None);
        assert_eq!(l.answered(10, "late"), None, "answered once");
    }

    #[test]
    fn a_local_password_is_seen_by_its_kind() {
        let mimes = |m: &[&str]| m.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let k = local_kinds(&mimes(&["text/plain;charset=utf-8", CONCEALED_MIME]));
        assert!(k.concealed && !k.files && k.any);
        let (_, l) = link(true);
        assert_eq!(
            l.sync.with_local(Some("pw"), k.any, k.concealed),
            PastePlan::Refuse(PASTE_SECRET_WHY)
        );
        assert!(local_kinds(&mimes(&["text/uri-list", "text/plain"])).files);
        assert!(!local_kinds(&[]).any);
    }

    #[test]
    fn the_local_stamp_follows_the_text_or_else_the_kinds() {
        let m = |m: &[&str]| m.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let png = m(&["image/png", "image/bmp"]);
        assert_eq!(local_stamp(&png, Some("a")), local_stamp(&[], Some("a")));
        assert_ne!(local_stamp(&png, Some("a")), local_stamp(&png, Some("b")));
        assert_eq!(
            local_stamp(&png, None),
            local_stamp(&m(&["image/bmp", "image/png", "image/png"]), None)
        );
        assert_ne!(
            local_stamp(&png, None),
            local_stamp(&m(&["text/uri-list"]), None)
        );
        assert_ne!(local_stamp(&[], None), local_stamp(&[], Some("")));
    }

    #[test]
    fn clip_set_is_pastes_body_under_type_45() {
        let paste = p::packet(
            20,
            [7u32.to_le_bytes().to_vec(), vec![0, 1, 0, b'a']].concat(),
        );
        assert_eq!(
            retype_clip_set(paste),
            p::packet(
                45,
                [7u32.to_le_bytes().to_vec(), vec![0, 1, 0, b'a']].concat()
            )
        );
    }

    #[test]
    fn the_failure_text_names_the_reason() {
        assert_eq!(paste_failed_why("超时"), "粘贴没成功：超时");
    }
}
