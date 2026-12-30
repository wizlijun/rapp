//! The round table's data from end to end (round-table data spec 2026-12-31 §3–§6): the real `rapp` against the services of
//! two devices that trust each other, the center service on the first. Themes, recruits, outfits and a voice go in on one
//! device and come out on the other through `rapp rt pull`, whole; with the center service away the copy stays; without the
//! owner's token nothing of the owner's is done.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

struct Rig {
    a: TestService,
    b: TestService,
    work: tempfile::TempDir,
}

#[derive(Debug)]
struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

async fn ipc(s: &TestService, cmd: Value) -> Value {
    ipc_once(&s.svc, s.home.path(), cmd).await
}

async fn wait_for(s: &TestService, f: impl Fn(&Value) -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let r = ipc(s, json!({"cmd": "state"})).await;
        if f(&r) {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "not within 20 s: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// `rapp <args>`, in no rApp terminal; `local`: whose service.
async fn rapp(local: &Path, args: &[&str]) -> Ran {
    let mut c = tokio::process::Command::new(cli_bin());
    c.args(args).env("RAPP_LOCAL", local).env_remove("RAPP_TERM").env("HOME", local).current_dir(local);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let o = tokio::time::timeout(Duration::from_secs(60), c.output()).await.expect("it ends").unwrap();
    let text = |b| String::from_utf8(b).unwrap();
    Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) }
}

async fn ok(s: &TestService, args: &[&str]) -> String {
    let r = rapp(s.home.path(), args).await;
    assert_eq!(r.code, 0, "{args:?}: {r:?}");
    r.out.trim_end().to_string()
}

/// The answer of `rapp <args> --json`, which went well.
async fn answer(s: &TestService, args: &[&str]) -> Value {
    serde_json::from_str(&ok(s, &[args, &["--json"]].concat()).await).unwrap()
}

impl Rig {
    async fn start(first: u16) -> Rig {
        let (key, port) = (rapp_wire::Key::new_local(), free_port());
        let start = |first: u16, center: bool| {
            let key = key.to_string().parse().unwrap();
            let prepare = move |h: &Path| {
                if center {
                    std::fs::write(h.join("services.json"), json!({"center": {"on": false, "port": port}}).to_string()).unwrap();
                }
            };
            async move {
                let s = start_sharing_opts(prepare, (first, 5), true, Some(key)).await.0;
                s.svc.set_sink_switch_after(Duration::from_secs(1));
                s
            }
        };
        let (a, b) = (start(first, true).await, start(first + 5, false).await);
        for (from, to) in [(&a, &b), (&b, &a)] {
            let hosts = json!([{"id": to.id, "name": to.id, "lan": [a_addr(&to.svc).to_string()]}]);
            std::fs::write(from.home.path().join("hosts.json"), hosts.to_string()).unwrap();
            login(to, from.home.path()).await;
        }
        ipc(&a, json!({"cmd": "state", "on": true})).await;
        wait_for(&a, |r| r["running"] == true).await;
        wait_for(&b, |r| r["outbox"]["dest"] == json!({"id": a.id, "port": port})).await;
        Rig { a, b, work: tempfile::tempdir().unwrap() }
    }

