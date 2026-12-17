//! The koi in the pond (`pond.rs`): seven fish of five varieties. Their bodies are built in
//! `koi_mesh.rs`; this file decides where they swim and how their spines bend.
//!
//! Each fish is a small agent (`Fish`) stepped every frame, all of them held in the `Shoal`
//! resource so the steering can see its neighbors and the tests can run it without a GPU or a
//! window. The numbers come from `.scratch/koi-research/behavior.md` (cited below as "research")
//! and are, in the main, design values for a pond fish of 0.34 m: that note found no koi
//! measurements for most of them, so they are ours to tune.
//!
//! * Calm swimming is a loose shoal: separation, alignment and cohesion over the three nearest
//!   neighbors, a wandering waypoint, and burst-and-coast kicks.
//! * A `Plop` in `ripple::PondEvents` starts the startle state machine: latency, C-start, burst,
//!   scatter, recovery, with habituation and, once the fish are used to it, curiosity.
//! * The body motion is a traveling wave down the joint chain of `koi_rig` plus the bend of
//!   the turn and the C-bend of an escape.

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;

use crate::bed::{Bed, Rng, Terrace, smoothstep};
use crate::koi_rig::{JOINT_X, JOINTS, KOI_LENGTH, KoiJoints, KoiVariety, SNOUT_X, spawn_joints};
use crate::pond::{PondFrame, world};
use crate::ripple::{PondEvent, PondEventKind, PondEvents};

pub const KOI: usize = 7;

pub struct KoiPlugin;

impl Plugin for KoiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (pebbles, swim).chain());
    }
}

/// Marks a koi entity and says which fish of the `Shoal` drives it.
#[derive(Component)]
pub struct Koi(pub usize);

// ---------------------------------------------------------------------------------------------
// Constants. BL is the body length the research note uses; speeds are in meters a second.
// ---------------------------------------------------------------------------------------------

/// Body length of the research note, meters.
const BL: f32 = 0.34;
/// Half the depth of the body, meters: the back is this far above the body's axis.
const HALF_HEIGHT: f32 = 0.045;
/// Distance the belly keeps from the floor, meters (brief: at least 3 cm).
const FLOOR_GAP: f32 = 0.03;
/// Extra room for the nose and tail to dip when the fish pitches (about 11 degrees of 0.16 m).
const PITCH_ROOM: f32 = 0.03;
/// How far under the surface the axis stays when mouthing, meters: the nose breaks the surface
/// because the fish pitches up.
const MOUTH_DEPTH: f32 = 0.04;
/// Largest pitch, radians.
const PITCH_MAX: f32 = 0.25;

/// The longest simulation step, seconds: a longer frame is split into equal steps.
const STEP: f32 = 1.0 / 60.0;

// Shoal (research, parameter table): radii in meters (BL x 0.34) and weights.
const SEP_R: f32 = 0.8 * BL;
const SEP_W: f32 = 2.0;
const ALIGN_R: f32 = 3.0 * BL;
const ALIGN_W: f32 = 0.3;
const COHESION_R: f32 = 6.0 * BL;
const COHESION_W: f32 = 0.25;
/// Pull toward the neighbors' center ramps up between these distances: the target nearest-neighbor
/// distance is 3 to 5 BL (research), so the shoal stays loose rather than collapsing.
const COHESION_FROM: f32 = 3.0 * BL;
const COHESION_FULL: f32 = 5.0 * BL;
/// Weight of the wandering waypoint (the fish's own heading counts 1).
const WAYPOINT_W: f32 = 0.5;
/// Heading noise held between kicks, radians: Calovi's 20 degrees, which the research note
/// adopts; ours is a uniform spread of about that size.
const WANDER: f32 = 0.35;

// Walls. `clearance` is the distance to the rim stones; range and comfort are research values
// (1.5 BL and 0.7 BL).
const WALL_RANGE: f32 = 1.5 * BL;
const WALL_COMFORT: f32 = 0.7 * BL;
/// The nearest a fish may come to the rim, whatever happens: the bowl is shallow there.
const WALL_HARD: f32 = 0.15;

// Kicks (burst-and-coast). Research: kick period 1.5 to 3 s, glide decay tau 1.5 s; the peak
// speed is chosen so the mean speed lands in the 0.3 to 0.7 BL/s cruise band.
const KICK_PERIOD: (f32, f32) = (1.6, 3.0);
const KICK_PEAK: (f32, f32) = (0.20, 0.34);
const KICK_BURST: f32 = 0.45;
const GLIDE_TAU: f32 = 1.5;
/// Speed limit in normal swimming, BL/s (research).
const SPEED_LIMIT: f32 = 1.5;
/// Cruise depth below the surface, meters (brief).
const CRUISE_DEPTH: (f32, f32) = (0.12, 0.25);
/// Minimum turning radius at cruise, meters: 0.5 BL (research).
const TURN_RADIUS: f32 = 0.5 * BL;

// Startle (research, "Startle state machine").
const LATENCY: (f32, f32) = (0.02, 0.06);
const C_START: f32 = 0.04;
const C_ANGLE: (f32, f32) = (40.0 * PI / 180.0, 70.0 * PI / 180.0);
/// Escape heading noise, radians (20 to 30 degrees).
const ESCAPE_NOISE: f32 = 0.45;
/// Habituation: each plop heard multiplies the response by this, down to the floor.
const HAB_STEP: f32 = 0.75;
const HAB_FLOOR: f32 = 0.1;
/// Seconds to recover fully from the floor (about 10 minutes).
const HAB_RECOVER: f32 = 600.0;
/// Neighbors within this many meters (3 BL) can catch a fleeing fish's startle.
const CASCADE_R: f32 = 3.0 * BL;
const CASCADE_P: f32 = 0.7;
/// Seconds a fish remembers where a plop fell.
const MEMORY: f32 = 150.0;
/// Chance a second, per unit of curiosity, that a recovered fish goes to look.
const CURIOSITY: f32 = 0.03;

// Surface mouthing: each fish rises every 70 to 130 s, so the pond sees about four a minute.
const RISE_EVERY: (f32, f32) = (70.0, 130.0);
const RISE_LEN: (f32, f32) = (3.0, 4.0);
/// Fastest the axis moves when it follows a set depth profile, m/s.
const DEPTH_RATE: f32 = 0.2;

// Body wave: wavelength one body length (research).
const WAVE_K: f32 = TAU;
/// How much more than the path's own curvature a turning body bends, for legibility.
const BEND_GAIN: f32 = 1.2;

// Begging. Garden koi learn that a person at the rim means food: they come within seconds,
// crowd the water below, and mouth at the surface. A person counts once still for this long (s).
const NOTICE: f32 = 3.0;
/// Someone kneeling at the rim is noticed sooner: low and close is how food is offered.
const NOTICE_KNEELING: f32 = 1.0;
/// Chance a second that a calm fish goes to the person once noticed: most arrive in 10 s.
const BEG_RATE: f32 = 0.2;
/// How long a fish begs before it loses interest (s), and how long it stays away after.
const BEG_LEN: (f32, f32) = (25.0, 70.0);
const BEG_COOL: (f32, f32) = (15.0, 40.0);
/// Where the crowd gathers: this far inside the rim (m), and how far a person may stand from
/// that water and still be seen as at the rim (m), measured on the ground.
const BEG_IN: f32 = 0.3;
/// Begging koi side by side, noses to the person: a body is about 0.1 m across.
const BEG_SPACING: f32 = 0.18;
pub const BEG_REACH: f32 = 1.8;

/// Most pebbles the pond holds.
pub const MAX_PEBBLES: usize = 16;

fn wrap(a: f32) -> f32 {
    let a = a % TAU;
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

fn unit(h: f32) -> Vec2 {
    Vec2::new(h.cos(), h.sin())
}

/// Tail-beat frequency for a swimming speed in body lengths a second: Bainbridge (1958) gives
/// Where a begging fish wants its mouth: the water below the person (`v`, already `BEG_IN`
/// inside the rim), moved along the rim by `spot.x` and out from it by `spot.y`, kept in water
/// with room to turn.
fn beg_target(hab: &Habitat, v: Vec2, spot: Vec2) -> Vec2 {
    let inward = hab
        .inward(v)
        .try_normalize()
        .unwrap_or_else(|| (hab.center() - v).normalize_or(Vec2::X));
    let along = Vec2::new(-inward.y, inward.x);
    let t = v + along * spot.x + inward * spot.y;
    if hab.clearance(t.x, t.y) >= BEG_IN * 0.8 {
        t
    } else {
        v
    }
}

/// The water a person at `eye` would look into: walking from their feet toward the pond's
/// middle until the rim is `BEG_IN` behind; `None` unless they stand within `BEG_REACH` of it,
/// at a person's height over the water (a fly-through camera high above does not count).
pub fn rim_below(hab: &Habitat, eye: Vec3) -> Option<Vec2> {
    let above = eye.y - hab.water;
    if !(0.3..=2.4).contains(&above) {
        return None;
    }
    let p = eye.xz();
    let c = hab.center();
    let to = c - p;
    let len = to.length();
    if len < 1e-3 {
        return None;
    }
    let dir = to / len;
    let mut s = 0.0;
    while s <= len {
        let q = p + dir * s;
        if hab.clearance(q.x, q.y) >= BEG_IN {
            return (s <= BEG_REACH + BEG_IN).then_some(q);
        }
        s += 0.05;
    }
    None
}

/// V = L (3 f - 4) / 4, so f = (4 V / L + 4) / 3, clamped to 0.8 to 5 Hz (research).
pub fn tail_beat_hz(speed_bl: f32) -> f32 {
    ((4.0 * speed_bl + 4.0) / 3.0).clamp(0.8, 5.0)
}

// ---------------------------------------------------------------------------------------------
// The water the fish live in.
// ---------------------------------------------------------------------------------------------

/// A pebble lying on the floor: fish swim around it and over it.
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub at: Vec2,
    pub r: f32,
    /// Height of the top above the floor, meters.
    pub height: f32,
}

