//! What the window shows with the details, to compare with the cockpit. The record keeps every raw value.

use crate::derived::DERIVED;
use crate::live::Live;
use crate::summary::{named, spoken, thousands};
use crate::values::VALUES;
use crate::words::Words;

/// How many lines a column has.
pub const LINES: usize = 17;

/// A line of the details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Heading(&'static str),
    /// A name, and its value when the simulator gives it.
    Value(&'static str, Option<String>),
    Space,
}

/// The texts of [`VALUES`] then [`DERIVED`], found by the name of their column.
struct Texts<'a>(&'a [String], &'static Words);

impl Texts<'_> {
    fn text(&self, name: &str) -> Option<String> {
        let names = VALUES.iter().map(|value| value.name).chain(DERIVED);
        let (_, text) = names.zip(self.0).find(|(column, _)| *column == name)?;
        Some(text.clone()).filter(|text| !text.is_empty())
    }

    fn number(&self, name: &str) -> Option<f64> {
        self.text(name)?.parse().ok()
    }

    fn is_on(&self, name: &str) -> bool {
        self.number(name).is_some_and(|number| number != 0.0)
    }

    /// The number called `name` with its unit.
    fn measure(&self, name: &str, unit: &str) -> Option<String> {
        self.number(name).map(|number| format!("{} {unit}", signed(number, self.1)))
    }

    /// The time left called `name`, in seconds. FSUIPC gives zero when it has none.
    fn wait(&self, name: &str) -> Option<String> {
        self.number(name).filter(|&seconds| seconds > 0.0).map(|seconds| spoken(seconds / 60.0, self.1))
    }

    fn engines(&self) -> String {
        let running: Vec<&str> = [("engine_1", "1"), ("engine_2", "2"), ("engine_3", "3"), ("engine_4", "4")]
            .into_iter()
            .filter_map(|(name, number)| self.is_on(name).then_some(number))
            .collect();
        match running.as_slice() {
            [] => self.1.engines_off.to_owned(),
            [one] => (self.1.engines_on)(one),
            [first @ .., last] => (self.1.engines_on)(&format!("{} {} {last}", first.join(", "), self.1.and)),
        }
    }

    fn state(&self) -> &'static str {
        if self.is_on("main_menu") {
            self.1.in_main_menu
        } else if self.is_on("not_ready") {
            self.1.is_loading
        } else if self.is_on("in_menu") {
            self.1.in_menu
        } else if self.is_on("pause") {
            self.1.is_paused
        } else {
            self.1.is_running
        }
    }

    fn plan_state(&self) -> Option<String> {
        let found = self.text("plan_file_found")?;
        let state = if found != "yes" {
            self.1.plan_missing
        } else if self.text("plan_departure").is_none() {
            self.1.plan_unreadable
        } else {
            self.1.plan_read
        };
        Some(state.to_owned())
    }
}

/// The two columns of details: the aircraft, then the flight. `shown` holds [`VALUES`] then [`DERIVED`].
pub fn columns(file: &str, shown: &[String], live: &Live, words: &'static Words) -> [Vec<Line>; 2] {
    use Line::{Heading, Space, Value};
    let texts = Texts(shown, words);
    let position = texts.number("latitude").zip(texts.number("longitude"));
    let ground = match (texts.is_on("on_ground"), texts.is_on("parking_brake")) {
        (true, true) => words.on_ground_braked,
        (true, false) => words.on_ground,
        (false, _) => words.in_the_air,
    };
    let route = texts.text("plan_departure").zip(texts.text("plan_destination"));
    let next = texts.text("next_waypoint").map(|point| match texts.wait("next_waypoint_ete_s") {
        Some(wait) => (words.point_in)(&point, &wait),
        None => point,
    });
    let aircraft = vec![
        Heading(words.aircraft),
        Value(words.name, texts.text("title")),
        Value(words.code, texts.text("model")),
        Value(words.engines, Some(texts.engines())),
        Value(words.situation, Some(ground.to_owned())),
        Space,
        Heading(words.movement),
        Value(words.altitude, texts.measure("altitude_ft", "ft")),
        Value(words.ground_speed, texts.measure("ground_speed_kt", "kt")),
        Value(words.vertical_speed, texts.measure("vertical_speed_fpm", "ft/min")),
        Value(words.true_heading, texts.number("heading_deg").map(|heading| format!("{heading:.0}°"))),
        Value(words.position, position.map(|(latitude, longitude)| format!("{latitude:.4}, {longitude:.4}"))),
        Space,
        Heading(words.simulator),
        Value(words.state, Some(texts.state().to_owned())),
        Value(words.sim_rate, texts.text("sim_rate").map(|rate| format!("× {rate}"))),
        Value(words.local_time, texts.text("sim_local_time")),
    ];
    let flight = vec![
        Heading(words.flight),
        Value(words.phase, live.flight().map(|flight| named(flight.phase, words).to_owned())),
        Value(words.number, texts.text("flight_number")),
        Value(words.airline, texts.text("airline")),
        Value(words.distance_left, texts.measure("distance_left_nm", "NM")),
        Value(words.time_left, texts.number("minutes_left").map(|minutes| spoken(minutes, words))),
        Value(words.by_fsuipc, texts.wait("ete_s")),
        Value(words.next_point, next),
        Space,
        Heading(words.flight_plan),
        Value(words.route, route.map(|(from, to)| format!("{from} → {to}"))),
        Value(words.planned_cruise, texts.measure("plan_cruise_ft", "ft")),
        Value(words.file, texts.text("plan_file")),
        Value(words.reading, texts.plan_state()),
        Space,
        Heading(words.record_heading),
        Value(words.file, Some(file.to_owned())),
    ];
    [aircraft, flight]
}

