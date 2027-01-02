//! Several searches and pages for one question. All of the reading and picking
//! happens on this computer, so it costs the language model a single request,
//! and gives it only the passages that matter.

use crate::page::Link;
use crate::{shorten, Result, Source, Web};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const QUERIES: usize = 3;
/// Pages that are read straight from the search results, and links followed from there.
const PAGES: usize = 5;
const FOLLOW: usize = 2;
/// Slower pages are left out.
const WAVE: Duration = Duration::from_secs(9);
/// The same for a quick search, which only needs a few lines of each.
const GLANCE: Duration = Duration::from_secs(5);
const GLANCE_CHARS: usize = 3000;
/// How many pages are looked into that already came with an excerpt, and how
/// long the answer waits for them.
const LOOK_INTO: usize = 3;
const GLANCE_MORE: Duration = Duration::from_millis(3500);
/// For all pages together. Free plans allow only a few thousand tokens a minute.
const CHARS: usize = 7000;
/// A passage is about this long.
const PASSAGE: usize = 450;

/// What is going on, for the user to see.
#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    Searching(String),
    /// The best results, before their pages have been read.
    Found(Vec<Source>),
    Reading(String),
}

impl Web {
    /// Searches, reads the best pages side by side, follows the links in them
    /// that fit the question, and returns the passages that fit it.
    pub fn research(
        &self,
        queries: &[String],
        on: &mut dyn FnMut(Finding),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Source>> {
        let mut lists = Vec::new();
        let mut problem = "there is nothing to search for".to_owned();
        for query in queries.iter().take(QUERIES) {
            if cancelled() {
                return Err("the user stopped this".into());
            }
            on(Finding::Searching(query.clone()));
            match self.find(&query.as_str().into()) {
                Ok(found) => lists.push(found),
                Err(why) => problem = why,
            }
        }
        if lists.is_empty() {
            return Err(problem);
        }
        let found = mix(lists, true);
        on(Finding::Found(found.clone()));
        let wanted = terms(&queries.join(" "));
        let first: Vec<_> = found.iter().take(PAGES).map(|s| s.url.clone()).collect();
        let mut pages = self.read_together(&first, WAVE, on, cancelled);

        let links = pages.iter().flat_map(|(_, links)| links);
        let next = worth_following(links, &wanted, &found);
        pages.extend(self.read_together(&next, WAVE, on, cancelled));

        let read: Vec<Source> = pages.into_iter().map(|(page, _)| page).collect();
        let mut result = passages(&read, &wanted, CHARS);
        // The excerpts of pages that could not be read are better than nothing.
        for s in found {
            if result.len() >= PAGES {
                break;
            }
            if !s.text.is_empty() && !result.iter().any(|r| r.url == s.url) {
                result.push(s);
            }
        }
        if result.is_empty() {
            return Err("none of the pages could be read".into());
        }
        Ok(result)
    }

    /// Looks into the first pages for what they say about the question. Services
    /// send a few lines at most, and some only name the pages.
    pub(crate) fn with_excerpts(&self, query: &str, found: Vec<Source>) -> Vec<Source> {
        let blank = found.iter().all(|s| s.text.is_empty());
        let (count, time) = match blank {
            true => (PAGES, GLANCE),
            false => (LOOK_INTO, GLANCE_MORE),
        };
        let urls: Vec<_> = found.iter().take(count).map(|s| s.url.clone()).collect();
        let pages = self.read_together(&urls, time, &mut |_| {}, &|| false);
        let pages: Vec<Source> = pages.into_iter().map(|(page, _)| page).collect();
        let read = passages(&pages, &terms(query), GLANCE_CHARS);
        // Without excerpts, pages that could be read come first.
        let (mut known, mut rest) = (Vec::new(), Vec::new());
        for s in found {
            match read.iter().find(|r| r.url == s.url) {
                Some(page) => known.push(Source {
                    text: with_more(&s.text, &page.text),
                    date: match s.date.is_empty() {
                        true => page.date.clone(),
                        false => s.date,
                    },
                    ..s
                }),
                None if blank => rest.push(s),
                None => known.push(s),
            }
        }
        known.extend(rest);
        known
    }

    fn read_together(
        &self,
        urls: &[String],
        time: Duration,
        on: &mut dyn FnMut(Finding),
        cancelled: &dyn Fn() -> bool,
    ) -> Vec<(Source, Vec<Link>)> {
        let (tx, rx) = channel();
        for (i, url) in urls.iter().enumerate() {
            on(Finding::Reading(url.clone()));
            let (web, url, tx) = (self.clone(), url.clone(), tx.clone());
            std::thread::spawn(move || drop(tx.send((i, web.read_all(&url)))));
        }
        drop(tx);
        let until = Instant::now() + time;
        let mut pages = Vec::new();
        while pages.len() < urls.len() && !cancelled() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            use std::sync::mpsc::RecvTimeoutError::{Disconnected, Timeout};
            match rx.recv_timeout(left.min(Duration::from_millis(250))) {
                Ok((i, Ok((page, links)))) => {
                    // Under the address it was asked for, even if it has moved.
                    let url = urls[i].clone();
                    pages.push((i, (Source { url, ..page }, links)));
                }
                Ok(_) | Err(Timeout) => {}
                Err(Disconnected) => break,
            }
        }
        // In the order of the search, whichever was fastest.
        pages.sort_by_key(|(i, _)| *i);
        pages.into_iter().map(|(_, page)| page).collect()
    }
}