    /// Waits until a file of the center service on A has `what` in it.
    #[cfg(unix)]
    async fn written_down(&self, what: &str) {
        let has = |p: PathBuf| std::fs::read(p).is_ok_and(|b| b.windows(what.len()).any(|w| w == what.as_bytes()));
        for _ in 0..200 {
            if std::fs::read_dir(self.a.home.path().join("center")).unwrap().flatten().any(|e| has(e.path())) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{what} was never saved");
    }

    #[cfg(unix)]
    async fn center_off(&self) {
        ipc(&self.a, json!({"cmd": "state", "on": false})).await;
        wait_for(&self.a, |r| r["running"] != true).await;
    }

    /// A new folder to work in, and its path as an argument.
    fn dir(&self, name: &str) -> (PathBuf, String) {
        let d = self.work.path().join(name);
        let s = d.to_str().unwrap().to_string();
        (d, s)
    }
}

/// A whole WebP of one colour (lossless: five codes of one symbol, so its pixels take no bits): 32 bytes at any size.
fn webp(w: u32, h: u32, alpha: bool, shade: u8) -> Vec<u8> {
    let (mut bits, mut n) = (0u128, 0);
    let mut put = |v: u32, len: u32| {
        bits |= u128::from(v) << n;
        n += len;
    };
    put(w - 1, 14);
    put(h - 1, 14);
    put(u32::from(alpha), 1);
    put(0, 3 + 3); // the version; no transform, no colour cache, no meta code
    for symbol in [shade, 90, 60, if alpha { 128 } else { 255 }] {
        put(0b101, 3); // simple, one symbol, of 8 bits
        put(u32::from(symbol), 8);
    }
    put(0b0001, 4); // the distances': simple, one symbol, of 1 bit
    let mut data = vec![0x2f];
    data.extend(&bits.to_le_bytes()[..(n as usize).div_ceil(8)]);
    let len = data.len() as u32;
    data.resize(data.len().next_multiple_of(2), 0);
    let mut out = b"RIFF".to_vec();
    out.extend((12 + data.len() as u32).to_le_bytes());
    out.extend(b"WEBPVP8L");
    out.extend(len.to_le_bytes());
    out.extend(data);
    out
}

fn put(dir: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    let p = dir.join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn theme_in(dir: &Path, shade: u8) {
    put(dir, "table-bg.webp", webp(3072, 1728, false, shade));
    for n in ["table-fg", "table-chair"] {
        put(dir, &format!("{n}.webp"), webp(3072, 1728, true, shade));
    }
    let row = json!({"height": 0.5, "top": 0.2, "spacing": 0.16, "back": 0.7, "haze": [168, 198, 228, 0.06]});
    let config = json!({"v": 1, "name": "夜", "size": [3072, 1728], "rim": [[0, 0.7], [1, 0.7]], "span": [0.1, 0.9], "head": [0.5, 0.2], "one": row, "two": row});
    put(dir, "theme.json", config.to_string());
}

/// A character's folder, `w` × `h`, with masks; an outfit of a Host with `outfit`.
fn character_in(dir: &Path, name: &str, (w, h): (u32, u32), shade: u8, outfit: Option<(u8, &str)>) {
    let mut m = json!({"v": 1, "kind": "stills", "name": name, "color": "#2B8A7E", "states": {}, "framing": {"x": 0.5, "y": 0.2, "scale": 1.0}, "source": {"made_at": "2026-12-31", "rights": "测试用"}});
    for (n, st) in ["idle", "work", "report", "wait"].into_iter().enumerate() {
        m["states"][st] = json!(format!("{st}.webp"));
        put(dir, &format!("{st}.webp"), webp(w, h, true, shade + n as u8));
        put(dir, &format!("tint/{st}.webp"), webp(w, h, false, 200 + n as u8));
    }
    if let Some((level, kind)) = outfit {
        m["outfit"] = json!({"level": level, "kind": kind});
    }
    put(dir, "character.json", m.to_string());
}

/// The index in `dir`, once every file it names is there with the sha256 and the length it says, and no other file is.
fn whole_index(dir: &Path) -> Value {
    let index: Value = serde_json::from_slice(&std::fs::read(dir.join("index.json")).unwrap()).unwrap();
    let packs = index["packs"].as_array().unwrap();
    let named: Vec<&Value> = packs.iter().chain(Some(&index["theme"])).filter_map(|p| p["files"].as_object()).flat_map(|f| f.values()).collect();
    let mut want = BTreeSet::new();
    for f in named {
        let sha = f["sha256"].as_str().unwrap();
        let bytes = std::fs::read(dir.join(format!("files/{sha}.webp"))).unwrap();
        assert_eq!((rapp_docs::rev(&bytes).as_str(), json!(bytes.len())), (sha, f["bytes"].clone()));
        want.insert(format!("{sha}.webp"));
    }
    let there: BTreeSet<String> = std::fs::read_dir(dir.join("files")).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    assert_eq!(there, want);
    index
}

/// The bytes the index gives a file.
fn bytes_of(dir: &Path, files: &Value, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(format!("files/{}.webp", files[name]["sha256"].as_str().unwrap()))).unwrap()
}

fn pack<'a>(index: &'a Value, device: &str) -> &'a Value {
    index["packs"].as_array().unwrap().iter().find(|p| p["device"] == device).unwrap_or(&Value::Null)
}

