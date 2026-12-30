//! Backups (`api/backup.md`): the two tiers, the stream, `held` in `/v1/health`, and
//! `rapp-center restore` (reliability step 1 spec §9, §11.1 items 30, 31 and 34).

mod common;

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use common::{get, post, put, request, start, unix_now};
use rapp_center::Config;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const DEV: &str = "250068177";
const SAMPLE: &[u8] = include_bytes!("../api/samples/backup-light.stream");

fn data_cfg(dir: &Path) -> Config {
    Config { data: Some(dir.to_path_buf()), ..Config::default() }
}

/// Something in every builtin that keeps data.
async fn fill(addr: SocketAddr) {
    let now = unix_now();
    let ok = |c: u16| assert!((200..300).contains(&c), "{c}");
    ok(put(addr, "/prefs/v1/phrases", &json!({"at": now, "base": 0, "data": ["你好"]}).to_string()).await.0);
    ok(put(addr, &format!("/devices/v1/name/{DEV}"), &json!({"name": "MacBook", "at": now}).to_string()).await.0);
    ok(put(addr, "/rules/v1/pack/claude", &json!({"at": now, "device": DEV, "text": "rules"}).to_string()).await.0);
    let svc = json!({"device": DEV, "name": "asr", "title": "语音转文字", "does": "把录音转成文字", "runs_in": {"term": "asr"}, "check": {"port": 8790}, "ports": [8790]});
    ok(request(addr, "PUT", &format!("/who/v1/entry/svc:{DEV}:asr"), &svc.to_string()).await.0);
    let input = json!({"id": "i1", "ts": "2026-12-01T10:00:00+08:00", "from": {"id": DEV}, "text": "说一句"});
    ok(post(addr, "/inputs/v1/add", &json!({"records": [input]}).to_string()).await.0);
    ok(put(addr, "/pins/v1/item/p1", &json!({"at": now, "text": "钉住"}).to_string()).await.0);
    let card = json!({"id": "c1", "at": 1797150000, "scope": "rapp", "layer": "project", "by": {"device": DEV, "who": "host"}, "kind": "item", "title": "卡片"});
    ok(post(addr, "/gather/v1/add", &json!({"records": [card]}).to_string()).await.0);
    let pos = json!({"id": "p-1", "ts": "2026-12-01T10:00:00+08:00", "at": 1764554400, "device": DEV, "os": "ios", "lat": 30.5, "lon": 114.4, "acc": 65});
    ok(post(addr, "/pos/v1/add", &json!({"records": [pos]}).to_string()).await.0);
}

/// What each builtin gives back.
async fn views(addr: SocketAddr) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    for (name, path) in [
        ("prefs", "/prefs/v1/all"),
        ("devices", "/devices/v1/all"),
        ("rules", "/rules/v1/all"),
        ("who", "/who/v1/all"),
        ("inputs", "/inputs/v1/since?seq=0"),
        ("pins", "/pins/v1/all"),
        ("gather", "/gather/v1/since?seq=0"),
        ("pos", "/pos/v1/since?seq=0"),
    ] {
        let (c, v) = get(addr, path).await;
        assert_eq!(c, 200, "{path}");
        out.push((name, v));
    }
    out
}

/// A view without its top-level `store` (and `who`'s `seen`, whose `at` is the time it was asked).
fn storeless(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(m) = v.as_object_mut() {
        m.remove("store");
    }
    v
}

/// The status and the whole body of a GET, a chunked body put together.
async fn raw(addr: SocketAddr, path: &str) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&buf[..end]).to_lowercase();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    let mut body = buf[end + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        let (mut out, mut rest) = (Vec::new(), &body[..]);
        loop {
            let nl = rest.windows(2).position(|w| w == b"\r\n").unwrap();
            let n = usize::from_str_radix(std::str::from_utf8(&rest[..nl]).unwrap().trim(), 16).unwrap();
            rest = &rest[nl + 2..];
            if n == 0 {
                break;
            }
            out.extend_from_slice(&rest[..n]);
            rest = &rest[n + 2..];
        }
        body = out;
    }
    (status, head, body)
}

