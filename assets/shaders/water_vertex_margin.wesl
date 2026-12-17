// River surface vertices. The mesh is a flat grid with one vertex per cell; each vertex takes
// its height from the surface texture the GPU solver writes every frame, and its normal from
// the neighboring heights, so the CPU never touches the mesh.
//
// Under TAA the river is reactive (`river_mv.rs`): TAA shows each new frame of it whole, so the
// camera's sub-pixel jitter is never averaged there and only makes the ripples crawl. With
// RIVER_STEADY (set by `render.rs` while the river is reactive) the surface is projected without
// the jitter, and each pixel looks at the same spot of water every frame.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    view_transformations::position_world_to_clip,
};
@if(RIVER_STEADY)
import bevy_pbr::render::mesh_view_bindings::view;

struct WaterParams {
    detail: vec4<f32>,
    // x: grid length (m), y: grid width (m)
    extent: vec4<f32>,
    white: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> water: WaterParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var surface_tex: texture_2d<f32>;

fn surface_at(c: vec2<i32>, size: vec2<i32>) -> f32 {
    return textureLoad(surface_tex, clamp(c, vec2(0), size - vec2(1)), 0).r;
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let size = vec2<i32>(textureDimensions(surface_tex));
    let c = vec2<i32>(floor(v.uv * vec2<f32>(size)));
    let dx = water.extent.x / f32(size.x);

    let y = surface_at(c, size);
    let l = surface_at(c - vec2(1, 0), size);
    let r = surface_at(c + vec2(1, 0), size);
    let b = surface_at(c - vec2(0, 1), size);
    let f = surface_at(c + vec2(0, 1), size);
    let normal = normalize(vec3(l - r, 2.0 * dx, b - f));

    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4(v.position.x, y, v.position.z, 1.0),
    );
@if(RIVER_STEADY) {
    out.position = view.unjittered_clip_from_world * vec4(out.world_position.xyz, 1.0);
} @else {
    out.position = position_world_to_clip(out.world_position.xyz);
}
    out.world_normal = mesh_functions::mesh_normal_local_to_world(normal, vertex_in.instance_index);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index,
        world_from_local[3],
    );
    return out;
}
