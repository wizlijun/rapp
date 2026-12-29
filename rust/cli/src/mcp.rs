//! `rapp mcp` (rapp-mcp spec 2026-12-29): an MCP server on stdio for the Claude app, so that a conversation there can talk
//! to the Hosts of this device and the others and give them work, without the rApp window or the screen.
//!
//! The protocol is MCP 2025-11-25 (JSON-RPC 2.0, one message a line on stdin and stdout), and only what four tools need:
//! `initialize`, `ping`, `tools/list`, `tools/call`; notifications are taken and not answered. A client asking for 2025-06-18,
//! 2025-03-26 or 2024-11-05 gets that one: what is used here is the same in all of them.
//!
//! Four tools and nothing more (§4): `hosts`, `say`, `read`, `wait`. What they ask of the service is `chat_ls`, `host_send`
//! (always with `"from": "mcp"`, never a caller, keys or an answer) and `term_read` / `rapp term wait` of a Host's terminal
//! as `chat_ls` names it (§6). Nothing goes to a shell or to another terminal, no question is answered, no terminal opened.

use crate::session::Session;
use serde_json::{json, Map, Value};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

/// The MCP version this follows, and the older ones it answers in when a client asks for them.
pub const PROTOCOL: &str = "2025-11-25";
const PROTOCOLS: [&str; 4] = [PROTOCOL, "2025-06-18", "2025-03-26", "2024-11-05"];

/// JSON-RPC 2.0's error codes.
pub mod code {
    pub const PARSE: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
}

/// The tools, in the order `tools/list` gives them.
pub const TOOLS: [&str; 4] = ["hosts", "say", "read", "wait"];

/// The IPC commands the tools may send (§6); `wait` asks by [`Ipc::wait`], which is `rapp term wait`'s.
pub const ASKS: [&str; 3] = ["chat_ls", "host_send", "term_read"];

/// The longest line read from the client; a longer one is refused, not kept.
const LINE_MAX: usize = 1 << 20;
/// The most tool calls at once.
const CALLS_MAX: usize = 8;
/// How long `chat_ls` may take: it asks every device.
const LIST_WAIT: Duration = Duration::from_secs(60);
/// The most seconds `say` waits for the Host to take a line, and `wait` for it to stop; `wait` unless told.
const WAIT_MAX: u64 = 600;
const WAIT_DEFAULT: u64 = 60;
/// How many lines `read` gives unless told, and the most.
const LINES_DEFAULT: u64 = 60;
const LINES_MAX: u64 = 500;
/// How long the calls still running get once the client closed stdin.
const GRACE: Duration = Duration::from_secs(5);

/// What the tools ask the service; a stub in the tests.
pub trait Ipc: Send + Sync + 'static {
    /// One command and its answer; no answer at all is an error answer too (`not_running`, `unsure`, `busy`).
    fn ask(&self, cmd: Value, wait: Duration) -> impl Future<Output = Value> + Send;
    /// `rapp term wait` for the terminal `at`: its state once it stopped, or `working` at the timeout; Err the refusal.
    fn wait(&self, at: Session, after: Option<u64>, timeout: Duration) -> impl Future<Output = Result<Value, Value>> + Send;
}

/// The service of this device.
pub struct Local;

impl Ipc for Local {
    async fn ask(&self, cmd: Value, wait: Duration) -> Value {
        // Whatever a tool does, nothing else goes to the service (§6).
        if !ASKS.contains(&cmd["cmd"].as_str().unwrap_or_default()) {
            return json!({"ok": false, "error": "not allowed"});
        }
        let device = cmd["device"].clone();
        // A line may have gone without its answer.
        let silent = if cmd["cmd"] == "host_send" { "unsure" } else { "busy" };
        match crate::ipc::ask(cmd, wait).await {
            Ok(Some(r)) => r,
            Ok(None) if device.is_null() => json!({"ok": false, "error": silent}),
            Ok(None) => json!({"ok": false, "error": silent, "device": device, "device_name": device}),
            Err(crate::ipc::Gone) => json!({"ok": false, "error": "not_running"}),
        }
    }

    fn wait(&self, at: Session, after: Option<u64>, timeout: Duration) -> impl Future<Output = Result<Value, Value>> + Send {
        crate::term::wait_until(at, after, timeout)
    }
}

/// `rapp mcp` (or `rapp mcp config`): never in a card marked 外部风险 (§6), which ends with 6 as for any other command there.
pub async fn run(config: bool) -> ! {
    if config {
        print!("{}", config_text(&mac_command(), &windows_command()));
        std::process::exit(0)
    }
    crate::ipc::risk_check().await;
    serve(Arc::new(Local), tokio::io::stdin(), tokio::io::stdout()).await;
    // Stdin is read on a thread of its own, which must not keep the program.
    std::process::exit(0)
}

/// Answers the client on `input`/`output` until it closes `input`. Tool calls run beside each other, the rest at once.
pub async fn serve<I: Ipc, R: AsyncRead + Unpin, W: AsyncWrite + Unpin + Send + 'static>(ipc: Arc<I>, input: R, output: W) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        let mut out = output;
        while let Some(v) = rx.recv().await {
            // One message a line: serde_json writes no newline inside one.
            let line = format!("{v}\n");
            if out.write_all(line.as_bytes()).await.is_err() || out.flush().await.is_err() {
                return;
            }
        }
    });
    let calls = Arc::new(tokio::sync::Semaphore::new(CALLS_MAX));
    let mut running = tokio::task::JoinSet::new();
    let mut input = BufReader::new(input);
    let mut line = String::new();
    loop {
        line.clear();
        match (&mut input).take(LINE_MAX as u64 + 1).read_line(&mut line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if line.len() > LINE_MAX && !line.ends_with('\n') {
            let _ = tx.send(error(Value::Null, code::INVALID_REQUEST, "message too long"));
            // The rest of that line is not a message.
            let mut rest = Vec::new();
            if input.read_until(b'\n', &mut rest).await.unwrap_or(0) == 0 {
                break;
            }
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        match route(&line) {
            Next::Reply(v) => {
                let _ = tx.send(v);
            }
            Next::Nothing => {}
            Next::Call { id, name, args } => {
                let Ok(permit) = calls.clone().try_acquire_owned() else {
                    let _ = tx.send(ok(id, tool_err("busy", &format!("同时在做的已经有 {CALLS_MAX} 件，等一件做完再来"))));
                    continue;
                };
                let (ipc, tx) = (ipc.clone(), tx.clone());
                running.spawn(async move {
                    let result = call(&*ipc, &name, &args).await;
                    let _ = tx.send(ok(id, result));
                    drop(permit);
                });
            }
        }
    }
    let _ = tokio::time::timeout(GRACE, async { while running.join_next().await.is_some() {} }).await;
    running.abort_all();
    drop(tx);
    let _ = writer.await;
}

/// What a message from the client comes to.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// The answer, at once.
    Reply(Value),
    /// A tool to call; its answer goes with `id`.
    Call { id: Value, name: String, args: Value },
    /// A notification, or an answer to nothing this asked: nothing to say.
    Nothing,
}

