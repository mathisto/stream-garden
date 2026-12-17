// The kimono's cotton (`src/cloth.rs`). Bevy's standard material lights it; this shader adds
// what plain-woven cotton and its stains need:
//
// * Sheen: the fibers standing off a woven surface catch light at grazing angles, so cotton
//   brightens toward its silhouette (a cheap stand-in for a sheen lobe, as in Estevez and
//   Kulla's "Charlie" sheen: brighter as N.V falls).
// * Wetness: water fills the gaps between fibers, so less light scatters back out and the cloth
//   darkens and grows more translucent (phase 3 paints the map; it is 0 here).
// * Blood and grit, from their maps over the same atlas (phases 4 and 5).
//
// The maps share the pattern's UV atlas (`kimono.rs`): every panel is its own rectangle, so a
// texel never straddles two panels.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};

// x: sheen, y: wet darkening, z: wet transmission gain, w: grit strength.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> cloth: vec4<f32>;
// rgb: fresh blood's color (linear), w: how much darker it dries.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> blood: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var wet_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var wet_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var blood_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var blood_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var grit_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var grit_samp: sampler;

// Dry dust and sand ground into cotton: a pale warm gray.
const GRIT: vec3<f32> = vec3(0.42, 0.38, 0.31);

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let wet = textureSample(wet_map, wet_samp, in.uv).r;
    let red = textureSample(blood_map, blood_samp, in.uv).r;
    let grit = textureSample(grit_map, grit_samp, in.uv).r;

    var col = pbr_input.material.base_color.rgb;
    col = mix(col, GRIT, clamp(grit * cloth.w, 0.0, 1.0));
    col = mix(col, blood.rgb, clamp(red, 0.0, 1.0));
    // Wet cotton: darker, and a little more saturated where it was colored.
    col = col * (1.0 - cloth.y * wet) * mix(vec3(1.0), col / max(max(col.r, max(col.g, col.b)), 1e-3), 0.25 * wet);
    // Sheen toward the silhouette; water flattens the fibers, so wet cloth loses it.
    let nv = clamp(dot(normalize(pbr_input.N), normalize(pbr_input.V)), 0.0, 1.0);
    col *= 1.0 + cloth.x * pow(1.0 - nv, 4.0) * (1.0 - wet);
    pbr_input.material.base_color = vec4(col, pbr_input.material.base_color.a);
    pbr_input.material.diffuse_transmission = clamp(
        pbr_input.material.diffuse_transmission + cloth.z * wet, 0.0, 1.0);
    // Wet cloth is a little glossier.
    pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.55, wet);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
