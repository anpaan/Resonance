//! Requests to LRCLIB. No error text contains a URL, because it would show the song.

use std::{io, time::Duration};

use ureq::{
    http::{header, Response, StatusCode},
    tls::{RootCerts, TlsConfig, TlsProvider},
    Agent, Body,
};

use crate::{Error, Result};

const SERVER: &str = "https://lrclib.net";
const TOTAL_TIMEOUT: Duration = Duration::from_secs(15);
/// After a 429 that does not say how long to wait.
const DEFAULT_WAIT: Duration = Duration::from_secs(60);
/// A search gives up to 20 records, each with the lyrics in several formats.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) trait Http: Send {
    /// The text of the answer, `None` for a 404.
    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Option<String>>;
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
            .timeout_global(Some(TOTAL_TIMEOUT))
            .user_agent(user_agent)
            .build();
        Self(config.into())
    }
}

impl Http for Https {
    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Option<String>> {
        let request = self
            .0
            .get(format!("{SERVER}{path}"))
            .query_pairs(query.iter().copied());
        read(request.call()?)
    }
}

fn read(mut response: Response<Body>) -> Result<Option<String>> {
    match response.status() {
        StatusCode::OK => {}
        StatusCode::NOT_FOUND => return Ok(None),
        StatusCode::TOO_MANY_REQUESTS => {
            let wait = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()?.trim().parse::<u32>().ok())
                .map_or(DEFAULT_WAIT, |s| Duration::from_secs(s.into()));
            return Err(Error::RateLimited(wait));
        }
        status => return Err(Error::Status(status.as_u16())),
    }
    let body = response.body_mut().with_config().limit(MAX_BYTES);
    let text = String::from_utf8(body.read_to_vec()?);
    text.map(Some).map_err(|_| Error::BadAnswer("not UTF-8"))
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        use ureq::Error as E;
        match error {
            E::StatusCode(status) => Self::Status(status),
            E::Timeout(_) => Self::Timeout,
            E::Io(e) if e.kind() == io::ErrorKind::TimedOut => Self::Timeout,
            E::Io(e) => Self::Offline(e.to_string()),
            E::NativeTls(e) => Self::Offline(format!("TLS: {e}")),
            E::HostNotFound => Self::Offline("host not found".into()),
            E::ConnectionFailed => Self::Offline("connection failed".into()),
            E::InvalidProxyUrl | E::ConnectProxyFailed(_) => {
                Self::Offline("the proxy does not work".into())
            }
            E::BodyExceedsLimit(_) => Self::BadAnswer("too large"),
            E::Decompress(..) => Self::BadAnswer("cannot be unpacked"),
            E::RequireHttpsOnly(_) => Self::BadAnswer("redirect without HTTPS"),
            // Some of the others quote the URL.
            _ => Self::BadAnswer("not a valid HTTP exchange"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, retry_after: Option<&str>, body: &[u8]) -> Result<Option<String>> {
        let mut response = Response::builder().status(status);
        if let Some(value) = retry_after {
            response = response.header(header::RETRY_AFTER, value);
        }
        read(response.body(Body::builder().data(body)).unwrap())
    }

    #[test]
    fn answers() {
        assert_eq!(answer(200, None, b"text").unwrap().unwrap(), "text");
        assert_eq!(answer(404, None, b"{}").unwrap(), None);
        assert!(matches!(answer(503, None, b""), Err(Error::Status(503))));
        assert!(matches!(
            answer(200, None, &[0xff]),
            Err(Error::BadAnswer(_))
        ));
    }

    #[test]
    fn wait_after_429() {
        for (header, seconds) in [(Some("7"), 7), (None, 60), (Some("soon"), 60)] {
            let result = answer(429, header, b"");
            assert!(
                matches!(result, Err(Error::RateLimited(w)) if w.as_secs() == seconds),
                "{result:?}"
            );
        }
    }

    #[test]
    fn timeout_and_offline_differ() {
        let timed_out = io::Error::from(io::ErrorKind::TimedOut);
        for error in [
            ureq::Error::Timeout(ureq::Timeout::Global),
            ureq::Error::Io(timed_out),
        ] {
            assert!(matches!(Error::from(error), Error::Timeout));
        }
        let refused = io::Error::from(io::ErrorKind::ConnectionRefused);
        for error in [ureq::Error::HostNotFound, ureq::Error::Io(refused)] {
            assert!(matches!(Error::from(error), Error::Offline(_)));
        }
    }

    #[test]
    fn no_url_in_the_error() {
        let error = Error::from(ureq::Error::RequireHttpsOnly("http://x/?secret".into()));
        assert!(!format!("{error} {error:?}").contains("secret"));
        let error = Error::from(ureq::Error::BadUri("http://x/?secret".into()));
        assert!(!format!("{error} {error:?}").contains("secret"));
    }
}
