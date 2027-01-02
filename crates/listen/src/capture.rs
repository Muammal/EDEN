//! Records one request and works out when the person has finished speaking.

use anyhow::{anyhow, Result};
use sherpa_onnx::{LinearResampler, VadModelConfig, VoiceActivityDetector};
use std::path::Path;
use std::time::Duration;

pub const RATE: u32 = 16_000;

/// This much silence after speech ends the request.
const END_SILENCE_SECS: f32 = 0.9;
/// A short sound right after the wake word may be its end, or a request such as
/// "stop". The person gets this long to go on.
const PAUSE_AFTER_WAKING_SECS: f32 = 2.0;
/// Less speech than this is a cough or the end of the wake word.
const MIN_SPEECH_SECS: f32 = 0.3;
const MAX_SECS: f32 = 30.0;
/// While waiting for speech, only this much audio from before it is kept.
const LEAD_SECS: f32 = 0.6;
/// The request begins this long before speech was noticed. Recognisers do
/// worse, or return nothing at all, when a request begins with silence.
const START_SECS: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    WakeWord,
    Hotkey,
    /// The microphone button in the window.
    Button,
    /// The user answered Eden without repeating the wake word.
    FollowUp,
    /// The user started talking while Eden was speaking.
    Interruption,
    /// The user went on after a pause, before Eden had begun to answer.
    More,
    /// The user says whether Eden may do what it has just asked about.
    Answer,
}

