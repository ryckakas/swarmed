//! The microphone, captured by this program itself with `cpal`, and what it hears on its way to
//! the recogniser.
//!
//! **Input only.** The stream is opened on the default input, the one System Settings › Sound
//! names as it opens, in that device's own format. cpal opens it as a HAL output unit with only its input
//! enabled and its output disabled, pinned to that device: what the output side of a Bluetooth
//! headset does is none of its concern. The `speech` crate's live recognition captured with an
//! `AVAudioEngine` instead, whose one I/O unit spans input and output and stops when the output
//! changes format, which a headset does as its microphone opens and it switches to its call
//! profile; nothing started that engine again, and the recogniser heard silence.
//!
//! **Opened again when it fails.** A device that goes, or whose rate changes, as a headset's does
//! with that switch, is reported by cpal, which pauses the stream. The ear then opens the default
//! input again, the one named then, in its format then, and goes on feeding the same recognition
//! task: the run does not end. One that cannot be opened is tried again every [`RETRY`] until the
//! run stops. A glitch (an overrun) needs nothing. A change of input while the old one still
//! works is not followed: the next run takes the new one.
//!
//! **Opened again when it stops.** A device can stop without a word, as the engine did. A stream
//! that gave sound and then nothing for [`STALL`] is opened again; one just opened has
//! [`FIRST_SOUND`] to start, as a headset's call link can take a while. Opened again for
//! stalling, it waits longer each time it stalls again before it gave any sound ([`Watch`]), so
//! that a device that will not start is never opened over and over.
//!
//! **Nothing waits where the sound arrives.** The stream's callback mixes what it is given down to
//! one channel, into chunks held inline, and hands them on through a bounded channel without
//! blocking or allocating; a chunk the channel has no room for is dropped. A thread of the ear's
//! own takes them, measures them for silence, brings them to the one rate the recognition task is
//! given throughout ([`RATE`]) and appends them, a tenth of a second at a time. How each of those
//! is done is the core's (`dictation/child/sound.rs`).
//!
//! What it hears goes to the recogniser and nowhere else: never written, logged or kept.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    Device, ErrorKind, FromSample, InputCallbackInfo, SampleFormat, SizedSample, Stream,
    SupportedStreamConfig,
};
use speech::AudioBufferRecognitionTask;
use swarmed_core::dictation_child::sound::{Loudness, Resampler, downmix};

/// The rate the recognition task is given throughout, whatever the microphone's: that of the
/// recogniser's own native format (`SFSpeechAudioBufferRecognitionRequest.nativeAudioFormat`,
/// which the test from a file checks).
pub(super) const RATE: u32 = 16_000;

/// How many samples go to the recogniser at once: a tenth of a second at [`RATE`].
const BATCH: usize = 1_600;

/// How many frames a chunk holds.
const CHUNK: usize = 1_024;

/// How many chunks may wait for the ear's thread. A chunk is one callback's sound, up to
/// [`CHUNK`] frames, so this is 128 callbacks: about 1.4 s of 512-frame callbacks at 48 kHz, and
/// 8 s of 1024-frame ones at 16 kHz.
const BACKLOG: usize = 128;

/// How often the ear looks whether the microphone failed, while it hears nothing.
const TICK: Duration = Duration::from_millis(100);

/// How long after the microphone could not be opened it is tried again.
const RETRY: Duration = Duration::from_millis(500);

/// How long a microphone that gave sound may give nothing before it is opened again: an input
/// gives sound, silence included, every few milliseconds.
const STALL: Duration = Duration::from_secs(1);

/// How long a microphone just opened has to give its first sound.
const FIRST_SOUND: Duration = Duration::from_secs(4);

/// The longest the ear waits before opening a microphone that stalled again.
const LONGEST_WAIT: Duration = Duration::from_secs(8);

/// What a run says when there is no input to open.
const NO_MICROPHONE: &str = "There is no microphone to listen with";

/// What goes to the ear's thread.
#[allow(
    clippy::large_enum_variant,
    reason = "a chunk travels inline, so that the stream's callback never allocates"
)]
enum Sound {
    /// A piece of what the microphone heard.
    Chunk(Chunk),
    /// The run stopped: turn the microphone off, and hand on what it heard before that.
    Stop,
}

/// A piece of what the microphone heard, mixed down to one channel: at most [`CHUNK`] samples at
/// `rate`, held inline, so that handing it on allocates nothing.
pub(super) struct Chunk {
    rate: u32,
    len: usize,
    samples: [f32; CHUNK],
}

