//! Photo-scanned rocks (Poly Haven, CC0) and how they enter the simulation.
//!
//! Each rock is drawn from its glTF, and its triangles are also read on the CPU and pressed into
//! the bed heightfield: every grid cell takes the highest rock surface above it. The water only
//! sees heights, so a rock's top surface is what shapes the flow; overhangs and undersides do not
//! matter, which is exactly the shallow-water assumption.

use std::path::Path;

use crate::bed::{Bed, Rng, Shape};

/// One mesh in a glTF, ready to place.
pub struct RockKind {
    pub name: String,
    /// Asset path under assets/ for Bevy.
    pub gltf: String,
    pub mesh: usize,
    /// Local positions with the node's own scale applied, centered in x/z.
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// Offset that centers the mesh in x/z (added before scaling, in mesh units).
    pub center: [f32; 2],
    pub node_scale: f32,
    /// Half the largest horizontal extent, in mesh units.
    pub radius: f32,
    pub y_min: f32,
    pub y_max: f32,
}

pub struct RockLibrary {
    pub kinds: Vec<RockKind>,
}

/// glTF files to read, relative to assets/. Every mesh in each file becomes a kind.
const SOURCES: &[&str] = &[
    "vendor/rocks/rock_moss_set_01/rock_moss_set_01_1k.gltf",
    "vendor/rocks/rock_moss_set_02/rock_moss_set_02_1k.gltf",
    "vendor/rocks/boulder_01/boulder_01_1k.gltf",
    "vendor/rocks/namaqualand_boulder_02/namaqualand_boulder_02_1k.gltf",
    "vendor/rocks/namaqualand_boulder_03/namaqualand_boulder_03_1k.gltf",
    "vendor/rocks/stone_01/stone_01_1k.gltf",
    "vendor/rocks/rock_07/rock_07_1k.gltf",
    "vendor/rocks/rock_09/rock_09_1k.gltf",
];

impl RockLibrary {
    pub fn load(assets: &Path) -> Result<Self, String> {
        let mut kinds = Vec::new();
        for rel in SOURCES {
            let path = assets.join(rel);
            let doc = gltf::Gltf::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let buffers = gltf::import_buffers(&doc, path.parent(), doc.blob.clone())
                .map_err(|e| format!("{}: {e}", path.display()))?;
            for node in doc.nodes() {
                let Some(mesh) = node.mesh() else { continue };
                let (_, _, scale) = node.transform().decomposed();
                let s = scale[0];
                let mut positions = Vec::new();
                let mut indices = Vec::new();
                for prim in mesh.primitives() {
                    let reader = prim.reader(|b| Some(&buffers[b.index()]));
                    let base = positions.len() as u32;
                    let Some(pos) = reader.read_positions() else {
                        continue;
                    };
                    positions.extend(pos.map(|p| [p[0] * s, p[1] * s, p[2] * s]));
                    match reader.read_indices() {
                        Some(ix) => indices.extend(ix.into_u32().map(|i| base + i)),
                        None => indices.extend(base..positions.len() as u32),
                    }
                }
                if positions.is_empty() {
                    continue;
                }
                let mut lo = [f32::MAX; 3];
                let mut hi = [f32::MIN; 3];
                for p in &positions {
                    for a in 0..3 {
                        lo[a] = lo[a].min(p[a]);
                        hi[a] = hi[a].max(p[a]);
                    }
                }
                let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[2] + hi[2])];
                for p in &mut positions {
                    p[0] -= center[0];
                    p[2] -= center[1];
                }
                kinds.push(RockKind {
                    name: node.name().unwrap_or("rock").to_string(),
                    gltf: rel.to_string(),
                    mesh: mesh.index(),
                    positions,
                    indices,
                    center: [center[0] / s, center[1] / s],
                    node_scale: s,
                    radius: 0.5 * (hi[0] - lo[0]).max(hi[2] - lo[2]),
                    y_min: lo[1],
                    y_max: hi[1],
                });
            }
        }
        if kinds.is_empty() {
            return Err("no rock meshes found; run python -I tools/fetch_assets.py".into());
        }
        Ok(Self { kinds })
    }
}

/// A rock in the world.
#[derive(Clone, Copy, Debug)]
pub struct Rock {
    pub kind: usize,
    /// World position of the rock's x/z center and its mesh origin height.
    pub pos: [f32; 3],
    pub yaw: f32,
    /// World meters per mesh unit (on top of the node's own scale).
    pub scale: f32,
}

