//! Microphone selection and capture.

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    Device, DeviceId, ErrorKind, FromSample, InterfaceType, Sample, SampleFormat, SizedSample,
};

pub enum MicMessage {
    /// About 100 ms of mono audio.
    Audio(Vec<f32>),
    Failed(String),
}

pub struct Mic {
    _stream: cpal::Stream,
    pub id: DeviceId,
    pub name: String,
    pub rate: u32,
}

fn name(device: &Device) -> String {
    device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_else(|_| "unknown microphone".into())
}

fn is_bluetooth(device: &Device) -> bool {
    device.description().is_ok_and(|d| {
        d.interface_type() == InterfaceType::Bluetooth
            || d.name().to_lowercase().contains("hands-free")
            || d.extended()
                .any(|l| l.to_lowercase().contains("hands-free"))
    })
}

fn is_virtual(device: &Device) -> bool {
    device
        .description()
        .is_ok_and(|d| d.interface_type() == InterfaceType::Virtual)
}

/// Picks a microphone by (part of) its name, or the Windows default for "auto".
///
/// An open Bluetooth microphone drops the headset to phone-call sound quality,
/// so "auto" passes over Bluetooth whenever there is another microphone.
pub fn choose(wanted: &str) -> Result<Device> {
    let host = cpal::default_host();
    if !wanted.eq_ignore_ascii_case("auto") {
        let wanted = wanted.to_lowercase();
        if let Some(d) = host
            .input_devices()?
            .find(|d| name(d).to_lowercase().contains(&wanted))
        {
            return Ok(d);
        }
    }
    let default = host.default_input_device();
    if let Some(d) = &default {
        if !is_bluetooth(d) {
            return Ok(default.unwrap());
        }
    }
    host.input_devices()?
        .find(|d| !is_bluetooth(d) && !is_virtual(d))
        .or(default)
        .ok_or_else(|| anyhow!("no microphone found"))
}

pub fn list() -> Result<Vec<String>> {
    Ok(cpal::default_host()
        .input_devices()?
        .map(|d| name(&d))
        .collect())
}

pub fn open(device: Device, send: impl Fn(MicMessage) + Clone + Send + 'static) -> Result<Mic> {
    let config = device.default_input_config()?;
    let rate = config.sample_rate();
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, send),
        SampleFormat::I16 => build::<i16>(&device, &config, send),
        SampleFormat::I32 => build::<i32>(&device, &config, send),
        other => Err(anyhow!("unsupported microphone format {other}")),
    }?;
    stream.play()?;
    Ok(Mic {
        _stream: stream,
        id: device.id()?,
        name: name(&device),
        rate,
    })
}

fn build<T>(
    device: &Device,
    config: &cpal::SupportedStreamConfig,
    send: impl Fn(MicMessage) + Clone + Send + 'static,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels() as usize;
    let block = config.sample_rate() as usize / 10;
    let mut buffer = Vec::with_capacity(block * 2);
    let on_error = send.clone();
    Ok(device.build_input_stream(
        (*config).into(),
        move |data: &[T], _: &_| {
            buffer.extend(data.chunks_exact(channels).map(|frame| {
                frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32
            }));
            if buffer.len() >= block {
                let full = std::mem::replace(&mut buffer, Vec::with_capacity(block * 2));
                send(MicMessage::Audio(full));
            }
        },
        move |error| match error.kind() {
            // Capture carries on after these.
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ => on_error(MicMessage::Failed(error.to_string())),
        },
        None,
    )?)
}