impl Chunk {
    /// Hands `take` the chunks that `interleaved` frames of `channels` samples at `rate` make,
    /// each sample read with `sample`, in order.
    pub(super) fn each<T: Copy>(
        interleaved: &[T],
        (channels, rate): (u16, u32),
        sample: impl Fn(T) -> f32,
        mut take: impl FnMut(Self),
    ) {
        let width = usize::from(channels).max(1);
        let chunks = interleaved.chunks(CHUNK * width);
        for chunk in chunks.filter_map(|frames| Self::of(frames, (channels, rate), &sample)) {
            take(chunk);
        }
    }

    /// The chunk at most [`CHUNK`] of `frames` make, if they make one.
    fn of<T: Copy>(
        frames: &[T],
        (channels, rate): (u16, u32),
        sample: impl Fn(T) -> f32,
    ) -> Option<Self> {
        let mut chunk = Self {
            rate,
            len: 0,
            samples: [0.0; CHUNK],
        };
        chunk.len = downmix(frames, channels, sample, &mut chunk.samples);
        (chunk.len > 0).then_some(chunk)
    }

    fn samples(&self) -> &[f32] {
        &self.samples[..self.len]
    }
}

/// What the microphone heard, on its way to the recognition task: measured, brought to
/// [`RATE`], and appended a tenth of a second at a time.
pub(super) struct Feeding {
    task: Arc<AudioBufferRecognitionTask>,
    /// The rate heard last, which `resampler` brings to [`RATE`].
    from: u32,
    resampler: Resampler,
    batch: Vec<f32>,
    loudness: Loudness,
}

impl Feeding {
    /// Feeds `task`.
    pub(super) fn new(task: Arc<AudioBufferRecognitionTask>) -> Self {
        Self {
            task,
            from: RATE,
            resampler: Resampler::new(RATE, RATE),
            batch: Vec::with_capacity(BATCH * 2),
            loudness: Loudness::default(),
        }
    }

    /// Takes `chunk`, which follows those before it.
    pub(super) fn feed(&mut self, chunk: &Chunk) {
        let samples = chunk.samples();
        self.loudness.hear(samples);
        if chunk.rate != self.from {
            // A microphone opened again, at another rate.
            self.from = chunk.rate;
            self.resampler = Resampler::new(chunk.rate, RATE);
        }
        self.resampler.push(samples, &mut self.batch);
        if self.batch.len() >= BATCH {
            self.flush();
        }
    }

    /// Appends what is left, and says how loud all it took was.
    pub(super) fn finish(mut self) -> Loudness {
        self.flush();
        self.loudness
    }

    fn flush(&mut self) {
        if self.batch.is_empty() {
            return;
        }
        // Samples the task does not take, as after its audio ended, are lost; the run goes on.
        self.task
            .append_interleaved_f32(f64::from(RATE), 1, &self.batch)
            .ok();
        self.batch.clear();
    }
}

/// The microphone, open and feeding the recogniser on a thread of its own, until closed.
pub(super) struct Ear {
    sound: SyncSender<Sound>,
    listening: Option<JoinHandle<Loudness>>,
}

impl Ear {
    /// Opens the default input and feeds what it hears to `task` until closed; else says why
    /// it could not.
    pub(super) fn open(task: Arc<AudioBufferRecognitionTask>) -> Result<Self, String> {
        let (sound, heard) = mpsc::sync_channel(BACKLOG);
        let faulted = Arc::new(AtomicBool::new(false));
        let microphone = Microphone::open(&sound, &faulted)?;
        let listener = Listener {
            feeding: Feeding::new(task),
            microphone: Some(microphone),
            sound: sound.clone(),
            faulted,
            watch: Watch::opened_at(Instant::now()),
        };
        let thread = std::thread::Builder::new().name("dictation microphone".to_string());
        // Not started, the listener goes, and the microphone with it.
        let listening = thread
            .spawn(move || listener.run(&heard))
            .map_err(|error| format!("The microphone could not be listened to: {error}"))?;
        Ok(Self {
            sound,
            listening: Some(listening),
        })
    }

    /// Turns the microphone off, once what it heard is with the recogniser, and says how loud
    /// that was.
    pub(super) fn close(mut self) -> Loudness {
        self.stop()
    }

