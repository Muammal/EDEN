//! What Eden has found on the web, for the island to show while it answers.
//! None of it goes to the language model.

use eden_web::{Source, Web};
use serde::{Serialize, Serializer};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The island has room for this many.
const CARDS: usize = 3;
/// Longest wait for the pictures that the user has asked for.
const PATIENCE: Duration = Duration::from_secs(6);
/// Longest side in pixels, beside a result and by itself.
const SMALL: u32 = 240;
const LARGE: u32 = 640;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    /// What was looked for.
    pub about: String,
    /// The user wants to see something, and the pictures are the answer.
    pub pictures: bool,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Card {
    pub title: String,
    pub url: String,
    pub date: String,
    #[serde(serialize_with = "with_address")]
    pub picture: Option<Jpeg>,
}

pub type Jpeg = Arc<Vec<u8>>;

fn with_address<S: Serializer>(picture: &Option<Jpeg>, to: S) -> Result<S::Ok, S::Error> {
    picture.as_ref().map(|p| as_url(p)).serialize(to)
}

/// An address that contains the picture itself.
pub fn as_url(jpeg: &[u8]) -> String {
    use base64::Engine;
    let text = base64::engine::general_purpose::STANDARD.encode(jpeg);
    format!("data:image/jpeg;base64,{text}")
}

impl Found {
    /// The best results of a search. Their pictures come later, if at all.
    pub fn results(about: &str, sources: &[Source]) -> Self {
        let cards = sources.iter().take(CARDS).map(|s| Card {
            title: s.title.split_whitespace().collect::<Vec<_>>().join(" "),
            url: s.url.clone(),
            date: s.date.clone(),
            picture: None,
        });
        Self {
            about: about.to_owned(),
            pictures: false,
            cards: cards.collect(),
        }
    }

    /// Finds pictures of something and fetches the best ones. Also returns where
    /// they are from and who made them.
    pub fn pictures(web: &Web, of: &str) -> Result<(Self, Vec<Source>), String> {
        let found = web.pictures(of)?;
        let (tx, rx) = channel();
        for (i, picture) in found.iter().enumerate() {
            let (web, file, tx) = (web.clone(), picture.file.clone(), tx.clone());
            std::thread::spawn(move || {
                let _ = tx.send((i, small(web.picture(&file), LARGE)));
            });
        }
        drop(tx);
        let until = Instant::now() + PATIENCE;
        let mut ready = Vec::new();
        // The first ones to arrive, except that the best match gets some time.
        while ready.len() < CARDS || !ready.iter().any(|(i, _)| *i == 0) {
            let left = until.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok((i, Some(jpeg))) => ready.push((i, jpeg)),
                Ok((_, None)) => {}
                Err(_) => break,
            }
        }
        if ready.is_empty() {
            return Err("the pictures could not be fetched".into());
        }
        ready.sort_by_key(|(i, _)| *i);
        ready.truncate(CARDS);
        let sources = ready.iter().map(|(i, _)| Source {
            title: found[*i].title.clone(),
            url: found[*i].page.clone(),
            text: found[*i].credit.clone(),
            ..Default::default()
        });
        let sources: Vec<_> = sources.collect();
        let cards = ready.iter().zip(&sources).map(|((_, jpeg), s)| Card {
            title: s.title.clone(),
            url: s.url.clone(),
            date: String::new(),
            picture: Some(jpeg.clone()),
        });
        let found = Self {
            about: of.to_owned(),
            pictures: true,
            cards: cards.collect(),
        };
        Ok((found, sources))
    }

    /// Adds a picture that has arrived, and says whether there was a place for it.
    pub fn add(&mut self, url: &str, picture: &Jpeg) -> bool {
        let mut open = self.cards.iter_mut();
        let card = open.find(|c| c.url == url && c.picture.is_none());
        card.map(|c| c.picture = Some(picture.clone())).is_some()
    }
}

/// The picture that belongs to a page.
pub fn picture_of(web: &Web, page: &str) -> Option<Jpeg> {
    small(web.picture_in(page), SMALL)
}

fn small(file: Result<Vec<u8>, String>, longest: u32) -> Option<Jpeg> {
    let jpeg = eden_hands::picture::shrink(&file.ok()?, longest).ok()?;
    Some(Arc::new(jpeg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_goes_to_its_own_result_and_only_once() {
        let source = |url: &str| Source {
            title: "One\n two".into(),
            url: url.into(),
            text: String::new(),
            date: "2026-12-31".into(),
        };
        let all = ["https://a.example/", "https://b.example/", "c", "d"].map(source);
        let mut found = Found::results("bikes", &all);
        assert_eq!(found.cards.len(), CARDS);
        assert_eq!(found.cards[0].title, "One two");
        let picture = Arc::new(vec![1, 2, 3]);
        assert!(found.add("https://b.example/", &picture));
        assert!(!found.add("https://b.example/", &picture));
        assert!(!found.add("https://elsewhere.example/", &picture));
        let sent = serde_json::to_value(&found).unwrap();
        assert_eq!(sent["cards"][1]["picture"], "data:image/jpeg;base64,AQID");
        assert!(sent["cards"][0]["picture"].is_null());
    }
}
