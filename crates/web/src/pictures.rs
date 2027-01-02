//! Pictures from the web: of a thing that the user wants to see, and the one
//! that a page shows when somebody shares it.

use crate::{json_body, offline, page, shorten, Result, Web};
use dom_query::Document;
use serde_json::Value;
use std::io::Read;
use std::time::Duration;
use ureq::http::Uri;

/// Free pictures by many people. Needs no key.
const COMMONS: &str = "https://commons.wikimedia.org/w/api.php";
/// The same from more places, but only ten searches a day without a key.
const OPENVERSE: &str = "https://api.openverse.org/v1/images/";
const COUNT: usize = 6;
const WIDTH: &str = "500";
/// The part of a page that names its picture is near the beginning.
const HEAD_BYTES: u64 = 1 << 20;
const PICTURE_BYTES: u64 = 6 << 20;

/// A picture that was found, not fetched yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub title: String,
    /// The page about it.
    pub page: String,
    pub file: String,
    /// Who made it, and under which licence it may be shown.
    pub credit: String,
}

impl Web {
    pub fn pictures(&self, of: &str) -> Result<Vec<Picture>> {
        let first = self.commons(of).or_else(|_| {
            // Its search is sometimes too busy, though rarely for long.
            std::thread::sleep(Duration::from_millis(700));
            self.commons(of)
        });
        let found = match first {
            Ok(found) if !found.is_empty() => found,
            _ => self.openverse(of)?,
        };
        match found.is_empty() {
            true => Err("no picture of that was found".into()),
            false => Ok(found),
        }
    }

    fn commons(&self, of: &str) -> Result<Vec<Picture>> {
        let mut response = self
            .agent
            .get(COMMONS)
            .query("action", "query")
            .query("format", "json")
            .query("generator", "search")
            .query("gsrnamespace", "6")
            .query("gsrlimit", COUNT.to_string())
            .query("gsrsearch", format!("{of} filetype:bitmap"))
            .query("prop", "imageinfo")
            .query("iiprop", "url|extmetadata")
            .query("iiextmetadatafilter", "LicenseShortName|Artist")
            .query("iiurlwidth", WIDTH)
            .call()
            .map_err(offline)?;
        from_commons(&json_body(&mut response)?)
    }

    fn openverse(&self, of: &str) -> Result<Vec<Picture>> {
        let mut response = self
            .agent
            .get(OPENVERSE)
            .query("q", of)
            .query("page_size", COUNT.to_string())
            .call()
            .map_err(offline)?;
        Ok(from_openverse(&json_body(&mut response)?))
    }

    /// The file itself, exactly as it came.
    pub fn picture(&self, address: &str) -> Result<Vec<u8>> {
        let (_, mut response) = self.fetch(address)?;
        response
            .body_mut()
            .with_config()
            .limit(PICTURE_BYTES)
            .read_to_vec()
            .map_err(|_| "the picture is too large or broke off".into())
    }

    /// The picture that a page names for those who share it.
    pub fn picture_in(&self, address: &str) -> Result<Vec<u8>> {
        let (uri, mut response) = self.fetch(address)?;
        let mut html = Vec::new();
        // Whatever arrived before the connection broke off may be enough.
        let _ = response
            .body_mut()
            .as_reader()
            .take(HEAD_BYTES)
            .read_to_end(&mut html);
        let file = named_picture(&String::from_utf8_lossy(&html), &uri);
        self.picture(&file.ok_or("the page has no picture")?)
    }
}

fn named_picture(html: &str, base: &Uri) -> Option<String> {
    let document = Document::from(html);
    [
        ("meta[property='og:image']", "content"),
        ("meta[property='og:image:url']", "content"),
        ("meta[name='og:image']", "content"),
        ("meta[name='twitter:image']", "content"),
        ("meta[property='twitter:image']", "content"),
        ("link[rel='image_src']", "href"),
    ]
    .iter()
    .find_map(|(place, attribute)| {
        let to = document.select(place).attr(attribute)?;
        let to = to.trim();
        (!to.is_empty()).then(|| page::join(base, to))?
    })
    .map(|uri| uri.to_string())
}

