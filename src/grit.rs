//! Sand on the kimono and the sandals (phase 4): grit taken from the dry garden's gravel by wet
//! cloth and wet soles, shed as they dry, rinsed off in water, and damp prints left by wet feet.
//!
//! Wet grains stick by capillary bridges (Mitarai and Nori's review, in the plan); no source
//! gives grams of sand picked up per contact, so the amounts below are estimates, each in one
//! named constant. The technique is the game one, a dirt mask that grows with contact and
//! wetness and decays when dry (Uncharted 4's mud wash-off), with one change: the mask holds a
//! real volume of sand, and every cubic millimeter of it comes out of `gravel::Field` and goes
//! back to it, or to the river, or to the ground beside the garden, and the [`Ledger`] books it.
//!
//! * **The robe.** [`Coat`] holds the bulk volume of sand on each texel of the kimono's atlas
//!   (`kimono::TEXEL`, the same atlas and `wet::Sheet` as the wetness). A texel holds up to
//!   [`GRIT_MAX`] times its stickiness, which grows with the texel's saturation up to
//!   `wet::S_BOUND`, where capillary water reaches the surface. It takes sand two ways: by
//!   touching the gravel (within [`CONTACT`] of it), and from the sand a wet sandal flicks up at
//!   each step on the garden ([`KICK`], spread over the cloth within [`KICK_REACH`] of the foot).
//!   Sand above what a texel can hold falls within [`FALL_SECONDS`], onto what lies under it;
//!   under water it rinses off within [`RINSE_SECONDS`].
//! * **The soles.** [`Soles`] holds the sand on each sandal. A step on the garden takes sand up to
//!   the sole's stickiness, from the wet sole's wetness (`wade::Wading::sole`); a step sheds what
//!   a drying sole no longer holds; a step into water rinses it.
//! * **Damp prints.** A wet sole leaves a damp print on gravel, stone and wood: a dark, glossier
//!   oval the size of the zori that dries away over [`PRINT_DRY_SECONDS`]. Each print takes
//!   [`PRINT_LOSS`] of the sole's water, so a trail fades over a dozen steps.
//!
//! The look: the kimono's shader (`kimono_cloth.wesl`) reads the coat as a share of a full coat
//! and draws it as 1 mm grains, darker when wet, rough and without the cotton's sheen. The zori
//! and the tabi take the sand and the wetness as vertex colors per foot. `--grit-view` paints the
//! coat orange. `RILL_GRIT=0` turns the module off, for cost comparisons.

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*,
    render::render_resource::PrimitiveTopology, render::render_resource::*,
};

use crate::cloth::{Kimono, KimonoMaterial};
use crate::gravel::{Field, Gravel};
use crate::kimono::TEXEL;
use crate::walk::{Foot, Footfall, Surface, WalkWorld};
use crate::wet::{S_BOUND, Sheet, Wet, WetArgs};
use crate::{Cli, River};

// ---------------------------------------------------------------------------------------------
// Constants, each an estimate unless it says otherwise
// ---------------------------------------------------------------------------------------------

/// Bulk volume of sand a soaked texel holds, m^3: a coat 0.2 mm thick over the texel's 16 mm^2,
/// one layer of 0.3 mm grains packed at about two thirds, the fines among the garden's crushed
/// granite (an estimate; no source measured sand held on wet cotton).
pub const GRIT_MAX: f32 = 2.0e-4 * TEXEL * TEXEL;
/// Gap under which cloth touches the sand, m: the weave's loose fibers and the grains' size.
pub const CONTACT: f32 = 0.01;
/// Seconds of full contact that fill a wet texel to what it holds.
pub const PICK_SECONDS: f32 = 0.5;
/// Bulk volume of sand a soaked zori flicks up at a step on the garden, m^3: 4 cm^3, about 6 g
/// (an estimate). Only what lands on sticky cloth leaves the gravel; the rest falls back in
/// place. The toe pushes off backward, so most of it lands behind the foot ([`KICK_BACK`]).
pub const KICK: f32 = 4.0e-6;
pub const KICK_BACK: f32 = 0.9;
/// How far from the foot the flicked sand reaches, m, across the ground and up the cloth; it
/// lands mostly low, falling off with height over [`KICK_FALLOFF`].
pub const KICK_REACH: f32 = 0.3;
pub const KICK_HEIGHT: f32 = 0.25;
pub const KICK_FALLOFF: f32 = 0.02;
/// Seconds for sand the cloth no longer holds to fall off.
pub const FALL_SECONDS: f32 = 1.5;
/// Seconds for sand under water to rinse off.
pub const RINSE_SECONDS: f32 = 2.0;
/// Bulk volume of sand a soaked sole holds, m^3: 3 cm^3, a 0.15 mm coat over the zori's 200 cm^2
/// and the tabi's edges (an estimate).
pub const SOLE_MAX: f32 = 3.0e-6;
/// Share of the room left on a sole that one step on the garden fills.
pub const SOLE_PICK: f32 = 0.6;
/// Share of a sole's water each damp print leaves on the ground.
pub const PRINT_LOSS: f32 = 0.1;
/// Seconds for a damp print to dry on stone or gravel at the real drying rate: a film of a few
/// hundredths of a millimeter in still air (an estimate).
pub const PRINT_DRY_SECONDS: f32 = 300.0;
/// Sole wetness below which a print no longer shows.
const PRINT_MIN: f32 = 0.05;
/// How dark a print from a soaked sole is: the share of light it takes from the ground under it
/// (wet granite and sand read about half as bright; Lekner and Dorf's water-film darkening).
const PRINT_DARK: f32 = 0.45;
/// Damp prints kept at once; the oldest goes first.
const PRINTS: usize = 40;
/// Game seconds between updates of the coat.
const UPDATE: f32 = 0.1;

/// How well grit sticks to cloth or a sole at saturation `s`: from none when dry to all once
/// capillary water reaches the surface, at `wet::S_BOUND`.
#[inline]
pub fn stick(s: f32) -> f32 {
    (s / S_BOUND).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------------------------
// The books, and moving sand in and out of the gravel
// ---------------------------------------------------------------------------------------------

/// Where the sand went, m^3 of bulk volume, since the start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ledger {
    /// Taken from the gravel by cloth and soles.
    pub picked: f64,
    /// Set back on the gravel.
    pub to_field: f64,
    /// Fallen beside the garden: stone, grass, wood.
    pub elsewhere: f64,
    /// Rinsed off into the river or the pond.
    pub rinsed: f64,
    /// What the gravel's f32 heights rounded away from sand set back on them: each deposit is
    /// rounded to half a unit in the last place of a height near 3 cm, about 1e-13 m^3.
    pub rounding: f64,
}

impl Ledger {
    /// Sand that should be on the cloth and the soles.
    pub fn held(&self) -> f64 {
        self.picked - self.to_field - self.elsewhere - self.rinsed - self.rounding
    }
}

/// The field's cell nearest garden point `uv`, unless it is outside or a wall.
fn cell(field: &Field, uv: Vec2) -> Option<usize> {
    let (i, j) = ((uv.x / field.du).round(), (uv.y / field.dv).round());
    if i < 0.0 || j < 0.0 || i >= field.nu as f32 || j >= field.nv as f32 {
        return None;
    }
    let c = j as usize * field.nu + i as usize;
    (!field.wall[c]).then_some(c)
}

/// Grows the box of cells changed since the mesh last read them.
fn mark(field: &Field, c: usize, touched: &mut Option<[usize; 4]>) {
    let (i, j) = (c % field.nu, c / field.nu);
    *touched = Some(match *touched {
        Some([i0, i1, j0, j1]) => [i0.min(i), i1.max(i), j0.min(j), j1.max(j)],
        None => [i, i, j, j],
    });
}

/// Takes up to `vol` m^3 of sand from the cell under `uv`; returns what came out, exactly as the
/// field lost it.
pub fn take(field: &mut Field, uv: Vec2, vol: f32, touched: &mut Option<[usize; 4]>) -> f64 {
    let Some(c) = cell(field, uv) else { return 0.0 };
    if vol <= 0.0 || field.h[c] <= 0.0 {
        return 0.0;
    }
    let area = field.du * field.dv;
    let old = field.h[c];
    let new = (old - vol / area).max(0.0);
    field.h[c] = new;
    field.core[c] = field.core[c].min(new);
    mark(field, c, touched);
    (old as f64 - new as f64) * area as f64
}

