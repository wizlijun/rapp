#![cfg(unix)]
//! What the timeline costs (session-history spec §8.2, F1–F6, and F9 of the plan): real holders, with it switched on and off in
//! turns. F7 and F8, which are about commands, are in rapp-testkit (`tests/term_perf.rs`).
//!
//! Not part of the normal tests: they take half an hour, and a machine that is busy with nothing else. One at a time, not niced:
//!
//! ```text
//! cargo test --release -p rapp-term --test perf -- --ignored --nocapture --test-threads 1
//! cargo test --release -p rapp-term --test perf --features slow-hist -- --ignored --nocapture --test-threads 1 f4
//! ```
//!
//! With `RAPP_PERF_BEFORE=<path of another rapp-term>` F1, F2 and F6 also compare with that one: what this version does with the
//! switch off as well is in none of the differences between on and off.
//!
//! "Off" is measured twice. When those two differ by half of what is allowed, the machine was too busy and the round is void.

#[path = "common/pty.rs"]
mod pty;
#[path = "common/records.rs"]
mod records;

use pty::{key_of, short_dir, socket_of, Viewer, Window, SEALED};
use rapp_term::pty::records::Index;
use rapp_term::pty::{hist, local, saved};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tokio::net::unix::OwnedWriteHalf;

const ROUNDS: usize = 5;
const MB_100: usize = 100_000_000;
/// How often the 100 MB are written in one run of F1.
const CATS: usize = 6;
/// After this a new terminal has written its snapshot and its title, and is quiet.
const SETTLE: Duration = Duration::from_millis(2500);
/// How many characters are sent in an echo run, and the first of them. Each is sent once, so that it can be told when it is shown.
const CHARS: u32 = 2000;
const FIRST: u32 = 0x4e00;

/// Reports 100 changes of its status a second, for 10 seconds, between `=BEGIN=` and `=END=`. Meanwhile it writes as much as it can
/// (`flood`), or a row for each change and whatever it reads (`echo`). The scrollback is full before, as it would take memory.
const STATES: &str = r#"
use strict; use Time::HiRes 'time';
my $flood = $ARGV[0] eq 'flood';
system 'stty', '-icanon', '-echo', 'min', '1';
sub out { my $s = shift; while (length $s) { my $n = syswrite STDOUT, $s; die unless $n; substr($s, 0, $n) = '' } }
my $row = 'the quick brown fox jumps over the lazy dog, and then once more ' . 'x' x 30 . "\n";
out($row x 100) for 1..120;
out('=GO='); sysread STDIN, my $go, 1; out('=BEGIN=');
my ($start, $n) = (time, 0);
while ((my $now = time) < $start + 10) {
    if ($now >= $start + $n / 100) {
        out("\e]7501;state=" . ($n++ % 2 ? 'blocked' : 'working') . "\a" . ($flood ? '' : $row));
    }
    my $wait = $flood ? 0 : $start + $n / 100 - time;
    vec(my $in = '', 0, 1) = 1;
    if (select $in, undef, undef, $wait > 0 ? $wait : 0) { sysread STDIN, my $got, 4096; out($got) unless $flood }
    out($row x 40) if $flood;
}
out($n > 950 ? '=END=' : '=TOO FEW=');
sleep 180;
"#;

/// One of the things compared.
#[derive(Clone)]
struct Arm {
    name: &'static str,
    history: bool,
    /// Instead of the one this is the test of.
    holder: Option<PathBuf>,
    /// Instead of a new and empty term directory.
    term: Option<PathBuf>,
}

fn arm(name: &'static str, history: bool) -> Arm {
    Arm { name, history, holder: None, term: None }
}

fn arms() -> Vec<Arm> {
    vec![arm("off", false), arm("on", true), arm("off again", false)]
}

/// The version before, if there is one to compare with.
fn before() -> Option<Arm> {
    let holder = PathBuf::from(std::env::var_os("RAPP_PERF_BEFORE")?);
    assert!(holder.is_absolute() && holder.is_file(), "RAPP_PERF_BEFORE is no program");
    Some(Arm { holder: Some(holder), ..arm("before", true) })
}

