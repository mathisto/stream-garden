// Bevy's standard material with snow lying on it (`seasons::SnowMaterial`, and the swaying
// trees' `seasons::SnowSwayMaterial`, whose vertex shader stays `sway.wesl`): every stone, roof,
// rail, branch and needle tuft the Season control dresses for winter. `snow.wesl` says where the
// snow lies and how it looks.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
import package::shaders::snow::{Season, snow_cover, apply_snow};

@group(constants::MATERIAL_BIND_GROUP) @binding(120) var<uniform> season: Season;
// x: how far green blades turn straw (the autumn meadow, winter's susuki), y: how far straw turns
// green-gold (the susuki's clump in autumn, this year's growth under the plumes).
@group(constants::MATERIAL_BIND_GROUP) @binding(121) var<uniform> regrade: vec4<f32>;

// Recolors a blade by how green it is: the grass and susuki are colored per vertex, so the
// season regrades the color they arrive with.
fn regraded(c: vec3<f32>) -> vec3<f32> {
    let lum = dot(c, vec3(0.2126, 0.7152, 0.0722));
    let green = clamp((c.g - c.r) / max(c.g + c.r, 1e-4) * 4.0, 0.0, 1.0);
    let straw = vec3(0.40, 0.30, 0.12) * (lum / 0.22) * 0.85;
    var out = mix(c, straw, green * regrade.x);
    // This year's leaves are turning by the time the plumes open: green going gold.
    let fresh = mix(vec3(0.20, 0.24, 0.06), vec3(0.44, 0.36, 0.12), smoothstep(0.3, 0.55, lum) * 0.7);
    out = mix(out, fresh * (lum / 0.3), (1.0 - green) * regrade.y);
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
    if any(regrade.xy > vec2(0.0)) {
        pbr_input.material.base_color = vec4(
            regraded(pbr_input.material.base_color.rgb),
            pbr_input.material.base_color.a
        );
    }
    // The world normal is already turned toward the viewer on a two-sided card's back face, so a
    // leaf seen from above takes snow whichever way it was built.
    let c = snow_cover(in.world_position.xyz, normalize(pbr_input.world_normal), season);
    apply_snow(&pbr_input, c);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
