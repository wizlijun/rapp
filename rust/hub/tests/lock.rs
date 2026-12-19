//! The app lock's commands (`lock_*`, `wipe`) over in-memory pipes.

use rapp_hub::{Opts, UpgradeTimes};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines};

struct H {
    w: DuplexStream,
    lines: Lines<BufReader<DuplexStream>>,
}

/// `root/local` is the hub's home, as in the app; the marks go in `cfg`.
struct Dirs {
    _t: tempfile::TempDir,
    root: std::path::PathBuf,
    cfg: std::path::PathBuf,
    logs: std::path::PathBuf,
}

fn dirs() -> Dirs {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("root");
    let cfg = t.path().join("cfg");
    let logs = t.path().join("logs");
    std::fs::create_dir_all(root.join("local")).unwrap();
    std::fs::write(root.join("local/service.json"), r#"{"id":"123456789"}"#).unwrap();
    Dirs {
        _t: t,
        root,
        cfg,
        logs,
    }
}

fn start(d: &Dirs, owns_access: bool) -> H {
    let o = Opts {
        home: d.root.join("local"),
        bin_dir: None,
        log: rapp_net::log::Log::file(&d.logs, "hub.log"),
        presence_every: None,
        upgrade: UpgradeTimes::default(),
        name: Some("t".into()),
        owns_access,
        embed_only: false,
        dual_stack: false,
        log_dir: Some(d.logs.clone()),
        map_ports: None,
        quiet_paused: false,
        wait_folded: false,
        marker_dir: d.cfg.clone(),
    };
    let (cmd_r, w) = tokio::io::duplex(1 << 16);
    let (out_r, out_w) = tokio::io::duplex(1 << 16);
    tokio::spawn(rapp_hub::run(o, cmd_r, out_w));
    H {
        w,
        lines: BufReader::new(out_r).lines(),
    }
}

impl H {
    async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }
    async fn next(&mut self) -> Value {
        let l = tokio::time::timeout(Duration::from_secs(60), self.lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str(&l).unwrap()
    }
    async fn ask(&mut self, v: Value) -> Value {
        self.send(v).await;
        self.next().await
    }
    /// A command that answers `lock_done`: it and the status inside it.
    async fn done(&mut self, v: Value) -> (Value, Value) {
        let ev = self.ask(v).await;
        assert_eq!(ev["event"], "lock_done", "{ev}");
        let status = ev["status"].clone();
        (ev, status)
    }
}

fn public(cfg: &Path) -> bool {
    cfg.join("public").is_file()
}

#[tokio::test]
async fn status_setup_and_check() {
    let d = dirs();
    let mut h = start(&d, false);
    let ev = h.ask(json!({"cmd":"lock_status","req":1})).await;
    assert_eq!(ev["event"], "lock");
    assert_eq!(ev["req"], 1);
    assert_eq!(ev["state"], "none");
    assert_eq!(ev["owner"], Value::Null);
    for k in [
        "fails",
        "wait_secs",
        "lock_after_secs",
        "idle_after_secs",
        "quick",
        "public",
    ] {
        assert!(ev.get(k).is_some(), "{k} in {ev}");
    }

    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"abc"}))
        .await;
    assert_eq!(
        (ev["event"].as_str(), ev["error"].as_str()),
        (Some("error"), Some("too short"))
    );
    assert!(
        ev.get("code").is_none(),
        "the GUI matches these words: no code: {ev}"
    );
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"x".repeat(21)}))
        .await;
    assert_eq!(ev["error"], "too long");

    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    assert_eq!(
        (
            ev["event"].as_str(),
            ev["state"].as_str(),
            ev["owner"].as_str()
        ),
        (Some("lock"), Some("locked"), Some("mine"))
    );
    assert_eq!(ev["lock_after_secs"], 300);
    assert_eq!(ev["idle_after_secs"], 600);
    assert_eq!(ev["public"], false);

    // Each check counts once.
    let a = h
        .ask(json!({"cmd":"lock_check","pin":"nope1","req":7}))
        .await;
    assert_eq!(
        (
            a["event"].as_str(),
            a["result"].as_str(),
            a["left"].as_u64(),
            a["req"].as_u64()
        ),
        (Some("lock_checked"), Some("wrong"), Some(4), Some(7))
    );
    let b = h.ask(json!({"cmd":"lock_check","pin":"nope2"})).await;
    assert_eq!(b["left"], 3);
    let ev = h.ask(json!({"cmd":"lock_status"})).await;
    assert_eq!(ev["fails"], 2);
    let ok = h.ask(json!({"cmd":"lock_check","pin":"hunter22"})).await;
    assert_eq!(
        (ok["result"].as_str(), ok["wiped"].as_bool()),
        (Some("open"), Some(false))
    );
    let ev = h.ask(json!({"cmd":"lock_status"})).await;
    assert_eq!(ev["fails"], 0);
}

