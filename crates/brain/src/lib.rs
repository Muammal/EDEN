//! Eden's brain: asks a language model and streams the answer. Providers are
//! tried in order, so a used-up free limit moves on to the next one.

pub mod text;

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fmt;
use std::io::{BufRead, BufReader};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Provider {
    /// Shown to the user, for example "Groq".
    pub name: String,
    /// An OpenAI-compatible address, up to but not including `/chat/completions`.
    pub url: String,
    pub model: String,
    /// `None` for a model on this computer.
    pub key: Option<String>,
    /// Extra request fields only this provider understands.
    pub extra: Map<String, Value>,
    /// Send tool results as an ordinary message. Google rejects a tool call that
    /// comes back without a signature, which other providers' calls never have.
    pub plain_tool_results: bool,
    /// The model understands pictures.
    pub sees: bool,
}

/// What the model may use while it works on an answer.
pub trait Toolbox {
    /// Function definitions in the OpenAI format.
    fn definitions(&self) -> Value;
    /// Runs one tool and returns what the model gets to read.
    fn run(&self, name: &str, arguments: &Value) -> String;
    /// A free limit is used up for a moment, and the answer goes on after it.
    fn waiting(&self) {}
    /// How often the model may ask for tools before it has to answer.
    fn rounds(&self) -> usize {
        TOOL_ROUNDS
    }
    /// The user wants a thorough answer, and has the patience for it.
    fn thorough(&self) -> bool {
        false
    }
}

/// A tool the model asked for, when the caller runs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub name: String,
    /// Null if the model wrote something unreadable.
    pub arguments: Value,
}

/// Functions the model may pick from in [`Brain::choose`].
struct Menu<'a>(&'a Value);

impl Toolbox for Menu<'_> {
    fn definitions(&self) -> Value {
        self.0.clone()
    }
    fn run(&self, _: &str, _: &Value) -> String {
        String::new()
    }
}

/// A tool the model asked for, with its result.
struct Step {
    id: String,
    name: String,
    arguments: String,
    result: String,
}

/// After this many rounds of tools the model has to answer with what it has.
const TOOL_ROUNDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub role: Role,
    pub text: String,
    /// Addresses that contain the whole picture: `data:image/jpeg;base64,...`
    pub pictures: Vec<String>,
}

impl Message {
    pub fn new(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            text: text.into(),
            pictures: Vec::new(),
        }
    }
}

/// Why a provider could not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// No connection, or no answer in time.
    Unreachable,
    LimitReached,
    KeyRejected,
    /// The model cannot use tools, or used one wrongly.
    BadToolCall,
    /// Anything else, with the provider's own words.
    Other(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable => write!(f, "could not be reached"),
            Self::LimitReached => write!(f, "limit reached"),
            Self::KeyRejected => write!(f, "did not accept the API key"),
            Self::BadToolCall => write!(f, "could not use its tools"),
            Self::Other(text) => write!(f, "{text}"),
        }
    }
}

#[derive(Debug)]
pub enum Outcome {
    /// The name of the provider that answered.
    Answered(String),
    Cancelled,
    /// The answer broke off after some of it had been passed on.
    CutShort(String, Failure),
    /// Nobody answered. Empty if every provider is resting after earlier failures.
    Failed(Vec<(String, Failure)>),
}

/// How long a provider is left alone after a failure.
const REST_UNREACHABLE: Duration = Duration::from_secs(20);
const REST_LIMIT: Duration = Duration::from_secs(30);
const REST_REJECTED: Duration = Duration::from_secs(600);
const REST_MAX: Duration = Duration::from_secs(3600);
/// Free plans allow a few requests per minute, and a question that needs a tool
/// takes two. So a short wait beats giving up: this long at a time, and in all.
const PAUSE: Duration = Duration::from_secs(20);
const PAUSES: Duration = Duration::from_secs(40);
/// The same for a thorough answer.
const LONG_PAUSE: Duration = Duration::from_secs(62);
const LONG_PAUSES: Duration = Duration::from_secs(180);

pub struct Brain {
    providers: Vec<Provider>,
    resting: Mutex<HashMap<String, (Instant, Failure)>>,
    agent: ureq::Agent,
}

