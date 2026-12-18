//! Blood in the kimono (phase 6): wounds on the body that bleed into the robe, a blood map over
//! the pattern's atlas, wicking through dry cotton and riding the water through wet cotton,
//! drying from red to brown with a darker rim, washing out into the river and the pond, and
//! dripping.
//!
//! The state is per texel of the kimono's atlas (`kimono::TEXEL`, the same atlas and
//! `wet::Sheet` as the wetness and the grit), in saturation units: 1 is as much liquid as the
//! texel holds, `wet::texel_water` liters. [`Stain`] keeps per texel the blood `b` (whole blood,
//! liquid and dried), the part `l` still liquid, and how much of it has oxidized to
//! methemoglobin (`ox`) and on to hemichrome (`hc`).
//!
//! * **Wicking.** Liquid in a texel is the water (`wet::Wetness::s`) plus the liquid blood, a
//!   mixture with blood share `c`. It moves by the same Richards equation as phase 3's water,
//!   between neighbors, across seams and off free edges, with the mixture's own constants: the
//!   capillary head scales with surface tension over density and the conductivity with density
//!   over viscosity, so Lucas-Washburn's coefficient, which goes as surface tension over
//!   viscosity, is 0.22 of water's for blood alone (0.055 against 0.072 N/m, 3.5 against 1.0
//!   mPa s). Blood moves as its share `c` of the mixture's flux. Through dry cotton that is all
//!   of it, at a fifth of water's pace; through wet cotton the blood joins water that already
//!   conducts, so the same volume spreads wider and paler. The water's own step does not see
//!   the blood's volume.
//! * **Drying.** Liquid blood dries at the robe's drying rate (`wet::DRY_HOURS`, `--dry-scale`)
//!   over the share of its water ([`BLOOD_WATER`]), sharing the air with the water in the texel.
//!   At the stain's edge the liquid evaporates [`RIM`] times faster and its wetter neighbors make
//!   up the loss, carrying their hemoglobin outward: the coffee-ring effect (Deegan et al.,
//!   Nature 1997), which the forensic papers show as a darker rim on cotton.
//! * **Color.** Oxyhemoglobin turns to methemoglobin and then hemichrome, red to brown. No source
//!   gave time constants for a stain on cloth; [`TAU_MET`] and [`TAU_HC`] are estimates, and
//!   `--blood-age N` runs them N times fast for shots. The map holds the share of light each
//!   color channel loses in the stain: fresh blood's from hemoglobin's spectrum
//!   (`blood::transmittance`) over the light's path through the blood the texel holds, the
//!   oxidized forms by tuned powers of it ([`MET_POW`], [`HC_POW`]).
//! * **Washing.** Under water liquid blood leaves a texel within [`WASH_LIQUID`] seconds and
//!   dried blood within [`WASH_DRIED`]; it goes to the river's dye channel or the pond's grid
//!   through `blood::BloodSources::bleed`, where the texel is.
//! * **Dripping.** Blood past what a texel holds, and blood running off a free edge, drips: it
//!   gathers at the nearest particle into 0.05 mL drops that fall, and lands in the water
//!   (`BloodSources`) or on the ground (booked; a stain map on the gravel is phase 8's).
//!
//! The game side: a wound is a point on the walker's skin, `--bleed X,Y,Z,RATE[,START[,STOP]]`
//! in the body's rest frame (meters, +X the body's left, +Y up from the floor, +Z forward; RATE
//! in mL/s, from START to STOP seconds). It rides the bone of the nearest collision sphere,
//! keeping its height over that sphere up to [`MAX_LIFT`] (the spheres sit inside the skin).
//! Each update its blood runs down the body under gravity, over the spheres, until it meets
//! cloth within [`REACH`], falls off the body (drops), or reaches the water. The robe takes it
//! as a spot [`SPOT`] wide on the layer that touches the skin and on the layers lying over it
//! within [`LAYERS`], and wicks it through a weave of uneven conductivity ([`Stain::roughen`]).
//! `--blood-view` paints the map as false color; `--wet-robe S` starts the robe wet at
//! saturation S, to compare stains on dry and wet cloth; `RILL_STAIN=0` turns the module off.

use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::*};

use crate::body::{Body, BodySphere, Pose, Skeleton, Xf};
use crate::cloth::{Kimono, KimonoMaterial};
use crate::grit::TexelsOf;
use crate::kimono::TEXEL;
use crate::wet::{self, S_BOUND, S_FREE, Sheet, Wet, WetArgs, conduct, head};
use crate::{Cli, River};

// ---------------------------------------------------------------------------------------------
// Constants, with where each comes from
// ---------------------------------------------------------------------------------------------

/// Surface tension, N/m: water at 20 C (0.072), and whole blood (0.055, the plan's estimate).
const GAMMA_WATER: f32 = 0.072;
const GAMMA_BLOOD: f32 = 0.055;
/// Viscosity, Pa s: water at 20 C, and whole blood (3 to 4 mPa s; the plan's 3.5).
const MU_WATER: f32 = 1.0e-3;
const MU_BLOOD: f32 = 3.5e-3;
/// Density, kg/m^3: water and whole blood (1,060; the plan's `blood.md`).
const RHO_WATER: f32 = 1000.0;
const RHO_BLOOD: f32 = 1060.0;
/// Share of whole blood's volume that is water and evaporates: about 80% (plasma is 92% water
/// and makes up 55% of blood; red cells hold about 65%).
pub const BLOOD_WATER: f32 = 0.8;
/// Seconds for liquid blood under water to wash out of a texel (an estimate, as grit's rinse).
pub const WASH_LIQUID: f32 = 3.0;
/// Seconds for dried blood under water to wash out: it must soak back first, and dried stains
/// are known to hold (an estimate).
pub const WASH_DRIED: f32 = 120.0;
/// How much faster liquid evaporates at the stain's edge than inside it, the excess made up by
/// liquid from inside (the coffee ring; an estimate tuned against the rim test).
pub const RIM: f32 = 2.0;
/// Blood below which a texel counts as outside the stain, for the rim.
const EDGE_B: f32 = 0.02;
/// How far in from the edge, in texels, the liquid that feeds the rim comes from: 12 mm (an
/// estimate; in a drying drop the outward flow draws on the whole drop).
const RIM_REACH: usize = 3;
/// Liquid past saturation sits on the cloth as a film or a bead: it pushes outward with a head
/// of [`FILM`] meters per unit past 1 (a bead a few millimeters tall; an estimate), and past
/// [`POOL_MAX`] it runs off as drops.
const FILM: f32 = 0.01;
const POOL_MAX: f32 = 2.0;
/// The weave's unevenness: conductivity varies by up to this share over cells of
/// [`GRAIN_CELL`] texels (an estimate judged in the shots; forensic photographs of blood on
/// woven cotton show fingered, uneven fronts).
const GRAIN: f32 = 0.45;
const GRAIN_CELL: usize = 3;
/// How much faster the weave wicks along the warp (v) than across it: woven cotton's stains
/// grow longer along the warp (an estimate).
const WARP: f32 = 1.3;
/// The spot on each layer of cloth where a wound's blood first soaks in, m: the wound's size.
const SPOT: f32 = 0.012;
/// Seconds for oxyhemoglobin in a dried stain to turn to methemoglobin, and for that to turn to
/// hemichrome: no source gave them, so these are estimates (a stain reads red-brown within a
/// day and brown within a week). Liquid blood oxidizes at [`LIQ_OX`] of the dried rate.
pub const TAU_MET: f32 = 6.0 * 3600.0;
pub const TAU_HC: f32 = 72.0 * 3600.0;
const LIQ_OX: f32 = 0.1;
/// The color of the oxidized forms, as powers of fresh blood's transmittance per channel (red,
/// green, blue): methemoglobin and hemichrome absorb more red light and less of the green and
/// blue that oxyhemoglobin's peaks take, so a soaked stain goes from crimson toward dark brown.
/// Tuned: with [`LIGHT_PATH`] 6, a soaked texel reads sRGB (0.64, 0.03, 0.0) fresh, (0.33,
/// 0.11, 0.0) as methemoglobin and (0.26, 0.10, 0.0) as hemichrome over white cotton, and a
/// texel at a tenth of that (0.85, 0.50, 0.36) fresh and (0.66, 0.60, 0.53) as methemoglobin.
const MET_POW: [f32; 3] = [2.43, 0.75, 0.62];
const HC_POW: [f32; 3] = [2.85, 0.78, 0.62];
/// Light's path through the blood a texel holds, in thicknesses of it: in, scattered about by the
/// fibers, and out (tuned; 2 would be a straight path in and out).
const LIGHT_PATH: f32 = 6.0;
/// Blood amounts the map's color table covers, saturation units.
const LUT_MAX: f32 = 4.0;
const LUT_N: usize = 256;
/// Longest substep, s: the same explicit limit as phase 3's water.
const MAX_SUBSTEP: f32 = 0.25;
/// Game seconds between updates.
const UPDATE: f32 = 0.1;
/// Cloth within this distance of the blood on the skin takes it, m: the weave's loose fibers and
/// a robe lying on the body.
pub const REACH: f32 = 0.025;
/// Where the robe's layers overlap (the fronts, the okumi), blood soaks through to the layers
/// lying on the one that touches the skin: cloth within this much more of the blood takes a
/// share, m (two layers and the air between them).
pub const LAYERS: f32 = 0.02;
/// The run of blood down the body: steps of 1 cm, at most 2 m; blood farther than [`LEAVE`] from
/// every sphere has left the body.
const TRICKLE_STEP: f32 = 0.01;
const TRICKLE_STEPS: usize = 200;
const LEAVE: f32 = 0.015;
/// The farthest a wound may lie outside the spheres, m: the skin over the chest and belly lies up
/// to about 5 cm outside them.
const MAX_LIFT: f32 = 0.06;
/// A drop of blood falling from cloth or skin, liters: 0.05 mL.
pub const DROP_LITERS: f32 = 5.0e-5;
/// Drops drawn at once.
const MAX_DROPS: usize = 48;
/// No panel (`wet::Sheet`'s gutter).
const NONE: u16 = u16::MAX;

