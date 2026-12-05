//! Opt-in on-demand GPU preview. Separate device; bounded worker for frame rendering/readback.
//! Retain uploaded assets across transform/camera changes, release on CPU switch.
use oe_core::{assets::{Assets,Material},budget::Budget,compute::{ComputeBackend,DeviceKind},
    lighting::DirectionalLight,math::{Mat4,Vec3},render::{Draw,MaterialId}};
use oe_gpu::{Gpu,graphics::{FrameTarget,GraphicsResources,RenderLimits,RenderedImage,PbrView,HdrView,PbrSurface,ShadowView,HdrSettings,SkyView}};
use std::{collections::HashMap,sync::{mpsc,Arc},time::{Instant,Duration}};
use oe_core::environment::{Radiance,IblMaps};

pub(crate) struct GpuPreview{
    // Drop resources before the creating device.
    resources:Option<GraphicsResources>,
    target:Option<FrameTarget>,
    gpu:Gpu,
    hdr_active:bool,msaa:bool,environment:Option<Arc<IblMaps>>,
}
impl GpuPreview{
    pub fn new(budget:Budget,software:bool)->Result<Self,String>{
        let gpu=Gpu::new(budget,software).map_err(|e|format!("{e:?}"))?;
        Ok(Self{resources:None,target:None,gpu,hdr_active:false,msaa:!software,environment:None})
    }
    pub fn label(&self)->String{format!("{} ({:?})",self.gpu.name(),self.gpu.kind())}
    pub fn hardware(&self)->bool{self.gpu.kind()==DeviceKind::Gpu}
    pub fn invalidate_assets(&mut self){self.resources=None;}
    pub fn update_tint(&mut self,id:MaterialId,material:Material){
        if self.resources.as_mut().is_some_and(|r|!r.update_tint(id,material)){self.resources=None;}
    }
    pub fn resident_bytes(&self)->usize{
        self.resources.as_ref().map_or(0,GraphicsResources::resident_bytes)
            +self.target.as_ref().map_or(0,FrameTarget::resident_bytes)
    }
    #[cfg(test)]
    pub fn render(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,size:(u32,u32),
        limits:RenderLimits,lit:bool,ambient:f32,direction:Vec3,pbr:Option<PbrView<'_>>,hdr:Option<HdrView<'_>>,clear:[u8;4],extra_snapshot:&[Draw])->Result<RenderedImage,String>{
        self.prepare(assets,draws,size,limits,hdr.is_some(),extra_snapshot)?;
        self.draw(draws,vp,limits,lit,ambient,direction,pbr,hdr,clear)
    }
    fn prepare(&mut self,assets:&Assets,draws:&[Draw],size:(u32,u32),limits:RenderLimits,hdr:bool,extra_snapshot:&[Draw])->Result<(),String>{
        if self.hdr_active!=hdr{self.resources=None;self.target=None;self.hdr_active=hdr;}
        if self.resources.is_none(){
            let mut upload=Vec::new();
            upload.try_reserve_exact(draws.len()+extra_snapshot.len()).map_err(|e|e.to_string())?;
            upload.extend_from_slice(draws);upload.extend_from_slice(extra_snapshot);
            let mut resources=if self.hdr_active&&self.msaa{self.gpu.prepare_graphics_hdr_msaa(assets,&upload,limits)}else if self.hdr_active{self.gpu.prepare_graphics_hdr(assets,&upload,limits)}else if self.msaa{self.gpu.prepare_graphics_msaa(assets,&upload,limits)}else{self.gpu.prepare_graphics_cutout(assets,&upload,limits)}
                .map_err(|e|format!("{e:?}"))?;
            if hdr{self.gpu.set_environment(&mut resources,self.environment.as_deref()).map_err(|e|format!("{e:?}"))?;}
            self.resources=Some(resources);
        }
        if self.target.as_ref().map(|t|(t.width(),t.height()))!=Some(size){
            self.target=None;
            let mut target=if self.msaa&&hdr{self.gpu.create_frame_target_hdr_msaa(size.0,size.1)}else if self.msaa{self.gpu.create_frame_target_msaa(size.0,size.1)}else{self.gpu.create_frame_target(size.0,size.1)}.map_err(|e|format!("{e:?}"))?;
            target.cache_attachments(true);
            self.target=Some(target);
        }
        Ok(())
    }
    fn draw(&mut self,draws:&[Draw],vp:Mat4,limits:RenderLimits,lit:bool,ambient:f32,direction:Vec3,
        pbr:Option<PbrView<'_>>,hdr:Option<HdrView<'_>>,clear:[u8;4])->Result<RenderedImage,String>{
        let light=if lit{Some(DirectionalLight::new(direction,ambient)
            .ok_or("Invalid ambient light")?)}else{None};
        let resources=self.resources.as_ref().expect("prepared");
        let target=self.target.as_mut().expect("prepared");
        if let Some(hdr)=hdr{
            let view=pbr.ok_or("HDR requires PBR lighting")?;
            self.gpu.render_to_target_hdr(resources,target,draws,vp,clear,limits,view,hdr)
        }else if let Some(view)=pbr{
            self.gpu.render_to_target_pbr(resources,target,draws,vp,clear,limits,view)
        }else{
            self.gpu.render_to_target_lit(resources,target,draws,vp,clear,limits,light)
        }.map_err(|e|format!("{e:?}"))?;
        self.gpu.read_target_cached(target).map_err(|e|format!("{e:?}"))
    }
}

