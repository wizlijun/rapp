//! The session loop: one `serve` per connection, over any byte streams. The `rapp-session`
//! executable wires it to stdin/stdout; an in-process host can pass its own pipes.
mod output;
mod trace;
pub use output::Output;
pub use trace::trace_to;
use crate::{
    codec::Decoder,
    probe::PathProbe,
    protocol::{self as p, Incoming, Menu},
};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

fn event(out: &Output, value: Value) -> Result<()> {
    out.event(serde_json::to_vec(&value)?)
}
fn menus(items: &[Menu]) -> Vec<Value> {
    items
        .iter()
        .map(|m| {
            json!({"title":m.title,"enabled":m.flags&1!=0,"checked":m.flags&2!=0,
        "separator":m.flags&4!=0,"shortcut":m.key,"children":menus(&m.children)})
        })
        .collect()
}
fn number(v: &Value, key: &str) -> Result<u32> {
    v[key]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .with_context(|| format!("invalid {key}"))
}
fn float(v: &Value, key: &str) -> Result<f32> {
    let f = v[key].as_f64().context("missing coordinate")? as f32;
    ensure!(f.is_finite(), "invalid coordinate");
    Ok(f)
}
fn command(v: &Value) -> Result<Vec<u8>> {
    let id = || number(v, "window");
    Ok(match v["cmd"].as_str().context("missing command")? {
        "key" => {
            let code = u16::try_from(number(v, "keyCode")?)?;
            let mods = v["modifiers"].as_u64().context("invalid modifiers")?;
            if let Some(down) = v["down"].as_bool() {
                p::key(code, mods, down)
            } else {
                [p::key(code, mods, true), p::key(code, mods, false)].concat()
            }
        }
        "mouse" => {
            let kind = match v["kind"].as_str() {
                Some("down") => 0,
                Some("up") => 1,
                Some("drag") => 2,
                Some("move") => 3,
                _ => bail!("invalid mouse kind"),
            };
            p::mouse(
                kind,
                u8::from(v["button"] == "right"),
                id()?,
                float(v, "x")?,
                float(v, "y")?,
                number(v, "clicks")?.clamp(1, 3) as u8,
            )
        }
        "scroll" => p::scroll(
            id()?,
            float(v, "x")?,
            float(v, "y")?,
            float(v, "dx")?,
            float(v, "dy")?,
        ),
        "select_window" => p::id_packet(14, id()?),
        "close_window" => p::id_packet(15, id()?),
        "dismiss_cover" => p::dismiss_cover(number(v, "id")?),
        "unlock" => {
            let password = v["password"].as_str().context("missing password")?;
            ensure!(
                password.len() <= p::UNLOCK_PASSWORD_LIMIT,
                "password too long"
            );
            p::unlock(password)
        }
        "select_input" => {
            let id = v["id"].as_str().context("missing id")?;
            ensure!(id.len() <= 1024, "input source id too long");
            p::select_input(id)
        }
        "resize" => {
            let mut b = id()?.to_le_bytes().to_vec();
            b.extend((number(v, "w")?.clamp(1, 65535) as u16).to_le_bytes());
            b.extend((number(v, "h")?.clamp(1, 65535) as u16).to_le_bytes());
            p::packet(9, b)
        }
        "move" => {
            let mut b = id()?.to_le_bytes().to_vec();
            b.extend(float(v, "x")?.to_le_bytes());
            b.extend(float(v, "y")?.to_le_bytes());
            p::packet(16, b)
        }
        "set_stream" => {
            let mode = p::mode_number(v["mode"].as_str().context("missing mode")?)
                .context("invalid mode")?;
            let fps = number(v, "fps")?;
            // v15: 0 pauses the pictures (only here; a session always starts with them).
            ensure!([0, 1, 5, 15, 30].contains(&fps), "invalid fps");
            let pinned = v["pinned"].as_bool().unwrap_or(false);
            let focus = v["focus"].as_bool().unwrap_or(false);
            p::stream(mode, fps as u8, float(v, "density")?.clamp(0.01, 8.), pinned, focus)
        }
        "set_view" => {
            let window = id()?;
            let rect = p::Rect { x: float(v, "x")?, y: float(v, "y")?, w: float(v, "w")?, h: float(v, "h")? };
            ensure!(window == 0 || (rect.w > 0. && rect.h > 0.), "invalid view dimensions");
            p::set_view(window, rect)
        }
        "menu_pick" => {
            let path: Vec<u16> = v["path"]
                .as_array()
                .context("invalid menu path")?
                .iter()
                .map(|n| {
                    n.as_u64()
                        .and_then(|n| u16::try_from(n).ok())
                        .context("invalid menu index")
                })
                .collect::<Result<_>>()?;
            ensure!(path.len() <= 6, "menu path too deep");
            p::menu_pick(&path)
        }
        "text" => {
            let text = v["text"].as_str().context("missing text")?;
            ensure!(text.len() <= 1024 * 1024, "text too long");
            p::packet(5, text.as_bytes().to_vec())
        }
        "state_rules" => {
            let json = v["json"].as_str().context("missing json")?;
            ensure!(json.len() <= p::STATE_RULES_LIMIT, "state rules too large");
            p::state_rules(json)
        }
        // `clip_set`: the same, but the host only writes its clipboard (devices with the `clip_set` capability).
        cmd @ ("paste" | "clip_set") => {
            let mut b = number(v, "seq")?.to_le_bytes().to_vec();
            if let Some(text) = v["text"].as_str() {
                ensure!(text.len() < 60_000, "paste text must be under 60000 bytes");
                b.push(0);
                p::string(&mut b, text);
            } else {
                b.push(1);
                b.extend(number(v, "item")?.to_le_bytes());
            }
            p::packet(if cmd == "paste" { 20 } else { 45 }, b)
        }
        // `clip_hold`: text for the remote menu's "Paste", held by the host until a "Paste" item is clicked
        // (devices with the `clip_menu` capability); `text`'s body under type 46, "" drops what is held.
        "clip_hold" => {
            let text = v["text"].as_str().context("missing text")?;
            ensure!(text.len() < 60_000, "clip_hold text must be under 60000 bytes");
            p::packet(46, text.as_bytes().to_vec())
        }
        _ => bail!("unknown command"),
    })
}
pub fn run(mut input: impl BufRead + Send + 'static, out: &Output) -> Result<()> {
    let mut line = String::new();
    input.by_ref().take(1024 * 1024).read_line(&mut line)?;
    let start: Value = serde_json::from_str(&line)?;
    let port = u16::try_from(number(&start, "port")?)?;
    let address = p::Address::parse(
        &format!(
            "rapp://127.0.0.1:{port}/?mode={}&fps={}",
            start["mode"].as_str().unwrap_or("color16"),
            number(&start, "fps")?
        ),
        Some(start["token"].as_str().context("missing token")?.into()),
    )?;
    let mut socket =
        TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(8))?;
    socket.set_nodelay(true)?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    socket.write_all(&address.hello(float(&start, "density")?.clamp(0.01, 8.)))?;
    let writer = Arc::new(Mutex::new(socket.try_clone()?));
    let stdin_writer = writer.clone();
    let probe = Probe::new();
    let stdin_probe = probe.clone();
    std::thread::spawn(move || {
        loop {
            let mut line = String::new();
            match input.by_ref().take(2 * 1024 * 1024).read_line(&mut line) {
                Ok(n) if n > 0 && n < 2 * 1024 * 1024 => (),
                _ => break,
            }
            let result = (|| -> Result<()> {
                let v: Value = serde_json::from_str(&line)?;
                let packet = command(&v)?;
                // One whole packet per lock: acks from the read loop never interleave with it.
                stdin_writer.lock().unwrap().write_all(&packet)?;
                trace::record("input-written", format_args!("cmd={} kind={}",
                    v["cmd"].as_str().unwrap_or(""), v["kind"].as_str().unwrap_or("")));
                if is_input(&v) {
                    stdin_probe.input();
                }
                Ok(())
            })();
            if result.is_err() {
                break;
            }
        }
        let _ = stdin_writer.lock().unwrap().shutdown(Shutdown::Both);
    });
    let bytes = Arc::new(AtomicU64::new(0));
    let rate = bytes.clone();
    let frames = Arc::new(AtomicU64::new(0));
    let frame_rate = frames.clone();
    let traffic = out.clone();
    let (tick_probe, tick_writer) = (probe.clone(), writer.clone());
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if event(
            &traffic,
            json!({"event":"traffic","bytes":rate.swap(0,Ordering::Relaxed),"frames":frame_rate.swap(0,Ordering::Relaxed)}),
        )
        .is_err()
            || tick_probe.tick(&tick_writer, &traffic).is_err()
        {
            break;
        }
    });
    socket.set_read_timeout(Some(Duration::from_secs(15)))?;
    read_loop(&mut socket, &writer, out, &bytes, &frames, &probe)
}
/// Runs one session over `input` (start line, then one command per line) and `writer`
/// (length-prefixed events and frames). Tries to end with one `disconnected` event (it cannot when the writer has already failed).
pub fn serve(input: impl BufRead + Send + 'static, writer: impl Write + Send + 'static) {
    let (out, thread) = Output::spawn(writer);
    let reason = match run(input, &out) {
        Ok(()) => "closed".into(),
        Err(e) => format!("{e:#}"),
    };
    let _ = event(&out, json!({"event":"disconnected","reason":reason}));
    out.finish();
    let _ = thread.join();
}
/// Commands that are the user operating A: pings come faster for a while after them.
fn is_input(v: &Value) -> bool {
    matches!(v["cmd"].as_str(), Some("key" | "mouse" | "scroll" | "text" | "paste" | "clip_set" | "clip_hold" | "menu_pick"))
}
/// The whole-path probe, shared by the read loop, the 1 s tick and stdin. Pings start
/// once A said Ready: a pong must not come before it, and starting the app takes time.
#[derive(Clone)]
struct Probe(Arc<Mutex<(PathProbe, bool)>>, Instant);
impl Probe {
    fn new() -> Self {
        Probe(Arc::new(Mutex::new((PathProbe::default(), false))), Instant::now())
    }
    fn now(&self) -> f64 {
        self.1.elapsed().as_secs_f64()
    }
    fn ready(&self) {
        self.0.lock().unwrap().1 = true;
    }
    fn input(&self) {
        let now = self.now();
        self.0.lock().unwrap().0.input(now);
    }
    fn tick(&self, writer: &Mutex<TcpStream>, out: &Output) -> Result<()> {
        let now = self.now();
        let (ping, stalled) = match &mut *self.0.lock().unwrap() {
            (p, true) => p.tick(now),
            _ => return Ok(()),
        };
        if let Some(seq) = ping {
            // A failed write ends the session through the read loop; the tick goes on.
            let _ = writer.lock().unwrap().write_all(&p::ping(seq));
        }
        if let Some(on) = stalled {
            event(out, json!({"event":"stalled","on":on}))?;
        }
        Ok(())
    }
    /// Something arrived from A; for a pong, its round trip in ms when it answers the newest ping.
    fn received(&self, out: &Output, pong: Option<u32>) -> Result<()> {
        let now = self.now();
        let (back, rtt) = {
            let p = &mut self.0.lock().unwrap().0;
            (p.received(now), pong.and_then(|seq| p.pong(seq, now)))
        };
        if let Some(on) = back {
            event(out, json!({"event":"stalled","on":on}))?;
        }
        if let Some(ms) = rtt {
            event(out, json!({"event":"rtt","ms":ms}))?;
        }
        Ok(())
    }
}
fn read_loop(
    socket: &mut TcpStream,
    writer: &Mutex<TcpStream>,
    out: &Output,
    bytes: &AtomicU64,
    frames: &AtomicU64,
    probe: &Probe,
) -> Result<()> {
    let mut decoder = Decoder::default();
    let mut sequence = 0u64;
    let mut ready = false;
    loop {
        let (message, size) = p::read_message(socket)?;
        let received = Instant::now();
        bytes.fetch_add(size as u64, Ordering::Relaxed);
        let pong = if let Incoming::Pong(seq) = message { Some(seq) } else { None };
        probe.received(out, pong)?;
        match message {
            // Same words as the iOS session layer (EmbeddedSession.swift): the app keys 「拿回来」 and 「远端关闭了 app」 off this prefix.
            Incoming::Error(reason) => bail!("host says: {reason}"),
            Incoming::Ready(name, _, _) => {
                ensure!(!ready, "duplicate Ready");
                ready = true;
                socket.set_read_timeout(None)?;
                probe.ready();
                event(out, json!({"event":"ready","appName":name}))?;
            }
            _ if !ready => bail!("message before Ready"),
            Incoming::Frame {
                mode,
                region,
                width,
                height,
                flags,
                dx,
                dy,
                data,
            } => {
                sequence += 1;
                trace::record("received", format_args!("frame={sequence} w={width} h={height} flags={flags} bytes={size}"));
                let show = decoder.apply(mode, width, height, flags, dx, dy, &data)?;
                trace::record("decoded", format_args!("frame={sequence} show={show}"));
                let mut frame = Vec::with_capacity(24);
                frame.extend((width as u32).to_le_bytes());
                frame.extend((height as u32).to_le_bytes());
                for f in [region.x, region.y, region.w, region.h] {
                    frame.extend(f.to_le_bytes());
                }
                // Snapshot compact samples; the output thread expands only the
                // canvas it selects. Compressed deltas must all be applied.
                if show {
                    out.frame(frame.try_into().unwrap(), &decoder, sequence)?;
                }
                frames.fetch_add(1, Ordering::Relaxed);
                let ms = u16::try_from(received.elapsed().as_millis()).unwrap_or(u16::MAX);
                writer.lock().unwrap().write_all(&p::frame_ack(ms))?;
                trace::record("acked", format_args!("frame={sequence} processing_ms={ms}"));
            }
            Incoming::Windows(windows) => {
                let kinds = [
                    "normal", "dialog", "floating", "sheet", "popover", "menu", "tooltip",
                ];
                event(
                    out,
                    json!({"event":"windows","windows":windows.iter().map(|w|json!({"id":w.id,"parent":w.parent,"kind":kinds[w.kind as usize],"title":w.title,"x":w.rect.x,"y":w.rect.y,"w":w.rect.w,"h":w.rect.h,"titleBar":w.title_bar,"resizable":w.flags&1!=0,"focused":w.flags&2!=0,"texture":null,"visible":[0,0,1,1]})).collect::<Vec<_>>()}),
                )?;
            }
            Incoming::Menus(items) => event(out, json!({"event":"menu","items":menus(&items)}))?,
            Incoming::Clipboard {
                id,
                text,
                truncated,
                info,
            } => event(
                out,
                json!({"event":"clip","id":id,"text":text,"truncated":truncated,"info":info}),
            )?,
            Incoming::Pasted { seq, error } => {
                event(out, json!({"event":"paste_result","seq":seq,"error":error}))?
            }
            Incoming::InputBlocked(by) => event(out, json!({"event":"input_blocked","by":by}))?,
            Incoming::Weak(on) => event(out, json!({"event":"weak","on":on,"level":if on { 2 } else { 0 }}))?,
            Incoming::Saving(level) => event(out, json!({"event":"weak","on":level > 0,"level":level}))?,
            Incoming::Pong(_) => {}
            Incoming::InputSource { id, name, ascii } => event(
                out,
                json!({"event":"input_source","id":id,"name":name,"ascii":ascii}),
            )?,
            Incoming::FocusRegion { window, rects } => {
                let rects: Vec<_> = rects.iter().map(|r| [r.x, r.y, r.w, r.h]).collect();
                event(out, json!({"event":"focus","window":window,"rects":rects}))?
            }
            Incoming::ScreenLocked(locked) => {
                event(out, json!({"event":"screen_locked","locked":locked}))?
            }
            Incoming::Covered {
                id,
                name,
                bundle,
                dismissable,
            } => event(
                out,
                json!({"event":"covered","id":id,"name":name,"bundle":bundle,"dismissable":dismissable}),
            )?,
            Incoming::AppOpened { bundle, name } => {
                event(out, json!({"event":"app_opened","bundle":bundle,"name":name}))?
            }
            Incoming::AppState(json) => event(out, json!({"event":"app_state","json":json}))?,
            Incoming::SecureFocus(on) => event(out, json!({"event":"secure_focus","on":on}))?,
            // A paused session's picture changed: a frame for the activity lamp, nothing to ack.
            Incoming::Changed => {
                frames.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_rules_command() {
        assert_eq!(command(&json!({"cmd":"state_rules","json":"{}"})).unwrap(), p::state_rules("{}"));
        assert_eq!(command(&json!({"cmd":"state_rules","json":""})).unwrap(), p::state_rules(""));
        assert!(command(&json!({"cmd":"state_rules"})).is_err());
        assert!(command(&json!({"cmd":"state_rules","json":3})).is_err());
        let ok = "x".repeat(p::STATE_RULES_LIMIT);
        assert!(command(&json!({"cmd":"state_rules","json":ok})).is_ok());
        let big = "x".repeat(p::STATE_RULES_LIMIT + 1);
        assert!(command(&json!({"cmd":"state_rules","json":big})).is_err());
    }
    #[test]
    fn input_packets_match_host_protocol() {
        assert_eq!(
            command(&json!({"cmd":"resize","window":7,"w":640,"h":480})).unwrap(),
            p::packet(
                9,
                [
                    7u32.to_le_bytes().to_vec(),
                    640u16.to_le_bytes().to_vec(),
                    480u16.to_le_bytes().to_vec()
                ]
                .concat()
            )
        );
        assert_eq!(
            command(&json!({"cmd":"key","keyCode":0,"modifiers":1048576,"down":false})).unwrap(),
            p::key(0, 1 << 20, false)
        );
        assert_eq!(
            command(&json!({"cmd":"text","text":"你好"})).unwrap(),
            p::packet(5, "你好".as_bytes().to_vec())
        );
        assert_eq!(command(&json!({"cmd":"mouse","window":2,"kind":"drag","button":"left","x":1.5,"y":3.,"clicks":1})).unwrap(),p::mouse(2,0,2,1.5,3.,1));
        assert_eq!(
            command(&json!({"cmd":"paste","seq":7,"text":"你好"})).unwrap(),
            p::packet(
                20,
                [
                    7u32.to_le_bytes().to_vec(),
                    vec![0, 6, 0],
                    "你好".as_bytes().to_vec()
                ]
                .concat()
            )
        );
        assert_eq!(
            command(&json!({"cmd":"close_window","window":7})).unwrap(),
            p::packet(15, 7u32.to_le_bytes().to_vec())
        );
        // `clip_set` is `paste`'s body under type 45.
        assert_eq!(
            command(&json!({"cmd":"clip_set","seq":7,"text":"a"})).unwrap(),
            p::packet(45, [7u32.to_le_bytes().to_vec(), vec![0, 1, 0, b'a']].concat())
        );
        assert_eq!(
            command(&json!({"cmd":"select_input","id":""})).unwrap(),
            vec![30, 2, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            command(&json!({"cmd":"select_input","id":"com.apple.keylayout.ABC"})).unwrap(),
            [
                vec![30, 25, 0, 0, 0, 23, 0],
                b"com.apple.keylayout.ABC".to_vec()
            ]
            .concat()
        );
        assert_eq!(
            command(&json!({"cmd":"unlock","password":"ab"})).unwrap(),
            vec![35, 4, 0, 0, 0, 2, 0, b'a', b'b']
        );
        assert_eq!(
            command(&json!({"cmd":"dismiss_cover","id":412})).unwrap(),
            vec![38, 4, 0, 0, 0, 0x9c, 1, 0, 0]
        );
        assert_eq!(
            command(&json!({"cmd":"unlock","password":"x".repeat(1024)})).unwrap().len(),
            7 + 1024
        );
        assert_eq!(
            command(&json!({"cmd":"paste","seq":8,"item":9})).unwrap(),
            p::packet(
                20,
                [
                    8u32.to_le_bytes().to_vec(),
                    vec![1],
                    9u32.to_le_bytes().to_vec()
                ]
                .concat()
            )
        );
    }
    #[test]
    fn sf_261212_06_clip_hold_is_texts_body_under_type_46() {
        assert_eq!(
            command(&json!({"cmd":"clip_hold","text":"你好"})).unwrap(),
            p::packet(46, "你好".as_bytes().to_vec())
        );
        // Empty drops what the host holds.
        assert_eq!(command(&json!({"cmd":"clip_hold","text":""})).unwrap(), vec![46, 0, 0, 0, 0]);
        assert_eq!(command(&json!({"cmd":"clip_hold","text":"x".repeat(59_999)})).unwrap().len(), 5 + 59_999);
        assert!(is_input(&json!({"cmd":"clip_hold","text":"a"})));
    }
    #[test]
    fn set_stream_fps_zero_pauses() {
        assert_eq!(
            command(&json!({"cmd":"set_stream","mode":"color16","fps":0,"density":1.})).unwrap(),
            p::stream(2, 0, 1., false, false)
        );
        assert!(command(&json!({"cmd":"set_stream","mode":"color16","fps":2,"density":1.})).is_err());
    }
    #[test]
    fn malformed_commands_do_not_wrap_integer_fields() {
        for v in [
            json!({"cmd":"key","keyCode":65536,"modifiers":0}),
            json!({"cmd":"select_window","window":-1}),
            json!({"cmd":"menu_pick","path":[65536]}),
            json!({"cmd":"set_stream","mode":"color16","fps":256,"density":1.}),
            json!({"cmd":"mouse","kind":"invalid"}),
            json!({"cmd":"paste","seq":4294967296u64,"text":"x"}),
            json!({"cmd":"clip_set","seq":1,"text":"x".repeat(60000)}),
            json!({"cmd":"clip_hold","text":"x".repeat(60000)}),
            json!({"cmd":"clip_hold"}),
            json!({"cmd":"clip_hold","text":7}),
            json!({"cmd":"paste","seq":1,"text":"x".repeat(60000)}),
            json!({"cmd":"close_window","window":4294967296u64}),
            json!({"cmd":"close_window"}),
            json!({"cmd":"select_input"}),
            json!({"cmd":"select_input","id":3}),
            json!({"cmd":"select_input","id":"x".repeat(1025)}),
            json!({"cmd":"unlock"}),
            json!({"cmd":"unlock","password":7}),
            json!({"cmd":"unlock","password":"x".repeat(1025)}),
            json!({"cmd":"dismiss_cover"}),
            json!({"cmd":"dismiss_cover","id":-1}),
            json!({"cmd":"dismiss_cover","id":8589934592u64}),
        ] {
            assert!(command(&v).is_err());
        }
    }
    #[test]
    fn view_bridge_preserves_coordinates_and_rejects_invalid_regions() {
        let view = json!({"cmd":"set_view","window":12,"x":-2.5,"y":3.,"w":100.,"h":80.});
        assert_eq!(command(&view).unwrap(), p::set_view(12, p::Rect { x:-2.5, y:3., w:100., h:80. }));
        let mut invalid = view; invalid["w"] = json!(0);
        assert!(command(&invalid).is_err());
        invalid["window"] = json!(0);
        assert!(command(&invalid).is_ok());
        invalid["x"] = json!("NaN");
        assert!(command(&invalid).is_err());
    }
    #[test]
    fn set_stream_pinned() {
        let v = json!({"cmd":"set_stream","mode":"duogray","fps":1,"density":1.,"pinned":true});
        assert_eq!(command(&v).unwrap(), p::stream(3, 1, 1., true, false));
        let v = json!({"cmd":"set_stream","mode":"duogray","fps":1,"density":1.});
        assert_eq!(command(&v).unwrap(), p::stream(3, 1, 1., false, false));
    }
    #[test]
    fn set_stream_focus() {
        let v = json!({"cmd":"set_stream","mode":"duogray","fps":1,"density":1.,"focus":true});
        assert_eq!(command(&v).unwrap(), p::stream(3, 1, 1., false, true));
    }
    #[derive(Clone, Default)]
    struct Sink(Arc<std::sync::Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn tiny_frame(z: &mut flate2::Compress, full: bool, value: u8) -> Vec<u8> {
        // One 8x8 gray4 tile: count=1, index=0, kind 0 (solid), one sample byte.
        let body = [1, 0, 0, 0, 0, value];
        let mut data = Vec::with_capacity(64);
        z.compress_vec(&body, &mut data, flate2::FlushCompress::Sync).unwrap();
        let mut b = vec![0];
        for f in [0f32, 0., 8., 8.] {
            b.extend(f.to_le_bytes());
        }
        b.extend(8u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        if full {
            b.push(0x07);
        } else {
            b.push(0x06);
            b.extend([0u8; 8]);
        }
        b.extend(data);
        p::packet(4, b)
    }
    fn session_with_host() -> (Sink, std::net::TcpStream, std::thread::JoinHandle<Result<()>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (host, _) = listener.accept().unwrap();
        let writer = Arc::new(Mutex::new(socket.try_clone().unwrap()));
        let sink = Sink::default();
        let (out, _writer_thread) = Output::spawn(sink.clone());
        let thread = std::thread::spawn(move || {
            let (bytes, frames) = (AtomicU64::new(0), AtomicU64::new(0));
            socket.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            read_loop(&mut socket, &writer, &out, &bytes, &frames, &Probe::new())
        });
        (sink, host, thread)
    }
    fn ready() -> Vec<u8> {
        let mut b = Vec::new();
        p::string(&mut b, "app");
        b.extend(8u16.to_le_bytes());
        b.extend(8u16.to_le_bytes());
        p::packet(2, b)
    }
    #[test]
    fn acks_each_frame_over_loopback() {
        let (sink, mut host, thread) = session_with_host();
        let mut z = flate2::Compress::new(flate2::Compression::fast(), true);
        host.write_all(&ready()).unwrap();
        host.write_all(&tiny_frame(&mut z, true, 1)).unwrap();
        host.write_all(&tiny_frame(&mut z, false, 2)).unwrap();
        host.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        for _ in 0..2 {
            let mut ack = [0; 7];
            host.read_exact(&mut ack).unwrap();
            assert_eq!(ack[..5], [27, 2, 0, 0, 0]);
        }
        host.write_all(&p::packet(28, vec![1])).unwrap();
        wait_for(&sink, br#""event":"weak","level":2,"on":true"#);
        drop(host);
        assert!(thread.join().unwrap().is_err());
    }
    fn wait_for(sink: &Sink, needle: &[u8]) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !sink.0.lock().unwrap().windows(needle.len()).any(|w| w == needle) {
            assert!(std::time::Instant::now() < deadline, "no {}", String::from_utf8_lossy(needle));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn saving_levels_become_weak_events() {
        let (sink, mut host, thread) = session_with_host();
        host.write_all(&ready()).unwrap();
        host.write_all(&p::packet(33, vec![1])).unwrap();
        wait_for(&sink, br#""event":"weak","level":1,"on":true"#);
        host.write_all(&p::packet(33, vec![0])).unwrap();
        wait_for(&sink, br#""event":"weak","level":0,"on":false"#);
        drop(host);
        assert!(thread.join().unwrap().is_err());
    }
    #[test]
    fn probe_pings_after_ready_and_reports_the_round_trip() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let b = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut a, _) = listener.accept().unwrap();
        let writer = Mutex::new(b);
        let sink = Sink::default();
        let (out, _w) = Output::spawn(sink.clone());
        let probe = Probe::new();
        probe.tick(&writer, &out).unwrap();
        probe.ready();
        probe.tick(&writer, &out).unwrap();
        a.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut ping = [0; 9];
        a.read_exact(&mut ping).unwrap();
        // The first tick (before Ready) sent nothing: this is ping 1.
        assert_eq!(ping, [31, 4, 0, 0, 0, 1, 0, 0, 0]);
        probe.received(&out, Some(1)).unwrap();
        wait_for(&sink, br#""event":"rtt","ms":"#);
    }
    use std::path::Path;
    /// Splits the pipe format (u32 LE length, then that many bytes: kind byte + body).
    fn packets(b: &[u8]) -> Vec<Vec<u8>> {
        let mut v = Vec::new();
        let mut i = 0;
        while i + 4 <= b.len() {
            let n = u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            v.push(b[i + 4..i + 4 + n].to_vec());
            i += 4 + n;
        }
        v
    }

    #[test]
    fn serve_over_memory_ends_with_one_disconnected() {
        let sink = Sink::default();
        serve(&b"not json\n"[..], sink.clone());
        let all = packets(&sink.0.lock().unwrap());
        let events: Vec<_> = all.iter().filter(|p| p[0] == 0).collect();
        assert_eq!(events.len(), 1, "{all:?}");
        assert!(std::str::from_utf8(&events[0][1..]).unwrap().contains("\"event\":\"disconnected\""));
    }

    #[test]
    fn trace_to_keeps_the_first_dir() {
        let a = trace_to("/nonexistent/rapp-trace-a".into());
        let b = trace_to("/nonexistent/rapp-trace-b".into());
        assert_eq!(a, Path::new("/nonexistent/rapp-trace-a"));
        assert_eq!(b, a);
    }
}
