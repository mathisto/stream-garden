//! The dry garden's raked gravel, simulated so it can be raked.
//!
//! The gravel is a height field: its thickness at each point of a 1 cm grid spanning the bed
//! (`NU` by `NV` points; `tools/karesansui.py` writes the starting field with its raked lines and
//! the walls: moss islands and stones). Two things change it, after Sumner, O'Brien and Hodgins,
//! "Animating Sand, Mud, and Snow" (1998), as docs/research/2026-12-13-gravel-raking.md sets out:
//!
//! * **The rake** ([`Field::stamp`]). Each tine sweeps its lane, a strip one tine pitch wide,
//!   from where it was last frame to where it is now, and leaves the lane shaped as a tooth
//!   leaves it: a groove under the tine with walls at the angle of repose up to a ridge between
//!   tines. The shape sits at the lane's level, a running mean of the gravel the tine has
//!   crossed over the last 15 cm, so the old pattern under the rake is wiped. The tine carries
//!   the difference and sets it down where the stroke ends, so nothing is lost.
//! * **Slumping** ([`Field::relax`]). Wherever a slope to any of the eight neighbors is steeper
//!   than the angle at which crushed granite starts to slide (38 degrees, jittered 5% per point),
//!   gravel flows downhill until the slope is back to the angle where it stops (34 degrees).
//!   The gap between the two keeps a fresh ridge crisp. Each pair of points computes the same
//!   transfer bit for bit, from both sides, so the volume holds.
//! * **Packed sand** ([`Field::core`]). Below its core a point's sand is packed, wetted and
//!   tamped as a gardener packs Ginkakuji's kogetsudai, and holds any slope; only the loose sand
//!   above the core slides. The rake and a foot cut into the core wherever they shape the sand
//!   below it, and what they cut is loose from then on: it rides on the tines, is set down where
//!   the stroke ends and slumps like the rest. The moon-viewing cone (`tsukimi.rs`) is packed.
//!
//! The simulation runs on the CPU with rayon. Of its 130,000 points it relaxes only the spans
//! that may still slide, about 3 ms a frame while raking and nothing at rest, and it rewrites
//! only the mesh rows that changed, so shadows and the depth prepass need nothing special. The
//! rake is a brush (T cycles rocks, springs, rake): the head follows the cursor on the gravel,
//! its handle toward the camera, and the left button lowers it. While it is dragged, the head
//! turns to lie across the way it moves, as a pulled rake does.

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*,
    render::render_resource::PrimitiveTopology, window::PrimaryWindow,
};
use rayon::prelude::*;

/// The gravel's material: the standard one, plus the light its grooves bounce between their
/// walls (`assets/shaders/gravel.wesl`).
pub type GravelMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, GravelExt>;

#[derive(Asset, TypePath, bevy::render::render_resource::AsBindGroup, Debug, Clone, Default)]
pub struct GravelExt {
    /// The season (`seasons.rs`): snow over the raked gravel in winter.
    #[uniform(100)]
    pub season: crate::seasons::SeasonUniform,
    /// The rain's cover map and wetness (`rain.rs`, `assets/shaders/rain_cover.wesl`), filled
    /// in by `rain::lend_cover`.
    #[uniform(116)]
    pub rain_area: Vec4,
    #[uniform(116)]
    pub rain_state: Vec4,
    #[texture(117)]
    #[sampler(118)]
    pub cover: Option<Handle<Image>>,
    /// Blood on the gravel (phase 8, [`Blood`]): x is 1 once the map below holds any.
    #[uniform(119)]
    pub blood: Vec4,
    #[texture(120)]
    #[sampler(121)]
    pub blood_map: Option<Handle<Image>>,
}

impl bevy::pbr::MaterialExtension for GravelExt {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/gravel_blood.wesl".into()
    }
}

use crate::edit::{Brush, Tool};
use crate::panel::UiState;
use crate::scenery::{GARDEN_U, GARDEN_V, garden_uv, garden_xz};

/// Grid points along the bed and across it (`FIELD_NU`, `FIELD_NV` in tools/karesansui.py).
pub const NU: usize = 500;
pub const NV: usize = 260;
/// tan 38 and tan 34 degrees: the slope where gravel starts to slide, and where it stops.
const TAN_START: f32 = 0.781_286;
const TAN_STOP: f32 = 0.674_509;
/// Share of a slope's excess that moves per neighbor per sweep; below 1/8 for eight neighbors.
const FLUX: f32 = 0.1;
/// Most of its loose sand a point gives one neighbor per sweep: an eighth, for eight neighbors.
const LOOSE_SHARE: f32 = 0.125;
/// Loose sand thinner than this over a packed core stays put, m: a hundredth of a millimeter,
/// so a slide down a cut face ends rather than trickling on in ever smaller amounts.
const LOOSE_MIN: f32 = 1e-5;

/// The most a point with sand `h` over a core at `core` can give one neighbor in a sweep, m.
fn loose_share(h: f32, core: f32) -> f32 {
    let loose = h - core;
    if loose > LOOSE_MIN { loose * LOOSE_SHARE } else { 0.0 }
}
/// Relaxation sweeps per frame while the gravel settles.
const SWEEPS: usize = 6;
/// Most sweeps a scripted stroke allows the gravel to come to rest.
const SETTLE_SWEEPS: usize = 600;
/// The rake: seven tines 5 cm apart. Grooves between ridges at 34 degrees, 5 cm apart, run about
/// 8 mm either side of the gravel's mean level, as deep as such a groove can stay.
pub const TINES: usize = 7;
const TINE_PITCH: f32 = 0.05;
/// How far the tines sink below the rest surface, for the model.
const PENETRATION: f32 = 0.015;
/// The head's top speed, m/s: about a gardener's.
const MAX_SPEED: f32 = 1.2;
/// Nominal gravel thickness, m (the Kyoto survey found 2 to 5 cm).
pub const REST: f32 = 0.03;

/// The gravel's thickness on a grid, and the walls it cannot enter.
pub struct Field {
    pub nu: usize,
    pub nv: usize,
    /// Point spacing along and across the bed, m.
    pub du: f32,
    pub dv: f32,
    pub h: Vec<f32>,
    next: Vec<f32>,
    pub wall: Vec<bool>,
    /// Top of the packed sand at each point, m: the sand below it holds any slope, the loose sand
    /// above it slides. Zero where the sand is all loose.
    pub core: Vec<f32>,
    /// Per-point start-of-slide slope (TAN_START, jittered).
    start: Vec<f32>,
    /// Points that may still slide: per row, the columns (lo, hi) inclusive, empty when lo > hi.
    /// Any slide moves at least FLUX * (tan 38 - tan 34) * spacing, about 0.1 mm, so every
    /// unstable pair touches a point that changed in the last sweep, and these spans hold every
    /// point within two of those: relaxing only inside them keeps the volume exact.
    active: Vec<(usize, usize)>,
    /// Whether any row is active.
    pub sliding: bool,
    /// Points that changed, or may have, since the mesh last read them (same layout).
    pub touched: Option<[usize; 4]>,
}

