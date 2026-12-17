//! Water in the kimono (phase 3): a saturation map over the pattern's atlas, soaked where the
//! cloth is under water, wicked up the cloth by capillary suction, drained down it by gravity,
//! dripped from its low edges, and dried at a set rate.
//!
//! The state is a saturation `s` per atlas texel (4 mm of cloth, `kimono::TEXEL`): 0 dry, 1 the
//! most water the cotton holds, [`CAPACITY`] grams of water per gram of fabric. Water moves
//! between neighboring texels of a panel, and across seams through the links `Sheet::new`
//! builds from `Garment::seams`, by Richards' equation for unsaturated flow in a porous sheet:
//! the flux between two texels is the conductivity `K(s)` of the texel it leaves times the drop
//! in total head, the capillary head `psi(s)` plus the height. Three bands of saturation:
//!
//! * below [`S_BOUND`] the water sits in the fibers (cotton's water retention: it stays put
//!   until it evaporates), conducts nothing, and pulls hard on water next to it;
//! * from [`S_BOUND`] to [`S_FREE`] it is capillary water between the yarns, held at a suction
//!   that falls from [`H_EQ`] to 0, conducting at `K_CAP`;
//! * above [`S_FREE`] it is free water at no suction, which drains under gravity at `K_FREE`
//!   and leaves the cloth as drops at a free edge below it (the hem, a cuff).
//!
//! A sharp front with a fixed suction behind it is Green and Ampt's picture, and in a sheet it
//! gives Lucas-Washburn's rise: a front at height `h` above free water moves at
//! `dh/dt = (D / 2) (1 / h - 1 / H_EQ)`, so `h^2 = D t` while gravity is small and the front
//! stops at `H_EQ`. We take D = 1.54 mm2/s and H_EQ = 29 mm, the cotton yarn of the plan's
//! wicking source (`docs/research/2026-12-17-cloth-blood-notes/wet-cloth.md`, a search snippet,
//! not opened), and `K_CAP` is calibrated against them by `the_rise_follows_lucas_washburn`.
//!
//! Every gram is booked: water soaked in from the river or the pond (net of what drains back
//! into it), dripped off, and evaporated, against the water held, in [`Ledger`].
//!
//! The game side: [`WetPlugin`] gives each kimono a real `wet_map` (red: wetness, green: skin
//! showing through, blue: the debug view), finds the water line from the river's read-back and
//! the pond's level, makes the cloth heavier and limper as it wets (`Cloth::mass`, `stiff`,
//! `wet`), and drops water from the hem as small falling drops that ring the pond.
//!
//! `--dry-scale S` speeds the drying by S. `--wet-lapse N` runs the whole wetness clock (wicking,
//! draining and drying) N times faster than the game, for shots and play: a five-minute wick in
//! a few seconds. `--wet-view` paints the map's wetness as false color on the robe.
//!
//! The passes run on one thread: over the few dozen atlas rows a hem wets, waking rayon's
//! workers for each pass cost four times the work itself (measured: 2.3 ms against 0.59 ms a
//! substep).

use std::sync::Arc;

use bevy::{asset::RenderAssetUsages, prelude::*, render::render_resource::*};

use crate::cloth::{Kimono, KimonoMaterial};
use crate::kimono::{Garment, TEXEL};
use crate::{Cli, River};

// ---------------------------------------------------------------------------------------------
// Constants, with where each comes from
// ---------------------------------------------------------------------------------------------

/// Lucas-Washburn's coefficient for cotton yarn and water, m^2/s: 1.54 mm^2/s (search snippet of
/// "Dynamics of capillary rise in yarns", not opened; `wet-cloth.md`). A yarn number, not a hem
/// number. `K_CAP` is calibrated against it (`the_rise_follows_lucas_washburn`).
#[cfg_attr(not(test), allow(dead_code))]
pub const D_LW: f32 = 1.54e-6;
/// The height capillary suction lifts water above free water in the cloth, m: the same study's
/// equilibrium rise of 29 mm (snippet).
pub const H_EQ: f32 = 0.029;
/// Water the cotton holds when soaked, grams per gram of fabric. No source gave it; the plan
/// starts at 1.0 (an estimate), which makes a soaked robe twice its dry weight.
pub const CAPACITY: f32 = 1.0;
/// Saturation held inside the fibers, which no suction moves: cotton's water retention value
/// after centrifuging is about 0.45 g/g (an estimate from textile handbooks, not a source we
/// opened), out of [`CAPACITY`].
pub const S_BOUND: f32 = 0.45;
/// Saturation above which water is free between the yarns, at no suction, and drains (an
/// estimate).
pub const S_FREE: f32 = 0.8;
/// Extra suction dry fibers pull with, as a share of [`H_EQ`], at s = 0 (an estimate): it fills
/// the fibers at the front before the yarns conduct.
const ABSORB: f32 = 0.25;
/// Conductivity of capillary water at [`S_FREE`], m/s: calibrated so the front follows
/// `h^2 = D_LW t` (the test `the_rise_follows_lucas_washburn` measures it).
pub const K_CAP: f32 = 4.8e-5;
/// Conductivity of free water when soaked, m/s (an estimate: a soaked band drains to dripping
/// in tens of seconds, as a wrung hem does).
pub const K_FREE: f32 = 2.0e-3;
/// Hours a soaked robe takes to dry in still air: the DTIC report's cotton lawn (100 g/m2)
/// dried in 2.25 h and cotton duck (362 g/m2) in 5.5 h (snippet, ADA276420); our 150 g/m2
/// cotton lies between, at 2.9 h by the fabric's weight. Drying runs at a constant rate (the
/// first, constant-rate stage of drying a wet porous sheet).
pub const DRY_HOURS: f32 = 2.9;
/// A drop falling from cloth, kg: about 0.05 mL, a water drop's usual size.
pub const DROP_KG: f32 = 5.0e-5;
/// Seconds for cloth under water to fill.
const SOAK_SECONDS: f32 = 0.3;
/// Longest wet substep, s: the explicit scheme's limit is free water's drainage, at about
/// 0.4 s (a fifth of the free band crosses a texel at `K_FREE`).
const MAX_SUBSTEP: f32 = 0.25;
/// Wet time between updates of the map in the game, s.
const UPDATE: f32 = 0.1;

/// Capillary head (m, negative is suction) of cloth at saturation `s`.
#[inline]
pub fn head(s: f32) -> f32 {
    if s >= S_FREE {
        0.0
    } else if s >= S_BOUND {
        -H_EQ * (S_FREE - s) / (S_FREE - S_BOUND)
    } else {
        -H_EQ * (1.0 + ABSORB * (S_BOUND - s) / S_BOUND)
    }
}

/// Hydraulic conductivity (m/s) of cloth at saturation `s`.
#[inline]
pub fn conduct(s: f32) -> f32 {
    if s <= S_BOUND {
        0.0
    } else if s <= S_FREE {
        let t = (s - S_BOUND) / (S_FREE - S_BOUND);
        K_CAP * t * t
    } else {
        let t = ((s - S_FREE) / (1.0 - S_FREE)).min(1.0);
        K_CAP + K_FREE * t * t
    }
}

