//! Footsteps: each [`walk::Footfall`] plays one of five synthesized steps for the surface underfoot
//! (`tools/footsteps.py`), as a positioned sound just above the foot. A brisk step lands harder,
//! so it plays louder; no step repeats the one before it.

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::audio;
use crate::bed::Rng;
use crate::walk::{Footfall, Surface};

const VARIANTS: u32 = 5;
/// At most this many steps sound at once; each lasts about 0.3 s.
const MAX_LIVE: usize = 4;
/// Gain at an ordinary walk (1.3 m/s).
const GAIN: f32 = 0.55;

#[derive(Component)]
pub struct StepSound;

#[derive(Resource)]
pub struct StepRng {
    rng: Rng,
    last: u32,
}

impl Default for StepRng {
    fn default() -> Self {
        Self {
            rng: Rng::new(0x5_7E95),
            last: VARIANTS,
        }
    }
}

/// How many steps were played, and on which surfaces so far (one bit each).
#[derive(Resource, Default)]
pub struct StepCount {
    pub played: u32,
    surfaces: u8,
}

fn surface_name(s: Surface) -> &'static str {
    match s {
        Surface::Grass => "grass",
        Surface::Gravel => "gravel",
        Surface::Stone => "stone",
        Surface::Wood => "wood",
    }
}

/// A variant from 0 to VARIANTS - 1 that is not `last`.
fn pick(rng: &mut Rng, last: u32) -> u32 {
    let v = rng.next_u32() % (VARIANTS - 1);
    if v >= last { v + 1 } else { v }
}

/// How loud a step at `speed` m/s lands, relative to an ordinary walk: the heel strike's peak force
/// grows with walking speed (about 1.1 body weights at 1 m/s, 1.4 at 2 m/s).
fn loudness(speed: f32) -> f32 {
    (0.6 + 0.4 * speed / 1.3).clamp(0.5, 1.4)
}

pub fn play(
    mut commands: Commands,
    mut footfalls: MessageReader<Footfall>,
    assets: Res<AssetServer>,
    mut state: ResMut<StepRng>,
    mut count: ResMut<StepCount>,
    live: Query<(), With<StepSound>>,
) {
    let mut live_now = live.iter().count();
    for f in footfalls.read() {
        if live_now >= MAX_LIVE {
            continue;
        }
        let StepRng { rng, last } = &mut *state;
        let variant = pick(rng, *last);
        *last = variant;
        let gain = GAIN * loudness(f.speed) * rng.range(0.85, 1.0);
        let speed = 1.0 + rng.range(-0.03, 0.03) as f64;
        commands.spawn((
            SamplePlayer::new(assets.load(format!(
                "audio/step_{}_{variant}.ogg",
                surface_name(f.surface)
            ))),
            PlaybackSettings { speed, ..default() },
            audio::spatial(gain),
            Transform::from_translation(f.pos + Vec3::Y * 0.05),
            StepSound,
            Name::new("footstep"),
        ));
        count.played += 1;
        let bit = 1 << f.surface as u8;
        if count.surfaces & bit == 0 {
            count.surfaces |= bit;
            info!(
                "footsteps: first step on {} (step {})",
                surface_name(f.surface),
                count.played
            );
        }
        live_now += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_never_repeats_the_last() {
        let mut rng = Rng::new(3);
        let mut last = VARIANTS;
        let mut seen = [0u32; VARIANTS as usize];
        for _ in 0..2000 {
            let v = pick(&mut rng, last);
            assert!(v < VARIANTS && v != last);
            seen[v as usize] += 1;
            last = v;
        }
        assert!(seen.iter().all(|&n| n > 300), "{seen:?}");
    }

    #[test]
    fn every_step_sample_exists() {
        for s in [
            Surface::Grass,
            Surface::Gravel,
            Surface::Stone,
            Surface::Wood,
        ] {
            for v in 0..VARIANTS {
                let p = format!("assets/audio/step_{}_{v}.ogg", surface_name(s));
                assert!(std::path::Path::new(&p).exists(), "{p}");
            }
        }
    }
}
