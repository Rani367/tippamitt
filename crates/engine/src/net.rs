//! The only code in the app that can reach the internet: HTTPS GET to a short list of hosts, without credentials.

use crate::exchange::Exchange;
use bytes::Bytes;
use contract::BoxFuture;
use http_body_util::Full;
use hyper::{
    Request, Uri,
    header::{ACCEPT_ENCODING, HOST, RANGE, USER_AGENT},
};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::connect::HttpConnector;
use std::time::Duration;
use tower_service::Service;

const HUB: &str = "huggingface.co";
/// Hugging Face serves file contents from changing hosts under this domain.
const HUB_STORAGE: &str = ".hf.co";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    #[error("the address is malformed")]
    Malformed,
    #[error("only HTTPS downloads are allowed")]
    NotHttps,
    #[error("downloads from {0} are not allowed")]
    HostNotAllowed(String),
}

/// Check an address before anything is sent to it. Applies to the first address and to every redirect.
pub fn check_url(url: &str) -> Result<Uri, UrlError> {
    let uri: Uri = url.parse().map_err(|_| UrlError::Malformed)?;
    if uri.scheme_str() != Some("https") {
        return Err(UrlError::NotHttps);
    }
    let authority = uri.authority().ok_or(UrlError::Malformed)?;
    if authority.as_str().contains('@') {
        return Err(UrlError::Malformed);
    }
    let host = authority.host().to_ascii_lowercase();
    let listed = host == HUB
        || host
            .strip_suffix(HUB_STORAGE)
            .is_some_and(|sub| !sub.is_empty());
    if !listed || !matches!(authority.port_u16(), None | Some(443)) {
        return Err(UrlError::HostNotAllowed(authority.host().to_owned()));
    }
    Ok(uri)
}

/// Resolve a `Location` header against the address that sent it, then check the result.
pub fn check_redirect(from: &Uri, location: &str) -> Result<Uri, UrlError> {
    if location.starts_with("//") {
        check_url(&format!("https:{location}"))
    } else if location.starts_with('/') {
        check_url(&format!(
            "https://{}{location}",
            from.authority().ok_or(UrlError::Malformed)?
        ))
    } else {
        check_url(location)
    }
}

/// Sends one GET and follows nothing. Replaced in tests by a transport that talks to a local fake.
pub trait Transport: Send + Sync {
    /// Ask for the bytes from `offset` to the end.
    fn get(&self, uri: Uri, offset: u64) -> BoxFuture<'_, Result<Exchange, String>>;
}

pub fn range_request(uri: &Uri, offset: u64) -> Result<Request<Full<Bytes>>, hyper::http::Error> {
    let request = Request::get(uri.path_and_query().map_or("/", |p| p.as_str()))
        .header(HOST, uri.host().unwrap_or_default())
        .header(USER_AGENT, "model-downloader")
        .header(ACCEPT_ENCODING, "identity");
    if offset > 0 {
        request.header(RANGE, format!("bytes={offset}-"))
    } else {
        request
    }
    .body(Full::default())
}

/// Certificates are checked against the bundled Mozilla roots, so the keychain is never opened.
pub struct Https(HttpsConnector<HttpConnector>);

impl Https {
    pub fn new() -> Result<Self, rustls::Error> {
        let mut tcp = HttpConnector::new();
        tcp.enforce_http(false);
        tcp.set_connect_timeout(Some(CONNECT_TIMEOUT));
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        Ok(Self(
            HttpsConnectorBuilder::new()
                .with_provider_and_webpki_roots(provider)?
                .https_only()
                .enable_http1()
                .wrap_connector(tcp),
        ))
    }
}

impl Transport for Https {
    fn get(&self, uri: Uri, offset: u64) -> BoxFuture<'_, Result<Exchange, String>> {
        Box::pin(async move {
            let request = range_request(&uri, offset).map_err(|e| e.to_string())?;
            let stream = self.0.clone().call(uri).await.map_err(|e| e.to_string())?;
            Exchange::start(stream, request)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_to_listed_hosts_passes() {
        for ok in [
            "https://huggingface.co/a/b",
            "https://us.aws.cdn.hf.co/x?Signature=1",
            "https://HuggingFace.co:443/a",
        ] {
            assert!(check_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://huggingface.co/a",
            "https://huggingface.co.evil.example/a",
            "https://evilhf.co/a",
            "https://.hf.co/a",
            "https://hf.co.evil.example/a",
            "https://huggingface.co@evil.example/a",
            "https://user:pw@huggingface.co/a",
            "https://huggingface.co:8443/a",
            "https://127.0.0.1/a",
            "ftp://huggingface.co/a",
            "/relative",
        ] {
            assert!(check_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn redirects_are_resolved_then_checked() {
        let from = check_url("https://huggingface.co/a/resolve/x/config.json").unwrap();
        assert_eq!(
            check_redirect(&from, "/api/cache/1").unwrap(),
            "https://huggingface.co/api/cache/1"
        );
        assert!(check_redirect(&from, "https://us.aws.cdn.hf.co/x").is_ok());
        assert_eq!(
            check_redirect(&from, "//evil.example/x"),
            Err(UrlError::HostNotAllowed("evil.example".into()))
        );
        assert_eq!(
            check_redirect(&from, "http://huggingface.co/x"),
            Err(UrlError::NotHttps)
        );
    }
}
