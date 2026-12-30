//! `rapp host face` (host-face spec 2026-12-30 §8.1, F1): the Hosts' identity cards in the center service. Anybody reads
//! them and gets the pictures; the Host drafts its own; a painter hands in candidates and sheets; a third Host reviews them;
//! the Host stores its voice sample until the card is sealed; only the owner picks, seals and changes the voice after that
//! (the owner's token: in a Host's terminal there is none, and it ends with 5, as `rapp chat say --owner`). Voices
//! (host-onboard spec 2026-12-31 §4): the device that makes them hands them in, the owner picks one.

use crate::ipc::{self, Gone};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A voice sample at most (round-table data spec 2026-12-31 §3.1; the service's `VOICE_MAX`).
const VOICE_MAX: u64 = 1 << 20;
/// Pictures go up in pieces, one request each: give it time.
const CALL: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Ls,
    Show(Option<String>),
    Draft { file: PathBuf, avoid: Vec<(String, String)> },
    Candidates { on: String, files: Vec<PathBuf> },
    Sheets { on: String, face: PathBuf, turn: PathBuf, full: PathBuf },
    Voice { on: String, file: PathBuf },
    Review { on: String, pass: bool, note: Option<String> },
    /// `voice`: the owner picks one of the voices (1 to 5) instead of a face (1 to 3).
    Pick { on: String, n: u64, words: Option<String>, voice: bool },
    Seal { on: String },
    Get { on: String, to: Option<PathBuf> },
    /// Host-onboard spec §4: the device that makes voices (`svc:<it>:tts` in the directory) hands in 1 to 5 recordings.
    /// `backfill`: the one recording the owner locked on 12-30, for one of the seven (the backfill of 12-31).
    Voices { on: String, files: Vec<PathBuf>, text: String, desc: String, meta: Option<PathBuf>, backfill: bool, note: Option<String> },
}

/// How many voices one round has at most (`rapp_patrol::face::voice::VOICES_MAX`).
const VOICES: usize = 5;

pub const USAGE: &str = "要写 ls、show、draft、candidates、sheets、voice、review、pick、seal、get 或 voices";

/// `args`: what follows `rapp host face`. Gives the command and `--json`.
pub fn parse(args: &[String]) -> Result<(Cmd, bool), String> {
    let (mut json, mut words, mut note, mut said, mut to, mut file, mut avoid) = (false, Vec::new(), None, None, None, None, Vec::new());
    let (mut text, mut desc, mut meta, mut backfill, mut voice) = (None, None, None, false, false);
    let mut it = args.iter();
    let value = |it: &mut std::slice::Iter<String>, flag: &str| it.next().filter(|v| !v.is_empty()).cloned().ok_or_else(|| format!("{flag} 后面要写东西"));
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--note" => note = Some(value(&mut it, "--note")?),
            "--words" => said = Some(value(&mut it, "--words")?),
            "--to" => to = Some(PathBuf::from(value(&mut it, "--to")?)),
            "--file" => file = Some(PathBuf::from(value(&mut it, "--file")?)),
            "--text" => text = Some(value(&mut it, "--text")?),
            "--desc" => desc = Some(value(&mut it, "--desc")?),
            "--meta" => meta = Some(PathBuf::from(value(&mut it, "--meta")?)),
            "--backfill-locked" => backfill = true,
            "--voice" => voice = true,
            "--avoid" => {
                let v = value(&mut it, "--avoid")?;
                let (name, color) = v.split_once('=').filter(|(n, c)| !n.is_empty() && c.starts_with('#')).ok_or_else(|| format!("--avoid 要写成 名字=#RRGGBB：{v}"))?;
                avoid.push((name.to_string(), color.to_string()));
            }
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    let Some((verb, rest)) = words.split_first() else { return Err(USAGE.into()) };
    let voices_only = [("--text", text.is_some()), ("--desc", desc.is_some()), ("--meta", meta.is_some()), ("--backfill-locked", backfill)];
    if let Some((flag, _)) = voices_only.iter().find(|(_, given)| *given).filter(|_| verb != "voices") {
        return Err(format!("{flag} 只用在 voices"));
    }
    if voice && verb != "pick" {
        return Err("--voice 只用在 pick".into());
    }
    let dev = |rest: &[String]| rest.first().cloned().ok_or_else(|| "要写设备（名字或编号，rapp hosts 看）".to_string());
    let only = |rest: &[String], n: usize| match rest.get(n) {
        Some(w) => Err(format!("多写了：{w}")),
        None => Ok(()),
    };
    let cmd = match verb.as_str() {
        "ls" => {
            only(rest, 0)?;
            Cmd::Ls
        }
        "show" => {
            only(rest, 1)?;
            Cmd::Show(rest.first().cloned())
        }
        "draft" => {
            only(rest, 1)?;
            let file = file.or_else(|| rest.first().map(PathBuf::from)).ok_or("要写身份卡的 JSON 文件：rapp host face draft card.json")?;
            Cmd::Draft { file, avoid: std::mem::take(&mut avoid) }
        }
        "candidates" => {
            let on = dev(rest)?;
            let files: Vec<PathBuf> = rest[1..].iter().map(PathBuf::from).collect();
            if files.is_empty() || files.len() > 3 {
                return Err("要写 1 到 3 张候选图，一个候选一张".into());
            }
            Cmd::Candidates { on, files }
        }
        "sheets" => match rest {
            [on, f, t, u] => Cmd::Sheets { on: on.clone(), face: f.into(), turn: t.into(), full: u.into() },
            _ => return Err("要写设备和三张定妆稿：rapp host face sheets <设备> <face> <turn> <full>".into()),
        },
        "voice" => match rest {
            [on, f] => Cmd::Voice { on: on.clone(), file: f.into() },
            _ => return Err("要写设备和一段声音：rapp host face voice <设备> <文件>（WAV、MP3、M4A、OGG，最多 1 MB）".into()),
        },
        "review" => {
            only(rest, 2)?;
            let pass = match rest.get(1).map(String::as_str) {
                Some("pass") => true,
                Some("fail") => false,
                _ => return Err("review 后面写设备和 pass 或 fail".into()),
            };
            Cmd::Review { on: dev(rest)?, pass, note: note.take() }
        }
        "pick" => {
            only(rest, 2)?;
            let n = rest.get(1).and_then(|n| n.parse::<u64>().ok());
            if voice {
                if said.is_some() {
                    return Err("挑声音不带 --words".into());
                }
                let n = n.filter(|n| (1..=VOICES as u64).contains(n)).ok_or("pick --voice 后面写设备和第几段（1 到 5）")?;
                Cmd::Pick { on: dev(rest)?, n, words: None, voice }
            } else {
                let n = n.filter(|n| (1..=3).contains(n)).ok_or("pick 后面写设备和第几个（1 到 3）")?;
                Cmd::Pick { on: dev(rest)?, n, words: said.take(), voice }
            }
        }
        "seal" => {
            only(rest, 1)?;
            Cmd::Seal { on: dev(rest)? }
        }
        "get" => {
            only(rest, 1)?;
            Cmd::Get { on: dev(rest)?, to: to.take() }
        }
        "voices" => {
            let on = dev(rest)?;
            let files: Vec<PathBuf> = rest[1..].iter().map(PathBuf::from).collect();
            if backfill && files.len() != 1 {
                return Err("补录只交一段：12-30 定下的那一段".into());
            }
            if files.is_empty() || files.len() > VOICES {
                return Err("要写 1 到 5 段声音候选（WAV）".into());
            }
            let text = text.take().ok_or("要写 --text <参考句>")?;
            let desc = desc.take().ok_or("要写 --desc <声音的描述>")?;
            Cmd::Voices { on, files, text, desc, meta: meta.take(), backfill, note: note.take() }
        }
        v => return Err(format!("不认识的命令：host face {v}")),
    };
    Ok((cmd, json))
}

