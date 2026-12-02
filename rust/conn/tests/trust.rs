use std::sync::Arc;

use rapp_conn::{e2e_accept, e2e_connect, hello_server, read_welcome, send_hello, send_hello_guest, send_hello_with, Door, Facts, Me, Paired, Pipe, Tries};
use rapp_net::line::{read_json, read_line, write_json};
use rapp_wire::{Fp, Identity, Key};
use serde_json::json;
use std::time::Duration;
use tokio::io::{duplex, AsyncWriteExt};

const A_ID: &str = "123456789";
/// A's password in these tests.
const PW: &str = "pw";

/// A's door: password `PW`, no stall on a miss.
fn door(tries: &Tries) -> Door<'_> {
    Door { password: PW, tries, wrong_delay: Duration::ZERO, generation: 0 }
}

struct Rig {
    a: Identity,
    b: Identity,
    ap: Pipe,
    af: Facts,
    bp: Pipe,
    bf: Facts,
}

async fn rig() -> Rig {
    let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    rig_of(a, b).await
}

/// A connection between the given two devices.
async fn rig_of(a: Identity, b: Identity) -> Rig {
    let (x, y) = duplex(64 * 1024);
    let (acc, con) = tokio::join!(e2e_accept(x, &a), e2e_connect(y, &b));
    let ((ap, af), (bp, bf)) = (acc.unwrap(), con.unwrap());
    assert_eq!((af.peer, bf.peer), (b.fp, a.fp));
    assert_eq!(af.ekm, bf.ekm);
    Rig { a, b, ap, af, bp, bf }
}

fn me<'a>(id: &'a str, name: &'a str, key: Option<&'a Key>) -> Me<'a> {
    Me { id, name, key }
}

#[tokio::test]
async fn same_key_trusts_and_pairs() {
    let mut r = rig().await;
    let key = Key::new_local();
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&key)), Some(PW)).await.unwrap();
    write_json(&mut r.bp, &json!({"op": "ping"})).await.unwrap();
    let g = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    assert!(g.newly);
    assert_eq!((g.name.as_str(), g.fp), ("bee", r.b.fp));
    assert_eq!(read_json(&mut r.ap).await.unwrap()["op"], "ping");
    let acc = read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.unwrap();
    assert_eq!((acc.id.as_str(), acc.name.as_str(), acc.fp, acc.changed), (A_ID, "ay", r.a.fp, false));
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(home.path().join("paired.json")).unwrap()).unwrap();
    assert_eq!(v[0]["fp"], r.b.fp.to_string());
    assert_eq!(v[0]["name"], "bee");
}

/// A device that proved the key but never gave the password gets in as a guest of the center service when it
/// asks to (center spec §11), and is not paired: everything else still needs the password.
#[tokio::test]
async fn a_center_guest_gets_in_on_the_key_alone_and_is_not_paired() {
    let mut r = rig().await;
    let key = Key::new_local();
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_guest(&mut r.bp, &r.bf, &me("", "bee", Some(&key))).await.unwrap();
    let g = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    assert!(g.guest && !g.newly && !g.logged_in);
    read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.unwrap();
    assert!(!paired.contains(&r.b.fp));
    assert!(!home.path().join("paired.json").exists());
}

#[tokio::test]
async fn a_center_guest_still_needs_the_key() {
    let mut r = rig().await;
    let (ka, kb) = (Key::new_local(), Key::new_local());
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_guest(&mut r.bp, &r.bf, &me("", "bee", Some(&kb))).await.unwrap();
    let e = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&ka)), &paired, &door(&Tries::new())).await.err().unwrap();
    assert_eq!(e.to_string(), "not trusted");
}

#[tokio::test]
async fn a_paired_device_asking_as_a_guest_is_no_guest() {
    let mut r = rig().await;
    let key = Key::new_local();
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    paired.add(&r.b.fp, "bee").unwrap();
    send_hello_guest(&mut r.bp, &r.bf, &me("", "bee", Some(&key))).await.unwrap();
    let g = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    assert!(!g.guest);
}

