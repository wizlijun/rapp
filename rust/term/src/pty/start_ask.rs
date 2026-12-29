//! A yes-or-no question that a shell's startup files ask before its hook is up — oh-my-zsh's
//! `[oh-my-zsh] Would you like to update? [Y/n]` and the like — and the "no" that skips it (term-commands spec §15.3). Only
//! `serve` asks for it, while it waits for the first prompt of a terminal it opened; the holder looks again, under the locks
//! a reply takes, before it types. Nothing of the question is logged or kept.

use super::reply;
use super::Shared;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// The endings of a yes-or-no question, as they are written in lower case, once `:`, `?` and blanks behind them are cut.
const YES_NO: [&str; 6] = ["[y/n]", "(y/n)", "[yes/no]", "(yes/no)", "[y,n]", "(y,n)"];
/// The labels of the PowerShell choice that says no, English and Chinese (`$Host.UI.PromptForChoice`: `[N] No`, `[N] 否(N)`;
/// the security warning for a script: `[D] Do not run`, `[D] 不运行(D)`).
const NO_LABELS: [&str; 4] = ["no", "否", "do not run", "不运行"];

/// The key that says no to the question `before` (the text of the cursor's line before the cursor) ends with; none for any
/// other text. A `[Y/n]`, `[y/N]`, `(y/n)`, `[yes/no]` or `[Y,N]` (cmd's `choice`) takes `n`; a PowerShell choice the letter
/// of its "No" or "Do not run".
pub fn no_key(before: &str) -> Option<char> {
    let end = before.trim_end().trim_end_matches([':', '?', '：', '？', ' ']).trim_end();
    let lower = end.to_lowercase();
    if YES_NO.iter().any(|q| lower.ends_with(q)) {
        return Some('n');
    }
    choice_no(end)
}

/// The letter of the choice that says no in a PowerShell choice line, which ends with its default: `[Y] Yes  [N] No  [?] Help
/// (default is "N")`, or `(默认值为“N”)`.
fn choice_no(end: &str) -> Option<char> {
    let open = end.rfind(['(', '（'])?;
    let tail = end[open..].to_lowercase();
    if !end.ends_with([')', '）']) || !(tail.contains("default is") || tail.contains("默认值为")) {
        return None;
    }
    end[..open].split('[').skip(1).find_map(|part| {
        let (key, label) = part.split_once(']')?;
        let mut k = key.chars();
        let (Some(c), None) = (k.next(), k.next()) else { return None };
        // "否(N)": the letter is said again behind the label.
        let label = label.trim();
        let label = label.strip_suffix(&format!("({c})")).unwrap_or(label).trim();
        (c.is_ascii_alphabetic() && NO_LABELS.contains(&label.to_lowercase().as_str())).then_some(c)
    })
}

/// The key that says no to a question on the screen of `shared` now: one the cursor stands behind, while the shell has no hook up
/// and nobody typed. None for a secret (`Password:`), or with a program in front that reports its state.
fn now(shared: &Shared) -> Option<char> {
    let before = shared.settled(|e| (!e.asks()).then(|| e.before_cursor()).flatten(), |b| b.clone()).flatten()?;
    no_key(&before)
}

/// Whether the screen of `shared` shows a question [`skip`] would say no to, for the status ([`super::local::Status::start_ask`]),
/// which says it only while the hook is not up. Takes the screen alone, none of the other locks.
pub fn asks(shared: &Shared) -> bool {
    now(shared).is_some()
}

