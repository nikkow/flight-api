//! What the user chose, kept in a file of the Windows user.

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::api::server::{Access, PORT};
use crate::language::Language;
use crate::voice::chime::Chime;
use crate::voice::{Choices, Output};

/// 128 bits, in hexadecimal.
const TOKEN_LEN: usize = 32;
pub type Random = [u8; TOKEN_LEN / 2];

/// How often the flight can be sent, in seconds. The simulator is read every second.
pub const PACES: [u64; 4] = [1, 2, 5, 10];

/// What the program keeps from one start to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub port: u16,
    pub token: String,
    /// Whether the clients must show the token.
    pub asks_token: bool,
    /// One of [`PACES`].
    pub every_s: u64,
    pub records: bool,
    /// Where the records go: next to the program when there is none.
    pub folder: Option<String>,
    /// Whether to look for a newer version at each start.
    pub looks_for_updates: bool,
    /// Whether pre-releases are offered as updates.
    pub prereleases: bool,
    /// The language of the window: the one of Windows when there is none.
    pub language: Option<Language>,
    /// Whether the clients may speak in the cockpit. Only those that show the token.
    pub takes_messages: bool,
    /// What comes before a message.
    pub chime: Chime,
    /// Where the messages are heard: the output of Windows when there is none.
    pub output: Option<Output>,
    /// Of the messages, out of 100.
    pub volume: u8,
}

impl Settings {
    /// What is chosen for a newcomer.
    pub fn new(token: String) -> Self {
        Self {
            port: PORT,
            token,
            asks_token: true,
            every_s: PACES[0],
            records: true,
            folder: None,
            looks_for_updates: true,
            prereleases: false,
            language: None,
            takes_messages: false,
            chime: Chime::Double,
            output: None,
            volume: 70,
        }
    }

    /// Reads the settings at `path`. The first time, makes them with a token out of `random`.
    ///
    /// # Errors
    /// When the file cannot be read or written, or is not one of ours: it is then left as it is.
    pub fn load(path: &Path, random: impl FnOnce() -> io::Result<Random>) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let settings = Self::new(token(&random()?));
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder)?;
                }
                fs::write(path, settings.text())?;
                Ok(settings)
            }
            Err(error) => Err(error),
        }
    }

    /// Writes the settings at `path`.
    ///
    /// # Errors
    /// When the file cannot be written: the one before is then left as it is.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let draft = path.with_extension("new");
        fs::write(&draft, self.text())?;
        fs::rename(draft, path)
    }

    /// Who may read the flight, and how often.
    pub fn access(&self) -> Access {
        Access {
            token: self.asks_token.then(|| self.token.clone()),
            every: Duration::from_secs(self.every_s),
        }
    }

    /// Who may speak in the cockpit, and how they are heard.
    pub fn voice(&self) -> Choices {
        Choices {
            is_on: self.takes_messages && self.asks_token,
            chime: self.chime,
            output: self.output.clone(),
            volume: self.volume,
        }
    }

    /// The language to show the window in.
    #[cfg(windows)]
    pub fn spoken(&self) -> Language {
        self.language.unwrap_or_else(Language::of_windows)
    }

    // What the files of the versions before do not have keeps its first value.
    fn parse(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let token = value["token"].as_str().filter(|token| token.len() >= TOKEN_LEN)?;
        let first = Self::new(token.to_owned());
        let is_on = |name: &str, first: bool| value[name].as_bool().unwrap_or(first);
        Some(Self {
            port: u16::try_from(value["port"].as_u64()?).ok().filter(|&port| port > 0)?,
            asks_token: is_on("asks_token", first.asks_token),
            every_s: value["every_s"].as_u64().filter(|every| PACES.contains(every)).unwrap_or(first.every_s),
            records: is_on("records", first.records),
            folder: value["folder"].as_str().map(str::to_owned),
            looks_for_updates: is_on("looks_for_updates", first.looks_for_updates),
            prereleases: is_on("prereleases", first.prereleases),
            language: value["language"].as_str().and_then(Language::from_code),
            takes_messages: is_on("takes_messages", first.takes_messages),
            chime: value["chime"].as_str().and_then(Chime::from_code).unwrap_or(first.chime),
            output: output(&value["output"]),
            volume: value["volume"].as_u64().map_or(first.volume, |volume| volume.min(100) as u8),
            ..first
        })
    }

    fn text(&self) -> String {
        let value = json!({
            "port": self.port,
            "token": self.token,
            "asks_token": self.asks_token,
            "every_s": self.every_s,
            "records": self.records,
            "folder": self.folder,
            "looks_for_updates": self.looks_for_updates,
            "prereleases": self.prereleases,
            "language": self.language.map(Language::code),
            "takes_messages": self.takes_messages,
            "chime": self.chime.code(),
            "output": self.output.as_ref().map(|output| json!({ "id": output.id, "name": output.name })),
            "volume": self.volume,
        });
        format!("{value:#}\n")
    }
}

