//! Eden's always-on ear: waits for "Hey Eden" or the talk key, then records one
//! request. Audio stays in memory and is dropped as soon as it has been used.

pub mod capture;
pub mod mic;
pub mod wake;

use anyhow::Result;
use capture::{Capture, Progress, Trigger};
use mic::{Mic, MicMessage};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wake::WakeWord;

#[derive(Clone, Debug)]
pub struct Settings {
    pub models: PathBuf,
    pub microphone: String,
    pub wake_boost: f32,
    pub wake_threshold: f32,
    pub muted: bool,
    /// Stops listening when nobody has said anything for this long.
    pub quiet: Duration,
}

#[derive(Debug)]
pub enum Event {
    /// The microphone is open and Eden is waiting.
    Ready {
        microphone: String,
    },
    /// The microphone is closed because the user muted Eden.
    Muted,
    /// The talk key was pressed while muted.
    TalkWhileMuted,
    Listening(Trigger),
    /// A finished request, 16 kHz mono.
    Heard(Trigger, Vec<f32>),
    NothingHeard(Trigger),
    /// Nobody spoke within the limit given to `Command::Expect`.
    NoReply,
    Problem(String),
}

#[derive(Debug)]
pub enum Command {
    Mute(bool),
    TalkPressed,
    TalkReleased,
    /// Listen to one request, as after the wake word.
    Talk,
    /// Drop the request that is being recorded, if any, and stop expecting one.
    Cancel,
    /// Start a request as soon as anybody speaks, with no wake word needed.
    Expect(Trigger, Option<Duration>),
    StopExpecting,
    /// Changes how long Eden listens when nobody says anything.
    Quiet(Duration),
}

enum Message {
    /// Tagged with the microphone session it came from, so that audio still in
    /// the queue after a switch is ignored.
    Mic(u32, MicMessage),
    Command(Command),
}

#[derive(Clone)]
pub struct Listener {
    tx: Sender<Message>,
    level: Level,
}

/// How loud the microphone is right now, from 0 to 1.
#[derive(Clone, Default)]
pub struct Level(Arc<AtomicU32>);

impl Level {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn set(&self, samples: &[f32]) {
        let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32;
        // From -55 dB, a quiet room, to -15 dB, somebody speaking up close.
        let db = 10.0 * power.max(1e-9).log10();
        let level = ((db + 55.0) / 40.0).clamp(0.0, 1.0);
        self.0.store(level.to_bits(), Ordering::Relaxed);
    }
}

impl Listener {
    /// Loads the wake word model and starts listening on its own thread.
    pub fn start(settings: Settings, on_event: impl Fn(Event) + Send + 'static) -> Result<Self> {
        let wake = WakeWord::new(
            &settings.models,
            wake::SPELLINGS,
            settings.wake_boost,
            settings.wake_threshold,
        )?;
        let (tx, rx) = channel();
        let level = Level::default();
        let ear = Ear {
            muted: settings.muted,
            settings,
            wake,
            tx: tx.clone(),
            on_event: Box::new(on_event),
            level: level.clone(),
            session: 0,
            mic: None,
            capture: None,
            expecting: None,
            release_at: None,
            last_audio: Instant::now(),
            next_check: Instant::now(),
            last_problem: String::new(),
        };
        std::thread::Builder::new()
            .name("eden-ear".into())
            .spawn(move || ear.run(rx))?;
        Ok(Self { tx, level })
    }

    pub fn level(&self) -> Level {
        self.level.clone()
    }

    pub fn send(&self, command: Command) {
        // Only fails if the ear thread is gone, which means Eden is shutting down.
        let _ = self.tx.send(Message::Command(command));
    }
}

const RETRY: Duration = Duration::from_secs(3);
const DEVICE_CHECK: Duration = Duration::from_secs(15);
/// The microphone delivers audio ten times a second; this long without any means
/// it has gone away, for example after sleep.
const STALLED: Duration = Duration::from_secs(4);
/// Audio from just before the talk key was released is still on its way.
const RELEASE_TAIL: Duration = Duration::from_millis(150);

struct Ear {
    settings: Settings,
    wake: WakeWord,
    tx: Sender<Message>,
    on_event: Box<dyn Fn(Event) + Send>,
    level: Level,
    muted: bool,
    session: u32,
    mic: Option<Mic>,
    capture: Option<Capture>,
    /// Waiting for speech, until the given time if there is one.
    expecting: Option<(Capture, Option<Instant>)>,
    release_at: Option<Instant>,
    last_audio: Instant,
    next_check: Instant,
    last_problem: String,
}