impl Brain {
    pub fn new(providers: Vec<Provider>) -> Self {
        Self {
            providers,
            resting: Mutex::default(),
            agent: agent(),
        }
    }

    pub fn has_providers(&self) -> bool {
        !self.providers.is_empty()
    }

    /// Can any of the models look at a picture?
    pub fn can_see(&self) -> bool {
        self.providers.iter().any(|p| p.sees)
    }

    /// Streams an answer into `on_text`. Stops soon after `cancelled` turns true.
    pub fn answer(
        &self,
        messages: &[Message],
        tools: Option<&dyn Toolbox>,
        cancelled: &dyn Fn() -> bool,
        on_text: &mut dyn FnMut(&str),
    ) -> Outcome {
        let mut steps = Vec::new();
        let mut spoke_before = false;
        let mut paused = Duration::ZERO;
        let mut round = 0;
        loop {
            let toolbox = tools;
            let thorough = toolbox.is_some_and(Toolbox::thorough);
            let (longest, in_all) = match thorough {
                true => (LONG_PAUSE, LONG_PAUSES),
                false => (PAUSE, PAUSES),
            };
            let tools = tools.filter(|t| round < t.rounds());
            let mut spoke = false;
            let (name, calls) =
                match self.ask_anyone(messages, &steps, tools, thorough, cancelled, &mut |t| {
                    // Text from before a tool was used is a paragraph of its own.
                    if spoke_before && !spoke {
                        on_text("\n\n");
                    }
                    spoke = true;
                    on_text(t);
                }) {
                    Ok(answer) => answer,
                    Err(Outcome::Failed(failures)) => {
                        let limited = failures.iter().any(|(_, f)| *f == Failure::LimitReached);
                        match self.free_in().filter(|_| limited) {
                            Some(wait) if wait <= longest && paused + wait <= in_all => {
                                if let Some(toolbox) = toolbox {
                                    toolbox.waiting();
                                }
                                let wait = wait + Duration::from_millis(200);
                                paused += wait;
                                if !pause(wait, cancelled) {
                                    return Outcome::Cancelled;
                                }
                                continue;
                            }
                            _ => return Outcome::Failed(failures),
                        }
                    }
                    Err(outcome) => return outcome,
                };
            round += 1;
            spoke_before |= spoke;
            let Some(tools) = tools.filter(|_| !calls.is_empty()) else {
                return Outcome::Answered(name);
            };
            for call in calls {
                if cancelled() {
                    return Outcome::Cancelled;
                }
                let result = match serde_json::from_str(&call.arguments) {
                    Ok(arguments) => tools.run(&call.name, &arguments),
                    Err(_) => "The arguments were not valid JSON.".into(),
                };
                steps.push(Step { result, ..call });
            }
        }
    }

