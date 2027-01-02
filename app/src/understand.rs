//! What Eden understands by itself, without a language model: a spoken answer to
//! its question, and short commands. Only whole sentences count, so a command in
//! the middle of a request is left to the model.

use crate::plugins;
use eden_hands::sound::Media;

/// Lower case, without punctuation, Eden's name and "please".
fn plain(text: &str) -> Vec<String> {
    // "Hi Eden" and the like only call Eden. "Hi" alone is for Eden to answer.
    let greeting = text
        .to_lowercase()
        .find("eden")
        .filter(|_| calls_eden(text));
    text.to_lowercase()[greeting.unwrap_or_default()..]
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !matches!(*w, "" | "eden" | "hey" | "please"))
        .map(str::to_owned)
        .collect()
}

/// Does this begin with Eden's name, as a new request does?
pub fn calls_eden(text: &str) -> bool {
    let text = text.to_lowercase();
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<_> = words.filter(|w| !w.is_empty()).take(2).collect();
    matches!(
        words.as_slice(),
        ["eden", ..] | ["hey" | "hi" | "hello" | "ok" | "okay", "eden"]
    )
}

/// Does the user want Eden to stop talking and listening? "Stop the music" is
/// about something else.
pub fn means_stop(text: &str) -> bool {
    let words = plain(text);
    let mut words: Vec<_> = words.iter().map(String::as_str).collect();
    let filler = |w: &str| {
        matches!(
            w,
            "ok" | "okay" | "alright" | "well" | "so" | "and" | "no" | "now" | "just" | "thanks"
        )
    };
    while words.len() > 1 && filler(words[0]) {
        words.remove(0);
    }
    while words.len() > 1 && filler(words[words.len() - 1]) {
        words.pop();
    }
    if let ["you", "can" | "may" | "should", rest @ ..] | ["can" | "could", "you", rest @ ..] =
        words.as_slice()
    {
        words = rest.to_vec();
    }
    let own = |w: &&str| {
        matches!(
            *w,
            "it" | "that"
                | "this"
                | "there"
                | "all"
                | "everything"
                | "the"
                | "your"
                | "to"
                | "me"
                | "and"
                | "or"
                | "now"
                | "stop"
                | "listening"
                | "hearing"
                | "talking"
                | "speaking"
                | "answering"
                | "reading"
                | "recording"
                | "recordings"
                | "memo"
                | "memos"
                | "voice"
                | "voices"
                | "audio"
                | "microphone"
                | "mic"
                | "conversation"
        )
    };
    match words.as_slice() {
        ["stop", rest @ ..] => rest.iter().all(own),
        ["end" | "finish", rest @ ..] => {
            rest.iter().all(own)
                && rest
                    .iter()
                    .any(|w| matches!(*w, "conversation" | "recording"))
        }
        ["don't" | "quit", "listen" | "listening" | "talking" | "talk", rest @ ..] => {
            rest.iter().all(own)
        }
        words => matches!(
            words.join(" ").as_str(),
            "be quiet"
                | "quiet"
                | "silence"
                | "never mind"
                | "nevermind"
                | "forget it"
                | "cancel"
                | "that's all"
                | "that is all"
                | "that's it"
                | "that's enough"
                | "that is enough"
                | "enough"
                | "shut up"
                | "go to sleep"
                | "goodbye"
                | "bye"
                | "bye bye"
                | "thanks"
                | "thank you"
                | "thank you that's all"
                | "thank you very much"
                | "thanks a lot"
                | "i'm done"
                | "we're done"
        ),
    }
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
    // "Okay, thanks" ends a conversation, but it is no answer.
    let thanks = words.iter().any(|w| matches!(*w, "thanks" | "thank"));
    if (means_stop(text) && !thanks)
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
    /// Tell the user what the day brings.
    Briefing,
    /// Switches the plugin with this id on or off.
    Plugin(&'static str, bool),
    /// Starts or stops the focus timer.
    Focus(bool),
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
            Self::Focus(true) => "Start a timer".into(),
            Self::Focus(false) => "Stop a timer".into(),
            Self::Plugin(id, on) => format!(
                "Switch {} the plugin {}",
                if *on { "on" } else { "off" },
                plugins::get(id).map_or("", |p| p.name)
            ),
            Self::Show(_) | Self::Briefing => return None,
        })
    }

    /// The plugin that must be on for it, or empty.
    pub fn plugin(&self) -> &'static str {
        match self {
            Self::Louder(_) | Self::Volume(_) | Self::Mute(_) | Self::Media(_) => "sound",
            Self::Show(_) => "screen",
            Self::Focus(_) => "focus",
            _ => "",
        }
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
    if let Some((plugin, on)) = switches(&words) {
        return Some(Quick::Plugin(plugin, on));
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
        "good morning"
        | "briefing"
        | "my briefing"
        | "morning briefing"
        | "daily briefing"
        | "give me my briefing"
        | "give me my morning briefing"
        | "give me the briefing"
        | "what's my day like"
        | "what does my day look like"
        | "how does my day look"
        | "what's on today"
        | "what is on today"
        | "what's up today"
        | "what do i have today"
        | "what's on my calendar today"
        | "what is on my calendar today"
        | "what's in my calendar today" => Quick::Briefing,
        "start a focus timer"
        | "start the focus timer"
        | "start focus timer"
        | "start a focus session"
        | "start a pomodoro"
        | "start a pomodoro timer"
        | "focus timer" => Quick::Focus(true),
        "stop the focus timer"
        | "stop focus timer"
        | "cancel the focus timer"
        | "end the focus timer"
        | "stop the focus session"
        | "end the focus session"
        | "stop the pomodoro" => Quick::Focus(false),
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
        "pause" | "pause the music" | "pause the video" | "pause the song" | "stop the music"
        | "stop the video" | "stop the song" | "stop playing" | "play the music" | "resume"
        | "resume the music" | "resume the video" => Quick::Media(Media::PlayPause),
        "next song" | "next track" | "skip this song" | "skip this track" | "skip the song"
        | "play the next song" => Quick::Media(Media::Next),
        "previous song" | "previous track" | "last song" | "play the previous song" => {
            Quick::Media(Media::Previous)
        }
        _ => return None,
    })
}