/// The mixture's conductivity against water's, at blood share `c`: density over viscosity,
/// viscosity mixed in log (an estimate for diluted blood).
#[inline]
fn mix_k(c: f32) -> f32 {
    let rho = 1.0 + (RHO_BLOOD / RHO_WATER - 1.0) * c;
    rho / (MU_BLOOD / MU_WATER).powf(c)
}

/// The mixture's capillary head against water's: surface tension over density.
#[inline]
fn mix_h(c: f32) -> f32 {
    let rho = 1.0 + (RHO_BLOOD / RHO_WATER - 1.0) * c;
    (1.0 + (GAMMA_BLOOD / GAMMA_WATER - 1.0) * c) / rho
}

/// Lucas-Washburn's coefficient of blood against water's: 0.218.
#[cfg_attr(not(test), allow(dead_code))]
pub fn wicking_ratio() -> f32 {
    mix_k(1.0) * mix_h(1.0)
}

// ---------------------------------------------------------------------------------------------
// The stain and its step
// ---------------------------------------------------------------------------------------------

/// Where the blood that reached the cloth went, liters, since the start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ledger {
    /// Put into the cloth.
    pub deposited: f64,
    /// Washed out into the water.
    pub washed: f64,
    /// Dripped off.
    pub dripped: f64,
}

/// The blood in one garment.
pub struct Stain {
    /// Per texel, saturation units: blood (liquid and dried), the liquid part, and the parts
    /// turned to methemoglobin or beyond, and to hemichrome.
    pub b: Vec<f32>,
    pub l: Vec<f32>,
    pub ox: Vec<f32>,
    pub hc: Vec<f32>,
    /// Height of each texel, m (world y in the game), for the rows the stain touches.
    pub z: Vec<f32>,
    /// Blood waiting to drip, and washed into the water, per texel, saturation units.
    pub drip: Vec<f32>,
    pub wash: Vec<f32>,
    /// Liters a texel holds at saturation 1.
    pub cap: f32,
    /// Per texel, how readily the weave conducts against the mean (1 everywhere until
    /// [`Stain::roughen`]).
    pub grain: Vec<f32>,
    pub ledger: Ledger,
    /// Texels holding blood.
    pub act: Vec<u32>,
    on: Vec<bool>,
    /// Texels whose blood ran out since the map was written.
    pub cleared: Vec<u32>,
    // Scratch: live rows, per-texel head, conductivity, blood share and blood that may leave,
    // the fluxes, and each texel's outflow and its scale.
    live: Vec<bool>,
    prop: Vec<[f32; 4]>,
    flux: Vec<(u32, u32, f32)>,
    out: Vec<f32>,
    scale: Vec<f32>,
    /// Conductivity along v against u (1 until [`Stain::roughen`]).
    warp: f32,
    span: Vec<(usize, usize)>,
}

impl Stain {
    pub fn new(sheet: &Sheet, areal: f32) -> Self {
        let n = sheet.w * sheet.h;
        Self {
            b: vec![0.0; n],
            l: vec![0.0; n],
            ox: vec![0.0; n],
            hc: vec![0.0; n],
            z: vec![0.0; n],
            drip: vec![0.0; n],
            wash: vec![0.0; n],
            cap: wet::texel_water(areal),
            grain: vec![1.0; n],
            ledger: Ledger::default(),
            act: Vec::new(),
            on: vec![false; n],
            cleared: Vec::new(),
            live: vec![false; sheet.h],
            prop: vec![[0.0; 4]; n],
            flux: Vec::new(),
            out: vec![0.0; n],
            scale: vec![1.0; n],
            warp: 1.0,
            span: Vec::new(),
        }
    }

