//! What of a Host's line is read out (speak-clean, 峻哥（owner）01-01): not what is in brackets, not strings of letters
//! and digits that are no words (commit ids, ids, long numbers, paths, web addresses, code in backticks). Words, names,
//! short numbers, numbers with units and versions are read. What is shown is never changed: only what goes to the voice.
//!
//! One place for every round table: `rapp speak` (the Mac, Windows and Linux window, and any Host) says [`clean`]'s words,
//! and a phone or tablet, which has no `rapp`, gets them from its hub (`speak_clean`, rust/hub) before its gateway is asked.

/// The words of `text` that are read out; empty when none are left (then nothing is said).
pub fn clean(text: &str) -> String {
    tidy(&drop_tokens(&drop_brackets(&drop_code(text))))
}

/// Where something was taken away: [`tidy`] puts a space there, or none, and tidies the punctuation around it.
const GONE: char = '\u{0}';

/// Without code in backticks: `…` on one line, and ```…``` blocks (one cut off runs to the end). A backtick without its
/// other half goes alone. What goes leaves [`GONE`].
fn drop_code(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('`') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        if let Some(block) = after.strip_prefix("```") {
            match block.find("```") {
                Some(j) => rest = &block[j + 3..],
                None => return out,
            }
        } else {
            let inner = &after[1..];
            rest = match inner.find(['`', '\n']) {
                Some(j) if inner[j..].starts_with('`') => &inner[j + 1..],
                _ => inner,
            };
        }
        out.push(GONE);
    }
    out.push_str(rest);
    out
}

/// Without what is in brackets, () and （） alike, with the brackets; nested ones go with the outer. A bracket without its
/// other half on the same line goes alone. What goes leaves [`GONE`].
fn drop_brackets(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut gone = vec![false; cs.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, &c) in cs.iter().enumerate() {
        match c {
            '(' | '（' => open.push(i),
            ')' | '）' => match open.pop() {
                Some(j) => gone[j..=i].iter_mut().for_each(|g| *g = true),
                None => gone[i] = true,
            },
            '\n' => open.drain(..).for_each(|j| gone[j] = true),
            _ => {}
        }
    }
    open.into_iter().for_each(|j| gone[j] = true);
    let mut out = String::with_capacity(s.len());
    let mut was = false;
    for (&c, &g) in cs.iter().zip(&gone) {
        if !g {
            out.push(c);
        } else if !was {
            out.push(GONE);
        }
        was = g;
    }
    out
}

/// What may be in a string of letters and digits: the letters and digits, and what joins them in names, numbers,
/// paths, addresses and code.
fn in_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_./:\\~#@%+=?&$^*|".contains(c)
}

