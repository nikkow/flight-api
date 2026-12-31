//! The flight as the API tells it, second by second.

use serde_json::{Value, json};

use crate::ahead::Ahead;
use crate::aircraft::known_type;
use crate::airports::airport_name;
use crate::estimate::{self, Aircraft};
use crate::flight::{Flight, Flights};
use crate::plan::{Plan, Position, Waypoint};
use crate::reading::Reading;
use crate::track::{Change, Track};

/// An aircraft within this of an airport is at it. A plan starting farther is another flight's, left in the simulator.
const SAME_AIRPORT_NM: f64 = 10.0;

/// Everything known about the current flight.
#[derive(Default)]
pub struct Live {
    flights: Flights,
    /// The flight that the plan, track and time left below belong to.
    id: String,
    /// The plan, only while it is this flight's.
    plan: Option<Plan>,
    track: Track,
    ahead: Ahead,
    distance_nm: Option<f64>,
    minutes: Option<f64>,
    /// When the aircraft first moved, and the last moment before it landed.
    moving: Option<(u64, u64)>,
}

impl Live {
    /// Takes in what the simulator says at `now` (seconds since 1970), `None` when it cannot be reached.
    ///
    /// Returns what changed in [`Live::track_json`].
    pub fn observe(&mut self, now: u64, reading: Option<&Reading>, plan: Option<&Plan>) -> Change {
        let cruise_ft = self.plan.as_ref().and_then(|plan| plan.cruise_ft);
        self.flights.observe(now, reading, cruise_ft);
        self.distance_nm = None;
        self.minutes = None;
        let Some(flight) = self.flights.current() else {
            self.id.clear();
            self.plan = None;
            return Change::None;
        };
        let is_new = self.id != flight.id;
        if is_new {
            self.id.clone_from(&flight.id);
            self.track = Track::default();
            self.ahead = Ahead::default();
            self.moving = None;
        }
        let Some(reading) = reading.filter(|reading| reading.in_simulator) else {
            return Change::None;
        };

        let own = plan.filter(|plan| starts_at(plan, flight.start));
        if self.plan.as_ref() != own {
            self.plan = own.cloned();
        }
        let route: &[Waypoint] = own.filter(|_| flight.is_under_way()).map_or(&[], |plan| &plan.route);
        let new_ahead = self.ahead.follow(route, reading);
        // Another flight's plan also misleads the simulator's own time left.
        if flight.is_under_way() && plan.is_some() == own.is_some() {
            self.distance_nm = estimate::distance_left_nm(reading.ete_s, reading.ground_speed_kt).or_else(|| self.ahead.distance_nm(reading.position));
            let aircraft = Aircraft {
                altitude_ft: reading.altitude_ft,
                ground_speed_kt: reading.ground_speed_kt,
                vertical_speed_fpm: reading.vertical_speed_fpm,
                on_ground: reading.on_ground,
            };
            let cruise_ft = own.and_then(|plan| plan.cruise_ft);
            // Real minutes: at 4x, the flight ends four times sooner.
            self.minutes = self
                .distance_nm
                .map(|distance| estimate::minutes_left(aircraft, distance, cruise_ft) / reading.rate);
        } else if flight.landed && own.is_some_and(|plan| ends_at(plan, reading.position)) {
            self.distance_nm = Some(0.0);
        }

        if flight.departed_at.is_some() && flight.is_under_way() {
            self.moving = Some((self.moving.map_or(now, |(since, _)| since), now));
        }
        let added = if flight.departed_at.is_some() {
            self.track.add(now, reading)
        } else {
            Change::None
        };
        if is_new || new_ahead { Change::Whole } else { added }
    }

    /// The current flight, if any.
    pub fn flight(&self) -> Option<&Flight> {
        self.flights.current()
    }

    /// The distance left, in nautical miles, when it is known.
    pub fn distance_nm(&self) -> Option<f64> {
        self.distance_nm
    }

    /// The real minutes left, when they are known.
    pub fn minutes(&self) -> Option<f64> {
        self.minutes
    }

    /// The minutes from the first move to the landing, or to now, `None` before that move.
    pub fn minutes_flown(&self) -> Option<f64> {
        self.moving.map(|(since, now)| now.saturating_sub(since) as f64 / 60.0)
    }

    /// The plan, when it is this flight's.
    pub fn plan(&self) -> Option<&Plan> {
        self.plan.as_ref()
    }

