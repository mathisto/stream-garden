// The koi pond's surface, as water you look into.
//
// * Reflection. The water is lit twice, with and without its specular; the difference is the
//   reflection of the environment map (the sky) and the sun's glint. A second camera mirrored in
//   the surface (`src/reflect.rs`) adds what stands near the pond (the banks, the bamboo, the
//   trees) by Fresnel for water: 2% looking straight down, 5% at 60 degrees from the normal, 14%
//   at 70, 40% at 80 (Schlick, F0 = ((n - 1) / (n + 1))^2 = 0.02). Where that image is opaque
//   its light replaces the sky's. It is HDR, untonemapped, at the main camera's exposure, so it
//   adds straight to the lit color, before the haze and the tonemapper.
//
// * What lies under the water. Bevy's stock transmission refracts by one thickness for the whole
//   sheet and tints by it, which cannot tell a koi 5 cm down from the silt 35 cm down and drew
//   each lily pad twice. Here the depth prepass says how deep the water is behind each pixel
//   (the column), and that length sets everything: the refraction offset (Snell's law: the ray
//   bends toward the vertical, so what lies deep appears shifted toward the viewer's far side
//   and shallow things hardly move, and things at the surface not at all), and the Beer-Lambert
//   absorption, with the water's own scattered light, the veil, filling in what is absorbed.
//   Samples that fall on anything nearer than the water or above it (a pad, a rim stone, the
//   bank) are refused and the shift is halved, then dropped.
//
// * Ripples. `src/ripple.rs` uploads the live disturbances; their sum of dispersive wave packets
//   tilts the surface normal, which bends the reflection, the refraction and the glint alike.
//   Koi swimming near the surface push a small bulge and a V wake ahead of and behind them.
//
// * Blood (2026-12-17). `src/blood.rs` keeps a grid of blood fraction over the pond. Where it is
//   above zero the column also absorbs by hemoglobin's spectrum over the light's path down and
//   up, dims the water's own veil, and adds the light the red cells scatter back.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
    view_transformations::{
        depth_ndc_to_view_z, ndc_to_uv, position_ndc_to_world, position_world_to_ndc,
        position_world_to_view, uv_to_ndc,
    },
};
@if(DEPTH_PREPASS) import bevy_pbr::prepass::utils::prepass_depth;
@if(VIEW_TRANSMISSION_TEXTURE) import bevy_pbr::render::mesh_view_bindings::{view_transmission_texture, view_transmission_sampler};

struct Optics {
    // rgb: extinction per meter of water column; w: the longest column believed (m)
    absorb: vec4<f32>,
    // x: refraction gain; y: reflection shift per unit slope; z: breeze slope
    misc: vec4<f32>,
}

