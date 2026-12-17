//! Disturbances of the koi pond's surface: stones dropped in, koi mouthing at the surface, koi
//! swimming just under it. The koi (`koi.rs`) and the pebbles push events here; the water's
//! shader (`assets/shaders/pond.wesl`) turns them into surface slopes that bend both the
//! reflection and the refraction. Events older than `KEEP` seconds are dropped.
//!
//! The shader does not simulate a fluid. Each live event is an analytic ring train: a few
//! wave packets, one per wavelength, each riding out at its own group speed from the capillary-
//! gravity dispersion relation. Short ripples therefore run ahead and the slow, longer waves
//! trail behind, which is what makes a pond's rings look like water and not like a wave
//! equation's single-speed shells (`.scratch/koi-research/optics.md`, section 1.6).

use std::collections::HashMap;

use bevy::{prelude::*, render::render_resource::ShaderType};

use crate::koi_rig::KoiVariety;
use crate::reflect::PondMaterial;

/// Seconds an event is kept: past this its rings have died away.
pub const KEEP: f32 = 12.0;

/// Events the shader reads, newest first. Older rings are the weakest, so the cap loses little.
/// It was 16; spring rain (`rain.rs`) drops eight a second at its heaviest, and at 16 a drop's
/// rings were cut off after two seconds while still plain to see. The shader reads at most
/// `MAX_RINGS` sources either way: echoes fill whatever the events leave.
pub const MAX_EVENTS: usize = 32;
/// Ring sources the shader reads: the events, then the echoes of the newest ones off the rim.
pub const MAX_RINGS: usize = 48;
/// How much of a ring's amplitude the rim sends back. The rim is stones over a shelving floor:
/// a vertical wall would return nearly all of it, a gentle beach almost none; this is our
/// estimate for stones standing in shallow water.
const RIM_ECHO: f32 = 0.55;
/// A ring is felt this far from its center (`REACH` in pond.wesl), so an echo whose source lies
/// farther than this behind the rim cannot reach the water.
const RING_REACH: f32 = 1.6;
/// Koi near the surface the shader draws a wake for.
pub const MAX_WAKES: usize = 12;
/// Wave packets per event: one per wavelength in `WAVELENGTHS`.
pub const WAVES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PondEventKind {
    /// Something dropped in: a pebble or a stone.
    Plop,
    /// A koi's mouth breaking the surface.
    Kiss,
}

#[derive(Clone, Copy, Debug)]
pub struct PondEvent {
    /// Where on the surface, world x and z.
    pub at: Vec2,
    /// `PondClock` when it happened.
    pub time: f32,
    /// 0 to 1: 1 is a fist-sized stone, about 0.1 a koi's kiss.
    pub strength: f32,
    pub kind: PondEventKind,
}

#[derive(Resource, Default)]
pub struct PondEvents {
    pub list: Vec<PondEvent>,
}

impl PondEvents {
    pub fn push(&mut self, e: PondEvent) {
        self.list.push(e);
    }
}

/// The pond's own clock, seconds, which stamps and ages its events. It runs on the frame time,
/// but in scripted runs on the same fixed step the koi swim by (`koi::sim_dt`): the first frames
/// of a run take seconds each, and by wall-clock time a plop's rings had died before the shot.
#[derive(Resource, Default, Clone, Copy)]
pub struct PondClock(pub f32);

/// The step a scripted run advances the pond by each frame.
pub const SCRIPTED_STEP: f32 = 1.0 / 60.0;

fn tick(time: Res<Time>, cli: Res<crate::Cli>, mut clock: ResMut<PondClock>) {
    clock.0 += if cli.scripted() {
        SCRIPTED_STEP
    } else {
        time.delta_secs().min(0.1)
    };
}

// ---- The wave table -------------------------------------------------------------------------

/// Gravity, m/s^2.
const G: f32 = 9.81;
/// Surface tension over density for clean water at 20 C: 0.073 N/m over 1000 kg/m^3.
const SIGMA_OVER_RHO: f32 = 7.3e-5;

/// The wavelengths a ring train is made of, in meters, and the surface slope each carries 10 cm
/// from the source for a strength-1 plop. The slopes are chosen by eye so the main ring (5 cm)
/// leads and the finest capillary ripples are a sparkle on its front: the spectrum a dropped
/// stone excites falls off at short wavelengths, and viscosity strips them first
/// (`optics.md`, 1.6, table of decay rates).
const WAVELENGTHS: [(f32, f32); WAVES] = [
    (0.007, 0.035),
    (0.013, 0.06),
    (0.025, 0.10),
    (0.05, 0.13),
    (0.10, 0.075),
    (0.20, 0.04),
];