/// Travel over which a tine's level follows the gravel it crosses, m: the tooth carries what it
/// pushes for about this far, which smooths away the pattern it rakes over.
const CARRY_REACH: f32 = 0.15;

/// What each tine carries through a stroke.
#[derive(Default, Clone)]
pub struct Load {
    /// The level each lane is raked to, following the gravel's mean level along the stroke.
    level: [Option<f32>; TINES],
    /// Gravel each tine holds, thickness times one cell's area (m), positive or owed.
    carry: [f32; TINES],
    /// The cells each lane shaped last, where the load is set down when the stroke ends.
    last: [Vec<usize>; TINES],
}

/// Distance from p to the segment ab, and where along it p falls (0 at a, 1 at b).
fn segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    let along = (p - a).dot(ab) / ab.length_squared().max(1e-12);
    ((a + ab * t - p).length(), along)
}

impl Field {
    pub fn new(nu: usize, nv: usize, du: f32, dv: f32, h: Vec<f32>, wall: Vec<bool>) -> Self {
        // 5% jitter on where each point starts to slide (Sumner's roughness), from a fixed hash.
        let start = (0..nu * nv)
            .map(|c| {
                let x = (c as u32)
                    .wrapping_mul(0x9E37_79B9)
                    .rotate_left(13)
                    .wrapping_mul(0x85EB_CA6B);
                TAN_START * (1.0 + 0.05 * ((x >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0))
            })
            .collect();
        Self {
            nu,
            nv,
            du,
            dv,
            next: h.clone(),
            core: vec![0.0; nu * nv],
            h,
            wall,
            start,
            active: vec![(usize::MAX, 0); nv],
            sliding: false,
            touched: None,
        }
    }

    /// Reads tools/karesansui.py's field file.
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if b.len() < 16 || &b[..8] != b"RILLGRV1" {
            return Err(format!("{}: not a gravel field", path.display()));
        }
        let nu = u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize;
        let nv = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        if (nu, nv) != (NU, NV) || b.len() != 16 + nu * nv * 5 {
            return Err(format!(
                "{}: {nu} by {nv}, expected {NU} by {NV}",
                path.display()
            ));
        }
        let h = b[16..16 + nu * nv * 4]
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let wall = b[16 + nu * nv * 4..].iter().map(|&w| w != 0).collect();
        let mut f = Self::new(
            nu,
            nv,
            GARDEN_U / (nu - 1) as f32,
            GARDEN_V / (nv - 1) as f32,
            h,
            wall,
        );
        // Settle the drawn pattern once, everywhere, so the rest of the bed is known to be still.
        f.wake([0, nu - 1, 0, nv - 1]);
        let mut sweeps = 0;
        while f.sliding && sweeps < 400 {
            f.relax();
            sweeps += 1;
        }
        if f.sliding {
            return Err(format!(
                "{}: still sliding after {sweeps} sweeps",
                path.display()
            ));
        }
        Ok(f)
    }

    /// Marks points (i0, i1, j0, j1) and two around them as able to slide.
    pub(crate) fn wake(&mut self, [i0, i1, j0, j1]: [usize; 4]) {
        let r = [
            i0.saturating_sub(2),
            (i1 + 2).min(self.nu - 1),
            j0.saturating_sub(2),
            (j1 + 2).min(self.nv - 1),
        ];
        for span in &mut self.active[r[2]..=r[3]] {
            *span = (span.0.min(r[0]), span.1.max(r[1]));
        }
        self.sliding = true;
        self.touched = Some(match self.touched {
            Some(a) => [
                a[0].min(r[0]),
                a[1].max(r[1]),
                a[2].min(r[2]),
                a[3].max(r[3]),
            ],
            None => r,
        });
    }

    /// Gravel volume, m^3.
    pub fn volume(&self) -> f64 {
        self.h.iter().map(|&h| h as f64).sum::<f64>() * (self.du * self.dv) as f64
    }

    /// Sweeps the tines from `from` to `to` (bed coordinates, m). Each tine owns a lane as wide
    /// as the tine pitch; where its path crossed this frame, the lane takes the shape a tooth
    /// leaves (a groove under the tine and walls rising at the angle of repose to a ridge
    /// halfway to the next tine). The shape sits at the lane's level, which follows the mean of
    /// the gravel crossed over the last [`CARRY_REACH`]; the tine carries the difference.
    /// Returns the volume moved, m^3.
    pub fn stamp(&mut self, load: &mut Load, from: &[Vec2; TINES], to: &[Vec2; TINES]) -> f32 {
        if from
            .iter()
            .zip(to)
            .all(|(a, b)| a.distance_squared(*b) < 1e-10)
        {
            return 0.0;
        }
        let half = TINE_PITCH / 2.0;
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        for (a, b) in from.iter().zip(to) {
            lo = lo.min(a.min(*b));
            hi = hi.max(a.max(*b));
        }
        let cell = |x: f32, d: f32, n: usize| (x / d).round().clamp(0.0, (n - 1) as f32) as usize;
        let (i0, i1) = (
            cell(lo.x - half, self.du, self.nu),
            cell(hi.x + half, self.du, self.nu),
        );
        let (j0, j1) = (
            cell(lo.y - half, self.dv, self.nv),
            cell(hi.y + half, self.dv, self.nv),
        );
        // Each lane's cells this frame, with the groove's depth profile at each.
        let mut lanes: [Vec<(usize, f32)>; TINES] = Default::default();
        for j in j0..=j1 {
            for i in i0..=i1 {
                let c = j * self.nu + i;
                if self.wall[c] {
                    continue;
                }
                let p = Vec2::new(i as f32 * self.du, j as f32 * self.dv);
                let (mut nearest, mut tine) = (f32::MAX, None);
                for k in 0..TINES {
                    let (d, along) = segment(p, from[k], to[k]);
                    // Swept this frame: beside the path, not behind its start (last frame's).
                    if d < half && along > 0.0 && along <= 1.0 && d < nearest {
                        (nearest, tine) = (d, Some(k));
                    }
                }
                if let Some(k) = tine {
                    lanes[k].push((c, nearest * TAN_STOP));
                }
            }
        }
        self.wake([i0, i1, j0, j1]);
        let mut moved = 0.0;
        for (k, lane) in lanes.iter().enumerate() {
            if lane.is_empty() {
                continue;
            }
            let n = lane.len() as f32;
            let mean = lane.iter().map(|&(c, _)| self.h[c]).sum::<f32>() / n;
            let shape = lane.iter().map(|&(_, s)| s).sum::<f32>() / n;
            let follow = (from[k].distance(to[k]) / CARRY_REACH).min(1.0);
            let level = load.level[k].map_or(mean, |l| l + (mean - l) * follow);
            load.level[k] = Some(level);
            // The groove's floor; too thin a layer is just leveled.
            let floor = level - shape;
            let mut last = Vec::with_capacity(lane.len());
            for &(c, s) in lane {
                let h = if floor >= 0.0 { floor + s } else { level };
                moved += (h - self.h[c]).abs();
                load.carry[k] += self.h[c] - h;
                self.h[c] = h;
                // The tine cuts through packed sand; what it cut rides on it, loose.
                self.core[c] = self.core[c].min(h);
                last.push(c);
            }
            load.last[k] = last;
        }
        moved * 0.5 * self.du * self.dv
    }

