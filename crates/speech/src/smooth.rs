//! Kokoro sometimes leaves a short silence between two words that a person would
//! run together. This shortens it, and leaves the pauses at commas alone.

/// Silence shorter than this is part of sounds such as "t" and "k".
const NATURAL: f32 = 0.04;
/// The longest pause within one piece.
const PAUSE: f32 = 0.25;
/// Compared with the loud parts. Soft sounds such as "f" are louder than this.
const QUIET: f32 = 0.025;
const FRAME: f32 = 0.005;
/// How far a pause may be from where the text has it, as a part of the whole.
const NEAR: f32 = 0.1;

/// `pauses` are the places of commas and the like, from `pauses` below.
pub fn smooth(audio: Vec<f32>, rate: u32, pauses: &[f32]) -> Vec<f32> {
    let frame = (rate as f32 * FRAME) as usize;
    let level: Vec<f32> = audio
        .chunks(frame)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let mut sorted = level.clone();
    sorted.sort_by(f32::total_cmp);
    let Some(loud) = sorted.get(sorted.len() * 3 / 4) else {
        return audio;
    };
    let quiet = |i: usize| level[i] < loud * QUIET;

    // Silences as frames from..to, without those at both ends.
    let mut gaps = Vec::new();
    let mut from = None;
    for i in 0..level.len() {
        match (quiet(i), from) {
            (true, None) => from = Some(i),
            (false, Some(start)) => {
                if start > 0 {
                    gaps.push((start, i));
                }
                from = None;
            }
            _ => {}
        }
    }
    // The pause for a comma is the longest silence near its place in the text.
    let start = (0..level.len()).find(|i| !quiet(*i)).unwrap_or(0);
    let end = (0..level.len()).rev().find(|i| !quiet(*i)).unwrap_or(start);
    let mut is_pause = vec![false; gaps.len()];
    for place in pauses {
        let place = start as f32 + place * (end - start) as f32;
        let near = (end - start) as f32 * NEAR;
        let longest = (0..gaps.len())
            .filter(|i| !is_pause[*i])
            .filter(|i| ((gaps[*i].0 + gaps[*i].1) as f32 / 2.0 - place).abs() <= near)
            .max_by_key(|i| gaps[*i].1 - gaps[*i].0);
        if let Some(i) = longest {
            is_pause[i] = true;
        }
    }

    let mut out = Vec::with_capacity(audio.len());
    let mut done = 0;
    for ((from, to), is_pause) in gaps.into_iter().zip(is_pause) {
        let keep = if is_pause { PAUSE } else { NATURAL };
        let keep = (keep / FRAME) as usize;
        if to - from <= keep {
            continue;
        }
        // Take the middle out, and blend over one frame.
        let cut = (from + keep / 2) * frame;
        let resume = (to - (keep - keep / 2)) * frame;
        out.extend(&audio[done..cut]);
        out.extend((0..frame).map(|i| {
            let part = i as f32 / frame as f32;
            audio[cut + i] * (1.0 - part) + audio[resume - frame + i] * part
        }));
        done = resume;
    }
    out.extend(&audio[done..]);
    out
}

/// Where in the text there are commas, full stops and the like with more text
/// after them: 0 is the beginning, 1 the end.
pub fn pauses(text: &str) -> Vec<f32> {
    let letters: Vec<char> = text.trim().chars().collect();
    let mark = |c: char| matches!(c, ',' | ';' | ':' | '.' | '!' | '?' | '…' | '—' | '–' | ')');
    letters
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| mark(pair[0]) && pair[1].is_whitespace())
        .map(|(i, _)| (i + 1) as f32 / letters.len() as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_get_shorter_and_pauses_stay() {
        let rate = 1000;
        let sound = |ms: usize| (0..ms).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 });
        let silence = |ms: usize| vec![0.0; ms];
        // Words with a break of 100 ms, a pause of 200 ms and a "t" of 30 ms.
        let audio: Vec<f32> = silence(60)
            .into_iter()
            .chain(sound(200))
            .chain(silence(100))
            .chain(sound(200))
            .chain(silence(200))
            .chain(sound(200))
            .chain(silence(30))
            .chain(sound(200))
            .chain(silence(90))
            .collect();
        let length = audio.len();
        let near = |a: usize, b: usize| a.abs_diff(b) <= 10;
        assert!(near(
            smooth(audio.clone(), rate, &[0.53]).len(),
            length - 60
        ));
        // A comma early in the text belongs to the first silence.
        assert!(near(
            smooth(audio.clone(), rate, &[0.2]).len(),
            length - 160
        ));
        assert!(near(smooth(audio, rate, &[]).len(), length - 60 - 160));
        assert!(smooth(Vec::new(), rate, &[]).is_empty());
        assert_eq!(smooth(vec![0.0; 100], rate, &[0.5]).len(), 100);
    }

    #[test]
    fn counts_the_places_for_a_pause() {
        assert_eq!(pauses("Well, it costs 3.5 euros. Yes, really.").len(), 3);
        assert_eq!(pauses("abcd, fghi"), [0.5]);
        assert!(pauses("Hello.").is_empty());
    }
}
