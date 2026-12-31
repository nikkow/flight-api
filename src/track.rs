//! The path flown, light enough to be drawn at any time.

use crate::plan::Position;
use crate::reading::Reading;

const STRAIGHT_S: u64 = 5;
const TURN_DEG: f64 = 10.0;
/// About 20 m: a parked aircraft adds nothing.
const MIN_STEP_NM: f64 = 0.01;
const MAX_POINTS: usize = 4_000;

/// What a reading changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    None,
    /// One point more.
    Point(Position),
    /// Every point: they must be read again.
    Whole,
}

/// The points kept, the oldest first.
pub struct Track {
    points: Vec<Position>,
    last_at: u64,
    last_heading: f64,
    /// Seconds between two points on a straight line. Doubles each time the track is thinned.
    every_s: u64,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            last_at: 0,
            last_heading: 0.0,
            every_s: STRAIGHT_S,
        }
    }
}

impl Track {
    /// The points kept.
    pub fn points(&self) -> &[Position] {
        &self.points
    }

    /// Adds where the aircraft is at `now`, when it is worth a point.
    pub fn add(&mut self, now: u64, reading: &Reading) -> Change {
        if let Some(last) = self.points.last() {
            let turn = (reading.heading_deg - self.last_heading + 540.0).rem_euclid(360.0) - 180.0;
            let due = now.saturating_sub(self.last_at) >= self.every_s || turn.abs() >= TURN_DEG;
            if !due || last.distance_nm(reading.position) < MIN_STEP_NM {
                return Change::None;
            }
        }
        self.points.push(reading.position);
        self.last_at = now;
        self.last_heading = reading.heading_deg;
        if self.points.len() <= MAX_POINTS {
            return Change::Point(reading.position);
        }
        // Every other point, the last one included.
        let newest = self.points.len() - 1;
        let mut index = 0;
        self.points.retain(|_| {
            index += 1;
            (newest + 1 - index).is_multiple_of(2) || index == 1
        });
        self.every_s *= 2;
        Change::Whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::tests::parked;

    #[test]
    fn keeps_a_point_from_time_to_time_and_in_turns() {
        let mut track = Track::default();
        let mut reading = parked();
        assert_eq!(track.add(0, &reading), Change::Point(reading.position));
        for now in 1..=20 {
            reading.position.longitude += 0.001;
            track.add(now, &reading);
        }
        assert_eq!(track.points().len(), 5);
        // From 359° to 9°: a turn of 10°, not of 350°.
        reading.heading_deg = 359.0;
        reading.position.longitude += 0.001;
        assert_ne!(track.add(21, &reading), Change::None);
        reading.heading_deg = 5.0;
        reading.position.longitude += 0.001;
        assert_eq!(track.add(22, &reading), Change::None);
        reading.heading_deg = 9.0;
        assert_ne!(track.add(23, &reading), Change::None);
    }

    #[test]
    fn adds_nothing_while_stopped() {
        let mut track = Track::default();
        for now in 0..3_600 {
            track.add(now, &parked());
        }
        assert_eq!(track.points().len(), 1);
    }

    #[test]
    fn thins_a_long_flight() {
        let mut track = Track::default();
        let mut reading = parked();
        let mut whole = 0;
        for now in 0..15 * 3_600 {
            reading.position.longitude += 0.002;
            if track.add(now, &reading) == Change::Whole {
                whole += 1;
                assert_eq!(track.points().last(), Some(&reading.position));
            }
        }
        assert_eq!(track.points()[0].longitude, 2.5 + 0.002);
        assert!((1..=3).contains(&whole));
        assert!((2_000..=MAX_POINTS).contains(&track.points().len()));
    }
}
