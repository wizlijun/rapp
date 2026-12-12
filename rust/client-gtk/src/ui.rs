#[path = "controls.rs"]
mod controls;
#[path = "focus.rs"]
mod focus;
#[path = "editor.rs"]
mod editor;
#[path = "candidates.rs"]
mod candidates;
#[path = "windows.rs"]
mod windows;
use anyhow::{bail, Context, Result};
use editor::Editor;
use glib::translate::IntoGlib;
use gtk::{cairo, gdk, gio, glib, prelude::*};
use rapp_client_core::transfer::{self, Cancel, Copy, Downloads};
use rapp_client_core::{
    clip_link::{self, ClipLink, Press, PushWay},
    clip_sync::{ClipKeys, ClipSync, PastePlan, RemoteCopyStep, Stamp, COPY_TOO_LONG_WHY},
    codec::Decoder,
    probe::PathProbe,
    geometry,
    protocol::{self as p, Address, Incoming, Menu, Rect, Window},
    stream,
};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    io::{BufRead, Write},
    net::{TcpStream, ToSocketAddrs},
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender},
        Arc,
    },
    time::{Duration, Instant},
};

enum Event {
    Focus,
    ClipPick(u32, serde_json::Value, Option<String>, bool),
    ClipFetched(Result<Copy>, bool),
    TransferProgress(String, u64, u64),
    PastePrepared(u32, Result<Vec<u8>>),
    Message(Incoming),
    Image(Vec<u8>, usize, usize, Rect),
    End(i32, String),
}
struct TextSend {
    seq: u32,
    text: String,
    window: Option<u32>,
    started: Instant,
    block: Option<u32>,
    waiting: bool,
}
type Shared = Rc<RefCell<State>>;
struct State {
    windows: Vec<Window>,
    region: Rect,
    surface: Option<cairo::ImageSurface>,
    gray_surface: Option<cairo::ImageSurface>,
    focus_regions: std::collections::HashMap<u32, Vec<Rect>>,
    smart: bool,
    redraw: bool,
    pinned: bool,
    probe: RefCell<PathProbe>,
    began: Instant,
    rtt: Option<u32>,
    saving: u8,
    input_ascii: bool,
    remote_secure: bool,
    tx: Option<SyncSender<Vec<u8>>>,
    pending_text: Option<TextSend>,
    send_queue: std::collections::VecDeque<(Option<u32>, Copy)>,
    next_seq: u32,
    upload: Option<Cancel>,
    download: Option<Cancel>,
    ready: bool,
    takeover_pending: bool,
    address: Option<Address>,
    finished: bool,
    send_failed: Cell<bool>,
    pointer: (f64, f64),
    pressed: Option<(u32, u8, u8)>,
    zoom: f64,
    focused: Option<u32>,
    mode: u8,
    fps: u8,
    density_choice: u32,
    last_stream: Option<(u8, u8, f32, bool, bool)>,
    geometry_changed: Instant,
    last_size: (i32, i32, i32),
    /// The clipboard with this remote machine (SF-261212-04): copies made there, pastes there, and the input that
    /// waits behind a paste.
    clip: RefCell<ClipLink>,
    /// A line for the person, shown by the next tick.
    notice: RefCell<Option<String>>,
}
impl State {
    /// Input for the remote. While a paste there is being decided it waits behind it, in order; pings do not.
    fn send(&self, bytes: Vec<u8>) {
        let bytes = if bytes.first() == Some(&31) {
            bytes
        } else {
            match self.clip.borrow_mut().input(bytes) {
                Some(b) => b,
                None => return,
            }
        };
        self.send_now(bytes);
    }
    fn send_now(&self, bytes: Vec<u8>) {
        if matches!(bytes.first(), Some(5 | 6 | 7 | 8 | 18 | 20)) {
            self.probe.borrow_mut().input(self.began.elapsed().as_secs_f64());
        }
        if let Some(tx) = &self.tx {
            // Bounded: an unresponsive peer cannot accumulate unlimited input or block GTK.
            if tx.try_send(bytes).is_err() {
                self.send_failed.set(true);
            }
        }
    }
    fn set_smart(&mut self, smart: bool) {
        self.smart = smart;
        self.redraw = true;
        self.focus_regions.clear();
        self.gray_surface = if smart { self.surface.as_ref().and_then(focus::grayscale) } else { None };
        self.last_stream = None;
    }
    // GTK 4.12 has no replacement for resolving a named theme colour.
    #[allow(deprecated)]
    fn paint(&self, widget: &gtk::DrawingArea, cr: &cairo::Context, surface: &cairo::ImageSurface) {
        let colour = widget.style_context().lookup_color("accent_color")
            .or_else(|| widget.style_context().lookup_color("theme_selected_bg_color"))
            .unwrap_or_else(|| widget.color());
        focus::paint(cr, surface, self.gray_surface.as_ref(), self.region, &self.windows, &self.focus_regions, &colour);
    }
    fn hit(&self, area: &gtk::DrawingArea, x: f64, y: f64, clamp: bool) -> Option<(u32, f32, f32)> {
        let (cx, cy) = geometry::zoom_point(
            self.region,
            area.width() as f64,
            area.height() as f64,
            self.zoom,
            x,
            y,
            clamp,
        )?;
        if let Some((id, _, _)) = self.pressed {
            let w = self.windows.iter().find(|w| w.id == id)?;
            return Some((
                id,
                (cx - w.rect.x).clamp(0., w.rect.w),
                (cy - w.rect.y).clamp(0., w.rect.h),
            ));
        }
        geometry::hit(&self.windows, cx, cy)
    }
}
fn emit(json_mode: bool, event: serde_json::Value) {
    if json_mode {
        println!("{event}");
        let _ = std::io::stdout().flush();
    }
}
fn connect(
    address: Address,
    events: SyncSender<Event>,
    bytes: Arc<AtomicU64>,
    initial_density: f32,
) -> SyncSender<Vec<u8>> {
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(128);
    let ack_tx = tx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<()> {
            let addresses = (address.host.as_str(), address.port)
                .to_socket_addrs()
                .context("cannot resolve host")?;
            let deadline = Instant::now() + Duration::from_secs(8);
            let mut socket = None;
            for addr in addresses {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                if let Ok(s) = TcpStream::connect_timeout(&addr, left) {
                    socket = Some(s);
                    break;
                }
            }
            let mut socket = socket.context("cannot connect to host within 8 seconds")?;
            socket.set_nodelay(true)?;
            socket.set_write_timeout(Some(Duration::from_secs(5)))?;
            socket.write_all(&address.hello(initial_density))?;
            let mut writer = socket.try_clone()?;
            let failure = events.clone();
            std::thread::spawn(move || {
                for packet in rx {
                    if let Err(e) = writer.write_all(&packet) {
                        let _ = failure.send(Event::End(1, format!("send failed: {e}")));
                        break;
                    }
                }
            });
            socket.set_read_timeout(Some(Duration::from_secs(15)))?;
            let mut ready = false;
            let mut decoder = Decoder::default();
            loop {
                let (message, size) = p::read_message(&mut socket)?;
                bytes.fetch_add(size as u64, Ordering::Relaxed);
                match message {
                    Incoming::Error(reason) => {
                        let code = if reason.starts_with("protocol version mismatch") {
                            5
                        } else {
                            1
                        };
                        let _ = events.send(Event::End(code, reason));
                        return Ok(());
                    }
                    Incoming::Ready(_, _, _) if ready => bail!("duplicate Ready"),
                    Incoming::Ready(_, _, _) => {
                        ready = true;
                        socket.set_read_timeout(None)?;
                        events.send(Event::Message(message))?;
                    }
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
                        if !ready {
                            bail!("frame before Ready");
                        }
                        let received = Instant::now();
                        if let Some(pixels) = decoder.decode(mode, width, height, flags, dx, dy, &data)? {
                            events.send(Event::Image(pixels, width, height, region))?;
                        }
                        let ms = u16::try_from(received.elapsed().as_millis()).unwrap_or(u16::MAX);
                        // Never drop an ack: the host pacer matches them FIFO, so a lost one desyncs it for
                        // good. Blocking here is back-pressure; it fails only when the writer has ended.
                        ack_tx.send(p::frame_ack(ms))?;
                    }
                    _ => {
                        if !ready {
                            bail!("metadata before Ready");
                        }
                        events.send(Event::Message(message))?;
                    }
                }
            }
        })();
        if let Err(e) = result {
            let _ = events.send(Event::End(1, format!("{e:#}")));
        }
    });
    tx
}

