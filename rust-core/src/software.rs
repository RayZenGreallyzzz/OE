//! Reference CPU triangle rasterizer with homogeneous clipping and depth.
//! Opaque RGBA8 by default, optional alpha cutout; no lighting, blending, culling, or MSAA.
use crate::{assets::{AlphaMode,Assets,Texture},budget::{Budget,Reservation},math::{Mat4,Vec2,Vec3},render::Draw};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum RasterError{Dimensions,Budget,Allocation,MissingAsset,TriangleLimit}
pub struct Frame{width:u32,height:u32,rgba:Vec<u8>,depth:Vec<f32>,linear_filter:bool,_reservation:Reservation}
#[derive(Clone,Copy)]
struct Clip{p:[f32;4],uv:Vec2,normal:Vec3}
#[derive(Clone,Copy)]
struct Screen{x:f32,y:f32,z:f32,inv_w:f32,uv:Vec2,normal:Vec3}
impl Frame{
    pub fn new(width:u32,height:u32,budget:&Budget)->Result<Self,RasterError>{
        if width==0||height==0{return Err(RasterError::Dimensions);}
        let n=(width as usize).checked_mul(height as usize).ok_or(RasterError::Dimensions)?;
        let bytes=n.checked_mul(8).ok_or(RasterError::Dimensions)?;
        let reservation=budget.reserve(bytes).map_err(|_|RasterError::Budget)?;
        let mut rgba=Vec::new();rgba.try_reserve_exact(n*4).map_err(|_|RasterError::Allocation)?;rgba.resize(n*4,0);
        let mut depth=Vec::new();depth.try_reserve_exact(n).map_err(|_|RasterError::Allocation)?;depth.resize(n,f32::INFINITY);
        Ok(Self{width,height,rgba,depth,linear_filter:false,_reservation:reservation})
    }
    pub fn set_linear_filter(&mut self,enabled:bool){self.linear_filter=enabled;}
    pub fn width(&self)->u32{self.width}
    pub fn height(&self)->u32{self.height}
    pub fn rgba(&self)->&[u8]{&self.rgba}
    pub fn clear(&mut self,color:[u8;4]){
        for pixel in self.rgba.chunks_exact_mut(4){pixel.copy_from_slice(&color);}
        self.depth.fill(f32::INFINITY);
    }
    /// Preflights assets and triangle count before mutating the framebuffer.
    pub fn draw(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,max_triangles:usize)->Result<(),RasterError>{
        self.draw_impl(assets,draws,vp,max_triangles,false,None)
    }
    /// Optional binary alpha cutout for sprite/scene previews. Pixels below
    /// 128 alpha write neither color nor depth. Other pixels are opaque.
    /// The original draw API keeps its exact historical behavior.
    pub fn draw_cutout(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,max_triangles:usize)->Result<(),RasterError>{
        self.draw_impl(assets,draws,vp,max_triangles,true,None)
    }
    /// Smooth lit scene preview, using the same per-fragment lighting as
    /// the resource preview. Legacy unlit reference methods are unchanged.
    pub fn draw_cutout_lit(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,max_triangles:usize,light:Vec3)->Result<(),RasterError>{
        self.draw_impl(assets,draws,vp,max_triangles,true,Some(light.normalized().ok_or(RasterError::Dimensions)?))
    }
    fn draw_impl(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,max_triangles:usize,cutout:bool,light:Option<Vec3>)->Result<(),RasterError>{
        let mut total=0usize;
        for d in draws{
            let mesh=assets.mesh(d.mesh).ok_or(RasterError::MissingAsset)?;
            let material=assets.material(d.material).ok_or(RasterError::MissingAsset)?;
            if material.texture.is_some_and(|id|assets.texture(id).is_none()){return Err(RasterError::MissingAsset);}
            total=total.checked_add(mesh.indices().len()/3).ok_or(RasterError::TriangleLimit)?;
            if total>max_triangles{return Err(RasterError::TriangleLimit);}
        }
        for d in draws{
            let mesh=assets.mesh(d.mesh).expect("preflight");
            let material=assets.material(d.material).expect("preflight");
            let texture=material.texture.and_then(|id|assets.texture(id));
            let m=vp*d.model;
            if !mesh.bounds().visible(m){continue;}
            for indices in mesh.indices().chunks_exact(3){
                let vertices:[crate::assets::Vertex;3]=std::array::from_fn(|i|mesh.vertices()[indices[i] as usize]);
                let normal=(vertices[1].position-vertices[0].position).cross(vertices[2].position-vertices[0].position).normalized().unwrap_or(Vec3::ZERO);
                let input=vertices.map(|v|{
                    let n=if light.is_some(){d.model.transform_normal(v.normal.normalized().unwrap_or(normal))}else{Vec3::ZERO};
                    Clip{p:m.transform([v.position.x,v.position.y,v.position.z,1.]),uv:v.uv,normal:n}
                });
                let (polygon,count)=clip_triangle(input);
                let polygon=&polygon[..count];
                for i in 1..polygon.len().saturating_sub(1){
                    let Some(a)=self.screen(polygon[0]) else{continue;};
                    let Some(b)=self.screen(polygon[i]) else{continue;};
                    let Some(c)=self.screen(polygon[i+1]) else{continue;};
                    self.raster(a,b,c,material.color,texture,cutout,assets.alpha_mode(d.material),light);
                }
            }
        }
        Ok(())
    }
    /// Solid, depth-tested reference preview of validated imported geometry.
    /// Does not copy or decimate the mesh. Lighting is face-normal based.
    pub fn draw_mesh_preview(&mut self,vertices:&[crate::assets::Vertex],indices:&[u32],
        m:Mat4,light:crate::math::Vec3,color:[u8;4],max_triangles:usize)->Result<(),RasterError>{
        self.draw_mesh_preview_material(vertices,indices,m,light,color,None,AlphaMode::Opaque,max_triangles)
    }
    pub fn draw_mesh_preview_material(&mut self,vertices:&[crate::assets::Vertex],indices:&[u32],
        m:Mat4,light:crate::math::Vec3,color:[u8;4],texture:Option<&Texture>,alpha:AlphaMode,max_triangles:usize)->Result<(),RasterError>{
        if indices.len()%3!=0||indices.len()/3>max_triangles{return Err(RasterError::TriangleLimit);}
        if indices.iter().any(|&i|i as usize>=vertices.len()){return Err(RasterError::MissingAsset);}
        let light=light.normalized().ok_or(RasterError::Dimensions)?;
        for tri in indices.chunks_exact(3){
            let a=vertices[tri[0] as usize];let b=vertices[tri[1] as usize];let c=vertices[tri[2] as usize];
            let Some(n)=(b.position-a.position).cross(c.position-a.position).normalized()else{continue;};
            let input=[a,b,c].map(|v|Clip{p:m.transform([v.position.x,v.position.y,v.position.z,1.]),uv:v.uv,normal:v.normal.normalized().unwrap_or(n)});
            let (polygon,count)=clip_triangle(input);
            for i in 1..count.saturating_sub(1){
                let (Some(a),Some(b),Some(c))=(self.screen(polygon[0]),self.screen(polygon[i]),self.screen(polygon[i+1]))else{continue;};
                self.raster(a,b,c,color,texture,true,alpha,Some(light));
            }
        }
        Ok(())
    }
    fn screen(&self,v:Clip)->Option<Screen>{
        if v.p[3]<=0.{return None;}
        let inv_w=1./v.p[3];
        let x=(v.p[0]*inv_w*0.5+0.5)*self.width as f32;
        let y=(0.5-v.p[1]*inv_w*0.5)*self.height as f32;
        let z=v.p[2]*inv_w;
        if ![x,y,z,inv_w].iter().all(|v|v.is_finite()){return None;}
        Some(Screen{x,y,z,inv_w,uv:v.uv,normal:v.normal})
    }
    fn raster(&mut self,a:Screen,b:Screen,c:Screen,color:[u8;4],texture:Option<&Texture>,cutout:bool,alpha:AlphaMode,light:Option<Vec3>){
        let area=edge(a,b,c.x,c.y);
        if !area.is_finite()||area.abs()<1e-8{return;}
        let min_x=a.x.min(b.x).min(c.x).floor().max(0.) as u32;
        let min_y=a.y.min(b.y).min(c.y).floor().max(0.) as u32;
        let max_x=(a.x.max(b.x).max(c.x).ceil() as u32).min(self.width);
        let max_y=(a.y.max(b.y).max(c.y).ceil() as u32).min(self.height);
        for y in min_y..max_y{for x in min_x..max_x{
            let (px,py)=(x as f32+0.5,y as f32+0.5);
            let (u,v,w)=(edge(b,c,px,py)/area,edge(c,a,px,py)/area,edge(a,b,px,py)/area);
            if u<0.||v<0.||w<0.{continue;}
            let z=u*a.z+v*b.z+w*c.z;
            let i=y as usize*self.width as usize+x as usize;
            if !(0.0..=1.0).contains(&z)||z>=self.depth[i]{continue;}
            let mut rgba=color;
            if let Some(t)=texture{
                let (u,v,w)=(u*a.inv_w,v*b.inv_w,w*c.inv_w);
                let denom=u+v+w;
                if !denom.is_finite()||denom<=0.{continue;}
                let uv=(a.uv*u+b.uv*v+c.uv*w)*(1./denom);
                let tex=if self.linear_filter{
                    // Perspective-correct one-pixel footprint. Mip levels
                    // affect filtering only, never source geometry or level 0.
                    let at=|x:f32,y:f32|{
                        let u=edge(b,c,x,y)/area*a.inv_w;
                        let v=edge(c,a,x,y)/area*b.inv_w;
                        let w=edge(a,b,x,y)/area*c.inv_w;
                        let d=u+v+w;
                        if d.is_finite()&&d>0.{(a.uv*u+b.uv*v+c.uv*w)*(1./d)}else{uv}
                    };
                    if t.mip_count()>1{t.sample_filtered(uv,at(px+1.,py)-uv,at(px,py+1.)-uv)}
                    else{t.sample_linear(uv)}
                }else{t.sample(uv)};
                for j in 0..4{rgba[j]=(u16::from(rgba[j])*u16::from(tex[j])/255) as u8;}
            }
            if let Some(light)=light{
                let n=(a.normal*(u*a.inv_w)+b.normal*(v*b.inv_w)+c.normal*(w*c.inv_w)).normalized().unwrap_or(Vec3::ZERO);
                // Directional key plus hemisphere fill, evaluated per pixel
                // in linear light. Keep source texture color in sRGB.
                let gain=(0.50+0.18*n.y+0.48*n.dot(light).max(0.)).clamp(0.,1.2);
                for value in &mut rgba[..3]{
                    let x=f32::from(*value)/255.;
                    let linear=if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)};
                    let x=(linear*gain).clamp(0.,1.);
                    let srgb=if x<=0.0031308{x*12.92}else{1.055*x.powf(1./2.4)-0.055};
                    *value=(srgb*255.).round() as u8;
                }
            }
            if cutout{if alpha!=AlphaMode::Opaque&&rgba[3]<128{continue;}rgba[3]=255;}
            self.depth[i]=z;
            self.rgba[i*4..i*4+4].copy_from_slice(&rgba);
        }}
    }
}
fn edge(a:Screen,b:Screen,x:f32,y:f32)->f32{(b.x-a.x)*(y-a.y)-(b.y-a.y)*(x-a.x)}
fn distance(v:Clip,plane:usize)->f32{
    let [x,y,z,w]=v.p;
    match plane{0=>x+w,1=>w-x,2=>y+w,3=>w-y,4=>z,5=>w-z,_=>w-1e-6}
}
// A convex triangle gains at most one vertex per clipping plane.
// Fixed stack storage avoids two heap allocations per submitted triangle.
fn clip_triangle(input:[Clip;3])->([Clip;12],usize){
    let mut polygon=[input[0];12];
    let mut next=polygon;
    if input.iter().any(|v|!v.p.iter().all(|x|x.is_finite())){return (polygon,0);}
    polygon[..3].copy_from_slice(&input);
    let mut count=3;
    for plane in 0..7{
        if count==0{break;}
        let mut len=0;
        let mut prev=polygon[count-1];let mut pd=distance(prev,plane);
        for &curr in &polygon[..count]{
            let cd=distance(curr,plane);
            if (pd>=0.)!=(cd>=0.){
                let t=pd/(pd-cd);
                if len>=next.len(){return (polygon,0);}
                next[len]=Clip{p:std::array::from_fn(|i|prev.p[i]+(curr.p[i]-prev.p[i])*t),
                    uv:prev.uv+(curr.uv-prev.uv)*t,normal:prev.normal+(curr.normal-prev.normal)*t};len+=1;
            }
            if cd>=0.{
                if len>=next.len(){return (polygon,0);}
                next[len]=curr;len+=1;
            }
            prev=curr;pd=cd;
        }
        std::mem::swap(&mut polygon,&mut next);count=len;
    }
    (polygon,count)
}

