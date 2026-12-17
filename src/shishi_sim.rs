//! The shishi-odoshi's physics, with no Bevy in it: a rigid rocker about its pivot with the water
//! inside it as a 1D shallow-water model along the tube axis. `shishi.rs` steps it and draws it.
//!
//! * **The rocker.** One degree of freedom, the angle `a` (radians, mouth up positive). Gravity acts
//!   on the bamboo (a uniform tube plus a lumped tail weight) and on every cell of water; the
//!   moment of inertia follows the water as it runs along the tube, and the Coriolis-like term
//!   `-w dI/dt` from water moving toward or away from the pivot is kept (angular momentum of the
//!   tube plus its water is conserved between impulses). The tail strikes the stone at `REST`
//!   and the mouth meets its stop at `TIPPED`, each with a restitution below one.
//! * **The water.** Saint-Venant equations for a round pipe of inner radius `RI`, in the tube's own
//!   frame: area `A` and discharge `Q` per cell, hydrostatic pressure of the circular section
//!   (`I1`), and the rotating frame folded into a potential `zb` (gravity along the axis, the
//!   centrifugal term `w^2 s`, and a normal gravity `g cos a` plus the smoothed `alpha s`).
//!   Above the crown a Preissmann slot keeps the pipe's pressurized state well posed (a tilted
//!   tube holds 0.3 m of water over its closed end, far above the 5.6 cm crown). The numerical
//!   flux is HLL with Audusse hydrostatic reconstruction, so a lake at rest stays at rest on any
//!   slope and a dry cell is handled. The closed tail is a wall; the mouth is a free overfall:
//!   the larger of the weir discharge of the head at the lip and the outflow the last cell
//!   already carries.
//! * **The feed.** The spout's jet is ballistic; it enters the tube only while the opening is
//!   under it (`jet_enter`), otherwise it falls into the pond.
//!
//! Everything is in meters, kilograms and seconds, in `f64`, stepped at the fixed `DT`.

// The cell loops index several parallel arrays at once; iterators would only obscure them.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::PI;
use std::sync::OnceLock;

pub const G: f64 = 9.81;
const RHO: f64 = 1000.0;

/// Tube geometry, from `tools/blender/shishiodoshi.py`: a culm 9 cm across with an 8 mm wall, the
/// tail's end at -0.34 along the axis from the pivot, and the open end cut on a long bias (slant
/// 4.4) that crosses the axis at 0.50.
pub const RO: f64 = 0.045;
pub const RI: f64 = 0.037;
const D: f64 = 2.0 * RI;
const AF: f64 = PI * RI * RI;
pub const PIVOT_Y: f64 = 0.45;
pub const TAIL: f64 = -0.34;
pub const MOUTH: f64 = 0.50;
/// The water's cells run from the septum's face (the node 8 cm ahead of the pivot that closes the
/// chamber, as in a real sozu) to the lower lip, where the bore's floor ends: `MOUTH + 4.4 RI`.
pub const S0: f64 = 0.092;
pub const S1: f64 = 0.663;
/// Where the roof ends, `MOUTH - 4.4 RI`: from here to `S1` the top of the bore is open, the
/// scoop the water is seen through.
pub const S_OPEN: f64 = 0.337;
pub const N: usize = 48;
pub const DX: f64 = (S1 - S0) / N as f64;

pub const REST: f64 = 20.0 * PI / 180.0;
pub const TIPPED: f64 = -32.0 * PI / 180.0;
/// The spout's mouth in the frame (x, y up, z).
pub const SPOUT: [f64; 3] = [0.55, 0.78, 0.03];

