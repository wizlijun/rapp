//! Who may send which request (design section 6).

use crate::owner::FIRST_PERSON_UID;
use crate::peer::Peer;
use crate::proto::{Request, SCREEN_HOST_ENV};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnAuth {
    /// Only the registered prelogin process (production).
    PreloginPid,
    /// Any process of this uid (integration tests only).
    AnyUid(u32),
}

#[derive(Debug, Clone)]
pub struct AuthCtx {
    pub owner_uid: Option<u32>,
    pub prelogin_pid: Option<i32>,
    pub root_uid: u32,
    pub spawn: SpawnAuth,
    /// `rapp-daemon daemon --screen-only`: hands in people's sessions and `spawn-screen-host`
    /// exist only there; full system mode keeps its root-only hand.
    pub screen_only: bool,
}

fn is_owner(peer: Peer, ctx: &AuthCtx) -> bool {
    ctx.owner_uid == Some(peer.uid)
}

fn valid_version(v: &str) -> bool {
    v.split('.')
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

pub fn allowed(req: &Request, peer: Peer, ctx: &AuthCtx) -> Result<(), &'static str> {
    match req {
        Request::Status => Ok(()),
        Request::Hello if is_owner(peer, ctx) => Ok(()),
        Request::Hello => Err("owner only"),
        // Updates: the owner's service, or root (installer, admin tools).
        Request::Rollback if is_owner(peer, ctx) || peer.uid == ctx.root_uid => Ok(()),
        Request::Rollback => Err("owner only"),
        Request::RegisterHand | Request::SetOwner { .. } if peer.uid == ctx.root_uid => Ok(()),
        // Screen-only: a hand in every person's session but the owner's (the owner's own rapp-host
        // captures there).
        Request::RegisterHand
            if ctx.screen_only && peer.uid >= FIRST_PERSON_UID && !is_owner(peer, ctx) =>
        {
            Ok(())
        }
        Request::RegisterHand | Request::SetOwner { .. } => Err("root only"),
        Request::SpawnScreenHost { args, env, .. } => {
            if !ctx.screen_only {
                Err("not the screen daemon")
            } else if !is_owner(peer, ctx) {
                Err("owner only")
            } else if args.first().map(String::as_str) != Some("serve") {
                Err("not a serve")
            } else if !args.iter().any(|a| a == "--relay-input") {
                Err("no --relay-input")
            } else if env.keys().any(|k| !SCREEN_HOST_ENV.contains(&k.as_str())) {
                Err("env not allowed")
            } else {
                Ok(())
            }
        }
        Request::FetchUpdate { version, proxy } => {
            if !is_owner(peer, ctx) && peer.uid != ctx.root_uid {
                Err("owner only")
            } else if !valid_version(version) {
                Err("bad version")
            } else if proxy
                .as_deref()
                .is_some_and(|p| rapp_update::validate_proxy(p).is_err())
            {
                Err("bad proxy")
            } else {
                Ok(())
            }
        }
        Request::ApplyUpdate { version } => {
            if !is_owner(peer, ctx) && peer.uid != ctx.root_uid {
                Err("owner only")
            } else if !valid_version(version) {
                Err("bad version")
            } else {
                Ok(())
            }
        }
        Request::SpawnHost { args } => {
            let who = match ctx.spawn {
                SpawnAuth::PreloginPid => ctx.prelogin_pid == Some(peer.pid),
                SpawnAuth::AnyUid(u) => peer.uid == u,
            };
            if !who {
                return Err("not the prelogin process");
            }
            match args.first().map(String::as_str) {
                None => Err("empty args"),
                Some("secure-helper" | "daemon" | "agent") => Err("reserved subcommand"),
                Some(_) => Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(spawn: SpawnAuth) -> AuthCtx {
        AuthCtx {
            owner_uid: Some(501),
            prelogin_pid: Some(77),
            root_uid: 0,
            spawn,
            screen_only: false,
        }
    }
    fn p(uid: u32, pid: i32) -> Peer {
        Peer { uid, pid }
    }
    fn spawn(args: &[&str]) -> Request {
        Request::SpawnHost {
            args: args.iter().map(|s| s.to_string()).collect(),
        }
    }
    fn screen(uid: u32, args: &[&str]) -> Request {
        Request::SpawnScreenHost {
            uid,
            args: args.iter().map(|s| s.to_string()).collect(),
            env: Default::default(),
        }
    }
    fn screen_env(env: &[(&str, &str)]) -> Request {
        Request::SpawnScreenHost {
            uid: 0,
            args: vec!["serve".into(), "--relay-input".into(), "--token-env".into(), "RAPP_TOKEN".into()],
            env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }
    fn ver(v: &str) -> (Request, Request) {
        (
            Request::FetchUpdate {
                version: v.into(),
                proxy: None,
            },
            Request::ApplyUpdate { version: v.into() },
        )
    }

    #[test]
    fn auth_table() {
        let c = ctx(SpawnAuth::PreloginPid);
        // Status: anyone
        assert!(allowed(&Request::Status, p(999, 1), &c).is_ok());
        // Hello: owner only
        assert!(allowed(&Request::Hello, p(501, 1), &c).is_ok());
        assert!(allowed(&Request::Hello, p(502, 1), &c).is_err());
        assert!(allowed(&Request::Hello, p(0, 1), &c).is_err());
        let no_owner = AuthCtx {
            owner_uid: None,
            ..ctx(SpawnAuth::PreloginPid)
        };
        assert!(allowed(&Request::Hello, p(501, 1), &no_owner).is_err());
        assert!(allowed(
            &Request::FetchUpdate {
                version: "1".into(),
                proxy: None,
            },
            p(501, 1),
            &no_owner
        )
        .is_err());
        // RegisterHand / SetOwner: root; RegisterHand also any person's account but the owner's
        for r in [
            Request::RegisterHand,
            Request::SetOwner { name: "a".into() },
        ] {
            assert!(allowed(&r, p(0, 1), &c).is_ok());
            assert!(allowed(&r, p(501, 1), &c).is_err());
        }
        let sc = AuthCtx {
            screen_only: true,
            ..ctx(SpawnAuth::PreloginPid)
        };
        let sc_no_owner = AuthCtx {
            owner_uid: None,
            ..sc.clone()
        };
        // Full system mode keeps its root-only hand; screen-only adds people's sessions.
        assert!(allowed(&Request::RegisterHand, p(502, 1), &c).is_err());
        assert!(allowed(&Request::RegisterHand, p(502, 1), &no_owner).is_err());
        assert!(allowed(&Request::RegisterHand, p(0, 1), &sc).is_ok());
        assert!(allowed(&Request::RegisterHand, p(502, 1), &sc).is_ok());
        assert!(allowed(&Request::RegisterHand, p(501, 1), &sc).is_err());
        assert!(allowed(&Request::RegisterHand, p(500, 1), &sc).is_err());
        assert!(allowed(&Request::RegisterHand, p(501, 1), &sc_no_owner).is_ok());
        assert!(allowed(&Request::SetOwner { name: "a".into() }, p(502, 1), &sc).is_err());
        // SpawnScreenHost: screen-only, the owner only, and only a relay-input `serve`
        let relay = screen(0, &["serve", "--app", "desktop:", "--relay-input"]);
        assert!(allowed(&relay, p(501, 1), &sc).is_ok());
        assert!(allowed(&relay, p(501, 1), &c).is_err(), "full system mode");
        assert!(allowed(&screen(502, &["serve", "--relay-input"]), p(501, 1), &sc).is_ok());
        assert!(allowed(&screen(0, &["serve", "--app", "desktop:"]), p(501, 1), &sc).is_err());
        assert!(allowed(&screen(0, &["agent", "--relay-input"]), p(501, 1), &sc).is_err());
        assert!(allowed(&screen(0, &["--relay-input", "serve"]), p(501, 1), &sc).is_err());
        assert!(allowed(&screen(0, &[]), p(501, 1), &sc).is_err());
        assert!(allowed(&relay, p(502, 1), &sc).is_err());
        assert!(allowed(&relay, p(0, 1), &sc).is_err());
        assert!(allowed(&relay, p(0, 77), &sc).is_err());
        assert!(allowed(&relay, p(501, 1), &sc_no_owner).is_err());
        // env: only the token
        assert!(allowed(&screen_env(&[("RAPP_TOKEN", "t")]), p(501, 1), &sc).is_ok());
        for bad in [&[("PATH", "/tmp")][..], &[("DYLD_INSERT_LIBRARIES", "x")], &[("RAPP_TOKEN", "t"), ("HOME", "/")]] {
            assert_eq!(allowed(&screen_env(bad), p(501, 1), &sc), Err("env not allowed"), "{bad:?}");
        }
        // Updates: the screen-only daemon takes them like full system mode (owner or root).
        for r in [ver("1.2.3").0, ver("1.2.3").1, Request::Rollback] {
            assert!(allowed(&r, p(501, 1), &sc).is_ok());
            assert!(allowed(&r, p(502, 1), &sc).is_err());
        }
        let c2 = AuthCtx {
            root_uid: 1234,
            ..ctx(SpawnAuth::PreloginPid)
        };
        assert!(allowed(&Request::RegisterHand, p(1234, 1), &c2).is_ok());
        assert!(allowed(&Request::RegisterHand, p(0, 1), &c2).is_err());
        // Updates: owner or root, version [0-9.]+
        for v in ["1.2.3", "0"] {
            let (f, a) = ver(v);
            for r in [&f, &a] {
                assert!(allowed(r, p(501, 1), &c).is_ok());
                assert!(allowed(r, p(502, 1), &c).is_err());
                assert!(allowed(r, p(0, 77), &c).is_ok());
                assert!(allowed(r, p(0, 1), &no_owner).is_ok());
            }
        }
        for v in [
            "", ".", "..", "1..2", ".1", "1.", "1.2-x", "../1", "1 2", "v1", "1\n",
        ] {
            let (f, a) = ver(v);
            assert!(allowed(&f, p(501, 1), &c).is_err(), "{v:?}");
            assert!(allowed(&a, p(501, 1), &c).is_err(), "{v:?}");
            assert!(allowed(&f, p(0, 1), &c).is_err(), "{v:?} from root");
        }
        assert!(allowed(&Request::Rollback, p(501, 1), &c).is_ok());
        assert!(allowed(&Request::Rollback, p(0, 1), &c).is_ok());
        assert!(allowed(&Request::Rollback, p(502, 1), &c).is_err());
        assert!(allowed(&Request::Rollback, p(501, 1), &no_owner).is_err());
    }

    #[test]
    fn spawn_prelogin_pid() {
        let c = ctx(SpawnAuth::PreloginPid);
        assert!(allowed(&spawn(&["x"]), p(0, 77), &c).is_ok());
        assert!(allowed(&spawn(&["x"]), p(0, 78), &c).is_err());
        assert!(allowed(&spawn(&["x"]), p(501, 77), &c).is_ok()); // pid is the gate
        let none = AuthCtx {
            prelogin_pid: None,
            ..ctx(SpawnAuth::PreloginPid)
        };
        assert!(allowed(&spawn(&["x"]), p(0, 77), &none).is_err());
        for bad in ["secure-helper", "daemon", "agent"] {
            assert!(allowed(&spawn(&[bad, "y"]), p(0, 77), &c).is_err());
        }
        assert!(allowed(&spawn(&[]), p(0, 77), &c).is_err());
        assert!(allowed(&spawn(&["x", "daemon"]), p(0, 77), &c).is_ok());
    }

    #[test]
    fn spawn_any_uid() {
        let c = ctx(SpawnAuth::AnyUid(600));
        assert!(allowed(&spawn(&["x"]), p(600, 1), &c).is_ok());
        assert!(allowed(&spawn(&["x"]), p(0, 77), &c).is_err());
        for bad in ["secure-helper", "daemon", "agent"] {
            assert!(allowed(&spawn(&[bad]), p(600, 1), &c).is_err());
        }
        assert!(allowed(&spawn(&[]), p(600, 1), &c).is_err());
    }
}
