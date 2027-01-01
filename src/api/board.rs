//! What the clients are told: the last state, and the events since.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use crate::live::{Live, point_json};
use crate::track::Change;
use crate::voice::{self, Refusal};

/// Events a client may be late by before it is dropped: it then reconnects and gets everything.
const MAX_LATE: usize = 32;

/// Shared between the thread that follows the flight and those that answer.
pub struct Board(Mutex<State>);

struct State {
    flight: Value,
    track: Value,
    /// Whether a voice message would be played.
    ready: Value,
    listeners: Vec<SyncSender<Event>>,
}

/// News of the flight, ready to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The whole flight. Its phase is `null` outside a flight.
    Flight { text: String, phase: Value },
    /// A change of the path.
    Path(String),
    /// News of the voice messages.
    Voice(String),
}

impl Event {
    /// What is sent of it.
    pub fn text(&self) -> &str {
        match self {
            Self::Flight { text, .. } | Self::Path(text) | Self::Voice(text) => text,
        }
    }
}

impl Default for Board {
    fn default() -> Self {
        Self(Mutex::new(State {
            flight: Value::Null,
            track: Value::Null,
            ready: voice::ready(Some(Refusal::Off)),
            listeners: Vec::new(),
        }))
    }
}

impl Board {
    /// Tells the clients about `live`, whose track has just changed by `change`.
    pub fn publish(&self, live: &Live, change: Change) {
        let mut state = self.state();
        let flight = live.flight_json();
        // Outside a flight, the sign of life is left to each connection.
        if !flight.is_null() || !state.flight.is_null() {
            state.tell(Event::Flight {
                text: flight_event(&flight),
                phase: flight["phase"].clone(),
            });
        }
        state.flight = flight;
        match change {
            _ if state.flight.is_null() => state.track = Value::Null,
            Change::None => {}
            Change::Point(point) => {
                let event = json!({ "id": state.flight["id"], "point": point_json(point) });
                state.tell(Event::Path(event_text("point", &event)));
                state.track = live.track_json();
            }
            Change::Whole => {
                state.track = live.track_json();
                let event = event_text("track", &state.track);
                state.tell(Event::Path(event));
            }
        }
    }

    /// The current flight, `null` outside a flight.
    pub fn flight(&self) -> Value {
        self.state().flight.clone()
    }

    pub fn has_flight(&self) -> bool {
        !self.state().flight.is_null()
    }

    /// Tells the clients whether a voice message would be played, when it changes.
    pub fn tell_ready(&self, ready: Value) {
        let mut state = self.state();
        if state.ready != ready {
            state.tell(Event::Voice(event_text("messages", &ready)));
            state.ready = ready;
        }
    }

    /// Tells the clients how a voice message ended.
    pub fn tell_end(&self, end: &Value) {
        self.state().tell(Event::Voice(event_text("message", end)));
    }

    /// The path flown and what is left, `null` outside a flight.
    pub fn track(&self) -> Value {
        self.state().track.clone()
    }

    /// The events that tell the whole state, then each new one as it comes.
    pub fn listen(&self) -> (String, Receiver<Event>) {
        let mut state = self.state();
        let mut first = flight_event(&state.flight);
        if !state.track.is_null() {
            first.push_str(&event_text("track", &state.track));
        }
        first.push_str(&event_text("messages", &state.ready));
        let (sender, receiver) = sync_channel(MAX_LATE);
        state.listeners.push(sender);
        (first, receiver)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn tell(&mut self, event: Event) {
        self.listeners.retain(|listener| listener.try_send(event.clone()).is_ok());
    }
}

/// The `flight` event, also sent as a sign of life.
pub fn flight_event(flight: &Value) -> String {
    event_text("flight", &json!({ "flight": flight }))
}

// JSON on one line, as the format wants.
fn event_text(name: &str, data: &Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::tests::parked;

    #[test]
    fn tells_the_whole_state_then_the_changes() {
        let board = Board::default();
        let mut live = Live::default();
        let (first, events) = board.listen();
        let off = "event: messages\ndata: {\"ready\":false,\"reason\":\"messages_off\"}\n\n";
        assert_eq!(first, format!("event: flight\ndata: {{\"flight\":null}}\n\n{off}"));

        let mut reading = parked();
        let change = live.observe(0, Some(&reading), None);
        board.publish(&live, change);
        let names = |events: &Receiver<Event>| -> Vec<String> { events.try_iter().map(|event| event.text().lines().next().unwrap().to_owned()).collect() };
        assert_eq!(names(&events), ["event: flight", "event: track"]);

        reading.ground_speed_kt = 20.0;
        for now in 1..=4 {
            let change = live.observe(now, Some(&reading), None);
            board.publish(&live, change);
        }
        assert_eq!(names(&events).last().unwrap(), "event: point");
        let (first, _) = board.listen();
        assert!(first.contains("\"track\":[[49.0,2.5]]"), "{first}");
    }

    #[test]
    fn says_once_that_the_flight_is_over() {
        let board = Board::default();
        let mut live = Live::default();
        let change = live.observe(0, Some(&parked()), None);
        board.publish(&live, change);
        for now in 1..400 {
            let change = live.observe(now, None, None);
            board.publish(&live, change);
            if board.flight().is_null() {
                break;
            }
        }
        assert_eq!((board.flight(), board.track()), (Value::Null, Value::Null));
        let (_, events) = board.listen();
        board.publish(&live, Change::None);
        assert_eq!(events.try_iter().count(), 0);
    }

    #[test]
    fn drops_a_client_that_does_not_read() {
        let board = Board::default();
        let mut live = Live::default();
        let (_, events) = board.listen();
        for now in 0..100 {
            let change = live.observe(now, Some(&parked()), None);
            board.publish(&live, change);
        }
        assert_eq!(events.iter().count(), MAX_LATE);
    }
}