/// The basin's geometry for the fish: the open water, the level, and the floor's height on a grid.
pub struct Habitat {
    basin: Terrace,
    pub water: f32,
    nu: usize,
    nv: usize,
    floor: Vec<f32>,
}

const GRID_STEP: f32 = 0.1;
const GRID_PAD: f32 = 0.8;

impl Habitat {
    /// Samples the floor under the basin from the bed (the bowl is graded into the ground, so
    /// `ground_at` is its floor).
    pub fn build(bed: &Bed, basin: Terrace, water: f32) -> Self {
        let noise = crate::trees::land_noise();
        let nu = ((basin.len + 2.0 * GRID_PAD) / GRID_STEP).ceil() as usize + 1;
        let nv = ((basin.depth + 2.0 * GRID_PAD) / GRID_STEP).ceil() as usize + 1;
        let mut floor = Vec::with_capacity(nu * nv);
        for j in 0..nv {
            for i in 0..nu {
                let p = world(
                    &basin,
                    -GRID_PAD + i as f32 * GRID_STEP,
                    -GRID_PAD + j as f32 * GRID_STEP,
                    0.0,
                );
                floor.push(crate::trees::ground_at(bed, &noise, p.x, p.z));
            }
        }
        Self {
            basin,
            water,
            nu,
            nv,
            floor,
        }
    }

    /// The middle of the water, world x and z.
    pub fn center(&self) -> Vec2 {
        world(
            &self.basin,
            self.basin.len * 0.5,
            self.basin.depth * 0.5,
            0.0,
        )
        .xz()
    }

    /// Meters to the rim stones' line, positive inside the open water (the same shape as
    /// `PondWater::covers`).
    pub fn clearance(&self, x: f32, z: f32) -> f32 {
        self.basin.margin * 0.55 - self.basin.edge_distance(x, z)
    }

    /// The direction of steepest increase of `clearance`: into the water, zero in the middle.
    pub fn inward(&self, p: Vec2) -> Vec2 {
        let e = 0.02;
        Vec2::new(
            self.clearance(p.x + e, p.y) - self.clearance(p.x - e, p.y),
            self.clearance(p.x, p.y + e) - self.clearance(p.x, p.y - e),
        )
        .normalize_or_zero()
    }

    /// The bare floor's height at (x, z).
    pub fn floor_at(&self, x: f32, z: f32) -> f32 {
        let (u, v) = self.basin.local(x, z);
        let fu = ((u + GRID_PAD) / GRID_STEP).clamp(0.0, (self.nu - 1) as f32);
        let fv = ((v + GRID_PAD) / GRID_STEP).clamp(0.0, (self.nv - 1) as f32);
        let (i0, j0) = (fu as usize, fv as usize);
        let (i1, j1) = ((i0 + 1).min(self.nu - 1), (j0 + 1).min(self.nv - 1));
        let (tu, tv) = (fu - i0 as f32, fv - j0 as f32);
        let h = |i: usize, j: usize| self.floor[j * self.nu + i];
        let a = h(i0, j0) * (1.0 - tu) + h(i1, j0) * tu;
        let b = h(i0, j1) * (1.0 - tu) + h(i1, j1) * tu;
        a * (1.0 - tv) + b * tv
    }

    /// The floor with the pebbles on it.
    pub fn floor_with(&self, p: Vec2, obs: &[Obstacle]) -> f32 {
        let base = self.floor_at(p.x, p.y);
        let bump = obs
            .iter()
            .map(|o| {
                let d = o.at.distance(p);
                o.height * (1.0 - smoothstep(0.5 * o.r, o.r + 0.12, d))
            })
            .fold(0.0, f32::max);
        base + bump
    }

    /// The lowest and highest height for a fish's axis at `p`; `surface` lets it mouth.
    fn band(&self, p: Vec2, obs: &[Obstacle], scale: f32, surface: bool) -> (f32, f32) {
        let lo = self.floor_with(p, obs) + (HALF_HEIGHT + FLOOR_GAP + PITCH_ROOM) * scale;
        let hi = self.water
            - if surface {
                MOUTH_DEPTH
            } else {
                HALF_HEIGHT * scale + 0.01
            };
        (lo, hi)
    }

    /// How far a fish can swim along `dir` from `p` before it is within the wall's comfort range.
    pub fn free_path(&self, p: Vec2, dir: Vec2, max: f32) -> f32 {
        let mut d = 0.0;
        while d < max {
            let q = p + dir * d;
            if self.clearance(q.x, q.y) < WALL_COMFORT {
                return d;
            }
            d += 0.08;
        }
        max
    }
}

// ---------------------------------------------------------------------------------------------
// One fish.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Calm,
    /// A slow rise to mouth the surface.
    Rise,
    /// Going to look at where a plop fell, and mouthing there.
    Inspect,
    /// Crowding the rim below a person standing or kneeling there, mouths up for food.
    Beg,
    /// Stage 1 of the startle: the body bends away from the source.
    CStart,
    /// Stage 2: the escape burst.
    Burst,
    Scatter,
    Recover,
}

#[derive(Clone, Copy)]
struct Pending {
    left: f32,
    src: Vec2,
    strength: f32,
}

#[derive(Clone, Copy)]
struct Memory {
    at: Vec2,
    age: f32,
}

/// What each fish sees of the others at the start of a step.
#[derive(Clone, Copy)]
pub struct Snap {
    pos: Vec3,
    dir: Vec2,
}

/// How a fish moves its speed this step.
#[derive(Clone, Copy)]
enum Gait {
    /// Kicks and glides; `peak` scales the kick's speed and `period` the time between kicks.
    Kick { peak: f32, period: f32 },
    /// Steady swimming toward a speed.
    Hold { speed: f32, tau: f32, drive: f32 },
    /// The escape burst.
    Burst { speed: f32 },
}

struct Steer {
    d: Vec2,
    wall: f32,
    y_bias: f32,
}

#[derive(Clone)]
pub struct Fish {
    id: usize,
    rng: Rng,
    scale: f32,
    pos: Vec3,
    /// Heading in the xz plane: the nose points along (cos h, sin h).
    h: f32,
    omega: f32,
    speed: f32,
    vy: f32,
    pitch: f32,
    /// Path curvature, radians a meter, smoothed.
    kappa: f32,
    // Kicks.
    kick_in: f32,
    burst_left: f32,
    v_peak: f32,
    wander: f32,
    depth_pref: f32,
    waypoint: Vec2,
    way_in: f32,
    /// Which way to slide along a wall when it is dead ahead.
    side: f32,
    // Phase.
    phase: Phase,
    t: f32,
    plen: f32,
    rise_in: f32,
    kissed: bool,
    target: Vec2,
    arrived: bool,
    nibble: f32,
    cool: f32,
    /// Where a person stands at the rim, as the water below them, while noticed.
    visitor: Option<Vec2>,
    /// This fish's place in the crowd below the person: along the rim and outward from it.
    beg_spot: Vec2,
    // Startle.
    pending: Option<Pending>,
    hab: f32,
    memory: Option<Memory>,
    src: Vec2,
    strength: f32,
    escape: f32,
    turn_total: f32,
    c_total: f32,
    c_bend: f32,
    v_burst: f32,
    just_started: bool,
    // Body wave.
    drive: f32,
    drive_speed: f32,
    freq: f32,
    wave_phase: f32,
    amp: f32,
}

impl Fish {
    pub fn new(id: usize, pos: Vec3, h: f32, scale: f32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let kick_in = rng.range(0.0, 2.0);
        let depth_pref = rng.range(CRUISE_DEPTH.0, CRUISE_DEPTH.1);
        let rise_in = rng.range(RISE_EVERY.0 * 0.3, RISE_EVERY.1);
        let side = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
        let speed = rng.range(0.05, 0.14);
        let wave_phase = rng.range(0.0, TAU);
        Self {
            id,
            rng,
            scale,
            pos,
            h,
            omega: 0.0,
            speed,
            vy: 0.0,
            pitch: 0.0,
            kappa: 0.0,
            kick_in,
            burst_left: 0.0,
            v_peak: speed,
            wander: 0.0,
            depth_pref,
            waypoint: pos.xz(),
            way_in: 0.0,
            side,
            phase: Phase::Calm,
            t: 0.0,
            plen: 0.0,
            rise_in,
            kissed: false,
            target: Vec2::ZERO,
            arrived: false,
            nibble: 0.0,
            cool: 0.0,
            visitor: None,
            beg_spot: Vec2::ZERO,
            pending: None,
            hab: 1.0,
            memory: None,
            src: Vec2::ZERO,
            strength: 0.0,
            escape: 0.0,
            turn_total: 0.0,
            c_total: 0.0,
            c_bend: 0.0,
            v_burst: 0.0,
            just_started: false,
            drive: 0.0,
            drive_speed: speed,
            freq: 1.5,
            wave_phase,
            amp: 0.0,
        }
    }

    fn dir(&self) -> Vec2 {
        unit(self.h)
    }
    fn snap(&self) -> Snap {
        Snap {
            pos: self.pos,
            dir: self.dir(),
        }
    }
    fn mouth(&self) -> Vec2 {
        self.pos.xz() + self.dir() * SNOUT_X * self.scale
    }
    fn startled(&self) -> bool {
        matches!(self.phase, Phase::CStart | Phase::Burst)
    }

