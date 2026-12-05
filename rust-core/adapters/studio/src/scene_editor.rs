//! Editable static scene, independent of the auto-reset physics playground.
use std::{collections::{BTreeMap,HashMap},path::Path};
use eframe::egui::{self,Color32,TextureHandle,TextureOptions,Vec2};
use oe_core::{assets::{AlphaMode,Assets,Material,Vertex,TextureId,cube,quad},budget::Budget,ecs::{Entity,World},
    math::{Quat,Transform,Vec3},render::{self,Draw,MeshId,MaterialId,Renderable},camera::Camera,software::Frame};
use oe_import::glb::ImportedMesh;
use crate::{locale::Language,gpu_preview::{AsyncPreview,EnvironmentControl}};
use oe_gpu::graphics::{RenderLimits,PbrSurface,PbrView,ShadowView,HdrSettings,HdrView,SkyView};
use oe_core::{lighting::DirectionalLight,picking::Ray,math::Vec2 as CoreVec2};
use crate::viewport::{self,Tool,Pose,Edit,History,Handle};
use crate::vfx;
#[derive(Clone,Copy)]
enum Gesture{Orbit{yaw:f32,pitch:f32,start:egui::Pos2},Axis{ id:u64,pose:Pose,handle:Handle,start:egui::Pos2,tool:Tool},Rotate{id:u64,pose:Pose,center:egui::Pos2,start:egui::Pos2}}

