//! Downloads. No error text contains a URL, because it would show what was downloaded.

use std::time::Duration;

use ureq::{
    http::{header, StatusCode},
    tls::{RootCerts, TlsConfig, TlsProvider},
    Agent, Body,
};

use crate::{Error, Result};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(crate) enum Response {
    /// The content still has the given ETag.
    NotModified,
    Content {
        text: String,
        etag: Option<String>,
    },
}

pub(crate) trait Http: Send {
    /// Downloads a text of at most `limit` bytes, or only if it no longer has the given ETag.
    fn get(&self, url: &str, etag: Option<&str>, limit: u64) -> Result<Response>;
}

pub(crate) struct Https(Agent);

impl Https {
    pub(crate) fn new(user_agent: &str) -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .http_status_as_error(false)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_global(Some(TOTAL_TIMEOUT))
            .user_agent(user_agent)
            .build();
        Self(config.into())
    }
}

impl Http for Https {
    fn get(&self, url: &str, etag: Option<&str>, limit: u64) -> Result<Response> {
        let mut request = self.0.get(url);
        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        let mut response = request.call()?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::NOT_MODIFIED => return Ok(Response::NotModified),
            StatusCode::NOT_FOUND => return Err(Error::NotFound),
            status => return Err(Error::Status(status.as_u16())),
        }
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let text = read(response.body_mut(), limit)?;
        Ok(Response::Content { text, etag })
    }
}

/// The limit counts after unpacking.
fn read(body: &mut Body, limit: u64) -> Result<String> {
    let bytes = body.with_config().limit(limit).read_to_vec()?;
    String::from_utf8(bytes).map_err(|_| Error::BadData("not UTF-8"))
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        use ureq::Error as E;
        match error {
            E::StatusCode(status) => Self::Status(status),
            E::BodyExceedsLimit(limit) => Self::TooLarge(limit),
            E::Io(e) => Self::Unreachable(e.to_string()),
            E::Timeout(timeout) => Self::Unreachable(format!("timeout ({timeout})")),
            E::NativeTls(e) => Self::Unreachable(format!("TLS: {e}")),
            E::HostNotFound => Self::Unreachable("host not found".into()),
            E::ConnectionFailed => Self::Unreachable("connection failed".into()),
            E::InvalidProxyUrl | E::ConnectProxyFailed(_) => {
                Self::Unreachable("the proxy does not work".into())
            }
            E::Decompress(..) => Self::BadData("cannot be unpacked"),
            E::RequireHttpsOnly(_) => Self::BadData("redirect without HTTPS"),
            // Some of the others quote the URL.
            _ => Self::BadData("not a valid HTTP exchange"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_can_be_as_large_as_the_limit() {
        let body = || Body::builder().data("12345");
        assert_eq!(read(&mut body(), 5).unwrap(), "12345");
        assert!(matches!(read(&mut body(), 4), Err(Error::TooLarge(4))));
    }

    #[test]
    fn a_body_must_be_utf8() {
        let mut body = Body::builder().data([0xff, 0xfe]);
        assert!(matches!(read(&mut body, 5), Err(Error::BadData(_))));
    }

    #[test]
    fn only_https_and_no_url_in_the_error() {
        let error = Https::new("test")
            .get("http://localhost/secret", None, 10)
            .unwrap_err();
        assert!(matches!(error, Error::BadData(_)), "{error}");
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn no_connection() {
        // Nothing listens on the port that was just free.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let error = Https::new("test")
            .get(&format!("https://127.0.0.1:{port}/secret"), None, 10)
            .unwrap_err();
        assert!(matches!(error, Error::Unreachable(_)), "{error}");
        assert!(!error.to_string().contains("secret"));
    }
}
