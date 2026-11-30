//! Native wgpu compute adapter. Synchronous reference implementation.
#![forbid(unsafe_code)]
use oe_core::{budget::Budget,compute::{ComputeBackend,ComputeError,DeviceKind}};
use std::sync::{mpsc,Mutex};
use wgpu::util::DeviceExt;

pub struct Gpu {
    device:wgpu::Device,
    queue:wgpu::Queue,
    pipeline:wgpu::ComputePipeline,
    budget:Budget,
    gate:Mutex<()>,
    name:String,
    kind:DeviceKind,
}
fn backend(e:impl std::fmt::Display)->ComputeError {ComputeError::Backend(e.to_string())}
impl Gpu {
    /// Software fallback is opt-in; it is reported as CPU when identified.
    pub fn new(budget:Budget,force_fallback:bool)->Result<Self,ComputeError> {
        pollster::block_on(Self::init(budget,force_fallback))
    }
    async fn init(budget:Budget,force_fallback:bool)->Result<Self,ComputeError> {
        let instance=wgpu::Instance::default();
        let adapter=instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference:wgpu::PowerPreference::LowPower,
            compatible_surface:None,force_fallback_adapter:force_fallback,
        }).await.ok_or(ComputeError::Unavailable)?;
        let info=adapter.get_info();
        let kind=if info.device_type==wgpu::DeviceType::Cpu {DeviceKind::Cpu} else {DeviceKind::Gpu};
        let (device,queue)=adapter.request_device(&wgpu::DeviceDescriptor {
            label:Some("oe compute"),required_features:wgpu::Features::empty(),
            required_limits:wgpu::Limits::downlevel_defaults(),
        },None).await.map_err(backend)?;
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label:Some("oe saxpy"),source:wgpu::ShaderSource::Wgsl(include_str!("saxpy.wgsl").into()),
        });
        let pipeline=device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("oe saxpy"),layout:None,module:&shader,entry_point:"main",
        });
        if let Some(e)=device.pop_error_scope().await {return Err(backend(e));}
        Ok(Self{device,queue,pipeline,budget,gate:Mutex::new(()),name:info.name,kind})
    }
    fn execute(&self,alpha:f32,x:&[f32],y:&[f32],bytes:u64,groups:u32)->Result<Vec<f32>,ComputeError> {
        use wgpu::BufferUsages as U;
        let xb=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label:Some("x"),contents:bytemuck::cast_slice(x),usage:U::STORAGE,
        });
        let yb=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label:Some("y"),contents:bytemuck::cast_slice(y),usage:U::STORAGE|U::COPY_SRC,
        });
        let params=[alpha.to_bits(),x.len() as u32,0,0];
        let pb=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label:Some("params"),contents:bytemuck::cast_slice(&params),usage:U::UNIFORM,
        });
        let read=self.device.create_buffer(&wgpu::BufferDescriptor {
            label:Some("readback"),size:bytes,usage:U::COPY_DST|U::MAP_READ,mapped_at_creation:false,
        });
        let bind=self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label:Some("oe bindings"),layout:&self.pipeline.get_bind_group_layout(0),
            entries:&[
                wgpu::BindGroupEntry{binding:0,resource:xb.as_entire_binding()},
                wgpu::BindGroupEntry{binding:1,resource:yb.as_entire_binding()},
                wgpu::BindGroupEntry{binding:2,resource:pb.as_entire_binding()},
            ],
        });
        let mut enc=self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("oe commands")});
        {
            let mut pass=enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label:Some("oe compute pass"),timestamp_writes:None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0,&bind,&[]);
            pass.dispatch_workgroups(groups,1,1);
        }
        enc.copy_buffer_to_buffer(&yb,0,&read,0,bytes);
        self.queue.submit(Some(enc.finish()));
        let slice=read.slice(..);
        let (tx,rx)=mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read,move |r|{let _=tx.send(r);});
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().map_err(backend)?.map_err(backend)?;
        let mapped=slice.get_mapped_range();
        let mut result=Vec::new();
        result.try_reserve_exact(x.len()).map_err(backend)?;
        for chunk in mapped.chunks_exact(4) {
            result.push(f32::from_ne_bytes(chunk.try_into().expect("four bytes")));
        }
        drop(mapped);
        read.unmap();
        Ok(result)
    }
}
impl ComputeBackend for Gpu {
    fn name(&self)->&str {&self.name}
    fn kind(&self)->DeviceKind {self.kind}
    fn saxpy(&self,alpha:f32,x:&[f32],y:&mut[f32])->Result<(),ComputeError> {
        if x.len()!=y.len(){return Err(ComputeError::LengthMismatch);}
        if x.is_empty(){return Ok(());}
        let count=u32::try_from(x.len()).map_err(backend)?;
        let groups=count.div_ceil(64);
        let bytes=u64::from(count)*4;
        let limits=self.device.limits();
        if bytes>limits.max_buffer_size || bytes>u64::from(limits.max_storage_buffer_binding_size)
            || groups>limits.max_compute_workgroups_per_dimension {
            return Err(backend("dispatch exceeds device limits"));
        }
        // Two storage buffers, staging buffer, output host copy and uniform.
        let accounted=usize::try_from(bytes*4+16).map_err(backend)?;
        let _reservation=self.budget.reserve(accounted).map_err(|_|backend("compute budget exceeded"))?;
        let _guard=self.gate.lock().map_err(backend)?;
        self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result=self.execute(alpha,x,y,bytes,groups);
        let validation=pollster::block_on(self.device.pop_error_scope());
        let oom=pollster::block_on(self.device.pop_error_scope());
        if let Some(e)=validation.or(oom){return Err(backend(e));}
        y.copy_from_slice(&result?);
        Ok(())
    }
}