/// The message `line` (one JSON-RPC message), and what to do with it.
pub fn route(line: &str) -> Next {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return Next::Reply(error(Value::Null, code::PARSE, "Parse error")) };
    // Batches are not in MCP since 2025-06-18.
    let Some(m) = v.as_object() else { return Next::Reply(error(Value::Null, code::INVALID_REQUEST, "Invalid Request")) };
    let id = match m.get("id") {
        None => None,
        Some(id) if id.is_string() || id.is_i64() || id.is_u64() => Some(id.clone()),
        Some(_) => return Next::Reply(error(Value::Null, code::INVALID_REQUEST, "Invalid Request: id")),
    };
    let bad = |why: &str| Next::Reply(error(id.clone().unwrap_or(Value::Null), code::INVALID_REQUEST, &format!("Invalid Request: {why}")));
    if m.get("jsonrpc") != Some(&json!("2.0")) {
        return bad("jsonrpc must be \"2.0\"");
    }
    let method = match m.get("method") {
        Some(Value::String(s)) => s.as_str(),
        // An answer from the client: this server asks nothing, so it is about nothing.
        None if id.is_some() && (m.contains_key("result") || m.contains_key("error")) => return Next::Nothing,
        _ => return bad("method"),
    };
    // A notification (notifications/initialized, notifications/cancelled, …): never answered.
    let Some(id) = id else { return Next::Nothing };
    let params = match m.get("params") {
        None => Value::Object(Map::new()),
        Some(p) if p.is_object() => p.clone(),
        Some(_) => return Next::Reply(error(id, code::INVALID_PARAMS, "params must be an object")),
    };
    match method {
        "initialize" => Next::Reply(ok(id, initialized(&params))),
        "ping" => Next::Reply(ok(id, json!({}))),
        "tools/list" => Next::Reply(ok(id, json!({"tools": tools()}))),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else { return Next::Reply(error(id, code::INVALID_PARAMS, "params.name must be a string")) };
            if !TOOLS.contains(&name) {
                return Next::Reply(error(id, code::INVALID_PARAMS, &format!("Unknown tool: {name}")));
            }
            let args = match &params["arguments"] {
                Value::Null => json!({}),
                a if a.is_object() => a.clone(),
                _ => return Next::Reply(error(id, code::INVALID_PARAMS, "params.arguments must be an object")),
            };
            Next::Call { id, name: name.into(), args }
        }
        m => Next::Reply(error(id, code::METHOD_NOT_FOUND, &format!("Method not found: {m}"))),
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The answer to `initialize`: the client's version when it is one of these, else this one.
fn initialized(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().filter(|v| PROTOCOLS.contains(v)).unwrap_or(PROTOCOL);
    json!({
        "protocolVersion": asked,
        "capabilities": {"tools": {"listChanged": false}},
        "serverInfo": {"name": "rapp", "title": "rApp", "version": env!("CARGO_PKG_VERSION")},
        "instructions": INSTRUCTIONS,
    })
}

const INSTRUCTIONS: &str = "rApp 的 Host 通话：hosts 看有哪几位 Host、各自在不在、忙不忙；say 对一位 Host 说一句（不写 to 就是这台电脑的 Host），话尾自动带「来自 Claude 应用」；它回话在它的终端里，用 read 读最近几行；wait 等它停下。只能对 Host 说话：不能往终端送命令，不能答确认框，不能开终端。";

