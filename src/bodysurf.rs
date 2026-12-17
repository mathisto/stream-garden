//! The body's skin as one surface for the kimono to collide with (phase 2, third pass).
//!
//! The second pass collided the robe with 51 spheres and capsules along the bones. Where they
//! overlap (a thigh on a calf in seiza, an arm on the chest) cloth caught between them cannot be
//! outside all of them, and where they leave gaps or stand proud of the mesh the skin pokes
//! through or the cloth floats. Here the cloth sees the skin itself: the body mesh of `body.glb`,
//! skinned each step exactly as the renderer skins it (linear blend, four weights a vertex).
//!
//! The query is a nearest-vertex lookup in the bind pose. A grid of 1 cm cells over the mesh's
//! bind-pose bounds holds, for each cell, the mesh vertex nearest its center (seeded round each
//! vertex, then two sweeps that pass each cell's nearest vertex on to its neighbors, the
//! vector-propagation form of a distance transform). At run time a point is taken into a nearby
//! bone's bind space, the grid names the vertex nearest it there, and if that bone moves the
//! vertex (its weight at least `MIN_WEIGHT`) the vertex as skinned this step is the point's
//! nearest piece of skin. The skin's signed distance there is the distance along the vertex's
//! normal (Hoppe and others' tangent-plane distance, 1992), and the cloth is pushed out along it.
//! At a joint each of the two or three bones near the point names its own vertex, so the bent
//! knee or elbow is the union of its parts, as the rendered skin is.

use std::sync::{Arc, Mutex};

use bevy::math::{Affine3A, Vec3A};
use bevy::prelude::*;

use crate::body::Skeleton;

/// The grid's cell in the bind pose, m.
const CELL: f32 = 0.01;
/// Room round the mesh's bind-pose bounds, m.
const MARGIN: f32 = 0.08;
/// How many cells round each vertex it seeds before the sweeps.
const SEED: i32 = 3;
/// A bone moves a vertex, for the lookup, at this weight or more.
pub const MIN_WEIGHT: f32 = 0.1;
/// How far from a point, across the vertex's normal, a vertex's tangent plane still stands for
/// the skin, m: farther than this the plane is another part of the body.
pub const LATERAL: f32 = 0.03;

/// The body's skin, in the bind pose, with the grid that finds its nearest vertex.
pub struct Surface {
    pub pos: Vec<Vec3A>,
    pub nrm: Vec<Vec3A>,
    /// Up to four skeleton slots and weights a vertex.
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    /// Per skeleton slot: the inverse of the bind pose (the skeleton's rest, which the mesh is
    /// bound in).
    pub unbind: Vec<Affine3A>,
    /// Per skeleton slot, a sphere round the vertices it moves (`MIN_WEIGHT` or more) in the bind
    /// pose, center and radius; radius 0 for a slot that moves none (and for the fingers, which
    /// the hand's sphere covers).
    pub bound: Vec<(Vec3A, f32)>,
    /// The welded triangles (for the tests' dumps).
    #[cfg_attr(not(test), allow(dead_code))]
    pub tris: Vec<[u32; 3]>,
    /// Each vertex's neighbors over the mesh (`adj[adj_off[v]..adj_off[v + 1]]`).
    adj_off: Vec<u32>,
    adj: Vec<u32>,
    origin: Vec3A,
    dims: [usize; 3],
    near: Vec<u32>,
}

