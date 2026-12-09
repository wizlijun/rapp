//! Names for files that other devices send here: what they call theirs is only a wish.

use super::store::PART;

/// Longest name made, in bytes: with what is added for a part or a number, every file system takes it.
const MAX: usize = 200;
/// A longer end of a name is no extension.
const MAX_EXT: usize = 100;

/// A name safe to create under the inbox: the last path segment only; spaces become `_`; control characters,
/// `/ \ : * ? " < > |` and leading dots go; empty becomes `file`; at most 200 bytes, the extension kept.
/// The name of a part loses that ending, and what Windows takes for a device gets a `_` in front.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let kept: String = last.chars().filter(|c| !c.is_control() && !":*?\"<>|".contains(*c)).collect();
    let mut name = clean_end(kept.trim_start_matches('.')).replace(char::is_whitespace, "_");
    if name.is_empty() {
        return "file".into();
    }
    if is_windows_device(&name) {
        name.insert(0, '_');
    }
    if name.len() <= MAX {
        return name;
    }
    let (stem, ext) = split(&name);
    let (stem, ext) = if ext.len() > MAX_EXT { (name.as_str(), "") } else { (stem, ext) };
    let mut end = MAX - ext.len();
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    clean_end(&format!("{}{ext}", &stem[..end])).to_string()
}

/// Without dots and blanks at the end, which Windows drops, and without the ending of a part.
fn clean_end(mut s: &str) -> &str {
    loop {
        s = s.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        match s.len().checked_sub(PART.len()).filter(|i| s.is_char_boundary(*i) && s[*i..].eq_ignore_ascii_case(PART)) {
            Some(i) => s = &s[..i],
            None => return s,
        }
    }
}

/// Whether Windows opens a device under this name, whatever its extension.
fn is_windows_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c)));
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}

/// The name and its extension, with the dot.
fn split(name: &str) -> (&str, &str) {
    name.split_at(name.rfind('.').filter(|i| *i > 0).unwrap_or(name.len()))
}

/// The `n`th file called `name`, from 2 on.
fn numbered(name: &str, n: u64) -> String {
    let (stem, ext) = split(name);
    format!("{stem}-{n}{ext}")
}

/// `a.png`, then `a-2.png`, `a-3.png`… : the first that `taken` does not hold.
pub fn unique(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let (mut free, mut n) = (name.to_string(), 1);
    while taken(&free) {
        n += 1;
        free = numbered(name, n);
    }
    free
}

/// Whether `unique` may have made `made` of `name`.
pub fn made_of(made: &str, name: &str) -> bool {
    let (stem, ext) = split(name);
    let n = made.strip_prefix(stem).and_then(|m| m.strip_suffix(ext)).and_then(|m| m.strip_prefix('-')).and_then(|n| n.parse().ok());
    made == name || n.is_some_and(|n| n > 1 && made == numbered(name, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_name_table() {
        for (name, safe) in [
            ("a b.png", "a_b.png"),
            ("../../x", "x"),
            ("/etc/passwd", "passwd"),
            (r"C:\dir\f.txt", "f.txt"),
            ("", "file"),
            ("a/", "file"),
            (".env", "env"),
            ("...", "file"),
            ("..", "file"),
            ("a\0b\n\u{1b}[2J:*?\"<>|.md", "ab[2J.md"),
            ("报告 1.md", "报告_1.md"),
            // Windows drops a dot or blank at the end.
            ("a.png. .", "a.png"),
            ("a.png :", "a.png"),
            (" ", "file"),
            // The name of a part, however it is written.
            ("a.rapp-part", "a"),
            ("a.5.7.RAPP-Part.rapp-part .", "a.5.7"),
            (".rapp-part", "rapp-part"),
            // What Windows takes for a device.
            ("CON", "_CON"),
            ("nul.txt", "_nul.txt"),
            ("COM1.tar.gz", "_COM1.tar.gz"),
            ("con.rapp-part", "_con"),
            ("LPT9 ", "_LPT9"),
            ("COM", "COM"),
            ("COM10", "COM10"),
            ("console.log", "console.log"),
        ] {
            assert_eq!(safe_name(name), safe, "{name:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut_before_its_extension() {
        assert_eq!(safe_name(&("a".repeat(300) + ".md")), "a".repeat(197) + ".md");
        // Never in the middle of a character.
        assert_eq!(safe_name(&("长".repeat(100) + ".md")), "长".repeat(65) + ".md");
        assert_eq!(safe_name(&"长".repeat(100)), "长".repeat(66));
        // An end that long is no extension, and what the cut uncovers is cleaned too.
        assert_eq!(safe_name(&format!("a.{}", "b".repeat(300))), format!("a.{}", "b".repeat(198)));
        assert_eq!(safe_name(&format!("{}.rapp-part{}", "a".repeat(190), "b".repeat(150))), "a".repeat(190));
        assert_eq!(safe_name(&format!("COM1.{}", "b".repeat(300))), format!("_COM1.{}", "b".repeat(194)));
    }

    #[test]
    fn unique_adds_a_number() {
        let free = |name, taken: &[&str]| unique(name, &|n| taken.contains(&n));
        assert_eq!(free("a.png", &[]), "a.png");
        assert_eq!(free("a.png", &["a.png"]), "a-2.png");
        assert_eq!(free("a.png", &["a.png", "a-2.png"]), "a-3.png");
        assert_eq!(free("a", &["a"]), "a-2");
    }

    #[test]
    fn made_of_table() {
        for (made, name) in [("a.png", "a.png"), ("a-2.png", "a.png"), ("a-13.png", "a.png"), ("a-2", "a"), ("a-2-2.png", "a-2.png"), ("a.tar-2.gz", "a.tar.gz")] {
            assert!(made_of(made, name), "{made} {name}");
        }
        for (made, name) in [("b.png", "a.png"), ("a-1.png", "a.png"), ("a-02.png", "a.png"), ("a-+2.png", "a.png"), ("a-.png", "a.png"), ("a2.png", "a.png"), ("a-2.jpg", "a.png"), ("a.png", "a-2.png"), ("a-2.png", "a"), ("", "a")] {
            assert!(!made_of(made, name), "{made} {name}");
        }
    }
}
