//! Names airports, large and small, from their code.

/// One `CODE name` per line, sorted by code. `data/airports.py` writes it.
const AIRPORTS: &str = include_str!("../data/airports.txt");

/// The name of the airport with this code, or `None` when it is unknown.
pub fn airport_name(code: &str) -> Option<&'static str> {
    let bytes = AIRPORTS.as_bytes();
    let (mut low, mut high) = (0, AIRPORTS.len());
    // Both ends always sit at the start of a line.
    while low < high {
        let middle = low + (high - low) / 2;
        let start = bytes[low..middle].iter().rposition(|&byte| byte == b'\n').map_or(low, |at| low + at + 1);
        let end = bytes[middle..high].iter().position(|&byte| byte == b'\n').map_or(high, |at| middle + at + 1);
        let (known, name) = AIRPORTS[start..end].trim_end().split_once(' ')?;
        match known.cmp(code) {
            std::cmp::Ordering::Equal => return Some(name),
            std::cmp::Ordering::Less => low = end,
            std::cmp::Ordering::Greater => high = start,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_large_and_small_airports() {
        assert_eq!(airport_name("LFPG"), Some("Charles de Gaulle"));
        assert_eq!(airport_name("EGCC"), Some("Manchester"));
        assert_eq!(airport_name("LFPN"), Some("Toussus-le-Noble"));
    }

    #[test]
    fn makes_nothing_up() {
        for code in ["", " ", "0", "LFP", "LFPGX", "ZZZZZZZZZ", "é"] {
            assert_eq!(airport_name(code), None, "{code}");
        }
    }

    #[test]
    fn finds_every_airport() {
        for line in AIRPORTS.lines() {
            let (code, name) = line.split_once(' ').unwrap();
            assert_eq!(airport_name(code), Some(name));
        }
    }
}
