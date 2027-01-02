//! The services Eden can use with a key, and which model answers in the chat.

use crate::settings::Settings;
use crate::{keys, window, Eden};
use eden_brain::{Failure, Listed, Provider};
use eden_web::search;
use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Manager, State};

/// In front of the name of a model on this computer, when it is the chosen one.
const LOCAL: &str = "local:";
/// Groq has two models, each with free requests of its own.
const SECOND: &str = "groq:second";
pub const LOCAL_NAME: &str = "the local model";

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    about: &'static str,
    /// It has a free plan, so Eden may use it without being told to.
    free: bool,
    kind: Kind,
    pub key_page: &'static str,
}

enum Kind {
    Answers {
        url: &'static str,
        check: Check,
        /// Parts of the names of good models, best first.
        prefer: &'static [&'static str],
        /// Send tool results as an ordinary message. These services want back what
        /// the model thought when it asked for a tool.
        plain: bool,
    },
    Search(search::Service),
}

/// How to find out whether a key is good.
enum Check {
    /// Only a good key gets the list of models.
    Models,
    /// Everybody gets that list, but not this address.
    At(&'static str),
    /// Only a real question would show it.
    Never,
}

use Check::{At, Models, Never};
use Kind::{Answers, Search};

const SERVICES: [Service; 20] = [
    Service {
        id: "groq",
        name: "Groq",
        about: "Very fast, and enough alone: two models that answer, and a web search. This is the best one to start with.",
        free: true,
        kind: Answers {
            url: "https://api.groq.com/openai/v1",
            check: Models,
            prefer: &["gpt-oss-120b", "gpt-oss"],
            plain: false,
        },
        key_page: "https://console.groq.com/keys",
    },
    Service {
        id: "gemini",
        name: "Gemini",
        about: "Google’s models, which also look at pictures. On the free plan, Google may use your messages to improve its products.",
        free: true,
        kind: Answers {
            url: "https://generativelanguage.googleapis.com/v1beta/openai",
            check: Models,
            prefer: &["gemini-3.8-flash", "flash-latest", "flash"],
            plain: true,
        },
        key_page: "https://aistudio.google.com/apikey",
    },
    Service {
        id: "openrouter",
        name: "OpenRouter",
        about: "Hundreds of models from many makers with one key. Those with “:free” in their name cost nothing. Eden only uses the others if you choose OpenRouter in the chat.",
        free: true,
        kind: Answers {
            url: "https://openrouter.ai/api/v1",
            check: At("https://openrouter.ai/api/v1/key"),
            prefer: &["nemotron-3.5-super-vl:free", "gemma-4-31b-it:free", "openrouter/free", ":free"],
            plain: false,
        },
        key_page: "https://openrouter.ai/settings/keys",
    },
    Service {
        id: "mistral",
        name: "Mistral",
        about: "Models from France. On the free plan your messages may be used for training, unless you turn that off in your account.",
        free: true,
        kind: Answers {
            url: "https://api.mistral.ai/v1",
            check: Models,
            prefer: &["mistral-medium-latest", "mistral-large-latest", "mistral-medium", "mistral-large"],
            plain: true,
        },
        key_page: "https://console.mistral.ai/api-keys",
    },
    Service {
        id: "nvidia",
        name: "NVIDIA",
        about: "Open models on NVIDIA’s computers, free for trying them out.",
        free: true,
        kind: Answers {
            url: "https://integrate.api.nvidia.com/v1",
            check: Never,
            prefer: &["nemotron-3.5-super", "nemotron-3-ultra", "glm", "kimi"],
            plain: false,
        },
        key_page: "https://build.nvidia.com/settings/api-keys",
    },
    Service {
        id: "huggingface",
        name: "Hugging Face",
        about: "Many open models with one key. Only a small amount is free each month.",
        free: true,
        kind: Answers {
            url: "https://router.huggingface.co/v1",
            check: At("https://huggingface.co/api/whoami-v2"),
            prefer: &["gpt-oss-120b", "Qwen3.8-27B", "gpt-oss-20b"],
            plain: false,
        },
        key_page: "https://huggingface.co/settings/tokens",
    },
    Service {
        id: "cohere",
        name: "Cohere",
        about: "The Command models. A trial key is free for about 1,000 requests a month.",
        free: true,
        kind: Answers {
            url: "https://api.cohere.ai/compatibility/v1",
            check: Models,
            prefer: &["command-a-plus", "command-a"],
            plain: false,
        },
        key_page: "https://dashboard.cohere.com/api-keys",
    },
    Service {
        id: "openai",
        name: "OpenAI",
        about: "The GPT models. A ChatGPT plan does not include this: requests are paid separately.",
        free: false,
        kind: Answers {
            url: "https://api.openai.com/v1",
            check: Models,
            prefer: &["gpt-6.2-sol", "gpt-6", "gpt-5"],
            plain: false,
        },
        key_page: "https://platform.openai.com/api-keys",
    },
    Service {
        id: "claude",
        name: "Claude",
        about: "Anthropic’s models. You pay for each request in the Claude Console.",
        free: false,
        kind: Answers {
            url: "https://api.anthropic.com/v1",
            check: Models,
            prefer: &["claude-opus-5-6", "claude-opus", "claude-sonnet"],
            plain: false,
        },
        key_page: "https://platform.claude.com/settings/keys",
    },
    Service {
        id: "cerebras",
        name: "Cerebras",
        about: "Open models, very fast. It may ask for a payment card.",
        free: false,
        kind: Answers {
            url: "https://api.cerebras.ai/v1",
            check: Models,
            prefer: &["gpt-oss-120b", "glm", "qwen"],
            plain: false,
        },
        key_page: "https://cloud.cerebras.ai",
    },
    Service {
        id: "deepseek",
        name: "DeepSeek",
        about: "Good models at a low price. Requests are processed in China.",
        free: false,
        kind: Answers {
            url: "https://api.deepseek.com/v1",
            check: Models,
            prefer: &["deepseek-v4.1-flash", "deepseek-chat", "deepseek"],
            plain: true,
        },
        key_page: "https://platform.deepseek.com/api_keys",
    },
    Service {
        id: "xai",
        name: "xAI",
        about: "The Grok models.",
        free: false,
        kind: Answers {
            url: "https://api.x.ai/v1",
            check: Models,
            prefer: &["grok-4.7", "grok-4"],
            plain: false,
        },
        key_page: "https://console.x.ai",
    },
    Service {
        id: "together",
        name: "Together AI",
        about: "A large choice of open models.",
        free: false,
        kind: Answers {
            url: "https://api.together.xyz/v1",
            check: Models,
            prefer: &["gpt-oss-120b", "glm-5", "qwen3"],
            plain: false,
        },
        key_page: "https://api.together.ai/settings/api-keys",
    },
    Service {
        id: "moonshot",
        name: "Moonshot AI",
        about: "The Kimi models.",
        free: false,
        kind: Answers {
            url: "https://api.moonshot.ai/v1",
            check: Models,
            prefer: &["kimi-k3.2-flash", "kimi-k3", "kimi"],
            plain: true,
        },
        key_page: "https://platform.moonshot.ai/console/api-keys",
    },
    Service {
        id: "zai",
        name: "Z.ai",
        about: "The GLM models.",
        free: false,
        kind: Answers {
            url: "https://api.z.ai/api/paas/v4",
            check: Models,
            prefer: &["glm-5.4", "glm-5"],
            plain: true,
        },
        key_page: "https://z.ai/manage-apikey/apikey-list",
    },
    Service {
        id: "tavily",
        name: "Tavily",
        about: "A search made for assistants, with about 1,000 free searches a month.",
        free: true,
        kind: Search(search::Service::Tavily),
        key_page: "https://app.tavily.com/home",
    },
    Service {
        id: "exa",
        name: "Exa",
        about: "Finds pages by meaning, not only by words. Some searches are free each month.",
        free: true,
        kind: Search(search::Service::Exa),
        key_page: "https://dashboard.exa.ai/api-keys",
    },
    Service {
        id: "firecrawl",
        name: "Firecrawl",
        about: "Has a free plan with some searches a month.",
        free: true,
        kind: Search(search::Service::Firecrawl),
        key_page: "https://www.firecrawl.dev/app/api-keys",
    },
    Service {
        id: "serper",
        name: "Serper",
        about: "Results from Google. New accounts get 2,500 searches once.",
        free: true,
        kind: Search(search::Service::Serper),
        key_page: "https://serper.dev/api-keys",
    },
    Service {
        id: "brave",
        name: "Brave Search",
        about: "Has an index of its own. It may ask for a payment card.",
        free: false,
        kind: Search(search::Service::Brave),
        key_page: "https://api-dashboard.search.brave.com/app/keys",
    },
];

pub fn service(id: &str) -> Result<&'static Service, String> {
    SERVICES
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "unknown service".into())
}

