//! What the simulator says at one moment, in usual units.

use crate::plan::Position;
use crate::values::Sample;

/// The aircraft and its flight at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// An aircraft is loaded somewhere: false in the menus and while a flight loads.
    pub in_simulator: bool,
    pub position: Position,
    pub altitude_ft: f64,
    pub ground_speed_kt: f64,
    pub vertical_speed_fpm: f64,
    /// True, not magnetic.
    pub heading_deg: f64,
    pub on_ground: bool,
    pub parking_brake: bool,
    pub engine_running: bool,
    pub paused: bool,
    /// How many times faster than real life the simulator runs.
    pub rate: f64,
    /// The livery's name.
    pub aircraft: String,
    /// The type code, sometimes wrapped in other text.
    pub model: String,
    pub airline: String,
    pub flight_number: String,
    /// The simulator's own time left, 0 when it has none.
    pub ete_s: f64,
    pub next_waypoint: String,
}

impl Reading {
    /// Builds a reading from the values called as in [`crate::values::VALUES`].
    pub fn new(number: impl Fn(&str) -> f64, text: impl Fn(&str) -> String) -> Self {
        let position = Position {
            latitude: number("latitude"),
            longitude: number("longitude"),
        };
        // In the menus the aircraft is parked at 0°, 0°, sometimes with the menu's own flag off.
        let somewhere = position.latitude.abs() > 0.1 || position.longitude.abs() > 0.1;
        Self {
            in_simulator: somewhere && number("main_menu") == 0.0 && number("not_ready") == 0.0,
            position,
            altitude_ft: number("altitude_ft"),
            ground_speed_kt: number("ground_speed_kt"),
            vertical_speed_fpm: number("vertical_speed_fpm"),
            heading_deg: number("heading_deg"),
            on_ground: number("on_ground") != 0.0,
            parking_brake: number("parking_brake") != 0.0,
            engine_running: ["engine_1", "engine_2", "engine_3", "engine_4"].into_iter().any(|engine| number(engine) != 0.0),
            paused: number("pause") != 0.0,
            // A pause reads as nearly 0x.
            rate: Some(number("sim_rate")).filter(|&rate| rate >= 0.25).unwrap_or(1.0),
            aircraft: text("title"),
            model: text("model"),
            airline: text("airline"),
            flight_number: text("flight_number"),
            ete_s: number("ete_s"),
            next_waypoint: text("next_waypoint"),
        }
    }
}

impl From<&Sample> for Reading {
    fn from(sample: &Sample) -> Self {
        Self::new(|name| sample.number(name), |name| sample.text(name))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An airliner parked in Paris, engines off.
    pub fn parked() -> Reading {
        Reading {
            in_simulator: true,
            position: Position {
                latitude: 49.0,
                longitude: 2.5,
            },
            altitude_ft: 360.0,
            ground_speed_kt: 0.0,
            vertical_speed_fpm: 0.0,
            heading_deg: 90.0,
            on_ground: true,
            parking_brake: true,
            engine_running: false,
            paused: false,
            rate: 1.0,
            aircraft: "Boeing 787-10 Air France".to_owned(),
            model: "B78X".to_owned(),
            airline: "AIRFRANCE".to_owned(),
            flight_number: "1252".to_owned(),
            ete_s: 0.0,
            next_waypoint: String::new(),
        }
    }

    fn reading(values: &[(&str, f64)]) -> Reading {
        let number = |name: &str| values.iter().find(|(known, _)| *known == name).map_or(0.0, |(_, value)| *value);
        Reading::new(number, str::to_owned)
    }

    #[test]
    fn tells_a_loaded_aircraft_from_the_menus() {
        assert!(!reading(&[]).in_simulator);
        assert!(!reading(&[("latitude", 0.000_408), ("longitude", 0.013_975)]).in_simulator);
        assert!(reading(&[("latitude", 49.0)]).in_simulator);
        assert!(!reading(&[("latitude", 49.0), ("main_menu", 1.0)]).in_simulator);
        assert!(!reading(&[("latitude", 49.0), ("not_ready", 255.0)]).in_simulator);
    }

    #[test]
    fn reads_flags_whatever_their_value() {
        let odd = reading(&[("pause", 16.0), ("sim_rate", 0.003_906_25), ("parking_brake", 32_767.0), ("engine_3", 1.0)]);
        assert!(odd.paused && odd.parking_brake && odd.engine_running && !odd.on_ground);
        assert_eq!(odd.rate, 1.0);
        assert_eq!(reading(&[("sim_rate", 4.0)]).rate, 4.0);
    }
}
