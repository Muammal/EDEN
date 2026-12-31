//! Eden's internet access: search, read one page, and the weather.
//!
//! Everything found here goes back to the language model as plain text, cut
//! short, because free plans allow only a few thousand tokens a minute.

mod page;
mod research;

use dom_query::Document;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;
use ureq::http::Uri;

pub use research::Finding;

const TAVILY: &str = "https://api.tavily.com";
const DUCKDUCKGO: &str = "https://html.duckduckgo.com/html/";
const PLACES: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";

const RESULTS: usize = 5;
const SNIPPET_CHARS: usize = 420;
const PAGE_CHARS: usize = 7000;
const PAGE_BYTES: u64 = 3 << 20;

/// Something an answer was based on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub text: String,
}

#[derive(Clone)]
pub struct Web {
    agent: ureq::Agent,
    tavily_key: Option<String>,
}

type Result<T> = std::result::Result<T, String>;

impl Web {
    /// Without a Tavily key, searches go to DuckDuckGo's plain web page.
    pub fn new(tavily_key: Option<String>) -> Self {
        Self {
            agent: agent(),
            tavily_key,
        }
    }

    pub fn search(&self, query: &str) -> Result<Vec<Source>> {
        let results = match &self.tavily_key {
            Some(key) => self
                .tavily(key, query)
                .or_else(|_| self.duckduckgo(query))?,
            None => self.duckduckgo(query)?,
        };
        if results.is_empty() {
            return Err("the search found nothing".into());
        }
        Ok(results)
    }

    fn tavily(&self, key: &str, query: &str) -> Result<Vec<Source>> {
        let body = json!({ "query": query, "max_results": RESULTS });
        let mut response = self
            .agent
            .post(format!("{TAVILY}/search"))
            .header("Authorization", format!("Bearer {key}"))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(offline)?;
        let answer = json_body(&mut response)?;
        let results = answer["results"].as_array().ok_or("unexpected answer")?;
        Ok(results
            .iter()
            .filter_map(|r| {
                source(
                    r["title"].as_str()?,
                    r["url"].as_str()?,
                    r["content"].as_str()?,
                )
            })
            .collect())
    }

    fn duckduckgo(&self, query: &str) -> Result<Vec<Source>> {
        let mut response = self
            .agent
            .get(DUCKDUCKGO)
            .query("q", query)
            .call()
            .map_err(offline)?;
        if response.status() != 200 {
            return Err("the search service is not answering right now".into());
        }
        let html = response.body_mut().read_to_string().map_err(offline)?;
        Ok(duckduckgo_results(&html))
    }

    /// The readable text of a public web page.
    pub fn read(&self, address: &str) -> Result<Source> {
        let (mut page, _) = self.read_all(address)?;
        page.text = shorten(&page.text, PAGE_CHARS);
        Ok(page)
    }

    /// A public web page with all of its text, and the links in it.
    fn read_all(&self, address: &str) -> Result<(Source, Vec<page::Link>)> {
        let mut uri: Uri = address.parse().map_err(|_| "that is not a web address")?;
        for _ in 0..5 {
            check_public(&uri)?;
            let mut response = self.agent.get(uri.clone()).call().map_err(offline)?;
            let status = response.status();
            if status.is_redirection() {
                let to = response
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or("the page leads nowhere")?;
                uri = page::join(&uri, to).ok_or("the page leads nowhere")?;
                continue;
            }
            if !status.is_success() {
                return Err(format!("the page answered with error {}", status.as_u16()));
            }
            let kind = response
                .body()
                .mime_type()
                .unwrap_or("text/html")
                .to_owned();
            if !kind.starts_with("text/") && !kind.contains("html") && !kind.contains("json") {
                return Err(format!("the page is a file of type {kind}, not text"));
            }
            let text = response
                .body_mut()
                .with_config()
                .limit(PAGE_BYTES)
                .lossy_utf8(true)
                .read_to_string()
                .map_err(|_| "the page is too large or broke off")?;
            let url = uri.to_string();
            let (title, text, links) = if kind.contains("html") {
                let (title, readable) = page::readable(&text, &url);
                (title, readable, page::links(&text, &uri))
            } else {
                (url.clone(), text, Vec::new())
            };
            if text.trim().is_empty() {
                return Err("the page has no readable text".into());
            }
            return Ok((Source { title, url, text }, links));
        }
        Err("the page keeps redirecting".into())
    }