/// A stream taken apart: its first line, each file, its end line. The checksum is checked.
fn unpack(stream: &[u8]) -> (Value, Vec<(String, Vec<u8>)>, Value) {
    let line = |at: usize| {
        let nl = stream[at..].iter().position(|b| *b == b'\n').unwrap() + at;
        (serde_json::from_slice::<Value>(&stream[at..nl]).unwrap(), nl + 1)
    };
    let (head, mut at) = line(0);
    let mut files = Vec::new();
    loop {
        let (l, next) = line(at);
        if l["end"] == true {
            let sum = format!("{:x}", Sha256::digest(&stream[..at]));
            assert_eq!(l["sha256"].as_str(), Some(sum.as_str()));
            assert_eq!(l["files"].as_u64(), Some(files.len() as u64));
            let bytes: usize = files.iter().map(|(_, b): &(String, Vec<u8>)| b.len()).sum();
            assert_eq!(l["bytes"].as_u64(), Some(bytes as u64));
            assert_eq!(next, stream.len(), "nothing after the end line");
            return (head, files, l);
        }
        let n = l["bytes"].as_u64().unwrap() as usize;
        files.push((l["path"].as_str().unwrap().to_string(), stream[next..next + n].to_vec()));
        assert_eq!(stream[next + n], b'\n');
        at = next + n + 1;
    }
}

fn write_out(dir: &Path, files: &[(String, Vec<u8>)]) {
    for (p, b) in files {
        let f = dir.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b).unwrap();
    }
}

async fn filled(dir: &Path) -> SocketAddr {
    let addr = start(data_cfg(dir)).await;
    fill(addr).await;
    // The builtins with one file save it a second after a change.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    addr
}

#[tokio::test]
async fn a_full_backup_brings_every_block_back() {
    let d = tempfile::tempdir().unwrap();
    let addr = filled(&d.path().join("a")).await;
    let (c, head, body) = raw(addr, "/v1/backup?tier=full").await;
    assert_eq!(c, 200);
    assert!(head.contains("content-type: application/x-rapp-backup"), "{head}");
    let (first, files, _) = unpack(&body);
    let prefs = get(addr, "/prefs/v1/all").await.1;
    assert_eq!(first, json!({"backup": 1, "tier": "full", "store": prefs["store"]}));
    let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    assert!(!paths.iter().any(|p| p.starts_with("state")), "{paths:?}");
    assert!(!paths.iter().any(|p| p.ends_with(".tmp") || p.ends_with(".bad")), "{paths:?}");
    // Every block in the table's order.
    let order = ["prefs.json", "devices.json", "rules/", "who/", "inputs/", "pins.json", "gather/", "pos/"];
    let firsts: Vec<usize> = order.iter().map(|o| paths.iter().position(|p| p.starts_with(o)).unwrap_or_else(|| panic!("{o} {paths:?}"))).collect();
    assert!(firsts.windows(2).all(|w| w[0] < w[1]), "{paths:?}");

    write_out(&d.path().join("b"), &files);
    let again = start(data_cfg(&d.path().join("b"))).await;
    assert_eq!(views(again).await, views(addr).await);
}

