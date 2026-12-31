//! `rapp term ls|open|send|read|wait|end` (term-commands spec §4): a program looks after the terminals of this device and of
//! others through the local service's IPC. `rapp term park|resume` (session-history spec §7.3) put one away and take one up
//! again. `rapp term hist|show` (session-history spec §7.1) tell what became of this device's.
//! The result goes to stdout; a failure is one line on stderr. With `--json` stdout has exactly one JSON object, either way.
//! What is sent, or run in a new terminal, is in no message.

use crate::ipc::{self, Gone};
use crate::say::plain;
use crate::session::{self, Session};
use serde_json::{json, Value};
use std::io::Write;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, Lines};

pub const VERBS: [&str; 13] = ["ls", "open", "send", "read", "wait", "end", "park", "resume", "keep", "hist", "show", "risk", "clean"];
/// The most bytes one `send` takes: `pty::reply::MAX_TEXT` of rapp-term.
pub(crate) const MAX_TEXT: usize = 3000;
/// The most rows of history one `read` takes: `wire::MAX_HISTORY` of rapp-term.
const MAX_LINES: u32 = 2000;
/// How long an answer may take: longer than the service gives a command for another device (146 s and 72 s), and rapp-term
/// here, with its start (105 s and 35 s).
const OPEN_CALL: Duration = Duration::from_secs(150);
pub(crate) const CALL: Duration = Duration::from_secs(75);
/// How long `wait` waits, in seconds, unless told.
const TIMEOUT: u64 = 100;
/// Without `--after`, how long a terminal has to begin.
const BEGIN: Duration = Duration::from_secs(3);
/// The most ids a line about an ambiguous name has: any number of ended terminals can have one name.
const MAX_IDS: usize = 8;
/// Before the list is asked for again, and a terminal that is not on it. Another device gets more and more time, up to 8
/// times this: each try may ask the relay for it, which allows 60 a minute for all that want to reach that device.
const AGAIN: Duration = Duration::from_millis(500);
/// The least time another device has for a lookup once its terminal was found, past the timeout too: the way there can be slow.
const FAR_LOOK: Duration = Duration::from_secs(5);

/// The codes made here; the others are the service's and rapp-term's.
const NO_SERVICE: &str = "not_running";
const USAGE: &str = "usage";
const FAILED: &str = "failed";

const WORKING: &str = "working";
/// What the last column of `ls` says of a terminal that stays, and of one handed to the Host (adopt-term spec §2.3).
const KEPT: &str = "常驻";
const ADOPTED: &str = "接管";
/// What `wait` says of a terminal without a state.
const UNKNOWN: &str = "unknown";

#[derive(Debug, PartialEq)]
pub enum What {
    Ls { device: Option<String> },
    /// `cwd` as it was typed; none is the current directory, on another device the home there.
    /// `hold`: how long to wait for a person when the command must be let through (exec-permission spec §4.6).
    /// `no_pin`: its program's conversation gets no id of rApp's. `keep`: it stays, and does not count among the 8 at work.
    Open {
        device: Option<String>,
        name: Option<String>,
        cwd: Option<String>,
        argv: Vec<String>,
        hold: Option<u64>,
        no_pin: bool,
        note: Option<String>,
        keep: bool,
    },
    /// `allow_once`, `deny`: the answers to a permission question (§4.5); `note`: why, or an opinion (§4.4, §4.8).
    Send { at: Session, text: String, enter: bool, keys: Vec<String>, answer: Option<u64>, gate: Gate },
    Read { at: Session, lines: u32 },
    /// `timeout` in seconds.
    Wait { at: Session, after: Option<u64>, timeout: u64 },
    /// `used`: which lessons the work used (lesson-used spec §1); empty for none.
    End { at: Session, used: Option<Vec<u32>> },
    /// `force`: also while its program works or asks.
    Park { at: Session, force: bool },
    /// Mark it as one that stays (not among the 8 at work), or with `off` as one that does not.
    Keep { at: Session, off: bool },
    /// `run`: the command it pre-types is run at once.
    Resume { at: Session, run: bool },
    /// Mark it 外部风险, or with `off` take the mark off once a person allows it (external-risk card spec §3.2), waiting `hold`.
    Risk { at: Session, off: bool, hold: Option<u64> },
    Hist { device: Option<String> },
    Show { at: Session },
    /// Close the empty terminals of `device` (term-clean spec §6); with `dry` only list them.
    Clean { device: Option<String>, dry: bool },
    /// What a clean did to `keys`, undone.
    CleanUndo { keys: Vec<String> },
}

/// Whether `args` (from `term` on) are one of these commands, and then whether `--json` is among its options.
pub fn asked(args: &[String]) -> Option<bool> {
    let [term, verb, rest @ ..] = args else { return None };
    (term == "term" && VERBS.contains(&verb.as_str())).then(|| rest.iter().take_while(|a| *a != "--").any(|a| a == "--json"))
}

/// The word after an option; an empty one (a variable that is not set) is none.
fn value<'a>(it: &mut impl Iterator<Item = &'a String>, missing: &str) -> Result<String, String> {
    it.next().filter(|v| !v.is_empty() && !v.starts_with("--")).cloned().ok_or_else(|| missing.into())
}

fn number<'a, T: std::str::FromStr>(it: &mut impl Iterator<Item = &'a String>, bad: &str) -> Result<T, String> {
    value(it, bad)?.parse().map_err(|_| bad.into())
}

/// The options and words behind `verb`. The error never has a word of what was to be sent or run, quoted or not.
/// What a send says to the gates (exec-permission spec §4.4–§4.8).
#[derive(Debug, PartialEq, Default, Clone)]
pub struct Gate {
    pub hold: Option<u64>,
    pub note: Option<String>,
    pub allow_once: bool,
    pub deny: bool,
}

/// The settings of the crew's sandbox the service writes in `local/` (`rapp_term::gate::crew::FILE`).
const CREW_SANDBOX: &str = "crew-sandbox.json";

/// The longest `--hold`, in seconds, and the longest `--note`, in characters.
const HOLD_MAX: u64 = 600;
const NOTE_MAX: usize = 200;

pub fn parse(verb: &str, args: &[String]) -> Result<(What, bool), String> {
    const ANSWER: &str = "--answer 后面要写状态号（rapp term ls 的第 4 列）";
    let hold_error = || format!("--hold 后面要写秒数，1 到 {HOLD_MAX}");
    const AFTER: &str = "--after 后面要写状态号（rapp term send 打印的那个）";
    const KEYS: &str = "--keys 后面要写键名，用逗号分开";
    const TIMEOUT_ERROR: &str = "--timeout 后面要写秒数，最少 1";
    let lines_error = || format!("--lines 后面要写 0 到 {MAX_LINES} 的数");
    let (args, tail) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], Some(&args[i + 1..])),
        None => (args, None),
    };
    let (mut json, mut words) = (false, Vec::new());
    let (mut device, mut name, mut cwd) = (None, None, None);
    let (mut enter, mut keys, mut answer) = (true, Vec::new(), None);
    let (mut lines, mut after, mut timeout) = (0, None, TIMEOUT);
    let mut gate = Gate::default();
    let (mut no_pin, mut force, mut run) = (false, false, false);
    let (mut keep, mut off) = (false, false);
    let (mut dry, mut undo) = (false, false);
    let mut sandbox = false;
    let mut used = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (verb, a.as_str()) {
            (_, "--json") => json = true,
            ("open", "--on") => device = Some(value(&mut it, "--on 后面要写设备")?),
            ("open", "--name") => name = Some(value(&mut it, "--name 后面要写名字")?),
            ("open", "--cwd") => cwd = Some(value(&mut it, "--cwd 后面要写目录")?),
            ("open", "--no-pin") => no_pin = true,
            ("open", "--keep") => keep = true,
            ("open", "--sandbox") => sandbox = true,
            ("keep" | "risk", "--off") => off = true,
            ("risk", "--on") => device = Some(value(&mut it, "--on 后面要写设备")?),
            ("park", "--force") => force = true,
            ("clean", "--dry-run") => dry = true,
            ("clean", "--undo") => undo = true,
            ("end", "--used") => {
                const HOW: &str = "--used 后面写用到的经验序号，用逗号分开，比如 --used 3,4；一条也没用到写 --used none";
                #[cfg(feature = "full")]
                {
                    used = Some(rapp_patrol::lessons::parse_used(&value(&mut it, HOW)?)?);
                }
                // The JetKVM build has no Host, so no lessons to name (rapp-edge design §3.1).
                #[cfg(not(feature = "full"))]
                return Err(format!("这台设备上没有 Host，不用写 --used（{HOW}）"));
            }
            ("resume", "--run") => run = true,
            ("send", "--no-enter") => enter = false,
            ("send", "--keys") => {
                keys = value(&mut it, KEYS)?.split(',').map(String::from).collect();
                if keys.iter().any(String::is_empty) {
                    return Err(KEYS.into());
                }
            }
            ("send", "--answer") => answer = Some(number(&mut it, ANSWER)?),
            ("send" | "open" | "risk", "--hold") => {
                let h: u64 = number(&mut it, &hold_error())?;
                if !(1..=HOLD_MAX).contains(&h) {
                    return Err(hold_error());
                }
                gate.hold = Some(h);
            }
            ("send" | "open", "--note") => {
                let n = value(&mut it, "--note 后面要写一句话")?;
                if n.trim().is_empty() || n.chars().count() > NOTE_MAX {
                    return Err(format!("--note 要写 1 到 {NOTE_MAX} 个字"));
                }
                gate.note = Some(n);
            }
            ("send", "--allow-once") => gate.allow_once = true,
            ("send", "--deny") => gate.deny = true,
            ("read", "--lines") => {
                lines = number(&mut it, &lines_error())?;
                if lines > MAX_LINES {
                    return Err(lines_error());
                }
            }
            // `-` is what `send` prints when there is no number.
            ("wait", "--after") => {
                after = match value(&mut it, AFTER)?.as_str() {
                    "-" => None,
                    n => Some(n.parse().map_err(|_| AFTER)?),
                }
            }
            ("wait", "--timeout") => {
                timeout = number(&mut it, TIMEOUT_ERROR)?;
                if timeout == 0 {
                    return Err(TIMEOUT_ERROR.into());
                }
            }
            ("open", w) if w.starts_with("--") => return Err("有不认识的选项；要运行的命令写在 -- 后面".into()),
            ("send", w) if w.starts_with("--") => return Err("有不认识的选项；以 -- 开头的文字写在 -- 后面".into()),
            (_, w) if w.starts_with("--") => return Err(format!("不认识的选项：{}", plain(w))),
            _ => words.push(a.clone()),
        }
    }
    let what = match verb {
        "open" if !words.is_empty() => return Err("要运行的命令写在 -- 后面".into()),
        "open" => {
            let mut argv = tail.unwrap_or_default().to_vec();
            // In the crew's sandbox (SF-261213-31 ③): the settings rApp wrote here, right after the program.
            if sandbox {
                if device.is_some() {
                    return Err("--sandbox 只能在这台电脑上开".into());
                }
                if argv.first().and_then(|p| std::path::Path::new(p).file_name()).and_then(|n| n.to_str()) != Some("claude") {
                    return Err("--sandbox 只管 Claude Code：-- 后面要是 claude".into());
                }
                let f = crate::ipc::local_dir().join(CREW_SANDBOX);
                argv.splice(1..1, ["--settings".to_string(), f.display().to_string()]);
            }
            What::Open { device, name, cwd, argv, hold: gate.hold, no_pin, note: gate.note, keep }
        }
        "send" => {
            words.extend(tail.filter(|t| !t.is_empty()).map(|t| t.join(" ")));
            let mut words = words.into_iter();
            let at = words.next().ok_or("要写会话和文字")?;
            // An answer by its flag, or a note on the question alone, has no text.
            let bare = gate.allow_once || gate.deny || (gate.note.is_some() && answer.is_some());
            let text = match words.next() {
                Some(t) => t,
                None if bare => String::new(),
                None => return Err("要写文字；只按键就写 '' --no-enter --keys 键".into()),
            };
            if words.next().is_some() {
                return Err("文字只能写一段，用引号括起来".into());
            }
            if gate.allow_once && gate.deny {
                return Err("--allow-once 和 --deny 只能写一个".into());
            }
            if (gate.allow_once || gate.deny) && answer.is_none() {
                return Err("--allow-once、--deny 要和 --answer 状态号一起写".into());
            }
            if (gate.allow_once || gate.deny) && (!text.is_empty() || !keys.is_empty()) {
                return Err("--allow-once、--deny 不带文字和键".into());
            }
            let enter = enter && !(gate.allow_once || gate.deny || (bare && text.is_empty()));
            What::Send { at: session::parse(&at)?, text, enter, keys, answer, gate }
        }
        "clean" => {
            words.extend(tail.unwrap_or_default().iter().cloned());
            if undo {
                if dry {
                    return Err("--undo 和 --dry-run 不能一起写".into());
                }
                if words.is_empty() || words.iter().any(String::is_empty) {
                    return Err("--undo 后面要写编号（rapp term clean 打印的第 1 列）".into());
                }
                return Ok((What::CleanUndo { keys: words }, json));
            }
            if let Some(extra) = words.get(1) {
                return Err(format!("多写了：{}", plain(extra)));
            }
            let device = words.pop();
            if device.as_deref() == Some("") {
                return Err("设备不能是空的".into());
            }
            What::Clean { device, dry }
        }
        _ => {
            words.extend(tail.unwrap_or_default().iter().cloned());
            if let Some(extra) = words.get(1) {
                return Err(format!("多写了：{}", plain(extra)));
            }
            let word = words.pop();
            if matches!(verb, "ls" | "hist") {
                if word.as_deref() == Some("") {
                    return Err("设备不能是空的".into());
                }
                let what = if verb == "ls" { What::Ls { device: word } } else { What::Hist { device: word } };
                return Ok((what, json));
            }
            let mut at = session::parse(&word.ok_or("要写会话")?)?;
            if let Some(d) = device {
                if at.device.is_some() {
                    return Err("设备写了两次：写 <设备>/<会话> 或 --on 设备，选一个".into());
                }
                at.device = Some(d);
            }
            match verb {
                "risk" => What::Risk { at, off, hold: gate.hold },
                "read" => What::Read { at, lines },
                "wait" => What::Wait { at, after, timeout },
                "show" => What::Show { at },
                "park" => What::Park { at, force },
                "keep" => What::Keep { at, off },
                "resume" => What::Resume { at, run },
                _ => What::End { at, used },
            }
        }
    };
    Ok((what, json))
}

