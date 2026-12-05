//! Restricted GLB 2.0 geometry importer, not a general glTF scene loader.
use oe_core::{assets::{Assets,AssetError,Vertex},budget::{Budget,BudgetExceeded,Reservation},
    math::{Vec2,Vec3},render::MeshId};
use serde_json::Value;
mod rig;

#[derive(Debug,Clone,Copy)]
pub struct GlbLimits {
    pub max_input_bytes:usize,
    pub max_json_bytes:usize,
    pub max_vertices:usize,
    pub max_indices:usize,
    /// Logical allowance for JSON parser and metadata, not a hard RSS cap.
    pub json_allowance:usize,
}
impl Default for GlbLimits {
    fn default()->Self {Self{max_input_bytes:64*1024*1024,max_json_bytes:1024*1024,
        max_vertices:1_000_000,max_indices:3_000_000,json_allowance:16*1024*1024}}
}
#[derive(Debug)]
pub enum GlbError {
    Invalid, Unsupported, Limit, Overflow, Allocation, Json(serde_json::Error),
    Budget(BudgetExceeded), Asset(AssetError),
}
/// Base-color material for one or more static triangle primitives.
pub struct ImportedMaterial{pub color:[u8;4],pub metallic:u8,pub roughness:u8,pub alpha:oe_core::assets::AlphaMode,pub image:Option<crate::ImportedImage>,pub normal_image:Option<crate::ImportedImage>,pub metallic_roughness_image:Option<crate::ImportedImage>,pub occlusion_image:Option<crate::ImportedImage>,pub emissive_image:Option<crate::ImportedImage>,pub detail:oe_core::assets::MaterialDetail}
#[derive(Debug,Clone)]
pub struct MaterialPart{
    pub vertices:std::ops::Range<usize>,pub indices:std::ops::Range<usize>,pub material:usize,
}
pub struct MaterialGroups{
    pub parts:Vec<MaterialPart>,pub materials:Vec<ImportedMaterial>,_reservation:Reservation,
}
pub struct ImportedMesh {
    vertices:Vec<Vertex>,indices:Vec<u32>,_reservation:Reservation,
    material:Option<ImportedMaterial>,material_warning:Option<&'static str>,groups:Option<MaterialGroups>,rig:Option<std::sync::Arc<oe_core::skeletal::Rig>>,rig_warning:Option<&'static str>,
}
impl ImportedMesh {
    pub fn vertices(&self)->&[Vertex]{&self.vertices}
    pub fn indices(&self)->&[u32]{&self.indices}
    pub fn material(&self)->Option<&ImportedMaterial>{self.material.as_ref()}
    pub fn material_warning(&self)->Option<&'static str>{self.material_warning}
    pub fn material_groups(&self)->Option<&MaterialGroups>{self.groups.as_ref()}
    pub fn rig(&self)->Option<&std::sync::Arc<oe_core::skeletal::Rig>>{self.rig.as_ref()}
    pub fn rig_warning(&self)->Option<&'static str>{self.rig_warning}
    pub(crate) fn from_geometry(vertices:Vec<Vertex>,indices:Vec<u32>,reservation:Reservation,warning:Option<&'static str>)->Self{
        Self{vertices,indices,_reservation:reservation,material:None,material_warning:warning,groups:None,rig:None,rig_warning:None}
    }
}
fn add(a:usize,b:usize)->Result<usize,GlbError>{a.checked_add(b).ok_or(GlbError::Overflow)}
fn mul(a:usize,b:usize)->Result<usize,GlbError>{a.checked_mul(b).ok_or(GlbError::Overflow)}
fn le32(b:&[u8])->u32{u32::from_le_bytes(b.try_into().expect("four bytes"))}
fn number(v:&Value)->Result<usize,GlbError>{
    usize::try_from(v.as_u64().ok_or(GlbError::Invalid)?).map_err(|_|GlbError::Overflow)
}
fn field(v:&Value,key:&str)->Result<usize,GlbError>{
    number(v.get(key).ok_or(GlbError::Invalid)?)
}
fn optional(v:&Value,key:&str,default:usize)->Result<usize,GlbError>{
    match v.get(key){Some(x)=>number(x),None=>Ok(default)}
}
fn entry<'a>(root:&'a Value,key:&str,index:usize)->Result<&'a Value,GlbError>{
    root.get(key).and_then(Value::as_array).and_then(|a|a.get(index))
        .filter(|v|v.is_object()).ok_or(GlbError::Invalid)
}
fn no_extensions(v:&Value)->Result<(),GlbError>{
    if v.get("extensions").is_some(){return Err(GlbError::Unsupported);}
    Ok(())
}
fn chunk<'a>(bytes:&'a [u8],at:usize,kind:&[u8;4])->Result<(&'a [u8],usize),GlbError>{
    let header=add(at,8)?;
    if header>bytes.len(){return Err(GlbError::Invalid);}
    let len=le32(&bytes[at..at+4]) as usize;
    if len%4!=0||&bytes[at+4..header]!=kind{return Err(GlbError::Invalid);}
    let end=add(header,len)?;
    if end>bytes.len(){return Err(GlbError::Invalid);}
    Ok((&bytes[header..end],end))
}
fn envelope(bytes:&[u8],limits:GlbLimits)->Result<(&[u8],&[u8]),GlbError>{
    if bytes.len()>limits.max_input_bytes{return Err(GlbError::Limit);}
    if bytes.len()<12||&bytes[..4]!=b"glTF"||le32(&bytes[4..8])!=2
        ||le32(&bytes[8..12]) as usize!=bytes.len(){return Err(GlbError::Invalid);}
    let (json,at)=chunk(bytes,12,b"JSON")?;
    if json.len()>limits.max_json_bytes{return Err(GlbError::Limit);}
    let (bin,end)=chunk(bytes,at,b"BIN\0")?;
    if end!=bytes.len(){return Err(GlbError::Unsupported);}
    Ok((json,bin))
}

