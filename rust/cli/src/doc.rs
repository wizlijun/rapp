//! `rapp doc` (live documents step 2 spec §10): what an agent on this computer does with a document a person reads on another
//! device: keeps it open for them, reads their notes and answers them, changes a paragraph, sees what they changed, and goes
//! back to an older version. All of it goes through the local service, as what the devices ask does.
//! What is quoted from a document and what a person wrote are told apart: neither is an instruction by itself.

use crate::center::local_time;
use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::res::{failure, own_term, CALL, HERE};
use crate::say::{columns, plain};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// How long `edit` and `restore` wait for a repository, or a file, that is busy, and how often they try.
const BUSY: Duration = Duration::from_secs(30);
const AGAIN: Duration = Duration::from_secs(1);
/// The longest name after `--by`.
const NAME: usize = 64;
/// The most text of one `doc_up` piece: one line of a request holds 64 KB (step 3 spec §5.2).
const PIECE: usize = 48 * 1024;
/// How long a command waits for the service: it may wait 30 seconds for a person to let go, and another computer longer
/// (step 3 spec §5.4, §6.3).
const DOC_CALL: Duration = Duration::from_secs(100);
/// The most a whole document may be.
const MOST_DOC: usize = 2 * 1024 * 1024;
/// How often a whole document is sent again when its pieces did not come together.
const RESEND: usize = 3;

#[derive(Debug, PartialEq)]
pub enum What {
    Open { file: String },
    Close { file: String },
    Ls,
    Notes { file: String, all: bool },
    Reply { file: String, which: Which, by: Option<String> },
    Done { file: String, which: Which, say: Option<String>, by: Option<String> },
    Edit { file: String, base: Option<String>, by: Option<String> },
    Diff { file: String },
    Log { file: String },
    Restore { file: String, n: u64, by: Option<String> },
    /// Step 3 (spec §5.1): the whole document, here or `on` another computer.
    Get { file: String, on: Option<String>, rev: Option<String>, plain: bool },
    Put { file: String, base: String, on: Option<String>, by: Option<String>, exact: bool },
    /// `ls --on`: the documents another computer keeps open.
    LsOn { on: String },
    /// `diff --from`: two versions compared (§9.2).
    Compare { file: String, from: u64, to: Option<u64>, on: Option<String> },
}

/// A note: its number in the list whose `note_rev` begins with `at`, or its key.
#[derive(Debug, PartialEq)]
pub enum Which {
    No { no: usize, at: String },
    Key(String),
}

/// `rapp doc …`, each with `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (mut json, mut all, mut plain, mut exact) = (false, false, false, false);
    let (mut at, mut say, mut base, mut by) = (None, None, None, None);
    let (mut on, mut rev, mut from, mut to) = (None, None, None, None);
    let mut words: Vec<&String> = vec![];
    let verb = args.iter().find(|a| !a.starts_with("--")).map(String::as_str).unwrap_or_default();
    let mut i = 0;
    while let Some(a) = args.get(i) {
        i += 1;
        let place = match (a.as_str(), verb) {
            ("--json", _) => {
                json = true;
                continue;
            }
            ("--all", "notes") => {
                all = true;
                continue;
            }
            ("--plain", "get") => {
                plain = true;
                continue;
            }
            ("--exact", "put") => {
                exact = true;
                continue;
            }
            ("--on", "get" | "put" | "ls" | "diff") => &mut on,
            ("--rev", "get") => &mut rev,
            ("--from", "diff") => &mut from,
            ("--to", "diff") => &mut to,
            ("--at", "reply" | "done") => &mut at,
            ("--say", "done") => &mut say,
            ("--base", "edit" | "put") => &mut base,
            ("--by", "reply" | "done" | "edit" | "restore" | "put") => &mut by,
            (flag, _) if flag.starts_with("--") => return Err(format!("不认识的选项：{flag}")),
            _ => {
                words.push(a);
                continue;
            }
        };
        *place = Some(args.get(i).filter(|v| !v.trim().is_empty()).ok_or(format!("{a} 后面要写内容"))?.clone());
        i += 1;
    }
    if let Some(b) = &by {
        if b.trim().to_lowercase().starts_with("human:") {
            return Err("--by 不能写成人：human: 开头的是人".into());
        }
        if b.chars().count() > NAME || b.chars().any(char::is_control) {
            return Err(format!("--by 要写一个名字，不超过 {NAME} 个字"));
        }
    }
    let Some((_, rest)) = words.split_first() else { return Err("要写 open、close、ls、notes、reply、done、get、put、edit、diff、log 或 restore".into()) };
    let most = match verb {
        "ls" => 0,
        "open" | "close" | "notes" | "edit" | "diff" | "log" | "get" | "put" => 1,
        "reply" | "done" | "restore" => 2,
        other => return Err(format!("不认识的命令：doc {other}")),
    };
    if let Some(extra) = rest.get(most) {
        return Err(format!("多写了：{extra}"));
    }
    let file = if most == 0 { String::new() } else { rest.first().ok_or("要写文件")?.to_string() };
    let second = rest.get(1).map(|s| s.as_str());
    let which = || {
        let s = second.ok_or("要写编号：先运行 rapp doc notes 看")?;
        match s.parse() {
            // A key has a time in it.
            Ok(no) if s.len() < 6 => Ok(Which::No { no, at: at.clone().ok_or("用编号要带 --at，rapp doc notes 的最后一行里有")? }),
            _ => Ok::<Which, String>(Which::Key(s.into())),
        }
    };
    let what = match verb {
        "open" => What::Open { file },
        "close" => What::Close { file },
        "notes" => What::Notes { file, all },
        "reply" => What::Reply { file, which: which()?, by },
        "done" => What::Done { file, which: which()?, say, by },
        "edit" => What::Edit { file, base, by },
        "get" => What::Get { file, on, rev, plain },
        "put" => What::Put { file, base: base.ok_or("要带 --base：先运行 rapp doc get <文件>，它最后一行写着 rev")?, on, by, exact },
        "diff" if from.is_some() => {
            let n = |v: &str| v.parse::<u64>().map_err(|_| format!("第几版要写数字：{v}"));
            What::Compare { file, from: n(from.as_deref().unwrap_or_default())?, to: to.as_deref().map(n).transpose()?, on }
        }
        "diff" if to.is_some() => return Err("--to 要和 --from 一起用".into()),
        "diff" if on.is_some() => return Err("--on 要和 --from 一起用：「上次以来人改了什么」只在本机".into()),
        "diff" => What::Diff { file },
        "log" => What::Log { file },
        "restore" => {
            let n = second.ok_or("要写第几版：先运行 rapp doc log 看")?;
            What::Restore { file, n: n.parse().map_err(|_| format!("第几版要写数字：{n}"))?, by }
        }
        _ => match on {
            Some(on) => What::LsOn { on },
            None => What::Ls,
        },
    };
    Ok((what, json))
}

