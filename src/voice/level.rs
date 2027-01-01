//! Brings every voice to the same force, whether it spoke near the microphone or far from it.

/// The force wanted of a voice while it speaks, out of 1.
const WANTED: f32 = 0.14;
/// More would bring up the noise of the room.
const MOST: f32 = 8.0;

/// By how much to multiply `samples`, `rate` of them per second.
///
/// The silences do not count, nor the few loudest samples: a click of the microphone would hold the voice down.
pub fn gain(samples: &[i16], rate: u32) -> f32 {
    let mut forces: Vec<f32> = samples.chunks((rate / 50).max(1) as usize).map(force).collect();
    forces.sort_unstable_by(f32::total_cmp);
    let speaking = &forces[forces.len() / 2..];
    let mean = speaking.iter().sum::<f32>() / speaking.len().max(1) as f32;

    let mut heights: Vec<u16> = samples.iter().map(|sample| sample.unsigned_abs()).collect();
    let last = heights.len().saturating_sub(1 + heights.len() / 1_000);
    let highest = if heights.is_empty() { 0 } else { *heights.select_nth_unstable(last).1 };
    let room = f32::from(i16::MAX) / f32::from(highest.max(1));
    (WANTED / mean.max(f32::EPSILON)).min(MOST).min(room)
}

// The mean force of a fiftieth of a second.
fn force(samples: &[i16]) -> f32 {
    let sum: f32 = samples.iter().map(|&sample| (f32::from(sample) / f32::from(i16::MAX)).powi(2)).sum();
    (sum / samples.len() as f32).sqrt()
}

/// Multiplies `samples` by `gain`. What would not fit is flattened.
pub fn amplify(samples: &mut [i16], gain: f32) {
    for sample in samples {
        // The conversion stops at the limits by itself.
        *sample = (f32::from(*sample) * gain) as i16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A voice of this height, which speaks half of the time.
    fn voice(height: f32) -> Vec<i16> {
        (0..32_000)
            .map(|index| {
                let speaks = index / 4_000 % 2 == 0;
                if speaks { (height * (index as f32 * 0.08).sin()) as i16 } else { 0 }
            })
            .collect()
    }

    fn levelled(mut samples: Vec<i16>) -> f32 {
        let gain = gain(&samples, 16_000);
        amplify(&mut samples, gain);
        samples[..4_000].chunks(320).map(force).sum::<f32>() / 12.5
    }

    #[test]
    fn brings_near_and_far_voices_together() {
        let (near, far) = (levelled(voice(28_000.0)), levelled(voice(1_800.0)));
        assert!((near - WANTED).abs() < 0.02 && (far - WANTED).abs() < 0.02, "{near} {far}");
    }

    #[test]
    fn is_not_held_down_by_a_click() {
        let mut samples = voice(1_800.0);
        samples[10] = i16::MAX;
        assert!((levelled(samples) - WANTED).abs() < 0.02);
    }

    #[test]
    fn leaves_the_silence_quiet() {
        assert_eq!(gain(&[0; 16_000], 16_000), MOST);
        assert_eq!(gain(&[3; 16_000], 16_000), MOST);
        assert!(gain(&[], 16_000).is_finite());
    }

    #[test]
    fn flattens_what_does_not_fit() {
        let mut samples = [30_000, -30_000, 100];
        amplify(&mut samples, 2.0);
        assert_eq!(samples, [i16::MAX, i16::MIN, 200]);
    }
}
