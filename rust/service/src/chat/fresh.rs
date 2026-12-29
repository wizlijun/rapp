//! What `chat ls` is made of, kept and read again in the background (chat-ls-fast 12-30): the round table asks every 2–3 s,
//! and one slow device, or the center service, kept every answer waiting on it (1.2–3 s). Each piece (a device's Host,
//! the seats, the roles, the asks, the owner's picture) is one [`Fresh`]: a call asks it again when it is older than a
//! moment, one ask at a time, and waits a little for the answer; past that it takes what was got last, with when.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;
// The runtime's clock, which tests can stop.
use tokio::time::Instant;

/// One value, got by an ask that runs on by itself.
pub struct Fresh<T> {
    inner: Mutex<Inner<T>>,
    /// Bumped each time an ask ends.
    done: watch::Sender<u64>,
}

struct Inner<T> {
    got: Option<(Instant, T)>,
    asking: bool,
    /// Bumped by [`Fresh::put`]: an ask begun before it brings what is older, and is dropped.
    put: u64,
}

impl<T> Default for Fresh<T> {
    fn default() -> Self {
        Fresh { inner: Mutex::new(Inner { got: None, asking: false, put: 0 }), done: watch::channel(0).0 }
    }
}

/// Clears `asking` however the ask ends (a panic, the runtime stopping), so that the next call asks again.
struct Asking<T: Send + 'static>(Arc<Fresh<T>>);

impl<T> Fresh<T> {
    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<T: Send + 'static> Drop for Asking<T> {
    fn drop(&mut self) {
        self.0.lock().asking = false;
        self.0.done.send_modify(|n| *n += 1);
    }
}

impl<T: Clone + Send + 'static> Fresh<T> {
    /// What was got last, and when.
    pub fn last(&self) -> Option<(Instant, T)> {
        self.lock().got.clone()
    }

    /// What was got last, or at `ask` (begun unless one is running already) when that is older than `again` of it; waits up
    /// to `wait` for that ask, or `first` when nothing was got within `within`. Whatever comes after goes into the next call.
    pub async fn get<F>(
        self: &Arc<Self>,
        again: impl Fn(&T) -> Duration,
        within: Duration,
        (wait, first): (Duration, Duration),
        ask: impl FnOnce() -> F,
    ) -> Option<(Instant, T)>
    where
        F: Future<Output = T> + Send + 'static,
    {
        let mut ended = self.done.subscribe();
        let wait = {
            let mut g = self.lock();
            if let Some((at, v)) = &g.got {
                if at.elapsed() < again(v) {
                    return g.got.clone();
                }
            }
            if !g.asking {
                g.asking = true;
                let (me, ask, put) = (self.clone(), ask(), g.put);
                tokio::spawn(async move {
                    let asking = Asking(me);
                    let v = ask.await;
                    let mut g = asking.0.lock();
                    if g.put == put {
                        g.got = Some((Instant::now(), v));
                    }
                });
            }
            if g.got.as_ref().is_some_and(|(at, _)| at.elapsed() < within) { wait } else { first }
        };
        let _ = tokio::time::timeout(wait, ended.changed()).await;
        self.last()
    }

    /// `v` got now (by what changed it here).
    pub fn put(&self, v: T) {
        let mut g = self.lock();
        g.got = Some((Instant::now(), v));
        g.put += 1;
    }
}

/// One [`Fresh`] for each key.
pub struct Each<T>(Mutex<HashMap<String, Arc<Fresh<T>>>>);

impl<T> Default for Each<T> {
    fn default() -> Self {
        Each(Mutex::default())
    }
}

impl<T> Each<T> {
    pub fn of(&self, key: &str) -> Arc<Fresh<T>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).entry(key.to_string()).or_default().clone()
    }
}

