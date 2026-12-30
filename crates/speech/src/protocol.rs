//! Messages between Eden and its speech worker, sent over the worker's stdin and
//! stdout: one kind byte, the turn number, the payload length, then the payload.

use anyhow::{bail, ensure, Context, Result};
use std::io::{Read, Write};

/// A turn is one request and its spoken reply. Later turns replace earlier ones.
pub type Turn = u32;

#[derive(Debug, Clone, PartialEq)]
pub enum ToWorker {
    /// 16 kHz mono audio to turn into text.
    Transcribe(Vec<f32>),
    Speak(String),
    /// Who speaks from now on, and how fast.
    Voice(String, f32),
    /// Drop everything belonging to turns before this one, and go quiet.
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromWorker {
    Text(String),
    /// The reply has started to play.
    Playing {
        headphones: bool,
    },
    /// One `Speak` has finished playing.
    Spoken,
    Problem(String),
}

const MAX_PAYLOAD: usize = 64 << 20;

fn write(out: &mut impl Write, kind: u8, turn: Turn, payload: &[u8]) -> Result<()> {
    let mut head = [0u8; 9];
    head[0] = kind;
    head[1..5].copy_from_slice(&turn.to_le_bytes());
    head[5..9].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    out.write_all(&head)?;
    out.write_all(payload)?;
    out.flush()?;
    Ok(())
}

fn read(input: &mut impl Read) -> Result<(u8, Turn, Vec<u8>)> {
    let mut head = [0u8; 9];
    input.read_exact(&mut head)?;
    let turn = Turn::from_le_bytes(head[1..5].try_into()?);
    let len = u32::from_le_bytes(head[5..9].try_into()?) as usize;
    ensure!(len <= MAX_PAYLOAD, "message of {len} bytes is too long");
    let mut payload = vec![0; len];
    input.read_exact(&mut payload)?;
    Ok((head[0], turn, payload))
}

impl ToWorker {
    pub fn write(&self, out: &mut impl Write, turn: Turn) -> Result<()> {
        match self {
            Self::Transcribe(samples) => {
                let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                write(out, 1, turn, &bytes)
            }
            Self::Speak(text) => write(out, 2, turn, text.as_bytes()),
            Self::Stop => write(out, 3, turn, &[]),
            Self::Voice(name, speed) => {
                let mut bytes = speed.to_le_bytes().to_vec();
                bytes.extend(name.as_bytes());
                write(out, 4, turn, &bytes)
            }
        }
    }

    pub fn read(input: &mut impl Read) -> Result<(Turn, Self)> {
        let (kind, turn, payload) = read(input)?;
        let message = match kind {
            1 => Self::Transcribe(
                payload
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect(),
            ),
            2 => Self::Speak(String::from_utf8(payload)?),
            3 => Self::Stop,
            4 => {
                let (speed, name) = payload.split_first_chunk().context("no speed")?;
                Self::Voice(
                    String::from_utf8(name.to_vec())?,
                    f32::from_le_bytes(*speed),
                )
            }
            _ => bail!("unknown message {kind}"),
        };
        Ok((turn, message))
    }
}

impl FromWorker {
    pub fn write(&self, out: &mut impl Write, turn: Turn) -> Result<()> {
        match self {
            Self::Text(text) => write(out, 1, turn, text.as_bytes()),
            Self::Playing { headphones } => write(out, 2, turn, &[*headphones as u8]),
            Self::Spoken => write(out, 3, turn, &[]),
            Self::Problem(text) => write(out, 4, turn, text.as_bytes()),
        }
    }

    pub fn read(input: &mut impl Read) -> Result<(Turn, Self)> {
        let (kind, turn, payload) = read(input)?;
        let message = match kind {
            1 => Self::Text(String::from_utf8(payload)?),
            2 => Self::Playing {
                headphones: payload == [1],
            },
            3 => Self::Spoken,
            4 => Self::Problem(String::from_utf8(payload)?),
            _ => bail!("unknown message {kind}"),
        };
        Ok((turn, message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_trip() {
        let mut pipe = Vec::new();
        let sent = [
            ToWorker::Transcribe(vec![0.0, -0.5, 1.0]),
            ToWorker::Speak("Hello, café".into()),
            ToWorker::Stop,
            ToWorker::Voice("af_heart".into(), 1.1),
        ];
        for (i, m) in sent.iter().enumerate() {
            m.write(&mut pipe, i as Turn).unwrap();
        }
        let mut input = &pipe[..];
        for (i, m) in sent.iter().enumerate() {
            assert_eq!(ToWorker::read(&mut input).unwrap(), (i as Turn, m.clone()));
        }
        assert!(ToWorker::read(&mut input).is_err());

        let mut pipe = Vec::new();
        FromWorker::Playing { headphones: true }
            .write(&mut pipe, 7)
            .unwrap();
        assert_eq!(
            FromWorker::read(&mut &pipe[..]).unwrap(),
            (7, FromWorker::Playing { headphones: true })
        );
    }
}
