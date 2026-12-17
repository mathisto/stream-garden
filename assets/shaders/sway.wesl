// Sakura trees in a light breeze. The Blender build gives every vertex a wind value: r is how
// far out on the tree it is (0 at the root, 1 at the twig tips) and g a phase per branch. The
// trunk stays still, limbs move a little, and twigs and blossom move most, each branch on its
// own beat, so the crown breathes instead of rocking as one piece.
//
// A walker brushing through gives the foliage way: vertices near the body move out of a capsule
// around it, from its knees to its head, weighted by how far out on the tree they are, so twigs
// and blossom part while limbs barely move and the trunk not at all. The capsule the foliage feels
// trails the walker on a spring (`trees::brush_foliage`), so branches part, swing back past where
// they rest and settle. Near a moving walker the leaves also shiver, the rustle of a brush.

// The same file serves the main pass and the prepass (depth, normals, shadows), which Bevy marks
// with PREPASS_PIPELINE. Both must move the vertices alike: a prepass at rest would write depth
// where the swaying surface is not, punching holes in it and misplacing its shadows and
// ambient occlusion. The prepass reads its attributes at Bevy's prepass locations.

import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::VertexOutput;
@if(!PREPASS_PIPELINE) import bevy_pbr::render::forward_io::VertexOutput;
@if(!PREPASS_PIPELINE) import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE) import bevy_render::globals::Globals;

// The prepass binds the globals at binding 1 of the view group, and no Bevy module declares
// them there.
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Sway {
    // xz: breeze direction (world), y: strength in meters at the tips, w: gust speed
    wind: vec4<f32>,
    // The walker's body, a capsule: xyz its low end (about the knees) and w its radius (0: no
    // walker); then xyz its top (the head) and w how hard to rustle the leaves near it, 0 to 1.
    body_low: vec4<f32>,
    body_top: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sway: Sway;

struct SwayVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
@if(!PREPASS_PIPELINE)
    @location(1) normal: vec3<f32>,
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)
    @location(3) prepass_normal: vec3<f32>,
@if(!PREPASS_PIPELINE && VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
@if(PREPASS_PIPELINE && VERTEX_UVS_A)
    @location(1) prepass_uv: vec2<f32>,
@if(!PREPASS_PIPELINE && VERTEX_TANGENTS)
    @location(4) tangent: vec4<f32>,
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    @location(4) prepass_tangent: vec4<f32>,
@if(!PREPASS_PIPELINE && VERTEX_COLORS)
    @location(5) color: vec4<f32>,
@if(PREPASS_PIPELINE && VERTEX_COLORS)
    @location(7) prepass_color: vec4<f32>,
    @location(8) wind: vec4<f32>,
}

struct Moved {
    world: vec4<f32>,
    // The breeze's direction scaled by how hard the gust bends this vertex.
    tip: vec3<f32>,
}

fn blow(v: SwayVertex, world_from_local: mat4x4<f32>) -> Moved {
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(v.position, 1.0));

    let t = globals.time;
    let flex = v.wind.r * v.wind.r;
    let phase = v.wind.g * 6.2831853;
    // A slow swell common to the whole tree, set by where the tree stands, and a quicker
    // flutter per branch.
    let swell = 0.6 + 0.4 * sin(t * sway.wind.w + world_from_local[3].x * 0.4);
    let lean = sin(t * 0.9 + phase * 0.3 + world_from_local[3].z) * 0.5 + 0.5;
    let flutter = sin(t * 2.7 + phase) * 0.35 + sin(t * 4.1 + phase * 1.7) * 0.15;
    let along = normalize(vec3(sway.wind.x, 0.0, sway.wind.z));
    let across = vec3(-along.z, 0.0, along.x);
    // Gusts: a front 14 m from crest to crest rolling downwind at 2.2 m/s, wavering along its
    // length and stronger in some stretches than others, so waves run across the meadow.
    let downwind = dot(world.xz, along.xz);
    let sideways = dot(world.xz, across.xz);
    let crest = 0.5 + 0.5 * sin((downwind - t * 2.2) * 0.449 + 0.8 * sin(sideways * 0.21 + t * 0.07));
    let gust = pow(crest, 4.0) * (0.55 + 0.45 * sin(t * 0.11 + sideways * 0.07));
    world += vec4(
        (along * (lean * swell + 2.2 * gust) + across * flutter * 0.6 + vec3(0.0, flutter * 0.25, 0.0)) * sway.wind.y * flex,
        0.0,
    );
    // The walker. Every vertex within the capsule's reach is pushed out to it, mostly sideways.
    if sway.body_low.w > 0.0 {
        let reach = sway.body_low.w;
        let a = sway.body_low.xyz;
        let ab = sway.body_top.xyz - a;
        let h = clamp(dot(world.xyz - a, ab) / max(dot(ab, ab), 1e-4), 0.0, 1.0);
        let d = world.xyz - (a + ab * h);
        let dist = length(d);
        let give = smoothstep(0.12, 0.55, v.wind.r);
        var away = vec3(d.x, d.y * 0.4, d.z);
        if dot(away, away) < 1e-6 {
            away = vec3(1.0, 0.0, 0.0);
        }
        away = normalize(away);
        let inside = max(reach - dist, 0.0) * (1.0 - smoothstep(reach * 0.6, reach, dist) * 0.5);
        world += vec4(away * min(inside, 0.45) * give, 0.0);
        let near = (1.0 - smoothstep(reach, reach * 2.2, dist)) * sway.body_top.w * give;
        world += vec4(
            vec3(sin(t * 13.0 + phase * 3.0), sin(t * 17.0 + phase * 5.0) * 0.6, cos(t * 11.0 + phase * 2.0))
                * 0.018 * near,
            0.0,
        );
    }
    var moved: Moved;
    moved.world = world;
    // The gust tips the surfaces it bends, so it shows as a band of sheen moving through.
    moved.tip = along * gust * 1.8 * sqrt(flex);
    return moved;
}

@vertex
fn vertex(v: SwayVertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let moved = blow(v, world_from_local);
    out.world_position = moved.world;
    out.position = position_world_to_clip(moved.world.xyz);

@if(PREPASS_PIPELINE) {
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    // Shadow cascades: clamp depth, as Bevy's own prepass does, so casters behind the near
    // plane still cast.
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = v.prepass_uv;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)
    out.world_normal = normalize(mesh_functions::mesh_normal_local_to_world(v.prepass_normal, v.instance_index) + moved.tip);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.prepass_tangent, v.instance_index);
@if(VERTEX_COLORS)
    out.color = v.prepass_color;
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = moved.world;
}
@if(!PREPASS_PIPELINE) {
    out.world_normal = normalize(mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index) + moved.tip);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, v.instance_index);
@if(VERTEX_COLORS)
    out.color = v.color;
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        v.instance_index,
        world_from_local[3],
    );
    return out;
}
