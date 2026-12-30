//! Short reply tones, made in code and played through Windows.

use std::f32::consts::TAU;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

#[derive(Clone, Copy, Debug)]
pub enum Sound {
    /// Rising: go ahead, I'm listening.
    Wake,
    /// One soft tone: got it.
    Heard,
    /// Falling: I didn't catch anything.
    Nothing,
    Muted,
    Unmuted,
    Problem,
    /// Three rising notes, longer than the others: come and look.
    Reminder,
}

const RATE: u32 = 24_000;

impl Sound {
    /// (frequency in Hz, length in seconds)
    fn notes(self) -> &'static [(f32, f32)] {
        match self {
            Sound::Wake => &[(587.3, 0.07), (880.0, 0.13)],
            Sound::Heard => &[(698.5, 0.12)],
            Sound::Nothing => &[(587.3, 0.08), (440.0, 0.14)],
            Sound::Muted => &[(440.0, 0.07), (329.6, 0.12)],
            Sound::Unmuted => &[(329.6, 0.07), (440.0, 0.12)],
            Sound::Problem => &[(311.1, 0.12), (311.1, 0.18)],
            Sound::Reminder => &[(587.3, 0.16), (740.0, 0.16), (880.0, 0.5)],
        }
    }

    fn wav(self) -> &'static [u8] {
        static CACHE: [OnceLock<Vec<u8>>; 7] = [const { OnceLock::new() }; 7];
        CACHE[self as usize].get_or_init(|| render(self.notes()))
    }
}

pub fn play(sound: Sound) {
    let wav = sound.wav();
    // SAFETY: with SND_MEMORY the pointer is read as a WAV image, and `wav` is
    // never freed, so it outlives the asynchronous playback.
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

fn render(notes: &[(f32, f32)]) -> Vec<u8> {
    let mut pcm: Vec<i16> = Vec::new();
    for &(hz, secs) in notes {
        let n = (secs * RATE as f32) as usize;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.008).min(1.0);
            let release = ((n - i) as f32 / n as f32).powf(1.5);
            let tone = (TAU * hz * t).sin() + 0.18 * (TAU * hz * 2.0 * t).sin();
            pcm.push((tone * attack * release * 0.16 * i16::MAX as f32) as i16);
        }
    }
    let bytes = pcm.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // mono
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_matches_its_contents() {
        for s in [Sound::Wake, Sound::Heard, Sound::Reminder] {
            let w = s.wav();
            assert_eq!(&w[..4], b"RIFF");
            assert_eq!(
                u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize,
                w.len() - 8
            );
            assert_eq!(
                u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize,
                w.len() - 44
            );
        }
    }
}
