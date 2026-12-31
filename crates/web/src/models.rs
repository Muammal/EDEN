//! Language models on Hugging Face that Ollama can run.

use crate::{json_body, offline, Result, Web};
use serde_json::Value;
use std::time::Duration;

const HUB: &str = "https://huggingface.co";
/// With these, the search tells everything that is needed at once.
const DETAILS: [&str; 7] = [
    "gguf",
    "downloads",
    "gated",
    "tags",
    "siblings",
    "createdAt",
    "pipeline_tag",
];
/// The answers contain the names of all files and the models' own templates.
const LIST_BYTES: u64 = 16 << 20;
/// Models with other tasks do not hold a conversation.
const TASKS: [&str; 3] = ["text-generation", "image-text-to-text", "any-to-any"];
/// How strongly the numbers of a model may be rounded to make it smaller, as it
/// is written at the end of the file names.
const KINDS: [&str; 11] = [
    "Q8_0", "Q6_K", "Q5_K_M", "Q5_K_S", "Q4_K_M", "Q4_K_XL", "Q4_K_S", "Q4_0", "IQ4_XS", "Q3_K_M",
    "Q3_K_S",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Such as "unsloth/Qwen3-4B-GGUF".
    pub id: String,
    /// What it was made from, as the publisher says, such as "Qwen/Qwen3-4B".
    pub origin: Option<String>,
    /// How many numbers it consists of, in billions.
    pub billions: f64,
    /// In the last 30 days.
    pub downloads: u64,
    /// The day it was published, as "2026-12-31".
    pub since: String,
    pub licence: Option<String>,
    /// It was made to use tools, and to think before it answers.
    pub tools: bool,
    pub thinks: bool,
    /// The sizes there are, such as "Q4_K_M".
    pub kinds: Vec<String>,
}

/// What Ollama would download.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exact {
    pub bytes: u64,
    /// It can look at pictures.
    pub sees: bool,
    /// Ollama knows how it uses tools.
    pub tools: bool,
}

impl Web {
    /// The most downloaded models with these words in their name, by one
    /// publisher if one is named.
    pub fn models(&self, words: &str, by: Option<&str>, limit: usize) -> Result<Vec<Found>> {
        let mut request = self
            .agent
            .get(format!("{HUB}/api/models"))
            .query("filter", "gguf")
            .query("sort", "downloads")
            .query("limit", limit.to_string());
        if !words.is_empty() {
            request = request.query("search", words);
        }
        if let Some(by) = by {
            request = request.query("author", by);
        }
        for detail in DETAILS {
            request = request.query("expand[]", detail);
        }
        let mut response = request.call().map_err(offline)?;
        if !response.status().is_success() {
            let code = response.status().as_u16();
            return Err(format!("answered with error {code}"));
        }
        let body = response.body_mut().with_config().limit(LIST_BYTES);
        let list: Value = serde_json::from_str(&body.read_to_string().map_err(offline)?)
            .map_err(|_| "unexpected answer")?;
        let list = list.as_array().ok_or("unexpected answer")?;
        Ok(list.iter().filter_map(found).collect())
    }

    /// Asks what Ollama would get for this kind of the model.
    pub fn exact(&self, id: &str, kind: &str) -> Result<Exact> {
        let base = format!("{HUB}/v2/{id}");
        let mut response = self
            .agent
            .get(format!("{base}/manifests/{kind}"))
            .call()
            .map_err(offline)?;
        let manifest = json_body(&mut response)?;
        let parts = manifest["layers"].as_array().ok_or("unexpected answer")?;
        let part = |what: &str| {
            parts.iter().find(|p| {
                let kind = p["mediaType"].as_str().unwrap_or_default();
                kind.strip_prefix("application/vnd.ollama.image.") == Some(what)
            })
        };
        part("model").ok_or("there is no such model")?;
        let template = part("template").and_then(|t| t["digest"].as_str());
        let template = template.and_then(|digest| {
            // Its files come from another server of Hugging Face.
            let request = self.agent.get(format!("{base}/blobs/{digest}"));
            let request = request.config().max_redirects(3).https_only(true);
            let request = request.timeout_global(Some(Duration::from_secs(8)));
            request
                .build()
                .call()
                .ok()?
                .body_mut()
                .read_to_string()
                .ok()
        });
        Ok(Exact {
            bytes: parts.iter().filter_map(|p| p["size"].as_u64()).sum(),
            sees: part("projector").is_some(),
            tools: template.is_some_and(|t| t.contains(".Tools")),
        })
    }
}

/// Only names that are safe in an address.
pub fn is_name(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let mut parts = id.split('/');
    let mut part = || {
        let part = parts.next().unwrap_or_default();
        !part.is_empty() && part.len() <= 96 && !part.contains("..") && part.chars().all(plain)
    };
    part() && part() && parts.next().is_none()
}