/// Per wavelength: x the wavenumber (rad/m), y the phase speed (m/s), z the group speed (m/s),
/// w the slope weight. Deep-water capillary-gravity dispersion, omega^2 = g k + (sigma/rho) k^3
/// (the pond is 0.35 m deep, deep for these wavelengths up to about 0.7 m), phase speed
/// c = omega / k and group speed cg = (g + 3 (sigma/rho) k^2) / (2 omega)
/// (<https://en.wikipedia.org/wiki/Capillary_wave>). The slowest group, 0.18 m/s near 4.4 cm,
/// is the inner edge of every ring system.
pub fn wave_table() -> [Vec4; WAVES] {
    WAVELENGTHS.map(|(lambda, slope)| {
        let k = std::f32::consts::TAU / lambda;
        let omega = (G * k + SIGMA_OVER_RHO * k * k * k).sqrt();
        let c = omega / k;
        let cg = (G + 3.0 * SIGMA_OVER_RHO * k * k) / (2.0 * omega);
        Vec4::new(k, c, cg, slope)
    })
}

/// What the shader reads about the disturbances: the live events, the koi swimming near the
/// surface, and the wave table. Plain data, uploaded as one uniform block.
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct PondRipples {
    /// Per ring source: xy the world x and z, z the age in seconds, w the strength, negative for
    /// a kiss. The events first, then their echoes off the rim.
    pub events: [Vec4; MAX_RINGS],
    /// Per koi near the surface: xy the world x and z of the head, z how strong its wake is.
    pub wakes: [Vec4; MAX_WAKES],
    /// Per koi: xy its heading (unit), z its speed in m/s.
    pub wake_dirs: [Vec4; MAX_WAKES],
    pub waves: [Vec4; WAVES],
    /// x: ring sources (events and echoes), y: live wakes, z: the events alone.
    pub counts: UVec4,
}

/// The block last uploaded, for what floats on the pond (`lily::ride`).
#[derive(Resource, Default)]
pub struct LiveRipples(pub PondRipples);

impl Default for PondRipples {
    fn default() -> Self {
        Self {
            events: [Vec4::ZERO; MAX_RINGS],
            wakes: [Vec4::ZERO; MAX_WAKES],
            wake_dirs: [Vec4::ZERO; MAX_WAKES],
            waves: wave_table(),
            counts: UVec4::ZERO,
        }
    }
}

// ---- Echoes ----------------------------------------------------------------------------------

/// Image sources for a ring at `at` (world x, z) in the pond whose basin is `basin`: the point
/// mirrored across each straight side of the rim line (`clearance` 0 in `koi.rs`: the basin's
/// rectangle grown by 0.55 of its margin), for each side near enough that the echo reaches the
/// water. First-order only; the rounded corners send back nothing.
pub fn echoes(basin: &crate::bed::Terrace, at: Vec2) -> Vec<Vec2> {
    let rim = basin.margin * 0.55;
    let (u, v) = basin.local(at.x, at.y);
    let mut out = Vec::new();
    let (u0, u1, v0, v1) = (-rim, basin.len + rim, -rim, basin.depth + rim);
    for (mu, mv, d) in [
        (2.0 * u0 - u, v, u - u0),
        (2.0 * u1 - u, v, u1 - u),
        (u, 2.0 * v0 - v, v - v0),
        (u, 2.0 * v1 - v, v1 - v),
    ] {
        if (0.0..RING_REACH).contains(&d) {
            let (x, _, z) = basin.point(mu, mv, 0.0);
            out.push(Vec2::new(x, z));
        }
    }
    out
}

// ---- Feeding the shader ---------------------------------------------------------------------

/// A ring older than this has faded to nothing under the film's damping, whatever its strength.
const RING_LIFE: f32 = 9.0;
/// A koi whose body center is deeper than this makes no wake, meters (`optics.md`, 1.5: a
/// submerged body's surface signature falls off as exp(-k h), gone below about its own height).
const WAKE_DEPTH: f32 = 0.06;
/// Below this speed (m/s) a koi hangs in the water and leaves no wake.
const WAKE_MIN_SPEED: f32 = 0.05;
/// A koi at this speed (m/s) makes a full wake: a cruising koi, one body length a second.
const WAKE_FULL_SPEED: f32 = 0.3;

pub struct RipplePlugin;

impl Plugin for RipplePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PondEvents>()
            .init_resource::<PondClock>()
            .init_resource::<LiveRipples>()
            .add_systems(First, tick)
            .add_systems(Last, prune)
            .add_systems(
                PostUpdate,
                feed_ripples.after(bevy::transform::TransformSystems::Propagate),
            );
    }
}

fn prune(clock: Res<PondClock>, mut events: ResMut<PondEvents>) {
    let now = clock.0;
    events.list.retain(|e| now - e.time < KEEP);
}

