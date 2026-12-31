//! Runs the real wake word and request capture over WAV files.
//!
//!     cargo run --release --example detect -- <models dir> <boost> <threshold> a.wav b.wav ...
//!
//! Prints one line per file: name, seconds, wake count, seconds of request heard.

use eden_listen::{
    capture::*,
    wake::{WakeWord, SPELLINGS},
};
use std::path::Path;
use std::time::Duration;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let models = Path::new(&args[0]);
    // Set SPELLINGS="a b c|d e f" to try other ways of writing the phrase.
    let custom = std::env::var("SPELLINGS").unwrap_or_default();
    let spellings: Vec<&str> = if custom.is_empty() {
        SPELLINGS.to_vec()
    } else {
        custom.split('|').collect()
    };
    let mut wake = WakeWord::new(models, &spellings, args[1].parse()?, args[2].parse()?)?;
    for path in &args[3..] {
        let wave = sherpa_onnx::Wave::read(path).ok_or_else(|| anyhow::anyhow!("{path}"))?;
        let rate = wave.sample_rate() as u32;
        let mut audio = wave.samples().to_vec();
        audio.extend(vec![0.0; rate as usize * 2]);
        let (mut wakes, mut heard) = (Vec::new(), Vec::new());
        let mut capture: Option<Capture> = None;
        for (i, block) in audio.chunks(rate as usize / 10).enumerate() {
            if let Some(c) = &mut capture {
                if c.feed(block) == Progress::Finished {
                    heard.push(
                        capture
                            .take()
                            .unwrap()
                            .finish()
                            .map(|s| s.len() as f32 / RATE as f32),
                    );
                    wake.restart();
                }
            } else if wake.feed(rate, block) {
                wakes.push(i as f32 / 10.0);
                capture = Some(Capture::new(
                    models,
                    rate,
                    Trigger::WakeWord,
                    Duration::from_secs(10),
                )?);
            }
        }
        if let Some(c) = capture {
            heard.push(c.finish().map(|s| s.len() as f32 / RATE as f32));
        }
        wake.restart();
        let name = Path::new(path).file_name().unwrap().to_string_lossy();
        println!(
            "{name}\t{:.1}\t{}\t{wakes:?}\t{heard:?}",
            audio.len() as f32 / rate as f32,
            wakes.len()
        );
    }
    Ok(())
}