impl Rock {
    /// Places `kind` with footprint radius `radius` at (x, z), sunk about a fifth into the ground.
    pub fn sit(
        lib: &RockLibrary,
        bed: &Bed,
        kind: usize,
        x: f32,
        z: f32,
        radius: f32,
        yaw: f32,
    ) -> Self {
        let k = &lib.kinds[kind];
        let scale = radius / k.radius;
        let height = (k.y_max - k.y_min) * scale;
        let ground = bed.sample(x, z);
        let y = ground - 0.22 * height - k.y_min * scale;
        Self {
            kind,
            pos: [x, y, z],
            yaw,
            scale,
        }
    }

    /// Drops `kind` at (x, z) onto whatever is there, ground or rocks. It rests between the
    /// highest and the average height under its footprint, so a rock dropped on a pile nests into
    /// it and rises above it: repeated drops build a stack, and a line of them builds a dam.
    pub fn settle(
        lib: &RockLibrary,
        bed: &Bed,
        kind: usize,
        x: f32,
        z: f32,
        radius: f32,
        yaw: f32,
    ) -> Self {
        let k = &lib.kinds[kind];
        let scale = radius / k.radius;
        let height = (k.y_max - k.y_min) * scale;
        let (mut top, mut sum) = (f32::MIN, 0.0);
        for j in 0..9 {
            let (dx, dz) = if j == 0 {
                (0.0, 0.0)
            } else {
                let a = j as f32 * std::f32::consts::TAU / 8.0;
                (0.6 * radius * a.cos(), 0.6 * radius * a.sin())
            };
            let h = bed.sample_top(x + dx, z + dz);
            top = top.max(h);
            sum += h;
        }
        let rest = 0.5 * (top + sum / 9.0);
        // On bare ground a rock beds a fifth of its height into the gravel; on a pile, less.
        let sink = if rest > bed.sample(x, z) + 0.02 {
            0.12
        } else {
            0.22
        };
        let y = rest - sink * height - k.y_min * scale;
        Self {
            kind,
            pos: [x, y, z],
            yaw,
            scale,
        }
    }

    pub fn world(&self, p: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.yaw.sin_cos();
        let (x, y, z) = (p[0] * self.scale, p[1] * self.scale, p[2] * self.scale);
        [
            self.pos[0] + c * x + s * z,
            self.pos[1] + y,
            self.pos[2] - s * x + c * z,
        ]
    }

    /// Footprint radius in world meters.
    pub fn radius(&self, lib: &RockLibrary) -> f32 {
        lib.kinds[self.kind].radius * self.scale
    }
}

/// Rebuilds `bed.height` from the bare ground plus every rock.
pub fn press(bed: &mut Bed, lib: &RockLibrary, rocks: &[Rock]) {
    bed.height.copy_from_slice(&bed.ground);
    for r in rocks {
        press_one(bed, lib, r);
    }
}

/// Cell box `[i0, i1] x [k0, k1]`, inclusive.
type CellBox = [usize; 4];

/// Rebuilds `bed.height` in the square of half-size `half` around (x, z): bare ground, then every
/// rock that reaches into it. Taking one rock out this way costs a few rocks' worth of work, not
/// the whole pile's.
pub fn press_around(bed: &mut Bed, lib: &RockLibrary, rocks: &[Rock], x: f32, z: f32, half: f32) {
    let cell = |v: f32, n: usize| ((v / bed.dx - 0.5).floor().max(0.0) as usize).min(n - 1);
    let area: CellBox = [
        cell(x - half, bed.nx),
        (cell(x + half, bed.nx) + 1).min(bed.nx - 1),
        cell(z - half, bed.nz),
        (cell(z + half, bed.nz) + 1).min(bed.nz - 1),
    ];
    for k in area[2]..=area[3] {
        let row = k * bed.nx;
        bed.height[row + area[0]..=row + area[1]]
            .copy_from_slice(&bed.ground[row + area[0]..=row + area[1]]);
    }
    for r in rocks {
        // A yawed footprint reaches at most sqrt(2) times its half-extent from the center.
        let reach = half + 1.42 * r.radius(lib) + bed.dx;
        if (r.pos[0] - x).abs() < reach && (r.pos[2] - z).abs() < reach {
            press_clipped(bed, lib, r, area);
        }
    }
}

