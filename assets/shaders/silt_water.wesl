// The koi pond's silt (`pond.rs`): Bevy's standard material, with the caustics of the pond's
// rings over it (`water_light.wesl`). The focused light is dimmed by the water it came down
// through, as the ground under the pond is (`ground_water.wesl`).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::lights,
};
import package::shaders::water_light::{caustic_light, pond_level};

// Daylight's diffuse attenuation going down through the pond (1/m), as `KD` in ground.wesl.
const KD: vec3<f32> = vec3(1.24, 0.84, 1.04);
const IOR: f32 = 1.33;

fn under_light(depth: f32) -> vec3<f32> {
    if lights.n_directional_lights == 0u {
        return vec3(1.0);
    }
    let up = clamp(lights.directional_lights[0].direction_to_light.y, 0.05, 1.0);
    let cos_w = sqrt(1.0 - (1.0 - up * up) / (IOR * IOR));
    return exp(-KD * depth / cos_w);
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
    let w = in.world_position.xyz;
    let foot = length(fwidth(w));
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    let depth = pond_level() - w.y;
    if depth > 0.0 {
        let albedo = pbr_input.material.base_color.rgb;
        let add = caustic_light(w, pbr_input.N, albedo, depth, in.position.xy, foot, false);
        out.color = vec4(max(out.color.rgb + add * under_light(depth), vec3(0.0)), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