/// The model this service answers with, or an empty text.
fn model_of<'a>(settings: &'a Settings, id: &str) -> &'a str {
    match id {
        "groq" => &settings.groq_model,
        "gemini" => &settings.gemini_model,
        _ => settings.service_models.get(id).map_or("", String::as_str),
    }
}

/// Can this model look at pictures? Most services do not say.
fn sees(model: &str) -> bool {
    const YES: [&str; 26] = [
        "vision",
        "-vl",
        "omni",
        "pixtral",
        "gemini",
        "gemma-3",
        "gemma-4",
        "gpt-4o",
        "gpt-4.1",
        "gpt-5",
        "gpt-6",
        "claude",
        "grok-4",
        "llama-4",
        "mistral-medium",
        "mistral-large",
        "mistral-small",
        "mistral-5",
        "qwen3.5",
        "qwen3.6",
        "qwen3.8",
        "qwen4",
        "kimi-k2.5",
        "kimi-k3",
        "glm-5.4",
        "glm-5.3-flash",
    ];
    let model = model.to_lowercase();
    YES.iter().any(|part| model.contains(part))
}

/// What a service understands beside the usual, mostly to answer without thinking
/// for long.
fn options(id: &str, model: &str) -> Value {
    match id {
        "groq" if model.contains("gpt-oss") => {
            json!({ "reasoning_effort": "low", "include_reasoning": false })
        }
        "groq" if model.contains("qwen3") => {
            json!({ "reasoning_effort": "none", "reasoning_format": "hidden" })
        }
        "gemini" => json!({ "reasoning_effort": "low" }),
        "openrouter" => json!({ "reasoning": { "effort": "low" } }),
        _ => json!({}),
    }
}