struct Access<'a>{bytes:&'a [u8],count:usize,stride:usize,element:usize,component:usize}
impl Access<'_>{
    fn item(&self,i:usize)->&[u8]{
        let start=i*self.stride;
        &self.bytes[start..start+self.element]
    }
}
/// Validate selected accessor and buffer view, including interleaved vertex data.
fn accessor<'a>(root:&Value,bin:&'a [u8],id:usize,kind:&str,vertex:bool)
    ->Result<Access<'a>,GlbError>
{
    accessor_extended(root,bin,id,kind,vertex,false)
}
fn accessor_extended<'a>(root:&Value,bin:&'a [u8],id:usize,kind:&str,vertex:bool,rig:bool)->Result<Access<'a>,GlbError>{
    let a=entry(root,"accessors",id)?;
    no_extensions(a)?;
    if a.get("sparse").is_some(){return Err(GlbError::Unsupported);}
    if let Some(normalized)=a.get("normalized"){
        if normalized.as_bool()!=Some(false)&&!(rig&&kind=="VEC4"&&normalized.as_bool()==Some(true)){return Err(GlbError::Unsupported);}
    }
    if a.get("type").and_then(Value::as_str)!=Some(kind){return Err(GlbError::Unsupported);}
    let component=field(a,"componentType")?;
    let (width,lanes)=match (kind,component){
        ("VEC3",5126)=>(4,3),("VEC2",5126)=>(4,2),
        ("VEC4",5121) if rig=>(1,4),("VEC4",5123) if rig=>(2,4),("VEC4",5126)=>(4,4),
        ("MAT4",5126) if rig=>(4,16),("SCALAR",5126) if rig=>(4,1),
        ("SCALAR",5121)=>(1,1),("SCALAR",5123)=>(2,1),("SCALAR",5125)=>(4,1),
        _=>return Err(GlbError::Unsupported),
    };
    let element=width*lanes;
    let view=entry(root,"bufferViews",field(a,"bufferView")?)?;
    no_extensions(view)?;
    if field(view,"buffer")?!=0{return Err(GlbError::Unsupported);}
    let start=optional(view,"byteOffset",0)?;
    let len=field(view,"byteLength")?;
    let end=add(start,len)?;
    if end>bin.len(){return Err(GlbError::Invalid);}
    let offset=optional(a,"byteOffset",0)?;
    let stride=optional(view,"byteStride",element)?;
    if view.get("byteStride").is_some() &&
        (!vertex||stride<4||stride>252||stride%4!=0){return Err(GlbError::Unsupported);}
    if stride<element||stride%width!=0||offset%width!=0
        ||add(start,offset)?%width!=0{return Err(GlbError::Invalid);}
    if vertex&&(offset%4!=0||add(start,offset)?%4!=0){return Err(GlbError::Invalid);}
    let count=field(a,"count")?;
    if count==0{return Err(GlbError::Invalid);}
    let used=add(mul(count-1,stride)?,element)?;
    if add(offset,used)?>len{return Err(GlbError::Invalid);}
    let first=add(start,offset)?;
    Ok(Access{bytes:&bin[first..add(first,used)?],count,stride,element,component})
}
fn floats<const N:usize>(item:&[u8])->Result<[f32;N],GlbError>{
    let out=std::array::from_fn(|i|f32::from_le_bytes(item[i*4..i*4+4].try_into().unwrap()));
    if !out.iter().all(|v|v.is_finite()){return Err(GlbError::Invalid);}
    Ok(out)
}
/// Import one explicitly selected mesh primitive in local coordinates.
/// TRIANGLES, float POSITION and optional float TEXCOORD_0, u8/u16/u32
/// indices (or generated sequential indices). No node transforms, material
/// loading, animation, sparse accessors, compression or external buffers.
/// Only the selected geometry is validated, not the entire glTF document.
pub fn decode_glb(bytes:&[u8],mesh:usize,primitive:usize,limits:GlbLimits,budget:&Budget)
    ->Result<ImportedMesh,GlbError>
{
    let (json,bin)=envelope(bytes,limits)?;
    let _json=budget.reserve(limits.json_allowance).map_err(GlbError::Budget)?;
    let root:Value=serde_json::from_slice(json).map_err(GlbError::Json)?;
    let bin=validate_document(&root,bin)?;
    decode_primitive(&root,bin,mesh,primitive,limits,budget)
}
fn validate_document<'a>(root:&Value,bin:&'a [u8])->Result<&'a [u8],GlbError>{
    if !root.is_object()||root.get("asset").and_then(|a|a.get("version"))
        .and_then(Value::as_str)!=Some("2.0"){return Err(GlbError::Invalid);}
    if let Some(required)=root.get("extensionsRequired"){
        if !required.as_array().is_some_and(|a|a.is_empty()){return Err(GlbError::Unsupported);}
    }
    let buffers=root.get("buffers").and_then(Value::as_array).ok_or(GlbError::Invalid)?;
    if buffers.len()!=1||buffers[0].get("uri").is_some(){return Err(GlbError::Unsupported);}
    let declared=field(&buffers[0],"byteLength")?;
    if declared>bin.len()||bin.len()-declared>3{return Err(GlbError::Invalid);}
    if bin[declared..].iter().any(|&x|x!=0){return Err(GlbError::Invalid);}
    Ok(&bin[..declared])
}
fn decode_primitive(root:&Value,bin:&[u8],mesh:usize,primitive:usize,limits:GlbLimits,budget:&Budget)->Result<ImportedMesh,GlbError>{
    let m=entry(root,"meshes",mesh)?;
    no_extensions(m)?;
    let p=entry(m,"primitives",primitive)?;
    no_extensions(p)?;
    if optional(p,"mode",4)?!=4||p.get("targets").is_some(){return Err(GlbError::Unsupported);}
    let attrs=p.get("attributes").filter(|v|v.is_object()).ok_or(GlbError::Invalid)?;
    let pos=accessor(&root,bin,field(attrs,"POSITION")?,"VEC3",true)?;
    let uv=match attrs.get("TEXCOORD_0"){
        Some(a)=>Some(accessor(&root,bin,number(a)?,"VEC2",true)?),None=>None,
    };
    let normal=attrs.get("NORMAL").map(|a|accessor(root,bin,number(a)?,"VEC3",true)).transpose()?;
    let tangent=attrs.get("TANGENT").map(|a|accessor(root,bin,number(a)?,"VEC4",true)).transpose()?;
    if uv.as_ref().is_some_and(|a|a.count!=pos.count)||normal.as_ref().is_some_and(|a|a.count!=pos.count)||tangent.as_ref().is_some_and(|a|a.count!=pos.count){return Err(GlbError::Invalid);}
    let idx=match p.get("indices"){
        Some(a)=>Some(accessor(&root,bin,number(a)?,"SCALAR",false)?),None=>None,
    };
    let count=idx.as_ref().map_or(pos.count,|a|a.count);
    if pos.count>limits.max_vertices||count>limits.max_indices{return Err(GlbError::Limit);}
    if count%3!=0||u32::try_from(pos.count).is_err(){return Err(GlbError::Invalid);}
    let size=add(mul(pos.count,std::mem::size_of::<Vertex>())?,mul(count,4)?)?;
    let reservation=budget.reserve(size).map_err(GlbError::Budget)?;
    let mut vertices=Vec::new();
    vertices.try_reserve_exact(pos.count).map_err(|_|GlbError::Allocation)?;
    let mut indices=Vec::new();
    indices.try_reserve_exact(count).map_err(|_|GlbError::Allocation)?;
    for i in 0..pos.count{
        let [x,y,z]=floats::<3>(pos.item(i))?;
        let [u,v]=match &uv{Some(a)=>floats::<2>(a.item(i))?,None=>[0.,0.]};
        let n=match &normal{Some(a)=>{let [x,y,z]=floats::<3>(a.item(i))?;Vec3::new(x,y,z).normalized().ok_or(GlbError::Invalid)?},None=>Vec3::ZERO};
        let t=match &tangent{
            Some(a)=>{let [x,y,z,w]=floats::<4>(a.item(i))?;
                if w!=1.&&w != -1.{return Err(GlbError::Invalid);}
                let v=Vec3::new(x,y,z).normalized().ok_or(GlbError::Invalid)?;
                [v.x,v.y,v.z,w]
            },None=>[0.;4],
        };
        vertices.push(Vertex{position:Vec3::new(x,y,z),uv:Vec2::new(u,v),normal:n,tangent:t});
    }
    for i in 0..count{
        let index=match &idx{
            Some(a)=>match a.component{
                5121=>u32::from(a.item(i)[0]),
                5123=>u32::from(u16::from_le_bytes(a.item(i).try_into().unwrap())),
                5125=>le32(a.item(i)),_=>unreachable!(),
            },
            None=>i as u32,
        };
        if index as usize>=pos.count || idx.as_ref().is_some_and(|a| match a.component {
            5121=>index==u8::MAX as u32,5123=>index==u16::MAX as u32,5125=>index==u32::MAX,_=>false,
        }) {return Err(GlbError::Invalid);}
        indices.push(index);
    }
    Ok(ImportedMesh{vertices,indices,_reservation:reservation,material:None,material_warning:None,groups:None,rig:None,rig_warning:None})
}
/// Flatten the selected static GLB scene into a single mesh, preserving
/// node transforms and every triangle primitive. Materials, skinning and
/// animation are not evaluated; the original file remains unchanged.
pub fn decode_glb_scene_geometry(bytes:&[u8],limits:GlbLimits,budget:&Budget)->Result<ImportedMesh,GlbError>{
    decode_scene(bytes,limits,budget,false)
}
/// Geometry plus common or per-primitive embedded base-color materials.
pub fn decode_glb_asset(bytes:&[u8],limits:GlbLimits,budget:&Budget)->Result<ImportedMesh,GlbError>{
    let mut mesh=decode_scene(bytes,limits,budget,true)?;
    match rig::decode(bytes,limits,budget,mesh.vertices.len()){
        Ok(Some(r))=>{
            // Keep the initial geometry identical in the resource preview,
            // newly added objects, and restored scenes. Retain original
            // local vertices inside the rig for subsequent animation.
            let first=(!r.clips().is_empty()).then_some(0);
            match r.sample(first,0.,budget){
                Ok(pose)=>{mesh.vertices.copy_from_slice(&pose.vertices);mesh.rig=Some(std::sync::Arc::new(r));}
                Err(_)=>mesh.rig_warning=Some("GLB animation or skin unsupported; static fallback"),
            }
        },
        Ok(None)=>{},
        Err(_)=>mesh.rig_warning=Some("GLB animation or skin unsupported; static fallback"),
    }
    Ok(mesh)
}
fn decode_scene(bytes:&[u8],limits:GlbLimits,budget:&Budget,load_material:bool)->Result<ImportedMesh,GlbError>{
    use oe_core::math::Mat4;
    let (json,bin)=envelope(bytes,limits)?;
    let _json=budget.reserve(limits.json_allowance).map_err(GlbError::Budget)?;
    let root:Value=serde_json::from_slice(json).map_err(GlbError::Json)?;
    let bin=validate_document(&root,bin)?;
    let meshes=root.get("meshes").and_then(Value::as_array).ok_or(GlbError::Invalid)?;
    const MAX_PARTS:usize=4096;
    let mut instances=Vec::new();
    if let Some(scenes)=root.get("scenes"){
        let scene=scenes.as_array().and_then(|s|s.get(optional(&root,"scene",0).ok()?)).ok_or(GlbError::Invalid)?;
        let roots=scene.get("nodes").and_then(Value::as_array).ok_or(GlbError::Invalid)?;
        if roots.len()>MAX_PARTS{return Err(GlbError::Limit);}
        let mut stack=Vec::new();
        for n in roots.iter().rev(){stack.push((number(n)?,Mat4::IDENTITY));}
        let mut seen=std::collections::HashSet::new();
        while let Some((id,parent))=stack.pop(){
            if seen.len()>=MAX_PARTS{return Err(GlbError::Limit);}
            if !seen.insert(id){return Err(GlbError::Invalid);}
            let node=entry(&root,"nodes",id)?;
            let model=parent*node_matrix(node)?;
            if !model.cols.iter().flatten().all(|x|x.is_finite()){return Err(GlbError::Invalid);}
            if let Some(m)=node.get("mesh"){instances.push((number(m)?,model));}
            if let Some(children)=node.get("children"){
                let children=children.as_array().ok_or(GlbError::Invalid)?;
                if add(stack.len(),children.len())?>MAX_PARTS{return Err(GlbError::Limit);}
                for child in children.iter().rev(){stack.push((number(child)?,model));}
            }
        }
    }else{
        // Geometry-only documents used by earlier OE versions lack scenes.
        if meshes.len()>MAX_PARTS{return Err(GlbError::Limit);}
        for i in 0..meshes.len(){instances.push((i,Mat4::IDENTITY));}
    }
    let mut parts=Vec::new();let mut nv=0usize;let mut ni=0usize;
    let mut shared_material:Option<Option<usize>>=None;let mut mixed=false;let mut has_uv=true;
    let mut descriptors=Vec::new();
    for (mesh,model) in instances{
        let primitives=entry(&root,"meshes",mesh)?.get("primitives").and_then(Value::as_array).ok_or(GlbError::Invalid)?;
        if add(parts.len(),primitives.len())?>MAX_PARTS{return Err(GlbError::Limit);}
        for primitive in 0..primitives.len(){
            if load_material{
                let p=&primitives[primitive];
                let id=p.get("material").map(number).transpose()?;
                if shared_material.is_some_and(|m|m!=id){mixed=true;}
                shared_material=Some(id);
                has_uv&=p.get("attributes").and_then(|a|a.get("TEXCOORD_0")).is_some();
            }
            let mut remaining=limits;remaining.max_vertices=limits.max_vertices.saturating_sub(nv);
            remaining.max_indices=limits.max_indices.saturating_sub(ni);
            let part=decode_primitive(&root,bin,mesh,primitive,remaining,budget)?;
            let vstart=nv;let istart=ni;
            nv=add(nv,part.vertices.len())?;ni=add(ni,part.indices.len())?;
            if load_material{
                let p=&primitives[primitive];
                let id=p.get("material").map(number).transpose()?;
                let uv=p.get("attributes").and_then(|a|a.get("TEXCOORD_0")).is_some();
                descriptors.push((vstart..nv,istart..ni,id,uv));
            }
            parts.push((part,model));
        }
    }
    if nv==0||ni==0||u32::try_from(nv).is_err(){return Err(GlbError::Invalid);}
    // Avoid a second geometry allocation for the common single-part case.
    if parts.len()==1{
        let (mut p,m)=parts.pop().unwrap();
        for v in &mut p.vertices{v.position=m.transform_point(v.position).ok_or(GlbError::Invalid)?;v.normal=m.transform_normal(v.normal);v.tangent=m.transform_tangent(v.tangent,v.normal);}
        if load_material{attach_material(&mut p,&root,bin,shared_material.flatten(),mixed,has_uv,budget);}
        return Ok(p);
    }
    let reservation=budget.reserve(add(mul(nv,std::mem::size_of::<Vertex>())?,mul(ni,4)?)?).map_err(GlbError::Budget)?;
    let mut vertices=Vec::new();let mut indices=Vec::new();
    vertices.try_reserve_exact(nv).map_err(|_|GlbError::Allocation)?;
    indices.try_reserve_exact(ni).map_err(|_|GlbError::Allocation)?;
    for (p,m) in parts{
        let offset=vertices.len() as u32;
        for mut v in p.vertices{v.position=m.transform_point(v.position).ok_or(GlbError::Invalid)?;v.normal=m.transform_normal(v.normal);v.tangent=m.transform_tangent(v.tangent,v.normal);vertices.push(v);}
        for i in p.indices{indices.push(offset.checked_add(i).ok_or(GlbError::Overflow)?);}
    }
    let mut mesh=ImportedMesh{vertices,indices,_reservation:reservation,material:None,material_warning:None,groups:None,rig:None,rig_warning:None};
    if load_material{
        if mixed{
            let bytes=mul(descriptors.len(),std::mem::size_of::<MaterialPart>()+std::mem::size_of::<ImportedMaterial>())?;
            let reservation=budget.reserve(bytes).map_err(GlbError::Budget)?;
            let mut parts=Vec::new();let mut materials=Vec::new();
            parts.try_reserve_exact(descriptors.len()).map_err(|_|GlbError::Allocation)?;
            materials.try_reserve_exact(descriptors.len()).map_err(|_|GlbError::Allocation)?;
            let mut slots=std::collections::HashMap::new();
            for (vertices,indices,id,uv) in descriptors{
                let key=(id,uv);
                let material=if let Some(&slot)=slots.get(&key){slot}else{
                    let m=match read_scene_material(&root,bin,id,uv,budget){
                        Ok((m,partial))=>{if partial{mesh.material_warning=Some("Additional GLB material channels not imported");}m},
                        Err(_)=>{
                            mesh.material_warning=Some("Some embedded GLB materials unavailable");
                            ImportedMaterial{color:[220,200,165,255],metallic:0,roughness:255,alpha:oe_core::assets::AlphaMode::Opaque,image:None,normal_image:None,metallic_roughness_image:None,occlusion_image:None,emissive_image:None,detail:Default::default()}
                        }
                    };
                    let slot=materials.len();materials.push(m);slots.insert(key,slot);slot
                };
                parts.push(MaterialPart{vertices,indices,material});
            }
            mesh.groups=Some(MaterialGroups{parts,materials,_reservation:reservation});
        }else{attach_material(&mut mesh,&root,bin,shared_material.flatten(),false,has_uv,budget);}
    }
    Ok(mesh)
}
fn attach_material(mesh:&mut ImportedMesh,root:&Value,bin:&[u8],id:Option<usize>,mixed:bool,uv:bool,budget:&Budget){
    if mixed{mesh.material_warning=Some("Multiple GLB materials: geometry only");return;}
    match read_scene_material(root,bin,id,uv,budget){
        Ok((material,partial))=>{
            mesh.material=Some(material);
            if partial{mesh.material_warning=Some("Additional GLB material channels not imported");}
        }
        Err(_)=>mesh.material_warning=Some("Embedded GLB material unavailable: geometry only"),
    }
}
fn read_scene_material(root:&Value,bin:&[u8],id:Option<usize>,uv:bool,budget:&Budget)->Result<(ImportedMaterial,bool),GlbError>{
    use oe_core::assets::AlphaMode;
    let mut out=ImportedMaterial{color:[255;4],metallic:255,roughness:255,alpha:AlphaMode::Opaque,image:None,normal_image:None,metallic_roughness_image:None,occlusion_image:None,emissive_image:None,detail:Default::default()};
    let Some(id)=id else{return Ok((out,false));};
    let m=entry(root,"materials",id)?;
    let mut partial=m.get("extensions").is_some();
    out.alpha=match m.get("alphaMode").and_then(Value::as_str).unwrap_or("OPAQUE"){
        "OPAQUE"=>AlphaMode::Opaque,"MASK"=>AlphaMode::Mask,"BLEND"=>AlphaMode::Blend,_=>return Err(GlbError::Unsupported),
    };
    if let Some(v)=m.get("alphaCutoff"){out.detail.alpha_cutoff=unit(v)? as f32;}
    if let Some(f)=m.get("emissiveFactor"){
        let a=f.as_array().filter(|a|a.len()==3).ok_or(GlbError::Invalid)?;
        for (i,v) in a.iter().enumerate(){out.detail.emissive_factor[i]=unit(v)? as f32;}
    }
    if let Some(info)=m.get("occlusionTexture"){
        if let Some(v)=info.get("strength"){out.detail.occlusion_strength=unit(v)? as f32;}
        match embedded_image(root,bin,info,uv,budget){Ok((image,sampler))=>{out.occlusion_image=Some(image);partial|=sampler;},Err(_)=>partial=true}
    }
    if let Some(info)=m.get("emissiveTexture"){
        match embedded_image(root,bin,info,uv,budget){Ok((image,sampler))=>{out.emissive_image=Some(image);partial|=sampler;},Err(_)=>{partial=true;out.detail.emissive_factor=[0.;3];}}
    }
    if let Some(info)=m.get("normalTexture"){
        if let Some(v)=info.get("scale"){out.detail.normal_scale=v.as_f64().map(|x|x as f32).filter(|x|x.is_finite()).ok_or(GlbError::Invalid)?;}
        match embedded_image(root,bin,info,uv,budget){Ok((image,sampler))=>{out.normal_image=Some(image);partial|=sampler;},Err(_)=>partial=true}
    }
    let Some(p)=m.get("pbrMetallicRoughness")else{return Ok((out,partial));};
    if !p.is_object(){return Err(GlbError::Invalid);}
    fn unit(v:&Value)->Result<f64,GlbError>{v.as_f64().filter(|x|(0.0..=1.0).contains(x)).ok_or(GlbError::Invalid)}
    if let Some(f)=p.get("baseColorFactor"){
        let a=f.as_array().filter(|a|a.len()==4).ok_or(GlbError::Invalid)?;
        for (i,v) in a.iter().enumerate(){
            let x=unit(v)?;
            let value=if i==3{x}else if x<=0.0031308{x*12.92}else{1.055*x.powf(1./2.4)-0.055};
            out.color[i]=(value*255.).round() as u8;
        }
    }
    if let Some(v)=p.get("metallicFactor"){out.metallic=(unit(v)?*255.).round() as u8;}
    if let Some(v)=p.get("roughnessFactor"){out.roughness=(unit(v)?*255.).round() as u8;}
    partial|=p.get("extensions").is_some();
    if let Some(info)=p.get("metallicRoughnessTexture"){
        match embedded_image(root,bin,info,uv,budget){Ok((image,sampler))=>{out.metallic_roughness_image=Some(image);partial|=sampler;},Err(_)=>partial=true}
    }
    if let Some(info)=p.get("baseColorTexture"){
        let (image,sampler)=embedded_image(root,bin,info,uv,budget)?;
        out.image=Some(image);partial|=sampler;
    }
    Ok((out,partial))
}
fn embedded_image(root:&Value,bin:&[u8],info:&Value,uv:bool,budget:&Budget)->Result<(crate::ImportedImage,bool),GlbError>{
        if !uv||optional(info,"texCoord",0)?!=0||info.get("extensions").is_some(){return Err(GlbError::Unsupported);}
        let tex=entry(root,"textures",field(info,"index")?)?;
        let sampler=tex.get("sampler").is_some();
        let img=entry(root,"images",field(tex,"source")?)?;
        if img.get("uri").is_some(){return Err(GlbError::Unsupported);}
        let view=entry(root,"bufferViews",field(img,"bufferView")?)?;
        if field(view,"buffer")?!=0||view.get("byteStride").is_some(){return Err(GlbError::Unsupported);}
        let start=optional(view,"byteOffset",0)?;let end=add(start,field(view,"byteLength")?)?;
        let data=bin.get(start..end).ok_or(GlbError::Invalid)?;
        let limits=crate::PngLimits{max_input_bytes:data.len(),max_dimension:16384,max_pixels:budget.available()/8,decoder_bytes:32*1024*1024};
        let decoded=match img.get("mimeType").and_then(Value::as_str){
            Some("image/png")=>crate::decode_png(data,limits,budget),
            Some("image/jpeg")=>crate::raster::decode(data,image::ImageFormat::Jpeg,limits,budget),
            _=>return Err(GlbError::Unsupported),
        }.map_err(|_|GlbError::Unsupported)?;
    Ok((decoded,sampler))
}
fn node_matrix(node:&Value)->Result<oe_core::math::Mat4,GlbError>{
    use oe_core::math::{Mat4,Quat,Transform};
    fn values<const N:usize>(v:&Value)->Result<[f32;N],GlbError>{
        let a=v.as_array().filter(|a|a.len()==N).ok_or(GlbError::Invalid)?;
        let mut out=[0.;N];
        for (dst,x) in out.iter_mut().zip(a){*dst=x.as_f64().ok_or(GlbError::Invalid)? as f32;if !dst.is_finite(){return Err(GlbError::Invalid);}}
        Ok(out)
    }
    if let Some(m)=node.get("matrix"){
        if ["translation","rotation","scale"].iter().any(|k|node.get(*k).is_some()){return Err(GlbError::Invalid);}
        let a=values::<16>(m)?;
        if [a[3],a[7],a[11],a[15]]!=[0.,0.,0.,1.]{return Err(GlbError::Invalid);}
        return Ok(Mat4{cols:std::array::from_fn(|i|std::array::from_fn(|j|a[4*i+j]))});
    }
    let t=node.get("translation").map(values::<3>).transpose()?.unwrap_or([0.;3]);
    let s=node.get("scale").map(values::<3>).transpose()?.unwrap_or([1.;3]);
    let r=node.get("rotation").map(values::<4>).transpose()?.unwrap_or([0.,0.,0.,1.]);
    Ok(Transform{translation:Vec3::new(t[0],t[1],t[2]),scale:Vec3::new(s[0],s[1],s[2]),
        rotation:Quat::from_xyzw(r[0],r[1],r[2],r[3]).ok_or(GlbError::Invalid)?}.matrix())
}
pub fn import_glb(assets:&mut Assets,id:MeshId,bytes:&[u8],mesh:usize,primitive:usize,
    limits:GlbLimits,budget:&Budget)->Result<(),GlbError>
{
    let imported=decode_glb(bytes,mesh,primitive,limits,budget)?;
    assets.add_mesh(id,imported.vertices(),imported.indices()).map_err(GlbError::Asset)
}


