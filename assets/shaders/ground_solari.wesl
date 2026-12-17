// The ground under `--solari` (`src/solari.rs`): ground.wesl's surface, written to the G-buffer
// for Solari's ray-traced lighting in place of being lit here. Only the deferred prepass runs it.
//
// The ground: Bevy's standard material (vertex tints over a detail photo, `render::ground_colors`)
// with cushion moss drawn where the vertex alpha says, on the terraces round the pond and the dry
// garden where no grass grows (`grass::Meadow::ground`).
//
// The moss texture is ambientCG's Moss002 scaled to the albedo of sugigoke in sun, linear
// (0.07, 0.11, 0.025) (`tools/ground_detail.py`), so it replaces the tinted ground color as it is.
// Its normal map gives the cushions their relief in place of the ground photo's pebbles. A slow
// noise makes lighter, yellower patches where a lawn of moss is drier, as real ones have.
//
// The detail photo is laid on from above, which smeared it into streaks down the steep banks,
// so steep ground blends in the photo projected from the side as well. Bare soil, picked out by
// its vertex tint, carries pebbles in drifts and crumbs of earth up close.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    pbr_bindings,
};
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var moss_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var moss_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var moss_normal_tex: texture_2d<f32>;
// The koi pond: x its water level (m), y how deep (m) ground under it is still taken as its floor.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> pond: vec4<f32>;
// World x0, z0, x1, z1 of a box around the pond's rim.
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> pond_box: vec4<f32>;

// Daylight's diffuse attenuation going down through the pond (1/m, red, green, blue); the same
// as `KD` in koi.wesl, which says where it comes from.
const KD: vec3<f32> = vec3(1.24, 0.84, 1.04);
const IOR: f32 = 1.33;

// The daylight left on the pond's floor `depth` meters down, after the sun's refracted path.
fn under_light(depth: f32) -> vec3<f32> {
    // The prepass has no light bindings: take the sun at 25 degrees, the afternoon's height.
    let up = 0.42;
    let cos_w = sqrt(1.0 - (1.0 - up * up) / (IOR * IOR));
    return exp(-KD * depth / cos_w);
}

// UV_1 is world xz over the ground's 3 m tile (`render::GROUND_TILE`): the moss repeats every
// meter, and a second sampling, rotated and at another scale, hides the repeat.
const TILE_RATIO: f32 = 3.0;
const ROTATE: mat2x2<f32> = mat2x2<f32>(0.8, -0.6, 0.6, 0.8);

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

// Value noise in [0, 1].
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// An integer hash of a lattice point, for the pebbles: a hash of fract or sin loses precision at
// world coordinates hundreds of cells out.
fn ihash(p: vec3<f32>) -> vec3<f32> {
    let q = bitcast<vec3<u32>>(vec3<i32>(floor(p)));
    var h = q * vec3(1664525u, 1013904223u, 2654435769u) + vec3(374761393u, 668265263u, 2246822519u);
    h = (h ^ (h.yzx >> vec3(16u))) * 2246822519u;
    h = (h ^ (h.zxy >> vec3(13u))) * 3266489917u;
    h = h ^ (h >> vec3(16u));
    return vec3<f32>(h) / 4294967295.0;
}

// The detail photo projected along each world axis and blended by the normal: on the steep
// banks the top-down projection smeared it into streaks down the slope.
fn detail_triplanar(w: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var k = pow(abs(n), vec3(4.0));
    k /= k.x + k.y + k.z;
    let s = 1.0 / TILE_RATIO;
    let tex = pbr_bindings::base_color_texture;
    let smp = pbr_bindings::base_color_sampler;
    return textureSample(tex, smp, w.zy * s).rgb * k.x
        + textureSample(tex, smp, w.xz * s).rgb * k.y
        + textureSample(tex, smp, w.xy * s).rgb * k.z;
}

// Bare soil on the banks: pebbles 1.5 to 3.5 cm across set in it, in drifts of a tenth to
// nearly all the cells of a 4 cm lattice, each a low dome of its own gray or brown, from a
// little darker than the earth to a third paler, with a faint shadow of the soil it sits in
// round it.
const PEBBLE: f32 = 0.04;

struct Pebble {
    // The albedo factor: 1 off the pebbles, below 1 in the ring round one.
    albedo: vec3<f32>,
    // The dome's height, 0 to 1, and the gradient of its height in meters per meter, from the
    // dome's closed form rather than more lookups.
    height: f32,
    slope: vec3<f32>,
}

