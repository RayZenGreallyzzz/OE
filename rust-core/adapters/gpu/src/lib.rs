//! Native wgpu compute adapter. Synchronous reference implementation.
#![forbid(unsafe_code)]
pub mod graphics;
pub mod surface;
pub mod hud;
use oe_core::{budget::{Budget,Reservation},compute::{ComputeBackend,ComputeError,DeviceKind},buffer::FloatBuffer,device_buffer::{BufferBackend,PersistentCompute,MatrixCompute,MatmulShape,TransferError,checked_range,storage_bytes}};
use std::sync::{mpsc,Mutex,Arc};
use wgpu::util::DeviceExt;

pub struct Gpu {
    device:wgpu::Device,
    queue:wgpu::Queue,
    pipeline:wgpu::ComputePipeline,
    matrix_pipeline:wgpu::ComputePipeline,
    budget:Budget,
    gate:Mutex<()>,
    owner:Arc<()>,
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
        Self::from_adapter(budget,&adapter).await
    }
    async fn from_adapter(budget:Budget,adapter:&wgpu::Adapter)->Result<Self,ComputeError>{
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
        let matrix_shader=device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label:Some("oe matmul"),source:wgpu::ShaderSource::Wgsl(include_str!("matmul.wgsl").into()),
        });
        let matrix_pipeline=device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label:Some("oe matmul"),layout:None,module:&matrix_shader,entry_point:"main",
        });
        if let Some(e)=device.pop_error_scope().await {return Err(backend(e));}
        Ok(Self{device,queue,pipeline,matrix_pipeline,budget,gate:Mutex::new(()),owner:Arc::new(()),name:info.name,kind})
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


/// Persistent device storage. No public raw handle: transfer operations
/// are scoped to the creating Gpu instance and complete before returning.
pub struct GpuBuffer {
    raw: wgpu::Buffer,
    len: usize,
    owner: Arc<()>,
    _reservation: Reservation,
}

fn transfer_backend(e: impl std::fmt::Display) -> TransferError {
    TransferError::Backend(e.to_string())
}

impl Gpu {
    fn check_owner(&self, buffer: &GpuBuffer) -> Result<(), TransferError> {
        if !Arc::ptr_eq(&self.owner, &buffer.owner) {
            return Err(TransferError::ForeignBuffer);
        }
        Ok(())
    }

    // Serialize error scopes with the existing SAXPY path. All commands
    // issued by this module are synchronous.
    fn transfer_scope<T>(&self, f: impl FnOnce() -> Result<T, TransferError>)
        -> Result<T, TransferError>
    {
        let _guard = self.gate.lock().map_err(transfer_backend)?;
        self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = f();
        let validation = pollster::block_on(self.device.pop_error_scope());
        let oom = pollster::block_on(self.device.pop_error_scope());
        if let Some(error) = validation.or(oom) { return Err(transfer_backend(error)); }
        result
    }
}

impl BufferBackend for Gpu {
    type Buffer = GpuBuffer;
    fn buffer_device_kind(&self) -> DeviceKind { self.kind }
    fn allocate(&self, len: usize) -> Result<GpuBuffer, TransferError> {
        let bytes = storage_bytes(len)?;
        let size = u64::try_from(bytes).map_err(|_| TransferError::SizeOverflow)?;
        if size > self.device.limits().max_buffer_size {
            return Err(TransferError::DeviceLimit);
        }
        let reservation = self.budget.reserve(bytes).map_err(TransferError::Budget)?;
        let raw = self.transfer_scope(|| {
            use wgpu::BufferUsages as U;
            // WebGPU guarantees zero initialization of unread initialized storage.
            Ok(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("oe persistent f32 buffer"), size,
                usage: U::COPY_DST | U::COPY_SRC | U::STORAGE,
                mapped_at_creation: false,
            }))
        })?;
        Ok(GpuBuffer { raw, len, owner: self.owner.clone(), _reservation: reservation })
    }
    fn buffer_len(&self, buffer: &GpuBuffer) -> usize { buffer.len }

    fn upload(&self, buffer: &mut GpuBuffer, offset: usize, values: &[f32])
        -> Result<(), TransferError>
    {
        self.check_owner(buffer)?;
        checked_range(buffer.len, offset, values.len())?;
        if values.is_empty() { return Ok(()); }
        let bytes = storage_bytes(values.len())?;
        let start = u64::try_from(offset.checked_mul(4).ok_or(TransferError::SizeOverflow)?)
            .map_err(|_| TransferError::SizeOverflow)?;
        // Account for the requested upload staging payload.
        let _staging = self.budget.reserve(bytes).map_err(TransferError::Budget)?;
        self.transfer_scope(|| {
            self.queue.write_buffer(&buffer.raw, start, bytemuck::cast_slice(values));
            self.queue.submit(std::iter::empty());
            self.device.poll(wgpu::Maintain::Wait);
            Ok(())
        })
    }

    fn download(&self, buffer: &GpuBuffer, offset: usize, output: &mut [f32])
        -> Result<(), TransferError>
    {
        self.check_owner(buffer)?;
        checked_range(buffer.len, offset, output.len())?;
        if output.is_empty() { return Ok(()); }
        let bytes = storage_bytes(output.len())?;
        let size = u64::try_from(bytes).map_err(|_| TransferError::SizeOverflow)?;
        let start = u64::try_from(offset.checked_mul(4).ok_or(TransferError::SizeOverflow)?)
            .map_err(|_| TransferError::SizeOverflow)?;
        let _staging = self.budget.reserve(bytes).map_err(TransferError::Budget)?;
        // Preserve caller output if staging, map or validation fails.
        let mut scratch = FloatBuffer::zeros(output.len(), &self.budget)
            .map_err(TransferError::Host)?;
        self.transfer_scope(|| {
            use wgpu::BufferUsages as U;
            let read = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("oe persistent readback"), size,
                usage: U::COPY_DST | U::MAP_READ, mapped_at_creation: false,
            });
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("oe persistent download"),
            });
            enc.copy_buffer_to_buffer(&buffer.raw, start, &read, 0, size);
            self.queue.submit(Some(enc.finish()));
            let slice = read.slice(..);
            let (tx,rx) = mpsc::sync_channel(1);
            slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
            self.device.poll(wgpu::Maintain::Wait);
            rx.recv().map_err(transfer_backend)?.map_err(transfer_backend)?;
            let mapped = slice.get_mapped_range();
            for (dest, chunk) in scratch.as_mut_slice().iter_mut().zip(mapped.chunks_exact(4)) {
                *dest = f32::from_ne_bytes(chunk.try_into().expect("four bytes"));
            }
            drop(mapped);
            read.unmap();
            Ok(())
        })?;
        output.copy_from_slice(scratch.as_slice());
        Ok(())
    }
}


