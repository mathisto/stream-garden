// River surface: Bevy's standard PBR with the simulation layered on top.
//
// The mesh already carries the simulated height and normals: the standing waves, the bulge in
// front of a boulder, the drop over a step. This pass adds what the grid is too coarse to hold:
//   * ripples carried along by the simulated velocity. Two copies of the ripple map drift with
//     the flow half a cycle apart; each fades out and restarts before it stretches far (Vlachos,
//     "Water Flow in Portal 2", 2010). The restart time is staggered from place to place, so the
//     whole river does not pulse in step, and the blend keeps the ripple contrast steady.
//   * how choppy it is: still pools keep a share of the ripples, fast water gets all of them.
//   * foam from the simulation, drawn as a lace that fills in to solid white where foam is thick.
//   * whitewater where the surface pours down a steep drop, over a rock or a dam. The solver
//     draws such a drop as a step of 20 to 40 cm between neighboring cells, which read as a
//     shard of glass; real water there is churned white. The lace, sampled flat, streaks down
//     the face.
//   * roughness that rises where the ripple map is too fine for the pixel, so distant water
//     takes on a sheen instead of shimmering.
// Dry cells are cut away, so the surface ends at the shoreline instead of draping over rocks.
//
// Blood (2026-12-17): the solver's blood fraction tints the water by Beer-Lambert over the
// light's path down to the bed and back up, with hemoglobin's spectrum per channel, and adds the
// light the red cells scatter back, so deep water reads dark red, riffles redden less and foam
// reads pink. Water with no blood takes none of this path.
//
// Two more layers (2026-12-16):
//   * reflections of what stands by the river. The river has no mirror camera (the pond's
//     `reflect.rs` serves a flat sheet; the river is not flat), and Bevy's screen-space
//     reflections run only on deferred pixels, which a transmissive surface never is. So the
//     reflected ray is marched here through the depth prepass, as the pond marches its refracted
//     one: steps growing from 4 cm to a few meters, then bisected onto the first surface it
//     passes behind. The frame as it stood before the water drew (the transmission copy) gives
//     the color there. Where the ray leaves the screen or finds nothing, the sky's reflection
//     stays; the two blend across the frame's edges.
//   * raindrop rings in spring rain: each cell of a jittered grid takes a drop now and then, and
//     its ring runs out at about 0.25 m/s and dies within a second, carried down with the flow.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    mesh_view_bindings::{globals, view},
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    view_transformations::{depth_ndc_to_view_z, ndc_to_uv},
};
@if(!PREPASS_PIPELINE && DEPTH_PREPASS) import bevy_pbr::prepass::utils::prepass_depth;
@if(!PREPASS_PIPELINE && VIEW_TRANSMISSION_TEXTURE) import bevy_pbr::render::mesh_view_bindings::{view_transmission_texture, view_transmission_sampler};

struct WaterParams {
    // x: ripple tiles per meter, y: ripple strength, z: seconds per flow cycle, w: foam gain
    detail: vec4<f32>,
    // x: grid length (m), y: grid width (m), z: clear-water transmission, w: calm-water ripple share
    extent: vec4<f32>,
    // x: whitewater on steep drops (0 off, 1 full); y: rain (0 dry, 1 a soaking rain);
    // z: reflections of the banks (0 off, 1 on)
    white: vec4<f32>,
}

// rg: u, w velocity (m/s); b: foam; a: depth (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var flow_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var flow_sampler: sampler;
// rg: ripple slope packed to 0..1; b: foam lace; a: slow noise
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var detail_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var detail_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> water: WaterParams;
// r: the blood fraction times BLOOD_SCALE
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var blood_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var blood_sampler: sampler;

// Texels across one tile of the ripple map; must match render.rs.
const DETAIL_TEXELS: f32 = 512.0;
// Where the depth, blended between cells, falls below this (m), the surface is cut away. The
// solver reports 0 for films too thin to draw (FILM in swe.wgsl), so this traces the shoreline.
const DRY: f32 = 0.006;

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

// How far (cm) the light that lights foam travels through the water around the bubbles.
const FOAM_PATH: f32 = 1.0;

// ---- Rain ---------------------------------------------------------------------------------