fn pebbles(w: vec3<f32>) -> Pebble {
    // A warp of a fifth of a cell makes the outlines irregular instead of round.
    let q = w / PEBBLE + 0.2 * vec3(noise(w.xz * 90.0) - 0.5, 0.0, noise(w.zy * 90.0 + 7.0) - 0.5);
    let c = floor(q);
    var best = 9.0;
    var pick = vec3(0.0);
    var at = vec3(0.0);
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let cell = c + vec3(f32(x), f32(y), f32(z));
                let p = cell + 0.25 + 0.5 * ihash(cell);
                let d = distance(q, p);
                if d < best {
                    best = d;
                    pick = ihash(cell + vec3(17.0, 5.0, 11.0));
                    at = p;
                }
            }
        }
    }
    let radius = 0.2 + 0.25 * pick.x;
    // Gravel lies in drifts: a slow noise sets how many cells hold a stone, from a tenth to
    // nearly all.
    let drift = noise(w.xz * 2.3 + w.y * 1.7);
    let has = step(pick.y, 0.1 + 0.85 * smoothstep(0.2, 0.8, drift));
    let on = has * (1.0 - smoothstep(radius * 0.8, radius, best));
    let ring = has * (1.0 - smoothstep(radius, radius * 1.35, best)) * (1.0 - on);
    let u = best / radius;
    let dome = sqrt(max(0.0, 1.0 - u * u));
    // Each stone is a sphere cap standing 0.6 of its radius proud of the soil: its height in
    // cells is 0.6 r dome, whose gradient is -0.6 (q - p) / (r dome). It runs to the rim, where
    // the stone meets the soil at its steepest, held finite there.
    let slope = has * step(u, 1.0) * -0.6 * (q - at) / (radius * max(dome, 0.2));
    // Each stone's color: a gray to a warm brown, 0.85 to 1.3 times the earth's brightness.
    let shade = 0.85 + 0.45 * pick.z;
    let hue = mix(vec3(1.0, 1.0, 1.0), vec3(1.08, 0.97, 0.85), fract(pick.z * 7.3));
    var out: Pebble;
    out.albedo = mix(vec3(1.0 - 0.2 * ring), shade * hue, on);
    out.height = on * dome;
    out.slope = slope;
    return out;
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

    // Steep ground takes the detail photo from the side as well.
    let geo_n = normalize(in.world_normal);
    let steep = 1.0 - smoothstep(0.7, 0.9, geo_n.y);
    let w3 = in.world_position.xyz;
    if steep > 0.0 {
        let side = in.color.rgb * pbr_bindings::material.base_color.rgb * detail_triplanar(w3, geo_n);
        pbr_input.material.base_color = vec4(mix(pbr_input.material.base_color.rgb, side, steep), 1.0);
        // The photo's normal map smears the same way; on the steepest ground, the surface's own.
        pbr_input.N = normalize(mix(pbr_input.N, geo_n, steep));
    }

    // Bare soil, found by its tint: (R - G) / (R + G) of the vertex color is about 0.11 for the
    // banks' earth, 0.05 for the riverbed's cobbles and below zero for grass.
    let tint = in.color.rgb;
    let soil = smoothstep(0.075, 0.1, (tint.r - tint.g) / (tint.r + tint.g + 1e-4));
    let fine = 1.0 - smoothstep(0.15, 0.5, length(fwidth(w3)) / PEBBLE);
    if soil * fine > 0.0 {
        let pb = pebbles(w3);
        // Pebbles are grayer than the earth they sit in.
        let base = pbr_input.material.base_color.rgb;
        let gray = vec3(dot(base, vec3(0.2126, 0.7152, 0.0722)));
        let stone = select(base, mix(base, gray, 0.65), pb.height > 0.0) * pb.albedo;
        let crumbs = 0.85 + 0.3 * noise(w3.xz * 260.0 + w3.y * 90.0);
        pbr_input.material.base_color = vec4(mix(base, stone * crumbs, fine * soil), 1.0);
        // The domes' slope along the surface tilts the normal.
        let along = pb.slope - geo_n * dot(pb.slope, geo_n);
        pbr_input.N = normalize(pbr_input.N - along * fine * soil);
    }

    let m = clamp(in.color.a, 0.0, 1.0);
    if m > 0.001 {
        let uv = in.uv_b * TILE_RATIO;
        let uv2 = ROTATE * uv * 0.61 + 0.31;
        let moss = mix(textureSample(moss_tex, moss_sampler, uv).rgb,
                       textureSample(moss_tex, moss_sampler, uv2).rgb, 0.35);
        let w = in.world_position.xz;
        let patch_ = noise(w * 1.1) * 0.65 + noise(w * 3.7) * 0.35;
        let dry = smoothstep(0.45, 0.85, patch_);
        let tinted = moss * mix(vec3(0.8), vec3(1.35, 1.3, 1.1), dry);
        pbr_input.material.base_color = vec4(
            mix(pbr_input.material.base_color.rgb, tinted, m),
            1.0
        );
        // The ground's UVs are world xz, so the normal map's tangent frame is the world x and z
        // axes laid onto the surface (OpenGL maps: green is +v, which is +z).
        let n = normalize(in.world_normal);
        let t = normalize(vec3(1.0, 0.0, 0.0) - n * n.x);
        let b = normalize(vec3(0.0, 0.0, 1.0) - n * n.z);
        let ts = mix(textureSample(moss_normal_tex, moss_sampler, uv).rgb,
                     textureSample(moss_normal_tex, moss_sampler, uv2).rgb, 0.35) * 2.0 - 1.0;
        let moss_n = normalize(t * ts.x + b * ts.y + n * ts.z);
        pbr_input.N = normalize(mix(pbr_input.N, moss_n, m));
    } else {
        pbr_input.material.base_color.a = 1.0;
    }

    // Under the koi pond the light came down through the water; Solari lights this albedo, so
    // the water's absorption goes into it.
    let depth = pond.x - w3.y;
    if depth > 0.0 && depth < pond.y
        && all(w3.xz > pond_box.xy) && all(w3.xz < pond_box.zw) {
        let c = pbr_input.material.base_color;
        pbr_input.material.base_color = vec4(c.rgb * under_light(depth), c.a);
    }
    return deferred_output(in, pbr_input);
}
