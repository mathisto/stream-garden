// River rocks, wet where the river reaches them.
//
// The solver's surface texture holds the water level for every cell, and over a rock's dry top
// it holds the level of the water around the rock (swe.wgsl), so each fragment can compare its
// own height with the river's. The flow texture's depth says whether there is water there at all.
//
// Wet stone follows Lagarde's model ("Water drop 2b - Dynamic rain and its effects", 2013): water
// filling the pores of a porous surface darkens its albedo (to 0.45 here, a fairly porous stone),
// and the film over it makes it glossy. Below the line the rock also takes a faint green-brown
// biofilm. Above it, a band 4 to 12 cm high, uneven around the rock, stays wet from capillary
// rise and splash, glossiest at the water.
//
// Under the water the stone takes the caustics of the surface over it, and in rain the whole
// stone wets the same way (`water_light.wesl`).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
import package::shaders::water_light::{caustic_light, wetness};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var surface_tex: texture_2d<f32>;
// rg: u, w velocity (m/s); b: foam; a: depth (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var flow_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var flow_sampler: sampler;
// x: grid length (m), y: grid width (m), z: 1 to wet by the river, 2 by still water standing at
// height w (the koi pond's rim stones), 0 to stay dry
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> extent: vec4<f32>;
// x: moss on the upward faces, 0 to 1
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> moss: vec4<f32>;

// Cushion moss in sun, sRGB (72, 88, 36), and crustose lichen, sRGB (170, 175, 150), as linear.
const MOSS: vec3<f32> = vec3(0.065, 0.097, 0.018);
const LICHEN: vec3<f32> = vec3(0.40, 0.43, 0.30);

fn hash(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.x + r.y) * r.z);
}

// Value noise in [0, 1].
fn noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash(i), hash(i + vec3(1.0, 0.0, 0.0)), u.x),
                mix(hash(i + vec3(0.0, 1.0, 0.0)), hash(i + vec3(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(hash(i + vec3(0.0, 0.0, 1.0)), hash(i + vec3(1.0, 0.0, 1.0)), u.x),
                mix(hash(i + vec3(0.0, 1.0, 1.0)), hash(i + vec3(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

fn level_at(c: vec2<i32>, size: vec2<i32>) -> f32 {
    return textureLoad(surface_tex, clamp(c, vec2(0), size - vec2(1)), 0).r;
}

// The water level at a point, blended between the four nearest cell centers.
fn level(p: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(surface_tex));
    let g = p / extent.xy * vec2<f32>(size) - 0.5;
    let c = vec2<i32>(floor(g));
    let f = fract(g);
    return mix(
        mix(level_at(c, size), level_at(c + vec2(1, 0), size), f.x),
        mix(level_at(c + vec2(0, 1), size), level_at(c + vec2(1, 1), size), f.x),
        f.y,
    );
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let w = in.world_position.xyz;
    let foot = length(fwidth(w));
    var under = 0.0;
    // How deep under the water this point lies (m), for the caustics; 0 above it.
    var sunk = 0.0;
    let still = extent.z > 1.5;
    let inside = all(w.xz >= vec2(0.0)) && all(w.xz <= extent.xy) && extent.z > 0.5;
    if inside || still {
        var gate = 1.0;
        var below = extent.w - w.y;
        if !still {
            let depth = textureSampleLevel(flow_tex, flow_sampler, w.xz / extent.xy, 0.0).a;
            gate = smoothstep(0.003, 0.02, depth);
            below = level(w.xz) - w.y;
        }
        let band = 0.04 + 0.08 * noise(w * vec3(7.0, 3.0, 7.0));
        let wet = gate * (1.0 - smoothstep(0.0, band, -below));
        under = gate * smoothstep(0.0, 0.02, below);
        sunk = gate * max(below, 0.0);
        let film = gate * (1.0 - smoothstep(0.0, band * 0.5, -below));

        var color = pbr_input.material.base_color.rgb * mix(1.0, 0.45, wet);
        color *= mix(vec3(1.0), vec3(0.8, 0.92, 0.7), under * 0.7);
        pbr_input.material.base_color = vec4(color, pbr_input.material.base_color.a);
        let rough = pbr_input.material.perceptual_roughness;
        pbr_input.material.perceptual_roughness = mix(mix(rough, 0.35, wet), 0.12, film);
    }

    // Moss on the faces that hold rain and leaf litter, in patches, never under water; lichen
    // rosettes on the bare steeper faces. Moss is a soft, matte layer, so it also flattens the
    // stone's own normal detail.
    if moss.x > 0.0 {
        let up = normalize(in.world_normal).y;
        let clump = noise(w * 5.0) + 0.3 * noise(w * 23.0);
        let m = moss.x * (1.0 - under)
            * smoothstep(0.3, 0.8, up)
            * smoothstep(0.55, 0.85, clump);
        // Rosettes a few centimeters across, their edges broken by a finer noise.
        let rosette = noise(w * 40.0 + 7.0) - 0.25 * noise(w * 140.0);
        let lichen = moss.x * (1.0 - m) * (1.0 - under) * 0.4
            * smoothstep(0.62, 0.7, rosette);
        let tuft = 0.7 + 0.6 * noise(w * 60.0);
        var color = mix(pbr_input.material.base_color.rgb, LICHEN, lichen);
        color = mix(color, MOSS * tuft, m);
        pbr_input.material.base_color = vec4(color, pbr_input.material.base_color.a);
        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.9, m);
        pbr_input.N = normalize(mix(pbr_input.N, normalize(in.world_normal), m * 0.7));
    }

    // Rain wets the whole stone (Lagarde, "Water drop 3b", 2013): the porous stone darkens, to
    // 0.45 of its albedo as below the waterline, and the film raises its gloss by the same factor.
    let rain = wetness();
    if rain > 0.0 {
        let rough = pbr_input.material.perceptual_roughness;
        let porous = clamp((rough - 0.5) / 0.4, 0.0, 1.0);
        let dark = mix(1.0, 0.45, porous * (1.0 - pbr_input.material.metallic));
        pbr_input.material.base_color = vec4(
            pbr_input.material.base_color.rgb * mix(1.0, dark, rain),
            pbr_input.material.base_color.a
        );
        let gloss = mix(1.0, 1.0 - rough, mix(1.0, dark, 0.5 * rain));
        pbr_input.material.perceptual_roughness = 1.0 - gloss;
    }

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    if sunk > 0.0 {
        let albedo = pbr_input.material.base_color.rgb * (1.0 - pbr_input.material.metallic);
        let add = caustic_light(w, pbr_input.N, albedo, sunk, in.position.xy, foot, !still);
        out.color = vec4(max(out.color.rgb + add, vec3(0.0)), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