pub fn run() -> i32 {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let json_mode = args.iter().any(|a| a == "--json");
    if args.first().is_some_and(|a| a == "version") {
        if args.iter().skip(1).any(|a| a != "--json") {
            eprintln!("unexpected argument");
            return 2;
        }
        if json_mode {
            println!(
                "{}",
                json!({"version":env!("CARGO_PKG_VERSION"),"protocol":p::VERSION})
            );
        } else {
            println!(
                "rapp-client {} (Linux GTK, protocol {})",
                env!("CARGO_PKG_VERSION"),
                p::VERSION
            );
        }
        return 0;
    }
    let parsed = (|| -> Result<Option<Address>> {
        let mut url = None;
        let mut token = None;
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "connect" if url.is_none() => (),
                "--json" => (),
                "--token-env" => {
                    let name = it.next().context("--token-env needs a variable name")?;
                    token =
                        Some(std::env::var(name).context("token environment variable not set")?);
                }
                _ if a.starts_with('-') => bail!("unknown option {a}"),
                _ => {
                    if url.replace(a).is_some() {
                        bail!("give exactly one rapp:// address");
                    }
                }
            }
        }
        if json_mode && url.is_none() {
            bail!("--json requires a rapp:// address");
        }
        url.map(|u| Address::parse(u, token)).transpose()
    })();
    let address = match parsed {
        Ok(a) => a,
        Err(e) => {
            eprintln!("rapp-client: {e}");
            emit(
                json_mode,
                json!({"event":"exit","code":2,"reason":e.to_string()}),
            );
            return 2;
        }
    };
    let app = gtk::Application::builder()
        .application_id("com.rapp.client")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let status = Rc::new(Cell::new(0));
    let result = status.clone();
    app.connect_activate(move |app| build(app, address.clone(), json_mode, result.clone()));
    app.run_with_args::<&str>(&[]);
    status.get()
}

