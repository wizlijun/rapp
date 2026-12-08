//! Takes the secrets that can be told by their looks out of what goes into a timeline. It is the best that can be done without
//! knowing them, and it rather takes too much than too little.

use super::saved::SECRET_PREFIXES;
use crate::paths::width;

const MASK: &str = "‹密钥›";
/// A word that begins like a secret and is shorter than this is none.
const MIN_LEN: usize = 12;
/// A word that has a digit, or capitals and small letters, may be a piece of a secret when it is at least this long.
const MIN_PIECE: usize = 8;
/// A row that ends at most this many columns before the widest one is full.
const NEARLY: usize = 4;

/// `s` with every secret that is known by its looks replaced: words with a well-known prefix, what follows
/// `Authorization:` and `Bearer`, and the user and password in a URL. Of one at the end of a line, what looks like the rest of it
/// on the next line is replaced too.
pub fn mask(s: &str) -> String {
    replace(s, &[], false)
}

/// [`mask`] for a screen whose wrapped rows were joined. `seams` are the bytes where a row begins, in order: a secret may begin
/// there whatever is before it, as the emulator can be wrong about a row going on. When a secret ends a full row, whatever the
/// next one begins with is the rest of it: programs that break lines themselves leave no mark.
pub(super) fn mask_joined(s: &str, seams: &[usize]) -> String {
    replace(s, seams, true)
}

fn replace(s: &str, seams: &[usize], screen: bool) -> String {
    let b = s.as_bytes();
    let begins = |i: usize| {
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
        // The letter of a `\n` is not a part of the word behind it.
        i == 0 || !word(b[i - 1]) || i >= 2 && b[i - 2] == b'\\' || seams.binary_search(&i).is_ok()
    };
    // Each kind is looked for on its own: a secret that begins in another one may end behind it.
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut key_end = 0;
    let (mut first, mut bearer) = (Ends { s, end: 0 }, Ends { s, end: 0 });
    // Where the first word behind `Authorization:` ends, and the second one.
    let mut second = (0, 0);
    let mut urls = Urls { s, end: 0, at: None };
    for i in 0..b.len() {
        match b[i] {
            b':' if b[i..].starts_with(b"://") => found.extend(urls.login(i + 3)),
            b'a' | b'A' if named(b, i, b"authorization") => {
                let Some(from) = value(s, i + 13, |c| c == ':') else { continue };
                let to = first.of(from);
                // `Bearer` has its own rule. Another word may be just the kind (`Basic`), so the next goes too.
                if !s[from..to].eq_ignore_ascii_case("bearer") {
                    if second.0 != to {
                        second = (to, next_word(s, to).map_or(to, |next| word_end(s, next)));
                    }
                    found.push((from, second.1));
                }
            }
            b'b' | b'B' if named(b, i, b"bearer") && begins(i) => {
                if let Some(from) = value(s, i + 6, |c| c.is_whitespace() || c == ':' || c == '=') {
                    let to = bearer.of(from);
                    if !s[from..to].eq_ignore_ascii_case("bearer") {
                        found.push((from, to));
                    }
                }
            }
            _ => {}
        }
        if i >= key_end && SECRET_PREFIXES.iter().any(|p| b[i..].starts_with(p.as_bytes())) && begins(i) {
            let len = key_len(&b[i..]);
            if len >= MIN_LEN {
                key_end = i + len;
                found.push((i, key_end));
            }
        }
    }
    found.retain(|(from, to)| from < to);
    let rows = rows(s, seams);
    let full = rows.iter().map(|r| r.widest).max().filter(|_| screen);
    // Whether a secret is the last thing in the row.
    let mut open = vec![false; rows.len()];
    for &(from, to) in &found {
        let n = rows.partition_point(|r| r.start <= from) - 1;
        open[n] |= to >= rows[n].end;
    }
    for n in 1..rows.len() {
        let (row, next) = (&rows[n - 1], &rows[n]);
        let Some((from, to)) = rest(s, next, full.is_some_and(|w| row.width + NEARLY >= w)) else { continue };
        if !open[n - 1] {
            // So little of it may be in the row that it was not found.
            let begin = |i: &usize| begins(*i) && begins_key(&s[*i..row.end], &s[from..to]);
            let key = row.end - key_len_back(&b[row.start..row.end]).min(MIN_LEN - 1);
            let Some(i) = (key..row.end).find(begin) else { continue };
            found.push((i, row.end));
        }
        found.push((from, to));
        open[n] |= to >= next.end;
    }
    found.sort_unstable();
    let mut out = String::with_capacity(s.len());
    let mut done = 0;
    for (from, to) in found {
        if from >= done {
            out.push_str(&s[done..from]);
            out.push_str(MASK);
        }
        done = done.max(to);
    }
    out.push_str(&s[done..]);
    out
}

