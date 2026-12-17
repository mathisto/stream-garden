//! Wading (phase 3): how deep the walker may go, how the water slows them, and what their legs
//! do to the water.
//!
//! * Depth. The walker wades into the stream and the pond and slows with depth: the pace is
//!   `1 / (1 + depth / KNEE)`, so knee-deep water halves it, as the plan asks. The walker stops
//!   at [`TOO_DEEP`], mid-thigh, or where the current's depth times speed passes [`DV_LIMIT`],
//!   the adult limit flood-safety guidance uses for keeping one's feet. The feet and shins
//!   stand on the bed: `walk.rs` and `body.rs` already put them on the river's bed and the
//!   pond's floor.
//! * The river. Each leg is a moving obstacle inside the GPU solver (`sim::Leg`, the `velocity`
//!   and `foam` passes of `swe_wade.wgsl`): the faces inside the leg take its velocity, so the
//!   current parts round a standing leg and leaves a wake, and a striding leg shoves water. This
//!   runs on the GPU every substep, not from the read-back, as the plan's Risks ask.
//! * The pond. The pond is not a fluid (`ripple.rs`): each step into it is a ring event, and a
//!   leg moving through it sends a train of smaller rings.

use bevy::prelude::*;

use crate::body::{Body, WalkerBody};
use crate::gpu::GpuWater;
use crate::ripple::{PondClock, PondEvent, PondEventKind, PondEvents};
use crate::sim::Leg;
use crate::walk::{Footfall, Walker};
use crate::{Cli, River};

/// Knee height of a 1.75 m man, m: 0.285 of stature (Drillis and Contini's segment proportions,
/// 1966). Water this deep halves the pace.
pub const KNEE: f32 = 0.50;
/// The deepest water the walker enters, m: mid-thigh on the 1.75 m body (between the knee at
/// 0.50 m and the crotch at about 0.82 m). Deeper, a robe and a current make wading unsafe, and
/// a game that let one walk on the bottom of a pool would look wrong.
pub const TOO_DEEP: f32 = 0.65;
/// Depth times current speed past which an adult loses their footing, m^2/s: 0.6, the adult
/// stability limit in Australian Rainfall and Runoff's flood-safety guidance (Project 10,
/// stage 1 report; recalled, not reopened), in line with Abt et al. (1989) and Jonkman and
/// Penning-Rowsell's (2008) tests with a person in a flume.
pub const DV_LIMIT: f32 = 0.6;
/// A shin's radius with the tabi and the wet robe on it, and a thigh's, m (the body's
/// collision spheres, `body.rs`, plus a centimeter of cloth).
const SHIN_RADIUS: f32 = 0.06;
const THIGH_RADIUS: f32 = 0.085;
/// Seconds between the rings a leg moving through the pond sends.
const POND_WAKE_EVERY: f32 = 0.22;
/// Height of the ankle joint over the zori's sole, m: 0.039 of stature (Drillis and Contini's
/// segment proportions, 1966) plus the zori's 1.8 cm. Water this far under the ankle covers the
/// sole.
const ANKLE: f32 = 0.085;
/// Water this deep over the sole soaks it at a footfall, m: it covers the zori and wets the
/// tabi's sole (an estimate).
const SOLE_SOAK: f32 = 0.02;
/// Hours a soaked sole takes to dry: the tabi's heavy cotton, as the DTIC report's cotton duck
/// (362 g/m2, 5.5 h; `wet.rs`), with the straw drying alongside.
pub const SOLE_DRY_HOURS: f32 = 5.5;

/// The share of the walking pace left in water `depth` deep.
pub fn pace(depth: f32) -> f32 {
    1.0 / (1.0 + depth.max(0.0) / KNEE)
}

/// Whether water `depth` deep, flowing at `speed`, is too much to wade into.
pub fn too_deep(depth: f32, speed: f32) -> bool {
    depth > TOO_DEEP || depth * speed > DV_LIMIT
}

