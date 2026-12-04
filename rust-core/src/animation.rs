//! Bounded, immutable transform animation clips and host-driven playback.
//! Local TRS only: no skeletal skinning, blending, root motion or physics ownership.
use crate::{budget::{Budget,BudgetExceeded,Reservation},ecs::{Entity,World},math::{Quat,Transform,Vec3}};
use std::{mem::size_of,time::Duration};

pub const MAX_KEYS:usize=65_536;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Interpolation{Step,Linear}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Repeat{Once,Loop}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum AnimationError{InvalidKeys,Capacity,Allocation,Budget(BudgetExceeded),MissingTransform(Entity)}
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Keyframe{pub time:Duration,pub transform:Transform}
pub struct Clip{
    keys:Vec<Keyframe>,interpolation:Interpolation,_reservation:Reservation,
}
fn finite(v:Vec3)->bool{v.x.is_finite()&&v.y.is_finite()&&v.z.is_finite()}
fn lerp(a:Vec3,b:Vec3,t:f64)->Vec3{
    let mix=|x:f32,y:f32|((1.-t)*f64::from(x)+t*f64::from(y)) as f32;
    Vec3::new(mix(a.x,b.x),mix(a.y,b.y),mix(a.z,b.z))
}
/// Shortest-arc spherical interpolation. Near-parallel rotations use nlerp.
pub(crate) fn rotation(a:Quat,b:Quat,t:f64)->Quat{
    let a=a.xyzw().map(f64::from);
    let mut b=b.xyzw().map(f64::from);
    let mut dot:f64=a.iter().zip(b.iter()).map(|(x,y)|x*y).sum();
    if dot<0.{b=b.map(|v|-v);dot=-dot;}
    dot=dot.clamp(0.,1.);
    let (u,v)=if dot>0.9995{(1.-t,t)}else{
        let angle=dot.acos();let sin=angle.sin();
        (((1.-t)*angle).sin()/sin,(t*angle).sin()/sin)
    };
    let q:[f32;4]=std::array::from_fn(|i|(a[i]*u+b[i]*v) as f32);
    Quat::from_xyzw(q[0],q[1],q[2],q[3]).expect("interpolation of unit rotations")
}
impl Clip{
    /// At least two strictly increasing timestamps, starting at zero.
    /// All translation/scale components finite. Negative/zero scale allowed.
    /// One interpolation mode per clip. Counts and logical owned bytes bounded.
    pub fn new(keys:&[Keyframe],interpolation:Interpolation,max_keys:usize,budget:&Budget)->Result<Self,AnimationError>{
        if keys.len()>max_keys.min(MAX_KEYS){return Err(AnimationError::Capacity);}
        if keys.len()<2||keys[0].time!=Duration::ZERO||
            keys.windows(2).any(|p|p[0].time>=p[1].time)||
            keys.iter().any(|k|!finite(k.transform.translation)||!finite(k.transform.scale)){
            return Err(AnimationError::InvalidKeys);
        }
        let reservation=budget.reserve(keys.len()*size_of::<Keyframe>()).map_err(AnimationError::Budget)?;
        let mut owned=Vec::new();owned.try_reserve_exact(keys.len()).map_err(|_|AnimationError::Allocation)?;
        owned.extend_from_slice(keys);
        Ok(Self{keys:owned,interpolation,_reservation:reservation})
    }
    pub fn duration(&self)->Duration{self.keys[self.keys.len()-1].time}
    pub fn keys(&self)->&[Keyframe]{&self.keys}
    pub fn interpolation(&self)->Interpolation{self.interpolation}
    /// Clamp at the final key, binary search, no allocation.
    pub fn sample(&self,time:Duration)->Transform{
        let hi=self.keys.partition_point(|k|k.time<=time);
        if hi==self.keys.len(){return self.keys[hi-1].transform;}
        let a=self.keys[hi-1];let b=self.keys[hi];
        if a.time==time||self.interpolation==Interpolation::Step{return a.transform;}
        let t=(time-a.time).as_secs_f64()/(b.time-a.time).as_secs_f64();
        Transform{translation:lerp(a.transform.translation,b.transform.translation,t),
            rotation:rotation(a.transform.rotation,b.transform.rotation,t),
            scale:lerp(a.transform.scale,b.transform.scale,t)}
    }
}
/// Cursor bound to a borrowed clip; no per-frame allocations or wall clock.
/// Explicit seek clamps, loop advance wraps at exact duration.
pub struct Player<'a>{clip:&'a Clip,time:Duration,repeat:Repeat,playing:bool}
impl<'a> Player<'a>{
    pub fn new(clip:&'a Clip,repeat:Repeat)->Self{Self{clip,time:Duration::ZERO,repeat,playing:false}}
    pub fn time(&self)->Duration{self.time}
    pub fn is_playing(&self)->bool{self.playing}
    pub fn play(&mut self){
        if self.time==self.clip.duration(){self.time=Duration::ZERO;}
        self.playing=true;
    }
    pub fn pause(&mut self){self.playing=false;}
    pub fn stop(&mut self){self.playing=false;self.time=Duration::ZERO;}
    pub fn seek(&mut self,time:Duration){self.time=time.min(self.clip.duration());}
    pub fn pose(&self)->Transform{self.clip.sample(self.time)}
    pub fn advance(&mut self,delta:Duration)->Transform{
        if self.playing{
            let total=self.time.as_nanos()+delta.as_nanos();
            let end=self.clip.duration().as_nanos();
            let n=match self.repeat{
                Repeat::Once=>{if total>=end{self.playing=false;}total.min(end)}
                Repeat::Loop=>total%end,
            };
            self.time=Duration::new((n/1_000_000_000) as u64,(n%1_000_000_000) as u32);
        }
        self.pose()
    }
    /// Apply only to a live entity with a transform. On failure cursor and
    /// world unchanged. Host must avoid competing animation/physics writers.
    pub fn advance_entity(&mut self,world:&mut World,entity:Entity,delta:Duration)->Result<(),AnimationError>{
        let target=world.get_mut::<Transform>(entity).ok_or(AnimationError::MissingTransform(entity))?;
        *target=self.advance(delta);Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn keys()->[Keyframe;3]{
        [Keyframe{time:Duration::ZERO,transform:Transform::default()},
        Keyframe{time:Duration::from_secs(1),transform:Transform{translation:Vec3::new(2.,4.,6.),rotation:Quat::from_axis_angle(Vec3::new(0.,1.,0.),std::f32::consts::FRAC_PI_2).unwrap(),scale:Vec3::ONE*3.}},
        Keyframe{time:Duration::from_secs(2),transform:Transform::default()}]
    }
    #[test]fn linear_pose_and_endpoints(){
        let k=keys();let budget=Budget::new(4096);let clip=Clip::new(&k,Interpolation::Linear,3,&budget).unwrap();
        let p=clip.sample(Duration::from_millis(500));
        assert_eq!(p.translation,Vec3::new(1.,2.,3.));assert_eq!(p.scale,Vec3::ONE*2.);
        let v=p.rotation.rotate(Vec3::new(1.,0.,0.));
        assert!((v.x-std::f32::consts::FRAC_1_SQRT_2).abs()<1e-5);
        assert!((v.z+std::f32::consts::FRAC_1_SQRT_2).abs()<1e-5);
        for key in k{assert_eq!(clip.sample(key.time),key.transform);}
        assert_eq!(clip.sample(Duration::MAX),k[2].transform);
        assert_eq!(budget.used(),3*size_of::<Keyframe>());drop(clip);assert_eq!(budget.used(),0);
    }
    #[test]fn step_and_shortest_rotation(){
        let mut k=keys();let budget=Budget::new(4096);
        let clip=Clip::new(&k,Interpolation::Step,3,&budget).unwrap();
        assert_eq!(clip.sample(Duration::from_millis(999)),k[0].transform);
        assert_eq!(clip.sample(Duration::from_secs(1)),k[1].transform);
        k[1].transform.rotation=Quat::from_xyzw(0.,0.,0.,-1.).unwrap();
        let clip=Clip::new(&k,Interpolation::Linear,3,&budget).unwrap();
        assert_eq!(clip.sample(Duration::from_millis(500)).rotation.rotate(Vec3::ONE),Vec3::ONE);
    }
    #[test]fn invalid_keys_and_budget_are_transactional(){
        let mut k=keys();let budget=Budget::new(4096);
        assert!(matches!(Clip::new(&k,Interpolation::Linear,2,&budget),Err(AnimationError::Capacity)));
        assert!(matches!(Clip::new(&k,Interpolation::Linear,3,&Budget::new(0)),Err(AnimationError::Budget(_))));
        k[1].time=Duration::ZERO;
        assert!(matches!(Clip::new(&k,Interpolation::Linear,3,&budget),Err(AnimationError::InvalidKeys)));
        k=keys();k[1].transform.scale.x=f32::NAN;
        assert!(matches!(Clip::new(&k,Interpolation::Linear,3,&budget),Err(AnimationError::InvalidKeys)));
        assert_eq!(budget.used(),0);
    }
    #[test]fn large_finite_positions_do_not_overflow_lerp(){
        let mut k=keys();k[0].transform.translation.x=f32::MAX;k[1].transform.translation.x=-f32::MAX;
        let clip=Clip::new(&k,Interpolation::Linear,3,&Budget::new(4096)).unwrap();
        assert_eq!(clip.sample(Duration::from_millis(500)).translation.x,0.);
    }
    #[test]fn playback_once_pause_seek_stop(){
        let clip=Clip::new(&keys(),Interpolation::Linear,3,&Budget::new(4096)).unwrap();
        let mut p=Player::new(&clip,Repeat::Once);
        p.advance(Duration::from_secs(1));assert_eq!(p.time(),Duration::ZERO);
        p.play();p.advance(Duration::from_millis(500));p.pause();
        p.advance(Duration::MAX);assert_eq!(p.time(),Duration::from_millis(500));
        p.play();p.advance(Duration::MAX);assert_eq!(p.time(),clip.duration());assert!(!p.is_playing());
        p.play();assert_eq!(p.time(),Duration::ZERO);
        p.seek(Duration::MAX);assert_eq!(p.time(),clip.duration());
        p.stop();assert_eq!(p.time(),Duration::ZERO);assert!(!p.is_playing());
    }
    #[test]fn looping_handles_exact_boundary_and_huge_delta(){
        let clip=Clip::new(&keys(),Interpolation::Linear,3,&Budget::new(4096)).unwrap();
        let mut p=Player::new(&clip,Repeat::Loop);p.play();
        p.advance(clip.duration());assert_eq!(p.time(),Duration::ZERO);
        p.advance(Duration::MAX);
        assert_eq!(p.time().as_nanos(),Duration::MAX.as_nanos()%clip.duration().as_nanos());
        assert!(p.is_playing());
    }
    #[test]fn entity_binding_rejects_stale_and_missing_targets(){
        let clip=Clip::new(&keys(),Interpolation::Linear,3,&Budget::new(4096)).unwrap();
        let mut p=Player::new(&clip,Repeat::Once);p.play();
        let mut w=World::new(1);let e=w.spawn().unwrap();
        let dt=Duration::from_millis(500);
        assert_eq!(p.advance_entity(&mut w,e,dt),Err(AnimationError::MissingTransform(e)));
        assert_eq!(p.time(),Duration::ZERO);
        w.insert(e,Transform::default()).unwrap();
        p.advance_entity(&mut w,e,dt).unwrap();
        assert_eq!(*w.get::<Transform>(e).unwrap(),p.pose());
        w.despawn(e).unwrap();let new=w.spawn().unwrap();w.insert(new,Transform::default()).unwrap();
        assert_eq!(p.advance_entity(&mut w,e,dt),Err(AnimationError::MissingTransform(e)));
        assert_eq!(p.time(),dt);assert_eq!(*w.get::<Transform>(new).unwrap(),Transform::default());
    }
}
