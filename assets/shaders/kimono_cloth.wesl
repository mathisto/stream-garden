// The kimono's cotton (`src/cloth.rs`). Bevy's standard material lights it; this shader adds
// what plain-woven cotton and its stains need:
//
// * Sheen: the fibers standing off a woven surface catch light at grazing angles, so cotton
//   brightens toward its silhouette (a cheap stand-in for a sheen lobe, as in Estevez and
//   Kulla's "Charlie" sheen: brighter as N.V falls).
// * Wetness (phase 3, `src/wet.rs` paints the map): water fills the gaps between the fibers,
//   which matches their index far better than air (cotton about 1.55, water 1.33), so each
//   fiber scatters less and the thin cloth turns from a white reflector into a gray, half
//   see-through veil (the plan's optics, after WetSpongeCake). We treat the cloth as a
//   Kubelka-Munk layer that scatters and barely absorbs: dry, its albedo A gives its
//   scattering thickness SL = A / (1 - A); wet, SL falls with the squared index contrast,
//   ((1.55 - 1.33) / (1.55 - 1))^2 = 0.16, and the layer reflects R = SL / (1 + SL) and
//   passes T = 1 - R. What lies behind it, of albedo B, adds T^2 B / (1 - R B): the skin
//   where wet cloth lies on the body (the map's green channel), elsewhere the robe's shaded
//   inside. White cotton (A 0.83) then reads 0.53 over its own shade and pink over skin.
//   Lekner and Dorf's water-film darkening ("Why some things are darker when wet", 1988, the
//   model behind Twomey et al.'s measurements) leaves white at 0.81 of its brightness and
//   cannot show skin, so the layer model replaces it. Wet cloth also passes more light from
//   behind and loses its sheen.
// * Blood and grit, from their maps over the same atlas (phases 4 and 5).
//
// The maps share the pattern's UV atlas (`kimono.rs`): every panel is its own rectangle, so a
// texel never straddles two panels.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};

// x: sheen, y: how much of the wet look to apply (1: all), z: skin showing through wet cloth,
// w: grit strength.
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
// Light skin seen through wet white cotton (linear): the body's skin, a little cooled.
const SKIN: vec3<f32> = vec3(0.62, 0.42, 0.33);
// Scattering left when water replaces air between the fibers: the squared index contrast.
const MATCH: f32 = 0.16;
// The robe's inside, seen through a wet layer: its own cloth in shade.
const SHADE: f32 = 0.3;
// Extra diffuse transmission of soaked cotton: thin wet cotton held to the light glows.
const WET_GLOW: f32 = 0.2;

// Wet cloth of dry albedo `a` over a backing of albedo `b` (the layer model above).
fn wet_albedo(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let sl = a / max(1.0 - a, vec3(0.02)) * MATCH;
    let r = sl / (1.0 + sl);
    let t = 1.0 - r;
    return r + t * t * b / (1.0 - r * b);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let wmap = textureSample(wet_map, wet_samp, in.uv);
    // Saturation to looks: water in the fibers already darkens; capillary water (0.45 to 0.8 of
    // the cotton's capacity) does the rest.
    let wet = smoothstep(0.0, 0.8, wmap.r);
    let skin = wmap.g;
    let red = textureSample(blood_map, blood_samp, in.uv).r;
    let grit = textureSample(grit_map, grit_samp, in.uv).r;

    var col = pbr_input.material.base_color.rgb;
    col = mix(col, GRIT, clamp(grit * cloth.w, 0.0, 1.0));
    col = mix(col, blood.rgb, clamp(red, 0.0, 1.0));
    // Wet cotton: a gray veil over the robe's shade, or over the skin where it lies on it.
    let behind = mix(col * SHADE, SKIN, clamp(cloth.z * skin, 0.0, 1.0));
    col = mix(col, wet_albedo(col, behind), clamp(cloth.y * wet, 0.0, 1.0));
    if wmap.b > 0.5 {
        // `--wet-view`: white dry, blue capillary water, red free water.
        col = mix(vec3(0.8), vec3(0.05, 0.2, 0.9), smoothstep(0.0, 0.8, wmap.r));
        col = mix(col, vec3(0.9, 0.1, 0.05), smoothstep(0.8, 1.0, wmap.r));
    }
    // Sheen toward the silhouette; water flattens the fibers, so wet cloth loses it.
    let nv = clamp(dot(normalize(pbr_input.N), normalize(pbr_input.V)), 0.0, 1.0);
    col *= 1.0 + cloth.x * pow(1.0 - nv, 4.0) * (1.0 - wet);
    pbr_input.material.base_color = vec4(col, pbr_input.material.base_color.a);
    pbr_input.material.diffuse_transmission = clamp(
        pbr_input.material.diffuse_transmission + WET_GLOW * wet, 0.0, 1.0);
    // Wet cloth is a little glossier.
    pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.55, wet);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
