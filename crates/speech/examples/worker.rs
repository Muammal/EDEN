//! Drives a real worker process: plays a short reply out loud, then cancels a long one.
//!
//!     cargo run --release --example worker -- <EdenData folder>

use eden_speech::{client::Worker, protocol::*, worker};
use std::{path::Path, sync::mpsc, time::*};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "--worker" {
        worker::run(&args[1..]);
    }
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    let mut w = Worker::start(
        &std::env::current_exe()?,
        "--worker",
        Path::new(&args[0]),
        "af_heart",
        1.0,
        move |m| drop(tx.send(m)),
    )?;
    let wait = |what: &str, stop: &dyn Fn(&FromWorker) -> bool| -> anyhow::Result<()> {
        loop {
            let Some((turn, m)) = rx.recv_timeout(Duration::from_secs(20))? else {
                println!("{:.2} s  worker exited", start.elapsed().as_secs_f32());
                return Ok(());
            };
            println!("{:.2} s  turn {turn}: {m:?}", start.elapsed().as_secs_f32());
            if stop(&m) {
                println!("        ({what})");
                return Ok(());
            }
        }
    };
    let clip = sherpa_onnx::Wave::read(&args[1]).unwrap();
    w.send(1, ToWorker::Transcribe(clip.samples().to_vec()))?;
    wait("models were loading until here", &|m| {
        matches!(m, FromWorker::Text(_))
    })?;
    w.send(1, ToWorker::Transcribe(clip.samples().to_vec()))?;
    wait("models warm", &|m| matches!(m, FromWorker::Text(_)))?;
    for s in [
        "Hello, I'm Eden.",
        "I can hear you now,",
        "and I can answer out loud.",
        "This is what I sound like.",
    ] {
        w.send(1, ToWorker::Speak(s.into()))?;
    }
    for i in 0..4 {
        wait(if i == 3 { "all played" } else { "" }, &|m| {
            *m == FromWorker::Spoken
        })?;
    }
    for _ in 0..3 {
        w.send(
            2,
            ToWorker::Speak(
                "This long sentence should be cut off well before it reaches the end of itself."
                    .into(),
            ),
        )?;
    }
    wait("", &|m| matches!(m, FromWorker::Playing { .. }))?;
    std::thread::sleep(Duration::from_millis(700));
    w.send(3, ToWorker::Stop)?;
    w.send(3, ToWorker::Speak("Stopped.".into()))?;
    wait("cancelled, then the new turn played", &|m| {
        *m == FromWorker::Spoken
    })?;
    println!("memory: worker process {}", w.id());
    if args.len() > 2 {
        std::thread::sleep(Duration::from_secs(4));
    }
    drop(w);
    wait("", &|_| false)
}