/// One line of the text.
struct Row {
    start: usize,
    /// Behind its last character that is no blank or border.
    end: usize,
    /// The column of `end`, in the last of the rows the line was joined from.
    width: usize,
    /// The widest of those rows.
    widest: usize,
}

fn rows(s: &str, mut seams: &[usize]) -> Vec<Row> {
    let mut start = 0;
    let row = |line: &str| {
        let end = start + line.trim_end_matches(edge).len();
        let (mut from, mut widest) = (start, 0);
        while let Some((&seam, others)) = seams.split_first().filter(|(&seam, _)| seam <= start + line.len()) {
            if seam < end {
                widest = widest.max(width(s[from..seam].trim_end_matches(edge)));
                from = seam;
            }
            seams = others;
        }
        let width = width(&s[from..end]);
        let row = Row { start, end, width, widest: widest.max(width) };
        start += line.len() + 1;
        row
    };
    s.split('\n').map(row).collect()
}

/// A blank, or a piece of the border that a program draws around text.
fn edge(c: char) -> bool {
    c.is_whitespace() || matches!(c, '|' | '\u{2500}'..='\u{259f}')
}

fn key_char(c: &u8) -> bool {
    c.is_ascii_alphanumeric() || b"_.+/=-".contains(c)
}

/// How many characters that can be in a key `b` begins with.
fn key_len(b: &[u8]) -> usize {
    b.iter().take_while(|c| key_char(c)).count()
}

/// How many of them it ends with.
fn key_len_back(b: &[u8]) -> usize {
    b.iter().rev().take_while(|c| key_char(c)).count()
}

/// What in `row` is the rest of a secret that ends the row before. Any word it begins with, when that one is `full`; else one that
/// looks like a piece of a secret. Never the name of a setting.
fn rest(s: &str, row: &Row, full: bool) -> Option<(usize, usize)> {
    let text = s[row.start..row.end].trim_start_matches(edge);
    let (word, behind) = text.split_at(key_len(text.as_bytes()));
    let has = |f: fn(&u8) -> bool| word.as_bytes().iter().any(f);
    let mixed = has(u8::is_ascii_digit) || has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase);
    let piece = word.len() >= MIN_PIECE && mixed && !behind.starts_with(':');
    let from = row.end - text.len();
    (!word.is_empty() && (full || piece) && !setting(text)).then_some((from, from + word.len()))
}

/// Whether `text` begins with a name, `=` and a value. A `=` with no value behind it ends many a secret.
fn setting(text: &str) -> bool {
    let Some((name, value)) = text.split_once('=') else { return false };
    let value = value.trim_start_matches(quote);
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key_len(name.as_bytes()) == name.len()
        && value.starts_with(|c: char| c.is_alphanumeric() || "/~.$<*-".contains(c))
}

/// Whether `head`, the end of a row, and `rest` make a word with a known prefix, which may itself be broken.
fn begins_key(head: &str, rest: &str) -> bool {
    let known = |p: &&str| match p.strip_prefix(head) {
        Some(more) => rest.starts_with(more),
        None => head.starts_with(*p),
    };
    head.len() + rest.len() >= MIN_LEN && SECRET_PREFIXES.iter().any(known)
}

fn named(b: &[u8], i: usize, name: &[u8]) -> bool {
    b.get(i..i + name.len()).is_some_and(|w| w.eq_ignore_ascii_case(name))
}

/// The quotes around a value, and the backslash before them or before a blank.
fn quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | '\\')
}