    /// The fish hears a plop of `strength` at `at`: it remembers the spot, and may flinch.
    pub fn hear(&mut self, at: Vec2, strength: f32) {
        let d = at.distance(self.pos.xz()).max(0.05);
        // Everyone in the pond hears it at once; a flinch is likelier and stronger the nearer it is.
        let near = 1.0 - 0.3 * smoothstep(1.5, 3.5, d);
        let p = (self.hab * (0.5 + 0.5 * strength) * near).min(1.0);
        let s = (self.hab * (0.4 + 0.6 * strength) * (0.7 + 0.3 * near)).clamp(HAB_FLOOR, 1.0);
        let react = self.rng.unit() < p;
        let latency = self.rng.range(LATENCY.0, LATENCY.1);
        self.memory = Some(Memory { at, age: 0.0 });
        // A harmless plop teaches the fish to ignore the next one.
        self.hab = (self.hab * HAB_STEP).max(HAB_FLOOR);
        if react && !self.startled() {
            let sooner = self.pending.is_none_or(|q| latency < q.left);
            if sooner {
                self.pending = Some(Pending {
                    left: latency,
                    src: at,
                    strength: s,
                });
            }
        }
    }

    fn begin_startle(&mut self, p: Pending, hab: &Habitat) {
        let pos = self.pos.xz();
        let away = (pos - p.src).try_normalize().unwrap_or_else(|| self.dir());
        let base = away.y.atan2(away.x) + self.rng.range(-ESCAPE_NOISE, ESCAPE_NOISE);
        // Of a spread of headings around the intended one, take the one with the most room: a
        // fish whose way is blocked by the wall slips along it instead.
        let mut best = (f32::MIN, base);
        for off in [0.0, 0.45, -0.45, 0.9, -0.9, 1.35, -1.35, 1.75, -1.75] {
            let free = hab.free_path(pos, unit(base + off), 2.0);
            let score = free.min(1.6) - 0.35 * f32::abs(off);
            if score > best.0 {
                best = (score, base + off);
            }
        }
        self.escape = best.1;
        self.src = p.src;
        self.strength = p.strength;
        let s = p.strength;
        let delta = wrap(self.escape - self.h);
        let bend = self.rng.range(C_ANGLE.0, C_ANGLE.1) * (0.5 + 0.5 * s);
        let sign = if delta.abs() < 0.02 {
            if self.rng.unit() < 0.5 { 1.0 } else { -1.0 }
        } else {
            delta.signum()
        };
        // Stage 1 turns the head by the bend, or by what is left to turn if that is less.
        self.turn_total = sign * delta.abs().min(bend);
        self.c_total = sign * bend;
        self.c_bend = 0.0;
        // Escape speed 4 to 6 BL/s for a full startle (research), less for a flinch, and never
        // more than the room ahead allows.
        let free = hab.free_path(pos, unit(self.escape), 2.0);
        let burst_len = 0.25 + 0.55 * s;
        self.v_burst =
            ((1.5 + 4.5 * s) * BL * self.scale).min(((free + 0.3) / (burst_len * 0.8)).max(0.5));
        self.phase = Phase::CStart;
        self.t = 0.0;
        self.plen = C_START;
        self.pending = None;
        self.burst_left = 0.0;
        self.just_started = true;
    }

