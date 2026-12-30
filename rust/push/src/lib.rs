//! Phone push, the pure part (push spec §6–§8): who is due a push and when, the sealed card reference \`r\`
//! that only the phone opens, the quiet hours, and \`push.json\` (each phone's registration on a computer).
//! Used by \`rapp-service\` (it sends through the gateway) and by the hub (Android's own background alerts).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A need is pushed once it has waited this long (seconds, spec §7 【我定的】).
pub const DELAY: u64 = 30;
/// At most one push per phone this often (seconds).
pub const GAP: u64 = 120;
/// Someone touched this computer this recently: they are at it (seconds).
pub const AWAY: u64 = 120;
/// A failed push is tried again after these waits (seconds), then given up.
pub const RETRY: [u64; 3] = [60, 300, 900];
/// The longest \`r\`, as the gateway takes it.
pub const R_MAX: usize = 256;
/// The kind `k` of the security check's push (security patrol spec §6.2): the gateway says 「安全巡检：有 n 件要你看」.
pub const KIND_SEC: &str = "sec";

/// Where the card is: what the phone opens a tapped push to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ref {
    #[serde(rename = "d")]
    pub device: String,
    #[serde(rename = "t")]
    pub term: String,
    #[serde(rename = "s")]
    pub seq: u64,
}

const B64: data_encoding::Encoding = data_encoding::BASE64URL_NOPAD;

/// A fresh phone key: 32 random bytes, base64url.
pub fn new_key() -> String {
    B64.encode(&rand::random::<[u8; 32]>())
}

/// The 32 bytes of a key \`new_key\` made; None for anything else.
pub fn key_of(s: &str) -> Option<[u8; 32]> {
    B64.decode(s.as_bytes()).ok()?.try_into().ok()
}

/// A fresh collapse id: random, so it says nothing about the computer or the phone.
pub fn new_c() -> String {
    data_encoding::HEXLOWER.encode(&rand::random::<[u8; 12]>())
}

fn aead(key: &[u8; 32]) -> ring::aead::LessSafeKey {
    ring::aead::LessSafeKey::new(ring::aead::UnboundKey::new(&ring::aead::AES_256_GCM, key).expect("32 bytes"))
}

/// \`r\`: base64url(nonce ‖ AES-256-GCM of the ref's JSON). Only the phone holding \`key\` opens it.
pub fn seal(key: &[u8; 32], r: &Ref) -> String {
    let nonce: [u8; 12] = rand::random();
    let mut buf = serde_json::to_vec(r).expect("a ref is JSON");
    aead(key)
        .seal_in_place_append_tag(ring::aead::Nonce::assume_unique_for_key(nonce), ring::aead::Aad::empty(), &mut buf)
        .expect("seal");
    let mut out = nonce.to_vec();
    out.extend(buf);
    B64.encode(&out)
}

/// The ref in \`r\`; None when it was not sealed with \`key\` or is not one.
pub fn open(key: &[u8; 32], r: &str) -> Option<Ref> {
    let raw = B64.decode(r.as_bytes()).ok()?;
    if raw.len() < 12 + 16 {
        return None;
    }
    let (nonce, rest) = raw.split_at(12);
    let mut buf = rest.to_vec();
    let nonce = ring::aead::Nonce::try_assume_unique_for_key(nonce).ok()?;
    let plain = aead(key).open_in_place(nonce, ring::aead::Aad::empty(), &mut buf).ok()?;
    serde_json::from_slice(plain).ok()
}

/// Quiet hours, minutes of the phone's day: \`from\` up to (not including) \`to\`; past midnight when \`to < from\`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quiet {
    pub from: u16,
    pub to: u16,
}

/// Whether \`now\` (unix seconds) falls in \`q\` for a phone \`tz\` minutes east of UTC.
pub fn in_quiet(q: &Quiet, tz: i32, now: u64) -> bool {
    let day = 24 * 60;
    let m = ((now / 60) as i64 + tz as i64).rem_euclid(day) as u16;
    let (from, to) = (q.from % day as u16, q.to % day as u16);
    match from.cmp(&to) {
        std::cmp::Ordering::Equal => false,
        std::cmp::Ordering::Less => (from..to).contains(&m),
        std::cmp::Ordering::Greater => m >= from || m < to,
    }
}