/// What a text sent to a Host's terminal adds on stderr (host-send spec §5).
const HOST_HINT: &str = "给 Host 送话可以用 rapp host send：收不下会直接告诉你，Host 也知道是谁送的";

/// [`HOST_HINT`] after `text` went to the terminal of the answer `r`, when that is a Host's; not for an answer to a
/// question (`answer`), keys alone, or `--json`.
fn host_hint(r: &Value, text: &str, answer: Option<u64>, json: bool) -> Option<&'static str> {
    (r["host_agent"] == true && answer.is_none() && !text.is_empty() && !json).then_some(HOST_HINT)
}

/// The exit code for an error (spec §4.2).
pub(crate) fn exit(code: &str) -> i32 {
    match code {
        "not found" | "ambiguous" | "gone" => 1,
        USAGE | "too long" | "unknown key" | "not a key" | "empty" | "invalid name" | "invalid command" | "no such directory" | "no used" | "bad used" => 2,
        "asking" => 4,
        "not own" | "no caller" | "only host" | "far clean" => 5,
        "not cleaned" => 1,
        "denied" | "only person" | "risk card" | "crew" => 6,
        "cannot adopt" => 2,
        "no host" => 1,
        "waiting" => 7,
        _ => 3,
    }
}

/// The code and the line for the answer `r` to the command `verb`, which is a refusal.
pub(crate) fn failure<'a>(verb: &str, r: &'a Value) -> (&'a str, String) {
    let (code, line) = reason(verb, r, r["device_name"].is_string());
    let line = match code {
        // These are about this device.
        "no key" => line,
        NO_SERVICE => match r["device"].as_str() {
            Some(device) => format!("没有问到 {}；{line}", plain(device)),
            None => line,
        },
        _ => named(r, &line),
    };
    (code, line)
}

/// `line` about the device the answer `r` is from, with its name in front when that is another one.
pub(crate) fn named(r: &Value, line: &str) -> String {
    match r["device_name"].as_str() {
        Some(name) => format!("{}：{line}", plain(name)),
        None => line.into(),
    }
}

/// [`failure`] without the device's name; `far`: it is another one.
fn reason<'a>(verb: &str, r: &'a Value, far: bool) -> (&'a str, String) {
    let code = r["error"].as_str().unwrap_or_default();
    let text = |k: &str| plain(r[k].as_str().unwrap_or_default());
    let line = match code {
        "not found" if verb == "show" => "没有这个终端的记录；开着的用 rapp term ls 看，结束了的用 rapp term hist 看",
        "not found" if verb == "resume" => "没有这个终端的记录；结束了的用 rapp term hist 看",
        "not found" => "没有这个终端，可能已经结束；用 rapp term ls 看现有的",
        "ambiguous" => {
            let ids: Vec<String> = r["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).map(plain).collect();
            let more = if ids.len() > MAX_IDS { format!(" 等 {} 个", ids.len()) } else { String::new() };
            return (code, format!("有不止一个终端叫这个名字，改写编号：{}{more}", ids[..ids.len().min(MAX_IDS)].join("、")));
        }
        "gone" if verb == "open" => "新终端刚开就结束了；看看它的 shell 能不能正常启动",
        "gone" => "这个终端已经结束",
        "busy" if verb == "park" => "程序还在干活或在等确认，没有收起；等它停下（rapp term wait）再收，或者加 --force",
        "busy" => "有终端没有回应，等一会再试",
        // The Host's lessons (lesson-used spec §1): told how to say it, and which there are.
        "no used" => {
            return (
                code,
                format!(
                    "终端没有结束：收回你开的终端要说这件活用到了哪几条经验，写 rapp term end {} --used <序号,…>，一条也没用到写 --used none。照着做了、或者靠它躲开了一次错才算用到，只是读到不算。{}",
                    cell(&r["term"]),
                    lessons_now(r)
                ),
            )
        }
        "bad used" => {
            let unknown: Vec<String> = r["unknown"].as_array().into_iter().flatten().map(cell).collect();
            let which = if unknown.is_empty() { String::new() } else { format!("第 {} 条", unknown.join("、")) };
            return (code, format!("终端没有结束：经验文件里没有{which}这样的序号。{}", lessons_now(r)));
        }
        "live" if verb == "resume" => "这个终端还开着，不用接回",
        "live" => "这个终端还开着",
        "old window" => "这个终端是旧版本开的，重开后再用",
        "asking" => {
            "终端停在确认框，没有送。先用 rapp term read 看它问什么；权限确认框用 --allow-once 或 --deny 加 --answer 状态号（rapp term ls 的第 4 列）答复，只有开它的终端能答复"
        }
        "denied" if verb == "adopt" => {
            return (code, match r["why"].as_str() {
                Some("off") => "这台设备没开确认卡片，不能从终端里交给 Host；请东家在 rApp 里交".into(),
                Some("void") => "卡片作废了（那个终端没了），没有交给 Host".into(),
                Some("expired") => "60 分钟没人答，卡片过期了，没有交给 Host".into(),
                _ => "东家没有同意，没有交给 Host".into(),
            })
        }
        "denied" if verb == "risk" => {
            return (code, match r["why"].as_str() {
                Some("off") => "这台设备没开确认卡片，不能用命令取消外部风险；请东家在 rApp 卡片的「⋯」里取消".into(),
                Some("void") => "卡片作废了（那个终端没了），外部风险标还在".into(),
                Some("expired") => "60 分钟没人答，卡片过期了，外部风险标还在".into(),
                _ => "东家没有同意，外部风险标还在".into(),
            })
        }
        "denied" => {
            return (code, match r["why"].as_str() {
                Some("void") => "卡片作废了：等东家答复的时候那个终端变了（有人打了字、状态变了或终端没了），什么都没有送".into(),
                Some("expired") => "60 分钟没人答，卡片过期了，什么都没有送".into(),
                _ => match r["said"].as_str().filter(|s| !s.is_empty()) {
                    Some(s) => format!("东家没有同意，什么都没有送。东家说：{}", plain(s)),
                    None => "东家没有同意，什么都没有送".into(),
                },
            })
        }
        "waiting" if verb == "adopt" => "在等东家在 rApp 里点「允许交」：卡片还在，还没交给 Host。用同样的参数再运行一次接着等",
        "cannot adopt" => return (code, format!("不能交给 Host：{}", text("msg"))),
        // Only an older device still has a cap (slots-unlimited).
        "adopt full" => "那台设备的 rApp 是旧版：Host 最多管 8 个交过来的终端；先升级那台的 rApp，或者收回一个（rapp host release <会话>）",
        "no host" => "没有在岗的 Host；在「Host」设置里打开它",
        "crew" => "接管的终端、Host 开的小弟和它们开的终端不能收回；请东家或 Host 来收回",
        "waiting" if verb == "risk" => "在等东家在 rApp 里点「允许取消」：卡片还在，外部风险标还没取消。用同样的参数再运行一次接着等",
        "waiting" => "在等东家答复：卡片还在，东家批了会自己送进去。用同样的参数再运行一次接着等",
        "risk card" => "外部风险卡片不能做这件事",
        "only person" => "这件事只有东家能做，没有送。确认框在东家手机的「需要你」里；不要换办法绕过，可以用 --note 附一句意见",
        "changed" => "终端的状态变了，没有送；用 rapp term read 再看一遍",
        "typed" if r["why"] == "starting" => {
            "终端里的 shell 还没起来（启动文件还在跑，可能停在一句提问上），没有送；用 rapp term read 看它在问什么：是「是/否」提问就送 n 跳过，别的请东家在 rApp 里答"
        }
        "typed" if r["why"] == "line" => {
            "终端的命令行上已经有字（有人打了一半，或者上一条还没送完），没有送；用 rapp term read 看一眼，等它回到空的提示符再送"
        }
        "typed" => "确认框出来以后有人打过字，没有送；用 rapp term read 再看一遍",
        "too long" if verb == "open" => return (code, format!("启动命令太长，没有开终端；最多 {MAX_TEXT} 字节")),
        "too long" => return (code, format!("太长，没有送；文字最多 {MAX_TEXT} 字节，键最多 100 个")),
        "unknown key" => {
            "有不认识的键名，没有送。能写 Esc、Enter、Tab、Space、Backspace、Delete、Up、Down、Left、Right、Home、End、PageUp、PageDown、F1 到 F12 和单个字符，前面可以加 Ctrl-、Alt-、Shift-"
        }
        "not a key" => {
            "这个确认框只收按键，没有送。先用 rapp term read 看有哪些选项，再把文字写成选项前面的那个字符，比如 1；要按别的键就写 '' --no-enter --keys 键"
        }
        "empty" => "没有东西可送；写文字或 --keys，或者去掉 --no-enter",
        "no caller" => "不知道是哪个终端在运行这条命令；收起、接回、结束、答复和标常驻，要在开它的那个 rApp 终端里运行",
        "not own" => "这个终端不是当前终端开的；收起、接回、结束、答复和标常驻，要在开它的那个终端里运行",
        "only host" => "只有 Host 和东家能清理终端；小弟只能 --dry-run 看",
        "far clean" => "别的设备只能 --dry-run 看；要关就在 rApp 里按「清理」，或者让那台的 Host 清",
        "not cleaned" => "这个编号不是清理关掉的；只有 rapp term clean 关掉、拿掉的才能 --undo",
        "too many" => "当前终端开的、在干活的终端太多：同时在干活的不超过 8 个，常驻的不算，常驻不限个数；先用 rapp term end 结束不用的",
        // Only an older device still has a cap (slots-unlimited).
        "keep full" if verb == "keep" => "那台设备的 rApp 是旧版：常驻最多 4 个，没有标；先升级那台的 rApp，或者用 rapp term keep <编号> --off 取消一个、rapp term end 结束不用的常驻终端",
        "keep full" => "那台设备的 rApp 是旧版：常驻最多 4 个，没有开终端；先升级那台的 rApp，或者用 rapp term keep <编号> --off 取消一个、rapp term end 结束不用的常驻终端",
        "invalid name" => "名字不能用，没有开终端；不能有冒号、句点和控制字符",
        "no such directory" => "没有这个目录，没有开终端；用 --cwd 写一个有的目录",
        "no prompt" => return (code, no_prompt(r)),
        "left open" => {
            return (code, format!("启动命令没有运行，新终端也没能关掉：{}/{}；看一下，不用就结束它", text("device"), text("term")));
        }
        "invalid command" => "启动命令里有控制字符，没有开终端",
        // rapp-term's `ai_start::crew_words`, which checks that it is the same.
        "no model" => {
            "没写模型，没有开终端；派小弟要写明模型和深度，比如：claude --model claude-opus-5-6 --effort high；codex -m gpt-6.2-sol -c model_reasoning_effort=high；agy --model gemini-4-neon-high"
        }
        "unsupported" if matches!(verb, "park" | "resume") => "这个系统上还不能收起和接回终端",
        "unsupported" => "这个系统上还不能用命令开终端",
        "unreadable" => "这个终端的记录读不出来；看看磁盘和数据目录的权限，再试一次",
        "unsure" => match verb {
            "open" => "没有等到回应，终端可能已经开了；先用 rapp term ls 看，再决定要不要重开",
            "end" => "没有等到回应，终端可能已经结束，也可能过一会才结束；用 rapp term ls 看，还在就再结束一次",
            "park" => "没有等到回应，终端可能已经收起，也可能过一会才收起；用 rapp term ls 看，还在就再收一次",
            "resume" => "没有等到回应，终端可能已经接回；先用 rapp term ls 看，再决定要不要重接",
            _ => "没有等到回应，文字可能已经送到；先用 rapp term read 看，再决定要不要重送",
        },
        // Of the others, only an older service says this.
        "other device" if matches!(verb, "hist" | "show") => "终端历史只能在它自己的设备上看；到那台设备上运行 rapp term hist 或 rapp term show",
        "old device" => "版本旧，不支持这条 rapp term 命令，什么都没做；先在那台设备上更新 rApp",
        "offline" => "连不上，什么都没做",
        "no key" => "本机还没有接入，连不上别的设备",
        "unknown device" if far => "没有这样的设备",
        "unknown device" => "没有这样的设备；管本机的终端不用写设备",
        // Either of the two may be the one without.
        "no id yet" if far => "两台设备里有一台还没有编号，等它的 rApp 启动好再试",
        "no id yet" => "本机还没有编号，等 rApp 启动好再试",
        "unknown cmd" if far => "rApp 服务版本旧，重开 rApp 再试",
        "unknown cmd" => "本机的 rApp 服务版本旧，重开 rApp 再试",
        // The files are those of a service that is gone.
        NO_SERVICE | "bad token" if !far => return (NO_SERVICE, crate::NOT_RUNNING.into()),
        _ => return (FAILED, told(code, far)),
    };
    // Without the device, that is the list of this one.
    (code, if far { line.replace("rapp term ls", &format!("rapp term ls {}", word(&text("device")))) } else { line.into() })
}

/// The line for a new terminal that never came to its prompt: what rApp said no to, and the last rows of its screen, which
/// show what held it up (term-commands spec §15.4).
fn no_prompt(r: &Value) -> String {
    let mut line = "新终端一直没有停在空的提示符，启动命令没有运行，终端已经关掉".to_string();
    if let Some(n) = r["skipped"].as_u64().filter(|n| *n > 0) {
        line += &format!("；启动时的提问 rApp 替它答了 {n} 次「否」");
    }
    let rows: Vec<String> = r["screen"].as_array().into_iter().flatten().filter_map(Value::as_str).map(plain).collect();
    if rows.is_empty() {
        return line + "；没有 rApp 钩子的 shell 不能带启动命令";
    }
    line += "。屏幕最后几行：";
    for row in rows {
        line += &format!("「{}」", row.trim());
    }
    line + "。多半是 shell 的启动文件（~/.zshrc 之类）在等人答话：在 rApp 里开一个终端看它问什么、答一次，再重开"
}

/// The numbered lessons in the answer `r`, for the Host to pick from.
fn lessons_now(r: &Value) -> String {
    let all: Vec<String> = r["lessons"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| format!("{} {}", cell(&e["n"]), if e["title"].as_str().unwrap_or_default().is_empty() { String::new() } else { shown(&e["title"]) }).trim_end().to_string())
        .collect();
    match all.is_empty() {
        true => "用 rapp host lessons 看现有的序号".into(),
        false => format!("现有的：{}", all.join("；")),
    }
}

/// `s` as one word of a command line.
fn word(s: &str) -> String {
    match s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) {
        true => s.into(),
        false => format!("'{}'", s.replace('\'', r"'\''")),
    }
}

