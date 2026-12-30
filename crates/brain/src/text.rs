//! Turns a streamed reply into short pieces that sound right when read aloud.

/// The first piece may end at a comma once it is this long, so speech starts early.
const FIRST_MIN: usize = 18;
/// Generating a piece takes about a third as long as hearing it. One that is much
/// longer than the piece before it would come too late, so it may end at a comma.
const GROWTH: usize = 2;
const LONG: usize = 90;
const MIN: usize = 25;
/// A piece this long is cut at the next space even without punctuation.
const MAX: usize = 260;

#[derive(Default)]
pub struct Pieces {
    buffer: String,
    /// Letters in the last piece, 0 before the first.
    last: usize,
    /// Inside a block of program code, which is not worth hearing.
    code: bool,
}

impl Pieces {
    /// Adds streamed text and returns every piece that is now complete.
    pub fn push(&mut self, text: &str) -> Vec<String> {
        self.buffer.push_str(text);
        let mut done = Vec::new();
        while let Some(end) = self.cut() {
            let rest = self.buffer.split_off(end);
            let raw = std::mem::replace(&mut self.buffer, rest);
            let piece = self.speakable(&raw);
            if !piece.is_empty() {
                self.last = piece.chars().count();
                done.push(piece);
            }
        }
        done
    }

    /// Whatever is left once the reply is complete.
    pub fn finish(&mut self) -> Option<String> {
        let raw = std::mem::take(&mut self.buffer);
        let piece = self.speakable(&raw);
        (!piece.is_empty()).then_some(piece)
    }

    fn speakable(&mut self, raw: &str) -> String {
        if raw.trim_start().starts_with("```") {
            self.code = !self.code;
            return String::new();
        }
        if self.code {
            return String::new();
        }
        clean(raw)
    }

    /// Where the first complete piece ends. Punctuation only counts once the
    /// character after it has arrived, so that "3.5" and "e.g." stay whole.
    fn cut(&self) -> Option<usize> {
        let mut chars = self.buffer.char_indices().peekable();
        let mut length = 0;
        let started = self.last > 0;
        // From this length on, a comma ends the piece.
        let clause_min = match self.last {
            0 => FIRST_MIN,
            last if last < LONG => (last * GROWTH).max(MIN),
            _ => MAX,
        };
        while let Some((at, c)) = chars.next() {
            length += 1;
            let after = at + c.len_utf8();
            let &(_, next) = chars.peek()?;
            if c == '\n' && !self.buffer[..at].trim().is_empty() {
                return Some(after);
            }
            if !next.is_whitespace() {
                continue;
            }
            let sentence = matches!(c, '.' | '!' | '?' | '…')
                && length >= if started { MIN } else { 2 }
                && !(c == '.' && abbreviation(&self.buffer[..at]));
            let clause = length >= clause_min && matches!(c, ',' | ';' | ':' | '—');
            if sentence || clause || length >= MAX {
                return Some(after);
            }
        }
        None
    }
}

/// Is the full stop after `before` part of a word like "Dr." or "3."?
fn abbreviation(before: &str) -> bool {
    let word = before.rsplit(char::is_whitespace).next().unwrap_or("");
    let word = word.trim_start_matches(['(', '"', '\'']);
    let listed = [
        "mr", "mrs", "ms", "dr", "prof", "st", "vs", "etc", "approx", "no", "e.g", "i.e",
    ];
    listed.contains(&word.to_lowercase().as_str())
        || (word.chars().count() == 1 && word != "I")
        || (word.len() <= 2 && !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()))
}

/// Removes formatting that should not be read out.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' | '`' | '#' | '|' | '[' => {}
            '_' if out.ends_with([' ', '\n']) || out.is_empty() => {}
            // The address of a [link](address).
            ']' if chars.peek() == Some(&'(') => {
                for c in chars.by_ref() {
                    if c == ')' {
                        break;
                    }
                }
            }
            ']' => {}
            '【' => {
                out.truncate(out.trim_end().len());
                for c in chars.by_ref() {
                    if c == '】' {
                        break;
                    }
                }
            }
            '’' => out.push('\''),
            '\n' | '\r' | '\t' | '\u{a0}' | '\u{202f}' => out.push(' '),
            '\u{2011}' => out.push('-'),
            c if is_picture(c) => {}
            c => out.push(c),
        }
    }
    let joined = out
        .split_whitespace()
        .filter(|w| !w.contains("://"))
        .collect::<Vec<_>>()
        .join(" ");
    let spoken = joined.trim_start_matches(['-', '•', '–']).trim();
    if spoken.chars().any(char::is_alphanumeric) {
        spoken.to_owned()
    } else {
        String::new()
    }
}

fn is_picture(c: char) -> bool {
    matches!(u32::from(c), 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(text: &str) -> Vec<String> {
        let mut pieces = Pieces::default();
        let mut out = Vec::new();
        for c in text.chars() {
            out.extend(pieces.push(&c.to_string()));
        }
        out.extend(pieces.finish());
        out
    }

    #[test]
    fn starts_early_then_speaks_whole_sentences() {
        assert_eq!(
            stream("Sure, it looks dry today, with some cloud. Tomorrow is warmer, and mostly sunny. Enjoy!"),
            ["Sure, it looks dry today,", "with some cloud. Tomorrow is warmer, and mostly sunny.", "Enjoy!"]
        );
    }

    #[test]
    fn a_long_sentence_after_a_short_one_ends_at_a_comma() {
        assert_eq!(
            stream("Hi, I'm Eden. This is how I sound when I tell you about the weather, remind you of something, or say good morning."),
            ["Hi, I'm Eden.", "This is how I sound when I tell you about the weather,", "remind you of something, or say good morning."]
        );
    }

    #[test]
    fn keeps_numbers_and_titles_whole() {
        assert_eq!(
            stream("Dr. Lee paid 3.5 euros."),
            ["Dr. Lee paid 3.5 euros."]
        );
        assert_eq!(stream("It was I. Really."), ["It was I.", "Really."]);
    }

    #[test]
    fn drops_formatting() {
        assert_eq!(
            clean("**Bold** and `code` 🙂 [site](https://x.y/z) ok"),
            "Bold and code site ok"
        );
        assert_eq!(clean("- first\n"), "first");
        assert_eq!(clean("It rains 【1†L2-L4】."), "It rains.");
        assert_eq!(clean(" ** "), "");
        assert_eq!(clean("a snake_case name"), "a snake_case name");
    }

    #[test]
    fn list_lines_are_separate() {
        assert_eq!(
            stream("Two things:\n- milk\n- eggs"),
            ["Two things:", "milk", "eggs"]
        );
    }

    #[test]
    fn code_is_not_read_out() {
        assert_eq!(
            stream("Like this:\n```rust\nfn main() { a(); }\n\nlet b = 1;\n```\nThat is all."),
            ["Like this:", "That is all."]
        );
    }

    #[test]
    fn endless_text_is_cut() {
        let long = "word ".repeat(120);
        assert!(stream(&long).iter().all(|p| p.len() <= MAX + 8));
    }
}