/// The excerpt of the search, unless the passages from the page contain it.
fn with_more(excerpt: &str, passages: &str) -> String {
    let start: String = excerpt.chars().take(40).collect();
    match start.is_empty() || passages.contains(&start) {
        true => passages.to_owned(),
        false => format!("{excerpt}\n[…]\n{passages}"),
    }
}

/// The best of every list first, no page twice, and at most two of one site if
/// the results should be `varied`.
pub(crate) fn mix(lists: Vec<Vec<Source>>, varied: bool) -> Vec<Source> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or_default();
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let (mut mixed, mut sites) = (Vec::<Source>::new(), HashMap::<String, usize>::new());
    for _ in 0..longest {
        for source in lists.iter_mut().filter_map(Iterator::next) {
            let count = sites.entry(site(&source.url).to_owned()).or_default();
            let known = mixed
                .iter()
                .any(|m| m.url.trim_end_matches('/') == source.url.trim_end_matches('/'));
            if !known && (!varied || *count < 2) {
                *count += 1;
                mixed.push(source);
            }
        }
    }
    mixed
}

/// The name of the site that an address belongs to.
pub fn site(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host)
}

/// Words that say nothing about the subject.
const EMPTY: [&str; 48] = [
    "the", "and", "for", "with", "from", "that", "this", "what", "which", "who", "how", "why",
    "when", "where", "are", "was", "were", "has", "have", "had", "does", "did", "can", "will",
    "would", "should", "its", "his", "her", "their", "our", "your", "you", "not", "but", "than",
    "then", "into", "about", "between", "over", "more", "most", "also", "any", "all", "best", "vs",
];

fn terms(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1 && !EMPTY.contains(w))
        .map(stem)
        .collect()
}

/// "Prices" and "price" should count as the same word.
fn stem(word: &str) -> String {
    match word.strip_suffix('s') {
        Some(short) if short.chars().count() > 3 && !short.ends_with('s') => short.to_owned(),
        _ => word.to_owned(),
    }
}

/// Links are picked here by their words, never by the language model, so a page
/// cannot use one to carry parts of the conversation away.
fn worth_following<'a>(
    links: impl Iterator<Item = &'a Link>,
    wanted: &HashSet<String>,
    known: &[Source],
) -> Vec<String> {
    let enough = (wanted.len() / 3).max(2);
    let mut scored: Vec<(usize, &Link)> = links
        .filter(|l| !known.iter().any(|k| k.url == l.url))
        .map(|l| (terms(&l.text).intersection(wanted).count(), l))
        .filter(|(score, _)| *score >= enough)
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    let mut picked: Vec<String> = Vec::new();
    for (_, link) in scored {
        if picked.len() < FOLLOW && !picked.contains(&link.url) {
            picked.push(link.url.clone());
        }
    }
    picked
}

/// Pieces of a text that are long enough to make sense alone.
fn split(text: &str) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    for line in shorten(text, usize::MAX).lines() {
        match pieces.last_mut() {
            Some(last) if last.len() + line.len() < PASSAGE => {
                last.push('\n');
                last.push_str(line);
            }
            _ => pieces.push(line.chars().take(2 * PASSAGE).collect()),
        }
    }
    pieces
}

