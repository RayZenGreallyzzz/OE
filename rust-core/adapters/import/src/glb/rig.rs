//! GLB node/skin/animation adapter. Static import remains usable if a
//! feature outside this subset (morph, cubic spline, extra weights) occurs.
use super::*;
use oe_core::{math::{Mat4,Quat,Transform},skeletal::{self,Rig,Node,Joint,SkinVertex,Clip,Track,Path,Mode}};
fn arr<'a>(v:&'a Value,key:&str)->Result<&'a Vec<Value>,GlbError>{v.get(key).and_then(Value::as_array).ok_or(GlbError::Invalid)}
fn values<const N:usize>(v:&Value)->Result<[f32;N],GlbError>{
    let a=v.as_array().filter(|a|a.len()==N).ok_or(GlbError::Invalid)?;
    let mut out=[0.;N];for (dst,x) in out.iter_mut().zip(a){*dst=x.as_f64().ok_or(GlbError::Invalid)? as f32;if !dst.is_finite(){return Err(GlbError::Invalid);}}
    Ok(out)
}
fn local(v:&Value,parent:Option<usize>)->Result<Node,GlbError>{
    if v.get("matrix").is_some(){return Ok(Node{parent,rest:Transform::default(),matrix:Some(node_matrix(v)?)});}
    let t=v.get("translation").map(values::<3>).transpose()?.unwrap_or([0.;3]);
    let r=v.get("rotation").map(values::<4>).transpose()?.unwrap_or([0.,0.,0.,1.]);
    let s=v.get("scale").map(values::<3>).transpose()?.unwrap_or([1.;3]);
    Ok(Node{parent,rest:Transform{translation:Vec3::new(t[0],t[1],t[2]),rotation:Quat::from_xyzw(r[0],r[1],r[2],r[3]).ok_or(GlbError::Invalid)?,scale:Vec3::new(s[0],s[1],s[2])},matrix:None})
}
fn index(map:&[usize],n:usize)->Result<usize,GlbError>{map.get(n).copied().filter(|x|*x!=usize::MAX).ok_or(GlbError::Invalid)}
fn access<'a>(root:&Value,bin:&'a[u8],id:usize,kind:&str,vertex:bool)->Result<Access<'a>,GlbError>{accessor_extended(root,bin,id,kind,vertex,true)}
fn normal(root:&Value,id:usize)->Result<bool,GlbError>{
    match entry(root,"accessors",id)?.get("normalized"){Some(v)=>v.as_bool().ok_or(GlbError::Invalid),None=>Ok(false)}
}
pub(super) fn decode(bytes:&[u8],limits:GlbLimits,budget:&Budget,expected:usize)->Result<Option<Rig>,GlbError>{
    let (json,bin)=envelope(bytes,limits)?;
    let _json=budget.reserve(limits.json_allowance).map_err(GlbError::Budget)?;
    let root:Value=serde_json::from_slice(json).map_err(GlbError::Json)?;
    let animations=root.get("animations").and_then(Value::as_array);
    let skins=root.get("skins").and_then(Value::as_array);
    if animations.map_or(true,Vec::is_empty)&&skins.map_or(true,Vec::is_empty){return Ok(None);}
    let bin=validate_document(&root,bin)?;
    let raw=arr(&root,"nodes")?;let n=raw.len();
    if n==0||n>skeletal::MAX_NODES||expected>skeletal::MAX_VERTICES{return Err(GlbError::Limit);}
    let mut parents=vec![None;n];
    for (i,v) in raw.iter().enumerate(){
        if let Some(c)=v.get("children"){for child in c.as_array().ok_or(GlbError::Invalid)?{
            let j=number(child)?;let p=parents.get_mut(j).ok_or(GlbError::Invalid)?;
            if p.replace(i).is_some(){return Err(GlbError::Invalid);}
        }}
    }
    let mut nodes=Vec::new();let mut map=vec![usize::MAX;n];let mut stack=Vec::new();
    for i in (0..n).rev(){if parents[i].is_none(){stack.push(i);}}
    while let Some(i)=stack.pop(){
        if map[i]!=usize::MAX{return Err(GlbError::Invalid);}
        map[i]=nodes.len();nodes.push(local(&raw[i],parents[i].map(|p|map[p]))?);
        if let Some(c)=raw[i].get("children"){for child in c.as_array().unwrap().iter().rev(){stack.push(number(child)?);}}
    }
    if nodes.len()!=n{return Err(GlbError::Invalid);}
    let mut joints=Vec::new();let mut ranges=Vec::new();
    if let Some(skins)=skins{if skins.len()>skeletal::MAX_NODES{return Err(GlbError::Limit);}
        for skin in skins{
            let list=arr(skin,"joints")?;
            if list.is_empty()||add(joints.len(),list.len())?>skeletal::MAX_NODES{return Err(GlbError::Limit);}
            let inv=skin.get("inverseBindMatrices").map(|a|access(&root,bin,number(a)?,"MAT4",false)).transpose()?;
            if inv.as_ref().is_some_and(|a|a.count!=list.len()||a.component!=5126){return Err(GlbError::Invalid);}
            let start=joints.len();
            for (i,j) in list.iter().enumerate(){
                let inverse_bind=if let Some(a)=&inv{let x=floats::<16>(a.item(i))?;Mat4{cols:std::array::from_fn(|c|std::array::from_fn(|r|x[c*4+r]))}}else{Mat4::IDENTITY};
                joints.push(Joint{node:index(&map,number(j)?)?,inverse_bind});
            }
            ranges.push(start..joints.len());
        }
    }
    // Reproduce static decoder's default scene traversal and primitive order.
    let scene=arr(&root,"scenes")?.get(optional(&root,"scene",0)?).ok_or(GlbError::Invalid)?;
    let roots=arr(scene,"nodes")?;
    for id in roots.iter().rev(){stack.push(number(id)?);}
    let vertex_bytes=mul(expected,std::mem::size_of::<SkinVertex>())?;
    let temp=budget.reserve(vertex_bytes).map_err(GlbError::Budget)?;
    let mut vertices=Vec::new();vertices.try_reserve_exact(expected).map_err(|_|GlbError::Allocation)?;
    let mut seen=std::collections::HashSet::new();
    while let Some(id)=stack.pop(){
        if !seen.insert(id){return Err(GlbError::Invalid);}
        let node=raw.get(id).ok_or(GlbError::Invalid)?;
        if let Some(m)=node.get("mesh"){
            let mesh=number(m)?;let primitives=arr(entry(&root,"meshes",mesh)?,"primitives")?;
            let skin=node.get("skin").map(|s|ranges.get(number(s)?).ok_or(GlbError::Invalid)).transpose()?;
            for (pi,p) in primitives.iter().enumerate(){
                let geometry=decode_primitive(&root,bin,mesh,pi,limits,budget)?;
                let count=geometry.vertices.len();
                if add(vertices.len(),count)?>expected{return Err(GlbError::Invalid);}
                let attrs=p.get("attributes").ok_or(GlbError::Invalid)?;
                if attrs.get("JOINTS_1").is_some()||attrs.get("WEIGHTS_1").is_some(){return Err(GlbError::Unsupported);}
                if let Some(skin)=skin{
                    let ji=field(attrs,"JOINTS_0")?;let wi=field(attrs,"WEIGHTS_0")?;
                    let ja=access(&root,bin,ji,"VEC4",true)?;let wa=access(&root,bin,wi,"VEC4",true)?;
                    if ja.count!=count||wa.count!=count||!matches!(ja.component,5121|5123)||normal(&root,ji)?
                        ||!matches!(wa.component,5121|5123|5126)||normal(&root,wi)?!=(wa.component!=5126){return Err(GlbError::Unsupported);}
                    for (i,vertex) in geometry.vertices.iter().copied().enumerate(){
                        let mut js=[0usize;4];let mut ws=[0.;4];
                        let j=ja.item(i);let w=wa.item(i);
                        for k in 0..4{
                            let v=if ja.component==5121{j[k] as usize}else{u16::from_le_bytes(j[k*2..k*2+2].try_into().unwrap()) as usize};
                            if v>=skin.len(){return Err(GlbError::Invalid);}
                            js[k]=skin.start+v;
                            ws[k]=match wa.component{5121=>f32::from(w[k])/255.,5123=>f32::from(u16::from_le_bytes(w[k*2..k*2+2].try_into().unwrap()))/65535.,
                                _=>f32::from_le_bytes(w[k*4..k*4+4].try_into().unwrap())};
                        }
                        if ws.iter().sum::<f32>()<=0.{return Err(GlbError::Invalid);}
                        vertices.push(SkinVertex{vertex,node:map[id],joints:js,weights:ws});
                    }
                }else{for vertex in geometry.vertices.iter().copied(){vertices.push(SkinVertex{vertex,node:map[id],joints:[0;4],weights:[0.;4]});}}
            }
        }
        if let Some(c)=node.get("children"){for child in c.as_array().unwrap().iter().rev(){stack.push(number(child)?);}}
    }
    if vertices.len()!=expected{return Err(GlbError::Invalid);}
    let mut clips=Vec::new();let mut keys=0usize;let mut key_memory=Vec::new();
    if let Some(animations)=animations{
        if animations.len()>256{return Err(GlbError::Limit);}
        for (i,anim) in animations.iter().enumerate(){
            let channels=arr(anim,"channels")?;let samplers=arr(anim,"samplers")?;
            if channels.len()>skeletal::MAX_NODES*3{return Err(GlbError::Limit);}
            let mut tracks=Vec::new();
            for channel in channels{
                let sampler=samplers.get(field(channel,"sampler")?).ok_or(GlbError::Invalid)?;
                let target=channel.get("target").ok_or(GlbError::Invalid)?;
                let node=index(&map,field(target,"node")?)?;
                let path=match target.get("path").and_then(Value::as_str){Some("translation")=>Path::Translation,Some("rotation")=>Path::Rotation,Some("scale")=>Path::Scale,_=>return Err(GlbError::Unsupported)};
                let mode=match sampler.get("interpolation").and_then(Value::as_str).unwrap_or("LINEAR"){"LINEAR"=>Mode::Linear,"STEP"=>Mode::Step,_=>return Err(GlbError::Unsupported)};
                let times=access(&root,bin,field(sampler,"input")?,"SCALAR",false)?;
                let output=access(&root,bin,field(sampler,"output")?,if path==Path::Rotation{"VEC4"}else{"VEC3"},false)?;
                if times.component!=5126||output.component!=5126||times.count!=output.count{return Err(GlbError::Invalid);}
                keys=add(keys,times.count)?;if keys>skeletal::MAX_KEYS{return Err(GlbError::Limit);}
                key_memory.push(budget.reserve(mul(times.count,20)?).map_err(GlbError::Budget)?);
                let mut ts=Vec::new();let mut vs=Vec::new();
                ts.try_reserve_exact(times.count).map_err(|_|GlbError::Allocation)?;
                vs.try_reserve_exact(times.count).map_err(|_|GlbError::Allocation)?;
                for k in 0..times.count{ts.push(floats::<1>(times.item(k))?[0]);
                    vs.push(if path==Path::Rotation{floats::<4>(output.item(k))?}else{let v=floats::<3>(output.item(k))?;[v[0],v[1],v[2],0.]});}
                tracks.push(Track{node,path,mode,times:ts,values:vs});
            }
            let name=anim.get("name").and_then(Value::as_str).map(|s|s.chars().take(60).collect()).unwrap_or_else(||format!("Animation {}",i+1));
            clips.push(Clip{name,tracks});
        }
    }
    drop(temp);drop(key_memory);
    Rig::new(nodes,joints,vertices,clips,budget).map(Some).map_err(|_|GlbError::Unsupported)
}