struct Ripples {
    // xy: world x, z; z: age (s); w: strength, negative for a kiss. The events, then their
    // echoes off the rim (image sources mirrored across its straight sides, `ripple::echoes`).
    events: array<vec4<f32>, 48>,
    // xy: head x, z; z: how strong the wake is
    wakes: array<vec4<f32>, 12>,
    // xy: heading; z: speed (m/s)
    wake_dirs: array<vec4<f32>, 12>,
    // x: wavenumber; y: phase speed; z: group speed; w: slope weight
    waves: array<vec4<f32>, 6>,
    // x: ring sources (events, then echoes); y: wakes; z: events alone
    counts: vec4<u32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var mirror_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var mirror_sampler: sampler;
// x: 1 / the sky light's intensity, which `time_of_day` raises as a fill after sunset
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> sky_params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> optics: Optics;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> ripples: Ripples;
// The blood fraction times BLOOD_SCALE on a grid over the pond; R32Float, filtered here.
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var blood_tex: texture_2d<f32>;
// x, z of the grid's corner, 1 / its width and depth (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> blood_area: vec4<f32>;

// Water's F0, ((n - 1) / (n + 1))^2 for n = 1.33.
const F0: f32 = 0.02;
const IOR: f32 = 1.33;
// Anything shallower than this (m) is the surface itself: a pad, a petal, a flush stone. It
// cannot stop a ray under the water.
const MIN_COLUMN: f32 = 0.015;
// The ray has gone behind the scene when the scene is nearer by more than this (m).
const HIT_SLACK: f32 = 0.004;
// The march along the bent ray (m): fine steps through the first 24 cm, where the koi swim
// (5 to 15 cm down, 7 to 22 cm along a ray bent to 43 degrees), then coarse ones out to 0.72 m,
// for the silt at 0.35 to 0.4 m down (0.5 m along the ray).
const FINE_STEP: f32 = 0.02;
const FINE_STEPS: i32 = 12;
const COARSE_STEP: f32 = 0.06;
const MARCH_STEPS: i32 = 20;
// The deepest an event's ring is felt from its center, and the packet width in wavelengths.
const REACH: f32 = 1.6;
const WIDTH_0: f32 = 1.5;
const WIDTH_GROWTH: f32 = 0.5;
// The film and the pond's walls damp every ring on top of viscosity (1/s).
const FILM: f32 = 0.35;
// Viscous decay of amplitude, 2 nu k^2, with nu = 1e-6 m^2/s.
const VISCOSITY2: f32 = 2e-6;
// A kiss makes only the short waves: wavenumbers above this (2 pi / 3 cm).
const KISS_K_MIN: f32 = 200.0;
// The most the surface may tilt (sine of its slope).
const MAX_SLOPE: f32 = 0.35;
// How long a plop's crown and foam last (s).
const SPLASH_LIFE: f32 = 0.4;
// A wake's bulge (m of height), its half width (m), and the V's half angle (tan) and height (m).
const WAKE_BULGE: f32 = 0.0025;
const WAKE_RADIUS: f32 = 0.045;
const WAKE_V: f32 = 0.0009;
const WAKE_TAN: f32 = 0.45;

// ---- Blood (2026-12-17, `src/blood.rs`) ----------------------------------------------------
// Oxyhemoglobin's spectrum (OMLC) at 31 bands from 400 to 700 nm, folded through the CIE 1931
// matching functions and D65 into linear red, green and blue (`blood::BANDS`), then merged into 8
// bands of near-equal absorbance, since every term below depends on a band only through it
// (`tools/blood_bands.py` prints these lines).
// 8 merged bands: largest error against 31 bands, transmittance 0.0067, reflectance 0.0011
// Reduced scattering per cm per unit blood fraction, the same at every band (`blood.rs`).
const BLOOD_SCATTER: f32 = 24.0;
// Share of diffuse light under the surface that the surface turns back down: past the critical
// angle 1 - 1/n^2 = 43% of it, plus Fresnel within the cone, about 47% in all.
const INSIDE_REFLECT: f32 = 0.47;
// The blood textures hold the fraction times this.
const BLOOD_SCALE: f32 = 1000.0;

struct BloodOptics {
    // What passes `path` cm and `short` cm of the bloody water, per channel.
    t: vec3<f32>,
    t_short: vec3<f32>,
    // What a layer `layer` cm deep scatters back over a black floor (Kubelka-Munk), per channel.
    r: vec3<f32>,
}

// One band: Beer-Lambert extinction (absorption plus the cells' reduced scattering, `k.x` per
// fraction cm) over each path, and the Kubelka-Munk reflectance of a finite layer with K = 2 mu_a
// and S = 3/4 mu_s', written R = (1 - y) / ((a + b) - (a - b) y) with a = 1 + K/S,
// b = sqrt(a^2 - 1) and y = exp(-2 b S X) (`k.y` is 2 b S per fraction cm, `k.z` and `k.w` are
// a + b and a - b), which is sinh(bSX) / (a sinh(bSX) + b cosh(bSX)) without the overflow. K/S
// does not depend on the fraction, so a and b are constants.
fn blood_band(o: ptr<function, BloodOptics>, k: vec4<f32>, w: vec3<f32>, c: f32, path: f32, short: f32, layer: f32) {
    (*o).t += w * exp(-k.x * c * path);
    (*o).t_short += w * exp(-k.x * c * short);
    let y = exp(-k.y * c * layer);
    (*o).r += w * (1.0 - y) / (k.z - k.w * y);
}

// Call only with c > 0. Paths in cm.
fn blood_optics(c: f32, path: f32, short: f32, layer: f32) -> BloodOptics {
    var o: BloodOptics;
    o.t = vec3(0.0);
    o.t_short = vec3(0.0);
    o.r = vec3(0.0);
    blood_band(&o, vec4(25.537, 21.916, 1.77951, 0.561954), vec3(0.02269, 0.00000, 0.00000), c, path, short, layer); // a 0.6673
    blood_band(&o, vec4(26.531, 28.835, 2.08218, 0.480265), vec3(0.21350, 0.00000, 0.00000), c, path, short, layer); // a 1.099
    blood_band(&o, vec4(30.489, 50.423, 3.12162, 0.320346), vec3(0.26408, 0.00000, 0.00000), c, path, short, layer); // a 2.818
    blood_band(&o, vec4(41.136, 98.148, 5.63028, 0.177611), vec3(0.14217, 0.01170, 0.00000), c, path, short, layer); // a 7.442
    blood_band(&o, vec4(128.48, 452.48, 25.1776, 0.0397179), vec3(0.12250, 0.32043, 0.06837), c, path, short, layer); // a 45.37
    blood_band(&o, vec4(235.43, 881, 48.9649, 0.0204228), vec3(0.18830, 0.53531, 0.39194), c, path, short, layer); // a 91.82
    blood_band(&o, vec4(407.24, 1568.5, 87.1531, 0.0114741), vec3(0.02592, 0.13256, 0.35360), c, path, short, layer); // a 166.4
    blood_band(&o, vec4(1732.5, 6869.9, 381.666, 0.00262009), vec3(0.02084, 0.00000, 0.18609), c, path, short, layer); // a 742
    // That light leaves through the surface from below, which turns INSIDE_REFLECT of it back to
    // meet the cells again (Saunderson's correction).
    o.r = (1.0 - INSIDE_REFLECT) * o.r / (1.0 - INSIDE_REFLECT * o.r);
    return o;
}

// The longest path (cm) the water's own veil light is taken to cross: it is scattered back
// within about a third of a meter, Secchi depth over four, and crosses that twice.
const VEIL_PATH: f32 = 60.0;

// The pond's blood fraction at world (x, z), filtered bilinearly from the grid.
fn pond_blood(p: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(blood_tex));
    let q = (p - blood_area.xy) * blood_area.zw * size - 0.5;
    let base = floor(q);
    let f = q - base;
    let hi = vec2<i32>(size) - vec2(1, 1);
    let i0 = clamp(vec2<i32>(base), vec2(0, 0), hi);
    let i1 = clamp(vec2<i32>(base) + vec2(1, 1), vec2(0, 0), hi);
    let a = textureLoad(blood_tex, vec2(i0.x, i0.y), 0).r;
    let b = textureLoad(blood_tex, vec2(i1.x, i0.y), 0).r;
    let c = textureLoad(blood_tex, vec2(i0.x, i1.y), 0).r;
    let d = textureLoad(blood_tex, vec2(i1.x, i1.y), 0).r;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y) / BLOOD_SCALE;
}

