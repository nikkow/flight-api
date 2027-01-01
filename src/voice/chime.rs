//! The chimes played before a message, made of pure notes: there is no file to carry.

use std::f32::consts::TAU;

/// The sound that comes before a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chime {
    None,
    Single,
    Double,
    Melody,
}

/// From one note to the next, and for the last one to fade away.
const NOTE_S: f32 = 0.32;
const TAIL_S: f32 = 0.55;
/// How long a note takes to lose two thirds of its force.
const FADE_S: f32 = 0.18;
/// Without a soft start, each note would click.
const ATTACK_S: f32 = 0.005;
const FORCE: f32 = 0.35;

impl Chime {
    pub const ALL: [Self; 4] = [Self::None, Self::Single, Self::Double, Self::Melody];

    /// The name kept in the settings.
    pub fn code(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Single => "single",
            Self::Double => "double",
            Self::Melody => "melody",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|chime| chime.code() == code)
    }

    // In hertz.
    fn notes(self) -> &'static [f32] {
        match self {
            Self::None => &[],
            Self::Single => &[784.0],
            Self::Double => &[740.0, 587.3],
            Self::Melody => &[523.3, 659.3, 784.0],
        }
    }

    /// The samples of the chime, `rate` of them per second.
    pub fn samples(self, rate: u32) -> Vec<i16> {
        let notes = self.notes();
        let rate = rate as f32;
        let length = if notes.is_empty() { 0.0 } else { (notes.len() - 1) as f32 * NOTE_S + TAIL_S };
        (0..(length * rate) as usize)
            .map(|index| {
                let time = index as f32 / rate;
                let note = |(rank, hertz): (usize, &f32)| {
                    let since = time - rank as f32 * NOTE_S;
                    if since < 0.0 {
                        return 0.0;
                    }
                    let turns = TAU * hertz * since;
                    // A little of the octave above: closer to a bell than to a test tone.
                    (turns.sin() + 0.25 * (2.0 * turns).sin()) * (-since / FADE_S).exp() * (since / ATTACK_S).min(1.0)
                };
                let sum: f32 = notes.iter().enumerate().map(note).sum();
                let ending = ((length - time) / 0.03).min(1.0);
                (sum * ending * FORCE * f32::from(i16::MAX)) as i16
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_chime_that_neither_clicks_nor_saturates() {
        for chime in [Chime::Single, Chime::Double, Chime::Melody] {
            for rate in [8_000, 22_050, 48_000] {
                let samples = chime.samples(rate);
                let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap();
                assert!((8_000..24_000).contains(&loudest), "{chime:?} at {rate}: {loudest}");
                assert!(samples[0].abs() < 300 && samples.last().unwrap().abs() < 300);
                let seconds = samples.len() as f32 / rate as f32;
                assert!((0.5..1.3).contains(&seconds), "{chime:?}: {seconds}");
            }
        }
        assert!(Chime::None.samples(16_000).is_empty());
    }

    #[test]
    fn finds_a_chime_by_its_code() {
        for chime in Chime::ALL {
            assert_eq!(Chime::from_code(chime.code()), Some(chime));
        }
        assert_eq!(Chime::from_code("gong"), None);
    }
}