/// The line for an error that is no code: the texts of rapp-term and the service, which have no number to go by. `far`: those
/// of another device.
fn told(error: &str, far: bool) -> String {
    let there = |line: &str| match far {
        true => line.replace("这台 Mac", "那台 Mac").replace("在 系统设置", "在那台 Mac 的 系统设置"),
        false => line.into(),
    };
    // With what the dialog says behind it, where that could be read.
    if let Some(dialog) = error.strip_prefix("a system dialog is up on that Mac") {
        return there("这台 Mac 上有系统弹框，没有开终端；先答复它，再开一次") + &plain(dialog);
    }
    let line = match error {
        // The device password, which is no unlock password: a locked screen or app lock stops none of this (SF-261213-29).
        "password required" | "bad password" => "还没在 rApp 里登录过那台设备；点开它，输一次它的设备密码（不是开机密码），再试",
        "public device" => "那台是公共电脑，不让别的设备连进来",
        "not available before login" => "那台电脑还没登录，登录以后再试",
        "other user" => "那台电脑现在是别的用户在用，换回这个用户再试",
        "terminal sessions are off" if far => "关掉了终端；把那台设备的数据目录里 local/term.json 的 allow 改成 true 再试",
        "term.json is invalid" if far => "那台设备的数据目录里的 local/term.json 写坏了；改好再试",
        "terminal sessions are off" => "本机关掉了终端；把数据目录里 local/term.json 的 allow 改成 true 再试",
        "term.json is invalid" => "数据目录里的 local/term.json 写坏了；改好再试",
        "the terminal window did not start in 10 s" => "终端窗口 10 秒里没有起来，没有开终端；再试一次",
        "could not open the terminal window" => "终端窗口打不开，没有开终端；再试一次",
        "terminal launcher did not respond within 5 s" => "终端 app 没有回应，没有开终端；再试一次",
        "terminal app unavailable: a graphical desktop and installed terminal are required" => "没有能用的终端 app；要有图形桌面，还要装着终端 app",
        "no graphical desktop session is available" => "现在没有图形桌面，开不了终端窗口",
        "this shell is not found any more" => "没有找到能用的 shell",
        "macOS is asking on that Mac whether rApp may control Terminal: answer it there, then open again" => {
            "macOS 正在问要不要让 rApp 控制 Terminal，没有开终端；在这台 Mac 上答复它，再开一次"
        }
        "macOS is asking on that Mac whether rApp may control Ghostty: answer it there, then open again" => {
            "macOS 正在问要不要让 rApp 控制 Ghostty，没有开终端；在这台 Mac 上答复它，再开一次"
        }
        "macOS is asking on that Mac whether rApp may control iTerm: answer it there, then open again" => {
            "macOS 正在问要不要让 rApp 控制 iTerm，没有开终端；在这台 Mac 上答复它，再开一次"
        }
        "Terminal needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation" => {
            "rApp 还没有控制 Terminal 的权限，屏幕上也没有弹出询问，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许，再开一次"
        }
        "Ghostty needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation" => {
            "rApp 还没有控制 Ghostty 的权限，屏幕上也没有弹出询问，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许，再开一次"
        }
        "iTerm needs permission on that Mac, but no prompt is on the screen: allow rApp in System Settings › Privacy & Security › Automation" => {
            "rApp 还没有控制 iTerm 的权限，屏幕上也没有弹出询问，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许，再开一次"
        }
        "this account is not on the screen of that Mac, so macOS cannot ask for permission: log in to it there, then open again" => {
            "这台 Mac 的屏幕上现在不是这个账户，macOS 没法弹授权框，没有开终端；先在这台 Mac 上登录这个账户，再开一次"
        }
        "Terminal did not answer: on that Mac, allow rApp to control Terminal and System Events" => {
            "Terminal 没有回应，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许 rApp 控制 Terminal 和 System Events，再开一次"
        }
        "Ghostty did not answer: on that Mac, allow rApp to control Ghostty" => {
            "Ghostty 没有回应，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许 rApp 控制 Ghostty，再开一次"
        }
        "iTerm did not answer: on that Mac, allow rApp to control iTerm" => {
            "iTerm 没有回应，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许 rApp 控制 iTerm，再开一次"
        }
        "Terminal did not answer in time: that Mac is busy, try again" => "这台 Mac 太忙，Terminal 没有及时回应，没有开终端；等一会再试",
        "Ghostty did not answer in time: that Mac is busy, try again" => "这台 Mac 太忙，Ghostty 没有及时回应，没有开终端；等一会再试",
        "iTerm did not answer in time: that Mac is busy, try again" => "这台 Mac 太忙，iTerm 没有及时回应，没有开终端；等一会再试",
        "rApp may not control Terminal on that Mac: allow it in System Settings › Privacy & Security › Automation" => {
            "macOS 不让 rApp 控制 Terminal，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许，再开一次"
        }
        "rApp may not control Ghostty on that Mac: allow it in System Settings › Privacy & Security › Automation" => {
            "macOS 不让 rApp 控制 Ghostty，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许，再开一次"
        }
        "rApp may not control iTerm on that Mac: allow it in System Settings › Privacy & Security › Automation" => {
            "macOS 不让 rApp 控制 iTerm，没有开终端；在 系统设置 › 隐私与安全性 › 自动化 里允许，再开一次"
        }
        _ => return format!("没有成功：{}", plain(error)),
    };
    there(line)
}

/// [`told`] for a text of rapp-term or the service it knows, of this device; None for any other.
pub(crate) fn told_if_known(error: &str) -> Option<String> {
    let line = told(error, false);
    (!line.starts_with("没有成功：")).then_some(line)
}

