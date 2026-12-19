// MIT License
//
// Copyright (c) 2021 Vladyslav Batyrenko
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

// Editor compositor for software adapters. Uses the bevy_egui 0.38
// pipeline layout, vertex attributes and premultiplied blending convention.
// The camera target and plan thumbnails have white vertex colour. Their
// linear samples can be composited directly, avoiding six per-pixel powers.
struct Fragment {
    @builtin(position) clip: vec4f,
    @location(0) tint: vec4f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) first: vec4f,
    @location(3) @interpolate(flat) flat_linear: vec3f,
}

@group(0) @binding(0) var<uniform> viewport: vec4f;

@vertex
fn vs_main(@location(0) at: vec2f, @location(1) uv: vec2f, @location(2) tint: vec4f) -> Fragment {
    return Fragment(vec4f(at * viewport.xy + viewport.zw, 0.0, 1.0), tint, uv, tint, linear(tint.rgb));
}

#ifdef BINDLESS
struct Page { index: u32 }
var<push_constant> page: Page;
@group(1) @binding(0) var atlas: binding_array<texture_2d<f32>>;
@group(1) @binding(1) var filters: binding_array<sampler>;
#else
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var filtering: sampler;
#endif

fn srgb(rgb: vec3f) -> vec3f {
    let curve = 1.055 * pow(rgb, vec3f(1.0 / 2.4)) - 0.055;
    return select(curve, rgb * 12.92, rgb < vec3f(0.0031308));
}

fn linear(rgb: vec3f) -> vec3f {
    let curve = pow((rgb + 0.055) / 1.055, vec3f(2.4));
    return select(curve, rgb / 12.92, rgb < vec3f(0.04045));
}

@fragment
fn fs_main(f: Fragment) -> @location(0) vec4f {
    // WHITE_UV is egui's solid texel. Large panels, floors and furniture
    // footprints reuse a single linear colour across the triangle. Retain
    // sRGB interpolation for anti-aliased edges and graduated fills.
    if all(f.uv == vec2f(0.0)) {
        if all(f.tint == f.first) {
            return vec4f(f.flat_linear, f.tint.a);
        }
        return vec4f(linear(f.tint.rgb), f.tint.a);
    }
#ifdef BINDLESS
    let pixel = textureSampleLevel(atlas[page.index], filters[page.index], f.uv, 0.);
#else
    let pixel = textureSampleLevel(image, filtering, f.uv, 0.);
#endif
    let covered = pixel.rgb * pixel.a;
    let opacity = pixel.a * f.tint.a;
    if all(f.tint.rgb == vec3f(1.0)) {
        return vec4f(covered, opacity);
    }
    // Solid primitives sample the white texel. Text and tinted images
    // retain egui's sRGB multiplication, including partially covered edges.
    if all(covered == vec3f(1.0)) {
        return vec4f(linear(f.tint.rgb), opacity);
    }
    return vec4f(linear(srgb(covered) * f.tint.rgb), opacity);
}