// ---- Ripples --------------------------------------------------------------------------------

// The slope of the rings of one event at p: the gradient of the height, in x and z. Each
// wavelength is a packet riding out at its group speed cg, its crests moving at the phase speed
// c: height ~ cos(k (r - c t)) under a Gaussian envelope centered on r = cg t, with amplitude
// falling as 1/sqrt(r) (the circle's length grows) and by viscosity and the film. The envelope
// widens a little with time as dispersion spreads the packet.
fn ring_slope(p: vec2<f32>, e: vec4<f32>) -> vec2<f32> {
    let d = p - e.xy;
    let r = length(d);
    if r > REACH { return vec2(0.0); }
    let age = e.z;
    let strength = abs(e.w);
    let kiss = e.w < 0.0;
    var g = 0.0;
    for (var j = 0u; j < 6u; j++) {
        let w = ripples.waves[j];
        if kiss && w.x < KISS_K_MIN { continue; }
        let lambda = 6.2832 / w.x;
        let sigma = lambda * (WIDTH_0 + WIDTH_GROWTH * age);
        let off = (r - w.z * age) / sigma;
        let env = exp(-0.5 * off * off);
        let decay = exp(-(VISCOSITY2 * w.x * w.x + FILM) * age);
        // Energy spreads over the ring: amplitude ~ 1 / sqrt(r), as measured 10 cm out.
        let spread = sqrt(0.1 / (r + 0.03));
        let widen = sqrt(WIDTH_0 / (WIDTH_0 + WIDTH_GROWTH * age));
        g += -w.w * env * decay * spread * widen * sin(w.x * (r - w.y * age));
    }
    // Strength 0.1, a kiss, is a faint ring of fine ripples and is boosted to read; a stone's
    // train grows with the square root of its strength, since a harder drop is not a taller
    // wave in proportion.
    let gain = select(sqrt(strength), 3.0 * strength, kiss);
    // The impact takes a moment to become waves, and the center has no direction.
    let onset = (1.0 - exp(-age * 25.0)) * smoothstep(0.0, 0.015, r);
    return d / max(r, 1e-4) * g * gain * onset;
}

