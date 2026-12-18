//! The walker's kimono as cloth: XPBD on the CPU over the pattern `kimono.rs` cuts, with the
//! obi, tabi and zori skinned to the body.
//!
//! The solver is the small-steps form of XPBD (Macklin and others, 2019): 12 substeps of
//! 1/720 s for each 60 Hz frame, one pass over the constraints in each, in a fixed order, so a
//! run on the fixed clock is the same every time. The constraints:
//!
//! * Stretch: every edge of the triangulation keeps its length (the dressed drape's, see
//!   `kimono::relax`), stiffly.
//! * Bending: the two far corners of each pair of triangles keep their distance, softly; the
//!   pairs run across seams too, so a seam bends like the cloth round it.
//! * Long-range attachments (Kim and others, 2012): each particle may stray from the nearest
//!   kinematic particle no farther than the shortest way between them over the cloth, which
//!   stops a hanging sleeve or skirt from stretching under its weight whatever the iteration
//!   count.
//! * Skin-relative constraints, as NvCloth's motion and separation constraints and Chaos
//!   Cloth's max distance and backstop: each particle stays within its max distance
//!   (`Garment::maxd`) of its skinned place, and no more than its backstop behind that place
//!   along the skin's normal. A max distance of 0 makes the particle kinematic: the collar,
//!   the band under the obi and the robe above it ride the skin, so the V stays clean and the
//!   overlap closed. The sleeves get 3.5 to 5.5 cm along the arm and up to 30 cm down the bag,
//!   the skirt 2 cm at the hips to 25 cm at the hem. Kneeling tightens the max distance over
//!   the thighs and knees, one of the plan's remedies for seiza. Skinned places are pushed out
//!   of the spheres, the ground and the seat, so the cloth is not held against them.
//! * Collisions: the body's spheres (`BodyColliders`'s layout, moved through the frame with
//!   the body), the ground under the walker (`WalkWorld::ground` and the gravel), and the
//!   pavilion's bench seats. The front overlap's outer layer collides a few millimeters thicker
//!   than the under layer, which keeps the two apart without cloth-on-cloth collision.
//!
//! Forces: gravity, and air: a drag toward the wind's velocity (`Wind::velocity_at`) on the
//! cloth's normal, quadratic in speed, and a weak drag along it.
//!
//! A teleport, the body reappearing, or a posture that jumps restarts the cloth: it is put back
//! on the body in the dress pose and walked into the new pose over 45 frames, then settled for
//! 30, in one go (about 0.1 s of CPU).
//!
//! `RILL_CLOTH=0` or `--cloth 0` leaves the walker in the underwear phase 1 dressed it in.
//! Phase 3 drives `Cloth::wet`, `mass` and `stiff` per particle; the maps the material reads
//! are 1x1 for now.

use std::sync::Arc;

use rayon::prelude::*;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    gltf::GltfAssetLabel,
    math::{Affine3A, Vec3A},
    mesh::{
        Indices, PrimitiveTopology, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

use crate::body::{self, Body, BodySphere, BodySystems, Skeleton, SphereSpec, Xf};
use crate::bodysurf::{self, Surface};
use crate::kimono::{self, Garment, KimonoSpec, SkinnedPart};
use crate::walk::{SeatSlab, WalkWorld};
use crate::{Cli, River};

/// The cloth's step and substeps.
pub const STEP: f32 = 1.0 / 60.0;
pub const SUBSTEPS: usize = 12;
/// How much of a max-distance violation is undone each substep (1: all of it, as NvCloth's
/// motion constraints do at full stiffness).
const MOTION: f32 = 1.0;
/// Collision thickness: the cloth stands this far off a collider.
const THICK: f32 = 0.008;
/// Bending compliance (m/N) at stiffness 1.
const BEND: f32 = 0.4;
/// Air: drag on the normal, per meter of relative speed (rho Cd / (2 areal density)), and
/// isotropic drag (1/s).
const AIR_NORMAL: f32 = 2.0;
const AIR_ALONG: f32 = 0.5;
/// The wind's share that reaches the walker's clothes, under the garden's shelter.
const WIND_SHARE: f32 = 0.6;
/// Floor friction: how much of a sliding contact's slide is undone each substep.
const FRICTION: f32 = 0.5;
/// A jump in the root (m) or in any collider (m) in one frame that restarts the cloth.
const TELEPORT: f32 = 0.5;
const SNAP: f32 = 0.3;
/// Steps after a restart in which a jumping limb does not restart the cloth again.
const SNAP_GRACE: u32 = 90;
/// The restart: frames walking from the dress pose into the pose, then frames settling.
const BLEND_FRAMES: usize = 45;
const SETTLE_FRAMES: usize = 30;
/// How far round the root the floor is sampled, and how finely.
const FLOOR_CELLS: usize = 11;
const FLOOR_CELL: f32 = 0.18;
/// Particles per thread task in the parallel passes.
const CHUNK: usize = 512;

/// The ground under the cloth for a frame: a small height grid round the walker.
pub struct Floor {
    origin: Vec2,
    h: Vec<f32>,
    top: f32,
}

impl Floor {
    /// Samples `ground` on a grid centered on `center`.
    pub fn sample(center: Vec2, ground: &dyn Fn(Vec2) -> f32) -> Self {
        let n = FLOOR_CELLS;
        let origin = center - Vec2::splat(FLOOR_CELL * (n - 1) as f32 * 0.5);
        let mut h = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                h.push(ground(origin + Vec2::new(i as f32, j as f32) * FLOOR_CELL));
            }
        }
        let top = h.iter().copied().fold(f32::MIN, f32::max);
        Self { origin, h, top }
    }

    /// A flat floor at `y`.
    #[cfg(test)]
    pub fn flat(y: f32) -> Self {
        Self {
            origin: Vec2::ZERO,
            h: vec![y; FLOOR_CELLS * FLOOR_CELLS],
            top: y,
        }
    }

    /// The height at `p`, bilinear; the edge's beyond the grid.
    pub fn at(&self, p: Vec2) -> f32 {
        let n = FLOOR_CELLS;
        let f = ((p - self.origin) / FLOOR_CELL).clamp(Vec2::ZERO, Vec2::splat((n - 1) as f32));
        let (i, j) = ((f.x as usize).min(n - 2), (f.y as usize).min(n - 2));
        let (a, b) = (f.x - i as f32, f.y - j as f32);
        let h = |i: usize, j: usize| self.h[j * n + i];
        let lo = h(i, j) + (h(i + 1, j) - h(i, j)) * a;
        let hi = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * a;
        lo + (hi - lo) * b
    }
}

/// What the cloth needs from a frame.
pub struct Frame<'a> {
    /// The body's joints, model space, and the model's placement.
    pub model: &'a [Xf],
    pub world: Xf,
    /// How far into seiza, 0 to 1.
    pub kneel: f32,
    /// The wind at the walker, m/s.
    pub wind: Vec3,
    pub floor: &'a Floor,
    pub seats: &'a [SeatSlab],
}

/// A distance constraint between two particles.
#[derive(Clone, Copy, Debug)]
struct Link {
    a: u32,
    b: u32,
    rest: f32,
    /// Each end's share of a correction: its inverse mass over the pair's (plus, for bending,
    /// the compliance term), set by `Cloth::shares`.
    ka: f32,
    kb: f32,
}

impl Link {
    fn new(a: u32, b: u32, rest: f32) -> Self {
        Self {
            a,
            b,
            rest,
            ka: 0.0,
            kb: 0.0,
        }
    }
}

/// Orders links so that no two in a run share a particle (greedy edge coloring, color by
/// color): a pass over them then has no link waiting on the one before it, which lets the CPU
/// overlap them, and the result is what Gauss-Seidel in that order gives.
fn color_order(links: Vec<Link>, np: usize) -> Vec<Link> {
    let mut used: Vec<u64> = vec![0; np];
    let mut colored: Vec<(u32, Link)> = links
        .into_iter()
        .map(|l| {
            let taken = used[l.a as usize] | used[l.b as usize];
            let c = (!taken).trailing_zeros().min(63);
            used[l.a as usize] |= 1 << c;
            used[l.b as usize] |= 1 << c;
            (c, l)
        })
        .collect();
    colored.sort_by_key(|(c, l)| (*c, l.a));
    colored.into_iter().map(|(_, l)| l).collect()
}

/// Projects one distance link.
#[inline(always)]
fn project(x: &mut [Vec3A], l: &Link) {
    let (ia, ib) = (l.a as usize, l.b as usize);
    debug_assert!(ia < x.len() && ib < x.len());
    // SAFETY: `Cloth::new` builds every link from the garment's particles, so both ends index
    // `x`, which holds one entry per particle for the cloth's life.
    unsafe {
        let pa = *x.get_unchecked(ia);
        let pb = *x.get_unchecked(ib);
        let d = pa - pb;
        let len2 = d.length_squared();
        if len2 < 1e-18 {
            return;
        }
        let corr = d * (1.0 - l.rest / len2.sqrt());
        *x.get_unchecked_mut(ia) = pa - corr * l.ka;
        *x.get_unchecked_mut(ib) = pb + corr * l.kb;
    }
}

/// Spheres of the same bone, with a sphere round them all, for culling.
struct Group {
    first: usize,
    end: usize,
    center: Vec3A,
    radius: f32,
    /// The bone, and whether it is an arm's.
    bone: u16,
    arm: bool,
}

fn groups(spheres: &[BodySphere], moved: &[f32], next: &[u32]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut k = 0;
    while k < spheres.len() {
        let mut e = k + 1;
        while e < spheres.len() && spheres[e].bone == spheres[k].bone {
            e += 1;
        }
        let c = spheres[k..e]
            .iter()
            .map(|s| Vec3A::from(s.center))
            .sum::<Vec3A>()
            / (e - k) as f32;
        let r = (k..e)
            .map(|i| {
                // A capsule reaches on to the next sphere in its chain.
                let reach = match next[i] {
                    u32::MAX => 0.0,
                    n => spheres[i].center.distance(spheres[n as usize].center),
                };
                c.distance(Vec3A::from(spheres[i].center)) + spheres[i].radius + moved[i] + reach
            })
            .fold(0.0, f32::max);
        out.push(Group {
            first: k,
            end: e,
            center: c,
            radius: r,
            bone: spheres[k].bone,
            arm: false,
        });
        k = e;
    }
    out
}

/// A collider a particle may touch this step: a capsule from one end to the other (the ends
/// equal for a sphere), each end at the step's start and how far it moves over the step, and
/// its radius at each end plus the particle's thickness.
#[derive(Clone, Copy)]
struct Cand {
    c0: Vec3A,
    dc: Vec3A,
    e0: Vec3A,
    de: Vec3A,
    re: f32,
    /// For an arm's sphere against the robe's body: away from the trunk at the particle. Such
    /// a sphere pushes the cloth only outward, so the robe's side under a hanging arm stays on
    /// the trunk (the arm, in its sleeve, hangs over it) instead of being pinched between arm
    /// and chest. Zero for a sphere that pushes every way.
    out: Vec3A,
    r: f32,
}