/// The Preissmann slot: waves in the pressurized tube travel at this speed, m/s. A real pipe's
/// acoustic speed is far higher; the slow, sloshing motions that matter here do not care.
const SLOT_C: f64 = 6.0;
const TS: f64 = G * AF / (SLOT_C * SLOT_C);
/// The cut face's rim: a film thinner than this does not spill over the lip, m.
const LIP_CREST: f64 = 0.003;
/// Discharge coefficient of the free overfall at the lip.
const CD: f64 = 0.9;
/// Bamboo: density of the culm wall (630 kg/m^3 in the literature, 650 with the nodes' septa).
const RHO_BAMBOO: f64 = 650.0;
/// Nodes, septa and lashing over the plain wall's mass.
const NODE_FACTOR: f64 = 1.1;
const TUBE_LEN: f64 = 0.84;
const TUBE_COM: f64 = 0.08;
/// The weight at the closed tail: a solid node, its lashing and the stone-heavy tail.
pub const TAIL_MASS: f64 = 0.9;
const TAIL_ARM: f64 = -0.30;
/// Pivot friction, N m s/rad.
const PIVOT_DAMP: f64 = 0.05;
/// How much of its approach speed the rocker keeps off the stone and off the stop.
const E_STONE: f64 = 0.25;
const E_STOP: f64 = 0.15;
/// Mean inflow of the spout, m^3/s, and the jet's exit velocity (the kakehi slopes down at 11
/// degrees toward the mouth; the water leaves its open end slower than the 0.5 m/s it runs at in
/// the pipe, because the stream thins and drops as it clears the lip).
pub const Q_IN: f64 = 7.0e-5;
pub const JET_V: [f64; 3] = [0.25, -0.06, -0.15];
/// The fixed sub-step, seconds. The fastest wave is the slot's, 6 m/s: Courant number 0.29.
pub const DT: f64 = 1.0e-3;

// ---- The round pipe -------------------------------------------------------------------------

fn seg(h: f64) -> f64 {
    let h = h.clamp(0.0, D);
    RI * RI * ((RI - h) / RI).clamp(-1.0, 1.0).acos()
        - (RI - h) * (2.0 * RI * h - h * h).max(0.0).sqrt()
}

fn width(h: f64) -> f64 {
    let h = h.clamp(0.0, D);
    2.0 * (h * (D - h)).max(0.0).sqrt()
}

/// Hydrostatic pressure force over rho g: `A (h - R) + T^3 / 12`, the first moment of the wet area
/// about the free surface.
fn i1c(h: f64) -> f64 {
    let h = h.clamp(0.0, D);
    seg(h) * (h - RI) + width(h).powi(3) / 12.0
}

fn area(h: f64) -> f64 {
    if h <= D { seg(h) } else { AF + TS * (h - D) }
}

fn i1(h: f64) -> f64 {
    if h <= D {
        i1c(h)
    } else {
        i1c(D) + AF * (h - D) + TS * (h - D) * (h - D) / 2.0
    }
}

fn top_width(h: f64) -> f64 {
    if h <= D { width(h).max(1e-3) } else { TS }
}

struct Tables {
    hs: Vec<f64>,
    areas: Vec<f64>,
    weir: Vec<f64>,
}

const WEIR_STEP: f64 = 0.001;

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut hs: Vec<f64> = (0..1200).map(|i| D * i as f64 / 1199.0).collect();
        hs.extend((1..=800).map(|i| D + 0.8 * i as f64 / 800.0));
        let areas = hs.iter().map(|&h| area(h)).collect();
        // Discharge over the lip at head h: Cd sqrt(2g) * integral of width(y) sqrt(h - y) dy up to
        // the crown. The same formula carries on as an orifice when the head tops the crown.
        let weir = (0..=600)
            .map(|k| {
                let h = k as f64 * WEIR_STEP;
                if h <= 1e-5 {
                    return 0.0;
                }
                let top = h.min(D);
                let n = 400;
                let mut sum = 0.0;
                for i in 0..n {
                    let (y0, y1) = (top * i as f64 / n as f64, top * (i + 1) as f64 / n as f64);
                    let f = |y: f64| width(y) * (h - y).max(0.0).sqrt();
                    sum += 0.5 * (f(y0) + f(y1)) * (y1 - y0);
                }
                CD * (2.0 * G).sqrt() * sum
            })
            .collect();
        Tables { hs, areas, weir }
    })
}

/// Depth for a wetted area, by the table.
fn h_of_a(a: f64) -> f64 {
    let t = tables();
    if a <= 0.0 {
        return 0.0;
    }
    let i = t.areas.partition_point(|&x| x < a);
    if i == 0 {
        return 0.0;
    }
    if i >= t.areas.len() {
        return *t.hs.last().unwrap();
    }
    let (a0, a1) = (t.areas[i - 1], t.areas[i]);
    let f = (a - a0) / (a1 - a0).max(1e-18);
    t.hs[i - 1] + f * (t.hs[i] - t.hs[i - 1])
}

fn weir_q(h: f64) -> f64 {
    let t = tables();
    let x = (h / WEIR_STEP).clamp(0.0, 599.999);
    let i = x as usize;
    t.weir[i] + (x - i as f64) * (t.weir[i + 1] - t.weir[i])
}

