//! The riverbed: a seeded step-pool mountain stream.
//!
//! Real streams at 3-10 % slope do not slide down as a constant-slope ribbon. Water seeks level,
//! so the bed organizes into flat pools separated by short steps, each step usually a line of
//! boulders, with a scour hole just below it where the falling water digs in. Step spacing runs
//! about one to four channel widths. The banks rise well above the water so the simulation keeps
//! it in the channel; a bank that does not will show up as escaped water (see `Sim::escaped_cells`).

/// Grid cells along the stream (x) and across it (z).
pub const NX: usize = 384;
pub const NZ: usize = 128;
/// Cell size in meters: the grid covers 24 m x 8 m.
pub const DX: f32 = 0.0625;
/// Default water depth held at the upstream edge, meters.
pub const INFLOW_DEPTH: f32 = 0.24;

pub struct Bed {
    pub nx: usize,
    pub nz: usize,
    pub dx: f32,
    /// Ground without rocks: what the terrain mesh draws.
    pub ground: Vec<f32>,
    /// Ground with every rock pressed in: what the water flows over.
    pub height: Vec<f32>,
    /// Resting water surface per cell, for the initial fill.
    pub initial_level: Vec<f32>,
    /// True inside the channel, where water belongs.
    pub channel: Vec<bool>,
    /// Distance from the channel center line in half-widths (0 center, 1 the water's edge).
    pub across: Vec<f32>,
    /// Water-surface height to hold at the upstream edge.
    pub inflow_level: f32,
    /// Ground graded into the banks (the garden's pad, the pond's pad and basin), in order.
    pub terraces: Vec<Terrace>,
}

/// A level pad graded into the bank: `len` meters along the river from `x0`, `depth` meters deep,
/// starting `back` meters past the water's edge on `side` (-1 or 1). Its ground is cut and filled
/// to `level` and blends back into the slope over `margin` meters. A basin is a terrace with a
/// `sink`: its level sits that far below the ground it is cut into.
#[derive(Clone, Copy, Debug)]
pub struct Terrace {
    pub x0: f32,
    pub len: f32,
    pub side: f32,
    pub back: f32,
    pub depth: f32,
    pub margin: f32,
    pub sink: f32,
    pub level: f32,
    /// How far, in meters, the edge of the grading wanders in and out, so a pond's shore is not
    /// a rounded rectangle. 0 keeps the edges straight (the dry garden's frame needs them).
    pub wobble: f32,
}

impl Terrace {
    /// Garden coordinates of a world point: u along the river, v away from it.
    pub fn local(&self, x: f32, z: f32) -> (f32, f32) {
        let shape = Bed::shape();
        let edge = shape.center_z(x) + self.side * (shape.half_width(x) + self.back);
        (x - self.x0, self.side * (z - edge))
    }

    /// How far (x, z) lies outside the pad's rounded rectangle, meters, with the shore's wander:
    /// 0 on the pad.
    pub fn edge_distance(&self, x: f32, z: f32) -> f32 {
        let (u, v) = self.local(x, z);
        let du = (-u).max(u - self.len).max(0.0);
        let dv = (-v).max(v - self.depth).max(0.0);
        let d = (du * du + dv * dv).sqrt();
        if self.wobble == 0.0 {
            return d;
        }
        // A shore's line wanders on two scales, about 1.1 m and 0.5 m, in world coordinates so
        // the wander is the same whatever order the terraces were graded in.
        let wander = 0.65 * (1.9 * x + 1.1 * z + 2.0).sin() * (0.8 * x - 1.6 * z + 2.3).sin()
            + 0.35 * (4.1 * x - 3.3 * z + 1.3).sin();
        // It fades in from the pad's edge, so the pad itself (a pond's floor) keeps its grade,
        // and out again over the outer part of the margin, so the ground beyond the shore does too.
        let shore = smoothstep(0.0, 2.0 * self.wobble, d)
            * (1.0 - smoothstep(0.5 * self.margin, 0.75 * self.margin, d));
        (d - self.wobble * wander * shore).max(0.0)
    }

    /// 1 on the pad, falling to 0 across the margin.
    pub fn weight(&self, x: f32, z: f32) -> f32 {
        let d = self.edge_distance(x, z);
        // Never into the channel or its cut bank: the grading fades out before the bank top.
        let shape = Bed::shape();
        let across = (z - shape.center_z(x)).abs() / shape.half_width(x);
        (1.0 - smoothstep(0.0, self.margin, d)) * smoothstep(1.55, 2.1, across)
    }

    pub fn apply(&self, x: f32, z: f32, h: f32) -> f32 {
        h + (self.level - h) * self.weight(x, z)
    }