fn from_commons(answer: &Value) -> Result<Vec<Picture>> {
    // It answers with 200 even when something is wrong.
    if answer["error"].is_object() {
        return Err("the search for pictures is too busy".into());
    }
    let mut pages: Vec<&Value> = answer["query"]["pages"]
        .as_object()
        .into_iter()
        .flat_map(|pages| pages.values())
        .collect();
    pages.sort_by_key(|p| p["index"].as_i64().unwrap_or(i64::MAX));
    let pictures = pages.into_iter().filter_map(|p| {
        let info = &p["imageinfo"][0];
        let about = |key: &str| plain(info["extmetadata"][key]["value"].as_str());
        let name = p["title"].as_str()?;
        let name = name.split_once(':').map_or(name, |(_, name)| name);
        let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
        Some(Picture {
            title: shorten(&name.replace('_', " "), 120),
            page: info["descriptionurl"].as_str()?.to_owned(),
            file: info["thumburl"].as_str()?.to_owned(),
            credit: credit(
                &about("Artist"),
                &about("LicenseShortName"),
                "Wikimedia Commons",
            ),
        })
    });
    Ok(pictures.collect())
}

fn from_openverse(answer: &Value) -> Vec<Picture> {
    let results = answer["results"].as_array().into_iter().flatten();
    let pictures = results.filter_map(|p| {
        let text = |key: &str| plain(p[key].as_str());
        Some(Picture {
            title: shorten(&text("title"), 120),
            page: p["foreign_landing_url"].as_str()?.to_owned(),
            file: p["thumbnail"].as_str()?.to_owned(),
            credit: credit(
                &text("creator"),
                &format!("CC {} {}", text("license"), text("license_version")).to_uppercase(),
                &text("source"),
            ),
        })
    });
    pictures.collect()
}

/// Names often come as a piece of a web page.
fn plain(html: Option<&str>) -> String {
    let text = Document::from(html.unwrap_or_default()).text().to_string();
    shorten(&text.replace('\n', " "), 80)
}

fn credit(by: &str, licence: &str, from: &str) -> String {
    let parts = [by, licence, from].map(str::trim);
    let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    format!("Picture: {}", parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_picture_that_a_page_names() {
        let base: Uri = "https://a.example/news/1".parse().unwrap();
        let named = |html: &str| named_picture(html, &base);
        let page = r#"<head><meta name="twitter:image" content="/small.jpg">
            <meta property="og:image" content="https://cdn.example/a.jpg?w=1&amp;h=2"></head>"#;
        assert_eq!(
            named(page).as_deref(),
            Some("https://cdn.example/a.jpg?w=1&h=2")
        );
        let page = r#"<meta property="og:image" content=""><meta name="twitter:image" content="/small.jpg">"#;
        assert_eq!(named(page).as_deref(), Some("https://a.example/small.jpg"));
        assert_eq!(named("<img src='/logo.png'>"), None);
    }

    #[test]
    fn reads_pictures_in_the_order_of_the_search() {
        let picture = |index: i64, name: &str| {
            json!({ "index": index, "title": format!("File:{name}.jpg"), "imageinfo": [{
                "thumburl": "https://thumb.example/x.jpg",
                "descriptionurl": "https://commons.example/x",
                "extmetadata": {
                    "Artist": { "value": "<a href='//x'>Jo\nDoe</a>" },
                    "LicenseShortName": { "value": "CC BY 4.0" },
                },
            }]})
        };
        let answer = json!({ "query": { "pages": {
            "1": picture(2, "Second"), "2": picture(1, "The_first_1.5"),
        }}});
        let found = from_commons(&answer).unwrap();
        assert_eq!(found[0].title, "The first 1.5");
        assert_eq!(found[1].title, "Second");
        assert_eq!(
            found[0].credit,
            "Picture: Jo Doe, CC BY 4.0, Wikimedia Commons"
        );
        assert!(from_commons(&json!({ "error": { "code": "too-busy" } })).is_err());
        assert!(from_commons(&json!({ "batchcomplete": "" }))
            .unwrap()
            .is_empty());
    }

    /// Needs the internet: `cargo test -p eden-web pictures -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn finds_real_pictures() {
        let web = Web::new(Vec::new());
        for p in web.pictures("Eiffel Tower at night").unwrap() {
            println!("{} | {} | {}", p.title, p.credit, p.page);
            println!("   {} bytes", web.picture(&p.file).map_or(0, |f| f.len()));
        }
        for s in web.search(&"heat pump running costs".into()).unwrap() {
            let size = web.picture_in(&s.url).map(|p| p.len());
            println!("{} {size:?}", s.url);
        }
    }
}