/// One phone as the tracker sees it right now.
#[derive(Clone, Debug, Default)]
pub struct Phone {
    pub fp: String,
    pub quiet: Option<Quiet>,
    pub tz: i32,
    /// Sessions the person muted in 「需要你」.
    pub muted: Vec<String>,
    /// The app is open on it, watching this computer.
    pub watching: bool,
}

/// This computer right now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Here {
    /// Someone touched its keyboard or mouse within [\`AWAY\`].
    pub busy: bool,
}

/// A push to send now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub fp: String,
    /// How many needs wait for this phone (1–99).
    pub n: u32,
    /// The newest of them: where a tap goes.
    pub first: Need,
    /// All of them: told once it is sent.
    pub needs: Vec<Need>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Need {
    pub term: String,
    pub seq: u64,
}

#[derive(Default, Debug)]
struct Told {
    /// The last push that went.
    at: u64,
    needs: HashSet<Need>,
    /// Failed pushes in a row, and when the next try may go.
    tries: u8,
    retry: u64,
}

/// Follows one computer's session lists and says who is due a push (spec §7).
#[derive(Default, Debug)]
pub struct Tracker {
    /// Each waiting need and when this tracker first saw it.
    waiting: HashMap<String, (u64, u64)>,
    told: HashMap<String, Told>,
}

impl Tracker {
    /// A session list of the terminal worker (\`{"terms":[…]}\`) at \`now\`.
    pub fn feed(&mut self, list: &Value, now: u64) {
        let mut next = HashMap::new();
        for r in list["terms"].as_array().into_iter().flatten() {
            if r["dead"].as_bool().unwrap_or(false) {
                continue;
            }
            let (Some(id), Some(ps)) = (r["id"].as_str(), r["ps"].as_object()) else { continue };
            if ps.get("state").and_then(Value::as_str) != Some("blocked") {
                continue;
            }
            let seq = ps.get("asked").and_then(Value::as_u64).or_else(|| ps.get("seq")?.as_u64()).unwrap_or(0);
            let since = match self.waiting.get(id) {
                Some(&(s, at)) if s == seq => at,
                _ => now,
            };
            next.insert(id.to_string(), (seq, since));
        }
        self.waiting = next;
        let live: HashSet<Need> = self.needs().collect();
        for t in self.told.values_mut() {
            t.needs.retain(|n| live.contains(n));
        }
    }

