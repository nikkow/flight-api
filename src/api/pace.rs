//! Holds the events of a connection back, so that they come no more often than wanted.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::board::Event;

/// What is waiting to be sent on a connection.
pub struct Pace {
    every: Duration,
    sent_at: Option<Instant>,
    phase: Value,
    flight: String,
    path: String,
}

impl Pace {
    /// Sends the flight at most once per `every`.
    pub fn new(every: Duration) -> Self {
        Self {
            every,
            sent_at: None,
            phase: Value::Null,
            flight: String::new(),
            path: String::new(),
        }
    }

    /// Takes in `event`, and gives what is to be sent at `now`, if it is time.
    ///
    /// A voice message does not wait for the flight. Of the flight, only the last state is kept. Of its path, nothing is lost. A new phase never waits.
    pub fn take(&mut self, event: Event, now: Instant) -> Option<String> {
        let is_urgent = match event {
            Event::Flight { text, phase } => {
                self.flight = text;
                std::mem::replace(&mut self.phase, phase) != self.phase
            }
            Event::Path(text) => {
                self.path.push_str(&text);
                false
            }
            Event::Voice(text) => return Some(text),
        };
        let is_time = self.every <= TICK || self.sent_at.is_none_or(|sent_at| now.duration_since(sent_at) + TICK / 2 >= self.every);
        if !is_urgent && !is_time {
            return None;
        }
        if !self.flight.is_empty() {
            self.sent_at = Some(now);
        }
        Some(std::mem::take(&mut self.flight) + &std::mem::take(&mut self.path))
    }
}

/// How often the simulator is read: nothing can come faster.
const TICK: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use super::*;

    fn flight(text: &str, phase: &str) -> Event {
        Event::Flight {
            text: text.to_owned(),
            phase: phase.into(),
        }
    }

    // What is sent by a flight told every second, a little early or late.
    fn sent(every: u64, events: impl IntoIterator<Item = (u64, Event)>) -> Vec<(u64, String)> {
        let start = Instant::now();
        let mut pace = Pace::new(Duration::from_secs(every));
        events
            .into_iter()
            .filter_map(|(second, event)| {
                let now = start + Duration::from_millis(second * 1_000 + second % 3 * 20);
                Some((second, pace.take(event, now)?))
            })
            .collect()
    }

    #[test]
    fn sends_everything_at_once_by_default() {
        let events = [(0, flight("a", "taxi")), (0, Event::Path("p".to_owned())), (1, flight("b", "taxi"))];
        let texts: Vec<_> = sent(1, events).into_iter().map(|(_, text)| text).collect();
        assert_eq!(texts, ["a", "p", "b"]);
    }

    #[test]
    fn sends_the_last_state_and_the_whole_path_when_it_is_time() {
        let events = (0..=10).flat_map(|second| [(second, flight(&format!("[{second}]"), "climb")), (second, Event::Path(second.to_string()))]);
        let sent = sent(5, events);
        assert_eq!(sent, [(0, "[0]".to_owned()), (5, "[5]01234".to_owned()), (10, "[10]56789".to_owned())]);
    }

    #[test]
    fn never_holds_a_new_phase_back() {
        let events = [(0, flight("a", "taxi")), (1, flight("b", "taxi")), (2, flight("c", "climb"))];
        assert_eq!(sent(10, events), [(0, "a".to_owned()), (2, "c".to_owned())]);
    }

    #[test]
    fn never_holds_a_voice_message_back() {
        let events = [(0, flight("a", "taxi")), (1, flight("b", "taxi")), (2, Event::Voice("v".to_owned()))];
        assert_eq!(sent(10, events), [(0, "a".to_owned()), (2, "v".to_owned())]);
    }
}
