//! What is read from FSUIPC, and how each value is stored there.

use std::path::Path;

use crate::fsuipc::wire::Range;

const TWO_POW_32: f64 = 4_294_967_296.0;

/// How a value is stored at its offset. Integers are little-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Whole number on 1 byte.
    U8,
    /// Whole number on 2 bytes.
    U16,
    /// Signed whole number on 4 bytes.
    I32,
    /// Floating point number on 8 bytes.
    F64,
    /// Latitude in FS units on 8 bytes, to degrees.
    Latitude,
    /// Longitude in FS units on 8 bytes, to degrees.
    Longitude,
    /// Metres with a 32-bit fraction on 8 bytes, to feet.
    Altitude,
    /// Fraction of a turn on 4 bytes, to degrees.
    Heading,
    /// 65536 × metres per second on 4 bytes, to knots.
    Speed,
    /// 256 × metres per second, signed, on 4 bytes, to feet per minute.
    VerticalSpeed,
    /// 256 × the simulation rate on 2 bytes.
    Rate,
    /// Hour then minute, 1 byte each.
    HourMinute,
    /// Text ending with a zero, or filling the given length.
    Text(usize),
    /// A 256-byte file path, of which only the file name is kept: the folders name the Windows user.
    FileName,
    /// The same path: whether the file can be found from here.
    FileFound,
}

/// A value of the simulator: its names, where FSUIPC keeps it, and how.
#[derive(Debug, Clone, Copy)]
pub struct Value {
    /// The column's name in the record.
    pub name: &'static str,
    /// What the window calls it.
    pub label: &'static str,
    pub offset: u16,
    pub kind: Kind,
    /// Empty or zero means that the simulator does not give it.
    pub optional: bool,
}

const fn value(name: &'static str, label: &'static str, offset: u16, kind: Kind) -> Value {
    Value {
        name,
        label,
        offset,
        kind,
        optional: false,
    }
}

const fn optional(name: &'static str, label: &'static str, offset: u16, kind: Kind) -> Value {
    Value {
        name,
        label,
        offset,
        kind,
        optional: true,
    }
}

/// Offsets from FSUIPC's own status documents, checked against the MSFS 2020 list.
pub const VALUES: &[Value] = &[
    value("latitude", "Latitude (°)", 0x0560, Kind::Latitude),
    value("longitude", "Longitude (°)", 0x0568, Kind::Longitude),
    value("altitude_ft", "Altitude (ft)", 0x0570, Kind::Altitude),
    value("ground_speed_kt", "Vitesse sol (kt)", 0x02B4, Kind::Speed),
    value("vertical_speed_fpm", "Vitesse verticale (ft/min)", 0x02C8, Kind::VerticalSpeed),
    value("heading_deg", "Cap vrai (°)", 0x0580, Kind::Heading),
    value("on_ground", "Au sol (1 = oui)", 0x0366, Kind::U16),
    value("parking_brake", "Frein de parking (0 = non)", 0x0BC8, Kind::U16),
    value("engine_1", "Moteur 1 (1 = en marche)", 0x0894, Kind::U16),
    value("engine_2", "Moteur 2", 0x092C, Kind::U16),
    value("engine_3", "Moteur 3", 0x09C4, Kind::U16),
    value("engine_4", "Moteur 4", 0x0A5C, Kind::U16),
    value("main_menu", "Menu principal (1 = oui)", 0x062B, Kind::U8),
    value("not_ready", "Chargement (0 = fini)", 0x3364, Kind::U8),
    value("in_menu", "Dans un menu (0 = non)", 0x3365, Kind::U8),
    value("pause", "Pause (0 = non)", 0x0264, Kind::U16),
    value("sim_rate", "Vitesse de simulation", 0x0C1A, Kind::Rate),
    value("sim_local_time", "Heure locale du simulateur", 0x0238, Kind::HourMinute),
    value("sim_utc_time", "Heure UTC du simulateur", 0x023B, Kind::HourMinute),
    optional("title", "Avion", 0x3D00, Kind::Text(256)),
    optional("model", "Modèle", 0x3500, Kind::Text(24)),
    optional("type", "Type", 0x3160, Kind::Text(24)),
    optional("airline", "Compagnie", 0x3148, Kind::Text(24)),
    optional("flight_number", "Numéro de vol", 0x3130, Kind::Text(12)),
    optional("destination", "Destination FSUIPC", 0x6137, Kind::Text(5)),
    optional("ete_s", "Temps restant FSUIPC (s)", 0x6198, Kind::I32),
    optional("eta_s", "Heure d'arrivée (s)", 0x619C, Kind::I32),
    optional("route_length_m", "Longueur de la route (m)", 0x61A0, Kind::F64),
    optional("waypoint_count", "Nombre de points", 0x6120, Kind::I32),
    optional("waypoint_index", "Point en cours", 0x616C, Kind::I32),
    optional("next_waypoint", "Prochain point", 0x60A4, Kind::Text(6)),
    optional("next_waypoint_ete_s", "Prochain point dans (s)", 0x60E4, Kind::I32),
    optional("next_waypoint_latitude", "Prochain point, latitude", 0x60AC, Kind::F64),
    optional("next_waypoint_longitude", "Prochain point, longitude", 0x60B4, Kind::F64),
    optional("plan_file", "Plan chargé dans MSFS", 0x0130, Kind::FileName),
    optional("plan_file_found", "Fichier du plan trouvé", 0x0130, Kind::FileFound),
];

