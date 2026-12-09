//! `rapp res card` and `rapp res toc` (session-resources spec §7, §17): what a program writes about a document, so that a
//! person on the phone reads that first. It comes from stdin and lies in the data root, never beside the document, and is
//! handed over with it. To the service it is a file like any other.

use crate::ipc;
use crate::out::Out;
use crate::res::{absolute, call, failure, own_term, why_word, CALL, HERE};
use crate::say::plain;
use rapp_conn::res::store;
use serde_json::{json, Value};
use std::io::{ErrorKind, IsTerminal, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Kind {
    Card,
    Toc,
}

/// Most characters of a card, blanks not counted, before its writer is told.
const CARD_CHARS: usize = 100;

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Card => "卡片",
            Kind::Toc => "大纲",
        }
    }

    /// What its name has behind that of the document. The app knows it by this and by the directory.
    fn end(self) -> &'static str {
        match self {
            Kind::Card => ".card.md",
            Kind::Toc => ".toc.md",
        }
    }

    /// Most bytes, and how people are told.
    fn most(self) -> (u64, &'static str) {
        match self {
            Kind::Card => (64 << 10, "64 KB"),
            Kind::Toc => (1 << 20, "1 MB"),
        }
    }
}

/// All of `input`, or the line that says why not.
fn read(kind: Kind, input: impl Read) -> Result<String, String> {
    let (word, (most, told)) = (kind.word(), kind.most());
    let mut bytes = Vec::new();
    input.take(most + 1).read_to_end(&mut bytes).map_err(|_| "标准输入读不了".to_string())?;
    if bytes.len() as u64 > most {
        return Err(format!("{word}太大，最多 {told}"));
    }
    let text = String::from_utf8(bytes).map_err(|_| "内容不是 UTF-8 的文字".to_string())?;
    if text.trim().is_empty() {
        return Err(nothing(kind));
    }
    Ok(text)
}

fn nothing(kind: Kind) -> String {
    format!("没有内容，{}要从标准输入传进来", kind.word())
}

/// What the writer of a card that is too long is told.
fn too_long(kind: Kind, text: &str) -> Option<String> {
    let n = text.chars().filter(|c| !c.is_whitespace()).count();
    (kind == Kind::Card && n > CARD_CHARS).then(|| format!("卡片有 {n} 字，最好不超过 {CARD_CHARS} 字"))
}

/// The companions are all below this directory.
fn cards(root: &Path) -> PathBuf {
    rapp_net::config::files(root).join("cards")
}

