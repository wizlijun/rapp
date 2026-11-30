#![cfg(windows)]
//! Windows ordinary-user tests (and SYSTEM-ignored tests) for pipe security and peer identity
//! (Plan F Task 1 Steps 2–3).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rapp_net::win::current_user_sid;
use rapp_svc_windows::client;
use rapp_svc_windows::peer::Peer;
use rapp_svc_windows::pipe::{serve, Access, PipeInstance};
use rapp_svc_windows::proto::{Mode, Request, Response};
use rapp_svc_windows::settings::{may_claim, MemoryStore, Settings, Store};
use windows_sys::Win32::System::Pipes::{PIPE_REJECT_REMOTE_CLIENTS, PIPE_SERVER_END};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;

static SEQ: AtomicUsize = AtomicUsize::new(1);

fn unique_pipe(tag: &str) -> String {
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!(r"\\.\pipe\rapp-svc.t1.{pid}.{seq}.{tag}")
}

#[test]
fn peer_reports_my_sid_session_and_image() {
    let sid = current_user_sid().unwrap();
    let pipe = unique_pipe("peer");
    let observed: Arc<Mutex<Option<Peer>>> = Arc::new(Mutex::new(None));
    let obs_clone = observed.clone();

    let server = serve(&pipe, Access::User(sid.clone()), move |peer, req| {
        assert_eq!(req, Request::Status);
        *obs_clone.lock().unwrap() = Some(peer.clone());
        Response::ok()
    })
    .unwrap();

    let resp = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap();
    assert!(resp.ok);
    server.shutdown();

    let peer = observed.lock().unwrap().clone().expect("handler observed peer");
    let mut my_session = 0u32;
    let ok = unsafe { ProcessIdToSessionId(std::process::id(), &mut my_session) };
    assert_ne!(ok, 0);

    assert_eq!(peer.sid, sid);
    assert_eq!(peer.session, my_session);
    assert_eq!(peer.pid, std::process::id());
    assert!(!peer.is_system);
    assert_eq!(
        peer.image.to_string_lossy().to_ascii_lowercase(),
        std::env::current_exe().unwrap().to_string_lossy().to_ascii_lowercase()
    );
}

#[test]
fn user_pipe_dacl_has_exactly_user_and_system() {
    let sid = current_user_sid().unwrap();
    let pipe = unique_pipe("dacl");
    let inst = PipeInstance::create_with_access(&pipe, &Access::User(sid.clone())).unwrap();
    let mut sids = inst.dacl_allow_sids().unwrap();
    sids.sort();
    let mut expected = vec![sid, "S-1-5-18".to_string()];
    expected.sort();
    assert_eq!(sids, expected);
}

#[test]
fn system_pipe_dacls_include_administrators_and_expected_principals() {
    let sid = current_user_sid().unwrap();

    let p_owner = PipeInstance::create_with_access(
        &unique_pipe("sys-owner"),
        &Access::OwnerAndSystem(sid.clone()),
    )
    .unwrap();
    let mut sids = p_owner.dacl_allow_sids().unwrap();
    sids.sort();
    let mut expected = vec![sid, "S-1-5-18".to_string(), "S-1-5-32-544".to_string()];
    expected.sort();
    assert_eq!(sids, expected);

    let p_claim = PipeInstance::create_with_access(
        &unique_pipe("sys-claim"),
        &Access::SystemAndInteractive,
    )
    .unwrap();
    let mut sids = p_claim.dacl_allow_sids().unwrap();
    sids.sort();
    let mut expected = vec![
        "S-1-5-18".to_string(),
        "S-1-5-32-544".to_string(),
        "S-1-5-4".to_string(),
    ];
    expected.sort();
    assert_eq!(sids, expected);

    let p_only =
        PipeInstance::create_with_access(&unique_pipe("sys-only"), &Access::SystemOnly).unwrap();
    let mut sids = p_only.dacl_allow_sids().unwrap();
    sids.sort();
    let mut expected = vec!["S-1-5-18".to_string(), "S-1-5-32-544".to_string()];
    expected.sort();
    assert_eq!(sids, expected);
}

