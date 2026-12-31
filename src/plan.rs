//! The flight plan loaded in the simulator, read from its `.PLN` file.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

// A long-haul plan is under 100 KB: anything much bigger is not one.
const MAX_LEN: u64 = 2 * 1024 * 1024;
const EARTH_RADIUS_NM: f64 = 3_440.065;

/// A position in degrees, north and east positive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
}

/// A named point of the route.
#[derive(Debug, Clone, PartialEq)]
pub struct Waypoint {
    pub ident: String,
    pub position: Position,
}

/// What a flight plan says; an airport is empty when the plan has none.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub departure: String,
    pub destination: String,
    pub cruise_ft: Option<f64>,
    /// The whole route, airports included.
    pub route: Vec<Waypoint>,
}

impl Position {
    /// The great-circle distance to `other`, in nautical miles.
    pub fn distance_nm(self, other: Self) -> f64 {
        let (from, to) = (self.latitude.to_radians(), other.latitude.to_radians());
        let half_latitude = (to - from) / 2.0;
        let half_longitude = (other.longitude - self.longitude).to_radians() / 2.0;
        let h = half_latitude.sin().powi(2) + from.cos() * to.cos() * half_longitude.sin().powi(2);
        2.0 * EARTH_RADIUS_NM * h.sqrt().min(1.0).asin()
    }
}

impl Plan {
    /// Reads the content of a `.PLN` file, or `None` when it names no airport at all.
    pub fn parse(text: &str) -> Option<Self> {
        let departure = element(text, "DepartureID").unwrap_or_default().to_owned();
        let destination = element(text, "DestinationID").unwrap_or_default().to_owned();
        if departure.is_empty() && destination.is_empty() {
            return None;
        }
        let mut route: Vec<Waypoint> = text.split("<ATCWaypoint ").skip(1).filter_map(waypoint).collect();
        let airport = |ident: &str, tag| {
            let position = element(text, tag).and_then(position)?;
            (!ident.is_empty()).then(|| Waypoint {
                ident: ident.to_owned(),
                position,
            })
        };
        // The airports are usually the ends of the route already.
        if route.first().is_none_or(|first| first.ident != departure) {
            route.splice(0..0, airport(&departure, "DepartureLLA"));
        }
        if route.len() < 2 || route.last().is_none_or(|last| last.ident != destination) {
            route.extend(airport(&destination, "DestinationLLA"));
        }
        let cruise_ft = element(text, "CruisingAlt")
            .and_then(|altitude| altitude.parse().ok())
            .filter(|&altitude| altitude > 0.0);
        Some(Self {
            departure,
            destination,
            cruise_ft,
            route,
        })
    }

    /// The length of the route, in nautical miles.
    pub fn length_nm(&self) -> f64 {
        self.route.windows(2).map(|leg| leg[0].position.distance_nm(leg[1].position)).sum()
    }
}

/// The plan of the current flight, read again only when its file changes.
#[derive(Default)]
pub struct PlanFile {
    known: Option<(PathBuf, SystemTime)>,
    plan: Option<Plan>,
}

impl PlanFile {
    /// Follows the plan at `path`, empty for none. Returns whether the file is another one or was saved again.
    pub fn follow(&mut self, path: &str) -> bool {
        let saved = Some(Path::new(path))
            .filter(|path| !path.as_os_str().is_empty())
            .and_then(|path| Some((path, fs::metadata(path).ok()?)))
            .filter(|(_, file)| file.is_file() && file.len() <= MAX_LEN)
            .and_then(|(path, file)| Some((path.to_owned(), file.modified().ok()?)));
        if saved == self.known {
            return false;
        }
        // Lossy: old plans write the degree sign in the Windows code page.
        self.plan = saved
            .as_ref()
            .and_then(|(path, _)| fs::read(path).ok())
            .and_then(|bytes| Plan::parse(&String::from_utf8_lossy(&bytes)));
        self.known = saved;
        true
    }

    /// The plan, when there is a readable one.
    pub fn plan(&self) -> Option<&Plan> {
        self.plan.as_ref()
    }

    /// When the simulator last wrote the file.
    pub fn saved(&self) -> Option<SystemTime> {
        self.known.as_ref().map(|(_, saved)| *saved)
    }
}

fn waypoint(element_text: &str) -> Option<Waypoint> {
    let ident = element_text.split_once("id=\"")?.1.split_once('"')?.0.to_owned();
    let own = element_text.split("</ATCWaypoint>").next()?;
    Some(Waypoint {
        ident,
        position: position(element(own, "WorldPosition")?)?,
    })
}

// The text of the first `<tag>`: the format has no attribute on the ones read here.
fn element<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let start = text.split_once(&format!("<{tag}>"))?.1;
    Some(start.split_once(&format!("</{tag}>"))?.0.trim())
}

// N49° 0' 35.12",E2° 32' 52.40",+000392.00
fn position(text: &str) -> Option<Position> {
    let mut parts = text.split(',');
    let latitude = angle(parts.next()?, 'N', 'S')?;
    let longitude = angle(parts.next()?, 'E', 'W')?;
    (latitude.abs() <= 90.0 && longitude.abs() <= 180.0).then_some(Position { latitude, longitude })
}