/// Only the owner picks and seals: here there is no owner's token to be had.
pub const OWNER_LINE: &str = "没做 · 只有东家能挑、能定下来：这里拿不到 rApp 的东家凭据（Host、小弟和它们开的程序都拿不到）。在你自己的终端或 rApp 里做";
const VOICE_OWNER_LINE: &str = "没存 · 卡定下来以后，声音只有东家能换；别的 Host 的声音也只有东家能换。请东家在自己的终端里做";
const VOICE_BIG_LINE: &str = "没存 · 声音太大：一段最多 1 MB。剪短一点，或者存成 MP3";
const OLD_SERVICE: &str = "没做 · 本机的 rApp 服务太旧，不认 host face；先升级";

/// The exit code of a refusal `code`: 5 for what only the owner may do, 4 when the center service is not there.
pub fn exit_of(code: &str) -> i32 {
    match code {
        "owner only" | "unsupported" => 5,
        "no_center" | "center_down" => 4,
        _ => 1,
    }
}

pub(crate) fn status_word(s: &str) -> &'static str {
    match s {
        "draft" => "在起草",
        "candidates" => "等东家挑",
        "picked" => "在画定妆稿",
        "sheets" => "等东家定下来",
        "sealed" => "定下来了",
        "retired" => "退休了",
        _ => "?",
    }
}

/// What a refusal says.
pub fn line_of(r: &Value) -> String {
    match r["error"].as_str().unwrap_or("") {
        "owner only" if r["of"] == "voice" => VOICE_OWNER_LINE.into(),
        "too_big" if r["of"] == "voice" && r["max"] == VOICE_MAX => VOICE_BIG_LINE.into(),
        "not_audio" => "没存 · 只收 WAV、MP3、M4A、OGG".into(),
        "no_center" => "没写 · 这台没有接中心服务：身份卡放在中心服务里".into(),
        "center_down" => "中心服务连不上，什么也没写；过一会再来".into(),
        "clash" => {
            let why: Vec<String> = r["reasons"].as_array().map(|a| a.iter().filter_map(|w| w.as_str()).map(|w| format!("- {w}")).collect()).unwrap_or_default();
            format!("没交 · 和在座的分不开：\n{}", why.join("\n"))
        }
        "usage" => format!("没交 · {}", r["message"].as_str().unwrap_or("写法不对")),
        "sealed" => "没交 · 这张卡已经定下来了：脸和体型不再变；发型这些要改，东家来改".into(),
        "state" => "这一步现在做不了：卡还没到这一步，或者已经过了（rapp host face show 看）".into(),
        "self_review" => "把关要第三位：不是这位 Host，也不是画定妆稿的那位".into(),
        "no_sheets" => "还没交定妆稿".into(),
        "no card" => "这位 Host 还没有身份卡（它自己先 rapp host face draft）".into(),
        "voice_picked" => "没交 · 这位的声音东家已经挑定了；东家说「再来三个」以后才收新的一轮".into(),
        "no_recording" if r["picked"] == true => "东家挑的记下了，但中心服务里找不到这一段录音：东家说「再来三个」重出一轮".into(),
        "no_recording" => "没挑 · 中心服务里找不到这一段录音：让管念字的那台重交这一轮".into(),
        "not_voice_maker" => "没交 · 这台在名录里没有登记「念字」服务（tts），只收管念字的那台交的声音".into(),
        "not_wav" => match r["n"].as_u64() {
            Some(n) => format!("没交 · 第 {n} 段：{}", r["message"].as_str().unwrap_or("不是能收的 WAV")),
            None => format!("没交 · {}", r["message"].as_str().unwrap_or("不是能收的 WAV")),
        },
        "backfill_device" => "没补 · 这个设备号不在补录的七位里".into(),
        "backfill_maker" => "没补 · 补录只收高桥那台（537063009）交的".into(),
        "backfill_done" => "没补 · 这位的声音已经定了，补录每位只能一次".into(),
        "backfill_closed" => "没补 · 补录 2027-01-15 起关了".into(),
        "not_image" => "没交 · 只收 PNG、JPEG、WebP".into(),
        "too_big" => "没交 · 太大了：一位的图和声音加起来不超过 3 MB".into(),
        "no_color" => "没交 · 分不出主色了：在座的颜色把色环占满了；自己写一个 color".into(),
        "owner only" => OWNER_LINE.into(),
        "unknown cmd" => OLD_SERVICE.into(),
        "not_running" => "rApp 服务没在运行".into(),
        e => format!("没做成：{e}"),
    }
}

