//! Web search. No free search service answers all the time, so Eden asks one
//! after another until one does, and leaves those alone that refused.

use crate::{duckduckgo_results, source, Result, Source, Web, RESULTS};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ureq::http::Response;
use ureq::Body;

const DUCKDUCKGO: &str = "https://html.duckduckgo.com/html/";
const WIKIPEDIA: &str = "https://en.wikipedia.org/w/api.php";
const GROQ: &str = "https://api.groq.com/openai/v1/chat/completions";
/// Can search the web on Groq's side, and has free requests of its own.
const GROQ_MODEL: &str = "openai/gpt-oss-20b";

/// The same search again within this time gets the same results.
const KNOWN: Duration = Duration::from_secs(600);
/// How long a service is left alone.
const REST_REFUSED: Duration = Duration::from_secs(1800);
const REST_LIMIT: Duration = Duration::from_secs(600);
const REST_PROBLEM: Duration = Duration::from_secs(60);
/// Groq's model takes longer than a plain search.
const PATIENCE: Duration = Duration::from_secs(25);

/// A search service with the user's key for it.
#[derive(Clone)]
pub struct Key {
    pub service: Service,
    pub key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    Tavily,
    Brave,
    Exa,
    Firecrawl,
    Serper,
    /// Not made for searching, but the key for the language model can do it.
    Groq,
    DuckDuckGo,
    Wikipedia,
}

impl Service {
    fn name(self) -> &'static str {
        match self {
            Self::Tavily => "Tavily",
            Self::Brave => "Brave Search",
            Self::Exa => "Exa",
            Self::Firecrawl => "Firecrawl",
            Self::Serper => "Serper",
            Self::Groq => "Groq's search",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Wikipedia => "Wikipedia",
        }
    }
}

/// What searches have shown so far.
#[derive(Default)]
pub(crate) struct Memory {
    resting: Mutex<HashMap<Service, Instant>>,
    known: Mutex<Vec<(String, Instant, Vec<Source>)>>,
}

/// Why a service gave no results, and how long it is left alone.
#[derive(Debug, PartialEq)]
struct Trouble {
    why: String,
    rest: Duration,
}

impl Trouble {
    fn new(why: impl Into<String>, rest: Duration) -> Self {
        let why = why.into();
        Self { why, rest }
    }
}

type Answer<T> = std::result::Result<T, Trouble>;

fn unreachable(_: ureq::Error) -> Trouble {
    Trouble::new("could not be reached", Duration::ZERO)
}

/// Turns anything but a good answer into the reason why there is none.
fn judge(status: u16, retry_after: Option<u64>) -> Answer<()> {
    Err(match status {
        200 => return Ok(()),
        // DuckDuckGo answers 202 when it wants to see a person.
        202 => Trouble::new("refused", REST_REFUSED),
        401 | 403 => Trouble::new("did not accept the key", REST_REFUSED),
        402 | 429 | 432 | 433 => {
            let rest = retry_after.map_or(REST_LIMIT, |s| Duration::from_secs(s.clamp(2, 3600)));
            Trouble::new("has reached its limit", rest)
        }
        // This is how Brave Search turns down a key.
        422 => Trouble::new("did not accept the request", REST_LIMIT),
        code => Trouble::new(format!("answered with error {code}"), REST_PROBLEM),
    })
}

fn text(mut response: Response<Body>) -> Answer<String> {
    let retry_after = response.headers().get("retry-after");
    let retry_after = retry_after.and_then(|v| v.to_str().ok()?.parse::<f32>().ok());
    judge(
        response.status().as_u16(),
        retry_after.map(|s| s.ceil() as u64),
    )?;
    response.body_mut().read_to_string().map_err(unreachable)
}

fn value(response: Response<Body>) -> Answer<Value> {
    let text = text(response)?;
    serde_json::from_str(&text).map_err(|_| Trouble::new("gave a strange answer", REST_PROBLEM))
}

/// Results in a list, whatever this service calls their parts.
fn results(list: &Value, title: &str, url: &str, texts: &[&str]) -> Vec<Source> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(|r| {
        let excerpt = texts.iter().find_map(|name| match &r[*name] {
            Value::String(text) => Some(text.clone()),
            Value::Array(parts) => Some(
                parts
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => None,
        });
        let title = r[title].as_str().filter(|t| !t.trim().is_empty())?;
        source(title, r[url].as_str()?, &excerpt.unwrap_or_default())
    })
    .collect()
}

/// Pages that a model on Groq has found. They come without excerpts.
fn groq_results(answer: &Value) -> Vec<Source> {
    let tools = answer["choices"][0]["message"]["executed_tools"].as_array();
    let mut all = Vec::<Source>::new();
    for tool in tools.into_iter().flatten() {
        for found in results(
            &tool["search_results"]["results"],
            "title",
            "url",
            &["content"],
        ) {
            if !all.iter().any(|s| s.url == found.url) {
                all.push(found);
            }
        }
    }
    all
}