fn found(model: &Value) -> Option<Found> {
    let id = model["id"].as_str().filter(|id| is_name(id))?;
    let tags: Vec<&str> = model["tags"]
        .as_array()?
        .iter()
        .flat_map(Value::as_str)
        .collect();
    let tag = |start: &str| tags.iter().find_map(|t| t.strip_prefix(start));
    let task = model["pipeline_tag"].as_str();
    let template = model["gguf"]["chat_template"].as_str()?;
    // Gated ones need an account that has agreed to something.
    let open = model["gated"] == false && !tags.contains(&"not-for-all-audiences");
    if !open || task.is_some_and(|t| !TASKS.contains(&t)) {
        return None;
    }
    let files = model["siblings"].as_array()?.iter();
    let mut kinds: Vec<String> = Vec::new();
    for kind in files.filter_map(|f| kind(f["rfilename"].as_str()?)) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if kinds.is_empty() {
        return None;
    }
    Some(Found {
        id: id.into(),
        origin: tag("base_model:quantized:")
            .filter(|o| is_name(o))
            .map(Into::into),
        billions: model["gguf"]["total"].as_f64().filter(|n| *n > 1e7)? / 1e9,
        downloads: model["downloads"].as_u64().unwrap_or_default(),
        since: model["createdAt"].as_str()?.get(..10)?.into(),
        licence: tag("license:").map(Into::into),
        tools: template.contains("tools"),
        // Some can also read thoughts, but have none of their own.
        thinks: template.contains("enable_thinking")
            || template.contains("<think>") && !id.contains("Instruct"),
        kinds,
    })
}

/// Which kind of the model a file has, if it is a whole model.
fn kind(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".gguf")?;
    let small = stem.to_lowercase();
    let extra = ["mmproj", "imatrix", "draft", "mtp"]
        .iter()
        .any(|w| small.contains(w));
    // Ollama cannot use a model that is split over several files, and what is
    // in folders is mostly that.
    if extra || stem.contains("-of-") || stem.contains('/') {
        return None;
    }
    let upper = stem.to_uppercase();
    KINDS.iter().find_map(|kind| {
        let before = upper.strip_suffix(kind)?;
        let before = before.strip_suffix(['-', '.', '_'])?;
        let dynamic = before.ends_with("-UD");
        Some(if dynamic {
            format!("UD-{kind}")
        } else {
            (*kind).to_owned()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_kind_from_the_file_name() {
        let kind = |file: &str| kind(file).unwrap_or_default();
        assert_eq!(kind("Qwen3-4B-Q4_K_M.gguf"), "Q4_K_M");
        assert_eq!(kind("Qwen3-4B-UD-Q4_K_XL.gguf"), "UD-Q4_K_XL");
        assert_eq!(kind("model.q8_0.gguf"), "Q8_0");
        assert_eq!(kind("gemma-4-E4B-it-IQ4_XS.gguf"), "IQ4_XS");
        for other in [
            "mmproj-model-Q8_0.gguf",
            "Q4_K_M/big-Q4_K_M-00001-of-00003.gguf",
            "model-BF16.gguf",
            "README.md",
        ] {
            assert_eq!(kind(other), "", "{other}");
        }
    }

    #[test]
    fn leaves_out_what_eden_cannot_use() {
        let model = json!({
            "id": "someone/Good-4B-GGUF",
            "gated": false,
            "downloads": 1200,
            "createdAt": "2026-05-04T03:02:01.000Z",
            "pipeline_tag": "text-generation",
            "tags": ["gguf", "license:mit", "base_model:quantized:maker/Good-4B"],
            "gguf": { "total": 4.0e9, "chat_template": "{% if tools %}<think>" },
            "siblings": [{ "rfilename": "Good-4B-Q4_K_M.gguf" }, { "rfilename": "README.md" }],
        });
        let good = found(&model).unwrap();
        assert_eq!((good.billions, good.since.as_str()), (4.0, "2026-05-04"));
        assert_eq!(good.origin.as_deref(), Some("maker/Good-4B"));
        assert!(good.tools && good.thinks && good.kinds == ["Q4_K_M"]);
        for (what, value) in [
            ("id", json!("../../x")),
            ("gated", json!("manual")),
            ("pipeline_tag", json!("text-to-image")),
            ("tags", json!(["not-for-all-audiences"])),
            ("siblings", json!([])),
            ("gguf", json!({ "total": 4.0e9 })),
        ] {
            let mut other = model.clone();
            other[what] = value;
            assert_eq!(found(&other), None, "{what}");
        }
    }

    #[test]
    #[ignore = "asks Hugging Face"]
    fn asks_hugging_face() {
        let web = Web::new(Vec::new());
        for m in web.models("", Some("unsloth"), 8).unwrap() {
            println!("{m:?}\n  {:?}", web.exact(&m.id, &m.kinds[0]));
        }
    }
}
