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
pub mod settings;
pub mod tries;

use tokio::io::{AsyncRead, AsyncWrite};

pub use e2e::{e2e_accept, e2e_connect, quic_facts};
pub use hello::{hello_server, hello_server_gated, read_welcome, send_hello, send_hello_with, Accepted, Door, Greeted, Me};
pub use paired::Paired;
pub use tries::{Pass, Tries, TRY_LOCK, TRY_MAX, TRY_WINDOW};
pub use proof::{check, proof, Facts, Role};

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub type Pipe = Box<dyn Stream>;
