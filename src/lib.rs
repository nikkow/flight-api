//! Reads a flight in Microsoft Flight Simulator through FSUIPC.

pub mod ahead;
pub mod aircraft;
pub mod airports;
pub mod api;
pub mod clock;
pub mod derived;
pub mod details;
pub mod estimate;
pub mod flight;
pub mod fsuipc;
#[cfg(windows)]
pub mod https;
pub mod language;
pub mod live;
pub mod plan;
pub mod probe;
pub mod reading;
pub mod settings;
pub mod summary;
pub mod track;
pub mod update;
pub mod values;
pub mod voice;
#[cfg(windows)]
pub mod window;
pub mod words;