fn fields(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// A model that is ready to answer.
struct Ready {
    /// What the setting `chat_model` calls it.
    id: String,
    service: &'static Service,
    /// Eden may use it without being told to.
    free: bool,
    provider: Provider,
}

/// Every model behind a key, in the order Eden tries them.
fn ready(settings: &Settings, key: &dyn Fn(&str) -> Option<String>) -> Vec<Ready> {
    let mut all = Vec::new();
    for service in &SERVICES {
        let Answers { url, plain, .. } = &service.kind else {
            continue;
        };
        let Some(key) = key(service.id) else {
            continue;
        };
        let model = model_of(settings, service.id);
        let mut models = vec![(service.id, service.name, model, sees(model))];
        if service.id == "groq" {
            let second = settings.groq_vision_model.as_str();
            models.push((SECOND, "Groq's second model", second, true));
        }
        for (id, name, model, sees) in models.into_iter().filter(|m| !m.2.is_empty()) {
            all.push(Ready {
                id: id.into(),
                service,
                free: service.free && (service.id != "openrouter" || model.ends_with("free")),
                provider: Provider {
                    name: name.into(),
                    url: (*url).into(),
                    model: model.into(),
                    key: Some(key.clone()),
                    extra: fields(options(service.id, model)),
                    plain_tool_results: *plain,
                    sees,
                },
            });
        }
    }
    all
}

fn local(settings: &Settings, model: &str, sees: bool) -> Provider {
    Provider {
        name: LOCAL_NAME.into(),
        url: settings.local_url.clone(),
        model: model.into(),
        key: None,
        // On this computer, thinking first would take minutes.
        extra: fields(json!({ "reasoning_effort": "none" })),
        plain_tool_results: false,
        sees,
    }
}

/// The models that may answer, in the order Eden asks them.
fn order(settings: &Settings, key: &dyn Fn(&str) -> Option<String>) -> Vec<Provider> {
    if let Some(model) = settings.chat_model.strip_prefix(LOCAL) {
        // Who chooses a model on this computer may not want the others to read
        // along, so none of them takes over.
        return vec![local(settings, model, settings.chat_model_sees)];
    }
    let (chosen, others): (Vec<_>, Vec<_>) = ready(settings, key)
        .into_iter()
        .partition(|r| r.id == settings.chat_model);
    // What costs money only answers if the user has chosen it, or has nothing else.
    let nothing_free = chosen.is_empty() && others.iter().all(|r| !r.free);
    let others = others.into_iter().filter(|r| r.free || nothing_free);
    let mut all: Vec<_> = chosen
        .into_iter()
        .chain(others)
        .map(|r| r.provider)
        .collect();
    if !settings.local_model.is_empty() {
        all.push(local(settings, &settings.local_model, settings.local_sees));
    }
    all
}

pub fn providers(settings: &Settings) -> Vec<Provider> {
    order(settings, &keys::read)
}

/// Has the user chosen a model for the chat that can be used?
pub fn has_chosen(settings: &Settings) -> bool {
    let chosen = &settings.chat_model;
    chosen.starts_with(LOCAL) || ready(settings, &keys::read).iter().any(|r| r.id == *chosen)
}

/// The names of the models whose free requests are worth counting.
pub fn free_names(settings: &Settings) -> Vec<String> {
    let all = ready(settings, &keys::read).into_iter();
    all.filter(|r| r.free).map(|r| r.provider.name).collect()
}

/// The search services that Eden has a key for.
pub fn searches() -> Vec<search::Key> {
    let keys = SERVICES.iter().filter_map(|s| {
        let service = match &s.kind {
            Search(service) => *service,
            _ if s.id == "groq" => search::Service::Groq,
            _ => return None,
        };
        keys::read(s.id).map(|key| search::Key { service, key })
    });
    keys.collect()
}

#[derive(Serialize)]
pub struct Info {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    free: bool,
    /// It searches the web, and does not answer.
    search: bool,
    saved: bool,
    model: String,
}

/// Every service, and whether there is a key. The keys never go to the window.
#[tauri::command(async)]
pub fn services(eden: State<Eden>) -> Vec<Info> {
    let settings = eden.settings.lock().unwrap().clone();
    let all = SERVICES.iter().map(|s| Info {
        id: s.id,
        name: s.name,
        about: s.about,
        free: s.free,
        search: matches!(s.kind, Search(_)),
        saved: keys::read(s.id).is_some(),
        model: model_of(&settings, s.id).to_owned(),
    });
    all.collect()
}

/// Models that are for something other than answering.
fn answers(model: &str) -> bool {
    const NO: [&str; 33] = [
        "embed",
        "whisper",
        "tts",
        "audio",
        "image",
        "dall-e",
        "moderation",
        "guard",
        "safety",
        "rerank",
        "transcri",
        "realtime",
        "video",
        "sora",
        "veo",
        "imagen",
        "lyria",
        "banana",
        "speech",
        "orpheus",
        "clip",
        "ocr",
        "translate",
        "-pii",
        "detector",
        "starcoder",
        "davinci",
        "babbage",
        "robotics",
        "computer-use",
        "deep-research",
        ":batch",
        "bge-",
    ];
    let model = model.to_lowercase();
    !NO.iter().any(|part| model.contains(part))
}

fn best(prefer: &[&str], models: &[Listed]) -> Option<String> {
    let known = prefer.iter().find_map(|part| {
        let part = part.to_lowercase();
        let fit = models
            .iter()
            .filter(|m| m.id.to_lowercase().contains(&part));
        // The shortest name is the plain model, without a date or a speciality.
        fit.min_by_key(|m| m.id.len())
    });
    let best = known.or_else(|| models.iter().max_by_key(|m| m.created));
    best.map(|m| m.id.clone())
}

/// The newest ones first.
fn offered(url: &str, key: &str) -> Result<Vec<Listed>, Failure> {
    let mut all = eden_brain::models(url, key)?;
    all.retain(|m| answers(&m.id));
    all.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.id.cmp(&b.id)));
    all.dedup_by(|a, b| a.id == b.id);
    Ok(all)
}

