//! Reads a WAV file, and only the kind asked of the clients: PCM, 16 bits, mono.

use std::ops::RangeInclusive;
use std::time::Duration;

pub const MAX_LENGTH: Duration = Duration::from_secs(30);
const RATES: RangeInclusive<u32> = 8_000..=48_000;
const PCM: u16 = 1;
/// A longer header, which gives the real format after the usual fields.
const EXTENSIBLE: u16 = 0xFFFE;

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
    /// Not a WAV, or another kind.
    Kind,
    TooLong,
}

/// Reads the sound in `file`.
///
/// # Errors
/// When it is not the kind asked for, or lasts more than [`MAX_LENGTH`].
pub fn parse(file: &[u8]) -> Result<Sound, Unfit> {
    let sound = read(file).ok_or(Unfit::Kind)?;
    if sound.length() > MAX_LENGTH { Err(Unfit::TooLong) } else { Ok(sound) }
}

fn read(file: &[u8]) -> Option<Sound> {
    let mut rest = file.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WAVE")?;
    let mut rate = None;
    loop {
        let (name, after) = rest.split_first_chunk::<4>()?;
        let (size, after) = after.split_first_chunk::<4>()?;
        // A file written as it was recorded may announce more than it holds.
        let size = (u32::from_le_bytes(*size) as usize).min(after.len());
        let (content, after) = after.split_at(size);
        match name {
            b"fmt " => rate = Some(format(content)?),
            b"data" => {
                let samples: Vec<i16> = content.as_chunks().0.iter().map(|&sample| i16::from_le_bytes(sample)).collect();
                return Some(Sound { rate: rate?, samples }).filter(|sound| !sound.samples.is_empty());
            }
            _ => {}
        }
        // Each part starts on an even byte.
        rest = after.get(size % 2..)?;
    }
}

// The rate, when the rest is as asked.
fn format(content: &[u8]) -> Option<u32> {
    let short = |at: usize| Some(u16::from_le_bytes(*content.get(at..)?.first_chunk()?));
    let kind = match short(0)? {
        EXTENSIBLE => short(24)?,
        kind => kind,
    };
    let rate = u32::from_le_bytes(*content.get(4..)?.first_chunk()?);
    ((kind, short(2)?, short(14)?) == (PCM, 1, 16) && RATES.contains(&rate)).then_some(rate)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A file as most programs write it.
    pub fn file(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
        file.extend(channels.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend([0; 6]);
        file.extend(16_u16.to_le_bytes());
        file.extend(b"data");
        file.extend((samples.len() as u32 * 2).to_le_bytes());
        file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        file
    }

    #[test]
    fn reads_the_samples() {
        let sound = parse(&file(16_000, 1, &[1, -2, i16::MAX])).unwrap();
        let samples = vec![1, -2, i16::MAX];
        assert_eq!(sound, Sound { rate: 16_000, samples });
    }

    #[test]
    fn skips_what_it_does_not_know() {
        let mut long = file(16_000, 1, &[7, 8]);
        // An odd part, and the byte that evens it.
        long.splice(12..12, *b"LIST\x03\0\0\0abc\0");
        assert_eq!(parse(&long).unwrap().samples, [7, 8]);
    }

    #[test]
    fn reads_a_file_written_while_it_was_recorded() {
        let mut endless = file(16_000, 1, &[7, 8]);
        endless[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&endless).unwrap().samples, [7, 8]);
    }

    #[test]
    fn refuses_the_other_kinds() {
        let good = file(16_000, 1, &[1, 2]);
        let with = |at: usize, value: u8| {
            let mut file = good.clone();
            file[at] = value;
            parse(&file)
        };
        assert_eq!(with(20, 3), Err(Unfit::Kind), "decimal numbers");
        assert_eq!(with(34, 8), Err(Unfit::Kind), "8 bits");
        assert_eq!(parse(&file(16_000, 2, &[1, 2])), Err(Unfit::Kind), "stereo");
        assert_eq!(parse(&file(96_000, 1, &[1, 2])), Err(Unfit::Kind));
        assert_eq!(parse(&file(0, 1, &[1, 2])), Err(Unfit::Kind));
        assert_eq!(parse(&file(16_000, 1, &[])), Err(Unfit::Kind));
        assert_eq!(parse(b"ID3"), Err(Unfit::Kind));
        for end in 0..good.len() - 4 {
            assert_eq!(parse(&good[..end]), Err(Unfit::Kind), "cut at {end}");
        }
    }

    #[test]
    fn refuses_more_than_thirty_seconds() {
        assert!(parse(&file(8_000, 1, &vec![0; 240_000])).is_ok());
        assert_eq!(parse(&file(8_000, 1, &vec![0; 240_001])), Err(Unfit::TooLong));
    }
}