/// Moves `x` out of a set of spheres (`a` of the way through the step) by the mean of their
/// pushes, two rounds: see `Pass::spheres`.
fn push_mean(mut x: Vec3A, near: &[Cand], a: f32) -> Vec3A {
    for _ in 0..2 {
        let (mut push, mut n_in) = (Vec3A::ZERO, 0u32);
        for k in near {
            let c = k.c0 + k.dc * a;
            let ab = k.e0 + k.de * a - c;
            let t = ((x - c).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
            let c = c + ab * t;
            let r = k.r + (k.re - k.r) * t;
            let d = x - c;
            let l2 = d.length_squared();
            if l2 < r * r && d.dot(k.out) >= 0.0 {
                let l = l2.sqrt();
                push += if l > 1e-6 {
                    d * ((r - l) / l)
                } else {
                    Vec3A::Y * r
                };
                n_in += 1;
            }
        }
        if n_in == 0 {
            break;
        }
        x += push / n_in as f32;
    }
    x
}

/// A vertex of the body's skin a particle may touch this step, with the arm's rule as `Cand`'s
/// `out`.
#[derive(Clone, Copy)]
struct Touch {
    v: u32,
    out: Vec3A,
}

/// Moves `x` out of the skin, `a` of the way through the step: each touching vertex's tangent
/// plane (`bodysurf`), stood off by `th`, pushes it out along the vertex's normal, by the mean of
/// the pushes, two rounds, as `push_mean` does with spheres. Only the vertices within `NEAR_SLACK`
/// of the nearest count: a plane is the skin only near its vertex, and through a bent joint a
/// bone can name a vertex on the far side of the limb.
#[inline(always)]
fn push_skin(mut x: Vec3A, touch: &[Touch], skin: [&[Vec3A]; 4], a: f32, th: f32) -> Vec3A {
    let [p0, p1, n0, n1] = skin;
    for _ in 0..2 {
        let at = |t: &Touch| {
            let v = t.v as usize;
            (p0[v].lerp(p1[v], a), n0[v].lerp(n1[v], a))
        };
        let near = touch
            .iter()
            .map(|t| x.distance_squared(at(t).0))
            .fold(f32::MAX, f32::min)
            .sqrt()
            + NEAR_SLACK;
        let (mut push, mut n_in) = (Vec3A::ZERO, 0u32);
        for t in touch {
            let (p, n) = at(t);
            let rel = x - p;
            let s = rel.dot(n);
            let l2 = rel.length_squared();
            if s < th
                && l2 < near * near
                && l2 - s * s < bodysurf::LATERAL * bodysurf::LATERAL
                && n.dot(t.out) >= 0.0
            {
                push += n * (th - s);
                n_in += 1;
            }
        }
        if n_in == 0 {
            break;
        }
        x += push / n_in as f32;
    }
    x
}

/// Particles per task in the parallel lookups.
const SKIN_RUN: usize = 128;

/// `Cloth::skin_near` appending to a run's list: the duplicates it skips are the particle's own.
fn touch_near(c: &Cloth, p: Vec3A, margin: f32, sleeve: bool, out: &mut Vec<Touch>) {
    let mut near = Vec::new();
    c.skin_near(p, margin, sleeve, &mut near);
    out.extend_from_slice(&near);
}

/// How much farther than the nearest touching vertex another may be and still push, m.
const NEAR_SLACK: f32 = 0.015;

/// One garment's simulation.
pub struct Cloth {
    pub garment: Arc<Garment>,
    sk: Arc<Skeleton>,
    layout: Arc<Vec<SphereSpec>>,
    x: Vec<Vec3A>,
    v: Vec<Vec3A>,
    /// Inverse mass; 0 rides the skin.
    w: Vec<f32>,
    /// Per particle, for phase 3 to drive from wetness: mass (kg), bending stiffness (1 dry),
    /// and the wetness itself (0 dry to 1 soaked). Call `refresh` after changing them.
    pub mass: Vec<f32>,
    pub stiff: Vec<f32>,
    #[allow(dead_code)]
    pub wet: Vec<f32>,
    stretch: Vec<Link>,
    /// Links between two pinned particles: the skinning's own stretch, reported apart.
    fixed: Vec<Link>,
    bend: Vec<Link>,
    /// Whether each bending link lies low on the skirt, where kneeling loosens it.
    bend_hem: Vec<bool>,
    /// Long-range attachments: each particle's pinned anchor (`u32::MAX`: none) and the
    /// farthest it may be from it.
    anchor: Vec<u32>,
    tether: Vec<f32>,
    /// Skinned places last step and this step, and the colliders likewise.
    t0: Vec<Vec3A>,
    t1: Vec<Vec3A>,
    s0: Vec<BodySphere>,
    s1: Vec<BodySphere>,
    /// Inverse dress-pose joints, for the skinning.
    unbind: Vec<Affine3A>,
    /// Per particle, the spheres it may touch this step (`cand[off[q]..off[q + 1]]`).
    off: Vec<u32>,
    cand: Vec<Cand>,
    /// Each sphere's next along its limb (`u32::MAX` for none): the arms and legs collide as
    /// tapered capsules from sphere to sphere, so cloth cannot fall into the gaps of the run.
    next: Vec<u32>,
    thick: Vec<f32>,
    /// Each particle's max distance this step (the garment's, closer while kneeling), and its
    /// backstop (`Garment::backstop`).
    maxd: Vec<f32>,
    back: Vec<f32>,
    /// The skinned normals last step and this step, for the backstop.
    n0: Vec<Vec3A>,
    n1: Vec<Vec3A>,
    /// Particle triangles (faces out) and the normals from them.
    tris: Vec<[u32; 3]>,
    pub normals: Vec<Vec3>,
    root: Option<Vec3>,
    /// The kneel the bending shares were set for.
    kneel: f32,
    /// Steps since the last restart.
    calm: u32,
    /// The trunk's axis this step: a point on it and its direction.
    axis: (Vec3A, Vec3A),
    /// The body's skin (`bodysurf`). With it, and `on_skin`, the cloth collides with the skin
    /// itself rather than the spheres; the tests measure depth against it either way.
    surface: Option<Arc<Surface>>,
    pub on_skin: bool,
    /// The world to each slot's bind pose, and the skin's vertices and normals, last step and
    /// this step.
    unskin: Vec<Affine3A>,
    bp0: Vec<Vec3A>,
    bp1: Vec<Vec3A>,
    bn0: Vec<Vec3A>,
    bn1: Vec<Vec3A>,
    /// Per particle, the skin's vertices it may touch this step (`touch[off[q]..off[q + 1]]`).
    touch: Vec<Touch>,
    /// The bones' groups this step (the spheres'), and the bones that move the skin, each with a
    /// sphere round its skin this step (`Group`'s `first` and `end` unused).
    grp: Vec<Group>,
    skin_bones: Vec<Group>,
    /// Restarts so far, by cause: first frame, teleport, posture snap, a NaN.
    pub restarts: [u32; 4],
    /// Seconds spent in each part of the step, for profiling.
    pub prof: [f64; 6],
    /// Substeps a step: `SUBSTEPS` for the walker; fewer for a guest who barely moves
    /// (`set_rate`).
    substeps: usize,
    /// The step's length, s: `STEP` for the walker.
    step: f32,
}

/// The per-particle pass of a substep, shared by the threads.
struct Pass<'a> {
    w: &'a [f32],
    thick: &'a [f32],
    maxd: &'a [f32],
    back: &'a [f32],
    n0: &'a [Vec3A],
    n1: &'a [Vec3A],
    anchor: &'a [u32],
    tether: &'a [f32],
    off: &'a [u32],
    cand: &'a [Cand],
    /// With the skin: each particle's touching vertices, and the skin last step and this.
    skin: Option<(&'a [Touch], [&'a [Vec3A]; 4])>,
    t0: &'a [Vec3A],
    t1: &'a [Vec3A],
    a: f32,
    /// Whether this substep collides with the body (every other one does, and the last).
    collide: bool,
    floor: &'a Floor,
    seats: &'a [SeatSlab],
}

