//! Takes the secrets that can be told by their looks out of what goes into a timeline: words with a well-known prefix, what
//! follows `Authorization:` and `Bearer`, and the user and password in a URL. They are looked for in the [flows](flow) of the
//! text, so a secret may be broken over rows.
//!
//! It is the best that can be done without knowing the secrets, and it rather takes a word too much than leaves a secret. (Of
//! commands that are not kept it is known how they look: [`unkept`].) What it does not find:
//! - the rest of a secret whose beginning is gone: scrolled off the alternate screen, which has no scrollback, or erased;
//! - a last piece of fewer than 8 characters when the row before is not full, or has other text to its right;
//! - a piece of fewer than 8 characters alone in its row, and what follows it, when the row before is not full and the program
//!   broke the secret there behind a `_` or `+`, not a `-` or `.`;
//! - pieces that do not begin in the same pane or column, or have other marks before them than `+`, `-`, `>` and line numbers,
//!   such as a `#` in each row;
//! - a secret that is broken inside its prefix, when the mark before the rest has no blank behind it, as in a diff of git;
//! - the rest of a URL's password when a row ends behind a `:` and up to 5 digits, which is a port, or behind an `@` in it;
//! - a URL's password whose `@` is below the screen;
//! - a kind of `Authorization` other than `Basic`, `Bearer` and `Token` that is itself broken beside other text.

mod flow;
pub mod unkept;

use super::saved::SECRET_PREFIXES;
use flow::{edge, flows, key_char, Flow, Joint};

const MASK: &str = "‹密钥›";
/// A word that begins like a secret and is shorter than this is none.
const MIN_LEN: usize = 12;
/// A `name=value` whose name has one of these in it, in capitals or not, has a secret for its value ([`outward`]).
const SECRET_NAMES: [&str; 10] = ["key", "token", "secret", "password", "passwd", "pwd", "auth", "credential", "cookie", "session"];
/// A run of so many printable ASCII characters or more, with both letters and digits in it, is taken for a secret ([`outward`]).
const LONG_RUN: usize = 32;

/// `s`, a text that was sent, with every secret replaced.
pub fn mask(s: &str) -> String {
    replace(s, &[], false, 0, Vec::new())
}

/// [`mask`] for a text that leaves this device: besides, the value of every `name=value` whose name says it is a secret
/// (`author=…` too), and every run of 32 printable ASCII characters or more that has letters and digits in it (a hash of git
/// too), but for paths ([`path`]). It rather takes a word too much than leaves a secret whose looks are not known.
pub fn outward(s: &str) -> String {
    long_runs(&named_values(&mask(s)))
}

/// `s` with the value of every `name=value` whose name is one of [`SECRET_NAMES`] replaced, up to a blank. The name is what
/// is right before the `=` of `A-Z`, `a-z`, `0-9`, `_`, `.` and `-`.
fn named_values(s: &str) -> String {
    let name_char = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-');
    let mut out = String::with_capacity(s.len());
    let (mut done, mut at) = (0, 0);
    while let Some(eq) = s[at..].find('=').map(|n| at + n) {
        let from = s.as_bytes()[..eq].iter().rposition(|&c| !name_char(c)).map_or(0, |n| n + 1);
        let name = s[from..eq].to_ascii_lowercase();
        let end = s[eq + 1..].find(char::is_whitespace).map_or(s.len(), |n| eq + 1 + n);
        at = eq + 1;
        if end > at && SECRET_NAMES.iter().any(|n| name.contains(n)) {
            out.push_str(&s[done..at]);
            out.push_str(MASK);
            (done, at) = (end, end);
        }
    }
    out.push_str(&s[done..]);
    out
}

/// Whether `run` is the address of a rApp terminal on another device, as `rapp host send` writes where a line came from:
/// `#<device id>/term:pty:<id>` (the `#` may be missing). It is long and has letters and digits, but it is no secret, and
/// the round table needs it to tell one Host's lines from the owner's (rt-ring 12-25).
fn term_addr(run: &str) -> bool {
    let run = run.strip_prefix('#').unwrap_or(run);
    let Some((dev, term)) = run.split_once('/') else { return false };
    let Some(id) = term.strip_prefix("term:pty:") else { return false };
    (1..=20).contains(&dev.len()) && dev.bytes().all(|c| c.is_ascii_digit()) && (1..=40).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric())
}