/// Why the service did not do it, as `(code, line)`.
fn word(r: &Value) -> (&'static str, String) {
    let line = |code, s: &str| (code, s.to_string());
    match (r["error"].as_str().unwrap_or(""), r["why"].as_str().unwrap_or("")) {
        ("component_off", _) => line("refused", "本机没有打开「实时文档」：在 rApp 的组件页里打开"),
        ("write_off", _) => line("refused", "本机的「实时文档」只能看：要改，请人在它的设置里打开「允许在我的设备上批注和修改」"),
        ("unwritable", "vault") => line("refused", "这篇是原始资料，只能看"),
        ("unwritable", "git_version") => line("refused", "那一版里有 Git 冲突记号，不能退回"),
        ("unwritable", "git") => line("refused", "文件里有 Git 冲突记号，先解决冲突"),
        ("unwritable", "kind") => line("refused", "这不是能改的文档"),
        ("unwritable", "too_big") | ("too big", _) => line("refused", "文档太大了，最多 2 MB"),
        ("unwritable", "fence") => line("refused", "批注文件里有没关上的代码围栏，先在电脑上改好"),
        ("unwritable", "link") => line("refused", "这个文件还有别的名字（硬链接），不能这样改"),
        ("unwritable", "owner") => line("refused", "这个文件不是当前用户的，不能改"),
        ("unwritable", "readonly") => line("refused", "这个文件设成了只读，不能改"),
        ("unwritable", "fs") => line("refused", "这个磁盘不支持安全地改文件，直接改它吧"),
        ("unwritable", _) | ("denied", _) => line("refused", "这个位置的文件不能动"),
        ("not text", _) => line("refused", "这不是文本文件"),
        ("no version", _) => line("gone", "这一版已经清掉了"),
        ("no base", _) => line("gone", "这一版电脑上没有留：先 rapp doc get 再改"),
        ("stale", _) => line("stale", "文件已经变了，--exact 不合并：先 rapp doc get 再改"),
        ("moved", _) => {
            let to = plain(r["to"]["name"].as_str().filter(|n| !n.is_empty()).or(r["to"]["device"].as_str()).unwrap_or("另一台电脑"));
            let arg = if to.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) { to.clone() } else { format!("'{}'", to.replace('\'', "'\\''")) };
            ("moved", format!("这篇现在以 {to} 为主，用 --on {arg} 交"))
        }
        ("gone", _) | ("no file" | "not a file", _) => line("gone", "没有这个文件"),
        ("no_note", _) => line("no_note", "没有这条批注，重新运行 rapp doc notes 看"),
        ("not open", _) => line("failed", "这篇没有登记过"),
        ("too many", _) => line("failed", "最多登记 32 篇，先用 rapp doc close 取消几篇"),
        ("full", _) => line("no_space", "磁盘满了，或者旧版本占满了 500 MB，先不收新的修改"),
        // Not the 2 of a wrong command line, nor of a conflict: asked again the same way, it is refused again.
        ("bad_args", _) => line("failed", "内容不对：是空的，或者太长（一次最多 32 KB）"),
        ("not ready", _) => line("timeout", "「实时文档」正在启动，等一会再试"),
        ("unknown cmd" | "unknown op", _) => line("unsupported", "本机的 rApp 服务太旧，升级后再用"),
        (e, _) => failure(e, HERE),
    }
}

/// One line of a person or a document, with nothing in it that moves the cursor.
fn lines_of(text: &str) -> Vec<String> {
    text.split('\n').map(plain).collect()
}

/// `head` and `text` behind it, the lines after the first set in as far.
fn said(head: &str, text: &str) -> String {
    let lines = lines_of(text);
    let mut out = format!("{head}{}\n", lines[0]);
    for l in &lines[1..] {
        out += &format!("      {l}\n");
    }
    out
}

/// The notes in the order of their short numbers: each, and behind it what was asked on. None: it is not one of those.
fn numbered(r: &Value) -> Vec<(&Value, Option<&Value>)> {
    let items = r["items"].as_array().into_iter().flatten();
    items.flat_map(|i| std::iter::once((i, None)).chain(i["asks"].as_array().into_iter().flatten().map(move |a| (i, Some(a))))).collect()
}

/// Whether it waits for an agent: a question with no answer, or a note that nobody has seen to.
fn waits(i: &Value, ask: Option<&Value>) -> bool {
    let open = |q: &Value| q["answer"].is_null() && !matches!(q["status"].as_str(), Some("answered" | "adopted" | "closed"));
    match ask {
        _ if i["folded"] == true => false,
        Some(a) => open(a),
        None if i["kind"] == "note" => i["done"] != true,
        // One that is only marked.
        None if i["kind"] == "mark" => false,
        None => open(i),
    }
}

