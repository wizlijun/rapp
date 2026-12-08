//! Takes the secrets that can be told by their looks out of what goes into a timeline. It is the best that can be done without
//! knowing them, and it rather takes too much than too little.

use super::saved::SECRET_PREFIXES;

const MASK: &str = "‹密钥›";
/// A word that begins like a secret and is shorter than this is none.
const MIN_LEN: usize = 12;

/// `s` with every secret that is known by its looks replaced: words with a well-known prefix, what follows
/// `Authorization:` and `Bearer`, and the user and password in a URL.
pub fn mask(s: &str) -> String {
    mask_joined(s, &[])
}

/// [`mask`] for a text of joined rows. `seams` are the bytes where a row begins, in order: a secret may begin there whatever
/// is before it, as the emulator can be wrong about a row going on.
pub(super) fn mask_joined(s: &str, seams: &[usize]) -> String {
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
            let len = b[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || b"_.+/=-".contains(c)).count();
            if len >= MIN_LEN {
                key_end = i + len;
                found.push((i, key_end));
            }
        }
    }
    found.sort_unstable();
    let mut out = String::with_capacity(s.len());
    let mut done = 0;
    for (from, to) in found.into_iter().filter(|(from, to)| from < to) {
        if from >= done {
            out.push_str(&s[done..from]);
            out.push_str(MASK);
        }
        done = done.max(to);
    }
    out.push_str(&s[done..]);
    out
}

fn named(b: &[u8], i: usize, name: &[u8]) -> bool {
    b.get(i..i + name.len()).is_some_and(|w| w.eq_ignore_ascii_case(name))
}

/// The quotes around a value, and the backslash before them or before a blank.
fn quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | '\\')
}

/// Where the value of the name that ends at `end` begins: behind what `between` takes, of which there must be some, and quotes
/// and blanks around it.
fn value(s: &str, end: usize, between: impl Fn(char) -> bool) -> Option<usize> {
    let rest = s[end..].trim_start_matches(quote);
    let value = rest.trim_start_matches(between);
    (value.len() < rest.len()).then(|| s.len() - value.trim_start_matches(|c: char| quote(c) || c.is_whitespace()).len())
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
        for piece in ["Authorization:", "Bearer:", "Authorization:Bearer=", "://a:b/", "://a:b@", "sk-", "sk-a ", "eyJ=", "a", "\\", "\"", "中"] {
            let text = piece.repeat((1 << 19) / piece.len());
            mask(&text);
            mask(&format!("Authorization: {text} {text}"));
            mask(&format!("{text}a{}", " ".repeat(1 << 19)));
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "{:?}", started.elapsed());
    }
}
