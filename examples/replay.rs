//! Serves a recorded flight as if it were flown now, to write a client without the simulator.
//!
//! Audio messages are taken, and last as long as they would, but are not heard.
//!
//! `cargo run --example replay -- vol.csv [speed] [port]`, with the token in `FLIGHTDECK_TOKEN`.

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, io, process, thread};

use flightdeck_link::api::board::Board;
use flightdeck_link::api::server::{Access, PORT, Server};
use flightdeck_link::live::Live;
use flightdeck_link::plan::{Plan, Position, Waypoint};
use flightdeck_link::reading::Reading;
use flightdeck_link::voice::chime::Chime;
use flightdeck_link::voice::sound::Sound;
use flightdeck_link::voice::{Choices, Output, Player, Voice};

struct Mute;

impl Player for Mute {
    fn has(&self, _: Option<&Output>) -> bool {
        true
    }

    fn play(&self, sound: &Sound, _: Option<&Output>, stop: &AtomicBool, started: &mut dyn FnMut()) -> io::Result<()> {
        println!("Message of {:.1} s, chime included", sound.length().as_secs_f32());
        started();
        let end = Instant::now() + sound.length();
        while Instant::now() < end && !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let (Some(file), Ok(token)) = (arguments.first(), env::var("FLIGHTDECK_TOKEN")) else {
        eprintln!("FLIGHTDECK_TOKEN=... replay <vol.csv> [speed] [port]");
        process::exit(2);
    };
    let speed: f64 = arguments.get(1).map_or(1.0, |speed| speed.parse().expect("a speed"));
    let port: u16 = arguments.get(2).map_or(PORT, |port| port.parse().expect("a port"));
    let text = fs::read_to_string(file).expect("a record");
    let listener = TcpListener::bind(("0.0.0.0", port)).expect("a free port");
    println!("Listening on port {port}");

    let board = Arc::new(Board::default());
    let access = Access {
        token: Some(token),
        every: Duration::from_secs(1),
    };
    let voice = Voice::new(Arc::clone(&board), Box::new(Mute), Box::new(|| {}));
    voice.follow(Choices {
        is_on: true,
        chime: Chime::Double,
        output: None,
        volume: 100,
    });
    let _server = Server::start(listener, &board, &voice, access).expect("an address");

    let mut lines = text.lines();
    let columns = split(lines.next().expect("the names of the columns"));
    let start = SystemTime::now().duration_since(UNIX_EPOCH).expect("a clock").as_secs();
    let mut live = Live::default();
    let mut plan = None;
    // One line per second. The end of the record is the end of the link to the simulator.
    let ends = std::iter::repeat_n("", 400);
    for (now, line) in (start..).zip(lines.chain(ends)) {
        let texts = split(line);
        let values: HashMap<&str, &str> = columns.iter().map(String::as_str).zip(texts.iter().map(String::as_str)).collect();
        let text = |name: &str| (*values.get(name).unwrap_or(&"")).to_owned();
        plan = route(&text("plan_route")).map(|route| planned(&text, route)).or(plan);
        let reading = (text("status") == "ok").then(|| Reading::new(|name| text(name).parse().unwrap_or(0.0), text));
        let before = live.flight().map(|flight| flight.phase);
        let change = live.observe(now, reading.as_ref(), plan.as_ref());
        board.publish(&live, change);
        voice.refresh();
        let phase = live.flight().map(|flight| flight.phase);
        if phase != before {
            println!("+{:>5} s  {}", now - start, phase.map_or("no flight", |phase| phase.name()));
        }
        thread::sleep(Duration::from_secs_f64(1.0 / speed));
    }
}

fn planned(text: &impl Fn(&str) -> String, route: Vec<Waypoint>) -> Plan {
    Plan {
        departure: text("plan_departure"),
        destination: text("plan_destination"),
        cruise_ft: text("plan_cruise_ft").parse().ok(),
        route,
    }
}

// The points as the record writes them: `ident latitude longitude;…`.
fn route(text: &str) -> Option<Vec<Waypoint>> {
    text.split(';')
        .map(|point| {
            let mut parts = point.rsplitn(3, ' ');
            let longitude = parts.next()?.parse().ok()?;
            let latitude = parts.next()?.parse().ok()?;
            let ident = parts.next()?.to_owned();
            Some(Waypoint {
                ident,
                position: Position { latitude, longitude },
            })
        })
        .collect()
}

fn split(line: &str) -> Vec<String> {
    let mut texts = vec![String::new()];
    let mut quoted = false;
    for character in line.chars() {
        match character {
            '"' => quoted = !quoted,
            ',' if !quoted => texts.push(String::new()),
            _ => texts.last_mut().expect("one text at least").push(character),
        }
    }
    texts
}