/// Water a texel holds when soaked, kg, for a fabric of `areal` kg/m^2.
pub fn texel_water(areal: f32) -> f32 {
    areal * CAPACITY * TEXEL * TEXEL
}

// ---------------------------------------------------------------------------------------------
// The sheet: which texels are cloth, and how they join
// ---------------------------------------------------------------------------------------------

/// No panel.
const NONE: u16 = u16::MAX;

/// The atlas as cloth: each texel's panel, its place in the panel's grid, its particle, and the
/// links between texels that seams join.
pub struct Sheet {
    pub w: usize,
    pub h: usize,
    /// Per texel: its panel, or `NONE` in the gutter.
    pub panel: Vec<u16>,
    /// Per texel: the render vertex at the low corner of its grid cell, and where in the cell
    /// it lies (0 to 1 along u and v).
    corner: Vec<u32>,
    frac: Vec<[f32; 2]>,
    /// Per panel: grid vertices along u (the vertex stride along v).
    nu: Vec<u32>,
    /// Per texel: the particle nearest it (`u32::MAX` in the gutter).
    pub particle: Vec<u32>,
    /// Texels joined across a seam or a fold.
    pub links: Vec<[u32; 2]>,
    /// Texels on a free edge, with the texel inside them: where water can drip off.
    pub edges: Vec<[u32; 2]>,
    /// Gutter texels next to a panel and the panel texel to copy, so the map's filtering does
    /// not darken the panels' edges toward the empty gutter.
    pub(crate) gutter: Vec<[u32; 2]>,
}

impl Sheet {
    /// The sheet of a garment's atlas.
    pub fn new(g: &Garment) -> Self {
        let (w, h) = (g.atlas.x as usize, g.atlas.y as usize);
        let n = w * h;
        let mut panel = vec![NONE; n];
        let mut corner = vec![0u32; n];
        let mut frac = vec![[0.0f32; 2]; n];
        let mut particle = vec![u32::MAX; n];
        for (k, p) in g.panels.iter().enumerate() {
            let [x0, y0, pw, ph] = p.rect.map(|v| v as usize);
            for ty in y0..y0 + ph {
                let gv = ((ty - y0) as f32 + 0.5) / ph as f32 * (p.nv - 1) as f32;
                let j0 = (gv.floor() as usize).min(p.nv.saturating_sub(2));
                for tx in x0..x0 + pw {
                    let gu = ((tx - x0) as f32 + 0.5) / pw as f32 * (p.nu - 1) as f32;
                    let i0 = (gu.floor() as usize).min(p.nu.saturating_sub(2));
                    let t = ty * w + tx;
                    panel[t] = k as u16;
                    corner[t] = p.vert(i0, j0);
                    frac[t] = [gu - i0 as f32, gv - j0 as f32];
                    let v = p.vert(
                        (gu.round() as usize).min(p.nu - 1),
                        (gv.round() as usize).min(p.nv - 1),
                    );
                    particle[t] = g.particle[v as usize];
                }
            }
        }
        let nu = g.panels.iter().map(|p| p.nu as u32).collect();

        // Seams: walk each pair of stitched edges in texel steps and link the texels facing
        // each other.
        let texel_of = |v: u32| -> Vec2 {
            let p = &g.panels[g.vpanel[v as usize] as usize];
            let [x0, y0, pw, ph] = p.rect.map(|v| v as f32);
            let at = g.uv[v as usize] * g.atlas.as_vec2() - 0.5;
            Vec2::new(at.x.clamp(x0, x0 + pw - 1.0), at.y.clamp(y0, y0 + ph - 1.0))
        };
        let mut links = std::collections::BTreeSet::new();
        for seam in &g.seams {
            for k in 0..seam.a.len().min(seam.b.len()) {
                let next = (k + 1).min(seam.a.len().min(seam.b.len()) - 1);
                let (a0, a1) = (texel_of(seam.a[k]), texel_of(seam.a[next]));
                let (b0, b1) = (texel_of(seam.b[k]), texel_of(seam.b[next]));
                let steps = (a0.distance(a1).max(b0.distance(b1)).ceil() as usize).max(1);
                for s in 0..=steps {
                    let f = s as f32 / steps as f32;
                    let (a, b) = (a0.lerp(a1, f).round(), b0.lerp(b1, f).round());
                    let ta = (a.y as usize * w + a.x as usize) as u32;
                    let tb = (b.y as usize * w + b.x as usize) as u32;
                    if ta != tb && panel[ta as usize] != NONE && panel[tb as usize] != NONE {
                        links.insert([ta.min(tb), ta.max(tb)]);
                    }
                }
            }
        }
        let links: Vec<[u32; 2]> = links.into_iter().collect();
        let mut sheet = Self {
            w,
            h,
            panel,
            corner,
            frac,
            nu,
            particle,
            links,
            edges: Vec::new(),
            gutter: Vec::new(),
        };
        sheet.find_edges();
        sheet
    }

    /// A single upright panel `w` by `h` texels with no seams, for the tests: row 0 at the
    /// bottom edge.
    #[cfg(test)]
    pub fn strip(w: usize, h: usize) -> Self {
        let n = w * h;
        let mut sheet = Self {
            w,
            h,
            panel: vec![0; n],
            corner: vec![0; n],
            frac: vec![[0.0; 2]; n],
            nu: vec![2],
            particle: vec![0; n],
            links: Vec::new(),
            edges: Vec::new(),
            gutter: Vec::new(),
        };
        sheet.find_edges();
        sheet
    }

    fn same(&self, a: usize, b: usize) -> bool {
        self.panel[a] != NONE && self.panel[a] == self.panel[b]
    }

    /// Free edges (a panel texel with a missing neighbor and no seam link) and the gutter.
    fn find_edges(&mut self) {
        let (w, h) = (self.w, self.h);
        let mut linked = vec![false; w * h];
        for [a, b] in &self.links {
            linked[*a as usize] = true;
            linked[*b as usize] = true;
        }
        let mut edges = Vec::new();
        let mut gutter = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let t = y * w + x;
                let nb = |dx: isize, dy: isize| -> Option<usize> {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    (nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h)
                        .then(|| ny as usize * w + nx as usize)
                };
                if self.panel[t] == NONE {
                    // The nearest panel texel within the two-texel gutter.
                    let mut best = None;
                    'find: for r in 1..=2isize {
                        for (dx, dy) in [
                            (r, 0),
                            (-r, 0),
                            (0, r),
                            (0, -r),
                            (r, r),
                            (-r, -r),
                            (r, -r),
                            (-r, r),
                        ] {
                            if let Some(n) = nb(dx, dy)
                                && self.panel[n] != NONE
                            {
                                best = Some(n);
                                break 'find;
                            }
                        }
                    }
                    if let Some(n) = best {
                        gutter.push([t as u32, n as u32]);
                    }
                    continue;
                }
                if linked[t] {
                    continue;
                }
                for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                    let out = nb(dx, dy).filter(|&n| self.same(t, n));
                    let inward = nb(-dx, -dy).filter(|&n| self.same(t, n));
                    if out.is_none()
                        && let Some(i) = inward
                    {
                        edges.push([t as u32, i as u32]);
                    }
                }
            }
        }
        self.edges = edges;
        self.gutter = gutter;
    }

    /// A per-vertex value at texel `t`, bilinear over its grid cell.
    #[inline]
    pub(crate) fn bilerp(&self, t: usize, v: &[f32]) -> f32 {
        let c = self.corner[t] as usize;
        let nu = self.nu[self.panel[t] as usize] as usize;
        let [fu, fv] = self.frac[t];
        let a = v[c] + (v[c + 1] - v[c]) * fu;
        let b = v[c + nu] + (v[c + nu + 1] - v[c + nu]) * fu;
        a + (b - a) * fv
    }
}

