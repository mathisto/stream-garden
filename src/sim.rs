//! Shallow-water solver on a staggered grid.
//!
//! Depth `h` lives at cell centers; velocity `u` (along x, downstream) lives on the x-faces and
//! `w` (along z, across the stream) on the z-faces. One step:
//!
//! 1. advect velocity and foam semi-Lagrangian (trace back along the flow, sample bilinearly);
//! 2. move water between cells with upwind fluxes, scaled so no cell drains below zero;
//! 3. accelerate velocity down the free-surface slope, then apply Manning bed friction;
//! 4. generate foam where the flow is supercritical or converging, and let it decay.
//!
//! The scheme follows Chentanez and Müller's real-time shallow-water work (the grid half of
//! "Raging Rapids"). The flux form keeps mass exact and captures hydraulic jumps, which give
//! the standing waves where fast shallow water meets a pool. Every pass runs row-parallel.
//!
//! 5. carry the blood fraction `blood` with the water (`update_blood`, below): in flux form, on
//!    the same scaled fluxes that move the water, so blood is conserved as exactly as water is.

use rayon::prelude::*;

use crate::bed::Bed;

pub const GRAVITY: f32 = 9.81;
/// Depth below which a cell counts as dry.
const DRY: f32 = 1e-3;
/// Velocity cap as a fraction of one cell per step, for stability.
const MAX_CFL: f32 = 0.5;
/// Manning roughness of a cobble-and-boulder bed (s/m^(1/3)): the default for [`Sim::manning_n`].
pub const MANNING_N: f32 = 0.04;
/// Turbulent mixing across the stream, as a multiple of depth times shear velocity: 0.6, the
/// middle of the 0.3 to 0.9 Fischer et al. give for natural streams ("Mixing in Inland and Coastal
/// Waters", 1979, section 5.1). The blood fraction diffuses at this rate between wet cells.
pub const BLOOD_MIXING: f32 = 0.6;

/// Foam tuning. Air is entrained where the flow goes supercritical (Froude number above about
/// one: water spilling over a step or racing through a chute) and where it piles up against
/// itself (hydraulic jumps, the bulge in front of a boulder).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoamParams {
    pub half_life: f32,
    /// Froude number where foam starts.
    pub froude_start: f32,
    pub froude_gain: f32,
    /// Convergence (1/s) where foam starts, and gain per unit beyond it.
    pub converge_start: f32,
    pub converge_gain: f32,
}

impl Default for FoamParams {
    fn default() -> Self {
        Self {
            half_life: 1.6,
            froude_start: 0.85,
            froude_gain: 0.9,
            converge_start: 2.0,
            converge_gain: 0.06,
        }
    }
}

#[derive(Clone)]
pub struct Inflow {
    /// Water-surface height held at the upstream edge.
    pub level: f32,
    /// Velocity pushed in at the upstream edge, m/s.
    pub speed: f32,
}

#[derive(Clone)]
pub struct Sim {
    pub nx: usize,
    pub nz: usize,
    pub dx: f32,
    pub bed: Vec<f32>,
    pub h: Vec<f32>,
    /// x-face velocity, (nx + 1) * nz, index `k * (nx + 1) + i`; face i sits left of cell i.
    pub u: Vec<f32>,
    /// z-face velocity, nx * (nz + 1), index `k * nx + i`; face k sits before cell row k.
    pub w: Vec<f32>,
    pub foam: Vec<f32>,
    /// Water added per cell by springs, as a depth rate (m/s).
    pub source: Vec<f32>,
    pub inflow: Inflow,
    pub foam_params: FoamParams,
    /// Manning roughness of the bed (s/m^(1/3)).
    pub manning_n: f32,
    /// Water reaching the strip's side edges runs off them, as if dry ground at the same height
    /// lay beyond. Closed, the edges are walls (the solver tests use closed basins).
    pub open_sides: bool,
    pub time: f64,
    /// Blood volume fraction per cell (0 clear water, 1 whole blood). A cell with no water holds
    /// no blood.
    pub blood: Vec<f32>,
    /// Blood fraction of the water entering at the upstream edge.
    pub blood_inflow: f32,
    /// Whole blood added per cell, as a depth rate (m/s); it adds to the water too. Only wet
    /// cells take it: blood on dry ground is the ground's business, not the river's.
    pub blood_source: Vec<f32>,
    /// Blood that crossed the edges since the start (m^3), for the conservation checks.
    pub blood_ledger: BloodLedger,
    /// The walker's legs where they stand in the water (`wade.rs`).
    pub legs: [Leg; 2],
    scratch_u: Vec<f32>,
    scratch_w: Vec<f32>,
    scratch_f: Vec<f32>,
    flux_x: Vec<f32>,
    flux_z: Vec<f32>,
    scale: Vec<f32>,
    /// Blood transport scratch: low-order (upwind plus mixing) and antidiffusive face fluxes,
    /// then per cell the low-order blood volume, Zalesak's R+ and R-, and the local bounds.
    blood_lx: Vec<f32>,
    blood_lz: Vec<f32>,
    blood_ax: Vec<f32>,
    blood_az: Vec<f32>,
    blood_cell: Vec<[f32; 5]>,
    blood_next: Vec<f32>,
}

/// A wading leg as the solver sees it (`wade.rs`): a disc where the leg meets the water, which
/// the water must flow round, moving with the leg. Faces inside it take the leg's velocity
/// (Brinkman penalization: an obstacle as a region where the flow is held to the body's
/// velocity), so a standing leg parts the current and leaves a wake, and a striding one pushes
/// water ahead of it. `on` 0 leaves the water alone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leg {
    /// Center, world x and z (the grid's frame), m.
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    /// Velocity, m/s.
    pub vx: f32,
    pub vz: f32,
    /// 0 to 1: how much of the leg is in the water (it fades as the leg lifts out).
    pub on: f32,
}

