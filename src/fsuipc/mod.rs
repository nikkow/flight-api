//! Client of FSUIPC, the add-on that exposes the simulator's values at fixed offsets.

#[cfg(windows)]
mod link;
pub mod wire;

use std::fmt;

#[cfg(windows)]
pub use link::Link;

/// Why the simulator's values cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// FSUIPC is not running.
    NotRunning,
    /// Windows blocks the request: FSUIPC runs as administrator and this program does not.
    AccessDenied,
    /// FSUIPC is there but does not answer, as while the simulator loads or hangs.
    NoAnswer,
    /// FSUIPC refused the request or answered something unreadable.
    BadAnswer,
    /// Windows refused the shared memory the exchange goes through.
    System(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotRunning => write!(f, "FSUIPC is not running"),
            Error::AccessDenied => write!(f, "access denied: FSUIPC runs as administrator, start this program the same way"),
            Error::NoAnswer => write!(f, "FSUIPC does not answer"),
            Error::BadAnswer => write!(f, "FSUIPC refused the request"),
            Error::System(code) => write!(f, "Windows error {code}"),
        }
    }
}

impl std::error::Error for Error {}