impl Trigger {
    /// Set off by any speech, so the words may not have been meant for Eden.
    pub fn by_speech(self) -> bool {
        matches!(
            self,
            Trigger::FollowUp | Trigger::Interruption | Trigger::More | Trigger::Answer
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Continue,
    Finished,
}

pub struct Capture {
    pub trigger: Trigger,
    vad: VoiceActivityDetector,
    resampler: Option<LinearResampler>,
    samples: Vec<f32>,
    /// Seconds of speech so far, and how long it has been quiet since.
    speech: f32,
    silence: f32,
    /// Where in `samples` the speech was first noticed.
    start: Option<usize>,
    /// Gives up if nobody speaks for this many seconds.
    quiet: f32,
}

impl Capture {
    pub fn new(models: &Path, rate: u32, trigger: Trigger, quiet: Duration) -> Result<Self> {
        let mut config = VadModelConfig::default();
        config.silero_vad.model = Some(
            models
                .join("silero_vad_v5.onnx")
                .to_string_lossy()
                .into_owned(),
        );
        config.silero_vad.threshold = 0.5;
        config.silero_vad.min_silence_duration = 0.1;
        config.silero_vad.min_speech_duration = 0.1;
        config.silero_vad.window_size = 512;
        config.silero_vad.max_speech_duration = MAX_SECS;
        config.sample_rate = RATE as i32;
        config.num_threads = 1;
        config.provider = Some("cpu".into());
        let vad = VoiceActivityDetector::create(&config, MAX_SECS + 5.0)
            .ok_or_else(|| anyhow!("the voice detection model could not be loaded"))?;
        let resampler = if rate == RATE {
            None
        } else {
            Some(
                LinearResampler::create(rate as i32, RATE as i32)
                    .ok_or_else(|| anyhow!("cannot convert audio from {rate} Hz"))?,
            )
        };
        Ok(Self {
            trigger,
            vad,
            resampler,
            samples: Vec::new(),
            speech: 0.0,
            silence: 0.0,
            start: None,
            quiet: quiet.as_secs_f32().min(MAX_SECS),
        })
    }

    pub fn feed(&mut self, samples: &[f32]) -> Progress {
        let converted;
        let samples = match &self.resampler {
            Some(r) => {
                converted = r.resample(samples, false);
                &converted[..]
            }
            None => samples,
        };
        let secs = samples.len() as f32 / RATE as f32;
        self.samples.extend_from_slice(samples);
        self.vad.accept_waveform(samples);
        while !self.vad.is_empty() {
            self.vad.pop();
        }
        if self.vad.detected() {
            let before = self.samples.len() - samples.len();
            self.start.get_or_insert(before);
            self.speech += secs;
            self.silence = 0.0;
        } else {
            self.silence += secs;
            // That was only a cough or the end of the wake word.
            if !self.heard_speech() && self.silence >= START_SECS {
                self.start = None;
            }
        }
        if self.trigger.by_speech() && !self.heard_speech() {
            if self.silence >= LEAD_SECS {
                self.speech = 0.0;
                let extra = self
                    .samples
                    .len()
                    .saturating_sub((LEAD_SECS * RATE as f32) as usize);
                self.samples.drain(..extra);
                self.start = None;
            }
            return Progress::Continue;
        }
        let done = self.seconds() >= MAX_SECS
            || (self.trigger != Trigger::Hotkey
                && if self.heard_speech() {
                    self.silence >= self.end_silence()
                } else {
                    self.seconds() >= self.quiet && self.silence > 0.0
                });
        if done {
            Progress::Finished
        } else {
            Progress::Continue
        }
    }

    fn end_silence(&self) -> f32 {
        let at_once = self.start.is_some_and(|s| (s as f32) < 0.3 * RATE as f32);
        if self.trigger == Trigger::WakeWord && at_once && self.speech < 0.7 {
            PAUSE_AFTER_WAKING_SECS
        } else {
            END_SILENCE_SECS
        }
    }

    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / RATE as f32
    }

    /// Is somebody speaking right now?
    pub fn hears_voice(&self) -> bool {
        self.vad.detected()
    }

    pub fn heard_speech(&self) -> bool {
        self.speech >= MIN_SPEECH_SECS
    }

    /// The recorded request as 16 kHz mono, or `None` if nobody spoke.
    pub fn finish(self) -> Option<Vec<f32>> {
        if !self.heard_speech() {
            return None;
        }
        let lead = (START_SECS * RATE as f32) as usize;
        let start = self.start.unwrap_or(0).saturating_sub(lead);
        Some(self.samples[start..].to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Duration = Duration::from_secs(10);

    /// These need the models and the spoken test phrases, so they are skipped
    /// on a computer without them.
    fn setup() -> Option<(std::path::PathBuf, Vec<f32>)> {
        let data = std::path::PathBuf::from(std::env::var_os("USERPROFILE")?).join("EdenData");
        let clip = data.join("setup/wavs/yes_David_0_1.wav");
        let wave = sherpa_onnx::Wave::read(clip.to_str()?)?;
        Some((data.join("models"), wave.samples().to_vec()))
    }

    fn blocks(audio: &[f32]) -> impl Iterator<Item = &[f32]> {
        audio.chunks(RATE as usize / 10)
    }

    #[test]
    fn waits_quietly_then_keeps_the_start_of_speech() {
        let Some((models, speech)) = setup() else {
            return;
        };
        let mut c = Capture::new(&models, RATE, Trigger::FollowUp, QUIET).unwrap();
        for block in blocks(&vec![0.0; RATE as usize * 40]) {
            assert_eq!(c.feed(block), Progress::Continue);
        }
        assert!(c.seconds() < 1.0 && !c.heard_speech());
        let mut audio = speech.clone();
        audio.extend(vec![0.0; RATE as usize * 2]);
        let finished = blocks(&audio).any(|b| c.feed(b) == Progress::Finished);
        assert!(finished);
        // All of the speech is there, with some silence on both sides.
        assert!(c.seconds() > speech.len() as f32 / RATE as f32 - 0.5);
    }

    #[test]
    fn gives_up_after_the_wake_word_if_nobody_speaks() {
        let Some((models, _)) = setup() else { return };
        for (quiet, expected) in [(QUIET, 95..=105), (Duration::from_secs(5), 45..=55)] {
            let mut c = Capture::new(&models, RATE, Trigger::WakeWord, quiet).unwrap();
            let blocks_fed = blocks(&vec![0.0; RATE as usize * 15])
                .take_while(|b| c.feed(b) == Progress::Continue)
                .count();
            assert!(expected.contains(&blocks_fed), "{blocks_fed}");
            assert!(c.finish().is_none());
        }
    }
}