/// Uploads the live events and the koi's wakes to the pond's material, when they changed. With
/// nothing disturbed the block is constant, so a quiet pond costs no uploads.
#[allow(clippy::too_many_arguments)]
fn feed_ripples(
    time: Res<Time>,
    clock: Res<PondClock>,
    events: Res<PondEvents>,
    frame: Option<Res<crate::pond::PondFrame>>,
    koi: Query<(Entity, &GlobalTransform), With<KoiVariety>>,
    mut heading: Local<HashMap<Entity, (Vec3, Vec2)>>,
    mut mats: ResMut<Assets<PondMaterial>>,
    mut live_block: ResMut<LiveRipples>,
) {
    let now = clock.0;
    let mut block = PondRipples::default();

    let mut live: Vec<&PondEvent> = events
        .list
        .iter()
        .filter(|e| now - e.time < RING_LIFE && e.time <= now)
        .collect();
    live.sort_by(|a, b| b.time.total_cmp(&a.time));
    for (slot, e) in block.events.iter_mut().zip(live.iter()) {
        let strength = e.strength.clamp(0.0, 1.0);
        let sign = if e.kind == PondEventKind::Kiss {
            -1.0
        } else {
            1.0
        };
        *slot = Vec4::new(e.at.x, e.at.y, now - e.time, sign * strength.max(1e-3));
    }
    let mut rings = live.len().min(MAX_EVENTS);
    block.counts.z = rings as u32;
    // Echoes off the rim, newest events first, while there is room: each is the event mirrored
    // across a straight side of the rim line, so its rings come back off the stones.
    if let Some(frame) = frame.as_ref() {
        let direct = rings;
        'echo: for i in 0..direct {
            let e = block.events[i];
            for at in echoes(&frame.basin, Vec2::new(e.x, e.y)) {
                if rings == MAX_RINGS {
                    break 'echo;
                }
                // Plops' rings grow with the square root of the strength, kisses' in proportion
                // (`ring_slope` in pond.wesl), so the amplitude factor goes in accordingly.
                let w = if e.w < 0.0 {
                    e.w * RIM_ECHO
                } else {
                    e.w * RIM_ECHO * RIM_ECHO
                };
                block.events[rings] = Vec4::new(at.x, at.y, e.z, w);
                rings += 1;
            }
        }
    }
    block.counts.x = rings as u32;

    let dt = time.delta_secs();
    let mut wakes = 0;
    if let Some(frame) = frame
        && dt > 1e-4
    {
        for (entity, tf) in &koi {
            let pos = tf.translation();
            let (prev, dir) = heading.get(&entity).copied().unwrap_or((pos, Vec2::X));
            let vel = Vec2::new(pos.x - prev.x, pos.z - prev.z) / dt;
            let speed = vel.length();
            // The heading follows the motion, smoothed so a stutter in the frame time does not
            // spin the wake.
            let dir = if speed > WAKE_MIN_SPEED {
                dir.lerp(vel / speed, 0.25).normalize_or(dir)
            } else {
                dir
            };
            heading.insert(entity, (pos, dir));
            let depth = frame.water - pos.y;
            let reach = (1.0 - depth / WAKE_DEPTH).clamp(0.0, 1.0);
            let pace =
                ((speed - WAKE_MIN_SPEED) / (WAKE_FULL_SPEED - WAKE_MIN_SPEED)).clamp(0.0, 1.0);
            if reach * pace > 0.0 && wakes < MAX_WAKES {
                block.wakes[wakes] = Vec4::new(pos.x, pos.z, reach * pace, 0.0);
                block.wake_dirs[wakes] = Vec4::new(dir.x, dir.y, speed, 0.0);
                wakes += 1;
            }
        }
    }
    block.counts.y = wakes as u32;

    live_block.0 = block;
    let stale: Vec<_> = mats
        .iter()
        .filter(|(_, m)| m.extension.ripples != block)
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut m) = mats.get_mut(id) {
            m.extension.ripples = block;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plop 0.2 m from one side of the rim echoes from 0.2 m behind that side, and only sides
    /// within a ring's reach send anything back.
    #[test]
    fn rings_echo_off_the_near_rim() {
        let mut bed = crate::bed::Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let (basin, _) = crate::pond::basin(&bed).unwrap();
        let rim = basin.margin * 0.55;
        let (x, _, z) = basin.point(-rim + 0.2, basin.depth * 0.5, 0.0);
        let images = echoes(&basin, Vec2::new(x, z));
        let (ix, _, iz) = basin.point(-rim - 0.2, basin.depth * 0.5, 0.0);
        assert!(
            images.iter().any(|p| p.distance(Vec2::new(ix, iz)) < 1e-3),
            "no echo behind the near side: {images:?}"
        );
        for p in &images {
            let (pu, pv) = basin.local(p.x, p.y);
            let outside = pu < -rim || pu > basin.len + rim || pv < -rim || pv > basin.depth + rim;
            assert!(outside, "an echo inside the water at ({pu:.2}, {pv:.2})");
        }
        // The far side along u is more than a reach away when the pond is long enough.
        if basin.len + 2.0 * rim - 0.2 >= RING_REACH {
            assert!(images.len() <= 3);
        }
    }
}