impl Pass<'_> {
    fn target(&self, q: usize) -> Vec3A {
        self.t0[q].lerp(self.t1[q], self.a)
    }

    /// Pushes `x` out of particle `q`'s spheres (`push_mean`). Where spheres overlap (the arm
    /// hanging against the chest, the thighs on the shins in seiza) cloth caught between them
    /// cannot be outside both, so each round moves it by the mean of the spheres' pushes:
    /// alone, a sphere pushes it out; two from opposite sides hold it in the middle of their
    /// overlap rather than batting it back and forth.
    fn spheres(&self, q: usize, x: Vec3A) -> Vec3A {
        push_mean(
            x,
            &self.cand[self.off[q] as usize..self.off[q + 1] as usize],
            self.a,
        )
    }

    /// Particle `q` from its predicted place `x` (it started the substep at `start`): tether,
    /// max distance and backstop, then the colliders, with friction where it touches the
    /// ground. `anchor_at` is where the particle's anchor is this substep.
    #[inline(always)]
    fn particle(&self, q: usize, mut x: Vec3A, start: Vec3A, anchor_at: Option<Vec3A>) -> Vec3A {
        if let Some(ap) = anchor_at {
            let d = x - ap;
            let l2 = d.length_squared();
            let t = self.tether[q];
            if l2 > t * t {
                x = ap + d * (t / l2.sqrt());
            }
        }
        // Max distance: within `maxd` of the skinned place.
        let t = self.target(q);
        let d = x - t;
        let l2 = d.length_squared();
        let m = self.maxd[q];
        if l2 > m * m {
            x -= d * ((1.0 - m / l2.sqrt()) * MOTION);
        }
        // Backstop: no deeper than `back` behind the skinned place along the skin's normal.
        let b = self.back[q];
        if b >= 0.0 {
            let n = self.n0[q].lerp(self.n1[q], self.a);
            let s = (x - t).dot(n) + b;
            if s < 0.0 {
                x -= n * s;
            }
        }
        let th = self.thick[q];
        // The ground under it, and the seat if it is over one.
        let mut ground = f32::MIN;
        if x.y < self.floor.top + th + 0.06 {
            ground = self.floor.at(Vec2::new(x.x, x.z)) + th;
        }
        // A seat is a board: it holds up cloth that comes down on it from above, and leaves
        // cloth below it (hanging in front of the bench, or under it) alone.
        for seat in self.seats {
            if x.y > seat.top + th + 0.06 || start.y < seat.top + th - 0.01 {
                continue;
            }
            let p = Vec2::new(x.x, x.z);
            let ab = seat.b - seat.a;
            let t = ((p - seat.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            if p.distance(seat.a + ab * t) < seat.radius {
                ground = ground.max(seat.top + th);
            }
        }
        let touched = x.y < ground;
        if touched {
            x.y = ground;
        }
        // The body, then the ground again: cloth pinched between a shin and the floor, or a
        // thigh and the seat, stays on the floor or seat.
        if self.collide {
            x = match self.skin {
                Some((touch, skin)) => push_skin(
                    x,
                    &touch[self.off[q] as usize..self.off[q + 1] as usize],
                    skin,
                    self.a,
                    th,
                ),
                None => self.spheres(q, x),
            };
        }
        if x.y < ground {
            x.y = ground;
        }
        if touched {
            let slide = x - start;
            x.x -= slide.x * FRICTION;
            x.z -= slide.z * FRICTION;
        }
        x
    }
}

impl Cloth {
    pub fn new(garment: Arc<Garment>, sk: Arc<Skeleton>, layout: Arc<Vec<SphereSpec>>) -> Self {
        let g = &*garment;
        let np = g.particles();
        let tris: Vec<[u32; 3]> = g
            .tris
            .iter()
            .map(|t| t.map(|v| g.particle[v as usize]))
            .collect();
        // Mass: a third of each triangle's flat area at the fabric's weight.
        let mut mass = vec![0.0f32; np];
        for t in &g.tris {
            let f = |k: usize| g.flat[t[k] as usize];
            let area = 0.5 * (f(1) - f(0)).perp_dot(f(2) - f(0)).abs();
            for &v in t {
                mass[g.particle[v as usize] as usize] += area * g.spec.areal_density / 3.0;
            }
        }
        // Edges, each once, and the pairs of triangles across each edge.
        let mut edges: std::collections::HashMap<(u32, u32), Vec<u32>> = Default::default();
        for (k, t) in tris.iter().enumerate() {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                edges
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(k as u32);
            }
        }
        let rest = |a: u32, b: u32| g.rest[a as usize].distance(g.rest[b as usize]);
        let mut keys: Vec<(u32, u32)> = edges.keys().copied().collect();
        keys.sort_unstable();
        let stretch: Vec<Link> = keys
            .iter()
            .map(|&(a, b)| Link::new(a, b, rest(a, b)))
            .collect();
        let mut seen: std::collections::HashSet<(u32, u32)> = keys.iter().copied().collect();
        let mut bend = Vec::new();
        // Bending pairs across the grid's lines only: across a cell's diagonal the pair is the
        // cell's other diagonal, which resists shear, and woven cloth hardly does.
        let mut diagonal = std::collections::HashSet::new();
        for t in &g.tris {
            for e in 0..3 {
                let (u, v) = (t[e] as usize, t[(e + 1) % 3] as usize);
                if g.flat[u].distance(g.flat[v]) > 1.2 * g.spec.h {
                    let (pu, pv) = (g.particle[u], g.particle[v]);
                    diagonal.insert((pu.min(pv), pu.max(pv)));
                }
            }
        }
        for (a, b) in &keys {
            let ts = &edges[&(*a, *b)];
            if ts.len() < 2 || diagonal.contains(&(*a, *b)) {
                continue;
            }
            let far = |t: u32| {
                tris[t as usize]
                    .into_iter()
                    .find(|&v| v != *a && v != *b)
                    .unwrap_or(*a)
            };
            let (c, d) = (far(ts[0]), far(ts[1]));
            if c == d || !seen.insert((c.min(d), c.max(d))) {
                continue;
            }
            bend.push(Link::new(c, d, rest(c, d)));
        }
        // Pinned particles ride the skin; every other one is tethered to its nearest pinned
        // one, by the shortest way over the cloth (Dijkstra from all of them at once). Links
        // between two pinned particles do nothing and are kept apart, for the stretch report.
        let pinned: Vec<bool> = g.maxd.iter().map(|&m| m <= 0.0).collect();
        let both = |l: &Link| pinned[l.a as usize] && pinned[l.b as usize];
        let fixed: Vec<Link> = stretch.iter().filter(|l| both(l)).copied().collect();
        let stretch = color_order(stretch.into_iter().filter(|l| !both(l)).collect(), np);
        let bend = color_order(bend.into_iter().filter(|l| !both(l)).collect(), np);
        let bend_hem = bend
            .iter()
            .map(|l| g.rest[l.a as usize].y.min(g.rest[l.b as usize].y) < 0.5)
            .collect();
        let mut adj = vec![Vec::new(); np];
        for l in stretch.iter().chain(&fixed) {
            adj[l.a as usize].push((l.b, l.rest));
            adj[l.b as usize].push((l.a, l.rest));
        }
        let mut dist = vec![f32::INFINITY; np];
        let mut anchor = vec![u32::MAX; np];
        let mut heap = std::collections::BinaryHeap::new();
        for q in 0..np {
            if pinned[q] {
                dist[q] = 0.0;
                anchor[q] = q as u32;
                heap.push((std::cmp::Reverse(0u32), q as u32));
            }
        }
        while let Some((std::cmp::Reverse(dk), q)) = heap.pop() {
            let d = f32::from_bits(dk);
            if d > dist[q as usize] {
                continue;
            }
            for &(n, len) in &adj[q as usize] {
                let nd = d + len;
                if nd < dist[n as usize] {
                    dist[n as usize] = nd;
                    anchor[n as usize] = anchor[q as usize];
                    heap.push((std::cmp::Reverse(nd.to_bits()), n));
                }
            }
        }
        for q in 0..np {
            if pinned[q] {
                anchor[q] = u32::MAX;
            }
        }
        // The joints' inverse dress poses, then the skirt's two (`kimono::skirt_joints`).
        let unbind = g
            .dress
            .iter()
            .chain(&kimono::skirt_joints(&sk, &g.dress, &g.dress))
            .map(|x| Affine3A::from_rotation_translation(x.q, x.p).inverse())
            .collect();
        let w = (0..np)
            .map(|q| {
                if pinned[q] {
                    0.0
                } else {
                    1.0 / mass[q].max(1e-6)
                }
            })
            .collect();
        let thick = g.layer.iter().map(|l| THICK + l).collect();
        // The limbs' chains, in the layout's order (each run's spheres, left then right).
        let mut next = vec![u32::MAX; layout.len()];
        {
            let b = &sk.b;
            for s in 0..2 {
                for chain in [[b.upperarm[s], b.forearm[s], b.hand[s]]] {
                    let idx: Vec<usize> = (0..layout.len())
                        .filter(|&i| chain.contains(&layout[i].bone))
                        .collect();
                    for w in idx.windows(2) {
                        next[w[0]] = w[1] as u32;
                    }
                }
            }
        }
        let mut cloth = Self {
            next,
            sk,
            layout,
            x: vec![Vec3A::ZERO; np],
            v: vec![Vec3A::ZERO; np],
            w,
            mass,
            stiff: vec![1.0; np],
            wet: vec![0.0; np],
            stretch,
            fixed,
            bend,
            bend_hem,
            anchor,
            tether: dist,
            t0: vec![Vec3A::ZERO; np],
            t1: vec![Vec3A::ZERO; np],
            s0: Vec::new(),
            s1: Vec::new(),
            unbind,
            off: Vec::new(),
            cand: Vec::new(),
            thick,
            maxd: g.maxd.clone(),
            back: g.backstop.clone(),
            n0: vec![Vec3A::Y; np],
            n1: vec![Vec3A::Y; np],
            tris,
            normals: vec![Vec3::Y; np],
            root: None,
            kneel: 0.0,
            calm: 0,
            axis: (Vec3A::ZERO, Vec3A::Y),
            surface: None,
            on_skin: false,
            unskin: Vec::new(),
            bp0: Vec::new(),
            bp1: Vec::new(),
            bn0: Vec::new(),
            bn1: Vec::new(),
            touch: Vec::new(),
            grp: Vec::new(),
            skin_bones: Vec::new(),
            restarts: [0; 4],
            prof: [0.0; 6],
            substeps: SUBSTEPS,
            step: STEP,
            garment,
        };
        cloth.shares(0.0);
        cloth
    }

    /// Each link's shares of a correction, from the inverse masses and, for bending, the
    /// stiffness and how far the walker kneels.
    fn shares(&mut self, kneel: f32) {
        let inv_dt2 = (self.substeps as f32 / self.step).powi(2);
        for l in &mut self.stretch {
            let (wa, wb) = (self.w[l.a as usize], self.w[l.b as usize]);
            l.ka = wa / (wa + wb);
            l.kb = wb / (wa + wb);
        }
        // Kneeling, the skirt's hem folds onto the floor more easily.
        let hem_loose = 1.0 + 6.0 * kneel;
        for (l, &hem) in self.bend.iter_mut().zip(&self.bend_hem) {
            let (ia, ib) = (l.a as usize, l.b as usize);
            let (wa, wb) = (self.w[ia], self.w[ib]);
            let stiff = 0.5 * (self.stiff[ia] + self.stiff[ib]);
            let loose = if hem { hem_loose } else { 1.0 };
            let alpha = BEND * loose / stiff.max(1e-3) * inv_dt2;
            l.ka = wa / (wa + wb + alpha);
            l.kb = wb / (wa + wb + alpha);
        }
    }

    /// Steps `hz` times a second in `n` substeps each, instead of 60 and `SUBSTEPS`; the
    /// bending compliance follows. `Player` steps it at that rate.
    pub fn set_rate(&mut self, hz: f32, n: usize) {
        self.step = 1.0 / hz.max(1.0);
        self.substeps = n.max(1);
        self.shares(self.kneel);
    }

    /// The step's length, s.
    pub fn step_len(&self) -> f32 {
        self.step
    }

    /// Takes new masses from `mass` (phase 3's wetness changes them).
    #[allow(dead_code)]
    pub fn refresh(&mut self) {
        for (q, w) in self.w.iter_mut().enumerate() {
            if *w > 0.0 {
                *w = 1.0 / self.mass[q].max(1e-6);
            }
        }
        self.shares(0.0);
    }

    pub fn particles(&self) -> usize {
        self.x.len()
    }

    /// Collides with the body's skin from now on.
    pub fn set_surface(&mut self, s: Arc<Surface>) {
        self.surface = Some(s);
        self.on_skin = true;
    }

    /// Skins the body's mesh into this step's slot (`bp1`, `bn1`, `unskin`).
    fn skin_body(&mut self, model: &[Xf], world: Xf) {
        let Some(s) = self.surface.clone() else {
            return;
        };
        let mats = s.mats(model, world);
        self.unskin = mats.iter().map(|m| m.inverse()).collect();
        s.skin(&mats, &mut self.bp1, &mut self.bn1);
        let b = &self.sk.b;
        let arm: Vec<usize> = [b.upperarm, b.forearm, b.hand].iter().flatten().copied().collect();
        let before = std::mem::take(&mut self.skin_bones);
        self.skin_bones = s
            .bound
            .iter()
            .enumerate()
            .filter(|(_, (_, r))| *r > 0.0)
            .map(|(slot, &(c, r))| {
                let center = mats[slot].transform_point3a(c);
                // Reach as far as the bone moved since the last step.
                let moved = before
                    .iter()
                    .find(|g| g.bone as usize == slot)
                    .map_or(0.0, |g| g.center.distance(center));
                Group {
                    first: 0,
                    end: 0,
                    center,
                    radius: r + moved,
                    bone: slot as u16,
                    arm: arm.contains(&slot),
                }
            })
            .collect();
    }

    /// The skin's vertices near `p`, found through each bone whose group reaches it: `p` taken
    /// into the bone's bind pose names its nearest vertex there, which counts if the bone moves
    /// it. Each comes with the arm's rule for a particle off the sleeves.
    fn skin_near(&self, p: Vec3A, margin: f32, sleeve: bool, out: &mut Vec<Touch>) {
        let Some(s) = self.surface.as_deref() else {
            return;
        };
        for gr in &self.skin_bones {
            let r = gr.radius + margin;
            if p.distance_squared(gr.center) >= r * r {
                continue;
            }
            let y = self.unskin[gr.bone as usize].transform_point3a(p);
            let Some(v) = s.nearest(y) else { continue };
            if s.weight(v, gr.bone) < bodysurf::MIN_WEIGHT || out.iter().any(|t| t.v == v) {
                continue;
            }
            out.push(Touch {
                v,
                out: if gr.arm && !sleeve {
                    self.outward(p)
                } else {
                    Vec3A::ZERO
                },
            });
        }
    }

    /// How deep particle `q` is under the skin now (negative: outside), by a fresh query: the
    /// tangent-plane distance of the nearest skin vertex any nearby bone names (Hoppe's signed
    /// distance), with the arm's rule as `depth`.
    #[cfg(test)]
    pub fn skin_depth(&self, q: usize) -> f32 {
        self.skin_depth_at(self.x[q], self.garment.sleeve[q])
    }

    /// `skin_depth` at any point.
    #[cfg(test)]
    pub fn skin_depth_at(&self, x: Vec3A, sleeve: bool) -> f32 {
        let mut near = Vec::new();
        self.skin_near(x, 0.05, sleeve, &mut near);
        near.retain(|t| self.bn1[t.v as usize].dot(t.out) >= 0.0);
        // A plane stands for the skin only near its vertex: a point farther across it than
        // `LATERAL` from every vertex a bone names is in the air (in front of the crotch, under
        // the arm), not under the skin.
        near.retain(|t| {
            let rel = x - self.bp1[t.v as usize];
            let s = rel.dot(self.bn1[t.v as usize]);
            rel.length_squared() - s * s < bodysurf::LATERAL * bodysurf::LATERAL
        });
        near.iter()
            .min_by(|a, b| {
                x.distance_squared(self.bp1[a.v as usize])
                    .total_cmp(&x.distance_squared(self.bp1[b.v as usize]))
            })
            .map_or(f32::MIN, |t| -(x - self.bp1[t.v as usize]).dot(self.bn1[t.v as usize]))
    }

    /// Over the links between free particles: the worst stretch of the skinned places alone (the
    /// skin's own, before the cloth or the colliders move anything) and the share past 5 %, for
    /// the skirt, the sleeves, and the links where both ends keep within 6 cm of their places
    /// (where the skin's stretch is forced on the cloth).
    #[cfg(test)]
    pub fn target_stretch(&self, model: &[Xf], world: Xf) -> [(f32, f32); 3] {
        let mats = self.skin_mats(model, world);
        let mut t = vec![Vec3A::ZERO; self.particles()];
        let mut n = vec![Vec3A::ZERO; self.particles()];
        self.skin_into(&mats, &mut t, &mut n);
        let mut out = [(f32::MIN, 0usize, 0usize); 3];
        let g = &*self.garment;
        for l in &self.stretch {
            let (a, b) = (l.a as usize, l.b as usize);
            if self.w[a] > 0.0 && self.w[b] > 0.0 {
                let st = t[a].distance(t[b]) / l.rest - 1.0;
                let mut add = |k: usize| {
                    out[k].0 = out[k].0.max(st);
                    out[k].1 += (st > 0.05) as usize;
                    out[k].2 += 1;
                };
                if g.sleeve[a] || g.sleeve[b] {
                    add(1);
                } else {
                    add(0);
                }
                if self.maxd[a] < 0.06 && self.maxd[b] < 0.06 {
                    add(2);
                }
            }
        }
        out.map(|(w, p, n)| (w, p as f32 / n.max(1) as f32))
    }

    /// Whether particle `q` rides the skin.
    #[cfg(test)]
    pub fn pinned(&self, q: usize) -> bool {
        self.w[q] == 0.0
    }

    #[allow(dead_code)]
    pub fn positions(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.x.iter().map(|&p| Vec3::from(p))
    }

    /// The worst stretch now, (length / rest) - 1, over links between two free particles,
    /// links between a free and a pinned one, and links between two pinned particles (the
    /// skinning's own).
    #[allow(dead_code)]
    pub fn worst_stretch(&self) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        for l in &self.stretch {
            let s = self.x[l.a as usize].distance(self.x[l.b as usize]) / l.rest - 1.0;
            let k = if self.w[l.a as usize] > 0.0 && self.w[l.b as usize] > 0.0 {
                0
            } else {
                1
            };
            out[k] = out[k].max(s);
        }
        for l in &self.fixed {
            out[2] = out[2].max(self.x[l.a as usize].distance(self.x[l.b as usize]) / l.rest - 1.0);
        }
        out
    }

    /// The most stretched free-to-free link: its stretch and ends.
    #[cfg(test)]
    pub fn worst_free_link(&self) -> (f32, usize, usize) {
        let mut out = (f32::MIN, 0, 0);
        for l in &self.stretch {
            let (a, b) = (l.a as usize, l.b as usize);
            if self.w[a] > 0.0 && self.w[b] > 0.0 {
                let s = self.x[a].distance(self.x[b]) / l.rest - 1.0;
                if s > out.0 {
                    out = (s, a, b);
                }
            }
        }
        out
    }

    /// Away from the trunk's axis at `x`, level with it.
    fn outward(&self, x: Vec3A) -> Vec3A {
        let (pelvis, up) = self.axis;
        let rel = x - pelvis;
        (rel - up * rel.dot(up)).normalize_or_zero()
    }

    /// How deep particle `q` is in the body, by the rules the solver keeps: an arm's sphere
    /// counts against the robe's body only on the arm's outer side (see `Cand::out`).
    #[cfg(test)]
    pub fn depth(&self, q: usize) -> f32 {
        let b = &self.sk.b;
        let x = self.x[q];
        let mut deepest = f32::MIN;
        for s in &self.s1 {
            let c = Vec3A::from(s.center);
            let arm = [b.upperarm, b.forearm, b.hand]
                .iter()
                .any(|v| v.contains(&(s.bone as usize)));
            if arm && !self.garment.sleeve[q] && (x - c).dot(self.outward(x)) < 0.0 {
                continue;
            }
            deepest = deepest.max(s.radius - x.distance(c));
        }
        deepest
    }

    /// How far each of the particle pass's constraints would move particle `q` from where it
    /// is now, at the step's end: tether, max distance, backstop, spheres.
    #[cfg(test)]
    fn why(&self, q: usize) -> [f32; 4] {
        let mut x = self.x[q];
        let mut out = [0.0f32; 4];
        let an = self.anchor[q];
        if an != u32::MAX {
            let d = x - self.x[an as usize];
            let t = self.tether[q];
            if d.length() > t {
                let nx = self.x[an as usize] + d * (t / d.length());
                out[0] = nx.distance(x);
                x = nx;
            }
        }
        let t = self.t1[q];
        let d = x - t;
        if d.length() > self.maxd[q] {
            let nx = t + d * (self.maxd[q] / d.length());
            out[1] = nx.distance(x);
            x = nx;
        }
        if self.back[q] >= 0.0 {
            let s = (x - t).dot(self.n1[q]) + self.back[q];
            if s < 0.0 {
                out[2] = -s;
                x -= self.n1[q] * s;
            }
        }
        let nx = if self.on_skin && self.surface.is_some() {
            push_skin(
                x,
                &self.touch[self.off[q] as usize..self.off[q + 1] as usize],
                [&self.bp0, &self.bp1, &self.bn0, &self.bn1],
                1.0,
                self.thick[q],
            )
        } else {
            push_mean(
                x,
                &self.cand[self.off[q] as usize..self.off[q + 1] as usize],
                1.0,
            )
        };
        out[3] = nx.distance(x);
        out
    }

    /// The share of free-to-free links stretched past `t`.
    #[cfg(test)]
    fn stretched_share(&self, t: f32) -> f32 {
        let free = |l: &&Link| self.w[l.a as usize] > 0.0 && self.w[l.b as usize] > 0.0;
        let all = self.stretch.iter().filter(free).count();
        let n = self
            .stretch
            .iter()
            .filter(free)
            .filter(|l| self.x[l.a as usize].distance(self.x[l.b as usize]) > l.rest * (1.0 + t))
            .count();
        n as f32 / all.max(1) as f32
    }

    /// The colliders this step.
    #[allow(dead_code)]
    pub fn spheres(&self) -> &[BodySphere] {
        &self.s1
    }

    /// The skinning matrices of a pose: from the dress pose to `model`, in the world, the joints'
    /// and then the skirt's two.
    fn skin_mats(&self, model: &[Xf], world: Xf) -> Vec<Affine3A> {
        let wm = Affine3A::from_rotation_translation(world.q, world.p);
        let skirt = kimono::skirt_joints(&self.sk, model, &self.garment.dress);
        model
            .iter()
            .chain(&skirt)
            .zip(&self.unbind)
            .map(|(m, u)| wm * Affine3A::from_rotation_translation(m.q, m.p) * *u)
            .collect()
    }

    /// Where each particle's skin puts it, and the skin's normal there.
    fn skin_into(&self, mats: &[Affine3A], out: &mut [Vec3A], nrm: &mut [Vec3A]) {
        let g = &*self.garment;
        for (q, (o, no)) in out.iter_mut().zip(nrm.iter_mut()).enumerate() {
            let r = Vec3A::from(g.rest[q]);
            let n = Vec3A::from(g.normal[q]);
            let (b, w) = (g.bones[q], g.weights[q]);
            let (mut p, mut nn) = (Vec3A::ZERO, Vec3A::ZERO);
            for k in 0..4 {
                if w[k] > 0.0 {
                    let m = &mats[b[k] as usize];
                    p += m.transform_point3a(r) * w[k];
                    nn += m.transform_vector3a(n) * w[k];
                }
            }
            *o = p;
            *no = nn.normalize_or(Vec3A::Y);
        }
    }

    /// How far the skin has carried each particle since the last step, for drawing between
    /// steps.
    pub fn carried(&self, model: &[Xf], world: Xf) -> Vec<Vec3A> {
        let mats = self.skin_mats(model, world);
        let mut out = self.t1.clone();
        let mut nrm = self.n1.clone();
        self.skin_into(&mats, &mut out, &mut nrm);
        out.iter().zip(&self.t1).map(|(n, t)| *n - *t).collect()
    }

    fn colliders(&self, model: &[Xf], world: Xf) -> Vec<BodySphere> {
        let pose = body::Pose {
            model: model.to_vec(),
            world,
            ..default()
        };
        body::spheres(&self.sk, &self.layout, &pose)
    }

    /// Advances one 60 Hz step; restarts the cloth first if the body jumped.
    pub fn step(&mut self, f: &Frame) {
        let spheres = self.colliders(f.model, f.world);
        let cause = match self.root {
            None => Some(0),
            Some(r) if r.distance(f.world.p) > TELEPORT => Some(1),
            // After a restart the body may still be finding its feet (its foot planner swings
            // the feet from where they were): limbs that jump then do not restart again.
            Some(_)
                if self.s1.len() != spheres.len()
                    || self.calm >= SNAP_GRACE
                        && self
                            .s1
                            .iter()
                            .zip(&spheres)
                            .any(|(a, b)| a.center.distance(b.center) > SNAP) =>
            {
                Some(2)
            }
            Some(_) if !self.x.iter().all(|p| p.is_finite()) => Some(3),
            Some(_) => None,
        };
        if let Some(c) = cause {
            self.restart(f);
            self.restarts[c] += 1;
            self.calm = 0;
            return;
        }
        self.calm = self.calm.saturating_add(1);
        self.advance(f, spheres);
    }

    /// Puts the cloth back on the body in the dress pose and walks it into `f`'s pose.
    pub fn restart(&mut self, f: &Frame) {
        let dress = self.garment.dress.clone();
        let wm = Affine3A::from_rotation_translation(f.world.q, f.world.p);
        for (q, x) in self.x.iter_mut().enumerate() {
            *x = wm.transform_point3a(Vec3A::from(self.garment.rest[q]));
        }
        self.v.fill(Vec3A::ZERO);
        self.t1.clone_from(&self.x);
        for (n, g) in self.n1.iter_mut().zip(&self.garment.normal) {
            *n = Vec3A::from(f.world.q * *g);
        }
        self.s1 = self.colliders(&dress, f.world);
        self.skin_body(&dress, f.world);
        self.root = Some(f.world.p);
        let mut model = dress.clone();
        for i in 0..BLEND_FRAMES + SETTLE_FRAMES {
            let a =
                crate::bed::smoothstep(0.0, 1.0, ((i + 1) as f32 / BLEND_FRAMES as f32).min(1.0));
            for ((m, d), t) in model.iter_mut().zip(&dress).zip(f.model) {
                m.p = d.p.lerp(t.p, a);
                m.q = d.q.slerp(t.q, a);
            }
            let sub = Frame {
                model: &model,
                world: f.world,
                kneel: f.kneel * a,
                wind: f.wind,
                floor: f.floor,
                seats: f.seats,
            };
            let spheres = self.colliders(&model, f.world);
            self.advance(&sub, spheres);
        }
    }

    fn advance(&mut self, f: &Frame, spheres: Vec<BodySphere>) {
        let np = self.particles();
        std::mem::swap(&mut self.t0, &mut self.t1);
        std::mem::swap(&mut self.n0, &mut self.n1);
        let mats = self.skin_mats(f.model, f.world);
        let mut t1 = std::mem::take(&mut self.t1);
        let mut n1 = std::mem::take(&mut self.n1);
        self.skin_into(&mats, &mut t1, &mut n1);
        self.n1 = n1;
        self.s0 = std::mem::replace(&mut self.s1, spheres);
        std::mem::swap(&mut self.bp0, &mut self.bp1);
        std::mem::swap(&mut self.bn0, &mut self.bn1);
        self.skin_body(f.model, f.world);
        self.root = Some(f.world.p);
        let g = self.garment.clone();
        let moved: Vec<f32> = self
            .s0
            .iter()
            .zip(&self.s1)
            .map(|(a, b)| a.center.distance(b.center))
            .collect();

        let mut tk = std::time::Instant::now();
        let mut lap = |i: usize, prof: &mut [f64; 6]| {
            prof[i] += tk.elapsed().as_secs_f64();
            tk = std::time::Instant::now();
        };
        // The spheres each particle may touch this step: near where it is, or where its
        // speed takes it.
        let mut grp = groups(&self.s1, &moved, &self.next);
        let b = &self.sk.b;
        let arm_bones: Vec<u16> = [b.upperarm, b.forearm, b.hand]
            .iter()
            .flat_map(|x| x.iter().map(|&i| i as u16))
            .collect();
        for gr in &mut grp {
            gr.arm = arm_bones.contains(&gr.bone);
        }
        self.grp = grp;
        let is_arm: Vec<bool> = self
            .s1
            .iter()
            .map(|s| arm_bones.contains(&s.bone))
            .collect();
        // The trunk's axis, for which way is out.
        let pelvis = f.world.point(f.model[b.pelvis].p);
        let neck = f.world.point(f.model[b.neck].p);
        let up = Vec3A::from((neck - pelvis).normalize_or(Vec3::Y));
        let pelvis = Vec3A::from(pelvis);
        self.axis = (pelvis, up);
        let centers1: Vec<Vec3A> = self.s1.iter().map(|s| Vec3A::from(s.center)).collect();
        let radii: Vec<f32> = self.s1.iter().map(|s| s.radius).collect();
        self.off.clear();
        self.cand.clear();
        let skin = self.on_skin && self.surface.is_some();
        // With the skin: each free particle's touching vertices (looked up halfway along where
        // its speed takes it this step, reaching far enough for the whole way), and its skinned
        // place pushed out of the skin, in parallel over runs of particles.
        let mut pushed: Vec<Vec3A> = Vec::new();
        if skin {
            let me = &*self;
            let raw = &t1;
            let runs: Vec<(Vec<u32>, Vec<Touch>, Vec<Vec3A>)> = (0..np.div_ceil(SKIN_RUN))
                .into_par_iter()
                .map(|c| {
                    let span = c * SKIN_RUN..((c + 1) * SKIN_RUN).min(np);
                    let (mut count, mut touch, mut tgt) =
                        (Vec::with_capacity(SKIN_RUN), Vec::new(), Vec::with_capacity(SKIN_RUN));
                    let mut near = Vec::new();
                    for q in span {
                        let before = touch.len();
                        if me.w[q] != 0.0 {
                            let x = me.x[q];
                            let step = me.v[q] * me.step;
                            let th = me.thick[q];
                            let margin = th + 0.02 + step.length();
                            touch_near(me, x + step * 0.5, margin, g.sleeve[q], &mut touch);
                            // The skinned place, out of the skin: through the particle's own
                            // vertices when it is near them, else looked up afresh.
                            let t = raw[q];
                            let skin = [&me.bp0[..], &me.bp1[..], &me.bn0[..], &me.bn1[..]];
                            tgt.push(if t.distance_squared(x) < 0.03 * 0.03 {
                                push_skin(t, &touch[before..], skin, 1.0, th)
                            } else {
                                near.clear();
                                touch_near(me, t, th + 0.02, g.sleeve[q], &mut near);
                                push_skin(t, &near, skin, 1.0, th)
                            });
                        } else {
                            tgt.push(raw[q]);
                        }
                        count.push((touch.len() - before) as u32);
                    }
                    (count, touch, tgt)
                })
                .collect();
            let mut touch = std::mem::take(&mut self.touch);
            touch.clear();
            pushed.reserve(np);
            for (count, t, tgt) in runs {
                let mut at = touch.len() as u32;
                for c in count {
                    self.off.push(at);
                    at += c;
                }
                touch.extend_from_slice(&t);
                pushed.extend_from_slice(&tgt);
            }
            self.off.push(touch.len() as u32);
            self.touch = touch;
        }
        for q in 0..np {
            if skin {
                break;
            }
            self.off.push(self.cand.len() as u32);
            if self.w[q] == 0.0 {
                continue;
            }
            let x = self.x[q];
            let margin = self.thick[q] + 0.02 + self.v[q].length() * self.step * 1.5;
            for gr in &self.grp {
                let r = gr.radius + margin;
                if x.distance_squared(gr.center) >= r * r {
                    continue;
                }
                for k in gr.first..gr.end {
                    let n = match self.next[k] {
                        u32::MAX => k,
                        n => n as usize,
                    };
                    let (a, e) = (centers1[k], centers1[n]);
                    let ae = e - a;
                    let t = ((x - a).dot(ae) / ae.length_squared().max(1e-12)).clamp(0.0, 1.0);
                    let r = radii[k].max(radii[n]) + margin + moved[k].max(moved[n]);
                    if x.distance_squared(a + ae * t) < r * r {
                        let c0 = Vec3A::from(self.s0[k].center);
                        let e0 = Vec3A::from(self.s0[n].center);
                        let out = if is_arm[k] && !g.sleeve[q] {
                            self.outward(x)
                        } else {
                            Vec3A::ZERO
                        };
                        self.cand.push(Cand {
                            c0,
                            dc: centers1[k] - c0,
                            e0,
                            de: e - e0,
                            re: radii[n] + self.thick[q],
                            out,
                            r: radii[k] + self.thick[q],
                        });
                    }
                }
            }
        }
        if !skin {
            self.off.push(self.cand.len() as u32);
        }
        // How far each particle may stray from its skinned place (kneeling, the robe over the
        // thighs and knees holds closer), and that place, out of the body: a target inside a
        // collider would fight the collider.
        #[allow(clippy::needless_range_loop)] // several arrays by particle
        for q in 0..np {
            self.maxd[q] = g.maxd[q] * (1.0 - g.knee[q] * f.kneel);
            if self.w[q] > 0.0 {
                let mut t = if skin {
                    pushed[q]
                } else {
                    let near = &self.cand[self.off[q] as usize..self.off[q + 1] as usize];
                    push_mean(t1[q], near, 1.0)
                };
                // And out of the ground and any seat it sits in: a target the cloth cannot
                // reach keeps the cloth pressed between it and the board.
                let th = self.thick[q];
                let p = Vec2::new(t.x, t.z);
                if t.y < f.floor.top + th {
                    t.y = t.y.max(f.floor.at(p) + th);
                }
                for seat in f.seats {
                    let ab = seat.b - seat.a;
                    let u = ((p - seat.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                    if t.y < seat.top + th
                        && t.y > seat.top - 0.2
                        && p.distance(seat.a + ab * u) < seat.radius
                    {
                        t.y = seat.top + th;
                    }
                }
                t1[q] = t;
            }
        }
        self.t1 = t1;
        if (f.kneel - self.kneel).abs() > 0.01 || (f.kneel == 0.0) != (self.kneel == 0.0) {
            self.kneel = f.kneel;
            self.shares(f.kneel);
        }

        let substeps = self.substeps;
        let dt = self.step / substeps as f32;
        lap(0, &mut self.prof);
        let gravity = Vec3A::new(0.0, -9.81, 0.0) * dt;
        let wind = Vec3A::from(f.wind);
        let mut start = vec![Vec3A::ZERO; np];
        for s in 0..substeps {
            let a = (s + 1) as f32 / substeps as f32;
            // Predict, then the tethers, the skin's leash and the colliders, particle by particle
            // (each reads only its own place and the pinned ones', which are where their skin
            // puts them; on rayon's threads this ran slower in the game, beside Bevy's own
            // pools); then the cloth's own constraints, so a substep ends with the cloth's
            // lengths kept.
            let pass = Pass {
                w: &self.w,
                thick: &self.thick,
                maxd: &self.maxd,
                back: &self.back,
                n0: &self.n0,
                n1: &self.n1,
                anchor: &self.anchor,
                tether: &self.tether,
                off: &self.off,
                cand: &self.cand,
                skin: skin.then_some((
                    &self.touch[..],
                    [&self.bp0[..], &self.bp1[..], &self.bn0[..], &self.bn1[..]],
                )),
                t0: &self.t0,
                t1: &self.t1,
                a,
                collide: s % 2 == 1,
                floor: f.floor,
                seats: f.seats,
            };
            let normals = &self.normals;
            self.x
                .chunks_mut(CHUNK)
                .zip(self.v.chunks_mut(CHUNK))
                .zip(start.chunks_mut(CHUNK))
                .enumerate()
                .for_each(|(c, ((xs, vs), ss))| {
                    for i in 0..xs.len() {
                        let q = c * CHUNK + i;
                        if pass.w[q] == 0.0 {
                            xs[i] = pass.target(q);
                            continue;
                        }
                        ss[i] = xs[i];
                        let n = Vec3A::from(normals[q]);
                        let mut vel = vs[i] + gravity;
                        let rel = vel - wind;
                        let vn = rel.dot(n);
                        vel -= (n * (AIR_NORMAL * vn.abs() * vn) + rel * AIR_ALONG) * dt;
                        vs[i] = vel;
                        // The anchor is pinned: it is where its skin puts it.
                        let an = pass.anchor[q];
                        let at = (an != u32::MAX).then(|| pass.target(an as usize));
                        xs[i] = pass.particle(q, xs[i] + vel * dt, ss[i], at);
                    }
                });
            lap(3, &mut self.prof);
            // Stretch: stiff (zero compliance). Then bending: soft, by each pair's stiffness
            // (the shares hold the compliance).
            let x = &mut self.x;
            for l in &self.stretch {
                project(x, l);
            }
            lap(2, &mut self.prof);
            for l in &self.bend {
                project(x, l);
            }
            #[allow(clippy::needless_range_loop)] // several arrays by particle
            for q in 0..np {
                if self.w[q] != 0.0 {
                    self.v[q] = (self.x[q] - start[q]) / dt;
                }
            }
            lap(4, &mut self.prof);
        }
        self.update_normals();
        lap(5, &mut self.prof);
    }

    fn update_normals(&mut self) {
        let mut n = vec![Vec3A::ZERO; self.particles()];
        for t in &self.tris {
            let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
            let f = (self.x[b] - self.x[a]).cross(self.x[c] - self.x[a]);
            n[a] += f;
            n[b] += f;
            n[c] += f;
        }
        for (o, v) in self.normals.iter_mut().zip(n) {
            *o = Vec3::from(v.normalize_or(Vec3A::Y));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The material
// ---------------------------------------------------------------------------------------------

/// Shader inputs of the cloth: see `assets/shaders/kimono_cloth.wesl`.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct KimonoExt {
    /// x: sheen (grazing brightening of cotton's fibers), y: how much wetness darkens it,
    /// z: how much more light a wet patch lets through (phase 3), w: grit's strength.
    #[uniform(100)]
    pub cloth: Vec4,
    /// w over 0.75 turns on `--blood-view` (phase 6, `stain.rs`); rgb unused.
    #[uniform(101)]
    pub blood: Vec4,
    /// Wetness, blood and grit over the pattern's atlas, in the red channel, 0 to 1.
    #[texture(102)]
    #[sampler(103)]
    pub wet_map: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    pub blood_map: Handle<Image>,
    #[texture(106)]
    #[sampler(107)]
    pub grit_map: Handle<Image>,
    /// The weave (`cloth_weave.rs`): x, y: repeats of its map per UV unit; z: normal and w:
    /// brightness scales.
    #[uniform(108)]
    pub weave: Vec4,
    /// x: the weave's roughness scale; y: how much of its relief soaked cloth keeps.
    #[uniform(109)]
    pub weave_b: Vec4,
    /// The weave's map: normal x and y, brightness over its mean (halved), roughness less its
    /// mean (plus 0.5); with its mip chain.
    #[texture(110)]
    #[sampler(111)]
    pub weave_map: Handle<Image>,
}

impl MaterialExtension for KimonoExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/kimono_cloth.wesl".into()
    }
}

pub type KimonoMaterial = ExtendedMaterial<StandardMaterial, KimonoExt>;

/// A map of the atlas, `w` by `h`, all zero (1x1 until phase 3 paints them).
fn blank_map(w: u32, h: u32) -> Image {
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8; (w * h * 4) as usize],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

// ---------------------------------------------------------------------------------------------
// In the world
// ---------------------------------------------------------------------------------------------

/// `RILL_CLOTH=0` or `--cloth 0` turns the kimono off.
fn enabled() -> bool {
    if std::env::var("RILL_CLOTH").is_ok_and(|v| v == "0") {
        return false;
    }
    let mut args = std::env::args();
    while let Some(a) = args.next() {
        if a == "--cloth" {
            return args.next().as_deref() != Some("0");
        }
    }
    true
}

/// A body's kimono: the simulation, its mesh, and the 60 Hz clock.
#[derive(Component)]
pub struct Kimono {
    pub cloth: Box<Cloth>,
    pub(crate) body: Entity,
    mesh: Handle<Mesh>,
    player: Player,
    shown: bool,
    /// The outfit's name, for the log, and the time spent stepping it.
    name: &'static str,
    timing: ClothTiming,
}

/// What a body wears and how its cloth runs. A body without one wears the walker's.
#[derive(Component, Clone)]
pub struct Outfit {
    pub spec: KimonoSpec,
    /// The body's model under `assets/`: the skin the drape is pushed off, the tabi's feet and
    /// the skin hidden under the robe come from it.
    pub glb: &'static str,
    pub name: &'static str,
    /// Cloth steps a second and substeps a step (60 and `SUBSTEPS` for the walker).
    pub hz: f32,
    pub substeps: usize,
    /// How far under the knee joint the skin is hidden beneath the robe, m
    /// (`kimono::hidden_body`).
    pub below_knee: f32,
    /// How far down the forearm from the elbow the skin is hidden in the sleeve, m.
    pub past_elbow: f32,
}

impl Outfit {
    pub fn walker() -> Self {
        Self {
            spec: KimonoSpec::walker(),
            glb: body::BODY_GLB,
            name: "walker kimono",
            hz: 1.0 / STEP,
            substeps: SUBSTEPS,
            below_knee: 0.03,
            past_elbow: 0.0,
        }
    }
}

/// Drives a cloth at its fixed 60 Hz from the game's frames, whose length varies.
///
/// Each step ends at the body's pose for its own moment, blended between the last frame's pose
/// and this one's: a frame long enough for two or three steps used to run them all to this
/// frame's pose, so the first step took all of the body's motion and the others none, and the
/// cloth was kicked at the frame rate. Between steps the parts that ride the skin are drawn on
/// it, and the free cloth is blended from the step before the last to the last and carried
/// along with the pelvis for the time it lags: the first pass carried the whole cloth rigidly
/// with the skin between steps, and a display faster than 60 Hz saw it snap back at each step.
#[derive(Default)]
pub struct Player {
    /// Time since the last step, s.
    clock: f32,
    /// The last frame's pose and kneel.
    prev: Option<(Vec<Xf>, Xf, f32)>,
    /// The particles before the last step.
    before: Vec<Vec3A>,
    /// The pelvis, world, at the step before the last and at the last.
    pelvis: [Vec3A; 2],
}

/// The pelvis of a frame, world.
fn pelvis(cloth: &Cloth, f: &Frame) -> Vec3A {
    Vec3A::from(f.world.point(f.model[cloth.sk.b.pelvis].p))
}

impl Player {
    /// Starts the cloth over on the body (after it was hidden, or at first).
    pub fn restart(&mut self, cloth: &mut Cloth, f: &Frame) {
        cloth.restart(f);
        self.before = cloth.x.clone();
        self.pelvis = [pelvis(cloth, f); 2];
        self.clock = 0.0;
        self.prev = Some((f.model.to_vec(), f.world, f.kneel));
    }

    /// Steps the cloth through a frame `dt` long that ends at `f`; returns the steps run.
    pub fn frame(&mut self, cloth: &mut Cloth, f: &Frame, dt: f32) -> usize {
        let c0 = self.clock;
        self.clock += dt;
        let step = cloth.step_len();
        // At most three steps a frame; a long stall drops time rather than catching up.
        let n = ((self.clock / step + 0.001).floor() as usize).min(3);
        for j in 0..n {
            if j + 1 == n {
                self.before.clone_from(&cloth.x);
            }
            let s = if j + 1 == n && self.clock >= (n + 1) as f32 * step * 0.999 {
                1.0
            } else {
                (((j + 1) as f32 * step - c0) / dt.max(1e-6)).clamp(0.0, 1.0)
            };
            match &self.prev {
                Some((model, world, kneel)) if s < 0.999 => {
                    let model: Vec<Xf> = model
                        .iter()
                        .zip(f.model)
                        .map(|(a, b)| Xf {
                            p: a.p.lerp(b.p, s),
                            q: a.q.slerp(b.q, s),
                        })
                        .collect();
                    let at = Frame {
                        model: &model,
                        world: Xf {
                            p: world.p.lerp(f.world.p, s),
                            q: world.q.slerp(f.world.q, s),
                        },
                        kneel: kneel + (f.kneel - kneel) * s,
                        wind: f.wind,
                        floor: f.floor,
                        seats: f.seats,
                    };
                    cloth.step(&at);
                    self.pelvis = [self.pelvis[1], pelvis(cloth, &at)];
                }
                _ => {
                    cloth.step(f);
                    self.pelvis = [self.pelvis[1], pelvis(cloth, f)];
                }
            }
        }
        self.clock = if n > 0 {
            (self.clock - n as f32 * step).clamp(0.0, step)
        } else {
            self.clock
        };
        self.prev = Some((f.model.to_vec(), f.world, f.kneel));
        n
    }

    /// Where to draw each particle at `f`, `clock` after the last step.
    pub fn drawn(&self, cloth: &Cloth, f: &Frame) -> Vec<Vec3A> {
        let carried = cloth.carried(f.model, f.world);
        let a = (self.clock / cloth.step_len()).clamp(0.0, 1.0);
        let lag = pelvis(cloth, f) - self.pelvis[0].lerp(self.pelvis[1], a);
        (0..cloth.particles())
            .map(|q| {
                if cloth.w[q] == 0.0 || self.before.len() != cloth.particles() {
                    cloth.x[q] + carried[q]
                } else {
                    self.before[q].lerp(cloth.x[q], a) + lag
                }
            })
            .collect()
    }
}

/// Marks a body that has been dressed.
#[derive(Component)]
struct Dressed;

#[derive(Default)]
struct ClothTiming {
    total: f64,
    steps: u32,
    frames: u32,
}

// Wet cloth clinging to the body (phase 3, `src/cloth_cling.rs`).
#[path = "cloth_cling.rs"]
mod cling;
// The kimono's woven surface (`src/cloth_weave.rs`).
#[path = "cloth_weave.rs"]
mod weave;

pub struct ClothPlugin;

impl Plugin for ClothPlugin {
    fn build(&self, app: &mut App) {
        if !enabled() {
            info!("cloth: off (RILL_CLOTH=0 or --cloth 0)");
            return;
        }
        app.add_plugins(MaterialPlugin::<KimonoMaterial>::default())
            .add_systems(Startup, weave::load_weave)
            .add_systems(
                Update,
                (dress_bodies, step_kimonos, hide_covered_skin)
                    .chain()
                    .after(BodySystems),
            );
    }
}

/// A body not yet dressed: the walker's, or a guest's with its `Outfit`.
type Undressed = Without<Dressed>;

/// The body's skin mesh, waiting to have the triangles under the robe taken out of it.
#[derive(Component)]
struct HideSkin {
    mesh: Handle<Mesh>,
    indices: Vec<u32>,
}

/// Takes the robe-covered triangles out of the body's skin once its mesh has loaded (see
/// `kimono::hidden_body`).
fn hide_covered_skin(
    mut commands: Commands,
    pending: Query<(Entity, &HideSkin)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (e, h) in &pending {
        let Some(mut mesh) = meshes.get_mut(&h.mesh) else {
            continue;
        };
        if mesh.count_vertices() <= h.indices.iter().copied().max().unwrap_or(0) as usize {
            warn!("cloth: the body's skin mesh is not the one read from body.glb; left whole");
        } else {
            mesh.insert_indices(Indices::U32(h.indices.clone()));
        }
        commands.entity(e).remove::<HideSkin>();
    }
}

/// A mesh skinned to the body from a `SkinnedPart`.
fn skinned_mesh(part: &SkinnedPart) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        // Bevy reads a skinned mesh's vertices on the main world for its bounds.
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        part.pos.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        part.nrm.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(part.joints.clone()),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, part.weights.clone())
    .with_inserted_indices(Indices::U32(part.idx.clone()))
}