/// Takes up to `vol` from the cells within `r` of `uv`, in proportion to the sand each holds.
pub fn take_disc(
    field: &mut Field,
    uv: Vec2,
    r: f32,
    vol: f32,
    touched: &mut Option<[usize; 4]>,
) -> f64 {
    if vol <= 0.0 {
        return 0.0;
    }
    let (du, dv) = (field.du, field.dv);
    let mut cells = Vec::new();
    let (ri, rj) = ((r / du).ceil() as i32, (r / dv).ceil() as i32);
    let c0 = Vec2::new((uv.x / du).round(), (uv.y / dv).round());
    for dj in -rj..=rj {
        for di in -ri..=ri {
            let p = Vec2::new((c0.x + di as f32) * du, (c0.y + dj as f32) * dv);
            if p.distance(uv) <= r
                && let Some(c) = cell(field, p)
            {
                cells.push((c, p));
            }
        }
    }
    let total: f32 = cells.iter().map(|&(c, _)| field.h[c]).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let mut got = 0.0;
    for (c, p) in cells {
        got += take(field, p, vol * field.h[c] / total, touched);
    }
    got
}

/// Sets `vol` m^3 of sand on the cell under `uv`; returns what the field gained, or `None` if
/// there is no sand there to land on (beside the garden, or a stone).
pub fn put(field: &mut Field, uv: Vec2, vol: f32, touched: &mut Option<[usize; 4]>) -> Option<f64> {
    let c = cell(field, uv)?;
    let area = field.du * field.dv;
    let old = field.h[c];
    field.h[c] = old + vol / area;
    mark(field, c, touched);
    Some((field.h[c] as f64 - old as f64) * area as f64)
}

/// Where sand falling from a point lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Below {
    /// The garden's gravel, at this garden point.
    Sand(Vec2),
    /// The river or the pond.
    Water,
    /// Anything else: stone, grass, wood.
    Ground,
}

/// Drops `vol` m^3 onto what lies below and books it. Sand the field cannot take (a wall, or no
/// sand) is booked as fallen elsewhere, so nothing is lost.
fn drop_onto(
    below: Below,
    vol: f32,
    field: Option<&mut Field>,
    ledger: &mut Ledger,
    touched: &mut Option<[usize; 4]>,
) {
    if vol <= 0.0 {
        return;
    }
    match (below, field) {
        (Below::Water, _) => ledger.rinsed += vol as f64,
        (Below::Sand(uv), Some(f)) => match put(f, uv, vol, touched) {
            // The field's f32 heights round the gain: book what it gained, and the rounding.
            Some(got) => {
                ledger.to_field += got;
                ledger.rounding += vol as f64 - got;
            }
            None => ledger.elsewhere += vol as f64,
        },
        _ => ledger.elsewhere += vol as f64,
    }
}

// ---------------------------------------------------------------------------------------------
// The coat on the robe
// ---------------------------------------------------------------------------------------------

/// The sand on one garment, per texel of its atlas, m^3.
pub struct Coat {
    pub g: Vec<f32>,
    /// Texels holding sand, and a flag per texel for the list.
    active: Vec<u32>,
    on: Vec<bool>,
    /// Texels whose sand changed since the map was last written.
    pub dirty: Vec<u32>,
    is_dirty: Vec<bool>,
}

impl Coat {
    pub fn new(sheet: &Sheet) -> Self {
        let n = sheet.w * sheet.h;
        Self {
            g: vec![0.0; n],
            active: Vec::new(),
            on: vec![false; n],
            dirty: Vec::new(),
            is_dirty: vec![false; n],
        }
    }

    /// Sand on the cloth, m^3.
    pub fn held(&self) -> f64 {
        self.active.iter().map(|&t| self.g[t as usize] as f64).sum()
    }

    /// Texels holding sand.
    pub fn texels(&self) -> usize {
        self.active.len()
    }

    fn changed(&mut self, t: usize) {
        if !self.is_dirty[t] {
            self.is_dirty[t] = true;
            self.dirty.push(t as u32);
        }
        if !self.on[t] && self.g[t] > 0.0 {
            self.on[t] = true;
            self.active.push(t as u32);
        }
    }

    /// The dirty texels, cleared.
    pub fn take_dirty(&mut self) -> Vec<u32> {
        for &t in &self.dirty {
            self.is_dirty[t as usize] = false;
        }
        std::mem::take(&mut self.dirty)
    }

    /// Texel `t`, at saturation `s`, touches the sand at garden point `uv` with `contact` (0 to
    /// 1) for `dt` seconds: it takes sand toward what it can hold.
    #[allow(clippy::too_many_arguments)]
    pub fn touch(
        &mut self,
        t: usize,
        s: f32,
        contact: f32,
        uv: Vec2,
        dt: f32,
        field: &mut Field,
        ledger: &mut Ledger,
        touched: &mut Option<[usize; 4]>,
    ) {
        let room = GRIT_MAX * stick(s) - self.g[t];
        if room <= 0.0 || contact <= 0.0 {
            return;
        }
        let want = room * contact.min(1.0) * (1.0 - (-dt / PICK_SECONDS).exp());
        let got = take(field, uv, want, touched);
        if got > 0.0 {
            self.g[t] += got as f32;
            ledger.picked += got;
            self.changed(t);
        }
    }

    /// Sand flicked up by a sandal at garden point `uv`: `vol` m^3 offered to the texels in
    /// `near` (texel, weight), each taking its share up to the room it has. Only what sticks
    /// leaves the gravel, from within 12 cm of the foot.
    #[allow(clippy::too_many_arguments)]
    pub fn kick(
        &mut self,
        near: &[(u32, f32)],
        s: &[f32],
        uv: Vec2,
        vol: f32,
        field: &mut Field,
        ledger: &mut Ledger,
        touched: &mut Option<[usize; 4]>,
    ) {
        let total: f32 = near.iter().map(|&(_, w)| w).sum();
        if total <= 0.0 || vol <= 0.0 {
            return;
        }
        let takes: Vec<(usize, f32)> = near
            .iter()
            .map(|&(t, w)| {
                let t = t as usize;
                let room = (GRIT_MAX * stick(s[t]) - self.g[t]).max(0.0);
                (t, room.min(vol * w / total))
            })
            .filter(|&(_, v)| v > 0.0)
            .collect();
        let want: f32 = takes.iter().map(|&(_, v)| v).sum();
        let got = take_disc(field, uv, 0.12, want, touched);
        if got <= 0.0 {
            return;
        }
        ledger.picked += got;
        // Share what came out; the last texel takes the rounding, so the books balance.
        let f = (got / want as f64) as f32;
        let mut left = got;
        for (k, &(t, v)) in takes.iter().enumerate() {
            let add = if k + 1 == takes.len() {
                left as f32
            } else {
                v * f
            };
            left -= add as f64;
            self.g[t] += add;
            self.changed(t);
        }
    }

    /// Sheds and rinses over `dt` seconds: sand above what each texel holds at saturation `s`
    /// falls (pushed to `falls` as texel and volume, for the caller to land); under water
    /// (`under`) it rinses off.
    pub fn shed(
        &mut self,
        s: &[f32],
        under: &[bool],
        dt: f32,
        ledger: &mut Ledger,
        falls: &mut Vec<(u32, f32)>,
    ) {
        let fall = 1.0 - (-dt / FALL_SECONDS).exp();
        let rinse = 1.0 - (-dt / RINSE_SECONDS).exp();
        let active = std::mem::take(&mut self.active);
        let mut keep = Vec::with_capacity(active.len());
        for &t in &active {
            let t = t as usize;
            let g = self.g[t];
            let mut out = if under[t] {
                g * rinse
            } else {
                let excess = g - GRIT_MAX * stick(s[t]);
                if excess <= 0.0 {
                    keep.push(t as u32);
                    continue;
                }
                // The last grains go at once, so a dry texel ends at zero.
                if excess < GRIT_MAX * 1e-3 {
                    excess
                } else {
                    excess * fall
                }
            };
            // A crumb too small to show goes with the rest.
            if g - out < GRIT_MAX * 1e-4 {
                out = g;
            }
            if under[t] {
                ledger.rinsed += out as f64;
            } else {
                falls.push((t as u32, out));
            }
            self.g[t] = if out == g { 0.0 } else { g - out };
            if !self.is_dirty[t] {
                self.is_dirty[t] = true;
                self.dirty.push(t as u32);
            }
            if self.g[t] > 0.0 {
                keep.push(t as u32);
            } else {
                self.on[t] = false;
            }
        }
        self.active = keep;
    }
}