impl Kind {
    fn len(self) -> usize {
        match self {
            Kind::U8 => 1,
            Kind::U16 | Kind::Rate | Kind::HourMinute => 2,
            Kind::I32 | Kind::Heading | Kind::Speed | Kind::VerticalSpeed => 4,
            Kind::F64 | Kind::Latitude | Kind::Longitude | Kind::Altitude => 8,
            Kind::Text(len) => len,
            Kind::FileName | Kind::FileFound => 256,
        }
    }
}

impl Value {
    /// The range to ask FSUIPC for.
    pub fn range(&self) -> Range {
        Range {
            offset: self.offset,
            len: self.kind.len(),
        }
    }

    /// The raw `bytes` read at the offset as a number, in the unit of the name. `None` for a text or a time.
    ///
    /// # Panics
    /// When `bytes` is not as long as [`Value::range`] says.
    pub fn number(&self, bytes: &[u8]) -> Option<f64> {
        Some(match self.kind {
            Kind::U8 => f64::from(bytes[0]),
            Kind::U16 => f64::from(u16(bytes)),
            Kind::I32 => f64::from(i32(bytes)),
            Kind::F64 => f64::from_le_bytes(array(bytes)),
            Kind::Latitude => i64(bytes) * 90.0 / (10_001_750.0 * TWO_POW_32),
            Kind::Longitude => i64(bytes) * 360.0 / (TWO_POW_32 * TWO_POW_32),
            Kind::Altitude => i64(bytes) / TWO_POW_32 * 3.280_84,
            Kind::Heading => f64::from(u32::from_le_bytes(array(bytes))) * 360.0 / TWO_POW_32,
            Kind::Speed => f64::from(i32(bytes)) / 65_536.0 * 1.943_844,
            Kind::VerticalSpeed => f64::from(i32(bytes)) / 256.0 * 60.0 * 3.280_84,
            Kind::Rate => f64::from(u16(bytes)) / 256.0,
            Kind::HourMinute | Kind::Text(_) | Kind::FileName | Kind::FileFound => return None,
        })
    }

    /// Writes the raw `bytes` read at the offset as text.
    ///
    /// # Panics
    /// When `bytes` is not as long as [`Value::range`] says.
    pub fn show(&self, bytes: &[u8]) -> String {
        if let Some(number) = self.number(bytes) {
            return match self.kind {
                Kind::Latitude | Kind::Longitude => format!("{number:.6}"),
                Kind::Altitude | Kind::VerticalSpeed => format!("{number:.0}"),
                Kind::Heading | Kind::Speed => format!("{number:.1}"),
                _ => number.to_string(),
            };
        }
        match self.kind {
            Kind::HourMinute => format!("{:02}:{:02}", bytes[0], bytes[1]),
            Kind::FileName => text(bytes).rsplit(['\\', '/']).next().unwrap_or_default().to_owned(),
            Kind::FileFound => match text(bytes) {
                path if path.is_empty() => String::new(),
                path => if Path::new(&path).is_file() { "yes" } else { "no" }.to_owned(),
            },
            _ => text(bytes),
        }
    }

    /// Whether `shown`, from [`Value::show`], tells something rather than an empty default.
    pub fn is_given(&self, shown: &str) -> bool {
        !self.optional || !(shown.is_empty() || shown == "0")
    }
}

/// Everything read in one exchange, in the order of [`VALUES`].
pub struct Sample(pub Vec<Vec<u8>>);

