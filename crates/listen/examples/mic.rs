//! Shows how loud the microphone is and when the wake word fires. Saves nothing.
//!
//!     cargo run --release --example mic -- <models dir> [microphone name] [seconds]

use eden_listen::{mic::*, wake::*};
use std::{path::Path, sync::mpsc, time::*};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    use cpal::traits::{DeviceTrait, HostTrait};
    let speaker = cpal::default_host()
        .default_output_device()
        .and_then(|d| d.description().ok());
    println!("sounds play on: {:?}", speaker.map(|d| d.name().to_owned()));
    println!("microphones: {:?}", list()?);
    let (tx, rx) = mpsc::channel();
    let device = choose(args.get(1).map_or("auto", |s| s))?;
    let mic = open(device, move |m| drop(tx.send(m)))?;
    println!("using {} at {} Hz", mic.name, mic.rate);
    let mut wake = WakeWord::new(Path::new(&args[0]), SPELLINGS, 2.0, 0.08)?;
    let start = Instant::now();
    let limit = args.get(2).map_or(Ok(10), |s| s.parse())?;
    let mut peaks = Vec::new();
    while start.elapsed() < Duration::from_secs(limit) {
        match rx.recv_timeout(Duration::from_secs(2))? {
            MicMessage::Audio(a) => {
                peaks.push(a.iter().fold(0.0f32, |m, s| m.max(s.abs())));
                if wake.feed(mic.rate, &a) {
                    println!("{:.1} s: woke", start.elapsed().as_secs_f32());
                }
            }
            MicMessage::Failed(e) => println!("failed: {e}"),
        }
        if peaks.len() == 10 {
            println!(
                "{:.1} s: peak {:.4}",
                start.elapsed().as_secs_f32(),
                peaks.drain(..).fold(0.0, f32::max)
            );
        }
    }
    Ok(())
}
