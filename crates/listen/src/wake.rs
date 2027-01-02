//! Wake word detection.

use anyhow::{anyhow, ensure, Result};
use sherpa_onnx::{KeywordSpotter, KeywordSpotterConfig, OnlineStream};
use std::path::Path;

const MODEL: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01";

/// "Hey Eden" as the model may hear it, split into the model's own tokens: "hey
/// eden", and "hey eaten" and "hey den" for people who say it quickly. The same
/// for other ways to call somebody.
pub const SPELLINGS: &[&str] = &[
    "▁HE Y ▁ ED EN",
    "▁HE Y ▁E ATE N",
    "▁HE Y D EN",
    "▁HI ▁ ED EN",
    "▁HI ▁E ATE N",
    "▁OKAY ▁ ED EN",
    "▁OKAY ▁E ATE N",
    "▁HE LL O ▁ ED EN",
    "▁HE LL O ▁E ATE N",
];

pub struct WakeWord {
    // Declared before `spotter` so it is dropped first.
    stream: OnlineStream,
    spotter: KeywordSpotter,
}

impl WakeWord {
    /// `boost` makes the phrase easier to match; `threshold` (0 to 1) is how sure
    /// the model has to be before Eden wakes.
    pub fn new(models: &Path, spellings: &[&str], boost: f32, threshold: f32) -> Result<Self> {
        let dir = models.join(MODEL);
        let file = |name: &str| -> Result<Option<String>> {
            let path = dir.join(name);
            ensure!(
                path.is_file(),
                "missing wake word model file {}",
                path.display()
            );
            Ok(Some(path.to_string_lossy().into_owned()))
        };
        let mut config = KeywordSpotterConfig::default();
        let model = &mut config.model_config;
        model.transducer.encoder = file("encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx")?;
        model.transducer.decoder = file("decoder-epoch-12-avg-2-chunk-16-left-64.onnx")?;
        model.transducer.joiner = file("joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx")?;
        model.tokens = file("tokens.txt")?;
        model.provider = Some("cpu".into());
        model.num_threads = 1;
        config.keywords_buf = Some(
            spellings
                .iter()
                .map(|s| format!("{s} :{boost} #{threshold} @HEY_EDEN\n"))
                .collect(),
        );
        let spotter = KeywordSpotter::create(&config)
            .ok_or_else(|| anyhow!("the wake word model could not be loaded"))?;
        let stream = spotter.create_stream();
        Ok(Self { stream, spotter })
    }

    /// Feeds audio in and reports whether the wake phrase was just heard.
    pub fn feed(&mut self, rate: u32, samples: &[f32]) -> bool {
        self.stream.accept_waveform(rate as i32, samples);
        let mut woke = false;
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            let hit = self
                .spotter
                .get_result(&self.stream)
                .is_some_and(|r| !r.keyword.is_empty());
            if hit {
                self.spotter.reset(&self.stream);
                woke = true;
            }
        }
        woke
    }

    /// Forgets all audio so far. Needed after a gap or a change of microphone.
    pub fn restart(&mut self) {
        self.stream = self.spotter.create_stream();
    }
}