/// Whether `run` is a path, as `~/git/rapp-roundtable/art/v3-squad/install.sh` or `C:\Users\x\install.ps1` (mask-path 12-29): it
/// has a `/` or `\` in it, and each piece between them is shorter than [`LONG_RUN`] and of `A-Z`, `a-z`, `0-9`, `.`, `_`, `-`
/// and `~` only. A drive (`C:`) may stand before the first `\` or `/`. Because the secret key of AWS and base64 also have `/` in
/// them and short pieces between, a path must besides begin with `/`, `\`, `~`, `.` or a drive, or have a `.`, `_`, `-` or `~`
/// in it, which base64 has not; and no piece of 12 characters or more may have capitals, small letters and digits all in it,
/// as a token has (`/api/keys/Ab3dEf9hQ7xYz2Kp`).
fn path(run: &str) -> bool {
    let b = run.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\');
    let rest = if drive { &run[2..] } else { run };
    let sep = |c: char| c == '/' || c == '\\';
    let mark = |c: u8| matches!(c, b'.' | b'_' | b'-' | b'~');
    let shaped = drive || rest.starts_with(|c: char| sep(c) || c == '~' || c == '.') || rest.bytes().any(mark);
    let piece = |p: &str| {
        let random = p.len() >= 12 && p.bytes().any(|c| c.is_ascii_uppercase()) && p.bytes().any(|c| c.is_ascii_lowercase()) && p.bytes().any(|c| c.is_ascii_digit());
        p.len() < LONG_RUN && p.bytes().all(|c| c.is_ascii_alphanumeric() || mark(c)) && !random
    };
    rest.contains(sep) && shaped && rest.split(sep).all(piece)
}