impl Sample {
    /// Every value as text.
    pub fn shown(&self) -> Vec<String> {
        VALUES.iter().zip(&self.0).map(|(value, bytes)| value.show(bytes)).collect()
    }

    /// The number called `name`.
    ///
    /// # Panics
    /// When [`VALUES`] has no such number.
    pub fn number(&self, name: &str) -> f64 {
        let (value, bytes) = self.find(name);
        value.number(bytes).unwrap_or_else(|| panic!("{name} is not a number"))
    }

    /// The text called `name`.
    ///
    /// # Panics
    /// When [`VALUES`] has no such value.
    pub fn text(&self, name: &str) -> String {
        let (value, bytes) = self.find(name);
        value.show(bytes)
    }

    /// The whole path of the flight plan, not to be shown: its folders name the Windows user.
    pub fn plan_path(&self) -> String {
        text(self.find("plan_file").1)
    }

    fn find(&self, name: &str) -> (&Value, &[u8]) {
        let index = VALUES
            .iter()
            .position(|value| value.name == name)
            .unwrap_or_else(|| panic!("no value called {name}"));
        (&VALUES[index], &self.0[index])
    }
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    bytes.try_into().expect("as many bytes as asked for")
}

fn u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes(array(bytes))
}

fn i32(bytes: &[u8]) -> i32 {
    i32::from_le_bytes(array(bytes))
}

fn i64(bytes: &[u8]) -> f64 {
    i64::from_le_bytes(array(bytes)) as f64
}

// Windows code page or UTF-8, depending on the aircraft: anything unreadable is replaced.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(name: &str, bytes: &[u8]) -> String {
        let value = VALUES.iter().find(|value| value.name == name).unwrap();
        assert_eq!(value.range().len, bytes.len(), "{name}");
        value.show(bytes)
    }

    #[test]
    fn converts_a_position() {
        // Paris: 48.8566 N, 2.3522 E. New York: 73.9857 W.
        let latitude = (48.8566 * 10_001_750.0 * TWO_POW_32 / 90.0) as i64;
        let longitude = |degrees: f64| (degrees * TWO_POW_32 * TWO_POW_32 / 360.0) as i64;
        assert_eq!(show("latitude", &latitude.to_le_bytes()), "48.856600");
        assert_eq!(show("latitude", &(-latitude).to_le_bytes()), "-48.856600");
        assert_eq!(show("longitude", &longitude(2.3522).to_le_bytes()), "2.352200");
        assert_eq!(show("longitude", &longitude(-73.9857).to_le_bytes()), "-73.985700");
    }

    #[test]
    fn converts_movement() {
        assert_eq!(show("altitude_ft", &(10_668_i64 << 32).to_le_bytes()), "35000");
        assert_eq!(show("ground_speed_kt", &(100 * 65_536_i32).to_le_bytes()), "194.4");
        assert_eq!(show("vertical_speed_fpm", &(-5 * 256_i32).to_le_bytes()), "-984");
        assert_eq!(show("heading_deg", &0xC000_0000_u32.to_le_bytes()), "270.0");
        assert_eq!(show("sim_rate", &512_u16.to_le_bytes()), "2");
        assert_eq!(show("sim_local_time", &[7, 5]), "07:05");
    }

    #[test]
    fn reads_text_up_to_the_zero() {
        assert_eq!(show("destination", b"LFPG\0"), "LFPG");
        assert_eq!(show("destination", b"LFPGX"), "LFPGX");
        assert_eq!(show("destination", &[0; 5]), "");
        assert_eq!(show("next_waypoint", b"OK\0old"), "OK");
    }

    #[test]
    fn keeps_the_windows_user_out_of_the_plan() {
        let mut path = [0; 256];
        let full = br"C:\Users\someone\AppData\LFPGEGLL.PLN";
        path[..full.len()].copy_from_slice(full);
        assert_eq!(show("plan_file", &path), "LFPGEGLL.PLN");
        assert_eq!(show("plan_file_found", &path), "no");
        assert_eq!(show("plan_file_found", &[0; 256]), "");
    }

    #[test]
    fn tells_an_empty_value_from_a_given_one() {
        let ete = VALUES.iter().find(|value| value.name == "ete_s").unwrap();
        assert!(!ete.is_given("0"));
        assert!(ete.is_given("5400"));
        assert!(VALUES[0].is_given("0"));
    }

    #[test]
    fn fits_in_one_exchange() {
        let total: usize = VALUES.iter().map(|value| value.range().len + 16).sum();
        assert!(total + 4 < crate::fsuipc::wire::BUFFER_LEN);
    }
}
