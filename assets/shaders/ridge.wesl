// The distant ridges (`src/backdrop.rs`): a forest canopy, lit like the rest of the scene, then
// veiled by aerial perspective.
//
// Tree crowns are the cells of 3D Worley noise about 6 m across. Each crown is a dome: its normal
// tilts away from the crown's center, so the sun lights one side and the other falls into shade,
// and the gaps between crowns go dark. Each crown takes one of the greens of a mixed spring
// forest, evergreen to fresh broadleaf, and a few take the pale pink of wild cherries
// (yamazakura) in flower on the slopes. The vertex alpha is the share of haze at the distance the
// ring stands for: the lit color mixes toward the haze by it (Koschmieder: seen = lit x T + haze x
// (1 - T)).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};

// rgb: the haze in linear light, as the screen shows it before tonemapping
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> haze: vec4<f32>;

const CROWN: f32 = 6.0;

fn hash3(p: vec3<f32>) -> vec3<f32> {
    var q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    // The nearest crown center in a 3x3x3 neighborhood of cells.
    let p = in.world_position.xyz / CROWN;
    let cell = floor(p);
    var best = 9.0;
    var center = vec3(0.0);
    var id = vec3(0.0);
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let c = cell + vec3(f32(x), f32(y), f32(z));
                let at = c + hash3(c) * 0.8 + 0.1;
                let d = distance(p, at);
                if d < best {
                    best = d;
                    center = at;
                    id = c;
                }
            }
        }
    }
    let n = normalize(pbr_input.N);
    let out_from = p - center;
    let tangent = out_from - n * dot(out_from, n);
    pbr_input.N = normalize(n + tangent * 1.6);

    let pick = hash3(id + 17.0);
    var albedo = mix(vec3(0.035, 0.06, 0.03), vec3(0.07, 0.12, 0.04), pick.x);
    albedo = mix(albedo, vec3(0.1, 0.14, 0.05), step(0.85, pick.y));
    albedo = mix(albedo, vec3(0.35, 0.28, 0.3), step(0.97, pick.z));
    // The gaps between crowns, deep in the canopy's shade.
    albedo *= mix(1.0, 0.3, smoothstep(0.45, 0.7, best));
    pbr_input.material.base_color = vec4(albedo, 1.0);

    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr_input);
    let t = clamp(in.color.a, 0.0, 1.0);
    out.color = vec4(mix(lit.rgb, haze.rgb, t), 1.0);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