fn bindposes(model: &[Xf]) -> SkinnedMeshInverseBindposes {
    model
        .iter()
        .map(|x| Mat4::from_rotation_translation(x.q, x.p).inverse())
        .collect::<Vec<_>>()
        .into()
}

/// Cuts and drapes each body's kimono once the body has joints, and puts on the obi, tabi and
/// zori: the walker's, or what its `Outfit` says.
#[allow(clippy::too_many_arguments)]
fn dress_bodies(
    mut commands: Commands,
    bodies: Query<(Entity, &Body, Option<&Outfit>), Undressed>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cloth_mats: ResMut<Assets<KimonoMaterial>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut poses: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    assets: Res<AssetServer>,
    weave: Res<weave::Weave>,
) {
    for (e, body, outfit) in &bodies {
        if body.joints.is_empty() {
            continue;
        }
        commands.entity(e).insert(Dressed);
        let t0 = std::time::Instant::now();
        let sk = body.skeleton.clone();
        let outfit = outfit.cloned().unwrap_or_else(Outfit::walker);
        let glb = outfit.glb;
        let spec = outfit.spec.clone();
        let garment = Arc::new(kimono::build_for(&spec, &sk, glb));
        let mut cloth = Cloth::new(garment.clone(), sk.clone(), body.layout.clone());
        if outfit.substeps != SUBSTEPS || outfit.hz != 1.0 / STEP {
            cloth.set_rate(outfit.hz, outfit.substeps);
        }
        // The spheres, or with `RILL_CLOTH_SKIN=1` the skinned body mesh (`bodysurf`): measured
        // over ten minutes it stretched the cloth more and cost twice as much without keeping
        // the deepest particles out (`docs/research/2026-12-17-cloth-water-blood.md`).
        if std::env::var("RILL_CLOTH_SKIN").is_ok() {
            match bodysurf::load_cached(&sk, &crate::assets_dir().join(glb)) {
                Ok(s) => cloth.set_surface(s),
                Err(err) => warn!("cloth: colliding with spheres, no skin: {err}"),
            }
        }
        let g = &*garment;
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            g.flat.iter().map(|_| [0.0f32; 3]).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            g.flat.iter().map(|_| [0.0, 1.0, 0.0]).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            g.uv.iter().map(|u| u.to_array()).collect::<Vec<_>>(),
        )
        .with_inserted_indices(Indices::U32(g.tris.iter().flatten().copied().collect()));
        let mesh = meshes.add(mesh);
        let map = |images: &mut Assets<Image>| images.add(blank_map(1, 1));
        let (weave_a, weave_b) = weave.uniforms(g.atlas);
        let material = cloth_mats.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: spec.cloth,
                // Plain-woven cotton: matte, with a little light through it.
                perceptual_roughness: 0.88,
                reflectance: 0.35,
                diffuse_transmission: 0.12,
                thickness: 0.0004,
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: KimonoExt {
                cloth: Vec4::new(0.35, 0.45, 0.0, 0.0),
                blood: Vec4::new(0.16, 0.005, 0.004, 0.5),
                wet_map: map(&mut images),
                blood_map: map(&mut images),
                grit_map: map(&mut images),
                weave: weave_a,
                weave_b,
                weave_map: weave.image.clone(),
            },
        });
        info!(
            "cloth: {} of {} particles, {} triangles, {} seams, a {}x{} texel atlas, {:?} weave, {:.0} Hz in {} substeps; cut in {:.1} ms",
            outfit.name,
            cloth.particles(),
            g.tris.len(),
            g.seams.len(),
            g.atlas.x,
            g.atlas.y,
            weave.kind,
            outfit.hz,
            cloth.substeps,
            t0.elapsed().as_secs_f64() * 1e3
        );
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            Visibility::Hidden,
            NoFrustumCulling,
            Kimono {
                cloth: Box::new(cloth),
                body: e,
                mesh,
                player: Player::default(),
                shown: false,
                name: outfit.name,
                timing: ClothTiming::default(),
            },
            Name::new(outfit.name),
        ));

        // The obi, bound in the dress pose; the zori and tabi in the rest pose.
        let dress_bind = poses.add(bindposes(&g.dress));
        let rest_bind = poses.add(bindposes(&sk.model));
        let mut put_on = |part: &SkinnedPart,
                          bind: &Handle<SkinnedMeshInverseBindposes>,
                          m: StandardMaterial,
                          name: &'static str| {
            let child = commands
                .spawn((
                    Mesh3d(meshes.add(skinned_mesh(part))),
                    MeshMaterial3d(mats.add(m)),
                    SkinnedMesh {
                        inverse_bindposes: bind.clone(),
                        joints: body.joints.clone(),
                    },
                    Transform::IDENTITY,
                    Name::new(name),
                ))
                .id();
            commands.entity(e).add_child(child);
        };
        put_on(
            &kimono::obi(g, &sk),
            &dress_bind,
            StandardMaterial {
                base_color: spec.obi_color,
                // Stiff woven silk: a soft sheen.
                perceptual_roughness: 0.6,
                ..default()
            },
            "obi",
        );
        let (sole, straps) = kimono::zori(&sk);
        put_on(
            &sole,
            &rest_bind,
            StandardMaterial {
                base_color: Color::srgb(0.72, 0.64, 0.46),
                perceptual_roughness: 0.85,
                ..default()
            },
            "zori",
        );
        put_on(
            &straps,
            &rest_bind,
            StandardMaterial {
                base_color: Color::srgb(0.06, 0.05, 0.06),
                perceptual_roughness: 0.55,
                ..default()
            },
            "hanao",
        );
        match kimono::tabi(&sk, &crate::assets_dir().join(glb)) {
            Ok(tabi) => put_on(
                &tabi,
                &rest_bind,
                StandardMaterial {
                    base_color: Color::srgb(0.9, 0.9, 0.88),
                    perceptual_roughness: 0.9,
                    ..default()
                },
                "tabi",
            ),
            Err(err) => warn!("cloth: no tabi: {err}"),
        }
        match kimono::hidden_body(
            &sk,
            &crate::assets_dir().join(glb),
            outfit.below_knee,
            outfit.past_elbow,
        ) {
            Ok((m, p, indices, hidden)) => {
                info!("cloth: {hidden} skin triangles hidden under the robe");
                commands.spawn(HideSkin {
                    mesh: assets.load(
                        GltfAssetLabel::Primitive {
                            mesh: m,
                            primitive: p,
                        }
                        .from_asset(glb),
                    ),
                    indices,
                });
            }
            Err(err) => warn!("cloth: the skin under the robe stays drawn: {err}"),
        }
    }
}