/// Each string of [`in_token`] characters either stays or goes ([`GONE`] in its place); what ends a sentence after it stays.
fn drop_tokens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        let core = token.trim_end_matches(['.', ':', '?']);
        if keep(core) {
            out.push_str(token);
        } else {
            out.push(GONE);
            out.push_str(&token[core.len()..]);
        }
        token.clear();
    };
    for c in s.chars() {
        if in_token(c) {
            token.push(c);
        } else {
            flush(&mut token, &mut out);
            out.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

/// Whether a string of letters and digits is read: words and names (`rApp`, `Wi-Fi`, `gpt-6-luna`, `iPhone/iPad`), numbers of
/// up to 4 digits (`79%`, `3.5`, `2027-01-01`, `10:30`), versions (`0.15.308`) and short model names (`M4`, `arm64`). Not
/// commit ids, ids, longer numbers, paths, file names, addresses or code.
fn keep(w: &str) -> bool {
    if !w.bytes().any(|b| b.is_ascii_alphanumeric()) {
        return true;
    }
    if w.contains("://") || w.to_ascii_lowercase().starts_with("www.") {
        return false;
    }
    if version(w) || number(w) {
        return true;
    }
    if let Some(n) = w.strip_suffix('%') {
        return number(n);
    }
    if w.contains(|c| "_\\~#@%+=?&$^*|".contains(c)) || w.starts_with(['/', '.']) {
        return false;
    }
    if w.contains('/') {
        return w.split('/').all(word);
    }
    if w.contains('.') {
        return false;
    }
    if w.contains(':') {
        return w.split(':').all(|p| (1..=2).contains(&p.len()) && digits(p));
    }
    let body = match w.strip_prefix('-') {
        Some(b) if b.starts_with(|c: char| c.is_ascii_digit()) => b,
        Some(_) => return false,
        None => w,
    };
    body.split('-').all(part)
}

fn digits(p: &str) -> bool {
    !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())
}

/// Up to 4 digits, with up to 2 after a point.
fn number(w: &str) -> bool {
    let (int, frac) = w.split_once('.').unwrap_or((w, "1"));
    digits(int) && int.len() <= 4 && digits(frac) && frac.len() <= 2
}

/// `0.15.308`, `v1.2`: numbers of up to 3 digits, joined by points.
fn version(w: &str) -> bool {
    let w = w.strip_prefix(['v', 'V']).unwrap_or(w);
    w.contains('.') && w.split('.').all(|p| digits(p) && p.len() <= 3)
}

/// Letters that can be a word: not too long, and with a vowel once past 4 letters (`msstm` is none; `HTTPS` is letters said).
fn word(p: &str) -> bool {
    let n = p.len();
    if n == 0 || n > 20 || !p.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    n < 5 || p.bytes().all(|b| b.is_ascii_uppercase()) || p.bytes().any(|b| b"aeiouyAEIOUY".contains(&b))
}

/// One piece between `-`: up to 4 digits, a word, or a short name of letters then digits or digits then letters (`M4`,
/// `arm64`, `5G`, `sha256`); `5k5msstm`, `merge47` and `223bedb16` are none.
fn part(p: &str) -> bool {
    if digits(p) {
        return p.len() <= 4;
    }
    if p.bytes().all(|b| b.is_ascii_alphabetic()) {
        return word(p);
    }
    let b = p.as_bytes();
    let runs = 1 + b.windows(2).filter(|w| w[0].is_ascii_digit() != w[1].is_ascii_digit()).count();
    let nums = b.iter().filter(|c| c.is_ascii_digit()).count();
    p.bytes().all(|c| c.is_ascii_alphanumeric()) && runs == 2 && p.len() <= 6 && nums <= 3
}

/// Ends a sentence.
fn stop(c: char) -> bool {
    "。！？!?….".contains(c)
}

/// Punctuation at `i`: a point, comma or colon between two letters or digits (`0.15`, `10:30`) is none.
fn punct_at(cs: &[char], i: usize) -> bool {
    let c = cs[i];
    if "。！？…，、；：".contains(c) {
        return true;
    }
    if !".,:;!?".contains(c) {
        return false;
    }
    let alnum = |j: Option<usize>| j.and_then(|j| cs.get(j)).is_some_and(|c| c.is_ascii_alphanumeric());
    !(matches!(c, '.' | ',' | ':') && alnum(i.checked_sub(1)) && alnum(Some(i + 1)))
}

/// The pairs that are taken away when nothing is left between them.
const PAIRS: [(char, char); 8] = [('「', '」'), ('『', '』'), ('“', '”'), ('‘', '’'), ('《', '》'), ('【', '】'), ('〔', '〕'), ('[', ']')];

/// Each line tidied where something was taken away: no empty quotes, no punctuation twice, no space too many, no
/// punctuation first; what was not touched stays as it was (spaces in a row become one). Lines with no word go.
fn tidy(s: &str) -> String {
    s.lines().map(tidy_line).filter(|l| l.chars().any(char::is_alphanumeric)).collect::<Vec<_>>().join("\n")
}

fn blank(c: char) -> bool {
    c == ' ' || c == GONE
}

fn tidy_line(l: &str) -> String {
    // blanks in a row become one: GONE when something was taken away among them, else a space
    let mut cs: Vec<char> = Vec::with_capacity(l.len());
    for c in l.chars() {
        let c = if c.is_whitespace() { ' ' } else { c };
        match cs.last_mut() {
            Some(last) if blank(*last) && blank(c) => {
                if c == GONE {
                    *last = GONE;
                }
            }
            _ => cs.push(c),
        }
    }
    // quotes and brackets with nothing left between them go (GONE in their place); "" and '' only side by side
    loop {
        let n = cs.len();
        let mut i = 0;
        while i < cs.len() {
            let mut j = i + 1;
            while cs.get(j).is_some_and(|&c| blank(c)) {
                j += 1;
            }
            let pair = PAIRS.iter().any(|&(a, b)| cs[i] == a && cs.get(j) == Some(&b));
            let plain = matches!(cs[i], '"' | '\'') && cs.get(i + 1) == Some(&cs[i]);
            let end = if pair { j } else if plain { i + 1 } else { i += 1; continue };
            cs.splice(i..=end, [GONE]);
            // blanks beside it join it
            while i + 1 < cs.len() && blank(cs[i + 1]) {
                cs.remove(i + 1);
            }
            while i > 0 && blank(cs[i - 1]) {
                cs.remove(i - 1);
                i -= 1;
            }
        }
        if cs.len() == n {
            break;
        }
    }
    let mut out: Vec<char> = Vec::with_capacity(cs.len());
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        // a run of punctuation with the blanks around it; where something was taken away in it, it becomes one mark (what
        // ends a sentence, when there is one), or none at the start of the line
        let starts = punct_at(&cs, i) || (blank(c) && cs[i..].iter().position(|&c| !blank(c)).is_some_and(|k| punct_at(&cs, i + k)));
        if starts {
            let mut j = i;
            while j < cs.len() && (blank(cs[j]) || punct_at(&cs, j)) {
                j += 1;
            }
            let run = &cs[i..j];
            if !run.contains(&GONE) {
                for &c in run {
                    if !(c == ' ' && out.is_empty()) {
                        out.push(c);
                    }
                }
                i = j;
                continue;
            }
            let marks: Vec<char> = run.iter().copied().filter(|&c| !blank(c)).collect();
            let mark = marks.iter().copied().find(|&c| stop(c)).or(marks.first().copied());
            while out.last() == Some(&' ') {
                out.pop();
            }
            if let (false, Some(p)) = (out.is_empty(), mark) {
                out.push(p);
                // "Hello, world": after a plain comma or point, the space before the next word stays
                if p.is_ascii() && blank(cs[j - 1]) && j < cs.len() {
                    out.push(' ');
                }
            }
            i = j;
            continue;
        }
        if blank(c) {
            // none first or last; where something was taken away, none between two characters that are not plain
            // letters (Chinese reads without it)
            let (prev, next) = (out.last().copied(), cs.get(i + 1).copied());
            if let (Some(p), Some(n)) = (prev, next) {
                if c == ' ' || p.is_ascii() || n.is_ascii() {
                    out.push(' ');
                }
            }
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    while out.last() == Some(&' ') {
        out.pop();
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::clean;

    fn same(s: &str) {
        assert_eq!(clean(s), s, "{s}");
    }

    /// Rule 1: what is in brackets, full-width or not, goes with its brackets; nested too; a bracket without its other half
    /// goes alone, what follows it stays.
    #[test]
    fn what_is_in_brackets_is_not_read() {
        assert_eq!(clean("修好了（细节在下面）。"), "修好了。");
        assert_eq!(clean("修好了(fix/speak-clean)，可以试了"), "修好了，可以试了");
        assert_eq!(clean("先（外面（里面）外面）后"), "先后");
        assert_eq!(clean("先（外面(里面）外面)后"), "先后");
        assert_eq!(clean("先（没配上的后面"), "先没配上的后面");
        assert_eq!(clean("多了一个）括号"), "多了一个括号");
        // a bracket opened on one line is not closed on another
        assert_eq!(clean("第一行（没关上\n第二行）也是"), "第一行没关上\n第二行也是");
    }

    /// Rule 2: commit ids and hex strings.
    #[test]
    fn commit_ids_and_hex_are_not_read() {
        assert_eq!(clean("提交 223bedb16 已经合并"), "提交已经合并");
        assert_eq!(clean("分支头是 d7cd15170cc0。"), "分支头是。");
        assert_eq!(clean("合进了 main，提交号 e0f25eae4"), "合进了 main，提交号");
    }

    /// Rule 2: ids of letters and digits mixed.
    #[test]
    fn ids_of_letters_and_digits_are_not_read() {
        assert_eq!(clean("任务 hf-5k5msstm 做完了"), "任务做完了");
        assert_eq!(clean("of-k6txvquk 在跑"), "在跑");
        assert_eq!(clean("终端 term:pty:1797521170T00 卡住了"), "终端卡住了");
        assert_eq!(clean("语音 wx-1798705608-331976 没识别出来"), "语音没识别出来");
    }

    /// Rule 2: plain numbers of 5 digits or more.
    #[test]
    fn long_numbers_are_not_read() {
        assert_eq!(clean("设备 785642303 在线"), "设备在线");
        assert_eq!(clean("编号 12345"), "编号");
        same("今年是 2027 年");
    }

    /// Rule 2: paths and web addresses.
    #[test]
    fn paths_and_addresses_are_not_read() {
        assert_eq!(clean("写在 crew/rt-merge47-task.md 里了"), "写在里了");
        assert_eq!(clean("看 /Users/bruce/git/rapp 下面"), "看下面");
        assert_eq!(clean("打开 https://rapp.dev/docs?a=1 看看"), "打开看看");
        assert_eq!(clean("报告是 speak-clean-report.md"), "报告是");
        assert_eq!(clean("连 10.0.0.2:8080 不通"), "连不通");
        assert_eq!(clean("在 ~/.rapp/llm.json 里"), "在里");
    }

    /// Rule 2: code in backticks, in a line and in a block.
    #[test]
    fn code_in_backticks_is_not_read() {
        assert_eq!(clean("跑 `cargo test --workspace` 全过了"), "跑全过了");
        assert_eq!(clean("改好了：\n```rust\nfn main() {}\n```\n试一下"), "改好了：\n试一下");
        assert_eq!(clean("剩一个`反引号"), "剩一个反引号");
    }

    /// Rule 3: real words and names, short numbers, numbers with units, versions are read as they are.
    #[test]
    fn words_short_numbers_and_versions_are_read() {
        same("rApp、Host、Claude、Oura、TestFlight、Windows、iPhone 都好了");
        same("Claude Code 和 Codex 都能用");
        same("写了 30 字，用了 5 小时，79% 的电");
        same("发了 0.15.308，下一个是 v0.15.309");
        same("Mac 上是 M4，手机在 Wi-Fi 下");
        same("iPhone/iPad 都装上了");
        same("2027-01-01 10:30 开会");
        same("It works. Ready?");
        same("模型是 gpt-6-luna 和 Opus 5.6");
        // what nothing was taken from is left as it is
        same("你 好，真的？！……");
    }

    /// Rule 4: nothing is left hanging: no empty quotes, no punctuation twice, no spaces too many.
    #[test]
    fn what_is_left_reads_smoothly() {
        assert_eq!(clean("提交号：223bedb16。"), "提交号。");
        assert_eq!(clean("（内部的事）好的，我去做"), "好的，我去做");
        assert_eq!(clean("看「223bedb16」这个"), "看这个");
        assert_eq!(clean("设备 785642303 ， 已经好了"), "设备，已经好了");
        assert_eq!(clean("Hello,   world"), "Hello, world");
        assert_eq!(clean("好了\n- crew/a.md\n- crew/b.md\n就这些"), "好了\n就这些");
    }

    /// Rule 4: with nothing left, nothing is said.
    #[test]
    fn nothing_left_is_nothing_said() {
        for s in ["（全在括号里）", "223bedb16", "`rapp speak`", "https://rapp.dev", "crew/x.md。", " ", "", "（a）（b）。"] {
            assert_eq!(clean(s), "", "{s}");
        }
    }

    /// Whatever comes in: no panic, no mark of what was taken away left in it, and what is read is read again as it is.
    #[test]
    fn any_words_come_out_whole() {
        let all = ["提交 223bedb16（见 crew/x.md）好了", "a(b)c", "（（（", "）））", "```", "\u{0}x\u{0}", "emoji 😀 ok", "tab\tand\r\nCRLF", "「」“”《》", "- - -", "。。。", "x.y.z", "100%", "%%", "ÀÉÎ café"];
        for s in all {
            let c = clean(s);
            assert!(!c.contains('\u{0}'), "{s:?} → {c:?}");
            assert_eq!(clean(&c), c, "{s:?}");
        }
    }

    /// Rule 5: what is shown stays as it was; only a copy goes to the voice.
    #[test]
    fn the_words_shown_are_not_changed() {
        let shown = String::from("提交 223bedb16（见 crew/x.md）好了");
        let before = shown.clone();
        assert_eq!(clean(&shown), "提交好了");
        assert_eq!(shown, before);
    }
}