/// The `skip_ask` op: whether the screen shows such a question now (`asks`), and with `go` its no is typed (`sent`). Only while
/// the hook is not up, nobody typed into the terminal and no program reports a state; checked again under the locks a reply
/// takes. Enter goes behind the key where the program reads a line (the terminal driver collects lines; always on Windows,
/// whose PowerShell and `read -p` of Git Bash read lines): one that reads a key gets the key alone, so that no Enter is left
/// over for what comes next.
pub fn skip(shared: &Shared, go: bool) -> Value {
    let no = json!({ "ok": true, "asks": false });
    if shared.typed_at.load(Ordering::Relaxed) != 0 {
        return no;
    }
    let Some(key) = now(shared) else { return no };
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    if line.hooked || ps.is_some() || shared.typed_at.load(Ordering::Relaxed) != 0 {
        return no;
    }
    if !go {
        return json!({ "ok": true, "asks": true });
    }
    let mut b = vec![key as u8];
    if cfg!(windows) || shared.collects_lines() {
        b.push(b'\r');
    }
    match reply::send(shared, &mut line, b) {
        Ok(()) => json!({ "ok": true, "asks": true, "sent": true }),
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::reply::tests::shared;

    #[test]
    fn the_questions_of_startup_files_say_their_no() {
        for q in [
            "[oh-my-zsh] Would you like to update? [Y/n] ",
            "[oh-my-zsh] Would you like to update? [Y/n]",
            "[Oh My Bash] Would you like to check for updates? [Y/n]: ",
            "Start tmux? [y/N]",
            "Continue (y/n)? ",
            "Overwrite? (yes/no)：",
            "Proceed [YES/NO]?",
            "Delete the file [Y,N]?",
            "要更新吗？[Y/n] ",
        ] {
            assert_eq!(no_key(q), Some('n'), "{q:?}");
        }
        for not in ["", "$ ", "❯", "Password:", "[y/n] was asked earlier, then: ok", "y/n", "Pick one [1/2]", "(n)"] {
            assert_eq!(no_key(not), None, "{not:?}");
        }
    }

    #[test]
    fn a_powershell_choice_takes_the_letter_of_its_no() {
        let cases = [
            (r#"[Y] Yes  [A] Yes to All  [N] No  [L] No to All  [S] Suspend  [?] Help (default is "Y"): "#, 'N'),
            (r#"[D] Do not run  [R] Run once  [S] Suspend  [?] Help (default is "D"):"#, 'D'),
            (r#"[V] Never run  [D] Do not run  [R] Run once  [A] Always run  [?] Help (default is "D"): "#, 'D'),
            ("[Y] 是(Y)  [A] 全是(A)  [N] 否(N)  [L] 全否(L)  [S] 暂停(S)  [?] 帮助 (默认值为“Y”):", 'N'),
            ("[D] 不运行(D)  [R] 运行一次(R)  [S] 暂停(S)  [?] 帮助 (默认值为“D”):", 'D'),
        ];
        for (q, key) in cases {
            assert_eq!(no_key(q), Some(key), "{q:?}");
        }
        // No default at the end, or no choice that says no: not such a question.
        for not in ["[N] No  [Y] Yes", r#"[R] Run once  [S] Suspend (default is "R"):"#, r#"[NO] No (default is "NO")"#] {
            assert_eq!(no_key(not), None, "{not:?}");
        }
    }

    #[test]
    fn the_no_goes_only_before_the_hook_and_only_once_asked_for() {
        let (sh, mut rx) = shared();
        sh.emu.lock().unwrap().feed(b"[oh-my-zsh] Would you like to update? [Y/n] ");
        // Looked at only: nothing goes.
        assert_eq!(skip(&sh, false), json!({"ok": true, "asks": true}));
        assert!(rx.try_recv().is_err());
        assert!(asks(&sh));
        // The key alone: this pty collects no lines.
        assert_eq!(skip(&sh, true), json!({"ok": true, "asks": true, "sent": true}));
        let want: &[u8] = if cfg!(windows) { b"n\r" } else { b"n" };
        assert_eq!(rx.try_recv().unwrap(), want);
        // Once the hook is up the question is the person's.
        sh.shell.lock().unwrap().hooked = true;
        assert_eq!(skip(&sh, true), json!({"ok": true, "asks": false}));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_person_who_typed_answers_it_alone() {
        let (sh, mut rx) = shared();
        sh.emu.lock().unwrap().feed(b"Start tmux? [y/N] ");
        sh.note_typed();
        assert_eq!(skip(&sh, true), json!({"ok": true, "asks": false}));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn no_question_or_text_behind_the_cursor_is_left_alone() {
        for screen in [&b"$ "[..], b"Password: ", b"Update? [Y/n] \x1b[s later\x1b[u", b"Update? [Y/n]\r\nworking..."] {
            let (sh, mut rx) = shared();
            sh.emu.lock().unwrap().feed(screen);
            assert_eq!(skip(&sh, true), json!({"ok": true, "asks": false}), "{:?}", String::from_utf8_lossy(screen));
            assert!(rx.try_recv().is_err());
        }
    }
}