    /// Gives the weave an uneven conductivity, so a front breaks into the ragged edge stains on
    /// cotton show: value noise over cells of [`GRAIN_CELL`] texels, from `1 - GRAIN` to
    /// `1 + GRAIN`, with a little per texel on top. Woven cotton also wicks faster along the warp
    /// (the atlas's v) than across it, by [`WARP`].
    pub fn roughen(&mut self, w: usize, h: usize) {
        let hash = |x: usize, y: usize| -> f32 {
            let mut v = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
            v ^= v >> 15;
            v = v.wrapping_mul(0x2C1B_3C6D);
            v ^= v >> 12;
            (v & 0xFFFF) as f32 / 65535.0
        };
        let c = GRAIN_CELL as f32;
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / c, y as f32 / c);
                let (ix, iy) = (fx as usize, fy as usize);
                let (u, v) = (fx.fract(), fy.fract());
                let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
                let a = hash(ix, iy) + (hash(ix + 1, iy) - hash(ix, iy)) * u;
                let b = hash(ix, iy + 1) + (hash(ix + 1, iy + 1) - hash(ix, iy + 1)) * u;
                let n = a + (b - a) * v;
                let fine = hash(x + 7919, y + 104_729) - 0.5;
                self.grain[y * w + x] = 1.0 + GRAIN * (2.0 * n - 1.0) + 0.3 * GRAIN * fine;
            }
        }
        self.warp = WARP;
    }

    /// Blood held, liters.
    pub fn held(&self) -> f64 {
        self.act
            .iter()
            .map(|&t| self.b[t as usize] as f64)
            .sum::<f64>()
            * self.cap as f64
    }

    /// Puts `units` of liquid blood into texel `t`.
    pub fn deposit(&mut self, t: usize, units: f32) {
        if units <= 0.0 {
            return;
        }
        self.b[t] += units;
        self.l[t] += units;
        self.ledger.deposited += units as f64 * self.cap as f64;
        self.mark(t);
    }

    fn mark(&mut self, t: usize) {
        if !self.on[t] {
            self.on[t] = true;
            self.act.push(t as u32);
        }
    }

    /// The rows the stain needs heights on: those holding blood and their neighbors.
    pub fn rows(&self, w: usize, h: usize) -> Vec<bool> {
        let mut rows = vec![false; h];
        for &t in &self.act {
            let y = t as usize / w;
            rows[y.saturating_sub(1)..=(y + 1).min(h - 1)].fill(true);
        }
        rows
    }

    /// Takes `amt` of liquid blood out of texel `t`, with its share of the oxidized forms.
    fn take(&mut self, t: usize, amt: f32) -> (f32, f32) {
        let f = (amt / self.b[t].max(1e-30)).min(1.0);
        let (o, h) = (self.ox[t] * f, self.hc[t] * f);
        self.l[t] = (self.l[t] - amt).max(0.0);
        self.b[t] = (self.b[t] - amt).max(0.0);
        self.ox[t] = (self.ox[t] - o).max(0.0);
        self.hc[t] = (self.hc[t] - h).max(0.0);
        (o, h)
    }

    fn give(&mut self, t: usize, amt: f32, o: f32, h: f32) {
        self.b[t] += amt;
        self.l[t] += amt;
        self.ox[t] += o;
        self.hc[t] += h;
        self.mark(t);
    }

    /// Advances `dt` seconds: `s` and `under` are the water's saturation and the water line per
    /// texel, `dry` the evaporation rate (saturation per second) and `age` how many times fast
    /// the color's chemistry runs.
    pub fn step(&mut self, sheet: &Sheet, s: &[f32], under: &[bool], dt: f32, dry: f32, age: f32) {
        if self.act.is_empty() {
            return;
        }
        let n = (dt / MAX_SUBSTEP).ceil().max(1.0) as usize;
        for _ in 0..n {
            self.substep(sheet, s, under, dt / n as f32, dry);
        }
        self.age(dt * age);
        // Texels that ran dry of blood leave the list.
        let act = std::mem::take(&mut self.act);
        let mut keep = Vec::with_capacity(act.len());
        for t in act {
            let ti = t as usize;
            if self.b[ti] > 0.0 {
                keep.push(t);
            } else {
                self.on[ti] = false;
                self.b[ti] = 0.0;
                self.l[ti] = 0.0;
                self.ox[ti] = 0.0;
                self.hc[ti] = 0.0;
                self.cleared.push(t);
            }
        }
        self.act = keep;
    }

    /// Head, conductivity, blood share and blood free to leave, at texel `t`.
    #[inline]
    fn props(&self, s: &[f32], t: usize) -> [f32; 4] {
        let phi = s[t] + self.l[t];
        let c = if phi > 0.0 { self.l[t] / phi } else { 0.0 };
        [
            mix_h(c) * head(phi) + FILM * (phi - 1.0).max(0.0) + self.z[t],
            mix_k(c) * conduct(phi) * self.grain[t],
            c,
            (c * (phi - S_BOUND)).clamp(0.0, self.l[t]),
        ]
    }

    fn substep(&mut self, sheet: &Sheet, s: &[f32], under: &[bool], dt: f32, dry: f32) {
        let (w, h) = (sheet.w, sheet.h);
        let r = dt / TEXEL;
        let same = |a: usize, b: usize| sheet.panel[a] != NONE && sheet.panel[a] == sheet.panel[b];

        // The rows with liquid blood and their neighbors, and on each the span of columns that
        // holds it, one texel wider.
        self.live.fill(false);
        self.span.clear();
        self.span.resize(h, (usize::MAX, 0));
        let mut any = false;
        for &t in &self.act {
            if self.l[t as usize] > 0.0 {
                let (x, y) = (t as usize % w, t as usize / w);
                for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    self.live[yy] = true;
                    let sp = &mut self.span[yy];
                    sp.0 = sp.0.min(x.saturating_sub(1));
                    sp.1 = sp.1.max((x + 1).min(w - 1));
                }
                any = true;
            }
        }
        if any {
            let span = &self.span;
            let cols = |y: usize| span[y].0..=span[y].1;
            for y in (0..h).filter(|&y| self.live[y]) {
                for t in cols(y).map(|x| y * w + x) {
                    if sheet.panel[t] != NONE {
                        self.prop[t] = self.props(s, t);
                    }
                }
            }
            // The blood each face, seam link and free edge carries this substep: the mixture's
            // flux, upwind in conductivity, times the blood share of the texel it leaves.
            let prop = &self.prop;
            let warp = self.warp;
            let mut flux = std::mem::take(&mut self.flux);
            flux.clear();
            let flux = &mut flux;
            let face = |a: usize,
                        b: usize,
                        pa: [f32; 4],
                        pb: [f32; 4],
                        k: f32,
                        flux: &mut Vec<(u32, u32, f32)>| {
                let (src, dst, ps, pd) = if pa[0] > pb[0] {
                    (a, b, pa, pb)
                } else {
                    (b, a, pb, pa)
                };
                let q = k * ps[1] * (ps[0] - pd[0]) / TEXEL * ps[2];
                if q > 0.0 {
                    flux.push((src as u32, dst as u32, q * r));
                }
            };
            for y in (0..h).filter(|&y| self.live[y]) {
                let north = y + 1 < h && self.live[y + 1];
                for x in cols(y) {
                    let t = y * w + x;
                    if sheet.panel[t] == NONE {
                        continue;
                    }
                    if x + 1 < w && same(t, t + 1) && (self.l[t] > 0.0 || self.l[t + 1] > 0.0) {
                        face(t, t + 1, prop[t], prop[t + 1], 1.0, flux);
                    }
                    if north && same(t, t + w) && (self.l[t] > 0.0 || self.l[t + w] > 0.0) {
                        face(t, t + w, prop[t], prop[t + w], warp, flux);
                    }
                }
            }
            for &[a, b] in &sheet.links {
                let (a, b) = (a as usize, b as usize);
                if self.l[a] > 0.0 || self.l[b] > 0.0 {
                    face(a, b, self.props(s, a), self.props(s, b), 1.0, flux);
                }
            }
            // Off free edges: free liquid with the cloth sloping down off the edge.
            for &[e, i] in &sheet.edges {
                let (e, i) = (e as usize, i as usize);
                if self.l[e] <= 0.0 || under[e] {
                    continue;
                }
                let p = self.props(s, e);
                let slope = self.z[i] - self.z[e];
                if s[e] + self.l[e] > S_FREE && slope > 0.0 {
                    let q = p[1] * slope / TEXEL * p[2];
                    flux.push((e as u32, u32::MAX, q * r));
                }
            }
            let flux = std::mem::take(flux);
            // Each texel sends at most the blood it can spare.
            for &(a, _, q) in flux.iter() {
                self.out[a as usize] += q;
            }
            for &(a, _, _) in flux.iter() {
                let a = a as usize;
                // A texel that sends holds liquid blood, so its row and column are live.
                let avail = self.prop[a][3];
                let o = self.out[a];
                self.scale[a] = if o > avail && o > 0.0 { avail / o } else { 1.0 };
            }
            for &(a, b, q) in &flux {
                let a = a as usize;
                let amt = q * self.scale[a];
                if amt <= 0.0 {
                    continue;
                }
                let (o, hh) = self.take(a, amt);
                if b == u32::MAX {
                    self.drip[a] += amt;
                    self.ledger.dripped += amt as f64 * self.cap as f64;
                } else {
                    self.give(b as usize, amt, o, hh);
                }
            }
            for &(a, _, _) in &flux {
                self.out[a as usize] = 0.0;
                self.scale[a as usize] = 1.0;
            }
            self.flux = flux;
        }

        // Overfull texels drip (or rinse out under water); under water blood washes out; above
        // it the liquid dries, faster at the stain's edge, where the liquid inside makes up the
        // loss and brings its hemoglobin to the rim.
        let wash_l = 1.0 - (-dt / WASH_LIQUID).exp();
        let wash_d = 1.0 - (-dt / WASH_DRIED).exp();
        let cap = self.cap as f64;
        let act = std::mem::take(&mut self.act);
        for &t in &act {
            let t = t as usize;
            // Under water the excess goes into it; above, a film stands up to `POOL_MAX`.
            let over = s[t] + self.l[t] - if under[t] { 1.0 } else { POOL_MAX };
            if over > 0.0 && self.l[t] > 0.0 {
                let ex = over.min(self.l[t]);
                self.take(t, ex);
                if under[t] {
                    self.wash[t] += ex;
                    self.ledger.washed += ex as f64 * cap;
                } else {
                    self.drip[t] += ex;
                    self.ledger.dripped += ex as f64 * cap;
                }
            }
            if under[t] {
                let liquid = self.l[t] * wash_l;
                let dried = (self.b[t] - self.l[t]).max(0.0) * wash_d;
                let mut out = liquid + dried;
                if self.b[t] - out < 1e-6 {
                    out = self.b[t];
                }
                if out > 0.0 {
                    let f = out / self.b[t];
                    self.ox[t] *= 1.0 - f;
                    self.hc[t] *= 1.0 - f;
                    self.l[t] = (self.l[t] - liquid).max(0.0);
                    self.b[t] = if out == self.b[t] {
                        0.0
                    } else {
                        self.b[t] - out
                    };
                    self.l[t] = self.l[t].min(self.b[t]);
                    self.wash[t] += out;
                    self.ledger.washed += out as f64 * cap;
                }
                continue;
            }
            if self.l[t] <= 0.0 || dry <= 0.0 {
                continue;
            }
            let c = self.l[t] / (s[t] + self.l[t]);
            let e = (dry * dt * c / BLOOD_WATER).min(self.l[t]);
            // The stain's edge: a neighbor outside the stain.
            let (x, y) = (t % w, t / w);
            let nbrs = [
                (x > 0).then(|| t - 1),
                (x + 1 < w).then(|| t + 1),
                (y > 0).then(|| t - w),
                (y + 1 < h).then(|| t + w),
            ];
            let edge = nbrs
                .iter()
                .flatten()
                .any(|&n| same(t, n) && self.b[n] < EDGE_B);
            if edge && self.b[t] >= EDGE_B {
                // The liquid within `RIM_REACH` inside the stain feeds the rim.
                let r = RIM_REACH as isize;
                let mut feed = Vec::new();
                for dy in -r..=r {
                    for dx in -r..=r {
                        let (nx, ny) = (x as isize + dx, y as isize + dy);
                        if (dx, dy) == (0, 0)
                            || nx < 0
                            || ny < 0
                            || nx >= w as isize
                            || ny >= h as isize
                        {
                            continue;
                        }
                        let m = ny as usize * w + nx as usize;
                        if same(t, m) && self.b[m] >= EDGE_B && self.l[m] > 0.0 {
                            feed.push(m);
                        }
                    }
                }
                let inside: f32 = feed.iter().map(|&m| self.l[m]).sum();
                if inside > 0.0 {
                    let pull = (RIM * e).min(inside);
                    for m in feed {
                        let amt = (pull * self.l[m] / inside).min(self.l[m]);
                        let (o, hh) = self.take(m, amt);
                        self.give(t, amt, o, hh);
                        // It dries at the rim.
                        self.l[t] -= amt;
                    }
                }
            }
            self.l[t] = (self.l[t] - e).max(0.0);
        }
        // `give` may have added texels to the list while it was taken.
        let added = std::mem::replace(&mut self.act, act);
        self.act.extend(added);
    }

    /// The color's chemistry over `dt` seconds: oxyhemoglobin to methemoglobin, faster once
    /// dried, and methemoglobin to hemichrome in dried blood.
    fn age(&mut self, dt: f32) {
        for &t in &self.act {
            let t = t as usize;
            let b = self.b[t];
            if b <= 0.0 {
                continue;
            }
            let d = ((b - self.l[t]) / b).clamp(0.0, 1.0);
            let k1 = (d + LIQ_OX * (1.0 - d)) / TAU_MET;
            self.ox[t] += (b - self.ox[t]).max(0.0) * (1.0 - (-k1 * dt).exp());
            self.hc[t] += (self.ox[t] - self.hc[t]).max(0.0) * (1.0 - (-d * dt / TAU_HC).exp());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Color
// ---------------------------------------------------------------------------------------------

/// Fresh blood's transmittance through a texel's stain, tabulated over the blood it holds.
pub struct Optics {
    lut: Vec<[f32; 3]>,
}

impl Optics {
    /// For a fabric of `areal` kg/m^2: a texel's blood at saturation 1 is a layer
    /// `areal * CAPACITY / RHO_WATER` thick.
    pub fn new(areal: f32) -> Self {
        let layer_cm = areal * wet::CAPACITY / RHO_WATER * 100.0;
        let lut = (0..LUT_N)
            .map(|i| {
                let u = i as f32 / (LUT_N - 1) as f32;
                let amount = u * u * LUT_MAX;
                crate::blood::transmittance(1.0, amount * layer_cm * LIGHT_PATH)
            })
            .collect();
        Self { lut }
    }

    /// The share of light per channel that comes back through a stain of `b` units of blood,
    /// `ox` and `hc` of it oxidized (amounts, as in [`Stain`]).
    pub fn transmit(&self, b: f32, ox: f32, hc: f32) -> [f32; 3] {
        if b <= 0.0 {
            return [1.0; 3];
        }
        let u = (b / LUT_MAX).clamp(0.0, 1.0).sqrt() * (LUT_N - 1) as f32;
        let i = (u.floor() as usize).min(LUT_N - 2);
        let f = u - i as f32;
        let (met, hemi) = (((ox - hc) / b).clamp(0.0, 1.0), (hc / b).clamp(0.0, 1.0));
        let fresh = (1.0 - met - hemi).max(0.0);
        let mut out = [0.0; 3];
        for c in 0..3 {
            let t = self.lut[i][c] + (self.lut[i + 1][c] - self.lut[i][c]) * f;
            let pow = fresh + met * MET_POW[c] + hemi * HC_POW[c];
            out[c] = t.max(1e-6).powf(pow);
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// The game
// ---------------------------------------------------------------------------------------------

/// A wound on a body: the walker's from `--bleed`, or either body's from a cut in the duel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WoundSpec {
    /// In the body's rest frame, m.
    pub at: Vec3,
    /// mL/s, from `start` to `stop` seconds.
    pub rate: f32,
    pub start: f32,
    pub stop: f32,
}

/// `--bleed`, `--blood-view`, `--blood-age`, `--wet-robe` and `RILL_STAIN=0`.
#[derive(Resource, Clone, Debug, Default)]
pub struct StainArgs {
    pub wounds: Vec<WoundSpec>,
    pub view: bool,
    pub age: f32,
    pub wet_robe: Option<f32>,
    pub off: bool,
}

impl StainArgs {
    fn from_env() -> Self {
        let mut out = Self {
            age: 1.0,
            off: std::env::var("RILL_STAIN").is_ok_and(|v| v == "0"),
            ..default()
        };
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--bleed" => {
                    let p: Vec<f32> = args
                        .next()
                        .unwrap_or_default()
                        .split(',')
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    // Three numbers are a source in the water (`blood.rs`).
                    if (4..=6).contains(&p.len()) {
                        out.wounds.push(WoundSpec {
                            at: Vec3::new(p[0], p[1], p[2]),
                            rate: p[3].max(0.0),
                            start: p.get(4).copied().unwrap_or(0.0),
                            stop: p.get(5).copied().unwrap_or(f32::MAX),
                        });
                    }
                }
                "--blood-view" => out.view = true,
                "--blood-age" => {
                    out.age = args
                        .next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1.0f32)
                        .max(0.0)
                }
                "--wet-robe" => {
                    out.wet_robe = args
                        .next()
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(|s| s.clamp(0.0, 1.0))
                }
                _ => {}
            }
        }
        out
    }
}

