// A candle flame (`src/scenery.rs`, `FlameMaterial`): drawn procedurally on a small quad that
// turns about the vertical to face the camera, and added to the scene like light.
//
// The shape is a teardrop: a round foot at the wick, widest a fifth of the way up, drawn out to a
// point. Noise scrolled up the flame bends it more toward the tip than at the wick, as the hot air
// rising past a real flame does, and the CPU's lean and height (the same noise that drives the
// candle's light) sway and stretch the whole of it. The colors are a candle's: a dim blue cup at
// the foot where the wax vapor first burns, a yellow-white core, and an orange envelope that thins
// toward the tip. After the procedural fire of Sam Hedges and of the Godot torch shader (links in
// docs/research/2026-12-15-demo-notes.md); no texture.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
};

// x: phase (s), y: lean of the tip (in half-widths), z: height scale, w: luminance of the core.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> flame: vec4<f32>;

// Where the wick is, as a fraction of the quad's height from its bottom, and how long the flame is
// at a height scale of 1, and how wide at its widest, as fractions of the quad.
const WICK: f32 = 0.2;
const LEN: f32 = 0.42;
const WIDTH: f32 = 0.36;

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x);
    let b = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    // Across the quad -1 to 1, and up it 0 to 1.
    let p = vec2(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y);
    let t = globals.time + flame.x;
    // 0 at the wick, 1 at the tip.
    let y = (p.y - WICK) / (LEN * flame.z);
    let up = clamp(y, 0.0, 1.0);
    // Two octaves of noise rising through the flame, bending it most at the tip.
    let n1 = vnoise(vec2(y * 2.2 - t * 4.7, flame.x * 3.1)) - 0.5;
    let n2 = vnoise(vec2(y * 5.0 - t * 8.3, flame.x * 3.1 + 9.0)) - 0.5;
    let bend = (flame.y + 0.9 * n1 + 0.35 * n2) * up * up;
    let x = p.x / WIDTH - bend;
    // The teardrop's half-width at this height: round at the foot, pointed at the tip.
    let foot = clamp(y + 0.1, 0.0, 1.1);
    let w = pow(foot, 0.5) * pow(clamp(1.0 - y, 0.0, 1.0), 0.8) * 1.55;
    let r = abs(x) / max(w, 1e-3);
    let body = (1.0 - smoothstep(0.7, 1.0, r)) * step(-0.1, y) * step(y, 1.0);
    // The envelope thins toward the tip and is missing at the foot, where the blue cup is.
    let envelope = body * smoothstep(0.02, 0.22, y) * (1.0 - 0.55 * smoothstep(0.55, 1.0, y));
    let core = (1.0 - smoothstep(0.15, 0.6, r)) * smoothstep(0.04, 0.18, y)
        * (1.0 - smoothstep(0.3, 0.75, y));
    let cup = body * (1.0 - smoothstep(0.0, 0.2, y)) * smoothstep(0.35, 0.9, r + 0.3);
    let color = vec3(1.0, 0.38, 0.08) * envelope * 0.55
        + vec3(1.0, 0.86, 0.6) * core
        + vec3(0.18, 0.3, 1.0) * cup * 0.12;
    var out: FragmentOutput;
    // Luminance in the scene's units, at the camera's exposure, as the lights are. Alpha 0:
    // Bevy draws `AlphaMode::Add` with premultiplied blending, which adds only where alpha is 0.
    out.color = vec4(color * flame.w * view.exposure, 0.0);
    return out;
}
