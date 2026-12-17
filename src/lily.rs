//! Water-lily pads: their shape, their painted faces and their ride on the pond's ripples.
//!
//! A hardy water lily's floating leaf is near round, 10 to 30 cm across, split to the stem in a
//! narrow V (the sinus), with palmate veins running out from where the stem meets it; the upper
//! face is a waxy green that beads water, the underside often purple
//! (<https://en.wikipedia.org/wiki/Nymphaea>, the Native Plant Trust's key at
//! <https://gobotany.nativeplanttrust.org/dkey/nymphaea/>). Young leaves come up mottled
//! reddish brown; old ones yellow, brown at the edges and get eaten into.
//!
//! Each of `LOOKS` looks is one shape (`Shape`) and the textures painted for it, since the margin,
//! the sinus and the holes in the paint must fall where the mesh's edge does. A pad is a top
//! sheet, a thin purple underside and the rim between them, 1.5 mm thick.
//!
//! The pads ride the water: each frame every pad averages the pond's wave height under it
//! (the rings of `ripple.rs`, the same sum the pond's shader draws) and tilts to its slope, with a
//! little lag for the leaf's mass, so a dropped pebble or a koi passing under rocks them.

use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use rayon::prelude::*;

use crate::bed::{Rng, ValueNoise, smoothstep};

/// How many differently shaped and painted pads there are. Look 3 is young, look 4 old.
pub const LOOKS: usize = 6;
pub const YOUNG: usize = 3;
pub const OLD: usize = 4;
/// The top face's texture size; the underside's is half.
const TEX: usize = 512;
/// The textures cover -EXT..EXT of the pad's own frame (radius about 1) in x and z.
const EXT: f32 = 1.16;
/// Rings out from the stem and steps around the pad.
const RINGS: usize = 14;
const SEGS: usize = 120;
/// The leaf's thickness, in the pad's own units (radius 1): 1.5 mm on a 15 cm pad.
const THICK: f32 = 0.01;

/// One pad's shape: what the mesh and its paint must agree on.
#[derive(Clone, Copy)]
struct Shape {
    /// Half the sinus's angle at the rim (radians).
    sinus: f32,
    /// The pad's length along the sinus over its width.
    oval: f32,
    phase: [f32; 3],
    /// How far the rim turns up, and how much it waves.
    lift: f32,
    wave: f32,
    /// One side curled up (old leaves), and where.
    curl: f32,
    curl_at: f32,
}

impl Shape {
    fn new(look: usize) -> Self {
        let mut rng = Rng::new(7100 + look as u64);
        let old = look == OLD;
        Self {
            sinus: rng.range(0.035, 0.075),
            oval: rng.range(1.0, 1.06),
            phase: [
                rng.range(0.0, TAU),
                rng.range(0.0, TAU),
                rng.range(0.0, TAU),
            ],
            lift: if look == YOUNG {
                rng.range(0.05, 0.08)
            } else {
                rng.range(0.0, 0.035)
            },
            wave: rng.range(0.004, 0.012),
            curl: if old { 0.16 } else { 0.0 },
            curl_at: rng.range(1.5, 4.8),
        }
    }

    /// The outline's radius at angle `a` (0 to TAU, the sinus at 0), before the oval stretch:
    /// a little irregular, swelling into the two lobes' rounded tips beside the sinus.
    fn edge(&self, a: f32) -> f32 {
        let tip = |d: f32| 0.035 * (-(d / 0.22).powi(2)).exp();
        let p = self.phase;
        1.0 + 0.016 * (2.0 * a + p[0]).sin()
            + 0.01 * (5.0 * a + p[1]).sin()
            + 0.005 * (11.0 * a + p[2]).sin()
            + tip(a - self.sinus)
            + tip(TAU - self.sinus - a)
    }

    /// The sheet's height at angle `a`, fraction `t` of the way out.
    fn height(&self, a: f32, t: f32) -> f32 {
        let p = self.phase;
        self.lift * t.powi(5) * (1.0 + 0.4 * (3.0 * a + p[1]).sin())
            + self.wave * (7.0 * a + p[2]).sin() * t.powi(6)
            + self.curl
                * smoothstep(0.5, 1.0, t).powi(2)
                * (a - self.curl_at).cos().max(0.0).powi(2)
    }