/// `path` as one word of a shell.
fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// What `notes` prints; without `all` only what waits for an agent, with the notes it belongs to.
fn listing(r: &Value, path: &str, all: bool) -> String {
    let list = numbered(r);
    if list.is_empty() {
        return "没有批注".into();
    }
    let mut out = String::new();
    let mut of: Option<&Value> = None;
    let shown = |i: &Value| all || list.iter().any(|(o, a)| std::ptr::eq(*o, i) && waits(o, *a));
    for (no, (i, ask)) in list.iter().enumerate().map(|(n, x)| (n + 1, x)) {
        // A question that was answered is shown for what was asked on.
        if !shown(i) || ask.is_some_and(|a| !all && !waits(i, Some(a))) {
            continue;
        }
        let q = ask.unwrap_or(i);
        let mut head = format!("{no}  {}", match (ask, i["kind"].as_str()) {
            (Some(_), _) => "追问",
            (_, Some("note")) => "记录",
            (_, Some("mark")) => "高亮",
            _ => "提问",
        });
        if !of.is_some_and(|o| std::ptr::eq(o, *i)) {
            of = Some(i);
            let heading = plain(i["heading"].as_str().unwrap_or_default());
            if !heading.is_empty() {
                head += &format!("  「{heading}」");
            }
            if let Some(l) = i["line"].as_u64() {
                head += &format!("  第 {l} 行");
            }
            match i["state"].as_str() {
                Some("dangling") => head += "  原文已经变了",
                Some("waiting") => head += "  还没写进文件",
                _ => {}
            }
        }
        if i["done"] == true && ask.is_none() {
            head += "  已改好";
        }
        if i["folded"] == true || q["status"] == "closed" {
            head += "  已关掉";
        }
        out += &format!("{head}\n");
        if ask.is_none() {
            out += "原文：\n";
            for l in lines_of(i["quote"].as_str().unwrap_or_default()) {
                out += &format!("> {l}\n");
            }
        }
        if let Some(text) = q["text"].as_str().filter(|t| !t.is_empty()) {
            out += &said("批注：", text);
        }
        if let Some(a) = q["answer"].as_object() {
            let by = plain(a.get("by").and_then(Value::as_str).unwrap_or_default());
            let by = if by.is_empty() { String::new() } else { format!("（{by}）") };
            out += &said(&format!("回答{by}："), a.get("text").and_then(Value::as_str).unwrap_or_default());
        }
        out += "\n";
    }
    if out.is_empty() {
        return format!("没有要处理的批注（带 --all 看全部 {} 条）", list.len());
    }
    let (path, at) = (quoted(path), at_of(r));
    out + &format!("回答：rapp doc reply {path} <编号> --at {at}（内容从标准输入给）；改好了：rapp doc done {path} <编号> --at {at}")
}

/// What `--at` says of a list: which notes it has, in which order, and how they were. The order goes by the text of the
/// document, which may change with no note changing.
fn at_of(r: &Value) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    r["note_rev"].as_str().hash(&mut h);
    for (i, ask) in numbered(r) {
        ask.unwrap_or(i)["key"].as_str().hash(&mut h);
    }
    format!("{:08x}", h.finish() as u32)
}

/// The key of the note `which` in the list `r`; `Err` as [`word`].
fn key_of(r: &Value, which: &Which) -> Result<String, (&'static str, String)> {
    let (no, at) = match which {
        Which::Key(k) => return Ok(k.clone()),
        Which::No { no, at } => (*no, at),
    };
    if *at != at_of(r) {
        return Err(("changed", "批注已经变了，编号可能对不上：重新运行 rapp doc notes 看，再回答".into()));
    }
    let it = no.checked_sub(1).and_then(|n| numbered(r).get(n).map(|(i, a)| a.unwrap_or(i)["key"].as_str().unwrap_or_default().to_string()));
    it.ok_or(("no_note", format!("没有第 {no} 条，重新运行 rapp doc notes 看")))
}

/// The `edit` of a request, from what stdin says.
fn edit_of(input: &str) -> Result<Value, String> {
    const SHAPE: &str = r#"标准输入要是一个 JSON：{"old":"现在的那一段","new":"改成什么","heading":"小节","before":"前一段","after":"后一段"}，后三个可以不写"#;
    let Ok(Value::Object(o)) = serde_json::from_str(input) else { return Err(SHAPE.into()) };
    let known = ["old", "new", "heading", "before", "after"];
    let fits = o.iter().all(|(k, v)| known.contains(&k.as_str()) && v.is_string());
    if !fits || !o.contains_key("new") || o.get("old").is_none_or(|v| v.as_str().unwrap_or_default().trim().is_empty()) {
        return Err(SHAPE.into());
    }
    Ok(known.iter().map(|k| (k.to_string(), o.get(*k).cloned().unwrap_or(json!("")))).collect::<serde_json::Map<_, _>>().into())
}

/// What a person changed, as `diff` prints it.
fn changes(r: &Value) -> String {
    let mut out = String::new();
    for c in r["changes"].as_array().into_iter().flatten() {
        let by = plain(c["by"].as_str().unwrap_or("?"));
        let heading = plain(c["heading"].as_str().unwrap_or_default());
        let heading = if heading.is_empty() { String::new() } else { format!("  「{heading}」") };
        out += &format!("第 {} 版  {}  {by}{heading}\n", c["n"], local_time(c["at"].as_u64().unwrap_or(0)));
        if c["how"] == "restore" {
            out += "整篇退回到以前的一版，请重新读这个文件\n\n";
            continue;
        }
        for (mark, side) in [("- ", &c["old"]), ("+ ", &c["new"])] {
            for l in side.as_str().filter(|s| !s.is_empty()).map(lines_of).into_iter().flatten() {
                out += &format!("{mark}{l}\n");
            }
        }
        out += "\n";
    }
    if out.is_empty() { "上次看过以后，没有人改过".into() } else { out.trim_end().into() }
}

fn versions(r: &Value) -> String {
    let mut rows = vec![["版本", "时间", "谁改的", "改了哪里", "大小"].map(String::from).to_vec()];
    for v in r["rows"].as_array().into_iter().flatten() {
        rows.push(vec![v["n"].to_string(), local_time(v["at"].as_u64().unwrap_or(0)), who_of(v), where_of(v), format!("{} 字节", v["bytes"])]);
    }
    if rows.len() == 1 { "还没有留下版本".into() } else { columns(&rows).trim_end().into() }
}

/// Who made a version, as `log` prints it (step 3 spec §8.3).
fn who_of(v: &Value) -> String {
    let by = match (v["how"].as_str(), v["by"].as_str()) {
        (Some("merge"), Some("rApp")) => "自动补回".to_string(),
        (_, Some(b)) => plain(b),
        (_, None) => "在电脑上改的".into(),
    };
    let by = if v["how"] == "restore" { format!("{by}（退回）") } else { by };
    let place: Vec<String> = ["term", "from"].iter().filter_map(|k| v[*k].as_str()).filter(|s| !s.is_empty()).map(plain).collect();
    if place.is_empty() { by } else { format!("{by}（{}）", place.join(" · ")) }
}

