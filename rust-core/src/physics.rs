//! Bounded fixed-step translational physics foundation.
//! Dynamic spheres against a horizontal static plane, optionally each other.
//! No angular dynamics, friction or continuous collision detection.
use crate::{budget::{Budget,BudgetExceeded},ecs::{Entity,World},math::{Transform,Vec3}};
use std::time::Duration;

#[derive(Debug,Clone,Copy,PartialEq)]
pub struct SphereBody {
    velocity:Vec3,
    radius:f32,
    restitution:f32,
    mass:f32,
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum PhysicsError {
    InvalidBody,InvalidConfig,InvalidStep,MissingTransform(Entity),
    NonFinite(Entity),Capacity,PairLimit,Overflow,Allocation,Budget(BudgetExceeded),
}
fn finite(v:Vec3)->bool{[v.x,v.y,v.z].iter().all(|x|x.is_finite())}
impl SphereBody{
    /// Radius in world units, independent of visual Transform.scale.
    pub fn new(radius:f32,velocity:Vec3,restitution:f32)->Result<Self,PhysicsError>{
        Self::with_mass(radius,velocity,restitution,1.)
    }
    pub fn with_mass(radius:f32,velocity:Vec3,restitution:f32,mass:f32)->Result<Self,PhysicsError>{
        if !mass.is_finite()||mass<=0.||!radius.is_finite()||radius<=0.||!finite(velocity)
            ||!restitution.is_finite()||!(0.0..=1.0).contains(&restitution){
            return Err(PhysicsError::InvalidBody);
        }
        Ok(Self{velocity,radius,restitution,mass})
    }
    pub fn velocity(&self)->Vec3{self.velocity}
    pub fn radius(&self)->f32{self.radius}
    pub fn restitution(&self)->f32{self.restitution}
    pub fn mass(&self)->f32{self.mass}
    pub fn set_velocity(&mut self,v:Vec3)->Result<(),PhysicsError>{
        if !finite(v){return Err(PhysicsError::InvalidBody);}
        self.velocity=v;Ok(())
    }
}
#[derive(Debug,Clone,Copy)]
pub struct PhysicsConfig{
    pub gravity:Vec3,
    pub floor_y:f32,
    /// Speeds below this threshold are stopped instead of bounced.
    pub bounce_threshold:f32,
    pub max_bodies:usize,
}
impl Default for PhysicsConfig{
    fn default()->Self{Self{gravity:Vec3::new(0.,-9.81,0.),floor_y:0.,
        bounce_threshold:0.5,max_bodies:1024}}
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct PhysicsReport{
    pub bodies:usize,
    pub floor_contacts:usize,
}
/// Bounded all-pairs solver. Each iteration tests every unordered pair.
/// max_pair_checks covers all iterations, including non-overlapping pairs.
#[derive(Debug,Clone,Copy)]
pub struct CollisionConfig{
    pub iterations:u32,
    pub max_pair_checks:usize,
}
impl Default for CollisionConfig{
    fn default()->Self{Self{iterations:4,max_pair_checks:32_768}}
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct CollisionReport{
    pub physics:PhysicsReport,
    pub pair_checks:usize,
    /// Contact visits, not unique pairs (may repeat across iterations).
    pub sphere_contacts:usize,
}
struct Pending{
    entity:Entity,translation:Vec3,velocity:Vec3,
    body:SphereBody,floor_contact:bool,
}
fn floor_contact(p:&mut Pending,config:PhysicsConfig)->Result<(),PhysicsError>{
    let floor=config.floor_y+p.body.radius;
    if !finite(p.translation)||!finite(p.velocity)||!floor.is_finite(){
        return Err(PhysicsError::NonFinite(p.entity));
    }
    if p.translation.y<=floor{
        p.floor_contact=true;
        p.translation.y=floor;
        if p.velocity.y<0.{
            p.velocity.y=if -p.velocity.y<=config.bounce_threshold{0.}
                else{-p.velocity.y*p.body.restitution};
        }
    }
    Ok(())
}
fn pair_contact(a:&mut Pending,b:&mut Pending,threshold:f32)->Result<bool,PhysicsError>{
    // f64 intermediates keep squared distances, relative velocities and
    // mass ratios finite even for extreme finite f32 inputs.
    let xyz=|v:Vec3|[f64::from(v.x),f64::from(v.y),f64::from(v.z)];
    let ap=xyz(a.translation);let bp=xyz(b.translation);
    let delta:[f64;3]=std::array::from_fn(|i|bp[i]-ap[i]);
    let r=f64::from(a.body.radius)+f64::from(b.body.radius);
    // Cheap axis rejection before computing the exact sphere distance.
    if delta.iter().any(|x|x.abs()>r){return Ok(false);}
    let distance=delta[0].hypot(delta[1]).hypot(delta[2]);
    if distance>r{return Ok(false);}
    let n=if distance>0.{delta.map(|x|x/distance)}else{[1.,0.,0.]};
    let av=xyz(a.velocity);let bv=xyz(b.velocity);
    let relative:f64=(0..3).map(|i|(bv[i]-av[i])*n[i]).sum();
    let ma=f64::from(a.body.mass);let mb=f64::from(b.body.mass);
    let wa=mb/(ma+mb);let wb=ma/(ma+mb);
    let penetration=r-distance;
    let restitution=if -relative<=f64::from(threshold){0.}
        else{f64::from(a.body.restitution.min(b.body.restitution))};
    // No impulse for already separating bodies, even if overlapping.
    let impulse=if relative<0.{-(1.+restitution)*relative}else{0.};
    let to_vec=|v:[f64;3]|Vec3::new(v[0] as f32,v[1] as f32,v[2] as f32);
    let pa=to_vec(std::array::from_fn(|i|ap[i]-n[i]*penetration*wa));
    let pb=to_vec(std::array::from_fn(|i|bp[i]+n[i]*penetration*wb));
    let va=to_vec(std::array::from_fn(|i|av[i]-n[i]*impulse*wa));
    let vb=to_vec(std::array::from_fn(|i|bv[i]+n[i]*impulse*wb));
    if !finite(pa)||!finite(va){return Err(PhysicsError::NonFinite(a.entity));}
    if !finite(pb)||!finite(vb){return Err(PhysicsError::NonFinite(b.entity));}
    a.translation=pa;a.velocity=va;b.translation=pb;b.velocity=vb;
    Ok(true)
}
/// Original independent-sphere step, preserving the floor-only API.
pub fn step(world:&mut World,dt:Duration,config:PhysicsConfig,budget:&Budget)
    ->Result<PhysicsReport,PhysicsError>{
    Ok(step_impl(world,dt,config,None,budget)?.physics)
}
/// Integrate and solve sphere/plane and sphere/sphere contacts. Positive
/// masses only; pair restitution is the lesser of the two coefficients.
/// Deterministic slot order, discrete sequential position/velocity correction.
/// All pair checks are budgeted up front; errors never partially update ECS.
/// This is a small-scene reference solver, not a spatial broad phase.
pub fn step_collisions(world:&mut World,dt:Duration,config:PhysicsConfig,
    collisions:CollisionConfig,budget:&Budget)->Result<CollisionReport,PhysicsError>{
    step_impl(world,dt,config,Some(collisions),budget)
}
fn step_impl(world:&mut World,dt:Duration,config:PhysicsConfig,collisions:Option<CollisionConfig>,budget:&Budget)
    ->Result<CollisionReport,PhysicsError>{
    if !finite(config.gravity)||!config.floor_y.is_finite()
        ||!config.bounce_threshold.is_finite()||config.bounce_threshold<0.{
        return Err(PhysicsError::InvalidConfig);
    }
    if dt.is_zero()||dt>Duration::from_millis(100){return Err(PhysicsError::InvalidStep);}
    let dt=dt.as_secs_f32();
    let count=world.query::<SphereBody>().count();
    if count>config.max_bodies{return Err(PhysicsError::Capacity);}
    let pair_checks=if let Some(c)=collisions{
        if !(1..=8).contains(&c.iterations){return Err(PhysicsError::InvalidConfig);}
        let n=count.checked_mul(count.saturating_sub(1)).ok_or(PhysicsError::Overflow)?/2;
        let checks=n.checked_mul(c.iterations as usize).ok_or(PhysicsError::Overflow)?;
        if checks>c.max_pair_checks{return Err(PhysicsError::PairLimit);}
        checks
    }else{0};
    let bytes=count.checked_mul(std::mem::size_of::<Pending>()).ok_or(PhysicsError::Overflow)?;
    let _reservation=budget.reserve(bytes).map_err(PhysicsError::Budget)?;
    let mut pending=Vec::new();
    pending.try_reserve_exact(count).map_err(|_|PhysicsError::Allocation)?;
    for (entity,body) in world.query::<SphereBody>(){
        let transform=world.get::<Transform>(entity).ok_or(PhysicsError::MissingTransform(entity))?;
        let velocity=body.velocity+config.gravity*dt;
        let translation=transform.translation+velocity*dt;
        let mut p=Pending{entity,translation,velocity,body:*body,floor_contact:false};
        floor_contact(&mut p,config)?;
        pending.push(p);
    }
    let mut sphere_contacts=0;
    if let Some(c)=collisions{
        for _ in 0..c.iterations{
            for i in 0..pending.len(){
                let (left,right)=pending.split_at_mut(i+1);
                let a=&mut left[i];
                for b in right{
                    if pair_contact(a,b,config.bounce_threshold)?{sphere_contacts+=1;}
                }
            }
            // Pair correction can move a sphere into the ground. Reapply
            // the plane constraint after every pass, including the last.
            for p in &mut pending{floor_contact(p,config)?;}
        }
    }
    let floor_contacts=pending.iter().filter(|p|p.floor_contact).count();
    for p in pending{
        world.get_mut::<Transform>(p.entity).expect("preflight transform").translation=p.translation;
        world.get_mut::<SphereBody>(p.entity).expect("preflight body").velocity=p.velocity;
    }
    Ok(CollisionReport{physics:PhysicsReport{bodies:count,floor_contacts},pair_checks,sphere_contacts})
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::fixed_step::FixedStep;
    fn spawn(w:&mut World,y:f32,velocity:Vec3,bounce:f32)->Entity{
        let e=w.spawn().unwrap();
        w.insert(e,Transform{translation:Vec3::new(0.,y,0.),..Transform::default()}).unwrap();
        w.insert(e,SphereBody::new(0.5,velocity,bounce).unwrap()).unwrap();
        e
    }
    #[test]
    fn gravity_and_horizontal_motion(){
        let mut w=World::new(1);let b=Budget::new(1024);
        let e=spawn(&mut w,10.,Vec3::new(2.,0.,0.),0.);
        let r=step(&mut w,Duration::from_millis(100),PhysicsConfig::default(),&b).unwrap();
        let t=w.get::<Transform>(e).unwrap().translation;
        let v=w.get::<SphereBody>(e).unwrap().velocity();
        assert!((t.x-0.2).abs()<1e-6);assert!((t.y-9.9019).abs()<1e-5);
        assert!((v.y+0.981).abs()<1e-6);
        assert_eq!(r,PhysicsReport{bodies:1,floor_contacts:0});assert_eq!(b.used(),0);
    }
    #[test]
    fn floor_restitution_and_rest(){
        let mut w=World::new(2);let b=Budget::new(1024);
        let e=spawn(&mut w,0.6,Vec3::new(1.,-2.,0.),0.5);
        let resting=spawn(&mut w,0.5,Vec3::ZERO,0.8);
        let r=step(&mut w,Duration::from_millis(16),PhysicsConfig::default(),&b).unwrap();
        assert_eq!(r.floor_contacts,1); // first sphere is still above the floor
        assert_eq!(w.get::<SphereBody>(resting).unwrap().velocity().y,0.);
        let r=step(&mut w,Duration::from_millis(100),PhysicsConfig::default(),&b).unwrap();
        assert_eq!(r.floor_contacts,2);
        assert_eq!(w.get::<Transform>(e).unwrap().translation.y,0.5);
        assert!(w.get::<SphereBody>(e).unwrap().velocity().y>1.);
        assert_eq!(w.get::<SphereBody>(e).unwrap().velocity().x,1.);
    }
    #[test]
    fn fixed_step_drop_and_rest(){
        let mut w=World::new(1);let b=Budget::new(1024);
        let e=spawn(&mut w,2.,Vec3::ZERO,0.4);
        let mut clock=FixedStep::new(Duration::from_millis(10),8).unwrap();
        for _ in 0..300{
            let plan=clock.advance(Duration::from_millis(16));
            for _ in 0..plan.steps{step(&mut w,clock.step(),PhysicsConfig::default(),&b).unwrap();}
        }
        assert_eq!(w.get::<Transform>(e).unwrap().translation.y,0.5);
        assert_eq!(w.get::<SphereBody>(e).unwrap().velocity(),Vec3::ZERO);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn missing_transform_is_transactional(){
        let mut w=World::new(2);let b=Budget::new(1024);
        let e=spawn(&mut w,5.,Vec3::ZERO,0.);
        let missing=w.spawn().unwrap();
        w.insert(missing,SphereBody::new(1.,Vec3::ZERO,0.).unwrap()).unwrap();
        let t=*w.get::<Transform>(e).unwrap();
        assert_eq!(step(&mut w,Duration::from_millis(16),PhysicsConfig::default(),&b),
            Err(PhysicsError::MissingTransform(missing)));
        assert_eq!(*w.get::<Transform>(e).unwrap(),t);
        assert_eq!(w.get::<SphereBody>(e).unwrap().velocity(),Vec3::ZERO);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn limits_budget_and_nonfinite_rollback(){
        let mut w=World::new(1);let b=Budget::new(1024);
        let e=spawn(&mut w,5.,Vec3::ZERO,0.);
        let dt=Duration::from_millis(16);
        let config=PhysicsConfig::default();
        assert_eq!(step(&mut w,dt,PhysicsConfig{max_bodies:0,..config},&b),Err(PhysicsError::Capacity));
        assert_eq!(step(&mut w,Duration::ZERO,config,&b),Err(PhysicsError::InvalidStep));
        assert!(matches!(step(&mut w,dt,config,&Budget::new(0)),Err(PhysicsError::Budget(_))));
        assert_eq!(w.get::<Transform>(e).unwrap().translation.y,5.);
        w.get_mut::<Transform>(e).unwrap().translation.x=f32::NAN;
        assert_eq!(step(&mut w,dt,config,&b),Err(PhysicsError::NonFinite(e)));
        assert_eq!(w.get::<SphereBody>(e).unwrap().velocity(),Vec3::ZERO);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn rejects_invalid_body_and_config(){
        assert!(SphereBody::new(0.,Vec3::ZERO,0.).is_err());
        assert!(SphereBody::new(1.,Vec3::ZERO,1.1).is_err());
        assert!(SphereBody::new(1.,Vec3::new(f32::INFINITY,0.,0.),0.).is_err());
        let mut w=World::new(0);
        assert_eq!(step(&mut w,Duration::from_millis(16),PhysicsConfig{floor_y:f32::NAN,..PhysicsConfig::default()},&Budget::new(0)),
            Err(PhysicsError::InvalidConfig));
    }
}
