// Sakura petal quads. The mesh is four vertices per petal at the origin; each vertex finds its
// petal by vertex index in the buffer the petal compute pass (petals.wgsl) updates, and places
// itself around that petal's position, turned by its yaw and tumble.
//
// SEASONS: this is `petal_vertex.wesl` with the Season control's marked lines (`src/seasons.rs`):
// in autumn the same quads are fallen leaves, each taking one cell of a 2x2 atlas of momiji and
// cherry leaves, a little larger and with less cup.

import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    forward_io::VertexOutput,
    view_transformations::position_world_to_clip,
};

struct PetalLook {
    // x: petal length (m), y: petal width (m), z: seconds a resting petal fades over, w: seconds
    // a resting petal stays (matches the compute pass)
    size: vec4<f32>,
    // SEASONS: x cells along each side of the texture (1 a single petal, 2 the leaf atlas), y the
    // cup's depth as a share of the width.
    atlas: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> look: PetalLook;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> petals: array<vec4<f32>>;

struct PetalVertex {
    @builtin(instance_index) instance_index: u32,
    @builtin(vertex_index) index: u32,
}

fn rotate_y(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

fn rotate_x(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3(v.x, c * v.y - s * v.z, s * v.y + c * v.z);
}

@vertex
fn vertex(vertex_in: PetalVertex) -> VertexOutput {
    var out: VertexOutput;
    // Bevy packs meshes into shared vertex buffers, so the index counts from this mesh's start.
    let local = vertex_in.index - mesh[vertex_in.instance_index].first_vertex_index;
    let i = local / 4u;
    let corner = local % 4u;
    let a = petals[i * 3u];
    let b = petals[i * 3u + 1u];
    let c = petals[i * 3u + 2u];
    let uv = vec2(f32(corner & 1u), f32(corner >> 1u));

    var size = look.size.xy * mix(0.8, 1.2, c.w);
    var tilt = 0.0;
    if a.w == 1.0 {
        // Falling: the tumble phase rocks it up to edge-on and back.
        tilt = sin(c.y) * 1.2;
    } else if a.w == 3.0 {
        // Resting: shrink away over the last seconds.
        let left = look.size.w * (0.6 + 0.8 * c.w) - b.w;
        size *= clamp(left / look.size.z, 0.0, 1.0);
    } else if a.w == 0.0 {
        size = vec2(0.0);
    }
    // The petal lies in the xz plane, its tip along +z, the base at the origin so it pivots
    // like a petal and not a card.
    var shape = vec3((uv.x - 0.5) * size.y, 0.0, (uv.y - 0.3) * size.x);
    var normal = vec3(0.0, 1.0, 0.0);
    // A slight cup, so a floating petal reads as a little boat.
    shape.y = (abs(uv.x - 0.5) * 2.0) * size.y * look.atlas.y;
    shape = rotate_y(rotate_x(shape, tilt), c.x);
    normal = rotate_y(rotate_x(normal, tilt), c.x);

    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(a.xyz + shape, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = normal;
    // SEASONS: each petal's own cell of the atlas, picked by its random size factor.
    let cells = max(look.atlas.x, 1.0);
    let cell = floor(fract(c.w * 7.31) * cells * cells);
    let at = vec2(cell % cells, floor(cell / cells));
@if(VERTEX_UVS_A)
    out.uv = (uv + at) / cells;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index,
        world_from_local[3],
    );
    return out;
}
