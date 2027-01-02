//! Web search. No free search service answers all the time, so Eden asks one
//! after another until one does, and leaves those alone that refused.

use crate::news::{self, date_of, day, day_number};
use crate::research::{mix, site};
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
const SOON: Duration = Duration::from_secs(12);

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub words: String,
    /// Only reports in the news.
    pub news: bool,
    /// Only what came out recently.
    pub since: Option<Since>,
    /// Only pages of this site, such as "bbc.co.uk".
    pub site: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Since {
    Day,
    Week,
    Month,
    Year,
}

impl Since {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name.trim().to_lowercase().as_str() {
            "day" | "today" => Self::Day,
            "week" => Self::Week,
            "month" => Self::Month,
            "year" => Self::Year,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    /// Its first letter is what most services call it.
    fn letter(self) -> &'static str {
        &self.name()[..1]
    }

    /// The day on which it begins, with one more for other time zones.
    fn first_day(self) -> i64 {
        let days = match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 31,
            Self::Year => 366,
        };
        news::today() - days - 1
    }
}

impl From<&str> for Search {
    fn from(words: &str) -> Self {
        Self {
            words: words.to_owned(),
            ..Self::default()
        }
    }
}

impl Search {
    /// The same for every way to write the same search.
    fn key(&self) -> String {
        let words = self.words.split_whitespace().collect::<Vec<_>>().join(" ");
        let since = self.since.map_or("", Since::letter);
        format!("{words}|{}|{since}|{}", self.news, self.site).to_lowercase()
    }

    /// The words for services that find the site in them.
    fn with_site(&self) -> String {
        match self.site.is_empty() {
            true => self.words.clone(),
            false => format!("{} site:{}", self.words, self.site),
        }
    }