struct OwnedPbr{eye:Vec3,light:DirectionalLight,surfaces:HashMap<MaterialId,PbrSurface>,shadow:Option<ShadowView>}
struct OwnedHdr{settings:HdrSettings,emission:HashMap<MaterialId,u8>,sky:Option<SkyView>}
struct FrameJob{state:GpuPreview,draws:Vec<Draw>,vp:Mat4,limits:RenderLimits,lit:bool,ambient:f32,direction:Vec3,
    pbr:Option<OwnedPbr>,hdr:Option<OwnedHdr>,clear:[u8;4]}
struct Completed{state:GpuPreview,image:Result<RenderedImage,String>,elapsed:Duration}
/// At most one submitted frame. Snapshot preparation is still synchronous;
/// the worker owns the GPU state while rendering and mapping readback.
pub(crate) struct AsyncPreview{
    idle:Option<GpuPreview>,submit:mpsc::SyncSender<FrameJob>,receive:mpsc::Receiver<Completed>,
    pending:bool,invalidate:bool,tints:HashMap<MaterialId,Material>,label:String,hardware:bool,
    bytes:usize,last_ms:f64,environment:Option<Arc<IblMaps>>,
}
impl AsyncPreview{
    pub fn new(budget:Budget,software:bool)->Result<Self,String>{
        let state=GpuPreview::new(budget,software)?;
        let label=state.label();let hardware=state.hardware();
        let (submit,jobs)=mpsc::sync_channel::<FrameJob>(1);
        let (results,receive)=mpsc::sync_channel::<Completed>(1);
        std::thread::Builder::new().name("oe-preview".into()).spawn(move||{
            while let Ok(mut j)=jobs.recv(){
                let start=Instant::now();
                let pbr=j.pbr.as_ref().map(|p|PbrView{eye:p.eye,light:p.light,surfaces:&p.surfaces,shadow:p.shadow});
                let hdr=j.hdr.as_ref().map(|h|HdrView{settings:h.settings,emission:&h.emission,sky:h.sky});
                let image=j.state.draw(&j.draws,j.vp,j.limits,j.lit,j.ambient,j.direction,pbr,hdr,j.clear);
                if results.send(Completed{state:j.state,image,elapsed:start.elapsed()}).is_err(){break;}
            }
        }).map_err(|e|e.to_string())?;
        Ok(Self{idle:Some(state),submit,receive,pending:false,invalidate:false,tints:HashMap::new(),
            label,hardware,bytes:0,last_ms:0.,environment:None})
    }
    pub fn label(&self)->&str{&self.label}
    pub fn hardware(&self)->bool{self.hardware}
    pub fn pending(&self)->bool{self.pending}
    pub fn resident_bytes(&self)->usize{self.idle.as_ref().map_or(self.bytes,GpuPreview::resident_bytes)}
    pub fn last_ms(&self)->f64{self.last_ms}
    pub fn set_environment(&mut self,maps:Option<Arc<IblMaps>>){
        if match (&self.environment,&maps){(None,None)=>true,(Some(a),Some(b))=>Arc::ptr_eq(a,b),_=>false}{return;}
        self.environment=maps;self.invalidate_assets();
    }
    pub fn invalidate_assets(&mut self){
        if let Some(state)=&mut self.idle{state.invalidate_assets();}
        else{self.invalidate=true;self.tints.clear();}
    }
    pub fn update_tint(&mut self,id:MaterialId,material:Material){
        if let Some(state)=&mut self.idle{state.update_tint(id,material);}
        else if !self.invalidate{self.tints.insert(id,material);}
    }
    pub fn poll(&mut self)->Result<Option<RenderedImage>,String>{
        if !self.pending{return Ok(None);}
        match self.receive.try_recv(){
            Ok(mut done)=>{
                self.pending=false;self.last_ms=done.elapsed.as_secs_f64()*1000.;
                let stale=self.invalidate||!self.tints.is_empty();
                if self.invalidate{done.state.invalidate_assets();}
                else{for (id,m) in self.tints.drain(){done.state.update_tint(id,m);}}
                self.invalidate=false;self.tints.clear();
                self.bytes=done.state.resident_bytes();self.idle=Some(done.state);
                done.image.map(|image|if stale{None}else{Some(image)})
            },
            Err(mpsc::TryRecvError::Empty)=>Ok(None),
            Err(mpsc::TryRecvError::Disconnected)=>{self.pending=false;Err("GPU worker disconnected".into())}
        }
    }
    pub fn submit(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,size:(u32,u32),limits:RenderLimits,
        lit:bool,ambient:f32,direction:Vec3,pbr:Option<PbrView<'_>>,hdr:Option<HdrView<'_>>,clear:[u8;4],extra_snapshot:&[Draw])->Result<(),String>{
        if self.pending{return Err("GPU frame already pending".into());}
        let state=self.idle.as_mut().ok_or("GPU worker has no idle state")?;
        state.environment=self.environment.clone();
        state.prepare(assets,draws,size,limits,hdr.is_some(),extra_snapshot)?;
        self.bytes=state.resident_bytes();
        let mut owned=Vec::new();owned.try_reserve_exact(draws.len()).map_err(|e|e.to_string())?;
        owned.extend_from_slice(draws);
        let pbr=pbr.map(|p|OwnedPbr{eye:p.eye,light:p.light,surfaces:p.surfaces.clone(),shadow:p.shadow});
        let hdr=hdr.map(|h|OwnedHdr{settings:h.settings,emission:h.emission.clone(),sky:h.sky});
        let job=FrameJob{state:self.idle.take().expect("idle"),draws:owned,vp,limits,lit,ambient,direction,pbr,hdr,clear};
        self.submit.try_send(job).map_err(|_|"GPU worker unavailable".to_owned())?;
        self.pending=true;Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use oe_core::{assets::{Material,cube},camera::Camera,ecs::World,math::{Quat,Transform},
        render::{MeshId,MaterialId}};
    // Explicit CI Vulkan software test, not a physical GPU benchmark.
    #[test]
    #[ignore = "requires a Vulkan software adapter"]
    fn studio_gpu_preview_worker_one_frame_and_release(){
        let budget=Budget::new(16*1024*1024);let mut assets=Assets::new(budget.clone(),2);
        let (v,i)=cube();assets.add_mesh(MeshId(1),&v,&i).unwrap();
        assets.add_material(MaterialId(1),Material{color:[230,154,76,255],texture:None}).unwrap();
        let mut world=World::new(1);let entity=world.spawn().unwrap();
        let d=Draw{entity,mesh:MeshId(1),material:MaterialId(1),
            model:Transform{translation:Vec3::new(0.,0.,-3.),..Transform::default()}.matrix()};
        let vp=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,1.,0.1,100.).unwrap().view_projection();
        let baseline=budget.used();let mut p=AsyncPreview::new(budget.clone(),true).unwrap();
        let clear=[0,0,0,255];let direction=Vec3::new(0.,0.,1.);
        let submit=|p:&mut AsyncPreview|p.submit(&assets,&[d],vp,(65,65),RenderLimits::default(),false,0.,direction,None,None,clear,&[]);
        submit(&mut p).unwrap();assert!(p.pending());assert!(submit(&mut p).is_err());
        let deadline=Instant::now()+Duration::from_secs(30);
        let image=loop{
            if let Some(i)=p.poll().unwrap(){break i;}
            assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));
        };
        assert!(image.rgba().chunks_exact(4).any(|c|c==[230,154,76,255]));drop(image);
        let bytes=p.resident_bytes();assert_eq!(budget.used(),baseline+bytes);
        submit(&mut p).unwrap();p.invalidate_assets();
        while p.pending(){assert!(p.poll().unwrap().is_none());assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));}
        assert!(p.resident_bytes()<bytes);
        drop(p);assert_eq!(budget.used(),baseline);
    }
    #[test]
    #[ignore = "requires a Vulkan software adapter"]
    fn studio_gpu_preview_preloads_particle_palette(){
        let budget=Budget::new(16*1024*1024);let mut assets=Assets::new(budget.clone(),4);
        let (v,i)=oe_core::assets::quad();assets.add_mesh(MeshId(1),&v,&i).unwrap();
        for (id,color) in [(1,[255,0,0,128]),(2,[0,255,0,128])]{
            assets.add_material(MaterialId(id),Material{color,texture:None}).unwrap();
            assets.set_alpha_mode(MaterialId(id),oe_core::assets::AlphaMode::Blend).unwrap();
        }
        let mut world=World::new(1);let entity=world.spawn().unwrap();
        let model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        let palette=[Draw{entity,mesh:MeshId(1),material:MaterialId(1),model},Draw{entity,mesh:MeshId(1),material:MaterialId(2),model}];
        let vp=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,1.,0.1,100.).unwrap().view_projection();
        let baseline=budget.used();let mut p=GpuPreview::new(budget.clone(),true).unwrap();
        let clear=[0,0,0,255];let direction=Vec3::new(0.,0.,1.);
        let blank=p.render(&assets,&[],vp,(65,65),RenderLimits::default(),false,0.,direction,None,None,clear,&palette).unwrap();
        assert!(blank.rgba().chunks_exact(4).all(|x|x==clear));drop(blank);
        let retained=p.resident_bytes();
        for (d,channel) in [(palette[0],0),(palette[1],1)]{
            let frame=p.render(&assets,&[d],vp,(65,65),RenderLimits::default(),false,0.,direction,None,None,clear,&palette).unwrap();
            let c=&frame.rgba()[(32*65+32)*4..(32*65+32)*4+4];assert!((126..=130).contains(&c[channel]));
            drop(frame);assert_eq!(p.resident_bytes(),retained);
        }
        drop(p);assert_eq!(budget.used(),baseline);
    }
    #[test]
    #[ignore = "requires a Vulkan software adapter"]
    fn studio_gpu_preview_reuses_and_releases_resources(){
        let budget=Budget::new(16*1024*1024);
        let mut assets=Assets::new(budget.clone(),2);
        let (v,i)=cube();
        assets.add_mesh(MeshId(1),&v,&i).unwrap();
        assets.add_material(MaterialId(1),Material{color:[230,154,76,255],texture:None}).unwrap();
        let mut world=World::new(1);
        let entity=world.spawn().unwrap();
        let draw=Draw{entity,mesh:MeshId(1),material:MaterialId(1),
            model:Transform{translation:Vec3::new(0.,0.,-3.),..Transform::default()}.matrix()};
        let camera=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,16./9.,0.1,100.).unwrap();
        let baseline=budget.used();
        let mut p=GpuPreview::new(budget.clone(),true).unwrap();
        let image=p.render(&assets,&[draw],camera.view_projection(),(160,90),RenderLimits::default(),false,0.25,Vec3::new(0.,0.,1.),None,None,[15,20,31,255],&[]).unwrap();
        assert!(image.rgba().chunks_exact(4).any(|x|x==[230,154,76,255]));
        drop(image);
        let retained=p.resident_bytes();
        assert!(retained>0);assert_eq!(budget.used(),baseline+retained);
        let image=p.render(&assets,&[draw],camera.view_projection(),(160,90),RenderLimits::default(),true,0.25,Vec3::new(0.,0.,1.),None,None,[15,20,31,255],&[]).unwrap();
        drop(image);assert_eq!(p.resident_bytes(),retained);
        p.update_tint(MaterialId(1),Material{color:[40,190,90,255],texture:None});
        assert_eq!(p.resident_bytes(),retained);
        let image=p.render(&assets,&[draw],camera.view_projection(),(160,90),RenderLimits::default(),false,0.25,Vec3::new(0.,0.,1.),None,None,[15,20,31,255],&[]).unwrap();
        assert!(image.rgba().chunks_exact(4).any(|x|x==[40,190,90,255]));
        drop(image);assert_eq!(budget.used(),baseline+retained);
        p.invalidate_assets();assert!(p.resident_bytes()<retained);
        drop(p);assert_eq!(budget.used(),baseline);
    }
}

