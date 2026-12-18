//! A falling body (phase 8, the duel): an XPBD ragdoll on a chain of the skeleton's joints, with
//! no physics crate, after the cloth's solver (`cloth.rs`).
//!
//! When a body falls, the joints that carry it (the pelvis, the top of the spine, the neck, the
//! head and the eyes, each shoulder, elbow, wrist, hip, knee, ankle and ball of the foot, a point
//! at the end of each hand and one at each thumb) become particles at their places in the last
//! pose, with masses that put most of the weight in the trunk. Distance constraints hold every
//! bone's length; the lower trunk (pelvis, hips, top of the spine) and the upper trunk (top of
//! the spine, neck, shoulders) are rigid clusters joined by softer links that let the spine bend,
//! the head is held by soft links to the shoulders, and the wrists and ankles are stiff but not
//! rigid. The knees bend only forward and the legs keep clear of each other. Each frame runs 16
//! substeps of one iteration each (small steps, Macklin et al. 2019) with gravity, the ground
//! under every particle at the particle's radius, and friction on the ground.
//!
//! The skeleton is rebuilt from the particles each frame: every carried bone turns by the
//! rotation that takes its first frame's direction and side vector to the present ones, and the
//! joints that no particle carries (the spine's middle, the clavicles, the fingers, the toes)
//! follow their parent rigidly. The pose that comes out is an ordinary [`Pose`], so the skin, the
//! cloth's colliders, the blood's run down the body and the sword in the hand all follow it.

use bevy::prelude::*;

use crate::body::{Pose, Skeleton, Xf, frame};

/// Substeps a frame.
const SUBSTEPS: usize = 16;
/// Ground friction: the share of a sliding contact's slide undone each substep.
const FRICTION: f32 = 0.6;
/// Velocity kept each substep (air and the body's own losses).
const DAMP: f32 = 0.998;
/// The knee stays this far forward of the line from the hip to the ankle, m.
const KNEE_FORWARD: f32 = 0.02;
/// Knees and ankles keep at least this far apart, m.
const KNEES_APART: f32 = 0.14;
const ANKLES_APART: f32 = 0.12;

/// A distance constraint: two particles, the rest length, and the compliance (m/N; 0 is rigid).
#[derive(Clone, Copy, Debug)]
struct Link {
    a: u16,
    b: u16,
    rest: f32,
    compliance: f32,
}

/// A bone the particles turn: its joint, the particles its direction runs between, the
/// particles its side vector runs between, and the particle at the joint, if any.
#[derive(Clone, Copy, Debug)]
struct Carried {
    joint: usize,
    dir: (usize, usize),
    side: (usize, usize),
    at: Option<usize>,
}

/// The particles, by part.
mod p {
    pub const PELVIS: usize = 0;
    pub const SPINE: usize = 1;
    pub const NECK: usize = 2;
    pub const HEAD: usize = 3;
    pub const TOP: usize = 4;
    pub const HIP: [usize; 2] = [5, 6];
    pub const SHOULDER: [usize; 2] = [7, 8];
    pub const ELBOW: [usize; 2] = [9, 10];
    pub const WRIST: [usize; 2] = [11, 12];
    pub const HAND: [usize; 2] = [13, 14];
    pub const KNEE: [usize; 2] = [15, 16];
    pub const ANKLE: [usize; 2] = [17, 18];
    pub const TOES: [usize; 2] = [19, 20];
    pub const THUMB: [usize; 2] = [21, 22];
    pub const N: usize = 23;
}

/// A body falling: particles, constraints, and the first pose the skeleton is rebuilt from.
#[derive(Clone, Debug)]
pub struct Ragdoll {
    pub x: Vec<Vec3>,
    v: Vec<Vec3>,
    w: Vec<f32>,
    r: Vec<f32>,
    links: Vec<Link>,
    carried: Vec<Carried>,
    /// Each joint's world transform at the fall's start.
    start: Vec<Xf>,
    /// Each carried bone's direction and side at the start, and its last turn.
    frames0: Vec<Quat>,
    last: Vec<Quat>,
    /// Joints in an order where each parent comes before its children.
    order: Vec<usize>,
    world: Xf,
    /// Seconds since the fall began.
    pub clock: f32,
}

