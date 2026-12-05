//! Bounded static OBJ and STL triangle import. No external file access.
//! OBJ supports triangular faces and convex quads, UVs and negative indices.
//! MTL, authored normals, skeletal data and STL color extensions are not evaluated.
use crate::glb::{GlbError,GlbLimits,ImportedMesh};
use oe_core::{assets::Vertex,budget::{Budget,Reservation},math::{Vec2,Vec3}};
use std::mem::size_of;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Format{Obj,Stl}
pub fn extension(f:Format)->&'static str{match f{Format::Obj=>"obj",Format::Stl=>"stl"}}
pub fn is_mesh_extension(s:&str)->bool{matches!(s,"obj"|"stl"|"glb")}
pub fn detect(bytes:&[u8],hint:Option<&str>)->Option<Format>{
    // A binary STL may start with "solid"; test the exact record length.
    if binary_count(bytes).is_some(){return Some(Format::Stl);}
    match hint.map(str::to_ascii_lowercase).as_deref(){Some("obj")=>Some(Format::Obj),Some("stl")=>Some(Format::Stl),_=>None}
}
fn binary_count(b:&[u8])->Option<usize>{
    let n=u32::from_le_bytes(b.get(80..84)?.try_into().ok()?) as usize;
    (n>0&&n.checked_mul(50)?.checked_add(84)?==b.len()).then_some(n)
}
fn bytes(n:usize,s:usize)->Result<usize,GlbError>{n.checked_mul(s).ok_or(GlbError::Overflow)}
fn reserve<T>(n:usize,b:&Budget)->Result<(Vec<T>,Reservation),GlbError>{
    let r=b.reserve(bytes(n,size_of::<T>())?).map_err(GlbError::Budget)?;
    let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|GlbError::Allocation)?;Ok((v,r))
}
fn geometry(n:usize,limits:GlbLimits,b:&Budget)->Result<(Vec<Vertex>,Vec<u32>,Reservation),GlbError>{
    if n==0||n>limits.max_vertices||n>limits.max_indices||u32::try_from(n).is_err(){return Err(GlbError::Limit);}
    let count=bytes(n,size_of::<Vertex>()+size_of::<u32>())?;
    let r=b.reserve(count).map_err(GlbError::Budget)?;
    let mut v=Vec::new();let mut i=Vec::new();v.try_reserve_exact(n).map_err(|_|GlbError::Allocation)?;
    i.try_reserve_exact(n).map_err(|_|GlbError::Allocation)?;Ok((v,i,r))
}
fn scalar(s:Option<&str>)->Result<f32,GlbError>{
    s.and_then(|s|s.parse::<f32>().ok()).filter(|x|x.is_finite()).ok_or(GlbError::Invalid)
}
fn position<'a>(it:&mut impl Iterator<Item=&'a str>)->Result<Vec3,GlbError>{
    Ok(Vec3::new(scalar(it.next())?,scalar(it.next())?,scalar(it.next())?))
}
fn index(s:&str,len:usize)->Result<usize,GlbError>{
    let n=s.parse::<i64>().map_err(|_|GlbError::Invalid)?;
    let v=if n>0{n-1}else if n<0{(len as i64).checked_add(n).ok_or(GlbError::Overflow)?}else{return Err(GlbError::Invalid);};
    usize::try_from(v).ok().filter(|&i|i<len).ok_or(GlbError::Invalid)
}
fn obj_tokens(line:&str)->impl Iterator<Item=&str>{line.split('#').next().unwrap_or("").split_whitespace()}
fn obj(b:&[u8],l:GlbLimits,budget:&Budget)->Result<ImportedMesh,GlbError>{
    let s=std::str::from_utf8(b).map_err(|_|GlbError::Invalid)?;
    let mut np=0usize;let mut nt=0usize;let mut n=0usize;let mut material=false;
    for line in s.lines(){
        let mut t=obj_tokens(line);
        match t.next(){
            Some("v")=>np=np.checked_add(1).ok_or(GlbError::Overflow)?,
            Some("vt")=>nt=nt.checked_add(1).ok_or(GlbError::Overflow)?,
            Some("f")=>{let count=t.take(5).count();let add=match count{3=>3,4=>6,_=>return Err(GlbError::Unsupported)};
                n=n.checked_add(add).ok_or(GlbError::Overflow)?;},
            Some("mtllib"|"usemtl")=>material=true,
            Some("l"|"p"|"curv"|"surf")=>return Err(GlbError::Unsupported),_=>{}
        }
    }
    if np>l.max_vertices||nt>l.max_vertices{return Err(GlbError::Limit);}
    let (mut p,_p)=reserve::<Vec3>(np,budget)?;let (mut uv,_uv)=reserve::<Vec2>(nt,budget)?;
    let (mut vertices,mut indices,r)=geometry(n,l,budget)?;
    for line in s.lines(){
        let mut t=obj_tokens(line);
        match t.next(){
            Some("v")=>{let v=position(&mut t)?;if let Some(w)=t.next(){if scalar(Some(w))?!=1.||t.next().is_some(){return Err(GlbError::Unsupported);}}p.push(v);},
            Some("vt")=>{let u=scalar(t.next())?;let v=scalar(t.next())?;uv.push(Vec2::new(u,1.-v));},
            Some("f")=>{
                let mut face=[Vertex{normal:Vec3::ZERO,tangent:[0.;4],position:Vec3::ZERO,uv:Vec2::new(0.,0.)};4];let mut count=0;
                for token in t{
                    if count==4{return Err(GlbError::Unsupported);}
                    let mut a=token.split('/');let x=index(a.next().ok_or(GlbError::Invalid)?,p.len())?;
                    let tex=match a.next(){Some(v) if !v.is_empty()=>uv[index(v,uv.len())?],_=>Vec2::new(0.,0.)};
                    if a.next().is_some_and(|x|!x.is_empty()&&x.parse::<i64>().map_or(true,|n|n==0))||a.next().is_some(){return Err(GlbError::Invalid);}
                    face[count]=Vertex{normal:Vec3::ZERO,tangent:[0.;4],position:p[x],uv:tex};count+=1;
                }
                // Concave/non-planar quads are not silently triangulated.
                if count==4{
                    let normal=(face[1].position-face[0].position).cross(face[2].position-face[1].position);
                    let Some(unit)=normal.normalized()else{return Err(GlbError::Invalid);};
                    if (face[3].position-face[0].position).dot(unit).abs()>1e-4*(face[3].position-face[0].position).length().max(1.){return Err(GlbError::Unsupported);}
                    for i in 0..4{let a=face[i].position;let b=face[(i+1)%4].position;let c=face[(i+2)%4].position;
                        if (b-a).cross(c-b).dot(unit)<=0.{return Err(GlbError::Unsupported);}}
                }
                let corners=if count==3{&[0usize,1,2][..]}else{&[0usize,1,2,0,2,3][..]};
                for &i in corners{indices.push(vertices.len() as u32);vertices.push(face[i]);}
            },
            _=>{}
        }
    }
    Ok(ImportedMesh::from_geometry(vertices,indices,r,material.then_some("OBJ material library not imported")))
}
fn stl(b:&[u8],l:GlbLimits,budget:&Budget)->Result<ImportedMesh,GlbError>{
    if let Some(count)=binary_count(b){
        let n=bytes(count,3)?;let (mut vertices,mut indices,r)=geometry(n,l,budget)?;
        for record in b[84..].chunks_exact(50){
            for p in record[12..48].chunks_exact(12){
                let xyz:[f32;3]=std::array::from_fn(|i|f32::from_le_bytes(p[i*4..i*4+4].try_into().unwrap()));
                if !xyz.iter().all(|x|x.is_finite()){return Err(GlbError::Invalid);}
                indices.push(vertices.len() as u32);vertices.push(Vertex{normal:Vec3::ZERO,tangent:[0.;4],position:Vec3::new(xyz[0],xyz[1],xyz[2]),uv:Vec2::new(0.,0.)});
            }
        }
        return Ok(ImportedMesh::from_geometry(vertices,indices,r,None));
    }
    let s=std::str::from_utf8(b).map_err(|_|GlbError::Invalid)?;
    let mut lines=s.lines().map(str::trim).filter(|x|!x.is_empty());
    if !lines.next().is_some_and(|x|x.split_whitespace().next()==Some("solid")){return Err(GlbError::Invalid);}
    let count=lines.clone().filter(|x|x.split_whitespace().next()==Some("vertex")).count();
    let (mut vertices,mut indices,r)=geometry(count,l,budget)?;
    loop{
        let line=lines.next().ok_or(GlbError::Invalid)?;
        let mut t=line.split_whitespace();
        if t.next()==Some("endsolid"){if lines.next().is_some(){return Err(GlbError::Invalid);}break;}
        let mut t=line.split_whitespace();
        if t.next()!=Some("facet")||t.next()!=Some("normal"){return Err(GlbError::Invalid);}
        let _=position(&mut t)?;if t.next().is_some(){return Err(GlbError::Invalid);}
        let mut outer=lines.next().ok_or(GlbError::Invalid)?.split_whitespace();
        if outer.next()!=Some("outer")||outer.next()!=Some("loop")||outer.next().is_some(){return Err(GlbError::Invalid);}
        for _ in 0..3{
            let mut t=lines.next().ok_or(GlbError::Invalid)?.split_whitespace();
            if t.next()!=Some("vertex"){return Err(GlbError::Invalid);}
            let p=position(&mut t)?;if t.next().is_some(){return Err(GlbError::Invalid);}
            indices.push(vertices.len() as u32);vertices.push(Vertex{normal:Vec3::ZERO,tangent:[0.;4],position:p,uv:Vec2::new(0.,0.)});
        }
        if lines.next()!=Some("endloop")||lines.next()!=Some("endfacet"){return Err(GlbError::Invalid);}
    }
    if vertices.len()!=count{return Err(GlbError::Invalid);}
    Ok(ImportedMesh::from_geometry(vertices,indices,r,None))
}
pub fn decode(b:&[u8],format:Format,l:GlbLimits,budget:&Budget)->Result<ImportedMesh,GlbError>{
    if b.len()>l.max_input_bytes{return Err(GlbError::Limit);}
    match format{Format::Obj=>obj(b,l,budget),Format::Stl=>stl(b,l,budget)}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn obj_quad_negative_uv_and_limit(){
        let src=b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nf -4/1 -3/2 -2/3 -1/4\n";
        let b=Budget::new(4096);let l=GlbLimits::default();
        let m=decode(src,Format::Obj,l,&b).unwrap();assert_eq!(m.indices().len(),6);
        assert_eq!(m.vertices()[0].uv,Vec2::new(0.,1.));drop(m);assert_eq!(b.used(),0);
        assert!(decode(src,Format::Obj,GlbLimits{max_indices:5,..l},&b).is_err());assert_eq!(b.used(),0);
        assert!(decode(b"v 0 0 0\nf 1 2 3",Format::Obj,l,&b).is_err());
    }
    #[test]fn stl_binary_and_ascii(){
        let b=Budget::new(4096);let l=GlbLimits::default();let mut raw=vec![0u8;84];
        raw[80..84].copy_from_slice(&1u32.to_le_bytes());raw.extend([0u8;12]);
        for x in [0f32,0.,0.,1.,0.,0.,0.,1.,0.]{raw.extend(x.to_le_bytes());}raw.extend([0u8;2]);
        let ascii=b"solid test\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid test\n";
        assert_eq!(detect(&raw,None),Some(Format::Stl));
        let a=decode(&raw,Format::Stl,l,&b).unwrap();let c=decode(ascii,Format::Stl,l,&b).unwrap();
        assert_eq!(a.indices(),c.indices());assert_eq!(a.vertices()[1].position,c.vertices()[1].position);
        drop(a);drop(c);assert_eq!(b.used(),0);
        assert!(decode(&raw[..raw.len()-1],Format::Stl,l,&b).is_err());assert_eq!(b.used(),0);
    }
}
