struct DrawParams {
    mvp: mat4x4<f32>,
    color: vec4<f32>,
    model: mat4x4<f32>,
    light: vec4<f32>, // xyz: toward light; w: ambient (1 for unlit)
    pbr: vec4<f32>, // metallic, roughness, enabled, reserved
    eye: vec4<f32>,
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
fn safe_normal(v: vec3<f32>) -> vec3<f32> {
    return v * inverseSqrt(max(dot(v,v),1e-12));
}
fn srgb_decode(c: vec3<f32>) -> vec3<f32> {
    return select(c/12.92,pow((c+vec3<f32>(0.055))/1.055,vec3<f32>(2.4)),c>vec3<f32>(0.04045));
}
fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let v=clamp(c,vec3<f32>(0.0),vec3<f32>(1.0));
    return select(v*12.92,1.055*pow(v,vec3<f32>(1.0/2.4))-vec3<f32>(0.055),v>vec3<f32>(0.0031308));
}
fn smith_schlick(n: f32,k: f32) -> f32 {
    return n/max(n*(1.0-k)+k,1e-5);
}
// Direct GGX / Schlick Fresnel / Smith approximation; one white light.
// Ambient is an artistic diffuse term, not environment lighting.
fn shade_pbr(base: vec3<f32>,normal: vec3<f32>,world: vec3<f32>) -> vec3<f32> {
    let albedo=srgb_decode(base);
    let metal=params.pbr.x;
    let rough=clamp(params.pbr.y,0.08,1.0);
    let v=safe_normal(params.eye.xyz-world);
    let l=params.light.xyz;
    let h=safe_normal(v+l);
    let nl=max(dot(normal,l),0.0);
    let nv=max(dot(normal,v),0.0);
    let nh=max(dot(normal,h),0.0);
    let vh=clamp(dot(v,h),0.0,1.0);
    let a=rough*rough;
    let a2=a*a;
    let d=nh*nh*(a2-1.0)+1.0;
    let distribution=a2/max(3.14159265*d*d,1e-8);
    let k=(rough+1.0)*(rough+1.0)/8.0;
    let geometry=smith_schlick(nv,k)*smith_schlick(nl,k);
    let f0=mix(vec3<f32>(0.04),albedo,metal);
    let fresnel=f0+(vec3<f32>(1.0)-f0)*pow(1.0-vh,5.0);
    let specular=distribution*geometry*fresnel/max(4.0*nl*nv,1e-5);
    let diffuse=(vec3<f32>(1.0)-fresnel)*(1.0-metal)*albedo/3.14159265;
    let linear=(diffuse+specular)*nl*2.0+albedo*(1.0-metal)*params.light.w;
    return srgb_encode(linear);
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
    if params.pbr.z > 0.5 {
        return vec4<f32>(shade_pbr(base.rgb,safe_normal(n),fragment.world),1.0);
    }
    return vec4<f32>(base.rgb * shade,1.0);
}