/// Caller-assigned IDs for one imported primitive and its base-color material.
/// texture must be Some when the selected material references a texture.
#[derive(Debug,Clone,Copy)]
pub struct PrimitiveIds {
    pub mesh:MeshId,
    pub material:oe_core::render::MaterialId,
    pub texture:Option<oe_core::assets::TextureId>,
}

#[derive(Debug)]
pub enum PrimitiveImportError {
    Geometry(GlbError),
    Png(crate::ImportError),
    Asset(AssetError),
}

struct BaseColor<'a> {color:[u8;4],png:Option<&'a [u8]>}

// Geometry was validated by decode_glb before this helper runs.
// The returned slice is borrowed from the original BIN, never from JSON.
fn base_color<'a>(root:&Value,bin:&'a [u8],mesh:usize,primitive:usize)
    ->Result<BaseColor<'a>,GlbError>
{
    let p=entry(entry(root,"meshes",mesh)?,"primitives",primitive)?;
    let mut out=BaseColor{color:[255;4],png:None};
    let Some(index)=p.get("material") else {return Ok(out);};
    let material=entry(root,"materials",number(index)?)?;
    no_extensions(material)?;
    if let Some(mode)=material.get("alphaMode"){
        if mode.as_str()!=Some("OPAQUE"){return Err(GlbError::Unsupported);}
    }
    let Some(pbr)=material.get("pbrMetallicRoughness") else {return Ok(out);};
    if !pbr.is_object(){return Err(GlbError::Invalid);}
    no_extensions(pbr)?;
    if let Some(factor)=pbr.get("baseColorFactor"){
        let f=factor.as_array().filter(|v|v.len()==4).ok_or(GlbError::Invalid)?;
        for (i,v) in f.iter().enumerate(){
            let x=v.as_f64().filter(|x|x.is_finite()&&(0.0..=1.0).contains(x))
                .ok_or(GlbError::Invalid)?;
            if i==3&&x!=1.0{return Err(GlbError::Unsupported);}
            out.color[i]=(x*255.0).round() as u8;
        }
    }
    let Some(info)=pbr.get("baseColorTexture") else {return Ok(out);};
    if !info.is_object(){return Err(GlbError::Invalid);}
    no_extensions(info)?;
    if optional(info,"texCoord",0)?!=0||p.get("attributes").and_then(|a|a.get("TEXCOORD_0")).is_none(){
        return Err(GlbError::Unsupported);
    }
    let texture=entry(root,"textures",field(info,"index")?)?;
    no_extensions(texture)?;
    // OE always uses clamp/nearest, not the glTF sampler state.
    let image=entry(root,"images",field(texture,"source")?)?;
    no_extensions(image)?;
    if image.get("uri").is_some()||image.get("mimeType").and_then(Value::as_str)!=Some("image/png"){
        return Err(GlbError::Unsupported);
    }
    let view=entry(root,"bufferViews",field(image,"bufferView")?)?;
    no_extensions(view)?;
    if field(view,"buffer")?!=0||view.get("byteStride").is_some(){return Err(GlbError::Unsupported);}
    let start=optional(view,"byteOffset",0)?;
    let len=field(view,"byteLength")?;
    let end=add(start,len)?;
    if len==0||end>bin.len(){return Err(GlbError::Invalid);}
    out.png=Some(&bin[start..end]);
    Ok(out)
}

