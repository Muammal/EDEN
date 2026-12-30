//! Plays sentences in order on the Windows default output, and reports when each
//! one has actually been heard.

use crate::protocol::{FromWorker, Turn};
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{DeviceType, ErrorKind, FromSample, InterfaceType, SampleFormat, SizedSample};
use sherpa_onnx::LinearResampler;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Bluetooth headphones swallow the first moments of a new stream.
const LEAD_IN: Duration = Duration::from_millis(250);
/// The longest that a finished sentence is held back for the next one.
const HOLD: Duration = Duration::from_millis(1200);
/// How long a letter takes to generate, until it has been measured.
const PER_LETTER: f32 = 0.016;
/// The output closes after this long without anything to say.
const KEEP_OPEN: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Queue {
    /// Finished sentences by number. They can arrive out of order.
    ready: BTreeMap<u64, (Turn, Vec<f32>)>,
    next: u64,
    /// Turns before this one have been cancelled.
    floor: Turn,
    /// Sentences that are not finished yet: turn, letters, and when work began.
    coming: BTreeMap<u64, (Turn, usize, Option<Instant>)>,
    per_letter: Option<f32>,
    samples: VecDeque<f32>,
    queued: u64,
    played: u64,
    /// Report `Spoken` for the turn once `played` reaches the position.
    marks: VecDeque<(u64, Turn)>,
}

impl Queue {
    /// How long sentence `number` should wait, so that the one after it is
    /// finished before `length` of audio has been played.
    fn hold(&self, number: u64, turn: Turn, length: Duration) -> Duration {
        let Some(&(next_turn, letters, began)) = self.coming.get(&(number + 1)) else {
            return Duration::ZERO;
        };
        if next_turn != turn || !self.samples.is_empty() {
            return Duration::ZERO;
        }
        let takes = letters as f32 * self.per_letter.unwrap_or(PER_LETTER);
        Duration::from_secs_f32(takes)
            .saturating_sub(began.map_or(Duration::ZERO, |at| at.elapsed()))
            .saturating_sub(length)
    }
}

#[derive(Clone)]
pub struct Player {
    shared: Arc<(Mutex<Queue>, Condvar)>,
}

struct Output {
    _stream: cpal::Stream,
    rate: u32,
    headphones: bool,
    failed: Arc<AtomicBool>,
}

impl Player {
    pub fn start(source_rate: u32, report: impl Fn(Turn, FromWorker) + Send + 'static) -> Self {
        let player = Self {
            shared: Arc::default(),
        };
        let copy = player.clone();
        std::thread::spawn(move || copy.run(source_rate, report));
        player
    }

    /// Sentence number `number` will be delivered later.
    pub fn expect(&self, number: u64, turn: Turn, letters: usize) {
        let mut q = self.shared.0.lock().unwrap();
        q.coming.insert(number, (turn, letters, None));
    }

    /// Work on sentence number `number` begins now.
    pub fn began(&self, number: u64) {
        if let Some(coming) = self.shared.0.lock().unwrap().coming.get_mut(&number) {
            coming.2 = Some(Instant::now());
        }
    }

    /// Hands over sentence number `number` (counted from 0 across all turns).
    /// Every number must be delivered exactly once, with no audio if it was skipped.
    pub fn deliver(&self, number: u64, turn: Turn, audio: Vec<f32>) {
        let mut q = self.shared.0.lock().unwrap();
        if let Some((_, letters, Some(began))) = q.coming.remove(&number) {
            if letters >= 20 && !audio.is_empty() {
                let took = began.elapsed().as_secs_f32() / letters as f32;
                q.per_letter = Some(q.per_letter.map_or(took, |old| (old + took) / 2.0));
            }
        }
        q.ready.insert(number, (turn, audio));
        drop(q);
        self.shared.1.notify_all();
    }

    /// Goes quiet and forgets everything before `floor`.
    pub fn cancel_before(&self, floor: Turn) {
        let mut q = self.shared.0.lock().unwrap();
        q.floor = q.floor.max(floor);
        q.marks.clear();
        // A few milliseconds of fade avoid a click.
        let keep = q.samples.len().min(256);
        q.samples.truncate(keep);
        for (i, s) in q.samples.iter_mut().enumerate() {
            *s *= 1.0 - i as f32 / keep as f32;
        }
        q.queued = q.played + keep as u64;
    }