impl Ear {
    fn run(mut self, rx: Receiver<Message>) {
        if self.muted {
            (self.on_event)(Event::Muted);
        }
        loop {
            self.look_after_mic();
            let wait = if self.muted {
                Duration::from_secs(3600)
            } else if self.release_at.is_some() {
                RELEASE_TAIL
            } else {
                Duration::from_secs(1)
            };
            match rx.recv_timeout(wait) {
                Ok(Message::Mic(session, message)) if session == self.session => match message {
                    MicMessage::Audio(samples) => self.audio(&samples),
                    MicMessage::Failed(error) => self.lose_mic(error),
                },
                Ok(Message::Mic(..)) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Command(command)) => self.command(command),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.release_at.is_some_and(|at| Instant::now() >= at) {
                self.finish();
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Mute(true) if !self.muted => {
                self.muted = true;
                self.capture = None;
                self.expecting = None;
                self.release_at = None;
                self.close_mic();
                (self.on_event)(Event::Muted);
            }
            Command::Mute(false) if self.muted => {
                self.muted = false;
                self.next_check = Instant::now();
            }
            Command::Mute(_) => {}
            Command::TalkPressed if self.muted => (self.on_event)(Event::TalkWhileMuted),
            Command::Talk if self.muted => (self.on_event)(Event::TalkWhileMuted),
            Command::Talk => self.begin(Trigger::Button),
            Command::Cancel => {
                if self.capture.take().is_some() {
                    // What came before the recording must not count towards a wake word.
                    self.wake.restart();
                }
                self.expecting = None;
                self.release_at = None;
            }
            Command::TalkPressed => self.begin(Trigger::Hotkey),
            Command::TalkReleased => {
                if self
                    .capture
                    .as_ref()
                    .is_some_and(|c| c.trigger == Trigger::Hotkey)
                {
                    self.release_at = Some(Instant::now() + RELEASE_TAIL);
                }
            }
            Command::Expect(trigger, limit) => self.expect(trigger, limit),
            Command::StopExpecting => self.expecting = None,
            Command::Quiet(time) => self.settings.quiet = time,
        }
    }

    fn audio(&mut self, samples: &[f32]) {
        self.last_audio = Instant::now();
        self.level.set(samples);
        let Some(rate) = self.mic.as_ref().map(|m| m.rate) else {
            return;
        };
        match &mut self.capture {
            Some(capture) => {
                if capture.feed(samples) == Progress::Finished {
                    self.finish();
                }
            }
            None => {
                if self.wake.feed(rate, samples) {
                    self.begin(Trigger::WakeWord);
                } else {
                    self.await_speech(samples);
                }
            }
        }
    }

    fn expect(&mut self, trigger: Trigger, limit: Option<Duration>) {
        if self.capture.is_some() {
            return;
        }
        let Some(rate) = self.mic.as_ref().map(|m| m.rate) else {
            if limit.is_some() {
                (self.on_event)(Event::NoReply);
            }
            return;
        };
        match Capture::new(&self.settings.models, rate, trigger, self.settings.quiet) {
            Ok(capture) => self.expecting = Some((capture, limit.map(|l| Instant::now() + l))),
            Err(error) => (self.on_event)(Event::Problem(error.to_string())),
        }
    }

    fn await_speech(&mut self, samples: &[f32]) {
        let Some((capture, until)) = &mut self.expecting else {
            return;
        };
        capture.feed(samples);
        if capture.heard_speech() {
            let trigger = capture.trigger;
            self.capture = self.expecting.take().map(|(capture, _)| capture);
            (self.on_event)(Event::Listening(trigger));
        } else if until.is_some_and(|t| Instant::now() >= t) && !capture.hears_voice() {
            self.expecting = None;
            (self.on_event)(Event::NoReply);
        }
    }

    fn begin(&mut self, trigger: Trigger) {
        let Some(rate) = self.mic.as_ref().map(|m| m.rate) else {
            return;
        };
        self.release_at = None;
        self.expecting = None;
        match Capture::new(&self.settings.models, rate, trigger, self.settings.quiet) {
            Ok(capture) => {
                self.capture = Some(capture);
                (self.on_event)(Event::Listening(trigger));
            }
            Err(error) => (self.on_event)(Event::Problem(error.to_string())),
        }
    }

    fn finish(&mut self) {
        self.release_at = None;
        if let Some(capture) = self.capture.take() {
            self.wake.restart();
            let trigger = capture.trigger;
            (self.on_event)(match capture.finish() {
                Some(samples) => Event::Heard(trigger, samples),
                None => Event::NothingHeard(trigger),
            });
        }
    }

    fn close_mic(&mut self) {
        self.mic = None;
        self.session += 1;
    }

    fn lose_mic(&mut self, reason: String) {
        self.close_mic();
        self.expecting = None;
        self.finish();
        self.next_check = Instant::now() + RETRY;
        self.problem(reason);
    }

    /// Reports a problem once, not on every retry.
    fn problem(&mut self, text: String) {
        if text != self.last_problem {
            self.last_problem = text.clone();
            (self.on_event)(Event::Problem(text));
        }
    }

    fn look_after_mic(&mut self) {
        if self.muted {
            return;
        }
        if self.mic.is_some() && self.last_audio.elapsed() > STALLED {
            self.lose_mic("the microphone stopped sending audio".into());
            return;
        }
        // Never switch microphones in the middle of a request.
        if Instant::now() < self.next_check || self.capture.is_some() {
            return;
        }
        self.next_check = Instant::now() + DEVICE_CHECK;
        if let Err(error) = self.use_best_mic() {
            self.next_check = Instant::now() + RETRY;
            self.problem(error.to_string());
        }
    }

    fn use_best_mic(&mut self) -> Result<()> {
        use cpal::traits::DeviceTrait;
        let device = mic::choose(&self.settings.microphone)?;
        if let Some(current) = &self.mic {
            if device.id()? == current.id {
                return Ok(());
            }
        }
        self.close_mic();
        let (tx, session) = (self.tx.clone(), self.session);
        let mic = mic::open(device, move |m| {
            let _ = tx.send(Message::Mic(session, m));
        })?;
        self.wake.restart();
        self.last_audio = Instant::now();
        self.last_problem.clear();
        (self.on_event)(Event::Ready {
            microphone: mic.name.clone(),
        });
        self.mic = Some(mic);
        Ok(())
    }
}
