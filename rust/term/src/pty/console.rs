//! The outer terminal window `rapp-term run` sits in: raw mode, window size, and close/resize events.

use tokio::sync::mpsc::UnboundedReceiver;

#[cfg(windows)]
#[path = "console_win.rs"]
pub(crate) mod win;

/// Events from the outer terminal window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleEvent {
    /// The outer window was resized to `(rows, cols)`.
    Resized { rows: u16, cols: u16 },
    /// The window was closed, or the session is logging off / shutting down (exit 129).
    Closed,
    /// Unix signal other than HUP (or any Unix stop signal carrying its signal number).
    Stop(i32),
}

/// Platform seam for the outer terminal window holding `rapp-term run`.
pub trait Console: Send {
    fn is_terminal() -> bool
    where
        Self: Sized;
    /// Switches the outer console into pass-through / raw mode; restored automatically on drop.
    fn enter_raw(&mut self) -> std::io::Result<()>;
    /// Current window dimensions as `(rows, cols)`.
    fn size(&self) -> Option<(u16, u16)>;
    /// Stream of resize and close/stop events from the outer window.
    fn events(&mut self) -> UnboundedReceiver<ConsoleEvent>;
    /// Unix: `ttyname(0)`. Windows: `None`.
    fn name(&self) -> Option<String>;
}

/// Whether standard input is attached to a terminal.
pub fn is_terminal() -> bool {
    #[cfg(unix)]
    {
        UnixConsole::is_terminal()
    }
    #[cfg(windows)]
    {
        win::WinConsole::is_terminal()
    }
}

/// Whether standard output is attached to a terminal.
pub fn is_stdout_terminal() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::isatty(1) == 1 }
    }
    #[cfg(windows)]
    {
        win::is_stdout_terminal()
    }
}

/// Creates the platform console implementation.
pub fn console() -> Box<dyn Console> {
    #[cfg(unix)]
    {
        Box::new(UnixConsole::default())
    }
    #[cfg(windows)]
    {
        Box::new(win::WinConsole::default())
    }
}

/// Ends process `pid`. Unix: SIGKILL when `hard`, SIGHUP otherwise. Windows: `TerminateProcess` when `hard`.
pub fn kill_tree(pid: u32, hard: bool) {
    #[cfg(unix)]
    {
        let sig = if hard { libc::SIGKILL } else { libc::SIGHUP };
        unsafe { libc::kill(pid as libc::pid_t, sig) };
    }
    #[cfg(windows)]
    {
        win::kill_tree(pid, hard);
    }
}

#[cfg(unix)]
#[derive(Default)]
pub struct UnixConsole {
    saved_termios: Option<libc::termios>,
    task: Option<tokio::task::JoinHandle<()>>,
}

#[cfg(unix)]
impl Drop for UnixConsole {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
        if let Some(was) = self.saved_termios.take() {
            // Fails harmlessly when the window is gone.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, &was) };
        }
    }
}

#[cfg(unix)]
impl UnixConsole {
    fn window_size_raw() -> Option<(u16, u16)> {
        let mut w: libc::winsize = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut w) } == 0;
        (ok && w.ws_col > 0 && w.ws_row > 0).then_some((w.ws_row, w.ws_col))
    }
}

#[cfg(unix)]
impl Console for UnixConsole {
    fn is_terminal() -> bool {
        unsafe { libc::isatty(0) == 1 }
    }

    fn enter_raw(&mut self) -> std::io::Result<()> {
        let mut was: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(0, &mut was) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut raw = was;
        unsafe { libc::cfmakeraw(&mut raw) };
        if unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        self.saved_termios = Some(was);
        Ok(())
    }

    fn size(&self) -> Option<(u16, u16)> {
        Self::window_size_raw()
    }

    fn events(&mut self) -> UnboundedReceiver<ConsoleEvent> {
        use tokio::signal::unix::{signal, SignalKind};
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        // Register the signal handlers synchronously before returning so a close during setup is never missed.
        let hup = signal(SignalKind::hangup()).ok();
        let term = signal(SignalKind::terminate()).ok();
        let int = signal(SignalKind::interrupt()).ok();
        let quit = signal(SignalKind::quit()).ok();
        let winch = signal(SignalKind::window_change()).ok();
        let handle = tokio::spawn(async move {
            let (mut hup, mut term, mut int, mut quit, mut winch) = match (hup, term, int, quit, winch) {
                (Some(a), Some(b), Some(c), Some(d), Some(e)) => (a, b, c, d, e),
                _ => return,
            };
            loop {
                tokio::select! {
                    biased;
                    Some(()) = hup.recv() => {
                        if tx.send(ConsoleEvent::Stop(libc::SIGHUP)).is_err() { break; }
                    }
                    Some(()) = term.recv() => {
                        if tx.send(ConsoleEvent::Stop(libc::SIGTERM)).is_err() { break; }
                    }
                    Some(()) = int.recv() => {
                        if tx.send(ConsoleEvent::Stop(libc::SIGINT)).is_err() { break; }
                    }
                    Some(()) = quit.recv() => {
                        if tx.send(ConsoleEvent::Stop(libc::SIGQUIT)).is_err() { break; }
                    }
                    Some(()) = winch.recv() => {
                        if let Some((rows, cols)) = Self::window_size_raw() {
                            if tx.send(ConsoleEvent::Resized { rows, cols }).is_err() { break; }
                        }
                    }
                    else => break,
                }
            }
        });
        self.task = Some(handle);
        rx
    }

    fn name(&self) -> Option<String> {
        let p = unsafe { libc::ttyname(0) };
        (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
}