// ---------------------------------------------------------------------------------------------
// The state and its step
// ---------------------------------------------------------------------------------------------

/// Where the water went, kg, since the start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ledger {
    /// Taken up from the river or the pond, less what drained back into it.
    pub soaked: f64,
    /// Left the cloth as drops.
    pub dripped: f64,
    /// Evaporated.
    pub evaporated: f64,
}

/// The wetness of one garment.
pub struct Wetness {
    /// Saturation per texel, 0 to 1.
    pub s: Vec<f32>,
    /// Height of each texel, m (world y in the game).
    pub z: Vec<f32>,
    /// Whether each texel is under water.
    pub under: Vec<bool>,
    /// Water waiting to fall from each texel, kg.
    pub drip: Vec<f32>,
    /// Water a texel holds when soaked, kg.
    pub cap: f32,
    pub ledger: Ledger,
    /// The first and last rows that hold water or lie under it; the rows the step works on
    /// (those and their neighbors), and the same as runs of rows.
    rows: (usize, usize),
    live: Vec<bool>,
    runs: Vec<(usize, usize)>,
    // Scratch: per texel, flux out through the east and the north face (saturation * m/s),
    // and the share of its outflow it can afford.
    fe: Vec<f32>,
    fn_: Vec<f32>,
    scale: Vec<f32>,
    /// Per texel: total head and conductivity; outflow through links and drips this substep;
    /// the links' and the drips' fluxes.
    hk: Vec<[f32; 2]>,
    extra: Vec<f32>,
    lf: Vec<f32>,
    df: Vec<f32>,
}

impl Wetness {
    pub fn new(sheet: &Sheet, areal: f32) -> Self {
        let n = sheet.w * sheet.h;
        Self {
            s: vec![0.0; n],
            z: vec![0.0; n],
            under: vec![false; n],
            drip: vec![0.0; n],
            cap: texel_water(areal),
            ledger: Ledger::default(),
            rows: (1, 0),
            live: vec![false; sheet.h],
            runs: Vec::new(),
            fe: vec![0.0; n],
            fn_: vec![0.0; n],
            scale: vec![1.0; n],
            hk: vec![[0.0; 2]; n],
            extra: vec![0.0; n],
            lf: Vec::new(),
            df: Vec::new(),
        }
    }

    /// Water held, kg.
    pub fn held(&self) -> f64 {
        self.s.iter().map(|&s| s as f64).sum::<f64>() * self.cap as f64
    }

    /// Whether any texel holds water or lies under it.
    pub fn active(&self) -> bool {
        self.rows.0 <= self.rows.1
    }

    /// Marks the rows that need stepping (those that hold water or lie under it, and their
    /// neighbors) as runs of rows. Panels side by side share the atlas's rows, and the collar
    /// runs down the fronts to the hem, so the wet rows need not be one block.
    pub fn find_rows(&mut self, sheet: &Sheet) {
        let (w, h) = (sheet.w, sheet.h);
        self.live.clear();
        self.live.resize(h, false);
        let mut lo = None;
        let mut hi = 0;
        for y in 0..h {
            let busy = self.s[y * w..(y + 1) * w].iter().any(|&s| s > 0.0)
                || self.under[y * w..(y + 1) * w].iter().any(|&u| u);
            if busy {
                lo.get_or_insert(y);
                hi = y;
                self.live[y.saturating_sub(1)..=(y + 1).min(h - 1)].fill(true);
            }
        }
        self.rows = lo.map_or((1, 0), |lo| (lo, hi));
        self.runs.clear();
        let mut y = 0;
        while y < h {
            if self.live[y] {
                let start = y;
                while y + 1 < h && self.live[y + 1] {
                    y += 1;
                }
                self.runs.push((start, y));
            }
            y += 1;
        }
    }

    /// The rows the last step worked on.
    pub fn live(&self) -> &[bool] {
        &self.live
    }

    /// Advances `dt` seconds of wet time, in substeps; `dry` is the evaporation rate in
    /// saturation per second.
    pub fn step(&mut self, sheet: &Sheet, dt: f32, dry: f32) {
        let n = (dt / MAX_SUBSTEP).ceil().max(1.0) as usize;
        for _ in 0..n {
            self.substep(sheet, dt / n as f32, dry);
        }
    }

