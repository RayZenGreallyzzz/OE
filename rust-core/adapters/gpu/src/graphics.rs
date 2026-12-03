//! Reference offscreen GPU renderer: indexed opaque textured meshes and depth.
//! Synchronous resident snapshots and optional directional diffuse lighting.
use super::{Gpu, transfer_backend};
use oe_core::{assets::{Assets,Bounds,Material,TextureId}, budget::Reservation, device_buffer::TransferError,
    math::{Mat4,Vec3}, lighting::DirectionalLight, render::{Draw,MeshId,MaterialId}};
use std::{collections::{HashMap,HashSet},sync::{mpsc,Arc}};

#[derive(Debug, Clone, Copy)]
pub struct RenderLimits { pub max_draws: usize, pub max_triangles: usize }
/// Uniform bytes per draw, including model and lighting parameters.
pub const DRAW_UNIFORM_BYTES:usize=192;
/// Quantized metallic/roughness values (0..255).
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct PbrSurface{pub metallic:u8,pub roughness:u8}
impl Default for PbrSurface{fn default()->Self{Self{metallic:0,roughness:128}}}
pub struct PbrView<'a>{
    pub eye:Vec3,pub light:DirectionalLight,
    pub surfaces:&'a HashMap<MaterialId,PbrSurface>,
}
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

/// Reusable device-owned frame attachments, usable for readback or presentation.
/// Drop releases the logical color/depth reservation; recreate to resize.
pub struct FrameTarget {
    pub(super) owner:Arc<()>,
    width:u32,height:u32,
    color:wgpu::Texture,
    _depth:wgpu::Texture,
    pub(super) color_view:wgpu::TextureView,
    depth_view:wgpu::TextureView,
    valid:bool,
    bytes:usize,
    _reservation:Reservation,
}
impl FrameTarget{
    pub fn width(&self)->u32{self.width}
    pub fn height(&self)->u32{self.height}
    pub fn resident_bytes(&self)->usize{self.bytes}
    pub fn has_frame(&self)->bool{self.valid}
}

struct ResidentMesh {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    indices: u32,
    bounds:Bounds,
}
struct ResidentTexture {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}
/// Immutable, explicitly uploaded snapshot of the resources used by a draw list.
/// Host must rebuild it to observe asset changes. IDs are local to this snapshot.
/// Dropping it releases its logical budget; no automatic eviction.
pub struct GraphicsResources {
    owner: Arc<()>,
    pipeline: wgpu::RenderPipeline,
    meshes: HashMap<MeshId,ResidentMesh>,
    materials: HashMap<MaterialId,Material>,
    textures: HashMap<Option<TextureId>,ResidentTexture>,
    bytes: usize,
    _reservation: Reservation,
}
impl GraphicsResources {
    pub fn mesh_count(&self) -> usize { self.meshes.len() }
    pub fn material_count(&self) -> usize { self.materials.len() }
    /// Includes a shared white texture for untextured materials, if used.
    pub fn texture_count(&self) -> usize { self.textures.len() }
    pub fn resident_bytes(&self) -> usize { self.bytes }
}

struct Prepared<'a> {
    mesh: &'a ResidentMesh,
    _uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

impl Gpu {
    /// Upload each distinct mesh and texture once, retaining the pipeline.
    /// The selected materials and assets are immutable snapshots, independent
    /// of subsequent host Assets changes. All logical checks precede upload.
    pub fn prepare_graphics(&self, assets: &Assets, draws: &[Draw], limits: RenderLimits)
        -> Result<GraphicsResources, TransferError>
    {
        self.prepare_graphics_impl(assets, draws, limits, false)
    }

    /// Opt-in binary alpha cutout. Matches CPU draw_cutout: final alpha
    /// below 128 discards the fragment; surviving fragments are opaque.
    /// The original opaque API still rejects alpha-bearing assets.
    pub fn prepare_graphics_cutout(&self, assets: &Assets, draws: &[Draw], limits: RenderLimits)
        -> Result<GraphicsResources, TransferError>
    {
        self.prepare_graphics_impl(assets, draws, limits, true)
    }