#[tokio::test]
async fn different_keys_refuse() {
    let mut r = rig().await;
    let (ka, kb) = (Key::new_local(), Key::new_local());
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&kb)), Some(PW)).await.unwrap();
    let e = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&ka)), &paired, &door(&Tries::new())).await.err().unwrap();
    assert_eq!(e.to_string(), "not trusted");
    let e = read_welcome(&mut r.bp, &r.bf, Some(&kb), A_ID, None).await.err().unwrap();
    assert_eq!(e.to_string(), "not trusted");
    assert!(!paired.contains(&r.b.fp));
    assert!(!home.path().join("paired.json").exists());
}

#[tokio::test]
async fn known_fp_needs_no_key() {
    let mut r = rig().await;
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    paired.add(&r.b.fp, "bee").unwrap();
    send_hello(&mut r.bp, &r.bf, &me("", "bee", None)).await.unwrap();
    let g = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", None), &paired, &door(&Tries::new())).await.unwrap();
    assert!(!g.newly);
    let acc = read_welcome(&mut r.bp, &r.bf, None, A_ID, Some(&r.a.fp)).await.unwrap();
    assert!(!acc.changed);
}

#[tokio::test]
async fn mitm_cannot_forward_proofs() {
    let key = Key::new_local();
    let (a, b, m) = (Identity::generate().unwrap(), Identity::generate().unwrap(), Arc::new(Identity::generate().unwrap()));
    let (b_io, m_in) = duplex(64 * 1024);
    let (m_out, a_io) = duplex(64 * 1024);
    let (acc, con, mitm_up) = tokio::join!(e2e_accept(a_io, &a), e2e_connect(b_io, &b), async {
        tokio::join!(e2e_accept(m_in, &m), e2e_connect(m_out, &m))
    });
    let ((mut ap, af), (mut bp, bf)) = (acc.unwrap(), con.unwrap());
    let ((mut m_b, _), (mut m_a, _)) = (mitm_up.0.unwrap(), mitm_up.1.unwrap());
    // the two real endpoints see different handshakes
    assert_ne!(af.ekm, bf.ekm);
    assert_eq!((af.peer, bf.peer), (m.fp, m.fp));

    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_with(&mut bp, &bf, &me("", "bee", Some(&key)), Some(PW)).await.unwrap();
    // the man in the middle forwards every line unchanged
    let fwd = async {
        let hello = read_line(&mut m_b).await.unwrap().unwrap();
        m_a.write_all(format!("{hello}\n").as_bytes()).await.unwrap();
        m_a.flush().await.unwrap();
        if let Some(reply) = read_line(&mut m_a).await.unwrap() {
            m_b.write_all(format!("{reply}\n").as_bytes()).await.unwrap();
            m_b.flush().await.unwrap();
        }
    };
    let (a_me, tries) = (me(A_ID, "ay", Some(&key)), Tries::new());
    let a_door = door(&tries);
    let (e, _) = tokio::join!(hello_server(&mut ap, &af, &a_me, &paired, &a_door), fwd);
    assert_eq!(e.err().unwrap().to_string(), "not trusted");
    let e = read_welcome(&mut bp, &bf, Some(&key), A_ID, None).await.err().unwrap();
    assert_eq!(e.to_string(), "not trusted");
    assert!(!paired.contains(&m.fp) && !paired.contains(&b.fp));
    assert!(!home.path().join("paired.json").exists());
}

#[tokio::test]
async fn same_hello_passes_without_a_man_in_the_middle() {
    // Control for the test above: with no man in the middle the very same hello is accepted.
    let mut r = rig().await;
    let key = Key::new_local();
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&key)), Some(PW)).await.unwrap();
    assert!(hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.is_ok());
}