fn signed(number: f64, words: &Words) -> String {
    let rounded = number.round() as i64;
    let sign = if rounded < 0 { "-" } else { "" };
    format!("{sign}{}", thousands(rounded.unsigned_abs(), words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::FRENCH;

    fn shown(given: &[(&str, &str)]) -> Vec<String> {
        let names = VALUES.iter().map(|value| value.name).chain(DERIVED);
        names
            .map(|name| given.iter().find(|(column, _)| *column == name).map_or("", |(_, text)| text).to_owned())
            .collect()
    }

    fn value(given: &[(&str, &str)], name: &str) -> Option<String> {
        let lines = columns("vol.csv", &shown(given), &Live::default(), &FRENCH).concat();
        let found = lines.into_iter().find_map(|line| match line {
            Line::Value(label, value) if label == name => Some(value),
            _ => None,
        });
        found.unwrap_or_else(|| panic!("no line called {name}"))
    }

    #[test]
    fn writes_values_with_their_unit() {
        let given = [
            ("altitude_ft", "35987"),
            ("vertical_speed_fpm", "-1520"),
            ("heading_deg", "309.6"),
            ("ete_s", "1560"),
        ];
        assert_eq!(value(&given, "Altitude").unwrap(), "35\u{a0}987 ft");
        assert_eq!(value(&given, "Vitesse verticale").unwrap(), "-1\u{a0}520 ft/min");
        assert_eq!(value(&given, "Cap vrai").unwrap(), "310°");
        assert_eq!(value(&given, "Selon FSUIPC").unwrap(), "26 min");
        assert_eq!(value(&[("ete_s", "0")], "Selon FSUIPC"), None);
    }

    #[test]
    fn says_flags_in_words() {
        assert_eq!(value(&[], "Moteurs").unwrap(), "à l'arrêt");
        assert_eq!(value(&[("engine_1", "1"), ("engine_2", "1")], "Moteurs").unwrap(), "1 et 2 en marche");
        assert_eq!(
            value(&[("on_ground", "1"), ("parking_brake", "32767")], "Situation").unwrap(),
            "au sol, frein serré"
        );
        assert_eq!(value(&[("pause", "1")], "État").unwrap(), "en pause");
        assert_eq!(
            value(&[("next_waypoint", "KOLIV"), ("next_waypoint_ete_s", "240")], "Prochain point").unwrap(),
            "KOLIV dans 4 min"
        );
    }

    #[test]
    fn tells_why_a_plan_is_missing() {
        assert_eq!(value(&[], "Lecture"), None);
        assert_eq!(value(&[("plan_file_found", "no")], "Lecture").unwrap(), "fichier introuvable");
        assert_eq!(value(&[("plan_file_found", "yes")], "Lecture").unwrap(), "fichier illisible");
        assert_eq!(value(&[("plan_file_found", "yes"), ("plan_departure", "LFPG")], "Lecture").unwrap(), "réussie");
    }

    // The window has as many places in each column.
    #[test]
    fn has_two_equal_columns() {
        let [left, right] = columns("vol.csv", &shown(&[]), &Live::default(), &FRENCH);
        assert_eq!((left.len(), right.len()), (LINES, LINES));
    }
}
