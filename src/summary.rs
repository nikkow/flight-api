//! The flight in a few lines, for the window.

use crate::flight::Phase;
use crate::live::Live;
use crate::words::Words;

/// What the window says. Two equal summaries draw the same thing: the second one is not drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// The phase of the flight.
    pub status: String,
    pub flight_number: String,
    /// The route, or the main thing to know.
    pub title: String,
    pub detail: String,
    /// The part of the flight already done, in thousandths.
    pub done: Option<u16>,
    /// The aircraft, its altitude and its speed.
    pub aircraft: String,
}

impl Summary {
    /// Says something else than a flight.
    pub fn message(title: &str, detail: &str) -> Self {
        Self {
            title: title.to_owned(),
            detail: detail.to_owned(),
            ..Self::default()
        }
    }

    /// Sums up the current flight.
    pub fn of(live: &Live, words: &Words) -> Self {
        let Some(flight) = live.flight() else {
            return Self::message(words.ready, words.ready_detail);
        };
        let last = &flight.last;
        let elapsed = live.minutes_flown();
        let route = live.plan().filter(|plan| !plan.departure.is_empty() && !plan.destination.is_empty());
        let duration = elapsed.map(|minutes| (words.flown)(&spoken(minutes, words)));
        let (title, detail) = match (route, live.minutes()) {
            (Some(plan), Some(left)) => (format!("{} → {}", plan.departure, plan.destination), (words.arrival)(&spoken(left, words))),
            (Some(plan), None) => (format!("{} → {}", plan.departure, plan.destination), duration.unwrap_or_default()),
            (None, _) => (duration.unwrap_or_else(|| words.departing.to_owned()), words.no_plan.to_owned()),
        };
        let done = route.and(elapsed).zip(live.minutes());
        // Rounded: a steady flight changes nothing on screen, so nothing is drawn.
        let altitude = thousands((last.altitude_ft / 100.0).round().max(0.0) as u64 * 100, words);
        let speed = (last.ground_speed_kt / 5.0).round() as u64 * 5;
        let figures = format!("{altitude} ft   {speed} kt");
        Self {
            status: if last.paused { words.paused } else { named(flight.phase, words) }.to_owned(),
            flight_number: Some(&last.flight_number)
                .filter(|number| !number.is_empty())
                .map(|number| (words.flight_number)(number))
                .unwrap_or_default(),
            title,
            detail,
            done: done.map(|(flown, left)| (1_000.0 * flown / (flown + left).max(0.1)) as u16),
            aircraft: live.aircraft().map_or(figures.clone(), |aircraft| format!("{aircraft}   {figures}")),
        }
    }
}

/// The phase as the window writes it.
pub fn named(phase: Phase, words: &Words) -> &'static str {
    match phase {
        Phase::Gate => words.gate,
        Phase::Taxi => words.taxi,
        Phase::Climb => words.climb,
        Phase::Cruise => words.cruise,
        Phase::Descent => words.descent,
        Phase::Arrived => words.arrived,
        Phase::Interrupted => words.interrupted,
    }
}

/// A duration as it is read aloud.
pub fn spoken(minutes: f64, words: &Words) -> String {
    let minutes = minutes.round() as u64;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => (words.minutes)(&minutes.to_string()),
        (hours, minutes) => (words.hours)(hours, minutes),
    }
}

/// A number with its thousands apart.
pub fn thousands(number: u64, words: &Words) -> String {
    match (number / 1_000, number % 1_000) {
        (0, rest) => rest.to_string(),
        (thousands, rest) => format!("{thousands}{}{rest:03}", words.thousands),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Plan, Position, Waypoint};
    use crate::reading::Reading;
    use crate::reading::tests::parked;
    use crate::words::{ENGLISH, FRENCH, GERMAN};

    fn plan() -> Plan {
        let point = |ident: &str, latitude, longitude| Waypoint {
            ident: ident.to_owned(),
            position: Position { latitude, longitude },
        };
        Plan {
            departure: "LFPG".to_owned(),
            destination: "EGLL".to_owned(),
            cruise_ft: Some(30_000.0),
            route: vec![point("LFPG", 49.01, 2.55), point("EGLL", 51.48, -0.46)],
        }
    }

    fn climbing(plan: Option<&Plan>) -> Live {
        let mut live = Live::default();
        live.observe(0, Some(&parked()), plan);
        for now in 1..=600 {
            let reading = Reading {
                on_ground: now < 60,
                engine_running: true,
                altitude_ft: 12_340.0,
                ground_speed_kt: 301.0,
                vertical_speed_fpm: 1_500.0,
                ..parked()
            };
            live.observe(now, Some(&reading), plan);
        }
        live
    }

    #[test]
    fn sums_up_a_flight_with_a_plan() {
        let summary = Summary::of(&climbing(Some(&plan())), &FRENCH);
        assert_eq!((summary.status.as_str(), summary.title.as_str()), ("En montée", "LFPG → EGLL"));
        assert_eq!(summary.flight_number, "Vol 1252");
        assert!(summary.detail.starts_with("Arrivée dans "), "{}", summary.detail);
        assert_eq!(summary.aircraft, "Boeing 787-10   12\u{a0}300 ft   300 kt");
        assert!((100..500).contains(&summary.done.unwrap()), "{:?}", summary.done);
    }

    #[test]
    fn counts_the_time_flown_without_a_plan() {
        let summary = Summary::of(&climbing(None), &FRENCH);
        assert_eq!((summary.title.as_str(), summary.detail.as_str()), ("10 min de vol", "Sans plan de vol"));
        assert_eq!(summary.done, None);
    }

    #[test]
    fn waits_for_a_flight() {
        assert_eq!(Summary::of(&Live::default(), &FRENCH).title, "Prêt");
    }

    #[test]
    fn writes_numbers_as_they_are_read() {
        assert_eq!((spoken(26.4, &FRENCH), spoken(65.0, &FRENCH)), ("26 min".to_owned(), "1 h 05".to_owned()));
        assert_eq!(spoken(65.0, &GERMAN), "1 Std. 05 Min.");
        assert_eq!(thousands(400, &FRENCH), "400");
        let written = [&FRENCH, &ENGLISH, &GERMAN].map(|words| thousands(36_000, words));
        assert_eq!(written, ["36\u{a0}000", "36,000", "36.000"]);
    }
}
