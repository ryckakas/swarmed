//! The sound the child captures, made ready for the recogniser: mixed down to one channel,
//! brought to the one rate the recogniser is given, and measured for silence.
//!
//! The microphone gives frames of any number of channels at a rate of its own, and its rate can
//! change within a run, as a Bluetooth headset's does when it switches to its call profile. The
//! recogniser is given one channel at one rate throughout. macOS gives an app it refused the
//! microphone silence rather than an error, which a run tells by the loudest sample it heard.

/// The loudest sample, as a fraction of full scale, that still counts as silence.
///
/// About -80 dBFS: above the zeros macOS gives an app it refused the microphone and a
/// converter's dither, below the noise of any microphone in a room.
pub const SILENCE_FLOOR: f32 = 1e-4;

/// Mixes interleaved frames down to one channel, the mean of each frame.
///
/// Frames of `channels` samples, each read with `sample`, go into `mono`, as many as it holds.
/// Returns how many frames it mixed. Allocates nothing, as it runs where the microphone's sound
/// arrives.
pub fn downmix<T: Copy>(
    interleaved: &[T],
    channels: u16,
    sample: impl Fn(T) -> f32,
    mono: &mut [f32],
) -> usize {
    if channels == 0 {
        return 0;
    }
    let width = f32::from(channels);
    let frames = interleaved.chunks_exact(usize::from(channels));
    let mut mixed = 0;
    for (out, frame) in mono.iter_mut().zip(frames) {
        *out = frame.iter().map(|&value| sample(value)).sum::<f32>() / width;
        mixed += 1;
    }
    mixed
}

/// Brings sound from one rate to another, a piece at a time.
///
/// Each sample it gives is the mean of the sound over that sample's span, each sample heard
/// taken as holding until the next. Going down, that mean weakens what the lower rate cannot
/// hold, which would otherwise come back as noise; going up, it repeats samples.
///
/// Its quality is a box filter's: what is above the lower rate's limit is weakened (by about 4 dB
/// just above it, 13 dB or more past twice that), not removed. Speech recognition takes it well.
#[derive(Debug, Clone)]
pub struct Resampler {
    /// Samples heard per sample given.
    step: f64,
    /// How much of the span of the sample being made has been heard, in samples heard.
    filled: f64,
    /// The sound over that much of its span.
    sum: f64,
}

impl Resampler {
    /// From `from` samples a second to `to`; a rate of zero is taken as one.
    #[must_use]
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            step: f64::from(from.max(1)) / f64::from(to.max(1)),
            filled: 0.0,
            sum: 0.0,
        }
    }

    /// Hears `samples`, which follow those heard before, and adds the samples they make to
    /// `out`.
    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        for &sample in samples {
            self.hear(f64::from(sample), out);
        }
    }

    /// Hears one sample: it ends the span of as many samples given as it reaches the end of.
    fn hear(&mut self, sample: f64, out: &mut Vec<f32>) {
        let mut left = 1.0;
        while self.filled + left >= self.step {
            let taken = self.step - self.filled;
            self.sum += sample * taken;
            left -= taken;
            out.push(single(self.sum / self.step));
            self.filled = 0.0;
            self.sum = 0.0;
        }
        self.filled += left;
        self.sum += sample * left;
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a mean of f32 samples lies within f32's range"
)]
fn single(value: f64) -> f32 {
    value as f32
}

/// How loud what the microphone gave a run was: its loudest sample.
#[derive(Debug, Clone, Copy, Default)]
pub struct Loudness {
    peak: f32,
}

impl Loudness {
    /// Hears `samples`.
    pub fn hear(&mut self, samples: &[f32]) {
        self.peak = samples
            .iter()
            .fold(self.peak, |peak, sample| peak.max(sample.abs()));
    }

    /// Whether all it heard was silence, by [`SILENCE_FLOOR`]; so too when it heard nothing.
    #[must_use]
    pub fn is_silent(self) -> bool {
        self.peak < SILENCE_FLOOR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resampled(from: u32, to: u32, samples: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        Resampler::new(from, to).push(samples, &mut out);
        out
    }

    #[test]
    fn frames_are_mixed_down_to_their_mean_as_many_as_fit() {
        let mut mono = [0.0; 4];
        let stereo = [1.0, 0.0, 0.5, 0.5, -1.0, 1.0];
        assert_eq!(downmix(&stereo, 2, |value| value, &mut mono), 3);
        assert_eq!(mono, [0.5, 0.5, 0.0, 0.0]);

        // Another sample type, read as the stream gives it; a part frame at the end is left.
        let mut mono = [0.0; 2];
        let samples: [i16; 7] = [16384, 16384, -16384, -16384, -16384, -16384, 1];
        let read = |value: i16| f32::from(value) / 32768.0;
        assert_eq!(downmix(&samples, 3, read, &mut mono), 2);
        assert!((mono[0] - 1.0 / 6.0).abs() < 1e-6, "{mono:?}");
        assert!((mono[1] + 0.5).abs() < 1e-6, "{mono:?}");

        // No more than `mono` holds, and nothing without channels.
        let mut one = [0.0; 1];
        assert_eq!(downmix(&[0.25_f32; 8], 1, |value| value, &mut one), 1);
        assert_eq!(one, [0.25]);
        assert_eq!(downmix(&[1.0_f32; 8], 0, |value| value, &mut mono), 0);
    }

    #[test]
    fn sound_is_brought_to_the_rate_given() {
        let six = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        assert_eq!(resampled(16_000, 16_000, &six), six);
        assert_eq!(resampled(48_000, 16_000, &six), [2.0, 5.0]);
        assert_eq!(resampled(8_000, 16_000, &[1.0, 2.0]), [1.0, 1.0, 2.0, 2.0]);
        // A second at one rate is a second at the other.
        let second = vec![0.0; 44_100];
        let len = resampled(44_100, 16_000, &second).len();
        assert!((15_999..=16_000).contains(&len), "{len}");
    }

    #[test]
    fn a_steady_sound_stays_as_it_was_at_any_rate() {
        for (from, to) in [
            (44_100, 16_000),
            (24_000, 16_000),
            (8_000, 16_000),
            (48_000, 11_025),
        ] {
            let out = resampled(from, to, &[0.3; 1000]);
            let steady = out.iter().all(|sample| (sample - 0.3).abs() < 1e-6);
            assert!(steady, "{from} to {to}: {out:?}");
        }
    }

    #[test]
    fn sound_heard_in_pieces_makes_what_it_makes_at_once() {
        let sound: Vec<f32> = (0..999_u16)
            .map(|at| f32::from((at * 7) % 13) / 13.0)
            .collect();
        let whole = resampled(44_100, 16_000, &sound);
        let mut resampler = Resampler::new(44_100, 16_000);
        let mut pieces = Vec::new();
        for piece in sound.chunks(17) {
            resampler.push(piece, &mut pieces);
        }
        assert_eq!(pieces.len(), whole.len());
        for (piece, at_once) in pieces.iter().zip(&whole) {
            assert!((piece - at_once).abs() < 1e-6, "{piece} {at_once}");
        }
    }

    #[test]
    fn only_sound_below_the_floor_is_silence() {
        let mut loudness = Loudness::default();
        assert!(loudness.is_silent(), "nothing heard is silence");
        loudness.hear(&[0.0; 512]);
        loudness.hear(&[0.000_03, -0.000_05]);
        assert!(loudness.is_silent(), "zeros and dither are silence");
        loudness.hear(&[0.0, -0.002, 0.0]);
        assert!(!loudness.is_silent(), "a quiet room is not");
    }
}