/// Where a leg meets the water: the point at height `surface` on the chain ankle, knee, hip
/// (world), and the leg's radius there; `None` if the ankle is out of the water.
pub fn waterline(ankle: Vec3, knee: Vec3, hip: Vec3, surface: f32) -> Option<(Vec3, f32)> {
    if ankle.y >= surface {
        return None;
    }
    let cross =
        |a: Vec3, b: Vec3| a.lerp(b, ((surface - a.y) / (b.y - a.y).max(1e-4)).clamp(0.0, 1.0));
    Some(if knee.y >= surface {
        (cross(ankle, knee), SHIN_RADIUS)
    } else {
        let t = ((surface - knee.y) / (hip.y - knee.y).max(1e-4)).clamp(0.0, 1.0);
        (
            cross(knee, hip),
            SHIN_RADIUS + (THIGH_RADIUS - SHIN_RADIUS) * t,
        )
    })
}

pub struct WadePlugin;

impl Plugin for WadePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wading>()
            .add_systems(Update, legs_in_water.after(crate::body::BodySystems));
    }
}

/// The legs last frame, and the cost of the system.
#[derive(Resource, Default)]
pub struct Wading {
    last: [Option<Vec3>; 2],
    /// Seconds until each leg's next ring in the pond.
    ring_in: [f32; 2],
    busy: f64,
    frames: u32,
    /// The water at the walker's feet: depth, m.
    pub depth: f32,
    /// Each sole's wetness (left, right), 0 dry to 1 soaked: set from the depth at each
    /// footfall and while the foot stands in water, drained by a drying clock here and by the
    /// damp prints it leaves (`grit.rs`).
    pub sole: [f32; 2],
    /// Water over each sole this frame, m (0 out of it).
    pub ankle_depth: [f32; 2],
}