/// [`line_of`] for the answer to `cmd`: a voice that is too big is not a picture; a voice with no round to pick from is
/// not a card's step.
pub fn line_for(cmd: &Cmd, r: &Value) -> String {
    match (cmd, r["error"].as_str()) {
        (Cmd::Voices { .. }, Some("too_big")) => "没交 · 声音太大：每段不超过 1 MB，一轮加起来不超过 5 MB".into(),
        (Cmd::Pick { voice: true, .. }, Some("state")) => "这位还没有声音候选".into(),
        _ => line_of(r),
    }
}

/// What a voice handed in or picked says first.
pub fn voice_head(cmd: &Cmd, r: &Value) -> &'static str {
    match cmd {
        Cmd::Voices { backfill, .. } if *backfill || r["backfilled"] == true => "补录好了：记成东家 12-30 定的那一段",
        Cmd::Voices { .. } => "声音候选交上去了，等东家在圆桌里挑",
        _ => "声音挑好了",
    }
}

/// What a card's voice says, in lines.
pub fn voice_lines(v: &Value) -> Vec<String> {
    match v["status"].as_str() {
        Some("candidates") => {
            let mut out = vec![format!("声音 · 等东家挑（第 {} 轮）", v["version"].as_u64().unwrap_or(1))];
            for c in v["candidates"].as_array().into_iter().flatten() {
                let mut line = format!("第 {} 段 · {} 秒", c["n"], c["seconds"].as_f64().unwrap_or(0.0));
                if c["too_close"] == true {
                    line.push_str(&format!(" · 和{}太像", c["closest"]["name"].as_str().unwrap_or("在座的一位")));
                }
                out.push(line);
            }
            out
        }
        Some("picked") => vec![match v["picked"]["n"].as_u64() {
            Some(n) => format!("声音 · 挑定了：第 {n} 段"),
            None => format!("声音 · 挑定了（{}）", v["picked"]["source"].as_str().unwrap_or("东家定的")),
        }],
        _ => vec!["还没有声音候选".into()],
    }
}

/// A file as the service takes it: base64.
fn read_pic(p: &Path) -> Result<Value, String> {
    let b = std::fs::read(p).map_err(|e| format!("读不了 {}：{e}", p.display()))?;
    // A PNG goes up as WebP (round-table data spec 2026-12-31 §4); another kind, or one that does not open, as it is.
    #[cfg(feature = "full")]
    let b = if b.starts_with(&[0x89, b'P', b'N', b'G']) { crate::webp::to_webp(&b, false).unwrap_or(b) } else { b };
    Ok(json!({"data": data_encoding::BASE64.encode(&b)}))
}

fn read_voice(p: &Path) -> Result<Value, (String, String)> {
    let no = |e: std::io::Error| ("usage".to_string(), format!("读不了 {}：{e}", p.display()));
    if std::fs::metadata(p).map_err(no)?.len() > VOICE_MAX {
        return Err(("too_big".into(), VOICE_BIG_LINE.into()));
    }
    Ok(json!({"data": data_encoding::BASE64.encode(&std::fs::read(p).map_err(no)?)}))
}