impl Surface {
    /// Reads the skin primitive of `body.glb` and builds the grid.
    pub fn load(sk: &Skeleton, path: &std::path::Path) -> Result<Self, String> {
        let doc = gltf::Gltf::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let buffers = gltf::import_buffers(&doc.document, path.parent(), doc.blob.clone())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let skin = doc.skins().next().ok_or("no skin")?;
        let slot: Vec<Option<u16>> = skin
            .joints()
            .map(|j| {
                sk.names
                    .iter()
                    .position(|n| Some(n.as_str()) == j.name())
                    .map(|s| s as u16)
            })
            .collect();
        let node = doc
            .nodes()
            .find(|n| n.name() == Some("body"))
            .ok_or("no body node")?;
        let mesh = node.mesh().ok_or("the body node has no mesh")?;
        let prim = mesh
            .primitives()
            .find(|p| p.material().name() == Some("skin"))
            .ok_or("no skin primitive")?;
        let read = prim.reader(|b| buffers.get(b.index()).map(|d| &d[..]));
        let raw_pos: Vec<Vec3A> = read
            .read_positions()
            .ok_or("no positions")?
            .map(|p| Vec3A::from(Vec3::from(p)))
            .collect();
        let raw_nrm: Vec<Vec3A> = read
            .read_normals()
            .ok_or("no normals")?
            .map(|n| Vec3A::from(Vec3::from(n)))
            .collect();
        let idx: Vec<u32> = read
            .read_indices()
            .ok_or("no indices")?
            .into_u32()
            .collect();
        // Weld the vertices the UV seams split, so the mesh is one surface.
        let mut weld: std::collections::HashMap<[u32; 3], u32> = Default::default();
        let mut of = Vec::with_capacity(raw_pos.len());
        let (mut pos, mut nrm, mut first) = (Vec::new(), Vec::new(), Vec::new());
        for (v, p) in raw_pos.iter().enumerate() {
            let key = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
            let id = *weld.entry(key).or_insert_with(|| {
                pos.push(*p);
                nrm.push(Vec3A::ZERO);
                first.push(v);
                (pos.len() - 1) as u32
            });
            nrm[id as usize] += raw_nrm[v];
            of.push(id);
        }
        let nrm: Vec<Vec3A> = nrm.iter().map(|n| n.normalize_or(Vec3A::Y)).collect();
        let tris: Vec<[u32; 3]> = idx
            .chunks(3)
            .map(|t| [of[t[0] as usize], of[t[1] as usize], of[t[2] as usize]])
            .collect();
        let mut ring: Vec<Vec<u32>> = vec![Vec::new(); pos.len()];
        for t in idx.chunks(3) {
            for e in 0..3 {
                let (a, b) = (of[t[e] as usize], of[t[(e + 1) % 3] as usize]);
                if a != b && !ring[a as usize].contains(&b) {
                    ring[a as usize].push(b);
                    ring[b as usize].push(a);
                }
            }
        }
        let mut adj_off = vec![0u32];
        let mut adj = Vec::new();
        for r in &ring {
            adj.extend_from_slice(r);
            adj_off.push(adj.len() as u32);
        }
        let gj: Vec<[u16; 4]> = read.read_joints(0).ok_or("no joints")?.into_u16().collect();
        let gw: Vec<[f32; 4]> = read
            .read_weights(0)
            .ok_or("no weights")?
            .into_f32()
            .collect();
        let mut joints = Vec::with_capacity(pos.len());
        let mut weights = Vec::with_capacity(pos.len());
        for &v in &first {
            let (j, w) = (&gj[v], &gw[v]);
            let mut sj = [0u16; 4];
            let mut sw = [0.0f32; 4];
            for k in 0..4 {
                if let Some(Some(s)) = slot.get(j[k] as usize) {
                    sj[k] = *s;
                    sw[k] = w[k];
                }
            }
            let total: f32 = sw.iter().sum();
            sw.iter_mut().for_each(|x| *x /= total.max(1e-6));
            joints.push(sj);
            weights.push(sw);
        }
        let unbind = sk
            .model
            .iter()
            .map(|x| Affine3A::from_rotation_translation(x.q, x.p).inverse())
            .collect();
        let fingers = ["index_", "middle_", "ring_", "pinky_", "thumb_"];
        let mut bound = vec![(Vec3A::ZERO, 0.0f32); sk.joints()];
        for (slot, b) in bound.iter_mut().enumerate() {
            if fingers.iter().any(|f| sk.names[slot].starts_with(f)) {
                continue;
            }
            let moved: Vec<Vec3A> = (0..pos.len())
                .filter(|&v| {
                    (0..4).any(|k| joints[v][k] as usize == slot && weights[v][k] >= MIN_WEIGHT)
                })
                .map(|v| pos[v])
                .collect();
            if moved.is_empty() {
                continue;
            }
            let lo = moved.iter().fold(Vec3A::splat(f32::MAX), |a, &p| a.min(p));
            let hi = moved.iter().fold(Vec3A::splat(f32::MIN), |a, &p| a.max(p));
            let c = (lo + hi) * 0.5;
            let r = moved.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
            *b = (c, r);
        }
        let mut s = Self {
            tris,
            bound,
            pos,
            nrm,
            joints,
            weights,
            unbind,
            adj_off,
            adj,
            origin: Vec3A::ZERO,
            dims: [0; 3],
            near: Vec::new(),
        };
        s.build_grid();
        Ok(s)
    }

