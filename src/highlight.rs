//! How bright the garden's art-directed lights sit on screen: the candle flames and the light
//! they throw, the uplights' lenses, the fireflies and the moon's disc.
//!
//! The camera's exposure opens about nine and a half stops from noon to a full-moon night
//! (`night_ev` in `main.rs`). Everything lit by the sun, the sky or the moon follows it, as it
//! should. Something that makes its own light does not: a candle set in physical units to glow
//! against daylight came out a thousand times brighter on screen at night, past the tone
//! mapper's white, and burned to a flat blob with a wide bloom around it. Engines meet this
//! with an exposure weight: Unity HDRP's emission "Exposure Weight" and Unreal's "Inverse
//! Exposure Blend" on lights both blend an emitter between physical (it brightens on screen as
//! the exposure opens) and exposure-locked (it holds the same brightness on screen at any
//! exposure). Research: `docs/research/2026-12-16-highlights.md`.
//!
//! An [`Emitter`] here declares three things, all in stops on screen relative to middle gray
//! (an 18 percent gray card, the level an exposure is set for):
//! - `stops`: where it sits at the day's exposure (EV 13);
//! - `weight`: how much of a change of exposure reaches it, 1 physical, 0 locked;
//! - `ceiling`: the highest it may ever sit. It is approached along a soft shoulder one stop
//!   wide, below which the emitter is untouched, so the day's look stays as it was and the night
//!   cannot push it past the ceiling.
//!
//! We blend in stops, not in linear light as Unity and Unreal do: a linear blend is ruled by its
//! larger term, so across a nine-stop change most weights behave as 1. The ceilings sit at or
//! under +5 stops (about 5.8 in the tone mapper's input), where Khronos PBR Neutral still keeps
//! a warm light warm; far past it, its desaturation takes every hue to white.
//!
//! A light's level is that of a white, matte card facing it at a stated distance, so the pool
//! it throws is set the same way as the flame that throws it.

use bevy::{camera::Exposure, prelude::*};

/// Middle gray, the tone mapper's input for an 18 percent gray card at the right exposure.
pub const MIDDLE_GRAY: f32 = 0.18;
/// The day's exposure, EV100, where each emitter's `stops` is set.
pub const EV_DAY: f32 = 13.0;
/// The width of the shoulder under each ceiling, stops.
const KNEE: f32 = 1.0;

/// The camera's exposure: what one cd/m2 in the scene becomes at the tone mapper's input
/// (Bevy's `Exposure::exposure`, after Filament: 1 / (1.2 * 2^EV100)).
pub fn exposure(ev100: f32) -> f32 {
    1.0 / (1.2 * ev100.exp2())
}

/// A light-making thing's place on screen, in stops above middle gray (see the module doc).
#[derive(Clone, Copy, Debug)]
pub struct Emitter {
    pub stops: f32,
    pub weight: f32,
    pub ceiling: f32,
}

impl Emitter {
    /// Its level on screen at this exposure, in stops above middle gray.
    pub fn stops_at(&self, ev100: f32) -> f32 {
        shoulder(self.stops + self.weight * (EV_DAY - ev100), self.ceiling)
    }

    /// Its value at the tone mapper's input at this exposure: what an unlit material, or an
    /// emissive with Bevy's `emissive_exposure_weight` 0, should draw.
    pub fn display(&self, ev100: f32) -> f32 {
        MIDDLE_GRAY * self.stops_at(ev100).exp2()
    }

    /// Its luminance in the scene, cd/m2: what an emissive the camera's exposure multiplies
    /// (the flame shader, or `emissive_exposure_weight` 1) should carry.
    pub fn luminance(&self, ev100: f32) -> f32 {
        self.display(ev100) / exposure(ev100)
    }

    /// A physical emitter of this luminance (cd/m2), placed `stops` above middle gray by day.
    pub fn physical(luminance: f32, ceiling: f32) -> Self {
        Self {
            stops: (luminance * exposure(EV_DAY) / MIDDLE_GRAY).log2(),
            weight: 1.0,
            ceiling,
        }
    }
}

/// A light whose power is set physically, in lumens, held under an on-screen ceiling: the most
/// it may light a white, matte card `card_m` meters away, in stops above middle gray. Below the
/// ceiling's shoulder it gives the light's own power back unchanged.
pub fn capped_lumens(lumens: f32, card_m: f32, ceiling: f32, ev100: f32) -> f32 {
    if lumens <= 0.0 {
        return 0.0;
    }
    // A point light of L lumens gives L / 4 pi candela; a white card at d meters facing it then
    // has luminance (L / 4 pi) / d^2 / pi.
    let per_lumen = exposure(ev100) / (4.0 * std::f32::consts::PI.powi(2) * card_m * card_m);
    let stops = (lumens * per_lumen / MIDDLE_GRAY).log2();
    MIDDLE_GRAY * shoulder(stops, ceiling).exp2() / per_lumen
}

/// A soft ceiling: `s` unchanged up to a stop under `ceiling`, then a curve that leaves with
/// slope 1 and closes on the ceiling without reaching it, the shape of a tone mapper's shoulder.
pub fn shoulder(s: f32, ceiling: f32) -> f32 {
    let knee = ceiling - KNEE;
    if s <= knee {
        s
    } else {
        ceiling - KNEE * (-(s - knee) / KNEE).exp()
    }
}

/// The main camera's exposure, EV100: what the emitters key on. It follows the snow's stop in
/// winter and photo mode's changes, since it is read from the camera.
pub fn camera_ev(camera: &Query<&Exposure, With<crate::MainCamera>>) -> f32 {
    camera.single().map_or(EV_DAY, |e| e.ev100)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shoulder leaves values a stop under the ceiling alone, is smooth, and never passes it.
    #[test]
    fn the_shoulder_is_soft_and_bounded() {
        assert_eq!(shoulder(2.0, 5.0), 2.0);
        assert_eq!(shoulder(4.0, 5.0), 4.0);
        let d = shoulder(4.001, 5.0) - shoulder(4.0, 5.0);
        assert!((d / 0.001 - 1.0).abs() < 0.01, "slope {}", d / 0.001);
        for s in [4.5, 6.0, 10.0] {
            assert!(shoulder(s, 5.0) < 5.0);
            assert!(shoulder(s, 5.0) > shoulder(s - 0.5, 5.0));
        }
        assert!(shoulder(40.0, 5.0) <= 5.0);
    }

    /// A physical emitter keeps its luminance by day, and its night value stays under the
    /// ceiling however far the exposure opens.
    #[test]
    fn physical_emitters_hold_by_day_and_cap_at_night() {
        let e = Emitter::physical(1000.0, 5.0);
        assert!((e.luminance(EV_DAY) - 1000.0).abs() < 1.0);
        for ev in [10.0, 6.0, 3.0, 0.0] {
            assert!(e.stops_at(ev) < 5.0);
            assert!(e.display(ev) < MIDDLE_GRAY * 32.0);
        }
        let locked = Emitter {
            stops: 2.0,
            weight: 0.0,
            ceiling: 5.0,
        };
        assert!((locked.display(3.0) - locked.display(13.0)).abs() < 1e-6);
    }

    /// A light under its ceiling is untouched; at night's exposure it is cut back.
    #[test]
    fn lights_are_capped_only_at_night() {
        let day = capped_lumens(2500.0, 1.0, 1.5, EV_DAY);
        assert!((day - 2500.0).abs() < 1.0);
        let night = capped_lumens(10_000.0, 1.0, 1.5, 3.5);
        assert!(night < 1000.0, "{night}");
    }
}
