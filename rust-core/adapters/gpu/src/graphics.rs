//! Reference offscreen GPU renderer: indexed opaque textured meshes and depth.
//! Synchronous, no surface, lighting, residency or presentation yet.
use super::{Gpu, transfer_backend};
use oe_core::{assets::Assets, budget::Reservation, device_buffer::TransferError,
    math::Mat4, render::Draw};
use std::sync::mpsc;

#[derive(Debug, Clone, Copy)]
pub struct RenderLimits { pub max_draws: usize, pub max_triangles: usize }
impl Default for RenderLimits {
    fn default() -> Self { Self { max_draws: 256, max_triangles: 100_000 } }
}
pub struct RenderedImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    _reservation: Reservation,
}
impl RenderedImage {
    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
    pub fn rgba(&self) -> &[u8] { &self.rgba }
}
fn invalid(message: &str) -> TransferError { TransferError::Backend(message.into()) }
fn add(a: usize, b: usize) -> Result<usize, TransferError> {
    a.checked_add(b).ok_or(TransferError::SizeOverflow)
}
fn mul(a: usize, b: usize) -> Result<usize, TransferError> {
    a.checked_mul(b).ok_or(TransferError::SizeOverflow)
}
fn finite(m: Mat4) -> bool { m.cols.iter().flatten().all(|v| v.is_finite()) }

struct Prepared {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    _uniform: wgpu::Buffer,
    _texture: wgpu::Texture,
    _texture_view: wgpu::TextureView,
    bind: wgpu::BindGroup,
    indices: u32,
}

