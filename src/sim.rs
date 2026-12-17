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

use rayon::prelude::*;

use crate::bed::Bed;

pub const GRAVITY: f32 = 9.81;
/// Depth below which a cell counts as dry.
const DRY: f32 = 1e-3;
/// Velocity cap as a fraction of one cell per step, for stability.
const MAX_CFL: f32 = 0.5;
/// Manning roughness of a cobble-and-boulder bed (s/m^(1/3)): the default for [`Sim::manning_n`].
pub const MANNING_N: f32 = 0.04;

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
    scratch_u: Vec<f32>,
    scratch_w: Vec<f32>,
    scratch_f: Vec<f32>,
    flux_x: Vec<f32>,
    flux_z: Vec<f32>,
    scale: Vec<f32>,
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
        self.update_velocity(dt);
        self.update_foam(dt);
        self.time += dt as f64;
    }

    /// Milliseconds per pass over `n` steps: advect, height, velocity, foam.
    pub fn profile(&mut self, dt: f32, n: usize) -> [f32; 4] {
        let mut t = [0.0f32; 4];
        for _ in 0..n {
            let a = std::time::Instant::now();
            self.advect(dt);
            let b = std::time::Instant::now();
            self.update_height(dt);
            let c = std::time::Instant::now();
            self.update_velocity(dt);
            let d = std::time::Instant::now();
            self.update_foam(dt);
            let e = std::time::Instant::now();
            t[0] += (b - a).as_secs_f32();
            t[1] += (c - b).as_secs_f32();
            t[2] += (d - c).as_secs_f32();
            t[3] += (e - d).as_secs_f32();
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
        let sx = |k: usize, i: usize| {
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
        };
        let sz = |k: usize, i: usize| {
            let q = fz[k * nx + i];
            if q > 0.0 {
                q * scale[(k - 1) * nx + i]
            } else if q < 0.0 {
                q * scale[k * nx + i]
            } else {
                0.0
            }
        };
        self.scratch_f
            .par_chunks_mut(nx)
            .enumerate()
            .for_each(|(k, row)| {
                for (i, out) in row.iter_mut().enumerate() {
                    let div = sx(k, i + 1) - sx(k, i) + sz(k + 1, i) - sz(k, i);
                    let nh = h[k * nx + i] - r * div + source[k * nx + i] * dt;
                    *out = if nh < 1e-7 { 0.0 } else { nh };
                }
            });
        std::mem::swap(&mut self.h, &mut self.scratch_f);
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
                    let source = p.froude_gain * (m.froude - p.froude_start).max(0.0)
                        + p.converge_gain * (m.converge - p.converge_start).max(0.0) * m.speed;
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
}
