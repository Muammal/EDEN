//! Eden's brain: asks a language model and streams the answer. Providers are
//! tried in order, so a used-up free limit moves on to the next one.

pub mod offline;
pub mod text;

use serde_json::{json, Map, Value};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{BufRead, BufReader};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ureq::http::HeaderMap;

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
    /// The same for a model on this computer, which gets lost in a long list.
    fn few_definitions(&self) -> Value {
        self.definitions()
    }
    /// Runs one tool and returns what the model gets to read.
    fn run(&self, name: &str, arguments: &Value) -> String;
    /// A free limit is used up for a moment, and the answer goes on after it.
    fn waiting(&self) {}
    /// A model on this computer is about to be asked, which takes its time.
    fn offline(&self) {}
    /// What the user has written since the model was asked.
    fn added(&self) -> Vec<String> {
        Vec::new()
    }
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
    /// It is no tool: the user has written `result` in the meantime.
    from_user: bool,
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

/// One request to a provider, and what it said about its free limit.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    /// The name of the provider.
    pub provider: String,
    /// How many requests a day it allows, and how many of them are left.
    pub limit: Option<u32>,
    pub left: Option<u32>,
    /// Until all of them are there again.
    pub full_in: Option<Duration>,
}

type Counter = Box<dyn Fn(Use) + Send + Sync>;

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
/// Before a provider that did not answer is asked once more.
const AGAIN: Duration = Duration::from_millis(400);
/// One that took longer than this to fail is not asked again.
const QUICK: Duration = Duration::from_secs(10);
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
/// A model on this computer may first have to be loaded, and reads slowly.
const OFFLINE_START: Duration = Duration::from_secs(220);
const OFFLINE_ANSWER: Duration = Duration::from_secs(600);

pub struct Brain {
    providers: Vec<Provider>,
    resting: Mutex<HashMap<String, (Instant, Failure)>>,
    agent: ureq::Agent,
    counter: Option<Counter>,
    /// The user has chosen the first one, and wants to know if another answers.
    chosen: bool,
}