/// The names of the models that a service offers.
#[tauri::command(async)]
pub fn service_models(id: String) -> Result<Vec<String>, String> {
    let service = service(&id)?;
    let Answers { url, .. } = &service.kind else {
        return Err("this service does not answer".into());
    };
    let key = keys::read(service.id).ok_or("there is no key for it")?;
    let all = offered(url, &key).map_err(|why| format!("{} {why}", service.name))?;
    let (free, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|m| m.id.ends_with("free"));
    Ok(free.into_iter().chain(others).map(|m| m.id).collect())
}

fn keep_model(app: &AppHandle, id: &str, model: &str) -> Result<(), String> {
    let eden = app.state::<Eden>();
    let mut settings = eden.settings.lock().unwrap();
    let mut new = settings.clone();
    match id {
        "groq" => new.groq_model = model.into(),
        "gemini" => new.gemini_model = model.into(),
        _ => drop(new.service_models.insert(id.into(), model.into())),
    }
    crate::settings::save_models(&new).map_err(|e| e.to_string())?;
    *settings = new;
    Ok(())
}

#[tauri::command(async)]
pub fn set_service_model(app: AppHandle, id: String, model: String) -> Result<(), String> {
    let service = service(&id)?;
    let fits = !model.is_empty() && model.len() < 200 && !model.chars().any(char::is_control);
    if !fits {
        return Err("that is not the name of a model".into());
    }
    keep_model(&app, service.id, &model)?;
    crate::reload_brain(&app);
    Ok(())
}