/// The request for `cmd`; `local`: the service's `local/`, where the owner's token is. `Err((code, line))` when it is not
/// sent.
pub fn request(cmd: &Cmd, local: &Path) -> Result<Value, (String, String)> {
    let usage = |e: String| ("usage".to_string(), e);
    let owner = |c: Value| ipc::with_owner_in(c, local).map_err(|e| if e == ipc::OWNER_ONLY_LINE { ("owner only".to_string(), OWNER_LINE.to_string()) } else { ("unsupported".to_string(), OLD_SERVICE.to_string()) });
    Ok(match cmd {
        Cmd::Ls => json!({"cmd": "host_face", "op": "ls"}),
        Cmd::Show(on) => json!({"cmd": "host_face", "op": "show", "device": on}),
        Cmd::Draft { file, avoid } => {
            let text = std::fs::read_to_string(file).map_err(|e| usage(format!("读不了 {}：{e}", file.display())))?;
            let card: Value = serde_json::from_str(&text).map_err(|e| usage(format!("{} 不是 JSON：{e}", file.display())))?;
            json!({"cmd": "host_face", "op": "draft", "card": card, "avoid": avoid.iter().map(|(n, c)| json!({"name": n, "color": c})).collect::<Vec<_>>()})
        }
        Cmd::Candidates { on, files } => {
            let files = files.iter().map(|f| read_pic(f)).collect::<Result<Vec<_>, _>>().map_err(usage)?;
            json!({"cmd": "host_face", "op": "candidates", "device": on, "files": files})
        }
        Cmd::Sheets { on, face, turn, full } => {
            json!({"cmd": "host_face", "op": "sheets", "device": on, "face": read_pic(face).map_err(usage)?, "turn": read_pic(turn).map_err(usage)?, "full": read_pic(full).map_err(usage)?})
        }
        // The owner's when the owner's token is to be had; if not, as this device's Host, and the service says whether it may.
        Cmd::Voice { on, file } => {
            let file = read_voice(file)?;
            match owner(json!({"cmd": "host_face_voice", "device": on, "file": file})) {
                Err((code, _)) if code == "owner only" => json!({"cmd": "host_face", "op": "voice", "device": on, "file": file}),
                r => r?,
            }
        }
        Cmd::Review { on, pass, note } => json!({"cmd": "host_face", "op": "review", "device": on, "pass": pass, "note": note}),
        Cmd::Pick { on, n, voice: true, .. } => owner(json!({"cmd": "host_face_pick", "device": on, "n": n, "voice": true}))?,
        Cmd::Pick { on, n, words, .. } => owner(json!({"cmd": "host_face_pick", "device": on, "n": n, "words": words}))?,
        Cmd::Seal { on } => owner(json!({"cmd": "host_face_seal", "device": on}))?,
        Cmd::Get { on, .. } => json!({"cmd": "host_face", "op": "get", "device": on}),
        Cmd::Voices { on, files, text, desc, meta, backfill, note } => {
            let data = files.iter().map(|f| read_pic(f)).collect::<Result<Vec<_>, _>>().map_err(usage)?;
            let meta = match meta {
                None => Value::Null,
                Some(m) => {
                    let t = std::fs::read_to_string(m).map_err(|e| usage(format!("读不了 {}：{e}", m.display())))?;
                    let v: Value = serde_json::from_str(&t).map_err(|e| usage(format!("{} 不是 JSON：{e}", m.display())))?;
                    let n = v.as_array().ok_or_else(|| usage(format!("{} 不是 JSON 数组：一段录音一项", m.display())))?.len();
                    if n != files.len() {
                        return Err(usage(format!("{} 有 {n} 项，录音有 {} 段：要一样多", m.display(), files.len())));
                    }
                    v
                }
            };
            json!({"cmd": "host_face", "op": "voices", "device": on, "files": data, "text": text, "desc": desc, "meta": meta, "backfill": backfill, "note": note})
        }
    })
}

/// The file a picture, or the voice, `name` of type `mime` is written to.
pub fn file_name(name: &str, mime: &str) -> String {
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "audio/wav" => "wav",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/ogg" => "ogg",
        _ => "webp",
    };
    format!("{name}.{ext}")
}

/// The pictures of a `get` answer written into `dir`: (name, path) of each.
pub fn write_pictures(r: &Value, dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("建不了 {}：{e}", dir.display()))?;
    let mut out = Vec::new();
    for (name, f) in r["files"].as_object().cloned().unwrap_or_default() {
        let Some(bytes) = f["data"].as_str().and_then(|d| data_encoding::BASE64.decode(d.as_bytes()).ok()) else { continue };
        let p = dir.join(file_name(&name, f["mime"].as_str().unwrap_or("")));
        std::fs::write(&p, bytes).map_err(|e| format!("写不了 {}：{e}", p.display()))?;
        out.push((name, p));
    }
    Ok(out)
}

/// What a card done says, in lines.
pub fn card_lines(card: &Value) -> Vec<String> {
    let name = card["names"].as_array().and_then(|n| n.last()).and_then(|n| n["name"].as_str()).unwrap_or("?");
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = vec![format!("{name} · {} · 主色 {} · {}", status_word(card["status"].as_str().unwrap_or("")), s(&card["color"]), s(&card["id"]))];
    let opts = card["options"].as_array().map_or(0, Vec::len);
    if card["status"] == "draft" || card["status"] == "candidates" {
        if opts > 0 {
            out.push(format!("{opts} 个候选"));
        }
        // Too near, but between two the owner settled (`rapp_patrol::face::SETTLED`): taken, and said.
        out.extend(card["drafted"]["noted"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from));
    } else {
        out.push(format!("发型 {}（{}）", s(&card["slow"]["hair"]["silhouette"]), s(&card["slow"]["hair"]["color"])));
        out.push(format!("身高 {}，体格 {}", s(&card["body"]["height"]), s(&card["body"]["build"])));
    }
    if let Some(n) = card["voice"]["size"].as_u64() {
        out.push(format!("有声音样本（{} KB）", n.div_ceil(1024)));
    }
    out
}

pub(crate) fn put(json_out: bool, r: &Value, lines: &[String]) -> ! {
    if json_out {
        let mut v = r.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove("ok");
        }
        crate::term::put(&crate::term::one_line(&v));
    } else {
        println!("{}", lines.join("\n"));
    }
    std::process::exit(0)
}

pub(crate) fn refused(json_out: bool, code: &str, line: &str, r: &Value) -> ! {
    if json_out {
        let mut v = r.clone();
        (v["ok"], v["error"], v["message"]) = (json!(false), json!(code), json!(line));
        println!("{v}");
    } else {
        eprintln!("{line}");
    }
    std::process::exit(exit_of(code))
}