#[tokio::test]
async fn themes_recruits_outfits_and_a_voice_reach_the_other_device() {
    let r = Rig::start(29640).await;
    let to = r.dir("copy");
    // The first theme and recruit, saved and used on A.
    let (night, night_s) = r.dir("night");
    theme_in(&night, 10);
    let line = ok(&r.a, &["rt", "theme", "save", &night_s, "--name", "夜", "--use"]).await;
    assert!(line.starts_with("存好了，也换上了：夜（th-"), "{line}");
    let (recruit, recruit_s) = r.dir("recruit");
    character_in(&recruit, "新人乙", (1536, 2048), 20, None);
    let line = ok(&r.a, &["rt", "recruit", "save", &recruit_s, "--name", "新人乙", "--use"]).await;
    assert!(line.starts_with("存好了，也换上了：新人乙（rc-"), "{line}");
    let first = answer(&r.b, &["rt", "theme", "ls"]).await["set"]["use"].as_str().unwrap().to_string();

    // A candidate from B: used only once it is kept.
    let (day, day_s) = r.dir("day");
    theme_in(&day, 30);
    let line = ok(&r.b, &["rt", "theme", "submit", &day_s, "--name", "昼"]).await;
    assert!(line.contains("等东家挑"), "{line}");
    let ls = answer(&r.a, &["rt", "theme", "ls"]).await;
    let items = ls["set"]["items"].as_object().unwrap();
    let (cand, item) = items.iter().find(|(_, i)| i["status"] == "candidate").unwrap();
    assert_eq!((item["name"].clone(), item["by"].clone(), ls["set"]["use"].clone()), (json!("昼"), json!(r.b.id), json!(first)));
    let early = rapp(r.a.home.path(), &["rt", "theme", "use", cand]).await;
    assert_eq!(early.code, 1, "{early:?}");
    assert!(early.err.contains("先 keep 留下"), "{early:?}");
    ok(&r.a, &["rt", "theme", "keep", cand]).await;
    ok(&r.a, &["rt", "theme", "use", cand]).await;

    // One picture changed, the rest and the layout from the first.
    let (one, one_s) = r.dir("one");
    put(&one, "table-chair.webp", webp(3072, 1728, true, 50));
    ok(&r.b, &["rt", "theme", "save", &one_s, "--name", "换椅子", "--base", &first, "--use"]).await;

    // B's Host: its card, an outfit put on, a voice from the owner on A.
    let card = json!({"v": 1, "names": [{"name": "托尼", "from": "2026-12-31"}], "color": "#2B8A7E", "body": {"sex": "male", "age": [30, 35], "skin": 4, "height": "short", "build": "sturdy"},
        "slow": {"hair": {"silhouette": "buzz cut", "color": "black"}, "mark": {"kind": "scar"}, "emblems": ["a wrench"]}});
    let (outfit, outfit_s) = r.dir("outfit");
    character_in(&outfit, "托尼", (48, 64), 70, Some((2, "smith")));
    let bare = rapp(r.b.home.path(), &["host", "wear", "add", &outfit_s, "--wear"]).await;
    assert_eq!(bare.code, 1, "no card yet: {bare:?}");
    put(r.work.path(), "card.json", card.to_string());
    ok(&r.b, &["host", "face", "draft", r.dir("card.json").1.as_str()]).await;
    assert_eq!(ok(&r.b, &["host", "wear", "add", &outfit_s, "--wear"]).await, "存好了，也换上了：l2-smith");
    let voice = [&b"RIFF\x24\0\0\0WAVEfmt "[..], &[7; 3000]].concat();
    put(r.work.path(), "voice.wav", &voice);
    let line = ok(&r.a, &["host", "face", "voice", &r.b.id, r.dir("voice.wav").1.as_str()]).await;
    assert!(line.starts_with("声音存好了"), "{line}");
    let (face, face_s) = r.dir("face");
    ok(&r.b, &["host", "face", "get", &r.b.id, "--to", &face_s]).await;
    assert_eq!(std::fs::read(face.join("voice.wav")).unwrap(), voice);

    // All of it on both devices, file by file.
    for s in [&r.a, &r.b] {
        let (dir, dir_s) = (to.0.join(&s.id), format!("{}/{}", to.1, s.id));
        let got = answer(s, &["rt", "pull", "--to", &dir_s]).await;
        assert_eq!((&got["changed"], &got["center"], &got["missing"]), (&json!(true), &json!(true), &json!([])), "{got}");
        let index = whole_index(&dir);
        let theme = &index["theme"];
        assert_eq!((theme["name"].clone(), theme["config"]["size"].clone()), (json!("换椅子"), json!([3072, 1728])), "{index}");
        assert_eq!(bytes_of(&dir, &theme["files"], "table-chair.webp"), webp(3072, 1728, true, 50));
        assert_eq!(bytes_of(&dir, &theme["files"], "table-fg.webp"), webp(3072, 1728, true, 10), "from the first");
        for (device, name, src) in [("@default", "新人乙", &recruit), (r.b.id.as_str(), "托尼", &outfit)] {
            let p = pack(&index, device);
            assert_eq!((p["name"].clone(), p["ok"].clone(), p["files"].as_object().unwrap().len()), (json!(name), json!(true), 8), "{p}");
            for f in ["idle.webp", "wait.webp", "tint/work.webp"] {
                assert_eq!(bytes_of(&dir, &p["files"], f), std::fs::read(src.join(f)).unwrap(), "{device} {f}");
            }
        }
        assert_eq!(answer(s, &["rt", "pull", "--to", &dir_s]).await["changed"], false, "nothing new");
    }

    // Back to what ships with the app: the index has no theme, and its pictures are gone.
    ok(&r.a, &["rt", "theme", "use", "--default"]).await;
    let dir = to.0.join(&r.b.id);
    ok(&r.b, &["rt", "pull", "--to", dir.to_str().unwrap()]).await;
    assert_eq!(whole_index(&dir)["theme"], Value::Null);
}