// A koi's wake as a height field at p, in meters: a bulge riding just ahead of its head and a
// V of two faint ridges trailing behind (a submerged body shows no more at the surface).
fn wake_height(p: vec2<f32>, head: vec2<f32>, dir: vec2<f32>, strength: f32) -> f32 {
    let q = p - head;
    let side = vec2(-dir.y, dir.x);
    let along = dot(q, dir);
    let across = dot(q, side);
    let a = along - 0.03;
    var h = WAKE_BULGE * exp(-(a * a + across * across) / (2.0 * WAKE_RADIUS * WAKE_RADIUS));
    let back = -along;
    if back > 0.0 {
        let off = (abs(across) - back * WAKE_TAN) / (0.008 + 0.05 * back);
        h += WAKE_V * exp(-off * off) * exp(-back / 0.18) * smoothstep(0.0, 0.03, back);
    }
    return h * strength;
}

// The surface's slope at p: the rings, the wakes, and a faint breeze. The rings and the wakes
// calm toward the shore (`calm`, 0 to 1).
fn surface_slope(p: vec2<f32>, calm: f32) -> vec2<f32> {
    var g = vec2(0.0);
    for (var i = 0u; i < ripples.counts.x; i++) {
        g += ring_slope(p, ripples.events[i]);
    }
    for (var i = 0u; i < ripples.counts.y; i++) {
        let wk = ripples.wakes[i];
        let near = p - wk.xy;
        if dot(near, near) > 0.5 { continue; }
        let dir = ripples.wake_dirs[i].xy;
        let eps = 0.004;
        let h0 = wake_height(p, wk.xy, dir, wk.z);
        let hx = wake_height(p + vec2(eps, 0.0), wk.xy, dir, wk.z);
        let hz = wake_height(p + vec2(0.0, eps), wk.xy, dir, wk.z);
        g += vec2(hx - h0, hz - h0) / eps;
    }
    g *= calm;
    // A still pond is never quite still: a faint, slow breeze breaks the mirror's perfection.
    let t = globals.time;
    let breeze = vec2(
        cos(p.x * 9.0 + t * 0.9) * 0.9 + sin(p.x * 7.0 - t * 1.1 + p.y * 3.0) * 0.5,
        cos(p.y * 11.0 + t * 0.8) * 0.9 + sin(p.x * 5.0 + t * 0.6 - p.y * 7.0) * 0.5,
    ) * optics.misc.z;
    g += breeze;
    let m = length(g);
    return g * min(1.0, MAX_SLOPE / max(m, 1e-5));
}