#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub(crate) fn legs_in_water(
    cli: Res<Cli>,
    wet_args: Option<Res<crate::wet::WetArgs>>,
    time: Res<Time<Real>>,
    walker: Res<Walker>,
    mut river: ResMut<River>,
    gpu: Option<ResMut<GpuWater>>,
    bodies: Query<&Body, With<WalkerBody>>,
    mut footfalls: MessageReader<Footfall>,
    clock: Res<PondClock>,
    mut events: ResMut<PondEvents>,
    mut state: ResMut<Wading>,
) {
    let t0 = std::time::Instant::now();
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(1e-4, 0.1)
    };
    let pond = crate::pond::pond_water(&river.bed);
    let in_pond = |p: Vec2| pond.as_ref().is_some_and(|w| w.covers(p.x, p.y, 0.0));

    // A sole dries on the game's clock and `--dry-scale` (`--wet-lapse` speeds the cloth's
    // wicking, which soles and prints do not do).
    let dry_scale = wet_args.map_or(1.0, |a| a.dry_scale);
    let dry = dt * dry_scale / (SOLE_DRY_HOURS * 3600.0);
    for s in &mut state.sole {
        *s = (*s - dry).max(0.0);
    }

    // Steps into the pond ring it; steps into any water soak the sole.
    for f in footfalls.read() {
        let p = f.pos.xz();
        let k = match f.foot {
            crate::walk::Foot::Left => 0,
            crate::walk::Foot::Right => 1,
        };
        if let Some(surface) = crate::wet::water_surface(&river, pond.as_ref(), p) {
            let depth = surface - f.pos.y;
            if depth > 0.0 {
                state.sole[k] = state.sole[k].max((depth / SOLE_SOAK).min(1.0));
            }
        }
        if let Some(w) = pond.as_ref()
            && in_pond(p)
        {
            let depth = w.level - f.pos.y;
            if depth > 0.01 {
                events.push(PondEvent {
                    at: p,
                    time: clock.0,
                    strength: (0.35 + 0.8 * depth).min(0.8),
                    kind: PondEventKind::Plop,
                });
            }
        }
    }

    let mut legs = [Leg::default(); 2];
    let pose = bodies
        .iter()
        .next()
        .filter(|_| walker.active())
        .and_then(|b| b.pose.as_ref().map(|p| (b, p)));
    state.depth = 0.0;
    if let Some((body, pose)) = pose {
        let b = &body.skeleton.b;
        for s in 0..2 {
            let at = |j: usize| pose.world.point(pose.model[j].p);
            let (hip, knee, ankle) = (at(b.thigh[s]), at(b.shin[s]), at(b.foot[s]));
            let surface = crate::wet::water_surface(&river, pond.as_ref(), ankle.xz());
            // A foot standing in water keeps its sole soaked.
            state.ankle_depth[s] = surface.map_or(0.0, |w| (w - (ankle.y - ANKLE)).max(0.0));
            if state.ankle_depth[s] > SOLE_SOAK {
                state.sole[s] = 1.0;
            }
            let Some((point, radius)) = surface.and_then(|s| waterline(ankle, knee, hip, s)) else {
                state.last[s] = None;
                continue;
            };
            let depth = surface.unwrap_or(0.0) - ankle.y;
            state.depth = state.depth.max(depth);
            let vel = state.last[s].map_or(Vec3::ZERO, |l| (point - l) / dt);
            state.last[s] = Some(point);
            if in_pond(point.xz()) {
                // A moving leg sends a train of rings; a still one none.
                state.ring_in[s] -= dt;
                if vel.xz().length() > 0.15 && state.ring_in[s] <= 0.0 {
                    state.ring_in[s] = POND_WAKE_EVERY;
                    events.push(PondEvent {
                        at: point.xz(),
                        time: clock.0,
                        strength: (0.12 + 0.2 * vel.xz().length()).min(0.35),
                        kind: PondEventKind::Plop,
                    });
                }
                continue;
            }
            // Fades in over the first 3 cm of water, so a foot touching a riffle does not
            // stamp a full leg into it.
            let on = (depth / 0.03).clamp(0.0, 1.0);
            legs[s] = Leg {
                x: point.x,
                z: point.z,
                radius,
                vx: vel.x.clamp(-3.0, 3.0),
                vz: vel.z.clamp(-3.0, 3.0),
                on,
            };
        }
    } else {
        state.last = [None; 2];
        state.ankle_depth = [0.0; 2];
    }
    if river.sim.legs != legs {
        river.sim.legs = legs;
        if let Some(mut gpu) = gpu {
            gpu.params.set_legs(&legs);
        }
    }
    state.busy += t0.elapsed().as_secs_f64();
    state.frames += 1;
    if state.frames.is_multiple_of(600) {
        debug!(
            "wade: {:.4} ms a frame (mean of 600), depth {:.2} m",
            state.busy * 1e3 / 600.0,
            state.depth
        );
        state.busy = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knee_deep_halves_the_pace_and_mid_thigh_stops() {
        assert!((pace(0.0) - 1.0).abs() < 1e-6);
        assert!((pace(KNEE) - 0.5).abs() < 1e-6);
        assert!(!too_deep(0.3, 0.5));
        assert!(too_deep(0.7, 0.0));
        // Shallow but fast: 0.4 m at 1.6 m/s is past the footing limit.
        assert!(too_deep(0.4, 1.6));
    }

    #[test]
    fn the_waterline_climbs_from_shin_to_thigh() {
        let (ankle, knee, hip) = (
            Vec3::new(0.0, 0.1, 0.0),
            Vec3::new(0.0, 0.5, 0.05),
            Vec3::new(0.0, 0.92, 0.0),
        );
        assert!(waterline(ankle, knee, hip, 0.05).is_none());
        let (p, r) = waterline(ankle, knee, hip, 0.3).unwrap();
        assert!((p.y - 0.3).abs() < 1e-5 && (r - SHIN_RADIUS).abs() < 1e-6);
        let (p, r) = waterline(ankle, knee, hip, 0.7).unwrap();
        assert!((p.y - 0.7).abs() < 1e-5 && r > SHIN_RADIUS && r < THIGH_RADIUS);
    }

    /// A standing leg in the current parts it: slack water behind the leg, the flow running
    /// on past its sides, and foam round the leg and in its lee.
    #[test]
    fn a_leg_in_the_current_leaves_a_wake() {
        let bed = crate::bed::Bed::flat_basin(64, 32, 0.0625);
        let mut sim = crate::sim::Sim::new(
            &bed,
            crate::sim::Inflow {
                level: 0.3,
                speed: 0.6,
            },
        );
        sim.h.iter_mut().for_each(|h| *h = 0.3);
        sim.u.iter_mut().for_each(|u| *u = 0.6);
        let (cx, cz) = (2.0, 1.0);
        sim.legs[0] = Leg {
            x: cx,
            z: cz,
            radius: SHIN_RADIUS,
            vx: 0.0,
            vz: 0.0,
            on: 1.0,
        };
        for _ in 0..600 {
            sim.step(1.0 / 120.0);
        }
        let cell = |x: f32, z: f32| ((x / sim.dx) as usize, (z / sim.dx) as usize);
        let speed = |x: f32, z: f32| {
            let (i, k) = cell(x, z);
            sim.cell_velocity(i, k).0
        };
        let behind = speed(cx + 0.15, cz);
        let side = speed(cx + 0.15, cz + 0.4);
        // The foam round the leg and in its lee.
        let (i, k) = cell(cx, cz);
        let mut foam = 0.0f32;
        for kk in k - 4..=k + 4 {
            for ii in i - 4..=i + 8 {
                foam = foam.max(sim.foam[kk * sim.nx + ii]);
            }
        }
        println!("behind {behind:.3} m/s, beside {side:.3} m/s, foam at the leg {foam:.2}");
        assert!(
            behind < 0.6 * side,
            "no wake: {behind} behind, {side} beside"
        );
        assert!(foam > 0.2, "no foam at the leg: {foam}");
    }

    /// Prints the settled river's depth and speed across the stream every half meter, to pick
    /// wading lines: `cargo test --release wade_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn wade_probe() {
        use crate::bed::Bed;
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let lib = crate::rocks::RockLibrary::load(&crate::assets_dir()).unwrap();
        let rocks = crate::rocks::step_pool_layout(&lib, &bed, crate::SEED);
        crate::rocks::press(&mut bed, &lib, &rocks);
        let mut sim = crate::sim::Sim::new(
            &bed,
            crate::sim::Inflow {
                level: bed.inflow_level,
                speed: 0.9,
            },
        );
        for _ in 0..6000 {
            sim.step(1.0 / 120.0);
        }
        let shape = Bed::shape();
        for xi in 0..48 {
            let x = 0.5 + xi as f32 * 0.5;
            let c = shape.center_z(x);
            let mut line = format!("x {x:5.1} (center z {c:4.2}):");
            for zi in -6..=6 {
                let z = c + zi as f32 * 0.25;
                let (i, k) = ((x / sim.dx) as usize, (z / sim.dx) as usize);
                if k >= sim.nz {
                    continue;
                }
                let h = sim.h[k * sim.nx + i];
                let (u, w) = sim.cell_velocity(i, k);
                let v = (u * u + w * w).sqrt();
                line += &format!(" {:2.0}/{:3.1}", h * 100.0, v);
            }
            println!("{line}");
        }
        if let Some(w) = crate::pond::pond_water(&bed) {
            let (c, _) = crate::pond::pond_center(&bed).unwrap();
            println!("pond center {c:?} level {:.2}", w.level);
            // The pond's water, row by row: depth in decimeters ('.' dry).
            for zi in 0..24 {
                let z = c.z - 3.0 + zi as f32 * 0.25;
                let mut line = format!("z {z:5.2}: ");
                for xi in 0..32 {
                    let x = c.x - 4.0 + xi as f32 * 0.25;
                    if w.covers(x, z, 0.0) {
                        let inside =
                            (0.0..bed.length()).contains(&x) && (0.0..bed.width()).contains(&z);
                        let floor = if inside {
                            bed.sample_top(x, z)
                        } else {
                            crate::trees::ground_at(&bed, &noise, x, z)
                        };
                        let d = w.level - floor;
                        line += &format!("{}", ((d * 10.0).round() as i32).clamp(0, 9));
                    } else {
                        line.push('.');
                    }
                }
                println!("{line}  (x from {:.2})", c.x - 4.0);
            }
        }
    }
}