fn build(app: &gtk::Application, address: Option<Address>, json_mode: bool, status: Rc<Cell<i32>>) {
    let (events, rx) = mpsc::sync_channel(3);
    let bytes = Arc::new(AtomicU64::new(0));
    let state = Rc::new(RefCell::new(State {
        windows: vec![],
        region: Rect {
            x: 0.,
            y: 0.,
            w: 800.,
            h: 500.,
        },
        surface: None,
        gray_surface: None,
        focus_regions: Default::default(),
        smart: false,
        redraw: false,
        pinned: false,
        probe: RefCell::new(PathProbe::default()),
        began: Instant::now(),
        rtt: None,
        saving: 0,
        input_ascii: true,
        remote_secure: false,
        tx: None,
        pending_text: None,
        send_queue: Default::default(),
        next_seq: 1,
        upload: None,
        download: None,
        ready: false,
        takeover_pending: false,
        address: address.clone(),
        finished: false,
        send_failed: Cell::new(false),
        pointer: (0., 0.),
        pressed: None,
        zoom: 1.,
        focused: None,
        mode: address.as_ref().map_or(2, |a| a.mode),
        fps: address.as_ref().map_or(15, |a| a.fps),
        density_choice: 1,
        last_stream: None,
        geometry_changed: Instant::now(),
        last_size: (0, 0, 0),
        // This client learns neither the remote's system nor its capabilities: Mac keys (this client sends Ctrl
        // as ⌘, which every remote reads as its shortcut key) and no `clip_set` (an older host drops the link on it).
        clip: RefCell::new(ClipLink::new(ClipSync::new(), ClipKeys::Mac, false)),
        notice: RefCell::new(None),
    }));
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("rApp · 远程窗口")
        .default_width(1000)
        .default_height(720)
        .build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let header = gtk::HeaderBar::new();
    let title = gtk::Label::new(Some("rApp"));
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header.set_title_widget(Some(&title));
    let rate = gtk::MenuButton::builder()
        .label("0 KB/s")
        .has_frame(false)
        .tooltip_text("点击或右键调整画质、采集密度和帧率")
        .build();
    rate.set_visible(false);
    rate.add_css_class("caption");
    header.pack_end(&rate);
    window.set_titlebar(Some(&header));
    let menu_bar = gtk::PopoverMenuBar::from_model(None::<&gio::Menu>);
    root.append(&menu_bar);
    let connection = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let url = gtk::Entry::builder()
        .placeholder_text("rapp://主机地址/应用标识?mode=color16")
        .hexpand(true)
        .build();
    let token = gtk::PasswordEntry::builder()
        .placeholder_text("连接口令")
        .show_peek_icon(true)
        .build();
    let button = gtk::Button::with_label("连接");
    connection.append(&url);
    connection.append(&token);
    connection.append(&button);
    root.append(&connection);
    let info = gtk::Label::new(Some("输入主机地址与口令，或从 rApp 管理界面打开远程应用"));
    info.set_wrap(true);
    root.append(&info);
    let dismiss = gtk::Button::with_label("关掉遮挡窗口");
    dismiss.set_visible(false);
    let cover_id = Rc::new(Cell::new(None));
    let id = cover_id.clone();
    let s = state.clone();
    dismiss.connect_clicked(move |b| {
        if let Some(id) = id.take() {
            let s = s.borrow();
            if s.ready { s.send(p::dismiss_cover(id)); }
        }
        b.set_visible(false);
    });
    root.append(&dismiss);
    let area = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    let viewport = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .child(&area)
        .build();
    root.append(&viewport);
    let controls = controls::Controls::new(&window, app, &state, &area, &viewport, json_mode);
    rate.set_menu_model(Some(&controls.stream_menu));
    let right = gtk::GestureClick::new();
    right.set_button(3);
    let rate_button = rate.clone();
    right.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        if let Some(popover) = rate_button.popover() {
            popover.popup();
        }
    });
    rate.add_controller(right);
    let local_menu = gio::Menu::new();
    local_menu.append_submenu(Some("rApp"), &controls.app_menu);
    menu_bar.set_menu_model(Some(&local_menu));
    let entry = Editor::new();
    root.append(&entry.chips());
    root.append(&entry.error_label());
    let input = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    entry.set_hexpand(true);
    let copy = gtk::Button::with_label("复制");
    copy.set_tooltip_text(Some("复制远端选中的文字到本地剪贴板（v5）"));
    let send = gtk::Button::with_label("发送 ⏎");
    send.set_sensitive(false);
    let editor_scroll = gtk::ScrolledWindow::builder()
        .min_content_height(60)
        .max_content_height(180)
        .propagate_natural_height(true)
        .hexpand(true)
        .build();
    editor_scroll.set_child(Some(&*entry));
    input.append(&entry.with_candidates(&editor_scroll));
    let attach = gtk::Button::with_label("附件");
    let editor_for_attach = entry.clone();
    let window_for_attach = window.clone();
    attach.connect_clicked(move |_| editor_for_attach.attach(&window_for_attach));
    input.append(&attach);
    let cancel = gtk::Button::with_label("取消传输");
    let state_for_cancel = state.clone();
    cancel.connect_clicked(move |_| {
        let s = state_for_cancel.borrow();
        if let Some(c) = &s.upload {
            c.cancel();
        }
        if let Some(c) = &s.download {
            c.cancel();
        }
    });
    input.append(&cancel);
    input.append(&copy);
    input.append(&send);
    root.append(&input);
    let s = state.clone();
    copy.connect_clicked(move |_| {
        if let Some(id) = s.borrow().focused {
            s.borrow().send(p::id_packet(14, id));
        }
        tap_key(&s, u32::MAX, 8, 1 << 20);
    });
    let e = entry.clone();
    send.connect_clicked(move |_| {
        e.emit_activate();
        e.grab_focus();
    });
    let send_button = send.clone();
    entry.connect_changed(move |entry| send_button.set_sensitive(!entry.secure() && entry.has_content()));
    window.set_child(Some(&root));
    let s = state.clone();
    area.set_draw_func(move |widget, cr, w, h| {
        cr.set_source_rgb(0.06, 0.06, 0.07);
        let _ = cr.paint();
        let s = s.borrow();
        if let Some(surface) = &s.surface {
            let (x, y, z) = geometry::zoom_placement(s.region, w as f64, h as f64, s.zoom);
            let _ = cr.save();
            cr.translate(x, y);
            cr.scale(
                z * s.region.w as f64 / surface.width() as f64,
                z * s.region.h as f64 / surface.height() as f64,
            );
            s.paint(widget, cr, surface);
            let _ = cr.restore();
        }
    });
    let a = app.clone();
    let s = state.clone();
    window.connect_close_request(move |_| {
        finish(&a, &s, json_mode, 0, "quit");
        glib::Propagation::Proceed
    });
    install_input(&area, &entry, app, &state, json_mode, events.clone());
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let a = app.clone();
    let s = state.clone();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if mods.contains(gdk::ModifierType::CONTROL_MASK) && key.to_lower() == gdk::Key::q {
            finish(&a, &s, json_mode, 0, "quit");
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    let (a, s) = (app.clone(), state.clone());
    window.connect_is_active_notify(move |_| active_changed(&a, &s));
    let s = state.clone();
    let ev = events.clone();
    let meter = bytes.clone();
    let inf = info.clone();
    let panel = connection.clone();
    window.present();
    let connection_window = window.clone();
    let state_for_connect = state.clone();
    let menu_controls = controls.clone();
    button.connect_clicked(move |_| {
        match Address::parse(url.text().as_str(), Some(token.text().to_string())) {
            Ok(address) => {
                let mut s = s.borrow_mut();
                s.address = Some(address.clone());
                s.mode = address.mode;
                s.fps = address.fps;
                let backing = connection_window
                    .surface()
                    .map_or(connection_window.scale_factor() as f64, |surface| {
                        surface.scale()
                    });
                let density = stream::capture_density(s.zoom, backing, s.density_choice);
                s.last_stream = Some((address.mode, address.fps, density, s.pinned, s.smart));
                s.tx = Some(connect(address, ev.clone(), meter.clone(), density));
                drop(s);
                menu_controls.sync(&state_for_connect);
                panel.set_visible(false);
                inf.set_text("正在连接…");
            }
            Err(e) => inf.set_text(&e.to_string()),
        }
    });
    if let Some(address) = address {
        connection.set_visible(false);
        info.set_text("正在连接…");
        let mut s = state.borrow_mut();
        let backing = window
            .surface()
            .map_or(window.scale_factor() as f64, |surface| surface.scale());
        let density = stream::capture_density(s.zoom, backing, s.density_choice);
        s.last_stream = Some((address.mode, address.fps, density, s.pinned, s.smart));
        s.tx = Some(connect(address, events.clone(), bytes.clone(), density));
    }
    if json_mode {
        let ev = events.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                let Ok(command) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                match command["cmd"].as_str() {
                    Some("quit") => {
                        let _ = ev.send(Event::End(0, "quit".into()));
                        return;
                    }
                    Some("focus") if ev.send(Event::Focus).is_err() => return,
                    _ => (),
                }
            }
            let _ = ev.send(Event::End(0, "stdin closed".into()));
        });
    }
    window.present();
    let app = app.clone();
    let mut last_rate = Instant::now();
    let mut notice_deadline = None;
    let downloads = Downloads::default();
    let mut native_windows = windows::Windows::new(&app, &state, &entry, &window, json_mode);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        if state.borrow().finished {
            return glib::ControlFlow::Break;
        }
        if state.borrow().send_failed.get() {
            status.set(1);
            finish(&app, &state, json_mode, 1, "connection input queue stalled");
            return glib::ControlFlow::Break;
        }
        if let Some(text) = state.borrow().notice.take() {
            info.set_text(&text);
            info.set_visible(true);
            notice_deadline = Some(Instant::now() + Duration::from_secs(3));
        }
        for _ in 0..4 {
            let Ok(event) = rx.try_recv() else {
                break;
            };
            if matches!(&event, Event::Message(_) | Event::Image(..)) {
                let s = state.borrow();
                if s.probe.borrow_mut().received(s.began.elapsed().as_secs_f64()).is_some() {
                    emit(json_mode, json!({"event":"stalled","on":false}));
                }
            }
            match event {
                Event::Focus => {
                    window.unminimize();
                    window.present();
                    entry.grab_focus();
                }
                Event::End(code, reason) => {
                    {
                        let s = state.borrow();
                        if let Some(c) = &s.upload {
                            c.cancel();
                        }
                        if let Some(c) = &s.download {
                            c.cancel();
                        }
                    }
                    if state.borrow().takeover_pending {
                        continue;
                    }
                    if !json_mode {
                        if let Some(notice) = p::takeover_notice(&reason) {
                            offer_take_back(&window, &app, &state, &status, notice, reason);
                            continue;
                        }
                    }
                    status.set(code);
                    finish(&app, &state, json_mode, code, &reason);
                    return glib::ControlFlow::Break;
                }
                Event::Message(Incoming::Ready(name, w, h)) => {
                    window.set_title(Some(&format!("{name} · rApp")));
                    title.set_text(&name);
                    info.set_visible(false);
                    rate.set_visible(true);
                    state.borrow_mut().ready = true;
                    controls.sync(&state);
                    emit(
                        json_mode,
                        json!({"event":"ready","width":w,"height":h,"title":name}),
                    );
                    entry.grab_focus();
                }
                Event::Message(Incoming::Windows(table)) => {
                    emit(json_mode, json!({"event":"windows","count":table.len()}));
                    if table.is_empty() {
                        info.set_visible(true);
                        info.set_text("没有打开的远程窗口，可通过上方应用菜单新建");
                        state.borrow_mut().surface = None;
                        area.queue_draw();
                    } else {
                        if notice_deadline.is_none() {
                            info.set_visible(false);
                        }
                    }
                    {
                        let mut s = state.borrow_mut();
                        s.focused = table
                            .iter()
                            .find(|w| w.flags & 2 != 0 && w.kind <= 2)
                            .or_else(|| table.iter().find(|w| w.kind <= 2))
                            .map(|w| w.id);
                        let keep: std::collections::HashSet<_> = table.iter().filter(|w| s.windows.iter().any(|old|
                            old.id == w.id && old.rect.w == w.rect.w && old.rect.h == w.rect.h)).map(|w| w.id).collect();
                        s.focus_regions.retain(|id, _| keep.contains(id));
                        s.redraw = true; // Clear stale masks even when the host has no new pixels.
                        s.windows = table;
                    }
                    viewport.set_visible(!state.borrow().windows.iter().any(|w| w.kind <= 2));
                    native_windows.sync();
                    controls.sync(&state);
                }
                Event::Message(Incoming::Menus(items)) => {
                    let (model, group) = menus(&items, &state);
                    window.insert_action_group("remote", Some(&group));
                    model.prepend_submenu(Some("rApp"), &controls.app_menu);
                    menu_bar.set_menu_model(Some(&model));
                }
                Event::Message(Incoming::Clipboard {
                    id,
                    text,
                    truncated,
                    info: clip_info,
                }) => {
                    // 0: copied there, the content not sent (a password): nothing to list.
                    if id != 0 {
                        controls.add_clip(id, text.clone(), truncated, clip_info, events.clone());
                    }
                    // SF-261212-04: written here only when it is the person's copy; never on its own.
                    let cb = gtk::prelude::WidgetExt::display(&window).clipboard();
                    let copy = state.borrow().clip.borrow_mut().remote_copy(text.as_deref(), truncated);
                    let said = match (copy.step, text) {
                        (RemoteCopyStep::Ignore, _) => None,
                        (RemoteCopyStep::Write, Some(text)) => {
                            cb.set_text(&text);
                            let stamp = Some(clip_link::local_stamp(&[], Some(&text)));
                            state.borrow().clip.borrow_mut().settled(copy.ticket, stamp);
                            Some("远程文字已复制到本地剪贴板")
                        }
                        (step, _) => {
                            let s = state.clone();
                            glib::spawn_future_local(async move {
                                let stamp = read_local(&cb).await.stamp;
                                s.borrow().clip.borrow_mut().settled(copy.ticket, stamp);
                            });
                            if step == RemoteCopyStep::TooLong {
                                Some(COPY_TOO_LONG_WHY)
                            } else {
                                (id != 0).then_some("已收到远程剪贴板，可在“A 的剪贴板”中取用")
                            }
                        }
                    };
                    if let Some(said) = said {
                        info.set_text(said);
                        info.set_visible(true);
                        notice_deadline = Some(Instant::now() + Duration::from_secs(3));
                    }
                }
                Event::Message(Incoming::InputBlocked(by)) => {
                    info.set_text(&p::input_blocked_notice(&by));
                    info.set_visible(true);
                    notice_deadline = Some(Instant::now() + Duration::from_secs(1));
                    emit(json_mode, json!({"event":"input_blocked","by":by}));
                }
                Event::Message(Incoming::FocusRegion { window, rects }) => {
                    let mut s = state.borrow_mut();
                    if s.smart && s.windows.iter().any(|w| w.id == window) {
                        emit(json_mode, json!({"event":"focus","window":window,"rects":rects.iter().map(|r|[r.x,r.y,r.w,r.h]).collect::<Vec<_>>()}));
                        s.focus_regions.insert(window, rects);
                        area.queue_draw();
                        drop(s);
                        native_windows.redraw();
                    }
                }
                Event::Message(Incoming::Weak(on)) => {
                    state.borrow_mut().saving = if on { 2 } else { 0 };
                    emit(json_mode, json!({"event":"weak","level":if on { 2 } else { 0 }}));
                }
                Event::Message(Incoming::Saving(level)) => {
                    state.borrow_mut().saving = level;
                    emit(json_mode, json!({"event":"weak","level":level}));
                }
                Event::Message(Incoming::Pong(seq)) => {
                    let mut s = state.borrow_mut();
                    let now = s.began.elapsed().as_secs_f64();
                    let ms = s.probe.borrow_mut().pong(seq, now);
                    if let Some(ms) = ms {
                        s.rtt = Some(ms);
                        emit(json_mode, json!({"event":"rtt","ms":ms}));
                    }
                }
                Event::Message(Incoming::InputSource { id, name, ascii }) => {
                    emit(json_mode, json!({"event":"input_source","id":id,"name":name,"ascii":ascii}));
                    state.borrow_mut().input_ascii = ascii;
                }
                Event::Message(Incoming::Covered { id, name, bundle, dismissable }) => {
                    let name = rapp_net::log::clean_name(if name.is_empty() { &bundle } else { &name });
                    cover_id.set(dismissable.then_some(id));
                    dismiss.set_visible(dismissable);
                    info.set_text(&format!("A 上「{name}」的弹窗挡住了点击；请打开「桌面」处理"));
                    info.set_visible(true);
                    notice_deadline = Some(Instant::now() + Duration::from_secs(8));
                }
                Event::Message(Incoming::AppOpened { bundle, name }) => {
                    let name = rapp_net::log::clean_name(if name.is_empty() { &bundle } else { &name });
                    cover_id.set(None);
                    dismiss.set_visible(false);
                    info.set_text(&format!("A 上打开了「{name}」"));
                    info.set_visible(true);
                    notice_deadline = Some(Instant::now() + Duration::from_secs(8));
                }
                Event::Message(Incoming::SecureFocus(secure)) => {
                    {
                        let mut s = state.borrow_mut();
                        s.remote_secure = secure;
                        if secure {
                            if let Some(cancel) = s.upload.take() { cancel.cancel(); }
                            s.pending_text = None;
                            s.send_queue.clear();
                        }
                    }
                    entry.set_secure(secure);
                    attach.set_sensitive(!secure);
                    send.set_sensitive(!secure && entry.has_content());
                    emit(json_mode, json!({"event":"secure_focus","on":secure}));
                }
                Event::Message(Incoming::ScreenLocked(locked)) => {
                    if locked {
                        info.set_text("远程电脑已锁屏，鼠标和键盘只能操作锁屏界面；请打开「桌面」输入密码解锁");
                        info.set_visible(true);
                        notice_deadline = None;
                    } else if !state.borrow().windows.is_empty() {
                        info.set_visible(false);
                    }
                    emit(json_mode, json!({"event":"screen_locked","locked":locked}));
                }
                Event::TransferProgress(name, done, total) => {
                    info.set_text(&format!(
                        "{name} {}%",
                        done.saturating_mul(100).checked_div(total).unwrap_or(100)
                    ));
                    info.set_visible(true);
                    notice_deadline = Some(Instant::now() + Duration::from_secs(5));
                }
                Event::ClipPick(id, clip_info, text, insert) => {
                    let mut s = state.borrow_mut();
                    if !s.ready || s.download.is_some() {
                        continue;
                    }
                    let Some(address) = s.address.clone() else {
                        continue;
                    };
                    let cancel = Cancel::default();
                    s.download = Some(cancel.clone());
                    let events = events.clone();
                    let downloads = downloads.clone();
                    std::thread::spawn(move || {
                        let root = downloads_dir();
                        let result = downloads.fetch(
                            &address,
                            id,
                            &clip_info,
                            text,
                            &root,
                            &cancel,
                            |name, done, total| {
                                let _ = events.send(Event::TransferProgress(
                                    format!("下载 {name}"),
                                    done,
                                    total,
                                ));
                            },
                        );
                        let _ = events.send(Event::ClipFetched(result, insert));
                    });
                }
                Event::ClipFetched(result, insert) => {
                    state.borrow_mut().download = None;
                    match result {
                        Ok(copy) if state.borrow().ready => {
                            if insert {
                                entry.insert(copy);
                                entry.grab_focus();
                            } else if let Err(e) = editor::write_clipboard(
                                &gtk::prelude::WidgetExt::display(&window).clipboard(),
                                &copy,
                            ) {
                                info.set_text(&format!("复制没成功：{e}"));
                                info.set_visible(true);
                            }
                        }
                        Err(e) => {
                            info.set_text(&format!("取用没成功：{e}"));
                            info.set_visible(true);
                            notice_deadline = Some(Instant::now() + Duration::from_secs(5));
                        }
                        _ => {}
                    }
                }
                Event::PastePrepared(seq, result) => {
                    let mut s = state.borrow_mut();
                    s.upload = None;
                    if let Some(pending) = &s.pending_text {
                        if pending.seq == seq {
                            match result {
                                Ok(packet) => {
                                    if let Some(id) = pending.window {
                                        s.send(p::id_packet(14, id));
                                    }
                                    s.send(packet);
                                    if let Some(pending) = s.pending_text.as_mut() {
                                        pending.waiting = true;
                                        pending.started = Instant::now();
                                    }
                                }
                                Err(error) => {
                                    s.pending_text = None;
                                    s.send_queue.clear();
                                    info.set_text(&format!("发送没成功：{error}"));
                                    info.set_visible(true);
                                    notice_deadline = Some(Instant::now() + Duration::from_secs(5));
                                }
                            }
                        }
                    }
                }
                Event::Message(Incoming::Pasted { seq, error }) => {
                    if let Some(why) = state.borrow().clip.borrow_mut().answered(seq, &error) {
                        tell(&state, why);
                    }
                    let pending = {
                        let mut s = state.borrow_mut();
                        if s.pending_text.as_ref().is_some_and(|p| p.seq == seq) {
                            s.pending_text.take()
                        } else {
                            None
                        }
                    };
                    let Some(pending) = pending else { continue };
                    if error.is_empty() {
                        if let Some(id) = pending.block {
                            entry.remove(id);
                        } else {
                            let current = entry.text();
                            if let Some(rest) = current.strip_prefix(&pending.text) {
                                entry.set_text(rest);
                            }
                        }
                        let more = !state.borrow().send_queue.is_empty();
                        if more {
                            entry.emit_activate();
                        }
                    } else {
                        state.borrow_mut().send_queue.clear();
                        info.set_visible(true);
                        notice_deadline = Some(Instant::now() + Duration::from_secs(3));
                        info.set_text(&error);
                    }
                }
                Event::Image(pixels, w, h, region) => {
                    match cairo::ImageSurface::create_for_data(
                        pixels,
                        cairo::Format::Rgb24,
                        w as i32,
                        h as i32,
                        w as i32 * 4,
                    ) {
                        Ok(surface) => {
                            let mut s = state.borrow_mut();
                            s.gray_surface = if s.smart { focus::grayscale(&surface) } else { None };
                            s.surface = Some(surface);
                            if s.region != region {
                                s.geometry_changed = Instant::now();
                            }
                            s.region = region;
                            area.queue_draw();
                            drop(s);
                            native_windows.redraw();
                        }
                        Err(e) => {
                            status.set(1);
                            finish(&app, &state, json_mode, 1, &e.to_string());
                            return glib::ControlFlow::Break;
                        }
                    }
                }
                _ => (),
            }
        }
        if last_rate.elapsed() >= Duration::from_secs(1) {
            {
                let s = state.borrow();
                if s.ready {
                    let (ping, change) = s.probe.borrow_mut().tick(s.began.elapsed().as_secs_f64());
                    if let Some(seq) = ping { s.send(p::ping(seq)); }
                    if let Some(on) = change { emit(json_mode, json!({"event":"stalled","on":on})); }
                    let status = if s.probe.borrow().stalled() { "连接等待" }
                        else if s.saving == 2 { "弱网" } else if s.saving == 1 { "省流" } else { "连接正常" };
                    let label = format!("{status}{}", s.rtt.map(|ms| format!(" · {ms} ms")).unwrap_or_default());
                    rate.set_tooltip_text(Some(&label));
                    controls.set_network_status(&label);
                }
            }
            rate.set_label(&stream::rate(
                bytes.swap(0, Ordering::Relaxed),
                last_rate.elapsed().as_secs_f64(),
            ));
            last_rate = Instant::now();
        }
        if !state.borrow().takeover_pending
            && notice_deadline.is_some_and(|deadline| Instant::now() >= deadline)
        {
            notice_deadline = None;
            cover_id.set(None);
            dismiss.set_visible(false);
            if !state.borrow().windows.is_empty() {
                info.set_visible(false);
            }
        }
        let mut s = state.borrow_mut();
        if s.pending_text
            .as_ref()
            .is_some_and(|p| p.waiting && p.started.elapsed() >= Duration::from_secs(30))
        {
            s.pending_text = None;
            s.send_queue.clear();
            info.set_text("未收到 A 的确认，请检查远端内容后再重试");
            info.set_visible(true);
            notice_deadline = Some(Instant::now() + Duration::from_secs(5));
        }
        drop(s);
        let redraw = std::mem::take(&mut state.borrow_mut().redraw);
        if redraw { area.queue_draw(); native_windows.redraw(); }
        native_windows.update_zoom();
        let mut s = state.borrow_mut();
        copy.set_sensitive(s.ready);
        send.set_sensitive(s.ready && s.pending_text.is_none() && entry.has_content());
        let content_width = (s.region.w as f64 * s.zoom).ceil().clamp(1., 65535.) as i32;
        let content_height = (s.region.h as f64 * s.zoom).ceil().clamp(1., 65535.) as i32;
        if area.content_width() != content_width {
            area.set_content_width(content_width);
        }
        if area.content_height() != content_height {
            area.set_content_height(content_height);
        }
        let size = (area.width(), area.height(), area.scale_factor());
        if size != s.last_size {
            s.last_size = size;
            s.geometry_changed = Instant::now();
        }
        if s.ready && s.geometry_changed.elapsed() > Duration::from_millis(300) {
            let backing = area
                .native()
                .and_then(|n| n.surface())
                .map_or(size.2 as f64, |surface| surface.scale());
            let density = stream::capture_density(s.zoom, backing, s.density_choice);
            let next = (s.mode, s.fps, density, s.pinned, s.smart);
            if stream::changed(s.last_stream.map(|s| (s.0, s.1, s.2)), (next.0, next.1, next.2))
                || s.last_stream.is_none_or(|old| old.3 != next.3 || old.4 != next.4) {
                s.send(p::stream(next.0, next.1, next.2, next.3, next.4));
                s.last_stream = Some(next);
            }
        }
        glib::ControlFlow::Continue
    });
}
// Standalone CLI clients offer an explicit take-back. Hub-managed clients keep
// their JSON exit contract: the manager owns reconnecting those sessions.
fn offer_take_back(
    window: &gtk::ApplicationWindow,
    app: &gtk::Application,
    state: &Shared,
    status: &Rc<Cell<i32>>,
    notice: String,
    reason: String,
) {
    {
        let mut s = state.borrow_mut();
        s.takeover_pending = true;
        s.ready = false;
        s.tx = None;
        s.pressed = None;
    }
    let dialog = gtk::AlertDialog::builder()
        .modal(true)
        .message(notice)
        .buttons(["关闭", "拿回来"])
        .cancel_button(0)
        .default_button(1)
        .build();
    let app = app.clone();
    let state = state.clone();
    let status = status.clone();
    dialog.choose(Some(window), None::<&gio::Cancellable>, move |response| {
        let result = if response == Ok(1) {
            (|| -> Result<()> {
                let s = state.borrow();
                let address = s.address.as_ref().context("missing reconnect address")?;
                std::process::Command::new(std::env::current_exe()?)
                    .arg(address.connect_url())
                    .args(["--token-env", "RAPP_RECONNECT_TOKEN"])
                    .env("RAPP_RECONNECT_TOKEN", &address.token)
                    .spawn()?;
                Ok(())
            })()
        } else {
            Err(anyhow::anyhow!(reason.clone()))
        };
        let (code, why) = match result {
            Ok(()) => (0, "reconnecting".into()),
            Err(e) => (1, e.to_string()),
        };
        status.set(code);
        finish(&app, &state, false, code, &why);
    });
}