    fn substep(&mut self, sheet: &Sheet, dt: f32, dry: f32) {
        self.find_rows(sheet);
        if !self.active() {
            return;
        }
        let w = sheet.w;
        let runs = std::mem::take(&mut self.runs);
        let r = dt / TEXEL;
        let cap = self.cap as f64;

        // Soak: cloth under water fills.
        let fill = 1.0 - (-dt / SOAK_SECONDS).exp();
        let mut soaked = 0.0f64;
        for &(y0, y1) in &runs {
            for t in y0 * w..(y1 + 1) * w {
                if self.under[t] && self.s[t] < 1.0 {
                    let ds = (1.0 - self.s[t]) * fill;
                    self.s[t] += ds;
                    soaked += ds as f64;
                }
            }
        }

        // Each texel's total head and conductivity.
        for &(y0, y1) in &runs {
            let (s, z) = (&self.s, &self.z);
            for (i, o) in self.hk[y0 * w..(y1 + 1) * w].iter_mut().enumerate() {
                let t = y0 * w + i;
                *o = [head(s[t]) + z[t], conduct(s[t])];
            }
        }
        let hk = &self.hk;
        // Flux from a to b, upwind in conductivity, positive leaving a.
        let face = |a: usize, b: usize| -> f32 {
            let ([ha, ka], [hb, kb]) = (hk[a], hk[b]);
            let k = if ha > hb { ka } else { kb };
            k * (ha - hb) / TEXEL
        };
        // Through each texel's east and north faces (none out of the top of a run: the row
        // above is dry, as is the one it would meet).
        for &(y0, y1) in &runs {
            let span = y0 * w..(y1 + 1) * w;
            self.fe[span.clone()]
                .chunks_mut(w)
                .zip(self.fn_[span].chunks_mut(w))
                .enumerate()
                .for_each(|(dy, (fe, fn_))| {
                    let y = y0 + dy;
                    for x in 0..w {
                        let t = y * w + x;
                        if sheet.panel[t] == NONE {
                            fe[x] = 0.0;
                            fn_[x] = 0.0;
                            continue;
                        }
                        fe[x] = if x + 1 < w && sheet.same(t, t + 1) {
                            face(t, t + 1)
                        } else {
                            0.0
                        };
                        fn_[x] = if y < y1 && sheet.same(t, t + w) {
                            face(t, t + w)
                        } else {
                            0.0
                        };
                    }
                });
        }
        // Across seams (a texel outside the rows is dry: its head and conductivity are worked
        // out here), and off free edges: free water with the cloth sloping down off the edge.
        let live = &self.live;
        let in_rows = |t: usize| live[t / w];
        let hk_at = |t: usize| {
            if in_rows(t) {
                hk[t]
            } else {
                [head(self.s[t]) + self.z[t], conduct(self.s[t])]
            }
        };
        self.lf.clear();
        self.lf.extend(sheet.links.iter().map(|&[a, b]| {
            let (a, b) = (a as usize, b as usize);
            if self.s[a] <= S_BOUND && self.s[b] <= S_BOUND {
                return 0.0;
            }
            let ([ha, ka], [hb, kb]) = (hk_at(a), hk_at(b));
            let k = if ha > hb { ka } else { kb };
            k * (ha - hb) / TEXEL
        }));
        self.df.clear();
        self.df.extend(sheet.edges.iter().map(|&[e, i]| {
            let (e, i) = (e as usize, i as usize);
            let slope = self.z[i] - self.z[e];
            if self.under[e] || self.s[e] <= S_FREE || slope <= 0.0 {
                0.0
            } else {
                conduct(self.s[e]) * slope / TEXEL
            }
        }));
        for (&[a, b], &q) in sheet.links.iter().zip(&self.lf) {
            if q != 0.0 {
                let src = if q > 0.0 { a } else { b } as usize;
                self.extra[src] += q.abs() * r;
            }
        }
        for (&[e, _], &q) in sheet.edges.iter().zip(&self.df) {
            if q > 0.0 {
                self.extra[e as usize] += q * r;
            }
        }

        // Limit each texel's outflow to the water it holds above what the fibers keep.
        for &(y0, y1) in &runs {
            let (fe, fn_, s, extra) = (&self.fe, &self.fn_, &self.s, &self.extra);
            self.scale[y0 * w..(y1 + 1) * w]
                .chunks_mut(w)
                .enumerate()
                .for_each(|(dy, row)| {
                    let y = y0 + dy;
                    for (x, cell) in row.iter_mut().enumerate() {
                        let t = y * w + x;
                        let mut out = fe[t].max(0.0) + fn_[t].max(0.0);
                        if x > 0 {
                            out += (-fe[t - 1]).max(0.0);
                        }
                        if y > y0 {
                            out += (-fn_[t - w]).max(0.0);
                        }
                        let out = out * r + extra[t];
                        let avail = (s[t] - S_BOUND).max(0.0);
                        *cell = if out > avail && out > 0.0 {
                            avail / out
                        } else {
                            1.0
                        };
                    }
                });
        }
        // Links' sources outside the rows.
        for (&[a, b], &q) in sheet.links.iter().zip(&self.lf) {
            let src = if q > 0.0 { a } else { b } as usize;
            if q != 0.0 && !in_rows(src) {
                let avail = (self.s[src] - S_BOUND).max(0.0);
                let out = self.extra[src];
                self.scale[src] = if out > avail { avail / out } else { 1.0 };
            }
        }

        // Apply the faces.
        for &(y0, y1) in &runs {
            let (fe, fn_, scale) = (&self.fe, &self.fn_, &self.scale);
            let flow = |q: f32, a: usize, b: usize| q * if q > 0.0 { scale[a] } else { scale[b] };
            self.s[y0 * w..(y1 + 1) * w]
                .chunks_mut(w)
                .enumerate()
                .for_each(|(dy, row)| {
                    let y = y0 + dy;
                    for (x, cell) in row.iter_mut().enumerate() {
                        let t = y * w + x;
                        if sheet.panel[t] == NONE {
                            continue;
                        }
                        let mut net = 0.0;
                        if x + 1 < w {
                            net -= flow(fe[t], t, t + 1);
                        }
                        if y < y1 {
                            net -= flow(fn_[t], t, t + w);
                        }
                        if x > 0 {
                            net += flow(fe[t - 1], t - 1, t);
                        }
                        if y > y0 {
                            net += flow(fn_[t - w], t - w, t);
                        }
                        *cell += net * r;
                    }
                });
        }
        for (&[a, b], &q) in sheet.links.iter().zip(&self.lf) {
            if q != 0.0 {
                let (a, b) = (a as usize, b as usize);
                let q =
                    q * if q > 0.0 {
                        self.scale[a]
                    } else {
                        self.scale[b]
                    } * r;
                self.s[a] -= q;
                self.s[b] += q;
            }
        }
        // Off the free edges: under water the water just rejoins it.
        let mut dripped = 0.0f64;
        for (&[e, _], &q) in sheet.edges.iter().zip(&self.df) {
            if q > 0.0 {
                let e = e as usize;
                let ds = q * self.scale[e] * r;
                self.s[e] -= ds;
                if self.under[e] {
                    soaked -= ds as f64;
                } else {
                    self.drip[e] += ds * self.cap;
                    dripped += ds as f64;
                }
            }
        }
        for &[a, b] in &sheet.links {
            self.extra[a as usize] = 0.0;
            self.extra[b as usize] = 0.0;
        }
        for &[e, _] in &sheet.edges {
            self.extra[e as usize] = 0.0;
        }

        // Overfull texels: under water the excess drains back into it, above water it drips.
        // Then evaporation. Links may have wet a texel outside the rows: it joins them at the
        // next substep.
        let mut evaporated = 0.0f64;
        let loss = dry * dt;
        for &(y0, y1) in &runs {
            for t in y0 * w..(y1 + 1) * w {
                let s = &mut self.s[t];
                if *s > 1.0 {
                    let ex = *s - 1.0;
                    *s = 1.0;
                    if self.under[t] {
                        soaked -= ex as f64;
                    } else {
                        self.drip[t] += ex * self.cap;
                        dripped += ex as f64;
                    }
                }
                if !self.under[t] && *s > 0.0 {
                    let e = s.min(loss);
                    *s -= e;
                    evaporated += e as f64;
                }
                if *s < 0.0 {
                    // Rounding: book it as evaporation so the ledger still balances.
                    evaporated += *s as f64;
                    *s = 0.0;
                }
            }
        }
        self.runs = runs;
        self.ledger.soaked += soaked * cap;
        self.ledger.dripped += dripped * cap;
        self.ledger.evaporated += evaporated * cap;
    }
}

// ---------------------------------------------------------------------------------------------
// The game
// ---------------------------------------------------------------------------------------------

/// Wetness's command-line settings.
#[derive(Resource, Clone, Copy, Debug)]
pub struct WetArgs {
    /// `--dry-scale S`: drying runs S times its real rate.
    pub dry_scale: f32,
    /// `--wet-lapse N`: the wetness clock runs N times the game's.
    pub lapse: f32,
    /// `--wet-view`: false color for the map.
    pub view: bool,
}

impl WetArgs {
    fn from_env() -> Self {
        let mut out = Self {
            dry_scale: 1.0,
            lapse: 1.0,
            view: false,
        };
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--dry-scale" => {
                    out.dry_scale = args.next().and_then(|v| v.parse().ok()).unwrap_or(1.0)
                }
                "--wet-lapse" => {
                    out.lapse = args.next().and_then(|v| v.parse().ok()).unwrap_or(1.0)
                }
                "--wet-view" => out.view = true,
                _ => {}
            }
        }
        out.dry_scale = out.dry_scale.max(0.0);
        out.lapse = out.lapse.clamp(0.0, 1000.0);
        out
    }

    /// The evaporation rate, saturation per second.
    pub fn dry_rate(&self) -> f32 {
        self.dry_scale / (DRY_HOURS * 3600.0)
    }
}

