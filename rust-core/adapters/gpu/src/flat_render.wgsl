struct DrawParams {
    mvp: mat4x4<f32>,
    color: vec4<f32>,
}
@group(0) @binding(0) var<uniform> params: DrawParams;
@group(0) @binding(1) var tex: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>) -> VertexOut {
    var result: VertexOut;
    result.position = params.mvp * vec4<f32>(position, 1.0);
    result.uv = uv;
    return result;
}
@fragment
fn fs_main(fragment: VertexOut) -> @location(0) vec4<f32> {
    // Match CPU Texture::sample: nearest on [0, size-1], top-left origin.
    let dims = textureDimensions(tex, 0);
    let xy = vec2<i32>(floor(clamp(fragment.uv, vec2<f32>(0.0), vec2<f32>(1.0))
        * vec2<f32>(dims - vec2<u32>(1u)) + vec2<f32>(0.5)));
    let texel = vec4<u32>(round(textureLoad(tex, xy, 0) * 255.0));
    let tint = vec4<u32>(round(params.color * 255.0));
    // Match CPU integer truncation, not round-to-nearest UNORM modulation.
    return vec4<f32>((texel * tint) / vec4<u32>(255u)) / 255.0;
}
