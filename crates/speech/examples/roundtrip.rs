//! Speaks sentences, listens to the result, and shows what was understood.
//!
//!     cargo run --release --example roundtrip -- <models dir> [voice] [sentences]

use eden_speech::engine::*;
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let models = Path::new(&args[0]);
    let start = Instant::now();
    let ears = Ears::load(models)?;
    println!("ears loaded in {:.2} s", start.elapsed().as_secs_f32());
    let start = Instant::now();
    let voice = Voice::load(models)?;
    let manner = Manner::new(args.get(1).map_or(BEST_VOICE, |s| s), 1.0);
    println!("voice loaded in {:.2} s", start.elapsed().as_secs_f32());
    let own: Vec<_> = args.iter().skip(2).map(String::as_str).collect();
    let usual = [
        "Sure, here you go.",
        "What is the weather like in Berlin tomorrow afternoon?",
        "Turn the volume down to thirty percent and open my browser.",
        "The meeting with Doctor Smith starts at 4:30, and it costs $25.",
    ];
    for text in if own.is_empty() { usual.to_vec() } else { own } {
        let start = Instant::now();
        let audio = voice.speak(text, manner)?;
        let (spoke, secs) = (
            start.elapsed().as_secs_f32(),
            audio.len() as f32 / voice.rate() as f32,
        );
        let to16 = sherpa_onnx::LinearResampler::create(voice.rate() as i32, 16_000).unwrap();
        let start = Instant::now();
        let heard = ears.transcribe(&to16.resample(&audio, true))?;
        println!("{secs:.1} s of audio, spoken in {spoke:.2} s, understood in {:.2} s\n  said:  {text}\n  heard: {heard}", start.elapsed().as_secs_f32());
    }
    Ok(())
}