impl Ragdoll {
    /// A ragdoll from `pose`, every particle moving at `push` (m/s) plus, on the upper trunk
    /// and the head, `lean` more: the blow that topples it.
    pub fn new(sk: &Skeleton, pose: &Pose, push: Vec3, lean: Vec3) -> Self {
        let b = &sk.b;
        let world: Vec<Xf> = pose.model.iter().map(|m| pose.world.mul(m)).collect();
        let at = |j: usize| world[j].p;
        let mut x = vec![Vec3::ZERO; p::N];
        x[p::PELVIS] = at(b.pelvis);
        x[p::SPINE] = at(b.spine_upper);
        x[p::NECK] = at(b.neck);
        x[p::HEAD] = at(b.head);
        x[p::TOP] = world[b.head].point(sk.eyes);
        for s in 0..2 {
            x[p::HIP[s]] = at(b.thigh[s]);
            x[p::SHOULDER[s]] = at(b.upperarm[s]);
            x[p::ELBOW[s]] = at(b.forearm[s]);
            x[p::WRIST[s]] = at(b.hand[s]);
            let hq = world[b.hand[s]].q * sk.model[b.hand[s]].q.inverse();
            x[p::HAND[s]] = at(b.hand[s]) + hq * sk.hand_dir[s] * 0.09;
            x[p::THUMB[s]] = at(b.hand[s]) + hq * sk.hand_thumb[s].normalize_or(Vec3::Z) * 0.05;
            x[p::KNEE[s]] = at(b.shin[s]);
            x[p::ANKLE[s]] = at(b.foot[s]);
            x[p::TOES[s]] = at(b.toes[s]);
        }
        let mut w = vec![0.0; p::N];
        let mut r = vec![0.0; p::N];
        let mut set = |i: usize, kg: f32, radius: f32| {
            w[i] = 1.0 / kg;
            r[i] = radius;
        };
        set(p::PELVIS, 12.0, 0.11);
        set(p::SPINE, 12.0, 0.11);
        set(p::NECK, 3.0, 0.06);
        set(p::HEAD, 3.0, 0.09);
        set(p::TOP, 1.5, 0.09);
        for s in 0..2 {
            set(p::HIP[s], 6.0, 0.08);
            set(p::SHOULDER[s], 4.0, 0.06);
            set(p::ELBOW[s], 2.0, 0.045);
            set(p::WRIST[s], 1.0, 0.035);
            set(p::HAND[s], 0.4, 0.03);
            set(p::THUMB[s], 0.2, 0.02);
            set(p::KNEE[s], 4.0, 0.055);
            set(p::ANKLE[s], 2.0, 0.045);
            set(p::TOES[s], 0.6, 0.035);
        }
        let mut links = Vec::new();
        let mut link = |a: usize, bb: usize, compliance: f32| {
            links.push(Link {
                a: a as u16,
                b: bb as u16,
                rest: x[a].distance(x[bb]),
                compliance,
            });
        };
        let cluster = |ids: &[usize], link: &mut dyn FnMut(usize, usize, f32)| {
            for i in 0..ids.len() {
                for j in i + 1..ids.len() {
                    link(ids[i], ids[j], 0.0);
                }
            }
        };
        cluster(&[p::PELVIS, p::SPINE, p::HIP[0], p::HIP[1]], &mut link);
        cluster(&[p::SPINE, p::NECK, p::SHOULDER[0], p::SHOULDER[1]], &mut link);
        cluster(&[p::NECK, p::HEAD, p::TOP], &mut link);
        // The spine bends between the clusters; the neck holds the head, softly.
        for (a, bb) in [
            (p::PELVIS, p::NECK),
            (p::HIP[0], p::SHOULDER[0]),
            (p::HIP[1], p::SHOULDER[1]),
            (p::HIP[0], p::SHOULDER[1]),
            (p::HIP[1], p::SHOULDER[0]),
        ] {
            link(a, bb, 2e-5);
        }
        for (a, bb) in [
            (p::HEAD, p::SHOULDER[0]),
            (p::HEAD, p::SHOULDER[1]),
            (p::TOP, p::SPINE),
        ] {
            link(a, bb, 1e-5);
        }
        for s in 0..2 {
            link(p::SHOULDER[s], p::ELBOW[s], 0.0);
            link(p::ELBOW[s], p::WRIST[s], 0.0);
            link(p::WRIST[s], p::HAND[s], 0.0);
            link(p::WRIST[s], p::THUMB[s], 0.0);
            link(p::HAND[s], p::THUMB[s], 0.0);
            link(p::ELBOW[s], p::HAND[s], 5e-5);
            link(p::ELBOW[s], p::THUMB[s], 5e-5);
            link(p::HIP[s], p::KNEE[s], 0.0);
            link(p::KNEE[s], p::ANKLE[s], 0.0);
            link(p::ANKLE[s], p::TOES[s], 0.0);
            link(p::KNEE[s], p::TOES[s], 5e-5);
        }

        let mut carried = Vec::new();
        let trunk_low = ((p::PELVIS, p::SPINE), (p::HIP[1], p::HIP[0]));
        let trunk_up = ((p::SPINE, p::NECK), (p::SHOULDER[1], p::SHOULDER[0]));
        for (joint, (dir, side), at) in [
            (b.pelvis, trunk_low, Some(p::PELVIS)),
            (b.spine, trunk_low, None),
            (b.spine_upper, trunk_up, Some(p::SPINE)),
            (b.chest, trunk_up, None),
            (b.clavicle[0], trunk_up, None),
            (b.clavicle[1], trunk_up, None),
            (b.neck, ((p::NECK, p::HEAD), trunk_up.1), Some(p::NECK)),
            (b.head, ((p::HEAD, p::TOP), trunk_up.1), Some(p::HEAD)),
        ] {
            carried.push(Carried {
                joint,
                dir,
                side,
                at,
            });
        }
        for s in 0..2 {
            let thumb = (p::WRIST[s], p::THUMB[s]);
            let foot = (p::ANKLE[s], p::TOES[s]);
            for (joint, dir, side, at) in [
                (b.upperarm[s], (p::SHOULDER[s], p::ELBOW[s]), thumb, p::SHOULDER[s]),
                (b.forearm[s], (p::ELBOW[s], p::WRIST[s]), thumb, p::ELBOW[s]),
                (b.hand[s], (p::WRIST[s], p::HAND[s]), thumb, p::WRIST[s]),
                (b.thigh[s], (p::HIP[s], p::KNEE[s]), foot, p::HIP[s]),
                (b.shin[s], (p::KNEE[s], p::ANKLE[s]), foot, p::KNEE[s]),
                (b.foot[s], foot, (p::ANKLE[s], p::KNEE[s]), p::ANKLE[s]),
            ] {
                carried.push(Carried {
                    joint,
                    dir,
                    side,
                    at: Some(at),
                });
            }
        }
        let frames0: Vec<Quat> = carried
            .iter()
            .map(|c| frame(x[c.dir.1] - x[c.dir.0], x[c.side.1] - x[c.side.0]))
            .collect();
        let mut depth = vec![0usize; sk.joints()];
        for (i, d) in depth.iter_mut().enumerate() {
            let mut j = i;
            while let Some(pp) = sk.parent[j] {
                *d += 1;
                j = pp;
            }
        }
        let mut order: Vec<usize> = (0..sk.joints()).collect();
        order.sort_by_key(|&i| depth[i]);
        let mut v = vec![push; p::N];
        for i in [p::SPINE, p::NECK, p::HEAD, p::TOP, p::SHOULDER[0], p::SHOULDER[1]] {
            v[i] += lean;
        }
        Self {
            last: vec![Quat::IDENTITY; carried.len()],
            x,
            v,
            w,
            r,
            links,
            carried,
            start: world,
            frames0,
            order,
            world: pose.world,
            clock: 0.0,
        }
    }

