//! Sending a file into a session of another device (spec §4.2, put).

use super::fetch::refusal;
use super::{store, BROKEN, CHUNK, IDLE};
use crate::Pipe;
use rapp_net::line::{ok, read_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::fs::File;
use std::future::Future;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio::time::timeout;

/// How long the other device has for its last word after the last byte: what is still on its way (1 MiB in a channel)
/// can take minutes through a slow relay.
const LAST_WAIT: Duration = Duration::from_secs(300);
/// The same when it takes no more bytes: why not may come right behind.
const WHY_WAIT: Duration = Duration::from_secs(5);
/// Every byte was sent but the connection went, the other device kept silent, or the put was given up, before its last word.
const NO_ANSWER: &str = "no answer";
/// The time between two lines about how far a put is, at least.
const TELL_EVERY: Duration = Duration::from_millis(250);

/// The other device, as the one who sends it a file reaches it.
pub trait Taker: Sync {
    /// `op` to it, as in `Giver::ask`.
    fn ask(&self, op: &Op) -> impl Future<Output = Result<(Pipe, Value), String>> + Send;

    /// The first `sent` bytes of the file are there or on their way: told before the first goes, for what the device already
    /// has, and whenever some went.
    fn moves(&self, sent: u64);

    /// Once the file is no longer to be sent; never, while it is.
    fn unwanted(&self) -> impl Future<Output = ()> + Send;
}

/// A file to send, open for reading. Whoever opened it has checked that it may leave this device.
pub struct Source {
    pub file: File,
    pub size: u64,
    /// In ms.
    pub mtime: u64,
    /// What it is to be called there.
    pub name: String,
}

/// Sends `src` into session `term` of `device`, which `taker` is: `{"ok":true,"path","addr"}` with its path there. `moved` counts
/// the bytes that went. Nothing the other device says is taken at its word, and its path is one that can be pasted into a
/// terminal. `again`: not the first put of it, and none before has succeeded as far as the sender knows. When it is there all
/// the same, that one's path is wanted and no second copy.
pub async fn put(taker: &impl Taker, device: &str, term: &str, src: Source, again: bool, moved: &mut u64) -> Result<Value, String> {
    let Source { file, size, mtime, name } = src;
    let (s, head) = taker.ask(&Op::ResPut { term: term.into(), name, size, offset: 0, mtime, again }).await?;
    let have = head["have"].as_u64().filter(|h| *h <= size).ok_or("bad reply")?;
    taker.moves(have);
    let last = upload(s, file, (have, size, mtime), taker, moved).await?;
    if last["ok"] != true {
        return Err(refusal(&last));
    }
    let path = last["path"].as_str().filter(|p| absolute(p) && !p.contains(char::is_control)).ok_or("bad reply")?;
    Ok(ok(json!({"path": path, "addr": rapp_net::res_addr::format(device, term, path)})))
}

/// `work` to its end, which is a put whose `Taker::moves` leaves `(sent, size)` in `far`. Meanwhile `tell` gets the latest of
/// those, at most 4 times a second. It writes a line, so once begun it is not cut off; the put does not wait for it.
pub async fn telling<T, F: Future<Output = ()>>(work: impl Future<Output = T>, mut far: watch::Receiver<(u64, u64)>, mut tell: impl FnMut(u64, u64) -> F) -> T {
    let mut work = std::pin::pin!(work);
    loop {
        tokio::select! {
            biased;
            r = &mut work => return r,
            // An error, once nothing moves any more, leaves only the work to wait for.
            Ok(()) = far.changed() => {}
        }
        let (sent, size) = *far.borrow_and_update();
        {
            let mut line = std::pin::pin!(tell(sent, size));
            tokio::select! {
                r = &mut work => {
                    line.await;
                    return r;
                }
                _ = &mut line => {}
            }
        }
        tokio::select! {
            r = &mut work => return r,
            _ = tokio::time::sleep(TELL_EVERY) => {}
        }
    }
}

/// Whether `path` is absolute on the system it comes from, whichever that is.
fn absolute(path: &str) -> bool {
    path.starts_with('/') || path.starts_with(r"\\") || matches!(path.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic())
}

/// Sends the bytes of `file` from `have` to `size` as of `mtime` (`range`), and gives the other device's last line. That one may refuse
/// at any point and then read no more, so it is listened to all the while.
async fn upload(s: Pipe, file: File, range: (u64, u64, u64), taker: &impl Taker, moved: &mut u64) -> Result<Value, &'static str> {
    let (mut r, mut w) = tokio::io::split(s);
    let mut last = std::pin::pin!(read_json(&mut r));
    let end = tokio::select! {
        biased;
        end = send(&mut w, file, range, |at| taker.moves(at), moved) => end,
        said = &mut last => return match said {
            Ok(v) if v["ok"] == true => Err("bad reply"),
            said => said.map_err(|_| BROKEN),
        },
        _ = taker.unwanted() => return Err(BROKEN),
    };
    let wait = match end {
        "ok" => LAST_WAIT,
        BROKEN => WHY_WAIT,
        _ => return Err(end),
    };
    // The last word may come before this is done.
    let flushing = async {
        if end == "ok" {
            let _ = timeout(IDLE, w.flush()).await;
        }
        std::future::pending::<()>().await
    };
    let said = tokio::select! {
        biased;
        said = timeout(wait, last) => said.ok().and_then(Result::ok),
        _ = taker.unwanted() => None,
        _ = flushing => None,
    };
    match said {
        Some(v) if end == "ok" || v["ok"] != true => Ok(v),
        // Every byte went, so the file may have landed, also when nobody waits any more: only `again` makes no copy.
        _ if end == "ok" => Err(NO_ANSWER),
        _ => Err(BROKEN),
    }
}