fn angle(text: &str, positive: char, negative: char) -> Option<f64> {
    let text = text.trim();
    let sign = match text.chars().next()? {
        c if c == positive => 1.0,
        c if c == negative => -1.0,
        _ => return None,
    };
    let numbers: Vec<f64> = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|part| !part.is_empty())
        .map_while(|part| part.parse().ok())
        .collect();
    match numbers[..] {
        [degrees, minutes, seconds] => Some(sign * (degrees + minutes / 60.0 + seconds / 3_600.0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<SimBase.Document Type="AceXML" version="1,0">
    <FlightPlan.FlightPlan>
        <Title>LFPG to EGLL</Title>
        <FPType>IFR</FPType>
        <CruisingAlt>24000.000</CruisingAlt>
        <DepartureID>LFPG</DepartureID>
        <DepartureLLA>N49° 0' 36.00",E2° 32' 52.80",+000392.00</DepartureLLA>
        <DestinationID>EGLL</DestinationID>
        <DestinationLLA>N51° 28' 12.00",W0° 27' 36.00",+000083.00</DestinationLLA>
        <ATCWaypoint id="LFPG">
            <ATCWaypointType>Airport</ATCWaypointType>
            <WorldPosition>N49° 0' 36.00",E2° 32' 52.80",+000392.00</WorldPosition>
        </ATCWaypoint>
        <ATCWaypoint id="ATREX">
            <ATCWaypointType>Intersection</ATCWaypointType>
            <WorldPosition>N49° 47' 7.00",E2° 22' 7.00",+000000.00</WorldPosition>
        </ATCWaypoint>
        <ATCWaypoint id="EGLL">
            <ATCWaypointType>Airport</ATCWaypointType>
            <WorldPosition>N51° 28' 12.00",W0° 27' 36.00",+000083.00</WorldPosition>
        </ATCWaypoint>
    </FlightPlan.FlightPlan>
</SimBase.Document>"#;

    fn idents(plan: &Plan) -> Vec<&str> {
        plan.route.iter().map(|point| point.ident.as_str()).collect()
    }

    #[test]
    fn reads_a_plan() {
        let plan = Plan::parse(PLAN).unwrap();
        assert_eq!((plan.departure.as_str(), plan.destination.as_str()), ("LFPG", "EGLL"));
        assert_eq!(plan.cruise_ft, Some(24_000.0));
        assert_eq!(idents(&plan), ["LFPG", "ATREX", "EGLL"]);
        let end = plan.route[2].position;
        assert!((end.latitude - 51.47).abs() < 1e-9 && (end.longitude + 0.46).abs() < 1e-9);
        assert!((plan.length_nm() - 194.5).abs() < 1.0, "{}", plan.length_nm());
    }

    #[test]
    fn adds_the_airports_a_route_leaves_out() {
        let without = PLAN
            .replace("ATCWaypoint id=\"LFPG\"", "ATCWaypoint id=\"RWY\"")
            .replace("ATCWaypoint id=\"EGLL\"", "ATCWaypoint id=\"RWY2\"");
        assert_eq!(idents(&Plan::parse(&without).unwrap()), ["LFPG", "RWY", "ATREX", "RWY2", "EGLL"]);
    }

    #[test]
    fn reads_a_flight_without_destination() {
        let text = "<DepartureID>LFPG</DepartureID><DepartureLLA>N49° 0' 36.00\",E2° 32' 52.80\",+0</DepartureLLA><DestinationID></DestinationID>";
        let plan = Plan::parse(text).unwrap();
        assert_eq!(plan.destination, "");
        assert_eq!(idents(&plan), ["LFPG"]);
        assert_eq!(plan.length_nm(), 0.0);
    }

    #[test]
    fn keeps_both_ends_of_a_local_flight() {
        let text = PLAN.replace("EGLL", "LFPG").replace("ATREX", "LFPG");
        assert_eq!(idents(&Plan::parse(&text).unwrap()).len(), 3);
        let direct = "<DepartureID>LFPG</DepartureID><DepartureLLA>N49° 0' 0\",E2° 0' 0\",+0</DepartureLLA>\
            <DestinationID>LFPG</DestinationID><DestinationLLA>N49° 0' 0\",E2° 0' 0\",+0</DestinationLLA>";
        assert_eq!(idents(&Plan::parse(direct).unwrap()), ["LFPG", "LFPG"]);
    }

    #[test]
    fn refuses_what_is_not_a_plan() {
        assert_eq!(Plan::parse(""), None);
        assert_eq!(Plan::parse("<html></html>"), None);
        assert_eq!(position("49.01,2.54"), None);
        assert_eq!(position("N95° 0' 0\",E2° 0' 0\""), None);
    }

    #[test]
    fn follows_the_file() {
        let path = std::env::temp_dir().join(format!("flightdeck-link-{}.pln", std::process::id()));
        fs::write(&path, PLAN).unwrap();
        let mut file = PlanFile::default();
        assert!(file.follow(path.to_str().unwrap()));
        assert!(!file.follow(path.to_str().unwrap()));
        assert_eq!(file.plan().unwrap().destination, "EGLL");
        fs::remove_file(&path).unwrap();
        assert!(file.follow(path.to_str().unwrap()));
        assert_eq!(file.plan(), None);
        assert!(!file.follow(""));
    }
}