/// Import a single primitive with a simplified opaque base-color material.
/// Geometry, texture and material are added as a group: on an ordinary error,
/// only entries inserted by this call are removed, never pre-existing entries.
/// This is not PBR: other material channels and sampler state are ignored;
/// baseColorFactor is quantized directly to OE's RGBA8 convention, without
/// linear/sRGB conversion. External images, JPEG, alpha blending and additional
/// texture coordinate sets are unsupported.
pub fn import_opaque_primitive(assets:&mut Assets,ids:PrimitiveIds,bytes:&[u8],
    mesh:usize,primitive:usize,gl:GlbLimits,pl:crate::PngLimits,budget:&Budget)
    ->Result<(),PrimitiveImportError>
{
    use oe_core::assets::Material;
    use PrimitiveImportError::{Geometry,Png,Asset};
    if assets.mesh(ids.mesh).is_some()||assets.material(ids.material).is_some(){
        return Err(Asset(AssetError::Duplicate));
    }
    let geometry=decode_glb(bytes,mesh,primitive,gl,budget).map_err(Geometry)?;
    let base={
        let (json,bin)=envelope(bytes,gl).map_err(Geometry)?;
        let _json=budget.reserve(gl.json_allowance).map_err(|e|Geometry(GlbError::Budget(e)))?;
        let root:Value=serde_json::from_slice(json).map_err(|e|Geometry(GlbError::Json(e)))?;
        let declared=field(entry(&root,"buffers",0).map_err(Geometry)?,"byteLength").map_err(Geometry)?;
        // decode_glb already checked declared length; avoid unchecked slicing.
        let bin=bin.get(..declared).ok_or(Geometry(GlbError::Invalid))?;
        base_color(&root,bin,mesh,primitive).map_err(Geometry)?
    };
    let texture=if let Some(png)=base.png{
        let id=ids.texture.ok_or(Geometry(GlbError::Invalid))?;
        if assets.texture(id).is_some(){return Err(Asset(AssetError::Duplicate));}
        let decoded=crate::decode_png(png,pl,budget).map_err(Png)?;
        if decoded.rgba().chunks_exact(4).any(|p|p[3]!=255){
            return Err(Geometry(GlbError::Unsupported));
        }
        Some((id,decoded))
    }else{None};
    assets.add_mesh(ids.mesh,geometry.vertices(),geometry.indices()).map_err(Asset)?;
    if let Some((id,image))=&texture{
        if let Err(e)=assets.add_texture(*id,image.width(),image.height(),image.rgba()){
            assets.remove_mesh(ids.mesh);
            return Err(Asset(e));
        }
    }
    let texture_id=texture.as_ref().map(|(id,_)|*id);
    if let Err(e)=assets.add_material(ids.material,Material{color:base.color,texture:texture_id}){
        if let Some(id)=texture_id{
            // No material referred to this newly inserted texture before the call.
            let removed=assets.remove_texture(id);
            debug_assert_eq!(removed,Ok(true));
        }
        assets.remove_mesh(ids.mesh);
        return Err(Asset(e));
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    fn fixture()->(Value,Vec<u8>){
        let mut bin=Vec::new();
        for v in [[-0.5f32,-0.5,0.,0.,1.],[0.5,-0.5,0.,1.,1.],[0.,0.5,0.,0.5,0.]]{
            for x in v{bin.extend_from_slice(&x.to_le_bytes());}
        }
        for i in [0u16,1,2]{bin.extend_from_slice(&i.to_le_bytes());}
        let j=json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":66}],
            "bufferViews":[{"buffer":0,"byteLength":60,"byteStride":20},
                {"buffer":0,"byteOffset":60,"byteLength":6}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                "min":[-0.5,-0.5,0],"max":[0.5,0.5,0]},
                {"bufferView":0,"byteOffset":12,"componentType":5126,"count":3,"type":"VEC2"},
                {"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2}]}]});
        (j,bin)
    }
    fn pack(j:&Value,bin:&[u8])->Vec<u8>{
        let mut json=serde_json::to_vec(j).unwrap();
        while json.len()%4!=0{json.push(b' ');}
        let mut bin=bin.to_vec();while bin.len()%4!=0{bin.push(0);}
        let total=12+8+json.len()+8+bin.len();
        let mut out=b"glTF".to_vec();
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");out.extend_from_slice(&bin);
        out
    }
    fn limits()->GlbLimits{GlbLimits{json_allowance:1024*1024,..GlbLimits::default()}}
    fn budget()->Budget{Budget::new(2*1024*1024)}
    #[test]
    fn glb_normals_preserved_and_transformed(){
        let (mut j,mut bin)=fixture();let b=budget();
        while bin.len()%4!=0{bin.push(0);}
        let start=bin.len();
        for _ in 0..3{for x in [0.0f32,0.,1.]{bin.extend_from_slice(&x.to_le_bytes());}}
        j["bufferViews"].as_array_mut().unwrap().push(json!({"buffer":0,"byteOffset":start,"byteLength":36}));
        j["accessors"].as_array_mut().unwrap().push(json!({"bufferView":2,"componentType":5126,"type":"VEC3","count":3}));
        j["meshes"][0]["primitives"][0]["attributes"]["NORMAL"]=json!(3);
        let start=bin.len();
        for _ in 0..3{for x in [1.0f32,0.,0.,-1.]{bin.extend_from_slice(&x.to_le_bytes());}}
        j["bufferViews"].as_array_mut().unwrap().push(json!({"buffer":0,"byteOffset":start,"byteLength":48}));
        j["accessors"].as_array_mut().unwrap().push(json!({"bufferView":3,"componentType":5126,"type":"VEC4","count":3}));
        j["meshes"][0]["primitives"][0]["attributes"]["TANGENT"]=json!(4);
        j["buffers"][0]["byteLength"]=json!(bin.len());
        let bytes=pack(&j,&bin);
        let mesh=decode_glb(&bytes,0,0,limits(),&b).unwrap();
        assert_eq!(mesh.vertices()[0].normal,Vec3::new(0.,0.,1.));assert_eq!(mesh.vertices()[0].tangent,[1.,0.,0.,-1.]);drop(mesh);
        j["nodes"]=json!([{"mesh":0,"rotation":[0.7071067811865476,0,0,0.7071067811865476],"scale":[-2,3,4]}]);
        j["scenes"]=json!([{"nodes":[0]}]);
        let mesh=decode_glb_scene_geometry(&pack(&j,&bin),limits(),&b).unwrap();
        assert!((mesh.vertices()[0].normal-Vec3::new(0.,-1.,0.)).length()<1e-5);
        let t=mesh.vertices()[0].tangent;assert!((t[0]+1.).abs()<1e-5&&t[1].abs()<1e-5&&t[2].abs()<1e-5);assert_eq!(t[3],1.);
        drop(mesh);assert_eq!(b.used(),0);
    }
    #[test]
    fn glb_skinned_two_material_animation(){
        let (mut j,mut bin)=fixture();let b=budget();
        while bin.len()%4!=0{bin.push(0);}
        fn append(j:&mut Value,bin:&mut Vec<u8>,data:&[u8],component:u32,kind:&str,count:usize,normalized:bool)->usize{
            let views=j["bufferViews"].as_array_mut().unwrap();
            let v=views.len();views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":data.len()}));
            bin.extend_from_slice(data);while bin.len()%4!=0{bin.push(0);}
            let acc=j["accessors"].as_array_mut().unwrap();let a=acc.len();
            acc.push(json!({"bufferView":v,"componentType":component,"type":kind,"count":count,"normalized":normalized}));a
        }
        let joints=append(&mut j,&mut bin,&[0;12],5121,"VEC4",3,false);
        let weights=append(&mut j,&mut bin,&[255,0,0,0,255,0,0,0,255,0,0,0],5121,"VEC4",3,true);
        let float_bytes=|a:&[f32]|a.iter().flat_map(|x|x.to_le_bytes()).collect::<Vec<_>>();
        let inv=append(&mut j,&mut bin,&float_bytes(&[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,-1.,0.,0.,1.]),5126,"MAT4",1,false);
        let times=append(&mut j,&mut bin,&float_bytes(&[0.,1.]),5126,"SCALAR",2,false);
        let pos=append(&mut j,&mut bin,&float_bytes(&[1.,0.,0.,3.,0.,0.]),5126,"VEC3",2,false);
        let p=json!({"attributes":{"POSITION":0,"TEXCOORD_0":1,"JOINTS_0":joints,"WEIGHTS_0":weights},"indices":2,"material":0});
        let mut p2=p.clone();p2["material"]=json!(1);
        j["meshes"][0]["primitives"]=json!([p,p2]);
        j["materials"]=json!([{"pbrMetallicRoughness":{"baseColorFactor":[1,0,0,1]}},{"pbrMetallicRoughness":{"baseColorFactor":[0,1,0,1]}}]);
        j["nodes"]=json!([{"mesh":0,"skin":0},{"translation":[1,0,0]}]);
        j["skins"]=json!([{"joints":[1],"inverseBindMatrices":inv}]);
        j["scenes"]=json!([{"nodes":[0,1]}]);j["scene"]=json!(0);
        j["animations"]=json!([{"name":"Walk","samplers":[{"input":times,"output":pos,"interpolation":"LINEAR"}],"channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}]}]);
        j["buffers"][0]["byteLength"]=json!(bin.len());
        let mesh=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        assert!(mesh.rig_warning().is_none());
        let r=mesh.rig().unwrap();assert_eq!(r.joint_count(),1);assert_eq!(r.clips()[0].name,"Walk");
        assert_eq!(r.vertex_count(),6);assert_eq!(mesh.material_groups().unwrap().materials.len(),2);
        let rest=r.sample(None,0.,&b).unwrap();let posed=r.sample(Some(0),0.5,&b).unwrap();
        assert_eq!(rest.vertices[0].position,Vec3::new(-0.5,-0.5,0.));
        assert_eq!(posed.vertices[0].position,Vec3::new(0.5,-0.5,0.));
        assert_eq!(posed.vertices[3].position,posed.vertices[0].position);
        drop(rest);drop(posed);drop(mesh);assert_eq!(b.used(),0);
        // A rotated parent and animated joint are common in Blender
        // exports. Stored geometry must equal the sampled first frame,
        // not the raw mesh transformed through the armature root alone.
        j["nodes"]=json!([{"mesh":0,"skin":0},{"translation":[1,0,0]},
            {"rotation":[0.7071067811865476,0,0,0.7071067811865476],"children":[0,1]}]);
        j["scenes"]=json!([{"nodes":[2]}]);
        let rotated=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        let rig=rotated.rig().unwrap();
        let initial=rig.sample(Some(0),0.,&b).unwrap();
        let raw=decode_glb_scene_geometry(&pack(&j,&bin),limits(),&b).unwrap();
        for (v,p) in rotated.vertices().iter().zip(&initial.vertices){
            assert_eq!(v.position,p.position);
        }
        // A rotation on the mesh parent alone can produce the same
        // first pose in this fixture; change the joint rest translation
        // and first clip sample separately to test the initialization.
        drop(raw);drop(initial);drop(rotated);assert_eq!(b.used(),0);
        j["nodes"][1]["translation"]=json!([5,0,0]);
        let animated=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        let rig=animated.rig().unwrap();
        let initial=rig.sample(Some(0),0.,&b).unwrap();
        let rest=rig.sample(None,0.,&b).unwrap();
        assert_eq!(animated.vertices()[0].position,initial.vertices[0].position);
        assert!((rest.vertices[0].position.x-initial.vertices[0].position.x-4.).abs()<1e-5);
        drop(initial);drop(rest);drop(animated);assert_eq!(b.used(),0);
        j["animations"][0]["samplers"][0]["interpolation"]=json!("CUBICSPLINE");
        let fallback=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        assert!(fallback.rig().is_none()&&fallback.rig_warning().is_some());
    }
    #[test]
    fn complete_static_scene_with_transformed_meshes(){
        let (mut j,bin)=fixture();let b=budget();
        let part=j["meshes"][0]["primitives"][0].clone();
        j["meshes"][0]["primitives"]=json!([part.clone(),part.clone()]);
        j["meshes"].as_array_mut().unwrap().push(json!({"primitives":[part]}));
        j["nodes"]=json!([{"translation":[2,0,0],"children":[1,2]},{"mesh":0},{"mesh":1,"translation":[0,3,0]}]);
        j["scenes"]=json!([{"nodes":[0]}]);j["scene"]=json!(0);
        let m=decode_glb_scene_geometry(&pack(&j,&bin),limits(),&b).unwrap();
        assert_eq!(m.indices(),&[0,1,2,3,4,5,6,7,8]);
        assert_eq!(m.vertices()[0].position,Vec3::new(1.5,-0.5,0.));
        assert_eq!(m.vertices()[6].position,Vec3::new(1.5,2.5,0.));
        drop(m);assert_eq!(b.used(),0);
        assert!(decode_glb_scene_geometry(&pack(&j,&bin),GlbLimits{max_indices:8,..limits()},&b).is_err());
        j["nodes"][1]["children"]=json!([0]);
        assert!(decode_glb_scene_geometry(&pack(&j,&bin),limits(),&b).is_err());assert_eq!(b.used(),0);
    }
    #[test]
    fn interleaved_geometry_and_budget(){
        let (j,bin)=fixture();let b=budget();
        let mesh=decode_glb(&pack(&j,&bin),0,0,limits(),&b).unwrap();
        assert_eq!(mesh.indices(),&[0,1,2]);
        assert_eq!(mesh.vertices()[2].position,Vec3::new(0.,0.5,0.));
        assert_eq!(mesh.vertices()[2].uv,Vec2::new(0.5,0.));
        assert_eq!(b.used(),3*std::mem::size_of::<Vertex>()+12);
        drop(mesh);assert_eq!(b.used(),0);
    }
    #[test]
    fn nonindexed_and_optional_uv(){
        let (mut j,bin)=fixture();let b=budget();
        let p=j["meshes"][0]["primitives"][0].as_object_mut().unwrap();
        p.remove("indices");p.get_mut("attributes").unwrap().as_object_mut().unwrap().remove("TEXCOORD_0");
        let m=decode_glb(&pack(&j,&bin),0,0,limits(),&b).unwrap();
        assert_eq!(m.indices(),&[0,1,2]);
        assert!(m.vertices().iter().all(|v|v.uv==Vec2::new(0.,0.)));
    }
    #[test]
    fn unsigned_index_formats(){
        let (j,bin)=fixture();let b=budget();
        for (component,data) in [(5121,vec![0,1,2]),(5125,vec![0,0,0,0,1,0,0,0,2,0,0,0])]{
            let mut j=j.clone();let mut bin=bin[..60].to_vec();
            j["accessors"][2]["componentType"]=json!(component);
            j["bufferViews"][1]["byteLength"]=json!(data.len());
            bin.extend_from_slice(&data);j["buffers"][0]["byteLength"]=json!(bin.len());
            assert_eq!(decode_glb(&pack(&j,&bin),0,0,limits(),&b).unwrap().indices(),&[0,1,2]);
        }
        assert_eq!(b.used(),0);
    }
    #[test]
    fn rejects_bad_framing_indices_floats_and_ranges(){
        let (j,bin)=fixture();let b=budget();let bytes=pack(&j,&bin);
        for n in 0..bytes.len(){assert!(decode_glb(&bytes[..n],0,0,limits(),&b).is_err());}
        let mut bad=bin.clone();bad[64]=3;
        assert!(decode_glb(&pack(&j,&bad),0,0,limits(),&b).is_err());
        let mut bad=bin.clone();bad[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_glb(&pack(&j,&bad),0,0,limits(),&b).is_err());
        let mut j=j;j["accessors"][0]["count"]=json!(4);
        assert!(decode_glb(&pack(&j,&bin),0,0,limits(),&b).is_err());
        assert_eq!(b.used(),0);
    }
    #[test]
    fn limits_and_unsupported_modes(){
        let (j,bin)=fixture();let b=budget();let bytes=pack(&j,&bin);
        for l in [GlbLimits{max_json_bytes:1,..limits()},GlbLimits{max_vertices:2,..limits()},
            GlbLimits{max_indices:2,..limits()},GlbLimits{max_input_bytes:1,..limits()}]{
            assert!(matches!(decode_glb(&bytes,0,0,l,&b),Err(GlbError::Limit)));
        }
        let small=Budget::new(limits().json_allowance);
        assert!(matches!(decode_glb(&bytes,0,0,limits(),&small),Err(GlbError::Budget(_))));
        assert_eq!(small.used(),0);
        let mut bad=j.clone();bad["meshes"][0]["primitives"][0]["mode"]=json!(5);
        assert!(matches!(decode_glb(&pack(&bad,&bin),0,0,limits(),&b),Err(GlbError::Unsupported)));
        let mut bad=j.clone();bad["accessors"][0]["sparse"]=json!({});
        assert!(matches!(decode_glb(&pack(&bad,&bin),0,0,limits(),&b),Err(GlbError::Unsupported)));
        assert_eq!(b.used(),0);
    }
    #[test]
    fn imported_glb_and_png_render_together(){
        use oe_core::{assets::{Material,TextureId},camera::Camera,ecs::World,
            math::{Quat,Transform},render::{Draw,MaterialId},software::Frame};
        let (j,bin)=fixture();
        let b=budget();
        let mut assets=Assets::new(b.clone(),3);
        import_glb(&mut assets,MeshId(1),&pack(&j,&bin),0,0,limits(),&b).unwrap();
        let mut png_bytes=Vec::new();
        let color=[20u8,180,90,255];
        {
            let mut enc=png::Encoder::new(&mut png_bytes,1,1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&color).unwrap();
        }
        crate::import_png(&mut assets,TextureId(1),&png_bytes,
            crate::PngLimits{decoder_bytes:1024*1024,..crate::PngLimits::default()},&b).unwrap();
        assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
        let mut world=World::new(1);
        let e=world.spawn().unwrap();
        let draw=Draw{entity:e,mesh:MeshId(1),material:MaterialId(1),
            model:Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix()};
        let cam=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,2.,2.,0.1,10.).unwrap();
        let mut frame=Frame::new(64,64,&b).unwrap();
        let clear=[18,24,36,255];
        frame.clear(clear);
        frame.draw(&assets,&[draw],cam.view_projection(),4).unwrap();
        assert!(frame.rgba().chunks_exact(4).filter(|p|*p==color).count()>100);
        assert_eq!(&frame.rgba()[..4],&clear);
        drop(frame);drop(assets);assert_eq!(b.used(),0);
    }
    fn embedded_fixture(alpha:u8)->(Value,Vec<u8>){
        let (mut j,mut bin)=fixture();
        while bin.len()%4!=0{bin.push(0);}
        let start=bin.len();
        let mut png=Vec::new();
        {
            let mut enc=png::Encoder::new(&mut png,1,1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&[20,180,90,alpha]).unwrap();
        }
        j["bufferViews"].as_array_mut().unwrap().push(json!({"buffer":0,"byteOffset":start,"byteLength":png.len()}));
        bin.extend_from_slice(&png);
        j["buffers"][0]["byteLength"]=json!(bin.len());
        j["images"]=json!([{"bufferView":2,"mimeType":"image/png"}]);
        j["textures"]=json!([{"source":0}]);
        j["materials"]=json!([{"pbrMetallicRoughness":{"baseColorFactor":[0.5,1.0,0.25,1.0],"baseColorTexture":{"index":0}}}]);
        j["meshes"][0]["primitives"][0]["material"]=json!(0);
        (j,bin)
    }
    fn ids()->PrimitiveIds{
        PrimitiveIds{mesh:MeshId(1),material:oe_core::render::MaterialId(1),
            texture:Some(oe_core::assets::TextureId(1))}
    }
    fn png_limits()->crate::PngLimits{crate::PngLimits{decoder_bytes:1024*1024,..crate::PngLimits::default()}}
    #[test]
    fn scene_asset_common_material_and_mixed_warning(){
        let (mut j,bin)=embedded_fixture(200);let b=Budget::new(64*1024*1024);
        j["materials"][0]["alphaMode"]=json!("BLEND");
        j["materials"][0]["pbrMetallicRoughness"]["metallicFactor"]=json!(0.2);
        j["materials"][0]["pbrMetallicRoughness"]["roughnessFactor"]=json!(0.4);
        let mesh=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        let m=mesh.material().unwrap();
        assert_eq!(m.color,[188,255,137,255]);assert_eq!((m.metallic,m.roughness),(51,102));
        assert_eq!(m.alpha,oe_core::assets::AlphaMode::Blend);
        assert_eq!(m.image.as_ref().unwrap().rgba(),&[20,180,90,200]);
        assert!(mesh.material_warning().is_none());drop(mesh);assert_eq!(b.used(),0);
        let mut part=j["meshes"][0]["primitives"][0].clone();part.as_object_mut().unwrap().remove("material");
        j["meshes"][0]["primitives"].as_array_mut().unwrap().push(part);
        let mesh=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        assert_eq!(mesh.indices().len(),6);assert!(mesh.material().is_none());
        let groups=mesh.material_groups().unwrap();assert_eq!(groups.parts.len(),2);assert_eq!(groups.materials.len(),2);
        assert_eq!(groups.parts[0].indices,0..3);assert_eq!(groups.parts[1].indices,3..6);
        drop(mesh);assert_eq!(b.used(),0);
    }
    #[test]
    fn glb_material_detail_channels_preserved(){
        let (mut j,bin)=embedded_fixture(200);let b=Budget::new(64*1024*1024);
        j["materials"][0]["normalTexture"]=json!({"index":0,"scale":0.4});
        j["materials"][0]["occlusionTexture"]=json!({"index":0,"strength":0.7});
        j["materials"][0]["emissiveTexture"]=json!({"index":0});
        j["materials"][0]["emissiveFactor"]=json!([0.2,0.5,1.0]);
        j["materials"][0]["alphaMode"]=json!("MASK");
        j["materials"][0]["alphaCutoff"]=json!(0.8);
        j["materials"][0]["pbrMetallicRoughness"]["metallicRoughnessTexture"]=json!({"index":0});
        let mesh=decode_glb_asset(&pack(&j,&bin),limits(),&b).unwrap();
        let m=mesh.material().unwrap();
        for image in [&m.image,&m.normal_image,&m.metallic_roughness_image,&m.occlusion_image,&m.emissive_image]{
            assert_eq!(image.as_ref().unwrap().rgba(),&[20,180,90,200]);
        }
        assert_eq!(m.detail.normal_scale,0.4);
        assert_eq!(m.detail.occlusion_strength,0.7);
        assert_eq!(m.detail.emissive_factor,[0.2,0.5,1.0]);
        assert_eq!(m.detail.alpha_cutoff,0.8);
        assert!(mesh.material_warning().is_none());drop(mesh);assert_eq!(b.used(),0);
    }
    #[test]
    fn embedded_base_color_and_texture(){
        let (j,bin)=embedded_fixture(255);let b=budget();
        let mut assets=Assets::new(b.clone(),3);
        import_opaque_primitive(&mut assets,ids(),&pack(&j,&bin),0,0,limits(),png_limits(),&b).unwrap();
        assert_eq!(assets.len(),3);
        assert_eq!(assets.mesh(ids().mesh).unwrap().indices(),&[0,1,2]);
        let mat=assets.material(ids().material).unwrap();
        assert_eq!(mat.color,[128,255,64,255]);assert_eq!(mat.texture,ids().texture);
        assert_eq!(assets.texture(ids().texture.unwrap()).unwrap().rgba(),&[20,180,90,255]);
        assert_eq!(b.used(),3*std::mem::size_of::<Vertex>()+12+4);
        drop(assets);assert_eq!(b.used(),0);
    }
    #[test]
    fn default_material_and_flat_factor(){
        let (mut j,bin)=fixture();let b=budget();
        let mut assets=Assets::new(b.clone(),2);
        let mut keys=ids();keys.texture=None;
        import_opaque_primitive(&mut assets,keys,&pack(&j,&bin),0,0,limits(),png_limits(),&b).unwrap();
        assert_eq!(assets.material(keys.material).unwrap().color,[255;4]);
        assert_eq!(assets.material(keys.material).unwrap().texture,None);
        drop(assets);
        let mut assets=Assets::new(b.clone(),2);
        j["materials"]=json!([{"pbrMetallicRoughness":{"baseColorFactor":[0.0,0.5,1.0,1.0]}}]);
        j["meshes"][0]["primitives"][0]["material"]=json!(0);
        import_opaque_primitive(&mut assets,keys,&pack(&j,&bin),0,0,limits(),png_limits(),&b).unwrap();
        assert_eq!(assets.material(keys.material).unwrap().color,[0,128,255,255]);
        drop(assets);assert_eq!(b.used(),0);
    }
    #[test]
    fn grouped_import_rolls_back_capacity_and_preserves_existing(){
        let (j,bin)=embedded_fixture(255);let bytes=pack(&j,&bin);let b=budget();
        for cap in [1,2]{
            let mut assets=Assets::new(b.clone(),cap);
            assert!(matches!(import_opaque_primitive(&mut assets,ids(),&bytes,0,0,limits(),png_limits(),&b),
                Err(PrimitiveImportError::Asset(AssetError::Capacity))));
            assert!(assets.is_empty());assert_eq!(b.used(),0);
        }
        let mut assets=Assets::new(b.clone(),4);
        assets.add_texture(ids().texture.unwrap(),1,1,&[1,2,3,255]).unwrap();
        assert!(matches!(import_opaque_primitive(&mut assets,ids(),&bytes,0,0,limits(),png_limits(),&b),
            Err(PrimitiveImportError::Asset(AssetError::Duplicate))));
        assert_eq!(assets.len(),1);assert_eq!(b.used(),4);
        assert_eq!(assets.texture(ids().texture.unwrap()).unwrap().rgba(),&[1,2,3,255]);
    }
    #[test]
    fn grouped_import_rolls_back_asset_budget_failure(){
        let (j,bin)=embedded_fixture(255);let b=budget();
        // Enough for the mesh but not the embedded texture.
        let store_budget=Budget::new(3*std::mem::size_of::<Vertex>()+12);
        let mut assets=Assets::new(store_budget.clone(),3);
        assert!(matches!(import_opaque_primitive(&mut assets,ids(),&pack(&j,&bin),0,0,limits(),png_limits(),&b),
            Err(PrimitiveImportError::Asset(AssetError::Budget))));
        assert!(assets.is_empty());assert_eq!(store_budget.used(),0);assert_eq!(b.used(),0);
    }
    #[test]
    fn unsupported_materials_and_bad_image_leave_store_empty(){
        let b=budget();let mut assets=Assets::new(b.clone(),3);
        let (j,bin)=embedded_fixture(128);
        assert!(matches!(import_opaque_primitive(&mut assets,ids(),&pack(&j,&bin),0,0,limits(),png_limits(),&b),
            Err(PrimitiveImportError::Geometry(GlbError::Unsupported))));
        let (j,bin)=embedded_fixture(255);
        for bad in ["jpeg","uri","uv","blend","range"]{
            let mut j=j.clone();
            match bad{
                "jpeg"=>j["images"][0]["mimeType"]=json!("image/jpeg"),
                "uri"=>j["images"][0]["uri"]=json!("external.png"),
                "uv"=>j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"]=json!(1),
                "blend"=>j["materials"][0]["alphaMode"]=json!("BLEND"),
                _=>j["bufferViews"][2]["byteLength"]=json!(bin.len()+1),
            }
            assert!(import_opaque_primitive(&mut assets,ids(),&pack(&j,&bin),0,0,limits(),png_limits(),&b).is_err());
            assert!(assets.is_empty());assert_eq!(b.used(),0);
        }
        let mut damaged=bin.clone();damaged[68]^=1;
        assert!(matches!(import_opaque_primitive(&mut assets,ids(),&pack(&j,&damaged),0,0,limits(),png_limits(),&b),
            Err(PrimitiveImportError::Png(_))));
        assert!(assets.is_empty());assert_eq!(b.used(),0);
    }
    #[test]
    fn assets_insertion_and_duplicate(){
        let (j,bin)=fixture();let b=budget();let bytes=pack(&j,&bin);
        let mut assets=Assets::new(b.clone(),1);
        import_glb(&mut assets,MeshId(1),&bytes,0,0,limits(),&b).unwrap();
        assert_eq!(assets.mesh(MeshId(1)).unwrap().indices(),&[0,1,2]);
        let before=b.used();
        assert!(matches!(import_glb(&mut assets,MeshId(1),&bytes,0,0,limits(),&b),
            Err(GlbError::Asset(AssetError::Duplicate))));
        assert_eq!(b.used(),before);
        drop(assets);assert_eq!(b.used(),0);
    }
}
