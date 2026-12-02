// Full-screen triangle; read the retained RGBA8 target without CPU transfer.
@group(0) @binding(0) var frame: texture_2d<f32>;
struct Hud {
    header: vec4<u32>,
    glyphs: array<vec4<u32>,8>,
}
@group(0) @binding(1) var<uniform> hud: Hud;

fn composed(p:vec4<f32>) -> vec4<f32> {
    let c=textureLoad(frame,vec2<i32>(p.xy),0);
    if hud.header.x==0u { return c; }
    let dims=textureDimensions(frame,0);
    let scale=clamp(min(dims.x,dims.y)/200u,1u,4u);
    let xy=vec2<u32>(p.xy);
    let origin=vec2<u32>(8u,8u);
    if any(xy<origin) { return c; }
    let q=(xy-origin)/scale;
    if q.x>=84u || q.y>=18u { return c; }
    if q.x>=2u && q.x<82u && q.y>=2u && q.y<16u {
        let cell=(q-vec2<u32>(2u,2u));
        let index=(cell.y/7u)*16u+cell.x/5u;
        let x=cell.x%5u;
        let y=cell.y%7u;
        if x<4u && y<6u {
            let bits=hud.glyphs[index/4u][index%4u];
            if ((bits>>(y*4u+x))&1u)!=0u {
                return vec4<f32>(0.85,1.0,0.90,1.0);
            }
        }
    }
    return vec4<f32>(0.04,0.06,0.08,1.0);
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var positions = array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0),vec2<f32>(3.0,-1.0),vec2<f32>(-1.0,3.0));
    return vec4<f32>(positions[i],0.0,1.0);
}
@fragment
fn fs_unorm(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    return composed(p);
}
fn srgb_to_linear(x:vec3<f32>) -> vec3<f32> {
    return select(pow((x+vec3<f32>(0.055))/1.055,vec3<f32>(2.4)),
        x/12.92,x<=vec3<f32>(0.04045));
}
@fragment
fn fs_srgb(@builtin(position) p:vec4<f32>) -> @location(0) vec4<f32> {
    let c=composed(p);
    // Attachment conversion restores the existing engine's encoded RGB.
    return vec4<f32>(srgb_to_linear(c.rgb),c.a);
}
