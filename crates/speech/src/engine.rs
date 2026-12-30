//! The two speech models: Moonshine turns audio into text, Kokoro text into audio.

use anyhow::{anyhow, ensure, Context, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts, OfflineTtsConfig,
};
use std::path::Path;
use std::sync::Mutex;

const ASR: &str = "sherpa-onnx-moonshine-base-en-quantized-2026-02-27";
const TTS: &str = "kokoro-int8-en-v0_19";

/// Kokoro's voices in model order. af/am are American, bf/bm are British.
pub const VOICES: [&str; 11] = [
    "af",
    "af_bella",
    "af_nicole",
    "af_sarah",
    "af_sky",
    "am_adam",
    "am_michael",
    "bf_emma",
    "bf_isabella",
    "bm_george",
    "bm_lewis",
];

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
        config.model_config.moonshine.encoder = file(models, ASR, "encoder_model.ort")?;
        config.model_config.moonshine.merged_decoder =
            file(models, ASR, "decoder_model_merged.ort")?;
        config.model_config.tokens = file(models, ASR, "tokens.txt")?;
        config.model_config.provider = Some("cpu".into());
        config.model_config.num_threads = 4;
        OfflineRecognizer::create(&config)
            .map(Self)
            .ok_or_else(|| anyhow!("the speech recognition model could not be loaded"))
    }

    /// Takes 16 kHz mono audio.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String> {
        let stream = self.0.create_stream();
        stream.accept_waveform(16_000, samples);
        self.0.decode(&stream);
        let result = stream
            .get_result()
            .context("speech recognition gave no result")?;
        Ok(result.text.trim().to_owned())
    }
}

pub struct Voice {
    tts: OfflineTts,
    speaker: i32,
    language: &'static str,
    speed: f32,
    /// espeak keeps global state, so only one sentence at a time may use it.
    espeak: Mutex<()>,
}

impl Voice {
    pub fn load(models: &Path, voice: &str, speed: f32) -> Result<Self> {
        let speaker = VOICES
            .iter()
            .position(|v| *v == voice)
            .with_context(|| format!("unknown voice {voice}, use one of {}", VOICES.join(", ")))?;
        let mut config = OfflineTtsConfig::default();
        config.model.kokoro.model = file(models, TTS, "model.int8.onnx")?;
        config.model.kokoro.voices = file(models, TTS, "voices.bin")?;
        config.model.kokoro.tokens = file(models, TTS, "tokens.txt")?;
        config.model.kokoro.length_scale = 1.0;
        config.model.provider = Some("cpu".into());
        // More threads barely help this model; `worker` runs sentences side by side instead.
        config.model.num_threads = 2;
        let tts = OfflineTts::create(&config)
            .ok_or_else(|| anyhow!("the voice model could not be loaded"))?;
        // espeak calls British English plain "en".
        let language = if voice.starts_with('b') {
            "en"
        } else {
            "en-us"
        };
        Ok(Self {
            tts,
            speaker: speaker as i32,
            language,
            speed: speed.clamp(0.5, 2.0),
            espeak: Mutex::new(()),
        })
    }

    pub fn rate(&self) -> u32 {
        self.tts.sample_rate() as u32
    }

    pub fn speak(&self, text: &str) -> Result<Vec<f32>> {
        let sentences: Vec<Vec<i32>> = {
            let _one_at_a_time = self.espeak.lock().unwrap();
            let phonemes = piper_phonemize::phonemize(text, self.language)
                .context("could not work out how to say this")?;
            (0..phonemes.num_sentences())
                .filter_map(|i| phonemes.get_phonemes(i))
                .filter(|s| !s.is_empty())
                .collect()
        };
        if sentences.is_empty() {
            return Ok(Vec::new());
        }
        let config = GenerationConfig {
            sid: self.speaker,
            speed: self.speed,
            phoneme_codepoints: Some(sentences),
            ..Default::default()
        };
        let audio = self
            .tts
            .generate_with_config("", &config, None::<fn(&[f32], f32) -> bool>)
            .context("the voice model could not say this")?;
        Ok(audio.samples().to_vec())
    }
}