/// Checks a key, and picks a model if there is none yet. The error is `None` if
/// the key was turned down. Returns what to tell the user.
pub fn try_key(app: &AppHandle, service: &Service, key: &str) -> Result<String, Option<String>> {
    let (url, check, prefer) = match &service.kind {
        Search(it) => {
            search::check(*it, key)?;
            return Ok("The key works and is saved. Eden searches with it from now on.".into());
        }
        Answers {
            url, check, prefer, ..
        } => (url, check, prefer),
    };
    let told = |why: Failure| match why {
        Failure::KeyRejected => None,
        why => Some(why.to_string()),
    };
    if let At(address) = check {
        match eden_brain::check_key(address, key) {
            Ok(()) | Err(Failure::LimitReached) => {}
            Err(why) => return Err(told(why)),
        }
    }
    let models = match offered(url, key) {
        Err(Failure::LimitReached) => Vec::new(),
        other => other.map_err(told)?,
    };
    let eden = app.state::<Eden>();
    let now = model_of(&eden.settings.lock().unwrap(), service.id).to_owned();
    if !models.is_empty() && !models.iter().any(|m| m.id == now) {
        if let Some(best) = best(prefer, &models) {
            keep_model(app, service.id, &best).map_err(Some)?;
        }
    }
    Ok(match (check, service.free) {
        (Never, _) => {
            "The key is saved. Your first question to this service shows whether it works."
        }
        (_, true) => "The key works and is saved.",
        _ => {
            "The key works and is saved. Choose this model in the chat when you want it to answer."
        }
    }
    .into())
}

#[derive(Serialize)]
pub struct Choice {
    /// What `use_chat_model` wants.
    id: String,
    /// The id of the service, for its logo.
    service: &'static str,
    name: &'static str,
    model: String,
    free: bool,
}

