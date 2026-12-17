// The swaying plants' fragment shader (`trees::SwayExt`): Bevy's own standard fragment
// (`bevy_pbr`'s `pbr.wesl`, forward path), plus wet grass in the rain (`src/rain.rs`).
//
// Only the grass's material carries a wetness (`rain_cover.state.x`); every other plant keeps 0
// and draws exactly as the standard material does. A grass blade is not porous: its waxy cuticle
// sheds water into beads and a film, so it darkens only a little (to 0.82, as the water's film
// cuts the light scattered back out of the leaf) and turns glossy, which shows as a sheen along
// the blades toward the sky and the light. Under a roof or a crown it wets by the share of the
// rain that reaches it (`rain_cover.wesl`). At a roughness of 0.32 the blades, which lean
// up toward the sky, mirrored the bright overcast and read as frost; 0.5 keeps a sheen.

import bevy_pbr::{
    render::{
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
        pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
        forward_io::{VertexOutput, FragmentOutput},
    },
    decal::clustered::apply_decals,
};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
import package::shaders::rain_cover::{rain_cover, reach_one};

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var in = vertex_output;
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // RAIN: wet blades.
    if rain_cover.state.x > 0.0 {
        let rain = rain_cover.state.x * reach_one(in.world_position.xyz);
        pbr_input.material.base_color = vec4(
            pbr_input.material.base_color.rgb * mix(1.0, 0.82, rain),
            pbr_input.material.base_color.a
        );
        pbr_input.material.perceptual_roughness =
            mix(pbr_input.material.perceptual_roughness, 0.5, rain);
    }

    apply_decals(&pbr_input);

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
