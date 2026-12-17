// Bevy 0.20.1's robust contrast-adaptive sharpening (RCAS,
// `bevy_anti_alias/src/contrast_adaptive_sharpening/robust_contrast_adaptive_sharpening.wesl`,
// denoise off) with a strength per pixel: lighter on the river, harder on everything else
// (`src/river_cas.rs`). The river's prepass copy writes a motion vector of 4 screen widths where
// it is reactive under TAA (`water_motion_aatune.wesl`); nothing else moves a screen width in a
// frame, so that vector marks the river's pixels without a pass of its own.
//
// RCAS: Copyright (c) 2022 Advanced Micro Devices, Inc. All rights reserved.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct RiverCas {
    // Strength on the river's pixels, 0 to 1.
    river: f32,
    // Strength everywhere else, 0 to 1.
    rest: f32,
    // 1 to tint the river's mask red, to check it.
    debug: f32,
    pad: f32,
};

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> settings: RiverCas;
@group(0) @binding(3) var motion_vectors: texture_2d<f32>;

// This is set at the limit of providing unnatural results for sharpening.
const FSR_RCAS_LIMIT = 0.1875;
// -4.0 instead of -1.0 to avoid issues with MSAA.
const peakC = vec2<f32>(10.0, -40.0);

// 1 where the river wrote its reactive motion (4 screen widths), else 0. Real motion stays under
// a screen width a frame, so any threshold between 1 and 4 works.
fn river_at(p: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(motion_vectors));
    let mv = textureLoad(motion_vectors, clamp(p, vec2(0), size - vec2(1)), 0).xy;
    return select(0.0, 1.0, abs(mv.x) > 2.0);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    //    b
    //  d e f
    //    h
    let b = textureSample(screen_texture, samp, in.uv, vec2<i32>(0, -1)).rgb;
    let d = textureSample(screen_texture, samp, in.uv, vec2<i32>(-1, 0)).rgb;
    let e = textureSample(screen_texture, samp, in.uv).rgba;
    let f = textureSample(screen_texture, samp, in.uv, vec2<i32>(1, 0)).rgb;
    let h = textureSample(screen_texture, samp, in.uv, vec2<i32>(0, 1)).rgb;
    // The river's share of the same cross of pixels, so the strength steps over two pixels at the
    // shoreline rather than one.
    let p = vec2<i32>(in.position.xy);
    let wet = (2.0 * river_at(p) + river_at(p + vec2(0, -1)) + river_at(p + vec2(-1, 0))
        + river_at(p + vec2(1, 0)) + river_at(p + vec2(0, 1))) / 6.0;
    let sharpness = mix(settings.rest, settings.river, wet);
    // Min and max of ring.
    let mn4 = min(min(b, d), min(f, h));
    let mx4 = max(max(b, d), max(f, h));
    // Limiters, as in Bevy's RCAS.
    let hitMin = mn4 / (4.0 * mx4);
    let hitMax = (peakC.x - mx4) / (peakC.y + 4.0 * mn4);
    let lobeRGB = max(-hitMin, hitMax);
    let lobe = max(-FSR_RCAS_LIMIT, min(0.0, max(lobeRGB.r, max(lobeRGB.g, lobeRGB.b)))) * sharpness;
    var rgb = (lobe * b + lobe * d + lobe * f + lobe * h + e.rgb) / (4.0 * lobe + 1.0);
    if settings.debug > 0.5 {
        rgb = mix(rgb, vec3(1.0, 0.0, 0.0), 0.6 * wet);
    }
    return vec4<f32>(rgb, e.w);
}
