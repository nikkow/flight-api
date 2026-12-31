//! What is worked out from the values read: the plan's airports, the distance and time left.

use crate::clock::Utc;
use crate::estimate::{self, Aircraft};
use crate::plan::PlanFile;
use crate::values::Sample;

/// Column names in the record, and what the window calls them. The route is only recorded.
pub const DERIVED: [(&str, &str); 7] = [
    ("plan_departure", "Départ (plan)"),
    ("plan_destination", "Destination (plan)"),
    ("plan_waypoints", "Points du plan"),
    ("plan_cruise_ft", "Croisière prévue (ft)"),
    ("plan_saved", "Plan enregistré (UTC)"),
    ("distance_left_nm", "Distance restante (NM)"),
    ("minutes_left", "Temps restant calculé (min)"),
];

/// Follows the flight from one sample to the next.
#[derive(Default)]
pub struct Follower {
    plan: PlanFile,
    flown: bool,
}

/// What a sample adds: a text for each of [`DERIVED`], empty when unknown.
pub struct Derived {
    pub shown: [String; DERIVED.len()],
    /// `ident latitude longitude` for each point, `;` between them. Only when the plan has just changed.
    pub route: String,
}

impl Follower {
    /// Works out what `sample` adds to the ones before.
    pub fn follow(&mut self, sample: &Sample) -> Derived {
        let changed = self.plan.follow(&sample.plan_path());
        let plan = self.plan.plan();
        let on_ground = sample.number("on_ground") != 0.0;
        // In the menus the aircraft is parked at 0°, 0°.
        let in_flight = sample.number("main_menu") == 0.0 && (sample.number("latitude").abs() > 0.1 || sample.number("longitude").abs() > 0.1);
        self.flown = in_flight && (self.flown || !on_ground);

        let aircraft = Aircraft {
            altitude_ft: sample.number("altitude_ft"),
            ground_speed_kt: sample.number("ground_speed_kt"),
            vertical_speed_fpm: sample.number("vertical_speed_fpm"),
            on_ground,
        };
        let distance = if !in_flight || (on_ground && self.flown) {
            None
        } else {
            // Before take-off, the simulator has no time left to give: the whole route is.
            let whole = plan.filter(|_| on_ground).map(|plan| plan.length_nm()).filter(|&length| length > 0.0);
            estimate::distance_left_nm(sample.number("ete_s"), aircraft.ground_speed_kt).or(whole)
        };
        // Real minutes: at 4x, the flight ends four times sooner. A pause reads as nearly 0x.
        let rate = Some(sample.number("sim_rate")).filter(|&rate| rate >= 0.25).unwrap_or(1.0);
        let minutes = distance.map(|distance| estimate::minutes_left(aircraft, distance, plan.and_then(|plan| plan.cruise_ft)) / rate);

        let number = |value: Option<f64>| value.map(|value| format!("{value:.0}")).unwrap_or_default();
        Derived {
            shown: [
                plan.map(|plan| plan.departure.clone()).unwrap_or_default(),
                plan.map(|plan| plan.destination.clone()).unwrap_or_default(),
                plan.map(|plan| plan.route.len().to_string()).unwrap_or_default(),
                number(plan.and_then(|plan| plan.cruise_ft)),
                self.plan.saved().map(|saved| Utc::from(saved).iso()).unwrap_or_default(),
                number(distance),
                number(minutes),
            ],
            route: plan.filter(|_| changed).map(|plan| route(&plan.route)).unwrap_or_default(),
        }
    }
}

fn route(points: &[crate::plan::Waypoint]) -> String {
    let points: Vec<String> = points
        .iter()
        .map(|point| format!("{} {:.5} {:.5}", point.ident, point.position.latitude, point.position.longitude))
        .collect();
    points.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::VALUES;

    // Numbers as FSUIPC stores them, every other value empty.
    fn sample(numbers: &[(&str, i64)]) -> Sample {
        Sample(
            VALUES
                .iter()
                .map(|value| {
                    let raw = numbers.iter().find(|(name, _)| *name == value.name).map_or(0, |(_, raw)| *raw);
                    let mut bytes = raw.to_le_bytes().to_vec();
                    bytes.resize(value.range().len, 0);
                    bytes
                })
                .collect(),
        )
    }

    const PARIS: (&str, i64) = ("latitude", 23_388_000_000_000_000);
    const KNOTS_420: (&str, i64) = ("ground_speed_kt", 14_160_273);
    const FEET_36000: (&str, i64) = ("altitude_ft", 47_127_000_000_000);

    fn left(follower: &mut Follower, numbers: &[(&str, i64)]) -> [String; 2] {
        let [.., distance, minutes] = follower.follow(&sample(numbers)).shown;
        [distance, minutes]
    }

    #[test]
    fn divides_the_time_left_by_the_simulation_rate() {
        let cruise = |rate| [PARIS, KNOTS_420, FEET_36000, ("ete_s", 7_200), ("sim_rate", rate)];
        let [distance, normal] = left(&mut Follower::default(), &cruise(256));
        let [_, faster] = left(&mut Follower::default(), &cruise(1_024));
        let [_, paused] = left(&mut Follower::default(), &cruise(1));
        assert_eq!(distance, "840");
        let (normal, faster): (f64, f64) = (normal.parse().unwrap(), faster.parse().unwrap());
        assert!((120.0..135.0).contains(&normal), "{normal}");
        assert!((normal / 4.0 - faster).abs() <= 1.0);
        assert_eq!(paused, format!("{normal}"));
    }

    #[test]
    fn gives_nothing_in_the_menus_nor_after_landing() {
        let mut follower = Follower::default();
        assert_eq!(left(&mut follower, &[KNOTS_420, ("ete_s", 7_200)]), ["", ""]);
        assert_eq!(left(&mut follower, &[PARIS, ("on_ground", 1)]), ["", ""]);
        assert_eq!(left(&mut follower, &[PARIS, KNOTS_420, FEET_36000, ("ete_s", 60)])[0], "7");
        assert_eq!(left(&mut follower, &[PARIS, KNOTS_420, ("ete_s", 60), ("on_ground", 1)]), ["", ""]);
    }

    #[test]
    fn writes_the_route_once() {
        let path = std::env::temp_dir().join(format!("flight-api-derived-{}.pln", std::process::id()));
        std::fs::write(&path, "<DepartureID>LFPG</DepartureID><DepartureLLA>N49° 0' 36\",E2° 32' 52.8\",+0</DepartureLLA><DestinationID>EGLL</DestinationID><DestinationLLA>N51° 28' 12\",W0° 27' 36\",+0</DestinationLLA>").unwrap();
        let mut parked = sample(&[PARIS, ("on_ground", 1), ("sim_rate", 256)]);
        let index = VALUES.iter().position(|value| value.name == "plan_file").unwrap();
        let name = path.to_str().unwrap().as_bytes();
        parked.0[index][..name.len()].copy_from_slice(name);
        let mut follower = Follower::default();
        let first = follower.follow(&parked);
        let second = follower.follow(&parked);
        std::fs::remove_file(path).unwrap();
        assert_eq!(first.route, "LFPG 49.01000 2.54800;EGLL 51.47000 -0.46000");
        assert_eq!(second.route, "");
        assert_eq!(second.shown[..3], ["LFPG", "EGLL", "2"]);
        // Parked: the whole route is left.
        assert!(!second.shown[5].is_empty() && !second.shown[6].is_empty());
    }
}