#[tokio::test]
async fn wrong_id_is_refused() {
    let mut r = rig().await;
    let key = Key::new_local();
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&key)), Some(PW)).await.unwrap();
    hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    let e = read_welcome(&mut r.bp, &r.bf, Some(&key), "987654321", None).await.err().unwrap();
    assert_eq!(e.to_string(), "not trusted");
}

#[tokio::test]
async fn changed_fp_with_good_proof() {
    let key = Key::new_local();
    let other = Fp([9; 32]);
    for with_key in [true, false] {
        let mut r = rig().await;
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let bk = with_key.then_some(&key);
        send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&key)), Some(PW)).await.unwrap();
        hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
        let res = read_welcome(&mut r.bp, &r.bf, bk, A_ID, Some(&other)).await;
        if with_key {
            let acc = res.unwrap();
            assert!(acc.changed);
            assert_eq!(acc.fp, r.a.fp);
        } else {
            assert_eq!(res.err().unwrap().to_string(), "host key mismatch");
        }
    }
}

mod password {
    use super::*;
    
    async fn run(r: &mut Rig, key_b: Option<&Key>, pw: Option<&str>, key_a: &Key, paired: &Paired) -> anyhow::Result<rapp_conn::Greeted> {
        let tries = Tries::new();
        send_hello_with(&mut r.bp, &r.bf, &me("", "bee", key_b), pw).await.unwrap();
        hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(key_a)), paired, &door(&tries)).await
    }

    #[tokio::test]
    async fn key_without_password_is_asked_for_it() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let e = run(&mut r, Some(&key), None, &key, &paired).await.err().unwrap();
        assert_eq!(e.to_string(), "password required");
        let e = read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.err().unwrap();
        assert_eq!(e.to_string(), "password required");
        assert!(!paired.contains(&r.b.fp));
    }

    #[tokio::test]
    async fn wrong_password_is_refused() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let e = run(&mut r, Some(&key), Some("nope"), &key, &paired).await.err().unwrap();
        assert_eq!(e.to_string(), "bad password");
        let e = read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.err().unwrap();
        assert_eq!(e.to_string(), "bad password");
        assert!(!paired.contains(&r.b.fp));
    }

    #[tokio::test]
    async fn right_password_pairs() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let g = run(&mut r, Some(&key), Some("pw"), &key, &paired).await.unwrap();
        assert!(g.newly && g.logged_in);
        assert!(paired.contains(&r.b.fp));
        read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.unwrap();
    }

    #[tokio::test]
    async fn known_device_needs_no_password() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        paired.add(&r.b.fp, "bee").unwrap();
        let g = run(&mut r, None, None, &key, &paired).await.unwrap();
        assert!(!g.newly && !g.logged_in);
    }

    #[tokio::test]
    async fn password_without_key_is_not_trusted() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let e = run(&mut r, None, Some("pw"), &key, &paired).await.err().unwrap();
        assert_eq!(e.to_string(), "not trusted");
        assert!(!paired.contains(&r.b.fp));
    }

    /// The password was checked as it stood when the door was made, but the list has been cleared
    /// since (the password changed): the right old password adds nothing.
    #[tokio::test]
    async fn password_checked_before_a_clear_adds_nothing() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let tries = Tries::new();
        let stale = Door { generation: paired.generation(), ..door(&tries) };
        paired.clear().unwrap();
        send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&key)), Some(PW)).await.unwrap();
        let e = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &stale).await.err().unwrap();
        assert_eq!(e.to_string(), "bad password");
        let e = read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.err().unwrap();
        assert_eq!(e.to_string(), "bad password");
        assert!(!paired.contains(&r.b.fp));
    }

    /// The miss that locks the door says so to A (once); B sees the same `bad password`.
    #[tokio::test]
    async fn the_locking_miss_is_told_apart() {
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        let tries = Tries::new();
        let mut locks = 0;
        for _ in 0..rapp_conn::TRY_MAX + 2 {
            let mut r = rig().await;
            send_hello_with(&mut r.bp, &r.bf, &me("", "bee", Some(&key)), Some("nope")).await.unwrap();
            let e = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&tries)).await.err().unwrap();
            assert_eq!(e.to_string(), "bad password");
            locks += usize::from(e.is::<rapp_conn::LockStarted>());
            let e = read_welcome(&mut r.bp, &r.bf, Some(&key), A_ID, None).await.err().unwrap();
            assert_eq!(e.to_string(), "bad password");
        }
        assert_eq!(locks, 1);
    }

    #[tokio::test]
    async fn broken_list_falls_back_to_key() {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::broken(home.path());
        let g = run(&mut r, Some(&key), None, &key, &paired).await.unwrap();
        assert!(!g.newly && !g.logged_in);
        assert!(!home.path().join("paired.json").exists());
    }
}