/// Lands falling sand on what lies below each fall, and books it. Falls onto one cell of the
/// gravel are summed first, so its f32 height rounds once.
pub fn land(
    falls: &[(Below, f32)],
    mut field: Option<&mut Field>,
    ledger: &mut Ledger,
    touched: &mut Option<[usize; 4]>,
) {
    let mut cells: Vec<(usize, Vec2, f32)> = Vec::new();
    for &(b, v) in falls {
        if let (Below::Sand(uv), Some(f)) = (b, field.as_deref())
            && let Some(c) = cell(f, uv)
        {
            cells.push((c, uv, v));
            continue;
        }
        drop_onto(b, v, field.as_deref_mut(), ledger, touched);
    }
    cells.sort_unstable_by_key(|&(c, _, _)| c);
    let mut k = 0;
    while k < cells.len() {
        let (c, uv, mut v) = cells[k];
        k += 1;
        while k < cells.len() && cells[k].0 == c {
            v += cells[k].2;
            k += 1;
        }
        drop_onto(Below::Sand(uv), v, field.as_deref_mut(), ledger, touched);
    }
}

// ---------------------------------------------------------------------------------------------
// The soles
// ---------------------------------------------------------------------------------------------

/// The sand on each sandal (left, right), m^3.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct Soles {
    pub grit: [f32; 2],
}

impl Soles {
    /// A step by foot `f`, with the sole at wetness `wet`, onto `below`. A step into water
    /// rinses the sole; otherwise it sheds what a sole this wet no longer holds, and a step on
    /// the garden's sand takes some up.
    pub fn step(
        &mut self,
        f: usize,
        wet: f32,
        below: Below,
        mut field: Option<&mut Field>,
        ledger: &mut Ledger,
        touched: &mut Option<[usize; 4]>,
    ) {
        let g = &mut self.grit[f];
        if below == Below::Water {
            ledger.rinsed += *g as f64;
            *g = 0.0;
            return;
        }
        let cap = SOLE_MAX * stick(wet);
        if *g > cap {
            drop_onto(below, *g - cap, field.as_deref_mut(), ledger, touched);
            *g = cap;
        }
        if let (Below::Sand(uv), Some(f)) = (below, field) {
            let got = take_disc(f, uv, 0.1, (cap - *g) * SOLE_PICK, touched);
            *g += got as f32;
            ledger.picked += got;
        }
    }