#[tokio::test]
async fn the_light_tier_leaves_the_private_blocks_out() {
    let d = tempfile::tempdir().unwrap();
    let addr = filled(d.path()).await;
    let (c, _, body) = raw(addr, "/v1/backup?tier=light").await;
    assert_eq!(c, 200);
    let (first, files, _) = unpack(&body);
    assert_eq!(first["tier"], "light");
    let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    for heavy in ["inputs/", "pins.json", "gather/", "pos/", "state.json"] {
        assert!(!paths.iter().any(|p| p.starts_with(heavy)), "{heavy} in {paths:?}");
    }
    for light in ["prefs.json", "devices.json", "rules/meta.json", "who/meta.json"] {
        assert!(paths.contains(&light), "{light} not in {paths:?}");
    }
    // The sizes in health are what the tiers take on disk.
    let h = get(addr, "/v1/health").await.1;
    let size = |b: &str| h["size"][b].as_u64().unwrap();
    let light = size("prefs") + size("devices") + size("rules") + size("who");
    assert_eq!(h["backup"]["tiers"]["light"].as_u64(), Some(light));
    assert_eq!(h["backup"]["tiers"]["full"].as_u64(), Some(light + size("inputs") + size("pins") + size("gather") + size("pos")));
    assert_eq!(h["backup"]["store"], get(addr, "/prefs/v1/all").await.1["store"]);
}

#[tokio::test]
async fn bad_requests_and_memory_mode() {
    let d = tempfile::tempdir().unwrap();
    let addr = start(data_cfg(d.path())).await;
    for bad in ["/v1/backup", "/v1/backup?tier=all", "/v1/backup?tier="] {
        assert_eq!(get(addr, bad).await, (400, json!({"error": "bad tier"})), "{bad}");
    }
    assert_eq!(request(addr, "POST", "/v1/backup?tier=full", "").await.0, 405);
    assert_eq!(get(addr, "/v1/backup/held").await.0, 405);
    let mem = start(Config::default()).await;
    assert_eq!(get(mem, "/v1/backup?tier=light").await, (409, json!({"error": "no data directory"})));
    // Without a data directory there are no tiers to measure, but held is still kept.
    assert_eq!(get(mem, "/v1/health").await.1["backup"]["held"], json!([]));
}

#[tokio::test]
async fn every_file_reads_while_records_come_in() {
    let d = tempfile::tempdir().unwrap();
    let addr = filled(d.path()).await;
    let writer = tokio::spawn(async move {
        for i in 0..200 {
            let r = json!({"id": format!("w{i}"), "ts": "2026-12-01T10:00:00+08:00", "from": {"id": DEV}, "text": "x".repeat(2000)});
            post(addr, "/inputs/v1/add", &json!({"records": [r]}).to_string()).await;
        }
    });
    for _ in 0..5 {
        let (c, _, body) = raw(addr, "/v1/backup?tier=full").await;
        assert_eq!(c, 200);
        let (_, files, _) = unpack(&body);
        for (p, b) in files {
            let text = std::str::from_utf8(&b).unwrap();
            if p.ends_with(".ndjson") {
                assert!(text.is_empty() || text.ends_with('\n'), "{p} ends in the middle of a line");
                for l in text.lines() {
                    serde_json::from_str::<Value>(l).unwrap_or_else(|e| panic!("{p}: {e}: {l}"));
                }
            } else {
                serde_json::from_str::<Value>(text).unwrap_or_else(|e| panic!("{p}: {e}"));
            }
        }
    }
    writer.await.unwrap();
}

#[tokio::test]
async fn held_copies_are_in_health_and_kept() {
    let d = tempfile::tempdir().unwrap();
    let addr = start(data_cfg(d.path())).await;
    let held = |device: &str, tier: &str, at: u64| json!({"device": device, "name": format!("{device} 的电脑"), "tier": tier, "at": at, "bytes": 10}).to_string();
    assert_eq!(post(addr, "/v1/backup/held", &held("111111111", "light", 5)).await.0, 204);
    assert_eq!(post(addr, "/v1/backup/held", &held("222222222", "full", 6)).await.0, 204);
    // A later one replaces the earlier of the same device and tier.
    assert_eq!(post(addr, "/v1/backup/held", &held("111111111", "light", 7)).await.0, 204);
    let want = json!([
        {"device": "111111111", "name": "111111111 的电脑", "tier": "light", "at": 7, "bytes": 10},
        {"device": "222222222", "name": "222222222 的电脑", "tier": "full", "at": 6, "bytes": 10},
        {"device": "222222222", "name": "222222222 的电脑", "tier": "light", "at": 6, "bytes": 10},
    ]);
    assert_eq!(get(addr, "/v1/health").await.1["backup"]["held"], want);
    for bad in [r#"{"device":"1","tier":"all","at":1,"bytes":1}"#, r#"{"tier":"light","at":1,"bytes":1}"#, r#"{"device":"1","tier":"light","at":"x","bytes":1}"#, "nope"] {
        assert_eq!(post(addr, "/v1/backup/held", bad).await, (400, json!({"error": "bad request"})), "{bad}");
    }
    // Kept over a restart.
    let again = start(data_cfg(d.path())).await;
    assert_eq!(get(again, "/v1/health").await.1["backup"]["held"], want);
}

