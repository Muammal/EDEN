//! Volume of the current loudspeaker, the media keys, and whether the user is
//! in a call.

use crate::Com;
use anyhow::{bail, Result};
use windows::core::Interface;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2,
    IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    /// 0 to 100.
    pub level: i32,
    pub muted: bool,
}

fn control<T>(action: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>) -> Result<T> {
    let _com = Com::start();
    // SAFETY: plain COM calls, all finished before `_com` is dropped.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speaker = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        Ok(action(&speaker.Activate(CLSCTX_ALL, None)?)?)
    }
}

pub fn volume() -> Result<Volume> {
    // SAFETY: the interface is valid for the whole call.
    control(|v| unsafe {
        Ok(Volume {
            level: (v.GetMasterVolumeLevelScalar()? * 100.0).round() as i32,
            muted: v.GetMute()?.as_bool(),
        })
    })
}

pub fn set_volume(new: Volume) -> Result<()> {
    let level = new.level.clamp(0, 100) as f32 / 100.0;
    // SAFETY: as above. The event context may be null.
    control(|v| unsafe {
        v.SetMasterVolumeLevelScalar(level, std::ptr::null())?;
        v.SetMute(new.muted, std::ptr::null())
    })
}

/// Is another program recording from a microphone? That is most likely a call,
/// where everybody would hear Eden.
pub fn others_are_recording() -> Result<bool> {
    let _com = Com::start();
    // SAFETY: plain COM calls, all finished before `_com` is dropped.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let microphones = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for i in 0..microphones.GetCount()? {
            let manager: IAudioSessionManager2 = microphones.Item(i)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for n in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(n)?.cast()?;
                if session.GetState()? == AudioSessionStateActive
                    && session.GetProcessId()? != std::process::id()
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Media {
    PlayPause,
    Next,
    Previous,
}

/// Presses a media key. Whatever is playing reacts to it.
pub fn media(action: Media) -> Result<()> {
    let key = match action {
        Media::PlayPause => VK_MEDIA_PLAY_PAUSE,
        Media::Next => VK_MEDIA_NEXT_TRACK,
        Media::Previous => VK_MEDIA_PREV_TRACK,
    };
    let input = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    };
    let keys = [input(key, false), input(key, true)];
    // SAFETY: the array lives through the call.
    if unsafe { SendInput(&keys, size_of::<INPUT>() as i32) } != 2 {
        bail!("Windows did not accept the media key");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_programs_can_be_listed() {
        println!("in a call: {}", others_are_recording().unwrap());
    }

    #[test]
    fn volume_can_be_read_and_set() {
        let Ok(before) = volume() else {
            return; // no loudspeaker
        };
        set_volume(before).unwrap();
        assert_eq!(volume().unwrap(), before);
    }
}