#[tokio::test]
async fn a_wiped_public_device_stays_public_until_the_password_says_otherwise() {
    let d = dirs();
    // What a wipe leaves: no lock record, the public mark.
    rapp_applock::wipe::set_public(&d.cfg, true).unwrap();
    let mut h = start(&d, false);
    let ev = h.ask(json!({"cmd":"lock_status"})).await;
    assert_eq!(
        (ev["state"].as_str(), ev["public"].as_bool()),
        (Some("none"), Some(true))
    );
    for (owner, pin) in [("mine", json!("hunter22")), ("skipped", Value::Null)] {
        let ev = h
            .ask(json!({"cmd":"lock_setup","owner":owner,"pin":pin}))
            .await;
        assert_eq!(
            ev["error"], "这台是公共电脑，先设密码，再在设置里改",
            "{owner}"
        );
        assert_eq!(
            (&ev["code"], &ev["args"]),
            (&json!("lock_stays_public"), &json!({})),
            "{owner}"
        );
        assert!(public(&d.cfg), "{owner}: the mark stays");
    }
    assert_eq!(h.ask(json!({"cmd":"lock_status"})).await["state"], "none");
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"public","pin":"hunter22"}))
        .await;
    assert_eq!(
        (ev["owner"].as_str(), ev["public"].as_bool()),
        (Some("public"), Some(true))
    );
    // Only the password takes it away.
    let (done, _) = h
        .done(json!({"cmd":"lock_owner","owner":"mine","pin":"wrong-pin"}))
        .await;
    assert_eq!(done["ok"], false);
    assert!(public(&d.cfg));
    let (done, lock) = h
        .done(json!({"cmd":"lock_owner","owner":"mine","pin":"hunter22"}))
        .await;
    assert_eq!(
        (done["ok"].as_bool(), lock["public"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(!public(&d.cfg));
}

#[tokio::test]
async fn the_hub_holds_its_lock_file_while_it_runs() {
    let d = dirs();
    let local = d.root.join("local");
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_status"})).await;
    assert!(rapp_applock::hublock::held(&local));
    drop(h);
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while rapp_applock::hublock::held(&local) {
        assert!(std::time::Instant::now() < end, "let go once the hub ends");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn two_checks_sent_together_are_two_checks() {
    let d = dirs();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    h.send(json!({"cmd":"lock_check","pin":"bad-one"})).await;
    h.send(json!({"cmd":"lock_check","pin":"bad-two"})).await;
    let mut lefts = [
        h.next().await["left"].as_u64().unwrap(),
        h.next().await["left"].as_u64().unwrap(),
    ];
    lefts.sort();
    assert_eq!(lefts, [3, 4]);
}

#[tokio::test]
async fn the_rest_of_the_commands_and_the_public_mark() {
    let d = dirs();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;

    // A wrong password is a not ok, then the status.
    let (done, lock) = h
        .done(json!({"cmd":"lock_owner","owner":"public","pin":"wrong-pin","req":3}))
        .await;
    assert_eq!(
        (
            done["event"].as_str(),
            done["ok"].as_bool(),
            done["req"].as_u64()
        ),
        (Some("lock_done"), Some(false), Some(3))
    );
    assert_eq!(lock["state"], "locked");
    assert!(!public(&d.cfg));

    let (done, lock) = h
        .done(json!({"cmd":"lock_owner","owner":"public","pin":"hunter22"}))
        .await;
    assert_eq!(done["ok"], true);
    assert_eq!(
        (
            lock["owner"].as_str(),
            lock["public"].as_bool(),
            lock["lock_after_secs"].as_u64(),
            lock["idle_after_secs"].as_u64()
        ),
        (Some("public"), Some(true), Some(60), Some(180))
    );
    assert!(public(&d.cfg));

    let (done, lock) = h
        .done(json!({"cmd":"lock_owner","owner":"mine","pin":"hunter22"}))
        .await;
    assert_eq!(
        (done["ok"].as_bool(), lock["public"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(!public(&d.cfg));

    let (done, lock) = h
        .done(json!({"cmd":"lock_quick","on":true,"pin":"hunter22"}))
        .await;
    assert_eq!(
        (done["ok"].as_bool(), lock["quick"].as_bool()),
        (Some(true), Some(true))
    );
    let q = h.ask(json!({"cmd":"lock_quick_passed"})).await;
    assert_eq!(
        (q["event"].as_str(), q["result"].as_str()),
        (Some("lock_checked"), Some("open"))
    );

    let (done, _) = h
        .done(json!({"cmd":"lock_change","old":"hunter22","new":"correct horse"}))
        .await;
    assert_eq!(done["ok"], true);
    let ev = h
        .ask(json!({"cmd":"lock_change","old":"correct horse","new":"ab"}))
        .await;
    assert_eq!(ev["error"], "too short");
    assert_eq!(
        h.ask(json!({"cmd":"lock_check","pin":"hunter22"})).await["result"],
        "wrong"
    );
    assert_eq!(
        h.ask(json!({"cmd":"lock_check","pin":"correct horse"}))
            .await["result"],
        "open"
    );

    // Off clears the public mark too.
    h.done(json!({"cmd":"lock_owner","owner":"public","pin":"correct horse"}))
        .await;
    assert!(public(&d.cfg));
    let (done, lock) = h
        .done(json!({"cmd":"lock_off","pin":"correct horse"}))
        .await;
    assert_eq!(
        (
            done["ok"].as_bool(),
            lock["state"].as_str(),
            lock["public"].as_bool()
        ),
        (Some(true), Some("skipped"), Some(false))
    );
    assert!(!public(&d.cfg));
}

#[tokio::test]
async fn waiting_and_not_allowed_are_told() {
    let d = dirs();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    // Face/fingerprint is off until asked for.
    assert_eq!(
        h.ask(json!({"cmd":"lock_quick_passed"})).await["result"],
        "not_allowed"
    );
    for _ in 0..4 {
        assert_eq!(
            h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await["result"],
            "wrong"
        );
    }
    let w = h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await;
    assert_eq!(
        (w["result"].as_str(), w["wait_secs"].as_u64()),
        (Some("waiting"), Some(30))
    );
    let ev = h.ask(json!({"cmd":"lock_status"})).await;
    assert_eq!(ev["state"], "waiting");
}

#[tokio::test]
async fn setup_needs_a_device_id() {
    let d = dirs();
    std::fs::remove_file(d.root.join("local/service.json")).unwrap();
    let mut h = start(&d, false);
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    assert_eq!(ev["error"], "这台还没有设备 ID");
    assert_eq!(ev["code"], "lock_no_id");
    // Nothing locked: nothing to check against, so open.
    assert_eq!(
        h.ask(json!({"cmd":"lock_check","pin":"whatever"})).await["result"],
        "open"
    );
}

#[tokio::test]
async fn a_pc_hub_does_not_wipe() {
    let d = dirs();
    std::fs::create_dir_all(d.root.join("shared")).unwrap();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"public","pin":"hunter22"}))
        .await;
    assert!(public(&d.cfg));
    for _ in 0..4 {
        h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await;
    }
    let w = h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await;
    assert_eq!(
        (w["result"].as_str(), w["wiped"].as_bool()),
        (Some("wipe"), Some(false))
    );
    assert!(d.root.join("shared").exists() && d.root.join("local").exists());
    let ev = h.ask(json!({"cmd":"wipe"})).await;
    assert_eq!(
        (ev["event"].as_str(), ev["error"].as_str()),
        (Some("error"), Some("wipe goes through rapp wipe"))
    );
    assert!(d.root.join("local").exists());
}

#[tokio::test]
async fn a_phone_hub_wipes_itself() {
    let d = dirs();
    std::fs::create_dir_all(d.root.join("shared")).unwrap();
    std::fs::create_dir_all(d.root.join("agent")).unwrap();
    let mut h = start(&d, true);
    h.ask(json!({"cmd":"lock_setup","owner":"public","pin":"hunter22"}))
        .await;
    for _ in 0..4 {
        h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await;
    }
    let w = h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await;
    assert_eq!(
        (w["result"].as_str(), w["wiped"].as_bool()),
        (Some("wipe"), Some(true))
    );
    assert_eq!(w["failed"], json!([]));
    assert_eq!(w["failed_codes"], json!([]));
    assert!(!d.root.join("shared").exists());
    assert!(!d.root.join("local").exists());
    assert!(
        d.root.join("agent").exists(),
        "the data root's agent/ stays"
    );
    assert!(public(&d.cfg), "the public mark stays");

    // The plain command, too.
    std::fs::create_dir_all(d.root.join("files")).unwrap();
    let ev = h.ask(json!({"cmd":"wipe","req":9})).await;
    assert_eq!(
        (
            ev["event"].as_str(),
            ev["failed"].clone(),
            ev["req"].as_u64()
        ),
        (Some("wiped"), json!([]), Some(9))
    );
    assert!(!d.root.join("files").exists());
}

#[tokio::test]
async fn the_password_is_never_logged_or_echoed() {
    let d = dirs();
    let mut h = start(&d, false);
    let secrets = ["zq-secret-one", "zq-secret-two", "zq-secret-new"];
    let mut seen = Vec::new();
    seen.push(
        h.ask(json!({"cmd":"lock_setup","owner":"mine","pin":secrets[0]}))
            .await,
    );
    seen.push(h.ask(json!({"cmd":"lock_check","pin":secrets[1]})).await);
    seen.push(
        h.ask(json!({"cmd":"lock_change","old":secrets[1],"new":"ab"}))
            .await,
    );
    seen.push(
        h.ask(json!({"cmd":"lock_change","old":secrets[0],"new":"x".repeat(30)}))
            .await,
    );
    seen.push(h.ask(json!({"cmd":"lock_owner","pin":secrets[2]})).await);
    seen.push(h.ask(json!({"cmd":"lock_check"})).await);
    for ev in &seen {
        for s in secrets {
            assert!(!ev.to_string().contains(s), "{s} in {ev}");
        }
    }
    drop(h);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let log = std::fs::read_to_string(d.logs.join("hub.log")).unwrap_or_default();
    for s in secrets {
        assert!(!log.contains(s), "{s} in the log");
    }
}

#[tokio::test]
async fn setup_is_refused_where_a_lock_is_already_there() {
    let d = dirs();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    let rec = std::fs::read(d.root.join("local/applock.json")).ok();
    let file = || {
        std::fs::read_dir(d.root.join("local"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                let n = p.file_name().unwrap().to_string_lossy().into_owned();
                n.contains("lock") && n != rapp_applock::hublock::FILE
            })
            .collect::<Vec<_>>()
    };
    let files = file();
    assert!(!files.is_empty(), "the record is somewhere: {rec:?}");
    let snap = |fs: &[std::path::PathBuf]| {
        fs.iter()
            .map(|f| std::fs::read(f).unwrap())
            .collect::<Vec<_>>()
    };
    let before = snap(&files);

    // Locked.
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"public","pin":"other-one"}))
        .await;
    assert_eq!(ev["error"], "锁已经设过了");
    assert!(!public(&d.cfg));
    // Waiting.
    for _ in 0..5 {
        h.ask(json!({"cmd":"lock_check","pin":"nope1"})).await;
    }
    assert_eq!(
        h.ask(json!({"cmd":"lock_status"})).await["state"],
        "waiting"
    );
    let waiting = snap(&files);
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"other-one"}))
        .await;
    assert_eq!(ev["error"], "锁已经设过了");
    assert_eq!(snap(&files), waiting);
    assert_ne!(waiting, before);
    // Broken: only a wipe helps.
    for f in &files {
        std::fs::write(f, "{half").unwrap();
    }
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"other-one"}))
        .await;
    assert_eq!(ev["error"], "锁已经设过了");
    assert_eq!(h.ask(json!({"cmd":"lock_status"})).await["state"], "broken");
    for f in &files {
        assert_eq!(std::fs::read(f).unwrap(), b"{half");
    }
}

