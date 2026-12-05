//! Reference offscreen GPU renderer: indexed opaque textured meshes and depth.
//! Synchronous resident snapshots and optional directional diffuse lighting.
use super::{Gpu, transfer_backend};
use oe_core::{assets::{AlphaMode,Assets,Bounds,Material,TextureId}, budget::Reservation, device_buffer::TransferError,
    math::{Mat4,Vec3}, lighting::DirectionalLight, render::{Draw,MeshId,MaterialId}};
use std::{collections::{HashMap,HashSet},sync::{mpsc,Arc}};

#[derive(Debug, Clone, Copy)]
pub struct RenderLimits { pub max_draws: usize, pub max_triangles: usize }
/// Uniform bytes per draw, including model and lighting parameters.
pub const DRAW_UNIFORM_BYTES:usize=304;
/// Quantized metallic/roughness values (0..255).
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct PbrSurface{pub metallic:u8,pub roughness:u8}
impl Default for PbrSurface{fn default()->Self{Self{metallic:0,roughness:128}}}
pub struct PbrView<'a>{
    pub eye:Vec3,pub light:DirectionalLight,
    pub surfaces:&'a HashMap<MaterialId,PbrSurface>,
    pub shadow:Option<ShadowView>,
}
/// Opt-in linear HDR rendering. Exposure is in stops, environment and bloom
/// are nonnegative gains; emission values are linear albedo multipliers.
#[derive(Debug,Clone,Copy)]
pub struct HdrSettings{pub exposure:f32,pub environment:f32,pub bloom:f32,pub threshold:f32}
impl Default for HdrSettings{fn default()->Self{Self{exposure:0.,environment:0.35,bloom:0.3,threshold:1.}}}
impl HdrSettings{
    fn valid(self)->bool{
        (-4.0..=4.).contains(&self.exposure)&&(0.0..=4.).contains(&self.environment)
            &&(0.0..=2.).contains(&self.bloom)&&(0.0..=8.).contains(&self.threshold)
    }
}
/// Perspective sky rays: unit forward, right/up scaled by tan(half FOV).
#[derive(Debug,Clone,Copy)]
pub struct SkyView{pub forward:Vec3,pub right:Vec3,pub up:Vec3}
impl SkyView{
    fn valid(self)->bool{
        [self.forward,self.right,self.up].iter().all(|v|[v.x,v.y,v.z].iter().all(|x|x.is_finite()&&x.abs()<=100.)&&v.dot(*v)>1e-8)
    }
}
pub struct HdrView<'a>{pub settings:HdrSettings,pub emission:&'a HashMap<MaterialId,u8>,pub sky:Option<SkyView>}
fn linear_channel(c:u8)->f64{
    let v=f64::from(c)/255.;if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}
}
/// Fixed directional-light orthographic region, with a bounded depth map.
/// Geometry beyond this region remains lit. Resolution is chosen by the host.
#[derive(Debug,Clone,Copy)]
pub struct ShadowView{pub center:Vec3,pub radius:f32,pub resolution:u32}
impl ShadowView{
    fn matrix(self,light:DirectionalLight)->Option<Mat4>{
        if ![self.center.x,self.center.y,self.center.z,self.radius].iter().all(|x|x.is_finite())
            || !(0.5..=1000.).contains(&self.radius)||!(128..=2048).contains(&self.resolution){return None;}
        let z=light.toward_light();
        let up=if z.y.abs()>0.98{Vec3::new(1.,0.,0.)}else{Vec3::new(0.,1.,0.)};
        let x=up.cross(z).normalized()?;let y=z.cross(x).normalized()?;
        let eye=self.center+z*(self.radius+1.);
        let view=Mat4{cols:[[x.x,y.x,z.x,0.],[x.y,y.y,z.y,0.],[x.z,y.z,z.z,0.],
            [-x.dot(eye),-y.dot(eye),-z.dot(eye),1.]]};
        let r=self.radius;let near=0.1;let far=2.*r+2.;let d=1./(near-far);
        let proj=Mat4{cols:[[1./r,0.,0.,0.],[0.,1./r,0.,0.],[0.,0.,d,0.],[0.,0.,near*d,1.]]};
        let m=proj*view;
        if finite(m){Some(m)}else{None}
    }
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
struct Auxiliary{_texture:wgpu::Texture,view:wgpu::TextureView,_reservation:Reservation}
struct ReadbackCache{buffer:wgpu::Buffer,_reservation:Reservation}
struct FrameCache{shadow:Option<(u32,Auxiliary)>,hdr:Option<Auxiliary>,readback:Option<ReadbackCache>}
pub struct FrameTarget {
    pub(super) owner:Arc<()>,
    width:u32,height:u32,
    color:wgpu::Texture,
    _depth:wgpu::Texture,
    msaa:Option<Auxiliary>,samples:u32,msaa_hdr:bool,
    pub(super) color_view:wgpu::TextureView,
    depth_view:wgpu::TextureView,
    valid:bool,
    cache:Option<FrameCache>,
    bytes:usize,
    _reservation:Reservation,
}
impl FrameTarget{
    pub fn width(&self)->u32{self.width}
    pub fn height(&self)->u32{self.height}
    pub fn resident_bytes(&self)->usize{self.bytes+self.msaa.as_ref().map_or(0,|a|a._reservation.bytes())+self.cache.as_ref().map_or(0,|c|c.shadow.as_ref().map_or(0,|(_,a)|a._reservation.bytes())+c.hdr.as_ref().map_or(0,|a|a._reservation.bytes())+c.readback.as_ref().map_or(0,|a|a._reservation.bytes()))}
    /// Optional retained attachments. Disable to release them immediately.
    pub fn cache_attachments(&mut self,enabled:bool){if enabled{if self.cache.is_none(){self.cache=Some(FrameCache{shadow:None,hdr:None,readback:None});}}else{self.cache=None;}}
    pub fn has_frame(&self)->bool{self.valid}
}

struct ResidentMesh {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    indices: u32,
    bounds:Bounds,
}
struct ResidentEnvironment{specular:ResidentTexture,diffuse:ResidentTexture,_memory:Reservation}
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
    blend_pipeline:Option<wgpu::RenderPipeline>,
    color_layout:wgpu::BindGroupLayout,
    post_pipeline:Option<wgpu::RenderPipeline>,
    sky_pipeline:Option<wgpu::RenderPipeline>,
    shadow_pipeline:wgpu::RenderPipeline,
    cutout:bool,samples:u32,
    meshes: HashMap<MeshId,ResidentMesh>,
    materials: HashMap<MaterialId,Material>,
    textures: HashMap<Option<TextureId>,ResidentTexture>,
    normal_maps:HashMap<MaterialId,TextureId>,
    metallic_roughness_maps:HashMap<MaterialId,TextureId>,details:HashMap<MaterialId,oe_core::assets::MaterialDetail>,
    alpha_modes:HashMap<MaterialId,AlphaMode>,
    environment:Option<ResidentEnvironment>,
    bytes: usize,
    _reservation: Reservation,
}
impl GraphicsResources {
    /// A tint-only edit does not change any resident texture/mesh allocation.
    /// A different texture requires rebuilding the snapshot.
    pub fn update_tint(&mut self,id:MaterialId,material:Material)->bool{
        if !self.cutout&&material.color[3]!=255{return false;}
        if let Some(old)=self.materials.get_mut(&id){
            if old.texture==material.texture{*old=material;return true;}
        }
        false
    }
    pub fn mesh_count(&self) -> usize { self.meshes.len() }
    pub fn material_count(&self) -> usize { self.materials.len() }
    /// Includes a shared white texture for untextured materials, if used.
    pub fn texture_count(&self) -> usize { self.textures.len() }
    pub fn resident_bytes(&self) -> usize { self.bytes+self.environment.as_ref().map_or(0,|e|e._memory.bytes()) }
}