impl PersistentCompute for Gpu {
    fn saxpy_buffer(&self, alpha: f32, x: &GpuBuffer, y: &mut GpuBuffer)
        -> Result<(), TransferError>
    {
        self.check_owner(x)?;
        self.check_owner(y)?;
        if x.len != y.len { return Err(TransferError::LengthMismatch); }
        let count = u32::try_from(x.len).map_err(|_| TransferError::DeviceLimit)?;
        let groups = count.div_ceil(64);
        let bytes = u64::from(count) * 4;
        let limits = self.device.limits();
        if bytes > limits.max_buffer_size
            || bytes > u64::from(limits.max_storage_buffer_binding_size)
            || groups > limits.max_compute_workgroups_per_dimension
        {
            return Err(TransferError::DeviceLimit);
        }
        // Existing x/y reservations remain live. Only the uniform payload
        // needs an extra logical reservation; no host readback or staging.
        let _params_budget = self.budget.reserve(16).map_err(TransferError::Budget)?;
        self.transfer_scope(|| {
            let params = [alpha.to_bits(), count, 0, 0];
            let pb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("oe persistent saxpy params"),
                contents: bytemuck::cast_slice(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("oe persistent saxpy bindings"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: x.raw.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: y.raw.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: pb.as_entire_binding() },
                ],
            });
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("oe persistent saxpy commands"),
            });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("oe persistent saxpy"), timestamp_writes: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.dispatch_workgroups(groups, 1, 1);
            }
            self.queue.submit(Some(enc.finish()));
            self.device.poll(wgpu::Maintain::Wait);
            Ok(())
        })
    }
}


impl MatrixCompute for Gpu {
    fn matmul_buffer(&self, shape: MatmulShape, a: &GpuBuffer, b: &GpuBuffer, c: &mut GpuBuffer)
        -> Result<(), TransferError>
    {
        self.check_owner(a)?;
        self.check_owner(b)?;
        self.check_owner(c)?;
        shape.validate([a.len, b.len, c.len])?;
        let m = u32::try_from(shape.m).map_err(|_| TransferError::DeviceLimit)?;
        let k = u32::try_from(shape.k).map_err(|_| TransferError::DeviceLimit)?;
        let n = u32::try_from(shape.n).map_err(|_| TransferError::DeviceLimit)?;
        let gx = n.div_ceil(8);
        let gy = m.div_ceil(8);
        let limits = self.device.limits();
        for len in [a.len,b.len,c.len] {
            // Shader uses u32 linear indices. Reject products before dispatch.
            u32::try_from(len).map_err(|_| TransferError::DeviceLimit)?;
            let bytes = u64::try_from(storage_bytes(len)?).map_err(|_| TransferError::SizeOverflow)?;
            if bytes > limits.max_buffer_size || bytes > u64::from(limits.max_storage_buffer_binding_size) {
                return Err(TransferError::DeviceLimit);
            }
        }
        if gx > limits.max_compute_workgroups_per_dimension
            || gy > limits.max_compute_workgroups_per_dimension
            || limits.max_storage_buffers_per_shader_stage < 3
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_compute_workgroup_size_x < 8
            || limits.max_compute_workgroup_size_y < 8
        {
            return Err(TransferError::DeviceLimit);
        }
        let _params_budget = self.budget.reserve(16).map_err(TransferError::Budget)?;
        self.transfer_scope(|| {
            let params = [m,k,n,0];
            let pb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("oe matmul shape"), contents: bytemuck::cast_slice(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("oe matmul bindings"), layout: &self.matrix_pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding:0, resource:a.raw.as_entire_binding() },
                    wgpu::BindGroupEntry { binding:1, resource:b.raw.as_entire_binding() },
                    wgpu::BindGroupEntry { binding:2, resource:c.raw.as_entire_binding() },
                    wgpu::BindGroupEntry { binding:3, resource:pb.as_entire_binding() },
                ],
            });
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("oe matmul commands"),
            });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label:Some("oe matmul"), timestamp_writes:None,
                });
                pass.set_pipeline(&self.matrix_pipeline);
                pass.set_bind_group(0,&bind,&[]);
                pass.dispatch_workgroups(gx,gy,1);
            }
            self.queue.submit(Some(enc.finish()));
            self.device.poll(wgpu::Maintain::Wait);
            Ok(())
        })
    }
}
