//! Surface-compatible GPU initialization and direct presentation of retained frames.
use super::{Gpu,graphics::FrameTarget,hud::HudText,transfer_backend};
use wgpu::util::DeviceExt;
use oe_core::{budget::Budget,compute::ComputeError,device_buffer::TransferError};
use std::sync::Arc;

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum PresentStatus {Presented,Suspended,Timeout,Reconfigured}
#[derive(Debug)]
pub enum PresentError {
    Init(ComputeError), Transfer(TransferError), UnsupportedSurface, OutOfMemory,
}
impl From<TransferError> for PresentError{
    fn from(e:TransferError)->Self{Self::Transfer(e)}
}
pub struct SurfacePresenter<'window>{
    surface:wgpu::Surface<'window>,
    owner:Arc<()>,
    config:wgpu::SurfaceConfiguration,
    pipeline:wgpu::RenderPipeline,
    configured:bool,
}
fn choose_format(formats:&[wgpu::TextureFormat])->Option<wgpu::TextureFormat>{
    use wgpu::TextureFormat::*;
    [Bgra8Unorm,Rgba8Unorm,Bgra8UnormSrgb,Rgba8UnormSrgb].into_iter()
        .find(|f|formats.contains(f))
}
impl<'window> SurfacePresenter<'window>{
    /// The caller creates the surface from a native window using this instance.
    /// The returned GPU must be used for all resources and targets presented here.
    pub fn new(instance:&wgpu::Instance,surface:wgpu::Surface<'window>,
        budget:Budget,force_fallback:bool)->Result<(Gpu,Self),PresentError>{
        pollster::block_on(async move{
            let adapter=instance.request_adapter(&wgpu::RequestAdapterOptions{
                power_preference:wgpu::PowerPreference::LowPower,
                compatible_surface:Some(&surface),force_fallback_adapter:force_fallback,
            }).await.ok_or(PresentError::Init(ComputeError::Unavailable))?;
            let caps=surface.get_capabilities(&adapter);
            let format=choose_format(&caps.formats).ok_or(PresentError::UnsupportedSurface)?;
            if !caps.usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
                ||!caps.present_modes.contains(&wgpu::PresentMode::Fifo){
                return Err(PresentError::UnsupportedSurface);
            }
            let alpha_mode=if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque){
                wgpu::CompositeAlphaMode::Opaque
            }else{*caps.alpha_modes.first().ok_or(PresentError::UnsupportedSurface)?};
            let gpu=Gpu::from_adapter(budget,&adapter).await.map_err(PresentError::Init)?;
            let pipeline=gpu.transfer_scope(||{
                let shader=gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor{
                    label:Some("oe present"),source:wgpu::ShaderSource::Wgsl(include_str!("present.wgsl").into()),
                });
                Ok(gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
                    label:Some("oe present pipeline"),layout:None,
                    vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[]},
                    primitive:Default::default(),depth_stencil:None,multisample:Default::default(),
                    fragment:Some(wgpu::FragmentState{module:&shader,
                        entry_point:if format.is_srgb(){"fs_srgb"}else{"fs_unorm"},
                        targets:&[Some(wgpu::ColorTargetState{
                            format,blend:None,write_mask:wgpu::ColorWrites::ALL,
                        })]}),multiview:None,
                }))
            })?;
            let config=wgpu::SurfaceConfiguration{
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT,format,
                width:1,height:1,present_mode:wgpu::PresentMode::Fifo,
                alpha_mode,view_formats:vec![],desired_maximum_frame_latency:2,
            };
            let owner=gpu.owner.clone();
            Ok((gpu,Self{surface,owner,config,pipeline,configured:false}))
        })
    }
    pub fn size(&self)->Option<(u32,u32)>{
        self.configured.then_some((self.config.width,self.config.height))
    }
    pub fn format(&self)->wgpu::TextureFormat{self.config.format}
    fn check_owner(&self,gpu:&Gpu)->Result<(),PresentError>{
        if !Arc::ptr_eq(&self.owner,&gpu.owner){return Err(TransferError::ForeignBuffer.into());}
        Ok(())
    }
    /// A zero-sized window suspends acquisition; no zero-size configure call.
    /// Recreate FrameTarget separately at the new nonzero physical size.
    pub fn resize(&mut self,gpu:&Gpu,width:u32,height:u32)->Result<(),PresentError>{
        self.check_owner(gpu)?;
        if width==0||height==0{self.configured=false;return Ok(());}
        let max=gpu.device.limits().max_texture_dimension_2d.min(4096);
        if width>max||height>max{return Err(TransferError::DeviceLimit.into());}
        if self.size()==Some((width,height)){return Ok(());}
        self.config.width=width;self.config.height=height;
        self.configure(gpu)
    }
    fn configure(&mut self,gpu:&Gpu)->Result<(),PresentError>{
        self.configured=false;
        gpu.transfer_scope(||{
            self.surface.configure(&gpu.device,&self.config);
            Ok(())
        })?;
        self.configured=true;
        Ok(())
    }
    /// Present a valid frame of exactly the configured physical size.
    /// Lost/Outdated reconfigures once and skips this frame; caller redraws.
    /// Timeout skips; surface OOM is terminal for this presenter.
    /// Swapchain allocations are driver-owned and not included in Budget.
    pub fn present(&mut self,gpu:&Gpu,target:&FrameTarget)->Result<PresentStatus,PresentError>{
        self.present_with_hud(gpu,target,&HudText::disabled())
    }
    /// Composite optional diagnostics only on the presented surface; target
    /// readback remains the original scene. 144 logical uniform bytes.
    pub fn present_with_hud(&mut self,gpu:&Gpu,target:&FrameTarget,hud:&HudText)->Result<PresentStatus,PresentError>{
        self.check_owner(gpu)?;
        if !Arc::ptr_eq(&self.owner,&target.owner){return Err(TransferError::ForeignBuffer.into());}
        let Some(size)=self.size() else{return Ok(PresentStatus::Suspended);};
        if !target.has_frame()||(target.width(),target.height())!=size{
            return Err(transfer_backend("invalid frame or surface size mismatch").into());
        }
        let _hud_reservation=gpu.budget.reserve(144).map_err(TransferError::Budget)?;
        let frame=match self.surface.get_current_texture(){
            Ok(frame)=>frame,
            Err(wgpu::SurfaceError::Timeout)=>return Ok(PresentStatus::Timeout),
            Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{
                self.configure(gpu)?;return Ok(PresentStatus::Reconfigured);
            }
            Err(wgpu::SurfaceError::OutOfMemory)=>{
                self.configured=false;return Err(PresentError::OutOfMemory);
            }
        };
        gpu.transfer_scope(||{
            let view=frame.texture.create_view(&Default::default());
            let uniform=gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor{
                label:Some("oe diagnostic HUD"),contents:bytemuck::cast_slice(hud.words()),
                usage:wgpu::BufferUsages::UNIFORM,
            });
            let bind=gpu.device.create_bind_group(&wgpu::BindGroupDescriptor{
                label:Some("oe present binding"),layout:&self.pipeline.get_bind_group_layout(0),
                entries:&[wgpu::BindGroupEntry{binding:0,
                    resource:wgpu::BindingResource::TextureView(&target.color_view)},
                    wgpu::BindGroupEntry{binding:1,resource:uniform.as_entire_binding()}],
            });
            let mut enc=gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("oe present commands")});
            {
                let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{
                    label:Some("oe present pass"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                        view:&view,resolve_target:None,ops:wgpu::Operations{
                            load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store,
                        },
                    })],depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,
                });
                pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&bind,&[]);pass.draw(0..3,0..1);
            }
            gpu.queue.submit(Some(enc.finish()));
            gpu.device.poll(wgpu::Maintain::Wait);
            Ok(())
        })?;
        frame.present();
        Ok(PresentStatus::Presented)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use wgpu::TextureFormat::*;
    #[test]
    fn presentation_formats_are_explicit(){
        assert_eq!(choose_format(&[Rgba8UnormSrgb,Bgra8Unorm]),Some(Bgra8Unorm));
        assert_eq!(choose_format(&[Bgra8UnormSrgb]),Some(Bgra8UnormSrgb));
        assert_eq!(choose_format(&[Rgba16Float]),None);
        assert_eq!(choose_format(&[]),None);
    }
}
