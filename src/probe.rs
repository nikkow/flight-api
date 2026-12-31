//! Records what FSUIPC gives during a flight, to learn which values an aircraft fills.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
#[cfg(windows)]
use std::sync::mpsc::{Receiver, RecvTimeoutError};
#[cfg(windows)]
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use crate::api::board::Board;
use crate::clock::Utc;
use crate::derived::DERIVED;
#[cfg(windows)]
use crate::derived::{route, texts};
#[cfg(windows)]
use crate::fsuipc::{Error, Link};
#[cfg(windows)]
use crate::live::Live;
#[cfg(windows)]
use crate::plan::PlanFile;
#[cfg(windows)]
use crate::reading::Reading;
#[cfg(windows)]
use crate::summary::Summary;
#[cfg(windows)]
use crate::values::Sample;
use crate::values::VALUES;

/// The record of a flight: a CSV file with a line per second, and what was given so far.
pub struct Record<W: Write> {
    out: W,
    given: Vec<bool>,
}

impl<W: Write> Record<W> {
    /// Starts the record in `out` with the names of the columns.
    ///
    /// # Errors
    /// When `out` cannot be written.
    pub fn new(mut out: W) -> io::Result<Self> {
        let names: Vec<&str> = VALUES.iter().map(|value| value.name).chain(DERIVED.iter().map(|(name, _)| *name)).collect();
        writeln!(out, "time,status,{},plan_route", names.join(","))?;
        Ok(Self {
            out,
            given: vec![false; names.len()],
        })
    }

    /// Adds a line: the texts of [`VALUES`] then [`DERIVED`] and the route, or why there are none.
    ///
    /// # Errors
    /// When the line cannot be written.
    pub fn add(&mut self, time: Utc, sample: Result<(&[String], &str), &str>) -> io::Result<()> {
        let mut line = time.iso();
        match sample {
            Ok((shown, route)) => {
                line.push_str(",ok");
                for (index, text) in shown.iter().enumerate() {
                    self.given[index] |= is_given(index, text);
                    line.push(',');
                    line.push_str(&quoted(text));
                }
                line.push(',');
                line.push_str(&quoted(route));
            }
            Err(reason) => {
                line.push(',');
                line.push_str(&quoted(reason));
                line.push_str(&",".repeat(self.given.len() + 1));
            }
        }
        // One write and a flush per line: closing the window loses nothing.
        writeln!(self.out, "{line}")?;
        self.out.flush()
    }

    /// For each column, whether it was given at least once since the start.
    pub fn given(&self) -> &[bool] {
        &self.given
    }
}

fn is_given(index: usize, text: &str) -> bool {
    VALUES.get(index).map_or(!text.is_empty(), |value| value.is_given(text))
}

/// Creates the record of a flight in `folder`, named after the current time.
///
/// # Errors
/// When the file cannot be created or written.
pub fn create(folder: &Path) -> io::Result<(String, Record<File>)> {
    let name = format!("vol-{}.csv", Utc::now().compact());
    let record = Record::new(File::create_new(folder.join(&name))?)?;
    Ok((name, record))
}