    /// Between steps a drying sole sheds what it no longer holds onto `below`.
    pub fn dry(
        &mut self,
        wet: [f32; 2],
        below: [Below; 2],
        dt: f32,
        mut field: Option<&mut Field>,
        ledger: &mut Ledger,
        touched: &mut Option<[usize; 4]>,
    ) {
        let fall = 1.0 - (-dt / FALL_SECONDS).exp();
        for f in 0..2 {
            let excess = self.grit[f] - SOLE_MAX * stick(wet[f]);
            if excess > 0.0 {
                let v = if excess < SOLE_MAX * 1e-3 {
                    excess
                } else {
                    excess * fall
                };
                self.grit[f] -= v;
                drop_onto(below[f], v, field.as_deref_mut(), ledger, touched);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The game
// ---------------------------------------------------------------------------------------------

/// `--grit-view` and `RILL_GRIT=0`.
#[derive(Resource, Clone, Copy, Debug)]
pub struct GritArgs {
    pub view: bool,
    pub off: bool,
}

impl GritArgs {
    fn from_env() -> Self {
        Self {
            view: std::env::args().any(|a| a == "--grit-view"),
            off: std::env::var("RILL_GRIT").is_ok_and(|v| v == "0"),
        }
    }
}

/// The books for all the sand, the gravel's volume at the start, and the systems' cost.
#[derive(Resource, Default)]
pub struct GritBooks {
    pub ledger: Ledger,
    pub start: Option<f64>,
    /// Footfalls this frame on the garden's sand: (garden point, world point, heading, sole
    /// wetness).
    kicks: Vec<(Vec2, Vec3, Vec2, f32)>,
    busy: [f64; 3],
    /// The longest frame of the coat's system, s.
    peak: f64,
    frames: u32,
    /// Sand taken by touch and by kicks, m^3, and the lowest gap seen between cloth and sand.
    by_touch: f64,
    by_kick: f64,
    lowest: Option<f32>,
}

/// A kimono's sand and the map that shows it.
#[derive(Component)]
pub struct Grit {
    pub coat: Coat,
    map: Handle<Image>,
    of: TexelsOf,
    clock: f32,
}

/// Each particle's texels: those whose nearest particle it is (`wet::Sheet::particle`).
pub struct TexelsOf {
    off: Vec<u32>,
    texels: Vec<u32>,
}

impl TexelsOf {
    pub fn new(sheet: &Sheet, particles: usize) -> Self {
        let n = particles;
        let mut off = vec![0u32; n + 1];
        for &q in &sheet.particle {
            if q != u32::MAX {
                off[q as usize + 1] += 1;
            }
        }
        for q in 0..n {
            off[q + 1] += off[q];
        }
        let mut fill = off.clone();
        let mut texels = vec![0u32; off[n] as usize];
        for (t, &q) in sheet.particle.iter().enumerate() {
            if q != u32::MAX {
                texels[fill[q as usize] as usize] = t as u32;
                fill[q as usize] += 1;
            }
        }
        Self { off, texels }
    }

    pub fn of(&self, q: usize) -> &[u32] {
        &self.texels[self.off[q] as usize..self.off[q + 1] as usize]
    }
}

/// The cloth a sandal's flick reaches, as (texel, weight): wet texels within [`KICK_REACH`] of
/// the foot across the ground and [`KICK_HEIGHT`] over it, weighted toward the low cloth
/// ([`KICK_FALLOFF`]) and the cloth behind the foot ([`KICK_BACK`]), by how well each sticks.
/// `pos` are the particles (world), `foot` the footfall on the ground, `heading` the way the
/// walker goes (world x, z).
pub fn kick_targets(
    sheet: &Sheet,
    g: &crate::kimono::Garment,
    of: &TexelsOf,
    pos: &[Vec3],
    s: &[f32],
    foot: Vec3,
    heading: Vec2,
) -> Vec<(u32, f32)> {
    let back = -heading.normalize_or(Vec2::X);
    let per_vertex = |f: fn(&Vec3) -> f32| -> Vec<f32> {
        g.particle.iter().map(|&q| f(&pos[q as usize])).collect()
    };
    let (vx, vy, vz) = (per_vertex(|p| p.x), per_vertex(|p| p.y), per_vertex(|p| p.z));
    let mut near = Vec::new();
    for (q, p) in pos.iter().enumerate() {
        if p.xz().distance(foot.xz()) > KICK_REACH + 0.05 || p.y - foot.y > KICK_HEIGHT + 0.05 {
            continue;
        }
        for &t in of.of(q) {
            let ti = t as usize;
            if s[ti] <= 0.0 {
                continue;
            }
            let off = Vec2::new(sheet.bilerp(ti, &vx), sheet.bilerp(ti, &vz)) - foot.xz();
            let up = sheet.bilerp(ti, &vy) - foot.y;
            let d = off.length();
            if d > KICK_REACH || up > KICK_HEIGHT {
                continue;
            }
            let behind = off.normalize_or_zero().dot(back).max(0.0);
            let wt = (1.0 - (d / KICK_REACH).powi(2))
                * (-up.max(0.0) / KICK_FALLOFF).exp()
                * ((1.0 - KICK_BACK) + KICK_BACK * behind)
                * stick(s[ti]);
            if wt > 0.0 {
                near.push((t, wt));
            }
        }
    }
    near
}

pub struct GritPlugin;

impl Plugin for GritPlugin {
    fn build(&self, app: &mut App) {
        let args = GritArgs::from_env();
        app.insert_resource(args)
            .init_resource::<GritBooks>()
            .init_resource::<Soles>()
            .init_resource::<FeetLook>()
            .init_resource::<Prints>();
        if args.off {
            return;
        }
        app.add_systems(Startup, spawn_prints).add_systems(
            Update,
            (soles, grit_kimonos, dry_prints, color_feet, report)
                .chain()
                .after(crate::wet::wet_kimonos)
                .after(crate::wade::legs_in_water)
                .after(crate::gravel::footprints),
        );
    }
}

/// What lies under world point `p`: the garden's sand, water, or other ground.
fn below_at(river: &River, pond: Option<&crate::pond::PondWater>, gravel: Option<&Gravel>, p: Vec3) -> Below {
    if crate::wet::water_surface(river, pond, p.xz()).is_some() {
        return Below::Water;
    }
    if let Some(g) = gravel {
        let uv = crate::scenery::garden_uv(p.x, p.z);
        if cell(&g.field, uv).is_some() {
            return Below::Sand(uv);
        }
    }
    Below::Ground
}

fn foot_index(f: Foot) -> usize {
    match f {
        Foot::Left => 0,
        Foot::Right => 1,
    }
}

/// The soles at each footfall: rinsed in water, shedding, taking up sand on the garden, and
/// leaving damp prints; between steps a drying sole sheds under the feet.
#[allow(clippy::too_many_arguments)]
fn soles(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    walker: Res<crate::walk::Walker>,
    mut footfalls: MessageReader<Footfall>,
    mut wading: ResMut<crate::wade::Wading>,
    gravel: Option<ResMut<Gravel>>,
    mut soles: ResMut<Soles>,
    mut books: ResMut<GritBooks>,
    mut prints: ResMut<Prints>,
) {
    let t0 = std::time::Instant::now();
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    let pond = crate::pond::pond_water(&river.bed);
    let mut gravel = gravel;
    if books.start.is_none()
        && let Some(g) = gravel.as_ref()
    {
        books.start = Some(g.field.volume());
    }
    let books = &mut *books;
    books.kicks.clear();
    let mut touched = None;
    for f in footfalls.read() {
        let k = foot_index(f.foot);
        let wet = wading.sole[k];
        let below = below_at(&river, pond.as_ref(), gravel.as_deref(), f.pos);
        // A step in the stream's shallows still lands in water.
        let below = if wading.ankle_depth[k] > 0.0 { Below::Water } else { below };
        debug!(
            "grit: footfall {:?} on {:?} at ({:.2}, {:.2}), sole wetness {wet:.2}, {:?} below",
            f.foot, f.surface, f.pos.x, f.pos.z, below
        );
        let field = gravel.as_mut().map(|g| &mut g.field);
        soles.step(k, wet, below, field, &mut books.ledger, &mut touched);
        if let Below::Sand(uv) = below
            && wet > 0.0
        {
            books.kicks.push((uv, f.pos, f.heading, wet));
        }
        // A damp print where a wet sole lands on hard ground or sand.
        if below != Below::Water && f.surface != Surface::Grass && wet > PRINT_MIN {
            prints.add(f.pos, f.heading, wet);
            wading.sole[k] = wet * (1.0 - PRINT_LOSS);
        }
    }
    // Between steps the drying soles shed under the feet.
    let feet = [-1.0f32, 1.0].map(|side| {
        let right = Vec3::new((walker.yaw).cos(), 0.0, -(walker.yaw).sin());
        walker.feet + right * 0.09 * side
    });
    let below = feet.map(|p| below_at(&river, pond.as_ref(), gravel.as_deref(), p));
    let field = gravel.as_mut().map(|g| &mut g.field);
    soles.dry(wading.sole, below, dt, field, &mut books.ledger, &mut touched);
    if let (Some(span), Some(g)) = (touched, gravel.as_mut()) {
        g.field.wake(span);
    }
    books.busy[0] += t0.elapsed().as_secs_f64();
}

/// A kimono, its material and wetness, and its sand once it has some.
type KimonoGrit = (
    Entity,
    &'static Kimono,
    &'static MeshMaterial3d<KimonoMaterial>,
    &'static Wet,
    Option<&'static mut Grit>,
);

/// The robe's sand: contact with the gravel, sand flicked up by wet sandals, shedding as it
/// dries, rinsing in water, and the map.
#[allow(clippy::too_many_arguments)]
fn grit_kimonos(
    mut commands: Commands,
    cli: Res<Cli>,
    args: Res<GritArgs>,
    time: Res<Time<Real>>,
    river: Res<River>,
    gravel: Option<ResMut<Gravel>>,
    mut books: ResMut<GritBooks>,
    mut kimonos: Query<KimonoGrit>,
    mut mats: ResMut<Assets<KimonoMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let t0 = std::time::Instant::now();
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    let books = &mut *books;
    let mut gravel = gravel;
    let pond = crate::pond::pond_water(&river.bed);
    for (e, kimono, mat, wet, grit) in &mut kimonos {
        let sheet = &wet.sheet;
        let Some(mut grit) = grit else {
            // First sight: the map, the material pointed at it, and each particle's texels.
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
            if args.view
                && let Some(d) = img.data.as_mut()
            {
                d.chunks_exact_mut(4).for_each(|p| p[2] = 255);
            }
            let map = images.add(img);
            if let Some(mut m) = mats.get_mut(&mat.0) {
                m.extension.grit_map = map.clone();
                m.extension.cloth.w = 1.0;
            }
            commands.entity(e).insert(Grit {
                coat: Coat::new(sheet),
                map,
                of: TexelsOf::new(sheet, kimono.cloth.particles()),
                clock: 0.0,
            });
            continue;
        };
        grit.clock += dt;
        let kicks = !books.kicks.is_empty();
        if grit.clock < UPDATE && !kicks {
            continue;
        }
        let step = std::mem::take(&mut grit.clock);
        let grit = &mut *grit;
        let cloth = &kimono.cloth;
        let g = &cloth.garment;
        let pos: Vec<Vec3> = cloth.positions().collect();
        let s = &wet.state.s;
        let mut touched = None;

        // Over the garden: each particle's garden point and gap over the sand.
        if let Some(gv) = gravel.as_mut() {
            let uv: Vec<Vec2> = pos.iter().map(|p| crate::scenery::garden_uv(p.x, p.z)).collect();
            let gap: Vec<f32> = pos
                .iter()
                .zip(&uv)
                .map(|(p, &uv)| {
                    if cell(&gv.field, uv).is_some() {
                        p.y - gv.height_at(uv)
                    } else {
                        1.0
                    }
                })
                .collect();
            // Per render vertex, for the texels' bilinear values.
            let vgap: Vec<f32> = g.particle.iter().map(|&q| gap[q as usize]).collect();
            let vu: Vec<f32> = g.particle.iter().map(|&q| uv[q as usize].x).collect();
            let vv: Vec<f32> = g.particle.iter().map(|&q| uv[q as usize].y).collect();
            let field = &mut gv.field;
            let before = books.ledger.picked;
            let low = gap.iter().copied().fold(f32::MAX, f32::min);
            books.lowest = Some(books.lowest.map_or(low, |l| l.min(low)));
            // Contact: the texels of particles near the sand (a cell's corners differ by at
            // most an edge, 3.5 cm).
            for (q, &gp) in gap.iter().enumerate() {
                if gp > CONTACT + 0.05 {
                    continue;
                }
                for &t in grit.of.of(q) {
                    let t = t as usize;
                    let gt = sheet.bilerp(t, &vgap);
                    if gt < CONTACT && s[t] > 0.0 {
                        let at = Vec2::new(sheet.bilerp(t, &vu), sheet.bilerp(t, &vv));
                        let contact = 1.0 - gt.max(0.0) / CONTACT;
                        grit.coat
                            .touch(t, s[t], contact, at, step, field, &mut books.ledger, &mut touched);
                    }
                }
            }
            books.by_touch += books.ledger.picked - before;
            let before = books.ledger.picked;
            // Kicks: the cloth near each wet sandal that landed on the garden, most of it low
            // and behind the foot.
            for &(at, foot, heading, w) in &books.kicks {
                let near = kick_targets(sheet, g, &grit.of, &pos, s, foot, heading);
                grit.coat
                    .kick(&near, s, at, KICK * w, field, &mut books.ledger, &mut touched);
            }
            books.by_kick += books.ledger.picked - before;
        }

        // Shedding and rinsing, onto what lies under each texel.
        if grit.coat.texels() > 0 {
            let mut falls = Vec::new();
            grit.coat
                .shed(s, &wet.state.under, step, &mut books.ledger, &mut falls);
            if !falls.is_empty() {
                let vx: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].x).collect();
                let vy: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].y).collect();
                let vz: Vec<f32> = g.particle.iter().map(|&q| pos[q as usize].z).collect();
                let landed: Vec<(Below, f32)> = falls
                    .iter()
                    .map(|&(t, v)| {
                        let t = t as usize;
                        let p = Vec3::new(
                            sheet.bilerp(t, &vx),
                            sheet.bilerp(t, &vy),
                            sheet.bilerp(t, &vz),
                        );
                        (below_at(&river, pond.as_ref(), gravel.as_deref(), p), v)
                    })
                    .collect();
                land(
                    &landed,
                    gravel.as_mut().map(|g| &mut g.field),
                    &mut books.ledger,
                    &mut touched,
                );
            }
        }

        // The map, on the texels that changed.
        let dirty = grit.coat.take_dirty();
        if !dirty.is_empty()
            && let Some(mut img) = images.get_mut(&grit.map)
            && let Some(px) = img.data.as_mut()
        {
            for &t in &dirty {
                let t = t as usize;
                let v = (grit.coat.g[t] / GRIT_MAX).clamp(0.0, 1.0);
                px[t * 4] = (v * 255.0).round() as u8;
                px[t * 4 + 2] = if args.view { 255 } else { 0 };
                px[t * 4 + 3] = 255;
            }
            for &[gt, src] in &sheet.gutter {
                let (gt, src) = (gt as usize * 4, src as usize * 4);
                px.copy_within(src..src + 4, gt);
            }
        }
        if let (Some(span), Some(gv)) = (touched, gravel.as_mut()) {
            gv.field.wake(span);
        }
    }
    let took = t0.elapsed().as_secs_f64();
    books.busy[1] += took;
    books.peak = books.peak.max(took);
}

