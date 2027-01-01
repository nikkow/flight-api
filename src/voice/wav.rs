//! Reads a WAV file, and only the kind asked of the clients: PCM, 16 bits, one channel or two.

use super::sound::{Sound, on_one_channel};

const PCM: u16 = 1;
/// A longer header, which gives the real format after the usual fields.
const EXTENSIBLE: u16 = 0xFFFE;

/// The sound in `file`, when it is one of the kind asked for.
pub fn read(file: &[u8]) -> Option<Sound> {
    let mut rest = file.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WAVE")?;
    let mut format = None;
    loop {
        let (name, after) = rest.split_first_chunk::<4>()?;
        let (size, after) = after.split_first_chunk::<4>()?;
        // A file written as it was recorded may announce more than it holds.
        let size = (u32::from_le_bytes(*size) as usize).min(after.len());
        let (content, after) = after.split_at(size);
        match name {
            b"fmt " => format = Some(described(content)?),
            b"data" => {
                let (rate, channels) = format?;
                let samples: Vec<i16> = content.as_chunks().0.iter().map(|&sample| i16::from_le_bytes(sample)).collect();
                return Some(Sound {
                    rate,
                    samples: on_one_channel(samples, channels),
                });
            }
            _ => {}
        }
        // Each part starts on an even byte.
        rest = after.get(size % 2..)?;
    }
}

// The rate and the channels, when the rest is as asked.
fn described(content: &[u8]) -> Option<(u32, usize)> {
    let short = |at: usize| Some(u16::from_le_bytes(*content.get(at..)?.first_chunk()?));
    let kind = match short(0)? {
        EXTENSIBLE => short(24)?,
        kind => kind,
    };
    let channels = short(2)?;
    let rate = u32::from_le_bytes(*content.get(4..)?.first_chunk()?);
    ((kind, short(14)?) == (PCM, 16) && [1, 2].contains(&channels)).then_some((rate, channels.into()))
}

#[cfg(test)]
pub mod tests {
    use super::super::sound::{Sound, Unfit, parse};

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
    fn mixes_two_channels() {
        // The last one came without its pair.
        let sound = parse(&file(16_000, 2, &[10, 20, i16::MAX, i16::MAX, -4, 0, 9])).unwrap();
        assert_eq!(sound.samples, [15, i16::MAX, -2]);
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
        assert_eq!(parse(&file(16_000, 3, &[1, 2, 3])), Err(Unfit::Kind), "three channels");
        assert_eq!(parse(&file(96_000, 1, &[1, 2])), Err(Unfit::Kind));
        assert_eq!(parse(&file(0, 1, &[1, 2])), Err(Unfit::Kind));
        assert_eq!(parse(&file(16_000, 1, &[])), Err(Unfit::Kind));
        assert_eq!(parse(b"ID3"), Err(Unfit::Kind));
        for end in 0..good.len() - 4 {
            assert_eq!(parse(&good[..end]), Err(Unfit::Kind), "cut at {end}");
        }
    }
}