    /// Ends a stroke: each tine sets down what it carries over the cells it shaped last (or takes
    /// what it owes from them), so the stroke keeps the volume.
    pub fn release(&mut self, load: &mut Load) {
        for k in 0..TINES {
            let cells = std::mem::take(&mut load.last[k]);
            if let (Some(lo), Some(hi)) = (cells.iter().min(), cells.iter().max()) {
                // Rows are contiguous: wake the rows the cells span, edge to edge.
                self.wake([0, self.nu - 1, lo / self.nu, hi / self.nu]);
            }
            let mut carry = std::mem::take(&mut load.carry[k]);
            // A debt larger than the cells hold is taken in rounds from what is left.
            for _ in 0..4 {
                let live: Vec<usize> = cells
                    .iter()
                    .copied()
                    .filter(|&c| carry > 0.0 || self.h[c] > 0.0)
                    .collect();
                if live.is_empty() || carry == 0.0 {
                    break;
                }
                let each = carry / live.len() as f32;
                for c in live {
                    let h = (self.h[c] + each).max(0.0);
                    carry -= h - self.h[c];
                    self.h[c] = h;
                }
            }
        }
        *load = Load::default();
    }

    /// Presses a footprint into the gravel at `at` (bed coordinates, m), the toe toward
    /// `heading` (a unit vector in bed coordinates); `side` is -1 for a left foot, 1 for a right.
    /// Inside the sole the gravel is pushed down to a flat floor below the mean level it had
    /// there, so the raked lines stop at the print's edge: 13 mm at the heel, which strikes
    /// first and hardest, 9 mm under the arch and ball, 12 mm at the toe, which pushes off. The
    /// rake's own grooves run 8 mm either side of the mean, so a shallower print is lost in them.
    /// What the sole displaces heaps into a rim up to 3 cm outside it, more at the toe, where
    /// the push-off throws it, and the slumping then sets the print's walls at the angle of
    /// repose. Nothing goes in or out of a wall. Returns the volume moved, m^3.
    pub fn press(&mut self, at: Vec2, heading: Vec2, side: f32) -> f32 {
        const RIM: f32 = 0.03;
        let fwd = heading.normalize_or(Vec2::X);
        let out = fwd.perp() * side.signum();
        // The sole in the foot's frame (a toward the toe, b toward the outside), meters: about a
        // 27 cm shoe. Negative inside, roughly meters from the outline.
        let sole = |a: f32, b: f32| {
            let ellipse = |ca: f32, cb: f32, ra: f32, rb: f32| {
                (Vec2::new((a - ca) / ra, (b - cb) / rb).length() - 1.0) * ra.min(rb)
            };
            let heel = ellipse(-0.085, 0.0, 0.045, 0.036);
            let ball = ellipse(0.045, -0.004, 0.085, 0.047);
            // The arch is narrower on the inside of the foot.
            let arch = segment(
                Vec2::new(a, b),
                Vec2::new(-0.085, 0.006),
                Vec2::new(0.04, 0.008),
            )
            .0 - 0.028;
            heel.min(ball).min(arch)
        };
        let depth = |a: f32| {
            let heel = 1.0 - crate::bed::smoothstep(-0.07, -0.02, a);
            let toe = crate::bed::smoothstep(0.06, 0.12, a);
            0.009 + 0.004 * heel + 0.003 * toe
        };
        let reach = 0.13 + RIM;
        let cell = |x: f32, d: f32, n: usize| (x / d).round().clamp(0.0, (n - 1) as f32) as usize;
        let (i0, i1) = (
            cell(at.x - reach, self.du, self.nu),
            cell(at.x + reach, self.du, self.nu),
        );
        let (j0, j1) = (
            cell(at.y - reach, self.dv, self.nv),
            cell(at.y + reach, self.dv, self.nv),
        );
        if i0 == i1 || j0 == j1 {
            return 0.0;
        }
        // Each cell near the foot: (index, distance from the outline, along the foot).
        let mut inside = Vec::new();
        let mut rim = Vec::new();
        for j in j0..=j1 {
            for i in i0..=i1 {
                let c = j * self.nu + i;
                if self.wall[c] {
                    continue;
                }
                let d = Vec2::new(i as f32 * self.du, j as f32 * self.dv) - at;
                let (a, b) = (d.dot(fwd), d.dot(out));
                let s = sole(a, b);
                if s < 0.0 {
                    inside.push((c, a));
                } else if s < RIM {
                    rim.push((c, s, a));
                }
            }
        }
        if inside.is_empty() || rim.is_empty() {
            return 0.0;
        }
        let level = inside.iter().map(|&(c, _)| self.h[c]).sum::<f32>() / inside.len() as f32;
        let mut moved = 0.0;
        for &(c, a) in &inside {
            let floor = (level - depth(a)).max(0.0);
            if self.h[c] > floor {
                moved += self.h[c] - floor;
                self.h[c] = floor;
                self.core[c] = self.core[c].min(floor);
            }
        }
        let weight = |s: f32, a: f32| {
            (1.0 - s / RIM).powi(2) * (1.0 + 0.8 * crate::bed::smoothstep(0.03, 0.12, a))
        };
        let total: f32 = rim.iter().map(|&(_, s, a)| weight(s, a)).sum();
        for &(c, s, a) in &rim {
            self.h[c] += moved * weight(s, a) / total;
        }
        self.wake([i0, i1, j0, j1]);
        moved * self.du * self.dv
    }

    /// One whole rake stroke from `from` to `to` (bed coordinates, m), the head held across the
    /// stroke, in steps of a frame at the rake's top speed, then left to settle.
    pub fn pull(&mut self, from: Vec2, to: Vec2) {
        let axis = (to - from).perp().normalize_or(Vec2::Y);
        let steps = ((to - from).length() / (MAX_SPEED / 60.0)).ceil().max(1.0) as usize;
        let mut load = Load::default();
        for s in 0..steps {
            let a = from.lerp(to, s as f32 / steps as f32);
            let b = from.lerp(to, (s + 1) as f32 / steps as f32);
            self.stamp(&mut load, &tines(a, axis), &tines(b, axis));
            for _ in 0..SWEEPS {
                self.relax();
            }
        }
        self.release(&mut load);
        for _ in 0..SETTLE_SWEEPS {
            if !self.sliding {
                break;
            }
            self.relax();
        }
    }