/// Round table data spec 2026-12-31 §4: the pictures are copied to every computer with the settings, and come back.
#[tokio::test]
async fn the_light_tier_has_the_pieces() {
    let d = tempfile::tempdir().unwrap();
    let addr = start(data_cfg(&d.path().join("a"))).await;
    put(addr, "/prefs/v1/phrases", &json!({"at": 1, "base": 0, "data": ["你好"]}).to_string()).await;
    let piece = json!({"at": 5, "data": {"data": "QUJD".repeat(1000)}});
    assert_eq!(put(addr, "/prefs/v1/hfb-abcdefgh-0123456789abcdef-0", &json!({"at": 5, "base": 0, "data": piece["data"]}).to_string()).await.0, 204);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let (_, _, body) = raw(addr, "/v1/backup?tier=light").await;
    let (first, files, _) = unpack(&body);
    let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    assert!(paths.contains(&"prefs-pieces/hfb-abcdefgh-0123456789abcdef-0.json"), "{paths:?}");
    let h = get(addr, "/v1/health").await.1;
    assert!(h["size"]["prefs"].as_u64().unwrap() > 4000, "{h}");

    let snap = d.path().join("snap");
    write_out(&snap, &files);
    let center = d.path().join("center");
    let out = rapp_center::restore::run(&snap, &center, 1_798_000_000).unwrap();
    assert_ne!(out["store"], first["store"]);
    let again = start(data_cfg(&center)).await;
    assert_eq!(get(again, "/prefs/v1/hfb-abcdefgh-0123456789abcdef-0").await, (200, piece));
    assert_eq!(get(again, "/prefs/v1/all").await.1["store"], out["store"]);
}

/// Writes `api/samples/backup-light.stream` again: `cargo test -p rapp-center --test backup -- --ignored`
/// after the format changes.
#[tokio::test]
#[ignore]
async fn write_the_sample() {
    let d = tempfile::tempdir().unwrap();
    let addr = start(data_cfg(d.path())).await;
    let at = 1_798_000_000;
    put(addr, "/prefs/v1/phrases", &json!({"at": at, "base": 0, "data": ["你好", "继续"]}).to_string()).await;
    put(addr, &format!("/devices/v1/name/{DEV}"), &json!({"name": "MacBook", "at": at}).to_string()).await;
    put(addr, "/rules/v1/pack/claude", &json!({"at": at, "device": DEV, "text": "rules"}).to_string()).await;
    let svc = json!({"device": DEV, "name": "asr", "title": "语音转文字", "does": "把录音转成文字", "runs_in": {"term": "asr"}, "check": {"port": 8790}, "ports": [8790]});
    request(addr, "PUT", &format!("/who/v1/entry/svc:{DEV}:asr"), &svc.to_string()).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let (_, _, body) = raw(addr, "/v1/backup?tier=light").await;
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/api/samples/backup-light.stream"), body).unwrap();
}