/// `s` with every run of [`LONG_RUN`] characters from `!` to `~` or more that has an ASCII letter and an ASCII digit in it
/// replaced, but for a terminal's address ([`term_addr`]) and a path ([`path`]). A blank or any other character ends a run.
fn long_runs(s: &str) -> String {
    let visible = |c: char| ('!'..='~').contains(&c);
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(from) = rest.find(visible) {
        let end = rest[from..].find(|c| !visible(c)).map_or(rest.len(), |n| from + n);
        let run = &rest[from..end];
        let secret = run.len() >= LONG_RUN && run.bytes().any(|c| c.is_ascii_alphabetic()) && run.bytes().any(|c| c.is_ascii_digit()) && !term_addr(run) && !path(run);
        out.push_str(&rest[..from]);
        out.push_str(if secret { MASK } else { run });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// [`mask`] for a screen whose wrapped rows were joined: `seams` are the bytes where a row begins, in order. What is before the
/// byte `keep` only helps to find secrets, and is left out. The spans `known` are replaced as well.
pub(super) fn mask_joined(s: &str, seams: &[usize], keep: usize, known: Vec<(usize, usize)>) -> String {
    replace(s, seams, true, keep, known)
}

fn replace(s: &str, seams: &[usize], screen: bool, keep: usize, mut found: Vec<(usize, usize)>) -> String {
    found.extend(flows(s, seams, screen).iter().flat_map(|f| f.back(merged(secrets(f)))));
    let mut out = String::with_capacity(s.len() - keep);
    let mut done = keep;
    for (from, to) in merged(found).into_iter().filter(|&(_, to)| to > keep) {
        out.push_str(&s[done..from.max(keep)]);
        out.push_str(MASK);
        done = to;
    }
    out.push_str(&s[done..]);
    out
}

/// `spans` in order, with those that overlap or touch made one.
fn merged(mut spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    spans.retain(|(from, to)| from < to);
    spans.sort_unstable();
    spans.dedup_by(|b, a| {
        let one = b.0 <= a.1;
        if one {
            a.1 = a.1.max(b.1);
        }
        one
    });
    spans
}

/// Where the secrets are in `f`. Each kind is looked for on its own: one that begins in another may end behind it.
fn secrets(f: &Flow) -> Vec<(usize, usize)> {
    let b = f.text.as_bytes();
    let begins = |i: usize| {
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
        // The letter of a `\n` is not a part of the word behind it. And the emulator can be wrong about a row going on.
        i == 0 || !word(b[i - 1]) || i >= 2 && b[i - 2] == b'\\' || f.breaks(i)
    };
    let mut found = Vec::new();
    let mut key_end = 0;
    let mut urls = Urls { f, end: 0, at: None };
    let (mut headers, mut bearer) = (Headers::new(f), Words { f, end: 0 });
    for i in 0..b.len() {
        match b[i] {
            b':' if named(f, i, "://") => found.extend(urls.login(i + 3)),
            b'a' | b'A' if named(f, i, "authorization") => found.extend(headers.value(i + 13)),
            b'b' | b'B' if named(f, i, "bearer") && begins(i) => {
                let value = value(f, i + 6, false).filter(|v| v.joint >= Joint::Value);
                let span = value.map(|v| (v.from, bearer.end(v.from)));
                found.extend(span.filter(|&(from, to)| !f.text[from..to].eq_ignore_ascii_case("bearer")));
            }
            _ => {}
        }
        if i >= key_end && SECRET_PREFIXES.iter().any(|p| b[i..].starts_with(p.as_bytes())) && begins(i) {
            let end = f.end(i, Joint::Word, |s| !s.bytes().next().is_some_and(key_char));
            if end - i >= MIN_LEN {
                key_end = end;
                found.push((i, end));
            }
        }
    }
    found
}

/// Whether `name` is at `i`, in capitals or not.
fn named(f: &Flow, i: usize, name: &str) -> bool {
    f.text.as_bytes().get(i..i + name.len()).is_some_and(|w| w.eq_ignore_ascii_case(name.as_bytes()))
}

/// The quotes around a value, and the backslash before them or before a blank.
fn quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | '\\')
}

/// The value of a name.
struct Found {
    from: usize,
    /// The weakest between it and what parts it from its name.
    joint: Joint,
}

/// The value of the name that ends at `end`: behind a `:`, or unless there must be a `colon` a blank, a `=` or a new row. Quotes,
/// blanks and borders around that are passed over.
fn value(f: &Flow, end: usize, colon: bool) -> Option<Found> {
    let at = |rest: &str| f.text.len() - rest.len();
    let rest = f.text[end..].trim_start_matches(quote);
    let behind = rest.trim_start_matches(|c: char| c == ':' || !colon && (c.is_whitespace() || c == '='));
    if behind.len() == rest.len() && (colon || !f.breaks(at(rest))) {
        return None;
    }
    let from = at(behind.trim_start_matches(|c| quote(c) || edge(c)));
    (from < f.text.len()).then(|| Found { from, joint: f.weakest(at(behind) - 1, from) })
}

/// Where the word at `from` ends: at a blank or a quote, without the backslashes before it.
fn word_end(f: &Flow, from: usize) -> usize {
    let end = f.end(from, Joint::Word, |s| s.starts_with(|c: char| c.is_whitespace() || quote(c) && c != '\\'));
    from + f.text[from..end].trim_end_matches('\\').len()
}

/// [`word_end`] for places one behind the other: it goes over each byte once, however many of them are in one word.
struct Words<'a> {
    f: &'a Flow,
    end: usize,
}

impl Words<'_> {
    fn end(&mut self, from: usize) -> usize {
        if from >= self.end {
            self.end = word_end(self.f, from);
        }
        self.end
    }
}

/// Finds the values of `Authorization:`, going over each byte once like [`Words`].
struct Headers<'a> {
    f: &'a Flow,
    known: Words<'a>,
    first: Words<'a>,
    /// Where the first word of the last value ends, and the second.
    second: (usize, usize),
}

