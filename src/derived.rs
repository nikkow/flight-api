//! What is worked out from the values read, as the record and the window write it.

use crate::clock::Utc;
use crate::live::Live;
use crate::plan::{Plan, PlanFile};

/// Column names in the record, and what the window calls them. The route is only recorded.
pub const DERIVED: [(&str, &str); 8] = [
    ("plan_departure", "Départ (plan)"),
    ("plan_destination", "Destination (plan)"),
    ("plan_waypoints", "Points du plan"),
    ("plan_cruise_ft", "Croisière prévue (ft)"),
    ("plan_saved", "Plan enregistré (UTC)"),
    ("distance_left_nm", "Distance restante (NM)"),
    ("minutes_left", "Temps restant calculé (min)"),
    ("phase", "Phase"),
];

/// A text for each of [`DERIVED`], empty when unknown. The plan is the one loaded, even another flight's.
pub fn texts(file: &PlanFile, live: &Live) -> [String; DERIVED.len()] {
    let plan = file.plan();
    let number = |value: Option<f64>| value.map(|value| format!("{value:.0}")).unwrap_or_default();
    [
        plan.map(|plan| plan.departure.clone()).unwrap_or_default(),
        plan.map(|plan| plan.destination.clone()).unwrap_or_default(),
        plan.map(|plan| plan.route.len().to_string()).unwrap_or_default(),
        number(plan.and_then(|plan| plan.cruise_ft)),
        file.saved().map(|saved| Utc::from(saved).iso()).unwrap_or_default(),
        number(live.distance_nm()),
        number(live.minutes()),
        live.flight().map(|flight| flight.phase.name().to_owned()).unwrap_or_default(),
    ]
}

/// The route in one text: `ident latitude longitude` for each point, `;` between them.
pub fn route(plan: &Plan) -> String {
    let points: Vec<String> = plan
        .route
        .iter()
        .map(|point| format!("{} {:.5} {:.5}", point.ident, point.position.latitude, point.position.longitude))
        .collect();
    points.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::tests::parked;

    #[test]
    fn writes_the_plan_and_the_flight() {
        let path = std::env::temp_dir().join(format!("flightdeck-link-derived-{}.pln", std::process::id()));
        let text = "<DepartureID>LFPG</DepartureID><DepartureLLA>N49° 0' 36\",E2° 32' 52.8\",+0</DepartureLLA>\
            <DestinationID>EGLL</DestinationID><DestinationLLA>N51° 28' 12\",W0° 27' 36\",+0</DestinationLLA>";
        std::fs::write(&path, text).unwrap();
        let mut file = PlanFile::default();
        file.follow(path.to_str().unwrap());
        std::fs::remove_file(path).unwrap();
        let mut live = Live::default();
        assert_eq!(texts(&file, &live)[5..], ["", "", ""]);
        live.observe(0, Some(&parked()), file.plan());
        let texts = texts(&file, &live);
        assert_eq!(texts[..4], ["LFPG", "EGLL", "2", ""]);
        assert!(!texts[5].is_empty() && !texts[6].is_empty());
        assert_eq!(texts[7], "gate");
        assert_eq!(route(file.plan().unwrap()), "LFPG 49.01000 2.54800;EGLL 51.47000 -0.46000");
    }
}
