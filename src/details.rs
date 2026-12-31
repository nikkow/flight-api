//! What the window shows under "Détails", to compare with the cockpit. The record keeps every raw value.

use crate::derived::DERIVED;
use crate::live::Live;
use crate::summary::{named, spoken, thousands};
use crate::values::VALUES;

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
struct Texts<'a>(&'a [String]);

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
        self.number(name).map(|number| format!("{} {unit}", signed(number)))
    }

    /// The time left called `name`, in seconds. FSUIPC gives zero when it has none.
    fn wait(&self, name: &str) -> Option<String> {
        self.number(name).filter(|&seconds| seconds > 0.0).map(|seconds| spoken(seconds / 60.0))
    }

    fn engines(&self) -> String {
        let running: Vec<&str> = [("engine_1", "1"), ("engine_2", "2"), ("engine_3", "3"), ("engine_4", "4")]
            .into_iter()
            .filter_map(|(name, number)| self.is_on(name).then_some(number))
            .collect();
        match running.as_slice() {
            [] => "à l'arrêt".to_owned(),
            [one] => format!("{one} en marche"),
            [first @ .., last] => format!("{} et {last} en marche", first.join(", ")),
        }
    }

    fn state(&self) -> &'static str {
        if self.is_on("main_menu") {
            "menu principal"
        } else if self.is_on("not_ready") {
            "chargement"
        } else if self.is_on("in_menu") {
            "dans un menu"
        } else if self.is_on("pause") {
            "en pause"
        } else {
            "en marche"
        }
    }

    fn plan_state(&self) -> Option<String> {
        let found = self.text("plan_file_found")?;
        let state = if found != "yes" {
            "fichier introuvable"
        } else if self.text("plan_departure").is_none() {
            "fichier illisible"
        } else {
            "réussie"
        };
        Some(state.to_owned())
    }
}

/// The two columns of details: the aircraft, then the flight. `shown` holds [`VALUES`] then [`DERIVED`].
pub fn columns(file: &str, shown: &[String], live: &Live) -> [Vec<Line>; 2] {
    use Line::{Heading, Space, Value};
    let texts = Texts(shown);
    let position = texts.number("latitude").zip(texts.number("longitude"));
    let ground = match (texts.is_on("on_ground"), texts.is_on("parking_brake")) {
        (true, true) => "au sol, frein serré",
        (true, false) => "au sol, frein desserré",
        (false, _) => "en l'air",
    };
    let route = texts.text("plan_departure").zip(texts.text("plan_destination"));
    let next = texts.text("next_waypoint").map(|point| match texts.wait("next_waypoint_ete_s") {
        Some(wait) => format!("{point} dans {wait}"),
        None => point,
    });
    let aircraft = vec![
        Heading("Avion"),
        Value("Nom", texts.text("title")),
        Value("Code", texts.text("model")),
        Value("Moteurs", Some(texts.engines())),
        Value("Situation", Some(ground.to_owned())),
        Space,
        Heading("Mouvement"),
        Value("Altitude", texts.measure("altitude_ft", "ft")),
        Value("Vitesse sol", texts.measure("ground_speed_kt", "kt")),
        Value("Vitesse verticale", texts.measure("vertical_speed_fpm", "ft/min")),
        Value("Cap vrai", texts.number("heading_deg").map(|heading| format!("{heading:.0}°"))),
        Value("Position", position.map(|(latitude, longitude)| format!("{latitude:.4}, {longitude:.4}"))),
        Space,
        Heading("Simulateur"),
        Value("État", Some(texts.state().to_owned())),
        Value("Vitesse du temps", texts.text("sim_rate").map(|rate| format!("× {rate}"))),
        Value("Heure locale", texts.text("sim_local_time")),
    ];
    let flight = vec![
        Heading("Vol"),
        Value("Phase", live.flight().map(|flight| named(flight.phase).to_lowercase())),
        Value("Numéro", texts.text("flight_number")),
        Value("Compagnie", texts.text("airline")),
        Value("Distance restante", texts.measure("distance_left_nm", "NM")),
        Value("Temps restant", texts.number("minutes_left").map(spoken)),
        Value("Selon FSUIPC", texts.wait("ete_s")),
        Value("Prochain point", next),
        Space,
        Heading("Plan de vol"),
        Value("Trajet", route.map(|(from, to)| format!("{from} → {to}"))),
        Value("Croisière prévue", texts.measure("plan_cruise_ft", "ft")),
        Value("Fichier", texts.text("plan_file")),
        Value("Lecture", texts.plan_state()),
        Space,
        Heading("Enregistrement"),
        Value("Fichier", Some(file.to_owned())),
    ];
    [aircraft, flight]
}

fn signed(number: f64) -> String {
    let rounded = number.round() as i64;
    let sign = if rounded < 0 { "-" } else { "" };
    format!("{sign}{}", thousands(rounded.unsigned_abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(given: &[(&str, &str)]) -> Vec<String> {
        let names = VALUES.iter().map(|value| value.name).chain(DERIVED);
        names
            .map(|name| given.iter().find(|(column, _)| *column == name).map_or("", |(_, text)| text).to_owned())
            .collect()
    }

    fn value(given: &[(&str, &str)], name: &str) -> Option<String> {
        let lines = columns("vol.csv", &shown(given), &Live::default()).concat();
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
        let [left, right] = columns("vol.csv", &shown(&[]), &Live::default());
        assert_eq!((left.len(), right.len()), (LINES, LINES));
    }
}