/// "Turn off the calendar plugin". The word "plugin" has to be there, because
/// "turn off the sound" means something else.
fn switches(words: &[&str]) -> Option<(&'static str, bool)> {
    let words = words.join(" ").replace("plug in", "plugin");
    let words: Vec<_> = words
        .split(' ')
        .filter(|w| !matches!(*w, "the" | "my" | "your"))
        .collect();
    let (on, rest) = match words.as_slice() {
        ["turn" | "switch", "on", rest @ ..] | ["enable" | "activate", rest @ ..] => (true, rest),
        ["turn" | "switch", "off", rest @ ..] | ["disable" | "deactivate", rest @ ..] => {
            (false, rest)
        }
        ["turn" | "switch", rest @ .., "on"] => (true, rest),
        ["turn" | "switch", rest @ .., "off"] => (false, rest),
        _ => return None,
    };
    let name = match rest {
        [name @ .., "plugin" | "plugins"] | ["plugin", name @ ..] => name.join(" "),
        _ => return None,
    };
    Some((plugins::named(&name)?.id, on))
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

/// How the user wants Eden to go about an answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Auto,
    /// Search the web, whatever Eden may know.
    Browse,
    /// Several searches and pages, compared with each other.
    Research,
    /// Work it out in steps.
    Think,
    /// Show the steps to the user before anything is changed.
    Plan,
}

impl Mode {
    /// The user has said that this may take a while.
    pub fn thorough(self) -> bool {
        matches!(self, Self::Research | Self::Think | Self::Plan)
    }
}