/// Foam a leg whips up, per m/s of water past it, per second: a white collar round each shin
/// in a current (tuned by eye; a 0.5 m/s current gives foam near 0.6, as a riffle's).
pub const LEG_FOAM: f32 = 0.5;

impl Leg {
    /// How much a point at `(x, z)` lies inside the leg, 0 to 1, softened over `soft` meters so
    /// a leg smaller than a cell still blocks part of it.
    #[inline]
    pub fn weight(&self, x: f32, z: f32, soft: f32) -> f32 {
        if self.on <= 0.0 {
            return 0.0;
        }
        let d = ((x - self.x).powi(2) + (z - self.z).powi(2)).sqrt();
        self.on * ((self.radius + 0.5 * soft - d) / soft).clamp(0.0, 1.0)
    }
}

/// Blood volume (m^3) that has entered and left the grid, summed over every step.
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodLedger {
    /// In through the upstream edge.
    pub inflow: f64,
    /// Out through the downstream and side edges.
    pub outflow: f64,
    /// Added by [`Sim::blood_source`] on wet cells.
    pub sources: f64,
}

/// Read-only view of the fields a pass needs, so rows can be written in parallel.
#[derive(Clone, Copy)]
struct View<'a> {
    nx: usize,
    nz: usize,
    dx: f32,
    h: &'a [f32],
    u: &'a [f32],
    w: &'a [f32],
}

impl View<'_> {
    #[inline]
    fn sample_u(&self, x: f32, z: f32) -> f32 {
        bilinear(self.u, self.nx + 1, self.nz, x, z - 0.5)
    }
    #[inline]
    fn sample_w(&self, x: f32, z: f32) -> f32 {
        bilinear(self.w, self.nx, self.nz + 1, x - 0.5, z)
    }
    #[inline]
    fn cell_velocity(&self, i: usize, k: usize) -> (f32, f32) {
        let nx = self.nx;
        (
            0.5 * (self.u[k * (nx + 1) + i] + self.u[k * (nx + 1) + i + 1]),
            0.5 * (self.w[k * nx + i] + self.w[(k + 1) * nx + i]),
        )
    }
}

impl Sim {
    pub fn new(bed: &Bed, inflow: Inflow) -> Self {
        let (nx, nz) = (bed.nx, bed.nz);
        // Start with every channel cell filled to its pool's resting level; the warm-up does the rest.
        let h = (0..nx * nz)
            .map(|c| (bed.initial_level[c] - bed.height[c]).max(0.0))
            .collect();
        Self {
            nx,
            nz,
            dx: bed.dx,
            bed: bed.height.clone(),
            h,
            u: vec![0.0; (nx + 1) * nz],
            w: vec![0.0; nx * (nz + 1)],
            foam: vec![0.0; nx * nz],
            source: vec![0.0; nx * nz],
            inflow,
            foam_params: FoamParams::default(),
            manning_n: MANNING_N,
            open_sides: true,
            time: 0.0,
            blood: vec![0.0; nx * nz],
            blood_inflow: 0.0,
            blood_source: vec![0.0; nx * nz],
            blood_ledger: BloodLedger::default(),
            legs: [Leg::default(); 2],
            blood_lx: vec![0.0; (nx + 1) * nz],
            blood_lz: vec![0.0; nx * (nz + 1)],
            blood_ax: vec![0.0; (nx + 1) * nz],
            blood_az: vec![0.0; nx * (nz + 1)],
            blood_cell: vec![[0.0; 5]; nx * nz],
            blood_next: vec![0.0; nx * nz],
            scratch_u: vec![0.0; (nx + 1) * nz],
            scratch_w: vec![0.0; nx * (nz + 1)],
            scratch_f: vec![0.0; nx * nz],
            flux_x: vec![0.0; (nx + 1) * nz],
            flux_z: vec![0.0; nx * (nz + 1)],
            scale: vec![1.0; nx * nz],
        }
    }