#[cfg(test)]
mod cutout_tests{
    use super::*;
    use crate::{assets::{quad,Material,TextureId},render::{MeshId,MaterialId},math::{Transform,Vec3},ecs::World};
    #[test]
    fn clipped_triangle_uses_bounded_polygon(){
        let v=|x,y,z|Clip{p:[x,y,z,1.],uv:Vec2::new(0.,0.),normal:Vec3::ZERO};
        let (poly,n)=clip_triangle([v(-2.,-0.2,0.5),v(0.5,-0.2,0.5),v(0.,0.8,0.5)]);
        assert_eq!(n,4);
        assert!(poly[..n].iter().all(|p|p.p[0]>=-1.00001));
        assert_eq!(clip_triangle([v(2.,0.,0.5),v(3.,0.5,0.5),v(4.,-0.5,0.5)]).1,0);
    }
    #[test]
    fn transparent_pixels_do_not_write_depth_or_color(){
        let budget=Budget::new(1024*1024);
        let mut assets=Assets::new(budget.clone(),8);
        let (v,i)=quad();assets.add_mesh(MeshId(1),&v,&i).unwrap();
        assets.add_texture(TextureId(1),2,1,&[255,0,0,0,255,0,0,255]).unwrap();
        assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
        assets.add_material(MaterialId(2),Material{color:[0,255,0,255],texture:None}).unwrap();
        let mut world=World::new(2);
        for (z,material) in [(0.2,MaterialId(1)),(0.8,MaterialId(2))]{
            let e=world.spawn().unwrap();
            world.insert(e,Transform{translation:Vec3::new(0.,0.,z),..Transform::default()}).unwrap();
            world.insert(e,crate::render::Renderable{mesh:MeshId(1),material,visible:true}).unwrap();
        }
        let mut draws=Vec::new();crate::render::extract(&world,2,&mut draws);
        let mut frame=Frame::new(32,32,&budget).unwrap();
        frame.clear([0,0,0,255]);frame.draw_cutout(&assets,&draws,Transform::default().matrix(),4).unwrap();
        let pixel=|x:usize|&frame.rgba()[(16*32+x)*4..(16*32+x)*4+4];
        assert_eq!(pixel(12),[0,255,0,255]);assert_eq!(pixel(20),[255,0,0,255]);
    }
}

