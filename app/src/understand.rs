//! What Eden understands by itself, without a language model: a spoken answer to
//! its question, and short commands. Only whole sentences count, so a command in
//! the middle of a request is left to the model.

use eden_hands::sound::Media;

/// Lower case, without punctuation, Eden's name and "please".
fn plain(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !matches!(*w, "" | "eden" | "hey" | "please"))
        .map(str::to_owned)
        .collect()
}

pub fn means_stop(text: &str) -> bool {
    matches!(
        plain(text).join(" ").as_str(),
        "stop"
            | "stop it"
            | "stop talking"
            | "be quiet"
            | "quiet"
            | "never mind"
            | "nevermind"
            | "cancel"
            | "that's all"
            | "that is all"
            | "shut up"
    )
}

const TENS: [&str; 10] = [
    "zero", "ten", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

/// A number up to 100, in digits or in words, and nothing else.
fn number(words: &[&str]) -> Option<u32> {
    let small = |w: &str| {
        let known = ONES.iter().position(|o| *o == w).map(|n| n as u32);
        known.or_else(|| w.parse().ok())
    };
    let tens = |w: &str| {
        let known = TENS[2..].iter().position(|t| *t == w);
        known.map(|n| (n as u32 + 2) * 10)
    };
    let digit = |n: &u32| (1..10).contains(n);
    match words {
        [one] => small(one)
            .or_else(|| tens(one))
            .or_else(|| (*one == "hundred").then_some(100)),
        // "forty seven", but also "40 7" and "4 7".
        [first, second] => {
            let ones = small(second).filter(digit)?;
            match tens(first).or_else(|| small(first))? {
                n @ 1..10 => Some(n * 10 + ones),
                n @ 20..100 if n % 10 == 0 => Some(n + ones),
                _ => None,
            }
        }
        _ => None,
    }
    .filter(|n| *n <= 100)
}

/// What the user said to a question of Eden's.
#[derive(Debug, PartialEq)]
pub enum Answer {
    /// "Allow", with this number.
    Allow(u32),
    /// Yes, but not in the words that count.
    Incomplete,
    No,
    Other,
}

pub fn answer(text: &str) -> Answer {
    let words = plain(text);
    let words: Vec<_> = words.iter().map(String::as_str).collect();
    if means_stop(text)
        || matches!(
            words.join(" ").as_str(),
            "no" | "nope"
                | "no no"
                | "no thanks"
                | "no thank you"
                | "no don't"
                | "don't"
                | "don't allow"
                | "don't allow it"
                | "don't allow that"
                | "don't do it"
                | "don't do that"
                | "do not allow"
                | "do not allow it"
                | "do not allow that"
        )
    {
        return Answer::No;
    }
    let rest = match words.as_slice() {
        ["yes" | "yeah" | "ok" | "okay" | "sure", rest @ ..] => rest,
        all => all,
    };
    // Eden's own words are "allow and the number 47", which must never count.
    let after = match rest {
        ["allow", "it" | "that" | "number", rest @ ..] | ["allow", rest @ ..] => rest,
        [] if !words.is_empty() => return Answer::Incomplete,
        rest if number(rest).is_some() => return Answer::Incomplete,
        _ => return Answer::Other,
    };
    match number(after) {
        Some(n) => Answer::Allow(n),
        None if after.is_empty() => Answer::Incomplete,
        None => Answer::Other,
    }
}

/// A command that is carried out at once.
#[derive(Clone, Debug, PartialEq)]
pub enum Quick {
    /// Turns the mouse wheel by this much, down if it is below zero.
    Scroll(i32),
    Top,
    Bottom,
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    Minimize,
    Screenshot,
    /// Louder or quieter by this much.
    Louder(i32),
    Volume(i32),
    Mute(bool),
    Media(Media),
    /// Point at the control with this name.
    Show(String),
}

impl Quick {
    /// For the list of what Eden did. Pointing at something changes nothing.
    pub fn what(&self) -> Option<String> {
        Some(match self {
            Self::Scroll(by) if *by > 0 => "Scroll up".into(),
            Self::Scroll(_) => "Scroll down".into(),
            Self::Top => "Go to the top".into(),
            Self::Bottom => "Go to the bottom".into(),
            Self::Back => "Go back".into(),
            Self::Forward => "Go forward".into(),
            Self::ZoomIn => "Zoom in".into(),
            Self::ZoomOut => "Zoom out".into(),
            Self::Minimize => "Minimize a window".into(),
            Self::Screenshot => "Take a screenshot".into(),
            Self::Louder(by) if *by > 0 => "Turn the volume up".into(),
            Self::Louder(_) => "Turn the volume down".into(),
            Self::Volume(level) => format!("Set the volume to {level}"),
            Self::Mute(true) => "Mute the sound".into(),
            Self::Mute(false) => "Unmute the sound".into(),
            Self::Media(Media::PlayPause) => "Press play/pause".into(),
            Self::Media(Media::Next) => "Skip to the next track".into(),
            Self::Media(Media::Previous) => "Go back a track".into(),
            Self::Show(_) => return None,
        })
    }
}

/// One turn of the wheel.
const NOTCH: i32 = 120;

pub fn quick(text: &str) -> Option<Quick> {
    let words = plain(text);
    let mut words: Vec<_> = words.iter().map(String::as_str).collect();
    if let ["can" | "could" | "would" | "will", "you", rest @ ..] = words.as_slice() {
        words = rest.to_vec();
    }
    if let Some(name) = asks_where(&words) {
        return Some(Quick::Show(name));
    }
    let volume = match words.as_slice() {
        ["set" | "turn" | "put", "the", "volume", "to" | "at", rest @ ..]
        | ["set" | "turn" | "put", "volume", "to" | "at", rest @ ..]
        | ["volume", "to" | "at", rest @ ..]
        | ["volume", rest @ ..] => match rest {
            [rest @ .., "percent"] => number(rest),
            rest => number(rest),
        },
        _ => None,
    };
    if let Some(level) = volume {
        return Some(Quick::Volume(level as i32));
    }
    // "Scroll down a bit", "a bit louder"
    let mut size = 5;
    for (how, notches) in [
        (&["a", "little", "bit"][..], 2),
        (&["a", "little"], 2),
        (&["a", "bit"], 2),
        (&["a", "lot"], 12),
        (&["much"], 12),
        (&["further"], 5),
        (&["more"], 5),
        (&["again"], 5),
    ] {
        let short = match () {
            _ if words.ends_with(how) => words.len() - how.len(),
            _ if words.starts_with(how) => {
                words.rotate_left(how.len());
                words.len() - how.len()
            }
            _ => continue,
        };
        words.truncate(short);
        size = notches;
        break;
    }
    let louder = if size < 5 { 5 } else { 10 };
    Some(match words.join(" ").as_str() {
        "scroll" | "scroll down" | "scroll down the page" | "page down" => {
            Quick::Scroll(-size * NOTCH)
        }
        "scroll up" | "scroll up the page" | "page up" => Quick::Scroll(size * NOTCH),
        "scroll to the top" | "scroll all the way up" | "go to the top" | "back to the top" => {
            Quick::Top
        }
        "scroll to the bottom"
        | "scroll all the way down"
        | "scroll to the end"
        | "go to the bottom" => Quick::Bottom,
        "go back" | "go back a page" | "go back one page" | "previous page" => Quick::Back,
        "go forward" | "go forward a page" | "go forward one page" => Quick::Forward,
        "zoom in" => Quick::ZoomIn,
        "zoom out" => Quick::ZoomOut,
        "minimize"
        | "minimise"
        | "minimize this"
        | "minimise this"
        | "minimize the window"
        | "minimise the window"
        | "minimize this window"
        | "minimise this window" => Quick::Minimize,
        "screenshot"
        | "take a screenshot"
        | "take screenshot"
        | "take a screen shot"
        | "make a screenshot"
        | "take a screenshot of the screen" => Quick::Screenshot,
        "louder" | "volume up" | "turn it up" | "turn up the volume" | "turn the volume up" => {
            Quick::Louder(louder)
        }
        "quieter"
        | "volume down"
        | "turn it down"
        | "turn down the volume"
        | "turn the volume down" => Quick::Louder(-louder),
        "mute" | "mute the sound" | "mute the volume" | "mute the computer" => Quick::Mute(true),
        "unmute" | "unmute the sound" | "unmute the volume" | "unmute the computer" => {
            Quick::Mute(false)
        }
        "pause" | "pause the music" | "pause the video" | "pause the song" | "play the music"
        | "resume" | "resume the music" | "resume the video" => Quick::Media(Media::PlayPause),
        "next song" | "next track" | "skip this song" | "skip this track" | "skip the song"
        | "play the next song" => Quick::Media(Media::Next),
        "previous song" | "previous track" | "last song" | "play the previous song" => {
            Quick::Media(Media::Previous)
        }
        _ => return None,
    })
}

/// "Where is the export button?" asks about the screen, while "Where is Paris?"
/// does not, so the kind of thing has to be named.
fn asks_where(words: &[&str]) -> Option<String> {
    let rest = match words {
        ["where", "is" | "are", rest @ ..]
        | ["where's", rest @ ..]
        | ["show", "me", "where", "is", rest @ ..]
        | ["show", "me", "where", rest @ ..]
        | ["show", "me", rest @ ..]
        | ["point", "at" | "to", rest @ ..] => rest,
        _ => return None,
    };
    let rest = match rest {
        [rest @ .., "is"] => rest,
        rest => rest,
    };
    let rest = match rest {
        ["the" | "a" | "an", rest @ ..] => rest,
        rest => rest,
    };
    match rest {
        [name @ .., "button" | "menu" | "tab" | "icon" | "link" | "field" | "checkbox"]
            if (1..=4).contains(&name.len()) =>
        {
            Some(name.join(" "))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allow_with_the_number_is_a_yes() {
        for text in [
            "Allow 47.",
            "allow forty-seven",
            "Allow forty seven, please.",
            "Yes, allow 47!",
            "Hey Eden, allow 47.",
            "Allow 4 7",
            "Allow number 47",
        ] {
            assert_eq!(answer(text), Answer::Allow(47), "{text}");
        }
        for text in [
            "Yes.",
            "Allow",
            "Okay",
            "47",
            "Forty-seven.",
            "Sure, allow it.",
        ] {
            assert_eq!(answer(text), Answer::Incomplete, "{text}");
        }
        for text in ["No.", "No, thanks", "Don’t allow.", "Stop!", "Never mind"] {
            assert_eq!(answer(text), Answer::No, "{text}");
        }
        for text in [
            "",
            // What Eden itself says.
            "Allow and the number 47.",
            "If so, say allow and the number 47.",
            "Say allow 47",
            "Don't allow 47",
            "No, allow 47",
            "They allow 47 people inside",
            "Allow 47 of them",
            "Allow 147",
            "We will allow 47",
        ] {
            assert_eq!(answer(text), Answer::Other, "{text}");
        }
    }

    #[test]
    fn every_number_is_understood_in_words_and_digits() {
        for n in 21..100u32 {
            let (tens, ones) = (TENS[n as usize / 10], ONES[n as usize % 10]);
            let words = if n % 10 == 0 {
                tens.to_owned()
            } else {
                format!("{tens}-{ones}")
            };
            assert_eq!(answer(&format!("Allow {words}")), Answer::Allow(n));
            assert_eq!(answer(&format!("Allow {n}")), Answer::Allow(n));
        }
    }

    #[test]
    fn whole_commands_are_carried_out_at_once() {
        for (text, wanted) in [
            ("Scroll down.", Quick::Scroll(-600)),
            ("Eden, scroll down a bit, please.", Quick::Scroll(-240)),
            ("Could you scroll up a lot?", Quick::Scroll(1440)),
            ("Go to the top", Quick::Top),
            ("Go back.", Quick::Back),
            ("Take a screenshot.", Quick::Screenshot),
            ("Louder!", Quick::Louder(10)),
            ("A bit quieter", Quick::Louder(-5)),
            ("Set the volume to thirty percent.", Quick::Volume(30)),
            ("Volume 30%", Quick::Volume(30)),
            ("Next song", Quick::Media(Media::Next)),
            ("Where is the export button?", Quick::Show("export".into())),
            (
                "Show me where the page layout tab is.",
                Quick::Show("page layout".into()),
            ),
        ] {
            assert_eq!(quick(text), Some(wanted), "{text}");
        }
    }

    #[test]
    fn anything_else_is_left_to_the_model() {
        for text in [
            "",
            "Scroll down and click on the second link",
            "Go back to what you said about Rome",
            "How do I take a screenshot?",
            "Where is Paris?",
            "Where is the button?",
            "Show me the news",
            "Turn the volume to the level from yesterday",
            "Volume 300",
            "A bit",
            "Mute yourself",
            "What does zoom in mean",
        ] {
            assert_eq!(quick(text), None, "{text}");
        }
    }

    #[test]
    fn recognises_stop() {
        for t in [
            "Stop.",
            "Hey Eden, stop!",
            "Never mind.",
            "That's all, please.",
        ] {
            assert!(means_stop(t), "{t}");
        }
        assert!(!means_stop("Stop the music in ten minutes."));
    }
}
