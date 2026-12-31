//! What is left of the planned route.

use crate::plan::{Position, Waypoint};
use crate::reading::Reading;

/// What a leg skipped costs, so that a route crossing itself is not cut short.
const SKIP_NM: f64 = 2.0;

/// The progress along a route. Points passed never come back.
#[derive(Default)]
pub struct Ahead {
    route: Vec<Waypoint>,
    next: usize,
}

impl Ahead {
    /// The points not passed yet, the destination last.
    pub fn points(&self) -> &[Waypoint] {
        &self.route[self.next.min(self.route.len())..]
    }

    /// The distance from `position` to the end of the route, or `None` without a route.
    pub fn distance_nm(&self, position: Position) -> Option<f64> {
        let points = self.points();
        let legs: f64 = points.windows(2).map(|leg| leg[0].position.distance_nm(leg[1].position)).sum();
        Some(position.distance_nm(points.first()?.position) + legs)
    }

    /// Follows `route` from where the aircraft is. Returns whether [`Ahead::points`] changed.
    pub fn follow(&mut self, route: &[Waypoint], reading: &Reading) -> bool {
        let new_route = self.route != route;
        if new_route {
            self.route = route.to_vec();
            // The departure is where the aircraft already is.
            self.next = 1.min(route.len().saturating_sub(1));
        }
        let before = self.next;
        if !reading.on_ground {
            self.next = self.named(&reading.next_waypoint).unwrap_or_else(|| self.nearest(reading.position));
        }
        new_route || self.next != before
    }

    // The point the simulator flies to, when the plan has it.
    fn named(&self, ident: &str) -> Option<usize> {
        let found = self.points().iter().position(|point| !ident.is_empty() && point.ident == ident)?;
        Some(self.next + found)
    }

    // The end of the leg the aircraft is closest to.
    fn nearest(&self, position: Position) -> usize {
        (self.next..self.route.len())
            .map(|end| {
                let start = self.route[end.saturating_sub(1)].position;
                let skipped = (end - self.next) as f64;
                (end, distance_to_leg(position, start, self.route[end].position) + skipped * SKIP_NM)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(self.next, |(end, _)| end)
    }
}

// On a plane around the aircraft: exact enough to compare legs, wherever they are.
fn distance_to_leg(position: Position, start: Position, end: Position) -> f64 {
    let scale = position.latitude.to_radians().cos();
    let flat = |point: Position| {
        let longitude = (point.longitude - position.longitude + 540.0).rem_euclid(360.0) - 180.0;
        (longitude * 60.0 * scale, (point.latitude - position.latitude) * 60.0)
    };
    let ((x1, y1), (x2, y2)) = (flat(start), flat(end));
    let (dx, dy) = (x2 - x1, y2 - y1);
    let length = dx * dx + dy * dy;
    let along = if length == 0.0 {
        0.0
    } else {
        (-(x1 * dx + y1 * dy) / length).clamp(0.0, 1.0)
    };
    (x1 + along * dx).hypot(y1 + along * dy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::tests::parked;

    fn route(points: &[(&str, f64, f64)]) -> Vec<Waypoint> {
        points
            .iter()
            .map(|&(ident, latitude, longitude)| Waypoint {
                ident: ident.to_owned(),
                position: Position { latitude, longitude },
            })
            .collect()
    }

    fn flying(latitude: f64, longitude: f64, next: &str) -> Reading {
        Reading {
            position: Position { latitude, longitude },
            on_ground: false,
            next_waypoint: next.to_owned(),
            ..parked()
        }
    }

    fn idents(ahead: &Ahead) -> Vec<&str> {
        ahead.points().iter().map(|point| point.ident.as_str()).collect()
    }

    #[test]
    fn drops_the_points_passed() {
        let route = route(&[("LFPG", 49.0, 2.5), ("A", 49.0, 1.5), ("B", 49.0, 0.5), ("EGLL", 49.0, -0.5)]);
        let mut ahead = Ahead::default();
        assert!(ahead.follow(&route, &parked()));
        assert_eq!(idents(&ahead), ["A", "B", "EGLL"]);
        assert!(!ahead.follow(&route, &flying(49.0, 2.0, "")));
        assert!(ahead.follow(&route, &flying(49.05, 1.2, "")));
        assert_eq!(idents(&ahead), ["B", "EGLL"]);
        let left = ahead
            .distance_nm(Position {
                latitude: 49.0,
                longitude: 1.5,
            })
            .unwrap();
        assert!((left - 78.7).abs() < 0.5, "{left}");
        // Turning back does not bring points back.
        assert!(!ahead.follow(&route, &flying(49.0, 2.4, "")));
        assert!(ahead.follow(&route, &flying(49.0, 0.9, "EGLL")));
        assert_eq!(idents(&ahead), ["EGLL"]);
    }

    #[test]
    fn does_not_finish_a_round_trip_at_take_off() {
        let route = route(&[("LFPG", 49.0, 2.5), ("A", 50.0, 2.5), ("B", 50.0, 3.5), ("LFPG", 49.0, 2.5)]);
        let mut ahead = Ahead::default();
        ahead.follow(&route, &parked());
        ahead.follow(&route, &flying(49.02, 2.5, ""));
        assert_eq!(idents(&ahead), ["A", "B", "LFPG"]);
    }

    #[test]
    fn crosses_the_180th_meridian() {
        let route = route(&[("A", 0.0, 178.0), ("B", 0.0, -178.0), ("C", 0.0, -170.0)]);
        let mut ahead = Ahead::default();
        ahead.follow(&route, &flying(0.0, 179.9, ""));
        assert_eq!(idents(&ahead), ["B", "C"]);
        ahead.follow(&route, &flying(0.0, -175.0, ""));
        assert_eq!(idents(&ahead), ["C"]);
    }

    #[test]
    fn has_nothing_without_a_plan() {
        let mut ahead = Ahead::default();
        assert!(!ahead.follow(&[], &flying(49.0, 2.5, "")));
        assert_eq!(ahead.distance_nm(parked().position), None);
    }
}