fn quoted(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// Reads the simulator every second until `stop` is closed: adds a line to `record`, tells `board` about the
/// flight, and gives `show` the flight summed up, with what writes the two columns of details when asked.
///
/// # Errors
/// When the record cannot be written.
#[cfg(windows)]
pub fn run<W: Write>(
    file: &str,
    mut record: Record<W>,
    stop: &Receiver<()>,
    board: &Board,
    show: impl Fn(Summary, &dyn Fn() -> [String; 2]),
) -> io::Result<()> {
    let ranges: Vec<_> = VALUES.iter().map(|value| value.range()).collect();
    let mut link: Option<Link> = None;
    let mut plan = PlanFile::default();
    let mut live = Live::default();
    let mut next = Instant::now();
    loop {
        let read = match link.take() {
            Some(open) => Ok(open),
            None => Link::open(),
        }
        .and_then(|mut open| {
            let bytes = open.read(&ranges)?;
            link = Some(open);
            Ok(Sample(bytes))
        });
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        match read {
            Ok(sample) => {
                let new_plan = plan.follow(&sample.plan_path());
                let change = live.observe(now, Some(&Reading::from(&sample)), plan.plan());
                board.publish(&live, change);
                let mut shown = sample.shown();
                shown.extend(texts(&plan, &live));
                let route = plan.plan().filter(|_| new_plan).map(route).unwrap_or_default();
                record.add(Utc::at(now), Ok((&shown, &route)))?;
                show(Summary::of(&live), &|| describe(file, &shown, record.given()));
            }
            Err(error) => {
                let change = live.observe(now, None, None);
                board.publish(&live, change);
                record.add(Utc::at(now), Err(&error.to_string()))?;
                show(explain(error), &|| [format!("Fichier : {file}"), String::new()]);
            }
        }
        // After a long wait for an answer, go on from now instead of catching up.
        next = (next + Duration::from_secs(1)).max(Instant::now());
        if stop.recv_timeout(next.saturating_duration_since(Instant::now())) != Err(RecvTimeoutError::Timeout) {
            return Ok(());
        }
    }
}

// Every value has its line, always at the same place, to be compared with the cockpit:
// the aircraft on the left, the flight on the right.
#[cfg(any(windows, test))]
fn describe(file: &str, shown: &[String], given: &[bool]) -> [String; 2] {
    const LONGEST: usize = 38;
    let first_of_flight = VALUES.iter().position(|value| value.optional).unwrap_or(VALUES.len());
    let mut columns = [format!("Fichier : {file}\n\n"), String::new()];
    let labels = VALUES.iter().map(|value| value.label).chain(DERIVED.iter().map(|(_, label)| *label));
    for (index, (label, text)) in labels.zip(shown).enumerate() {
        let text: String = if is_given(index, text) {
            text.chars().take(LONGEST).collect()
        } else if given[index] {
            "vide".to_owned()
        } else {
            "jamais reçu".to_owned()
        };
        columns[usize::from(index >= first_of_flight)].push_str(&format!("{label:<28}{text}\n"));
    }
    columns
}

#[cfg(windows)]
fn explain(error: Error) -> Summary {
    let (title, detail) = match error {
        Error::NotRunning => ("En attente", "Lancez Flight Simulator et FSUIPC7."),
        // FSUIPC runs as administrator: Windows keeps other programs away from it.
        Error::AccessDenied => ("Accès refusé", "Lancez ce programme en administrateur."),
        Error::NoAnswer => ("Chargement", "FSUIPC7 ne répond pas encore."),
        Error::BadAnswer => ("Erreur", "FSUIPC7 a refusé la demande."),
        Error::System(code) => return Summary::message("Erreur", &format!("Erreur Windows {code}.")),
    };
    Summary::message(title, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLUMNS: usize = VALUES.len() + DERIVED.len();

    fn sample(destination: &str) -> Vec<String> {
        let mut shown: Vec<String> = VALUES
            .iter()
            .map(|value| if value.name == "destination" { destination } else { "0" }.to_owned())
            .collect();
        shown.resize(COLUMNS, String::new());
        shown
    }

    fn given(record: &Record<Vec<u8>>, name: &str) -> bool {
        record.given()[VALUES.iter().position(|value| value.name == name).unwrap()]
    }

    #[test]
    fn writes_a_line_per_sample_with_every_column() {
        let mut out = Vec::new();
        let mut record = Record::new(&mut out).unwrap();
        record.add(Utc::at(0), Ok((&sample("LFPG"), "LFPG 49 2;EGLL 51 0"))).unwrap();
        record.add(Utc::at(1), Err("FSUIPC is not running")).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].ends_with(",phase,plan_route"));
        assert!(lines[1].starts_with("1970-01-01T00:00:00Z,ok,0,"));
        assert!(lines[1].ends_with(",LFPG 49 2;EGLL 51 0"));
        assert!(lines[2].starts_with("1970-01-01T00:00:01Z,FSUIPC is not running,,"));
        for line in lines {
            assert_eq!(line.split(',').count(), COLUMNS + 3);
        }
    }

    #[test]
    fn remembers_what_was_given_once() {
        let mut record = Record::new(Vec::new()).unwrap();
        record.add(Utc::at(0), Ok((&sample(""), ""))).unwrap();
        assert!(!given(&record, "destination"));
        record.add(Utc::at(1), Ok((&sample("LFPG"), ""))).unwrap();
        record.add(Utc::at(2), Ok((&sample(""), ""))).unwrap();
        assert!(given(&record, "destination"));
        assert!(!given(&record, "ete_s"));
        assert!(!record.given()[COLUMNS - 1]);
    }

    #[test]
    fn quotes_text_that_would_break_a_line() {
        assert_eq!(quoted("A320, \"neo\""), "\"A320, \"\"neo\"\"\"");
        assert_eq!(quoted("A320 neo"), "A320 neo");
    }

    #[test]
    fn shows_every_value_on_its_line() {
        let mut before = vec![false; COLUMNS];
        before[VALUES.iter().position(|value| value.name == "flight_number").unwrap()] = true;
        let mut shown = sample("LFPG");
        shown[COLUMNS - 1] = "climb".to_owned();
        let [aircraft, flight] = describe("vol.csv", &shown, &before);
        assert_eq!(aircraft.lines().count() + flight.lines().count(), COLUMNS + 2);
        assert!(aircraft.contains("Au sol (1 = oui)            0\n"));
        assert!(flight.contains("Destination FSUIPC          LFPG\n"));
        assert!(flight.contains("Temps restant FSUIPC (s)    jamais reçu\n"));
        assert!(flight.contains("Numéro de vol               vide\n"));
        assert!(flight.contains("Phase                       climb\n"));
    }

    #[test]
    fn keeps_labels_apart_from_values() {
        let labels = VALUES.iter().map(|value| value.label).chain(DERIVED.iter().map(|(_, label)| *label));
        assert!(labels.into_iter().all(|label| label.chars().count() < 28));
    }

    #[test]
    fn creates_a_file_named_after_the_time() {
        let folder = std::env::temp_dir();
        let (name, _) = create(&folder).unwrap();
        let path = folder.join(&name);
        let header = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(name.starts_with("vol-2") && name.ends_with(".csv"));
        assert!(header.starts_with("time,status,latitude,"));
    }
}