impl Brain {
    pub fn new(providers: Vec<Provider>) -> Self {
        Self {
            providers,
            resting: Mutex::default(),
            agent: agent(),
            counter: None,
            chosen: false,
        }
    }

    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    /// Reports every request to a provider with a key.
    pub fn counted(mut self, counter: impl Fn(Use) + Send + Sync + 'static) -> Self {
        self.counter = Some(Box::new(counter));
        self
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
            steps.extend(tools.added().into_iter().map(|result| Step {
                id: String::new(),
                name: String::new(),
                arguments: String::new(),
                result,
                from_user: true,
            }));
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

    /// The provider the user has chosen, if this other one answered in its place,
    /// and what was wrong with it. Nothing is wrong with one that cannot see.
    pub fn replaced_by(&self, name: &str) -> Option<(&str, Option<Failure>)> {
        let first = self.providers.first().filter(|p| p.name != name)?;
        let resting = self.resting.lock().unwrap();
        let why = resting.get(&first.name).map(|(_, why)| why.clone());
        self.chosen.then_some((first.name.as_str(), why))
    }

    /// Are all of them on this computer?
    pub fn only_here(&self) -> bool {
        self.has_providers() && self.providers.iter().all(|p| p.key.is_none())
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

    /// Is every provider resting? Then one that could not be reached is better
    /// than none: the connection may be back.
    fn nobody_else(&self) -> bool {
        let resting = self.resting.lock().unwrap();
        let rests = |p: &Provider| {
            let until = resting.get(&p.name).map(|(until, _)| *until);
            until.is_some_and(|until| Instant::now() < until)
        };
        self.providers.iter().all(rests)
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
        // The same computer is not asked again and again.
        let mut silent = HashSet::new();
        let rested = self.nobody_else();
        let blind = messages.iter().all(|m| m.pictures.is_empty());
        for provider in self.providers.iter().filter(|p| blind || p.sees) {
            let name = provider.name.clone();
            if let Some((until, why)) = self.resting.lock().unwrap().get(&name) {
                let short = rested && *why == Failure::Unreachable;
                if Instant::now() < *until && !short {
                    failures.push((name, why.clone()));
                    continue;
                }
            }
            if let Some(tools) = tools.filter(|_| provider.key.is_none()) {
                tools.offline();
            }
            let said_something = Cell::new(false);
            let count = |headers: &HeaderMap| {
                if let Some(counter) = self.counter.as_ref().filter(|_| provider.key.is_some()) {
                    counter(used(provider, headers));
                }
            };
            let mut attempt = |tools| {
                let body = request(provider, messages, steps, tools, thorough);
                ask(
                    &self.agent,
                    provider,
                    body,
                    &count,
                    cancelled,
                    &mut |text| {
                        said_something.set(true);
                        on_text(text);
                    },
                )
            };
            let started = Instant::now();
            let mut result = attempt(tools);
            // Some models have no tools, and some now and then write a broken call.
            if matches!(result, Err((Failure::BadToolCall, _))) {
                result = attempt(None);
            }
            let host = provider.url.split('/').nth(2).unwrap_or_default();
            let again = match &result {
                // Most connections that fail work a moment later.
                Err((Failure::Unreachable, _)) => {
                    silent.insert(host.to_owned()) && started.elapsed() < QUICK
                }
                // Now and then a model says nothing at all.
                Ok(calls) => calls.is_empty(),
                Err(_) => false,
            };
            if again && !said_something.get() && pause(AGAIN, cancelled) {
                result = attempt(tools);
            }
            if cancelled() {
                return Err(Outcome::Cancelled);
            }
            match result {
                Ok(calls) if said_something.get() || !calls.is_empty() => return Ok((name, calls)),
                Ok(_) => failures.push((name, Failure::Other("gave an empty answer".into()))),
                Err((failure, _)) if said_something.get() => {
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

/// A model that a provider offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub id: String,
    /// When it came out, in seconds since 1970. 0 if the provider does not say.
    pub created: i64,
}

fn get(url: &str, key: &str) -> Result<String, Failure> {
    let mut request = agent().get(url);
    request = if url.starts_with("https://api.anthropic.com/") {
        let request = request.header("x-api-key", key);
        request.header("anthropic-version", "2023-06-01")
    } else {
        request.header("Authorization", format!("Bearer {key}"))
    };
    let mut response = request.call().map_err(|_| Failure::Unreachable)?;
    match response.status().as_u16() {
        200..=299 => {
            let body = response.body_mut().with_config().limit(20 << 20);
            body.read_to_string().map_err(|_| Failure::Unreachable)
        }
        // Google answers 400 for a key it does not know.
        400 | 401 | 403 => Err(Failure::KeyRejected),
        429 => Err(Failure::LimitReached),
        code => Err(Failure::Other(format!("error {code}"))),
    }
}

/// Checks a key without using up any of the free limit. `at` is an address that
/// only opens with a good key.
pub fn check_key(at: &str, key: &str) -> Result<(), Failure> {
    get(at, key).map(drop)
}

/// The models a provider offers with this key, whatever they are for.
pub fn models(url: &str, key: &str) -> Result<Vec<Listed>, Failure> {
    let text = get(&format!("{}/models", url.trim_end_matches('/')), key)?;
    let answer: Value = serde_json::from_str(&text).unwrap_or_default();
    // Together sends the bare list.
    let list = answer["data"].as_array().or_else(|| answer.as_array());
    let list = list.ok_or_else(|| Failure::Other("sent no list of models".into()))?;
    let models = list.iter().filter_map(|m| {
        let id = m["id"].as_str()?;
        Some(Listed {
            // Google writes "models/" in front.
            id: id.strip_prefix("models/").unwrap_or(id).to_owned(),
            created: m["created"].as_i64().unwrap_or_default(),
        })
    });
    Ok(models.collect())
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
    if provider.plain_tool_results {
        for some in steps.chunk_by(|a, b| a.from_user == b.from_user) {
            let results: Vec<String> = some
                .iter()
                .map(|s| match s.from_user {
                    true => s.result.clone(),
                    false => format!("Result of {}({}):\n{}", s.name, s.arguments, s.result),
                })
                .collect();
            all.push(json!({ "role": "user", "content": results.join("\n\n") }));
        }
    } else {
        for s in steps {
            if s.from_user {
                all.push(json!({ "role": "user", "content": s.result }));
                continue;
            }
            all.push(json!({ "role": "assistant", "tool_calls": [{
                "id": s.id,
                "type": "function",
                "function": { "name": s.name, "arguments": s.arguments },
            }]}));
            all.push(json!({ "role": "tool", "tool_call_id": s.id, "name": s.name, "content": s.result }));
        }
    }
    let mut body = provider.extra.clone();
    // Ollama refuses this for models that cannot think.
    if thorough && provider.key.is_some() && body.contains_key("reasoning_effort") {
        body.insert("reasoning_effort".into(), json!("medium"));
    }
    body.insert("model".into(), json!(provider.model));
    body.insert("stream".into(), json!(true));
    body.insert("messages".into(), json!(all));
    if let Some(tools) = tools {
        let tools = match provider.key {
            Some(_) => tools.definitions(),
            None => tools.few_definitions(),
        };
        body.insert("tools".into(), tools);
        body.insert("tool_choice".into(), json!("auto"));
    }
    Value::Object(body)
}

/// Sends one request, streams its text, and returns the tools the model asks for.
fn ask(
    agent: &ureq::Agent,
    provider: &Provider,
    body: Value,
    count: &dyn Fn(&HeaderMap),
    cancelled: &dyn Fn() -> bool,
    on_text: &mut dyn FnMut(&str),
) -> Result<Vec<Step>, (Failure, Duration)> {
    let url = format!("{}/chat/completions", provider.url.trim_end_matches('/'));
    let mut request = agent.post(url).header("Content-Type", "application/json");
    match &provider.key {
        Some(key) => request = request.header("Authorization", format!("Bearer {key}")),
        None => {
            let config = request.config();
            let config = config.timeout_recv_response(Some(OFFLINE_START));
            request = config.timeout_recv_body(Some(OFFLINE_ANSWER)).build();
        }
    }
    let unreachable = (Failure::Unreachable, REST_UNREACHABLE);
    let mut response = request
        .send(body.to_string())
        .map_err(|_| unreachable.clone())?;

    count(response.headers());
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
    let mut thoughts = Thoughts::default();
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
            let text = thoughts.leave_out(text);
            if !text.is_empty() {
                on_text(&text);
            }
        }
    }
    let rest = thoughts.rest();
    if !rest.is_empty() {
        on_text(&rest);
    }
    calls.retain(|c| !c.name.is_empty());
    Ok(calls)
}

/// Some models on this computer write down their thoughts first, between two
/// marks. They are not part of the answer.
#[derive(Default)]
struct Thoughts {
    /// What may still turn out to be a mark.
    held: String,
    inside: bool,
    /// The answer has begun, after which nothing is a mark any more.
    over: bool,
}

impl Thoughts {
    fn leave_out(&mut self, text: &str) -> String {
        const BEGIN: &str = "<think>";
        const END: &str = "</think>";
        if self.over {
            return text.to_owned();
        }
        self.held += text;
        if !self.inside {
            let start = self.held.trim_start();
            if let Some(rest) = start.strip_prefix(BEGIN) {
                self.held = rest.to_owned();
                self.inside = true;
            } else if BEGIN.starts_with(start) {
                return String::new();
            } else {
                self.over = true;
                return std::mem::take(&mut self.held);
            }
        }
        match self.held.split_once(END) {
            Some((_, rest)) if !rest.trim_start().is_empty() => {
                let rest = rest.trim_start().to_owned();
                self.over = true;
                self.held.clear();
                rest
            }
            _ => String::new(),
        }
    }

    /// What was held back for nothing.
    fn rest(self) -> String {
        if self.inside {
            String::new()
        } else {
            self.held
        }
    }
}

/// Groq tells with every answer how much of the day's limit is left.
fn used(provider: &Provider, headers: &HeaderMap) -> Use {
    let text = |name: &str| headers.get(name)?.to_str().ok();
    let number = |name: &str| text(name)?.trim().parse().ok();
    Use {
        provider: provider.name.clone(),
        limit: number("x-ratelimit-limit-requests"),
        left: number("x-ratelimit-remaining-requests"),
        full_in: text("x-ratelimit-reset-requests").and_then(length),
    }
}

/// Reads "1h2m59.56s" or "120ms".
fn length(text: &str) -> Option<Duration> {
    let mut seconds = 0.0;
    let mut rest = text.trim();
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let number: f64 = rest[..end].parse().ok()?;
        rest = &rest[end..];
        let end = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        seconds += number
            * match &rest[..end] {
                "d" => 86_400.0,
                "h" => 3600.0,
                "m" => 60.0,
                "s" => 1.0,
                "ms" => 0.001,
                _ => return None,
            };
        rest = &rest[end..];
    }
    Duration::try_from_secs_f64(seconds).ok()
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
            from_user: false,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thoughts_are_not_part_of_the_answer() {
        let answer = |parts: &[&str]| {
            let mut thoughts = Thoughts::default();
            let mut all: String = parts.iter().map(|p| thoughts.leave_out(p)).collect();
            all += &thoughts.rest();
            all
        };
        let parts = ["<thi", "nk>Hm, a <b>", "</thi", "nk>\n\n", "Yes", ".\n"];
        assert_eq!(answer(&parts), "Yes.\n");
        assert_eq!(answer(&["<think>\n\n</think>\n\nYes"]), "Yes");
        assert_eq!(answer(&["Write ", "<think> here"]), "Write <think> here");
        assert_eq!(answer(&[" 1 ", "< 2"]), " 1 < 2");
        assert_eq!(answer(&["<"]), "<");
        assert_eq!(answer(&["<think>never ends"]), "");
    }
}