    /// What a model that sees says about a picture.
    pub fn see(
        &self,
        question: &str,
        picture: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, Outcome> {
        let mut message = Message::new(Role::User, question);
        message.pictures.push(picture.to_owned());
        let mut said = String::new();
        match self.answer(&[message], None, cancelled, &mut |t| said.push_str(t)) {
            Outcome::Answered(_) => Ok(said),
            other => Err(other),
        }
    }

    /// Lets the model pick the next step, which the caller then carries out.
    pub fn choose(
        &self,
        messages: &[Message],
        functions: &Value,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Call>, Outcome> {
        let (_, calls) = self.ask_anyone(
            messages,
            &[],
            Some(&Menu(functions)),
            false,
            cancelled,
            &mut |_| {},
        )?;
        Ok(calls
            .into_iter()
            .map(|c| Call {
                name: c.name,
                arguments: serde_json::from_str(&c.arguments).unwrap_or_default(),
            })
            .collect())
    }

    /// How long until a provider whose limit was reached can be asked again.
    pub fn free_in(&self) -> Option<Duration> {
        let resting = self.resting.lock().unwrap();
        resting
            .values()
            .filter(|(_, why)| *why == Failure::LimitReached)
            .map(|(until, _)| until.saturating_duration_since(Instant::now()))
            .min()
    }

    /// Gets one response from the first provider that can give one.
    fn ask_anyone(
        &self,
        messages: &[Message],
        steps: &[Step],
        tools: Option<&dyn Toolbox>,
        thorough: bool,
        cancelled: &dyn Fn() -> bool,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<(String, Vec<Step>), Outcome> {
        let mut failures = Vec::new();
        let blind = messages.iter().all(|m| m.pictures.is_empty());
        for provider in self.providers.iter().filter(|p| blind || p.sees) {
            let name = provider.name.clone();
            if let Some((until, why)) = self.resting.lock().unwrap().get(&name) {
                if Instant::now() < *until {
                    failures.push((name, why.clone()));
                    continue;
                }
            }
            let mut said_something = false;
            let mut attempt = |tools| {
                let body = request(provider, messages, steps, tools, thorough);
                ask(&self.agent, provider, body, cancelled, &mut |text| {
                    said_something = true;
                    on_text(text);
                })
            };
            let mut result = attempt(tools);
            // Some models have no tools, and some now and then write a broken call.
            if matches!(result, Err((Failure::BadToolCall, _))) {
                result = attempt(None);
            }
            if cancelled() {
                return Err(Outcome::Cancelled);
            }
            match result {
                Ok(calls) if said_something || !calls.is_empty() => return Ok((name, calls)),
                Ok(_) => failures.push((name, Failure::Other("gave an empty answer".into()))),
                Err((failure, _)) if said_something => {
                    return Err(Outcome::CutShort(name, failure))
                }
                Err((failure, rest)) => {
                    let until = Instant::now() + rest.min(REST_MAX);
                    self.resting
                        .lock()
                        .unwrap()
                        .insert(name.clone(), (until, failure.clone()));
                    failures.push((name, failure));
                }
            }
        }
        Err(Outcome::Failed(failures))
    }
}

/// Sleeps, and returns false if `cancelled` turns true meanwhile.
fn pause(time: Duration, cancelled: &dyn Fn() -> bool) -> bool {
    let until = Instant::now() + time;
    while Instant::now() < until {
        if cancelled() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Checks a key without using up any of the free limit.
pub fn check_key(url: &str, key: &str) -> Result<(), Failure> {
    let response = agent()
        .get(format!("{}/models", url.trim_end_matches('/')))
        .header("Authorization", format!("Bearer {key}"))
        .call()
        .map_err(|_| Failure::Unreachable)?;
    match response.status().as_u16() {
        200..=299 => Ok(()),
        // Google answers 400 for a key it does not know.
        400 | 401 | 403 => Err(Failure::KeyRejected),
        429 => Err(Failure::LimitReached),
        code => Err(Failure::Other(format!("error {code}"))),
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(4)))
        // Long enough for a local model that still has to load.
        .timeout_recv_response(Some(Duration::from_secs(45)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .build()
        .into()
}

fn request(
    provider: &Provider,
    messages: &[Message],
    steps: &[Step],
    tools: Option<&dyn Toolbox>,
    thorough: bool,
) -> Value {
    let mut all: Vec<Value> = messages
        .iter()
        .map(|m| {
            let role = match m.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            if m.pictures.is_empty() {
                return json!({ "role": role, "content": m.text });
            }
            let mut parts = vec![json!({ "type": "text", "text": m.text })];
            for url in &m.pictures {
                parts.push(json!({ "type": "image_url", "image_url": { "url": url } }));
            }
            json!({ "role": role, "content": parts })
        })
        .collect();
    if provider.plain_tool_results && !steps.is_empty() {
        let results: Vec<String> = steps
            .iter()
            .map(|s| format!("Result of {}({}):\n{}", s.name, s.arguments, s.result))
            .collect();
        all.push(json!({ "role": "user", "content": results.join("\n\n") }));
    } else {
        for s in steps {
            all.push(json!({ "role": "assistant", "tool_calls": [{
                "id": s.id,
                "type": "function",
                "function": { "name": s.name, "arguments": s.arguments },
            }]}));
            all.push(json!({ "role": "tool", "tool_call_id": s.id, "name": s.name, "content": s.result }));
        }
    }
    let mut body = provider.extra.clone();
    if thorough && body.contains_key("reasoning_effort") {
        body.insert("reasoning_effort".into(), json!("medium"));
    }
    body.insert("model".into(), json!(provider.model));
    body.insert("stream".into(), json!(true));
    body.insert("messages".into(), json!(all));
    if let Some(tools) = tools {
        body.insert("tools".into(), tools.definitions());
        body.insert("tool_choice".into(), json!("auto"));
    }
    Value::Object(body)
}

/// Sends one request, streams its text, and returns the tools the model asks for.
fn ask(
    agent: &ureq::Agent,
    provider: &Provider,
    body: Value,
    cancelled: &dyn Fn() -> bool,
    on_text: &mut dyn FnMut(&str),
) -> Result<Vec<Step>, (Failure, Duration)> {
    let url = format!("{}/chat/completions", provider.url.trim_end_matches('/'));
    let mut request = agent.post(url).header("Content-Type", "application/json");
    if let Some(key) = &provider.key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let unreachable = (Failure::Unreachable, REST_UNREACHABLE);
    let mut response = request
        .send(body.to_string())
        .map_err(|_| unreachable.clone())?;

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let wait = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()?.parse::<f32>().ok())
            .map(|s| Duration::from_secs_f32(s.clamp(1.0, 86_400.0)));
        let text = response.body_mut().read_to_string().unwrap_or_default();
        return Err(match status {
            401 | 403 => (Failure::KeyRejected, REST_REJECTED),
            // Google answers 400, in more than one wording.
            400 if text.contains("API key") => (Failure::KeyRejected, REST_REJECTED),
            400 if text.contains("failed_generation")
                || text.contains("tool_use_failed")
                || text.contains("does not support tools") =>
            {
                (Failure::BadToolCall, REST_UNREACHABLE)
            }
            429 => (Failure::LimitReached, wait.unwrap_or(REST_LIMIT)),
            _ => (
                Failure::Other(format!("error {status}: {}", reason(&text))),
                REST_UNREACHABLE,
            ),
        });
    }

    let mut calls: Vec<Step> = Vec::new();
    for line in BufReader::new(response.body_mut().as_reader()).lines() {
        if cancelled() {
            return Ok(Vec::new());
        }
        let line = line.map_err(|_| unreachable.clone())?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            break;
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(error) = event.get("error") {
            let failure = if error.to_string().contains("failed_generation") {
                Failure::BadToolCall
            } else {
                Failure::Other(reason(&event.to_string()))
            };
            return Err((failure, REST_UNREACHABLE));
        }
        let delta = &event["choices"][0]["delta"];
        for part in delta["tool_calls"].as_array().into_iter().flatten() {
            collect(&mut calls, part);
        }
        if let Some(text) = delta["content"].as_str() {
            if !text.is_empty() {
                on_text(text);
            }
        }
    }
    calls.retain(|c| !c.name.is_empty());
    Ok(calls)
}

/// Adds one streamed fragment of a tool call. Some providers send a call whole,
/// others spread its arguments over many fragments with the same index.
fn collect(calls: &mut Vec<Step>, part: &Value) {
    let index = part["index"].as_u64().map_or(calls.len(), |i| i as usize);
    if index > 16 {
        return;
    }
    while calls.len() <= index {
        calls.push(Step {
            id: format!("call_{}", calls.len()),
            name: String::new(),
            arguments: String::new(),
            result: String::new(),
        });
    }
    let call = &mut calls[index];
    if let Some(id) = part["id"].as_str().filter(|id| !id.is_empty()) {
        call.id = id.to_owned();
    }
    let function = &part["function"];
    call.name += function["name"].as_str().unwrap_or_default();
    call.arguments += function["arguments"].as_str().unwrap_or_default();
}

/// The readable part of a provider's error, kept short.
fn reason(body: &str) -> String {
    let value: Value = serde_json::from_str(body).unwrap_or_default();
    // Google wraps its error in a list.
    let value = value.get(0).cloned().unwrap_or(value);
    let text = value["error"]["message"]
        .as_str()
        .or(value["message"].as_str())
        .unwrap_or(body);
    text.chars().take(160).collect()
}
