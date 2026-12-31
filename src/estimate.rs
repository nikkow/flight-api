//! How long is left to fly.
//!
//! The simulator divides the distance left by the current speed, which doubles the answer
//! during the climb. Here the rest of the flight is flown ahead, mile by mile: climb to the
//! cruise altitude, cruise, then descend to the runway, each at the usual speed of an airliner
//! at that altitude.

/// Ground speed of an airliner by altitude, in feet and knots, without wind.
const SPEEDS: [(f64, f64); 6] = [
    (0.0, 145.0),
    (3_000.0, 190.0),
    (10_000.0, 285.0),
    (20_000.0, 370.0),
    (30_000.0, 440.0),
    (36_000.0, 465.0),
];
const CLIMB_FT_PER_MIN: f64 = 2_000.0;
/// The usual descent: 3 nautical miles for 1000 feet.
const DESCENT_FT_PER_NM: f64 = 1_000.0 / 3.0;
const DEFAULT_CRUISE_FT: f64 = 36_000.0;
/// Farther than any airliner flies.
const MAX_DISTANCE_NM: f64 = 10_000.0;
/// Below this the simulator's own time left is too rough to give a distance.
const MIN_SPEED_KT: f64 = 40.0;

/// The aircraft at one moment.
#[derive(Debug, Clone, Copy)]
pub struct Aircraft {
    pub altitude_ft: f64,
    pub ground_speed_kt: f64,
    pub vertical_speed_fpm: f64,
    pub on_ground: bool,
}

/// The distance left along the route, from the time left the simulator gives (`ete_s`).
pub fn distance_left_nm(ete_s: f64, ground_speed_kt: f64) -> Option<f64> {
    let distance = ete_s * ground_speed_kt / 3_600.0;
    (ete_s > 0.0 && ground_speed_kt >= MIN_SPEED_KT && distance <= MAX_DISTANCE_NM).then_some(distance)
}

/// The minutes left in the simulator's time, for `distance_nm` along the route.
///
/// `cruise_ft` is the plan's cruise altitude, when it has one.
pub fn minutes_left(aircraft: Aircraft, distance_nm: f64, cruise_ft: Option<f64>) -> f64 {
    let mut altitude = if aircraft.on_ground { 0.0 } else { aircraft.altitude_ft.max(0.0) };
    let descending = aircraft.vertical_speed_fpm < -500.0;
    let cruise = if descending {
        altitude
    } else {
        cruise_ft.unwrap_or(DEFAULT_CRUISE_FT).max(altitude)
    };
    // Wind, and an aircraft slower or faster than most. Not measured in a low climb, flown
    // slower than usual whatever the aircraft: below 10 000 ft, 250 kt is the limit.
    let settled = altitude > 14_000.0 || (altitude > 2_000.0 && aircraft.vertical_speed_fpm.abs() < 300.0);
    let ratio = if aircraft.on_ground || !settled {
        1.0
    } else {
        (aircraft.ground_speed_kt / speed_at(altitude)).clamp(0.4, 1.4)
    };

    let mut left = distance_nm.clamp(0.0, MAX_DISTANCE_NM);
    let mut minutes = 0.0;
    while left > 0.0 {
        let step = left.min(1.0);
        altitude = altitude.min(left * DESCENT_FT_PER_NM);
        let taken = step / (speed_at(altitude) * ratio) * 60.0;
        minutes += taken;
        altitude = (altitude + CLIMB_FT_PER_MIN * taken).min(cruise);
        left -= step;
    }
    minutes
}

fn speed_at(altitude_ft: f64) -> f64 {
    SPEEDS
        .windows(2)
        .find(|pair| altitude_ft <= pair[1].0)
        .map_or(SPEEDS[SPEEDS.len() - 1].1, |pair| {
            pair[0].1 + (altitude_ft - pair[0].0) / (pair[1].0 - pair[0].0) * (pair[1].1 - pair[0].1)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn airborne(altitude_ft: f64, ground_speed_kt: f64, vertical_speed_fpm: f64) -> Aircraft {
        Aircraft {
            altitude_ft,
            ground_speed_kt,
            vertical_speed_fpm,
            on_ground: false,
        }
    }

    #[test]
    fn gives_the_distance_only_when_the_simulator_can_tell_it() {
        assert_eq!(distance_left_nm(3_600.0, 420.0), Some(420.0));
        assert_eq!(distance_left_nm(0.0, 420.0), None);
        assert_eq!(distance_left_nm(927_190.0, 0.5), None);
        assert_eq!(distance_left_nm(927_190.0, 60.0), None);
    }

    // Boeing 787, recorded on 2026-12-31: simulator minutes since take-off, distance left,
    // altitude, ground speed and vertical speed. Its own arrival time moved by 100 minutes.
    #[test]
    fn keeps_the_same_arrival_during_a_real_climb() {
        const RECORDED: [(f64, f64, f64, f64, f64); 9] = [
            (0.0, 376.0, 372.0, 143.8, 215.0),
            (1.3, 371.0, 2_970.0, 195.4, 2_905.0),
            (2.5, 366.0, 6_781.0, 236.8, 4_128.0),
            (2.9, 365.0, 8_438.0, 243.9, 3_914.0),
            (3.6, 360.0, 11_010.0, 260.4, 2_909.0),
            (4.5, 358.0, 13_180.0, 322.0, 2_559.0),
            (6.5, 345.0, 19_099.0, 377.1, 2_559.0),
            (8.2, 334.0, 22_848.0, 399.8, 1_926.0),
            (9.7, 324.0, 25_396.0, 420.0, 1_726.0),
        ];
        let arrivals: Vec<f64> = RECORDED
            .iter()
            .map(|&(elapsed, distance, altitude, speed, climb)| elapsed + minutes_left(airborne(altitude, speed, climb), distance, None))
            .collect();
        let (first, last) = (
            arrivals.iter().copied().fold(f64::MAX, f64::min),
            arrivals.iter().copied().fold(f64::MIN, f64::max),
        );
        assert!(last - first < 5.0, "{arrivals:?}");
    }

    #[test]
    fn follows_the_wind_in_cruise() {
        let calm = minutes_left(airborne(36_000.0, 465.0, 0.0), 1_000.0, None);
        let headwind = minutes_left(airborne(36_000.0, 365.0, 0.0), 1_000.0, None);
        assert!((130.0..145.0).contains(&calm), "{calm}");
        assert!((headwind / calm - 465.0 / 365.0).abs() < 0.01);
    }

    #[test]
    fn counts_down_to_the_runway() {
        let descent = minutes_left(airborne(10_000.0, 285.0, -1_800.0), 30.0, None);
        assert!((7.0..11.0).contains(&descent), "{descent}");
        assert_eq!(minutes_left(airborne(100.0, 140.0, -700.0), 0.0, None), 0.0);
    }

    #[test]
    fn stays_low_on_a_short_flight() {
        let parked = Aircraft {
            altitude_ft: 360.0,
            ground_speed_kt: 0.0,
            vertical_speed_fpm: 0.0,
            on_ground: true,
        };
        let short = minutes_left(parked, 100.0, Some(36_000.0));
        assert!((18.0..28.0).contains(&short), "{short}");
        assert_eq!(speed_at(50_000.0), 465.0);
    }
}