/// A wound set on the body: the bone it rides, the point in the rest model, and how far it lies
/// outside the collision spheres (the skin is fuller than they are).
#[derive(Clone, Copy, Debug)]
struct Wound {
    spec: WoundSpec,
    bone: usize,
    at: Vec3,
    lift: f32,
    /// Blood bled and not yet placed, liters.
    pending: f64,
}

/// A body's wounds: those placed on it, and new ones waiting to be placed. A new wound (the
/// duel's cuts, `duel.rs`) is in the body's rest frame and timed from the moment it is placed;
/// the walker's `--bleed` wounds are timed from the start.
#[derive(Component, Default)]
pub struct Wounds {
    list: Vec<Wound>,
    pub new: Vec<WoundSpec>,
    cli: bool,
}

impl Wounds {
    /// Blood bled and not yet placed, liters.
    fn pending(&self) -> f64 {
        self.list.iter().map(|w| w.pending).sum()
    }
}

/// The books for all the blood, the drops, and the systems' cost.
#[derive(Resource, Default)]
pub struct StainBooks {
    /// Game seconds since the start.
    clock: f32,
    /// Liters: bled from the wounds, run straight into the water, and dripped off the skin.
    pub bled: f64,
    pub straight: f64,
    pub skin_dripped: f64,
    /// Drops: landed in water, landed on the ground.
    pub landed_water: f64,
    pub landed_ground: f64,
    /// The part of `landed_ground` that landed on the dry garden's gravel (`gravel::Blood`).
    pub landed_gravel: f64,
    /// Blood for the water this frame: point and liters.
    to_water: Vec<(Vec3, f64)>,
    /// Blood gathering into a drop where it leaves the skin: point and liters.
    skin_pool: (Vec3, f32),
    /// Where the last update's blood met the cloth, its distance down the body (m), and where it
    /// left the body.
    pub met: Option<(Vec3, f32)>,
    /// The nearest cloth particle to the last wound, m.
    pub gap: f32,
    busy: [f64; 2],
    peak: f64,
    frames: u32,
}

/// A kimono's blood and the map that shows it.
#[derive(Component)]
pub struct Stained {
    pub stain: Stain,
    optics: Optics,
    map: Handle<Image>,
    of: TexelsOf,
    /// Dripped blood gathering at each particle into a drop, liters.
    pool: Vec<f32>,
    clock: f32,
}

/// A drop of blood falling.
#[derive(Clone, Copy, Debug)]
struct BloodDrop {
    pos: Vec3,
    vel: Vec3,
    liters: f32,
}

#[derive(Resource, Default)]
struct BloodDrops {
    list: Vec<BloodDrop>,
    pool: Vec<Entity>,
}

#[derive(Component)]
struct BloodDropMesh;

pub struct StainPlugin;

impl Plugin for StainPlugin {
    fn build(&self, app: &mut App) {
        let args = StainArgs::from_env();
        let off = args.off;
        app.insert_resource(args)
            .init_resource::<StainBooks>()
            .init_resource::<BloodDrops>();
        if off {
            info!("stain: off (RILL_STAIN=0)");
            return;
        }
        app.add_systems(Startup, spawn_drops).add_systems(
            Update,
            (
                give_wounds,
                stain_kimonos,
                fall_drops,
                feed_water,
                crate::gravel::show_blood,
                report,
            )
                .chain()
                .after(crate::wet::wet_kimonos)
                .before(crate::blood::feed_blood),
        );
    }
}

/// Every body can be wounded.
fn give_wounds(mut commands: Commands, bodies: Query<Entity, (With<Body>, Without<Wounds>)>) {
    for e in &bodies {
        commands.entity(e).insert(Wounds::default());
    }
}

fn frame_dt(cli: &Cli, time: &Time<Real>) -> f32 {
    if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    }
}

/// The wounds set on the nearest sphere of the rest pose.
fn place_wounds(
    sk: &Skeleton,
    layout: &[crate::body::SphereSpec],
    specs: &[WoundSpec],
) -> Vec<Wound> {
    let rest = Pose {
        model: sk.model.clone(),
        world: Xf {
            p: Vec3::ZERO,
            q: Quat::IDENTITY,
        },
        ..default()
    };
    let spheres = crate::body::spheres(sk, layout, &rest);
    specs
        .iter()
        .filter_map(|w| {
            let s = spheres.iter().min_by(|a, b| {
                (a.center.distance(w.at) - a.radius).total_cmp(&(b.center.distance(w.at) - b.radius))
            })?;
            // A point inside the spheres goes to their surface; one outside keeps its place, up
            // to `MAX_LIFT` out.
            let lift = (w.at.distance(s.center) - s.radius).clamp(0.0, MAX_LIFT);
            let at = s.center + (w.at - s.center).normalize_or(Vec3::Z) * (s.radius + lift);
            info!(
                "stain: a wound of {} mL/s at ({:.3}, {:.3}, {:.3}) in the rest frame, on {} ({:.1} cm outside its sphere), from {} s",
                w.rate,
                at.x,
                at.y,
                at.z,
                sk.names[s.bone as usize],
                lift * 100.0,
                w.start
            );
            Some(Wound {
                spec: *w,
                bone: s.bone as usize,
                at,
                lift,
                pending: 0.0,
            })
        })
        .collect()
}