// The white of a stone's impact at p: a ring of foam where the crown of water falls back, which
// runs out over a third of a second, and a flash at the center that is gone sooner. Only the
// first instant of a plop; a kiss makes none.
fn splash_foam(p: vec2<f32>) -> f32 {
    var foam = 0.0;
    // The events alone: an echo carries rings, not the splash.
    for (var i = 0u; i < ripples.counts.z; i++) {
        let e = ripples.events[i];
        if e.w < 0.0 || e.z > SPLASH_LIFE { continue; }
        let r = length(p - e.xy);
        let life = e.z / SPLASH_LIFE;
        // The crown spreads fast and slows as it falls: 8 cm in the first 0.3 s.
        let crown = 0.015 + 0.09 * (1.0 - (1.0 - life) * (1.0 - life));
        let ring = exp(-pow((r - crown) / 0.008, 2.0));
        let flash = exp(-pow(r / 0.03, 2.0)) * (1.0 - smoothstep(0.0, 0.4, life));
        foam += (0.9 * ring + flash) * pow(1.0 - life, 2.0) * smoothstep(0.0, 0.05, life) * sqrt(e.w);
    }
    return min(foam, 1.0);
}

// ---- What lies under the water --------------------------------------------------------------

// Under DLSS the main pass fills only the top-left `main_pass_viewport.zw` of the full-size
// textures (Bevy's `MainPassResolutionOverride`), so screen positions map to texels through that
// size. Without DLSS it equals `viewport.zw`.
fn scene_position(pixel: vec2<f32>, depth: f32) -> vec3<f32> {
    let uv = pixel / view.main_pass_viewport.zw;
    return position_ndc_to_world(vec3(uv_to_ndc(uv), depth));
}

// One look along the bent ray at distance s under the surface point p: where the point lands on
// the screen, whether the scene there lies in front of it (`gap` is how much nearer, in meters
// along the view, so positive means the ray has gone behind something), and whether that thing
// is under the surface (`below`) rather than a pad, a stone or the bank.
struct Probe {
    uv: vec2<f32>,
    gap: f32,
    below: bool,
    inside: bool,
}

fn probe(p: vec3<f32>, bent: vec3<f32>, s: f32) -> Probe {
    var out: Probe;
    out.gap = -1.0;
    out.below = false;
@if(DEPTH_PREPASS) {
    let size = view.main_pass_viewport.zw;
    let clip = view.clip_from_world * vec4(p + bent * s, 1.0);
    out.uv = ndc_to_uv(clip.xy / clip.w);
    out.inside = clip.w > 0.0 && all(out.uv > vec2(0.002)) && all(out.uv < vec2(0.998));
    if !out.inside { return out; }
    let px = vec2<i32>(out.uv * size);
    let d = prepass_depth(vec4(vec2<f32>(px), 0.0, 0.0), 0u);
    // Depth 0 is the far plane: nothing there.
    if d <= 0.0 { return out; }
    out.gap = depth_ndc_to_view_z(d) + clip.w;
    if out.gap > HIT_SLACK {
        out.below = scene_position(vec2<f32>(px) + 0.5, d).y < p.y - MIN_COLUMN;
    }
}
    return out;
}