    /// The trunk's forward direction (model +Z), from the hips and the spine.
    fn forward(&self) -> Vec3 {
        let left = self.x[p::HIP[0]] - self.x[p::HIP[1]];
        let up = self.x[p::SPINE] - self.x[p::PELVIS];
        left.cross(up).normalize_or(Vec3::Z)
    }

    /// One frame of `dt` seconds over `ground`; returns the pose.
    pub fn step(&mut self, sk: &Skeleton, ground: &dyn Fn(Vec2) -> f32, dt: f32) -> Pose {
        let h = dt / SUBSTEPS as f32;
        self.clock += dt;
        for _ in 0..SUBSTEPS {
            let prev = self.x.clone();
            for i in 0..p::N {
                self.v[i].y -= 9.81 * h;
                self.x[i] += self.v[i] * h;
            }
            for l in &self.links {
                let (a, b) = (l.a as usize, l.b as usize);
                let d = self.x[b] - self.x[a];
                let len = d.length();
                if len < 1e-7 {
                    continue;
                }
                let n = d / len;
                let c = len - l.rest;
                let wsum = self.w[a] + self.w[b] + l.compliance / (h * h);
                let k = c / wsum;
                self.x[a] += n * (k * self.w[a]);
                self.x[b] -= n * (k * self.w[b]);
            }
            // Knees bend forward only.
            let fwd = self.forward();
            for s in 0..2 {
                let (hip, knee, ankle) = (p::HIP[s], p::KNEE[s], p::ANKLE[s]);
                let mid = (self.x[hip] + self.x[ankle]) * 0.5;
                let d = (self.x[knee] - mid).dot(fwd);
                if d < KNEE_FORWARD {
                    let wsum = self.w[knee] + 0.25 * (self.w[hip] + self.w[ankle]);
                    let k = (KNEE_FORWARD - d) / wsum;
                    self.x[knee] += fwd * (k * self.w[knee]);
                    self.x[hip] -= fwd * (k * 0.5 * self.w[hip]);
                    self.x[ankle] -= fwd * (k * 0.5 * self.w[ankle]);
                }
            }
            // The legs keep clear of each other.
            for (pair, gap) in [(p::KNEE, KNEES_APART), (p::ANKLE, ANKLES_APART)] {
                let d = self.x[pair[1]] - self.x[pair[0]];
                let len = d.length();
                if len < gap && len > 1e-6 {
                    let n = d / len;
                    let k = (gap - len) / (self.w[pair[0]] + self.w[pair[1]]);
                    self.x[pair[0]] -= n * (k * self.w[pair[0]]);
                    self.x[pair[1]] += n * (k * self.w[pair[1]]);
                }
            }
            // The ground, with friction.
            for ((x, r), p0) in self.x.iter_mut().zip(&self.r).zip(&prev) {
                let g = ground(x.xz()) + r;
                if x.y < g {
                    x.y = g;
                    let slide = (*x - *p0).with_y(0.0);
                    *x -= slide * FRICTION;
                }
            }
            for ((v, x), p0) in self.v.iter_mut().zip(&self.x).zip(&prev) {
                *v = (*x - *p0) / h * DAMP;
            }
        }
        self.pose(sk)
    }

