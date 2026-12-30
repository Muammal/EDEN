//! Pulling the readable part out of a web page.

use dom_query::Document;
use dom_smoothie::{Config, Readability, TextMode};
use ureq::http::Uri;

/// The title and text of a page: the article if there is one, otherwise all of it.
pub fn readable(html: &str, url: &str) -> (String, String) {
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
        return (a.title.to_string(), a.text_content.to_string());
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
    )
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

fn decode(text: &str) -> Option<String> {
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
    fn falls_back_to_the_whole_page() {
        let html =
            "<title>Hi</title><body><nav>menu</nav><script>x()</script><p>Short page.</p></body>";
        let (title, text) = readable(html, "https://a.example/");
        assert_eq!((title.as_str(), text.trim()), ("Hi", "Short page."));
    }
}