impl Gpu {
    /// Draw the existing engine's extracted Draw list, using column-major MVP.
    /// Supports opaque RGBA8 textures, nearest texel lookup and material tint.
    /// Rejects nonopaque material/texture alpha; no blending or alpha test.
    /// Budget covers logical color/depth/staging/returned bytes and per-draw
    /// vertex/index/uniform/texture payloads plus vertex packing and texture
    /// upload staging payload. Driver overhead excluded.
    pub fn render_offscreen(&self, assets: &Assets, draws: &[Draw], vp: Mat4,
        width: u32, height: u32, clear: [u8;4], limits: RenderLimits)
        -> Result<RenderedImage, TransferError>
    {
        let device_limits = self.device.limits();
        let dim_limit = device_limits.max_texture_dimension_2d.min(4096);
        if width == 0 || height == 0 || width > dim_limit || height > dim_limit {
            return Err(TransferError::DeviceLimit);
        }
        if draws.len() > limits.max_draws || !finite(vp) {
            return Err(invalid("draw limit or invalid camera matrix"));
        }
        let row = mul(width as usize,4)?;
        let pitch = mul(add(row,255)? / 256,256)?;
        let image_bytes = mul(row,height as usize)?;
        let staging_bytes = mul(pitch,height as usize)?;
        if staging_bytes as u64 > device_limits.max_buffer_size {
            return Err(TransferError::DeviceLimit);
        }
        let mut working = add(mul(image_bytes,2)?,staging_bytes)?;
        let mut triangles = 0usize;
        for draw in draws {
            let mesh = assets.mesh(draw.mesh).ok_or_else(||invalid("missing mesh"))?;
            let material = assets.material(draw.material).ok_or_else(||invalid("missing material"))?;
            if material.color[3] != 255 {
                return Err(invalid("opaque renderer does not support material alpha"));
            }
            let (texture_bytes,texture_staging) = if let Some(id) = material.texture {
                let texture = assets.texture(id).ok_or_else(||invalid("missing texture"))?;
                if texture.width() > device_limits.max_texture_dimension_2d
                    || texture.height() > device_limits.max_texture_dimension_2d {
                    return Err(TransferError::DeviceLimit);
                }
                if texture.rgba().chunks_exact(4).any(|p|p[3]!=255) {
                    return Err(invalid("opaque renderer does not support texture alpha"));
                }
                let texture_row = mul(texture.width() as usize,4)?;
                let texture_pitch = mul(add(texture_row,255)? / 256,256)?;
                let staging = mul(texture_pitch,texture.height() as usize)?;
                (texture.rgba().len(),staging)
            } else { (4,256) };
            if !finite(vp * draw.model) { return Err(invalid("invalid MVP")); }
            triangles = add(triangles,mesh.indices().len()/3)?;
            if triangles > limits.max_triangles { return Err(invalid("triangle limit exceeded")); }
            u32::try_from(mesh.indices().len()).map_err(|_|TransferError::DeviceLimit)?;
            let vb = mul(mesh.vertices().len(),20)?;
            let ib = mul(mesh.indices().len(),4)?;
            if vb as u64 > device_limits.max_buffer_size || ib as u64 > device_limits.max_buffer_size {
                return Err(TransferError::DeviceLimit);
            }
            working = add(working, add(add(add(mul(vb,2)?,ib)?,80)?,add(texture_bytes,texture_staging)?)?)?;
        }
        let output_reservation = self.budget.reserve(image_bytes).map_err(TransferError::Budget)?;
        let _working = self.budget.reserve(working).map_err(TransferError::Budget)?;
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(image_bytes).map_err(|_|TransferError::Host(oe_core::buffer::BufferError::Allocation))?;
        rgba.resize(image_bytes,0);
        self.transfer_scope(|| {
            use wgpu::{BufferUsages as B, TextureUsages as T};
            use wgpu::util::DeviceExt;
            let extent = wgpu::Extent3d { width,height,depth_or_array_layers:1 };
            let color = self.device.create_texture(&wgpu::TextureDescriptor {
                label:Some("oe offscreen color"),size:extent,mip_level_count:1,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
                usage:T::RENDER_ATTACHMENT|T::COPY_SRC,view_formats:&[],
            });
            let depth = self.device.create_texture(&wgpu::TextureDescriptor {
                label:Some("oe offscreen depth"),size:extent,mip_level_count:1,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
                usage:T::RENDER_ATTACHMENT,view_formats:&[],
            });
            let color_view = color.create_view(&Default::default());
            let depth_view = depth.create_view(&Default::default());
            let shader = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label:Some("oe flat shader"),source:wgpu::ShaderSource::Wgsl(include_str!("flat_render.wgsl").into()),
            });
            let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label:Some("oe flat pipeline"),layout:None,
                vertex:wgpu::VertexState {module:&shader,entry_point:"vs_main",buffers:&[
                    wgpu::VertexBufferLayout {array_stride:20,step_mode:wgpu::VertexStepMode::Vertex,
                        attributes:&[
                            wgpu::VertexAttribute {format:wgpu::VertexFormat::Float32x3,offset:0,shader_location:0},
                            wgpu::VertexAttribute {format:wgpu::VertexFormat::Float32x2,offset:12,shader_location:1},
                        ]}
                ]},
                primitive:wgpu::PrimitiveState { cull_mode:None,..Default::default() },
                depth_stencil:Some(wgpu::DepthStencilState {format:wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,
                    stencil:Default::default(),bias:Default::default()}),
                multisample:Default::default(),
                fragment:Some(wgpu::FragmentState {module:&shader,entry_point:"fs_main",targets:&[
                    Some(wgpu::ColorTargetState {format:wgpu::TextureFormat::Rgba8Unorm,
                        blend:None,write_mask:wgpu::ColorWrites::ALL})
                ]}),multiview:None,
            });
            let layout = pipeline.get_bind_group_layout(0);
            let mut prepared = Vec::new();
            prepared.try_reserve_exact(draws.len()).map_err(transfer_backend)?;
            for draw in draws {
                let mesh = assets.mesh(draw.mesh).expect("preflight mesh");
                let material = assets.material(draw.material).expect("preflight material");
                let mut positions = Vec::<[f32;5]>::new();
                positions.try_reserve_exact(mesh.vertices().len()).map_err(transfer_backend)?;
                positions.extend(mesh.vertices().iter().map(|v|[v.position.x,v.position.y,v.position.z,v.uv.x,v.uv.y]));
                let vertex = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe positions"),contents:bytemuck::cast_slice(&positions),usage:B::VERTEX,
                });
                let index = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe indices"),contents:bytemuck::cast_slice(mesh.indices()),usage:B::INDEX,
                });
                let mut params = [0.0f32;20];
                for (i,v) in (vp*draw.model).cols.iter().flatten().enumerate() { params[i] = *v; }
                for (i,v) in material.color.iter().enumerate() { params[16+i] = *v as f32/255.0; }
                let uniform = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe draw uniform"),contents:bytemuck::cast_slice(&params),usage:B::UNIFORM,
                });
                let (tw,th,texels) = match material.texture {
                    Some(id) => {
                        let t = assets.texture(id).expect("preflight texture");
                        (t.width(),t.height(),t.rgba())
                    }
                    None => (1,1,&[255u8;4][..]),
                };
                let extent = wgpu::Extent3d {width:tw,height:th,depth_or_array_layers:1};
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label:Some("oe material texture"),size:extent,mip_level_count:1,sample_count:1,
                    dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
                    usage:T::TEXTURE_BINDING|T::COPY_DST,view_formats:&[],
                });
                self.queue.write_texture(
                    wgpu::ImageCopyTexture {texture:&texture,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                    texels,wgpu::ImageDataLayout {offset:0,bytes_per_row:Some(tw*4),rows_per_image:Some(th)},extent,
                );
                let texture_view = texture.create_view(&Default::default());
                let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label:Some("oe draw bindings"),layout:&layout,
                    entries:&[
                        wgpu::BindGroupEntry {binding:0,resource:uniform.as_entire_binding()},
                        wgpu::BindGroupEntry {binding:1,resource:wgpu::BindingResource::TextureView(&texture_view)},
                    ],
                });
                prepared.push(Prepared {vertex,index,_uniform:uniform,_texture:texture,
                    _texture_view:texture_view,bind,indices:mesh.indices().len() as u32});
            }
            let read = self.device.create_buffer(&wgpu::BufferDescriptor {
                label:Some("oe offscreen readback"),size:staging_bytes as u64,
                usage:B::COPY_DST|B::MAP_READ,mapped_at_creation:false,
            });
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {label:Some("oe render commands")});
            {
                let [r,g,b,a] = clear.map(|x|x as f64/255.0);
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label:Some("oe flat render"),
                    color_attachments:&[Some(wgpu::RenderPassColorAttachment {
                        view:&color_view,resolve_target:None,
                        ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color {r,g,b,a}),store:wgpu::StoreOp::Store},
                    })],
                    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {
                        view:&depth_view,depth_ops:Some(wgpu::Operations {load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Discard}),
                        stencil_ops:None,
                    }),timestamp_writes:None,occlusion_query_set:None,
                });
                pass.set_pipeline(&pipeline);
                for p in &prepared {
                    pass.set_bind_group(0,&p.bind,&[]);
                    pass.set_vertex_buffer(0,p.vertex.slice(..));
                    pass.set_index_buffer(p.index.slice(..),wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.indices,0,0..1);
                }
            }
            enc.copy_texture_to_buffer(
                wgpu::ImageCopyTexture {texture:&color,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                wgpu::ImageCopyBuffer {buffer:&read,layout:wgpu::ImageDataLayout {
                    offset:0,bytes_per_row:Some(pitch as u32),rows_per_image:Some(height),
                }},extent);
            self.queue.submit(Some(enc.finish()));
            let slice = read.slice(..);
            let (tx,rx) = mpsc::sync_channel(1);
            slice.map_async(wgpu::MapMode::Read,move |r|{let _=tx.send(r);});
            self.device.poll(wgpu::Maintain::Wait);
            rx.recv().map_err(transfer_backend)?.map_err(transfer_backend)?;
            let mapped = slice.get_mapped_range();
            for (src,dst) in mapped.chunks_exact(pitch).zip(rgba.chunks_exact_mut(row)) {
                dst.copy_from_slice(&src[..row]);
            }
            drop(mapped);
            read.unmap();
            Ok(())
        })?;
        Ok(RenderedImage {width,height,rgba,_reservation:output_reservation})
    }
}