// ---------------------------------------------------------------------------------------------
// Damp prints
// ---------------------------------------------------------------------------------------------

/// Grid points along a print and across it.
const PRINT_NA: usize = 25;
const PRINT_NB: usize = 11;
/// Half the zori's length, m (`kimono::zori`: 0.29 m), and the grid's half extent.
const ZORI_HALF: f32 = 0.145;
const PRINT_HALF: [f32; 2] = [0.16, 0.065];
/// Height of a print over the ground, m: enough to clear the gravel's mesh at a slant.
const PRINT_LIFT: f32 = 0.003;
/// Over a stepping stone, clear of its top's 4 mm of grain (`slab::slab_mesh`).
const PRINT_LIFT_STONE: f32 = 0.006;
/// How proud the stepping stones stand (`scenery::spawn_stepping_stones`), and how much their
/// tops rise to the middle (`slab::slab_mesh`).
const STONE_PROUD: f32 = 0.05;
const STONE_DOME: f32 = 0.012;

/// The zori's outline (`kimono::zori`) as a soft mask at (a along the foot from its middle, b
/// across it), m: 1 inside, 0 outside, over about a centimeter.
fn zori_mask(a: f32, b: f32) -> f32 {
    let t = ((a + ZORI_HALF) / (2.0 * ZORI_HALF)).clamp(0.0, 1.0);
    let half = 0.043 + 0.012 * (std::f32::consts::PI * t).sin() - 0.008 * (1.0 - t);
    // Round ends: the oval narrows over its last 3 cm.
    let end = (a.abs() - (ZORI_HALF - 0.03)).max(0.0) / 0.03;
    let half = half * (1.0 - end * end).max(0.0).sqrt();
    let d = (b.abs() - half).max(a.abs() - ZORI_HALF);
    1.0 - crate::bed::smoothstep(-0.012, 0.003, d)
}

struct Print {
    entity: Entity,
    mesh: Handle<Mesh>,
    /// How damp, 0 to 1: the sole's wetness when it was left, falling as it dries.
    damp: f32,
    /// Per grid point, the zori's outline.
    mask: Vec<f32>,
}

/// The damp prints, and the ones waiting to be laid.
#[derive(Resource, Default)]
pub struct Prints {
    list: Vec<Print>,
    queue: Vec<(Vec3, Vec2, f32)>,
    mat: Handle<StandardMaterial>,
    clock: f32,
    /// The stepping stones' tops, as `scenery::spawn_stepping_stones` seats them: center,
    /// radius, a point on the top and its normal.
    stones: Option<Vec<(Vec2, f32, Vec3, Vec3)>>,
    /// Prints showing, and prints laid since the start.
    pub showing: usize,
    pub laid: u32,
}

impl Prints {
    /// A print to lay at world point `pos`, the foot toward `heading` (world x, z), from a sole
    /// at wetness `wet`.
    pub fn add(&mut self, pos: Vec3, heading: Vec2, wet: f32) {
        self.queue.push((pos, heading, wet));
    }
}

#[derive(Component)]
struct PrintMesh;

fn print_colors(mask: &[f32], damp: f32, view: bool) -> Vec<[f32; 4]> {
    // Wet ground: darker, and the glossy material adds the film's sheen. `--grit-view` shows
    // them in blue, as strong as they are damp.
    let tint = if view { [0.0, 0.3, 1.0] } else { [0.03, 0.028, 0.025] };
    let dark = if view { 1.0 } else { PRINT_DARK };
    mask.iter()
        .map(|&m| [tint[0], tint[1], tint[2], dark * damp.min(1.0) * m])
        .collect()
}

fn spawn_prints(
    mut commands: Commands,
    mut prints: ResMut<Prints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    prints.mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.3,
        reflectance: 0.5,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let n = PRINT_NA * PRINT_NB;
    let mut idx = Vec::with_capacity((PRINT_NA - 1) * (PRINT_NB - 1) * 6);
    for i in 0..PRINT_NA - 1 {
        for j in 0..PRINT_NB - 1 {
            let a = (i * PRINT_NB + j) as u32;
            let (b, c) = (a + 1, a + PRINT_NB as u32);
            idx.extend_from_slice(&[a, b, c, b, c + 1, c]);
        }
    }
    for _ in 0..PRINTS {
        let mesh = meshes.add(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; n])
            .with_inserted_indices(Indices::U32(idx.clone())),
        );
        let entity = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(prints.mat.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
                bevy::camera::visibility::NoFrustumCulling,
                bevy::light::NotShadowCaster,
                PrintMesh,
                Name::new("damp print"),
            ))
            .id();
        prints.list.push(Print {
            entity,
            mesh,
            damp: 0.0,
            mask: vec![0.0; n],
        });
    }
}

