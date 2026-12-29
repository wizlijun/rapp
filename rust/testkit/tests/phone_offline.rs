#![cfg(unix)]
//! A phone that loses its network for a while (phone-offline phase 1): the terminal on A goes on meanwhile. Once the
//! phone is back, the scrollback holds every line said while it was away, and a question asked then can be seen and
//! answered. The hub reaches the relay only through a gate the test closes; A stays on the relay all along.

mod common;

use common::live_term::{bins_real, Win};
use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

/// How long the hub may take to see the network go and come back (probes every 2 s, backoff up to 10 s).
const NET: Duration = Duration::from_secs(30);

/// A on the relay with one terminal, and a hub whose way to the relay can be cut.
struct Offline {
    hub: Hub,
    gate: LanGate,
    a: TestService,
    win: Win,
    scratch: tempfile::TempDir,
    reqs: u32,
    _rig: RelayRig,
    _hub_home: tempfile::TempDir,
    _bins: tempfile::TempDir,
}

impl Offline {
    /// The terminal `name` runs `script` (sh, in the scratch dir, whose path is `{dir}` in it).
    async fn start(name: &str, script: &str) -> Offline {
        let rig = RelayRig::start().await;
        let (bins, scratch) = (bins_real(), tempfile::tempdir().unwrap());
        let dir = bins.path().to_path_buf();
        // A dead LAN address: the hub can only go through the relay.
        let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| o.bin_dir = Some(dir)).await;
        let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
        wait_status(&mut ipc, |s| s["relay"] == "connected").await;
        std::fs::write(a.home.path().join("term.json"), r#"{"allow":true}"#).unwrap();
        let prog = scratch.path().join("prog.sh");
        std::fs::write(&prog, script.replace("{dir}", scratch.path().to_str().unwrap())).unwrap();
        let win = Win::run(&a.home.path().join("term"), scratch.path(), name, &["/bin/sh", prog.to_str().unwrap()]);
        let gate = LanGate::start().await;
        gate.forward_to(rig.addr.parse().unwrap());
        gate.open();
        let hub_home = tempfile::tempdir().unwrap();
        hub_relay(hub_home.path(), &gate.addr(), &rig.key);
        let mut hub = Hub::start(hub_home.path(), bins.path());
        hub.wait_net(NET, up).await;
        let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":"add"})).await;
        assert_eq!(r["event"], "host_added", "{r}");
        Offline { hub, gate, a, win, scratch, reqs: 0, _rig: rig, _hub_home: hub_home, _bins: bins }
    }

    fn path(&self, f: &str) -> PathBuf {
        self.scratch.path().join(f)
    }

    /// The answer to `v`, by its own `req`; events pushed meanwhile are passed over.
    async fn call(&mut self, mut v: Value) -> Value {
        self.reqs += 1;
        let req = format!("r{}", self.reqs);
        v["req"] = json!(req);
        self.hub.send(v).await;
        let end = tokio::time::Instant::now() + NET;
        loop {
            let r = tokio::time::timeout_at(end, self.hub.next()).await.unwrap_or_else(|_| panic!("no answer to {req}"));
            if r["req"] == req.as_str() {
                return r;
            }
        }
    }