// The jittered grid the drops fall on (m), and how long each cell waits between drops (s).
const DROP_CELL: f32 = 0.16;
const DROP_PERIOD: f32 = 1.1;
// A ring's speed (m/s), its wavelength (m), and how fast it dies (1/s).
const RING_SPEED: f32 = 0.24;
const RING_K: f32 = 6.2832 / 0.022;
const RING_DECAY: f32 = 3.2;

fn hash3(p: vec3<f32>) -> vec3<f32> {
    let q = bitcast<vec3<u32>>(vec3<i32>(floor(p)));
    var h = q * vec3(1664525u, 1013904223u, 2654435769u) + vec3(374761393u, 668265263u, 2246822519u);
    h = (h ^ (h.yzx >> vec3(16u))) * 2246822519u;
    h = (h ^ (h.zxy >> vec3(13u))) * 3266489917u;
    h = h ^ (h >> vec3(16u));
    return vec3<f32>(h) / 4294967295.0;
}

// The slope the raindrop rings give the surface at p, carried by the flow `vel`. Two offset
// grids so the drops never line up.
fn rain_slope(p: vec2<f32>, vel: vec2<f32>, rain: f32) -> vec2<f32> {
    var g = vec2(0.0);
    for (var layer = 0; layer < 2; layer++) {
        let shift = vec2(0.5, 0.31) * f32(layer);
        let q = p / DROP_CELL + shift;
        let c = floor(q);
        for (var j = -1; j <= 1; j++) {
            for (var i = -1; i <= 1; i++) {
                let cell = c + vec2(f32(i), f32(j));
                let h = hash3(vec3(cell, 7.0 + f32(layer)));
                let t = globals.time / DROP_PERIOD + h.z;
                // Each round, a cell drops with a chance that grows with the rain, at its own spot.
                let round = floor(t);
                let k = hash3(vec3(cell + 31.7 * round, 3.0 + f32(layer)));
                if k.x > rain { continue; }
                let age = fract(t) * DROP_PERIOD;
                let at = (cell + 0.15 + 0.7 * k.yz - shift) * DROP_CELL + vel * age;
                let d = p - at;
                let r = length(d);
                let front = RING_SPEED * age;
                let off = (r - front) / 0.012;
                if abs(off) > 3.0 || r < 1e-4 { continue; }
                let amp = exp(-RING_DECAY * age) * sqrt(0.02 / (r + 0.02)) * smoothstep(0.0, 0.05, age);
                g += d / r * (amp * cos(RING_K * (r - front)) * exp(-off * off));
            }
        }
    }
    return g * 0.35;
}

// ---- Reflections --------------------------------------------------------------------------

// The march: steps from 4 cm growing by 18% each, out to about 40 m, then a bisection.
const SSR_STEPS: i32 = 30;
const SSR_FIRST: f32 = 0.04;
const SSR_GROWTH: f32 = 1.18;
const SSR_BISECT: i32 = 5;
// The most the ripples tilt the reflected ray's normal (the sine of the angle; the ray turns
// twice as far), and the spread between neighboring pixels' rays (radians, about) past which the
// reflection starts to fade.
const RAY_TILT: f32 = 0.06;
const RAY_SPREAD: f32 = 0.08;

struct Reflection {
    color: vec3<f32>,
    // How much of the reflection the frame holds: 0 where the ray left it or found only sky.
    weight: f32,
}

// How far the scene at ray point `q` lies in front of it along the view (m; positive once the
// ray has passed behind something), and where on the screen q falls.
struct Look {
    uv: vec2<f32>,
    gap: f32,
    inside: bool,
}

// Under DLSS the main pass fills only the top-left `main_pass_viewport.zw` of the full-size
// textures (Bevy's `MainPassResolutionOverride`): a screen position maps to a texel through that
// size, and a texture coordinate is that fraction of the full size. Without DLSS the two are equal.
fn to_texture_uv(uv: vec2<f32>) -> vec2<f32> {
    return uv * view.main_pass_viewport.zw / view.viewport.zw;
}

