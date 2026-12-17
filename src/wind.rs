//! One wind for the whole garden. A prevailing breeze blows down the valley, and gust fronts ride
//! on it at the wind's own speed, so a gust is a patch of stronger air you can watch cross the
//! lawn, reach the trees and pass. Everything that moves in the wind samples this one field: the
//! grass, sakura, maples, pine, bamboo and clipped shrubs through `assets/shaders/wind_sway.wesl`,
//! the petals through `assets/shaders/petals_wind.wgsl`, the furin through `chime::wind`, and the
//! leaf sounds through `Wind::gust_at`. `docs/research/2026-12-16-wind.md` has the reasoning.
//!
//! The field is a pure function of position and of how far the air has moved, which is the
//! clock times the mean speed, so the CPU and the shaders compute the same numbers from the same
//! clock and nothing is simulated. Its parts:
//!
//! - The breeze: two long swells (256 m and 64 m) carried downwind, so the garden breathes
//!   between 0.2 and 1 of the mean speed every half minute or so.
//! - Gust fronts: one candidate front in every `FRONT_SPACING` meters of air. Each has its own
//!   strength (some are barely there, the strong ones come in a gusty spell every two minutes),
//!   a lateral center and width (a gust is 25 to 50 m across, not an endless line), a sharp
//!   leading edge (it arrives in about a second and a half) and a long tail (it dies over 2.5 to
//!   6 s). Its middle runs a few meters ahead of its flanks, as a gust front bows.
//!
//! Gusts move at the mean wind speed: Taylor's frozen-turbulence hypothesis, which holds while
//! the gusts are smaller than about half the mean flow's speed.
//!
//! The audio: `audio::drive_rustle` reads `Res<Wind>` and sets each tree's gain from the gust at
//! its crown on the wind's own clock, so the rustle swells as each front reaches each crown.

use bevy::{mesh::VertexAttributeValues, platform::collections::HashSet, prelude::*};

use crate::trees::SwayMaterial;

/// The prevailing breeze: down the valley, the way the river runs, a touch toward the far bank.
/// The petals and the clouds drift the same way.
pub const DIRECTION: Vec2 = Vec2::new(0.975, 0.221);
/// Mean wind speed among the trees, m/s: a light breeze (Beaufort 2) at 2 to 4 m above the
/// ground, and the speed the gust fronts travel at.
pub const SPEED: f32 = 2.4;
/// Meters of air between candidate gust fronts. With fronts that miss a spot sideways or are too
/// weak to see, a spot gets 2 to 4 clear gusts a minute.
pub const FRONT_SPACING: f32 = 16.0;
/// How much a full gust adds to the breeze, in units of the mean speed: a gust factor of about
/// two, usual for light wind near the ground.
pub const GUST_GAIN: f32 = 1.6;
/// Fronts in one cycle of the pattern. The air's travel wraps at `FRONT_SPACING * FRONTS`, 8.64
/// km: exactly an hour at the mean speed, the period Bevy wraps the shaders' clock at
/// (`globals.time`). So the shaders work the drift out from their own clock, no material has to
/// change from frame to frame, and the hourly wrap is seamless.
const FRONTS: u32 = 540;
const PERIOD: f64 = FRONT_SPACING as f64 * FRONTS as f64;
// To within a millimeter: 2.4 is not exact in f32.
const _: () = assert!((PERIOD - SPEED as f64 * WRAP) * (PERIOD - SPEED as f64 * WRAP) < 1e-6);
/// The shaders' clock wraps at this many seconds (Bevy's default `Time` wrap period).
const WRAP: f64 = 3600.0;
/// The breeze's swells, meters; both divide `PERIOD`, so the wrap is seamless.
const SWELL_LONG: f32 = 240.0;
const SWELL_SHORT: f32 = 64.0;
/// Where the fronts' lateral centers scatter about, meters across the wind, and how far.
const LATERAL_CENTER: f32 = 2.0;
const LATERAL_SPREAD: f32 = 36.0;
/// Meters a front's middle runs ahead of its flanks.
const BOW: f32 = 3.0;
/// The leading edge's width, meters: a gust arrives over about RISE / SPEED seconds.
const RISE: f32 = 3.5;
/// Fronts in a gusty spell: strength swells and slackens over this many fronts (it divides
/// `FRONTS`).
const SPELL: f32 = 20.0;

