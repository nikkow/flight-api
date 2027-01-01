//! Reads an MP3 file.

use std::io::Cursor;

use symphonia_bundle_mp3::{MpaDecoder, MpaReader};
use symphonia_core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia_core::errors::Error;
use symphonia_core::formats::{FormatOptions, FormatReader};
use symphonia_core::io::MediaSourceStream;

use super::sound::{MAX_LENGTH, Sound, on_one_channel};

/// The sound in `file`, when it is one. Stops soon after [`MAX_LENGTH`]: a small file can hold hours of silence.
pub fn read(file: &[u8]) -> Option<Sound> {
    let file = without_titles(file)?.to_vec();
    let stream = MediaSourceStream::new(Box::new(Cursor::new(file)), Default::default());
    let mut reader = MpaReader::try_new(stream, FormatOptions::default()).ok()?;
    let described = reader.tracks().first()?.codec_params.as_ref()?.audio()?.clone();
    let mut decoder = MpaDecoder::try_new(&described, &AudioDecoderOptions::default()).ok()?;
    let rate = described.sample_rate?;
    let channels = described.channels?.count();

    let enough = (MAX_LENGTH.as_secs() as usize + 1) * rate as usize * channels;
    let (mut samples, mut part) = (Vec::new(), Vec::<i16>::new());
    while samples.len() < enough
        && let Ok(Some(packet)) = reader.next_packet()
    {
        match decoder.decode(&packet) {
            Ok(decoded) => {
                decoded.copy_to_vec_interleaved(&mut part);
                samples.append(&mut part);
            }
            // The next ones may be good.
            Err(Error::DecodeError(_) | Error::IoError(_)) => {}
            Err(_) => return None,
        }
    }
    Some(Sound {
        rate,
        samples: on_one_channel(samples, channels),
    })
}

// A title, or a picture, often comes before the sound.
fn without_titles(file: &[u8]) -> Option<&[u8]> {
    let Some(tag) = file.strip_prefix(b"ID3") else {
        return Some(file);
    };
    // Its size is written on 7 bits a byte.
    let size = tag.get(3..7)?.iter().fold(0, |size, &byte| size << 7 | usize::from(byte & 0x7F));
    tag.get(7 + size..)
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::super::sound::{Unfit, parse};

    /// 0.4 s at 22,050 Hz, with a tone on the left and nothing on the right.
    const TONE: &[u8] = include_bytes!("tone.mp3");

    #[test]
    fn reads_the_samples() {
        let sound = parse(TONE).unwrap();
        assert_eq!(sound.rate, 22_050);
        assert!((0.38..0.5).contains(&sound.length().as_secs_f32()), "{:?}", sound.length());
        // For 0.2 s in the middle, 440 Hz crosses zero 176 times.
        let crossings = sound.samples[2_205..6_615].windows(2).filter(|pair| (pair[0] < 0) != (pair[1] < 0)).count();
        assert!((174..=178).contains(&crossings), "{crossings}");
    }

    #[test]
    fn skips_the_titles() {
        let mut titled = b"ID3\x04\0\0\0\0\x01\x02".to_vec();
        // Looks like the start of a sound.
        titled.extend([0xFF, 0xFB].repeat(65));
        titled.extend(TONE);
        assert_eq!(parse(&titled).unwrap().samples.len(), parse(TONE).unwrap().samples.len());
        assert_eq!(parse(&titled[..100]), Err(Unfit::Kind));
    }

    #[test]
    fn stops_when_it_is_too_long() {
        assert_eq!(parse(&TONE.repeat(90)).err(), Some(Unfit::TooLong));
    }

    /// A panic would close the program, and the threads that answer have little room.
    #[test]
    fn survives_damaged_files() {
        let damaged = || {
            let mut seed = 1_u32;
            let mut random = |below: usize| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as usize % below
            };
            for _ in 0..300 {
                let mut file = TONE.to_vec();
                for _ in 0..=random(8) {
                    let at = random(file.len());
                    file[at] = random(256) as u8;
                }
                file.truncate(random(file.len() * 2));
                let _ = parse(&file);
            }
        };
        thread::Builder::new().stack_size(256 * 1024).spawn(damaged).unwrap().join().unwrap();
    }
}