fn wikipedia_results(answer: &Value) -> Vec<Source> {
    let mut pages = answer["query"]["pages"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    pages.sort_by_key(|p| p["index"].as_i64());
    results(&json!(pages), "title", "fullurl", &["extract"])
}

impl Web {
    /// Searches with the first service that answers. Some results may have no
    /// excerpt.
    pub(crate) fn find(&self, query: &str) -> Result<Vec<Source>> {
        let wanted = query
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        {
            let mut known = self.memory.known.lock().unwrap();
            known.retain(|(_, at, _)| at.elapsed() < KNOWN);
            if let Some((_, _, found)) = known.iter().find(|(q, ..)| *q == wanted) {
                return Ok(found.clone());
            }
        }
        // Keys made for searching come first. The user's few requests to Groq are
        // only used when the search without a key refuses.
        let (last, first): (Vec<_>, Vec<_>) =
            self.keys.iter().partition(|k| k.service == Service::Groq);
        let order = first.into_iter().map(|k| (k.service, k.key.as_str()));
        let order = order.chain([(Service::DuckDuckGo, "")]);
        let order = order.chain(last.into_iter().map(|k| (k.service, k.key.as_str())));
        let (mut answered, mut reached) = (false, false);
        for (service, key) in order.chain([(Service::Wikipedia, "")]) {
            let until = self.memory.resting.lock().unwrap().get(&service).copied();
            if until.is_some_and(|until| Instant::now() < until) {
                reached = true;
                continue;
            }
            match self.ask(service, key, query) {
                Ok(found) if found.is_empty() => answered = true,
                Ok(found) => {
                    let mut known = self.memory.known.lock().unwrap();
                    known.push((wanted, Instant::now(), found.clone()));
                    return Ok(found);
                }
                Err(Trouble { why, rest }) => {
                    self.tell(&format!("search: {} {why}", service.name()));
                    reached |= !rest.is_zero();
                    let mut resting = self.memory.resting.lock().unwrap();
                    resting.insert(service, Instant::now() + rest);
                }
            }
        }
        Err(match (answered, reached) {
            (true, _) => "the search found nothing",
            (_, true) => "no search service is answering right now",
            _ => "the search could not be reached",
        }
        .into())
    }

    /// Leaves a service alone for a while, as if it had refused.
    pub fn skip(&self, service: Service) {
        let until = Instant::now() + REST_REFUSED;
        self.memory.resting.lock().unwrap().insert(service, until);
    }

    fn ask(&self, service: Service, key: &str, query: &str) -> Answer<Vec<Source>> {
        let bearer = format!("Bearer {key}");
        let post = |url: &str, header: (&str, &str), body: Value, patience: Duration| {
            let request = self.agent.post(url).header(header.0, header.1);
            let request = request.header("Content-Type", "application/json");
            let request = request.config().timeout_global(Some(patience)).build();
            request.send(body.to_string()).map_err(unreachable)
        };
        let soon = Duration::from_secs(12);
        let found = match service {
            Service::Tavily => {
                let body = json!({ "query": query, "max_results": RESULTS });
                let url = "https://api.tavily.com/search";
                let answer = value(post(url, ("Authorization", &bearer), body, soon)?)?;
                results(&answer["results"], "title", "url", &["content"])
            }
            Service::Exa => {
                let body = json!({ "query": query, "numResults": RESULTS,
                    "contents": { "highlights": true } });
                let url = "https://api.exa.ai/search";
                let answer = value(post(url, ("Authorization", &bearer), body, soon)?)?;
                results(&answer["results"], "title", "url", &["highlights", "text"])
            }
            Service::Firecrawl => {
                let body = json!({ "query": query, "limit": RESULTS });
                let url = "https://api.firecrawl.dev/v2/search";
                let answer = value(post(url, ("Authorization", &bearer), body, soon)?)?;
                results(&answer["data"]["web"], "title", "url", &["description"])
            }
            Service::Serper => {
                let body = json!({ "q": query, "num": RESULTS });
                let url = "https://google.serper.dev/search";
                let answer = value(post(url, ("X-API-KEY", key), body, soon)?)?;
                results(&answer["organic"], "title", "link", &["snippet"])
            }
            Service::Brave => {
                let request = self
                    .agent
                    .get("https://api.search.brave.com/res/v1/web/search")
                    .header("X-Subscription-Token", key)
                    .header("Accept", "application/json")
                    .query("q", query)
                    .query("count", RESULTS.to_string());
                let answer = value(request.call().map_err(unreachable)?)?;
                let mut found =
                    results(&answer["web"]["results"], "title", "url", &["description"]);
                // Brave marks the words that were searched for.
                for s in &mut found {
                    s.text = s.text.replace("<strong>", "").replace("</strong>", "");
                    s.title = s.title.replace("<strong>", "").replace("</strong>", "");
                }
                found
            }
            Service::Groq => {
                let body = json!({
                    "model": GROQ_MODEL,
                    "reasoning_effort": "low",
                    "max_completion_tokens": 300,
                    "messages": [{ "role": "user", "content": format!(
                        "Search the web once for: {query}\nDo not open any page. Then answer only: done"
                    ) }],
                    "tools": [{ "type": "browser_search" }],
                    "tool_choice": "required",
                });
                let answer = value(post(GROQ, ("Authorization", &bearer), body, PATIENCE)?)?;
                groq_results(&answer)
            }
            Service::DuckDuckGo => {
                let request = self.agent.get(DUCKDUCKGO).query("q", query);
                duckduckgo_results(&text(request.call().map_err(unreachable)?)?)
            }
            Service::Wikipedia => {
                let mut request = self.agent.get(WIKIPEDIA).query("gsrsearch", query);
                for (name, value) in [
                    ("action", "query"),
                    ("format", "json"),
                    ("formatversion", "2"),
                    ("generator", "search"),
                    ("gsrlimit", "4"),
                    ("prop", "extracts|info"),
                    ("inprop", "url"),
                    ("exintro", "1"),
                    ("explaintext", "1"),
                    ("exlimit", "4"),
                    ("exchars", "600"),
                ] {
                    request = request.query(name, value);
                }
                wikipedia_results(&value(request.call().map_err(unreachable)?)?)
            }
        };
        Ok(found)
    }
}

/// Tries a key with one search. The error is `None` if the key was turned down.
pub fn check(service: Service, key: &str) -> std::result::Result<(), Option<String>> {
    let web = Web::new(Vec::new());
    match web.ask(service, key, "weather") {
        Ok(_) => Ok(()),
        Err(t) if t.why.contains("limit") => Ok(()),
        Err(t) if t.why.contains("accept") => Err(None),
        Err(t) => Err(Some(t.why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_rests_the_service() {
        assert_eq!(judge(200, None), Ok(()));
        assert_eq!(judge(202, None).unwrap_err().rest, REST_REFUSED);
        assert_eq!(judge(429, None).unwrap_err().rest, REST_LIMIT);
        let soon = judge(429, Some(6)).unwrap_err();
        assert_eq!(soon.rest, Duration::from_secs(6));
        assert_eq!(judge(500, None).unwrap_err().rest, REST_PROBLEM);
    }

    #[test]
    fn reads_what_the_services_send() {
        let groq = json!({ "choices": [{ "message": { "executed_tools": [
            { "search_results": { "results": [
                { "title": "A", "url": "https://a.example/", "content": "" },
                { "title": "", "url": "https://b.example/", "content": "" },
            ]}},
            { "type": "browser_search" },
            { "search_results": { "results": [
                { "title": "A again", "url": "https://a.example/", "content": "" },
            ]}},
        ]}}]});
        let found = groq_results(&groq);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].title.as_str(), found[0].text.as_str()), ("A", ""));

        let wikipedia = json!({ "query": { "pages": [
            { "index": 2, "title": "Second", "fullurl": "https://en.wikipedia.org/wiki/2", "extract": "Two" },
            { "index": 1, "title": "First", "fullurl": "https://en.wikipedia.org/wiki/1", "extract": "One" },
        ]}});
        let found = wikipedia_results(&wikipedia);
        assert_eq!(
            (found[0].title.as_str(), found[0].text.as_str()),
            ("First", "One")
        );
        assert!(wikipedia_results(&json!({})).is_empty());

        let exa = json!([{ "title": "T", "url": "https://e.example/", "highlights": ["x", "y"] }]);
        assert_eq!(
            results(&exa, "title", "url", &["highlights"])[0].text,
            "x\ny"
        );
    }

    #[test]
    fn asks_nobody_twice_for_the_same() {
        let web = Web::new(Vec::new());
        let found = vec![Source {
            title: "T".into(),
            url: "https://a.example/".into(),
            text: "x".into(),
        }];
        let entry = ("two words".into(), Instant::now(), found.clone());
        web.memory.known.lock().unwrap().push(entry);
        assert_eq!(web.find(" Two  words ").unwrap(), found);
        // Everybody is resting, so nothing is sent.
        for service in [Service::DuckDuckGo, Service::Wikipedia] {
            web.skip(service);
        }
        let why = web.find("something else").unwrap_err();
        assert!(why.contains("right now"), "{why}");
    }

    /// Needs the internet: DuckDuckGo and Wikipedia.
    #[test]
    #[ignore]
    fn searches_without_a_key() {
        let web = Web::new(Vec::new()).logged(|line| println!("{line}"));
        for query in ["electric car range", "history of tea", "tallest building"] {
            let from = Instant::now();
            let found = web.search(query).unwrap();
            println!("{:?} {} {}", from.elapsed(), found.len(), found[0].url);
            assert!(!found[0].text.is_empty());
        }
    }
}