#[tokio::test]
async fn the_sample_unpacks_and_comes_back_the_same() {
    let d = tempfile::tempdir().unwrap();
    let (first, files, _) = unpack(SAMPLE);
    assert_eq!(first["tier"], "light");
    write_out(d.path(), &files);
    let addr = start(data_cfg(d.path())).await;
    let (c, _, body) = raw(addr, "/v1/backup?tier=light").await;
    assert_eq!(c, 200);
    let (again_first, again, _) = unpack(&body);
    assert_eq!(again_first, first);
    let parsed = |fs: &[(String, Vec<u8>)]| -> Vec<(String, Vec<Value>)> {
        fs.iter()
            .map(|(p, b)| (p.clone(), std::str::from_utf8(b).unwrap().lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()))
            .collect()
    };
    assert_eq!(parsed(&again), parsed(&files));
}

#[tokio::test]
async fn a_restore_keeps_the_old_data_and_changes_every_store() {
    let d = tempfile::tempdir().unwrap();
    let addr = filled(&d.path().join("a")).await;
    let before = views(addr).await;
    let (_, _, body) = raw(addr, "/v1/backup?tier=full").await;
    let (first, files, end) = unpack(&body);
    let snap = d.path().join("snap");
    write_out(&snap, &files);
    std::fs::write(snap.join("backup.json"), json!({"head": first, "end": end}).to_string()).unwrap();

    let center = d.path().join("center");
    std::fs::create_dir_all(&center).unwrap();
    std::fs::write(center.join("prefs.json"), "what was there").unwrap();
    let out = rapp_center::restore::run(&snap, &center, 1_798_000_000).unwrap();
    let replaced = d.path().join("center.replaced-20261223T042640Z");
    assert_eq!(out["replaced"].as_str(), Some(replaced.to_str().unwrap()));
    assert_eq!(std::fs::read_to_string(replaced.join("prefs.json")).unwrap(), "what was there");
    assert!(!center.join("backup.json").exists());

    let after_addr = start(data_cfg(&center)).await;
    let after = views(after_addr).await;
    for ((name, b), (_, a)) in before.iter().zip(&after) {
        assert_eq!(storeless(a), storeless(b), "{name}");
        if b.get("store").is_some() {
            assert_ne!(a["store"], b["store"], "{name} kept its store");
        }
    }
    assert_eq!(out["store"], after[0].1["store"]);
    // seq goes on from where it was.
    let r = json!({"id": "i2", "ts": "2026-12-01T10:00:00+08:00", "from": {"id": DEV}, "text": "再说"});
    let seq_before = before[4].1["seq"].as_u64().unwrap();
    assert_eq!(post(after_addr, "/inputs/v1/add", &json!({"records": [r]}).to_string()).await, (200, json!({"seq": seq_before + 1})));
}

#[tokio::test]
async fn a_restore_into_nothing_and_from_nothing() {
    let d = tempfile::tempdir().unwrap();
    let addr = filled(&d.path().join("a")).await;
    let (_, _, body) = raw(addr, "/v1/backup?tier=light").await;
    let (_, files, _) = unpack(&body);
    write_out(&d.path().join("snap"), &files);
    let out = rapp_center::restore::run(&d.path().join("snap"), &d.path().join("new"), 1_798_000_000).unwrap();
    assert_eq!(out["replaced"], Value::Null);
    assert!(d.path().join("new/prefs.json").exists());
    // No snapshot there, or one with nothing of a center in it: nothing is touched.
    let empty = d.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(rapp_center::restore::run(&d.path().join("none"), &d.path().join("new"), 1).is_err());
    assert!(rapp_center::restore::run(&empty, &d.path().join("new"), 1).is_err());
    assert!(d.path().join("new/prefs.json").exists());
    // The command line.
    assert_eq!(rapp_center::cli(vec!["restore".into(), "--from".into()]).await, 2);
    let code = rapp_center::cli(vec!["restore".into(), "--from".into(), d.path().join("snap").to_string_lossy().into(), "--data".into(), d.path().join("new2").to_string_lossy().into()]).await;
    assert_eq!(code, 0);
}