/// Where a wound is in the world for a pose.
fn wound_world(sk: &Skeleton, pose: &Pose, w: &Wound) -> Vec3 {
    let m = pose.model[w.bone];
    let rest = sk.model[w.bone];
    let change = m.q * rest.q.inverse();
    pose.world.point(m.p + change * (w.at - rest.p))
}

/// The blood's run from `start` down the body: steps along gravity, each pushed back onto the
/// nearest sphere's surface grown by `lift` (where the skin lies outside the spheres), until it
/// leaves the body (a step that makes no headway down, or blood farther than `LEAVE` from every
/// sphere). Returns the points.
pub fn trickle(spheres: &[BodySphere], start: Vec3, lift: f32) -> Vec<Vec3> {
    let mut path = vec![start];
    let mut p = start;
    for _ in 0..TRICKLE_STEPS {
        let cand = p - Vec3::Y * TRICKLE_STEP;
        let Some(s) = spheres.iter().min_by(|a, b| {
            (a.center.distance(cand) - a.radius).total_cmp(&(b.center.distance(cand) - b.radius))
        }) else {
            break;
        };
        let r = s.radius + lift;
        if s.center.distance(cand) - r > LEAVE {
            break;
        }
        let next = s.center + (cand - s.center).normalize_or(-Vec3::Y) * r;
        if next.y > p.y - 0.2 * TRICKLE_STEP {
            // It hangs under a sphere: it drips from here.
            break;
        }
        p = next;
        path.push(p);
    }
    path
}

/// A kimono, its material and wetness, and its blood once it has some.
type KimonoStain = (
    Entity,
    &'static Kimono,
    &'static MeshMaterial3d<KimonoMaterial>,
    &'static mut Wet,
    Option<&'static mut Stained>,
);

#[allow(clippy::too_many_arguments)]
fn stain_kimonos(
    mut commands: Commands,
    cli: Res<Cli>,
    args: Res<StainArgs>,
    wet_args: Res<WetArgs>,
    time: Res<Time<Real>>,
    river: Res<River>,
    // The walker's `--bleed` wounds, and either body's cuts in the duel.
    mut bodies: Query<(&Body, &mut Wounds, Has<crate::body::WalkerBody>)>,
    mut kimonos: Query<KimonoStain>,
    mut mats: ResMut<Assets<KimonoMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut books: ResMut<StainBooks>,
    mut drops: ResMut<BloodDrops>,
) {
    let t0 = std::time::Instant::now();
    let dt = frame_dt(&cli, &time);
    let books = &mut *books;
    books.clock += dt;
    let now = books.clock;
    let pond = crate::pond::pond_water(&river.bed);
    for (e, kimono, mat, mut wet, stained) in &mut kimonos {
        let Ok((body, mut wounds, walker)) = bodies.get_mut(kimono.body) else {
            continue;
        };
        let sk = &body.skeleton;
        if walker && !wounds.cli {
            wounds.cli = true;
            let placed = place_wounds(sk, &body.layout, &args.wounds);
            wounds.list.extend(placed);
        }
        if !wounds.new.is_empty() {
            let new: Vec<WoundSpec> = wounds
                .new
                .drain(..)
                .map(|w| WoundSpec {
                    start: now - dt + w.start,
                    stop: now - dt + w.stop,
                    ..w
                })
                .collect();
            let placed = place_wounds(sk, &body.layout, &new);
            wounds.list.extend(placed);
        }
        // Bleeding goes on in game time, whatever the cloth's clock.
        for w in wounds.list.iter_mut() {
            if now > w.spec.start && now - dt < w.spec.stop {
                let secs = now.min(w.spec.stop) - (now - dt).max(w.spec.start);
                let l = w.spec.rate as f64 * 1e-3 * secs.max(0.0) as f64;
                w.pending += l;
                books.bled += l;
            }
        }
        let sheet = wet.sheet.clone();
        let Some(mut st) = stained else {
            let mut img = Image::new(
                Extent3d {
                    width: sheet.w as u32,
                    height: sheet.h as u32,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                vec![0u8; sheet.w * sheet.h * 4],
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::default(),
            );
            img.sampler = bevy::image::ImageSampler::linear();
            let map = images.add(img);
            if let Some(mut m) = mats.get_mut(&mat.0) {
                m.extension.blood_map = map.clone();
                m.extension.blood = Vec4::new(0.0, 0.0, 0.0, if args.view { 1.0 } else { 0.0 });
            }
            let areal = kimono.cloth.garment.spec.areal_density;
            if let Some(s0) = args.wet_robe {
                // A robe wet all over: booked as soaked, so phase 3's ledger still balances.
                let ws = &mut wet.state;
                let mut add = 0.0f64;
                for t in 0..sheet.w * sheet.h {
                    if sheet.panel[t] != NONE && ws.s[t] < s0 {
                        add += (s0 - ws.s[t]) as f64;
                        ws.s[t] = s0;
                    }
                }
                ws.ledger.soaked += add * ws.cap as f64;
                ws.find_rows(&sheet);
                info!("stain: the robe starts wet at saturation {s0}");
            }
            let mut stain = Stain::new(&sheet, areal);
            stain.roughen(sheet.w, sheet.h);
            commands.entity(e).insert(Stained {
                stain,
                optics: Optics::new(areal),
                map,
                of: TexelsOf::new(&sheet, kimono.cloth.particles()),
                pool: vec![0.0; kimono.cloth.particles()],
                clock: 0.0,
            });
            continue;
        };
        st.clock += dt;
        if st.clock < UPDATE {
            continue;
        }
        let step = std::mem::take(&mut st.clock);
        let st = &mut *st;
        let Some(pose) = body.pose.as_ref() else {
            continue;
        };
        let cloth = &kimono.cloth;
        let g = &cloth.garment;
        let pos: Vec<Vec3> = cloth.positions().collect();
        let (w, h) = (sheet.w, sheet.h);
        let vx: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].x).collect();
        let vy: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].y).collect();
        let vz: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].z).collect();
        let texel_pos = |t: usize| {
            Vec3::new(
                sheet.bilerp(t, &vx),
                sheet.bilerp(t, &vy),
                sheet.bilerp(t, &vz),
            )
        };
        let surface = |p: Vec3| wet::water_surface(&river, pond.as_ref(), p.xz());

        // Each wound's blood runs down the body to the cloth, the water or the ground.
        let spheres = cloth.spheres();
        for wd in wounds.list.iter_mut() {
            if wd.pending <= 0.0 {
                continue;
            }
            let liters = std::mem::take(&mut wd.pending);
            let path = trickle(spheres, wound_world(sk, pose, wd), wd.lift);
            books.gap = pos
                .iter()
                .map(|p| p.distance(path[0]))
                .fold(f32::MAX, f32::min);
            // The first point of the run with cloth within reach, unless water comes first.
            let lo = path.iter().fold(Vec3::MAX, |a, &p| a.min(p)) - Vec3::splat(REACH + 0.04);
            let hi = path.iter().fold(Vec3::MIN, |a, &p| a.max(p)) + Vec3::splat(REACH + 0.04);
            let mut best: Option<usize> = None;
            for (q, p) in pos.iter().enumerate() {
                if p.cmplt(lo).any() || p.cmpgt(hi).any() {
                    continue;
                }
                let end = best.map_or(path.len(), |b| b + 1);
                if let Some(k) = path[..end]
                    .iter()
                    .position(|a| a.distance(*p) < REACH + 0.04)
                {
                    for &t in st.of.of(q) {
                        let tp = texel_pos(t as usize);
                        let end = best.map_or(path.len(), |b| b + 1);
                        if let Some(k2) = path[k..end].iter().position(|a| a.distance(tp) < REACH) {
                            best = Some(k + k2);
                            break;
                        }
                    }
                }
            }
            let wet_at = path
                .iter()
                .position(|&p| surface(p).is_some_and(|s| p.y < s));
            match (best, wet_at) {
                (Some(k), wa) if wa.is_none_or(|wa| k <= wa) => {
                    let at = path[k];
                    books.met = Some((at, k as f32 * TRICKLE_STEP));
                    // A spot the wound's size on the cloth that touches the skin there and on the
                    // layers lying over it: texels within reach out from the skin and within
                    // `SPOT` of the point along it, the nearest most.
                    let out = spheres
                        .iter()
                        .min_by(|a, b| {
                            (a.center.distance(at) - a.radius)
                                .total_cmp(&(b.center.distance(at) - b.radius))
                        })
                        .map_or(Vec3::Y, |s| (at - s.center).normalize_or(Vec3::Y));
                    let reach = REACH + LAYERS;
                    let mut near = Vec::new();
                    for (q, p) in pos.iter().enumerate() {
                        if p.distance(at) > reach + 0.05 {
                            continue;
                        }
                        for &t in st.of.of(q) {
                            let d = texel_pos(t as usize) - at;
                            let along = d.dot(out);
                            let side = (d - out * along).length();
                            if along.abs() < reach && side < 2.0 * SPOT {
                                near.push((t as usize, (-(side / SPOT).powi(2)).exp()));
                            }
                        }
                    }
                    let total: f32 = near.iter().map(|n| n.1).sum();
                    if total > 0.0 {
                        let units = (liters / st.stain.cap as f64) as f32;
                        for (t, wt) in near {
                            st.stain.deposit(t, units * wt / total);
                        }
                    } else {
                        books.straight += liters;
                        books.to_water.push((at, liters));
                    }
                }
                (_, Some(k)) => {
                    books.straight += liters;
                    books.to_water.push((path[k], liters));
                }
                _ => {
                    // It falls from where it leaves the body.
                    let at = *path.last().unwrap_or(&Vec3::ZERO);
                    books.skin_dripped += liters;
                    books.skin_pool.0 = at;
                    books.skin_pool.1 += liters as f32;
                }
            }
        }
        while books.skin_pool.1 >= DROP_LITERS {
            books.skin_pool.1 -= DROP_LITERS;
            drops.list.push(BloodDrop {
                pos: books.skin_pool.0 - Vec3::Y * 0.004,
                vel: Vec3::ZERO,
                liters: DROP_LITERS,
            });
        }

        if st.stain.act.is_empty() {
            continue;
        }
        // Heights on the rows the stain needs, then the step on the cloth's clock.
        let rows = st.stain.rows(w, h);
        for y in (0..h).filter(|&y| rows[y]) {
            for t in y * w..(y + 1) * w {
                if sheet.panel[t] != NONE {
                    st.stain.z[t] = sheet.bilerp(t, &vy);
                }
            }
        }
        st.stain.step(
            &sheet,
            &wet.state.s,
            &wet.state.under,
            step * wet_args.lapse,
            wet_args.dry_rate(),
            wet_args.dry_scale * args.age,
        );

        // Drips gather at the nearest particle; washed blood goes to the water where it is.
        let cap = st.stain.cap;
        let mut washed: Vec<(u32, f64)> = Vec::new();
        let list: Vec<u32> = st
            .stain
            .act
            .iter()
            .chain(&st.stain.cleared)
            .copied()
            .collect();
        for &t in &list {
            let t = t as usize;
            let q = sheet.particle[t];
            if q == u32::MAX {
                continue;
            }
            let d = std::mem::take(&mut st.stain.drip[t]);
            if d > 0.0 {
                st.pool[q as usize] += d * cap;
            }
            let wsh = std::mem::take(&mut st.stain.wash[t]);
            if wsh > 0.0 {
                washed.push((q, wsh as f64 * cap as f64));
            }
        }
        washed.sort_unstable_by_key(|x| x.0);
        let mut k = 0;
        while k < washed.len() {
            let (q, mut l) = washed[k];
            k += 1;
            while k < washed.len() && washed[k].0 == q {
                l += washed[k].1;
                k += 1;
            }
            books.to_water.push((pos[q as usize], l));
        }
        for (q, pool) in st.pool.iter_mut().enumerate() {
            while *pool >= DROP_LITERS {
                *pool -= DROP_LITERS;
                drops.list.push(BloodDrop {
                    pos: pos[q] - Vec3::Y * 0.004,
                    vel: Vec3::ZERO,
                    liters: DROP_LITERS,
                });
            }
        }

        // The map, on the stain's texels and those it left.
        if let Some(mut img) = images.get_mut(&st.map)
            && let Some(px) = img.data.as_mut()
        {
            let s = &st.stain;
            for &t in &list {
                let t = t as usize;
                let b = s.b[t];
                let p = &mut px[t * 4..t * 4 + 4];
                if b <= 0.0 {
                    p.fill(0);
                    continue;
                }
                let liquid = (s.l[t] / b).clamp(0.0, 1.0);
                let v = if args.view {
                    [
                        (b / 2.0).min(1.0).sqrt(),
                        (s.ox[t] / b).clamp(0.0, 1.0),
                        liquid,
                        1.0,
                    ]
                } else {
                    let tr = st.optics.transmit(b, s.ox[t], s.hc[t]);
                    [1.0 - tr[0], 1.0 - tr[1], 1.0 - tr[2], liquid * b.min(1.0)]
                };
                for c in 0..4 {
                    p[c] = (v[c] * 255.0).round() as u8;
                }
            }
            for &[gt, src] in &sheet.gutter {
                let (gt, src) = (gt as usize * 4, src as usize * 4);
                px.copy_within(src..src + 4, gt);
            }
        }
        st.stain.cleared.clear();
    }
    let took = t0.elapsed().as_secs_f64();
    books.busy[0] += took;
    books.peak = books.peak.max(took);
}

