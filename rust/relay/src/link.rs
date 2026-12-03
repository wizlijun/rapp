//! One device connection, whichever way it came (spec 2026-12-03 relay multi-user §8.9.4): QUIC,
//! or the TCP relay (TLS 1.3 + yamux, `api/tcp.md`). The rest of the relay only sees `Link` and its
//! streams, so every rule is written once.

use std::collections::VecDeque;
use std::future::{poll_fn, Future};
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt, TokioAsyncReadCompatExt};

/// A yamux stream as a tokio stream; a stream the device opened holds a place under its cap.
pub(crate) struct YStream {
    inner: Compat<yamux::Stream>,
    _slot: Option<Slot>,
}

/// One place under `max_streams` for a stream the device opened, given back on drop.
pub(crate) struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl AsyncRead for YStream {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for YStream {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

pub(crate) enum SendStream {
    Quic(quinn::SendStream),
    Tcp(WriteHalf<YStream>),
}

pub(crate) enum RecvStream {
    Quic(quinn::RecvStream),
    Tcp(ReadHalf<YStream>),
}

/// A request or relayed stream: read side, write side.
pub(crate) type BiStream = tokio::io::Join<RecvStream, SendStream>;

pub(crate) fn bi((send, recv): (SendStream, RecvStream)) -> BiStream {
    tokio::io::join(recv, send)
}

fn split((s, slot): (yamux::Stream, Option<Slot>)) -> (SendStream, RecvStream) {
    let (r, w) = tokio::io::split(YStream { inner: s.compat(), _slot: slot });
    (SendStream::Tcp(w), RecvStream::Tcp(r))
}

impl SendStream {
    /// Ends this side cleanly (QUIC: FIN; yamux: FIN).
    pub(crate) async fn finish(&mut self) -> io::Result<()> {
        match self {
            SendStream::Quic(s) => s.finish().map_err(io::Error::other),
            SendStream::Tcp(s) => s.shutdown().await,
        }
    }

    /// Waits until the peer has everything (QUIC), or until it is handed to the connection (TCP:
    /// ordered, so it arrives before anything the relay sends later).
    pub(crate) async fn stopped(&mut self) {
        match self {
            SendStream::Quic(s) => {
                let _ = s.stopped().await;
            }
            SendStream::Tcp(s) => {
                let _ = s.flush().await;
            }
        }
    }

    /// Ends this side with an error. A yamux stream is reset when the last half of it is dropped.
    pub(crate) fn reset(&mut self) {
        if let SendStream::Quic(s) = self {
            let _ = s.reset(0u32.into());
        }
    }
}

impl RecvStream {
    /// Tells the peer to stop sending (QUIC); a yamux stream is reset when it is dropped.
    pub(crate) fn stop(&mut self) {
        if let RecvStream::Quic(s) = self {
            let _ = s.stop(0u32.into());
        }
    }
}

impl AsyncRead for RecvStream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            RecvStream::Quic(s) => Pin::new(s).poll_read(cx, buf),
            RecvStream::Tcp(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for SendStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            SendStream::Quic(s) => Pin::new(s).poll_write(cx, buf).map_err(io::Error::from),
            SendStream::Tcp(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            SendStream::Quic(s) => Pin::new(s).poll_flush(cx),
            SendStream::Tcp(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            SendStream::Quic(s) => Pin::new(s).poll_shutdown(cx),
            SendStream::Tcp(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// A device connection.
#[derive(Clone)]
pub(crate) enum Link {
    Quic(quinn::Connection),
    Tcp(Arc<TcpLink>),
}

impl Link {
    /// `quic` or `tcp`: the `via` of audit and log lines.
    pub(crate) fn via(&self) -> &'static str {
        match self {
            Link::Quic(_) => "quic",
            Link::Tcp(_) => "tcp",
        }
    }

    /// Fixed for the connection's lifetime and unique among the live ones.
    pub(crate) fn key(&self) -> usize {
        match self {
            Link::Quic(c) => c.stable_id(),
            Link::Tcp(t) => Arc::as_ptr(t) as usize,
        }
    }

    pub(crate) async fn open_bi(&self) -> io::Result<(SendStream, RecvStream)> {
        match self {
            Link::Quic(c) => {
                let (s, r) = c.open_bi().await.map_err(io::Error::other)?;
                Ok((SendStream::Quic(s), RecvStream::Quic(r)))
            }
            Link::Tcp(t) => Ok(split((t.open().await?, None))),
        }
    }

    /// A stream the device only reads: QUIC's unidirectional stream; on TCP a yamux stream whose
    /// read side the relay never looks at (the device must not write on it).
    pub(crate) async fn open_uni(&self) -> io::Result<SendStream> {
        match self {
            Link::Quic(c) => Ok(SendStream::Quic(c.open_uni().await.map_err(io::Error::other)?)),
            Link::Tcp(t) => Ok(split((t.open().await?, None)).0),
        }
    }

    /// The next stream the device opened; None once the connection is gone.
    pub(crate) async fn accept_bi(&self) -> Option<(SendStream, RecvStream)> {
        match self {
            Link::Quic(c) => c.accept_bi().await.ok().map(|(s, r)| (SendStream::Quic(s), RecvStream::Quic(r))),
            Link::Tcp(t) => t.accept().await.map(split),
        }
    }

    /// Closes with `code` and `reason` (QUIC: the application close; TCP: the `close` line first).
    pub(crate) fn close(&self, code: u32, reason: &[u8]) {
        match self {
            Link::Quic(c) => c.close(code.into(), reason),
            Link::Tcp(t) => t.close(code, reason),
        }
    }

    /// Closed by either side, or lost.
    pub(crate) fn is_closed(&self) -> bool {
        match self {
            Link::Quic(c) => c.close_reason().is_some(),
            Link::Tcp(t) => t.closing.load(Ordering::Acquire),
        }
    }

    pub(crate) async fn closed(&self) {
        match self {
            Link::Quic(c) => {
                c.closed().await;
            }
            Link::Tcp(t) => t.closed().await,
        }
    }
}

// ------------------------------------------------------------ the TCP relay's connection

/// yamux on top of a finished TLS connection, run by its own task (`drive`).
pub(crate) struct TcpLink {
    cmds: mpsc::UnboundedSender<Cmd>,
    inbound: tokio::sync::Mutex<mpsc::Receiver<(yamux::Stream, Option<Slot>)>>,
    closing: Arc<AtomicBool>,
    done: watch::Receiver<bool>,
}

enum Cmd {
    Open(oneshot::Sender<io::Result<yamux::Stream>>),
    Close(u32, String),
}

/// The TCP relay's limits, the same numbers as QUIC's (§8.9.3).
#[derive(Clone, Copy)]
pub(crate) struct TcpLimits {
    pub max_streams: usize,
    /// Nothing received for this long: the connection is gone (QUIC's idle timeout).
    pub idle: Duration,
}

/// The smallest window a yamux stream can have (the yamux spec's 256 KiB), so also the most a
/// stream can hold: the crate never grows a window past what `max_connection_receive_window`
/// leaves, and the relay leaves nothing (`yamux_config`).
pub(crate) const STREAM_WINDOW: usize = yamux::DEFAULT_CREDIT as usize;

/// yamux ends the whole connection when a stream goes past its own cap, so its cap is twice the
/// relay's: `max_streams` for the device's streams (the relay resets one past that itself) and as
/// many again for the relay's (pushes, `incoming`, relayed streams).
pub(crate) fn yamux_config(l: TcpLimits) -> yamux::Config {
    let n = 2 * l.max_streams.max(1);
    let mut c = yamux::Config::default();
    // In this order: each setter checks the pair against the other's current value.
    c.set_max_num_streams(n);
    c.set_max_connection_receive_window(Some(n * STREAM_WINDOW));
    c
}

impl TcpLink {
    /// Starts yamux (the relay is the server: even stream ids) on `io`, a finished TLS connection.
    pub(crate) fn start<S>(io: S, limits: TcpLimits) -> Arc<TcpLink>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (cmds, cmd_rx) = mpsc::unbounded_channel();
        let (in_tx, in_rx) = mpsc::channel(limits.max_streams.max(1));
        let (done_tx, done) = watch::channel(false);
        let closing = Arc::new(AtomicBool::new(false));
        tokio::spawn(drive(io, limits, cmd_rx, in_tx, closing.clone(), done_tx));
        Arc::new(TcpLink { cmds, inbound: tokio::sync::Mutex::new(in_rx), closing, done })
    }

    async fn open(&self) -> io::Result<yamux::Stream> {
        let (tx, rx) = oneshot::channel();
        self.cmds.send(Cmd::Open(tx)).map_err(|_| io::Error::other("connection closed"))?;
        rx.await.map_err(|_| io::Error::other("connection closed"))?
    }

    async fn accept(&self) -> Option<(yamux::Stream, Option<Slot>)> {
        self.inbound.lock().await.recv().await
    }

    fn close(&self, code: u32, reason: &[u8]) {
        if !self.closing.swap(true, Ordering::AcqRel) {
            let _ = self.cmds.send(Cmd::Close(code, String::from_utf8_lossy(reason).into_owned()));
        }
    }

    async fn closed(&self) {
        let mut d = self.done.clone();
        let _ = d.wait_for(|x| *x).await;
    }
}

/// Counts when bytes last came in.
struct Idle<S> {
    inner: S,
    start: Instant,
    last_ms: Arc<AtomicU64>,
}

impl<S: AsyncRead + Unpin> AsyncRead for Idle<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let r = Pin::new(&mut self.inner).poll_read(cx, buf);
        if buf.filled().len() > before {
            self.last_ms.store(self.start.elapsed().as_millis() as u64, Ordering::Relaxed);
        }
        r
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Idle<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

enum Ev {
    Inbound(yamux::Stream),
    Gone,
    Opened(yamux::Result<yamux::Stream>),
    Cmd(Option<Cmd>),
    CloseSent,
    Tick,
}

/// How long a close waits for its `close` line to go out, and then for the yamux and TLS close.
const CLOSE_WAIT: Duration = Duration::from_secs(1);

/// Runs one connection: hands the device's streams to `accept`, opens the relay's, pings (yamux
/// itself, every 10 s), and ends it when the socket does, when nothing came in for `idle`, or on
/// `close` (the `close` line on a fresh stream, then yamux's GoAway, TLS close_notify, FIN).
async fn drive<S>(
    io: S,
    limits: TcpLimits,
    mut cmds: mpsc::UnboundedReceiver<Cmd>,
    inbound: mpsc::Sender<(yamux::Stream, Option<Slot>)>,
    closing: Arc<AtomicBool>,
    done: watch::Sender<bool>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let last_ms = Arc::new(AtomicU64::new(0));
    let live = Arc::new(AtomicUsize::new(0));
    let start = Instant::now();
    let socket = Idle { inner: io, start, last_ms: last_ms.clone() }.compat();
    let mut conn = yamux::Connection::new(socket, yamux_config(limits), yamux::Mode::Server);
    let mut opens: VecDeque<oneshot::Sender<io::Result<yamux::Stream>>> = VecDeque::new();
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    let mut close: Option<(u32, String)> = None;
    let mut close_by: Option<Instant> = None;
    let mut closer: Option<Pin<Box<dyn Future<Output = ()> + Send>>> = None;
    let mut say_goodbye = false;
    loop {
        let want_stream = !opens.is_empty() || (close.is_some() && closer.is_none());
        let ev = poll_fn(|cx| {
            match conn.poll_next_inbound(cx) {
                Poll::Ready(Some(Ok(s))) => return Poll::Ready(Ev::Inbound(s)),
                Poll::Ready(Some(Err(_)) | None) => return Poll::Ready(Ev::Gone),
                Poll::Pending => {}
            }
            if let Some(c) = closer.as_mut() {
                if c.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(Ev::CloseSent);
                }
            }
            if want_stream {
                if let Poll::Ready(r) = conn.poll_new_outbound(cx) {
                    return Poll::Ready(Ev::Opened(r));
                }
            }
            if close.is_none() {
                if let Poll::Ready(c) = cmds.poll_recv(cx) {
                    return Poll::Ready(Ev::Cmd(c));
                }
            }
            if tick.poll_tick(cx).is_ready() {
                return Poll::Ready(Ev::Tick);
            }
            Poll::Pending
        })
        .await;
        match ev {
            Ev::Inbound(s) => {
                // While closing, past the cap, or with the queue full: dropped, which resets it.
                if close.is_none() && live.fetch_add(1, Ordering::AcqRel) < limits.max_streams {
                    let _ = inbound.try_send((s, Some(Slot(live.clone()))));
                } else {
                    live.fetch_sub(1, Ordering::AcqRel);
                }
            }
            Ev::Gone => break,
            Ev::Opened(r) => {
                if let Some((code, reason)) = close.as_ref().filter(|_| closer.is_none()) {
                    let Ok(s) = r else { break };
                    let mut line = json!({"op": "close", "code": code, "reason": reason}).to_string().into_bytes();
                    line.push(b'\n');
                    closer = Some(Box::pin(async move {
                        let mut s = s.compat();
                        if s.write_all(&line).await.is_ok() && s.shutdown().await.is_ok() {
                            // Until the device has read the line and closed its end: a socket closed
                            // with the device's bytes unread resets the connection, and a reset can
                            // take the line the device has not read yet with it. CLOSE_WAIT bounds this.
                            let mut sink = [0u8; 64];
                            while matches!(s.read(&mut sink).await, Ok(n) if n > 0) {}
                        }
                    }));
                } else if let Some(tx) = opens.pop_front() {
                    let _ = tx.send(r.map_err(io::Error::other));
                }
            }
            Ev::Cmd(Some(Cmd::Open(tx))) => opens.push_back(tx),
            Ev::Cmd(Some(Cmd::Close(code, reason))) => {
                closing.store(true, Ordering::Release);
                close = Some((code, reason));
                close_by = Some(Instant::now() + CLOSE_WAIT);
                opens.clear();
                say_goodbye = true;
            }
            // Every handle is gone: close quietly.
            Ev::Cmd(None) => {
                say_goodbye = true;
                break;
            }
            Ev::CloseSent => break,
            Ev::Tick => {
                if close_by.is_some_and(|t| Instant::now() >= t) {
                    break;
                }
                let quiet = start.elapsed().saturating_sub(Duration::from_millis(last_ms.load(Ordering::Relaxed)));
                if close.is_none() && quiet >= limits.idle {
                    break;
                }
            }
        }
    }
    closing.store(true, Ordering::Release);
    drop(inbound);
    opens.clear();
    if say_goodbye {
        let _ = tokio::time::timeout(CLOSE_WAIT, poll_fn(|cx| conn.poll_close(cx))).await;
    }
    drop(conn);
    let _ = done.send(true);
}
