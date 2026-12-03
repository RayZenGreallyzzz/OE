//! Opt-in on-demand GPU preview. Separate device; synchronous readback.
//! Retain uploaded assets across transform/camera changes, release on CPU switch.
use oe_core::{assets::Assets,budget::Budget,compute::{ComputeBackend,DeviceKind},
    lighting::DirectionalLight,math::{Mat4,Vec3},render::Draw};
use oe_gpu::{Gpu,graphics::{FrameTarget,GraphicsResources,RenderLimits,RenderedImage}};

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
    pub fn resident_bytes(&self)->usize{
        self.resources.as_ref().map_or(0,GraphicsResources::resident_bytes)
            +self.target.as_ref().map_or(0,FrameTarget::resident_bytes)
    }
    pub fn render(&mut self,assets:&Assets,draws:&[Draw],vp:Mat4,size:(u32,u32),
        limits:RenderLimits,lit:bool,ambient:f32)->Result<RenderedImage,String>{
        if self.resources.is_none(){
            self.resources=Some(self.gpu.prepare_graphics_cutout(assets,draws,limits)
                .map_err(|e|format!("{e:?}"))?);
        }
        if self.target.as_ref().map(|t|(t.width(),t.height()))!=Some(size){
            self.target=None;
            self.target=Some(self.gpu.create_frame_target(size.0,size.1).map_err(|e|format!("{e:?}"))?);
        }
        let light=if lit{Some(DirectionalLight::new(Vec3::new(-0.5,0.8,1.),ambient)
            .ok_or("Invalid ambient light")?)}else{None};
        let resources=self.resources.as_ref().expect("prepared");
        let target=self.target.as_mut().expect("prepared");
        self.gpu.render_to_target_lit(resources,target,draws,vp,[15,20,31,255],limits,light)
            .map_err(|e|format!("{e:?}"))?;
        self.gpu.read_target(target).map_err(|e|format!("{e:?}"))
    }
}
