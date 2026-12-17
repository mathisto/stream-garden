// Fair-weather cumulus (`src/clouds.rs`), marched as a volume. The disc only gives each pixel of
// the sky a line of sight: from the camera (the real sky's origin, carried by the wind in
// `sky.zw`) we march that line through the slab of cloud from BASE to TOP m.
//
// Shape (Schneider, "The real-time volumetric cloudscapes of Horizon Zero Dawn", SIGGRAPH 2015):
// a weather map says where cloud stands (r) and how tall (g); a height profile gives cumulus their
// flat bases and rounded tops; a 3D Perlin-Worley texture carves the body into billows and a finer
// Worley texture erodes the rims, wispy low down and billowed higher up.
// Light (Hillaire, "Physically based sky, atmosphere and cloud rendering in Frostbite", 2016):
// at each step a short march toward the sun measures the cloud the sunlight crossed; scattering
// follows a two-lobed Henyey-Greenstein phase (the bright silver lining toward the sun, a little
// back-scatter away from it) summed over a few octaves of ever weaker extinction and phase
// (Wrenninge's approximation of multiple scattering, so thick cloud stays white inside); each
// step's light is integrated exactly over the step, so it conserves energy at any step size.
// The sun is the garden's sun as the atmosphere's transmittance colors it at cloud height, so the
// clouds redden at dusk on their own. The haze along the line of sight fades them into the sky.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, lights},
};
@if(ATMOSPHERE) import bevy_pbr::render::{
    mesh_view_bindings::atmosphere,
    pbr_lighting::sample_transmittance_lut,
};

// x: share of the sky covered, y: stand-in scale, z, w: wind offset (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var weather_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var weather_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var shape_tex: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var shape_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var detail_tex: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var detail_sampler: sampler;

const PI: f32 = 3.14159265;
// The slab (m above the garden), as in `clouds.rs`.
const BASE: f32 = 1500.0;
const TOP: f32 = 2700.0;
// Meters across one tile of each texture. The weather map's 16 cells make cumulus about 1.3 km
// apart; the shape volume's billows are some 190 to 375 m, the detail's 15 to 55 m.
const WEATHER_TILE: f32 = 20000.0;
const SHAPE_TILE: f32 = 1500.0;
const DETAIL_TILE: f32 = 220.0;
// Extinction (per m) at density 1. Cumulus measure 0.02 to 0.1 per m.
const SIGMA: f32 = 0.06;
// Light a thick cloud sends back beyond the four octaves summed in `scattering`: a deep cumulus
// reflects some 80% of the sunlight, as bright as white paper, where the finite sum alone left it
// a sixth as bright and gray.
const SUN_GAIN: f32 = 2.2;
// Steps along the line of sight, more near the horizon where the path through the slab is long,
// and the longest stretch marched (m): beyond 14 km the haze has taken nine-tenths of a cloud.
const STEPS_UP: f32 = 40.0;
const STEPS_LOW: f32 = 96.0;
const MAX_MARCH: f32 = 14000.0;
// Haze extinction (per km) on the slant path up to the clouds: the valley's spring haze, thinning
// with height.
const HAZE_PER_KM: f32 = 0.16;

fn remap(v: f32, lo: f32, hi: f32, to_lo: f32, to_hi: f32) -> f32 {
    return to_lo + (v - lo) / max(hi - lo, 1e-4) * (to_hi - to_lo);
}

// Cloud density at p (m of the real sky; y up from the garden). `detail` adds the erosion, which
// the march toward the sun can do without.
fn density(p: vec3<f32>, detail: bool) -> f32 {
    let h = (p.y - BASE) / (TOP - BASE);
    if h <= 0.0 || h >= 1.0 {
        return 0.0;
    }
    let w = textureSampleLevel(weather_tex, weather_sampler, p.xz / WEATHER_TILE, 0.0);
    // The share covered moves the threshold on the weather map.
    let cover = smoothstep(1.0 - sky.x * 1.35, 1.0 - sky.x * 1.35 + 0.25, w.r);
    if cover <= 0.0 {
        return 0.0;
    }
    // Flat base, rounded top, each cloud as tall as the map says.
    let top = mix(0.4, 1.0, w.g);
    let profile = smoothstep(0.0, 0.03, h) * (1.0 - smoothstep(top * 0.5, top, h));
    if profile <= 0.0 {
        return 0.0;
    }
    let s = textureSampleLevel(shape_tex, shape_sampler, p / SHAPE_TILE, 0.0);
    let low = s.g * 0.625 + s.b * 0.25 + s.a * 0.125;
    var d = remap(s.r, low - 1.0, 1.0, 0.0, 1.0) * profile;
    // Coverage carves from the edges in: thin cover leaves only the cores. Low in the cloud the
    // carving is weaker, so a cumulus sits on a broad, flat base; higher up it is stronger, so the
    // cloud narrows into domes instead of rising in walls.
    let rise = smoothstep(0.05, top, h);
    let carve = (1.0 - cover) * mix(0.6, 1.0, smoothstep(0.0, 0.25, h)) + 0.5 * rise * rise;
    d = clamp(remap(d, carve, 1.0, 0.0, 1.0), 0.0, 1.0) * cover;
    if !detail || d <= 0.0 {
        return d;
    }
    let e = textureSampleLevel(detail_tex, detail_sampler, p / DETAIL_TILE, 0.0);
    let fine = e.r * 0.625 + e.g * 0.25 + e.b * 0.125;
    // Wisps at the base, billows above it.
    let erode = mix(fine, 1.0 - fine, clamp(h * 6.0, 0.0, 1.0)) * 0.5;
    return clamp(remap(d, erode, 1.0, 0.0, 1.0), 0.0, 1.0);
}