impl Headers<'_> {
    fn new(f: &Flow) -> Headers<'_> {
        Headers { f, known: Words { f, end: 0 }, first: Words { f, end: 0 }, second: (0, 0) }
    }

    /// The value of the name that ends at `end`.
    fn value(&mut self, end: usize) -> Option<(usize, usize)> {
        let Found { from, joint } = value(self.f, end, true)?;
        // Its first word may say what kind of secret follows. [`secrets`] looks for `Bearer` itself.
        for kind in ["bearer", "basic", "token"].into_iter().filter(|kind| named(self.f, from, kind)) {
            if let Some(v) = value(self.f, from + kind.len(), false).filter(|v| v.joint >= Joint::Value) {
                return (kind != "bearer").then(|| (from, self.known.end(v.from)));
            }
        }
        if joint < Joint::Value {
            return None;
        }
        // There are other kinds, so the next word goes too.
        let first = self.first.end(from);
        if self.second.0 != first {
            self.second = (first, next_word(self.f, first).map_or(first, |next| word_end(self.f, next)));
        }
        Some((from, self.second.1))
    }
}

/// Where the next word of a value begins whose first one ends at `end`; none when the value or the row ends there.
fn next_word(f: &Flow, end: usize) -> Option<usize> {
    let rest = &f.text[end..];
    let blank = |c: char| c == ' ' || c == '\t';
    let goes_on = !f.breaks(end) && rest.trim_start_matches('\\').starts_with(blank);
    goes_on.then(|| f.text.len() - rest.trim_start_matches(|c| blank(c) || quote(c)).len())
}

/// Finds the user and password in URLs, going over each byte once like [`Words`].
struct Urls<'a> {
    f: &'a Flow,
    /// Where the word ends that was looked at last, and its last `@`.
    end: usize,
    at: Option<usize>,
}

impl Urls<'_> {
    /// Where they are in the URL whose host should begin at `from`; none when there is no password.
    fn login(&mut self, from: usize) -> Option<(usize, usize)> {
        let text = &self.f.text;
        let host = &text[from..self.reach(from, &['/', '?', '#'])];
        if let Some(at) = host.rfind('@') {
            return host[..at].contains(':').then_some((from, from + at));
        }
        // What is behind the colon is a port, or the beginning of a password with a `/`, `?` or `#` in it.
        let (name, port) = host.rsplit_once(':')?;
        if is_port(port) && (name.contains('.') || name.ends_with(']') || name.eq_ignore_ascii_case("localhost")) {
            return None;
        }
        if from >= self.end {
            self.end = self.reach(from, &[]);
            self.at = text[from..self.end].rfind('@').map(|at| from + at);
        }
        self.at.filter(|&at| at > from).map(|at| (from, at))
    }

    /// How far the URL goes on from `from`, at most to one of `stops`. While there is no `@` yet it goes on with the next row, unless it
    /// ends with a port, or before the end of the row.
    fn reach(&self, from: usize, stops: &[char]) -> usize {
        let text = &self.f.text;
        let stop = |s: &str| {
            // A quote can be in a password, but not where a JSON string ends.
            let ends = |rest: &str| rest.starts_with([',', '}', ']']);
            s.starts_with(char::is_whitespace) || s.starts_with(stops) || s.strip_prefix(['"', '\'']).is_some_and(ends)
        };
        let (mut login, mut colon) = (false, None);
        self.f.end_if(from, stop, |joint, start, end| {
            let row = &text[start..end];
            login |= row.contains('@');
            colon = row.rfind(':').map(|n| start + n + 1).or(colon);
            let port = colon.is_some_and(|colon| is_port(&text[colon..end]));
            joint == Joint::Same || !login && !port && (start == from || !self.f.has_place(start))
        })
    }
}

