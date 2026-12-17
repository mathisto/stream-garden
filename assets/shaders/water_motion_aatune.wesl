// The river's motion vectors (`river_mv.rs`), with the reactive switch (`tune`). A copy of the water grid, lifted to the solved
// surface as `water_vertex.wesl` lifts it, writes into the motion vector prepass how far the water's
// pattern moved since the last frame: the flow velocity times the frame's time, plus the camera's
// own motion. The ripple maps in `water_water.wesl` drift at exactly that velocity, so TAA can
// follow them downstream instead of averaging them in place.
//
// In the main pass every vertex lands outside the view, so the copy draws nothing there. In the
// prepass it writes no depth and no normal (`river_mv.rs` masks them), only the motion.

import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
import bevy_pbr::prepass::io::FragmentOutput;
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
import bevy_pbr::{prepass::bindings::previous_view_uniforms, render::mesh_view_bindings::view};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;

// The prepass binds the globals at binding 1 of the view group, and no Bevy module declares
// them there.
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

// rg: u, w velocity (m/s); b: foam; a: depth (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var flow_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var flow_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var surface_tex: texture_2d<f32>;
// x: grid length (m), y: grid width (m), z: least motion (pixels), w: share of the flow written
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> params: vec4<f32>;
// x: 1 to make the water reactive under TAA (see the fragment), 0 to write the flow's motion
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> tune: vec4<f32>;

// As in `water_water.wesl`: thinner than this (m), the water is cut away at the shoreline.
const DRY: f32 = 0.006;

fn surface_at(c: vec2<i32>, size: vec2<i32>) -> f32 {
    return textureLoad(surface_tex, clamp(c, vec2(0), size - vec2(1)), 0).r;
}

// ---- Main pass: nothing ---------------------------------------------------------------------

struct Hidden {
    @builtin(position) position: vec4<f32>,
}

@if(!PREPASS_PIPELINE)
@vertex
fn vertex(@builtin(vertex_index) i: u32) -> Hidden {
    // Every corner beyond the right edge of the view: each triangle is clipped whole.
    var out: Hidden;
    out.position = vec4(2.0, 0.0, 0.5, 1.0);
    return out;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment() -> @location(0) vec4<f32> {
    return vec4(0.0);
}

// ---- Prepass: the water's motion ------------------------------------------------------------

@if(PREPASS_PIPELINE)
@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let size = vec2<i32>(textureDimensions(surface_tex));
    let c = vec2<i32>(floor(v.uv * vec2<f32>(size)));
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4(v.position.x, surface_at(c, size), v.position.z, 1.0),
    );
    out.position = position_world_to_clip(out.world_position.xyz);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(MOTION_VECTOR_PREPASS) {
    // Where the pattern at this point stood a frame ago: upstream by the flow.
    let vel = textureSampleLevel(flow_tex, flow_sampler, out.world_position.xz / params.xy, 0.0).xy;
    let back = vel * (globals.delta_time * params.w);
    out.previous_world_position = out.world_position - vec4(back.x, 0.0, back.y, 0.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
    return out;
}

@if(PREPASS_PIPELINE)
fn dry(in: VertexOutput) -> bool {
    return textureSample(flow_tex, flow_sampler, in.world_position.xz / params.xy).a < DRY;
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    if dry(in) {
        discard;
    }
    var out: FragmentOutput;
@if(MOTION_VECTOR_PREPASS) {
    // As Bevy's `calculate_motion_vector`: unjittered clip positions now and a frame ago, in UV
    // units.
    let now = view.unjittered_clip_from_world * in.world_position;
    let then = previous_view_uniforms.unjittered_clip_from_world * in.previous_world_position;
    var mv = (now.xy / now.w - then.xy / then.w) * vec2(0.5, -0.5);
    // TAA trusts the history of a pixel that moved under 0.01 pixel more each frame, up to 98.5%;
    // report at least the least motion, so the water keeps blending 10% of each new frame in.
    let px = abs(mv) * view.viewport.zw;
    if params.z > 0.0 && max(px.x, px.y) < params.z {
        mv.x = params.z / view.viewport.z;
    }
    // Reactive: a motion that points far off the screen. Bevy's TAA rejects the history of a pixel
    // whose history would lie off the screen and shows the new frame whole, so the water keeps its
    // own frame's detail; what stands in front of it still wins TAA's nearest-depth pick.
    if tune.x > 0.5 {
        mv = vec2(4.0, 0.0);
    }
    out.motion_vector = mv;
}
    return out;
}

@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) {
    if dry(in) {
        discard;
    }
}
