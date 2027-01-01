//! Answers the clients: one thread for each connection, one request for each.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::board::{Board, flight_event};
use super::pace::Pace;
use super::request::{Refusal, Request};

/// The port, unless the settings say otherwise.
pub const PORT: u16 = 47_800;
const MAX_CONNECTIONS: usize = 8;
/// An event at least this often, so that a client notices a dead connection.
const SIGN_OF_LIFE: Duration = Duration::from_secs(5);
const TIME_TO_READ: Duration = Duration::from_secs(10);

/// Who may read the flight, and how often it is sent to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    /// `None` lets anyone on the network read it.
    pub token: Option<String>,
    pub every: Duration,
}

// What the connections opened under the same access share.
struct Door {
    access: Access,
    is_closed: AtomicBool,
}

impl Door {
    fn new(access: Access) -> Arc<Self> {
        Arc::new(Self {
            access,
            is_closed: AtomicBool::new(false),
        })
    }

    fn close(&self) {
        self.is_closed.store(true, Ordering::Relaxed);
    }

    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Relaxed)
    }
}

/// Answers the clients from its start until it is dropped.
pub struct Server {
    port: u16,
    door: Arc<Mutex<Arc<Door>>>,
    is_over: Arc<AtomicBool>,
}

impl Server {
    /// Answers on `listener`, on a thread of its own.
    ///
    /// # Errors
    /// When `listener` has no address.
    pub fn start(listener: TcpListener, board: &Arc<Board>, access: Access) -> io::Result<Self> {
        let server = Self {
            port: listener.local_addr()?.port(),
            door: Arc::new(Mutex::new(Door::new(access))),
            is_over: Arc::default(),
        };
        let (board, door, is_over) = (Arc::clone(board), Arc::clone(&server.door), Arc::clone(&server.is_over));
        thread::spawn(move || serve(&listener, &board, &door, &is_over));
        Ok(server)
    }

    /// Changes who may read the flight. Those already connected have to come back.
    pub fn admit(&self, access: Access) {
        let mut door = lock(&self.door);
        if door.access != access {
            door.close();
            *door = Door::new(access);
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        lock(&self.door).close();
        // Wakes the thread that waits for a client, which then lets the port go.
        let _ = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_secs(1));
    }
}

fn lock(door: &Mutex<Arc<Door>>) -> MutexGuard<'_, Arc<Door>> {
    door.lock().unwrap_or_else(PoisonError::into_inner)
}

fn serve(listener: &TcpListener, board: &Arc<Board>, door: &Mutex<Arc<Door>>, is_over: &AtomicBool) {
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if is_over.load(Ordering::Relaxed) {
            return;
        }
        let Ok(mut stream) = stream else {
            // Out of handles, most likely: leave time for some to close.
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        let _ = stream.set_write_timeout(Some(TIME_TO_READ));
        let place = Place::take(&open);
        if open.load(Ordering::Relaxed) > MAX_CONNECTIONS {
            let _ = refuse(&mut stream, "503 Service Unavailable", "too_many_clients");
            continue;
        }
        let (board, door) = (Arc::clone(board), Arc::clone(&lock(door)));
        let answering = thread::Builder::new().stack_size(256 * 1024).spawn(move || {
            let _place = place;
            // The client went away: nothing left to do.
            let _ = answer(&mut stream, &board, &door);
        });
        // No thread to be had: the connection closes, the client tries again.
        drop(answering);
    }
}