#[tokio::test]
async fn setup_and_change_pass_on_the_short_password_reminder() {
    let d = dirs();
    let mut h = start(&d, false);
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"1234"}))
        .await;
    assert_eq!(ev["warn"], "这么短的密码容易被试出来");
    let (done, _) = h
        .done(json!({"cmd":"lock_change","old":"1234","new":"5678"}))
        .await;
    assert_eq!(
        (done["ok"].as_bool(), done["warn"].as_str()),
        (Some(true), Some("这么短的密码容易被试出来"))
    );
    let (done, _) = h
        .done(json!({"cmd":"lock_change","old":"5678","new":"long enough pin"}))
        .await;
    assert_eq!(done["warn"], Value::Null);
}

#[tokio::test]
async fn a_wrong_password_in_settings_counts_and_the_fifth_on_a_public_device_says_wipe() {
    let d = dirs();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"public","pin":"hunter22"}))
        .await;
    for i in 0..4u64 {
        let (done, lock) = h.done(json!({"cmd":"lock_off","pin":"wrong-pin"})).await;
        assert_eq!(
            (done["ok"].as_bool(), done["wipe"].as_bool()),
            (Some(false), Some(false))
        );
        assert_eq!(lock["fails"], i + 1);
    }
    let (done, _) = h
        .done(json!({"cmd":"lock_owner","owner":"mine","pin":"wrong-pin"}))
        .await;
    assert_eq!(
        (done["ok"].as_bool(), done["wipe"].as_bool()),
        (Some(false), Some(true))
    );
    // Nothing changed: still a public device with its lock.
    assert!(public(&d.cfg));
}

