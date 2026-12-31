//! The port, the access token and the channel of updates, kept in a file of the Windows user.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Value, json};

use crate::api::server::PORT;

/// 128 bits, in hexadecimal.
const TOKEN_LEN: usize = 32;

/// What the program keeps from one start to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub port: u16,
    pub token: String,
    /// Whether pre-releases are offered as updates.
    pub prereleases: bool,
}

impl Settings {
    /// Reads the settings at `path`. The first time, makes them with a token out of `random`.
    ///
    /// # Errors
    /// When the file cannot be read or written, or is not one of ours: it is then left as it is.
    pub fn load(path: &Path, random: impl FnOnce() -> io::Result<[u8; TOKEN_LEN / 2]>) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let token = random()?.iter().map(|byte| format!("{byte:02x}")).collect();
                let settings = Self {
                    port: PORT,
                    token,
                    prereleases: false,
                };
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

    fn parse(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let token = value["token"].as_str().filter(|token| token.len() >= TOKEN_LEN)?;
        Some(Self {
            port: u16::try_from(value["port"].as_u64()?).ok().filter(|&port| port > 0)?,
            token: token.to_owned(),
            // Absent from the files of the first versions.
            prereleases: value["prereleases"].as_bool().unwrap_or(false),
        })
    }

    fn text(&self) -> String {
        format!("{:#}\n", json!({ "port": self.port, "token": self.token, "prereleases": self.prereleases }))
    }
}

/// The settings of the current Windows user.
///
/// # Errors
/// As [`Settings::load`].
#[cfg(windows)]
pub fn load() -> io::Result<Settings> {
    Settings::load(&path()?, random)
}

/// Keeps the channel of updates for the next starts.
///
/// # Errors
/// As [`Settings::load`] and [`Settings::save`].
#[cfg(windows)]
pub fn keep_channel(prereleases: bool) -> io::Result<()> {
    Settings { prereleases, ..load()? }.save(&path()?)
}

#[cfg(windows)]
fn path() -> io::Result<std::path::PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    Ok(Path::new(&folder).join("flightdeck-link").join("settings.json"))
}

#[cfg(windows)]
fn random() -> io::Result<[u8; TOKEN_LEN / 2]> {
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

        let changed = Settings { prereleases: true, ..made };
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
        assert!(!Settings::parse(&text).unwrap().prereleases);
    }

    #[test]
    fn refuses_a_weak_token() {
        assert_eq!(Settings::parse("{\"port\": 47800, \"token\": \"\"}"), None);
        assert_eq!(Settings::parse("{\"port\": 47800, \"token\": \"1234\"}"), None);
    }
}