/// Presses one rock into `bed.height` (heights only ever rise, so adding a rock needs nothing
/// else).
pub fn press_one(bed: &mut Bed, lib: &RockLibrary, rock: &Rock) {
    press_clipped(bed, lib, rock, [0, bed.nx - 1, 0, bed.nz - 1]);
}

fn press_clipped(bed: &mut Bed, lib: &RockLibrary, rock: &Rock, clip: CellBox) {
    let kind = &lib.kinds[rock.kind];
    let world: Vec<[f32; 3]> = kind.positions.iter().map(|p| rock.world(*p)).collect();
    let inv = 1.0 / bed.dx;
    for t in kind.indices.chunks_exact(3) {
        let (a, b, c) = (
            world[t[0] as usize],
            world[t[1] as usize],
            world[t[2] as usize],
        );
        // Cell index range whose centers ((i + 0.5) * dx) fall in the triangle's x/z box.
        let lo_x = ((a[0].min(b[0]).min(c[0]) * inv - 0.5).ceil().max(0.0) as usize).max(clip[0]);
        let hi_x = (a[0].max(b[0]).max(c[0]) * inv - 0.5).floor();
        let lo_z = ((a[2].min(b[2]).min(c[2]) * inv - 0.5).ceil().max(0.0) as usize).max(clip[2]);
        let hi_z = (a[2].max(b[2]).max(c[2]) * inv - 0.5).floor();
        if hi_x < 0.0 || hi_z < 0.0 {
            continue;
        }
        let hi_x = (hi_x as usize).min(clip[1]);
        let hi_z = (hi_z as usize).min(clip[3]);
        if lo_x > hi_x || lo_z > hi_z {
            continue;
        }
        let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
        if det.abs() < 1e-12 {
            continue;
        }
        for k in lo_z..=hi_z {
            let z = (k as f32 + 0.5) * bed.dx;
            for i in lo_x..=hi_x {
                let x = (i as f32 + 0.5) * bed.dx;
                let l0 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / det;
                let l1 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / det;
                let l2 = 1.0 - l0 - l1;
                if l0 < -1e-5 || l1 < -1e-5 || l2 < -1e-5 {
                    continue;
                }
                let y = l0 * a[1] + l1 * b[1] + l2 * c[1];
                let cell = k * bed.nx + i;
                if y > bed.height[cell] {
                    bed.height[cell] = y;
                }
            }
        }
    }
}

/// The seeded layout: boulder lines across each step crest, with gaps so the step spills through
/// chutes, and a couple of boulders loose in each pool.
pub fn step_pool_layout(lib: &RockLibrary, bed: &Bed, seed: u64) -> Vec<Rock> {
    let shape: Shape = Bed::shape();
    let mut rng = Rng::new(seed ^ 0x0B0_17DE);
    let n = lib.kinds.len();
    let mut rocks = Vec::new();
    let steps = (shape.length / shape.step_spacing).ceil() as i32;
    for s in 0..steps {
        let crest = (s as f32 + 0.86) * shape.step_spacing;
        if crest > shape.length - 0.5 {
            break;
        }
        let zc = shape.center_z(crest);
        let hw = shape.half_width(crest);
        let mut z = zc - hw * 1.05;
        while z < zc + hw * 1.05 {
            let r = rng.range(0.3, 0.55);
            if rng.unit() < 0.7 {
                let x = crest + rng.range(-0.25, 0.2);
                let kind = (rng.next_u32() as usize) % n;
                let yaw = rng.range(0.0, std::f32::consts::TAU);
                rocks.push(Rock::sit(lib, bed, kind, x, z + r * 0.5, r, yaw));
            }
            z += r * rng.range(1.6, 2.4);
        }
        for _ in 0..2 {
            let x = crest + rng.range(0.9, shape.step_spacing - 0.8);
            if x > shape.length - 0.5 {
                continue;
            }
            let z = shape.center_z(x) + rng.range(-0.8, 0.8) * shape.half_width(x);
            let kind = (rng.next_u32() as usize) % n;
            let yaw = rng.range(0.0, std::f32::consts::TAU);
            rocks.push(Rock::sit(lib, bed, kind, x, z, rng.range(0.25, 0.5), yaw));
        }
    }
    rocks
}
