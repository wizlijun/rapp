#![cfg(target_os = "macos")]
//! How long `rapp term hist` and `rapp term show` take (session-history spec §8.2, F7 and F8), with the real `rapp-cli`, service and
//! `rapp-term`. The other lines of that table are in rapp-term (`tests/perf.rs`, which also says when to run them):
//!
//! ```text
//! cargo test --release -p rapp-testkit --test term_perf -- --ignored --nocapture
//! ```

mod common;
#[path = "../../term/tests/common/records.rs"]
mod records;

use common::cli_bin;
use common::window::Windows;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;

/// Runs `rapp term <args>`; the milliseconds it took, and how many lines it printed.
async fn rapp(w: &Windows, args: &[&str]) -> (f64, usize) {
    let mut c = Command::new(cli_bin());
    c.arg("term").args(args).env("RAPP_LOCAL", w.home()).env_remove("RAPP_TERM").stdin(Stdio::null()).kill_on_drop(true);
    let start = Instant::now();
    let o = c.output().await.unwrap();
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    (ms, o.stdout.iter().filter(|&&b| b == b'\n').count())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn f7_hist_f8_show() {
    const KINDS: [(&str, Option<f64>); 6] = [
        ("F7 hist, nothing read before", Some(500.0)),
        ("F7 hist, again", Some(500.0)),
        ("F8 show <key>, 1000 lines", Some(100.0)),
        ("F8 show <name>, 1000 lines", Some(100.0)),
        ("   show, 1000 lines, each screen full (80 rows)", None),
        ("   ls", None),
    ];
    let mut got: [Vec<f64>; 6] = Default::default();
    // Built, and read from the disk, before the first one counts.
    cli_bin();
    for round in 0..6 {
        let w = Windows::new();
        let term = w.home().join("term");
        records::make(&term, 5000);
        let key = records::newest();
        records::timeline(&term, &key, 1000, 30);
        // A file that was just written is read each time, as it may change once more without showing it.
        tokio::time::sleep(Duration::from_secs(3)).await;
        let svc = w.service(None).await;
        // Has the service start `serve`, which is there all the time otherwise.
        rapp(&w, &["ls"]).await;
        let mut took = Vec::new();
        for (args, lines) in [(&["hist"][..], 5000), (&["hist"], 5000), (&["show", &key], 1000), (&["show", "work-0"], 1000)] {
            let (ms, n) = rapp(&w, args).await;
            assert!(n >= lines, "{args:?}: {n} lines");
            took.push(ms);
        }
        records::timeline(&term, &key, 1000, 80);
        took.push(rapp(&w, &["show", &key]).await.0);
        took.push(rapp(&w, &["ls"]).await.0);
        drop(svc);
        if round > 0 {
            got.iter_mut().zip(took).for_each(|(all, ms)| all.push(ms));
        }
    }
    let mut bad = Vec::new();
    for ((what, max), mut ms) in KINDS.into_iter().zip(got) {
        ms.sort_by(f64::total_cmp);
        println!("{what}: {:.1} ms {ms:.1?}, at most {max:?}", ms[ms.len() / 2]);
        if max.is_some_and(|m| ms[ms.len() / 2] > m) {
            bad.push(what);
        }
    }
    assert!(bad.is_empty(), "too slow: {bad:?}");
}