    /// The fish's wish for a heading, and the pressures behind it.
    fn steer(
        &mut self,
        snaps: &[Snap],
        hab: &Habitat,
        obs: &[Obstacle],
        flock: f32,
        sep_k: f32,
        goal: Option<(Vec2, f32)>,
    ) -> Steer {
        let p = self.pos.xz();
        let dir = self.dir();
        let mut d = dir;
        let mut y_bias = 0.0;
        // The three nearest neighbors (research: only one or two matter; three is the cap).
        let mut near = [(f32::MAX, usize::MAX); 3];
        for (j, s) in snaps.iter().enumerate() {
            if j == self.id {
                continue;
            }
            let dd = s.pos.distance(self.pos);
            if dd < near[2].0 {
                near[2] = (dd, j);
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        let sep_r = SEP_R * (0.8 + 0.2 * sep_k);
        let (mut align, mut n_align) = (Vec2::ZERO, 0.0);
        let (mut center, mut n_center) = (Vec2::ZERO, 0.0);
        for &(dd, j) in &near {
            if j == usize::MAX {
                continue;
            }
            let s = &snaps[j];
            if dd < sep_r {
                let away = (p - s.pos.xz())
                    .try_normalize()
                    .unwrap_or(Vec2::new(-dir.y, dir.x));
                let w = 1.0 - dd / sep_r;
                d += away * w * SEP_W * sep_k;
                y_bias += (self.pos.y - s.pos.y).signum() * 0.1 * w;
            }
            if dd < ALIGN_R {
                align += s.dir;
                n_align += 1.0;
            }
            if dd < COHESION_R {
                center += s.pos.xz();
                n_center += 1.0;
            }
        }
        if n_align > 0.0 {
            d += align / n_align * ALIGN_W * flock;
        }
        if n_center > 0.0 {
            let to = center / n_center - p;
            let l = to.length();
            d +=
                to / l.max(1e-3) * COHESION_W * flock * smoothstep(COHESION_FROM, COHESION_FULL, l);
        }
        if let Some((g, w)) = goal {
            let to = g - p;
            if to.length() > 0.04 {
                d += to.normalize() * w;
            }
        }
        if flock > 0.0 {
            let to = self.waypoint - p;
            if to.length() > 0.05 {
                d += to.normalize() * WAYPOINT_W * flock;
            }
        }
        // The wall: look ahead as far as the fish will have gone in a second, push in and slide
        // along it, so the fish is tangent to the wall well before it reaches it.
        let ahead = (0.25 + self.speed).min(1.4);
        let pa = p + dir * ahead;
        let (c0, c1) = (hab.clearance(p.x, p.y), hab.clearance(pa.x, pa.y));
        let (c, at) = if c1 < c0 { (c1, pa) } else { (c0, p) };
        let need = (1.0 - smoothstep(WALL_HARD, WALL_RANGE, c)).powi(2);
        if need > 0.0 {
            let n = hab.inward(at);
            if n != Vec2::ZERO {
                let perp = Vec2::new(-n.y, n.x);
                let along = dir.dot(perp);
                let sgn = if along.abs() > 0.15 {
                    along.signum()
                } else {
                    self.side
                };
                d += n * need * 3.0 + perp * sgn * need * 1.5;
            }
        }
        // Pebbles on the floor: only a fish low in the water meets them.
        let floor = hab.floor_at(p.x, p.y);
        for o in obs {
            let rel = p - o.at;
            let reach = o.r + 0.22;
            let l = rel.length();
            if l < reach && self.pos.y - HALF_HEIGHT * self.scale - floor < o.height + 0.08 {
                d += rel / l.max(1e-3) * (1.0 - l / reach) * 1.5;
            }
        }
        Steer {
            d: if d.length() < 0.05 { dir } else { d },
            wall: need,
            y_bias,
        }
    }

    fn pick_waypoint(&mut self, hab: &Habitat) {
        for _ in 0..8 {
            let u = self.rng.range(-0.15, hab.basin.len + 0.15);
            let v = self.rng.range(-0.15, hab.basin.depth + 0.15);
            let q = world(&hab.basin, u, v, 0.0).xz();
            if hab.clearance(q.x, q.y) >= 0.4 {
                self.waypoint = q;
                break;
            }
        }
        self.way_in = self.rng.range(8.0, 20.0);
    }

    /// Advances the fish by `dt` seconds.
    pub fn step(
        &mut self,
        snaps: &[Snap],
        hab: &Habitat,
        obs: &[Obstacle],
        dt: f32,
        kisses: &mut Vec<Vec2>,
    ) {
        self.just_started = false;
        self.hab = (self.hab + (1.0 - HAB_FLOOR) / HAB_RECOVER * dt).min(1.0);
        if let Some(m) = self.memory.as_mut() {
            m.age += dt;
        }
        if self.memory.is_some_and(|m| m.age > MEMORY) {
            self.memory = None;
        }
        self.cool = (self.cool - dt).max(0.0);
        self.way_in -= dt;
        if self.way_in <= 0.0 || self.waypoint.distance(self.pos.xz()) < 0.3 {
            self.pick_waypoint(hab);
        }
        if let Some(p) = self.pending.as_mut() {
            p.left -= dt;
            if p.left <= 0.0 {
                let p = *p;
                self.begin_startle(p, hab);
            }
        }
        self.t += dt;
        let water = hab.water;
        let p = self.pos.xz();

        // What the phase wants.
        let mut goal: Option<(Vec2, f32)> = None;
        let (mut flock, mut sep_k) = (1.0, 1.0);
        let mut gait = Gait::Kick {
            peak: 1.0,
            period: 1.0,
        };
        let mut depth_to = self.depth_pref;
        let mut direct_depth: Option<f32> = None;
        let mut surface = false;
        let mut mouth_bias = 0.0;
        let mut om_max = (self.speed / TURN_RADIUS).clamp(0.5, 1.6);
        let (mut om_tau, mut om_gain) = (0.3, 2.5);
        let mut heading: Option<f32> = None;
        let mut vy_max = 0.07;

        match self.phase {
            Phase::Calm => {
                self.rise_in -= dt;
                if let Some(v) = self.visitor
                    && self.cool <= 0.0
                    && self.rng.unit() < BEG_RATE * dt
                {
                    self.phase = Phase::Beg;
                    self.t = 0.0;
                    self.plen = self.rng.range(BEG_LEN.0, BEG_LEN.1);
                    self.arrived = false;
                    self.nibble = self.rng.range(0.5, 2.0);
                    // A loose crowd: spread along the rim by id, a little out from it at random.
                    self.beg_spot = Vec2::new(
                        (self.id as f32 - 3.0) * BEG_SPACING + self.rng.range(-0.03, 0.03),
                        self.rng.range(0.0, 0.2),
                    );
                    self.target = beg_target(hab, v, self.beg_spot);
                } else if self.rise_in <= 0.0 {
                    let mouth = p + self.dir() * (SNOUT_X * self.scale + 0.2);
                    if hab.clearance(mouth.x, mouth.y) >= 0.3 {
                        self.phase = Phase::Rise;
                        self.t = 0.0;
                        self.plen = self.rng.range(RISE_LEN.0, RISE_LEN.1);
                        self.kissed = false;
                    } else {
                        self.rise_in = 4.0;
                    }
                } else if let Some(m) = self.memory
                    && m.age > 8.0
                    && self.cool <= 0.0
                    && hab.clearance(m.at.x, m.at.y) >= 0.3
                {
                    // The more used to the plops the fish is, the more it wants to look.
                    let c = (1.0 - self.hab) * 0.8 + 0.1;
                    if self.rng.unit() < CURIOSITY * c * dt {
                        self.phase = Phase::Inspect;
                        self.t = 0.0;
                        self.plen = 40.0;
                        self.target = m.at;
                        self.arrived = false;
                    }
                }
            }
            Phase::Rise => {
                let f = (self.t / self.plen).clamp(0.0, 1.0);
                let bump = (PI * f).sin().powi(2);
                direct_depth = Some(self.depth_pref + (MOUTH_DEPTH - self.depth_pref) * bump);
                surface = true;
                mouth_bias = 0.22 * bump;
                gait = Gait::Kick {
                    peak: 0.5,
                    period: 1.0,
                };
                if !self.kissed && f >= 0.5 {
                    self.kissed = true;
                    let m = self.mouth();
                    if hab.clearance(m.x, m.y) >= 0.1 {
                        kisses.push(m);
                    }
                }
                if self.t >= self.plen {
                    self.phase = Phase::Calm;
                    self.rise_in = self.rng.range(RISE_EVERY.0, RISE_EVERY.1);
                }
            }
            Phase::Inspect => {
                if !self.arrived {
                    let m = self.mouth();
                    let dist = m.distance(self.target);
                    let near = smoothstep(0.8, 0.2, dist);
                    direct_depth = Some(self.depth_pref + (MOUTH_DEPTH - self.depth_pref) * near);
                    surface = near > 0.5;
                    mouth_bias = 0.2 * near;
                    goal = Some((self.target - self.dir() * 0.1, 2.0));
                    flock = 0.0;
                    gait = Gait::Kick {
                        peak: 0.8,
                        period: 0.8,
                    };
                    if dist < 0.12 {
                        self.arrived = true;
                        self.t = 0.0;
                        self.plen = self.rng.range(1.2, 2.4);
                        self.nibble = 0.0;
                    } else if self.t > self.plen {
                        self.phase = Phase::Calm;
                        self.cool = 60.0;
                    }
                } else {
                    gait = Gait::Hold {
                        speed: 0.0,
                        tau: 0.5,
                        drive: 0.0,
                    };
                    direct_depth = Some(MOUTH_DEPTH);
                    surface = true;
                    mouth_bias = 0.2;
                    flock = 0.0;
                    self.nibble -= dt;
                    if self.nibble <= 0.0 {
                        self.nibble = 0.9;
                        let m = self.mouth();
                        if hab.clearance(m.x, m.y) >= 0.1 {
                            kisses.push(m);
                        }
                    }
                    if self.t >= self.plen {
                        self.phase = Phase::Calm;
                        self.memory = None;
                        self.cool = 45.0;
                        self.rise_in = self.rise_in.max(10.0);
                    }
                }
            }
            Phase::Beg if self.visitor.is_none() => {
                // The person left: drift off.
                self.phase = Phase::Calm;
                self.cool = 5.0;
                self.rise_in = self.rise_in.max(10.0);
            }
            Phase::Beg => {
                let v = self.visitor.unwrap_or(self.target);
                self.target = beg_target(hab, v, self.beg_spot);
                let m = self.mouth();
                let dist = m.distance(self.target);
                let near = smoothstep(1.0, 0.25, dist);
                direct_depth = Some(self.depth_pref + (MOUTH_DEPTH - self.depth_pref) * near);
                surface = near > 0.5;
                mouth_bias = 0.22 * near;
                flock = 0.15 * (1.0 - near);
                goal = Some((self.target - self.dir() * 0.1, 2.0));
                if dist > 0.15 && !self.arrived {
                    gait = Gait::Kick {
                        peak: 0.9,
                        period: 0.8,
                    };
                } else {
                    // Arrived: hold side by side, nose to the person, jostling slowly, and mouth
                    // at the surface now and then.
                    self.arrived = true;
                    let out = -hab
                        .inward(self.target)
                        .try_normalize()
                        .unwrap_or_else(|| (self.target - hab.center()).normalize_or(Vec2::X));
                    heading =
                        Some(out.y.atan2(out.x) + 0.25 * (0.4 * self.t + self.id as f32).sin());
                    om_max = 0.8;
                    gait = Gait::Hold {
                        speed: 0.03 * self.scale,
                        tau: 0.6,
                        drive: 0.3,
                    };
                    if dist > 0.35 {
                        self.arrived = false;
                    }
                    self.nibble -= dt;
                    if self.nibble <= 0.0 {
                        self.nibble = self.rng.range(1.2, 3.0);
                        if hab.clearance(m.x, m.y) >= 0.1 {
                            kisses.push(m);
                        }
                    }
                }
                if self.t >= self.plen {
                    self.phase = Phase::Calm;
                    self.cool = self.rng.range(BEG_COOL.0, BEG_COOL.1);
                    self.rise_in = self.rise_in.max(10.0);
                }
            }
            Phase::CStart => {
                // The head whips away from the source in about 40 ms.
                let f = (self.t / C_START).min(1.0);
                self.c_bend = self.c_total * f;
                let step = self.turn_total * (dt / C_START).min(1.0);
                self.h = wrap(self.h + step);
                self.turn_total -= step;
                self.omega = 0.0;
                gait = Gait::Burst {
                    speed: self.v_burst * 0.6,
                };
                om_max = 0.0;
                depth_to = 1.0;
                vy_max = 0.5;
                flock = 0.0;
                if self.t >= C_START {
                    self.phase = Phase::Burst;
                    self.t = 0.0;
                    self.plen = 0.25 + 0.55 * self.strength;
                }
            }
            Phase::Burst => {
                let f = (self.t / self.plen).min(1.0);
                self.c_bend *= (-dt / 0.12).exp();
                gait = Gait::Burst {
                    speed: self.v_burst * (1.0 - 0.35 * f),
                };
                heading = Some(self.escape);
                om_max = 9.0;
                om_tau = 0.05;
                om_gain = 8.0;
                depth_to = 1.0;
                vy_max = 0.5;
                flock = 0.0;
                if self.t >= self.plen {
                    self.phase = Phase::Scatter;
                    self.t = 0.0;
                    self.plen = 1.0 + 2.0 * self.strength;
                }
            }
            Phase::Scatter => {
                let f = (self.t / self.plen).min(1.0);
                self.c_bend *= (-dt / 0.12).exp();
                flock = 0.0;
                sep_k = 3.0;
                goal = Some((p + unit(self.escape), 0.8 * (1.0 - f)));
                gait = Gait::Hold {
                    speed: (0.8 + 1.2 * self.strength) * BL * self.scale,
                    tau: 0.7,
                    drive: 1.0,
                };
                om_max = 3.0;
                om_tau = 0.12;
                om_gain = 4.0;
                depth_to = 1.0;
                vy_max = 0.3;
                if self.t >= self.plen {
                    self.phase = Phase::Recover;
                    self.t = 0.0;
                    self.plen = 5.0 + 15.0 * self.strength;
                    self.kick_in = 0.5;
                    self.burst_left = 0.0;
                }
            }
            Phase::Recover => {
                let r = (self.t / self.plen).clamp(0.0, 1.0);
                flock = r;
                let away = (p - self.src).try_normalize().unwrap_or(self.dir());
                goal = Some((p + away, 0.4 * (1.0 - r)));
                gait = Gait::Kick {
                    peak: 0.5 + 0.5 * r,
                    period: 1.0 / (0.5 + 0.5 * r),
                };
                // Stay low in the water at first, then drift back up to the cruising depth.
                depth_to = 1.0 + (self.depth_pref - 1.0) * r;
                if self.t >= self.plen {
                    self.phase = Phase::Calm;
                    self.rise_in = self.rise_in.max(8.0);
                }
            }
        }

        // Heading.
        let steer = self.steer(snaps, hab, obs, flock, sep_k, goal);
        if self.phase != Phase::CStart {
            let h_t = heading
                .unwrap_or_else(|| steer.d.y.atan2(steer.d.x) + self.wander * (1.0 - steer.wall));
            let diff = wrap(h_t - self.h);
            let om_t = (diff * om_gain).clamp(-om_max, om_max);
            self.omega += (om_t - self.omega) * (dt / om_tau).min(1.0);
            self.h = wrap(self.h + self.omega * dt);
        }

        // Speed.
        let mut drive_t = 0.0;
        match gait {
            Gait::Kick { peak, period } => {
                self.kick_in -= dt;
                if self.kick_in <= 0.0 {
                    self.v_peak = self.rng.range(KICK_PEAK.0, KICK_PEAK.1) * self.scale * peak;
                    self.burst_left = KICK_BURST;
                    self.kick_in = self.rng.range(KICK_PERIOD.0, KICK_PERIOD.1) * period;
                    self.wander = self.rng.range(-1.0, 1.0) * WANDER;
                    self.depth_pref = (self.depth_pref + self.rng.range(-0.04, 0.04))
                        .clamp(CRUISE_DEPTH.0, CRUISE_DEPTH.1);
                    self.drive_speed = self.v_peak;
                }
                if self.burst_left > 0.0 {
                    self.burst_left -= dt;
                    self.speed += (self.v_peak - self.speed) * (dt / 0.15).min(1.0);
                    drive_t = 1.0;
                } else {
                    self.speed *= (-dt / GLIDE_TAU).exp();
                }
                self.speed = self.speed.min(SPEED_LIMIT * BL * self.scale);
            }
            Gait::Hold { speed, tau, drive } => {
                self.speed += (speed - self.speed) * (dt / tau).min(1.0);
                drive_t = drive;
                self.drive_speed = self.speed.max(0.1);
                self.burst_left = 0.0;
            }
            Gait::Burst { speed } => {
                self.speed += (speed - self.speed) * (dt / 0.06).min(1.0);
                drive_t = 1.0;
                self.drive_speed = self.speed;
                self.burst_left = 0.0;
            }
        }
        // Never faster than the wall ahead allows.
        let free = hab.free_path(p, self.dir(), 2.0);
        let cap = ((free + 0.15) * 2.5).max(0.12);
        if self.speed > cap && self.phase != Phase::CStart {
            self.speed += (cap - self.speed) * (dt / 0.1).min(1.0);
        }

        // Where it goes.
        let dir = self.dir();
        self.pos.x += dir.x * self.speed * dt;
        self.pos.z += dir.y * self.speed * dt;

        // Depth.
        let (lo, hi) = hab.band(self.pos.xz(), obs, self.scale, surface);
        let y_old = self.pos.y;
        let mut y = match direct_depth {
            Some(d) => {
                let to = water - d;
                y_old + (to - y_old).clamp(-DEPTH_RATE * dt, DEPTH_RATE * dt)
            }
            None => {
                let y_t = water - depth_to + steer.y_bias;
                let vy_t = ((y_t - y_old) * 1.5).clamp(-vy_max, vy_max);
                self.vy += (vy_t - self.vy) * (dt / 0.35).min(1.0);
                y_old + self.vy * dt
            }
        };
        y = if lo > hi {
            0.5 * (lo + hi)
        } else {
            y.clamp(lo, hi)
        };
        self.pos.y = y;
        self.vy = (y - y_old) / dt;
        self.keep_in(hab);

        // Pitch and the body.
        let pitch_t = self
            .vy
            .atan2(self.speed.max(0.1))
            .clamp(-PITCH_MAX, PITCH_MAX)
            + mouth_bias;
        self.pitch += (pitch_t - self.pitch) * (dt / 0.25).min(1.0);
        let kappa_t = if self.phase == Phase::CStart {
            0.0
        } else {
            (self.omega / self.speed.max(0.08)).clamp(-6.0, 6.0)
        };
        self.kappa += (kappa_t - self.kappa) * (dt / 0.15).min(1.0);
        let up = if drive_t > self.drive { 0.05 } else { 0.3 };
        self.drive += (drive_t - self.drive) * (dt / up).min(1.0);
        let f_t = tail_beat_hz(self.drive_speed / BL);
        self.freq += (f_t - self.freq) * (dt / 0.2).min(1.0);
        if self.drive > 0.02 {
            self.wave_phase = (self.wave_phase + TAU * self.freq * dt) % TAU;
        }
        let gain = (0.6 + 0.3 * self.drive_speed / BL).min(1.3);
        self.amp = self.drive * gain;
    }

    /// Keeps the fish inside the rim, whatever the steering did: moves it in and turns it along
    /// the wall.
    fn keep_in(&mut self, hab: &Habitat) {
        for _ in 0..3 {
            let p = self.pos.xz();
            let c = hab.clearance(p.x, p.y);
            if c >= WALL_HARD {
                break;
            }
            let n = hab.inward(p);
            if n == Vec2::ZERO {
                break;
            }
            let q = p + n * (WALL_HARD - c) * 1.05;
            self.pos.x = q.x;
            self.pos.z = q.y;
        }
        let p = self.pos.xz();
        if hab.clearance(p.x, p.y) < WALL_HARD + 0.04 {
            let n = hab.inward(p);
            let dir = self.dir();
            if n != Vec2::ZERO && dir.dot(n) < 0.0 {
                let t = (dir - n * dir.dot(n)).try_normalize().unwrap_or(n);
                self.h = t.y.atan2(t.x);
                self.omega *= 0.5;
            }
        }
    }

    /// The joint rotations (yaw about local Y, head first) for the fish's current swim.
    pub fn joint_yaws(&self) -> [f32; JOINTS] {
        let bend = self.kappa + self.c_bend / (JOINT_X[0] - JOINT_X[JOINTS - 1]);
        joint_yaws(self.wave_phase, self.amp, bend)
    }

    /// The root's rotation: heading, then pitch.
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(-self.h) * Quat::from_rotation_z(self.pitch)
    }
}

/// The joint chain's rotations for a traveling wave of phase `phase` and strength `amp`, on a
/// body bent into an arc of curvature `kappa` (radians a meter, positive toward increasing
/// heading).
///
/// The wave is the subcarangiform envelope of Videler and Hess (research): amplitude
/// 0.02 - 0.0825 x + 0.1625 x^2 body lengths at x body lengths from the snout, so 0.1 BL at the
/// tail tip, with a wavelength of one body length. A joint's rotation is the change in the
/// wave's slope between it and the joint ahead of it, plus the arc's share.
pub fn joint_yaws(phase: f32, amp: f32, kappa: f32) -> [f32; JOINTS] {
    let mut out = [0.0; JOINTS];
    let mut prev = 0.0;
    for i in 0..JOINTS {
        let x = (SNOUT_X - JOINT_X[i]) / KOI_LENGTH;
        let a = 0.02 - 0.0825 * x + 0.1625 * x * x;
        let da = -0.0825 + 0.325 * x;
        let arg = WAVE_K * x - phase;
        let slope = amp * (da * arg.sin() + a * WAVE_K * arg.cos());
        let abs = slope.atan() + BEND_GAIN * kappa * JOINT_X[i];
        // Positive heading change is a turn toward +z, which is a negative yaw about +Y.
        out[i] = -(abs - prev);
        prev = abs;
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The shoal.
// ---------------------------------------------------------------------------------------------

/// Every fish, and the water they swim in once it is known.
#[derive(Resource)]
pub struct Shoal {
    pub fish: Vec<Fish>,
    pub habitat: Option<Habitat>,
    /// Plops already delivered to the fish, so each is heard once.
    heard: Vec<(u32, u32, u32)>,
    /// The water below a person at the rim (`rim_below`), and how long they have stood there.
    person: Option<Vec2>,
    still: f32,
}

impl Shoal {
    pub fn new(fish: Vec<Fish>) -> Self {
        Self {
            fish,
            habitat: None,
            heard: Vec::new(),
            person: None,
            still: 0.0,
        }
    }

    /// Tells the fish where a person is, given where their eyes are (`None`: nobody), `dt`
    /// seconds after the last call. Someone who walks past is not noticed; someone who stops at
    /// the rim is, after `NOTICE` seconds, and the crowd follows as they edge along it.
    pub fn see_person(&mut self, eye: Option<Vec3>, kneeling: bool, dt: f32) {
        let at = match (eye, self.habitat.as_ref()) {
            (Some(e), Some(hab)) => rim_below(hab, e),
            _ => None,
        };
        match (at, self.person) {
            (Some(a), Some(b)) if a.distance(b) < 0.6 * dt.max(1e-3) + 0.02 => {
                self.still += dt;
            }
            (Some(_), _) => self.still = 0.0,
            (None, _) => self.still = 0.0,
        }
        self.person = at;
        let notice = if kneeling { NOTICE_KNEELING } else { NOTICE };
        let noticed = at.filter(|_| self.still >= notice);
        for f in &mut self.fish {
            // Once begging, a fish follows a person who shifts along the rim.
            f.visitor = match (noticed, at, f.phase) {
                (Some(v), _, _) => Some(v),
                (None, Some(v), Phase::Beg) => Some(v),
                _ => None,
            };
        }
    }

    /// Delivers the plops in the pond's events list that the fish have not yet heard.
    fn listen(&mut self, events: &PondEvents) {
        let mut seen: Vec<(u32, u32, u32)> = Vec::new();
        for e in events.list.iter().filter(|e| e.kind == PondEventKind::Plop) {
            let key = (e.time.to_bits(), e.at.x.to_bits(), e.at.y.to_bits());
            seen.push(key);
            if !self.heard.contains(&key) {
                for f in &mut self.fish {
                    f.hear(e.at, e.strength);
                }
            }
        }
        self.heard = seen;
    }

    /// Steps every fish by `dt` seconds, in equal steps of at most `STEP`; returns where koi
    /// mouthed the surface.
    pub fn advance(&mut self, dt: f32, obs: &[Obstacle]) -> Vec<Vec2> {
        let mut kisses = Vec::new();
        // Bevy's first frame has a zero delta, and `Fish::step` takes the vertical speed as
        // rise over `dt`: one such frame made every fish NaN, and they never drew again.
        if dt <= 0.0 {
            return kisses;
        }
        let Some(hab) = self.habitat.as_ref() else {
            return kisses;
        };
        let n = (dt / STEP - 1e-3).ceil().max(1.0) as usize;
        let h = dt / n as f32;
        for _ in 0..n {
            let snaps: Vec<Snap> = self.fish.iter().map(Fish::snap).collect();
            for f in &mut self.fish {
                f.step(&snaps, hab, obs, h, &mut kisses);
            }
            cascade(&mut self.fish);
            keep_apart(&mut self.fish);
        }
        kisses
    }
}

/// Nearest two bodies may come side by side, meters: a koi is about 0.1 m across.
const MIN_APART: f32 = 0.13;

/// The last word on collisions: fish closer than `MIN_APART` in the plane and within a body's
/// depth of each other are pushed apart, so steering that is a little late never shows as two
/// bodies passing through each other.
fn keep_apart(fish: &mut [Fish]) {
    for i in 0..fish.len() {
        for j in i + 1..fish.len() {
            let (a, b) = (fish[i].pos, fish[j].pos);
            if (a.y - b.y).abs() > 2.0 * HALF_HEIGHT {
                continue;
            }
            let d = a.xz() - b.xz();
            let l = d.length();
            if l >= MIN_APART {
                continue;
            }
            let push = d.try_normalize().unwrap_or(Vec2::X) * (MIN_APART - l) * 0.5;
            fish[i].pos.x += push.x;
            fish[i].pos.z += push.y;
            fish[j].pos.x -= push.x;
            fish[j].pos.z -= push.y;
        }
    }
}

/// A fish that bolts is seen by its neighbors, which may bolt too, a moment later and a little
/// weaker (research: probability 0.7 within 3 BL, 50 to 150 ms).
fn cascade(fish: &mut [Fish]) {
    let starters: Vec<(usize, Vec2, f32)> = fish
        .iter()
        .filter(|f| f.just_started)
        .map(|f| (f.id, f.src, f.strength))
        .collect();
    for (i, src, s) in starters {
        let from = fish[i].pos.xz();
        for (j, f) in fish.iter_mut().enumerate() {
            if j == i || f.startled() || f.pending.is_some() {
                continue;
            }
            let d = f.pos.xz().distance(from);
            if d >= CASCADE_R {
                continue;
            }
            if f.rng.unit() < CASCADE_P * f.hab {
                f.pending = Some(Pending {
                    left: 0.05 + 0.1 * d / CASCADE_R,
                    src,
                    strength: (s * (1.0 - 0.5 * d / CASCADE_R) * (0.4 + 0.6 * f.hab))
                        .clamp(HAB_FLOOR, 1.0),
                });
            }
        }
    }
}

/// Spawns the koi in the pond's `basin`, whose water stands at `water`. The body is dressed on
/// by `koi_mesh::dress_koi` once the joints are in place.
pub fn spawn_koi(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    basin: &Terrace,
    water: f32,
    rng: &mut Rng,
) {
    let _ = (meshes, materials, rng);
    // From a fixed seed, not the shared generator, so nothing else in the pond moves.
    let mut r = Rng::new(0x4B01_2026);
    let mut fish: Vec<Fish> = Vec::new();
    for n in 0..KOI {
        // Spread out: a spot at least half a meter from the fish placed so far.
        let mut at = Vec2::ZERO;
        for _ in 0..40 {
            let (u, v) = (
                basin.len * r.range(0.08, 0.92),
                basin.depth * r.range(0.1, 0.9),
            );
            at = world(basin, u, v, 0.0).xz();
            if fish.iter().all(|f| f.pos.xz().distance(at) > 0.5) {
                break;
            }
        }
        // A pond holds fish of a few ages: a tosai of 0.8 among adults up to 1.15.
        let scale = r.range(0.8, 1.15);
        let depth = r.range(CRUISE_DEPTH.0, CRUISE_DEPTH.1);
        let f = Fish::new(
            n,
            Vec3::new(at.x, water - depth, at.y),
            r.range(0.0, TAU),
            scale,
            0x4B01 + n as u64,
        );
        let e = commands
            .spawn((
                Transform::from_translation(f.pos).with_rotation(f.rotation()),
                Visibility::default(),
                Koi(n),
                KoiVariety {
                    pattern: n,
                    seed: 50 + n as u32,
                },
                Name::new("koi"),
            ))
            .id();
        spawn_joints(commands, e);
        fish.push(f);
    }
    commands.insert_resource(Shoal::new(fish));
}

/// The time the simulation advances this frame: a fixed step for scripted runs, so a shot
/// shows the same pond every time.
fn sim_dt(time: &Time, cli: &crate::Cli) -> f32 {
    if cli.scripted() {
        STEP
    } else {
        time.delta_secs().min(0.1)
    }
}

/// Builds the habitat once, then steps the fish and moves their bodies.
#[allow(clippy::too_many_arguments)]
pub fn swim(
    time: Res<Time>,
    clock: Res<crate::ripple::PondClock>,
    cli: Res<crate::Cli>,
    frame: Option<Res<PondFrame>>,
    river: Option<Res<crate::River>>,
    mut events: ResMut<PondEvents>,
    shoal: Option<ResMut<Shoal>>,
    stones: Query<&Pebble>,
    mut koi: Query<(&Koi, &mut Transform, Option<&KoiJoints>)>,
    mut joints: Query<&mut Transform, Without<Koi>>,
    person: Query<&GlobalTransform, With<crate::MainCamera>>,
    walker: Option<Res<crate::walk::Walker>>,
) {
    let (Some(frame), Some(river), Some(mut shoal)) = (frame, river, shoal) else {
        return;
    };
    if shoal.habitat.is_none() {
        shoal.habitat = Some(Habitat::build(&river.bed, frame.basin, frame.water));
    }
    shoal.listen(&events);
    let obs: Vec<Obstacle> = stones.iter().filter_map(Pebble::obstacle).collect();
    let dt = sim_dt(&time, &cli);
    let kneeling = walker.is_some_and(|w| w.walking && w.posture == crate::walk::Posture::Kneeling);
    shoal.see_person(
        person.single().ok().map(GlobalTransform::translation),
        kneeling,
        dt,
    );
    let kisses = shoal.advance(dt, &obs);
    let now = clock.0;
    for at in kisses {
        events.push(PondEvent {
            at,
            time: now,
            strength: 0.1,
            kind: PondEventKind::Kiss,
        });
    }
    for (k, mut tf, js) in &mut koi {
        let Some(f) = shoal.fish.get(k.0) else {
            continue;
        };
        tf.translation = f.pos;
        tf.rotation = f.rotation();
        tf.scale = Vec3::splat(f.scale);
        if let Some(js) = js {
            for (j, yaw) in js.0.iter().zip(f.joint_yaws()) {
                if let Ok(mut jt) = joints.get_mut(*j) {
                    jt.rotation = Quat::from_rotation_y(yaw);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Pebbles.
// ---------------------------------------------------------------------------------------------

static NEXT_PEBBLE: AtomicU32 = AtomicU32::new(0);

/// Meters a second a pebble sinks at: the brief gives 0.4 to 0.6.
const SINK: (f32, f32) = (0.4, 0.6);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fall {
    Air,
    Sinking,
    Landed,
}

/// A pebble dropped into the pond: it falls, splashes in, sinks with a slight wobble and comes
/// to rest on the floor, where the fish steer around it.
#[derive(Component)]
pub struct Pebble {
    id: u32,
    at: Vec2,
    radius: f32,
    strength: f32,
    water: f32,
    /// The floor under it, and the transform's height when it rests there.
    floor: f32,
    rest_y: f32,
    y: f32,
    vy: f32,
    sink: f32,
    base: Transform,
    fall: Fall,
    age: f32,
    phase: f32,
}

/// How strong a splash a stone of `radius` makes: 1 for a fist (5 cm radius).
pub fn plop_strength(radius: f32) -> f32 {
    (radius / 0.05).powi(2).clamp(0.1, 1.0)
}

impl Pebble {
    /// A pebble whose resting transform is `rest` (its origin at `rest.translation.y` on the
    /// floor at `floor`), released a hand's breadth above the water at `water`. Returns it with
    /// the transform to spawn it at.
    pub fn new(
        rest: Transform,
        at: Vec2,
        radius: f32,
        floor: f32,
        water: f32,
    ) -> (Self, Transform) {
        let id = NEXT_PEBBLE.fetch_add(1, Ordering::Relaxed);
        let mut r = Rng::new(0x9E3B + id as u64);
        let rest_y = rest.translation.y;
        let start = rest_y + (water + 0.14 - floor);
        let mut tf = rest;
        tf.translation.y = start;
        (
            Self {
                id,
                at,
                radius,
                strength: plop_strength(radius),
                water,
                floor,
                rest_y,
                y: start,
                vy: 0.0,
                sink: r.range(SINK.0, SINK.1),
                base: rest,
                fall: Fall::Air,
                age: 0.0,
                phase: r.range(0.0, TAU),
            },
            tf,
        )
    }

    fn obstacle(&self) -> Option<Obstacle> {
        (self.fall == Fall::Landed).then_some(Obstacle {
            at: self.at,
            r: self.radius,
            height: 1.6 * self.radius,
        })
    }

    /// Moves the pebble on by `dt`; returns the splash if it entered the water this step, and
    /// its transform.
    fn advance(&mut self, dt: f32) -> (Option<PondEvent>, Transform) {
        let mut splash = None;
        self.age += dt;
        match self.fall {
            Fall::Air => {
                self.vy -= 9.8 * dt;
                self.y += self.vy * dt;
                // The pebble's lowest point is `rest_y - floor` below its origin height.
                if self.y - (self.rest_y - self.floor) <= self.water {
                    self.fall = Fall::Sinking;
                    splash = Some(PondEvent {
                        at: self.at,
                        time: 0.0,
                        strength: self.strength,
                        kind: PondEventKind::Plop,
                    });
                }
            }
            Fall::Sinking => {
                self.vy += (-self.sink - self.vy) * (1.0 - (-dt / 0.12).exp());
                self.y += self.vy * dt;
                if self.y <= self.rest_y {
                    self.y = self.rest_y;
                    self.fall = Fall::Landed;
                }
            }
            Fall::Landed => {}
        }
        let mut tf = self.base;
        tf.translation.y = self.y;
        if self.fall == Fall::Sinking {
            // A slight wobble: a sway in the plane and a rock about each horizontal axis, both
            // dying away as the stone nears the floor.
            let left =
                ((self.y - self.rest_y) / (self.water - self.floor).max(0.05)).clamp(0.0, 1.0);
            let w = self.age * 6.0 + self.phase;
            tf.translation.x += 0.012 * left * w.sin();
            tf.translation.z += 0.012 * left * (w * 0.8 + 1.0).cos();
            tf.rotation = Quat::from_rotation_x(0.3 * left * w.sin())
                * Quat::from_rotation_z(0.3 * left * (w * 1.3).cos())
                * self.base.rotation;
        }
        (splash, tf)
    }
}

/// Drops and sinks the pebbles, splashes for the ones that enter, and removes the oldest past
/// the limit.
pub fn pebbles(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<crate::ripple::PondClock>,
    cli: Res<crate::Cli>,
    mut events: ResMut<PondEvents>,
    mut stones: Query<(Entity, &mut Pebble, &mut Transform)>,
) {
    let dt = sim_dt(&time, &cli);
    let now = clock.0;
    for (_, mut p, mut tf) in &mut stones {
        let (splash, new) = p.advance(dt);
        *tf = new;
        if let Some(mut e) = splash {
            e.time = now;
            events.push(e);
        }
    }
    let mut ids: Vec<(u32, Entity)> = stones.iter().map(|(e, p, _)| (p.id, e)).collect();
    if ids.len() > MAX_PEBBLES {
        ids.sort_by_key(|(id, _)| *id);
        for (_, e) in ids.iter().take(ids.len() - MAX_PEBBLES) {
            commands.entity(*e).despawn();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pond::{PondWater, basin, pond_water, terraces};

    fn pond() -> (Habitat, PondWater) {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let (basin, water) = basin(&bed).unwrap();
        (
            Habitat::build(&bed, basin, water),
            pond_water(&bed).unwrap(),
        )
    }

    /// A shoal of `n` fish spread over the water, as `spawn_koi` places them; `seed` varies
    /// their own randomness.
    fn shoal(hab: Habitat, n: usize, seed: u64) -> Shoal {
        let mut r = Rng::new(0x4B01_2026 + seed);
        let mut fish = Vec::new();
        for i in 0..n {
            let (u, v) = (
                hab.basin.len * r.range(0.08, 0.92),
                hab.basin.depth * r.range(0.1, 0.9),
            );
            let p = world(&hab.basin, u, v, 0.0);
            fish.push(Fish::new(
                i,
                Vec3::new(p.x, hab.water - 0.18, p.z),
                r.range(0.0, TAU),
                1.0,
                0x4B01 + i as u64 + 1000 * seed,
            ));
        }
        let mut s = Shoal::new(fish);
        s.habitat = Some(hab);
        s
    }

    fn run(s: &mut Shoal, seconds: f32) {
        for _ in 0..(seconds / STEP) as usize {
            s.advance(STEP, &[]);
        }
    }

    /// Ten simulated minutes: every fish stays inside the rim stones, off the floor, with its
    /// back under the surface unless it is mouthing; nothing goes NaN; the cruise speed lands in
    /// the research band; and the pond sees a few kisses a minute, each inside the rim.
    #[test]
    fn ten_minutes_stay_in_the_water() {
        let (hab, pond) = pond();
        let c = hab.center();
        println!(
            "water {:.3}, floor under the middle {:.3}, center {c:?}",
            hab.water,
            hab.floor_at(c.x, c.y)
        );
        let mut s = shoal(hab, KOI, 0);
        let mut kisses = Vec::new();
        let (mut speed_sum, mut speed_n) = (0.0f64, 0usize);
        let mut fastest: f32 = 0.0;
        let mut closest = f32::MAX;
        let mut highest_back: f32 = f32::MIN;
        let mut least_belly = f32::MAX;
        for step in 0..(600.0 / STEP) as usize {
            kisses.extend(s.advance(STEP, &[]));
            let hab = s.habitat.as_ref().unwrap();
            for (i, f) in s.fish.iter().enumerate() {
                let p = f.pos;
                assert!(
                    p.is_finite() && f.h.is_finite() && f.speed.is_finite(),
                    "NaN at step {step}"
                );
                assert!(
                    pond.covers(p.x, p.z, 0.10),
                    "fish {i} left the water at {:.1} s",
                    step as f32 * STEP
                );
                let back = p.y + HALF_HEIGHT - hab.water;
                let belly = p.y - HALF_HEIGHT - hab.floor_at(p.x, p.z);
                if !matches!(f.phase, Phase::Rise | Phase::Inspect | Phase::Beg) {
                    highest_back = highest_back.max(back);
                }
                least_belly = least_belly.min(belly);
                assert!(
                    belly >= FLOOR_GAP - 1e-3,
                    "fish {i} belly {belly:.3} m off the floor at {:.1} s",
                    step as f32 * STEP
                );
                if f.phase == Phase::Calm {
                    speed_sum += (f.speed / BL) as f64;
                    speed_n += 1;
                    fastest = fastest.max(f.speed / BL);
                }
                for g in &s.fish[i + 1..] {
                    closest = closest.min(p.distance(g.pos));
                }
            }
        }
        let mean = speed_sum / speed_n as f64;
        let per_minute = kisses.len() as f32 / 10.0;
        println!(
            "mean calm speed {mean:.2} BL/s, fastest {fastest:.2} BL/s, closest pair {closest:.2} m, \
             least belly gap {least_belly:.3} m, highest back {highest_back:.3} m, {per_minute:.1} kisses a minute"
        );
        assert!(
            highest_back <= 0.0,
            "a back broke the surface by {highest_back:.3} m"
        );
        assert!((0.25..0.8).contains(&mean), "mean cruise {mean} BL/s");
        assert!(fastest <= SPEED_LIMIT * 1.05, "calm speed {fastest} BL/s");
        assert!(closest > 0.08, "two fish came within {closest} m");
        assert!(
            (3.0..9.0).contains(&per_minute),
            "{per_minute} kisses a minute"
        );
        for k in &kisses {
            assert!(pond.covers(k.x, k.y, 0.0), "a kiss outside the water");
        }
    }

    /// A strong plop beside a fish sends it away from the spot within a second, and the
    /// pond's other fish hear it.
    #[test]
    fn a_plop_sends_the_fish_away() {
        let (hab, _) = pond();
        let c = hab.center();
        let mut s = shoal(hab, KOI, 0);
        run(&mut s, 20.0);
        // Fish 0 is in the middle of the water, with the plop half a meter to one side.
        s.fish[0].pos = Vec3::new(c.x, s.fish[0].pos.y, c.y);
        let at = c + Vec2::new(0.5, 0.0);
        let before: Vec<f32> = s.fish.iter().map(|f| f.pos.xz().distance(at)).collect();
        for f in &mut s.fish {
            f.hear(at, 1.0);
        }
        run(&mut s, 1.0);
        let mut fled = 0;
        for (i, f) in s.fish.iter().enumerate() {
            let d = f.pos.xz().distance(at);
            println!("fish {i}: {:.2} m -> {d:.2} m, {:?}", before[i], f.phase);
            if !matches!(f.phase, Phase::Calm | Phase::Rise | Phase::Inspect) {
                fled += 1;
            }
        }
        assert!(
            s.fish[0].pos.xz().distance(at) > before[0] + 0.5,
            "the nearest fish stayed"
        );
        assert!(
            matches!(s.fish[0].phase, Phase::Burst | Phase::Scatter),
            "{:?}",
            s.fish[0].phase
        );
        assert!(fled >= 4, "only {fled} fish startled");
    }

    /// Peak speed of one lone fish in the second after a plop at the center, after `plops`
    /// earlier ones, over several seeds.
    fn mean_peak_after(plops: usize) -> f32 {
        let seeds = 8;
        let mut sum = 0.0;
        for seed in 0..seeds {
            let (hab, _) = pond();
            let c = hab.center();
            let mut s = shoal(hab, 1, seed + 1);
            let at = c + Vec2::new(0.4, 0.0);
            let put_back = |s: &mut Shoal| {
                let f = &mut s.fish[0];
                f.pos = Vec3::new(c.x, f.pos.y, c.y);
                f.phase = Phase::Calm;
                f.pending = None;
                f.speed = 0.05;
                f.h = 0.0;
            };
            run(&mut s, 2.0);
            for _ in 0..plops {
                put_back(&mut s);
                s.fish[0].hear(at, 1.0);
                run(&mut s, 0.5);
            }
            put_back(&mut s);
            s.fish[0].hear(at, 1.0);
            let mut peak: f32 = 0.0;
            for _ in 0..(1.0 / STEP) as usize {
                s.advance(STEP, &[]);
                peak = peak.max(s.fish[0].speed);
            }
            sum += peak;
        }
        sum / seeds as f32
    }

    /// Each plop that does nothing weakens the next response.
    #[test]
    fn repeated_plops_weaken_the_response() {
        let peaks: Vec<f32> = [0, 2, 4, 7].iter().map(|&n| mean_peak_after(n)).collect();
        println!("mean peak speeds after 0, 2, 4, 7 earlier plops: {peaks:?}");
        assert!(peaks[0] > 4.0 * BL, "first response {} m/s", peaks[0]);
        assert!(peaks[1] < peaks[0] && peaks[2] < peaks[1] && peaks[3] < peaks[2]);
        assert!(peaks[3] < 0.5 * peaks[0], "{peaks:?}");
    }

    /// Habituation fades over ten minutes.
    #[test]
    fn habituation_wears_off() {
        let (hab, _) = pond();
        let mut s = shoal(hab, 1, 0);
        for _ in 0..8 {
            s.fish[0].hear(Vec2::new(6.0, 6.0), 1.0);
        }
        assert!((s.fish[0].hab - HAB_FLOOR).abs() < 1e-3);
        run(&mut s, 610.0);
        assert!(s.fish[0].hab > 0.99, "{}", s.fish[0].hab);
    }

    /// After a few plops and some time, a habituated fish goes to look at the spot.
    #[test]
    fn fish_come_to_look() {
        let (hab, _) = pond();
        let c = hab.center();
        let mut s = shoal(hab, KOI, 0);
        run(&mut s, 5.0);
        for _ in 0..4 {
            for f in &mut s.fish {
                f.hear(c, 0.6);
            }
            run(&mut s, 3.0);
        }
        let mut looking = 0;
        let mut kisses_near = 0;
        for _ in 0..(150.0 / STEP) as usize {
            let k = s.advance(STEP, &[]);
            kisses_near += k.iter().filter(|k| k.distance(c) < 0.25).count();
            if s.fish.iter().any(|f| f.phase == Phase::Inspect) {
                looking += 1;
            }
        }
        println!("inspect frames {looking}, kisses at the spot {kisses_near}");
        assert!(kisses_near > 0, "nobody came to look");
    }

    /// A person who stops at the rim draws a crowd: within half a minute most of the shoal is
    /// below them, mouths near the surface, mouthing at it; when they leave, the crowd breaks up.
    #[test]
    fn koi_crowd_a_person_at_the_rim() {
        let (hab, _) = pond();
        // Feet a meter outside the rim on the pond's long side, eyes 1.6 m over the water.
        let rim = world(
            &hab.basin,
            hab.basin.len * 0.5,
            -hab.basin.margin * 0.55 - 1.0,
            0.0,
        );
        let eye = Vec3::new(rim.x, hab.water + 1.6, rim.z);
        let mut s = shoal(hab, KOI, 0);
        run(&mut s, 5.0);
        let spot = rim_below(s.habitat.as_ref().unwrap(), eye).expect("the rim is in reach");
        let mut kisses_near = 0;
        for _ in 0..(30.0 / STEP) as usize {
            s.see_person(Some(eye), false, STEP);
            let k = s.advance(STEP, &[]);
            kisses_near += k.iter().filter(|k| k.distance(spot) < 0.6).count();
        }
        let near: Vec<f32> = s.fish.iter().map(|f| f.pos.xz().distance(spot)).collect();
        let crowd = near.iter().filter(|d| **d < 0.7).count();
        let water = s.habitat.as_ref().unwrap().water;
        let shallow = s
            .fish
            .iter()
            .filter(|f| f.pos.xz().distance(spot) < 0.7 && water - f.pos.y < 0.1)
            .count();
        println!("distances {near:.2?}, crowd {crowd}, shallow {shallow}, kisses {kisses_near}");
        assert!(crowd >= 4, "only {crowd} koi came");
        assert!(shallow >= 2, "only {shallow} koi rose to the surface");
        assert!(
            kisses_near >= 3,
            "only {kisses_near} kisses below the person"
        );
        // Walking away: within 20 s nobody is begging.
        for _ in 0..(20.0 / STEP) as usize {
            s.see_person(None, false, STEP);
            s.advance(STEP, &[]);
        }
        assert!(s.fish.iter().all(|f| f.phase != Phase::Beg));
    }

    /// A frame with no time in it (Bevy's first) leaves every fish where it was, and finite.
    #[test]
    fn a_frame_without_time_leaves_the_fish_whole() {
        let (hab, _) = pond();
        let mut s = shoal(hab, KOI, 0);
        let before: Vec<Vec3> = s.fish.iter().map(|f| f.pos).collect();
        s.advance(0.0, &[]);
        assert!(
            s.fish.iter().all(|f| f.pos.is_finite() && f.vy.is_finite()),
            "a zero step made a fish NaN"
        );
        assert!(s.fish.iter().zip(&before).all(|(f, b)| f.pos == *b));
    }

    /// Someone walking past the pond is not noticed.
    #[test]
    fn koi_ignore_a_passerby() {
        let (hab, _) = pond();
        let a = world(&hab.basin, -0.5, -hab.basin.margin * 0.55 - 0.6, 0.0);
        let b = world(
            &hab.basin,
            hab.basin.len + 0.5,
            -hab.basin.margin * 0.55 - 0.6,
            0.0,
        );
        let mut s = shoal(hab, KOI, 0);
        let water = s.habitat.as_ref().unwrap().water;
        let secs = a.distance(b) / 1.3;
        let n = (secs / STEP) as usize;
        for i in 0..n {
            let p = a.lerp(b, i as f32 / n as f32);
            s.see_person(Some(Vec3::new(p.x, water + 1.6, p.z)), false, STEP);
            s.advance(STEP, &[]);
            assert!(
                s.fish.iter().all(|f| f.phase != Phase::Beg),
                "a koi begged a passerby"
            );
        }
    }

    /// The wave has the Bainbridge frequency for the speed it is driven at, counted as zero
    /// crossings of the tail joint's rotation.
    #[test]
    fn the_tail_beats_at_the_bainbridge_frequency() {
        assert!((tail_beat_hz(0.5) - 2.0).abs() < 1e-5);
        assert!((tail_beat_hz(0.0) - 1.333).abs() < 1e-2);
        assert_eq!(tail_beat_hz(10.0), 5.0);
        for speed_bl in [0.5f32, 1.0, 2.0] {
            let want = tail_beat_hz(speed_bl);
            let mut phase = 0.0;
            let (mut last, mut crossings) = (0.0f32, 0);
            let seconds = 10.0;
            for n in 0..(seconds / STEP) as usize {
                phase += TAU * want * STEP;
                let tail = joint_yaws(phase, 1.0, 0.0)[JOINTS - 1];
                if n > 0 && tail.signum() != last.signum() {
                    crossings += 1;
                }
                last = tail;
            }
            let got = crossings as f32 / 2.0 / seconds;
            println!("{speed_bl} BL/s: wanted {want:.2} Hz, counted {got:.2} Hz");
            assert!((got - want).abs() < 0.15, "{got} Hz for {want} Hz");
        }
        // A gliding fish barely moves its tail; a driven one does.
        assert!(joint_yaws(0.7, 1.0, 0.0).iter().any(|a| a.abs() > 0.05));
        assert!(joint_yaws(0.7, 0.0, 0.0).iter().all(|a| a.abs() < 1e-6));
    }

    /// A swimming fish's tail beat follows its drive speed through the real stepping code.
    #[test]
    fn a_kicking_fish_beats_its_tail_then_glides() {
        let (hab, _) = pond();
        let mut s = shoal(hab, 1, 0);
        let (mut driven, mut gliding) = (0usize, 0usize);
        for _ in 0..(60.0 / STEP) as usize {
            s.advance(STEP, &[]);
            let f = &s.fish[0];
            if f.phase == Phase::Calm {
                if f.amp > 0.3 {
                    driven += 1;
                }
                if f.amp < 0.05 {
                    gliding += 1;
                }
            }
        }
        println!("driven frames {driven}, gliding frames {gliding}");
        assert!(driven > 100 && gliding > 600);
    }

    /// A turning fish bends into an arc: the joints' rotations all lean the same way, the
    /// opposite way for the opposite turn.
    #[test]
    fn a_turning_fish_bends_into_an_arc() {
        let left = joint_yaws(0.0, 0.0, 2.0);
        let right = joint_yaws(0.0, 0.0, -2.0);
        assert!(left.iter().skip(1).all(|a| *a > 0.0), "{left:?}");
        assert!(right.iter().skip(1).all(|a| *a < 0.0), "{right:?}");
        let total: f32 = left.iter().sum();
        assert!(total.abs() < 1.2, "total bend {total}");
    }

    /// A pebble falls, splashes once as it enters, and rests on the floor.
    #[test]
    fn a_pebble_sinks_and_splashes_once() {
        let rest = Transform::from_xyz(1.0, 3.1, 1.0);
        let (mut p, _) = Pebble::new(rest, Vec2::new(1.0, 1.0), 0.05, 3.1, 3.5);
        let mut splashes = 0;
        let mut t = 0.0;
        while t < 3.0 {
            let (s, tf) = p.advance(STEP);
            splashes += s.is_some() as usize;
            assert!(tf.translation.y >= 3.1 - 1e-4);
            t += STEP;
        }
        assert_eq!(splashes, 1);
        assert_eq!(p.fall, Fall::Landed);
        assert!((p.y - 3.1).abs() < 1e-4);
        assert!((plop_strength(0.05) - 1.0).abs() < 1e-5);
    }

    /// The fish treat a pebble on the floor as a bump: the band over it rises.
    #[test]
    fn pebbles_raise_the_floor_for_the_fish() {
        let (hab, _) = pond();
        let p = hab.center();
        let o = Obstacle {
            at: p,
            r: 0.05,
            height: 0.08,
        };
        assert!(hab.floor_with(p, &[o]) > hab.floor_with(p, &[]) + 0.07);
    }
}
