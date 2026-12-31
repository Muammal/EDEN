//! From the microphone to words, for people who pause after "Hey Eden".
//! Needs the models and a spoken test phrase, and is skipped without them.

use eden_listen::capture::{Capture, Progress, Trigger};
use eden_speech::engine::Ears;
use sherpa_onnx::{LinearResampler, Wave};
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn a_pause_before_the_request_does_not_lose_it() {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return;
    };
    let data = PathBuf::from(home).join("EdenData");
    let clip = data.join("setup/wavs/yes_David_0_1.wav");
    let Some(wave) = clip.to_str().and_then(Wave::read) else {
        return;
    };
    let models = data.join("models");
    let ears = Ears::load(&models).unwrap();
    for (word_end, pause) in [(0, 0), (0, 1500), (0, 3000), (100, 1000), (100, 1500)] {
        // The end of the wake word, the pause, the request, and quiet.
        let mut audio = wave.samples()[8000..8000 + word_end * 16].to_vec();
        audio.extend(vec![0.0; pause * 16]);
        audio.extend(wave.samples());
        audio.extend(vec![0.0; 40_000]);
        for (i, s) in audio.iter_mut().enumerate() {
            *s += ((i * 7919) % 101) as f32 * 1e-5 - 5e-4;
        }
        let audio = LinearResampler::create(16_000, 48_000)
            .unwrap()
            .resample(&audio, true);
        let mut capture =
            Capture::new(&models, 48_000, Trigger::WakeWord, Duration::from_secs(10)).unwrap();
        assert!(audio
            .chunks(4800)
            .any(|b| capture.feed(b) == Progress::Finished));
        let text = ears.transcribe(&capture.finish().unwrap()).unwrap();
        assert!(
            text.split_whitespace().count() > 2,
            "after {pause} ms: {text:?}"
        );
    }
}