    /// One relaxation sweep over the points that may slide; returns the largest change, m.
    pub fn relax(&mut self) -> f32 {
        const N: [(i32, i32); 8] = [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];
        if !self.sliding {
            return 0.0;
        }
        let (nu, nv) = (self.nu, self.nv);
        let active = std::mem::replace(&mut self.active, vec![(usize::MAX, 0); nv]);
        let diag = self.du.hypot(self.dv);
        let dist = [self.du, self.du, self.dv, self.dv, diag, diag, diag, diag];
        let (h, wall, start, core) = (&self.h, &self.wall, &self.start, &self.core);
        // Per row: the largest change and the columns that changed.
        let rows: Vec<(f32, usize, usize)> = self
            .next
            .par_chunks_mut(nu)
            .enumerate()
            .map(|(j, row)| {
                let (mut most, mut lo, mut hi) = (0.0f32, usize::MAX, 0);
                let (i0, i1) = active[j];
                if i0 > i1 {
                    return (most, lo, hi);
                }
                for (i, out) in row.iter_mut().enumerate().take(i1 + 1).skip(i0) {
                    let c = j * nu + i;
                    let hc = h[c];
                    if wall[c] {
                        *out = hc;
                        continue;
                    }
                    // Loose sand above the packed core, the most this point can give; each
                    // neighbor takes at most an eighth of it, so the core is never dug into.
                    let loose = loose_share(hc, core[c]);
                    let mut delta = 0.0;
                    for (&(di, dj), &d) in N.iter().zip(&dist) {
                        let (ni, nj) = (i as i32 + di, j as i32 + dj);
                        if ni < 0 || nj < 0 || ni >= nu as i32 || nj >= nv as i32 {
                            continue;
                        }
                        let n = nj as usize * nu + ni as usize;
                        if wall[n] {
                            continue;
                        }
                        // Both points of a pair evaluate the same expression: hc - hn here is
                        // exactly -(hn - hc) there, and each side caps the flow by the loose sand
                        // of the point that gives it.
                        let dh = hc - h[n];
                        if dh > start[c] * d {
                            delta -= (FLUX * (dh - TAN_STOP * d)).min(loose);
                        } else if -dh > start[n] * d {
                            let given = loose_share(h[n], core[n]);
                            delta += (FLUX * (-dh - TAN_STOP * d)).min(given);
                        }
                    }
                    *out = hc + delta;
                    if delta != 0.0 {
                        most = most.max(delta.abs());
                        (lo, hi) = (lo.min(i), hi.max(i));
                    }
                }
                (most, lo, hi)
            })
            .collect();
        for (j, &(i0, i1)) in active.iter().enumerate() {
            if i0 <= i1 {
                let span = j * nu + i0..j * nu + i1 + 1;
                self.h[span.clone()].copy_from_slice(&self.next[span]);
            }
        }
        self.sliding = false;
        let mut most = 0.0f32;
        for (j, &(m, lo, hi)) in rows.iter().enumerate() {
            if lo <= hi {
                most = most.max(m);
                self.wake([lo, hi, j, j]);
            }
        }
        most
    }
}

/// Blood on the gravel (phase 8, the duel): liters at each point of the field's grid, fed by the
/// drops that land there (`stain::fall_drops`). Blood soaks into the bed between the chips up to
/// [`BLOOD_SOAK`] a point, a share of the void under a square centimeter of a 3 cm bed (porosity
/// about 0.4, so 1.2 mL of void; blood fills the top third before it spreads, an estimate). Past
/// that it runs to the four neighbors until it fits, so a pool spreads and the volume is kept to
/// the last bit: each transfer is taken from one point and given to another. It browns as it
/// dries, with a time constant of [`BLOOD_DRY`].
#[derive(Clone, Debug)]
pub struct Blood {
    pub nu: usize,
    pub nv: usize,
    pub l: Vec<f32>,
    /// Seconds since blood first reached each point.
    pub age: Vec<f32>,
    /// Points that hold blood.
    act: Vec<u32>,
    on: Vec<bool>,
    /// Liters landed in all, and whether the map needs redrawing.
    pub landed: f64,
    pub changed: bool,
}

/// Liters a grid point (about 1 cm square) soaks up before blood runs on: 0.4 mL.
pub const BLOOD_SOAK: f32 = 4.0e-4;
/// Liters that make a point read as fully covered: a 0.05 mL drop splashes over a centimeter.
const BLOOD_SHOW: f32 = 6.0e-5;
/// Drying time constant on the gravel, s (an estimate: thin films of blood on stone go
/// brown within the hour).
const BLOOD_DRY: f32 = 600.0;

impl Blood {
    pub fn new(nu: usize, nv: usize) -> Self {
        Self {
            nu,
            nv,
            l: vec![0.0; nu * nv],
            age: vec![0.0; nu * nv],
            act: Vec::new(),
            on: vec![false; nu * nv],
            landed: 0.0,
            changed: false,
        }
    }

    fn give(&mut self, c: usize, liters: f32) {
        self.l[c] += liters;
        if !self.on[c] {
            self.on[c] = true;
            self.act.push(c as u32);
        }
    }

    /// A drop of `liters` landing at grid point (`x`, `y`) in grid units, shared over the four
    /// points round it.
    pub fn land(&mut self, x: f32, y: f32, liters: f32) {
        let x = x.clamp(0.0, (self.nu - 1) as f32);
        let y = y.clamp(0.0, (self.nv - 1) as f32);
        let (i, j) = ((x as usize).min(self.nu - 2), (y as usize).min(self.nv - 2));
        let (a, b) = (x - i as f32, y - j as f32);
        let c = j * self.nu + i;
        // The four shares are taken in turn from what is left, so they add up exactly.
        let mut left = liters;
        for (k, w) in [
            (c, (1.0 - a) * (1.0 - b)),
            (c + 1, a * (1.0 - b)),
            (c + self.nu, (1.0 - a) * b),
        ] {
            let part = liters * w;
            self.give(k, part);
            left -= part;
        }
        self.give(c + self.nu + 1, left);
        self.landed += liters as f64;
        self.changed = true;
    }

    /// Liters held.
    pub fn held(&self) -> f64 {
        self.act.iter().map(|&c| self.l[c as usize] as f64).sum()
    }

    /// Points holding blood.
    pub fn points(&self) -> usize {
        self.act.len()
    }

    /// `dt` seconds: the excess over what a point soaks runs to its neighbors, and the blood
    /// ages.
    pub fn step(&mut self, dt: f32) {
        for &c in &self.act {
            self.age[c as usize] += dt;
        }
        for _ in 0..4 {
            let mut moved = false;
            let mut k = 0;
            while k < self.act.len() {
                let c = self.act[k] as usize;
                k += 1;
                let excess = self.l[c] - BLOOD_SOAK;
                if excess <= 1e-9 {
                    continue;
                }
                let (i, j) = (c % self.nu, c / self.nu);
                let mut nb = [usize::MAX; 4];
                if i > 0 {
                    nb[0] = c - 1;
                }
                if i + 1 < self.nu {
                    nb[1] = c + 1;
                }
                if j > 0 {
                    nb[2] = c - self.nu;
                }
                if j + 1 < self.nv {
                    nb[3] = c + self.nu;
                }
                let share = excess * 0.2;
                for &n in nb.iter().filter(|&&n| n != usize::MAX) {
                    self.l[c] -= share;
                    self.give(n, share);
                    moved = true;
                }
            }
            if !moved {
                break;
            }
            self.changed = true;
        }
    }

