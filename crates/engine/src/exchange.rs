//! One HTTP/1.1 request on one connection.
//!
//! hyper only notices that a response was dropped when the server sends more. A stalled server would keep the
//! connection, and an engine would keep generating. Owning the connection makes a drop close it at once.

use bytes::Bytes;
use http_body_util::Full;
use hyper::{
    Request, Response,
    body::Incoming,
    client::conn::http1,
    rt::{Read, Write},
};
use tokio::task::JoinSet;

/// A response and the task that drives its connection. Dropping it closes the connection.
pub struct Exchange {
    pub response: Response<Incoming>,
    _connection: JoinSet<()>,
}

impl Exchange {
    pub async fn start(
        stream: impl Read + Write + Unpin + Send + 'static,
        request: Request<Full<Bytes>>,
    ) -> hyper::Result<Self> {
        let (mut sender, connection) = http1::handshake(stream).await?;
        let mut driver = JoinSet::new();
        driver.spawn(async move {
            // A failure also reaches the request side, which reports it.
            let _ = connection.await;
        });
        Ok(Self {
            response: sender.send_request(request).await?,
            _connection: driver,
        })
    }
}