/// Bending stiffness lost when soaked: wet cotton drapes limper (an estimate; water plasticizes
/// cellulose, and no source gave a number for woven cotton).
const WET_LIMP: f32 = 0.5;
/// Cloth this close to the skin (m) shows it through when wet.
const SKIN_GAP: f32 = 0.02;
/// The skin's share of what lies behind wet cloth that touches the body: the material's
/// `cloth.z`. Water matches the fibers' index, so wet white cotton scatters less and passes
/// what lies under it (the shader's layer model, after WetSpongeCake's index matching). Cloth
/// touching the skin has the skin behind it, less the air in the weave's folds; 0.8 is an
/// estimate judged in the shots.
const SHOW_THROUGH: f32 = 0.8;

/// A kimono's wetness and what the game needs to show it.
#[derive(Component)]
pub struct Wet {
    pub sheet: Arc<Sheet>,
    pub state: Wetness,
    /// Each particle's dry mass, and the texels nearest it.
    dry_mass: Vec<f32>,
    count: Vec<u32>,
    map: Handle<Image>,
    /// The rows worked on at the last update.
    rows_seen: Vec<bool>,
    /// Dripped water gathering at each particle into a drop, kg.
    pool: Vec<f32>,
    /// CPU time of the cling, and the frames it ran.
    cling_busy: f64,
    frames: u32,
    clock: f32,
    /// CPU time of the updates, for `--bench` and the debug log.
    pub busy: f64,
    pub updates: u32,
}

/// A drop falling from the cloth.
#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub pos: Vec3,
    pub vel: Vec3,
}

/// The drops in flight, and the meshes that draw them.
#[derive(Resource, Default)]
pub struct Drops {
    pub list: Vec<Drop>,
    pool: Vec<Entity>,
    /// Drops that have landed, in the pond and elsewhere.
    pub landed: [u32; 2],
}

/// Drops drawn at once.
const MAX_DROPS: usize = 48;

pub struct WetPlugin;

impl Plugin for WetPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WetArgs::from_env())
            .init_resource::<Drops>()
            .add_systems(Startup, spawn_drops)
            .add_systems(
                Update,
                (wet_kimonos, cling, fall_drops)
                    .chain()
                    .after(crate::body::BodySystems),
            );
    }
}

/// The water's surface over (x, z), if there is water there: the river from its read-back, the
/// pond at its level.
pub fn water_surface(river: &River, pond: Option<&crate::pond::PondWater>, p: Vec2) -> Option<f32> {
    if let Some(w) = pond
        && w.covers(p.x, p.y, 0.0)
    {
        return Some(w.level);
    }
    let sim = &river.sim;
    let (i, k) = ((p.x / sim.dx).floor(), (p.y / sim.dx).floor());
    if i < 0.0 || k < 0.0 || i >= sim.nx as f32 || k >= sim.nz as f32 {
        return None;
    }
    let c = k as usize * sim.nx + i as usize;
    (sim.h[c] > 0.005).then(|| sim.bed[c] + sim.h[c])
}