    /// The map's texel for point `c`: coverage, how dry, how wet (liquid), and 1.
    pub fn texel(&self, c: usize) -> [u8; 4] {
        let l = self.l[c];
        if l <= 0.0 {
            return [0, 0, 0, 255];
        }
        let cover = 1.0 - (-l / BLOOD_SHOW).exp();
        let dry = 1.0 - (-self.age[c] / BLOOD_DRY).exp();
        let wet = (-self.age[c] / (0.3 * BLOOD_DRY)).exp() * (l / BLOOD_SOAK).min(1.0).sqrt();
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(cover), q(dry), q(wet), 255]
    }
}

/// Ages the blood on the gravel and redraws its map ten times a second, once there is any.
pub fn show_blood(
    time: Res<Time>,
    gravel: Option<ResMut<Gravel>>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<GravelMaterial>>,
    mut clock: Local<f32>,
    mut map: Local<Option<Handle<Image>>>,
    mut cost: Local<(f64, u32)>,
) {
    let Some(mut gravel) = gravel else { return };
    if gravel.blood.act.is_empty() {
        return;
    }
    *clock += time.delta_secs();
    if *clock < 0.1 {
        return;
    }
    let dt = std::mem::take(&mut *clock);
    let t0 = std::time::Instant::now();
    let blood = &mut gravel.blood;
    blood.step(dt);
    blood.changed = false;
    let (nu, nv) = (blood.nu, blood.nv);
    let handle = map.get_or_insert_with(|| {
        let mut img = Image::new(
            bevy::render::render_resource::Extent3d {
                width: nu as u32,
                height: nv as u32,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            vec![0u8; nu * nv * 4],
            bevy::render::render_resource::TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        img.sampler = bevy::image::ImageSampler::linear();
        let h = images.add(img);
        for (_, m) in mats.iter_mut() {
            m.extension.blood = Vec4::new(1.0, 0.0, 0.0, 0.0);
            m.extension.blood_map = Some(h.clone());
        }
        info!("gravel: blood on the gravel; its map is on");
        h
    });
    if let Some(mut img) = images.get_mut(&*handle)
        && let Some(px) = img.data.as_mut()
    {
        for &c in &blood.act {
            let c = c as usize;
            px[c * 4..c * 4 + 4].copy_from_slice(&blood.texel(c));
        }
    }
    cost.0 += t0.elapsed().as_secs_f64();
    cost.1 += 1;
    if cost.1 == 60 {
        debug!(
            "gravel: blood {:.4} ms an update at 10 Hz (mean of 60), {} points wet with it, {:.1} mL held",
            cost.0 * 1e3 / 60.0,
            blood.act.len(),
            blood.held() * 1e3
        );
        *cost = default();
    }
}

/// The garden's gravel: its field, mesh and settling state.
#[derive(Resource)]
pub struct Gravel {
    pub field: Field,
    /// Blood on it (the duel).
    pub blood: Blood,
    /// World height of the gravel's floor.
    pub base: f32,
    xz: Vec<Vec2>,
    mesh: Handle<Mesh>,
}

impl Gravel {
    /// The rest surface's world height.
    pub fn surface(&self) -> f32 {
        self.base + REST
    }

    /// The sand's world height at garden point `uv` (m), between grid points bilinearly; the
    /// rest surface outside the bed.
    pub fn height_at(&self, uv: Vec2) -> f32 {
        let f = &self.field;
        let (x, y) = (uv.x / f.du, uv.y / f.dv);
        if !(x >= 0.0 && y >= 0.0 && x <= (f.nu - 1) as f32 && y <= (f.nv - 1) as f32) {
            return self.surface();
        }
        let (i, j) = ((x as usize).min(f.nu - 2), (y as usize).min(f.nv - 2));
        let (a, b) = (x - i as f32, y - j as f32);
        let h = |i: usize, j: usize| f.h[j * f.nu + i];
        let lo = h(i, j) + (h(i + 1, j) - h(i, j)) * a;
        let hi = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * a;
        self.base + lo + (hi - lo) * b
    }

    /// Where a ray first meets the sand inside the bed, as (world point, garden point): marched
    /// down from above the tallest sand the garden holds (the moon-viewing cone), then refined.
    pub fn pick(&self, ray: Ray3d) -> Option<(Vec3, Vec2)> {
        let dy = ray.direction.y;
        if dy > -1e-3 {
            return None;
        }
        let top = self.base + REST + crate::tsukimi::CONE_HEIGHT + 0.06;
        let t_of = |y: f32| (y - ray.origin.y) / dy;
        let (t0, t1) = (t_of(top).max(0.0), t_of(self.base));
        let above = |t: f32| {
            let p = ray.origin + *ray.direction * t;
            p.y - self.height_at(garden_uv(p.x, p.z))
        };
        // Steps of a centimeter or so along the bed; the sand's slopes are gentler than the ray
        // over all but the cone's sides, where the refinement below takes over.
        let steps = ((t1 - t0) * ray.direction.xz().length() / 0.01).clamp(16.0, 1024.0) as usize;
        let mut prev = t0;
        for k in 1..=steps {
            let t = t0 + (t1 - t0) * k as f32 / steps as f32;
            if above(t) <= 0.0 {
                let (mut lo, mut hi) = (prev, t);
                for _ in 0..12 {
                    let mid = 0.5 * (lo + hi);
                    if above(mid) > 0.0 { lo = mid } else { hi = mid }
                }
                let p = ray.origin + *ray.direction * hi;
                let uv = garden_uv(p.x, p.z);
                return (uv.x > 0.0 && uv.y > 0.0 && uv.x < GARDEN_U && uv.y < GARDEN_V)
                    .then_some((p, uv));
            }
            prev = t;
        }
        None
    }

    fn position(&self, i: usize, j: usize) -> Vec3 {
        let c = j * self.field.nu + i;
        Vec3::new(self.xz[c].x, self.base + self.field.h[c], self.xz[c].y)
    }

    fn normal(&self, i: usize, j: usize) -> Vec3 {
        let (nu, nv) = (self.field.nu, self.field.nv);
        let tu = self.position((i + 1).min(nu - 1), j) - self.position(i.saturating_sub(1), j);
        let tv = self.position(i, (j + 1).min(nv - 1)) - self.position(i, j.saturating_sub(1));
        tu.cross(tv).normalize_or(Vec3::Y)
    }

    /// Rewrites the vertices of points (i0, i1, j0, j1) in place.
    fn write(
        &self,
        positions: &mut [[f32; 3]],
        normals: &mut [[f32; 3]],
        [i0, i1, j0, j1]: [usize; 4],
    ) {
        let nu = self.field.nu;
        let rows = j0 * nu..(j1 + 1) * nu;
        positions[rows.clone()]
            .par_chunks_mut(nu)
            .zip(normals[rows].par_chunks_mut(nu))
            .enumerate()
            .for_each(|(r, (p, n))| {
                for i in i0..=i1 {
                    p[i] = self.position(i, j0 + r).to_array();
                    n[i] = self.normal(i, j0 + r).to_array();
                }
            });
    }

    /// Builds the mesh and the resource. `level` is the garden's ground; the gravel's floor sits
    /// `lift` above it, less the rest thickness.
    pub fn new(field: Field, level: f32, lift: f32, meshes: &mut Assets<Mesh>) -> Self {
        let (nu, nv) = (field.nu, field.nv);
        let xz = (0..nu * nv)
            .map(|c| garden_xz((c % nu) as f32 * field.du, (c / nu) as f32 * field.dv))
            .collect();
        let mut g = Self {
            blood: Blood::new(nu, nv),
            field,
            base: level + lift - REST,
            xz,
            mesh: Handle::default(),
        };
        let (mut positions, mut normals) = (vec![[0.0; 3]; nu * nv], vec![[0.0; 3]; nu * nv]);
        g.write(&mut positions, &mut normals, [0, nu - 1, 0, nv - 1]);
        g.field.touched = None;
        let uvs: Vec<[f32; 2]> = (0..nu * nv)
            .map(|c| {
                [
                    (c % nu) as f32 / (nu - 1) as f32,
                    (c / nu) as f32 / (nv - 1) as f32,
                ]
            })
            .collect();
        let mut indices = Vec::with_capacity((nu - 1) * (nv - 1) * 6);
        for j in 0..nv - 1 {
            for i in 0..nu - 1 {
                let a = (j * nu + i) as u32;
                let (b, c) = (a + 1, a + nu as u32);
                // Wound so the face points up: v runs away from the river, toward -z on this bank.
                indices.extend_from_slice(&[a, b, c, b, c + 1, c]);
            }
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices));
        if let Err(e) = mesh.generate_tangents() {
            warn!("gravel tangents: {e}");
        }
        g.mesh = meshes.add(mesh);
        g
    }

    pub fn mesh(&self) -> Handle<Mesh> {
        self.mesh.clone()
    }
}

/// The rake model's parts, children of one entity placed by [`rake`].
#[derive(Component)]
pub struct Rake;

/// Spawns the rake, hidden until the rake brush is picked.
pub fn spawn_rake(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let wood = materials.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.34, 0.24),
        perceptual_roughness: 0.75,
        ..default()
    });
    let head = meshes.add(Cuboid::new(
        TINE_PITCH * (TINES as f32 - 1.0) + 0.06,
        0.035,
        0.03,
    ));
    let tine = meshes.add(Cuboid::new(0.01, 0.06, 0.012));
    let handle = meshes.add(Cylinder::new(0.014, 1.6));
    // The handle leans back toward the raker at 40 degrees from the ground.
    let lean = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 40f32.to_radians());
    commands
        .spawn((
            Transform::default(),
            Visibility::Hidden,
            Rake,
            Name::new("rake"),
        ))
        .with_children(|r| {
            r.spawn((
                Mesh3d(head),
                MeshMaterial3d(wood.clone()),
                Transform::from_xyz(0.0, 0.03, 0.0),
            ));
            for k in 0..TINES {
                let x = (k as f32 - (TINES as f32 - 1.0) / 2.0) * TINE_PITCH;
                r.spawn((
                    Mesh3d(tine.clone()),
                    MeshMaterial3d(wood.clone()),
                    Transform::from_xyz(x, 0.0, 0.0),
                ));
            }
            let dir = lean * Vec3::Y;
            r.spawn((
                Mesh3d(handle),
                MeshMaterial3d(wood),
                Transform::from_translation(Vec3::new(0.0, 0.03, 0.0) + dir * 0.8)
                    .with_rotation(lean),
            ));
        });
}

