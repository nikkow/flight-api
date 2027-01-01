//! What runs behind the window, and follows the settings without a restart: the server and the records.

use std::env;
use std::fs::File;
use std::io;
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::api::board::Board;
use crate::api::server::Server;
use crate::probe::{self, Records, Target};
use crate::settings::{self, Settings};
use crate::voice::Voice;
use crate::words::Words;

pub struct Program {
    path: PathBuf,
    settings: Settings,
    board: Arc<Board>,
    voice: Arc<Voice>,
    /// `None` while the port is taken by another program.
    server: Option<Server>,
    /// Closed with the program, which ends the reading of the simulator.
    orders: Sender<Records<File>>,
}

/// What the thread that reads the simulator needs.
pub struct Reading {
    pub records: Records<File>,
    pub orders: Receiver<Records<File>>,
}

impl Program {
    /// Starts with the settings at `path`. What does not work is told, and the rest goes on.
    ///
    /// # Errors
    /// When the settings cannot be read.
    pub fn start(path: PathBuf, board: Arc<Board>, voice: Arc<Voice>) -> io::Result<(Self, Reading, Option<String>)> {
        let settings = Settings::load(&path, settings::random)?;
        let (records, problem) = records_or_none(&settings);
        // Told by the window, in place of the address.
        let server = serve(&settings, &board, &voice).ok();
        voice.follow(settings.voice());
        let (sender, orders) = channel();
        let program = Self {
            path,
            settings,
            board,
            voice,
            server,
            orders: sender,
        };
        Ok((program, Reading { records, orders }, problem))
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The words of the language in use.
    pub fn words(&self) -> &'static Words {
        self.settings.spoken().words()
    }

    /// Follows `new` from now on, and keeps it for the next starts.
    ///
    /// # Errors
    /// Why it cannot, in the words of the window. Nothing is then changed.
    pub fn apply(&mut self, new: Settings) -> Result<(), String> {
        let is_served = self.server.is_some() && new.port == self.settings.port;
        let words = self.words();
        let server = if is_served {
            None
        } else {
            Some(serve(&new, &self.board, &self.voice).map_err(|_| (words.port_taken)(&new.port.to_string()))?)
        };
        new.save(&self.path).map_err(|error| (words.not_saved)(&error.to_string()))?;
        if (new.records, &new.folder) != (self.settings.records, &self.settings.folder) {
            let records = records(&new).map_err(|target| {
                let _ = self.settings.save(&self.path);
                target.told(words)
            })?;
            // Closed only when the reading has ended, and the program with it.
            let _ = self.orders.send(records);
        }
        if server.is_some() {
            self.server = server;
        } else if let Some(server) = &self.server {
            server.admit(new.access());
        }
        if new.voice() != self.settings.voice() {
            self.voice.follow(new.voice());
        }
        self.settings = new;
        Ok(())
    }

    /// Where the clients find the flight.
    ///
    /// # Errors
    /// Why they cannot, in the words of the window.
    pub fn address(&self) -> Result<String, String> {
        let (port, words) = (self.settings.port, self.words());
        match local_address() {
            _ if self.server.is_none() => Err((words.api_port_taken)(&port.to_string())),
            Some(address) => Ok(format!("http://{address}:{port}")),
            None => Err((words.off_network)(&port.to_string())),
        }
    }
}

/// Where the records go.
///
/// # Errors
/// When Windows does not tell where the program is.
pub fn folder(settings: Option<&Settings>) -> io::Result<PathBuf> {
    if let Some(folder) = settings.and_then(|settings| settings.folder.as_ref()) {
        return Ok(PathBuf::from(folder));
    }
    let program = env::current_exe()?;
    program.parent().map(Path::to_path_buf).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

/// The records `settings` ask for. When they cannot be made, none, and why.
pub fn records_or_none(settings: &Settings) -> (Records<File>, Option<String>) {
    match records(settings) {
        Ok(records) => (records, None),
        Err(target) => {
            let problem = target.told(settings.spoken().words());
            (Records::none(target), Some(problem))
        }
    }
}

fn records(settings: &Settings) -> Result<Records<File>, Target> {
    if !settings.records {
        return Ok(Records::none(Target::Off));
    }
    folder(Some(settings))
        .and_then(|folder| probe::create(&folder))
        .map(|(name, record)| Records::into(name, record))
        .map_err(|error| Target::Refused(error.to_string()))
}

fn serve(settings: &Settings, board: &Arc<Board>, voice: &Arc<Voice>) -> io::Result<Server> {
    let listener = TcpListener::bind(("0.0.0.0", settings.port))?;
    Server::start(listener, board, voice, settings.access())
}

// The address the PC has on its network. Nothing is sent: only the route is looked up,
// towards an address reserved for documentation.
fn local_address() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::language::Language;
    use crate::voice::View;
    use crate::voice::tests::Fake;

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    fn files(folder: &Path) -> usize {
        fs::read_dir(folder)
            .unwrap()
            .filter(|file| file.as_ref().unwrap().path().extension().is_some_and(|end| end == "csv"))
            .count()
    }

    #[test]
    fn follows_the_settings_without_a_restart() {
        let home = env::temp_dir().join(format!("flightdeck-link-program-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let path = home.join("settings.json");
        let first = Settings {
            port: free_port(),
            records: false,
            language: Some(Language::French),
            ..Settings::load(&path, settings::random).unwrap()
        };
        first.save(&path).unwrap();
        let (mut program, reading, problem) = {
            let board: Arc<Board> = Arc::default();
            let voice = Voice::new(Arc::clone(&board), Box::new(Arc::new(Fake::default())), Box::new(|| {}));
            Program::start(path.clone(), board, voice).unwrap()
        };
        assert!(problem.is_none() && program.server.is_some(), "{problem:?}");
        assert_eq!(reading.records.target, Target::Off);

        let moved = Settings {
            port: free_port(),
            records: true,
            folder: Some(home.to_string_lossy().into_owned()),
            ..first.clone()
        };
        program.apply(moved.clone()).unwrap();
        assert!(matches!(reading.orders.try_recv().unwrap().target, Target::File(_)));
        assert_eq!(files(&home), 1);
        assert_eq!(Settings::load(&path, settings::random).unwrap(), moved);

        // What cannot be done changes nothing.
        let taken = TcpListener::bind("0.0.0.0:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        assert!(program.apply(Settings { port, ..moved.clone() }).unwrap_err().contains("déjà pris"));
        let missing = Some(home.join("missing").to_string_lossy().into_owned());
        assert!(
            program
                .apply(Settings {
                    folder: missing,
                    ..moved.clone()
                })
                .is_err()
        );
        assert_eq!((program.settings(), &Settings::load(&path, settings::random).unwrap()), (&moved, &moved));
        assert!(reading.orders.try_recv().is_err());

        // What did not change starts no other file.
        let speaking = Settings { takes_messages: true, ..moved };
        program.apply(speaking.clone()).unwrap();
        assert_eq!(program.voice.view(), View::Empty);
        program.apply(Settings { asks_token: false, ..speaking }).unwrap();
        assert_eq!(program.voice.view(), View::Off);
        assert_eq!(files(&home), 1);
        drop(reading);
        fs::remove_dir_all(home).unwrap();
    }
}