#[tokio::test]
async fn a_public_device_marks_itself_in_use_and_a_run_that_ended_without_its_wipe_is_caught() {
    let d = dirs();
    let mut h = start(&d, false);
    let ev = h.ask(json!({"cmd":"lock_status"})).await;
    assert_eq!(ev["wipe_needed"], false);
    assert!(!d.cfg.join("public-in-use").exists(), "not public: no mark");
    h.ask(json!({"cmd":"lock_setup","owner":"public","pin":"hunter22"}))
        .await;
    assert!(
        d.cfg.join("public-in-use").is_file(),
        "public from now: in use"
    );
    drop(h);

    // Started again in this process (a phone's hub restarting): its own mark is no leftover.
    let mut h = start(&d, false);
    assert_eq!(
        h.ask(json!({"cmd":"lock_status"})).await["wipe_needed"],
        false
    );
    drop(h);

    // Another run left it (killed, crashed): the wipe is due before anything else.
    std::fs::write(d.cfg.join("public-in-use"), "1").unwrap();
    let mut h = start(&d, false);
    let ev = h.ask(json!({"cmd":"lock_status"})).await;
    assert_eq!(
        (ev["wipe_needed"].as_bool(), ev["public"].as_bool()),
        (Some(true), Some(true))
    );
}

