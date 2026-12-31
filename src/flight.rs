//! Tells when a flight starts, what it is doing, and when it is over.
//!
//! Times are in seconds since 1970, given by the caller, so that a record can be replayed.

use crate::clock::Utc;
use crate::plan::Position;
use crate::reading::Reading;

/// A finished flight is still told about for this long.
const KEPT_S: u64 = 5 * 60;
/// Without news for this long, the flight is interrupted. Loading a flight takes longer.
const LOST_S: u64 = 15;
/// Parking brake set or engines off for this long after landing: arrived.
const PARKED_S: u64 = 30;
/// A bounce or a gust is shorter.
const SETTLED_S: u64 = 3;
const MOVING_KT: f64 = 3.0;
/// Below this the aircraft is level.
const LEVEL_FPM: f64 = 300.0;
const CLIMBING_S: u64 = 10;
const DESCENDING_S: u64 = 20;
/// Level this long: in cruise when the plan's altitude is reached, otherwise maybe only held there by a controller.
const LEVEL_AT_CRUISE_S: u64 = 30;
const LEVEL_ELSEWHERE_S: u64 = 180;
const CRUISE_MARGIN_FT: f64 = 1_500.0;
/// Level in the descent, below this part of the highest altitude: still the descent.
const DESCENT_FLOOR: f64 = 0.6;

/// What the aircraft is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Gate,
    Taxi,
    Climb,
    Cruise,
    Descent,
    Arrived,
    Interrupted,
}

/// A flight, from the aircraft being loaded.
#[derive(Debug, Clone)]
pub struct Flight {
    /// Changes with each flight.
    pub id: String,
    pub phase: Phase,
    pub started_at: Utc,
    /// The first movement.
    pub departed_at: Option<Utc>,
    /// Where it was first, or last put before moving.
    pub start: Position,
    /// Back on the ground after flying.
    pub landed: bool,
    pub last: Reading,
}

/// Follows flights one after the other.
#[derive(Default)]
pub struct Flights {
    current: Option<Flight>,
    seen_at: u64,
    /// When the flight arrived or was interrupted.
    over_at: Option<u64>,
    /// The phase an interruption hides.
    hidden: Option<Phase>,
    /// The main menu was opened: what comes next is another flight.
    left: bool,
    /// Where the aircraft of a finished flight still stands.
    asleep: Option<Position>,
    aloft: bool,
    levels: Levels,
    lost: Held,
    menu: Held,
    moving: Held,
    airborne: Held,
    grounded: Held,
    parked: Held,
}

// Tells climb, cruise and descent apart.
#[derive(Default)]
struct Levels {
    highest_ft: f64,
    climbing: Held,
    descending: Held,
    level: Held,
}

// How long something has been true without a break.
#[derive(Default)]
struct Held(Option<u64>);

impl Held {
    fn for_at_least(&mut self, seconds: u64, now: u64, is_true: bool) -> bool {
        if !is_true {
            self.0 = None;
            return false;
        }
        now.saturating_sub(*self.0.get_or_insert(now)) >= seconds
    }
}

impl Phase {
    /// The phase as the API writes it.
    pub fn name(self) -> &'static str {
        match self {
            Phase::Gate => "gate",
            Phase::Taxi => "taxi",
            Phase::Climb => "climb",
            Phase::Cruise => "cruise",
            Phase::Descent => "descent",
            Phase::Arrived => "arrived",
            Phase::Interrupted => "interrupted",
        }
    }
}

impl Flight {
    /// Whether there is something left to fly.
    pub fn is_under_way(&self) -> bool {
        !self.landed && self.phase != Phase::Interrupted
    }
}

impl Flights {
    /// The flight under way, or the one that has just finished.
    pub fn current(&self) -> Option<&Flight> {
        self.current.as_ref()
    }

    /// Takes in what the simulator says at `now`, `None` when it cannot be reached.
    ///
    /// `cruise_ft` is the plan's cruise altitude, when it has one.
    pub fn observe(&mut self, now: u64, reading: Option<&Reading>, cruise_ft: Option<f64>) {
        match reading {
            Some(reading) if reading.in_simulator => self.present(now, reading, cruise_ft),
            _ => self.absent(now, reading.is_some()),
        }
    }

    fn absent(&mut self, now: u64, in_menu: bool) {
        self.asleep = None;
        self.moving = Held::default();
        self.left |= self.menu.for_at_least(LOST_S, now, in_menu);
        let lost = self.lost.for_at_least(LOST_S, now, true);
        let Some(flight) = &mut self.current else { return };
        if lost && !matches!(flight.phase, Phase::Arrived | Phase::Interrupted) {
            self.hidden = Some(flight.phase);
            flight.phase = Phase::Interrupted;
            self.over_at = Some(now);
        }
        if self.is_over(now) {
            self.current = None;
        }
    }