    fn view(&self) -> View<'_> {
        View {
            nx: self.nx,
            nz: self.nz,
            dx: self.dx,
            h: &self.h,
            u: &self.u,
            w: &self.w,
        }
    }

    /// Surface height (bed + depth) at a cell.
    #[inline]
    pub fn surface(&self, i: usize, k: usize) -> f32 {
        let c = k * self.nx + i;
        self.bed[c] + self.h[c]
    }

    /// Velocity at a cell center, averaged from its faces.
    #[inline]
    pub fn cell_velocity(&self, i: usize, k: usize) -> (f32, f32) {
        self.view().cell_velocity(i, k)
    }

    pub fn step(&mut self, dt: f32) {
        self.advect(dt);
        self.update_height(dt);
        self.update_blood(dt);
        self.update_velocity(dt);
        self.update_foam(dt);
        self.time += dt as f64;
    }

    /// Milliseconds per pass over `n` steps: advect, height, velocity, foam, blood.
    pub fn profile(&mut self, dt: f32, n: usize) -> [f32; 5] {
        let mut t = [0.0f32; 5];
        for _ in 0..n {
            let a = std::time::Instant::now();
            self.advect(dt);
            let b = std::time::Instant::now();
            self.update_height(dt);
            let c = std::time::Instant::now();
            self.update_blood(dt);
            let c2 = std::time::Instant::now();
            self.update_velocity(dt);
            let d = std::time::Instant::now();
            self.update_foam(dt);
            let e = std::time::Instant::now();
            t[0] += (b - a).as_secs_f32();
            t[1] += (c - b).as_secs_f32();
            t[2] += (d - c2).as_secs_f32();
            t[3] += (e - d).as_secs_f32();
            t[4] += (c2 - c).as_secs_f32();
        }
        t.map(|x| x * 1000.0 / n as f32)
    }

    fn advect(&mut self, dt: f32) {
        let (nx, nz) = (self.nx, self.nz);
        let s = dt / self.dx; // grid cells per (m/s)
        let v = View {
            nx,
            nz,
            dx: self.dx,
            h: &self.h,
            u: &self.u,
            w: &self.w,
        };
        let foam = &self.foam;

        self.scratch_u
            .par_chunks_mut(nx + 1)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let (x, z) = (i as f32, k as f32 + 0.5);
                    let u = v.u[k * (nx + 1) + i];
                    let w = v.sample_w(x, z);
                    *out = v.sample_u(x - u * s, z - w * s);
                }
            });
        self.scratch_w
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let (x, z) = (i as f32 + 0.5, k as f32);
                    let w = v.w[k * nx + i];
                    let u = v.sample_u(x, z);
                    *out = v.sample_w(x - u * s, z - w * s);
                }
            });
        self.scratch_f
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let (u, w) = v.cell_velocity(i, k);
                    let (x, z) = (i as f32 + 0.5, k as f32 + 0.5);
                    *out = bilinear(foam, nx, nz, x - u * s - 0.5, z - w * s - 0.5);
                }
            });
        std::mem::swap(&mut self.u, &mut self.scratch_u);
        std::mem::swap(&mut self.w, &mut self.scratch_w);
        std::mem::swap(&mut self.foam, &mut self.scratch_f);
    }

    fn update_height(&mut self, dt: f32) {
        let (nx, nz) = (self.nx, self.nz);
        let (level, speed) = (self.inflow.level, self.inflow.speed);
        let open = self.open_sides;
        let (bed, h, u, w, source) = (&self.bed, &self.h, &self.u, &self.w, &self.source);
        let blood_source = &self.blood_source;

        // Upwind volume fluxes per unit width (m^2/s), x and z faces together.
        let (flux_x, flux_z) = (&mut self.flux_x, &mut self.flux_z);
        rayon::join(
            || {
                flux_x
                    .par_chunks_mut(nx + 1)
                    .enumerate()
                    .for_each(|(k, row)| {
                        for (i, q) in row.iter_mut().enumerate() {
                            let f = k * (nx + 1) + i;
                            *q = if i == 0 {
                                let depth = (level - bed[k * nx]).max(0.0);
                                if depth > DRY { speed * depth } else { 0.0 }
                            } else if i == nx {
                                u[f].max(0.0) * h[k * nx + nx - 1]
                            } else {
                                let up = if u[f] > 0.0 {
                                    k * nx + i - 1
                                } else {
                                    k * nx + i
                                };
                                u[f] * h[up]
                            };
                        }
                    })
            },
            || {
                flux_z.par_chunks_mut(nx).enumerate().for_each(|(k, row)| {
                    for (i, q) in row.iter_mut().enumerate() {
                        let f = k * nx + i;
                        *q = if k == 0 {
                            if open { w[f].min(0.0) * h[i] } else { 0.0 }
                        } else if k == nz {
                            if open {
                                w[f].max(0.0) * h[(nz - 1) * nx + i]
                            } else {
                                0.0
                            }
                        } else {
                            let f = k * nx + i;
                            let up = if w[f] > 0.0 {
                                (k - 1) * nx + i
                            } else {
                                k * nx + i
                            };
                            w[f] * h[up]
                        };
                    }
                })
            },
        );

        // Scale each cell's outflow so it cannot drain more than it holds.
        let r = dt / self.dx;
        let (fx, fz) = (&self.flux_x, &self.flux_z);
        self.scale
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, sc) in row.iter_mut().enumerate() {
                    let out = r
                        * ((-fx[k * (nx + 1) + i]).max(0.0)
                            + fx[k * (nx + 1) + i + 1].max(0.0)
                            + (-fz[k * nx + i]).max(0.0)
                            + fz[(k + 1) * nx + i].max(0.0));
                    let c = k * nx + i;
                    *sc = if out > h[c] && out > 0.0 {
                        h[c] / out
                    } else {
                        1.0
                    };
                }
            });

        // Apply the fluxes, each scaled by the cell it drains.
        let scale = &self.scale;
        let sx = |k: usize, i: usize| scaled_x(fx, scale, nx, k, i);
        let sz = |k: usize, i: usize| scaled_z(fz, scale, nx, k, i);
        self.scratch_f
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let div = sx(k, i + 1) - sx(k, i) + sz(k + 1, i) - sz(k, i);
                    let c = k * nx + i;
                    // Blood poured into wet water adds its own volume.
                    let bs = if h[c] > DRY { blood_source[c] } else { 0.0 };
                    let nh = h[c] - r * div + (source[c] + bs) * dt;
                    *out = if nh < 1e-7 { 0.0 } else { nh };
                }
            });
        std::mem::swap(&mut self.h, &mut self.scratch_f);
    }

    /// Carries the blood with the water. The blood volume per area, `blood * h`, moves through
    /// each face with the same scaled flux that moved the water in `update_height`, so the two
    /// stay in step and a uniform fraction stays uniform. The low-order part of the flux takes the
    /// upwind cell's fraction (bounded, but it smears a thread of blood over a few cells); the
    /// high-order part takes the fraction at the face's departure point half a step back along
    /// the flow, the second-order estimate MacCormack's and Lax-Wendroff's schemes share. Zalesak's
    /// flux-corrected transport (1979) limits the difference cell by cell, so no cell leaves the
    /// range of its neighbors' old fractions: the min/max limiter of Selle et al. (2008), applied
    /// to fluxes so that the blood stays exactly conserved. Mixing across wet faces follows
    /// [`BLOOD_MIXING`]. Runs after `update_height`, which leaves the old depth in `scratch_f`.
    fn update_blood(&mut self, dt: f32) {
        let (nx, nz) = (self.nx, self.nz);
        let r = dt / self.dx;
        let s = dt / self.dx;
        let (h0, h1) = (&self.scratch_f, &self.h);
        let (fx, fz, scale) = (&self.flux_x, &self.flux_z, &self.scale);
        let c0 = &self.blood;
        let cin = self.blood_inflow;
        let mix = BLOOD_MIXING * GRAVITY.sqrt() * self.manning_n;
        let dx = self.dx;
        let v = View {
            nx,
            nz,
            dx,
            h: h0,
            u: &self.u,
            w: &self.w,
        };

        // Face fluxes, low-order and antidiffusive.
        let (lx, ax) = (&mut self.blood_lx, &mut self.blood_ax);
        lx.par_chunks_mut(nx + 1)
            .zip(ax.par_chunks_mut(nx + 1))
            .enumerate()
            .for_each(|(k, (lrow, arow))| {
                for i in 0..=nx {
                    let q = scaled_x(fx, scale, nx, k, i);
                    let (l, a) = if i == 0 {
                        (q * cin, 0.0)
                    } else if i == nx {
                        (q * c0[k * nx + nx - 1], 0.0)
                    } else {
                        let (ca, cb) = (k * nx + i - 1, k * nx + i);
                        let up = if q > 0.0 { c0[ca] } else { c0[cb] };
                        let uf = v.u[k * (nx + 1) + i];
                        let wf = v.sample_w(i as f32, k as f32 + 0.5);
                        let ho = sample_wet(c0, h0, nx, nz, i as f32 - 0.5 - 0.5 * uf * s, k as f32 - 0.5 * wf * s)
                            .unwrap_or(up);
                        (
                            q * up + mixing_flux(h0[ca], h0[cb], c0[ca], c0[cb], uf, mix, dx),
                            q * (ho - up),
                        )
                    };
                    lrow[i] = l;
                    arow[i] = a;
                }
            });
        let (lz, az) = (&mut self.blood_lz, &mut self.blood_az);
        lz.par_chunks_mut(nx)
            .zip(az.par_chunks_mut(nx))
            .enumerate()
            .for_each(|(k, (lrow, arow))| {
                for i in 0..nx {
                    let q = scaled_z(fz, scale, nx, k, i);
                    let (l, a) = if k == 0 {
                        (q * c0[i], 0.0)
                    } else if k == nz {
                        (q * c0[(nz - 1) * nx + i], 0.0)
                    } else {
                        let (ca, cb) = ((k - 1) * nx + i, k * nx + i);
                        let up = if q > 0.0 { c0[ca] } else { c0[cb] };
                        let wf = v.w[k * nx + i];
                        let uf = v.sample_u(i as f32 + 0.5, k as f32);
                        let ho = sample_wet(c0, h0, nx, nz, i as f32 - 0.5 * uf * s, k as f32 - 0.5 - 0.5 * wf * s)
                            .unwrap_or(up);
                        (
                            q * up + mixing_flux(h0[ca], h0[cb], c0[ca], c0[cb], wf, mix, dx),
                            q * (ho - up),
                        )
                    };
                    lrow[i] = l;
                    arow[i] = a;
                }
            });

        // Per cell: the low-order update, its bounds, and how much antidiffusion each may take.
        let (lx, lz, ax, az) = (&self.blood_lx, &self.blood_lz, &self.blood_ax, &self.blood_az);
        let bsrc = &self.blood_source;
        self.blood_cell
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let c = k * nx + i;
                    let (fl, fr) = (k * (nx + 1) + i, k * (nx + 1) + i + 1);
                    let (ff, fb) = (k * nx + i, (k + 1) * nx + i);
                    let bs = if h0[c] > DRY { bsrc[c] } else { 0.0 };
                    let b_low = c0[c] * h0[c] - r * (lx[fr] - lx[fl] + lz[fb] - lz[ff]) + bs * dt;
                    let hn = h1[c];
                    let c_low = if hn > 0.0 { b_low / hn } else { 0.0 };
                    let (mut lo, mut hi) = (c0[c].min(c_low), c0[c].max(c_low));
                    let mut take = |n: usize| {
                        if h0[n] > DRY {
                            lo = lo.min(c0[n]);
                            hi = hi.max(c0[n]);
                        }
                    };
                    if i > 0 {
                        take(c - 1);
                    }
                    if i + 1 < nx {
                        take(c + 1);
                    }
                    if k > 0 {
                        take(c - nx);
                    }
                    if k + 1 < nz {
                        take(c + nx);
                    }
                    let p_in = r * (ax[fl].max(0.0) - ax[fr].min(0.0) + az[ff].max(0.0) - az[fb].min(0.0));
                    let p_out = r * (ax[fr].max(0.0) - ax[fl].min(0.0) + az[fb].max(0.0) - az[ff].min(0.0));
                    let q_in = ((hi - c_low) * hn).max(0.0);
                    let q_out = ((c_low - lo) * hn).max(0.0);
                    let r_in = if p_in > 0.0 { (q_in / p_in).min(1.0) } else { 0.0 };
                    let r_out = if p_out > 0.0 { (q_out / p_out).min(1.0) } else { 0.0 };
                    *out = [b_low, r_in, r_out, lo, hi];
                }
            });

        // The limited antidiffusion, then the new fraction.
        let cell = &self.blood_cell;
        let limited = |a: f32, from: usize, to: usize| {
            // `a` > 0 carries blood from `from` to `to`.
            if a > 0.0 {
                a * cell[to][1].min(cell[from][2])
            } else {
                a * cell[from][1].min(cell[to][2])
            }
        };
        self.blood_next
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let c = k * nx + i;
                    let left = if i > 0 { limited(ax[k * (nx + 1) + i], c - 1, c) } else { 0.0 };
                    let right = if i + 1 < nx { limited(ax[k * (nx + 1) + i + 1], c, c + 1) } else { 0.0 };
                    let front = if k > 0 { limited(az[k * nx + i], c - nx, c) } else { 0.0 };
                    let back = if k + 1 < nz { limited(az[(k + 1) * nx + i], c, c + nx) } else { 0.0 };
                    let [b_low, _, _, lo, hi] = cell[c];
                    let b = b_low - r * (right - left + back - front);
                    let hn = h1[c];
                    *out = if hn > 0.0 { (b / hn).clamp(lo, hi) } else { 0.0 };
                }
            });

        // What crossed the edges, and what the sources added.
        let mut ledger = self.blood_ledger;
        let edge = dx as f64 * dt as f64;
        for k in 0..nz {
            ledger.inflow += lx[k * (nx + 1)] as f64 * edge;
            ledger.outflow += lx[k * (nx + 1) + nx] as f64 * edge;
        }
        for i in 0..nx {
            ledger.outflow += (lz[nz * nx + i] - lz[i]) as f64 * edge;
        }
        let area = (dx * dx) as f64;
        for (c, bs) in bsrc.iter().enumerate() {
            if *bs != 0.0 && h0[c] > DRY {
                ledger.sources += *bs as f64 * dt as f64 * area;
            }
        }
        std::mem::swap(&mut self.blood, &mut self.blood_next);
        self.blood_ledger = ledger;
    }

    fn update_velocity(&mut self, dt: f32) {
        let (nx, nz) = (self.nx, self.nz);
        let g = GRAVITY * dt / self.dx;
        let vmax = MAX_CFL * self.dx / dt;
        let fric = GRAVITY * self.manning_n * self.manning_n * dt;
        let (bed, h) = (&self.bed, &self.h);
        let (level, speed) = (self.inflow.level, self.inflow.speed);
        let open = self.open_sides;

        self.u
            .par_chunks_mut(nx + 1)
            .enumerate()
            .for_each(|(k, row)| {
                for i in 1..nx {
                    row[i] =
                        face_velocity(bed, h, row[i], k * nx + i - 1, k * nx + i, g, fric, vmax);
                }
                // Inflow face holds its speed; outflow face copies its neighbor so water leaves freely.
                row[0] = if level - bed[k * nx] > DRY {
                    speed
                } else {
                    0.0
                };
                row[nx] = row[nx - 1].max(0.0);
            });
        self.w.par_chunks_mut(nx).enumerate().for_each(|(k, row)| {
            if k == 0 || k == nz {
                for (i, v) in row.iter_mut().enumerate() {
                    *v = if !open {
                        0.0
                    } else if k == 0 {
                        edge_velocity(h[i], *v, -1.0, g, fric, vmax)
                    } else {
                        edge_velocity(h[(nz - 1) * nx + i], *v, 1.0, g, fric, vmax)
                    };
                }
                return;
            }
            for (i, v) in row.iter_mut().enumerate() {
                *v = face_velocity(bed, h, *v, (k - 1) * nx + i, k * nx + i, g, fric, vmax);
            }
        });
        self.hold_legs();
    }

    /// Holds the faces inside each leg to the leg's velocity (`Leg`): the same as the GPU's
    /// `velocity` pass in `swe_wade.wgsl`. Only the faces near a leg are visited.
    fn hold_legs(&mut self) {
        let (nx, nz, dx) = (self.nx, self.nz, self.dx);
        for leg in self.legs {
            if leg.on <= 0.0 {
                continue;
            }
            let reach = ((leg.radius + dx) / dx).ceil() as isize + 1;
            let (ic, kc) = ((leg.x / dx) as isize, (leg.z / dx) as isize);
            for k in (kc - reach).max(0)..(kc + reach + 1).min(nz as isize + 1) {
                for i in (ic - reach).max(0)..(ic + reach + 1).min(nx as isize + 1) {
                    let (i, k) = (i as usize, k as usize);
                    if i >= 1 && i < nx && k < nz {
                        let f = k * (nx + 1) + i;
                        let wgt = leg.weight(i as f32 * dx, (k as f32 + 0.5) * dx, dx);
                        self.u[f] += (leg.vx - self.u[f]) * wgt;
                    }
                    if i < nx && k >= 1 && k < nz {
                        let f = k * nx + i;
                        let wgt = leg.weight((i as f32 + 0.5) * dx, k as f32 * dx, dx);
                        self.w[f] += (leg.vz - self.w[f]) * wgt;
                    }
                }
            }
        }
    }

    fn update_foam(&mut self, dt: f32) {
        let (nx, nz) = (self.nx, self.nz);
        let p = self.foam_params;
        let decay = (-dt * std::f32::consts::LN_2 / p.half_life).exp();
        let v = View {
            nx,
            nz,
            dx: self.dx,
            h: &self.h,
            u: &self.u,
            w: &self.w,
        };
        let foam = &self.foam;
        let legs = self.legs;
        self.scratch_f
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let c = k * nx + i;
                    if k == 0 || k == nz - 1 || i == 0 || i == nx - 1 || v.h[c] <= DRY {
                        let f = foam[c] * decay;
                        *out = if v.h[c] <= DRY || f < 1e-4 { 0.0 } else { f };
                        continue;
                    }
                    let m = metrics(&v, i, k);
                    let mut source = p.froude_gain * (m.froude - p.froude_start).max(0.0)
                        + p.converge_gain * (m.converge - p.converge_start).max(0.0) * m.speed;
                    let (x, z) = ((i as f32 + 0.5) * v.dx, (k as f32 + 0.5) * v.dx);
                    for leg in legs {
                        let wgt = leg.weight(x, z, 2.0 * v.dx);
                        if wgt > 0.0 {
                            let (cu, cw) = v.cell_velocity(i, k);
                            let rel = ((cu - leg.vx).powi(2) + (cw - leg.vz).powi(2)).sqrt();
                            source += LEG_FOAM * rel * wgt;
                        }
                    }
                    let f = ((foam[c] + source * dt) * decay).min(1.5);
                    // Flush tiny values: decaying foam otherwise sinks into subnormal floats, which
                    // run about 100x slower on x86.
                    *out = if f < 1e-4 { 0.0 } else { f };
                }
            });
        std::mem::swap(&mut self.foam, &mut self.scratch_f);
    }

    /// Total water volume in m^3, for conservation checks.
    pub fn volume(&self) -> f32 {
        self.h.iter().sum::<f32>() * self.dx * self.dx
    }

    /// Number of wet cells outside the channel mask: water escaping its banks.
    pub fn escaped_cells(&self, channel: &[bool]) -> usize {
        self.h
            .iter()
            .zip(channel)
            .filter(|(h, inside)| **h > 0.01 && !**inside)
            .count()
    }

    /// Distribution of the flow over wet interior cells, for tuning against numbers.
    pub fn stats(&self) -> String {
        let v = self.view();
        let mut speed = Vec::new();
        let mut froude = Vec::new();
        let mut conv = Vec::new();
        let mut foam = Vec::new();
        let mut depth = Vec::new();
        for k in 1..self.nz - 1 {
            for i in 1..self.nx - 1 {
                let c = k * self.nx + i;
                if self.h[c] < 0.01 {
                    continue;
                }
                let m = metrics(&v, i, k);
                speed.push(m.speed);
                froude.push(m.froude);
                conv.push(m.converge);
                foam.push(self.foam[c]);
                depth.push(self.h[c]);
            }
        }
        let pct = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            let at = |q: f32| v[((v.len() - 1) as f32 * q) as usize];
            format!(
                "p10 {:.2} p50 {:.2} p90 {:.2} p99 {:.2} max {:.2}",
                at(0.1),
                at(0.5),
                at(0.9),
                at(0.99),
                at(1.0)
            )
        };
        let foamy = foam.iter().filter(|f| **f > 0.3).count() as f32 / foam.len().max(1) as f32;
        format!(
            "wet cells {}\n  depth   {}\n  speed   {}\n  froude  {}\n  converge {}\n  foam    {}  (>0.3 on {:.0}% of the water)",
            depth.len(),
            pct(&mut depth),
            pct(&mut speed),
            pct(&mut froude),
            pct(&mut conv),
            pct(&mut foam),
            foamy * 100.0,
        )
    }
}