    /// Current weather and a three-day forecast.
    pub fn weather(&self, place: &str) -> Result<Source> {
        // The search knows places by name only, not "Berlin, Germany".
        let name = place.split(',').next().unwrap_or(place).trim();
        let mut response = self
            .agent
            .get(PLACES)
            .query("name", name)
            .query("count", "10")
            .call()
            .map_err(offline)?;
        let found = json_body(&mut response)?;
        let places = found["results"].as_array().ok_or("no such place")?;
        let spot = best_place(places, place).ok_or("no such place")?;
        let mut response = self
            .agent
            .get(FORECAST)
            .query("latitude", spot["latitude"].to_string())
            .query("longitude", spot["longitude"].to_string())
            .query(
                "current",
                "temperature_2m,apparent_temperature,weather_code,wind_speed_10m",
            )
            .query(
                "daily",
                "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max",
            )
            .query("timezone", "auto")
            .query("forecast_days", "3")
            .call()
            .map_err(offline)?;
        let data = json_body(&mut response)?;
        let where_ = ["name", "admin1", "country"]
            .iter()
            .filter_map(|k| spot[k].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Ok(Source {
            title: format!("Weather in {where_}"),
            url: "https://open-meteo.com/".into(),
            text: weather_text(&data).ok_or("unexpected answer")?,
        })
    }
}

/// Checks a Tavily key without searching.
pub fn check_tavily_key(key: &str) -> std::result::Result<(), Option<String>> {
    let response = agent()
        .get(format!("{TAVILY}/usage"))
        .header("Authorization", format!("Bearer {key}"))
        .call()
        .map_err(|_| Some("could not be reached".to_owned()))?;
    match response.status().as_u16() {
        200..=299 | 429 => Ok(()),
        401 | 403 => Err(None),
        code => Err(Some(format!("answered with error {code}"))),
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent("Eden/0.1 (personal desktop assistant)")
        .http_status_as_error(false)
        // Redirects are followed by hand, so that each address can be checked.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into()
}

fn offline(_: ureq::Error) -> String {
    "could not be reached".into()
}

fn json_body(response: &mut ureq::http::Response<ureq::Body>) -> Result<Value> {
    if !response.status().is_success() {
        return Err(format!(
            "answered with error {}",
            response.status().as_u16()
        ));
    }
    let text = response.body_mut().read_to_string().map_err(offline)?;
    serde_json::from_str(&text).map_err(|_| "unexpected answer".into())
}

/// Refuses anything that is not on the public internet, such as the router.
fn check_public(uri: &Uri) -> Result<()> {
    let https = match uri.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        _ => return Err("that is not a web address".into()),
    };
    let host = uri.host().ok_or("that is not a web address")?;
    let host = host.trim_matches(['[', ']']);
    let port = uri.port_u16().unwrap_or(if https { 443 } else { 80 });
    let mut addresses = (host, port)
        .to_socket_addrs()
        .map_err(|_| "could not be reached")?
        .peekable();
    if addresses.peek().is_none() || !addresses.all(|a| is_public(a.ip())) {
        return Err("that address is not on the public internet".into());
    }
    Ok(())
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => is_public(v4.into()),
            None => (ip.segments()[0] & 0xe000) == 0x2000,
        },
    }
}

fn duckduckgo_results(html: &str) -> Vec<Source> {
    let document = Document::from(html);
    document
        .select(".result:not(.result--ad)")
        .iter()
        .filter_map(|result| {
            let link = result.select(".result__a");
            let address = page::unwrap_redirect(&link.attr("href")?)?;
            source(
                &link.text(),
                &address,
                &result.select(".result__snippet").text(),
            )
        })
        .take(RESULTS)
        .collect()
}

fn source(title: &str, url: &str, text: &str) -> Option<Source> {
    let web = url.starts_with("https://") || url.starts_with("http://");
    web.then(|| Source {
        title: shorten(title, 160),
        url: url.to_owned(),
        text: shorten(text, SNIPPET_CHARS),
    })
}

/// Tidies blank space and cuts at a word.
fn shorten(text: &str, limit: usize) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    if let Some((cut, _)) = out.char_indices().nth(limit) {
        out.truncate(cut);
        let end = out.rfind(char::is_whitespace).unwrap_or(cut);
        out.truncate(end);
        out.push('…');
    }
    out
}

/// The most populous match, preferring one whose region or country was named.
fn best_place<'a>(places: &'a [Value], asked: &str) -> Option<&'a Value> {
    let asked = asked.to_lowercase();
    let wanted: Vec<&str> = asked.split(',').skip(1).map(str::trim).collect();
    places.iter().max_by_key(|p| {
        let named = wanted.iter().any(|w| {
            !w.is_empty()
                && ["admin1", "country", "country_code"]
                    .iter()
                    .any(|k| p[k].as_str().is_some_and(|v| v.to_lowercase() == *w))
        });
        (named, p["population"].as_u64().unwrap_or(0))
    })
}