/// Seconds since the Unix epoch at `at`.
pub fn unix_at(at: Instant) -> u64 {
    crate::state::unix_now().saturating_sub(at.elapsed().as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const MS: Duration = Duration::from_millis(1);

    fn counted(n: &Arc<AtomicU32>, after: Duration) -> impl Future<Output = u32> + Send + 'static {
        let n = n.clone();
        async move {
            tokio::time::sleep(after).await;
            n.fetch_add(1, Ordering::SeqCst) + 1
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_ask_is_waited_for_a_little_then_taken_next_time() {
        let (f, n) = (Arc::new(Fresh::<u32>::default()), Arc::new(AtomicU32::new(0)));
        let get = |f: Arc<Fresh<u32>>, n: Arc<AtomicU32>| async move {
            f.get(|_| 1000 * MS, 15_000 * MS, (150 * MS, 600 * MS), || counted(&n, 2000 * MS)).await.map(|(_, v)| v)
        };
        // Nothing yet: waited for 600 ms, still nothing.
        let t = tokio::time::Instant::now();
        assert_eq!(get(f.clone(), n.clone()).await, None);
        assert_eq!(t.elapsed(), 600 * MS);
        // The ask runs on; a call meanwhile does not ask again.
        assert_eq!(get(f.clone(), n.clone()).await, None);
        // At 2.1 s it has come.
        tokio::time::sleep(900 * MS).await;
        assert_eq!(n.load(Ordering::SeqCst), 1, "asked once");
        // Given at once while it is new, then given while asked again, 150 ms at most.
        let t = tokio::time::Instant::now();
        assert_eq!(get(f.clone(), n.clone()).await, Some(1));
        assert_eq!(t.elapsed(), Duration::ZERO);
        tokio::time::sleep(1000 * MS).await;
        let t = tokio::time::Instant::now();
        assert_eq!(get(f.clone(), n.clone()).await, Some(1));
        assert_eq!(t.elapsed(), 150 * MS);
        tokio::time::sleep(2000 * MS).await;
        assert_eq!(get(f.clone(), n.clone()).await, Some(2), "what that ask got");
    }

    #[tokio::test(start_paused = true)]
    async fn a_quick_ask_is_given_at_once() {
        let (f, n) = (Arc::new(Fresh::<u32>::default()), Arc::new(AtomicU32::new(0)));
        let t = tokio::time::Instant::now();
        let got = f.get(|_| Duration::ZERO, Duration::from_secs(15), (150 * MS, 600 * MS), || counted(&n, 20 * MS)).await;
        assert_eq!((got.map(|g| g.1), t.elapsed()), (Some(1), 20 * MS));
        let got = f.get(|_| Duration::ZERO, Duration::from_secs(15), (150 * MS, 600 * MS), || counted(&n, 20 * MS)).await;
        assert_eq!(got.map(|g| g.1), Some(2), "asked again every time");
    }

    #[tokio::test(start_paused = true)]
    async fn long_unseen_is_waited_for_as_if_new() {
        let (f, n) = (Arc::new(Fresh::<u32>::default()), Arc::new(AtomicU32::new(0)));
        f.put(7);
        tokio::time::sleep(Duration::from_secs(20)).await;
        let t = tokio::time::Instant::now();
        let got = f.get(|_| Duration::ZERO, Duration::from_secs(15), (150 * MS, 600 * MS), || counted(&n, 400 * MS)).await;
        assert_eq!((got.map(|g| g.1), t.elapsed()), (Some(1), 400 * MS));
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_put_is_not_undone_by_an_older_ask() {
        let (f, n) = (Arc::new(Fresh::<u32>::default()), Arc::new(AtomicU32::new(0)));
        let got = f.get(|_| Duration::ZERO, Duration::from_secs(15), (150 * MS, 600 * MS), || counted(&n, 1000 * MS)).await;
        assert_eq!(got, None);
        f.put(9);
        tokio::time::sleep(2000 * MS).await;
        assert_eq!((n.load(Ordering::SeqCst), f.last().map(|g| g.1)), (1, Some(9)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_panicking_ask_is_asked_again() {
        let f = Arc::new(Fresh::<u32>::default());
        let got = f.get(|_| Duration::ZERO, Duration::from_secs(15), (150 * MS, 600 * MS), || async { panic!("boom") }).await;
        assert_eq!(got, None);
        let got = f.get(|_| Duration::ZERO, Duration::from_secs(15), (150 * MS, 600 * MS), || async { 3 }).await;
        assert_eq!(got.map(|g| g.1), Some(3));
    }
}