#[test]
fn first_instance_flag_refuses_a_second_server() {
    let sid = current_user_sid().unwrap();
    let pipe = unique_pipe("first");
    let _first = PipeInstance::create_with_access(&pipe, &Access::User(sid.clone())).unwrap();
    let second = PipeInstance::create_with_access(&pipe, &Access::User(sid));
    assert!(second.is_err(), "FILE_FLAG_FIRST_PIPE_INSTANCE must refuse a second server");
}

#[test]
fn remote_clients_are_rejected_by_flag() {
    let sid = current_user_sid().unwrap();
    let pipe = unique_pipe("remote");
    let inst = PipeInstance::create_with_access(&pipe, &Access::User(sid)).unwrap();
    assert_ne!(
        inst.pipe_mode() & PIPE_REJECT_REMOTE_CLIENTS,
        0,
        "PIPE_REJECT_REMOTE_CLIENTS must be set on CreateNamedPipeW"
    );
    let info_flags = inst.pipe_info_flags().unwrap();
    assert_ne!(info_flags & PIPE_SERVER_END, 0);
}

#[test]
fn claim_records_the_peer_not_the_message_and_second_claim_is_refused() {
    let my_sid = current_user_sid().unwrap();
    let pipe = unique_pipe("claim");
    let store = Arc::new(MemoryStore::new(Settings {
        owner: None,
        mode: Some(Mode::System),
        claim_until: Some(u64::MAX),
        sas_policy_before: None,
        update_url: None,
    }));

    let store_h = store.clone();
    let server = serve(&pipe, Access::User(my_sid.clone()), move |peer, req| match req {
        Request::ClaimOwner => {
            let mut s = store_h.load();
            if let Err(why) = may_claim(&s, 100, peer.interactive) {
                return Response::err(why);
            }
            s.owner = Some(peer.sid.clone());
            s.claim_until = None;
            let _ = store_h.save(&s);
            Response::ok()
        }
        _ => Response::err("unsupported"),
    })
    .unwrap();

    // Send a hand-crafted JSON line with a spoofed "sid":"S-1-5-18" field: serde ignores unknown
    // fields and the handler records `peer.sid`, never the message.
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{
            CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL,
            OPEN_EXISTING, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
        };
        let w: Vec<u16> = OsStr::new(&pipe).encode_wide().chain(std::iter::once(0)).collect();
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(h, INVALID_HANDLE_VALUE);
        let msg = br#"{"op":"claim-owner","sid":"S-1-5-18"}"#.to_vec();
        let mut line = msg;
        line.push(b'\n');
        let mut nw = 0u32;
        unsafe {
            assert_ne!(WriteFile(h, line.as_ptr(), line.len() as u32, &mut nw, std::ptr::null_mut()), 0);
            FlushFileBuffers(h);
        }
        let mut out = vec![0u8; 256];
        let mut nr = 0u32;
        unsafe {
            let _ = ReadFile(h, out.as_mut_ptr(), out.len() as u32, &mut nr, std::ptr::null_mut());
            CloseHandle(h);
        }
        let resp: Response = serde_json::from_slice(&out[..nr as usize]).unwrap();
        assert!(resp.ok, "first claim should succeed: {resp:?}");
    }
    assert_eq!(store.load().owner.as_deref(), Some(my_sid.as_str()));

    // Second claim must be refused.
    let second = client::request(&pipe, &Request::ClaimOwner, Duration::from_secs(2)).unwrap();
    assert!(!second.ok);
    assert_eq!(second.error.as_deref(), Some("owner already set"));

    server.shutdown();
}

#[test]
#[ignore = "requires SYSTEM service via scripts/test-windows-system.ps1"]
fn another_user_cannot_connect() {
    // Run under a temporary non-owner local user against \\.\pipe\rapp-svc:
    // connecting must fail with access denied (not ok).
    let res = client::request(r"\\.\pipe\rapp-svc", &Request::Status, Duration::from_secs(2));
    assert!(res.is_err(), "non-owner must be refused by \\\\.\\pipe\\rapp-svc");
}
