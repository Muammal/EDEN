//! The speech worker process. It holds the big models, so Eden gets all of that
//! memory back simply by closing it.

use crate::engine::{Ears, Manner, Voice};
use crate::player::Player;
use crate::protocol::{FromWorker, ToWorker, Turn};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};

/// Sentences generated side by side.
const LANES: usize = 2;

/// Sentences the player has not been told about: number, turn, letters.
type Coming = Arc<Mutex<Vec<(u64, Turn, usize)>>>;

fn tell(coming: &Coming, player: &Player) {
    for (number, turn, letters) in coming.lock().unwrap().drain(..) {
        player.expect(number, turn, letters);
    }
}

type Report = Arc<dyn Fn(Turn, FromWorker) + Send + Sync>;
struct Sentence {
    number: u64,
    turn: Turn,
    text: String,
    manner: Manner,
    /// The first sentence of a turn is generated alone, so the reply starts sooner.
    first: bool,
}

/// Runs until Eden closes the worker's stdin. Arguments: models folder, voice, speed.
pub fn run(args: &[String]) -> ! {
    let models = PathBuf::from(args.first().map_or("", |s| s));
    let speed = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let mut manner = Manner::new(args.get(1).map_or("", |s| s), speed);

    let out = Mutex::new(std::io::stdout());
    let report: Report = Arc::new(move |turn, message: FromWorker| {
        if message.write(&mut *out.lock().unwrap(), turn).is_err() {
            std::process::exit(0); // Eden is gone.
        }
    });
    let floor = Arc::new(AtomicU32::new(0));
    let player: Arc<Mutex<Option<Player>>> = Arc::default();
    let coming = Coming::default();

    let (to_ears, ears_in) = channel::<(Turn, Vec<f32>)>();
    {
        let (models, report) = (models.clone(), report.clone());
        std::thread::spawn(move || listen(models, ears_in, report));
    }
    let (to_voice, voice_in) = channel::<Sentence>();
    {
        let (report, floor, player) = (report.clone(), floor.clone(), player.clone());
        let coming = coming.clone();
        std::thread::spawn(move || match Voice::load(&models) {
            Ok(voice) => speak(voice, voice_in, report, floor, player, coming),
            Err(error) => {
                for Sentence { turn, .. } in voice_in {
                    report(turn, FromWorker::Problem(format!("{error:#}")));
                    report(turn, FromWorker::Spoken);
                }
            }
        });
    }

    let mut stdin = std::io::stdin().lock();
    let mut number = 0;
    let mut last_spoken = None;
    while let Ok((turn, message)) = ToWorker::read(&mut stdin) {
        match message {
            ToWorker::Transcribe(samples) => drop(to_ears.send((turn, samples))),
            ToWorker::Speak(text) => {
                let letters = text.chars().count();
                coming.lock().unwrap().push((number, turn, letters));
                if let Some(player) = &*player.lock().unwrap() {
                    tell(&coming, player);
                }
                let _ = to_voice.send(Sentence {
                    number,
                    turn,
                    text,
                    manner,
                    first: last_spoken != Some(turn),
                });
                last_spoken = Some(turn);
                number += 1;
            }
            ToWorker::Voice(name, speed) => manner = Manner::new(&name, speed),
            ToWorker::Stop => {
                floor.fetch_max(turn, Ordering::SeqCst);
                if let Some(player) = &*player.lock().unwrap() {
                    player.cancel_before(turn);
                }
            }
        }
    }
    std::process::exit(0)
}

fn listen(models: PathBuf, requests: Receiver<(Turn, Vec<f32>)>, report: Report) {
    let ears = Ears::load(&models);
    for (turn, samples) in requests {
        let result = match &ears {
            Ok(ears) => ears.transcribe(&samples).map_err(|e| format!("{e:#}")),
            Err(error) => Err(format!("{error:#}")),
        };
        report(
            turn,
            result.map_or_else(FromWorker::Problem, FromWorker::Text),
        );
    }
}

fn speak(
    voice: Voice,
    sentences: Receiver<Sentence>,
    report: Report,
    floor: Arc<AtomicU32>,
    slot: Arc<Mutex<Option<Player>>>,
    coming: Coming,
) {
    let player = {
        let report = report.clone();
        Player::start(voice.rate(), move |turn, message| report(turn, message))
    };
    // A stop may have arrived while the model was loading.
    player.cancel_before(floor.load(Ordering::SeqCst));
    {
        let mut slot = slot.lock().unwrap();
        tell(&coming, &player);
        *slot = Some(player.clone());
    }
    let (voice, sentences) = (Arc::new(voice), Arc::new(Mutex::new(sentences)));
    // The latest turn whose first sentence is done.
    let started: Arc<(Mutex<Turn>, Condvar)> = Arc::default();
    for _ in 0..LANES {
        let (voice, sentences, player) = (voice.clone(), sentences.clone(), player.clone());
        let (report, floor, started) = (report.clone(), floor.clone(), started.clone());
        std::thread::spawn(move || loop {
            let next = sentences.lock().unwrap().recv();
            let Ok(Sentence {
                number,
                turn,
                text,
                manner,
                first,
            }) = next
            else {
                return;
            };
            if !first {
                let done = started.0.lock().unwrap();
                drop(started.1.wait_while(done, |done| *done < turn).unwrap());
            }
            let cancelled = turn < floor.load(Ordering::SeqCst);
            player.began(number);
            let audio = if cancelled {
                Ok(Vec::new())
            } else {
                voice.speak(&text, manner)
            };
            player.deliver(
                number,
                turn,
                audio.unwrap_or_else(|error| {
                    report(turn, FromWorker::Problem(format!("{error:#}")));
                    Vec::new()
                }),
            );
            if first {
                let mut done = started.0.lock().unwrap();
                *done = turn.max(*done);
                started.1.notify_all();
            }
        });
    }
}
