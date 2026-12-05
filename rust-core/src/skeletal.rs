//! CPU reference skeletal animation. Node hierarchy, independent TRS
//! channels, inverse bind matrices and four normalized weights per vertex.
//! All data is immutable; callers own time and output pose buffers.
use crate::{assets::Vertex,budget::{Budget,Reservation},math::{Mat4,Quat,Transform,Vec3}};
use std::mem::size_of;
pub const MAX_NODES:usize=4096;
pub const MAX_VERTICES:usize=1_000_000;
pub const MAX_KEYS:usize=1_000_000;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum RigError{Invalid,Limit,Budget,Allocation}
#[derive(Clone,Copy)]
pub struct Node{pub parent:Option<usize>,pub rest:Transform,pub matrix:Option<Mat4>}
#[derive(Clone,Copy)]
pub struct Joint{pub node:usize,pub inverse_bind:Mat4}
#[derive(Clone,Copy)]
pub struct SkinVertex{pub vertex:Vertex,pub node:usize,pub joints:[usize;4],pub weights:[f32;4]}
#[derive(Clone,Copy,PartialEq,Eq,Hash)]
pub enum Path{Translation,Rotation,Scale}
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Mode{Step,Linear}
pub struct Track{pub node:usize,pub path:Path,pub mode:Mode,pub times:Vec<f32>,pub values:Vec<[f32;4]>}
pub struct Clip{pub name:String,pub tracks:Vec<Track>}
impl Clip{
    pub fn duration(&self)->f32{self.tracks.iter().filter_map(|t|t.times.last()).copied().fold(0.,f32::max)}
}
pub struct Rig{nodes:Vec<Node>,joints:Vec<Joint>,vertices:Vec<SkinVertex>,clips:Vec<Clip>,_memory:Reservation}
pub struct PoseMesh{pub vertices:Vec<Vertex>,_memory:Reservation}
fn finite(v:Vec3)->bool{[v.x,v.y,v.z].iter().all(|x|x.is_finite())}
fn matrix_valid(m:Mat4)->bool{m.cols.iter().flatten().all(|x|x.is_finite())&&[m.cols[0][3],m.cols[1][3],m.cols[2][3],m.cols[3][3]]==[0.,0.,0.,1.]}
fn q(v:[f32;4])->Option<Quat>{Quat::from_xyzw(v[0],v[1],v[2],v[3])}
fn vec(v:[f32;4])->Vec3{Vec3::new(v[0],v[1],v[2])}
fn allocate<T:Copy>(n:usize,value:T)->Result<Vec<T>,RigError>{
    let mut v=Vec::new();v.try_reserve_exact(n).map_err(|_|RigError::Allocation)?;v.resize(n,value);Ok(v)
}
fn bytes<T>(n:usize)->Result<usize,RigError>{n.checked_mul(size_of::<T>()).ok_or(RigError::Limit)}
fn add(a:usize,b:usize)->Result<usize,RigError>{a.checked_add(b).ok_or(RigError::Limit)}
impl Rig{
    pub fn new(nodes:Vec<Node>,joints:Vec<Joint>,mut vertices:Vec<SkinVertex>,clips:Vec<Clip>,budget:&Budget)->Result<Self,RigError>{
        if nodes.is_empty()||nodes.len()>MAX_NODES||joints.len()>MAX_NODES||vertices.is_empty()||vertices.len()>MAX_VERTICES||clips.len()>256{return Err(RigError::Limit);}
        if nodes.iter().enumerate().any(|(i,n)|n.parent.is_some_and(|p|p>=i)||!finite(n.rest.translation)||!finite(n.rest.scale)||n.matrix.is_some_and(|m|!matrix_valid(m)))
            ||joints.iter().any(|j|j.node>=nodes.len()||!matrix_valid(j.inverse_bind)){return Err(RigError::Invalid);}
        for v in &mut vertices{
            if v.node>=nodes.len()||!finite(v.vertex.position)||!finite(v.vertex.normal)||v.vertex.tangent.iter().any(|x|!x.is_finite())||!v.vertex.uv.x.is_finite()||!v.vertex.uv.y.is_finite()||v.weights.iter().any(|w|!w.is_finite()||*w<0.||*w>1.){return Err(RigError::Invalid);}
            let sum:f32=v.weights.iter().sum();
            if sum>0.{
                for i in 0..4{if v.weights[i]>0.&&v.joints[i]>=joints.len(){return Err(RigError::Invalid);}v.weights[i]/=sum;}
            }
        }
        let mut count=0usize;
        let mut mem=add(add(bytes::<Node>(nodes.capacity())?,bytes::<Joint>(joints.capacity())?)?,bytes::<SkinVertex>(vertices.capacity())?)?;
        mem=add(mem,bytes::<Clip>(clips.capacity())?)?;
        for c in &clips{
            if c.name.len()>256||c.tracks.is_empty()||c.tracks.len()>MAX_NODES*3{return Err(RigError::Limit);}
            mem=add(add(mem,c.name.capacity())?,bytes::<Track>(c.tracks.capacity())?)?;
            let mut used=std::collections::HashSet::new();
            for t in &c.tracks{
                if t.node>=nodes.len()||nodes[t.node].matrix.is_some()||!used.insert((t.node,t.path))||t.times.is_empty()||t.times.len()!=t.values.len()
                    ||t.times.iter().any(|v|!v.is_finite()||*v<0.||*v>86400.)
                    ||t.times.windows(2).any(|p|p[0]>=p[1])||t.values.iter().any(|v|!v.iter().all(|x|x.is_finite())||t.path==Path::Rotation&&q(*v).is_none()){return Err(RigError::Invalid);}
                count=add(count,t.times.len())?;if count>MAX_KEYS{return Err(RigError::Limit);}
                mem=add(add(mem,bytes::<f32>(t.times.capacity())?)?,bytes::<[f32;4]>(t.values.capacity())?)?;
            }
        }
        let reservation=budget.reserve(mem).map_err(|_|RigError::Budget)?;
        Ok(Self{nodes,joints,vertices,clips,_memory:reservation})
    }
    pub fn clips(&self)->&[Clip]{&self.clips}
    pub fn vertex_count(&self)->usize{self.vertices.len()}
    pub fn joint_count(&self)->usize{self.joints.len()}
    pub fn sample(&self,clip:Option<usize>,time:f32,budget:&Budget)->Result<PoseMesh,RigError>{
        if !time.is_finite(){return Err(RigError::Invalid);}
        let c=clip.map(|i|self.clips.get(i).ok_or(RigError::Invalid)).transpose()?;
        let _scratch=budget.reserve(add(add(bytes::<Transform>(self.nodes.len())?,bytes::<Mat4>(self.nodes.len())?)?,bytes::<Mat4>(self.joints.len())?)?).map_err(|_|RigError::Budget)?;
        let mut local=allocate(self.nodes.len(),Transform::default())?;
        for (p,n) in local.iter_mut().zip(&self.nodes){*p=n.rest;}
        if let Some(c)=c{for t in &c.tracks{
            let hi=t.times.partition_point(|v|*v<=time);
            let lo=hi.saturating_sub(1);let next=hi.min(t.times.len()-1);
            let a=t.values[lo];let b=t.values[next];
            let u=if lo==next||t.mode==Mode::Step{0.}else{((time-t.times[lo])/(t.times[next]-t.times[lo])).clamp(0.,1.)};
            let mixed=std::array::from_fn(|i|((1.-f64::from(u))*f64::from(a[i])+f64::from(u)*f64::from(b[i])) as f32);
            match t.path{
                Path::Translation=>local[t.node].translation=vec(mixed),
                Path::Scale=>local[t.node].scale=vec(mixed),
                Path::Rotation=>local[t.node].rotation=crate::animation::rotation(q(a).unwrap(),q(b).unwrap(),f64::from(u)),
            }
        }}
        let mut global=allocate(self.nodes.len(),Mat4::IDENTITY)?;
        for (i,n) in self.nodes.iter().enumerate(){let m=n.matrix.unwrap_or_else(||local[i].matrix());
            global[i]=n.parent.map_or(m,|p|global[p]*m);
            if !matrix_valid(global[i]){return Err(RigError::Invalid);}
        }
        let mut palette=allocate(self.joints.len(),Mat4::IDENTITY)?;
        for (p,j) in palette.iter_mut().zip(&self.joints){*p=global[j.node]*j.inverse_bind;}
        let reservation=budget.reserve(bytes::<Vertex>(self.vertices.len())?).map_err(|_|RigError::Budget)?;
        let mut out=Vec::new();out.try_reserve_exact(self.vertices.len()).map_err(|_|RigError::Allocation)?;
        for v in &self.vertices{
            let mut vertex=v.vertex;
            if v.weights.iter().all(|w|*w==0.){
                vertex.position=global[v.node].transform_point(vertex.position).ok_or(RigError::Invalid)?;
                vertex.normal=global[v.node].transform_normal(vertex.normal);
                vertex.tangent=global[v.node].transform_tangent(vertex.tangent,vertex.normal);
            }else{
                let mut p=Vec3::ZERO;let mut linear=Mat4{cols:[[0.;4];4]};
                for i in 0..4{let w=v.weights[i];if w>0.{
                    let m=palette[v.joints[i]];
                    p=p+m.transform_point(vertex.position).ok_or(RigError::Invalid)?*w;
                    for c in 0..3{for r in 0..3{linear.cols[c][r]+=m.cols[c][r]*w;}}
                }}
                if !finite(p){return Err(RigError::Invalid);}
                vertex.position=p;vertex.normal=linear.transform_normal(vertex.normal);
                vertex.tangent=linear.transform_tangent(vertex.tangent,vertex.normal);
            }
            out.push(vertex);
        }
        Ok(PoseMesh{vertices:out,_memory:reservation})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::math::Vec2;
    #[test]fn normal_rotates_with_joint_and_ignores_translation(){
        let b=Budget::new(8192);
        let rotation=Quat::from_axis_angle(Vec3::new(0.,1.,0.),std::f32::consts::FRAC_PI_2).unwrap();
        let node=Node{parent:None,rest:Transform{translation:Vec3::new(4.,7.,9.),rotation,scale:Vec3::new(2.,3.,4.)},matrix:None};
        let vertex=Vertex{position:Vec3::ZERO,uv:Vec2::new(0.,0.),normal:Vec3::new(0.,0.,1.),tangent:[1.,0.,0.,-1.]};
        let rig=Rig::new(vec![node],vec![Joint{node:0,inverse_bind:Mat4::IDENTITY}],vec![SkinVertex{vertex,node:0,joints:[0;4],weights:[1.,0.,0.,0.]}],vec![],&b).unwrap();
        let pose=rig.sample(None,0.,&b).unwrap();
        assert!((pose.vertices[0].normal-Vec3::new(1.,0.,0.)).length()<1e-5);
        assert_eq!(pose.vertices[0].position,node.rest.translation);
        let t=pose.vertices[0].tangent;assert!(t[0].abs()<1e-5&&t[1].abs()<1e-5&&(t[2]+1.).abs()<1e-5);assert_eq!(t[3],-1.);
    }
    #[test]fn weighted_joint_motion_and_budget(){
        let budget=Budget::new(8192);
        let nodes=vec![Node{parent:None,rest:Transform::default(),matrix:None},Node{parent:Some(0),rest:Transform::default(),matrix:None}];
        let joints=vec![Joint{node:0,inverse_bind:Mat4::IDENTITY},Joint{node:1,inverse_bind:Mat4::IDENTITY}];
        let vertex=Vertex{position:Vec3::ZERO,uv:Vec2::new(0.,0.),normal:Vec3::ZERO,tangent:[0.;4]};
        let vertices=vec![SkinVertex{vertex,node:0,joints:[0,1,0,0],weights:[0.25,0.75,0.,0.]},SkinVertex{vertex,node:1,joints:[0;4],weights:[0.;4]}];
        let clips=vec![Clip{name:"move".into(),tracks:vec![Track{node:1,path:Path::Translation,mode:Mode::Linear,times:vec![0.,1.],values:vec![[0.;4],[4.,0.,0.,0.]]}]}];
        let rig=Rig::new(nodes,joints,vertices,clips,&budget).unwrap();
        let base=budget.used();
        let p=rig.sample(Some(0),0.5,&budget).unwrap();
        assert_eq!(p.vertices[0].position,Vec3::new(1.5,0.,0.));
        assert_eq!(p.vertices[1].position,Vec3::new(2.,0.,0.));
        drop(p);assert_eq!(budget.used(),base);
        assert!(rig.sample(Some(1),0.,&budget).is_err());drop(rig);assert_eq!(budget.used(),0);
    }
}