#[cfg(unix)] // B's Host reaches the service through a link to its socket.
#[tokio::test]
async fn with_no_center_the_copy_stays_and_only_the_owner_does_the_owners() {
    let r = Rig::start(29650).await;
    let (night, night_s) = r.dir("night");
    theme_in(&night, 10);
    ok(&r.a, &["rt", "theme", "save", &night_s, "--name", "夜", "--use"]).await;
    let (copy, copy_s) = r.dir("copy");
    ok(&r.b, &["rt", "pull", "--to", &copy_s]).await;

    // B as its Host sees it: all of its service's folder but the owner's token, which does not open.
    let (host, _) = r.dir("host");
    std::fs::create_dir(&host).unwrap();
    for e in std::fs::read_dir(r.b.home.path()).unwrap().flatten().filter(|e| e.file_name() != "owner.token" && e.path().is_file()) {
        std::fs::copy(e.path(), host.join(e.file_name())).unwrap();
    }
    std::os::unix::fs::symlink(r.b.home.path().join("ipc.sock"), host.join("ipc.sock")).unwrap();
    std::fs::write(host.join("owner.token"), "").unwrap();
    let line = rapp(&host, &["rt", "theme", "submit", &night_s, "--name", "Host 交的"]).await;
    assert_eq!(line.code, 0, "a candidate is anybody's: {line:?}");
    let set = answer(&r.b, &["rt", "theme", "ls"]).await["set"].clone();
    let cand = set["items"].as_object().unwrap().iter().find(|(_, i)| i["status"] == "candidate").unwrap().0.clone();
    for args in [
        &["rt", "theme", "keep", &cand][..],
        &["rt", "theme", "use", &cand],
        &["rt", "theme", "use", "--default"],
        &["rt", "theme", "rm", &cand],
        &["rt", "theme", "save", &night_s, "--name", "夜二", "--use"],
        &["rt", "recruit", "use", "--default"],
        &["host", "wear", "back", "--on", &r.a.id],
    ] {
        let no = rapp(&host, &[args, &["--json"]].concat()).await;
        assert_eq!(no.code, 5, "{args:?}: {no:?}");
        assert_eq!(serde_json::from_str::<Value>(&no.out).unwrap()["error"], "owner only", "{args:?}");
    }
    assert_eq!(answer(&r.b, &["rt", "theme", "ls"]).await["set"], set, "and nothing changed");
    ok(&r.b, &["rt", "pull", "--to", &copy_s]).await;
    let index = std::fs::read(copy.join("index.json")).unwrap();

    // The center service turned off, once it has written the candidate down: it saves a second after a change, and
    // being turned off does not wait for that.
    r.written_down(&cand).await;
    r.center_off().await;
    for s in [&r.a, &r.b] {
        let down = rapp(s.home.path(), &["rt", "pull", "--to", &copy_s, "--json"]).await;
        assert_eq!(down.code, 4, "{down:?}");
        assert_eq!(serde_json::from_str::<Value>(&down.out).unwrap()["error"], "center_down");
        assert_eq!(std::fs::read(copy.join("index.json")).unwrap(), index, "as it was");
        whole_index(&copy);
    }
    let old = answer(&r.b, &["rt", "theme", "ls"]).await;
    assert_eq!((&old["center"], &old["set"]["use"]), (&json!(false), &set["use"]), "read from the copy B keeps");
    let no = rapp(r.b.home.path(), &["rt", "theme", "use", "--default"]).await;
    assert_eq!(no.code, 4, "nothing is written: {no:?}");

    // On again: nothing lost.
    ipc(&r.a, json!({"cmd": "state", "on": true})).await;
    wait_for(&r.b, |s| s["outbox"]["dest"]["id"] == r.a.id).await;
    let back = answer(&r.b, &["rt", "pull", "--to", &copy_s]).await;
    assert_eq!(back["center"], true, "{back}");
    assert_eq!(answer(&r.b, &["rt", "theme", "ls"]).await["set"], set);

    // Its whole device gone, the copy still stays.
    r.a.svc.stop();
    for args in [&["rt", "pull", "--to", &copy_s][..], &["rt", "theme", "use", "--default"]] {
        let gone = rapp(r.b.home.path(), &[args, &["--json"]].concat()).await;
        assert_eq!(gone.code, 4, "{args:?}: {gone:?}");
        assert_eq!(serde_json::from_str::<Value>(&gone.out).unwrap()["error"], "center_down", "{args:?}");
    }
    assert_eq!(whole_index(&copy)["theme"]["name"], "夜");
}