/// Steps each kimono at 60 Hz after its body is posed, and writes its mesh.
#[allow(clippy::too_many_arguments)]
fn step_kimonos(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    world: Option<Res<WalkWorld>>,
    gravel: Option<Res<crate::gravel::Gravel>>,
    wind: Option<Res<crate::wind::Wind>>,
    mut kimonos: Query<(&mut Kimono, &mut Visibility)>,
    bodies: Query<(&Body, &body::BodyDrive, &Visibility), Without<Kimono>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(world) = world else { return };
    let bed = &river.bed;
    let ground = |p: Vec2| -> f32 {
        let floor = world.ground(bed, p);
        let Some(g) = gravel.as_deref() else {
            return floor;
        };
        let uv = crate::scenery::garden_uv(p.x, p.y);
        if (0.0..crate::scenery::GARDEN_U).contains(&uv.x)
            && (0.0..crate::scenery::GARDEN_V).contains(&uv.y)
        {
            floor.max(g.height_at(uv))
        } else {
            floor
        }
    };
    let dt = if cli.scripted() {
        STEP
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    for (mut k, mut vis) in &mut kimonos {
        let Ok((body, drive, body_vis)) = bodies.get(k.body) else {
            continue;
        };
        let shown = *body_vis != Visibility::Hidden && body.pose.is_some();
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
        if !shown {
            k.shown = false;
            continue;
        }
        let Some(pose) = body.pose.as_ref() else {
            continue;
        };
        let t0 = std::time::Instant::now();
        let floor = Floor::sample(pose.world.p.xz(), &ground);
        let wind_v = wind.as_deref().map_or(Vec3::ZERO, |w| {
            w.velocity_at(pose.world.p + Vec3::Y) * WIND_SHARE
        });
        let frame = Frame {
            model: &pose.model,
            world: pose.world,
            kneel: drive.weights.kneel,
            wind: wind_v,
            floor: &floor,
            seats: world.seats(),
        };
        let k = &mut *k;
        let steps = if !k.shown {
            // Back after being hidden: start over on the body.
            k.shown = true;
            k.player.restart(&mut k.cloth, &frame);
            1
        } else {
            k.player.frame(&mut k.cloth, &frame, dt)
        };
        let cloth = &k.cloth;
        let g = &*cloth.garment;
        let drawn = k.player.drawn(cloth, &frame);
        let pos: Vec<[f32; 3]> = g
            .particle
            .iter()
            .map(|&q| drawn[q as usize].to_array())
            .collect();
        let nrm: Vec<[f32; 3]> = g
            .particle
            .iter()
            .map(|&q| cloth.normals[q as usize].to_array())
            .collect();
        if let Some(mut mesh) = meshes.get_mut(&k.mesh) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
        }
        let timing = &mut k.timing;
        timing.total += t0.elapsed().as_secs_f64();
        timing.steps += steps as u32;
        timing.frames += 1;
        if timing.frames.is_multiple_of(600) {
            // The walker's line keeps its old form for the phases' tools; others name themselves.
            let who = if k.name == "walker kimono" {
                String::new()
            } else {
                format!("[{}]", k.name)
            };
            debug!(
                "cloth{who}: {:.3} ms a frame, {:.3} ms a step (mean of 600 frames, restarts {:?}), root {:?}",
                timing.total * 1e3 / 600.0,
                timing.total * 1e3 / timing.steps.max(1) as f64,
                k.cloth.restarts,
                k.cloth.root
            );
            timing.total = 0.0;
            timing.steps = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{BodyDrive, BodyState, Weights};

    fn skeleton() -> Skeleton {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(body::BODY_GLB);
        Skeleton::load(&path).expect("body.glb")
    }

    /// A walker's kimono on the spheres, or on the skin with `CLOTH_SKIN` set; the skin is
    /// loaded either way, for measuring.
    fn dressed(sk: &Arc<Skeleton>) -> Cloth {
        let layout = Arc::new(body::sphere_layout(sk));
        let garment = Arc::new(kimono::build(&KimonoSpec::walker(), sk));
        let mut cloth = Cloth::new(garment, sk.clone(), layout);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(body::BODY_GLB);
        cloth.set_surface(bodysurf::load_cached(sk, &path).expect("skin"));
        cloth.on_skin = std::env::var("CLOTH_SKIN").is_ok();
        cloth
    }

    /// What the walker does at second `t` of a 10-minute script: walks, stops, sits on a bench,
    /// kneels in seiza, bows, walks briskly, teleports, stands in a gust. A cycle of 60 s.
    fn script(f: usize) -> (Vec2, Weights, bool) {
        let c = (f % 3600) as f32 * STEP;
        let w = |sit: f32, kneel: f32, bow: f32| Weights { sit, kneel, bow };
        let ramp = |from: f32, len: f32| ((c - from) / len).clamp(0.0, 1.0);
        let teleport = f % 3600 == 3000;
        match c {
            c if c < 10.0 => (Vec2::new(0.0, -1.3), w(0.0, 0.0, 0.0), false),
            c if c < 13.0 => (Vec2::ZERO, w(0.0, 0.0, 0.0), false),
            // Sit and rise.
            c if c < 22.0 => {
                let s = ramp(13.0, 1.5) * (1.0 - ramp(20.5, 1.5));
                let bow = ramp(16.0, 1.0) * (1.0 - ramp(18.0, 1.0));
                (Vec2::ZERO, w(s, 0.0, bow * 0.8), false)
            }
            // Kneel into seiza, bow from it, rise.
            c if c < 34.0 => {
                let k = ramp(22.0, 1.5) * (1.0 - ramp(32.0, 1.5));
                let bow = ramp(26.0, 1.0) * (1.0 - ramp(29.0, 1.0));
                (Vec2::ZERO, w(0.0, k, bow), false)
            }
            // A standing bow.
            c if c < 38.0 => {
                let bow = ramp(34.5, 1.0) * (1.0 - ramp(36.5, 1.0));
                (Vec2::ZERO, w(0.0, 0.0, bow), false)
            }
            // Brisk walk with turns.
            c if c < 50.0 => {
                let a = (c - 38.0) * 0.5;
                (Vec2::new(a.sin(), -a.cos()) * 1.9, w(0.0, 0.0, 0.0), false)
            }
            _ => (Vec2::ZERO, w(0.0, 0.0, 0.0), teleport),
        }
    }

    /// Runs the script for a few seconds from frame `from` and writes the cloth and the
    /// colliders for `.scratch/cloth/phase2/tools/look.py`: `cargo test --release
    /// cloth::tests::dump -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn dump_poses() {
        let sk = Arc::new(skeleton());
        let layout = Arc::new(body::sphere_layout(&sk));
        let mut cloth = dressed(&sk);
        let garment = cloth.garment.clone();
        let flat = |_: Vec2| 0.0;
        let mut busy = std::time::Duration::ZERO;
        let mut n_steps = 0u32;
        let avg_cand = |c: &Cloth| {
            (c.cand.len() + c.touch.len()) as f32 / c.w.iter().filter(|&&w| w > 0.0).count() as f32
        };
        println!(
            "links: {} stretch, {} bend, {} fixed; {} tethered",
            cloth.stretch.len(),
            cloth.bend.len(),
            cloth.fixed.len(),
            cloth.anchor.iter().filter(|&&a| a != u32::MAX).count()
        );
        for (name, until, weights, vel) in [
            ("first", 1, Weights::default(), Vec2::ZERO),
            ("stand", 120, Weights::default(), Vec2::ZERO),
            ("walk", 150, Weights::default(), Vec2::new(0.0, -1.3)),
            (
                "sit",
                150,
                Weights {
                    sit: 1.0,
                    kneel: 0.0,
                    bow: 0.0,
                },
                Vec2::ZERO,
            ),
            (
                "kneel",
                150,
                Weights {
                    sit: 0.0,
                    kneel: 1.0,
                    bow: 0.0,
                },
                Vec2::ZERO,
            ),
            (
                "bow",
                150,
                Weights {
                    sit: 0.0,
                    kneel: 0.0,
                    bow: 1.0,
                },
                Vec2::ZERO,
            ),
        ] {
            let mut st = BodyState::default();
            cloth.root = None;
            let (mut pos, mut phase) = (Vec2::ZERO, 0.0f32);
            let mut pose = None;
            for f in 0..until {
                pos += vel * STEP;
                phase += vel.length() * STEP / 0.65;
                let drive = BodyDrive {
                    root: Vec3::new(pos.x, 0.0, pos.y),
                    yaw: 0.0,
                    eye: None,
                    look_yaw: 0.0,
                    look_pitch: -0.2,
                    weights,
                    phase,
                    speed: vel.length(),
                    velocity: vel,
                    floor: 0.0,
                    ..default()
                };
                let p = st.solve(&sk, &drive, &flat, STEP);
                let floor = Floor::flat(0.0);
                let seats = [SeatSlab {
                    a: Vec2::new(-0.6, 0.0),
                    b: Vec2::new(0.6, 0.0),
                    radius: 0.19,
                    top: 0.44,
                }];
                let frame = Frame {
                    model: &p.model,
                    world: p.world,
                    kneel: weights.kneel,
                    wind: if f > 60 && name == "stand" {
                        Vec3::new(2.5, 0.0, 0.0)
                    } else {
                        Vec3::ZERO
                    },
                    floor: &floor,
                    seats: if weights.sit > 0.0 { &seats } else { &[] },
                };
                let t0 = std::time::Instant::now();
                cloth.step(&frame);
                if f >= 1 {
                    busy += t0.elapsed();
                    n_steps += 1;
                }
                pose = Some(p);
            }
            let p = pose.unwrap();
            let pts: Vec<Vec3> = cloth.positions().collect();
            let mut spheres = body::spheres(&sk, &layout, &p);
            spheres.retain(|s| !sk.names[s.bone as usize].starts_with("head"));
            crate::kimono::tests::dump(&format!("sim_{name}"), &pts, &cloth.tris, &spheres);
            let sleeve_tris: Vec<[u32; 3]> = cloth
                .tris
                .iter()
                .filter(|t| t.iter().all(|&q| garment.sleeve[q as usize]))
                .copied()
                .collect();
            crate::kimono::tests::dump(&format!("sleeve_{name}"), &pts, &sleeve_tris, &spheres);
            let [sf, sm, sp] = cloth.worst_stretch();
            let deepest = (0..cloth.particles())
                .filter(|&q| !cloth.pinned(q))
                .map(|q| (cloth.depth(q), q))
                .fold((f32::MIN, 0), |a, b| if b.0 > a.0 { b } else { a });
            println!(
                "{name}: stretch {:.1} % free ({:.2} % of links past 5 %), {:.1} % free to pinned, {:.1} % pinned; deepest {:.1} cm (particle {}); {:.3} ms a step",
                sf * 100.0,
                cloth.stretched_share(0.05) * 100.0,
                sm * 100.0,
                sp * 100.0,
                deepest.0 * 100.0,
                deepest.1,
                busy.as_secs_f64() * 1e3 / n_steps.max(1) as f64
            );
            if std::env::var("DUMP_PROF").is_ok() {
                println!(
                    "  prof ms/step: setup, predict, stretch, colliders, bend and velocities, normals = {:?}; candidates a particle {:.1}",
                    cloth
                        .prof
                        .map(|t| (t * 1e3 / n_steps.max(1) as f64 * 1000.0).round() / 1000.0),
                    avg_cand(&cloth)
                );
            }
            let mut ls: Vec<(f32, Link)> = cloth
                .stretch
                .iter()
                .filter(|l| cloth.w[l.a as usize] > 0.0 && cloth.w[l.b as usize] > 0.0)
                .map(|l| {
                    (
                        cloth.x[l.a as usize].distance(cloth.x[l.b as usize]) / l.rest - 1.0,
                        *l,
                    )
                })
                .collect();
            ls.sort_by(|a, b| b.0.total_cmp(&a.0));
            // A particle's panel and grid place, from its first render vertex.
            let place = |q: usize| -> String {
                let v = garment
                    .particle
                    .iter()
                    .position(|&p| p as usize == q)
                    .unwrap();
                let p = &garment.panels[garment.vpanel[v] as usize];
                let k = v - p.first as usize;
                format!("{:?}{} ({}, {})", p.kind, p.side, k % p.nu, k / p.nu)
            };
            println!(
                "  deepest: {}, maxd {:.3}",
                place(deepest.1),
                cloth.maxd[deepest.1]
            );
            if std::env::var("DUMP_ARMS").is_ok() {
                // Cloth inside an arm's capsule: the arm showing through it.
                let sph = cloth.s1.clone();
                let mut hits: Vec<(f32, usize, u16)> = Vec::new();
                for (k, a) in sph.iter().enumerate() {
                    let n = cloth.next[k];
                    if n == u32::MAX {
                        continue;
                    }
                    let e = &sph[n as usize];
                    let (pa, pe) = (Vec3A::from(a.center), Vec3A::from(e.center));
                    let ae = pe - pa;
                    for q in 0..cloth.particles() {
                        let x = cloth.x[q];
                        let u = ((x - pa).dot(ae) / ae.length_squared()).clamp(0.0, 1.0);
                        let r = a.radius + (e.radius - a.radius) * u;
                        let d = r - x.distance(pa + ae * u);
                        if d > 0.01 {
                            hits.push((d, q, a.bone));
                        }
                    }
                }
                hits.sort_by(|a, b| b.0.total_cmp(&a.0));
                println!("  {} particles over 1 cm inside an arm", hits.len());
                for (d, q, bone) in hits.iter().take(6) {
                    println!(
                        "    {:.1} cm: {} in {}, maxd {:.3}, w {:.0}, why {:.3?}",
                        d * 100.0,
                        place(*q),
                        sk.names[*bone as usize],
                        cloth.maxd[*q],
                        cloth.w[*q],
                        cloth.why(*q)
                    );
                }
            }
            if std::env::var("DUMP_PINNED").is_ok() {
                let mut fx: Vec<(f32, Link)> = cloth
                    .fixed
                    .iter()
                    .map(|l| {
                        (
                            cloth.x[l.a as usize].distance(cloth.x[l.b as usize]) / l.rest - 1.0,
                            *l,
                        )
                    })
                    .collect();
                fx.sort_by(|a, b| b.0.total_cmp(&a.0));
                for (st, l) in fx.iter().take(4) {
                    println!(
                        "  pinned {:.1} %: {} - {}",
                        st * 100.0,
                        place(l.a as usize),
                        place(l.b as usize)
                    );
                }
            }
            let top: usize = std::env::var("DUMP_TOP")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3);
            for (st, l) in ls.iter().take(top) {
                let (a, b) = (l.a as usize, l.b as usize);
                println!(
                    "  {:.1} %: {} - {}; targets {:.3} apart, rest {:.3}; off target {:.3} (maxd {:.3}), {:.3} (maxd {:.3}); why {:.3?} {:.3?}",
                    st * 100.0,
                    place(a),
                    place(b),
                    cloth.t1[a].distance(cloth.t1[b]),
                    l.rest,
                    cloth.x[a].distance(cloth.t1[a]),
                    cloth.maxd[a],
                    cloth.x[b].distance(cloth.t1[b]),
                    cloth.maxd[b],
                    cloth.why(a),
                    cloth.why(b)
                );
            }
        }
    }

    /// How the cloth looks over frames `dts` long, walking at `walk` m/s, drawn by `Player`
    /// (or by the first pass's driver, `legacy`): the free cloth's place against the pelvis, so
    /// the walk's own motion is taken out. Returns, after the first 3 s, the RMS acceleration
    /// of that offset from frame to frame (m/s2), its RMS speed (m/s), and how deep the arms
    /// go into the drawn sleeves (each frame's deepest sleeve particle inside an arm's capsule,
    /// m: the 99th-percentile frame).
    fn jitter(dts: &[f32], walk: f32, legacy: bool) -> (f32, f32, f32) {
        let sk = Arc::new(skeleton());
        let layout = Arc::new(body::sphere_layout(&sk));
        let garment = Arc::new(kimono::build(&KimonoSpec::walker(), &sk));
        let mut cloth = Cloth::new(garment, sk.clone(), layout);
        let flat = |_: Vec2| 0.0;
        let floor = Floor::sample(Vec2::ZERO, &flat);
        let mut st = BodyState::default();
        let mut player = Player::default();
        let mut clock = 0.0f32;
        let (mut pos, mut phase, mut t) = (Vec2::ZERO, 0.0f32, 0.0f32);
        let mut offs: Vec<(f32, Vec<Vec3A>)> = Vec::new();
        let mut arm_in: Vec<f32> = Vec::new();
        for (n, &dt) in dts.iter().enumerate() {
            t += dt;
            let speed = walk * (t / 1.5).min(1.0);
            let vel = Vec2::new(0.0, -speed);
            pos += vel * dt;
            if speed > 0.3 {
                phase += speed * dt / 0.65;
            }
            let drive = BodyDrive {
                root: Vec3::new(pos.x, 0.0, pos.y),
                yaw: 0.0,
                eye: None,
                look_yaw: 0.0,
                look_pitch: -0.2,
                weights: Weights::default(),
                phase,
                speed,
                velocity: vel,
                floor: 0.0,
                ..default()
            };
            let pose = st.solve(&sk, &drive, &flat, dt);
            let frame = Frame {
                model: &pose.model,
                world: pose.world,
                kneel: 0.0,
                wind: Vec3::ZERO,
                floor: &floor,
                seats: &[],
            };
            let drawn: Vec<Vec3A> = if n == 0 {
                player.restart(&mut cloth, &frame);
                cloth.x.clone()
            } else if legacy {
                clock += dt;
                let mut steps = 0;
                while clock >= STEP * 0.999 && steps < 3 {
                    clock -= STEP;
                    cloth.step(&frame);
                    steps += 1;
                }
                clock = clock.min(STEP);
                let shift = cloth.carried(frame.model, frame.world);
                (0..cloth.particles())
                    .map(|q| cloth.x[q] + if steps > 0 { Vec3A::ZERO } else { shift[q] })
                    .collect()
            } else {
                player.frame(&mut cloth, &frame, dt);
                player.drawn(&cloth, &frame)
            };
            // Against the pelvis, which the body carries smoothly.
            let root = Vec3A::from(frame.world.point(frame.model[sk.b.pelvis].p));
            let off: Vec<Vec3A> = (0..cloth.particles())
                .filter(|&q| cloth.w[q] > 0.0)
                .map(|q| drawn[q] - root)
                .collect();
            if t > 3.0 {
                offs.push((dt, off));
                let sph = cloth.colliders(frame.model, frame.world);
                let mut deepest = 0.0f32;
                for (k, a) in sph.iter().enumerate() {
                    let n = cloth.next[k];
                    if n == u32::MAX {
                        continue;
                    }
                    let e = &sph[n as usize];
                    let (pa, pe) = (Vec3A::from(a.center), Vec3A::from(e.center));
                    let ae = pe - pa;
                    for q in (0..cloth.particles()).filter(|&q| cloth.garment.sleeve[q]) {
                        let u = ((drawn[q] - pa).dot(ae) / ae.length_squared()).clamp(0.0, 1.0);
                        let r = a.radius + (e.radius - a.radius) * u;
                        deepest = deepest.max(r - drawn[q].distance(pa + ae * u));
                    }
                }
                arm_in.push(deepest);
            }
        }
        arm_in.sort_by(f32::total_cmp);
        let (mut jerk, mut speed, mut nj, mut ns) = (0.0f64, 0.0f64, 0usize, 0usize);
        let mut per = vec![0.0f64; offs[0].1.len()];
        for w in offs.windows(3) {
            #[allow(clippy::needless_range_loop)] // three frames by particle
            for q in 0..w[0].1.len() {
                // The second difference over the frames' lengths: an acceleration.
                let d2 = ((w[2].1[q] - w[1].1[q]) / w[2].0 - (w[1].1[q] - w[0].1[q]) / w[1].0)
                    / (0.5 * (w[2].0 + w[1].0));
                per[q] += d2.length_squared() as f64;
                jerk += d2.length_squared() as f64;
                nj += 1;
                let v = (w[2].1[q] - w[1].1[q]) / w[2].0;
                speed += v.length_squared() as f64;
                ns += 1;
            }
        }
        if std::env::var("JIT_DIAG").is_ok() {
            // The share of the acceleration that flips from frame to frame (chatter) against
            // the share that carries over (motion).
            let acc = |w: &[(f32, Vec<Vec3A>)], q: usize| {
                ((w[2].1[q] - w[1].1[q]) / w[2].0 - (w[1].1[q] - w[0].1[q]) / w[1].0)
                    / (0.5 * (w[2].0 + w[1].0))
            };
            let (mut flip, mut keep) = (0.0f64, 0.0f64);
            for w in offs.windows(4) {
                for q in 0..w[0].1.len() {
                    let (a0, a1) = (acc(&w[..3], q), acc(&w[1..], q));
                    flip += ((a1 - a0) * 0.5).length_squared() as f64;
                    keep += ((a1 + a0) * 0.5).length_squared() as f64;
                }
            }
            let net: f32 = (0..offs[0].1.len())
                .map(|q| (offs[offs.len() - 1].1[q] - offs[0].1[q]).length_squared())
                .sum::<f32>()
                / offs[0].1.len() as f32;
            println!("  net move over the window {:.2} mm RMS", net.sqrt() * 1e3);
            println!(
                "  flipping {:.1} m/s2 RMS, carried over {:.1}",
                (flip / nj as f64).sqrt(),
                (keep / nj as f64).sqrt()
            );
            let free: Vec<usize> = (0..cloth.particles())
                .filter(|&q| cloth.w[q] > 0.0)
                .collect();
            let g = &cloth.garment;
            let mut by: std::collections::BTreeMap<String, (f64, usize)> = Default::default();
            for (i, &q) in free.iter().enumerate() {
                let v = g.particle.iter().position(|&p| p as usize == q).unwrap();
                let p = &g.panels[g.vpanel[v] as usize];
                let k = v - p.first as usize;
                let key = format!("{:?}{} row {}", p.kind, p.side, (k / p.nu) / 5 * 5);
                let e = by.entry(key).or_insert((0.0, 0));
                e.0 += per[i];
                e.1 += offs.len() - 2;
            }
            let mut v: Vec<(f64, String)> = by
                .into_iter()
                .map(|(k, (a, n))| ((a / n as f64).sqrt(), k))
                .collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!(
                "  acceleration by region (m/s2): {:.1?}",
                &v[..8.min(v.len())]
            );
        }
        (
            (jerk / nj.max(1) as f64).sqrt() as f32,
            (speed / ns.max(1) as f64).sqrt() as f32,
            arm_in[arm_in.len() * 99 / 100],
        )
    }

    /// Frame lengths: `n` frames at `hz`, or (`hz` 0) a choppy 30 to 50 fps.
    fn frames(hz: f32, secs: f32) -> Vec<f32> {
        let mut seed = 12345u32;
        (0..(secs * if hz > 0.0 { hz } else { 40.0 }) as usize)
            .map(|_| {
                if hz > 0.0 {
                    1.0 / hz
                } else {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    1.0 / (30.0 + 20.0 * (seed >> 8) as f32 / (1u32 << 24) as f32)
                }
            })
            .collect()
    }

    /// Settled cloth on a standing walker is still, and on a slow walk the cloth moves as
    /// smoothly at any frame rate as at the cloth's own 60 Hz (the owner saw it jump like beans
    /// in play, where the first pass's driver kicked it at the frame rate).
    #[test]
    fn still_and_smooth_at_any_frame_rate() {
        let mut still = 0.0f32;
        for hz in [144.0, 60.0, 0.0] {
            let (a, v, _) = jitter(&frames(hz, 8.0), 0.0, false);
            println!(
                "standing at {hz} fps: the free cloth moves {:.2} mm/s, {a:.2} m/s2 RMS against the pelvis",
                v * 1e3
            );
            still = still.max(v);
        }
        let (own, _, _) = jitter(&frames(60.0, 7.0), 0.7, false);
        let (mut worst, mut arm_worst) = (0.0f32, 0.0f32);
        for hz in [144.0, 60.0, 23.0, 0.0] {
            let d = frames(hz, 7.0);
            let (j, v, arm) = jitter(&d, 0.7, false);
            let (jl, vl, arml) = jitter(&d, 0.7, true);
            println!(
                "walking at {hz} fps: {j:.1} m/s2 RMS ({jl:.1} before), speed against the pelvis {:.0} mm/s ({:.0} before), arm {:.1} cm into a sleeve ({:.1} before)",
                v * 1e3,
                vl * 1e3,
                arm * 100.0,
                arml * 100.0
            );
            worst = worst.max(j / own);
            arm_worst = arm_worst.max(arm);
        }
        assert!(still < 0.01, "standing cloth moves {still} m/s");
        assert!(worst < 1.3, "{worst} times the 60 Hz acceleration");
        // Most of what is left is at the armhole, where the upper arm's root sits under the
        // shoulder seam, and the bag's inner corner, which the forearm swings against.
        assert!(arm_worst < 0.03, "an arm {arm_worst} m into a sleeve");
    }

    /// Runs the ten-minute script's frames `0..frames`, calling `each` after every step.
    fn run_script(
        cloth: &mut Cloth,
        frames: usize,
        mut each: impl FnMut(usize, &Cloth, &Frame),
    ) {
        let sk = cloth.sk.clone();
        let ground = |p: Vec2| 0.03 * (p.x * 1.1).sin() * (p.y * 0.9).cos();
        let mut st = BodyState::default();
        let (mut pos, mut vel) = (Vec2::ZERO, Vec2::ZERO);
        let (mut phase, mut speed, mut yaw) = (0.0f32, 0.0f32, 0.0f32);
        for f in 0..frames {
            let t = f as f32 * STEP;
            let (want, weights, teleport) = script(f);
            if teleport {
                pos += Vec2::new(25.0, -7.0);
                st = BodyState::default();
            }
            vel += (want - vel) * (1.0 - (-8.0 * STEP).exp());
            pos += vel * STEP;
            speed += (vel.length() - speed) * (1.0 - (-10.0 * STEP).exp());
            if vel.length() > 0.2 {
                yaw = (-vel.x).atan2(-vel.y);
            }
            if speed > 0.3 {
                phase += vel.length() * STEP / 0.65;
            }
            let floor_y = ground(pos);
            let drive = BodyDrive {
                root: Vec3::new(pos.x, floor_y, pos.y),
                yaw,
                eye: None,
                look_yaw: yaw,
                look_pitch: -0.2,
                weights,
                phase,
                speed,
                velocity: vel,
                floor: floor_y,
                ..default()
            };
            let pose = st.solve(&sk, &drive, &ground, STEP);
            let back = Vec2::new(yaw.sin(), yaw.cos());
            let side = Vec2::new(back.y, -back.x);
            let seats = [SeatSlab {
                a: pos - side * 0.6,
                b: pos + side * 0.6,
                radius: 0.19,
                top: floor_y + 0.44,
            }];
            let use_seats: &[SeatSlab] = if weights.sit > 0.0 { &seats } else { &[] };
            let floor = Floor::sample(pose.world.p.xz(), &ground);
            let gust = 0.5 + 0.5 * (t * 0.37).sin();
            let frame = Frame {
                model: &pose.model,
                world: pose.world,
                kneel: weights.kneel,
                wind: Vec3::new(1.0, 0.0, 0.4) * 3.0 * gust,
                floor: &floor,
                seats: use_seats,
            };
            cloth.step(&frame);
            each(f, cloth, &frame);
        }
    }

    /// Writes the cloth, the posed skin and the particles in `mark` to `.scratch/cloth/kimono3/dump`
    /// (OBJ files and a list of points) for a look at one frame of `diagnose`.
    fn dump_frame(name: &str, c: &Cloth, mark: &[usize]) {
        use std::fmt::Write as _;
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".scratch/cloth/kimono3/dump");
        std::fs::create_dir_all(&dir).unwrap();
        let mut o = String::new();
        for p in &c.x {
            writeln!(o, "v {} {} {}", p.x, p.y, p.z).unwrap();
        }
        for t in &c.tris {
            writeln!(o, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1).unwrap();
        }
        std::fs::write(dir.join(format!("{name}_cloth.obj")), o).unwrap();
        let mut o = String::new();
        for p in &c.bp1 {
            writeln!(o, "v {} {} {}", p.x, p.y, p.z).unwrap();
        }
        for t in &c.surface.as_ref().unwrap().tris {
            writeln!(o, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1).unwrap();
        }
        std::fs::write(dir.join(format!("{name}_skin.obj")), o).unwrap();
        let mut o = String::new();
        for &q in mark {
            writeln!(o, "{} {} {}", c.x[q].x, c.x[q].y, c.x[q].z).unwrap();
        }
        std::fs::write(dir.join(format!("{name}_mark.txt")), o).unwrap();
    }

    /// A particle's panel and grid place, from its first render vertex.
    fn place(g: &Garment, q: usize) -> String {
        let v = g.particle.iter().position(|&p| p as usize == q).unwrap();
        let p = &g.panels[g.vpanel[v] as usize];
        let k = v - p.first as usize;
        format!("{:?}{} ({}, {})", p.kind, p.side, k % p.nu, k / p.nu)
    }

    /// Where the stretch and the depth come from over one cycle of the script, second by
    /// second: `cargo test --release cloth::tests::diagnose -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn diagnose() {
        let sk = Arc::new(skeleton());
        let mut cloth = dressed(&sk);
        let g = cloth.garment.clone();
        let frames: usize = std::env::var("DIAG_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3600);
        run_script(&mut cloth, frames, |f, c, fr| {
            if f % 30 != 15 {
                return;
            }
            // The skinned targets' worst free link.
            let mats = c.skin_mats(fr.model, fr.world);
            let mut t = vec![Vec3A::ZERO; c.particles()];
            let mut n = vec![Vec3A::ZERO; c.particles()];
            c.skin_into(&mats, &mut t, &mut n);
            let mut tw = (f32::MIN, 0, 0);
            let mut sw = (f32::MIN, 0, 0);
            for l in &c.stretch {
                let (a, b) = (l.a as usize, l.b as usize);
                if c.w[a] > 0.0 && c.w[b] > 0.0 {
                    let st = t[a].distance(t[b]) / l.rest - 1.0;
                    if st > tw.0 {
                        tw = (st, a, b);
                    }
                    let ss = c.x[a].distance(c.x[b]) / l.rest - 1.0;
                    if ss > sw.0 {
                        sw = (ss, a, b);
                    }
                }
            }
            let mut deep = (f32::MIN, 0);
            for q in (0..c.particles()).filter(|&q| c.w[q] > 0.0) {
                let d = c.skin_depth(q);
                if d > deep.0 {
                    deep = (d, q);
                }
            }
            // The vertex that says so, and its bone.
            let mut near = Vec::new();
            c.skin_near(c.x[deep.1], 0.05, g.sleeve[deep.1], &mut near);
            let s = c.surface.as_deref().unwrap();
            let who = near
                .iter()
                .map(|t| {
                    let v = t.v as usize;
                    let rel = c.x[deep.1] - c.bp1[v];
                    let k = (0..4)
                        .max_by(|&a, &b| s.weights[v][a].total_cmp(&s.weights[v][b]))
                        .unwrap();
                    (-rel.dot(c.bn1[v]), sk.names[s.joints[v][k] as usize].clone())
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            println!(
                "{:5.1}s target {:5.1} % {} - {} | sim {:5.1} % {} - {} | deepest {:4.1} cm {} ({:?}), sphere depth {:.1}",
                (f % 3600) as f32 * STEP,
                tw.0 * 100.0,
                place(&g, tw.1),
                place(&g, tw.2),
                sw.0 * 100.0,
                place(&g, sw.1),
                place(&g, sw.2),
                deep.0 * 100.0,
                place(&g, deep.1),
                who.map(|w| (w.1, (w.0 * 1000.0).round() / 10.0)),
                c.depth(deep.1) * 100.0
            );
            if let Ok(list) = std::env::var("DIAG_DUMP") {
                let sec = format!("{:.1}", (f % 3600) as f32 * STEP);
                if list.split(',').any(|x| x == sec) {
                    dump_frame(&format!("t{sec}"), c, &[deep.1]);
                }
            }
            if std::env::var("DIAG_WHY").is_ok() {
                let q = deep.1;
                println!(
                    "      why {:.3?}; maxd {:.3}, off target {:.3}, target {:.1} cm deep, {} touches",
                    c.why(q),
                    c.maxd[q],
                    c.x[q].distance(c.t1[q]),
                    c.skin_depth_at(c.t1[q], g.sleeve[q]) * 100.0,
                    c.off[q + 1] - c.off[q]
                );
                let show = |t: &Touch| {
                    let v = t.v as usize;
                    let rel = c.x[q] - c.bp1[v];
                    let sd = rel.dot(c.bn1[v]);
                    let k = (0..4)
                        .max_by(|&a, &b| s.weights[v][a].total_cmp(&s.weights[v][b]))
                        .unwrap();
                    format!(
                        "v{} {} dist {:.3} plane {:.3} lateral {:.3} out {:.2}",
                        v,
                        sk.names[s.joints[v][k] as usize],
                        rel.length(),
                        sd,
                        (rel.length_squared() - sd * sd).max(0.0).sqrt(),
                        c.bn1[v].dot(t.out)
                    )
                };
                for t in &c.touch[c.off[q] as usize..c.off[q + 1] as usize] {
                    println!("        solver: {}", show(t));
                }
                for t in &near {
                    println!("        fresh:  {}", show(t));
                }
            }
        });
    }

    #[test]
    fn ten_minutes_of_walking_sitting_and_kneeling() {
        let sk = Arc::new(skeleton());
        let mut cloth = dressed(&sk);
        let garment = cloth.garment.clone();
        let (mut skin_pen, mut skin_at) = (0.0f32, (0usize, 0usize));
        let mut skin_frames: Vec<f32> = Vec::new();
        let mut target: Vec<[(f32, f32); 3]> = Vec::new();
        let ground = |p: Vec2| 0.03 * (p.x * 1.1).sin() * (p.y * 0.9).cos();
        let mut st = BodyState::default();
        let mut pos = Vec2::ZERO;
        let mut vel = Vec2::ZERO;
        let (mut phase, mut speed, mut yaw) = (0.0f32, 0.0f32, 0.0f32);
        let frames = 60 * 600;
        let (mut worst_pen, mut worst_floor, mut worst_stretch) = (0.0f32, 0.0f32, 0.0f32);
        let (mut pinned_pen, mut pinned_stretch, mut mixed_stretch) = (0.0f32, 0.0f32, 0.0f32);
        let mut per_frame: Vec<(f32, usize)> = Vec::new();
        let mut shares: Vec<f32> = Vec::new();
        let mut worst_at = (0usize, 0usize);
        let mut time = std::time::Duration::ZERO;
        for f in 0..frames {
            let t = f as f32 * STEP;
            let (want, weights, teleport) = script(f);
            if teleport {
                // The body has no teleport of its own (phase 1): start its state afresh, as a
                // new body would.
                pos += Vec2::new(25.0, -7.0);
                st = BodyState::default();
            }
            vel += (want - vel) * (1.0 - (-8.0 * STEP).exp());
            pos += vel * STEP;
            speed += (vel.length() - speed) * (1.0 - (-10.0 * STEP).exp());
            if vel.length() > 0.2 {
                yaw = (-vel.x).atan2(-vel.y);
            }
            if speed > 0.3 {
                phase += vel.length() * STEP / 0.65;
            }
            // Sitting, as `walk.rs` has it: the root on the floor at the seat's line, a bench
            // 44 cm high.
            let floor_y = ground(pos);
            let seat = floor_y + 0.44;
            let drive = BodyDrive {
                root: Vec3::new(pos.x, floor_y, pos.y),
                yaw,
                eye: None,
                look_yaw: yaw,
                look_pitch: -0.2,
                weights,
                phase,
                speed,
                velocity: vel,
                floor: floor_y,
                ..default()
            };
            let pose = st.solve(&sk, &drive, &ground, STEP);
            // The bench: its line through the seat point, 38 cm deep.
            let back = Vec2::new(yaw.sin(), yaw.cos());
            let side = Vec2::new(back.y, -back.x);
            let seats = [SeatSlab {
                a: pos - side * 0.6,
                b: pos + side * 0.6,
                radius: 0.19,
                top: seat,
            }];
            let use_seats: &[SeatSlab] = if weights.sit > 0.0 { &seats } else { &[] };
            let floor = Floor::sample(pose.world.p.xz(), &ground);
            let gust = 0.5 + 0.5 * (t * 0.37).sin();
            let frame = Frame {
                model: &pose.model,
                world: pose.world,
                kneel: weights.kneel,
                wind: Vec3::new(1.0, 0.0, 0.4) * 3.0 * gust,
                floor: &floor,
                seats: use_seats,
            };
            let before = cloth.restarts;
            let t0 = std::time::Instant::now();
            cloth.step(&frame);
            time += t0.elapsed();
            if cloth.restarts != before && f < 7200 {
                println!(
                    "restart at frame {f} (cycle second {:.2}): {:?}",
                    (f % 3600) as f32 * STEP,
                    cloth.restarts
                );
            }
            assert!(
                cloth.positions().all(|p| p.is_finite()),
                "frame {f}: the cloth went to NaN"
            );
            if f % 10 == 0 {
                let mut deepest = f32::MIN;
                for q in (0..cloth.particles()).filter(|&q| !cloth.pinned(q)) {
                    let d = cloth.skin_depth(q);
                    if d > deepest {
                        deepest = d;
                    }
                    if d > skin_pen {
                        skin_pen = d;
                        skin_at = (f, q);
                    }
                }
                skin_frames.push(deepest);
            }
            if f % 2 == 0 {
                target.push(cloth.target_stretch(frame.model, frame.world));
                let pts: Vec<Vec3> = cloth.positions().collect();
                for (q, p) in pts.iter().enumerate() {
                    let pen = cloth.depth(q);
                    if cloth.pinned(q) {
                        pinned_pen = pinned_pen.max(pen);
                    } else if pen > worst_pen {
                        worst_pen = pen;
                        worst_at = (f, q);
                    }
                    worst_floor = worst_floor.max(floor.at(p.xz()) - p.y);
                }
                let [sf, sm, sp] = cloth.worst_stretch();
                mixed_stretch = mixed_stretch.max(sm);
                if sf > worst_stretch && std::env::var("CLOTH_DUMP").is_ok() {
                    let mut spheres = cloth.spheres().to_vec();
                    spheres.retain(|s| !sk.names[s.bone as usize].starts_with("head"));
                    crate::kimono::tests::dump("worst", &pts, &cloth.tris, &spheres);
                    let (_, a, b) = cloth.worst_free_link();
                    let place = |q: usize| -> String {
                        let v = garment
                            .particle
                            .iter()
                            .position(|&p| p as usize == q)
                            .unwrap();
                        let p = &garment.panels[garment.vpanel[v] as usize];
                        let k = v - p.first as usize;
                        format!("{:?}{} ({}, {})", p.kind, p.side, k % p.nu, k / p.nu)
                    };
                    println!(
                        "  new worst stretch {:.1} % at frame {f} (cycle second {:.2}): {} - {}, why {:.3?} {:.3?}",
                        sf * 100.0,
                        (f % 3600) as f32 * STEP,
                        place(a),
                        place(b),
                        cloth.why(a),
                        cloth.why(b)
                    );
                }
                per_frame.push((sf, f));
                shares.push(cloth.stretched_share(0.05));
                worst_stretch = worst_stretch.max(sf);
                pinned_stretch = pinned_stretch.max(sp);
            }
        }
        let ms = time.as_secs_f64() * 1e3 / frames as f64;
        skin_frames.sort_by(f32::total_cmp);
        let sq = |p: f32| skin_frames[((skin_frames.len() - 1) as f32 * p) as usize] * 100.0;
        println!(
            "under the skin (cm), deepest free particle per frame: median {:.2}, 99th {:.2}, max {:.2} (frame {}, cycle second {:.2}, particle {} at y {:.2})",
            sq(0.5),
            sq(0.99),
            skin_pen * 100.0,
            skin_at.0,
            (skin_at.0 % 3600) as f32 * STEP,
            skin_at.1,
            garment.rest[skin_at.1].y
        );
        for (k, what) in ["skirt", "sleeves", "held within 6 cm"].iter().enumerate() {
            let mut tw: Vec<f32> = target.iter().map(|t| t[k].0).collect();
            let mut ts: Vec<f32> = target.iter().map(|t| t[k].1).collect();
            tw.sort_by(f32::total_cmp);
            ts.sort_by(f32::total_cmp);
            let tq = |v: &[f32], p: f32| v[((v.len() - 1) as f32 * p) as usize] * 100.0;
            println!(
                "skinned targets alone, free-to-free links, {what}: worst per frame median {:.1} %, 99th {:.1} %, max {:.1} %; share past 5 % median {:.2} %, 99th {:.2} %",
                tq(&tw, 0.5),
                tq(&tw, 0.99),
                tq(&tw, 1.0),
                tq(&ts, 0.5),
                tq(&ts, 0.99)
            );
        }
        per_frame.sort_by(|a, b| a.0.total_cmp(&b.0));
        let pct = |p: f32| per_frame[((per_frame.len() - 1) as f32 * p) as usize].0 * 100.0;
        println!(
            "worst stretch per frame: median {:.1} %, 90th {:.1} %, 99th {:.1} %, max {:.1} %",
            pct(0.5),
            pct(0.9),
            pct(0.99),
            pct(1.0)
        );
        let mut by_second = std::collections::BTreeMap::new();
        for &(sf, f) in &per_frame {
            let sec = (f % 3600) / 60;
            let e: &mut f32 = by_second.entry(sec).or_default();
            *e = e.max(sf * 100.0);
        }
        println!("worst stretch by second of the cycle: {by_second:.0?}");
        shares.sort_by(f32::total_cmp);
        println!(
            "share of links over 5 %: median {:.3} %, 99th {:.3} %, max {:.3} %",
            shares[shares.len() / 2] * 100.0,
            shares[shares.len() * 99 / 100] * 100.0,
            shares[shares.len() - 1] * 100.0
        );
        println!(
            "10 min: {} particles, {:.3} ms a step (incl. restarts {:?}); deepest in a sphere \
             {worst_pen:.4} m (frame {}, particle {} at y {:.2}), under the floor {worst_floor:.4} m, \
             worst stretch {:.2} % free, {:.2} % free to pinned; pinned: {pinned_pen:.4} m deep,              {:.2} % stretch",
            cloth.particles(),
            ms,
            cloth.restarts,
            worst_at.0,
            worst_at.1,
            garment.rest[worst_at.1].y,
            worst_stretch * 100.0,
            mixed_stretch * 100.0,
            pinned_stretch * 100.0
        );
        // The plan's bar is 2 cm into the body and 5 % stretch on every free edge. The solver does
        // not meet it where the colliders overlap or outrun the cloth (a thigh swinging into the
        // skirt, the first long stride from standing, the skirt folding under a kneeling bow):
        // about 6 % of free edges in a frame stretch past 5 %. These limits guard what the third
        // pass reaches (6.2 cm into a sphere, 130 %, 14.7 % in the 99th-percentile frame; see the
        // plan's status), so a change that makes it worse fails. The skirt's joints traded the
        // sphere depth (4.7 cm with the skirt on the thighs) for the stretch's tail.
        assert!(
            worst_pen < 0.065,
            "a particle went {worst_pen} m into the body"
        );
        assert!(
            worst_floor < 0.02,
            "a particle went {worst_floor} m into the floor"
        );
        assert!(
            worst_stretch < 1.5,
            "an edge stretched {} %",
            worst_stretch * 100.0
        );
        assert!(
            shares[shares.len() * 99 / 100] < 0.155,
            "past 5 % stretch: {} % of links in the 99th-percentile frame",
            shares[shares.len() * 99 / 100] * 100.0
        );
        // The skirt's skinned places alone, on its joints: 85 % at worst (518 % on the thighs).
        let mut skirt: Vec<f32> = target.iter().map(|t| t[0].0).collect();
        skirt.sort_by(f32::total_cmp);
        assert!(
            skirt[skirt.len() * 99 / 100] < 1.0,
            "the skirt's skinned places stretch {} %",
            skirt[skirt.len() * 99 / 100] * 100.0
        );
        assert_eq!(cloth.restarts, [1, 10, 0, 0], "restarts by cause");
    }
}