pub const MAX_OBJECTS:usize=4096; // runtime ECS slot capacity, not import count
#[cfg(test)]
const PREVIEW_TRIANGLES:usize=usize::MAX;
#[derive(Debug,Clone,Default,PartialEq,Eq)]
pub struct MaterialSpec{
    // None restores the source-dependent default.
    pub tint:Option<[u8;4]>,
    pub texture:Option<String>,
    pub surface:PbrSurface,
    pub normal_map:Option<String>,
    pub alpha:AlphaMode,
    pub emission:u8,
}
impl MaterialSpec{
    fn from_imported(m:&oe_import::glb::ImportedMaterial)->Self{
        Self{tint:Some(m.color),surface:PbrSurface{metallic:m.metallic,roughness:m.roughness},alpha:m.alpha,..Self::default()}
    }
    pub fn valid(&self)->bool{
        [self.texture.as_deref(),self.normal_map.as_deref()].into_iter().flatten().all(|s|valid_source(s)&&image_source(s))
    }
    fn color(&self,source:&str)->[u8;4]{
        self.tint.unwrap_or(if image_source(source){[255;4]}else{[230,154,76,255]})
    }
    fn texture_source<'a>(&'a self,source:&'a str)->Option<&'a str>{
        self.texture.as_deref().or_else(||image_source(source).then_some(source))
    }
}
#[derive(Debug,Clone,PartialEq)]
pub struct Record{
    pub id:u64,pub source:String,pub position:[f32;3],pub yaw:f32,pub scale:[f32;3],pub material:MaterialSpec,
}
fn image_source(s:&str)->bool{s.rsplit_once('.').is_some_and(|(_,ext)|oe_import::raster::is_image_extension(ext))}
pub fn valid_source(s:&str)->bool{
    s=="cube"||(!s.is_empty()&&s.len()<=240&&(s.rsplit_once('.').is_some_and(|(_,ext)|oe_import::static_mesh::is_mesh_extension(ext))||image_source(s))&&
        s.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'-'|b'_'|b'.'))&&
        !s.starts_with('.'))
}
impl Record{
    pub fn valid(&self)->bool{
        self.id>0&&self.id<u64::MAX/2&&!vfx::reserved(self.id)&&valid_source(&self.source)&&self.material.valid()&&
        self.position.iter().all(|x|x.is_finite()&&x.abs()<=10000.)&&
        self.yaw.is_finite()&&self.yaw.abs()<=std::f32::consts::TAU&&
        self.scale.iter().all(|x|x.is_finite()&&(0.0001..=1000.).contains(x))
    }
    fn pose(&self)->Pose{Pose{position:self.position,yaw:self.yaw,scale:self.scale}}
    fn set_pose(&mut self,p:Pose){self.position=p.position;self.yaw=p.yaw;self.scale=p.scale;}
    fn transform(&self)->Transform{
        Transform{translation:Vec3::new(self.position[0],self.position[1],self.position[2]),
            rotation:Quat::from_axis_angle(if image_source(&self.source){Vec3::new(0.,0.,1.)}else{Vec3::new(0.,1.,0.)},self.yaw).expect("validated yaw"),
            scale:Vec3::new(self.scale[0],self.scale[1],self.scale[2])}
    }
}
struct Object{record:Record,entity:Entity}
struct GroupPart{mesh:MeshId,material:MaterialId,surface:PbrSurface,texture:Option<TextureId>,normal:Option<TextureId>,mr:Option<TextureId>,detail:oe_core::assets::MaterialDetail,vertices:std::ops::Range<usize>}
struct GroupSource{parts:Vec<GroupPart>}
pub struct SceneEditor{
    world:World,assets:Assets,budget:Budget,objects:Vec<Object>,meshes:BTreeMap<String,MeshId>,textures:BTreeMap<String,TextureId>,
    groups:BTreeMap<String,GroupSource>,next_group_material:u64,
    rigs:BTreeMap<String,std::sync::Arc<oe_core::skeletal::Rig>>,rig_players:BTreeMap<String,crate::rig_player::Playback>,
    embedded:BTreeMap<String,MaterialSpec>,embedded_channels:BTreeMap<String,(Option<TextureId>,Option<TextureId>,oe_core::assets::MaterialDetail)>,next_id:u64,next_mesh:u64,next_texture:u64,selected:Option<u64>,dirty:bool,texture:Option<TextureHandle>,notice:String,
    draws:Vec<Draw>,camera_distance:f32,camera_yaw:f32,camera_pitch:f32,camera_center:Vec3,grid_floor:f32,
    tool:Tool,grid:bool,snap:bool,history:History,gesture:Option<Gesture>,pinching:bool,uniform_scale:bool,view_only:bool,viewport_quality:Option<crate::state::Profile>,viewport_pixels:(u32,u32),
    vfx:vfx::Preview,
    gpu:Option<AsyncPreview>,gpu_attempted:bool,display_camera:Option<Camera>,submitted_camera:Option<Camera>,lit:bool,pbr:bool,shadows:bool,hdr:bool,sky:bool,hdr_settings:HdrSettings,environment:EnvironmentControl,background:[u8;4],ambient:f32,light_yaw:f32,light_elevation:f32,backend_notice:String,
}
impl SceneEditor{
    pub fn new(budget:Budget)->Self{
        let assets=Assets::new(budget.clone(),MAX_OBJECTS*8+vfx::PALETTE+3);
        Self{world:World::new(MAX_OBJECTS),assets,budget,objects:Vec::new(),meshes:BTreeMap::new(),textures:BTreeMap::new(),
            groups:BTreeMap::new(),next_group_material:u64::MAX-1024,rigs:BTreeMap::new(),rig_players:BTreeMap::new(),
            embedded:BTreeMap::new(),embedded_channels:BTreeMap::new(),next_id:1,next_mesh:1,next_texture:1,selected:None,dirty:true,texture:None,notice:String::new(),draws:Vec::new(),camera_distance:8.,camera_yaw:0.,camera_pitch:-0.25,camera_center:Vec3::new(0.,1.,0.),grid_floor:0.,
            tool:Tool::default(),grid:true,snap:false,history:History::default(),gesture:None,pinching:false,uniform_scale:true,view_only:false,viewport_quality:None,viewport_pixels:(384,216),vfx:vfx::Preview::new(),
            gpu:None,gpu_attempted:false,display_camera:None,submitted_camera:None,lit:true,pbr:true,shadows:false,hdr:false,sky:true,hdr_settings:HdrSettings::default(),environment:EnvironmentControl::default(),background:[15,20,31,255],ambient:0.25,light_yaw:-0.46,light_elevation:0.62,backend_notice:String::new()}
    }
    pub fn records(&self)->Vec<Record>{self.objects.iter().map(|o|o.record.clone()).collect()}
    fn ensure_mesh(&mut self,source:&str,mesh:Option<&ImportedMesh>,image:Option<&oe_import::ImportedImage>)->Result<MeshId,String>{
        if let Some(&id)=self.meshes.get(source){return Ok(id);}
        let id=MeshId(self.next_mesh);
        let next=self.next_mesh.checked_add(1).ok_or("Mesh ID exhausted")?;
        if image_source(source){
            let image=image.ok_or("Missing imported image")?;
            let (mut v,i)=quad();
            let longest=image.width().max(image.height()) as f32;
            for vert in &mut v{
                vert.position.x*=image.width() as f32/longest;
                vert.position.y*=image.height() as f32/longest;
            }
            self.assets.add_mesh(id,&v,&i).map_err(|e|format!("{e:?}"))?;
        }else{
            let (v,i)=cube();
            let (vertices,indices):(&[Vertex],&[u32])=if source=="cube"{(&v,&i)}
                else{let m=mesh.ok_or("Missing imported geometry")?;(m.vertices(),m.indices())};
            self.assets.add_mesh(id,vertices,indices).map_err(|e|format!("{e:?}"))?;
        }
        if let Some(m)=mesh.and_then(ImportedMesh::material){
            if let Some(image)=&m.image{
                if let Err(e)=self.ensure_texture(source,Some(image)){self.assets.remove_mesh(id);return Err(e);}
            }
            let mut channels=Vec::new();
            let result=(||{
                for image in [&m.normal_image,&m.metallic_roughness_image,&m.occlusion_image,&m.emissive_image]{
                    channels.push(self.install_channel(image.as_ref())?);
                }
                Ok::<(),String>(())
            })();
            if let Err(e)=result{
                for id in channels.into_iter().flatten(){let _=self.assets.remove_texture(id);}
                self.assets.remove_mesh(id);
                return Err(e);
            }
            let mut detail=m.detail;detail.occlusion=channels[2];detail.emissive=channels[3];
            self.embedded_channels.insert(source.to_owned(),(channels[0],channels[1],detail));
            self.embedded.insert(source.to_owned(),MaterialSpec::from_imported(m));
        }
        self.next_mesh=next;
        if let Some(g)=mesh.and_then(ImportedMesh::material_groups){
            if let Err(e)=self.install_groups(source,mesh.unwrap(),g){self.assets.remove_mesh(id);return Err(e);}
        }
        if let Some(r)=mesh.and_then(ImportedMesh::rig){self.rigs.insert(source.to_owned(),r.clone());}
        self.meshes.insert(source.to_owned(),id);
        if let Some(gpu)=&mut self.gpu{gpu.invalidate_assets();}Ok(id)
    }
    fn install_groups(&mut self,source:&str,mesh:&ImportedMesh,g:&oe_import::glb::MaterialGroups)->Result<(),String>{
        // Group materials are shared by every instance of this source.
        // Keep a separate high-ID namespace, away from object and VFX IDs.
        let mut parts=Vec::new();let mut materials=Vec::new();let mut textures=Vec::new();let mut meshes=Vec::new();
        let result=(||{
            for m in &g.materials{
                let material=MaterialId(self.next_group_material);
                self.next_group_material=self.next_group_material.checked_sub(1).filter(|v|*v>u64::MAX/2).ok_or("Group material IDs exhausted")?;
                let texture=if let Some(image)=&m.image{
                    let id=TextureId(self.next_texture);self.next_texture=self.next_texture.checked_add(1).ok_or("Texture ID exhausted")?;
                    self.assets.add_texture_filtered(id,image.width(),image.height(),image.rgba()).map_err(|e|format!("{e:?}"))?;
                    textures.push(id);Some(id)
                }else{None};
                self.assets.add_material(material,Material{color:m.color,texture}).map_err(|e|format!("{e:?}"))?;
                materials.push(material);
                self.assets.set_alpha_mode(material,m.alpha).map_err(|e|format!("{e:?}"))?;
                let normal=self.install_channel(m.normal_image.as_ref())?;
                if let Some(id)=normal{textures.push(id);}
                let mr=self.install_channel(m.metallic_roughness_image.as_ref())?;
                if let Some(id)=mr{textures.push(id);}
                self.assets.set_normal_map(material,normal).map_err(|e|format!("{e:?}"))?;
                self.assets.set_metallic_roughness_map(material,mr).map_err(|e|format!("{e:?}"))?;
                let mut detail=m.detail;
                detail.occlusion=self.install_channel(m.occlusion_image.as_ref())?;
                if let Some(id)=detail.occlusion{textures.push(id);}
                detail.emissive=self.install_channel(m.emissive_image.as_ref())?;
                if let Some(id)=detail.emissive{textures.push(id);}
                self.assets.set_material_detail(material,detail).map_err(|e|format!("{e:?}"))?;
            }
            for part in &g.parts{
                let id=MeshId(self.next_mesh);self.next_mesh=self.next_mesh.checked_add(1).ok_or("Mesh ID exhausted")?;
                let offset=u32::try_from(part.vertices.start).map_err(|e|e.to_string())?;
                let count=part.indices.len();
                let _temp=self.budget.reserve(count.checked_mul(4).ok_or("Index overflow")?).map_err(|e|format!("{e:?}"))?;
                let mut indices=Vec::new();indices.try_reserve_exact(count).map_err(|e|e.to_string())?;
                for &i in &mesh.indices()[part.indices.clone()]{indices.push(i.checked_sub(offset).ok_or("Invalid part index")?);}
                self.assets.add_mesh(id,&mesh.vertices()[part.vertices.clone()],&indices).map_err(|e|format!("{e:?}"))?;
                meshes.push(id);
                let material=materials[part.material];let m=&g.materials[part.material];
                parts.push(GroupPart{mesh:id,material,surface:PbrSurface{metallic:m.metallic,roughness:m.roughness},
                    texture:self.assets.material(material).and_then(|m|m.texture),normal:self.assets.normal_map(material),mr:self.assets.metallic_roughness_map(material),detail:self.assets.material_detail(material),vertices:part.vertices.clone()});
            }
            Ok::<(),String>(())
        })();
        if let Err(e)=result{
            for id in meshes{self.assets.remove_mesh(id);}
            for id in materials{self.assets.remove_material(id);}
            for id in textures{let _=self.assets.remove_texture(id);}
            return Err(e);
        }
        self.groups.insert(source.to_owned(),GroupSource{parts});Ok(())
    }
    fn extract_draws(&mut self){
        render::extract(&self.world,MAX_OBJECTS,&mut self.draws);
        let mut expanded=Vec::new();
        for d in self.draws.drain(..){
            let group=self.objects.iter().find(|o|o.entity==d.entity).and_then(|o|self.groups.get(&o.record.source));
            if let Some(g)=group{
                for part in &g.parts{expanded.push(Draw{mesh:part.mesh,material:part.material,..d});}
            }else{expanded.push(d);}
        }
        self.draws=expanded;
    }
    fn install_channel(&mut self,image:Option<&oe_import::ImportedImage>)->Result<Option<TextureId>,String>{
        let Some(image)=image else{return Ok(None);};
        let id=TextureId(self.next_texture);
        let next=self.next_texture.checked_add(1).ok_or("Texture ID exhausted")?;
        self.assets.add_texture_filtered(id,image.width(),image.height(),image.rgba()).map_err(|e|format!("{e:?}"))?;
        self.next_texture=next;Ok(Some(id))
    }
    fn ensure_texture(&mut self,source:&str,image:Option<&oe_import::ImportedImage>)->Result<TextureId,String>{
        if let Some(&id)=self.textures.get(source){return Ok(id);}
        let image=image.ok_or("Missing material texture")?;
        let id=TextureId(self.next_texture);
        let next=self.next_texture.checked_add(1).ok_or("Texture ID exhausted")?;
        self.assets.add_texture_filtered(id,image.width(),image.height(),image.rgba()).map_err(|e|format!("{e:?}"))?;
        self.textures.insert(source.to_owned(),id);self.next_texture=next;Ok(id)
    }
    fn collect_unused(&mut self){
        self.meshes.retain(|source,id|{
            if self.objects.iter().any(|o|&o.record.source==source){true}
            else{self.assets.remove_mesh(*id);false}
        });
        self.groups.retain(|source,g|{
            if self.meshes.contains_key(source){return true;}
            for p in &g.parts{self.assets.remove_mesh(p.mesh);self.assets.remove_material(p.material);}
            for p in &g.parts{for t in [p.texture,p.normal,p.mr,p.detail.occlusion,p.detail.emissive].into_iter().flatten(){let _=self.assets.remove_texture(t);}}
            false
        });
        self.rigs.retain(|source,_|self.meshes.contains_key(source));self.rig_players.retain(|source,_|self.meshes.contains_key(source));
        self.embedded.retain(|source,_|self.meshes.contains_key(source));
        self.embedded_channels.retain(|source,(normal,mr,detail)|{
            if self.meshes.contains_key(source){true}else{
                for t in [*normal,*mr,detail.occlusion,detail.emissive].into_iter().flatten(){let _=self.assets.remove_texture(t);}
                false
            }
        });
        self.textures.retain(|source,id|self.embedded.contains_key(source)||matches!(self.assets.remove_texture(*id),Err(oe_core::assets::AssetError::InUse)));
    }
    fn imported_default(&self,source:&str)->MaterialSpec{self.embedded.get(source).cloned().unwrap_or_default()}
    fn embedded_texture(&self,source:&str)->Option<TextureId>{
        self.embedded.contains_key(source).then(||self.textures.get(source).copied()).flatten()
    }
    fn material_color(&self,spec:&MaterialSpec,source:&str)->[u8;4]{
        spec.tint.or_else(||self.embedded.get(source).and_then(|m|m.tint)).unwrap_or_else(||spec.color(source))
    }
    fn invalidate_assets(&mut self){
        if let Some(gpu)=&mut self.gpu{gpu.invalidate_assets();}
        self.dirty=true;
    }
    fn insert(&mut self,record:Record,mesh:Option<&ImportedMesh>,image:Option<&oe_import::ImportedImage>,override_image:Option<&oe_import::ImportedImage>)->Result<(),String>{
        if !record.valid()||self.objects.iter().any(|o|o.record.id==record.id)||self.objects.len()>=MAX_OBJECTS{
            return Err("Invalid object or scene capacity reached".into());
        }
        self.objects.try_reserve(1).map_err(|e|e.to_string())?;
        let result=(||{
            let mesh_id=self.ensure_mesh(&record.source,mesh,image)?;
            let texture=match record.material.texture_source(&record.source){
                Some(source)=>Some(self.ensure_texture(source,if source==record.source{image}else{override_image})?),
                None=>self.embedded_texture(&record.source),
            };
            let color=self.material_color(&record.material,&record.source);
            let channels=self.embedded_channels.get(&record.source).copied().unwrap_or_default();
            let normal=record.material.normal_map.as_deref().map(|name|self.textures.get(name).copied().ok_or("Missing normal map")).transpose()?.or(channels.0);
            let material=MaterialId(record.id);
            self.assets.add_material(material,Material{color,texture})
                .map_err(|e|format!("{e:?}"))?;
            if let Err(e)=self.assets.set_normal_map(material,normal){self.assets.remove_material(material);return Err(format!("{e:?}"));}
            if let Err(e)=self.assets.set_metallic_roughness_map(material,channels.1){self.assets.remove_material(material);return Err(format!("{e:?}"));}
            if let Err(e)=self.assets.set_material_detail(material,channels.2){self.assets.remove_material(material);return Err(format!("{e:?}"));}
            if let Err(e)=self.assets.set_alpha_mode(material,record.material.alpha){self.assets.remove_material(material);return Err(format!("{e:?}"));}
            let entity=match self.world.spawn(){
                Ok(e)=>e,Err(e)=>{self.assets.remove_material(material);return Err(format!("{e:?}"));}
            };
            if let Err(e)=self.world.insert(entity,record.transform()).and_then(|_|self.world.insert(entity,Renderable{mesh:mesh_id,material,visible:true})){
                let _=self.world.despawn(entity);self.assets.remove_material(material);return Err(format!("{e:?}"));
            }
            Ok(entity)
        })();
        let entity=match result{Ok(e)=>e,Err(e)=>{self.collect_unused();return Err(e);}};
        self.next_id=self.next_id.max(record.id+1);self.selected=Some(record.id);
        self.objects.push(Object{record,entity});self.invalidate_assets();Ok(())
    }
    pub fn add(&mut self,source:&str,mesh:Option<&ImportedMesh>)->Result<(),String>{
        let material=mesh.and_then(ImportedMesh::material).map(MaterialSpec::from_imported).unwrap_or_else(||self.imported_default(source));
        let record=Record{id:self.next_id,source:source.to_owned(),position:[0.,1.,0.],yaw:0.,scale:[1.;3],material};
        self.insert(record,mesh,None,None)?;
        self.focus_selected();Ok(())
    }
    pub fn add_image(&mut self,source:&str,image:&oe_import::ImportedImage)->Result<(),String>{
        if !image_source(source){return Err("Expected image source".into());}
        let record=Record{id:self.next_id,source:source.to_owned(),position:[0.,1.,0.],yaw:0.,scale:[1.;3],material:MaterialSpec::default()};
        self.insert(Record{scale:[3.;3],..record},None,Some(image),None)
    }
    fn duplicate(&mut self)->Result<(),String>{
        let mut record=self.objects.iter().find(|o|Some(o.record.id)==self.selected).ok_or("Select an object")?.record.clone();
        record.id=self.next_id;record.position[0]=(record.position[0]+0.5).min(10000.);
        self.insert(record,None,None,None)
    }
    fn remove(&mut self)->Result<(),String>{
        let index=self.objects.iter().position(|o|Some(o.record.id)==self.selected).ok_or("Select an object")?;
        self.world.despawn(self.objects[index].entity).map_err(|e|format!("{e:?}"))?;
        let o=self.objects.remove(index);
        self.history.remove(o.record.id);self.gesture=None;
        self.assets.remove_material(MaterialId(o.record.id));
        self.collect_unused();self.selected=None;self.invalidate_assets();Ok(())
    }
    pub fn restore(records:&[Record],root:Option<&Path>,budget:Budget)->Result<Self,String>{
        if records.len()>MAX_OBJECTS{return Err("Scene capacity reached".into());}
        let mut out=Self::new(budget.clone());
        for r in records{
            if !r.valid(){return Err("Invalid scene record".into());}
            let mut image=None;let mut mesh=None;
            if r.source!="cube"&&!out.meshes.contains_key(&r.source){
                let path=root.ok_or("Library unavailable")?.join(&r.source);
                if image_source(&r.source){image=Some(crate::imports::load_image(&path,&budget)?);}
                else{mesh=Some(crate::imports::load_mesh(&path,&budget)?);}
            }
            let mut extra=None;
            if let Some(source)=r.material.texture_source(&r.source){
                if !out.textures.contains_key(source){
                    let path=root.ok_or("Library unavailable")?.join(source);
                    if source==r.source{
                        if image.is_none(){image=Some(crate::imports::load_image(&path,&budget)?);}
                    }else{extra=Some(crate::imports::load_image(&path,&budget)?);}
                }
            }
            // Insert first, then attach the separately loaded normal map.
            // If anything fails the temporary restored scene is dropped.
            let mut base=r.clone();base.material.normal_map=None;
            out.insert(base,mesh.as_ref(),image.as_ref(),extra.as_ref())?;
            if let Some(name)=r.material.normal_map.as_deref(){
                if out.textures.contains_key(name){out.set_normal_map(Some(name),None)?;}
                else{
                    let path=root.ok_or("Library unavailable")?.join(name);
                    let normal=crate::imports::load_image(&path,&budget)?;
                    out.set_normal_map(Some(name),Some(&normal))?;
                }
            }
        }
        if !out.objects.is_empty(){out.selected=Some(out.objects[0].record.id);out.focus_selected();}
        out.selected=None;Ok(out)
    }
    pub fn has_selection(&self)->bool{self.selected.is_some()}
    pub fn focus_selected(&mut self){
        if let Some(o)=self.objects.iter().find(|o|Some(o.record.id)==self.selected){
            let t=o.record.transform();self.camera_center=t.translation;
            if let Some(mesh)=self.meshes.get(&o.record.source).and_then(|id|self.assets.mesh(*id)){
                if let Some((center,distance))=viewport::fit_bounds(mesh.bounds(),t){self.camera_center=center;self.camera_distance=distance;}
                if let Some(floor)=viewport::bounds_floor(mesh.bounds(),t){self.grid_floor=floor;}
            }
            self.dirty=true;
        }
    }
    fn apply_material(&mut self,spec:MaterialSpec,image:Option<&oe_import::ImportedImage>)->Result<(),String>{
        if !spec.valid(){return Err("Invalid material".into());}
        let index=self.objects.iter().position(|o|Some(o.record.id)==self.selected).ok_or("Select an object")?;
        let id=self.objects[index].record.id;
        let source=self.objects[index].record.source.clone();
        if self.groups.contains_key(&source){return Err("Imported material slots are read-only for now".into());}
        let texture=match spec.texture_source(&source){
            Some(name)=>Some(self.ensure_texture(name,image)?),
            None=>self.embedded_texture(&source),
        };
        let old_normal=self.assets.normal_map(MaterialId(id));
        let old_alpha=self.assets.alpha_mode(MaterialId(id));
        let normal=spec.normal_map.as_deref().map(|name|self.textures.get(name).copied().ok_or("Missing normal map")).transpose()?.or_else(||self.embedded_channels.get(&source).and_then(|c|c.0));
        let material=Material{color:self.material_color(&spec,&source),texture};
        let old=match self.assets.replace_material(MaterialId(id),material){
            Ok(old)=>old,Err(e)=>{self.collect_unused();return Err(format!("{e:?}"));}
        };
        if let Err(e)=self.assets.set_normal_map(MaterialId(id),normal){
            let _=self.assets.replace_material(MaterialId(id),old);self.collect_unused();return Err(format!("{e:?}"));
        }
        self.assets.set_alpha_mode(MaterialId(id),spec.alpha).map_err(|e|format!("{e:?}"))?;
        let same_alpha=old_alpha==spec.alpha;
        self.objects[index].record.material=spec;
        if old.texture==texture&&old_normal==normal&&same_alpha{
            if let Some(gpu)=&mut self.gpu{gpu.update_tint(MaterialId(id),material);}
            self.dirty=true;
        }else{self.collect_unused();self.invalidate_assets();}
        Ok(())
    }
    pub fn assign_texture(&mut self,source:&str,image:&oe_import::ImportedImage)->Result<(),String>{
        let mut spec=self.objects.iter().find(|o|Some(o.record.id)==self.selected)
            .ok_or("Select an object")?.record.material.clone();
        spec.texture=Some(source.to_owned());
        self.apply_material(spec,Some(image))
    }
    pub fn set_normal_map(&mut self,source:Option<&str>,image:Option<&oe_import::ImportedImage>)->Result<(),String>{
        let index=self.objects.iter().position(|o|Some(o.record.id)==self.selected).ok_or("Select an object")?;
        if source.is_some_and(|s|!valid_source(s)||!image_source(s)){return Err("Invalid normal map".into());}
        if self.groups.contains_key(&self.objects[index].record.source){return Err("Imported material slots are read-only for now".into());}
        let id=MaterialId(self.objects[index].record.id);
        let texture=source.map(|s|self.ensure_texture(s,image)).transpose()?.or_else(||self.embedded_channels.get(&self.objects[index].record.source).and_then(|c|c.0));
        if let Err(e)=self.assets.set_normal_map(id,texture){self.collect_unused();return Err(format!("{e:?}"));}
        self.objects[index].record.material.normal_map=source.map(str::to_owned);
        self.collect_unused();self.invalidate_assets();Ok(())
    }
    pub fn material_controls(&mut self,ui:&mut egui::Ui,lang:Language,root:Option<&Path>){
        ui.heading(lang.text("Object material"));
        let Some(record)=self.objects.iter().find(|o|Some(o.record.id)==self.selected).map(|o|o.record.clone())else{
            ui.label(lang.text("Select an object"));return;
        };
        ui.label(format!("#{} {}",record.id,record.source));
        if let Some(g)=self.groups.get(&record.source){ui.label(format!("{}: {}",lang.text("Material parts"),g.parts.len()));ui.label(lang.text("Imported material slots are read-only for now"));return;}
        let mut color=self.material_color(&record.material,&record.source);
        ui.horizontal_wrapped(|ui|{
            ui.label(lang.text("Base color / alpha"));
            if ui.color_edit_button_srgba_unmultiplied(&mut color).changed(){
                let mut spec=record.material.clone();spec.tint=Some(color);
                self.notice=self.apply_material(spec,None).err().unwrap_or_default();
            }
        });
        let mut alpha=record.material.alpha;
        ui.horizontal_wrapped(|ui|{
            ui.label(lang.text("Alpha mode"));
            for (mode,label) in [(AlphaMode::Opaque,"Opaque"),(AlphaMode::Mask,"Mask"),(AlphaMode::Blend,"Blend")]{
                ui.selectable_value(&mut alpha,mode,lang.text(label));
            }
        });
        if alpha!=record.material.alpha{
            // Read current spec again so a same-frame color change is preserved.
            if let Some(mut spec)=self.objects.iter().find(|o|Some(o.record.id)==self.selected).map(|o|o.record.material.clone()){
                spec.alpha=alpha;self.notice=self.apply_material(spec,None).err().unwrap_or_default();
            }
        }
        ui.label(format!("{}: {}",lang.text("Texture"),record.material.texture_source(&record.source).unwrap_or(if self.embedded_texture(&record.source).is_some(){lang.text("Embedded GLB texture")}else{"—"})));
        ui.label(lang.text("Choose a saved image in Assets and assign it to the selected object."));
        ui.label(format!("{}: {}",lang.text("Normal map"),record.material.normal_map.as_deref().unwrap_or("—")));
        if ui.add_enabled(record.material.normal_map.is_some(),egui::Button::new(lang.text("Remove normal map"))).clicked(){
            self.notice=self.set_normal_map(None,None).err().unwrap_or_default();
        }
        ui.label(lang.text("Normal maps use linear RGB, tangent +X and UV +Y. GPU PBR only."));
        if ui.button(lang.text("Reset material")).clicked(){
            let spec=self.imported_default(&record.source);
            let result=(||{
                let mut image=None;
                if image_source(&record.source)&&!self.textures.contains_key(&record.source){
                    let path=root.ok_or("Library unavailable")?.join(&record.source);
                    image=Some(crate::imports::load_image(&path,&self.budget)?);
                }
                self.apply_material(spec,image.as_ref())
            })();
            self.notice=result.err().unwrap_or_default();
        }
        let mut surface=record.material.surface;
        let mut metal=surface.metallic as f32/255.;
        let mut rough=surface.roughness as f32/255.;
        let mut changed=ui.add(egui::Slider::new(&mut metal,0.0..=1.0).text(lang.text("Metallic"))).changed();
        changed|=ui.add(egui::Slider::new(&mut rough,0.0..=1.0).text(lang.text("Roughness"))).changed();
        if changed{
            surface.metallic=(metal*255.).round() as u8;
            surface.roughness=(rough*255.).round() as u8;
            if let Some(o)=self.objects.iter_mut().find(|o|Some(o.record.id)==self.selected){
                o.record.material.surface=surface;self.dirty=true;
            }
        }
        let mut emission=record.material.emission as f32*8./255.;
        if ui.add(egui::Slider::new(&mut emission,0.0..=8.).text(lang.text("Emission (HDR)"))).changed(){
            if let Some(o)=self.objects.iter_mut().find(|o|Some(o.record.id)==self.selected){
                o.record.material.emission=(emission*255./8.).round() as u8;self.dirty=true;
            }
        }
        ui.label(lang.text("Metallic and roughness affect PBR GPU mode only."));
        ui.label(lang.text("Blend: sorted GPU surfaces, no cast shadows. CPU uses alpha mask fallback."));
        if self.gpu.is_none(){ui.label(lang.text("Enable GPU PBR in Game to preview lighting."));}
        if self.dirty{ui.ctx().request_repaint();}
        if !self.notice.is_empty(){ui.colored_label(Color32::LIGHT_RED,&self.notice);}
    }
    #[cfg(test)]
    pub(crate) fn test_frame(&mut self)->Frame{
        self.extract_draws();
        let mut frame=Frame::new(64,64,&self.budget).unwrap();
        let camera=Camera::perspective(Vec3::new(0.,1.,4.),Quat::from_axis_angle(Vec3::new(0.,1.,0.),0.).unwrap(),0.9,1.,0.1,100.).unwrap();
        frame.clear([15,20,31,255]);
        frame.draw_cutout(&self.assets,&self.draws,camera.view_projection(),PREVIEW_TRIANGLES).unwrap();
        frame
    }
    fn camera(&self)->Camera{
        let yaw=Quat::from_axis_angle(Vec3::new(0.,1.,0.),self.camera_yaw).unwrap();
        let pitch=Quat::from_axis_angle(Vec3::new(1.,0.,0.),self.camera_pitch).unwrap();
        let q=yaw.compose(pitch);
        let near=(self.camera_distance*0.0005).max(0.0000001);
        let far=(self.camera_distance*1000.).max(100.);
        Camera::perspective(self.camera_center+q.rotate(Vec3::new(0.,0.,self.camera_distance)),q,0.9,self.viewport_pixels.0 as f32/self.viewport_pixels.1 as f32,near,far).unwrap()
    }
    fn pick(&self,ray:Ray)->Option<u64>{
        self.objects.iter().filter_map(|o|{
            let mesh=self.assets.mesh(*self.meshes.get(&o.record.source)?)?;
            ray.box_trs(mesh.bounds(),o.record.transform(),(self.camera_distance*1000.).max(100.)).map(|d|(d,o.record.id))
        }).min_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_,id)|id)
    }
    fn pose(&self,id:u64)->Option<Pose>{self.objects.iter().find(|o|o.record.id==id).map(|o|o.record.pose())}
    fn change_pose(&mut self,id:u64,pose:Pose)->bool{
        let Some(o)=self.objects.iter_mut().find(|o|o.record.id==id)else{return false;};
        let mut r=o.record.clone();r.set_pose(pose);
        if !r.valid(){return false;}
        if let Some(t)=self.world.get_mut::<Transform>(o.entity){*t=r.transform();o.record=r;self.dirty=true;true}else{false}
    }
    fn finish_gesture(&mut self){
        if let Some(Gesture::Axis{id,pose,..}|Gesture::Rotate{id,pose,..})=self.gesture.take(){
            if let Some(after)=self.pose(id){self.history.record(Edit{id,before:pose,after});}
        }
    }
    fn undo_transform(&mut self,redo:bool){
        self.finish_gesture();
        let edit=if redo{self.history.redo()}else{self.history.undo()};
        if let Some(e)=edit{if self.change_pose(e.id,if redo{e.after}else{e.before}){self.selected=Some(e.id);}}
    }
    fn viewport(&mut self,ui:&mut egui::Ui,lang:Language,size:Vec2){
        let Some(t)=&self.texture else{return;};
        let response=ui.add(egui::Image::new((t.id(),size)).fit_to_exact_size(size).sense(egui::Sense::click_and_drag()));
        let rect=response.rect;let camera=self.display_camera.unwrap_or_else(||self.camera());
        let painter=ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if self.grid{
            let floor=self.objects.iter().find(|o|Some(o.record.id)==self.selected).and_then(|o|self.meshes.get(&o.record.source).and_then(|id|self.assets.mesh(*id)).and_then(|m|viewport::bounds_floor(m.bounds(),o.record.transform())));
            if let Some(floor)=floor{self.grid_floor=floor;}
            if viewport::grid(&painter,camera,rect,self.camera_center,self.grid_floor){
                painter.text(rect.left_top()+Vec2::new(8.,8.),egui::Align2::LEFT_TOP,lang.text("View construction grid"),egui::FontId::proportional(12.),Color32::LIGHT_GRAY);
            }
        }
        let selected=self.objects.iter().find(|o|Some(o.record.id)==self.selected).map(|o|(o.record.id,o.record.pose(),o.record.transform()));
        let handles=selected.map(|(_,_,t)|{
            let mut axes=viewport::axes();
            if self.tool==Tool::Scale{axes=axes.map(|a|t.rotation.rotate(a));}
            viewport::handles(camera,rect,t.translation,axes)
        });
        let center=selected.and_then(|(_,_,t)|viewport::project(camera,rect,t.translation));
        if let Some(c)=center{
            painter.circle_stroke(c,5.,egui::Stroke::new(2.,Color32::YELLOW));
            match self.tool{
                Tool::Move|Tool::Scale=>{if let Some(h)=&handles{viewport::draw_handles(&painter,h,self.tool==Tool::Scale);}},
                Tool::Rotate=>{painter.circle_stroke(c,34.,egui::Stroke::new(3.,Color32::YELLOW));},
                Tool::Orbit=>{}
            }
        }
        let touch=ui.input(|i|i.multi_touch());
        if let Some(touch)=touch{
            if self.pinching||rect.contains(touch.start_pos){
                if !self.pinching{self.finish_gesture();self.pinching=true;}
                self.camera_distance=viewport::zoom_distance(self.camera_distance,touch.zoom_delta);
                self.camera_center=self.camera_center+viewport::pan_delta(camera,touch.translation_delta,self.camera_distance,rect.height());
                self.dirty=true;ui.ctx().request_repaint();
                return;
            }
        }
        if self.pinching{
            if !ui.input(|i|i.pointer.any_down()){self.pinching=false;}
            return;
        }
        if response.hovered(){
            let scroll=ui.input_mut(|i|{let y=i.smooth_scroll_delta.y;i.smooth_scroll_delta=egui::Vec2::ZERO;y});
            if scroll!=0.{self.camera_distance=viewport::zoom_distance(self.camera_distance,(scroll*0.005).exp());self.dirty=true;}
        }
        if response.dragged_by(egui::PointerButton::Middle)||response.dragged_by(egui::PointerButton::Secondary){
            self.finish_gesture();
            let d=ui.input(|i|i.pointer.delta());
            self.camera_center=self.camera_center+viewport::pan_delta(camera,d,self.camera_distance,rect.height());self.dirty=true;
            return;
        }
        if response.drag_started_by(egui::PointerButton::Primary){
            self.finish_gesture();
            if let Some(now)=response.interact_pointer_pos(){
                let start=ui.input(|i|i.pointer.press_origin()).unwrap_or(now);
                self.gesture=match (self.tool,selected){
                    (Tool::Move|Tool::Scale,Some((id,pose,_)))=>handles.as_ref().and_then(|h|viewport::hit(h,start))
                        .map(|handle|Gesture::Axis{id,pose,handle,start,tool:self.tool}),
                    (Tool::Rotate,Some((id,pose,_)))=>center.filter(|c|((start-*c).length()-34.).abs()<=18.)
                        .map(|center|Gesture::Rotate{id,pose,center,start}),
                    _=>None
                }.or(Some(Gesture::Orbit{yaw:self.camera_yaw,pitch:self.camera_pitch,start}));
            }
        }
        if response.dragged_by(egui::PointerButton::Primary){
            if let (Some(g),Some(now))=(self.gesture,response.interact_pointer_pos()){
                match g{
                    Gesture::Orbit{yaw,pitch,start}=>{
                        (self.camera_yaw,self.camera_pitch)=viewport::orbit_angles(yaw,pitch,now-start);self.dirty=true;
                    },
                    Gesture::Axis{id,pose,handle,start,tool}=>{
                        let mut p=pose;let axis=handle.axis;let d=viewport::axis_delta(handle,now-start);
                        if tool==Tool::Move{p.position[axis]=viewport::snap(p.position[axis]+d,if self.snap{0.5}else{0.}).clamp(-10000.,10000.);}
                        else{let factor=(d/handle.world_len).clamp(-6.,6.).exp();
                            if self.uniform_scale{for v in &mut p.scale{*v=(*v*factor).clamp(0.0001,1000.);}}
                            else{p.scale[axis]=viewport::snap(p.scale[axis]*factor,if self.snap{0.1}else{0.}).clamp(0.0001,1000.);}}
                        self.change_pose(id,p);
                    },
                    Gesture::Rotate{id,pose,center,start}=>{
                        let mut p=pose;
                        p.yaw=viewport::snap(p.yaw+viewport::angle_delta(center,start,now),if self.snap{std::f32::consts::PI/12.}else{0.});
                        p.yaw=(p.yaw+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;
                        self.change_pose(id,p);
                    }
                }
            }
        }
        if response.drag_stopped()||(!ui.input(|i|i.pointer.primary_down())&&self.gesture.is_some()){self.finish_gesture();}
        if response.double_clicked(){self.focus_selected();}
        else if response.clicked(){if let Some(pos)=response.interact_pointer_pos(){
            let p=pos-rect.min;
            if let Some(ray)=Ray::from_screen(camera,CoreVec2::new(p.x,p.y),CoreVec2::new(rect.width(),rect.height())){
                self.selected=self.pick(ray);
            }
        }}
        ui.label(lang.text("Touch: one finger orbit, two fingers zoom/pan. Mouse: wheel zoom, middle/right drag pan."));
    }
    fn present(&mut self,ctx:&egui::Context,img:egui::ColorImage,camera:Camera){
        if let Some(t)=&mut self.texture{t.set(img,TextureOptions::LINEAR);}else{
            self.texture=Some(ctx.load_texture("oe-editable-scene",img,TextureOptions::LINEAR));
        }
        self.display_camera=Some(camera);
    }
    pub(crate) fn render(&mut self,ctx:&egui::Context,profile:crate::state::Profile)->Result<(),String>{
        let (w,h)=self.viewport_pixels;
        let max=ctx.input(|i|i.max_texture_side);
        if w as usize>max||h as usize>max{return Err(format!("Viewport {w}×{h} exceeds display texture limit {max}; select a smaller preview manually."));}
        if let Some(gpu)=&mut self.gpu{
            match gpu.poll(){
                Ok(Some(image))=>{
                    if (image.width(),image.height())==(w,h){
                        let img=egui::ColorImage::from_rgba_unmultiplied([w as usize,h as usize],image.rgba());
                        let camera=self.submitted_camera.take().unwrap_or_else(||self.camera());
                        self.present(ctx,img,camera);
                    }else{self.dirty=true;}
                },
                Ok(None)=>{},
                Err(e)=>{self.backend_notice=format!("GPU preview failed: {e}");self.gpu=None;self.dirty=true;}
            }
        }
        if self.gpu.as_ref().is_some_and(AsyncPreview::pending){
            ctx.request_repaint_after(std::time::Duration::from_millis(16));return Ok(());
        }
        if self.texture.as_ref().map(|t|t.size())!=Some([w as usize,h as usize]){self.dirty=true;}
        if !self.dirty{return Ok(());}
        self.dirty=false;
        self.extract_draws();
        let camera=self.camera();let q=camera.rotation;
        let vp=camera.view_projection();
        self.vfx.append(&mut self.draws,camera);
        let limits=RenderLimits{max_draws:usize::MAX,max_triangles:usize::MAX};
        let direction=Vec3::new(self.light_yaw.sin()*self.light_elevation.cos(),self.light_elevation.sin(),self.light_yaw.cos()*self.light_elevation.cos());
        if let Some(gpu)=&mut self.gpu{
            let surfaces:HashMap<MaterialId,PbrSurface>=if self.pbr&&self.lit{
                self.objects.iter().map(|o|(MaterialId(o.record.id),o.record.material.surface)).chain(self.groups.values().flat_map(|g|g.parts.iter().map(|p|(p.material,p.surface)))).collect()
            }else{HashMap::new()};
            let pbr=if self.pbr&&self.lit{
                Some(PbrView{eye:camera.position,light:DirectionalLight::new(direction,self.ambient)
                    .ok_or("Invalid ambient light")?,surfaces:&surfaces,
                    shadow:self.shadows.then_some(ShadowView{center:self.camera_center,radius:self.camera_distance.max(8.),
                        resolution:match profile{crate::state::Profile::Eco=>256,crate::state::Profile::Balanced=>512,_=>1024}})})
            }else{None};
            let emission:HashMap<MaterialId,u8>=if self.hdr&&pbr.is_some(){
                self.objects.iter().filter(|o|o.record.material.emission!=0).map(|o|(MaterialId(o.record.id),o.record.material.emission)).collect()
            }else{HashMap::new()};
            let sky=self.sky.then_some(SkyView{forward:q.rotate(Vec3::new(0.,0.,-1.)),
                right:q.rotate(Vec3::new((0.45f32).tan()*w as f32/h as f32,0.,0.)),
                up:q.rotate(Vec3::new(0.,(0.45f32).tan(),0.))});
            let mut emission=emission;
            if self.vfx.active(){for i in 0..vfx::PALETTE{emission.insert(vfx::material(i),self.vfx.emission());}}
            let hdr=(self.hdr&&pbr.is_some()).then_some(HdrView{settings:self.hdr_settings,emission:&emission,sky});
            gpu.set_environment(self.environment.maps());
            match gpu.submit(&self.assets,&self.draws,vp,(w,h),limits,self.lit,self.ambient,direction,pbr,hdr,self.background,&self.vfx.palette_draws()){
                Ok(())=>{self.submitted_camera=Some(camera);ctx.request_repaint_after(std::time::Duration::from_millis(16));return Ok(());}
                Err(e)=>{self.backend_notice=format!("GPU preview failed: {e}");}
            }
            self.gpu=None;
        }
        let size=[w as usize,h as usize];
        let img={
            let mut frame=Frame::new(w,h,&self.budget).map_err(|e|format!("{e:?}"))?;
            frame.set_linear_filter(true);
            frame.clear(self.background);
            if self.lit{frame.draw_cutout_lit(&self.assets,&self.draws,vp,limits.max_triangles,direction)}
            else{frame.draw_cutout(&self.assets,&self.draws,vp,limits.max_triangles)}
                .map_err(|e|format!("Scene preview: {e:?}"))?;
            egui::ColorImage::from_rgba_unmultiplied(size,frame.rgba())
        };
        self.present(ctx,img,camera);
        Ok(())
    }
    fn apply_rig_pose(&mut self,source:&str,clip:Option<usize>,time:f32)->Result<(),String>{
        let rig=self.rigs.get(source).ok_or("Missing rig")?;
        let pose=rig.sample(clip,time,&self.budget).map_err(|e|format!("Animation: {e:?}"))?;
        let id=*self.meshes.get(source).ok_or("Missing animated mesh")?;
        self.assets.update_mesh_vertices(id,&pose.vertices).map_err(|e|format!("{e:?}"))?;
        if let Some(g)=self.groups.get(source){for p in &g.parts{
            self.assets.update_mesh_vertices(p.mesh,&pose.vertices[p.vertices.clone()]).map_err(|e|format!("{e:?}"))?;
        }}
        self.invalidate_assets();Ok(())
    }
    fn animation_controls(&mut self,ui:&mut egui::Ui,lang:Language,profile:crate::state::Profile){
        let Some(source)=self.objects.iter().find(|o|Some(o.record.id)==self.selected).map(|o|o.record.source.clone())else{return;};
        let Some(rig)=self.rigs.get(&source).cloned()else{return;};
        ui.collapsing(lang.text("Character animation"),|ui|{
            ui.label(format!("{}: {} | {}: {}",lang.text("Joints"),rig.joint_count(),lang.text("Animation clips"),rig.clips().len()));
            ui.label(lang.text("CPU skinning preview; copies share the same source pose."));
            let player=self.rig_players.entry(source.clone()).or_default();
            let changed=player.controls(ui,lang,&rig,profile.period().max(std::time::Duration::from_millis(66)));
            let (clip,time)=(player.clip,player.time);
            let rest=ui.button(lang.text("Bind pose")).clicked();
            if changed||rest{
                // CPU-only first implementation: avoid re-uploading all
                // GPU assets every animation tick. Static GPU mode remains.
                self.gpu=None;
                if rest{self.rig_players.remove(&source);}
                self.notice=self.apply_rig_pose(&source,if rest{None}else{Some(clip)},time).err().unwrap_or_default();
            }
        });
    }
    pub fn show(&mut self,ui:&mut egui::Ui,lang:Language,profile:crate::state::Profile,root:Option<&Path>){
        ui.heading(lang.text("Editable scene"));
        if !self.gpu_attempted{
            self.gpu_attempted=true;
            match AsyncPreview::new(self.budget.clone(),false){
                Ok(gpu)=>{self.gpu=Some(gpu);self.dirty=true;}
                Err(e)=>self.backend_notice=format!("GPU initialization failed: {e}"),
            }
        }
        ui.horizontal_wrapped(|ui|{
            if ui.add_sized([46.,36.],egui::Button::new("−")).clicked(){self.camera_distance=viewport::zoom_distance(self.camera_distance,0.8);self.dirty=true;}
            if ui.add_sized([46.,36.],egui::Button::new("+")).clicked(){self.camera_distance=viewport::zoom_distance(self.camera_distance,1.25);self.dirty=true;}
            if ui.add_sized([110.,36.],egui::Button::new(lang.text("Focus selected"))).clicked(){self.focus_selected();}
            if ui.add_sized([110.,36.],egui::Button::new(lang.text(if self.view_only{"Editor controls"}else{"Large viewport"}))).clicked(){self.view_only=!self.view_only;}
        });
        use crate::state::Profile;
        ui.horizontal_wrapped(|ui|{
            ui.label(lang.text("Preview quality"));
            for (quality,label) in [(None,"Native"),(Some(Profile::Eco),"ECO"),(Some(Profile::Balanced),"Balanced"),(Some(Profile::High),"High"),(Some(Profile::Ultra),"Ultra")]{
                if ui.selectable_label(self.viewport_quality==quality,lang.text(label)).clicked(){self.viewport_quality=quality;self.dirty=true;}
            }
        });
        let profile=self.viewport_quality.unwrap_or(profile);
        ui.label(format!("{} — {} × {}",lang.text("Full source geometry and textures"),self.viewport_pixels.0,self.viewport_pixels.1));
        ui.horizontal_wrapped(|ui|{
            for (tool,label) in [(Tool::Orbit,"Orbit"),(Tool::Move,"Move"),(Tool::Rotate,"Rotate"),(Tool::Scale,"Scale")]{
                if ui.selectable_value(&mut self.tool,tool,lang.text(label)).changed(){self.finish_gesture();}
            }
            ui.checkbox(&mut self.grid,lang.text("Grid"));
            ui.checkbox(&mut self.snap,lang.text("Snap"));
        });
        let size=Vec2::new(ui.available_width().max(1.),viewport::viewport_height(ui.available_height()-22.,self.view_only));
        let pixels=viewport::preview_pixels(size,ui.ctx().pixels_per_point(),self.viewport_quality);
        if pixels!=self.viewport_pixels{self.viewport_pixels=pixels;self.dirty=true;}
        if self.vfx.tick(ui.input(|i|i.time),profile,&self.budget){self.dirty=true;}
        if self.vfx.playing(){ui.ctx().request_repaint_after(profile.period());}
        if let Err(e)=self.render(ui.ctx(),profile){self.texture=None;self.notice=e;}
        // Viewport sits outside the inspector scroll area, so touch
        // gestures and mouse wheel never compete with panel scrolling.
        self.viewport(ui,lang,size);
        if !self.backend_notice.is_empty(){ui.colored_label(Color32::LIGHT_RED,&self.backend_notice);}
        if !self.notice.is_empty(){ui.colored_label(Color32::LIGHT_RED,&self.notice);}
        if self.view_only{if self.dirty{ui.ctx().request_repaint();}return;}
        egui::ScrollArea::vertical().id_source("editable_inspector").show(ui,|ui|{
        egui::CollapsingHeader::new(lang.text("Scene objects")).default_open(true).show(ui,|ui|{
        ui.label(lang.text("Static objects and image sprites; no physics simulation in this editor yet."));
        ui.horizontal_wrapped(|ui|{
            if ui.button(lang.text("Add cube")).clicked(){self.notice=self.add("cube",None).err().unwrap_or_default();}
            if ui.add_enabled(self.selected.is_some(),egui::Button::new(lang.text("Duplicate object"))).clicked(){self.notice=self.duplicate().err().unwrap_or_default();}
            if ui.add_enabled(self.selected.is_some(),egui::Button::new(lang.text("Delete object"))).clicked(){self.notice=self.remove().err().unwrap_or_default();}
        });
        });
        ui.collapsing(lang.text("Rendering settings"),|ui|{
        ui.horizontal_wrapped(|ui|{
            if ui.selectable_label(self.gpu.is_none(),lang.text("CPU preview")).clicked(){
                self.gpu=None;self.backend_notice.clear();self.dirty=true;
            }
            if ui.selectable_label(self.gpu.is_some(),lang.text("GPU preview (experimental)")).clicked()&&self.gpu.is_none(){
                self.backend_notice.clear();
                match AsyncPreview::new(self.budget.clone(),false){
                    Ok(gpu)=>{self.gpu=Some(gpu);self.dirty=true;}
                    Err(e)=>self.backend_notice=format!("GPU initialization failed: {e}"),
                }
            }
            if ui.checkbox(&mut self.lit,lang.text("Directional light")).changed(){self.dirty=true;}
            if self.gpu.is_some(){
                if self.lit&&ui.checkbox(&mut self.pbr,lang.text("PBR direct light")).changed(){self.dirty=true;}
                if self.lit&&self.pbr&&ui.checkbox(&mut self.shadows,lang.text("Directional shadows")).changed(){self.dirty=true;}
                if self.lit&&self.pbr&&ui.checkbox(&mut self.hdr,lang.text("HDR and post processing")).changed(){self.dirty=true;}
                if self.lit&&self.pbr&&self.hdr{
                    self.dirty|=ui.checkbox(&mut self.sky,lang.text("Procedural sky")).changed();
                    self.dirty|=ui.add(egui::Slider::new(&mut self.hdr_settings.exposure,-4.0..=4.).text(lang.text("Exposure (EV)"))).changed();
                    self.dirty|=ui.add(egui::Slider::new(&mut self.hdr_settings.environment,0.0..=4.).text(lang.text("Environment reflection"))).changed();
                    self.dirty|=self.environment.show(ui,&self.budget);
                    self.dirty|=ui.add(egui::Slider::new(&mut self.hdr_settings.bloom,0.0..=2.).text(lang.text("Bloom gain"))).changed();
                    self.dirty|=ui.add(egui::Slider::new(&mut self.hdr_settings.threshold,0.0..=8.).text(lang.text("Bloom threshold"))).changed();
                }
                if self.lit{
                    self.dirty|=ui.add(egui::Slider::new(&mut self.light_yaw,-3.14159..=3.14159).text(lang.text("Light azimuth"))).changed();
                    self.dirty|=ui.add(egui::Slider::new(&mut self.light_elevation,-1.57..=1.57).text(lang.text("Light elevation"))).changed();
                }
                if self.lit&&ui.add(egui::Slider::new(&mut self.ambient,0.0..=1.).text(lang.text("Ambient"))).changed(){self.dirty=true;}
            }
        });
        ui.horizontal(|ui|{
            ui.label(lang.text("Background color"));
            let mut rgb=[self.background[0],self.background[1],self.background[2]];
            if ui.color_edit_button_srgb(&mut rgb).changed(){self.background=[rgb[0],rgb[1],rgb[2],255];self.dirty=true;}
        });
        });
        ui.collapsing(lang.text("Camera settings"),|ui|{
        if ui.add(egui::Slider::new(&mut self.camera_yaw,-std::f32::consts::PI..=std::f32::consts::PI).text(lang.text("Camera orbit"))).changed(){self.dirty=true;}
        if ui.add(egui::Slider::new(&mut self.camera_pitch,-1.4..=1.4).text(lang.text("Camera elevation"))).changed(){self.dirty=true;}
        if ui.add(egui::Slider::new(&mut self.camera_distance,viewport::MIN_DISTANCE..=viewport::MAX_DISTANCE).logarithmic(true).text(lang.text("Camera distance"))).changed(){self.dirty=true;}
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(self.history.can_undo(),egui::Button::new(lang.text("Undo transform"))).clicked(){self.undo_transform(false);}
            if ui.add_enabled(self.history.can_redo(),egui::Button::new(lang.text("Redo transform"))).clicked(){self.undo_transform(true);}
            if ui.add_enabled(self.selected.is_some(),egui::Button::new(lang.text("Focus selected"))).clicked(){
                self.focus_selected();
            }
            if ui.button(lang.text("Reset camera")).clicked(){self.camera_center=Vec3::new(0.,1.,0.);self.grid_floor=0.;self.camera_yaw=0.;self.camera_pitch=-0.25;self.camera_distance=8.;self.dirty=true;}
        });
        });
        self.animation_controls(ui,lang,profile);
        let selected=self.objects.iter().find(|o|Some(o.record.id)==self.selected).map(|o|o.record.transform().translation);
        if self.vfx.controls(ui,lang,&mut self.assets,&self.budget,profile,selected){self.invalidate_assets();}
        egui::CollapsingHeader::new(lang.text("Object properties")).default_open(true).show(ui,|ui|{
        ui.label(format!("{}: {}",lang.text("Objects"),self.objects.len()));
        egui::ScrollArea::vertical().id_source("editable_objects").max_height(150.).show(ui,|ui|{
            for o in &self.objects{
                if ui.selectable_label(self.selected==Some(o.record.id),format!("#{} {}",o.record.id,o.record.source)).clicked(){self.selected=Some(o.record.id);}
            }
        });
        ui.checkbox(&mut self.uniform_scale,lang.text("Uniform scale"));
        if let Some(o)=self.objects.iter_mut().find(|o|Some(o.record.id)==self.selected){
            let mut r=o.record.clone();let mut changed=false;
            ui.label(lang.text("Position"));
            ui.horizontal_wrapped(|ui|{
                for (label,v) in ["X","Y","Z"].into_iter().zip(r.position.iter_mut()){
                    changed|=ui.add(egui::DragValue::new(v).prefix(format!("{label} ")).speed(0.05).clamp_range(-10000.0..=10000.)).changed();
                }
            });
            changed|=ui.add(egui::Slider::new(&mut r.yaw,-std::f32::consts::TAU..=std::f32::consts::TAU).text(lang.text(if image_source(&r.source){"Rotation Z (rad)"}else{"Yaw"}))).changed();
            ui.label(lang.text("Scale"));
            ui.horizontal_wrapped(|ui|{
                for (label,factor) in [("×0.5",0.5),("×0.8",0.8),("×1.25",1.25),("×2",2.)]{
                    if ui.add_sized([55.,34.],egui::Button::new(label)).clicked(){for v in &mut r.scale{*v=(*v*factor).clamp(0.0001,1000.);}changed=true;}
                }
                if ui.button(lang.text("Reset scale")).clicked(){r.scale=[1.;3];changed=true;}
            });
            ui.horizontal_wrapped(|ui|{
                for (label,v) in ["X","Y","Z"].into_iter().zip(r.scale.iter_mut()){
                    changed|=ui.add(egui::DragValue::new(v).prefix(format!("{label} ")).speed(0.01).clamp_range(0.0001..=1000.)).changed();
                }
            });
            if changed&&r.valid(){
                let edit=Edit{id:r.id,before:o.record.pose(),after:r.pose()};
                if let Some(t)=self.world.get_mut::<Transform>(o.entity){*t=r.transform();o.record=r;self.history.record(edit);self.dirty=true;}
            }
        }
        });
        ui.collapsing(lang.text("Object material"),|ui|self.material_controls(ui,lang,root));
        // Request one new frame after editing properties below the viewport.
        if self.dirty{ui.ctx().request_repaint();}
        if let Some(gpu)=&self.gpu{
            ui.label(format!("{}: {} | {}: {} KiB",lang.text(if gpu.hardware(){"Hardware GPU"}else{"Software adapter"}),gpu.label(),
                lang.text("Tracked GPU resources"),gpu.resident_bytes()/1024));
            ui.label(format!("{}: {:.1} ms",lang.text("GPU worker frame time"),gpu.last_ms()));
            ui.label(lang.text("Worker render/readback; asset uploads still synchronous. Not display FPS."));
            if gpu.pending(){ui.label(lang.text("GPU frame pending"));}
        }else{ui.label(lang.text("CPU preview: full source geometry, no triangle reduction."));}
        if !self.backend_notice.is_empty(){
            ui.colored_label(Color32::LIGHT_RED,format!("{}: {}",lang.text("CPU fallback"),self.backend_notice));
        }
        });
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn tiny_and_large_imports_are_visible_after_focus(){
        use oe_import::{static_mesh::{self,Format},glb::GlbLimits};
        for size in [0.0001f32,0.01,1.,1000.]{
            let budget=Budget::new(64*1024*1024);
            let obj=format!("v {} {} 0\nv {} {} 0\nv 0 {} 0\nf 1 2 3\n",-size,-size,size,-size,size);
            let mesh=static_mesh::decode(obj.as_bytes(),Format::Obj,GlbLimits::default(),&budget).unwrap();
            let mut scene=SceneEditor::new(budget.clone());
            scene.add("triangle.obj",Some(&mesh)).unwrap();
            scene.focus_selected();
            let cam=scene.camera();
            scene.extract_draws();
            let mut frame=Frame::new(384,216,&budget).unwrap();
            frame.clear([15,20,31,255]);
            frame.draw_cutout(&scene.assets,&scene.draws,cam.view_projection(),PREVIEW_TRIANGLES).unwrap();
            let filled=frame.rgba().chunks_exact(4).filter(|p|*p!=[15,20,31,255]).count();
            assert!(filled>1500,"size {size}, visible pixels {filled}");
        }
    }
    #[test]fn animation_updates_scene_geometry_and_bounds(){
        let budget=Budget::new(64*1024*1024);
        let mut scene=SceneEditor::new(budget.clone());
        scene.add("cube",None).unwrap();
        let id=scene.meshes["cube"];
        use oe_core::skeletal::{Rig,Node,Joint,SkinVertex,Clip,Track,Path,Mode};
        let verts=scene.assets.mesh(id).unwrap().vertices().iter().copied().map(|vertex|SkinVertex{
            vertex,node:0,joints:[0;4],weights:[1.,0.,0.,0.]
        }).collect();
        let nodes=vec![Node{parent:None,rest:Transform::default(),matrix:None}];
        let joints=vec![Joint{node:0,inverse_bind:oe_core::math::Mat4::IDENTITY}];
        let clips=vec![Clip{name:"move".into(),tracks:vec![Track{node:0,path:Path::Translation,mode:Mode::Linear,times:vec![0.,1.],values:vec![[0.;4],[2.,0.,0.,0.]]}]}];
        let rig=Rig::new(nodes,joints,verts,clips,&budget).unwrap();
        scene.rigs.insert("cube".into(),std::sync::Arc::new(rig));
        let before=scene.assets.mesh(id).unwrap().bounds();
        let used=budget.used();scene.apply_rig_pose("cube",Some(0),0.5).unwrap();
        let after=scene.assets.mesh(id).unwrap().bounds();
        assert_eq!(after.min.x,before.min.x+1.);assert_eq!(after.max.x,before.max.x+1.);
        assert_eq!(budget.used(),used);
        scene.apply_rig_pose("cube",None,0.).unwrap();
        assert_eq!(scene.assets.mesh(id).unwrap().bounds().min,before.min);
        scene.remove().unwrap();assert_eq!(budget.used(),0);
    }
    #[test]fn create_duplicate_delete_restore(){
        let budget=Budget::new(1024*1024);
        let mut scene=SceneEditor::new(budget.clone());
        scene.add("cube",None).unwrap();let used=budget.used();assert!(used>0);
        scene.duplicate().unwrap();assert_eq!(scene.records().len(),2);assert_eq!(budget.used(),used);
        let records=scene.records();assert_ne!(records[0].id,records[1].id);
        let restored=SceneEditor::restore(&records,None,budget.clone()).unwrap();assert_eq!(restored.records(),records);
        assert!(SceneEditor::restore(&[records[0].clone(),records[0].clone()],None,budget.clone()).is_err());
        scene.remove().unwrap();scene.selected=Some(records[0].id);scene.remove().unwrap();
        drop(restored);assert_eq!(budget.used(),0);
    }
    #[test]fn materials_are_independent_and_png_is_shared_and_restored(){
        let root=std::env::temp_dir().join(format!("oe-material-scene-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        const PNG:&[u8]=&[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,8,6,0,0,0,31,21,196,137,0,0,0,13,73,68,65,84,120,156,99,120,61,81,227,63,0,6,179,2,164,103,21,220,18,0,0,0,0,73,69,78,68,174,66,96,130];
        std::fs::write(root.join("stone.png"),PNG).unwrap();
        let budget=Budget::new(64*1024*1024);
        let image=crate::imports::load_image(&root.join("stone.png"),&budget).unwrap();
        let mut scene=SceneEditor::new(budget.clone());
        scene.add("cube",None).unwrap();
        let first=scene.selected.unwrap();
        scene.assign_texture("stone.png",&image).unwrap();
        scene.apply_material(MaterialSpec{tint:Some([255;4]),texture:Some("stone.png".into()),..MaterialSpec::default()},None).unwrap();
        let frame=scene.test_frame();
        assert!(frame.rgba().chunks_exact(4).any(|p|p==image.rgba()));
        drop(frame);
        scene.set_normal_map(Some("stone.png"),Some(&image)).unwrap();
        let mut spec=scene.records()[0].material.clone();spec.alpha=AlphaMode::Blend;
        scene.apply_material(spec,None).unwrap();
        let used=budget.used();
        scene.duplicate().unwrap();
        let second=scene.selected.unwrap();
        assert_eq!(budget.used(),used);
        assert_eq!(scene.textures.len(),1);
        scene.apply_material(MaterialSpec{tint:Some([10,20,30,255]),texture:Some("stone.png".into()),..MaterialSpec::default()},None).unwrap();
        assert_eq!(scene.assets.material(MaterialId(first)).unwrap().color,[255;4]);
        assert_eq!(scene.assets.material(MaterialId(second)).unwrap().color,[10,20,30,255]);
        let records=scene.records();
        let restored=SceneEditor::restore(&records,Some(&root),budget.clone()).unwrap();
        assert_eq!(restored.records(),records);
        assert_eq!(restored.textures.len(),1);
        assert!(restored.assets.normal_map(MaterialId(first)).is_some());
        assert_eq!(restored.assets.alpha_mode(MaterialId(first)),AlphaMode::Blend);
        assert_eq!(restored.assets.alpha_mode(MaterialId(second)),AlphaMode::Mask);
        assert!(restored.assets.normal_map(MaterialId(second)).is_none());
        let before=scene.records();
        assert!(scene.apply_material(MaterialSpec{tint:None,texture:Some("missing.png".into()),..MaterialSpec::default()},None).is_err());
        assert_eq!(scene.records(),before);
        assert!(scene.assign_texture("../escape.png",&image).is_err());
        scene.apply_material(MaterialSpec::default(),None).unwrap();
        assert_eq!(scene.textures.len(),1);
        scene.selected=Some(first);scene.remove().unwrap();
        assert!(scene.textures.is_empty());
        scene.selected=Some(second);scene.remove().unwrap();
        drop(restored);drop(scene);drop(image);assert_eq!(budget.used(),0);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]fn viewport_pick_and_transform_history(){
        let mut s=SceneEditor::new(Budget::new(1024*1024));
        s.add("cube",None).unwrap();let id=s.selected.unwrap();
        let before=s.pose(id).unwrap();
        let after=Pose{position:[0.,1.,-2.],..before};
        assert!(s.change_pose(id,after));
        s.history.record(Edit{id,before,after});
        assert_eq!(s.pick(Ray::new(Vec3::new(0.,1.,5.),Vec3::new(0.,0.,-1.)).unwrap()),Some(id));
        s.undo_transform(false);assert_eq!(s.pose(id),Some(before));
        s.undo_transform(true);assert_eq!(s.pose(id),Some(after));
        assert!(!s.change_pose(id,Pose{scale:[0.;3],..after}));
        s.remove().unwrap();assert!(!s.history.can_undo());
    }
    #[test]fn reject_path_and_missing_asset(){
        let b=Budget::new(4096);let mut s=SceneEditor::new(b.clone());
        assert!(s.add("../test.glb",None).is_err());assert!(s.add("missing.glb",None).is_err());
        assert!(s.records().is_empty());assert_eq!(b.used(),0);
    }
}