/// Where the value of the name that ends at `end` begins: behind what `between` takes, of which there must be some, and quotes,
/// blanks and borders around it.
fn value(s: &str, end: usize, between: impl Fn(char) -> bool) -> Option<usize> {
    let rest = s[end..].trim_start_matches(quote);
    let value = rest.trim_start_matches(between);
    (value.len() < rest.len()).then(|| s.len() - value.trim_start_matches(|c| quote(c) || edge(c)).len())
}

/// Where the next word of a value begins whose first one ends at `end`; none when the value or the line ends there.
fn next_word(s: &str, end: usize) -> Option<usize> {
    let rest = &s[end..];
    let blank = |c: char| c == ' ' || c == '\t';
    rest.trim_start_matches('\\').starts_with(blank).then(|| s.len() - rest.trim_start_matches(|c| blank(c) || quote(c)).len())
}

/// Where the word at `from` ends: at a blank or a quote, without the backslashes before it.
fn word_end(s: &str, from: usize) -> usize {
    let rest = &s[from..];
    let end = rest.find(|c: char| c.is_whitespace() || quote(c) && c != '\\').unwrap_or(rest.len());
    from + rest[..end].trim_end_matches('\\').len()
}

/// [`word_end`] for places one behind the other: it goes over each byte once, however many of them are in one word.
struct Ends<'a> {
    s: &'a str,
    end: usize,
}

impl Ends<'_> {
    fn of(&mut self, from: usize) -> usize {
        if from >= self.end {
            self.end = word_end(self.s, from);
        }
        self.end
    }
}

/// Finds the user and password in URLs, going over each byte once like [`Ends`].
struct Urls<'a> {
    s: &'a str,
    /// Where the word ends that was looked at last, and its last `@`.
    end: usize,
    at: Option<usize>,
}

impl Urls<'_> {
    /// Where they are in the URL whose host should begin at `from`; none when there is no password.
    fn login(&mut self, from: usize) -> Option<(usize, usize)> {
        let rest = &self.s[from..];
        let host = &rest[..rest.find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#')).unwrap_or(rest.len())];
        if let Some(at) = host.rfind('@') {
            return host[..at].contains(':').then_some((from, from + at));
        }
        // What is behind the colon is a port, or the beginning of a password with a `/`, `?` or `#` in it.
        let (_, port) = host.rsplit_once(':')?;
        if !port.is_empty() && port.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        if from >= self.end {
            let word = &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())];
            self.end = from + word.len();
            self.at = word.rfind('@').map(|at| from + at);
        }
        self.at.filter(|&at| at > from).map(|at| (from, at))
    }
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
            "中文，没有密钥 😀",
        ] {
            assert_eq!(mask(text), text);
        }
    }

    /// Of a text that was sent nobody knows how wide a row was, so only what looks like a piece of a secret is one.
    #[test]
    fn the_rest_of_a_secret_on_the_next_line() {
        for (text, want) in [
            ("sk-0123456789\nAb3dEf9h\n0123abcd x", "‹密钥›\n‹密钥›\n‹密钥› x"),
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

    /// A row that was joined to the one before by mistake must not hide that a secret begins there.
    #[test]
    fn a_secret_may_begin_at_a_seam() {
        let text = "wordsk-0123456789 wordBearer abc";
        assert_eq!(mask(text), text);
        assert_eq!(mask_joined(text, &[4, 22]), "word‹密钥› wordBearer ‹密钥›");
    }

    /// Each of these takes minutes when every match looks through the rest of its word again.
    #[test]
    fn long_words_take_linear_time() {
        let started = std::time::Instant::now();
        for piece in ["Authorization:", "Bearer:", "Authorization:Bearer=", "://a:b/", "://a:b@", "sk-", "sk-a ", "eyJ=", "a", "\\", "\"", "中", "│", "sk-0123456789\n", "sk-\n", "Bearer\n│ ", "Bearer "] {
            let text = piece.repeat((1 << 19) / piece.len());
            mask(&text);
            mask(&format!("Authorization: {text} {text}"));
            mask(&format!("{text}a{}", " ".repeat(1 << 19)));
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "{:?}", started.elapsed());
    }
}