    /// The name of the aircraft's type, or of its livery when the type is unknown.
    pub fn aircraft(&self) -> Option<&str> {
        let last = &self.flights.current()?.last;
        known_type(&last.model).map(|(_, name)| name).or(given(&last.aircraft))
    }

    /// The flight as the API gives it, `null` outside a flight.
    pub fn flight_json(&self) -> Value {
        let Some(flight) = self.flights.current() else { return Value::Null };
        let last = &flight.last;
        json!({
            "id": flight.id,
            "phase": flight.phase.name(),
            "paused": last.paused,
            "started_at": flight.started_at.iso(),
            "departed_at": flight.departed_at.map(|at| at.iso()),
            "position": {
                "lat": rounded(last.position.latitude, 6),
                "lon": rounded(last.position.longitude, 6),
                "altitude_ft": last.altitude_ft.round() as i64,
                "ground_speed_kt": last.ground_speed_kt.round() as i64,
                "heading_deg": rounded(last.heading_deg.rem_euclid(360.0), 1),
            },
            "aircraft": self.aircraft(),
            "aircraft_type": known_type(&last.model).map(|(code, _)| code),
            "airline": given(&last.airline),
            "flight_number": given(&last.flight_number),
            "departure": self.airport(|plan| &plan.departure, <[Waypoint]>::first),
            "destination": self.airport(|plan| &plan.destination, <[Waypoint]>::last),
            "distance_left_nm": self.distance_nm.map(|distance| rounded(distance, 1)),
            "remaining_s": self.minutes.map(|minutes| (minutes * 60.0).round() as i64),
        })
    }

    /// The path flown and what is left of the route, `null` outside a flight.
    pub fn track_json(&self) -> Value {
        let Some(flight) = self.flights.current() else { return Value::Null };
        let track: Vec<Value> = self.track.points().iter().map(|&point| point_json(point)).collect();
        let ahead: Vec<Value> = self.ahead.points().iter().map(|point| point_json(point.position)).collect();
        json!({ "id": flight.id, "track": track, "ahead": ahead })
    }

    fn airport(&self, ident: impl Fn(&Plan) -> &String, end: impl Fn(&[Waypoint]) -> Option<&Waypoint>) -> Option<Value> {
        let plan = self.plan.as_ref()?;
        let point = end(&plan.route).filter(|point| point.ident == *ident(plan))?;
        Some(json!({
            "ident": point.ident,
            "name": airport_name(&point.ident),
            "lat": rounded(point.position.latitude, 6),
            "lon": rounded(point.position.longitude, 6),
        }))
    }
}

/// A point of the track as the API gives it: `[latitude, longitude]`.
pub fn point_json(point: Position) -> Value {
    json!([rounded(point.latitude, 6), rounded(point.longitude, 6)])
}

fn starts_at(plan: &Plan, start: Position) -> bool {
    plan.route.first().is_none_or(|first| first.position.distance_nm(start) <= SAME_AIRPORT_NM)
}

fn ends_at(plan: &Plan, position: Position) -> bool {
    plan.route.last().is_some_and(|last| last.position.distance_nm(position) <= SAME_AIRPORT_NM)
}

fn given(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.is_empty())
}