/// The shared wind. Its clock is the shaders' own (`Time::elapsed_secs_wrapped`, which Bevy
/// hands the shaders as `globals.time`), except in scripted runs, where it steps 1/60 s a frame
/// so a sequence of shots is repeatable, and `feed_sway` hands it to the materials.
#[derive(Resource, Clone, Debug, Default)]
pub struct Wind {
    t: f64,
    scripted: bool,
}

// `gust_at`, `breeze_at` and `velocity_at` are the public face of the field for the audio lane
// (see the module notes); nothing in this lane calls them yet.
#[allow(dead_code)]
impl Wind {
    /// Seconds on the wind's clock, wrapped hourly as Bevy wraps the shaders' time.
    pub fn time(&self) -> f32 {
        self.t.rem_euclid(WRAP) as f32
    }

    /// Seconds on the wind's clock, for `chime::wind` and `gust_field` (the field repeats each
    /// hour, so wrapped or not gives the same wind).
    pub fn seconds(&self) -> f32 {
        self.t as f32
    }

    /// How far the air has carried the gust pattern, meters, wrapped.
    pub fn drift(&self) -> f32 {
        drift(self.t)
    }

    /// How hard a gust is blowing at `p`, 0 (none) to 1 (the core of the strongest front). The
    /// height of `p` is ignored: the field is the same at every height.
    pub fn gust_at(&self, p: Vec3) -> f32 {
        gust(p.xz(), self.drift())
    }

    /// The breeze under the gusts at `p`, 0.2 to 1 of the mean speed.
    pub fn breeze_at(&self, p: Vec3) -> f32 {
        breeze(p.xz(), self.drift())
    }

    /// The wind at `p`, m/s: downwind at the mean speed times the breeze plus the gust, and a
    /// little sideways where a gust's air spills out past its core.
    pub fn velocity_at(&self, p: Vec3) -> Vec3 {
        velocity(p.xz(), self.drift())
    }

    /// The two vectors the sway shader reads: (direction x, mean speed, direction z, clock) and
    /// (drift, front spacing, gust gain, and in scripted runs the step a frame, when the clock
    /// here overrides the shader's own; 0 otherwise).
    pub fn uniforms(&self) -> (Vec4, Vec4) {
        (
            Vec4::new(DIRECTION.x, SPEED, DIRECTION.y, self.time()),
            Vec4::new(
                self.drift(),
                FRONT_SPACING,
                GUST_GAIN,
                if self.scripted {
                    crate::ripple::SCRIPTED_STEP
                } else {
                    0.0
                },
            ),
        )
    }
}

fn drift(t: f64) -> f32 {
    (t * SPEED as f64).rem_euclid(PERIOD) as f32
}

/// How far the air has carried the gust pattern after `t` seconds, meters, wrapped.
pub fn drift_at(t: f32) -> f32 {
    drift(t as f64)
}