struct Metrics {
    speed: f32,
    froude: f32,
    /// Negative divergence of velocity, 1/s.
    converge: f32,
}

#[inline]
fn metrics(v: &View, i: usize, k: usize) -> Metrics {
    let nx = v.nx;
    let c = k * nx + i;
    let (u, w) = v.cell_velocity(i, k);
    let speed = (u * u + w * w).sqrt();
    let du = v.u[k * (nx + 1) + i + 1] - v.u[k * (nx + 1) + i];
    let dw = v.w[(k + 1) * nx + i] - v.w[k * nx + i];
    Metrics {
        speed,
        froude: speed / (GRAVITY * v.h[c].max(0.01)).sqrt(),
        converge: (-(du + dw) / v.dx).max(0.0),
    }
}

/// The water flux through x-face `i` of row `k` after `update_height` scaled it by the cell it
/// drains (m^2/s).
#[inline]
fn scaled_x(fx: &[f32], scale: &[f32], nx: usize, k: usize, i: usize) -> f32 {
    let q = fx[k * (nx + 1) + i];
    if i == 0 {
        q
    } else if q > 0.0 {
        q * scale[k * nx + i - 1]
    } else if i < nx {
        q * scale[k * nx + i]
    } else {
        q
    }
}

/// The scaled water flux through z-face `k` of column `i` (m^2/s).
#[inline]
fn scaled_z(fz: &[f32], scale: &[f32], nx: usize, k: usize, i: usize) -> f32 {
    let q = fz[k * nx + i];
    if q > 0.0 {
        q * scale[(k - 1) * nx + i]
    } else if q < 0.0 {
        q * scale[k * nx + i]
    } else {
        0.0
    }
}

