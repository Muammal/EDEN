//! Carries out the commands that Eden understands without a language model.

use crate::pointer;
use crate::understand::Quick;
use anyhow::{bail, Result};
use eden_hands::front;
use eden_hands::sound::{self, Volume};
use std::time::Duration;

/// How long the sun needs to leave the screen before a picture is taken.
const SUN_LEAVES: Duration = Duration::from_millis(700);
/// More than any page is long.
const ALL_THE_WAY: (i32, usize) = (12_000, 12);

/// Returns what there is to say about it, which may be nothing.
pub fn act(quick: &Quick) -> Result<String> {
    match quick {
        Quick::Scroll(by) => front::scroll(*by, 1)?,
        Quick::Top => front::scroll(ALL_THE_WAY.0, ALL_THE_WAY.1)?,
        Quick::Bottom => front::scroll(-ALL_THE_WAY.0, ALL_THE_WAY.1)?,
        Quick::Back => front::back()?,
        Quick::Forward => front::forward()?,
        Quick::ZoomIn => front::zoom(true)?,
        Quick::ZoomOut => front::zoom(false)?,
        Quick::Minimize => front::minimize()?,
        Quick::Screenshot => {
            pointer::hide();
            std::thread::sleep(SUN_LEAVES);
            front::screenshot()?;
            return Ok("The picture is in your Screenshots folder.".into());
        }
        Quick::Louder(by) => {
            let old = sound::volume()?;
            sound::set_volume(Volume {
                level: (old.level + by).clamp(0, 100),
                // Whoever wants it louder wants to hear something.
                muted: old.muted && *by < 0,
            })?;
        }
        Quick::Volume(level) => sound::set_volume(Volume {
            level: *level,
            muted: false,
        })?,
        Quick::Mute(muted) => {
            let level = sound::volume()?.level;
            sound::set_volume(Volume {
                level,
                muted: *muted,
            })?;
        }
        Quick::Media(key) => sound::media(*key)?,
        Quick::Show(_) | Quick::Briefing | Quick::Plugin(..) | Quick::Focus(_) => {
            bail!("this works differently")
        }
    }
    Ok(String::new())
}