    fn build_grid(&mut self) {
        let lo = self.pos.iter().fold(Vec3A::splat(f32::MAX), |a, &p| a.min(p)) - MARGIN;
        let hi = self.pos.iter().fold(Vec3A::splat(f32::MIN), |a, &p| a.max(p)) + MARGIN;
        let n = ((hi - lo) / CELL).ceil();
        let dims = [n.x as usize + 1, n.y as usize + 1, n.z as usize + 1];
        let total = dims[0] * dims[1] * dims[2];
        let mut near = vec![u32::MAX; total];
        let mut d2 = vec![f32::INFINITY; total];
        let at = |i: usize, j: usize, k: usize| lo + Vec3A::new(i as f32, j as f32, k as f32) * CELL;
        let idx = |i: usize, j: usize, k: usize| (k * dims[1] + j) * dims[0] + i;
        // Seed round each vertex.
        for (v, &p) in self.pos.iter().enumerate() {
            let c = ((p - lo) / CELL).round();
            let (ci, cj, ck) = (c.x as i32, c.y as i32, c.z as i32);
            for dk in -SEED..=SEED {
                for dj in -SEED..=SEED {
                    for di in -SEED..=SEED {
                        let (i, j, k) = (ci + di, cj + dj, ck + dk);
                        if i < 0
                            || j < 0
                            || k < 0
                            || i as usize >= dims[0]
                            || j as usize >= dims[1]
                            || k as usize >= dims[2]
                        {
                            continue;
                        }
                        let (i, j, k) = (i as usize, j as usize, k as usize);
                        let e = at(i, j, k).distance_squared(p);
                        let c = idx(i, j, k);
                        if e < d2[c] {
                            d2[c] = e;
                            near[c] = v as u32;
                        }
                    }
                }
            }
        }
        // Two sweeps, forward and back, each cell taking its swept neighbors' nearest vertex
        // when that is nearer.
        let mut half: Vec<(i32, i32, i32)> = Vec::new();
        for dk in -1..=1 {
            for dj in -1..=1 {
                for di in -1..=1 {
                    if dk < 0 || (dk == 0 && (dj < 0 || (dj == 0 && di < 0))) {
                        half.push((di, dj, dk));
                    }
                }
            }
        }
        for pass in 0..2 {
            let sign = if pass == 0 { 1 } else { -1 };
            for kk in 0..dims[2] {
                let k = if pass == 0 { kk } else { dims[2] - 1 - kk };
                for jj in 0..dims[1] {
                    let j = if pass == 0 { jj } else { dims[1] - 1 - jj };
                    for ii in 0..dims[0] {
                        let i = if pass == 0 { ii } else { dims[0] - 1 - ii };
                        let c = idx(i, j, k);
                        let here = at(i, j, k);
                        for &(di, dj, dk) in &half {
                            let (ni, nj, nk) =
                                (i as i32 + sign * di, j as i32 + sign * dj, k as i32 + sign * dk);
                            if ni < 0
                                || nj < 0
                                || nk < 0
                                || ni as usize >= dims[0]
                                || nj as usize >= dims[1]
                                || nk as usize >= dims[2]
                            {
                                continue;
                            }
                            let v = near[idx(ni as usize, nj as usize, nk as usize)];
                            if v == u32::MAX {
                                continue;
                            }
                            let e = here.distance_squared(self.pos[v as usize]);
                            if e < d2[c] {
                                d2[c] = e;
                                near[c] = v;
                            }
                        }
                    }
                }
            }
        }
        self.origin = lo;
        self.dims = dims;
        self.near = near;
    }