fn spawn_drops(
    mut commands: Commands,
    mut drops: ResMut<BloodDrops>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    // A blood drop: 4.6 mm across for 0.05 mL, stretched as it falls.
    let mesh = meshes.add(Sphere::new(0.0023).mesh().uv(8, 6));
    let mat = mats.add(StandardMaterial {
        base_color: Color::linear_rgb(0.25, 0.004, 0.003),
        perceptual_roughness: 0.15,
        reflectance: 0.5,
        ..default()
    });
    for _ in 0..MAX_DROPS {
        let e = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_scale(Vec3::new(1.0, 1.8, 1.0)),
                Visibility::Hidden,
                BloodDropMesh,
                bevy::light::NotShadowCaster,
                Name::new("blood drop"),
            ))
            .id();
        drops.pool.push(e);
    }
}

/// Drops fall and land: in water they join the river or the pond, elsewhere they are booked on
/// the ground.
#[allow(clippy::too_many_arguments)]
fn fall_drops(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    world: Option<Res<crate::walk::WalkWorld>>,
    mut gravel: Option<ResMut<crate::gravel::Gravel>>,
    clock: Res<crate::ripple::PondClock>,
    mut events: ResMut<crate::ripple::PondEvents>,
    mut drops: ResMut<BloodDrops>,
    mut books: ResMut<StainBooks>,
    mut shown: Query<(&mut Transform, &mut Visibility), With<BloodDropMesh>>,
) {
    let t0 = std::time::Instant::now();
    let dt = frame_dt(&cli, &time);
    let pond = crate::pond::pond_water(&river.bed);
    let drops = &mut *drops;
    let books = &mut *books;
    drops.list.retain_mut(|d| {
        d.vel.y -= 9.81 * dt;
        d.pos += d.vel * dt;
        let p = d.pos.xz();
        if let Some(s) = wet::water_surface(&river, pond.as_ref(), p)
            && d.pos.y <= s
        {
            if pond.as_ref().is_some_and(|w| w.covers(p.x, p.y, 0.0)) {
                events.push(crate::ripple::PondEvent {
                    at: p,
                    time: clock.0,
                    strength: 0.035,
                    kind: crate::ripple::PondEventKind::Plop,
                });
            }
            books.landed_water += d.liters as f64;
            books.to_water.push((d.pos, d.liters as f64));
            return false;
        }
        let ground = world.as_ref().map_or(f32::MIN, |w| w.ground(&river.bed, p));
        // On the dry garden's gravel, blood lands on the sand's surface and stays there.
        let uv = crate::scenery::garden_uv(p.x, p.y);
        let on_gravel = (0.0..crate::scenery::GARDEN_U).contains(&uv.x)
            && (0.0..crate::scenery::GARDEN_V).contains(&uv.y);
        if on_gravel && let Some(g) = gravel.as_deref_mut() {
            let top = g.height_at(uv).max(ground);
            if d.pos.y <= top {
                let (du, dv) = (g.field.du, g.field.dv);
                g.blood.land(uv.x / du, uv.y / dv, d.liters);
                books.landed_ground += d.liters as f64;
                books.landed_gravel += d.liters as f64;
                return false;
            }
            return true;
        }
        if d.pos.y <= ground {
            books.landed_ground += d.liters as f64;
            return false;
        }
        true
    });
    for (k, &e) in drops.pool.iter().enumerate() {
        let Ok((mut tf, mut vis)) = shown.get_mut(e) else {
            continue;
        };
        if let Some(d) = drops.list.get(k) {
            tf.translation = d.pos;
            if *vis != Visibility::Inherited {
                *vis = Visibility::Inherited;
            }
        } else if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
    }
    books.busy[1] += t0.elapsed().as_secs_f64();
}