/// What `run` gives for each of `arms`, `n` times. They take turns, and each is the first one in some rounds.
async fn rounds<T, F: Future<Output = T>>(arms: &[Arm], n: usize, mut run: impl FnMut(Arm) -> F) -> Vec<(&'static str, Vec<T>)> {
    let mut got: Vec<_> = arms.iter().map(|a| (a.name, Vec::new())).collect();
    for round in 0..n {
        for i in 0..arms.len() {
            let i = (i + round) % arms.len();
            got[i].1.push(run(arms[i].clone()).await);
        }
    }
    got
}

fn median(of: &[f64]) -> f64 {
    percentile(of, 0.5)
}

fn percentile(of: &[f64], p: f64) -> f64 {
    let mut all = of.to_vec();
    all.sort_by(f64::total_cmp);
    all[((all.len() as f64 * p).ceil() as usize).max(1) - 1]
}

enum Limit {
    Percent(f64),
    Ms(f64),
}

/// Prints what was measured, and fails at the end: all of it is of interest then.
#[derive(Default)]
struct Report(Vec<String>);

impl Report {
    /// The medians of `what`, the smaller the better. Without a `limit` it is only told.
    fn compare<T>(&mut self, what: &str, got: &[(&'static str, Vec<T>)], limit: Option<Limit>, f: impl Fn(&T) -> f64) {
        println!("{what}");
        let all: Vec<(&str, Vec<f64>)> = got.iter().map(|(name, v)| (*name, v.iter().map(&f).collect())).collect();
        for (name, v) in &all {
            println!("  {name:<10} {:>9.3}   {:.3} – {:.3}   {v:.3?}", median(v), percentile(v, 0.0), percentile(v, 1.0));
        }
        let of = |name| all.iter().find(|(n, _)| *n == name).map(|(_, v)| median(v));
        for (a, b) in [("off again", "off"), ("on", "off"), ("off", "before"), ("on", "before")] {
            let (Some(x), Some(y)) = (of(a), of(b)) else { continue };
            let (more, max, unit) = match limit {
                Some(Limit::Percent(max)) => ((x / y - 1.0) * 100.0, max, "%"),
                Some(Limit::Ms(max)) => (x - y, max, "ms"),
                None => {
                    println!("  {a} - {b}: {:+.3} ({:+.2} %)", x - y, (x / y - 1.0) * 100.0);
                    continue;
                }
            };
            let noise = a == "off again";
            let ok = if noise { more.abs() <= max / 2.0 } else { more <= max };
            let verdict = match (ok, noise) {
                (true, _) => "ok",
                (false, true) => "VOID, the machine is too busy",
                (false, false) => "TOO MUCH",
            };
            println!("  {a} - {b}: {more:+.3} {unit} (at most {}): {verdict}", if noise { max / 2.0 } else { max });
            self.check(ok, format!("{what}: {a} - {b}: {more:+.3} {unit}: {verdict}"));
        }
    }

    fn check(&mut self, ok: bool, what: String) {
        if !ok {
            self.0.push(what);
        }
    }

    fn done(self) {
        assert!(self.0.is_empty(), "{:#?}", self.0);
    }
}

/// What came out of the window.
#[derive(Default)]
struct Seen {
    bytes: usize,
    /// The last few.
    tail: Vec<u8>,
    /// When each mark (`=WORD=`) was there, and how many bytes had come by then.
    marks: HashMap<&'static str, (Instant, usize)>,
    /// All of it, if it is to be kept.
    all: Option<All>,
}

#[derive(Default)]
struct All {
    bytes: Vec<u8>,
    /// Where each piece that was read ended, and when it came.
    pieces: Vec<(usize, Instant)>,
}

const MARKS: [&str; 3] = ["=GO=", "=BEGIN=", "=END="];

impl Seen {
    /// The marks may come again.
    fn forget(&mut self) {
        self.marks.clear();
        self.tail.clear();
    }

    fn add(&mut self, b: &[u8]) {
        let now = Instant::now();
        self.bytes += b.len();
        if let Some(all) = &mut self.all {
            all.bytes.extend_from_slice(b);
            all.pieces.push((all.bytes.len(), now));
        }
        // A mark may be anywhere in a piece, with much after it (the flood right behind `=BEGIN=`), and may begin in the piece
        // before: it is looked for in what that one left and the whole of this one. Every mark ends in '=', so a piece without
        // one completes none, and is not searched; one with is gone through once, from '=' to '='. The same with and without
        // what is measured.
        let keep = 256;
        if b.contains(&b'=') {
            let longest = MARKS.iter().map(|m| m.len()).max().unwrap_or(0);
            // Where the last piece and this one meet: a mark that begins in the one and ends in the other.
            let mut seam = self.tail.clone();
            seam.extend_from_slice(&b[..b.len().min(longest - 1)]);
            for at in [&seam[..], b] {
                for i in (0..at.len()).filter(|&i| at[i] == b'=') {
                    for m in MARKS {
                        if !self.marks.contains_key(m) && at[i..].starts_with(m.as_bytes()) {
                            self.marks.insert(m, (now, self.bytes));
                        }
                    }
                }
            }
        }
        self.tail.extend_from_slice(&b[b.len().saturating_sub(keep)..]);
        self.tail.drain(..self.tail.len().saturating_sub(keep));
    }
}

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).position(|w| w == what)
}

