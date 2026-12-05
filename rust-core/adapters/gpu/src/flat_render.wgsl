struct DrawParams {
    mvp: mat4x4<f32>,
    color: vec4<f32>,
    model: mat4x4<f32>,
    light: vec4<f32>, // xyz: toward light; w: ambient (1 for unlit)
    pbr: vec4<f32>, // metallic, roughness, enabled, reserved
    eye: vec4<f32>,
    light_mvp: mat4x4<f32>,
    alpha_mode: vec4<f32>, // mode, linear HDR, environment gain, emission
    detail:vec4<f32>, // emissive RGB factor, occlusion strength
    surface_detail:vec4<f32>, // normal scale, alpha cutoff
}
@group(0) @binding(0) var<uniform> params: DrawParams;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var shadow_depth: texture_depth_2d;
@group(0) @binding(3) var normal_tex: texture_2d<f32>;
@group(0) @binding(4) var mr_tex: texture_2d<f32>;
@group(0) @binding(5) var ao_tex: texture_2d<f32>;
@group(0) @binding(6) var emissive_tex: texture_2d<f32>;
@group(0) @binding(7) var env_spec: texture_2d<f32>;
@group(0) @binding(8) var env_diff: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) light_clip: vec4<f32>,
    @location(3) normal: vec3<f32>,
    @location(4) tangent:vec4<f32>,
}
@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) normal: vec3<f32>, @location(3) tangent:vec4<f32>) -> VertexOut {
    var result: VertexOut;
    result.position = params.mvp * vec4<f32>(position, 1.0);
    result.uv = uv;
    result.world = (params.model * vec4<f32>(position, 1.0)).xyz;
    result.light_clip = params.light_mvp * vec4<f32>(position,1.0);
    let a=params.model[0].xyz;let b=params.model[1].xyz;let c=params.model[2].xyz;
    let x=cross(b,c);let y=cross(c,a);let z=cross(a,b);
    let det=dot(a,x);
    result.normal=safe_normal((x*normal.x+y*normal.y+z*normal.z)*sign(det));
    let t=a*tangent.x+b*tangent.y+c*tangent.z;
    result.tangent=vec4<f32>(safe_normal(t-result.normal*dot(result.normal,t)),tangent.w*sign(det));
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
// Equirectangular linear HDR, wrap longitude and clamp latitude.
fn env_level(t:texture_2d<f32>,dir:vec3<f32>,level:i32)->vec3<f32>{
    let d=safe_normal(dir);
    let uv=vec2<f32>(atan2(d.z,d.x)/6.283185307+0.5,acos(clamp(d.y,-1.0,1.0))/3.141592654);
    let size=vec2<i32>(textureDimensions(t,level));
    let pos=uv*vec2<f32>(size)-vec2<f32>(0.5);
    let p=vec2<i32>(floor(pos));let f=fract(pos);
    let x0=((p.x%size.x)+size.x)%size.x;let x1=(x0+1)%size.x;
    let y0=clamp(p.y,0,size.y-1);let y1=clamp(p.y+1,0,size.y-1);
    let a=mix(textureLoad(t,vec2<i32>(x0,y0),level).rgb,textureLoad(t,vec2<i32>(x1,y0),level).rgb,f.x);
    let b=mix(textureLoad(t,vec2<i32>(x0,y1),level).rgb,textureLoad(t,vec2<i32>(x1,y1),level).rgb,f.x);
    return mix(a,b,f.y);
}
fn env_reflection(dir:vec3<f32>,rough:f32)->vec3<f32>{
    let lod=rough*f32(textureNumLevels(env_spec)-1u);
    let a=i32(floor(lod));let b=min(a+1,i32(textureNumLevels(env_spec))-1);
    return mix(env_level(env_spec,dir,a),env_level(env_spec,dir,b),fract(lod));
}
fn shade_pbr(base: vec3<f32>,normal: vec3<f32>,world: vec3<f32>,visibility: f32,mr:vec2<f32>,ao:f32,emission:vec3<f32>) -> vec3<f32> {
    let albedo=srgb_decode(base);
    let metal=params.pbr.x*mr.x;
    let rough=clamp(params.pbr.y*mr.y,0.08,1.0);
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
    var linear=(diffuse+specular)*nl*2.0*visibility+albedo*(1.0-metal)*params.light.w*ao+emission;
    if params.alpha_mode.y>0.5 {
        // Analytic hemispherical environment, not a captured cubemap/IBL.
        let sky=vec3<f32>(0.36,0.53,0.85);
        let ground=vec3<f32>(0.12,0.09,0.07);
        let r=reflect(-v,normal);
        let reflected=mix(ground,sky,clamp(r.y*0.5+0.5,0.0,1.0));
        let smooth_env=mix(reflected,(sky+ground)*0.5,rough*rough);
        let edge_f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-nv,5.0);
        let hemisphere=mix(ground,sky,clamp(normal.y*0.5+0.5,0.0,1.0));
        if params.surface_detail.z>0.5 {
            // Prefiltered GGX reflection with analytic split-sum BRDF fit.
            let c0=vec4<f32>(-1.0,-0.0275,-0.572,0.022);
            let c1=vec4<f32>(1.0,0.0425,1.04,-0.04);
            let q=rough*c0+c1;
            let a004=min(q.x*q.x,exp2(-9.28*nv))*q.x+q.y;
            let ab=vec2<f32>(-1.04,1.04)*a004+q.zw;
            let indirect_spec=env_reflection(r,rough)*max(f0*ab.x+vec3<f32>(ab.y),vec3<f32>(0.0));
            let indirect_diff=env_level(env_diff,normal,0)*albedo*(1.0-metal)*(vec3<f32>(1.0)-edge_f);
            linear+=params.alpha_mode.z*(indirect_spec+indirect_diff)*ao;
        }else{
            linear+=params.alpha_mode.z*(smooth_env*edge_f+hemisphere*albedo*(1.0-metal)*0.35)*ao;
        }
        linear+=albedo*params.alpha_mode.w;
        return max(linear,vec3<f32>(0.0));
    }
    return srgb_encode(linear);
}
// One-mip legacy assets keep exact nearest filtering. Full-quality
// assets carry their original level zero and generated mip levels.
fn bilinear_level(t:texture_2d<f32>,uv:vec2<f32>,level:u32)->vec4<f32>{
    let dims=vec2<i32>(textureDimensions(t,i32(level)));
    let xy=clamp(uv,vec2<f32>(0.0),vec2<f32>(1.0))*vec2<f32>(dims-vec2<i32>(1));
    let p=vec2<i32>(floor(xy));let q=min(p+vec2<i32>(1),dims-vec2<i32>(1));
    let f=fract(xy);
    let a=mix(textureLoad(t,p,i32(level)),textureLoad(t,vec2<i32>(q.x,p.y),i32(level)),f.x);
    let b=mix(textureLoad(t,vec2<i32>(p.x,q.y),i32(level)),textureLoad(t,q,i32(level)),f.x);
    return mix(a,b,f.y);
}
fn filtered_texel(t:texture_2d<f32>,uv:vec2<f32>,du:vec2<f32>,dv:vec2<f32>)->vec4<f32>{
    let dims=textureDimensions(t,0);let levels=textureNumLevels(t);
    if levels==1u{
        let xy=vec2<i32>(floor(clamp(uv,vec2<f32>(0.0),vec2<f32>(1.0))*vec2<f32>(dims-vec2<u32>(1u))+vec2<f32>(0.5)));
        return textureLoad(t,xy,0);
    }
    let scale=vec2<f32>(dims);
    let dx=du*scale;let dy=dv*scale;
    // Principal axes of the screen-to-texture Jacobian.
    let xx=dot(dx,dx);let yy=dot(dy,dy);let xy=dot(dx,dy);
    let d=sqrt(max(0.0,(xx-yy)*(xx-yy)+4.0*xy*xy));
    let major=sqrt(max(0.0,0.5*(xx+yy+d)));
    let minor=sqrt(max(0.0,0.5*(xx+yy-d)));
    var axis=vec2<f32>(1.0,0.0);
    if abs(xy)>1e-10 {axis=normalize(vec2<f32>(xy,0.5*(yy-xx+d)));}
    else if yy>xx {axis=vec2<f32>(0.0,1.0);}
    let span=du*axis.x+dv*axis.y;
    let footprint=max(1.0,max(minor,major/8.0));
    let taps=u32(clamp(ceil(major/footprint),1.0,8.0));
    let lod=clamp(log2(footprint),0.0,f32(levels-1u));
    let a=u32(floor(lod));let b=min(a+1u,levels-1u);
    var sum=vec4<f32>(0.0);
    for(var i=0u;i<taps;i=i+1u){
        let p=uv+span*((f32(i)+0.5)/f32(taps)-0.5);
        sum+=mix(bilinear_level(t,p,a),bilinear_level(t,p,b),fract(lod));
    }
    return sum/f32(taps);
}
@fragment
fn fs_main(fragment: VertexOut) -> @location(0) vec4<f32> {
    let du=dpdx(fragment.uv);
    let dv=dpdy(fragment.uv);
    let texel = vec4<u32>(round(filtered_texel(tex,fragment.uv,du,dv) * 255.0));
    let tint = vec4<u32>(round(params.color * 255.0));
    // Match CPU integer truncation, not round-to-nearest UNORM modulation.
    let rgba = (texel * tint) / vec4<u32>(255u);
    let base = vec4<f32>(rgba) / 255.0;
    // Screen Y increases downwards. Reverse the cross product to obtain
    // a geometric normal facing the viewer, including for back faces.
    // Derivatives are evaluated unconditionally for uniform control flow.
    let dx=dpdx(fragment.world);
    let dy=dpdy(fragment.world);
    let geometric = cross(dy,dx);
    var n=geometric;
    if dot(fragment.normal,fragment.normal)>1e-12 {n=safe_normal(fragment.normal);if dot(n,geometric)<0.0 {n=-n;}}
    var mapped=safe_normal(n);
    let det=du.x*dv.y-du.y*dv.x;
    let flags=u32(params.eye.w);
    if (flags & 1u)!=0u && dot(n,n)>1e-30 {
        var t=vec3<f32>(0.0);
        var b=vec3<f32>(0.0);
        if abs(fragment.tangent.w)>0.5 && dot(fragment.tangent.xyz,fragment.tangent.xyz)>1e-8 {
            t=safe_normal(fragment.tangent.xyz-mapped*dot(mapped,fragment.tangent.xyz));
            let facing=select(-1.0,1.0,dot(fragment.normal,mapped)>=0.0);
            b=cross(mapped,t)*sign(fragment.tangent.w)*facing;
        }else if abs(det)>1e-12 {
            let tangent=(dx*dv.y-dy*du.y)/det;
            let bitangent=(dy*du.x-dx*dv.x)/det;
            t=safe_normal(tangent-mapped*dot(mapped,tangent));
            let b0=cross(mapped,t);
            b=b0*select(-1.0,1.0,dot(b0,bitangent)>=0.0);
        }
        let local=filtered_texel(normal_tex,fragment.uv,du,dv).rgb*2.0-vec3<f32>(1.0);
        let candidate=(t*local.x+b*local.y)*params.surface_detail.x+mapped*local.z;
        if dot(t,t)>0.5 && dot(candidate,candidate)>1e-8 {
            mapped=safe_normal(candidate);
        }
    }
    let len2 = dot(n,n);
    var diffuse = 0.0;
    if len2 > 1e-30 && len2 < 1e30 {
        diffuse = clamp(dot(n * inverseSqrt(len2), params.light.xyz), 0.0, 1.0);
    }
    let shade = params.light.w + (1.0 - params.light.w) * diffuse;
    // Opaque snapshots always contain alpha=255. Opt-in cutout snapshots
    // discard after derivative evaluation and write opaque surviving pixels.
    if params.alpha_mode.x==1.0 && base.a<params.surface_detail.y {discard;}
    if params.alpha_mode.x==2.0 && rgba.a==0u {discard;}
    let opacity=select(1.0,base.a,params.alpha_mode.x==2.0);
    if params.pbr.z > 0.5 {
        var mr=vec2<f32>(1.0);
        if (flags & 2u)!=0u {let data=filtered_texel(mr_tex,fragment.uv,du,dv);mr=vec2<f32>(data.b,data.g);}
        var ao=1.0;
        if (flags & 4u)!=0u {ao=mix(1.0,filtered_texel(ao_tex,fragment.uv,du,dv).r,params.detail.w);}
        var emission=params.detail.xyz;
        if (flags & 8u)!=0u {emission*=srgb_decode(filtered_texel(emissive_tex,fragment.uv,du,dv).rgb);}
        return vec4<f32>(shade_pbr(base.rgb,mapped,fragment.world,shadow_visibility(fragment.light_clip),mr,ao,emission),opacity);
    }
    return vec4<f32>(base.rgb * shade,opacity);
}

