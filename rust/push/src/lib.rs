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
/// The longest \`r\`, as the gateway takes it.
pub const R_MAX: usize = 256;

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
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Need {
    pub term: String,
    pub seq: u64,
}

#[derive(Default, Debug)]
struct Told {
    at: u64,
    needs: HashSet<Need>,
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

    /// The pushes due at \`now\`, one at most per phone; each is then taken as sent.
    pub fn due(&mut self, phones: &[Phone], here: Here, now: u64) -> Vec<Due> {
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
                continue;
            };
            if p.watching {
                // The app shows it: seen.
                told.needs.extend(ready.into_iter().map(|(_, n)| n));
                continue;
            }
            if here.busy || p.quiet.is_some_and(|q| in_quiet(&q, p.tz, now)) || (told.at > 0 && now < told.at + GAP) {
                continue;
            }
            let n = ready.len().min(99) as u32;
            told.needs.extend(ready.into_iter().map(|(_, n)| n));
            told.at = now;
            out.push(Due { fp: p.fp.clone(), n, first: newest });
        }
        out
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

    #[test]
    fn a_collapse_id_is_random_and_plain() {
        let (a, b) = (new_c(), new_c());
        assert_ne!(a, b);
        assert!(a.len() <= 64 && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }
}
