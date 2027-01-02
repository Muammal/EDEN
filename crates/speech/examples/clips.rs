//! Writes sentences as 16 kHz WAV files in many voices, to test the wake word.
//!
//!     cargo run --release --example clips -- <models dir> <out dir> <name> <every nth voice> [sentences]

use eden_speech::engine::*;
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let voice = Voice::load(Path::new(&args[0]))?;
    let to16 = || sherpa_onnx::LinearResampler::create(voice.rate() as i32, 16_000).unwrap();
    for (v, name) in VOICES.iter().enumerate().step_by(args[3].parse()?) {
        for (i, text) in args[4..].iter().enumerate() {
            let speed = [0.9, 1.1, 1.3][(v + i) % 3];
            let mut audio = vec![0.0; 8_000];
            audio.extend(to16().resample(&voice.speak(text, Manner::new(name, speed))?, true));
            let file = Path::new(&args[1]).join(format!("{}_{i}_{name}.wav", args[2]));
            anyhow::ensure!(sherpa_onnx::write(&file.to_string_lossy(), &audio, 16_000));
        }
    }
    Ok(())
}