/// What can answer in the chat.
#[derive(Serialize)]
pub struct ChatModels {
    /// The chosen one, or empty if Eden decides.
    chosen: String,
    services: Vec<Choice>,
    /// The names of the models on this computer, or `None` if Ollama is not running.
    local: Option<Vec<String>>,
    ollama: bool,
}

#[tauri::command(async)]
pub fn chat_models(eden: State<Eden>) -> ChatModels {
    let settings = eden.settings.lock().unwrap().clone();
    let services = ready(&settings, &keys::read).into_iter().map(|r| Choice {
        id: r.id,
        service: r.service.id,
        name: r.service.name,
        model: r.provider.model,
        free: r.free,
    });
    let local = eden_brain::offline::models(&settings.local_url);
    ChatModels {
        services: services.collect(),
        local: local.map(|all| all.into_iter().map(|m| m.name).collect()),
        ollama: window::ollama().is_some(),
        chosen: match has_chosen(&settings) {
            true => settings.chat_model,
            false => String::new(),
        },
    }
}

/// Lets this model answer from now on, or whichever is free if it is empty.
#[tauri::command(async)]
pub fn use_chat_model(app: AppHandle, id: String) -> Result<(), String> {
    choose(&app, &id)
}

pub fn choose(app: &AppHandle, id: &str) -> Result<(), String> {
    let eden = app.state::<Eden>();
    let mut settings = eden.settings.lock().unwrap();
    let mut new = settings.clone();
    (new.chat_model, new.chat_model_sees) = (id.into(), false);
    if let Some(name) = id.strip_prefix(LOCAL) {
        let models = eden_brain::offline::models(&settings.local_url).unwrap_or_default();
        let model = models.into_iter().find(|m| m.name == name);
        new.chat_model_sees = model.ok_or("this model is no longer there")?.sees;
    } else if !id.is_empty() && !has_chosen(&new) {
        return Err("there is no key for this service".into());
    }
    crate::settings::save_chat_model(&new).map_err(|e| e.to_string())?;
    *settings = new;
    drop(settings);
    crate::reload_brain(app);
    Ok(())
}