// One of the connections allowed, given back when dropped.
struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(open: &Arc<AtomicUsize>) -> Self {
        open.fetch_add(1, Ordering::Relaxed);
        Self(Arc::clone(open))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn answer(stream: &mut TcpStream, board: &Board, door: &Door) -> io::Result<()> {
    let request = match Request::read(stream) {
        Ok(request) => request,
        Err(Refusal::Silent) => return Ok(()),
        Err(Refusal::TooLong) => return refuse(stream, "431 Request Header Fields Too Large", "too_long"),
        Err(Refusal::Malformed) => return refuse(stream, "400 Bad Request", "bad_request"),
    };
    // Before the path: a stranger learns nothing of what exists.
    match &door.access.token {
        Some(token) if !request.token.as_ref().is_some_and(|given| is_same(given.as_bytes(), token.as_bytes())) => {
            return refuse(stream, "401 Unauthorized\r\nWWW-Authenticate: Bearer", "bad_token");
        }
        None if !request.is_local() => return refuse(stream, "403 Forbidden", "bad_host"),
        _ => {}
    }
    let known = ["/v1/flight", "/v1/flight/track", "/v1/events"].contains(&request.path.as_str());
    if known && request.method != "GET" {
        return refuse(stream, "405 Method Not Allowed\r\nAllow: GET", "bad_method");
    }
    match request.path.as_str() {
        "/v1/flight" => send(stream, "200 OK", &json!({ "flight": board.flight() })),
        "/v1/flight/track" => match board.track() {
            Value::Null => refuse(stream, "404 Not Found", "no_flight"),
            track => send(stream, "200 OK", &track),
        },
        "/v1/events" => stream_events(stream, board, door),
        _ => refuse(stream, "404 Not Found", "not_found"),
    }
}

fn stream_events(stream: &mut TcpStream, board: &Board, door: &Door) -> io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
    stream.write_all(head.as_bytes())?;
    let (first, events) = board.listen();
    stream.write_all(first.as_bytes())?;
    let mut pace = Pace::new(door.access.every);
    loop {
        let news = match events.recv_timeout(SIGN_OF_LIFE) {
            Ok(event) => pace.take(event, Instant::now()),
            Err(RecvTimeoutError::Timeout) => Some(flight_event(&board.flight())),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        if door.is_closed() {
            return Ok(());
        }
        if let Some(news) = news {
            stream.write_all(news.as_bytes())?;
        }
    }
}

fn refuse(stream: &mut TcpStream, status: &str, reason: &str) -> io::Result<()> {
    send(stream, status, &json!({ "error": reason }))
}

fn send(stream: &mut TcpStream, status: &str, body: &Value) -> io::Result<()> {
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all((head + &body).as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    // Closing with bytes left unread would make the client lose the answer.
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    let deadline = Instant::now() + Duration::from_millis(400);
    let mut rest = [0; 1024];
    while Instant::now() < deadline && matches!(stream.read(&mut rest), Ok(count) if count > 0) {}
    Ok(())
}

// Takes as long whatever differs, so that the token cannot be guessed byte by byte.
fn is_same(given: &[u8], expected: &[u8]) -> bool {
    given.len() == expected.len() && given.iter().zip(expected).fold(0, |differences, (a, b)| differences | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::SocketAddr;

    use super::*;
    use crate::live::Live;
    use crate::reading::tests::parked;
    use crate::track::Change;

    const TOKEN: &str = "0123456789abcdef";

    struct Running {
        server: Server,
        address: SocketAddr,
        board: Arc<Board>,
    }

    impl Running {
        fn new() -> Self {
            Self::with(access(Some(TOKEN)))
        }

        fn with(access: Access) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let board = Arc::new(Board::default());
            let server = Server::start(listener, &board, access).unwrap();
            Self { server, address, board }
        }

        fn fly(&self) {
            let mut live = Live::default();
            let change = live.observe(0, Some(&parked()), None);
            self.board.publish(&live, change);
        }

        fn send(&self, request: &str) -> TcpStream {
            let mut stream = TcpStream::connect(self.address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            stream
        }

        fn ask(&self, request: &str) -> (String, String) {
            let mut answer = String::new();
            self.send(request).read_to_string(&mut answer).unwrap();
            let (head, body) = answer.split_once("\r\n\r\n").unwrap();
            (head.lines().next().unwrap()[9..12].to_owned(), body.to_owned())
        }

        fn get(&self, path: &str) -> (String, String) {
            self.ask(&get(path))
        }
    }

    fn access(token: Option<&str>) -> Access {
        Access {
            token: token.map(str::to_owned),
            every: Duration::from_secs(1),
        }
    }

    fn get(path: &str) -> String {
        format!("GET {path} HTTP/1.1\r\nHost: pc\r\nAuthorization: Bearer {TOKEN}\r\n\r\n")
    }

    fn answer(status: &str, body: &str) -> (String, String) {
        (status.to_owned(), body.to_owned())
    }

    #[test]
    fn gives_the_flight() {
        let server = Running::new();
        assert_eq!(server.get("/v1/flight"), answer("200", "{\"flight\":null}"));
        assert_eq!(server.get("/v1/flight/track"), answer("404", "{\"error\":\"no_flight\"}"));
        server.fly();
        let (status, body) = server.get("/v1/flight");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!((status.as_str(), &body["flight"]["phase"]), ("200", &json!("gate")));
        assert_eq!(server.get("/v1/flight/track").0, "200");
    }

    #[test]
    fn refuses_a_stranger_whatever_is_asked() {
        let server = Running::new();
        for token in ["", "Authorization: Bearer 0123456789abcdeX\r\n", "Authorization: Bearer 0123\r\n"] {
            for path in ["/v1/flight", "/v1/events", "/nothing", "/v1/flight?token=0123456789abcdef"] {
                let refused = server.ask(&format!("GET {path} HTTP/1.1\r\n{token}\r\n"));
                assert_eq!(refused, answer("401", "{\"error\":\"bad_token\"}"));
            }
        }
    }

    #[test]
    fn lets_the_local_network_in_without_a_token() {
        let server = Running::with(access(None));
        let status = |host: &str| server.ask(&format!("GET /v1/flight HTTP/1.1\r\nHost: {host}\r\n\r\n")).0;
        assert_eq!(status("192.168.1.50:47800"), "200");
        // A token kept from before does no harm.
        assert_eq!(server.get("/v1/flight").0, "200");
        assert_eq!(status("example.com:47800"), "403");
    }

    #[test]
    fn sends_away_those_connected_when_the_access_changes() {
        let server = Running::new();
        let mut events = server.send(&get("/v1/events"));
        server.server.admit(access(Some("another-token")));
        assert_eq!(server.get("/v1/flight").0, "401");
        // Ends, instead of waiting for more: within a sign of life.
        events.read_to_string(&mut String::new()).unwrap();
    }

    #[test]
    fn lets_the_port_go_when_dropped() {
        let Running { server, address, .. } = Running::new();
        drop(server);
        let deadline = Instant::now() + Duration::from_secs(5);
        while TcpListener::bind(address).is_err() {
            assert!(Instant::now() < deadline, "still taken");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn says_what_is_wrong() {
        let server = Running::new();
        assert_eq!(server.get("/v2/flight").0, "404");
        assert_eq!(server.ask(&get("/v1/flight").replace("GET", "POST")).0, "405");
        assert_eq!(server.ask("nonsense\r\n\r\n").0, "400");
        assert_eq!(server.ask(&format!("GET / HTTP/1.1\r\nX: {}", "x".repeat(20_000))).0, "431");
    }

    #[test]
    fn streams_the_events() {
        let server = Running::new();
        let mut lines = BufReader::new(server.send(&get("/v1/events"))).lines().map(Result::unwrap);
        let mut next = |wanted: &str| lines.by_ref().find(|line| line.starts_with(wanted)).unwrap();
        assert_eq!(next("HTTP"), "HTTP/1.1 200 OK");
        assert_eq!(next("data"), "data: {\"flight\":null}");
        assert_eq!(next("data"), "data: {\"ready\":false,\"reason\":\"messages_off\"}");
        server.fly();
        assert!(next("data").contains("\"phase\":\"gate\""));
        assert!(next("data").contains("\"track\":[]"));
        server.board.publish(&Live::default(), Change::None);
        assert_eq!(next("data"), "data: {\"flight\":null}");
        // Nothing new: the sign of life.
        assert_eq!(next("data"), "data: {\"flight\":null}");
    }

    #[test]
    fn keeps_answering_when_all_places_were_taken() {
        let server = Running::new();
        let silent: Vec<_> = (0..MAX_CONNECTIONS).map(|_| server.send("GET /")).collect();
        assert_eq!(server.get("/v1/flight").0, "503");
        drop(silent);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(server.get("/v1/flight").0, "200");
    }
}