/// The rake stroke in progress: the head's position and direction on the bed.
#[derive(Default)]
pub struct Stroke {
    head: Option<(Vec2, Vec2)>,
    load: Load,
    frame: u32,
}

fn tines(center: Vec2, axis: Vec2) -> [Vec2; TINES] {
    std::array::from_fn(|k| center + axis * (k as f32 - (TINES as f32 - 1.0) / 2.0) * TINE_PITCH)
}

/// The rake brush: places the rake under the cursor and, while the left button is held, drags it
/// through the gravel.
#[allow(clippy::too_many_arguments)]
pub fn rake(
    tool: Res<Tool>,
    ui: Res<UiState>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    gravel: Option<ResMut<Gravel>>,
    mut model: Single<(&mut Transform, &mut Visibility), With<Rake>>,
    cli: Res<crate::Cli>,
    mut stroke: Local<Stroke>,
) {
    let Some(mut gravel) = gravel else { return };
    // `--rake`: scripted strokes halfway to the screenshot.
    stroke.frame += 1;
    if stroke.frame == cli.after / 2 && !cli.rakes.is_empty() {
        let before = gravel.field.volume();
        for &[u0, v0, u1, v1] in &cli.rakes {
            gravel.field.pull(Vec2::new(u0, v0), Vec2::new(u1, v1));
        }
        info!(
            "raked {} strokes; gravel volume {:+.2e} relative",
            cli.rakes.len(),
            gravel.field.volume() / before - 1.0
        );
    }
    // `--prints`: a walk's footprints along each line, steps 0.65 m apart, feet 9 cm either side.
    if stroke.frame == cli.after / 2 {
        for &[u0, v0, u1, v1] in &cli.prints {
            let (a, b) = (Vec2::new(u0, v0), Vec2::new(u1, v1));
            let heading = (b - a).normalize_or(Vec2::X);
            let steps = ((b - a).length() / 0.65).floor() as usize;
            for s in 0..=steps {
                let side = if s % 2 == 0 { 1.0 } else { -1.0 };
                let at = a + heading * (s as f32 * 0.65) + heading.perp() * 0.09 * side;
                gravel.field.press(at, heading, side);
            }
        }
    }
    if cli.scripted() {
        // A scripted shot shows the rake where the last stroke ended, still in the gravel.
        let last = cli.rakes.last().filter(|_| stroke.frame >= cli.after / 2);
        *model.1 = if last.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(&[u0, v0, u1, v1]) = last {
            let (a, b) = (garden_xz(u0, v0), garden_xz(u1, v1));
            let along = (b - a).normalize_or(Vec2::X);
            // Raked by pulling: the handle points the way the head moved.
            *model.0 = place(&gravel, b, Vec3::new(along.y, 0.0, -along.x), true);
        }
        return;
    }
    let (cam, cam_tf) = *camera;
    let hit = (tool.brush == Brush::Rake && !ui.pointer_over)
        .then(|| window.cursor_position())
        .flatten()
        .and_then(|c| cam.viewport_to_world(cam_tf, c).ok())
        .and_then(|ray| gravel.pick(ray));
    let Some((p, target)) = hit else {
        *model.1 = Visibility::Hidden;
        if stroke.head.take().is_some() {
            gravel.field.release(&mut stroke.load);
        }
        return;
    };
    // The head lies across the line to the raker; on the bed, as a unit vector.
    // At rest the head lies across the line to the raker; on the bed, as a unit vector.
    let toward = (cam_tf.translation() - p).with_y(0.0).normalize_or(Vec3::Z);
    let mut axis =
        (garden_uv(p.x + toward.z * 0.01, p.z - toward.x * 0.01) - target).normalize_or(Vec2::X);
    let down = mouse.pressed(MouseButton::Left);
    let mut center = target;
    if down {
        if let Some((last, last_axis)) = stroke.head {
            // The head follows the cursor no faster than a gardener pulls a rake, and turns to
            // lie across the way it moves, as a pulled rake does.
            let step = MAX_SPEED * time.delta_secs().max(1e-3);
            center = last + (target - last).clamp_length_max(step);
            axis = last_axis;
            let m = center - last;
            if m.length() > 1e-4 {
                let across = m.perp().normalize();
                let across = if across.dot(last_axis) < 0.0 {
                    -across
                } else {
                    across
                };
                axis = last_axis.lerp(across, 0.35).normalize_or(across);
            }
            gravel.field.stamp(
                &mut stroke.load,
                &tines(last, last_axis),
                &tines(center, axis),
            );
        }
        stroke.head = Some((center, axis));
    } else if stroke.head.take().is_some() {
        gravel.field.release(&mut stroke.load);
    }
    // The model: the head along `axis` in the world, the handle on the side toward the raker.
    let xz = garden_xz(center.x, center.y);
    let ahead = garden_xz(center.x + axis.x * 0.01, center.y + axis.y * 0.01) - xz;
    let mut axis_w = Vec3::new(ahead.x, 0.0, ahead.y).normalize_or(Vec3::X);
    if axis_w.cross(Vec3::Y).dot(toward) < 0.0 {
        axis_w = -axis_w;
    }
    *model.0 = place(&gravel, xz, axis_w, down);
    *model.1 = Visibility::Inherited;
}

