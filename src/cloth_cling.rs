//! Wet cloth clings (phase 3): a soft pull of wet, free particles onto the body's spheres.
//!
//! A child module of `cloth.rs` (one `mod` line there), so it can move the solver's particles
//! without widening the solver's public API while another lane reworks its collisions. The
//! plan's design: water in the weave makes liquid bridges to wet skin, and wet fabric on wet
//! skin holds with more than twice the friction of dry (`wet-cloth.md`, PMC2607440, read), so a
//! soaked hem lies on the shins instead of swinging free. We close a share of the gap to the
//! nearest sphere each step, growing with wetness, for cloth within a few centimeters.

use bevy::math::Vec3A;

use super::Cloth;

/// How far from the skin wet cloth is drawn onto it, m.
const REACH: f32 = 0.04;
/// The share of the gap closed in a sixtieth of a second when soaked (an estimate, judged in
/// shots).
const PULL: f32 = 0.12;
/// Wetness below which cloth does not cling: water bound in the fibers makes no bridges.
const FROM: f32 = 0.45;

impl Cloth {
    /// Pulls wet free cloth toward the body over `dt` seconds (`Cloth::wet` says how wet each
    /// particle is).
    pub fn cling(&mut self, dt: f32) {
        let share = 1.0 - (1.0 - PULL).powf(dt * 60.0);
        for q in 0..self.x.len() {
            let wet = self.wet[q];
            if self.w[q] == 0.0 || wet <= FROM {
                continue;
            }
            let x = self.x[q];
            let mut best = (f32::MAX, Vec3A::ZERO);
            for s in &self.s1 {
                let d = x - Vec3A::from(s.center);
                let l = d.length();
                let gap = l - s.radius - self.thick[q];
                if gap < best.0 {
                    best = (gap, d / l.max(1e-6));
                }
            }
            if best.0 > 0.0 && best.0 < REACH {
                let k = share * ((wet - FROM) / (1.0 - FROM)).min(1.0);
                self.x[q] -= best.1 * best.0 * k;
            }
        }
    }
}