    /// The terminal `name` as the hub lists it, once `pred` takes it.
    async fn row(&mut self, name: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let end = tokio::time::Instant::now() + NET;
        loop {
            let id = self.a.id.clone();
            let r = self.call(json!({"cmd":"terms","id":id})).await;
            let row = r["terms"].as_array().into_iter().flatten().find(|t| t["name"] == name).cloned();
            if let Some(t) = row.filter(&pred) {
                return t;
            }
            assert!(tokio::time::Instant::now() < end, "never the row wanted: {r}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// The phone loses its network: nothing gets to the relay or back, and the hub sees it is down.
    async fn cut(&mut self) {
        self.gate.close();
        self.hub.wait_net(NET, |v| v["level"] == "down").await;
    }

    /// The network is back, and the hub sees it.
    async fn mend(&mut self) {
        self.gate.open();
        self.hub.wait_net(NET, up).await;
    }
}

/// The hub has the relay again (strong, ok or weak).
fn up(v: &Value) -> bool {
    v["level"] != "down" && v["level"] != "none"
}

/// The phone's view of a terminal: an embedded session through the hub, as the app opens it.
struct View {
    lines: Lines<BufReader<OwnedReadHalf>>,
    w: OwnedWriteHalf,
    pane: String,
}

impl View {
    async fn open(o: &mut Offline, term: &str) -> View {
        let id = o.a.id.clone();
        let r = o.call(json!({"cmd":"open","id":id,"app":term,"embed":true})).await;
        assert_eq!(r["event"], "opened", "{r}");
        let (port, token) = (r["port"].as_u64().unwrap() as u16, r["token"].as_str().unwrap().to_string());
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (r, w) = tcp.into_split();
        let mut v = View { lines: BufReader::new(r).lines(), w, pane: String::new() };
        v.put(Value::String(token)).await;
        assert_eq!(v.next().await["t"], "hello");
        let panes = v.until("panes").await;
        v.pane = panes["panes"][0]["id"].as_str().unwrap().to_string();
        v.put(json!({"t":"view","pane":null,"cols":80,"rows":24})).await;
        v.until("screen").await;
        v
    }

    async fn put(&mut self, m: Value) {
        let line = match m {
            Value::String(s) => format!("{s}\n"),
            m => format!("{m}\n"),
        };
        self.w.write_all(line.as_bytes()).await.unwrap();
    }

    async fn next(&mut self) -> Value {
        let line = tokio::time::timeout(WAIT, self.lines.next_line()).await.expect("a session line in time").unwrap();
        serde_json::from_str(&line.expect("the session is open")).unwrap()
    }

    /// The next message of kind `t`; screens and the like are passed over.
    async fn until(&mut self, t: &str) -> Value {
        loop {
            let m = self.next().await;
            assert_ne!(m["t"], "error", "{m}");
            if m["t"] == t {
                return m;
            }
        }
    }

    /// The whole scrollback, oldest row first, read page by page as the app scrolls up.
    async fn history(&mut self) -> Vec<String> {
        let mut rows: Vec<String> = Vec::new();
        loop {
            let pane = self.pane.clone();
            self.put(json!({"t":"history","pane":pane,"before":rows.len(),"lines":2000})).await;
            let h = self.until("history").await;
            let got: Vec<String> = h["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
            let done = got.is_empty() || rows.len() + got.len() >= h["hist"].as_u64().unwrap() as usize;
            rows.splice(0..0, got);
            if done {
                return rows;
            }
        }
    }
}

/// The numbers of the `L00001E` marks in `rows`, in order.
fn numbers(rows: &[String]) -> Vec<u32> {
    let mut out = Vec::new();
    for r in rows {
        let b = r.as_bytes();
        for i in 0..b.len().saturating_sub(6) {
            if b[i] == b'L' && b[i + 6] == b'E' && b[i + 1..i + 6].iter().all(u8::is_ascii_digit) {
                out.push(r[i + 1..i + 6].parse().unwrap());
            }
        }
    }
    out
}

/// The number in `f`, 0 while there is none.
fn count(f: &Path) -> u32 {
    std::fs::read_to_string(f).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

async fn until_count(f: &Path, n: u32) {
    let end = tokio::time::Instant::now() + WAIT;
    while count(f) < n {
        assert!(tokio::time::Instant::now() < end, "the program got to {} only", count(f));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Numbered lines until `stop` is there, then `Z<last>Z` and enough lines to push all of them into the scrollback.
const COUNTER: &str = r#"i=0
while [ ! -e '{dir}/stop' ]; do
  i=$((i+1))
  printf 'L%05dE\n' "$i"
  echo "$i" > '{dir}/count.tmp' && mv '{dir}/count.tmp' '{dir}/count'
  sleep 0.05
done
printf 'Z%05dZ\n' "$i"
j=0
while [ "$j" -lt 100 ]; do echo pad; j=$((j+1)); done
exec sleep 600
"#;

/// While the phone is offline the terminal keeps printing; back online, the phone opens it again and every line of
/// the outage is in the scrollback, none missing and none twice.
#[tokio::test]
async fn output_while_the_phone_is_offline_is_all_in_the_scrollback() {
    let mut o = Offline::start("count", COUNTER).await;
    let term = o.row("count", |_| true).await["id"].as_str().unwrap().to_string();
    let view = View::open(&mut o, &term).await;
    until_count(&o.path("count"), 5).await;

    o.cut().await;
    // The phone's view went with the network.
    drop(view);
    let at_cut = count(&o.path("count"));
    tokio::time::sleep(Duration::from_secs(3)).await;
    o.mend().await;
    let at_mend = count(&o.path("count"));
    assert!(at_mend >= at_cut + 20, "too few lines while offline: {at_cut} -> {at_mend}");

    let mut view = View::open(&mut o, &term).await;
    let more_end = tokio::time::Instant::now() + Duration::from_secs(10);
    while count(&o.path("count")) <= at_mend + 2 {
        assert!(
            tokio::time::Instant::now() < more_end,
            "terminal did not print 3 more lines after mend: count={} (at_mend={at_mend})",
            count(&o.path("count"))
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    std::fs::write(o.path("stop"), "").unwrap();
    // Once the last mark has gone into the scrollback, every line before it is there too.
    let end = tokio::time::Instant::now() + WAIT;
    let (rows, last) = loop {
        let rows = view.history().await;
        if let Some(z) = rows.iter().find_map(|r| r.trim().strip_prefix('Z').and_then(|s| s.strip_suffix('Z'))) {
            let last: u32 = z.parse().unwrap();
            break (rows, last);
        }
        assert!(tokio::time::Instant::now() < end, "the end mark never reached the scrollback: {rows:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(last > at_mend, "{last} after {at_mend}");
    let got = numbers(&rows);
    let missing: Vec<u32> = (1..=last).filter(|n| !got.contains(n)).collect();
    assert!(missing.is_empty(), "missing {missing:?} of 1..={last} (offline {at_cut}..{at_mend})");
    assert_eq!(got, (1..=last).collect::<Vec<_>>(), "out of order or twice");
    drop(view);
    o.hub.finish().await;
}

/// Asks once `go` is there; logs the answer line to `got.log`.
const ASKER: &str = r#"while [ ! -e '{dir}/go' ]; do sleep 0.05; done
echo 'zq which one?'
printf '\033]7501;state=blocked:kind=question\007'
IFS= read -r line
printf '%s\n' "$line" >> '{dir}/got.log'
printf '\033]7501;state=idle\007'
exec sleep 600
"#;

/// The terminal `name` as A itself lists it, once `pred` takes it.
async fn on_a(a: &TestService, name: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    ipc.send(json!({"cmd":"term_watch"})).await;
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        let v = tokio::time::timeout_at(end, ipc.next()).await.expect("A lists it in time");
        assert_eq!(v["ok"], true, "{v}");
        let row = v["terms"].as_array().into_iter().flatten().find(|t| t["name"] == name).cloned();
        if let Some(t) = row.filter(&pred) {
            return t;
        }
    }
}

fn blocked(t: &Value) -> bool {
    t["ps"]["state"] == "blocked"
}

/// A question comes while the phone is offline. Back online, the phone sees it, answers it by its number, and the
/// program gets the answer.
#[tokio::test]
async fn a_question_asked_while_the_phone_is_offline_is_answered_after() {
    let mut o = Offline::start("ask", ASKER).await;
    let term = o.row("ask", |t| !blocked(t)).await["id"].as_str().unwrap().to_string();

    o.cut().await;
    std::fs::write(o.path("go"), "").unwrap();
    let asked = on_a(&o.a, "ask", blocked).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    o.mend().await;

    let row = o.row("ask", blocked).await;
    assert_eq!(row["ps"]["kind"], "question", "{row}");
    assert_eq!(row["ps"]["seq"], asked["ps"]["seq"], "{row}");
    let id = o.a.id.clone();
    let seq = row["ps"]["seq"].as_u64().unwrap();
    let r = o.call(json!({"cmd":"reply_term","id":id,"term":term,"seq":seq,"text":"the second","enter":true})).await;
    assert_eq!(r["event"], "term_replied", "{r}");
    assert_eq!(o.win.wait_lines(1).await, ["the second"]);
    on_a(&o.a, "ask", |t| !blocked(t)).await;
    o.hub.finish().await;
}
