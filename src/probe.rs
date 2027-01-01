//! Follows the simulator, and records what FSUIPC gives when asked to.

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
use crate::details::{Line, columns};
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
#[cfg(windows)]
use crate::voice::Voice;
use crate::words::Words;

/// The record of a flight: a CSV file with a line per second.
pub struct Record<W: Write> {
    out: W,
}

impl<W: Write> Record<W> {
    /// Starts the record in `out` with the names of the columns.
    ///
    /// # Errors
    /// When `out` cannot be written.
    pub fn new(mut out: W) -> io::Result<Self> {
        let names: Vec<&str> = VALUES.iter().map(|value| value.name).chain(DERIVED).collect();
        writeln!(out, "time,status,{},plan_route", names.join(","))?;
        Ok(Self { out })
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
                for text in shown {
                    line.push(',');
                    line.push_str(&quoted(text));
                }
                line.push(',');
                line.push_str(&quoted(route));
            }
            Err(reason) => {
                line.push(',');
                line.push_str(&quoted(reason));
                line.push_str(&",".repeat(VALUES.len() + DERIVED.len() + 1));
            }
        }
        // One write and a flush per line: closing the window loses nothing.
        writeln!(self.out, "{line}")?;
        self.out.flush()
    }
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

/// The name of the file the readings go to, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(String),
    /// As the settings ask.
    Off,
    /// The file cannot be made, for this reason.
    Refused(String),
    /// The file could not take any more, for this reason.
    Stopped(String),
}

impl Target {
    /// The target in the words of the window.
    pub fn told(&self, words: &Words) -> String {
        match self {
            Self::File(name) => name.clone(),
            Self::Off => words.record_off.to_owned(),
            Self::Refused(reason) => (words.folder_refused)(reason),
            Self::Stopped(reason) => (words.record_stopped)(reason),
        }
    }
}

/// Where the readings go: a file, or nowhere.
pub struct Records<W: Write> {
    pub target: Target,
    record: Option<Record<W>>,
}

impl<W: Write> Records<W> {
    /// Records in the file called `name`.
    pub fn into(name: String, record: Record<W>) -> Self {
        Self {
            target: Target::File(name),
            record: Some(record),
        }
    }

    /// Records nothing, as `target` tells.
    pub fn none(target: Target) -> Self {
        Self { target, record: None }
    }

    /// Adds a line, as [`Record::add`]. A full or unplugged disk ends the record, not the flight.
    pub fn add(&mut self, time: Utc, sample: Result<(&[String], &str), &str>) {
        if let Some(Err(error)) = self.record.as_mut().map(|record| record.add(time, sample)) {
            *self = Self::none(Target::Stopped(error.to_string()));
        }
    }
}

fn quoted(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// Reads the simulator every second until `orders` is closed: adds a line to `records`, which an order replaces,
/// tells `board` and `voice` about the flight, and gives `show` the flight summed up, with what writes the two columns of
/// details when asked, in the `words` of the moment.
#[cfg(windows)]
pub fn run<W: Write>(
    mut records: Records<W>,
    orders: &Receiver<Records<W>>,
    board: &Board,
    voice: &Voice,
    words: impl Fn() -> &'static Words,
    show: impl Fn(Summary, &dyn Fn() -> [Vec<Line>; 2]),
) {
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
        let words = words();
        match read {
            Ok(sample) => {
                let new_plan = plan.follow(&sample.plan_path());
                let change = live.observe(now, Some(&Reading::from(&sample)), plan.plan());
                board.publish(&live, change);
                let mut shown = sample.shown();
                shown.extend(texts(&plan, &live));
                let route = plan.plan().filter(|_| new_plan).map(route).unwrap_or_default();
                records.add(Utc::at(now), Ok((&shown, &route)));
                show(Summary::of(&live, words), &|| columns(&records.target.told(words), &shown, &live, words));
            }
            Err(error) => {
                let change = live.observe(now, None, None);
                board.publish(&live, change);
                records.add(Utc::at(now), Err(&error.to_string()));
                show(explain(error, words), &Default::default);
            }
        }
        voice.refresh();
        // After a long wait for an answer, go on from now instead of catching up.
        next = (next + Duration::from_secs(1)).max(Instant::now());
        loop {
            match orders.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(other) => records = other,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

#[cfg(windows)]
fn explain(error: Error, words: &Words) -> Summary {
    let (title, detail) = match error {
        Error::NotRunning => (words.waiting, words.waiting_detail),
        // FSUIPC runs as administrator: Windows keeps other programs away from it.
        Error::AccessDenied => (words.denied, words.denied_detail),
        Error::NoAnswer => (words.loading, words.loading_detail),
        Error::BadAnswer => (words.error, words.refused_detail),
        Error::System(code) => return Summary::message(words.error, &(words.windows_error)(&code.to_string())),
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
    fn quotes_text_that_would_break_a_line() {
        assert_eq!(quoted("A320, \"neo\""), "\"A320, \"\"neo\"\"\"");
        assert_eq!(quoted("A320 neo"), "A320 neo");
    }

    #[test]
    fn stops_recording_when_the_disk_is_full() {
        // Takes the names of the columns, nothing after.
        struct Full(bool);
        impl Write for Full {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.0 { Err(io::ErrorKind::StorageFull.into()) } else { Ok(bytes.len()) }
            }
            fn flush(&mut self) -> io::Result<()> {
                self.0 = true;
                Ok(())
            }
        }
        let mut records = Records::into("vol.csv".to_owned(), Record::new(Full(false)).unwrap());
        records.add(Utc::at(0), Err("not running"));
        assert_eq!(records.target, Target::File("vol.csv".to_owned()));
        records.add(Utc::at(1), Err("not running"));
        assert!(records.record.is_none() && matches!(records.target, Target::Stopped(_)), "{:?}", records.target);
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