/// Sends the bytes of `file` from `offset` to `size`; `sent` counts them. `ok`, `changed` (it no longer has the `size` and
/// `mtime` the other side was told) or `BROKEN` (so does one that cannot be read on). What was read before a file is
/// written over does not go with what is read after, so the last bytes are only sent once all of them are known to be of
/// one version: without those the other side has no whole file. `moves` is called whenever some went, with the place in the file they reach to.
pub async fn send(s: &mut (impl AsyncWrite + Unpin), file: File, (offset, size, mtime): (u64, u64, u64), moves: impl Fn(u64), sent: &mut u64) -> &'static str {
    let (mut file, mut buf) = (tokio::fs::File::from_std(file), vec![0; CHUNK]);
    let mut left = size.saturating_sub(offset);
    if left > 0 && file.seek(std::io::SeekFrom::Start(offset)).await.is_err() {
        return BROKEN;
    }
    while left > 0 {
        let most = left.min(CHUNK as u64) as usize;
        let mut out = match timeout(IDLE, file.read(&mut buf[..most])).await {
            Ok(Ok(n)) if n > 0 => &buf[..n],
            Ok(Ok(_)) => return "changed",
            _ => return BROKEN,
        };
        if out.len() as u64 == left {
            match file.metadata().await {
                Ok(m) if (m.len(), store::mtime_ms(&m)) == (size, mtime) => {}
                Ok(_) => return "changed",
                Err(_) => return BROKEN,
            }
        }
        while !out.is_empty() {
            match timeout(IDLE, s.write(out)).await {
                Ok(Ok(n)) if n > 0 => {
                    (out, left, *sent) = (&out[n..], left - n as u64, *sent + n as u64);
                    moves(size - left);
                }
                _ => return BROKEN,
            }
        }
    }
    "ok"
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_net::line::write_json;
    use std::cell::RefCell;
    use std::io::Write;
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use tokio::io::DuplexStream;

    /// Wants the file sent to the end, or for so long.
    struct Waits(Option<Duration>);

    impl Taker for Waits {
        async fn ask(&self, _: &Op) -> Result<(Pipe, Value), String> {
            unreachable!()
        }

        fn moves(&self, _: u64) {}

        async fn unwanted(&self) {
            match self.0 {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending().await,
            }
        }
    }

    /// Takes every byte at once, but is never done with a flush.
    struct NoFlush(DuplexStream);

    impl tokio::io::AsyncRead for NoFlush {
        fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut tokio::io::ReadBuf<'_>) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.0).poll_read(cx, buf)
        }
    }

    impl AsyncWrite for NoFlush {
        fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
            Pin::new(&mut self.0).poll_write(cx, buf)
        }

        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Poll::Pending
        }

        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Poll::Pending
        }
    }

    /// A file of 300 000 bytes, open for reading, and for changing.
    fn files() -> (std::fs::File, std::fs::File) {
        let mut w = tempfile::NamedTempFile::new().unwrap();
        w.write_all(&vec![7; 300_000]).unwrap();
        (w.reopen().unwrap(), w.into_file())
    }

    /// What `send` gives for `file` as it was told with `size` and `mtime`, and how many bytes came.
    async fn sent_as(file: std::fs::File, offset: u64, size: u64, mtime: u64) -> ((u64, &'static str), usize) {
        let (near, mut far) = tokio::io::duplex(1000);
        let mut near: Pipe = Box::new(near);
        let mut got = Vec::new();
        let give = async move {
            let mut sent = 0;
            let end = send(&mut near, file, (offset, size, mtime), |_| {}, &mut sent).await;
            (sent, end)
        };
        let (r, n) = tokio::join!(give, far.read_to_end(&mut got));
        (r, n.unwrap())
    }

    fn time(f: &std::fs::File) -> u64 {
        store::mtime_ms(&f.metadata().unwrap())
    }

    /// The same, told with the time it has now.
    async fn sent(file: std::fs::File, offset: u64, size: u64) -> ((u64, &'static str), usize) {
        let mtime = time(&file);
        sent_as(file, offset, size, mtime).await
    }

    #[tokio::test]
    async fn exactly_what_was_announced_is_sent() {
        assert_eq!(sent(files().0, 0, 300_000).await, ((300_000, "ok"), 300_000));
        assert_eq!(sent(files().0, 299_000, 300_000).await, ((1000, "ok"), 1000));
        for offset in [300_000, 300_001, u64::MAX] {
            assert_eq!(sent(files().0, offset, 300_000).await, ((0, "ok"), 0));
        }
        let empty = tempfile::tempfile().unwrap();
        assert_eq!(sent(empty, 0, 0).await, ((0, "ok"), 0));
    }

    #[tokio::test]
    async fn the_last_bytes_of_a_file_that_changed_are_not_sent() {
        // In whole chunks: what was sent before the last one.
        let before = 300_000 / CHUNK as u64 * CHUNK as u64;
        // It has grown since, or got shorter.
        let (r, mut w) = files();
        w.write_all(&[8; 1000]).unwrap();
        assert_eq!(sent(r, 0, 300_000).await, ((before, "changed"), before as usize));
        let (r, w) = files();
        w.set_len(200_000).unwrap();
        assert_eq!(sent(r, 0, 300_000).await, ((200_000, "changed"), 200_000));
        // Written over: the size is the same, the time is not. A time is told in ms, so less than one is no change.
        let at = |us| std::time::UNIX_EPOCH + Duration::from_micros(us);
        for (us, want) in [(1_700_000_000_123_000, (300_000, "ok")), (1_700_000_000_123_456, (300_000, "ok")), (1_700_000_000_124_000, (before, "changed")), (1_600_000_000_000_000, (before, "changed"))] {
            let (r, w) = files();
            w.set_modified(at(us)).unwrap();
            assert_eq!(sent_as(r, 0, 300_000, 1_700_000_000_123).await, (want, want.0 as usize), "{us}");
        }
        let (r, _w) = files();
        assert_eq!(sent_as(r, 299_000, 300_000, 1).await, ((0, "changed"), 0), "one chunk is the last");
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_read_has_not_changed() {
        let t = tempfile::NamedTempFile::new().unwrap();
        let w = std::fs::File::options().write(true).open(t.path()).unwrap();
        assert_eq!(sent(w, 0, 300_000).await, ((0, BROKEN), 0));
        #[cfg(unix)]
        {
            // No place in it can be gone to.
            let (r, _w) = std::io::pipe().unwrap();
            assert_eq!(sent(std::os::fd::OwnedFd::from(r).into(), 1000, 300_000).await, ((0, BROKEN), 0));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_reader_that_stands_still_is_given_up() {
        let (near, _far) = tokio::io::duplex(1000);
        let mut near: Pipe = Box::new(near);
        let (began, told) = (tokio::time::Instant::now(), RefCell::new(vec![]));
        let (file, mut sent) = (files().0, 0);
        let mtime = time(&file);
        assert_eq!(send(&mut near, file, (200, 300_000, mtime), |n| told.borrow_mut().push(n), &mut sent).await, BROKEN);
        assert_eq!((sent, began.elapsed()), (1000, IDLE));
        assert_eq!(told.take(), [1200], "where it is in the file");
    }

    /// What `upload` gives for a file of `len` bytes announced with 3000, and how many it sent, against `far`.
    async fn run<F: std::future::Future<Output = ()>>(len: usize, far: impl FnOnce(DuplexStream) -> F) -> (Result<Value, &'static str>, u64) {
        run_for(None, len, far).await
    }

    /// The same, where the file is wanted for `wanted`.
    async fn run_for<F: std::future::Future<Output = ()>>(wanted: Option<Duration>, len: usize, far: impl FnOnce(DuplexStream) -> F) -> (Result<Value, &'static str>, u64) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(&vec![7; len]).unwrap();
        let (near, other) = tokio::io::duplex(1000);
        let (file, mut moved) = (f.reopen().unwrap(), 0);
        let mtime = time(&file);
        let taker = Waits(wanted);
        let work = upload(Box::new(near), file, (0, 3000, mtime), &taker, &mut moved);
        let other = async {
            far(other).await;
            std::future::pending::<()>().await
        };
        let r = tokio::select! {
            r = work => r,
            _ = other => unreachable!(),
        };
        (r, moved)
    }

    /// Takes all 3000 bytes, and says so `secs` later.
    async fn late(mut s: DuplexStream, secs: u64) {
        s.read_exact(&mut [0; 3000]).await.unwrap();
        tokio::time::sleep(Duration::from_secs(secs)).await;
        let _ = write_json(&mut s, &ok(json!({}))).await;
        std::future::pending().await
    }

    #[tokio::test(start_paused = true)]
    async fn the_last_word_may_take_five_minutes() {
        assert_eq!(run(3000, |s| late(s, 299)).await, (Ok(ok(json!({}))), 3000));
        assert_eq!(run(3000, |s| late(s, 301)).await, (Err(NO_ANSWER), 3000));
    }

    #[tokio::test]
    async fn a_connection_lost_after_the_last_byte_is_no_answer() {
        let gone = |mut s: DuplexStream| async move {
            s.read_exact(&mut [0; 3000]).await.unwrap();
            drop(s);
            std::future::pending().await
        };
        assert_eq!(run(3000, gone).await, (Err(NO_ANSWER), 3000));
    }

    #[tokio::test(start_paused = true)]
    async fn one_given_up_after_the_last_byte_may_have_landed() {
        let began = tokio::time::Instant::now();
        let wanted = Some(Duration::from_secs(10));
        assert_eq!(run_for(wanted, 3000, |s| late(s, 60)).await, (Err(NO_ANSWER), 3000));
        // Not so before it.
        let still = |s: DuplexStream| async move {
            let _open = s;
            std::future::pending().await
        };
        assert_eq!(run_for(wanted, 3000, still).await, (Err(BROKEN), 1000));
        assert_eq!(began.elapsed(), Duration::from_secs(20));
    }

    /// The other device has it all: its last word may be there before there is an end to sending nothing.
    #[tokio::test]
    async fn nothing_left_to_send_needs_only_the_last_word() {
        let f = tempfile::NamedTempFile::new().unwrap();
        let (near, mut far) = tokio::io::duplex(1000);
        write_json(&mut far, &ok(json!({"path":"/a"}))).await.unwrap();
        let mut moved = 0;
        let r = upload(Box::new(NoFlush(near)), f.reopen().unwrap(), (3000, 3000, 1), &Waits(None), &mut moved).await;
        assert_eq!((r, moved), (Ok(ok(json!({"path":"/a"}))), 0));
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_takes_no_more_is_given_up() {
        let began = tokio::time::Instant::now();
        let still = |s: DuplexStream| async move {
            let _open = s;
            std::future::pending().await
        };
        assert_eq!(run(3000, still).await, (Err(BROKEN), 1000));
        assert_eq!(began.elapsed(), IDLE + WHY_WAIT);
    }

    #[tokio::test]
    async fn a_file_that_got_shorter_has_changed() {
        let all = |mut s: DuplexStream| async move {
            let _ = s.read_to_end(&mut Vec::new()).await;
        };
        assert_eq!(run(2000, all).await, (Err("changed"), 2000));
    }

    #[tokio::test]
    async fn done_before_the_last_byte_is_no_answer() {
        let early = |mut s: DuplexStream| async move {
            write_json(&mut s, &ok(json!({"path":"/a"}))).await.unwrap();
            std::future::pending().await
        };
        assert_eq!(run(3000, early).await.0, Err("bad reply"));
    }

    #[tokio::test(start_paused = true)]
    async fn how_far_it_is_is_told_four_times_a_second() {
        let (far, at) = watch::channel((0, 9000));
        let (began, mut told) = (tokio::time::Instant::now(), vec![]);
        let work = async move {
            tokio::time::sleep(Duration::from_millis(5)).await;
            for n in 1..=100 {
                far.send_replace((n, 9000));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            // The last word takes its time, and nothing moves: the last bytes are told all the same.
            drop(far);
            tokio::time::sleep(Duration::from_secs(200)).await;
            "done"
        };
        let r = telling(work, at, |sent, size| {
            told.push((began.elapsed().as_millis(), sent, size));
            std::future::ready(())
        })
        .await;
        assert_eq!((r, began.elapsed().as_secs()), ("done", 201));
        assert!(told.windows(2).all(|w| w[1].0 - w[0].0 >= 250 && w[1].1 > w[0].1), "{told:?}");
        assert_eq!((told.len(), told[0], told[4].1), (5, (5, 1, 9000), 100), "{told:?}");
    }

    /// The one it is told to is slow: the put goes on, and its end does not cut the line in two.
    #[tokio::test(start_paused = true)]
    async fn a_line_about_how_far_it_is_is_whole() {
        let (far, at) = watch::channel((0, 2));
        let (ended, said) = (RefCell::new(None), RefCell::new(vec![]));
        let work = async {
            far.send_replace((1, 2));
            tokio::time::sleep(Duration::from_secs(1)).await;
            *ended.borrow_mut() = Some(tokio::time::Instant::now());
        };
        let began = tokio::time::Instant::now();
        let said = &said;
        let tell = |sent, _| async move {
            said.borrow_mut().push(format!("begin {sent}"));
            tokio::time::sleep(Duration::from_secs(3)).await;
            said.borrow_mut().push(format!("end {sent}"));
        };
        telling(work, at, tell).await;
        assert_eq!((ended.take().map(|t| t - began), began.elapsed()), (Some(Duration::from_secs(1)), Duration::from_secs(3)));
        assert_eq!(said.take(), ["begin 1", "end 1"]);
    }

    #[test]
    fn absolute_table() {
        for p in ["/a", r"C:\a", "C:/a", r"\\?\C:\a"] {
            assert!(absolute(p), "{p}");
        }
        for p in ["", "a", "a/b", "C:", "C:a", r"\a"] {
            assert!(!absolute(p), "{p}");
        }
    }
}