fn rounded(value: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    (value * scale).round() / scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::tests::parked;

    fn plan(departure: (f64, f64)) -> Plan {
        let point = |ident: &str, (latitude, longitude)| Waypoint {
            ident: ident.to_owned(),
            position: Position { latitude, longitude },
        };
        Plan {
            departure: "LFPG".to_owned(),
            destination: "EGLL".to_owned(),
            cruise_ft: Some(24_000.0),
            route: vec![point("LFPG", departure), point("ATREX", (49.785, 2.37)), point("EGLL", (51.47, -0.46))],
        }
    }

    fn flying() -> Reading {
        Reading {
            on_ground: false,
            ground_speed_kt: 420.0,
            altitude_ft: 24_000.0,
            ete_s: 1_200.0,
            position: Position {
                latitude: 49.1,
                longitude: 2.5,
            },
            ..parked()
        }
    }

    #[test]
    fn tells_a_flight_at_the_gate() {
        let mut live = Live::default();
        assert_eq!(live.observe(0, Some(&parked()), Some(&plan((49.01, 2.55)))), Change::Whole);
        let flight = live.flight_json();
        assert_eq!(flight["phase"], "gate");
        assert_eq!(flight["departed_at"], Value::Null);
        assert_eq!((&flight["aircraft"], &flight["aircraft_type"]), (&json!("Boeing 787-10"), &json!("B78X")));
        assert_eq!(
            flight["departure"],
            json!({"ident": "LFPG", "name": "Charles de Gaulle", "lat": 49.01, "lon": 2.55})
        );
        assert_eq!(flight["destination"]["ident"], "EGLL");
        assert!((190.0..200.0).contains(&flight["distance_left_nm"].as_f64().unwrap()));
        assert!(flight["remaining_s"].as_i64().unwrap() > 1_800);
        let track = live.track_json();
        assert_eq!(track["track"], json!([]));
        assert_eq!(track["ahead"], json!([[49.785, 2.37], [51.47, -0.46]]));
        assert_eq!(live.observe(1, Some(&parked()), Some(&plan((49.01, 2.55)))), Change::None);
    }

    #[test]
    fn has_nothing_left_to_fly_once_landed_at_the_destination() {
        let distance_after_landing_at = |latitude, longitude| {
            let mut live = Live::default();
            let plan = plan((49.01, 2.55));
            let position = Position { latitude, longitude };
            let landed = Reading {
                ground_speed_kt: 15.0,
                position,
                ..parked()
            };
            live.observe(0, Some(&parked()), Some(&plan));
            // Half an hour of flight, a minute at a time: a sudden move would be another flight.
            for minute in 1..=30 {
                let part = minute as f64 / 30.0;
                let position = Position {
                    latitude: 49.0 + (latitude - 49.0) * part,
                    longitude: 2.5 + (longitude - 2.5) * part,
                };
                live.observe(minute * 60, Some(&Reading { position, ..flying() }), Some(&plan));
            }
            for now in 1801..=1810 {
                live.observe(now, Some(&landed), Some(&plan));
            }
            let flight = live.flight_json();
            assert_eq!((&flight["phase"], &flight["remaining_s"]), (&json!("taxi"), &Value::Null));
            flight["distance_left_nm"].clone()
        };
        assert_eq!(distance_after_landing_at(51.48, -0.45), json!(0.0));
        assert_eq!(distance_after_landing_at(50.9, 1.95), Value::Null, "diverted");
    }

    #[test]
    fn leaves_out_the_plan_of_another_flight() {
        let mut live = Live::default();
        let mut reading = parked();
        reading.ete_s = 600.0;
        reading.ground_speed_kt = 100.0;
        live.observe(0, Some(&reading), Some(&plan((43.63, 1.37))));
        let flight = live.flight_json();
        for unknown in ["departure", "destination", "distance_left_nm", "remaining_s"] {
            assert_eq!(flight[unknown], Value::Null, "{unknown}");
        }
        assert_eq!(live.track_json()["ahead"], json!([]));
    }

    #[test]
    fn divides_the_time_left_by_the_simulation_rate() {
        let left = |rate| {
            let mut live = Live::default();
            live.observe(0, Some(&Reading { rate, ..flying() }), None);
            let flight = live.flight_json();
            assert_eq!(flight["distance_left_nm"], 140.0);
            flight["remaining_s"].as_f64().unwrap()
        };
        assert!((left(1.0) / left(4.0) - 4.0).abs() < 0.01);
    }

    #[test]
    fn falls_back_on_the_livery_of_an_unknown_type() {
        let mut live = Live::default();
        let model = "ZZZZ".to_owned();
        live.observe(0, Some(&Reading { model, ..parked() }), None);
        let flight = live.flight_json();
        assert_eq!(
            (&flight["aircraft"], &flight["aircraft_type"]),
            (&json!("Boeing 787-10 Air France"), &Value::Null)
        );
    }

    #[test]
    fn has_nothing_outside_a_flight() {
        let mut live = Live::default();
        assert_eq!(live.observe(0, None, None), Change::None);
        assert_eq!((live.flight_json(), live.track_json()), (Value::Null, Value::Null));
        live.observe(1, Some(&flying()), None);
        for now in 2..400 {
            live.observe(now, None, None);
        }
        assert_eq!(live.flight_json(), Value::Null);
    }

    #[test]
    fn starts_the_track_with_the_first_movement() {
        let mut live = Live::default();
        let mut reading = parked();
        live.observe(0, Some(&reading), None);
        reading.ground_speed_kt = 10.0;
        for now in 1..=3 {
            assert_eq!(live.observe(now, Some(&reading), None), Change::None);
        }
        assert_eq!(live.observe(4, Some(&reading), None), Change::Point(reading.position));
        assert_eq!(live.track_json()["track"], json!([[49.0, 2.5]]));
    }
}