/// Lays the waiting prints on the ground and dries the others.
#[allow(clippy::too_many_arguments)]
fn dry_prints(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    wet_args: Res<WetArgs>,
    river: Res<River>,
    world: Option<Res<WalkWorld>>,
    gravel: Option<Res<Gravel>>,
    mut prints: ResMut<Prints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shown: Query<&mut Visibility, With<PrintMesh>>,
    mut books: ResMut<GritBooks>,
    args: Res<GritArgs>,
) {
    let t0 = std::time::Instant::now();
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    let prints = &mut *prints;
    if prints.stones.is_none() {
        let noise = crate::trees::land_noise();
        let bed = &river.bed;
        prints.stones = Some(
            crate::scenery::stepping_stones(bed)
                .into_iter()
                .map(|(c, r)| {
                    let seat = crate::slab::seat(
                        |x, z| crate::trees::ground_at(bed, &noise, x, z),
                        c,
                        r * 0.9,
                    );
                    (c, r, Vec3::new(c.x, seat.height + STONE_PROUD, c.y), seat.normal)
                })
                .collect(),
        );
    }
    let stones = prints.stones.clone().unwrap_or_default();
    // The ground a print lies on, with its lift: a stepping stone's tilted top, the gravel, or
    // the walk's ground.
    let ground = |p: Vec2| -> f32 {
        // The highest stone top over `p`: its tilted plane, domed to the middle.
        let on_stone = stones
            .iter()
            .filter(|s| s.0.distance(p) < s.1 * 1.1)
            .map(|&(c, r, top, n)| {
                let f = (c.distance(p) / r).min(1.0);
                top.y - (n.x * (p.x - top.x) + n.z * (p.y - top.z)) / n.y
                    + STONE_DOME * (1.0 - f * f)
            })
            .reduce(f32::max);
        if let Some(h) = on_stone {
            return h + PRINT_LIFT_STONE;
        }
        if let Some(g) = gravel.as_ref() {
            let uv = crate::scenery::garden_uv(p.x, p.y);
            if cell(&g.field, uv).is_some() {
                return g.height_at(uv) + PRINT_LIFT;
            }
        }
        world.as_ref().map_or(0.0, |w| w.ground(&river.bed, p)) + PRINT_LIFT
    };
    for (pos, heading, wet) in std::mem::take(&mut prints.queue) {
        // The driest slot.
        let Some(k) = (0..prints.list.len())
            .min_by(|&a, &b| prints.list[a].damp.total_cmp(&prints.list[b].damp))
        else {
            break;
        };
        let p = &mut prints.list[k];
        let fwd = heading.normalize_or(Vec2::X);
        let side = fwd.perp();
        let mut xyz = Vec::with_capacity(PRINT_NA * PRINT_NB);
        for i in 0..PRINT_NA {
            let a = -PRINT_HALF[0] + 2.0 * PRINT_HALF[0] * i as f32 / (PRINT_NA - 1) as f32;
            for j in 0..PRINT_NB {
                let b = -PRINT_HALF[1] + 2.0 * PRINT_HALF[1] * j as f32 / (PRINT_NB - 1) as f32;
                let q = pos.xz() + fwd * a + side * b;
                xyz.push([q.x, ground(q), q.y]);
                p.mask[i * PRINT_NB + j] = zori_mask(a, b);
            }
        }
        p.damp = wet;
        debug!(
            "grit: print at ({:.2}, {:.2}), {:.3} m up over the foot's {:.3}, damp {wet:.2}",
            pos.x,
            pos.z,
            ground(pos.xz()),
            pos.y
        );
        if let Some(mut m) = meshes.get_mut(&p.mesh) {
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, xyz);
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, print_colors(&p.mask, p.damp, args.view));
        }
        if let Ok(mut v) = shown.get_mut(p.entity) {
            *v = Visibility::Inherited;
        }
        prints.laid += 1;
    }
    // Drying, a few times a second.
    prints.clock += dt;
    if prints.clock >= 0.25 {
        // On the game's clock and `--dry-scale`; `--wet-lapse` speeds the cloth's wicking.
        let step = std::mem::take(&mut prints.clock);
        let loss = step * wet_args.dry_scale / PRINT_DRY_SECONDS;
        let mut showing = 0;
        for p in &mut prints.list {
            if p.damp <= 0.0 {
                continue;
            }
            p.damp -= loss;
            if p.damp <= 0.02 {
                p.damp = 0.0;
                if let Ok(mut v) = shown.get_mut(p.entity) {
                    *v = Visibility::Hidden;
                }
                continue;
            }
            showing += 1;
            if let Some(mut m) = meshes.get_mut(&p.mesh) {
                m.insert_attribute(Mesh::ATTRIBUTE_COLOR, print_colors(&p.mask, p.damp, args.view));
            }
        }
        prints.showing = showing;
    }
    books.busy[2] += t0.elapsed().as_secs_f64();
}

// ---------------------------------------------------------------------------------------------
// The sandals' look
// ---------------------------------------------------------------------------------------------

/// A zori or tabi mesh, whether it is the zori, and per vertex its foot and how low on the foot
/// it lies.
type FootPart = (Handle<Mesh>, bool, Vec<(u8, f32)>);

/// The zori and tabi meshes.
#[derive(Resource, Default)]
pub struct FeetLook {
    parts: Vec<FootPart>,
    found: bool,
    shown: [[f32; 2]; 2],
    clock: f32,
}

/// Linear colors: the garden's gravel (the mean of `karesansui_color.png`, measured), the zori's
/// straw and the tabi's cotton (`cloth.rs`).
const SAND: Vec3 = Vec3::new(0.30, 0.28, 0.24);
const STRAW: Vec3 = Vec3::new(0.477, 0.367, 0.181);
const TABI: Vec3 = Vec3::new(0.787, 0.787, 0.75);

/// Wetness and sand on the zori and the tabi, as vertex colors per foot: wet straw and wet
/// cotton darken, and sand turns the sole and the tabi's lower edge toward the gravel's color.
#[allow(clippy::too_many_arguments)]
fn color_feet(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    args: Res<GritArgs>,
    wading: Res<crate::wade::Wading>,
    soles: Res<Soles>,
    bodies: Query<&crate::body::Body, With<crate::body::WalkerBody>>,
    parts: Query<(&Name, &Mesh3d)>,
    mut look: ResMut<FeetLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut books: ResMut<GritBooks>,
) {
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(0.0, 0.1)
    };
    let look = &mut *look;
    if !look.found {
        let Some(body) = bodies.iter().next() else {
            return;
        };
        let sk = &body.skeleton;
        let feet = [0, 1].map(|s| sk.model[sk.b.foot[s]].p);
        for (name, mesh) in &parts {
            let zori = name.as_str() == "zori";
            if !zori && name.as_str() != "tabi" {
                continue;
            }
            let Some(m) = meshes.get(&mesh.0) else {
                continue;
            };
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
                m.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            let per: Vec<(u8, f32)> = pos
                .iter()
                .map(|p| {
                    let p = Vec3::from_array(*p);
                    let side = (p.distance(feet[1]) < p.distance(feet[0])) as u8;
                    let low = if zori {
                        1.0
                    } else {
                        1.0 - crate::bed::smoothstep(0.03, 0.09, p.y)
                    };
                    (side, low)
                })
                .collect();
            look.parts.push((mesh.0.clone(), zori, per));
        }
        if look.parts.len() < 2 {
            look.parts.clear();
            return;
        }
        look.found = true;
        look.shown = [[-1.0; 2]; 2];
    }
    look.clock += dt;
    if look.clock < 0.2 {
        return;
    }
    look.clock = 0.0;
    let now = [0, 1].map(|k| [wading.sole[k], (soles.grit[k] / SOLE_MAX).clamp(0.0, 1.0)]);
    let changed = (0..2).any(|k| {
        (now[k][0] - look.shown[k][0]).abs() > 0.01 || (now[k][1] - look.shown[k][1]).abs() > 0.01
    });
    if !changed {
        return;
    }
    let t0 = std::time::Instant::now();
    look.shown = now;
    for (mesh, zori, per) in &look.parts {
        let Some(mut m) = meshes.get_mut(mesh) else {
            continue;
        };
        let (base, dark) = if *zori { (STRAW, 0.35) } else { (TABI, 0.4) };
        let colors: Vec<[f32; 4]> = per
            .iter()
            .map(|&(side, low)| {
                let [wet, cover] = now[side as usize];
                let wet_tint = Vec3::splat(1.0 - dark * wet);
                let sand = if args.view {
                    Vec3::new(2.0, 0.6, 0.0)
                } else {
                    SAND / base * (1.0 - 0.4 * wet)
                };
                let c = wet_tint.lerp(sand, cover * low * 0.85);
                [c.x, c.y, c.z, 1.0]
            })
            .collect();
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    books.busy[2] += t0.elapsed().as_secs_f64();
}

