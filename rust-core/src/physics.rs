//! Bounded fixed-step translational physics foundation.
//! Dynamic spheres against one infinite horizontal static plane.
//! No rotation, friction, sphere/sphere contacts or continuous collision detection.
use crate::{budget::{Budget,BudgetExceeded},ecs::{Entity,World},math::{Transform,Vec3}};
use std::time::Duration;

#[derive(Debug,Clone,Copy,PartialEq)]
pub struct SphereBody {
    velocity:Vec3,
    radius:f32,
    restitution:f32,
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum PhysicsError {
    InvalidBody,InvalidConfig,InvalidStep,MissingTransform(Entity),
    NonFinite(Entity),Capacity,Overflow,Allocation,Budget(BudgetExceeded),
}
fn finite(v:Vec3)->bool{[v.x,v.y,v.z].iter().all(|x|x.is_finite())}
impl SphereBody{
    /// Radius in world units, independent of visual Transform.scale.
    pub fn new(radius:f32,velocity:Vec3,restitution:f32)->Result<Self,PhysicsError>{
        if !radius.is_finite()||radius<=0.||!finite(velocity)
            ||!restitution.is_finite()||!(0.0..=1.0).contains(&restitution){
            return Err(PhysicsError::InvalidBody);
        }
        Ok(Self{velocity,radius,restitution})
    }
    pub fn velocity(&self)->Vec3{self.velocity}
    pub fn radius(&self)->f32{self.radius}
    pub fn restitution(&self)->f32{self.restitution}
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
struct Pending{entity:Entity,translation:Vec3,velocity:Vec3}
/// One step, typically 1/60 second. Semi-implicit Euler, discrete plane
/// penetration correction and restitution. All results are checked before
/// changing any ECS component, so an ordinary error leaves the world intact.
/// Budget accounts for temporary pending records, not ECS allocator overhead.
pub fn step(world:&mut World,dt:Duration,config:PhysicsConfig,budget:&Budget)
    ->Result<PhysicsReport,PhysicsError>{
    if !finite(config.gravity)||!config.floor_y.is_finite()
        ||!config.bounce_threshold.is_finite()||config.bounce_threshold<0.{
        return Err(PhysicsError::InvalidConfig);
    }
    if dt.is_zero()||dt>Duration::from_millis(100){return Err(PhysicsError::InvalidStep);}
    let dt=dt.as_secs_f32();
    let count=world.query::<SphereBody>().count();
    if count>config.max_bodies{return Err(PhysicsError::Capacity);}
    let bytes=count.checked_mul(std::mem::size_of::<Pending>()).ok_or(PhysicsError::Overflow)?;
    let _reservation=budget.reserve(bytes).map_err(PhysicsError::Budget)?;
    let mut pending=Vec::new();
    pending.try_reserve_exact(count).map_err(|_|PhysicsError::Allocation)?;
    let mut contacts=0;
    for (entity,body) in world.query::<SphereBody>(){
        let transform=world.get::<Transform>(entity).ok_or(PhysicsError::MissingTransform(entity))?;
        let mut velocity=body.velocity+config.gravity*dt;
        let mut translation=transform.translation+velocity*dt;
        let floor=config.floor_y+body.radius;
        if !finite(translation)||!finite(velocity)||!floor.is_finite(){
            return Err(PhysicsError::NonFinite(entity));
        }
        if translation.y<=floor{
            contacts+=1;
            translation.y=floor;
            if velocity.y<0.{
                velocity.y=if -velocity.y<=config.bounce_threshold{0.}
                    else{-velocity.y*body.restitution};
            }
        }
        pending.push(Pending{entity,translation,velocity});
    }
    for p in pending{
        world.get_mut::<Transform>(p.entity).expect("preflight transform").translation=p.translation;
        world.get_mut::<SphereBody>(p.entity).expect("preflight body").velocity=p.velocity;
    }
    Ok(PhysicsReport{bodies:count,floor_contacts:contacts})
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