/// Hands the blood for the water to the river and the pond (`blood::BloodSources`), at the rate
/// that puts it all in this frame.
fn feed_water(
    time: Res<Time>,
    mut books: ResMut<StainBooks>,
    mut sources: ResMut<crate::blood::BloodSources>,
) {
    // `blood::feed_blood` books rate * dt with the same clock.
    let dt = time.delta_secs().min(0.1);
    if dt <= 0.0 {
        return;
    }
    for (p, l) in books.to_water.drain(..) {
        sources.bleed(p, (l / dt as f64) as f32);
    }
}

/// Every 600 frames: the systems' cost and the books.
fn report(
    drops: Res<BloodDrops>,
    gravel: Option<Res<crate::gravel::Gravel>>,
    stains: Query<&Stained>,
    wounds: Query<&Wounds>,
    mut books: ResMut<StainBooks>,
    sources: Res<crate::blood::BloodSources>,
) {
    books.frames += 1;
    if !books.frames.is_multiple_of(600) {
        return;
    }
    let ms = books.busy.map(|b| b * 1e3 / 600.0);
    let (mut held, mut led, mut pools, mut texels, mut liquid) =
        (0.0, Ledger::default(), 0.0f64, 0, 0.0f64);
    let mut peak = 0.0f32;
    for s in &stains {
        held += s.stain.held();
        led.deposited += s.stain.ledger.deposited;
        led.washed += s.stain.ledger.washed;
        led.dripped += s.stain.ledger.dripped;
        pools += s.pool.iter().map(|&p| p as f64).sum::<f64>();
        texels += s.stain.act.len();
        liquid += s
            .stain
            .act
            .iter()
            .map(|&t| s.stain.l[t as usize] as f64)
            .sum::<f64>()
            * s.stain.cap as f64;
        peak = s
            .stain
            .act
            .iter()
            .map(|&t| s.stain.b[t as usize])
            .fold(peak, f32::max);
    }
    let pending: f64 = wounds.iter().map(Wounds::pending).sum();
    let flight: f64 = drops.list.iter().map(|d| d.liters as f64).sum();
    let ml = 1e3;
    // The blood that left the wounds, against where it is now.
    let off = books.bled
        - pending
        - held
        - books.straight
        - led.washed
        - (books.landed_water + books.landed_ground + flight + pools + books.skin_pool.1 as f64);
    let met = books.met.map_or(String::from("none"), |(p, d)| {
        format!(
            "({:.2}, {:.2}, {:.2}) {:.0} cm down",
            p.x,
            p.y,
            p.z,
            d * 100.0
        )
    });
    debug!(
        "stain: {:.4} ms a frame (longest {:.3} ms), drops {:.4} ms (means of 600); bled {:.3} mL; in the cloth {:.3} mL ({:.3} liquid) on {} texels, peak {:.2}; washed out {:.3} mL; straight into the water {:.3} mL; dripped from the cloth {:.3} mL and the skin {:.3} mL; landed in water {:.3} mL, on the ground {:.3} mL, falling {:.3} mL; books off by {:.2e} mL; the water took {:.3} mL (river {:.3}, pond {:.3}, missed {:.3}); blood met the cloth at {}; nearest cloth to the wound {:.1} cm",
        ms[0],
        books.peak * 1e3,
        ms[1],
        books.bled * ml,
        held * ml,
        liquid * ml,
        texels,
        peak,
        led.washed * ml,
        books.straight * ml,
        led.dripped * ml,
        books.skin_dripped * ml,
        books.landed_water * ml,
        books.landed_ground * ml,
        flight * ml,
        off * ml,
        (sources.river_liters + sources.pond_liters + sources.missed_liters) * ml,
        sources.river_liters * ml,
        sources.pond_liters * ml,
        sources.missed_liters * ml,
        met,
        books.gap * 100.0
    );
    if let Some(g) = gravel.as_deref()
        && books.landed_gravel > 0.0
    {
        debug!(
            "stain: on the gravel {:.3} mL landed, {:.3} mL held on {} points (books off by {:.2e} mL)",
            books.landed_gravel * ml,
            g.blood.held() * ml,
            g.blood.points(),
            (books.landed_gravel - g.blood.held()) * ml
        );
    }
    books.busy = [0.0; 2];
    books.peak = 0.0;
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::wet::{D_LW, Wetness};

    /// Least squares h = a + b sqrt(t); returns (b^2, r2).
    fn fit(samples: &[(f32, f32)]) -> (f32, f32) {
        let n = samples.len() as f32;
        let mx = samples.iter().map(|p| p.0).sum::<f32>() / n;
        let my = samples.iter().map(|p| p.1).sum::<f32>() / n;
        let sxy: f32 = samples.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
        let sxx: f32 = samples.iter().map(|(x, _)| (x - mx) * (x - mx)).sum();
        let syy: f32 = samples.iter().map(|(_, y)| (y - my) * (y - my)).sum();
        let b = sxy / sxx;
        (b * b, sxy * sxy / (sxx * syy))
    }

    /// The front's distance from row `edge` along column 1, where `v` falls through `v0`.
    fn front(v: &[f32], cols: usize, rows: usize, edge: usize, v0: f32) -> f32 {
        let s = |y: usize| v[y * cols + 1];
        for y in edge..rows - 1 {
            if s(y + 1) < v0 {
                let f = ((s(y) - v0) / (s(y) - s(y + 1)).max(1e-6)).clamp(0.0, 1.0);
                return (y as f32 + f - edge as f32 + 0.5) * TEXEL;
            }
        }
        rows as f32 * TEXEL
    }

    /// Through dry cotton blood wicks at about a fifth of water's rate: on a flat strip fed from
    /// one end, both fronts follow Lucas-Washburn's square root of time, and blood's coefficient
    /// is 0.22 of water's, the ratio of surface tension over viscosity.
    #[test]
    fn dry_cloth_wicks_blood_at_a_fifth_of_waters_rate() {
        let (cols, rows, edge) = (3, 200, 4);
        let sheet = Sheet::strip(cols, rows);
        let times = [120.0f32, 240.0, 480.0, 960.0, 1920.0, 3840.0];

        let mut water = Wetness::new(&sheet, 0.15);
        for t in 0..edge * cols {
            water.under[t] = true;
        }
        let mut stain = Stain::new(&sheet, 0.15);
        let dry = vec![0.0; cols * rows];
        let none = vec![false; cols * rows];
        let (mut ws, mut bs) = (Vec::new(), Vec::new());
        let mut time = 0.0;
        for &target in &times {
            while time < target - 1e-3 {
                water.step(&sheet, 0.5, 0.0);
                // The reservoir: the first rows kept full of liquid blood.
                for t in 0..edge * cols {
                    let top = 1.0 - stain.l[t];
                    stain.deposit(t, top);
                }
                stain.step(&sheet, &dry, &none, 0.5, 0.0, 0.0);
                time += 0.5;
            }
            ws.push((time.sqrt(), front(&water.s, cols, rows, edge, 0.25)));
            bs.push((time.sqrt(), front(&stain.b, cols, rows, edge, 0.25)));
        }
        let (bw, rw) = fit(&ws);
        let (bb, rb) = fit(&bs);
        for k in 0..times.len() {
            println!(
                "t {:5.0} s: water's front {:5.1} mm, blood's {:5.1} mm",
                times[k],
                ws[k].1 * 1e3,
                bs[k].1 * 1e3
            );
        }
        println!(
            "water b^2 {:.3} mm2/s (r2 {rw:.5}), blood b^2 {:.3} mm2/s (r2 {rb:.5}): ratio {:.3}, surface tension over viscosity gives {:.3}",
            bw * 1e6,
            bb * 1e6,
            bb / bw,
            wicking_ratio()
        );
        assert!((bw / D_LW - 1.0).abs() < 0.1);
        assert!(rb > 0.995, "blood's front does not follow sqrt(t): r2 {rb}");
        assert!((0.16..0.26).contains(&(bb / bw)), "ratio {}", bb / bw);
        assert!((bb / bw / wicking_ratio() - 1.0).abs() < 0.15);
    }

    /// The stain's size and depth: texels past `min`, the peak, and the mean over them.
    fn spread(st: &Stain, min: f32) -> (usize, f32, f32) {
        let over: Vec<f32> = st.b.iter().copied().filter(|&b| b > min).collect();
        let peak = over.iter().copied().fold(0.0, f32::max);
        (
            over.len(),
            peak,
            over.iter().sum::<f32>() / over.len().max(1) as f32,
        )
    }

    /// A flat square, a wound's 0.5 mL in its middle over 10 s, then ten minutes: on dry cloth and
    /// on cloth already wet in the capillary band (saturation 0.6). Returns the stain.
    fn bleed_on(s0: f32) -> Stain {
        let n = 81;
        let sheet = Sheet::strip(n, n);
        let mut st = Stain::new(&sheet, 0.15);
        let s = vec![s0; n * n];
        let none = vec![false; n * n];
        let units = 5e-4 / st.cap; // 0.5 mL
        let c = n / 2;
        let mid: Vec<usize> = (c - 2..=c + 2)
            .flat_map(|y| (c - 2..=c + 2).map(move |x| y * n + x))
            .collect();
        for k in 0..600 {
            if k < 100 {
                for &t in &mid {
                    st.deposit(t, units / 100.0 / mid.len() as f32);
                }
            }
            st.step(&sheet, &s, &none, 1.0, 0.0, 0.0);
        }
        st
    }

    /// The same blood spreads wider and paler on wet cloth than on dry.
    #[test]
    fn wet_cloth_spreads_wider_and_paler() {
        let optics = Optics::new(0.15);
        let dry = bleed_on(0.0);
        let wet = bleed_on(0.6);
        let (n_dry, peak_dry, mean_dry) = spread(&dry, 0.01);
        let (n_wet, peak_wet, mean_wet) = spread(&wet, 0.01);
        let green = |st: &Stain| {
            let (_, _, m) = spread(st, 0.01);
            optics.transmit(m, 0.0, 0.0)[1]
        };
        println!(
            "dry: {n_dry} texels, peak {peak_dry:.3}, mean {mean_dry:.3}, dripped {:.2} mL; wet: {n_wet} texels, peak {peak_wet:.3}, mean {mean_wet:.3}, dripped {:.2} mL; green through the mean: dry {:.3}, wet {:.3}",
            dry.ledger.dripped * 1e3,
            wet.ledger.dripped * 1e3,
            green(&dry),
            green(&wet)
        );
        assert!(
            dry.ledger.dripped < 1e-4 && wet.ledger.dripped < 1e-4,
            "it dripped"
        );
        assert!(
            n_wet as f32 > 1.5 * n_dry as f32,
            "not wider: {n_wet} against {n_dry}"
        );
        assert!(
            mean_wet < 0.7 * mean_dry,
            "not paler: {mean_wet} against {mean_dry}"
        );
        assert!(green(&wet) > green(&dry));
    }

    /// Every drop of blood is accounted for: put in, washed out under water, dripped off a hung
    /// strip's hem and overfull texels, against what the cloth holds, through drying and aging.
    #[test]
    fn the_blood_balances() {
        let (cols, rows) = (9, 120);
        let sheet = Sheet::strip(cols, rows);
        let mut st = Stain::new(&sheet, 0.15);
        for y in 0..rows {
            for x in 0..cols {
                st.z[y * cols + x] = y as f32 * TEXEL;
            }
        }
        let mut s = vec![0.0; cols * rows];
        let mut under = vec![false; cols * rows];
        // A wet lower half, and a heavy bleed in it, which runs down to the water.
        for t in 0..cols * 60 {
            s[t] = 0.7;
        }
        let dry = 50.0 / (wet::DRY_HOURS * 3600.0);
        for k in 0..2400 {
            if k < 300 {
                for x in 3..6 {
                    st.deposit(40 * cols + x, 0.1);
                }
            }
            // And a heavy one at the hem, which overflows and runs off it.
            if k < 20 {
                st.deposit(cols + 4, 0.5);
            }
            // Dipped in water for a while.
            let dip = (1200..1500).contains(&k);
            for t in 0..cols * 30 {
                under[t] = dip;
            }
            st.step(&sheet, &s, &under, 0.25, dry, 5000.0);
        }
        let l = st.ledger;
        let held = st.held();
        println!(
            "deposited {:.4} mL, washed {:.4} mL, dripped {:.4} mL, held {:.4} mL",
            l.deposited * 1e3,
            l.washed * 1e3,
            l.dripped * 1e3,
            held * 1e3
        );
        assert!(l.washed > 0.0 && l.dripped > 0.0 && held > 0.0);
        let err = (l.deposited - l.washed - l.dripped - held).abs();
        assert!(
            err < 1e-4 * l.deposited,
            "off by {err:e} of {:e}",
            l.deposited
        );
        let waiting: f64 = (st.drip.iter().sum::<f32>() as f64
            + st.wash.iter().sum::<f32>() as f64)
            * st.cap as f64;
        assert!((waiting - l.washed - l.dripped).abs() < 1e-4 * l.deposited);
    }

    /// Drying turns the stain from red toward brown and leaves a darker rim: the texels on the
    /// stain's edge hold more blood than those just inside them.
    #[test]
    fn drying_browns_the_stain_and_leaves_a_rim() {
        let optics = Optics::new(0.15);
        let n = 61;
        let sheet = Sheet::strip(n, n);
        let run = || {
            let mut st = Stain::new(&sheet, 0.15);
            let s = vec![0.0; n * n];
            let none = vec![false; n * n];
            let c = n / 2;
            for y in c - 1..=c + 1 {
                for x in c - 1..=c + 1 {
                    st.deposit(y * n + x, 1.0);
                }
            }
            // Wick for ten minutes with no drying, then dry with the chemistry fast.
            for _ in 0..600 {
                st.step(&sheet, &s, &none, 1.0, 0.0, 0.0);
            }
            let wet = st.b.clone();
            let fresh = (0..n * n)
                .map(|t| optics.transmit(st.b[t], st.ox[t], st.hc[t]))
                .collect::<Vec<_>>();
            let rate = 200.0 / (wet::DRY_HOURS * 3600.0);
            for _ in 0..1200 {
                st.step(&sheet, &s, &none, 1.0, rate, 400.0);
            }
            (st, wet, fresh)
        };
        let (st, before, fresh) = run();
        assert!(st.l.iter().all(|&l| l == 0.0), "not dry");
        // Red toward brown: the green and blue a soaked texel lets back rise against its red.
        let c = (n / 2) * n + n / 2;
        let aged = optics.transmit(st.b[c], st.ox[c], st.hc[c]);
        println!(
            "middle: fresh T {:?}, aged T {:?}, oxidized {:.2}, hemichrome {:.2}",
            fresh[c],
            aged,
            st.ox[c] / st.b[c],
            st.hc[c] / st.b[c]
        );
        assert!(st.ox[c] / st.b[c] > 0.8);
        assert!(aged[0] < fresh[c][0], "the red does not darken");
        assert!(aged[1] / aged[0] > fresh[c][1] / fresh[c][0], "not browner");
        // The rim: stain texels with a neighbor outside the stain, against those two texels in.
        let inside = |t: usize, v: &[f32]| v[t] >= EDGE_B;
        let edge_of = |v: &[f32], t: usize| {
            let (x, y) = (t % n, t / n);
            inside(t, v)
                && [
                    (x > 0, t.wrapping_sub(1)),
                    (x + 1 < n, t + 1),
                    (y > 0, t.wrapping_sub(n)),
                    (y + 1 < n, t + n),
                ]
                .iter()
                .any(|&(ok, m)| ok && !inside(m, v))
        };
        let ring = |v: &[f32]| -> (f32, f32) {
            let rim: Vec<usize> = (0..n * n).filter(|&t| edge_of(v, t)).collect();
            // Texels two steps in from the rim (by distance to the middle).
            let mid = Vec2::splat((n / 2) as f32);
            let at = |t: usize| Vec2::new((t % n) as f32, (t / n) as f32);
            let r_rim = rim.iter().map(|&t| at(t).distance(mid)).sum::<f32>() / rim.len() as f32;
            let band: Vec<usize> = (0..n * n)
                .filter(|&t| inside(t, v) && (at(t).distance(mid) - (r_rim - 2.5)).abs() < 1.0)
                .collect();
            let m = |l: &[usize]| l.iter().map(|&t| v[t]).sum::<f32>() / l.len().max(1) as f32;
            (m(&rim), m(&band))
        };
        let (rim0, in0) = ring(&before);
        let (rim1, in1) = ring(&st.b);
        println!(
            "before drying: rim {rim0:.3}, inside {in0:.3}; dried: rim {rim1:.3}, inside {in1:.3}"
        );
        assert!(rim1 > in1 * 1.2, "no rim: {rim1} against {in1}");
        assert!(rim1 / in1 > rim0 / in0, "the rim did not grow on drying");
    }

    /// The run of blood down a vertical chain of spheres reaches the lowest and leaves it.
    #[test]
    fn blood_runs_down_the_body() {
        let spheres: Vec<BodySphere> = (0..5)
            .map(|k| BodySphere {
                center: Vec3::new(0.0, 1.0 - 0.1 * k as f32, 0.0),
                radius: 0.06,
                bone: 0,
            })
            .collect();
        let path = trickle(&spheres, Vec3::new(0.06, 1.0, 0.0), 0.0);
        let end = *path.last().unwrap();
        println!(
            "{} steps, from (0.06, 1.0) to ({:.3}, {:.3})",
            path.len(),
            end.x,
            end.y
        );
        assert!(end.y < 0.6 && end.y > 0.5, "ended at {end}");
        assert!(path.windows(2).all(|p| p[1].y < p[0].y));
    }

    /// Where the body's bones sit in the rest frame, for picking `--bleed` points:
    /// `cargo test --release stain_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn stain_probe() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(crate::body::BODY_GLB);
        let sk = Skeleton::load(&path).expect("body.glb");
        for (i, n) in sk.names.iter().enumerate() {
            let p = sk.model[i].p;
            println!("{n:>16}: ({:6.3}, {:6.3}, {:6.3})", p.x, p.y, p.z);
        }
    }
}
