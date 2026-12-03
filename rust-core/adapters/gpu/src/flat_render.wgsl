struct DrawParams {
    mvp: mat4x4<f32>,
    color: vec4<f32>,
    model: mat4x4<f32>,
    light: vec4<f32>, // xyz: toward light; w: ambient (1 for unlit)
}
@group(0) @binding(0) var<uniform> params: DrawParams;
@group(0) @binding(1) var tex: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec3<f32>,
}
@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>) -> VertexOut {
    var result: VertexOut;
    result.position = params.mvp * vec4<f32>(position, 1.0);
    result.uv = uv;
    result.world = (params.model * vec4<f32>(position, 1.0)).xyz;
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
    let rgba = (texel * tint) / vec4<u32>(255u);
    let base = vec4<f32>(rgba) / 255.0;
    // Screen Y increases downwards. Reverse the cross product to obtain
    // a geometric normal facing the viewer, including for back faces.
    // Derivatives are evaluated unconditionally for uniform control flow.
    let n = cross(dpdy(fragment.world), dpdx(fragment.world));
    let len2 = dot(n,n);
    var diffuse = 0.0;
    if len2 > 1e-30 && len2 < 1e30 {
        diffuse = clamp(dot(n * inverseSqrt(len2), params.light.xyz), 0.0, 1.0);
    }
    let shade = params.light.w + (1.0 - params.light.w) * diffuse;
    // Opaque snapshots always contain alpha=255. Opt-in cutout snapshots
    // discard after derivative evaluation and write opaque surviving pixels.
    if rgba.a < 128u { discard; }
    return vec4<f32>(base.rgb * shade,1.0);
}