    /// The world point at pad coordinates (u along the river from `x0`, v away from the edge),
    /// at height `y`.
    pub fn point(&self, u: f32, v: f32, y: f32) -> (f32, f32, f32) {
        let shape = Bed::shape();
        let x = self.x0 + u;
        (
            x,
            y,
            shape.center_z(x) + self.side * (shape.half_width(x) + self.back + v),
        )
    }
}

/// Shape of the stream. Everything is derived from these and the seed.
pub struct Shape {
    pub length: f32,
    pub width: f32,
    /// Spacing between steps, meters.
    pub step_spacing: f32,
    /// Height of each step, meters.
    step_drop: f32,
    /// Fall along each pool, as a fraction of the overall slope.
    pool_slope: f32,
    top: f32,
}

impl Shape {
    pub fn center_z(&self, x: f32) -> f32 {
        self.width * 0.5 + 0.7 * (x * 0.42 + 0.6).sin() + 0.25 * (x * 1.13 + 2.0).sin()
    }

    pub fn half_width(&self, x: f32) -> f32 {
        1.15 + 0.25 * (x * 0.61 + 1.3).sin() + 0.12 * (x * 1.7).sin()
    }

    /// Bed height along the thalweg (the deepest line), before rocks and noise.
    pub fn long_profile(&self, x: f32) -> f32 {
        let s = x / self.step_spacing;
        let n = s.floor();
        let t = s - n; // 0..1 along this pool
        // Each pool falls gently; the step drop happens over the last 12 % of the run.
        let drop = smoothstep(0.88, 1.0, t);
        let pool = self.top - n * self.step_drop - t * self.step_spacing * self.pool_slope;
        // Scour hole just below the step that feeds this pool.
        let scour = 0.16 * (-((t * self.step_spacing - 0.55) / 0.45).powi(2)).exp();
        pool - drop * self.step_drop - scour
    }

    /// Resting water surface in a pool: the lip of the step it drains over, plus a film.
    fn pool_level(&self, x: f32) -> f32 {
        let n = (x / self.step_spacing).floor();
        let lip_x = (n + 0.88) * self.step_spacing;
        self.long_profile(lip_x.min(self.length)) + 0.12
    }
}

impl Bed {
    pub fn shape() -> Shape {
        Shape {
            length: NX as f32 * DX,
            width: NZ as f32 * DX,
            step_spacing: 3.4,
            step_drop: 0.2,
            pool_slope: 0.012,
            top: 2.0,
        }
    }

    /// The seeded stream with bare ground; `rocks::press` adds the rocks to `height`.
    pub fn step_pool(seed: u64) -> Self {
        let (nx, nz, dx) = (NX, NZ, DX);
        let shape = Self::shape();
        let mut rng = Rng::new(seed);
        let noise = ValueNoise::new(rng.next_u32());

        let mut height = vec![0.0; nx * nz];
        let mut initial_level = vec![-10.0; nx * nz];
        let mut channel = vec![false; nx * nz];
        let mut across_v = vec![0.0; nx * nz];
        for k in 0..nz {
            for i in 0..nx {
                let x = (i as f32 + 0.5) * dx;
                let z = (k as f32 + 0.5) * dx;
                let c = k * nx + i;
                let thalweg = shape.long_profile(x);
                let d = (z - shape.center_z(x)).abs();
                let hw = shape.half_width(x);
                let across = d / hw;
                // Concave cross-section in the channel, then a bank that climbs well clear of the water.
                let mut b = thalweg + 0.1 * across * across;
                // A steep cut bank about half a meter high, then meadow that keeps climbing gently.
                let bank = smoothstep(0.85, 1.5, across);
                b += bank * 0.55 + 0.12 * (across - 1.5).max(0.0);
                // Cobbles in the bed, lumpier ground on the banks.
                b += 0.025 * noise.fbm(x * 3.0, z * 3.0, 3)
                    + bank * 0.12 * noise.fbm(x * 0.7, z * 0.7, 3);
                height[c] = b;
                // Water may cover the foot of the bank; past 1.3 half-widths it has escaped.
                channel[c] = across < 1.3;
                across_v[c] = across;
                if across < 1.0 {
                    initial_level[c] = shape.pool_level(x);
                }
            }
        }
        let inflow_level = shape.long_profile(0.0) + INFLOW_DEPTH;
        Self {
            nx,
            nz,
            dx,
            ground: height.clone(),
            height,
            initial_level,
            channel,
            across: across_v,
            inflow_level,
            terraces: Vec::new(),
        }
    }