// The light that reaches the eye from under the surface point `p`, looking along `eye_dir`
// (unit, from the eye): the scene behind it, refracted, dimmed by the water it crosses and
// veiled by the water's own light.
//
// The bent ray is marched through the depth prepass, as screen-space reflections are, in steps
// of 4.5 cm, until it passes behind the first thing in front of it, then bisected onto its
// surface.
// The prepass has no water in it, so the first thing is what a swimmer or the floor shows.
// Anything at or above the surface (a pad, a stone, the bank) is not under the water and cannot
// stop a ray under it: the march steps over it, which is what keeps a pad from showing a
// refracted ghost. The distance marched is the water the light crossed.
fn under_water(frag: vec4<f32>, p: vec3<f32>, eye_dir: vec3<f32>, n: vec3<f32>, veil: vec3<f32>, white: vec3<f32>, blood: f32) -> vec3<f32> {
@if(DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE) {
    let size = view.main_pass_viewport.zw;
    let uv0 = frag.xy / size;
    var bent = refract(eye_dir, n, 1.0 / IOR);
    if dot(bent, bent) < 0.5 { bent = eye_dir; }
    // Refraction gain: 1 is Snell's law; less lets the ray bend less than it should.
    bent = normalize(mix(eye_dir, bent, optics.misc.x));

    var prev = 0.0;
    var hit = -1.0;
    var uv = uv0;
    // Whether the ray has gone under something in the water, deeper than its top: a koi, whose
    // underside and the floor behind it the frame does not hold.
    var under = false;
    for (var i = 1; i <= MARCH_STEPS; i++) {
        let fine = i <= FINE_STEPS;
        let s = select(
            FINE_STEP * f32(FINE_STEPS) + COARSE_STEP * f32(i - FINE_STEPS),
            FINE_STEP * f32(i),
            fine
        );
        let thick = select(COARSE_STEP * 1.2, FINE_STEP * 1.25, fine);
        let pr = probe(p, bent, s);
        if !pr.inside { break; }
        // A hit counts only just behind the surface, within a step of it. The prepass holds a
        // koi's top and no more, so a ray that is already deeper than that has passed under the
        // fish, and counting it would paint the koi again, deeper and dimmer, a stretched second
        // copy. Beyond a fish's depth the steps lengthen, since only the floor is there, and the
        // floor is wide enough to be taken at that length.
        if pr.gap > HIT_SLACK && pr.gap < thick && pr.below {
            var lo = prev;
            var hi = s;
            var best = pr;
            for (var k = 0; k < 5; k++) {
                let mid = 0.5 * (lo + hi);
                let pm = probe(p, bent, mid);
                if pm.gap > HIT_SLACK && pm.gap < thick && pm.below {
                    hi = mid;
                    best = pm;
                } else {
                    lo = mid;
                }
            }
            hit = hi;
            uv = best.uv;
            break;
        }
        if pr.below && pr.gap >= thick { under = true; }
        prev = s;
    }

    // A ray that passed under a koi and found nothing after it would fall back to the pixel's
    // own unrefracted view, which is the koi itself: a second fish beside its refracted image.
    // What lies there is the floor in the fish's lee, which the frame never saw; read it as deep
    // water.
    if hit < 0.0 && under {
        if blood > 1e-7 {
            let o = blood_optics(blood, VEIL_PATH, VEIL_PATH, optics.absorb.w * 100.0);
            return veil * o.t + white * o.r;
        }
        return veil;
    }
    var path = hit;
    if hit < 0.0 {
        // The ray left the screen or went under a pad, where the buffers hold nothing of it: take
        // what the pixel itself shows, unrefracted, with the column behind it.
        let corner = vec2<i32>(size) - vec2(1, 1);
        let px0 = clamp(vec2<i32>(frag.xy), vec2(0, 0), corner);
        let d0 = prepass_depth(vec4(vec2<f32>(px0), 0.0, 0.0), 0u);
        path = optics.absorb.w;
        if d0 > 0.0 {
            path = min(length(scene_position(vec2<f32>(px0) + 0.5, d0) - p), optics.absorb.w);
        }
    }
    let back = textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv * size / view.viewport.zw, 0.0).rgb;
    let keep = exp(-optics.absorb.rgb * path);
    if blood > 1e-7 {
        // The blood's path is the water's: down to what the ray hit and back up (the absorption
        // above is tuned per meter of that down-and-up view, `reflect.rs`). The cells scatter
        // back from the column over it, as deep as the ray went.
        let o = blood_optics(blood, 200.0 * path, min(200.0 * path, VEIL_PATH), 100.0 * path * max(-bent.y, 0.2));
        return back * keep * o.t + veil * (1.0 - keep) * o.t_short + white * o.r;
    }
    return back * keep + veil * (1.0 - keep);
} @else {
    return veil;
}
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // The material asks for transmission only so that Bevy gives it the frame to read. We do the
    // refraction and the dimming below, so the stock transmission is switched off: with no
    // transmission, no thickness and an index of 1 it also takes its cheapest path, one tap in
    // place of eight blurred ones, whose result the shader multiplies by zero. What is left of
    // the material is the water's own diffuse: the veil.
    pbr_input.material.specular_transmission = 0.0;
    pbr_input.material.thickness = 0.0;
    pbr_input.material.ior = 1.0;

    // The surface tilted by the ripples; the shading normal carries it into the lighting.
    let p = in.world_position.xz;
    let calm = smoothstep(0.02, 0.14, in.uv.x);
    let slope = surface_slope(p, calm);
    let n = normalize(vec3(-slope.x, 1.0, -slope.y));
    pbr_input.N = n;

    // Open water has nothing over it to occlude the sky, and the mirror carries what stands near
    // it. Screen-space AO on the flat surface is only its noise: Bevy turns it into specular
    // occlusion, which at a grazing view follows it almost one to one and speckled the reflected
    // sky like snow.
    pbr_input.diffuse_occlusion = vec3(1.0);
    pbr_input.specular_occlusion = 1.0;
    var out: FragmentOutput;
    let with_sky = apply_pbr_lighting(pbr_input);
    var dry = pbr_input;
    dry.material.reflectance = vec3(0.0);
    let veil = apply_pbr_lighting(dry).rgb;
    let sky = (with_sky.rgb - veil) * sky_params.x;

    let to_eye = view.world_position.xyz - in.world_position.xyz;
    let v = normalize(to_eye);
    let cos_t = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = F0 + (1.0 - F0) * pow(1.0 - cos_t, 5.0);

    // The reflection moves with the slope: a ray off a tilted surface turns by twice the tilt.
    let tilt = (view.view_from_world * vec4(-slope.x, 0.0, -slope.y, 0.0)).xy;
    let uv = in.position.xy / view.main_pass_viewport.zw + tilt * vec2(0.5, -0.5) * optics.misc.y;
    // Four taps a texel and a half apart: the mirror image has no anti-aliasing, and a pond's
    // reflection is soft anyway from its finest ripples.
    let d = 1.5 / vec2<f32>(textureDimensions(mirror_tex));
    let mirror = 0.25 * (
        textureSampleLevel(mirror_tex, mirror_sampler, uv + vec2(d.x, d.y * 0.4), 0.0)
        + textureSampleLevel(mirror_tex, mirror_sampler, uv - vec2(d.x, d.y * 0.4), 0.0)
        + textureSampleLevel(mirror_tex, mirror_sampler, uv + vec2(-d.x * 0.4, d.y), 0.0)
        + textureSampleLevel(mirror_tex, mirror_sampler, uv + vec2(d.x * 0.4, -d.y), 0.0));

    // Foam is white lit like the water's own diffuse: its light is the veil's over its albedo.
    let white = veil / max(pbr_input.material.base_color.rgb, vec3(1e-3));
    let blood = pond_blood(p);
    let body = under_water(in.position, in.world_position.xyz, -v, n, veil, white, blood);
    // The mirror camera clears to transparent black and blends onto it, so its color is already
    // weighted by its alpha: partly covered texels (an edge, a thin cloud) take the sky behind
    // in proportion, where mixing by alpha again would darken them. What the surface reflects,
    // it does not transmit.
    let foam = splash_foam(p) * calm * 0.45 * white.g;
    out.color = vec4(
        body * (1.0 - fresnel) + sky * (1.0 - mirror.a) + mirror.rgb * fresnel + vec3(foam),
        with_sky.a
    );

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