    /// The vertex nearest a bind-pose point, if the point is on the grid.
    #[inline(always)]
    pub fn nearest(&self, y: Vec3A) -> Option<u32> {
        let f = ((y - self.origin) * (1.0 / CELL)).round();
        if f.x < 0.0 || f.y < 0.0 || f.z < 0.0 {
            return None;
        }
        let (i, j, k) = (f.x as usize, f.y as usize, f.z as usize);
        if i >= self.dims[0] || j >= self.dims[1] || k >= self.dims[2] {
            return None;
        }
        let mut v = self.near[(k * self.dims[1] + j) * self.dims[0] + i];
        if v == u32::MAX {
            return None;
        }
        // The cell's vertex is the nearest to the cell's center; walk over the mesh to the one
        // nearest the point itself.
        let mut best = y.distance_squared(self.pos[v as usize]);
        for _ in 0..4 {
            let from = v;
            for &n in &self.adj[self.adj_off[from as usize] as usize..self.adj_off[from as usize + 1] as usize] {
                let e = y.distance_squared(self.pos[n as usize]);
                if e < best {
                    best = e;
                    v = n;
                }
            }
            if v == from {
                break;
            }
        }
        Some(v)
    }

    /// How much bone `slot` moves vertex `v`.
    #[inline(always)]
    pub fn weight(&self, v: u32, slot: u16) -> f32 {
        let (j, w) = (&self.joints[v as usize], &self.weights[v as usize]);
        let mut out = 0.0;
        for k in 0..4 {
            if j[k] == slot {
                out += w[k];
            }
        }
        out
    }

    /// The skinning matrices of a pose: each slot from the bind pose to `model` in the world.
    pub fn mats(&self, model: &[crate::body::Xf], world: crate::body::Xf) -> Vec<Affine3A> {
        let wm = Affine3A::from_rotation_translation(world.q, world.p);
        model
            .iter()
            .zip(&self.unbind)
            .map(|(m, u)| wm * Affine3A::from_rotation_translation(m.q, m.p) * *u)
            .collect()
    }

    /// Skins every vertex with `mats`, as the renderer does: positions and normals.
    pub fn skin(&self, mats: &[Affine3A], pos: &mut Vec<Vec3A>, nrm: &mut Vec<Vec3A>) {
        use rayon::prelude::*;
        pos.resize(self.pos.len(), Vec3A::ZERO);
        nrm.resize(self.pos.len(), Vec3A::Y);
        const RUN: usize = 1024;
        pos.par_chunks_mut(RUN)
            .zip(nrm.par_chunks_mut(RUN))
            .enumerate()
            .for_each(|(c, (ps, ns))| {
                for i in 0..ps.len() {
                    let v = c * RUN + i;
                    let (j, w) = (&self.joints[v], &self.weights[v]);
                    let (mut p, mut n) = (Vec3A::ZERO, Vec3A::ZERO);
                    for k in 0..4 {
                        if w[k] > 0.0 {
                            let m = &mats[j[k] as usize];
                            p += m.transform_point3a(self.pos[v]) * w[k];
                            n += m.transform_vector3a(self.nrm[v]) * w[k];
                        }
                    }
                    ps[i] = p;
                    ns[i] = n.normalize_or(Vec3A::Y);
                }
            });
    }
}