#[cfg(test)]
mod native_size_tests{
    use super::*;
    #[test]fn wide_frame_is_budget_limited_not_4096_limited(){
        let b=Budget::new(100_000);
        let frame=Frame::new(5000,2,&b).unwrap();
        assert_eq!((frame.width(),frame.height()),(5000,2));
        drop(frame);assert_eq!(b.used(),0);
        assert!(matches!(Frame::new(5000,3,&b),Err(RasterError::Budget)));
        assert!(Frame::new(u32::MAX,u32::MAX,&b).is_err());
    }
}

#[cfg(test)]
mod smooth_shading_tests{
    use super::*;
    use crate::assets::Vertex;
    #[test]fn imported_normals_vary_lighting_inside_one_triangle(){
        let b=Budget::new(1024*1024);
        let v=|x,y,normal|Vertex{position:Vec3::new(x,y,0.5),uv:Vec2::new(0.,0.),normal,tangent:[0.;4]};
        let verts=[v(-0.9,-0.9,Vec3::new(1.,0.,0.)),v(0.9,-0.9,Vec3::new(0.,0.,1.)),v(0.,0.9,Vec3::new(0.,0.,1.))];
        let mut frame=Frame::new(64,64,&b).unwrap();frame.clear([0,0,0,255]);
        frame.draw_mesh_preview_material(&verts,&[0,1,2],Mat4::IDENTITY,Vec3::new(0.,0.,1.),[180,180,180,255],None,AlphaMode::Opaque,1).unwrap();
        let left=frame.rgba()[(52*64+12)*4];let right=frame.rgba()[(52*64+51)*4];
        assert!(left>0&&right>left+15,"smooth gradient {left} -> {right}");
    }
}