/// Distance of the wet area's centroid below the pipe's axis (zero when the pipe is full).
fn centroid_below_axis(h: f64, a: f64) -> f64 {
    if h > D || a < 1e-7 {
        0.0
    } else {
        width(h).powi(3) / (12.0 * a)
    }
}

// ---- The feed -------------------------------------------------------------------------------

/// The spout's flow at simulation time `t`, m^3/s: a slow unevenness so no two cycles match.
pub fn inflow(t: f64) -> f64 {
    Q_IN * (1.0 + 0.08 * (0.37 * t).sin() + 0.05 * (0.91 * t + 1.3).sin())
}

/// Where the jet comes down: `Tube(s)` along the axis from the pivot, or the pond.
#[derive(Clone, Copy, Debug)]
pub enum Landing {
    /// Distance along the axis from the pivot, and the jet's velocity along the axis there.
    Tube(f64, f64),
    /// The frame-local x and z where it meets the water.
    Pond(f64, f64),
}

/// The jet's path: its landing and the time it takes to get there, for the rocker at angle `a` and
/// the pond surface `water_y` in the frame. The jet enters the tube when it crosses the tube's top
/// (`n = RO` in the tube's frame) inside the open mouth and clear of the walls.
pub fn jet_path(a: f64, water_y: f64) -> (Landing, f64) {
    let (sa, ca) = a.sin_cos();
    let px0 = SPOUT[0];
    let py0 = SPOUT[1] - PIVOT_Y;
    let (vx, vy) = (JET_V[0], JET_V[1]);
    let c2 = -0.5 * G * ca;
    let c1 = -vx * sa + vy * ca;
    let c0 = -px0 * sa + py0 * ca - RO;
    let disc = c1 * c1 - 4.0 * c2 * c0;
    if c2 < -1e-6 && disc >= 0.0 {
        let t = (-c1 - disc.sqrt()) / (2.0 * c2);
        if t > 0.0 {
            let (px, py) = (px0 + vx * t, py0 + vy * t - 0.5 * G * t * t);
            let s = px * ca + py * sa;
            let z = SPOUT[2] + JET_V[2] * t;
            if (S_OPEN..=S1).contains(&s) && z.abs() <= RI - 0.004 {
                let u = vx * ca + (vy - G * t) * sa;
                return (Landing::Tube(s, u), t);
            }
        }
    }
    // Otherwise it falls to the pond.
    let dy = SPOUT[1] - water_y;
    let t = (vy + (vy * vy + 2.0 * G * dy).sqrt()) / G;
    (
        Landing::Pond(SPOUT[0] + JET_V[0] * t, SPOUT[2] + JET_V[2] * t),
        t,
    )
}

/// What a sub-step struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// The tail on the stone, with the speed of the tail's end, m/s.
    Stone(f64),
    /// The mouth side on its stop.
    Stop(f64),
}

pub struct Sim {
    pub a: f64,
    pub w: f64,
    alpha_f: f64,
    area: [f64; N],
    disc: [f64; N],
    pub t: f64,
    pub vol_in: f64,
    pub vol_out: f64,
    /// The outflow over the lip at the last sub-step, m^3/s.
    pub q_out: f64,
    /// The inflow into the tube at the last sub-step, m^3/s.
    pub q_in: f64,
    /// Net torque of gravity at the last sub-step, N m (positive holds the tail down).
    pub torque: f64,
    tube_mass: f64,
    inertia: f64,
}

pub fn cell_s(i: usize) -> f64 {
    S0 + (i as f64 + 0.5) * DX
}

impl Default for Sim {
    fn default() -> Self {
        Self::new()
    }
}

impl Sim {
    pub fn new() -> Self {
        let wall = PI * (RO * RO - RI * RI);
        let tube_mass = TUBE_LEN * wall * RHO_BAMBOO * NODE_FACTOR;
        let inertia = tube_mass
            * (TUBE_LEN * TUBE_LEN / 12.0 + TUBE_COM * TUBE_COM + (RO * RO + RI * RI) / 4.0)
            + TAIL_MASS * TAIL_ARM * TAIL_ARM;
        Self {
            a: REST,
            w: 0.0,
            alpha_f: 0.0,
            area: [0.0; N],
            disc: [0.0; N],
            t: 0.0,
            vol_in: 0.0,
            vol_out: 0.0,
            q_out: 0.0,
            q_in: 0.0,
            torque: 0.0,
            tube_mass,
            inertia,
        }
    }