fn wet_map_image(w: usize, h: usize) -> Image {
    Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8; w * h * 4],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub(crate) fn wet_kimonos(
    mut commands: Commands,
    cli: Res<Cli>,
    args: Res<WetArgs>,
    time: Res<Time<Real>>,
    river: Res<River>,
    mut kimonos: Query<(
        Entity,
        &mut Kimono,
        &MeshMaterial3d<KimonoMaterial>,
        Option<&mut Wet>,
    )>,
    mut mats: ResMut<Assets<KimonoMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut drops: ResMut<Drops>,
) {
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    } * args.lapse;
    let pond = crate::pond::pond_water(&river.bed);
    for (e, mut kimono, mat, wet) in &mut kimonos {
        let Some(mut wet) = wet else {
            // First sight: a real map over the atlas, and the material pointed at it.
            let g = kimono.cloth.garment.clone();
            let sheet = Arc::new(Sheet::new(&g));
            let mut texels = vec![0u8; sheet.w * sheet.h * 4];
            if args.view {
                for t in 0..sheet.w * sheet.h {
                    texels[t * 4 + 2] = 255;
                }
            }
            let mut img = wet_map_image(sheet.w, sheet.h);
            img.data = Some(texels);
            let map = images.add(img);
            if let Some(mut m) = mats.get_mut(&mat.0) {
                m.extension.wet_map = map.clone();
                // Lekner and Dorf's darkening in full, and the skin through the cloth.
                m.extension.cloth.y = 1.0;
                m.extension.cloth.z = SHOW_THROUGH;
            }
            info!(
                "wet: a {}x{} wetness map, {} seam links, {} free-edge texels",
                sheet.w,
                sheet.h,
                sheet.links.len(),
                sheet.edges.len()
            );
            let n = kimono.cloth.particles();
            let mut count = vec![0u32; n];
            for &q in &sheet.particle {
                if q != u32::MAX {
                    count[q as usize] += 1;
                }
            }
            let state = Wetness::new(&sheet, g.spec.areal_density);
            commands.entity(e).insert(Wet {
                rows_seen: vec![false; sheet.h],
                pool: vec![0.0; n],
                cling_busy: 0.0,
                frames: 0,
                sheet,
                state,
                dry_mass: kimono.cloth.mass.clone(),
                count,
                map,
                clock: 0.0,
                busy: 0.0,
                updates: 0,
            });
            continue;
        };
        wet.clock += dt;
        if wet.clock < UPDATE {
            continue;
        }
        let step = std::mem::take(&mut wet.clock);
        let t0 = std::time::Instant::now();
        let cloth = &mut kimono.cloth;
        let g = cloth.garment.clone();
        let pos: Vec<Vec3> = cloth.positions().collect();
        // How far each particle is over the water's surface where it is.
        let below: Vec<f32> = pos
            .iter()
            .map(|p| water_surface(&river, pond.as_ref(), p.xz()).map_or(f32::MAX, |s| p.y - s))
            .collect();
        let any_under = below.iter().any(|&d| d < 0.0);
        if !any_under && !wet.state.active() {
            continue;
        }
        let wet = &mut *wet;
        let sheet = wet.sheet.clone();
        let (w, h) = (sheet.w, sheet.h);
        let vy: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].y).collect();
        let vd: Vec<f32> = g.particle.iter().map(|&q| below[q as usize]).collect();

        // The rows to work on: those holding water, and those of grid cells with a corner
        // under water.
        wet.state.find_rows(&sheet);
        let mut rows = wet.state.live().to_vec();
        if any_under {
            for p in &g.panels {
                let [_, y0, _, ph] = p.rect.map(|v| v as usize);
                for j in 0..p.nv - 1 {
                    let wet_cell = (0..p.nu).any(|i| {
                        vd[p.vert(i, j) as usize] < 0.0 || vd[p.vert(i, j + 1) as usize] < 0.0
                    });
                    if wet_cell {
                        let a = (j as f32 / (p.nv - 1) as f32 * ph as f32).floor() as usize;
                        let b = ((j + 1) as f32 / (p.nv - 1) as f32 * ph as f32).ceil() as usize;
                        let (a, b) = ((y0 + a).saturating_sub(1), (y0 + b + 1).min(h - 1));
                        rows[a..=b].fill(true);
                    }
                }
            }
        }
        // Heights and the water line on those rows; rows that left them come out of the water.
        for y in 0..h {
            if rows[y] {
                for t in y * w..(y + 1) * w {
                    if sheet.panel[t] != NONE {
                        wet.state.z[t] = sheet.bilerp(t, &vy);
                        wet.state.under[t] = any_under && sheet.bilerp(t, &vd) < 0.0;
                    }
                }
            } else if wet.rows_seen[y] {
                wet.state.under[y * w..(y + 1) * w].fill(false);
            }
        }
        wet.state.step(&sheet, step, args.dry_rate());

        // Drops: the water leaving the texels runs together at the nearest particle (one every
        // 3.5 cm along a hem) and falls from there once it makes a drop.
        for y in (0..h).filter(|&y| rows[y]) {
            for t in y * w..(y + 1) * w {
                let q = sheet.particle[t];
                if q != u32::MAX && wet.state.drip[t] > 0.0 {
                    wet.pool[q as usize] += std::mem::take(&mut wet.state.drip[t]);
                }
            }
        }
        for (q, pool) in wet.pool.iter_mut().enumerate() {
            while *pool >= DROP_KG {
                *pool -= DROP_KG;
                if drops.list.len() < MAX_DROPS {
                    drops.list.push(Drop {
                        pos: pos[q] - Vec3::Y * 0.004,
                        vel: Vec3::ZERO,
                    });
                }
            }
        }

        // The cloth: heavier and limper with its water. Texels off these rows are dry.
        let n = cloth.particles();
        let mut sum = vec![0.0f32; n];
        for y in (0..h).filter(|&y| rows[y]) {
            for t in y * w..(y + 1) * w {
                let q = sheet.particle[t];
                if q != u32::MAX {
                    sum[q as usize] += wet.state.s[t];
                }
            }
        }
        let mut changed = false;
        for q in 0..n {
            let wq = sum[q] / wet.count[q].max(1) as f32;
            if wq != cloth.wet[q] {
                changed = true;
                cloth.wet[q] = wq;
                cloth.stiff[q] = 1.0 - WET_LIMP * wq;
                cloth.mass[q] = wet.dry_mass[q] + sum[q] * wet.state.cap;
            }
        }
        if changed {
            cloth.refresh();
        }

        // Skin showing through: wet cloth lying on the body.
        let spheres = cloth.spheres();
        let skin: Vec<f32> = (0..n)
            .map(|q| {
                if cloth.wet[q] < 0.01 {
                    return 0.0;
                }
                let gap = spheres
                    .iter()
                    .map(|s| s.center.distance(pos[q]) - s.radius)
                    .fold(f32::MAX, f32::min);
                (1.0 - gap / SKIN_GAP).clamp(0.0, 1.0)
            })
            .collect();

        // The map, written in place on the rows that changed.
        if let Some(mut img) = images.get_mut(&wet.map)
            && let Some(texels) = img.data.as_mut()
        {
            let seen = |y: usize| rows[y] || wet.rows_seen[y];
            for y in (0..h).filter(|&y| seen(y)) {
                for t in y * w..(y + 1) * w {
                    let q = sheet.particle[t];
                    if q == u32::MAX {
                        continue;
                    }
                    let s = wet.state.s[t];
                    let px = &mut texels[t * 4..t * 4 + 4];
                    px[0] = (s * 255.0).round() as u8;
                    px[1] = (s.min(S_FREE) / S_FREE * skin[q as usize] * 255.0).round() as u8;
                    px[2] = if args.view { 255 } else { 0 };
                    px[3] = 255;
                }
            }
            for &[gt, src] in &sheet.gutter {
                if seen(src as usize / w) {
                    let (gt, src) = (gt as usize * 4, src as usize * 4);
                    texels.copy_within(src..src + 4, gt);
                }
            }
        }
        wet.rows_seen = rows;
        wet.busy += t0.elapsed().as_secs_f64();
        wet.updates += 1;
        if wet.updates.is_multiple_of(100) {
            let st = &wet.state;
            let held = st.held();
            let l = st.ledger;
            debug!(
                "wet: {:.3} ms an update ({} atlas rows worked), cling {:.4} ms a frame; held {:.1} g, soaked {:.1} g, dripped {:.1} g, evaporated {:.2} g, off by {:.2e} g; drops landed {:?}",
                wet.busy * 1e3 / 100.0,
                wet.rows_seen.iter().filter(|&&r| r).count(),
                wet.cling_busy * 1e3 / wet.frames.max(1) as f64,
                held * 1e3,
                l.soaked * 1e3,
                l.dripped * 1e3,
                l.evaporated * 1e3,
                (l.soaked - l.dripped - l.evaporated - held) * 1e3,
                drops.landed
            );
            wet.busy = 0.0;
            wet.cling_busy = 0.0;
            wet.frames = 0;
        }
    }
}

/// Wet cloth lies on the body: each frame, a pull onto the nearest sphere for soaked cloth
/// near it (`Cloth::cling`). `RILL_CLING=0` turns it off.
fn cling(cli: Res<Cli>, time: Res<Time<Real>>, mut kimonos: Query<(&mut Kimono, &mut Wet)>) {
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| std::env::var("RILL_CLING").is_ok_and(|v| v == "0")) {
        return;
    }
    for (mut k, mut wet) in &mut kimonos {
        let t0 = std::time::Instant::now();
        k.cloth.cling(dt);
        wet.cling_busy += t0.elapsed().as_secs_f64();
        wet.frames += 1;
    }
}

#[derive(Component)]
struct DropMesh;

fn spawn_drops(
    mut commands: Commands,
    mut drops: ResMut<Drops>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    // A falling drop stretches: 3 mm across, 8 mm long.
    let mesh = meshes.add(Sphere::new(0.0015).mesh().uv(8, 6));
    let mat = mats.add(StandardMaterial {
        base_color: Color::srgba(0.85, 0.9, 0.95, 0.5),
        perceptual_roughness: 0.05,
        reflectance: 0.5,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for _ in 0..MAX_DROPS {
        let e = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_scale(Vec3::new(1.0, 2.6, 1.0)),
                Visibility::Hidden,
                DropMesh,
                bevy::light::NotShadowCaster,
                Name::new("drop"),
            ))
            .id();
        drops.pool.push(e);
    }
}