/// Shared HDR control for both viewports. Original panorama is retained;
/// convolution quality can be chosen independently of source dimensions.
/// File path is explicit; no automatic external-storage permission request.
pub(crate) struct EnvironmentControl{
    path:String,width:u32,samples:u32,source:Option<Radiance>,maps:Option<Arc<IblMaps>>,notice:String,
}
impl Default for EnvironmentControl{
    fn default()->Self{Self{path:String::new(),width:128,samples:64,source:None,maps:None,notice:String::new()}}
}
impl EnvironmentControl{
    pub fn maps(&self)->Option<Arc<IblMaps>>{self.maps.clone()}
    fn load(&self,budget:&Budget)->Result<(Radiance,Arc<IblMaps>),String>{
        use std::io::Read;
        let mut file=std::fs::File::open(self.path.trim()).map_err(|e|e.to_string())?;
        let meta=file.metadata().map_err(|e|e.to_string())?;
        if !meta.is_file(){return Err("Expected regular HDR file".into());}
        let n=usize::try_from(meta.len()).map_err(|_|"HDR file too large")?;
        let _input=budget.reserve(n).map_err(|e|format!("{e:?}"))?;
        let mut bytes=Vec::new();bytes.try_reserve_exact(n).map_err(|e|e.to_string())?;bytes.resize(n,0);
        file.read_exact(&mut bytes).map_err(|e|e.to_string())?;
        let mut extra=[0;1];if file.read(&mut extra).map_err(|e|e.to_string())?!=0{return Err("HDR file changed during read".into());}
        let source=oe_import::hdr::decode_rgbe(&bytes,budget)?;
        let maps=IblMaps::bake(&source,self.width,self.width/2,self.samples,budget).map_err(|e|format!("{e:?}"))?;
        Ok((source,Arc::new(maps)))
    }
    pub fn show(&mut self,ui:&mut eframe::egui::Ui,budget:&Budget)->bool{
        let mut changed=false;
        ui.collapsing("HDRI / IBL",|ui|{
            ui.label("Radiance .hdr — file path");
            ui.text_edit_singleline(&mut self.path);
            ui.horizontal_wrapped(|ui|{
                ui.label("IBL resolution");
                for w in [64,128,256,512]{ui.selectable_value(&mut self.width,w,format!("{w} × {}",w/2));}
            });
            ui.add(eframe::egui::Slider::new(&mut self.samples,16..=256).text("IBL samples"));
            if ui.button("Load HDRI / bake IBL").clicked(){
                match self.load(budget){
                    Ok((source,maps))=>{self.source=Some(source);self.maps=Some(maps);self.notice.clear();changed=true;}
                    Err(e)=>self.notice=e,
                }
            }
            if let Some(source)=&self.source{
                ui.label(format!("HDR source: {} × {} (linear float)",source.width(),source.height()));
                if ui.button("Use procedural environment").clicked(){self.source=None;self.maps=None;self.notice.clear();changed=true;}
            }
            if !self.notice.is_empty(){ui.colored_label(eframe::egui::Color32::YELLOW,&self.notice);}
        });
        changed
    }
}
