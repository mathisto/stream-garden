// River surface: Bevy's standard PBR with the simulation layered on top.
//
// The mesh already carries the simulated height and normals: the standing waves, the bulge in
// front of a boulder, the drop over a step. This pass adds what the grid is too coarse to hold:
//   * ripples carried along by the simulated velocity. Two copies of the ripple map drift with
//     the flow half a cycle apart; each fades out and restarts before it stretches far (Vlachos,
//     "Water Flow in Portal 2", 2010). The restart time is staggered from place to place, so the
//     whole river does not pulse in step, and the blend keeps the ripple contrast steady.
//   * how choppy it is: still pools keep a share of the ripples, fast water gets all of them.
//   * foam from the simulation, drawn as a lace that fills in to solid white where foam is thick.
//   * whitewater where the surface pours down a steep drop, over a rock or a dam. The solver
//     draws such a drop as a step of 20 to 40 cm between neighboring cells, which read as a
//     shard of glass; real water there is churned white. The lace, sampled flat, streaks down
//     the face.
//   * roughness that rises where the ripple map is too fine for the pixel, so distant water
//     takes on a sheen instead of shimmering.
// Dry cells are cut away, so the surface ends at the shoreline instead of draping over rocks.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    mesh_view_bindings::{globals, view},
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct WaterParams {
    // x: ripple tiles per meter, y: ripple strength, z: seconds per flow cycle, w: foam gain
    detail: vec4<f32>,
    // x: grid length (m), y: grid width (m), z: clear-water transmission, w: calm-water ripple share
    extent: vec4<f32>,
    // x: whitewater on steep drops (0 off, 1 full)
    white: vec4<f32>,
}

// rg: u, w velocity (m/s); b: foam; a: depth (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var flow_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var flow_sampler: sampler;
// rg: ripple slope packed to 0..1; b: foam lace; a: slow noise
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var detail_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var detail_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> water: WaterParams;

// Texels across one tile of the ripple map; must match render.rs.
const DETAIL_TEXELS: f32 = 512.0;
// Where the depth, blended between cells, falls below this (m), the surface is cut away. The
// solver reports 0 for films too thin to draw (FILM in swe.wgsl), so this traces the shoreline.
const DRY: f32 = 0.006;

fn detail_at(p: vec2<f32>) -> vec4<f32> {
    let s = textureSample(detail_tex, detail_sampler, p);
    return vec4(s.rg * 2.0 - 1.0, s.b, s.a);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    let world = in.world_position.xz;
    let flow = textureSample(flow_tex, flow_sampler, world / water.extent.xy);
    if flow.a < DRY {
        discard;
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let vel = flow.xy;
    let speed = length(vel);

    let tiling = water.detail.x;
    let period = water.detail.z;
    let p = world * tiling;
    // Stagger the cycle with slow noise, about 15 m across, so restarts never line up.
    let stagger = textureSample(detail_tex, detail_sampler, world * 0.067).a;
    let t = globals.time / period + stagger * 2.0;
    let ph0 = fract(t);
    let ph1 = fract(t + 0.5);
    // Weight of the second copy: it carries the look while the first restarts, and the reverse.
    let blend = abs(1.0 - 2.0 * ph0);
    let drift = vel * tiling * period;
    let a0 = detail_at(p - drift * ph0);
    let a1 = detail_at(p - drift * ph1 + vec2(0.37, 0.61));
    let b0 = detail_at(p * 2.3 - drift * 2.3 * ph0 + vec2(0.13, 0.71));
    let b1 = detail_at(p * 2.3 - drift * 2.3 * ph1 + vec2(0.53, 0.29));
    // Two independent layers mixed 50/50 lose contrast; divide that back out.
    let keep = inverseSqrt(blend * blend + (1.0 - blend) * (1.0 - blend));
    let slope = (mix(a0.xy, a1.xy, blend) + 0.6 * mix(b0.xy, b1.xy, blend)) * keep;
    let lace = mix(a0.z, a1.z, blend) * 0.65 + mix(b0.z, b1.z, blend) * 0.35;

    // How steep the simulated surface is: the sine of its slope, from the mesh normal (before the
    // ripples). Standing waves stay under about 0.3 (17 degrees); a drop over a rock is past 0.7.
    let tilt = length(pbr_input.N.xz);
    let falls = smoothstep(0.3, 0.7, tilt) * water.white.x;

    // Foam: faint, soft-edged lace where there is a little, filling in where there is a lot. A
    // hard threshold drew the lace as crisp white cracks. Steep drops count as thick foam.
    // Held under solid, so the lace still breaks the face into streaks.
    let cover = clamp(max(flow.z * water.detail.w, 0.8 * falls), 0.0, 1.2);
    let foam = smoothstep(0.85 - cover, 1.45 - cover, lace + 0.3 * cover) * smoothstep(0.0, 0.6, cover);

    // Still pools keep a share of the ripples; fast water is fully choppy.
    let chop = mix(water.extent.w, 1.0, smoothstep(0.05, 1.2, speed));
    // Churned water is bumpier than a ripple: a smooth face reflected the sky like white plastic.
    let amp = water.detail.y * chop * (1.0 + 0.6 * foam + 1.5 * falls);
    let n = pbr_input.N;
    pbr_input.N = normalize(n + vec3(-slope.x, 0.0, -slope.y) * amp);

    // Ripples finer than a pixel average out in the mip chain; turn what they would have
    // scattered into roughness.
    let texels = length(fwidth(p)) * DETAIL_TEXELS;
    let lost = clamp(log2(max(texels, 1.0)) / 6.0, 0.0, 1.0);
    let rough = pbr_input.material.perceptual_roughness + lost * 0.35 * amp;

    let foam_color = vec4(0.86, 0.9, 0.9, 1.0);
    pbr_input.material.base_color = mix(pbr_input.material.base_color, foam_color, foam);
    pbr_input.material.perceptual_roughness = mix(min(rough, 0.6), mix(0.6, 0.85, falls), foam);
    pbr_input.material.specular_transmission = water.extent.z * (1.0 - foam);
    // The refraction reads the screen behind the water at a point moved by the thickness. Near
    // the frame's edge that point falls off screen and the last row repeats as vertical streaks,
    // so the offset fades out toward the edges. Looking down into water pushes the point toward
    // the bottom of the screen, so the fade reaches furthest there: 30% of the height, against
    // 12% on the other sides (a 12% fade left the bottom streaked).
    let screen = in.position.xy / view.viewport.zw;
    let sides = min(min(screen.x, 1.0 - screen.x), screen.y);
    pbr_input.material.thickness *= smoothstep(0.0, 0.12, sides) * smoothstep(0.0, 0.3, 1.0 - screen.y);

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
}
    return out;
}