    fn present(&mut self, now: u64, reading: &Reading, cruise_ft: Option<f64>) {
        self.lost = Held::default();
        self.menu = Held::default();
        let left = std::mem::take(&mut self.left);
        let elapsed = now.saturating_sub(self.seen_at).max(1);
        self.seen_at = now;

        let moving = self.moving.for_at_least(SETTLED_S, now, reading.ground_speed_kt > MOVING_KT);
        if let Some(place) = self.asleep {
            if !moving && place.distance_nm(reading.position) < 1.0 {
                return;
            }
            self.asleep = None;
        }

        let jumped = self.current.as_ref().is_some_and(|flight| has_jumped(&flight.last, reading, elapsed));
        match &mut self.current {
            Some(flight) if jumped && flight.departed_at.is_none() && !left => flight.start = reading.position,
            Some(_) if !jumped && !left => {}
            _ => self.start(now, reading),
        }
        let Some(flight) = &mut self.current else { return };
        if let Some(phase) = self.hidden.take() {
            flight.phase = phase;
            self.over_at = None;
        }

        let before = std::mem::replace(&mut flight.last, reading.clone());
        // An empty text is one the simulator lost, not one that changed.
        for (text, before) in [
            (&mut flight.last.aircraft, before.aircraft),
            (&mut flight.last.model, before.model),
            (&mut flight.last.airline, before.airline),
            (&mut flight.last.flight_number, before.flight_number),
        ] {
            if text.is_empty() {
                *text = before;
            }
        }

        let airborne = self.airborne.for_at_least(SETTLED_S, now, !reading.on_ground);
        let grounded = self.grounded.for_at_least(SETTLED_S, now, reading.on_ground);
        if flight.departed_at.is_none() && (moving || airborne) {
            flight.departed_at = Some(Utc::at(now));
        }
        if airborne && !self.aloft {
            self.aloft = true;
            self.levels = Levels::default();
            self.over_at = None;
            flight.landed = false;
            flight.phase = Phase::Climb;
        } else if grounded && self.aloft {
            self.aloft = false;
            self.parked = Held::default();
            flight.landed = true;
            flight.phase = Phase::Taxi;
        }

        if self.aloft {
            let phase = flight.phase;
            flight.phase = self.levels.phase(now, reading, cruise_ft, phase);
        } else if !self.on_the_ground(now, reading, moving) {
            self.current = None;
            self.asleep = Some(reading.position);
        }
    }

    // Returns false once the flight is over.
    fn on_the_ground(&mut self, now: u64, reading: &Reading, moving: bool) -> bool {
        let is_over = self.is_over(now);
        let Some(flight) = &mut self.current else { return false };
        if !flight.landed {
            flight.phase = if flight.departed_at.is_some() { Phase::Taxi } else { Phase::Gate };
            return true;
        }
        let stopped = !moving && (reading.parking_brake || !reading.engine_running);
        if self.parked.for_at_least(PARKED_S, now, stopped) && flight.phase != Phase::Arrived {
            flight.phase = Phase::Arrived;
            self.over_at = Some(now);
        } else if flight.phase == Phase::Arrived && moving {
            // Parked elsewhere, or stopped on the way.
            flight.phase = Phase::Taxi;
            self.over_at = None;
        }
        flight.phase != Phase::Arrived || !is_over
    }

    fn start(&mut self, now: u64, reading: &Reading) {
        let at = Utc::at(now);
        let phase = match reading.vertical_speed_fpm {
            _ if reading.on_ground => Phase::Gate,
            climb if climb >= LEVEL_FPM => Phase::Climb,
            climb if climb <= -LEVEL_FPM => Phase::Descent,
            _ => Phase::Cruise,
        };
        // Everything held belongs to the flight before.
        *self = Self {
            current: Some(Flight {
                id: at.compact(),
                phase,
                started_at: at,
                departed_at: (!reading.on_ground).then_some(at),
                start: reading.position,
                landed: false,
                last: reading.clone(),
            }),
            seen_at: now,
            aloft: !reading.on_ground,
            ..Self::default()
        };
    }

    fn is_over(&self, now: u64) -> bool {
        self.over_at.is_some_and(|since| now.saturating_sub(since) >= KEPT_S)
    }
}