pub async fn run(cmd: Cmd, json_out: bool) -> ! {
    let ask = match request(&cmd, &ipc::local_dir()) {
        Ok(a) => a,
        Err((code, line)) => refused(json_out, &code, &line, &json!({})),
    };
    let r = match ipc::call(ask, CALL).await {
        Ok(r) => r,
        Err(Gone) => json!({"ok": false, "error": "not_running"}),
    };
    if r["ok"] != true {
        let code = r["error"].as_str().unwrap_or("").to_string();
        refused(json_out, &code, &line_for(&cmd, &r), &r)
    }
    let center = r["center"] == false;
    let copy = || "（读不到中心服务：这是本机的副本）".to_string();
    match cmd {
        Cmd::Ls => {
            let cards = r["cards"].as_array().cloned().unwrap_or_default();
            let mut lines: Vec<String> = cards
                .iter()
                .map(|c| format!("{}\t{}\t{}\t{}\t{}", c["name"].as_str().unwrap_or("?"), c["device"].as_str().unwrap_or(""), status_word(c["status"].as_str().unwrap_or("")), c["color"].as_str().unwrap_or(""), c["points"]["hair"].as_str().unwrap_or("")))
                .collect();
            if lines.is_empty() {
                lines.push("还没有身份卡".into());
            }
            if center {
                lines.push(copy());
            }
            put(json_out, &r, &lines)
        }
        Cmd::Show(_) => {
            let mut lines = card_lines(&r["card"]);
            // The voice in the onboard spec's shape, beside the card (the card's own `voice` is the sample).
            if r["voice"].is_object() {
                lines.extend(voice_lines(&r["voice"]));
            }
            if center {
                lines.push(copy());
            }
            put(json_out, &r["card"], &lines)
        }
        c @ (Cmd::Voices { .. } | Cmd::Pick { voice: true, .. }) => {
            let mut lines = vec![voice_head(&c, &r).to_string()];
            lines.extend(voice_lines(&r["voice"]));
            put(json_out, &r, &lines)
        }
        Cmd::Get { on: _, to } => {
            let dir = to.unwrap_or_else(|| PathBuf::from(r["id"].as_str().or(r["device"].as_str()).unwrap_or("face")));
            let written = match write_pictures(&r, &dir) {
                Ok(w) => w,
                Err(e) => refused(json_out, "write", &e, &json!({})),
            };
            let mut lines: Vec<String> = written.iter().map(|(n, p)| format!("{n}\t{}", p.display())).collect();
            if lines.is_empty() {
                lines.push("这张卡还没有图，也没有声音".into());
            }
            if center {
                lines.push(copy());
            }
            let files: serde_json::Map<String, Value> = written.iter().map(|(n, p)| (n.clone(), json!(p.display().to_string()))).collect();
            put(json_out, &json!({"id": r["id"], "device": r["device"], "files": files, "center": r["center"]}), &lines)
        }
        other => {
            let card = &r["card"];
            let head = match other {
                Cmd::Draft { .. } => "起草好了。下一步：照技能 rapp-host-face 请画师画候选",
                Cmd::Candidates { .. } => "候选交上去了，等东家挑",
                Cmd::Sheets { .. } => "定妆稿交上去了，等第三位把关",
                Cmd::Voice { .. } => "声音存好了",
                Cmd::Review { pass: true, .. } if card["status"] == "sealed" => "把关过了，定下来了：脸和体型不再变",
                Cmd::Review { pass: true, .. } => "把关过了，等东家点「定下来」",
                Cmd::Review { .. } => "没过，退回画师",
                Cmd::Pick { .. } => "挑好了",
                _ => "定下来了：脸和体型不再变",
            };
            let mut lines = vec![head.to_string()];
            lines.extend(card_lines(card));
            put(json_out, card, &lines)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(Cmd, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn a_draft_taken_says_what_the_owner_let_through() {
        let say = "东家定过，照收：主色和小布太近：色相只差 29°，明度只差 0.07；要色相差 30° 以上，或者明度差 0.12 以上";
        let card = json!({"names": [{"name": "老庇"}], "status": "draft", "color": "#1F9AA0", "id": "hf-abcdefgh", "drafted": {"noted": [say]}});
        assert_eq!(card_lines(&card), ["老庇 · 在起草 · 主色 #1F9AA0 · hf-abcdefgh", say]);
    }

    #[test]
    fn face_parses() {
        assert_eq!(p("ls --json").unwrap(), (Cmd::Ls, true));
        assert_eq!(p("show").unwrap().0, Cmd::Show(None));
        assert_eq!(p("show 托尼").unwrap().0, Cmd::Show(Some("托尼".into())));
        assert_eq!(p("draft card.json --avoid 小布=#2F6FB5").unwrap().0, Cmd::Draft { file: "card.json".into(), avoid: vec![("小布".into(), "#2F6FB5".into())] });
        assert_eq!(p("draft --file c.json").unwrap().0, Cmd::Draft { file: "c.json".into(), avoid: vec![] });
        assert_eq!(p("candidates tony a.png b.png c.png").unwrap().0, Cmd::Candidates { on: "tony".into(), files: vec!["a.png".into(), "b.png".into(), "c.png".into()] });
        assert_eq!(p("sheets tony f t u").unwrap().0, Cmd::Sheets { on: "tony".into(), face: "f".into(), turn: "t".into(), full: "u".into() });
        assert_eq!(p("voice tony a.wav --json").unwrap(), (Cmd::Voice { on: "tony".into(), file: "a.wav".into() }, true));
        assert_eq!(p("review tony fail --note 手多了一指").unwrap().0, Cmd::Review { on: "tony".into(), pass: false, note: Some("手多了一指".into()) });
        assert_eq!(p("pick tony 2 --words 头发再短一点").unwrap().0, Cmd::Pick { on: "tony".into(), n: 2, words: Some("头发再短一点".into()), voice: false });
        assert_eq!(p("seal tony").unwrap().0, Cmd::Seal { on: "tony".into() });
        assert_eq!(p("get tony --to out").unwrap().0, Cmd::Get { on: "tony".into(), to: Some("out".into()) });
        for (bad, why) in [
            ("", USAGE),
            ("x", "不认识的命令：host face x"),
            ("ls a", "多写了：a"),
            ("draft", "要写身份卡的 JSON 文件：rapp host face draft card.json"),
            ("draft c --avoid 小布", "--avoid 要写成 名字=#RRGGBB：小布"),
            ("candidates tony", "要写 1 到 3 张候选图，一个候选一张"),
            ("candidates tony a b c d", "要写 1 到 3 张候选图，一个候选一张"),
            ("sheets tony f t", "要写设备和三张定妆稿：rapp host face sheets <设备> <face> <turn> <full>"),
            ("voice tony", "要写设备和一段声音：rapp host face voice <设备> <文件>（WAV、MP3、M4A、OGG，最多 1 MB）"),
            ("review tony ok", "review 后面写设备和 pass 或 fail"),
            ("pick tony 4", "pick 后面写设备和第几个（1 到 3）"),
            ("pick tony", "pick 后面写设备和第几个（1 到 3）"),
            ("seal", "要写设备（名字或编号，rapp hosts 看）"),
            ("seal --x", "不认识的选项：--x"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    /// Spec §9 F1: `seal` in a Host's terminal ends with 5. Its sandbox has no owner's token: refused before anything is
    /// sent; the service saying no is the same.
    #[test]
    fn pick_and_seal_take_the_owners_token() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        let seal = Cmd::Seal { on: "591813612".into() };
        let (code, line) = request(&seal, t.path()).unwrap_err();
        assert_eq!((code.as_str(), line.as_str(), exit_of(&code)), ("owner only", OWNER_LINE, 5));
        let pick = Cmd::Pick { on: "591813612".into(), n: 2, words: None, voice: false };
        assert_eq!(exit_of(&request(&pick, t.path()).unwrap_err().0), 5);
        assert_eq!(exit_of(&request(&seal, &t.path().join("none")).unwrap_err().0), 5, "a service from before: still nothing done");
        std::fs::write(t.path().join("owner.token"), "fake-owner\n").unwrap();
        assert_eq!(request(&seal, t.path()).unwrap(), json!({"cmd": "host_face_seal", "device": "591813612", "owner": "fake-owner"}));
        assert_eq!(request(&Cmd::Ls, t.path()).unwrap(), json!({"cmd": "host_face", "op": "ls"}), "reading needs no token");
        assert_eq!(exit_of("owner only"), 5);
        assert_eq!(line_of(&json!({"error": "owner only"})), OWNER_LINE);
        assert_eq!((exit_of("center_down"), exit_of("no_center"), exit_of("clash")), (4, 4, 1));
        assert_eq!(line_of(&json!({"error": "center_down"})), "中心服务连不上，什么也没写；过一会再来");
        assert_eq!(line_of(&json!({"error": "voice_picked"})), "没交 · 这位的声音东家已经挑定了；东家说「再来三个」以后才收新的一轮");
        assert_eq!(line_of(&json!({"error": "no_recording", "picked": false})), "没挑 · 中心服务里找不到这一段录音：让管念字的那台重交这一轮");
        assert_eq!(line_of(&json!({"error": "no_recording", "picked": true})), "东家挑的记下了，但中心服务里找不到这一段录音：东家说「再来三个」重出一轮");
        assert_eq!(line_of(&json!({"error": "clash", "reasons": ["主色和小布太近：色相只差 8°，明度只差 0.03；要色相差 30° 以上，或者明度差 0.12 以上"]})), "没交 · 和在座的分不开：\n- 主色和小布太近：色相只差 8°，明度只差 0.03；要色相差 30° 以上，或者明度差 0.12 以上");
    }

    /// The owner's token there: the owner's command. None to be had: this device's Host's, for the service to look at.
    #[test]
    fn a_voice_goes_as_the_owner_or_as_the_host() {
        let t = tempfile::tempdir().unwrap();
        let wav = t.path().join("a.wav");
        std::fs::write(&wav, b"RIFF....WAVE").unwrap();
        let data = data_encoding::BASE64.encode(b"RIFF....WAVE");
        let cmd = Cmd::Voice { on: "1".into(), file: wav.clone() };
        assert_eq!(request(&cmd, t.path()).unwrap_err().0, "unsupported", "a service from before the token");
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        assert_eq!(request(&cmd, t.path()).unwrap(), json!({"cmd": "host_face", "op": "voice", "device": "1", "file": {"data": data}}));
        std::fs::write(t.path().join("owner.token"), "fake-owner\n").unwrap();
        assert_eq!(request(&cmd, t.path()).unwrap(), json!({"cmd": "host_face_voice", "device": "1", "file": {"data": data}, "owner": "fake-owner"}));
        std::fs::write(&wav, vec![0; (1 << 20) + 1]).unwrap();
        assert_eq!(request(&cmd, t.path()).unwrap_err(), ("too_big".to_string(), VOICE_BIG_LINE.to_string()));
        assert_eq!(request(&Cmd::Voice { on: "1".into(), file: t.path().join("no") }, t.path()).unwrap_err().0, "usage");
        assert_eq!(line_of(&json!({"error": "owner only", "of": "voice"})), VOICE_OWNER_LINE);
        assert_eq!(line_of(&json!({"error": "too_big", "of": "voice", "max": 1 << 20})), VOICE_BIG_LINE);
        assert!(line_of(&json!({"error": "too_big", "of": "voice", "max": 3 << 20})).contains("3 MB"));
        let got = json!({"files": {"voice": {"mime": "audio/wav", "data": data}}});
        assert_eq!(write_pictures(&got, &t.path().join("out")).unwrap(), vec![("voice".to_string(), t.path().join("out/voice.wav"))]);
        assert_eq!(["audio/mpeg", "audio/mp4", "audio/ogg"].map(|m| file_name("voice", m)), ["voice.mp3", "voice.m4a", "voice.ogg"]);
    }

    #[test]
    fn pictures_are_read_and_written_by_their_type() {
        let t = tempfile::tempdir().unwrap();
        let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3];
        std::fs::write(t.path().join("a.png"), png).unwrap();
        let r = request(&Cmd::Candidates { on: "x".into(), files: vec![t.path().join("a.png")] }, t.path()).unwrap();
        assert_eq!(data_encoding::BASE64.decode(r["files"][0]["data"].as_str().unwrap().as_bytes()).unwrap(), png);
        assert_eq!(request(&Cmd::Candidates { on: "x".into(), files: vec![t.path().join("no.png")] }, t.path()).unwrap_err().0, "usage");
        let got = json!({"files": {"face": {"mime": "image/png", "data": data_encoding::BASE64.encode(&png)}, "turn": {"mime": "image/webp", "data": "AAAA"}}});
        let w = write_pictures(&got, &t.path().join("out")).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(std::fs::read(t.path().join("out/face.png")).unwrap(), png);
        assert!(t.path().join("out/turn.webp").exists());
        assert_eq!(file_name("c1", "image/jpeg"), "c1.jpg");
        assert_eq!(file_name("v1", "audio/wav"), "v1.wav");
        assert_eq!(file_name("vh2", "audio/wav"), "vh2.wav");
    }

    fn voices(files: &[&str], meta: Option<&str>, backfill: bool, note: Option<&str>) -> Cmd {
        Cmd::Voices {
            on: "537063009".into(),
            files: files.iter().map(PathBuf::from).collect(),
            text: "你好".into(),
            desc: "明亮的女声".into(),
            meta: meta.map(PathBuf::from),
            backfill,
            note: note.map(String::from),
        }
    }

    /// Host-onboard spec §4: 1 to 5 recordings, the sentence and the description always; a backfill is the one recording.
    #[test]
    fn voices_parse() {
        assert_eq!(p("voices 537063009 a.wav b.wav --text 你好 --desc 明亮的女声").unwrap(), (voices(&["a.wav", "b.wav"], None, false, None), false));
        assert_eq!(p("voices 537063009 1 2 3 4 5 --desc 明亮的女声 --text 你好 --meta m.json --json").unwrap(), (voices(&["1", "2", "3", "4", "5"], Some("m.json"), false, None), true));
        assert_eq!(
            p("voices 537063009 ref.wav --text 你好 --desc 明亮的女声 --backfill-locked --note 和高桥c1相似0.9877").unwrap().0,
            voices(&["ref.wav"], None, true, Some("和高桥c1相似0.9877"))
        );
        for (bad, why) in [
            ("voices", "要写设备（名字或编号，rapp hosts 看）"),
            ("voices x a.wav --desc d", "要写 --text <参考句>"),
            ("voices x a.wav --text t", "要写 --desc <声音的描述>"),
            ("voices x --text t --desc d", "要写 1 到 5 段声音候选（WAV）"),
            ("voices x 1 2 3 4 5 6 --text t --desc d", "要写 1 到 5 段声音候选（WAV）"),
            ("voices x a.wav b.wav --text t --desc d --backfill-locked", "补录只交一段：12-30 定下的那一段"),
            ("voices x --text t --desc d --backfill-locked", "补录只交一段：12-30 定下的那一段"),
            ("voices x a.wav --text t --desc d --voice", "--voice 只用在 pick"),
            ("pick x 1 --backfill-locked", "--backfill-locked 只用在 voices"),
            ("candidates x a.png --text t", "--text 只用在 voices"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    #[test]
    fn voices_request() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("a.wav"), b"RIFF").unwrap();
        let a = t.path().join("a.wav").display().to_string();
        let cmd = |meta: Option<&Path>, backfill, note: Option<&str>| Cmd::Voices { on: "537063009".into(), files: vec![a.clone().into()], text: "你好".into(), desc: "明亮".into(), meta: meta.map(Path::to_path_buf), backfill, note: note.map(String::from) };
        let data = data_encoding::BASE64.encode(b"RIFF");
        assert_eq!(
            request(&cmd(None, false, None), t.path()).unwrap(),
            json!({"cmd": "host_face", "op": "voices", "device": "537063009", "files": [{"data": data}], "text": "你好", "desc": "明亮", "meta": null, "backfill": false, "note": null}),
            "no owner's token: the device that makes voices hands them in"
        );
        let r = request(&cmd(None, true, Some("东家定的")), t.path()).unwrap();
        assert_eq!((r["backfill"].clone(), r["note"].clone(), r.get("owner")), (json!(true), json!("东家定的"), None));
        let m = t.path().join("m.json");
        std::fs::write(&m, r#"[{"made_by": {"service": "rapp-tts"}, "too_close": false}]"#).unwrap();
        assert_eq!(request(&cmd(Some(&m), false, None), t.path()).unwrap()["meta"], json!([{"made_by": {"service": "rapp-tts"}, "too_close": false}]));
        for (bad, why) in [(r#"{"a": 1}"#, "不是 JSON 数组"), ("[1, 2]", "有 2 项，录音有 1 段：要一样多"), ("nope", "不是 JSON")] {
            std::fs::write(&m, bad).unwrap();
            let (code, line) = request(&cmd(Some(&m), false, None), t.path()).unwrap_err();
            assert_eq!(code, "usage");
            assert!(line.contains(why), "{bad}: {line}");
        }
        let (code, _) = request(&Cmd::Voices { on: "x".into(), files: vec![t.path().join("no.wav")], text: "t".into(), desc: "d".into(), meta: None, backfill: false, note: None }, t.path()).unwrap_err();
        assert_eq!(code, "usage");
    }

    #[test]
    fn pick_voice_parse() {
        assert_eq!(p("pick tony 5 --voice").unwrap().0, Cmd::Pick { on: "tony".into(), n: 5, words: None, voice: true });
        assert_eq!(p("pick tony 1 --voice --json").unwrap(), (Cmd::Pick { on: "tony".into(), n: 1, words: None, voice: true }, true));
        for (bad, why) in [
            ("pick tony 6 --voice", "pick --voice 后面写设备和第几段（1 到 5）"),
            ("pick tony 0 --voice", "pick --voice 后面写设备和第几段（1 到 5）"),
            ("pick tony --voice", "pick --voice 后面写设备和第几段（1 到 5）"),
            ("pick tony 4", "pick 后面写设备和第几个（1 到 3）"),
            ("pick tony 2 --voice --words 再亮一点", "挑声音不带 --words"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    /// What the voice refusals and answers say (host-onboard spec §4, R3.4, the backfill of 12-31).
    #[test]
    fn voice_lines_and_heads() {
        let v = voices(&["a.wav"], None, false, None);
        let line = |r: Value| line_for(&v, &r);
        assert_eq!(line(json!({"error": "not_voice_maker"})), "没交 · 这台在名录里没有登记「念字」服务（tts），只收管念字的那台交的声音");
        assert_eq!(line(json!({"error": "not_wav", "n": 2, "message": "只收单声道"})), "没交 · 第 2 段：只收单声道");
        assert_eq!(line(json!({"error": "backfill_device"})), "没补 · 这个设备号不在补录的七位里");
        assert_eq!(line(json!({"error": "backfill_maker"})), "没补 · 补录只收高桥那台（537063009）交的");
        assert_eq!(line(json!({"error": "backfill_done"})), "没补 · 这位的声音已经定了，补录每位只能一次");
        assert_eq!(line(json!({"error": "backfill_closed"})), "没补 · 补录 2027-01-15 起关了");
        let pick = Cmd::Pick { on: "x".into(), n: 1, words: None, voice: true };
        assert_eq!(line_for(&pick, &json!({"error": "state"})), "这位还没有声音候选");
        assert!(line_for(&Cmd::Pick { on: "x".into(), n: 1, words: None, voice: false }, &json!({"error": "state"})).contains("卡还没到这一步"));
        assert_eq!(line(json!({"error": "too_big"})), "没交 · 声音太大：每段不超过 1 MB，一轮加起来不超过 5 MB");
        assert_eq!(line_for(&Cmd::Candidates { on: "x".into(), files: vec![] }, &json!({"error": "too_big"})), "没交 · 太大了：一位的图和声音加起来不超过 3 MB");
        assert_eq!(line(json!({"error": "center_down"})), "中心服务连不上，什么也没写；过一会再来");
        assert_eq!((exit_of("not_voice_maker"), exit_of("backfill_done"), exit_of("not_wav")), (1, 1, 1));
        assert_eq!(voice_head(&v, &json!({"voice": {}})), "声音候选交上去了，等东家在圆桌里挑");
        assert_eq!(voice_head(&voices(&["a.wav"], None, true, None), &json!({"voice": {}, "backfilled": true})), "补录好了：记成东家 12-30 定的那一段");
        assert_eq!(voice_head(&Cmd::Pick { on: "x".into(), n: 2, words: None, voice: true }, &json!({"voice": {}})), "声音挑好了");
        let cands = json!({"status": "candidates", "version": 2, "candidates": [
            {"n": 1, "seconds": 8.4, "too_close": false},
            {"n": 2, "seconds": 6.0, "too_close": true, "closest": {"name": "小三", "similarity": 0.91}}]});
        assert_eq!(voice_lines(&cands), ["声音 · 等东家挑（第 2 轮）", "第 1 段 · 8.4 秒", "第 2 段 · 6 秒 · 和小三太像"]);
        assert_eq!(voice_lines(&json!({"status": "picked", "picked": {"n": 2, "by": "owner"}})), ["声音 · 挑定了：第 2 段"]);
        assert_eq!(voice_lines(&json!({"status": "picked", "picked": {"n": null, "source": "从 rapp-tts 原来的锁定补录"}})), ["声音 · 挑定了（从 rapp-tts 原来的锁定补录）"]);
        assert_eq!(voice_lines(&Value::Null), ["还没有声音候选"]);
    }
}