    fn stop(&mut self) -> Loudness {
        let Some(listening) = self.listening.take() else {
            return Loudness::default();
        };
        // Behind what waits: the thread takes every chunk before it.
        self.sound.send(Sound::Stop).ok();
        listening.join().unwrap_or_default()
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The ear's thread: the microphone, kept open, and what it hears, fed on.
struct Listener {
    feeding: Feeding,
    microphone: Option<Microphone>,
    /// Where a microphone opened again sends what it hears.
    sound: SyncSender<Sound>,
    /// Set by a microphone that failed.
    faulted: Arc<AtomicBool>,
    /// When the microphone is taken as stalled, and when it may be opened again.
    watch: Watch,
}

impl Listener {
    /// Feeds on what `heard` brings until the run stops; then turns the microphone off, feeds on
    /// what it heard before that, and says how loud it all was.
    fn run(mut self, heard: &Receiver<Sound>) -> Loudness {
        loop {
            match heard.recv_timeout(TICK) {
                Ok(Sound::Chunk(chunk)) => self.feed(&chunk),
                Ok(Sound::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => (),
            }
            self.keep_open();
        }
        self.microphone = None;
        while let Ok(Sound::Chunk(chunk)) = heard.try_recv() {
            self.feeding.feed(&chunk);
        }
        self.feeding.finish()
    }

    fn feed(&mut self, chunk: &Chunk) {
        self.watch.heard(Instant::now());
        self.feeding.feed(chunk);
    }

    /// Opens the microphone again if it failed, at once, or stalled, after the wait [`Watch`]
    /// says; and again every [`RETRY`] while it cannot be opened.
    fn keep_open(&mut self) {
        let now = Instant::now();
        if self.faulted.swap(false, Ordering::Relaxed) {
            self.microphone = None;
        } else if self.microphone.is_some() && self.watch.is_stalled(now) {
            self.microphone = None;
            self.watch.stalled(now);
        }
        if self.microphone.is_some() || !self.watch.may_open(now) {
            return;
        }
        match Microphone::open(&self.sound, &self.faulted) {
            Ok(microphone) => {
                self.microphone = Some(microphone);
                self.watch = Watch {
                    stalls: self.watch.stalls,
                    ..Watch::opened_at(now)
                };
            }
            Err(_) => self.watch.failed(now),
        }
    }
}

/// When the microphone is taken as stalled, and when it may be opened again: told the time,
/// so that it is tested without one.
#[derive(Debug, Clone, Copy)]
struct Watch {
    /// When the microphone was opened.
    opened_at: Instant,
    /// When it last gave sound, if it has since it was opened.
    heard_at: Option<Instant>,
    /// How many times in a row it was opened again for stalling without giving sound between.
    stalls: u32,
    /// Not before then is it opened again.
    not_before: Option<Instant>,
}

impl Watch {
    /// A microphone opened `now`.
    fn opened_at(now: Instant) -> Self {
        Self {
            opened_at: now,
            heard_at: None,
            stalls: 0,
            not_before: None,
        }
    }

    /// It gave sound `now`: it works, and the next stall is waited for from the start.
    fn heard(&mut self, now: Instant) {
        self.heard_at = Some(now);
        self.stalls = 0;
    }

    /// Whether it has given nothing for too long by `now`: [`STALL`] since its last sound, or
    /// [`FIRST_SOUND`] since it was opened if it gave none yet.
    fn is_stalled(&self, now: Instant) -> bool {
        match self.heard_at {
            Some(at) => now.saturating_duration_since(at) >= STALL,
            None => now.saturating_duration_since(self.opened_at) >= FIRST_SOUND,
        }
    }

    /// It was given up on as stalled `now`: opened again after [`STALL`], twice that if it
    /// stalls again before giving sound, and so on up to [`LONGEST_WAIT`].
    fn stalled(&mut self, now: Instant) {
        self.stalls = self.stalls.saturating_add(1);
        let doubled = STALL.saturating_mul(1 << (self.stalls - 1).min(8));
        self.not_before = Some(now + doubled.min(LONGEST_WAIT));
    }

    /// It could not be opened `now`: tried again after [`RETRY`].
    fn failed(&mut self, now: Instant) {
        self.not_before = Some(now + RETRY);
    }

    /// Whether it may be opened `now`.
    fn may_open(&self, now: Instant) -> bool {
        self.not_before.is_none_or(|at| now >= at)
    }
}

/// The default input, open: what it hears goes to `sound`, and a failure sets `faulted`.
struct Microphone {
    /// Open while held: dropped, the stream stops, and its callbacks with it.
    _stream: Stream,
}

impl Microphone {
    fn open(sound: &SyncSender<Sound>, faulted: &Arc<AtomicBool>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| NO_MICROPHONE.to_string())?;
        let config = device
            .default_input_config()
            .map_err(|error| not_opened(&error))?;
        let stream = match config.sample_format() {
            SampleFormat::I16 => stream::<i16>(&device, &config, sound, faulted),
            // Anything else the unit converts to what is asked for.
            _ => stream::<f32>(&device, &config, sound, faulted),
        }
        .map_err(|error| not_opened(&error))?;
        stream.play().map_err(|error| not_opened(&error))?;
        Ok(Self { _stream: stream })
    }
}

/// An input stream on `device`, in `config` with samples of `T`, handing chunks to `sound`.
fn stream<T>(
    device: &Device,
    config: &SupportedStreamConfig,
    sound: &SyncSender<Sound>,
    faulted: &Arc<AtomicBool>,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let format = (config.channels(), config.sample_rate());
    let sound = sound.clone();
    let heard = move |data: &[T], _: &InputCallbackInfo| {
        Chunk::each(data, format, f32::from_sample_, |chunk| {
            sound.try_send(Sound::Chunk(chunk)).ok();
        });
    };
    let faulted = Arc::clone(faulted);
    let failed = move |error: cpal::Error| {
        if needs_reopening(error.kind()) {
            faulted.store(true, Ordering::Relaxed);
        }
    };
    device.build_input_stream::<T, _, _>(config.config(), heard, failed, None)
}

/// Whether a stream that reported `kind` has to be opened again: not for a glitch, a real-time
/// priority refused, or a route it followed by itself.
fn needs_reopening(kind: ErrorKind) -> bool {
    !matches!(
        kind,
        ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
    )
}

fn not_opened(error: &cpal::Error) -> String {
    format!("The microphone could not be opened: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn a_microphone_just_opened_has_a_while_to_start_and_then_may_not_pause() {
        let start = Instant::now();
        let mut watch = Watch::opened_at(start);
        assert!(!watch.is_stalled(start + FIRST_SOUND.saturating_sub(ms(1))));
        assert!(watch.is_stalled(start + FIRST_SOUND));
        // Once it gave sound, a second of nothing is a stall.
        watch.heard(start + ms(200));
        assert!(!watch.is_stalled(start + ms(200) + STALL.saturating_sub(ms(1))));
        assert!(watch.is_stalled(start + ms(200) + STALL));
        assert!(watch.may_open(start));
    }

    #[test]
    fn a_microphone_that_stalls_again_waits_longer_each_time_and_sound_starts_over() {
        let start = Instant::now();
        let mut watch = Watch::opened_at(start);
        let mut waits = Vec::new();
        for _ in 0..6 {
            watch.stalled(start);
            let wait = (0..=10_000)
                .map(ms)
                .find(|&after| watch.may_open(start + after))
                .expect("opens again");
            waits.push(wait.as_millis());
        }
        assert_eq!(waits, [1_000, 2_000, 4_000, 8_000, 8_000, 8_000]);
        // Sound in between: the next stall waits the shortest again.
        watch.heard(start);
        watch.stalled(start);
        assert!(!watch.may_open(start + STALL.saturating_sub(ms(1))));
        assert!(watch.may_open(start + STALL));
    }

    #[test]
    fn a_microphone_that_cannot_be_opened_is_tried_again_soon() {
        let start = Instant::now();
        let mut watch = Watch::opened_at(start);
        watch.failed(start);
        assert!(!watch.may_open(start + RETRY.saturating_sub(ms(1))));
        assert!(watch.may_open(start + RETRY));
    }

    #[test]
    fn a_microphone_that_went_or_changed_is_opened_again_and_a_glitch_needs_nothing() {
        assert!(needs_reopening(ErrorKind::DeviceNotAvailable));
        assert!(needs_reopening(ErrorKind::StreamInvalidated));
        assert!(needs_reopening(ErrorKind::BackendError));
        assert!(!needs_reopening(ErrorKind::Xrun));
        assert!(!needs_reopening(ErrorKind::RealtimeDenied));
        assert!(!needs_reopening(ErrorKind::DeviceChanged));
    }

    #[test]
    fn what_the_stream_gives_is_handed_on_in_chunks_of_one_channel() {
        // Two and a half chunks of stereo frames, each frame's channels apart by 0.5.
        let frames = CHUNK * 5 / 2;
        let stereo: Vec<f32> = (0..frames).flat_map(|_| [0.25, 0.75]).collect();
        let mut chunks = Vec::new();
        Chunk::each(
            &stereo,
            (2, 48_000),
            |value| value,
            |chunk| chunks.push(chunk),
        );
        let lengths: Vec<usize> = chunks.iter().map(|chunk| chunk.len).collect();
        assert_eq!(lengths, [CHUNK, CHUNK, CHUNK / 2]);
        assert!(chunks.iter().all(|chunk| chunk.rate == 48_000));
        let mixed = chunks.iter().flat_map(Chunk::samples);
        assert!(mixed.copied().all(|sample| (sample - 0.5).abs() < 1e-6));

        // Nothing comes of nothing, or of a stream without channels.
        let mut none = 0;
        let nothing: [f32; 0] = [];
        Chunk::each(&nothing, (2, 48_000), |value| value, |_| none += 1);
        Chunk::each(&[1.0_f32; 8], (0, 48_000), |value| value, |_| none += 1);
        assert_eq!(none, 0);
    }
}