/// Where the companion of `doc` (links followed) is.
fn place(root: &Path, doc: &str, kind: Kind) -> Result<PathBuf, &'static str> {
    // What following the links gives on Windows.
    let mut at = cards(root).join(store::below(doc.strip_prefix(r"\\?\").unwrap_or(doc))?).into_os_string();
    at.push(kind.end());
    Ok(at.into())
}

/// The data root of the service that answers: the one above the `local/` its token was read from.
fn data_root() -> Option<PathBuf> {
    let local = std::path::absolute(ipc::local_dir()).ok()?;
    local.parent().filter(|root| rapp_net::config::local(root) == local).map(PathBuf::from)
}

/// Puts `text` at `at` (`place`), whole or not at all.
fn write(root: &Path, at: &Path, text: &str) -> anyhow::Result<()> {
    store::private_dir(&cards(root))?;
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    rapp_net::config::write_private(at, text.as_bytes()).inspect_err(|_| {
        // The temporary file it writes first, which it may leave behind.
        let _ = std::fs::remove_file(at.with_extension("tmp"));
    })
}

/// Why `write` failed, as people are told.
fn unwritten(e: &anyhow::Error) -> String {
    match e.downcast_ref().map(std::io::Error::kind) {
        Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => "本机的磁盘满了，腾出空间再试".into(),
        // That of the document fits, but not with the end.
        Some(ErrorKind::InvalidFilename) => failure("bad name", HERE).1,
        _ => failure("cannot write", HERE).1,
    }
}

/// Hands over `paths`, the first of which people know as `name`: how it is on the list. Skipped, it ends the program.
async fn add(out: Out, term: &str, paths: &[&str], name: &str) -> Value {
    let r = call(out, json!({"cmd":"res_add","term":term,"paths":paths}), HERE).await;
    if let Some(s) = r["skipped"].as_array().into_iter().flatten().find(|s| s["path"] == paths[0]) {
        out.fail("skipped", &format!("{name}：{}", why_word(s["why"].as_str().unwrap_or(""))), None);
    }
    r["added"][0].clone()
}

pub async fn run(out: Out, kind: Kind, file: String) {
    let Some(term) = own_term() else { out.fail("usage", "只能在 rApp 的终端里用", None) };
    let stdin = std::io::stdin();
    // Nobody is going to type it.
    let text = if stdin.is_terminal() { Err(nothing(kind)) } else { read(kind, stdin.lock()) };
    let text = text.unwrap_or_else(|line| out.fail("usage", &line, None));
    let Some(root) = data_root() else { out.fail("failed", "找不到 rApp 的数据目录", None) };

    // The document alone first: the service says whether it may be handed over, and where its links lead, before anything
    // is written.
    let doc = add(out, &term, &[&absolute(&file)], &plain(&file)).await;
    let doc = doc["path"].as_str().unwrap_or("");
    let at = place(&root, doc, kind).unwrap_or_else(|_| out.fail("failed", &failure("bad name", HERE).1, None));
    if let Err(e) = write(&root, &at, &text) {
        out.fail("failed", &unwritten(&e), None);
    }
    // The document last, so it stays longer than the companion when the list is full.
    let added = add(out, &term, &[&at.to_string_lossy(), doc], kind.word()).await;
    if elsewhere(&term, &added["path"]).await {
        let line = if linked_out(&root, added["path"].as_str().unwrap_or("")) {
            format!("数据目录里的 files 链接到了别处，rApp 里不会显示{}", kind.word())
        } else {
            "本机的 rApp 服务还在用原来的数据目录，重开 rApp 再试".into()
        };
        out.fail("failed", &line, None);
    }
    if let Some(line) = too_long(kind, &text) {
        out.progress(&line);
    }
    out.ok(json!({"path": added["path"], "addr": added["addr"], "file": doc}), &plain(added["addr"].as_str().unwrap_or("")));
}

/// Whether the service says that `path`, just handed over, is not in its data root: the app would not know the file for a
/// companion. So it is when a link leads out of there (`linked_out`), and when the data directory has been moved: the token
/// is in the new one too, and until the service is started again it is still in the old one.
async fn elsewhere(term: &str, path: &Value) -> bool {
    let Ok(l) = ipc::call(json!({"cmd":"res_ls","term":term}), CALL).await else { return false };
    l["items"].as_array().into_iter().flatten().any(|i| i["path"] == *path && i["own"] != true)
}

/// Whether `path` (links followed), written below `root`, is not there: `files` or `cards` is a link. Starting the service
/// again would not help.
fn linked_out(root: &Path, path: &str) -> bool {
    std::fs::canonicalize(root).is_ok_and(|root| !Path::new(path).starts_with(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_companion_is_under_the_path_of_its_document() {
        let at = |doc: &str, kind| place(Path::new("/d"), doc, kind);
        let under = |rest: &str| Ok(Path::new("/d/files/cards").join(rest));
        assert_eq!(at("/t/a b.md", Kind::Card), under("t/a b.md.card.md"));
        assert_eq!(at("/t/a b.md", Kind::Toc), under("t/a b.md.toc.md"));
        assert_eq!(at(r"C:\a\b.md", Kind::Card), under("C/a/b.md.card.md"));
        assert_eq!(at(r"\\?\C:\a\b.md", Kind::Card), under("C/a/b.md.card.md"));
        assert!(at("", Kind::Card).is_err() && at("/t/../a", Kind::Card).is_err());
    }

    #[test]
    fn the_text_is_taken_up_to_its_size() {
        for kind in [Kind::Card, Kind::Toc] {
            let most = kind.most().0 as usize;
            assert_eq!(read(kind, &*vec![b'x'; most]).map(|t| t.len()), Ok(most));
            assert!(read(kind, &*vec![b'x'; most + 1]).is_err());
            // No end of it is waited for.
            assert!(read(kind, std::io::repeat(b'x')).is_err());
        }
        assert_eq!(read(Kind::Card, " 结论\n".as_bytes()), Ok(" 结论\n".into()), "as it came");
    }

    #[test]
    fn why_it_was_not_written_is_told() {
        // As `write_private` gives it.
        let told = |kind: ErrorKind| unwritten(&anyhow::Error::from(std::io::Error::from(kind)).context("write x"));
        assert_eq!(told(ErrorKind::StorageFull), "本机的磁盘满了，腾出空间再试");
        assert_eq!(told(ErrorKind::PermissionDenied), "写不进本机的数据目录");
        // The document has a name that just fits; with the end it does not.
        #[cfg(unix)]
        {
            let t = tempfile::tempdir().unwrap();
            let at = place(t.path(), &format!("/t/{}.md", "a".repeat(250)), Kind::Card).unwrap();
            assert_eq!(unwritten(&write(t.path(), &at, "x").unwrap_err()), "这个文件名在本机存不了");
            assert_eq!(std::fs::read_dir(at.parent().unwrap()).unwrap().count(), 0);
        }
    }

    #[test]
    fn what_cannot_be_written_leaves_the_old_one_and_no_part() {
        let t = tempfile::tempdir().unwrap();
        let at = place(t.path(), "/t/a.md", Kind::Card).unwrap();
        write(t.path(), &at, "old").unwrap();
        // A directory is in the way of the other one.
        let toc = place(t.path(), "/t/a.md", Kind::Toc).unwrap();
        std::fs::create_dir_all(toc.join("x")).unwrap();
        assert!(write(t.path(), &toc, "new").is_err());
        let mut names: Vec<_> = std::fs::read_dir(at.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["a.md.card.md", "a.md.toc.md"]);
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "old");
    }
}