/// A key or a model on this computer is gone. If it was the chosen one, Eden
/// decides again.
pub fn gone(app: &AppHandle, service: Option<&str>, model: Option<&str>) -> Result<(), String> {
    let chosen = {
        let eden = app.state::<Eden>();
        let settings = eden.settings.lock().unwrap();
        settings.chat_model.clone()
    };
    let was_it = match chosen.strip_prefix(LOCAL) {
        Some(name) => model == Some(name),
        None => !chosen.is_empty() && service == chosen.split(':').next(),
    };
    match was_it {
        true => choose(app, ""),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(settings: &Settings, saved: &[&str]) -> Vec<String> {
        let key = |id: &str| saved.contains(&id).then(|| "k".to_owned());
        let all = order(settings, &key).into_iter();
        all.map(|p| p.name).collect()
    }

    fn settings(text: &str) -> Settings {
        crate::settings::parse(text).unwrap()
    }

    #[test]
    fn paid_services_only_answer_when_chosen() {
        let models = "service_models = { openai = \"gpt-6\", mistral = \"m\" }\n";
        let saved = ["groq", "openai", "mistral"];
        let auto = settings(models);
        let groq = ["Groq", "Groq's second model"];
        assert_eq!(names(&auto, &saved), [groq[0], groq[1], "Mistral"]);
        let chosen = settings(&format!("{models}chat_model = \"openai\""));
        assert_eq!(
            names(&chosen, &saved),
            ["OpenAI", groq[0], groq[1], "Mistral"]
        );
        // Its key is gone.
        assert_eq!(names(&chosen, &["groq"]), groq);
        // There is nothing else.
        assert_eq!(names(&auto, &["openai"]), ["OpenAI"]);
        // Without a model, a key alone is no use.
        assert_eq!(names(&auto, &["xai"]), Vec::<String>::new());
    }

    #[test]
    fn openrouter_is_only_free_with_a_free_model() {
        let of =
            |model: &str| settings(&format!("service_models = {{ openrouter = \"{model}\" }}"));
        let saved = ["groq", "openrouter"];
        assert_eq!(names(&of("a/b:free"), &saved).len(), 3);
        assert_eq!(names(&of("openrouter/free"), &saved).len(), 3);
        assert_eq!(names(&of("a/b"), &saved).len(), 2);
    }

    #[test]
    fn a_model_on_this_computer_answers_alone() {
        let chosen = settings("chat_model = \"local:llama2:latest\"\nchat_model_sees = true");
        let key = |_: &str| Some("k".to_owned());
        let all = order(&chosen, &key);
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].model.as_str(), all[0].sees),
            ("llama2:latest", true)
        );
        assert!(all[0].key.is_none());
        let backup = settings("local_model = \"llama2\"");
        assert_eq!(names(&backup, &["gemini"]), ["Gemini", LOCAL_NAME]);
    }

    #[test]
    fn picks_a_model_that_answers() {
        let list = |ids: &[&str]| -> Vec<Listed> {
            let all = ids.iter().zip(0..);
            all.map(|(id, created)| Listed {
                id: (*id).into(),
                created,
            })
            .collect()
        };
        let models = list(&["gpt-6-2026-05-01", "gpt-6", "gpt-6-mini", "o9"]);
        assert_eq!(best(&["gpt-7", "gpt-6"], &models).as_deref(), Some("gpt-6"));
        assert_eq!(best(&["none"], &models).as_deref(), Some("o9"));
        assert_eq!(best(&["none"], &[]), None);
        for no in [
            "whisper-large-v3",
            "text-embedding-3",
            "Llama-Guard-4",
            "gpt-image-2",
        ] {
            assert!(!answers(no), "{no}");
        }
        assert!(answers("openai/gpt-oss-120b") && answers("claude-opus-5-6"));
        assert!(sees("google/gemma-4-31b-it:free") && !sees("openai/gpt-oss-120b"));
    }

    #[test]
    fn every_service_is_complete() {
        for (i, s) in SERVICES.iter().enumerate() {
            assert!(s.key_page.starts_with("https://"), "{}", s.id);
            assert!(SERVICES[..i].iter().all(|other| other.id != s.id));
            if let Answers { url, .. } = &s.kind {
                assert!(url.starts_with("https://") && !url.ends_with('/'));
            }
        }
    }

    /// Searches the web with the keys that are saved, and uses a few free requests.
    #[test]
    #[ignore]
    fn searches_with_the_saved_keys() {
        let web = eden_web::Web::new(searches()).logged(|line| println!("{line}"));
        // As on days when DuckDuckGo refuses. What is left is Groq.
        web.skip(search::Service::DuckDuckGo);
        web.skip(search::Service::Wikipedia);
        for query in ["best museums in Lisbon", "how do heat pumps work"] {
            let from = std::time::Instant::now();
            let found = web.search(&query.into()).unwrap();
            println!("{query}: {:?}", from.elapsed());
            for s in &found {
                println!("  {} {} characters", s.url, s.text.chars().count());
            }
            assert!(!found[0].text.is_empty());
        }
    }

    /// Asks the real services with a made-up key, to check addresses.
    #[test]
    #[ignore]
    fn real_services_turn_down_a_wrong_key() {
        std::thread::scope(|scope| {
            for s in &SERVICES {
                scope.spawn(move || {
                    let (at, search);
                    let result = match &s.kind {
                        Search(it) => {
                            search = search::check(*it, "made-up");
                            format!("{search:?}")
                        }
                        Answers {
                            check: At(address), ..
                        } => {
                            at = eden_brain::check_key(address, "made-up");
                            format!("{at:?}")
                        }
                        Answers { url, .. } => {
                            format!("{:?}", offered(url, "made-up").map(|all| all.len()))
                        }
                    };
                    println!("{:12} {result}", s.id);
                });
            }
        });
    }
}
