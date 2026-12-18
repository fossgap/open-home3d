// Dense walk preview. Lighting is baked at mesh vertices as long as the
// geometry and time of day are unchanged. The sky moves with the viewer.
struct View {
    clip: mat4x4f,
    eye: vec4f,
}
@group(0) @binding(0) var<uniform> camera: View;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var filtering: sampler;

@group(2) @binding(0) var shadow_map: texture_2d<f32>;
@group(2) @binding(1) var shadow_filter: sampler;

struct Vertex {
    @builtin(position) clip:vec4f,
    @location(0) colour:vec4f,
    @location(1) uv:vec2f,
    @location(2) floor_uv:vec2f,
}
@vertex
fn project(@location(0) point:vec3f,@location(1) colour:vec4f,@location(2) uv:vec2f,@location(3) floor_uv:vec2f) -> Vertex {
    let dome=colour.a==0.0;
    let pos=select(point,point+camera.eye.xyz,dome);
    let rgb=colour.rgb*colour.rgb;
    return Vertex(camera.clip*vec4f(pos,1.0),vec4f(rgb,select(colour.a,1.0,dome)),uv,floor_uv);
}
@fragment
fn solid(v:Vertex)->@location(0) vec4f {
    return v.colour;
}
@fragment
fn mapped(v:Vertex)->@location(0) vec4f {
    let tex=textureSample(image,filtering,v.uv);
    return vec4f(tex.rgb*tex.rgb*v.colour.rgb,v.colour.a);
}
@fragment
fn floor_colour(v:Vertex)->@location(0) vec4f {
    let tex=textureSample(image,filtering,v.uv);
    let shadow=textureSample(shadow_map,shadow_filter,v.floor_uv).a;
    return vec4f(tex.rgb*tex.rgb*v.colour.rgb*(1.0-shadow),1.0);
}