fn weather_text(data: &Value) -> Option<String> {
    let now = &data["current"];
    let mut text = format!(
        "Now: {}, {} °C, feels like {} °C, wind {} km/h.",
        sky(now["weather_code"].as_u64()?),
        now["temperature_2m"].as_f64()?.round(),
        now["apparent_temperature"].as_f64()?.round(),
        now["wind_speed_10m"].as_f64()?.round(),
    );
    let days = &data["daily"];
    for i in 0..days["time"].as_array()?.len() {
        let name = ["Today", "Tomorrow"]
            .get(i)
            .copied()
            .or(days["time"][i].as_str())?;
        text += &format!(
            "\n{name}: {}, {} to {} °C, {}% chance of rain or snow.",
            sky(days["weather_code"][i].as_u64()?),
            days["temperature_2m_min"][i].as_f64()?.round(),
            days["temperature_2m_max"][i].as_f64()?.round(),
            days["precipitation_probability_max"][i]
                .as_u64()
                .unwrap_or(0),
        );
    }
    Some(text)
}

/// WMO weather codes in words.
fn sky(code: u64) -> &'static str {
    match code {
        0 => "clear",
        1 => "mostly clear",
        2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61 | 63 | 80 | 81 => "rain",
        65 | 82 => "heavy rain",
        66 | 67 => "freezing rain",
        71 | 73 | 77 | 85 => "snow",
        75 | 86 => "heavy snow",
        95 => "thunderstorms",
        96 | 99 => "thunderstorms with hail",
        _ => "unsettled",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_refused() {
        for a in [
            "http://127.0.0.1/",
            "http://localhost:11434/",
            "http://192.168.1.1/",
            "http://10.0.0.8/",
            "http://169.254.169.254/latest",
            "http://[::1]/",
            "http://[::ffff:192.168.0.1]/",
            "http://[fd00::1]/",
            "file:///c:/windows/win.ini",
            "ftp://example.com/",
        ] {
            assert!(Web::new(None).read(a).is_err(), "{a}");
            assert!(
                a.parse::<Uri>().is_err() || check_public(&a.parse().unwrap()).is_err(),
                "{a}"
            );
        }
        assert!(is_public("93.184.215.14".parse().unwrap()));
        assert!(is_public("2606:4700::1111".parse().unwrap()));
    }

    #[test]
    fn reads_search_results() {
        let html = r#"<div class="result result--ad"><a class="result__a" href="https://ad.example">Ad</a></div>
            <div class="result"><h2><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa%3Fb%3D1&amp;rut=x">A &amp; B</a></h2>
            <a class="result__snippet">Some <b>bold</b>
              text</a></div>"#;
        let expected = Source {
            title: "A & B".into(),
            url: "https://example.com/a?b=1".into(),
            text: "Some bold\ntext".into(),
        };
        assert_eq!(duckduckgo_results(html), [expected]);
    }

    #[test]
    fn shortens_at_a_word() {
        assert_eq!(shorten("one two  three", 9), "one two…");
        assert_eq!(shorten(" a \n\n b ", 9), "a\nb");
        assert_eq!(shorten("äöü äöü", 5), "äöü…");
    }

    #[test]
    fn picks_the_place_that_was_meant() {
        let places = json!([
            { "name": "Paris", "country": "United States", "admin1": "Texas", "population": 24000 },
            { "name": "Paris", "country": "France", "population": 2100000 },
        ]);
        let places = places.as_array().unwrap();
        assert_eq!(best_place(places, "Paris").unwrap()["country"], "France");
        assert_eq!(
            best_place(places, "Paris, Texas").unwrap()["admin1"],
            "Texas"
        );
    }

    /// Uses the real services.
    #[test]
    #[ignore]
    fn live() {
        let web = Web::new(None);
        for s in web.search("Tauri 2 release notes").unwrap() {
            println!("- {} | {}\n    {}", s.title, s.url, s.text);
        }
        println!("{:#?}", web.weather("Paris, France").unwrap());
        for url in [
            "https://en.wikipedia.org/wiki/Tauri_(software_framework)",
            "http://github.com/tauri-apps/tauri",
        ] {
            let page = web.read(url).unwrap();
            println!(
                "{} | {}\n{} chars: {}",
                page.title,
                page.url,
                page.text.len(),
                &page.text[..500]
            );
        }
    }
}