struct ShadowVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex
fn vs_shadow(@location(0) position:vec3<f32>, @location(1) uv:vec2<f32>) -> ShadowVertex {
    var result:ShadowVertex;
    result.position=params.light_mvp*vec4<f32>(position,1.0);
    result.uv=uv;
    return result;
}
@fragment
fn fs_shadow(input:ShadowVertex) {
    let a=u32(round(filtered_texel(tex,input.uv,dpdx(input.uv),dpdy(input.uv)).a*255.0));
    let tint=u32(round(params.color.a*255.0));
    if params.alpha_mode.x==1.0 && f32(a*tint/255u)/255.0<params.surface_detail.y {discard;}
}
fn shadow_visibility(clip:vec4<f32>) -> f32 {
    if params.pbr.w<0.5 || clip.w<=0.0 {return 1.0;}
    let ndc=clip.xyz/clip.w;
    if abs(ndc.x)>1.0 || abs(ndc.y)>1.0 || ndc.z<0.0 || ndc.z>1.0 {return 1.0;}
    let dims=vec2<i32>(textureDimensions(shadow_depth));
    let uv=vec2<f32>(ndc.x*0.5+0.5,0.5-ndc.y*0.5);
    let pixel=vec2<i32>(uv*vec2<f32>(dims));
    var lit=0.0;
    for(var y=-1;y<=1;y=y+1){
        for(var x=-1;x<=1;x=x+1){
            let p=clamp(pixel+vec2<i32>(x,y),vec2<i32>(0),dims-vec2<i32>(1));
            let depth=textureLoad(shadow_depth,p,0);
            lit=lit+select(0.0,1.0,ndc.z-0.0015<=depth);
        }
    }
    return lit/9.0;
}
