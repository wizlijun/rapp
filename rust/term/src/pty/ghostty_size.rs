//! Making a Ghostty window the size a console asked for ([`crate::proto::Out::Window`]). Ghostty ignores
//! `ESC[8;r;ct`, and its AppleScript has no window size, so the window is resized through accessibility: by `serve`,
//! which macOS counts as rApp (the holder, a child of Ghostty, counts as Ghostty and is not allowed).
//!
//! The window is the one Ghostty's script says holds the holder's tty, found among the accessibility windows by its
//! title (and its place among windows of the same title). The cell size is not known: the first step guesses it from
//! the window and the tty's size, the next ones learn it from how the tty's size followed.

/// How many resizes one request may take to land on the size.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const TRIES: usize = 4;

/// Make the Ghostty window holding `tty` (of the holder `pid`) `cols`×`rows`. Done on a thread of its own; while
/// it runs, only the latest request per tty is kept. Nothing happens without accessibility or Ghostty control.
pub fn fit(tty: &str, pid: u32, cols: u16, rows: u16) {
    #[cfg(target_os = "macos")]
    queue::push(tty, pid, cols, rows);
    #[cfg(not(target_os = "macos"))]
    let _ = (tty, pid, cols, rows);
}

/// The grid `want` shrunk as a whole, both sides by one factor, to fit in `most` columns and rows (fractions
/// allowed); as it is when it fits. Never below 2×2.
pub fn within(want: (u16, u16), most: (f64, f64)) -> (u16, u16) {
    let (c, r) = (f64::from(want.0.max(1)), f64::from(want.1.max(1)));
    let k = (most.0 / c).min(most.1 / r);
    if !k.is_finite() || k >= 1.0 {
        return want;
    }
    let k = k.max(0.0);
    (((c * k).floor() as u16).max(2), ((r * k).floor() as u16).max(2))
}

/// The window length (points) that gives `want` cells of `cell` points, from `len` that gives `now`: what is
/// left over beyond the cells stays as it is.
pub fn length(len: f64, now: u16, want: u16, cell: f64) -> f64 {
    len + (f64::from(want) - f64::from(now)) * cell
}

/// The cell length two measurements of one axis (`(length, cells)`) show; none when the cells did not change or
/// the answer makes no sense.
pub fn learned(a: (f64, u16), b: (f64, u16)) -> Option<f64> {
    if a.1 == b.1 {
        return None;
    }
    Some((b.0 - a.0) / (f64::from(b.1) - f64::from(a.1))).filter(|c| (2.0..200.0).contains(c))
}

/// Which of the windows (by title, front to back) holds the tty, as `(place among those of its title, title)`, from
/// the locate script's output: the place on the first line, how many terminals the tty's tab holds on the second, the
/// title after them. None for a tab split between terminals: the window's size is not this one's alone. Tabs share
/// the window's size as they do in Terminal, which resizes the window for any of them.
pub fn located(out: &str) -> Option<(usize, String)> {
    let (n, rest) = out.trim_end_matches('\n').split_once('\n')?;
    let (alone, title) = rest.split_once('\n')?;
    (alone.trim() == "1").then_some(())?;
    Some((n.trim().parse().ok()?, title.to_string()))
}

#[cfg(target_os = "macos")]
mod queue {
    use std::sync::Mutex;

    /// A tty and what is asked for it: the holder's pid, columns and rows.
    type Ask = (String, (u32, u16, u16));

    /// The requests not started yet, one per tty; whether the worker is running.
    static WAITING: Mutex<(Vec<Ask>, bool)> = Mutex::new((Vec::new(), false));

    pub fn push(tty: &str, pid: u32, cols: u16, rows: u16) {
        let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        w.0.retain(|(t, _)| t != tty);
        w.0.push((tty.to_string(), (pid, cols, rows)));
        if !w.1 {
            w.1 = true;
            std::thread::spawn(work);
        }
    }