/// The passages of every page that have the most to do with the question. Words
/// that are everywhere count for little.
fn passages(pages: &[Source], wanted: &HashSet<String>, limit: usize) -> Vec<Source> {
    let split: Vec<Vec<(String, HashSet<String>)>> = pages
        .iter()
        .map(|p| {
            let pieces = split(&p.text).into_iter();
            pieces
                .map(|text| {
                    let has = terms(&text).intersection(wanted).cloned().collect();
                    (text, has)
                })
                .collect()
        })
        .collect();
    let all = split.iter().map(Vec::len).sum::<usize>().max(1) as f32;
    let weight = |word: &String| {
        let with = split.iter().flatten().filter(|(_, has)| has.contains(word));
        (1.0 + all / with.count().max(1) as f32).ln()
    };
    let weights: HashMap<&String, f32> = wanted.iter().map(|w| (w, weight(w))).collect();
    let share = limit / pages.len().max(1);
    pages
        .iter()
        .zip(&split)
        .filter_map(|(page, pieces)| {
            let mut order: Vec<(usize, f32)> = pieces
                .iter()
                .enumerate()
                .map(|(i, (_, has))| (i, has.iter().map(|w| weights[w]).sum()))
                .filter(|(_, score)| *score > 0.0)
                .collect();
            order.sort_by(|a, b| b.1.total_cmp(&a.1));
            let (mut picked, mut used) = (Vec::new(), 0);
            for (i, _) in order {
                let length = pieces[i].0.chars().count();
                if used == 0 || used + length <= share {
                    used += length;
                    picked.push(i);
                }
            }
            picked.sort_unstable();
            let text: Vec<_> = picked.iter().map(|i| pieces[*i].0.as_str()).collect();
            (!text.is_empty()).then(|| Source {
                text: shorten(&text.join("\n[…]\n"), share.max(PASSAGE)),
                ..page.clone()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, text: &str) -> Source {
        Source {
            title: "T".into(),
            url: url.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn mixes_searches_without_repeating_pages_or_sites() {
        let a = [
            "https://a.example/1",
            "https://a.example/2",
            "https://a.example/3",
        ];
        let b = [
            "https://a.example/1/",
            "https://www.b.example/",
            "https://c.example/",
        ];
        let list = |urls: [&str; 3]| urls.iter().map(|u| page(u, "")).collect();
        let mixed = mix(vec![list(a), list(b)], true);
        let urls: Vec<_> = mixed.iter().map(|s| s.url.as_str()).collect();
        assert_eq!(urls, [a[0], a[1], b[1], b[2]]);
        // Who asks for one site wants all of it.
        assert_eq!(mix(vec![list(a), list(b)], false).len(), 5);
    }

    #[test]
    fn puts_an_excerpt_and_passages_together() {
        assert_eq!(with_more("", "Long text."), "Long text.");
        assert_eq!(with_more("Long", "Long text."), "Long text.");
        assert_eq!(with_more("Short", "Long text."), "Short\n[…]\nLong text.");
    }

    #[test]
    fn keeps_the_passages_about_the_question() {
        let filler = "Cookies help us. ".repeat(40);
        let text = format!("{filler}\nThe battery of the Falcon lasts 19 hours.\n{filler}");
        let wanted = terms("Falcon laptop battery hours");
        let found = passages(&[page("https://a.example/", &text)], &wanted, 600);
        assert!(found[0].text.contains("19 hours"));
        assert!(found[0].text.chars().count() <= 601);
        assert!(passages(&[page("https://a.example/", &filler)], &wanted, 600).is_empty());
    }

    #[test]
    fn follows_only_links_that_fit() {
        let link = |text: &str, url: &str| Link {
            text: text.into(),
            url: url.into(),
        };
        let links = [
            link("Falcon battery test", "https://a.example/battery"),
            link("Falcon", "https://a.example/falcon"),
            link("Battery test of the Falcon", "https://a.example/known"),
            link("Falcon battery test", "https://a.example/battery"),
        ];
        let known = [page("https://a.example/known", "")];
        let picked = worth_following(links.iter(), &terms("Falcon battery tests"), &known);
        assert_eq!(picked, ["https://a.example/battery"]);
    }

    /// Needs the internet: `cargo test -p eden-web -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn researches_the_real_web() {
        let queries = [
            "Rust programming language first stable release year",
            "history of Rust language Mozilla",
        ];
        let queries = queries.map(str::to_owned);
        let started = Instant::now();
        let found = Web::new(Vec::new())
            .research(&queries, &mut |f| println!("{f:?}"), &|| false)
            .unwrap();
        for s in &found {
            println!("--- {} {} {}", s.title, s.url, s.text.chars().count());
        }
        println!("{:.1} s", started.elapsed().as_secs_f32());
        assert!(found.iter().any(|s| s.text.contains("2015")));
    }
}
