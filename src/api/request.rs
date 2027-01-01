//! Reads an HTTP request, from anyone on the network.

use std::io::{self, Read};
use std::net::{Ipv4Addr, TcpStream};
use std::time::{Duration, Instant};

const MAX_HEAD: usize = 8 * 1024;
const MAX_HEADERS: usize = 64;
const TIME_TO_ASK: Duration = Duration::from_secs(5);
const TIME_TO_SEND: Duration = Duration::from_secs(10);

/// What is asked, and the token shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// Without what follows a `?`.
    pub path: String,
    pub token: Option<String>,
    /// The name or address the client called, without the port.
    pub host: String,
    /// The bytes announced after the head, when they are.
    pub length: Option<usize>,
    /// Whether the client waits for a word before it sends them.
    pub waits: bool,
    /// Those that came with the head.
    start: Vec<u8>,
}

/// Why what follows the head is not there.
#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    Cut,
    TooSlow,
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
            let count = read_before(stream, &mut buffer, deadline).map_err(|_| Refusal::Silent)?;
            head.extend_from_slice(&buffer[..count]);
            if let Some(request) = Self::parse(&head)? {
                return Ok(request);
            }
            if head.len() > MAX_HEAD {
                return Err(Refusal::TooLong);
            }
        }
    }

    /// Reads the `length` bytes that follow the head, within 10 seconds in all.
    ///
    /// # Errors
    /// When they do not all come.
    pub fn body(self, stream: &mut TcpStream, length: usize) -> Result<Vec<u8>, Missing> {
        let deadline = Instant::now() + TIME_TO_SEND;
        let mut body = self.start;
        let mut came = body.len().min(length);
        body.resize(length, 0);
        while came < length {
            came += read_before(stream, &mut body[came..], deadline)?;
        }
        Ok(body)
    }

    /// The request in `head`, or `None` when its end is still to come.
    ///
    /// # Errors
    /// When it is not HTTP.
    pub fn parse(head: &[u8]) -> Result<Option<Self>, Refusal> {
        let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
        let mut parsed = httparse::Request::new(&mut headers);
        let end = match parsed.parse(head) {
            Ok(httparse::Status::Complete(end)) => end,
            Ok(httparse::Status::Partial) => return Ok(None),
            Err(httparse::Error::TooManyHeaders) => return Err(Refusal::TooLong),
            Err(_) => return Err(Refusal::Malformed),
        };
        let header = |name: &str| {
            let found = parsed.headers.iter().find(|header| header.name.eq_ignore_ascii_case(name))?;
            std::str::from_utf8(found.value).ok()
        };
        let token = header("authorization")
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token.trim().to_owned());
        let host = header("host").map(|host| without_port(host.trim()).to_owned()).unwrap_or_default();
        let length = header("content-length").map(|length| length.trim().parse().map_err(|_| Refusal::Malformed));
        let path = parsed.path.unwrap_or_default();
        Ok(Some(Self {
            method: parsed.method.unwrap_or_default().to_owned(),
            path: path.split('?').next().unwrap_or_default().to_owned(),
            token,
            host,
            length: length.transpose()?,
            waits: header("expect").is_some_and(|expected| expected.trim().eq_ignore_ascii_case("100-continue")),
            start: head[end..].to_vec(),
        }))
    }

    /// Whether the client called an address or a name of the local network.
    ///
    /// A web page can make its own public name lead here, and would then read the answers.
    pub fn is_local(&self) -> bool {
        const LOCAL: [&str; 5] = [".local", ".lan", ".home", ".internal", ".home.arpa"];
        let host = self.host.to_ascii_lowercase();
        !host.contains('.') || host.parse::<Ipv4Addr>().is_ok() || LOCAL.iter().any(|end| host.ends_with(end))
    }
}

// Reads what has come, once there is something: never nothing.
fn read_before(stream: &mut TcpStream, buffer: &mut [u8], deadline: Instant) -> Result<usize, Missing> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return Err(Missing::TooSlow);
        }
        match stream.read(buffer) {
            Ok(0) => return Err(Missing::Cut),
            Ok(count) => return Ok(count),
            Err(error) => match error.kind() {
                io::ErrorKind::Interrupted => {}
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => return Err(Missing::TooSlow),
                _ => return Err(Missing::Cut),
            },
        }
    }
}

fn without_port(host: &str) -> &str {
    host.rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit()))
        .map_or(host, |(name, _)| name)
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
    fn knows_what_follows_the_head() {
        let request = Request::parse(b"POST / HTTP/1.1\r\nContent-Length: 5\r\nExpect: 100-continue\r\n\r\nabc")
            .unwrap()
            .unwrap();
        assert_eq!((request.length, request.waits, request.start.as_slice()), (Some(5), true, b"abc".as_slice()));
        assert_eq!(Request::parse(b"POST / HTTP/1.1\r\n\r\n").unwrap().unwrap().length, None);
        let absurd = b"POST / HTTP/1.1\r\nContent-Length: -5\r\n\r\n";
        assert_eq!(Request::parse(absurd), Err(Refusal::Malformed));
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
    fn tells_the_local_network_from_a_public_name() {
        let is_local = |host: &str| {
            let head = format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n");
            Request::parse(head.as_bytes()).unwrap().unwrap().is_local()
        };
        for host in ["192.168.1.50:47800", "192.168.1.50", "pc:47800", "PC.local", "localhost:47800", "pc.home.arpa"] {
            assert!(is_local(host), "{host}");
        }
        for host in ["example.com:47800", "192.168.1.50.example.com", "local.example.com"] {
            assert!(!is_local(host), "{host}");
        }
    }

    #[test]
    fn refuses_what_is_not_http() {
        assert_eq!(Request::parse(b"\x16\x03\x01\x02\x00"), Err(Refusal::Malformed));
        let many = "a: b\r\n".repeat(MAX_HEADERS + 1);
        assert_eq!(Request::parse(format!("GET / HTTP/1.1\r\n{many}\r\n").as_bytes()), Err(Refusal::TooLong));
    }
}