/// Turbulent mixing of blood through a face between cells `a` and `b` (blood volume per unit
/// width, m^2/s, positive toward `b`): diffusivity `BLOOD_MIXING` times depth times the shear
/// velocity, u* = sqrt(g) n |v| / h^(1/6) by Manning's law; `mix` is the first three factors.
/// Wet faces only.
#[inline]
pub(crate) fn mixing_flux(ha: f32, hb: f32, ca: f32, cb: f32, v: f32, mix: f32, dx: f32) -> f32 {
    if ha <= DRY || hb <= DRY {
        return 0.0;
    }
    let h = ha.min(hb);
    let eps = mix * v.abs() * h / h.powf(1.0 / 6.0);
    -eps * h * (cb - ca) / dx
}

/// Bilinear sample of the blood fraction at fractional cell index (x, z), from wet cells only;
/// `None` where all four are dry.
#[inline]
fn sample_wet(c: &[f32], h: &[f32], nx: usize, nz: usize, x: f32, z: f32) -> Option<f32> {
    let x = x.clamp(0.0, (nx - 1) as f32);
    let z = z.clamp(0.0, (nz - 1) as f32);
    let (x0, z0) = (x as usize, z as usize);
    let (x1, z1) = ((x0 + 1).min(nx - 1), (z0 + 1).min(nz - 1));
    let (fx, fz) = (x - x0 as f32, z - z0 as f32);
    let mut sum = 0.0;
    let mut weight = 0.0;
    for (cell, w) in [
        (z0 * nx + x0, (1.0 - fx) * (1.0 - fz)),
        (z0 * nx + x1, fx * (1.0 - fz)),
        (z1 * nx + x0, (1.0 - fx) * fz),
        (z1 * nx + x1, fx * fz),
    ] {
        if h[cell] > DRY {
            sum += w * c[cell];
            weight += w;
        }
    }
    (weight > 1e-6).then(|| sum / weight)
}