    fn point(&self, a: f32, t: f32) -> Vec3 {
        let r = self.edge(a) * t;
        Vec3::new(a.cos() * r * self.oval, self.height(a, t), a.sin() * r)
    }

    /// Where a point of the pad's plane falls: its angle (0 to TAU) and how far out (1 at the
    /// edge).
    fn polar(&self, x: f32, z: f32) -> (f32, f32) {
        let xo = x / self.oval;
        let a = z.atan2(xo).rem_euclid(TAU);
        (a, (xo * xo + z * z).sqrt() / self.edge(a))
    }

    #[cfg(test)]
    fn in_sinus(&self, a: f32) -> bool {
        a < self.sinus || a > TAU - self.sinus
    }
}

/// The texture coordinate of a point of the pad's plane.
fn uv(p: Vec3) -> [f32; 2] {
    [0.5 + 0.5 * p.x / EXT, 0.5 + 0.5 * p.z / EXT]
}

/// The angle of step `k` of `SEGS` around the pad, from one side of the sinus to the other.
fn angle(s: &Shape, k: usize) -> f32 {
    s.sinus + (TAU - 2.0 * s.sinus) * k as f32 / SEGS as f32
}

/// The top sheet: rings out from the stem, counterclockwise from above so it faces up.
fn top_mesh(s: &Shape) -> Mesh {
    let mut positions = vec![[0.0, 0.0, 0.0]];
    let mut uvs = vec![[0.5, 0.5]];
    for i in 1..=RINGS {
        let t = i as f32 / RINGS as f32;
        for k in 0..=SEGS {
            let p = s.point(angle(s, k), t);
            positions.push(p.to_array());
            uvs.push(uv(p));
        }
    }
    let row = SEGS as u32 + 1;
    let at = |i: u32, k: u32| 1 + (i - 1) * row + k;
    let mut indices = Vec::new();
    for k in 0..SEGS as u32 {
        indices.extend_from_slice(&[0, at(1, k + 1), at(1, k)]);
    }
    for i in 1..RINGS as u32 {
        for k in 0..SEGS as u32 {
            let (a, b, c, d) = (at(i, k), at(i, k + 1), at(i + 1, k), at(i + 1, k + 1));
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    finish(positions, uvs, indices)
}

/// The underside, `THICK` below the top and facing down, and the rim joining their edges: out
/// round the lobes and in along both sides of the sinus.
fn under_mesh(s: &Shape) -> Mesh {
    let down = Vec3::Y * THICK;
    let mut positions = vec![(-down).to_array()];
    let mut uvs = vec![[0.5, 0.5]];
    for i in 1..=RINGS {
        let t = i as f32 / RINGS as f32;
        for k in 0..=SEGS {
            let p = s.point(angle(s, k), t) - down;
            positions.push(p.to_array());
            uvs.push(uv(p));
        }
    }
    let row = SEGS as u32 + 1;
    let at = |i: u32, k: u32| 1 + (i - 1) * row + k;
    let mut indices = Vec::new();
    for k in 0..SEGS as u32 {
        indices.extend_from_slice(&[0, at(1, k), at(1, k + 1)]);
    }
    for i in 1..RINGS as u32 {
        for k in 0..SEGS as u32 {
            let (a, b, c, d) = (at(i, k), at(i, k + 1), at(i + 1, k), at(i + 1, k + 1));
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    // The rim: the edge as one path from the stem, up the sinus's first side, round the lobes
    // and back down the second side, with a top and a bottom vertex at each point.
    let mut path: Vec<Vec3> = Vec::new();
    path.push(Vec3::ZERO);
    for i in 1..=RINGS {
        path.push(s.point(angle(s, 0), i as f32 / RINGS as f32));
    }
    for k in 1..=SEGS {
        path.push(s.point(angle(s, k), 1.0));
    }
    for i in (1..RINGS).rev() {
        path.push(s.point(angle(s, SEGS), i as f32 / RINGS as f32));
    }
    path.push(Vec3::ZERO);
    let base = positions.len() as u32;
    for p in &path {
        positions.push(p.to_array());
        positions.push((*p - down).to_array());
        uvs.push(uv(*p));
        uvs.push(uv(*p));
    }
    for j in 0..path.len() as u32 - 1 {
        let (a, b) = (base + 2 * j, base + 2 * j + 2);
        // The path runs the way the angle grows (clockwise seen from above): this order faces
        // the rim outward.
        indices.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
    }
    finish(positions, uvs, indices)
}

fn finish(positions: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, indices: Vec<u32>) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    if let Err(e) = mesh.generate_tangents() {
        warn!("lily pad tangents: {e}");
    }
    mesh
}

/// What the painting needs at one point of a pad: everything but the colors.
struct Leaf {
    /// 0 to 1: how much a vein covers it, and the network of fine veins between.
    vein: f32,
    fine: f32,
    /// Height of the surface (pad units): veins sunk in, the leaf puffed between them, the
    /// water droplets standing on it.
    height: f32,
    /// 0 to 1: under a water droplet.
    drop: f32,
    /// Eaten away (no leaf), and how browned toward the damage.
    hole: bool,
    brown: f32,
    a: f32,
    t: f32,
}

/// The leaf at a point of a look's plane.
struct Painter {
    look: usize,
    shape: Shape,
    veins: f32,
    jitter: Vec<f32>,
    drops: Vec<(Vec2, f32)>,
    holes: Vec<(Vec2, f32)>,
    noise: ValueNoise,
}

impl Painter {
    fn new(look: usize) -> Self {
        let shape = Shape::new(look);
        let mut rng = Rng::new(7300 + look as u64);
        let veins = 17.0 + (look * 5 % 7) as f32;
        let jitter = (0..veins as usize + 2)
            .map(|_| rng.range(-0.15, 0.15))
            .collect();
        let place = |rng: &mut Rng, t0: f32, t1: f32| {
            let a = rng.range(shape.sinus + 0.3, TAU - shape.sinus - 0.3);
            let t = rng.range(t0, t1);
            Vec2::new(a.cos() * t * shape.oval, a.sin() * t)
        };
        let drops = (0..(2 + look * 3 % 6))
            .map(|_| (place(&mut rng, 0.12, 0.8), rng.range(0.018, 0.045)))
            .collect();
        let holes = if look == OLD {
            let mut h: Vec<(Vec2, f32)> = (0..3)
                .map(|_| (place(&mut rng, 0.35, 0.8), rng.range(0.025, 0.05)))
                .collect();
            // A bite out of the margin.
            h.push((place(&mut rng, 1.02, 1.04), 0.11));
            h
        } else {
            Vec::new()
        };
        Self {
            look,
            shape,
            veins,
            jitter,
            drops,
            holes,
            noise: ValueNoise::new(7500 + look as u32),
        }
    }

    fn leaf(&self, x: f32, z: f32) -> Leaf {
        let s = &self.shape;
        let (a, t) = s.polar(x, z);
        let span = TAU - 2.0 * s.sinus;
        let spacing = span / self.veins;
        let r = t * s.edge(a);
        // Primary veins run out from the stem, curving a little, each forking twice toward
        // the margin.
        let f = (a - s.sinus) / spacing - 0.5;
        let mut d = f32::MAX;
        for k in (f.floor() as i32 - 1)..=(f.floor() as i32 + 2) {
            let j = self.jitter[k.rem_euclid(self.jitter.len() as i32) as usize];
            let v = s.sinus + (k as f32 + 0.5 + j) * spacing + 0.05 * (t * 3.0 + k as f32).sin();
            let fork1 = 0.22 * spacing * smoothstep(0.42, 0.85, t);
            let fork2 = 0.11 * spacing * smoothstep(0.72, 0.98, t);
            for b in [
                v - fork1 - fork2,
                v - fork1 + fork2,
                v + fork1 - fork2,
                v + fork1 + fork2,
            ] {
                d = d.min((a - b).abs() * r);
            }
        }
        let width = 0.0085 * (1.25 - 0.6 * t);
        let vein = (-(d / width).powi(2)).exp() * smoothstep(0.02, 0.07, t);
        // The fine net between them: ridges of a noise, faint.
        let net = 1.0 - (self.noise.fbm(x * 22.0, z * 22.0, 2)).abs();
        let fine = smoothstep(0.82, 0.97, net) * smoothstep(0.15, 0.4, t);
        // Puffed between the veins, sunk along them.
        let puff = (1.0 - (-(d / (spacing * r * 0.5 + 1e-3)).powi(2)).exp()).min(1.0);
        let mut height = -0.004 * vein - 0.0008 * fine + 0.0016 * puff * smoothstep(0.1, 0.5, t);
        let mut drop = 0.0f32;
        for &(c, rad) in &self.drops {
            let q = Vec2::new(x, z).distance(c) / rad;
            if q < 1.0 {
                // A bead on a waxy leaf: a cap a little lower than a half sphere.
                height += 0.55 * rad * (1.0 - q * q).sqrt();
                drop = drop.max(smoothstep(1.0, 0.85, q));
            }
        }
        let mut hole = false;
        let mut brown = 0.0f32;
        for &(c, rad) in &self.holes {
            // Ragged: the radius wanders with the angle around the hole.
            let off = Vec2::new(x, z) - c;
            let wob = 1.0 + 0.25 * self.noise.sample(off.x * 40.0 + c.x * 9.0, off.y * 40.0);
            let q = off.length() / (rad * wob);
            hole |= q < 1.0;
            brown = brown.max(smoothstep(1.6, 1.0, q));
        }
        if self.look == OLD {
            // Old leaves brown from the margin in.
            let n = 0.5 + 0.5 * self.noise.fbm(a * 3.0, 7.0, 3);
            brown = brown.max(smoothstep(0.9 - 0.12 * n, 1.0, t) * smoothstep(0.35, 0.7, n));
        }
        Leaf {
            vein,
            fine,
            height,
            drop,
            hole,
            brown,
            a,
            t,
        }
    }
}

fn lin(r: f32, g: f32, b: f32) -> Vec3 {
    let c = Color::srgb(r, g, b).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

/// The maps of one look: the top's color (alpha: the holes), its tangent-space normals and
/// roughness, and the underside's color.
struct Maps {
    color: Vec<u8>,
    normal: Vec<u8>,
    rough: Vec<u8>,
    under: Vec<u8>,
}

/// The pad's plane coordinate of texel `i` of `n`.
fn texel(i: usize, n: usize) -> f32 {
    ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0) * EXT
}

fn paint(look: usize) -> Maps {
    let p = Painter::new(look);
    let shade = [
        lin(0.23, 0.37, 0.1),
        lin(0.27, 0.4, 0.11),
        lin(0.19, 0.33, 0.09),
        lin(0.32, 0.37, 0.12),
        lin(0.25, 0.35, 0.1),
        lin(0.21, 0.36, 0.1),
    ][look];
    let vein_c = lin(0.4, 0.5, 0.2);
    let margin = lin(0.34, 0.13, 0.11);
    let yellow = lin(0.62, 0.56, 0.2);
    let rust = lin(0.36, 0.22, 0.1);
    let bronze = lin(0.42, 0.24, 0.13);
    let water = lin(0.1, 0.2, 0.08);
    let n = TEX;
    // Heights first, for the normals.
    let leaves: Vec<Leaf> = (0..n * n)
        .into_par_iter()
        .map(|i| p.leaf(texel(i % n, n), texel(i / n, n)))
        .collect();
    let srgb = |l: f32| (l.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
    let mut color = vec![0u8; n * n * 4];
    color.par_chunks_mut(4).enumerate().for_each(|(i, px)| {
        let l = &leaves[i];
        let (x, z) = (texel(i % n, n), texel(i / n, n));
        let mottle = 1.0
            + 0.16 * p.noise.fbm(x * 4.0, z * 4.0, 3)
            + 0.07 * p.noise.fbm(x * 28.0, z * 28.0, 2);
        let mut c = shade * mottle * (0.88 + 0.12 * l.t.min(1.0));
        c = c.lerp(vein_c, 0.18 * l.vein + 0.05 * l.fine);
        if look == YOUNG {
            let m = smoothstep(-0.1, 0.4, p.noise.fbm(x * 5.0 + 3.0, z * 5.0, 3));
            c = c.lerp(bronze, 0.5 * m);
        }
        if look == OLD {
            let b = smoothstep(0.1, 0.45, p.noise.fbm(x * 3.0 + 9.0, z * 3.0, 3));
            c = c.lerp(yellow, 0.45 * b);
        }
        c = c.lerp(rust, 0.8 * l.brown);
        // The stem's mark, and the underside's purple showing at the very rim and the sinus.
        c *= 0.85 + 0.15 * smoothstep(0.0, 0.05, l.t);
        let rim = smoothstep(0.985, 1.0, l.t).max(smoothstep(
            0.008,
            0.0,
            (l.a.min(TAU - l.a) - p.shape.sinus).abs() * l.t,
        ));
        c = c.lerp(margin, 0.45 * rim);
        // Water on the leaf: a darker, clearer green.
        c = c.lerp(water, 0.5 * l.drop);
        px[0] = srgb(c.x);
        px[1] = srgb(c.y);
        px[2] = srgb(c.z);
        px[3] = if l.hole { 0 } else { 255 };
    });
    // Tangent-space normals from the height's slope (pad units). The tangent runs along +x
    // (u); the bitangent's way along z is `NORMAL_G_SIGN`.
    let step = 2.0 * EXT / n as f32;
    let h = |x: usize, y: usize| leaves[y.min(n - 1) * n + x.min(n - 1)].height;
    let mut normal = vec![0u8; n * n * 4];
    normal.par_chunks_mut(4).enumerate().for_each(|(i, px)| {
        let (x, y) = (i % n, i / n);
        let dx = (h(x + 1, y) - h(x.saturating_sub(1), y)) / (2.0 * step);
        let dz = (h(x, y + 1) - h(x, y.saturating_sub(1))) / (2.0 * step);
        let v = Vec3::new(-dx, NORMAL_G_SIGN * -dz, 1.0).normalize();
        px[0] = ((v.x * 0.5 + 0.5) * 255.0 + 0.5) as u8;
        px[1] = ((v.y * 0.5 + 0.5) * 255.0 + 0.5) as u8;
        px[2] = ((v.z * 0.5 + 0.5) * 255.0 + 0.5) as u8;
        px[3] = 255;
    });
    // Roughness (green; blue is metallic, none): the waxy face, the beads of water glassy,
    // the browned parts dull.
    let mut rough = vec![0u8; n * n * 4];
    rough.par_chunks_mut(4).enumerate().for_each(|(i, px)| {
        let l = &leaves[i];
        let r = (0.44 + 0.08 * l.vein)
            .lerp_to(0.05, l.drop)
            .lerp_to(0.8, l.brown);
        px[0] = 255;
        px[1] = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[2] = 0;
        px[3] = 255;
    });
    // The underside: purple-red with paler, raised veins, at half the size.
    let m = n / 2;
    let purple = lin(0.3, 0.09, 0.13);
    let under_vein = lin(0.42, 0.24, 0.22);
    let mut under = vec![0u8; m * m * 4];
    under.par_chunks_mut(4).enumerate().for_each(|(i, px)| {
        let (x, z) = (texel(i % m, m), texel(i / m, m));
        let l = p.leaf(x, z);
        let mottle = 1.0 + 0.12 * p.noise.fbm(x * 5.0 + 20.0, z * 5.0, 3);
        let c = (purple * mottle)
            .lerp(under_vein, 0.5 * l.vein)
            .lerp(rust, 0.7 * l.brown);
        px[0] = srgb(c.x);
        px[1] = srgb(c.y);
        px[2] = srgb(c.z);
        px[3] = if l.hole { 0 } else { 255 };
    });
    Maps {
        color,
        normal,
        rough,
        under,
    }
}

/// The green channel's sign in the normal maps: +1 if the bitangent Bevy builds runs along +v
/// (+z here). It runs along -v, the OpenGL convention (`the_normal_map_frame`).
const NORMAL_G_SIGN: f32 = -1.0;

trait LerpTo {
    fn lerp_to(self, to: f32, t: f32) -> f32;
}

impl LerpTo for f32 {
    fn lerp_to(self, to: f32, t: f32) -> f32 {
        self + (to - self) * t
    }
}

/// An RGBA8 image of `n` by `n` with its mip chain. sRGB images average their colors in linear
/// light; every image averages its alpha, so a hole's coverage carries down the chain and the
/// 0.5 cut keeps the holes that are at least half a texel wide.
fn image(n: usize, base: Vec<u8>, srgb: bool) -> Image {
    let levels = (n as f32).log2() as u32 + 1;
    let to_lin = |b: u8| (b as f32 / 255.0).powf(2.2);
    let to_srgb = |l: f32| (l.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
    let mut data = base.clone();
    let (mut w, mut prev) = (n, base);
    for _ in 1..levels {
        let nw = (w / 2).max(1);
        let mut next = vec![0u8; nw * nw * 4];
        for y in 0..nw {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| {
                        prev[((2 * y + dy).min(w - 1) * w + (2 * x + dx).min(w - 1)) * 4 + c]
                    };
                    let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                    next[(y * nw + x) * 4 + c] = if srgb && c < 3 {
                        to_srgb(four.iter().map(|&b| to_lin(b)).sum::<f32>() * 0.25)
                    } else {
                        ((four.iter().map(|&b| b as u32).sum::<u32>() + 2) / 4) as u8
                    };
                }
            }
        }
        data.extend_from_slice(&next);
        (w, prev) = (nw, next);
    }
    let mut img = Image::new(
        Extent3d {
            width: n as u32,
            height: n as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data[..n * n * 4].to_vec(),
        if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        },
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.mip_level_count = levels;
    img.data = Some(data);
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    img
}

/// One look, ready to place: the top and the underside with their materials.
#[derive(Clone)]
pub struct Look {
    top: Handle<Mesh>,
    under: Handle<Mesh>,
    top_mat: Handle<StandardMaterial>,
    under_mat: Handle<StandardMaterial>,
}

/// Builds every look. The paint takes a moment, so it runs on all cores.
pub fn looks(
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Vec<Look> {
    let maps: Vec<Maps> = (0..LOOKS).into_par_iter().map(paint).collect();
    maps.into_iter()
        .enumerate()
        .map(|(look, m)| {
            let shape = Shape::new(look);
            let holed = look == OLD;
            let alpha_mode = if holed {
                AlphaMode::Mask(0.5)
            } else {
                AlphaMode::Opaque
            };
            Look {
                top: meshes.add(top_mesh(&shape)),
                under: meshes.add(under_mesh(&shape)),
                // A waxy face: its gloss kept modest, since the environment map would mirror
                // open sky in it under trees the water shows dark.
                top_mat: materials.add(StandardMaterial {
                    base_color_texture: Some(assets.add(image(TEX, m.color, true))),
                    normal_map_texture: Some(assets.add(image(TEX, m.normal, false))),
                    metallic_roughness_texture: Some(assets.add(image(TEX, m.rough, false))),
                    perceptual_roughness: 1.0,
                    metallic: 0.0,
                    reflectance: 0.3,
                    alpha_mode,
                    ..default()
                }),
                under_mat: materials.add(StandardMaterial {
                    base_color_texture: Some(assets.add(image(TEX / 2, m.under, true))),
                    perceptual_roughness: 0.6,
                    reflectance: 0.3,
                    alpha_mode,
                    ..default()
                }),
            }
        })
        .collect()
}

/// A pad floating on the pond, and how it rides the water.
#[derive(Component)]
pub struct LilyPad {
    rest: Vec3,
    yaw: f32,
    radius: f32,
    /// The ride: height (m) and slope (x, z), with their rates, followed with a lag.
    rise: f32,
    rise_rate: f32,
    slope: Vec2,
    slope_rate: Vec2,
    phase: f32,
}

/// Spawns a pad of look `look` at `at` (on the water), turned by `yaw`, `radius` meters across
/// its half width.
pub fn spawn_pad(commands: &mut Commands, look: &Look, at: Vec3, yaw: f32, radius: f32) {
    commands
        .spawn((
            Mesh3d(look.top.clone()),
            MeshMaterial3d(look.top_mat.clone()),
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(radius)),
            LilyPad {
                rest: at,
                yaw,
                radius,
                rise: 0.0,
                rise_rate: 0.0,
                slope: Vec2::ZERO,
                slope_rate: Vec2::ZERO,
                phase: (at.x * 7.3 + at.z * 3.1).rem_euclid(TAU),
            },
            Name::new("lily pad"),
        ))
        .with_child((
            Mesh3d(look.under.clone()),
            MeshMaterial3d(look.under_mat.clone()),
        ));
}

/// The pond's rings and wakes as a height at `p` (world x, z), meters: the height whose slope
/// `assets/shaders/pond.wesl` draws (`ring_slope`, `wake_height`), with its constants.
pub fn water_height(r: &crate::ripple::PondRipples, p: Vec2) -> f32 {
    const REACH: f32 = 1.6;
    const WIDTH_0: f32 = 1.5;
    const WIDTH_GROWTH: f32 = 0.5;
    const FILM: f32 = 0.35;
    const VISCOSITY2: f32 = 2e-6;
    const KISS_K_MIN: f32 = 200.0;
    let mut sum = 0.0;
    for e in &r.events[..r.counts.x as usize] {
        let d = p - e.truncate().truncate();
        let dist = d.length();
        if dist > REACH {
            continue;
        }
        let (age, strength, kiss) = (e.z, e.w.abs(), e.w < 0.0);
        let mut h = 0.0;
        for w in &r.waves {
            if kiss && w.x < KISS_K_MIN {
                continue;
            }
            let sigma = TAU / w.x * (WIDTH_0 + WIDTH_GROWTH * age);
            let off = (dist - w.z * age) / sigma;
            let env = (-0.5 * off * off).exp();
            let decay = (-(VISCOSITY2 * w.x * w.x + FILM) * age).exp();
            let spread = (0.1 / (dist + 0.03)).sqrt();
            let widen = (WIDTH_0 / (WIDTH_0 + WIDTH_GROWTH * age)).sqrt();
            // The slope's integral along the ring: sin over k becomes cos.
            h += w.w / w.x * env * decay * spread * widen * (w.x * (dist - w.y * age)).cos();
        }
        let gain = if kiss {
            3.0 * strength
        } else {
            strength.sqrt()
        };
        let onset = (1.0 - (-age * 25.0).exp()) * smoothstep(0.0, 0.015, dist);
        sum += h * gain * onset;
    }
    const WAKE_BULGE: f32 = 0.0025;
    const WAKE_RADIUS: f32 = 0.045;
    const WAKE_V: f32 = 0.0009;
    const WAKE_TAN: f32 = 0.45;
    for (wk, dir) in r.wakes.iter().zip(&r.wake_dirs).take(r.counts.y as usize) {
        let q = p - Vec2::new(wk.x, wk.y);
        let dir = Vec2::new(dir.x, dir.y);
        let side = dir.perp();
        let (along, across) = (q.dot(dir), q.dot(side));
        let a = along - 0.03;
        let mut h =
            WAKE_BULGE * (-(a * a + across * across) / (2.0 * WAKE_RADIUS * WAKE_RADIUS)).exp();
        let back = -along;
        if back > 0.0 {
            let off = (across.abs() - back * WAKE_TAN) / (0.008 + 0.05 * back);
            h += WAKE_V * (-off * off).exp() * (-back / 0.18).exp() * smoothstep(0.0, 0.03, back);
        }
        sum += h * wk.z;
    }
    sum
}

/// Each pad follows the water under it: the mean height over five points of its face and the
/// slope across it, through a damped spring (a leaf has mass and the water drags on it), plus
/// the slow sway of a still pond.
pub fn ride(
    time: Res<Time>,
    water: Res<crate::ripple::LiveRipples>,
    mut pads: Query<(&mut LilyPad, &mut Transform)>,
) {
    // The spring: about a tenth of a second to follow, critically damped.
    const OMEGA: f32 = 30.0;
    let dt = time.delta_secs().min(0.1);
    let t = time.elapsed_secs();
    for (mut pad, mut tf) in &mut pads {
        let c = pad.rest.xz();
        let o = pad.radius * 0.6;
        let h = |dx: f32, dz: f32| water_height(&water.0, c + Vec2::new(dx, dz));
        let (hc, hx0, hx1, hz0, hz1) = (h(0.0, 0.0), h(-o, 0.0), h(o, 0.0), h(0.0, -o), h(0.0, o));
        let goal_rise = (hc + hx0 + hx1 + hz0 + hz1) / 5.0;
        let breeze = Vec2::new(
            (t * 0.7 + pad.phase).sin(),
            (t * 0.53 + pad.phase * 1.7).sin(),
        );
        let goal_slope = Vec2::new(hx1 - hx0, hz1 - hz0) / (2.0 * o) + breeze * 0.004;
        // Backward Euler: stable however long the frame (a scripted run's first frames take
        // seconds; an explicit step at this stiffness blew up).
        let k = 1.0 / (1.0 + 2.0 * OMEGA * dt + OMEGA * OMEGA * dt * dt);
        let rate = (pad.rise_rate + OMEGA * OMEGA * (goal_rise - pad.rise) * dt) * k;
        let srate = (pad.slope_rate + OMEGA * OMEGA * (goal_slope - pad.slope) * dt) * k;
        let (rise, slope) = (pad.rise + rate * dt, pad.slope + srate * dt);
        (pad.rise, pad.rise_rate, pad.slope, pad.slope_rate) = (rise, rate, slope, srate);
        let up = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
        tf.translation = pad.rest + Vec3::Y * rise;
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(pad.yaw);
    }
}

#[cfg(test)]
pub fn pad_for_test() -> Mesh {
    top_mesh(&Shape::new(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The paint and the mesh agree: every vertex of the top sheet's edge falls where the paint
    /// says the edge is, and points inside the sinus are off the leaf.
    #[test]
    fn the_paint_fits_the_mesh() {
        for look in 0..LOOKS {
            let s = Shape::new(look);
            for k in 0..=SEGS {
                let p = s.point(angle(&s, k), 1.0);
                let (_, t) = s.polar(p.x, p.z);
                assert!((t - 1.0).abs() < 1e-3, "look {look} step {k}: {t}");
            }
            assert!(s.in_sinus(0.0) && !s.in_sinus(1.0));
        }
    }

    /// `NORMAL_G_SIGN` matches the frame Bevy builds: its bitangent (w times normal cross
    /// tangent, as `pbr_functions.wesl` rebuilds it) runs along +z, where v grows, for +1 and
    /// along -z for -1.
    #[test]
    fn the_normal_map_frame() {
        use bevy::mesh::VertexAttributeValues;
        let mesh = top_mesh(&Shape::new(0));
        let Some(VertexAttributeValues::Float32x4(t)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("no tangents");
        };
        let Some(VertexAttributeValues::Float32x3(n)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals");
        };
        let i = 1 + 5 * (SEGS + 1) + SEGS / 2;
        let (tan, w) = (Vec3::new(t[i][0], t[i][1], t[i][2]), t[i][3]);
        let b = w * Vec3::from(n[i]).cross(tan);
        println!("tangent {tan}, w {w}, bitangent {b}");
        assert!(tan.x > 0.9, "tangent along +x: {tan}");
        assert!(b.z * NORMAL_G_SIGN > 0.9, "bitangent {b}");
    }

    /// The ride's spring settles however long the frames are.
    #[test]
    fn the_ride_is_stable() {
        use bevy::time::TimeUpdateStrategy;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(100),
            ))
            .init_resource::<crate::ripple::LiveRipples>()
            .add_systems(Update, ride);
        let id = app
            .world_mut()
            .spawn((
                Transform::default(),
                LilyPad {
                    rest: Vec3::new(1.0, 2.0, 3.0),
                    yaw: 0.5,
                    radius: 0.15,
                    rise: 0.01,
                    rise_rate: 0.0,
                    slope: Vec2::new(0.2, 0.0),
                    slope_rate: Vec2::ZERO,
                    phase: 0.0,
                },
            ))
            .id();
        for _ in 0..60 {
            app.update();
        }
        let tf = app.world().get::<Transform>(id).unwrap();
        assert!(tf.translation.is_finite() && tf.rotation.is_finite());
        assert!(
            tf.translation.distance(Vec3::new(1.0, 2.0, 3.0)) < 1e-3,
            "{tf:?}"
        );
    }

    /// A still pond holds a pad still, and a stone dropped beside it rocks it, by a few
    /// millimeters at most.
    #[test]
    fn a_plop_rocks_a_pad() {
        let mut r = crate::ripple::PondRipples::default();
        assert_eq!(water_height(&r, Vec2::ZERO), 0.0);
        let mut most = 0.0f32;
        for step in 0..120 {
            r.events[0] = Vec4::new(0.25, 0.0, step as f32 / 60.0, 1.0);
            r.counts.x = 1;
            most = most.max(water_height(&r, Vec2::ZERO).abs());
        }
        assert!(most > 2e-4 && most < 5e-3, "{most}");
    }
}