fn finish(app: &gtk::Application, state: &Shared, json_mode: bool, code: i32, reason: &str) {
    let mut s = state.borrow_mut();
    if s.finished {
        return;
    }
    s.finished = true;
    s.tx = None;
    emit(
        json_mode,
        json!({"event":"exit","code":code,"reason":reason}),
    );
    if code != 0 {
        eprintln!("rapp-client: {reason}");
    }
    app.quit();
}
fn install_input(
    area: &gtk::DrawingArea,
    entry: &Editor,
    app: &gtk::Application,
    state: &Shared,
    json_mode: bool,
    events: SyncSender<Event>,
) {
    let click = gtk::GestureClick::new();
    click.set_button(0);
    let s = state.clone();
    let a = area.clone();
    let e = entry.clone();
    click.connect_pressed(move |g, n, x, y| {
        let button = match g.current_button() {
            1 => 0,
            3 => 1,
            _ => return,
        };
        let mut s = s.borrow_mut();
        if !s.ready {
            return;
        }
        if let Some((id, rx, ry)) = s.hit(&a, x, y, false) {
            s.focused = Some(id);
            s.send(p::id_packet(14, id));
            let n = n.clamp(1, 255) as u8;
            s.send(p::mouse(0, button, id, rx, ry, n));
            s.pressed = Some((id, button, n));
            s.pointer = (x, y);
            e.grab_focus();
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    let s = state.clone();
    let a = area.clone();
    click.connect_released(move |_, _, x, y| {
        let mut s = s.borrow_mut();
        if let Some((_, button, n)) = s.pressed {
            if let Some((id, rx, ry)) = s.hit(&a, x, y, true) {
                s.send(p::mouse(1, button, id, rx, ry, n));
            }
            s.pressed = None;
        }
    });
    let s = state.clone();
    let a = area.clone();
    click.connect_cancel(move |_, _| {
        let mut s = s.borrow_mut();
        if let Some((_, b, n)) = s.pressed {
            if let Some((id, x, y)) = s.hit(&a, s.pointer.0, s.pointer.1, true) {
                s.send(p::mouse(1, b, id, x, y, n));
            }
            s.pressed = None;
        }
    });
    area.add_controller(click);
    let motion = gtk::EventControllerMotion::new();
    let s = state.clone();
    let a = area.clone();
    motion.connect_motion(move |_, x, y| {
        let mut s = s.borrow_mut();
        s.pointer = (x, y);
        if let Some((id, rx, ry)) = s.hit(&a, x, y, s.pressed.is_some()) {
            if let Some((_, button, n)) = s.pressed {
                s.send(p::mouse(2, button, id, rx, ry, n));
            } else if s.windows.iter().any(|w| w.id == id && w.kind >= 3) {
                s.send(p::mouse(3, 0, id, rx, ry, 1));
            }
        }
    });
    area.add_controller(motion);
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    let s = state.clone();
    let a = area.clone();
    scroll.connect_scroll(move |controller, dx, dy| {
        let s = s.borrow();
        if let Some((id, x, y)) = s.hit(&a, s.pointer.0, s.pointer.1, false) {
            let unit = if controller.unit() == gdk::ScrollUnit::Wheel {
                10.
            } else {
                1.
            };
            s.send(p::scroll(
                id,
                x,
                y,
                (-dx * unit) as f32,
                (-dy * unit) as f32,
            ));
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    area.add_controller(scroll);
    let s = state.clone();
    entry.connect_activate(move |e| {
        let mut s = s.borrow_mut();
        if !s.ready || s.remote_secure || s.pending_text.is_some() {
            return;
        }
        if !s.input_ascii { s.send(p::select_input("")); }
        if s.send_queue.is_empty() {
            s.send_queue = e.snapshot();
        }
        let Some((block_id, copy)) = s.send_queue.pop_front() else {
            s.send(p::key(36, 0, true));
            s.send(p::key(36, 0, false));
            return;
        };
        let text = if let Copy::Text(t) = &copy {
            t.clone()
        } else {
            String::new()
        };
        let block = block_id.map(|id| (id, copy));
        let Some(address) = s.address.clone() else {
            s.send_queue.clear();
            return;
        };
        let seq = s.next_seq;
        let Some(next) = seq.checked_add(1).filter(|n| *n < 0x80000000) else {
            return;
        };
        s.next_seq = next;
        let cancel = Cancel::default();
        s.upload = Some(cancel.clone());
        s.pending_text = Some(TextSend {
            seq,
            text: text.clone(),
            window: s.focused,
            started: Instant::now(),
            block: block.as_ref().map(|(id, _)| *id),
            waiting: false,
        });
        let events = events.clone();
        std::thread::spawn(move || {
            let result = if let Some((id, copy)) = block {
                transfer::upload(&address, id, &copy, &cancel, |done, total| {
                    let _ = events.send(Event::TransferProgress("上传附件".into(), done, total));
                })
                .map(|_| transfer::paste_item(seq, id))
            } else if text.len() >= 60000 {
                transfer::upload(&address, seq, &Copy::Text(text), &cancel, |done, total| {
                    let _ = events.send(Event::TransferProgress("上传文字".into(), done, total));
                })
                .map(|_| transfer::paste_item(seq, seq))
            } else {
                rapp_client_core::text::prepare_paste(&address, seq, &text)
            };
            let _ = events.send(Event::PastePrepared(seq, result));
        });
    });
    let preedit = entry.preedit();
    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    let s = state.clone();
    let e = entry.clone();
    let app = app.clone();
    key.connect_key_pressed(move |_, key, hw, mods| {
        if secure_key(&s, key, hw, mods) { return glib::Propagation::Stop; }
        if mods.intersects(gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK) {
            return glib::Propagation::Proceed;
        }
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        if ctrl && key.to_lower() == gdk::Key::q {
            finish(&app, &s, json_mode, 0, "quit");
            return glib::Propagation::Stop;
        }
        if ctrl
            && key.to_lower() == gdk::Key::v
            && !mods.intersects(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK)
        {
            return glib::Propagation::Proceed;
        }
        if preedit.get() || e.ime_active() {
            return glib::Propagation::Proceed;
        }
        if !e.text().is_empty() {
            if key == gdk::Key::Escape {
                e.set_text("");
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        }
        let raw = key.to_lower().into_glib();
        if ctrl || matches!(raw,0xff08|0xff09|0xfe20|0xff1b|0xff50..=0xff57|0xffff|0xffbe..=0xffc9)
        {
            if let Some(code) = geometry::keycode(raw) {
                let flags = (if ctrl { 1u64 << 20 } else { 0 })
                    | (if mods.contains(gdk::ModifierType::ALT_MASK) {
                        1 << 19
                    } else {
                        0
                    })
                    | (if mods.contains(gdk::ModifierType::SHIFT_MASK) {
                        1 << 17
                    } else {
                        0
                    });
                tap_key(&s, hw, code, flags);
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });
    entry.add_controller(key);
}
/// Password focus bypasses the local IM context and draft, even when a draft already exists.
fn secure_key(state: &Shared, key: gdk::Key, hw: u32, mods: gdk::ModifierType) -> bool {
    let (secure, ready) = { let s = state.borrow(); (s.remote_secure, s.ready) };
    if !secure { return false; }
    if ready {
        if let Some(code) = secure_keycode(key.to_lower().into_glib()) {
            tap_key(state, hw, code, windows::flags(mods));
        }
    }
    true
}

// SF-261212-04: keys for the remote go through the clipboard link. A paste key there first looks at this device's
// clipboard (see `paste`); what the link holds back is sent once the paste is decided.

/// A press and its release at once. `hw`: the hardware key code (u32::MAX for a button).
fn tap_key(state: &Shared, hw: u32, code: u16, flags: u64) {
    let (press, release) = state.borrow().clip.borrow_mut().key_tap(hw, code, flags);
    pressed(state, press);
    if let Some(b) = release {
        state.borrow().send_now(b);
    }
}
fn key_down(state: &Shared, hw: u32, code: u16, flags: u64) {
    let press = state.borrow().clip.borrow_mut().key_down(hw, code, flags);
    pressed(state, press);
}
fn key_up(state: &Shared, hw: u32, code: u16, flags: u64) {
    let release = state.borrow().clip.borrow_mut().key_up(hw, code, flags);
    if let Some(b) = release {
        state.borrow().send_now(b);
    }
}
fn pressed(state: &Shared, press: Press) {
    match press {
        Press::Send(b) => state.borrow().send_now(b),
        Press::Wait => {}
        Press::Paste => paste(state),
    }
}
fn tell(state: &Shared, text: impl Into<String>) {
    *state.borrow().notice.borrow_mut() = Some(text.into());
}

/// The remote is in use while one of this client's windows is the active one. Looked at a moment later, so moving
/// between this client's own windows is not leaving it.
fn active_changed(app: &gtk::Application, state: &Shared) {
    let (app, state) = (app.clone(), state.clone());
    glib::timeout_add_local_once(Duration::from_millis(50), move || {
        let on = app.windows().iter().any(|w| w.is_active());
        state.borrow().clip.borrow_mut().sync.set_active(on);
    });
}

/// This device's clipboard: its stamp (None when it could not be read), its text, and its kinds.
struct Local {
    stamp: Stamp,
    text: Option<String>,
    kinds: clip_link::LocalKinds,
}
async fn read_local(cb: &gdk::Clipboard) -> Local {
    let formats = cb.formats();
    let mimes: Vec<String> = formats.mime_types().iter().map(|m| m.to_string()).collect();
    let mut kinds = clip_link::local_kinds(&mimes);
    kinds.files |= formats.contains_type(gdk::FileList::static_type());
    kinds.any |= !formats.types().is_empty();
    // A password is not read; files go as files or not at all.
    if kinds.concealed || kinds.files || !formats.contains_type(glib::Type::STRING) {
        return Local { stamp: Some(clip_link::local_stamp(&mimes, None)), text: None, kinds };
    }
    match cb.read_text_future().await {
        Ok(text) => {
            let text = text.map(String::from);
            Local { stamp: Some(clip_link::local_stamp(&mimes, text.as_deref())), text, kinds }
        }
        Err(_) => Local { stamp: None, text: None, kinds },
    }
}

/// A paste key there: decide it, then send it, or this device's text and it, or nothing.
fn paste(state: &Shared) {
    let Some(display) = gdk::Display::default() else {
        let out = state.borrow().clip.borrow_mut().resolve(true);
        out.into_iter().for_each(|b| state.borrow().send_now(b));
        return;
    };
    let cb = display.clipboard();
    let state = state.clone();
    glib::spawn_future_local(async move {
        // Remote copies still being written here come first (at most 2 s: a reader may hang on a dead owner).
        let start = Instant::now();
        while state.borrow().clip.borrow().settling() > 0 && start.elapsed() < Duration::from_secs(2) {
            glib::timeout_future(Duration::from_millis(10)).await;
        }
        let local = read_local(&cb).await;
        let mut plan = state.borrow().clip.borrow().plan(local.stamp);
        if plan == PastePlan::Read {
            plan = state.borrow().clip.borrow().sync.with_local(local.text.as_deref(), local.kinds.any, local.kinds.concealed);
        }
        let send = match plan {
            PastePlan::Key | PastePlan::Read => true,
            PastePlan::Refuse(why) => {
                tell(&state, why);
                false
            }
            PastePlan::Push(text) => {
                let way = state.borrow().clip.borrow().push_way();
                match way {
                    PushWay::Key => true,
                    PushWay::ClipSet => clip_set(&state, text, local.stamp).await,
                    PushWay::Paste => {
                        plain_paste(&state, text).await;
                        false
                    }
                }
            }
        };
        let out = state.borrow().clip.borrow_mut().resolve(send);
        for b in out {
            state.borrow().send_now(b);
        }
    });
}

/// The next paste number, and where to upload long text.
fn next_seq(state: &Shared) -> Option<(Address, u32)> {
    let mut s = state.borrow_mut();
    let address = s.address.clone()?;
    let seq = s.next_seq;
    s.next_seq = seq.checked_add(1).filter(|n| *n < 0x80000000)?;
    Some((address, seq))
}

/// `clip_set`, then its answer: true when the text is there and stays.
async fn clip_set(state: &Shared, text: String, stamp: Stamp) -> bool {
    let Some((address, seq)) = next_seq(state) else { return false };
    let body = text.clone();
    let packet = gio::spawn_blocking(move || clip_link::prepare_clip_set(&address, seq, &body)).await;
    match packet {
        Ok(Ok(packet)) => {
            state.borrow().clip.borrow_mut().await_answer(seq);
            state.borrow().send_now(packet);
        }
        Ok(Err(e)) => {
            tell(state, clip_link::paste_failed_why(&e.to_string()));
            return false;
        }
        Err(_) => {
            tell(state, clip_link::paste_failed_why("准备文字时出错"));
            return false;
        }
    }
    let start = Instant::now();
    loop {
        let answer = state.borrow().clip.borrow_mut().take_answer(seq);
        match answer {
            Some(Ok(())) => {
                state.borrow().clip.borrow_mut().sync.pushed(&text, stamp);
                return true;
            }
            Some(Err(e)) => {
                tell(state, clip_link::paste_failed_why(&e));
                return false;
            }
            None if start.elapsed() >= clip_link::ANSWER_TIMEOUT => {
                state.borrow().clip.borrow_mut().give_up(seq);
                tell(state, clip_link::paste_failed_why("远程没有回应"));
                return false;
            }
            None => glib::timeout_future(Duration::from_millis(20)).await,
        }
    }
}

/// An older host: `paste` writes the text there, presses its own paste key and puts its old clipboard back.
async fn plain_paste(state: &Shared, text: String) {
    let Some((address, seq)) = next_seq(state) else { return };
    let packet =
        gio::spawn_blocking(move || rapp_client_core::text::prepare_paste(&address, seq, &text)).await;
    match packet {
        Ok(Ok(packet)) => {
            state.borrow().clip.borrow_mut().plain_sent(seq);
            state.borrow().send_now(packet);
        }
        Ok(Err(e)) => tell(state, clip_link::paste_failed_why(&e.to_string())),
        Err(_) => tell(state, clip_link::paste_failed_why("准备文字时出错")),
    }
}
fn secure_keycode(raw: u32) -> Option<u16> {
    // GDK reports the shifted symbol, while the wire needs the unshifted Mac
    // virtual key plus modifier flags (the same protocol as picture input).
    let raw = "!@#$%^&*()_+{}|:\"<>?~".chars().position(|c| c as u32 == raw)
        .and_then(|i| "1234567890-=[]\\;',./`".chars().nth(i))
        .map_or(raw, |c| c as u32);
    geometry::keycode(raw)
}

fn menus(items: &[Menu], state: &Shared) -> (gio::Menu, gio::SimpleActionGroup) {
    fn fill(
        items: &[Menu],
        prefix: &[u16],
        group: &gio::SimpleActionGroup,
        state: &Shared,
    ) -> gio::Menu {
        let menu = gio::Menu::new();
        let mut section = gio::Menu::new();
        for (i, item) in items.iter().enumerate() {
            if item.flags & 4 != 0 {
                if section.n_items() > 0 {
                    menu.append_section(None, &section);
                }
                section = gio::Menu::new();
                continue;
            }
            let mut path = prefix.to_vec();
            path.push(i as u16);
            if !item.children.is_empty() {
                section.append_submenu(
                    Some(&item.title),
                    &fill(&item.children, &path, group, state),
                );
                continue;
            }
            let name = format!(
                "pick{}",
                path.iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join("_")
            );
            let action = if item.flags & 2 != 0 {
                gio::SimpleAction::new_stateful(&name, None, &true.to_variant())
            } else {
                gio::SimpleAction::new(&name, None)
            };
            action.set_enabled(item.flags & 1 != 0);
            let s = state.clone();
            action.connect_activate(move |_, _| s.borrow().send(p::menu_pick(&path)));
            group.add_action(&action);
            let label = if item.key.is_empty() {
                item.title.clone()
            } else {
                format!(
                    "{}    {}{}{}{}{}",
                    item.title,
                    if item.modifiers & 8 != 0 { "Ctrl+" } else { "" },
                    if item.modifiers & 4 != 0 { "Alt+" } else { "" },
                    if item.modifiers & 2 != 0 { "⌃" } else { "" },
                    if item.modifiers & 1 != 0 {
                        "Shift+"
                    } else {
                        ""
                    },
                    item.key
                )
            };
            section.append(Some(&label), Some(&format!("remote.{name}")));
        }
        if section.n_items() > 0 {
            menu.append_section(None, &section);
        }
        menu
    }
    let group = gio::SimpleActionGroup::new();
    let model = gio::Menu::new();
    for (i, item) in items.iter().enumerate() {
        model.append_submenu(
            Some(&item.title),
            &fill(&item.children, &[i as u16], &group, state),
        );
    }
    (model, group)
}

fn downloads_dir() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("RAPP_DOWNLOADS").filter(|v| !v.is_empty()) {
        return p.into();
    }
    if let Some(p) = std::env::var_os("RAPP_HOME").filter(|v| !v.is_empty()) {
        return std::path::PathBuf::from(p).join("files/transfers");
    }
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ".".into());
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let root = std::fs::read_to_string(config.join("rapp/data-root"))
        .ok()
        .and_then(|s| s.lines().next().map(|l| std::path::PathBuf::from(l.trim())))
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join("rapp"));
    root.join("files/transfers")
}

#[cfg(test)]
mod secure_tests {
    use super::*;
    #[test]
    fn password_keys_include_shifted_punctuation() {
        for (shifted, plain) in "!@#$%^&*()_+{}|:\"<>?~".chars().zip("1234567890-=[]\\;',./`".chars()) {
            assert_eq!(secure_keycode(shifted as u32), geometry::keycode(plain as u32));
        }
        assert_eq!(secure_keycode(gdk::Key::Return.into_glib()), Some(36));
        assert_eq!(secure_keycode(gdk::Key::a.into_glib()), Some(0));
    }
}
