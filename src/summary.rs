//! The flight in a few lines, for the window.

use crate::flight::Phase;
use crate::live::Live;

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
    pub fn of(live: &Live) -> Self {
        let Some(flight) = live.flight() else {
            return Self::message("Prêt", "Le vol apparaîtra dès qu'il commence.");
        };
        let last = &flight.last;
        let elapsed = live.minutes_flown();
        let route = live.plan().filter(|plan| !plan.departure.is_empty() && !plan.destination.is_empty());
        let duration = elapsed.map(|minutes| format!("{} de vol", spoken(minutes)));
        let (title, detail) = match (route, live.minutes()) {
            (Some(plan), Some(left)) => (format!("{} → {}", plan.departure, plan.destination), format!("Arrivée dans {}", spoken(left))),
            (Some(plan), None) => (format!("{} → {}", plan.departure, plan.destination), duration.unwrap_or_default()),
            (None, _) => (duration.unwrap_or_else(|| "Au départ".to_owned()), "Sans plan de vol".to_owned()),
        };
        let done = route.and(elapsed).zip(live.minutes());
        // Rounded: a steady flight changes nothing on screen, so nothing is drawn.
        let altitude = thousands((last.altitude_ft / 100.0).round().max(0.0) as u64 * 100);
        let speed = (last.ground_speed_kt / 5.0).round() as u64 * 5;
        let figures = format!("{altitude} ft   {speed} kt");
        Self {
            status: if last.paused { "En pause" } else { named(flight.phase) }.to_owned(),
            flight_number: Some(&last.flight_number)
                .filter(|number| !number.is_empty())
                .map(|number| format!("Vol {number}"))
                .unwrap_or_default(),
            title,
            detail,
            done: done.map(|(flown, left)| (1_000.0 * flown / (flown + left).max(0.1)) as u16),
            aircraft: live.aircraft().map_or(figures.clone(), |aircraft| format!("{aircraft}   {figures}")),
        }
    }
}

/// The phase as the window writes it.
pub fn named(phase: Phase) -> &'static str {
    match phase {
        Phase::Gate => "Au parking",
        Phase::Taxi => "Au roulage",
        Phase::Climb => "En montée",
        Phase::Cruise => "En croisière",
        Phase::Descent => "En descente",
        Phase::Arrived => "Arrivé",
        Phase::Interrupted => "Vol interrompu",
    }
}

/// A duration as it is read aloud.
pub fn spoken(minutes: f64) -> String {
    let minutes = minutes.round() as u64;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes:02}"),
    }
}

/// A number with its thousands apart.
pub fn thousands(number: u64) -> String {
    match (number / 1_000, number % 1_000) {
        (0, rest) => rest.to_string(),
        (thousands, rest) => format!("{thousands}\u{a0}{rest:03}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Plan, Position, Waypoint};
    use crate::reading::Reading;
    use crate::reading::tests::parked;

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
        let summary = Summary::of(&climbing(Some(&plan())));
        assert_eq!((summary.status.as_str(), summary.title.as_str()), ("En montée", "LFPG → EGLL"));
        assert_eq!(summary.flight_number, "Vol 1252");
        assert!(summary.detail.starts_with("Arrivée dans "), "{}", summary.detail);
        assert_eq!(summary.aircraft, "Boeing 787-10   12\u{a0}300 ft   300 kt");
        assert!((100..500).contains(&summary.done.unwrap()), "{:?}", summary.done);
    }

    #[test]
    fn counts_the_time_flown_without_a_plan() {
        let summary = Summary::of(&climbing(None));
        assert_eq!((summary.title.as_str(), summary.detail.as_str()), ("10 min de vol", "Sans plan de vol"));
        assert_eq!(summary.done, None);
    }

    #[test]
    fn waits_for_a_flight() {
        assert_eq!(Summary::of(&Live::default()).title, "Prêt");
    }

    #[test]
    fn writes_numbers_as_they_are_read() {
        assert_eq!((spoken(26.4), spoken(65.0)), ("26 min".to_owned(), "1 h 05".to_owned()));
        assert_eq!((thousands(400), thousands(36_000)), ("400".to_owned(), "36\u{a0}000".to_owned()));
    }
}