    fn needs(&self) -> impl Iterator<Item = Need> + '_ {
        self.waiting.iter().map(|(t, &(seq, _))| Need { term: t.clone(), seq })
    }

    /// Whether anything waits at all (nothing to look at otherwise).
    pub fn any(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The pushes due at \`now\`, one at most per phone; each is then taken as sent (a local alert cannot fail).
    pub fn due(&mut self, phones: &[Phone], here: Here, now: u64) -> Vec<Due> {
        let out = self.pending(phones, here, now);
        for d in &out {
            self.sent(d, now);
        }
        out
    }

    /// The pushes due at \`now\`, one at most per phone; none is taken as sent until [\`Tracker::sent\`].
    /// A failed one waits for its retry here, and goes only if it is still due then.
    pub fn pending(&mut self, phones: &[Phone], here: Here, now: u64) -> Vec<Due> {
        let mut out = vec![];
        for p in phones {
            let mut ready: Vec<(u64, Need)> = self
                .waiting
                .iter()
                .filter(|(t, &(_, since))| now >= since + DELAY && !p.muted.contains(t))
                .map(|(t, &(seq, since))| (since, Need { term: t.clone(), seq }))
                .collect();
            ready.sort_by(|a, b| (a.0, &a.1.term).cmp(&(b.0, &b.1.term)));
            let told = self.told.entry(p.fp.clone()).or_default();
            let Some(newest) = ready.iter().rev().find(|(_, n)| !told.needs.contains(n)).map(|(_, n)| n.clone()) else {
                // Nothing left to tell: a retry is dropped.
                told.tries = 0;
                continue;
            };
            if p.watching {
                // The app shows it: seen.
                told.needs.extend(ready.into_iter().map(|(_, n)| n));
                told.tries = 0;
                continue;
            }
            if (told.tries > 0 && now < told.retry)
                || here.busy
                || p.quiet.is_some_and(|q| in_quiet(&q, p.tz, now))
                || (told.at > 0 && now < told.at + GAP)
            {
                continue;
            }
            let n = ready.len().min(99) as u32;
            out.push(Due { fp: p.fp.clone(), n, first: newest, needs: ready.into_iter().map(|(_, n)| n).collect() });
        }
        out
    }

    /// \`due\` reached the phone: its needs are told.
    pub fn sent(&mut self, due: &Due, now: u64) {
        let told = self.told.entry(due.fp.clone()).or_default();
        told.needs.extend(due.needs.iter().cloned());
        told.at = now;
        told.tries = 0;
    }

    /// \`due\` did not go: when it is tried again, or None once [\`RETRY\`] is used up (its needs are then given up).
    pub fn failed(&mut self, due: &Due, now: u64) -> Option<u64> {
        let told = self.told.entry(due.fp.clone()).or_default();
        match RETRY.get(told.tries as usize) {
            Some(wait) => {
                told.tries += 1;
                told.retry = now + wait;
                Some(told.retry)
            }
            None => {
                told.needs.extend(due.needs.iter().cloned());
                told.tries = 0;
                None
            }
        }
    }
}

/// One phone's registration on this computer (\`push_reg\`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reg {
    /// The phone's certificate fingerprint.
    pub fp: String,
    /// The gateway's ticket: this computer never sees the phone's device token.
    pub ticket: String,
    /// The phone's key for \`r\`.
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet: Option<Quiet>,
    #[serde(default)]
    pub tz: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted: Vec<String>,
    /// This computer's collapse id for the phone.
    pub c: String,
    /// When it was registered (unix seconds).
    pub at: u64,
}

impl Reg {
    /// Whether the phone's quiet hours hold at `now`.
    pub fn quiet_now(&self, now: u64) -> bool {
        self.quiet.is_some_and(|q| in_quiet(&q, self.tz, now))
    }

    /// The collapse id of the security check's push: its own, so it neither takes the place of a push about sessions
    /// that wait nor is taken by one.
    pub fn sec_c(&self) -> String {
        format!("{}-sec", self.c)
    }
}

/// \`push.json\`: every phone registered here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regs {
    #[serde(default)]
    pub phones: Vec<Reg>,
}

impl Regs {
    /// The file, or none: a missing file is empty; one that does not parse is moved to \`.bad\` and is empty.
    pub fn load(path: &Path) -> Regs {
        let Ok(text) = std::fs::read(path) else { return Regs::default() };
        match serde_json::from_slice(&text) {
            Ok(r) => r,
            Err(_) => {
                let mut bad = path.as_os_str().to_owned();
                bad.push(".bad");
                let _ = std::fs::rename(path, bad);
                Regs::default()
            }
        }
    }

    /// Written whole (0600, through a temporary file).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        let body = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        {
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
            use std::io::Write;
            let mut f = o.open(&tmp)?;
            f.write_all(&body)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)
    }

    /// In place of the phone's earlier one.
    pub fn put(&mut self, reg: Reg) {
        match self.phones.iter_mut().find(|r| r.fp == reg.fp) {
            Some(r) => *r = reg,
            None => self.phones.push(reg),
        }
    }

    /// Whether there was one.
    pub fn remove(&mut self, fp: &str) -> bool {
        let n = self.phones.len();
        self.phones.retain(|r| r.fp != fp);
        self.phones.len() != n
    }

    pub fn get(&self, fp: &str) -> Option<&Reg> {
        self.phones.iter().find(|r| r.fp == fp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEY: [u8; 32] = [7; 32];

    fn list(rows: Vec<Value>) -> Value {
        json!({"terms": rows})
    }
    fn blocked(id: &str, seq: u64) -> Value {
        json!({"id": id, "dead": false, "ps": {"state": "blocked", "seq": seq, "since": 1}})
    }
    fn idle(id: &str) -> Value {
        json!({"id": id, "dead": false, "ps": {"state": "idle", "seq": 0}})
    }
    fn phone(fp: &str) -> Phone {
        Phone { fp: fp.into(), quiet: None, tz: 0, muted: vec![], watching: false }
    }
    fn tracker_with(rows: Vec<Value>, at: u64) -> Tracker {
        let mut t = Tracker::default();
        t.feed(&list(rows), at);
        t
    }

    #[test]
    fn a_ref_opens_with_its_key_only() {
        let r = Ref { device: "123456789".into(), term: "t-abc".into(), seq: 4 };
        let s = seal(&KEY, &r);
        assert!(s.len() <= R_MAX, "{}", s.len());
        assert_eq!(open(&KEY, &s), Some(r.clone()));
        assert_eq!(open(&[8; 32], &s), None);
        assert_eq!(open(&KEY, "not base64 !"), None);
        // Two seals of one ref differ (a fresh nonce each time).
        assert_ne!(seal(&KEY, &r), s);
    }

    #[test]
    fn a_key_is_32_bytes_of_base64url() {
        let k = new_key();
        assert_eq!(key_of(&k).map(|b| b.len()), Some(32));
        assert_eq!(key_of("short"), None);
        assert_eq!(key_of(&data_encoding::BASE64URL_NOPAD.encode(&[1; 31])), None);
    }

    #[test]
    fn a_sec_push_has_its_own_collapse_id_and_keeps_quiet_hours() {
        let reg = Reg { fp: "f".into(), ticket: "t".into(), key: new_key(), quiet: Some(Quiet { from: 23 * 60, to: 8 * 60 }), tz: 480, muted: vec![], c: new_c(), at: 1 };
        assert_eq!(reg.sec_c(), format!("{}-sec", reg.c));
        assert!(reg.sec_c().len() <= 64);
        // UTC+8: 16:00 UTC is midnight there; 04:00 UTC is noon.
        assert!(reg.quiet_now(16 * 3600));
        assert!(!reg.quiet_now(4 * 3600));
        assert!(!Reg { quiet: None, ..reg }.quiet_now(16 * 3600));
        assert_eq!(KIND_SEC, "sec");
    }

    #[test]
    fn quiet_hours_cross_midnight() {
        let q = Quiet { from: 23 * 60, to: 8 * 60 };
        let at = |h: u64, m: u64| h * 3600 + m * 60;
        assert!(in_quiet(&q, 0, at(23, 30)));
        assert!(in_quiet(&q, 0, at(2, 0)));
        assert!(!in_quiet(&q, 0, at(8, 0)));
        assert!(!in_quiet(&q, 0, at(12, 0)));
        // UTC+8: 16:00 UTC is midnight there.
        assert!(in_quiet(&q, 480, at(16, 0)));
        assert!(!in_quiet(&q, 480, at(4, 0)));
        let day = Quiet { from: 9 * 60, to: 17 * 60 };
        assert!(in_quiet(&day, 0, at(10, 0)) && !in_quiet(&day, 0, at(18, 0)));
        assert!(!in_quiet(&Quiet { from: 60, to: 60 }, 0, at(1, 0)), "an empty window is never quiet");
    }

    #[test]
    fn nothing_before_30_seconds() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        assert!(t.due(&[phone("p")], Here::default(), 100 + DELAY - 1).is_empty());
        let d = t.due(&[phone("p")], Here::default(), 100 + DELAY);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].fp.as_str(), d[0].n, d[0].first.term.as_str(), d[0].first.seq), ("p", 1, "t1", 1));
    }

    #[test]
    fn answered_in_time_is_never_pushed() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        t.feed(&list(vec![idle("t1")]), 110);
        assert!(t.due(&[phone("p")], Here::default(), 200).is_empty());
    }

    #[test]
    fn one_push_per_need() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        assert_eq!(t.due(&[phone("p")], Here::default(), 140).len(), 1);
        assert!(t.due(&[phone("p")], Here::default(), 1000).is_empty());
    }

    #[test]
    fn a_new_question_is_a_new_need() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        assert_eq!(t.due(&[phone("p")], Here::default(), 140).len(), 1);
        t.feed(&list(vec![blocked("t1", 2)]), 300);
        assert!(t.due(&[phone("p")], Here::default(), 300 + DELAY - 1).is_empty());
        assert_eq!(t.due(&[phone("p")], Here::default(), 300 + DELAY)[0].first.seq, 2);
    }

    #[test]
    fn at_most_one_every_two_minutes_with_the_count() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        assert_eq!(t.due(&[phone("p")], Here::default(), 130)[0].n, 1);
        t.feed(&list(vec![blocked("t1", 1), blocked("t2", 1)]), 140);
        // t2 is due at 170, but the last push was at 130.
        assert!(t.due(&[phone("p")], Here::default(), 170).is_empty());
        let d = t.due(&[phone("p")], Here::default(), 130 + GAP);
        assert_eq!((d[0].n, d[0].first.term.as_str()), (2, "t2"));
    }

    #[test]
    fn muted_sessions_are_left_out() {
        let mut t = tracker_with(vec![blocked("t1", 1), blocked("t2", 1)], 100);
        let mut p = phone("p");
        p.muted = vec!["t1".into()];
        let d = t.due(&[p.clone()], Here::default(), 200);
        assert_eq!((d[0].n, d[0].first.term.as_str()), (1, "t2"));
        p.muted.push("t2".into());
        let mut t = tracker_with(vec![blocked("t1", 1), blocked("t2", 1)], 100);
        assert!(t.due(&[p], Here::default(), 200).is_empty());
    }

    #[test]
    fn a_watching_phone_has_seen_it() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let mut p = phone("p");
        p.watching = true;
        assert!(t.due(&[p], Here::default(), 200).is_empty());
        // Gone to the background: it was seen, so no push.
        assert!(t.due(&[phone("p")], Here::default(), 300).is_empty());
    }

    #[test]
    fn someone_at_this_computer_holds_it_until_they_leave() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        assert!(t.due(&[phone("p")], Here { busy: true }, 200).is_empty());
        assert_eq!(t.due(&[phone("p")], Here { busy: false }, 400).len(), 1);
    }

    #[test]
    fn quiet_hours_hold_it() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let mut p = phone("p");
        p.quiet = Some(Quiet { from: 0, to: 24 * 60 - 1 });
        assert!(t.due(&[p], Here::default(), 200).is_empty());
        assert_eq!(t.due(&[phone("p")], Here::default(), 300).len(), 1);
    }

    #[test]
    fn each_phone_on_its_own() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let mut a = phone("a");
        a.watching = true;
        let d = t.due(&[a, phone("b")], Here::default(), 200);
        assert_eq!(d.iter().map(|d| d.fp.as_str()).collect::<Vec<_>>(), vec!["b"]);
    }

    #[test]
    fn dead_and_stateless_rows_are_no_need() {
        let mut t = tracker_with(
            vec![json!({"id":"t1","dead":true,"ps":{"state":"blocked","seq":1}}), json!({"id":"t2","dead":false})],
            100,
        );
        assert!(t.due(&[phone("p")], Here::default(), 500).is_empty());
    }

    #[test]
    fn asked_is_the_question_when_there() {
        let mut t = Tracker::default();
        t.feed(&list(vec![json!({"id":"t1","dead":false,"ps":{"state":"blocked","seq":9,"asked":3}})]), 100);
        assert_eq!(t.due(&[phone("p")], Here::default(), 200)[0].first.seq, 3);
    }

    #[test]
    fn regs_round_trip_and_a_bad_file_is_moved_away() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("push.json");
        assert_eq!(Regs::load(&path), Regs::default());
        let mut regs = Regs::default();
        let reg = Reg { fp: "f1".into(), ticket: "tk".into(), key: new_key(), quiet: None, tz: 480, muted: vec![], c: new_c(), at: 5 };
        regs.put(reg.clone());
        regs.put(Reg { ticket: "tk2".into(), ..reg.clone() });
        assert_eq!(regs.phones.len(), 1, "one entry per phone");
        regs.save(&path).unwrap();
        assert_eq!(Regs::load(&path).phones[0].ticket, "tk2");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(regs.remove("f1"));
        assert!(!regs.remove("f1"));
        std::fs::write(&path, "{nope").unwrap();
        assert_eq!(Regs::load(&path), Regs::default());
        assert!(dir.path().join("push.json.bad").exists());
    }

    fn sent_all(t: &mut Tracker, phones: &[Phone], now: u64) -> Vec<Due> {
        let d = t.pending(phones, Here::default(), now);
        for x in &d {
            t.sent(x, now);
        }
        d
    }

    #[test]
    fn a_push_counts_only_once_it_was_sent() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let d = t.pending(&[phone("p")], Here::default(), 130);
        assert_eq!(d.len(), 1);
        // Not taken as sent yet: still due.
        assert_eq!(t.pending(&[phone("p")], Here::default(), 135), d);
        t.sent(&d[0], 135);
        assert!(t.pending(&[phone("p")], Here::default(), 1000).is_empty());
        assert!(sent_all(&mut t, &[phone("p")], 2000).is_empty());
    }

    #[test]
    fn a_failed_push_is_tried_again_after_1_5_and_15_minutes() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let d = t.pending(&[phone("p")], Here::default(), 130);
        assert_eq!(t.failed(&d[0], 130), Some(130 + RETRY[0]));
        assert!(t.pending(&[phone("p")], Here::default(), 130 + RETRY[0] - 1).is_empty());
        let d = t.pending(&[phone("p")], Here::default(), 190);
        assert_eq!(d.len(), 1, "first retry at 1 minute");
        assert_eq!(t.failed(&d[0], 190), Some(190 + RETRY[1]));
        assert!(t.pending(&[phone("p")], Here::default(), 190 + RETRY[1] - 1).is_empty());
        let d = t.pending(&[phone("p")], Here::default(), 490);
        assert_eq!(d.len(), 1, "second retry at 5 minutes");
        assert_eq!(t.failed(&d[0], 490), Some(490 + RETRY[2]));
        assert!(t.pending(&[phone("p")], Here::default(), 490 + RETRY[2] - 1).is_empty());
        let d = t.pending(&[phone("p")], Here::default(), 1390);
        assert_eq!(d.len(), 1, "third retry at 15 minutes");
        // It goes through this time: done, and a later need is pushed as usual.
        t.sent(&d[0], 1390);
        assert!(t.pending(&[phone("p")], Here::default(), 5000).is_empty());
        t.feed(&list(vec![blocked("t1", 2)]), 6000);
        assert_eq!(t.pending(&[phone("p")], Here::default(), 6000 + DELAY).len(), 1);
    }

    #[test]
    fn after_the_third_retry_fails_it_gives_up() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let mut now = 130;
        for (i, wait) in RETRY.iter().enumerate() {
            let d = t.pending(&[phone("p")], Here::default(), now);
            assert_eq!(d.len(), 1, "try {i}");
            assert_eq!(t.failed(&d[0], now), Some(now + wait));
            now += wait;
        }
        let d = t.pending(&[phone("p")], Here::default(), now);
        assert_eq!(d.len(), 1, "the third retry");
        assert_eq!(t.failed(&d[0], now), None, "given up");
        assert!(t.pending(&[phone("p")], Here::default(), now + 100_000).is_empty());
        // A new question starts over.
        t.feed(&list(vec![blocked("t1", 2)]), now + 10);
        let d = t.pending(&[phone("p")], Here::default(), now + 10 + DELAY);
        assert_eq!(t.failed(&d[0], now + 10 + DELAY), Some(now + 10 + DELAY + RETRY[0]));
    }

    #[test]
    fn a_retry_that_is_no_longer_needed_is_not_sent() {
        // Answered meanwhile.
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let d = t.pending(&[phone("p")], Here::default(), 130);
        t.failed(&d[0], 130);
        t.feed(&list(vec![idle("t1")]), 150);
        assert!(t.pending(&[phone("p")], Here::default(), 190).is_empty());
        assert!(t.pending(&[phone("p")], Here::default(), 5000).is_empty());
        // The phone opened the app meanwhile: seen.
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let d = t.pending(&[phone("p")], Here::default(), 130);
        t.failed(&d[0], 130);
        let mut w = phone("p");
        w.watching = true;
        assert!(t.pending(&[w], Here::default(), 190).is_empty());
        assert!(t.pending(&[phone("p")], Here::default(), 5000).is_empty());
        // Someone came to this computer: held, like a first push.
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        let d = t.pending(&[phone("p")], Here::default(), 130);
        t.failed(&d[0], 130);
        assert!(t.pending(&[phone("p")], Here { busy: true }, 190).is_empty());
        assert_eq!(t.pending(&[phone("p")], Here::default(), 400).len(), 1);
    }

    #[test]
    fn a_failed_push_keeps_the_gap_from_the_last_one_sent() {
        let mut t = tracker_with(vec![blocked("t1", 1)], 100);
        assert_eq!(sent_all(&mut t, &[phone("p")], 130).len(), 1);
        t.feed(&list(vec![blocked("t1", 1), blocked("t2", 1)]), 300);
        let d = t.pending(&[phone("p")], Here::default(), 330);
        assert_eq!(d.len(), 1);
        t.failed(&d[0], 330);
        // The retry is not held by a gap from the push that failed.
        let d = t.pending(&[phone("p")], Here::default(), 330 + RETRY[0]);
        assert_eq!((d.len(), d[0].first.term.as_str()), (1, "t2"));
    }

    #[test]
    fn a_collapse_id_is_random_and_plain() {
        let (a, b) = (new_c(), new_c());
        assert_ne!(a, b);
        assert!(a.len() <= 64 && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }
}