/// Loads the skin of the body in `path` once per path and shares it (the walker's kimono and
/// its drape both read it).
pub fn load_cached(sk: &Skeleton, path: &std::path::Path) -> Result<Arc<Surface>, String> {
    static CACHE: Mutex<Vec<(std::path::PathBuf, Arc<Surface>)>> = Mutex::new(Vec::new());
    let mut cache = CACHE.lock().map_err(|e| e.to_string())?;
    if let Some((_, s)) = cache.iter().find(|(p, _)| p == path) {
        return Ok(s.clone());
    }
    let s = Arc::new(Surface::load(sk, path)?);
    cache.push((path.to_path_buf(), s.clone()));
    Ok(s)
}

/// The skin skinned to one pose, with a hash of its vertices for nearest-vertex queries in the
/// world: for the drape, which is built once and has no bone to look through.
pub struct Posed {
    pub pos: Vec<Vec3A>,
    pub nrm: Vec<Vec3A>,
    cells: std::collections::HashMap<[i32; 3], Vec<u32>>,
}

/// The hash's cell, m.
const POSED_CELL: f32 = 0.03;

impl Posed {
    pub fn new(s: &Surface, mats: &[Affine3A]) -> Self {
        let (mut pos, mut nrm) = (Vec::new(), Vec::new());
        s.skin(mats, &mut pos, &mut nrm);
        let mut cells: std::collections::HashMap<[i32; 3], Vec<u32>> = Default::default();
        for (v, p) in pos.iter().enumerate() {
            let c = (*p / POSED_CELL).floor();
            cells
                .entry([c.x as i32, c.y as i32, c.z as i32])
                .or_default()
                .push(v as u32);
        }
        Self { pos, nrm, cells }
    }

    /// The vertex nearest `p` within about `reach`.
    pub fn nearest(&self, p: Vec3A, reach: f32) -> Option<u32> {
        let c = (p / POSED_CELL).floor();
        let r = (reach / POSED_CELL).ceil() as i32;
        let mut best = (f32::MAX, None);
        for dz in -r..=r {
            for dy in -r..=r {
                for dx in -r..=r {
                    let key = [c.x as i32 + dx, c.y as i32 + dy, c.z as i32 + dz];
                    for &v in self.cells.get(&key).map_or(&[][..], |v| &v[..]) {
                        let d = self.pos[v as usize].distance_squared(p);
                        if d < best.0 {
                            best = (d, Some(v));
                        }
                    }
                }
            }
        }
        best.1
    }