    /// A flat closed basin with no rocks, for solver tests.
    #[cfg(test)]
    pub fn flat_basin(nx: usize, nz: usize, dx: f32) -> Self {
        Self {
            nx,
            nz,
            dx,
            ground: vec![0.0; nx * nz],
            height: vec![0.0; nx * nz],
            initial_level: vec![0.2; nx * nz],
            channel: vec![true; nx * nz],
            across: vec![0.0; nx * nz],
            inflow_level: -1.0,
            terraces: Vec::new(),
        }
    }

    pub fn length(&self) -> f32 {
        self.nx as f32 * self.dx
    }

    pub fn width(&self) -> f32 {
        self.nz as f32 * self.dx
    }

    /// Ground height at a world point (bilinear), for placing things.
    pub fn sample(&self, x: f32, z: f32) -> f32 {
        self.sample_field(&self.ground, x, z)
    }

    /// Grades `t` into the ground. Its level is cut to the low side of the pad (a fifth of the
    /// ground under it is lower) less its sink, so the terrace sinks into the hill and the riverbank below it
    /// keeps its shape; the strip's own ground cells take the graded height, and the land
    /// beyond the strip applies the same terrace in `render::surroundings_height`.
    pub fn add_terrace(
        &mut self,
        mut t: Terrace,
        ground_at: impl Fn(&Bed, f32, f32) -> f32,
    ) -> Terrace {
        let shape = Self::shape();
        let mut heights = Vec::new();
        for j in 0..=12 {
            for i in 0..=24 {
                let x = t.x0 + t.len * i as f32 / 24.0;
                let v = t.depth * j as f32 / 12.0;
                let z = shape.center_z(x) + t.side * (shape.half_width(x) + t.back + v);
                heights.push(ground_at(self, x, z));
            }
        }
        heights.sort_by(f32::total_cmp);
        t.level = heights[heights.len() / 5] - t.sink;
        for k in 0..self.nz {
            for i in 0..self.nx {
                let (x, z) = ((i as f32 + 0.5) * self.dx, (k as f32 + 0.5) * self.dx);
                let c = k * self.nx + i;
                let g = t.apply(x, z, self.ground[c]);
                self.height[c] += g - self.ground[c];
                self.ground[c] = g;
            }
        }
        self.terraces.push(t);
        t
    }

    /// Height with the rocks at a world point (bilinear): what a dropped rock lands on.
    pub fn sample_top(&self, x: f32, z: f32) -> f32 {
        self.sample_field(&self.height, x, z)
    }

    fn sample_field(&self, field: &[f32], x: f32, z: f32) -> f32 {
        let fx = (x / self.dx - 0.5).clamp(0.0, (self.nx - 1) as f32);
        let fz = (z / self.dx - 0.5).clamp(0.0, (self.nz - 1) as f32);
        let (i0, k0) = (fx as usize, fz as usize);
        let (i1, k1) = ((i0 + 1).min(self.nx - 1), (k0 + 1).min(self.nz - 1));
        let (tx, tz) = (fx - i0 as f32, fz - k0 as f32);
        let h = |i: usize, k: usize| field[k * self.nx + i];
        let a = h(i0, k0) * (1.0 - tx) + h(i1, k0) * tx;
        let b = h(i0, k1) * (1.0 - tx) + h(i1, k1) * tx;
        a * (1.0 - tz) + b * tz
    }
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// SplitMix64: small, seeded, deterministic.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// Lattice value noise in [-1, 1].
pub struct ValueNoise {
    seed: u32,
}

impl ValueNoise {
    pub fn new(seed: u32) -> Self {
        Self { seed }
    }

    fn lattice(&self, x: i32, z: i32) -> f32 {
        let mut h =
            (x as u32).wrapping_mul(0x8DA6_B343) ^ (z as u32).wrapping_mul(0xD816_3841) ^ self.seed;
        h = (h ^ (h >> 13)).wrapping_mul(0x5BD1_E995);
        h ^= h >> 15;
        (h as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    pub fn sample(&self, x: f32, z: f32) -> f32 {
        let (xi, zi) = (x.floor() as i32, z.floor() as i32);
        let (fx, fz) = (x - xi as f32, z - zi as f32);
        let (sx, sz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
        let a = self.lattice(xi, zi) + (self.lattice(xi + 1, zi) - self.lattice(xi, zi)) * sx;
        let b = self.lattice(xi, zi + 1)
            + (self.lattice(xi + 1, zi + 1) - self.lattice(xi, zi + 1)) * sx;
        a + (b - a) * sz
    }

    pub fn fbm(&self, x: f32, z: f32, octaves: u32) -> f32 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for _ in 0..octaves {
            sum += amp * self.sample(x * freq, z * freq);
            norm += amp;
            amp *= 0.5;
            freq *= 2.03;
        }
        sum / norm
    }
}