    /// Volume of water in the tube, m^3.
    #[cfg(test)]
    pub fn volume(&self) -> f64 {
        self.area.iter().sum::<f64>() * DX
    }

    /// Water depth in cell `i`, meters, measured across the tube from its floor.
    pub fn depth(&self, i: usize) -> f64 {
        h_of_a(self.area[i])
    }

    /// Discharge through cell `i`, m^3/s, positive toward the mouth.
    #[cfg(test)]
    pub fn discharge(&self, i: usize) -> f64 {
        self.disc[i]
    }

    /// Wetted area of cell `i`.
    pub fn wet_area(&self, i: usize) -> f64 {
        self.area[i]
    }

    /// Width of the water surface at depth `h`.
    pub fn surface_width(h: f64) -> f64 {
        width(h)
    }

    /// Advance by `DT`, feeding the jet in if it is over the mouth. Returns what the rocker struck.
    pub fn tick(&mut self) -> Option<Hit> {
        let jet = match jet_path(self.a, -10.0) {
            (Landing::Tube(s, u), _) => Some((s, u)),
            _ => None,
        };
        self.step(DT, inflow(self.t), jet)
    }

    /// One explicit step: the water by HLL with hydrostatic reconstruction, then the rocker.
    pub fn step(&mut self, dt: f64, q_in_total: f64, jet: Option<(f64, f64)>) -> Option<Hit> {
        let (sa, ca) = self.a.sin_cos();
        let w = self.w;
        let mut gn = [0.0; N];
        let mut zb = [0.0; N];
        let mut h = [0.0; N];
        let mut u = [0.0; N];
        for i in 0..N {
            let s = cell_s(i);
            gn[i] = (G * ca + self.alpha_f * s).clamp(0.3 * G, 2.5 * G);
            zb[i] = (G * sa * s - w * w * s * s / 2.0) / gn[i];
            h[i] = h_of_a(self.area[i]);
            u[i] = if self.area[i] > 1e-6 {
                (self.disc[i] / self.area[i]).clamp(-6.0, 6.0)
            } else {
                0.0
            };
        }
        // Face fluxes: interfaces 1..N-1 are between cells; 0 is the wall, N the lip.
        let mut fa = [0.0; N + 1];
        let mut fq_right = [0.0; N]; // momentum flux at each cell's right face
        let mut fq_left = [0.0; N];
        for k in 0..N - 1 {
            let gi = 0.5 * (gn[k] + gn[k + 1]);
            let zm = zb[k].max(zb[k + 1]);
            let hls = (h[k] + zb[k] - zm).max(0.0);
            let hrs = (h[k + 1] + zb[k + 1] - zm).max(0.0);
            let al = if hls > 1e-9 { area(hls) } else { 0.0 };
            let ar = if hrs > 1e-9 { area(hrs) } else { 0.0 };
            let (ul, ur) = (u[k], u[k + 1]);
            let (ql, qr) = (ul * al, ur * ar);
            let cl = if al > 0.0 {
                (gi * al / top_width(hls)).sqrt()
            } else {
                0.0
            };
            let cr = if ar > 0.0 {
                (gi * ar / top_width(hrs)).sqrt()
            } else {
                0.0
            };
            let sl = (ul - cl).min(ur - cr);
            let sr = (ul + cl).max(ur + cr);
            let (fal, far) = (ql, qr);
            let fql = ql * ul + gi * i1(hls);
            let fqr = qr * ur + gi * i1(hrs);
            let (fa_k, fq_k) = if sl >= 0.0 {
                (fal, fql)
            } else if sr <= 0.0 {
                (far, fqr)
            } else {
                let d = sr - sl;
                (
                    (sr * fal - sl * far + sl * sr * (ar - al)) / d,
                    (sr * fql - sl * fqr + sl * sr * (qr - ql)) / d,
                )
            };
            fa[k + 1] = fa_k;
            fq_right[k] = fq_k + gi * (i1(h[k]) - i1(hls));
            fq_left[k + 1] = fq_k + gi * (i1(h[k + 1]) - i1(hrs));
        }
        // The closed tail: pressure only.
        fq_left[0] = gn[0] * i1(h[0]);
        // The lip: the head over the floor's end drives a free overfall.
        let carried = u[N - 1].max(0.0) * self.area[N - 1];
        let mut q_out = weir_q((h[N - 1] - LIP_CREST).max(0.0)).max(carried);
        q_out = q_out.min(self.area[N - 1] * DX / dt * 0.5);
        fa[N] = q_out;
        fq_right[N - 1] = if q_out > 0.0 {
            q_out * q_out / self.area[N - 1].max(1e-6)
        } else {
            0.0
        };

        let mut d_area = [0.0; N];
        let mut d_disc = [0.0; N];
        for i in 0..N {
            d_area[i] = -(fa[i + 1] - fa[i]) / DX;
            d_disc[i] = -(fq_right[i] - fq_left[i]) / DX;
        }
        // The jet.
        let mut q_in = 0.0;
        let mut s_in = 0.0;
        if let Some((s, u)) = jet
            && (S0..=S1).contains(&s)
        {
            let k = (((s - S0) / DX) as usize).min(N - 1);
            d_area[k] += q_in_total / DX;
            d_disc[k] += q_in_total * u / DX;
            q_in = q_in_total;
            s_in = s;
        }
        let drag = (-dt * 0.8).exp();
        let mut new_area = [0.0; N];
        let mut new_disc = [0.0; N];
        for i in 0..N {
            new_area[i] = (self.area[i] + dt * d_area[i]).max(0.0);
            new_disc[i] = if new_area[i] < 1e-6 {
                0.0
            } else {
                (self.disc[i] + dt * d_disc[i]) * drag
            };
        }

        // The rocker: gravity on the tube, the tail weight and every cell of water.
        let a = self.a;
        let mut i_water = 0.0;
        let mut tau = -G * (self.tube_mass * TUBE_COM + TAIL_MASS * TAIL_ARM) * ca;
        for i in 0..N {
            let s = cell_s(i);
            let m = RHO * self.area[i] * DX;
            let yb = centroid_below_axis(h[i], self.area[i]);
            i_water += m * (s * s + yb * yb);
            tau -= G * m * (s * ca + yb * sa);
        }
        // Water moved along the tube changes the inertia; so does the jet arriving at `s_in`.
        let mut d_i_internal = 0.0;
        for k in 1..N {
            let (s0, s1) = (cell_s(k - 1), cell_s(k));
            d_i_internal += RHO * fa[k] * (s1 * s1 - s0 * s0);
        }
        let d_i_in = RHO * q_in * s_in * s_in;
        let inertia = self.inertia + i_water;
        let alpha = (tau - PIVOT_DAMP * w - w * (d_i_internal + d_i_in)) / inertia;
        self.alpha_f += (alpha - self.alpha_f) * (dt / 0.02).min(1.0);
        let mut w = w + alpha * dt;
        let mut a = a + w * dt;
        let mut hit = None;
        if a > REST {
            a = REST;
            if w > 0.0 {
                hit = Some(Hit::Stone(w * -TAIL));
                w *= -E_STONE;
                if w.abs() < 0.05 {
                    w = 0.0;
                }
            }
        } else if a < TIPPED {
            a = TIPPED;
            if w < 0.0 {
                hit = Some(Hit::Stop(-w * MOUTH));
                w *= -E_STOP;
            }
        }
        if a >= REST - 1e-9 && w > 0.0 {
            w = 0.0;
        }
        self.a = a;
        self.w = w;
        self.area = new_area;
        self.disc = new_disc;
        self.vol_in += q_in * dt;
        self.vol_out += q_out * dt;
        self.q_out = q_out;
        self.q_in = q_in;
        self.torque = tau;
        self.t += dt;
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_geometry_is_consistent() {
        assert!((seg(D) - AF).abs() < 1e-9);
        // The pressure integral's slope is the area.
        for k in 1..20 {
            let h = D * k as f64 / 20.0;
            let e = 1e-6;
            let slope = (i1c(h + e) - i1c(h - e)) / (2.0 * e);
            assert!(
                (slope - seg(h)).abs() < 1e-5,
                "h {h}: {slope} vs {}",
                seg(h)
            );
        }
        for k in 0..30 {
            let h = 0.002 * k as f64 + 0.001;
            assert!((h_of_a(area(h)) - h).abs() < 2e-5);
        }
    }

    /// A tube tipped down drains in about a second.
    #[test]
    fn a_tipped_tube_drains() {
        let mut s = Sim::new();
        s.a = TIPPED;
        for i in 0..N {
            s.area[i] = area(0.03);
        }
        let v0 = s.volume();
        for _ in 0..2000 {
            s.step(DT, 0.0, None);
            s.a = TIPPED;
            s.w = 0.0;
        }
        assert!(s.volume() < 0.05 * v0, "{} of {}", s.volume(), v0);
        assert!((s.vol_out - (v0 - s.volume())).abs() < 1e-6);
    }

    /// Water at rest on a slope stays at rest: the scheme is well balanced.
    #[test]
    fn a_lake_at_rest_stays_at_rest() {
        let mut s = Sim::new();
        let a = 10.0f64.to_radians();
        s.a = a;
        // A horizontal level 5 cm above the pivot line, in a closed (wall) tube's lower part.
        for i in 0..N {
            let floor = cell_s(i) * a.sin() - RI * a.cos();
            let h = (0.01 - floor).clamp(0.0, 0.05);
            s.area[i] = area(h);
        }
        let v0 = s.volume();
        for _ in 0..300 {
            s.step(DT, 0.0, None);
            s.a = a;
            s.w = 0.0;
            s.alpha_f = 0.0;
        }
        let moved: f64 = (0..N).map(|i| s.discharge(i).abs()).fold(0.0, f64::max);
        assert!(moved < 2e-4, "spurious flow {moved} m^3/s");
        assert!((s.volume() - v0).abs() < 1e-6);
    }

    /// Runs `secs` seconds and returns the instants of tipping starts and knocks.
    fn run(secs: f64) -> (Sim, Vec<f64>, Vec<(f64, f64)>) {
        let mut s = Sim::new();
        let mut tips = Vec::new();
        let mut knocks = Vec::new();
        let mut tipping = false;
        let mut leak = 0.0f64;
        for _ in 0..(secs / DT) as usize {
            let hit = s.tick();
            if s.a >= REST - 1e-6 && s.volume() > 1.0e-3 {
                leak = leak.max(s.q_out);
            }
            if !tipping && s.a < TIPPED * 0.5 {
                tipping = true;
                tips.push(s.t);
            }
            if let Some(Hit::Stone(v)) = hit
                && v >= super::super::KNOCK_MIN
            {
                tipping = false;
                knocks.push((s.t, v));
            }
        }
        assert!(
            leak < 6.0e-5,
            "water leaks over the lip while filling: {leak} m^3/s"
        );
        (s, tips, knocks)
    }

    #[test]
    fn rocker_fills_tips_pours_and_knocks_once_a_cycle() {
        let (s, tips, knocks) = run(90.0);
        assert!(tips.len() >= 5, "tipped {} times", tips.len());
        // Exactly one knock between one tip and the next (the run may stop mid-tip).
        assert!(
            knocks.len() + 1 >= tips.len() && knocks.len() <= tips.len(),
            "{tips:?} {knocks:?}"
        );
        for (i, &(t, _)) in knocks.iter().enumerate() {
            assert!(
                t > tips[i] && tips.get(i + 1).is_none_or(|&next| t < next),
                "{tips:?} {knocks:?}"
            );
        }
        for w in tips.windows(2) {
            let c = w[1] - w[0];
            assert!((8.0..16.0).contains(&c), "cycle of {c} s");
        }
        for &(_, v) in &knocks {
            assert!(v > 0.4, "knock too soft: {v} m/s");
        }
        // Mass balance: what came in is out or still inside.
        assert!((s.vol_in - s.vol_out - s.volume()).abs() < 1e-5);
        // It ends at rest on the stone or on its way up.
        assert!(s.a <= REST + 1e-9);
    }

    /// Prints the rocker's angle and the water in it every 0.1 s for 40 s: the timeline to pick
    /// shot times from (`cargo test --release print_cycle -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_cycle() {
        let mut s = Sim::new();
        let mut next = 0.0;
        while s.t < 40.0 {
            s.tick();
            if s.t >= next {
                next += 0.1;
                println!(
                    "t {:5.1}  angle {:6.1} deg  water {:5.0} ml  out {:6.2} l/s",
                    s.t,
                    s.a.to_degrees(),
                    s.volume() * 1e6,
                    s.q_out * 1e3
                );
            }
        }
    }

    #[test]
    fn the_jet_enters_the_mouth_at_rest_and_misses_when_tipped() {
        match jet_path(REST, -0.1).0 {
            Landing::Tube(s, _) => assert!((S_OPEN..=S1).contains(&s), "{s}"),
            other => panic!("jet missed the resting mouth: {other:?}"),
        }
        assert!(matches!(jet_path(TIPPED, -0.1).0, Landing::Pond(..)));
    }
}
