//! The two speech models: Parakeet turns audio into text, Kokoro text into audio.

use crate::{smooth, sounds};
use anyhow::{anyhow, ensure, Context, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts, OfflineTtsConfig,
};
use std::ops::Range;
use std::path::Path;
use std::sync::Mutex;

const ASR: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8";
const TTS: &str = "kokoro-multi-lang-v1_0";

/// Kokoro's English voices in model order. af/am are American, bf/bm are British.
pub const VOICES: [&str; 28] = [
    "af_alloy",
    "af_aoede",
    "af_bella",
    "af_heart",
    "af_jessica",
    "af_kore",
    "af_nicole",
    "af_nova",
    "af_river",
    "af_sarah",
    "af_sky",
    "am_adam",
    "am_echo",
    "am_eric",
    "am_fenrir",
    "am_liam",
    "am_michael",
    "am_onyx",
    "am_puck",
    "am_santa",
    "bf_alice",
    "bf_emma",
    "bf_isabella",
    "bf_lily",
    "bm_daniel",
    "bm_fable",
    "bm_george",
    "bm_lewis",
];
/// For a voice that does not exist, or no longer.
pub const BEST_VOICE: &str = "af_heart";

/// Who speaks, and how fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    speaker: i32,
    british: bool,
    speed: f32,
}

impl Manner {
    pub fn new(voice: &str, speed: f32) -> Self {
        let find = |name: &str| VOICES.iter().position(|v| *v == name);
        let speaker = find(voice).or(find(BEST_VOICE)).unwrap_or_default();
        Self {
            speaker: speaker as i32,
            british: VOICES[speaker].starts_with('b'),
            speed: speed.clamp(0.5, 2.0),
        }
    }
}

fn file(models: &Path, dir: &str, name: &str) -> Result<Option<String>> {
    let path = models.join(dir).join(name);
    ensure!(
        path.is_file(),
        "missing speech model file {}",
        path.display()
    );
    Ok(Some(path.to_string_lossy().into_owned()))
}

pub struct Ears(OfflineRecognizer);

impl Ears {
    pub fn load(models: &Path) -> Result<Self> {
        let mut config = OfflineRecognizerConfig::default();
        let transducer = &mut config.model_config.transducer;
        transducer.encoder = file(models, ASR, "encoder.int8.onnx")?;
        transducer.decoder = file(models, ASR, "decoder.int8.onnx")?;
        transducer.joiner = file(models, ASR, "joiner.int8.onnx")?;
        config.model_config.model_type = Some("nemo_transducer".into());
        config.model_config.tokens = file(models, ASR, "tokens.txt")?;
        config.model_config.provider = Some("cpu".into());
        config.model_config.num_threads = 4;
        OfflineRecognizer::create(&config)
            .map(Self)
            .ok_or_else(|| anyhow!("the speech recognition model could not be loaded"))
    }

    /// Takes 16 kHz mono audio.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String> {
        let text = self.decode(samples)?;
        if !text.is_empty() {
            return Ok(text);
        }
        // The model sometimes returns nothing because of a pause. Without the
        // pauses it understands the same words, if not always at the first try.
        for margin in [0.12, 0.3, 0.0] {
            let parts: Vec<String> = speech_in(samples, margin)
                .into_iter()
                .map(|part| self.decode(&samples[part]))
                .collect::<Result<_>>()?;
            let text = parts.join(" ").trim().to_owned();
            if !text.is_empty() {
                return Ok(text);
            }
        }
        Ok(String::new())
    }

    fn decode(&self, samples: &[f32]) -> Result<String> {
        let stream = self.0.create_stream();
        stream.accept_waveform(16_000, samples);
        self.0.decode(&stream);
        let result = stream
            .get_result()
            .context("speech recognition gave no result")?;
        Ok(result.text.trim().to_owned())
    }
}