/// The tools as `tools/list` gives them (§4).
pub fn tools() -> Vec<Value> {
    let to = json!({"type": "string", "description": "给哪位 Host：设备号、设备名或 Host 的名字（hosts 列出的）；不写就是这台电脑的 Host"});
    let ro = json!({"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false});
    vec![
        json!({"name": "hosts", "title": "列出 Host",
            "description": "列出能说话的 Host：这台电脑的和别的设备的，名字、设备号、设备名、在不在、现在在做什么。",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": ro}),
        json!({"name": "say", "title": "对 Host 说一句",
            "description": "对一位 Host 说一句话，和 rapp host send 一样：收得下就送；有人正在它的终端里打字就排队；别的原因收不下马上说为什么。话尾自动带「来自 Claude 应用」。wait 是最多等它收下的秒数。送到后用 read 看回话，或用 wait 等它停下（after 填这里给的 seq）。",
            "inputSchema": {"type": "object", "properties": {
                "to": to,
                "text": {"type": "string", "minLength": 1, "description": "要说的一句话（连同句尾来源最多 3000 字节）"},
                "wait": {"type": "integer", "minimum": 0, "maximum": WAIT_MAX, "description": "Host 在忙、刚启动或在等人回答时，最多等它多少秒再送；不写就不等"}},
                "required": ["text"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}}),
        json!({"name": "read", "title": "读 Host 的终端",
            "description": "读一位 Host 终端里最近几行（这一屏），用来看它回了什么。只读 Host 的终端。",
            "inputSchema": {"type": "object", "properties": {
                "to": to,
                "lines": {"type": "integer", "minimum": 1, "maximum": LINES_MAX, "description": format!("读最近多少行，不写是 {LINES_DEFAULT}")}},
                "additionalProperties": false},
            "annotations": ro}),
        json!({"name": "wait", "title": "等 Host 停下",
            "description": "等一位 Host 不在忙了（和 rapp term wait 一样），说它停在什么状态。after 填 say 给的 seq，就是等它做完那一句之后的这一轮。",
            "inputSchema": {"type": "object", "properties": {
                "to": to,
                "timeout": {"type": "integer", "minimum": 1, "maximum": WAIT_MAX, "description": format!("最多等多少秒，不写是 {WAIT_DEFAULT}")},
                "after": {"type": "integer", "minimum": 0, "description": "状态号：等它在这之后停下"}},
                "additionalProperties": false},
            "annotations": ro}),
    ]
}

/// A tool's answer: `text` for the model to read, `v` beside it.
fn tool_ok(text: &str, v: Value) -> Value {
    json!({"content": [{"type": "text", "text": text}], "structuredContent": v, "isError": false})
}

/// A tool that did not do it: why, in a line (§4.5).
fn tool_err(code: &str, line: &str) -> Value {
    json!({"content": [{"type": "text", "text": line}], "structuredContent": {"ok": false, "error": code, "message": line}, "isError": true})
}

/// Calls the tool `name` (one of [`TOOLS`]) with `args`: its `CallToolResult`.
pub async fn call<I: Ipc>(ipc: &I, name: &str, args: &Value) -> Value {
    let r = match name {
        "hosts" => hosts(ipc, args).await,
        "say" => say(ipc, args).await,
        "read" => read(ipc, args).await,
        "wait" => wait(ipc, args).await,
        n => Err(("usage".into(), format!("没有这个工具：{n}"))),
    };
    r.unwrap_or_else(|(code, line)| tool_err(&code, &line))
}

type Done = Result<Value, (String, String)>;

fn usage(line: impl Into<String>) -> (String, String) {
    ("usage".into(), line.into())
}

/// `args` has no other keys than `keys`.
fn only(args: &Value, keys: &[&str]) -> Result<(), (String, String)> {
    match args.as_object().into_iter().flatten().find(|(k, _)| !keys.contains(&k.as_str())) {
        Some((k, _)) => Err(usage(format!("不认识的参数：{k}"))),
        None => Ok(()),
    }
}

/// `args[key]`: none, or a whole number from `min` to `max`.
fn number(args: &Value, key: &str, min: u64, max: u64) -> Result<Option<u64>, (String, String)> {
    match &args[key] {
        Value::Null => Ok(None),
        v => v.as_u64().filter(|n| (min..=max).contains(n)).map(Some).ok_or_else(|| usage(format!("{key} 要是 {min} 到 {max} 的整数"))),
    }
}

/// `args["to"]`: none for this device's Host.
fn to_of(args: &Value) -> Result<Option<String>, (String, String)> {
    match &args["to"] {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => Ok(Some(s.trim().to_string())),
        _ => Err(usage("to 要是设备号或名字")),
    }
}

/// What a person is told when the service did not answer a list.
fn listed_not(r: &Value) -> (String, String) {
    let code = r["error"].as_str().unwrap_or("failed").to_string();
    let line = match code.as_str() {
        "not_running" => crate::NOT_RUNNING.to_string(),
        "unknown cmd" => "先升级本机的 rApp 服务".into(),
        "busy" => "本机的 rApp 服务没有及时回答；过一会再试".into(),
        c => format!("没看成 Host：{}", crate::say::plain(c)),
    };
    (code, line)
}

/// The Hosts `chat_ls` has, each as the tools give it.
async fn list<I: Ipc>(ipc: &I) -> Result<Vec<Value>, (String, String)> {
    let r = ipc.ask(json!({"cmd": "chat_ls"}), LIST_WAIT).await;
    if r["ok"] != true {
        return Err(listed_not(&r));
    }
    Ok(r["hosts"].as_array().into_iter().flatten().map(host_of).collect())
}

/// One Host of `chat_ls`: its name, its device, whether it is there and what it does.
fn host_of(h: &Value) -> Value {
    let status = h["status"].as_str().unwrap_or("offline");
    json!({
        "name": h["name"], "device": h["device"], "device_name": h["device_name"], "here": h["local"] == true,
        "status": status, "online": status != "offline" && h["error"].is_null(), "term": h["term"],
        "ask": h["ask"]["msg"], "error": h["error"],
    })
}

/// What `status` is, in words.
fn status_word(status: &str) -> &str {
    match status {
        "needs_you" => "有事等东家定",
        "news" => "有新话没看",
        "working" => "在干活",
        "idle" => "空着",
        "offline" => "不在线",
        s => s,
    }
}

/// The Host `to` names among `hosts` (none: this device's): by its device's id, then its name or its device's.
fn pick<'a>(hosts: &'a [Value], to: Option<&str>) -> Result<&'a Value, (String, String)> {
    let Some(to) = to else {
        return hosts.iter().find(|h| h["here"] == true).ok_or_else(|| ("no host".into(), "这台电脑没有在岗的 Host；请东家在「Host」设置里打开它".into()));
    };
    if let Some(h) = hosts.iter().find(|h| h["device"] == to) {
        return Ok(h);
    }
    let named = |k: &str, h: &&Value| h[k].as_str().is_some_and(|n| n == to || n.eq_ignore_ascii_case(to));
    let found: Vec<&Value> = hosts.iter().filter(|h| named("name", h) || named("device_name", h)).collect();
    match found[..] {
        [one] => Ok(one),
        [] => Err(("not found".into(), format!("不认识「{}」：用 hosts 看有哪几位，写设备号或名字", crate::say::plain(to)))),
        _ => {
            let ids: Vec<String> = found.iter().map(|h| crate::say::plain(h["device"].as_str().unwrap_or_default())).collect();
            Err(("ambiguous".into(), format!("「{}」不止一位，写设备号：{}", crate::say::plain(to), ids.join("、"))))
        }
    }
}

/// The Host and its terminal, for `read` and `wait`: only a Host's terminal is ever read or waited for (§6).
async fn host_term<I: Ipc>(ipc: &I, to: Option<&str>) -> Result<(Value, Session), (String, String)> {
    let hosts = list(ipc).await?;
    let h = pick(&hosts, to)?.clone();
    let who = who(&h);
    let Some(term) = h["term"].as_str().filter(|t| t.starts_with("term:")) else {
        let why = h["error"].as_str().map(crate::say::plain).unwrap_or_else(|| "不在线".into());
        return Err(("offline".into(), format!("{who}现在不在线，看不了它的终端（{why}）")));
    };
    let device = if h["here"] == true { None } else { h["device"].as_str().map(String::from) };
    Ok((h.clone(), Session { device, term: term.into() }))
}

/// The Host `h` as a person names it: its name, and its device's.
fn who(h: &Value) -> String {
    let name = crate::say::plain(h["name"].as_str().unwrap_or_default());
    let place = match (h["here"] == true, h["device_name"].as_str()) {
        (true, _) => "这台电脑".to_string(),
        (false, Some(d)) => crate::say::plain(d),
        (false, None) => crate::say::plain(h["device"].as_str().unwrap_or_default()),
    };
    if name.is_empty() {
        format!("{place} 的 Host")
    } else {
        format!("{name}（{place}）")
    }
}

/// `hosts` (§4.1).
async fn hosts<I: Ipc>(ipc: &I, args: &Value) -> Done {
    only(args, &[])?;
    let hosts = list(ipc).await?;
    if hosts.is_empty() {
        return Ok(tool_ok("没有在岗的 Host", json!({"hosts": []})));
    }
    let lines: Vec<String> = hosts
        .iter()
        .map(|h| {
            let id = crate::say::plain(h["device"].as_str().unwrap_or_default());
            let mut l = format!("{} 设备号 {id}：{}", who(h), status_word(h["status"].as_str().unwrap_or_default()));
            if let Some(ask) = h["ask"].as_str() {
                l += &format!("（在问：{}）", crate::say::plain(ask));
            }
            l
        })
        .collect();
    Ok(tool_ok(&lines.join("\n"), json!({"hosts": hosts})))
}

/// `say` (§4.2): `rapp host send [--on 设备] [--wait 秒]`, from the Claude app.
async fn say<I: Ipc>(ipc: &I, args: &Value) -> Done {
    only(args, &["to", "text", "wait"])?;
    let text = args["text"].as_str().ok_or_else(|| usage("要写 text：要说的一句话"))?;
    let wait = number(args, "wait", 0, WAIT_MAX)?.unwrap_or(0);
    let to = to_of(args)?;
    if text.trim().is_empty() || text.len() > crate::term::MAX_TEXT {
        let code = if text.trim().is_empty() { "empty" } else { "too long" };
        return Err(said_not(&json!({"error": code})));
    }
    // A name is looked up; this device's Host needs no list.
    let device = match &to {
        None => Value::Null,
        Some(to) => {
            let hosts = list(ipc).await?;
            let h = pick(&hosts, Some(to))?;
            if h["here"] == true { Value::Null } else { h["device"].clone() }
        }
    };
    let mut cmd = json!({"cmd": "host_send", "device": device, "text": text, "from": "mcp"});
    let until = tokio::time::Instant::now() + Duration::from_secs(wait);
    loop {
        let r = ipc.ask(cmd.clone(), crate::host::HOST_SEND_CALL).await;
        if r["ok"] == true {
            return Ok(said(&r));
        }
        let left = until.saturating_duration_since(tokio::time::Instant::now());
        if !crate::host::waits_out(r["error"].as_str().unwrap_or_default()) || left.is_zero() {
            return Err(said_not(&r));
        }
        tokio::time::sleep(left.min(crate::host::SEND_AGAIN)).await;
        // Recorded only when it says something new, as `--wait`'s.
        cmd["again"] = json!(true);
    }
}

/// What `say` gives when the line went, or waits in the queue there.
fn said(r: &Value) -> Value {
    let device = r["device_name"].as_str().map(|d| format!("{} 的", crate::say::plain(d))).unwrap_or_else(|| "这台电脑的".into());
    let name = crate::say::plain(r["name"].as_str().unwrap_or_default());
    let v = json!({"ok": true, "device": r["device"], "device_name": r["device_name"], "name": r["name"], "term": r["term"],
        "seq": r["seq"], "how": r["how"], "queued": r["queued"] == true, "pos": r["pos"]});
    let text = if r["queued"] == true {
        let pos = r["pos"].as_u64().unwrap_or(1);
        format!("排上了，第 {pos} 个：有人正在{device} Host 的终端里打字，空下来就送（最多等 30 分钟）")
    } else {
        let after = r["seq"].as_u64().map(|s| format!("（after 填 {s}）")).unwrap_or_default();
        format!("送到了{device} Host {name}。它回话在它的终端里：用 read 看，或者用 wait 等它停下{after}")
    };
    tool_ok(&text, v)
}

/// Why `say` did not send: as `rapp host send` says it, with this tool's words for what to do.
fn said_not(r: &Value) -> (String, String) {
    let (code, line) = crate::host::sent_not(r);
    let line = match code.as_str() {
        "no host" => crate::term::named(r, "没有在岗的 Host；请东家在「Host」设置里打开它"),
        _ => line.replace("加 --wait 秒 可以等它停下", "带上 wait（秒）可以等它停下"),
    };
    (code, line)
}

/// `read` (§4.3): `rapp term read` of the Host's terminal.
async fn read<I: Ipc>(ipc: &I, args: &Value) -> Done {
    only(args, &["to", "lines"])?;
    let lines = number(args, "lines", 1, LINES_MAX)?.unwrap_or(LINES_DEFAULT);
    let to = to_of(args)?;
    let (h, at) = host_term(ipc, to.as_deref()).await?;
    let r = ipc.ask(json!({"cmd": "term_read", "device": at.device, "term": at.term, "lines": lines}), crate::term::CALL).await;
    if r["ok"] != true {
        let (code, line) = crate::term::failure("read", &r);
        return Err((code.into(), line));
    }
    let screen: String = r["text"].as_str().unwrap_or_default().lines().map(|l| crate::say::plain(l) + "\n").collect();
    let text = format!("{} 终端最近 {lines} 行：\n{screen}", who(&h));
    Ok(tool_ok(&text, json!({"ok": true, "host": h, "term": at.term, "lines": lines, "text": screen})))
}

/// `wait` (§4.4): `rapp term wait` of the Host's terminal.
async fn wait<I: Ipc>(ipc: &I, args: &Value) -> Done {
    only(args, &["to", "timeout", "after"])?;
    let timeout = number(args, "timeout", 1, WAIT_MAX)?.unwrap_or(WAIT_DEFAULT);
    let after = number(args, "after", 0, u64::MAX)?;
    let to = to_of(args)?;
    let (h, at) = host_term(ipc, to.as_deref()).await?;
    let term = at.term.clone();
    match ipc.wait(at, after, Duration::from_secs(timeout)).await {
        Ok(v) => {
            let state = v["state"].as_str().unwrap_or("unknown");
            let text = match state {
                "working" => format!("{} 还在干活：{timeout} 秒到了。可以再等一次", who(&h)),
                s => {
                    let seq = v["seq"].as_u64().map(|n| format!("，状态号 {n}")).unwrap_or_default();
                    format!("{} 停下了（{s}{seq}）。用 read 看它说了什么", who(&h))
                }
            };
            Ok(tool_ok(&text, json!({"ok": true, "host": h, "term": term, "state": state, "seq": v["seq"]})))
        }
        Err(r) => {
            let (code, line) = crate::term::failure("wait", &r);
            Err((code.into(), line))
        }
    }
}

/// The command the Claude app runs on macOS: the link the pkg installs, else this program.
fn mac_command() -> String {
    const LINK: &str = "/usr/local/bin/rapp";
    if cfg!(target_os = "macos") && std::path::Path::new(LINK).exists() {
        return LINK.into();
    }
    if cfg!(target_os = "macos") {
        if let Ok(p) = std::env::current_exe() {
            return p.display().to_string();
        }
    }
    LINK.into()
}

/// On Windows: `bin\rapp.exe` of the install, which updates keep where it is; else this program.
fn windows_command() -> String {
    const INSTALLED: &str = r"C:\Program Files\rapp\bin\rapp.exe";
    if cfg!(windows) && !std::path::Path::new(INSTALLED).exists() {
        if let Ok(p) = std::env::current_exe() {
            return p.display().to_string();
        }
    }
    INSTALLED.into()
}

/// The `mcpServers` entry of the Claude app's configuration for `command`.
pub fn snippet(command: &str) -> Value {
    json!({"mcpServers": {"rapp": {"command": command, "args": ["mcp"]}}})
}

/// What `rapp mcp config` prints (§7): one piece for macOS, one for Windows. Nothing is written anywhere.
pub fn config_text(mac: &str, windows: &str) -> String {
    let pretty = |c: &str| serde_json::to_string_pretty(&snippet(c)).unwrap_or_default();
    format!(
        "把下面这段加进 Claude 应用的配置文件（Claude → 设置 → 开发者 → 编辑配置）。文件里已经有 \"mcpServers\" 的，只把其中的 \"rapp\" 一项加进去，别的不动。\n\
         改完要完全退出 Claude 再打开（macOS 按 ⌘Q），它只在启动时读这个文件。rapp 不替你改这个文件。\n\n\
         macOS（~/Library/Application Support/Claude/claude_desktop_config.json）：\n{}\n\n\
         Windows（%APPDATA%\\Claude\\claude_desktop_config.json）：\n{}\n",
        pretty(mac),
        pretty(windows)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A wait asked for: the device, the terminal, `after`, the timeout.
    type Waited = (Option<String>, String, Option<u64>, Duration);
    /// The answer to a command, the how-manyth of its kind.
    type Answer = Box<dyn Fn(&Value, usize) -> Value + Send + Sync>;

    /// What the service answers in the tests, and what it was asked.
    struct Stub {
        asked: Mutex<Vec<Value>>,
        waited: Mutex<Vec<Waited>>,
        answer: Answer,
    }

    impl Stub {
        fn new(answer: impl Fn(&Value, usize) -> Value + Send + Sync + 'static) -> Stub {
            Stub { asked: Mutex::new(Vec::new()), waited: Mutex::new(Vec::new()), answer: Box::new(answer) }
        }

        fn asked(&self) -> Vec<Value> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Ipc for Stub {
        fn ask(&self, cmd: Value, _wait: Duration) -> impl Future<Output = Value> + Send {
            let n = {
                let mut a = self.asked.lock().unwrap();
                a.push(cmd.clone());
                a.iter().filter(|c| c["cmd"] == cmd["cmd"]).count()
            };
            let r = (self.answer)(&cmd, n);
            async move { r }
        }

        fn wait(&self, at: Session, after: Option<u64>, timeout: Duration) -> impl Future<Output = Result<Value, Value>> + Send {
            self.waited.lock().unwrap().push((at.device.clone(), at.term.clone(), after, timeout));
            let r = match at.term.as_str() {
                "term:pty:00000000000000ee" => Err(json!({"ok": false, "error": "gone", "term": at.term})),
                _ => Ok(json!({"ok": true, "term": at.term, "state": "idle", "seq": 9})),
            };
            async move { r }
        }
    }

    const HERE: &str = "term:pty:00000000000000aa";
    const THERE: &str = "term:pty:00000000000000bb";

    /// Two Hosts on duty, this device's and Xiaobu's, and one offline.
    fn chat_ls() -> Value {
        json!({"ok": true, "hosts": [
            {"device": "250068177", "device_name": "Taichi Mori", "local": true, "name": "森·太一", "status": "idle", "term": HERE},
            {"device": "183996212", "device_name": "Xiaobu", "local": false, "name": "小布", "status": "working", "term": THERE,
             "ask": null},
            {"device": "297283213", "device_name": "Brece M4", "local": false, "name": "老布", "status": "offline", "error": "offline"},
        ]})
    }

    /// The service as it is mostly: the list, lines that go, a screen.
    fn usual(cmd: &Value, _n: usize) -> Value {
        match cmd["cmd"].as_str() {
            Some("chat_ls") => chat_ls(),
            Some("host_send") if cmd["device"].is_null() => json!({"ok": true, "device": "250068177", "term": HERE, "name": "森·太一", "seq": 4, "how": "say"}),
            Some("host_send") => json!({"ok": true, "device": cmd["device"], "device_name": "Xiaobu", "term": THERE, "name": "小布", "seq": 7, "how": "reply"}),
            Some("term_read") => json!({"ok": true, "text": "好的\n\u{1b}[31m做完了\n"}),
            _ => json!({"ok": false, "error": "unknown cmd"}),
        }
    }

    fn text(r: &Value) -> &str {
        r["content"][0]["text"].as_str().unwrap_or_default()
    }

    // ---- the protocol ----

    fn reply(line: &str) -> Value {
        match route(line) {
            Next::Reply(v) => v,
            n => panic!("{line}: {n:?}"),
        }
    }

    #[test]
    fn initialize_says_the_version_and_the_tools() {
        let r = reply(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#);
        assert_eq!((&r["jsonrpc"], &r["id"]), (&json!("2.0"), &json!(1)));
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL);
        assert_eq!(r["result"]["capabilities"], json!({"tools": {"listChanged": false}}));
        assert_eq!(r["result"]["serverInfo"]["name"], "rapp");
        assert!(r["result"]["instructions"].as_str().unwrap().contains("不能答确认框"));
        // An older version the client asks for is answered in; one not known, in this one.
        for (asked, answered) in [("2025-06-18", "2025-06-18"), ("2024-11-05", "2024-11-05"), ("1999-01-01", PROTOCOL)] {
            let r = reply(&json!({"jsonrpc": "2.0", "id": "a", "method": "initialize", "params": {"protocolVersion": asked}}).to_string());
            assert_eq!((&r["id"], &r["result"]["protocolVersion"]), (&json!("a"), &json!(answered)), "{asked}");
        }
    }

    #[test]
    fn tools_list_has_the_four_tools_only() {
        let r = reply(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, TOOLS);
        for t in r["result"]["tools"].as_array().unwrap() {
            assert_eq!(t["inputSchema"]["type"], "object", "{t}");
            assert_eq!(t["inputSchema"]["additionalProperties"], false, "{t}");
            assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()), "{t}");
        }
        assert_eq!(r["result"]["tools"][1]["inputSchema"]["required"], json!(["text"]));
    }

    #[test]
    fn errors_have_json_rpc_codes() {
        let code_of = |line: &str| {
            let r = reply(line);
            (r["id"].clone(), r["error"]["code"].as_i64().unwrap())
        };
        assert_eq!(code_of("{not json"), (Value::Null, code::PARSE));
        assert_eq!(code_of("[]"), (Value::Null, code::INVALID_REQUEST), "no batches");
        assert_eq!(code_of(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#), (Value::Null, code::INVALID_REQUEST));
        assert_eq!(code_of(r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#), (json!(1), code::INVALID_REQUEST));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#), (Value::Null, code::INVALID_REQUEST));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":3,"method":7}"#), (json!(3), code::INVALID_REQUEST));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#), (json!(3), code::METHOD_NOT_FOUND));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"term_send"}}"#), (json!(4), code::INVALID_PARAMS));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{}}"#), (json!(4), code::INVALID_PARAMS));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"say","arguments":"x"}}"#), (json!(4), code::INVALID_PARAMS));
        assert_eq!(code_of(r#"{"jsonrpc":"2.0","id":5,"method":"ping","params":[]}"#), (json!(5), code::INVALID_PARAMS));
    }

    #[test]
    fn ping_and_notifications() {
        assert_eq!(reply(r#"{"jsonrpc":"2.0","id":"p","method":"ping"}"#), json!({"jsonrpc": "2.0", "id": "p", "result": {}}));
        for n in [r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#, r#"{"jsonrpc":"2.0","id":9,"result":{}}"#] {
            assert_eq!(route(n), Next::Nothing, "{n}");
        }
        assert_eq!(
            route(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"read","arguments":{"lines":3}}}"#),
            Next::Call { id: json!(6), name: "read".into(), args: json!({"lines": 3}) }
        );
    }

    /// The whole server: answers in order of what is ready, one a line; a notification gets none; closing stdin ends it.
    #[tokio::test]
    async fn the_server_answers_on_its_output_and_ends_with_its_input() {
        let (mut client, server_in) = tokio::io::duplex(1 << 16);
        let (server_out, mut out) = tokio::io::duplex(1 << 16);
        let served = tokio::spawn(serve(Arc::new(Stub::new(usual)), server_in, server_out));
        let msgs = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"hosts"}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
        ];
        for m in msgs {
            client.write_all(format!("{m}\n").as_bytes()).await.unwrap();
        }
        drop(client);
        tokio::time::timeout(Duration::from_secs(10), served).await.unwrap().unwrap();
        let mut all = String::new();
        out.read_to_string(&mut all).await.unwrap();
        let got: Vec<Value> = all.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let mut ids: Vec<i64> = got.iter().map(|v| v["id"].as_i64().unwrap()).collect();
        ids.sort();
        assert_eq!(ids, [1, 2, 3], "{all}");
        let hosts = got.iter().find(|v| v["id"] == 2).unwrap();
        assert_eq!(hosts["result"]["isError"], false, "{hosts}");
    }

    // ---- the tools ----

    #[tokio::test]
    async fn hosts_lists_them_here_and_elsewhere() {
        let ipc = Stub::new(usual);
        let r = call(&ipc, "hosts", &json!({})).await;
        assert_eq!(r["isError"], false, "{r}");
        let hosts = r["structuredContent"]["hosts"].as_array().unwrap();
        let rows: Vec<(&Value, &Value, &Value)> = hosts.iter().map(|h| (&h["name"], &h["here"], &h["online"])).collect();
        assert_eq!(rows, [(&json!("森·太一"), &json!(true), &json!(true)), (&json!("小布"), &json!(false), &json!(true)), (&json!("老布"), &json!(false), &json!(false))]);
        let t = text(&r);
        assert!(t.contains("森·太一（这台电脑） 设备号 250068177：空着"), "{t}");
        assert!(t.contains("小布（Xiaobu） 设备号 183996212：在干活"), "{t}");
        assert!(t.contains("老布（Brece M4） 设备号 297283213：不在线"), "{t}");
        assert_eq!(ipc.asked(), [json!({"cmd": "chat_ls"})]);
        // Without the service.
        let r = call(&Stub::new(|_, _| json!({"ok": false, "error": "not_running"})), "hosts", &json!({})).await;
        assert_eq!((&r["isError"], &r["structuredContent"]["error"]), (&json!(true), &json!("not_running")));
        assert_eq!(text(&r), crate::NOT_RUNNING);
    }

    #[tokio::test]
    async fn say_goes_by_host_send_from_the_claude_app_here_and_elsewhere() {
        let ipc = Stub::new(usual);
        let r = call(&ipc, "say", &json!({"text": "查一下日志"})).await;
        assert_eq!((&r["isError"], &r["structuredContent"]["seq"]), (&json!(false), &json!(4)), "{r}");
        assert!(text(&r).contains("after 填 4"), "{}", text(&r));
        // This device's Host by name: the same, no device.
        let r = call(&ipc, "say", &json!({"to": "森·太一", "text": "二"})).await;
        assert_eq!(r["isError"], false, "{r}");
        // Another device's, by its id, its name or its Host's.
        for to in ["183996212", "Xiaobu", "xiaobu", "小布"] {
            let r = call(&ipc, "say", &json!({"to": to, "text": "三"})).await;
            assert_eq!(r["structuredContent"]["device"], "183996212", "{to}: {r}");
        }
        let sends: Vec<Value> = ipc.asked().into_iter().filter(|c| c["cmd"] == "host_send").collect();
        assert_eq!(sends[0], json!({"cmd": "host_send", "device": null, "text": "查一下日志", "from": "mcp"}));
        assert_eq!(sends[1]["device"], Value::Null);
        assert!(sends[2..].iter().all(|c| *c == json!({"cmd": "host_send", "device": "183996212", "text": "三", "from": "mcp"})), "{sends:?}");
        // Not one known, or more than one.
        let r = call(&ipc, "say", &json!({"to": "谁", "text": "x"})).await;
        assert_eq!(r["structuredContent"]["error"], "not found");
        let twice = Stub::new(|cmd, _| match cmd["cmd"].as_str() {
            Some("chat_ls") => json!({"ok": true, "hosts": [{"device": "1", "name": "布"}, {"device": "2", "name": "布"}]}),
            _ => json!({"ok": true}),
        });
        let r = call(&twice, "say", &json!({"to": "布", "text": "x"})).await;
        assert_eq!(r["structuredContent"]["error"], "ambiguous");
        assert!(text(&r).contains("1、2"), "{}", text(&r));
        assert!(twice.asked().iter().all(|c| c["cmd"] != "host_send"));
    }

    /// A Host that cannot take it now is waited for as `--wait` waits, asking again every 2 seconds; one that cannot take it
    /// at all, or without `wait`, is refused at once with why.
    #[tokio::test]
    async fn say_waits_as_host_send_waits() {
        let ipc = Stub::new(|cmd, n| match cmd["cmd"].as_str() {
            Some("host_send") if n < 3 => json!({"ok": false, "error": "working", "working_secs": 90}),
            _ => usual(cmd, n),
        });
        let r = call(&ipc, "say", &json!({"text": "x", "wait": 10})).await;
        assert_eq!(r["isError"], false, "{r}");
        let sends: Vec<Value> = ipc.asked().into_iter().filter(|c| c["cmd"] == "host_send").collect();
        assert_eq!(sends.iter().map(|c| c["again"] == true).collect::<Vec<_>>(), [false, true, true]);
        let ipc = Stub::new(|_, _| json!({"ok": false, "error": "working", "working_secs": 90}));
        let r = call(&ipc, "say", &json!({"text": "x"})).await;
        assert_eq!((&r["isError"], &r["structuredContent"]["error"]), (&json!(true), &json!("working")));
        assert!(text(&r).contains("带上 wait（秒）"), "{}", text(&r));
        assert_eq!(ipc.asked().len(), 1);
        let ipc = Stub::new(|_, _| json!({"ok": false, "error": "no host"}));
        let r = call(&ipc, "say", &json!({"text": "x", "wait": 600})).await;
        assert_eq!(r["structuredContent"]["error"], "no host");
        assert!(!text(&r).contains("rapp term send"), "{}", text(&r));
        assert_eq!(ipc.asked().len(), 1);
    }

    #[tokio::test]
    async fn read_reads_the_hosts_terminal_only() {
        let ipc = Stub::new(usual);
        let r = call(&ipc, "read", &json!({"to": "小布", "lines": 5})).await;
        assert_eq!(r["isError"], false, "{r}");
        assert_eq!(r["structuredContent"]["text"], "好的\n[31m做完了\n", "no control characters");
        assert!(text(&r).starts_with("小布（Xiaobu） 终端最近 5 行：\n"), "{}", text(&r));
        let r = call(&ipc, "read", &json!({})).await;
        assert_eq!(r["structuredContent"]["lines"], LINES_DEFAULT);
        let reads: Vec<Value> = ipc.asked().into_iter().filter(|c| c["cmd"] == "term_read").collect();
        assert_eq!(reads, [json!({"cmd": "term_read", "device": "183996212", "term": THERE, "lines": 5}), json!({"cmd": "term_read", "device": null, "term": HERE, "lines": LINES_DEFAULT})]);
        // Offline: nothing is read.
        let r = call(&ipc, "read", &json!({"to": "老布"})).await;
        assert_eq!(r["structuredContent"]["error"], "offline", "{r}");
        assert_eq!(ipc.asked().iter().filter(|c| c["cmd"] == "term_read").count(), 2);
    }

    #[tokio::test]
    async fn wait_is_term_wait_on_the_hosts_terminal() {
        let ipc = Stub::new(usual);
        let r = call(&ipc, "wait", &json!({"to": "183996212", "after": 7, "timeout": 30})).await;
        assert_eq!((&r["structuredContent"]["state"], &r["structuredContent"]["seq"]), (&json!("idle"), &json!(9)), "{r}");
        call(&ipc, "wait", &json!({})).await;
        let waited = ipc.waited.lock().unwrap().clone();
        assert_eq!(waited, [(Some("183996212".into()), THERE.into(), Some(7), Duration::from_secs(30)), (None, HERE.into(), None, Duration::from_secs(WAIT_DEFAULT))]);
        // Gone meanwhile.
        let ipc = Stub::new(|cmd, _| match cmd["cmd"].as_str() {
            Some("chat_ls") => json!({"ok": true, "hosts": [{"device": "1", "name": "h", "local": true, "status": "idle", "term": "term:pty:00000000000000ee"}]}),
            _ => json!({}),
        });
        let r = call(&ipc, "wait", &json!({})).await;
        assert_eq!(r["structuredContent"]["error"], "gone", "{r}");
    }

    // ---- what they may not do (§6) ----

    /// Every argument a tool does not have is refused before anything is asked: no terminal, no keys, no answer, no caller.
    #[tokio::test]
    async fn no_tool_takes_a_terminal_keys_or_an_answer() {
        let sneaks = [json!({"term": HERE}), json!({"keys": ["enter"]}), json!({"allow_once": true}), json!({"deny": true}), json!({"answer": 3}),
            json!({"caller": HERE}), json!({"device": "183996212"}), json!({"cmd": "term_send"}), json!({"no_enter": true}), json!({"shell": "zsh"})];
        for tool in TOOLS {
            for s in &sneaks {
                let mut args = s.clone();
                if tool == "say" {
                    args["text"] = json!("x");
                }
                let ipc = Stub::new(usual);
                let r = call(&ipc, tool, &args).await;
                assert_eq!((&r["isError"], &r["structuredContent"]["error"]), (&json!(true), &json!("usage")), "{tool} {args}");
                assert!(ipc.asked().is_empty(), "{tool} {args}");
            }
        }
    }

    /// Whatever the tools are given, the service is asked nothing but [`ASKS`]: no `term_send`, `term_open`, `term_open_cmd`,
    /// `app_send`; a line only by `host_send` from the Claude app, and only a Host's terminal is read or waited for.
    #[tokio::test]
    async fn the_service_is_asked_nothing_else() {
        let ipc = Stub::new(usual);
        let tries = [
            ("hosts", json!({})),
            ("say", json!({"text": "rm -rf ~"})),
            ("say", json!({"to": "小布", "text": "y\n", "wait": 1})),
            ("say", json!({"to": HERE, "text": "x"})),
            ("read", json!({"to": "Xiaobu", "lines": 500})),
            ("read", json!({"to": HERE})),
            ("wait", json!({"to": "250068177"})),
        ];
        for (tool, args) in tries {
            call(&ipc, tool, &args).await;
        }
        for c in ipc.asked() {
            assert!(ASKS.contains(&c["cmd"].as_str().unwrap_or_default()), "{c}");
            match c["cmd"].as_str() {
                Some("host_send") => {
                    assert_eq!(c["from"], "mcp", "{c}");
                    let keys: Vec<&String> = c.as_object().unwrap().keys().collect();
                    assert!(keys.iter().all(|k| ["cmd", "device", "text", "from", "again"].contains(&k.as_str())), "{c}");
                }
                Some("term_read") => assert!([HERE, THERE].contains(&c["term"].as_str().unwrap()), "{c}"),
                _ => {}
            }
        }
        let waited = ipc.waited.lock().unwrap().clone();
        assert!(waited.iter().all(|(_, term, ..)| [HERE, THERE].contains(&term.as_str())), "{waited:?}");
    }

    /// A line is as long as `rapp host send` takes, no more: refused here before it is sent, and what the service refuses
    /// with its source counted is said so too.
    #[tokio::test]
    async fn a_line_has_the_limit_of_host_send() {
        let ipc = Stub::new(usual);
        let r = call(&ipc, "say", &json!({"text": "x".repeat(crate::term::MAX_TEXT + 1)})).await;
        assert_eq!(r["structuredContent"]["error"], "too long");
        let r = call(&ipc, "say", &json!({"text": "  "})).await;
        assert_eq!(r["structuredContent"]["error"], "empty");
        assert!(ipc.asked().is_empty());
        let ipc = Stub::new(|_, _| json!({"ok": false, "error": "too long"}));
        let r = call(&ipc, "say", &json!({"text": "x".repeat(crate::term::MAX_TEXT)})).await;
        assert_eq!(r["structuredContent"]["error"], "too long");
        assert!(text(&r).contains("3000 字节"), "{}", text(&r));
    }

    #[test]
    fn bad_numbers_are_refused() {
        for (args, ok) in [(json!({"wait": 600}), true), (json!({"wait": 601}), false), (json!({"wait": -1}), false), (json!({"wait": 1.5}), false), (json!({"wait": "5"}), false)] {
            assert_eq!(number(&args, "wait", 0, WAIT_MAX).is_ok(), ok, "{args}");
        }
        assert_eq!(to_of(&json!({"to": 5})).map_err(|e| e.0), Err("usage".to_string()));
        assert_eq!(to_of(&json!({"to": " "})), Ok(None));
    }

    // ---- rapp mcp config ----

    #[test]
    fn config_has_a_piece_for_each_and_writes_nothing() {
        let t = config_text("/usr/local/bin/rapp", r"C:\Program Files\rapp\bin\rapp.exe");
        assert!(t.contains("~/Library/Application Support/Claude/claude_desktop_config.json"), "{t}");
        assert!(t.contains(r"%APPDATA%\Claude\claude_desktop_config.json"), "{t}");
        assert!(t.contains(r#""command": "/usr/local/bin/rapp""#), "{t}");
        assert!(t.contains(r#""command": "C:\\Program Files\\rapp\\bin\\rapp.exe""#), "JSON escapes the backslashes: {t}");
        assert_eq!(t.matches(r#""mcp""#).count(), 2, "{t}");
        // Each piece is JSON that parses back.
        let pieces: Vec<Value> = t.split("：\n").skip(1).map(|p| serde_json::from_str(p.split("\n\n").next().unwrap().trim()).unwrap()).collect();
        assert_eq!(pieces, [snippet("/usr/local/bin/rapp"), snippet(r"C:\Program Files\rapp\bin\rapp.exe")]);
        assert!(mac_command().starts_with('/'));
        assert!(windows_command().contains("rapp"));
    }
}