/// Drops fall, land, and ring the pond where they hit it.
#[allow(clippy::too_many_arguments)]
fn fall_drops(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    world: Option<Res<crate::walk::WalkWorld>>,
    clock: Res<crate::ripple::PondClock>,
    mut events: ResMut<crate::ripple::PondEvents>,
    mut drops: ResMut<Drops>,
    mut shown: Query<(&mut Transform, &mut Visibility), With<DropMesh>>,
) {
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    let pond = crate::pond::pond_water(&river.bed);
    let drops = &mut *drops;
    let mut landed = [0u32; 2];
    drops.list.retain_mut(|d| {
        d.vel.y -= 9.81 * dt;
        d.pos += d.vel * dt;
        let p = d.pos.xz();
        if let Some(s) = water_surface(&river, pond.as_ref(), p)
            && d.pos.y <= s
        {
            if pond.is_some_and(|w| w.covers(p.x, p.y, 0.0)) {
                // A drop from a hem a few tens of centimeters up: a small ring, about a
                // third of a koi's kiss.
                events.push(crate::ripple::PondEvent {
                    at: p,
                    time: clock.0,
                    strength: 0.035,
                    kind: crate::ripple::PondEventKind::Plop,
                });
                landed[0] += 1;
            } else {
                landed[1] += 1;
            }
            return false;
        }
        let ground = world.as_ref().map_or(f32::MIN, |w| w.ground(&river.bed, p));
        if d.pos.y <= ground {
            landed[1] += 1;
            return false;
        }
        true
    });
    drops.landed[0] += landed[0];
    drops.landed[1] += landed[1];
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
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// An upright strip `rows` texels tall over water `wet_rows` deep: heights from the bottom
    /// edge, which hangs `lift` meters above the water's surface (negative: in it).
    fn strip(cols: usize, rows: usize, upright: bool) -> (Sheet, Wetness) {
        let sheet = Sheet::strip(cols, rows);
        let mut st = Wetness::new(&sheet, 0.15);
        for y in 0..rows {
            for x in 0..cols {
                st.z[y * cols + x] = if upright { y as f32 * TEXEL } else { 0.0 };
            }
        }
        (sheet, st)
    }

    /// The front's distance from the water's edge (row `edge`), m: where the saturation falls
    /// through `s0`, interpolated between texels, along column 1.
    fn front(st: &Wetness, cols: usize, rows: usize, edge: usize, s0: f32) -> f32 {
        let s = |y: usize| st.s[y * cols + 1];
        for y in edge..rows - 1 {
            if s(y + 1) < s0 {
                let f = ((s(y) - s0) / (s(y) - s(y + 1)).max(1e-6)).clamp(0.0, 1.0);
                return (y as f32 + f - edge as f32 + 0.5) * TEXEL;
            }
        }
        rows as f32 * TEXEL
    }

    /// Lying flat, with no gravity along it, the wet front moves as Lucas-Washburn's
    /// `h^2 = D t`: the front's distance grows in step with the square root of time, at D's
    /// rate. The front is measured from the water's edge on a 4 mm grid, so it carries a fixed
    /// offset of about a texel (the first texel past the edge fills at once); the fit takes it
    /// out as `h = a + b sqrt(t)`, and the law asks for a straight line with `b^2 = D`.
    #[test]
    fn the_rise_follows_lucas_washburn() {
        let (cols, rows, edge) = (3, 300, 4);
        let (sheet, mut st) = strip(cols, rows, false);
        for t in 0..edge * cols {
            st.under[t] = true;
        }
        let mut samples = Vec::new();
        let mut time = 0.0;
        for target in [120.0f32, 240.0, 480.0, 960.0, 1920.0, 3840.0] {
            while time < target - 1e-3 {
                st.step(&sheet, 0.5, 0.0);
                time += 0.5;
            }
            let h = front(&st, cols, rows, edge, 0.25);
            samples.push((time.sqrt(), h));
        }
        // Least squares h = a + b sqrt(t).
        let n = samples.len() as f32;
        let (mx, my) = (
            samples.iter().map(|p| p.0).sum::<f32>() / n,
            samples.iter().map(|p| p.1).sum::<f32>() / n,
        );
        let sxy: f32 = samples.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
        let sxx: f32 = samples.iter().map(|(x, _)| (x - mx) * (x - mx)).sum();
        let syy: f32 = samples.iter().map(|(_, y)| (y - my) * (y - my)).sum();
        let b = sxy / sxx;
        let a = my - b * mx;
        let r2 = sxy * sxy / (sxx * syy);
        for (x, y) in &samples {
            println!(
                "t {:5.0} s: front {:5.1} mm, a + b sqrt(t) {:5.1} mm",
                x * x,
                y * 1e3,
                (a + b * x) * 1e3
            );
        }
        println!(
            "b^2 = {:.3} mm2/s (D = 1.54), a = {:.1} mm, r2 = {r2:.5}",
            b * b * 1e6,
            a * 1e3
        );
        assert!(r2 > 0.999, "the front does not follow sqrt(t): r2 {r2}");
        assert!(
            (b * b / D_LW - 1.0).abs() < 0.08,
            "b^2 = {} against {D_LW}",
            b * b
        );
        assert!(a.abs() < 2.0 * TEXEL, "offset {a} m");
    }

    /// Hanging, gravity stops the rise near the equilibrium height, and the front follows
    /// Lucas-Washburn's law with gravity, dh/dt = (D / 2)(1 / h - 1 / H_EQ).
    #[test]
    fn gravity_stops_the_rise_at_its_height() {
        let (cols, rows, edge) = (3, 40, 6);
        let (sheet, mut st) = strip(cols, rows, true);
        for t in 0..edge * cols {
            st.under[t] = true;
        }
        // The ODE, from the first sample.
        let mut time = 0.0;
        let mut ode: Option<(f32, f32)> = None;
        for target in [60.0f32, 180.0, 600.0, 1800.0, 3600.0] {
            while time < target - 1e-3 {
                st.step(&sheet, 0.5, 0.0);
                time += 0.5;
                if let Some((h, t)) = ode.as_mut() {
                    let dtt = 0.5;
                    *h += D_LW / 2.0 * (1.0 / *h - 1.0 / H_EQ) * dtt;
                    *t += dtt;
                }
            }
            let h = front(&st, cols, rows, edge, 0.25);
            if ode.is_none() {
                ode = Some((h, time));
            }
            let want = ode.unwrap().0;
            println!(
                "t {time:5.0} s: front {:4.1} mm, Lucas-Washburn {:4.1} mm",
                h * 1e3,
                want * 1e3
            );
            assert!(
                (h - want).abs() < 0.0035,
                "front {h} against {want} at {time} s"
            );
        }
        let h = front(&st, cols, rows, edge, 0.25);
        assert!((h - H_EQ).abs() < 0.004, "settled at {h}, not near {H_EQ}");
    }

    /// The robe dries at the set rate: a soaked strip lying flat (nothing drains) is dry in
    /// `DRY_HOURS` over `--dry-scale`; hung, it first drips its free water, and while every
    /// texel is still wet it loses water to the air at the set rate per texel.
    #[test]
    fn the_robe_dries_at_the_set_rate() {
        let scale = 60.0;
        let rate = scale / (DRY_HOURS * 3600.0);
        let t_set = DRY_HOURS * 3600.0 / scale;

        let (cols, rows) = (4, 60);
        let (sheet, mut st) = strip(cols, rows, false);
        st.s.iter_mut().for_each(|s| *s = 1.0);
        let mut time = 0.0f32;
        while st.held() > 1e-12 && time < 2.0 * t_set {
            st.step(&sheet, 1.0, rate);
            time += 1.0;
        }
        println!("flat: dry after {time:.0} s, the set rate gives {t_set:.0} s");
        assert!(
            (time / t_set - 1.0).abs() < 0.02,
            "dry after {time} s, not {t_set}"
        );

        let (sheet, mut st) = strip(cols, rows, true);
        st.s.iter_mut().for_each(|s| *s = 1.0);
        let full = st.held();
        let (mut time, mut e0) = (0.0f32, None);
        while st.held() > 1e-12 && time < 2.0 * t_set {
            st.step(&sheet, 1.0, rate);
            time += 1.0;
            if time as u32 == (0.25 * t_set) as u32 {
                e0 = Some((time, st.ledger.evaporated, st.s.iter().all(|&s| s > 0.0)));
            }
            if time as u32 == (0.5 * t_set) as u32 {
                let (t0, e, all_wet) = e0.unwrap();
                let got = (st.ledger.evaporated - e) / (time - t0) as f64;
                let want = (cols * rows) as f64 * rate as f64 * st.cap as f64;
                println!(
                    "hung: {:.3e} kg/s evaporating, the set rate {:.3e}",
                    got, want
                );
                assert!(all_wet && (got / want - 1.0).abs() < 1e-3);
            }
        }
        let l = st.ledger;
        println!(
            "hung: dry after {time:.0} s; dripped {:.1}% first, evaporated {:.1}%",
            100.0 * l.dripped / full,
            100.0 * l.evaporated / full
        );
        assert!(l.dripped > 0.03 * full, "a soaked strip drips first");
        assert!(time < 1.1 * t_set, "hung, dry after {time} s");
    }

    /// The water is all accounted for: soaked in, dripped and evaporated against what is held,
    /// through a dip, a lift out, drips and drying.
    #[test]
    fn the_water_balances() {
        let (cols, rows, edge) = (5, 80, 20);
        let (sheet, mut st) = strip(cols, rows, true);
        let rate = 30.0 / (DRY_HOURS * 3600.0);
        for t in 0..edge * cols {
            st.under[t] = true;
        }
        for _ in 0..600 {
            st.step(&sheet, 0.1, rate);
        }
        st.under.iter_mut().for_each(|u| *u = false);
        for _ in 0..3000 {
            st.step(&sheet, 0.5, rate);
        }
        let l = st.ledger;
        let held = st.held();
        println!(
            "soaked {:.4} g, dripped {:.4} g, evaporated {:.4} g, held {:.4} g",
            l.soaked * 1e3,
            l.dripped * 1e3,
            l.evaporated * 1e3,
            held * 1e3
        );
        assert!(l.soaked > 0.0 && l.dripped > 0.0 && l.evaporated > 0.0);
        let err = (l.soaked - l.dripped - l.evaporated - held).abs();
        assert!(err < 1e-4 * l.soaked, "off by {err:e} kg of {:e}", l.soaked);
    }

    /// The kimono standing in water: the hem wets to the waterline, and a band above it wicks
    /// up toward H_EQ. A quick crossing (12 s in the water) gives a band of a few millimeters;
    /// a quarter of an hour standing in the stream gives the plan's 2 to 3 cm, since
    /// Lucas-Washburn's law with gravity, at D = 1.54 mm2/s and H_EQ = 29 mm, takes about 530 s
    /// to lift water 2 cm and 1,200 s to lift it 2.5 cm.
    #[test]
    fn a_wade_wets_the_hem_to_the_line_and_a_band() {
        use crate::kimono::{self, KimonoSpec, PanelKind};
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(crate::body::BODY_GLB);
        let sk = crate::body::Skeleton::load(&path).expect("body.glb");
        let g = kimono::build(&KimonoSpec::walker(), &sk);
        let sheet = Sheet::new(&g);
        let floor = g.rest.iter().map(|p| p.y).fold(f32::MAX, f32::min) - g.spec.hem;
        let vy: Vec<f32> = g
            .particle
            .iter()
            .map(|&q| g.rest[q as usize].y - floor)
            .collect();
        let skirt = |t: usize| {
            sheet.panel[t] != NONE
                && matches!(
                    g.panels[sheet.panel[t] as usize].kind,
                    PanelKind::Back | PanelKind::Front | PanelKind::Okumi
                )
        };
        let run = |level: &dyn Fn(f32) -> f32, wade: f32, after: f32| {
            let mut st = Wetness::new(&sheet, g.spec.areal_density);
            for t in 0..st.z.len() {
                if sheet.panel[t] != NONE {
                    st.z[t] = sheet.bilerp(t, &vy);
                }
            }
            let mut time = 0.0;
            while time < wade + after {
                let l = level(time);
                for t in 0..st.z.len() {
                    st.under[t] = sheet.panel[t] != NONE && st.z[t] < l;
                }
                st.step(&sheet, 0.25, 0.0);
                time += 0.25;
            }
            // The top of the wet cloth in each column of each skirt panel, above the
            // deepest waterline.
            let mut tops = Vec::new();
            for p in g.panels.iter().filter(|p| {
                matches!(
                    p.kind,
                    PanelKind::Back | PanelKind::Front | PanelKind::Okumi
                )
            }) {
                let [x0, y0, pw, ph] = p.rect.map(|v| v as usize);
                for x in x0..x0 + pw {
                    let top = (y0..y0 + ph)
                        .map(|y| y * sheet.w + x)
                        .filter(|&t| skirt(t) && st.s[t] >= 0.25)
                        .map(|t| st.z[t])
                        .fold(f32::MIN, f32::max);
                    if top > f32::MIN {
                        tops.push(top);
                    }
                }
            }
            tops.sort_by(f32::total_cmp);
            (tops[tops.len() / 2], tops[tops.len() * 9 / 10], st)
        };
        let depth = 0.25;
        // A crossing: in over 3 s, 6 s at 25 cm, out over 3 s; then 15 minutes on the bank.
        let crossing = |t: f32| depth * (t / 3.0).min(1.0).min(((12.0 - t) / 3.0).max(0.0));
        let (median, p90, st) = run(&crossing, 12.0, 900.0);
        // The cost of a substep on the wet hem, one thread.
        let mut st2 = Wetness::new(&sheet, 0.15);
        st2.s.clone_from(&st.s);
        st2.z.clone_from(&st.z);
        let t0 = std::time::Instant::now();
        for _ in 0..100 {
            st2.step(&sheet, 0.1, 0.0);
        }
        println!("{:.3} ms a substep", t0.elapsed().as_secs_f64() * 10.0);
        println!(
            "crossing: wet to {:.1} mm above the line (median column), {:.1} mm (90th); dripped {:.1} g",
            (median - depth) * 1e3,
            (p90 - depth) * 1e3,
            st.ledger.dripped * 1e3
        );
        assert!(
            median > depth - 0.01,
            "the hem is not wet to the line: {median}"
        );
        // A quarter of an hour standing in the stream, then two minutes out.
        let stand = |t: f32| if t < 900.0 { depth } else { 0.0 };
        let (median, p90, st) = run(&stand, 900.0, 120.0);
        let band = median - depth;
        println!(
            "standing 15 min: wet to {:.1} mm above the line (median column), {:.1} mm (90th); held {:.0} g",
            band * 1e3,
            (p90 - depth) * 1e3,
            st.held() * 1e3
        );
        assert!((0.02..=0.03).contains(&band), "band {band} m");
    }
}