    /// Not every service keeps to the site and the time.
    fn fits(&self, found: &Source) -> bool {
        let wanted = self.site.to_lowercase();
        let of = site(&found.url).to_lowercase();
        let here = wanted.is_empty() || of == wanted || of.ends_with(&format!(".{wanted}"));
        let day = day_number(&found.date);
        let old = self
            .since
            .zip(day)
            .is_some_and(|(s, day)| day < s.first_day());
        here && !old
    }
}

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
    /// Only has news.
    BingNews,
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
            Self::BingNews => "Bing News",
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
        let mut found = source(title, r[url].as_str()?, &excerpt.unwrap_or_default())?;
        const DATES: [&str; 5] = ["published_date", "publishedDate", "page_age", "date", "age"];
        let date = DATES.iter().find_map(|name| r[*name].as_str());
        found.date = day(date.unwrap_or_default());
        Some(found)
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
    pub(crate) fn find(&self, search: &Search) -> Result<Vec<Source>> {
        let wanted = search.key();
        {
            let mut known = self.memory.known.lock().unwrap();
            known.retain(|(_, at, _)| at.elapsed() < KNOWN);
            if let Some((_, _, found)) = known.iter().find(|(q, ..)| *q == wanted) {
                return Ok(found.clone());
            }
        }
        // What is new is often only in the news, which a plain search finds late.
        let recent = matches!(search.since, Some(Since::Day | Since::Week | Since::Month));
        let fresh = (recent && !search.news && self.may_ask(Service::BingNews)).then(|| {
            let (web, search) = (self.clone(), search.clone());
            std::thread::spawn(move || web.try_asking(Service::BingNews, "", &search))
        });
        // Keys made for searching come first. The user's few requests to Groq are
        // only used when the search without a key refuses.
        let (last, first): (Vec<_>, Vec<_>) =
            self.keys.iter().partition(|k| k.service == Service::Groq);
        let order = first.into_iter().map(|k| (k.service, k.key.as_str()));
        let order = order.chain(search.news.then_some((Service::BingNews, "")));
        let order = order.chain([(Service::DuckDuckGo, "")]);
        let order = order.chain(last.into_iter().map(|k| (k.service, k.key.as_str())));
        let (mut answered, mut reached) = (false, false);
        // An encyclopedia has no news, and is a site of its own.
        let general = !search.news && search.site.is_empty();
        let mut best = Vec::new();
        for (service, key) in order.chain(general.then_some((Service::Wikipedia, ""))) {
            if !self.may_ask(service) {
                reached = true;
                continue;
            }
            match self.try_asking(service, key, search) {
                Ok(found) if found.is_empty() => answered = true,
                Ok(found) => {
                    best = found;
                    break;
                }
                Err(rest) => reached |= !rest.is_zero(),
            }
        }
        let fresh = fresh.and_then(|f| f.join().ok()?.ok()).unwrap_or_default();
        if !fresh.is_empty() {
            best = mix(vec![best, fresh], search.site.is_empty());
        }
        if !best.is_empty() {
            let mut known = self.memory.known.lock().unwrap();
            known.push((wanted, Instant::now(), best.clone()));
            return Ok(best);
        }
        let narrow = search.since.is_some() || !search.site.is_empty() || search.news;
        Err(match (answered, reached) {
            (true, _) if narrow => {
                "the search found nothing. Try it again without the time, the site or the news"
            }
            (true, _) => "the search found nothing",
            (_, true) => "no search service is answering right now",
            _ => "the search could not be reached",
        }
        .into())
    }

    fn may_ask(&self, service: Service) -> bool {
        let until = self.memory.resting.lock().unwrap().get(&service).copied();
        until.is_none_or(|until| Instant::now() >= until)
    }

    /// Asks one service, and remembers how long to leave it alone if it refuses.
    fn try_asking(
        &self,
        service: Service,
        key: &str,
        search: &Search,
    ) -> std::result::Result<Vec<Source>, Duration> {
        match self.ask(service, key, search) {
            Ok(mut found) => {
                found.retain(|s| search.fits(s));
                Ok(found)
            }
            Err(Trouble { why, rest }) => {
                self.tell(&format!("search: {} {why}", service.name()));
                let mut resting = self.memory.resting.lock().unwrap();
                resting.insert(service, Instant::now() + rest);
                Err(rest)
            }
        }
    }

    /// Leaves a service alone for a while, as if it had refused.
    pub fn skip(&self, service: Service) {
        let until = Instant::now() + REST_REFUSED;
        self.memory.resting.lock().unwrap().insert(service, until);
    }

    fn ask(&self, service: Service, key: &str, search: &Search) -> Answer<Vec<Source>> {
        let query = &search.with_site();
        let since = search.since;
        let tbs = since.map(|s| format!("qdr:{}", s.letter()));
        let bearer = format!("Bearer {key}");
        let post = |url: &str, header: (&str, &str), body: Value, patience: Duration| {
            let request = self.agent.post(url).header(header.0, header.1);
            let request = request.header("Content-Type", "application/json");
            let request = request.config().timeout_global(Some(patience)).build();
            request.send(body.to_string()).map_err(unreachable)
        };
        let found = match service {
            Service::Tavily => {
                let mut body = json!({ "query": search.words, "max_results": RESULTS });
                if search.news {
                    body["topic"] = "news".into();
                }
                if let Some(since) = since {
                    body["time_range"] = since.name().into();
                }
                if !search.site.is_empty() {
                    body["include_domains"] = json!([search.site]);
                }
                let url = "https://api.tavily.com/search";
                let answer = value(post(url, ("Authorization", &bearer), body, SOON)?)?;
                results(&answer["results"], "title", "url", &["content"])
            }
            Service::Exa => {
                let mut body = json!({ "query": search.words, "numResults": RESULTS,
                    "contents": { "highlights": true } });
                if search.news {
                    body["category"] = "news".into();
                }
                if let Some(since) = since {
                    let first = format!("{}T00:00:00.000Z", date_of(since.first_day()));
                    body["startPublishedDate"] = first.into();
                }
                if !search.site.is_empty() {
                    body["includeDomains"] = json!([search.site]);
                }
                let url = "https://api.exa.ai/search";
                let answer = value(post(url, ("Authorization", &bearer), body, SOON)?)?;
                results(&answer["results"], "title", "url", &["highlights", "text"])
            }
            Service::Firecrawl => {
                let kind = if search.news { "news" } else { "web" };
                let mut body = json!({ "query": query, "limit": RESULTS, "sources": [kind] });
                if let Some(tbs) = tbs {
                    body["tbs"] = tbs.into();
                }
                let url = "https://api.firecrawl.dev/v2/search";
                let answer = value(post(url, ("Authorization", &bearer), body, SOON)?)?;
                let texts = ["description", "snippet"];
                results(&answer["data"][kind], "title", "url", &texts)
            }
            Service::Serper => {
                let mut body = json!({ "q": query, "num": RESULTS });
                if let Some(tbs) = tbs {
                    body["tbs"] = tbs.into();
                }
                let (kind, list) = match search.news {
                    true => ("news", "news"),
                    false => ("search", "organic"),
                };
                let url = &format!("https://google.serper.dev/{kind}");
                let answer = value(post(url, ("X-API-KEY", key), body, SOON)?)?;
                results(&answer[list], "title", "link", &["snippet"])
            }
            Service::Brave => {
                let kind = if search.news { "news" } else { "web" };
                let mut request = self
                    .agent
                    .get(format!("https://api.search.brave.com/res/v1/{kind}/search"))
                    .header("X-Subscription-Token", key)
                    .header("Accept", "application/json")
                    .query("q", query)
                    .query("count", RESULTS.to_string());
                if let Some(since) = since {
                    request = request.query("freshness", format!("p{}", since.letter()));
                }
                let answer = value(request.call().map_err(unreachable)?)?;
                let list = match search.news {
                    true => &answer["results"],
                    false => &answer["web"]["results"],
                };
                let mut found = results(list, "title", "url", &["description"]);
                // Brave marks the words that were searched for.
                for s in &mut found {
                    s.text = s.text.replace("<strong>", "").replace("</strong>", "");
                    s.title = s.title.replace("<strong>", "").replace("</strong>", "");
                }
                found
            }
            Service::Groq => {
                let mut wish = query.clone();
                if search.news {
                    wish += " news";
                }
                if let Some(since) = since {
                    let first = date_of(since.first_day());
                    wish += &format!(" (only what came out after {first})");
                }
                let body = json!({
                    "model": GROQ_MODEL,
                    "reasoning_effort": "low",
                    "max_completion_tokens": 300,
                    "messages": [{ "role": "user", "content": format!(
                        "Search the web once for: {wish}\nDo not open any page. Then answer only: done"
                    ) }],
                    "tools": [{ "type": "browser_search" }],
                    "tool_choice": "required",
                });
                let answer = value(post(GROQ, ("Authorization", &bearer), body, PATIENCE)?)?;
                groq_results(&answer)
            }
            Service::DuckDuckGo => {
                let mut request = self.agent.get(DUCKDUCKGO).query("q", query);
                if let Some(since) = since {
                    request = request.query("df", since.letter());
                }
                duckduckgo_results(&text(request.call().map_err(unreachable)?)?)
            }
            Service::BingNews => {
                let request = self.agent.get(news::FEED).query("q", query);
                let request = request.query("format", "rss").query("setlang", "en");
                let request = request.query("mkt", "en-US");
                let request = request.config().timeout_global(Some(SOON)).build();
                let mut found = news::from_feed(&text(request.call().map_err(unreachable)?)?);
                // The feed mixes old reports in.
                found.sort_by_key(|s| std::cmp::Reverse(day_number(&s.date)));
                found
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
    match web.ask(service, key, &"weather".into()) {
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
            ..Default::default()
        }];
        let entry = (
            Search::from("two words").key(),
            Instant::now(),
            found.clone(),
        );
        web.memory.known.lock().unwrap().push(entry);
        assert_eq!(web.find(&" Two  words ".into()).unwrap(), found);
        // Everybody is resting, so nothing is sent.
        for service in [Service::DuckDuckGo, Service::Wikipedia] {
            web.skip(service);
        }
        let why = web.find(&"something else".into()).unwrap_err();
        assert!(why.contains("right now"), "{why}");
    }

    #[test]
    fn keeps_to_the_time_and_the_site() {
        let page = |url: &str, age: i64| Source {
            url: url.into(),
            date: date_of(news::today() - age),
            ..Default::default()
        };
        let mut search = Search {
            words: "floods".into(),
            since: Some(Since::Week),
            ..Default::default()
        };
        assert!(search.fits(&page("https://a.example/", 3)));
        assert!(!search.fits(&page("https://a.example/", 30)));
        // Without a date nobody can tell.
        let undated = Source::default();
        assert!(search.fits(&undated));
        search.site = "BBC.co.uk".into();
        assert_eq!(search.with_site(), "floods site:BBC.co.uk");
        assert!(search.fits(&page("https://www.bbc.co.uk/news", 1)));
        assert!(search.fits(&page("https://news.bbc.co.uk/x", 1)));
        assert!(!search.fits(&page("https://notbbc.co.uk/x", 1)));
    }

    /// Needs the internet.
    #[test]
    #[ignore]
    fn finds_news_without_a_key() {
        let web = Web::new(Vec::new()).logged(|line| println!("{line}"));
        let search = Search {
            words: "artificial intelligence".into(),
            news: true,
            since: Some(Since::Week),
            ..Default::default()
        };
        let from = Instant::now();
        for s in web.search(&search).unwrap() {
            println!(
                "{:?} {} {} {} {}",
                from.elapsed(),
                s.date,
                s.title,
                s.url,
                s.text.len()
            );
            assert!(search.fits(&s));
        }
    }

    /// Needs the internet: DuckDuckGo and Wikipedia.
    #[test]
    #[ignore]
    fn searches_without_a_key() {
        let web = Web::new(Vec::new()).logged(|line| println!("{line}"));
        for query in ["electric car range", "history of tea", "tallest building"] {
            let from = Instant::now();
            let found = web.search(&query.into()).unwrap();
            println!("{:?} {} {}", from.elapsed(), found.len(), found[0].url);
            assert!(!found[0].text.is_empty());
        }
    }
}
