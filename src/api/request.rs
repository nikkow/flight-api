//! Reads the head of an HTTP request, from anyone on the network.

use std::io::{self, Read};
use std::net::TcpStream;
use std::time::{Duration, Instant};

const MAX_HEAD: usize = 8 * 1024;
const MAX_HEADERS: usize = 64;
const TIME_TO_ASK: Duration = Duration::from_secs(5);

/// What is asked, and the token shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// Without what follows a `?`.
    pub path: String,
    pub token: Option<String>,
}

/// Why there is no request to answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Gone, or too slow: nobody to answer.
    Silent,
    TooLong,
    Malformed,
}

impl Request {
    /// Reads a request within 5 seconds in all, however slowly it comes.
    ///
    /// # Errors
    /// When there is none, or not one worth reading.
    pub fn read(stream: &mut TcpStream) -> Result<Self, Refusal> {
        let deadline = Instant::now() + TIME_TO_ASK;
        let mut head = Vec::with_capacity(1024);
        let mut buffer = [0; 1024];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
                return Err(Refusal::Silent);
            }
            match stream.read(&mut buffer) {
                Ok(0) => return Err(Refusal::Silent),
                Ok(count) => head.extend_from_slice(&buffer[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(Refusal::Silent),
            }
            if let Some(request) = Self::parse(&head)? {
                return Ok(request);
            }
            if head.len() > MAX_HEAD {
                return Err(Refusal::TooLong);
            }
        }
    }

    /// The request in `head`, or `None` when its end is still to come.
    ///
    /// # Errors
    /// When it is not HTTP.
    pub fn parse(head: &[u8]) -> Result<Option<Self>, Refusal> {
        let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
        let mut parsed = httparse::Request::new(&mut headers);
        match parsed.parse(head) {
            Ok(httparse::Status::Complete(_)) => {}
            Ok(httparse::Status::Partial) => return Ok(None),
            Err(httparse::Error::TooManyHeaders) => return Err(Refusal::TooLong),
            Err(_) => return Err(Refusal::Malformed),
        }
        let token = parsed
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case("authorization"))
            .and_then(|header| std::str::from_utf8(header.value).ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token.trim().to_owned());
        let path = parsed.path.unwrap_or_default();
        Ok(Some(Self {
            method: parsed.method.unwrap_or_default().to_owned(),
            path: path.split('?').next().unwrap_or_default().to_owned(),
            token,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_request() {
        let request = Request::parse(b"GET /v1/flight?x=1 HTTP/1.1\r\nHost: pc\r\nauthorization: bearer abc\r\n\r\n")
            .unwrap()
            .unwrap();
        assert_eq!((request.method.as_str(), request.path.as_str()), ("GET", "/v1/flight"));
        assert_eq!(request.token.as_deref(), Some("abc"));
    }

    #[test]
    fn waits_for_the_end() {
        assert_eq!(Request::parse(b"GET / HTTP/1.1\r\nHost: pc\r\n"), Ok(None));
        assert_eq!(Request::parse(b""), Ok(None));
    }

    #[test]
    fn takes_only_a_bearer_token() {
        let token = |header: &str| {
            let head = format!("GET / HTTP/1.1\r\n{header}\r\n\r\n");
            Request::parse(head.as_bytes()).unwrap().unwrap().token
        };
        assert_eq!(token("Authorization: Basic abc"), None);
        assert_eq!(token("Authorization: abc"), None);
        assert_eq!(token("X-Token: abc"), None);
    }

    #[test]
    fn refuses_what_is_not_http() {
        assert_eq!(Request::parse(b"\x16\x03\x01\x02\x00"), Err(Refusal::Malformed));
        let many = "a: b\r\n".repeat(MAX_HEADERS + 1);
        assert_eq!(Request::parse(format!("GET / HTTP/1.1\r\n{many}\r\n").as_bytes()), Err(Refusal::TooLong));
    }
}