/// The PCG hash (Jarzynski and Olano, 2020), as the shaders have it.
fn pcg(v: u32) -> u32 {
    let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// A hash to [0, 1), exact in f32 so the shaders get the same value.
fn unit(h: u32) -> f32 {
    (h & 0x00FF_FFFF) as f32 / 16_777_216.0
}

/// Downwind and crosswind coordinates of a ground point, meters.
fn frame(p: Vec2) -> (f32, f32) {
    let across = Vec2::new(-DIRECTION.y, DIRECTION.x);
    (p.dot(DIRECTION), p.dot(across))
}

/// The breeze at `p` for a given drift, 0.2 to 1.
pub fn breeze(p: Vec2, drift: f32) -> f32 {
    let (s, q) = frame(p);
    let u = s - drift;
    let tau = std::f32::consts::TAU;
    0.6 + 0.25 * (u * tau / SWELL_LONG + 0.7).sin() + 0.15 * (u * tau / SWELL_SHORT + q * 0.09).sin()
}

/// One front's share at a point `x` meters downwind of its line (negative: it has passed) and
/// `dq` meters across from its middle, and the sideways push of its spilling air.
struct Front {
    gust: f32,
    spill: f32,
}

fn front(k: i32, u: f32, q: f32) -> Front {
    let n = k.rem_euclid(FRONTS as i32) as u32;
    let h = pcg(n.wrapping_mul(4).wrapping_add(0x51ED));
    let r = |j: u32| unit(pcg(h.wrapping_add(j)));
    let spell = 0.75 + 0.25 * (n as f32 * std::f32::consts::TAU / SPELL + 1.0).sin();
    // One front in seven is too weak to see; the rest range up to full strength.
    let strength = ((r(0) - 0.15) / 0.85).max(1e-6).sqrt() * spell;
    let center = (k as f32 + 0.25 + 0.5 * r(1)) * FRONT_SPACING;
    let middle = LATERAL_CENTER + (r(2) - 0.5) * LATERAL_SPREAD;
    let half = 12.0 + 14.0 * r(3);
    let tail = 6.0 + 9.0 * r(4);
    let dq = (q - middle) / half;
    let side = (-dq * dq).exp();
    let x = u - center + BOW * side;
    let along = if x > 0.0 {
        (-(x / RISE) * (x / RISE)).exp()
    } else {
        (x / tail).exp()
    };
    let g = strength * along * side;
    Front {
        gust: g,
        spill: 0.25 * g * dq,
    }
}

/// Sums the fronts that can reach `p`: the one in its own stretch of air, the one behind it
/// (whose leading edge may be arriving) and the three ahead (whose tails may still be passing).
/// Stopping at two ahead let the gust jump by up to 0.07 where a stretch of air ends; with three
/// the jump is under 0.025.
fn fronts(p: Vec2, drift: f32) -> (f32, f32) {
    let (s, q) = frame(p);
    let u = s - drift;
    let k0 = (u / FRONT_SPACING).floor() as i32;
    let (mut calm, mut spill) = (1.0f32, 0.0f32);
    for k in k0 - 1..=k0 + 3 {
        let f = front(k, u, q);
        calm *= 1.0 - f.gust;
        spill += f.spill;
    }
    (1.0 - calm, spill)
}

/// How hard a gust is blowing at `p` for a given drift, 0 to 1.
pub fn gust(p: Vec2, drift: f32) -> f32 {
    fronts(p, drift).0
}

/// The wind at `p` for a given drift, m/s.
pub fn velocity(p: Vec2, drift: f32) -> Vec3 {
    let (g, spill) = fronts(p, drift);
    let b = breeze(p, drift);
    let along = DIRECTION * SPEED * (b + GUST_GAIN * g);
    let across = Vec2::new(-DIRECTION.y, DIRECTION.x) * SPEED * spill;
    let v = along + across;
    Vec3::new(v.x, 0.0, v.y)
}

/// The gust at `p` at `t` seconds on the virtual clock, for the tests.
#[cfg(test)]
pub fn gust_field(p: Vec2, t: f32) -> f32 {
    gust(p, drift(t as f64))
}

/// Advances the wind's clock. Shots and checks step it 1/60 s a frame so they repeat; a bench
/// keeps the real clock, so it measures the frame a player gets, with no material touched.
pub fn blow(time: Res<Time>, cli: Res<crate::Cli>, mut wind: ResMut<Wind>) {
    wind.scripted = cli.scripted() && cli.bench.is_none();
    if wind.scripted {
        wind.t += crate::ripple::SCRIPTED_STEP as f64;
    } else {
        wind.t = time.elapsed_secs_wrapped() as f64;
    }
}

/// In scripted runs, gives every swaying material this frame's clock. Otherwise the shaders run
/// on their own clock and no material changes: touching every swaying material each frame cost
/// about 7 ms of CPU a frame (`docs/research/2026-12-16-wind.md`).
pub fn feed_sway(wind: Res<Wind>, mut materials: ResMut<Assets<SwayMaterial>>) {
    if !wind.scripted {
        return;
    }
    let (air, field) = wind.uniforms();
    let ids: Vec<_> = materials.ids().collect();
    for id in ids {
        if let Some(mut m) = materials.get_mut(id) {
            m.extension.air = air;
            m.extension.field = field;
        }
    }
}

/// How a plant moves in the wind, by kind; the sway shader's `plant` vector.
#[derive(Clone, Copy, Debug)]
pub struct Plant {
    /// Meters the tips move per unit of wind (trees), or the bend per unit (grass, a share of
    /// the blade's height), or the mound's lean at its top (shrubs).
    pub bend: f32,
    /// Meters of leaf flutter.
    pub flutter: f32,
    /// What it is: trees and bamboo, grass, or a clipped shrub.
    pub kind: PlantKind,
    /// Seconds the trunk and limbs lag the gust that reaches the twigs.
    pub lag: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlantKind {
    Tree = 0,
    Grass = 1,
    Shrub = 2,
}

impl Plant {
    pub fn uniform(self) -> Vec4 {
        Vec4::new(self.bend, self.flutter, self.kind as u32 as f32, self.lag)
    }

    /// The sakura and the maples, as they swayed before: 5 cm at the twig tips in the breeze.
    pub const BROADLEAF: Plant = Plant {
        bend: 0.05,
        flutter: 0.05,
        kind: PlantKind::Tree,
        lag: 1.2,
    };
    /// The pine's pads are stiff and heavy: they move about two thirds as far, and flutter less.
    pub const PINE: Plant = Plant {
        bend: 0.034,
        flutter: 0.022,
        kind: PlantKind::Tree,
        lag: 1.6,
    };
    /// Bamboo culms are light and whippy (their flex reaches 2 at the tips): they answer a gust
    /// at once, and their leaf fans flutter hard.
    pub const BAMBOO: Plant = Plant {
        bend: 0.05,
        flutter: 0.06,
        kind: PlantKind::Tree,
        lag: 0.6,
    };
    /// Susuki (`susuki.rs`): tall grass on the tree shader, half again as far as a twig tip and
    /// as quick as the meadow grass.
    pub const SUSUKI: Plant = Plant {
        bend: 0.075,
        flutter: 0.075,
        kind: PlantKind::Tree,
        lag: 0.3,
    };
    /// Meadow grass: a blade leans about 6 degrees in the average breeze and 45 to 55 in a full
    /// gust, and pales where a gust lays it over (`wind_sway.wesl`).
    pub const GRASS: Plant = Plant {
        bend: 0.25,
        flutter: 0.02,
        kind: PlantKind::Grass,
        lag: 0.3,
    };
    /// Clipped azalea and box: the mass leans a centimeter at most at its top, and the outer
    /// leaves rock on their twigs, a few millimeters at their edges.
    pub const SHRUB: Plant = Plant {
        bend: 0.008,
        flutter: 0.005,
        kind: PlantKind::Shrub,
        lag: 0.8,
    };

    /// The plant a glTF material belongs to, from its asset path.
    pub fn for_path(path: &str) -> Plant {
        let path = path.replace('\\', "/");
        if path.contains("pine/") {
            Self::PINE
        } else if path.contains("bamboo/") {
            Self::BAMBOO
        } else if path.contains("karikomi/") {
            Self::SHRUB
        } else {
            Self::BROADLEAF
        }
    }
}

/// The karikomi meshes already given wind data.
#[derive(Resource, Default)]
pub struct ShrubWind {
    done: HashSet<AssetId<Mesh>>,
}

/// Gives the karikomi's leaf cards and flowers the wind attribute their Blender build lacks, so
/// `trees::sway_trees` makes them sway. Each card or flower (a connected piece of the mesh;
/// a card's two back-to-back faces are joined by where they sit) gets one phase, a looseness, and
/// for each of its vertices a lever, -1 to 1, along a random axis through its middle: the shader
/// rocks the piece about that axis, so a leaf tilts and catches the light while its middle, and
/// the mound under it, stay put. The shell and the twigs get nothing and stand still.
pub fn wind_shrubs(
    mut state: ResMut<ShrubWind>,
    assets: Res<AssetServer>,
    found: Query<(
        &bevy::gltf::GltfMaterialName,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (name, mesh, mat) in &found {
        let loose = match name.0.as_str() {
            "ShrubLeaves" => 0.6,
            "ShrubFlowers" => 1.0,
            _ => continue,
        };
        if state.done.contains(&mesh.0.id()) {
            continue;
        }
        let Some(path) = assets.get_path(mat.0.id()) else {
            continue;
        };
        if !path.to_string().replace('\\', "/").contains("karikomi/") {
            continue;
        }
        let Some(mut m) = meshes.get_mut(&mesh.0) else {
            continue;
        };
        state.done.insert(mesh.0.id());
        if m.contains_attribute(crate::trees::ATTRIBUTE_WIND) {
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(indices) = m.indices() else {
            continue;
        };
        let indices: Vec<usize> = indices.iter().collect();
        let wind = piece_wind(positions, &indices, loose);
        m.insert_attribute(crate::trees::ATTRIBUTE_WIND, wind);
    }
}

/// The wind attribute for a mesh of loose pieces: (looseness, phase, lever, 1) per vertex.
pub fn piece_wind(positions: &[[f32; 3]], indices: &[usize], loose: f32) -> Vec<[f32; 4]> {
    let n = positions.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for tri in indices.chunks_exact(3) {
        let a = root(&mut parent, tri[0]);
        for &v in &tri[1..] {
            let b = root(&mut parent, v);
            if a != b {
                parent[b] = a;
            }
        }
    }
    // Each piece's middle and size.
    let mut sum = vec![(Vec3::ZERO, 0u32); n];
    for (i, p) in positions.iter().enumerate() {
        let r = root(&mut parent, i);
        sum[r].0 += Vec3::from(*p);
        sum[r].1 += 1;
    }
    let mut reach = vec![0.0f32; n];
    for (i, p) in positions.iter().enumerate() {
        let r = root(&mut parent, i);
        let c = sum[r].0 / sum[r].1 as f32;
        reach[r] = reach[r].max(c.distance(Vec3::from(*p)));
    }
    (0..n)
        .map(|i| {
            let r = root(&mut parent, i);
            let c = sum[r].0 / sum[r].1 as f32;
            // Seeded by where the piece sits, rounded, so a card's front and back faces (which
            // share their corners but not their vertices) rock as one.
            let q = (c * 2000.0).round();
            let h = pcg(pcg(pcg(q.x as i32 as u32) ^ q.y as i32 as u32) ^ q.z as i32 as u32);
            let phase = unit(h);
            let axis = Vec3::new(
                unit(pcg(h ^ 1)) - 0.5,
                unit(pcg(h ^ 2)) - 0.5,
                unit(pcg(h ^ 3)) - 0.5,
            )
            .normalize_or(Vec3::X);
            let lever = (Vec3::from(positions[i]) - c).dot(axis) / reach[r].max(1e-5);
            let looseness = loose * (0.55 + 0.45 * unit(pcg(h ^ 4)));
            [looseness, phase, lever.clamp(-1.0, 1.0), 1.0]
        })
        .collect()
}

pub struct WindPlugin;

impl Plugin for WindPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wind>()
            .init_resource::<ShrubWind>()
            .add_systems(First, blow)
            .add_systems(
                Update,
                (
                    wind_shrubs.before(crate::trees::sway_trees),
                    feed_sway.after(crate::trees::sway_trees),
                    crate::petals::feel_wind,
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At one spot over ten minutes, the gust stays in 0..1, blows hard only part of the time,
    /// and comes as distinct swells a few times a minute rather than a constant push.
    #[test]
    fn gusts_come_and_go() {
        for p in [
            Vec2::new(4.0, 12.0),
            Vec2::new(12.0, 4.0),
            Vec2::new(20.0, -6.0),
        ] {
            let (mut hard, mut swells, mut was_hard, mut peak) = (0, 0, false, 0.0f32);
            let steps = 60_000;
            for i in 0..steps {
                let g = gust_field(p, i as f32 * 0.01);
                assert!((0.0..=1.0).contains(&g), "gust {g}");
                peak = peak.max(g);
                let is_hard = g > 0.4;
                if is_hard {
                    hard += 1;
                }
                if is_hard && !was_hard {
                    swells += 1;
                }
                was_hard = is_hard;
            }
            let share = hard as f32 / steps as f32;
            println!(
                "at {p}: peak {peak:.2}, hard {:.0}% of the time, {:.1} swells a minute",
                share * 100.0,
                swells as f32 / 10.0
            );
            assert!((0.04..0.35).contains(&share), "hard {share}");
            assert!(
                (1.0..10.0).contains(&(swells as f32 / 10.0)),
                "{swells} swells in ten minutes"
            );
        }
    }

    /// A gust is a front that travels: the peak that passes one spot reaches a spot 12 m
    /// downwind 5 s later, at the mean wind speed.
    #[test]
    fn fronts_travel_downwind_at_the_wind_speed() {
        let a = Vec2::new(2.0, 4.0);
        let b = a + DIRECTION * 12.0;
        let series = |p: Vec2| -> Vec<f32> {
            (0..12_000)
                .map(|i| gust_field(p, i as f32 * 0.05))
                .collect()
        };
        let (sa, sb) = (series(a), series(b));
        // The lag (in 0.05 s steps) that best lines the two up.
        let best = (0..200)
            .max_by(|&x, &y| {
                let c = |lag: usize| -> f32 {
                    sa.iter()
                        .zip(sb.iter().skip(lag))
                        .map(|(p, q)| p * q)
                        .sum()
                };
                c(x).total_cmp(&c(y))
            })
            .unwrap();
        let seconds = best as f32 * 0.05;
        println!("best lag {seconds:.2} s");
        assert!(
            (seconds - 12.0 / SPEED).abs() < 0.3,
            "lag {seconds} s, expected {}",
            12.0 / SPEED
        );
    }

    /// The pattern repeats each hour, as the shaders' clock does, so the hourly wrap is
    /// seamless.
    #[test]
    fn the_hour_wraps_seamlessly() {
        let p = Vec2::new(7.0, 3.0);
        for t in [0.0f32, 0.5, 17.0, 600.0] {
            let (a, b) = (gust_field(p, t), gust_field(p, t + 3600.0));
            assert!((a - b).abs() < 2e-3, "{a} vs {b} at {t}");
        }
    }

    /// The air's travel wraps without a seam: just before and after the wrap the field is the
    /// same as an unwrapped run would give.
    #[test]
    fn the_wrap_is_seamless() {
        let p = Vec2::new(7.0, 3.0);
        for d in [-0.5f32, -0.1, 0.0, 0.1, 0.5] {
            let before = gust(p, PERIOD as f32 + d);
            let after = gust(p, d);
            assert!((before - after).abs() < 2e-3, "{before} vs {after} at {d}");
            let (bb, ba) = (breeze(p, PERIOD as f32 + d), breeze(p, d));
            assert!((bb - ba).abs() < 2e-3, "breeze {bb} vs {ba}");
        }
    }

    /// Prints where the karikomi stand and the gust there over a minute, for picking views of
    /// them: `cargo test shrub_scan -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn shrub_scan() {
        let mut bed = crate::bed::Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        for (at, variant, r, _) in crate::scenery::karikomi_spots(&bed) {
            let peak = (0..600)
                .map(|i| gust_field(at.xz(), i as f32 * 0.1))
                .fold(0.0f32, f32::max);
            println!("karikomi {variant} at {at} r {r:.2}, peak gust in a minute {peak:.2}");
        }
    }

    /// A card's two faces rock together, and its middle stays still.
    #[test]
    fn a_card_rocks_about_its_middle() {
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let mut positions = corners.to_vec();
        positions.extend(corners.iter().rev());
        let indices = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
        let w = piece_wind(&positions, &indices, 1.0);
        // Vertex 0 and vertex 7 are the same corner on the two faces.
        assert_eq!(w[0], w[7]);
        assert_eq!(w[1][1], w[6][1]);
        let mean: f32 = w[..4].iter().map(|v| v[2]).sum::<f32>() / 4.0;
        assert!(mean.abs() < 1e-5, "lever mean {mean}");
    }
}