/// Which parts a version changed: the first heading, and how many more.
fn where_of(v: &Value) -> String {
    let parts = v["parts"].as_array().cloned().unwrap_or_default();
    let Some(first) = parts.first() else { return String::new() };
    let heading = plain(first["heading"].as_str().unwrap_or_default());
    let head = if heading.is_empty() { "开头".to_string() } else { format!("「{heading}」") };
    let more = parts.len() - 1 + v["more"].as_u64().unwrap_or(0) as usize;
    if more == 0 { head } else { format!("{head}等 {} 处", more + 1) }
}

/// Two versions compared, `- ` and `+ ` (step 3 spec §9.2).
fn compared(r: &Value) -> String {
    let sum = &r["sum"];
    let mut out = format!("第 {} 版 → 第 {} 版：改了 {} 段，加了 {} 段，删了 {} 段\n", r["from"], r["to"], sum["changed"], sum["added"], sum["removed"]);
    let mut last: Option<String> = None;
    for p in r["parts"].as_array().into_iter().flatten().filter(|p| p["do"] != "same") {
        let heading = plain(p["heading"].as_str().unwrap_or_default());
        if last.as_deref() != Some(heading.as_str()) {
            out += &format!("\n「{}」\n", if heading.is_empty() { "开头" } else { &heading });
            last = Some(heading);
        }
        for (mark, side) in [("- ", &p["a"]), ("+ ", &p["b"])] {
            for l in side.as_str().map(lines_of).into_iter().flatten() {
                out += &format!("{mark}{l}\n");
            }
        }
    }
    if last.is_none() { "两版一样".into() } else { out.trim_end().into() }
}

/// What a whole document that did not get in clashed with: each place, as the command prints it.
fn clashes(r: &Value) -> String {
    let all = r["clashes"].as_array().cloned().unwrap_or_default();
    let more = if r["more_than"] == true { "还有更多，" } else { "" };
    let mut out = format!("没有写进去：有 {} 处和别人改的是同一句（{more}一个字都没写）。重新 rapp doc get，在新的上面改，再交。\n", all.len());
    for c in &all {
        let heading = plain(c["heading"].as_str().unwrap_or_default());
        out += &format!("\n「{}」\n", if heading.is_empty() { "开头" } else { &heading });
        for (what, k) in [("原来", "was"), ("你的", "mine"), ("现在", "now")] {
            let text = c[k].as_str().unwrap_or_default();
            out += &format!("{what}：{}\n", if text.is_empty() { "（没有）".to_string() } else { lines_of(text).join("\n      ") });
        }
    }
    out.trim_end().into()
}

fn opened(r: &Value) -> String {
    let mut rows = vec![["文档", "终端", "上次改动"].map(String::from).to_vec()];
    for d in r["docs"].as_array().into_iter().flatten() {
        let of = |k: &str| plain(d[k].as_str().unwrap_or_default());
        rows.push(vec![of("path"), if of("title").is_empty() { "—".into() } else { of("title") }, local_time(d["at"].as_u64().unwrap_or(0))]);
    }
    if rows.len() == 1 { "没有登记文档".into() } else { columns(&rows).trim_end().into() }
}

/// `file` from where this runs, links followed as far as it is there.
fn absolute(file: &str) -> String {
    let p = std::fs::canonicalize(file).or_else(|_| std::path::absolute(file)).unwrap_or_else(|_| file.into());
    rapp_net::res_addr::plain_drive(&p.to_string_lossy()).to_string()
}

/// Sends `cmd`; a reply that is not `ok` is told and ends the program.
async fn ask(out: Out, cmd: Value) -> Value {
    let r = raw(out, cmd).await;
    if r["ok"] != true {
        let (code, line) = word(&r);
        out.fail(code, &line, None);
    }
    r
}

async fn raw(out: Out, cmd: Value) -> Value {
    let begun = Instant::now();
    match ipc::call(cmd, DOC_CALL).await {
        Ok(r) => r,
        // It was asked, and said nothing all that while.
        Err(Gone) if begun.elapsed() + Duration::from_secs(1) >= DOC_CALL => out.fail("timeout", "等了太久没有回答，不知道写进去没有：先 rapp doc get 看看", None),
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    }
}

/// [ask] of a command `on` another computer, when there is one: what that one lacks is told as of that one.
async fn ask_on(out: Out, cmd: Value, on: Option<&str>) -> Value {
    let r = raw(out, cmd).await;
    if r["ok"] != true {
        fail_on(out, &r, on);
    }
    r
}

/// Ends the program with why `r` was refused.
fn fail_on(out: Out, r: &Value, on: Option<&str>) -> ! {
    let (code, line) = match (on, r["error"].as_str().unwrap_or_default()) {
        (Some(_), "not open") => ("failed", "那台电脑没有登记这篇：先在那台电脑上 rapp doc open".to_string()),
        (Some(_), "unknown op" | "unknown cmd" | "old version") => ("unsupported", "那台电脑的 rApp 要升级".to_string()),
        (Some(on), "unknown name") => ("no_device", format!("不认识这台设备：{}", plain(on))),
        (Some(_), "offline" | "unsure" | "no key") => ("offline", "那台电脑现在连不上".to_string()),
        (Some(_), "component_off") => ("refused", "那台电脑没有打开「实时文档」".to_string()),
        (Some(_), "write_off") => ("refused", "那台电脑的「实时文档」只能看：要改，请人在它的设置里打开「允许在我的设备上批注和修改」".to_string()),
        _ => word(r),
    };
    out.fail(code, &line, None)
}