/// New velocity on the face between cells `a` (lower index) and `b`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn face_velocity(
    bed: &[f32],
    h: &[f32],
    v: f32,
    a: usize,
    b: usize,
    g: f32,
    fric: f32,
    vmax: f32,
) -> f32 {
    let (ha, hb) = (h[a], h[b]);
    let (sa, sb) = (bed[a] + ha, bed[b] + hb);
    // No flow between two dry cells, or out of a dry cell up onto higher ground.
    if (ha <= DRY && hb <= DRY) || (ha <= DRY && sa < bed[b]) || (hb <= DRY && sb < bed[a]) {
        return 0.0;
    }
    let mut v = v - g * (sb - sa);
    // Implicit Manning friction: dv/dt = -g n^2 |v| v / h^(4/3).
    let hf = (0.5 * (ha + hb)).max(0.02);
    v /= 1.0 + fric * v.abs() / (hf * hf.cbrt());
    if v.abs() < 1e-6 {
        0.0
    } else {
        v.clamp(-vmax, vmax)
    }
}

/// New velocity on an open side edge. Past the edge lies dry ground at the edge cell's own bed
/// height, so the edge cell's water runs off it, pointing outward (`out` is +1 or -1) only.
#[inline]
fn edge_velocity(h: f32, v: f32, out: f32, g: f32, fric: f32, vmax: f32) -> f32 {
    if h <= DRY {
        return 0.0;
    }
    let mut v = v + out * g * h;
    let hf = (0.5 * h).max(0.02);
    v /= 1.0 + fric * v.abs() / (hf * hf.cbrt());
    let v = if out > 0.0 { v.max(0.0) } else { v.min(0.0) };
    v.clamp(-vmax, vmax)
}

