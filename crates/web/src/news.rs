//! News from a feed that anybody may read, and the days on which pages came out.

use crate::page::decode;
use crate::{source, Source};
use dom_query::Document;

pub(crate) const FEED: &str = "https://www.bing.com/news/search";

/// The news in an RSS feed, each with its day.
pub(crate) fn from_feed(feed: &str) -> Vec<Source> {
    let items = feed.split("<item>").skip(1);
    items
        .filter_map(|item| {
            let link = part(item, "link")?;
            // The address of the page itself is inside that of a counter.
            let url = match link.split_once("url=") {
                Some((_, rest)) => decode(rest.split('&').next()?)?,
                None => link,
            };
            let about = part(item, "description").unwrap_or_default();
            let mut news = source(&part(item, "title")?, &url, &about)?;
            news.date = day(&part(item, "pubDate").unwrap_or_default());
            Some(news)
        })
        .collect()
}

/// What is inside a tag, as plain text.
fn part(item: &str, tag: &str) -> Option<String> {
    let (_, rest) = item.split_once(&format!("<{tag}>"))?;
    let (inside, _) = rest.split_once(&format!("</{tag}>"))?;
    let inside = inside.trim_start_matches("<![CDATA[");
    let inside = inside.trim_end_matches("]]>");
    // Once for the feed, and once for the formatting inside of it.
    let plain = |html: &str| Document::from(html).select("body").text().to_string();
    Some(plain(&plain(inside)).trim().to_owned())
}

/// "2026-12-31" from the ways in which pages and services write a day. Anything
/// else, such as "3 days ago", stays as it is.
pub(crate) fn day(text: &str) -> String {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let text = text.trim();
    if day_number(text).is_some() {
        return text[..10].to_owned();
    }
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<String> = words
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let month = |w: &String| MONTHS.iter().position(|m| w.starts_with(m));
    let at = words.iter().position(|w| month(w).is_some());
    let found = at.and_then(|at| {
        let number = |i: usize| words.get(i)?.parse::<u32>().ok();
        let before = at.checked_sub(1).and_then(number);
        // "1 Jan 2027" or "Jan 1, 2027"
        let (day, year) = match before {
            Some(day) => (day, number(at + 1)?),
            None => (number(at + 1)?, number(at + 2)?),
        };
        let fits = (1..=31).contains(&day) && (1990..2100).contains(&year);
        fits.then(|| format!("{year}-{:02}-{day:02}", month(&words[at]).unwrap_or(0) + 1))
    });
    found.unwrap_or_else(|| text.chars().take(24).collect())
}

/// Days since 1970 for a text that begins like "2026-12-31".
pub(crate) fn day_number(date: &str) -> Option<i64> {
    let date = date.get(..10)?;
    let mut parts = date.split('-');
    let mut next = |length: usize| {
        let part = parts.next().filter(|p| p.len() == length)?;
        part.parse::<i64>().ok()
    };
    let (year, month, day) = (next(4)?, next(2)?, next(2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // The year begins in March here, so that a leap day is at its end.
    let year = if month <= 2 { year - 1 } else { year };
    let month = (month + 9) % 12;
    let days = 365 * year + year / 4 - year / 100 + year / 400;
    Some(days + (month * 306 + 5) / 10 + day - 1 - 719_468)
}

/// The reverse, for services that want to know a day.
pub(crate) fn date_of(days: i64) -> String {
    let mut year = 1970 + days / 366;
    let first = |year: i64| day_number(&format!("{year:04}-01-01")).unwrap_or(i64::MAX);
    while first(year + 1) <= days {
        year += 1;
    }
    let month = (1..=12).rev().find_map(|month| {
        let start = day_number(&format!("{year:04}-{month:02}-01"))?;
        (start <= days).then_some((month, days - start + 1))
    });
    let (month, day) = month.unwrap_or((1, 1));
    format!("{year:04}-{month:02}-{day:02}")
}

pub(crate) fn today() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |t| (t.as_secs() / 86_400) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_days() {
        for (text, expected) in [
            ("2026-12-31T08:00:00Z", "2026-12-31"),
            ("Fri, 01 Jan 2027 18:00:00 GMT", "2027-01-01"),
            ("Dec 3, 2026", "2026-12-03"),
            ("3 days ago", "3 days ago"),
            ("", ""),
        ] {
            assert_eq!(day(text), expected);
        }
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2000-03-01"), Some(11_017));
        assert_eq!(day_number("2026-13-01"), None);
        assert_eq!(day_number("yesterday"), None);
        for days in [0, 59, 11_016, 11_017, 20_454, 20_455, 20_820] {
            assert_eq!(day_number(&date_of(days)), Some(days));
        }
    }

    #[test]
    fn reads_a_feed() {
        let feed = r#"<rss><channel><title>x</title><item><title>Cats &amp;amp; dogs</title>
            <link>http://www.bing.com/news/apiclick.aspx?ref=FexRss&amp;aid=&amp;url=https%3a%2f%2fa.example%2fb&amp;c=1</link>
            <description>They &lt;b&gt;get&lt;/b&gt; along.</description>
            <pubDate>Fri, 01 Jan 2027 18:00:00 GMT</pubDate></item>
            <item><title>No address</title></item></channel></rss>"#;
        let found = from_feed(feed);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Cats & dogs");
        assert_eq!(found[0].url, "https://a.example/b");
        assert_eq!(found[0].text, "They get along.");
        assert_eq!(found[0].date, "2027-01-01");
    }
}