/// `text` to stdout. A reader that has seen enough (`| head`) is no failure.
pub(crate) fn put(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

/// `v` as one line. JSON escapes the control characters up to 0x1f by itself; the others, which can begin an escape sequence as
/// well, only here. They can be nowhere but in a string.
pub(crate) fn one_line(v: &Value) -> String {
    let mut out = String::new();
    for c in v.to_string().chars() {
        match c {
            '\u{7f}'..='\u{9f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('\n');
    out
}

/// Ends with `line` on stderr and, with `--json`, the object for it, which has `more` too, on stdout. What a person
/// said, or that one still waits, is the result of the command: on stdout (exec-permission spec §4.4).
fn fail(json: bool, code: &str, line: &str, more: &Value) -> ! {
    if json {
        let mut v = json!({"ok": false, "error": code, "message": line});
        for k in ["device", "device_name", "term", "ids", "why", "said", "lessons", "unknown"] {
            if !more[k].is_null() {
                v[k] = more[k].clone();
            }
        }
        put(&one_line(&v));
    } else if code == "denied" || code == "waiting" {
        put(&format!("{line}\n"));
        std::process::exit(exit(code))
    }
    eprintln!("{line}");
    std::process::exit(exit(code))
}

pub fn bad_usage(json: bool, line: &str) -> ! {
    fail(json, USAGE, line, &Value::Null)
}

fn refuse(json: bool, verb: &str, r: &Value) -> ! {
    let (code, line) = failure(verb, r);
    fail(json, code, &line, r)
}

/// `rapp host adopt` / `release` (adopt-term spec §2.3): this device's terminal `term` handed to its Host, or with `off` taken
/// back; `hold`: how long a person is waited for when one has to allow it.
pub(crate) async fn adopt(json: bool, term: String, off: bool, hold: Option<u64>) -> ! {
    let mut cmd = json!({"cmd": "host_adopt", "term": term, "off": off});
    if let Some(h) = hold {
        cmd["hold"] = json!(h);
    }
    let r = must(json, "adopt", cmd, CALL + held(hold)).await;
    done(json, &r, &adopted_line(&term, off, r["changed"] == true))
}

/// What `rapp host adopt` / `release` says it did to `term`.
fn adopted_line(term: &str, off: bool, changed: bool) -> String {
    let name = plain(term);
    match (off, changed) {
        (false, true) => format!("已交给 Host：{name}\n"),
        (false, false) => format!("本来就交给 Host 了：{name}\n"),
        (true, true) => format!("已从 Host 收回：{name}\n"),
        (true, false) => format!("本来就没交给 Host：{name}\n"),
    }
}

/// The result: `v` as it is with `--json`, else `text`.
fn done(json: bool, v: &Value, text: &str) -> ! {
    if json {
        put(&one_line(v));
    } else {
        put(text);
    }
    std::process::exit(0)
}

/// How much longer than its own time a command has, for a person to answer its card (`--hold`, 100 s by default).
fn held(hold: Option<u64>) -> Duration {
    Duration::from_secs(hold.unwrap_or(100).min(HOLD_MAX))
}

/// The service's answer to `cmd`, or why there is none as one.
async fn ask(cmd: Value, wait: Duration) -> Value {
    // What changes something may have done so.
    let silent = match cmd["cmd"].as_str() {
        Some("term_open_cmd" | "term_send" | "term_end" | "term_park" | "term_resume" | "term_risk" | "host_adopt") => "unsure",
        _ => "busy",
    };
    match ipc::ask(cmd, wait).await {
        Ok(Some(r)) => r,
        Ok(None) => json!({"ok": false, "error": silent}),
        Err(Gone) => json!({"ok": false, "error": NO_SERVICE}),
    }
}

/// `r`, the answer to a command for `device` as it was typed, with that when the answer was made here: the service, which
/// knows the id and the name, gave none. It may be this very device.
fn asked_of(device: &Value, mut r: Value) -> Value {
    if device.is_null() || !r["device"].is_null() {
        return r;
    }
    match r["error"].as_str() {
        Some("unsure" | "busy") => (r["device"], r["device_name"]) = (device.clone(), device.clone()),
        // Nobody was asked.
        Some(NO_SERVICE | "bad token") => r["device"] = device.clone(),
        _ => {}
    }
    r
}

/// [`ask`] for an answer that is `ok`; any other ends the program.
async fn must(json: bool, verb: &str, cmd: Value, wait: Duration) -> Value {
    let device = cmd["device"].clone();
    let r = asked_of(&device, ask(cmd, wait).await);
    if r["ok"] != true {
        refuse(json, verb, &r);
    }
    r
}

/// The line of a command that did something to one terminal: `<device>/<id>`.
fn at_line(r: &Value) -> String {
    format!("{}/{}\n", cell(&r["device"]), cell(&r["term"]))
}

/// What `resume` prints: the terminal, and which way it took its program's conversation up. Taking up the last one where it
/// starts, it may be another: that goes to stderr too.
/// An AI agent the Host takes up again is typed there, not run (SF-261213-31 ③): `held`.
fn resumed(r: &Value) -> (String, Option<&'static str>) {
    let warn = match (r["held"] == "agent", r["convo"] == "latest") {
        (true, true) => Some("命令打好了，没有运行：开 AI 要东家在那个窗口里按回车。接的是这个目录最近一次对话，可能不是原来那次"),
        (true, false) => Some("命令打好了，没有运行：开 AI 要东家在那个窗口里按回车"),
        (false, true) => Some("接的是这个目录最近一次对话，可能不是原来那次"),
        (false, false) => None,
    };
    (format!("{}convo={}\n", at_line(r), cell(&r["convo"])), warn)
}

/// `v` as one cell of a line.
fn cell(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        v => v.as_str().map(plain).filter(|s| !s.is_empty()).unwrap_or_else(|| "-".into()),
    }
}

/// What turns the text around it or cannot be seen: as `pty::ps` of rapp-term has it.
fn invisible(c: char) -> bool {
    let n = c as u32;
    n == 0x061c
        || (0x200b..=0x200f).contains(&n)
        || (0x202a..=0x202e).contains(&n)
        || (0x2060..=0x2069).contains(&n)
        || n == 0xfeff
}

/// [`cell`] for a person to read, without [`invisible`] characters. Not for `ls`: a program may take a directory from there.
fn shown(v: &Value) -> String {
    match v.as_str() {
        Some(s) => cell(&json!(s.replace(invisible, ""))),
        None => cell(v),
    }
}

/// The terminal `by`, whose command did something, its parts as `cell` makes them; `-` for a person.
fn who(by: &Value, cell: fn(&Value) -> String) -> String {
    match by {
        Value::Null => "-".into(),
        b => format!("{}/{}({})", cell(&b["dev"]), cell(&b["term"]), cell(&b["name"])),
    }
}

/// The names in a `term_ls` answer on one line (rapp_net::name): the terminals', who opened them, the device's. The
/// table and `--json` both show them so; a terminal named before names were cleaned can have a line break in its name.
fn names_on_one_line(r: &mut Value) {
    let clean = |v: Option<&mut Value>| {
        if let Some(Value::String(s)) = v {
            *s = rapp_net::name::one_line(s);
        }
    };
    clean(r.get_mut("device_name"));
    for t in r.get_mut("terms").and_then(Value::as_array_mut).into_iter().flatten() {
        clean(t.get_mut("name"));
        clean(t.get_mut("by").and_then(|b| b.get_mut("name")));
    }
}

/// The lines of `ls`: id, name, state, its number, program, directory, who opened it, whether it stays (`常驻`, else `-`).
fn table(r: &Value) -> String {
    let line = |t: &Value| {
        let by = who(&t["by"], cell);
        let st = &t["st"];
        let cells = [&t["id"], &t["name"], &st["state"], &st["seq"], &t["fg"], &t["cwd"]].map(cell);
        let marks: Vec<&str> = [(t["keep"] == true, KEPT), (t["adopted"] == true, ADOPTED)].into_iter().filter(|m| m.0).map(|m| m.1).collect();
        let marks = if marks.is_empty() { "-".to_string() } else { marks.join(",") };
        format!("{}\t{by}\t{marks}\n", cells.join("\t"))
    };
    r["terms"].as_array().into_iter().flatten().map(line).collect()
}

/// Why a terminal counts as empty, for a person (term-clean spec §4).
fn why_empty(why: &Value) -> &'static str {
    match why.as_str() {
        Some("idle") => "只开着 shell，没跑过程序",
        Some("done") => "程序已经退出，只剩 shell",
        Some("saved") => "断开过，在恢复框里",
        Some("changed") => "刚有动静，留着",
        Some("busy") => "没有回应，留着",
        _ => "-",
    }
}

/// The lines of `clean`: key, name, why it is empty, how to have it back; those of `dry` are what it would close. None: so.
fn cleaned_table(r: &Value, dry: bool) -> String {
    let (live, saved) = if dry { ("terms", "saved") } else { ("closed", "forgot") };
    let rows: Vec<&Value> = [live, saved].iter().flat_map(|k| r[*k].as_array().into_iter().flatten()).collect();
    if rows.is_empty() {
        return "没有空终端\n".into();
    }
    let line = |t: &&Value| {
        let key = cell(&t["key"]);
        format!("{key}\t{}\t{}\trapp term clean --undo {key}\n", shown(&t["name"]), why_empty(&t["why"]))
    };
    rows.iter().map(line).collect()
}

/// What `clean --undo` prints: each one had back, and how.
fn undone_table(r: &Value) -> String {
    let back = r["reopened"].as_array().into_iter().flatten().map(|t| format!("已接回\t{}\t{}\n", cell(&t["key"]), cell(&t["id"])));
    let put = r["restored"].as_array().into_iter().flatten().map(|t| format!("已放回恢复框\t{}\n", cell(&t["key"])));
    back.chain(put).collect()
}

/// The Unix second `v` here; `-` for none.
fn time(v: &Value) -> String {
    v.as_u64().filter(|&s| s > 0).map_or_else(|| "-".into(), |s| crate::center::local_time(s.saturating_mul(1000)))
}

/// When the terminal of the snapshot `s` ended; of one that could not say, when it was last heard of.
fn ended_at(s: &Value) -> &Value {
    if s["end"]["at"].as_u64() > Some(0) { &s["end"]["at"] } else { &s["saved"] }
}

/// The lines of `hist`: key, name, how it ended, its state then, when, what it was for.
fn ended_table(r: &Value) -> String {
    let line = |s: &Value| {
        let end = &s["end"];
        let [key, name, how, state, first] = [&s["key"], &s["name"], &end["how"], &end["state"], &s["first"]].map(shown);
        format!("{key}\t{name}\t{how}\t{state}\t{}\t{first}\n", time(ended_at(s)))
    };
    r["hist"].as_array().into_iter().flatten().map(line).collect()
}

/// What `hist` says of the archive (term-archive spec §2.3), once it takes four fifths of what it may: past that the oldest in
/// it are deleted.
fn archive_note(r: &Value) -> Option<String> {
    let (bytes, max) = (r["archive"]["bytes"].as_u64()?, r["archive"]["max"].as_u64()?);
    let mb = |b: u64| b.div_ceil(1 << 20);
    (max > 0 && bytes.saturating_mul(5) >= max.saturating_mul(4))
        .then(|| format!("归档里的终端记录已占 {} MB，上限 {} MB；超了会先删最旧的", mb(bytes), mb(max)))
}

/// What `show` prints: who the terminal is, then a line for each thing that happened. Under a stop is the screen, four columns in.
fn record(r: &Value) -> String {
    let (s, end) = (&r["snap"], &r["snap"]["end"]);
    let last = match (r["live"] == true, end) {
        (true, _) => "还开着".into(),
        (_, Value::Null) => format!("断掉了，最后一次记下是 {}", time(ended_at(s))),
        _ => {
            let state = if end["state"].is_null() { String::new() } else { format!("，状态 {}", shown(&end["state"])) };
            let by = if end["by"].is_null() { String::new() } else { format!("，由 {} 结束", who(&end["by"], shown)) };
            format!("{}，{}{state}{by}", shown(&end["how"]), time(ended_at(s)))
        }
    };
    let [key, name, cwd, first] = [&s["key"], &s["name"], &s["cwd"], &s["first"]].map(shown);
    let shelved = if s["archived"] == true { "（在归档里）" } else { "" };
    let mut out = format!("编号：{key}\n名字：{name}\n目录：{cwd}\n起因：{first}\n结束：{last}{shelved}\n\n");
    let lines = r["lines"].as_array().map(Vec::as_slice).unwrap_or_default();
    if lines.is_empty() {
        out.push_str("（没有时间线）\n");
    }
    for l in lines {
        out.push_str(&happened(l));
    }
    out
}

/// One line of a timeline, as `record` has it.
fn happened(l: &Value) -> String {
    let what = match l["t"].as_str().unwrap_or_default() {
        "open" => who(&l["by"], shown),
        // Which way it took the conversation up, and what it pre-typed.
        "resume" => {
            let convo = l["convo"].as_str().map(|c| format!(" convo={}", shown(&json!(c)))).unwrap_or_default();
            let cmd = l["cmd"].as_str().map(|c| format!(" {}", shown(&json!(c)))).unwrap_or_default();
            format!("{}{convo}{cmd}", who(&l["by"], shown))
        }
        "in" => {
            // All of it on this line.
            let text = l["text"].as_str().map(|t| json!(t.replace(['\n', '\t'], " ")));
            format!("{} {}", shown(&l["src"]), shown(&text.unwrap_or_default()))
        }
        "prog" => shown(&l["prog"]),
        "stop" => [&l["state"], &l["kind"], &l["prog"]].map(shown).join(" "),
        "end" => format!("{} {}", shown(&l["how"]), who(&l["by"], shown)),
        "lost" => cell(&l["n"]),
        // What the program reported was dropped, or its question ended otherwise: why, and the state.
        "ps_lost" => [&l["why"], &l["state"], &l["prog"]].map(shown).join(" "),
        // `full`, and what a later version has.
        _ => String::new(),
    };
    let cut = if l["cut"] == true { "（截断）" } else { "" };
    let line = format!("{} {} {what}", time(&l["at"]), shown(&l["t"]));
    let mut out = format!("{}{cut}\n", line.trim_end());
    if l["t"] == "stop" {
        out.extend(l["text"].as_str().unwrap_or_default().lines().map(|t| format!("    {}\n", plain(t))));
    }
    out
}

/// The whole answer to `show`, whose timeline comes in pages.
async fn whole_record(json: bool, at: Session) -> Value {
    let mut cmd = json!({"cmd": "term_show", "device": at.device, "term": at.term});
    let mut r = must(json, "show", cmd.clone(), CALL).await;
    let lines = |r: &mut Value| match r["lines"].take() {
        Value::Array(l) => l,
        _ => Vec::new(),
    };
    let (mut all, mut from, mut next) = (lines(&mut r), 0, r["next"].as_u64());
    // The rest of this one, whatever is called so by then.
    cmd["term"] = r["term"].clone();
    while let Some(n) = next.filter(|&n| n > from) {
        (from, cmd["from"]) = (n, json!(n));
        let mut page = must(json, "show", cmd.clone(), CALL).await;
        all.append(&mut lines(&mut page));
        next = page["next"].as_u64();
    }
    r["lines"] = Value::Array(all);
    if let Some(r) = r.as_object_mut() {
        r.remove("next");
    }
    r
}

/// What `wait` does next.
#[derive(Debug, PartialEq)]
enum Step {
    /// Look again at the next change, or after this long.
    Wait(Duration),
    /// The state to print, and its number.
    Done(String, Option<u64>),
    /// The list does not say enough: look the terminal up.
    Check,
}

/// When a terminal counts as stopped (spec §4.1, wait).
struct Waiter {
    after: Option<u64>,
    timeout: Duration,
    /// When it was first seen.
    first: Option<Duration>,
    /// It was seen working.
    worked: bool,
    /// It is on another device, whose list stays as it was while the network is gone and nobody has noticed.
    far: bool,
}

impl Waiter {
    fn new(after: Option<u64>, timeout: Duration) -> Waiter {
        Waiter { after, timeout, first: None, worked: false, far: false }
    }

    /// `row` is the terminal on the list, `at` after the start; none when it is not there. The list can be 2 s behind. That
    /// the terminal stopped after the number stays true all the same; that it is not working has to be so now, and so has
    /// that it still is, on another device.
    fn see(&mut self, row: Option<&Value>, at: Duration) -> Step {
        match row.map(|r| self.look(r, at)) {
            // Only once the time is up.
            Some(Step::Done(state, _)) if state == WORKING && self.far => Step::Check,
            Some(Step::Done(state, _)) if state == UNKNOWN || (self.after.is_none() && state != WORKING) => Step::Check,
            step => step.unwrap_or(Step::Check),
        }
    }

    /// `row` is the terminal as it is now, `at` after the start: the answer to a lookup.
    fn look(&mut self, row: &Value, at: Duration) -> Step {
        let Some(state) = row["st"]["state"].as_str() else { return Step::Done(UNKNOWN.into(), None) };
        let seq = row["st"]["seq"].as_u64();
        let first = *self.first.get_or_insert(at);
        self.worked |= state == WORKING;
        let stopped = state != WORKING && self.after.is_none_or(|n| seq > Some(n));
        let until = match stopped {
            true if self.worked || self.after.is_some() => at,
            // It may not have begun yet.
            true => self.timeout.min(first + BEGIN),
            false => self.timeout,
        };
        if at < until {
            return Step::Wait(until - at);
        }
        Step::Done(if stopped { state } else { WORKING }.into(), seq)
    }
}

/// How long to leave a device alone once `failed` tries in a row and one more got nothing; `far`: another one.
fn pause(far: bool, failed: u32) -> Duration {
    if far {
        AGAIN * (1u32 << failed.min(3))
    } else {
        AGAIN
    }
}

/// The terminal lists of a device, from the service, one for each change, over as many connections as it takes.
struct Feed {
    /// Its id.
    device: Value,
    /// It is another one.
    far: bool,
    /// The sending side too: closed, it ends the stream.
    conn: Option<(Lines<ipc::Reader>, ipc::Writer)>,
    /// Why the last connection was refused or lost, as an answer; none while it works, and before the first.
    down: Option<Value>,
    /// How many connections in a row gave no list, and when the next one may be made.
    failed: u32,
    again: tokio::time::Instant,
}

impl Feed {
    fn new(device: Value, far: bool) -> Feed {
        Feed { device, far, conn: None, down: None, failed: 0, again: tokio::time::Instant::now() }
    }

    /// The next list. Given up halfway, nothing is lost.
    async fn next(&mut self) -> Value {
        loop {
            let got = match &mut self.conn {
                Some((lines, _)) => lines.next_line().await.ok().flatten().and_then(|l| serde_json::from_str(&l).ok()),
                None => {
                    tokio::time::sleep_until(self.again).await;
                    match ipc::open(json!({"cmd": "term_watch", "device": self.device})).await {
                        Ok((v, r, w)) => {
                            self.conn = Some((r.lines(), w));
                            Some(v)
                        }
                        Err(Gone) => Some(json!({"ok": false, "error": NO_SERVICE})),
                    }
                }
            };
            if let Some(v) = got.as_ref().filter(|v| v["ok"] == true) {
                (self.down, self.failed) = (None, 0);
                return v.clone();
            }
            // An error is the last line.
            (self.conn, self.down) = (None, Some(got.unwrap_or_else(|| json!({"ok": false, "error": "busy"}))));
            self.again = tokio::time::Instant::now() + pause(self.far, self.failed);
            self.failed += 1;
        }
    }
}

/// That the terminal `term` is gone; `r` is an answer from its device.
fn gone_of(r: &Value, term: &str) -> Value {
    json!({"error": "gone", "device": r["device"], "device_name": r["device_name"], "term": term})
}

/// `r`, what a lookup of the terminal `found` gave, with its device when that is another one and `r` does not say: there was
/// no answer. Then that device is not reached, which says nothing of the terminal.
fn from_there(found: &Value, mut r: Value) -> Value {
    let here = matches!(r["error"].as_str(), None | Some(NO_SERVICE | "bad token"));
    if found["device_name"].is_null() || !r["device"].is_null() || here {
        return r;
    }
    if r["error"] == "busy" {
        r["error"] = json!("offline");
    }
    for k in ["device", "device_name"] {
        r[k] = found[k].clone();
    }
    r
}

async fn wait(json: bool, at: Session, after: Option<u64>, timeout: Duration) -> ! {
    match wait_until(at, after, timeout).await {
        Ok(v) => {
            let state = v["state"].as_str().unwrap_or_default().to_string();
            done(json, &v, &format!("{state}\n"))
        }
        Err(r) => {
            if r["error"] == "gone" && !json {
                put("gone\n");
            }
            refuse(json, "wait", &r)
        }
    }
}

/// `rapp term wait` without printing (also `rapp mcp`'s `wait`, rapp-mcp spec §4.4): Ok with the state the terminal is in
/// once it stopped, or still `working` when `timeout` is up; Err with the refusal (`gone` among them).
pub(crate) async fn wait_until(at: Session, after: Option<u64>, timeout: Duration) -> Result<Value, Value> {
    let start = Instant::now();
    let left = || timeout.saturating_sub(start.elapsed());
    let find = |device: &Value, term: &str, least: Duration| ask(json!({"cmd": "term_find", "device": device, "term": term}), left().max(least));
    let device = json!(at.device);
    let found = loop {
        let r = asked_of(&device, find(&device, &at.term, AGAIN).await);
        match r["error"].as_str() {
            None => break r,
            Some("busy") if !left().is_zero() => tokio::time::sleep(AGAIN.min(left())).await,
            // An id was a terminal's once; a name may never have been.
            Some("not found") if at.term.starts_with("term:") => return Err(gone_of(&r, &at.term)),
            Some(_) => return Err(r),
        }
    };
    // From here on the one with this id on the device with this id, whatever they are called.
    let term = found["term"].as_str().unwrap_or_default().to_string();
    let far = !found["device_name"].is_null();
    let mut waiter = Waiter { far, ..Waiter::new(after, timeout) };
    let mut feed = Feed::new(found["device"].clone(), far);
    // Lookups in a row that said nothing of it.
    let mut failed = 0;
    let mut step = waiter.look(&found, start.elapsed());
    // The terminal on the list; none when it is not there or the list is behind, so that no change there says nothing.
    let mut row = Some(found.clone());
    loop {
        let mut limit = match step {
            Step::Wait(d) => d,
            Step::Done(state, seq) => {
                let mut v = json!({"ok": true, "device": found["device"], "term": term, "state": state, "seq": seq});
                if far {
                    v["device_name"] = found["device_name"].clone();
                }
                return Ok(v);
            }
            Step::Check => {
                let least = if far { FAR_LOOK } else { AGAIN };
                let r = asked_of(&device, from_there(&found, find(&found["device"], &term, least).await));
                step = match r["error"].as_str() {
                    None => {
                        failed = 0;
                        row = row.filter(|l| l["st"] == r["st"]);
                        waiter.look(&r, start.elapsed())
                    }
                    Some("not found" | "gone") => return Err(gone_of(&found, &term)),
                    Some(_) if !left().is_zero() => {
                        failed += 1;
                        Step::Wait(pause(far, failed - 1).min(left()))
                    }
                    Some("busy") => Step::Done(WORKING.into(), None),
                    Some(_) => return Err(r),
                };
                continue;
            }
        };
        if row.is_none() && feed.conn.is_some() {
            limit = limit.min(pause(far, failed));
        }
        match (tokio::time::timeout(limit, feed.next()).await, &feed.down) {
            (Ok(list), _) => row = list["terms"].as_array().and_then(|l| l.iter().find(|t| t["id"] == *term)).cloned(),
            // What was seen last may be long past. Another device may be back since the last try.
            (Err(_), Some(down)) if left().is_zero() && !far => return Err(asked_of(&device, down.clone())),
            (Err(_), Some(_)) => {
                step = if left().is_zero() { Step::Check } else { Step::Wait(left()) };
                continue;
            }
            (Err(_), None) => {}
        }
        step = waiter.see(row.as_ref(), start.elapsed());
    }
}

/// The directory for a new terminal on this device, from here: the service has another current one.
fn absolute(cwd: Option<&str>) -> Option<String> {
    let dir = match cwd {
        Some(d) => std::path::absolute(d),
        None => std::env::current_dir(),
    };
    dir.ok()?.into_os_string().into_string().ok()
}

pub async fn run(what: What, json: bool) {
    let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
    match what {
        What::Ls { device } => {
            let mut r = must(json, "ls", json!({"cmd": "term_ls", "device": device}), CALL).await;
            names_on_one_line(&mut r);
            if r["busy"] == true {
                // None that answered is not none at all.
                if r["terms"].as_array().is_none_or(Vec::is_empty) {
                    refuse(json, "ls", &json!({"error": "busy", "device": r["device"], "device_name": r["device_name"]}));
                }
                if !json {
                    eprintln!("{}", named(&r, "有终端没有回应，这里可能少了几个"));
                }
            }
            done(json, &r, &table(&r))
        }
        What::Open { device, name, cwd, argv, hold, no_pin, note, keep } => {
            // Another device goes by what was typed. Which one `device` means, the service knows.
            let here = absolute(cwd.as_deref());
            if here.is_none() && device.is_none() {
                refuse(json, "open", &json!({"error": "no such directory"}));
            }
            let cmd = json!({
                "cmd": "term_open_cmd", "device": device, "caller": caller, "name": name,
                "cwd": cwd, "cwd_here": here, "argv": argv,
            });
            let mut cmd = cmd;
            if let Some(h) = hold {
                cmd["hold"] = json!(h);
            }
            if no_pin {
                cmd["no_pin"] = json!(true);
            }
            if keep {
                cmd["keep"] = json!(true);
            }
            if let Some(n) = &note {
                cmd["note"] = json!(n);
            }
            let r = must(json, "open", cmd, OPEN_CALL + held(hold)).await;
            done(json, &r, &at_line(&r))
        }
        What::Send { at, text, enter, keys, answer, gate } => {
            if text.len() > MAX_TEXT {
                refuse(json, "send", &json!({"error": "too long"}));
            }
            let mut cmd = json!({
                "cmd": "term_send", "device": at.device, "caller": caller, "term": at.term,
                "text": text, "enter": enter, "keys": keys, "answer": answer,
            });
            // Only what is said: an older service would not know them anyway.
            if let Some(h) = gate.hold {
                cmd["hold"] = json!(h);
            }
            if let Some(n) = &gate.note {
                cmd["note"] = json!(n);
            }
            if gate.allow_once {
                cmd["allow_once"] = json!(true);
            }
            if gate.deny {
                cmd["deny"] = json!(true);
            }
            let r = must(json, "send", cmd, CALL + held(gate.hold)).await;
            if let Some(hint) = host_hint(&r, &text, answer, json) {
                eprintln!("{hint}");
            }
            done(json, &r, &format!("{}\n", cell(&r["seq"])))
        }
        What::Read { at, lines } => {
            let r = must(json, "read", json!({"cmd": "term_read", "device": at.device, "term": at.term, "lines": lines}), CALL).await;
            let text = r["text"].as_str().unwrap_or_default();
            done(json, &r, &text.lines().map(|l| plain(l) + "\n").collect::<String>())
        }
        What::Wait { at, after, timeout } => wait(json, at, after, Duration::from_secs(timeout)).await,
        What::End { at, used } => {
            let mut cmd = json!({"cmd": "term_end", "device": at.device, "caller": caller, "term": at.term});
            // Only when said: an older service would not know it anyway.
            if let Some(u) = &used {
                cmd["used"] = json!(u);
            }
            let r = must(json, "end", cmd, CALL).await;
            if let Some(e) = r["used_error"].as_str().filter(|_| !json) {
                eprintln!("终端结束了，但用到的经验没记下来：{}", plain(e));
            }
            done(json, &r, "")
        }
        What::Park { at, force } => {
            let mut cmd = json!({"cmd": "term_park", "device": at.device, "caller": caller, "term": at.term});
            if force {
                cmd["force"] = json!(true);
            }
            let r = must(json, "park", cmd, CALL).await;
            done(json, &r, &at_line(&r))
        }
        What::Keep { at, off } => {
            let mut cmd = json!({"cmd": "term_keep", "device": at.device, "caller": caller, "term": at.term});
            if off {
                cmd["off"] = json!(true);
            }
            let r = must(json, "keep", cmd, CALL).await;
            done(json, &r, &at_line(&r))
        }
        What::Resume { at, run } => {
            let mut cmd = json!({"cmd": "term_resume", "device": at.device, "caller": caller, "term": at.term});
            if run {
                cmd["run"] = json!(true);
            }
            // It opens a window, as an open does.
            let r = must(json, "resume", cmd, OPEN_CALL).await;
            let (text, warn) = resumed(&r);
            if let Some(w) = warn.filter(|_| !json) {
                eprintln!("{}", named(&r, w));
            }
            done(json, &r, &text)
        }
        What::Risk { at, off, hold } => {
            let mut cmd = json!({"cmd": "term_risk", "device": at.device, "caller": caller, "term": at.term});
            if off {
                cmd["off"] = json!(true);
            }
            if let Some(h) = hold {
                cmd["hold"] = json!(h);
            }
            let r = must(json, "risk", cmd, CALL + held(hold)).await;
            let name = r["name"].as_str().map(plain).filter(|n| !n.is_empty()).unwrap_or_else(|| plain(&at.term));
            let text = if r["risk"] == true { format!("已标为外部风险：{name}
") } else { format!("已取消外部风险：{name}
") };
            done(json, &r, &text)
        }
        What::Hist { device } => {
            let r = must(json, "hist", json!({"cmd": "term_hist", "device": device}), CALL).await;
            if cfg!(windows) && !json {
                eprintln!("Windows 上还不记终端历史，这里只有能恢复的");
            }
            if let Some(note) = archive_note(&r).filter(|_| !json) {
                eprintln!("{note}");
            }
            done(json, &r, &ended_table(&r))
        }
        What::Show { at } => {
            let r = whole_record(json, at).await;
            done(json, &r, &if json { String::new() } else { record(&r) })
        }
        What::Clean { device, dry } => {
            let mut cmd = json!({"cmd": "term_clean", "device": device, "caller": caller});
            if dry {
                cmd["dry"] = json!(true);
            }
            let r = must(json, "clean", cmd, CALL).await;
            if !json {
                for s in r["skipped"].as_array().into_iter().flatten() {
                    eprintln!("{}", named(&r, &format!("没关 {}（{}）：{}", cell(&s["key"]), shown(&s["name"]), why_empty(&s["why"]))));
                }
                if dry {
                    eprintln!("只列出，没有关");
                }
            }
            done(json, &r, &cleaned_table(&r, dry))
        }
        What::CleanUndo { keys } => {
            // Each one opened again opens a window, as a resume does.
            let wait = OPEN_CALL.max(Duration::from_secs(45 * keys.len() as u64 + 30));
            let r = must(json, "clean_undo", json!({"cmd": "term_clean_undo", "caller": caller, "keys": keys}), wait).await;
            let failed: Vec<&Value> = r["failed"].as_array().into_iter().flatten().collect();
            let text = undone_table(&r);
            if text.is_empty() {
                if let Some(f) = failed.first() {
                    refuse(json, "clean_undo", &json!({"error": f["error"], "term": f["key"], "device": r["device"]}));
                }
            }
            if !json {
                for f in &failed {
                    let (_, line) = failure("clean_undo", &json!({"error": f["error"], "term": f["key"]}));
                    eprintln!("没找回 {}：{line}", cell(&f["key"]));
                }
            }
            done(json, &r, &text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<(What, bool), String> {
        parse(args[0], &args[1..].iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_archive_is_told_of_once_it_is_nearly_full() {
        let at = |bytes: u64| archive_note(&json!({"archive": {"n": 3, "bytes": bytes, "max": 2048u64 << 20}}));
        assert_eq!(at(1600 << 20), None);
        assert_eq!(at(1639 << 20).as_deref(), Some("归档里的终端记录已占 1639 MB，上限 2048 MB；超了会先删最旧的"));
        assert!(at(3000 << 20).is_some());
        assert_eq!(archive_note(&json!({"hist": []})), None, "an older device says nothing of it");
    }

    #[test]
    fn a_record_in_the_archive_says_so() {
        let snap = json!({"key": "1796734500T00", "name": "n", "end": {"how": "exited", "at": 1_796_734_600u64}});
        let plain = record(&json!({"ok": true, "live": false, "snap": snap, "lines": []}));
        let mut shelved_snap = snap.clone();
        shelved_snap["archived"] = json!(true);
        let shelved = record(&json!({"ok": true, "live": false, "snap": shelved_snap, "lines": []}));
        assert!(!plain.contains("归档") && shelved.contains("（在归档里）\n"), "{shelved}");
        assert_eq!(shelved.replace("（在归档里）", ""), plain);
    }

    #[test]
    fn risk_is_parsed_with_its_device_either_way() {
        assert_eq!(p(&["risk", "bot"]), Ok((What::Risk { at: here("bot"), off: false, hold: None }, false)));
        let mini = Session { device: Some("mini".into()), term: "bot".into() };
        assert_eq!(p(&["risk", "mini/bot", "--off", "--json"]), Ok((What::Risk { at: Session { device: Some("mini".into()), term: "bot".into() }, off: true, hold: None }, true)));
        assert_eq!(p(&["risk", "bot", "--on", "mini", "--off", "--hold", "5"]), Ok((What::Risk { at: mini, off: true, hold: Some(5) }, false)));
        assert!(p(&["risk", "x/bot", "--on", "mini"]).unwrap_err().contains("设备写了两次"));
        assert_eq!(p(&["risk"]), Err("要写会话".into()));
        assert_eq!(p(&["risk", "bot", "--force"]), Err("不认识的选项：--force".into()));
        assert_eq!(exit("risk card"), 6);
        let refused = json!({"error": "risk card", "msg": "x"});
        let (code, line) = failure("risk", &refused);
        assert_eq!((code, line.as_str()), ("risk card", "外部风险卡片不能做这件事"));
        assert!(failure("risk", &json!({"error": "waiting"})).1.contains("允许取消"));
        assert!(failure("risk", &json!({"error": "denied", "why": "denied"})).1.contains("外部风险标还在"));
    }

    fn here(term: &str) -> Session {
        Session { device: None, term: term.into() }
    }

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    /// A text that went to a Host's terminal points to `rapp host send`; an answer to its question, a key alone, or `--json`
    /// does not (host-send spec §5).
    #[test]
    fn the_host_hint_shows_only_for_text() {
        let host = json!({"ok": true, "term": "term:pty:00000000000000aa", "seq": 3, "host_agent": true});
        let other = json!({"ok": true, "term": "term:pty:00000000000000aa", "seq": 3});
        assert_eq!(host_hint(&host, "x", None, false), Some(HOST_HINT));
        assert_eq!(HOST_HINT, "给 Host 送话可以用 rapp host send：收不下会直接告诉你，Host 也知道是谁送的");
        assert_eq!(host_hint(&other, "x", None, false), None);
        assert_eq!(host_hint(&host, "x", None, true), None);
        assert_eq!(host_hint(&host, "1", Some(3), false), None);
        assert_eq!(host_hint(&host, "", None, false), None);
    }

    #[test]
    fn term_commands_parse() {
        let send = |text: &str, enter, keys: &[&str], answer| What::Send { at: here("w"), text: text.into(), enter, keys: words(keys), answer, gate: Gate::default() };
        let open = |device: Option<&str>, name: Option<&str>, cwd: Option<&str>, argv: &[&str]| What::Open {
            device: device.map(Into::into),
            name: name.map(Into::into),
            cwd: cwd.map(Into::into),
            argv: words(argv),
            hold: None,
            no_pin: false,
            note: None,
            keep: false,
        };
        for (args, what, json) in [
            (
                &["open", "--keep", "--", "claude"][..],
                What::Open { device: None, name: None, cwd: None, argv: words(&["claude"]), hold: None, no_pin: false, note: None, keep: true },
                false,
            ),
            (&["keep", "w"], What::Keep { at: here("w"), off: false }, false),
            (&["keep", "mini/w", "--off", "--json"], What::Keep { at: Session { device: Some("mini".into()), term: "w".into() }, off: true }, true),
            (&["ls"][..], What::Ls { device: None }, false),
            (&["ls", "mini", "--json"], What::Ls { device: Some("mini".into()) }, true),
            (&["open"], open(None, None, None, &[]), false),
            (&["open", "--"], open(None, None, None, &[]), false),
            (
                &["open", "--on", "mini", "--name", "w", "--cwd", "x/y", "--json", "--", "claude", "--json", "--", "a b"],
                open(Some("mini"), Some("w"), Some("x/y"), &["claude", "--json", "--", "a b"]),
                true,
            ),
            (&["open", "--", "claude", "--json"], open(None, None, None, &["claude", "--json"]), false),
            (&["send", "w", "echo ok"], send("echo ok", true, &[], None), false),
            (&["send", "w", "", "--no-enter", "--keys", "Down,Enter", "--answer", "7", "--json"], send("", false, &["Down", "Enter"], Some(7)), true),
            (&["send", "--answer", "0", "w", "-1"], send("-1", true, &[], Some(0)), false),
            (&["send", "w", "--", "--json"], send("--json", true, &[], None), false),
            (&["send", "w", "--no-enter", "--", "git", "log", "--", "x"], send("git log -- x", false, &[], None), false),
            (&["read", "mini/w"], What::Read { at: Session { device: Some("mini".into()), term: "w".into() }, lines: 0 }, false),
            (&["read", "w", "--lines", "2000", "--json"], What::Read { at: here("w"), lines: 2000 }, true),
            (&["wait", "w"], What::Wait { at: here("w"), after: None, timeout: 100 }, false),
            (&["wait", "w", "--after", "3", "--timeout", "5", "--json"], What::Wait { at: here("w"), after: Some(3), timeout: 5 }, true),
            // What `send` prints for a terminal without a state.
            (&["wait", "w", "--after", "-"], What::Wait { at: here("w"), after: None, timeout: 100 }, false),
            (&["end", "w"], What::End { at: here("w"), used: None }, false),
            (&["end", "w", "--used", "none"], What::End { at: here("w"), used: Some(vec![]) }, false),
            (&["end", "w", "--used", "4,3"], What::End { at: here("w"), used: Some(vec![3, 4]) }, false),
            (&["end", "--used", "3、5", "w"], What::End { at: here("w"), used: Some(vec![3, 5]) }, false),
            (&["hist"], What::Hist { device: None }, false),
            (&["hist", "mini", "--json"], What::Hist { device: Some("mini".into()) }, true),
            (&["show", "w"], What::Show { at: here("w") }, false),
            (&["show", "mini/1796734500t00", "--json"], What::Show { at: Session { device: Some("mini".into()), term: "1796734500t00".into() } }, true),
            (&["end", "term:pty:a", "--json"], What::End { at: here("term:pty:a"), used: None }, true),
            (&["park", "w"], What::Park { at: here("w"), force: false }, false),
            (&["park", "mini/w", "--force", "--json"], What::Park { at: Session { device: Some("mini".into()), term: "w".into() }, force: true }, true),
            (&["resume", "w", "--run"], What::Resume { at: here("w"), run: true }, false),
            (&["resume", "w", "--json"], What::Resume { at: here("w"), run: false }, true),
            (
                &["open", "--no-pin", "--", "claude"],
                What::Open { device: None, name: None, cwd: None, argv: words(&["claude"]), hold: None, no_pin: true, note: None, keep: false },
                false,
            ),
        ] {
            assert_eq!(p(args), Ok((what, json)), "{args:?}");
        }
        assert_eq!(p(&["park"]), Err("要写会话".into()));
        assert_eq!(p(&["keep"]), Err("要写会话".into()));
        assert_eq!(p(&["keep", "w", "--force"]), Err("不认识的选项：--force".into()));
        assert_eq!(p(&["park", "w", "--keep"]), Err("不认识的选项：--keep".into()));
        assert_eq!(p(&["resume"]), Err("要写会话".into()));
        assert_eq!(p(&["resume", "w", "--force"]), Err("不认识的选项：--force".into()));
        assert_eq!(p(&["park", "w", "--run"]), Err("不认识的选项：--run".into()));
        assert_eq!(p(&["park", "w", "x"]), Err("多写了：x".into()));
    }

    /// What `park` and `resume` print.
    #[test]
    fn park_and_resume_say_where() {
        let parked = json!({"ok": true, "device": "123456789", "term": "term:pty:a"});
        assert_eq!(at_line(&parked), "123456789/term:pty:a\n");
        let resumed_by = |convo: &str| resumed(&json!({"ok": true, "device": "123456789", "term": "term:pty:a", "convo": convo}));
        assert_eq!(resumed_by("id"), ("123456789/term:pty:a\nconvo=id\n".into(), None));
        assert_eq!(resumed_by("tag").1, None);
        assert_eq!(resumed_by("latest"), ("123456789/term:pty:a\nconvo=latest\n".into(), Some("接的是这个目录最近一次对话，可能不是原来那次")));
        let held = resumed(&json!({"ok": true, "device": "123456789", "term": "term:pty:a", "convo": "id", "held": "agent"}));
        assert_eq!(held.1, Some("命令打好了，没有运行：开 AI 要东家在那个窗口里按回车"));
    }

    #[test]
    fn the_gate_flags() {
        let gate = |args: &[&str]| match p(args) {
            Ok((What::Send { text, enter, gate, .. }, _)) => (text, enter, gate),
            other => panic!("{other:?}"),
        };
        let (text, enter, g) = gate(&["send", "w", "--allow-once", "--answer", "7"]);
        assert_eq!((text.as_str(), enter, g.allow_once, g.deny), ("", false, true, false));
        let (_, _, g) = gate(&["send", "w", "--deny", "--answer", "7", "--note", "它要删东西"]);
        assert_eq!((g.deny, g.note.as_deref()), (true, Some("它要删东西")));
        let (text, enter, g) = gate(&["send", "w", "--note", "看过了", "--answer", "7"]);
        assert_eq!((text.as_str(), enter, g.note.as_deref()), ("", false, Some("看过了")));
        let (text, enter, g) = gate(&["send", "w", "ls", "--hold", "5", "--note", "看一眼"]);
        assert_eq!((text.as_str(), enter, g.hold), ("ls", true, Some(5)));
        assert!(matches!(p(&["open", "--hold", "9", "--", "claude"]), Ok((What::Open { hold: Some(9), .. }, _))));
        // In the crew's sandbox: rApp's settings right after claude.
        match p(&["open", "--sandbox", "--", "claude", "--model", "x"]) {
            Ok((What::Open { argv, .. }, _)) => {
                assert_eq!((argv[0].as_str(), argv[1].as_str(), &argv[3..]), ("claude", "--settings", &words(&["--model", "x"])[..]), "{argv:?}");
                assert!(std::path::Path::new(&argv[2]).ends_with("local/crew-sandbox.json"), "{argv:?}");
            }
            r => panic!("{r:?}"),
        }
        assert_eq!(p(&["open", "--sandbox", "--", "codex"]).map(|_| ()), Err("--sandbox 只管 Claude Code：-- 后面要是 claude".into()));
        assert_eq!(p(&["open", "--sandbox", "--on", "m", "--", "claude"]).map(|_| ()), Err("--sandbox 只能在这台电脑上开".into()));
        assert!(matches!(p(&["open", "--note", "为什么", "--", "claude"]), Ok((What::Open { note: Some(n), .. }, _)) if n == "为什么"));
        assert!(p(&["open", "--note", "", "--", "claude"]).is_err());
        for bad in [
            &["send", "w", "--allow-once"][..],
            &["send", "w", "--allow-once", "--deny", "--answer", "1"],
            &["send", "w", "1", "--allow-once", "--answer", "1"],
            &["send", "w", "x", "--hold", "0"],
            &["send", "w", "x", "--hold", "601"],
            &["send", "w", "x", "--note", ""],
        ] {
            assert!(p(bad).is_err(), "{bad:?}");
        }
        assert_eq!((exit("denied"), exit("only person"), exit("waiting")), (6, 6, 7));
    }

    #[test]
    fn bad_usage_is_told_without_the_text() {
        const SECRET: &str = "zqsecret";
        for args in [
            &["ls", "a", "b"][..],
            &["ls", ""],
            &["ls", "--lines", "3"],
            &["open", SECRET],
            &["open", "--zqsecret"],
            &["open", "--on"],
            &["open", "--on", ""],
            &["open", "--name", "--json"],
            &["open", "--cwd", "--", "ls"],
            &["send"],
            &["send", "w"],
            &["send", "w", "--"],
            &["send", "w", "--keys", "Esc"],
            &["send", "w", "echo", SECRET],
            &["send", "w", "echo", "--", SECRET],
            &["send", "w", "--zqsecret"],
            &["send", "/w", SECRET],
            &["send", "w", "x", "--answer"],
            &["send", "w", "x", "--answer", "x"],
            &["send", "w", "x", "--answer", "-1"],
            &["send", "w", "x", "--keys"],
            &["send", "w", "x", "--keys", "Esc,,Enter"],
            &["read"],
            &["read", "a", "b"],
            &["read", "w", "--lines", "2001"],
            &["read", "w", "--lines", "x"],
            &["wait"],
            &["wait", "w", "--after", "x"],
            &["wait", "w", "--timeout", "0"],
            &["wait", "w", "--answer", "1"],
            &["end"],
            &["end", "a", "b"],
            &["end", "w", "--force"],
            &["end", "w", "--used"],
            &["end", "w", "--used", ""],
            &["end", "w", "--used", "x"],
            &["end", "w", "--used", "3,x"],
            &["park", "w", "--used", "3"],
            &["park"],
            &["park", "w", "--run"],
            &["resume", "w", "--force"],
            &["resume", "a", "b"],
        ] {
            let line = p(args).expect_err(&format!("{args:?}"));
            assert!(!line.is_empty() && !line.contains(SECRET) && !line.contains('\n'), "{args:?}: {line}");
        }
    }

    #[test]
    fn lessons_lines_teach_and_list() {
        let lessons = json!([{"n": 3, "title": "小弟一直在用 Sonnet"}, {"n": 4, "title": "测试\u{1b}[31m全过"}, {"n": 9, "title": ""}]);
        let r = json!({"ok": false, "error": "no used", "term": "term:pty:00000000000000bb", "device": "1", "lessons": lessons});
        let (code, line) = failure("end", &r);
        assert_eq!(code, "no used");
        assert_eq!(
            line,
            "终端没有结束：收回你开的终端要说这件活用到了哪几条经验，写 rapp term end term:pty:00000000000000bb --used <序号,…>，一条也没用到写 --used none。照着做了、或者靠它躲开了一次错才算用到，只是读到不算。现有的：3 小弟一直在用 Sonnet；4 测试[31m全过；9"
        );
        let r = json!({"ok": false, "error": "bad used", "term": "term:pty:00000000000000bb", "unknown": [99, 100], "lessons": lessons});
        let (code, line) = failure("end", &r);
        assert_eq!((code, exit(code)), ("bad used", 2));
        assert_eq!(line, "终端没有结束：经验文件里没有第 99、100 条这样的序号。现有的：3 小弟一直在用 Sonnet；4 测试[31m全过；9");
    }

    /// A new terminal that never came to its prompt says what held it up (term-commands spec §15.4).
    #[test]
    fn no_prompt_shows_the_end_of_the_screen() {
        let r = json!({"error": "no prompt", "term": "term:pty:a", "skipped": 1,
            "screen": ["[oh-my-zsh] Would you like to update? [Y/n] n", "Start tmux? [1/2] \u{1b}[31m"]});
        let (code, line) = failure("open", &r);
        assert_eq!((code, exit(code)), ("no prompt", 3));
        assert_eq!(
            line,
            "新终端一直没有停在空的提示符，启动命令没有运行，终端已经关掉；启动时的提问 rApp 替它答了 1 次「否」。屏幕最后几行：\
             「[oh-my-zsh] Would you like to update? [Y/n] n」「Start tmux? [1/2] [31m」。\
             多半是 shell 的启动文件（~/.zshrc 之类）在等人答话：在 rApp 里开一个终端看它问什么、答一次，再重开"
        );
        // An older rapp-term says nothing of the screen.
        let (_, line) = failure("open", &json!({"error": "no prompt"}));
        assert_eq!(line, "新终端一直没有停在空的提示符，启动命令没有运行，终端已经关掉；没有 rApp 钩子的 shell 不能带启动命令");
    }

    /// A send refused because the shell's line has text says that, not that a question was typed over.
    #[test]
    fn typed_on_the_line_is_told_apart() {
        let (_, line) = failure("send", &json!({"error": "typed", "why": "line", "term": "term:pty:a"}));
        assert!(line.starts_with("终端的命令行上已经有字"), "{line}");
        let (_, line) = failure("send", &json!({"error": "typed", "why": "starting", "term": "term:pty:a"}));
        assert!(line.starts_with("终端里的 shell 还没起来") && line.contains("送 n 跳过"), "{line}");
        let (_, line) = failure("send", &json!({"error": "typed", "term": "term:pty:a"}));
        assert!(line.starts_with("确认框出来以后有人打过字"), "{line}");
    }

    #[test]
    fn exit_codes() {
        for (n, codes) in [
            (1, &["not found", "ambiguous", "gone"][..]),
            (2, &["usage", "too long", "unknown key", "not a key", "empty", "invalid name", "invalid command", "no such directory", "no used", "bad used"]),
            (4, &["asking"]),
            (5, &["not own", "no caller", "only host", "far clean"]),
            (1, &["not cleaned"]),
            (6, &["crew", "denied", "only person", "risk card"]),
            (7, &["waiting"]),
            (2, &["cannot adopt"]),
            (1, &["no host"]),
            (3, &["adopt full"]),
            (
                3,
                &[
                    "unsure", "left open", "busy", "old window", "changed", "typed", "too many", "no prompt", "unsupported", "old device", "live",
                    "offline", "no key", "unknown device", "no id yet", "unknown cmd", "not_running", "failed", "whatever",
                ],
            ),
        ] {
            for c in codes {
                assert_eq!(exit(c), n, "{c}");
            }
        }
    }

    /// The codes of rapp-term and those of the service.
    fn codes() -> Vec<&'static str> {
        let quoted = |l: &'static str| l.split('"').nth(1).unwrap();
        let term = include_str!("../../term/src/serve/commands.rs").split_once("pub mod code {").unwrap().1.split_once("\n}").unwrap().0;
        let mut all: Vec<_> = term.lines().filter(|l| l.trim().starts_with("pub const")).map(quoted).collect();
        assert!(all.contains(&"gone"));
        // Settled between the services of two devices: no answer to a command has it.
        all.retain(|c| *c != "parent?");
        all.extend(["old device", "offline", "no key", "unknown device", "no id yet", "unknown cmd", "bad token", NO_SERVICE, "no used", "bad used"]);
        all
    }

    #[test]
    fn every_code_has_a_line_of_its_own() {
        let mut lines = Vec::new();
        for c in codes() {
            let r = json!({"ok": false, "error": c, "device": "1", "term": "term:pty:a", "ids": ["term:pty:a", "term:pty:b"]});
            for verb in VERBS {
                let (code, line) = failure(verb, &r);
                assert!(code == c || c == "bad token", "{c}: {code}");
                assert!(!line.contains("没有成功") && !line.contains(char::is_control), "{c}: {line}");
            }
            if c != "bad token" {
                lines.push(failure("send", &r).1);
            }
        }
        let n = lines.len();
        lines.sort();
        lines.dedup();
        assert_eq!(lines.len(), n);
        assert_eq!(failure("send", &json!({"error": "a\u{1b}[31m\nb"})), ("failed", "没有成功：a[31mb".into()));
    }

    /// The texts of `src` that are constants declared with `start`.
    fn texts(src: &'static str, start: &str) -> Vec<(&'static str, &'static str)> {
        let texts = src.split(start).skip(1).filter_map(|d| d.split_once(": &str ="));
        texts.filter(|(name, _)| !name.contains(char::is_whitespace)).map(|(name, d)| (name, d.split('"').nth(1).unwrap())).collect()
    }

    /// The errors of rapp-term that are no code, with the names of their constants.
    fn fixed() -> Vec<(&'static str, &'static str)> {
        let launch = texts(include_str!("../../term/src/pty/launch.rs"), "pub const ");
        let config = texts(include_str!("../../term/src/config.rs"), "pub const ");
        let mut all: Vec<_> = launch.into_iter().chain(config).filter(|(_, t)| t.contains(' ')).collect();
        assert_eq!(all.len(), 20, "{all:?}");
        let serve = texts(include_str!("../../term/src/serve.rs"), "const ");
        all.extend(serve.into_iter().filter(|(name, _)| ["NOT_STARTED", "NO_LAUNCHER", "NO_SHELL", "FAILED"].contains(name)));
        assert!(all.iter().any(|(name, _)| *name == "NOT_STARTED") && all.len() >= 14, "{all:?}");
        all
    }

    /// What every error about a system dialog begins with.
    fn dialog() -> &'static str {
        texts(include_str!("../../term/src/pty/sysdialog.rs"), "pub const ").into_iter().find(|(name, _)| *name == "PREFIX").unwrap().1
    }

    #[test]
    fn the_fixed_errors_are_told_in_chinese() {
        for (name, text) in fixed() {
            let r = json!({"ok": false, "error": text});
            let (code, line) = failure("open", &r);
            assert_eq!(code, FAILED, "{name}");
            assert!(!line.contains("没有成功") && !line.contains(text) && !line.contains(char::is_control), "{name}: {line}");
            assert_eq!(line.contains("系统设置 › 隐私与安全性 › 自动化"), name.ends_with("DENIED") || name.ends_with("NO_ANSWER") || name.ends_with("NOT_ASKED"), "{name}: {line}");
            assert_eq!(line.contains("Ghostty"), name.contains("GHOSTTY"), "{name}: {line}");
            assert_eq!(line.contains("iTerm"), name.contains("ITERM"), "{name}: {line}");
        }
        let dialog = dialog();
        let line = failure("open", &json!({"error": format!("{dialog} (SecurityAgent): 要\n密码「好」")})).1;
        assert!(line.contains("系统弹框") && line.ends_with("(SecurityAgent): 要密码「好」") && !line.contains(dialog), "{line}");
    }

    /// The refusal `error` of the device 987654321, which is called Mac-B here.
    fn far(error: &str) -> Value {
        json!({"ok": false, "error": error, "device": "987654321", "device_name": "Mac-B", "term": "term:pty:a", "ids": ["term:pty:a", "term:pty:b"]})
    }

    #[test]
    fn far_failures_name_the_device() {
        for (error, line) in [
            ("old device", "版本旧，不支持这条 rapp term 命令，什么都没做；先在那台设备上更新 rApp"),
            ("offline", "连不上，什么都没做"),
        ] {
            for verb in VERBS {
                assert_eq!(failure(verb, &far(error)), (error, format!("Mac-B：{line}")));
            }
            assert_eq!(exit(error), 3);
        }
        for verb in ["hist", "show"] {
            let line = "Mac-B：终端历史只能在它自己的设备上看；到那台设备上运行 rapp term hist 或 rapp term show";
            assert_eq!(failure(verb, &far("other device")), ("other device", line.into()));
        }
        assert_eq!(exit("other device"), 3);
        // This device is the one without: no other's name in front.
        for verb in VERBS {
            assert_eq!(failure(verb, &far("no key")), ("no key", "本机还没有接入，连不上别的设备".into()));
        }
        assert_eq!(exit("no key"), 3);
        // The name is another's text, like any.
        let mut r = far("offline");
        r["device_name"] = json!("Mac\u{1b}[31m-B\n");
        assert_eq!(failure("ls", &r).1, "Mac[31m-B：连不上，什么都没做");
        let line = "Mac-B：还没在 rApp 里登录过那台设备；点开它，输一次它的设备密码（不是开机密码），再试";
        assert_eq!(failure("ls", &far("password required")), (FAILED, line.into()));
        // Which refusal it is, in words (SF-261213-29): never a raw word, never an unlock password.
        for (error, words) in [
            ("public device", "Mac-B：那台是公共电脑，不让别的设备连进来"),
            ("not available before login", "Mac-B：那台电脑还没登录，登录以后再试"),
            ("other user", "Mac-B：那台电脑现在是别的用户在用，换回这个用户再试"),
        ] {
            assert_eq!(failure("send", &far(error)), (FAILED, words.into()));
        }
        // Its own rapp-term's word, not that the service here is gone.
        assert_eq!(failure("ls", &far("bad token")), (FAILED, "Mac-B：没有成功：bad token".into()));
    }

    #[test]
    fn far_words_do_not_say_this_mac() {
        let dialog = format!("{} (SecurityAgent): x", dialog());
        let mut all: Vec<&str> = codes();
        all.extend(fixed().into_iter().map(|(_, text)| text));
        all.extend([dialog.as_str(), "password required", "whatever"]);
        for error in all {
            for verb in VERBS {
                let line = failure(verb, &far(error)).1;
                // The one that is about this device.
                let here = error == "no key";
                assert_eq!((line.starts_with("Mac-B："), line.contains("本机")), (!here, here), "{error}: {line}");
                assert!(!line.contains("这台 Mac"), "{error}: {line}");
                // Where to look, and what to change, is there too.
                assert_eq!(line.matches("rapp term ls").count(), line.matches("rapp term ls 987654321").count(), "{error}: {line}");
                assert_eq!(line.contains("系统设置"), line.contains("在那台 Mac 的 系统设置"), "{error}: {line}");
            }
        }
    }

    #[test]
    fn lines_say_what_to_do_next() {
        let line = |verb: &str, r: Value| failure(verb, &r).1;
        let two = line("send", json!({"error": "ambiguous", "ids": ["term:pty:a", "term:pty:b"]}));
        assert!(two.contains("term:pty:a、term:pty:b"), "{two}");
        assert!(line("open", json!({"error": "left open", "device": "1", "term": "term:pty:a"})).contains("1/term:pty:a"));
        assert!(line("send", json!({"error": "asking"})).contains("--answer"));
        assert!(line("send", json!({"error": "not a key"})).contains("--no-enter --keys"));
        assert!(line("send", json!({"error": "unsure"})).contains("rapp term read"));
        assert!(line("open", json!({"error": "unsure"})).contains("rapp term ls"));
        let end = line("end", json!({"error": "unsure", "term": "term:pty:a"}));
        assert!(end.contains("过一会") && end.contains("rapp term ls") && end.contains("再结束一次"), "{end}");
        assert!(line("open", json!({"error": "gone", "term": "term:pty:a"})).contains("新终端"));
        assert_eq!(line("read", json!({"error": "old window"})), "这个终端是旧版本开的，重开后再用");
        assert_eq!(line("ls", json!({"error": "unknown cmd"})), "本机的 rApp 服务版本旧，重开 rApp 再试");
        let busy = line("park", json!({"error": "busy", "term": "term:pty:a"}));
        assert_eq!(busy, "程序还在干活或在等确认，没有收起；等它停下（rapp term wait）再收，或者加 --force");
        assert_eq!(line("resume", json!({"error": "live", "term": "term:pty:a"})), "这个终端还开着，不用接回");
        assert_eq!(line("park", json!({"error": "live", "term": "term:pty:a"})), "这个终端还开着");
        assert_eq!(line("resume", json!({"error": "not found"})), "没有这个终端的记录；结束了的用 rapp term hist 看");
        for verb in ["park", "resume", "end", "send", "keep"] {
            for code in ["not own", "no caller"] {
                assert!(line(verb, json!({"error": code})).contains("收起、接回、结束、答复和标常驻"), "{verb} {code}");
            }
        }
        assert!(line("open", json!({"error": "too many"})).contains("同时在干活的不超过 8 个，常驻的不算，常驻不限个数"));
        assert!(!line("open", json!({"error": "too many"})).contains("常驻最多"), "no cap on kept ones (slots-unlimited)");
        // Only an older device still says keep full.
        assert!(line("open", json!({"error": "keep full"})).starts_with("那台设备的 rApp 是旧版：常驻最多 4 个，没有开终端"));
        assert!(line("keep", json!({"error": "keep full", "term": "term:pty:a"})).starts_with("那台设备的 rApp 是旧版：常驻最多 4 个，没有标"));
        assert_eq!((exit("too many"), exit("keep full")), (3, 3));
        for verb in ["park", "resume"] {
            assert_eq!(line(verb, json!({"error": "unsupported"})), "这个系统上还不能收起和接回终端");
            assert!(line(verb, json!({"error": "unsure"})).contains("rapp term ls"), "{verb}");
        }
        assert_eq!(line("open", json!({"error": "unsupported"})), "这个系统上还不能用命令开终端");
        assert_eq!((exit("busy"), exit("live"), exit("not own"), exit("no caller")), (3, 3, 5, 5));
    }

    #[test]
    fn the_limits_are_rapp_terms() {
        assert!(include_str!("../../term/src/pty/reply.rs").contains(&format!("pub const MAX_TEXT: usize = {MAX_TEXT};")));
        assert!(include_str!("../../term/src/pty/reply.rs").contains("pub const MAX_KEYS: usize = 100;"));
        assert!(include_str!("../../term/src/serve/commands.rs").contains("pub const MAX_CHILDREN: usize = 8;"));
        assert!(include_str!("../../term/src/wire.rs").contains(&format!("pub const MAX_HISTORY: u32 = {MAX_LINES};")));
    }

    #[test]
    fn the_invisible_characters_are_rapp_terms() {
        let body = |src: &'static str| src.split_once("fn invisible(c: char) -> bool {").unwrap().1.split_once("\n}").unwrap().0;
        assert_eq!(body(include_str!("term.rs")), body(include_str!("../../term/src/pty/ps.rs")));
    }

    #[test]
    fn clean_parses() {
        assert_eq!(p(&["clean"]), Ok((What::Clean { device: None, dry: false }, false)));
        assert_eq!(p(&["clean", "Mac-B", "--dry-run", "--json"]), Ok((What::Clean { device: Some("Mac-B".into()), dry: true }, true)));
        assert_eq!(p(&["clean", "--undo", "a", "b"]), Ok((What::CleanUndo { keys: vec!["a".into(), "b".into()] }, false)));
        assert_eq!(p(&["clean", "--undo"]).unwrap_err(), "--undo 后面要写编号（rapp term clean 打印的第 1 列）");
        assert_eq!(p(&["clean", "--undo", "a", "--dry-run"]).unwrap_err(), "--undo 和 --dry-run 不能一起写");
        assert_eq!(p(&["clean", "a", "b"]).unwrap_err(), "多写了：b");
        assert_eq!(p(&["clean", "--force"]).unwrap_err(), "不认识的选项：--force");
        assert_eq!(asked(&words(&["term", "clean", "--json"])), Some(true));
    }

    #[test]
    fn cleaned_lines() {
        let r = json!({"ok": true, "closed": [{"key": "1796734500T00", "id": "term:pty:1796734500T00", "name": "临时\t", "why": "idle"}],
            "forgot": [{"key": "1796734500T01", "id": "term:pty:1796734500T01", "name": "断的", "why": "saved"}], "skipped": []});
        assert_eq!(
            cleaned_table(&r, false),
            "1796734500T00\t临时\t只开着 shell，没跑过程序\trapp term clean --undo 1796734500T00\n\
             1796734500T01\t断的\t断开过，在恢复框里\trapp term clean --undo 1796734500T01\n"
        );
        let dry = json!({"ok": true, "terms": [{"key": "k", "name": "n", "why": "done"}], "saved": []});
        assert_eq!(cleaned_table(&dry, true), "k\tn\t程序已经退出，只剩 shell\trapp term clean --undo k\n");
        assert_eq!(cleaned_table(&json!({"ok": true, "closed": [], "forgot": []}), false), "没有空终端\n");
        assert_eq!(cleaned_table(&dry, false), "没有空终端\n");
        let undone = json!({"ok": true, "reopened": [{"key": "a", "id": "term:pty:a"}], "restored": [{"key": "b"}], "failed": []});
        assert_eq!(undone_table(&undone), "已接回\ta\tterm:pty:a\n已放回恢复框\tb\n");
    }

    #[test]
    fn ls_lines() {
        let r = json!({"ok": true, "busy": false, "terms": [
            {"id": "term:pty:a", "name": "w", "st": {"state": "working", "seq": 12}, "fg": "claude", "cwd": "/Users/b/x",
             "by": {"dev": "123456789", "term": "term:pty:b", "name": "boss"}, "keep": true},
            {"id": "term:pty:b", "name": "bo\u{1b}[31m\tss\n", "fg": "", "cwd": "/a\tb"},
        ]});
        assert_eq!(
            table(&r),
            "term:pty:a\tw\tworking\t12\tclaude\t/Users/b/x\t123456789/term:pty:b(boss)\t常驻\n\
             term:pty:b\tbo[31mss\t-\t-\t-\t/ab\t-\t-\n"
        );
        assert_eq!(table(&json!({"ok": true, "terms": []})), "");
        // name-line: a name with a line break in it (U+2028) is one line, in the table and in `--json`.
        let mut r = json!({"ok": true, "device_name": "Mac\u{2028}mini", "terms": [
            {"id": "term:pty:e", "name": "小三\u{2028}xi\r\n小加", "by": {"dev": "1", "term": "term:pty:b", "name": "bo\u{2029}ss"}},
            {"id": "term:pty:f", "name": "f"},
        ]});
        names_on_one_line(&mut r);
        let (shown, line) = (table(&r), one_line(&r));
        assert_eq!(shown, "term:pty:e\t小三 xi 小加\t-\t-\t-\t-\t1/term:pty:b(bo ss)\t-\nterm:pty:f\tf\t-\t-\t-\t-\t-\t-\n");
        for out in [&shown, &line] {
            assert!(!out.as_bytes().windows(3).any(|w| w == [0xe2, 0x80, 0xa8]) && !out.contains(&format!("{}u2028", '\\')), "{out}");
        }
        assert_eq!((r["device_name"].as_str(), r["terms"][1].get("by")), (Some("Mac mini"), None));
        // Handed to the Host (adopt-term spec §2.3): who opened it stays.
        let r = json!({"ok": true, "terms": [
            {"id": "term:pty:c", "name": "c", "adopted": true},
            {"id": "term:pty:d", "name": "d", "keep": true, "adopted": true, "by": {"dev": "1", "term": "term:pty:b", "name": "boss"}},
        ]});
        assert_eq!(table(&r), "term:pty:c\tc\t-\t-\t-\t-\t-\t接管\nterm:pty:d\td\t-\t-\t-\t-\t1/term:pty:b(boss)\t常驻,接管\n");
    }

    #[test]
    fn adopt_says_why_not() {
        let line = |r: Value| {
            let (code, line) = failure("adopt", &r);
            (code.to_string(), line)
        };
        assert_eq!(line(json!({"error": "cannot adopt", "why": "risk", "msg": "外部风险卡片不能交给 Host"})), ("cannot adopt".into(), "不能交给 Host：外部风险卡片不能交给 Host".into()));
        // Only an older device still says adopt full.
        assert!(line(json!({"error": "adopt full"})).1.starts_with("那台设备的 rApp 是旧版"));
        assert!(line(json!({"error": "no host"})).1.contains("没有在岗的 Host"));
        assert!(line(json!({"error": "crew"})).1.contains("不能收回"));
        assert!(line(json!({"error": "waiting"})).1.contains("允许交"));
        assert!(line(json!({"error": "denied", "why": "denied"})).1.contains("没有交给 Host"));
        assert!(line(json!({"error": "denied", "why": "expired"})).1.contains("过期"));
        assert_eq!(adopted_line("build", false, true), "已交给 Host：build\n");
        assert_eq!(adopted_line("build", false, false), "本来就交给 Host 了：build\n");
        assert_eq!(adopted_line("3", true, true), "已从 Host 收回：3\n");
        assert_eq!(adopted_line("3", true, false), "本来就没交给 Host：3\n");
    }

    #[test]
    fn an_answer_made_here_names_the_device_typed() {
        let none = |error: &str| json!({"ok": false, "error": error});
        let line = |verb: &str, device: &str, error: &str| failure(verb, &asked_of(&json!(device), none(error))).1;
        assert_eq!(line("open", "mini", "unsure"), "mini：没有等到回应，终端可能已经开了；先用 rapp term ls mini 看，再决定要不要重开");
        assert_eq!(line("end", "Mac 'B'", "unsure").matches(r"rapp term ls 'Mac '\''B'\''' 看").count(), 1);
        assert!(line("open", "我的-mini.1", "unsure").contains("rapp term ls 我的-mini.1 看"));
        assert_eq!(line("wait", "mini", "busy"), "mini：有终端没有回应，等一会再试");
        // It is this device whose service is gone.
        for error in [NO_SERVICE, "bad token"] {
            let r = asked_of(&json!("mini"), none(error));
            assert_eq!(failure("open", &r), (NO_SERVICE, format!("没有问到 mini；{}", crate::NOT_RUNNING)));
        }
        // With none typed, as ever; and what the service says stays.
        for error in ["unsure", "busy", NO_SERVICE] {
            assert_eq!(asked_of(&Value::Null, none(error)), none(error));
        }
        for r in [far("busy"), json!({"ok": false, "error": "busy", "device": "123456789"}), none("unknown cmd")] {
            assert_eq!(asked_of(&json!("mini"), r.clone()), r);
        }
    }

    #[test]
    fn another_device_is_left_alone_for_longer() {
        let pauses = |far| [0, 1, 2, 3, 4, u32::MAX].map(|n| pause(far, n).as_millis());
        assert_eq!(pauses(false), [500; 6]);
        assert_eq!(pauses(true), [500, 1000, 2000, 4000, 4000, 4000]);
    }

    const S: Duration = Duration::from_secs(1);

    fn row(state: &str, seq: u64) -> Value {
        json!({"id": "term:pty:a", "st": {"state": state, "seq": seq}})
    }

    fn done(state: &str, seq: u64) -> Step {
        Step::Done(state.into(), Some(seq))
    }

    #[test]
    fn stopped_after_seq() {
        let mut w = Waiter::new(Some(5), 100 * S);
        // Not begun yet, however long ago the program stopped before.
        assert_eq!(w.see(Some(&row("done", 5)), S), Step::Wait(99 * S));
        assert_eq!(w.see(Some(&row("done", 4)), 10 * S), Step::Wait(90 * S));
        assert_eq!(w.see(Some(&row("working", 6)), 11 * S), Step::Wait(89 * S));
        assert_eq!(w.see(Some(&row("blocked", 7)), 12 * S), done("blocked", 7));
    }

    #[test]
    fn a_command_already_over_counts() {
        assert_eq!(Waiter::new(Some(5), 100 * S).see(Some(&row("done", 7)), Duration::ZERO), done("done", 7));
    }

    #[test]
    fn without_after_it_gives_working_3_s() {
        // It never works: from the first look, 3 s.
        let mut w = Waiter::new(None, 100 * S);
        assert_eq!(w.look(&row("idle", 1), 2 * S), Step::Wait(3 * S));
        assert_eq!(w.see(Some(&row("idle", 1)), 4 * S), Step::Wait(S));
        assert_eq!(w.look(&row("idle", 1), 5 * S), done("idle", 1));
        // It does: until it stops.
        let mut w = Waiter::new(None, 100 * S);
        assert_eq!(w.look(&row("idle", 1), Duration::ZERO), Step::Wait(3 * S));
        assert_eq!(w.see(Some(&row("working", 2)), S), Step::Wait(99 * S));
        assert_eq!(w.look(&row("done", 3), 2 * S), done("done", 3));
        // A shorter timeout ends the 3 s too.
        let mut w = Waiter::new(None, S);
        assert_eq!(w.look(&row("idle", 1), Duration::ZERO), Step::Wait(S));
        assert_eq!(w.look(&row("idle", 1), S), done("idle", 1));
    }

    #[test]
    fn the_list_alone_does_not_say_stopped_without_after() {
        let mut w = Waiter::new(None, 100 * S);
        assert_eq!(w.look(&row("idle", 1), Duration::ZERO), Step::Wait(3 * S));
        assert_eq!(w.see(Some(&row("idle", 1)), 3 * S), Step::Check);
        // It began after the list was made; another such list changes nothing.
        assert_eq!(w.look(&row("working", 2), 3 * S), Step::Wait(97 * S));
        assert_eq!(w.see(Some(&row("idle", 1)), 4 * S), Step::Check);
        // Nor does one from before the first state.
        assert_eq!(w.see(Some(&json!({"id": "term:pty:a"})), 5 * S), Step::Check);
    }

    #[test]
    fn timeout_says_working() {
        assert_eq!(Waiter::new(None, 9 * S).see(Some(&row("working", 2)), 9 * S), done("working", 2));
        assert_eq!(Waiter::new(Some(5), 9 * S).see(Some(&row("idle", 5)), 10 * S), done("working", 5));
    }

    #[test]
    fn the_list_of_another_device_alone_does_not_say_working() {
        let far = |after| Waiter { far: true, ..Waiter::new(after, 9 * S) };
        let mut w = far(None);
        assert_eq!(w.see(Some(&row("working", 2)), S), Step::Wait(8 * S));
        assert_eq!(w.see(Some(&row("working", 2)), 9 * S), Step::Check);
        // The lookup says, however late: still, or no longer.
        assert_eq!(w.look(&row("working", 2), 13 * S), done("working", 2));
        assert_eq!(w.look(&row("done", 3), 13 * S), done("done", 3));
        // Not begun, as far as the list knows.
        let mut w = far(Some(5));
        assert_eq!(w.see(Some(&row("idle", 5)), 9 * S), Step::Check);
        assert_eq!(w.look(&row("idle", 5), 13 * S), done("working", 5));
        // That it stopped after the number stays true.
        assert_eq!(far(Some(5)).see(Some(&row("done", 7)), S), done("done", 7));
    }

    #[test]
    fn no_status_is_unknown_at_once() {
        for r in [json!({"id": "term:pty:a"}), json!({"ok": true, "term": "term:pty:a", "st": null})] {
            for after in [None, Some(3)] {
                assert_eq!(Waiter::new(after, 100 * S).look(&r, Duration::ZERO), Step::Done("unknown".into(), None));
            }
        }
    }

    #[test]
    fn a_missing_row_is_checked_not_gone() {
        let mut w = Waiter::new(None, 9 * S);
        assert_eq!(w.see(None, S), Step::Check);
        assert_eq!(w.see(None, 10 * S), Step::Check);
        // It was only left out of the list.
        assert_eq!(w.look(&row("working", 2), 2 * S), Step::Wait(7 * S));
    }
}
