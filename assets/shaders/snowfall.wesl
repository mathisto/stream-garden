// Falling snow (`src/snowfall.rs`). The mesh is four vertices per flake at the origin; each
// vertex finds its flake by vertex index, and the flake's place is a pure function of its hash
// and the time: it falls and drifts with the breeze through a box that stays centered on the
// eye, wrapping round at the box's faces, so the camera always stands in falling snow and no
// buffer is ever updated. Each flake sways on its own slow circle as it falls, as aggregates
// tumble, and fades in and out near the box's faces so none pops.

import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    forward_io::VertexOutput,
    view_transformations::position_world_to_clip,
};

struct Flakes {
    // xyz: the eye, w: seconds
    eye: vec4<f32>,
    // xz: the breeze's drift (m/s), y: the mean fall speed (m/s), w: flakes in play
    wind: vec4<f32>,
    // xyz: the box's size (m), w: a flake's mean diameter (m)
    span: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> flakes: Flakes;

struct FlakeVertex {
    @builtin(instance_index) instance_index: u32,
    @builtin(vertex_index) index: u32,
}

fn hash3(i: u32) -> vec3<f32> {
    var h = vec3(i) * vec3(1664525u, 22695477u, 1103515245u) + vec3(1013904223u, 1u, 12345u);
    h = (h ^ (h.yzx >> vec3(16u))) * 2246822519u;
    h = (h ^ (h.zxy >> vec3(13u))) * 3266489917u;
    h = h ^ (h >> vec3(16u));
    return vec3<f32>(h) / 4294967295.0;
}

@vertex
fn vertex(v: FlakeVertex) -> VertexOutput {
    var out: VertexOutput;
    let local = v.index - mesh[v.instance_index].first_vertex_index;
    let i = local / 4u;
    let corner = local % 4u;
    let uv = vec2(f32(corner & 1u), f32(corner >> 1u));
    let h = hash3(i);
    let g = hash3(i + 7919u);
    let t = flakes.eye.w;
    let span = flakes.span.xyz;

    // Aggregates of similar size fall at 0.4 to 1.2 m/s in still air.
    let fall = flakes.wind.y * (0.6 + 0.8 * g.x);
    let w = 0.5 + 0.9 * g.y;
    let r = 0.08 + 0.22 * g.z;
    let sway = vec3(sin(t * w + h.z * 6.283), 0.0, cos(t * w * 0.83 + h.x * 6.283)) * r;
    let travel = vec3(flakes.wind.x, -fall, flakes.wind.z) * t + sway;
    let low = flakes.eye.xyz - span * 0.5;
    let rel = h * span + travel - low;
    let p = low + rel - span * floor(rel / span);

    // Fade in near the box's faces and out right at the eye.
    let q = abs(p - flakes.eye.xyz) / (span * 0.5);
    let edge = 1.0 - smoothstep(0.75, 1.0, max(q.x, max(q.y, q.z)));
    let to_eye = flakes.eye.xyz - p;
    let dist = length(to_eye);
    let near = smoothstep(0.25, 0.7, dist);
    let live = select(0.0, 1.0, f32(i) < flakes.wind.w);

    let d = to_eye / max(dist, 1e-4);
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), d) + vec3(1e-4, 0.0, 0.0));
    let up = cross(d, right);
    let size = flakes.span.w * (0.55 + 0.9 * h.y * h.y) * live;
    let world = p + (right * (uv.x - 0.5) + up * (uv.y - 0.5)) * size;

    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(world, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    // Turned toward the eye and a little up, so a flake takes the sky's light from above too.
    out.world_normal = normalize(d + vec3(0.0, 0.7, 0.0));
@if(VERTEX_UVS_A)
    out.uv = uv;
@if(VERTEX_COLORS)
    out.color = vec4(1.0, 1.0, 1.0, edge * near);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