#[tokio::test]
async fn a_public_device_with_no_mark_yet_marks_itself_at_start() {
    let d = dirs();
    std::fs::create_dir_all(&d.cfg).unwrap();
    std::fs::write(d.cfg.join("public"), "").unwrap();
    let mut h = start(&d, false);
    assert_eq!(
        h.ask(json!({"cmd":"lock_status"})).await["wipe_needed"],
        false
    );
    let mark = std::fs::read_to_string(d.cfg.join("public-in-use")).unwrap();
    assert!(
        mark.starts_with(&format!("{} ", std::process::id())),
        "{mark}"
    );
}

#[tokio::test]
async fn made_public_from_the_command_line_the_next_app_start_does_not_wipe() {
    let d = dirs();
    // `rapp lock public on` with no app running: the public mark, no in-use mark.
    rapp_applock::wipe::set_public(&d.cfg, true).unwrap();
    assert!(!d.cfg.join("public-in-use").exists());
    let mut h = start(&d, false);
    assert_eq!(
        h.ask(json!({"cmd":"lock_status"})).await["wipe_needed"],
        false
    );
}

#[tokio::test]
async fn made_public_from_the_command_line_while_the_app_runs_the_hub_takes_the_mark_on_its_next_look(
) {
    let d = dirs();
    let mut h = start(&d, false);
    h.ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    assert!(!d.cfg.join("public-in-use").exists());
    // The command line makes it public meanwhile.
    rapp_applock::wipe::set_public(&d.cfg, true).unwrap();
    assert_eq!(h.ask(json!({"cmd":"lock_status"})).await["public"], true);
    assert!(
        rapp_applock::wipe::mark_is_ours(&d.cfg),
        "the running hub's mark"
    );
    // Killed now, the next run (another process) finds that mark: in this process, a mark of another run.
    drop(h);
    std::fs::write(
        d.cfg.join("public-in-use"),
        format!("{} 0000000000000000", std::process::id()),
    )
    .unwrap();
    let mut h = start(&d, false);
    assert_eq!(
        h.ask(json!({"cmd":"lock_status"})).await["wipe_needed"],
        true
    );
    // The stale mark stays as it is until the wipe.
    assert!(!rapp_applock::wipe::mark_is_ours(&d.cfg));
}