/// The rake's transform with its head at world (x, z), across `axis`, lowered into the gravel or
/// held just above it. The handle runs back along the head's local +z.
fn place(gravel: &Gravel, xz: Vec2, axis: Vec3, down: bool) -> Transform {
    // The sand under the head, at its middle and both ends: lowered, the head sits in it at its
    // mean height; held up, it clears the highest of them.
    let under = [-0.15, 0.0, 0.15].map(|a| {
        let p = Vec2::new(xz.x + axis.x * a, xz.y + axis.z * a);
        gravel.height_at(garden_uv(p.x, p.y)) - gravel.base
    });
    let sand = if down {
        under.iter().sum::<f32>() / 3.0
    } else {
        under.iter().copied().fold(f32::MIN, f32::max)
    };
    let y = gravel.base + sand + if down { 0.03 - PENETRATION } else { 0.05 };
    let rot = Quat::from_mat3(&Mat3::from_cols(axis, Vec3::Y, axis.cross(Vec3::Y)));
    Transform::from_xyz(xz.x, y, xz.y).with_rotation(rot)
}

/// Presses a footprint into the gravel for each step taken on it (`walk::Footfall`). The
/// prints stay until the rake goes over them.
pub fn footprints(
    mut footfalls: MessageReader<crate::walk::Footfall>,
    gravel: Option<ResMut<Gravel>>,
) {
    let Some(mut gravel) = gravel else {
        footfalls.clear();
        return;
    };
    for step in footfalls.read() {
        if step.surface != crate::walk::Surface::Gravel {
            continue;
        }
        let at = garden_uv(step.pos.x, step.pos.z);
        if !(0.0..GARDEN_U).contains(&at.x) || !(0.0..GARDEN_V).contains(&at.y) {
            continue;
        }
        // The heading in the garden's frame, which runs the other way across the river.
        let ahead = step.pos.xz() + step.heading * 0.1;
        let heading = garden_uv(ahead.x, ahead.y) - at;
        let side = match step.foot {
            crate::walk::Foot::Left => -1.0,
            crate::walk::Foot::Right => 1.0,
        };
        // The garden's frame is mirrored, so a foot's outside flips with it.
        gravel.field.press(at, heading, -side);
    }
}

