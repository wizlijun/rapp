//! `rapp-svc ctl <op>`: sends one JSON request to `rapp-svc`, prints the JSON answer line,
//! and exits 0 on `ok: true`, 1 otherwise, 2 when nothing listens.

use crate::proto::Request;

pub fn parse_args(args: &[String]) -> Result<Request, String> {
    let op = args.first().map(String::as_str).unwrap_or("");
    match op {
        "status" => Ok(Request::Status),
        "start" => Ok(Request::Start),
        "stop" => Ok(Request::Stop),
        "restart" => Ok(Request::Restart),
        "claim-owner" => Ok(Request::ClaimOwner),
        "sas" => Ok(Request::Sas),
        "reattach" => Ok(Request::Reattach),
        "rollback" => Ok(Request::Rollback),
        "fetch-update" => {
            let version = args.get(1).ok_or_else(|| "usage: rapp-svc ctl fetch-update <version> [--proxy <url>]".to_string())?;
            let mut proxy = None;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--proxy" {
                    let raw = args.get(i + 1).ok_or_else(|| "missing --proxy value".to_string())?;
                    proxy = Some(rapp_update::validate_proxy(raw)?);
                    i += 2;
                } else if let Some(raw) = args[i].strip_prefix("--proxy=") {
                    proxy = Some(rapp_update::validate_proxy(raw)?);
                    i += 1;
                } else {
                    return Err(format!("unexpected arg: {}", args[i]));
                }
            }
            Ok(Request::FetchUpdate { version: version.clone(), proxy })
        }
        "apply-update" => {
            let version = args.get(1).ok_or_else(|| "usage: rapp-svc ctl apply-update <version> [--confirm]".to_string())?;
            let confirm = args.iter().skip(2).any(|a| a == "--confirm");
            Ok(Request::ApplyUpdate { version: version.clone(), confirm })
        }
        _ => Err(format!("unknown ctl op: {op} (expected status|start|stop|restart)")),
    }
}

#[cfg(windows)]
pub fn run(args: &[String]) -> i32 {
    use crate::client::{self, ClientError};
    use crate::layout::pipe_name;
    use crate::proto::{Mode, Response};
    use std::time::Duration;

    let req = match parse_args(args) {
        Ok(r) => r,
        Err(e) => {
            let line = serde_json::to_string(&Response::err(&e)).unwrap_or_default();
            println!("{line}");
            return 1;
        }
    };

    let sid = match rapp_net::win::current_user_sid() {
        Ok(s) => s,
        Err(e) => {
            let line = serde_json::to_string(&Response::err(&format!("user sid: {e}"))).unwrap_or_default();
            println!("{line}");
            return 1;
        }
    };
    let timeout = Duration::from_secs(10);
    // `claim-owner` targets only the system service pipe; other ops try system first, then user.
    let res = if matches!(req, Request::ClaimOwner) {
        client::request(&pipe_name(Mode::System, &sid), &req, timeout)
    } else {
        match client::request(&pipe_name(Mode::System, &sid), &req, timeout) {
            Err(ClientError::NotListening) => {
                client::request(&pipe_name(Mode::User, &sid), &req, timeout)
            }
            other => other,
        }
    };
    match res {
        Ok(resp) => {
            let line = serde_json::to_string(&resp).unwrap_or_default();
            println!("{line}");
            if resp.ok { 0 } else { 1 }
        }
        Err(ClientError::NotListening) => {
            let line = serde_json::to_string(&Response::err("not listening")).unwrap_or_default();
            println!("{line}");
            2
        }
        Err(e) => {
            let line = serde_json::to_string(&Response::err(&e.to_string())).unwrap_or_default();
            println!("{line}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ctl_ops() {
        assert_eq!(parse_args(&["status".into()]), Ok(Request::Status));
        assert_eq!(parse_args(&["start".into()]), Ok(Request::Start));
        assert_eq!(parse_args(&["stop".into()]), Ok(Request::Stop));
        assert_eq!(parse_args(&["restart".into()]), Ok(Request::Restart));
        assert!(parse_args(&["bogus".into()]).is_err());
    }
}