fn is_port(s: &str) -> bool {
    (1..=5).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of each kind in the table, all with the same rest.
    const REST: &str = "Q7Q_Q8Q.Q+Q/Q=Q-Q9";

    #[test]
    fn every_known_prefix_wherever_it_stands() {
        for p in SECRET_PREFIXES {
            let key = format!("{p}{REST}");
            for (before, after) in [
                ("", ""),
                ("", " and more"),
                ("say ", "\nnext"),
                ("\"", "\""),
                ("'", "', x"),
                ("`", "`"),
                ("OPENAI_API_KEY=", ""),
                ("export KEY=\"", "\""),
                ("--api-key=", " -v"),
                ("{\"key\":\"", "\",\"n\":1}"),
                ("{\\\"key\\\":\\\"", "\\\"}"),
                ("{\"log\":\"one\\n", "\\ntwo\"}"),
                ("(", ")"),
                ("https://h/?key:", "&x"),
                ("密钥是", "，别外传"),
                ("😀", "😀"),
                ("│ ", " │"),
            ] {
                assert_eq!(mask(&format!("{before}{key}{after}")), format!("{before}‹密钥›{after}"));
            }
        }
    }

    /// What leaves the device is masked once more: values named like secrets, and long runs of letters and digits.
    #[test]
    fn outward_masks_named_values_and_long_runs() {
        let mixed = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7";
        let (letters, digits) = ("abcdefghij".repeat(4), "0123456789".repeat(4));
        let chinese = format!("{}v2{}", "修".repeat(20), "改".repeat(20));
        for (text, want) in [
            ("修 API_KEY=abc123 的 bug", "修 API_KEY=‹密钥› 的 bug".to_string()),
            ("db_password=hunter2 then", "db_password=‹密钥› then".into()),
            ("Cookie=abc", "Cookie=‹密钥›".into()),
            ("MY_SESSION=1", "MY_SESSION=‹密钥›".into()),
            ("author=bruce", "author=‹密钥›".into()),
            ("mode=fast", "mode=fast".into()),
            ("a = b", "a = b".into()),
            (&format!("修复 {mixed} 的问题"), "修复 ‹密钥› 的问题".into()),
            (&mixed[..31], mixed[..31].into()),
            (&letters, letters.clone()),
            (&digits, digits.clone()),
            (&chinese, chinese.clone()),
            ("用 sk-abcdefghijklmnop 试", mask("用 sk-abcdefghijklmnop 试")),
        ] {
            assert_eq!(outward(text), want, "{text}");
        }
        assert_eq!(outward("用 sk-abcdefghijklmnop 试"), "用 ‹密钥› 试");
        // Where a line came from (rapp host send): another device's terminal is no secret; what only looks like one is.
        let from = "核一下（来自 Xiaobu 小布 #183996212/term:pty:1797265223T00）";
        assert_eq!(outward(from), from);
        assert_eq!(outward("x #183996212/term:pty:1797265223T00/extra"), "x ‹密钥›");
        assert_eq!(outward("x 183996212a/term:pty:1797265223T00"), "x ‹密钥›");
        assert_eq!(outward("x #1/term:pty:abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG"), "x ‹密钥›");
        assert!(term_addr("183996212/term:pty:1797265223T00") && !term_addr("#/term:pty:1") && !term_addr("#1/term:pty:a-b"));
    }

    /// A path is long and has letters and digits, but it is no secret (mask-path 12-29). A piece of it that looks like one is.
    #[test]
    fn outward_lets_paths_be() {
        for path in [
            "然后 bash ~/git/rapp-roundtable/art/v3-squad/install.sh xiaobi",
            "看 /Users/bruce/rapp/agent/250068177/crew/mask-path-report.md",
            "docs/superpowers/specs/2026-12-29-rapp-mask-path.md",
            "./target/x86_64-pc-windows-gnu/debug/rapp-term",
            r"C:\Users\bruce\AppData\Local\Temp\rapp-roundtable\v3-squad\install.ps1",
            r"打开 D:\git\rapp\.worktrees\shell-ask-skip\rust\target 看看",
            r"C:\Windows\System32\drivers\etc\hosts",
        ] {
            assert_eq!(outward(path), path);
        }
        let mixed = "a1B2c3D4e5F6a7B8c9D0e1F2a3B4c5D6e7F8a9B0";
        for text in [
            format!("/tmp/{mixed}"),
            format!("看 ~/x/{mixed}/y.txt"),
            format!(r"C:\Temp\{mixed}"),
            // The secret key of AWS has `/` in it, and its pieces are short.
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            "/api/v1/keys/Ab3dEf9hQ7xYz2Kp1234".into(),
            "/tmp/abc/def/ghi/jkl/mno/pqr/stu/v1=2".into(),
        ] {
            let out = outward(&text);
            assert!(out.contains(MASK) && !out.contains(mixed) && !out.contains("Ab3dEf9h") && !out.contains("EXAMPLE"), "{text} → {out}");
        }
        let url = outward("https://u:p@h/x");
        assert!(url.contains(MASK) && !url.contains("u:p"), "{url}");
    }

    #[test]
    fn several_in_one_text() {
        assert_eq!(mask("a sk-0123456789 b ghp_0123456789\nAKIA0123456789,xoxb-0123456789"), "a ‹密钥› b ‹密钥›\n‹密钥›,‹密钥›");
    }

    #[test]
    fn what_follows_authorization_and_bearer() {
        for (text, want) in [
            ("Authorization: Bearer abc", "Authorization: Bearer ‹密钥›"),
            ("authorization: bearer abc\nnext", "authorization: bearer ‹密钥›\nnext"),
            ("Bearer a", "Bearer ‹密钥›"),
            ("token=Bearer  abc, x", "token=Bearer  ‹密钥› x"),
            ("curl -H 'Authorization: Bearer abc' https://h/x", "curl -H 'Authorization: Bearer ‹密钥›' https://h/x"),
            ("curl -H \"Authorization: abc\" -v", "curl -H \"Authorization: ‹密钥›\" -v"),
            ("curl -H Authorization:\\ Bearer\\ abc", "curl -H Authorization:\\ Bearer\\ ‹密钥›"),
            ("{\"Authorization\":\"Bearer abc\",\"n\":1}", "{\"Authorization\":\"Bearer ‹密钥›\",\"n\":1}"),
            ("{\"Authorization\": \"abc\"}", "{\"Authorization\": \"‹密钥›\"}"),
            ("{\\\"Authorization\\\":\\\"Bearer abc\\\"}", "{\\\"Authorization\\\":\\\"Bearer ‹密钥›\\\"}"),
            // The word behind the colon may be only the kind of secret that follows.
            ("Authorization: Basic dTpw\nHost: h", "Authorization: ‹密钥›\nHost: h"),
            ("Proxy-Authorization: token 'abc' x", "Proxy-Authorization: ‹密钥›' x"),
            ("Authorization:abc", "Authorization:‹密钥›"),
            // A long word goes to the next line when a program breaks lines between words.
            ("Authorization: Bearer\n  abc def", "Authorization: Bearer\n  ‹密钥› def"),
            ("Bearer Bearer abc", "Bearer Bearer ‹密钥›"),
            ("说 Bearer 中文abc 完", "说 Bearer ‹密钥› 完"),
            ("Bearer\u{a0}abc", "Bearer\u{a0}‹密钥›"),
            // One that begins in another secret and goes on behind it.
            ("sk-0123456789=Bearer abc", "‹密钥› ‹密钥›"),
        ] {
            assert_eq!(mask(text), want, "{text}");
        }
    }

    #[test]
    fn the_password_in_a_url() {
        for (text, want) in [
            ("https://u:p@h/x", "https://‹密钥›@h/x"),
            ("git clone https://u:p@h/x.git, then", "git clone https://‹密钥›@h/x.git, then"),
            ("DATABASE_URL=\"postgres://u:p@h:5432/db\"", "DATABASE_URL=\"postgres://‹密钥›@h:5432/db\""),
            ("redis://:p@h", "redis://‹密钥›@h"),
            ("见https://用户:密码@h/x。", "见https://‹密钥›@h/x。"),
            // Characters that should have been escaped, and often are not.
            ("https://u:p@q@h/x", "https://‹密钥›@h/x"),
            ("https://u:p/q#r?s@h/x", "https://‹密钥›@h/x"),
            ("https://u:/p@h/x", "https://‹密钥›@h/x"),
            ("https://u:p'q\"r@h/x", "https://‹密钥›@h/x"),
            ("https://a/x https://u:p@h", "https://a/x https://‹密钥›@h"),
            ("https://u:123/p@h/x https://u:1234567/p@h", "https://‹密钥›@h/x https://‹密钥›@h"),
            // Broken by a program.
            ("https://u:pa\nss@h/x", "https://‹密钥›\n‹密钥›@h/x"),
            ("│ https://u:pass │\n│ @h/x          │", "│ https://‹密钥› │\n│ @h/x          │"),
            ("https:\n//u:pass@h/x", "https:\n//‹密钥›@h/x"),
            ("https://u\n:pass@h/x", "https://‹密钥›\n‹密钥›@h/x"),
            ("https://u:pa  one\n  ss@h/x  two", "https://‹密钥›  one\n  ‹密钥›@h/x  two"),
            ("https://u:pass\nwo-\nrd!and!more@h/x", "https://‹密钥›\n‹密钥›\n‹密钥›@h/x"),
            ("https://u:password\nREADME\nx@h/x", "https://u:password\nREADME\nx@h/x"),
            ("https://u:p@h\nme@x: hi", "https://‹密钥›@h\nme@x: hi"),
        ] {
            assert_eq!(mask(text), want, "{text}");
        }
    }

    #[test]
    fn other_text_stays() {
        for text in [
            "",
            "commit cdf95cb0aa11bb22cc33dd44ee55ff6677889900",
            "/Users/someone/git/project/.worktrees/session-history/rust/term/src/pty/mask.rs",
            "sk-",
            "sk- and more words",
            "sk-12345678",
            "task-force",
            "a task-force-of-many-people, disk-usage-by-directory",
            "my_sk-0123456789 my-sk-0123456789",
            "xoxo",
            "Authorization failed",
            "{\"token_type\":\"bearer\",\"expires_in\":3600}",
            "Bearer",
            "forbearer of news",
            "https://h/x https://h:80/x http://localhost:5173/@vite/client",
            "ssh://git@h:22/x me@h a://",
            "http://h:8080\nme@h:~ $ http://h.example\nme@h:~ $",
            "https://h.example:443/x@y http://[::1]:80/@x",
            "{\"homepage\":\"https://github.com\",\"email\":\"a@b.c\"}",
            "['https://h:x','a@b.c'] [\"https://h:x\"],a@b.c",
            "中文，没有密钥 😀",
        ] {
            assert_eq!(mask(text), text);
        }
    }

    /// Of a text that was sent nobody knows how wide a row was, so only what looks like a piece of a secret is one.
    #[test]
    fn the_rest_of_a_secret_on_the_next_line() {
        for (text, want) in [
            ("sk-0123456789\nAb3dEf9h01\n0123abcd x", "‹密钥›\n‹密钥›\n‹密钥› x"),
            // The third word had no place in the second row, or it had.
            ("sk-0123456789\nAb3dEf9h\n0123abcd x", "‹密钥›\n‹密钥›\n‹密钥› x"),
            ("sk-01234567890123\nAb3dEf9h\n0123abcd x", "‹密钥›\n‹密钥›\n0123abcd x"),
            // It had, but not with the blank before it.
            ("sk-0123456789012\nAb3dEf9h\n0123abcd x", "‹密钥›\n‹密钥›\n‹密钥› x"),
            ("sk-0123456789\nabc-\nAb3dEf9h01 x", "‹密钥›\n‹密钥›\n‹密钥› x"),
            ("sk-0123456789\nDone.\nIt is there.", "‹密钥›\nDone.\nIt is there."),
            ("sk-0123456789012345\nDone.\nAb3dEf9h x", "‹密钥›\nDone.\nAb3dEf9h x"),
            ("+ sk-0123456789\n+ Ab3dEf9h01", "+ ‹密钥›\n+ ‹密钥›"),
            ("sk-0123456789  two\nAb3dEf9h01  Three333", "‹密钥›  two\n‹密钥›  Three333"),
            ("Authoriz\nation: Bea\nrer abc", "Authoriz\nation: Bea\nrer ‹密钥›"),
            ("Authorization: Ba\nsic abc x", "Authorization: ‹密钥›\n‹密钥› x"),
            ("Bearer\nDEBUG=true", "Bearer\nDEBUG=true"),
            ("sk-0123456789 │  \n│  Ab3dEf9h", "‹密钥› │  \n│  ‹密钥›"),
            ("sk-0123\n456789Ab", "‹密钥›\n‹密钥›"),
            ("s\nk-0123456789", "‹密钥›\n‹密钥›"),
            ("Bearer abc\nAb3dEf9h", "Bearer ‹密钥›\n‹密钥›"),
            ("│ Bearer │\n│ abc │", "│ Bearer │\n│ ‹密钥› │"),
            ("\"Authorization: Basic dTpwdTpw\nAb3dEf9hAg==\" x", "\"Authorization: ‹密钥›\n‹密钥›\" x"),
            ("'Basic', KEY='sk-0123456789\nAb3dEf9hAg=', x", "'Basic', KEY='‹密钥›\n‹密钥›', x"),
            // Not at the end of its row, or not the next row.
            ("sk-0123456789, x\nAb3dEf9h", "‹密钥›, x\nAb3dEf9h"),
            ("sk-0123456789\n\nAb3dEf9h", "‹密钥›\n\nAb3dEf9h"),
            ("sk-0123456789\nthen\nAb3dEf9h", "‹密钥›\nthen\nAb3dEf9h"),
            ("commit\nAb3dEf9h", "commit\nAb3dEf9h"),
        ] {
            assert_eq!(mask(text), want, "{text}");
        }
    }

    /// Beside other text, between `Authorization:` and its value.
    #[test]
    fn a_kind_of_secret_may_be_alone_in_its_row() {
        let text = "Authorization: │ one\nBasic          │ two\nAb3dEf9h01     │ three";
        assert_eq!(mask(text), "Authorization: │ ‹密钥›\n‹密钥›          │ two\n‹密钥›     │ three");
    }

    /// A row that was joined to the one before by mistake must not hide that a secret begins there.
    #[test]
    fn a_secret_may_begin_at_a_seam() {
        let text = "wordsk-0123456789 wordBearer abc";
        assert_eq!(mask(text), text);
        assert_eq!(mask_joined(text, &[4, 22], 0, Vec::new()), "word‹密钥› wordBearer ‹密钥›");
    }

    /// Four times the text takes four times as long, and not sixteen.
    #[test]
    fn long_words_take_linear_time() {
        let pieces = [
            "Authorization:", "Bearer:", "Authorization:Bearer=", "Authorization:Basic:", "://a:b/", "://a:b@", "://a", "sk-", "sk-a ", "eyJ=",
            "a", "\\", "\"", "中", "│", "a│", "a  ", "sk-0123456789\n", "sk-\n", "Bearer\n│ ", "Bearer ", "://a:b\n", "a1B2c3D4:\n", "a1B2c3D4  b\n",
        ];
        for piece in pieces {
            let time = |size: usize| {
                let text = piece.repeat(size / piece.len());
                let texts = [format!("Authorization: {text} {text}"), format!("{text}a{}", " ".repeat(size)), format!("://a:{text}")];
                let once = |_| {
                    let started = std::time::Instant::now();
                    texts.iter().for_each(|t| drop(mask_joined(t, &[], 0, Vec::new())));
                    started.elapsed()
                };
                (0..3).map(once).min().unwrap()
            };
            // Something else may have had the processor.
            let fits = (0..5).any(|_| time(1 << 14) < 9 * time(1 << 12));
            assert!(fits, "{piece:?}");
        }
    }
}