/// A terminal called `t` in a window.
struct Rig {
    win: Window,
    seen: Arc<Mutex<Seen>>,
    term: PathBuf,
    _dir: Option<tempfile::TempDir>,
}

impl Rig {
    fn start(arm: &Arm, command: &[&str], env: &[(&str, String)], keep: bool) -> Rig {
        let (dir, term) = match &arm.term {
            Some(t) => (None, t.clone()),
            None => {
                let d = short_dir();
                let term = d.path().join("t");
                (Some(d), term)
            }
        };
        std::fs::write(term.with_file_name("term.json"), json!({ "history": arm.history }).to_string()).unwrap();
        // Through a shell in each case, so that all begin alike. Behind it is this version, which the other one takes the place of.
        let other = arm.holder.as_ref().map(|h| h.to_str().unwrap());
        let through = match other {
            Some(h) => vec!["/bin/sh", "-c", "shift; exec \"$0\" \"$@\"", h],
            None => vec!["/bin/sh", "-c", "exec \"$0\" \"$@\""],
        };
        let seen = Arc::new(Mutex::new(Seen { all: keep.then(Default::default), ..Default::default() }));
        let sink = seen.clone();
        let args: Vec<&str> = ["--name", "t", "--"].iter().chain(command).copied().collect();
        let env: Vec<_> = env.iter().cloned().chain([("TERM", "xterm-256color".to_string())]).collect();
        let win = Window::start_into(&through, &term, &args, &env, &SEALED, move |b| sink.lock().unwrap().add(b));
        Rig { win, seen, term, _dir: dir }
    }