fn look_at(q: vec3<f32>) -> Look {
    var out: Look;
    out.gap = -1.0;
    out.inside = false;
@if(!PREPASS_PIPELINE && DEPTH_PREPASS) {
    let clip = view.clip_from_world * vec4(q, 1.0);
    if clip.w <= 0.0 { return out; }
    out.uv = ndc_to_uv(clip.xy / clip.w);
    out.inside = all(out.uv > vec2(0.001)) && all(out.uv < vec2(0.999));
    if !out.inside { return out; }
    let px = vec2<f32>(vec2<i32>(out.uv * view.main_pass_viewport.zw));
    let d = prepass_depth(vec4(px, 0.0, 0.0), 0u);
    // Depth 0 is the far plane: only sky there.
    if d <= 0.0 { return out; }
    out.gap = clip.w + depth_ndc_to_view_z(d);
}
    return out;
}

fn reflection(p: vec3<f32>, r: vec3<f32>) -> Reflection {
    var out: Reflection;
    out.color = vec3(0.0);
    out.weight = 0.0;
@if(!PREPASS_PIPELINE && DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE) {
    var prev = 0.0;
    var s = SSR_FIRST;
    var step = SSR_FIRST;
    for (var i = 0; i < SSR_STEPS; i++) {
        let lk = look_at(p + r * s);
        if !lk.inside { break; }
        // A hit is the ray just behind a surface, within about a step of it; farther behind,
        // it has passed under a thin thing (a branch, the bridge's rail) that hides what lies
        // beyond, which the frame does not hold.
        let thick = max(step * 1.5, 0.15);
        if lk.gap > 0.0 && lk.gap < thick {
            var lo = prev;
            var hi = s;
            var best = lk;
            for (var k = 0; k < SSR_BISECT; k++) {
                let mid = 0.5 * (lo + hi);
                let m = look_at(p + r * mid);
                if m.inside && m.gap > 0.0 && m.gap < thick {
                    hi = mid;
                    best = m;
                } else {
                    lo = mid;
                }
            }
            // Fade toward the frame's edges, where the next pixel out would hold the answer.
            let e = min(best.uv, 1.0 - best.uv);
            let edge = smoothstep(0.0, 0.08, min(e.x, e.y));
            out.color = textureSampleLevel(view_transmission_texture, view_transmission_sampler, to_texture_uv(best.uv), 0.0).rgb;
            out.weight = edge;
            return out;
        }
        prev = s;
        step *= SSR_GROWTH;
        s += step;
    }
}
    return out;
}