/// Every 600 frames: the systems' cost and the books, with the gravel's volume against them.
fn report(
    gravel: Option<Res<Gravel>>,
    soles: Res<Soles>,
    prints: Res<Prints>,
    grits: Query<&Grit>,
    mut books: ResMut<GritBooks>,
) {
    books.frames += 1;
    if !books.frames.is_multiple_of(600) {
        return;
    }
    let ms = books.busy.map(|b| b * 1e3 / 600.0);
    let coat: f64 = grits.iter().map(|g| g.coat.held()).sum();
    // Texels past a half and nine tenths of a full coat.
    let (half, full) = grits.iter().fold((0, 0), |(h, f), g| {
        let over = |x: f32| g.coat.g.iter().filter(|&&v| v > x * GRIT_MAX).count();
        (h + over(0.5), f + over(0.9))
    });
    let texels: usize = grits.iter().map(|g| g.coat.texels()).sum();
    let sole = soles.grit[0] as f64 + soles.grit[1] as f64;
    let l = books.ledger;
    // The gravel's volume now, plus the sand held and gone elsewhere, against the start.
    let off = match (gravel.as_ref(), books.start) {
        (Some(g), Some(start)) => g.field.volume() + coat + sole + l.elsewhere + l.rinsed - start,
        _ => 0.0,
    };
    debug!(
        "grit: soles {:.4} ms, coat {:.4} ms (longest {:.3} ms), prints and feet {:.4} ms a frame (means of 600); coat {:.3} cm3 on {} texels ({} past half a full coat, {} past nine tenths), soles {:.3} / {:.3} cm3; picked {:.3} cm3, back on the gravel {:.3}, beside it {:.3}, rinsed {:.3}; gravel plus sand off by {:.2e} cm3 ({:.2e} of what moved); books off by {:.2e} cm3; prints {} showing, {} laid; on the cloth by touch {:.3} cm3, by kicks {:.3}; lowest cloth {:.1} cm over the sand",
        ms[0],
        ms[1],
        books.peak * 1e3,
        ms[2],
        coat * 1e6,
        texels,
        half,
        full,
        soles.grit[0] as f64 * 1e6,
        soles.grit[1] as f64 * 1e6,
        l.picked * 1e6,
        l.to_field * 1e6,
        l.elsewhere * 1e6,
        l.rinsed * 1e6,
        off * 1e6,
        off / l.picked.max(1e-12),
        (l.held() - coat - sole) * 1e6,
        prints.showing,
        prints.laid,
        books.by_touch * 1e6,
        books.by_kick * 1e6,
        books.lowest.unwrap_or(f32::NAN) * 100.0
    );
    books.busy = [0.0; 3];
    books.peak = 0.0;
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::gravel::REST;

    /// A flat garden of 2 m by 1.2 m on a 1 cm grid, with a stone (wall) in the middle.
    fn garden() -> Field {
        let (nu, nv) = (200, 120);
        let mut wall = vec![false; nu * nv];
        for j in 50..70 {
            for i in 90..110 {
                wall[j * nu + i] = true;
            }
        }
        Field::new(nu, nv, 0.01, 0.01, vec![REST; nu * nv], wall)
    }

    /// A strip of cloth 50 by 50 texels hanging over the garden at (0.3, 0.3) m.
    fn strip() -> (Sheet, Coat) {
        let sheet = Sheet::strip(50, 50);
        let coat = Coat::new(&sheet);
        (sheet, coat)
    }

    fn uv(t: usize) -> Vec2 {
        Vec2::new(0.3 + (t % 50) as f32 * TEXEL, 0.3 + (t / 50) as f32 * TEXEL)
    }

    /// The gravel, the sand on the cloth and the soles, and what fell beside the garden or into
    /// the water add up to the gravel at the start, through contact, kicks, steps, shedding as
    /// the cloth dries, and landing on sand, on a stone, beside the garden and in water.
    #[test]
    fn the_gravel_and_the_grit_keep_their_volume() {
        let mut field = garden();
        let start = field.volume();
        let (sheet, mut coat) = strip();
        let n = sheet.w * sheet.h;
        let mut soles = Soles::default();
        let mut ledger = Ledger::default();
        let mut touched = None;
        let mut worst = 0.0f64;
        let check = |field: &Field, coat: &Coat, soles: &Soles, ledger: &Ledger, worst: &mut f64| {
            // Measured on the gravel itself, with the f32 rounding left out of the sum.
            let total = field.volume()
                + coat.held()
                + soles.grit[0] as f64
                + soles.grit[1] as f64
                + ledger.elsewhere
                + ledger.rinsed;
            *worst = worst.max((total - start).abs());
            let books = ledger.held() - coat.held() - soles.grit[0] as f64 - soles.grit[1] as f64;
            // The coat keeps f32 volumes: within a hundred-thousandth of what moved.
            assert!(
                books.abs() < 1e-5 * ledger.picked.max(1e-9),
                "the books are off by {books:e} m3"
            );
        };
        // A soaked hem: the bottom eight rows touch the sand for 2 s.
        let mut s = vec![1.0f32; n];
        let under = vec![false; n];
        for _ in 0..20 {
            for t in 0..n {
                let gap = (t / 50) as f32 * TEXEL - 0.02;
                if gap < CONTACT {
                    let contact = 1.0 - gap.max(0.0) / CONTACT;
                    coat.touch(t, s[t], contact, uv(t), 0.1, &mut field, &mut ledger, &mut touched);
                }
            }
            check(&field, &coat, &soles, &ledger, &mut worst);
        }
        // Three steps of a soaked sandal beside it, each flicking sand onto the lower half.
        let near: Vec<(u32, f32)> = (0..n / 2)
            .map(|t| (t as u32, 1.0 - (t / 50) as f32 / 25.0))
            .collect();
        for k in 0..3 {
            let foot = Vec2::new(0.4 + 0.3 * k as f32, 0.25);
            coat.kick(&near, &s, foot, KICK, &mut field, &mut ledger, &mut touched);
            soles.step(k % 2, 1.0, Below::Sand(foot), Some(&mut field), &mut ledger, &mut touched);
            check(&field, &coat, &soles, &ledger, &mut worst);
        }
        let picked = ledger.picked;
        let on_cloth = coat.held();
        println!(
            "picked {:.3} cm3: {:.3} cm3 on the cloth over {} texels, {:.3} on the soles",
            picked * 1e6,
            on_cloth * 1e6,
            coat.texels(),
            (soles.grit[0] + soles.grit[1]) as f64 * 1e6
        );
        assert!(on_cloth > 0.5e-6, "too little sand on the cloth: {on_cloth:e}");
        // The hem's first row holds a full coat.
        assert!(coat.g[25] > 0.9 * GRIT_MAX, "row 0 holds {:e}", coat.g[25]);
        // The cloth dries over a minute, and sheds: the left fifth over the garden's sand, a
        // band over the stone, a band beside the garden, and the top rows dip into water.
        let below = |t: usize| -> Below {
            let x = t % 50;
            if x < 10 {
                Below::Sand(uv(t))
            } else if x < 20 {
                Below::Sand(Vec2::new(1.0, 0.6)) // the stone: no sand to land on
            } else if x < 30 {
                Below::Ground
            } else if x < 40 {
                Below::Water
            } else {
                Below::Sand(uv(t) + Vec2::new(0.5, 0.0))
            }
        };
        let mut wet_under = under.clone();
        for t in 45 * 50..n {
            wet_under[t] = true;
        }
        let mut time = 0.0f32;
        while time < 70.0 {
            let level = (1.0 - time / 60.0).max(0.0);
            s.iter_mut().for_each(|v| *v = level);
            let mut falls = Vec::new();
            coat.shed(&s, &wet_under, 0.1, &mut ledger, &mut falls);
            let landed: Vec<(Below, f32)> =
                falls.iter().map(|&(t, v)| (below(t as usize), v)).collect();
            land(&landed, Some(&mut field), &mut ledger, &mut touched);
            soles.dry([level; 2], [Below::Sand(Vec2::new(0.8, 0.3)); 2], 0.1, Some(&mut field), &mut ledger, &mut touched);
            check(&field, &coat, &soles, &ledger, &mut worst);
            time += 0.1;
        }
        println!(
            "after drying: on the cloth {:.2e} m3, soles {:.2e}; back on the gravel {:.3} cm3, beside {:.3}, rinsed {:.3}, rounded away {:.2e}; worst imbalance {:.2e} m3 ({:.2e} of what was picked, {:.2e} of the gravel)",
            coat.held(),
            soles.grit[0] + soles.grit[1],
            ledger.to_field * 1e6,
            ledger.elsewhere * 1e6,
            ledger.rinsed * 1e6,
            ledger.rounding * 1e6,
            worst,
            worst / picked,
            worst / start
        );
        assert_eq!(coat.texels(), 0, "dry cloth kept sand");
        assert!(coat.g.iter().all(|&g| g == 0.0));
        assert_eq!(soles.grit, [0.0; 2]);
        assert!(ledger.to_field > 0.0 && ledger.elsewhere > 0.0 && ledger.rinsed > 0.0);
        // Within a thousandth of the sand moved: the gravel's f32 heights round each deposit.
        assert!(worst < 1e-3 * picked, "imbalance {worst:e} m3");
    }

    /// Wet cloth keeps its sand; as it dries it sheds in step with its stickiness, and dry cloth
    /// keeps none.
    #[test]
    fn dry_cloth_sheds_its_grit() {
        let mut field = garden();
        let (sheet, mut coat) = strip();
        let n = sheet.w * sheet.h;
        let mut ledger = Ledger::default();
        let mut touched = None;
        let mut s = vec![1.0f32; n];
        for _ in 0..40 {
            for t in 0..n {
                coat.touch(t, s[t], 1.0, uv(t), 0.1, &mut field, &mut ledger, &mut touched);
            }
        }
        let full = coat.held();
        let under = vec![false; n];
        let shed = |coat: &mut Coat, s: &[f32], secs: f32, field: &mut Field, ledger: &mut Ledger| {
            let mut touched = None;
            for _ in 0..(secs * 10.0) as usize {
                let mut falls = Vec::new();
                coat.shed(s, &under, 0.1, ledger, &mut falls);
                let landed: Vec<(Below, f32)> =
                    falls.iter().map(|&(t, v)| (Below::Sand(uv(t as usize)), v)).collect();
                land(&landed, Some(field), ledger, &mut touched);
            }
        };
        // A minute soaked: nothing falls.
        shed(&mut coat, &s, 60.0, &mut field, &mut ledger);
        assert!((coat.held() - full).abs() < 1e-6 * full, "wet cloth lost sand");
        // Half dry, under the capillary bound: it holds what its stickiness allows.
        s.iter_mut().for_each(|v| *v = 0.3);
        shed(&mut coat, &s, 10.0, &mut field, &mut ledger);
        let ratio = coat.held() / full;
        println!("at s 0.3: {:.3} of the full coat (stickiness {:.3})", ratio, stick(0.3));
        assert!((ratio - stick(0.3) as f64).abs() < 0.01, "held {ratio}");
        // Dry: all of it falls.
        s.iter_mut().for_each(|v| *v = 0.0);
        shed(&mut coat, &s, 10.0, &mut field, &mut ledger);
        assert_eq!(coat.held(), 0.0, "dry cloth kept {:e}", coat.held());
        // All of it back on the gravel, less the f32 rounding.
        println!(
            "back on the gravel {:.6} of what was picked, rounding {:.2e}",
            ledger.to_field / ledger.picked,
            ledger.rounding / ledger.picked
        );
        assert!((ledger.to_field - ledger.picked).abs() < 1e-3 * ledger.picked);
    }

    /// Under water the sand rinses off within seconds, into the river's account.
    #[test]
    fn water_rinses_the_grit() {
        let mut field = garden();
        let (sheet, mut coat) = strip();
        let n = sheet.w * sheet.h;
        let mut ledger = Ledger::default();
        let mut touched = None;
        let s = vec![1.0f32; n];
        for t in 0..n {
            coat.touch(t, 1.0, 1.0, uv(t), 2.0, &mut field, &mut ledger, &mut touched);
        }
        let under = vec![true; n];
        for _ in 0..100 {
            let mut falls = Vec::new();
            coat.shed(&s, &under, 0.1, &mut ledger, &mut falls);
            assert!(falls.is_empty());
        }
        println!("after 10 s under water: {:.2e} of the sand left", coat.held() / ledger.picked);
        assert!(coat.held() < 0.01 * ledger.picked);
        // A sole rinses at its first step into water.
        let mut soles = Soles::default();
        soles.step(0, 1.0, Below::Sand(Vec2::new(1.5, 0.3)), Some(&mut field), &mut ledger, &mut touched);
        assert!(soles.grit[0] > 0.0);
        soles.step(0, 1.0, Below::Water, Some(&mut field), &mut ledger, &mut touched);
        assert_eq!(soles.grit[0], 0.0);
    }

    /// Where a soaked sandal's flicks land on the real robe, dressed and standing, with the
    /// skirt wet to 30 cm: prints the coat's share over the hem after four steps.
    #[test]
    fn kicks_coat_the_back_of_the_hem() {
        use crate::kimono::{self, KimonoSpec};
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(crate::body::BODY_GLB);
        let sk = crate::body::Skeleton::load(&path).expect("body.glb");
        let g = kimono::build(&KimonoSpec::walker(), &sk);
        let sheet = Sheet::new(&g);
        let of = TexelsOf::new(&sheet, g.rest.len());
        let floor = g.rest.iter().map(|p| p.y).fold(f32::MAX, f32::min) - g.spec.hem;
        let vy: Vec<f32> = g.particle.iter().map(|&q| g.rest[q as usize].y - floor).collect();
        let n = sheet.w * sheet.h;
        let height: Vec<f32> = (0..n)
            .map(|t| if sheet.panel[t] == u16::MAX { 9.0 } else { sheet.bilerp(t, &vy) })
            .collect();
        let s: Vec<f32> = height.iter().map(|&h| if h < 0.3 { 0.8 } else { 0.0 }).collect();
        let b = &sk.b;
        let ankle = [0, 1].map(|k| sk.model[b.foot[k]].p);
        let fwd = (sk.model[b.toes[0]].p - ankle[0]).xz().normalize();
        let mut field = garden();
        let mut ledger = Ledger::default();
        let mut touched = None;
        let mut coat = Coat::new(&sheet);
        for k in 0..4 {
            let foot = ankle[k % 2].with_y(floor);
            let near = kick_targets(&sheet, &g, &of, &g.rest, &s, foot, fwd);
            coat.kick(&near, &s, Vec2::new(1.5, 0.3), KICK * 0.8, &mut field, &mut ledger, &mut touched);
        }
        let mut rows = std::collections::BTreeMap::new();
        for t in 0..n {
            if coat.g[t] > 0.0 {
                let e = rows.entry((height[t] * 100.0) as i32).or_insert((0u32, 0u32, 0.0f32));
                e.0 += 1;
                e.1 += (coat.g[t] > 0.5 * GRIT_MAX) as u32;
                e.2 += coat.g[t];
            }
        }
        for (h, (count, half, vol)) in &rows {
            println!("{h:3} cm: {count:5} texels, {half:5} past half a coat, {:.3} cm3", vol * 1e6);
        }
        let half: u32 = rows.values().map(|r| r.1).sum();
        println!("{} texels past half a coat, {:.2} cm3 on the cloth", half, coat.held() * 1e6);
        assert!(half > 300, "the kicks spread too thin: {half} texels past half a coat");
    }

    #[test]
    fn the_print_follows_the_zori() {
        assert!(zori_mask(0.0, 0.0) > 0.99);
        assert!(zori_mask(0.1, 0.0) > 0.99);
        assert!(zori_mask(0.0, 0.07) < 0.01);
        assert!(zori_mask(0.17, 0.0) < 0.01);
    }
}

/// Prints where the stepping stones and the garden's corners lie, for scripted walks:
/// `cargo test --release grit_probe -- --ignored --nocapture`.
#[cfg(test)]
#[test]
#[ignore]
fn grit_probe() {
    use crate::bed::Bed;
    let mut bed = Bed::step_pool(crate::SEED);
    let noise = crate::trees::land_noise();
    bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
        crate::trees::ground_at(b, &noise, x, z)
    });
    for (c, r) in crate::scenery::stepping_stones(&bed) {
        println!("stone ({:.2}, {:.2}) r {r:.2}", c.x, c.y);
    }
    for (u, v) in [(0.0, 0.0), (0.0, 2.6), (5.0, 0.0), (5.0, 2.6), (2.5, 1.3)] {
        let p = crate::scenery::garden_xz(u, v);
        println!("garden ({u}, {v}) at ({:.2}, {:.2})", p.x, p.y);
    }
}
