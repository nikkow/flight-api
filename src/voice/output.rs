//! Plays a sound through Windows. The output is open only while something is heard.

use std::io;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WAVEOUTCAPSW, WHDR_DONE, waveOutClose, waveOutGetDevCapsW, waveOutGetNumDevs,
    waveOutMessage, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};

use super::sound::Sound;
use super::{Output, Player};

// Asks for the name Windows gives an output whatever its rank, and for the length of that name in bytes.
const DRV_QUERYFUNCTIONINSTANCEID: u32 = 0x0811;
const DRV_QUERYFUNCTIONINSTANCEIDSIZE: u32 = 0x0812;

/// How often to look whether the sound has ended, or must.
const LOOK_EVERY: Duration = Duration::from_millis(30);
/// Beyond the length of the sound, the output is taken for lost.
const LATE: Duration = Duration::from_secs(3);

/// The outputs of Windows.
pub struct Speakers;

impl Player for Speakers {
    fn has(&self, output: Option<&Output>) -> bool {
        number(output).is_some()
    }

    fn play(&self, sound: &Sound, output: Option<&Output>, stop: &AtomicBool, started: &mut dyn FnMut()) -> io::Result<()> {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        let number = number(output).ok_or_else(missing)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: sound.rate,
            nAvgBytesPerSec: sound.rate * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut wave: HWAVEOUT = ptr::null_mut();
        // SAFETY: both structures are valid for the call, and nothing is called back.
        done(unsafe { waveOutOpen(&mut wave, number, &format, 0, 0, CALLBACK_NULL) })?;
        let open = Open(wave);

        let mut header = WAVEHDR {
            // Only read, whatever the type says.
            lpData: sound.samples.as_ptr().cast_mut().cast(),
            dwBufferLength: size_of_val(sound.samples.as_slice()) as u32,
            ..WAVEHDR::default()
        };
        let header: *mut WAVEHDR = &mut header;
        let size = size_of::<WAVEHDR>() as u32;
        // SAFETY: the header and the samples outlive the sound, which is over once it is unprepared.
        unsafe {
            done(waveOutPrepareHeader(open.0, header, size))?;
            let played = done(waveOutWrite(open.0, header, size)).and_then(|()| {
                started();
                let end = Instant::now() + sound.length() + LATE;
                // Written by Windows meanwhile.
                while (&raw const (*header).dwFlags).read_volatile() & WHDR_DONE == 0 && !stop.load(Ordering::Relaxed) {
                    if Instant::now() > end {
                        return Err(missing());
                    }
                    thread::sleep(LOOK_EVERY);
                }
                // An output unplugged meanwhile ends the sound at once, without an error.
                if self.has(output) { Ok(()) } else { Err(missing()) }
            });
            // Gives the samples back, played or not.
            waveOutReset(open.0);
            waveOutUnprepareHeader(open.0, header, size);
            played
        }
    }
}

// Closed when dropped.
struct Open(HWAVEOUT);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by Windows, and closed only here.
        unsafe { waveOutClose(self.0) };
    }
}

fn done(status: u32) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("output refused ({status})")))
    }
}

/// The outputs plugged in.
pub fn outputs() -> Vec<Output> {
    (0..count())
        .filter_map(|number| {
            Some(Output {
                id: id(number)?,
                name: name(number)?,
            })
        })
        .collect()
}

fn count() -> u32 {
    // SAFETY: no precondition.
    unsafe { waveOutGetNumDevs() }
}

// The rank of an output changes with what is plugged in beside it.
fn number(output: Option<&Output>) -> Option<u32> {
    match output {
        Some(output) => (0..count()).find(|&number| id(number).as_ref() == Some(&output.id)),
        None => (count() > 0).then_some(WAVE_MAPPER),
    }
}

fn id(number: u32) -> Option<String> {
    let mut size = 0_u32;
    // SAFETY: a rank is taken in place of an open output for these two questions, and the text is as long as said.
    unsafe {
        let wave = number as usize as HWAVEOUT;
        done(waveOutMessage(wave, DRV_QUERYFUNCTIONINSTANCEIDSIZE, &raw mut size as usize, 0)).ok()?;
        let mut text = vec![0_u16; size as usize / 2];
        done(waveOutMessage(wave, DRV_QUERYFUNCTIONINSTANCEID, text.as_mut_ptr() as usize, size as usize)).ok()?;
        Some(read(&text)).filter(|id| !id.is_empty())
    }
}

fn name(number: u32) -> Option<String> {
    let mut about = WAVEOUTCAPSW::default();
    // SAFETY: `about` is as long as said.
    done(unsafe { waveOutGetDevCapsW(number as usize, &mut about, size_of::<WAVEOUTCAPSW>() as u32) }).ok()?;
    // Copied: the structure has no padding.
    let text = about.szPname;
    Some(whole(read(&text), text.len() - 1))
}

fn read(text: &[u16]) -> String {
    let end = text.iter().position(|&unit| unit == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

// Windows cuts the long names here: say so.
fn whole(name: String, longest: usize) -> String {
    if name.encode_utf16().count() < longest {
        name
    } else {
        name.trim_end().to_owned() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when_a_name_is_cut() {
        assert_eq!(whole("Casque (USB Audio)".to_owned(), 31), "Casque (USB Audio)");
        assert_eq!(whole("Haut-parleurs (Realtek High Def".to_owned(), 31), "Haut-parleurs (Realtek High Def…");
    }

    #[test]
    fn does_not_find_an_output_that_is_gone() {
        let gone = Output {
            id: "gone".to_owned(),
            name: "Headset".to_owned(),
        };
        assert!(!Speakers.has(Some(&gone)));
        let silence = Sound {
            rate: 16_000,
            samples: vec![0; 160],
        };
        let played = Speakers.play(&silence, Some(&gone), &AtomicBool::new(false), &mut || panic!("heard"));
        assert!(played.is_err());
    }

    /// The machines that check the code have no output: what can be known of one is only read there when it exists.
    #[test]
    fn plays_through_the_outputs_there_are() {
        let silence = Sound {
            rate: 16_000,
            samples: vec![0; 1_600],
        };
        for output in outputs() {
            assert!(Speakers.has(Some(&output)), "{output:?}");
            let mut was_heard = false;
            let played = Speakers.play(&silence, Some(&output), &AtomicBool::new(false), &mut || was_heard = true);
            assert!(played.is_ok() && was_heard, "{output:?}: {played:?}");
        }
        assert_eq!(outputs().is_empty(), !Speakers.has(None));
    }
}
