//! Device-to-device connections: end-to-end TLS over any byte stream, the key-trust proof
//! bound to the TLS handshake, the hello exchange and the list of paired devices.

pub mod dial;
pub mod e2e;
pub mod hello;
pub mod mux;
pub mod netq;
pub mod paired;
pub mod proof;
pub mod relay;
pub mod res;
pub mod settings;
pub mod tries;

use tokio::io::{AsyncRead, AsyncWrite};

pub use e2e::{e2e_accept, e2e_connect, quic_facts};
pub use hello::{hello_server, read_welcome, send_hello, send_hello_guest, send_hello_with, Accepted, Door, Greeted, LockStarted, Me, GUEST_CENTER};
pub use paired::Paired;
pub use tries::{Pass, Tries, TRY_LOCK, TRY_MAX, TRY_WINDOW};
pub use proof::{check, proof, Facts, Role};

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub type Pipe = Box<dyn Stream>;

/// The QUIC close code and reason A ends a device's direct connection with when its password
/// changes (device-password spec §5.3). 0 is a normal close and 1 a failed login on A's direct
/// connections; 3 is this one.
pub const CLOSE_PASSWORD: u32 = 3;
pub const PASSWORD_CHANGED: &str = "password changed";

/// Whether `e`, the failure of a read or write on a QUIC stream, is A closing the connection
/// because its password changed.
pub fn kicked_by_password(e: &std::io::Error) -> bool {
    let lost = match e.get_ref() {
        Some(i) => match (i.downcast_ref::<quinn::ReadError>(), i.downcast_ref::<quinn::WriteError>()) {
            (Some(quinn::ReadError::ConnectionLost(c)), _) | (_, Some(quinn::WriteError::ConnectionLost(c))) => c,
            _ => return false,
        },
        None => return false,
    };
    matches!(lost, quinn::ConnectionError::ApplicationClosed(c)
        if c.error_code == CLOSE_PASSWORD.into() || c.reason.as_ref() == PASSWORD_CHANGED.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed(code: u32, reason: &str) -> std::io::Error {
        let c = quinn::ApplicationClose { error_code: code.into(), reason: reason.as_bytes().to_vec().into() };
        quinn::ReadError::ConnectionLost(quinn::ConnectionError::ApplicationClosed(c)).into()
    }

    #[test]
    fn a_password_close_is_told_apart() {
        assert!(kicked_by_password(&closed(CLOSE_PASSWORD, PASSWORD_CHANGED)));
        assert!(kicked_by_password(&closed(CLOSE_PASSWORD, "")));
        let w: std::io::Error = quinn::WriteError::ConnectionLost(quinn::ConnectionError::ApplicationClosed(
            quinn::ApplicationClose { error_code: CLOSE_PASSWORD.into(), reason: Default::default() },
        ))
        .into();
        assert!(kicked_by_password(&w));
        assert!(!kicked_by_password(&closed(0, "bye")));
        assert!(!kicked_by_password(&std::io::Error::new(std::io::ErrorKind::ConnectionAborted, PASSWORD_CHANGED)));
        assert!(!kicked_by_password(&quinn::ReadError::ConnectionLost(quinn::ConnectionError::TimedOut).into()));
    }
}
