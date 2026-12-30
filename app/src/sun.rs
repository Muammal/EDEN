//! Eden's sun: a disc and ten rays, and what the rays do in each state. The
//! numbers are those of the identity, and the same as in ui/src/identity/sun.ts.
//! One ray is 16 units wide, and the whole sun has a radius of 104.

use crate::tray::Look;
use std::f32::consts::TAU;

const RAYS: usize = 10;
const HALF: f32 = 8.0;
const START: f32 = 64.0;

pub struct Sun {
    len: [f32; RAYS],
    op: [f32; RAYS],
    disc: f32,
    ring: f32,
}

impl Sun {
    /// The still picture of a state, for the tray and for those who have
    /// switched animations off.
    pub fn still(look: Look) -> Self {
        let mut len = [40.0; RAYS];
        let mut op = [1.0; RAYS];
        match look {
            Look::Listening => {
                len = [26.0, 44.0, 32.0, 54.0, 28.0, 40.0, 24.0, 50.0, 34.0, 46.0];
            }
            Look::Thinking => op = [1.0, 0.82, 0.66, 0.52, 0.4, 0.3, 0.22, 0.16, 0.14, 0.14],
            Look::Speaking => len = [50.0; RAYS],
            Look::Asking | Look::Problem => len = [16.0; RAYS],
            // The rays are out while nothing is heard.
            Look::Muted => op = [0.3; RAYS],
            Look::Waiting => {}
        }
        let (disc, ring) = core(look);
        Self {
            len,
            op,
            disc,
            ring,
        }
    }

    /// Moves on by `step` seconds towards what the state looks like at `time`.
    pub fn turn(&mut self, look: Look, time: f32, level: f32, step: f32) {
        let k = 1.0 - (-step / 0.07).exp();
        let near = |a: &mut f32, b: f32| *a += (b - *a) * k;
        for i in 0..RAYS {
            let n = i as f32;
            let (len, op) = match look {
                Look::Listening => {
                    let beat = (time * 3.1 + n * 2.4).sin() * (time * 1.7 + n * 1.3).cos();
                    (22.0 + 32.0 * level * beat.abs(), 1.0)
                }
                Look::Thinking => {
                    let behind = (time * 7.0 - n).rem_euclid(RAYS as f32);
                    (40.0, (1.0 - behind * 0.13).max(0.14))
                }
                Look::Speaking => (47.0 + 3.0 * (time * 2.6).sin(), 1.0),
                Look::Asking | Look::Problem => (16.0, 1.0),
                Look::Waiting | Look::Muted => (24.0 + 3.0 * (time * 1.5).sin(), 1.0),
            };
            near(&mut self.len[i], len);
            near(&mut self.op[i], op);
        }
        let (disc, ring) = core(look);
        near(&mut self.disc, disc);
        near(&mut self.ring, ring);
    }

    /// How much of the pixel at this point the sun covers, from 0 to 1. The
    /// centre is at 0, and a pixel is `pixel` units wide.
    pub fn at(&self, x: f32, y: f32, pixel: f32) -> f32 {
        let cover = |inside: f32| (inside / pixel + 0.5).clamp(0.0, 1.0);
        let r = x.hypot(y);
        let disc = cover(self.disc - r);
        let ring = cover(2.5 - (r - 48.0).abs()) * self.ring;
        // Rays never touch, so only the nearest one counts.
        let turn = (y.atan2(x) / TAU + 0.25).rem_euclid(1.0) * RAYS as f32;
        let i = turn.round();
        let off = (turn - i) * TAU / RAYS as f32;
        let (along, across) = (r * off.cos(), r * off.sin());
        let i = i as usize % RAYS;
        let end = START + self.len[i].max(2.0 * HALF) - HALF;
        let d = (along - along.clamp(START + HALF, end)).hypot(across);
        disc.max(ring).max(cover(HALF - d) * self.op[i])
    }
}

/// The radius of the disc, and whether there is a ring around it.
fn core(look: Look) -> (f32, f32) {
    match look {
        Look::Asking | Look::Problem => (36.0, 1.0),
        Look::Speaking => (54.0, 0.0),
        _ => (48.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_has_a_disc_a_gap_and_ten_equal_rays() {
        let sun = Sun::still(Look::Waiting);
        assert_eq!(sun.at(0.0, 0.0, 1.0), 1.0);
        for i in 0..RAYS {
            let a = (i as f32 / RAYS as f32 - 0.25) * TAU;
            let at = |r: f32, a: f32| sun.at(r * a.cos(), r * a.sin(), 1.0);
            assert_eq!(at(56.0, a), 0.0, "the gap at ray {i}");
            assert_eq!(at(84.0, a), 1.0, "ray {i}");
            assert_eq!(at(84.0, a + TAU / 20.0), 0.0, "beside ray {i}");
            assert_eq!(at(106.0, a), 0.0, "past ray {i}");
        }
    }

    #[test]
    fn it_settles_on_the_state_it_is_told() {
        let mut sun = Sun::still(Look::Waiting);
        for _ in 0..60 {
            sun.turn(Look::Asking, 1.0, 0.0, 0.033);
        }
        // Dots instead of rays, and a ring around a smaller disc.
        assert_eq!(sun.at(0.0, -84.0, 1.0), 0.0);
        assert!(sun.at(0.0, -72.0, 1.0) > 0.99);
        assert!(sun.at(0.0, -48.0, 1.0) > 0.99);
        assert_eq!(sun.at(0.0, -41.0, 1.0), 0.0);
    }
}
