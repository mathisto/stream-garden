// The koi's prepass (depth, normals, motion vectors). The fins are cut out by outline in
// `koi.wesl`; a depth prepass that wrote their whole sheets would leave holes through them, and
// leaving the koi out of it let the volumetric fog treat them as sky. So the prepass cuts the
// same fragments out: `fin_alpha` is the same code as in koi.wesl, so the same fragments go.

import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::pbr_prepass_functions::calculate_motion_vector;


// A fin's alpha at (a, r) for a fin of `kind` whose rays are `aa` apart in pixels (see
// koi.wesl, which has the same function): 1 for the other parts.
fn fin_alpha(kind: i32, uv: vec2<f32>, rays: f32, aa: f32) -> f32 {
    if kind < 1 || kind > 5 {
        return 1.0;
    }
    // The membrane is solid; only the outline is cut, and it scallops between the rays.
    let d = abs(fract(uv.x * rays) - 0.5);
    let scallop = mix(smoothstep(0.0, 0.5, d), 0.5, smoothstep(0.2, 0.6, aa));
    return select(0.0, 1.0, uv.y < 0.985 - 0.05 * scallop);
}

fn fin_rays(kind: i32) -> f32 {
    var rays = 6.0;
    if kind == 1 { rays = 20.0; }
    if kind == 2 { rays = 18.0; }
    if kind == 3 { rays = 15.0; }
    if kind == 4 { rays = 8.0; }
    return rays;
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let kind = i32(round(in.uv_b.x));
    let rays = fin_rays(kind);
    let aa = fwidth(in.uv.x * rays);
    if fin_alpha(kind, in.uv, rays, aa) < 0.5 {
        discard;
    }
    var out: FragmentOutput;
@if(NORMAL_PREPASS)
    out.normal = vec4(normalize(select(-in.world_normal, in.world_normal, is_front)) * 0.5 + vec3(0.5), 1.0);
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
    return out;
}
@else
@fragment
fn fragment(in: VertexOutput) {
    let kind = i32(round(in.uv_b.x));
    let rays = fin_rays(kind);
    let aa = fwidth(in.uv.x * rays);
    if fin_alpha(kind, in.uv, rays, aa) < 0.5 {
        discard;
    }
}