fn output(value: &Value) -> Option<Output> {
    Some(Output {
        id: value["id"].as_str()?.to_owned(),
        name: value["name"].as_str()?.to_owned(),
    })
}

fn token(random: &Random) -> String {
    random.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A token nobody has seen yet.
///
/// # Errors
/// When Windows gives no random numbers.
#[cfg(windows)]
pub fn new_token() -> io::Result<String> {
    Ok(token(&random()?))
}

/// The file of the settings of the current Windows user.
///
/// # Errors
/// When Windows does not tell where it is.
#[cfg(windows)]
pub fn path() -> io::Result<std::path::PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    Ok(Path::new(&folder).join("flightdeck-link").join("settings.json"))
}

/// Random numbers, for a token.
///
/// # Errors
/// When Windows gives none.
#[cfg(windows)]
pub fn random() -> io::Result<Random> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

    let mut bytes = [0; TOKEN_LEN / 2];
    // SAFETY: the buffer is as long as said; this generator wants no handle.
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status == 0 { Ok(bytes) } else { Err(io::Error::other("no random numbers")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_token_once() {
        let folder = std::env::temp_dir().join(format!("flightdeck-link-settings-{}", std::process::id()));
        let path = folder.join("settings.json");
        let made = Settings::load(&path, || Ok([0xAB; 16])).unwrap();
        assert_eq!((made.port, made.token.as_str()), (PORT, "ab".repeat(16).as_str()));
        assert_eq!(Settings::load(&path, || panic!("made twice")).unwrap(), made);

        let changed = Settings {
            asks_token: false,
            every_s: 5,
            records: false,
            folder: Some("D:\\Vols d'été".to_owned()),
            looks_for_updates: false,
            prereleases: true,
            language: Some(Language::German),
            takes_messages: true,
            chime: Chime::Melody,
            output: Some(Output {
                id: "{0.0.0.00000000}.{a}".to_owned(),
                name: "Casque (USB Audio)".to_owned(),
            }),
            volume: 35,
            ..made
        };
        changed.save(&path).unwrap();
        assert_eq!(Settings::load(&path, || panic!("made twice")).unwrap(), changed);

        fs::write(&path, "{\"port\": 0}").unwrap();
        assert!(Settings::load(&path, || panic!("overwritten")).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"port\": 0}");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn reads_the_files_of_the_first_versions() {
        let text = format!("{{\"port\": 47800, \"token\": \"{}\"}}", "ab".repeat(16));
        assert_eq!(Settings::parse(&text), Some(Settings::new("ab".repeat(16))));
    }

    #[test]
    fn keeps_to_the_paces_offered() {
        let text = format!("{{\"port\": 47800, \"every_s\": 0, \"token\": \"{}\"}}", "ab".repeat(16));
        assert_eq!(Settings::parse(&text).unwrap().every_s, 1);
    }

    #[test]
    fn shows_the_token_only_when_it_is_asked() {
        let settings = Settings::new("ab".repeat(16));
        assert_eq!(settings.access().token, Some("ab".repeat(16)));
        assert_eq!(Settings { asks_token: false, ..settings }.access().token, None);
    }

    #[test]
    fn lets_nobody_speak_without_the_token() {
        let settings = Settings {
            takes_messages: true,
            ..Settings::new("ab".repeat(16))
        };
        assert!(settings.voice().is_on);
        assert!(!Settings { asks_token: false, ..settings }.voice().is_on);
    }

    #[test]
    fn refuses_a_weak_token() {
        assert_eq!(Settings::parse("{\"port\": 47800, \"token\": \"\"}"), None);
        assert_eq!(Settings::parse("{\"port\": 47800, \"token\": \"1234\"}"), None);
    }
}