/// "Do some deep research on heat pumps", "Think hard: ..."
pub fn mode(text: &str) -> Mode {
    let words = format!(" {} ", plain(text).join(" "));
    let has = |all: &[&str]| all.iter().any(|w| words.contains(&format!(" {w} ")));
    if has(&[
        "deep research",
        "do research",
        "do some research",
        "do a research",
        "research this",
        "research thoroughly",
    ]) || words.starts_with(" research ")
    {
        Mode::Research
    } else if has(&[
        "think hard",
        "think carefully",
        "think deeply",
        "think step by step",
        "think it through",
        "think this through",
        "step by step thinking",
    ]) {
        Mode::Think
    } else {
        Mode::Auto
    }
}

/// Do these words themselves ask Eden to look at the window in front?
pub fn asks_to_look(text: &str) -> bool {
    let words = format!(" {} ", plain(text).join(" "));
    [
        "screen",
        "this window",
        "the window",
        "looking at",
        "look at this",
        "look at my",
        "see this",
        "this page",
        "this error",
        "this picture",
        "this image",
        "this chart",
        "what is this",
        "what's this",
    ]
    .iter()
    .any(|w| words.contains(&format!(" {w} ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_how_thorough_to_be() {
        for (text, expected) in [
            ("Do some deep research on heat pumps.", Mode::Research),
            ("Hey Eden, research electric bikes.", Mode::Research),
            ("Think hard: is this proof right?", Mode::Think),
            ("Think it through step by step.", Mode::Think),
            ("What do you think?", Mode::Auto),
            ("Who paid for the research on this?", Mode::Auto),
        ] {
            assert_eq!(mode(text), expected, "{text}");
        }
    }

    #[test]
    fn knows_when_it_is_asked_to_look() {
        for text in [
            "What's on my screen?",
            "Look at this, please.",
            "What does this error mean?",
        ] {
            assert!(asks_to_look(text), "{text}");
        }
        for text in ["What's the weather?", "Is there a screening tomorrow?"] {
            assert!(!asks_to_look(text), "{text}");
        }
    }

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
    fn switches_plugins_only_if_they_are_called_that() {
        for (text, expected) in [
            ("Turn off the calendar plugin.", Some(("calendar", false))),
            (
                "Hello Eden, switch the web search plug-in on.",
                Some(("web", true)),
            ),
            ("Enable the currency plugin", Some(("money", true))),
            ("Disable plugin notes", Some(("notes", false))),
            ("Turn off the sound", None),
            ("Turn off the light plugin", None),
            ("What is a plugin?", None),
        ] {
            let expected = expected.map(|(id, on)| Quick::Plugin(id, on));
            assert_eq!(quick(text), expected, "{text}");
        }
        assert_eq!(quick("Start a focus timer."), Some(Quick::Focus(true)));
        assert_eq!(
            quick("Stop the music."),
            Some(Quick::Media(Media::PlayPause))
        );
    }

    #[test]
    fn recognises_stop() {
        for t in [
            "Stop.",
            "Hey Eden, stop!",
            "Hi Eden, stop!",
            "Never mind.",
            "That's all, please.",
            "Stop listening.",
            "Stop listening to me, please.",
            "Okay Eden, stop the voice now.",
            "Stop memos and voice.",
            "Stop the memo.",
            "You can stop listening.",
            "Don't listen.",
            "End the conversation.",
            "No, that's enough.",
            "Okay, thanks.",
            "Goodbye, Eden.",
        ] {
            assert!(means_stop(t), "{t}");
        }
        for t in [
            "Stop the music in ten minutes.",
            "Stop the timer.",
            "Thanks, and what about tomorrow?",
            "End the call.",
            "How do I stop smoking?",
            "Now",
        ] {
            assert!(!means_stop(t), "{t}");
        }
        assert_eq!(answer("Okay, thanks."), Answer::Other);
        assert_eq!(answer("No, thanks."), Answer::No);
        assert_eq!(answer("Stop listening."), Answer::No);
    }
}