    /// Waits for `mark`; when it came, and how many bytes there were.
    async fn mark(&self, mark: &str) -> (Instant, usize) {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(m) = self.seen.lock().unwrap().marks.get(mark) {
                return *m;
            }
            assert!(Instant::now() < end, "never {mark}: {}", String::from_utf8_lossy(&self.seen.lock().unwrap().tail));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A column of `ps` for the holder.
    fn ps(&self, column: &str) -> String {
        let out = std::process::Command::new("ps").args(["-o", &format!("{column}="), "-p", &self.win.pid().to_string()]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// The seconds of processor time the holder has used.
    fn cpu(&self) -> f64 {
        self.ps("time").split(':').fold(0.0, |all, n| all * 60.0 + n.parse::<f64>().unwrap())
    }

    /// The memory of the holder, in MB.
    fn rss(&self) -> f64 {
        self.ps("rss").parse::<f64>().unwrap() / 1024.0
    }

    async fn timeline(&self) -> Vec<Value> {
        let key = key_of(&self.term, "t").await;
        let (mut lines, mut from) = (Vec::new(), Some(0));
        while let Some(at) = from {
            let Ok((page, next)) = hist::page(&self.term, &key, at) else { break };
            lines.extend(page);
            from = next;
        }
        lines
    }
}

fn count(timeline: &[Value], t: &str) -> usize {
    timeline.iter().filter(|l| l["t"] == t).count()
}

/// A viewer that only sends texts.
struct Texts(OwnedWriteHalf);

impl Texts {
    async fn connect(rig: &Rig) -> Texts {
        let sock = socket_of(&rig.term, rig.win.pid());
        let (mut r, w) = local::connect(&sock, "view", &local::token(&rig.term).unwrap()).await.unwrap().into_split();
        // The answers: nobody else is to wait for them.
        tokio::spawn(async move { tokio::io::copy(&mut r, &mut tokio::io::sink()).await });
        Texts(w)
    }

    async fn send(&mut self, t: &str) {
        self.0.write_all(format!("{}\n", json!({"t":"text","pane":"%0","data":t,"enter":false})).as_bytes()).await.unwrap();
    }

    /// 100 a second, for 10 seconds.
    async fn send_many(&mut self, from: Instant) {
        for i in 0..1000 {
            tokio::time::sleep_until((from + Duration::from_millis(i * 10)).into()).await;
            self.send("x").await;
        }
    }
}

/// What a run left: how much memory it took for good, in MB, and the lines of the timeline, of which some are stops.
struct Left {
    grown: f64,
    lines: usize,
    stops: usize,
}

async fn left(rig: &Rig, rss: f64) -> Left {
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let grown = rig.rss() - rss;
    let lines = rig.timeline().await;
    Left { grown, lines: lines.len(), stops: count(&lines, "stop") }
}

struct Output {
    /// Seconds for 100 MB, on the clock and of the holder's processor time.
    secs: f64,
    cpu: f64,
}

/// The time `cat` takes for `file` of 100 MB, until the window has all of it: on average, as every second one or so takes 2 %
/// longer, with each holder.
async fn cat(arm: &Arm, file: &Path) -> Output {
    let script = format!("printf =GO=; while read x; do cat '{}'; printf =END=; done", file.display());
    let mut rig = Rig::start(arm, &["/bin/sh", "-c", &script], &[], false);
    rig.mark("=GO=").await;
    tokio::time::sleep(SETTLE).await;
    let (cpu, mut secs) = (rig.cpu(), 0.0);
    for _ in 0..CATS {
        rig.seen.lock().unwrap().forget();
        let start = Instant::now();
        rig.win.type_in(b"\r");
        secs += rig.mark("=END=").await.0.duration_since(start).as_secs_f64();
    }
    Output { secs: secs / CATS as f64, cpu: (rig.cpu() - cpu) / CATS as f64 }
}

/// The same for what [`STATES`] writes in its 10 seconds. With `texts` it is sent many.
async fn flood(arm: &Arm, env: &[(&str, String)], texts: bool) -> (Output, Left) {
    let mut rig = Rig::start(arm, &["perl", "-e", STATES, "flood"], env, false);
    rig.mark("=GO=").await;
    let mut to = Texts::connect(&rig).await;
    tokio::time::sleep(SETTLE).await;
    let (cpu, rss) = (rig.cpu(), rig.rss());
    rig.win.type_in(b"\r");
    let begin = rig.mark("=BEGIN=").await;
    if texts {
        to.send_many(begin.0).await;
    }
    let end = rig.mark("=END=").await;
    let per = MB_100 as f64 / (end.1 - begin.1) as f64;
    let out = Output { secs: end.0.duration_since(begin.0).as_secs_f64() * per, cpu: (rig.cpu() - cpu) * per };
    (out, left(&rig, rss).await)
}

/// Milliseconds from when a character is sent until it is shown, for each character.
struct Echo {
    /// Typed in the window, shown there.
    typed: Vec<f64>,
    /// Sent as a text by a viewer, shown in the window.
    text: Vec<f64>,
    /// The same, shown to a viewer. It gets a screen every 50 ms at most.
    viewer: Vec<f64>,
}

/// Sends [`CHARS`] characters in 9.5 seconds to a program that writes `=GO=`, takes an Enter, and then shows what it gets: in turns
/// typed, and as a text.
async fn echo(arm: &Arm, command: &[&str], env: &[(&str, String)]) -> (Echo, Left) {
    let mut rig = Rig::start(arm, command, env, true);
    rig.mark("=GO=").await;
    let mut to = Texts::connect(&rig).await;
    let mut viewer = Viewer::connect(&rig.term, "t").await;
    viewer.open().await;
    let shown = Arc::new(Mutex::new(HashMap::new()));
    let note = shown.clone();
    tokio::time::sleep(SETTLE).await;
    let rss = rig.rss();
    let watch = tokio::spawn(async move {
        loop {
            let m = viewer.next().await;
            let now = Instant::now();
            for c in m["lines"].as_array().into_iter().flatten().filter_map(|l| l[1].as_str()).flat_map(str::chars) {
                note.lock().unwrap().entry(c as u32).or_insert(now);
            }
        }
    });
    rig.win.type_in(b"\r");
    let (mut at, mut sent) = (Instant::now() + Duration::from_millis(100), Vec::new());
    for i in 0..CHARS {
        // Not evenly: in step with the viewer's screens each run would have its own delay.
        at += Duration::from_micros(u64::from(2500 + i * 7919 % 4501));
        tokio::time::sleep_until(at.into()).await;
        let c = char::from_u32(FIRST + i).unwrap().to_string();
        sent.push(Instant::now());
        match i % 2 {
            0 => rig.win.type_in(c.as_bytes()),
            _ => to.send(&c).await,
        }
    }
    let left = left(&rig, rss).await;
    assert!(!watch.is_finished(), "the viewer failed");
    watch.abort();
    let (seen, shown) = (rig.seen.lock().unwrap(), shown.lock().unwrap());
    let All { bytes, pieces } = seen.all.as_ref().unwrap();
    let mut got = Echo { typed: Vec::new(), text: Vec::new(), viewer: Vec::new() };
    let mut from = 0;
    for (i, sent) in (0..CHARS).zip(sent) {
        let ms = |t: Instant| t.duration_since(sent).as_secs_f64() * 1000.0;
        let c = char::from_u32(FIRST + i).unwrap().to_string();
        // One typed and one sent as a text may change places.
        let here = from + find(&bytes[from..], c.as_bytes()).unwrap_or_else(|| panic!("character {i} was never in the window"));
        from = here.saturating_sub(4096);
        let in_window = ms(pieces[pieces.partition_point(|p| p.0 < here + c.len())].1);
        if i % 2 == 0 {
            got.typed.push(in_window);
        } else {
            got.text.push(in_window);
            got.viewer.push(ms(*shown.get(&(FIRST + i)).unwrap_or_else(|| panic!("character {i} was never shown to the viewer"))));
        }
    }
    (got, left)
}

/// Judges the slowest of 100 characters, and tells the usual one.
fn report_echo(r: &mut Report, what: &str, got: &[(&'static str, Vec<(Echo, Left)>)]) {
    type Of = fn(&Echo) -> &Vec<f64>;
    let ways: [(&str, Of); 3] = [("typed, in the window", |e| &e.typed), ("text, in the window", |e| &e.text), ("text, at a viewer", |e| &e.viewer)];
    for (way, of) in ways {
        r.compare(&format!("{what}: {way}, 99 % within, ms"), got, Some(Limit::Ms(1.0)), |(e, _)| percentile(of(e), 0.99));
        r.compare(&format!("{what}: {way}, half within, ms"), got, None, |(e, _)| median(of(e)));
    }
}

fn report_output(r: &mut Report, what: &str, got: &[(&'static str, Vec<Output>)]) {
    r.compare(&format!("{what}: seconds for 100 MB"), got, Some(Limit::Percent(2.0)), |o| o.secs);
    r.compare(&format!("{what}: processor time of the holder for it, s"), got, None, |o| o.cpu);
}

/// 100 MB of what `line` gives for each number.
fn file_of(line: impl Fn(usize) -> String) -> tempfile::NamedTempFile {
    let mut text = String::with_capacity(MB_100 + 1000);
    for i in 0.. {
        if text.len() >= MB_100 {
            break;
        }
        text.push_str(&line(i));
    }
    let f = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(f.path(), text).unwrap();
    f
}

async fn f1(what: &str, file: &Path) {
    let mut r = Report::default();
    let all: Vec<Arm> = arms().into_iter().chain(before()).collect();
    let got = rounds(&all, ROUNDS, |a| async move { cat(&a, file).await }).await;
    report_output(&mut r, what, &got);
    r.done();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f1_output() {
    let file = file_of(|i| match i % 10 {
        9 => format!("{i:>6}  这一行是中文，夹着 some words，看宽字符\n"),
        _ => format!("{i:>6}  {}\n", "let x = some_function(with, arguments); // and a comment ".repeat(3).split_at(i * 37 % 140).0),
    });
    f1("F1 text", file.path()).await;
}

/// The most there is to look at for a question: rows that go on from one to the next, with nothing in them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f1_wrapped_blanks() {
    f1("F1 wrapped blanks", file_of(|_| " ".repeat(1000)).path()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f2_echo() {
    let mut r = Report::default();
    let all: Vec<Arm> = arms().into_iter().chain(before()).collect();
    let cat = ["/bin/sh", "-c", "stty -icanon -echo min 1; printf =GO=; exec cat"];
    let got = rounds(&all, ROUNDS, |a| async move { echo(&a, &cat, &[]).await }).await;
    report_echo(&mut r, "F2", &got);
    r.done();
}

/// F3, F4 and F5: [`STATES`]. With `slow`, the holder's environment, each line takes half a second to write, and there are many.
async fn states(r: &mut Report, what: &str, slow: Option<&[(&str, String)]>) {
    let env = slow.unwrap_or_default();
    let got = rounds(&arms(), ROUNDS, |a| async move { flood(&a, env, slow.is_some()).await }).await;
    let mut lefts: Vec<(&'static str, &'static str, Vec<Left>)> = Vec::new();
    let mut outputs = Vec::new();
    for (name, v) in got {
        let (out, left) = v.into_iter().unzip();
        outputs.push((name, out));
        lefts.push(("flood", name, left));
    }
    report_output(r, what, &outputs);
    let got = rounds(&arms(), ROUNDS, |a| async move { echo(&a, &["perl", "-e", STATES, "echo"], env).await }).await;
    report_echo(r, what, &got);
    lefts.extend(got.into_iter().map(|(name, v)| ("echo", name, v.into_iter().map(|(_, l)| l).collect())));
    for (run, name, left) in lefts {
        let grown: Vec<f64> = left.iter().map(|l| l.grown).collect();
        let lines: Vec<usize> = left.iter().map(|l| l.lines).collect();
        let stops: Vec<usize> = left.iter().map(|l| l.stops).collect();
        println!("{what} {run}, {name}: memory grew by {:.2} MB {grown:.2?}; lines {lines:?}; stops {stops:?}", median(&grown));
        match (name, slow) {
            ("on", None) => {
                r.check(stops.iter().all(|n| (1..=10).contains(n)), format!("{what} {run}: stops {stops:?}"));
                r.check(median(&grown) <= 2.0, format!("F5 {run}: memory grew by {grown:.2?} MB"));
            }
            // So it was slow.
            ("on", _) => r.check(lines.iter().all(|n| (5..40).contains(n)), format!("{what} {run}: lines {lines:?}")),
            _ => r.check(lines.iter().all(|&n| n == 0), format!("{what} {run}: a timeline, though it is {name}")),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f3_f5_states() {
    let mut r = Report::default();
    states(&mut r, "F3", None).await;
    r.done();
}

/// Before the runs that are compared is one that waits for the timeline to tell that some were lost. That took 80 seconds: first come
/// the texts that waited for the first stop to be written.
#[cfg(feature = "slow-hist")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f4_slow_disk() {
    let slow = [("RAPP_HIST_SLOW_MS", "500".to_string())];
    let mut rig = Rig::start(&arm("on", true), &["perl", "-e", STATES, "flood"], &slow, false);
    rig.mark("=GO=").await;
    let mut to = Texts::connect(&rig).await;
    tokio::time::sleep(SETTLE).await;
    rig.win.type_in(b"\r");
    let begin = rig.mark("=BEGIN=").await.0;
    to.send_many(begin).await;
    while count(&rig.timeline().await, "lost") == 0 {
        assert!(begin.elapsed() < Duration::from_secs(170), "nothing was lost");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    println!("F4: the timeline tells what was lost after {:.0?}", begin.elapsed());
    drop(rig);
    let mut r = Report::default();
    states(&mut r, "F4", Some(&slow)).await;
    r.done();
}

/// From the start of the holder to the prompt of a zsh.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f6_open() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".zshrc"), "PS1='=GO='\n").unwrap();
    let full = short_dir();
    let term = full.path().join("t");
    records::make(&term, 5000);
    let mut all = arms();
    all[1].term = Some(term);
    all.push(arm("on, empty", true));
    all.extend(before());
    let env = [("HOME", home.path().display().to_string()), ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into())];
    let env = &env;
    let open = |a: Arm| async move {
        let start = Instant::now();
        let rig = Rig::start(&a, &["/bin/zsh", "-l"], env, false);
        rig.mark("=GO=").await.0.duration_since(start).as_secs_f64() * 1000.0
    };
    // Once without counting: the programs are read from the disk.
    rounds(&all, 1, open).await;
    let mut r = Report::default();
    r.compare("F6: ms to the prompt; \"on\" has 5000 records", &rounds(&all, 3 * ROUNDS, open).await, Some(Limit::Ms(20.0)), |ms| *ms);
    r.done();
}

/// What `serve` does every two seconds to list what can be restored, and to count the records.
#[test]
#[ignore = "measures; see the top of the file"]
fn f9_index() {
    let d = short_dir();
    let newest = records::make(d.path(), 5000);
    // Until then a file may change once more without showing it, and is read each time.
    std::thread::sleep(Duration::from_secs(3));
    let (mut index, none, boot) = (Index::default(), HashSet::new(), saved::boot_time());
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let mut look = || {
        let start = Instant::now();
        let (offered, tally) = index.listed(d.path(), &none, boot, now);
        assert_eq!((offered.len(), tally.ended), (50, 5000));
        start.elapsed().as_secs_f64() * 1000.0
    };
    let first = look();
    let same: Vec<f64> = (0..20).map(|_| look()).collect();
    let changed: Vec<f64> = (0..20)
        .map(|i| {
            let mut s = saved::read(d.path(), &newest).unwrap();
            s.name = format!("renamed-{i}");
            saved::write(d.path(), &s).unwrap();
            look()
        })
        .collect();
    assert_eq!(index.ended(d.path(), &none, boot).len(), 5000);
    println!("F9, ms: all read for the first time {first:.3}");
    let mut r = Report::default();
    for (what, got, max) in [("nothing changed", same, 5.0), ("one changed", changed, 50.0)] {
        println!("F9, ms: {what}: {:.3}   {:.3} – {:.3} (at most {max})", median(&got), percentile(&got, 0.0), percentile(&got, 1.0));
        r.check(median(&got) <= max, format!("F9 {what}: {got:.3?}"));
    }
    r.done();
}