/// Lets the gravel slump after the rake, and rewrites the mesh while it moves.
pub fn settle(gravel: Option<ResMut<Gravel>>, mut meshes: ResMut<Assets<Mesh>>) {
    let Some(mut gravel) = gravel else { return };
    if gravel.field.sliding {
        for _ in 0..SWEEPS {
            gravel.field.relax();
        }
    }
    let Some(span) = gravel.field.touched.take() else {
        return;
    };
    let Some(mut mesh) = meshes.get_mut(&gravel.mesh) else {
        return;
    };
    // Both attributes out of the mesh, written in place, and back.
    use bevy::mesh::VertexAttributeValues::Float32x3;
    let (Some(Float32x3(mut p)), Some(Float32x3(mut n))) = (
        mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL),
    ) else {
        return;
    };
    gravel.write(&mut p, &mut n, span);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Field {
        let (nu, nv) = (200, 120);
        let mut wall = vec![false; nu * nv];
        // A stone in the middle.
        for j in 50..70 {
            for i in 90..110 {
                wall[j * nu + i] = true;
            }
        }
        Field::new(nu, nv, 0.01, 0.01, vec![REST; nu * nv], wall)
    }

    #[test]
    fn a_footprint_keeps_the_volume_and_holds_its_shape() {
        let mut f = flat();
        let before = f.volume();
        let at = Vec2::new(0.5, 0.3);
        let moved = f.press(at, Vec2::new(1.0, 0.0), 1.0);
        for _ in 0..SETTLE_SWEEPS {
            if !f.sliding {
                break;
            }
            f.relax();
        }
        let drift = (f.volume() - before).abs() / before;
        assert!(drift < 1e-5, "volume drifted by {drift:e}");
        assert!(moved > 1e-5, "the foot moved only {moved:e} m^3");
        let h = |p: Vec2| f.h[(p.y / f.dv).round() as usize * f.nu + (p.x / f.du).round() as usize];
        // The heel sits deeper than the ball, and the rim stands above the rest level.
        let heel = REST - h(at + Vec2::new(-0.085, 0.0));
        let ball = REST - h(at + Vec2::new(0.03, 0.0));
        assert!(heel > 0.01, "heel only {heel:.4} m deep");
        assert!(heel > ball, "heel {heel:.4} m, ball {ball:.4} m");
        let rim = (0..f.nu * f.nv).map(|c| f.h[c]).fold(0.0f32, f32::max);
        assert!(rim > REST + 0.002, "rim only {:.4} m high", rim - REST);
    }

    /// A packed mound with sides far steeper than loose sand holds at rest; a rake stroke through
    /// it keeps the volume, cuts a channel in the core, and the sand it drags off settles at the
    /// angle of repose. Reshaping builds the mound again.
    #[test]
    fn packed_sand_holds_until_the_rake_cuts_it() {
        let (nu, nv) = (200, 120);
        let mut f = Field::new(nu, nv, 0.01, 0.01, vec![REST; nu * nv], vec![false; nu * nv]);
        let center = Vec2::new(1.0, 0.6);
        // 15 cm high, its sides 60 degrees and more: loose sand would slide to 34.
        for j in 0..nv {
            for i in 0..nu {
                let r = Vec2::new(i as f32 * 0.01, j as f32 * 0.01).distance(center);
                if r < 0.17 {
                    let c = j * nu + i;
                    f.h[c] = REST + 0.15 * ((0.17 - r) / 0.08).min(1.0);
                    f.core[c] = f.h[c];
                }
            }
        }
        f.wake([0, nu - 1, 0, nv - 1]);
        let packed = f.h.clone();
        for _ in 0..300 {
            f.relax();
        }
        assert!(f.h == packed, "the packed mound slumped");
        assert!(!f.sliding, "the packed mound is still settling");

        let before = f.volume();
        // Off center: the head (35 cm) covers rows 55 to 89, the mound rows 43 to 77.
        f.pull(Vec2::new(0.4, 0.72), Vec2::new(1.6, 0.72));
        let mut sweeps = 0;
        while f.sliding && sweeps < 5000 {
            f.relax();
            sweeps += 1;
        }
        assert!(!f.sliding, "the spoil was still sliding after {sweeps} more sweeps");
        let drift = (f.volume() - before).abs() / before;
        assert!(drift < 1e-5, "volume drifted by {drift:e}");
        let mid = 66 * nu + 100;
        assert!(
            f.core[mid] < packed[mid] - 0.03,
            "the rake cut only {:.3} m into the core under its path",
            packed[mid] - f.core[mid]
        );
        // Off the path the mound stands as it was.
        let side = 47 * nu + 100;
        assert!((f.h[side] - packed[side]).abs() < 1e-6, "the mound moved off the rake's path");
        // Loose sand lies no steeper than it slides.
        for j in 0..nv {
            for i in 0..nu - 1 {
                let (c, n) = (j * nu + i, j * nu + i + 1);
                let (hi, lo) = if f.h[c] > f.h[n] { (c, n) } else { (n, c) };
                if f.h[hi] - f.core[hi] > 1e-4 {
                    let s = (f.h[hi] - f.h[lo]) / 0.01;
                    assert!(s < TAN_START * 1.06 + 0.01, "loose slope {s:.3} at ({i}, {j})");
                }
            }
        }

        let added = crate::tsukimi::reshape_cone(&mut f);
        assert!(added.is_finite());
    }

    #[test]
    fn raking_keeps_the_volume() {
        let mut f = flat();
        let before = f.volume();
        // Strokes along the bed, one across it and one into the stone.
        f.pull(Vec2::new(0.1, 0.3), Vec2::new(1.9, 0.3));
        f.pull(Vec2::new(1.9, 0.8), Vec2::new(0.1, 0.8));
        f.pull(Vec2::new(0.5, 0.1), Vec2::new(0.5, 1.1));
        f.pull(Vec2::new(0.3, 0.6), Vec2::new(1.5, 0.6));
        let drift = (f.volume() - before).abs() / before;
        assert!(drift < 1e-5, "volume drifted by {drift:e}");
        assert!(f.h.iter().all(|&h| h >= 0.0), "negative thickness");
    }

    #[test]
    fn the_rake_leaves_ridges_that_hold() {
        let mut f = flat();
        f.pull(Vec2::new(0.1, 0.3), Vec2::new(1.9, 0.3));
        // Across the strip the tines raked, in the middle of the stroke: grooves and ridges.
        let i = 100;
        let column: Vec<f32> = (10..50).map(|j| f.h[j * f.nu + i]).collect();
        let (lo, hi) = column
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
        // Seven grooves 5 cm apart at 34 degrees can hold about 8 mm either side of the rest level.
        assert!(lo < REST - 0.006, "grooves only {:.4} m deep", REST - lo);
        assert!(hi > REST + 0.004, "ridges only {:.4} m high", hi - REST);
        // After settling, no slope is steeper than where gravel starts to slide.
        for j in 1..f.nv - 1 {
            for i in 1..f.nu - 1 {
                let c = j * f.nu + i;
                if f.wall[c] || f.wall[c + 1] {
                    continue;
                }
                let s = (f.h[c + 1] - f.h[c]).abs() / f.du;
                assert!(s < TAN_START * 1.06 + 0.01, "slope {s:.3} at ({i}, {j})");
            }
        }
    }

    #[test]
    fn blood_on_the_gravel_spreads_and_is_kept() {
        let mut b = Blood::new(NU, NV);
        // A pool at one place (25 mL in 0.05 mL drops), drops scattered near it, and some on
        // the bed's edge.
        let mut landed = 0.0f64;
        for k in 0..500 {
            let (x, y) = (200.0 + (k % 7) as f32 * 0.3, 120.0 + (k % 5) as f32 * 0.2);
            b.land(x, y, 5.0e-5);
            landed += 5.0e-5;
            if k % 10 == 0 {
                b.land(0.0, (k / 10) as f32 * 0.5, 5.0e-5);
                landed += 5.0e-5;
            }
            b.step(1.0 / 60.0);
        }
        for _ in 0..600 {
            b.step(0.1);
        }
        let held = b.held();
        println!(
            "gravel blood: {:.3} mL landed, {:.3} mL held on {} points, off by {:.2e} mL",
            landed * 1e3,
            held * 1e3,
            b.points(),
            (held - landed) * 1e3
        );
        assert!(((held - landed) / landed).abs() < 1e-5, "{held} held of {landed}");
        assert!((b.landed - landed).abs() < 1e-9);
        // The pool spread: no point holds much past what it soaks, and the pool covers about
        // 25 mL / 0.4 mL = 62 points or more.
        let most = b.l.iter().copied().fold(0.0f32, f32::max);
        assert!(most < BLOOD_SOAK * 1.6, "a point holds {most} L");
        assert!(b.points() >= 62, "{} points", b.points());
        assert!(b.l.iter().all(|&l| l >= 0.0 && l.is_finite()));
        // A drop's texel shows: covered, fresh, wet.
        let c = 120 * NU + 200;
        let t = b.texel(c);
        assert!(t[0] > 200, "{t:?}");
    }

    /// The frame cost while raking on the full field: `cargo test --release settle_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn settle_cost() {
        let t = std::time::Instant::now();
        let mut f =
            Field::load(&crate::assets_dir().join("textures/karesansui_field.bin")).unwrap();
        println!(
            "load and first settle: {:.0} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
        let mesh_t = std::time::Instant::now();
        let g = Gravel {
            blood: Blood::new(f.nu, f.nv),
            field: Field::new(f.nu, f.nv, f.du, f.dv, f.h.clone(), f.wall.clone()),
            base: 0.0,
            xz: vec![Vec2::ZERO; f.nu * f.nv],
            mesh: Handle::default(),
        };
        let n = f.nu * f.nv;
        g.write(
            &mut vec![[0.0; 3]; n],
            &mut vec![[0.0; 3]; n],
            [0, f.nu - 1, 0, f.nv - 1],
        );
        println!(
            "whole mesh rewrite: {:.2} ms",
            mesh_t.elapsed().as_secs_f64() * 1000.0
        );
        let mut load = Load::default();
        let axis = Vec2::new(-0.6, 1.0).normalize();
        let t = std::time::Instant::now();
        let frames = 120;
        for s in 0..frames {
            // Diagonally across the bed, the worst case for the active spans.
            let d = Vec2::new(0.02, 0.012);
            let a = Vec2::new(0.5, 0.4) + d * s as f32;
            f.stamp(&mut load, &tines(a, axis), &tines(a + d, axis));
            for _ in 0..SWEEPS {
                f.relax();
            }
        }
        let per = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        println!("stamp + {SWEEPS} sweeps: {per:.2} ms a frame");
    }
}
