//! Names aircraft for people: the simulator gives a livery's name and an ICAO type code.

/// ICAO type codes and names, sorted by code: airliners, and light aircraft common in the simulator.
const TYPES: &[(&str, &str)] = &[
    ("A20N", "Airbus A320neo"),
    ("A21N", "Airbus A321neo"),
    ("A306", "Airbus A300-600"),
    ("A310", "Airbus A310"),
    ("A318", "Airbus A318"),
    ("A319", "Airbus A319"),
    ("A320", "Airbus A320"),
    ("A321", "Airbus A321"),
    ("A332", "Airbus A330-200"),
    ("A333", "Airbus A330-300"),
    ("A337", "Airbus Beluga XL"),
    ("A338", "Airbus A330-800neo"),
    ("A339", "Airbus A330-900neo"),
    ("A342", "Airbus A340-200"),
    ("A343", "Airbus A340-300"),
    ("A345", "Airbus A340-500"),
    ("A346", "Airbus A340-600"),
    ("A359", "Airbus A350-900"),
    ("A35K", "Airbus A350-1000"),
    ("A388", "Airbus A380-800"),
    ("AT45", "ATR 42-500"),
    ("AT46", "ATR 42-600"),
    ("AT72", "ATR 72"),
    ("AT75", "ATR 72-500"),
    ("AT76", "ATR 72-600"),
    ("B190", "Beechcraft 1900"),
    ("B350", "Beechcraft King Air 350"),
    ("B37M", "Boeing 737 MAX 7"),
    ("B38M", "Boeing 737 MAX 8"),
    ("B39M", "Boeing 737 MAX 9"),
    ("B3XM", "Boeing 737 MAX 10"),
    ("B461", "BAe 146-100"),
    ("B462", "BAe 146-200"),
    ("B463", "BAe 146-300"),
    ("B703", "Boeing 707"),
    ("B712", "Boeing 717"),
    ("B722", "Boeing 727-200"),
    ("B732", "Boeing 737-200"),
    ("B733", "Boeing 737-300"),
    ("B734", "Boeing 737-400"),
    ("B735", "Boeing 737-500"),
    ("B736", "Boeing 737-600"),
    ("B737", "Boeing 737-700"),
    ("B738", "Boeing 737-800"),
    ("B739", "Boeing 737-900"),
    ("B742", "Boeing 747-200"),
    ("B744", "Boeing 747-400"),
    ("B748", "Boeing 747-8"),
    ("B752", "Boeing 757-200"),
    ("B753", "Boeing 757-300"),
    ("B762", "Boeing 767-200"),
    ("B763", "Boeing 767-300"),
    ("B764", "Boeing 767-400"),
    ("B772", "Boeing 777-200"),
    ("B773", "Boeing 777-300"),
    ("B77L", "Boeing 777-200LR"),
    ("B77W", "Boeing 777-300ER"),
    ("B788", "Boeing 787-8"),
    ("B789", "Boeing 787-9"),
    ("B78X", "Boeing 787-10"),
    ("BCS1", "Airbus A220-100"),
    ("BCS3", "Airbus A220-300"),
    ("BE58", "Beechcraft Baron 58"),
    ("C152", "Cessna 152"),
    ("C172", "Cessna 172"),
    ("C208", "Cessna 208 Caravan"),
    ("C25C", "Cessna Citation CJ4"),
    ("C700", "Cessna Citation Longitude"),
    ("CONC", "Concorde"),
    ("CRJ2", "Bombardier CRJ200"),
    ("CRJ7", "Bombardier CRJ700"),
    ("CRJ9", "Bombardier CRJ900"),
    ("CRJX", "Bombardier CRJ1000"),
    ("DA40", "Diamond DA40"),
    ("DA62", "Diamond DA62"),
    ("DC10", "McDonnell Douglas DC-10"),
    ("DC3", "Douglas DC-3"),
    ("DC6", "Douglas DC-6"),
    ("DH8D", "Dash 8 Q400"),
    ("DHC6", "Twin Otter"),
    ("DR40", "Robin DR400"),
    ("E135", "Embraer ERJ-135"),
    ("E145", "Embraer ERJ-145"),
    ("E170", "Embraer E170"),
    ("E190", "Embraer E190"),
    ("E195", "Embraer E195"),
    ("E290", "Embraer E190-E2"),
    ("E295", "Embraer E195-E2"),
    ("E75L", "Embraer E175"),
    ("E75S", "Embraer E175"),
    ("F100", "Fokker 100"),
    ("F28", "Fokker F28"),
    ("F70", "Fokker 70"),
    ("L101", "Lockheed TriStar"),
    ("MD11", "McDonnell Douglas MD-11"),
    ("MD82", "McDonnell Douglas MD-82"),
    ("MD83", "McDonnell Douglas MD-83"),
    ("MD88", "McDonnell Douglas MD-88"),
    ("PC12", "Pilatus PC-12"),
    ("RJ1H", "Avro RJ100"),
    ("RJ85", "Avro RJ85"),
    ("SF34", "Saab 340"),
    ("SR22", "Cirrus SR22"),
    ("TBM9", "Daher TBM 930"),
];

/// The code and name of the type in `model`, or `None` when it holds none we know.
///
/// The simulator's own aircraft wrap the code: `ATCCOM.AC_MODEL_A20N.0.text`.
pub fn known_type(model: &str) -> Option<(&'static str, &'static str)> {
    model.split(|character: char| !character.is_ascii_alphanumeric()).find_map(|part| {
        let code = part.to_ascii_uppercase();
        let index = TYPES.binary_search_by(|(known, _)| (*known).cmp(&code)).ok()?;
        Some(TYPES[index])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_type() {
        assert_eq!(known_type("B78X"), Some(("B78X", "Boeing 787-10")));
        assert_eq!(known_type("DR40"), Some(("DR40", "Robin DR400")));
        assert_eq!(known_type("a20n"), Some(("A20N", "Airbus A320neo")));
        assert_eq!(known_type("TT:ATCCOM.AC_MODEL_A20N"), Some(("A20N", "Airbus A320neo")));
        assert_eq!(known_type("ATCCOM.AC_MODEL C172.0.text"), Some(("C172", "Cessna 172")));
    }

    #[test]
    fn makes_nothing_up() {
        assert_eq!(known_type(""), None);
        assert_eq!(known_type("ZZZZ"), None);
        assert_eq!(known_type("A20NX"), None);
    }

    #[test]
    fn finds_every_type() {
        assert!(TYPES.is_sorted_by(|a, b| a.0 < b.0));
    }
}
