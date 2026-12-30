//! Kokoro 1.0 has its own way of writing sounds. espeak writes "day" as "deɪ",
//! Kokoro as "dA", and it slurs what is written the other way.

/// Longer spellings come before the shorter ones they contain.
const BOTH: [(&str, &str); 14] = [
    ("aɪ", "I"),
    ("aʊ", "W"),
    ("eɪ", "A"),
    ("ɔɪ", "Y"),
    ("dʒ", "ʤ"),
    ("tʃ", "ʧ"),
    ("ɚ", "əɹ"),
    ("ɐ", "ə"),
    ("ʔn\u{329}", "ʔn"),
    ("n\u{329}", "ᵊn"),
    ("l\u{329}", "ᵊl"),
    ("\u{329}", ""),
    ("\u{303}", ""),
    ("r", "ɹ"),
];
const BRITISH: [(&str, &str); 3] = [("əʊ", "Q"), ("eə", "ɛː"), ("iə", "ɪə")];
const AMERICAN: [(&str, &str); 7] = [
    ("oʊ", "O"),
    ("ɜːɹ", "ɜɹ"),
    ("ɜː", "ɜɹ"),
    ("ɪə", "iə"),
    ("o", "ɔ"),
    ("ː", ""),
    ("ɹɹ", "ɹ"),
];
const VOWELS: &str = "aeiouæɑɒɔəɛɜɪʊʌᵻAIOQWYˈˌ";

/// Turns espeak's sounds into Kokoro's.
pub fn for_kokoro(sounds: &str, british: bool) -> String {
    let accent: &[(&str, &str)] = if british { &BRITISH } else { &AMERICAN };
    let text = BOTH
        .iter()
        .chain(accent)
        .fold(sounds.to_owned(), |text, (from, to)| text.replace(from, to));
    // The end of "little" and "people" has hardly any vowel.
    let chars: Vec<char> = text.chars().collect();
    let vowel = |c: Option<&char>| c.is_some_and(|c| VOWELS.contains(*c));
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let short = c == 'ə'
            && chars.get(i + 1) == Some(&'l')
            && !vowel(chars.get(i + 2))
            && i > 0
            && chars[i - 1].is_alphabetic()
            && !vowel(chars.get(i - 1));
        out.push(if short { 'ᵊ' } else { c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::for_kokoro;

    /// The right-hand sides are from the dictionaries that come with the model.
    #[test]
    fn sounds_are_written_as_in_the_models_dictionary() {
        for (espeak, american) in [
            ("dˈeɪ", "dˈA"),
            ("həlˈoʊ", "həlˈO"),
            ("wˈɛðɚ", "wˈɛðəɹ"),
            ("lˈɪɾəl", "lˈɪɾᵊl"),
            ("wˈɜːld", "wˈɜɹld"),
            ("tʃˈɜːtʃ", "ʧˈɜɹʧ"),
            ("bˈʌʔn\u{329}", "bˈʌʔn"),
            ("pˈɑːɹɾi", "pˈɑɹɾi"),
            ("ɐlˈoʊn", "əlˈOn"),
        ] {
            assert_eq!(for_kokoro(espeak, false), american);
        }
        for (espeak, british) in [
            ("həlˈəʊ", "həlˈQ"),
            ("ðˈeə", "ðˈɛː"),
            ("jˈiə", "jˈɪə"),
            ("wˈɔːtə", "wˈɔːtə"),
            ("dʒˈʌdʒ", "ʤˈʌʤ"),
        ] {
            assert_eq!(for_kokoro(espeak, true), british);
        }
    }
}
