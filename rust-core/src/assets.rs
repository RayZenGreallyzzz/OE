//! Bounded in-memory mesh, RGBA8 texture and material store.
use crate::{budget::{Budget,Reservation},math::{Vec2,Vec3,Mat4},render::{MeshId,MaterialId}};
use std::{collections::HashMap,mem::size_of};
#[derive(Debug,Clone,Copy)]
pub struct Vertex {pub position:Vec3,pub uv:Vec2}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub struct TextureId(pub u64);
#[derive(Debug,Clone,Copy)]
pub struct Material {pub color:[u8;4],pub texture:Option<TextureId>}
/// Alpha mode for the opt-in scene renderer. Legacy opaque API remains strict.
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq)]
pub enum AlphaMode{Opaque,#[default] Mask,Blend}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum AssetError {Invalid,Duplicate,Capacity,Budget,Allocation,InUse}
/// Local axis-aligned bounds; conservative homogeneous clip-plane rejection.
#[derive(Debug,Clone,Copy)]
pub struct Bounds{pub min:Vec3,pub max:Vec3}
impl Bounds{
    pub fn visible(self,m:Mat4)->bool{
        let mut outside=0b111111u8;
        for x in [self.min.x,self.max.x]{for y in [self.min.y,self.max.y]{for z in [self.min.z,self.max.z]{
            let [x,y,z,w]=m.transform([x,y,z,1.]);
            if ![x,y,z,w].iter().all(|v|v.is_finite()){return true;}
            let mut mask=0u8;
            for (i,(v,limit)) in [(x,-w),(-x,-w),(y,-w),(-y,-w),(z,0.),(-z,-w)].into_iter().enumerate(){
                if v<limit{mask|=1<<i;}
            }
            outside &= mask;
            if outside==0{return true;}
        }}}
        outside==0
    }
}
pub struct Mesh {vertices:Vec<Vertex>,indices:Vec<u32>,bounds:Bounds,_reservation:Reservation}
impl Mesh{
    pub fn bounds(&self)->Bounds{self.bounds}
    pub fn vertices(&self)->&[Vertex]{&self.vertices}
    pub fn indices(&self)->&[u32]{&self.indices}
}
pub struct Texture {width:u32,height:u32,rgba:Vec<u8>,_reservation:Reservation}
impl Texture{
    pub fn width(&self)->u32{self.width}
    pub fn height(&self)->u32{self.height}
    pub fn rgba(&self)->&[u8]{&self.rgba}
    /// Bilinear clamp filtering, opt-in for higher quality preview.
    pub fn sample_linear(&self,uv:Vec2)->[u8;4]{
        let x=uv.x.clamp(0.,1.)*(self.width-1) as f32;
        let y=uv.y.clamp(0.,1.)*(self.height-1) as f32;
        let x0=x.floor() as usize;let y0=y.floor() as usize;
        let x1=(x0+1).min(self.width as usize-1);let y1=(y0+1).min(self.height as usize-1);
        let (u,v)=(x-x0 as f32,y-y0 as f32);
        let pixel=|x:usize,y:usize,c:usize|f32::from(self.rgba[(y*self.width as usize+x)*4+c]);
        std::array::from_fn(|c|{
            let a=pixel(x0,y0,c)*(1.-u)+pixel(x1,y0,c)*u;
            let b=pixel(x0,y1,c)*(1.-u)+pixel(x1,y1,c)*u;
            (a*(1.-v)+b*v).round() as u8
        })
    }
    pub fn sample(&self,uv:Vec2)->[u8;4]{
        let x=(uv.x.clamp(0.,1.)*(self.width-1) as f32).round() as usize;
        let y=(uv.y.clamp(0.,1.)*(self.height-1) as f32).round() as usize;
        let i=(y*self.width as usize+x)*4;
        self.rgba[i..i+4].try_into().expect("validated texture")
    }
}
pub struct Assets{
    budget:Budget,limit:usize,meshes:HashMap<MeshId,Mesh>,
    textures:HashMap<TextureId,Texture>,materials:HashMap<MaterialId,Material>,normal_maps:HashMap<MaterialId,TextureId>,alpha_modes:HashMap<MaterialId,AlphaMode>,
}
fn copied<T:Copy>(source:&[T])->Result<Vec<T>,AssetError>{
    let mut v=Vec::new();v.try_reserve_exact(source.len()).map_err(|_|AssetError::Allocation)?;
    v.extend_from_slice(source);Ok(v)
}
impl Assets{
    pub fn new(budget:Budget,max_assets:usize)->Self{Self{budget,limit:max_assets,meshes:HashMap::new(),textures:HashMap::new(),materials:HashMap::new(),normal_maps:HashMap::new(),alpha_modes:HashMap::new()}}
    pub fn len(&self)->usize{self.meshes.len()+self.textures.len()+self.materials.len()}
    pub fn is_empty(&self)->bool{self.len()==0}
    fn capacity(&self)->Result<(),AssetError>{if self.len()>=self.limit{Err(AssetError::Capacity)}else{Ok(())}}
    pub fn add_mesh(&mut self,id:MeshId,vertices:&[Vertex],indices:&[u32])->Result<(),AssetError>{
        if self.meshes.contains_key(&id){return Err(AssetError::Duplicate);}
        self.capacity()?;
        if vertices.is_empty()||indices.is_empty()||indices.len()%3!=0||
           indices.iter().any(|&i|i as usize>=vertices.len())||
           vertices.iter().any(|v|![v.position.x,v.position.y,v.position.z,v.uv.x,v.uv.y].iter().all(|x|x.is_finite())){
            return Err(AssetError::Invalid);
        }
        let bytes=vertices.len().checked_mul(size_of::<Vertex>()).and_then(|n|indices.len().checked_mul(4).and_then(|m|n.checked_add(m))).ok_or(AssetError::Invalid)?;
        let reservation=self.budget.reserve(bytes).map_err(|_|AssetError::Budget)?;
        let mut min=vertices[0].position;let mut max=min;
        for v in vertices{
            let p=v.position;
            min=Vec3::new(min.x.min(p.x),min.y.min(p.y),min.z.min(p.z));
            max=Vec3::new(max.x.max(p.x),max.y.max(p.y),max.z.max(p.z));
        }
        let mesh=Mesh{vertices:copied(vertices)?,indices:copied(indices)?,bounds:Bounds{min,max},_reservation:reservation};
        self.meshes.insert(id,mesh);Ok(())
    }
    /// Deform an existing mesh without allocating or changing its topology.
    pub fn update_mesh_vertices(&mut self,id:MeshId,vertices:&[Vertex])->Result<(),AssetError>{
        let mesh=self.meshes.get_mut(&id).ok_or(AssetError::Invalid)?;
        if vertices.len()!=mesh.vertices.len()||vertices.is_empty()||
            vertices.iter().any(|v|![v.position.x,v.position.y,v.position.z,v.uv.x,v.uv.y].iter().all(|x|x.is_finite())){return Err(AssetError::Invalid);}
        let mut min=vertices[0].position;let mut max=min;
        for v in vertices{let p=v.position;min=Vec3::new(min.x.min(p.x),min.y.min(p.y),min.z.min(p.z));max=Vec3::new(max.x.max(p.x),max.y.max(p.y),max.z.max(p.z));}
        mesh.vertices.copy_from_slice(vertices);mesh.bounds=Bounds{min,max};Ok(())
    }
    pub fn add_texture(&mut self,id:TextureId,width:u32,height:u32,rgba:&[u8])->Result<(),AssetError>{
        if self.textures.contains_key(&id){return Err(AssetError::Duplicate);}
        self.capacity()?;
        let bytes=(width as usize).checked_mul(height as usize).and_then(|n|n.checked_mul(4)).ok_or(AssetError::Invalid)?;
        if width==0||height==0||width>16384||height>16384||bytes!=rgba.len(){return Err(AssetError::Invalid);}
        let reservation=self.budget.reserve(bytes).map_err(|_|AssetError::Budget)?;
        self.textures.insert(id,Texture{width,height,rgba:copied(rgba)?,_reservation:reservation});Ok(())
    }
    pub fn add_material(&mut self,id:MaterialId,material:Material)->Result<(),AssetError>{
        if self.materials.contains_key(&id){return Err(AssetError::Duplicate);}
        self.capacity()?;
        if material.texture.is_some_and(|t|!self.textures.contains_key(&t)){return Err(AssetError::Invalid);}
        self.materials.insert(id,material);Ok(())
    }
    /// Replace only an existing material, validating texture references before mutation.
    pub fn replace_material(&mut self,id:MaterialId,material:Material)->Result<Material,AssetError>{
        if material.texture.is_some_and(|t|!self.textures.contains_key(&t)){return Err(AssetError::Invalid);}
        let old=self.materials.get_mut(&id).ok_or(AssetError::Invalid)?;
        Ok(std::mem::replace(old,material))
    }
    pub fn mesh(&self,id:MeshId)->Option<&Mesh>{self.meshes.get(&id)}
    pub fn texture(&self,id:TextureId)->Option<&Texture>{self.textures.get(&id)}
    pub fn material(&self,id:MaterialId)->Option<&Material>{self.materials.get(&id)}
    pub fn remove_mesh(&mut self,id:MeshId)->bool{self.meshes.remove(&id).is_some()}
    /// Optional linear RGB tangent-space normal texture for a material.
    /// References are validated and participate in texture lifetime.
    pub fn set_normal_map(&mut self,id:MaterialId,texture:Option<TextureId>)->Result<(),AssetError>{
        if !self.materials.contains_key(&id)||texture.is_some_and(|t|!self.textures.contains_key(&t)){return Err(AssetError::Invalid);}
        if let Some(t)=texture{self.normal_maps.insert(id,t);}else{self.normal_maps.remove(&id);}
        Ok(())
    }
    pub fn normal_map(&self,id:MaterialId)->Option<TextureId>{self.normal_maps.get(&id).copied()}
    pub fn set_alpha_mode(&mut self,id:MaterialId,mode:AlphaMode)->Result<(),AssetError>{
        if !self.materials.contains_key(&id){return Err(AssetError::Invalid);}
        if mode==AlphaMode::Mask{self.alpha_modes.remove(&id);}else{self.alpha_modes.insert(id,mode);}
        Ok(())
    }
    pub fn alpha_mode(&self,id:MaterialId)->AlphaMode{self.alpha_modes.get(&id).copied().unwrap_or_default()}
    pub fn remove_material(&mut self,id:MaterialId)->bool{self.normal_maps.remove(&id);self.alpha_modes.remove(&id);self.materials.remove(&id).is_some()}
    pub fn remove_texture(&mut self,id:TextureId)->Result<bool,AssetError>{
        if self.materials.values().any(|m|m.texture==Some(id))||self.normal_maps.values().any(|t|*t==id){return Err(AssetError::InUse);}
        Ok(self.textures.remove(&id).is_some())
    }
}
pub fn quad()->([Vertex;4],[u32;6]){
    let v=|x,y,u,v|Vertex{position:Vec3::new(x,y,0.),uv:Vec2::new(u,v)};
    ([v(-0.5,-0.5,0.,1.),v(0.5,-0.5,1.,1.),v(0.5,0.5,1.,0.),v(-0.5,0.5,0.,0.)],[0,1,2,0,2,3])
}

/// Unit cube with per-face UVs. Faces use independent vertices.
pub fn cube()->([Vertex;24],[u32;36]){
    let faces=[
        [[-0.5,-0.5,0.5],[0.5,-0.5,0.5],[0.5,0.5,0.5],[-0.5,0.5,0.5]],
        [[0.5,-0.5,-0.5],[-0.5,-0.5,-0.5],[-0.5,0.5,-0.5],[0.5,0.5,-0.5]],
        [[-0.5,-0.5,-0.5],[-0.5,-0.5,0.5],[-0.5,0.5,0.5],[-0.5,0.5,-0.5]],
        [[0.5,-0.5,0.5],[0.5,-0.5,-0.5],[0.5,0.5,-0.5],[0.5,0.5,0.5]],
        [[-0.5,0.5,0.5],[0.5,0.5,0.5],[0.5,0.5,-0.5],[-0.5,0.5,-0.5]],
        [[-0.5,-0.5,-0.5],[0.5,-0.5,-0.5],[0.5,-0.5,0.5],[-0.5,-0.5,0.5]],
    ];
    let uv=[Vec2::new(0.,1.),Vec2::new(1.,1.),Vec2::new(1.,0.),Vec2::new(0.,0.)];
    let vertices=std::array::from_fn(|i|{
        let [x,y,z]=faces[i/4][i%4];
        Vertex{position:Vec3::new(x,y,z),uv:uv[i%4]}
    });
    let indices=std::array::from_fn(|i|((i/6)*4+[0,1,2,0,2,3][i%6]) as u32);
    (vertices,indices)
}


#[cfg(test)]
mod texture_view_tests {
    use super::*;
    #[test]
    fn immutable_texture_view_matches_sample_and_budget() {
        let budget=Budget::new(24);
        let mut assets=Assets::new(budget.clone(),1);
        let bytes=[1,2,3,255,4,5,6,255,7,8,9,255,10,11,12,255,13,14,15,255,16,17,18,255];
        assets.add_texture(TextureId(1),3,2,&bytes).unwrap();
        let t=assets.texture(TextureId(1)).unwrap();
        assert_eq!((t.width(),t.height()),(3,2));
        assert_eq!(t.rgba(),&bytes);
        assert_eq!(t.sample(Vec2::new(0.5,1.0)),[13,14,15,255]);
        assert_eq!(budget.used(),24);
        drop(assets);
        assert_eq!(budget.used(),0);
    }
}

#[cfg(test)]
mod bounds_tests{
    use super::*;
    use crate::math::Transform;
    #[test]fn conservative_clip_bounds(){
        let b=Bounds{min:Vec3::new(-0.5,-0.5,0.2),max:Vec3::new(0.5,0.5,0.8)};
        assert!(b.visible(Mat4::IDENTITY));
        for t in [Vec3::new(4.,0.,0.),Vec3::new(-4.,0.,0.),Vec3::new(0.,4.,0.),
            Vec3::new(0.,-4.,0.),Vec3::new(0.,0.,-3.),Vec3::new(0.,0.,3.)]{
            assert!(!b.visible(Transform{translation:t,..Transform::default()}.matrix()));
        }
        assert!(b.visible(Transform{translation:Vec3::new(1.2,0.,0.),..Transform::default()}.matrix()));
    }
}

#[cfg(test)]
mod normal_map_tests{
    use super::*;
    #[test]fn normal_map_reference_lifetime(){
        let b=Budget::new(64);let mut a=Assets::new(b.clone(),3);
        a.add_material(MaterialId(1),Material{color:[255;4],texture:None}).unwrap();
        assert_eq!(a.set_normal_map(MaterialId(1),Some(TextureId(1))),Err(AssetError::Invalid));
        a.add_texture(TextureId(1),1,1,&[128,128,255,255]).unwrap();
        a.set_normal_map(MaterialId(1),Some(TextureId(1))).unwrap();
        assert_eq!(a.remove_texture(TextureId(1)),Err(AssetError::InUse));
        a.remove_material(MaterialId(1));assert_eq!(a.remove_texture(TextureId(1)),Ok(true));
        assert_eq!(b.used(),0);
    }
}