    fn run(self, source_rate: u32, report: impl Fn(Turn, FromWorker)) {
        let (lock, wake) = &*self.shared;
        let mut output: Option<Output> = None;
        let mut busy_at = Instant::now();
        let mut playing: Option<Turn> = None;
        loop {
            let (number, sentence, spoken, idle) = {
                let q = lock.lock().unwrap();
                let idle = q.marks.is_empty() && q.samples.is_empty();
                let wait = Duration::from_millis(if idle { 500 } else { 20 });
                let mut q = wake
                    .wait_timeout_while(q, wait, |q| !q.ready.contains_key(&q.next))
                    .unwrap()
                    .0;
                let mut spoken = Vec::new();
                while q.marks.front().is_some_and(|(at, _)| *at <= q.played) {
                    spoken.push(q.marks.pop_front().unwrap().1);
                }
                let next = q.next;
                let sentence = q.ready.remove(&next).inspect(|_| q.next += 1);
                let sentence = sentence.filter(|(turn, _)| *turn >= q.floor);
                (next, sentence, spoken, idle)
            };
            for turn in spoken {
                report(turn, FromWorker::Spoken);
            }
            if output
                .as_ref()
                .is_some_and(|o| o.failed.load(Ordering::Relaxed))
            {
                output = None;
                // Carry on with the rest on whatever output Windows offers now.
                if !lock.lock().unwrap().samples.is_empty() {
                    output = self.open().ok();
                    if output.is_none() {
                        let mut q = lock.lock().unwrap();
                        q.samples.clear();
                        q.played = q.queued;
                    }
                }
            }
            if !idle || sentence.is_some() {
                busy_at = Instant::now();
            } else if busy_at.elapsed() > KEEP_OPEN {
                output = None;
            }
            let Some((turn, audio)) = sentence else {
                continue;
            };
            if audio.is_empty() {
                self.push(audio, Some(turn));
                continue;
            }
            let length = Duration::from_secs_f32(audio.len() as f32 / source_rate as f32);
            let held = Instant::now();
            while held.elapsed() < HOLD {
                let q = lock.lock().unwrap();
                if turn < q.floor || q.hold(number, turn, length).is_zero() {
                    break;
                }
                drop(wake.wait_timeout(q, Duration::from_millis(20)).unwrap());
            }
            if output.is_none() {
                match self.open() {
                    Ok(o) => {
                        self.push(
                            vec![0.0; (o.rate as f32 * LEAD_IN.as_secs_f32()) as usize],
                            None,
                        );
                        output = Some(o);
                    }
                    Err(error) => {
                        report(
                            turn,
                            FromWorker::Problem(format!("no sound output: {error}")),
                        );
                        report(turn, FromWorker::Spoken);
                        continue;
                    }
                }
            }
            let o = output.as_ref().unwrap();
            let audio = match LinearResampler::create(source_rate as i32, o.rate as i32) {
                Some(r) if o.rate != source_rate => r.resample(&audio, true),
                _ => audio,
            };
            self.push(audio, Some(turn));
            if playing != Some(turn) {
                playing = Some(turn);
                report(
                    turn,
                    FromWorker::Playing {
                        headphones: o.headphones,
                    },
                );
            }
        }
    }

    fn push(&self, audio: Vec<f32>, turn: Option<Turn>) {
        let mut q = self.shared.0.lock().unwrap();
        // The turn may have been cancelled while its audio was being converted.
        if turn.is_some_and(|t| t < q.floor) {
            return;
        }
        q.queued += audio.len() as u64;
        q.samples.extend(audio);
        if let Some(turn) = turn {
            let at = q.queued;
            q.marks.push_back((at, turn));
        }
    }

    fn open(&self) -> Result<Output> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| anyhow!("Windows has no output device"))?;
        let headphones = device.description().is_ok_and(|d| {
            matches!(
                d.device_type(),
                DeviceType::Headphones | DeviceType::Headset
            ) || d.interface_type() == InterfaceType::Bluetooth
                || d.name().to_lowercase().starts_with("head")
        });
        let config = device.default_output_config()?;
        let failed = Arc::new(AtomicBool::new(false));
        let stream = match config.sample_format() {
            SampleFormat::F32 => self.build::<f32>(&device, config, failed.clone()),
            SampleFormat::I16 => self.build::<i16>(&device, config, failed.clone()),
            SampleFormat::I32 => self.build::<i32>(&device, config, failed.clone()),
            other => Err(anyhow!("unsupported output format {other}")),
        }?;
        stream.play()?;
        Ok(Output {
            _stream: stream,
            rate: config.sample_rate(),
            headphones,
            failed,
        })
    }

    fn build<T: SizedSample + FromSample<f32>>(
        &self,
        device: &cpal::Device,
        config: cpal::SupportedStreamConfig,
        failed: Arc<AtomicBool>,
    ) -> Result<cpal::Stream> {
        let shared = self.shared.clone();
        let channels = config.channels() as usize;
        Ok(device.build_output_stream(
            config.into(),
            move |data: &mut [T], _: &_| {
                let mut q = shared.0.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let sample = match q.samples.pop_front() {
                        Some(s) => {
                            q.played += 1;
                            s
                        }
                        None => 0.0,
                    };
                    frame.fill(T::from_sample(sample));
                }
            },
            move |error| match error.kind() {
                ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
                _ => failed.store(true, Ordering::Relaxed),
            },
            None,
        )?)
    }
}