fn detail_at(p: vec2<f32>) -> vec4<f32> {
    let s = textureSample(detail_tex, detail_sampler, p);
    return vec4(s.rg * 2.0 - 1.0, s.b, s.a);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    let world = in.world_position.xz;
    let flow = textureSample(flow_tex, flow_sampler, world / water.extent.xy);
    let blood = textureSample(blood_tex, blood_sampler, world / water.extent.xy).r / BLOOD_SCALE;
    if flow.a < DRY {
        discard;
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let vel = flow.xy;
    let speed = length(vel);

    let tiling = water.detail.x;
    let period = water.detail.z;
    let p = world * tiling;
    // Stagger the cycle with slow noise, about 15 m across, so restarts never line up.
    let stagger = textureSample(detail_tex, detail_sampler, world * 0.067).a;
    let t = globals.time / period + stagger * 2.0;
    let ph0 = fract(t);
    let ph1 = fract(t + 0.5);
    // Weight of the second copy: it carries the look while the first restarts, and the reverse.
    let blend = abs(1.0 - 2.0 * ph0);
    let drift = vel * tiling * period;
    let a0 = detail_at(p - drift * ph0);
    let a1 = detail_at(p - drift * ph1 + vec2(0.37, 0.61));
    let b0 = detail_at(p * 2.3 - drift * 2.3 * ph0 + vec2(0.13, 0.71));
    let b1 = detail_at(p * 2.3 - drift * 2.3 * ph1 + vec2(0.53, 0.29));
    // Two independent layers mixed 50/50 lose contrast; divide that back out.
    let keep = inverseSqrt(blend * blend + (1.0 - blend) * (1.0 - blend));
    let slope = (mix(a0.xy, a1.xy, blend) + 0.6 * mix(b0.xy, b1.xy, blend)) * keep;
    let lace = mix(a0.z, a1.z, blend) * 0.65 + mix(b0.z, b1.z, blend) * 0.35;

    // How steep the simulated surface is: the sine of its slope, from the mesh normal (before the
    // ripples). Standing waves stay under about 0.3 (17 degrees); a drop over a rock is past 0.7.
    let tilt = length(pbr_input.N.xz);
    let falls = smoothstep(0.3, 0.7, tilt) * water.white.x;

    // Foam: faint, soft-edged lace where there is a little, filling in where there is a lot. A
    // hard threshold drew the lace as crisp white cracks. Steep drops count as thick foam.
    // Held under solid, so the lace still breaks the face into streaks.
    let cover = clamp(max(flow.z * water.detail.w, 0.8 * falls), 0.0, 1.2);
    let foam = smoothstep(0.85 - cover, 1.45 - cover, lace + 0.3 * cover) * smoothstep(0.0, 0.6, cover);

    // Still pools keep a share of the ripples; fast water is fully choppy.
    let chop = mix(water.extent.w, 1.0, smoothstep(0.05, 1.2, speed));
    // Churned water is bumpier than a ripple: a smooth face reflected the sky like white plastic.
    let amp = water.detail.y * chop * (1.0 + 0.6 * foam + 1.5 * falls);
    let n = pbr_input.N;
    // Raindrop rings, carried with the current; still water shows them best, so they do not
    // scale with the chop.
    let rain = water.white.y;
    var drops = vec2(0.0);
    if rain > 0.0 {
        drops = rain_slope(world, vel, rain) * (1.0 - 0.7 * foam);
    }
    pbr_input.N = normalize(n + vec3(-slope.x, 0.0, -slope.y) * amp + vec3(-drops.x, 0.0, -drops.y));

    // Ripples finer than a pixel average out in the mip chain; turn what they would have
    // scattered into roughness.
    let texels = length(fwidth(p)) * DETAIL_TEXELS;
    let lost = clamp(log2(max(texels, 1.0)) / 6.0, 0.0, 1.0);
    let rough = pbr_input.material.perceptual_roughness + lost * 0.35 * amp;

    let foam_color = vec4(0.86, 0.9, 0.9, 1.0);
    pbr_input.material.base_color = mix(pbr_input.material.base_color, foam_color, foam);
    pbr_input.material.perceptual_roughness = mix(min(rough, 0.6), mix(0.6, 0.85, falls), foam);
    pbr_input.material.specular_transmission = water.extent.z * (1.0 - foam);
    // The refraction reads the screen behind the water at a point moved by the thickness. Near
    // the frame's edge that point falls off screen and the last row repeats as vertical streaks,
    // so the offset fades out toward the edges. Looking down into water pushes the point toward
    // the bottom of the screen, so the fade reaches furthest there: 30% of the height, against
    // 12% on the other sides (a 12% fade left the bottom streaked).
    let screen = in.position.xy / view.main_pass_viewport.zw;
    let sides = min(min(screen.x, 1.0 - screen.x), screen.y);
    pbr_input.material.thickness *= smoothstep(0.0, 0.12, sides) * smoothstep(0.0, 0.3, 1.0 - screen.y);

@if(!PREPASS_PIPELINE) {
    if blood > 1e-7 {
        // The light seen through the water crosses it twice: down to the bed with the light, at
        // about 30 degrees from the vertical once refracted, and back up along the view, bent
        // toward the vertical by Snell's law.
        let depth_cm = flow.a * 100.0;
        let eye = normalize(view.world_position.xyz - in.world_position.xyz);
        let cos_i = clamp(dot(normalize(in.world_normal), eye), 0.05, 1.0);
        let sin_t = sqrt(1.0 - cos_i * cos_i) / 1.33;
        let cos_t = sqrt(1.0 - sin_t * sin_t);
        let o = blood_optics(blood, depth_cm * (1.0 / cos_t + 1.15), FOAM_PATH, depth_cm);
        // Bevy draws the water as diffuse base * (1 - st) plus transmitted st * base * the scene
        // behind * attenuation^(thickness / distance). Set base so the diffuse is the water's own,
        // dimmed by the blood, plus the cells' scattered light (through foam, the bubbles' light
        // takes the short path), and the attenuation so the transmitted light is what it was
        // times the blood's transmittance.
        let st = pbr_input.material.specular_transmission;
        let base0 = pbr_input.material.base_color.rgb;
        let body = mix(o.t, o.t_short, foam);
        let diffuse = base0 * (1.0 - st) * body + o.r * (1.0 - foam);
        let base = diffuse / max(1.0 - st, 1e-3);
        let thick = max(pbr_input.material.thickness, 1e-4);
        var clear = vec3(1.0);
        if pbr_input.material.attenuation_distance > 0.0 {
            clear = pow(pbr_input.material.attenuation_color.rgb, vec3(thick / pbr_input.material.attenuation_distance));
        }
        pbr_input.material.attenuation_color = vec4(base0 * clear * o.t / max(base, vec3(1e-5)), 1.0);
        pbr_input.material.attenuation_distance = thick;
        pbr_input.material.thickness = thick;
        pbr_input.material.base_color = vec4(base, pbr_input.material.base_color.a);
    }
}

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    out.color = apply_pbr_lighting(pbr_input);
    // What stands by the river, reflected where the frame holds it, in place of the sky's
    // reflection there. Foam and rough water scatter it.
    let gloss = (1.0 - smoothstep(0.25, 0.55, pbr_input.material.perceptual_roughness)) * water.white.z;
    // The reflected ray, worked out before the branch, where the derivatives below are defined.
    let to_eye = view.world_position.xyz - in.world_position.xyz;
    let v = normalize(to_eye);
    // The ripples tilt the ray only partway, less with distance: at full tilt the ray flips
    // between a bank and the sky from one pixel to the next, and a distant reflection sparkles
    // with noise instead of wavering.
    let n0 = normalize(in.world_normal);
    let calm = mix(0.7, 0.92, smoothstep(3.0, 12.0, length(to_eye)));
    var n_ray = normalize(mix(pbr_input.N, n0, calm));
    // Where the ripples are strongest (fast water, foam, a drop) even that share tipped the ray
    // far enough to land on the bridge at one pixel and the sky at the next, and the lanterns'
    // light on the bridge sparkled on the water at night. The tilt the ray takes is capped, so
    // strong ripples waver the reflection as far as gentle ones do and no farther.
    let side = n_ray - n0 * dot(n_ray, n0);
    let lean = length(side);
    if lean > RAY_TILT {
        n_ray = normalize(n0 * sqrt(1.0 - RAY_TILT * RAY_TILT) + side * (RAY_TILT / lean));
    }
    var r = reflect(-v, n_ray);
    // A ripple can tip the ray under the surface; skim it along the surface instead.
    r = normalize(vec3(r.x, max(r.y, 0.01), r.z));
    // Where neighboring pixels' rays still part by more than a few degrees, their hits do not
    // agree and the reflection is noise; it fades to the sky's there, as a ruffled patch of water
    // loses its image.
    let spread = length(fwidth(r));
    let agree = 1.0 - smoothstep(RAY_SPREAD, 2.5 * RAY_SPREAD, spread);
    if gloss * agree > 0.0 {
        let refl = reflection(in.world_position.xyz, r);
        let w = refl.weight * gloss * agree;
        if w > 0.0 {
            // Lit again without the environment's specular (Bevy scales only that by the specular
            // occlusion): the light through the water and the glints of the sun, the moon and the
            // lanterns stay, and the reflection takes the sky's place. The first passes dropped
            // all specular, which put out the lanterns' sparkle on the river at night.
            var nosky = pbr_input;
            nosky.specular_occlusion = 0.0;
            let body = apply_pbr_lighting(nosky).rgb;
            // Schlick's Fresnel at the material's F0, 0.16 reflectance^2 (0.04 for 0.5).
            let f0 = 0.16 * pbr_input.material.reflectance.g * pbr_input.material.reflectance.g;
            let cos_t = clamp(dot(pbr_input.N, v), 0.0, 1.0);
            let fresnel = f0 + (1.0 - f0) * pow(1.0 - cos_t, 5.0);
            let mirrored = body + refl.color * fresnel;
            out.color = vec4(mix(out.color.rgb, mirrored, w), out.color.a);
        }
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
}
    return out;
}