    /// The skeleton from the particles.
    fn pose(&mut self, sk: &Skeleton) -> Pose {
        let n = sk.joints();
        // Each joint's turn from the start, and its world transform.
        let mut turn = vec![Quat::IDENTITY; n];
        let mut carried_turn: Vec<Option<(Quat, Option<usize>)>> = vec![None; n];
        for (k, c) in self.carried.iter().enumerate() {
            let dir = self.x[c.dir.1] - self.x[c.dir.0];
            let side = self.x[c.side.1] - self.x[c.side.0];
            let flat = side - dir.normalize_or(Vec3::Y) * side.dot(dir.normalize_or(Vec3::Y));
            let q = if flat.length_squared() < 1e-8 || dir.length_squared() < 1e-8 {
                self.last[k]
            } else {
                (frame(dir, side) * self.frames0[k].inverse()).normalize()
            };
            self.last[k] = q;
            carried_turn[c.joint] = Some((q, c.at));
        }
        let mut wp = vec![Vec3::ZERO; n];
        let mut wq = vec![Quat::IDENTITY; n];
        for &i in &self.order {
            let s0 = self.start[i];
            match (carried_turn[i], sk.parent[i]) {
                (Some((q, at)), parent) => {
                    turn[i] = q;
                    wq[i] = (q * s0.q).normalize();
                    wp[i] = match (at, parent) {
                        (Some(a), _) => self.x[a],
                        (None, Some(pp)) => wp[pp] + turn[pp] * (s0.p - self.start[pp].p),
                        (None, None) => s0.p,
                    };
                }
                (None, Some(pp)) => {
                    turn[i] = turn[pp];
                    wq[i] = (turn[pp] * s0.q).normalize();
                    wp[i] = wp[pp] + turn[pp] * (s0.p - self.start[pp].p);
                }
                (None, None) => {
                    wq[i] = s0.q;
                    wp[i] = s0.p;
                }
            }
        }
        let inv = self.world.inverse();
        let model = (0..n)
            .map(|i| inv.mul(&Xf { p: wp[i], q: wq[i] }))
            .collect();
        Pose {
            model,
            world: self.world,
            bow_eye: Vec3::ZERO,
            bow_turn: Quat::IDENTITY,
            planted: [false; 2],
        }
    }