/// Bilinear sample of a row-major field of `w * h` values at fractional index (x, z), clamped
/// to the edges.
#[inline]
fn bilinear(field: &[f32], w: usize, h: usize, x: f32, z: f32) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f32);
    let z = z.clamp(0.0, (h - 1) as f32);
    let (x0, z0) = (x as usize, z as usize);
    let (x1, z1) = ((x0 + 1).min(w - 1), (z0 + 1).min(h - 1));
    let (fx, fz) = (x - x0 as f32, z - z0 as f32);
    let a = field[z0 * w + x0] * (1.0 - fx) + field[z0 * w + x1] * fx;
    let b = field[z1 * w + x0] * (1.0 - fx) + field[z1 * w + x1] * fx;
    a * (1.0 - fz) + b * fz
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bed::Bed;

    #[test]
    fn still_water_in_a_closed_basin_stays_still_and_conserves_volume() {
        let bed = Bed::flat_basin(64, 32, 0.1);
        let mut sim = Sim::new(
            &bed,
            Inflow {
                level: -1.0,
                speed: 0.0,
            },
        );
        sim.open_sides = false;
        let v0 = sim.volume();
        for _ in 0..600 {
            sim.step(1.0 / 240.0);
        }
        let vmax = sim
            .u
            .iter()
            .chain(&sim.w)
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(vmax < 1e-4, "still water started moving: {vmax}");
        assert!((sim.volume() - v0).abs() / v0 < 1e-4);
    }

    #[test]
    fn dam_break_spreads_without_losing_water() {
        let mut bed = Bed::flat_basin(64, 32, 0.1);
        for k in 0..32 {
            for i in 0..64 {
                bed.initial_level[k * 64 + i] = if i < 20 { 0.5 } else { 0.05 };
            }
        }
        let mut sim = Sim::new(
            &bed,
            Inflow {
                level: -1.0,
                speed: 0.0,
            },
        );
        sim.open_sides = false;
        let v0 = sim.volume();
        for _ in 0..480 {
            sim.step(1.0 / 240.0);
        }
        assert!(sim.h.iter().all(|h| h.is_finite() && *h >= 0.0));
        assert!((sim.volume() - v0).abs() / v0 < 1e-3, "volume drifted");
        // The wave has reached the far half of the basin.
        assert!(sim.h[16 * 64 + 40] > 0.08);
    }

    /// A dam break in a closed basin, the blood laid out by `blood_at`.
    fn bloody_dam_break(blood_at: impl Fn(usize, usize) -> f32) -> Sim {
        let mut bed = Bed::flat_basin(64, 32, 0.1);
        for k in 0..32 {
            for i in 0..64 {
                bed.initial_level[k * 64 + i] = if i < 20 { 0.5 } else { 0.05 };
            }
        }
        let mut sim = Sim::new(
            &bed,
            Inflow {
                level: -1.0,
                speed: 0.0,
            },
        );
        sim.open_sides = false;
        for k in 0..32 {
            for i in 0..64 {
                sim.blood[k * 64 + i] = blood_at(i, k);
            }
        }
        sim
    }

    fn blood_volume(sim: &Sim) -> f64 {
        sim.blood
            .iter()
            .zip(&sim.h)
            .map(|(c, h)| (*c * *h) as f64)
            .sum::<f64>()
            * (sim.dx * sim.dx) as f64
    }

    /// Blood sloshing with the dam break neither appears nor disappears: total blood drifts no
    /// more than the water's own volume does, in relative terms, plus float rounding.
    #[test]
    fn blood_is_conserved_in_a_closed_basin() {
        let mut sim = bloody_dam_break(|i, k| {
            if (8..18).contains(&i) && (10..22).contains(&k) {
                2e-3
            } else {
                0.0
            }
        });
        let (b0, v0) = (blood_volume(&sim), sim.volume() as f64);
        for _ in 0..480 {
            sim.step(1.0 / 240.0);
        }
        let blood = (blood_volume(&sim) - b0).abs() / b0;
        let water = (sim.volume() as f64 - v0).abs() / v0;
        println!("closed basin: blood drift {blood:.2e}, water drift {water:.2e}");
        assert!(blood < water.max(1e-5), "blood drifted {blood:.2e}");
        // It has moved: the blob spread downstream with the wave.
        assert!(sim.blood[16 * 64 + 30] > 0.0);
    }

    /// The limiter keeps every cell within the range the field started in: stripes of 2e-3 and
    /// 8e-3 stirred by a dam break never go below or above.
    #[test]
    fn blood_limiter_makes_no_new_extrema() {
        let mut sim = bloody_dam_break(|i, k| if (i / 3 + k / 5) % 2 == 0 { 2e-3 } else { 8e-3 });
        for _ in 0..480 {
            sim.step(1.0 / 240.0);
            let (lo, hi) = sim
                .blood
                .iter()
                .zip(&sim.h)
                .filter(|(_, h)| **h > 0.0)
                .fold((f32::MAX, f32::MIN), |(lo, hi), (c, _)| (lo.min(*c), hi.max(*c)));
            assert!(lo >= 2e-3 * (1.0 - 1e-5) && hi <= 8e-3 * (1.0 + 1e-5), "range {lo:e}..{hi:e}");
        }
    }

    fn real_river() -> Sim {
        let bed = Bed::step_pool(crate::SEED);
        Sim::new(
            &bed,
            Inflow {
                level: bed.inflow_level,
                speed: 0.9,
            },
        )
    }

    /// With no blood coming in, the river's fraction stays exactly zero everywhere.
    #[test]
    fn clear_water_stays_exactly_clear() {
        let mut sim = real_river();
        for _ in 0..240 {
            sim.step(1.0 / 120.0);
        }
        assert!(sim.blood.iter().all(|c| *c == 0.0));
    }

    /// In the open river, the blood present equals what came in through the inlet and a source
    /// less what left, and no cell carries more than whole blood or less than none.
    #[test]
    fn river_blood_is_accounted_for() {
        let mut sim = real_river();
        sim.blood_inflow = 2e-3;
        let at = bevy::math::Vec2::new(6.0, Bed::shape().center_z(6.0));
        sim.blood_source = crate::blood::river_field(&sim, &[(at, 0.1)]);
        for _ in 0..600 {
            sim.step(1.0 / 120.0);
        }
        let l = sim.blood_ledger;
        let moved = l.inflow + l.sources;
        let err = (blood_volume(&sim) - (moved - l.outflow)).abs() / moved;
        println!(
            "river: in {:.3e} sources {:.3e} out {:.3e} present {:.3e}, unaccounted {err:.2e}",
            l.inflow,
            l.sources,
            l.outflow,
            blood_volume(&sim)
        );
        assert!(l.sources > 0.0 && l.inflow > 0.0);
        assert!(err < 1e-4, "unaccounted blood {err:.2e}");
        assert!(sim.blood.iter().all(|c| (0.0..=1.0).contains(c)));
    }

    /// Why the blood moves in flux form: the semi-Lagrangian MacCormack scheme with Selle's
    /// clamp, run on the same dam break, loses or gains blood by far more than the flux form
    /// (it advects the fraction, not the volume, and its clamp and back-traces are not
    /// conservative).
    #[test]
    fn semi_lagrangian_maccormack_does_not_conserve() {
        let blob = |i: usize, k: usize| {
            if (8..18).contains(&i) && (10..22).contains(&k) {
                2e-3
            } else {
                0.0
            }
        };
        let mut sim = bloody_dam_break(blob);
        let mut c: Vec<f32> = sim.blood.clone();
        let b0 = blood_volume(&sim);
        let (nx, nz) = (sim.nx, sim.nz);
        for _ in 0..480 {
            let dt = 1.0 / 240.0;
            let s = dt / sim.dx;
            let vel: Vec<(f32, f32)> = (0..nz)
                .flat_map(|k| (0..nx).map(move |i| (i, k)))
                .map(|(i, k)| sim.cell_velocity(i, k))
                .collect();
            let trace = |f: &[f32], dir: f32| -> Vec<f32> {
                (0..nx * nz)
                    .map(|cell| {
                        let (i, k) = (cell % nx, cell / nx);
                        let (u, w) = vel[cell];
                        bilinear(f, nx, nz, i as f32 - dir * u * s, k as f32 - dir * w * s)
                    })
                    .collect()
            };
            let fwd = trace(&c, 1.0);
            let back = trace(&fwd, -1.0);
            c = (0..nx * nz)
                .map(|cell| {
                    let (i, k) = (cell % nx, cell / nx);
                    let (u, w) = vel[cell];
                    let (x, z) = (
                        (i as f32 - u * s).clamp(0.0, (nx - 1) as f32),
                        (k as f32 - w * s).clamp(0.0, (nz - 1) as f32),
                    );
                    let (x0, z0) = (x as usize, z as usize);
                    let (x1, z1) = ((x0 + 1).min(nx - 1), (z0 + 1).min(nz - 1));
                    let taps = [c[z0 * nx + x0], c[z0 * nx + x1], c[z1 * nx + x0], c[z1 * nx + x1]];
                    let lo = taps.iter().cloned().fold(f32::MAX, f32::min);
                    let hi = taps.iter().cloned().fold(f32::MIN, f32::max);
                    (fwd[cell] + 0.5 * (c[cell] - back[cell])).clamp(lo, hi)
                })
                .collect();
            sim.step(dt);
        }
        let flux_form = (blood_volume(&sim) - b0).abs() / b0;
        sim.blood = c;
        let sl = (blood_volume(&sim) - b0).abs() / b0;
        println!("dam break: flux form drift {flux_form:.2e}, semi-Lagrangian MacCormack drift {sl:.2e}");
        assert!(sl > 100.0 * flux_form.max(1e-7));
    }
}