const B_ID: &str = "234567890";

#[tokio::test]
async fn hello_with_and_without_id_are_both_accepted() {
    for (sent, want) in [(B_ID, Some(B_ID)), ("", None), ("12345", None), ("012345678", None), ("12345678x", None)] {
        let mut r = rig().await;
        let key = Key::new_local();
        let home = tempfile::tempdir().unwrap();
        let paired = Paired::load(home.path()).unwrap();
        send_hello_with(&mut r.bp, &r.bf, &me(sent, "bee", Some(&key)), Some(PW)).await.unwrap();
        let g = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
        assert_eq!(g.id.as_deref(), want, "sent {sent:?}");
    }
}

#[tokio::test]
async fn hello_line_has_id_only_when_given() {
    let (x, mut y) = duplex(64 * 1024);
    let mut p: rapp_conn::Pipe = Box::new(x);
    let r = rig().await;
    send_hello(&mut p, &r.bf, &me(B_ID, "bee", None)).await.unwrap();
    let v = read_json(&mut y).await.unwrap();
    assert_eq!(v["id"], B_ID);
    send_hello(&mut p, &r.bf, &me("", "bee", None)).await.unwrap();
    let v = read_json(&mut y).await.unwrap();
    assert!(v.get("id").is_none());
}

#[tokio::test]
async fn paired_json_keeps_the_id_and_a_hello_without_one_does_not_clear_it() {
    let key = Key::new_local();
    let home = tempfile::tempdir().unwrap();
    let paired = Paired::load(home.path()).unwrap();
    let read = || -> serde_json::Value { serde_json::from_slice(&std::fs::read(home.path().join("paired.json")).unwrap()).unwrap() };
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let ids = || (Identity::load_or_create(da.path(), "device").unwrap(), Identity::load_or_create(db.path(), "device").unwrap());
    let (a, b) = ids();
    let mut r = rig_of(a, b).await;
    send_hello_with(&mut r.bp, &r.bf, &me(B_ID, "bee", Some(&key)), Some(PW)).await.unwrap();
    let g = hello_server(&mut r.ap, &r.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    assert!(g.newly);
    assert_eq!(read()[0]["id"], B_ID);
    // Same device again, no id: the stored one stays.
    let mut r2 = { let (a, b) = ids(); rig_of(a, b).await };
    send_hello(&mut r2.bp, &r2.bf, &me("", "bee", Some(&key))).await.unwrap();
    let g = hello_server(&mut r2.ap, &r2.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    assert_eq!(g.id, None);
    assert_eq!(read()[0]["id"], B_ID);
    // A new id from a known device replaces it.
    let mut r3 = { let (a, b) = ids(); rig_of(a, b).await };
    send_hello(&mut r3.bp, &r3.bf, &me("345678901", "bee", Some(&key))).await.unwrap();
    hello_server(&mut r3.ap, &r3.af, &me(A_ID, "ay", Some(&key)), &paired, &door(&Tries::new())).await.unwrap();
    assert_eq!(read()[0]["id"], "345678901");
    assert_eq!(Paired::load(home.path()).unwrap().id_of(&r.b.fp).as_deref(), Some("345678901"));
}