    /// The lowest particle's clearance over the ground (m; its radius at rest on it).
    #[cfg(test)]
    pub fn lowest(&self, ground: &dyn Fn(Vec2) -> f32) -> f32 {
        (0..p::N)
            .map(|i| self.x[i].y - ground(self.x[i].xz()) - self.r[i])
            .fold(f32::MAX, f32::min)
    }

    /// The fastest particle, m/s.
    #[cfg(test)]
    pub fn fastest(&self) -> f32 {
        self.v.iter().map(|v| v.length()).fold(0.0, f32::max)
    }
}

/// A body that has fallen: the blow that felled it, and its ragdoll once it starts. `body.rs`
/// poses a body that carries one from the ragdoll instead of its own solver.
#[derive(Component, Clone, Debug)]
pub struct Fall {
    pub push: Vec3,
    pub lean: Vec3,
    pub doll: Option<Ragdoll>,
}

impl Fall {
    pub fn new(push: Vec3, lean: Vec3) -> Self {
        Self {
            push,
            lean,
            doll: None,
        }
    }

    /// This frame's pose: the ragdoll's, started from `last` the first time.
    pub fn pose(
        &mut self,
        sk: &Skeleton,
        last: &Pose,
        ground: &dyn Fn(Vec2) -> f32,
        dt: f32,
    ) -> Pose {
        let (push, lean) = (self.push, self.lean);
        self.doll
            .get_or_insert_with(|| Ragdoll::new(sk, last, push, lean))
            .step(sk, ground, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{BodyDrive, BodyState, spheres, sphere_layout};
    use std::sync::Arc;

    fn skeleton() -> Arc<Skeleton> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(crate::guest::GUEST_GLB);
        Arc::new(Skeleton::load(&path).expect("guest.glb"))
    }

    #[test]
    fn a_ragdoll_falls_and_stays_finite_and_above_ground() {
        let sk = skeleton();
        let layout = sphere_layout(&sk);
        let ground = |p: Vec2| 0.02 * (p.x * 3.0).sin();
        let mut st = BodyState::default();
        let d = BodyDrive {
            root: Vec3::new(0.0, ground(Vec2::ZERO), 0.0),
            ..default()
        };
        let mut pose = st.solve(&sk, &d, &ground, 1.0 / 60.0);
        for _ in 0..30 {
            pose = st.solve(&sk, &d, &ground, 1.0 / 60.0);
        }
        let head0 = pose.world.point(pose.model[sk.b.head].p).y;
        // Pushed back and turned, as a deep cut from the front fells it.
        let mut fall = Fall::new(Vec3::new(0.0, 0.0, -0.3), Vec3::new(0.3, 0.0, -1.2));
        let mut min_clear = f32::MAX;
        let mut last = pose.clone();
        for f in 0..600 {
            let p = fall.pose(&sk, &last, &ground, 1.0 / 60.0);
            assert!(p.model.iter().all(|m| m.p.is_finite() && m.q.is_finite()), "frame {f}");
            let doll = fall.doll.as_ref().unwrap();
            min_clear = min_clear.min(doll.lowest(&ground));
            // Every sphere of the body stays above the ground (within its radius's sag).
            let sph = spheres(&sk, &layout, &p);
            for s in &sph {
                assert!(
                    s.center.y > ground(s.center.xz()) - 0.02,
                    "frame {f}: a sphere on {} sinks to {:.3}",
                    sk.names[s.bone as usize],
                    s.center.y - ground(s.center.xz())
                );
            }
            last = p;
        }
        let doll = fall.doll.as_ref().unwrap();
        let head = last.world.point(last.model[sk.b.head].p).y;
        println!(
            "ragdoll: head from {head0:.2} m to {head:.2} m, lowest particle {min_clear:+.4} m, \
             fastest at 10 s {:.4} m/s",
            doll.fastest()
        );
        assert!(min_clear > -0.005, "a particle sank {min_clear} m");
        assert!(head < 0.35, "the head is still {head} m up: the body did not fall");
        assert!(doll.fastest() < 0.05, "still moving at {} m/s after 10 s", doll.fastest());
        // Bones keep their lengths.
        for l in &doll.links {
            if l.compliance == 0.0 {
                let len = doll.x[l.a as usize].distance(doll.x[l.b as usize]);
                assert!((len - l.rest).abs() < 0.01, "a bone of {} m is {len} m", l.rest);
            }
        }
    }
}