fn hg(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(1.0 + g2 - 2.0 * g * cos_t, 1.5));
}

// The optical depth of cloud between p and the sun, sampled at growing steps.
fn depth_to_sun(p: vec3<f32>, l: vec3<f32>) -> f32 {
    var od = 0.0;
    var t = 0.0;
    var step = 40.0;
    for (var i = 0; i < 6; i++) {
        t += step * 0.5;
        od += density(p + l * t, false) * step;
        t += step * 0.5;
        step *= 1.8;
    }
    return od * SIGMA;
}

// Light scattered toward the eye at a point with optical depth `od` toward the sun: four octaves
// of Wrenninge's multiple scattering, each with a third of the extinction, 60% of the light and
// a broader two-lobed phase than the last.
fn scattering(od: f32, cos_t: f32) -> f32 {
    var a = 1.0;
    var b = 1.0;
    var c = 1.0;
    var sum = 0.0;
    for (var k = 0; k < 4; k++) {
        let phase = mix(hg(cos_t, -0.2 * c), hg(cos_t, 0.8 * c), 0.7);
        sum += a * exp(-od * b) * phase;
        a *= 0.6;
        b *= 0.35;
        c *= 0.5;
    }
    return sum * SUN_GAIN;
}

// A different number for each pixel in a fine, even pattern: the march starts a fraction of a
// step in, so the steps' banding becomes a grain too fine to see.
fn interleaved_gradient(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let cam = view.world_position.xyz;
    let rd = normalize(in.world_position.xyz - cam);
    if rd.y <= 0.01 {
        discard;
    }
    let o = vec3(cam.x + sky.z, cam.y, cam.z + sky.w);
    let t0 = (BASE - o.y) / rd.y;
    let t1 = min((TOP - o.y) / rd.y, t0 + MAX_MARCH);
    let steps = i32(mix(STEPS_LOW, STEPS_UP, smoothstep(0.15, 0.6, rd.y)));
    let dt = (t1 - t0) / f32(steps);

    let light = lights.directional_lights[0];
    let l = light.direction_to_light;
    var sun = light.color.rgb * view.exposure;
    @if(ATMOSPHERE) {
        let p_as = (atmosphere.world_to_atmosphere * vec4(cam + vec3(0.0, 0.5 * (BASE + TOP), 0.0), 1.0)).xyz;
        let r = max(length(p_as), atmosphere.inner_radius + 1.0);
        sun *= sample_transmittance_lut(r, dot(l, normalize(p_as)));
    }
    // The sky's light, as the garden's lighting gives it to a white surface that faces the
    // horizon away from the sun (so the sun adds nothing): half sky, half ground.
    pbr_input.material.base_color = vec4(1.0);
    pbr_input.N = normalize(vec3(-l.x, 0.0, -l.z) + vec3(1e-4, 0.0, 0.0));
    let ambient = apply_pbr_lighting(pbr_input).rgb;

    let cos_t = dot(rd, l);
    var t = t0 + dt * interleaved_gradient(in.position.xy);
    var trans = 1.0;
    var light_in = vec3(0.0);
    var first = -1.0;
    for (var i = 0; i < steps; i++) {
        let p = o + rd * t;
        let d = density(p, true);
        if d > 0.003 {
            if first < 0.0 {
                first = t;
            }
            let h = clamp((p.y - BASE) / (TOP - BASE), 0.0, 1.0);
            let od = depth_to_sun(p, l);
            // Sky light is stronger on the tops than in the shaded bases.
            let s = sun * scattering(od, cos_t) + ambient * mix(0.45, 1.1, h);
            let step_trans = exp(-SIGMA * d * dt);
            light_in += trans * s * (1.0 - step_trans);
            trans *= step_trans;
            if trans < 0.02 {
                break;
            }
        }
        t += dt;
    }
    if first < 0.0 {
        discard;
    }
    // The haze between us and the cloud, to its true distance.
    let haze = exp(-HAZE_PER_KM * first / 1000.0);
    let alpha = (1.0 - trans) * haze;

    var out: FragmentOutput;
    out.color = vec4(light_in * haze, alpha);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