struct Prepared<'a> {
    mesh: &'a ResidentMesh,
    _uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    shadow_bind:Option<wgpu::BindGroup>,
    visible:bool,
    blend:bool,
    depth:f32,
    order:usize,
}

impl Gpu {
    /// Upload each distinct mesh and texture once, retaining the pipeline.
    /// The selected materials and assets are immutable snapshots, independent
    /// of subsequent host Assets changes. All logical checks precede upload.
    pub fn prepare_graphics(&self, assets: &Assets, draws: &[Draw], limits: RenderLimits)
        -> Result<GraphicsResources, TransferError>
    {
        self.prepare_graphics_impl(assets, draws, limits, false,false,1)
    }

    /// Opt-in binary alpha cutout. Matches CPU draw_cutout: final alpha
    /// below 128 discards the fragment; surviving fragments are opaque.
    /// The original opaque API still rejects alpha-bearing assets.
    pub fn prepare_graphics_cutout(&self, assets: &Assets, draws: &[Draw], limits: RenderLimits)
        -> Result<GraphicsResources, TransferError>
    {
        self.prepare_graphics_impl(assets, draws, limits, true,false,1)
    }

    /// Separate opt-in snapshot using a linear RGBA16Float color pipeline.
    pub fn prepare_graphics_hdr(&self,assets:&Assets,draws:&[Draw],limits:RenderLimits)->Result<GraphicsResources,TransferError>{
        self.prepare_graphics_impl(assets,draws,limits,true,true,1)
    }
    /// Four-sample LDR color/depth; legacy snapshots remain single-sample.
    pub fn prepare_graphics_msaa(&self,assets:&Assets,draws:&[Draw],limits:RenderLimits)->Result<GraphicsResources,TransferError>{
        self.prepare_graphics_impl(assets,draws,limits,true,false,4)
    }
    /// Resolve four-sample linear HDR before tone mapping.
    pub fn prepare_graphics_hdr_msaa(&self,assets:&Assets,draws:&[Draw],limits:RenderLimits)->Result<GraphicsResources,TransferError>{
        self.prepare_graphics_impl(assets,draws,limits,true,true,4)
    }
    fn prepare_graphics_impl(&self, assets: &Assets, draws: &[Draw], limits: RenderLimits, cutout: bool,hdr:bool,samples:u32)
        -> Result<GraphicsResources, TransferError>
    {
        if draws.len() > limits.max_draws { return Err(invalid("draw limit exceeded")); }
        let device_limits = self.device.limits();
        let mut mesh_ids = HashSet::new();
        let mut materials = HashMap::new();
        let mut texture_ids = HashSet::new();
        let mut normal_maps=HashMap::new();let mut metallic_roughness_maps=HashMap::new();let mut details=HashMap::new();
        let mut alpha_modes=HashMap::new();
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
                let vb=mul(mesh.vertices().len(),48)?;
                let ib=mul(mesh.indices().len(),4)?;
                if vb as u64 > device_limits.max_buffer_size || ib as u64 > device_limits.max_buffer_size {
                    return Err(TransferError::DeviceLimit);
                }
                resident=add(resident,add(vb,ib)?)?;
                staging=add(staging,vb)?;
            }
            if !cutout && material.color[3]!=255 { return Err(invalid("opaque renderer does not support material alpha")); }
            let alpha=assets.alpha_mode(draw.material);
            if !cutout&&alpha==AlphaMode::Blend{return Err(invalid("opaque renderer does not support blend mode"));}
            alpha_modes.insert(draw.material,if cutout{alpha}else{AlphaMode::Opaque});
            materials.insert(draw.material,material);
            let normal=assets.normal_map(draw.material);
            if let Some(id)=normal{normal_maps.insert(draw.material,id);}
            let mr=assets.metallic_roughness_map(draw.material);if let Some(id)=mr{metallic_roughness_maps.insert(draw.material,id);}
            if !cutout{if let Some(id)=material.texture{
                let t=assets.texture(id).ok_or_else(||invalid("missing texture"))?;
                if t.rgba().chunks_exact(4).any(|p|p[3]!=255){return Err(invalid("opaque renderer does not support texture alpha"));}
            }}
            let detail=assets.material_detail(draw.material);details.insert(draw.material,detail);
            for id in [Some(material.texture),normal.map(Some),mr.map(Some),detail.occlusion.map(Some),detail.emissive.map(Some)].into_iter().flatten(){
            if texture_ids.insert(id) {
                let (bytes,upload) = if let Some(id)=id {
                    let t=assets.texture(id).ok_or_else(||invalid("missing texture"))?;
                    if t.width()>device_limits.max_texture_dimension_2d || t.height()>device_limits.max_texture_dimension_2d {
                        return Err(TransferError::DeviceLimit);
                    }
                    let mut bytes=0usize;let mut upload=0usize;
                    for i in 0..t.mip_count(){
                        let (w,h,p)=t.mip(i).expect("validated mip");
                        let pitch=mul(add(mul(w as usize,4)?,255)?/256,256)?;
                        bytes=add(bytes,p.len())?;upload=add(upload,mul(pitch,h as usize)?)?;
                    }
                    (bytes,upload)
                } else {(4,256)};
                resident=add(resident,bytes)?;
                staging=add(staging,upload)?;
            }
            }
        }
        let reservation=self.budget.reserve(resident).map_err(TransferError::Budget)?;
        let _staging=self.budget.reserve(staging).map_err(TransferError::Budget)?;
        let mut meshes=HashMap::new();
        let mut textures=HashMap::new();
        meshes.try_reserve(mesh_ids.len()).map_err(transfer_backend)?;
        textures.try_reserve(texture_ids.len()).map_err(transfer_backend)?;
        let (pipeline,blend_pipeline,color_layout,shadow_pipeline,post_pipeline,sky_pipeline)=self.transfer_scope(|| {
            use wgpu::{BufferUsages as B,TextureUsages as T};
            use wgpu::util::DeviceExt;
            let shader = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label:Some("oe flat shader"),source:wgpu::ShaderSource::Wgsl(include_str!("flat_render.wgsl").into()),
            });
            let texture_entry=|binding,sample_type|wgpu::BindGroupLayoutEntry{
                binding,visibility:wgpu::ShaderStages::FRAGMENT,
                ty:wgpu::BindingType::Texture{sample_type,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None,
            };
            let color_layout=self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{
                label:Some("oe shared color layout"),entries:&[
                    wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,
                            min_binding_size:wgpu::BufferSize::new(DRAW_UNIFORM_BYTES as u64)},count:None},
                    texture_entry(1,wgpu::TextureSampleType::Float{filterable:true}),
                    texture_entry(2,wgpu::TextureSampleType::Depth),
                    texture_entry(3,wgpu::TextureSampleType::Float{filterable:true}),
                    texture_entry(4,wgpu::TextureSampleType::Float{filterable:true}),
                    texture_entry(5,wgpu::TextureSampleType::Float{filterable:true}),
                    texture_entry(6,wgpu::TextureSampleType::Float{filterable:true}),
                    texture_entry(7,wgpu::TextureSampleType::Float{filterable:false}),
                    texture_entry(8,wgpu::TextureSampleType::Float{filterable:false}),
                ],
            });
            let pipeline_layout=self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{
                label:Some("oe shared pipeline layout"),bind_group_layouts:&[&color_layout],push_constant_ranges:&[],
            });
            let make_color=|blend:bool|self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label:Some(if blend{"oe transparent pipeline"}else{"oe flat pipeline"}),layout:Some(&pipeline_layout),
                vertex:wgpu::VertexState {module:&shader,entry_point:"vs_main",buffers:&[
                    wgpu::VertexBufferLayout {array_stride:48,step_mode:wgpu::VertexStepMode::Vertex,
                        attributes:&[
                            wgpu::VertexAttribute {format:wgpu::VertexFormat::Float32x3,offset:0,shader_location:0},
                            wgpu::VertexAttribute {format:wgpu::VertexFormat::Float32x2,offset:12,shader_location:1},
                            wgpu::VertexAttribute {format:wgpu::VertexFormat::Float32x3,offset:20,shader_location:2},
                            wgpu::VertexAttribute {format:wgpu::VertexFormat::Float32x4,offset:32,shader_location:3},
                        ]}
                ]},
                primitive:wgpu::PrimitiveState { cull_mode:None,..Default::default() },
                depth_stencil:Some(wgpu::DepthStencilState {format:wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled:!blend,depth_compare:wgpu::CompareFunction::Less,
                    stencil:Default::default(),bias:Default::default()}),
                multisample:wgpu::MultisampleState{count:samples,..Default::default()},
                fragment:Some(wgpu::FragmentState {module:&shader,entry_point:"fs_main",targets:&[
                    Some(wgpu::ColorTargetState {format:if hdr{wgpu::TextureFormat::Rgba16Float}else{wgpu::TextureFormat::Rgba8Unorm},
                        blend:if blend{Some(wgpu::BlendState::ALPHA_BLENDING)}else{None},write_mask:wgpu::ColorWrites::ALL})
                ]}),multiview:None,
            });
            let pipeline=make_color(false);
            let blend_pipeline=alpha_modes.values().any(|m|*m==AlphaMode::Blend).then(||make_color(true));
            let shadow_pipeline=self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
                label:Some("oe directional depth pipeline"),layout:None,
                vertex:wgpu::VertexState{module:&shader,entry_point:"vs_shadow",buffers:&[
                    wgpu::VertexBufferLayout{array_stride:48,step_mode:wgpu::VertexStepMode::Vertex,
                        attributes:&[
                            wgpu::VertexAttribute{format:wgpu::VertexFormat::Float32x3,offset:0,shader_location:0},
                            wgpu::VertexAttribute{format:wgpu::VertexFormat::Float32x2,offset:12,shader_location:1},
                        ]}
                ]},
                primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
                depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),
                    bias:wgpu::DepthBiasState{constant:1,slope_scale:1.,clamp:0.}}),
                multisample:Default::default(),
                fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_shadow",targets:&[]}),
                multiview:None,
            });
            let (post_pipeline,sky_pipeline)=if hdr{
                let shader=self.device.create_shader_module(wgpu::ShaderModuleDescriptor{
                    label:Some("oe HDR composite"),source:wgpu::ShaderSource::Wgsl(include_str!("hdr_post.wgsl").into()),
                });
                let post=self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
                    label:Some("oe HDR tone map"),layout:None,
                    vertex:wgpu::VertexState{module:&shader,entry_point:"vs_fullscreen",buffers:&[]},
                    primitive:Default::default(),depth_stencil:None,multisample:Default::default(),
                    fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_post",targets:&[
                        Some(wgpu::ColorTargetState{format:wgpu::TextureFormat::Rgba8Unorm,blend:None,write_mask:wgpu::ColorWrites::ALL})
                    ]}),multiview:None,
                });
                let sky=self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
                    label:Some("oe analytic sky"),layout:None,
                    vertex:wgpu::VertexState{module:&shader,entry_point:"vs_fullscreen",buffers:&[]},
                    primitive:Default::default(),depth_stencil:None,multisample:wgpu::MultisampleState{count:samples,..Default::default()},
                    fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_sky",targets:&[
                        Some(wgpu::ColorTargetState{format:wgpu::TextureFormat::Rgba16Float,blend:None,write_mask:wgpu::ColorWrites::ALL})
                    ]}),multiview:None,
                });
                (Some(post),Some(sky))
            }else{(None,None)};
            for id in mesh_ids {
                let mesh=assets.mesh(id).expect("preflight mesh");
                let mut vertices=Vec::<[f32;12]>::new();
                vertices.try_reserve_exact(mesh.vertices().len()).map_err(transfer_backend)?;
                vertices.extend(mesh.vertices().iter().map(|v|[v.position.x,v.position.y,v.position.z,v.uv.x,v.uv.y,v.normal.x,v.normal.y,v.normal.z,v.tangent[0],v.tangent[1],v.tangent[2],v.tangent[3]]));
                let vertex=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe resident vertices"),contents:bytemuck::cast_slice(&vertices),usage:B::VERTEX,
                });
                let index=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe resident indices"),contents:bytemuck::cast_slice(mesh.indices()),usage:B::INDEX,
                });
                meshes.insert(id,ResidentMesh {vertex,index,indices:mesh.indices().len() as u32,bounds:mesh.bounds()});
            }
            for id in texture_ids {
                let source=id.map(|id|assets.texture(id).expect("preflight texture"));
                let (tw,th,levels)=source.map_or((1,1,1),|t|(t.width(),t.height(),t.mip_count()));
                let white=[255u8;4];
                let extent=wgpu::Extent3d {width:tw,height:th,depth_or_array_layers:1};
                let texture=self.device.create_texture(&wgpu::TextureDescriptor {
                    label:Some("oe resident texture"),size:extent,mip_level_count:levels as u32,sample_count:1,
                    dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
                    usage:T::TEXTURE_BINDING|T::COPY_DST,view_formats:&[],
                });
                for level in 0..levels{
                    let (w,h,texels)=source.map_or((1,1,&white[..]),|t|t.mip(level).expect("validated mip"));
                    self.queue.write_texture(
                        wgpu::ImageCopyTexture {texture:&texture,mip_level:level as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                        texels,wgpu::ImageDataLayout {offset:0,bytes_per_row:Some(w*4),rows_per_image:Some(h)},
                        wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},
                    );
                }
                let view=texture.create_view(&Default::default());
                textures.insert(id,ResidentTexture {_texture:texture,view});
            }
            self.queue.submit(std::iter::empty());
            self.device.poll(wgpu::Maintain::Wait);
            Ok((pipeline,blend_pipeline,color_layout,shadow_pipeline,post_pipeline,sky_pipeline))
        })?;
        Ok(GraphicsResources {owner:self.owner.clone(),pipeline,blend_pipeline,color_layout,shadow_pipeline,post_pipeline,sky_pipeline,cutout,samples,meshes,materials,textures,normal_maps,metallic_roughness_maps,details,alpha_modes,environment:None,bytes:resident,_reservation:reservation})
    }

    /// Upload prefiltered linear radiance. Replacement is transactional:
    /// keep the old environment until the complete upload succeeds.
    pub fn set_environment(&self,resources:&mut GraphicsResources,maps:Option<&oe_core::environment::IblMaps>)->Result<(),TransferError>{
        use oe_core::environment::Radiance;
        if !Arc::ptr_eq(&self.owner,&resources.owner){return Err(TransferError::ForeignBuffer);}
        let Some(maps)=maps else{resources.environment=None;return Ok(());};
        let base=maps.specular.first().ok_or_else(||invalid("Empty environment"))?;
        let max=self.device.limits().max_texture_dimension_2d;
        let levels=u32::BITS-base.width().max(base.height()).leading_zeros();
        if maps.specular.len()!=levels as usize||maps.specular.iter().enumerate().any(|(i,m)|m.width()!=(base.width()>>i).max(1)||m.height()!=(base.height()>>i).max(1)){
            return Err(invalid("Invalid environment mip layout"));
        }
        let mut resident=0;let mut staging=0;
        for m in maps.specular.iter().chain(std::iter::once(&maps.diffuse)){
            if m.width()>max||m.height()>max{return Err(TransferError::DeviceLimit);}
            resident=add(resident,mul(m.pixels().len(),16)?)?;
            let pitch=mul(add(mul(m.width() as usize,16)?,255)?/256,256)?;
            staging=add(staging,mul(pitch,m.height() as usize)?)?;
        }
        let memory=self.budget.reserve(resident).map_err(TransferError::Budget)?;
        let _staging=self.budget.reserve(staging).map_err(TransferError::Budget)?;
        let env=self.transfer_scope(||{
            let upload=|levels:&[Radiance]|{
                let first=&levels[0];
                let texture=self.device.create_texture(&wgpu::TextureDescriptor{
                    label:Some("oe linear environment"),size:wgpu::Extent3d{width:first.width(),height:first.height(),depth_or_array_layers:1},
                    mip_level_count:levels.len() as u32,sample_count:1,dimension:wgpu::TextureDimension::D2,
                    format:wgpu::TextureFormat::Rgba32Float,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[],
                });
                for (i,m) in levels.iter().enumerate(){
                    self.queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:i as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                        bytemuck::cast_slice(m.pixels()),wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(m.width()*16),rows_per_image:Some(m.height())},
                        wgpu::Extent3d{width:m.width(),height:m.height(),depth_or_array_layers:1});
                }
                let view=texture.create_view(&Default::default());ResidentTexture{_texture:texture,view}
            };
            let specular=upload(&maps.specular);let diffuse=upload(std::slice::from_ref(&maps.diffuse));
            self.queue.submit(std::iter::empty());self.device.poll(wgpu::Maintain::Wait);
            Ok(ResidentEnvironment{specular,diffuse,_memory:memory})
        })?;
        resources.environment=Some(env);Ok(())
    }

    /// Compatibility API: prepares a temporary snapshot for one frame.
    pub fn render_offscreen(&self, assets: &Assets, draws: &[Draw], vp: Mat4,
        width: u32, height: u32, clear: [u8;4], limits: RenderLimits)
        -> Result<RenderedImage, TransferError>
    {
        let max=self.device.limits().max_texture_dimension_2d;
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
        self.create_frame_target_samples(width,height,1,false)
    }
    pub fn create_frame_target_msaa(&self,width:u32,height:u32)->Result<FrameTarget,TransferError>{
        self.create_frame_target_samples(width,height,4,false)
    }
    pub fn create_frame_target_hdr_msaa(&self,width:u32,height:u32)->Result<FrameTarget,TransferError>{
        self.create_frame_target_samples(width,height,4,true)
    }
    fn create_frame_target_samples(&self,width:u32,height:u32,samples:u32,msaa_hdr:bool)->Result<FrameTarget,TransferError>{
        let max=self.device.limits().max_texture_dimension_2d;
        if width==0||height==0||width>max||height>max{return Err(TransferError::DeviceLimit);}
        let pixels=mul(width as usize,height as usize)?;
        let bytes=mul(pixels,4+4*samples as usize)?;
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
                label:Some("oe offscreen depth"),size:extent,mip_level_count:1,sample_count:samples,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
                usage:T::RENDER_ATTACHMENT,view_formats:&[],
            });
            let color_view = color.create_view(&Default::default());
            let depth_view = depth.create_view(&Default::default());
            Ok((color,depth,color_view,depth_view))
        })?;
        let msaa=if samples>1{
            let color_bytes=if msaa_hdr{8}else{4};
            let reservation=self.budget.reserve(mul(pixels,color_bytes*samples as usize)?).map_err(TransferError::Budget)?;
            Some(self.transfer_scope(||{
                let texture=self.device.create_texture(&wgpu::TextureDescriptor{label:Some("oe multisample color"),size:wgpu::Extent3d{width,height,depth_or_array_layers:1},mip_level_count:1,sample_count:samples,dimension:wgpu::TextureDimension::D2,format:if msaa_hdr{wgpu::TextureFormat::Rgba16Float}else{wgpu::TextureFormat::Rgba8Unorm},usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[]});
                let view=texture.create_view(&Default::default());Ok(Auxiliary{_texture:texture,view,_reservation:reservation})
            })?)
        }else{None};
        Ok(FrameTarget{owner:self.owner.clone(),width,height,color,_depth:depth,color_view,depth_view,msaa,samples,msaa_hdr,
            valid:false,cache:None,bytes,_reservation:reservation})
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
        self.render_to_target_impl(resources,target,draws,vp,clear,limits,light,None,None)
    }

    /// Single directional-light metallic/roughness BRDF with geometric normals.
    pub fn render_to_target_pbr(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits,view:PbrView<'_>)
        ->Result<(),TransferError>{
        if ![view.eye.x,view.eye.y,view.eye.z].iter().all(|v|v.is_finite()){
            return Err(invalid("invalid PBR camera position"));
        }
        self.render_to_target_impl(resources,target,draws,vp,clear,limits,Some(view.light),Some(view),None)
    }

    /// Render linear HDR, then perform bloom and tone mapping into the
    /// regular readable RGBA8 target. Requires an HDR snapshot.
    pub fn render_to_target_hdr(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits,view:PbrView<'_>,hdr:HdrView<'_>)
        ->Result<(),TransferError>{
        if ![view.eye.x,view.eye.y,view.eye.z].iter().all(|v|v.is_finite())||!hdr.settings.valid()||hdr.sky.is_some_and(|s|!s.valid()){ 
            return Err(invalid("invalid HDR camera or settings"));
        }
        self.render_to_target_impl(resources,target,draws,vp,clear,limits,Some(view.light),Some(view),Some(hdr))
    }
    fn auxiliary(&self,width:u32,height:u32,format:wgpu::TextureFormat,bytes:usize)->Result<Auxiliary,TransferError>{
        let reservation=self.budget.reserve(bytes).map_err(TransferError::Budget)?;
        self.transfer_scope(||{
            let texture=self.device.create_texture(&wgpu::TextureDescriptor{
                label:Some("oe cached attachment"),size:wgpu::Extent3d{width,height,depth_or_array_layers:1},
                mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[],
            });
            let view=texture.create_view(&Default::default());
            Ok(Auxiliary{_texture:texture,view,_reservation:reservation})
        })
    }
    fn render_to_target_impl(&self,resources:&GraphicsResources,target:&mut FrameTarget,
        draws:&[Draw],vp:Mat4,clear:[u8;4],limits:RenderLimits,light:Option<DirectionalLight>,pbr:Option<PbrView<'_>>,hdr:Option<HdrView<'_>>)
        ->Result<(),TransferError>{
        if !Arc::ptr_eq(&self.owner,&resources.owner)||!Arc::ptr_eq(&self.owner,&target.owner){
            return Err(TransferError::ForeignBuffer);
        }
        if resources.samples!=target.samples||(target.samples>1&&target.msaa_hdr!=hdr.is_some()){return Err(invalid("MSAA snapshot/target mismatch"));}
        if resources.post_pipeline.is_some()!=hdr.is_some(){return Err(invalid("HDR snapshot/render mismatch"));}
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
        let shadow=match pbr.as_ref().and_then(|v|v.shadow.map(|s|(s,v.light))){
            Some((s,l))=>Some((s.matrix(l).ok_or_else(||invalid("invalid shadow region"))?,s.resolution)),
            None=>None,
        };
        let shadow_size=shadow.map_or(1,|(_,size)|size);
        if shadow_size>self.device.limits().max_texture_dimension_2d{return Err(TransferError::DeviceLimit);}
        let shadow_bytes=mul(mul(shadow_size as usize,shadow_size as usize)?,4)?;
        let sky=hdr.as_ref().and_then(|h|h.sky);
        let hdr_texture_bytes=if hdr.is_some(){mul(mul(target.width as usize,target.height as usize)?,8)?}else{0};
        let post_bytes=if hdr.is_some(){16+if sky.is_some(){64}else{0}}else{0};
        let cached=target.cache.is_some();
        let transient=if cached{0}else{add(shadow_bytes,hdr_texture_bytes)?};
        let _working=self.budget.reserve(add(add(mul(draws.len(),DRAW_UNIFORM_BYTES)?,transient)?,post_bytes)?).map_err(TransferError::Budget)?;
        if let Some(cache)=&mut target.cache{
            if cache.shadow.as_ref().map(|(s,_)|*s)!=Some(shadow_size){
                cache.shadow=None;
                cache.shadow=Some((shadow_size,self.auxiliary(shadow_size,shadow_size,wgpu::TextureFormat::Depth32Float,shadow_bytes)?));
            }
            if hdr.is_none(){cache.hdr=None;}
            else if cache.hdr.is_none(){
                cache.hdr=Some(self.auxiliary(target.width,target.height,wgpu::TextureFormat::Rgba16Float,hdr_texture_bytes)?);
            }
        }
        target.valid=false;
        self.transfer_scope(||{
            use wgpu::BufferUsages as B;
            use wgpu::util::DeviceExt;
            let layout=&resources.color_layout;
            let shadow_layout=resources.shadow_pipeline.get_bind_group_layout(0);
            let shadow_texture=(!cached).then(||self.device.create_texture(&wgpu::TextureDescriptor{
                label:Some("oe directional shadow depth"),size:wgpu::Extent3d{width:shadow_size,height:shadow_size,depth_or_array_layers:1},
                mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[],
            }));
            let transient_shadow=shadow_texture.as_ref().map(|t|t.create_view(&Default::default()));
            let shadow_view=target.cache.as_ref().and_then(|c|c.shadow.as_ref().map(|(_,a)|&a.view)).or(transient_shadow.as_ref()).expect("shadow attachment");
            let hdr_texture=hdr.as_ref().filter(|_|!cached).map(|_|self.device.create_texture(&wgpu::TextureDescriptor{
                label:Some("oe linear HDR frame"),size:wgpu::Extent3d{width:target.width,height:target.height,depth_or_array_layers:1},
                mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba16Float,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[],
            }));
            let transient_hdr=hdr_texture.as_ref().map(|t|t.create_view(&Default::default()));
            let hdr_view=target.cache.as_ref().and_then(|c|c.hdr.as_ref().map(|a|&a.view)).or(transient_hdr.as_ref());
            let mut prepared=Vec::new();
            prepared.try_reserve_exact(draws.len()).map_err(transfer_backend)?;
            for (order,draw) in draws.iter().enumerate() {
                let mesh=resources.meshes.get(&draw.mesh).expect("preflight mesh");
                let visible=mesh.bounds.visible(vp*draw.model);
                let alpha=resources.alpha_modes.get(&draw.material).copied().unwrap_or_default();
                let blend=alpha==AlphaMode::Blend;
                let casts=!blend&&shadow.is_some_and(|(m,_)|mesh.bounds.visible(m*draw.model));
                if !visible&&!casts{continue;}
                let material=resources.materials.get(&draw.material).expect("preflight material");
                let texture=resources.textures.get(&material.texture).expect("snapshot texture");
                let normal=resources.normal_maps.get(&draw.material).and_then(|id|resources.textures.get(&Some(*id)));
                let mr=resources.metallic_roughness_maps.get(&draw.material).and_then(|id|resources.textures.get(&Some(*id)));
                let detail=resources.details.get(&draw.material).copied().unwrap_or_default();
                let ao=detail.occlusion.and_then(|id|resources.textures.get(&Some(id)));
                let emissive=detail.emissive.and_then(|id|resources.textures.get(&Some(id)));
                let mut params=[0.0f32;76];
                params[68..72].copy_from_slice(&[detail.emissive_factor[0],detail.emissive_factor[1],detail.emissive_factor[2],detail.occlusion_strength]);
                params[72..76].copy_from_slice(&[detail.normal_scale,detail.alpha_cutoff,if resources.environment.is_some(){1.}else{0.},0.]);
                params[64]=match alpha{AlphaMode::Opaque=>0.,AlphaMode::Mask=>1.,AlphaMode::Blend=>2.};
                if let Some(h)=&hdr{params[65]=1.;params[66]=h.settings.environment;
                    params[67]=f32::from(h.emission.get(&draw.material).copied().unwrap_or(0))*8./255.;}
                let center=mesh.bounds.min*0.5+mesh.bounds.max*0.5;
                let clip=(vp*draw.model).transform([center.x,center.y,center.z,1.]);
                let depth=if clip[3]>0.&&clip[2].is_finite(){clip[2]/clip[3]}else{1.};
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
                    params[44..48].copy_from_slice(&[view.eye.x,view.eye.y,view.eye.z,(if normal.is_some(){1.}else{0.})+(if mr.is_some(){2.}else{0.})+(if ao.is_some(){4.}else{0.})+(if emissive.is_some(){8.}else{0.})]);
                }
                if let Some((m,_))=shadow{
                    params[43]=1.;
                    for (i,v) in (m*draw.model).cols.iter().flatten().enumerate(){params[48+i]=*v;}
                }
                let uniform=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label:Some("oe draw uniform"),contents:bytemuck::cast_slice(&params),usage:B::UNIFORM,
                });
                let bind=self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label:Some("oe draw bindings"),layout,entries:&[
                        wgpu::BindGroupEntry {binding:0,resource:uniform.as_entire_binding()},
                        wgpu::BindGroupEntry {binding:1,resource:wgpu::BindingResource::TextureView(&texture.view)},
                        wgpu::BindGroupEntry {binding:2,resource:wgpu::BindingResource::TextureView(shadow_view)},
                        wgpu::BindGroupEntry {binding:3,resource:wgpu::BindingResource::TextureView(&normal.unwrap_or(texture).view)},
                        wgpu::BindGroupEntry {binding:4,resource:wgpu::BindingResource::TextureView(&mr.unwrap_or(texture).view)},
                        wgpu::BindGroupEntry {binding:5,resource:wgpu::BindingResource::TextureView(&ao.unwrap_or(texture).view)},
                        wgpu::BindGroupEntry {binding:6,resource:wgpu::BindingResource::TextureView(&emissive.unwrap_or(texture).view)},
                        wgpu::BindGroupEntry {binding:7,resource:wgpu::BindingResource::TextureView(resources.environment.as_ref().map_or(&texture.view,|e|&e.specular.view))},
                        wgpu::BindGroupEntry {binding:8,resource:wgpu::BindingResource::TextureView(resources.environment.as_ref().map_or(&texture.view,|e|&e.diffuse.view))},
                    ],
                });
                let shadow_bind=if casts{Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor{
                    label:Some("oe shadow bindings"),layout:&shadow_layout,entries:&[
                        wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},
                        wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&texture.view)},
                    ],
                }))}else{None};
                prepared.push(Prepared {mesh,_uniform:uniform,bind,shadow_bind,visible,blend,depth,order});
            }
            prepared.sort_unstable_by(|a,b|a.blend.cmp(&b.blend).then_with(||if a.blend{b.depth.total_cmp(&a.depth)}else{std::cmp::Ordering::Equal}).then(a.order.cmp(&b.order)));
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {label:Some("oe render commands")});
            // Clear even the 1x1 dummy map before binding it in the color pass.
            {
                let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{
                    label:Some("oe shadow depth pass"),color_attachments:&[],
                    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{
                        view:shadow_view,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Store}),
                        stencil_ops:None,
                    }),timestamp_writes:None,occlusion_query_set:None,
                });
                if shadow.is_some(){
                    pass.set_pipeline(&resources.shadow_pipeline);
                    for p in &prepared{
                        let Some(bind)=&p.shadow_bind else{continue;};
                        pass.set_bind_group(0,bind,&[]);
                        pass.set_vertex_buffer(0,p.mesh.vertex.slice(..));
                        pass.set_index_buffer(p.mesh.index.slice(..),wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..p.mesh.indices,0,0..1);
                    }
                }
            }
            if let (Some(s),Some(view),Some(pipeline))=(sky,hdr_view,&resources.sky_pipeline){
                let p=[s.forward.x,s.forward.y,s.forward.z,0.,s.right.x,s.right.y,s.right.z,0.,
                    s.up.x,s.up.y,s.up.z,0.,target.width as f32,target.height as f32,0.,0.];
                let uniform=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor{
                    label:Some("oe sky rays"),contents:bytemuck::cast_slice(&p),usage:B::UNIFORM,
                });
                let bind=self.device.create_bind_group(&wgpu::BindGroupDescriptor{
                    label:Some("oe sky bindings"),layout:&pipeline.get_bind_group_layout(0),
                    entries:&[wgpu::BindGroupEntry{binding:2,resource:uniform.as_entire_binding()}],
                });
                let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{
                    label:Some("oe analytic sky pass"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                        view:target.msaa.as_ref().map_or(view,|a|&a.view),resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store},
                    })],depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,
                });
                pass.set_pipeline(pipeline);pass.set_bind_group(0,&bind,&[]);pass.draw(0..3,0..1);
            }
            {
                let [r,g,b,a] = if hdr.is_some(){[linear_channel(clear[0]),linear_channel(clear[1]),linear_channel(clear[2]),f64::from(clear[3])/255.]}else{clear.map(|x|x as f64/255.0)};
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label:Some("oe flat render"),
                    color_attachments:&[Some(wgpu::RenderPassColorAttachment {
                        view:target.msaa.as_ref().map(|a|&a.view).unwrap_or_else(||hdr_view.unwrap_or(&target.color_view)),resolve_target:target.msaa.as_ref().map(|_|hdr_view.unwrap_or(&target.color_view)),
                        ops:wgpu::Operations {load:if sky.is_some(){wgpu::LoadOp::Load}else{wgpu::LoadOp::Clear(wgpu::Color {r,g,b,a})},store:wgpu::StoreOp::Store},
                    })],
                    depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {
                        view:&target.depth_view,depth_ops:Some(wgpu::Operations {load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Discard}),
                        stencil_ops:None,
                    }),timestamp_writes:None,occlusion_query_set:None,
                });
                pass.set_pipeline(&resources.pipeline);
                let mut blending=false;
                for p in &prepared {
                    if !p.visible{continue;}
                    if p.blend&&!blending{pass.set_pipeline(resources.blend_pipeline.as_ref().expect("blend pipeline"));blending=true;}
                    pass.set_bind_group(0,&p.bind,&[]);
                    pass.set_vertex_buffer(0,p.mesh.vertex.slice(..));
                    pass.set_index_buffer(p.mesh.index.slice(..),wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..p.mesh.indices,0,0..1);
                }
            }
            if let (Some(h),Some(view),Some(pipeline))=(&hdr,hdr_view,&resources.post_pipeline){
                let p=[2f32.powf(h.settings.exposure),h.settings.bloom,h.settings.threshold,0.];
                let uniform=self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor{
                    label:Some("oe post parameters"),contents:bytemuck::cast_slice(&p),usage:B::UNIFORM,
                });
                let bind=self.device.create_bind_group(&wgpu::BindGroupDescriptor{
                    label:Some("oe HDR composite bindings"),layout:&pipeline.get_bind_group_layout(0),entries:&[
                        wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(view)},
                        wgpu::BindGroupEntry{binding:1,resource:uniform.as_entire_binding()},
                    ],
                });
                let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{
                    label:Some("oe HDR bloom and tone mapping"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                        view:&target.color_view,resolve_target:None,
                        ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store},
                    })],depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,
                });
                pass.set_pipeline(pipeline);pass.set_bind_group(0,&bind,&[]);pass.draw(0..3,0..1);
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
        self.read_target_impl(target,None)
    }
    /// Reuse a MAP_READ staging buffer on a cache-enabled target.
    /// Returned CPU image still owns a distinct reservation.
    pub fn read_target_cached(&self,target:&mut FrameTarget)->Result<RenderedImage,TransferError>{
        if !Arc::ptr_eq(&self.owner,&target.owner){return Err(TransferError::ForeignBuffer);}
        if !target.valid{return Err(invalid("frame target has no valid rendered image"));}
        if let Some(cache)=&mut target.cache{
            if cache.readback.is_none(){
                let row=mul(target.width as usize,4)?;
                let pitch=mul(add(row,255)?/256,256)?;
                let bytes=mul(pitch,target.height as usize)?;
                if bytes as u64>self.device.limits().max_buffer_size{return Err(TransferError::DeviceLimit);}
                let reservation=self.budget.reserve(bytes).map_err(TransferError::Budget)?;
                let buffer=self.transfer_scope(||Ok(self.device.create_buffer(&wgpu::BufferDescriptor{
                    label:Some("oe retained readback"),size:bytes as u64,usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation:false,
                })))?;
                cache.readback=Some(ReadbackCache{buffer,_reservation:reservation});
            }
        }
        self.read_target_impl(target,target.cache.as_ref().and_then(|c|c.readback.as_ref()).map(|r|&r.buffer))
    }
    fn read_target_impl(&self,target:&FrameTarget,cached:Option<&wgpu::Buffer>)->Result<RenderedImage,TransferError>{
        if !Arc::ptr_eq(&self.owner,&target.owner){return Err(TransferError::ForeignBuffer);}
        if !target.valid{return Err(invalid("frame target has no valid rendered image"));}
        let (width,height)=(target.width,target.height);
        let row=mul(width as usize,4)?;
        let pitch=mul(add(row,255)?/256,256)?;
        let image_bytes=mul(row,height as usize)?;
        let staging_bytes=mul(pitch,height as usize)?;
        if staging_bytes as u64>self.device.limits().max_buffer_size{return Err(TransferError::DeviceLimit);}
        let output_reservation=self.budget.reserve(image_bytes).map_err(TransferError::Budget)?;
        let _staging=if cached.is_none(){Some(self.budget.reserve(staging_bytes).map_err(TransferError::Budget)?)}else{None};
        let mut rgba=Vec::new();
        rgba.try_reserve_exact(image_bytes).map_err(transfer_backend)?;
        rgba.resize(image_bytes,0);
        self.transfer_scope(||{
            use wgpu::BufferUsages as B;
            let extent=wgpu::Extent3d{width,height,depth_or_array_layers:1};
            let transient=cached.is_none().then(||self.device.create_buffer(&wgpu::BufferDescriptor {
                label:Some("oe offscreen readback"),size:staging_bytes as u64,
                usage:B::COPY_DST|B::MAP_READ,mapped_at_creation:false,
            }));
            let read=cached.or(transient.as_ref()).expect("readback buffer");
            let mut enc=self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("oe frame readback")});
            enc.copy_texture_to_buffer(
                wgpu::ImageCopyTexture {texture:&target.color,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                wgpu::ImageCopyBuffer {buffer:read,layout:wgpu::ImageDataLayout {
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
