//! A sound to play, and the files it is read from.

use std::ops::RangeInclusive;
use std::time::Duration;

use super::{mp3, wav};

pub const MAX_LENGTH: Duration = Duration::from_secs(30);
const RATES: RangeInclusive<u32> = 8_000..=48_000;

/// A sound, on one channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    /// Samples per second.
    pub rate: u32,
    pub samples: Vec<i16>,
}

impl Sound {
    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.rate))
    }
}

/// Why a file cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// Neither an MP3 nor a WAV of the kind asked for.
    Kind,
    TooLong,
}

/// Reads the sound in `file`, whatever its name says.
///
/// # Errors
/// When it is not of a kind asked for, or lasts more than [`MAX_LENGTH`].
pub fn parse(file: &[u8]) -> Result<Sound, Unfit> {
    let sound = if file.starts_with(b"RIFF") { wav::read(file) } else { mp3::read(file) };
    let sound = sound
        .filter(|sound| RATES.contains(&sound.rate) && !sound.samples.is_empty())
        .ok_or(Unfit::Kind)?;
    if sound.length() > MAX_LENGTH { Err(Unfit::TooLong) } else { Ok(sound) }
}

/// Mixes the channels of `samples`, one after the other, into one.
pub fn on_one_channel(samples: Vec<i16>, channels: usize) -> Vec<i16> {
    if channels == 1 {
        return samples;
    }
    let mixed = samples.chunks_exact(channels).map(|together| {
        let sum: i32 = together.iter().copied().map(i32::from).sum();
        (sum / channels as i32) as i16
    });
    mixed.collect()
}

#[cfg(test)]
mod tests {
    use super::super::wav::tests::file;
    use super::*;

    #[test]
    fn refuses_more_than_thirty_seconds() {
        assert!(parse(&file(8_000, 1, &vec![0; 240_000])).is_ok());
        assert_eq!(parse(&file(8_000, 1, &vec![0; 240_001])), Err(Unfit::TooLong));
    }
}