    /// `p` moved out along the skin's normal until it stands `margin` off the skin.
    pub fn push_out(&self, mut p: Vec3A, margin: f32) -> Vec3A {
        for _ in 0..4 {
            let Some(v) = self.nearest(p, 0.12) else {
                break;
            };
            let n = self.nrm[v as usize];
            let d = (p - self.pos[v as usize]).dot(n);
            if d >= margin - 1e-4 {
                break;
            }
            p += n * (margin - d);
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body;

    fn load() -> (Skeleton, Surface) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(body::BODY_GLB);
        let sk = Skeleton::load(&path).expect("body.glb");
        let t0 = std::time::Instant::now();
        let s = Surface::load(&sk, &path).expect("skin");
        println!(
            "surface: {} vertices, grid {:?} ({:.1} M cells), built in {:.0} ms",
            s.pos.len(),
            s.dims,
            (s.dims[0] * s.dims[1] * s.dims[2]) as f32 * 1e-6,
            t0.elapsed().as_secs_f64() * 1e3
        );
        (sk, s)
    }

    /// Near the skin the grid's vertex gives the same tangent-plane distance as the nearest
    /// vertex, to a few millimeters, in all but one point in a hundred.
    #[test]
    fn the_grid_finds_the_nearest_vertex() {
        let (_, s) = load();
        let mut seed = 7u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let (mut excess, mut plane, mut n) = (Vec::new(), Vec::new(), 0);
        for _ in 0..4000 {
            let v = (rnd() * s.pos.len() as f32) as usize % s.pos.len();
            let off = Vec3A::new(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5) * 0.06;
            let p = s.pos[v] + off;
            let Some(g) = s.nearest(p) else { continue };
            let best = (0..s.pos.len())
                .min_by(|&a, &b| s.pos[a].distance(p).total_cmp(&s.pos[b].distance(p)))
                .unwrap();
            let d = |k: usize| (p - s.pos[k]).dot(s.nrm[k]);
            excess.push(s.pos[g as usize].distance(p) - s.pos[best].distance(p));
            plane.push((d(g as usize) - d(best)).abs());
            n += 1;
        }
        excess.sort_by(f32::total_cmp);
        plane.sort_by(f32::total_cmp);
        let q = |v: &[f32], f: f32| v[((v.len() - 1) as f32 * f) as usize] * 1e3;
        println!(
            "{n} points within 3 cm: excess distance median {:.2} mm, 99th {:.2}, max {:.2}; plane distance off by median {:.2} mm, 99th {:.2}, max {:.2}",
            q(&excess, 0.5),
            q(&excess, 0.99),
            q(&excess, 1.0),
            q(&plane, 0.5),
            q(&plane, 0.99),
            q(&plane, 1.0)
        );
        // The few worst are between the fingers, where a walk over the mesh stops short.
        assert!(q(&excess, 0.99) < 4.0, "the grid's vertex is too far");
        assert!(q(&plane, 0.99) < 4.0, "the grid's plane is off");
    }

    /// In the bind pose the skinning matrices are the identity, and the skin is closed enough
    /// that a point on a bone is inside it by the tangent-plane distance.
    #[test]
    fn bones_are_inside_the_skin() {
        let (sk, s) = load();
        let mats = s.mats(&sk.model, body::Xf::default());
        let worst = mats
            .iter()
            .map(|m| (m.matrix3 - bevy::math::Mat3A::IDENTITY).abs().to_cols_array().iter().fold(0.0f32, |a, &b| a.max(b)) + m.translation.length())
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-4, "bind pose skinning is off by {worst}");
        let b = &sk.b;
        for &bone in [b.pelvis, b.spine, b.chest, b.thigh[0], b.shin[1], b.upperarm[0], b.forearm[1]].iter() {
            let p = Vec3A::from(sk.model[bone].p);
            let v = s.nearest(p).expect("on the grid");
            let d = (p - s.pos[v as usize]).dot(s.nrm[v as usize]);
            println!("{}: {:.1} cm inside", sk.names[bone], -d * 100.0);
            assert!(d < -0.02, "{} is not inside the skin: {d}", sk.names[bone]);
        }
    }

    /// How far the kimono's drape is under the skin in the dress pose, by panel (diagnostic):
    /// `cargo test --release bodysurf::tests::drape_depth -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn drape_depth() {
        let (sk, s) = load();
        let g = crate::kimono::build(&crate::kimono::KimonoSpec::walker(), &sk);
        let mats = s.mats(&g.dress, body::Xf::default());
        let (mut p, mut n) = (Vec::new(), Vec::new());
        s.skin(&mats, &mut p, &mut n);
        let mut by: std::collections::BTreeMap<String, (f32, usize, usize)> = Default::default();
        for q in 0..g.particles() {
            let x = Vec3A::from(g.rest[q]);
            let v = (0..p.len())
                .min_by(|&a, &b| p[a].distance_squared(x).total_cmp(&p[b].distance_squared(x)))
                .unwrap();
            let d = -(x - p[v]).dot(n[v]);
            let rv = g.particle.iter().position(|&k| k as usize == q).unwrap();
            let pn = &g.panels[g.vpanel[rv] as usize];
            let row = (rv - pn.first as usize) / pn.nu;
            let key = format!(
                "{:?}{} rows {:02}+ {}",
                pn.kind,
                pn.side,
                row / 4 * 4,
                if g.maxd[q] <= 0.0 { "pinned" } else { "free" }
            );
            let e = by.entry(key).or_insert((f32::MIN, 0, 0));
            e.0 = e.0.max(d);
            e.1 += (d > 0.0) as usize;
            e.2 += 1;
        }
        for (k, (d, inside, all)) in by {
            if inside > 0 {
                println!("{k}: deepest {:.1} cm, {inside} of {all} inside", d * 100.0);
            }
        }
    }
}
