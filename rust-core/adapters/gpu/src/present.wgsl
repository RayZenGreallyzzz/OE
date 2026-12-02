// Full-screen triangle; read the retained RGBA8 target without CPU transfer.
@group(0) @binding(0) var frame: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var positions = array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0),vec2<f32>(3.0,-1.0),vec2<f32>(-1.0,3.0));
    return vec4<f32>(positions[i],0.0,1.0);
}
@fragment
fn fs_unorm(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(frame,vec2<i32>(p.xy),0);
}
fn srgb_to_linear(x:vec3<f32>) -> vec3<f32> {
    return select(pow((x+vec3<f32>(0.055))/1.055,vec3<f32>(2.4)),
        x/12.92,x<=vec3<f32>(0.04045));
}
@fragment
fn fs_srgb(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    let c=textureLoad(frame,vec2<i32>(p.xy),0);
    // Attachment conversion restores the existing engine's encoded RGB.
    return vec4<f32>(srgb_to_linear(c.rgb),c.a);
}