/// The app's words come with codes it says in its language (i18n spec §2.3); the Chinese stays as it was.
#[tokio::test]
async fn words_for_the_app_carry_codes() {
    let d = dirs();
    let mut h = start(&d, false);
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"1234"}))
        .await;
    assert_eq!(
        (&ev["warn"], &ev["warn_code"], &ev["warn_args"]),
        (
            &json!("这么短的密码容易被试出来"),
            &json!("lock_short_pin"),
            &json!({})
        )
    );
    let ev = h
        .ask(json!({"cmd":"lock_setup","owner":"mine","pin":"hunter22"}))
        .await;
    assert_eq!(
        (&ev["event"], &ev["error"], &ev["code"], &ev["args"]),
        (
            &json!("error"),
            &json!("锁已经设过了"),
            &json!("lock_already_set"),
            &json!({})
        )
    );
    let (done, _) = h
        .done(json!({"cmd":"lock_change","old":"1234","new":"hunter22"}))
        .await;
    assert_eq!(
        (&done["warn"], &done["warn_code"]),
        (&Value::Null, &Value::Null)
    );
    let (done, _) = h
        .done(json!({"cmd":"lock_change","old":"hunter22","new":"56789"}))
        .await;
    assert_eq!(
        (&done["warn"], &done["warn_code"]),
        (&json!("这么短的密码容易被试出来"), &json!("lock_short_pin"))
    );
    // An error not of the lock's own words has no code.
    let ev = h.ask(json!({"cmd":"wipe"})).await;
    assert_eq!(
        (ev["error"].as_str(), ev.get("code")),
        (Some("wipe goes through rapp wipe"), None)
    );
}