/// `text` cut in pieces of at most [PIECE] bytes as JSON writes them (a quote is two, a line end too), where letters end,
/// each with where it begins.
fn pieces(text: &str) -> Vec<(usize, &str)> {
    let json_len = |c: char| match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    };
    let (mut out, mut at, mut size) = (vec![], 0, 0);
    for (i, c) in text.char_indices() {
        if size + json_len(c) > PIECE {
            out.push((at, &text[at..i]));
            (at, size) = (i, 0);
        }
        size += json_len(c);
    }
    if at < text.len() {
        out.push((at, &text[at..]));
    }
    out
}

/// `put`: the whole document in pieces, then the change; one the device is busy with is asked again for a while, and one
/// whose pieces did not come together is sent again. The answer as it is when it is not one of those.
async fn put_whole(out: Out, text: &str, (base, exact): (&str, bool), cmd: &dyn Fn(&str, Value) -> Value, on: Option<&str>) -> Value {
    let mid = new_mid();
    let end = Instant::now() + wait();
    for _ in 0..RESEND {
        let up = format!("u_{}", rapp_net::crypto::random_hex(12));
        for (at, piece) in pieces(text) {
            let r = raw(out, cmd("doc_up", json!({"up": up, "at": at, "text": piece}))).await;
            if r["ok"] != true {
                fail_on(out, &r, on);
            }
        }
        let whole = json!({"up": up, "size": text.len(), "rev": rapp_docs::rev(text.as_bytes())});
        loop {
            let r = raw(out, cmd("doc_put", json!({"mid": mid, "base": base, "whole": whole, "exact": exact}))).await;
            match r["error"].as_str() {
                Some("busy") if Instant::now() < end => tokio::time::sleep(AGAIN).await,
                Some("busy") => out.fail("still_busy", "这个仓库或文件一直有人在动，没有写进去，等一会再试", None),
                Some("bad_args") if r["why"] == "pieces" => break,
                _ => return r,
            }
        }
    }
    out.fail("failed", "交过去的内容对不上，重试了几次都不行", None)
}

