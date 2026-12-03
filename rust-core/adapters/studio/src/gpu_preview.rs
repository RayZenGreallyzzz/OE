//! Opt-in on-demand GPU preview. Separate device; synchronous readback.
//! Retain uploaded assets across transform/camera changes, release on CPU switch.
use oe_core::{assets::{Assets,Material},budget::Budget,compute::{ComputeBackend,DeviceKind},
    lighting::DirectionalLight,math::{Mat4,Vec3},render::{Draw,MaterialId}};
use oe_gpu::{Gpu,graphics::{FrameTarget,GraphicsResources,RenderLimits,RenderedImage,PbrView}};

pub(crate) struct GpuPreview{
    // Drop resources before the creating device.
    resources:Option<GraphicsResources>,
    target:Option<FrameTarget>,
    gpu:Gpu,
}
impl GpuPreview{
    pub fn new(budget:Budget,software:bool)->Result<Self,String>{
        let gpu=Gpu::new(budget,software).map_err(|e|format!("{e:?}"))?;
        Ok(Self{resources:None,target:None,gpu})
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
    pub fn render(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,size:(u32,u32),
        limits:RenderLimits,lit:bool,ambient:f32,direction:Vec3,pbr:Option<PbrView<'_>>)->Result<RenderedImage,String>{
        if self.resources.is_none(){
            self.resources=Some(self.gpu.prepare_graphics_cutout(assets,draws,limits)
                .map_err(|e|format!("{e:?}"))?);
        }
        if self.target.as_ref().map(|t|(t.width(),t.height()))!=Some(size){
            self.target=None;
            self.target=Some(self.gpu.create_frame_target(size.0,size.1).map_err(|e|format!("{e:?}"))?);
        }
        let light=if lit{Some(DirectionalLight::new(direction,ambient)
            .ok_or("Invalid ambient light")?)}else{None};
        let resources=self.resources.as_ref().expect("prepared");
        let target=self.target.as_mut().expect("prepared");
        if let Some(view)=pbr{
            self.gpu.render_to_target_pbr(resources,target,draws,vp,[15,20,31,255],limits,view)
        }else{
            self.gpu.render_to_target_lit(resources,target,draws,vp,[15,20,31,255],limits,light)
        }.map_err(|e|format!("{e:?}"))?;
        self.gpu.read_target(target).map_err(|e|format!("{e:?}"))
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
        let image=p.render(&assets,&[draw],camera.view_projection(),(160,90),RenderLimits::default(),false,0.25,Vec3::new(0.,0.,1.),None).unwrap();
        assert!(image.rgba().chunks_exact(4).any(|x|x==[230,154,76,255]));
        drop(image);
        let retained=p.resident_bytes();
        assert!(retained>0);assert_eq!(budget.used(),baseline+retained);
        let image=p.render(&assets,&[draw],camera.view_projection(),(160,90),RenderLimits::default(),true,0.25,Vec3::new(0.,0.,1.),None).unwrap();
        drop(image);assert_eq!(p.resident_bytes(),retained);
        p.update_tint(MaterialId(1),Material{color:[40,190,90,255],texture:None});
        assert_eq!(p.resident_bytes(),retained);
        let image=p.render(&assets,&[draw],camera.view_projection(),(160,90),RenderLimits::default(),false,0.25,Vec3::new(0.,0.,1.),None).unwrap();
        assert!(image.rgba().chunks_exact(4).any(|x|x==[40,190,90,255]));
        drop(image);assert_eq!(budget.used(),baseline+retained);
        p.invalidate_assets();assert!(p.resident_bytes()<retained);
        drop(p);assert_eq!(budget.used(),baseline);
    }
}
