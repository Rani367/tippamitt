//! Reaches a planner server on this computer with the product's own client.
//!
//! That client speaks only to UNIX sockets. For a TCP port, a private socket passes the bytes on.

use contract::ModelError;
use engine::{Client, EngineKind, client::Timeouts};
use std::{
    net::{SocketAddr, ToSocketAddrs},
    path::PathBuf,
};
use tokio::{
    io,
    net::{TcpStream, UnixListener},
    task::JoinHandle,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Socket(PathBuf),
    Tcp(SocketAddr),
}

impl Address {
    /// `127.0.0.1:8080` or `localhost:8080`. Refuses to leave this computer.
    pub fn tcp(s: &str) -> Result<Self, String> {
        let s = s.trim_start_matches("http://").trim_end_matches('/');
        let all = s
            .to_socket_addrs()
            .map_err(|e| format!("{s} is not an address with a port: {e}"))?;
        // "localhost" has two addresses, and most engines listen only on the IPv4 one.
        all.filter(|a| a.ip().is_loopback())
            .min_by_key(SocketAddr::is_ipv6)
            .map(Self::Tcp)
            .ok_or_else(|| format!("{s} is not on this computer"))
    }
}

/// A client, and the relay it needs for TCP. Dropping it removes the relay.
pub struct Server {
    pub client: Client,
    relay: Option<(JoinHandle<()>, PathBuf)>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some((task, socket)) = self.relay.take() {
            task.abort();
            // Left behind it would only be an unused file in the temporary folder.
            let _ = std::fs::remove_file(socket);
        }
    }
}

impl Server {
    pub fn connect(address: Address, kind: EngineKind, model: &str, key: &str) -> io::Result<Self> {
        let (socket, relay) = match address {
            Address::Socket(path) => (path, None),
            Address::Tcp(to) => {
                let path = free_socket();
                let task = tokio::spawn(relay(UnixListener::bind(&path)?, to));
                (path.clone(), Some((task, path)))
            }
        };
        let client = Client::new(kind, socket, key.into(), model.into(), Timeouts::default());
        Ok(Self { client, relay })
    }

    /// Whether anything answers there.
    pub async fn is_up(&self) -> Result<u16, ModelError> {
        let answer = self.client.quick(hyper::Method::GET, "/v1/models").await?;
        Ok(answer.0)
    }
}

fn free_socket() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static LAST: AtomicU32 = AtomicU32::new(0);
    let n = LAST.fetch_add(1, Relaxed);
    let path = std::env::temp_dir().join(format!("evals-{}-{n}.sock", std::process::id()));
    // From an earlier process with the same number.
    let _ = std::fs::remove_file(&path);
    path
}

async fn relay(listener: UnixListener, to: SocketAddr) {
    while let Ok((mut near, _)) = listener.accept().await {
        tokio::spawn(async move {
            let Ok(mut far) = TcpStream::connect(to).await else {
                return;
            };
            let (mut near_in, mut near_out) = near.split();
            let (mut far_in, mut far_out) = far.split();
            // Whichever side ends first ends both. The harness hangs up to stop the engine.
            tokio::select! {
                _ = io::copy(&mut near_in, &mut far_out) => {}
                _ = io::copy(&mut far_in, &mut near_out) => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_is_reached() {
        assert!(Address::tcp("127.0.0.1:8080").is_ok());
        assert_eq!(
            Address::tcp("http://localhost:8080/"),
            Address::tcp("127.0.0.1:8080")
        );
        assert!(Address::tcp("192.0.2.1:80").is_err());
        assert!(Address::tcp("127.0.0.1").is_err(), "a port is needed");
    }
}