    fn work() {
        loop {
            let next = {
                let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
                if w.0.is_empty() {
                    w.1 = false;
                    return;
                }
                w.0.remove(0)
            };
            let (tty, (pid, cols, rows)) = next;
            super::mac::resize(&tty, pid, cols, rows);
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{learned, length, located, TRIES};
    use crate::pty::sysdialog::mac::{attr, items, string, CFTypeRef, Owned, Str};
    use std::ffi::c_void;
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Point {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Size {
        w: f64,
        h: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        origin: Point,
        size: Size,
    }

    const AX_POINT: u32 = 1;
    const AX_SIZE: u32 = 2;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
        fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
        fn AXUIElementSetAttributeValue(e: CFTypeRef, attr: CFTypeRef, value: CFTypeRef) -> i32;
        fn AXUIElementSetMessagingTimeout(e: CFTypeRef, seconds: f32) -> i32;
        fn AXValueCreate(kind: u32, value: *const c_void) -> CFTypeRef;
        fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> u8;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGGetDisplaysWithPoint(p: Point, max: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(display: u32) -> Rect;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRetain(x: CFTypeRef) -> CFTypeRef;
    }

    /// Finds the window holding the tty (`item 1 of argv`): its place among the windows of its title, then the title.
    /// Empty when Ghostty is not running or no window holds it.
    const LOCATE: &str = r#"on run argv
	set wanted to item 1 of argv
	if not (application "Ghostty" is running) then return ""
	tell application "Ghostty"
		set names to {}
		set hit to 0
		set alone to 0
		set i to 0
		repeat with w in windows
			set i to i + 1
			set end of names to (name of w)
			if hit is 0 then
				repeat with tb in tabs of w
					repeat with t in terminals of tb
						try
							if (tty of t) is wanted then
								set hit to i
								set alone to count of terminals of tb
							end if
						end try
					end repeat
				end repeat
			end if
		end repeat
		if hit is 0 then return ""
		set n to 0
		repeat with j from 1 to hit - 1
			if item j of names is (item hit of names) then set n to n + 1
		end repeat
		return (n as text) & linefeed & (alone as text) & linefeed & (item hit of names)
	end tell
end run
"#;

    pub fn resize(tty: &str, pid: u32, cols: u16, rows: u16) {
        // SAFETY: plain query.
        if unsafe { AXIsProcessTrusted() } == 0 || !crate::pty::consent::allowed(crate::pty::launch::GHOSTTY) {
            return;
        }
        let Some(app) = ghostty_of(pid) else { return };
        let mut c = Command::new("osascript");
        c.arg("-e").arg(LOCATE).arg(tty);
        let Ok(out) = crate::pty::launch::bounded_command(&mut c, Duration::from_secs(3)) else { return };
        let Some((place, title)) = located(&String::from_utf8_lossy(&out)) else { return };
        let Some(win) = window(app, &title, place) else { return };
        let (mut cw, mut ch) = (None, None);
        let mut last: Option<(Size, (u16, u16))> = None;
        for _ in 0..TRIES {
            let Some(now) = winsize(tty) else { return };
            if now == (cols, rows) {
                return;
            }
            let (Some(pos), Some(size)) = (point(&win), size(&win)) else { return };
            if let Some((s, n)) = last {
                cw = learned((s.w, n.0), (size.w, now.0)).or(cw);
                ch = learned((s.h, n.1), (size.h, now.1)).or(ch);
            }
            let cell_w = cw.unwrap_or(size.w / f64::from(now.0.max(1)));
            let cell_h = ch.unwrap_or(size.h / f64::from(now.1.max(1)));
            let room = room(pos);
            // Too big for the screen: the grid shrinks as a whole, so the window keeps the console's proportions
            // and the console's font fills it, rather than a full width over a cut height.
            let goal = match room {
                Some(r) => super::within(
                    (cols, rows),
                    (f64::from(now.0) + (r.w - size.w) / cell_w, f64::from(now.1) + (r.h - size.h) / cell_h),
                ),
                None => (cols, rows),
            };
            if now == goal {
                return;
            }
            let mut want = Size { w: length(size.w, now.0, goal.0, cell_w), h: length(size.h, now.1, goal.1, cell_h) };
            if let Some(room) = room {
                want.w = want.w.min(room.w);
                want.h = want.h.min(room.h);
            }
            if (want.w - size.w).abs() < 1.0 && (want.h - size.h).abs() < 1.0 {
                return;
            }
            if !set_size(&win, want) {
                return;
            }
            last = Some((size, now));
            if !follows(tty, now) {
                return;
            }
        }
    }

    /// What each step of [`resize`] finds, for the probe test.
    #[cfg(test)]
    pub fn steps(tty: &str, pid: u32) -> String {
        // SAFETY: plain query.
        let trusted = unsafe { AXIsProcessTrusted() } != 0;
        let allowed = crate::pty::consent::allowed(crate::pty::launch::GHOSTTY);
        let app = ghostty_of(pid);
        let mut c = Command::new("osascript");
        c.arg("-e").arg(LOCATE).arg(tty);
        let out = crate::pty::launch::bounded_command(&mut c, Duration::from_secs(3));
        let loc = out.as_ref().ok().and_then(|o| located(&String::from_utf8_lossy(o)));
        let win = app.zip(loc.clone()).and_then(|(a, (n, t))| window(a, &t, n));
        let frame = win.as_ref().map(|w| (point(w).map(|p| (p.x, p.y)), size(w).map(|s| (s.w, s.h))));
        let room = win.as_ref().and_then(point).and_then(room).map(|r| (r.w, r.h));
        format!(
            "trusted={trusted} allowed={allowed} ghostty={app:?} located={loc:?} window={} frame={frame:?} room={room:?} winsize={:?}",
            win.is_some(),
            winsize(tty)
        )
    }

    /// The Ghostty process the holder `pid` runs under.
    fn ghostty_of(pid: u32) -> Option<i32> {
        let mut p = pid as i32;
        for _ in 0..16 {
            // The short form: the full one is refused for `login`, which runs as root between Ghostty and the shell.
            // SAFETY: `info` is a plain struct of the size passed; written by the call.
            let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<libc::proc_bsdshortinfo>() as i32;
            let n = unsafe {
                libc::proc_pidinfo(p, libc::PROC_PIDT_SHORTBSDINFO, 0, (&mut info as *mut libc::proc_bsdshortinfo).cast(), size)
            };
            if n != size {
                return None;
            }
            let comm: Vec<u8> = info.pbsi_comm.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
            if comm.eq_ignore_ascii_case(b"ghostty") {
                return Some(p);
            }
            if info.pbsi_ppid <= 1 {
                return None;
            }
            p = info.pbsi_ppid as i32;
        }
        None
    }

    /// The `place`-th accessibility window (front to back) of `pid` titled `title`.
    fn window(pid: i32, title: &str, place: usize) -> Option<Owned> {
        // SAFETY: creates an element for `pid` (owned); a busy app is given half a second per question.
        let app = Owned(unsafe { AXUIElementCreateApplication(pid) });
        if app.0.is_null() {
            return None;
        }
        unsafe { AXUIElementSetMessagingTimeout(app.0, 0.5) };
        let windows = attr(app.0, "AXWindows");
        let found = items(windows.0)
            .into_iter()
            .filter(|&w| string(attr(w, "AXRole").0).as_deref() == Some("AXWindow"))
            .filter(|&w| string(attr(w, "AXTitle").0).as_deref() == Some(title))
            .nth(place)?;
        // SAFETY: `found` is alive while `windows` is; retained so it outlives it, released by `Owned`.
        Some(Owned(unsafe { CFRetain(found) }))
    }

    fn point(win: &Owned) -> Option<Point> {
        let v = attr(win.0, "AXPosition");
        let mut p = Point::default();
        // SAFETY: `v` is null (checked) or an AXValue; `p` is the struct its kind holds.
        (!v.0.is_null() && unsafe { AXValueGetValue(v.0, AX_POINT, (&mut p as *mut Point).cast()) } != 0).then_some(p)
    }

    fn size(win: &Owned) -> Option<Size> {
        let v = attr(win.0, "AXSize");
        let mut s = Size::default();
        // SAFETY: as in `point`.
        (!v.0.is_null() && unsafe { AXValueGetValue(v.0, AX_SIZE, (&mut s as *mut Size).cast()) } != 0).then_some(s)
    }

    fn set_size(win: &Owned, s: Size) -> bool {
        // SAFETY: the value is made from `s` (copied) and released by `Owned`; `win` is a live element.
        let v = Owned(unsafe { AXValueCreate(AX_SIZE, (&s as *const Size).cast()) });
        let name = Str::new("AXSize");
        !v.0.is_null() && unsafe { AXUIElementSetAttributeValue(win.0, name.0, v.0) } == 0
    }

    /// How large a window whose top left is at `p` can get on its display.
    fn room(p: Point) -> Option<Size> {
        let (mut id, mut n) = (0u32, 0u32);
        // SAFETY: room for one display id is passed.
        if unsafe { CGGetDisplaysWithPoint(p, 1, &mut id, &mut n) } != 0 || n == 0 {
            return None;
        }
        let b = unsafe { CGDisplayBounds(id) };
        Some(Size { w: b.origin.x + b.size.w - p.x, h: b.origin.y + b.size.h - p.y })
    }

    /// The tty's columns and rows.
    fn winsize(tty: &str) -> Option<(u16, u16)> {
        let path = std::ffi::CString::new(tty).ok()?;
        // SAFETY: opened without becoming its controlling terminal, closed below; `ws` is written by the ioctl.
        unsafe {
            let fd = libc::open(path.as_ptr(), libc::O_RDONLY | libc::O_NOCTTY | libc::O_NONBLOCK);
            if fd < 0 {
                return None;
            }
            let mut ws: libc::winsize = std::mem::zeroed();
            let r = libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws);
            libc::close(fd);
            (r == 0 && ws.ws_col > 0 && ws.ws_row > 0).then_some((ws.ws_col, ws.ws_row))
        }
    }

    /// Waits a little for the tty's size to leave `was`; false when it did not.
    fn follows(tty: &str, was: (u16, u16)) -> bool {
        let end = Instant::now() + Duration::from_millis(600);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(25));
            if winsize(tty).is_some_and(|n| n != was) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_length_moves_by_whole_cells() {
        assert_eq!(length(800.0, 80, 100, 8.0), 960.0);
        assert_eq!(length(600.0, 33, 20, 17.0), 379.0);
        assert_eq!(length(600.0, 33, 33, 17.0), 600.0);
    }

    #[test]
    fn a_grid_too_big_for_the_screen_shrinks_as_a_whole() {
        assert_eq!(within((100, 30), (200.0, 60.0)), (100, 30), "fits: as asked");
        // 33 rows at most: 120×50 keeps its proportions, not 120×33.
        assert_eq!(within((120, 50), (190.0, 33.4)), (80, 33));
        assert_eq!(within((300, 40), (150.5, 60.0)), (150, 20));
        assert_eq!(within((10, 10), (0.5, 0.5)), (2, 2), "never below 2×2");
    }

    #[test]
    fn the_cell_is_learned_from_a_change_only() {
        assert_eq!(learned((561.0, 33), (850.0, 50)), Some(17.0));
        assert_eq!(learned((850.0, 50), (561.0, 33)), Some(17.0));
        assert_eq!(learned((561.0, 33), (580.0, 33)), None);
        assert_eq!(learned((561.0, 33), (561.0, 34)), None, "nonsense");
    }

    #[test]
    fn the_locate_answer_is_a_place_and_a_title() {
        assert_eq!(located("0\n1\n~/x · zsh\n"), Some((0, "~/x · zsh".into())));
        assert_eq!(located("2\n1\n👻\n"), Some((2, "👻".into())));
        assert_eq!(located("0\n2\n~ · zsh\n"), None, "a split tab: the window is not this terminal's alone");
        assert_eq!(located("0\n~/x · zsh\n"), None);
        assert_eq!(located("\n"), None);
        assert_eq!(located(""), None);
    }

    /// `cargo test -p rapp-term --lib -- --ignored ghostty_size_probe --nocapture` with RAPP_PROBE_TTY set to a
    /// Ghostty tab's tty and RAPP_PROBE_PID to a process in it: resizes that window to 100×30.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn ghostty_size_probe() {
        let tty = std::env::var("RAPP_PROBE_TTY").unwrap();
        let pid: u32 = std::env::var("RAPP_PROBE_PID").unwrap().parse().unwrap();
        println!("{}", mac::steps(&tty, pid));
        mac::resize(&tty, pid, 100, 30);
        println!("{}", mac::steps(&tty, pid));
    }
}