impl Levels {
    fn phase(&mut self, now: u64, reading: &Reading, cruise_ft: Option<f64>, phase: Phase) -> Phase {
        let (altitude, climb) = (reading.altitude_ft, reading.vertical_speed_fpm);
        self.highest_ft = self.highest_ft.max(altitude);
        let at_cruise = cruise_ft.is_some_and(|cruise| altitude >= cruise - CRUISE_MARGIN_FT);
        let level_s = if at_cruise { LEVEL_AT_CRUISE_S } else { LEVEL_ELSEWHERE_S };
        let level = self.level.for_at_least(level_s, now, climb.abs() < LEVEL_FPM);
        let climbing = self.climbing.for_at_least(CLIMBING_S, now, climb >= LEVEL_FPM);
        let descending = self.descending.for_at_least(DESCENDING_S, now, climb <= -LEVEL_FPM);
        let held_low = phase == Phase::Descent && altitude < DESCENT_FLOOR * self.highest_ft;
        if climbing {
            Phase::Climb
        } else if descending {
            Phase::Descent
        } else if level && !held_low {
            Phase::Cruise
        } else {
            phase
        }
    }
}

// Farther than twice what its speed allows: put there by hand, or another flight.
fn has_jumped(before: &Reading, now: &Reading, elapsed_s: u64) -> bool {
    let speed = before.ground_speed_kt.max(now.ground_speed_kt) * before.rate.max(now.rate);
    before.position.distance_nm(now.position) > 1.0 + 2.0 * speed * elapsed_s as f64 / 3_600.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::tests::parked;

    // A flight told second by second.
    struct Story {
        flights: Flights,
        now: u64,
        reading: Reading,
        cruise_ft: Option<f64>,
    }

    impl Story {
        fn new() -> Self {
            let mut story = Self {
                flights: Flights::default(),
                now: 1_000,
                reading: parked(),
                cruise_ft: Some(36_000.0),
            };
            story.wait(1);
            story
        }

        fn wait(&mut self, seconds: u64) {
            for _ in 0..seconds {
                self.now += 1;
                self.flights.observe(self.now, Some(&self.reading), self.cruise_ft);
            }
        }

        fn unreachable(&mut self, seconds: u64) {
            for _ in 0..seconds {
                self.now += 1;
                self.flights.observe(self.now, None, None);
            }
        }

        fn menu(&mut self, seconds: u64) {
            let before = std::mem::replace(&mut self.reading.in_simulator, false);
            self.wait(seconds);
            self.reading.in_simulator = before;
        }

        fn taxi(&mut self) {
            self.reading.parking_brake = false;
            self.reading.engine_running = true;
            self.reading.ground_speed_kt = 15.0;
            self.wait(60);
        }

        fn fly(&mut self, altitude_ft: f64, vertical_speed_fpm: f64, seconds: u64) {
            self.reading.on_ground = false;
            self.reading.ground_speed_kt = 300.0;
            self.reading.altitude_ft = altitude_ft;
            self.reading.vertical_speed_fpm = vertical_speed_fpm;
            self.wait(seconds);
        }

        fn land(&mut self) {
            self.fly(1_000.0, -700.0, 60);
            self.reading.on_ground = true;
            self.reading.vertical_speed_fpm = 0.0;
            self.taxi();
        }

        fn park(&mut self, seconds: u64) {
            self.reading.ground_speed_kt = 0.0;
            self.reading.parking_brake = true;
            self.wait(seconds);
        }

        fn phase(&self) -> Option<Phase> {
            self.flights.current().map(|flight| flight.phase)
        }

        fn id(&self) -> String {
            self.flights.current().unwrap().id.clone()
        }
    }

    #[test]
    fn follows_a_whole_flight() {
        let mut story = Story::new();
        story.wait(3_600);
        assert_eq!(story.phase(), Some(Phase::Gate));
        assert_eq!(story.flights.current().unwrap().departed_at, None);
        let id = story.id();
        story.taxi();
        assert_eq!(story.phase(), Some(Phase::Taxi));
        assert!(story.flights.current().unwrap().departed_at.is_some());
        story.fly(2_000.0, 2_500.0, 60);
        assert_eq!(story.phase(), Some(Phase::Climb));
        story.fly(36_000.0, 0.0, 60);
        assert_eq!(story.phase(), Some(Phase::Cruise));
        story.fly(20_000.0, -1_800.0, 60);
        assert_eq!(story.phase(), Some(Phase::Descent));
        story.land();
        assert_eq!(story.phase(), Some(Phase::Taxi));
        assert!(!story.flights.current().unwrap().is_under_way());
        story.park(40);
        assert_eq!((story.phase(), story.id()), (Some(Phase::Arrived), id));
        story.wait(290);
        assert_eq!(story.phase(), Some(Phase::Arrived));
        story.wait(20);
        assert_eq!(story.phase(), None);
        // Still parked an hour later: no new flight.
        story.wait(3_600);
        assert_eq!(story.phase(), None);
        story.taxi();
        assert_eq!(story.phase(), Some(Phase::Taxi));
    }

    #[test]
    fn waits_before_calling_a_level_off_the_cruise() {
        let mut story = Story::new();
        story.taxi();
        story.fly(5_000.0, 2_000.0, 60);
        story.fly(6_000.0, 0.0, 120);
        assert_eq!(story.phase(), Some(Phase::Climb));
        story.fly(34_600.0, 100.0, 40);
        assert_eq!(story.phase(), Some(Phase::Cruise));
        story.fly(8_000.0, -1_500.0, 30);
        story.fly(7_000.0, 0.0, 600);
        assert_eq!(story.phase(), Some(Phase::Descent));
    }

    #[test]
    fn finds_the_cruise_of_a_flight_without_plan() {
        let mut story = Story::new();
        story.cruise_ft = None;
        story.taxi();
        story.fly(2_000.0, 800.0, 60);
        story.fly(3_000.0, 50.0, 200);
        assert_eq!(story.phase(), Some(Phase::Cruise));
    }

    #[test]
    fn ignores_a_bounce_and_follows_a_touch_and_go() {
        let mut story = Story::new();
        story.taxi();
        story.fly(1_000.0, 1_000.0, 60);
        story.reading.on_ground = true;
        story.wait(2);
        assert_eq!(story.phase(), Some(Phase::Climb));
        story.wait(5);
        assert_eq!(story.phase(), Some(Phase::Taxi));
        story.fly(1_000.0, 1_000.0, 20);
        assert_eq!(story.phase(), Some(Phase::Climb));
        assert!(story.flights.current().unwrap().is_under_way());
    }

    #[test]
    fn goes_on_after_a_stop_on_the_taxiway() {
        let mut story = Story::new();
        let id = story.id();
        story.taxi();
        story.land();
        story.park(120);
        assert_eq!(story.phase(), Some(Phase::Arrived));
        story.taxi();
        assert_eq!(story.phase(), Some(Phase::Taxi));
        story.park(200);
        assert_eq!((story.phase(), story.id()), (Some(Phase::Arrived), id));
    }

    #[test]
    fn goes_on_after_a_short_cut() {
        let mut story = Story::new();
        story.taxi();
        story.fly(36_000.0, 0.0, 60);
        let id = story.id();
        story.unreachable(10);
        assert_eq!(story.phase(), Some(Phase::Cruise));
        story.unreachable(60);
        assert_eq!(story.phase(), Some(Phase::Interrupted));
        story.reading.position.longitude += 0.1;
        story.wait(1);
        assert_eq!((story.phase(), story.id()), (Some(Phase::Cruise), id));
        story.unreachable(400);
        assert_eq!(story.phase(), None);
    }

    #[test]
    fn starts_another_flight_after_the_menu() {
        let mut story = Story::new();
        story.taxi();
        let id = story.id();
        story.menu(60);
        assert_eq!(story.phase(), Some(Phase::Interrupted));
        story.wait(1);
        assert_eq!(story.phase(), Some(Phase::Gate));
        assert_ne!(story.id(), id);
    }

    #[test]
    fn tells_a_new_place_from_a_new_flight() {
        let mut story = Story::new();
        let id = story.id();
        story.reading.position.latitude = 43.6;
        story.wait(1);
        assert_eq!(story.id(), id);
        assert_eq!(story.flights.current().unwrap().start.latitude, 43.6);
        story.taxi();
        story.reading.position.latitude = 48.0;
        story.wait(1);
        assert_ne!(story.id(), id);
    }

    #[test]
    fn follows_an_accelerated_flight() {
        let mut story = Story::new();
        story.taxi();
        let id = story.id();
        story.fly(36_000.0, 0.0, 5);
        story.reading.rate = 16.0;
        for _ in 0..60 {
            story.reading.position.latitude -= 300.0 * 16.0 / 3_600.0 / 60.0;
            story.wait(1);
        }
        assert_eq!(story.id(), id);
    }

    #[test]
    fn keeps_a_name_the_simulator_loses() {
        let mut story = Story::new();
        story.reading.flight_number.clear();
        story.wait(5);
        assert_eq!(story.flights.current().unwrap().last.flight_number, "1252");
    }
}
