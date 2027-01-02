//! Models on this computer, through Ollama.

use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::time::Duration;

/// Loading a large model for the first time takes a while.
const TRY: Duration = Duration::from_secs(240);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Model {
    pub name: String,
    /// In bytes. It takes about as much memory while it is in use.
    pub size: u64,
    /// It can look at pictures.
    pub sees: bool,
    /// It can use Eden's tools, such as reminders.
    pub tools: bool,
}

/// The installed models that can hold a conversation, or `None` if Ollama is not
/// running. `url` is the address that Eden asks for answers.
pub fn models(url: &str) -> Option<Vec<Model>> {
    let base = base(url);
    let agent = agent(Some(Duration::from_secs(5)));
    let text = agent.get(format!("{base}/api/tags")).call().ok()?;
    let text = text.into_body().read_to_string().ok()?;
    let list: Value = serde_json::from_str(&text).ok()?;
    let models = list["models"].as_array()?.iter().filter_map(|m| {
        let name = m["name"].as_str()?.to_owned();
        let about = agent
            .post(format!("{base}/api/show"))
            .header("Content-Type", "application/json")
            .send(json!({ "model": name }).to_string());
        let about = about.ok()?.into_body().read_to_string().ok()?;
        let about: Value = serde_json::from_str(&about).ok()?;
        let can = |what: &str| {
            let all = about["capabilities"].as_array();
            all.map(|all| all.iter().any(|c| c == what))
        };
        // Older versions of Ollama do not say what a model can do.
        can("completion").unwrap_or(true).then(|| Model {
            name,
            size: m["size"].as_u64().unwrap_or_default(),
            sees: can("vision").unwrap_or_default(),
            tools: can("tools").unwrap_or_default(),
        })
    });
    Some(models.collect())
}

/// The version of Ollama, or `None` if it is not running.
pub fn version(url: &str) -> Option<String> {
    let request = agent(Some(Duration::from_secs(3))).get(format!("{}/api/version", base(url)));
    let text = request.call().ok()?.into_body().read_to_string().ok()?;
    let answer: Value = serde_json::from_str(&text).ok()?;
    Some(answer["version"].as_str()?.to_owned())
}

/// Has Ollama download a model. `on` is told how many bytes there are so far, and
/// of how many, and returns whether to go on. What is there already is kept, so
/// that the next try goes on from it. Returns whether the model is complete.
pub fn pull(url: &str, name: &str, on: &mut dyn FnMut(u64, u64) -> bool) -> Result<bool, String> {
    let response = post(None, url, "pull", json!({ "model": name }))?;
    // The parts are downloaded one after the other, each with its own numbers.
    let mut parts: HashMap<String, (u64, u64)> = HashMap::new();
    for line in BufReader::new(response.into_body().into_reader()).lines() {
        let line = line.map_err(|_| "the connection to Ollama broke off")?;
        let Ok(news) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(error) = news["error"].as_str() {
            return Err(plain(error));
        }
        if let (Some(part), Some(total)) = (news["digest"].as_str(), news["total"].as_u64()) {
            let done = news["completed"].as_u64().unwrap_or_default();
            parts.insert(part.to_owned(), (done, total));
        }
        let sum = |which: fn(&(u64, u64)) -> u64| parts.values().map(which).sum();
        if !on(sum(|p| p.0), sum(|p| p.1)) {
            // Ollama stops when nobody listens any more.
            return Ok(false);
        }
        if news["status"] == "success" {
            return Ok(true);
        }
    }
    Err("Ollama stopped before the model was complete".into())
}

/// How much of a conversation a model keeps in mind, in tokens. What Ollama gives
/// it on a small graphics card is too little for Eden's tools and a few web pages:
/// it would forget the beginning, without a word.
const REMEMBERED: u32 = 12_288;

/// Lets a model keep more in mind. Its data stays the same and is not copied.
pub fn widen(url: &str, name: &str) -> Result<(), String> {
    let request = json!({
        "model": name,
        "from": name,
        "parameters": { "num_ctx": REMEMBERED },
        "stream": false,
    });
    post(Some(Duration::from_secs(60)), url, "create", request).map(drop)
}

/// Has a model write a sentence, and returns how many words it writes in a second.
/// The memory is free again afterwards.
pub fn try_out(url: &str, name: &str) -> Result<f64, String> {
    let request = json!({
        "model": name,
        "prompt": "Describe the sea in two sentences.",
        "stream": false,
        "keep_alive": 0,
        "options": { "num_predict": 60 },
    });
    let response = post(Some(TRY), url, "generate", request)?;
    let text = response.into_body().read_to_string();
    let text = text.map_err(|_| "it did not answer in time")?;
    let answer: Value = serde_json::from_str(&text).map_err(|_| "unexpected answer")?;
    let count = answer["eval_count"].as_f64().unwrap_or_default();
    let seconds = answer["eval_duration"].as_f64().unwrap_or_default() / 1e9;
    if count < 1.0 || seconds <= 0.0 {
        return Err("it did not answer".into());
    }
    // A word consists of one or two tokens.
    Ok(count / seconds * 0.75)
}

/// Deletes a model from this computer.
pub fn remove(url: &str, name: &str) -> Result<(), String> {
    let request = agent(Some(Duration::from_secs(20)))
        .delete(format!("{}/api/delete", base(url)))
        .force_send_body()
        .header("Content-Type", "application/json");
    let response = request.send(json!({ "model": name }).to_string());
    check(response.map_err(|_| "Ollama is not running")?).map(drop)
}

fn base(url: &str) -> &str {
    url.trim_end_matches('/').trim_end_matches("/v1")
}

fn agent(limit: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(1)))
        .timeout_global(limit)
        .build()
        .into()
}

type Response = ureq::http::Response<ureq::Body>;

fn post(limit: Option<Duration>, url: &str, what: &str, body: Value) -> Result<Response, String> {
    let request = agent(limit)
        .post(format!("{}/api/{what}", base(url)))
        .header("Content-Type", "application/json");
    check(
        request
            .send(body.to_string())
            .map_err(|error| match error {
                ureq::Error::Timeout(_) => "it did not answer in time",
                _ => "Ollama is not running",
            })?,
    )
}

fn check(mut response: Response) -> Result<Response, String> {
    if response.status().is_success() {
        return Ok(response);
    }
    let text = response.body_mut().read_to_string().unwrap_or_default();
    let answer: Value = serde_json::from_str(&text).unwrap_or_default();
    Err(match answer["error"].as_str() {
        Some(error) => plain(error),
        None => format!("Ollama answered with error {}", response.status().as_u16()),
    })
}

/// What Ollama says about the most likely problems, in plain words.
fn plain(error: &str) -> String {
    let small = error.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| small.contains(w));
    if has(&[
        "newer version",
        "unknown model architecture",
        "unable to load model",
    ]) {
        "this version of Ollama is too old for it".into()
    } else if has(&["no space left", "not enough space"]) {
        "the disk is full".into()
    } else if has(&["requires more system memory", "out of memory"]) {
        "there is not enough free memory at the moment".into()
    } else if has(&["no such host", "dial tcp", "connection refused"]) {
        "Hugging Face could not be reached".into()
    } else {
        let short: String = error.trim().chars().take(160).collect();
        format!("Ollama says “{}”", short.trim_end_matches('.'))
    }
}