/// The parts of 16 kHz audio in which somebody seems to speak, judged by loudness,
/// with `margin` seconds around each.
fn speech_in(samples: &[f32], margin: f32) -> Vec<Range<usize>> {
    const FRAME: usize = 320; // 20 ms
    const PAUSE: usize = 20; // frames
    let margin = (margin * 16_000.0) as usize;
    let level: Vec<f32> = samples
        .chunks(FRAME)
        .map(|c| 10.0 * (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32 + 1e-10).log10())
        .collect();
    let mut sorted = level.clone();
    sorted.sort_by(f32::total_cmp);
    let (Some(quiet), Some(loud)) = (sorted.get(sorted.len() / 20), sorted.last()) else {
        return Vec::new();
    };
    let enough = quiet + (loud - quiet) * 0.4;
    let mut parts: Vec<Range<usize>> = Vec::new();
    for (i, _) in level.iter().enumerate().filter(|(_, l)| **l > enough) {
        match parts.last_mut() {
            Some(part) if i - part.end < PAUSE => part.end = i + 1,
            _ => parts.push(i..i + 1),
        }
    }
    parts
        .into_iter()
        .filter(|p| p.len() > 4)
        .map(|p| {
            (p.start * FRAME).saturating_sub(margin)..(p.end * FRAME + margin).min(samples.len())
        })
        .collect()
}

pub struct Voice {
    tts: OfflineTts,
    /// espeak keeps global state, so only one sentence at a time may use it.
    espeak: Mutex<()>,
}

impl Voice {
    pub fn load(models: &Path) -> Result<Self> {
        let mut config = OfflineTtsConfig::default();
        config.model.kokoro.model = file(models, TTS, "model.onnx")?;
        config.model.kokoro.voices = file(models, TTS, "voices.bin")?;
        config.model.kokoro.tokens = file(models, TTS, "tokens.txt")?;
        config.model.kokoro.length_scale = 1.0;
        config.model.provider = Some("cpu".into());
        config.model.num_threads = 4;
        let tts = OfflineTts::create(&config)
            .ok_or_else(|| anyhow!("the voice model could not be loaded"))?;
        Ok(Self {
            tts,
            espeak: Mutex::new(()),
        })
    }

    pub fn rate(&self) -> u32 {
        self.tts.sample_rate() as u32
    }

    pub fn speak(&self, text: &str, manner: Manner) -> Result<Vec<f32>> {
        // espeak calls British English plain "en".
        let language = if manner.british { "en" } else { "en-us" };
        let sentences: Vec<Vec<i32>> = {
            let _one_at_a_time = self.espeak.lock().unwrap();
            let phonemes = piper_phonemize::phonemize(text, language)
                .context("could not work out how to say this")?;
            (0..phonemes.num_sentences())
                .filter_map(|i| phonemes.get_phonemes(i))
                .map(|s| rewrite(&s, manner.british))
                .filter(|s| !s.is_empty())
                .collect()
        };
        if sentences.is_empty() {
            return Ok(Vec::new());
        }
        let spoken: Vec<String> = sentences
            .iter()
            .map(|s| s.iter().filter_map(|c| char::from_u32(*c as u32)).collect())
            .collect();
        let pauses = smooth::pauses(&spoken.join(" "));
        let config = GenerationConfig {
            sid: manner.speaker,
            speed: manner.speed,
            phoneme_codepoints: Some(sentences),
            ..Default::default()
        };
        let audio = self
            .tts
            .generate_with_config("", &config, None::<fn(&[f32], f32) -> bool>)
            .context("the voice model could not say this")?;
        Ok(smooth::smooth(
            audio.samples().to_vec(),
            self.rate(),
            &pauses,
        ))
    }
}

fn rewrite(sounds: &[i32], british: bool) -> Vec<i32> {
    let text: String = sounds
        .iter()
        .filter_map(|c| char::from_u32(*c as u32))
        .collect();
    let text = sounds::for_kokoro(&text, british);
    text.chars().map(|c| c as i32).collect()
}