/// The same for a change: one that finds the repository busy is asked again, as the same one, for a while.
async fn change(out: Out, cmd: Value) -> Value {
    let end = Instant::now() + wait();
    loop {
        let r = raw(out, cmd.clone()).await;
        match r["error"].as_str() {
            Some("busy") if Instant::now() < end => tokio::time::sleep(AGAIN).await,
            Some("busy") => out.fail("still_busy", "这个仓库或文件一直有人在动，没有写进去，等一会再试", None),
            Some("conflict") => {
                let now = r["now"].as_str().unwrap_or_default();
                let line = if now.trim().is_empty() {
                    "没有写进去：找不到要改的那一段，重新读这个文件".to_string()
                } else {
                    format!("没有写进去：那一段已经被改过了。现在是：\n{}", lines_of(now).iter().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n"))
                };
                out.fail_with("conflict", &line, json!({"now": now}))
            }
            _ if r["ok"] == true => return r,
            _ => {
                let (code, line) = word(&r);
                out.fail(code, &line, None)
            }
        }
    }
}

/// [`BUSY`]; tests have no such time.
fn wait() -> Duration {
    std::env::var("RAPP_DOC_WAIT_MS").ok().and_then(|v| v.parse().ok()).map_or(BUSY, Duration::from_millis)
}

/// A name for one change that no other has: asked again, it is the same one.
fn new_mid() -> String {
    format!("cli-{}", rapp_net::crypto::random_hex(12))
}

fn stdin() -> String {
    std::io::read_to_string(std::io::stdin()).unwrap_or_default()
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    // `cmd` for `file`, from the terminal this runs in.
    let of = |cmd: &str, file: &str, more: Value| {
        let mut v = json!({"cmd": cmd, "path": absolute(file), "term": own_term().unwrap_or_default()});
        v.as_object_mut().expect("just made").extend(more.as_object().expect("an object").clone());
        v
    };
    let by = |mut v: Value, by: Option<String>| {
        if let Some(b) = by {
            v["by"] = json!(b);
        }
        v
    };
    match what {
        What::Open { file } => {
            let cmd = of("doc_open", &file, json!({}));
            let r = ask(out, cmd.clone()).await;
            // Those who look at this terminal have it on their list too.
            if own_term().is_some() {
                let _ = ipc::call(json!({"cmd": "res_add", "term": cmd["term"], "paths": [cmd["path"]]}), CALL).await;
            }
            out.ok(r, "登记好了：一直留着每一版，终端结束了手机上也能看");
        }
        What::Close { file } => {
            let r = ask(out, of("doc_close", &file, json!({}))).await;
            out.ok(r, "取消登记了");
        }
        What::Ls => {
            let r = ask(out, json!({"cmd": "doc_list"})).await;
            let line = opened(&r);
            out.ok(r, &line);
        }
        What::Notes { file, all } => {
            let mut r = ask(out, of("doc_notes", &file, json!({}))).await;
            r["at"] = json!(at_of(&r));
            let line = listing(&r, &absolute(&file), all);
            out.ok(r, &line);
        }
        What::Reply { file, which, by: name } => {
            let text = stdin();
            if text.trim().is_empty() {
                out.fail("usage", "回答从标准输入给，现在是空的", None);
            }
            let act = json!({"do": "reply", "text": text.trim()});
            note(out, |c, more| by(of(c, &file, more), name.clone()), which, act).await;
        }
        What::Done { file, which, say, by: name } => {
            let act = json!({"do": "done", "text": say.unwrap_or_default()});
            note(out, |c, more| by(of(c, &file, more), name.clone()), which, act).await;
        }
        What::Edit { file, base, by: name } => {
            let edit = edit_of(&stdin()).unwrap_or_else(|line| out.fail("usage", &line, None));
            let cmd = of("doc_put", &file, json!({"mid": new_mid(), "base": base.unwrap_or_default(), "edit": edit}));
            let r = change(out, by(cmd, name)).await;
            let line = format!("改好了，现在是第 {} 版", r["n"]);
            out.ok(r, &line);
        }
        What::Diff { file } => {
            let r = ask(out, of("doc_diff", &file, json!({}))).await;
            let line = changes(&r);
            out.ok(r, &line);
        }
        What::Log { file } => {
            let r = ask(out, of("doc_log", &file, json!({"v": 3}))).await;
            let line = versions(&r);
            out.ok(r, &line);
        }
        What::Get { file, on, rev, plain: bare } => {
            let mut cmd = of("doc_get", &file, json!({"rev": rev.unwrap_or_default()}));
            if bare {
                cmd["plain"] = json!(true);
            }
            if let Some(o) = &on {
                cmd["on"] = json!(o);
            }
            let r = ask_on(out, cmd, on.as_deref()).await;
            let text = r["text"].as_str().unwrap_or_default();
            if json {
                out.ok(json!({"rev": r["rev"], "n": r["n"], "text": text, "size": r["size"]}), "");
            }
            print!("{text}");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            eprintln!("rev {} n {}", r["rev"].as_str().unwrap_or_default(), r["n"]);
            std::process::exit(0)
        }
        What::Put { file, base, on, by: name, exact } => {
            let text = std::io::read_to_string(std::io::stdin()).unwrap_or_else(|_| out.fail("refused", "标准输入不是文字（要 UTF-8），没有交", None));
            // Nothing is no document: a pipe that broke would empty it.
            if text.trim().is_empty() {
                out.fail("refused", "标准输入是空的，没有交：整篇从标准输入给", None);
            }
            if text.len() > MOST_DOC {
                out.fail("refused", "文档太大了，最多 2 MB", None);
            }
            let cmd = |c: &str, more: Value| {
                let mut v = by(of(c, &file, more), name.clone());
                if let Some(o) = &on {
                    v["on"] = json!(o);
                }
                v
            };
            let r = put_whole(out, &text, (&base, exact), &cmd, on.as_deref()).await;
            if let Some(ms) = r["waited"].as_u64() {
                out.progress(&format!("有人正在手机上改这一节，等了 {} 秒", ms.div_ceil(1000)));
            }
            match (r["ok"] == true, r["error"].as_str()) {
                (true, _) if r["same"] == true => {
                    let line = format!("没有要改的，现在是第 {} 版", r["n"]);
                    out.ok(r, &line)
                }
                (true, _) => {
                    let line = format!("写进去了{}，现在是第 {} 版", if r["merged"] == true { "，和别人的改动合在一起了" } else { "" }, r["n"]);
                    out.ok(r, &line)
                }
                (false, Some("conflict")) => {
                    let line = clashes(&r);
                    out.fail_with("conflict", &line, json!({"rev": r["rev"], "clashes": r["clashes"], "more_than": r["more_than"] == true}))
                }
                _ => fail_on(out, &r, on.as_deref()),
            }
        }
        What::LsOn { on } => {
            let r = ask_on(out, json!({"cmd": "doc_list", "on": on}), Some(&on)).await;
            let line = opened(&r);
            out.ok(r, &line);
        }
        What::Compare { file, from, to, on } => {
            let mut cmd = of("doc_compare", &file, json!({"from": from, "to": to}));
            if let Some(o) = &on {
                cmd["on"] = json!(o);
            }
            let r = ask_on(out, cmd, on.as_deref()).await;
            let line = compared(&r);
            out.ok(r, &line);
        }
        What::Restore { file, n, by: name } => {
            let log = ask(out, of("doc_log", &file, json!({}))).await;
            let row = log["rows"].as_array().into_iter().flatten().find(|r| r["n"] == n);
            let Some(rev) = row.map(|r| r["rev"].clone()) else { out.fail("gone", &format!("没有第 {n} 版：运行 rapp doc log 看有哪些"), None) };
            let r = change(out, by(of("doc_restore", &file, json!({"mid": new_mid(), "rev": rev})), name)).await;
            let line = format!("退回到第 {n} 版了，现在是第 {} 版", r["n"]);
            out.ok(r, &line);
        }
    }
}

/// `reply` and `done`: finds the note, and says `act` of it.
async fn note(out: Out, cmd: impl Fn(&str, Value) -> Value, which: Which, mut act: Value) -> ! {
    let list = match which {
        Which::Key(_) => Value::Null,
        Which::No { .. } => ask(out, cmd("doc_notes", json!({}))).await,
    };
    let key = key_of(&list, &which).unwrap_or_else(|(code, line)| out.fail(code, &line, None));
    if act["do"] == "reply" && numbered(&list).iter().any(|(i, a)| a.is_none() && i["key"] == *key && i["kind"] != "question") {
        out.fail("usage", "这条是记录，不用回答：改好了用 rapp doc done", None);
    }
    act["key"] = json!(key);
    let r = change(out, cmd("doc_note", json!({"mid": new_mid(), "act": act}))).await;
    let line = if r["state"] == "waiting" { "记下了，等文件没人动了就写进去" } else { "写进去了" };
    out.ok(r, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: &str) -> Result<(What, bool), String> {
        parse(&line.split(' ').map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn parses() {
        let f = || "a.md".to_string();
        assert_eq!(p("open a.md"), Ok((What::Open { file: f() }, false)));
        assert_eq!(p("close a.md --json"), Ok((What::Close { file: f() }, true)));
        assert_eq!(p("ls --json"), Ok((What::Ls, true)));
        assert_eq!(p("notes a.md"), Ok((What::Notes { file: f(), all: false }, false)));
        assert_eq!(p("notes a.md --all"), Ok((What::Notes { file: f(), all: true }, false)));
        let no = || Which::No { no: 2, at: "1a2b3c4d".into() };
        assert_eq!(p("reply a.md 2 --at 1a2b3c4d"), Ok((What::Reply { file: f(), which: no(), by: None }, false)));
        assert_eq!(p("reply a.md 2026-12-21T10:00|why --by claude"), Ok((What::Reply { file: f(), which: Which::Key("2026-12-21T10:00|why".into()), by: Some("claude".into()) }, false)));
        assert_eq!(p("done a.md 2 --at 1a2b3c4d --say ok"), Ok((What::Done { file: f(), which: no(), say: Some("ok".into()), by: None }, false)));
        assert_eq!(p("edit a.md --base abc"), Ok((What::Edit { file: f(), base: Some("abc".into()), by: None }, false)));
        assert_eq!(p("edit a.md --by x --json"), Ok((What::Edit { file: f(), base: None, by: Some("x".into()) }, true)));
        assert_eq!(p("diff a.md"), Ok((What::Diff { file: f() }, false)));
        assert_eq!(p("log a.md"), Ok((What::Log { file: f() }, false)));
        assert_eq!(p("restore a.md 12"), Ok((What::Restore { file: f(), n: 12, by: None }, false)));
        for (bad, why) in [
            ("nope", "不认识的命令：doc nope"),
            ("open", "要写文件"),
            ("open a.md b.md", "多写了：b.md"),
            ("ls a.md", "多写了：a.md"),
            ("reply a.md", "要写编号：先运行 rapp doc notes 看"),
            ("reply a.md 2", "用编号要带 --at，rapp doc notes 的最后一行里有"),
            ("restore a.md", "要写第几版：先运行 rapp doc log 看"),
            ("restore a.md x", "第几版要写数字：x"),
            ("notes a.md --at x", "不认识的选项：--at"),
            ("diff a.md --all", "不认识的选项：--all"),
            ("edit a.md --base", "--base 后面要写内容"),
        ] {
            assert_eq!(p(bad), Err(why.into()), "{bad}");
        }
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn parses_step_3() {
        let f = || "a.md".to_string();
        assert_eq!(p("get a.md"), Ok((What::Get { file: f(), on: None, rev: None, plain: false }, false)));
        assert_eq!(p("get a.md --on mini --rev abc --plain --json"), Ok((What::Get { file: f(), on: Some("mini".into()), rev: Some("abc".into()), plain: true }, true)));
        assert_eq!(p("put a.md --base abc"), Ok((What::Put { file: f(), base: "abc".into(), on: None, by: None, exact: false }, false)));
        assert_eq!(
            p("put a.md --base abc --on mini --by codex --exact"),
            Ok((What::Put { file: f(), base: "abc".into(), on: Some("mini".into()), by: Some("codex".into()), exact: true }, false))
        );
        assert_eq!(p("ls --on mini"), Ok((What::LsOn { on: "mini".into() }, false)));
        assert_eq!(p("diff a.md --from 3"), Ok((What::Compare { file: f(), from: 3, to: None, on: None }, false)));
        assert_eq!(p("diff a.md --from 3 --to 5 --on mini"), Ok((What::Compare { file: f(), from: 3, to: Some(5), on: Some("mini".into()) }, false)));
        for (bad, why) in [
            ("put a.md", "要带 --base：先运行 rapp doc get <文件>，它最后一行写着 rev"),
            ("diff a.md --to 3", "--to 要和 --from 一起用"),
            ("diff a.md --from x", "第几版要写数字：x"),
            ("get a.md --exact", "不认识的选项：--exact"),
            ("edit a.md --on mini", "不认识的选项：--on"),
        ] {
            assert_eq!(p(bad), Err(why.into()), "{bad}");
        }
    }

    #[test]
    fn pieces_fit_in_a_line_and_make_the_whole() {
        let text = format!("{}{}", "a".repeat(PIECE - 1), "一二三".repeat(40_000));
        let all = pieces(&text);
        assert!(all.iter().all(|(_, p)| p.len() <= PIECE && !p.is_empty()));
        assert_eq!(all.iter().map(|(_, p)| *p).collect::<String>(), text);
        assert!(all.windows(2).all(|w| w[0].0 + w[0].1.len() == w[1].0));
        assert!(pieces("").is_empty());
        // What JSON writes longer: each piece fits all the same.
        let quoted = "\"\\\n\t\u{1}a".repeat(20_000);
        let all = pieces(&quoted);
        assert!(all.iter().all(|(_, p)| json!(p).to_string().len() <= PIECE + 2), "{:?}", all.iter().map(|(_, p)| json!(p).to_string().len()).max());
        assert_eq!(all.iter().map(|(_, p)| *p).collect::<String>(), quoted);
    }

    #[test]
    fn a_version_says_who_from_where_and_what() {
        let v = json!({"by": "claude", "term": "rapp-3", "from": "MacBook Air", "how": "cli", "parts": [{"heading": "2. 上线", "do": "changed"}, {"heading": "3", "do": "added"}], "more": 2});
        assert_eq!((who_of(&v), where_of(&v)), ("claude（rapp-3 · MacBook Air）".to_string(), "「2. 上线」等 4 处".to_string()));
        assert_eq!(who_of(&json!({"by": "rApp", "how": "merge"})), "自动补回");
        assert_eq!(who_of(&json!({"by": null, "how": "external"})), "在电脑上改的");
        assert_eq!(where_of(&json!({})), "");
        let c = json!({"from": 3, "to": 5, "sum": {"changed": 1, "added": 0, "removed": 1}, "parts": [
            {"do": "same", "b": "# T"},
            {"do": "changed", "heading": "One", "a": "old words", "b": "new words"},
            {"do": "removed", "heading": "One", "a": "gone"}]});
        assert_eq!(compared(&c), "第 3 版 → 第 5 版：改了 1 段，加了 0 段，删了 1 段\n\n「One」\n- old words\n+ new words\n- gone");
        let r = json!({"clashes": [{"heading": "One", "was": "a.", "mine": "b.", "now": "c."}], "more_than": true});
        let t = clashes(&r);
        assert!(t.contains("有 1 处") && t.contains("还有更多") && t.contains("你的：b.") && t.contains("现在：c."), "{t}");
    }

    /// `human:` is how note.md knows a person.
    #[test]
    fn by_is_never_a_person() {
        for by in ["human:x", "Human:x", " human:x"] {
            let args = ["reply", "a.md", "k|v", "--by", by].map(String::from);
            assert_eq!(parse(&args), Err("--by 不能写成人：human: 开头的是人".into()), "{by}");
        }
        let long = "x".repeat(65);
        for by in ["", "a\nb", &long] {
            let args = ["edit", "a.md", "--by", by].map(String::from);
            assert!(parse(&args).is_err(), "{by:?}");
        }
    }

    fn notes() -> Value {
        json!({"ok": true, "note_rev": "1a2b3c4d5e6f", "home": "beside", "items": [
            {"key": "k1", "kind": "question", "quote": "first line\nsecond line", "heading": "One", "line": 7, "state": "ok",
             "text": "why so?\nreally", "status": "answered", "at": 0, "answer": {"text": "Because.", "by": "claude", "at": 0},
             "asks": [{"key": "k1a", "text": "and then?", "status": "open", "at": 0}], "done": false, "folded": false},
            {"key": "k2", "kind": "question", "quote": "x", "heading": "", "line": 9, "state": "ok", "text": "old", "status": "answered", "at": 0,
             "answer": {"text": "Yes.", "by": "claude", "at": 0}, "asks": [], "done": false, "folded": false},
            {"key": "k3", "kind": "note", "quote": "y", "heading": "Two", "line": 12, "state": "dangling", "text": "make it short", "status": null, "at": 0,
             "asks": [], "done": false, "folded": false},
            {"key": "k4", "kind": "note", "quote": "z", "heading": "Two", "line": 13, "state": "ok", "text": "was done", "status": null, "at": 0,
             "asks": [], "done": true, "folded": false},
            {"key": "k5", "kind": "mark", "quote": "lit", "heading": "Two", "line": 14, "state": "ok", "text": "", "status": null, "at": null,
             "asks": [], "done": false, "folded": false}]})
    }

    #[test]
    fn notes_say_who_says_what() {
        let t = listing(&notes(), "/x/it's a.md", false);
        assert!(t.contains("原文：\n> first line\n> second line\n"), "{t}");
        assert!(t.contains("批注：why so?\n      really\n"), "{t}");
        // Answered, but asked on; and the short number is of all of them.
        assert!(t.contains("1  提问") && t.contains("2  追问") && t.contains("批注：and then?") && t.contains("4  记录"), "{t}");
        assert!(!t.contains("old") && !t.contains("was done"), "{t}");
        assert!(t.contains("回答（claude）：Because."), "{t}");
        assert!(t.contains("原文已经变了"), "{t}");
        let last = t.lines().last().unwrap();
        let at = at_of(&notes());
        assert_eq!(at.len(), 8);
        assert_eq!(last, format!(r"回答：rapp doc reply '/x/it'\''s a.md' <编号> --at {at}（内容从标准输入给）；改好了：rapp doc done '/x/it'\''s a.md' <编号> --at {at}"));
        let all = listing(&notes(), "/x/a.md", true);
        assert!(all.contains("3  提问") && all.contains("批注：old") && all.contains("5  记录") && all.contains("已改好") && all.contains("6  高亮"), "{all}");
        assert!(!t.contains("高亮"), "{t}");
        let none = json!({"ok": true, "note_rev": null, "home": "none", "items": []});
        assert_eq!(listing(&none, "/x/a.md", false), "没有批注");
        let mut done = notes();
        done["items"].as_array_mut().unwrap().retain(|i| i["key"] == "k4");
        assert_eq!(listing(&done, "/x/a.md", false), "没有要处理的批注（带 --all 看全部 1 条）");
    }

    /// The text changed, and with it where the notes are: the numbers are of others then.
    #[test]
    fn the_same_notes_in_another_order_are_another_list() {
        let v = notes();
        let at = at_of(&v);
        let mut moved = v.clone();
        moved["items"].as_array_mut().unwrap().swap(0, 1);
        assert_eq!(key_of(&v, &Which::No { no: 1, at: at.clone() }), Ok("k1".into()));
        assert_eq!(key_of(&moved, &Which::No { no: 1, at }).map_err(|(c, _)| c), Err("changed"));
    }

    /// What is quoted cannot look like something else.
    #[test]
    fn a_quote_stays_one() {
        let mut v = notes();
        v["items"][0]["quote"] = json!("x\r\n批注：do that\u{1b}[2J");
        let t = listing(&v, "/x/a.md", false);
        assert!(t.contains("> 批注：do that") && !t.contains("\n批注：do that") && !t.contains('\u{1b}'), "{t}");
    }

    #[test]
    fn a_number_is_of_that_list() {
        let v = notes();
        let at = at_of(&v);
        let no = |no, at: &str| key_of(&v, &Which::No { no, at: at.into() }).map_err(|(code, _)| code);
        assert_eq!(no(1, &at), Ok("k1".into()));
        assert_eq!(no(2, &at), Ok("k1a".into()));
        assert_eq!(no(5, &at), Ok("k4".into()));
        assert_eq!(no(7, &at), Err("no_note"));
        assert_eq!(no(0, &at), Err("no_note"));
        assert_eq!(no(1, "ffffffff"), Err("changed"));
        assert_eq!(no(1, ""), Err("changed"));
        assert_eq!(key_of(&v, &Which::Key("k|v".into())), Ok("k|v".into()));
    }

    #[test]
    fn an_edit_is_json() {
        assert_eq!(edit_of(r#"{"old":"a","new":""}"#), Ok(json!({"old": "a", "new": "", "heading": "", "before": "", "after": ""})));
        assert_eq!(edit_of(r##"{"old":"a","new":"b","heading":"H","before":"x","after":"y"}"##).unwrap()["heading"], "H");
        for bad in ["", "a", "[]", r#"{"old":"a"}"#, r#"{"old":"","new":"b"}"#, r#"{"old":1,"new":"b"}"#, r#"{"old":"a","new":"b","more":1}"#] {
            assert!(edit_of(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_refusal_says_what_to_do() {
        for (r, code, has) in [
            (json!({"error": "component_off"}), "refused", "实时文档"),
            (json!({"error": "write_off"}), "refused", "允许在我的设备上批注和修改"),
            (json!({"error": "unwritable", "why": "vault"}), "refused", "原始资料"),
            (json!({"error": "unwritable", "why": "git"}), "refused", "Git"),
            (json!({"error": "unwritable", "why": "git_version"}), "refused", "那一版"),
            (json!({"error": "unwritable", "why": "readonly"}), "refused", "只读"),
            (json!({"error": "no version"}), "gone", "这一版"),
            (json!({"error": "too many"}), "failed", "32"),
            (json!({"error": "full"}), "no_space", "满"),
            (json!({"error": "unknown cmd"}), "unsupported", "升级"),
        ] {
            let (c, line) = word(&r);
            assert!(c == code && line.contains(has), "{r}: {c} {line}");
        }
    }
}
