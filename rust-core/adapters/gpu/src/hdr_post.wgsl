// Single bounded GPU bloom gather and Reinhard tone map.
// No intermediate blur pyramid: nine bright-pass samples at radius 3.
@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> post: vec4<f32>;
struct SkyRays{forward:vec4<f32>,right:vec4<f32>,up:vec4<f32>,size:vec4<f32>}
@group(0) @binding(2) var<uniform> rays:SkyRays;
@vertex
fn vs_fullscreen(@builtin(vertex_index) index:u32)->@builtin(position) vec4<f32>{
    var p=array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0),vec2<f32>(3.0,-1.0),vec2<f32>(-1.0,3.0));
    return vec4<f32>(p[index],0.0,1.0);
}
fn encode(c:vec3<f32>)->vec3<f32>{
    return select(c*12.92,1.055*pow(c,vec3<f32>(1.0/2.4))-vec3<f32>(0.055),c>vec3<f32>(0.0031308));
}
@fragment
fn fs_sky(@builtin(position) pos:vec4<f32>)->@location(0) vec4<f32>{
    let ndc=vec2<f32>(pos.x/rays.size.x*2.0-1.0,1.0-pos.y/rays.size.y*2.0);
    let direction=rays.forward.xyz+rays.right.xyz*ndc.x+rays.up.xyz*ndc.y;
    let ray=direction*inverseSqrt(max(dot(direction,direction),1e-12));
    let sky=vec3<f32>(0.36,0.53,0.85);
    let ground=vec3<f32>(0.12,0.09,0.07);
    return vec4<f32>(mix(ground,sky,clamp(ray.y*0.5+0.5,0.0,1.0)),1.0);
}
@fragment
fn fs_post(@builtin(position) pos:vec4<f32>)->@location(0) vec4<f32>{
    let dims=vec2<i32>(textureDimensions(hdr,0));
    let pixel=vec2<i32>(pos.xy);
    let base=textureLoad(hdr,pixel,0);
    var glow=vec3<f32>(0.0);
    if post.y>0.0{
        for(var y=-1;y<=1;y=y+1){
            for(var x=-1;x<=1;x=x+1){
                let p=clamp(pixel+vec2<i32>(x,y)*3,vec2<i32>(0),dims-vec2<i32>(1));
                let c=max(textureLoad(hdr,p,0).rgb,vec3<f32>(0.0));
                let peak=max(c.r,max(c.g,c.b));
                glow+=c*max(peak-post.z,0.0)/max(peak,1e-5);
            }
        }
    }
    let radiance=max((base.rgb+glow*(post.y/9.0))*post.x,vec3<f32>(0.0));
    let mapped=radiance/(vec3<f32>(1.0)+radiance);
    return vec4<f32>(encode(mapped),base.a);
}