    fn prepare_graphics_impl(&self, assets: &Assets, draws: &[Draw], limits: RenderLimits, cutout: bool)
        -> Result<GraphicsResources, TransferError>
    {
        if draws.len() > limits.max_draws { return Err(invalid("draw limit exceeded")); }
        let device_limits = self.device.limits();
        let mut mesh_ids = HashSet::new();
        let mut materials = HashMap::new();
        let mut texture_ids = HashSet::new();
        mesh_ids.try_reserve(draws.len()).map_err(transfer_backend)?;
        materials.try_reserve(draws.len()).map_err(transfer_backend)?;
        texture_ids.try_reserve(draws.len()).map_err(transfer_backend)?;
        let mut resident = 0usize;
        let mut staging = 0usize;
        let mut triangles = 0usize;
        for draw in draws {
            let mesh = assets.mesh(draw.mesh).ok_or_else(||invalid("missing mesh"))?;
            let material = *assets.material(draw.material).ok_or_else(||invalid("missing material"))?;
            triangles = add(triangles,mesh.indices().len()/3)?;
            if triangles > limits.max_triangles { return Err(invalid("triangle limit exceeded")); }
            if mesh_ids.insert(draw.mesh) {
                u32::try_from(mesh.indices().len()).map_err(|_|TransferError::DeviceLimit)?;
                let vb=mul(mesh.vertices().len(),20)?;
                let ib=mul(mesh.indices().len(),4)?;
                if vb as u64 > device_limits.max_buffer_size || ib as u64 > device_limits.max_buffer_size {
                    return Err(TransferError::DeviceLimit);
                }
                resident=add(resident,add(vb,ib)?)?;
                staging=add(staging,vb)?;
            }
            if !cutout && material.color[3]!=255 { return Err(invalid("opaque renderer does not support material alpha")); }
            materials.insert(draw.material,material);
            if texture_ids.insert(material.texture) {
                let (bytes,upload) = if let Some(id)=material.texture {
                    let t=assets.texture(id).ok_or_else(||invalid("missing texture"))?;
                    if t.width()>device_limits.max_texture_dimension_2d || t.height()>device_limits.max_texture_dimension_2d {
                        return Err(TransferError::DeviceLimit);
                    }
                    if !cutout && t.rgba().chunks_exact(4).any(|p|p[3]!=255) {
                        return Err(invalid("opaque renderer does not support texture alpha"));
                    }
                    let pitch=mul(add(mul(t.width() as usize,4)?,255)?/256,256)?;
                    (t.rgba().len(),mul(pitch,t.height() as usize)?)
                } else {(4,256)};
                resident=add(resident,bytes)?;
                staging=add(staging,upload)?;
            }
        }
        let reservation=self.budget.reserve(resident).map_err(TransferError::Budget)?;
        let _staging=self.budget.reserve(staging).map_err(TransferError::Budget)?;
        let mut meshes=HashMap::new();
        let mut textures=HashMap::new();
        meshes.try_reserve(mesh_ids.len()).map_err(transfer_backend)?;
        textures.try_reserve(texture_ids.len()).map_err(transfer_backend)?;
        let pipeline=self.transfer_scope(|| {
            use wgpu::{BufferUsages as B,TextureUsages as T};
            use wgpu::util::DeviceExt;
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
            for id in mesh_ids {
                let mesh=assets.mesh(id).expect("preflight mesh");
                let mut vertices=Vec::<[f32;5]>::new();
                vertices.try_reserve_exact(mesh.vertices().len()).map_err(transfer_backend)?;
                vertices.extend(mesh.vertices().iter().map(|v|[v.position.x,v.position.y,v.position.z,v.uv.x,v.uv.y]));
                let vertex=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe resident vertices"),contents:bytemuck::cast_slice(&vertices),usage:B::VERTEX,
                });
                let index=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe resident indices"),contents:bytemuck::cast_slice(mesh.indices()),usage:B::INDEX,
                });
                meshes.insert(id,ResidentMesh {vertex,index,indices:mesh.indices().len() as u32,bounds:mesh.bounds()});
            }
            for id in texture_ids {
                let (tw,th,texels)=match id {
                    Some(id)=>{let t=assets.texture(id).expect("preflight texture");(t.width(),t.height(),t.rgba())}
                    None=>(1,1,&[255u8;4][..]),
                };
                let extent=wgpu::Extent3d {width:tw,height:th,depth_or_array_layers:1};
                let texture=self.device.create_texture(&wgpu::TextureDescriptor {
                    label:Some("oe resident texture"),size:extent,mip_level_count:1,sample_count:1,
                    dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
                    usage:T::TEXTURE_BINDING|T::COPY_DST,view_formats:&[],
                });
                self.queue.write_texture(
                    wgpu::ImageCopyTexture {texture:&texture,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                    texels,wgpu::ImageDataLayout {offset:0,bytes_per_row:Some(tw*4),rows_per_image:Some(th)},extent,
                );
                let view=texture.create_view(&Default::default());
                textures.insert(id,ResidentTexture {_texture:texture,view});
            }
            self.queue.submit(std::iter::empty());
            self.device.poll(wgpu::Maintain::Wait);
            Ok(pipeline)
        })?;
        Ok(GraphicsResources {owner:self.owner.clone(),pipeline,meshes,materials,textures,bytes:resident,_reservation:reservation})
    }

    /// Compatibility API: prepares a temporary snapshot for one frame.
    pub fn render_offscreen(&self, assets: &Assets, draws: &[Draw], vp: Mat4,
        width: u32, height: u32, clear: [u8;4], limits: RenderLimits)
        -> Result<RenderedImage, TransferError>
    {
        let max=self.device.limits().max_texture_dimension_2d.min(4096);
        if width==0 || height==0 || width>max || height>max {
            return Err(TransferError::DeviceLimit);
        }
        if draws.len()>limits.max_draws || !finite(vp)
            || draws.iter().any(|d|!finite(vp*d.model)) {
            return Err(invalid("draw limit or invalid MVP"));
        }
        let resources=self.prepare_graphics(assets,draws,limits)?;
        self.render_prepared(&resources,draws,vp,width,height,clear,limits)
    }

    /// Reusable color/depth attachments. No readback allocation until requested.
    pub fn create_frame_target(&self,width:u32,height:u32)->Result<FrameTarget,TransferError>{
        let max=self.device.limits().max_texture_dimension_2d.min(4096);
        if width==0||height==0||width>max||height>max{return Err(TransferError::DeviceLimit);}
        let bytes=mul(mul(width as usize,height as usize)?,8)?;
        let reservation=self.budget.reserve(bytes).map_err(TransferError::Budget)?;
        let (color,depth,color_view,depth_view)=self.transfer_scope(||{
            use wgpu::TextureUsages as T;
            let extent = wgpu::Extent3d { width,height,depth_or_array_layers:1 };
            let color = self.device.create_texture(&wgpu::TextureDescriptor {
                label:Some("oe offscreen color"),size:extent,mip_level_count:1,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
                usage:T::RENDER_ATTACHMENT|T::COPY_SRC|T::TEXTURE_BINDING,view_formats:&[],
            });
            let depth = self.device.create_texture(&wgpu::TextureDescriptor {
                label:Some("oe offscreen depth"),size:extent,mip_level_count:1,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
                usage:T::RENDER_ATTACHMENT,view_formats:&[],
            });
            let color_view = color.create_view(&Default::default());
            let depth_view = depth.create_view(&Default::default());
            Ok((color,depth,color_view,depth_view))
        })?;
        Ok(FrameTarget{owner:self.owner.clone(),width,height,color,_depth:depth,color_view,depth_view,
            valid:false,bytes,_reservation:reservation})
    }

    /// Render directly into retained attachments, with no CPU readback.
    /// A successful render marks the target readable. Preflight errors leave
    /// prior contents valid; backend failures invalidate them.
    pub fn render_to_target(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits)->Result<(),TransferError>{
        self.render_to_target_lit(resources,target,draws,vp,clear,limits,None)
    }

    /// Optional world-space Lambert lighting using viewer-facing geometric
    /// triangle normals. No authored/smoothed normals or shadow maps.
    pub fn render_to_target_lit(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits,light:Option<DirectionalLight>)
        ->Result<(),TransferError>{
        self.render_to_target_impl(resources,target,draws,vp,clear,limits,light,None)
    }

    /// Single directional-light metallic/roughness BRDF with geometric normals.
    pub fn render_to_target_pbr(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits,view:PbrView<'_>)
        ->Result<(),TransferError>{
        if ![view.eye.x,view.eye.y,view.eye.z].iter().all(|v|v.is_finite()){
            return Err(invalid("invalid PBR camera position"));
        }
        self.render_to_target_impl(resources,target,draws,vp,clear,limits,Some(view.light),Some(view))
    }

    fn render_to_target_impl(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits,light:Option<DirectionalLight>,pbr:Option<PbrView<'_>>)
        ->Result<(),TransferError>{
        if !Arc::ptr_eq(&self.owner,&resources.owner)||!Arc::ptr_eq(&self.owner,&target.owner){
            return Err(TransferError::ForeignBuffer);
        }
        if draws.len()>limits.max_draws||!finite(vp){return Err(invalid("draw limit or invalid camera matrix"));}
        let mut triangles=0usize;
        for draw in draws{
            let mesh=resources.meshes.get(&draw.mesh).ok_or_else(||invalid("mesh absent from snapshot"))?;
            if !resources.materials.contains_key(&draw.material){return Err(invalid("material absent from snapshot"));}
            if !finite(vp*draw.model)||!finite(draw.model){return Err(invalid("invalid MVP or model"));}
            if light.is_some() && [draw.model.cols[0][3],draw.model.cols[1][3],
                draw.model.cols[2][3],draw.model.cols[3][3]] != [0.,0.,0.,1.]{
                return Err(invalid("lighting requires an affine model"));
            }
            triangles=add(triangles,mesh.indices as usize/3)?;
            if triangles>limits.max_triangles{return Err(invalid("triangle limit exceeded"));}
        }
        let _working=self.budget.reserve(mul(draws.len(),DRAW_UNIFORM_BYTES)?).map_err(TransferError::Budget)?;
        target.valid=false;
        self.transfer_scope(||{
            use wgpu::BufferUsages as B;
            use wgpu::util::DeviceExt;
            let layout=resources.pipeline.get_bind_group_layout(0);
            let mut prepared=Vec::new();
            prepared.try_reserve_exact(draws.len()).map_err(transfer_backend)?;
            for draw in draws {
                let mesh=resources.meshes.get(&draw.mesh).expect("preflight mesh");
                if !mesh.bounds.visible(vp*draw.model){continue;}
                let material=resources.materials.get(&draw.material).expect("preflight material");
                let texture=resources.textures.get(&material.texture).expect("snapshot texture");
                let mut params=[0.0f32;48];
                for (i,v) in (vp*draw.model).cols.iter().flatten().enumerate() {params[i]=*v;}
                for (i,v) in material.color.iter().enumerate() {params[16+i]=*v as f32/255.0;}
                for (i,v) in draw.model.cols.iter().flatten().enumerate(){params[20+i]=*v;}
                if let Some(light)=light{
                    let d=light.toward_light();
                    params[36..40].copy_from_slice(&[d.x,d.y,d.z,light.ambient()]);
                }else{params[39]=1.0;}
                if let Some(view)=&pbr{
                    let surface=view.surfaces.get(&draw.material).copied().unwrap_or_default();
                    params[40..44].copy_from_slice(&[surface.metallic as f32/255.,
                        surface.roughness as f32/255.,1.,0.]);
                    params[44..48].copy_from_slice(&[view.eye.x,view.eye.y,view.eye.z,0.]);
                }
                let uniform=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe draw uniform"),contents:bytemuck::cast_slice(&params),usage:B::UNIFORM,
                });
                let bind=self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label:Some("oe draw bindings"),layout:&layout,entries:&[
                        wgpu::BindGroupEntry {binding:0,resource:uniform.as_entire_binding()},
                        wgpu::BindGroupEntry {binding:1,resource:wgpu::BindingResource::TextureView(&texture.view)},
                    ],
                });
                prepared.push(Prepared {mesh,_uniform:uniform,bind});
            }
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {label:Some("oe render commands")});
            {
                let [r,g,b,a] = clear.map(|x|x as f64/255.0);
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label:Some("oe flat render"),
                    color_attachments:&[Some(wgpu::RenderPassColorAttachment {
                        view:&target.color_view,resolve_target:None,
                        ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color {r,g,b,a}),store:wgpu::StoreOp::Store},
                    })],
                    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {
                        view:&target.depth_view,depth_ops:Some(wgpu::Operations {load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Discard}),
                        stencil_ops:None,
                    }),timestamp_writes:None,occlusion_query_set:None,
                });
                pass.set_pipeline(&resources.pipeline);
                for p in &prepared {
                    pass.set_bind_group(0,&p.bind,&[]);
                    pass.set_vertex_buffer(0,p.mesh.vertex.slice(..));
                    pass.set_index_buffer(p.mesh.index.slice(..),wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.mesh.indices,0,0..1);
                }
            }
            self.queue.submit(Some(enc.finish()));
            self.device.poll(wgpu::Maintain::Wait);
            Ok(())
        })?;
        target.valid=true;
        Ok(())
    }

    /// Optional synchronous readback of the last successful frame.
    /// Repeated reads do not consume the target; output owns its own budget.
    pub fn read_target(&self,target:&FrameTarget)->Result<RenderedImage,TransferError>{
        if !Arc::ptr_eq(&self.owner,&target.owner){return Err(TransferError::ForeignBuffer);}
        if !target.valid{return Err(invalid("frame target has no valid rendered image"));}
        let (width,height)=(target.width,target.height);
        let row=mul(width as usize,4)?;
        let pitch=mul(add(row,255)?/256,256)?;
        let image_bytes=mul(row,height as usize)?;
        let staging_bytes=mul(pitch,height as usize)?;
        if staging_bytes as u64>self.device.limits().max_buffer_size{return Err(TransferError::DeviceLimit);}
        let output_reservation=self.budget.reserve(image_bytes).map_err(TransferError::Budget)?;
        let _staging=self.budget.reserve(staging_bytes).map_err(TransferError::Budget)?;
        let mut rgba=Vec::new();
        rgba.try_reserve_exact(image_bytes).map_err(transfer_backend)?;
        rgba.resize(image_bytes,0);
        self.transfer_scope(||{
            use wgpu::BufferUsages as B;
            let extent=wgpu::Extent3d{width,height,depth_or_array_layers:1};
            let read = self.device.create_buffer(&wgpu::BufferDescriptor {
                label:Some("oe offscreen readback"),size:staging_bytes as u64,
                usage:B::COPY_DST|B::MAP_READ,mapped_at_creation:false,
            });
            let mut enc=self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("oe frame readback")});
            enc.copy_texture_to_buffer(
                wgpu::ImageCopyTexture {texture:&target.color,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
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
        Ok(RenderedImage{width,height,rgba,_reservation:output_reservation})
    }

    /// Compatibility API: temporary target plus explicit readback.
    pub fn render_prepared(&self,resources:&GraphicsResources,draws:&[Draw],vp:Mat4,
        width:u32,height:u32,clear:[u8;4],limits:RenderLimits)->Result<RenderedImage,TransferError>{
        if !Arc::ptr_eq(&self.owner,&resources.owner){return Err(TransferError::ForeignBuffer);}
        let mut target=self.create_frame_target(width,height)?;
        self.render_to_target(resources,&mut target,draws,vp,clear,limits)?;
        self.read_target(&target)
    }
}
