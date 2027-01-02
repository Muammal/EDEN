//! Pulling the readable part out of a web page.

use dom_query::Document;
use dom_smoothie::{Config, Readability, TextMode};
use ureq::http::Uri;

/// The title and text of a page: the article if there is one, otherwise all of it.
pub fn readable(html: &str, url: &str) -> (String, String, String) {
    let config = Config {
        text_mode: TextMode::Formatted,
        max_elements_to_parse: 60_000,
        ..Default::default()
    };
    let article = Readability::new(html, Some(url), Some(config))
        .and_then(|mut r| r.parse())
        .ok()
        .filter(|a| a.text_content.trim().len() > 200);
    if let Some(a) = article {
        let date = crate::news::day(a.published_time.as_deref().unwrap_or_default());
        return (a.title.to_string(), a.text_content.to_string(), date);
    }
    let document = Document::from(html);
    let title = document.select("title").text().trim().to_owned();
    document
        .select("script, style, noscript, template, svg, nav, footer, header")
        .remove();
    let body = document.select("body").formatted_text().to_string();
    (
        if title.is_empty() {
            url.to_owned()
        } else {
            title
        },
        body,
        String::new(),
    )
}

/// A link in a page, and the words it is under.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub text: String,
    pub url: String,
}

/// The links in the main part of a page, or in all of it if that is not marked.
pub fn links(html: &str, base: &Uri) -> Vec<Link> {
    let document = Document::from(html);
    let mut found = document.select("main a[href], article a[href]");
    if found.length() == 0 {
        found = document.select("body a[href]");
    }
    found
        .iter()
        .filter_map(|link| {
            let to = link.attr("href")?;
            let to = to.split('#').next().filter(|to| !to.is_empty())?;
            // "mailto:" and the like lead nowhere.
            if to.contains(':') && !to.contains("://") {
                return None;
            }
            let text = link.text().split_whitespace().collect::<Vec<_>>().join(" ");
            let url = join(base, to)?.to_string();
            (!text.is_empty()).then_some(Link { text, url })
        })
        .take(400)
        .collect()
}

/// Follows a redirect target, which may be relative.
pub fn join(base: &Uri, to: &str) -> Option<Uri> {
    if to.contains("://") {
        return to.parse().ok();
    }
    let (scheme, authority) = (base.scheme_str()?, base.authority()?);
    if let Some(rest) = to.strip_prefix("//") {
        return format!("{scheme}://{rest}").parse().ok();
    }
    let path = if to.starts_with('/') {
        to.to_owned()
    } else {
        let folder = base.path().rsplit_once('/').map_or("", |(f, _)| f);
        format!("{folder}/{to}")
    };
    format!("{scheme}://{authority}{path}").parse().ok()
}

/// DuckDuckGo links go through `//duckduckgo.com/l/?uddg=<address>`.
pub fn unwrap_redirect(link: &str) -> Option<String> {
    let Some((_, rest)) = link.split_once("uddg=") else {
        return Some(link.to_owned());
    };
    decode(rest.split('&').next()?)
}

pub fn decode(text: &str) -> Option<String> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_every_kind_of_redirect() {
        let base: Uri = "https://a.example/x/y".parse().unwrap();
        for (to, expected) in [
            ("https://b.example/", "https://b.example/"),
            ("//c.example/z", "https://c.example/z"),
            ("/z", "https://a.example/z"),
            ("z?q=1", "https://a.example/x/z?q=1"),
        ] {
            assert_eq!(join(&base, to).unwrap(), expected);
        }
    }

    #[test]
    fn lists_the_links_of_the_main_part() {
        let html = "<nav><a href='/x'>Home</a></nav><main><a href='b?c=1#d'>The  <b>next</b> page</a>\
                    <a href='#top'>Up</a><a href='mailto:a@b.example'>Mail</a><a href='/y'></a></main>";
        let found = links(html, &"https://a.example/x/y".parse().unwrap());
        let expected = Link {
            text: "The next page".into(),
            url: "https://a.example/x/b?c=1".into(),
        };
        assert_eq!(found, [expected]);
    }

    #[test]
    fn falls_back_to_the_whole_page() {
        let html =
            "<title>Hi</title><body><nav>menu</nav><script>x()</script><p>Short page.</p></body>";
        let (title, text, _) = readable(html, "https://a.example/");
        assert_eq!((title.as_str(), text.trim()), ("Hi", "Short page."));
    }
}
